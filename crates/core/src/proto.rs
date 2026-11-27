use crate::error::{BackupError, Result};
use crate::paths::{apply_path_mappings, PathMapping};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireValue {
    Varint(u64),
    Fixed64(u64),
    Bytes(Vec<u8>),
    Fixed32(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireField {
    pub field_number: u32,
    pub value: WireValue,
}

#[derive(Debug, Clone, Default)]
pub struct WireMessage {
    pub fields: Vec<WireField>,
}

impl WireMessage {
    pub fn parse(buf: &[u8]) -> Result<Self> {
        let mut pos = 0;
        let mut fields = Vec::new();
        while pos < buf.len() {
            let tag = read_varint(buf, &mut pos)?;
            let field_number = (tag >> 3) as u32;
            let wire_type = (tag & 0x07) as u8;
            if field_number == 0 {
                return Err(BackupError::Protobuf("field number 0 is invalid".into()));
            }
            let value = match wire_type {
                0 => WireValue::Varint(read_varint(buf, &mut pos)?),
                1 => {
                    if pos + 8 > buf.len() {
                        return Err(BackupError::Protobuf("truncated fixed64".into()));
                    }
                    let v = u64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
                    pos += 8;
                    WireValue::Fixed64(v)
                }
                2 => {
                    let len = read_varint(buf, &mut pos)? as usize;
                    if pos + len > buf.len() {
                        return Err(BackupError::Protobuf("truncated length-delimited field".into()));
                    }
                    let bytes = buf[pos..pos + len].to_vec();
                    pos += len;
                    WireValue::Bytes(bytes)
                }
                5 => {
                    if pos + 4 > buf.len() {
                        return Err(BackupError::Protobuf("truncated fixed32".into()));
                    }
                    let v = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
                    pos += 4;
                    WireValue::Fixed32(v)
                }
                _ => {
                    return Err(BackupError::Protobuf(format!(
                        "unsupported wire type {}",
                        wire_type
                    )))
                }
            };
            fields.push(WireField {
                field_number,
                value,
            });
        }
        Ok(Self { fields })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for f in &self.fields {
            let wt: u64 = match f.value {
                WireValue::Varint(_) => 0,
                WireValue::Fixed64(_) => 1,
                WireValue::Bytes(_) => 2,
                WireValue::Fixed32(_) => 5,
            };
            let tag = ((f.field_number as u64) << 3) | wt;
            write_varint(tag, &mut out);
            match &f.value {
                WireValue::Varint(v) => write_varint(*v, &mut out),
                WireValue::Fixed64(v) => out.extend_from_slice(&v.to_le_bytes()),
                WireValue::Bytes(b) => {
                    write_varint(b.len() as u64, &mut out);
                    out.extend_from_slice(b);
                }
                WireValue::Fixed32(v) => out.extend_from_slice(&v.to_le_bytes()),
            }
        }
        out
    }

    pub fn first_bytes(&self, field_number: u32) -> Option<&[u8]> {
        self.fields.iter().find_map(|f| {
            if f.field_number == field_number {
                if let WireValue::Bytes(b) = &f.value {
                    return Some(b.as_slice());
                }
            }
            None
        })
    }

    pub fn first_string(&self, field_number: u32) -> Option<String> {
        self.first_bytes(field_number)
            .and_then(|b| std::str::from_utf8(b).ok())
            .map(|s| s.to_string())
    }

    pub fn first_varint(&self, field_number: u32) -> Option<u64> {
        self.fields.iter().find_map(|f| {
            if f.field_number == field_number {
                if let WireValue::Varint(v) = f.value {
                    return Some(v);
                }
            }
            None
        })
    }
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() {
        let b = buf[*pos];
        *pos += 1;
        if shift >= 64 {
            return Err(BackupError::Protobuf("varint overflow".into()));
        }
        val |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
    Err(BackupError::Protobuf("truncated varint".into()))
}

fn write_varint(mut val: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

/// Recursively rewrites path/URI strings inside an arbitrary Protobuf wire payload,
/// updating length-delimited varint prefixes safely and preserving untouched bytes bit-for-bit.
pub fn rewrite_proto_paths(bytes: &[u8], mappings: &[PathMapping]) -> Vec<u8> {
    if mappings.is_empty() || bytes.is_empty() {
        return bytes.to_vec();
    }
    match rewrite_msg_recursive(bytes, mappings) {
        Some(updated) => updated,
        None => bytes.to_vec(),
    }
}

fn rewrite_msg_recursive(bytes: &[u8], mappings: &[PathMapping]) -> Option<Vec<u8>> {
    let mut msg = WireMessage::parse(bytes).ok()?;
    let mut changed = false;

    for field in &mut msg.fields {
        if let WireValue::Bytes(ref mut inner) = field.value {
            if inner.is_empty() {
                continue;
            }
            // 1. Try recursing as a nested protobuf message FIRST so sub-messages whose
            //    tag/length header happens to be printable/newline ASCII (e.g. 0x0A 0x21 "file:///...")
            //    are rewritten cleanly with updated varint lengths instead of raw substring replacement.
            if inner.len() >= 2 {
                if let Some(updated_sub) = rewrite_msg_recursive(inner, mappings) {
                    *inner = updated_sub;
                    changed = true;
                    continue;
                }
            }
            // 2. Otherwise treat as a leaf UTF-8 string (plain URI, path, JSON, or Markdown)
            if let Ok(text) = std::str::from_utf8(inner) {
                if looks_like_text(text) {
                    let mapped = apply_path_mappings(text, mappings);
                    if mapped != text {
                        *inner = mapped.into_bytes();
                        changed = true;
                    }
                }
            }
        }
    }

    if changed {
        Some(msg.encode())
    } else {
        None
    }
}

fn looks_like_text(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
}

/// Merges selected conversation summary entries from `incoming_hub_pb` into `existing_hub_pb`.
/// Observed top-level schema of `agyhub_summaries_proto.pb`:
/// - Field 1: repeated map entry `{ field 1: conversation_id, field 2: raw_summary_msg }`
/// - Field 2: repeated tombstone/sync entry `{ field 1: conversation_id, field 2: timestamp }`
pub fn merge_hub_summaries_proto(
    existing_bytes: Option<&[u8]>,
    incoming_bytes: &[u8],
    selected_ids: &HashSet<String>,
    overwrite_existing: bool,
    mappings: &[PathMapping],
) -> Result<Vec<u8>> {
    let mut out_fields: Vec<WireField> = Vec::new();
    let mut summaries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut tombstones: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    if let Some(existing) = existing_bytes {
        if !existing.is_empty() {
            let msg = WireMessage::parse(existing)?;
            for f in msg.fields {
                if f.field_number == 1 {
                    if let WireValue::Bytes(entry_bytes) = &f.value {
                        if let Ok(entry) = WireMessage::parse(entry_bytes) {
                            if let Some(cid) = entry.first_string(1) {
                                summaries.insert(cid, entry_bytes.clone());
                                continue;
                            }
                        }
                    }
                } else if f.field_number == 2 {
                    if let WireValue::Bytes(entry_bytes) = &f.value {
                        if let Ok(entry) = WireMessage::parse(entry_bytes) {
                            if let Some(cid) = entry.first_string(1) {
                                tombstones.insert(cid, entry_bytes.clone());
                                continue;
                            }
                        }
                    }
                }
                out_fields.push(f);
            }
        }
    }

    if !incoming_bytes.is_empty() {
        let incoming = WireMessage::parse(incoming_bytes)?;
        for f in incoming.fields {
            if f.field_number == 1 {
                if let WireValue::Bytes(entry_bytes) = &f.value {
                    if let Ok(entry) = WireMessage::parse(entry_bytes) {
                        if let Some(cid) = entry.first_string(1) {
                            if selected_ids.contains(&cid) {
                                if overwrite_existing || !summaries.contains_key(&cid) {
                                    let rewritten = rewrite_proto_paths(entry_bytes, mappings);
                                    summaries.insert(cid.clone(), rewritten);
                                    // If actively restored, clear any tombstone entry for this ID
                                    tombstones.remove(&cid);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (_cid, entry_bytes) in summaries {
        out_fields.push(WireField {
            field_number: 1,
            value: WireValue::Bytes(entry_bytes),
        });
    }
    for (_cid, entry_bytes) in tombstones {
        out_fields.push(WireField {
            field_number: 2,
            value: WireValue::Bytes(entry_bytes),
        });
    }

    Ok(WireMessage { fields: out_fields }.encode())
}

#[derive(Debug, Clone, Default)]
pub struct ParsedAnnotation {
    pub title: Option<String>,
    pub last_user_view_seconds: Option<i64>,
}

/// Parses key fields from `annotations/<uuid>.pbtxt`.
pub fn parse_annotation_pbtxt(content: &str) -> ParsedAnnotation {
    let mut parsed = ParsedAnnotation::default();
    if let Some(title) = extract_pbtxt_string(content, "title:") {
        parsed.title = Some(title);
    }
    if let Some(idx) = content.find("last_user_view_time:") {
        let slice = &content[idx..];
        if let Some(sidx) = slice.find("seconds:") {
            let num_part = slice[sidx + "seconds:".len()..].trim_start();
            let digits: String = num_part.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
            if let Ok(sec) = digits.parse::<i64>() {
                parsed.last_user_view_seconds = Some(sec);
            }
        }
    }
    parsed
}

fn extract_pbtxt_string(content: &str, key: &str) -> Option<String> {
    let idx = content.find(key)?;
    let rest = content[idx + key.len()..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                if let Some(esc) = chars.next() {
                    match esc {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        other => out.push(other),
                    }
                }
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// Extracted message info from `steps.step_payload` protobuf when `transcript.jsonl` is absent.
#[derive(Debug, Clone)]
pub struct ExtractedStepMessage {
    pub role: String,
    pub text: String,
    pub thinking: Option<String>,
    pub tool_calls: Vec<String>,
    pub timestamp_secs: Option<i64>,
}

pub fn extract_step_message(step_type: i64, payload: &[u8]) -> Option<ExtractedStepMessage> {
    let msg = WireMessage::parse(payload).ok()?;

    // Extract timestamp from metadata field 5 -> field 1 -> field 1 (seconds)
    let timestamp_secs = msg
        .first_bytes(5)
        .and_then(|m| WireMessage::parse(m).ok())
        .and_then(|meta| meta.first_bytes(1).map(|b| b.to_vec()))
        .and_then(|ts_b| WireMessage::parse(&ts_b).ok())
        .and_then(|ts| ts.first_varint(1))
        .map(|v| v as i64);

    match step_type {
        // USER_INPUT
        14 => {
            let f19 = msg.first_bytes(19)?;
            let umsg = WireMessage::parse(f19).ok()?;
            let text = umsg
                .first_string(2)
                .or_else(|| {
                    umsg.first_bytes(3)
                        .and_then(|b| WireMessage::parse(b).ok())
                        .and_then(|m| m.first_string(1))
                })
                .unwrap_or_default();
            if text.trim().is_empty() {
                return None;
            }
            Some(ExtractedStepMessage {
                role: "user".into(),
                text,
                thinking: None,
                tool_calls: Vec::new(),
                timestamp_secs,
            })
        }
        // PLANNER_RESPONSE
        15 => {
            let f20 = msg.first_bytes(20)?;
            let pmsg = WireMessage::parse(f20).ok()?;
            let text = pmsg.first_string(1).unwrap_or_default();
            let thinking = pmsg.first_string(3).filter(|s| !s.trim().is_empty());
            let mut tool_calls = Vec::new();
            for f in &pmsg.fields {
                if f.field_number == 7 {
                    if let WireValue::Bytes(tc_b) = &f.value {
                        if let Ok(tc) = WireMessage::parse(tc_b) {
                            if let Some(name) = tc.first_string(2) {
                                tool_calls.push(name);
                            }
                        }
                    }
                }
            }
            if text.trim().is_empty() && tool_calls.is_empty() && thinking.is_none() {
                return None;
            }
            Some(ExtractedStepMessage {
                role: "assistant".into(),
                text,
                thinking,
                tool_calls,
                timestamp_secs,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_rewrite_proto_paths_preserves_wire() {
        // Build nested protobuf: field 1 = "title", field 2 = submsg { field 1 = "file:///C:/Users/Alice/Projects/app" }
        let sub = WireMessage {
            fields: vec![WireField {
                field_number: 1,
                value: WireValue::Bytes(b"file:///C:/Users/Alice/Projects/app".to_vec()),
            }],
        };
        let outer = WireMessage {
            fields: vec![
                WireField {
                    field_number: 1,
                    value: WireValue::Bytes(b"Test Title".to_vec()),
                },
                WireField {
                    field_number: 2,
                    value: WireValue::Bytes(sub.encode()),
                },
                WireField {
                    field_number: 3,
                    value: WireValue::Varint(42),
                },
            ],
        };
        let raw = outer.encode();
        let mappings = vec![PathMapping {
            from_prefix: r"C:\Users\Alice\Projects".into(),
            to_prefix: "/home/alice/work/very_long_directory_name".into(),
        }];
        let updated = rewrite_proto_paths(&raw, &mappings);
        let reparsed = WireMessage::parse(&updated).unwrap();
        assert_eq!(reparsed.first_string(1).as_deref(), Some("Test Title"));
        assert_eq!(reparsed.first_varint(3), Some(42));
        let sub_reparsed = WireMessage::parse(reparsed.first_bytes(2).unwrap()).unwrap();
        assert_eq!(
            sub_reparsed.first_string(1).as_deref(),
            Some("file:///home/alice/work/very_long_directory_name/app")
        );
    }

    #[test]
    fn merges_hub_proto_entries() {
        let e1 = WireMessage {
            fields: vec![
                WireField {
                    field_number: 1,
                    value: WireValue::Bytes(b"conv-a".to_vec()),
                },
                WireField {
                    field_number: 2,
                    value: WireValue::Bytes(b"sum-a-old".to_vec()),
                },
            ],
        };
        let existing = WireMessage {
            fields: vec![WireField {
                field_number: 1,
                value: WireValue::Bytes(e1.encode()),
            }],
        }
        .encode();

        let e2 = WireMessage {
            fields: vec![
                WireField {
                    field_number: 1,
                    value: WireValue::Bytes(b"conv-b".to_vec()),
                },
                WireField {
                    field_number: 2,
                    value: WireValue::Bytes(b"sum-b-new".to_vec()),
                },
            ],
        };
        let incoming = WireMessage {
            fields: vec![WireField {
                field_number: 1,
                value: WireValue::Bytes(e2.encode()),
            }],
        }
        .encode();

        let selected: HashSet<String> = ["conv-b".to_string()].into_iter().collect();
        let merged = merge_hub_summaries_proto(Some(&existing), &incoming, &selected, true, &[]).unwrap();
        let parsed = WireMessage::parse(&merged).unwrap();
        assert_eq!(parsed.fields.len(), 2);
    }
}
