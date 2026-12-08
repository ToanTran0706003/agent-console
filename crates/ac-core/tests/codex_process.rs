use std::{
    path::Path,
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

use ac_core::{
    agents::{
        codex::CodexHandle,
        event::{AgentEvent, PermissionDecision},
        fixtures::fixture_path,
        spawn_agent, AgentHandle, Inbound, SpawnOptions,
    },
    model::AgentKind,
};
use serde_json::{json, Value};
use tempfile::NamedTempFile;

const TURN: &str = "codex-app-server-turn.jsonl";
const THREAD_ID: &str = "01a1e4aa-a550-7443-916f-f463151a6e61";

fn fake(name: &str, log: &Path) -> SpawnOptions {
    SpawnOptions {
        session_id: "test".into(),
        cwd: std::env::temp_dir(),
        account: None,
        resume_ref: None,
        model: None,
        effort: None,
        fast: None,
        program: Some(env!("CARGO_BIN_EXE_fake-agent").into()),
        extra_env: vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture_path(name).to_string_lossy().into_owned(),
            ),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into_owned()),
        ],
        permission_mode: Default::default(),
    }
}

fn recv_until(rx: &Receiver<Inbound>, predicate: impl Fn(&Inbound) -> bool) -> Inbound {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let inbound = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("timed out waiting for Codex inbound");
        if predicate(&inbound) {
            return inbound;
        }
        assert!(
            !matches!(
                inbound,
                Inbound::Event(AgentEvent::Error { .. } | AgentEvent::Exited { .. })
            ),
            "unexpected inbound: {inbound:?}"
        );
    }
}

fn read_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn fixture(rows: &[Value]) -> NamedTempFile {
    let file = NamedTempFile::new().unwrap();
    let text = rows
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(file.path(), text).unwrap();
    file
}

fn use_fixture(opts: &mut SpawnOptions, file: &NamedTempFile) {
    opts.extra_env.push((
        "AC_FAKE_FIXTURE".into(),
        file.path().to_string_lossy().into_owned(),
    ));
}

fn wait_started(rx: &Receiver<Inbound>) {
    recv_until(rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::SessionStarted { .. }))
    });
}

fn finish_permission_turn(h: &mut dyn AgentHandle, rx: &Receiver<Inbound>) {
    let Inbound::PermissionAsk { request_id, .. } =
        recv_until(rx, |i| matches!(i, Inbound::PermissionAsk { .. }))
    else {
        unreachable!()
    };
    h.answer_permission(&request_id, &PermissionDecision::Allow)
        .unwrap();
    recv_until(rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))
    });
    recv_until(rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0), .. }))
    });
}

#[test]
fn replays_codex_turn_end_to_end() {
    let (tx, rx) = channel();
    let log = NamedTempFile::new().unwrap();
    let args = NamedTempFile::new().unwrap();
    let mut opts = fake(TURN, log.path());
    opts.extra_env.push((
        "AC_FAKE_ARGS_LOG".into(),
        args.path().to_string_lossy().into_owned(),
    ));
    let mut h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    wait_started(&rx);
    h.send(
        "Create a file named hello2.txt containing the word hi. Do nothing else.",
        &[],
    )
    .unwrap();
    finish_permission_turn(&mut h, &rx);
    let sent = read_lines(log.path());
    assert_eq!(sent[0]["method"], "initialize");
    assert_eq!(sent[0]["id"], 1);
    assert_eq!(
        sent[0]["params"],
        json!({"clientInfo":{"name":"agent-console","title":null,"version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":false}})
    );
    assert_eq!(sent[1], json!({"jsonrpc":"2.0","method":"initialized"}));
    assert_eq!(sent[2]["method"], "thread/start");
    assert_eq!(sent[2]["id"], 2);
    assert_eq!(
        sent[2]["params"],
        json!({"cwd":std::env::temp_dir(),"approvalPolicy":"untrusted","sandbox":"workspace-write"})
    );
    assert_eq!(sent[4]["id"], 4);
    assert_eq!(sent[4]["method"], "model/list");
    assert_eq!(sent[5]["id"], 5);
    assert_eq!(sent[5]["method"], "turn/start");
    assert_eq!(sent[5]["params"]["threadId"], THREAD_ID);
    assert_eq!(sent[5]["params"]["input"][0]["text_elements"], json!([]));
    assert_eq!(
        sent[6],
        json!({"jsonrpc":"2.0","id":0,"result":{"decision":"accept"}})
    );
    let argv: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(args.path()).unwrap()).unwrap();
    assert_eq!(argv, ["app-server"]);
    h.shutdown();
}

#[test]
fn resume_uses_thread_resume() {
    let mut rows = read_lines(&fixture_path(TURN));
    rows.iter_mut()
        .find(|r| r["msg"]["method"] == "thread/start")
        .unwrap()["msg"]["method"] = json!("thread/resume");
    let recording = fixture(&rows);
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake(TURN, log.path());
    opts.resume_ref = Some("t-1".into());
    opts.model = Some("selected-model".into());
    use_fixture(&mut opts, &recording);
    let (tx, rx) = channel();
    let mut h = spawn_agent(
        AgentKind::Codex,
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    wait_started(&rx);
    h.send("resume", &[]).unwrap();
    finish_permission_turn(h.as_mut(), &rx);
    let sent = read_lines(log.path());
    assert_eq!(sent[2]["method"], "thread/resume");
    assert_eq!(
        sent[2]["params"],
        json!({"threadId":"t-1","cwd":std::env::temp_dir(),"approvalPolicy":"untrusted","sandbox":"workspace-write","model":"selected-model"})
    );
    assert_eq!(sent[5]["params"]["model"], "selected-model");
}

#[test]
fn startup_reads_rate_limits() {
    let mut rows = read_lines(&fixture_path(TURN));
    let start = rows
        .iter()
        .position(|r| r["msg"]["method"] == "turn/start")
        .unwrap();
    rows.splice(start..start, [
        json!({"_dir":"host->cli","msg":{"id":3,"method":"account/rateLimits/read","params":null}}),
        json!({"_dir":"cli->host","msg":{"id":3,"result":{"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":12,"resetsAt":0},"secondary":{"windowDurationMins":10080,"usedPercent":16,"resetsAt":1795162073}}}}}),
    ]);
    let recording = fixture(&rows);
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake(TURN, log.path());
    use_fixture(&mut opts, &recording);
    let (tx, rx) = channel();
    let mut h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    wait_started(&rx);
    assert_eq!(
        recv_until(&rx, |i| matches!(
            i,
            Inbound::Event(AgentEvent::RateLimit { .. })
        )),
        Inbound::Event(AgentEvent::RateLimit {
            window: "five_hour".into(),
            used_percent: 12.0,
            resets_at: Some("1970-01-01T00:00:00Z".into())
        })
    );
    assert_eq!(
        recv_until(&rx, |i| matches!(
            i,
            Inbound::Event(AgentEvent::RateLimit { .. })
        )),
        Inbound::Event(AgentEvent::RateLimit {
            window: "seven_day".into(),
            used_percent: 16.0,
            resets_at: Some("2026-11-20T08:07:53Z".into())
        })
    );
    h.send("hi", &[]).unwrap();
    finish_permission_turn(&mut h, &rx);
    let sent = read_lines(log.path());
    assert_eq!(
        sent[3],
        json!({"jsonrpc":"2.0","id":3,"method":"account/rateLimits/read","params":null})
    );
    assert_eq!(
        sent.iter()
            .filter(|m| m["method"] == "account/rateLimits/read")
            .count(),
        1
    );
}

#[test]
fn deny_with_reason_declines_then_steers() {
    assert_deny_reason_route(None);
}

// S-VI-15
#[test]
fn codex_subagent_deny_steers_the_child_turn() {
    assert_deny_reason_route(Some(("child-thread", "child-turn")));
}

fn assert_deny_reason_route(child: Option<(&str, &str)>) {
    let mut rows = read_lines(&fixture_path("codex-deny.jsonl"));
    let request = rows
        .iter_mut()
        .find(|row| row["msg"]["method"] == "item/fileChange/requestApproval")
        .unwrap();
    let params = &mut request["msg"]["params"];
    if let Some((thread_id, turn_id)) = child {
        params["threadId"] = json!(thread_id);
        params["turnId"] = json!(turn_id);
    }
    let expected_thread = params["threadId"].clone();
    let expected_turn = params["turnId"].clone();
    let approval = rows
        .iter()
        .position(|r| r["_dir"] == "host->cli" && r["msg"]["result"]["decision"] == "decline")
        .unwrap();
    // Keep the turn active until the reason is logged, without timing sleeps.
    rows.insert(
        approval + 1,
        json!({"_dir":"host->cli","msg":{"id":5,"method":"turn/steer"}}),
    );
    let recording = fixture(&rows);
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake("codex-deny.jsonl", log.path());
    use_fixture(&mut opts, &recording);
    let (tx, rx) = channel();
    let mut h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    h.send("create hello.txt", &[]).unwrap();
    let Inbound::PermissionAsk { request_id, .. } =
        recv_until(&rx, |i| matches!(i, Inbound::PermissionAsk { .. }))
    else {
        unreachable!()
    };
    h.answer_permission(
        &request_id,
        &PermissionDecision::Deny {
            reason: Some("read only".into()),
        },
    )
    .unwrap();
    loop {
        let inbound = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!matches!(
            inbound,
            Inbound::Event(AgentEvent::FileChanged { .. } | AgentEvent::Error { .. })
        ));
        if let Inbound::Event(AgentEvent::Exited { code, .. }) = inbound {
            assert_eq!(code, Some(0));
            break;
        }
    }
    let sent = read_lines(log.path());
    let decline = sent
        .iter()
        .position(|m| m["result"]["decision"] == "decline")
        .unwrap();
    assert_eq!(
        sent[decline],
        json!({"jsonrpc":"2.0","id":0,"result":{"decision":"decline"}})
    );
    assert_eq!(sent[decline + 1]["method"], "turn/steer");
    assert_eq!(
        sent[decline + 1]["params"]["input"][0]["text"],
        "Denied: read only"
    );
    assert_eq!(sent[decline + 1]["params"]["threadId"], expected_thread);
    assert_eq!(sent[decline + 1]["params"]["expectedTurnId"], expected_turn);
}

#[test]
fn steer_without_active_turn_starts_a_turn() {
    let log = NamedTempFile::new().unwrap();
    let (tx, rx) = channel();
    let mut h = CodexHandle::spawn(
        fake(TURN, log.path()),
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    wait_started(&rx);
    h.interrupt().unwrap();
    h.steer("x", &[]).unwrap();
    finish_permission_turn(&mut h, &rx);
    let sent = read_lines(log.path());
    assert_eq!(sent[5]["method"], "turn/start");
    assert_eq!(sent[5]["params"]["input"][0]["text"], "x");
    assert!(!sent
        .iter()
        .any(|m| m["method"] == "turn/steer" || m["method"] == "turn/interrupt"));
}

#[test]
fn interrupt_sends_turn_interrupt_with_active_turn() {
    let log = NamedTempFile::new().unwrap();
    let (tx, rx) = channel();
    let (active_tx, active_rx) = channel();
    let mut rows = read_lines(&fixture_path("codex-interrupt.jsonl"));
    let started = rows
        .iter()
        .position(|r| r["msg"]["method"] == "turn/started")
        .unwrap();
    // A Notice after turn/started is an observable barrier for the reader state.
    rows.insert(started + 1, json!({"_dir":"cli->host","msg":{"id":99,"method":"item/permissions/requestApproval","params":{}}}));
    let recording = fixture(&rows);
    let mut opts = fake("codex-interrupt.jsonl", log.path());
    use_fixture(&mut opts, &recording);
    let mut h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            if matches!(i, Inbound::Event(AgentEvent::Notice { .. })) {
                let _ = active_tx.send(());
            }
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    h.send("ping", &[]).unwrap();
    active_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    h.interrupt().unwrap();
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))
    });
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0), .. }))
    });
    let sent = read_lines(log.path());
    let interrupt = sent
        .iter()
        .find(|m| m["method"] == "turn/interrupt")
        .unwrap();
    assert_eq!(
        interrupt["params"],
        json!({"threadId":"01a1e518-acbd-7dc0-bee3-71d658c4a5fc","turnId":"01a1e518-adfd-7a12-9272-59332c2600fa"})
    );
}

#[test]
fn permissions_request_is_refused_with_notice() {
    let recording = fixture(&[
        json!({"_dir":"host->cli","msg":{"method":"initialize","id":1}}),
        json!({"_dir":"cli->host","msg":{"id":1,"result":{}}}),
        json!({"_dir":"host->cli","msg":{"method":"initialized"}}),
        json!({"_dir":"host->cli","msg":{"method":"thread/start","id":2}}),
        json!({"_dir":"cli->host","msg":{"id":2,"result":{"thread":{"id":"t"}}}}),
        json!({"_dir":"cli->host","msg":{"id":5,"method":"item/permissions/requestApproval","params":{}}}),
        json!({"_dir":"host->cli","msg":{"id":5,"error":{"code":-32601}}}),
        json!({"_dir":"cli->host","msg":{"id":"unknown","method":"future/request","params":{}}}),
        json!({"_dir":"host->cli","msg":{"id":"unknown","error":{"code":-32601}}}),
    ]);
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake(TURN, log.path());
    use_fixture(&mut opts, &recording);
    let (tx, rx) = channel();
    let _h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    assert_eq!(
        recv_until(&rx, |i| matches!(
            i,
            Inbound::Event(AgentEvent::Notice { .. })
        )),
        Inbound::Event(AgentEvent::Notice {
            text: "notice.codex_permissions_unsupported".into()
        })
    );
    recv_until(&rx, |i| {
        matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0), .. }))
    });
    let sent = read_lines(log.path());
    assert!(sent.contains(&json!({"jsonrpc":"2.0","id":5,"error":{"code":-32601,"message":"agent-console does not support permission profiles"}})));
    assert!(sent.contains(&json!({"jsonrpc":"2.0","id":"unknown","error":{"code":-32601,"message":"agent-console does not support this request"}})));
}

#[cfg(windows)]
#[test]
fn cmd_shim_runs_app_server() {
    let dir = ac_core::testing::temp_dir();
    let shim = dir.path().join("codex shim.cmd");
    std::fs::write(
        &shim,
        format!("@\"{}\" %*\r\n", env!("CARGO_BIN_EXE_fake-agent")),
    )
    .unwrap();
    let log = NamedTempFile::new().unwrap();
    let mut opts = fake(TURN, log.path());
    opts.program = Some(shim);
    let (tx, rx) = channel();
    let mut h = CodexHandle::spawn(
        opts,
        Arc::new(move |i| {
            let _ = tx.send(i);
        }),
    )
    .unwrap();
    h.send("hi", &[]).unwrap();
    finish_permission_turn(&mut h, &rx);
}
