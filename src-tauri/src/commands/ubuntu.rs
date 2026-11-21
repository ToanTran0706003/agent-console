use super::blocking;
use crate::state;
use ac_core::recovery::LostEntry;
use tauri::AppHandle;

#[tauri::command]
pub async fn lost_list(app: AppHandle) -> Result<Vec<LostEntry>, String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().lost_list()).await
}

#[tauri::command]
pub async fn lost_dismiss(app: AppHandle, session_ids: Vec<String>) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().lost_dismiss(&session_ids)).await
}
