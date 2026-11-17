use ac_core::git::status;
use ac_core::model::GitStatus;
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// `git status` of the session's worktree (branch, ahead/behind, changed files). It runs git, so it stays off the async
/// workers. Rejects with "This session has no worktree" for a session of a folder project.
#[tauri::command]
pub async fn git_status(app: AppHandle, session_id: String) -> Result<GitStatus, String> {
    let core = state::core(&app)?;
    blocking(move || {
        let worktree = core.sessions.worktree_path(&session_id)?;
        Ok(status::status(&worktree)?)
    })
    .await
}
