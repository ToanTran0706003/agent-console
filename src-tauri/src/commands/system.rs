use std::path::PathBuf;

use super::blocking;

/// Opens a folder in VS Code (`code <path>`). Rejects with "VS Code (code) not found on PATH" when it is not installed.
#[tauri::command]
pub async fn open_in_editor(path: String) -> Result<(), String> {
    blocking(move || ac_core::open::open_in_editor(&PathBuf::from(path))).await
}
