use std::sync::Arc;

use ac_core::Core;
use tauri::{AppHandle, Manager};

/// Tauri managed state once the core opened. Commands take it as `State<'_, AppState>` or reach
/// it through [`core`].
pub struct AppState {
    pub core: Arc<Core>,
}

/// Managed instead of [`AppState`] when the core could not open. The window still loads, and
/// [`core`] turns this into the `Err(message)` the UI shows.
pub struct StartupError(pub String);

/// The core, or the message explaining why it could not open.
pub fn core(app: &AppHandle) -> Result<Arc<Core>, String> {
    if let Some(state) = app.try_state::<AppState>() {
        return Ok(state.core.clone());
    }
    Err(app
        .try_state::<StartupError>()
        .map(|e| e.0.clone())
        .unwrap_or_else(|| "The app is still starting".to_string()))
}
