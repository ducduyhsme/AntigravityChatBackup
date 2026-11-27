use agybak_core::archive::{inspect_archive, BackupProfile};
use agybak_core::backup::{run_backup, BackupOptions};
use agybak_core::export::{export_conversation, ExportFormat};
use agybak_core::paths::{AntigravityPaths, PathMapping};
use agybak_core::preview::load_conversation_preview;
use agybak_core::restore::{execute_restore, plan_restore, ConflictPolicy, RestoreMode, RestoreOptions};
use agybak_core::scan_system;
use anyhow::Result;
use chrono::Utc;
use clap::{Parser, Subcommand, ValueEnum};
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
            let res = run_backup(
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
                let res = execute_restore(&paths, &opts)?;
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
    }

    Ok(())
}
