use std::sync::Arc;

use ac_core::{error::ipc_error, Core, CoreError};
use tauri::{AppHandle, Manager};

/// Tauri managed state once the core opened. Commands take it as `State<'_, AppState>` or reach
/// it through [`core`].
pub struct AppState {
    pub core: Arc<Core>,
}

/// Managed instead of [`AppState`] when the core could not open.
pub struct StartupError {
    pub detail: String,
    ipc_message: String,
}

impl StartupError {
    pub fn from_detail(detail: String) -> Self {
        Self {
            ipc_message: detail.clone(),
            detail,
        }
    }

    pub fn from_core(error: CoreError) -> Self {
        Self {
            ipc_message: ipc_error(&error),
            detail: error.to_string(),
        }
    }
}

/// The core, or the message explaining why it could not open.
pub fn core(app: &AppHandle) -> Result<Arc<Core>, String> {
    core_with_error(app, |error| error.ipc_message.clone())
}

/// The core for a command that wraps startup failures in its own structured error.
pub fn core_with_error_detail(app: &AppHandle) -> Result<Arc<Core>, String> {
    core_with_error(app, |error| error.detail.clone())
}

fn core_with_error(
    app: &AppHandle,
    startup_message: impl FnOnce(&StartupError) -> String,
) -> Result<Arc<Core>, String> {
    if let Some(state) = app.try_state::<AppState>() {
        return Ok(state.core.clone());
    }
    Err(app
        .try_state::<StartupError>()
        .map(|error| startup_message(&error))
        .unwrap_or_else(|| "The app is still starting".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-GL-13
    #[test]
    fn startup_error_keeps_detail_and_ipc_message() {
        let error = StartupError::from_core(CoreError::Invalid("cannot open data".into()));
        assert_eq!(error.detail, "cannot open data");
        assert_eq!(error.ipc_message, "[invalid] cannot open data");

        let error = StartupError::from_detail("cannot resolve data path".into());
        assert_eq!(error.detail, error.ipc_message);
    }
}
