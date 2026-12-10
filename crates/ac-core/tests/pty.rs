#![cfg(windows)]

use ac_core::pty::{PtyHooks, PtyManager, PtySpec};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

fn spec(program: &str, args: &[&str]) -> PtySpec {
    PtySpec {
        program: program.into(),
        args: args.iter().map(|s| (*s).into()).collect(),
        cwd: std::env::temp_dir(),
        env: vec![],
        env_remove: Vec::new(),
        cols: 80,
        rows: 24,
    }
}

fn wait_until(timeout: Duration, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < timeout, "timed out waiting for PTY");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn collect(m: &PtyManager, key: &str) -> Arc<Mutex<String>> {
    let output = Arc::new(Mutex::new(String::new()));
    let received = output.clone();
    // Hold the output lock until the backlog is stored, preserving stream order.
    let mut buffer = output.lock().unwrap();
    *buffer = m
        .subscribe(
            key,
            Box::new(move |data| received.lock().unwrap().push_str(&data)),
        )
        .unwrap();
    drop(buffer);
    output
}

fn collect_after_open(
    m: &PtyManager,
    key: &str,
    program: &str,
    args: &[&str],
) -> Arc<Mutex<String>> {
    m.open(key, spec(program, args), PtyHooks::none()).unwrap();
    collect(m, key)
}

#[test]
fn runs_command_and_reports_exit() {
    let m = PtyManager::new();
    let (tx, rx) = mpsc::channel();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let received = bytes.clone();
    m.open(
        "k",
        spec("cmd.exe", &["/c", "echo hello"]),
        PtyHooks {
            on_bytes: Box::new(move |data| received.lock().unwrap().extend_from_slice(data)),
            on_exit: Box::new(move |code| tx.send(code).unwrap()),
        },
    )
    .unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Some(0));
    assert!(m
        .subscribe("k", Box::new(|_| {}))
        .unwrap()
        .contains("hello"));
    assert!(String::from_utf8_lossy(&bytes.lock().unwrap()).contains("hello"));
    assert!(!m.is_alive("k"));
}

#[test]
fn subscribe_returns_backlog() {
    let m = PtyManager::new();
    let (tx, rx) = mpsc::channel();
    m.open(
        "backlog",
        spec("cmd.exe", &["/c", "echo earlier"]),
        PtyHooks {
            on_bytes: Box::new(|_| {}),
            on_exit: Box::new(move |code| tx.send(code).unwrap()),
        },
    )
    .unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Some(0));
    assert!(m
        .subscribe("backlog", Box::new(|_| {}))
        .unwrap()
        .contains("earlier"));
}

#[test]
fn write_reaches_the_process() {
    let m = PtyManager::new();
    let out = collect_after_open(
        &m,
        "w",
        "powershell.exe",
        &[
            "-NoProfile",
            "-Command",
            "$l = [Console]::ReadLine(); Write-Output \"got:$l\"",
        ],
    );
    m.write("w", "abc\r\n").unwrap();
    wait_until(Duration::from_secs(10), || {
        out.lock().unwrap().contains("got:abc")
    });
    m.kill_all();
}

#[test]
fn kill_fires_on_exit_once_and_open_twice_errors() {
    let m = PtyManager::new();
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    m.open(
        "x",
        spec("cmd.exe", &[]),
        PtyHooks {
            on_bytes: Box::new(|_| {}),
            on_exit: Box::new(move |_| {
                n2.fetch_add(1, SeqCst);
            }),
        },
    )
    .unwrap();
    assert!(m.open("x", spec("cmd.exe", &[]), PtyHooks::none()).is_err());
    m.resize("x", 120, 40).unwrap();
    m.kill("x").unwrap();
    wait_until(Duration::from_secs(10), || n.load(SeqCst) == 1);
    assert!(!m.is_alive("x"));
    m.kill_all();
    assert_eq!(n.load(SeqCst), 1);
}

// S-TM-2
#[test]
fn forget_removes_a_running_pty_and_releases_its_process() {
    let m = PtyManager::new();
    let (tx, rx) = mpsc::channel();
    m.open(
        "forget",
        spec("cmd.exe", &["/D", "/Q"]),
        PtyHooks {
            on_bytes: Box::new(|_| {}),
            on_exit: Box::new(move |code| tx.send(code).unwrap()),
        },
    )
    .unwrap();
    assert!(m.is_alive("forget"));
    m.forget("forget").unwrap();
    assert!(!m.is_alive("forget"));
    let error = m.write("forget", "late").unwrap_err();
    assert_eq!(error.code(), ac_core::error::ErrorCode::PtyNotFound);
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    m.forget("forget").unwrap();
}
