use agybak_core::archive::{inspect_archive, BackupProfile};
use agybak_core::backup::{run_backup_with_progress, BackupOptions};
use agybak_core::cloud::{
    backup_and_upload_with_progress, delete_drive_archive, download_drive_archive_with_progress,
    get_cloud_status, import_google_client_secret_json, list_drive_archives, login_google_drive,
    logout_google_drive, upload_archive_to_drive_with_progress,
};
use agybak_core::export::{export_conversation, ExportFormat};
use agybak_core::paths::{AntigravityPaths, PathMapping};
use agybak_core::preview::load_conversation_preview;
use agybak_core::progress::OperationProgress;
use agybak_core::restore::{
    execute_restore_with_progress, plan_restore, ConflictPolicy, RestoreMode, RestoreOptions,
};
use agybak_core::scan_system;
use anyhow::Result;
use chrono::Utc;
use clap::{Parser, Subcommand, ValueEnum};
use std::io::Write;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "agybak",
    version,
    about = "Backup & Restore tool for Antigravity App chat history (Windows & Linux)"
)]
struct Cli {
    /// Override Antigravity App data directory (defaults to ~/.gemini/antigravity)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    /// Output JSON instead of human-readable text
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, ValueEnum)]
enum ProfileArg {
    Lite,
    Standard,
    Full,
}

impl From<ProfileArg> for BackupProfile {
    fn from(value: ProfileArg) -> Self {
        match value {
            ProfileArg::Lite => BackupProfile::Lite,
            ProfileArg::Standard => BackupProfile::Standard,
            ProfileArg::Full => BackupProfile::Full,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum ModeArg {
    Full,
    Merge,
}

impl From<ModeArg> for RestoreMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Full => RestoreMode::Full,
            ModeArg::Merge => RestoreMode::Merge,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum ConflictArg {
    Skip,
    Overwrite,
    Newer,
}

impl From<ConflictArg> for ConflictPolicy {
    fn from(value: ConflictArg) -> Self {
        match value {
            ConflictArg::Skip => ConflictPolicy::Skip,
            ConflictArg::Overwrite => ConflictPolicy::Overwrite,
            ConflictArg::Newer => ConflictPolicy::KeepNewer,
        }
    }
}

#[derive(Clone, ValueEnum)]
enum ExportFormatArg {
    Md,
    Json,
}

impl From<ExportFormatArg> for ExportFormat {
    fn from(value: ExportFormatArg) -> Self {
        match value {
            ExportFormatArg::Md => ExportFormat::Markdown,
            ExportFormatArg::Json => ExportFormat::Json,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Scan local Antigravity App conversations and backup directory
    Scan,

    /// Create a `.agybak` backup archive
    Backup {
        #[arg(long, short)]
        out: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = ProfileArg::Standard)]
        profile: ProfileArg,
        /// Comma-separated conversation IDs (omit for all)
        #[arg(long, value_delimiter = ',')]
        ids: Option<Vec<String>>,
        #[arg(long)]
        include_ui_layout: bool,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        keep: Option<usize>,
        #[arg(long)]
        note: Option<String>,
    },

    /// Inspect manifest and conversation catalog of an archive
    Inspect {
        archive: PathBuf,
        #[arg(long)]
        password: Option<String>,
    },

    /// Preview messages of a conversation from live data or an archive
    Preview {
        id: String,
        #[arg(long)]
        archive: Option<PathBuf>,
        #[arg(long)]
        password: Option<String>,
    },

    /// Restore from a `.agybak` archive (full snapshot or selective merge)
    Restore {
        archive: PathBuf,
        #[arg(long, value_enum, default_value_t = ModeArg::Merge)]
        mode: ModeArg,
        #[arg(long, value_delimiter = ',')]
        ids: Option<Vec<String>>,
        #[arg(long, value_enum, default_value_t = ConflictArg::Newer)]
        conflict: ConflictArg,
        /// Cross-OS path mappings in `from=to` format (repeatable)
        #[arg(long = "map-path")]
        map_paths: Vec<String>,
        #[arg(long)]
        restore_ui_layout: bool,
        #[arg(long)]
        no_safety_snapshot: bool,
        #[arg(long)]
        force_while_running: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        password: Option<String>,
    },

    /// Export a conversation to Markdown or JSON
    Export {
        id: String,
        #[arg(long, value_enum, default_value_t = ExportFormatArg::Md)]
        format: ExportFormatArg,
        #[arg(long, short)]
        out: PathBuf,
        #[arg(long)]
        archive: Option<PathBuf>,
        #[arg(long)]
        password: Option<String>,
    },

    /// Manage Google Drive Cloud backups and authentication
    Cloud {
        #[command(subcommand)]
        action: CloudCommands,
    },
}

#[derive(Subcommand)]
enum CloudCommands {
    /// Show Google Drive connection and OAuth client status
    Status,
    /// Import a Google Cloud OAuth client_secret_*.json file
    ImportClient { json_path: PathBuf },
    /// Sign in with Google via browser (saves refresh token locally)
    Login {
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        client_secret: Option<String>,
    },
    /// Sign out and clear stored Google Drive tokens
    Logout,
    /// List `.agybak` backups stored in Google Drive
    List,
    /// Create a backup and upload it automatically to Google Drive
    BackupUpload {
        #[arg(long, value_enum, default_value_t = ProfileArg::Standard)]
        profile: ProfileArg,
        #[arg(long, value_delimiter = ',')]
        ids: Option<Vec<String>>,
        #[arg(long)]
        include_ui_layout: bool,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        keep_local: bool,
        #[arg(long)]
        note: Option<String>,
    },
    /// Upload an existing local `.agybak` file to Google Drive
    Upload {
        archive: PathBuf,
        #[arg(long)]
        password: Option<String>,
    },
    /// Download a `.agybak` backup from Google Drive by file ID
    Download {
        file_id: String,
        #[arg(long, short)]
        out: PathBuf,
    },
    /// Delete a `.agybak` backup from Google Drive by file ID
    Delete { file_id: String },
}

fn resolve_paths(override_data_dir: Option<PathBuf>) -> Result<AntigravityPaths> {
    let mut paths = AntigravityPaths::detect()?;
    if let Some(d) = override_data_dir {
        paths.data_dir = d;
    }
    Ok(paths)
}

fn parse_mappings(raw: &[String]) -> Result<Vec<PathMapping>> {
    let mut out = Vec::new();
    for item in raw {
        let (from, to) = item
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("Invalid --map-path '{}', expected FROM=TO", item))?;
        out.push(PathMapping {
            from_prefix: from.to_string(),
            to_prefix: to.to_string(),
        });
    }
    Ok(out)
}

fn print_cli_progress(json_mode: bool, p: &OperationProgress) {
    if json_mode {
        return;
    }
    let detail = p
        .detail
        .as_deref()
        .map(|d| format!(" ({})", d))
        .unwrap_or_default();
    if p.stage == "done" {
        eprintln!("\r[100.0%] {}{}        ", p.message, detail);
    } else {
        eprint!("\r[{:>5.1}%] {}{}        ", p.percent, p.message, detail);
        let _ = std::io::stderr().flush();
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = resolve_paths(cli.data_dir)?;

    match cli.command {
        Commands::Scan => {
            let overview = scan_system(&paths)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&overview)?);
            } else {
                println!("Antigravity App data: {}", overview.paths.data_dir.display());
                println!("Running: {} (PIDs: {:?})", overview.running.is_running, overview.running.active_pids);
                println!(
                    "Conversations: {} | DB: {:.2} MB | Brain: {:.2} MB",
                    overview.conversations.len(),
                    overview.total_db_bytes as f64 / 1_048_576.0,
                    overview.total_brain_bytes as f64 / 1_048_576.0
                );
                for c in overview.conversations.iter().take(15) {
                    println!(
                        "  - [{}] {} ({} steps)",
                        &c.conversation_id[..8.min(c.conversation_id.len())],
                        if c.title.is_empty() { "<untitled>" } else { &c.title },
                        c.step_count
                    );
                }
            }
        }
        Commands::Backup {
            out,
            profile,
            ids,
            include_ui_layout,
            password,
            keep,
            note,
        } => {
            let output_path = out.unwrap_or_else(|| {
                let ts = Utc::now().format("%Y%m%d_%H%M%S");
                paths
                    .default_backup_dir
                    .join(format!("antigravity-backup-{}.agybak", ts))
            });
            let res = run_backup_with_progress(
                &paths,
                &BackupOptions {
                    output_path,
                    profile: profile.into(),
                    selected_ids: ids,
                    include_ui_layout,
                    password,
                    retention_keep: keep,
                    note,
                },
                &|p| print_cli_progress(cli.json, &p),
            )?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Backup created: {} ({} conversations, {} files, {:.2} MB)",
                    res.archive_path,
                    res.conversation_count,
                    res.file_count,
                    res.archive_size_bytes as f64 / 1_048_576.0
                );
            }
        }
        Commands::Inspect { archive, password } => {
            let res = inspect_archive(&archive, password.as_deref())?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Archive: {} | OS: {} | Created: {} | Conversations: {}",
                    res.archive_path,
                    res.manifest.source_os,
                    res.manifest.created_at,
                    res.manifest.conversation_count
                );
                for c in &res.catalog.conversations {
                    println!("  - {} | {} ({} steps)", c.conversation_id, c.title, c.step_count);
                }
            }
        }
        Commands::Preview {
            id,
            archive,
            password,
        } => {
            let preview = if let Some(arch) = archive {
                let tmp = tempfile::tempdir()?;
                agybak_core::archive::extract_conversation_for_preview(
                    &arch,
                    &id,
                    tmp.path(),
                    password.as_deref(),
                )?;
                load_conversation_preview(tmp.path(), &id)?
            } else {
                load_conversation_preview(&paths.data_dir, &id)?
            };
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&preview)?);
            } else {
                println!("Conversation {} ({}):", preview.conversation_id, preview.source_kind);
                for m in &preview.messages {
                    println!("\n[{}] ({}):\n{}", m.role.to_uppercase(), m.step_index, m.text);
                }
            }
        }
        Commands::Restore {
            archive,
            mode,
            ids,
            conflict,
            map_paths,
            restore_ui_layout,
            no_safety_snapshot,
            force_while_running,
            dry_run,
            password,
        } => {
            let mappings = parse_mappings(&map_paths)?;
            let opts = RestoreOptions {
                archive_path: archive,
                password,
                mode: mode.into(),
                selected_ids: ids,
                conflict_policy: conflict.into(),
                path_mappings: mappings,
                restore_ui_layout,
                create_safety_snapshot: !no_safety_snapshot,
                force_while_running,
            };
            if dry_run {
                let plan = plan_restore(&paths, &opts)?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&plan)?);
                } else {
                    println!(
                        "Dry-run ({} -> {}): +{} add, ~{} overwrite, ={} skip",
                        plan.source_os,
                        plan.target_os,
                        plan.will_add.len(),
                        plan.will_overwrite.len(),
                        plan.will_skip.len()
                    );
                }
            } else {
                let res = execute_restore_with_progress(&paths, &opts, &|p| {
                    print_cli_progress(cli.json, &p);
                })?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "Restore complete: +{} added, ~{} overwritten, ={} skipped (FTS chunks: {})",
                        res.added_count, res.overwritten_count, res.skipped_count, res.fts_chunks_synced
                    );
                }
            }
        }
        Commands::Export {
            id,
            format,
            out,
            archive,
            password,
        } => {
            export_conversation(
                archive.as_deref(),
                password.as_deref(),
                &paths,
                &id,
                format.into(),
                &out,
            )?;
            println!("Exported to {}", out.display());
        }
        Commands::Cloud { action } => match action {
            CloudCommands::Status => {
                let st = get_cloud_status()?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&st)?);
                } else {
                    println!(
                        "OAuth Client: {} | Connected: {} | Account: {}",
                        st.has_oauth_client,
                        st.connected,
                        st.user_email.as_deref().unwrap_or("-")
                    );
                }
            }
            CloudCommands::ImportClient { json_path } => {
                let raw = std::fs::read_to_string(json_path)?;
                let st = import_google_client_secret_json(&raw)?;
                println!("Imported OAuth Client ({})", st.client_id_preview.unwrap_or_default());
            }
            CloudCommands::Login {
                client_id,
                client_secret,
            } => {
                let st = login_google_drive(client_id.as_deref(), client_secret.as_deref())?;
                println!(
                    "Connected Google Drive as {}",
                    st.user_email.unwrap_or_else(|| "authenticated user".into())
                );
            }
            CloudCommands::Logout => {
                logout_google_drive()?;
                println!("Signed out from Google Drive.");
            }
            CloudCommands::List => {
                let files = list_drive_archives()?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&files)?);
                } else {
                    for f in files {
                        println!(
                            "  - {} | {} ({:.2} MB) | {}",
                            f.file_id,
                            f.name,
                            f.size_bytes as f64 / 1_048_576.0,
                            f.modified_at
                        );
                    }
                }
            }
            CloudCommands::BackupUpload {
                profile,
                ids,
                include_ui_layout,
                password,
                keep_local,
                note,
            } => {
                let ts = Utc::now().format("%Y%m%d_%H%M%S");
                let output_path = paths
                    .default_backup_dir
                    .join(format!("antigravity-backup-{}.agybak", ts));
                let res = backup_and_upload_with_progress(
                    &paths,
                    &BackupOptions {
                        output_path,
                        profile: profile.into(),
                        selected_ids: ids,
                        include_ui_layout,
                        password,
                        retention_keep: None,
                        note,
                    },
                    keep_local,
                    &|p| print_cli_progress(cli.json, &p),
                )?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "Backup & Upload done: {} (Drive ID: {})",
                        res.cloud_file.name, res.cloud_file.file_id
                    );
                }
            }
            CloudCommands::Upload { archive, password } => {
                let uploaded =
                    upload_archive_to_drive_with_progress(&archive, password.as_deref(), &|p| {
                        print_cli_progress(cli.json, &p);
                    })?;
                println!("Uploaded {} -> Drive ID {}", uploaded.name, uploaded.file_id);
            }
            CloudCommands::Download { file_id, out } => {
                let saved = download_drive_archive_with_progress(&file_id, &out, &|p| {
                    print_cli_progress(cli.json, &p);
                })?;
                println!("Downloaded to {}", saved.display());
            }
            CloudCommands::Delete { file_id } => {
                delete_drive_archive(&file_id)?;
                println!("Deleted Drive file {}", file_id);
            }
        },
    }

    Ok(())
}
