#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod commands;
mod notify;
mod state;

use std::sync::Arc;
use std::time::Instant;

use ac_core::Core;
use notify::Notifier;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

fn main() {
    tracing_subscriber::fmt().init();
    // Made here, not in `setup`: the event sink the core opens with needs it, and so do the window events below.
    let notifier = Arc::new(Notifier::new(true));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(notifier.clone())
        .on_window_event(|window, event| {
            // A toast's click is not reported on Windows: the window getting focus soon after one stands in for it.
            if let WindowEvent::Focused(focused) = event {
                if window.label() != "main" {
                    return;
                }
                let Some(notifier) = window.try_state::<Arc<Notifier>>() else {
                    return;
                };
                if let Some(id) = notifier.set_focused(*focused, Instant::now()) {
                    if let Err(e) = window.emit("open-session", serde_json::json!({ "id": id })) {
                        tracing::warn!("could not emit open-session: {e}");
                    }
                }
            }
        })
        .setup(move |app| {
            if let Some(window) = app.get_webview_window("main") {
                notifier.set_focused(window.is_focused().unwrap_or(true), Instant::now());
            }
            match open_core(app.handle(), notifier.clone()) {
                Ok(core) => {
                    if let Ok(sessions) = core.sessions.list() {
                        notifier.seed(&sessions);
                    }
                    app.manage(state::AppState { core });
                }
                // The window still loads; `app_info` returns this message and the UI shows it.
                Err(message) => {
                    tracing::error!("could not open the app data: {message}");
                    app.manage(state::StartupError(message));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::accounts::accounts_list,
            commands::accounts::account_add,
            commands::accounts::account_remove,
            commands::accounts::account_set_default,
            commands::app::app_info,
            commands::app::settings_get,
            commands::app::settings_set,
            commands::projects::projects_list,
            commands::projects::project_scan_folder,
            commands::projects::project_add,
            commands::projects::project_clone,
            commands::projects::project_create,
            commands::projects::project_update,
            commands::projects::project_remove,
            commands::hosts::hosts_list,
            commands::hosts::hosts_detect,
            commands::sessions::sessions_list,
            commands::sessions::session_create,
            commands::sessions::session_update,
            commands::sessions::session_delete,
            commands::sessions::session_open,
            commands::sessions::session_mark_read,
            commands::sessions::session_mark_unread,
            commands::sessions::session_focus,
            commands::sessions::session_sleep,
            commands::sessions::session_wake,
            commands::sessions::repo_branches,
            commands::pty::pty_open,
            commands::pty::pty_write,
            commands::pty::pty_resize,
            commands::system::open_in_editor,
            commands::git::git_status,
            commands::git::git_diff,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_discard,
            commands::git::git_commit,
            commands::usage::usage_list,
            commands::notify::ui_set_open_session,
            commands::notify::notify_test,
            commands::system::open_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agent Console");
}

fn open_core(app: &AppHandle, notifier: Arc<Notifier>) -> Result<Arc<Core>, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let sink = bridge::event_sink(app, notifier);
    Core::open(&data_dir, sink)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}
