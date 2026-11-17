use ac_core::model::{AppInfo, Settings, SettingsPatch};
use tauri::AppHandle;

use crate::state;

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Result<AppInfo, String> {
    let core = state::core(&app)?;
    // The version probes start processes: keep them off the async worker.
    tauri::async_runtime::spawn_blocking(move || {
        let settings = core.settings.get().map_err(|e| e.to_string())?;
        let health = ac_core::health::detect_system(
            settings.claude_path.as_deref(),
            settings.codex_path.as_deref(),
        );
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
        let settings = core.settings.get()?;
        let mut report = ac_core::health::detect_system(
            settings.claude_path.as_deref(),
            settings.codex_path.as_deref(),
        );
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
