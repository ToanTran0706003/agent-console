use super::blocking;
use crate::state;
use ac_core::hosts::maintenance::{Maintenance, WaitMode};
use ac_core::recovery::{LostEntry, PendingCount, RestoreResult, TeamRestoreReport};
use ac_core::sessions::terminal::{ScrollOp, ScrollState};
use tauri::AppHandle;

#[tauri::command]
pub async fn session_set_limits(
    app: AppHandle,
    id: String,
    limits: ac_core::model::SessionLimits,
) -> Result<ac_core::model::Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.session_set_limits(id, limits)).await
}

#[tauri::command]
pub async fn team_set_limits(
    app: AppHandle,
    lead_id: String,
    limits: ac_core::model::SessionLimits,
) -> Result<ac_core::model::Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.team_set_limits(lead_id, limits)).await
}

// M13-T16: read-only watchdog IPC.
#[tauri::command]
pub async fn watchdog_report(
    app: AppHandle,
    host_id: String,
) -> Result<ac_core::hosts::watchdog::WatchdogReport, String> {
    let core = state::core(&app)?;
    blocking(move || core.watchdog_report(host_id)).await
}

#[tauri::command]
pub async fn watchdog_act(
    app: AppHandle,
    host_id: String,
    target: ac_core::hosts::watchdog::WatchTarget,
    action: ac_core::hosts::watchdog::WatchAction,
) -> Result<ac_core::hosts::watchdog::ActReport, String> {
    let core = state::core(&app)?;
    blocking(move || core.watchdog_act(host_id, target, action)).await
}

#[tauri::command]
pub async fn reboot_start(
    app: AppHandle,
    host_id: String,
    typed_name: String,
    mode: WaitMode,
) -> Result<Maintenance, String> {
    let core = state::core(&app)?;
    blocking(move || core.reboot_start(host_id, typed_name, mode)).await
}

#[tauri::command]
pub async fn reboot_cancel(app: AppHandle, host_id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.reboot_cancel(host_id)).await
}

#[tauri::command]
pub async fn reboot_status(app: AppHandle, host_id: String) -> Result<Option<Maintenance>, String> {
    let core = state::core(&app)?;
    blocking(move || core.reboot_status(host_id)).await
}

#[tauri::command]
pub async fn ssh_key_create(
    app: AppHandle,
    name: String,
    alias: String,
    host_name: String,
    user: String,
) -> Result<ac_core::hosts::sshkey::SshKey, String> {
    let core = state::core(&app)?;
    blocking(move || core.ssh_key_create(name, alias, host_name, user)).await
}

#[tauri::command]
pub async fn ssh_key_list(app: AppHandle) -> Result<Vec<ac_core::hosts::sshkey::SshKey>, String> {
    let core = state::core(&app)?;
    blocking(move || core.ssh_key_list()).await
}

#[tauri::command]
pub async fn ssh_key_delete(app: AppHandle, name: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.ssh_key_delete(name)).await
}

#[tauri::command]
pub async fn ssh_key_install_terminal(
    app: AppHandle,
    target: String,
    name: String,
    cols: u16,
    rows: u16,
    on_data: tauri::ipc::Channel<ac_core::model::PtyChunk>,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.terminal.ssh_key_install_terminal(
            target,
            core.ssh_key_public(&name)?,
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
pub async fn monitor_reopen(app: AppHandle, host_id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.monitor_watch(&host_id)?;
        core.monitor()?.monitor_reopen(host_id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn session_reconnect_stop(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.session_reconnect_stop(id)).await
}

#[tauri::command]
pub async fn reboot_check(
    app: AppHandle,
    host_id: String,
) -> Result<ac_core::hosts::reboot::RebootCheck, String> {
    let core = state::core(&app)?;
    blocking(move || core.reboot_check(host_id)).await
}

#[tauri::command]
pub async fn session_scroll(
    app: AppHandle,
    id: String,
    op: ScrollOp,
    lines: u32,
) -> Result<ScrollState, String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.session_scroll(id, op, lines)).await
}

#[tauri::command]
pub async fn session_clear_history(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.session_clear_history(id)).await
}

#[tauri::command]
pub async fn lost_list(
    app: AppHandle,
    include_dismissed: Option<bool>,
) -> Result<Vec<LostEntry>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.recovery()
            .lost_entries(include_dismissed.unwrap_or(false))
    })
    .await
}

#[tauri::command]
pub async fn lost_dismiss(app: AppHandle, session_ids: Vec<String>) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().lost_dismiss(&session_ids)).await
}

#[tauri::command]
pub async fn lost_restore(
    app: AppHandle,
    session_ids: Vec<String>,
    fresh_agent: bool,
) -> Result<Vec<RestoreResult>, String> {
    let core = state::core(&app)?;
    blocking(move || Ok(core.recovery().restore(session_ids, fresh_agent))).await
}

#[tauri::command]
pub async fn team_restore(app: AppHandle, lead_id: String) -> Result<TeamRestoreReport, String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().team_restore(lead_id)).await
}

#[tauri::command]
pub async fn team_pending_count(app: AppHandle, lead_id: String) -> Result<PendingCount, String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().team_pending_count(lead_id)).await
}

#[tauri::command]
pub async fn team_pending_discard(
    app: AppHandle,
    lead_id: String,
    expected: PendingCount,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.recovery().team_pending_discard(lead_id, expected)).await
}
