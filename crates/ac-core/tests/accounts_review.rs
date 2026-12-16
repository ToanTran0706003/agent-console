use ac_core::error::ErrorCode;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use ac_core::{
    accounts::forget_folder,
    events::{CoreEvent, EventSink, RecordingSink, SwitchAsk},
    model::*,
    sessions::runtime::{NoopRuntime, SessionRuntime},
    testing::TestRepo,
    Core,
};

/// An account as a sign-in leaves it: its login file is in its temp folder (empty, as nothing reads it), where the launch
/// guard looks for it by name (S-AC-17).
fn signed_in(account: Account) -> Account {
    let file = match account.provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
    };
    let dir = std::path::Path::new(account.config_dir.as_deref().unwrap());
    std::fs::write(dir.join(file), "").unwrap();
    account
}

// S-AC-3
#[test]
fn forget_folder_rejects_parent_components_and_the_root_itself() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("accounts");
    std::fs::create_dir(&root).unwrap();
    let marker = data.path().join("app-data");
    std::fs::write(&marker, "keep").unwrap();
    let mut account = Account {
        id: "a".into(),
        provider: Provider::Claude,
        label: "a".into(),
        config_dir: Some(root.join("..").to_string_lossy().into()),
        is_default: true,
        organization: None,
        last_authenticated_at: None,
        source: None,
        external_id: None,
    };
    forget_folder(&account, &root);
    assert!(
        marker.exists(),
        "forget_folder deleted app data through root/.."
    );
    account.config_dir = Some(root.to_string_lossy().into());
    forget_folder(&account, &root);
    assert!(root.is_dir(), "forget_folder deleted the accounts root");
    let child = root.join("acc-1");
    std::fs::create_dir(&child).unwrap();
    account.config_dir = Some(root.join(".").join("acc-1").to_string_lossy().into());
    forget_folder(&account, &root);
    assert!(child.is_dir(), "forget_folder accepted a dot component");
    account.config_dir = Some(child.to_string_lossy().into());
    forget_folder(&account, &root);
    assert!(
        !child.exists(),
        "forget_folder kept a direct isolated folder"
    );
}

// S-AC-3
#[test]
fn add_rejects_parent_components_even_when_the_folder_exists() {
    let data = ac_core::testing::temp_dir();
    let root = data.path().join("accounts");
    std::fs::create_dir(&root).unwrap();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    assert!(
        core.accounts
            .add(
                Provider::Claude,
                "unsafe",
                Some(&root.join("..").to_string_lossy())
            )
            .is_err(),
        "add accepted a config folder containing .."
    );
}

type Pause = (String, mpsc::Sender<()>, mpsc::Receiver<()>);

// S-AC-3
#[test]
fn orca_claude_add_does_not_select_and_codex_add_does() {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let root = data.path().join("accounts");
    let claude = core
        .accounts
        .add_isolated(Provider::Claude, "c@example.com", &root)
        .map(signed_in)
        .unwrap();
    assert!(
        !claude.is_default,
        "Claude add must leave System default selected"
    );
    let codex = core
        .accounts
        .add_isolated(Provider::Codex, "x@example.com", &root)
        .map(signed_in)
        .unwrap();
    assert!(codex.is_default, "Codex add must select the new account");
}

// S-AC-9
#[test]
fn orca_remove_selected_falls_back_to_virtual_system_default() {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let root = data.path().join("accounts");
    core.accounts
        .add_isolated(Provider::Codex, "first@example.com", &root)
        .map(signed_in)
        .unwrap();
    let selected = core
        .accounts
        .add_isolated(Provider::Codex, "second@example.com", &root)
        .map(signed_in)
        .unwrap();
    core.accounts.set_default(&selected.id).unwrap();
    core.remove_account(&selected.id).unwrap();
    assert!(
        core.accounts
            .default_for(Provider::Codex)
            .unwrap()
            .is_none(),
        "Removing the selection must never select another managed account"
    );
}

// S-AC-9
#[cfg(windows)]
#[test]
fn orca_folder_in_use_keeps_the_account_and_selection() {
    use std::os::windows::fs::OpenOptionsExt;
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let account = core
        .accounts
        .add_isolated(
            Provider::Codex,
            "work@example.com",
            &data.path().join("accounts"),
        )
        .map(signed_in)
        .unwrap();
    let locked = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .share_mode(0)
        .open(std::path::Path::new(account.config_dir.as_deref().unwrap()).join("locked"))
        .unwrap();
    assert!(core.remove_account(&account.id).is_err());
    assert!(core.accounts.get(&account.id).is_ok());
    assert_eq!(
        core.accounts
            .default_for(Provider::Codex)
            .unwrap()
            .unwrap()
            .id,
        account.id
    );
    drop(locked);
    core.remove_account(&account.id).unwrap();
}

// S-AC-1
#[test]
fn orca_migrates_legacy_system_records_and_session_references() {
    let data = tempfile::tempdir().unwrap();
    let db_path = data.path().join("legacy.sqlite");
    {
        let db = ac_core::db::Db::open(&db_path).unwrap();
        db.conn().execute_batch("INSERT INTO accounts(id,provider,label,config_dir,is_default) VALUES ('legacy','claude','Default',NULL,1); INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/p','folder','red','t'); INSERT INTO hosts(id,kind,name) VALUES ('local','local','pc'); INSERT INTO sessions(id,project_id,host_id,account_id,title,creature,agent,mode,state,created_at,updated_at) VALUES ('s','p','local','legacy','t','triton','claude','chat','sleeping','t','t');").unwrap();
    }
    let db = Arc::new(ac_core::db::Db::open(&db_path).unwrap());
    let accounts = ac_core::accounts::AccountService::new(db.clone());
    assert!(
        accounts.list().unwrap().is_empty(),
        "System default must be virtual, not a stored account"
    );
    let account: Option<String> = db
        .conn()
        .query_row("SELECT account_id FROM sessions WHERE id='s'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(account, None);
}

// S-AC-2 S-AC-9 S-AC-16
#[cfg(windows)]
#[tokio::test]
async fn orca_global_selection_changes_future_launches_but_not_running_agents() {
    let data = ac_core::testing::temp_dir();
    let repo = TestRepo::new();
    // System default's folders are temp folders, and a's and b's history is shared into them (S-AC-15)
    let stores = ac_core::testing::temp_dir();
    let primaries = [
        (Provider::Claude, stores.path().join("claude")),
        (Provider::Codex, stores.path().join("codex")),
    ];
    for (_, store) in &primaries {
        std::fs::create_dir_all(store).unwrap();
    }
    let core = Core::open_with_primaries(data.path(), RecordingSink::new(), &primaries).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let root = data.path().join("accounts");
    let a = core
        .accounts
        .add_isolated(Provider::Claude, "a@example.com", &root)
        .map(signed_in)
        .unwrap();
    let b = core
        .accounts
        .add_isolated(Provider::Claude, "b@example.com", &root)
        .map(signed_in)
        .unwrap();
    core.share_account_history().unwrap();
    let args = data.path().join("args.json");
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../fixtures/protocol/claude-steer.jsonl"
                )
                .into(),
            ),
            ("AC_FAKE_ARGS_LOG".into(), args.to_string_lossy().into()),
        ],
    );
    // what the next fake agent was started with; taken away, so the next launch is told from it
    let take_args = || async {
        tokio::time::timeout(Duration::from_secs(20), async {
            while !args.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the fake agent wrote its arguments");
        let taken: Vec<String> =
            serde_json::from_str(&std::fs::read_to_string(&args).unwrap()).unwrap();
        std::fs::remove_file(&args).unwrap();
        taken
    };
    core.accounts.select(Provider::Claude, Some(&a.id)).unwrap();
    let first = core
        .create_session(CreateSessionInput {
            project_id: project.id.clone(),
            ..Default::default()
        })
        .unwrap();
    core.chat.send(&first.id, "first", vec![], false).unwrap();
    take_args().await;
    // the conversation the agent made on a (the replay's `system` `init`)
    tokio::time::timeout(Duration::from_secs(20), async {
        while core.sessions.agent_ref(&first.id).unwrap().is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the agent reported its conversation");
    assert_eq!(
        core.sessions.get(&first.id).unwrap().account_id.as_deref(),
        Some(a.id.as_str())
    );
    core.accounts.select(Provider::Claude, Some(&b.id)).unwrap();
    assert!(core.chat.is_running(&first.id));
    assert_eq!(
        core.sessions.get(&first.id).unwrap().account_id.as_deref(),
        Some(a.id.as_str())
    );
    let second = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    core.chat.send(&second.id, "second", vec![], false).unwrap();
    take_args().await;
    assert_eq!(
        core.sessions.get(&second.id).unwrap().account_id.as_deref(),
        Some(b.id.as_str())
    );
    // Waking an existing session is also a new launch: the current provider selection wins, and the conversation made on
    // a goes on there (S-AC-16).
    core.chat.sleep(&first.id).unwrap();
    core.chat.wake(&first.id).unwrap();
    assert_eq!(
        core.sessions.get(&first.id).unwrap().account_id.as_deref(),
        Some(b.id.as_str())
    );
    let woke = take_args().await;
    assert!(
        woke.windows(2)
            .any(|pair| pair == ["--resume", "dea5d827-b15d-46c1-b66e-e9856b5b3f8f"]),
        "the wake on b must resume the conversation made on a: {woke:?}"
    );
    core.accounts.select(Provider::Claude, None).unwrap();
    core.chat.sleep(&first.id).unwrap();
    core.chat.wake(&first.id).unwrap();
    assert!(core.sessions.get(&first.id).unwrap().account_id.is_none());
    core.remove_account(&b.id).unwrap();
    assert!(
        core.chat.is_running(&first.id),
        "System default launch must survive removal of the previous account"
    );
    assert!(!core.chat.is_running(&second.id));
    core.chat.sleep(&first.id).unwrap();
}

// S-AC-9
#[tokio::test]
async fn removing_an_account_stops_pinned_and_default_agents_before_deleting_the_folder() {
    let data = ac_core::testing::temp_dir();
    let repo = TestRepo::new();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let account = core
        .accounts
        .add_isolated(Provider::Claude, "a", &data.path().join("accounts"))
        .map(signed_in)
        .unwrap();
    core.accounts.set_default(&account.id).unwrap();
    let folder = std::path::PathBuf::from(account.config_dir.as_ref().unwrap());
    let mut sessions = Vec::new();
    let mut logs = Vec::new();
    for (name, account_id) in [("pinned", Some(account.id.clone())), ("default", None)] {
        let log = folder.join(format!("{name}.jsonl"));
        core.chat.set_test_program(
            AgentKind::Claude,
            env!("CARGO_BIN_EXE_fake-agent").into(),
            vec![
                (
                    "AC_FAKE_FIXTURE".into(),
                    concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/../../fixtures/protocol/claude-steer.jsonl"
                    )
                    .into(),
                ),
                ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
            ],
        );
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id.clone(),
                name: Some(name.into()),
                account_id,
                ..Default::default()
            })
            .unwrap();
        core.chat.send(&session.id, "first", vec![], false).unwrap();
        assert!(core.chat.is_running(&session.id));
        sessions.push(session);
        logs.push(log);
    }
    tokio::time::timeout(Duration::from_secs(10), async {
        while !logs
            .iter()
            .all(|p| std::fs::read_to_string(p).is_ok_and(|s| s.contains("initialize")))
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    core.remove_account(&account.id).unwrap();
    for session in sessions {
        assert!(
            !core.chat.is_running(&session.id),
            "removed account still has a running agent"
        );
        assert_eq!(
            core.sessions.get(&session.id).unwrap().state,
            SessionState::Sleeping
        );
        assert_eq!(core.sessions.agent_ref(&session.id).unwrap(), None);
    }
    assert!(
        !folder.exists(),
        "login folder was not removed after stopping its agents"
    );
}

#[derive(Default)]
struct PauseAccountRemoval(Mutex<Option<Pause>>);

impl EventSink for PauseAccountRemoval {
    fn emit(&self, event: CoreEvent) {
        if let CoreEvent::SessionChanged(session) = event {
            let pause = {
                let mut slot = self.0.lock().unwrap();
                if session.state == SessionState::Sleeping
                    && slot.as_ref().is_some_and(|p| p.0 == session.id)
                {
                    slot.take()
                } else {
                    None
                }
            };
            if let Some((_, entered, release)) = pause {
                entered.send(()).unwrap();
                release.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        }
    }
}

// S-AC-9
#[test]
fn removal_refuses_send_wake_and_terminal_launch_on_the_leaving_account() {
    let data = ac_core::testing::temp_dir();
    let sink = Arc::new(PauseAccountRemoval::default());
    let core = Arc::new(
        Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap(),
    );
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(
                data.path().join("missing-cli.exe").to_string_lossy().into(),
            )),
            ..Default::default()
        })
        .unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: data.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let account = core
        .accounts
        .add_isolated(Provider::Claude, "removing", &data.path().join("accounts"))
        .map(signed_in)
        .unwrap();
    core.accounts.set_default(&account.id).unwrap();
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/protocol/claude-steer.jsonl"
            )
            .into(),
        )],
    );
    let mut sessions = Vec::new();
    for name in ["first", "second"] {
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id.clone(),
                name: Some(name.into()),
                ..Default::default()
            })
            .unwrap();
        core.chat.send(&session.id, "first", vec![], false).unwrap();
        sessions.push(session);
    }
    let terminal = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *sink.0.lock().unwrap() = Some((sessions[1].id.clone(), entered_tx, release_rx));
    let removing_core = core.clone();
    let account_id = account.id.clone();
    let removing = std::thread::spawn(move || removing_core.remove_account(&account_id));
    entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    // The first session's sleep has released its operation lock; the second keeps removal paused.
    let wake = core.chat.wake(&sessions[0].id);
    let send = core
        .chat
        .send(&sessions[0].id, "racing send", vec![], false);
    let terminal_launch = core.wake_session(&terminal.id);
    release_tx.send(()).unwrap();
    let removed = removing.join().unwrap();
    core.shutdown();
    assert!(
        matches!(&wake, Err(ac_core::CoreError::Coded { code: ErrorCode::AccountRemoving, detail } ) if detail.contains("being removed")),
        "wake must reject the leaving account: {wake:?}"
    );
    assert!(
        matches!(&send, Err(ac_core::CoreError::Coded { code: ErrorCode::AccountRemoving, detail } ) if detail.contains("being removed")),
        "send must reject the leaving account: {send:?}"
    );
    assert!(
        matches!(&terminal_launch, Err(ac_core::CoreError::Coded { code: ErrorCode::AccountRemoving, detail } ) if detail.contains("being removed")),
        "terminal launch must reject the leaving account: {terminal_launch:?}"
    );
    removed.unwrap();
    assert!(core.accounts.get(&account.id).is_err());
}

/// The set-up of the S-AC-16 tests: System default's folders are temp folders (the history stores), a folder project, and
/// two Claude accounts a and b made under `<data>/accounts`, whose history is shared into the store when `shared`.
struct Switch {
    core: Core,
    sink: Arc<RecordingSink>,
    store: std::path::PathBuf,
    project: Project,
    a: Account,
    b: Account,
    dir: ac_core::testing::TestDir,
}

impl Drop for Switch {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

/// The fake agent's one-turn replay: no permission asked, the turn ends with its result.
const ONE_TURN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/protocol/claude-partial.jsonl"
);
/// The conversation the replay reports (`system` `init`).
const ONE_TURN_CONVERSATION: &str = "ebf02a05-4f53-4020-a708-5c7589d6700f";

impl Switch {
    fn new(shared: bool) -> Switch {
        let dir = ac_core::testing::temp_dir();
        let store = dir.path().join("primary-claude");
        let codex_store = dir.path().join("primary-codex");
        let project_dir = dir.path().join("project");
        for folder in [&store, &codex_store, &project_dir] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let sink = RecordingSink::new();
        let core = Core::open_with_primaries(
            &dir.path().join("data"),
            sink.clone(),
            &[
                (Provider::Claude, store.clone()),
                (Provider::Codex, codex_store),
            ],
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: project_dir.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let root = dir.path().join("data").join("accounts");
        let a = core
            .accounts
            .add_isolated(Provider::Claude, "a@example.com", &root)
            .map(signed_in)
            .unwrap();
        let b = core
            .accounts
            .add_isolated(Provider::Claude, "b@example.com", &root)
            .map(signed_in)
            .unwrap();
        if shared {
            core.share_account_history().unwrap();
        }
        Switch {
            core,
            sink,
            store,
            project,
            a,
            b,
            dir,
        }
    }

    /// The fake agent for the next chat launches, with `env` beside the one-turn replay.
    fn agent(&self, env: &[(&str, &std::path::Path)]) {
        let mut all = vec![("AC_FAKE_FIXTURE".to_owned(), ONE_TURN.to_owned())];
        all.extend(
            env.iter()
                .map(|(name, value)| (name.to_string(), value.to_string_lossy().into_owned())),
        );
        self.core.chat.set_test_program(
            AgentKind::Claude,
            env!("CARGO_BIN_EXE_fake-agent").into(),
            all,
        );
    }

    fn session(&self, name: &str, mode: SessionMode) -> Session {
        self.core
            .create_session(CreateSessionInput {
                project_id: self.project.id.clone(),
                name: Some(name.into()),
                agent: AgentKind::Claude,
                mode,
                ..Default::default()
            })
            .unwrap()
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }

    /// Sleeps a terminal session and waits for its PTY to end, which a sleep does not wait for.
    fn sleep_terminal(&self, id: &str) {
        self.core.sleep_session(id).unwrap();
        wait_until("the terminal's PTY ended", || !self.core.pty.is_alive(id));
    }

    /// Claude terminal sessions start the fake agent, which waits for input and writes its arguments into `args`. No
    /// CLAUDE_CONFIG_DIR: a launch on a managed account refuses one in the launch settings.
    fn terminal_agent(&self, args: &std::path::Path) {
        let gate = self.file("gate.jsonl");
        std::fs::write(
            &gate,
            r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#,
        )
        .unwrap();
        let mut launch = self.core.settings.get().unwrap().agents_launch;
        launch.claude.env = vec![
            (
                "AC_FAKE_FIXTURE".into(),
                gate.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_ARGS_LOG".into(),
                args.to_string_lossy().into_owned(),
            ),
        ];
        self.core
            .settings
            .set(SettingsPatch {
                claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
    }

    /// A Claude terminal session running on the current choice, and the conversation it started.
    fn running_terminal(&self, name: &str) -> (Session, String) {
        let args = self.file(&format!("{name}.args.json"));
        self.terminal_agent(&args);
        let session = self.session(name, SessionMode::Terminal);
        let first = take_args(&args);
        let id = value_of(&first, "--session-id")
            .unwrap_or_else(|| panic!("{name} must name its conversation: {first:?}"));
        assert!(self.core.pty.is_alive(&session.id), "{name} runs");
        (session, id)
    }

    /// The CLI wrote the conversation's transcript into the store.
    fn transcript(&self, conversation: &str) {
        let file = self
            .store
            .join("projects")
            .join("x")
            .join(format!("{conversation}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{}\n").unwrap();
    }

    /// The terminal's process as it is now (a restart makes a new one), or `None` when none runs.
    fn pty_of(&self, id: &str) -> Option<(Option<u32>, String)> {
        self.core
            .pty
            .list()
            .into_iter()
            .find(|info| info.id == id)
            .map(|info| (info.pid, info.started_at))
    }

    fn account_of(&self, id: &str) -> Option<String> {
        self.core.sessions.get(id).unwrap().account_id
    }

    /// Review requests emitted before any session is stopped.
    fn asks(&self) -> Vec<SwitchAsk> {
        self.sink
            .events()
            .into_iter()
            .filter_map(|event| match event {
                CoreEvent::AccountSwitchReview(review) => Some(review.review),
                _ => None,
            })
            .collect()
    }

    fn notices(&self, id: &str) -> Vec<String> {
        ac_core::testing::transcript_items(&self.core.sessions, id)
            .into_iter()
            .filter_map(|item| match item.event {
                ac_core::agents::event::AgentEvent::Notice { text } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// Two Codex accounts made under `<data>/accounts`; their history is not shared yet.
    fn codex_accounts(&self) -> (Account, Account) {
        let root = self.dir.path().join("data").join("accounts");
        let add = |label: &str| {
            self.core
                .accounts
                .add_isolated(Provider::Codex, label, &root)
                .map(signed_in)
                .unwrap()
        };
        (add("ca@example.com"), add("cb@example.com"))
    }

    /// A Codex terminal session running on the current Codex choice. It starts the fake agent, which waits for input and
    /// writes its arguments into `args` and its CODEX_HOME into `env` (`AC_FAKE_ENV_JSON`, which reads CODEX_HOME alone).
    fn codex_terminal(&self, name: &str, args: &std::path::Path, env: &std::path::Path) -> Session {
        let gate = self.file("gate.jsonl");
        std::fs::write(
            &gate,
            r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#,
        )
        .unwrap();
        let mut launch = self.core.settings.get().unwrap().agents_launch;
        launch.codex.env = [
            ("AC_FAKE_FIXTURE", gate.as_path()),
            ("AC_FAKE_ARGS_LOG", args),
            ("AC_FAKE_ENV_JSON", env),
        ]
        .map(|(name, value)| (name.into(), value.to_string_lossy().into_owned()))
        .into();
        self.core
            .settings
            .set(SettingsPatch {
                codex_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
        let session = self
            .core
            .create_session(CreateSessionInput {
                project_id: self.project.id.clone(),
                name: Some(name.into()),
                agent: AgentKind::Codex,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        assert!(self.core.pty.is_alive(&session.id), "{name} runs");
        session
    }

    /// A rollout as Codex writes it under `home`: its first line is the session_meta of thread `id` in folder `cwd`.
    /// Modified `at`.
    fn rollout(
        &self,
        home: &std::path::Path,
        name: &str,
        id: &str,
        cwd: &std::path::Path,
        at: std::time::SystemTime,
    ) {
        let file = home
            .join("sessions")
            .join("2026")
            .join("12")
            .join("10")
            .join(format!("rollout-{name}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let meta = serde_json::json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd}});
        std::fs::write(&file, format!("{meta}\n{{}}\n")).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
}

/// The CODEX_HOME the fake agent was started with (`AC_FAKE_ENV_JSON`); the file is taken away.
fn take_codex_home(file: &std::path::Path) -> Option<String> {
    wait_until("the fake agent wrote its environment", || file.exists());
    let env: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    std::fs::remove_file(file).unwrap();
    env["codex"].as_str().map(str::to_owned)
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The arguments the fake agent was started with (`AC_FAKE_ARGS_LOG`); the file is taken away.
fn take_args(file: &std::path::Path) -> Vec<String> {
    wait_until("the fake agent wrote its arguments", || file.exists());
    let args = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    std::fs::remove_file(file).unwrap();
    args
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == flag && pair[1] == value)
}

fn value_of(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

/// A chat on a: its first turn ran there and it sleeps, with the conversation named `conversation-made-on-a`.
fn chat_made_on_a(s: &Switch) -> Session {
    s.agent(&[("AC_FAKE_LOOP", std::path::Path::new("1"))]);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let session = s.session("made on a", SessionMode::Chat);
    s.core
        .chat
        .send(&session.id, "first", vec![], false)
        .unwrap();
    wait_until("the first turn ended", || {
        s.core.sessions.get(&session.id).unwrap().state == SessionState::WaitingInput
    });
    s.core.chat.sleep(&session.id).unwrap();
    s.core
        .sessions
        .set_agent_ref(&session.id, "conversation-made-on-a")
        .unwrap();
    assert_eq!(
        s.core
            .sessions
            .get(&session.id)
            .unwrap()
            .account_id
            .as_deref(),
        Some(s.a.id.as_str())
    );
    session
}

// S-AC-16: audit proof 1's set-up with both accounts sharing their history. A sleeping chat made its conversation on a;
// the choice moves to b; its wake starts on b, resuming that conversation, and the transcript says "Now on b". The CLI
// rewrote b's prompt history (`history.jsonl`) apart from the store's: b still sees the conversations.
#[cfg(windows)]
#[test]
fn a_wake_on_another_account_resumes_and_says_so() {
    let s = Switch::new(true);
    let session = chat_made_on_a(&s);
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let prompts = std::path::Path::new(s.b.config_dir.as_deref().unwrap()).join("history.jsonl");
    std::fs::remove_file(&prompts).unwrap();
    std::fs::write(
        &prompts, "{}
",
    )
    .unwrap();
    let args = s.file("wake.args.json");
    s.agent(&[
        ("AC_FAKE_LOOP", std::path::Path::new("1")),
        ("AC_FAKE_ARGS_LOG", &args),
    ]);
    s.core.chat.wake(&session.id).unwrap();
    let args = take_args(&args);
    assert!(
        has_pair(&args, "--resume", "conversation-made-on-a"),
        "the wake on b must resume the conversation made on a: {args:?}"
    );
    assert_eq!(
        s.core
            .sessions
            .get(&session.id)
            .unwrap()
            .account_id
            .as_deref(),
        Some(s.b.id.as_str())
    );
    assert!(
        s.notices(&session.id)
            .contains(&"notice.account_now|b@example.com".to_owned()),
        "the transcript must say Now on b: {:?}",
        s.notices(&session.id)
    );
}

// S-AC-16: the same wake when the accounts keep their own history: b cannot see the conversation, so the agent starts a
// new one, and the transcript says why.
#[test]
fn a_wake_on_an_unshared_account_starts_fresh_and_says_so() {
    let s = Switch::new(false);
    let session = chat_made_on_a(&s);
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let args = s.file("wake.args.json");
    s.agent(&[
        ("AC_FAKE_LOOP", std::path::Path::new("1")),
        ("AC_FAKE_ARGS_LOG", &args),
    ]);
    s.core.chat.wake(&session.id).unwrap();
    let args = take_args(&args);
    assert!(
        !args.iter().any(|arg| arg == "--resume"),
        "b cannot see a's conversation: {args:?}"
    );
    assert!(
        s.notices(&session.id)
            .contains(&"notice.account_fresh|b@example.com".to_owned()),
        "the transcript must say the agent starts fresh on b: {:?}",
        s.notices(&session.id)
    );
}

// DC-68: busy and idle chats stop together only after approval.
#[cfg(windows)]
#[test]
fn approving_a_switch_stops_idle_and_busy_chats() {
    let s = Switch::new(true);
    let one = std::path::Path::new("1");
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    s.agent(&[("AC_FAKE_LOOP", one)]);
    let idle = s.session("idle", SessionMode::Chat);
    s.core.chat.send(&idle.id, "first", vec![], false).unwrap();
    wait_until("the idle chat's turn ended", || {
        s.core.sessions.get(&idle.id).unwrap().state == SessionState::WaitingInput
    });
    let gate = s.file("busy.gate");
    s.agent(&[("AC_FAKE_LOOP", one), ("AC_FAKE_STDIN_GATE", &gate)]);
    let busy = s.session("busy", SessionMode::Chat);
    s.core.chat.send(&busy.id, "first", vec![], false).unwrap();
    wait_until("the busy chat's agent holds its turn", || gate.exists());
    assert_eq!(
        s.core.sessions.get(&busy.id).unwrap().state,
        SessionState::Working
    );
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let review = s.asks().pop().unwrap();
    assert_eq!(review.sessions.len(), 2);
    assert!(s.core.chat.is_running(&idle.id) && s.core.chat.is_running(&busy.id));
    let offer = s
        .core
        .account_switch_confirm(&review.id, true)
        .unwrap()
        .unwrap();
    assert_eq!(offer.sessions.len(), 2);
    assert_eq!(
        s.core.sessions.agent_ref(&idle.id).unwrap().as_deref(),
        Some(ONE_TURN_CONVERSATION)
    );
    assert!(!s.core.chat.is_running(&idle.id) && !s.core.chat.is_running(&busy.id));
    for session in [&idle, &busy] {
        assert_eq!(
            s.core.sessions.get(&session.id).unwrap().state,
            SessionState::Sleeping
        );
        assert_eq!(s.account_of(&session.id).as_deref(), Some(s.a.id.as_str()));
    }
}

// S-AC-16: a local Claude terminal session starts with a conversation id Termplex chose and records it; its next start
// resumes that conversation when the store has its transcript, and starts a new one under a new id when it does not.
#[test]
fn a_claude_terminal_records_its_conversation_and_resumes_it() {
    let s = Switch::new(false);
    let gate = s.file("gate.jsonl");
    std::fs::write(
        &gate,
        r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#,
    )
    .unwrap();
    let args = s.file("terminal.args.json");
    let mut launch = s.core.settings.get().unwrap().agents_launch;
    launch.claude.env = vec![
        (
            "AC_FAKE_FIXTURE".into(),
            gate.to_string_lossy().into_owned(),
        ),
        (
            "AC_FAKE_ARGS_LOG".into(),
            args.to_string_lossy().into_owned(),
        ),
        // System default's folder, named here: the machine's own CLAUDE_CONFIG_DIR never reaches the fake agent
        (
            "CLAUDE_CONFIG_DIR".into(),
            s.store.to_string_lossy().into_owned(),
        ),
    ];
    s.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            agents_launch: Some(launch),
            ..Default::default()
        })
        .unwrap();
    let session = s.session("terminal", SessionMode::Terminal);
    let first = take_args(&args);
    let id = value_of(&first, "--session-id")
        .unwrap_or_else(|| panic!("the first start must name its conversation: {first:?}"));
    assert_eq!(
        s.core.sessions.agent_ref(&session.id).unwrap().as_deref(),
        Some(id.as_str())
    );
    // the CLI wrote the conversation's transcript into the store
    let transcript = s
        .store
        .join("projects")
        .join("x")
        .join(format!("{id}.jsonl"));
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(&transcript, "{}\n").unwrap();
    s.sleep_terminal(&session.id);
    s.core.wake_session(&session.id).unwrap();
    let again = take_args(&args);
    assert!(has_pair(&again, "--resume", &id), "{again:?}");
    assert!(!again.iter().any(|arg| arg == "--session-id"), "{again:?}");
    // no transcript: a new conversation under a new id
    std::fs::remove_file(&transcript).unwrap();
    s.sleep_terminal(&session.id);
    s.core.wake_session(&session.id).unwrap();
    let fresh = take_args(&args);
    let new = value_of(&fresh, "--session-id").unwrap_or_else(|| {
        panic!("a start with no transcript names a new conversation: {fresh:?}")
    });
    assert_ne!(new, id);
    assert!(!fresh.iter().any(|arg| arg == "--resume"), "{fresh:?}");
    assert_eq!(
        s.core.sessions.agent_ref(&session.id).unwrap().as_deref(),
        Some(new.as_str())
    );
    s.core.sleep_session(&session.id).unwrap();
}

// DC-68: the approved set includes both resumable and fresh sessions. Nothing starts automatically.
#[cfg(windows)]
#[test]
fn switch_offers_only_stopped_sessions_and_resumes_only_the_selection() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (moved, conversation) = s.running_terminal("moved");
    let (stays, _) = s.running_terminal("stays");
    s.transcript(&conversation);
    let before = s.pty_of(&moved.id);
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let question = s.asks().pop().unwrap();
    assert_eq!(question.sessions.len(), 2);
    assert_eq!(before, s.pty_of(&moved.id));
    let offer = s
        .core
        .account_switch_confirm(&question.id, true)
        .unwrap()
        .unwrap();
    assert!(offer
        .sessions
        .iter()
        .any(|x| x.session_id == moved.id && x.resumes));
    assert!(offer
        .sessions
        .iter()
        .any(|x| x.session_id == stays.id && !x.resumes));
    assert!(!s.core.pty.is_alive(&moved.id) && !s.core.pty.is_alive(&stays.id));
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Claude)
            .unwrap()
            .unwrap()
            .id,
        s.b.id
    );
    let args = s.file("restart.args.json");
    s.terminal_agent(&args);
    s.core
        .account_switch_answer(&offer.id, vec![moved.id.clone(), moved.id.clone()], false)
        .unwrap();
    assert!(has_pair(&take_args(&args), "--resume", &conversation));
    assert_eq!(s.account_of(&moved.id).as_deref(), Some(s.b.id.as_str()));
    assert!(!s.core.pty.is_alive(&stays.id));
    assert_eq!(s.account_of(&stays.id).as_deref(), Some(s.a.id.as_str()));
    assert!(s
        .core
        .account_switch_answer(&offer.id, vec![stays.id.clone()], false)
        .is_err());
}

#[cfg(windows)]
#[test]
fn switch_cancellation_and_stale_reviews_leave_processes_alone() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (session, _) = s.running_terminal("one");
    let before = s.pty_of(&session.id);
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let first = s.asks().pop().unwrap();
    s.core.select_account(Provider::Claude, None).unwrap();
    let second = s.asks().pop().unwrap();
    assert!(s.core.account_switch_confirm(&first.id, true).is_err());
    assert!(s
        .core
        .account_switch_confirm(&second.id, false)
        .unwrap()
        .is_none());
    assert!(s.core.account_switch_confirm(&second.id, true).is_err());
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let third = s.asks().pop().unwrap();
    let (other, _) = s.running_terminal("two");
    assert!(s.core.account_switch_confirm(&third.id, true).is_err());
    assert_eq!(s.pty_of(&session.id), before);
    assert!(s.core.pty.is_alive(&other.id));
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Claude)
            .unwrap()
            .unwrap()
            .id,
        s.a.id
    );
}

#[cfg(windows)]
#[test]
fn failed_session_save_blocks_selection_and_no_resume_is_offered() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (session, _) = s.running_terminal("refuse");
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let review = s.asks().pop().unwrap();
    s.core.db.conn().execute_batch("CREATE TRIGGER block_sleep BEFORE UPDATE OF state ON sessions BEGIN SELECT RAISE(FAIL, 'test failed save'); END;").unwrap();
    assert!(s.core.account_switch_confirm(&review.id, true).is_err());
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Claude)
            .unwrap()
            .unwrap()
            .id,
        s.a.id
    );
    assert!(s
        .core
        .account_switch_answer(&review.id, vec![session.id], false)
        .is_err());
}

#[cfg(windows)]
#[test]
fn codex_review_preserves_a_unique_thread_and_leaves_claude_running() {
    let s = Switch::new(true);
    let (a, b) = s.codex_accounts();
    s.core.share_account_history().unwrap();
    s.core.select_account(Provider::Codex, Some(&a.id)).unwrap();
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (other, _) = s.running_terminal("other");
    let (args, env) = (s.file("approval.args.json"), s.file("approval.env.json"));
    let session = s.codex_terminal("approval", &args, &env);
    assert!(s
        .core
        .add_isolated_account(Provider::Codex, "pending")
        .is_err());
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Codex)
            .unwrap()
            .unwrap()
            .id,
        a.id
    );
    take_args(&args);
    take_codex_home(&env);
    s.rollout(
        &s.dir.path().join("primary-codex"),
        "approved",
        CODEX_THREAD,
        std::path::Path::new(&session.cwd),
        std::time::SystemTime::now(),
    );
    s.core.select_account(Provider::Codex, Some(&b.id)).unwrap();
    let review = s.asks().pop().unwrap();
    assert_eq!(review.sessions.len(), 1);
    assert_eq!(review.sessions[0].session_id, session.id);
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Codex)
            .unwrap()
            .unwrap()
            .id,
        a.id
    );
    let offer = s
        .core
        .account_switch_confirm(&review.id, true)
        .unwrap()
        .unwrap();
    assert!(offer.sessions[0].resumes);
    assert!(!s.core.pty.is_alive(&session.id));
    assert!(s.core.pty.is_alive(&other.id));
    s.core
        .account_switch_answer(&offer.id, vec![session.id.clone()], false)
        .unwrap();
    assert!(has_pair(&take_args(&args), "resume", CODEX_THREAD));
    assert!(take_codex_home(&env) == b.config_dir);
}

// Team reassignment needs its own decision. Never silently change the choice under a live team.
#[test]
fn active_team_blocks_implicit_reassignment() {
    let s = Switch::new(false);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (lead, _) = s.running_terminal("lead");
    let (worker, _) = s.running_terminal("worker");
    let (alone, _) = s.running_terminal("alone");
    s.core
        .db
        .conn()
        .execute(
            "UPDATE sessions SET team_role='lead' WHERE id=?1",
            [&lead.id],
        )
        .unwrap();
    s.core
        .db
        .conn()
        .execute(
            "UPDATE sessions SET team_role='worker', team_lead_id=?2 WHERE id=?1",
            [&worker.id, &lead.id],
        )
        .unwrap();
    assert!(s
        .core
        .select_account(Provider::Claude, Some(&s.b.id))
        .is_err());
    assert!(s.asks().is_empty());
    assert!(s.core.pty.is_alive(&alone.id));
    assert_eq!(
        s.core
            .accounts
            .current(Provider::Claude)
            .unwrap()
            .unwrap()
            .id,
        s.a.id
    );
}

/// The thread a Codex terminal runs, as its rollout names it, and a newer one of another worktree.
const CODEX_THREAD: &str = "019a9c20-1234-7000-8000-12345678abcd";
const OTHER_WORKTREE_THREAD: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

// Low-level setup for a pre-existing off-account terminal. DC-68 no longer creates this state. Its restart on the choice records the
// thread it runs (the newest rollout of its own folder written since it started; another worktree's newer one is never
// taken) and starts `codex resume <thread>` on the new account, and its transcript says "Now on <account>". Its next wake
// resumes the same thread.
#[cfg(windows)]
#[test]
fn restart_on_choice_resumes_the_codex_thread_on_the_new_account() {
    let s = Switch::new(false);
    let (a, b) = s.codex_accounts();
    s.core.share_account_history().unwrap();
    s.core.select_account(Provider::Codex, Some(&a.id)).unwrap();
    let (args, env) = (s.file("codex.args.json"), s.file("codex.env.json"));
    let session = s.codex_terminal("codex", &args, &env);
    let first = take_args(&args);
    assert!(!first.iter().any(|arg| arg == "resume"), "{first:?}");
    assert_eq!(take_codex_home(&env), a.config_dir);
    // Codex wrote its rollout into the shared store, and another worktree's Codex a newer one
    let store = s.dir.path().join("primary-codex");
    let now = std::time::SystemTime::now();
    s.rollout(
        &store,
        "mine",
        CODEX_THREAD,
        std::path::Path::new(&session.cwd),
        now,
    );
    s.rollout(
        &store,
        "other-worktree",
        OTHER_WORKTREE_THREAD,
        &s.file("other-worktree"),
        now + Duration::from_secs(5),
    );
    let running = s.pty_of(&session.id);
    s.core
        .accounts
        .select(Provider::Codex, Some(&b.id))
        .unwrap();
    assert_eq!(
        s.pty_of(&session.id),
        running,
        "a switch keeps a running Codex terminal"
    );
    assert_eq!(s.account_of(&session.id).as_deref(), Some(a.id.as_str()));
    let (phase, phases) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    s.core.pty.probe_exit(
        &session.id,
        Box::new(move |alive| {
            let _ = phase.send(alive);
            let _ = gate.recv_timeout(Duration::from_secs(5));
        }),
    );
    let restarted = std::thread::scope(|scope| {
        let restart = scope.spawn(|| s.core.restart_on_choice(&session.id));
        for live in [true, false] {
            assert_eq!(phases.recv_timeout(Duration::from_secs(8)).unwrap(), live);
            // Allow two restart polls before releasing each stage of the old exit.
            std::thread::sleep(Duration::from_millis(45));
            assert_eq!(s.core.pty.is_alive(&session.id), live);
            assert!(!restart.is_finished(), "early completion, live={live}");
            release.send(()).unwrap();
        }
        restart.join().unwrap().unwrap()
    });
    assert!(take_args(&args) == ["resume", CODEX_THREAD]);
    assert!(take_codex_home(&env) == b.config_dir);
    let successor = s.pty_of(&session.id).unwrap();
    assert_ne!(Some(&successor), running.as_ref());
    assert_eq!(
        s.core.wake_session(&session.id).unwrap_err().code(),
        ErrorCode::PtyAlreadyAlive
    );
    assert_eq!(s.pty_of(&session.id), Some(successor));
    assert_eq!(restarted.account_id.as_deref(), Some(b.id.as_str()));
    assert!(s.core.pty.is_alive(&session.id), "restarted in place");
    assert_eq!(
        s.core.sessions.agent_ref(&session.id).unwrap().as_deref(),
        Some(CODEX_THREAD)
    );
    let notices = s.notices(&session.id);
    assert!(
        notices.contains(&"notice.account_now|cb@example.com".to_owned()),
        "{notices:?}"
    );
    s.sleep_terminal(&session.id);
    s.core.wake_session(&session.id).unwrap();
    assert_eq!(
        take_args(&args),
        ["resume", CODEX_THREAD],
        "a later wake resumes it too"
    );
    s.core.sleep_session(&session.id).unwrap();
}

// S-AC-16: a Codex terminal whose thread is not found in the folder its next launch uses (there, only another worktree's
// rollout and one of its own folder from before it started) restarts on the new account with a new conversation, and its
// transcript says why.
#[test]
fn a_codex_terminal_without_a_thread_restarts_fresh_with_a_notice() {
    let s = Switch::new(false);
    let (a, b) = s.codex_accounts();
    s.core.select_account(Provider::Codex, Some(&a.id)).unwrap();
    let (args, env) = (s.file("codex.args.json"), s.file("codex.env.json"));
    let session = s.codex_terminal("codex", &args, &env);
    take_args(&args);
    take_codex_home(&env);
    let home = std::path::PathBuf::from(b.config_dir.as_deref().unwrap());
    let now = std::time::SystemTime::now();
    s.rollout(
        &home,
        "other-worktree",
        OTHER_WORKTREE_THREAD,
        &s.file("other-worktree"),
        now,
    );
    s.rollout(
        &home,
        "before-it-started",
        CODEX_THREAD,
        std::path::Path::new(&session.cwd),
        now - Duration::from_secs(3600),
    );
    s.core
        .accounts
        .select(Provider::Codex, Some(&b.id))
        .unwrap();
    let restarted = s.core.restart_on_choice(&session.id).unwrap();
    let again = take_args(&args);
    assert!(
        !again.iter().any(|arg| arg == "resume"),
        "a new conversation: {again:?}"
    );
    assert_eq!(take_codex_home(&env), b.config_dir);
    assert_eq!(restarted.account_id.as_deref(), Some(b.id.as_str()));
    assert_eq!(s.core.sessions.agent_ref(&session.id).unwrap(), None);
    let notices = s.notices(&session.id);
    assert!(
        notices.contains(&"notice.codex_fresh|cb@example.com".to_owned()),
        "{notices:?}"
    );
    s.core.sleep_session(&session.id).unwrap();
}

#[cfg(windows)]
#[test]
fn dc68_review_keeps_the_old_choice_until_every_stop_is_verified() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (session, _) = s.running_terminal("review");
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    assert!(
        s.core
            .accounts
            .current(Provider::Claude)
            .unwrap()
            .is_some_and(|a| a.id == s.a.id),
        "selection changed before approval"
    );
    assert!(s.core.pty.is_alive(&session.id));
}

// DC-68: a dead live flag alone is not the end of the terminal's exit callback.
#[cfg(windows)]
#[test]
fn switch_waits_for_the_exit_callback_before_publishing_the_new_choice() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (session, _) = s.running_terminal("gated");
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let review = s.asks().pop().unwrap();
    let (entered, waiting) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    s.core.pty.probe_exit(
        &session.id,
        Box::new(move |alive| {
            if !alive {
                let _ = entered.send(());
                let _ = gate.recv_timeout(Duration::from_secs(15));
            }
        }),
    );
    std::thread::scope(|scope| {
        let confirm = scope.spawn(|| s.core.account_switch_confirm(&review.id, true));
        waiting.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!s.core.pty.is_alive(&session.id));
        assert!(!confirm.is_finished());
        assert_eq!(
            s.core
                .accounts
                .current(Provider::Claude)
                .unwrap()
                .unwrap()
                .id,
            s.a.id
        );
        release.send(()).unwrap();
        assert!(confirm.join().unwrap().unwrap().is_some());
    });
}

#[cfg(windows)]
#[test]
fn duplicate_conversation_ids_do_not_promise_two_resumes() {
    let s = Switch::new(true);
    s.core
        .select_account(Provider::Claude, Some(&s.a.id))
        .unwrap();
    let (one, conversation) = s.running_terminal("first");
    let (two, _) = s.running_terminal("second");
    s.transcript(&conversation);
    s.core
        .sessions
        .set_agent_ref(&two.id, &conversation)
        .unwrap();
    s.core
        .select_account(Provider::Claude, Some(&s.b.id))
        .unwrap();
    let review = s.asks().pop().unwrap();
    let offer = s
        .core
        .account_switch_confirm(&review.id, true)
        .unwrap()
        .unwrap();
    assert_eq!(offer.sessions.len(), 2);
    assert!(offer.sessions.iter().all(|s| !s.resumes));
    let args = s.file("fresh.args.json");
    s.terminal_agent(&args);
    s.core
        .account_switch_answer(&offer.id, vec![one.id.clone()], false)
        .unwrap();
    let fresh = take_args(&args);
    assert!(value_of(&fresh, "--session-id").is_some_and(|id| id != conversation));
    assert!(!s.core.pty.is_alive(&two.id));
    assert_eq!(
        s.core.sessions.agent_ref(&two.id).unwrap().as_deref(),
        Some(conversation.as_str())
    );
}
