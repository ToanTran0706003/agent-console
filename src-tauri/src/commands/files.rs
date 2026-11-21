use std::path::PathBuf;

use ac_core::model::{FileEntry, FileMatches, FileRead};
use ac_core::Core;
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// The folder a session works in: its worktree, or the project's folder for a session of a folder project.
fn folder(core: &Core, session_id: &str) -> ac_core::Result<PathBuf> {
    core.sessions.files_path(session_id)
}

/// What is directly inside `dir` of the session's folder ("" is the folder itself): folders first, then files, without `.git`
/// and what git ignores. Rejects a path that leaves the folder.
#[tauri::command]
pub async fn files_list(
    app: AppHandle,
    session_id: String,
    dir: String,
) -> Result<Vec<FileEntry>, String> {
    let core = state::core(&app)?;
    blocking(move || ac_core::files::list_dir(&folder(&core, &session_id)?, &dir)).await
}

/// One file of the session's folder for the viewer: its text, a picture as base64 (S-DT-9), or that it is binary or too large
/// (1 MB; a picture 20 MB). Rejects a path that leaves the folder, a folder, and a file that is not there.
#[tauri::command]
pub async fn files_read(
    app: AppHandle,
    session_id: String,
    path: String,
) -> Result<FileRead, String> {
    let core = state::core(&app)?;
    blocking(move || ac_core::files::read_file(&folder(&core, &session_id)?, &path)).await
}

/// The files of the session's folder whose path contains `query` (ignoring case), at most 300.
#[tauri::command]
pub async fn files_find(
    app: AppHandle,
    session_id: String,
    query: String,
) -> Result<FileMatches, String> {
    let core = state::core(&app)?;
    blocking(move || ac_core::files::find_files(&folder(&core, &session_id)?, &query)).await
}
