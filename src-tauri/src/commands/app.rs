use ac_core::model::{AppInfo, Settings, SettingsPatch};
use tauri::AppHandle;

use crate::state;

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Result<AppInfo, String> {
    let core = state::core(&app)?;
    // The versions come from the last probe (warmed at startup); a first probe starts processes: off the async worker.
    tauri::async_runtime::spawn_blocking(move || {
        let health = core.health(false).map_err(|e| e.to_string())?;
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: core.data_dir.to_string_lossy().into_owned(),
            git_version: health.git,
            claude_version: health.claude,
            codex_version: health.codex,
            default_ledger_template: ac_core::ledger::DEFAULT_LEDGER_TEMPLATE.into(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Result<Settings, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.settings.get()).await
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
        let saved = core.settings.set(patch)?;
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

#[tauri::command]
pub async fn logs_dir(app: AppHandle) -> Result<String, String> {
    let core = state::core(&app)?;
    Ok(crate::logging::logs_dir(&core.data_dir)
        .to_string_lossy()
        .into_owned())
}
