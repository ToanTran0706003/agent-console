use ac_core::error::ErrorCode;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use ac_core::{
    accounts::forget_folder,
    events::{CoreEvent, EventSink, RecordingSink},
    model::*,
    sessions::runtime::{NoopRuntime, SessionRuntime},
    testing::TestRepo,
    Core,
};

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
        .unwrap();
    assert!(
        !claude.is_default,
        "Claude add must leave System default selected"
    );
    let codex = core
        .accounts
        .add_isolated(Provider::Codex, "x@example.com", &root)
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
        .unwrap();
    let selected = core
        .accounts
        .add_isolated(Provider::Codex, "second@example.com", &root)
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

// S-AC-2 S-AC-9
#[tokio::test]
async fn orca_global_selection_changes_future_launches_but_not_running_agents() {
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
    let root = data.path().join("accounts");
    let a = core
        .accounts
        .add_isolated(Provider::Claude, "a@example.com", &root)
        .unwrap();
    let b = core
        .accounts
        .add_isolated(Provider::Claude, "b@example.com", &root)
        .unwrap();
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
    core.accounts.select(Provider::Claude, Some(&a.id)).unwrap();
    let first = core
        .create_session(CreateSessionInput {
            project_id: project.id.clone(),
            ..Default::default()
        })
        .unwrap();
    core.chat.send(&first.id, "first", vec![], false).unwrap();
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
    assert_eq!(
        core.sessions.get(&second.id).unwrap().account_id.as_deref(),
        Some(b.id.as_str())
    );
    // Waking an existing session is also a new launch: the current provider selection wins.
    core.chat.sleep(&first.id).unwrap();
    core.chat.wake(&first.id).unwrap();
    assert_eq!(
        core.sessions.get(&first.id).unwrap().account_id.as_deref(),
        Some(b.id.as_str())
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

#[derive(Default)]
struct PauseAccountChange(Mutex<Option<Pause>>);

impl EventSink for PauseAccountChange {
    fn emit(&self, event: CoreEvent) {
        if let CoreEvent::SessionChanged(session) = event {
            let pause = {
                let mut slot = self.0.lock().unwrap();
                if slot
                    .as_ref()
                    .is_some_and(|p| session.account_id.as_deref() == Some(p.0.as_str()))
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

// S-AC-8
#[test]
fn switching_holds_the_operation_lock_while_setting_the_account() {
    let data = ac_core::testing::temp_dir();
    let repo = TestRepo::new();
    let sink = Arc::new(PauseAccountChange::default());
    let core = Arc::new(
        Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap(),
    );
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    core.accounts.add(Provider::Claude, "a", None).unwrap();
    let b = core.accounts.add(Provider::Claude, "b", None).unwrap();
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *sink.0.lock().unwrap() = Some((b.id.clone(), entered_tx, release_rx));
    let switch_core = core.clone();
    let id = session.id.clone();
    let switch = std::thread::spawn(move || switch_core.switch_session_account(&id, &b.id));
    entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let chat = core.chat.clone();
    let sender = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        // Even validation of an empty message must wait for the account operation.
        done_tx
            .send(chat.send(&session.id, "", vec![], false))
            .unwrap();
    });
    started_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let premature = done_rx.recv_timeout(Duration::from_millis(300));
    release_tx.send(()).unwrap();
    switch.join().unwrap().unwrap();
    sender.join().unwrap();
    assert!(
        premature.is_err(),
        "send acquired the operation lock while set_account was still executing"
    );
    assert!(done_rx
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .is_err());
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
