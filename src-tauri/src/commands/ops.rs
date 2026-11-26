use super::blocking;
use crate::state;
use ac_core::ops::{
    backup::{Backup, BackupNeed, BackupReason},
    OpJob, OpKind,
};
use tauri::AppHandle;

#[tauri::command]
pub async fn disk_scan(app: AppHandle, host_id: String) -> Result<OpJob, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().disk_scan(&host_id)).await
}

#[tauri::command]
pub async fn disk_report(
    app: AppHandle,
    host_id: String,
) -> Result<Option<ac_core::ops::disk::DiskReport>, String> {
    let core = state::core(&app)?;
    blocking(move || Ok(core.ops().disk_report(&host_id))).await
}

#[tauri::command]
pub async fn disk_cleanup(
    app: AppHandle,
    host_id: String,
    items: Vec<ac_core::ops::disk::CleanupItem>,
    confirmed_kb: u64,
    backup_id: Option<String>,
) -> Result<ac_core::ops::disk::CleanupReport, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.ops()
            .disk_cleanup(&host_id, &items, confirmed_kb, backup_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn dev_servers(
    app: AppHandle,
    host_id: String,
) -> Result<Vec<ac_core::ops::devservers::DevServer>, String> {
    let core = state::core(&app)?;
    blocking(move || core.dev_servers(&host_id)).await
}

#[tauri::command]
pub async fn placement_suggest(
    app: AppHandle,
    agent: ac_core::model::AgentKind,
    repo_id: String,
) -> Result<Vec<ac_core::ops::placement::HostChoice>, String> {
    let core = state::core(&app)?;
    blocking(move || core.placement_suggest(agent, &repo_id)).await
}

#[tauri::command]
pub async fn provision_check(
    app: AppHandle,
    host_id: String,
) -> Result<ac_core::ops::provision::ProvisionReport, String> {
    let core = state::core(&app)?;
    blocking(move || core.provision_check(&host_id)).await
}

#[tauri::command]
pub async fn provision_terminal(
    app: AppHandle,
    host_id: String,
    items: Vec<ac_core::ops::provision::ProvisionKey>,
    cols: u16,
    rows: u16,
    on_data: tauri::ipc::Channel<ac_core::model::PtyChunk>,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.provision_terminal(
            &host_id,
            items,
            cols,
            rows,
            Box::new(move |data| {
                let _ = on_data.send(ac_core::model::PtyChunk { data });
            }),
        )
    })
    .await
}

#[tauri::command]
pub async fn wsl_export(
    app: AppHandle,
    name: String,
    folder: Option<String>,
) -> Result<OpJob, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().wsl_export(&name, folder)).await
}

#[tauri::command]
pub async fn wsl_import(
    app: AppHandle,
    name: String,
    tar_path: String,
    folder: Option<String>,
) -> Result<OpJob, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().wsl_import(&name, &tar_path, folder)).await
}

#[tauri::command]
pub async fn wsl_clone(app: AppHandle, source: String, name: String) -> Result<OpJob, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().wsl_clone(&source, &name)).await
}

#[tauri::command]
pub async fn wsl_distros(app: AppHandle) -> Result<Vec<ac_core::ops::wsl::Distro>, String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().wsl_distros()).await
}

#[tauri::command]
pub async fn wsl_start(app: AppHandle, name: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.ops().wsl_start(&name)).await
}

#[tauri::command]
pub async fn wsl_stop(
    app: AppHandle,
    name: String,
    confirmed_sessions: u32,
    backup_id: Option<String>,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.ops()
            .wsl_stop(&name, confirmed_sessions, backup_id.as_deref())
    })
    .await
}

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
