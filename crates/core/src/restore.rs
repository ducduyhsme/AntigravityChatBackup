use crate::archive::{
    extract_and_verify_archive_with_progress, inspect_archive, BackupProfile,
};
use crate::backup::{run_backup_with_progress, BackupOptions};
use crate::error::{BackupError, Result};
use crate::paths::{apply_path_mappings, file_uri_to_display, AntigravityPaths, PathMapping};
use crate::process::detect_running_antigravity;
use crate::progress::{emit_step, noop_progress, OperationProgress, ProgressCallback};
use crate::proto::merge_hub_summaries_proto;
use crate::sqlite_ops::{
    list_conversations_from_db, merge_summaries_db, rewrite_conversation_db_paths,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RestoreMode {
    Full,
    Merge,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    Skip,
    Overwrite,
    KeepNewer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOptions {
    pub archive_path: PathBuf,
    pub password: Option<String>,
    pub mode: RestoreMode,
    /// When mode == Merge, selected conversation IDs (if empty/None, restores all in archive)
    pub selected_ids: Option<Vec<String>>,
    pub conflict_policy: ConflictPolicy,
    pub path_mappings: Vec<PathMapping>,
    pub restore_ui_layout: bool,
    pub create_safety_snapshot: bool,
    pub force_while_running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreDryRunPlan {
    pub source_os: String,
    pub target_os: String,
    pub cross_os_detected: bool,
    pub is_app_running: bool,
    pub active_pids: Vec<u32>,
    pub total_in_archive: usize,
    pub will_add: Vec<String>,
    pub will_overwrite: Vec<String>,
    pub will_skip: Vec<String>,
    pub detected_workspace_roots: Vec<String>,
    pub suggested_mappings: Vec<PathMapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub mode: RestoreMode,
    pub added_count: usize,
    pub overwritten_count: usize,
    pub skipped_count: usize,
    pub fts_chunks_synced: usize,
    pub safety_snapshot_path: Option<String>,
    pub ui_layout_restored: bool,
}

/// Computes a non-destructive preview of what `RestoreOptions` would change,
/// plus suggests cross-OS `PathMapping` rules automatically when OS differs.
pub fn plan_restore(paths: &AntigravityPaths, options: &RestoreOptions) -> Result<RestoreDryRunPlan> {
    let inspect = inspect_archive(&options.archive_path, options.password.as_deref())?;
    let running = detect_running_antigravity(paths);

    let existing_list = list_conversations_from_db(
        &paths.summaries_db(),
        &paths.conversations_dir(),
        &paths.brain_dir(),
    )
    .unwrap_or_default();
    let existing_map: HashMap<String, String> = existing_list
        .into_iter()
        .map(|c| (c.conversation_id, c.last_modified_time))
        .collect();

    let selected_set: HashSet<String> = match (&options.mode, &options.selected_ids) {
        (RestoreMode::Merge, Some(ids)) if !ids.is_empty() => ids.iter().cloned().collect(),
        _ => inspect
            .catalog
            .conversations
            .iter()
            .map(|c| c.conversation_id.clone())
            .collect(),
    };

    let mut will_add = Vec::new();
    let mut will_overwrite = Vec::new();
    let mut will_skip = Vec::new();
    let mut ws_roots = BTreeSet::new();

    for conv in &inspect.catalog.conversations {
        for uri in &conv.workspace_uris {
            let disp = file_uri_to_display(uri);
            if !disp.is_empty() {
                ws_roots.insert(disp);
            }
        }
        if !selected_set.contains(&conv.conversation_id) {
            continue;
        }
        match existing_map.get(&conv.conversation_id) {
            None => will_add.push(conv.conversation_id.clone()),
            Some(existing_time) => match options.mode {
                RestoreMode::Full => will_overwrite.push(conv.conversation_id.clone()),
                RestoreMode::Merge => match options.conflict_policy {
                    ConflictPolicy::Skip => will_skip.push(conv.conversation_id.clone()),
                    ConflictPolicy::Overwrite => will_overwrite.push(conv.conversation_id.clone()),
                    ConflictPolicy::KeepNewer => {
                        if &conv.last_modified_time > existing_time {
                            will_overwrite.push(conv.conversation_id.clone());
                        } else {
                            will_skip.push(conv.conversation_id.clone());
                        }
                    }
                },
            },
        }
    }

    let target_os = std::env::consts::OS.to_string();
    let cross_os_detected = inspect.manifest.source_os != target_os;
    let suggested_mappings = suggest_cross_os_mappings(
        &inspect.manifest.source_data_dir,
        &paths.data_dir,
        &ws_roots,
        cross_os_detected,
    );

    Ok(RestoreDryRunPlan {
        source_os: inspect.manifest.source_os,
        target_os,
        cross_os_detected,
        is_app_running: running.is_running,
        active_pids: running.active_pids,
        total_in_archive: inspect.catalog.conversations.len(),
        will_add,
        will_overwrite,
        will_skip,
        detected_workspace_roots: ws_roots.into_iter().collect(),
        suggested_mappings,
    })
}

pub fn execute_restore(paths: &AntigravityPaths, options: &RestoreOptions) -> Result<RestoreResult> {
    execute_restore_with_progress(paths, options, &noop_progress)
}

pub fn execute_restore_with_progress(
    paths: &AntigravityPaths,
    options: &RestoreOptions,
    on_progress: ProgressCallback<'_>,
) -> Result<RestoreResult> {
    let running = detect_running_antigravity(paths);
    if running.is_running && !options.force_while_running {
        let pids_str = running
            .active_pids
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(BackupError::AppRunning(format!("PIDs: {}", pids_str)));
    }

    let plan = plan_restore(paths, options)?;

    // 1. Extract & verify SHA-256 hashes before modifying anything in ~/.gemini/antigravity
    let extracted = tempfile::tempdir()?;
    let (_manifest, catalog) = extract_and_verify_archive_with_progress(
        &options.archive_path,
        extracted.path(),
        options.password.as_deref(),
        &|sub| {
            on_progress(OperationProgress {
                operation: "restore".into(),
                stage: "verify".into(),
                message: sub.message,
                current: sub.current,
                total: sub.total,
                percent: (sub.percent * 0.30).clamp(0.0, 30.0),
                detail: sub.detail,
                speed_bytes_per_sec: None,
                eta_seconds: None,
            });
        },
    )?;

    let incoming_agy = extracted.path().join("payloads").join("antigravity");
    if !incoming_agy.is_dir() {
        return Err(BackupError::Integrity(
            "Archive does not contain antigravity payload".into(),
        ));
    }

    // 2. Create automatic Pre-Restore Safety Snapshot if target data_dir already has data
    let mut safety_snapshot_path = None;
    if options.create_safety_snapshot && paths.summaries_db().is_file() {
        fs::create_dir_all(&paths.default_backup_dir)?;
        let ts = Utc::now().format("%Y%m%d_%H%M%S");
        let snap_path = paths
            .default_backup_dir
            .join(format!("pre-restore-safety-{}.agybak", ts));
        let snap_opts = BackupOptions {
            output_path: snap_path.clone(),
            profile: BackupProfile::Standard,
            selected_ids: None,
            include_ui_layout: true,
            password: None,
            retention_keep: None,
            note: Some("Auto safety snapshot before restore".into()),
        };
        run_backup_with_progress(paths, &snap_opts, &|sub| {
            on_progress(OperationProgress {
                operation: "restore".into(),
                stage: "safety".into(),
                message: format!("[Bản dự phòng an toàn] {}", sub.message),
                current: sub.current,
                total: sub.total,
                percent: (30.0 + sub.percent * 0.20).clamp(30.0, 50.0),
                detail: sub.detail,
                speed_bytes_per_sec: None,
                eta_seconds: None,
            });
        })?;
        safety_snapshot_path = Some(snap_path.to_string_lossy().to_string());
    }

    fs::create_dir_all(&paths.data_dir)?;
    fs::create_dir_all(&paths.conversations_dir())?;
    fs::create_dir_all(&paths.annotations_dir())?;
    fs::create_dir_all(&paths.brain_dir())?;

    let mut effective_mappings = options.path_mappings.clone();
    // Always map source `.gemini/antigravity` root -> target `.gemini/antigravity` root if different
    if !_manifest.source_data_dir.is_empty()
        && _manifest.source_data_dir != paths.data_dir.to_string_lossy()
    {
        effective_mappings.push(PathMapping {
            from_prefix: _manifest.source_data_dir.clone(),
            to_prefix: paths.data_dir.to_string_lossy().to_string(),
        });
    }

    let (added_count, overwritten_count, skipped_count, fts_chunks_synced) = match options.mode {
        RestoreMode::Full => {
            restore_full(paths, &incoming_agy, &effective_mappings, on_progress)?;
            (
                plan.will_add.len(),
                plan.will_overwrite.len(),
                0,
                0,
            )
        }
        RestoreMode::Merge => restore_merge(
            paths,
            &incoming_agy,
            &plan,
            &catalog.conversations.iter().map(|c| c.conversation_id.clone()).collect(),
            &effective_mappings,
            on_progress,
        )?,
    };

    // Optional sanitized UI state restore
    let mut ui_layout_restored = false;
    if options.restore_ui_layout {
        let ui_src = extracted.path().join("payloads").join("ui_state");
        if ui_src.is_dir() {
            ui_layout_restored = restore_ui_state(paths, &ui_src, &effective_mappings)?;
        }
    }

    emit_step(
        on_progress,
        "restore",
        "done",
        100.0,
        100.0,
        1,
        1,
        "Hoàn tất khôi phục lịch sử chat Antigravity",
        None,
    );

    Ok(RestoreResult {
        mode: options.mode,
        added_count,
        overwritten_count,
        skipped_count,
        fts_chunks_synced,
        safety_snapshot_path,
        ui_layout_restored,
    })
}

fn restore_full(
    paths: &AntigravityPaths,
    incoming_agy: &Path,
    mappings: &[PathMapping],
    on_progress: ProgressCallback<'_>,
) -> Result<()> {
    emit_step(
        on_progress,
        "restore",
        "restore",
        50.0,
        65.0,
        1,
        3,
        "Đang dọn dữ liệu cũ và sao chép conversations/brain/annotations...",
        None,
    );

    // Clear existing WAL/SHM remnants so clean backup DBs aren't poisoned by stale WAL files
    clear_wal_sidecars(&paths.data_dir);
    clear_wal_sidecars(&paths.conversations_dir());

    // Remove existing conversations/annotations/brain inside Antigravity App dir to ensure exact snapshot
    for sub in ["conversations", "annotations", "brain"] {
        let target_sub = paths.data_dir.join(sub);
        if target_sub.is_dir() {
            fs::remove_dir_all(&target_sub)?;
        }
        let src_sub = incoming_agy.join(sub);
        if src_sub.is_dir() {
            copy_dir_all(&src_sub, &target_sub)?;
        } else {
            fs::create_dir_all(&target_sub)?;
        }
    }

    for fname in [
        "conversation_summaries.db",
        "agyhub_summaries_proto.pb",
        "antigravity_state.pbtxt",
        "installation_id",
    ] {
        let src_f = incoming_agy.join(fname);
        let dst_f = paths.data_dir.join(fname);
        if src_f.is_file() {
            fs::copy(&src_f, &dst_f)?;
        }
    }

    for opt_dir in ["sidecar_data", "scratch"] {
        let src_d = incoming_agy.join(opt_dir);
        if src_d.is_dir() {
            let dst_d = paths.data_dir.join(opt_dir);
            if dst_d.is_dir() {
                fs::remove_dir_all(&dst_d)?;
            }
            copy_dir_all(&src_d, &dst_d)?;
        }
    }

    if !mappings.is_empty() {
        // Rewrite path URIs across summaries DB, hub proto, and conversation DBs
        let all_ids: HashSet<String> = fs::read_dir(paths.conversations_dir())?
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("db") {
                    p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string())
                } else {
                    None
                }
            })
            .collect();

        let in_sum = incoming_agy.join("conversation_summaries.db");
        if in_sum.is_file() {
            emit_step(
                on_progress,
                "restore",
                "merge",
                65.0,
                75.0,
                1,
                1,
                "Đang ánh xạ đường dẫn trong conversation_summaries.db & FTS5...",
                None,
            );
            let _ = fs::remove_file(paths.summaries_db());
            merge_summaries_db(&paths.summaries_db(), &in_sum, &all_ids, &all_ids, mappings)?;
        }

        if paths.hub_proto().is_file() {
            let raw_hub = fs::read(paths.hub_proto())?;
            let rewritten = crate::proto::rewrite_proto_paths(&raw_hub, mappings);
            fs::write(paths.hub_proto(), rewritten)?;
        }

        let total_ids = all_ids.len().max(1) as u64;
        for (idx, cid) in all_ids.iter().enumerate() {
            let db_p = paths.conversations_dir().join(format!("{}.db", cid));
            let _ = rewrite_conversation_db_paths(&db_p, mappings);
            rewrite_brain_text_paths(&paths.brain_dir().join(cid), mappings);
            let done = (idx + 1) as u64;
            if done == 1 || done == total_ids || done % 3 == 0 {
                emit_step(
                    on_progress,
                    "restore",
                    "restore",
                    75.0,
                    98.0,
                    done,
                    total_ids,
                    format!("Đang cập nhật đường dẫn hội thoại ({}/{})", done, total_ids),
                    Some(cid.clone()),
                );
            }
        }
    }

    Ok(())
}

fn restore_merge(
    paths: &AntigravityPaths,
    incoming_agy: &Path,
    plan: &RestoreDryRunPlan,
    _all_in_archive: &HashSet<String>,
    mappings: &[PathMapping],
    on_progress: ProgressCallback<'_>,
) -> Result<(usize, usize, usize, usize)> {
    let to_apply: HashSet<String> = plan
        .will_add
        .iter()
        .chain(plan.will_overwrite.iter())
        .cloned()
        .collect();
    let overwrite_set: HashSet<String> = plan.will_overwrite.iter().cloned().collect();
    let total_apply = to_apply.len().max(1) as u64;

    for (idx, cid) in to_apply.iter().enumerate() {
        // Remove stale WAL/SHM for overwritten conversation DB
        for ext in ["db-wal", "db-shm"] {
            let sidecar = paths.conversations_dir().join(format!("{}.{}", cid, ext));
            if sidecar.exists() {
                let _ = fs::remove_file(sidecar);
            }
        }

        let src_db = incoming_agy.join("conversations").join(format!("{}.db", cid));
        let dst_db = paths.conversations_dir().join(format!("{}.db", cid));
        if src_db.is_file() {
            fs::copy(&src_db, &dst_db)?;
            if !mappings.is_empty() {
                rewrite_conversation_db_paths(&dst_db, mappings)?;
            }
        }

        let src_ann = incoming_agy.join("annotations").join(format!("{}.pbtxt", cid));
        let dst_ann = paths.annotations_dir().join(format!("{}.pbtxt", cid));
        if src_ann.is_file() {
            fs::copy(&src_ann, &dst_ann)?;
        }

        let src_brain = incoming_agy.join("brain").join(cid);
        let dst_brain = paths.brain_dir().join(cid);
        if src_brain.is_dir() {
            if dst_brain.is_dir() {
                fs::remove_dir_all(&dst_brain)?;
            }
            copy_dir_all(&src_brain, &dst_brain)?;
            if !mappings.is_empty() {
                rewrite_brain_text_paths(&dst_brain, mappings);
            }
        }

        let done = (idx + 1) as u64;
        if done == 1 || done == total_apply || done % 3 == 0 {
            emit_step(
                on_progress,
                "restore",
                "restore",
                50.0,
                90.0,
                done,
                total_apply,
                format!("Đang khôi phục dữ liệu hội thoại ({}/{})", done, total_apply),
                Some(cid.clone()),
            );
        }
    }

    // Merge conversation_summaries.db + conversations_fts
    emit_step(
        on_progress,
        "restore",
        "merge",
        90.0,
        96.0,
        1,
        2,
        "Đang hợp nhất conversation_summaries.db & chỉ mục FTS5...",
        None,
    );
    let mut fts_synced = 0;
    let in_sum = incoming_agy.join("conversation_summaries.db");
    if in_sum.is_file() && !to_apply.is_empty() {
        let stats = merge_summaries_db(
            &paths.summaries_db(),
            &in_sum,
            &to_apply,
            &overwrite_set,
            mappings,
        )?;
        fts_synced = stats.fts_chunks_synced;
    }

    // Merge agyhub_summaries_proto.pb
    emit_step(
        on_progress,
        "restore",
        "merge",
        96.0,
        99.0,
        2,
        2,
        "Đang hợp nhất agyhub_summaries_proto.pb...",
        None,
    );
    let in_hub = incoming_agy.join("agyhub_summaries_proto.pb");
    if in_hub.is_file() && !to_apply.is_empty() {
        let existing_bytes = if paths.hub_proto().is_file() {
            Some(fs::read(paths.hub_proto())?)
        } else {
            None
        };
        let incoming_bytes = fs::read(&in_hub)?;
        let merged = merge_hub_summaries_proto(
            existing_bytes.as_deref(),
            &incoming_bytes,
            &to_apply,
            true,
            mappings,
        )?;
        fs::write(paths.hub_proto(), merged)?;
    }

    Ok((
        plan.will_add.len(),
        plan.will_overwrite.len(),
        plan.will_skip.len(),
        fts_synced,
    ))
}

fn restore_ui_state(
    paths: &AntigravityPaths,
    ui_src: &Path,
    mappings: &[PathMapping],
) -> Result<bool> {
    let mut restored = false;
    let sanitized_src = ui_src.join("app_storage.sanitized.json");
    if sanitized_src.is_file() {
        if let Some(dst_app_storage) = paths.app_storage_json() {
            if let Some(parent) = dst_app_storage.parent() {
                fs::create_dir_all(parent)?;
            }
            let incoming_raw = fs::read_to_string(&sanitized_src)?;
            let mut incoming_map: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&incoming_raw)?;

            // Preserve existing auth tokens & active machine-local account state if present!
            if dst_app_storage.is_file() {
                if let Ok(cur_raw) = fs::read_to_string(&dst_app_storage) {
                    if let Ok(mut cur_map) =
                        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&cur_raw)
                    {
                        for (k, v) in incoming_map {
                            if !mappings.is_empty() {
                                if let Some(s) = v.as_str() {
                                    let mapped = apply_path_mappings(s, mappings);
                                    cur_map.insert(k, serde_json::Value::String(mapped));
                                    continue;
                                }
                            }
                            cur_map.insert(k, v);
                        }
                        fs::write(&dst_app_storage, serde_json::to_vec_pretty(&cur_map)?)?;
                        restored = true;
                    }
                }
            } else {
                if !mappings.is_empty() {
                    for (_k, v) in incoming_map.iter_mut() {
                        if let Some(s) = v.as_str() {
                            *v = serde_json::Value::String(apply_path_mappings(s, mappings));
                        }
                    }
                }
                fs::write(&dst_app_storage, serde_json::to_vec_pretty(&incoming_map)?)?;
                restored = true;
            }
        }
    }
    Ok(restored)
}

fn clear_wal_sidecars(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with("-wal") || name.ends_with("-shm") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(src)
                .map_err(|e| BackupError::Path(e.to_string()))?;
            let target = dst.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn rewrite_brain_text_paths(conv_brain: &Path, mappings: &[PathMapping]) {
    if mappings.is_empty() || !conv_brain.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(conv_brain).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext, "jsonl" | "json" | "md") {
            if let Ok(content) = fs::read_to_string(p) {
                let updated = apply_path_mappings(&content, mappings);
                if updated != content {
                    let _ = fs::write(p, updated);
                }
            }
        }
    }
}

fn suggest_cross_os_mappings(
    source_data_dir: &str,
    target_data_dir: &Path,
    ws_roots: &BTreeSet<String>,
    cross_os: bool,
) -> Vec<PathMapping> {
    if !cross_os || source_data_dir.is_empty() {
        return Vec::new();
    }
    let mut suggestions = Vec::new();
    // Derive source home from `<home>/.gemini/antigravity`
    let norm_src = source_data_dir.replace('\\', "/");
    if let Some(src_home) = norm_src.strip_suffix("/.gemini/antigravity") {
        let norm_target = target_data_dir.to_string_lossy().replace('\\', "/");
        if let Some(dst_home) = norm_target.strip_suffix("/.gemini/antigravity") {
            if src_home != dst_home {
                let has_home_ws = ws_roots.iter().any(|w| {
                    w.replace('\\', "/").to_ascii_lowercase().starts_with(&src_home.to_ascii_lowercase())
                });
                if has_home_ws {
                    suggestions.push(PathMapping {
                        from_prefix: src_home.to_string(),
                        to_prefix: dst_home.to_string(),
                    });
                }
            }
        }
    }
    suggestions
}
