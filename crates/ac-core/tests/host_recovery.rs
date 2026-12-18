#![cfg(all(windows, feature = "testing"))]

use std::{io, path::Path, thread};

use ac_core::{
    events::NullSink,
    host_client::{BindingPhase, HostBinding, HostBindings},
    model::{
        AddMode, AddProjectInput, AgentKind, CreateSessionInput, HostViewEvent, Session,
        SessionMode, SessionState, SettingsPatch, TabKind, TabTarget,
    },
    pty::{PtyHooks, PtySpec},
    Core,
};
use std::sync::Arc;
use termplex_host::protocol::{
    decode, decode_lengths, encode, ErrorKind, ExitInfo, ExitReason, Frame, Message, SignalKind,
    TerminalInfo, TerminalState,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

enum Fixture {
    Run,
    DelayedEnd,
    FailFirstEnd,
    LoseCreate,
    Refused(ErrorKind),
    NoReply,
}

fn connection(mode: Fixture) -> (DuplexStream, thread::JoinHandle<Vec<Frame>>) {
    let (client, mut host) = tokio::io::duplex(64 * 1024);
    let worker = thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let mut requests = Vec::new();
                let mut terminals = std::collections::HashMap::<String, TerminalInfo>::new();
                let mut ending = std::collections::HashMap::<String, std::time::Instant>::new();
                let mut failed_end = false;
                loop {
                    let mut prefix = [0; 8];
                    match host.read_exact(&mut prefix).await {
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                        Err(e) => panic!("{e}"),
                    }
                    let (head, body) = decode_lengths(prefix).unwrap();
                    let mut header = vec![0; head];
                    let mut bytes = vec![0; body];
                    host.read_exact(&mut header).await.unwrap();
                    host.read_exact(&mut bytes).await.unwrap();
                    let request = decode(&header, bytes).unwrap();
                    let message = match &request.header.message {
                        Message::CreateOrAttach {
                            attach_only: false, ..
                        } if matches!(mode, Fixture::LoseCreate) => {
                            requests.push(request);
                            break;
                        }
                        Message::CreateOrAttach { attach_only, spec } => {
                            if matches!(mode, Fixture::NoReply) {
                                requests.push(request);
                                continue;
                            }
                            if let Fixture::Refused(reason) = mode {
                                let reply = Message::Refused { reason };
                                write_reply(&mut host, &request, reply).await.unwrap();
                                requests.push(request);
                                continue;
                            }
                            assert_eq!(spec.is_none(), *attach_only);
                            let info = TerminalInfo {
                                terminal: request.header.terminal.clone().unwrap(),
                                pid: 4242,
                                creation_time: 1,
                                state: TerminalState::Running,
                                cols: 80,
                                rows: 24,
                                seq: 0,
                                unjobbed: false,
                                history_error: false,
                                live_descendants: false,
                                exit: None,
                            };
                            terminals.insert(info.terminal.clone(), info.clone());
                            Message::Attached {
                                created: !attach_only,
                                info,
                            }
                        }
                        Message::Signal {
                            kind: SignalKind::End,
                        } => {
                            if matches!(mode, Fixture::FailFirstEnd) && !failed_end {
                                failed_end = true;
                                write_reply(
                                    &mut host,
                                    &request,
                                    Message::Refused {
                                        reason: ErrorKind::StillRunning,
                                    },
                                )
                                .await
                                .unwrap();
                                requests.push(request);
                                continue;
                            }
                            let info = terminals
                                .get_mut(request.header.terminal.as_ref().unwrap())
                                .unwrap();
                            if matches!(mode, Fixture::DelayedEnd) {
                                info.state = TerminalState::Ending;
                                ending.insert(info.terminal.clone(), std::time::Instant::now());
                            } else {
                                info.state = TerminalState::Exited;
                                info.exit = Some(ExitInfo {
                                    code: Some(0),
                                    reason: ExitReason::Ended,
                                });
                            }
                            Message::Ok
                        }
                        Message::List => {
                            for (id, started) in &ending {
                                if started.elapsed() >= std::time::Duration::from_secs(5) {
                                    let info = terminals.get_mut(id).unwrap();
                                    info.state = TerminalState::Exited;
                                    info.exit = Some(ExitInfo {
                                        code: Some(0),
                                        reason: ExitReason::Ended,
                                    });
                                }
                            }
                            Message::Listed {
                                terminals: terminals.values().cloned().collect(),
                            }
                        }
                        Message::Subscribe { .. } => Message::Subscribed {
                            subscription: request.header.id,
                        },
                        _ => Message::Ok,
                    };
                    let sent = write_reply(&mut host, &request, message).await;
                    if sent.is_err() {
                        requests.push(request);
                        break;
                    }
                    match request.header.message {
                        Message::Subscribe { from_seq } if from_seq > 0 => {
                            let output = ac_core::host_client::frame(
                                request.header.terminal.as_deref(),
                                request.header.epoch,
                                Message::Output {
                                    subscription: request.header.id,
                                    seq: from_seq + 1,
                                },
                                vec![0xc3, 0xa9],
                            );
                            let (prefix, header) = encode(&output).unwrap();
                            host.write_all(&prefix).await.unwrap();
                            host.write_all(&header).await.unwrap();
                            host.write_all(&output.body).await.unwrap();
                        }
                        _ => {}
                    }
                    requests.push(request);
                }
                requests
            })
    });
    (client, worker)
}

async fn write_reply(host: &mut DuplexStream, request: &Frame, message: Message) -> io::Result<()> {
    let mut reply = ac_core::host_client::frame(
        request.header.terminal.as_deref(),
        request.header.epoch,
        message,
        Vec::new(),
    );
    reply.header.id = request.header.id;
    let (prefix, header) = encode(&reply).unwrap();
    host.write_all(&prefix).await?;
    host.write_all(&header).await
}

fn open(path: &Path, pipe: Option<DuplexStream>) -> Core {
    Core::open_with_host_fixture(path, Arc::new(NullSink), pipe).unwrap()
}

fn enable(core: &Core, enabled: bool) {
    let mut terminal = core.settings.get().unwrap().terminal;
    terminal.keep_terminals_running = enabled;
    core.settings
        .set(SettingsPatch {
            terminal: Some(terminal),
            ..Default::default()
        })
        .unwrap();
}

fn launch(core: &Core, path: &Path) -> Session {
    let project = core
        .projects
        .add(AddProjectInput {
            path: path.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    launch_in(core, project.id)
}

fn launch_in(core: &Core, project_id: String) -> Session {
    core.sessions
        .create(CreateSessionInput {
            project_id,
            agent: AgentKind::Blank,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap()
}

fn binding(core: &Core, key: &str) -> HostBinding {
    HostBindings::new(core.db.clone())
        .get(key)
        .unwrap()
        .unwrap()
}

fn no_replay(requests: &[Frame]) {
    assert!(!requests.iter().any(|request| matches!(
        request.header.message,
        Message::Write { .. } | Message::Signal { .. } | Message::Forget
    )));
}

#[test]
fn m34_reopen_reattaches_reserved_binding() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::LoseCreate);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    let original = binding(&first, &session.id);
    assert_eq!(original.phase, BindingPhase::Reserved);
    drop(first);
    let original_requests = server.join().unwrap();
    assert_eq!(original_requests.len(), 1);
    assert!(matches!(
        original_requests[0].header.message,
        Message::CreateOrAttach {
            attach_only: false,
            ..
        }
    ));

    let (pipe, server) = connection(Fixture::Run);
    let second = open(root.path(), Some(pipe));
    assert_ne!(
        second.sessions.get(&session.id).unwrap().state,
        SessionState::Exited
    );
    assert!(second.pty.is_hosted(&session.id));
    assert_eq!(binding(&second, &session.id).terminal, original.terminal);
    drop(second);
    let requests = server.join().unwrap();
    let attach: Vec<_> = requests
        .iter()
        .filter(|request| {
            matches!(
                request.header.message,
                Message::CreateOrAttach {
                    attach_only: true,
                    spec: None
                }
            )
        })
        .collect();
    assert_eq!(attach.len(), 1);
    assert_eq!(
        attach[0].header.terminal.as_deref(),
        Some(original.terminal.as_str())
    );
    no_replay(&requests);
}
#[test]
fn m34_reattached_session_reports_live_state() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    first.shutdown();
    drop(first);
    no_replay(&server.join().unwrap());
    let (pipe, server) = connection(Fixture::Run);
    let reopened = open(root.path(), Some(pipe));
    assert!(matches!(
        reopened.sessions.get(&session.id).unwrap().state,
        SessionState::Working | SessionState::WaitingInput
    ));
    drop(reopened);
    no_replay(&server.join().unwrap());
}

#[test]
fn m34_quit_after_disabling_keep_ends_reattached_terminal() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    let original = binding(&first, &session.id);
    first.shutdown();
    drop(first);
    no_replay(&server.join().unwrap());
    let (pipe, server) = connection(Fixture::Run);
    let reopened = open(root.path(), Some(pipe));
    enable(&reopened, false);
    reopened.shutdown();
    assert_eq!(binding(&reopened, &session.id).phase, BindingPhase::Ended);
    drop(reopened);
    let requests = server.join().unwrap();
    assert!(requests
        .iter()
        .any(
            |request| request.header.terminal.as_deref() == Some(original.terminal.as_str())
                && matches!(
                    request.header.message,
                    Message::Signal {
                        kind: SignalKind::End
                    }
                )
        ));
}

#[test]
fn m34_quit_kept_count_and_unknown() {
    let temp = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let core = open(temp.path(), Some(pipe));
    enable(&core, true);
    let first = launch(&core, temp.path());
    launch_in(&core, first.project_id.clone());
    let chat = core
        .sessions
        .create(CreateSessionInput {
            project_id: first.project_id.clone(),
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET state='working' WHERE id=?1",
            [&chat.id],
        )
        .unwrap();
    let work = core.running_work();
    assert_eq!(work.sessions, 1);
    assert_eq!(work.kept_local_terminals, 2);
    assert_eq!(work.terminals, 0);
    assert!(!work.uncounted);
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET state='waiting_input' WHERE id=?1",
            [&chat.id],
        )
        .unwrap();
    core.shutdown();
    drop(core);
    no_replay(&server.join().unwrap());
    let unavailable = open(temp.path(), None);
    assert!(unavailable.running_work().uncounted);
}

#[test]
fn m34_stop_all_local_is_explicit_and_counted() {
    let temp = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let core = open(temp.path(), Some(pipe));
    enable(&core, true);
    let first = launch(&core, temp.path());
    let second = launch_in(&core, first.project_id.clone());
    let first_binding = binding(&core, &first.id);
    assert_eq!(core.host_stop_all_local(&[]).unwrap(), 0);
    assert_eq!(
        core.host_stop_all_local(&[first.id.clone(), first.id.clone()])
            .unwrap(),
        1
    );
    assert_eq!(binding(&core, &first.id).phase, BindingPhase::Ended);
    assert_eq!(binding(&core, &second.id).phase, BindingPhase::Attached);
    assert_eq!(core.host_stop_all_local(&[first.id]).unwrap(), 0);
    drop(core);
    let requests = server.join().unwrap();
    let ends: Vec<_> = requests
        .iter()
        .filter(|request| {
            matches!(
                request.header.message,
                Message::Signal {
                    kind: SignalKind::End
                }
            )
        })
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(
        ends[0].header.terminal.as_deref(),
        Some(first_binding.terminal.as_str())
    );
}

#[test]
fn m34_stop_all_local_waits_in_parallel() {
    let temp = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::DelayedEnd);
    let core = open(temp.path(), Some(pipe));
    enable(&core, true);
    let first = launch(&core, temp.path());
    let ids = vec![
        first.id,
        launch_in(&core, first.project_id.clone()).id,
        launch_in(&core, first.project_id).id,
    ];
    let start = std::time::Instant::now();
    assert_eq!(core.host_stop_all_local(&ids).unwrap(), 3);
    let elapsed = start.elapsed();
    eprintln!("parallel stop elapsed: {elapsed:?}");
    assert!(elapsed < std::time::Duration::from_secs(12));
    drop(core);
    let requests = server.join().unwrap();
    let first_end = requests
        .iter()
        .position(|request| {
            matches!(
                request.header.message,
                Message::Signal {
                    kind: SignalKind::End
                }
            )
        })
        .unwrap();
    assert!(requests[first_end..first_end + 3]
        .iter()
        .all(|request| matches!(
            request.header.message,
            Message::Signal {
                kind: SignalKind::End
            }
        )));
}

#[test]
fn m34_local_stop_partial_failure_retries_same_terminal() {
    let temp = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::FailFirstEnd);
    let core = open(temp.path(), Some(pipe));
    enable(&core, true);
    let first = launch(&core, temp.path());
    let ids = vec![first.id.clone(), launch_in(&core, first.project_id).id];
    assert_eq!(core.host_stop_all_local(&ids).unwrap(), 1);
    let remaining = core.pty.list_checked().unwrap();
    assert_eq!(remaining.len(), 1);
    let original = binding(&core, &remaining[0].id);
    assert_eq!(
        core.host_stop_all_local(&[remaining[0].id.clone()])
            .unwrap(),
        1
    );
    assert_eq!(binding(&core, &remaining[0].id).terminal, original.terminal);
    drop(core);
    let requests = server.join().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(
                |request| request.header.terminal.as_deref() == Some(&original.terminal)
                    && matches!(
                        request.header.message,
                        Message::Signal {
                            kind: SignalKind::End
                        }
                    )
            )
            .count(),
        2
    );
}

#[test]
fn m34_local_stop_refuses_changed_owner_before_any_end() {
    let temp = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let core = open(temp.path(), Some(pipe));
    enable(&core, true);
    let first = launch(&core, temp.path());
    let second = launch_in(&core, first.project_id.clone());
    core.db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:fixture','ssh','Fixture','fixture',1)").unwrap();
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET host_id='ssh:fixture' WHERE id=?1",
            [&second.id],
        )
        .unwrap();
    assert!(core
        .host_stop_all_local(&[first.id.clone(), second.id.clone()])
        .is_err());
    assert_eq!(binding(&core, &first.id).phase, BindingPhase::Attached);
    assert_eq!(binding(&core, &second.id).phase, BindingPhase::Attached);
    drop(core);
    no_replay(&server.join().unwrap());
}

#[test]
fn m34_shutdown_preserves_hosted_only() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    let worker = launch_in(&first, session.project_id.clone());
    let original = binding(&first, &session.id);
    let worker_binding = binding(&first, &worker.id);
    first
        .db
        .conn()
        .execute(
            "UPDATE sessions SET team_role='lead', state='working' WHERE id=?1",
            [&session.id],
        )
        .unwrap();
    first
        .db
        .conn()
        .execute(
            "UPDATE sessions SET team_role='worker', team_lead_id=?1, state='working' WHERE id=?2",
            [&session.id, &worker.id],
        )
        .unwrap();
    first.db.conn().execute(
        "INSERT INTO delivery(id,session_id,seq,run_token,state,text) VALUES('attempt',?1,1,'old-run','attempted','pending')",
        [&worker.id],
    ).unwrap();
    enable(&first, false);
    let (owned_exited, exit) = std::sync::mpsc::channel();
    first
        .pty
        .open(
            "owned",
            PtySpec {
                program: std::env::var("COMSPEC").unwrap(),
                args: vec!["/d".into(), "/q".into()],
                cwd: root.path().to_owned(),
                env: Vec::new(),
                env_remove: Vec::new(),
                cols: 80,
                rows: 24,
            },
            PtyHooks {
                on_exit: Box::new(move |code| {
                    let _ = owned_exited.send(code);
                }),
                ..PtyHooks::none()
            },
        )
        .unwrap();
    assert!(first.pty.is_alive("owned"));
    enable(&first, true);
    first.shutdown();
    exit.recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(!first.pty.is_alive("owned"));
    let cut: bool = first
        .db
        .conn()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.cut:' || ?1)",
            [&session.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!cut, "normal quit must not mark a hosted team lead stopped");
    assert_eq!(binding(&first, &session.id), original);
    drop(first);
    no_replay(&server.join().unwrap());

    let (pipe, server) = connection(Fixture::Run);
    let reopened = open(root.path(), Some(pipe));
    assert_eq!(reopened.pty.list()[0].pid, Some(4242));
    assert_eq!(binding(&reopened, &session.id).terminal, original.terminal);
    assert_eq!(
        binding(&reopened, &worker.id).terminal,
        worker_binding.terminal
    );
    assert!(reopened.pty.is_hosted(&worker.id));
    let attempt: String = reopened
        .db
        .conn()
        .query_row("SELECT state FROM delivery WHERE id='attempt'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(attempt, "attempted");
    drop(reopened);
    no_replay(&server.join().unwrap());
}

#[test]
fn m34_unknown_host_never_marks_exited() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    let original = binding(&first, &session.id);
    drop(first);
    server.join().unwrap();

    let inaccessible = open(root.path(), None);
    assert_eq!(
        inaccessible.sessions.get(&session.id).unwrap().state,
        SessionState::Disconnected
    );
    assert_eq!(binding(&inaccessible, &session.id), original);
    drop(inaccessible);

    for mode in [
        Fixture::Refused(ErrorKind::Unauthenticated),
        Fixture::Refused(ErrorKind::UnsupportedProtocol),
        Fixture::NoReply,
    ] {
        let (pipe, server) = connection(mode);
        let uncertain = open(root.path(), Some(pipe));
        assert_eq!(
            uncertain.sessions.get(&session.id).unwrap().state,
            SessionState::Disconnected
        );
        assert_eq!(binding(&uncertain, &session.id), original);
        drop(uncertain);
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(matches!(
            requests[0].header.message,
            Message::CreateOrAttach {
                attach_only: true,
                spec: None
            }
        ));
    }

    let (pipe, server) = connection(Fixture::Refused(ErrorKind::Missing));
    let missing = open(root.path(), Some(pipe));
    assert_eq!(
        missing.sessions.get(&session.id).unwrap().state,
        SessionState::Exited
    );
    assert_eq!(binding(&missing, &session.id).phase, BindingPhase::Ended);
    missing.pty.forget(&session.id).unwrap();
    assert!(HostBindings::new(missing.db.clone())
        .get(&session.id)
        .unwrap()
        .is_none());
    drop(missing);
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(matches!(
        requests[0].header.message,
        Message::CreateOrAttach {
            attach_only: true,
            spec: None
        }
    ));
    assert!(matches!(requests[1].header.message, Message::Forget));
}

#[test]
fn m34_reattaches_chat_associated_tab_without_touching_orphan() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let first = open(root.path(), Some(pipe));
    enable(&first, true);
    let session = launch(&first, root.path());
    let tab = first
        .tabs_open(TabTarget {
            session_id: session.id.clone(),
            kind: TabKind::Terminal,
            target: None,
            shell: Some("cmd".into()),
        })
        .unwrap()
        .active
        .unwrap();
    first
        .term_open(&tab, 80, 24, Box::new(|_| true), Box::new(|| {}))
        .unwrap();
    let key = format!("tab:{tab}");
    let terminal = binding(&first, &key).terminal;
    let orphan = binding(&first, &session.id);
    first
        .db
        .conn()
        .execute(
            "UPDATE sessions SET mode='chat', state='sleeping' WHERE id=?1",
            [&session.id],
        )
        .unwrap();
    drop(first);
    no_replay(&server.join().unwrap());

    let (pipe, server) = connection(Fixture::Run);
    let second = open(root.path(), Some(pipe));
    assert!(second.pty.is_hosted(&key));
    assert_eq!(binding(&second, &key).terminal, terminal);
    assert_eq!(binding(&second, &session.id), orphan);
    assert!(!second.pty.is_hosted(&session.id));
    second
        .term_open(&tab, 80, 24, Box::new(|_| true), Box::new(|| {}))
        .unwrap();
    drop(second);
    let requests = server.join().unwrap();
    let attaches: Vec<_> = requests
        .iter()
        .filter(|r| matches!(r.header.message, Message::CreateOrAttach { .. }))
        .collect();
    assert_eq!(attaches.len(), 1);
    assert_eq!(
        attaches[0].header.terminal.as_deref(),
        Some(terminal.as_str())
    );
    assert!(matches!(
        attaches[0].header.message,
        Message::CreateOrAttach {
            attach_only: true,
            spec: None
        }
    ));
    no_replay(&requests);
}

#[test]
fn m34_host_view_validates_seq() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let core = open(root.path(), Some(pipe));
    enable(&core, true);
    let session = launch(&core, root.path());
    for invalid in ["", "01", " 1", "-1", "1.2", "18446744073709551616"] {
        assert!(core
            .host_view_open(&session.id, invalid, 80, 24, Box::new(|_| true))
            .is_err());
    }
    let view = core
        .host_view_open(&session.id, "0", 80, 24, Box::new(|_| true))
        .unwrap();
    assert!(core
        .host_view_ack(&session.id, &view.subscription, "1")
        .is_err());
    assert!(core
        .host_view_ack(&session.id, &view.subscription, "1e0")
        .is_err());
    assert!(core.host_view_detach(&session.id, " 1").is_err());
    core.host_view_detach(&session.id, &view.subscription)
        .unwrap();
    drop(core);
    let requests = server.join().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|request| matches!(request.header.message, Message::Subscribe { .. }))
            .count(),
        2
    );
    assert!(!requests
        .iter()
        .any(|request| matches!(request.header.message, Message::Ack { .. })));
    assert_eq!(
        requests
            .iter()
            .filter(|request| matches!(request.header.message, Message::Unsubscribe { .. }))
            .count(),
        1
    );
    no_replay(&requests);
}

#[test]
fn m34_host_view_routes_ack_and_detach() {
    let root = tempfile::tempdir().unwrap();
    let (pipe, server) = connection(Fixture::Run);
    let core = open(root.path(), Some(pipe));
    enable(&core, true);
    let session = launch(&core, root.path());
    let terminal = binding(&core, &session.id).terminal;
    let subscribe = || {
        let (send, receive) = std::sync::mpsc::channel();
        let view = core
            .host_view_open(
                &session.id,
                "9007199254740993",
                80,
                24,
                Box::new(move |event| send.send(event).is_ok()),
            )
            .unwrap();
        assert_eq!(view.terminal, terminal);
        assert_eq!(
            receive
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap(),
            HostViewEvent::Output {
                terminal: terminal.clone(),
                subscription: view.subscription.clone(),
                seq: "9007199254740994".into(),
                bytes: vec![0xc3, 0xa9],
            }
        );
        view
    };
    let first = subscribe();
    let second = subscribe();
    assert_ne!(first.subscription, second.subscription);
    core.host_view_detach(&session.id, &first.subscription)
        .unwrap();
    core.host_view_ack(&session.id, &first.subscription, "9007199254740994")
        .unwrap();
    core.host_view_detach(&session.id, &first.subscription)
        .unwrap();
    core.host_view_ack(&session.id, &second.subscription, "9007199254740994")
        .unwrap();
    core.host_view_ack(&session.id, &second.subscription, "9007199254740994")
        .unwrap();
    core.host_view_detach(&session.id, &second.subscription)
        .unwrap();
    drop(core);
    let requests = server.join().unwrap();
    let ack = requests
        .iter()
        .filter_map(|request| match request.header.message {
            Message::Ack { subscription, seq } => Some((subscription.to_string(), seq)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(ack, [(second.subscription, 9_007_199_254_740_994)]);
    assert_eq!(
        requests
            .iter()
            .filter(|request| matches!(request.header.message, Message::Unsubscribe { .. }))
            .count(),
        2
    );
    no_replay(&requests);
}
