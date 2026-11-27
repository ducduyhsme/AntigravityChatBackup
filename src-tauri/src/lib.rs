use agybak_core::archive::{
    extract_conversation_for_preview, inspect_archive, ArchiveInspectResult,
};
use agybak_core::backup::{run_backup, BackupOptions, BackupResult};
use agybak_core::export::{export_conversation, ExportFormat};
use agybak_core::paths::AntigravityPaths;
use agybak_core::preview::{load_conversation_preview, ConversationPreview};
use agybak_core::restore::{execute_restore, plan_restore, RestoreDryRunPlan, RestoreOptions, RestoreResult};
use agybak_core::{scan_system, SystemOverview};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn resolve_paths(
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
) -> Result<AntigravityPaths, String> {
    let mut paths = AntigravityPaths::detect().map_err(|e| e.to_string())?;
    if let Some(d) = custom_data_dir.filter(|s| !s.trim().is_empty()) {
        paths.data_dir = PathBuf::from(d);
    }
    if let Some(b) = custom_backup_dir.filter(|s| !s.trim().is_empty()) {
        paths.default_backup_dir = PathBuf::from(b);
    }
    Ok(paths)
}

#[tauri::command]
async fn cmd_scan_system(
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
) -> Result<SystemOverview, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        scan_system(&paths).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_preview_live_conversation(
    custom_data_dir: Option<String>,
    conversation_id: String,
) -> Result<ConversationPreview, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, None)?;
        load_conversation_preview(&paths.data_dir, &conversation_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_inspect_archive(
    archive_path: String,
    password: Option<String>,
) -> Result<ArchiveInspectResult, String> {
    tokio::task::spawn_blocking(move || {
        inspect_archive(&PathBuf::from(archive_path), password.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_preview_archive_conversation(
    archive_path: String,
    password: Option<String>,
    conversation_id: String,
) -> Result<ConversationPreview, String> {
    tokio::task::spawn_blocking(move || {
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        extract_conversation_for_preview(
            &PathBuf::from(archive_path),
            &conversation_id,
            tmp.path(),
            password.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        load_conversation_preview(tmp.path(), &conversation_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_create_backup(
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: BackupOptions,
) -> Result<BackupResult, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        run_backup(&paths, &options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_plan_restore(
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: RestoreOptions,
) -> Result<RestoreDryRunPlan, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        plan_restore(&paths, &options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_execute_restore(
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: RestoreOptions,
) -> Result<RestoreResult, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        execute_restore(&paths, &options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_export_conversation(
    custom_data_dir: Option<String>,
    archive_path: Option<String>,
    password: Option<String>,
    conversation_id: String,
    format: ExportFormat,
    output_file: String,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, None)?;
        let arch_pb = archive_path.map(PathBuf::from);
        export_conversation(
            arch_pb.as_deref(),
            password.as_deref(),
            &paths,
            &conversation_id,
            format,
            &PathBuf::from(output_file),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_delete_archive(archive_path: String) -> Result<(), String> {
    let p = PathBuf::from(&archive_path);
    if p.extension().and_then(|e| e.to_str()) != Some("agybak") {
        return Err("Refusing to delete non-.agybak file".into());
    }
    fs::remove_file(&p).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_open_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&p)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&p)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&p)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            cmd_scan_system,
            cmd_preview_live_conversation,
            cmd_inspect_archive,
            cmd_preview_archive_conversation,
            cmd_create_backup,
            cmd_plan_restore,
            cmd_execute_restore,
            cmd_export_conversation,
            cmd_delete_archive,
            cmd_open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
