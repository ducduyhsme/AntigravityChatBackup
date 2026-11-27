# Contributing to Antigravity Backup

Thank you for helping improve Antigravity Backup!

## Local Setup

1. Install **Rust** (`rustup`), **Node.js >= 20**, and OS prerequisites listed in `README.md`.
2. Run frontend & Rust checks before submitting a PR:

```bash
npm ci
npm run build
cargo test --workspace
cargo clippy --workspace --all-targets
```

## Guidelines

- Keep `agybak-core` strictly scoped to **Antigravity App** (`~/.gemini/antigravity` and optional sanitized `app_storage.json`).
- Never log, persist, or commit authentication tokens or real user conversation files.
- Ensure any Protobuf wire modifications preserve unknown fields and recalculate varint length prefixes.
- Test cross-platform path logic (`paths.rs`, `proto.rs`) for both Windows (`\` / `file:///C:/`) and Linux (`/home/...`).
