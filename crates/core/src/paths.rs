use crate::error::{BackupError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Resolved filesystem locations for Antigravity App ONLY.
/// Intentionally excludes `antigravity-cli` and `antigravity-ide`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityPaths {
    /// Core data directory: `%USERPROFILE%\.gemini\antigravity` or `~/.gemini/antigravity`
    pub data_dir: PathBuf,
    /// Optional Electron UI state directory: `%APPDATA%\Antigravity` or `~/.config/Antigravity`
    pub ui_config_dir: Option<PathBuf>,
    /// Default directory where `.agybak` archives and safety snapshots are stored
    pub default_backup_dir: PathBuf,
}

impl AntigravityPaths {
    pub fn detect() -> Result<Self> {
        let home = dirs::home_dir()
            .ok_or_else(|| BackupError::Path("Cannot determine home directory".into()))?;
        let data_dir = home.join(".gemini").join("antigravity");
        let ui_config_dir = dirs::config_dir().map(|c| c.join("Antigravity"));
        let default_backup_dir = dirs::document_dir()
            .unwrap_or_else(|| home.clone())
            .join("AntigravityBackups");

        Ok(Self {
            data_dir,
            ui_config_dir,
            default_backup_dir,
        })
    }

    pub fn from_data_dir(data_dir: impl AsRef<Path>, ui_config_dir: Option<PathBuf>, backup_dir: PathBuf) -> Self {
        Self {
            data_dir: data_dir.as_ref().to_path_buf(),
            ui_config_dir,
            default_backup_dir: backup_dir,
        }
    }

    pub fn conversations_dir(&self) -> PathBuf {
        self.data_dir.join("conversations")
    }

    pub fn summaries_db(&self) -> PathBuf {
        self.data_dir.join("conversation_summaries.db")
    }

    pub fn hub_proto(&self) -> PathBuf {
        self.data_dir.join("agyhub_summaries_proto.pb")
    }

    pub fn annotations_dir(&self) -> PathBuf {
        self.data_dir.join("annotations")
    }

    pub fn brain_dir(&self) -> PathBuf {
        self.data_dir.join("brain")
    }

    pub fn state_pbtxt(&self) -> PathBuf {
        self.data_dir.join("antigravity_state.pbtxt")
    }

    pub fn installation_id_file(&self) -> PathBuf {
        self.data_dir.join("installation_id")
    }

    pub fn daemon_dir(&self) -> PathBuf {
        self.data_dir.join("daemon")
    }

    pub fn sidecar_dir(&self) -> PathBuf {
        self.data_dir.join("sidecar_data")
    }

    pub fn scratch_dir(&self) -> PathBuf {
        self.data_dir.join("scratch")
    }

    pub fn app_storage_json(&self) -> Option<PathBuf> {
        self.ui_config_dir.as_ref().map(|d| d.join("app_storage.json"))
    }

    pub fn window_state_json(&self) -> Option<PathBuf> {
        self.ui_config_dir.as_ref().map(|d| d.join("window_state.json"))
    }
}

/// Normalizes a local filesystem path or `file://` URI and applies cross-OS path mapping rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathMapping {
    pub from_prefix: String,
    pub to_prefix: String,
}

/// Normalizes slashes for comparison and converts between local paths and `file:///` URIs.
pub fn normalize_slashes(input: &str) -> String {
    input.replace('\\', "/")
}

/// Converts a `file:///` URI (including percent-encoded Windows drive like `file:///e%3A/...`)
/// to a readable normalized path string, or returns the original string if not a file URI.
pub fn file_uri_to_display(uri: &str) -> String {
    if let Ok(parsed) = url::Url::parse(uri) {
        if parsed.scheme() == "file" {
            if let Ok(p) = parsed.to_file_path() {
                return p.to_string_lossy().to_string();
            }
            let decoded = percent_decode(parsed.path());
            // Strip leading slash before Windows drive like `/c:/...`
            let bytes = decoded.as_bytes();
            if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
                return decoded[1..].to_string();
            }
            return decoded;
        }
    }
    uri.to_string()
}

/// Converts a normalized OS path to a `file:///` URI.
pub fn path_to_file_uri(path: &str) -> String {
    let norm = normalize_slashes(path);
    let trimmed = norm.trim_end_matches('/');
    // Windows drive path like C:/Users/...
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let encoded_rest = encode_uri_segments(trimmed);
        format!("file:///{}", encoded_rest)
    } else if trimmed.starts_with('/') {
        let encoded_rest = encode_uri_segments(trimmed);
        format!("file://{}", encoded_rest)
    } else {
        trimmed.to_string()
    }
}

fn encode_uri_segments(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for (idx, ch) in path.char_indices() {
        match ch {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '%' => out.push_str("%25"),
            // Keep `C:` drive colon unencoded at index 1 (matches `file:///C:/Users/...`)
            ':' if idx == 1 => out.push(':'),
            _ => out.push(ch),
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Applies `PathMapping` rules to any string (handling raw Windows/Linux paths AND `file:///` URIs,
/// including lowercase/uppercase drive letters and `c%3A` encoding).
pub fn apply_path_mappings(input: &str, mappings: &[PathMapping]) -> String {
    if mappings.is_empty() {
        return input.to_string();
    }

    let mut current = input.to_string();
    for m in mappings {
        let from_norm = normalize_slashes(m.from_prefix.trim()).trim_end_matches('/').to_string();
        let to_norm = normalize_slashes(m.to_prefix.trim()).trim_end_matches('/').to_string();
        if from_norm.is_empty() || to_norm.is_empty() {
            continue;
        }

        // 1. Handle file:/// URI variant if input starts with file://
        if current.starts_with("file://") {
            let decoded = file_uri_to_display(&current);
            let decoded_norm = normalize_slashes(&decoded);
            if let Some(rest) = strip_prefix_os_aware(&decoded_norm, &from_norm) {
                if rest.is_empty() || rest.starts_with('/') {
                    let joined = format!("{}{}", to_norm, rest);
                    current = path_to_file_uri(&joined);
                    continue;
                }
            }
        }

        // 2. Handle JSON-escaped or plain path substrings inside strings
        // Replace both forward-slash and backslash variants of from_prefix
        let from_back = from_norm.replace('/', "\\");
        let from_back_escaped = from_norm.replace('/', "\\\\");
        let target_is_unix = to_norm.starts_with('/');
        let to_back = if target_is_unix {
            to_norm.clone()
        } else {
            to_norm.replace('/', "\\")
        };

        current = replace_prefix_occurrences(&current, &from_norm, &to_norm);
        current = replace_prefix_occurrences(&current, &from_back_escaped, &to_norm);
        current = replace_prefix_occurrences(&current, &from_back, &to_back);

        // Also handle encoded file:///c%3A/... or file:///C:/... inside embedded text/JSON
        if let Some((drive, rest_from)) = split_windows_drive(&from_norm) {
            let uri_upper = format!("file:///{}:{}", drive.to_ascii_uppercase(), encode_uri_segments(rest_from));
            let uri_lower = format!("file:///{}:{}", drive.to_ascii_lowercase(), encode_uri_segments(rest_from));
            let uri_enc_lower = format!("file:///{}%3A{}", drive.to_ascii_lowercase(), encode_uri_segments(rest_from));
            let uri_enc_upper = format!("file:///{}%3A{}", drive.to_ascii_uppercase(), encode_uri_segments(rest_from));
            let to_uri = path_to_file_uri(&to_norm);
            for pat in [&uri_upper, &uri_lower, &uri_enc_lower, &uri_enc_upper] {
                current = replace_prefix_occurrences(&current, pat, &to_uri);
            }
        }
    }
    current
}

fn split_windows_drive(norm: &str) -> Option<(char, &str)> {
    let b = norm.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        Some((b[0] as char, &norm[2..]))
    } else {
        None
    }
}

fn strip_prefix_os_aware<'a>(haystack: &'a str, prefix: &str) -> Option<&'a str> {
    if haystack.len() < prefix.len() {
        return None;
    }
    // Windows drive paths are case-insensitive on the drive / prefix
    let is_win = prefix.as_bytes().get(1) == Some(&b':');
    let head = &haystack[..prefix.len()];
    let matched = if is_win {
        head.eq_ignore_ascii_case(prefix)
    } else {
        head == prefix
    };
    if matched {
        Some(&haystack[prefix.len()..])
    } else {
        None
    }
}

fn replace_prefix_occurrences(text: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || text.len() < needle.len() {
        return text.to_string();
    }
    let is_win_case = needle.as_bytes().get(1) == Some(&b':')
        || needle.starts_with("file:///");
    if !is_win_case {
        return text.replace(needle, replacement);
    }
    // Case-insensitive search for ASCII prefix when matching Windows drive/URI
    let lower_text = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    if lower_text.len() != text.len() {
        // Fallback exact match if non-ASCII case folding changed byte offsets
        return text.replace(needle, replacement);
    }
    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    for (idx, _) in lower_text.match_indices(&lower_needle) {
        if idx < last {
            continue;
        }
        result.push_str(&text[last..idx]);
        result.push_str(replacement);
        last = idx + needle.len();
    }
    result.push_str(&text[last..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_file_uri_to_linux() {
        let mappings = vec![PathMapping {
            from_prefix: r"C:\Users\Alice\Projects".into(),
            to_prefix: "/home/alice/projects".into(),
        }];
        let input = "file:///c%3A/Users/Alice/Projects/my%20app";
        let out = apply_path_mappings(input, &mappings);
        assert_eq!(out, "file:///home/alice/projects/my%20app");
    }

    #[test]
    fn maps_linux_file_uri_to_windows() {
        let mappings = vec![PathMapping {
            from_prefix: "/home/alice/projects".into(),
            to_prefix: r"D:\Work".into(),
        }];
        let input = "file:///home/alice/projects/app";
        let out = apply_path_mappings(input, &mappings);
        assert_eq!(out, "file:///D:/Work/app");
    }
}
