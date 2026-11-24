//! A maintenance hold is process-wide per host: this test has a process of its own so that its hold on the local
//! host never pauses another test's sends (the harness is chat_send.rs's).
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::agents::event::AgentEvent;
use ac_core::events::RecordingSink;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, SendOutcome, Session};
use ac_core::sessions::runtime::SessionRuntime;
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

fn setup(fixture: &str, auto: bool, crash: bool) -> Harness {
    let data = ac_core::testing::temp_dir();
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
    .expect("chat send timed out");
}

fn messages(t: &Harness) -> Vec<(String, bool)> {
    t.core
        .sessions
        .open(&t.session.id)
        .unwrap()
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

// S-UB-8: a hold paused "old"; the reboot then ended the agent. The next message wakes it as before T14, and the two
// go out oldest first.
#[tokio::test]
async fn send_after_hold_killed_agent_wakes_it_in_order() {
    let t = setup("claude-steer.jsonl", false, false);
    t.core
        .chat
        .send(&t.session.id, "first", vec![], false)
        .unwrap();
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "first")).await;
    let hold = ac_core::hosts::maintenance::hold_for_op(&t.session.host_id);
    assert!(matches!(
        t.core
            .chat
            .send(&t.session.id, "old", vec![], false)
            .unwrap(),
        SendOutcome::Queued { .. }
    ));
    t.core.chat.sleep(&t.session.id).unwrap();
    wait_until(|| !t.core.chat.is_running(&t.session.id)).await;
    drop(hold);
    t.core
        .chat
        .send(&t.session.id, "new", vec![], false)
        .unwrap();
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "old")).await;
    t.core
        .chat
        .with_test_handle(&t.session.id, |_, h| h.interrupt())
        .unwrap();
    wait_until(|| log(&t).iter().any(|v| v["message"]["content"] == "new")).await;
    wait_until(|| t.core.queue.list(&t.session.id).unwrap().is_empty()).await;
    let sent: Vec<String> = log(&t)
        .iter()
        .filter_map(|v| v["message"]["content"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(sent, ["first", "old", "new"]);
    assert_eq!(
        messages(&t),
        [
            ("first".into(), false),
            ("old".into(), false),
            ("new".into(), false)
        ]
    );
}
