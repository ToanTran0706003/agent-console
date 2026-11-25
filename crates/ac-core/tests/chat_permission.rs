use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Session, SessionState, SettingsPatch,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::testing::TestRepo;
use ac_core::Core;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};

struct Harness {
    core: Core,
    session: Session,
    log: PathBuf,
    _data: ac_core::testing::TestDir,
    _repo: TestRepo,
}

fn setup(fixture: &str, timeout: u64) -> Harness {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    core.settings
        .set(SettingsPatch {
            permission_timeout_secs: Some(timeout),
            ..Default::default()
        })
        .unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let codex = fixture.starts_with("codex");
    let kind = if codex {
        AgentKind::Codex
    } else {
        AgentKind::Claude
    };
    let mut replay = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol")
            .join(fixture),
    )
    .unwrap();
    let gate = if codex {
        json!({"method":"turn/interrupt"})
    } else {
        json!({"type":"control_request","request":{"subtype":"interrupt"}})
    };
    replay.push_str(&format!("\n{}\n", json!({"_dir":"host->cli","msg":gate})));
    let fixture_path = data.path().join("replay.jsonl");
    // The checked-in recordings end in a newline; ignore empty separators.
    let replay = replay
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&fixture_path, replay).unwrap();
    let log = data.path().join("stdin.jsonl");
    core.chat.set_test_program(
        kind,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture_path.to_string_lossy().into(),
            ),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
        ],
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("t".into()),
            agent: kind,
            ..Default::default()
        })
        .unwrap();
    core.chat
        .send(&session.id, "create hello.txt", vec![], false)
        .unwrap();
    Harness {
        core,
        session,
        log,
        _data: data,
        _repo: repo,
    }
}

async fn wait_until(condition: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("permission timed out");
}

fn requested(t: &Harness) -> Vec<(String, Value, String)> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::PermissionRequested {
                request_id,
                input,
                deadline,
                ..
            } => Some((request_id, input, deadline)),
            _ => None,
        })
        .collect()
}

fn resolved(t: &Harness) -> Vec<(String, PermissionDecision, bool)> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::PermissionResolved {
                request_id,
                decision,
                auto,
                ..
            } => Some((request_id, decision, auto)),
            _ => None,
        })
        .collect()
}

fn log(t: &Harness) -> Vec<Value> {
    std::fs::read_to_string(&t.log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

async fn ask(t: &Harness) -> (String, Value, String) {
    wait_until(|| {
        t.core.sessions.get(&t.session.id).unwrap().state == SessionState::NeedsPermission
    })
    .await;
    requested(t).last().unwrap().clone()
}

// S-CH-7
#[tokio::test]
async fn user_allow_resolves_and_turn_finishes() {
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (id, input, _) = ask(&t).await;
    t.core
        .answer_permission(&t.session.id, &id, PermissionDecision::Allow)
        .unwrap();
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::WaitingInput)
        .await;
    assert_eq!(
        resolved(&t),
        [(id.clone(), PermissionDecision::Allow, false)]
    );
    assert!(log(&t)
        .iter()
        .any(|v| v["response"]["request_id"] == id
            && v["response"]["response"]["updatedInput"] == input));
    assert!(t
        .core
        .sessions
        .open(&t.session.id, 0)
        .unwrap()
        .items
        .iter()
        .any(|i| matches!(i.event, AgentEvent::TurnCompleted { .. })));
}

// S-CH-7
#[tokio::test]
async fn deny_with_reason_reaches_cli() {
    let t = setup("claude-deny.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    let deny = PermissionDecision::Deny {
        reason: Some("not now".into()),
    };
    t.core
        .answer_permission(&t.session.id, &id, deny.clone())
        .unwrap();
    wait_until(|| {
        log(&t).iter().any(|v| {
            v["response"]["request_id"] == id
                && v["response"]["response"]["behavior"] == "deny"
                && v["response"]["response"]["message"] == "not now"
        })
    })
    .await;
    assert!(resolved(&t).contains(&(id, deny.clone(), false)));
    wait_until(|| requested(&t).len() == 2).await;
    let second = requested(&t)[1].0.clone();
    t.core
        .chat
        .answer_permission(&t.session.id, &second, deny)
        .unwrap();
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::WaitingInput)
        .await;
}

#[tokio::test]
async fn auto_deny_after_deadline() {
    let t = setup("claude-stream-json-permission.jsonl", 1);
    let (id, _, _) = ask(&t).await;
    wait_until(|| !resolved(&t).is_empty()).await;
    assert_eq!(
        resolved(&t),
        [(
            id,
            PermissionDecision::Deny {
                reason: Some("auto-denied: no answer before deadline".into())
            },
            true
        )]
    );
    wait_until(|| {
        log(&t)
            .iter()
            .any(|v| v["response"]["response"]["behavior"] == "deny")
    })
    .await;
}

#[tokio::test]
async fn answer_after_auto_deny_is_rejected() {
    let t = setup("claude-stream-json-permission.jsonl", 1);
    let (id, _, _) = ask(&t).await;
    wait_until(|| !resolved(&t).is_empty()).await;
    assert!(t
        .core
        .chat
        .answer_permission(&t.session.id, &id, PermissionDecision::Allow)
        .unwrap_err()
        .to_string()
        .contains("already answered"));
    wait_until(|| log(&t).iter().any(|v| v["response"]["request_id"] == id)).await;
    assert_eq!(
        log(&t)
            .iter()
            .filter(|v| v["response"]["request_id"] == id)
            .count(),
        1
    );
}

#[tokio::test]
async fn deadline_is_in_the_event() {
    let before = Utc::now();
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (_, _, deadline) = ask(&t).await;
    let deadline = DateTime::parse_from_rfc3339(&deadline)
        .unwrap()
        .with_timezone(&Utc);
    assert!(deadline >= before + chrono::Duration::seconds(599));
    assert!(deadline <= Utc::now() + chrono::Duration::seconds(601));
}

#[tokio::test]
async fn simultaneous_answers_write_exactly_once() {
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    let outcomes = std::thread::scope(|scope| {
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let jobs: Vec<_> = (0..2)
            .map(|_| {
                let barrier = barrier.clone();
                let id = &id;
                let t = &t;
                scope.spawn(move || {
                    barrier.wait();
                    t.core
                        .chat
                        .answer_permission(&t.session.id, id, PermissionDecision::Allow)
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(resolved(&t).len(), 1);
    wait_until(|| log(&t).iter().any(|v| v["response"]["request_id"] == id)).await;
    assert_eq!(
        log(&t)
            .iter()
            .filter(|v| v["response"]["request_id"] == id)
            .count(),
        1
    );
}

#[tokio::test]
async fn sleep_auto_resolves_without_writing_an_answer() {
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core.chat.sleep(&t.session.id).unwrap();
    assert_eq!(
        resolved(&t),
        [(
            id.clone(),
            PermissionDecision::Deny {
                reason: Some("stopped".into())
            },
            true
        )]
    );
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!log(&t).iter().any(|v| v["response"]["request_id"] == id));
    assert!(t
        .core
        .chat
        .answer_permission(&t.session.id, &id, PermissionDecision::Allow)
        .is_err());
}

#[tokio::test]
async fn interrupt_auto_resolves_without_writing_an_answer() {
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert_eq!(
        resolved(&t),
        [(
            id.clone(),
            PermissionDecision::Deny {
                reason: Some("stopped".into())
            },
            true
        )]
    );
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::WaitingInput
    );
    assert!(!log(&t).iter().any(|v| v["response"]["request_id"] == id));
}

#[tokio::test]
async fn exit_auto_resolves_pending_permission() {
    let t = setup("claude-stream-json-permission.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core.chat.stop(&t.session.id).unwrap();
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::Error).await;
    assert_eq!(
        resolved(&t),
        [(
            id.clone(),
            PermissionDecision::Deny {
                reason: Some("stopped".into())
            },
            true
        )]
    );
    assert!(!log(&t).iter().any(|v| v["response"]["request_id"] == id));
}

#[tokio::test]
async fn codex_deny_sends_decline_and_steers_reason() {
    let t = setup("codex-deny.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core
        .chat
        .answer_permission(
            &t.session.id,
            &id,
            PermissionDecision::Deny {
                reason: Some("not now".into()),
            },
        )
        .unwrap();
    wait_until(|| {
        log(&t).iter().any(|v| {
            v["method"] == "turn/steer" && v["params"]["input"][0]["text"] == "Denied: not now"
        })
    })
    .await;
    let wire_id: Value = serde_json::from_str(&id).unwrap();
    assert!(log(&t)
        .iter()
        .any(|v| v["id"] == wire_id && v["result"]["decision"] == "decline"));
}
