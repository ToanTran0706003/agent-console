#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod commands;
mod logging;
mod state;

use std::sync::Arc;

use ac_core::Core;
use tauri::{AppHandle, Manager};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(logging::init_logging(&data_dir));
            match open_core(app.handle()) {
                Ok(core) => {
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
            commands::sessions::session_send,
            commands::sessions::session_stop,
            commands::sessions::session_queue_list,
            commands::sessions::session_queue_remove,
            commands::sessions::session_queue_send_now,
            commands::sessions::session_queue_clear,
            commands::sessions::session_permission,
            commands::pty::pty_open,
            commands::pty::pty_write,
            commands::pty::pty_resize,
            commands::system::open_in_editor,
            commands::ledger::ledger_draft,
            commands::ledger::ledger_prior_for_text,
            commands::ledger::ledger_write,
            commands::ledger::ledger_discard,
            commands::ledger::ledger_badges,
            commands::app::health_check,
            commands::app::logs_dir
        ])
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                shutdown(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Agent Console")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                shutdown(app);
            }
        });
}

fn open_core(app: &AppHandle) -> Result<Arc<Core>, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let sink = Arc::new(bridge::TauriSink(app.clone()));
    Core::open(&data_dir, sink)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

fn shutdown(app: &AppHandle) {
    // Core::shutdown is idempotent; close and exit events may both reach this hook.
    if let Some(state) = app.try_state::<state::AppState>() {
        state.core.shutdown();
    }
}
