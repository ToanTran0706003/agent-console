use ac_core::model::PtyChunk;
use tauri::ipc::Channel;
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// Attaches the Terminal tab to the session's PTY, starting it when none runs (this is also "Restart"). The
/// backlog and then the live output arrive through `on_data`; a send that fails means the UI is gone and is ignored.
#[tauri::command]
pub async fn pty_open(
    app: AppHandle,
    session_id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
) -> Result<(), String> {
    let core = state::core(&app)?;
    // spawning the shell or agent stays off the async workers
    blocking(move || {
        let session = core.sessions.get(&session_id)?;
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
    let session = core.sessions.get(&session_id).map_err(|e| e.to_string())?;
    core.terminal
        .write(&session, &data)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pty_resize(
    app: AppHandle,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let core = state::core(&app)?;
    let session = core.sessions.get(&session_id).map_err(|e| e.to_string())?;
    core.terminal
        .resize(&session, cols, rows)
        .map_err(|e| e.to_string())
}
