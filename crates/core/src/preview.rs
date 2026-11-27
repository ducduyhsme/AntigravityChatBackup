use crate::error::Result;
use crate::proto::extract_step_message;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub step_index: i64,
    pub role: String,
    pub text: String,
    pub thinking: Option<String>,
    pub tool_calls: Vec<String>,
    pub timestamp: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactEntry {
    pub relative_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPreview {
    pub conversation_id: String,
    pub source_kind: String,
    pub messages: Vec<ChatMessage>,
    pub artifacts: Vec<ArtifactEntry>,
}

#[derive(Debug, Deserialize)]
struct TranscriptLine {
    step_index: Option<i64>,
    #[serde(rename = "type")]
    step_type: Option<String>,
    created_at: Option<String>,
    content: Option<serde_json::Value>,
    model: Option<String>,
    thinking: Option<String>,
    tool_calls: Option<Vec<TranscriptToolCall>>,
}

#[derive(Debug, Deserialize)]
struct TranscriptToolCall {
    name: Option<String>,
    args: Option<serde_json::Value>,
}

/// Reads conversation messages and brain artifacts from an unpacked data root
/// (`conversations/<uuid>.db` + `brain/<uuid>/`).
pub fn load_conversation_preview(
    data_dir: &Path,
    conversation_id: &str,
) -> Result<ConversationPreview> {
    let conv_brain = data_dir.join("brain").join(conversation_id);
    let transcript_path = conv_brain
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    let conv_db_path = data_dir
        .join("conversations")
        .join(format!("{}.db", conversation_id));

    let (source_kind, messages) = if transcript_path.is_file() {
        let msgs = parse_transcript_jsonl(&transcript_path)?;
        if !msgs.is_empty() {
            ("transcript.jsonl".to_string(), msgs)
        } else if conv_db_path.is_file() {
            ("sqlite-protobuf".to_string(), parse_steps_from_db(&conv_db_path)?)
        } else {
            ("transcript.jsonl".to_string(), Vec::new())
        }
    } else if conv_db_path.is_file() {
        ("sqlite-protobuf".to_string(), parse_steps_from_db(&conv_db_path)?)
    } else {
        ("empty".to_string(), Vec::new())
    };

    let artifacts = list_brain_artifacts(&conv_brain);

    Ok(ConversationPreview {
        conversation_id: conversation_id.to_string(),
        source_kind,
        messages,
        artifacts,
    })
}

fn parse_transcript_jsonl(path: &Path) -> Result<Vec<ChatMessage>> {
    let file = fs::File::open(path)?;
    let reader = BufReader::new(file);
    let mut messages = Vec::new();

    for line in reader.lines() {
        let line = match line {
            Ok(l) if !l.trim().is_empty() => l,
            _ => continue,
        };
        let Ok(entry) = serde_json::from_str::<TranscriptLine>(&line) else {
            continue;
        };
        let kind = entry.step_type.as_deref().unwrap_or("");
        match kind {
            "USER_INPUT" => {
                let text = extract_json_text(entry.content.as_ref());
                if !text.trim().is_empty() {
                    messages.push(ChatMessage {
                        step_index: entry.step_index.unwrap_or(0),
                        role: "user".into(),
                        text,
                        thinking: None,
                        tool_calls: Vec::new(),
                        timestamp: entry.created_at,
                        model: None,
                    });
                }
            }
            "PLANNER_RESPONSE" => {
                let mut text = extract_json_text(entry.content.as_ref());
                let tool_calls: Vec<String> = entry
                    .tool_calls
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|tc| tc.name)
                    .collect();
                if text.trim().is_empty() && tool_calls.is_empty() && entry.thinking.is_none() {
                    continue;
                }
                if text.trim().is_empty() && !tool_calls.is_empty() {
                    text = format!("[Tool calls: {}]", tool_calls.join(", "));
                }
                messages.push(ChatMessage {
                    step_index: entry.step_index.unwrap_or(0),
                    role: "assistant".into(),
                    text,
                    thinking: entry.thinking.filter(|t| !t.trim().is_empty()),
                    tool_calls,
                    timestamp: entry.created_at,
                    model: entry.model,
                });
            }
            _ => {
                // Also extract tool_calls if a step had notify_user / response content
                if let Some(tcs) = entry.tool_calls {
                    for tc in tcs {
                        if tc.name.as_deref() == Some("notify_user") {
                            if let Some(args) = tc.args {
                                if let Some(msg) = args.get("Message").and_then(|v| v.as_str()) {
                                    messages.push(ChatMessage {
                                        step_index: entry.step_index.unwrap_or(0),
                                        role: "assistant".into(),
                                        text: msg.to_string(),
                                        thinking: None,
                                        tool_calls: vec!["notify_user".into()],
                                        timestamp: entry.created_at.clone(),
                                        model: entry.model.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(messages)
}

fn extract_json_text(val: Option<&serde_json::Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(|s| s.to_string())
                    .or_else(|| item.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        serde_json::Value::Object(map) => map
            .get("text")
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

fn parse_steps_from_db(conv_db: &Path) -> Result<Vec<ChatMessage>> {
    let conn = Connection::open_with_flags(
        conv_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt =
        conn.prepare("SELECT idx, step_type, step_payload FROM steps WHERE step_type IN (14, 15) ORDER BY idx ASC")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<Vec<u8>>>(2)?.unwrap_or_default(),
        ))
    })?;

    let mut messages = Vec::new();
    for row in rows {
        let (idx, step_type, payload) = row?;
        if let Some(msg) = extract_step_message(step_type, &payload) {
            let text = if msg.text.trim().is_empty() && !msg.tool_calls.is_empty() {
                format!("[Tool calls: {}]", msg.tool_calls.join(", "))
            } else {
                msg.text
            };
            let timestamp = msg
                .timestamp_secs
                .and_then(|s| DateTime::<Utc>::from_timestamp(s, 0))
                .map(|dt| dt.to_rfc3339());
            messages.push(ChatMessage {
                step_index: idx,
                role: msg.role,
                text,
                thinking: msg.thinking,
                tool_calls: msg.tool_calls,
                timestamp,
                model: None,
            });
        }
    }
    Ok(messages)
}

fn list_brain_artifacts(conv_brain: &Path) -> Vec<ArtifactEntry> {
    if !conv_brain.is_dir() {
        return Vec::new();
    }
    let mut list = Vec::new();
    for entry in walkdir::WalkDir::new(conv_brain)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".system_generated"
        })
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(conv_brain)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            if rel.ends_with(".metadata.json") {
                continue;
            }
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            list.push(ArtifactEntry {
                relative_path: rel,
                size_bytes,
            });
        }
    }
    list.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    list
}
