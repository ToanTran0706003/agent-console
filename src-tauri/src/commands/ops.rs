use super::blocking;
use crate::state;
use ac_core::ops::{
    backup::{Backup, BackupNeed, BackupReason},
    OpJob, OpKind,
};
use tauri::AppHandle;

#[tauri::command]
pub async fn backup_need(
    app: AppHandle,
    host_id: String,
    action: OpKind,
) -> Result<BackupNeed, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().backup_need(&host_id, action)).await
}
#[tauri::command]
pub async fn backup_create(
    app: AppHandle,
    host_id: String,
    reason: BackupReason,
) -> Result<OpJob, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().backup_create(&host_id, reason)).await
}
#[tauri::command]
pub async fn backup_list(app: AppHandle) -> Result<Vec<Backup>, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().backup_list()).await
}
#[tauri::command]
pub async fn backup_delete(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().backup_delete(&id)).await
}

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
