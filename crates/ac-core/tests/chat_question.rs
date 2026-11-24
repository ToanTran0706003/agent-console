//! S-CH-11: an agent that stops to ask the user a question (Claude `AskUserQuestion`, Codex `item/tool/requestUserInput`).
//! The replays are real recordings (`fixtures/protocol/*-question.jsonl`); the fake agent plays the CLI.
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::agents::event::{AgentEvent, AskQuestion};
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Session, SessionState, SettingsPatch,
};
use ac_core::testing::TestRepo;
use ac_core::Core;
use serde_json::{json, Value};

struct Harness {
    core: Core,
    session: Session,
    log: PathBuf,
    _data: ac_core::testing::TestDir,
    _repo: TestRepo,
}

fn recording(fixture: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol")
            .join(fixture),
    )
    .unwrap()
}

fn setup(fixture: &str, timeout: u64) -> Harness {
    setup_text(recording(fixture), fixture.starts_with("codex"), timeout)
}

fn setup_text(mut replay: String, codex: bool, timeout: u64) -> Harness {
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
    let kind = if codex {
        AgentKind::Codex
    } else {
        AgentKind::Claude
    };
    let gate = if codex {
        json!({"method":"turn/interrupt"})
    } else {
        json!({"type":"control_request","request":{"subtype":"interrupt"}})
    };
    replay.push_str(&format!("\n{}\n", json!({"_dir":"host->cli","msg":gate})));
    let replay = replay
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let fixture_path = data.path().join("replay.jsonl");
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
        .send(&session.id, "which colour?", vec![], false)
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
    .expect("question timed out");
}

fn transcript(t: &Harness) -> Vec<AgentEvent> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .map(|i| i.event)
        .collect()
}

fn asked(t: &Harness) -> Vec<(String, Vec<AskQuestion>, String)> {
    transcript(t)
        .into_iter()
        .filter_map(|e| match e {
            AgentEvent::QuestionAsked {
                request_id,
                questions,
                deadline,
            } => Some((request_id, questions, deadline)),
            _ => None,
        })
        .collect()
}

type Resolved = (String, Option<Vec<Vec<String>>>, bool);

fn resolved(t: &Harness) -> Vec<Resolved> {
    transcript(t)
        .into_iter()
        .filter_map(|e| match e {
            AgentEvent::QuestionResolved {
                request_id,
                answers,
                auto,
                ..
            } => Some((request_id, answers, auto)),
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

fn state(t: &Harness) -> SessionState {
    t.core.sessions.get(&t.session.id).unwrap().state
}

async fn ask(t: &Harness) -> (String, Vec<AskQuestion>, String) {
    wait_until(|| state(t) == SessionState::NeedsPermission && !asked(t).is_empty()).await;
    asked(t).last().unwrap().clone()
}

fn answers(of: &[&[&str]]) -> Option<Vec<Vec<String>>> {
    Some(
        of.iter()
            .map(|a| a.iter().map(|s| s.to_string()).collect())
            .collect(),
    )
}

// S-CH-17
#[tokio::test]
async fn open_page_includes_older_pending_request_after_codex_error() {
    let recording = recording("codex-question.jsonl");
    let mut replay = String::new();
    for line in recording.lines() {
        replay.push_str(line);
        replay.push('\n');
        let entry: Value = serde_json::from_str(line).unwrap();
        if entry["msg"]["method"] == "item/tool/requestUserInput" {
            break;
        }
    }
    replay.push_str(
        &json!({
            "_dir": "cli->host",
            "msg": {"jsonrpc": "2.0", "id": 4, "error": {"code": -32600, "message": "replay error"}}
        })
        .to_string(),
    );

    let t = setup_text(replay, true, 600);
    wait_until(|| state(&t) == SessionState::Error).await;
    assert_eq!(asked(&t).len(), 1);
    assert!(resolved(&t).is_empty());
    let page = t.core.sessions.open(&t.session.id, 1).unwrap();
    assert!(matches!(
        page.items.last().map(|item| &item.event),
        Some(AgentEvent::Error { message }) if message == "replay error"
    ));
    assert!(
        matches!(
            page.items.first().map(|item| &item.event),
            Some(AgentEvent::QuestionAsked { request_id, .. }) if request_id == "0"
        ),
        "opening an Error session must include the older pending Codex question"
    );
}

// S-CH-11
#[tokio::test]
async fn claude_question_is_asked_answered_and_the_turn_finishes() {
    let t = setup("claude-question.jsonl", 600);
    let (id, questions, _) = ask(&t).await;
    assert_eq!(questions[0].question, "Which colour do you prefer?");
    assert_eq!(questions[0].options.len(), 3);
    t.core
        .chat
        .answer_question(&t.session.id, &id, answers(&[&["Red"]]))
        .unwrap();
    wait_until(|| state(&t) == SessionState::WaitingInput).await;
    assert_eq!(resolved(&t), [(id.clone(), answers(&[&["Red"]]), false)]);
    wait_until(|| log(&t).iter().any(|v| v["response"]["request_id"] == id)).await;
    let sent = log(&t)
        .into_iter()
        .find(|v| v["response"]["request_id"] == id)
        .unwrap();
    assert_eq!(sent["response"]["response"]["behavior"], "allow");
    assert_eq!(
        sent["response"]["response"]["updatedInput"]["answers"],
        json!({"Which colour do you prefer?":"Red"})
    );
    assert!(transcript(&t)
        .iter()
        .any(|e| matches!(e, AgentEvent::TurnCompleted { .. })));
}

// S-CH-17
#[tokio::test]
async fn opening_after_one_answer_includes_the_other_pending_question() {
    let replay = recording("claude-question.jsonl");
    let mut lines = replay.lines();
    let mut prefix = Vec::new();
    let (first_id, second) = loop {
        let line = lines.next().unwrap();
        prefix.push(line);
        let mut entry: Value = serde_json::from_str(line).unwrap();
        if entry["msg"]["request"]["tool_name"] == "AskUserQuestion" {
            let first_id = entry["msg"]["request_id"].as_str().unwrap().to_owned();
            entry["msg"]["request_id"] = json!("second-question");
            break (first_id, entry);
        }
    };
    let t = setup_text(format!("{}\n{second}", prefix.join("\n")), false, 600);
    wait_until(|| asked(&t).len() == 2).await;
    t.core
        .chat
        .answer_question(&t.session.id, &first_id, None)
        .unwrap();
    assert_eq!(state(&t), SessionState::NeedsPermission);

    let page = t.core.sessions.open(&t.session.id, 1).unwrap();
    assert!(matches!(
        &page.items[0].event,
        AgentEvent::QuestionAsked { request_id, .. } if request_id == "second-question"
    ));
    t.core
        .chat
        .answer_question(&t.session.id, "second-question", None)
        .unwrap();
    assert_eq!(state(&t), SessionState::Working);
}

// S-CH-11
#[tokio::test]
async fn refusing_a_question_writes_a_deny_and_says_so_in_the_transcript() {
    let t = setup("claude-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core
        .chat
        .answer_question(&t.session.id, &id, None)
        .unwrap();
    assert_eq!(resolved(&t), [(id.clone(), None, false)]);
    wait_until(|| {
        log(&t).iter().any(|v| {
            v["response"]["request_id"] == id
                && v["response"]["response"]["behavior"] == "deny"
                && v["response"]["response"]["message"] == "The user declined to answer."
        })
    })
    .await;
}

// S-CH-11
#[tokio::test]
async fn a_question_nobody_answers_is_declined_at_the_deadline_not_left_hanging() {
    let t = setup("claude-question.jsonl", 1);
    let (id, _, _) = ask(&t).await;
    wait_until(|| !resolved(&t).is_empty()).await;
    assert_eq!(resolved(&t), [(id.clone(), None, true)]);
    wait_until(|| {
        log(&t)
            .iter()
            .any(|v| v["response"]["response"]["behavior"] == "deny")
    })
    .await;
    assert!(
        t.core
            .chat
            .answer_question(&t.session.id, &id, answers(&[&["Red"]]))
            .unwrap_err()
            .to_string()
            .contains("already answered"),
        "a late answer must not reach the agent"
    );
}

// S-CH-11
#[tokio::test]
async fn an_answer_that_misses_a_question_is_refused_and_the_question_stays_open() {
    let t = setup("claude-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    for bad in [
        Some(vec![]),
        answers(&[&[]]),
        answers(&[&["  "]]),
        answers(&[&["Red"], &["extra"]]),
    ] {
        let error = t
            .core
            .chat
            .answer_question(&t.session.id, &id, bad)
            .unwrap_err()
            .to_string();
        assert!(error.contains("every question needs an answer"), "{error}");
    }
    assert!(resolved(&t).is_empty());
    assert_eq!(state(&t), SessionState::NeedsPermission);
    t.core
        .chat
        .answer_question(&t.session.id, &id, answers(&[&["Blue"]]))
        .unwrap();
}

// S-CH-11
#[tokio::test]
async fn a_question_is_not_answered_as_a_permission_and_the_other_way_round() {
    let t = setup("claude-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    assert!(t
        .core
        .chat
        .answer_permission(
            &t.session.id,
            &id,
            ac_core::agents::event::PermissionDecision::Allow
        )
        .is_err());
    assert!(resolved(&t).is_empty());
    assert!(t
        .core
        .chat
        .answer_question(&t.session.id, "no-such-request", None)
        .is_err());
}

// S-CH-11
#[tokio::test]
async fn stopping_the_turn_declines_the_open_question_without_writing_to_the_agent() {
    let t = setup("claude-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core.chat.interrupt(&t.session.id).unwrap();
    assert_eq!(resolved(&t), [(id.clone(), None, true)]);
    assert_eq!(state(&t), SessionState::WaitingInput);
    assert!(!log(&t).iter().any(|v| v["response"]["request_id"] == id));
}

// S-CH-11
#[tokio::test]
async fn sleeping_declines_the_open_question() {
    let t = setup("claude-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core.chat.sleep(&t.session.id).unwrap();
    assert_eq!(resolved(&t), [(id, None, true)]);
    assert_eq!(state(&t), SessionState::Sleeping);
}

// S-CH-11
#[tokio::test]
async fn codex_question_answer_reaches_the_cli_as_the_result_of_that_request() {
    let t = setup("codex-question.jsonl", 600);
    let (id, questions, _) = ask(&t).await;
    assert_eq!(questions[0].header, "Colour");
    assert_eq!(id, "0");
    t.core
        .chat
        .answer_question(&t.session.id, &id, answers(&[&["Red"]]))
        .unwrap();
    wait_until(|| state(&t) == SessionState::WaitingInput).await;
    let wire_id: Value = serde_json::from_str(&id).unwrap();
    assert!(log(&t)
        .iter()
        .any(|v| v["id"] == wire_id
            && v["result"]["answers"] == json!({"colour":{"answers":["Red"]}})));
}

// S-CH-11
#[tokio::test]
async fn codex_refusal_is_an_error_reply_so_the_turn_goes_on() {
    let t = setup("codex-question.jsonl", 600);
    let (id, _, _) = ask(&t).await;
    t.core
        .chat
        .answer_question(&t.session.id, &id, None)
        .unwrap();
    wait_until(|| state(&t) == SessionState::WaitingInput).await;
    let wire_id: Value = serde_json::from_str(&id).unwrap();
    assert!(log(&t)
        .iter()
        .any(|v| v["id"] == wire_id && v["error"]["message"] == "The user declined to answer."));
}

// S-CH-11
#[tokio::test]
async fn a_secret_answer_reaches_the_agent_but_is_not_kept_in_the_transcript() {
    let replay = recording("codex-question.jsonl")
        .replace(r#""isSecret":false"#, r#""isSecret":true"#)
        .replace(r#""isSecret": false"#, r#""isSecret": true"#);
    assert!(replay.contains(r#""isSecret": true"#) || replay.contains(r#""isSecret":true"#));
    let t = setup_text(replay, true, 600);
    let (id, questions, _) = ask(&t).await;
    assert!(questions[0].secret);
    t.core
        .chat
        .answer_question(&t.session.id, &id, answers(&[&["hunter2"]]))
        .unwrap();
    wait_until(|| state(&t) == SessionState::WaitingInput).await;
    let wire_id: Value = serde_json::from_str(&id).unwrap();
    assert!(log(&t).iter().any(|v| v["id"] == wire_id
        && v["result"]["answers"] == json!({"colour":{"answers":["hunter2"]}})));
    let kept = serde_json::to_string(&transcript(&t)).unwrap();
    assert!(
        !kept.contains("hunter2"),
        "the secret is in the transcript: {kept}"
    );
    assert_eq!(resolved(&t)[0].1, answers(&[&["••••••"]]));
}
