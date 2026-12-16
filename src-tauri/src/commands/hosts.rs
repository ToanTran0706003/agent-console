use ac_core::model::{Host, HostPatch, SshAction, SshCheck, SshDraft, SshProblem};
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
        .map_err(super::join)?
        .map_err(|error| super::ipc_error(&error))
}

#[tauri::command]
pub async fn ssh_check_start(
    app: AppHandle,
    window: tauri::WebviewWindow,
    draft: SshDraft,
) -> Result<SshCheck, String> {
    let core = state::core(&app)?;
    let owner = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || core.ssh_check_start(&owner, draft))
        .await
        .map_err(super::join)
}

#[tauri::command]
pub async fn ssh_check_step(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    action: SshAction,
    remember: bool,
) -> Result<SshCheck, String> {
    let core = state::core(&app)?;
    let owner = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || core.ssh_check_step(&owner, &id, action, remember))
        .await
        .map_err(super::join)
}

#[tauri::command]
pub async fn ssh_check_cancel(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<(), String> {
    let core = state::core(&app)?;
    let owner = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || core.ssh_check_cancel(&owner, &id))
        .await
        .map_err(super::join)
}

#[tauri::command]
pub async fn ssh_host_load_key(
    app: AppHandle,
    window: tauri::WebviewWindow,
    host_id: String,
    remember: bool,
) -> Result<Option<SshProblem>, String> {
    let core = state::core(&app)?;
    let owner = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || core.ssh_host_load_key(&owner, &host_id, remember))
        .await
        .map_err(super::join)
}

/// The core checks the alias (`hosts::valid_target`); nothing is run or contacted.
#[tauri::command]
pub async fn hosts_add_ssh(app: AppHandle, alias: String) -> Result<Host, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.add_ssh(&alias)).await
}

/// The core checks the container name (`hosts::valid_target`); Docker is not asked whether it exists.
#[tauri::command]
pub async fn hosts_add_docker(app: AppHandle, container: String) -> Result<Host, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.add_docker(&container)).await
}

#[tauri::command]
pub async fn host_update(app: AppHandle, id: String, patch: HostPatch) -> Result<Host, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.update(&id, patch)).await
}

#[tauri::command]
pub async fn host_remove(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.remove(&id)).await
}

#[tauri::command]
pub async fn host_repo_path(
    app: AppHandle,
    id: String,
    repo_id: String,
) -> Result<Option<String>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.repo_path(&repo_id, &id)).await
}

#[tauri::command]
pub async fn host_set_repo_path(
    app: AppHandle,
    id: String,
    repo_id: String,
    path: Option<String>,
) -> Result<(), String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.set_repo_path(&repo_id, &id, path.as_deref())).await
}

/// What a host has to offer a session (S-VM-9). It runs a process on the host (up to 20 s; `wsl.exe -d` boots a stopped
/// distro), so it is called on the user's action only and stays off the async workers.
#[tauri::command]
pub async fn host_preflight(
    app: AppHandle,
    id: String,
) -> Result<ac_core::monitor::Preflight, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.preflight(&id)).await
}

/// The TCP ports a host listens on (S-VM-12; Docker: the published ones). It runs a process on the host (up to 15 s; `wsl.exe -d`
/// boots a stopped distro), so it is called for a running host only and stays off the async workers.
#[tauri::command]
pub async fn host_ports(
    app: AppHandle,
    id: String,
) -> Result<Vec<ac_core::monitor::ListeningPort>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.ports(&id)).await
}

/// The port to open at `http://localhost:<port>` for port `port` of a host (S-VM-12). For an SSH host it starts an `ssh -L`
/// that binds 127.0.0.1 only, inside a job, and waits up to 1.5 s for it to settle; Docker asks `docker port`. Off the async
/// workers.
#[tauri::command]
pub async fn port_forward(app: AppHandle, id: String, port: u16) -> Result<u16, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.port_forward(&id, port)).await
}

/// Ends the forward of `port` on a host; nothing to end is fine.
#[tauri::command]
pub async fn port_forward_stop(app: AppHandle, id: String, port: u16) -> Result<(), String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.port_forward_stop(&id, port)).await
}

/// Opens `path` of a host in VS Code Remote (S-VM-13). The core checks the host and the path again (`open::vscode_remote_uri`);
/// then it starts the `code` launcher and waits up to 5 s for it, so it stays off the async workers. VS Code, not this app,
/// connects afterwards, and `wsl+` boots a stopped distro: the UI offers it for a running host.
#[tauri::command]
pub async fn host_open_vscode(app: AppHandle, id: String, path: String) -> Result<(), String> {
    let core = state::core(&app)?;
    super::blocking(move || core.hosts.open_vscode(&id, &path)).await
}

/// The `Host` aliases of `~/.ssh/config`; `[]` when there is none. It reads one file, so it stays off the async workers.
#[tauri::command]
pub async fn ssh_aliases() -> Result<Vec<String>, String> {
    super::blocking(|| Ok(ac_core::hosts::ssh_aliases())).await
}

#[tauri::command]
pub async fn host_sign_ins(
    app: tauri::AppHandle,
    host_id: String,
) -> Result<Vec<ac_core::model::HostSignIn>, String> {
    let core = crate::state::core(&app)?;
    super::blocking(move || core.host_sign_ins(&host_id)).await
}

#[tauri::command]
pub async fn ssh_config_hosts(
    app: tauri::AppHandle,
) -> Result<Vec<ac_core::model::SshConfigHost>, String> {
    let core = crate::state::core(&app)?;
    super::blocking(move || core.ssh_config_hosts()).await
}
