//! Claude terminal hooks (S-TEAM-12). Bodies, tool inputs and auth are never logged.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::http::HttpReply;
use super::TeamService;
use crate::agents::event::{AgentEvent, PermissionDecision, TaskStatus};
use crate::ids::new_id;
use crate::sessions::state::StateInput;
use crate::{CoreError, Result};

pub(super) const BODY_LIMIT: usize = 1024 * 1024;
const TOOL_INPUT_LIMIT: usize = 64 * 1024;
const MAX_SESSION_HELD_WAITS: usize = 8;
const MAX_HELD_WAITS: usize = 24;

#[cfg(any(test, feature = "testing"))]
pub fn set_permission_wait(team: &TeamService, wait: Duration) {
    *team
        .hook_state
        .permission_wait
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(wait);
}

/// Paths are app-owned. Single quotes protect Git Bash metacharacters, including `$` and backticks.
fn shell_path(path: &Path) -> String {
    shell_quote(&path.to_string_lossy().replace('\\', "/"))
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\"'\"'"))
}

pub fn write_settings(
    dir: &Path,
    port: u16,
    session_id: &str,
    auth: &Path,
    curl: &Path,
    worker: bool,
) -> Result<PathBuf> {
    let names = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "SubagentStart",
        "SubagentStop",
        "Notification",
        "Stop",
        "PermissionRequest",
    ];
    write_profile(
        dir,
        port,
        session_id,
        auth,
        curl,
        names.into_iter().filter_map(|name| match name {
            "PermissionRequest" if !worker => None,
            "PermissionRequest" => Some((name, 610)),
            _ => Some((name, 10)),
        }),
    )
}

pub(super) fn write_status_settings(
    dir: &Path,
    port: u16,
    session_id: &str,
    auth: &Path,
    curl: &Path,
) -> Result<PathBuf> {
    let names = [
        "SessionStart",
        "UserPromptSubmit",
        "PermissionRequest",
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "StopFailure",
    ];
    write_profile(
        dir,
        port,
        session_id,
        auth,
        curl,
        names.into_iter().map(|name| (name, 10)),
    )
}

fn write_profile<'a>(
    dir: &Path,
    port: u16,
    session_id: &str,
    auth: &Path,
    curl: &Path,
    events: impl IntoIterator<Item = (&'a str, u16)>,
) -> Result<PathBuf> {
    // Reuse the team session-id validation; no payload-supplied path reaches a command.
    super::launch::session_dir(dir, session_id)?;
    if !curl.is_absolute() || !auth.is_absolute() {
        return Err(CoreError::Invalid(
            "hook transport paths must be absolute".into(),
        ));
    }
    let mut hooks = serde_json::Map::new();
    for (name, timeout) in events {
        let auth_arg = format!("@{}", auth.to_string_lossy().replace('\\', "/"));
        let command = format!(
            "{} -s --max-time {timeout} -H {} --data-binary @- {}",
            shell_path(curl),
            shell_quote(&auth_arg),
            shell_quote(&format!("http://127.0.0.1:{port}/hook/{session_id}")),
        );
        hooks.insert(
            name.into(),
            json!([{ "hooks": [{ "type": "command", "command": command, "timeout": timeout }] }]),
        );
    }
    std::fs::create_dir_all(dir)?;
    let path = dir.join("settings.json");
    std::fs::write(&path, json!({"hooks": hooks}).to_string())?;
    Ok(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnOutcome {
    Success,
    Failure,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatusHook {
    Started,
    PromptSubmitted,
    RequestOpened { id: String },
    RequestEnded { id: String },
    TurnEnded { outcome: Option<TurnOutcome> },
}

pub(crate) fn map_status_hook(payload: &Value) -> Option<StatusHook> {
    let request_id =
        || nonempty(payload, "tool_use_id").or_else(|| nonempty(payload, "request_id"));
    Some(match text(payload, "hook_event_name") {
        "SessionStart" => StatusHook::Started,
        "UserPromptSubmit" => StatusHook::PromptSubmitted,
        "PermissionRequest" => StatusHook::RequestOpened { id: request_id()? },
        "PostToolUse" | "PostToolUseFailure" => StatusHook::RequestEnded { id: request_id()? },
        "Stop" => StatusHook::TurnEnded {
            outcome: match text(payload, "outcome") {
                "success" => Some(TurnOutcome::Success),
                "failure" => Some(TurnOutcome::Failure),
                "cancelled" => Some(TurnOutcome::Cancelled),
                _ => None,
            },
        },
        "StopFailure" => StatusHook::TurnEnded {
            outcome: Some(TurnOutcome::Failure),
        },
        _ => return None,
    })
}

#[test]
fn m35_status_hook_maps_only_explicit_evidence() {
    use StatusHook::*;
    for (payload, expected) in [
        (json!({"hook_event_name":"SessionStart"}), Some(Started)),
        (
            json!({"hook_event_name":"UserPromptSubmit"}),
            Some(PromptSubmitted),
        ),
        (
            json!({"hook_event_name":"PermissionRequest","tool_use_id":"tool"}),
            Some(RequestOpened { id: "tool".into() }),
        ),
        (json!({"hook_event_name":"PermissionRequest"}), None),
        (
            json!({"hook_event_name":"PreToolUse","tool_use_id":"tool"}),
            None,
        ),
        (
            json!({"hook_event_name":"PostToolUseFailure","tool_use_id":"tool"}),
            Some(RequestEnded { id: "tool".into() }),
        ),
        (
            json!({"hook_event_name":"Stop","last_assistant_message":"Done"}),
            Some(TurnEnded { outcome: None }),
        ),
        (
            json!({"hook_event_name":"Stop","outcome":"success"}),
            Some(TurnEnded {
                outcome: Some(TurnOutcome::Success),
            }),
        ),
        (
            json!({"hook_event_name":"Stop","outcome":"cancelled"}),
            Some(TurnEnded {
                outcome: Some(TurnOutcome::Cancelled),
            }),
        ),
        (
            json!({"hook_event_name":"StopFailure"}),
            Some(TurnEnded {
                outcome: Some(TurnOutcome::Failure),
            }),
        ),
    ] {
        assert_eq!(map_status_hook(&payload), expected);
    }
}

#[derive(Debug)]
pub enum HookEffect {
    Events(Vec<AgentEvent>),
    State(StateInput<'static>),
    Ready,
    AwaitDecision {
        request_id: String,
        tool: String,
        input: Value,
    },
}

fn text<'a>(payload: &'a Value, key: &str) -> &'a str {
    payload[key].as_str().unwrap_or_default()
}

fn nonempty(payload: &Value, key: &str) -> Option<String> {
    let value = text(payload, key);
    (!value.is_empty()).then(|| value.to_owned())
}

fn preview(value: &Value, cap: usize) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
        .chars()
        .take(cap)
        .collect()
}

fn tool_summary(input: &Value) -> String {
    preview(
        input
            .get("command")
            .or_else(|| input.get("file_path"))
            .unwrap_or(input),
        200,
    )
}

/// No service or transcript access: mapping produces effects; the handler applies causal filtering.
/// Empty event/request ids are placeholders: the handler assigns app-owned ids, keeping this mapping pure.
pub fn map_hook(payload: &Value) -> Vec<HookEffect> {
    use AgentEvent::*;
    use HookEffect::{Events, State};
    match text(payload, "hook_event_name") {
        "SessionStart" => vec![HookEffect::Ready],
        "UserPromptSubmit" => {
            let prompt = text(payload, "prompt");
            let mut effects = vec![];
            if !prompt.trim_start().starts_with("<task-notification>") {
                effects.push(Events(vec![UserMessage {
                    text: prompt.into(),
                    attachments: vec![],
                    steered: false,
                }]));
            }
            effects.push(State(StateInput::UserSent));
            effects
        }
        "PreToolUse" => {
            let Some(id) = nonempty(payload, "tool_use_id") else {
                return vec![];
            };
            let event = match nonempty(payload, "agent_id") {
                Some(task_id) => TaskStep {
                    task_id,
                    id,
                    tool: nonempty(payload, "tool_name"),
                    text: tool_summary(&payload["tool_input"]),
                    ok: None,
                    model: None,
                },
                None => ToolStarted {
                    id,
                    name: text(payload, "tool_name").into(),
                    input: payload["tool_input"].clone(),
                },
            };
            vec![Events(vec![event])]
        }
        "PostToolUse" => {
            let Some(id) = nonempty(payload, "tool_use_id") else {
                return vec![];
            };
            let response = &payload["tool_response"];
            let ok = payload["is_error"] != true && response["is_error"] != true;
            let output = response.get("content").unwrap_or(response);
            let event = match nonempty(payload, "agent_id") {
                Some(task_id) => TaskStep {
                    task_id,
                    id,
                    tool: None,
                    text: preview(output, 200),
                    ok: Some(ok),
                    model: None,
                },
                None => ToolFinished {
                    id,
                    ok,
                    output_preview: preview(output, 400),
                },
            };
            vec![Events(vec![event])]
        }
        "SubagentStart" => nonempty(payload, "agent_id").map_or_else(Vec::new, |id| {
            vec![Events(vec![TaskStarted {
                id,
                description: text(payload, "agent_type").into(),
                agent_type: nonempty(payload, "agent_type"),
                // Like the Claude adapter: an absent launch-mode flag does not assert background execution.
                background: payload["is_backgrounded"].as_bool().unwrap_or_default(),
            }])]
        }),
        "SubagentStop" => nonempty(payload, "agent_id").map_or_else(Vec::new, |id| {
            vec![Events(vec![TaskFinished {
                id,
                status: TaskStatus::Completed,
                summary: nonempty(payload, "last_assistant_message"),
                usage: None,
            }])]
        }),
        "Notification" if text(payload, "notification_type") == "idle_prompt" => {
            vec![State(StateInput::UserStopped)]
        }
        "Stop" => {
            let mut effects = vec![];
            if let Some(message) = nonempty(payload, "last_assistant_message") {
                effects.push(Events(vec![AssistantText {
                    id: String::new(),
                    text: message,
                }]));
            }
            let background_running = payload["background_tasks"]
                .as_array()
                .is_some_and(|tasks| tasks.iter().any(|task| text(task, "status") == "running"));
            if !background_running {
                effects.push(State(StateInput::UserStopped));
            }
            effects
        }
        "PermissionRequest" => vec![HookEffect::AwaitDecision {
            request_id: String::new(),
            tool: text(payload, "tool_name").into(),
            input: payload["tool_input"].clone(),
        }],
        _ => vec![],
    }
}

#[derive(Default)]
struct HookSession {
    ready: bool,
    active: HashSet<String>,
    pending: HashMap<String, Arc<PermissionWait>>,
}

struct PermissionWait {
    event: AgentEvent,
    deadline: Instant,
    disconnected: Arc<AtomicBool>,
    // None = waiting; Some(None) = terminal fallback; Some(Some(..)) = user's explicit decision.
    answer: Mutex<Option<Option<PermissionDecision>>>,
    changed: Condvar,
}

#[derive(Default)]
// ponytail: one global mutex is held across DB appends, serialising hooks of all sessions;
// use per-session locks if contention ever matters.
pub(super) struct HookState {
    sessions: Mutex<HashMap<String, HookSession>>,
    permission_wait: Mutex<Option<Duration>>,
}

const DENIED: &str = "Denied by the user in Termplex";
const ALLOW_BODY: &[u8] = br#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#;
const DENY_BODY: &[u8] = br#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied by the user in Termplex"}}}"#;

fn deny() -> PermissionDecision {
    PermissionDecision::Deny {
        reason: Some(DENIED.into()),
    }
}

// Called only with hook_state held. Publish the record before releasing the HTTP waiter.
fn finish(
    team: &TeamService,
    sid: &str,
    session: &mut HookSession,
    id: &str,
    decision: Option<PermissionDecision>,
) -> Result<()> {
    let Some(wait) = session.pending.remove(id) else {
        return Ok(());
    };
    let remaining = session
        .pending
        .iter()
        .min_by_key(|(id, _)| *id)
        .map(|(_, wait)| StateInput::Agent(&wait.event));
    // Resolution and the oldest remaining wait's state commit together. On failure,
    // roll back the user's decision and attempt an auto-Deny record; never return Allow.
    let result = team.sessions.append_event_with_state(
        sid,
        AgentEvent::PermissionResolved {
            request_id: id.into(),
            decision: decision.clone().unwrap_or_else(deny),
            auto: decision.is_none(),
            app_closed: false,
        },
        remaining,
    );
    if result.is_err() {
        let _ = team.sessions.append_event(
            sid,
            AgentEvent::PermissionResolved {
                request_id: id.into(),
                decision: deny(),
                auto: true,
                app_closed: false,
            },
        );
    }
    *wait.answer.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(if result.is_ok() { decision } else { None });
    wait.changed.notify_all();
    result.map(|_| ())
}

fn cancel_session(team: &TeamService, sid: &str, session: &mut HookSession) {
    let ids: Vec<_> = session.pending.keys().cloned().collect();
    for id in ids {
        let _ = finish(team, sid, session, &id, None);
    }
}

pub(super) fn cancel_all(team: &TeamService) {
    let mut sessions = team
        .hook_state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    for (sid, session) in sessions.iter_mut() {
        cancel_session(team, sid, session);
    }
}

pub(super) fn forget_team(team: &TeamService, lead_id: &str) {
    forget(team, lead_id);
    if let Ok(sessions) = team.sessions.list() {
        for session in sessions {
            if matches!(&session.team, Some(crate::model::TeamRole::Worker { lead_id: id }) if id == lead_id)
            {
                forget(team, &session.id);
            }
        }
    }
}

/// Returns false only when this is not a held hook request; Core then tries the chat runtime.
pub(crate) fn answer(
    team: &TeamService,
    sid: &str,
    id: &str,
    decision: PermissionDecision,
) -> Result<bool> {
    let mut sessions = team
        .hook_state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(session) = sessions.get_mut(sid) else {
        return Ok(false);
    };
    let Some(wait) = session.pending.get(id) else {
        return Ok(false);
    };
    if team.is_stopped()
        || Instant::now() >= wait.deadline
        || wait.disconnected.load(Ordering::Acquire)
    {
        finish(team, sid, session, id, None)?;
        return Err(CoreError::Invalid(
            "This request was already answered".into(),
        ));
    }
    if !matches!(
        decision,
        PermissionDecision::Allow | PermissionDecision::Deny { .. }
    ) {
        return Err(CoreError::Invalid(
            "Unsupported hook permission decision".into(),
        ));
    }
    let decision = if matches!(decision, PermissionDecision::Allow) {
        decision
    } else {
        deny()
    };
    finish(team, sid, session, id, Some(decision))?;
    Ok(true)
}

fn await_reply(team: &TeamService, sid: &str, id: &str, wait: Arc<PermissionWait>) -> HttpReply {
    loop {
        let answer = wait.answer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(decision) = &*answer {
            return HttpReply {
                status: 200,
                body: match decision {
                    Some(PermissionDecision::Allow) => ALLOW_BODY.to_vec(),
                    Some(_) => DENY_BODY.to_vec(),
                    None => vec![],
                },
            };
        }
        if team.is_stopped()
            || Instant::now() >= wait.deadline
            || wait.disconnected.load(Ordering::Acquire)
        {
            drop(answer);
            let mut sessions = team
                .hook_state
                .sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(session) = sessions.get_mut(sid) {
                let _ = finish(team, sid, session, id, None);
            }
            continue;
        }
        // Poll only the connection cancellation flag; app answers signal this request's condvar immediately.
        let _ = wait
            .changed
            .wait_timeout(answer, Duration::from_millis(20))
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// T24 uses readiness for task delivery; SessionStart's CLI id is not the app session id.
pub fn is_ready(team: &TeamService, session_id: &str) -> bool {
    team.hook_state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(session_id)
        .is_some_and(|session| session.ready)
}

/// End/replacement of a process must discard its readiness and subagent ids.
pub fn forget(team: &TeamService, session_id: &str) {
    let mut sessions = team
        .hook_state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(mut session) = sessions.remove(session_id) {
        cancel_session(team, session_id, &mut session);
    }
}

/// The transport already authenticated this exact app session, and capped the body before reading it.
pub fn on_hook(team: &TeamService, session_id: &str, body: &[u8]) -> HttpReply {
    if body.len() > BODY_LIMIT {
        return super::empty_reply(413);
    }
    let payload: Value = match serde_json::from_slice(body) {
        Ok(Value::Object(object)) => Value::Object(object),
        _ => return super::empty_reply(400),
    };
    if team.is_stopped() {
        return super::empty_reply(503);
    }
    if team.sessions.get(session_id).is_err() {
        return super::empty_reply(404);
    }
    let effects = map_hook(&payload);
    // Serialize a session's causal filter with its appends. This lock is separate from TeamService::State:
    // append_event may emit events, and must never run while that service lock is held.
    let mut sessions = team
        .hook_state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if team.is_stopped() {
        return super::empty_reply(503);
    }
    if matches!(text(&payload, "hook_event_name"), "PostToolUse" | "Stop") {
        if let Some(session) = sessions.get_mut(session_id) {
            cancel_session(team, session_id, session);
        }
    }
    for mut effect in effects {
        if let HookEffect::AwaitDecision { request_id, .. } = &mut effect {
            *request_id = new_id();
        }
        let applied = match effect {
            HookEffect::Events(events) => {
                let session = sessions.entry(session_id.into()).or_default();
                let mut result = Ok(());
                for mut event in events {
                    if let AgentEvent::AssistantText { id, .. } = &mut event {
                        *id = new_id();
                    }
                    if let AgentEvent::TaskFinished { id, .. } = &event {
                        if !session.active.contains(id) {
                            continue;
                        }
                    }
                    let start = match &event {
                        AgentEvent::TaskStarted { id, .. } => Some(id.clone()),
                        _ => None,
                    };
                    let finish = match &event {
                        AgentEvent::TaskFinished { id, .. } => Some(id.clone()),
                        _ => None,
                    };
                    if let Err(error) = team.sessions.append_event(session_id, event) {
                        result = Err(error);
                        break;
                    }
                    if let Some(id) = start {
                        session.active.insert(id);
                    }
                    if let Some(id) = finish {
                        session.active.remove(&id);
                    }
                }
                result
            }
            HookEffect::State(input) => {
                team.sessions.set_state_input(session_id, input).map(|_| ())
            }
            HookEffect::Ready => team
                .sessions
                .set_state_input(session_id, StateInput::TerminalReady)
                .map(|_| {
                    sessions.entry(session_id.into()).or_default().ready = true;
                }),
            HookEffect::AwaitDecision {
                request_id,
                tool,
                input,
            } => {
                if sessions
                    .get(session_id)
                    .is_some_and(|session| session.pending.len() >= MAX_SESSION_HELD_WAITS)
                    || sessions
                        .values()
                        .map(|session| session.pending.len())
                        .sum::<usize>()
                        >= MAX_HELD_WAITS
                    || serde_json::to_vec(&input)
                        .map_or(true, |bytes| bytes.len() > TOOL_INPUT_LIMIT)
                {
                    return super::empty_reply(200);
                }
                let duration = team
                    .hook_state
                    .permission_wait
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .unwrap_or(Duration::from_secs(600));
                let event = AgentEvent::PermissionRequested {
                    request_id: request_id.clone(),
                    tool,
                    input,
                    reason: None,
                    choices: None,
                    deadline: (chrono::Utc::now()
                        + chrono::Duration::from_std(duration)
                            .unwrap_or(chrono::Duration::seconds(600)))
                    .to_rfc3339(),
                };
                let session = sessions.entry(session_id.into()).or_default();
                if team
                    .sessions
                    .set_state_input(session_id, StateInput::UserSent)
                    .and_then(|_| team.sessions.append_event(session_id, event.clone()))
                    .is_err()
                {
                    return super::empty_reply(500);
                }
                let wait = Arc::new(PermissionWait {
                    event,
                    deadline: Instant::now() + duration,
                    disconnected: super::http::disconnect_signal(),
                    answer: Mutex::new(None),
                    changed: Condvar::new(),
                });
                session.pending.insert(request_id.clone(), wait.clone());
                drop(sessions);
                return await_reply(team, session_id, &request_id, wait);
            }
        };
        if applied.is_err() {
            return super::empty_reply(500);
        }
    }
    // The hook's effects are applied: the hook state goes before the terminal is called, whose trackers lock comes first
    // elsewhere (a PTY's exit forgets the hook state under it).
    drop(sessions);
    if text(&payload, "hook_event_name") == "UserPromptSubmit" {
        if let Ok(terminal) = team.terminal() {
            terminal.acknowledge_team_task(session_id);
        }
        team.terminal_delivered(session_id);
    }
    super::empty_reply(200)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::model::{AddMode, AddProjectInput, CreateSessionInput, Session};
    use crate::sessions::runtime::NoopRuntime;
    use crate::Core;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn core_lead() -> (crate::testing::TestDir, Core, Session) {
        let dir = crate::testing::temp_dir();
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime))
            .unwrap();
        let folder = dir.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: folder.to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        (dir, core, lead)
    }

    /// A terminal worker of `agent` that waits for its task: in the lead's team as `w<n>`, and guarded as `deliver` does.
    fn terminal_worker(
        core: &Core,
        lead: &Session,
        agent: crate::model::AgentKind,
        n: u32,
    ) -> Session {
        use crate::model::{PermissionMode, SessionMode};
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id.clone(),
                    agent,
                    mode: SessionMode::Terminal,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let mut state = core.team.lock();
        state
            .teams
            .entry(lead.id.clone())
            .or_default()
            .workers
            .insert(format!("w{n}"), worker.id.clone());
        state.delivering.insert(worker.id.clone());
        worker
    }

    // S-TEAM-12
    #[test]
    fn codex_worker_working_osc_ends_delivering() {
        use crate::model::{AgentKind, SessionState};
        const WORKING: &[u8] = b"\x1b]7501;state=working:app=codex\x1b\\";
        let (_dir, core, lead) = core_lead();
        let codex = terminal_worker(&core, &lead, AgentKind::Codex, 1);
        let claude = terminal_worker(&core, &lead, AgentKind::Claude, 2);
        let delivering = |id: &str| core.team.lock().delivering.contains(id);
        let state = |id: &str| core.sessions.get(id).unwrap().state;
        let word = |at: usize| core.team.roster(&lead).members[at].word();

        // Codex's start-up, before the task's CR: its states are reported, but that is not the task
        core.terminal
            .test_terminal_worker(&codex.id, AgentKind::Codex, false);
        core.terminal.test_output(&codex.id, WORKING);
        assert_eq!(state(&codex.id), SessionState::Working);
        assert!(
            delivering(&codex.id),
            "a working before the CR is not the task"
        );

        // The CR is out: an idle is not the task taken up either
        core.terminal
            .test_terminal_worker(&codex.id, AgentKind::Codex, true);
        core.terminal
            .test_output(&codex.id, b"\x1b]7501;state=idle:app=codex\x1b\\");
        assert_eq!(state(&codex.id), SessionState::WaitingInput);
        assert!(
            delivering(&codex.id),
            "an idle before the first working must keep the guard"
        );
        assert_eq!(word(0), "running", "a guarded worker is not done");

        // The first working after the CR is, however the reads are cut
        for byte in WORKING {
            core.terminal.test_output(&codex.id, &[*byte]);
        }
        assert!(!delivering(&codex.id));
        assert_eq!(state(&codex.id), SessionState::Working);
        assert_eq!(word(0), "running");

        // Its turn: blocked, answered in the terminal, then done (the worker is done once its last words are in:
        // `codex_worker_done_waits_for_notify`)
        for (signal, expected) in [
            (
                "blocked:app=codex:kind=permission",
                SessionState::NeedsPermission,
            ),
            ("working:app=codex", SessionState::Working),
            ("done:app=codex", SessionState::Working),
            ("idle:app=codex", SessionState::Working),
        ] {
            core.terminal.test_output(
                &codex.id,
                format!("\x1b]7501;state={signal}\x1b\\").as_bytes(),
            );
            assert_eq!(state(&codex.id), expected, "{signal}");
        }
        assert_eq!(word(0), "running");
        core.terminal.notified(&codex.id);
        assert_eq!(state(&codex.id), SessionState::WaitingInput);
        assert_eq!(word(0), "done");

        // A Claude terminal that prints the same bytes moves nothing
        core.terminal
            .test_terminal_worker(&claude.id, AgentKind::Claude, true);
        let before = state(&claude.id);
        core.terminal.test_output(&claude.id, WORKING);
        assert_eq!(state(&claude.id), before);
        assert!(delivering(&claude.id));
    }

    // S-TEAM-12: Codex's `done`/`idle` can reach the app before the `notify` that has the turn's last words. Claude's
    // Stop hook writes the words first and the state after; a Codex worker is not done for `team_wait` or the roster
    // before its words are in, or before the fallback.
    #[test]
    fn codex_worker_done_waits_for_notify() {
        use crate::model::{AgentKind, SessionState};
        use crate::sessions::terminal::TeamTerminalTiming;
        use crate::team::mcp::TeamOps;
        const WORKING: &[u8] = b"\x1b]7501;state=working:app=codex\x1b\\";
        // a turn's end as Codex prints it: done, then idle
        const ENDS: &[u8] =
            b"\x1b]7501;state=done:app=codex\x1b\\\x1b]7501;state=idle:app=codex\x1b\\";
        let turn = |text: &str| {
            json!({"type": "agent-turn-complete", "last-assistant-message": text}).to_string()
        };
        let lead_live = |core: &Core, lead: &Session| {
            core.team.lock().live.insert(lead.id.clone());
        };
        // `n`: a Codex worker that took its task up and whose turn ended, as far as the terminal says
        let ended = |core: &Core, lead: &Session, n: u32| {
            let worker = terminal_worker(core, lead, AgentKind::Codex, n);
            core.terminal
                .test_terminal_worker(&worker.id, AgentKind::Codex, true);
            core.terminal.test_output(&worker.id, WORKING);
            core.terminal.test_output(&worker.id, ENDS);
            worker
        };

        // The words come after the end: by name
        let (_dir, core, lead) = core_lead();
        lead_live(&core, &lead);
        let state = |id: &str| core.sessions.get(id).unwrap().state;
        let worker = ended(&core, &lead, 1);
        assert_eq!(state(&worker.id), SessionState::Working, "done, no words");
        assert!(!core.team.lock().delivering.contains(&worker.id));
        assert_eq!(core.team.roster(&lead).members[0].word(), "running");
        assert_eq!(
            core.team.wait(&lead.id, "w1", 0).unwrap()["state"],
            "running"
        );
        assert_eq!(
            core.team
                .on_notify(&worker.id, turn("Wrote hello.txt").as_bytes())
                .status,
            200
        );
        assert_eq!(state(&worker.id), SessionState::WaitingInput);
        let done = core.team.wait(&lead.id, "w1", 0).unwrap();
        assert_eq!(done["state"], "done");
        assert_eq!(done["summary"], "Wrote hello.txt");

        // `any` is told once, with the words
        let (_dir, core, lead) = core_lead();
        lead_live(&core, &lead);
        let worker = ended(&core, &lead, 1);
        assert_eq!(
            core.team.wait(&lead.id, "any", 0).unwrap()["state"],
            "running"
        );
        core.team
            .on_notify(&worker.id, turn("Wrote hello.txt").as_bytes());
        let any = core.team.wait(&lead.id, "any", 0).unwrap();
        assert_eq!(any["worker"], "w1");
        assert_eq!(any["state"], "done");
        assert_eq!(any["summary"], "Wrote hello.txt");
        let roster = core.team.wait(&lead.id, "any", 0).unwrap();
        assert_eq!(roster["state"], "done");
        assert_eq!(roster["workers"], json!([{"worker":"w1","state":"done"}]));
        assert!(roster.get("worker").is_none());

        // No words: done without them at the fallback, and not before it
        let (_dir, core, lead) = core_lead();
        lead_live(&core, &lead);
        let state = |id: &str| core.sessions.get(id).unwrap().state;
        core.terminal.set_team_timing(TeamTerminalTiming {
            notify_wait: Duration::from_secs(3600),
            ..Default::default()
        });
        let slow = ended(&core, &lead, 1);
        core.terminal.test_tick(&slow.id);
        assert_eq!(
            state(&slow.id),
            SessionState::Working,
            "the fallback is not due"
        );
        core.terminal.set_team_timing(TeamTerminalTiming {
            notify_wait: Duration::ZERO,
            ..Default::default()
        });
        let fast = ended(&core, &lead, 2);
        assert_eq!(state(&fast.id), SessionState::Working, "nothing looked yet");
        core.terminal.test_tick(&fast.id);
        assert_eq!(state(&fast.id), SessionState::WaitingInput);
        let done = core.team.wait(&lead.id, "w2", 0).unwrap();
        assert_eq!(done["state"], "done");
        assert_eq!(done["summary"], "");
        // the slow one's words come at last: it is done too
        core.team.on_notify(&slow.id, turn("late").as_bytes());
        assert_eq!(state(&slow.id), SessionState::WaitingInput);

        // The working and the end in one read still take the task up, and the end waits for the words
        let (_dir, core, lead) = core_lead();
        let worker = terminal_worker(&core, &lead, AgentKind::Codex, 1);
        core.terminal
            .test_terminal_worker(&worker.id, AgentKind::Codex, true);
        core.terminal
            .test_output(&worker.id, &[WORKING, ENDS].concat());
        assert!(!core.team.lock().delivering.contains(&worker.id));
        assert_eq!(
            core.sessions.get(&worker.id).unwrap().state,
            SessionState::Working
        );
        assert_eq!(core.team.roster(&lead).members[0].word(), "running");
    }

    // S-TEAM-12
    #[test]
    fn a_codex_worker_that_never_says_idle_shows_the_lead_that_it_needs_you() {
        use crate::model::{AgentKind, SessionState};
        use crate::sessions::terminal::TeamTerminalTiming;
        use crate::team::mcp::TeamOps;
        let (_dir, core, lead) = core_lead();
        // the notice is due at the first look of the tick (20 s without an idle, in the app)
        core.terminal.set_team_timing(TeamTerminalTiming {
            codex_notice_after: Duration::ZERO,
            ..Default::default()
        });
        core.team.lock().live.insert(lead.id.clone());
        let worker = terminal_worker(&core, &lead, AgentKind::Codex, 1);
        core.terminal
            .test_starting_worker(&worker.id, AgentKind::Codex);
        let word = || core.team.roster(&lead).members[0].word();
        assert_eq!(word(), "running", "a worker that waits for its task");

        core.terminal.test_tick(&worker.id);
        assert_eq!(
            core.sessions.get(&worker.id).unwrap().state,
            SessionState::NeedsPermission
        );
        assert!(
            core.team.lock().delivering.contains(&worker.id),
            "the task still waits for Codex's own idle"
        );
        assert_eq!(
            word(),
            "needs_you",
            "the guard does not hide the user's turn"
        );
        assert_eq!(
            core.team.wait(&lead.id, "w1", 0).unwrap()["state"],
            "needs_you"
        );
    }

    #[test]
    fn worker_token_is_its_own_and_revoked_on_exit() {
        let (_dir, core, lead) = core_lead();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id.clone(),
                    ..Default::default()
                },
                &lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        let lead_token = core.team.tokens.issue(&lead.id, true);
        let token = core.team.tokens.issue(&worker.id, false);
        assert_ne!(lead_token, token);
        assert_eq!(
            core.team.tokens.resolve(Some(&format!("Bearer {token}"))),
            Some((worker.id.clone(), false))
        );
        let dir = super::super::launch::session_dir(&core.team.data_dir, &worker.id).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("auth.txt"),
            format!("Authorization: Bearer {token}"),
        )
        .unwrap();
        on_hook(
            &core.team,
            &worker.id,
            br#"{"hook_event_name":"SessionStart"}"#,
        );
        assert!(is_ready(&core.team, &worker.id));
        core.team.terminal_exited(&worker.id);
        assert!(core
            .team
            .tokens
            .resolve(Some(&format!("Bearer {token}")))
            .is_none());
        assert!(core
            .team
            .tokens
            .resolve(Some(&format!("Bearer {lead_token}")))
            .is_some());
        assert!(!dir.exists());
        assert!(!is_ready(&core.team, &worker.id));
    }

    #[test]
    fn worker_exit_releases_held_permission_with_empty_reply() {
        let (_dir, core, lead) = core_lead();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id.clone(),
                    ..Default::default()
                },
                &lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        let team = core.team.clone();
        let sid = worker.id.clone();
        let job = std::thread::spawn(move || {
            on_hook(
                &team,
                &sid,
                br#"{"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{}}"#,
            )
        });
        let end = Instant::now() + Duration::from_secs(2);
        while core
            .sessions
            .peek(&worker.id)
            .unwrap()
            .pending_permission
            .is_none()
        {
            assert!(Instant::now() < end);
            std::thread::yield_now();
        }
        core.team.terminal_exited(&worker.id);
        let reply = job.join().unwrap();
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        assert!(core
            .sessions
            .peek(&worker.id)
            .unwrap()
            .pending_permission
            .is_none());
    }

    #[test]
    fn round2_terminal_ready_and_stop_leave_starting() {
        use crate::model::SessionState::{Starting, WaitingInput, Working};
        let (_dir, core, lead) = core_lead();
        assert_eq!(core.sessions.get(&lead.id).unwrap().state, Starting);
        assert_eq!(
            on_hook(
                &core.team,
                &lead.id,
                br#"{"hook_event_name":"SessionStart"}"#
            )
            .status,
            200
        );
        assert_eq!(core.sessions.get(&lead.id).unwrap().state, WaitingInput);
        on_hook(
            &core.team,
            &lead.id,
            br#"{"hook_event_name":"UserPromptSubmit","prompt":"work"}"#,
        );
        assert_eq!(core.sessions.get(&lead.id).unwrap().state, Working);
        on_hook(&core.team, &lead.id, br#"{"hook_event_name":"Stop"}"#);
        assert_eq!(core.sessions.get(&lead.id).unwrap().state, WaitingInput);
        core.sessions
            .set_state_input(&lead.id, StateInput::Spawned)
            .unwrap();
        on_hook(&core.team, &lead.id, br#"{"hook_event_name":"Stop"}"#);
        assert_eq!(core.sessions.get(&lead.id).unwrap().state, WaitingInput);
    }

    #[test]
    fn round2_ready_worker_is_not_done_until_terminal_delivered() {
        use crate::model::{PermissionMode, SessionMode, SessionState};
        let (_dir, core, lead) = core_lead();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id.clone(),
                    mode: SessionMode::Terminal,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        {
            let mut state = core.team.lock();
            state
                .teams
                .entry(lead.id.clone())
                .or_default()
                .workers
                .insert("w1".into(), worker.id.clone());
            state.delivering.insert(worker.id.clone());
        }
        on_hook(
            &core.team,
            &worker.id,
            br#"{"hook_event_name":"SessionStart"}"#,
        );
        let ready = core.sessions.get(&worker.id).unwrap();
        assert_eq!(ready.state, SessionState::WaitingInput);
        assert_eq!(core.team.roster(&lead).members[0].word(), "running");
        assert!(!core
            .team
            .sleep_if_idle(&worker.id, &ready.updated_at)
            .unwrap());
        core.terminal.test_submit_worker(&worker.id);
        assert_ne!(
            core.team.roster(&lead).members[0].word(),
            "done",
            "CR alone must not report a worker done before UserPromptSubmit"
        );
        assert_eq!(
            on_hook(
                &core.team,
                &worker.id,
                br#"{"hook_event_name":"UserPromptSubmit","prompt":"work"}"#,
            )
            .status,
            200
        );
        assert_eq!(core.team.roster(&lead).members[0].word(), "running");
        assert_eq!(
            on_hook(&core.team, &worker.id, br#"{"hook_event_name":"Stop"}"#).status,
            200
        );
        assert_eq!(core.team.roster(&lead).members[0].word(), "done");

        // Missing hooks must release the guard at the injectable cap, too.
        core.terminal
            .set_team_timing(crate::sessions::terminal::TeamTerminalTiming {
                submit_cap: Duration::ZERO,
                ..Default::default()
            });
        core.team.lock().delivering.insert(worker.id.clone());
        core.terminal.test_submit_worker(&worker.id);
        assert_eq!(core.team.roster(&lead).members[0].word(), "done");

        core.team.lock().delivering.insert(worker.id.clone());
        core.team.terminal_exited(&worker.id);
        assert!(!core.team.lock().delivering.contains(&worker.id));
    }

    #[test]
    fn terminal_trust_notice_sets_needs_permission() {
        let (_dir, core, lead) = core_lead();
        core.team.terminal_trust_wait(&lead.id);
        assert_eq!(
            core.sessions.get(&lead.id).unwrap().state,
            crate::model::SessionState::NeedsPermission
        );
        assert!(
            matches!(&core.sessions.transcript_tail(&lead.id, 1).unwrap()[0].event, AgentEvent::Notice { text } if text == "notice.team_trust")
        );
    }

    #[test]
    fn remaining_wait_uses_oldest_request_id() {
        let (_dir, core, lead) = core_lead();
        // Distinguishable events make selection observable, independent of HashMap iteration order.
        for _ in 0..16 {
            core.sessions
                .set_state_input(&lead.id, StateInput::UserSent)
                .unwrap();
            let mut session = HookSession::default();
            for n in 0..8 {
                let event = if n == 0 {
                    AgentEvent::PermissionRequested {
                        request_id: format!("{n:032}"),
                        tool: "Read".into(),
                        input: json!({}),
                        reason: None,
                        choices: None,
                        deadline: String::new(),
                    }
                } else {
                    AgentEvent::Error {
                        message: "selection sentinel".into(),
                    }
                };
                session.pending.insert(
                    format!("{n:032}"),
                    Arc::new(PermissionWait {
                        event,
                        deadline: Instant::now() + Duration::from_secs(600),
                        disconnected: Arc::new(AtomicBool::new(false)),
                        answer: Mutex::new(None),
                        changed: Condvar::new(),
                    }),
                );
            }
            finish(
                &core.team,
                &lead.id,
                &mut session,
                &format!("{:032}", 7),
                None,
            )
            .unwrap();
            assert_eq!(
                core.sessions.get(&lead.id).unwrap().state,
                crate::model::SessionState::NeedsPermission,
                "remaining state must come from the oldest request"
            );
        }
    }

    async fn exchange(port: u16, token: &str, sid: &str, body: &str) -> Vec<u8> {
        exchange_route(port, token, "hook", sid, body).await
    }

    async fn exchange_route(port: u16, token: &str, route: &str, sid: &str, body: &str) -> Vec<u8> {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let request = format!("POST /{route}/{sid} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut reply = vec![];
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read_to_end(&mut reply),
        )
        .await
        .unwrap()
        .unwrap();
        reply
    }

    /// The `AssistantText` rows of a session's transcript, oldest first.
    fn texts(core: &Core, id: &str) -> Vec<String> {
        core.sessions
            .transcript_tail(id, 100)
            .unwrap()
            .into_iter()
            .filter_map(|row| match row.event {
                AgentEvent::AssistantText { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    // S-TEAM-12
    #[tokio::test]
    async fn notify_sets_last_message() {
        let (_dir, core, lead) = core_lead();
        let port = core.team.ensure_server().unwrap();
        let token = core.team.tokens.issue(&lead.id, true);
        let notify = |body: String| {
            let (token, id) = (token.clone(), lead.id.clone());
            async move { exchange_route(port, &token, "notify", &id, &body).await }
        };
        let last_words = || core.sessions.peek(&lead.id).unwrap().last_agent_text;
        // Codex's JSON for a turn (hand-written: no real payload was recorded, T27 checks it live)
        let turn = json!({"type": "agent-turn-complete", "thread-id": "t1", "turn-id": "1", "cwd": "C:/work",
            "input-messages": ["do it"], "last-assistant-message": "Wrote hello.txt"});
        assert!(notify(turn.to_string()).await.starts_with(b"HTTP/1.1 200 "));
        assert_eq!(last_words().as_deref(), Some("Wrote hello.txt"));

        // Not the task's turn (another type), or no message to keep (missing, null, not a string, empty or blank): ignored
        for body in [
            r#"{"type":"thread-title","last-assistant-message":"Create hello.txt"}"#,
            r#"{"type":"agent-turn-complete"}"#,
            r#"{"type":"agent-turn-complete","last-assistant-message":null}"#,
            r#"{"last-assistant-message":42}"#,
            r#"{"type":"agent-turn-complete","last-assistant-message":""}"#,
            r#"{"last-assistant-message":" \n\t "}"#,
            "{}",
        ] {
            assert!(
                notify(body.into()).await.starts_with(b"HTTP/1.1 200 "),
                "{body}"
            );
            assert_eq!(last_words().as_deref(), Some("Wrote hello.txt"), "{body}");
        }

        // Two POSTs that qualify: the later one is the last words. The transcript only grows, so the earlier one stays
        // above it. (Codex's title thread is told apart by the shape of its message: the next test.)
        assert!(notify(r#"{"last-assistant-message":"second"}"#.into())
            .await
            .starts_with(b"HTTP/1.1 200 "));
        assert_eq!(last_words().as_deref(), Some("second"));
        assert_eq!(texts(&core, &lead.id), ["Wrote hello.txt", "second"]);

        // Not JSON, or not an object: refused, and nothing is written
        for body in ["", "{", "[]", "null", r#""text""#] {
            assert!(
                notify(body.into()).await.starts_with(b"HTTP/1.1 400 "),
                "{body}"
            );
        }
        assert_eq!(
            core.team
                .on_notify(&lead.id, &vec![b' '; BODY_LIMIT + 1])
                .status,
            413
        );
        assert_eq!(
            core.team
                .on_notify("no-such-session", turn.to_string().as_bytes())
                .status,
            404
        );
        assert_eq!(texts(&core, &lead.id), ["Wrote hello.txt", "second"]);

        // A team that is closing writes nothing
        core.team.shutdown();
        assert_eq!(
            core.team
                .on_notify(&lead.id, turn.to_string().as_bytes())
                .status,
            503
        );
        assert_eq!(texts(&core, &lead.id), ["Wrote hello.txt", "second"]);
    }

    // S-TEAM-12
    #[tokio::test]
    async fn notify_ignores_the_title_threads_message_in_either_order() {
        // Recorded live (T27, codex-cli 0.171.0): Codex POSTs twice per task, both `agent-turn-complete` with the same
        // seven keys; the second thread's message is the JSON object `{"title":"..."}`, and its POST came before the
        // task's in one run and after it in another. The task's last words must not become the title.
        let (_dir, core, lead) = core_lead();
        let port = core.team.ensure_server().unwrap();
        let token = core.team.tokens.issue(&lead.id, true);
        let post = |thread: &str, message: &str| {
            let body =
                json!({"type": "agent-turn-complete", "client": "codex-tui", "thread-id": thread,
                "turn-id": thread, "cwd": "C:/work", "input-messages": ["Reply done"],
                "last-assistant-message": message})
                .to_string();
            let (token, id) = (token.clone(), lead.id.clone());
            async move { exchange_route(port, &token, "notify", &id, &body).await }
        };
        let title = r#"{"title":"Reply done"}"#;
        let last_words = || core.sessions.peek(&lead.id).unwrap().last_agent_text;

        // the title first, then the task's turn
        assert!(post("t2", title).await.starts_with(b"HTTP/1.1 200 "));
        assert!(texts(&core, &lead.id).is_empty());
        assert!(post("t1", "done").await.starts_with(b"HTTP/1.1 200 "));
        assert_eq!(last_words().as_deref(), Some("done"));
        // the task's turn first, then the title
        assert!(post("t4", title).await.starts_with(b"HTTP/1.1 200 "));
        assert_eq!(last_words().as_deref(), Some("done"));
        assert_eq!(texts(&core, &lead.id), ["done"]);

        // Only that shape is the title's: an object with more keys, a title in prose, or a title that is not text is a reply
        for reply in [
            r#"{"title":"Reply done","body":"x"}"#,
            r#"The title is {"title":"Reply done"}"#,
            r#"{"title":42}"#,
            r#"["title"]"#,
        ] {
            assert!(post("t5", reply).await.starts_with(b"HTTP/1.1 200 "));
            assert_eq!(last_words().as_deref(), Some(reply), "{reply}");
        }
    }

    // S-TEAM-12
    #[tokio::test]
    async fn notify_rejects_wrong_session_token() {
        use crate::model::AgentKind;
        let (_dir, core, lead) = core_lead();
        let worker = terminal_worker(&core, &lead, AgentKind::Codex, 1);
        let port = core.team.ensure_server().unwrap();
        let lead_token = core.team.tokens.issue(&lead.id, true);
        let worker_token = core.team.tokens.issue(&worker.id, false);
        let body = r#"{"last-assistant-message":"from codex"}"#;

        // A token writes its own session only: not another one, with that one's id in the path
        for (token, sid) in [(&lead_token, &worker.id), (&worker_token, &lead.id)] {
            let reply = exchange_route(port, token, "notify", sid, body).await;
            assert!(reply.starts_with(b"HTTP/1.1 403 "));
        }
        // and no token that is not issued, nor a revoked one, writes any
        let wrong = "0".repeat(64);
        for token in [wrong.as_str(), "invalid"] {
            let reply = exchange_route(port, token, "notify", &lead.id, body).await;
            assert!(reply.starts_with(b"HTTP/1.1 401 "));
        }
        assert!(texts(&core, &lead.id).is_empty() && texts(&core, &worker.id).is_empty());

        // Its own session: a worker's hook-only token reaches /notify too (Codex workers notify with it)
        for (token, sid) in [(&worker_token, &worker.id), (&lead_token, &lead.id)] {
            let reply = exchange_route(port, token, "notify", sid, body).await;
            assert!(reply.starts_with(b"HTTP/1.1 200 "));
            assert_eq!(texts(&core, sid), ["from codex"]);
        }
        core.team.tokens.revoke(&worker.id);
        let reply = exchange_route(port, &worker_token, "notify", &worker.id, body).await;
        assert!(reply.starts_with(b"HTTP/1.1 401 "));
        assert_eq!(texts(&core, &worker.id), ["from codex"]);
    }

    #[tokio::test]
    async fn team_hook_route_applies_effects() {
        let (_dir, core, lead) = core_lead();
        // Exercise the real service route and tokens without invoking unrelated Windows ACL setup.
        let port = core.team.ensure_server().unwrap();
        let token = core.team.tokens.issue(&lead.id, true);
        core.team.lock().live.insert(lead.id.clone());
        let body =
            json!({"hook_event_name":"SessionStart","session_id":"cli-owned-id"}).to_string();
        let reply = exchange(port, &token, &lead.id, &body).await;
        assert!(reply.starts_with(b"HTTP/1.1 200 "));
        assert!(is_ready(&core.team, &lead.id));
        assert!(!is_ready(&core.team, "cli-owned-id"));
        core.team.lead_exited(&lead.id);
        assert!(!is_ready(&core.team, &lead.id));
    }

    #[tokio::test]
    async fn hook_rejects_wrong_session_token() {
        let (_dir, core, lead) = core_lead();
        let other = core
            .sessions
            .create(CreateSessionInput {
                project_id: lead.project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        let port = core.team.ensure_server().unwrap();
        let token = core.team.tokens.issue(&lead.id, true);
        let body = json!({"hook_event_name":"UserPromptSubmit", "prompt":"route test"}).to_string();
        let reply = exchange(port, &token, &other.id, &body).await;
        assert!(reply.starts_with(b"HTTP/1.1 403 "));
        assert!(core
            .sessions
            .transcript_tail(&other.id, 100)
            .unwrap()
            .is_empty());
        assert!(core
            .sessions
            .transcript_tail(&lead.id, 100)
            .unwrap()
            .is_empty());
        let reply = exchange(port, &token, &lead.id, &body).await;
        assert!(reply.starts_with(b"HTTP/1.1 200 "));
        let rows = core.sessions.transcript_tail(&lead.id, 100).unwrap();
        assert!(matches!(rows.as_slice(), [row] if matches!(&row.event,
            AgentEvent::UserMessage { text, .. } if text == "route test")));
        assert!(core
            .sessions
            .transcript_tail(&other.id, 100)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn lead_exit_releases_its_workers_permissions() {
        let (_dir, core, lead) = core_lead();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id.clone(),
                    ..Default::default()
                },
                &lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        core.team.lock().live.insert(lead.id.clone());
        let team = core.team.clone();
        let sid = worker.id.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let job = std::thread::spawn(move || {
            tx.send(on_hook(
                &team,
                &sid,
                br#"{"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{}}"#,
            ))
            .unwrap();
        });
        let end = Instant::now() + Duration::from_secs(2);
        while core
            .sessions
            .peek(&worker.id)
            .unwrap()
            .pending_permission
            .is_none()
        {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        core.team.lead_exited(&lead.id);
        let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        job.join().unwrap();
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        assert!(core
            .sessions
            .peek(&worker.id)
            .unwrap()
            .pending_permission
            .is_none());
        assert!(core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .iter()
            .any(|row| matches!(
                &row.event,
                AgentEvent::PermissionResolved {
                    auto: true,
                    decision: PermissionDecision::Deny { .. },
                    ..
                }
            )));
    }

    #[tokio::test]
    async fn shutdown_sends_empty_200_to_connected_hook() {
        let (_dir, core, lead) = core_lead();
        let port = core.team.ensure_server().unwrap();
        let token = core.team.tokens.issue(&lead.id, true);
        let sid = lead.id.clone();
        let job = tokio::spawn(async move {
            exchange(
                port,
                &token,
                &sid,
                r#"{"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{}}"#,
            )
            .await
        });
        let end = Instant::now() + Duration::from_secs(2);
        while core
            .sessions
            .peek(&lead.id)
            .unwrap()
            .pending_permission
            .is_none()
        {
            assert!(Instant::now() < end);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        core.team.shutdown();
        let reply = job.await.unwrap();
        assert!(
            reply.starts_with(b"HTTP/1.1 200 "),
            "shutdown must send the held empty 200 before closing its socket"
        );
        assert!(reply.ends_with(b"\r\n\r\n"));
    }

    #[tokio::test]
    async fn lead_replacement_revokes_token_before_forgetting_hooks() {
        let (_dir, core, lead) = core_lead();
        core.team.ensure_server().unwrap();
        let old_token = core.team.tokens.issue(&lead.id, true);
        // Block cleanup at the hook-state mutex; revocation must already have happened.
        let guard = core.team.hook_state.sessions.lock().unwrap();
        let team = core.team.clone();
        let replacing = std::thread::spawn(move || team.lead_launch(&lead));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let revoked = loop {
            if core
                .team
                .tokens
                .resolve(Some(&format!("Bearer {old_token}")))
                .is_none()
            {
                break true;
            }
            if std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::yield_now();
        };
        drop(guard);
        // Only the ordering before file setup matters here; ACL setup can fail in the sandbox.
        let _ = replacing.join().unwrap();
        assert!(
            revoked,
            "old token must be revoked before hook cleanup acquires its mutex"
        );
    }
}
