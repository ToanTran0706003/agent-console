//! S-MD-1, S-PM-4, S-CX-1: normalized controls from the documented offline protocol.
use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::agents::{claude, codex, Inbound};
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Session, SessionState,
};
use ac_core::Core;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

fn claude_recorded(name: &str) -> Vec<ac_core::model::AgentModel> {
    let mut state = Default::default();
    ac_core::agents::fixtures::cli_to_host(name)
        .iter()
        .flat_map(|line| claude::parse_line(line, &mut state))
        .filter_map(|i| match i {
            Inbound::Models(models) => Some(models),
            _ => None,
        })
        .last()
        .expect("the recording reports a catalog")
}

fn codex_recorded(name: &str) -> Vec<ac_core::model::AgentModel> {
    let mut state = Default::default();
    ac_core::agents::fixtures::cli_to_host(name)
        .iter()
        .flat_map(|line| codex::parse_line(line, &mut state))
        .filter_map(|i| match i {
            Inbound::Models(models) => Some(models),
            _ => None,
        })
        .last()
        .expect("the recording reports a catalog")
}

// S-MD-1: one row per model the CLI runs, keyed by its full id and named by its version; the aliases that run it
// (`default`, `opus`) fold into that row; the rows the CLI marks `overflow` are the older ones.
#[test]
fn claude_rows_are_the_versioned_models_of_the_recorded_list() {
    let models = claude_recorded("claude-model-controls.jsonl");
    let row = |id: &str| models.iter().find(|m| m.value == id).unwrap();
    assert_eq!(
        models.iter().map(|m| m.value.as_str()).collect::<Vec<_>>(),
        [
            "claude-opus-5-5",
            "claude-fable-5-2",
            "claude-sonnet-5-5",
            "claude-haiku-5-5",
            "claude-fable-5-1",
            "claude-haiku-4-5-20251001",
            "claude-sonnet-5",
            "claude-opus-5",
            "claude-fable-5",
            "claude-opus-4-8",
            "claude-opus-4-7",
            "claude-opus-4-6",
            "claude-sonnet-4-6",
        ]
    );
    assert_eq!(
        models
            .iter()
            .map(|m| m.display_name.as_str())
            .collect::<Vec<_>>(),
        [
            "Opus 5.5",
            "Fable 5.2",
            "Sonnet 5.5",
            "Haiku 5.5",
            "Fable 5.1",
            "Haiku 4.5",
            "Sonnet 5",
            "Opus 5",
            "Fable 5",
            "Opus 4.8",
            "Opus 4.7",
            "Opus 4.6",
            "Sonnet 4.6",
        ]
    );
    assert_eq!(
        models
            .iter()
            .filter(|m| m.is_default)
            .map(|m| m.value.as_str())
            .collect::<Vec<_>>(),
        ["claude-opus-5-5"]
    );
    let mut aliases = row("claude-opus-5-5").aliases.clone();
    aliases.sort();
    assert_eq!(aliases, ["default", "opus"]);
    assert_eq!(row("claude-fable-5-2").aliases, ["fable"]);
    assert!(row("claude-fable-5-1").aliases.is_empty());
    assert_eq!(
        models
            .iter()
            .filter(|m| !m.older)
            .map(|m| m.display_name.as_str())
            .collect::<Vec<_>>(),
        ["Opus 5.5", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5"]
    );
    assert_eq!(
        models
            .iter()
            .filter(|m| m.supports_fast)
            .map(|m| m.display_name.as_str())
            .collect::<Vec<_>>(),
        ["Opus 5.5", "Fable 5.2", "Opus 5", "Opus 4.8"]
    );
    // Ultracode rides on xhigh: Haiku 4.5 has no effort, Opus 4.6 and Sonnet 4.6 stop at high/max.
    assert_eq!(
        models
            .iter()
            .filter(|m| !m.supports_ultracode)
            .map(|m| m.display_name.as_str())
            .collect::<Vec<_>>(),
        ["Haiku 4.5", "Opus 4.6", "Sonnet 4.6"]
    );
    assert_eq!(
        row("claude-opus-5-5").supported_efforts,
        ["low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!(
        row("claude-opus-4-6").supported_efforts,
        ["low", "medium", "high", "max"]
    );
    assert!(row("claude-haiku-4-5-20251001")
        .supported_efforts
        .is_empty());
}

// S-MD-1: Codex rows keep the CLI's names; Fast is the tier named Fast; a model with a newer version of its family
// listed is an older one.
#[test]
fn codex_rows_carry_the_fast_tier_and_fold_older_versions_of_the_recorded_list() {
    let models = codex_recorded("codex-model-list.jsonl");
    assert_eq!(
        models
            .iter()
            .filter(|m| !m.older)
            .map(|m| m.display_name.as_str())
            .collect::<Vec<_>>(),
        [
            "GPT-6.2-Sol",
            "GPT-6.2-Astra",
            "GPT-6.1 Terra",
            "GPT-6-Luna"
        ]
    );
    assert_eq!(
        models
            .iter()
            .filter(|m| m.older)
            .map(|m| m.value.as_str())
            .collect::<Vec<_>>(),
        ["gpt-6.1-sol", "gpt-6-astra", "gpt-6-sol", "gpt-5.6-luna"]
    );
    assert!(models
        .iter()
        .all(|m| m.supports_fast && !m.supports_ultracode));
    assert_eq!(models[0].value, "gpt-6.2-sol");
    assert!(models[0].is_default);
    assert_eq!(
        models[0].supported_efforts,
        ["low", "medium", "high", "xhigh", "max", "ultra"]
    );
    assert_eq!(models[0].default_effort.as_deref(), Some("low"));
}

// S-MD-1: the stops are the model's own levels, weakest first, whatever order the agent lists them in.
#[test]
fn effort_levels_are_ordered_weakest_first() {
    let reply = json!({"id":4,"result":{"data":[{"id":"m","model":"m","displayName":"M","isDefault":true,
        "supportedReasoningEfforts":[{"reasoningEffort":"ultra"},{"reasoningEffort":"high"},{"reasoningEffort":"minimal"},{"reasoningEffort":"max"},{"reasoningEffort":"low"}]}],"nextCursor":null}});
    let items = codex::parse_line(&reply.to_string(), &mut Default::default());
    let Inbound::Models(models) = &items[0] else {
        panic!("model/list must expose its catalog");
    };
    assert_eq!(
        models[0].supported_efforts,
        ["minimal", "low", "high", "max", "ultra"]
    );
}

// S-MD-1
#[test]
fn claude_initialize_exposes_models_alongside_commands() {
    let reply = json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1","response":{
        "commands":[],"models":[{"value":"sonnet","displayName":"Sonnet","supportedEffortLevels":["low","high"]}]
    }}});
    let items = claude::parse_line(&reply.to_string(), &mut Default::default());
    assert!(matches!(&items[0], Inbound::Commands(commands) if commands.is_empty()));
    let models = items
        .iter()
        .find_map(|i| match i {
            Inbound::Models(models) => Some(models),
            _ => None,
        })
        .expect("initialize must expose its catalog");
    assert_eq!(models[0].value, "sonnet");
    assert_eq!(models[0].display_name, "Sonnet");
    assert_eq!(models[0].supported_efforts, ["low", "high"]);
}

// S-MD-1
#[test]
fn codex_model_list_exposes_supported_efforts() {
    let reply = json!({"id":4,"result":{"data":[{"id":"small","model":"small","displayName":"Small",
        "supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fast"}],"defaultReasoningEffort":"low"}],"nextCursor":null}});
    let items = codex::parse_line(&reply.to_string(), &mut Default::default());
    let Inbound::Models(models) = &items[0] else {
        panic!("model/list must expose its catalog");
    };
    assert_eq!(models[0].value, "small");
    assert_eq!(models[0].display_name, "Small");
    assert_eq!(models[0].supported_efforts, ["low"]);
    assert_eq!(models[0].default_effort.as_deref(), Some("low"));
}

// S-PM-4
#[test]
fn permission_suggestions_reach_the_host() {
    let reply = json!({"type":"control_request","request_id":"p","request":{"subtype":"can_use_tool","tool_name":"Write","input":{},
        "permission_suggestions":[{"type":"setMode","mode":"acceptEdits","destination":"session"}]}});
    let items = claude::parse_line(&reply.to_string(), &mut Default::default());
    assert!(
        matches!(&items[0], Inbound::PermissionAsk { choices, .. } if choices == &[PermissionDecision::AllowAlways])
    );
}

fn events(items: Vec<Inbound>) -> Vec<Value> {
    items
        .into_iter()
        .filter_map(|i| match i {
            Inbound::Event(e) => Some(serde_json::to_value(e).unwrap()),
            _ => None,
        })
        .collect()
}

// S-CX-1
#[test]
fn codex_context_usage_is_normalized() {
    let reply = json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{
        "total":{"totalTokens":168000},"last":{"totalTokens":84000,"inputTokens":83999,"outputTokens":1},"modelContextWindow":200000
    }}});
    assert_eq!(
        events(codex::parse_line(
            &reply.to_string(),
            &mut Default::default()
        )),
        [json!({"type":"context_usage","used_tokens":84000,"max_tokens":200000,"percent":42.0})]
    );
}

// S-CX-1
#[test]
fn claude_context_usage_is_normalized() {
    let reply = json!({"type":"control_response","response":{"subtype":"success","request_id":"context-1","response":{
        "percentage":81.5,"totalTokens":163000,"maxTokens":200000
    }}});
    assert_eq!(
        events(claude::parse_line(
            &reply.to_string(),
            &mut Default::default()
        )),
        [json!({"type":"context_usage","used_tokens":163000,"max_tokens":200000,"percent":81.5})]
    );
}

// S-PM-4
#[test]
fn additional_permission_answers_echo_only_the_supplied_protocol_values() {
    let suggestion = json!({"type":"setMode","mode":"acceptEdits","destination":"session"});
    let request = json!({"input":{"path":"a"},"permission_suggestions":[suggestion]});
    let answer: Value = serde_json::from_str(
        &claude::encode_permission_suggested("p", &PermissionDecision::AllowAlways, &request)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        answer["response"]["response"],
        json!({"behavior":"allow","updatedInput":{"path":"a"},"updatedPermissions":[suggestion]})
    );
    assert!(claude::encode_permission_suggested(
        "p",
        &PermissionDecision::AllowAlways,
        &json!({"input":{}})
    )
    .is_err());
    let rule = json!({"acceptWithExecpolicyAmendment":{"execpolicy_amendment":["git","status"]}});
    let params = json!({"availableDecisions":["accept","acceptForSession",rule,"cancel"]});
    for (decision, value) in [
        (
            PermissionDecision::AllowForSession,
            json!("acceptForSession"),
        ),
        (PermissionDecision::AllowWithExecpolicy, rule),
    ] {
        let answer: Value =
            serde_json::from_str(&codex::encode_permission("0", &decision, &params).unwrap())
                .unwrap();
        assert_eq!(
            answer,
            json!({"jsonrpc":"2.0","id":0,"result":{"decision":value}})
        );
        assert!(codex::encode_permission("0", &decision, &json!({})).is_err());
    }
}

struct Harness {
    core: Core,
    session: Session,
    fixture: PathBuf,
    log: PathBuf,
    args: PathBuf,
    _data: ac_core::testing::TestDir,
}

fn row(dir: &str, msg: Value) -> String {
    json!({"_dir":dir,"msg":msg}).to_string()
}
fn host(msg: Value) -> String {
    row("host->cli", msg)
}
fn cli(msg: Value) -> String {
    row("cli->host", msg)
}
fn script(rows: &[String]) -> String {
    rows.join("\n")
}
fn claude_init() -> Vec<String> {
    vec![
        host(json!({"type":"control_request"})),
        cli(
            json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1","response":{
                "commands":[],"models":[{"value":"sonnet","displayName":"Sonnet","supportedEffortLevels":["low","high"]}]
            }}}),
        ),
        cli(json!({"type":"system","subtype":"init","session_id":"conversation","model":"sonnet"})),
    ]
}

// S-SE-5, S-MD-1: Settings can choose defaults before any agent has started.
#[test]
fn g2_agent_models_without_sessions_use_offline_fallbacks() {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let values = |agent| {
        core.chat
            .agent_models(agent)
            .into_iter()
            .map(|m| m.value)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        values(AgentKind::Claude),
        ["default", "sonnet", "opus", "haiku"]
    );
    assert_eq!(values(AgentKind::Codex), ["gpt-6-luna", "gpt-6.1-sol"]);
    assert!(values(AgentKind::Blank).is_empty());
    assert!(core.sessions.list().unwrap().is_empty());
}

fn setup(kind: AgentKind, rows: Vec<String>) -> Harness {
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let root = data.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: root.to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let fixture = data.path().join("controls.jsonl");
    std::fs::write(&fixture, script(&rows)).unwrap();
    let log = data.path().join("stdin.jsonl");
    let args = data.path().join("args.json");
    core.chat.set_test_program(
        kind,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            ("AC_FAKE_FIXTURE".into(), fixture.to_string_lossy().into()),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
            ("AC_FAKE_ARGS_LOG".into(), args.to_string_lossy().into()),
        ],
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: kind,
            ..Default::default()
        })
        .unwrap();
    Harness {
        core,
        session,
        fixture,
        log,
        args,
        _data: data,
    }
}

fn sent(t: &Harness) -> Vec<Value> {
    std::fs::read_to_string(&t.log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}
fn current(t: &Harness) -> Session {
    t.core.sessions.get(&t.session.id).unwrap()
}
async fn wait(check: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("control operation completed");
}

// S-SE-5, S-MD-1: a report supplements fallbacks without duplicating aliases or other sessions' ids.
#[tokio::test]
async fn g2_agent_models_merge_reports_once_and_keep_them_for_this_run() {
    let custom =
        json!({"value":"new-model","displayName":"New model","supportedEffortLevels":["high"]});
    let t = setup(
        AgentKind::Claude,
        vec![
            host(json!({"type":"control_request"})),
            cli(
                json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1","response":{
                    "commands":[],"models":[custom, custom, {"value":"sonnet","displayName":"Reported Sonnet","supportedEffortLevels":["low","high"]}]
                }}}),
            ),
            cli(
                json!({"type":"system","subtype":"init","session_id":"conversation","model":"sonnet"}),
            ),
            host(json!({"type":"control_request"})),
        ],
    );
    wait(|| !t.core.chat.models(&t.session.id).is_empty()).await;
    let second = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.session.project_id.clone(),
            agent: AgentKind::Claude,
            ..Default::default()
        })
        .unwrap();
    wait(|| !t.core.chat.models(&second.id).is_empty()).await;
    let models = t.core.chat.agent_models(AgentKind::Claude);
    assert_eq!(
        models.iter().map(|m| m.value.as_str()).collect::<Vec<_>>(),
        ["default", "sonnet", "opus", "haiku", "new-model"]
    );
    assert_eq!(models[1].display_name, "Reported Sonnet");
    assert_eq!(models[1].supported_efforts, ["low", "high"]);
    assert!(!t
        .core
        .chat
        .agent_models(AgentKind::Codex)
        .iter()
        .any(|m| m.value == "new-model"));
    for id in [&t.session.id, &second.id] {
        t.core.chat.sleep(id).unwrap();
        t.core.sessions.delete(id, false).unwrap();
    }
    assert!(t.core.chat.models(&t.session.id).is_empty());
    assert_eq!(t.core.chat.agent_models(AgentKind::Claude), models);
}

// S-SE-5, S-MD-1: bound retained reports per agent across batches; keep updates at capacity.
#[tokio::test]
async fn g2_agent_models_cap_reports_per_agent_and_update_retained_ids() {
    let rows = |kind| {
        let mut rows = match kind {
            AgentKind::Claude => vec![host(json!({"type":"control_request"}))],
            AgentKind::Codex => vec![
                host(json!({"method":"initialize"})),
                cli(json!({"id":1,"result":{}})),
                host(json!({"method":"thread/start"})),
                cli(json!({"id":2,"result":{"thread":{"id":"thread"}}})),
                host(json!({"method":"model/list"})),
            ],
            AgentKind::Blank => unreachable!(),
        };
        for models in [
            (0..60).map(|i| json!({"value":format!("reported-{i:03}"),"model":format!("reported-{i:03}"),"displayName":"Original"})).collect::<Vec<_>>(),
            (0..120).map(|i| json!({"value":format!("reported-{i:03}"),"model":format!("reported-{i:03}"),"displayName":"Original"})).collect(),
            vec![json!({"value":"reported-000","model":"reported-000","displayName":"Updated"}), json!({"value":"overflow","model":"overflow","displayName":"Overflow"})],
        ] {
            rows.push(cli(match kind {
                AgentKind::Claude => json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1","response":{"commands":[],"models":models}}}),
                AgentKind::Codex => json!({"id":4,"result":{"data":models,"nextCursor":null}}),
                AgentKind::Blank => unreachable!(),
            }));
        }
        rows.push(host(json!({"type":"control_request"})));
        rows
    };
    let t = setup(AgentKind::Claude, rows(AgentKind::Claude));
    wait(|| {
        t.core
            .chat
            .models(&t.session.id)
            .iter()
            .any(|m| m.value == "overflow")
    })
    .await;
    std::fs::write(&t.fixture, script(&rows(AgentKind::Codex))).unwrap();
    t.core.chat.set_test_program(
        AgentKind::Codex,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![("AC_FAKE_FIXTURE".into(), t.fixture.to_string_lossy().into())],
    );
    let codex = t
        .core
        .sessions
        .create(CreateSessionInput {
            project_id: t.session.project_id.clone(),
            agent: AgentKind::Codex,
            ..Default::default()
        })
        .unwrap();
    wait(|| {
        t.core
            .chat
            .models(&codex.id)
            .iter()
            .any(|m| m.value == "overflow")
    })
    .await;
    for (kind, id) in [
        (AgentKind::Claude, &t.session.id),
        (AgentKind::Codex, &codex.id),
    ] {
        let models = t.core.chat.agent_models(kind);
        let reported: Vec<_> = models
            .iter()
            .filter(|m| m.value.starts_with("reported-"))
            .collect();
        assert_eq!(
            reported.len(),
            100,
            "retained catalog must be capped per agent"
        );
        assert_eq!(reported[0].value, "reported-000");
        assert_eq!(reported[0].display_name, "Updated");
        assert_eq!(reported[99].value, "reported-099");
        assert!(!models.iter().any(|m| m.value == "overflow"));
        t.core.chat.sleep(id).unwrap();
        t.core.sessions.delete(id, false).unwrap();
        assert_eq!(t.core.chat.agent_models(kind), models);
    }
}

// S-MD-1, S-CX-1, S-CX-2
#[tokio::test]
async fn claude_confirms_settings_refreshes_context_and_restores_settings_on_wake() {
    let mut rows = claude_init();
    rows.extend([
        host(json!({"type":"control_request"})),
        cli(json!({"type":"control_response","response":{"subtype":"success","request_id":"model-1","response":{}}})),
        host(json!({"type":"control_request"})),
        cli(json!({"type":"control_response","response":{"subtype":"success","request_id":"effort-2","response":{}}})),
        host(json!({"type":"user"})),
        cli(json!({"type":"result","total_cost_usd":0.25})),
        host(json!({"type":"control_request"})),
        cli(json!({"type":"control_response","response":{"subtype":"success","request_id":"context-3","response":{"totalTokens":84000,"maxTokens":200000,"percentage":42}}})),
        host(json!({"type":"control_request"})),
    ]);
    let t = setup(AgentKind::Claude, rows);
    let id = &t.session.id;
    wait(|| !t.core.chat.models(id).is_empty() && current(&t).state == SessionState::WaitingInput)
        .await;
    assert!(t
        .core
        .chat
        .set_model_settings(id, Some("sonnet".into()), Some("max".into()))
        .is_err());
    t.core
        .chat
        .set_model_settings(id, Some("sonnet".into()), Some("high".into()))
        .unwrap();
    wait(|| current(&t).effort.as_deref() == Some("high")).await;
    assert_eq!(current(&t).model.as_deref(), Some("sonnet"));
    t.core.chat.send(id, "hello", vec![], false).unwrap();
    wait(|| current(&t).context_usage.is_some()).await;
    assert_eq!(current(&t).cost_usd, Some(0.25));
    let messages = sent(&t);
    assert!(messages
        .iter()
        .any(|v| v["request"] == json!({"subtype":"set_model","model":"sonnet"})));
    assert!(messages.iter().any(|v| v["request"]
        == json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"high"}})));
    assert!(messages
        .iter()
        .any(|v| v["request"]["subtype"] == "get_context_usage"));
    t.core.chat.compact(id).unwrap();
    wait(|| {
        sent(&t)
            .iter()
            .any(|v| v["message"]["content"] == "/compact")
    })
    .await;
    t.core.chat.sleep(id).unwrap();
    let mut wake = claude_init();
    wake.extend([
        host(json!({"type":"control_request"})),
        cli(json!({"type":"control_response","response":{"subtype":"success","request_id":"effort-1","response":{}}})),
        host(json!({"type":"control_request"})),
    ]);
    std::fs::write(&t.fixture, script(&wake)).unwrap();
    let before = sent(&t).len();
    t.core.chat.wake(id).unwrap();
    wait(|| {
        sent(&t)[before..]
            .iter()
            .any(|v| v["request"]["subtype"] == "apply_flag_settings")
    })
    .await;
    let args: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(&t.args).unwrap()).unwrap();
    assert!(args.windows(2).any(|a| a == ["--model", "sonnet"]));
    assert!(args.windows(2).any(|a| a == ["--resume", "conversation"]));
    assert_eq!(current(&t).context_usage.unwrap().percent, 42.0);
    assert_eq!(current(&t).cost_usd, Some(0.25));
    t.core.chat.sleep(id).unwrap();
    let db = ac_core::db::Db::open(&t._data.path().join("agent-console.db")).unwrap();
    let saved: (Option<String>, Option<String>) = db
        .conn()
        .query_row(
            "SELECT model, effort FROM sessions WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(saved, (Some("sonnet".into()), Some("high".into())));
}

// S-MD-1, S-CX-1, S-CX-2
#[tokio::test]
async fn codex_settings_apply_to_next_turn_and_compaction_uses_its_rpc() {
    let t = setup(
        AgentKind::Codex,
        vec![
            host(json!({"method":"initialize"})),
            cli(json!({"id":1,"result":{}})),
            host(json!({"method":"thread/start"})),
            cli(json!({"id":2,"result":{"thread":{"id":"thread"},"model":"small"}})),
            host(json!({"method":"model/list"})),
            cli(
                json!({"id":4,"result":{"data":[{"model":"small","displayName":"Small","supportedReasoningEfforts":[{"reasoningEffort":"low"}],"defaultReasoningEffort":"low","isDefault":true}],"nextCursor":null}}),
            ),
            host(json!({"method":"turn/start"})),
            cli(json!({"method":"turn/started","params":{"turn":{"id":"turn"}}})),
            cli(
                json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"total":{"totalTokens":168000},"last":{"totalTokens":84000,"inputTokens":83999,"outputTokens":1},"modelContextWindow":200000}}}),
            ),
            cli(
                json!({"method":"turn/completed","params":{"turn":{"id":"turn","status":"completed"}}}),
            ),
            host(json!({"method":"thread/compact/start"})),
            cli(
                json!({"method":"turn/completed","params":{"turn":{"id":"compact","status":"completed"}}}),
            ),
            host(json!({"method":"turn/interrupt"})),
        ],
    );
    let id = &t.session.id;
    wait(|| !t.core.chat.models(id).is_empty()).await;
    t.core
        .chat
        .set_model_settings(id, Some("small".into()), Some("low".into()))
        .unwrap();
    assert!(!sent(&t).iter().any(|v| v["method"] == "turn/start"));
    t.core.chat.send(id, "hello", vec![], false).unwrap();
    wait(|| current(&t).context_usage.is_some() && current(&t).state == SessionState::WaitingInput)
        .await;
    let request = sent(&t)
        .into_iter()
        .find(|v| v["method"] == "turn/start")
        .unwrap();
    assert_eq!(request["params"]["model"], "small");
    assert_eq!(request["params"]["effort"], "low");
    assert_eq!(current(&t).context_usage.unwrap().percent, 42.0);
    assert_eq!(current(&t).cost_usd, None);
    t.core.chat.compact(id).unwrap();
    wait(|| {
        sent(&t)
            .iter()
            .any(|v| v["method"] == "thread/compact/start")
    })
    .await;
    let request = sent(&t)
        .into_iter()
        .find(|v| v["method"] == "thread/compact/start")
        .unwrap();
    assert_eq!(request["params"], json!({"threadId":"thread"}));
    t.core.chat.sleep(id).unwrap();
    assert!(t.core.chat.compact(id).is_err());
}

// S-MD-1
#[tokio::test]
async fn a_refused_claude_model_change_leaves_the_saved_model_unchanged() {
    let mut rows = claude_init();
    rows.extend([
        host(json!({"type":"control_request"})), cli(json!({"type":"control_response","response":{"subtype":"error","request_id":"model-1","error":"unavailable"}})),
        host(json!({"type":"control_request"})), cli(json!({"type":"control_response","response":{"subtype":"success","request_id":"effort-2","response":{}}})),
        host(json!({"type":"control_request"})),
    ]);
    let t = setup(AgentKind::Claude, rows);
    wait(|| !t.core.chat.models(&t.session.id).is_empty()).await;
    t.core
        .chat
        .set_model_settings(&t.session.id, Some("sonnet".into()), None)
        .unwrap();
    wait(|| t.core.sessions.open(&t.session.id, 0).unwrap().items.iter().any(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.model_settings_refused"))).await;
    assert_eq!(current(&t).model, None);
    t.core.chat.sleep(&t.session.id).unwrap();
}

// S-PM-4
#[tokio::test]
async fn suggested_permissions_reach_the_card_and_unavailable_answers_do_not_consume_the_request() {
    let mut rows = claude_init();
    let suggestion = json!({"type":"setMode","mode":"acceptEdits","destination":"session"});
    rows.extend([
        host(json!({"type":"user"})),
        cli(json!({"type":"control_request","request_id":"p","request":{"subtype":"can_use_tool","tool_name":"Write","input":{"path":"a"},"permission_suggestions":[suggestion]}})),
        host(json!({"type":"control_response"})),
        cli(json!({"type":"result","total_cost_usd":0.1})),
        host(json!({"type":"control_request"})),
        host(json!({"type":"control_request"})),
    ]);
    let t = setup(AgentKind::Claude, rows);
    let id = &t.session.id;
    t.core.chat.send(id, "write", vec![], false).unwrap();
    wait(|| current(&t).state == SessionState::NeedsPermission).await;
    let asked = t.core.sessions.open(id, 0).unwrap().items;
    assert!(asked.iter().any(|i| matches!(&i.event, AgentEvent::PermissionRequested { choices: Some(choices), .. } if choices == &[PermissionDecision::AllowAlways])));
    assert!(t
        .core
        .chat
        .answer_permission(id, "p", PermissionDecision::AllowForSession)
        .is_err());
    assert_eq!(current(&t).state, SessionState::NeedsPermission);
    t.core
        .chat
        .answer_permission(id, "p", PermissionDecision::AllowAlways)
        .unwrap();
    wait(|| sent(&t).iter().any(|v| v["type"] == "control_response")).await;
    let answer = sent(&t)
        .into_iter()
        .find(|v| v["type"] == "control_response")
        .unwrap();
    assert_eq!(
        answer["response"]["response"]["updatedPermissions"],
        json!([suggestion])
    );
    t.core.chat.sleep(id).unwrap();
}

// S-CX-1
#[test]
fn a_missing_or_zero_context_window_is_not_a_percentage() {
    for window in [Value::Null, json!(0)] {
        let reply = json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"last":{"totalTokens":20},"modelContextWindow":window}}});
        assert!(events(codex::parse_line(
            &reply.to_string(),
            &mut Default::default()
        ))
        .is_empty());
    }
}

/// The start of a Claude exchange, with the catalog of the recording.
fn claude_recorded_init() -> Vec<String> {
    let reply = ac_core::agents::fixtures::cli_to_host("claude-model-controls.jsonl")
        .into_iter()
        .find(|line| line.contains("\"init-1\""))
        .expect("the recording answers initialize");
    vec![
        host(json!({"type":"control_request"})),
        cli(serde_json::from_str(&reply).unwrap()),
        cli(
            json!({"type":"system","subtype":"init","session_id":"conversation","model":"claude-opus-5-5"}),
        ),
    ]
}

fn success(id: &str) -> String {
    cli(json!({"type":"control_response","response":{"subtype":"success","request_id":id}}))
}

// S-MD-1: Ultracode is effort xhigh plus `ultracode`; Fast is the `fastMode` flag setting; both only where the model
// offers them, and both come back after Sleep/Wake before the first message.
#[tokio::test]
async fn claude_sends_fast_and_ultracode_as_flag_settings_and_restores_them_on_wake() {
    let mut rows = claude_recorded_init();
    rows.extend([
        host(json!({"type":"control_request","request":{"subtype":"set_model"}})),
        success("model-1"),
        host(json!({"type":"control_request","request":{"subtype":"apply_flag_settings"}})),
        success("effort-2"),
        host(json!({"type":"control_request","request":{"subtype":"apply_flag_settings"}})),
        success("fast-3"),
        host(json!({"type":"control_request"})),
    ]);
    let t = setup(AgentKind::Claude, rows);
    let id = &t.session.id;
    wait(|| !t.core.chat.models(id).is_empty() && current(&t).state == SessionState::WaitingInput)
        .await;
    // Opus 4.6 has no xhigh, so no Ultracode; Haiku 5.5 has no Fast.
    assert!(t
        .core
        .chat
        .set_model_settings(id, Some("claude-opus-4-6".into()), Some("ultracode".into()))
        .is_err());
    t.core
        .chat
        .set_model_settings(id, Some("claude-opus-5-5".into()), Some("ultracode".into()))
        .unwrap();
    wait(|| current(&t).effort.as_deref() == Some("ultracode")).await;
    t.core.chat.set_fast(id, true).unwrap();
    wait(|| current(&t).fast == Some(true)).await;
    let messages = sent(&t);
    assert!(messages
        .iter()
        .any(|v| v["request"] == json!({"subtype":"set_model","model":"claude-opus-5-5"})));
    assert!(messages.iter().any(|v| v["request"]
        == json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"xhigh","ultracode":true}})));
    assert!(messages
        .iter()
        .any(|v| v["request"]
            == json!({"subtype":"apply_flag_settings","settings":{"fastMode":true}})));
    t.core.chat.sleep(id).unwrap();
    assert_eq!(current(&t).fast, Some(true), "kept across Sleep");
    let mut wake = claude_recorded_init();
    wake.extend([
        host(json!({"type":"control_request","request":{"subtype":"apply_flag_settings"}})),
        success("effort-1"),
        host(json!({"type":"control_request","request":{"subtype":"apply_flag_settings"}})),
        success("fast-2"),
        host(json!({"type":"control_request"})),
    ]);
    std::fs::write(&t.fixture, script(&wake)).unwrap();
    let before = sent(&t).len();
    t.core.chat.wake(id).unwrap();
    wait(|| {
        sent(&t)[before..]
            .iter()
            .any(|v| v["request"]["settings"]["fastMode"] == true)
    })
    .await;
    assert!(sent(&t)[before..].iter().any(|v| v["request"]
        == json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"xhigh","ultracode":true}})));
    let args: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(&t.args).unwrap()).unwrap();
    assert!(args.windows(2).any(|a| a == ["--model", "claude-opus-5-5"]));
    t.core.chat.sleep(id).unwrap();
    // An alias saved before rows were keyed by full id is still the row it runs.
    let saved = t
        .core
        .chat
        .set_model_settings(id, Some("opus".into()), Some("ultracode".into()))
        .unwrap();
    assert_eq!(saved.model.as_deref(), Some("opus"));
    t.core
        .chat
        .set_model_settings(id, Some("claude-haiku-5-5".into()), None)
        .unwrap();
    assert!(
        t.core.chat.set_fast(id, true).is_err(),
        "Haiku 5.5 has no Fast"
    );
    assert_eq!(t.core.chat.set_fast(id, false).unwrap().fast, Some(false));
}

// S-MD-1: Codex's Fast is the model's Fast tier on the next turn/start; off is the standard tier.
#[tokio::test]
async fn codex_sends_the_fast_tier_on_the_next_turn() {
    let list = ac_core::agents::fixtures::cli_to_host("codex-model-list.jsonl")
        .into_iter()
        .find(|line| line.contains("\"data\""))
        .expect("the recording answers model/list");
    let turn = |id: &str| {
        [
            host(json!({"method":"turn/start"})),
            cli(json!({"method":"turn/started","params":{"turn":{"id":id}}})),
            cli(
                json!({"method":"turn/completed","params":{"turn":{"id":id,"status":"completed"}}}),
            ),
        ]
    };
    let mut rows = vec![
        host(json!({"method":"initialize"})),
        cli(json!({"id":1,"result":{}})),
        host(json!({"method":"thread/start"})),
        cli(json!({"id":2,"result":{"thread":{"id":"thread"},"model":"gpt-6.2-sol"}})),
        host(json!({"method":"model/list"})),
        cli(serde_json::from_str(&list).unwrap()),
    ];
    rows.extend(turn("one"));
    rows.extend(turn("two"));
    rows.extend(turn("three"));
    rows.push(host(json!({"method":"turn/interrupt"})));
    let t = setup(AgentKind::Codex, rows);
    let id = &t.session.id;
    wait(|| !t.core.chat.models(id).is_empty()).await;
    let turns = || {
        sent(&t)
            .into_iter()
            .filter(|v| v["method"] == "turn/start")
            .collect::<Vec<_>>()
    };
    let idle = || current(&t).state == SessionState::WaitingInput;
    t.core.chat.send(id, "one", vec![], false).unwrap();
    wait(|| turns().len() == 1 && idle()).await;
    assert!(
        turns()[0]["params"].get("serviceTier").is_none(),
        "unset follows the CLI"
    );
    t.core.chat.set_fast(id, true).unwrap();
    assert_eq!(current(&t).fast, Some(true));
    t.core.chat.send(id, "two", vec![], false).unwrap();
    wait(|| turns().len() == 2 && idle()).await;
    assert_eq!(turns()[1]["params"]["serviceTier"], "priority");
    t.core.chat.set_fast(id, false).unwrap();
    t.core.chat.send(id, "three", vec![], false).unwrap();
    wait(|| turns().len() == 3).await;
    assert_eq!(turns()[2]["params"]["serviceTier"], "default");
    t.core.chat.sleep(id).unwrap();
}
