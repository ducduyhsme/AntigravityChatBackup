use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationProgress {
    /// "backup" | "cloud_upload" | "cloud_download" | "restore"
    pub operation: String,
    /// "prepare" | "sqlite" | "files" | "hash" | "pack" | "encrypt" | "upload" | "download" | "verify" | "safety" | "restore" | "merge" | "done"
    pub stage: String,
    pub message: String,
    pub current: u64,
    pub total: u64,
    pub percent: f32,
    pub detail: Option<String>,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_seconds: Option<u64>,
}

pub type ProgressCallback<'a> = &'a dyn Fn(OperationProgress);

pub fn noop_progress(_: OperationProgress) {}

pub fn compute_scaled_percent(
    range_start: f32,
    range_end: f32,
    current: u64,
    total: u64,
) -> f32 {
    if total == 0 {
        return range_end;
    }
    let ratio = (current as f64 / total as f64).clamp(0.0, 1.0) as f32;
    (range_start + (range_end - range_start) * ratio).clamp(0.0, 100.0)
}

#[allow(clippy::too_many_arguments)]
pub fn emit_step(
    cb: ProgressCallback<'_>,
    operation: &str,
    stage: &str,
    range_start: f32,
    range_end: f32,
    current: u64,
    total: u64,
    message: impl Into<String>,
    detail: Option<String>,
) {
    cb(OperationProgress {
        operation: operation.to_string(),
        stage: stage.to_string(),
        message: message.into(),
        current,
        total,
        percent: compute_scaled_percent(range_start, range_end, current, total),
        detail,
        speed_bytes_per_sec: None,
        eta_seconds: None,
    });
}
