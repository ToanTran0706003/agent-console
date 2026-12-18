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
    send_frame(pipe, response).await;
}

async fn send_frame(pipe: &mut DuplexStream, frame: Frame) {
    let (prefix, json) = termplex_host::protocol::encode(&frame).unwrap();
    pipe.write_all(&prefix).await.unwrap();
    pipe.write_all(&json).await.unwrap();
    pipe.write_all(&frame.body).await.unwrap();
}

#[test]
fn m34_opt_out_cannot_replace_a_pending_host_binding() {
    use crate::events::NullSink;
    use crate::pty::{PtyHooks, PtyManager, PtySpec};
    use crate::settings::SettingsService;

    let root = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let bindings = Arc::new(HostBindings::new(db.clone()));
    let epoch = bindings.reserve_epoch(0).unwrap();
    bindings.accept(epoch, Arc::new(AtomicBool::new(true)));
    let reserved = binding(epoch);
    bindings.put(&reserved).unwrap();
    let pty = PtyManager::with_settings(Arc::new(SettingsService::new(db, Arc::new(NullSink))));
    pty.configure_host(
        super::HostPaths {
            binary: root.path().join("unused-host.exe"),
            root: root.path().to_owned(),
        },
        bindings.clone(),
    )
    .unwrap();
    let error = pty
        .open_local(
            &reserved.key,
            PtySpec {
                program: root
                    .path()
                    .join("unused-shell.exe")
                    .to_string_lossy()
                    .into_owned(),
                args: vec![],
                cwd: root.path().to_owned(),
                env: vec![],
                env_remove: vec![],
                cols: 80,
                rows: 24,
            },
            PtyHooks::none(),
            EndMode::ShellExit,
        )
        .unwrap_err();
    assert_eq!(error.code(), crate::error::ErrorCode::HostUnavailable);
    assert_eq!(bindings.get(&reserved.key).unwrap(), Some(reserved));
}

#[test]
fn m34_hosted_backend_keeps_environment_and_bridges_packets() {
    use super::{read_frame, HostPaths};
    use crate::events::NullSink;
    use crate::model::SettingsPatch;
    use crate::pty::{PtyHooks, PtyManager, PtySpec};
    use crate::settings::SettingsService;
    use termplex_host::protocol::{ExitInfo, ExitReason, Guard, SignalKind};

    let root = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let bindings = Arc::new(HostBindings::new(db.clone()));
    let settings = Arc::new(SettingsService::new(db, Arc::new(NullSink)));
    let pty = PtyManager::with_settings(settings.clone());
    let missing_host = root.path().join("unused-host.exe");
    pty.configure_host(
        HostPaths {
            binary: missing_host,
            root: root.path().to_owned(),
        },
        bindings.clone(),
    )
    .unwrap();
    let spec = PtySpec {
        program: root
            .path()
            .join("fixture-shell.exe")
            .to_string_lossy()
            .into_owned(),
        args: vec!["--fixture".into()],
        cwd: root.path().to_owned(),
        env: vec![
            ("CLAUDE_CONFIG_DIR".into(), "account path".into()),
            ("remove_me".into(), "secret".into()),
        ],
        env_remove: vec!["REMOVE_ME".into()],
        cols: 80,
        rows: 24,
    };
    let mut terminal = settings.get().unwrap().terminal;
    terminal.keep_terminals_running = true;
    settings
        .set(SettingsPatch {
            terminal: Some(terminal),
            ..Default::default()
        })
        .unwrap();
    let epoch = bindings.reserve_epoch(0).unwrap();
    let cwd = spec.cwd.clone();
    let (printed, printed_rx) = mpsc::channel();
    let (client, server) = protocol_fixture(epoch, move |mut pipe| {
        runtime().block_on(async {
            let req = read_frame(&mut pipe).await.unwrap();
            let id = req.header.terminal.clone().unwrap();
            let Message::CreateOrAttach { spec: Some(spec), attach_only: false } = &req.header.message else {
                panic!("expected create");
            };
            assert_eq!(spec.cwd, cwd);
            assert_eq!(spec.program, cwd.join("fixture-shell.exe"));
            assert_eq!(spec.args, ["--fixture"]);
            assert_eq!(spec.env, [("CLAUDE_CONFIG_DIR".into(), "account path".into()), ("TERM".into(), "xterm-256color".into())]);
            assert_eq!(spec.env_remove, ["REMOVE_ME"]);
            assert_eq!((spec.cols, spec.rows, spec.end_mode), (80, 24, EndMode::ShellExit));
            reply(&mut pipe, req, Message::Attached { created: true, info: TerminalInfo {
                terminal: id.clone(), pid: 42, creation_time: 1, state: TerminalState::Running,
                cols: 80, rows: 24, seq: 0, unjobbed: false, history_error: false, live_descendants: false, exit: None,
            }}).await;
            let req = read_frame(&mut pipe).await.unwrap();
            assert!(matches!(req.header.message, Message::Subscribe { from_seq: 0 }));
            let subscription = 11;
            reply(&mut pipe, req, Message::Subscribed { subscription }).await;
            let event = |message, body| Frame { header: Header { id: 0, terminal: Some(id.clone()), epoch: None, message }, body };
            for (seq, byte) in [(1, 0xc3), (2, 0xa9)] {
                send_frame(&mut pipe, event(Message::Output { subscription, seq }, vec![byte])).await;
                let req = read_frame(&mut pipe).await.unwrap();
                assert!(matches!(req.header.message, Message::Ack { subscription: 11, seq: ack } if ack == seq));
                reply(&mut pipe, req, Message::Ok).await;
            }
            printed.send(()).unwrap();
            let req = read_frame(&mut pipe).await.unwrap();
            assert!(matches!(req.header.message, Message::Write { guard: Guard::None, expect_seq: None }));
            assert_eq!(req.body, b"x");
            reply(&mut pipe, req, Message::Written { bytes: 1 }).await;
            let exit = ExitInfo { code: Some(4), reason: ExitReason::Ended };
            let listed = |state, creation_time| Message::Listed { terminals: vec![TerminalInfo {
                terminal: id.clone(), pid: 42, creation_time,
                state, cols: 80, rows: 24, seq: 2, unjobbed: false, history_error: false,
                live_descendants: state == TerminalState::Ending,
                exit: (state == TerminalState::Exited).then(|| exit.clone()),
            }] };
            for wrong_identity in [true, false] {
                let req = read_frame(&mut pipe).await.unwrap();
                assert_eq!(req.header.terminal.as_deref(), Some(id.as_str()));
                assert!(matches!(req.header.message, Message::Signal { kind: SignalKind::End }));
                reply(&mut pipe, req, Message::Ok).await;
                if !wrong_identity {
                    // Admission succeeds but the job stays live until the caller times out and retries.
                    loop {
                        let req = read_frame(&mut pipe).await.unwrap();
                        if matches!(req.header.message, Message::Signal { kind: SignalKind::End }) {
                            assert_eq!(req.header.terminal.as_deref(), Some(id.as_str()));
                            reply(&mut pipe, req, Message::Ok).await;
                            break;
                        }
                        assert!(matches!(req.header.message, Message::List));
                        reply(&mut pipe, req, listed(TerminalState::Ending, 1)).await;
                    }
                }
                for state in [TerminalState::Ending, TerminalState::Exited] {
                    let req = read_frame(&mut pipe).await.unwrap();
                    assert!(matches!(req.header.message, Message::List));
                    let creation_time = if wrong_identity && state == TerminalState::Exited { 2 } else { 1 };
                    reply(&mut pipe, req, listed(state, creation_time)).await;
                }
            }
            send_frame(&mut pipe, event(Message::Exit { subscription, exit }, vec![])).await;
            let req = read_frame(&mut pipe).await.unwrap();
            assert!(matches!(req.header.message, Message::Unsubscribe { subscription: 11 }));
            reply(&mut pipe, req, Message::Ok).await;
            let req = read_frame(&mut pipe).await.unwrap();
            assert!(matches!(req.header.message, Message::Signal { kind: SignalKind::End }));
            reply(&mut pipe, req, Message::Ok).await;
            let req = read_frame(&mut pipe).await.unwrap();
            assert!(matches!(req.header.message, Message::Forget));
            reply(&mut pipe, req, Message::Ok).await;
            assert!(read_frame(&mut pipe).await.is_err());
        })
    });
    bindings.accept(epoch, client.state.active.clone());
    let client = Arc::new(client);
    pty.set_host_fixture(client.clone());
    let (exited, exited_rx) = mpsc::channel();
    let hooks = PtyHooks {
        on_exit: Box::new(move |code| exited.send(code).unwrap()),
        ..PtyHooks::none()
    };
    pty.open_local("fixture", spec, hooks, EndMode::ShellExit)
        .unwrap();
    assert!(pty.list()[0].hosted);
    printed_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(pty.output_seq("fixture"), Some(2));
    assert_eq!(pty.backlog_tail("fixture", 32).as_deref(), Some("é"));
    pty.write("fixture", "x").unwrap();
    let binding = bindings.get("fixture").unwrap().unwrap();
    assert!(pty.kill_if_alive("fixture").is_err());
    assert!(pty.is_alive("fixture"));
    assert_eq!(bindings.get("fixture").unwrap(), Some(binding.clone()));
    assert!(matches!(
        pty.kill_if_alive("fixture"),
        Err(crate::CoreError::Conflict(_))
    ));
    assert!(pty.is_alive("fixture"));
    assert_eq!(bindings.get("fixture").unwrap(), Some(binding));
    assert!(pty.kill_if_alive("fixture").unwrap());
    assert_eq!(
        exited_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        Some(4)
    );
    assert!(pty.exit_verified("fixture"));
    assert_eq!(
        bindings.get("fixture").unwrap().unwrap().phase,
        BindingPhase::Ended
    );
    pty.forget("fixture").unwrap();
    assert!(bindings.get("fixture").unwrap().is_none());
    client.detach();
    server.join().unwrap();
}

#[test]
fn m34_guarded_client_carries_classified_seq() {
    use crate::error::ErrorCode;
    use crate::sessions::{
        input_guard::{Delivery, Trackers},
        terminal::ActivityTracker,
    };
    use termplex_host::protocol::{ErrorKind, Guard};

    let key = "ready";
    let trackers = Trackers::default();
    let mut tracker = ActivityTracker::new(Duration::from_millis(1));
    tracker.hosted = Some(true);
    tracker.guard.output_seq = 41;
    tracker.guard.classify_idle();
    let stale = Delivery::capture(&trackers, key, &tracker.guard);
    tracker.guard.output_seq = 42;
    tracker.guard.classify_idle();
    let ready = Delivery::capture(&trackers, key, &tracker.guard);
    trackers.lock().unwrap().insert(key.into(), tracker);

    let (host, server) = protocol_fixture(7, |mut pipe| {
        runtime().block_on(async {
            let req = super::read_frame(&mut pipe).await.unwrap();
            assert!(matches!(
                req.header.message,
                Message::Write {
                    guard: Guard::NoPrompt,
                    expect_seq: Some(42)
                }
            ));
            assert_eq!(req.body, b"ready");
            assert_eq!(req.header.epoch, Some(7));
            reply(
                &mut pipe,
                req,
                Message::Refused {
                    reason: ErrorKind::UnseenOutput,
                },
            )
            .await;
            assert!(
                super::read_frame(&mut pipe).await.is_err(),
                "guarded input was replayed"
            );
        })
    });
    let refused = |error: crate::CoreError| error.code() == ErrorCode::InputRefusedPrompt;
    assert!(host
        .write_guarded(TERMINAL, &stale, b"stale")
        .is_err_and(refused));
    let result = host.write_guarded(TERMINAL, &ready, b"ready");
    host.detach();
    server.join().unwrap();
    assert!(result.is_err_and(refused));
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
    let (new, info, created) = reattach
        .create_bound(&next, key, spec(), &|| Ok(()))
        .unwrap();
    assert_eq!(new.terminal, reserved.terminal);
    assert_eq!(new.phase, BindingPhase::Attached);
    assert_eq!(info.pid, 20);
    assert!(!created);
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
