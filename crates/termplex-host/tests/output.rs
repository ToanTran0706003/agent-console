use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use termplex_host::{
    output::Output,
    protocol::{EndMode, ErrorKind, ExitInfo, ExitReason, Frame, Guard, Header, Message, Spec},
    terminals::Terminals,
};

#[path = "support/fake.rs"]
mod fake;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
const ID: &str = "53461cfe-07ba-41cf-b006-f90c54968bca";

fn output(root: &Path) -> Output {
    Output::new(ID.into(), root.into()).unwrap()
}

fn history_file(root: &Path, id: &str) -> std::path::PathBuf {
    root.join("host").join("history").join(format!("{id}.log"))
}

fn records(path: &Path) -> Vec<(u64, Vec<u8>)> {
    let file = fs::read(path).unwrap();
    let mut rest = file.as_slice();
    let mut records = Vec::new();
    while !rest.is_empty() {
        let end = u64::from_le_bytes(rest[..8].try_into().unwrap());
        let size = u32::from_le_bytes(rest[8..12].try_into().unwrap()) as usize;
        records.push((end, rest[12..12 + size].to_vec()));
        rest = &rest[12 + size..];
    }
    records
}

fn exit() -> ExitInfo {
    ExitInfo {
        code: Some(0),
        reason: ExitReason::Natural,
    }
}

#[test]
fn m34_seq_replay_and_snapshot() {
    let root = TempDir::new().unwrap();
    let mut output = output(root.path());
    assert_eq!(output.push(b"abc").unwrap(), 3);
    assert_eq!(output.push(b"def").unwrap(), 6);
    let tail = output.replay_from(4).unwrap();
    assert_eq!((tail.bytes, tail.seq), (b"def".to_vec(), 6));
    assert!(output.replay_from(7).unwrap().bytes.is_empty());
    assert!(output.replay_from(8).is_err());

    let block = vec![b'x'; MIB];
    for _ in 0..5 {
        output.push(&block).unwrap();
    }
    let now = Instant::now();
    let viewer = output.subscribe(1, 4).unwrap();
    assert!(matches!(output.next_event(viewer, now).unwrap().0,
        Message::DataGap { from_seq: 4, to_seq, .. } if to_seq == (1 + MIB) as u64 + 5));
    assert!(matches!(output.next_event(viewer, now).unwrap().0,
        Message::SnapshotBegin { bytes, .. } if bytes == (4 * MIB) as u32));
}

#[test]
fn m34_history_keeps_output_without_clients() {
    let root = TempDir::new().unwrap();
    let file = history_file(root.path(), ID);
    let mut output = output(root.path());
    output.subscribe(1, 1).unwrap();
    output.disconnect(1);
    assert_eq!(output.push(b"while detached").unwrap(), 14);
    output.tick(Instant::now() + Duration::from_secs(1));
    assert_eq!(records(&file), [(14, b"while detached".to_vec())]);
    let block = vec![b'h'; MIB];
    for _ in 0..33 {
        output.push(&block).unwrap();
    }
    let final_seq = output.push(b"exit").unwrap();
    output.finish(exit());
    let retained = records(&file);
    assert!(fs::metadata(file).unwrap().len() <= 32 * MIB as u64);
    assert!(retained.first().unwrap().0 > 14);
    assert_eq!(retained.last().unwrap(), &(final_seq, b"exit".to_vec()));
}

fn consume_credit(output: &mut Output, viewer: u64, now: Instant) -> u64 {
    let mut bytes = 0;
    let mut end = 0;
    while let Some((message, body)) = output.next_event(viewer, now) {
        if let Message::Output { seq, .. } | Message::SnapshotChunk { seq, .. } = message {
            end = seq;
            bytes += body.len();
        }
    }
    assert_eq!(bytes, 512 * KIB);
    end
}

#[test]
fn m34_pause_deadline_and_disk_failure() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("host"), b"force history I/O failure").unwrap();
    let mut output = output(root.path());
    let viewer = output.subscribe(1, 1).unwrap();
    let now = Instant::now();
    output.push(&vec![b'x'; MIB]).unwrap();
    let sent = consume_credit(&mut output, viewer, now);
    assert!(output.paused());
    assert!(output.ack(viewer, sent + 1).is_err());
    output.ack(viewer, sent - (128 * KIB) as u64).unwrap();
    assert!(output.paused());
    output.ack(viewer, sent).unwrap();
    assert!(!output.paused());
    let sent = consume_credit(&mut output, viewer, now);
    output.ack(viewer, sent - (511 * KIB) as u64).unwrap();
    output.tick(now + Duration::from_secs(59));
    assert!(output.paused());
    output.tick(now + Duration::from_secs(60));
    assert!(!output.paused());
    assert_eq!(
        output.ack(viewer, sent).unwrap_err().code,
        ErrorKind::Missing
    );
    assert!(output.history_error());
    assert!(output.snapshot().bytes.len() <= 4 * MIB);

    fs::remove_file(root.path().join("host")).unwrap();
    output.tick(now + Duration::from_secs(61));
    let recovered = output.push(b"back").unwrap();
    output.finish(exit());
    assert_eq!(
        records(&history_file(root.path(), ID)),
        [(MIB as u64, Vec::new()), (recovered, b"back".to_vec())]
    );
}

#[test]
fn m34_paused_viewer_does_not_block_another_terminal() {
    const OTHER: &str = "53461cfe-07ba-41cf-b006-f90c54968bcb";
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("host"), b"force history I/O failure").unwrap();
    let backend = Arc::new(fake::FakeBackend::default());
    let host = Terminals::with_backend(root.path().to_path_buf(), backend.clone()).unwrap();
    host.controller().lock().unwrap().claim(1, 1).unwrap();
    host.connect(1);
    let spec = || Spec {
        program: PathBuf::from("fixture-shell"),
        args: Vec::new(),
        cwd: root.path().to_path_buf(),
        env: Vec::new(),
        env_remove: Vec::new(),
        cols: 80,
        rows: 24,
        end_mode: EndMode::ShellExit,
    };
    host.create_or_attach(ID, Some(spec()), false).unwrap();
    assert!(backend.last().output.record(&vec![b'x'; MIB]));
    host.create_or_attach(OTHER, Some(spec()), false).unwrap();
    let subscribed = host
        .dispatch(
            1,
            1,
            Frame {
                header: Header {
                    id: 1,
                    terminal: Some(ID.into()),
                    epoch: Some(1),
                    message: Message::Subscribe { from_seq: 1 },
                },
                body: Vec::new(),
            },
        )
        .unwrap();
    assert!(matches!(
        subscribed.header.message,
        Message::Subscribed { .. }
    ));
    let now = Instant::now();
    let mut sent = 0;
    while let Some(frame) = host.next_event(1, now) {
        sent += frame.body.len();
    }
    assert_eq!(sent, 512 * KIB);
    assert_eq!(host.write(OTHER, b"ready", Guard::None, None).unwrap(), 5);
    assert_eq!(backend.last().take_input(), b"ready");
}

#[test]
fn m34_history_preserves_torn_tail_and_resumes_at_valid_sequence() {
    let root = TempDir::new().unwrap();
    let file = history_file(root.path(), ID);
    let dir = file.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    let mut damaged = Vec::new();
    damaged.extend_from_slice(&3u64.to_le_bytes());
    damaged.extend_from_slice(&3u32.to_le_bytes());
    damaged.extend_from_slice(b"abc");
    damaged.extend_from_slice(&6u64.to_le_bytes());
    fs::write(&file, &damaged).unwrap();

    let mut output = output(root.path());
    assert_eq!(output.seq(), 3);
    assert_eq!(output.push(b"def").unwrap(), 6);
    output.finish(exit());
    assert_eq!(records(&file), [(3, b"abc".to_vec()), (6, b"def".to_vec())]);
    assert!(fs::read_dir(dir).unwrap().any(|entry| {
        let entry = entry.unwrap();
        entry.file_name().to_string_lossy().contains(".damaged.")
            && fs::read(entry.path()).unwrap() == damaged
    }));
}

#[test]
fn m34_two_viewers() {
    let root = TempDir::new().unwrap();
    let mut output = output(root.path());
    let (first, second) = (
        output.subscribe(7, 1).unwrap(),
        output.subscribe(7, 1).unwrap(),
    );
    assert_ne!(first, second);
    output.push(b"a").unwrap();
    output.unsubscribe(first).unwrap();
    let now = Instant::now();
    assert!(output.next_event(first, now).is_none());
    assert!(
        matches!(output.next_event(second, now).unwrap(), (Message::Output { seq: 1, .. }, bytes) if bytes == b"a")
    );
    output.push(b"b").unwrap();
    assert!(
        matches!(output.next_event(second, now).unwrap(), (Message::Output { seq: 2, .. }, bytes) if bytes == b"b")
    );
    output.finish(exit());
    assert!(matches!(
        output.next_event(second, now).unwrap().0,
        Message::Exit { .. }
    ));
    assert!(output.next_event(second, now).is_none());
}

#[test]
fn m34_large_snapshot() {
    let root = TempDir::new().unwrap();
    let mut output = output(root.path());
    let bytes: Vec<_> = (0..4 * MIB).map(|index| (index % 251) as u8).collect();
    output.push(&bytes).unwrap();
    let viewer = output.subscribe(9, 0).unwrap();
    output.push(b"LIVE").unwrap();
    let now = Instant::now();
    assert!(
        matches!(output.next_event(viewer, now).unwrap().0, Message::SnapshotBegin { from_seq: 1, to_seq, bytes: size, .. } if to_seq == (4 * MIB) as u64 && size == (4 * MIB) as u32)
    );
    let mut received = Vec::new();
    while received.len() < bytes.len() {
        let (event, body) = output.next_event(viewer, now).unwrap();
        let Message::SnapshotChunk { seq, .. } = event else {
            panic!("unexpected snapshot event")
        };
        assert!(body.len() <= 64 * KIB);
        received.extend(body);
        assert_eq!(seq, received.len() as u64);
        output.ack(viewer, seq).unwrap();
    }
    assert_eq!(received, bytes);
    assert!(matches!(
        output.next_event(viewer, now).unwrap().0,
        Message::SnapshotEnd { .. }
    ));
    assert!(
        matches!(output.next_event(viewer, now).unwrap(), (Message::Output { .. }, body) if body == b"LIVE")
    );
}

#[test]
fn m34_snapshot_disappears() {
    let root = TempDir::new().unwrap();
    let mut output = output(root.path());
    let now = Instant::now();
    output.push(&vec![0; 2 * MIB]).unwrap();
    for disconnect in [false, true] {
        let viewer = output.subscribe(3, 0).unwrap();
        let seq = consume_credit(&mut output, viewer, now);
        assert!(output.paused());
        if disconnect {
            output.disconnect(3);
        } else {
            output.unsubscribe(viewer).unwrap();
        }
        assert!(!output.paused());
        assert!(output.next_event(viewer, now).is_none());
        assert!(output.ack(viewer, seq).is_err());
    }
}

#[test]
fn m34_split_markers_and_utf8() {
    let root = TempDir::new().unwrap();
    let mut output = output(root.path());
    for part in [&b"old\x1b["[..], b"?104", b"9h\xf0\x9f", b"\x8e\x8f"] {
        output.push(part).unwrap();
    }
    let snapshot = output.snapshot();
    assert_eq!(snapshot.from_seq, 4);
    assert_eq!(snapshot.bytes, b"\x1b[?1049h\xf0\x9f\x8e\x8f");
    for part in [&b"old\x1b[2"[..], b"Jnew"] {
        output.push(part).unwrap();
    }
    assert_eq!(output.snapshot().bytes, b"\x1b[2Jnew");
}

#[test]
fn m34_65_active_terminals() {
    let root = TempDir::new().unwrap();
    let ring = Output::ring_limit(65);
    assert_eq!(ring, 256 * MIB / 65);
    assert_eq!(Output::ring_limit(600), 512 * KIB);
    let block = vec![b'r'; MIB];
    let allocations = std::thread::scope(|threads| {
        let mut workers = Vec::new();
        for lane in 0..65 {
            let root = root.path();
            let block = &block;
            workers.push(threads.spawn(move || {
                let id = format!("53461cfe-07ba-41cf-b006-{lane:012}");
                let mut output = Output::new(id.clone(), root.into()).unwrap();
                output.set_ring_limit(ring);
                for _ in 0..5 {
                    output.push(block).unwrap();
                }
                output.finish(exit());
                let written = records(&history_file(root, &id));
                assert_eq!(written.last().unwrap().0, 5 * MIB as u64);
                assert_eq!(
                    written.iter().map(|(_, bytes)| bytes.len()).sum::<usize>(),
                    5 * MIB
                );
                output.ring_capacity()
            }));
        }
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .sum::<usize>()
    });
    assert!(allocations <= 256 * MIB);
}
