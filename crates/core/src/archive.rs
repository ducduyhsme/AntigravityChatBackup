use crate::error::{BackupError, Result};
use crate::progress::{emit_step, noop_progress, ProgressCallback};
use crate::sqlite_ops::ConversationSummary;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

pub const ARCHIVE_FORMAT_VERSION: u32 = 1;
const ENCRYPTED_MAGIC: &[u8; 8] = b"AGYBAK1\x00";
const FLAG_ENCRYPTED: u8 = 0x01;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BackupProfile {
    Lite,
    Standard,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveManifest {
    pub format_version: u32,
    pub created_at: String,
    pub source_os: String,
    pub source_hostname: String,
    pub source_data_dir: String,
    pub profile: BackupProfile,
    pub includes_ui_layout: bool,
    pub encrypted: bool,
    pub note: Option<String>,
    pub conversation_count: usize,
    pub total_uncompressed_bytes: u64,
    /// Relative path inside `payloads/` -> SHA-256 hex digest
    pub file_hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCatalog {
    pub conversations: Vec<ConversationSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInspectResult {
    pub archive_path: String,
    pub archive_size_bytes: u64,
    pub encrypted: bool,
    pub manifest: ArchiveManifest,
    pub catalog: ArchiveCatalog,
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn is_archive_encrypted(path: &Path) -> Result<bool> {
    let mut file = File::open(path)?;
    let mut hdr = [0u8; 9];
    let n = file.read(&mut hdr)?;
    Ok(n >= 9 && &hdr[..8] == ENCRYPTED_MAGIC && (hdr[8] & FLAG_ENCRYPTED) != 0)
}

/// Writes `staging_dir` (containing `manifest.json`, `index/catalog.json`, `payloads/...`)
/// into `output_path` atomically as `.tar.zst`, optionally wrapped in AES-256-GCM.
pub fn write_archive(
    staging_dir: &Path,
    output_path: &Path,
    password: Option<&str>,
) -> Result<u64> {
    write_archive_with_progress(staging_dir, output_path, password, &noop_progress)
}

pub fn write_archive_with_progress(
    staging_dir: &Path,
    output_path: &Path,
    password: Option<&str>,
    on_progress: ProgressCallback<'_>,
) -> Result<u64> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_tar_zst = tempfile::NamedTempFile::new_in(
        output_path.parent().unwrap_or_else(|| Path::new(".")),
    )?;

    {
        let encoder = zstd::Encoder::new(tmp_tar_zst.as_file(), 6)?;
        let mut tar_builder = tar::Builder::new(encoder);

        // Append manifest.json and index/catalog.json FIRST for fast inspection
        let manifest_path = staging_dir.join("manifest.json");
        let catalog_path = staging_dir.join("index").join("catalog.json");
        tar_builder.append_path_with_name(&manifest_path, "manifest.json")?;
        tar_builder.append_path_with_name(&catalog_path, "index/catalog.json")?;

        let payloads_dir = staging_dir.join("payloads");
        if payloads_dir.is_dir() {
            let mut files: Vec<PathBuf> = walkdir::WalkDir::new(&payloads_dir)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| e.into_path())
                .collect();
            files.sort();

            let total_files = files.len() as u64;
            let step_interval = (total_files / 40).max(1);
            for (idx, file_path) in files.iter().enumerate() {
                let rel = file_path
                    .strip_prefix(staging_dir)
                    .map_err(|e| BackupError::Path(e.to_string()))?;
                let tar_name = rel.to_string_lossy().replace('\\', "/");
                tar_builder.append_path_with_name(file_path, &tar_name)?;

                let done = (idx + 1) as u64;
                if done == 1 || done == total_files || done % step_interval == 0 {
                    emit_step(
                        on_progress,
                        "backup",
                        "pack",
                        0.0,
                        90.0,
                        done,
                        total_files,
                        format!("Đang nén .agybak ({}/{} file)", done, total_files),
                        Some(tar_name),
                    );
                }
            }
        }

        let encoder = tar_builder.into_inner()?;
        encoder.finish()?;
    }

    let tmp_out_path = output_path.with_extension("agybak.tmp");
    if let Some(pw) = password.filter(|s| !s.is_empty()) {
        emit_step(
            on_progress,
            "backup",
            "encrypt",
            90.0,
            98.0,
            1,
            2,
            "Đang mã hóa gói backup (AES-256-GCM + Argon2id)...",
            None,
        );
        let compressed_bytes = fs::read(tmp_tar_zst.path())?;
        let encrypted_blob = encrypt_bytes(&compressed_bytes, pw)?;
        fs::write(&tmp_out_path, encrypted_blob)?;
        fs::rename(&tmp_out_path, output_path)?;
    } else {
        emit_step(
            on_progress,
            "backup",
            "pack",
            90.0,
            98.0,
            1,
            1,
            "Đang hoàn tất ghi file .agybak...",
            None,
        );
        fs::copy(tmp_tar_zst.path(), &tmp_out_path)?;
        fs::rename(&tmp_out_path, output_path)?;
    }

    Ok(fs::metadata(output_path)?.len())
}

/// Opens an archive (decrypting if encrypted) into a readable temporary `.tar.zst` file if needed,
/// and reads `manifest.json` + `index/catalog.json` quickly without unpacking payloads.
pub fn inspect_archive(archive_path: &Path, password: Option<&str>) -> Result<ArchiveInspectResult> {
    if !archive_path.is_file() {
        return Err(BackupError::InvalidInput(format!(
            "Archive does not exist: {}",
            archive_path.display()
        )));
    }
    let archive_size_bytes = fs::metadata(archive_path)?.len();
    let encrypted = is_archive_encrypted(archive_path)?;
    let decoded_tmp = open_tar_zst_stream(archive_path, password)?;

    let file = File::open(decoded_tmp.path())?;
    let decoder = zstd::Decoder::new(BufReader::new(file))?;
    let mut archive = tar::Archive::new(decoder);

    let mut manifest: Option<ArchiveManifest> = None;
    let mut catalog: Option<ArchiveCatalog> = None;

    for entry in archive.entries()? {
        let mut entry = entry?;
        let path_str = entry.path()?.to_string_lossy().replace('\\', "/");
        if path_str == "manifest.json" {
            let mut buf = String::new();
            entry.read_to_string(&mut buf)?;
            manifest = Some(serde_json::from_str(&buf)?);
        } else if path_str == "index/catalog.json" {
            let mut buf = String::new();
            entry.read_to_string(&mut buf)?;
            catalog = Some(serde_json::from_str(&buf)?);
        }
        if manifest.is_some() && catalog.is_some() {
            break;
        }
    }

    let manifest = manifest.ok_or_else(|| BackupError::Integrity("Missing manifest.json in archive".into()))?;
    let catalog = catalog.ok_or_else(|| BackupError::Integrity("Missing index/catalog.json in archive".into()))?;

    Ok(ArchiveInspectResult {
        archive_path: archive_path.to_string_lossy().to_string(),
        archive_size_bytes,
        encrypted,
        manifest,
        catalog,
    })
}

/// Extracts an entire archive into `dest_dir` and verifies every file's SHA-256 hash against `manifest.json`.
pub fn extract_and_verify_archive(
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&str>,
) -> Result<(ArchiveManifest, ArchiveCatalog)> {
    extract_and_verify_archive_with_progress(archive_path, dest_dir, password, &noop_progress)
}

pub fn extract_and_verify_archive_with_progress(
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&str>,
    on_progress: ProgressCallback<'_>,
) -> Result<(ArchiveManifest, ArchiveCatalog)> {
    emit_step(
        on_progress,
        "restore",
        "verify",
        0.0,
        15.0,
        0,
        1,
        "Đang mở và giải nén file .agybak...",
        None,
    );
    let decoded_tmp = open_tar_zst_stream(archive_path, password)?;
    let file = File::open(decoded_tmp.path())?;
    let decoder = zstd::Decoder::new(BufReader::new(file))?;
    let mut archive = tar::Archive::new(decoder);

    let mut extracted_count: u64 = 0;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let rel = entry.path()?.to_path_buf();
        if rel.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir)) {
            return Err(BackupError::Integrity("Unsafe archive entry path".into()));
        }
        let target = dest_dir.join(&rel);
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.header().entry_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
            extracted_count += 1;
            if extracted_count == 1 || extracted_count % 40 == 0 {
                emit_step(
                    on_progress,
                    "restore",
                    "verify",
                    15.0,
                    55.0,
                    (extracted_count % 100).max(1),
                    100,
                    format!("Đang giải nén ({} file)...", extracted_count),
                    Some(rel.to_string_lossy().to_string()),
                );
            }
        }
    }

    let manifest_raw = fs::read_to_string(dest_dir.join("manifest.json"))?;
    let manifest: ArchiveManifest = serde_json::from_str(&manifest_raw)?;
    let catalog_raw = fs::read_to_string(dest_dir.join("index").join("catalog.json"))?;
    let catalog: ArchiveCatalog = serde_json::from_str(&catalog_raw)?;

    // Verify SHA-256 of every tracked payload file
    let total_hashes = manifest.file_hashes.len() as u64;
    let step_interval = (total_hashes / 30).max(1);
    for (idx, (rel_payload, expected_hash)) in manifest.file_hashes.iter().enumerate() {
        let p = dest_dir.join("payloads").join(rel_payload);
        if !p.is_file() {
            return Err(BackupError::Integrity(format!(
                "Missing payload file in archive: {}",
                rel_payload
            )));
        }
        let actual = sha256_file(&p)?;
        if &actual != expected_hash {
            return Err(BackupError::Integrity(format!(
                "SHA-256 mismatch on {}: expected {}, got {}",
                rel_payload, expected_hash, actual
            )));
        }
        let done = (idx + 1) as u64;
        if done == 1 || done == total_hashes || done % step_interval == 0 {
            emit_step(
                on_progress,
                "restore",
                "verify",
                55.0,
                100.0,
                done,
                total_hashes,
                format!("Đang kiểm tra toàn vẹn SHA-256 ({}/{})", done, total_hashes),
                Some(rel_payload.clone()),
            );
        }
    }

    Ok((manifest, catalog))
}

/// Extracts only files needed to preview a single conversation from an archive.
pub fn extract_conversation_for_preview(
    archive_path: &Path,
    conversation_id: &str,
    dest_data_dir: &Path,
    password: Option<&str>,
) -> Result<()> {
    let decoded_tmp = open_tar_zst_stream(archive_path, password)?;
    let file = File::open(decoded_tmp.path())?;
    let decoder = zstd::Decoder::new(BufReader::new(file))?;
    let mut archive = tar::Archive::new(decoder);

    let db_target = format!("payloads/antigravity/conversations/{}.db", conversation_id);
    let brain_prefix = format!("payloads/antigravity/brain/{}/", conversation_id);

    for entry in archive.entries()? {
        let mut entry = entry?;
        let rel_str = entry.path()?.to_string_lossy().replace('\\', "/");
        let sub_rel = if rel_str == db_target {
            Some(format!("conversations/{}.db", conversation_id))
        } else if let Some(rest) = rel_str.strip_prefix(&brain_prefix) {
            Some(format!("brain/{}/{}", conversation_id, rest))
        } else {
            None
        };

        if let Some(local_rel) = sub_rel {
            if entry.header().entry_type().is_file() {
                let target = dest_data_dir.join(&local_rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out = File::create(&target)?;
                std::io::copy(&mut entry, &mut out)?;
            }
        }
    }
    Ok(())
}

enum StreamHolder {
    Original(PathBuf),
    DecryptedTemp(tempfile::NamedTempFile),
}

impl StreamHolder {
    fn path(&self) -> &Path {
        match self {
            Self::Original(p) => p,
            Self::DecryptedTemp(t) => t.path(),
        }
    }
}

fn open_tar_zst_stream(archive_path: &Path, password: Option<&str>) -> Result<StreamHolder> {
    if !is_archive_encrypted(archive_path)? {
        return Ok(StreamHolder::Original(archive_path.to_path_buf()));
    }
    let pw = password
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BackupError::Crypto("Archive is encrypted; password is required".into()))?;
    let raw = fs::read(archive_path)?;
    let plain = decrypt_bytes(&raw, pw)?;
    let mut tmp = tempfile::NamedTempFile::new()?;
    tmp.write_all(&plain)?;
    tmp.flush()?;
    Ok(StreamHolder::DecryptedTemp(tmp))
}

fn derive_key(password: &str, salt: &[u8; 16]) -> Result<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| BackupError::Crypto(format!("Argon2 key derivation failed: {}", e)))?;
    Ok(key)
}

fn encrypt_bytes(plaintext: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let key = derive_key(password, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| BackupError::Crypto(format!("Cipher init failed: {}", e)))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|e| BackupError::Crypto(format!("Encryption failed: {}", e)))?;

    let mut out = Vec::with_capacity(9 + 16 + 12 + ciphertext.len());
    out.extend_from_slice(ENCRYPTED_MAGIC);
    out.push(FLAG_ENCRYPTED);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_bytes(blob: &[u8], password: &str) -> Result<Vec<u8>> {
    if blob.len() < 9 + 16 + 12 || &blob[..8] != ENCRYPTED_MAGIC {
        return Err(BackupError::Crypto("Invalid encrypted archive header".into()));
    }
    let salt: [u8; 16] = blob[9..25].try_into().unwrap();
    let nonce_bytes: [u8; 12] = blob[25..37].try_into().unwrap();
    let ciphertext = &blob[37..];

    let key = derive_key(password, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| BackupError::Crypto(format!("Cipher init failed: {}", e)))?;
    cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext)
        .map_err(|_| BackupError::Crypto("Decryption failed (wrong password or corrupted file)".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypted_archive_payload() {
        let msg = b"secret antigravity backup stream";
        let enc = encrypt_bytes(msg, "hunter2").unwrap();
        assert_eq!(&enc[..8], ENCRYPTED_MAGIC);
        let dec = decrypt_bytes(&enc, "hunter2").unwrap();
        assert_eq!(dec, msg);
        assert!(decrypt_bytes(&enc, "wrongpass").is_err());
    }
}
