use ac_core::cleanup::{self, CleanupPreview, CleanupRun, Trigger};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn cleanup_preview(app: AppHandle) -> Result<CleanupPreview, String> {
    let core = state::core(&app)?;
    blocking(move || cleanup::candidates(&core)).await
}

#[tauri::command]
pub async fn cleanup_run(app: AppHandle, ids: Vec<String>) -> Result<CleanupRun, String> {
    let core = state::core(&app)?;
    blocking(move || cleanup::run(&core, Trigger::Manual, Some(ids))).await
}

#[tauri::command]
pub async fn cleanup_confirm_rules(app: AppHandle) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || cleanup::confirm_rules(&core)).await
}
