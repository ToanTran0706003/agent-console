use ac_core::model::{CreateSessionInput, Session, SessionPatch, TranscriptItem};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn sessions_list(app: AppHandle) -> Result<Vec<Session>, String> {
    state::core(&app)?
        .sessions
        .list()
        .map_err(|e| e.to_string())
}

/// `git worktree add` can take a while on a big repository: off the async workers.
#[tauri::command]
pub async fn session_create(app: AppHandle, input: CreateSessionInput) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.create(input)).await
}

#[tauri::command]
pub async fn session_update(
    app: AppHandle,
    id: String,
    patch: SessionPatch,
) -> Result<Session, String> {
    state::core(&app)?
        .sessions
        .update(&id, patch)
        .map_err(|e| e.to_string())
}

/// `true` when the branch was deleted too (only when `delete_branch` and the branch is merged).
#[tauri::command]
pub async fn session_delete(
    app: AppHandle,
    id: String,
    delete_branch: bool,
) -> Result<bool, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.delete(&id, delete_branch)).await
}

#[tauri::command]
pub async fn session_open(app: AppHandle, id: String) -> Result<Vec<TranscriptItem>, String> {
    state::core(&app)?
        .sessions
        .open(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn session_mark_read(app: AppHandle, id: String) -> Result<(), String> {
    state::core(&app)?
        .sessions
        .mark_read(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn session_mark_unread(app: AppHandle, id: String) -> Result<(), String> {
    state::core(&app)?
        .sessions
        .mark_unread(&id)
        .map_err(|e| e.to_string())
}

/// The session whose chat is on screen (`None` when none is): events appended to it stay read.
#[tauri::command]
pub async fn session_focus(app: AppHandle, id: Option<String>) -> Result<(), String> {
    state::core(&app)?.sessions.set_focused(id);
    Ok(())
}

/// Ends the session's process (a chat session's agent, a terminal session's shell) and keeps its worktree and transcript.
#[tauri::command]
pub async fn session_sleep(app: AppHandle, id: String) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.sleep_session(&id)).await
}

/// Starts it again: a chat session resumes its conversation with the agent's saved reference.
#[tauri::command]
pub async fn session_wake(app: AppHandle, id: String) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.wake_session(&id)).await
}

#[tauri::command]
pub async fn repo_branches(app: AppHandle, repo_id: String) -> Result<Vec<String>, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.repo_branches(&repo_id)).await
}
