use std::path::Path;

use ac_core::git::{diff, status, GitError};
use ac_core::model::GitStatus;
use tauri::AppHandle;

use super::{blocking, ipc_error};
use crate::state;

/// `git status` of the session's worktree (branch, ahead/behind, changed files). It runs git, so it stays off the async
/// workers. Rejects with "This session has no worktree" for a session of a folder project.
#[tauri::command]
pub async fn git_status(app: AppHandle, session_id: String) -> Result<GitStatus, String> {
    let core = state::core(&app)?;
    blocking(move || {
        let (runner, worktree) = core.sessions.git_context(&session_id)?;
        Ok(status::status_with_runner(&runner, Path::new(&worktree))?)
    })
    .await
}

/// The unified diff of one file; `staged` picks the index side or the worktree side (an untracked file is all additions).
#[tauri::command]
pub async fn git_diff(
    app: AppHandle,
    session_id: String,
    path: String,
    staged: bool,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || {
        let (runner, worktree) = core.sessions.git_context(&session_id)?;
        let preference = core.settings.get()?.source_control.compare_base;
        Ok(diff::diff_file_with_runner(
            &runner, &worktree, &path, staged, preference,
        )?)
    })
    .await
}

/// Suggests text only; recipe failures reject with a readable string.
#[tauri::command]
pub async fn commit_message_suggest(app: AppHandle, session_id: String) -> Result<String, String> {
    state::core(&app)?
        .commit_message_suggest(&session_id)
        .await
        .map_err(|error| ipc_error(&error))
}

#[tauri::command]
pub async fn git_stage(
    app: AppHandle,
    session_id: String,
    paths: Vec<String>,
) -> Result<GitStatus, String> {
    change(app, session_id, move |worktree| {
        diff::stage(worktree, &paths)
    })
    .await
}

#[tauri::command]
pub async fn git_unstage(
    app: AppHandle,
    session_id: String,
    paths: Vec<String>,
) -> Result<GitStatus, String> {
    change(app, session_id, move |worktree| {
        diff::unstage(worktree, &paths)
    })
    .await
}

/// Throws the changes of the paths away. Every path is checked to lie inside the worktree before anything is touched.
#[tauri::command]
pub async fn git_discard(
    app: AppHandle,
    session_id: String,
    paths: Vec<String>,
) -> Result<GitStatus, String> {
    change(app, session_id, move |worktree| {
        diff::discard(worktree, &paths)
    })
    .await
}

/// Commits what is staged. Never pushes (ARCHITECTURE §8.1).
#[tauri::command]
pub async fn git_commit(
    app: AppHandle,
    session_id: String,
    message: String,
) -> Result<GitStatus, String> {
    change(app, session_id, move |worktree| {
        diff::commit(worktree, &message)
    })
    .await
}

/// Runs one change in the session's worktree, then answers with the fresh status so the UI never has to merge one.
async fn change(
    app: AppHandle,
    session_id: String,
    run: impl FnOnce(&Path) -> Result<(), GitError> + Send + 'static,
) -> Result<GitStatus, String> {
    let core = state::core(&app)?;
    blocking(move || {
        let worktree = core.sessions.worktree_path(&session_id)?;
        run(&worktree)?;
        Ok(status::status(&worktree)?)
    })
    .await
}
