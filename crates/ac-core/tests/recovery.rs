use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ac_core::{
    agents::event::{AgentEvent, PermissionDecision},
    events::{CoreEvent, RecordingSink},
    model::*,
    power::{KeepAwakeGuard, PowerBackend},
    sessions::runtime::SessionRuntime,
    Core, CoreError, Result,
};

#[derive(Default)]
struct FakeRuntime {
    running: Mutex<HashSet<String>>,
    stopped: Mutex<Vec<String>>,
    fail: Option<String>,
    started: Mutex<Vec<String>>,
}

impl FakeRuntime {
    fn running(ids: &[&str], fail: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            running: Mutex::new(ids.iter().map(|id| (*id).into()).collect()),
            fail: fail.map(str::to_owned),
            ..Default::default()
        })
    }
    fn stopped(&self) -> Vec<String> {
        self.stopped.lock().unwrap().clone()
    }
}

impl SessionRuntime for FakeRuntime {
    fn start(&self, session: &Session) -> Result<()> {
        self.started.lock().unwrap().push(session.id.clone());
        Ok(())
    }
    fn stop(&self, id: &str) -> Result<()> {
        self.stopped.lock().unwrap().push(id.into());
        self.running.lock().unwrap().remove(id);
        if self.fail.as_deref() == Some(id) {
            return Err(CoreError::Process("stop failed".into()));
        }
        Ok(())
    }
    fn is_running(&self, id: &str) -> bool {
        self.running.lock().unwrap().contains(id)
    }
}

fn core_with_runtime(
    rt: Arc<FakeRuntime>,
) -> (ac_core::testing::TestDir, Core, Arc<RecordingSink>) {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), rt).unwrap();
    core.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/p','folder','blue','now');").unwrap();
    (dir, core, sink)
}

fn insert(core: &Core, id: &str, mode: &str, state: &str) {
    core.db.conn().execute(
        "INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'p','local',?1,?1,'claude',?2,?3,'now','now')",
        [id, mode, state],
    ).unwrap();
}

fn permission_request(id: &str) -> AgentEvent {
    AgentEvent::PermissionRequested {
        request_id: id.into(),
        tool: "Write".into(),
        input: serde_json::json!({}),
        reason: None,
        deadline: "2026-11-24T00:00:00Z".into(),
        choices: None,
    }
}

// S-CH-14
#[test]
fn restart_closes_open_permission_and_question() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    insert(&core, "chat", "chat", "needs_permission");
    insert(&core, "worker", "chat", "needs_permission");
    core.db
        .conn()
        .execute("UPDATE sessions SET team_role='lead' WHERE id='chat'", [])
        .unwrap();
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET team_role='worker', team_lead_id='chat' WHERE id='worker'",
            [],
        )
        .unwrap();
    for id in ["chat", "worker"] {
        for event in [
            permission_request("already-answered"),
            AgentEvent::PermissionResolved {
                request_id: "already-answered".into(),
                decision: PermissionDecision::Allow,
                auto: false,
                app_closed: false,
            },
            permission_request("shared"),
            AgentEvent::QuestionAsked {
                request_id: "shared".into(),
                questions: vec![],
                deadline: "2026-11-24T00:00:00Z".into(),
            },
        ] {
            core.sessions.append_event(id, event).unwrap();
        }
    }
    drop(core);

    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), rt.clone()).unwrap();
    for (id, notice) in [
        ("chat", "notice.turn_interrupted_app_closed"),
        ("worker", "notice.team_app_closed"),
    ] {
        assert_eq!(core.sessions.get(id).unwrap().state, SessionState::Sleeping);
        let rows = core.sessions.transcript_tail(id, 100).unwrap();
        assert_eq!(
            rows.len(),
            7,
            "{id} should get two resolutions and one notice"
        );
        let appended: Vec<_> = rows[4..]
            .iter()
            .map(|row| serde_json::to_value(&row.event).unwrap())
            .collect();
        assert_eq!(
            appended,
            [
                serde_json::json!({"type":"permission_resolved","request_id":"shared","decision":{"type":"deny","reason":null},"auto":true,"app_closed":true}),
                serde_json::json!({"type":"question_resolved","request_id":"shared","answers":null,"auto":true,"app_closed":true}),
                serde_json::json!({"type":"notice","text":notice}),
            ]
        );
        let emitted: Vec<_> = sink
            .events()
            .into_iter()
            .filter_map(|event| match event {
                CoreEvent::TranscriptAppended { session_id, item } if session_id == id => {
                    Some(item)
                }
                _ => None,
            })
            .collect();
        assert_eq!(emitted, rows[4..]);
    }
    assert!(rt.started.lock().unwrap().is_empty());
}

// S-CH-14
#[test]
fn restart_appends_interrupted_notice_once() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    insert(&core, "working", "chat", "working");
    insert(&core, "starting", "chat", "starting");
    drop(core);
    for _ in 0..2 {
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), rt.clone()).unwrap();
        let rows = core.sessions.transcript_tail("working", 100).unwrap();
        assert!(
            matches!(rows.as_slice(), [TranscriptItem { seq: 1, event: AgentEvent::Notice { text }, .. }]
            if text == "notice.turn_interrupted_app_closed"),
            "working should have exactly one interruption notice"
        );
        // a session still starting had no turn to cut
        assert_eq!(
            core.sessions.get("starting").unwrap().state,
            SessionState::Sleeping
        );
        assert!(core
            .sessions
            .transcript_tail("starting", 100)
            .unwrap()
            .is_empty());
    }
}

// S-CH-14
#[test]
fn failed_notice_is_not_resumed() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"auto_resume_on_restart":true}}))
                .unwrap(),
        )
        .unwrap();
    for id in ["ok", "broken"] {
        insert(&core, id, "chat", "working");
        core.sessions
            .append_event(id, permission_request("open"))
            .unwrap();
        // only a working session is resumed; the request moved it to needs_permission
        core.db
            .conn()
            .execute("UPDATE sessions SET state='working' WHERE id=?1", [id])
            .unwrap();
    }
    // Reject the notice after the resolution was written for "broken".
    core.db.conn().execute_batch("CREATE TRIGGER reject_notice BEFORE UPDATE OF last_seq ON sessions WHEN NEW.id='broken' AND NEW.last_seq=3 BEGIN SELECT RAISE(ABORT,'reject notice'); END;").unwrap();
    drop(core);

    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), rt.clone()).unwrap();
    assert_eq!(*rt.started.lock().unwrap(), ["ok"]);
    assert_eq!(core.sessions.transcript_tail("ok", 100).unwrap().len(), 3);
    let broken = core.sessions.transcript_tail("broken", 100).unwrap();
    assert_eq!(broken.len(), 1, "the savepoint undoes the resolution too");
    assert_eq!(
        core.sessions.get("broken").unwrap().state,
        SessionState::Sleeping
    );
    assert!(!sink.events().iter().any(|event| matches!(event, CoreEvent::TranscriptAppended { session_id, .. } if session_id == "broken")));
}

// S-CH-14
#[test]
fn notice_precedes_auto_resume() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"auto_resume_on_restart":true}}))
                .unwrap(),
        )
        .unwrap();
    insert(&core, "chat", "chat", "working");
    drop(core);

    let sink = RecordingSink::new();
    let _core = Core::open_with_runtime(dir.path(), sink.clone(), rt.clone()).unwrap();
    assert_eq!(*rt.started.lock().unwrap(), ["chat"]);
    let events = sink.events();
    let notice = events.iter().position(|event| matches!(event,
        CoreEvent::TranscriptAppended { session_id, item: TranscriptItem { event: AgentEvent::Notice { text }, .. } }
        if session_id == "chat" && text == "notice.turn_interrupted_app_closed"));
    let resumed = events.iter().position(|event| {
        matches!(event,
        CoreEvent::SessionChanged(s) if s.id == "chat" && s.state == SessionState::Starting)
    });
    assert!(
        matches!((notice, resumed), (Some(notice), Some(resumed)) if notice < resumed),
        "interruption notice should be emitted before auto-resume"
    );
}

// S-CH-14
#[test]
fn sleeping_session_gets_no_notice() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    for (id, state) in [("asleep", "sleeping"), ("active", "working")] {
        insert(&core, id, "chat", state);
        core.sessions
            .append_event(id, permission_request("open"))
            .unwrap();
    }
    drop(core);

    let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), rt).unwrap();
    let rows = core.sessions.transcript_tail("asleep", 100).unwrap();
    assert_eq!(rows.len(), 1, "recovery leaves sleeping sessions untouched");
    assert_eq!(rows[0].event, permission_request("open"));
    let active = core.sessions.transcript_tail("active", 100).unwrap();
    assert_eq!(
        active.len(),
        3,
        "the active control should get a closure and a notice"
    );
}

// S-TEAM-10
#[test]
fn workers_not_resumed_after_restart_get_notice() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _) = core_with_runtime(rt.clone());
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"auto_resume_on_restart":true}}))
                .unwrap(),
        )
        .unwrap();
    insert(&core, "lead", "chat", "working");
    core.db
        .conn()
        .execute("UPDATE sessions SET team_role='lead' WHERE id='lead'", [])
        .unwrap();
    for (mode, states) in [
        (
            "chat",
            vec![
                "working",
                "needs_permission",
                "starting",
                "sleeping",
                "done",
            ],
        ),
        ("terminal", vec!["working", "waiting_input"]),
    ] {
        for state in states {
            let id = format!("{mode}-{state}");
            insert(&core, &id, mode, state);
            core.db
                .conn()
                .execute(
                    "UPDATE sessions SET team_role='worker', team_lead_id='lead' WHERE id=?1",
                    [&id],
                )
                .unwrap();
            core.sessions
                .append_event(
                    &id,
                    AgentEvent::Notice {
                        text: "earlier".into(),
                    },
                )
                .unwrap();
        }
    }
    drop(core);
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), rt.clone()).unwrap();
    assert_eq!(*rt.started.lock().unwrap(), ["lead"]);
    for state in ["working", "needs_permission", "starting"] {
        let id = format!("chat-{state}");
        assert_eq!(
            core.sessions.get(&id).unwrap().state,
            SessionState::Sleeping
        );
        let items = core.sessions.transcript_tail(&id, 100).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].seq, 2);
        assert!(
            matches!(&items[1].event, AgentEvent::Notice { text } if text == "notice.team_app_closed")
        );
        assert!(sink.events().iter().any(|event| matches!(event, CoreEvent::TranscriptAppended { session_id, item } if session_id == &id && item == &items[1])));
    }
    for id in [
        "chat-sleeping",
        "chat-done",
        "terminal-working",
        "terminal-waiting_input",
    ] {
        assert_eq!(core.sessions.transcript_tail(id, 100).unwrap().len(), 1);
    }
    assert!(core
        .sessions
        .recover_after_restart()
        .unwrap()
        .iter()
        .all(|session| session.id == "lead"));
    assert_eq!(
        core.sessions
            .transcript_tail("chat-working", 100)
            .unwrap()
            .len(),
        2
    );
}

// S-NT-2
#[test]
fn recover_marks_running_chat_sessions_sleeping() {
    let (_dir, core, sink) = core_with_runtime(FakeRuntime::running(&[], None));
    for (id, mode, state) in [
        ("chat_working", "chat", "working"),
        ("chat_perm", "chat", "needs_permission"),
        ("chat_waiting", "chat", "waiting_input"),
        ("term_working", "terminal", "working"),
        ("chat_done", "chat", "done"),
    ] {
        insert(&core, id, mode, state);
    }
    let changed = core.sessions.recover_after_restart().unwrap();
    for (id, state) in [
        ("chat_working", SessionState::Sleeping),
        ("chat_perm", SessionState::Sleeping),
        ("chat_waiting", SessionState::WaitingInput),
        ("term_working", SessionState::Exited),
        ("chat_done", SessionState::Done),
    ] {
        assert_eq!(core.sessions.get(id).unwrap().state, state);
    }
    assert_eq!(changed.len(), 3);
    assert_eq!(
        sink.events()
            .iter()
            .filter(|e| matches!(e, CoreEvent::SessionChanged(_)))
            .count(),
        3
    );
    assert!(core.sessions.recover_after_restart().unwrap().is_empty());
}

// S-TEAM-10
#[test]
fn worker_recovery_notice_and_state_roll_back_together() {
    let (_dir, core, sink) = core_with_runtime(FakeRuntime::running(&[], None));
    insert(&core, "lead", "chat", "sleeping");
    for id in ["worker-1", "worker-2"] {
        insert(&core, id, "chat", "working");
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET team_role='worker', team_lead_id='lead' WHERE id=?1",
                [id],
            )
            .unwrap();
    }
    core.db.conn().execute_batch("CREATE TRIGGER reject_recovery_state BEFORE UPDATE OF state ON sessions WHEN NEW.id='worker-2' BEGIN SELECT RAISE(ABORT,'reject state'); END;").unwrap();
    let before = sink.events().len();
    assert!(core.sessions.recover_after_restart().is_err());
    for id in ["worker-1", "worker-2"] {
        assert_eq!(core.sessions.get(id).unwrap().state, SessionState::Working);
        assert!(core.sessions.transcript_tail(id, 100).unwrap().is_empty());
    }
    assert_eq!(sink.events().len(), before);
}

// S-TEAM-10
#[test]
fn worker_recovery_notice_failure_does_not_prevent_open() {
    let (dir, core, _sink) = core_with_runtime(FakeRuntime::running(&[], None));
    insert(&core, "lead", "chat", "sleeping");
    core.db
        .conn()
        .execute("UPDATE sessions SET team_role='lead' WHERE id='lead'", [])
        .unwrap();
    for id in ["worker-1", "worker-2"] {
        insert(&core, id, "chat", "working");
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET team_role='worker', team_lead_id='lead' WHERE id=?1",
                [id],
            )
            .unwrap();
    }
    // Fail after the transcript INSERT, proving that the savepoint undoes partial appends.
    core.db.conn().execute_batch("CREATE TRIGGER reject_recovery_notice BEFORE UPDATE OF last_seq ON sessions WHEN NEW.id='worker-2' BEGIN SELECT RAISE(ABORT,'reject notice'); END;").unwrap();
    drop(core);
    let sink = RecordingSink::new();
    let rt = FakeRuntime::running(&[], None);
    let core = Core::open_with_runtime(dir.path(), sink.clone(), rt.clone()).unwrap();
    for id in ["worker-1", "worker-2"] {
        assert_eq!(core.sessions.get(id).unwrap().state, SessionState::Sleeping);
        assert!(sink.events().iter().any(|event| matches!(event, CoreEvent::SessionChanged(s) if s.id == id && s.state == SessionState::Sleeping)));
    }
    assert_eq!(
        core.sessions
            .transcript_tail("worker-1", 100)
            .unwrap()
            .len(),
        1
    );
    assert!(core
        .sessions
        .transcript_tail("worker-2", 100)
        .unwrap()
        .is_empty());
    let last_seq: i64 = core
        .db
        .conn()
        .query_row(
            "SELECT last_seq FROM sessions WHERE id='worker-2'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(last_seq, 0);
    assert!(!sink.events().iter().any(|event| matches!(event, CoreEvent::TranscriptAppended { session_id, .. } if session_id == "worker-2")));
    assert!(rt.started.lock().unwrap().is_empty());
    assert!(core.sessions.recover_after_restart().unwrap().is_empty());
}

#[test]
fn open_recovers_every_state_without_starting_processes() {
    let rt = FakeRuntime::running(&[], None);
    let (dir, core, _sink) = core_with_runtime(rt.clone());
    let states = [
        "starting",
        "working",
        "needs_permission",
        "waiting_input",
        "error",
        "done",
        "sleeping",
        "exited",
    ];
    for mode in ["chat", "terminal"] {
        for state in states {
            insert(&core, &format!("{mode}-{state}"), mode, state);
        }
    }
    core.sessions
        .set_agent_ref("chat-working", "resume-me")
        .unwrap();
    core.queue.push("chat-working", "queued", &[]).unwrap();
    drop(core);
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    for mode in ["chat", "terminal"] {
        for state in states {
            let expected = if ["starting", "working", "needs_permission"].contains(&state) {
                if mode == "chat" {
                    "sleeping"
                } else {
                    "exited"
                }
            } else if mode == "terminal" && state == "waiting_input" {
                "exited"
            } else {
                state
            };
            let s = core.sessions.get(&format!("{mode}-{state}")).unwrap();
            assert_eq!(serde_json::to_value(s.state).unwrap(), expected);
        }
    }
    assert_eq!(
        sink.events()
            .iter()
            .filter(|e| matches!(e, CoreEvent::SessionChanged(_)))
            .count(),
        7
    );
    assert_eq!(
        core.sessions.agent_ref("chat-working").unwrap().as_deref(),
        Some("resume-me")
    );
    assert_eq!(core.queue.list("chat-working").unwrap().len(), 1);
    assert!(rt.stopped().is_empty());
}

#[test]
fn recovery_is_one_transaction() {
    let (_dir, core, sink) = core_with_runtime(FakeRuntime::running(&[], None));
    insert(&core, "s1", "chat", "working");
    insert(&core, "s2", "chat", "working");
    core.db.conn().execute_batch("CREATE TRIGGER fail_recover BEFORE UPDATE ON sessions WHEN OLD.id = 's2' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    assert!(core.sessions.recover_after_restart().is_err());
    assert_eq!(
        core.sessions.get("s1").unwrap().state,
        SessionState::Working
    );
    assert_eq!(
        core.sessions.get("s2").unwrap().state,
        SessionState::Working
    );
    assert!(!sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::SessionChanged(_))));
}

#[test]
fn shutdown_stops_every_running_session() {
    let rt = FakeRuntime::running(&["s1", "s2"], None);
    let (_dir, core, _) = core_with_runtime(rt.clone());
    for id in ["s1", "s2", "s3"] {
        insert(&core, id, "chat", "waiting_input");
    }
    core.shutdown();
    core.shutdown();
    assert_eq!(rt.stopped(), ["s1", "s2"]);
}

#[test]
fn shutdown_continues_after_a_stop_error() {
    let rt = FakeRuntime::running(&["s1", "s2"], Some("s1"));
    let (_dir, core, _) = core_with_runtime(rt.clone());
    for id in ["s1", "s2"] {
        insert(&core, id, "chat", "working");
    }
    core.shutdown();
    assert_eq!(rt.stopped(), ["s1", "s2"]);
}

struct PowerLog(Arc<Mutex<Vec<bool>>>);
impl PowerBackend for PowerLog {
    fn hold(&mut self, on: bool) {
        self.0.lock().unwrap().push(on);
    }
}

#[test]
fn shutdown_releases_power_even_after_stop_error_and_poison() {
    let rt = FakeRuntime::running(&["s1"], Some("s1"));
    let (_dir, mut core, _) = core_with_runtime(rt);
    insert(&core, "s1", "chat", "working");
    let log = Arc::new(Mutex::new(Vec::new()));
    core.power = Arc::new(Mutex::new(KeepAwakeGuard::new(Box::new(PowerLog(
        log.clone(),
    )))));
    let power = core.power.clone();
    let _ = std::thread::spawn(move || {
        let mut guard = power.lock().unwrap();
        guard.set(KeepAwake::On, true);
        panic!("poison power lock");
    })
    .join();
    core.shutdown();
    core.shutdown();
    assert_eq!(*log.lock().unwrap(), [true, false]);
}

fn wait_until(condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timeout waiting for shutdown");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn shutdown_stops_chat_agents_without_answering_pending_permissions() {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    let pid = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0)
        .id;
    let log = dir.path().join("stdin.jsonl");
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/protocol/claude-stream-json-permission.jsonl")
                    .to_string_lossy()
                    .into(),
            ),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
        ],
    );
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: pid,
            name: Some("fake".into()),
            ..Default::default()
        })
        .unwrap();
    core.chat.send(&s.id, "go", vec![], false).unwrap();
    wait_until(|| {
        core.sessions
            .transcript_tail(&s.id, 100)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::PermissionRequested { .. }))
    });
    core.shutdown();
    core.shutdown();
    assert!(!core.chat.is_running(&s.id));
    assert!(!std::fs::read_to_string(&log)
        .unwrap()
        .contains("\"type\":\"control_response\""));
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        assert!(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&log)
                .is_ok(),
            "fake process still owns stdin log"
        );
    }
}

fn graceful_fixture(
    args: &[String],
    dir: &std::path::Path,
    env: &[(String, String)],
) -> ac_core::agents::process::LineProcess {
    ac_core::agents::process::LineProcess::spawn(
        std::path::Path::new(env!("CARGO_BIN_EXE_fake-agent")),
        args,
        dir,
        env,
        Box::new(|_| {}),
        Box::new(|_| {}),
    )
    .unwrap()
}

// S-AC-14
#[test]
fn an_agent_that_exits_on_end_of_input_is_not_killed() {
    let dir = ac_core::testing::temp_dir();
    let marker = dir.path().join("saved");
    let child = graceful_fixture(
        &["--eof-marker".into(), marker.to_string_lossy().into()],
        dir.path(),
        &[],
    );
    child.write_line("queued before close").unwrap();
    drop(child);
    assert_eq!(
        std::fs::read_to_string(marker).ok().as_deref(),
        Some("saved")
    );
}

// S-AC-14, S-RS-6
#[cfg(windows)]
#[test]
fn an_agent_that_ignores_end_of_input_is_killed_after_the_grace() {
    let dir = ac_core::testing::temp_dir();
    let ready = dir.path().join("ready");
    let child = graceful_fixture(
        &[],
        dir.path(),
        &[("AC_FAKE_IGNORE_EOF".into(), ready.to_string_lossy().into())],
    );
    let pid = || {
        std::fs::read_to_string(&ready)
            .ok()
            .and_then(|value| value.parse().ok())
    };
    wait_until(|| pid().is_some());
    let descendant = ac_core::testing::running_process(pid().unwrap());
    let start = Instant::now();
    child.killer().kill_tree();
    let elapsed = start.elapsed();
    eprintln!("forced end: {elapsed:?}");
    ac_core::testing::wait_for_process_exit(&descendant);
    assert!(
        (Duration::from_millis(1500)..Duration::from_millis(6500)).contains(&elapsed),
        "{elapsed:?}"
    );
}

// S-AC-14
#[cfg(windows)]
#[test]
fn quitting_with_three_agents_takes_one_grace() {
    let dir = ac_core::testing::temp_dir();
    let empty = Core::open(&dir.path().join("empty-data"), RecordingSink::new()).unwrap();
    let start = Instant::now();
    empty.shutdown();
    eprintln!("quit with zero chats: {:?}", start.elapsed());
    drop(empty);
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    let project_id = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0)
        .id;
    let mut sessions = Vec::new();
    for index in 0..3 {
        let ready = dir.path().join(format!("ready-{index}"));
        core.chat.set_test_program(
            AgentKind::Claude,
            env!("CARGO_BIN_EXE_fake-agent").into(),
            vec![("AC_FAKE_IGNORE_EOF".into(), ready.to_string_lossy().into())],
        );
        sessions.push(
            core.sessions
                .create(CreateSessionInput {
                    project_id: project_id.clone(),
                    ..Default::default()
                })
                .unwrap(),
        );
        wait_until(|| ready.exists());
    }
    let start = Instant::now();
    core.shutdown();
    let elapsed = start.elapsed();
    eprintln!("quit with three chats: {elapsed:?}");
    assert!(sessions.iter().all(|s| !core.chat.is_running(&s.id)));
    assert!(
        (0..3).all(|index| dir.path().join(format!("ready-{index}.eof")).is_file()),
        "not every agent received EOF"
    );
    assert!(
        (Duration::from_millis(1500)..Duration::from_millis(4200)).contains(&elapsed),
        "{elapsed:?}"
    );
}

// S-AC-14
#[test]
fn the_login_check_lets_codex_finish() {
    let dir = ac_core::testing::temp_dir();
    std::fs::write(dir.path().join("fake-account"), "").unwrap();
    let start = Instant::now();
    let status = ac_core::auth::check(
        Provider::Codex,
        dir.path().to_str(),
        Some(env!("CARGO_BIN_EXE_fake-agent")),
    );
    eprintln!("login check: {:?}", start.elapsed());
    assert_eq!(status.state, ac_core::auth::AuthState::LoggedOut);
    wait_until(|| dir.path().join("saved").is_file());
}

#[cfg(windows)]
#[test]
fn shutdown_kills_terminal_and_chat_shell_ptys() {
    use ac_core::pty::{PtyHooks, PtySpec};
    let (_dir, core, _) = core_with_runtime(FakeRuntime::running(&[], None));
    for key in ["terminal", "chat:shell"] {
        core.pty
            .open(
                key,
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: std::env::temp_dir(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .unwrap();
        assert!(core.pty.is_alive(key));
    }
    core.shutdown();
    wait_until(|| !core.pty.is_alive("terminal") && !core.pty.is_alive("chat:shell"));
    core.shutdown();
}

#[test]
fn clean_shutdown_keeps_running_chat_recoverable_as_sleeping() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(&dir.path().join("data"), sink.clone()).unwrap();
    let pid = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0)
        .id;
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol/claude-stream-json-permission.jsonl")
                .to_string_lossy()
                .into(),
        )],
    );
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: pid,
            name: Some("fake".into()),
            ..Default::default()
        })
        .unwrap();
    core.chat.send(&s.id, "go", vec![], false).unwrap();
    wait_until(|| core.sessions.get(&s.id).unwrap().state == SessionState::NeedsPermission);
    core.shutdown();
    wait_until(|| {
        core.sessions
            .transcript_tail(&s.id, 100)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::Exited { .. }))
    });
    // The exit callback must not turn a cleanly stopped chat into Error.
    let state = core.sessions.get(&s.id).unwrap().state;
    assert!(
        matches!(
            state,
            SessionState::Working | SessionState::NeedsPermission | SessionState::Sleeping
        ),
        "state after shutdown: {state:?}"
    );
    drop(core);
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    assert_eq!(
        core.sessions.get(&s.id).unwrap().state,
        SessionState::Sleeping
    );
}

// S-SE-5
#[test]
fn g2_recovery_wakes_only_chats_that_were_working() {
    let rt = FakeRuntime::running(&[], None);
    let (_dir, core, _) = core_with_runtime(rt.clone());
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"auto_resume_on_restart":true}}))
                .unwrap(),
        )
        .unwrap();
    for (id, mode, state) in [
        ("working", "chat", "working"),
        ("permission", "chat", "needs_permission"),
        ("starting", "chat", "starting"),
        ("sleeping", "chat", "sleeping"),
        ("waiting", "chat", "waiting_input"),
        ("terminal", "terminal", "working"),
    ] {
        insert(&core, id, mode, state);
    }
    core.sessions.recover_after_restart().unwrap();
    assert_eq!(*rt.started.lock().unwrap(), ["working"]);
    assert_eq!(
        core.sessions.get("working").unwrap().state,
        SessionState::Starting
    );
    assert_eq!(
        core.sessions.get("permission").unwrap().state,
        SessionState::Sleeping
    );
    assert!(core
        .sessions
        .recover_after_restart()
        .unwrap()
        .iter()
        .all(|s| s.id != "working" || s.state == SessionState::Sleeping));
    assert_eq!(*rt.started.lock().unwrap(), ["working"]);
}

// S-SE-5
#[test]
fn g2_idle_tick_checks_clock_state_pending_asks_and_disabled_setting() {
    let rt = FakeRuntime::running(&[], None);
    let (_dir, core, _) = core_with_runtime(rt.clone());
    let now = chrono::DateTime::parse_from_rfc3339("2026-11-17T12:00:00Z")
        .unwrap()
        .to_utc();
    for (id, mode, state, at) in [
        ("idle", "chat", "waiting_input", "2026-11-17T11:55:00Z"),
        ("recent", "chat", "waiting_input", "2026-11-17T11:55:01Z"),
        ("working", "chat", "working", "2026-11-17T11:00:00Z"),
        ("starting", "chat", "starting", "2026-11-17T11:00:00Z"),
        (
            "permission",
            "chat",
            "needs_permission",
            "2026-11-17T11:00:00Z",
        ),
        (
            "terminal",
            "terminal",
            "waiting_input",
            "2026-11-17T11:00:00Z",
        ),
        ("sleeping", "chat", "sleeping", "2026-11-17T11:00:00Z"),
        (
            "pending-question",
            "chat",
            "waiting_input",
            "2026-11-17T11:00:00Z",
        ),
        (
            "pending-permission",
            "chat",
            "waiting_input",
            "2026-11-17T11:00:00Z",
        ),
        ("resolved", "chat", "waiting_input", "2026-11-17T11:00:00Z"),
    ] {
        insert(&core, id, mode, state);
        if id.starts_with("pending") || id == "resolved" {
            let event = if id == "pending-permission" {
                serde_json::json!({"type":"permission_requested","request_id":"ask","tool":"Bash","input":{},"reason":null,"choices":null,"deadline":"later"})
            } else {
                serde_json::json!({"type":"question_asked","request_id":"ask","questions":[],"deadline":"later"})
            };
            core.sessions
                .append_event(id, serde_json::from_value(event).unwrap())
                .unwrap();
            if id == "resolved" {
                core.sessions
                    .append_event(
                        id,
                        AgentEvent::QuestionResolved {
                            request_id: "ask".into(),
                            answers: None,
                            auto: false,
                            app_closed: false,
                        },
                    )
                    .unwrap();
            }
        }
        // The rows keep the state they were given: a request now moves a waiting session to NeedsPermission and its
        // answer to Working (S-GL-7), and this test is about what the tick reads, open requests included.
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET updated_at=?2, state=?3 WHERE id=?1",
                [id, at, state],
            )
            .unwrap();
    }
    assert!(core.sessions.tick(now).unwrap().is_empty());
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"idle_sleep_minutes":5}}))
                .unwrap(),
        )
        .unwrap();
    let slept = core.sessions.tick(now).unwrap();
    assert_eq!(
        slept.into_iter().collect::<HashSet<_>>(),
        HashSet::from([
            "idle".to_string(),
            "resolved".to_string(),
            "starting".to_string()
        ])
    );
    assert_eq!(
        rt.stopped().into_iter().collect::<HashSet<_>>(),
        HashSet::from([
            "idle".to_string(),
            "resolved".to_string(),
            "starting".to_string()
        ])
    );
    assert!(core.sessions.tick(now).unwrap().is_empty());
    for id in [
        "recent",
        "working",
        "permission",
        "terminal",
        "pending-question",
        "pending-permission",
    ] {
        assert_ne!(
            core.sessions.get(id).unwrap().state,
            SessionState::Sleeping,
            "{id}"
        );
    }
}
