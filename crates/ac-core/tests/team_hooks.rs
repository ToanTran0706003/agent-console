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
                model: None,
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
                model: None,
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

fn core_session() -> (ac_core::testing::TestDir, Core, String) {
    let dir = ac_core::testing::temp_dir();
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
    (dir, core, session.id)
}

#[test]
fn hooks_apply_transcript_state_and_ready() {
    let (_dir, core, sid) = core_session();
    hooks::set_permission_wait(&core.team, std::time::Duration::ZERO);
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
    // Permission hooks are exercised with an immediate fallback to the terminal prompt.
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(row.event, AgentEvent::PermissionRequested { .. }))
            .count(),
        2
    );
    resolved(&core, &sid, 2, true);
    // New run drops readiness/task ids from the preceding run.
    hooks::forget(&core.team, &sid);
    assert!(!hooks::is_ready(&core.team, &sid));
}

use ac_core::agents::event::PermissionDecision;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn permission(core: &Core, sid: &str) -> mpsc::Receiver<ac_core::team::http::HttpReply> {
    let team = core.team.clone();
    let sid = sid.to_owned();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reply = hooks::on_hook(&team, &sid, br#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"git push"}}"#);
        let _ = tx.send(reply);
    });
    rx
}

fn pending(core: &Core, sid: &str, count: usize) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let ids: Vec<_> = core
            .sessions
            .transcript_tail(sid, 100)
            .unwrap()
            .iter()
            .filter_map(|row| {
                if let AgentEvent::PermissionRequested { request_id, .. } = &row.event {
                    Some(request_id.clone())
                } else {
                    None
                }
            })
            .collect();
        if ids.len() >= count {
            return ids;
        }
        assert!(
            Instant::now() < end,
            "PermissionRequested must be recorded before waiting"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn resolved(core: &Core, sid: &str, count: usize, auto: bool) {
    let rows = core.sessions.transcript_tail(sid, 100).unwrap();
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(&row.event,
        AgentEvent::PermissionResolved { auto: a, decision, .. }
        if *a == auto && (!auto || matches!(decision, PermissionDecision::Deny { .. }))))
            .count(),
        count
    );
    assert!(core
        .sessions
        .peek(sid)
        .unwrap()
        .pending_permission
        .is_none());
    assert_ne!(
        core.sessions.get(sid).unwrap().state,
        SessionState::NeedsPermission
    );
}

// S-TEAM-12
#[test]
fn hook_permission_allow_from_app() {
    let (_dir, core, sid) = core_session();
    let rx = permission(&core, &sid);
    let ids = pending(&core, &sid, 1);
    assert!(rx.try_recv().is_err(), "HTTP reply must be held");
    assert_eq!(
        core.sessions.get(&sid).unwrap().state,
        SessionState::NeedsPermission
    );
    assert!(
        core.sessions
            .peek(&sid)
            .unwrap()
            .pending_permission
            .unwrap()
            .risky
    );
    let rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    let AgentEvent::PermissionRequested { deadline, .. } = &rows[0].event else {
        panic!("first row must be PermissionRequested");
    };
    let remaining = chrono::DateTime::parse_from_rfc3339(deadline)
        .unwrap()
        .signed_duration_since(chrono::Utc::now())
        .num_seconds();
    assert!((598..=600).contains(&remaining));
    core.answer_permission(&sid, &ids[0], PermissionDecision::Allow)
        .unwrap();
    let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, br#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#);
    resolved(&core, &sid, 1, false);
    stop_and_assert_one_resolution(&core, &sid, &ids[0]);
    assert!(core
        .answer_permission(&sid, &ids[0], PermissionDecision::Allow)
        .is_err());
}

#[test]
fn hook_permission_deny_from_app() {
    let (_dir, core, sid) = core_session();
    let rx = permission(&core, &sid);
    let ids = pending(&core, &sid, 1);
    core.answer_permission(&sid, &ids[0], PermissionDecision::Deny { reason: None })
        .unwrap();
    let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, br#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied by the user in Termplex"}}}"#);
    resolved(&core, &sid, 1, false);
    stop_and_assert_one_resolution(&core, &sid, &ids[0]);
}

fn stop_and_assert_one_resolution(core: &Core, sid: &str, id: &str) {
    assert_eq!(
        hooks::on_hook(&core.team, sid, br#"{"hook_event_name":"Stop"}"#).status,
        200
    );
    assert_eq!(core.sessions.transcript_tail(sid, 100).unwrap().iter().filter(|row|
        matches!(&row.event, AgentEvent::PermissionResolved { request_id, .. } if request_id == id)
    ).count(), 1);
}

// S-TEAM-12
#[test]
fn hook_timeout_returns_empty_reply_not_allow() {
    let (_dir, core, sid) = core_session();
    hooks::set_permission_wait(&core.team, Duration::from_millis(30));
    let reply = permission(&core, &sid)
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty());
    resolved(&core, &sid, 1, true);
    let ids = pending(&core, &sid, 1);
    assert!(core
        .answer_permission(&sid, &ids[0], PermissionDecision::Allow)
        .is_err());
}

#[test]
fn post_tool_use_cancels_wait() {
    for name in ["PostToolUse", "Stop"] {
        let (_dir, core, sid) = core_session();
        let rx = permission(&core, &sid);
        pending(&core, &sid, 1);
        let body = json!({"hook_event_name":name,"tool_use_id":"tool"}).to_string();
        assert_eq!(
            hooks::on_hook(&core.team, &sid, body.as_bytes()).status,
            200
        );
        let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        resolved(&core, &sid, 1, true);
    }
}

#[test]
fn answer_from_other_session_does_not_resolve() {
    let (_dir, core, sid) = core_session();
    let session = core.sessions.get(&sid).unwrap();
    let other = core
        .sessions
        .create(CreateSessionInput {
            project_id: session.project_id,
            ..Default::default()
        })
        .unwrap();
    let rx = permission(&core, &sid);
    let ids = pending(&core, &sid, 1);
    assert!(core
        .answer_permission(&other.id, &ids[0], PermissionDecision::Allow)
        .is_err());
    // A terminal event from another session must leave this session's wait intact too.
    assert_eq!(
        hooks::on_hook(&core.team, &other.id, br#"{"hook_event_name":"Stop"}"#).status,
        200
    );
    assert!(core
        .answer_permission(&sid, &ids[0], PermissionDecision::AllowAlways)
        .is_err());
    assert!(rx.try_recv().is_err());
    core.answer_permission(&sid, &ids[0], PermissionDecision::Allow)
        .unwrap();
    assert!(!rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .body
        .is_empty());
}

#[test]
fn held_waits_are_capped() {
    let (_dir, core, sid) = core_session();
    let mut waits = vec![];
    for n in 1..=8 {
        waits.push(permission(&core, &sid));
        pending(&core, &sid, n);
    }
    let reply = permission(&core, &sid)
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty());
    for rx in &waits {
        assert!(rx.try_recv().is_err());
    }
    assert_eq!(
        core.sessions.get(&sid).unwrap().state,
        SessionState::NeedsPermission
    );
    core.team.shutdown();
    for rx in waits {
        assert!(rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .body
            .is_empty());
    }
    resolved(&core, &sid, 8, true);
}

#[test]
fn held_waits_have_a_global_cap() {
    let (_dir, core, sid) = core_session();
    let project_id = core.sessions.get(&sid).unwrap().project_id;
    let mut waits = vec![];
    for _ in 0..3 {
        let other = core
            .sessions
            .create(CreateSessionInput {
                project_id: project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        for n in 1..=8 {
            waits.push(permission(&core, &other.id));
            pending(&core, &other.id, n);
        }
    }
    let reply = permission(&core, &sid).recv_timeout(Duration::from_millis(300));
    core.team.shutdown();
    let reply = reply.expect("25th wait must return immediately at the global cap");
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty());
    assert!(core.sessions.transcript_tail(&sid, 100).unwrap().is_empty());
    for rx in waits {
        assert!(rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .body
            .is_empty());
    }
}

#[test]
fn over_cap_request_appends_nothing() {
    let (_dir, core, sid) = core_session();
    let mut waits = vec![];
    for n in 1..=8 {
        waits.push(permission(&core, &sid));
        pending(&core, &sid, n);
    }
    let before = core.sessions.get(&sid).unwrap();
    let rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    let reply = permission(&core, &sid)
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    let after = core.sessions.get(&sid).unwrap();
    let after_rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    core.team.shutdown();
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty());
    assert_eq!(
        after_rows.len(),
        rows.len(),
        "over-cap request must append nothing"
    );
    assert_eq!(after.state, before.state);
    assert_eq!(after.updated_at, before.updated_at);
}

#[test]
fn oversize_tool_input_is_not_held() {
    let (_dir, core, sid) = core_session();
    hooks::set_permission_wait(&core.team, Duration::from_secs(1));
    // The serialized UTF-8 input, including JSON escaping, is the bound.
    for input in [json!("é".repeat(32768)), json!("\n".repeat(32768))] {
        let before = core.sessions.get(&sid).unwrap();
        let payload =
            json!({"hook_event_name":"PermissionRequest", "tool_name":"Read", "tool_input":input});
        let reply = hooks::on_hook(&core.team, &sid, &serde_json::to_vec(&payload).unwrap());
        assert_eq!(reply.status, 200);
        assert!(reply.body.is_empty());
        assert!(
            core.sessions.transcript_tail(&sid, 100).unwrap().is_empty(),
            "oversize input must append nothing"
        );
        let after = core.sessions.get(&sid).unwrap();
        assert_eq!(after.state, before.state);
        assert_eq!(after.updated_at, before.updated_at);
    }
}

#[test]
fn state_restore_failure_records_auto_deny_not_allow() {
    let (_dir, core, sid) = core_session();
    let first = permission(&core, &sid);
    let ids = pending(&core, &sid, 1);
    let second = permission(&core, &sid);
    pending(&core, &sid, 2);
    core.db.conn().execute_batch("CREATE TEMP TRIGGER fail_permission_restore BEFORE UPDATE OF state ON sessions
        WHEN NEW.state = 'needs_permission' AND EXISTS (
            SELECT 1 FROM transcript WHERE session_id = NEW.id AND json_extract(event_json, '$.type') = 'permission_resolved')
        BEGIN SELECT RAISE(ABORT, 'injected restore failure'); END;").unwrap();
    let answer = core.answer_permission(&sid, &ids[0], PermissionDecision::Allow);
    let reply = first.recv_timeout(Duration::from_secs(2)).unwrap();
    core.db
        .conn()
        .execute_batch("DROP TRIGGER fail_permission_restore")
        .unwrap();
    core.team.shutdown();
    second.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(answer.is_err());
    assert!(reply.body.is_empty());
    let rows = core.sessions.transcript_tail(&sid, 100).unwrap();
    let decisions: Vec<_> = rows
        .iter()
        .filter_map(|row| match &row.event {
            AgentEvent::PermissionResolved {
                request_id,
                decision,
                auto,
                ..
            } if request_id == &ids[0] => Some((decision, *auto)),
            _ => None,
        })
        .collect();
    assert_eq!(decisions.len(), 1);
    assert!(
        matches!(decisions[0], (PermissionDecision::Deny { .. }, true)),
        "state failure must record auto-Deny"
    );
}

#[test]
fn shutdown_releases_held_waits() {
    let (_dir, core, sid) = core_session();
    let rx = permission(&core, &sid);
    pending(&core, &sid, 1);
    core.team.shutdown();
    let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty());
    resolved(&core, &sid, 1, true);
}

#[tokio::test]
async fn client_disconnect_ends_wait_with_auto_deny() {
    let (_dir, core, sid) = core_session();
    let team = core.team.clone();
    let handler: Handler = Arc::new(move |_, sid, body| hooks::on_hook(&team, sid, &body));
    let tokens = Arc::new(Tokens::default());
    let token = tokens.issue(&sid, false);
    let server =
        LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler.clone()).unwrap();
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", server.port))
        .await
        .unwrap();
    let body = r#"{"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{}}"#;
    let request = format!("POST /hook/{sid} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", server.port, body.len());
    stream.write_all(request.as_bytes()).await.unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while core
        .sessions
        .peek(&sid)
        .unwrap()
        .pending_permission
        .is_none()
    {
        assert!(
            Instant::now() < end,
            "disconnected hook must first publish its pending permission"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    drop(stream);
    while core
        .sessions
        .peek(&sid)
        .unwrap()
        .pending_permission
        .is_some()
    {
        assert!(Instant::now() < end, "disconnect must auto-deny promptly");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    resolved(&core, &sid, 1, true);
    stop_loopback(server, handler).await;
}

async fn stop_loopback(server: LoopbackServer, handler: Handler) {
    use std::time::Duration;

    drop(server);
    // The listener and blocking requests own copies of the handler, which holds the database open.
    tokio::time::timeout(Duration::from_secs(2), async {
        while Arc::strong_count(&handler) != 1 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("loopback tasks did not release the handler");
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
    let (_dir, core, sid) = core_session();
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
    let (_dir, core, _) = core_session();
    let body = br#"{"hook_event_name":"SessionStart"}"#;
    let reply = hooks::on_hook(&core.team, "unknown", body);
    assert_eq!(reply.status, 404);
    assert!(reply.body.is_empty());
    assert!(!hooks::is_ready(&core.team, "unknown"));
}

#[test]
fn hook_stopped_service_returns_503() {
    let (_dir, core, sid) = core_session();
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
    let (_dir, core, sid) = core_session();
    let team = core.team.clone();
    let handler: Handler = Arc::new(move |_, sid, body| hooks::on_hook(&team, sid, &body));
    let tokens = Arc::new(Tokens::default());
    let token = tokens.issue(&sid, false);
    let server =
        LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler.clone()).unwrap();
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
    stop_loopback(server, handler).await;
}

#[cfg(windows)]
struct StatusTerminal {
    core: Core,
    dir: ac_core::testing::TestDir,
    project: String,
}

#[cfg(windows)]
impl StatusTerminal {
    fn new() -> Self {
        use ac_core::model::{Provider, SettingsPatch};
        let dir = ac_core::testing::temp_dir();
        let config = dir.path().join("provider");
        let codex = dir.path().join("codex");
        let project = dir.path().join("project");
        for folder in [&config, &codex, &project] {
            std::fs::create_dir(folder).unwrap();
        }
        std::fs::write(config.join("settings.json"), Self::SENTINEL).unwrap();
        let core = Core::open_with_primaries(
            &dir.path().join("data"),
            RecordingSink::new(),
            &[(Provider::Claude, config.clone()), (Provider::Codex, codex)],
        )
        .unwrap();
        let fixture = dir.path().join("hold.jsonl");
        std::fs::write(&fixture, r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#).unwrap();
        let mut launch = core.settings.get().unwrap().agents_launch;
        launch.claude.env = vec![
            (
                "CLAUDE_CONFIG_DIR".into(),
                config.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_FIXTURE".into(),
                fixture.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_ARGS_LOG".into(),
                dir.path().join("argv.json").to_string_lossy().into_owned(),
            ),
        ];
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: project.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0)
            .id;
        Self { core, dir, project }
    }

    const SENTINEL: &'static [u8] =
        br#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"fixture-only"}]}]}}"#;

    fn create(&self) -> String {
        use ac_core::model::{AgentKind, SessionMode};
        self.core
            .create_session(CreateSessionInput {
                project_id: self.project.clone(),
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap()
            .id
    }

    fn argv(&self) -> Vec<String> {
        let argv = self.dir.path().join("argv.json");
        let deadline = Instant::now() + Duration::from_secs(30);
        while !argv.exists() {
            assert!(Instant::now() < deadline, "mock terminal did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        let args: Vec<String> = serde_json::from_slice(&std::fs::read(&argv).unwrap()).unwrap();
        std::fs::remove_file(argv).unwrap();
        args
    }

    fn profile(&self) -> PathBuf {
        let args = self.argv();
        assert_eq!(
            args.iter().filter(|arg| *arg == "--settings").count(),
            1,
            "ordinary Claude terminal must receive one generated status profile"
        );
        assert!(!args
            .iter()
            .any(|arg| arg == "--mcp-config" || arg == "--permission-mode"));
        let index = args.iter().position(|arg| arg == "--settings").unwrap();
        PathBuf::from(&args[index + 1])
    }

    fn endpoint(profile: &Path) -> (u16, String) {
        let settings: Value = serde_json::from_slice(&std::fs::read(profile).unwrap()).unwrap();
        let command = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let port = command
            .split("http://127.0.0.1:")
            .nth(1)
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let auth = std::fs::read_to_string(profile.with_file_name("auth.txt")).unwrap();
        (
            port,
            auth.strip_prefix("Authorization: Bearer ")
                .unwrap()
                .to_owned(),
        )
    }
}

#[cfg(windows)]
impl Drop for StatusTerminal {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

#[cfg(windows)]
async fn status_exchange(port: u16, token: &str, path: &str, body: &str) -> u16 {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let head = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut bytes = vec![];
        stream.read_to_end(&mut bytes).await.unwrap();
        std::str::from_utf8(&bytes).unwrap().split_whitespace().nth(1).unwrap().parse().unwrap()
    }).await.unwrap()
}

#[cfg(windows)]
#[tokio::test]
async fn m35_status_hook_is_launch_scoped() {
    let t = StatusTerminal::new();
    let sid = t.create();
    let first = t.profile();
    let (port, old_token) = StatusTerminal::endpoint(&first);
    let hook = format!("/hook/{sid}");
    let started = r#"{"hook_event_name":"SessionStart"}"#;
    assert_eq!(status_exchange(port, &old_token, &hook, started).await, 200);
    t.core.sleep_session(&sid).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while t.core.pty.is_alive(&sid) {
        assert!(Instant::now() < deadline, "mock terminal did not stop");
        std::thread::sleep(Duration::from_millis(10));
    }
    t.core.wake_session(&sid).unwrap();
    let second = t.profile();
    let (port, token) = StatusTerminal::endpoint(&second);
    assert_ne!(
        first, second,
        "a stale process must not be able to read the replacement's header file"
    );
    assert!(!first.exists());
    assert_eq!(status_exchange(port, &old_token, &hook, started).await, 401);
    assert_eq!(status_exchange(port, &token, &hook, started).await, 200);
    assert_eq!(status_exchange(port, &token, &hook, "{").await, 400);
    assert!(exchange(port, &token, &sid, "", 1048577)
        .await
        .starts_with("HTTP/1.1 413 "));
    assert_eq!(
        status_exchange(port, &token, "/hook/other", started).await,
        403
    );
    assert_eq!(status_exchange(port, &token, "/mcp", "{}").await, 403);
    assert_eq!(
        status_exchange(port, &token, &format!("/notify/{sid}"), "{}").await,
        403
    );
}

#[cfg(windows)]
#[tokio::test]
async fn m35_claude_terminal_settings_preserve_user_hooks() {
    let t = StatusTerminal::new();
    // Release a mock CLI to exit normally after its hook exchange, with no terminal input.
    let gate = t.dir.path().join("exit-gate");
    let mut launch = t.core.settings.get().unwrap().agents_launch;
    launch.claude.env.push((
        "AC_FAKE_STDIN_GATE".into(),
        gate.to_string_lossy().into_owned(),
    ));
    t.core
        .settings
        .set(ac_core::model::SettingsPatch {
            agents_launch: Some(launch),
            ..Default::default()
        })
        .unwrap();
    std::fs::write(t.dir.path().join("hold.jsonl"), b"").unwrap();
    let sid = t.create();
    let profile = t.profile();
    let settings: Value = serde_json::from_slice(&std::fs::read(&profile).unwrap()).unwrap();
    for event in [
        "SessionStart",
        "UserPromptSubmit",
        "PermissionRequest",
        "PostToolUse",
        "Stop",
    ] {
        assert_eq!(
            settings["hooks"][event][0]["hooks"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(settings["hooks"][event][0]["hooks"][0]["timeout"], 10);
    }
    let (port, token) = StatusTerminal::endpoint(&profile);
    let hook = format!("/hook/{sid}");
    assert_eq!(
        status_exchange(
            port,
            &token,
            &hook,
            r#"{"hook_event_name":"PermissionRequest","tool_use_id":"request-1"}"#
        )
        .await,
        200
    );
    assert!(t
        .core
        .sessions
        .peek(&sid)
        .unwrap()
        .pending_permission
        .is_none());
    assert_eq!(
        std::fs::read(t.dir.path().join("provider/settings.json")).unwrap(),
        StatusTerminal::SENTINEL
    );
    std::fs::write(gate.with_extension("release"), b"go").unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while profile.exists() || t.core.pty.is_alive(&sid) {
        assert!(
            Instant::now() < deadline,
            "matching exit did not revoke the status profile"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!profile.exists());
    assert_eq!(status_exchange(port, &token, &hook, "{}").await, 401);
}

#[cfg(windows)]
#[test]
fn m35_claude_terminal_settings_setup_failure_starts_without_status() {
    let t = StatusTerminal::new();
    let launch_root = t.dir.path().join("data/team");
    // A non-directory launch root makes protected profile setup fail deterministically.
    std::fs::write(&launch_root, b"fixture").unwrap();
    let sid = t.create();
    assert!(
        t.core.pty.is_alive(&sid),
        "optional status hook setup must not prevent the terminal from starting"
    );
    assert!(!t.argv().iter().any(|arg| arg == "--settings"));
    assert_eq!(std::fs::read(&launch_root).unwrap(), b"fixture");
    assert_eq!(
        std::fs::read(t.dir.path().join("provider/settings.json")).unwrap(),
        StatusTerminal::SENTINEL
    );
}
