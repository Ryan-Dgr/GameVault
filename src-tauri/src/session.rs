//! Types shared by the GUI and standalone tracker; this module has no Tauri dependency.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", content = "path", rename_all = "camelCase")]
pub enum ProcessMatch {
    Exact(String),
    Directory(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionJob {
    pub id: String,
    pub game_id: String,
    pub game_name: String,
    pub platform: String,
    pub matcher: ProcessMatch,
    pub telemetry: bool,
    pub interval_secs: u32,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: String,
    pub device_id: String,
    pub tz_offset_minutes: i32,
    pub updated_at: Option<f64>,
    pub synced_at: Option<f64>,
    pub game_id: String,
    pub game_name: String,
    pub platform: String,
    pub status: String,
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
    pub duration_seconds: f64,
    pub tracking_method: String,
    pub limitations: String,
    pub ended_normally: Option<bool>,
    pub avg_cpu_percent: Option<f64>,
    pub peak_ram_bytes: Option<f64>,
    pub avg_gpu_percent: Option<f64>,
    pub avg_fps: Option<f64>,
    pub low_fps: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameStats {
    pub game_id: String,
    pub name: String,
    pub seconds: f64,
    pub sessions: u32,
    pub last_played: f64,
}
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PeriodStats {
    pub period: String,
    pub seconds: f64,
}
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StatsReport {
    pub total_seconds: f64,
    pub total_sessions: u32,
    pub average_seconds: f64,
    pub games: Vec<GameStats>,
    pub daily: Vec<PeriodStats>,
    pub weekly: Vec<PeriodStats>,
    pub monthly: Vec<PeriodStats>,
    pub recent: Vec<SessionRecord>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySample {
    pub timestamp: f64,
    pub game_cpu_percent: Option<f64>,
    pub game_ram_bytes: Option<f64>,
    pub system_cpu_percent: Option<f64>,
    pub system_ram_bytes: Option<f64>,
    pub gpu_percent: Option<f64>,
    pub gpu_memory_bytes: Option<f64>,
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

pub fn process_alive(pid: u32, started: u64) -> bool {
    if pid == 0 || started == 0 {
        return false;
    }
    let mut system = sysinfo::System::new();
    system.refresh_processes(
        sysinfo::ProcessesToUpdate::Some(&[sysinfo::Pid::from_u32(pid)]),
        true,
    );
    system
        .process(sysinfo::Pid::from_u32(pid))
        .is_some_and(|p| p.start_time() == started)
}
