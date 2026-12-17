use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::events::{CoreEvent, EventSink, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Session, SessionMode, SessionState,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::testing::{transcript_items, TestRepo};
use ac_core::Core;
use serde_json::Value;

struct TestCore {
    core: Core,
    sink: Arc<RecordingSink>,
    session: Session,
    log: PathBuf,
    args: PathBuf,
    _data: ac_core::testing::TestDir,
    _repo: TestRepo,
}

impl Drop for TestCore {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

fn rt(fixture: &str, extra_env: Vec<(String, String)>) -> TestCore {
    let data = ac_core::testing::temp_dir();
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
    transcript_items(&core.sessions, id)
        .into_iter()
        .map(|item| {
            serde_json::to_value(item.event).unwrap()["type"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

// S-CH-12
// S-TEAM-2
#[tokio::test]
async fn claude_subagent_events_are_stored_and_broadcast_during_the_turn() {
    use serde_json::json;
    let dir = ac_core::testing::temp_dir();
    let fixture = dir.path().join("replay.jsonl");
    let raw = include_str!("../../../fixtures/protocol/claude-subagent.jsonl");
    let replay = [
        json!({"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"initialize"}}}),
        json!({"_dir":"host->cli","msg":{"type":"user"}}),
    ]
    .into_iter()
    .chain(raw.lines().map(|line| {
        json!({"_dir":"cli->host","msg":serde_json::from_str::<Value>(line).unwrap()})
    }))
    .map(|row| row.to_string())
    .collect::<Vec<_>>()
    .join("\n");
    std::fs::write(&fixture, replay).unwrap();
    let t = rt(
        "claude-subagent.jsonl",
        vec![
            ("AC_FAKE_FIXTURE".into(), fixture.to_string_lossy().into()),
            ("AC_FAKE_LOOP".into(), "1".into()),
        ],
    );
    let id = &t.session.id;
    t.core
        .chat
        .send(id, "Delegate this check", vec![], false)
        .unwrap();
    wait_state(&t.core, id, SessionState::WaitingInput).await;
    wait_until(|| {
        t.sink.events().iter().any(|e| {
            matches!(e,
                CoreEvent::SessionChanged(session)
                    if &session.id == id && session.state == SessionState::WaitingInput
            )
        })
    })
    .await;

    let kinds = transcript_kinds(&t.core, id);
    let task_kinds: Vec<_> = kinds
        .iter()
        .filter(|kind| kind.starts_with("task_"))
        .collect();
    assert_eq!(
        task_kinds,
        [
            "task_started",
            "task_progress",
            "task_step",
            "task_step",
            "task_finished"
        ]
    );
    let mut state = t.session.state;
    let mut broadcast = Vec::new();
    let mut turn_completed = false;
    for event in t.sink.events() {
        match event {
            CoreEvent::SessionChanged(session) if &session.id == id => state = session.state,
            CoreEvent::TranscriptAppended { session_id, item } if &session_id == id => {
                let event = serde_json::to_value(item.event).unwrap();
                let kind = event["type"].as_str().unwrap();
                if kind.starts_with("task_") {
                    assert!(!turn_completed);
                    assert_eq!(state, SessionState::Working);
                    broadcast.push(kind.to_owned());
                }
                if kind == "turn_completed" {
                    assert_eq!(state, SessionState::Working);
                    turn_completed = true;
                }
            }
            _ => {}
        }
    }
    assert_eq!(
        broadcast,
        task_kinds.into_iter().cloned().collect::<Vec<_>>()
    );
    assert!(turn_completed);
    assert_eq!(state, SessionState::WaitingInput);
}

#[tokio::test]
async fn core_drops_inside_tokio_test() {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    assert_eq!(core.rt.as_ref().unwrap().metrics().num_workers(), 2);
    let sessions = Arc::downgrade(&core.sessions);
    let chat = Arc::downgrade(&core.chat);
    drop(core);
    assert!(sessions.upgrade().is_none());
    assert!(chat.upgrade().is_none());
}

/// A Claude chat whose first turn runs until the test interrupts it; the agent then waits for an interrupt that never
/// comes. The Core, the repository and the session id.
fn turn_until_interrupt(data: &Path, sink: Arc<dyn EventSink>) -> (Core, TestRepo, String) {
    use serde_json::json;
    let core = Core::open(data, sink).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let interrupt = json!({"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}});
    let replay = [
        json!({"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"initialize"}}}),
        json!({"_dir":"host->cli","msg":{"type":"user"}}),
        interrupt.clone(),
        json!({"_dir":"cli->host","msg":{"type":"result","subtype":"success","is_error":false,"result":""}}),
        interrupt,
    ]
    .map(|row| row.to_string())
    .join("\n");
    let fixture = data.join("replay.jsonl");
    std::fs::write(&fixture, replay).unwrap();
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            fixture.to_string_lossy().into_owned(),
        )],
    );
    let id = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap()
        .id;
    core.chat.send(&id, "first", vec![], false).unwrap();
    (core, repo, id)
}

/// Drops the Core and removes its data folder at once: nothing of the Core may still hold it.
fn drop_and_remove(core: Core, data: &Path) {
    drop(core);
    std::fs::remove_dir_all(data).expect("the data folder is still in use after the Core dropped");
}

// A runtime worker (the queue's send at the end of a turn) may hold the chat runtime as the Core drops. The drop must
// still let go of the data folder: the runtime and its database go with the Core, not later on that worker.
#[tokio::test]
async fn core_drop_waits_for_a_chat_worker_that_holds_the_runtime() {
    let data = ac_core::testing::temp_dir();
    let (core, _repo, id) = turn_until_interrupt(data.path(), RecordingSink::new());
    assert!(matches!(
        core.chat.send(&id, "later", vec![], false).unwrap(),
        ac_core::model::SendOutcome::Queued { .. }
    ));
    let (entered, inside) = std::sync::mpsc::channel();
    core.chat.set_before_handoff(move |_| {
        let _ = entered.send(());
        std::thread::sleep(Duration::from_millis(500));
    });
    core.chat
        .with_test_handle(&id, |_, handle| handle.interrupt())
        .unwrap();
    inside
        .recv_timeout(Duration::from_secs(10))
        .expect("the queue's send did not start");
    drop_and_remove(core, data.path());
}

/// Once armed, holds the next event half a second, on the thread that emits it.
struct SlowSink(std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>);

impl EventSink for SlowSink {
    fn emit(&self, _: CoreEvent) {
        if let Some(entered) = self.0.lock().unwrap().take() {
            let _ = entered.send(());
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

// The same for an agent's callback (its reader thread routing the end of the turn) that runs as the Core drops.
#[tokio::test]
async fn core_drop_waits_for_an_agent_callback_that_holds_the_runtime() {
    let data = ac_core::testing::temp_dir();
    let sink = Arc::new(SlowSink(Default::default()));
    let (core, _repo, id) = turn_until_interrupt(data.path(), sink.clone());
    let (entered, inside) = std::sync::mpsc::channel();
    *sink.0.lock().unwrap() = Some(entered);
    core.chat
        .with_test_handle(&id, |_, handle| handle.interrupt())
        .unwrap();
    inside
        .recv_timeout(Duration::from_secs(10))
        .expect("the agent's callback did not emit");
    drop_and_remove(core, data.path());
}

// S-SB-7, S-CH-10
#[tokio::test]
async fn delete_session_forgets_commands_and_ends_the_process() {
    let dir = ac_core::testing::temp_dir();
    let fixture = init_only_fixture(dir.path());
    let t = rt(
        "claude-commands.jsonl",
        vec![("AC_FAKE_FIXTURE".into(), fixture)],
    );
    wait_until(|| !t.core.chat.commands(&t.session.id).is_empty()).await;
    t.core.sessions.delete(&t.session.id, false).unwrap();
    assert!(!t.core.chat.is_running(&t.session.id));
    assert!(
        t.core.chat.commands(&t.session.id).is_empty(),
        "deleted session retained its commands"
    );
    assert!(matches!(
        t.core.chat.send(&t.session.id, "late", vec![], false),
        Err(ac_core::CoreError::NotFound(_))
    ));
    assert!(matches!(
        t.core.chat.wake(&t.session.id),
        Err(ac_core::CoreError::NotFound(_))
    ));
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        assert!(std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&t.log)
            .is_ok());
    }
}

// S-SB-8, S-CH-10, S-NT-2
#[tokio::test]
async fn remove_project_stops_agents_emits_removals_and_keeps_worktrees() {
    let dir = ac_core::testing::temp_dir();
    let fixture = init_only_fixture(dir.path());
    let t = rt(
        "claude-commands.jsonl",
        vec![("AC_FAKE_FIXTURE".into(), fixture)],
    );
    wait_until(|| !t.core.chat.commands(&t.session.id).is_empty()).await;
    assert!(t.core.chat.is_running(&t.session.id));
    #[cfg(windows)]
    let terminal = {
        t.core
            .settings
            .set(ac_core::model::SettingsPatch {
                claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let terminal = t
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: t.session.project_id.clone(),
                name: Some("terminal".into()),
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        assert!(t.core.pty.is_alive(&terminal.id));
        terminal
    };
    let preview = t
        .core
        .project_remove_preview(&t.session.project_id)
        .unwrap();
    let removed = t
        .core
        .remove_project(&t.session.project_id, &preview.token)
        .unwrap();
    assert!(!removed.cleanup_pending);
    assert!(!t.core.chat.is_running(&t.session.id));
    assert!(t.core.chat.commands(&t.session.id).is_empty());
    assert!(matches!(
        t.core.sessions.get(&t.session.id),
        Err(ac_core::CoreError::NotFound(_))
    ));
    assert!(t
        .sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::SessionRemoved { id } if id == &t.session.id)));
    assert!(Path::new(&t.session.cwd).exists());
    #[cfg(windows)]
    {
        assert!(!t.core.pty.is_alive(&terminal.id));
        assert!(matches!(
            t.core.pty.write(&terminal.id, "late"),
            Err(ac_core::CoreError::Coded {
                code: ac_core::error::ErrorCode::PtyNotFound,
                ..
            })
        ));
        assert!(t
            .sink
            .events()
            .iter()
            .any(|e| matches!(e, CoreEvent::SessionRemoved { id } if id == &terminal.id)));
        assert!(Path::new(&terminal.cwd).exists());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        assert!(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&t.log)
                .is_ok(),
            "project removal left the agent's log open"
        );
    }
    assert!(!t.sink.events().iter().any(|event| {
        matches!(event, CoreEvent::SessionChanged(session)
            if session.project_id == t.session.project_id
                && matches!(session.state, SessionState::Error | SessionState::Exited))
    }));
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
    assert!(t
        .core
        .sessions
        .open(&t.session.id, 0)
        .unwrap()
        .items
        .is_empty());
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
        matches!(t.core.sessions.open(&t.session.id, 0).unwrap().items.last().unwrap().event,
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
    let items = t.core.sessions.open(&s.id, 0).unwrap().items;
    assert_eq!(items.len(), 1);
    assert!(
        matches!(&items[0].event, AgentEvent::Error { message } if message == "notice.cli_missing")
    );
}

// S-CH-1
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

/// (kind, run_id) of every session_started and exited in the stored transcript, in order.
fn runs(core: &Core, id: &str) -> Vec<(String, Value)> {
    transcript_items(&core.sessions, id)
        .into_iter()
        .map(|item| serde_json::to_value(item.event).unwrap())
        .filter(|v| v["type"] == "session_started" || v["type"] == "exited")
        .map(|v| (v["type"].as_str().unwrap().to_owned(), v["run_id"].clone()))
        .collect()
}

// S-CH-12
#[tokio::test]
async fn a_late_exit_of_the_old_process_names_its_own_run() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    t.core
        .chat
        .send(&t.session.id, "hi", vec![], false)
        .unwrap();
    wait_until(|| runs(&t.core, &t.session.id).len() == 1).await;
    t.core.chat.sleep(&t.session.id).unwrap();
    // Wake at once: the old process's exited may be stored after the new one started.
    t.core.chat.wake(&t.session.id).unwrap();
    t.core
        .chat
        .send(&t.session.id, "again", vec![], false)
        .unwrap();
    wait_until(|| {
        runs(&t.core, &t.session.id)
            .iter()
            .filter(|(kind, _)| kind == "session_started")
            .count()
            == 2
    })
    .await;
    t.core.chat.sleep(&t.session.id).unwrap();
    wait_until(|| runs(&t.core, &t.session.id).len() == 4).await;
    let events = runs(&t.core, &t.session.id);
    let started: Vec<&Value> = events
        .iter()
        .filter(|(kind, _)| kind == "session_started")
        .map(|(_, run)| run)
        .collect();
    let exited: Vec<&Value> = events
        .iter()
        .filter(|(kind, _)| kind == "exited")
        .map(|(_, run)| run)
        .collect();
    assert!(started.iter().all(|run| run.is_string()), "{events:?}");
    assert_ne!(started[0], started[1], "{events:?}");
    // Whatever the order, each exit names the run it ends: the first run's exit never ends the second run.
    let mut ended = exited.clone();
    ended.sort_by_key(|run| run.to_string());
    let mut runs_started = started.clone();
    runs_started.sort_by_key(|run| run.to_string());
    assert_eq!(ended, runs_started, "{events:?}");
}

/// `claude-commands.jsonl` cut down to what a fresh process does: it is sent `initialize`, answers with the commands,
/// then waits for a message (so it stays alive, like the real one). Written into `dir`; returns its path.
fn init_only_fixture(dir: &Path) -> String {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/protocol/claude-commands.jsonl");
    let rows: Vec<Value> = std::fs::read_to_string(source)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let find = |dir: &str, kind: &str| {
        rows.iter()
            .find(|row| row["_dir"] == dir && row["msg"]["type"] == kind)
            .unwrap()
            .to_string()
    };
    let path = dir.join("claude-init-only.jsonl");
    let lines = [
        find("host->cli", "control_request"),
        find("cli->host", "control_response"),
        find("host->cli", "user"),
    ];
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    path.to_string_lossy().into_owned()
}

// S-CH-10
#[tokio::test]
async fn the_commands_of_the_agent_are_announced_kept_while_it_sleeps_and_sent_again_on_wake() {
    let dir = ac_core::testing::temp_dir();
    let fixture = init_only_fixture(dir.path());
    let t = rt(
        "claude-commands.jsonl",
        vec![("AC_FAKE_FIXTURE".into(), fixture)],
    );
    let id = t.session.id.clone();
    assert!(t.core.chat.commands("no-such-session").is_empty());
    wait_until(|| !t.core.chat.commands(&id).is_empty()).await;
    let announced = || {
        t.sink
            .events()
            .iter()
            .filter(|e| matches!(e, CoreEvent::CommandsChanged { session_id, commands } if *session_id == id && commands.len() == 58))
            .count()
    };
    assert_eq!(t.core.chat.commands(&id)[0].name, "shout");
    assert_eq!(announced(), 1);

    // Sleeping ends the process, not what the session knows about its agent.
    t.core.chat.sleep(&id).unwrap();
    assert_eq!(t.core.chat.commands(&id).len(), 58);

    // The new process reports them again, and the session is told.
    t.core.chat.wake(&id).unwrap();
    wait_until(|| announced() == 2).await;
    assert_eq!(t.core.chat.commands(&id).len(), 58);
    t.core.chat.sleep(&id).unwrap();
}

// S-CH-10
#[tokio::test]
async fn compact_and_clear_reach_the_transcript_and_clear_moves_the_resume_reference() {
    let t = rt("claude-commands.jsonl", vec![]);
    let id = t.session.id.clone();
    t.core
        .chat
        .send(&id, "Reply with the single word hi.", vec![], false)
        .unwrap();
    // the recording ends with /clear: its `init` brings the id of the new conversation
    wait_state(&t.core, &id, SessionState::Error).await; // the replay ends and its process exits
    let notices: Vec<String> = transcript_items(&t.core.sessions, &id)
        .into_iter()
        .filter_map(|item| match item.event {
            AgentEvent::Notice { text } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(notices, ["notice.compacted", "notice.cleared"]);
    let new_ref = "c4afc08a-f826-45f3-abbc-101369979422";
    assert_eq!(
        t.core.sessions.agent_ref(&id).unwrap().as_deref(),
        Some(new_ref)
    );
    // a later wake resumes the conversation that is left, not the one that was cleared
    t.core.chat.wake(&id).unwrap();
    wait_until(|| {
        std::fs::read_to_string(&t.args)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .is_some_and(|args| args.windows(2).any(|pair| pair == ["--resume", new_ref]))
    })
    .await;
    t.core.chat.sleep(&id).unwrap();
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
            .open(&t.session.id, 0)
            .unwrap()
            .items
            .last()
            .unwrap()
            .event,
        AgentEvent::Exited { code: Some(3), .. }
    ));
    assert_eq!(t.core.queue.list(&t.session.id).unwrap(), [queued]);
    assert!(!std::fs::read_to_string(&t.log).unwrap().contains("later"));
}

#[test]
fn blocked_handle_does_not_block_another_session() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    let other = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.session.project_id.clone(),
            name: Some("other".into()),
            ..Default::default()
        })
        .unwrap();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let chat = t.core.chat.clone();
    let id = t.session.id.clone();
    let blocked = std::thread::spawn(move || {
        chat.with_test_handle(&id, |_, handle| {
            handle.send("first", &[])?;
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            Ok(())
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let chat = t.core.chat.clone();
    let sink = t.sink.clone();
    let first_id = t.session.id.clone();
    let second = std::thread::spawn(move || {
        chat.with_test_handle(&other.id, |_, handle| handle.send("other", &[]))
            .unwrap();
        let callbacks_ready = || {
            let events = sink.events();
            [&first_id, &other.id].iter().all(|id| events.iter().any(|ev| matches!(ev, CoreEvent::TranscriptAppended { session_id, item } if session_id == *id && matches!(item.event, AgentEvent::SessionStarted { .. }))))
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !callbacks_ready() {
            if std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::yield_now();
        }
        done_tx.send(callbacks_ready()).unwrap();
    });
    let completed = done_rx.recv_timeout(Duration::from_secs(10));
    release_tx.send(()).unwrap();
    blocked.join().unwrap().unwrap();
    second.join().unwrap();
    assert_eq!(
        completed.ok(),
        Some(true),
        "one session stalled another session's send/callback"
    );
}

// S-CH-1: sending to a CLI that never reads stdin must leave Sleep responsive.
#[tokio::test]
async fn nonreading_agent_does_not_block_send_or_sleep() {
    check_blocked_send(true).await;
}

#[tokio::test]
async fn blocked_send_is_delivered_only_after_the_writer_confirms() {
    check_blocked_send(false).await;
}

async fn check_blocked_send(sleep_while_blocked: bool) {
    let dir = ac_core::testing::temp_dir();
    let gate = dir.path().join("stdin.gate");
    let t = rt(
        "claude-steer.jsonl",
        vec![(
            "AC_FAKE_STDIN_GATE".into(),
            gate.to_string_lossy().into_owned(),
        )],
    );
    wait_until(|| gate.exists()).await;
    assert!(t.core.chat.is_running(&t.session.id));
    let chat = t.core.chat.clone();
    let id = t.session.id.clone();
    let (send_tx, send_rx) = std::sync::mpsc::channel();
    // Fill the unread pipe without timing multi-megabyte transcript serialization on a busy test host.
    let body = "x".repeat(512 * 1024);
    let worker = std::thread::spawn(move || {
        let sent = chat.send(&id, &body, vec![], false);
        send_tx.send(sent).unwrap();
    });
    let sent = send_rx.recv_timeout(Duration::from_secs(1));
    let rows = t.core.delivery_list(&t.session.id).unwrap();
    let sleep = sleep_while_blocked.then(|| {
        let chat = t.core.chat.clone();
        let id = t.session.id.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(chat.sleep(&id));
        });
        rx.recv_timeout(Duration::from_secs(5))
    });
    std::fs::write(gate.with_extension("release"), b"release").unwrap();
    worker.join().unwrap();
    let outcome = sent
        .expect("send blocked on the agent's full stdin pipe")
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].item.state,
        ac_core::model::MessageDeliveryState::Attempted
    );
    assert_eq!(
        outcome,
        ac_core::model::SendOutcome::Attempted {
            id: rows[0].item.id.clone()
        }
    );
    if let Some(slept) = sleep {
        let session = slept.expect("sleep blocked behind a stdin write").unwrap();
        assert_eq!(session.state, SessionState::Sleeping);
        assert_eq!(
            t.core.sessions.get(&t.session.id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(!t.core.chat.is_running(&t.session.id));
        return;
    }
    wait_until(|| {
        t.core
            .db
            .conn()
            .query_row(
                "SELECT state='delivered' FROM delivery WHERE id=?1",
                [&rows[0].item.id],
                |r| r.get::<_, bool>(0),
            )
            .unwrap()
    })
    .await;
    t.core.chat.sleep(&t.session.id).unwrap();
}

#[test]
fn poisoned_handle_does_not_disable_runtime() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = t
            .core
            .chat
            .with_test_handle::<()>(&t.session.id, |_, _| panic!("test poison"));
    }))
    .is_err());
    assert!(t.core.chat.is_running(&t.session.id));
    t.core
        .chat
        .with_test_handle(&t.session.id, |_, handle| handle.send("still works", &[]))
        .unwrap();
}

#[tokio::test]
async fn sleep_closes_the_agent_log() {
    let t = rt("claude-stream-json-permission.jsonl", vec![]);
    wait_until(|| std::fs::read_to_string(&t.log).is_ok_and(|s| s.contains("initialize"))).await;
    t.core.chat.sleep(&t.session.id).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        assert!(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&t.log)
                .is_ok(),
            "sleep left the fake-agent log open"
        );
    }
    assert!(!t.core.chat.is_running(&t.session.id));
}

#[tokio::test]
async fn exited_process_releases_its_handle() {
    let t = rt("claude-image.jsonl", vec![]);
    t.core
        .chat
        .send(&t.session.id, "hi", vec![], false)
        .unwrap();
    wait_state(&t.core, &t.session.id, SessionState::Error).await;
    wait_until(|| {
        t.core
            .chat
            .with_test_handle(&t.session.id, |_, _| Ok(()))
            .is_err()
    })
    .await;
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
        .open(id, 0)
        .unwrap()
        .items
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
            // M16-T02: the recorded Write succeeds, so it is reported as a file change (S-CH-13)
            "file_changed",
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
async fn codex_session_runs_through_chat_runtime() {
    let data = ac_core::testing::temp_dir();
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
        .open(id, 0)
        .unwrap()
        .items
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
            "context_usage",
            "context_usage",
            "turn_completed"
        ]
    );
}
