use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::notify::{self, Notifier};
use crate::state;

/// The session whose chat is on screen, or `None` when none is (the grid, the settings): the UI tells the core on every
/// change, so a session that is open in the focused window does not toast.
#[tauri::command]
pub async fn ui_set_open_session(
    notifier: State<'_, Arc<Notifier>>,
    session_id: Option<String>,
) -> Result<(), String> {
    notifier.set_open_session(session_id);
    Ok(())
}

/// Shows a toast in the current language, so Settings can offer "Send test notification". Rejects with the reason when
/// Windows or the plugin refuses.
#[tauri::command]
pub async fn notify_test(app: AppHandle) -> Result<(), String> {
    let language = state::core(&app)?
        .settings
        .get()
        .map_err(|e| e.to_string())?
        .language;
    let (title, body) = notify::test_text(language);
    notify::show(&app, &title, &body)
}
