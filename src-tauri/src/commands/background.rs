use std::path::Path;

use ac_core::{
    background::{BackgroundError, BackgroundErrorKind, BackgroundService},
    model::Settings,
};
use tauri::AppHandle;

use crate::state;

#[tauri::command]
pub async fn background_import(app: AppHandle, path: String) -> Result<Settings, BackgroundError> {
    let core = state::core(&app).map_err(command_error)?;
    tauri::async_runtime::spawn_blocking(move || {
        // SettingsService emits settings-changed through the core sink, just as settings_set does.
        BackgroundService::new(core.data_dir.clone(), core.settings.clone())
            .import(Path::new(&path))
    })
    .await
    .map_err(|error| command_error(error.to_string()))?
}

#[tauri::command]
pub async fn background_clear(app: AppHandle) -> Result<Settings, String> {
    let core = state::core(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        BackgroundService::new(core.data_dir.clone(), core.settings.clone()).clear()
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())
}

fn command_error(message: String) -> BackgroundError {
    BackgroundError {
        kind: BackgroundErrorKind::Io,
        message,
        limit: None,
        actual: None,
        width: None,
        height: None,
    }
}
