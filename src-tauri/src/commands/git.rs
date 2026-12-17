use std::path::Path;

use ac_core::git::{diff, status, GitError, Runner};
use ac_core::model::{CommitResult, CommitReview, GitStatus};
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
    change(app, session_id, move |runner, worktree| {
        diff::stage_with_runner(runner, worktree, &paths)
    })
    .await
}

#[tauri::command]
pub async fn git_unstage(
    app: AppHandle,
    session_id: String,
    paths: Vec<String>,
) -> Result<GitStatus, String> {
    change(app, session_id, move |runner, worktree| {
        diff::unstage_with_runner(runner, worktree, &paths)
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
    let core = state::core(&app)?;
    blocking(move || {
        let worktree = core.sessions.worktree_path(&session_id)?;
        diff::discard(&worktree, &paths)?;
        Ok(status::status(&worktree)?)
    })
    .await
}

/// Commits the reviewed staged tree and returns Git's commit identity (ARCHITECTURE §8.1).
#[tauri::command]
pub async fn git_commit(
    app: AppHandle,
    session_id: String,
    message: String,
    review: CommitReview,
) -> Result<CommitResult, String> {
    change(app, session_id, move |runner, worktree| {
        diff::commit_reviewed_with_runner(runner, Path::new(worktree), &message, &review)
    })
    .await
}

#[tauri::command]
pub async fn git_commit_undo(
    app: AppHandle,
    session_id: String,
    commit: String,
    review: CommitReview,
) -> Result<(), String> {
    change(app, session_id, move |runner, worktree| {
        diff::undo_reviewed_commit_with_runner(runner, Path::new(worktree), &commit, &review)
    })
    .await
}

async fn change<T: Send + 'static>(
    app: AppHandle,
    session_id: String,
    run: impl FnOnce(&Runner, &str) -> Result<T, GitError> + Send + 'static,
) -> Result<T, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.change_git_worktree(&session_id, run)).await
}
