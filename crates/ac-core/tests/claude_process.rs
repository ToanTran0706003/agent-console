use std::{
    path::Path,
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

use ac_core::{
    agents::{
        claude::ClaudeHandle,
        event::{AgentEvent, PermissionDecision},
        fixtures::fixture_path,
        process::LineProcess,
        spawn_agent, AgentHandle, Inbound, SpawnOptions,
    },
    model::AgentKind,
    CoreError,
};
use serde_json::Value;
use tempfile::NamedTempFile;

fn fake(name: &str, log: &Path) -> SpawnOptions {
    SpawnOptions {
        session_id: "test".into(),
        cwd: std::env::temp_dir(),
        account: None,
        resume_ref: None,
        model: None,
        effort: None,
        fast: None,
        program: Some(env!("CARGO_BIN_EXE_fake-agent").into()),
        extra_env: vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture_path(name).to_string_lossy().into_owned(),
            ),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into_owned()),
        ],
        permission_mode: Default::default(),
    }
}

fn recv_until(rx: &Receiver<Inbound>, predicate: impl Fn(&Inbound) -> bool) -> Inbound {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let i = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if predicate(&i) {
            return i;
        }
    }
}

fn read_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn replays_permission_fixture_end_to_end() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let mut h = ClaudeHandle::spawn(
        fake("claude-stream-json-permission.jsonl", log.path()),
        Arc::new(move |i| {
            tx.send(i).unwrap();
        }),
    )
    .unwrap();
    h.send("Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", &[]).unwrap();
    let Inbound::PermissionAsk {
        request_id, input, ..
    } = recv_until(&rx, |i| matches!(i, Inbound::PermissionAsk { .. }))
    else {
        unreachable!()
    };
    h.answer_permission(&request_id, &PermissionDecision::Allow)
        .unwrap();
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))
    });
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0), .. }))
    });
    let sent = read_lines(log.path());
    assert_eq!(sent[0]["request"]["subtype"], "initialize");
    assert_eq!(sent[2]["response"]["response"]["behavior"], "allow");
    assert_eq!(
        sent[2]["response"]["request_id"],
        "1bba100b-5007-4d3b-b0c4-22a95212c02d"
    );
    assert_eq!(sent[2]["response"]["response"]["updatedInput"], input);
}

// The soak's agent (tools/e2e-soak.mjs, PERF.md): with AC_FAKE_LOOP the fake plays its turn again for every message.
#[test]
fn fake_agent_in_loop_mode_answers_every_message() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let mut options = fake("claude-partial.jsonl", log.path());
    options.extra_env.push(("AC_FAKE_LOOP".into(), "1".into()));
    let mut h = ClaudeHandle::spawn(
        options,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    for text in ["one", "two", "three"] {
        h.send(text, &[]).unwrap();
        recv_until(&rx, |i| {
            matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))
        });
    }
}

#[test]
fn unknown_permission_id_is_rejected() {
    let log = NamedTempFile::new().unwrap();
    let mut h = ClaudeHandle::spawn(
        fake("claude-stream-json-permission.jsonl", log.path()),
        Arc::new(|_| {}),
    )
    .unwrap();
    assert!(matches!(
        h.answer_permission("nope", &PermissionDecision::Allow),
        Err(CoreError::NotFound(_))
    ));
    h.shutdown();
}

#[test]
fn crash_reports_exit_code() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake("claude-stream-json-permission.jsonl", log.path());
    opts.extra_env
        .push(("AC_FAKE_CRASH_AFTER".into(), "2".into()));
    let mut h = ClaudeHandle::spawn(
        opts,
        Arc::new(move |i| {
            tx.send(i).unwrap();
        }),
    )
    .unwrap();
    h.send("hi", &[]).unwrap();
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(3), .. }))
    });
}

#[test]
fn lossy_utf8_line_does_not_kill_reader() {
    let file = NamedTempFile::new().unwrap();
    // Leading "x": `type` reads a leading FF FE as a UTF-16 BOM and converts the file.
    std::fs::write(file.path(), b"x\xff\xfe\nsecond\n").unwrap();
    let (tx, rx) = channel();
    let (exit_tx, exit_rx) = channel();
    #[cfg(windows)]
    let (program, args) = (
        Path::new(r"C:\Windows\System32\cmd.exe"),
        vec![
            "/c".into(),
            "type".into(),
            file.path().to_string_lossy().into_owned(),
        ],
    );
    #[cfg(not(windows))]
    let (program, args) = (
        Path::new("cat"),
        vec![file.path().to_string_lossy().into_owned()],
    );
    let _p = LineProcess::spawn(
        program,
        &args,
        &std::env::temp_dir(),
        &[],
        Box::new(move |line| {
            tx.send(line).unwrap();
        }),
        Box::new(move |code| {
            exit_tx.send(code).unwrap();
        }),
    )
    .unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap().trim_end(),
        "x\u{fffd}\u{fffd}"
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap().trim_end(),
        "second"
    );
    assert_eq!(
        exit_rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        Some(0)
    );
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
}

// S-AC-6
#[test]
fn missing_program_is_an_error() {
    let mut o = fake("claude-stream-json-permission.jsonl", Path::new("x"));
    o.program = Some("C:/nope/claude.exe".into());
    let Err(CoreError::Io(error)) = ClaudeHandle::spawn(o, Arc::new(|_| {})) else {
        panic!("missing CLI must return an I/O error");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(
        error.to_string(),
        "C:/nope/claude.exe CLI not found on PATH. Install it or set its path in Settings."
    );
}

// S-AC-6: isolate PATH in a child test process so parallel tests never see the fake Claude.
#[cfg(windows)]
#[test]
fn a_default_claude_cmd_on_path_starts_chat() {
    const CHILD: &str = "AC_TEST_CLAUDE_CMD_PATH";
    if std::env::var_os(CHILD).is_none() {
        let dir = ac_core::testing::temp_dir();
        std::fs::write(
            dir.path().join("claude.cmd"),
            format!("@\"{}\" %*\r\n", env!("CARGO_BIN_EXE_fake-agent")),
        )
        .unwrap();
        let out = ac_core::proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_default_claude_cmd_on_path_starts_chat",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("AC_ALLOW_PATH_CLI", "1")
            .env("PATH", dir.path())
            .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake("claude-stream-json-permission.jsonl", log.path());
    opts.program = None;
    let (tx, rx) = channel();
    let mut handle = ClaudeHandle::spawn(
        opts,
        Arc::new(move |item| {
            let _ = tx.send(item);
        }),
    )
    .expect("the npm Claude shim must start with no configured path");
    handle.send("hi", &[]).unwrap();
    recv_until(&rx, |item| matches!(item, Inbound::PermissionAsk { .. }));
    handle.shutdown();
}

#[test]
fn kill_tree_ends_the_process() {
    let (tx, rx) = channel();
    let mut p = LineProcess::spawn(
        Path::new(env!("CARGO_BIN_EXE_fake-agent")),
        &[],
        &std::env::temp_dir(),
        &[(
            "AC_FAKE_FIXTURE".into(),
            fixture_path("claude-steer.jsonl")
                .to_string_lossy()
                .into_owned(),
        )],
        Box::new(|_| {}),
        Box::new(move |code| {
            tx.send(code).unwrap();
        }),
    )
    .unwrap();
    assert!(p.pid() > 0);
    p.kill_tree();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
}

// S-CH-1: a full stdin pipe must not delay enqueueing a prompt or killing the CLI.
#[test]
fn nonreading_agent_does_not_block_write_line_or_kill_tree() {
    let dir = ac_core::testing::temp_dir();
    let gate = dir.path().join("stdin.gate");
    let mut opts = fake("claude-steer.jsonl", &dir.path().join("stdin.jsonl"));
    opts.extra_env.push((
        "AC_FAKE_STDIN_GATE".into(),
        gate.to_string_lossy().into_owned(),
    ));
    let mut process = LineProcess::spawn(
        opts.program.as_deref().unwrap(),
        &[],
        &opts.cwd,
        &opts.extra_env,
        Box::new(|_| {}),
        Box::new(|_| {}),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !gate.exists() {
        assert!(Instant::now() < deadline, "fake agent did not start");
        std::thread::sleep(Duration::from_millis(10));
    }
    let (write_tx, write_rx) = channel();
    let (kill_tx, kill_rx) = channel();
    let worker = std::thread::spawn(move || {
        let start = Instant::now();
        let result = process.write_line(&"x".repeat(2 * 1024 * 1024));
        write_tx.send((result, start.elapsed())).unwrap();
        let start = Instant::now();
        process.kill_tree();
        kill_tx.send(start.elapsed()).unwrap();
    });
    let written = write_rx.recv_timeout(Duration::from_secs(1));
    if written.is_err() {
        // Let the old blocking implementation finish too, so red runs cannot hang.
        std::fs::write(gate.with_extension("release"), b"release").unwrap();
    }
    let killed = kill_rx.recv_timeout(Duration::from_secs(5));
    worker.join().unwrap();
    let (result, elapsed) = written.expect("write_line blocked on the agent's full stdin pipe");
    result.unwrap();
    assert!(elapsed < Duration::from_secs(1));
    assert!(killed.unwrap() < Duration::from_secs(5));
}

// S-CH-2: queued lines retain call order, including a line larger than a pipe buffer.
#[test]
fn write_line_preserves_call_order() {
    let dir = ac_core::testing::temp_dir();
    let log = dir.path().join("stdin.jsonl");
    let opts = fake("claude-steer.jsonl", &log);
    let (exit_tx, exit_rx) = channel();
    let mut process = LineProcess::spawn(
        opts.program.as_deref().unwrap(),
        &[],
        &opts.cwd,
        &opts.extra_env,
        Box::new(|_| {}),
        Box::new(move |_| {
            let _ = exit_tx.send(());
        }),
    )
    .unwrap();
    let lines = ["first".into(), "x".repeat(2 * 1024 * 1024), "third".into()];
    for line in &lines {
        process.write_line(line).unwrap();
    }
    let expected = lines.join("\n") + "\n";
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(&log).ok().as_deref() != Some(&expected) {
        assert!(
            Instant::now() < deadline,
            "queued lines were lost or reordered"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    process.kill_tree();
    exit_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    // The first write may still be accepted before the writer observes the broken pipe.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match process.write_line("after exit") {
            Err(CoreError::Process(message)) => {
                assert_eq!(message, "agent input is closed");
                break;
            }
            Err(error) => panic!("unexpected closed-input error: {error}"),
            Ok(()) => {
                assert!(Instant::now() < deadline, "writer did not stop after exit");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[test]
fn steer_fixture_finishes_without_a_mid_turn_user_line() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let mut h = ClaudeHandle::spawn(
        fake("claude-steer.jsonl", log.path()),
        Arc::new(move |i| {
            tx.send(i).unwrap();
        }),
    )
    .unwrap();
    h.send("hi", &[]).unwrap();
    loop {
        match recv_until(&rx, |i| {
            matches!(
                i,
                Inbound::PermissionAsk { .. } | Inbound::Event(AgentEvent::Exited { .. })
            )
        }) {
            Inbound::PermissionAsk { request_id, .. } => h
                .answer_permission(&request_id, &PermissionDecision::Allow)
                .unwrap(),
            Inbound::Event(AgentEvent::Exited { code, .. }) => {
                assert_eq!(code, Some(0));
                break;
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn spawn_options_and_interrupt_reach_the_process() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let args_log = NamedTempFile::new().unwrap();
    let mut opts = fake("claude-interrupt.jsonl", log.path());
    opts.model = Some("haiku".into());
    opts.resume_ref = Some("previous".into());
    opts.extra_env.push((
        "AC_FAKE_ARGS_LOG".into(),
        args_log.path().to_string_lossy().into_owned(),
    ));
    let mut h = spawn_agent(
        AgentKind::Claude,
        opts,
        Arc::new(move |i| {
            tx.send(i).unwrap();
        }),
    )
    .unwrap();
    h.steer("hi", &[]).unwrap();
    let Inbound::PermissionAsk { request_id, .. } =
        recv_until(&rx, |i| matches!(i, Inbound::PermissionAsk { .. }))
    else {
        unreachable!()
    };
    h.answer_permission(&request_id, &PermissionDecision::Allow)
        .unwrap();
    h.interrupt().unwrap();
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0), .. }))
    });
    let args: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(args_log.path()).unwrap()).unwrap();
    assert_eq!(
        args,
        [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
            "manual",
            "--allow-dangerously-skip-permissions",
            "--permission-prompt-tool",
            "stdio",
            "--include-partial-messages",
            "--model",
            "haiku",
            "--resume",
            "previous"
        ]
    );
    let sent = read_lines(log.path());
    assert_eq!(sent.last().unwrap()["request"]["subtype"], "interrupt");
}
