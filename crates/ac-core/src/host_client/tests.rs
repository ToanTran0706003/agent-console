use super::discovery::{check_identity, may_start, Presence};
use super::{BindingPhase, HostBinding, HostBindings, HostClient};
use crate::Db;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::Duration;
use termplex_host::protocol::{EndMode, Frame, Header, Message, Spec, TerminalInfo, TerminalState};
use tokio::io::{AsyncWriteExt, DuplexStream};

const TERMINAL: &str = "b3598e01-ac8d-4bae-9b75-0a8517753f21";

#[test]
fn m34_foreign_logon() {
    let root = tempfile::tempdir().unwrap();
    let manifest = termplex_host::security::HostManifest {
        protocol: 1,
        pid: 13,
        creation_time: 21,
        pipe: "private-pipe".into(),
        sid: "S-1-5-21-1".into(),
        data_root: root.path().to_path_buf(),
        logon_session_id: 8,
    };
    let mut app_opened = false;
    let outcome = check_identity(&manifest, root.path(), &manifest.sid, 9).map(|()| {
        app_opened = true;
    });
    assert!(outcome.is_err());
    assert!(!app_opened);
}

#[test]
fn m34_newer_protocol_never_falls_back() {
    assert!(may_start(2, Presence::Present, Presence::Present).is_err());
    assert!(!may_start(1, Presence::Missing, Presence::Present).unwrap());
    assert!(!may_start(1, Presence::Missing, Presence::Unknown).unwrap());
    assert!(!may_start(1, Presence::Unknown, Presence::Missing).unwrap());
    assert!(!may_start(1, Presence::Present, Presence::Missing).unwrap());
    assert!(may_start(1, Presence::Missing, Presence::Missing).unwrap());
}

#[test]
fn m34_simultaneous_start() {
    let bindings = HostBindings::new(Arc::new(Db::open_in_memory().unwrap()));
    let mut calls = Vec::new();
    let mut another_controller = 0;
    let (epoch, ()) = super::negotiate(&bindings, |claim| {
        calls.push(claim);
        match claim {
            None => Ok((another_controller, ())),
            Some(1) => {
                another_controller = 2;
                Err(super::replaced())
            }
            Some(epoch) => Ok((epoch, ())),
        }
    })
    .unwrap();
    assert_eq!(epoch, 3);
    assert_eq!(calls, [None, Some(1), None, Some(3)]);

    let mut attempts = 0;
    let outcome = super::negotiate(&bindings, |claim| match claim {
        None => Ok((epoch, ())),
        Some(_) => {
            attempts += 1;
            Err(super::replaced())
        }
    });
    assert!(outcome.is_err());
    assert_eq!(attempts, 2);
}

fn binding(epoch: u64) -> HostBinding {
    HostBinding {
        key: "session:test".into(),
        terminal: TERMINAL.into(),
        epoch,
        phase: BindingPhase::Reserved,
    }
}

fn protocol_fixture<F>(epoch: u64, serve: F) -> (HostClient, std::thread::JoinHandle<()>)
where
    F: FnOnce(DuplexStream) + Send + 'static,
{
    let (client, server) = tokio::io::duplex(128 * 1024);
    let mut client = HostClient::start(|| Ok(client)).unwrap();
    client.epoch = epoch;
    (client, std::thread::spawn(move || serve(server)))
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

async fn reply(pipe: &mut DuplexStream, request: Frame, message: Message) {
    let response = Frame {
        header: Header {
            message,
            epoch: None,
            ..request.header
        },
        body: Vec::new(),
    };
    let (prefix, json) = termplex_host::protocol::encode(&response).unwrap();
    pipe.write_all(&prefix).await.unwrap();
    pipe.write_all(&json).await.unwrap();
}

#[test]
fn m34_client_create_is_write_ahead() {
    let root = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let first = Arc::new(HostBindings::new(db.clone()));
    let key = "session:launch";
    let epoch = first.reserve_epoch(0).unwrap();
    let written = first.clone();
    let (launch, server) = protocol_fixture(epoch, move |mut pipe| {
        runtime().block_on(async {
            let req = super::read_frame(&mut pipe).await.unwrap();
            assert!(matches!(
                req.header.message,
                Message::CreateOrAttach {
                    spec: Some(_),
                    attach_only: false
                }
            ));
            let reserved = written.get(key).unwrap().unwrap();
            assert_eq!(reserved.phase, BindingPhase::Reserved);
            assert_eq!(req.header.terminal, Some(reserved.terminal));
            assert_eq!(req.header.epoch, Some(epoch));
            // Drop the pipe after the process is created, before the reply.
        })
    });
    first.accept(epoch, launch.state.active.clone());
    let spec = || Spec {
        program: "fixture-shell".into(),
        args: vec!["one".into(), "two three".into()],
        cwd: root.path().to_path_buf(),
        env: vec![("MODE".into(), "fixture".into())],
        env_remove: vec!["TOKEN".into()],
        cols: 80,
        rows: 24,
        end_mode: EndMode::ShellExit,
    };
    assert!(launch
        .create_bound(&first, key, spec(), &|| Ok(()))
        .is_err());
    let reserved = first.get(key).unwrap().expect("write-ahead binding");
    server.join().unwrap();
    assert_eq!(reserved.phase, BindingPhase::Reserved);

    let next = HostBindings::new(db);
    let epoch = next.reserve_epoch(epoch).unwrap();
    let uuid = reserved.terminal.clone();
    let (reattach, server) = protocol_fixture(epoch, move |mut pipe| {
        runtime().block_on(async {
            let req = super::read_frame(&mut pipe).await.unwrap();
            assert!(matches!(
                req.header.message,
                Message::CreateOrAttach {
                    spec: None,
                    attach_only: true
                }
            ));
            assert_eq!(req.header.terminal.as_deref(), Some(uuid.as_str()));
            let info = TerminalInfo {
                terminal: uuid,
                pid: 20,
                creation_time: 40,
                state: TerminalState::Running,
                cols: 80,
                rows: 24,
                seq: 0,
                unjobbed: false,
                history_error: false,
                live_descendants: false,
                exit: None,
            };
            reply(
                &mut pipe,
                req,
                Message::Attached {
                    info,
                    created: false,
                },
            )
            .await;
            // Keep the accepted connection live through the binding update.
            let _ = super::read_frame(&mut pipe).await;
        })
    });
    next.accept(epoch, reattach.state.active.clone());
    let (new, info) = reattach
        .create_bound(&next, key, spec(), &|| Ok(()))
        .unwrap();
    assert_eq!(new.terminal, reserved.terminal);
    assert_eq!(new.phase, BindingPhase::Attached);
    assert_eq!(info.pid, 20);
    assert_eq!(next.get(key).unwrap(), Some(new));
    reattach.detach();
    server.join().unwrap();
}

#[test]
fn m34_epoch_fresh_host() {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let original = HostBindings::new(db.clone());
    assert_eq!(original.reserve_epoch(6).unwrap(), 7);
    let next = HostBindings::new(db);
    assert_eq!(next.reserve_epoch(0).unwrap(), 8);
}

#[test]
fn m34_epoch_after_crash() {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let original = HostBindings::new(db.clone());
    assert_eq!(original.reserve_epoch(6).unwrap(), 7);
    let next = HostBindings::new(db);
    assert_eq!(next.reserve_epoch(8).unwrap(), 9);
    assert!(next.reserve_epoch(u64::MAX).is_err());
    assert!(next.reserve_epoch(u64::MAX - 1).is_err());
    assert_eq!(next.reserve_epoch(0).unwrap(), 10);
}

#[test]
fn m34_binding_takeover() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app.db");
    let db_a = Arc::new(Db::open(&path).unwrap());
    let db_b = Arc::new(Db::open(&path).unwrap());
    let a = HostBindings::new(db_a.clone());
    let b = Arc::new(HostBindings::new(db_b));
    let epoch_a = a.reserve_epoch(6).unwrap();
    assert_eq!(epoch_a, 7);
    let original = binding(epoch_a);
    let current_a = Arc::new(AtomicBool::new(true));
    a.accept(epoch_a, current_a.clone());
    a.put(&original).unwrap();

    let mut conn_a = db_a.conn();
    let tx = conn_a.transaction().unwrap();
    tx.execute(
        "UPDATE settings SET value_json=?1 WHERE key='terminal.host:session:test'",
        [serde_json::to_string(&HostBinding {
            phase: BindingPhase::Ended,
            ..original.clone()
        })
        .unwrap()],
    )
    .unwrap();
    let (begin, started) = mpsc::channel();
    let (send, finish) = mpsc::channel();
    let waiting = b.clone();
    let request = std::thread::spawn(move || {
        begin.send(()).unwrap();
        send.send(waiting.reserve_epoch(epoch_a)).unwrap();
    });
    started.recv().unwrap();
    assert!(matches!(
        finish.recv_timeout(Duration::from_millis(100)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    tx.rollback().unwrap();
    drop(conn_a);
    let epoch_b = finish
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .unwrap();
    request.join().unwrap();
    assert_eq!(epoch_b, 8);
    assert!(b.put(&binding(epoch_b)).is_err());
    b.accept(epoch_b, Arc::new(AtomicBool::new(true)));
    assert_eq!(b.get(&original.key).unwrap(), Some(original.clone()));
    let new = HostBinding {
        epoch: epoch_b,
        phase: BindingPhase::Attached,
        ..original.clone()
    };
    b.put(&new).unwrap();
    assert!(a.put(&original).is_err());
    assert!(a.remove(&original.key, epoch_a).is_err());
    assert_eq!(b.list().unwrap(), [new]);
}
