#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background_scheme;
mod bridge;
#[cfg(any(windows, test))]
mod clipboard;
mod commands;
mod fonts;
mod logging;
mod notify;
mod quit;
mod state;
mod tray;
mod ui_heartbeat;
mod window_recreate;
mod window_visible;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use ac_core::Core;
use notify::Notifier;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

fn main() {
    // Made here, not in `setup`: the event sink the core opens with needs it, and so do the window events below.
    let notifier = Arc::new(Notifier::new(true));
    tauri::Builder::default()
        // First, as the plugin asks: a second launch brings this window back (from the tray too) instead of opening the
        // same data folder twice.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(notifier.clone())
        .manage(Mutex::new(quit::QuitGate::default()))
        .manage(window_visible::WindowVisible::default())
        .manage(ui_heartbeat::UiHeartbeat::default())
        .manage(window_recreate::Recreating::default())
        .register_asynchronous_uri_scheme_protocol("acbg", background_scheme::handle)
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                WindowEvent::Resized(size) => {
                    window_visible::set(
                        window.app_handle(),
                        size.width > 0
                            && size.height > 0
                            && !window.is_minimized().unwrap_or(false)
                            && window.is_visible().unwrap_or(true),
                    );
                }
                // A toast's click is not reported on Windows: the window getting focus soon after one stands in for it.
                WindowEvent::Focused(focused) => {
                    window_visible::sync(window);
                    window_focus_to_core(window.app_handle(), *focused);
                    let Some(notifier) = window.try_state::<Arc<Notifier>>() else {
                        return;
                    };
                    if let Some(id) = notifier.set_focused(*focused, Instant::now()) {
                        if let Err(e) = window.emit("open-session", serde_json::json!({ "id": id }))
                        {
                            tracing::warn!("could not emit open-session: {e}");
                        }
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    quit::close(window);
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(logging::init_logging(&data_dir));
            // S-RS-27: the log above is non-blocking and can lose its last lines; a panic from here on also goes to
            // logs/panic.log at once.
            ac_core::crash::install_panic_hook(logging::logs_dir(&data_dir));
            let mut first_focus = true;
            if let Some(window) = app.get_webview_window("main") {
                first_focus = window.is_focused().unwrap_or(true);
                notifier.set_focused(first_focus, Instant::now());
                window_visible::sync(&window.as_ref().window());
            }
            match open_core(app.handle(), notifier.clone()) {
                Ok(core) => {
                    // Startup ownership checks must pass before replacing a previous run's mark.
                    match ac_core::crash::begin_run(&data_dir, env!("CARGO_PKG_VERSION")) {
                        Ok(last_run) => {
                            app.manage(commands::app::LastRun(last_run));
                        }
                        Err(e) => tracing::error!("could not read or write the run mark: {e}"),
                    }
                    if let Ok(sessions) = core.sessions.list() {
                        notifier.seed(&sessions);
                    }
                    // the CLI probe app_info answers from, run while the window loads
                    let warm = core.clone();
                    std::thread::spawn(move || warm.health(false));
                    app.manage(state::AppState { core });
                    // The core's first window focus, as the notifier's above: it needs the core, which opened only now.
                    window_focus_to_core(app.handle(), first_focus);
                }
                // The window still loads; `app_info` returns this message and the UI shows it.
                Err(error) => {
                    tracing::error!("could not open the app data: {}", error.detail);
                    app.manage(error);
                }
            }
            ui_heartbeat::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::accounts::accounts_list,
            commands::accounts::accounts_scan,
            commands::accounts::account_use_scanned,
            commands::hosts::host_sign_ins,
            commands::hosts::ssh_config_hosts,
            commands::accounts::sync_orca_accounts,
            commands::accounts::account_remove,
            commands::accounts::account_select,
            commands::accounts::accounts_env_warning,
            commands::accounts::account_switch_confirm,
            commands::accounts::account_switch_answer,
            commands::sessions::session_restart_on_choice,
            commands::accounts::account_login,
            commands::accounts::account_login_code,
            commands::accounts::account_login_cancel,
            commands::accounts::account_add_isolated,
            commands::auth::auth_status,
            commands::auth::open_login_url,
            commands::auth::open_docs_url,
            commands::app::app_info,
            commands::app::ui_pong,
            commands::app::app_restart,
            commands::app::app_quit,
            commands::app::app_quit_pending,
            commands::app::app_quit_cancel,
            commands::app::settings_get,
            commands::app::settings_set,
            commands::background::background_import,
            commands::background::background_clear,
            commands::app::keybindings_path,
            commands::app::keybindings_reload,
            commands::cleanup::cleanup_preview,
            commands::cleanup::cleanup_run,
            commands::cleanup::cleanup_confirm_rules,
            commands::db::db_connections_list,
            commands::db::db_connection_save,
            commands::db::db_connection_duplicate,
            commands::db::db_connection_status,
            commands::db::db_connection_delete,
            commands::db::db_connection_test,
            commands::db::db_parse_uri,
            commands::db::db_disconnect,
            commands::db::db_databases,
            commands::db::db_schemas,
            commands::db::db_catalog,
            commands::db::db_objects,
            commands::db::db_table_info,
            commands::db::db_object_ddl,
            commands::db::db_split,
            commands::db::db_run,
            commands::db::db_fetch,
            commands::db::db_cancel,
            commands::db::db_close_tab,
            commands::db::db_history,
            commands::db::db_export,
            commands::projects::projects_list,
            commands::projects::project_scan_folder,
            commands::projects::project_add,
            commands::projects::project_add_remote,
            commands::projects::project_attach_repo,
            commands::projects::project_detach_repo,
            commands::projects::project_set_local_repo_path,
            commands::projects::project_clone,
            commands::projects::project_create,
            commands::projects::project_update,
            commands::projects::project_remove_preview,
            commands::projects::project_remove,
            commands::projects::project_dir_list,
            commands::projects::branch_prefix_check,
            commands::projects::branch_name_preview,
            commands::hosts::hosts_list,
            commands::hosts::hosts_detect,
            commands::hosts::ssh_check_start,
            commands::hosts::ssh_check_step,
            commands::hosts::ssh_check_cancel,
            commands::hosts::ssh_host_load_key,
            commands::hosts::hosts_add_ssh,
            commands::hosts::hosts_add_docker,
            commands::hosts::host_update,
            commands::hosts::host_remove,
            commands::hosts::host_repo_path,
            commands::hosts::host_set_repo_path,
            commands::hosts::host_preflight,
            commands::hosts::host_ports,
            commands::hosts::port_forward,
            commands::hosts::port_forward_stop,
            commands::hosts::host_open_vscode,
            commands::hosts::ssh_aliases,
            commands::monitor::monitor_snapshot,
            commands::ops::ops_jobs,
            commands::ops::provision_check,
            commands::ops::provision_terminal,
            commands::ops::wsl_distros,
            commands::ops::wsl_export,
            commands::ops::wsl_import,
            commands::ops::wsl_clone,
            commands::ops::wsl_start,
            commands::ops::wsl_stop,
            commands::ops::ops_job_cancel,
            commands::ops::placement_suggest,
            commands::ops::dev_servers,
            commands::ops::disk_scan,
            commands::ops::disk_report,
            commands::ops::disk_cleanup,
            commands::ops::backup_need,
            commands::ops::backup_create,
            commands::ops::backup_list,
            commands::ops::backup_delete,
            commands::monitor::monitor_history,
            commands::monitor::monitor_sessions,
            commands::monitor::host_info,
            commands::monitor::monitor_watch,
            commands::ubuntu::lost_list,
            commands::ubuntu::reboot_check,
            commands::ubuntu::reboot_start,
            commands::ubuntu::reboot_cancel,
            commands::ubuntu::reboot_status,
            // M13-T16: read-only watchdog (separate from SSH-key commands).
            commands::ubuntu::watchdog_report,
            commands::ubuntu::watchdog_act,
            commands::ubuntu::session_set_limits,
            commands::ubuntu::team_set_limits,
            commands::ubuntu::session_scroll,
            commands::ubuntu::session_clear_history,
            commands::ubuntu::monitor_reopen,
            commands::ubuntu::session_reconnect_stop,
            commands::ubuntu::lost_dismiss,
            commands::ubuntu::lost_restore,
            commands::ubuntu::team_restore,
            commands::ubuntu::team_pending_count,
            commands::ubuntu::team_pending_discard,
            commands::sessions::sessions_list,
            commands::sessions::chat_image,
            commands::sessions::session_create,
            commands::sessions::session_update,
            commands::sessions::session_delete,
            commands::sessions::session_delete_preview,
            commands::sessions::deletion_waive_archive,
            commands::sessions::session_open,
            commands::sessions::session_transcript_page,
            commands::sessions::session_task_transcript,
            commands::sessions::session_transcript_item,
            commands::sessions::session_mark_read,
            commands::sessions::session_mark_unread,
            commands::sessions::session_focus,
            commands::tabs::tabs_get,
            commands::tabs::tabs_open,
            commands::tabs::tabs_activate,
            commands::tabs::tabs_close,
            commands::tabs::tabs_pin,
            commands::tabs::tabs_move,
            commands::sessions::session_sleep,
            commands::sessions::session_wake,
            commands::sessions::session_reconnect,
            commands::pty::host_quick_terminal,
            commands::ubuntu::ssh_key_create,
            commands::ubuntu::ssh_key_list,
            commands::ubuntu::ssh_key_delete,
            commands::ubuntu::ssh_key_install_terminal,
            commands::sessions::repo_branches,
            commands::sessions::session_branch_plan,
            commands::sessions::delivery_list,
            commands::sessions::delivery_retry,
            commands::sessions::delivery_discard,
            commands::sessions::draft_get,
            commands::sessions::draft_put,
            commands::sessions::draft_remove,
            commands::sessions::draft_attachments_missing,
            commands::sessions::session_send,
            commands::sessions::session_stop,
            commands::sessions::session_agent_restart,
            commands::sessions::session_queue_list,
            commands::sessions::session_queue_remove,
            commands::sessions::session_queue_send_now,
            commands::sessions::session_queue_clear,
            commands::sessions::session_queue_resume,
            commands::sessions::session_permission,
            commands::sessions::session_peek,
            commands::pty::pty_open,
            commands::pty::host_view_open,
            commands::pty::host_view_ack,
            commands::pty::host_view_detach,
            commands::pty::pty_detach,
            commands::pty::pty_ack,
            commands::pty::pty_write,
            commands::pty::terminal_send_text,
            commands::pty::pty_resize,
            commands::pty::pty_list,
            commands::pty::host_stop_all_local,
            commands::pty::host_set_tray_count_text,
            commands::pty::pty_kill,
            commands::pty::pty_kill_all,
            commands::pty::term_open,
            commands::pty::term_write,
            commands::pty::term_resize,
            commands::pty::term_ack,
            commands::pty::term_detach,
            commands::pty::term_running_work,
            commands::system::open_in_editor,
            commands::system::open_in_editor_at,
            commands::system::open_in,
            commands::system::app_command_check,
            commands::system::fonts_installed,
            commands::system::terminal_available_shells,
            commands::git::git_status,
            commands::git::git_diff,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_discard,
            commands::git::git_commit,
            commands::git::git_commit_undo,
            commands::git::commit_message_suggest,
            commands::usage::usage_list,
            commands::usage::usage_stats,
            commands::usage::session_search,
            commands::usage::session_search_status,
            commands::notify::ui_set_open_session,
            commands::notify::notify_test,
            commands::system::open_folder,
            commands::system::open_file,
            commands::system::reveal_file,
            commands::system::open_url,
            commands::system::attachments_from_clipboard,
            commands::ledger::ledger_draft,
            commands::ledger::ledger_prior_for_text,
            commands::ledger::ledger_write,
            commands::ledger::ledger_discard,
            commands::ledger::ledger_badges,
            commands::app::health_check,
            commands::app::logs_dir,
            commands::app::storage_info,
            commands::app::storage_compact,
            commands::app::export_diagnostics,
            commands::sessions::session_commands,
            commands::sessions::session_answer_question,
            commands::sessions::session_set_permission_mode,
            commands::sessions::session_models,
            commands::sessions::agent_models,
            commands::sessions::session_set_model_settings,
            commands::sessions::session_set_fast,
            commands::sessions::session_compact,
            commands::files::files_list,
            commands::files::files_read,
            commands::files::files_find,
            commands::team::team_view,
            commands::team::team_budget_set,
            commands::team::team_requests,
            commands::team::team_spawn_answer,
            commands::team::team_stop_all,
            commands::team::team_worker_retry,
            commands::agent_switch::handoff_preview,
            commands::agent_switch::session_switch_agent
        ])
        .build(tauri::generate_context!())
        .expect("error while building Termplex")
        .run(|app, event| {
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Destroyed,
                ..
            } = &event
            {
                if let Ok(core) = state::core(app) {
                    core.ssh_cancel_window(label);
                }
            }
            // Destroying the only window (window_recreate) raises ExitRequested: it is not a quit.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                // Only that exit has no code; an explicit quit (`AppHandle::exit`) carries one and goes through.
                if window_recreate::exit_blocked(
                    app.state::<window_recreate::Recreating>().get(),
                    *code,
                ) {
                    api.prevent_exit();
                    return;
                }
            }
            // Let OS session-end requests proceed without a confirmation.
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                shutdown(app);
            }
            // S-RS-27: the run closed normally, after the core shut down: its mark goes. Nowhere else.
            if matches!(event, tauri::RunEvent::Exit)
                && app.try_state::<commands::app::LastRun>().is_some()
            {
                if let Ok(data_dir) = app.path().app_data_dir() {
                    ac_core::crash::end_run(&data_dir);
                }
            }
        });
}

fn open_core(app: &AppHandle, notifier: Arc<Notifier>) -> Result<Arc<Core>, state::StartupError> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| state::StartupError::from_detail(error.to_string()))?;
    let sink = bridge::event_sink(app, notifier);
    let binary = app
        .path()
        .resolve(
            "host/termplex-host.exe",
            tauri::path::BaseDirectory::Resource,
        )
        .map_err(|error| state::StartupError::from_detail(error.to_string()))?;
    let host = ac_core::host_client::HostPaths {
        binary,
        root: data_dir.clone(),
    };
    Core::open_with_host(&data_dir, sink, host)
        .map(Arc::new)
        .map_err(state::StartupError::from_core)
}

/// S-NT-1: tells the core whether the main window has the focus (in the background, minimised or hidden in the tray
/// it does not), so the open session's turns count as unseen while the user is away. On a blocking thread, never on
/// the window's: turning it true marks the open session read, which waits for the database. A blur and a focus can
/// come a moment apart and blocking tasks run in any order, so each task applies the latest focus, one at a time: the
/// last to run leaves the core right.
fn window_focus_to_core(app: &AppHandle, focused: bool) {
    static LATEST: AtomicBool = AtomicBool::new(true);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    LATEST.store(focused, Ordering::SeqCst);
    let Some(state) = app.try_state::<state::AppState>() else {
        return;
    };
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        core.sessions
            .set_window_focused(LATEST.load(Ordering::SeqCst));
    });
}

fn shutdown(app: &AppHandle) {
    if !quit::gate(app).start_shutdown() {
        return;
    }
    tray::remove(app);
    if let Some(notifier) = app.try_state::<Arc<Notifier>>() {
        notifier.begin_shutdown();
    }
    if let Some(state) = app.try_state::<state::AppState>() {
        state.core.shutdown();
    }
}
