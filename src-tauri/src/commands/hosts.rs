use ac_core::model::{Host, HostPatch};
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

/// The `Host` aliases of `~/.ssh/config`; `[]` when there is none. It reads one file, so it stays off the async workers.
#[tauri::command]
pub async fn ssh_aliases() -> Result<Vec<String>, String> {
    super::blocking(|| Ok(ac_core::hosts::ssh_aliases())).await
}
