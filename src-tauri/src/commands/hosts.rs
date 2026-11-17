use ac_core::model::Host;
use tauri::AppHandle;

use crate::state;

#[tauri::command]
pub async fn hosts_list(app: AppHandle) -> Result<Vec<Host>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.list()).await
}

#[tauri::command]
pub async fn hosts_detect(app: AppHandle) -> Result<Vec<Host>, String> {
    let core = state::core(&app)?;
    // `wsl.exe` is a process: keep it off the async workers.
    tauri::async_runtime::spawn_blocking(move || core.hosts.detect())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
