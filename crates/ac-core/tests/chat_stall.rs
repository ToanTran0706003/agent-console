//! M21-T05a: Stop answers at once and ends a turn that does not end (S-RS-6); a send reaches the agent at most once per
//! client id (S-RS-13). M21-T05b: a working session whose agent says nothing is marked stalled (S-RS-7). Fake agent only:
//! `AC_FAKE_HANG_AFTER=n` makes it stop writing and reading after n printed lines.
#![cfg(windows)]

use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, SendOutcome, Session, SessionMode,
    SessionState,
};
use ac_core::testing::{
    running_process, temp_dir, transcript_items, wait_for_process_exit_within, TestDir, TestRepo,
};
use ac_core::Core;
use serde_json::Value;

struct Rig {
    core: Core,
    sink: Arc<RecordingSink>,
    session: Session,
    log: PathBuf,
    args: PathBuf,
    _repo: TestRepo,
    _data: TestDir,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

/// The fake agent replays `fixture`; with `hang_after` it goes silent after that many printed lines.
fn program(rig_dir: &Path, fixture: &str, hang_after: Option<usize>) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/protocol")
        .join(fixture);
    let mut env = vec![
        (
            "AC_FAKE_FIXTURE".to_owned(),
            path.to_string_lossy().into_owned(),
        ),
        (
            "AC_FAKE_LOG".to_owned(),
            rig_dir.join("stdin.jsonl").to_string_lossy().into_owned(),
        ),
        (
            "AC_FAKE_ARGS_LOG".to_owned(),
            rig_dir.join("args.json").to_string_lossy().into_owned(),
        ),
    ];
    if let Some(n) = hang_after {
        env.push(("AC_FAKE_HANG_AFTER".to_owned(), n.to_string()));
    }
    env
}

fn rig(agent: AgentKind, fixture: &str, hang_after: Option<usize>) -> Rig {
    rig_with(agent, fixture, hang_after, &[])
}

/// `rig` with more of the fake agent's switches (`AC_FAKE_PACE_MS`, ...).
fn rig_with(
    agent: AgentKind,
    fixture: &str,
    hang_after: Option<usize>,
    extra: &[(&str, &str)],
) -> Rig {
    let data = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let mut env = program(data.path(), fixture, hang_after);
    env.extend(
        extra
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
    );
    core.chat
        .set_test_program(agent, env!("CARGO_BIN_EXE_fake-agent").into(), env);
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            agent,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    Rig {
        core,
        sink,
        session,
        log: data.path().join("stdin.jsonl"),
        args: data.path().join("args.json"),
        _repo: repo,
        _data: data,
    }
}

fn wait_for(what: &str, limit: Duration, done: impl Fn() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(done(), "{what}");
}

fn events(t: &Rig) -> Vec<AgentEvent> {
    transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .map(|item| item.event)
        .collect()
}

fn notices(t: &Rig) -> Vec<String> {
    events(t)
        .into_iter()
        .filter_map(|event| match event {
            AgentEvent::Notice { text } => Some(text),
            _ => None,
        })
        .collect()
}

fn state(t: &Rig) -> SessionState {
    t.core.sessions.get(&t.session.id).unwrap().state
}

fn has_user_message(t: &Rig, text: &str) -> bool {
    events(t)
        .iter()
        .any(|event| matches!(event, AgentEvent::UserMessage { text: sent, .. } if sent == text))
}

/// What the fake agent read from its stdin, one JSON value per line.
fn input(t: &Rig) -> Vec<Value> {
    std::fs::read_to_string(&t.log)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Every process of the agent's job now, to see them end.
fn agent_processes(t: &Rig) -> Vec<OwnedHandle> {
    let usage = t
        .core
        .chat
        .with_test_handle(&t.session.id, |_, handle| Ok(handle.usage()))
        .unwrap()
        .expect("the agent runs in a job");
    assert!(!usage.pids.is_empty());
    usage.pids.into_iter().map(running_process).collect()
}

/// A send that waits inside the agent: the Codex fake answers `initialize` and goes silent, so there is no thread and
/// the send waits for it (30 s before M21).
fn send_waiting_for_the_codex_thread(
    t: &Rig,
    client_id: Option<&'static str>,
) -> std::thread::JoinHandle<ac_core::Result<SendOutcome>> {
    let chat = t.core.chat.clone();
    let id = t.session.id.clone();
    let send =
        std::thread::spawn(move || chat.send_with_id(&id, "hello", vec![], false, client_id));
    wait_for("the send is on its way", Duration::from_secs(10), || {
        has_user_message(t, "hello")
    });
    send
}

// S-RS-6
#[test]
fn stop_answers_while_a_send_waits_for_the_codex_thread() {
    let t = rig(AgentKind::Codex, "codex-app-server-turn.jsonl", Some(1));
    let processes = agent_processes(&t);
    let send = send_waiting_for_the_codex_thread(&t, None);
    let started = Instant::now();
    t.core.chat.interrupt(&t.session.id).unwrap();
    let took = started.elapsed();
    assert!(took <= Duration::from_millis(1500), "Stop took {took:?}");
    assert_eq!(state(&t), SessionState::Sleeping);
    assert_eq!(notices(&t), ["notice.stop_forced"]);
    for process in &processes {
        wait_for_process_exit_within(process, 3_000);
    }
    let _ = send.join().unwrap();
}

// S-RS-6
#[test]
fn stop_escalates_when_the_turn_does_not_end() {
    // The Claude fake starts the turn (two lines) and then neither writes nor reads: the interrupt is never answered.
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", Some(2));
    t.core.chat.set_stop_grace(Duration::from_millis(300));
    let processes = agent_processes(&t);
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "hello", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_for("the turn has started", Duration::from_secs(10), || {
        t.core.sessions.agent_ref(&t.session.id).unwrap().is_some()
    });
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert_eq!(state(&t), SessionState::WaitingInput);
    wait_for(
        "the agent is ended once the grace is over",
        Duration::from_secs(5),
        || state(&t) == SessionState::Sleeping,
    );
    assert_eq!(notices(&t), ["notice.stopped", "notice.stop_forced"]);
    for process in &processes {
        wait_for_process_exit_within(process, 3_000);
    }
}

// S-RS-6
#[test]
fn a_second_stop_keeps_the_grace_of_the_first() {
    // The first Stop puts the session in WaitingInput at once; a user who presses Stop again on the stuck agent must
    // not take that Stop's forced end back.
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", Some(2));
    t.core.chat.set_stop_grace(Duration::from_millis(300));
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "hello", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_for("the turn has started", Duration::from_secs(10), || {
        t.core.sessions.agent_ref(&t.session.id).unwrap().is_some()
    });
    t.core.chat.interrupt(&t.session.id).unwrap();
    t.core.chat.interrupt(&t.session.id).unwrap();
    wait_for(
        "the agent is ended once the first Stop's grace is over",
        Duration::from_secs(5),
        || state(&t) == SessionState::Sleeping,
    );
    assert!(notices(&t).contains(&"notice.stop_forced".to_owned()));
}

// S-RS-6
#[test]
fn forced_stop_leaves_no_error_from_the_cut_send() {
    let t = rig(AgentKind::Codex, "codex-app-server-turn.jsonl", Some(1));
    let send = send_waiting_for_the_codex_thread(&t, None);
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert!(send.join().unwrap().is_err(), "the cut send did not fail");
    let errors: Vec<_> = events(&t)
        .into_iter()
        .filter(|event| matches!(event, AgentEvent::Error { .. }))
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(state(&t), SessionState::Sleeping);
}

// S-RS-6
#[test]
fn message_after_forced_stop_resumes_the_conversation() {
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", Some(2));
    t.core.chat.set_stop_grace(Duration::from_millis(300));
    t.core
        .chat
        .send(&t.session.id, "hello", vec![], false)
        .unwrap();
    wait_for(
        "the conversation has a reference",
        Duration::from_secs(10),
        || t.core.sessions.agent_ref(&t.session.id).unwrap().is_some(),
    );
    let reference = t.core.sessions.agent_ref(&t.session.id).unwrap().unwrap();
    t.core.chat.interrupt(&t.session.id).unwrap();
    wait_for("the agent is ended", Duration::from_secs(5), || {
        state(&t) == SessionState::Sleeping
    });
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "again", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_for(
        "the next agent resumes the conversation",
        Duration::from_secs(10),
        || {
            std::fs::read_to_string(&t.args)
                .ok()
                .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
                .is_some_and(|args| {
                    args.windows(2)
                        .any(|pair| pair == ["--resume", reference.as_str()])
                })
        },
    );
}

// S-RS-6
#[test]
fn restart_ends_the_agent_and_resumes_the_conversation() {
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", Some(2));
    let processes = agent_processes(&t);
    t.core
        .chat
        .send(&t.session.id, "hello", vec![], false)
        .unwrap();
    wait_for(
        "the conversation has a reference",
        Duration::from_secs(10),
        || t.core.sessions.agent_ref(&t.session.id).unwrap().is_some(),
    );
    let reference = t.core.sessions.agent_ref(&t.session.id).unwrap().unwrap();
    let restarted = t.core.chat.restart(&t.session.id).unwrap();
    assert_eq!(restarted.state, SessionState::Starting);
    for process in &processes {
        wait_for_process_exit_within(process, 3_000);
    }
    wait_for(
        "the new agent resumes the conversation",
        Duration::from_secs(10),
        || {
            std::fs::read_to_string(&t.args)
                .ok()
                .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
                .is_some_and(|args| {
                    args.windows(2)
                        .any(|pair| pair == ["--resume", reference.as_str()])
                })
        },
    );
    assert!(notices(&t)
        .iter()
        .all(|notice| notice != "notice.stop_forced"));
}

// S-RS-13
#[test]
fn a_repeated_client_id_reaches_the_agent_once() {
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", None);
    let sends = || {
        input(&t)
            .iter()
            .filter(|line| line["type"] == "user" && line["message"]["content"] == "hello")
            .count()
    };
    let first = t
        .core
        .chat
        .send_with_id(&t.session.id, "hello", vec![], false, Some("press-1"))
        .unwrap();
    wait_for("the agent got the message", Duration::from_secs(10), || {
        sends() == 1
    });
    let again = t
        .core
        .chat
        .send_with_id(&t.session.id, "hello", vec![], false, Some("press-1"))
        .unwrap();
    assert_eq!((first, again), (SendOutcome::Sent, SendOutcome::Sent));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(sends(), 1);
    assert!(t.core.queue.list(&t.session.id).unwrap().is_empty());
}

// S-RS-13
#[test]
fn an_unsent_error_lets_the_same_id_send_again() {
    // Stop ends the agent while the send waits for the Codex thread: nothing of the message went out, so the answer is
    // not kept and the same client id sends for real once an agent that works is there.
    let t = rig(AgentKind::Codex, "codex-app-server-turn.jsonl", Some(1));
    let first = send_waiting_for_the_codex_thread(&t, Some("press-1"));
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert!(first.join().unwrap().is_err());
    t.core.chat.set_test_program(
        AgentKind::Codex,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        program(t.log.parent().unwrap(), "codex-app-server-turn.jsonl", None),
    );
    assert_eq!(
        t.core
            .chat
            .send_with_id(&t.session.id, "hello", vec![], false, Some("press-1"))
            .unwrap(),
        SendOutcome::Sent
    );
    wait_for("the agent got the turn", Duration::from_secs(10), || {
        input(&t).iter().any(|line| line["method"] == "turn/start")
    });
}

/// Since when the core says the session's agent has been silent (S-RS-7).
fn stalled(t: &Rig) -> Option<String> {
    t.core.sessions.get(&t.session.id).unwrap().stalled_since
}

/// The `stalled_since` of every session-changed the window got for this session, in order.
fn stall_marks(t: &Rig) -> Vec<Option<String>> {
    t.sink
        .events()
        .into_iter()
        .filter_map(|event| match event {
            CoreEvent::SessionChanged(session) if session.id == t.session.id => {
                Some(session.stalled_since)
            }
            _ => None,
        })
        .collect()
}

// S-RS-7
#[test]
fn silent_working_session_is_marked_stalled_then_cleared() {
    // The Claude fake starts the turn (two lines) and then says nothing more.
    let t = rig(AgentKind::Claude, "claude-interrupt.jsonl", Some(2));
    t.core
        .chat
        .set_stall_timing(Duration::from_millis(300), Duration::from_millis(50));
    let before = chrono::Utc::now();
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "hello", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_for("the turn has started", Duration::from_secs(10), || {
        t.core.sessions.agent_ref(&t.session.id).unwrap().is_some()
    });
    wait_for(
        "the silent turn is marked stalled",
        Duration::from_secs(5),
        || stalled(&t).is_some(),
    );
    let after = chrono::Utc::now();
    assert_eq!(state(&t), SessionState::Working);
    // since the agent's last line: after the message went out (the time is in whole seconds), before the mark was seen
    let since = chrono::DateTime::parse_from_rfc3339(&stalled(&t).unwrap()).unwrap();
    assert!(
        since >= before - chrono::Duration::seconds(1) && since <= after,
        "{since} is not between {before} and {after}"
    );
    // The window hears of a mark a moment after the core holds it: `set_stalled` emits once it has let go of the mark.
    wait_for("the window is told", Duration::from_secs(5), || {
        stall_marks(&t).iter().any(Option::is_some)
    });
    // Stop clears it, and the window is told
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert_eq!(stalled(&t), None);
    wait_for(
        "the window is told of the clear",
        Duration::from_secs(5),
        || stall_marks(&t).last() == Some(&None),
    );
}

// S-RS-7: the silence of a turn that has just begun counts from its start, not from what the agent said before it, and
// the agent's next line clears the mark while the turn goes on.
#[test]
fn a_stall_counts_from_the_turn_and_output_clears_it() {
    // The Claude fake waits 3 s before each line it writes. Seams above one second: the session's times are whole
    // seconds.
    let t = rig_with(
        AgentKind::Claude,
        "claude-interrupt.jsonl",
        None,
        &[("AC_FAKE_PACE_MS", "3000")],
    );
    t.core
        .chat
        .set_stall_timing(Duration::from_millis(2000), Duration::from_millis(50));
    // nothing from the agent for longer than STALL_AFTER before the message
    std::thread::sleep(Duration::from_millis(2100));
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "hello", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    let sent = Instant::now();
    assert_eq!(state(&t), SessionState::Working);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(stalled(&t), None, "a turn that has just begun is marked");
    wait_for(
        "the silent turn is marked stalled",
        Duration::from_secs(3),
        || stalled(&t).is_some(),
    );
    assert!(
        sent.elapsed() < Duration::from_millis(3000),
        "marked only after the agent's first line"
    );
    wait_for(
        "the agent's next line clears it",
        Duration::from_secs(5),
        || stalled(&t).is_none(),
    );
    assert_eq!(state(&t), SessionState::Working);
    // the clear reaches the window a moment after the core's own mark goes (a read of the sink at once could miss it)
    wait_for(
        "the window is told of the clear",
        Duration::from_secs(5),
        || stall_marks(&t).last() == Some(&None),
    );
}

// S-RS-7 guard: a session that waits for the user's answer is never stalled, however long it waits.
#[test]
fn session_waiting_for_permission_is_never_stalled() {
    let t = rig(
        AgentKind::Claude,
        "claude-stream-json-permission.jsonl",
        None,
    );
    t.core
        .chat
        .send(&t.session.id, "hello", vec![], false)
        .unwrap();
    wait_for("the agent asks", Duration::from_secs(10), || {
        state(&t) == SessionState::NeedsPermission
    });
    // Make silence immediately eligible only after the agent asks, then run the check synchronously.
    t.core
        .chat
        .set_stall_timing(Duration::ZERO, Duration::from_secs(60));
    t.core.chat.check_stalls_for_test();
    assert_eq!(state(&t), SessionState::NeedsPermission);
    assert_eq!(stalled(&t), None);
    assert!(stall_marks(&t).iter().all(Option::is_none));
}
