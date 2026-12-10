#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::*;
use ac_core::sessions::router::RuntimeRouter;
use ac_core::sessions::runtime::{RuntimeReporter, SessionRuntime};
use ac_core::sessions::terminal::{
    parse_osc7501, Activity, ActivityTracker, CodexOsc, TeamTerminalTiming, IDLE_AFTER,
};
use ac_core::team::{
    hooks,
    mcp::{CreateWorkerArgs, TeamOps},
};
use ac_core::testing::TestRepo;
use ac_core::{Core, CoreError, Result};

struct TestCore {
    core: Core,
    sink: Arc<RecordingSink>,
    project: Project,
    _data: ac_core::testing::TestDir,
    _repo: Option<TestRepo>,
}

impl Drop for TestCore {
    fn drop(&mut self) {
        self.core.shutdown();
        wait_until(Duration::from_secs(15), || {
            self.core.sessions.list().unwrap().iter().all(|s| {
                !self.core.pty.is_alive(&s.id)
                    && !self.core.pty.is_alive(&format!("{}:shell", s.id))
            })
        });
    }
}

fn test_core(repo: bool) -> TestCore {
    let data = ac_core::testing::temp_dir();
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

fn terminal_team(trust_wait: Duration) -> (TestCore, Session, Session, std::path::PathBuf) {
    let t = test_core(false);
    let fixture = t._data.path().join("terminal-gate.jsonl");
    std::fs::write(&fixture, r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#).unwrap();
    let mut launch = t.core.settings.get().unwrap().agents_launch;
    launch.claude.env = vec![("AC_FAKE_FIXTURE".into(), fixture.to_string_lossy().into())];
    let mut team = t.core.settings.get().unwrap().team;
    team.min_free_ram_mb = 0;
    team.min_free_disk_gb = 0;
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            agents_launch: Some(launch.clone()),
            team: Some(team),
            ..Default::default()
        })
        .unwrap();
    let mut config = t.project.config.clone();
    config.workflow.team_skip_spawn_confirm = true;
    t.core
        .projects
        .update(
            &t.project.id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
    t.core.terminal.set_team_timing(TeamTerminalTiming {
        paste_gap: Duration::from_millis(800),
        trust_wait,
        ..Default::default()
    });
    let lead = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.project.id.clone(),
            agent: AgentKind::Claude,
            mode: SessionMode::Terminal,
            team: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert!(
        t.core.terminal.is_running(&lead.id),
        "fake terminal lead must start: {:?}",
        t.core
            .sessions
            .transcript_tail(&lead.id, 100)
            .unwrap()
            .iter()
            .filter_map(|row| match &row.event {
                AgentEvent::Error { message } => Some(message.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
    let log = t._data.path().join("terminal-input.log");
    launch
        .claude
        .env
        .push(("AC_FAKE_LOG".into(), log.to_string_lossy().into()));
    t.core
        .settings
        .set(SettingsPatch {
            agents_launch: Some(launch),
            ..Default::default()
        })
        .unwrap();
    t.core
        .team
        .create_worker(
            &lead.id,
            CreateWorkerArgs {
                title: "Test worker".into(),
                agent: AgentKind::Claude,
                task: "terminal-task-marker".into(),
                edit: false,
            },
        )
        .unwrap();
    let worker = t
        .core
        .sessions
        .list()
        .unwrap()
        .into_iter()
        .find(|s| matches!(&s.team, Some(TeamRole::Worker { lead_id }) if lead_id == &lead.id))
        .unwrap();
    assert!(t.core.terminal.is_running(&worker.id));
    assert!(!t.core.chat.is_running(&worker.id));
    (t, lead, worker, log)
}

fn hook(t: &TestCore, worker: &Session, event: &str) {
    let payload = serde_json::json!({"hook_event_name": event});
    assert_eq!(
        hooks::on_hook(
            &t.core.team,
            &worker.id,
            &serde_json::to_vec(&payload).unwrap()
        )
        .status,
        200
    );
}

fn authenticated_hook(port: u16, auth: &str, id: &str) -> u16 {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = r#"{"hook_event_name":"SessionStart"}"#;
    write!(stream, "POST /hook/{id} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    reply.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn round1_fake_terminal_fixture_receives_paste_and_separate_submit() {
    let t = test_core(false);
    let fixture = t._data.path().join("gate.jsonl");
    let log = t._data.path().join("input.log");
    std::fs::write(&fixture, r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#).unwrap();
    let mut launch = t.core.settings.get().unwrap().agents_launch;
    launch.claude.env = vec![
        ("AC_FAKE_FIXTURE".into(), fixture.to_string_lossy().into()),
        ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
    ];
    t.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            agents_launch: Some(launch),
            ..Default::default()
        })
        .unwrap();
    let session = create(&t, AgentKind::Claude, SessionMode::Terminal);
    wait_until(Duration::from_secs(5), || log.exists());
    t.core
        .pty
        .write(&session.id, "\x1b[200~fixture-task-marker\x1b[201~")
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        t.core
            .pty
            .subscribe(&session.id, Box::new(|_| {}))
            .unwrap()
            .contains("fixture-task-marker")
    });
    assert!(std::fs::read_to_string(&log).unwrap().is_empty());
    t.core.pty.write(&session.id, "\r").unwrap();
    wait_until(Duration::from_secs(5), || {
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("fixture-task-marker")
    });
}

// S-TEAM-12
#[test]
fn round1_real_terminal_stop_revokes_worker_token_and_files() {
    let (t, lead, worker, _) = terminal_team(Duration::from_secs(30));
    let dir = t._data.path().join("team").join(&worker.id);
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("mcp.json")).unwrap()).unwrap();
    let url = config["mcpServers"]["ac_team"]["url"].as_str().unwrap();
    let port = url
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .strip_suffix("/mcp")
        .unwrap()
        .parse()
        .unwrap();
    let auth = std::fs::read_to_string(dir.join("auth.txt")).unwrap();
    assert_eq!(authenticated_hook(port, &auth, &worker.id), 200);
    t.core.team.stop(&lead.id, "w1").unwrap();
    wait_until(Duration::from_secs(5), || {
        !t.core.terminal.is_running(&worker.id)
    });
    assert!(!dir.exists());
    assert_eq!(authenticated_hook(port, &auth, &worker.id), 401);
    assert_eq!(
        t.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!hooks::is_ready(&t.core.team, &worker.id));
    assert!(t
        ._data
        .path()
        .join("team")
        .join(&lead.id)
        .join("auth.txt")
        .exists());
}

// S-TEAM-12
#[test]
fn round1_real_terminal_ready_pastes_then_submits_and_output_preserves_stop() {
    let (t, lead, worker, log) = terminal_team(Duration::from_secs(30));
    wait_until(Duration::from_secs(5), || log.exists());
    hook(&t, &worker, "SessionStart");
    assert_eq!(
        t.core.sessions.get(&worker.id).unwrap().state,
        SessionState::WaitingInput
    );
    let start = Instant::now();
    wait_until(Duration::from_secs(5), || {
        t.core
            .pty
            .subscribe(&worker.id, Box::new(|_| {}))
            .unwrap()
            .contains("terminal-task-marker")
    });
    // The fake program has echoed the pasted task, but its line reader has not
    // received the separate submit CR yet. This exercises the actual PTY writer.
    assert!(std::fs::read_to_string(&log).unwrap().is_empty());
    wait_until(Duration::from_secs(5), || {
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("terminal-task-marker")
    });
    assert!(start.elapsed() >= Duration::from_millis(800));
    assert_ne!(
        t.core.team.status(&lead.id).unwrap()["workers"][0]["state"],
        "done",
        "CR alone must not report a worker done before UserPromptSubmit"
    );
    hook(&t, &worker, "UserPromptSubmit");
    assert_eq!(
        t.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Working
    );
    hook(&t, &worker, "Stop");
    assert_eq!(
        t.core.team.status(&lead.id).unwrap()["workers"][0]["state"],
        "done"
    );
    assert_eq!(
        t.core.sessions.get(&worker.id).unwrap().state,
        SessionState::WaitingInput
    );
    t.core.pty.write(&worker.id, "redraw-marker").unwrap();
    wait_until(Duration::from_secs(5), || {
        t.core
            .pty
            .subscribe(&worker.id, Box::new(|_| {}))
            .unwrap()
            .contains("redraw-marker")
    });
    assert_eq!(
        t.core.sessions.get(&worker.id).unwrap().state,
        SessionState::WaitingInput
    );
}

// S-TEAM-12
#[test]
fn round1_real_terminal_trust_timeout_and_late_session_start() {
    let (t, _lead, worker, _) = terminal_team(Duration::from_millis(40));
    wait_until(Duration::from_secs(5), || {
        t.core.sessions.get(&worker.id).unwrap().state == SessionState::NeedsPermission
    });
    let rows = t.core.sessions.transcript_tail(&worker.id, 100).unwrap();
    assert_eq!(rows.iter().filter(|row| matches!(&row.event, AgentEvent::Notice { text } if text == "notice.team_trust")).count(), 1);
    hook(&t, &worker, "SessionStart");
    wait_until(Duration::from_secs(5), || {
        t.core.sessions.get(&worker.id).unwrap().state == SessionState::WaitingInput
    });
}

/// The OSC 7501 states a tracker reports for `reads`, fed to it one after the other.
fn codex_states(reads: &[&[u8]]) -> Vec<CodexOsc> {
    let mut tracker = ActivityTracker::new(IDLE_AFTER);
    reads
        .iter()
        .flat_map(|read| tracker.on_bytes(Instant::now(), read))
        .filter_map(|activity| match activity {
            Activity::Codex(state) => Some(state),
            _ => None,
        })
        .collect()
}

/// `stream` says `expected` however its reads are cut: in one, in two at every offset, byte by byte.
fn assert_codex_states(stream: &[u8], expected: &[CodexOsc]) {
    let name = if stream.len() <= 80 {
        format!("{:?}", String::from_utf8_lossy(stream))
    } else {
        format!("{} bytes", stream.len())
    };
    assert_eq!(codex_states(&[stream]), expected, "{name} in one read");
    for at in 0..=stream.len() {
        let cut = codex_states(&[&stream[..at], &stream[at..]]);
        assert_eq!(cut, expected, "{name} cut at {at}");
    }
    let bytes: Vec<&[u8]> = stream.chunks(1).collect();
    assert_eq!(codex_states(&bytes), expected, "{name} a byte at a time");
}

// S-TEAM-12: one real Codex run (its start-up, a turn that asked for a permission, its exit): the states end with ST,
// the 9 window titles around them with BEL, and the bare `state=clear` of the exit says nothing
#[test]
fn osc7501_states() {
    use CodexOsc::*;
    let stream = include_bytes!("../../../fixtures/protocol/codex-osc7501.bin");
    assert_codex_states(
        stream,
        &[Working, Idle, Working, Blocked, Working, Done, Idle],
    );

    // A string ends at BEL as well as at ST, and C1 OSC (`C2 9D`) and C1 ST (`C2 9C`) are the same as their ESC forms
    for (payload, state) in [
        ("state=working:app=codex", Working),
        ("state=blocked:app=codex:kind=permission", Blocked),
        ("state=done", Done),
        ("state=idle:app=codex", Idle),
    ] {
        assert_eq!(parse_osc7501(payload), Some(state), "{payload}");
        for (open, close) in [
            ("\x1b]", "\x1b\\"),
            ("\x1b]", "\x07"),
            ("\u{9d}", "\u{9c}"),
            ("\u{9d}", "\x07"),
            ("\x1b]", "\u{9c}"),
        ] {
            let stream = format!("{open}7501;{payload}{close}");
            assert_codex_states(stream.as_bytes(), &[state]);
        }
    }
}

// S-TEAM-12: the exit's `state=clear`, a name Codex may add later, and what is no finished OSC 7501 string say nothing
#[test]
fn osc7501_clear_and_unknown_are_ignored() {
    // A known state first: a parser that answers None to everything must not pass.
    assert_eq!(parse_osc7501("state=idle:app=codex"), Some(CodexOsc::Idle));
    for payload in [
        "state=clear",
        "state=",
        "state=unknown:app=codex",
        "state=working-more",
        "state=Working",
        "app=codex:state=working",
        "working",
        "",
    ] {
        assert_eq!(parse_osc7501(payload), None, "{payload:?}");
        for end in ["\x1b\\", "\x07"] {
            assert_codex_states(format!("\x1b]7501;{payload}{end}").as_bytes(), &[]);
        }
    }
    for stream in [
        // a title that says the words, and strings that only look like 7501
        "\x1b]0;state=working\x07",
        "\x1b]17501;state=working\x07",
        "\x1b]75010;state=working\x07",
        "\x1b]7501state=working\x07",
        // a state that never ends, or is cut short by another escape sequence
        "\x1b]7501;state=working",
        "\x1b]7501;state=working\x1b[0m",
        "\x1b]7501;state=working\x1b\x1b\\",
        // not an OSC string at all
        "\x1bP7501;state=working\x1b\\",
        "7501;state=working\x07",
    ] {
        assert_codex_states(stream.as_bytes(), &[]);
    }
    // A string that was cut short or refused does not spoil the next one
    assert_codex_states(
        b"\x1b]7501;state=working\x1b[0m\x1b]7501;state=idle\x07",
        &[CodexOsc::Idle],
    );
    // and one that is far too long is dropped without being kept
    let long = format!("\x1b]7501;state=working:{}\x07", "x".repeat(2000));
    assert!(codex_states(&[long.as_bytes()]).is_empty());
    let bytes: Vec<&[u8]> = long.as_bytes().chunks(1).collect();
    assert!(codex_states(&bytes).is_empty());
    let then_idle = format!("{long}\x1b]7501;state=idle\x07");
    assert_eq!(codex_states(&[then_idle.as_bytes()]), [CodexOsc::Idle]);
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
    let items = t.core.sessions.open(&s.id, 0).unwrap().items;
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
            claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = create(&t, AgentKind::Claude, SessionMode::Terminal);
    assert!(t.core.pty.is_alive(&s.id));
    t.core.sessions.delete(&s.id, false).unwrap();
    assert!(!t.core.pty.is_alive(&s.id));
    assert!(matches!(
        t.core.pty.write(&s.id, "late"),
        Err(CoreError::Coded {
            code: ac_core::error::ErrorCode::PtyNotFound,
            ..
        })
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
                claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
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
            claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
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
            claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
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

// S-NT-2: a normal quit kills the running terminal's process (code 1), and that kill is no failure: nothing is reported,
// and restart recovery makes the session Exited, without an exit code
#[test]
fn a_normal_quit_leaves_a_local_terminal_exited_not_failed() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(&dir.path().join("data"), sink.clone()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    assert!(core.pty.is_alive(&s.id));
    let before = sink.events().len();
    core.shutdown();
    wait_until(Duration::from_secs(15), || !core.pty.is_alive(&s.id));
    // PtyManager clears `alive` just before it calls the exit callback: give that callback time to report
    std::thread::sleep(Duration::from_millis(500));
    let failed = sink.events()[before..].iter().any(|event| {
        matches!(event, CoreEvent::SessionChanged(session)
            if session.id == s.id && session.state == SessionState::Error)
    });
    assert!(!failed, "a normal quit made the terminal session Error");
    let exit_rows = |core: &Core| {
        core.sessions
            .transcript_tail(&s.id, 100)
            .unwrap()
            .into_iter()
            .filter(|i| matches!(i.event, AgentEvent::Exited { .. }))
            .count()
    };
    assert_eq!(exit_rows(&core), 0, "a normal quit wrote an exit row");
    drop(core);
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    assert_eq!(
        core.sessions.get(&s.id).unwrap().state,
        SessionState::Exited
    );
    assert_eq!(exit_rows(&core), 0);
    drop(core);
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
    let items = t.core.sessions.open(&s.id, 0).unwrap().items;
    assert!(items
        .iter()
        .any(|i| matches!(i.event, AgentEvent::Exited { code: None, .. })));
    // an agent that is not found as a file is not started (M10-T27 review round 2, S3): the PTY is never given its name
    // to search for, so the error is the one of a missing CLI
    assert!(items.iter().any(
        |i| matches!(&i.event, AgentEvent::Error { message } if message == "notice.cli_missing")
    ));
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
    t.core.sessions.open(&s.id, 0).unwrap();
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
        t.core
            .sessions
            .open(&s.id, 0)
            .unwrap()
            .items
            .last()
            .unwrap()
            .event,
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
            .open(&s.id, 0)
            .unwrap()
            .items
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
    assert!(t.core.sessions.open(&s.id, 0).unwrap().items.is_empty());
}

type OnData = Box<dyn Fn(String) -> bool + Send>;

/// What `attach` hands the UI: everything lands in the returned string.
fn collector() -> (Arc<Mutex<String>>, OnData) {
    let out = Arc::new(Mutex::new(String::new()));
    let sink = out.clone();
    (
        out,
        Box::new(move |data| {
            sink.lock().unwrap().push_str(&data);
            true
        }),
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
    t.core
        .terminal
        .attach(&s, 80, 24, on_data, Box::new(|| {}))
        .unwrap();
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
    assert!(t.core.sessions.open(&s.id, 0).unwrap().items.is_empty());
}

// S-TM-3: viewing a terminal session whose process is not running starts nothing. A PTY that ended keeps its last screen,
// which the view gets; a session recovered after the app restarted has no PTY, so there is nothing to attach to.
#[test]
fn viewing_a_stopped_terminal_starts_nothing() {
    // every expectation is checked, so a failure names all that went wrong
    let mut wrong: Vec<&str> = Vec::new();
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core
        .terminal
        .write(&s, "Write-Output ('last'+'-screen')\r\n")
        .unwrap();
    // a PowerShell can take well over 10 s to start on a loaded machine
    wait_until(Duration::from_secs(30), || {
        t.core
            .pty
            .backlog_tail(&s.id, 64 * 1024)
            .is_some_and(|backlog| backlog.contains("last-screen"))
    });
    t.core.terminal.stop(&s.id).unwrap();
    wait_until(Duration::from_secs(10), || !t.core.pty.is_alive(&s.id));
    wait_until(Duration::from_secs(10), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::Error
    });
    let (out, on_data) = collector();
    let attached = t
        .core
        .terminal
        .attach(
            &t.core.sessions.get(&s.id).unwrap(),
            100,
            30,
            on_data,
            Box::new(|| {}),
        )
        .unwrap();
    if t.core.pty.is_alive(&s.id) {
        wrong.push("viewing the stopped terminal started it");
    }
    if t.core.sessions.get(&s.id).unwrap().state != SessionState::Error {
        wrong.push("viewing the stopped terminal changed its state");
    }
    if attached.subscription.is_none() || !out.lock().unwrap().contains("last-screen") {
        wrong.push("the view did not get the stopped terminal's last screen");
    }

    // A Claude terminal after the app restarted: recovered as Exited, with no PTY at all.
    let dir = ac_core::testing::temp_dir();
    let store = dir.path().join("primary-claude");
    let project_dir = dir.path().join("project");
    for folder in [&store, &dir.path().join("primary-codex"), &project_dir] {
        std::fs::create_dir_all(folder).unwrap();
    }
    // a replay that keeps the fake agent running: it waits for an interrupt nobody sends
    let fixture = dir.path().join("replay.jsonl");
    std::fs::write(
        &fixture,
        r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#,
    )
    .unwrap();
    let args = dir.path().join("args.json");
    // System default's folders are temp folders, and so is the folder Claude runs in: the machine's own never counts
    let open = || {
        Core::open_with_primaries(
            &dir.path().join("data"),
            RecordingSink::new(),
            &[
                (Provider::Claude, store.clone()),
                (Provider::Codex, dir.path().join("primary-codex")),
            ],
        )
        .unwrap()
    };
    let core = open();
    let project = core
        .projects
        .add(AddProjectInput {
            path: project_dir.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let mut launch = core.settings.get().unwrap().agents_launch;
    launch.claude.env = vec![
        (
            "AC_FAKE_FIXTURE".into(),
            fixture.to_string_lossy().into_owned(),
        ),
        (
            "AC_FAKE_ARGS_LOG".into(),
            args.to_string_lossy().into_owned(),
        ),
        (
            "CLAUDE_CONFIG_DIR".into(),
            store.to_string_lossy().into_owned(),
        ),
    ];
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            agents_launch: Some(launch),
            ..Default::default()
        })
        .unwrap();
    let id = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap()
        .id;
    wait_until(Duration::from_secs(30), || args.exists());
    std::fs::remove_file(&args).unwrap();
    core.shutdown();
    wait_until(Duration::from_secs(15), || !core.pty.is_alive(&id));
    drop(core);
    let core = open();
    let recovered = core.sessions.get(&id).unwrap();
    assert_eq!(recovered.state, SessionState::Exited);
    let attached = core
        .terminal
        .attach(&recovered, 100, 30, Box::new(|_| true), Box::new(|| {}))
        .unwrap();
    if attached.subscription.is_some() {
        wrong.push("the recovered terminal gave the view a subscription");
    }
    // the fake agent writes its arguments as it starts
    std::thread::sleep(Duration::from_secs(2));
    if args.exists() || core.pty.is_alive(&id) {
        wrong.push("viewing the recovered terminal started its agent");
    }
    core.shutdown();
    wait_until(Duration::from_secs(15), || !core.pty.is_alive(&id));
    drop(core);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// S-TM-3: Khởi động lại (`pty_open` with `restart`) starts a stopped terminal again: `Core::restart_terminal`, then the view
// attaches to the new PTY.
#[test]
fn restart_after_exit_starts_again() {
    let t = test_core(true);
    let s = create(&t, AgentKind::Blank, SessionMode::Terminal);
    t.core.terminal.stop(&s.id).unwrap();
    wait_until(Duration::from_secs(10), || !t.core.pty.is_alive(&s.id));
    wait_until(Duration::from_secs(10), || {
        t.core.sessions.get(&s.id).unwrap().state == SessionState::Error
    });
    t.core.restart_terminal(&s.id).unwrap();
    let (out, on_data) = collector();
    t.core
        .terminal
        .attach(
            &t.core.sessions.get(&s.id).unwrap(),
            100,
            30,
            on_data,
            Box::new(|| {}),
        )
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
    t.core
        .terminal
        .attach(&s, 80, 24, on_data, Box::new(|| {}))
        .unwrap();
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
    t.core
        .terminal
        .attach(&s, 80, 24, on_data, Box::new(|| {}))
        .unwrap();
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
    let (pty, key) = (Arc::downgrade(&t.core.pty), s.id.clone());
    // like xterm.js: it replies to each cursor query it is shown, the backlog's too. A second `ESC[1;1R` reaches the
    // shell as the F3 key, and PSReadLine takes the next character as the one to search for.
    let viewer: OnData = Box::new(move |data| {
        if let Some(pty) = pty.upgrade().filter(|_| data.contains("\u{1b}[6n")) {
            pty.write(&key, "\u{1b}[1;1R").unwrap();
        }
        collect(data)
    });
    t.core
        .terminal
        .attach(&s, 80, 24, viewer, Box::new(|| {}))
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    t.core
        .terminal
        .write(&s, "Write-Output ('ke'+'y-ok')\r")
        .unwrap();
    wait_until(Duration::from_secs(10), || {
        out.lock().unwrap().contains("key-ok")
    });
    t.core.terminal.kill(&s.id).unwrap();
    wait_until(Duration::from_secs(10), || {
        t.core
            .sessions
            .open(&s.id, 0)
            .unwrap()
            .items
            .iter()
            .any(|entry| matches!(entry.event, AgentEvent::Exited { .. }))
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
        .attach(&chat, 80, 24, Box::new(|_| true), Box::new(|| {}))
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
            .open(&s.id, 0)
            .unwrap()
            .items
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
