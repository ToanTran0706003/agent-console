use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_core::agents::event::{AgentEvent, TaskStatus};
use ac_core::events::RecordingSink;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, SessionState};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::state::StateInput;
use ac_core::team::hooks::{self, HookEffect};
use ac_core::team::http::{Handler, LoopbackServer, Tokens};
use ac_core::Core;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn fixture() -> Vec<Value> {
    include_str!("../../../fixtures/protocol/claude-hooks.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn events(effects: &[HookEffect]) -> Vec<AgentEvent> {
    effects
        .iter()
        .flat_map(|effect| match effect {
            HookEffect::Events(events) => events.clone(),
            _ => vec![],
        })
        .collect()
}

// S-TEAM-12
#[test]
fn hook_payloads_map_to_events() {
    let payloads = fixture();
    assert_eq!(payloads.len(), 23);
    for (index, payload) in payloads.iter().enumerate() {
        let effects = hooks::map_hook(payload);
        let mapped = events(&effects);
        match payload["hook_event_name"].as_str().unwrap() {
            "SessionStart" => assert!(matches!(effects.as_slice(), [HookEffect::Ready])),
            "UserPromptSubmit" if index == 19 => {
                assert!(mapped.is_empty());
                assert!(matches!(
                    effects.as_slice(),
                    [HookEffect::State(StateInput::UserSent)]
                ));
            }
            "UserPromptSubmit" => {
                assert_eq!(
                    mapped,
                    vec![AgentEvent::UserMessage {
                        text: payload["prompt"].as_str().unwrap().into(),
                        attachments: vec![],
                        steered: false,
                    }]
                );
                assert!(matches!(
                    effects.last(),
                    Some(HookEffect::State(StateInput::UserSent))
                ));
            }
            "PreToolUse" | "PostToolUse" if payload.get("agent_id").is_some() => {
                assert!(
                    matches!(&mapped[0], AgentEvent::TaskStep { task_id, id, .. }
                    if task_id == payload["agent_id"].as_str().unwrap()
                    && id == payload["tool_use_id"].as_str().unwrap())
                );
            }
            "PreToolUse" => assert_eq!(
                mapped,
                vec![AgentEvent::ToolStarted {
                    id: payload["tool_use_id"].as_str().unwrap().into(),
                    name: payload["tool_name"].as_str().unwrap().into(),
                    input: payload["tool_input"].clone(),
                }]
            ),
            "PostToolUse" => assert!(
                matches!(&mapped[0], AgentEvent::ToolFinished { id, ok: true, .. }
                if id == payload["tool_use_id"].as_str().unwrap())
            ),
            "SubagentStart" => assert_eq!(
                mapped,
                vec![AgentEvent::TaskStarted {
                    id: payload["agent_id"].as_str().unwrap().into(),
                    description: payload["agent_type"].as_str().unwrap().into(),
                    agent_type: Some("Explore".into()),
                    background: false,
                }]
            ),
            "SubagentStop" => assert!(
                matches!(&mapped[0], AgentEvent::TaskFinished { id, status: TaskStatus::Completed, .. }
                if id == payload["agent_id"].as_str().unwrap())
            ),
            "Notification" if payload["notification_type"] == "idle_prompt" => {
                assert!(matches!(
                    effects.as_slice(),
                    [HookEffect::State(StateInput::UserStopped)]
                ));
            }
            "Notification" => assert!(effects.is_empty()),
            "PermissionRequest" => assert!(matches!(effects.as_slice(),
                [HookEffect::AwaitDecision { request_id, tool, input }]
                if request_id.is_empty() && tool == payload["tool_name"].as_str().unwrap() && input == &payload["tool_input"])),
            "Stop" => {
                assert!(matches!(&mapped[0], AgentEvent::AssistantText { text, .. }
                    if text == payload["last_assistant_message"].as_str().unwrap()));
                assert_eq!(effects.len(), if index == 14 { 1 } else { 2 });
            }
            name => panic!("uncovered fixture hook {name}"),
        }
    }
}

#[test]
fn subagent_tools_go_to_task_steps() {
    for failed in [false, true] {
        let input = json!({"command":"é".repeat(250)});
        let pre = hooks::map_hook(&json!({"hook_event_name":"PreToolUse", "agent_id":"child",
            "tool_use_id":"tool", "tool_name":"Bash", "tool_input":input}));
        assert_eq!(
            events(&pre),
            vec![AgentEvent::TaskStep {
                task_id: "child".into(),
                id: "tool".into(),
                tool: Some("Bash".into()),
                text: "é".repeat(200),
                ok: None,
            }]
        );
        let post = hooks::map_hook(&json!({"hook_event_name":"PostToolUse", "agent_id":"child",
            "tool_use_id":"tool", "tool_response":{"is_error":failed,"content":"result"}}));
        assert_eq!(
            events(&post),
            vec![AgentEvent::TaskStep {
                task_id: "child".into(),
                id: "tool".into(),
                tool: None,
                text: "result".into(),
                ok: Some(!failed),
            }]
        );
    }
}

fn curl_path() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
        .join("curl.exe")
}

fn settings(dir: &Path, worker: bool) -> Value {
    let path = hooks::write_settings(
        dir,
        43210,
        "session-1",
        &dir.join("auth.txt"),
        &curl_path(),
        worker,
    )
    .unwrap();
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn settings_file_has_no_permission_hook_for_lead() {
    let dir = tempfile::tempdir().unwrap();
    let lead = settings(dir.path(), false);
    assert_eq!(lead["hooks"].as_object().unwrap().len(), 8);
    assert!(lead["hooks"].get("PermissionRequest").is_none());
    for name in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "SubagentStart",
        "SubagentStop",
        "Notification",
        "Stop",
    ] {
        let hook = &lead["hooks"][name][0]["hooks"][0];
        assert_eq!(hook["type"], "command");
        assert_ne!(hook["async"], true);
    }
    let worker = settings(dir.path(), true);
    let permission = &worker["hooks"]["PermissionRequest"][0]["hooks"][0];
    assert_eq!(permission["timeout"], 610);
    assert_ne!(permission["async"], true);
    assert!(permission["command"]
        .as_str()
        .unwrap()
        .contains("--max-time 610"));
}

#[test]
fn curl_path_is_absolute_system32() {
    let dir = tempfile::tempdir().unwrap();
    let config = settings(dir.path(), true);
    let curl = curl_path();
    assert!(curl.is_absolute());
    for entry in config["hooks"].as_object().unwrap().values() {
        let command = entry[0]["hooks"][0]["command"].as_str().unwrap();
        assert!(command.starts_with(&format!("'{}' ", curl.to_string_lossy().replace('\\', "/"))));
        assert!(command.contains(" -H '@"));
        assert!(command.contains(" --data-binary @- "));
        assert!(command.ends_with("'http://127.0.0.1:43210/hook/session-1'"));
        assert!(!command.contains('%'));
        assert!(!command.contains("Bearer"));
        assert!(!command.contains("Authorization"));
    }
    assert!(hooks::write_settings(
        dir.path(),
        1,
        "sid",
        &dir.path().join("auth"),
        Path::new("curl.exe"),
        true
    )
    .is_err());
    assert!(hooks::write_settings(
        dir.path(),
        1,
        "sid/other",
        &dir.path().join("auth"),
        &curl,
        true
    )
    .is_err());
    let auth = dir
        .path()
        .join("it's $HOME `data` $(echo x)")
        .join("auth.txt");
    let path = hooks::write_settings(dir.path(), 1, "sid", &auth, &curl, true).unwrap();
    let config: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let command = config["hooks"]["Stop"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(command.contains("it'\"'\"'s $HOME `data` $(echo x)"));
}

#[test]
fn map_hook_ignores_unknown_event() {
    for payload in [
        json!({"hook_event_name":"FutureHook"}),
        json!({}),
        Value::Null,
        json!([]),
    ] {
        assert!(hooks::map_hook(&payload).is_empty());
    }
}

fn core_session() -> (Core, tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let core =
        Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap();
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
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    (core, dir, session.id)
}

#[test]
fn hooks_apply_transcript_state_and_ready() {
    let (core, _dir, sid) = core_session();
    core.sessions
        .set_state_input(&sid, StateInput::Spawned)
        .unwrap();
    assert!(!hooks::is_ready(&core.team, &sid));
    for (index, payload) in fixture().iter().enumerate() {
        let reply = hooks::on_hook(&core.team, &sid, &serde_json::to_vec(payload).unwrap());
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        if index == 0 {
            assert!(hooks::is_ready(&core.team, &sid));
        }
        if index == 1 || index == 14 || index == 19 {
            assert_eq!(
                core.sessions.get(&sid).unwrap().state,
                SessionState::Working
            );
        }
    }
    assert_eq!(
        core.sessions.get(&sid).unwrap().state,
        SessionState::WaitingInput
    );
    let rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    assert_eq!(
        rows.iter()
            .filter(|r| matches!(r.event, AgentEvent::UserMessage { .. }))
            .count(),
        1
    );
    let finished: Vec<_> = rows
        .iter()
        .filter_map(|r| match &r.event {
            AgentEvent::TaskFinished { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(finished, vec!["ad94fcb41840f4822"]);
    assert!(!rows.iter().any(|r| matches!(
        r.event,
        AgentEvent::PermissionRequested { .. } | AgentEvent::PermissionResolved { .. }
    )));
    // New run drops readiness/task ids from the preceding run.
    hooks::forget(&core.team, &sid);
    assert!(!hooks::is_ready(&core.team, &sid));
}

async fn exchange(port: u16, token: &str, sid: &str, body: &str, length: usize) -> String {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let head = format!("POST /hook/{sid} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n{body}");
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut bytes = vec![];
        stream.read_to_end(&mut bytes).await.unwrap();
        String::from_utf8(bytes).unwrap()
    }).await.unwrap()
}

#[test]
fn session_start_preserves_running_subagent() {
    let (core, _dir, sid) = core_session();
    for name in ["SubagentStart", "SessionStart", "SubagentStop"] {
        let payload = json!({"hook_event_name": name, "agent_id": "child"});
        assert_eq!(
            hooks::on_hook(&core.team, &sid, &serde_json::to_vec(&payload).unwrap()).status,
            200
        );
    }
    assert!(hooks::is_ready(&core.team, &sid));
    let rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    assert!(rows.iter().any(|row| matches!(&row.event,
        AgentEvent::TaskFinished { id, status: TaskStatus::Completed, .. } if id == "child")));
}

#[test]
fn hook_unknown_session_returns_404() {
    let (core, _dir, _) = core_session();
    let body = br#"{"hook_event_name":"SessionStart"}"#;
    let reply = hooks::on_hook(&core.team, "unknown", body);
    assert_eq!(reply.status, 404);
    assert!(reply.body.is_empty());
    assert!(!hooks::is_ready(&core.team, "unknown"));
}

#[test]
fn hook_stopped_service_returns_503() {
    let (core, _dir, sid) = core_session();
    core.team.shutdown();
    let body = br#"{"hook_event_name":"SessionStart"}"#;
    let reply = hooks::on_hook(&core.team, &sid, body);
    assert_eq!(reply.status, 503);
    assert!(reply.body.is_empty());
    assert!(!hooks::is_ready(&core.team, &sid));
    assert!(core.sessions.transcript_tail(&sid, 100).unwrap().is_empty());
}

#[tokio::test]
async fn oversize_or_bad_json_hook_is_rejected() {
    let (core, _dir, sid) = core_session();
    let team = core.team.clone();
    let handler: Handler = Arc::new(move |_, sid, body| hooks::on_hook(&team, sid, &body));
    let tokens = Arc::new(Tokens::default());
    let token = tokens.issue(&sid, false);
    let server =
        LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
    for (body, length, status) in [
        ("{", 1, 400),
        ("[]", 2, 400),
        ("null", 4, 400),
        ("", 1048577, 413),
    ] {
        let reply = exchange(server.port, &token, &sid, body, length).await;
        assert!(reply.starts_with(&format!("HTTP/1.1 {status} ")));
    }
    assert_eq!(
        hooks::on_hook(&core.team, &sid, &vec![b' '; 1048577]).status,
        413
    );
    assert!(!hooks::is_ready(&core.team, &sid));
    assert!(core.sessions.transcript_tail(&sid, 100).unwrap().is_empty());
}
