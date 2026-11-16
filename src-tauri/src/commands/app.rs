use ac_core::model::{AppInfo, Settings, SettingsPatch};
use tauri::AppHandle;

use crate::state;

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Result<AppInfo, String> {
    let core = state::core(&app)?;
    // The version probes start processes: keep them off the async worker.
    tauri::async_runtime::spawn_blocking(move || core.app_info())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Result<Settings, String> {
    state::core(&app)?.settings.get().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn settings_set(app: AppHandle, patch: SettingsPatch) -> Result<Settings, String> {
    state::core(&app)?
        .settings
        .set(patch)
        .map_err(|e| e.to_string())
}
