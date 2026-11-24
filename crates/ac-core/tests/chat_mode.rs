//! S-PM-1: the permission mode of a chat session reaches the agent, follows what the agent confirms, and survives a Wake.
//! The replays are real recordings (`fixtures/protocol/*-mode.jsonl`) or one line cut from them; the fake agent plays the CLI.
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::error::ErrorCode;
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentDefaults, AgentKind, CreateSessionInput, PermissionMode,
    Session, SessionState, SettingsPatch,
};
use ac_core::testing::TestRepo;
use ac_core::Core;
use serde_json::{json, Value};

struct Harness {
    core: Core,
    session: Session,
    log: PathBuf,
    args: PathBuf,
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

/// `replay` is a recording (or lines of one); a row that waits for \`interrupt\` is added so the fake stays alive.
fn setup(kind: AgentKind, replay: &str, defaults: PermissionMode) -> Harness {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let defaults = AgentDefaults {
        permission_mode: defaults,
    };
    core.settings
        .set(match kind {
            AgentKind::Codex => SettingsPatch {
                codex_defaults: Some(defaults),
                ..Default::default()
            },
            _ => SettingsPatch {
                claude_defaults: Some(defaults),
                ..Default::default()
            },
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
    let gate = if kind == AgentKind::Codex {
        json!({"method":"turn/interrupt"})
    } else {
        json!({"type":"control_request","request":{"subtype":"interrupt"}})
    };
    let mut text = replay.trim_end().to_string();
    text.push_str(&format!("\n{}\n", json!({"_dir":"host->cli","msg":gate})));
    let fixture_path = data.path().join("replay.jsonl");
    std::fs::write(&fixture_path, text).unwrap();
    let log = data.path().join("stdin.jsonl");
    let args = data.path().join("args.json");
    core.chat.set_test_program(
        kind,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture_path.to_string_lossy().into(),
            ),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
            ("AC_FAKE_ARGS_LOG".into(), args.to_string_lossy().into()),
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
    Harness {
        core,
        session,
        log,
        args,
        _data: data,
        _repo: repo,
    }
}

async fn wait_until(what: &str, condition: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

fn mode(t: &Harness) -> PermissionMode {
    t.core.sessions.get(&t.session.id).unwrap().permission_mode
}

fn transcript(t: &Harness) -> Vec<AgentEvent> {
    ac_core::testing::transcript_items(&t.core.sessions, &t.session.id)
        .into_iter()
        .map(|i| i.event)
        .collect()
}

fn notices(t: &Harness) -> Vec<String> {
    transcript(t)
        .into_iter()
        .filter_map(|e| match e {
            AgentEvent::Notice { text } if text.starts_with("notice.mode.") => Some(text),
            _ => None,
        })
        .collect()
}

fn sent(t: &Harness) -> Vec<Value> {
    std::fs::read_to_string(&t.log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn spawn_args(t: &Harness) -> Vec<String> {
    serde_json::from_str(&std::fs::read_to_string(&t.args).unwrap()).unwrap()
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn row(dir: &str, msg: Value) -> String {
    json!({"_dir":dir,"msg":msg}).to_string()
}

// S-PM-1
#[tokio::test]
async fn claude_is_told_each_mode_and_the_session_follows_what_the_cli_confirms() {
    let t = setup(
        AgentKind::Claude,
        &recording("claude-mode.jsonl"),
        PermissionMode::Ask,
    );
    let id = t.session.id.clone();
    for (asked, then) in [
        (PermissionMode::AcceptEdits, "acceptEdits"),
        (PermissionMode::Ask, "default"),
        (PermissionMode::Bypass, "bypassPermissions"),
    ] {
        t.core.chat.set_permission_mode(&id, asked).unwrap();
        wait_until(&format!("{asked:?}"), || mode(&t) == asked).await;
        let modes: Vec<String> = sent(&t)
            .iter()
            .filter(|v| v["request"]["subtype"] == "set_permission_mode")
            .map(|v| v["request"]["mode"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(modes.last().map(String::as_str), Some(then));
    }
    // the turn of the recording runs under bypass: nothing is asked, the file is written
    t.core
        .chat
        .send(
            &id,
            "Create a file named mode.txt containing the word ok. Use the Write tool. Do nothing else.",
            vec![],
            false,
        )
        .unwrap();
    wait_until("the turn", || {
        transcript(&t)
            .iter()
            .any(|e| matches!(e, AgentEvent::TurnCompleted { .. }))
    })
    .await;
    assert_eq!(mode(&t), PermissionMode::Bypass);
    assert!(transcript(&t)
        .iter()
        .all(|e| !matches!(e, AgentEvent::PermissionRequested { .. })));
    // every change was noted once, in order; the status lines that repeat a mode already known add nothing
    assert_eq!(
        notices(&t),
        [
            "notice.mode.accept_edits",
            "notice.mode.ask",
            "notice.mode.bypass"
        ]
    );
}

// S-PM-1
#[tokio::test]
async fn a_new_session_is_spawned_in_the_mode_its_agent_defaults_to_and_bypass_stays_possible() {
    let t = setup(
        AgentKind::Claude,
        &row(
            "cli->host",
            json!({"type":"system","subtype":"status","status":null}),
        ),
        PermissionMode::AcceptEdits,
    );
    wait_until("the spawn line", || t.args.exists()).await;
    let args = spawn_args(&t);
    assert_eq!(flag(&args, "--permission-mode"), Some("acceptEdits"));
    assert!(args
        .iter()
        .any(|a| a == "--allow-dangerously-skip-permissions"));
    assert_eq!(mode(&t), PermissionMode::AcceptEdits);
}

// S-PM-1
#[tokio::test]
async fn the_mode_chosen_while_the_agent_sleeps_is_on_the_line_of_the_next_spawn() {
    let t = setup(
        AgentKind::Claude,
        &row(
            "cli->host",
            json!({"type":"system","subtype":"status","status":null}),
        ),
        PermissionMode::Ask,
    );
    let id = t.session.id.clone();
    wait_until("the first spawn", || t.args.exists()).await;
    assert_eq!(flag(&spawn_args(&t), "--permission-mode"), Some("manual"));
    t.core.chat.sleep(&id).unwrap();
    // nobody to ask: it is kept, shown, and noted at once
    t.core
        .chat
        .set_permission_mode(&id, PermissionMode::Bypass)
        .unwrap();
    assert_eq!(mode(&t), PermissionMode::Bypass);
    assert_eq!(notices(&t), ["notice.mode.bypass"]);
    std::fs::remove_file(&t.args).unwrap();
    t.core.chat.wake(&id).unwrap();
    wait_until("the second spawn", || t.args.exists()).await;
    let args = spawn_args(&t);
    assert_eq!(flag(&args, "--permission-mode"), Some("bypassPermissions"));
    assert!(args
        .iter()
        .any(|a| a == "--allow-dangerously-skip-permissions"));
}

// S-PM-1
#[tokio::test]
async fn a_mode_the_agent_leaves_on_its_own_is_followed_and_noted() {
    // approving a plan makes the CLI leave plan mode by itself, and it says so in a status line
    let replay = [
        row(
            "cli->host",
            json!({"type":"system","subtype":"status","status":null,"permissionMode":"plan"}),
        ),
        row(
            "cli->host",
            json!({"type":"system","subtype":"status","status":null,"permissionMode":"default"}),
        ),
        row(
            "cli->host",
            json!({"type":"system","subtype":"status","status":null,"permissionMode":"dontAsk"}),
        ),
    ]
    .join("\n");
    let t = setup(AgentKind::Claude, &replay, PermissionMode::Ask);
    wait_until("both notices", || notices(&t).len() == 2).await;
    assert_eq!(notices(&t), ["notice.mode.plan", "notice.mode.ask"]);
    assert_eq!(mode(&t), PermissionMode::Ask, "dontAsk has no name here");
}

// S-PM-1
#[tokio::test]
async fn a_mode_the_cli_refuses_is_said_and_leaves_the_session_as_it_was() {
    let replay = [
        row("host->cli", json!({"type":"control_request"})), // the initialize of the app
        row("host->cli", json!({"type":"control_request"})), // the request for bypass
        row(
            "cli->host",
            json!({"type":"control_response","response":{"subtype":"error","request_id":"mode-1","error":"bypass_not_launched"}}),
        ),
    ]
    .join("\n");
    let t = setup(AgentKind::Claude, &replay, PermissionMode::Ask);
    t.core
        .chat
        .set_permission_mode(&t.session.id, PermissionMode::Bypass)
        .unwrap();
    wait_until("the refusal", || {
        transcript(&t).iter().any(|e| {
            matches!(e, AgentEvent::Notice { text } if text == "notice.permission_mode_refused")
        })
    })
    .await;
    assert_eq!(mode(&t), PermissionMode::Ask);
    assert!(notices(&t).is_empty());
}

// S-PM-1
#[tokio::test]
async fn codex_carries_the_policy_on_the_thread_and_on_every_turn() {
    let t = setup(
        AgentKind::Codex,
        &recording("codex-mode.jsonl"),
        PermissionMode::Ask,
    );
    let id = t.session.id.clone();
    wait_until("thread/start", || {
        sent(&t).iter().any(|v| v["method"] == "thread/start")
    })
    .await;
    let thread = sent(&t)
        .into_iter()
        .find(|v| v["method"] == "thread/start")
        .unwrap();
    assert_eq!(thread["params"]["approvalPolicy"], "untrusted");
    assert_eq!(thread["params"]["sandbox"], "workspace-write");

    // Codex has no process to confirm: the change is kept and noted as soon as it is accepted
    t.core
        .chat
        .set_permission_mode(&id, PermissionMode::Bypass)
        .unwrap();
    assert_eq!(mode(&t), PermissionMode::Bypass);
    t.core.chat.send(&id, "first", vec![], false).unwrap();
    wait_until("the first turn", || {
        transcript(&t)
            .iter()
            .filter(|e| matches!(e, AgentEvent::TurnCompleted { .. }))
            .count()
            == 1
    })
    .await;
    let turns = || -> Vec<Value> {
        sent(&t)
            .into_iter()
            .filter(|v| v["method"] == "turn/start")
            .collect()
    };
    assert_eq!(turns()[0]["params"]["approvalPolicy"], "never");
    assert_eq!(
        turns()[0]["params"]["sandboxPolicy"],
        json!({"type":"dangerFullAccess"})
    );
    assert!(transcript(&t)
        .iter()
        .all(|e| !matches!(e, AgentEvent::PermissionRequested { .. })));

    // back to asking: the next turn says so, and the approval of the recording comes again
    t.core
        .chat
        .set_permission_mode(&id, PermissionMode::Ask)
        .unwrap();
    t.core.chat.send(&id, "second", vec![], false).unwrap();
    wait_until("the approval", || {
        t.core.sessions.get(&id).unwrap().state == SessionState::NeedsPermission
    })
    .await;
    assert_eq!(turns()[1]["params"]["approvalPolicy"], "untrusted");
    assert_eq!(
        turns()[1]["params"]["sandboxPolicy"],
        json!({"type":"workspaceWrite"})
    );
    let request = transcript(&t)
        .into_iter()
        .find_map(|e| match e {
            AgentEvent::PermissionRequested { request_id, .. } => Some(request_id),
            _ => None,
        })
        .expect("asked again under untrusted");
    t.core
        .chat
        .answer_permission(&id, &request, PermissionDecision::Allow)
        .unwrap();
    wait_until("the second turn", || {
        transcript(&t)
            .iter()
            .filter(|e| matches!(e, AgentEvent::TurnCompleted { .. }))
            .count()
            == 2
    })
    .await;
    assert_eq!(notices(&t), ["notice.mode.bypass", "notice.mode.ask"]);
}

// S-PM-1
#[tokio::test]
async fn codex_cannot_be_put_in_plan_mode_and_nothing_changes() {
    let t = setup(
        AgentKind::Codex,
        &row(
            "cli->host",
            json!({"method":"thread/status/changed","params":{}}),
        ),
        PermissionMode::Ask,
    );
    let error = t
        .core
        .chat
        .set_permission_mode(&t.session.id, PermissionMode::Plan)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::SessionModeUnavailable, "{error}");
    assert_eq!(mode(&t), PermissionMode::Ask);
    assert!(notices(&t).is_empty());
}
