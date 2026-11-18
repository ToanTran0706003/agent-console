#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::*;
use ac_core::sessions::router::RuntimeRouter;
use ac_core::sessions::runtime::{RuntimeReporter, SessionRuntime};
use ac_core::testing::TestRepo;
use ac_core::{Core, CoreError, Result};

struct TestCore {
    core: Core,
    sink: Arc<RecordingSink>,
    project: Project,
    _data: tempfile::TempDir,
    _repo: Option<TestRepo>,
}

impl Drop for TestCore {
    fn drop(&mut self) {
        self.core.pty.kill_all();
        wait_until(Duration::from_secs(15), || {
            self.core.sessions.list().unwrap().iter().all(|s| {
                !self.core.pty.is_alive(&s.id)
                    && !self.core.pty.is_alive(&format!("{}:shell", s.id))
            })
        });
    }
}

fn test_core(repo: bool) -> TestCore {
    let data = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    // Chat now starts a real adapter through Core's router; these terminal
    // tests must keep their chat sessions on the deterministic fake CLI.
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol/claude-stream-json-permission.jsonl")
                .to_string_lossy()
                .into_owned(),
        )],
    );
    let repository = repo.then(TestRepo::new);
    let project = core
        .projects
        .add(AddProjectInput {
            path: repository
                .as_ref()
                .map_or(data.path(), |r| r.path.as_path())
                .to_string_lossy()
                .into_owned(),
            mode: if repo { AddMode::Repo } else { AddMode::Folder },
        })
        .unwrap()
        .remove(0);
    TestCore {
        core,
        sink,
        project,
        _data: data,
        _repo: repository,
    }
}

fn create(t: &TestCore, agent: AgentKind, mode: SessionMode) -> Session {
    t.core
        .sessions
        .create(CreateSessionInput {
            project_id: t.project.id.clone(),
            agent,
            mode,
            ..Default::default()
        })
        .unwrap()
}

fn wait_until(timeout: Duration, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < timeout,
            "timed out waiting for terminal runtime"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

// S-TM-2, S-NT-2
#[test]
fn blank_terminal_session_runs_and_exits() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    assert!(t.core.terminal.is_running(&s.id));
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
    t.core.pty.write(&s.id, "exit\r\n").unwrap();
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::Exited
    });
    let items = t.core.sessions.open(&s.id).unwrap();
    assert!(items
        .iter()
        .any(|i| matches!(i.event, AgentEvent::Exited { code: Some(0), .. })));
}

// S-SB-7, S-TM-2
#[test]
fn deleting_terminal_session_forgets_its_pty() {
    let t = test_core(false);
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some("cmd.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = create(&t, AgentKind::Claude, SessionMode::Terminal);
    assert!(t.core.pty.is_alive(&s.id));
    t.core.sessions.delete(&s.id, false).unwrap();
    assert!(!t.core.pty.is_alive(&s.id));
    assert!(matches!(
        t.core.pty.write(&s.id, "late"),
        Err(CoreError::NotFound(_))
    ));
}

// S-NT-2
#[test]
fn notify_deleting_running_sessions_sleeps_them_before_removal() {
    for mode in [SessionMode::Chat, SessionMode::Terminal] {
        let t = test_core(false);
        t.core
            .settings
            .set(SettingsPatch {
                claude_path: Some(Some("cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let s = create(&t, AgentKind::Claude, mode);
        t.core.sessions.delete(&s.id, false).unwrap();
        let events = t.sink.events();
        let sleeping = events.iter().position(|event| {
            matches!(event, CoreEvent::SessionChanged(session)
                if session.id == s.id && session.state == SessionState::Sleeping)
        });
        let removed = events
            .iter()
            .position(|event| matches!(event, CoreEvent::SessionRemoved { id } if id == &s.id));
        assert!(
            matches!((sleeping, removed), (Some(a), Some(b)) if a < b),
            "{mode:?}"
        );
        assert!(!events.iter().any(|event| matches!(event, CoreEvent::SessionChanged(session)
            if session.id == s.id && matches!(session.state, SessionState::Error | SessionState::Exited))));
    }
}

// S-NT-2: "Dừng" in Settings › Terminal is a user stop, never an error toast.
#[test]
fn notify_killing_a_session_pty_from_settings_sleeps_it() {
    let t = test_core(false);
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some("cmd.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = create(&t, AgentKind::Claude, SessionMode::Terminal);
    assert!(t.core.pty.is_alive(&s.id));
    t.core.terminal.kill(&s.id).unwrap();
    wait_until(Duration::from_secs(10), || !t.core.pty.is_alive(&s.id));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        t.core.sessions.get(&s.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!t.sink.events().iter().any(|event| matches!(event, CoreEvent::SessionChanged(session)
        if session.id == s.id && matches!(session.state, SessionState::Error | SessionState::Exited))));
}

// S-SE-3
#[test]
fn kill_all_ends_session_and_auxiliary_ptys_without_session_errors() {
    let t = test_core(false);
    assert_eq!(t.core.terminal.kill_all().unwrap(), 0);
    let mut settings = t.core.settings.get().unwrap();
    settings.terminal.shell = ac_core::settings_blocks::terminal::ShellChoice::Cmd;
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some("cmd.exe".into())),
            terminal: Some(settings.terminal),
            ..Default::default()
        })
        .unwrap();
    let first = create(&t, AgentKind::Claude, SessionMode::Terminal);
    let second = create(&t, AgentKind::Blank, SessionMode::Terminal);
    let chat = create(&t, AgentKind::Claude, SessionMode::Chat);
    t.core.terminal.open_shell(&chat, 80, 24).unwrap();
    let chat_before = t.core.sessions.get(&chat.id).unwrap();
    assert_eq!(t.core.pty.list().len(), 3);
    assert_eq!(t.core.terminal.kill_all().unwrap(), 3);
    wait_until(Duration::from_secs(10), || t.core.pty.list().is_empty());
    assert_eq!(t.core.terminal.kill_all().unwrap(), 0);
    std::thread::sleep(Duration::from_millis(300));
    for session in [first, second] {
        assert_eq!(
            t.core.sessions.get(&session.id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(!t.sink.events().iter().any(|event| matches!(event, CoreEvent::SessionChanged(changed)
            if changed.id == session.id && matches!(changed.state, SessionState::Error | SessionState::Exited))));
    }
    assert_eq!(t.core.sessions.get(&chat.id).unwrap(), chat_before);
}

// S-NT-2
#[test]
fn notify_shutdown_can_report_a_terminal_exit() {
    let t = test_core(false);
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some("cmd.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = create(&t, AgentKind::Claude, SessionMode::Terminal);
    assert!(t.core.pty.is_alive(&s.id));
    t.core.shutdown();
    // The desktop notifier must already be disabled when this event arrives.
    wait_until(Duration::from_secs(10), || {
        t.sink.events().iter().any(|event| {
            matches!(event, CoreEvent::SessionChanged(session)
                if session.id == s.id && matches!(session.state, SessionState::Error | SessionState::Exited))
        })
    });
}

#[test]
fn missing_program_reports_error() {
    let t = test_core(true);
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some("definitely-not-a-program-xyz.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = create(&t, AgentKind::Claude, SessionMode::Terminal);
    wait_until(Duration::from_secs(10), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::Error
    });
    assert!(!t.core.terminal.is_running(&s.id));
    let items = t.core.sessions.open(&s.id).unwrap();
    assert!(items
        .iter()
        .any(|i| matches!(i.event, AgentEvent::Exited { code: None, .. })));
    assert!(items.iter().any(|i| matches!(&i.event, AgentEvent::Error { message } if message.contains("definitely-not-a-program-xyz.exe"))));
}

#[test]
fn bell_marks_unread() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core.sessions.mark_read(&s.id).unwrap();
    t.core.pty.write(&s.id, "Write-Host \"`a\"\r\n").unwrap();
    wait_until(Duration::from_secs(10), || {
        t.core.sessions.get(&s.id).unwrap().unread
    });
}

// S-NT-1: ConPTY ends the window title it sends with a BEL (`ESC ] 0 ; title BEL`) when a shell starts: that is no
// bell to toast about, and a real one is
#[test]
fn a_started_shell_does_not_ring_and_a_bell_character_does() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    let rings = || {
        t.sink
            .events()
            .iter()
            .filter(|e| matches!(e, CoreEvent::TerminalBell(b) if b.id == s.id))
            .count()
    };
    // the shell has started and gone quiet: everything it said at its start has been through the tracker
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
    assert_eq!(rings(), 0);
    t.core.pty.write(&s.id, "Write-Host \"`a\"\r\n").unwrap();
    wait_until(Duration::from_secs(10), || rings() >= 1);
}

#[test]
fn reporter_bell_respects_focus_and_exit_is_persisted() {
    let t = test_core(false);
    let s = create(&t, AgentKind::Claude, SessionMode::Chat);
    t.core.sessions.open(&s.id).unwrap();
    t.core.sessions.bell(&s.id);
    assert!(!t.core.sessions.get(&s.id).unwrap().unread);
    t.core.sessions.set_focused(None);
    t.core.sessions.bell(&s.id);
    assert!(t.core.sessions.get(&s.id).unwrap().unread);
    t.core.sessions.exited(&s.id, Some(7));
    assert_eq!(
        t.core.sessions.get(&s.id).unwrap().state,
        SessionState::Error
    );
    assert!(matches!(
        t.core.sessions.open(&s.id).unwrap().last().unwrap().event,
        AgentEvent::Exited { code: Some(7), .. }
    ));
}

// S-NT-2
#[test]
fn agent_path_overrides_run_shell_with_cwd_and_term() {
    for agent in [AgentKind::Claude, AgentKind::Codex] {
        let t = test_core(false);
        t.core
            .settings
            .set(SettingsPatch {
                claude_path: Some(Some("C:\\Windows\\System32\\cmd.exe".into())),
                codex_path: Some(Some("C:\\Windows\\System32\\cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let s = create(&t, agent, SessionMode::Terminal);
        assert!(t.core.terminal.is_running(&s.id));
        wait_until(Duration::from_secs(15), || {
            t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
        });
        t.core
            .pty
            .write(&s.id, "echo %CD%&echo %TERM%\r\n")
            .unwrap();
        wait_until(Duration::from_secs(10), || {
            let out = t.core.pty.subscribe(&s.id, Box::new(|_| {})).unwrap();
            out.contains(&s.cwd) && out.contains("xterm-256color")
        });
        wait_until(Duration::from_secs(10), || {
            t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
        });
        let working = t
            .sink
            .events()
            .iter()
            .filter(
                |e| matches!(e, CoreEvent::SessionChanged(s) if s.state == SessionState::Working),
            )
            .count();
        assert!(
            working >= 2,
            "output after silence must start another busy period"
        );
        t.core.pty.write(&s.id, "exit 7\r\n").unwrap();
        wait_until(Duration::from_secs(10), || {
            t.core.sessions.get(&s.id).unwrap().state == SessionState::Error
        });
        assert!(t
            .core
            .sessions
            .open(&s.id)
            .unwrap()
            .iter()
            .any(|item| { matches!(item.event, AgentEvent::Exited { code: Some(7), .. }) }));
    }
}

#[test]
fn open_shell_keeps_chat_state_and_transcript() {
    let t = test_core(false);
    let s = create(&t, AgentKind::Claude, SessionMode::Chat);
    t.core.terminal.open_shell(&s, 80, 24).unwrap();
    let key = format!("{}:shell", s.id);
    assert!(t.core.pty.is_alive(&key));
    t.core
        .pty
        .write(&key, "Write-Host \"`a\"; exit 0\r\n")
        .unwrap();
    wait_until(Duration::from_secs(15), || !t.core.pty.is_alive(&key));
    assert_eq!(t.core.sessions.get(&s.id).unwrap(), s);
    assert!(t.core.sessions.open(&s.id).unwrap().is_empty());
}

type OnData = Box<dyn Fn(String) + Send>;

/// What `attach` hands the UI: everything lands in the returned string.
fn collector() -> (Arc<Mutex<String>>, OnData) {
    let out = Arc::new(Mutex::new(String::new()));
    let sink = out.clone();
    (
        out,
        Box::new(move |data| sink.lock().unwrap().push_str(&data)),
    )
}

// S-TM-2
#[test]
fn chat_session_terminal_tab_is_a_shell_and_keeps_state() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Claude, SessionMode::Chat);
    let before = t.core.sessions.get(&s.id).unwrap();
    let events = t.sink.events().len();
    let (out, on_data) = collector();
    t.core.terminal.attach(&s, 80, 24, on_data).unwrap();
    assert!(t.core.pty.is_alive(&format!("{}:shell", s.id)));
    // the output differs from the typed text, so it only shows when the shell ran the command
    t.core
        .terminal
        .write(&s, "Write-Output ('shell'+'-ok')\r\n")
        .unwrap();
    // a PowerShell can take well over 10 s to start on a loaded machine
    wait_until(Duration::from_secs(30), || {
        out.lock().unwrap().contains("shell-ok")
    });
    // longer than the 2 s idle time: a shell wired to the state would have reported by now
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(t.core.sessions.get(&s.id).unwrap(), before);
    assert_eq!(t.sink.events().len(), events);
    assert!(t.core.sessions.open(&s.id).unwrap().is_empty());
}

// S-TM-3
#[test]
fn attach_after_exit_restarts() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core.terminal.stop(&s.id).unwrap();
    wait_until(Duration::from_secs(10), || !t.core.pty.is_alive(&s.id));
    wait_until(Duration::from_secs(10), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::Error
    });
    let (out, on_data) = collector();
    t.core
        .terminal
        .attach(&t.core.sessions.get(&s.id).unwrap(), 100, 30, on_data)
        .unwrap();
    assert!(t.core.pty.is_alive(&s.id));
    t.core
        .terminal
        .write(&s, "Write-Output ('re'+'start-ok')\r\n")
        .unwrap();
    wait_until(Duration::from_secs(15), || {
        out.lock().unwrap().contains("start-ok")
    });
    assert_ne!(
        t.core.sessions.get(&s.id).unwrap().state,
        SessionState::Error
    );
}

#[test]
fn attach_replays_the_backlog_to_a_later_viewer() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core
        .pty
        .write(&s.id, "Write-Output ('back'+'log-ok')\r\n")
        .unwrap();
    wait_until(Duration::from_secs(15), || {
        t.core
            .pty
            .subscribe(&s.id, Box::new(|_| {}))
            .unwrap()
            .contains("backlog-ok")
    });
    let (out, on_data) = collector();
    t.core.terminal.attach(&s, 80, 24, on_data).unwrap();
    // delivered inside `attach`, before it returns; live output follows it
    assert!(out.lock().unwrap().contains("backlog-ok"));
    t.core
        .terminal
        .write(&s, "Write-Output ('li'+'ve-ok')\r\n")
        .unwrap();
    wait_until(Duration::from_secs(10), || {
        out.lock().unwrap().contains("live-ok")
    });
}

#[test]
fn the_startup_cursor_query_is_answered_by_the_core_and_never_shown_to_a_viewer() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
    let (out, on_data) = collector();
    t.core.terminal.attach(&s, 80, 24, on_data).unwrap();
    let shown = out.lock().unwrap().clone();
    // ConPTY opens with ESC[6n; the core has replied already, so a viewer that saw it would reply a second time
    assert!(
        !shown.contains("\u{1b}[6n"),
        "the backlog still has the query: {shown:?}"
    );
    assert!(
        shown.contains("\u{1b}[?1004h"),
        "the rest is there: {shown:?}"
    );
}

#[test]
fn a_viewer_that_answers_every_query_does_not_make_the_shell_eat_its_first_key() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
    let (out, collect) = collector();
    let (pty, key) = (t.core.pty.clone(), s.id.clone());
    // like xterm.js: it replies to each cursor query it is shown, the backlog's too. A second `ESC[1;1R` reaches the
    // shell as the F3 key, and PSReadLine takes the next character as the one to search for.
    let viewer: OnData = Box::new(move |data| {
        if data.contains("\u{1b}[6n") {
            pty.write(&key, "\u{1b}[1;1R").unwrap();
        }
        collect(data);
    });
    t.core.terminal.attach(&s, 80, 24, viewer).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    t.core
        .terminal
        .write(&s, "Write-Output ('ke'+'y-ok')\r")
        .unwrap();
    wait_until(Duration::from_secs(10), || {
        out.lock().unwrap().contains("key-ok")
    });
}

#[test]
fn write_and_resize_use_the_sessions_own_key() {
    let t = test_core(true);
    let chat = create(&t, AgentKind::Claude, SessionMode::Chat);
    // a chat session has no shell until its Terminal tab attaches one
    assert!(t.core.terminal.write(&chat, "x").is_err());
    assert!(t.core.terminal.resize(&chat, 90, 25).is_err());
    t.core
        .terminal
        .attach(&chat, 80, 24, Box::new(|_| {}))
        .unwrap();
    t.core.terminal.write(&chat, "").unwrap();
    t.core.terminal.resize(&chat, 90, 25).unwrap();
    let terminal = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core.terminal.write(&terminal, "").unwrap();
    t.core.terminal.resize(&terminal, 90, 25).unwrap();
}

// S-NT-2
#[test]
fn a_terminal_session_sleeps_and_wakes_through_its_pty() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
    let slept = t.core.sleep_session(&s.id).unwrap();
    assert_eq!(slept.state, SessionState::Sleeping);
    wait_until(Duration::from_secs(10), || !t.core.pty.is_alive(&s.id));
    // the exit that follows the kill is recorded, and does not move the session out of Sleeping
    wait_until(Duration::from_secs(10), || {
        t.core
            .sessions
            .open(&s.id)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::Exited { .. }))
    });
    assert_eq!(
        t.core.sessions.get(&s.id).unwrap().state,
        SessionState::Sleeping
    );
    t.core.wake_session(&s.id).unwrap();
    assert!(t.core.pty.is_alive(&s.id));
    wait_until(Duration::from_secs(15), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput
    });
}

// S-CH-1, S-NT-2
#[test]
fn a_chat_session_sleeps_and_wakes_through_the_chat_runtime_and_never_gets_a_shell() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Claude, SessionMode::Chat);
    assert!(t.core.chat.is_running(&s.id));
    let slept = t.core.sleep_session(&s.id).unwrap();
    assert_eq!(slept.state, SessionState::Sleeping);
    assert!(!t.core.chat.is_running(&s.id));
    t.core.wake_session(&s.id).unwrap();
    assert!(t.core.chat.is_running(&s.id));
    assert!(!t.core.pty.is_alive(&s.id));
    assert!(!t.core.pty.is_alive(&format!("{}:shell", s.id)));
}

#[test]
fn sleeping_or_waking_an_unknown_session_is_an_error() {
    let t = test_core(false);
    assert!(t.core.sleep_session("nope").is_err());
    assert!(t.core.wake_session("nope").is_err());
}

#[derive(Default)]
struct RecordingRuntime {
    calls: Mutex<Vec<String>>,
    running: bool,
    stop_error: bool,
}

impl SessionRuntime for RecordingRuntime {
    fn start(&self, s: &Session) -> Result<()> {
        self.calls.lock().unwrap().push(format!("start:{}", s.id));
        Ok(())
    }
    fn stop(&self, id: &str) -> Result<()> {
        self.calls.lock().unwrap().push(format!("stop:{id}"));
        if self.stop_error {
            Err(CoreError::Process("stop failed".into()))
        } else {
            Ok(())
        }
    }
    fn is_running(&self, id: &str) -> bool {
        self.calls.lock().unwrap().push(format!("running:{id}"));
        self.running
    }
}

#[test]
fn router_dispatches_start_and_checks_both_runtimes() {
    let t = test_core(false);
    let mut s = create(&t, AgentKind::Claude, SessionMode::Chat);
    let terminal = Arc::new(RecordingRuntime {
        running: true,
        stop_error: true,
        ..Default::default()
    });
    let chat = Arc::new(RecordingRuntime::default());
    let router = RuntimeRouter::new(terminal.clone(), chat.clone());
    router.start(&s).unwrap();
    s.mode = SessionMode::Terminal;
    router.start(&s).unwrap();
    assert!(router.is_running(&s.id));
    assert!(router.stop(&s.id).is_err());
    let expected = vec![
        format!("start:{}", s.id),
        format!("running:{}", s.id),
        format!("stop:{}", s.id),
    ];
    assert_eq!(*terminal.calls.lock().unwrap(), expected);
    assert_eq!(*chat.calls.lock().unwrap(), expected);
}
