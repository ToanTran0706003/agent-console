#[path = "support/fake.rs"]
mod fake;

use fake::FakeBackend;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use termplex_host::protocol::{
    EndMode, ErrorKind, ExitInfo, ExitReason, Frame, Guard, Header, HostResult, Message,
    SignalKind, Spec, TerminalInfo, TerminalState,
};
use termplex_host::terminals::Terminals;

const ID: &str = "12345678-9abc-def0-1234-56789abcdef0";
const MISSING: &str = "12345678-9abc-def0-1234-56789abcdef1";

fn spec(root: &Path) -> Spec {
    Spec {
        program: PathBuf::from("fixture-shell"),
        args: Vec::new(),
        cwd: root.to_path_buf(),
        env: Vec::new(),
        env_remove: Vec::new(),
        cols: 80,
        rows: 24,
        end_mode: EndMode::ShellExit,
    }
}

fn request(
    host: &Terminals,
    owner: (u64, u64),
    terminal: &str,
    message: Message,
    bytes: &[u8],
) -> HostResult<Message> {
    let reply = host.dispatch(
        owner.0,
        owner.1,
        Frame {
            header: Header {
                id: 17,
                terminal: Some(terminal.into()),
                epoch: Some(owner.1),
                message,
            },
            body: bytes.to_vec(),
        },
    )?;
    assert_eq!(reply.header.id, 17);
    Ok(reply.header.message)
}

fn attached(result: HostResult<Message>) -> (TerminalInfo, bool) {
    match result.unwrap() {
        Message::Attached { info, created } => (info, created),
        _ => panic!("missing Attached reply"),
    }
}

fn create(
    host: &Terminals,
    owner: (u64, u64),
    terminal: &str,
    spec: Option<Spec>,
    attach_only: bool,
) -> HostResult<Message> {
    request(
        host,
        owner,
        terminal,
        Message::CreateOrAttach { spec, attach_only },
        &[],
    )
}

fn fixture() -> (tempfile::TempDir, Arc<FakeBackend>, Terminals) {
    let root = tempfile::tempdir().unwrap();
    let backend = Arc::new(FakeBackend::default());
    let host = Terminals::with_backend(root.path().to_path_buf(), backend.clone()).unwrap();
    host.controller().lock().unwrap().claim(1, 8).unwrap();
    (root, backend, host)
}

#[test]
fn m34_create_reply_loss_is_one_process() {
    let (root, backend, host) = fixture();
    let first = attached(create(&host, (1, 8), ID, Some(spec(root.path())), false)).0;
    host.controller().lock().unwrap().claim(2, 9).unwrap();
    let (second, created) = attached(create(
        &host,
        (2, 9),
        &ID.to_ascii_uppercase(),
        Some(spec(root.path())),
        false,
    ));
    assert_eq!(first.pid, second.pid);
    assert_eq!(first.creation_time, second.creation_time);
    assert!(!created);
    assert_eq!(backend.spawns(), 1);

    for (launch, attach_only) in [(None, false), (Some(spec(root.path())), true)] {
        assert_eq!(
            create(&host, (2, 9), MISSING, launch, attach_only)
                .err()
                .unwrap()
                .code,
            ErrorKind::Missing
        );
    }
    let mut conflict = spec(root.path());
    conflict.args.push("other launch".into());
    assert_eq!(
        create(&host, (2, 9), ID, Some(conflict), false)
            .err()
            .unwrap()
            .code,
        ErrorKind::Conflict
    );

    backend.fail_next_spawn();
    assert_eq!(
        create(&host, (2, 9), MISSING, Some(spec(root.path())), false)
            .err()
            .unwrap()
            .code,
        ErrorKind::Io
    );
    let start = Barrier::new(2);
    let one_identity = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            start.wait();
            attached(create(
                &host,
                (2, 9),
                MISSING,
                Some(spec(root.path())),
                false,
            ))
        });
        start.wait();
        let second = attached(create(
            &host,
            (2, 9),
            MISSING,
            Some(spec(root.path())),
            false,
        ));
        let first = first.join().unwrap();
        first.0.pid == second.0.pid && first.1 != second.1
    });
    assert!(one_identity);
    assert_eq!(backend.spawns(), 2);
}

#[test]
fn m34_no_prompt_checks_at_writer() {
    let (root, backend, host) = fixture();
    attached(create(&host, (1, 8), ID, Some(spec(root.path())), false));
    let process = backend.last();
    assert!(process.output.record(b"1234567"));
    let latch = process.block_next_write();
    let blocker = host
        .queue_write(1, 8, ID, vec![b'!'], Guard::None, None)
        .unwrap();
    latch.wait_for_writer();
    let stale = host
        .queue_write(1, 8, ID, vec![b'x'], Guard::NoPrompt, Some(7))
        .unwrap();
    assert!(process.output.record(b"8"));
    latch.release();
    assert_eq!(blocker.wait().unwrap(), 1);
    assert!(matches!(stale.wait(), Err(error) if error.code == ErrorKind::UnseenOutput));
    assert_eq!(process.take_input(), b"!");

    let write = |owner, guard, expect_seq, bytes: &[u8]| {
        request(
            &host,
            owner,
            ID,
            Message::Write { guard, expect_seq },
            bytes,
        )
    };
    assert!(matches!(
        write((1, 8), Guard::NoPrompt, None, b"x").unwrap(),
        Message::Refused {
            reason: ErrorKind::UnseenOutput
        }
    ));
    assert_eq!(
        write((1, 8), Guard::NoPrompt, Some(9), b"x")
            .err()
            .unwrap()
            .code,
        ErrorKind::Invalid
    );
    let large = vec![b'x'; 65_537];
    assert_eq!(
        write((1, 8), Guard::NoPrompt, Some(8), &large)
            .err()
            .unwrap()
            .code,
        ErrorKind::Invalid
    );
    assert!(process.take_input().is_empty());
    assert!(matches!(
        write((1, 8), Guard::NoPrompt, Some(8), b"a").unwrap(),
        Message::Written { bytes: 1 }
    ));
    assert!(matches!(
        write((1, 8), Guard::None, None, b"b").unwrap(),
        Message::Written { bytes: 1 }
    ));
    assert_eq!(process.take_input(), b"ab");

    let latch = process.block_next_write();
    let blocker = host
        .queue_write(1, 8, ID, vec![b'!'], Guard::None, None)
        .unwrap();
    latch.wait_for_writer();
    let queued = host
        .queue_write(1, 8, ID, vec![b'x'], Guard::NoPrompt, Some(10))
        .unwrap();
    host.controller().lock().unwrap().claim(2, 9).unwrap();
    latch.release();
    blocker.wait().unwrap();
    assert_eq!(queued.wait().unwrap_err().code, ErrorKind::Replaced);
    assert_eq!(process.take_input(), b"!");
}

#[test]
fn m34_terminal_operations_and_exit_order() {
    let (root, backend, host) = fixture();
    attached(create(&host, (1, 8), ID, Some(spec(root.path())), false));
    let process = backend.last();
    let request = |message, bytes: &[u8]| request(&host, (1, 8), ID, message, bytes);
    let echo = request(
        Message::Write {
            guard: Guard::None,
            expect_seq: None,
        },
        b"echo",
    )
    .unwrap();
    assert!(matches!(echo, Message::Written { bytes: 4 }));
    assert_eq!(process.take_input(), b"echo");
    assert_eq!(host.list()[0].seq, 4);
    assert!(matches!(
        request(
            Message::Resize {
                cols: 100,
                rows: 40
            },
            &[]
        )
        .unwrap(),
        Message::Ok
    ));
    assert_eq!(process.last_size(), (100, 40));
    assert!(matches!(
        request(
            Message::Signal {
                kind: SignalKind::Interrupt
            },
            &[]
        )
        .unwrap(),
        Message::Ok
    ));
    assert_eq!(process.interrupts(), 1);
    assert_eq!(
        request(Message::Forget, &[]).err().unwrap().code,
        ErrorKind::StillRunning
    );

    process.partial_next_write();
    let partial = request(
        Message::Write {
            guard: Guard::None,
            expect_seq: None,
        },
        b"retry",
    )
    .err()
    .unwrap();
    assert_eq!(partial.code, ErrorKind::Uncertain);
    assert_eq!(partial.written, Some(1));
    assert_eq!(process.take_input(), b"r");

    let exit = ExitInfo {
        code: Some(0),
        reason: ExitReason::Natural,
    };
    assert!(process.output.finish(exit.clone()));
    assert!(!process.output.finish(exit.clone()));
    assert!(!process.output.record(b"late"));
    let info = host.list().pop().unwrap();
    assert_eq!((info.cols, info.rows, info.seq), (100, 40, 5));
    assert_eq!(info.state, TerminalState::Exited);
    assert_eq!(info.exit, Some(exit));
    let (old, created) = attached(create(&host, (1, 8), ID, Some(spec(root.path())), false));
    assert!(!created);
    assert_eq!(old.state, TerminalState::Exited);
    assert!(matches!(
        request(Message::Forget, &[]).unwrap(),
        Message::Ok
    ));
    assert!(host.list().is_empty());
    assert_eq!(
        create(&host, (1, 8), ID, Some(spec(root.path())), false)
            .err()
            .unwrap()
            .code,
        ErrorKind::Conflict
    );
}
