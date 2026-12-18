use ac_core::agents::event::PermissionDecision;
use ac_core::model::{
    AgentCommand, AgentKind, AgentModel, BranchMergeProof, BranchPlan, ComposerDraft,
    CreateSessionInput, DeletePreview, DraftKind, LocalOnlyFiles, PermissionMode, QueuedMessage,
    SendOutcome, Session, SessionDeleteResult, SessionPatch, SessionPeek, TranscriptItem,
    TranscriptPage,
};
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// S-MD-1: the catalog last sent by the session's agent.
#[tauri::command]
pub async fn session_models(app: AppHandle, id: String) -> Result<Vec<AgentModel>, String> {
    Ok(state::core(&app)?.chat.models(&id))
}

/// S-SE-5: offline fallbacks plus models reported during this run; no session required.
#[tauri::command]
pub async fn agent_models(app: AppHandle, agent: AgentKind) -> Result<Vec<AgentModel>, String> {
    Ok(state::core(&app)?.chat.agent_models(agent))
}

#[tauri::command]
pub async fn session_set_model_settings(
    app: AppHandle,
    id: String,
    model: Option<String>,
    effort: Option<String>,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.set_model_settings(&id, model, effort)).await
}

/// S-MD-1: Fast on or off, where the model offers it.
#[tauri::command]
pub async fn session_set_fast(app: AppHandle, id: String, fast: bool) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.set_fast(&id, fast)).await
}

/// S-CX-2: the provider-specific compact operation.
#[tauri::command]
pub async fn session_compact(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.compact(&id)).await
}

/// S-IMG-3: a picture the session may show, read through the core's checks.
#[tauri::command]
pub async fn chat_image(
    app: AppHandle,
    session_id: String,
    path: String,
) -> Result<ac_core::chat_image::ChatImage, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat_image(&session_id, &path)).await
}

#[tauri::command]
pub async fn sessions_list(app: AppHandle) -> Result<Vec<Session>, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.list()).await
}

/// `git worktree add` can take a while on a big repository: off the async workers.
#[tauri::command]
pub async fn session_create(app: AppHandle, input: CreateSessionInput) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.create_session(input)).await
}

#[tauri::command]
pub async fn session_update(
    app: AppHandle,
    id: String,
    patch: SessionPatch,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.update(&id, patch)).await
}

/// `true` when the branch was deleted too (only when `delete_branch` and the branch is merged). `local_files` is the
/// list the user saw and ticked (S-SB-7); without it a worktree with local-only files is refused.
#[tauri::command]
pub async fn session_delete(
    app: AppHandle,
    id: String,
    delete_branch: bool,
    local_files: Option<LocalOnlyFiles>,
    expected_proof: Option<BranchMergeProof>,
) -> Result<SessionDeleteResult, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.sessions.delete_reviewed(
            &id,
            delete_branch,
            local_files.as_ref(),
            expected_proof.as_ref(),
        )
    })
    .await
}

/// S-SB-7: what the delete dialog shows before the user confirms. Reads git and files: off the async workers.
#[tauri::command]
pub async fn session_delete_preview(app: AppHandle, id: String) -> Result<DeletePreview, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.delete_preview(&id)).await
}

#[tauri::command]
pub async fn deletion_waive_archive(
    app: AppHandle,
    job_id: String,
    attempt: u32,
) -> Result<SessionDeleteResult, String> {
    let core = state::core(&app)?;
    blocking(move || core.deletion_waive_archive(&job_id, attempt)).await
}

#[tauri::command]
pub async fn session_open(
    app: AppHandle,
    id: String,
    limit: Option<u32>,
) -> Result<TranscriptPage, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.open(&id, limit.unwrap_or(0))).await
}

#[tauri::command]
pub async fn session_transcript_page(
    app: AppHandle,
    id: String,
    before_seq: Option<i64>,
    limit: Option<u32>,
) -> Result<TranscriptPage, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.sessions
            .transcript_page(&id, before_seq, limit.unwrap_or(0))
    })
    .await
}

/// One transcript row as stored (S-RS-2): the window got a head of its large values.
#[tauri::command]
pub async fn session_transcript_item(
    app: AppHandle,
    id: String,
    seq: i64,
) -> Result<TranscriptItem, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.transcript_item(&id, seq)).await
}

#[tauri::command]
pub async fn session_task_transcript(
    app: AppHandle,
    id: String,
) -> Result<Vec<TranscriptItem>, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.task_transcript(&id)).await
}

#[tauri::command]
pub async fn session_mark_read(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.mark_read(&id)).await
}

#[tauri::command]
pub async fn session_mark_unread(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.mark_unread(&id)).await
}

/// The session whose chat is on screen (`None` when none is): events appended to it stay read.
#[tauri::command]
pub async fn session_focus(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let core = state::core(&app)?;
    // `focused` is held across a database wait (a bell, an append): not on an async worker (S-RS-10).
    blocking(move || {
        core.sessions.set_focused(id);
        Ok(())
    })
    .await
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

/// S-AC-16: a running Codex terminal restarts on the Codex choice, continuing its Codex conversation.
#[tauri::command]
pub async fn session_restart_on_choice(
    app: AppHandle,
    session_id: String,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.restart_on_choice(&session_id)).await
}

#[tauri::command]
pub async fn session_reconnect(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.terminal.reconnect(&core.sessions.get(&id)?)).await
}

/// What `session_create` would do about the branch of this input, for the Create dialog's "Branch for this worktree" choice.
/// Reads git (`for-each-ref`, `worktree list`): off the async workers.
#[tauri::command]
pub async fn session_branch_plan(
    app: AppHandle,
    input: CreateSessionInput,
) -> Result<Option<BranchPlan>, String> {
    let core = state::core(&app)?;
    blocking(move || core.sessions.branch_plan(&input)).await
}

#[tauri::command]
pub async fn repo_branches(
    app: AppHandle,
    repo_id: String,
    host_id: Option<String>,
) -> Result<Vec<String>, String> {
    let core = state::core(&app)?;
    blocking(move || match host_id.as_deref() {
        None | Some("local") => core.projects.repo_branches(&repo_id),
        Some(id) => core.hosts.repo_branches(&repo_id, id),
    })
    .await
}

/// Gives the session's agent a message: at once, queued behind the turn that is running (Enter), or injected into
/// that turn (`steer`, Ctrl+Enter). Waking a sleeping session starts its agent and writing can wait on the pipe: off
/// the async workers.
#[tauri::command]
pub async fn session_send(
    app: AppHandle,
    id: String,
    text: String,
    attachments: Vec<String>,
    steer: bool,
    client_id: Option<String>,
) -> Result<SendOutcome, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.chat
            .send_with_id(&id, &text, attachments, steer, client_id.as_deref())
    })
    .await
}

/// Stops the running turn and keeps the agent process (the header's Sleep is what ends it); a turn that does not end
/// ends with its agent (S-RS-6).
#[tauri::command]
pub async fn session_stop(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.interrupt(&id)).await
}

/// Ends the agent at once and starts it again on the same conversation (S-RS-6).
#[tauri::command]
pub async fn session_agent_restart(app: AppHandle, id: String) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.restart(&id)).await
}

#[tauri::command]
pub async fn session_queue_list(app: AppHandle, id: String) -> Result<Vec<QueuedMessage>, String> {
    let core = state::core(&app)?;
    blocking(move || core.queue.list(&id)).await
}

/// Every queue command answers with the queue as it is now (and announces it with `queue-changed`).
#[tauri::command]
pub async fn session_queue_remove(
    app: AppHandle,
    id: String,
    queued_id: String,
) -> Result<Vec<QueuedMessage>, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.queue_remove(&id, &queued_id)).await
}

/// Sends a queued message now, into the running turn, and leaves the others queued.
#[tauri::command]
pub async fn session_queue_send_now(
    app: AppHandle,
    id: String,
    queued_id: String,
) -> Result<Vec<QueuedMessage>, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.queue_send_now(&id, &queued_id)).await
}

#[tauri::command]
pub async fn session_queue_clear(app: AppHandle, id: String) -> Result<Vec<QueuedMessage>, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.queue_clear(&id)).await
}

/// S-CH-20: Resume on a held queue: the hold ends and the first queued message is sent now.
#[tauri::command]
pub async fn session_queue_resume(
    app: AppHandle,
    id: String,
) -> Result<Vec<QueuedMessage>, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.queue_resume(&id)).await
}

/// The user's answer to a permission request. Rejects with "This request was already answered" when the request is
/// gone: answered already, or auto-denied at its deadline.
#[tauri::command]
pub async fn session_permission(
    app: AppHandle,
    id: String,
    request_id: String,
    decision: PermissionDecision,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.answer_permission(&id, &request_id, decision)).await
}

/// What a split view pane shows of a session: its pending permission, last text and last error. Does not mark it read.
#[tauri::command]
pub async fn session_peek(
    app: AppHandle,
    session_id: String,
    lines: Option<u32>,
) -> Result<SessionPeek, String> {
    let core = state::core(&app)?;
    blocking(move || core.session_peek(&session_id, lines)).await
}

/// The slash commands the session's agent offers (S-CH-10): `[]` for an agent that has none (Codex) and until its
/// process has told the app; `commands-changed` brings every later list.
#[tauri::command]
pub async fn session_commands(app: AppHandle, id: String) -> Result<Vec<AgentCommand>, String> {
    Ok(state::core(&app)?.chat.commands(&id))
}

/// The user's answer to a question of the agent (S-CH-11): per question what was picked or typed, `null` to skip.
/// Rejects with "This request was already answered" when the question is gone (answered, or declined at its deadline)
/// and with "every question needs an answer" for an answer that misses one.
#[tauri::command]
pub async fn session_answer_question(
    app: AppHandle,
    id: String,
    request_id: String,
    answers: Option<Vec<Vec<String>>>,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.answer_question(&id, &request_id, answers)).await
}

/// Puts the session's agent in a permission mode (S-PM-1); `bypass` never asks. A running Claude is asked and the
/// session changes when it confirms (`session-changed`); rejects with "cannot be put in <mode> mode" for a mode its
/// agent lacks.
#[tauri::command]
pub async fn session_set_permission_mode(
    app: AppHandle,
    id: String,
    mode: PermissionMode,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.chat.set_permission_mode(&id, mode)).await
}

#[cfg(test)]
mod tests {
    // S-RS-10
    #[test]
    fn session_focus_runs_through_blocking() {
        let source = include_str!("sessions.rs");
        let handler = source
            .split_once("fn session_focus(")
            .unwrap()
            .1
            .split_once("\n}")
            .unwrap()
            .0;
        let compact: String = handler.chars().filter(|c| !c.is_whitespace()).collect();
        // `focused` is held by a bell across a database wait: the focus waits off the async workers.
        assert!(
            compact.contains("blocking(move||{core.sessions.set_focused(id);Ok(())}).await"),
            "session_focus must run through blocking: {compact}"
        );
    }

    // S-NT-1, S-RS-10
    #[test]
    fn window_focus_reaches_the_core_off_the_window_thread() {
        let compact =
            |text: &str| -> String { text.chars().filter(|c| !c.is_whitespace()).collect() };
        // The compact text of `source` between `start` and `end`.
        let between = |source: &str, start: &str, end: &str| -> String {
            let (_, rest) = source
                .split_once(start)
                .unwrap_or_else(|| panic!("no `{start}`"));
            compact(
                rest.split_once(end)
                    .unwrap_or_else(|| panic!("no `{end}`"))
                    .0,
            )
        };
        let main = include_str!("../main.rs");
        // The window's focus, its first focus at start and hiding in the tray all reach the core...
        let arm = between(main, "WindowEvent::Focused(focused) => {", "WindowEvent::");
        assert!(
            arm.contains("window_focus_to_core(window.app_handle(),*focused);"),
            "the Focused arm must tell the core: {arm}"
        );
        assert!(
            between(main, ".setup(", ".invoke_handler(")
                .contains("window_focus_to_core(app.handle(),first_focus);"),
            "setup must give the core the window's first focus"
        );
        let hide = between(include_str!("../tray.rs"), "pub fn hide(", "\n}");
        assert!(
            hide.contains("crate::window_focus_to_core(app,false);"),
            "hiding in the tray must tell the core the window is away: {hide}"
        );
        // ...on a blocking thread: turning it true marks the open session read, which waits for the database.
        let tell = between(main, "fn window_focus_to_core(", "\n}");
        let (before, spawned) = tell
            .split_once("tauri::async_runtime::spawn_blocking(move||{")
            .unwrap_or_else(|| panic!("the core must be told on a blocking thread: {tell}"));
        assert!(
            !before.contains("set_window_focused") && spawned.contains(".set_window_focused("),
            "set_window_focused must run inside spawn_blocking: {tell}"
        );
    }
}

#[tauri::command]
pub async fn delivery_list(
    app: AppHandle,
    session_id: String,
) -> Result<Vec<ac_core::model::DeliveryRow>, String> {
    let core = state::core(&app)?;
    blocking(move || core.delivery_list(&session_id)).await
}
#[tauri::command]
pub async fn delivery_retry(
    app: AppHandle,
    id: String,
) -> Result<ac_core::model::DeliveryItem, String> {
    let core = state::core(&app)?;
    blocking(move || core.delivery_retry(&id)).await
}
#[tauri::command]
pub async fn delivery_discard(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.delivery_discard(&id)).await
}

#[tauri::command]
pub async fn draft_get(
    app: AppHandle,
    kind: DraftKind,
    session_id: String,
) -> Result<Option<ComposerDraft>, String> {
    let core = state::core(&app)?;
    blocking(move || core.draft_get(kind, &session_id)).await
}

#[tauri::command]
pub async fn draft_put(app: AppHandle, draft: ComposerDraft) -> Result<ComposerDraft, String> {
    let core = state::core(&app)?;
    blocking(move || core.draft_put(draft)).await
}

#[tauri::command]
pub async fn draft_remove(
    app: AppHandle,
    kind: DraftKind,
    session_id: String,
    revision: u32,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.draft_remove(kind, &session_id, revision)).await
}

#[tauri::command]
pub async fn draft_attachments_missing(
    app: AppHandle,
    kind: DraftKind,
    session_id: String,
) -> Result<Vec<String>, String> {
    let core = state::core(&app)?;
    blocking(move || core.draft_attachments_missing(kind, &session_id)).await
}
