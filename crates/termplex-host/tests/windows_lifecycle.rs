#![cfg(windows)]

#[allow(dead_code)]
mod support;

use std::{
    fs::{self, File},
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use termplex_host::{
    protocol::{
        write_frame, EndMode, ErrorKind, ExitReason, Frame, Guard, Header, Message, SignalKind,
        Spec, TerminalInfo,
    },
    terminals::Terminals,
    windows_conpty::NativeTerminal,
};
use windows_sys::Win32::{
    Foundation::{STATUS_CONTROL_C_EXIT, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Console::{
            GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, CONSOLE_SCREEN_BUFFER_INFO,
            ENABLE_PROCESSED_INPUT, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        },
        Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    },
};

const ID: &str = "b3598e01-ac8d-4bae-9b75-0a8517753f21";

#[track_caller]
fn until<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "fixture milestone timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

struct Fixture {
    directory: TempDir,
    program: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("host-trình thử-")
            .tempdir()
            .unwrap();
        let program = directory.path().join("host fixture tiếng.exe");
        fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        Self { directory, program }
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    fn spec(&self, mode: &str) -> Spec {
        Spec {
            program: self.program.clone(),
            args: fixture_args("fixture_shell"),
            cwd: self.path().into(),
            env: vec![
                ("TERMplex_Fixture_Mode".into(), "overridden".into()),
                ("TERMPLEX_FIXTURE_MODE".into(), mode.into()),
                ("TERMPLEX_FIXTURE_UNICODE".into(), "tiếng \"nói\" \\".into()),
            ],
            env_remove: vec!["pAtH".into()],
            cols: 80,
            rows: 24,
            end_mode: EndMode::ShellExit,
        }
    }

    fn echo_spec(&self) -> Spec {
        let mut spec = self.spec("echo");
        spec.args
            .extend(["--skip".into(), "chuỗi \"quoted\" \\".into()]);
        spec
    }

    fn child(&self) -> (u32, OwnedHandle) {
        let pid = until(|| {
            fs::read_to_string(self.path().join("child"))
                .ok()?
                .parse::<u32>()
                .ok()
        });
        (pid, process_handle(pid))
    }

    fn close(self) {
        let path = self.path().to_path_buf();
        self.directory
            .close()
            .expect("remove native fixture directory");
        assert!(!path.exists());
    }
}

fn process_handle(pid: u32) -> OwnedHandle {
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    assert!(!handle.is_null(), "fixture process {pid} is unavailable");
    unsafe { OwnedHandle::from_raw_handle(handle) }
}

fn wait_for_exit(process: &OwnedHandle) {
    assert_eq!(
        unsafe { WaitForSingleObject(process.as_raw_handle(), 8000) },
        WAIT_OBJECT_0
    );
}

fn close_host(host: support::HostProcess, fixture: Fixture) {
    let host_dir = host.root.parent().unwrap().parent().unwrap().to_path_buf();
    drop(host);
    assert!(!host_dir.exists(), "host fixture directory still exists");
    fixture.close();
}

fn fixture_args(test: &str) -> Vec<String> {
    vec![
        "--ignored".into(),
        "--exact".into(),
        test.into(),
        "--nocapture".into(),
    ]
}

#[test]
#[ignore = "subprocess fixture"]
fn fixture_shell() {
    assert!(std::env::var_os("PATH").is_none());
    assert_eq!(
        std::env::var("TERMPLEX_FIXTURE_UNICODE").unwrap(),
        "tiếng \"nói\" \\"
    );
    let mode = std::env::var("TERMPLEX_FIXTURE_MODE").unwrap();
    if mode == "echo" {
        assert_eq!(std::env::args().next_back().unwrap(), "chuỗi \"quoted\" \\");
        println!("fixture ready");
        for kind in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE] {
            let mut mode = 0;
            assert_ne!(unsafe { GetConsoleMode(GetStdHandle(kind), &mut mode) }, 0);
            if kind == STD_INPUT_HANDLE {
                assert_ne!(mode & ENABLE_PROCESSED_INPUT, 0);
            }
        }
        fs::write("ready", []).unwrap();
        let mut input = String::new();
        assert_ne!(io::stdin().read_line(&mut input).unwrap(), 0);
        println!("fixture echo {}", input.trim_end());
        let mut screen = CONSOLE_SCREEN_BUFFER_INFO::default();
        assert_ne!(
            unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut screen) },
            0
        );
        let window = screen.srWindow;
        fs::write(
            "echo",
            format!(
                "{}|{}x{}",
                input.trim_end(),
                window.Right - window.Left + 1,
                window.Bottom - window.Top + 1
            ),
        )
        .unwrap();
        thread::sleep(Duration::from_secs(12));
        return;
    }
    // In exit mode, the host keeps and stops this child after the fixture shell exits.
    #[allow(clippy::zombie_processes)]
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(fixture_args("fixture_background"))
        .spawn()
        .unwrap();
    fs::write("root", std::process::id().to_string()).unwrap();
    if mode == "exit" {
        return;
    }
    child.wait().unwrap();
}

#[test]
#[ignore = "subprocess fixture"]
fn fixture_background() {
    fs::write("child", std::process::id().to_string()).unwrap();
    thread::sleep(Duration::from_secs(12));
}

struct Running(NativeTerminal);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.terminate();
    }
}

#[test]
fn m34_suspended_child_is_enrolled() {
    let fixture = Fixture::new();
    let mut trace = Vec::new();
    let root = Running(
        NativeTerminal::spawn_observed(&fixture.spec("wait"), false, |step| trace.push(step))
            .unwrap(),
    );
    let (child, child_handle) = fixture.child();
    let (root_pid, creation_time) = root.0.identity();
    let root_handle = process_handle(root_pid);
    assert_ne!(creation_time, 0);
    assert!(!root.0.unjobbed());
    let pids = root.0.job_pids().unwrap();
    assert!(pids.contains(&root_pid) && pids.contains(&child));
    assert_eq!(trace, ["create_suspended", "assign_job", "resume"]);
    // TerminateJobObject can return before the processes release their executable.
    root.0.terminate().unwrap();
    wait_for_exit(&root_handle);
    wait_for_exit(&child_handle);
    until(|| root.0.job_pids().unwrap().is_empty().then_some(()));
    drop(root);
    fixture.close();
}

#[test]
fn m34_job_failure_is_diagnostic_not_lost_ownership() {
    let fixture = Fixture::new();
    let mut trace = Vec::new();
    let root = Running(
        NativeTerminal::spawn_observed(&fixture.spec("wait"), true, |step| trace.push(step))
            .unwrap(),
    );
    let (_, child) = fixture.child();
    let root_handle = process_handle(root.0.identity().0);
    assert!(root.0.unjobbed());
    assert_eq!(trace, ["create_suspended", "assign_job", "resume"]);
    root.0.terminate().unwrap();
    wait_for_exit(&root_handle);
    wait_for_exit(&child);
    drop(root);
    fixture.close();
}

struct Registered(Terminals);
impl Drop for Registered {
    fn drop(&mut self) {
        let _ = self.0.signal(ID, SignalKind::End);
        self.0.tick(Instant::now() + Duration::from_secs(5));
    }
}

#[test]
fn m34_shell_exit_does_not_kill_background_child() {
    let fixture = Fixture::new();
    let registry = Registered(Terminals::new(fixture.path().into()).unwrap());
    let (initial, created) = registry
        .0
        .create_or_attach(ID, Some(fixture.spec("exit")), false)
        .unwrap();
    assert!(created);
    let (attached, created) = registry
        .0
        .create_or_attach(ID, Some(fixture.spec("exit")), false)
        .unwrap();
    assert!(!created);
    assert_eq!(
        (attached.pid, attached.creation_time),
        (initial.pid, initial.creation_time)
    );
    let (_, child) = fixture.child();
    let retained = until(|| registry.0.list().pop().filter(|info| info.exit.is_some()));
    assert!(retained.live_descendants);
    assert_eq!(retained.exit.unwrap().reason, ExitReason::Natural);
    assert_eq!(
        unsafe { WaitForSingleObject(child.as_raw_handle(), 0) },
        WAIT_TIMEOUT
    );
    assert_eq!(
        registry.0.forget(ID).unwrap_err().code,
        ErrorKind::StillRunning
    );
    registry.0.signal(ID, SignalKind::End).unwrap();
    until(|| {
        registry.0.tick(Instant::now());
        (unsafe { WaitForSingleObject(child.as_raw_handle(), 0) } == WAIT_OBJECT_0).then_some(())
    });
    until(|| registry.0.forget(ID).ok());
    drop(registry);
    fixture.close();
}

#[test]
fn m34_native_echo_resize_interrupt_and_exit() {
    let fixture = Fixture::new();
    // The real host clears the Ctrl+C ignore flag inherited from its launcher.
    let host = support::HostProcess::start();
    let mut client = host.connect();
    host.hello(&mut client, Some(1), 1);
    assert!(matches!(
        terminal_request(
            &mut client,
            Message::CreateOrAttach {
                spec: Some(fixture.echo_spec()),
                attach_only: false
            },
            b""
        ),
        Message::Attached { created: true, .. }
    ));
    until(|| fixture.path().join("ready").exists().then_some(()));
    let before = until(|| Some(terminal_info(&mut client)).filter(|info| info.seq > 0));
    let shell = process_handle(before.pid);
    assert!(matches!(
        terminal_request(
            &mut client,
            Message::Resize {
                cols: 100,
                rows: 27
            },
            b""
        ),
        Message::Ok
    ));
    assert!(matches!(
        terminal_request(
            &mut client,
            Message::Write {
                guard: Guard::None,
                expect_seq: None
            },
            b"echo-test\r"
        ),
        Message::Written { bytes: 10 }
    ));
    let text = until(|| {
        fs::read_to_string(fixture.path().join("echo"))
            .ok()
            .filter(|s| !s.is_empty())
    });
    assert_eq!(text, "echo-test|100x27");
    let after = until(|| Some(terminal_info(&mut client)).filter(|info| info.seq > before.seq));
    assert_eq!((after.cols, after.rows), (100, 27));
    assert!(matches!(
        terminal_request(
            &mut client,
            Message::Signal {
                kind: SignalKind::Interrupt
            },
            b""
        ),
        Message::Ok
    ));
    let exit = until(|| terminal_info(&mut client).exit);
    assert_eq!(exit.reason, ExitReason::Natural);
    assert_eq!(exit.code, Some(STATUS_CONTROL_C_EXIT));
    until(|| {
        matches!(
            terminal_request(&mut client, Message::Forget, b""),
            Message::Ok
        )
        .then_some(())
    });
    wait_for_exit(&shell);
    drop(client);
    close_host(host, fixture);
}

fn terminal_request(client: &mut File, message: Message, body: &[u8]) -> Message {
    send_terminal(client, 2, 1, message, body);
    support::read_reply(client).unwrap().unwrap().header.message
}

fn exchange(client: &mut fs::File, request: &Frame) -> (Message, Vec<Frame>) {
    write_frame(client, request).unwrap();
    let mut events = Vec::new();
    loop {
        let frame = support::read_reply(client).unwrap().expect("request reply");
        if frame.header.id == request.header.id {
            return (frame.header.message, events);
        }
        assert_eq!(frame.header.id, 0);
        events.push(frame);
    }
}

#[test]
fn m34_wire_subscriptions_and_guard_on_native_output() {
    let fixture = Fixture::new();
    let host = support::HostProcess::start();
    let mut client = host.connect();
    host.hello(&mut client, Some(1), 1);
    assert!(matches!(
        terminal_request(
            &mut client,
            Message::CreateOrAttach {
                spec: Some(fixture.echo_spec()),
                attach_only: false,
            },
            b""
        ),
        Message::Attached { created: true, .. },
    ));
    until(|| fixture.path().join("ready").exists().then_some(()));
    let original = until(|| Some(terminal_info(&mut client)).filter(|info| info.seq > 0));
    let shell = process_handle(original.pid);
    let mut request = |message, body: &[u8]| {
        let terminal = (!matches!(&message, Message::List)).then(|| ID.into());
        exchange(
            &mut client,
            &Frame {
                header: Header {
                    id: 4,
                    epoch: terminal.as_ref().map(|_| 1),
                    terminal,
                    message,
                },
                body: body.to_vec(),
            },
        )
    };
    let (
        Message::Subscribed {
            subscription: first,
        },
        early,
    ) = request(Message::Subscribe { from_seq: 0 }, b"")
    else {
        panic!("expected first subscription");
    };
    assert!(early.is_empty());
    let (
        Message::Subscribed {
            subscription: second,
        },
        early,
    ) = request(Message::Subscribe { from_seq: 0 }, b"")
    else {
        panic!("expected second subscription");
    };
    assert_ne!(first, second);
    assert!(early
        .iter()
        .all(|event| subscription_of(&event.header.message) == first));

    let (Message::Ok, mut received) = request(
        Message::Unsubscribe {
            subscription: first,
        },
        b"",
    ) else {
        panic!("expected unsubscribe acknowledgment");
    };
    received.retain(|event| subscription_of(&event.header.message) == second);
    let (reply, mut events) = request(
        Message::Ack {
            subscription: first,
            seq: original.seq,
        },
        b"",
    );
    assert!(matches!(reply, Message::Failure { error } if error.code == ErrorKind::Missing));
    received.append(&mut events);

    let (reply, mut events) = request(
        Message::Write {
            guard: Guard::None,
            expect_seq: None,
        },
        b"echo-test\r",
    );
    assert!(matches!(reply, Message::Written { bytes: 10 }));
    received.append(&mut events);
    until(|| fixture.path().join("echo").exists().then_some(()));
    until(|| {
        let (reply, mut events) = request(Message::List, b"");
        received.append(&mut events);
        let Message::Listed { terminals } = reply else {
            panic!("expected terminal list");
        };
        (terminals[0].seq > original.seq).then_some(())
    });
    let (reply, mut events) = request(
        Message::Write {
            guard: Guard::NoPrompt,
            expect_seq: Some(original.seq),
        },
        b"must be refused",
    );
    assert!(matches!(
        reply,
        Message::Refused {
            reason: ErrorKind::UnseenOutput
        }
    ));
    received.append(&mut events);
    let (reply, mut events) = request(
        Message::Signal {
            kind: SignalKind::Interrupt,
        },
        b"",
    );
    assert!(matches!(reply, Message::Ok));
    received.append(&mut events);

    until(|| {
        if received
            .iter()
            .any(|frame| matches!(frame.header.message, Message::Exit { .. }))
        {
            return Some(());
        }
        received.push(support::read_reply(&client).unwrap().unwrap());
        None
    });
    let mut snapshot_ended = false;
    let mut live_bytes = 0;
    for event in received {
        assert_eq!(subscription_of(&event.header.message), second);
        match event.header.message {
            Message::SnapshotEnd { .. } => snapshot_ended = true,
            Message::Output { .. } => {
                assert!(snapshot_ended);
                live_bytes += event.body.len();
            }
            Message::Exit { exit, .. } => assert_eq!(exit.code, Some(STATUS_CONTROL_C_EXIT)),
            _ => {}
        }
    }
    assert!(snapshot_ended && live_bytes > 0);
    wait_for_exit(&shell);
    drop(client);
    close_host(host, fixture);
}

fn subscription_of(message: &Message) -> u64 {
    match *message {
        Message::SnapshotBegin { subscription, .. }
        | Message::SnapshotChunk { subscription, .. }
        | Message::SnapshotEnd { subscription, .. }
        | Message::Output { subscription, .. }
        | Message::Exit { subscription, .. }
        | Message::DataGap { subscription, .. } => subscription,
        _ => panic!("expected subscription event"),
    }
}

fn terminal_info(client: &mut File) -> TerminalInfo {
    support::send(client, 3, Message::List);
    let reply = support::read_reply(client).unwrap().unwrap();
    let Message::Listed { mut terminals } = reply.header.message else {
        panic!("expected the host terminal list");
    };
    assert_eq!(terminals.len(), 1);
    terminals.remove(0)
}

fn send_terminal(client: &mut File, id: u64, epoch: u64, message: Message, body: &[u8]) {
    write_frame(
        client,
        &Frame {
            header: Header {
                id,
                terminal: Some(ID.into()),
                epoch: Some(epoch),
                message,
            },
            body: body.to_vec(),
        },
    )
    .unwrap();
}

#[test]
fn m34_native_create_reply_loss_reuses_identity() {
    let fixture = Fixture::new();
    let host = support::HostProcess::start();
    let mut first = host.connect();
    host.hello(&mut first, Some(1), 1);
    send_terminal(
        &mut first,
        2,
        1,
        Message::CreateOrAttach {
            spec: Some(fixture.spec("wait")),
            attach_only: false,
        },
        b"",
    );
    let (_, child) = fixture.child();
    let root: u32 = until(|| {
        fs::read_to_string(fixture.path().join("root"))
            .ok()?
            .parse()
            .ok()
    });
    let root_handle = process_handle(root);
    drop(first);

    let mut retry = host.connect();
    host.hello(&mut retry, Some(2), 2);
    send_terminal(
        &mut retry,
        2,
        2,
        Message::CreateOrAttach {
            spec: Some(fixture.spec("wait")),
            attach_only: false,
        },
        b"",
    );
    let reply = support::read_reply(&retry).unwrap().unwrap();
    assert!(
        matches!(reply.header.message, Message::Attached { info, created: false }
        if info.pid == root && info.creation_time != 0)
    );
    send_terminal(
        &mut retry,
        3,
        2,
        Message::Signal {
            kind: SignalKind::End,
        },
        b"",
    );
    let reply = support::read_reply(&retry).unwrap().unwrap();
    assert!(matches!(reply.header.message, Message::Ok));
    wait_for_exit(&root_handle);
    wait_for_exit(&child);
    drop(retry);
    close_host(host, fixture);
}
