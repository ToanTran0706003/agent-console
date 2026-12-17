use ac_core::model::{AppInfo, Settings, SettingsPatch};
use ac_core::RunningWork;
use tauri::{AppHandle, Manager};

use crate::{quit, state};

/// S-RS-27: the mark the last run left, read once at this start (`crash::begin_run` in `setup`); `None` when it closed
/// normally.
pub struct LastRun(pub Option<ac_core::crash::UncleanExit>);

#[tauri::command]
pub async fn ui_pong(app: AppHandle, seq: u32) {
    app.state::<crate::ui_heartbeat::UiHeartbeat>()
        .pong(seq, std::time::Instant::now());
}

#[tauri::command]
pub async fn app_restart(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub fn app_quit(app: AppHandle, force: bool) {
    quit::request_quit(&app, force);
}

#[tauri::command]
pub fn app_quit_pending(app: AppHandle) -> Option<RunningWork> {
    quit::gate(&app).pending_work()
}

#[tauri::command]
pub fn app_quit_cancel(app: AppHandle) {
    quit::gate(&app).cancel();
}

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Result<AppInfo, String> {
    let core = state::core(&app)?;
    let unclean_exit = app.try_state::<LastRun>().and_then(|last| last.0.clone());
    // The versions come from the last probe (warmed at startup); a first probe starts processes: off the async worker.
    tauri::async_runtime::spawn_blocking(move || {
        let health = core
            .health(false)
            .map_err(|error| super::ipc_error(&error))?;
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: core.data_dir.to_string_lossy().into_owned(),
            git_version: health.git,
            claude_version: health.claude,
            codex_version: health.codex,
            default_ledger_template: ac_core::ledger::DEFAULT_LEDGER_TEMPLATE.into(),
            unclean_exit,
        })
    })
    .await
    .map_err(super::join)?
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Result<Settings, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.settings.get_for_editing()).await
}

#[tauri::command]
pub async fn keybindings_path(app: AppHandle) -> Result<String, String> {
    Ok(state::core(&app)?.keybindings_path())
}

#[tauri::command]
pub async fn keybindings_reload(
    app: AppHandle,
) -> Result<ac_core::keybindings_file::KeybindingsReload, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.keybindings_reload()).await
}

#[tauri::command]
pub async fn settings_set(app: AppHandle, patch: SettingsPatch) -> Result<Settings, String> {
    let core = state::core(&app)?;
    super::blocking(move || {
        let sync = patch.orca_import_enabled.is_some();
        let saved = core.team.set_global_settings(patch)?;
        if sync {
            core.sync_orca_accounts()?;
        }
        Ok(saved)
    })
    .await
}

#[tauri::command]
pub async fn health_check(app: AppHandle) -> Result<ac_core::health::HealthReport, String> {
    let core = state::core(&app)?;
    super::blocking(move || {
        // probes again: Settings' checks run after the user installed or moved a CLI
        let mut report = core.health(true)?;
        report.webview = tauri::webview_version().ok();
        Ok(report)
    })
    .await
}

/// S-HD-5: sizes of the database, its backups and the free space of its drive.
#[tauri::command]
pub async fn storage_info(app: AppHandle) -> Result<ac_core::storage::StorageInfo, String> {
    let core = state::core(&app)?;
    super::blocking(move || Ok(core.storage_info())).await
}

/// S-HD-5: checkpoint + VACUUM; other database work waits until it ends.
#[tauri::command]
pub async fn storage_compact(app: AppHandle) -> Result<ac_core::storage::CompactResult, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.storage_compact()).await
}

#[tauri::command]
pub async fn logs_dir(app: AppHandle) -> Result<String, String> {
    let core = state::core(&app)?;
    Ok(crate::logging::logs_dir(&core.data_dir)
        .to_string_lossy()
        .into_owned())
}

/// S-SE-15: writes settings, versions and build info (without logs) to `path`; returns its size in bytes.
#[tauri::command]
pub async fn export_diagnostics(app: AppHandle, path: String) -> Result<u64, String> {
    let core = state::core(&app)?;
    let webview = tauri::webview_version().ok();
    super::blocking(move || {
        let health = core.health(false)?;
        let versions = [
            ("app", Some(env!("CARGO_PKG_VERSION").to_owned())),
            (
                "os",
                Some(format!(
                    "{} {}",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                )),
            ),
            ("git", health.git),
            ("claude", health.claude),
            ("codex", health.codex),
            ("webview", webview),
        ]
        .into_iter()
        .map(|(name, version)| format!("{name}: {}\n", version.as_deref().unwrap_or("not found")))
        .collect::<String>();
        let settings = serde_json::to_value(core.settings.get()?)
            .map_err(|e| ac_core::CoreError::Invalid(e.to_string()))?;
        let home = std::env::var("USERPROFILE").ok();
        let user = std::env::var("USERNAME").ok();
        ac_core::diagnostics::export(
            std::path::Path::new(&path),
            &crate::logging::logs_dir(&core.data_dir),
            &versions,
            &settings,
            home.as_deref(),
            user.as_deref(),
        )
    })
    .await
}
