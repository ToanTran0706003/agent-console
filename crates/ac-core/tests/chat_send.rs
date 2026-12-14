use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, CreateSessionInput, QueueHold, SendOutcome, Session, SessionState,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::testing::{extend_sparse, temp_dir, TestDir, TestRepo};
use ac_core::Core;
use serde_json::{json, Value};

struct Harness {
    core: Core,
    sink: Arc<RecordingSink>,
    session: Session,
    log: PathBuf,
    args: PathBuf,
    _data: TestDir,
    _repo: TestRepo,
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

fn setup(fixture: &str, auto: bool, crash: bool) -> Harness {
    setup_with(fixture, auto, crash, &[])
}

/// `setup`, with `extra` in the fake's environment from the session's first start on.
fn setup_with(fixture: &str, auto: bool, crash: bool, extra: &[(&str, &str)]) -> Harness {
    let data = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let recorded = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol")
            .join(fixture),
    )
    .unwrap();
    // Isolate outbound behavior from permissions (covered by chat_permission).
    // An explicit interrupt gate lets the test enqueue before the recorded result.
    let gate = json!({"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}});
    let mut rows = Vec::new();
    let mut gated = false;
    let mut printed = 0;
    let mut crash_after = 0;
    for line in recorded.lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        if row["msg"]["request"]["subtype"] == "can_use_tool" {
            if !gated && fixture == "claude-steer.jsonl" {
                rows.push(gate.clone());
                gated = true;
                crash_after = printed + 1;
            }
            continue;
        }
        if row["_dir"] == "host->cli" && row["msg"]["type"] == "control_response" {
            continue;
        }
        if row["_dir"] == "cli->host" {
            printed += 1;
        }
        rows.push(row);
    }
    // Keep the process alive after the recorded result so a queued next turn can
    // actually reach stdin; no timing sleeps or dependence on fixture EOF races.
    rows.push(gate);
    let replay = data.path().join("replay.jsonl");
    std::fs::write(
        &replay,
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let log = data.path().join("stdin.jsonl");
    let args = data.path().join("args.json");
    let mut env = vec![
        ("AC_FAKE_FIXTURE".into(), replay.to_string_lossy().into()),
        ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
        ("AC_FAKE_ARGS_LOG".into(), args.to_string_lossy().into()),
    ];
    if crash {
        env.push(("AC_FAKE_CRASH_AFTER".into(), crash_after.to_string()));
    }
    env.extend(extra.iter().map(|(k, v)| ((*k).into(), (*v).into())));
    core.chat.set_test_program(
        ac_core::model::AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        env,
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: (!auto).then(|| "t".into()),
            ..Default::default()
        })
        .unwrap();
    Harness {
        core,
        sink,
        session,
        log,
        args,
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
    .expect("chat send timed out");
}

fn messages(t: &Harness) -> Vec<(String, bool)> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::UserMessage { text, steered, .. } => Some((text, steered)),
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

/// Whether the agent's stdin got a user message with this text.
fn got(t: &Harness, text: &str) -> bool {
    log(t).iter().any(|v| v["message"]["content"] == text)
}

/// A refusal holds only until its reset time (PROTOCOLS "Usage limits" C2), and the recording's has passed: the replay
/// moves it two hours ahead.
fn reset_ahead(t: &Harness) {
    let replay = t._data.path().join("replay.jsonl");
    let ahead = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 2 * 3600;
    std::fs::write(
        &replay,
        std::fs::read_to_string(&replay)
            .unwrap()
            .replace("1795159800", &ahead.to_string()),
    )
    .unwrap();
}

/// Rewrites the replay: `edit` changes its rows, then the interrupt gate goes right before the turn's `result`, so that a
/// message can be queued while the turn runs (`interrupt` on the test handle lets the result out).
fn gate_the_result(t: &Harness, edit: impl Fn(&mut Vec<Value>)) {
    let replay = t._data.path().join("replay.jsonl");
    let mut rows: Vec<Value> = std::fs::read_to_string(&replay)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    edit(&mut rows);
    let at = rows
        .iter()
        .position(|r| r["msg"]["type"] == "result")
        .expect("the turn has a result");
    rows.insert(
        at,
        json!({"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}),
    );
    std::fs::write(
        &replay,
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
}

/// The `queue_hold` of every session-changed the window got for `id`, in order.
fn holds(t: &Harness, id: &str) -> Vec<Option<QueueHold>> {
    t.sink
        .events()
        .into_iter()
        .filter_map(|e| match e {
            CoreEvent::SessionChanged(s) if s.id == id => Some(s.queue_hold),
            _ => None,
        })
        .collect()
}

/// "first" is sent, "later" is queued while that turn runs, then the turn's result comes out.
fn first_then_later_queued(t: &Harness) {
    let id = &t.session.id;
    assert_eq!(
        t.core.chat.send(id, "first", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    assert!(matches!(
        t.core.chat.send(id, "later", vec![], false).unwrap(),
        SendOutcome::Queued { .. }
    ));
    t.core
        .chat
        .with_test_handle(id, |_, h| h.interrupt())
        .unwrap();
}

// S-CH-6
#[tokio::test]
async fn enter_while_working_queues_and_drains_after_turn() {
    let t = setup("claude-steer.jsonl", false, false);
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "first", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    let queued = t
        .core
        .chat
        .send(&t.session.id, "later", vec![], false)
        .unwrap();
    assert!(matches!(queued, SendOutcome::Queued { .. }));
    assert_eq!(t.core.queue.list(&t.session.id).unwrap().len(), 1);
    assert_eq!(messages(&t), [("first".into(), false)]);
    assert!(t.sink.events().iter().any(
        |e| e.name() == "queue-changed" && e.payload()["items"].as_array().unwrap().len() == 1
    ));
    t.core
        .chat
        .with_test_handle(&t.session.id, |_, h| h.interrupt())
        .unwrap();
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "later")).await;
    wait_until(|| t.core.queue.list(&t.session.id).unwrap().is_empty()).await;
    assert_eq!(
        messages(&t),
        [("first".into(), false), ("later".into(), false)]
    );
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Working
    );
}

// S-CH-6
#[tokio::test]
async fn ctrl_enter_steers_with_notice() {
    let t = setup("claude-steer.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "now", vec![], true)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "now")).await;
    let items = t.core.sessions.open(&t.session.id, 0).unwrap().items;
    let pos = items.iter().position(|i| matches!(&i.event, AgentEvent::UserMessage { text, steered: true, .. } if text == "now")).unwrap();
    assert!(matches!(&items[pos-1].event, AgentEvent::Notice { text } if text == "notice.steered"));
    assert!(t.core.queue.list(&t.session.id).unwrap().is_empty());
}

// S-CH-5
#[tokio::test]
async fn interrupt_sends_control_request_and_waits_for_input() {
    let t = setup("claude-interrupt.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    wait_until(|| {
        t.core
            .sessions
            .open(&t.session.id, 0)
            .unwrap()
            .items
            .iter()
            .any(|i| matches!(i.event, AgentEvent::ToolStarted { .. }))
    })
    .await;
    t.core.chat.interrupt(&t.session.id).unwrap();
    wait_until(|| {
        log(&t)
            .iter()
            .any(|v| v["request"]["subtype"] == "interrupt")
    })
    .await;
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::WaitingInput)
        .await;
    assert!(t.core.chat.is_running(&t.session.id));
    assert!(t
        .core
        .sessions
        .open(&t.session.id, 0)
        .unwrap()
        .items
        .iter()
        .any(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.stopped")));
}

#[tokio::test]
async fn send_to_sleeping_session_wakes_it() {
    let t = setup("claude-steer.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    wait_until(|| t.core.sessions.agent_ref(&t.session.id).unwrap().is_some()).await;
    t.core.chat.sleep(&t.session.id).unwrap();
    assert_eq!(
        t.core
            .chat
            .send(&t.session.id, "hi", vec![], false)
            .unwrap(),
        SendOutcome::Sent
    );
    wait_until(|| std::fs::read_to_string(&t.args).is_ok_and(|s| s.contains("--resume"))).await;
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().state,
        SessionState::Working
    );
    assert!(t.core.chat.is_running(&t.session.id));
}

// S-CW-9, S-SE-12: sending the first prompt names the session and its auto-created branch once.
#[tokio::test]
async fn first_message_renames_an_auto_named_session_and_branch_once() {
    let t = setup("claude-steer.jsonl", true, false);
    let branch = "test-user/fix-rounding-in-order-total-please";
    t.core
        .chat
        .send(
            &t.session.id,
            "Fix rounding in order total please",
            vec![],
            false,
        )
        .unwrap();
    let renamed = t.core.sessions.get(&t.session.id).unwrap();
    assert_eq!(renamed.title, "Fix rounding in order");
    assert_eq!(renamed.worktree.as_ref().unwrap().branch, branch);
    assert_eq!(renamed.cwd, t.session.cwd);
    assert!(!renamed.auto_named);
    t.core
        .chat
        .send(&t.session.id, "Second message", vec![], false)
        .unwrap();
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().title,
        renamed.title
    );
    assert_eq!(
        t.core
            .sessions
            .get(&t.session.id)
            .unwrap()
            .worktree
            .unwrap()
            .branch,
        branch
    );
}

#[test]
fn send_rejects_empty_and_missing_attachment() {
    let t = setup("claude-steer.jsonl", false, false);
    assert!(t
        .core
        .chat
        .send(&t.session.id, "", vec![], false)
        .unwrap_err()
        .to_string()
        .contains("empty"));
    assert!(t
        .core
        .chat
        .send(&t.session.id, " \n\t", vec![], false)
        .unwrap_err()
        .to_string()
        .contains("empty"));
    assert!(t
        .core
        .chat
        .send(&t.session.id, "x", vec!["C:/missing.png".into()], false)
        .unwrap_err()
        .to_string()
        .contains("C:/missing.png"));
    assert!(messages(&t).is_empty());
}

// S-SE-12
#[tokio::test]
async fn first_message_bounds_branch_recipe_and_uses_slug_on_timeout() {
    let t = setup("claude-steer.jsonl", true, false);
    t.core
        .settings
        .set(
            serde_json::from_value(json!({
                "claude_path": env!("CARGO_BIN_EXE_fake-agent"),
                "source_control": {"recipes": {"branch_name": {"agent": "claude"}}}
            }))
            .unwrap(),
        )
        .unwrap();
    let cwd = Path::new(&t.session.cwd);
    std::fs::write(
        cwd.join("source-control-response.json"),
        r#"{"result":"slow-ai-name"}"#,
    )
    .unwrap();
    std::fs::write(cwd.join("source-control-sleep-ms.txt"), "60000").unwrap();
    let start = std::time::Instant::now();
    let outcome = t
        .core
        .chat
        .send(&t.session.id, "Fix slow naming", vec![], false)
        .unwrap();
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(25),
        "chat.send took {elapsed:?}"
    );
    assert!(
        elapsed >= Duration::from_secs(9),
        "fake agent did not exercise timeout: {elapsed:?}"
    );
    assert_eq!(outcome, SendOutcome::Sent);
    assert!(cwd.join("source-control-prompt.txt").exists());
    assert_eq!(
        t.core
            .sessions
            .get(&t.session.id)
            .unwrap()
            .worktree
            .unwrap()
            .branch,
        "test-user/fix-slow-naming"
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        t.core
            .sessions
            .get(&t.session.id)
            .unwrap()
            .worktree
            .unwrap()
            .branch,
        "test-user/fix-slow-naming"
    );
    assert_eq!(
        ac_core::git::run_git(cwd, &["branch", "--show-current"])
            .unwrap()
            .trim(),
        "test-user/fix-slow-naming"
    );
}

// S-CH-4: reject oversized images before touching the transcript or session.
#[test]
fn oversized_image_does_not_change_session_or_transcript() {
    let t = setup("claude-steer.jsonl", true, false);
    let path = t._data.path().join("large.png");
    // S-IMG-1: an image by its content, so the size limit applies.
    std::fs::write(&path, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    extend_sparse(
        &std::fs::OpenOptions::new().write(true).open(&path).unwrap(),
        5 * 1024 * 1024 + 1,
    )
    .unwrap();
    let before = t.core.sessions.get(&t.session.id).unwrap();
    let transcript = t.core.sessions.open(&t.session.id, 0).unwrap().items;
    let error = t
        .core
        .chat
        .send(
            &t.session.id,
            "image",
            vec![path.to_string_lossy().into_owned()],
            false,
        )
        .unwrap_err();
    assert_eq!(error.to_string(), "Image is larger than 5 MB: large.png");
    assert_eq!(t.core.sessions.get(&t.session.id).unwrap(), before);
    assert_eq!(
        t.core.sessions.open(&t.session.id, 0).unwrap().items,
        transcript
    );
}

#[tokio::test]
async fn process_crash_sets_error_and_keeps_queue() {
    let t = setup("claude-steer.jsonl", false, true);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    wait_until(|| {
        t.core
            .sessions
            .open(&t.session.id, 0)
            .unwrap()
            .items
            .iter()
            .any(|i| matches!(i.event, AgentEvent::ToolStarted { .. }))
    })
    .await;
    t.core
        .chat
        .send(&t.session.id, "later", vec![], false)
        .unwrap();
    t.core
        .chat
        .with_test_handle(&t.session.id, |_, h| h.interrupt())
        .unwrap();
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::Error).await;
    assert_eq!(t.core.queue.list(&t.session.id).unwrap().len(), 1);
    assert_eq!(messages(&t), [("first".into(), false)]);
    assert!(!log(&t).iter().any(|v| v["message"]["content"] == "later"));
    // S-CH-20: the crash holds the queue and says why
    assert_eq!(
        t.core.sessions.get(&t.session.id).unwrap().queue_hold,
        Some(QueueHold::Failed)
    );
}

// S-CH-20, S-SW-11: a message queued during a turn that hits the usage limit is not sent into it. The queue says why,
// and Resume sends it.
#[tokio::test]
async fn a_limit_holds_the_queue() {
    let t = setup("limits/claude-limit-rejected.jsonl", false, false);
    reset_ahead(&t);
    gate_the_result(&t, |_| {});
    let id = t.session.id.clone();
    first_then_later_queued(&t);
    // The turn ends; then, unless the queue is held, its end sends "later".
    wait_until(|| {
        got(&t, "later")
            || ac_core::testing::transcript_items(&t.core.sessions, &id)
                .iter()
                .any(|i| matches!(i.event, AgentEvent::TurnCompleted { .. }))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!got(&t, "later"), "the queued text went into the limit");
    assert_eq!(
        t.core.sessions.get(&id).unwrap().state,
        SessionState::WaitingInput
    );
    assert_eq!(t.core.queue.list(&id).unwrap().len(), 1);
    assert_eq!(holds(&t, &id).last(), Some(&Some(QueueHold::Limit)));
    // Resume: the hold goes and the first queued message is sent.
    assert_eq!(t.core.chat.queue_resume(&id).unwrap(), []);
    wait_until(|| got(&t, "later")).await;
    assert_eq!(t.core.sessions.get(&id).unwrap().queue_hold, None);
    assert_eq!(holds(&t, &id).last(), Some(&None));
}

// S-CH-20: a turn that failed holds the queue and the window hears why; a message the user sends lifts the hold.
#[tokio::test]
async fn a_failed_turn_holds_the_queue_and_says_so() {
    let t = setup("limits/claude-limit-rejected.jsonl", false, false);
    // The same turn with no refusal before it: its `result` is a plain failure.
    gate_the_result(&t, |rows| {
        rows.retain(|r| r["msg"]["type"] != "rate_limit_event");
        for row in rows.iter_mut().filter(|r| r["msg"]["type"] == "result") {
            row["msg"]["result"] = json!("API Error: 500");
        }
    });
    let id = t.session.id.clone();
    first_then_later_queued(&t);
    wait_until(|| t.core.sessions.get(&id).unwrap().state == SessionState::Error).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        holds(&t, &id).contains(&Some(QueueHold::Failed)),
        "the hold is announced: {:?}",
        holds(&t, &id)
    );
    assert!(
        !got(&t, "later"),
        "the queued text went into the failed session"
    );
    assert_eq!(t.core.queue.list(&id).unwrap().len(), 1);
    // A message of the user's own goes, and ends the hold.
    assert_eq!(
        t.core.chat.send(&id, "now", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    assert_eq!(t.core.sessions.get(&id).unwrap().queue_hold, None);
    assert_eq!(holds(&t, &id).last(), Some(&None));
    wait_until(|| got(&t, "now")).await;
    assert!(!got(&t, "later"));
}

// S-CH-20, S-RS-6: Stop ends the turn, and the turn's end does not send what was queued during it. The queue says why,
// and Resume sends it.
#[tokio::test]
async fn stop_holds_the_queue() {
    let t = setup("claude-steer.jsonl", false, false);
    let id = t.session.id.clone();
    assert_eq!(
        t.core.chat.send(&id, "first", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    // The turn runs (the agent waits at the gate), so the next message is queued and Stop reaches the turn.
    wait_until(|| {
        ac_core::testing::transcript_items(&t.core.sessions, &id)
            .iter()
            .any(|i| matches!(i.event, AgentEvent::ToolStarted { .. }))
    })
    .await;
    assert!(matches!(
        t.core.chat.send(&id, "later", vec![], false).unwrap(),
        SendOutcome::Queued { .. }
    ));
    t.core.chat.interrupt(&id).unwrap();
    // The turn ends; then, unless the queue is held, its end sends "later".
    wait_until(|| {
        got(&t, "later")
            || ac_core::testing::transcript_items(&t.core.sessions, &id)
                .iter()
                .any(|i| matches!(i.event, AgentEvent::TurnCompleted { .. }))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!got(&t, "later"), "the queued text went out after Stop");
    assert_eq!(t.core.queue.list(&id).unwrap().len(), 1);
    assert_eq!(
        t.core.sessions.get(&id).unwrap().queue_hold,
        Some(QueueHold::Stopped)
    );
    assert!(holds(&t, &id).contains(&Some(QueueHold::Stopped)));
    // Resume: the hold goes and the first queued message is sent.
    assert_eq!(t.core.chat.queue_resume(&id).unwrap(), []);
    wait_until(|| got(&t, "later")).await;
    assert_eq!(t.core.sessions.get(&id).unwrap().queue_hold, None);
    assert_eq!(holds(&t, &id).last(), Some(&None));
}

// S-SW-11: the limit that stopped a turn stays on the session, with the CLI's own words in the transcript, until the
// next turn starts.
#[tokio::test]
async fn a_limit_is_kept_on_the_session_until_the_next_turn() {
    let t = setup("limits/claude-limit-rejected.jsonl", false, false);
    reset_ahead(&t);
    let id = t.session.id.clone();
    assert_eq!(
        t.core.chat.send(&id, "first", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    wait_until(|| {
        t.core.sessions.get(&id).unwrap().state == SessionState::WaitingInput
            && ac_core::testing::transcript_items(&t.core.sessions, &id)
                .iter()
                .any(|i| matches!(i.event, AgentEvent::TurnCompleted { .. }))
    })
    .await;
    let session = t.core.sessions.get(&id).unwrap();
    let limit = session
        .switch
        .limit
        .expect("the limit is kept on the session");
    assert_eq!(limit.agent, ac_core::model::AgentKind::Claude);
    assert_eq!(limit.window.as_deref(), Some("five_hour"));
    assert!(limit.resets_at.is_some());
    let row = ac_core::testing::transcript_items(&t.core.sessions, &id)
        .into_iter()
        .map(|i| serde_json::to_value(&i.event).unwrap())
        .find(|e| e["type"] == "limit_reached")
        .expect("the transcript has the limit");
    assert_eq!(
        row["message"],
        "You've hit your 5-hour limit \u{b7} resets 2:30pm"
    );
    // The next turn starts: the session no longer carries the limit, and the window hears so before the turn's
    // first output.
    let before = t.sink.events().len();
    assert_eq!(
        t.core.chat.send(&id, "again", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    let after = t.sink.events()[before..].to_vec();
    let cleared = after
        .iter()
        .position(
            |e| matches!(e, CoreEvent::SessionChanged(s) if s.id == id && s.switch.limit.is_none()),
        )
        .expect("the end of the limit is announced");
    assert!(!after[..cleared].iter().any(|e| matches!(
        e,
        CoreEvent::TranscriptAppended { session_id, item }
            if *session_id == id && !matches!(item.event, AgentEvent::UserMessage { .. })
    )));
    assert!(t.core.sessions.get(&id).unwrap().switch.limit.is_none());
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "again")).await;
}

/// The `code` and `stderr_tail` of every exit in the transcript of `t`'s session.
fn exits(t: &Harness) -> Vec<(Option<i32>, Option<String>)> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::Exited {
                code, stderr_tail, ..
            } => Some((code, stderr_tail)),
            _ => None,
        })
        .collect()
}

/// Every line logged at info level or above in this test binary, as text, from the first call on.
fn loud_log() -> Arc<Mutex<Vec<String>>> {
    struct Loud(Arc<Mutex<Vec<String>>>);
    struct Text<'a>(&'a mut String);
    impl tracing::field::Visit for Text<'_> {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            self.0.push_str(&format!("{}={value:?} ", field.name()));
        }
    }
    impl tracing::Subscriber for Loud {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }
        fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            let mut text = String::new();
            span.record(&mut Text(&mut text));
            self.0.lock().unwrap().push(text);
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
            let mut text = String::new();
            values.record(&mut Text(&mut text));
            self.0.lock().unwrap().push(text);
        }
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut text = String::new();
            event.record(&mut Text(&mut text));
            self.0.lock().unwrap().push(text);
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    static LOUD: OnceLock<Arc<Mutex<Vec<String>>>> = OnceLock::new();
    LOUD.get_or_init(|| {
        let lines = Arc::default();
        tracing::subscriber::set_global_default(Loud(Arc::clone(&lines)))
            .expect("no other log subscriber in this test binary");
        lines
    })
    .clone()
}

// S-CH-8: an agent that ends at start shows what it printed on stderr under its exit. That text is the user's to see:
// it never reaches the log above debug.
#[tokio::test]
async fn a_crash_shows_what_the_agent_printed() {
    let loud = loud_log();
    // the session's agent starts with it and ends at once (code 3)
    let t = setup_with(
        "limits/claude-limit-rejected.jsonl",
        false,
        true,
        &[("AC_FAKE_STDERR", "config broken: bad key")],
    );
    wait_until(|| !exits(&t).is_empty()).await;
    let exits = exits(&t);
    assert_eq!(exits.len(), 1, "{exits:?}");
    assert_eq!(exits[0].0, Some(3));
    assert!(
        exits[0]
            .1
            .as_deref()
            .is_some_and(|tail| tail.contains("config broken: bad key")),
        "the exit carries what the agent printed: {exits:?}"
    );
    wait_until(|| t.core.sessions.get(&t.session.id).unwrap().state == SessionState::Error).await;
    let loud = loud.lock().unwrap();
    assert!(
        !loud.iter().any(|line| line.contains("config broken")),
        "the stderr tail was logged above debug: {loud:?}"
    );
}

// S-CH-8, S-RS-6: an exit the app caused (Stop ends an agent that does not end its turn) is not the agent's failure: it
// carries no stderr, so it stays a plain line.
#[tokio::test]
async fn an_exit_the_app_caused_carries_no_stderr() {
    let t = setup_with(
        "limits/claude-limit-rejected.jsonl",
        false,
        false,
        // after its `init` (the second line) the agent neither writes nor reads: Stop has to end it
        &[
            ("AC_FAKE_STDERR", "warning: a plugin did not load"),
            ("AC_FAKE_HANG_AFTER", "2"),
        ],
    );
    t.core.chat.set_stop_grace(Duration::from_millis(300));
    let id = t.session.id.clone();
    assert_eq!(
        t.core.chat.send(&id, "first", vec![], false).unwrap(),
        SendOutcome::Sent
    );
    wait_until(|| t.core.sessions.agent_ref(&id).unwrap().is_some()).await;
    t.core.chat.interrupt(&id).unwrap();
    wait_until(|| !exits(&t).is_empty()).await;
    let exits = exits(&t);
    assert!(
        exits
            .iter()
            .all(|(code, tail)| *code != Some(0) && tail.is_none()),
        "the app's own end shows the agent's stderr: {exits:?}"
    );
}

/// The conversations the transcript names as missing (S-CH-19), oldest first.
fn missing(t: &Harness) -> Vec<String> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::ConversationMissing { agent_ref } => Some(agent_ref),
            _ => None,
        })
        .collect()
}

/// The arguments of the agent's last start.
fn args(t: &Harness) -> Vec<String> {
    serde_json::from_str(&std::fs::read_to_string(&t.args).unwrap()).unwrap()
}

// S-CH-19: a chat whose saved conversation is gone names it and keeps it until the user starts a new conversation,
// which starts the agent without --resume. The same words from a run that resumed nothing, or that resumed another
// conversation, name nothing.
#[tokio::test]
async fn a_missing_conversation_offers_a_new_one() {
    // every start of the agent prints the refusal for "abc" on stderr and ends at once (code 3)
    let t = setup_with(
        "limits/claude-limit-rejected.jsonl",
        false,
        true,
        &[(
            "AC_FAKE_STDERR",
            "No conversation found with session ID: abc",
        )],
    );
    let id = t.session.id.clone();
    let state = || t.core.sessions.get(&id).unwrap().state;
    // the first start resumes nothing: the words are only the exit's
    wait_until(|| exits(&t).len() == 1).await;
    wait_until(|| state() == SessionState::Error).await;
    assert!(missing(&t).is_empty(), "{:?}", missing(&t));

    // another conversation: nothing is missing, and it is kept
    t.core.sessions.set_agent_ref(&id, "abd").unwrap();
    let _ = t.core.chat.send(&id, "first", vec![], false);
    wait_until(|| exits(&t).len() == 2).await;
    assert!(args(&t).windows(2).any(|a| a == ["--resume", "abd"]));
    assert!(missing(&t).is_empty(), "{:?}", missing(&t));
    assert_eq!(
        t.core.sessions.agent_ref(&id).unwrap().as_deref(),
        Some("abd")
    );

    // the conversation the CLI names
    t.core.sessions.set_agent_ref(&id, "abc").unwrap();
    let _ = t.core.chat.send(&id, "second", vec![], false);
    wait_until(|| exits(&t).len() == 3).await;
    assert!(args(&t).windows(2).any(|a| a == ["--resume", "abc"]));
    assert_eq!(missing(&t), ["abc"]);
    wait_until(|| state() == SessionState::Error).await;
    // never by itself: the conversation stays until the user starts a new one
    assert_eq!(
        t.core.sessions.agent_ref(&id).unwrap().as_deref(),
        Some("abc")
    );

    // Wake and Restart keep retrying the same saved conversation.
    t.core.wake_session(&id).unwrap();
    wait_until(|| exits(&t).len() == 4).await;
    assert!(args(&t).windows(2).any(|a| a == ["--resume", "abc"]));
    assert_eq!(
        t.core.sessions.agent_ref(&id).unwrap().as_deref(),
        Some("abc")
    );
    t.core.chat.restart(&id).unwrap();
    wait_until(|| exits(&t).len() == 5).await;
    assert!(args(&t).windows(2).any(|a| a == ["--resume", "abc"]));
    assert_eq!(
        t.core.sessions.agent_ref(&id).unwrap().as_deref(),
        Some("abc")
    );

    t.core.new_conversation(&id).unwrap();
    assert_eq!(t.core.sessions.agent_ref(&id).unwrap(), None);
    assert!(
        ac_core::testing::transcript_items(&t.core.sessions, &id)
            .iter()
            .any(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.conversation_new")),
        "no notice"
    );
    // the agent starts again, fresh; its same words name nothing now
    wait_until(|| exits(&t).len() == 6).await;
    assert!(!args(&t).iter().any(|a| a == "--resume"), "{:?}", args(&t));
    assert_eq!(missing(&t), ["abc", "abc", "abc"]);
    assert_eq!(t.core.sessions.agent_ref(&id).unwrap(), None);
    let items = ac_core::testing::transcript_items(&t.core.sessions, &id);
    let mut runs = std::collections::HashSet::new();
    for (index, item) in items.iter().enumerate() {
        if let AgentEvent::Exited { run_id, .. } = &item.event {
            assert!(
                runs.insert(run_id.clone().expect("exit has a run id")),
                "duplicate exit"
            );
            if matches!(
                items.get(index.wrapping_sub(1)).map(|i| &i.event),
                Some(AgentEvent::ConversationMissing { .. })
            ) {
                assert!(index > 0);
            }
        }
        if matches!(item.event, AgentEvent::ConversationMissing { .. }) {
            assert!(
                matches!(
                    items.get(index + 1).map(|i| &i.event),
                    Some(AgentEvent::Exited { .. })
                ),
                "missing must precede its exit"
            );
        }
    }
    assert_eq!(runs.len(), 6);
}

// S-CH-19: rejecting a terminal must neither forget its conversation nor append a notice.
#[tokio::test]
async fn a_terminal_cannot_start_a_new_conversation() {
    let t = setup("claude-steer.jsonl", false, false);
    let session = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.session.project_id.clone(),
            agent: ac_core::model::AgentKind::Blank,
            mode: ac_core::model::SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    t.core.sessions.set_agent_ref(&session.id, "keep").unwrap();
    let before = t.core.sessions.get(&session.id).unwrap();
    let transcript = ac_core::testing::transcript_items(&t.core.sessions, &session.id);
    assert!(matches!(
        t.core.new_conversation(&session.id),
        Err(ac_core::CoreError::Invalid(_))
    ));
    assert_eq!(t.core.sessions.get(&session.id).unwrap(), before);
    assert_eq!(
        t.core.sessions.agent_ref(&session.id).unwrap().as_deref(),
        Some("keep")
    );
    assert_eq!(
        ac_core::testing::transcript_items(&t.core.sessions, &session.id),
        transcript
    );
}

#[tokio::test]
async fn queue_send_now_removes_only_the_selected_message() {
    let t = setup("claude-steer.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    let SendOutcome::Queued { queued: a } =
        t.core.chat.send(&t.session.id, "a", vec![], false).unwrap()
    else {
        panic!("not queued")
    };
    let SendOutcome::Queued { queued: b } =
        t.core.chat.send(&t.session.id, "b", vec![], false).unwrap()
    else {
        panic!("not queued")
    };
    assert_eq!(
        t.core.chat.queue_send_now(&t.session.id, &b.id).unwrap(),
        [a]
    );
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "b")).await;
    assert_eq!(messages(&t).last(), Some(&("b".into(), true)));
    assert!(t
        .sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::QueueChanged { items, .. } if items.len() == 1)));
}

#[tokio::test]
async fn queue_remove_and_clear_announce_the_new_queue() {
    let t = setup("claude-steer.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    let SendOutcome::Queued { queued: a } =
        t.core.chat.send(&t.session.id, "a", vec![], false).unwrap()
    else {
        panic!("not queued")
    };
    let SendOutcome::Queued { queued: b } =
        t.core.chat.send(&t.session.id, "b", vec![], false).unwrap()
    else {
        panic!("not queued")
    };
    let announced = |len: usize| {
        t.sink.events().iter().rev().find_map(|e| match e {
            CoreEvent::QueueChanged { items, .. } => Some(items.len() == len),
            _ => None,
        }) == Some(true)
    };
    assert_eq!(t.core.chat.queue_remove(&t.session.id, &a.id).unwrap(), [b]);
    assert!(announced(1), "Delete tells the UI the new queue");
    assert_eq!(t.core.chat.queue_clear(&t.session.id).unwrap(), []);
    assert!(announced(0), "Clear all tells the UI the new queue");
    assert!(t.core.queue.list(&t.session.id).unwrap().is_empty());
}
