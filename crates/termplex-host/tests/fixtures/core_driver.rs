use ac_core::{
    events::NullSink,
    host_client::{HostBinding, HostBindings, HostPaths},
    model::{
        AddMode, AddProjectInput, AgentKind, CreateSessionInput, HostViewEvent, SessionMode,
        SettingsPatch,
    },
    pty::{PtyHooks, PtySpec},
    sessions::runtime::NoopRuntime,
    Core,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};

#[derive(Serialize, Deserialize)]
pub struct Control {
    pub hosted: bool,
    pub session: Option<String>,
    pub detached_counter: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub struct Ready {
    pub session: String,
    pub binding: Option<HostBinding>,
}

fn fixture_root(path: &Path) -> PathBuf {
    let root = path.canonicalize().unwrap();
    assert!(root.parent() == Some(std::env::temp_dir().canonicalize().unwrap().as_path()));
    assert!(root.join("driver.json").is_file());
    root
}

pub fn run() {
    let file = PathBuf::from(std::env::var_os("TERMPLEX_CRASH_FIXTURE").expect("fixture control"));
    assert_eq!(file.file_name().unwrap(), "driver.json");
    let root = fixture_root(file.parent().unwrap());
    let control: Control = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    super::until(|| root.join("driver.go").exists().then_some(()));
    let launch = control.session.is_none();
    let session = control.session.unwrap_or_else(|| {
        // Seed just the session row, then launch the native fixture through the real PTY manager.
        let core =
            Core::open_with_runtime(&root, Arc::new(NullSink), Arc::new(NoopRuntime)).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: root.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        core.sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Blank,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap()
            .id
    });
    let core = Core::open_with_host(
        &root,
        Arc::new(NullSink),
        HostPaths {
            root: root.clone(),
            // The fixture owns its prestarted host. A discovery failure must never launch a replacement.
            binary: root.join("unlaunchable-host.exe"),
        },
    )
    .unwrap();
    let mut terminal = core.settings.get().unwrap().terminal;
    terminal.keep_terminals_running = control.hosted;
    core.settings
        .set(SettingsPatch {
            terminal: Some(terminal),
            ..Default::default()
        })
        .unwrap();
    if launch {
        let spec = PtySpec {
            program: std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            args: fixture_args("m34_fixture_shell"),
            cwd: root.clone(),
            env: Vec::new(),
            env_remove: Vec::new(),
            cols: 80,
            rows: 24,
        };
        if control.hosted {
            core.pty
                .open_hosted_checked(&session, spec, PtyHooks::none(), &|| Ok(()))
                .unwrap();
        } else {
            core.pty.open(&session, spec, PtyHooks::none()).unwrap();
        }
        core.db.conn().execute(
            "INSERT INTO delivery(id,session_id,seq,run_token,state,text) VALUES('attempt',?1,1,'old-run','attempted','never-resend-fixture')",
            [&session],
        ).unwrap();
    } else {
        assert!(core.pty.is_hosted(&session), "same session must reattach");
        let attempt: String = core
            .db
            .conn()
            .query_row("SELECT state FROM delivery WHERE id='attempt'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(attempt, "attempted");
        if let Some(counter) = control.detached_counter {
            let (send, receive) = mpsc::channel();
            let view = core
                .host_view_open(
                    &session,
                    "0",
                    80,
                    24,
                    Box::new(move |event| send.send(event).is_ok()),
                )
                .unwrap();
            let mut snapshot = Vec::new();
            let mut gap = false;
            super::until(|| {
                match receive.recv_timeout(Duration::from_millis(100)) {
                    Ok(HostViewEvent::SnapshotChunk { bytes, seq, .. }) => {
                        snapshot.extend(bytes);
                        core.host_view_ack(&session, &view.subscription, &seq)
                            .unwrap();
                    }
                    Ok(HostViewEvent::DataGap { .. }) => gap = true,
                    Ok(HostViewEvent::SnapshotEnd { .. }) => return Some(()),
                    Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(error) => panic!("fixture viewer lost: {error}"),
                }
                None
            });
            let snapshot = String::from_utf8_lossy(&snapshot);
            assert!(
                gap || snapshot.contains(&format!("fixture-root-counter-{counter}-end")),
                "detached output missing from replay"
            );
            assert!(
                !snapshot.contains("never-resend-fixture"),
                "uncertain delivery was resent"
            );
            core.host_view_detach(&session, &view.subscription).unwrap();
        }
    }
    let binding = HostBindings::new(core.db.clone()).get(&session).unwrap();
    fs::write(
        root.join("ready.tmp"),
        serde_json::to_vec(&Ready {
            session: session.clone(),
            binding,
        })
        .unwrap(),
    )
    .unwrap();
    fs::rename(root.join("ready.tmp"), root.join("ready.json")).unwrap();
    loop {
        if root.join("stop").exists() {
            assert_eq!(core.host_stop_all_local(&[session]).unwrap(), 1);
            core.shutdown();
            return;
        }
        if root.join("quit").exists() {
            assert_eq!(core.running_work().kept_local_terminals, 1);
            core.shutdown();
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn fixture_args(name: &str) -> Vec<String> {
    ["--exact", name, "--ignored", "--nocapture"]
        .map(str::to_owned)
        .to_vec()
}

#[allow(clippy::zombie_processes)] // The fixture's parent owns and reaps the entire job.
pub fn shell() {
    let root = fixture_root(&std::env::current_dir().unwrap());
    writeln!(
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(root.join("spawn"))
            .unwrap(),
        "spawn"
    )
    .unwrap();
    let _child = Command::new(std::env::current_exe().unwrap())
        .args(fixture_args("m34_fixture_descendant"))
        .spawn()
        .unwrap();
    let input = root.join("received");
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            writeln!(
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&input)
                    .unwrap(),
                "{line}"
            )
            .unwrap();
        }
    });
    count(&root, "root");
}

pub fn descendant() {
    count(&fixture_root(&std::env::current_dir().unwrap()), "child");
}

fn count(root: &Path, name: &str) {
    let identity = super::identity_of_current_process();
    let marker = root.join(format!("{name}.identity"));
    let temporary = marker.with_extension("tmp");
    fs::write(&temporary, format!("{} {}", identity.0, identity.1)).unwrap();
    fs::rename(temporary, marker).unwrap();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(format!("{name}.counter")))
        .unwrap();
    for n in 1.. {
        if name == "root" && root.join("exit-root").exists() {
            return;
        }
        println!("fixture-{name}-counter-{n}-end");
        writeln!(file, "{n}").unwrap();
        file.flush().unwrap();
        thread::sleep(Duration::from_millis(50));
    }
}
