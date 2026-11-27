# Antigravity Backup

Cross-platform (**Windows** & **Linux**) desktop GUI and CLI tool to safely back up, inspect, preview, export, and restore **Antigravity App** chat history, built with **Rust + Tauri v2 + React**.

> **Scope & Safety:** Strictly targets **Antigravity App** (`~/.gemini/antigravity` and optional sanitized `app_storage.json`). It does not touch `antigravity-cli` or `antigravity-ide`, strips authentication tokens (`token`, `oauthToken`, secrets) before archiving UI layout, and creates an automatic pre-restore safety snapshot before modifying live data.

---

## Features

- **SQLite WAL Hot Backup:** Uses the SQLite Online Backup API (`sqlite3_backup`) to snapshot `conversation_summaries.db` and `conversations/<uuid>.db` cleanly even while Antigravity App is running in WAL mode.
- **Full Snapshot or Selective Merge Restore:**
  - Restore selected conversations into an existing machine without losing newer chats.
  - Upserts `conversation_summaries` & `conversation_parents`, re-syncs the SQLite FTS5 search table (`conversations_fts`), and merges `agyhub_summaries_proto.pb`.
  - Conflict policies: `KeepNewer`, `Skip`, or `Overwrite`.
  - Automatic **Pre-Restore Safety Snapshot** before writing to live storage.
- **Windows ↔ Linux Cross-OS Migration:**
  - Configurable **Path Mapping** rules (e.g. `C:\Users\Alice\Projects` → `/home/alice/projects`).
  - Wire-level Protobuf URI rewriter updates `file:///` strings inside `raw_summary`, `agyhub_summaries_proto.pb`, and `steps` blobs while recalculating Protobuf varint length prefixes safely.
- **3 Backup Profiles:**
  - `Lite`: Conversation SQLite DBs + `transcript*.jsonl` + Markdown artifacts.
  - `Standard` *(default)*: Full DBs + entire `brain/<uuid>/` directory (artifacts, images, step logs).
  - `Full`: Includes `sidecar_data/` and `scratch/`.
- **Integrity & Optional Encryption:** `.agybak` archives use `.tar.zst` compression with per-file SHA-256 verification (`manifest.json`) and optional **AES-256-GCM + Argon2id** password encryption.
- **Local & Google Drive Cloud Backup:**
  - Save `.agybak` snapshots locally or use one-click **Backup & Upload** to Google Drive (`Antigravity Backups` folder).
  - Uses OAuth 2.0 PKCE + local refresh token persistence (`cloud_auth.json`) so you authorize Google Drive once and subsequent uploads/restores run automatically without re-signing in.
  - Streams uploads in 8 MiB resumable chunks (`drive.file` least-privilege scope) and lets you list, download, and restore Cloud backups directly from the UI or CLI.
- **Built-in Chat Preview & Export:** Read conversations directly from live storage or inside `.agybak` archives (supporting both `transcript.jsonl` and Protobuf `steps` fallback) and export to **Markdown** or **JSON**.

---

## Build Requirements

### Windows
- [Rust](https://rustup.rs/) (`stable-msvc`) & Visual Studio Build Tools (C++)
- [Node.js](https://nodejs.org/) >= 20 & npm
- Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11)

### Linux (Ubuntu / Debian)
```bash
sudo apt update
sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

---

## Development & Building

```bash
# 1. Install frontend dependencies
npm install

# 2. Run all unit & integration tests
cargo test --workspace

# 3. Launch Desktop App in dev mode
npm run tauri dev

# 4. Build standalone Desktop App & OS installer (bundles dist/ with custom-protocol)
npm run tauri build
# Or build the standalone binary only without installer packaging:
npm run tauri build -- --no-bundle

# 5. Build headless CLI only (`agybak`)
cargo build --release -p agybak
```

> **Note:** Always use `npm run tauri build` (or `cargo build --release -p antigravity-backup-app --features custom-protocol`) for release GUI binaries so `dist/` is embedded via `custom-protocol` instead of pointing WebView to `localhost:1420`.

---

## CLI Usage (`agybak`)

```bash
# Scan local Antigravity App state, running PIDs, and archives
agybak scan

# Create a full encrypted backup
agybak backup --profile standard --include-ui-layout --password "your-pass"

# Inspect manifest & conversation list in an archive
agybak inspect ./backup.agybak --password "your-pass"

# Dry-run selective merge from Windows backup to Linux with path mapping
agybak restore ./backup.agybak --mode merge --ids <uuid1>,<uuid2> \
  --map-path "C:\Users\Alice\Projects=/home/alice/projects" --dry-run

# Execute selective merge
agybak restore ./backup.agybak --mode merge --ids <uuid1>,<uuid2> \
  --map-path "C:\Users\Alice\Projects=/home/alice/projects"

# Export a conversation directly from an archive to Markdown
agybak export <uuid> --archive ./backup.agybak --format md --out ./chat.md

# Cloud (Google Drive) commands
agybak cloud import-client ./client_secret_desktop.json
agybak cloud login
agybak cloud backup-upload --profile standard --keep-local
agybak cloud list
```

---

## Project Layout

```text
antigravity-backup/
├── crates/
│   ├── core/          # agybak-core: SQLite WAL backup/merge, Protobuf wire codec, archive & crypto
│   └── cli/           # agybak: Headless CLI
├── src-tauri/         # Tauri v2 desktop backend commands & packaging config
├── src/               # React + TypeScript + Tailwind CSS desktop UI
└── .github/workflows/ # Cross-platform CI & Release workflows (Windows & Linux)
```

---

## Disclaimer

This is an independent community-maintained utility and is not officially affiliated with or endorsed by Google. Always keep a backup before modifying local application data.

## License

[MIT](LICENSE)
