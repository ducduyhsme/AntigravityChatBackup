use crate::paths::AntigravityPaths;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubEndpoint {
    pub pid: u32,
    pub http_port: Option<u16>,
    pub https_port: Option<u16>,
    pub ls_version: Option<String>,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningStatus {
    pub is_running: bool,
    pub active_pids: Vec<u32>,
    pub process_names: Vec<String>,
    pub hub_endpoints: Vec<HubEndpoint>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHubJson {
    pid: Option<u32>,
    http_port: Option<u16>,
    https_port: Option<u16>,
    ls_version: Option<String>,
}

/// Detects whether Antigravity App (or its active language server daemon) is running.
/// Strictly ignores `agy` CLI and this backup app's own process.
pub fn detect_running_antigravity(paths: &AntigravityPaths) -> RunningStatus {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let self_pid = std::process::id();
    let mut active_pids = Vec::new();
    let mut seen_pids = HashSet::new();
    let mut process_names = Vec::new();
    let mut hub_endpoints = Vec::new();

    // 1. Check live daemon/hub_*.json PIDs belonging specifically to `~/.gemini/antigravity/daemon`
    let daemon_dir = paths.daemon_dir();
    if daemon_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&daemon_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("hub_") && name.ends_with(".json") {
                    if let Ok(raw) = fs::read_to_string(entry.path()) {
                        if let Ok(hub) = serde_json::from_str::<RawHubJson>(&raw) {
                            if let Some(pid) = hub.pid {
                                let alive = sys.process(Pid::from_u32(pid)).is_some();
                                if alive && seen_pids.insert(pid) {
                                    active_pids.push(pid);
                                    if let Some(proc_info) = sys.process(Pid::from_u32(pid)) {
                                        process_names.push(proc_info.name().to_string_lossy().to_string());
                                    }
                                }
                                hub_endpoints.push(HubEndpoint {
                                    pid,
                                    http_port: hub.http_port,
                                    https_port: hub.https_port,
                                    ls_version: hub.ls_version,
                                    alive,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Check Antigravity Electron app process itself when inspecting the live default data_dir
    //    (so custom staging/test directories aren't blocked by an unrelated live instance).
    let is_default_dir = AntigravityPaths::detect()
        .map(|d| paths.data_dir == d.data_dir)
        .unwrap_or(true);

    if is_default_dir {
        for (pid, proc_info) in sys.processes() {
            let p_u32 = pid.as_u32();
            if p_u32 == self_pid {
                continue;
            }
            let pname = proc_info.name().to_string_lossy().to_lowercase();
            let exe = proc_info
                .exe()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default();

            // Match `antigravity.exe` / `antigravity` binary, but NOT `antigravity-backup` or `antigravity ide`
            let is_antigravity_app = (pname == "antigravity.exe" || pname == "antigravity")
                && !exe.contains("antigravity ide")
                && !exe.contains("antigravity-backup");

            if is_antigravity_app && seen_pids.insert(p_u32) {
                active_pids.push(p_u32);
                process_names.push(proc_info.name().to_string_lossy().to_string());
            }
        }
    }

    RunningStatus {
        is_running: !active_pids.is_empty(),
        active_pids,
        process_names,
        hub_endpoints,
    }
}
