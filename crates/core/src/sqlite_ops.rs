use crate::error::Result;
use crate::paths::{apply_path_mappings, file_uri_to_display, PathMapping};
use crate::proto::rewrite_proto_paths;
use rusqlite::{params, types::Value, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub conversation_id: String,
    pub title: String,
    pub preview: String,
    pub step_count: i64,
    pub last_modified_time: String,
    pub workspace_uris: Vec<String>,
    pub workspace_display: Vec<String>,
    pub status: String,
    pub source: String,
    pub project_id: String,
    pub group_id: String,
    pub parent_conversation_id: String,
    pub db_size_bytes: u64,
    pub brain_size_bytes: u64,
    pub has_brain: bool,
    pub has_transcript: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct RawSummaryRow {
    pub conversation_id: String,
    pub title: String,
    pub preview: String,
    pub step_count: i64,
    pub last_modified_time: Value,
    pub workspace_uris: String,
    pub status: String,
    pub source: String,
    pub project_id: String,
    pub agent_name: String,
    pub parent_conversation_id: String,
    pub nesting_depth: i64,
    pub battle_id: String,
    pub winning_conversation_id: String,
    pub not_fully_idle: Value,
    pub killed: Value,
    pub last_user_input_time: Value,
    pub last_user_input_step_index: i64,
    pub app_data_dir: String,
    pub raw_summary: Vec<u8>,
    pub group_id: String,
}

#[derive(Debug, Clone, Default)]
pub struct MergeDbStats {
    pub inserted_or_updated: usize,
    pub skipped: usize,
    pub fts_chunks_synced: usize,
}

/// Safely snapshots an active SQLite database (even in WAL mode) into `dst` as a single standalone `.db` file.
pub fn backup_sqlite_file(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }

    let src_conn = Connection::open_with_flags(
        src,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    src_conn.busy_timeout(Duration::from_secs(5))?;

    let mut dst_conn = Connection::open(dst)?;
    dst_conn.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = NORMAL;")?;

    {
        let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)?;
        backup.run_to_completion(256, Duration::from_millis(5), None)?;
    }

    dst_conn.execute_batch("PRAGMA integrity_check;")?;
    Ok(())
}

/// Reads Antigravity App conversation summaries from `conversation_summaries.db`.
/// Filters out entries belonging solely to `antigravity-cli` (when no `.db` exists in `conversations_dir`
/// and `source == 'CORTEX_TRAJECTORY_SOURCE_CLI'`).
pub fn list_conversations_from_db(
    summaries_db: &Path,
    conversations_dir: &Path,
    brain_dir: &Path,
) -> Result<Vec<ConversationSummary>> {
    if !summaries_db.is_file() {
        return Ok(Vec::new());
    }

    let conn = Connection::open_with_flags(
        summaries_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(3))?;

    let mut stmt = conn.prepare(
        "SELECT conversation_id, title, preview, step_count, last_modified_time,
                workspace_uris, status, source, project_id, group_id, parent_conversation_id
         FROM conversation_summaries
         ORDER BY last_modified_time DESC",
    )?;

    let rows = stmt.query_map([], |row| {
        let cid: String = row.get(0)?;
        let title: String = row.get(1)?;
        let preview: String = row.get(2)?;
        let step_count: i64 = row.get(3)?;
        let lmt: Value = row.get(4)?;
        let last_modified_time = value_to_display_string(&lmt);
        let ws_raw: String = row.get(5)?;
        let status: String = row.get(6)?;
        let source: String = row.get(7)?;
        let project_id: String = row.get(8)?;
        let group_id: String = row.get(9)?;
        let parent_conversation_id: String = row.get(10)?;
        Ok((
            cid,
            title,
            preview,
            step_count,
            last_modified_time,
            ws_raw,
            status,
            source,
            project_id,
            group_id,
            parent_conversation_id,
        ))
    })?;

    let mut results = Vec::new();
    for item in rows {
        let (
            cid,
            title,
            preview,
            step_count,
            last_modified_time,
            ws_raw,
            status,
            source,
            project_id,
            group_id,
            parent_conversation_id,
        ) = item?;

        let db_path = conversations_dir.join(format!("{}.db", cid));
        let db_exists = db_path.is_file();
        // Skip CLI-only summaries that do not exist in Antigravity App's conversations/
        if !db_exists && source == "CORTEX_TRAJECTORY_SOURCE_CLI" {
            continue;
        }
        if !db_exists {
            continue;
        }

        let db_size_bytes = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        let conv_brain = brain_dir.join(&cid);
        let has_brain = conv_brain.is_dir();
        let brain_size_bytes = if has_brain {
            dir_size(&conv_brain)
        } else {
            0
        };
        let has_transcript = conv_brain
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl")
            .is_file();

        let workspace_uris = parse_workspace_uris(&ws_raw);
        let workspace_display = workspace_uris
            .iter()
            .map(|u| file_uri_to_display(u))
            .collect();

        results.push(ConversationSummary {
            conversation_id: cid,
            title,
            preview,
            step_count,
            last_modified_time,
            workspace_uris,
            workspace_display,
            status,
            source,
            project_id,
            group_id,
            parent_conversation_id,
            db_size_bytes,
            brain_size_bytes,
            has_brain,
            has_transcript,
        });
    }

    Ok(results)
}

pub fn value_to_display_string(val: &Value) -> String {
    match val {
        Value::Text(s) => s.clone(),
        Value::Integer(i) => i.to_string(),
        Value::Real(f) => f.to_string(),
        _ => String::new(),
    }
}

pub fn parse_workspace_uris(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Vec::new();
    }
    if let Ok(vec) = serde_json::from_str::<Vec<String>>(trimmed) {
        return vec;
    }
    vec![trimmed.to_string()]
}

pub fn rewrite_workspace_uris_json(raw: &str, mappings: &[PathMapping]) -> String {
    if mappings.is_empty() || raw.trim().is_empty() || raw.trim() == "[]" {
        return raw.to_string();
    }
    if let Ok(uris) = serde_json::from_str::<Vec<String>>(raw) {
        let mapped: Vec<String> = uris
            .into_iter()
            .map(|u| apply_path_mappings(&u, mappings))
            .collect();
        return serde_json::to_string(&mapped).unwrap_or_else(|_| raw.to_string());
    }
    apply_path_mappings(raw, mappings)
}

pub fn dir_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Merges selected conversations from `incoming_db` into `target_db` (creating `target_db` if absent
/// by copying `incoming_db` schema), preserving unrelated rows and syncing `conversations_fts` & `conversation_parents`.
pub fn merge_summaries_db(
    target_db: &Path,
    incoming_db: &Path,
    selected_ids: &HashSet<String>,
    overwrite_ids: &HashSet<String>,
    mappings: &[PathMapping],
) -> Result<MergeDbStats> {
    if selected_ids.is_empty() {
        return Ok(MergeDbStats::default());
    }

    if !target_db.is_file() {
        // Initialize target DB schema from incoming DB, clearing all rows so the merge loop
        // inserts every selected conversation cleanly with path-mapping and FTS5 sync applied.
        if let Some(parent) = target_db.parent() {
            fs::create_dir_all(parent)?;
        }
        backup_sqlite_file(incoming_db, target_db)?;
        let conn = Connection::open(target_db)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM conversation_summaries", [])?;
        let _ = tx.execute("DELETE FROM conversation_parents", []);
        let _ = tx.execute("DELETE FROM conversations_fts", []);
        tx.commit()?;
    }

    let in_conn = Connection::open_with_flags(
        incoming_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut out_conn = Connection::open(target_db)?;
    out_conn.busy_timeout(Duration::from_secs(5))?;

    let mut stats = MergeDbStats::default();
    let tx = out_conn.transaction()?;

    let existing_ids: HashSet<String> = {
        let mut s = tx.prepare("SELECT conversation_id FROM conversation_summaries")?;
        let rows = s.query_map([], |r| r.get::<_, String>(0))?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let mut sel_stmt = in_conn.prepare(
        "SELECT conversation_id, title, preview, step_count, last_modified_time, workspace_uris,
                status, source, project_id, agent_name, parent_conversation_id, nesting_depth,
                battle_id, winning_conversation_id, not_fully_idle, killed,
                last_user_input_time, last_user_input_step_index, app_data_dir, raw_summary, group_id
         FROM conversation_summaries WHERE conversation_id = ?1",
    )?;

    let has_fts: bool = tx
        .query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE name = 'conversations_fts'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let in_has_fts: bool = in_conn
        .query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE name = 'conversations_fts'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let mut in_fts_stmt = if in_has_fts {
        Some(in_conn.prepare(
            "SELECT conversation_id, chunk_index, chunk_first_step, chunk_last_step,
                    last_modified_time, step_count, last_step_created_at, archived,
                    user_step_byte_offsets, agent_step_byte_offsets,
                    title, workspace, project, user_body, agent_body
             FROM conversations_fts WHERE conversation_id = ?1",
        )?)
    } else {
        None
    };

    let mut in_parent_stmt = in_conn
        .prepare("SELECT parent_id FROM conversation_parents WHERE conversation_id = ?1")
        .ok();

    for cid in selected_ids {
        let already_exists = existing_ids.contains(cid);
        if already_exists && !overwrite_ids.contains(cid) {
            stats.skipped += 1;
            continue;
        }

        let row_opt: Option<RawSummaryRow> = sel_stmt
            .query_row([cid], |r| {
                Ok(RawSummaryRow {
                    conversation_id: r.get(0)?,
                    title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    preview: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    step_count: r.get(3)?,
                    last_modified_time: r.get(4)?,
                    workspace_uris: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    status: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    source: r.get::<_, Option<String>>(7)?.unwrap_or_default(),
                    project_id: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                    agent_name: r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                    parent_conversation_id: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
                    nesting_depth: r.get(11)?,
                    battle_id: r.get::<_, Option<String>>(12)?.unwrap_or_default(),
                    winning_conversation_id: r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                    not_fully_idle: r.get(14)?,
                    killed: r.get(15)?,
                    last_user_input_time: r.get(16)?,
                    last_user_input_step_index: r.get(17)?,
                    app_data_dir: r.get::<_, Option<String>>(18)?.unwrap_or_default(),
                    raw_summary: r.get::<_, Option<Vec<u8>>>(19)?.unwrap_or_default(),
                    group_id: r.get::<_, Option<String>>(20)?.unwrap_or_default(),
                })
            })
            .ok();

        let Some(row) = row_opt else {
            continue;
        };

        let mapped_ws = rewrite_workspace_uris_json(&row.workspace_uris, mappings);
        let mapped_raw_summary = rewrite_proto_paths(&row.raw_summary, mappings);

        tx.execute(
            "INSERT INTO conversation_summaries (
                conversation_id, title, preview, step_count, last_modified_time, workspace_uris,
                status, source, project_id, agent_name, parent_conversation_id, nesting_depth,
                battle_id, winning_conversation_id, not_fully_idle, killed,
                last_user_input_time, last_user_input_step_index, app_data_dir, raw_summary, group_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21
             )
             ON CONFLICT(conversation_id) DO UPDATE SET
                title = excluded.title,
                preview = excluded.preview,
                step_count = excluded.step_count,
                last_modified_time = excluded.last_modified_time,
                workspace_uris = excluded.workspace_uris,
                status = excluded.status,
                source = excluded.source,
                project_id = excluded.project_id,
                agent_name = excluded.agent_name,
                parent_conversation_id = excluded.parent_conversation_id,
                nesting_depth = excluded.nesting_depth,
                battle_id = excluded.battle_id,
                winning_conversation_id = excluded.winning_conversation_id,
                not_fully_idle = excluded.not_fully_idle,
                killed = excluded.killed,
                last_user_input_time = excluded.last_user_input_time,
                last_user_input_step_index = excluded.last_user_input_step_index,
                app_data_dir = excluded.app_data_dir,
                raw_summary = excluded.raw_summary,
                group_id = excluded.group_id",
            params![
                row.conversation_id,
                row.title,
                row.preview,
                row.step_count,
                row.last_modified_time,
                mapped_ws,
                // Normalize restored running status to IDLE so restored chats aren't stuck spinning
                if row.status == "CASCADE_RUN_STATUS_RUNNING" {
                    "CASCADE_RUN_STATUS_IDLE"
                } else {
                    row.status.as_str()
                },
                row.source,
                row.project_id,
                row.agent_name,
                row.parent_conversation_id,
                row.nesting_depth,
                row.battle_id,
                row.winning_conversation_id,
                row.not_fully_idle,
                row.killed,
                row.last_user_input_time,
                row.last_user_input_step_index,
                row.app_data_dir,
                mapped_raw_summary,
                row.group_id,
            ],
        )?;

        if let Some(ref mut ps) = in_parent_stmt {
            if let Ok(parent_id) = ps.query_row([cid], |r| r.get::<_, String>(0)) {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO conversation_parents (conversation_id, parent_id) VALUES (?1, ?2)",
                    params![cid, parent_id],
                );
            }
        }

        if has_fts {
            tx.execute("DELETE FROM conversations_fts WHERE conversation_id = ?1", [cid])?;
            if let Some(ref mut fs_stmt) = in_fts_stmt {
                let fts_rows = fs_stmt.query_map([cid], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Value>(1)?,
                        r.get::<_, Value>(2)?,
                        r.get::<_, Value>(3)?,
                        r.get::<_, Value>(4)?,
                        r.get::<_, Value>(5)?,
                        r.get::<_, Value>(6)?,
                        r.get::<_, Value>(7)?,
                        r.get::<_, Value>(8)?,
                        r.get::<_, Value>(9)?,
                        r.get::<_, Option<String>>(10)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(11)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(12)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(14)?.unwrap_or_default(),
                    ))
                })?;

                for fr in fts_rows {
                    let (
                        fcid,
                        chunk_index,
                        chunk_first,
                        chunk_last,
                        lmt,
                        sc,
                        lsca,
                        arch,
                        uoff,
                        aoff,
                        title,
                        workspace,
                        project,
                        user_body,
                        agent_body,
                    ) = fr?;
                    let mapped_workspace = apply_path_mappings(&workspace, mappings);
                    tx.execute(
                        "INSERT INTO conversations_fts (
                            conversation_id, chunk_index, chunk_first_step, chunk_last_step,
                            last_modified_time, step_count, last_step_created_at, archived,
                            user_step_byte_offsets, agent_step_byte_offsets,
                            title, workspace, project, user_body, agent_body
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                        params![
                            fcid,
                            chunk_index,
                            chunk_first,
                            chunk_last,
                            lmt,
                            sc,
                            lsca,
                            arch,
                            uoff,
                            aoff,
                            title,
                            mapped_workspace,
                            project,
                            user_body,
                            agent_body
                        ],
                    )?;
                    stats.fts_chunks_synced += 1;
                }
            }
        }

        stats.inserted_or_updated += 1;
    }

    tx.commit()?;
    let _ = out_conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    Ok(stats)
}

/// Rewrites path strings embedded inside Protobuf blobs of a restored conversation `<uuid>.db`.
pub fn rewrite_conversation_db_paths(conv_db: &Path, mappings: &[PathMapping]) -> Result<()> {
    if mappings.is_empty() || !conv_db.is_file() {
        return Ok(());
    }
    let mut conn = Connection::open(conv_db)?;
    let tx = conn.transaction()?;

    let mut rows_to_update: Vec<(i64, Vec<u8>, Vec<u8>)> = Vec::new();
    {
        let mut stmt = tx.prepare("SELECT idx, metadata, step_payload FROM steps")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<Vec<u8>>>(1)?.unwrap_or_default(),
                r.get::<_, Option<Vec<u8>>>(2)?.unwrap_or_default(),
            ))
        })?;
        for r in rows {
            let (idx, meta, payload) = r?;
            let new_meta = rewrite_proto_paths(&meta, mappings);
            let new_payload = rewrite_proto_paths(&payload, mappings);
            if new_meta != meta || new_payload != payload {
                rows_to_update.push((idx, new_meta, new_payload));
            }
        }
    }

    for (idx, new_meta, new_payload) in rows_to_update {
        tx.execute(
            "UPDATE steps SET metadata = ?1, step_payload = ?2 WHERE idx = ?3",
            params![new_meta, new_payload, idx],
        )?;
    }

    tx.commit()?;
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    Ok(())
}
