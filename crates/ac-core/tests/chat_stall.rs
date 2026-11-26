//! M21-T05a: Stop answers at once and ends a turn that does not end (S-RS-6); a send reaches the agent at most once per
//! client id (S-RS-13). Fake agent only: `AC_FAKE_HANG_AFTER=n` makes it stop writing and reading after n printed lines.
#![cfg(windows)]

use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::RecordingSink;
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
    let data = temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    core.chat.set_test_program(
        agent,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        program(data.path(), fixture, hang_after),
    );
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
