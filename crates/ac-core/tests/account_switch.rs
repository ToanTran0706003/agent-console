// S-AC-8: a chat session can move to another account of its provider; its conversation cannot come along, so the
// next message starts a new one, and the session says so.
use std::sync::Arc;

use ac_core::{
    agents::event::AgentEvent,
    events::{CoreEvent, RecordingSink},
    model::*,
    sessions::runtime::{NoopRuntime, SessionRuntime},
    testing::{temp_dir, TestDir, TestRepo},
    Core, CoreError,
};

struct Fixture {
    core: Core,
    _dir: TestDir,
    _repo: TestRepo,
    claude_a: Account,
    claude_b: Account,
    codex: Account,
    session: Session,
}

fn fixture() -> Fixture {
    let dir = temp_dir();
    let core =
        Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let claude_a = core.accounts.add(Provider::Claude, "a", None).unwrap();
    core.accounts.set_default(&claude_a.id).unwrap();
    let claude_b = core.accounts.add(Provider::Claude, "b", None).unwrap();
    let codex = core.accounts.add(Provider::Codex, "c", None).unwrap();
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    core.sessions
        .set_agent_ref(&session.id, "conversation-1")
        .unwrap();
    Fixture {
        core,
        _dir: dir,
        _repo: repo,
        claude_a,
        claude_b,
        codex,
        session,
    }
}

fn notices(f: &Fixture) -> Vec<String> {
    f.core
        .sessions
        .transcript_tail(&f.session.id, 50)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item.event {
            AgentEvent::Notice { text } => Some(text),
            _ => None,
        })
        .collect()
}

// S-AC-8
#[test]
fn switching_moves_the_session_drops_the_resume_reference_and_says_so_once() {
    let f = fixture();
    let moved = f
        .core
        .switch_session_account(&f.session.id, &f.claude_b.id)
        .unwrap();
    assert_eq!(moved.account_id.as_deref(), Some(f.claude_b.id.as_str()));
    assert_eq!(f.core.sessions.agent_ref(&f.session.id).unwrap(), None);
    assert_eq!(notices(&f), vec!["notice.account_switched"]);
    // the same account again is nothing to do
    f.core
        .switch_session_account(&f.session.id, &f.claude_b.id)
        .unwrap();
    assert_eq!(notices(&f).len(), 1);
}

// S-AC-8: a session that follows the default is on the default; choosing it is not a switch
#[test]
fn choosing_the_account_a_session_already_follows_changes_nothing() {
    let f = fixture();
    assert_eq!(f.session.account_id, None);
    let same = f
        .core
        .switch_session_account(&f.session.id, &f.claude_a.id)
        .unwrap();
    assert_eq!(same.account_id, None);
    assert_eq!(
        f.core.sessions.agent_ref(&f.session.id).unwrap().as_deref(),
        Some("conversation-1")
    );
    assert!(notices(&f).is_empty());
}

// S-AC-8
#[test]
fn only_an_account_of_the_sessions_own_provider_will_do() {
    let f = fixture();
    assert!(matches!(
        f.core.switch_session_account(&f.session.id, &f.codex.id),
        Err(CoreError::Invalid(_))
    ));
    assert!(matches!(
        f.core.switch_session_account(&f.session.id, "missing"),
        Err(CoreError::NotFound(_))
    ));
    assert!(matches!(
        f.core.switch_session_account("missing", &f.claude_b.id),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(f.core.sessions.get(&f.session.id).unwrap().account_id, None);
}

// S-AC-8
#[test]
fn switching_a_system_launch_uses_its_bound_account_after_the_global_default_changes() {
    for sleep_first in [false, true] {
        let f = fixture();
        f.core.accounts.select(Provider::Claude, None).unwrap();
        f.core.chat.set_test_program(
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
        f.core
            .chat
            .send(&f.session.id, "first", vec![], false)
            .unwrap();
        assert!(f
            .core
            .sessions
            .get(&f.session.id)
            .unwrap()
            .account_id
            .is_none());
        f.core
            .sessions
            .set_agent_ref(&f.session.id, "system-conversation")
            .unwrap();
        if sleep_first {
            f.core.chat.sleep(&f.session.id).unwrap();
        }
        f.core.accounts.set_default(&f.claude_b.id).unwrap();
        let moved = f
            .core
            .switch_session_account(&f.session.id, &f.claude_b.id)
            .unwrap();
        let running = f.core.chat.is_running(&f.session.id);
        f.core.shutdown();
        assert_eq!(
            moved.account_id.as_deref(),
            Some(f.claude_b.id.as_str()),
            "the process launched on System default, not the new global default"
        );
        assert!(!running);
        assert_eq!(f.core.sessions.agent_ref(&f.session.id).unwrap(), None);
        assert_eq!(notices(&f), vec!["notice.account_switched"]);
    }
}

// S-AC-8: a session that runs is ended by the switch, and the next message starts a new conversation on the new account.
// S-NT-2
#[tokio::test]
async fn a_running_session_ends_and_the_next_message_starts_on_the_new_account() {
    use ac_core::model::SessionState;

    let data = temp_dir();
    let repo = TestRepo::new();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let (folder_a, folder_b) = (data.path().join("login-a"), data.path().join("login-b"));
    std::fs::create_dir_all(&folder_a).unwrap();
    std::fs::create_dir_all(&folder_b).unwrap();
    let a = core
        .accounts
        .add(Provider::Claude, "a", Some(&folder_a.to_string_lossy()))
        .unwrap();
    core.accounts.set_default(&a.id).unwrap();
    let b = core
        .accounts
        .add(Provider::Claude, "b", Some(&folder_b.to_string_lossy()))
        .unwrap();
    let (env_log, args_log) = (data.path().join("env.txt"), data.path().join("args.json"));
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
            ("AC_FAKE_ENV_LOG".into(), env_log.to_string_lossy().into()),
            ("AC_FAKE_ARGS_LOG".into(), args_log.to_string_lossy().into()),
        ],
    );
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            account_id: Some(a.id.clone()),
            ..Default::default()
        })
        .unwrap();
    let started_on = |folder: &std::path::Path| {
        let want = folder.to_string_lossy().into_owned();
        let log = env_log.clone();
        async move {
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                while std::fs::read_to_string(&log).unwrap_or_default() != want {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("the agent did not start on that account's folder");
        }
    };
    core.chat.send(&session.id, "first", vec![], false).unwrap();
    started_on(&folder_a).await;
    core.sessions
        .set_agent_ref(&session.id, "conversation-1")
        .unwrap();

    core.switch_session_account(&session.id, &b.id).unwrap();
    assert_eq!(
        core.sessions.get(&session.id).unwrap().state,
        SessionState::Sleeping
    );
    assert_eq!(core.sessions.agent_ref(&session.id).unwrap(), None);

    core.chat
        .send(&session.id, "second", vec![], false)
        .unwrap();
    started_on(&folder_b).await;
    let args: Vec<String> = serde_json::from_slice(&std::fs::read(&args_log).unwrap()).unwrap();
    assert!(
        !args.iter().any(|a| a == "--resume"),
        "a new conversation, not a resume: {args:?}"
    );
    assert!(!sink.events().iter().any(|event| {
        matches!(event, CoreEvent::SessionChanged(s)
            if s.id == session.id && matches!(s.state, SessionState::Error | SessionState::Exited))
    }));
    core.shutdown();
}
