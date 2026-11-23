use super::blocking;
use crate::state;
use ac_core::ops::OpJob;
use tauri::AppHandle;

#[tauri::command]
pub async fn ops_jobs(app: AppHandle) -> Result<Vec<OpJob>, String> {
    let core = state::core(&app)?;
    blocking(move || Ok(core.ops().ops_jobs())).await
}

#[tauri::command]
pub async fn ops_job_cancel(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.ops().ops_job_cancel(&id);
        Ok(())
    })
    .await
}
