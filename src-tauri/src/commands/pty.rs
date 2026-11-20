use ac_core::model::PtyChunk;
use ac_core::pty::PtyInfo;
use tauri::ipc::Channel;
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn host_quick_terminal(
    app: AppHandle,
    id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.terminal.host_quick_terminal(
            &core.hosts.get(&id)?,
            cols,
            rows,
            Box::new(move |data| {
                let _ = on_data.send(PtyChunk { data });
            }),
        )
    })
    .await
}

#[tauri::command]
pub async fn pty_list(app: AppHandle) -> Result<Vec<PtyInfo>, String> {
    let core = state::core(&app)?;
    blocking(move || Ok(core.pty.list())).await
}

#[tauri::command]
pub async fn pty_kill(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.kill(&id)).await
}

#[tauri::command]
pub async fn pty_kill_all(app: AppHandle) -> Result<u32, String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.kill_all()).await
}

/// Attaches the Terminal tab to the session's PTY, starting it when none runs (this is also "Restart"). The
/// backlog and then the live output arrive through `on_data`; a send that fails means the UI is gone and is ignored.
#[tauri::command]
pub async fn pty_open(
    app: AppHandle,
    session_id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
    restart: Option<bool>,
) -> Result<(), String> {
    let core = state::core(&app)?;
    // spawning the shell or agent stays off the async workers
    blocking(move || {
        let session = core.sessions.get(&session_id)?;
        if restart == Some(true) {
            core.terminal.restart_remote(&session)?;
        }
        core.terminal.attach(
            &session,
            cols,
            rows,
            Box::new(move |data| {
                let _ = on_data.send(PtyChunk { data });
            }),
        )
    })
    .await
}

#[tauri::command]
pub async fn pty_write(app: AppHandle, session_id: String, data: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || {
        if core.terminal.owns_quick(&session_id) {
            return core.terminal.quick_write(&session_id, &data);
        }
        let session = core.sessions.get(&session_id)?;
        core.terminal.write(&session, &data)
    })
    .await
}

#[tauri::command]
pub async fn pty_resize(
    app: AppHandle,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || {
        if core.terminal.owns_quick(&session_id) {
            return core.terminal.quick_resize(&session_id, cols, rows);
        }
        let session = core.sessions.get(&session_id)?;
        core.terminal.resize(&session, cols, rows)
    })
    .await
}
