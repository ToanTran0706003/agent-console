use ac_core::monitor::{HostInfo, HostSnapshot, Sample, SessionUsage};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn monitor_snapshot(app: AppHandle) -> Result<Vec<HostSnapshot>, String> {
    let core = state::core(&app)?;
    blocking(move || core.monitor_snapshot()).await
}

#[tauri::command]
pub async fn monitor_history(app: AppHandle, host_id: String) -> Result<Vec<Sample>, String> {
    let core = state::core(&app)?;
    blocking(move || core.monitor_history(&host_id)).await
}

#[tauri::command]
pub async fn monitor_sessions(app: AppHandle) -> Result<Vec<SessionUsage>, String> {
    let core = state::core(&app)?;
    blocking(move || Ok(core.monitor_sessions())).await
}

#[tauri::command]
pub async fn host_info(app: AppHandle, host_id: String) -> Result<HostInfo, String> {
    let core = state::core(&app)?;
    blocking(move || core.host_info(&host_id)).await
}

#[tauri::command]
pub async fn monitor_watch(app: AppHandle, host_id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.monitor_watch(&host_id)).await
}
