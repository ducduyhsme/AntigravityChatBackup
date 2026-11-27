use crate::archive::{
    sha256_file, write_archive_with_progress, ArchiveCatalog, ArchiveManifest, BackupProfile,
    ARCHIVE_FORMAT_VERSION,
};
use crate::error::{BackupError, Result};
use crate::paths::AntigravityPaths;
use crate::progress::{
    compute_scaled_percent, emit_step, noop_progress, OperationProgress, ProgressCallback,
};
use crate::sqlite_ops::{backup_sqlite_file, list_conversations_from_db, ConversationSummary};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOptions {
    pub output_path: PathBuf,
    pub profile: BackupProfile,
    /// If None or empty, backs up all Antigravity App conversations.
    pub selected_ids: Option<Vec<String>>,
    pub include_ui_layout: bool,
    pub password: Option<String>,
    pub retention_keep: Option<usize>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub archive_path: String,
    pub archive_size_bytes: u64,
    pub total_uncompressed_bytes: u64,
    pub conversation_count: usize,
    pub file_count: usize,
    pub encrypted: bool,
    pub pruned_archives: Vec<String>,
}

pub fn run_backup(paths: &AntigravityPaths, options: &BackupOptions) -> Result<BackupResult> {
    run_backup_with_progress(paths, options, &noop_progress)
}

pub fn run_backup_with_progress(
    paths: &AntigravityPaths,
    options: &BackupOptions,
    on_progress: ProgressCallback<'_>,
) -> Result<BackupResult> {
    if !paths.data_dir.is_dir() {
        return Err(BackupError::InvalidInput(format!(
            "Antigravity App data directory not found: {}",
            paths.data_dir.display()
        )));
    }

    emit_step(
        on_progress,
        "backup",
        "prepare",
        0.0,
        4.0,
        0,
        1,
        "Đang quét danh sách hội thoại Antigravity...",
        None,
    );

    let all_convs = list_conversations_from_db(
        &paths.summaries_db(),
        &paths.conversations_dir(),
        &paths.brain_dir(),
    )?;

    let selected_set: HashSet<String> = match &options.selected_ids {
        Some(ids) if !ids.is_empty() => ids.iter().cloned().collect(),
        _ => all_convs.iter().map(|c| c.conversation_id.clone()).collect(),
    };

    let selected_convs: Vec<ConversationSummary> = all_convs
        .into_iter()
        .filter(|c| selected_set.contains(&c.conversation_id))
        .collect();
    let total_convs = selected_convs.len().max(1) as u64;

    let staging = tempfile::tempdir()?;
    let staging_root = staging.path();
    let payload_agy = staging_root.join("payloads").join("antigravity");
    fs::create_dir_all(&payload_agy)?;
    fs::create_dir_all(staging_root.join("index"))?;

    // 1. Safe SQLite WAL Online Backup of conversation_summaries.db
    if paths.summaries_db().is_file() {
        emit_step(
            on_progress,
            "backup",
            "sqlite",
            4.0,
            6.0,
            0,
            1,
            "Đang snapshot chỉ mục conversation_summaries.db (SQLite WAL)...",
            None,
        );
        backup_sqlite_file(
            &paths.summaries_db(),
            &payload_agy.join("conversation_summaries.db"),
        )?;
    }

    // 2. Safe SQLite WAL Online Backup of each selected conversation DB
    let conv_out_dir = payload_agy.join("conversations");
    fs::create_dir_all(&conv_out_dir)?;
    for (idx, conv) in selected_convs.iter().enumerate() {
        let cid = &conv.conversation_id;
        let src_db = paths.conversations_dir().join(format!("{}.db", cid));
        if src_db.is_file() {
            backup_sqlite_file(&src_db, &conv_out_dir.join(format!("{}.db", cid)))?;
        }
        let done = (idx + 1) as u64;
        if done == 1 || done == total_convs || done % 3 == 0 {
            let title = if conv.title.is_empty() {
                cid.as_str()
            } else {
                conv.title.as_str()
            };
            emit_step(
                on_progress,
                "backup",
                "sqlite",
                6.0,
                35.0,
                done,
                total_convs,
                format!("Đang snapshot SQLite WAL ({}/{})", done, total_convs),
                Some(title.to_string()),
            );
        }
    }

    // 3. Hub proto, state, installation_id
    copy_if_exists(&paths.hub_proto(), &payload_agy.join("agyhub_summaries_proto.pb"))?;
    if options.profile != BackupProfile::Lite {
        copy_if_exists(&paths.state_pbtxt(), &payload_agy.join("antigravity_state.pbtxt"))?;
        copy_if_exists(&paths.installation_id_file(), &payload_agy.join("installation_id"))?;
    }

    // 4. Annotations & Brain directories (scoped by profile)
    let ann_out = payload_agy.join("annotations");
    let brain_out = payload_agy.join("brain");
    for (idx, conv) in selected_convs.iter().enumerate() {
        let cid = &conv.conversation_id;
        let src_ann = paths.annotations_dir().join(format!("{}.pbtxt", cid));
        if src_ann.is_file() {
            copy_if_exists(&src_ann, &ann_out.join(format!("{}.pbtxt", cid)))?;
        }
        let src_brain = paths.brain_dir().join(cid);
        if src_brain.is_dir() {
            copy_brain_dir(&src_brain, &brain_out.join(cid), options.profile)?;
        }
        let done = (idx + 1) as u64;
        if done == 1 || done == total_convs || done % 3 == 0 {
            let title = if conv.title.is_empty() {
                cid.as_str()
            } else {
                conv.title.as_str()
            };
            emit_step(
                on_progress,
                "backup",
                "files",
                35.0,
                56.0,
                done,
                total_convs,
                format!("Đang sao chép brain artifacts ({}/{})", done, total_convs),
                Some(title.to_string()),
            );
        }
    }

    // 6. Full profile optional dirs (sidecar_data, scratch)
    if options.profile == BackupProfile::Full {
        emit_step(
            on_progress,
            "backup",
            "files",
            56.0,
            58.0,
            1,
            1,
            "Đang gom sidecar_data và scratch...",
            None,
        );
        if paths.sidecar_dir().is_dir() {
            copy_tree_filtered(&paths.sidecar_dir(), &payload_agy.join("sidecar_data"))?;
        }
        if paths.scratch_dir().is_dir() {
            copy_tree_filtered(&paths.scratch_dir(), &payload_agy.join("scratch"))?;
        }
    }

    // 7. Optional Antigravity App UI layout (sanitized to strip `token`)
    let mut includes_ui = false;
    if options.include_ui_layout {
        let ui_out = staging_root.join("payloads").join("ui_state");
        if let Some(app_storage) = paths.app_storage_json() {
            if app_storage.is_file() {
                if write_sanitized_app_storage(&app_storage, &ui_out.join("app_storage.sanitized.json"))? {
                    includes_ui = true;
                }
            }
        }
        if let Some(win_state) = paths.window_state_json() {
            if win_state.is_file() {
                copy_if_exists(&win_state, &ui_out.join("window_state.json"))?;
                includes_ui = true;
            }
        }
    }

    // 8. Build manifest (SHA-256 for every file in payloads/) + catalog
    let payloads_root = staging_root.join("payloads");
    let payload_files: Vec<PathBuf> = walkdir::WalkDir::new(&payloads_root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();
    let total_payload_files = payload_files.len().max(1) as u64;
    let hash_step = (total_payload_files / 25).max(1);

    let mut file_hashes = BTreeMap::new();
    let mut total_uncompressed_bytes = 0u64;

    for (idx, p) in payload_files.iter().enumerate() {
        let rel = p
            .strip_prefix(&payloads_root)
            .map_err(|e| BackupError::Path(e.to_string()))?
            .to_string_lossy()
            .replace('\\', "/");
        total_uncompressed_bytes += fs::metadata(p)?.len();
        file_hashes.insert(rel.clone(), sha256_file(p)?);

        let done = (idx + 1) as u64;
        if done == 1 || done == total_payload_files || done % hash_step == 0 {
            emit_step(
                on_progress,
                "backup",
                "hash",
                58.0,
                68.0,
                done,
                total_payload_files,
                format!("Đang tính checksum SHA-256 ({}/{})", done, total_payload_files),
                Some(rel),
            );
        }
    }

    let hostname = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown-host".into());

    let encrypted = options
        .password
        .as_deref()
        .map(|s| !s.is_empty())
        .unwrap_or(false);

    let manifest = ArchiveManifest {
        format_version: ARCHIVE_FORMAT_VERSION,
        created_at: Utc::now().to_rfc3339(),
        source_os: std::env::consts::OS.to_string(),
        source_hostname: hostname,
        source_data_dir: paths.data_dir.to_string_lossy().to_string(),
        profile: options.profile,
        includes_ui_layout: includes_ui,
        encrypted,
        note: options.note.clone().filter(|s| !s.trim().is_empty()),
        conversation_count: selected_convs.len(),
        total_uncompressed_bytes,
        file_hashes,
    };

    let catalog = ArchiveCatalog {
        conversations: selected_convs,
    };

    fs::write(
        staging_root.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::write(
        staging_root.join("index").join("catalog.json"),
        serde_json::to_vec_pretty(&catalog)?,
    )?;

    let archive_size_bytes = write_archive_with_progress(
        staging_root,
        &options.output_path,
        options.password.as_deref(),
        &|sub| {
            on_progress(OperationProgress {
                operation: "backup".into(),
                stage: sub.stage,
                message: sub.message,
                current: sub.current,
                total: sub.total,
                percent: compute_scaled_percent(68.0, 99.0, sub.percent as u64, 100),
                detail: sub.detail,
                speed_bytes_per_sec: None,
                eta_seconds: None,
            });
        },
    )?;

    let pruned_archives = if let Some(keep) = options.retention_keep {
        if keep > 0 {
            prune_old_archives(
                options.output_path.parent().unwrap_or_else(|| Path::new(".")),
                keep,
                &options.output_path,
            )?
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    emit_step(
        on_progress,
        "backup",
        "done",
        100.0,
        100.0,
        1,
        1,
        "Hoàn tất tạo bản sao lưu .agybak",
        None,
    );

    Ok(BackupResult {
        archive_path: options.output_path.to_string_lossy().to_string(),
        archive_size_bytes,
        total_uncompressed_bytes,
        conversation_count: manifest.conversation_count,
        file_count: manifest.file_hashes.len(),
        encrypted,
        pruned_archives,
    })
}

fn copy_if_exists(src: &Path, dst: &Path) -> Result<()> {
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn copy_brain_dir(src: &Path, dst: &Path, profile: BackupProfile) -> Result<()> {
    for entry in walkdir::WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(src)
            .map_err(|e| BackupError::Path(e.to_string()))?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");

        if rel_str.ends_with(".lock") {
            continue;
        }
        if profile == BackupProfile::Lite {
            let keep = rel_str.ends_with(".md")
                || rel_str.ends_with(".metadata.json")
                || rel_str == ".system_generated/logs/transcript.jsonl"
                || rel_str == ".system_generated/logs/transcript_full.jsonl";
            if !keep {
                continue;
            }
        }
        let target = dst.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &target)?;
    }
    Ok(())
}

fn copy_tree_filtered(src: &Path, dst: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(src)
            .map_err(|e| BackupError::Path(e.to_string()))?;
        let name = entry.file_name().to_string_lossy();
        if name.ends_with(".lock") || name.ends_with(".db-wal") || name.ends_with(".db-shm") {
            continue;
        }
        let target = dst.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &target)?;
    }
    Ok(())
}

fn write_sanitized_app_storage(src: &Path, dst: &Path) -> Result<bool> {
    let raw = fs::read_to_string(src)?;
    let mut val: serde_json::Value = serde_json::from_str(&raw)?;
    if let Some(obj) = val.as_object_mut() {
        // Never persist auth tokens or session secrets in backups
        obj.remove("token");
        obj.remove("oauthToken");
        obj.retain(|k, _| !k.to_lowercase().contains("secret") && !k.to_lowercase().contains("password"));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, serde_json::to_vec_pretty(&val)?)?;
    Ok(true)
}

fn prune_old_archives(dir: &Path, keep: usize, protect_path: &Path) -> Result<Vec<String>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut archives: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir)?.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("agybak") {
            // Do not auto-prune pre-restore safety snapshots or the newly created archive
            let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname.starts_with("pre-restore-safety-") {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            archives.push((modified, p));
        }
    }
    archives.sort_by(|a, b| b.0.cmp(&a.0));
    let mut pruned = Vec::new();
    for (_, path) in archives.into_iter().skip(keep) {
        if path != protect_path {
            if fs::remove_file(&path).is_ok() {
                pruned.push(path.to_string_lossy().to_string());
            }
        }
    }
    Ok(pruned)
}
