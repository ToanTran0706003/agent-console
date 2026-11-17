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
    let data = tempfile::tempdir().unwrap();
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
    let data = tempfile::tempdir().unwrap();
    let sink = Arc::new(PauseAccountChange::default());
    let core = Arc::new(
        Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap(),
    );
    let repo = TestRepo::new();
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
    let data = tempfile::tempdir().unwrap();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let repo = TestRepo::new();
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
