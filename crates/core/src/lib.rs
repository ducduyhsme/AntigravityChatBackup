pub mod archive;
pub mod backup;
pub mod cloud;
pub mod error;
pub mod export;
pub mod paths;
pub mod preview;
pub mod process;
pub mod progress;
pub mod proto;
pub mod restore;
pub mod sqlite_ops;

use archive::{inspect_archive, ArchiveInspectResult};
use error::Result;
use paths::AntigravityPaths;
use process::{detect_running_antigravity, RunningStatus};
use serde::{Deserialize, Serialize};
use sqlite_ops::ConversationSummary;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalArchiveEntry {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub encrypted: bool,
    pub conversation_count: Option<usize>,
    pub source_os: Option<String>,
    pub profile: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemOverview {
    pub paths: AntigravityPaths,
    pub data_dir_exists: bool,
    pub running: RunningStatus,
    pub conversations: Vec<ConversationSummary>,
    pub total_db_bytes: u64,
    pub total_brain_bytes: u64,
    pub local_archives: Vec<LocalArchiveEntry>,
}

pub fn scan_system(paths: &AntigravityPaths) -> Result<SystemOverview> {
    let data_dir_exists = paths.data_dir.is_dir();
    let running = detect_running_antigravity(paths);
    let conversations = if data_dir_exists {
        sqlite_ops::list_conversations_from_db(
            &paths.summaries_db(),
            &paths.conversations_dir(),
            &paths.brain_dir(),
        )?
    } else {
        Vec::new()
    };

    let total_db_bytes = conversations.iter().map(|c| c.db_size_bytes).sum();
    let total_brain_bytes = conversations.iter().map(|c| c.brain_size_bytes).sum();
    let local_archives = list_local_archives(&paths.default_backup_dir);

    Ok(SystemOverview {
        paths: paths.clone(),
        data_dir_exists,
        running,
        conversations,
        total_db_bytes,
        total_brain_bytes,
        local_archives,
    })
}

pub fn list_local_archives(backup_dir: &Path) -> Vec<LocalArchiveEntry> {
    let mut list = Vec::new();
    if !backup_dir.is_dir() {
        return list;
    }
    let Ok(entries) = fs::read_dir(backup_dir) else {
        return list;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("agybak") {
            continue;
        }
        let file_name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let modified_dt: chrono::DateTime<chrono::Utc> = meta
            .modified()
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
            .into();
        let encrypted = archive::is_archive_encrypted(&p).unwrap_or(false);

        let inspected: Option<ArchiveInspectResult> = if !encrypted {
            inspect_archive(&p, None).ok()
        } else {
            None
        };

        list.push(LocalArchiveEntry {
            file_name,
            path: p.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            modified_at: modified_dt.to_rfc3339(),
            encrypted,
            conversation_count: inspected.as_ref().map(|i| i.manifest.conversation_count),
            source_os: inspected.as_ref().map(|i| i.manifest.source_os.clone()),
            profile: inspected
                .as_ref()
                .map(|i| format!("{:?}", i.manifest.profile).to_lowercase()),
            note: inspected.and_then(|i| i.manifest.note),
        });
    }
    list.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    list
}
