use crate::archive::inspect_archive;
use crate::backup::{run_backup, BackupOptions, BackupResult};
use crate::error::{BackupError, Result};
use crate::paths::AntigravityPaths;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use rand::RngCore;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::time::{Duration, Instant};

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const GOOGLE_REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const DRIVE_FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";
const DRIVE_FOLDER_NAME: &str = "Antigravity Backups";
const OAUTH_SCOPES: &str = "https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";
const CHUNK_SIZE: usize = 8 * 1024 * 1024; // 8 MiB resumable upload chunks

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAuthStore {
    pub client_id: String,
    pub client_secret: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub user_email: Option<String>,
    pub drive_folder_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub has_oauth_client: bool,
    pub client_id_preview: Option<String>,
    pub connected: bool,
    pub user_email: Option<String>,
    pub drive_folder_id: Option<String>,
    pub auth_file_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudArchiveEntry {
    pub file_id: String,
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub web_view_link: Option<String>,
    pub source_os: Option<String>,
    pub conversation_count: Option<usize>,
    pub profile: Option<String>,
    pub encrypted: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAndUploadResult {
    pub backup: BackupResult,
    pub cloud_file: CloudArchiveEntry,
    pub kept_local_copy: bool,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    expires_in: Option<i64>,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileJson {
    id: String,
    name: String,
    size: Option<String>,
    modified_time: Option<String>,
    web_view_link: Option<String>,
    app_properties: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize)]
struct DriveListJson {
    files: Option<Vec<DriveFileJson>>,
}

pub fn cloud_auth_file_path() -> Result<PathBuf> {
    let base = dirs::config_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| BackupError::Path("Cannot resolve config directory".into()))?;
    Ok(base.join("AntigravityBackup").join("cloud_auth.json"))
}

pub fn load_cloud_store() -> Result<CloudAuthStore> {
    let p = cloud_auth_file_path()?;
    let mut store = if p.is_file() {
        let raw = fs::read_to_string(&p)?;
        serde_json::from_str(&raw)?
    } else {
        CloudAuthStore::default()
    };

    if store.client_id.trim().is_empty() {
        if let Ok(env_id) = std::env::var("AGYBAK_GOOGLE_CLIENT_ID") {
            store.client_id = env_id;
        }
    }
    if store.client_secret.trim().is_empty() {
        if let Ok(env_sec) = std::env::var("AGYBAK_GOOGLE_CLIENT_SECRET") {
            store.client_secret = env_sec;
        }
    }
    Ok(store)
}

pub fn save_cloud_store(store: &CloudAuthStore) -> Result<()> {
    let p = cloud_auth_file_path()?;
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(store)?;
    fs::write(&p, json)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn get_cloud_status() -> Result<CloudStatus> {
    let p = cloud_auth_file_path()?;
    let store = load_cloud_store()?;
    let has_oauth_client = !store.client_id.trim().is_empty();
    let client_id_preview = if has_oauth_client {
        let cid = store.client_id.trim();
        let preview = if cid.len() > 22 {
            format!("{}...{}", &cid[..12], &cid[cid.len() - 10..])
        } else {
            cid.to_string()
        };
        Some(preview)
    } else {
        None
    };

    let connected = store
        .refresh_token
        .as_deref()
        .map(|s| !s.is_empty())
        .unwrap_or(false)
        || store
            .access_token
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);

    Ok(CloudStatus {
        has_oauth_client,
        client_id_preview,
        connected,
        user_email: store.user_email,
        drive_folder_id: store.drive_folder_id,
        auth_file_path: p.to_string_lossy().to_string(),
    })
}

/// Saves OAuth Client credentials from manual input or standard Google Cloud `client_secret_*.json`.
pub fn save_oauth_client_credentials(client_id: &str, client_secret: &str) -> Result<CloudStatus> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err(BackupError::InvalidInput("Google OAuth Client ID cannot be empty".into()));
    }
    let mut store = load_cloud_store()?;
    store.client_id = cid.to_string();
    store.client_secret = client_secret.trim().to_string();
    save_cloud_store(&store)?;
    get_cloud_status()
}

pub fn import_google_client_secret_json(json_str: &str) -> Result<CloudStatus> {
    let val: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| BackupError::Cloud(format!("Invalid Google client JSON: {}", e)))?;
    let node = val
        .get("installed")
        .or_else(|| val.get("web"))
        .unwrap_or(&val);
    let cid = node
        .get("client_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| BackupError::Cloud("Missing 'client_id' in Google OAuth JSON".into()))?;
    let csec = node
        .get("client_secret")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    save_oauth_client_credentials(cid, csec)
}

/// Runs interactive OAuth 2.0 loopback flow in the user's browser and saves refresh_token persistently.
pub fn login_google_drive(
    client_id_override: Option<&str>,
    client_secret_override: Option<&str>,
) -> Result<CloudStatus> {
    let mut store = load_cloud_store()?;
    if let Some(cid) = client_id_override.map(str::trim).filter(|s| !s.is_empty()) {
        store.client_id = cid.to_string();
    }
    if let Some(csec) = client_secret_override.map(str::trim).filter(|s| !s.is_empty()) {
        store.client_secret = csec.to_string();
    }
    if store.client_id.trim().is_empty() {
        return Err(BackupError::Cloud(
            "Chưa cấu hình Google OAuth Client ID. Hãy nhập Client ID hoặc import file client_secret_*.json.".into(),
        ));
    }

    // Bind ephemeral localhost callback port
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| BackupError::Cloud(format!("Cannot bind local OAuth callback port: {}", e)))?;
    let port = listener
        .local_addr()
        .map_err(|e| BackupError::Cloud(e.to_string()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{}/callback", port);

    // PKCE + CSRF state
    let mut verifier_bytes = [0u8; 32];
    let mut state_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let state = URL_SAFE_NO_PAD.encode(state_bytes);
    let challenge_digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(challenge_digest);

    let mut auth_url = url::Url::parse(GOOGLE_AUTH_URL)
        .map_err(|e| BackupError::Cloud(e.to_string()))?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &store.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", OAUTH_SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", &state)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    open_browser(auth_url.as_str())?;

    let code = wait_for_oauth_callback(&listener, &state, Duration::from_secs(180))?;

    // Exchange code for access_token + refresh_token
    let http = build_http_client()?;
    let mut form = vec![
        ("code", code.as_str()),
        ("client_id", store.client_id.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", code_verifier.as_str()),
    ];
    if !store.client_secret.trim().is_empty() {
        form.push(("client_secret", store.client_secret.as_str()));
    }

    let token_resp = http
        .post(GOOGLE_TOKEN_URL)
        .form(&form)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Token exchange failed: {}", e)))?;

    if !token_resp.status().is_success() {
        let body = token_resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!("Google OAuth token error: {}", body)));
    }

    let tok: GoogleTokenResponse = token_resp
        .json()
        .map_err(|e| BackupError::Cloud(format!("Invalid token JSON: {}", e)))?;

    let expires_in = tok.expires_in.unwrap_or(3600);
    store.access_token = Some(tok.access_token.clone());
    if let Some(rt) = tok.refresh_token.filter(|s| !s.is_empty()) {
        store.refresh_token = Some(rt);
    }
    store.expires_at = Some(Utc::now().timestamp() + expires_in);

    // Fetch user email
    if let Ok(ui_resp) = http
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(&tok.access_token)
        .send()
    {
        if ui_resp.status().is_success() {
            if let Ok(info) = ui_resp.json::<GoogleUserInfo>() {
                store.user_email = info.email;
            }
        }
    }

    // Ensure "Antigravity Backups" folder exists right away
    let folder_id = ensure_drive_folder(&http, &tok.access_token, store.drive_folder_id.as_deref())?;
    store.drive_folder_id = Some(folder_id);
    save_cloud_store(&store)?;

    get_cloud_status()
}

pub fn logout_google_drive() -> Result<CloudStatus> {
    let mut store = load_cloud_store()?;
    if let Some(tok) = store.refresh_token.as_deref().or(store.access_token.as_deref()) {
        if let Ok(http) = build_http_client() {
            let _ = http.post(GOOGLE_REVOKE_URL).form(&[("token", tok)]).send();
        }
    }
    store.access_token = None;
    store.refresh_token = None;
    store.expires_at = None;
    store.user_email = None;
    store.drive_folder_id = None;
    save_cloud_store(&store)?;
    get_cloud_status()
}

/// Ensures we have a fresh valid `access_token` using persisted `refresh_token` when expired.
fn get_valid_session() -> Result<(Client, CloudAuthStore, String)> {
    let mut store = load_cloud_store()?;
    let http = build_http_client()?;

    let now = Utc::now().timestamp();
    let token_valid = store
        .access_token
        .as_deref()
        .map(|s| !s.is_empty())
        .unwrap_or(false)
        && store.expires_at.map(|exp| now + 60 < exp).unwrap_or(false);

    if token_valid {
        let tok = store.access_token.clone().unwrap();
        return Ok((http, store, tok));
    }

    let refresh_tok = store
        .refresh_token
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            BackupError::Cloud("Chưa đăng nhập Google Drive hoặc phiên đăng nhập đã hết hạn.".into())
        })?;

    let mut form = vec![
        ("client_id", store.client_id.as_str()),
        ("refresh_token", refresh_tok.as_str()),
        ("grant_type", "refresh_token"),
    ];
    if !store.client_secret.trim().is_empty() {
        form.push(("client_secret", store.client_secret.as_str()));
    }

    let resp = http
        .post(GOOGLE_TOKEN_URL)
        .form(&form)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Refresh token request failed: {}", e)))?;

    if !resp.status().is_success() {
        let body = resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!(
            "Không thể làm mới token Google Drive (hãy đăng nhập lại): {}",
            body
        )));
    }

    let tok: GoogleTokenResponse = resp
        .json()
        .map_err(|e| BackupError::Cloud(format!("Invalid refresh JSON: {}", e)))?;

    let new_token = tok.access_token.clone();
    store.access_token = Some(new_token.clone());
    store.expires_at = Some(Utc::now().timestamp() + tok.expires_in.unwrap_or(3600));
    if let Some(rt) = tok.refresh_token.filter(|s| !s.is_empty()) {
        store.refresh_token = Some(rt);
    }
    save_cloud_store(&store)?;

    Ok((http, store, new_token))
}

fn ensure_drive_folder(
    http: &Client,
    access_token: &str,
    cached_id: Option<&str>,
) -> Result<String> {
    if let Some(fid) = cached_id.filter(|s| !s.is_empty()) {
        let check_url = format!("{}/{}?fields=id,trashed", DRIVE_FILES_URL, fid);
        if let Ok(r) = http.get(&check_url).bearer_auth(access_token).send() {
            if r.status().is_success() {
                if let Ok(val) = r.json::<serde_json::Value>() {
                    if val.get("trashed").and_then(|v| v.as_bool()) != Some(true) {
                        return Ok(fid.to_string());
                    }
                }
            }
        }
    }

    let query = format!(
        "name = '{}' and mimeType = 'application/vnd.google-apps.folder' and trashed = false",
        DRIVE_FOLDER_NAME
    );
    let resp = http
        .get(DRIVE_FILES_URL)
        .bearer_auth(access_token)
        .query(&[("q", query.as_str()), ("fields", "files(id,name)")])
        .send()
        .map_err(|e| BackupError::Cloud(format!("Drive folder query failed: {}", e)))?;

    if resp.status().is_success() {
        if let Ok(list) = resp.json::<DriveListJson>() {
            if let Some(first) = list.files.and_then(|mut f| f.drain(..).next()) {
                return Ok(first.id);
            }
        }
    }

    // Create dedicated folder
    let body = serde_json::json!({
        "name": DRIVE_FOLDER_NAME,
        "mimeType": "application/vnd.google-apps.folder"
    });
    let create_resp = http
        .post(DRIVE_FILES_URL)
        .bearer_auth(access_token)
        .query(&[("fields", "id")])
        .json(&body)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Drive folder creation failed: {}", e)))?;

    if !create_resp.status().is_success() {
        let err_txt = create_resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!(
            "Failed to create Drive folder '{}': {}",
            DRIVE_FOLDER_NAME, err_txt
        )));
    }

    let created: serde_json::Value = create_resp
        .json()
        .map_err(|e| BackupError::Cloud(e.to_string()))?;
    created
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| BackupError::Cloud("Missing id in folder create response".into()))
}

pub fn upload_archive_to_drive(
    archive_path: &Path,
    password: Option<&str>,
) -> Result<CloudArchiveEntry> {
    if !archive_path.is_file() {
        return Err(BackupError::InvalidInput(format!(
            "Archive not found: {}",
            archive_path.display()
        )));
    }

    let (http, mut store, access_token) = get_valid_session()?;
    let folder_id = ensure_drive_folder(&http, &access_token, store.drive_folder_id.as_deref())?;
    if store.drive_folder_id.as_deref() != Some(&folder_id) {
        store.drive_folder_id = Some(folder_id.clone());
        save_cloud_store(&store)?;
    }

    let file_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup.agybak")
        .to_string();
    let total_size = fs::metadata(archive_path)?.len();

    let mut app_props = serde_json::Map::new();
    if let Ok(info) = inspect_archive(archive_path, password) {
        app_props.insert("sourceOs".into(), info.manifest.source_os.into());
        app_props.insert(
            "conversationCount".into(),
            info.manifest.conversation_count.to_string().into(),
        );
        app_props.insert(
            "profile".into(),
            format!("{:?}", info.manifest.profile).to_lowercase().into(),
        );
        app_props.insert("encrypted".into(), info.encrypted.to_string().into());
        if let Some(note) = info.manifest.note {
            app_props.insert("note".into(), note.chars().take(100).collect::<String>().into());
        }
    } else if crate::archive::is_archive_encrypted(archive_path).unwrap_or(false) {
        app_props.insert("encrypted".into(), "true".into());
    }

    // 1. Initiate Resumable Upload Session
    let metadata = serde_json::json!({
        "name": file_name,
        "parents": [folder_id],
        "appProperties": app_props,
    });

    let init_resp = http
        .post(DRIVE_UPLOAD_URL)
        .bearer_auth(&access_token)
        .query(&[
            ("uploadType", "resumable"),
            ("fields", "id,name,size,modifiedTime,webViewLink,appProperties"),
        ])
        .header("X-Upload-Content-Type", "application/octet-stream")
        .header("X-Upload-Content-Length", total_size.to_string())
        .json(&metadata)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Resumable upload init failed: {}", e)))?;

    if !init_resp.status().is_success() {
        let err_txt = init_resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!(
            "Drive upload init error: {}",
            err_txt
        )));
    }

    let session_uri = init_resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| BackupError::Cloud("Missing resumable upload Location header".into()))?
        .to_string();

    // 2. Stream file in 8 MiB chunks
    let mut file = File::open(archive_path)?;
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut offset: u64 = 0;
    let mut final_file: Option<DriveFileJson> = None;

    while offset < total_size || total_size == 0 {
        let n = if total_size == 0 {
            0
        } else {
            file.read(&mut buf)?
        };
        if n == 0 && total_size > 0 {
            break;
        }
        let end = if total_size == 0 { 0 } else { offset + (n as u64) - 1 };
        let range = if total_size == 0 {
            "bytes */0".to_string()
        } else {
            format!("bytes {}-{}/{}", offset, end, total_size)
        };

        let chunk_resp = http
            .put(&session_uri)
            .header("Content-Range", range)
            .header("Content-Type", "application/octet-stream")
            .body(buf[..n].to_vec())
            .send()
            .map_err(|e| BackupError::Cloud(format!("Chunk upload failed at {}: {}", offset, e)))?;

        let status = chunk_resp.status().as_u16();
        if status == 200 || status == 201 {
            final_file = Some(
                chunk_resp
                    .json()
                    .map_err(|e| BackupError::Cloud(format!("Invalid upload response: {}", e)))?,
            );
            break;
        } else if status == 308 {
            offset += n as u64;
        } else {
            let err_txt = chunk_resp.text().unwrap_or_default();
            return Err(BackupError::Cloud(format!(
                "Drive chunk upload error ({}): {}",
                status, err_txt
            )));
        }

        if total_size == 0 {
            break;
        }
    }

    let df = final_file.ok_or_else(|| {
        BackupError::Cloud("Upload finished without Drive file metadata response".into())
    })?;
    Ok(drive_json_to_entry(df))
}

pub fn list_drive_archives() -> Result<Vec<CloudArchiveEntry>> {
    let (http, mut store, access_token) = get_valid_session()?;
    let folder_id = ensure_drive_folder(&http, &access_token, store.drive_folder_id.as_deref())?;
    if store.drive_folder_id.as_deref() != Some(&folder_id) {
        store.drive_folder_id = Some(folder_id.clone());
        save_cloud_store(&store)?;
    }

    let query = format!(
        "'{}' in parents and trashed = false and name contains '.agybak'",
        folder_id
    );
    let resp = http
        .get(DRIVE_FILES_URL)
        .bearer_auth(&access_token)
        .query(&[
            ("q", query.as_str()),
            ("orderBy", "modifiedTime desc"),
            ("pageSize", "100"),
            (
                "fields",
                "files(id,name,size,modifiedTime,webViewLink,appProperties)",
            ),
        ])
        .send()
        .map_err(|e| BackupError::Cloud(format!("Drive list failed: {}", e)))?;

    if !resp.status().is_success() {
        let err_txt = resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!("Drive list error: {}", err_txt)));
    }

    let list: DriveListJson = resp
        .json()
        .map_err(|e| BackupError::Cloud(format!("Invalid Drive list JSON: {}", e)))?;
    Ok(list
        .files
        .unwrap_or_default()
        .into_iter()
        .map(drive_json_to_entry)
        .collect())
}

pub fn download_drive_archive(file_id: &str, dest_path: &Path) -> Result<PathBuf> {
    let (http, _store, access_token) = get_valid_session()?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let url = format!("{}/{}?alt=media", DRIVE_FILES_URL, file_id);
    let mut resp = http
        .get(&url)
        .bearer_auth(&access_token)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Drive download failed: {}", e)))?;

    if !resp.status().is_success() {
        let err_txt = resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!(
            "Drive download error: {}",
            err_txt
        )));
    }

    let tmp_path = dest_path.with_extension("agybak.part");
    {
        let mut out = File::create(&tmp_path)?;
        std::io::copy(&mut resp, &mut out)?;
        out.flush()?;
    }
    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&tmp_path, dest_path)?;
    Ok(dest_path.to_path_buf())
}

pub fn delete_drive_archive(file_id: &str) -> Result<()> {
    let (http, _store, access_token) = get_valid_session()?;
    let url = format!("{}/{}", DRIVE_FILES_URL, file_id);
    let resp = http
        .delete(&url)
        .bearer_auth(&access_token)
        .send()
        .map_err(|e| BackupError::Cloud(format!("Drive delete failed: {}", e)))?;
    if !resp.status().is_success() {
        let err_txt = resp.text().unwrap_or_default();
        return Err(BackupError::Cloud(format!("Drive delete error: {}", err_txt)));
    }
    Ok(())
}

/// Runs full local backup pipeline and automatically uploads the `.agybak` archive to Google Drive.
pub fn backup_and_upload(
    paths: &AntigravityPaths,
    options: &BackupOptions,
    keep_local_copy: bool,
) -> Result<BackupAndUploadResult> {
    // Ensure Google session is valid BEFORE spending time creating a multi-GB snapshot
    let _ = get_valid_session()?;

    let backup = run_backup(paths, options)?;
    let arch_path = PathBuf::from(&backup.archive_path);
    let cloud_file = upload_archive_to_drive(&arch_path, options.password.as_deref())?;

    if !keep_local_copy {
        let _ = fs::remove_file(&arch_path);
    }

    Ok(BackupAndUploadResult {
        backup,
        cloud_file,
        kept_local_copy: keep_local_copy,
    })
}

fn drive_json_to_entry(df: DriveFileJson) -> CloudArchiveEntry {
    let props = df.app_properties.unwrap_or_default();
    CloudArchiveEntry {
        file_id: df.id,
        name: df.name,
        size_bytes: df.size.and_then(|s| s.parse::<u64>().ok()).unwrap_or(0),
        modified_at: df.modified_time.unwrap_or_default(),
        web_view_link: df.web_view_link,
        source_os: props.get("sourceOs").cloned(),
        conversation_count: props
            .get("conversationCount")
            .and_then(|s| s.parse::<usize>().ok()),
        profile: props.get("profile").cloned(),
        encrypted: props.get("encrypted").map(|v| v == "true").unwrap_or(false),
        note: props.get("note").cloned(),
    }
}

fn build_http_client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| BackupError::Cloud(format!("HTTP client error: {}", e)))
}

fn open_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        // Use ShellExecuteW directly so cmd.exe never splits URL query parameters on `&`
        let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
        let file: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect();
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if res <= 32 {
            return Err(BackupError::Cloud(format!(
                "Failed to launch browser (ShellExecuteW code {})",
                res
            )));
        }
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| BackupError::Cloud(format!("Failed to launch browser: {}", e)))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| BackupError::Cloud(format!("Failed to launch browser: {}", e)))?;
    }
    Ok(())
}

fn wait_for_oauth_callback(
    listener: &TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| BackupError::Cloud(e.to_string()))?;
    let start = Instant::now();

    loop {
        if start.elapsed() > timeout {
            return Err(BackupError::Cloud(
                "Hết thời gian chờ đăng nhập Google (180s). Vui lòng thử lại.".into(),
            ));
        }
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut req_buf = [0u8; 8192];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");

                // Ignore favicon requests
                if path.starts_with("/favicon") {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    continue;
                }

                let full_url = format!("http://127.0.0.1{}", path);
                let parsed = url::Url::parse(&full_url)
                    .map_err(|e| BackupError::Cloud(format!("Bad callback URL: {}", e)))?;

                let mut code: Option<String> = None;
                let mut state: Option<String> = None;
                let mut err: Option<String> = None;
                for (k, v) in parsed.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "state" => state = Some(v.into_owned()),
                        "error" => err = Some(v.into_owned()),
                        _ => {}
                    }
                }

                if let Some(e_msg) = err {
                    let html = oauth_html_page(false, &format!("Đăng nhập bị từ chối: {}", e_msg));
                    let _ = write_http_html(&mut stream, &html);
                    return Err(BackupError::Cloud(format!("Google OAuth denied: {}", e_msg)));
                }
                if state.as_deref() != Some(expected_state) {
                    let html = oauth_html_page(false, "CSRF state không khớp. Vui lòng thử lại.");
                    let _ = write_http_html(&mut stream, &html);
                    return Err(BackupError::Cloud("OAuth state mismatch".into()));
                }
                if let Some(c) = code {
                    let html = oauth_html_page(
                        true,
                        "Đã kết nối Google Drive thành công! Bạn có thể đóng tab này và quay lại ứng dụng Antigravity Backup.",
                    );
                    let _ = write_http_html(&mut stream, &html);
                    return Ok(c);
                }

                let html = oauth_html_page(false, "Thiếu authorization code từ Google.");
                let _ = write_http_html(&mut stream, &html);
                return Err(BackupError::Cloud("Missing authorization code".into()));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => return Err(BackupError::Cloud(e.to_string())),
        }
    }
}

fn write_http_html(stream: &mut std::net::TcpStream, html: &str) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}

fn oauth_html_page(ok: bool, message: &str) -> String {
    let color = if ok { "#34d399" } else { "#fb7185" };
    let title = if ok { "Kết nối thành công" } else { "Kết nối thất bại" };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>{title}</title></head>
<body style="margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0b0d12;color:#f1f5f9;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;">
<div style="max-width:440px;padding:28px 32px;border-radius:16px;background:#121620;border:1px solid rgba(255,255,255,0.1);text-align:center;">
<div style="font-size:18px;font-weight:600;color:{color};margin-bottom:10px;">{title}</div>
<div style="font-size:14px;line-height:1.6;color:#cbd5e1;">{message}</div>
</div></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_google_installed_client_secret_json() {
        let sample = r#"{
            "installed": {
                "client_id": "123456-abc.apps.googleusercontent.com",
                "project_id": "my-proj",
                "auth_uri": "https://accounts.google.com/o/oauth2/auth",
                "token_uri": "https://oauth2.googleapis.com/token",
                "client_secret": "GOCSPX-exampleSecret",
                "redirect_uris": ["http://localhost"]
            }
        }"#;
        let val: serde_json::Value = serde_json::from_str(sample).unwrap();
        let node = val.get("installed").unwrap();
        assert_eq!(
            node.get("client_id").unwrap().as_str().unwrap(),
            "123456-abc.apps.googleusercontent.com"
        );
        assert_eq!(
            node.get("client_secret").unwrap().as_str().unwrap(),
            "GOCSPX-exampleSecret"
        );
    }
}
