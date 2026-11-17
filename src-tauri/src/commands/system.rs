use std::path::PathBuf;

use super::blocking;

/// Opens a folder in VS Code (`cmd /C code <path>`), waiting up to five seconds to learn whether it started. Rejects with
/// the way to put `code` on the PATH when it is not installed, and with "Path does not exist" for a folder that is gone.
#[tauri::command]
pub async fn open_in_editor(path: String) -> Result<(), String> {
    blocking(move || ac_core::open::open_in_editor(&PathBuf::from(path))).await
}

/// Opens a folder in Explorer. Rejects with "Path does not exist" for a folder that is gone; Explorer's exit code is ignored.
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    blocking(move || ac_core::open::open_folder(&PathBuf::from(path))).await
}
