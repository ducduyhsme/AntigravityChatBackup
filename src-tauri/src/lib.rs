use agybak_core::archive::{
    extract_conversation_for_preview, inspect_archive, ArchiveInspectResult,
};
use agybak_core::backup::{run_backup_with_progress, BackupOptions, BackupResult};
use agybak_core::cloud::{
    backup_and_upload_with_progress, delete_drive_archive, download_drive_archive_with_progress,
    get_cloud_status, import_google_client_secret_json, list_drive_archives, login_google_drive,
    logout_google_drive, save_oauth_client_credentials, upload_archive_to_drive_with_progress,
    BackupAndUploadResult, CloudArchiveEntry, CloudStatus,
};
use agybak_core::export::{export_conversation, ExportFormat};
use agybak_core::paths::AntigravityPaths;
use agybak_core::preview::{load_conversation_preview, ConversationPreview};
use agybak_core::restore::{
    execute_restore_with_progress, plan_restore, RestoreDryRunPlan, RestoreOptions, RestoreResult,
};
use agybak_core::{scan_system, SystemOverview};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tauri::Emitter;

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
    app: tauri::AppHandle,
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: BackupOptions,
) -> Result<BackupResult, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        run_backup_with_progress(&paths, &options, &|p| {
            let _ = app.emit("agybak://progress", &p);
        })
        .map_err(|e| e.to_string())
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
    app: tauri::AppHandle,
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: RestoreOptions,
) -> Result<RestoreResult, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        execute_restore_with_progress(&paths, &options, &|p| {
            let _ = app.emit("agybak://progress", &p);
        })
        .map_err(|e| e.to_string())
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

#[tauri::command]
async fn cmd_cloud_status() -> Result<CloudStatus, String> {
    tokio::task::spawn_blocking(move || get_cloud_status().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_save_oauth_client(
    client_id: String,
    client_secret: String,
) -> Result<CloudStatus, String> {
    tokio::task::spawn_blocking(move || {
        save_oauth_client_credentials(&client_id, &client_secret).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_import_client_json(json_path: String) -> Result<CloudStatus, String> {
    tokio::task::spawn_blocking(move || {
        let raw = fs::read_to_string(&json_path).map_err(|e| e.to_string())?;
        import_google_client_secret_json(&raw).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_login(
    client_id: Option<String>,
    client_secret: Option<String>,
) -> Result<CloudStatus, String> {
    tokio::task::spawn_blocking(move || {
        login_google_drive(client_id.as_deref(), client_secret.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_logout() -> Result<CloudStatus, String> {
    tokio::task::spawn_blocking(move || logout_google_drive().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_list_archives() -> Result<Vec<CloudArchiveEntry>, String> {
    tokio::task::spawn_blocking(move || list_drive_archives().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_upload_existing(
    app: tauri::AppHandle,
    archive_path: String,
    password: Option<String>,
) -> Result<CloudArchiveEntry, String> {
    tokio::task::spawn_blocking(move || {
        upload_archive_to_drive_with_progress(&PathBuf::from(archive_path), password.as_deref(), &|p| {
            let _ = app.emit("agybak://progress", &p);
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_backup_and_upload(
    app: tauri::AppHandle,
    custom_data_dir: Option<String>,
    custom_backup_dir: Option<String>,
    options: BackupOptions,
    keep_local_copy: bool,
) -> Result<BackupAndUploadResult, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(custom_data_dir, custom_backup_dir)?;
        backup_and_upload_with_progress(&paths, &options, keep_local_copy, &|p| {
            let _ = app.emit("agybak://progress", &p);
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_download_archive(
    app: tauri::AppHandle,
    file_id: String,
    file_name: String,
    custom_backup_dir: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let paths = resolve_paths(None, custom_backup_dir)?;
        let safe_name = PathBuf::from(&file_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("cloud-backup.agybak")
            .to_string();
        let dest = paths.default_backup_dir.join(safe_name);
        let saved = download_drive_archive_with_progress(&file_id, &dest, &|p| {
            let _ = app.emit("agybak://progress", &p);
        })
        .map_err(|e| e.to_string())?;
        Ok(saved.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_cloud_delete_archive(file_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || delete_drive_archive(&file_id).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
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
            cmd_cloud_status,
            cmd_cloud_save_oauth_client,
            cmd_cloud_import_client_json,
            cmd_cloud_login,
            cmd_cloud_logout,
            cmd_cloud_list_archives,
            cmd_cloud_upload_existing,
            cmd_cloud_backup_and_upload,
            cmd_cloud_download_archive,
            cmd_cloud_delete_archive,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
