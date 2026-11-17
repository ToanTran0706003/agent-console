use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Session, SessionMode, SessionState,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::sessions::runtime_chat::ChatRuntime;
use ac_core::sessions::state::StateInput;
use ac_core::testing::TestRepo;
use ac_core::{Core, Result};
use serde_json::Value;

struct TestCore {
    core: Core,
    sink: Arc<RecordingSink>,
    session: Session,
    log: PathBuf,
    args: PathBuf,
    _data: tempfile::TempDir,
    _repo: TestRepo,
}

fn rt(fixture: &str, extra_env: Vec<(String, String)>) -> TestCore {
    let data = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let log = data.path().join("stdin.jsonl");
    let args = data.path().join("args.json");
    let mut env = vec![
        (
            "AC_FAKE_FIXTURE".into(),
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol")
                .join(fixture)
                .to_string_lossy()
                .into_owned(),
        ),
        ("AC_FAKE_LOG".into(), log.to_string_lossy().into_owned()),
        (
            "AC_FAKE_ARGS_LOG".into(),
            args.to_string_lossy().into_owned(),
        ),
    ];
    env.extend(extra_env);
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        env,
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    TestCore {
        core,
        sink,
        session,
        log,
        args,
        _data: data,
        _repo: repo,
    }
}

async fn wait_until(condition: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for chat runtime");
}

async fn wait_state(core: &Core, id: &str, state: SessionState) {
    wait_until(|| core.sessions.get(id).unwrap().state == state).await;
}

fn transcript_kinds(core: &Core, id: &str) -> Vec<String> {
    core.sessions
        .open(id)
        .unwrap()
        .into_iter()
        .map(|item| {
            serde_json::to_value(item.event).unwrap()["type"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

// M4-T05's permitted handle hook. Inherent send/answer_permission methods from
// M4-T06/T07 take precedence over these test-local adapters once implemented.
trait FutureChatApi {
    fn send(&self, id: &str, text: &str, attachments: Vec<String>, steer: bool) -> Result<()>;
    fn answer_permission(
        &self,
        id: &str,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<()>;
}

impl FutureChatApi for ChatRuntime {
    fn send(&self, id: &str, text: &str, attachments: Vec<String>, steer: bool) -> Result<()> {
        self.with_test_handle(id, |sessions, handle| {
            sessions.append_event(
                id,
                AgentEvent::UserMessage {
                    text: text.into(),
                    attachments: attachments.clone(),
                    steered: steer,
                },
            )?;
            if steer {
                handle.steer(text, &attachments)?;
            } else {
                handle.send(text, &attachments)?;
            }
            sessions.set_state_input(id, StateInput::UserSent)?;
            Ok(())
        })
    }

    fn answer_permission(
        &self,
        id: &str,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<()> {
        self.with_test_handle(id, |_, handle| {
            handle.answer_permission(request_id, &decision)
        })
    }
}

#[tokio::test]
async fn core_drops_inside_tokio_test() {
    let data = tempfile::tempdir().unwrap();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    assert_eq!(core.rt.as_ref().unwrap().metrics().num_workers(), 2);
    let sessions = Arc::downgrade(&core.sessions);
    let chat = Arc::downgrade(&core.chat);
    drop(core);
    assert!(sessions.upgrade().is_none());
    assert!(chat.upgrade().is_none());
}

#[tokio::test]
async fn start_without_send_stays_starting() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    wait_until(|| std::fs::read_to_string(&t.log).is_ok_and(|log| log.contains("initialize")))
        .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(t.core.chat.is_running(&t.session.id));
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Starting
    );
    assert!(t.core.sessions.open(&t.session.id).unwrap().is_empty());
    assert_eq!(t.core.sessions.agent_ref(&t.session.id).unwrap(), None);
    t.core.chat.stop(&t.session.id).unwrap();
    wait_state(&t.core, &t.session.id, SessionState::Error).await;
}

#[tokio::test]
async fn spawn_missing_program_sets_error() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    t.core.chat.sleep(&t.session.id).unwrap();
    wait_until(|| transcript_kinds(&t.core, &t.session.id).contains(&"exited".into())).await;
    t.core
        .chat
        .set_test_program(AgentKind::Claude, PathBuf::from("C:/nope.exe"), vec![]);
    assert!(t.core.chat.wake(&t.session.id).is_err());
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Error
    );
    assert!(!t.core.chat.is_running(&t.session.id));
    assert!(
        matches!(t.core.sessions.open(&t.session.id).unwrap().last().unwrap().event,
        AgentEvent::Error { ref message } if message == "notice.cli_missing")
    );

    // create() dispatches through RuntimeRouter too; it must not append a second,
    // untranslated spawn error after ChatRuntime has reported notice.cli_missing.
    let s = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.session.project_id.clone(),
            name: Some("missing".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(s.state, SessionState::Error);
    let items = t.core.sessions.open(&s.id).unwrap();
    assert_eq!(items.len(), 1);
    assert!(
        matches!(&items[0].event, AgentEvent::Error { message } if message == "notice.cli_missing")
    );
}

#[tokio::test]
async fn sleep_then_wake_resumes_with_agent_ref() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    t.core
        .chat
        .send(&t.session.id, "hi", vec![], false)
        .unwrap();
    wait_until(|| t.core.sessions.agent_ref(&t.session.id).unwrap().is_some()).await;
    assert_eq!(
        t.core.sessions.agent_ref(&t.session.id).unwrap().as_deref(),
        Some("71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b")
    );
    let first: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(&t.args).unwrap()).unwrap();
    assert!(!first.iter().any(|arg| arg == "--resume"));
    assert_eq!(
        t.core.chat.sleep(&t.session.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!t.core.chat.is_running(&t.session.id));
    // Wake immediately: a late exit from the old process must not end this run.
    assert_eq!(
        t.core.chat.wake(&t.session.id).unwrap().state,
        SessionState::Starting
    );
    wait_until(|| {
        std::fs::read_to_string(&t.args)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .is_some_and(|args| {
                args.windows(2)
                    .any(|pair| pair == ["--resume", "71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b"])
            })
    })
    .await;
    wait_until(|| {
        std::fs::read_to_string(&t.log).is_ok_and(|log| {
            log.lines()
                .filter(|line| line.contains("initialize"))
                .count()
                == 2
        })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(t.core.chat.is_running(&t.session.id));
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Starting
    );
    t.core.chat.sleep(&t.session.id).unwrap();
    wait_until(|| {
        transcript_kinds(&t.core, &t.session.id)
            .iter()
            .filter(|k| *k == "exited")
            .count()
            == 2
    })
    .await;
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Sleeping
    );
}

#[tokio::test]
async fn process_crash_sets_error_and_keeps_queue() {
    let t = rt(
        "claude-stream-json-permission.jsonl",
        vec![("AC_FAKE_CRASH_AFTER".into(), "2".into())],
    );
    let queued = t
        .core
        .queue
        .push(&t.session.id, "later", &["C:/work/a.md".into()])
        .unwrap();
    t.core
        .chat
        .send(&t.session.id, "hi", vec![], false)
        .unwrap();
    wait_state(&t.core, &t.session.id, SessionState::Error).await;
    wait_until(|| !t.core.chat.is_running(&t.session.id)).await;
    assert!(matches!(
        t.core
            .sessions
            .open(&t.session.id)
            .unwrap()
            .last()
            .unwrap()
            .event,
        AgentEvent::Exited { code: Some(3) }
    ));
    assert_eq!(t.core.queue.list(&t.session.id).unwrap(), [queued]);
}

#[tokio::test]
async fn streamed_turn_routes_deltas_without_persisting_usage() {
    let t = rt("claude-image.jsonl", vec![]);
    t.core
        .chat
        .send(
            &t.session.id,
            "What colour is this image? One word.",
            vec![],
            false,
        )
        .unwrap();
    wait_state(&t.core, &t.session.id, SessionState::Error).await;
    assert_eq!(
        transcript_kinds(&t.core, &t.session.id),
        [
            "user_message",
            "session_started",
            "thinking",
            "assistant_text",
            "turn_completed",
            "exited"
        ]
    );
    let events = t.sink.events();
    let delta = events.iter().find(|event| matches!(event, CoreEvent::AssistantDelta { session_id, delta, .. } if session_id == &t.session.id && delta == "Red")).unwrap();
    assert_eq!(delta.name(), "assistant-delta");
    assert_eq!(delta.payload()["session_id"], t.session.id);
    assert_eq!(delta.payload()["delta"], "Red");
    assert!(events.iter().any(|event| matches!(event, CoreEvent::SessionChanged(s) if s.id == t.session.id && s.state == SessionState::WaitingInput)));
    assert!(events.iter().any(|event| matches!(event, CoreEvent::TranscriptAppended { session_id, .. } if session_id == &t.session.id)));
}

#[tokio::test]
#[ignore = "enabled in M4-T07"]
async fn first_turn_persists_transcript_and_states() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    let id = &t.session.id;
    assert_eq!(
        t.core.sessions.get(id).unwrap().state,
        SessionState::Starting
    );
    t.core.chat.send(id, "Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", vec![], false).unwrap();
    wait_state(&t.core, id, SessionState::NeedsPermission).await;
    let request_id = t
        .core
        .sessions
        .open(id)
        .unwrap()
        .iter()
        .rev()
        .find_map(|item| match &item.event {
            AgentEvent::PermissionRequested { request_id, .. } => Some(request_id.clone()),
            _ => None,
        })
        .unwrap();
    t.core
        .chat
        .answer_permission(id, &request_id, PermissionDecision::Allow)
        .unwrap();
    // The fake exits after its fixture: inspect the transition history rather
    // than relying on polling catching WaitingInput before Exited.
    wait_until(|| t.sink.events().iter().any(|event| matches!(event, CoreEvent::SessionChanged(s) if &s.id == id && s.state == SessionState::WaitingInput))).await;
    assert_eq!(
        t.core.sessions.agent_ref(id).unwrap().as_deref(),
        Some("71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b")
    );
    let kinds: Vec<_> = transcript_kinds(&t.core, id)
        .into_iter()
        .filter(|kind| kind != "exited")
        .collect();
    assert_eq!(
        kinds,
        [
            "user_message",
            "session_started",
            "tool_started",
            "permission_requested",
            "permission_resolved",
            "tool_finished",
            "thinking",
            "assistant_text",
            "turn_completed"
        ]
    );
    assert!(t
        .sink
        .events()
        .iter()
        .any(|event| matches!(event, CoreEvent::TranscriptAppended { .. })));
    assert!(!transcript_kinds(&t.core, id).contains(&"rate_limit".into()));
    let _: Vec<Value> = std::fs::read_to_string(&t.log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
}

#[tokio::test]
#[ignore = "enabled in M4-T07 (permission forwarding)"]
async fn codex_session_runs_through_chat_runtime() {
    let data = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    core.chat.set_test_program(
        AgentKind::Codex,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol/codex-app-server-turn.jsonl")
                .to_string_lossy()
                .into_owned(),
        )],
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            agent: AgentKind::Codex,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    let id = &session.id;
    wait_until(|| core.sessions.agent_ref(id).unwrap().is_some()).await;
    assert_eq!(
        core.sessions.agent_ref(id).unwrap().as_deref(),
        Some("01a1e4aa-a550-7443-916f-f463151a6e61")
    );
    core.chat
        .send(
            id,
            "Create a file named hello2.txt containing the word hi. Do nothing else.",
            vec![],
            false,
        )
        .unwrap();
    wait_state(&core, id, SessionState::NeedsPermission).await;
    let request_id = core
        .sessions
        .open(id)
        .unwrap()
        .iter()
        .rev()
        .find_map(|item| match &item.event {
            AgentEvent::PermissionRequested { request_id, .. } => Some(request_id.clone()),
            _ => None,
        })
        .unwrap();
    core.chat
        .answer_permission(id, &request_id, PermissionDecision::Allow)
        .unwrap();
    // The replayer exits at EOF; verify the WaitingInput transition in history.
    wait_until(|| sink.events().iter().any(|event| matches!(event, CoreEvent::SessionChanged(s) if &s.id == id && s.state == SessionState::WaitingInput && s.agent == AgentKind::Codex)) && transcript_kinds(&core, id).contains(&"turn_completed".into())).await;
    let kinds: Vec<_> = transcript_kinds(&core, id)
        .into_iter()
        .filter(|kind| kind != "exited")
        .collect();
    assert_eq!(
        kinds,
        [
            "session_started",
            "user_message",
            "thinking",
            "permission_requested",
            "permission_resolved",
            "file_changed",
            "turn_completed"
        ]
    );
}
