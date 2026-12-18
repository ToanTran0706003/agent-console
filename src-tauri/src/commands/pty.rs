use std::sync::{Arc, Mutex, PoisonError};

use ac_core::model::PtyChunk;
use ac_core::{
    model::{HostViewAttach, HostViewEvent},
    pty::{PtyAttach, PtyInfo},
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter};

use super::{blocking, ipc_error};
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
    blocking(move || core.pty.list_checked()).await
}
#[tauri::command]
pub async fn host_stop_all_local(app: AppHandle, keys: Vec<String>) -> Result<u32, String> {
    let core = state::core(&app)?;
    blocking(move || core.host_stop_all_local(&keys)).await
}
#[tauri::command]
pub fn host_set_tray_count_text(app: AppHandle, text: String) -> Result<(), String> {
    crate::tray::set_count_text(&app, &text)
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

/// Attaches the Terminal tab to the session's PTY. A terminal session's process is never started by a view (S-TM-3): an
/// ended one replays its last screen, and only `restart` ("Restart") runs `Core::restart_terminal` first. The backlog and then the live output arrive
/// through `on_data`. A send that fails leaves the view out of step for good
/// (the channel delivers in order): its subscription goes, and the window hears `pty-lost` with its number, once, so
/// the view opens again (S-RS-4).
#[tauri::command]
pub async fn pty_open(
    app: AppHandle,
    session_id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
    restart: Option<bool>,
) -> Result<PtyAttach, String> {
    let core = state::core(&app)?;
    // The subscription's number, and whether it was lost before `attach` gave it (the backlog's own send can fail).
    let lost = Arc::new(Mutex::new((None::<u32>, false)));
    let (told, window) = (lost.clone(), app.clone());
    // spawning the shell or agent stays off the async workers
    blocking(move || {
        // S-TM-3: only Restart starts a terminal here; an open attaches, or replays the last screen of an ended one
        if restart == Some(true) {
            core.restart_terminal(&session_id)?;
        }
        let session = core.sessions.get(&session_id)?;
        let attached = core.terminal.attach(
            &session,
            cols,
            rows,
            Box::new(move |data| on_data.send(PtyChunk { data }).is_ok()),
            Box::new(move || {
                let mut lost = told.lock().unwrap_or_else(PoisonError::into_inner);
                match lost.0 {
                    Some(subscription) => pty_lost(&window, subscription),
                    None => lost.1 = true,
                }
            }),
        )?;
        if let Some(subscription) = attached.subscription {
            let mut lost = lost.lock().unwrap_or_else(PoisonError::into_inner);
            lost.0 = Some(subscription);
            if lost.1 {
                pty_lost(&app, subscription);
            }
        }
        Ok(attached)
    })
    .await
}

fn pty_lost(app: &AppHandle, subscription: u32) {
    if let Err(error) = app.emit(
        "pty-lost",
        serde_json::json!({ "subscription": subscription }),
    ) {
        // ponytail: not retried. A window that refuses an event has a full queue, so the bridge's events fail too and
        // its `window-resync` opens every mounted terminal again (S-RS-1); a refusal of this one alone leaves the view
        // out of step until that or its next mount. Retry here if that is ever seen.
        tracing::warn!(%error, subscription, "could not emit pty-lost");
    }
}

#[tauri::command]
pub async fn host_view_open(
    app: AppHandle,
    window: tauri::WebviewWindow,
    key: String,
    from_seq: String,
    cols: u16,
    rows: u16,
    on_data: Channel<HostViewEvent>,
) -> Result<HostViewAttach, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.host_view_open_with_loss(
            &key,
            &from_seq,
            cols,
            rows,
            Box::new(move |event| on_data.send(event).is_ok()),
            Box::new({
                let key = key.clone();
                move |view| {
                    let _ = window.emit_to(window.label(), "pty-lost", serde_json::json!({
                        "key": key, "terminal": view.terminal, "subscription": view.subscription,
                    }));
                }
            }),
        )
    })
    .await
}

#[tauri::command]
pub async fn host_view_ack(
    app: AppHandle,
    key: String,
    subscription: String,
    seq: String,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.host_view_ack(&key, &subscription, &seq)).await
}

#[tauri::command]
pub async fn host_view_detach(
    app: AppHandle,
    key: String,
    subscription: String,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.host_view_detach(&key, &subscription)).await
}

/// The view went (S-RS-4): its subscription ends, never a newer view's of the same session. Through the input route
/// `pty_open` recorded: no database.
#[tauri::command]
pub async fn pty_detach(
    app: AppHandle,
    session_id: String,
    subscription: u32,
) -> Result<(), String> {
    let core = state::core(&app)?;
    core.terminal
        .detach(&session_id, subscription)
        .map_err(|error| ipc_error(&error))
}

/// xterm parsed `units` more of the view's output (S-RS-5): a program held for the view goes on once it owes less than
/// FLOW_LOW. Through the input route `pty_open` recorded: no database.
#[tauri::command]
pub async fn pty_ack(
    app: AppHandle,
    session_id: String,
    subscription: u32,
    units: u32,
) -> Result<(), String> {
    let core = state::core(&app)?;
    core.terminal
        .ack(&session_id, subscription, units)
        .map_err(|error| ipc_error(&error))
}

#[tauri::command]
pub async fn terminal_send_text(app: AppHandle, id: String, text: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal_send_text(&id, &text)).await
}

/// A key never takes a blocking thread: `pty_write` only queues it for the PTY's writer thread (S-RS-3).
#[tauri::command]
pub async fn pty_write(app: AppHandle, session_id: String, data: String) -> Result<(), String> {
    let core = state::core(&app)?;
    core.pty_write(&session_id, &data)
        .map_err(|error| ipc_error(&error))
}

/// M27-T01: attaches a terminal tab's view to its shell, starting the shell in the session's folder when none runs (the
/// first view since the launch, or after the shell exited). Output and `pty-lost` as for `pty_open`.
#[tauri::command]
pub async fn term_open(
    app: AppHandle,
    tab_id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
) -> Result<PtyAttach, String> {
    let core = state::core(&app)?;
    // The subscription's number, and whether it was lost before `term_open` gave it (the backlog's own send can fail).
    let lost = Arc::new(Mutex::new((None::<u32>, false)));
    let (told, window) = (lost.clone(), app.clone());
    // spawning the shell stays off the async workers
    blocking(move || {
        let attached = core.term_open(
            &tab_id,
            cols,
            rows,
            Box::new(move |data| on_data.send(PtyChunk { data }).is_ok()),
            Box::new(move || {
                let mut lost = told.lock().unwrap_or_else(PoisonError::into_inner);
                match lost.0 {
                    Some(subscription) => pty_lost(&window, subscription),
                    None => lost.1 = true,
                }
            }),
        )?;
        if let Some(subscription) = attached.subscription {
            let mut lost = lost.lock().unwrap_or_else(PoisonError::into_inner);
            lost.0 = Some(subscription);
            if lost.1 {
                pty_lost(&app, subscription);
            }
        }
        Ok(attached)
    })
    .await
}

/// A terminal tab's keys, acknowledged once its shell's writer finishes.
#[tauri::command]
pub async fn term_write(app: AppHandle, tab_id: String, data: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.term_write(&tab_id, &data)).await
}

#[tauri::command]
pub async fn term_resize(
    app: AppHandle,
    tab_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let core = state::core(&app)?;
    core.term_resize(&tab_id, cols, rows)
        .map_err(|error| ipc_error(&error))
}

/// As `pty_ack`, for a terminal tab's view (S-RS-5).
#[tauri::command]
pub async fn term_ack(
    app: AppHandle,
    tab_id: String,
    subscription: u32,
    units: u32,
) -> Result<(), String> {
    let core = state::core(&app)?;
    core.term_ack(&tab_id, subscription, units)
        .map_err(|error| ipc_error(&error))
}

/// As `pty_detach`, for a terminal tab's view (S-RS-4): the shell runs on until its tab is closed.
#[tauri::command]
pub async fn term_detach(app: AppHandle, tab_id: String, subscription: u32) -> Result<(), String> {
    let core = state::core(&app)?;
    core.term_detach(&tab_id, subscription)
        .map_err(|error| ipc_error(&error))
}

/// M27-T02: whether a terminal tab's shell runs a command, asked before the tab closes; no database.
#[tauri::command]
pub async fn term_running_work(app: AppHandle, tab_id: String) -> Result<bool, String> {
    let core = state::core(&app)?;
    Ok(core.term_running_work(&tab_id))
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
