//! Claude terminal hooks (S-TEAM-12). Bodies, tool inputs and auth are never logged.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{json, Value};

use super::http::HttpReply;
use super::TeamService;
use crate::agents::event::{AgentEvent, TaskStatus};
use crate::ids::new_id;
use crate::sessions::state::StateInput;
use crate::{CoreError, Result};

const BODY_LIMIT: usize = 1024 * 1024;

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
    // Reuse the team session-id validation; no payload-supplied path reaches a command.
    super::launch::session_dir(dir, session_id)?;
    if !curl.is_absolute() || !auth.is_absolute() {
        return Err(CoreError::Invalid(
            "hook transport paths must be absolute".into(),
        ));
    }
    let mut hooks = serde_json::Map::new();
    for name in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "SubagentStart",
        "SubagentStop",
        "Notification",
        "Stop",
        "PermissionRequest",
    ] {
        if name == "PermissionRequest" && !worker {
            continue;
        }
        let timeout = if name == "PermissionRequest" { 610 } else { 10 };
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
}

#[derive(Default)]
// ponytail: one global mutex is held across DB appends, serialising hooks of all sessions;
// use per-session locks if contention ever matters.
pub(super) struct HookState(Mutex<HashMap<String, HookSession>>);

/// T24 uses readiness for task delivery; SessionStart's CLI id is not the app session id.
pub fn is_ready(team: &TeamService, session_id: &str) -> bool {
    team.hook_state
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(session_id)
        .is_some_and(|session| session.ready)
}

/// End/replacement of a process must discard its readiness and subagent ids.
// TODO(M10-T24): call hooks::forget when a worker's process ends, sleeps or is replaced
pub fn forget(team: &TeamService, session_id: &str) {
    team.hook_state
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(session_id);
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
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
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
            HookEffect::Ready => {
                sessions.entry(session_id.into()).or_default().ready = true;
                Ok(())
            }
            HookEffect::AwaitDecision { .. } => {
                // ponytail: M10-T23 will hold the reply for the user's decision. Empty leaves the terminal prompt;
                // this task must NEVER supply an allow (including on errors or timeouts).
                Ok(())
            }
        };
        if applied.is_err() {
            return super::empty_reply(500);
        }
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

    fn core_lead() -> (Core, tempfile::TempDir, Session) {
        let dir = tempfile::tempdir().unwrap();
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
        (core, dir, lead)
    }

    async fn exchange(port: u16, token: &str, sid: &str, body: &str) -> Vec<u8> {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let request = format!("POST /hook/{sid} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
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

    #[tokio::test]
    async fn team_hook_route_applies_effects() {
        let (core, _dir, lead) = core_lead();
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
        let (core, _dir, lead) = core_lead();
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

    #[tokio::test]
    async fn lead_replacement_revokes_token_before_forgetting_hooks() {
        let (core, _dir, lead) = core_lead();
        core.team.ensure_server().unwrap();
        let old_token = core.team.tokens.issue(&lead.id, true);
        // Block cleanup at the hook-state mutex; revocation must already have happened.
        let guard = core.team.hook_state.0.lock().unwrap();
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
