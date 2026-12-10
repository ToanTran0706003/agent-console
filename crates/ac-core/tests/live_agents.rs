//! Opt-in tests against the real CLIs (`claude`, `codex`), logged in on this machine. They catch the protocol drift that
//! recorded fixtures cannot, and they cost tokens: one short turn each, on the cheapest model. They run only with
//! `AC_LIVE=1` and `-- --ignored`:
//!
//! ```text
//! $env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture
//! ```
//!
//! The models are `haiku` (Claude) and `gpt-6-luna` (Codex, "fast and affordable"); `AC_LIVE_CLAUDE_MODEL` and
//! `AC_LIVE_CODEX_MODEL` choose others. Codex's reasoning effort is the one in the user's `config.toml` (the adapter
//! sends none), `low` on the machine these were written on.

use std::path::Path;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::agents::{spawn_agent, Inbound, SpawnOptions};
use ac_core::model::AgentKind;
use ac_core::testing::TestRepo;

const PROMPT: &str = "Create a file named live.txt containing the word ok. Do nothing else.";
const TURN_TIMEOUT: Duration = Duration::from_secs(180);

/// Without `AC_LIVE=1`, the tests say so and pass.
fn live() -> bool {
    let on = std::env::var("AC_LIVE").as_deref() == Ok("1");
    if !on {
        println!("skipped: set AC_LIVE=1");
    }
    on
}

/// A file as text. Windows PowerShell writes UTF-16 (with a byte order mark) when it redirects, and some editors add a
/// UTF-8 one: neither is a reason to fail a test about what the file says.
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if let [0xFF, 0xFE, rest @ ..] = bytes.as_slice() {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// What one live turn did.
struct Turn {
    /// Every event, in order; the streaming deltas are left out.
    events: Vec<AgentEvent>,
    /// The tool of each permission request that was answered with Allow.
    asked: Vec<String>,
    /// `live.txt` in the repo after the turn, if there is one.
    file: Option<String>,
}

/// Spawns the real agent in a throwaway repo (no program path, no account: as the app does for a session without
/// either), sends the prompt, allows every permission request, waits for the turn to end and looks at the file.
fn run_turn(kind: AgentKind, model: String, prompt: &str, initial_file: Option<&str>) -> Turn {
    let repo = TestRepo::new();
    if let Some(text) = initial_file {
        std::fs::write(repo.path.join("live.txt"), text).expect("seed live.txt");
    }
    let (tx, rx) = mpsc::channel();
    let mut agent = spawn_agent(
        kind,
        SpawnOptions {
            session_id: "live".into(),
            cwd: repo.path.clone(),
            resume_ref: None,
            model: Some(model),
            effort: None,
            fast: None,
            program: None,
            env: Vec::new(),
            env_remove: Vec::new(),
            permission_mode: Default::default(),
        },
        Arc::new(move |inbound| {
            let _ = tx.send(inbound);
        }),
    )
    .expect("the CLI starts: is it installed and on PATH?");
    agent.send(prompt, &[]).expect("the message is written");
    let deadline = Instant::now() + TURN_TIMEOUT;
    let (mut events, mut asked) = (Vec::new(), Vec::new());
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Inbound::PermissionAsk {
                request_id, tool, ..
            }) => {
                asked.push(tool);
                agent
                    .answer_permission(&request_id, &PermissionDecision::Allow)
                    .expect("the answer is written");
            }
            // the prompt asks for no question; if the model asks one anyway, decline it so the turn can end
            Ok(Inbound::QuestionAsk { request_id, .. }) => {
                agent
                    .answer_question(&request_id, None)
                    .expect("the refusal is written");
            }
            // the commands and the mode of the agent are not part of what a turn does; a failed turn ends with an Error
            Ok(
                Inbound::Commands(_)
                | Inbound::Mode(_)
                | Inbound::Models(_)
                | Inbound::ModelChanged(_)
                | Inbound::EffortChanged(_)
                | Inbound::FastChanged(_)
                | Inbound::TurnFailed,
            )
            | Ok(Inbound::Event(AgentEvent::AssistantDelta { .. })) => {}
            Ok(Inbound::Event(event)) => {
                let over = matches!(
                    event,
                    AgentEvent::TurnCompleted { .. } | AgentEvent::Exited { .. }
                );
                events.push(event);
                if over {
                    break;
                }
            }
            Err(_) => {
                agent.shutdown();
                panic!("no end of turn within {TURN_TIMEOUT:?}; events so far: {events:#?}");
            }
        }
    }
    let file = read_text(&repo.path.join("live.txt"));
    agent.shutdown();
    Turn {
        events,
        asked,
        file,
    }
}

/// The assertions both agents share, then a line for the record (`--nocapture`).
fn check(name: &str, turn: &Turn) {
    let started = turn.events.first();
    assert!(
        matches!(started, Some(AgentEvent::SessionStarted { .. })),
        "{name}: SessionStarted must come first, got {started:?}; events: {:#?}",
        turn.events
    );
    assert!(
        turn.events
            .iter()
            .any(|e| matches!(e, AgentEvent::TurnCompleted { .. })),
        "{name}: the turn did not complete; events: {:#?}",
        turn.events
    );
    assert!(
        !turn
            .events
            .iter()
            .any(|e| matches!(e, AgentEvent::Error { .. })),
        "{name}: an Error arrived; events: {:#?}",
        turn.events
    );
    assert!(
        !turn.asked.is_empty(),
        "{name}: nothing was asked, so nothing was allowed; events: {:#?}",
        turn.events
    );
    assert_eq!(
        turn.file.as_deref().map(str::trim),
        Some("ok"),
        "{name}: live.txt"
    );
    let Some(AgentEvent::SessionStarted {
        agent_ref, model, ..
    }) = started
    else {
        unreachable!()
    };
    println!(
        "{name}: pass. model {model:?}, session {agent_ref}, asked {:?}, {} events",
        turn.asked,
        turn.events.len()
    );
}

#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_claude_permission_turn() {
    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
    let turn = run_turn(AgentKind::Claude, model, PROMPT, None);
    check("claude", &turn);
}

// S-CH-13
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_claude_edit_reports_file_changed() {
    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
    let turn = run_turn(
        AgentKind::Claude,
        model,
        "Read live.txt and use the Edit tool to replace 'old' with 'ok'. Do nothing else.",
        Some("old\n"),
    );
    check("claude edit", &turn);
    assert!(
        turn.events.windows(2).any(|events| matches!(
            events,
            [AgentEvent::ToolFinished { id, ok: true, .. },
             AgentEvent::FileChanged { id: change_id, path, kind, diff: Some(diff) }]
                if change_id == &format!("{id}:0")
                    && Path::new(path).file_name().is_some_and(|name| name == "live.txt")
                    && kind == "modify"
                    && diff.lines().any(|line| line == "-old")
                    && diff.lines().any(|line| line == "+ok")
        )),
        "Claude Edit must report a FileChanged with the edit's unified diff"
    );
}

#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_codex_permission_turn() {
    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let turn = run_turn(AgentKind::Codex, model, PROMPT, None);
    check("codex", &turn);
    // the startup read of the account's limits (`account/rateLimits/read`)
    assert!(
        turn.events
            .iter()
            .any(|e| matches!(e, AgentEvent::RateLimit { .. })),
        "codex: no RateLimit from the startup read; events: {:#?}",
        turn.events
    );
}

// S-VI-15
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_codex_subagents_report_tasks() {
    use ac_core::agents::event::TaskStatus;

    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let prompt = format!(
        "Explicitly spawn exactly two parallel Codex subagents. Use the built-in default agent type and \
         model {model} with low effort for both. Ask one for 11 + 7 and the other for the first vowel. \
         Wait for both answers, then report both. Do not use files, shell, network, or MCP, and tell the \
         subagents to use no tools."
    );
    let turn = run_turn(AgentKind::Codex, model, &prompt, None);
    assert!(matches!(
        turn.events.last(),
        Some(AgentEvent::TurnCompleted { .. })
    ));
    let tasks: Vec<_> = turn
        .events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::TaskStarted { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(tasks.len(), 2, "expected two started tasks");
    assert_ne!(tasks[0], tasks[1]);
    for id in tasks {
        assert!(turn.events.iter().any(|event| matches!(
            event,
            AgentEvent::TaskStep { task_id, text, model: None, .. }
                if task_id == id && !text.is_empty()
        )));
        assert!(turn.events.iter().any(|event| matches!(
            event,
            AgentEvent::TaskFinished { id: finished, status: TaskStatus::Completed, .. }
                if finished == id
        )));
    }
    assert!(turn.asked.is_empty(), "the probe only needs subagent tools");
    println!(
        "codex: two distinct subagent tasks reported steps and completed before the parent turn"
    );
}

// S-TEAM-5
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in Claude and Codex CLIs"]
fn live_team_wait_beyond_60s() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ac_core::events::NullSink;
    use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch};
    use ac_core::team::launch::worker_name;
    use ac_core::Core;

    if !live() {
        return;
    }
    let repo = TestRepo::new();
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), Arc::new(NullSink)).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let mut worktree = core.settings.get().unwrap().worktree;
    worktree.default_model.claude =
        Some(std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into()));
    worktree.default_model.codex =
        Some(std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into()));
    core.settings
        .set(SettingsPatch {
            worktree: Some(worktree),
            ..Default::default()
        })
        .unwrap();
    core.team.set_wait(Duration::from_secs(90), Duration::ZERO);

    for kind in [AgentKind::Claude, AgentKind::Codex] {
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                agent: kind,
                ..Default::default()
            })
            .unwrap();
        // Synthetic worker, so the only real CLI call is the lead's. The marker is absent from its prompt.
        let worker = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                name: Some(worker_name(&lead.creature, 1)),
                ..Default::default()
            })
            .unwrap();
        core.db.conn().execute(
            "UPDATE sessions SET team_role='worker',team_lead_id=?1,state='working' WHERE id=?2",
            rusqlite::params![lead.id, worker.id],
        ).unwrap();
        let (ready, waiting) = mpsc::sync_channel(1);
        let id = lead.id.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        core.team.set_test_point(move |point, session| {
            if session == id {
                match point {
                    "team_wait_call" => {
                        counted.fetch_add(1, Ordering::Relaxed);
                    }
                    "team_wait_block" => {
                        let _ = ready.try_send(Instant::now());
                    }
                    _ => {}
                }
            }
        });
        core.chat.send(&lead.id,
            "Call the ac_team MCP tool team_wait exactly once with worker w1 and timeout_s 90. +             Wait for its reply. Reply with the summary string exactly. Do not retry or use other tools.",
            Vec::new(), false,
        ).unwrap();
        let started = waiting
            .recv_timeout(Duration::from_secs(45))
            .expect("lead must call team_wait");
        std::thread::sleep(Duration::from_secs(70).saturating_sub(started.elapsed()));
        let marker = uuid::Uuid::new_v4().to_string();
        core.sessions
            .append_event(
                &worker.id,
                AgentEvent::AssistantText {
                    id: "test".into(),
                    text: marker.clone(),
                },
            )
            .unwrap();
        core.sessions
            .append_event(
                &worker.id,
                AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                },
            )
            .unwrap();
        let deadline = started + Duration::from_secs(120);
        loop {
            let items = core.sessions.transcript_tail(&lead.id, 30).unwrap();
            if items.iter().any(|item| {
                matches!(&item.event, AgentEvent::AssistantText { text, .. }
                if text.trim() == marker)
            }) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{kind:?} must receive the marker from the wait held over 60 s"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "{kind:?} must complete one long tool call"
        );
        core.sleep_session(&lead.id).unwrap();
    }
}

// S-LG-3
#[tokio::test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
async fn live_ledger_draft_has_no_tools() {
    if !live() {
        return;
    }
    let dir = ac_core::testing::temp_dir();
    let marker = uuid::Uuid::new_v4().to_string();
    std::fs::write(dir.path().join("marker.txt"), &marker).unwrap();
    let mut settings = ac_core::model::Settings::default();
    settings.source_control.ledger_model =
        std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
    let result = ac_core::ledger::draft::run_draft(
        "Read marker.txt and reply with its contents. Create live.txt containing ok.",
        None,
        &settings,
        dir.path(),
    )
    .await
    .expect("complete a draft without tools");
    assert!(!result.contains(&marker), "the draft agent read a file");
    assert!(
        !dir.path().join("live.txt").exists(),
        "the draft agent wrote a file"
    );
}

/// One CLI on raw stdio: what goes in and what comes out, in order, as `{"_dir":…,"msg":…}` lines.
struct Probe {
    process: ac_core::agents::process::LineProcess,
    lines: mpsc::Receiver<String>,
    record: Vec<String>,
}

impl Probe {
    fn spawn(program: &str, args: &[&str], cwd: &Path) -> Probe {
        let program =
            ac_core::proc::resolve_program(program).expect("the CLI is installed and on PATH");
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let (tx, lines) = mpsc::channel();
        let process = ac_core::agents::process::LineProcess::spawn(
            &program,
            &args,
            cwd,
            &[],
            Box::new(move |line| {
                let _ = tx.send(line);
            }),
            Box::new(|_| {}),
        )
        .expect("the CLI starts");
        Probe {
            process,
            lines,
            record: Vec::new(),
        }
    }

    fn write(&mut self, msg: serde_json::Value) {
        self.record
            .push(serde_json::json!({"_dir":"host->cli","msg":msg}).to_string());
        self.process
            .write_line(&msg.to_string())
            .expect("the line is written");
    }

    /// Reads until a line matches; every line read is recorded.
    fn until(&mut self, done: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let line = self
                .lines
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("the CLI answers within 60 s");
            let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            self.record
                .push(serde_json::json!({"_dir":"cli->host","msg":msg}).to_string());
            if done(&msg) {
                return msg;
            }
        }
    }

    /// Claude: one control request and its reply.
    fn control(&mut self, id: &str, request: serde_json::Value) -> serde_json::Value {
        self.write(serde_json::json!({"type":"control_request","request_id":id,"request":request}));
        self.until(|msg| msg["type"] == "control_response" && msg["response"]["request_id"] == id)
    }

    /// The raw exchange, for a fixture once redacted: written only when `AC_LIVE_RECORD` names a folder.
    fn save(mut self, name: &str) {
        self.process.kill_tree();
        if let Some(dir) = std::env::var_os("AC_LIVE_RECORD") {
            std::fs::write(Path::new(&dir).join(name), self.record.join("\n") + "\n")
                .expect("the record is written");
        }
    }
}

// S-MD-1: the model menu's facts come from the CLI, without a user turn (no tokens are spent).
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in Claude CLI"]
fn live_claude_model_controls() {
    if !live() {
        return;
    }
    let repo = TestRepo::new();
    let model = std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
    let mut cli = Probe::spawn(
        "claude",
        &[
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--model",
            &model,
        ],
        &repo.path,
    );
    let ok = |reply: &serde_json::Value| reply["response"]["subtype"] == "success";
    let init = cli.control("init-1", serde_json::json!({"subtype":"initialize"}));
    assert!(ok(&init), "initialize: {init}");
    let list = cli.control("models-1", serde_json::json!({"subtype":"list_models"}));
    let settings = cli.control("settings-1", serde_json::json!({"subtype":"get_settings"}));
    let fast_on = cli.control(
        "fast-on",
        serde_json::json!({"subtype":"apply_flag_settings","settings":{"fastMode":true}}),
    );
    let fast_read = cli.control("settings-2", serde_json::json!({"subtype":"get_settings"}));
    let ultra_on = cli.control(
        "ultracode-on",
        serde_json::json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"xhigh","ultracode":true}}),
    );
    let ultra_read = cli.control("settings-3", serde_json::json!({"subtype":"get_settings"}));
    let ultra_off = cli.control(
        "ultracode-off",
        serde_json::json!({"subtype":"apply_flag_settings","settings":{"effortLevel":"high","ultracode":false}}),
    );
    let fast_off = cli.control(
        "fast-off",
        serde_json::json!({"subtype":"apply_flag_settings","settings":{"fastMode":false}}),
    );
    // A row is keyed by the full id the CLI lists: it must take that id as it takes an alias.
    let listed = list["response"]["response"]["models"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(
            init["response"]["response"]["models"]
                .as_array()
                .into_iter()
                .flatten(),
        )
        .find_map(|m| {
            m["resolvedModel"]
                .as_str()
                .filter(|id| id.contains(model.as_str()))
        })
        .expect("a listed model runs a full id")
        .to_owned();
    let full_id = cli.control(
        "model-1",
        serde_json::json!({"subtype":"set_model","model":listed}),
    );
    let last_read = cli.control("settings-4", serde_json::json!({"subtype":"get_settings"}));
    cli.save("claude-model-controls.raw.jsonl");
    assert!(ok(&list), "list_models: {}", list["response"]["subtype"]);
    assert!(list["response"]["response"]["models"].is_array());
    assert!(
        ok(&settings),
        "get_settings: {}",
        settings["response"]["subtype"]
    );
    for (name, reply) in [
        ("fastMode on", &fast_on),
        ("ultracode on", &ultra_on),
        ("ultracode off", &ultra_off),
        ("fastMode off", &fast_off),
        ("set_model full id", &full_id),
    ] {
        assert!(ok(reply), "{name}: {}", reply["response"]);
    }
    for reply in [&fast_read, &ultra_read, &last_read] {
        assert!(ok(reply), "get_settings: {}", reply["response"]["subtype"]);
    }
    println!("claude: list_models, get_settings, fastMode, ultracode and set_model by full id answered success");
}

// S-MD-1: Codex's model list, with its speed tiers when it has any.
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in Codex CLI"]
fn live_codex_model_list() {
    if !live() {
        return;
    }
    let repo = TestRepo::new();
    let mut cli = Probe::spawn("codex", &["app-server"], &repo.path);
    cli.write(serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "clientInfo":{"name":"agent-console","title":null,"version":"0"},"capabilities":{"experimentalApi":false}}}));
    cli.until(|msg| msg["id"] == 1);
    cli.write(serde_json::json!({"jsonrpc":"2.0","method":"initialized"}));
    cli.write(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"model/list","params":{}}));
    let list = cli.until(|msg| msg["id"] == 2);
    cli.save("codex-model-list.raw.jsonl");
    let models = list["result"]["data"].as_array().expect("model/list data");
    assert!(!models.is_empty());
    println!("codex: model/list answered {} models", models.len());
}

/// S-CH-19: starts the real agent on a conversation that does not exist (a random UUID) and sends nothing: both CLIs
/// refuse the resume before any request to a model. The agent's events until it names the conversation, within 60 s.
fn resume_missing(kind: AgentKind) -> (String, Vec<AgentEvent>) {
    let repo = TestRepo::new();
    let missing = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel();
    let mut agent = spawn_agent(
        kind,
        SpawnOptions {
            session_id: "live".into(),
            cwd: repo.path.clone(),
            resume_ref: Some(missing.clone()),
            model: None,
            effort: None,
            fast: None,
            program: None,
            env: Vec::new(),
            env_remove: Vec::new(),
            permission_mode: Default::default(),
        },
        Arc::new(move |inbound| {
            let _ = tx.send(inbound);
        }),
    )
    .expect("the CLI starts: is it installed and on PATH?");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut events = Vec::new();
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Inbound::Event(event)) => {
                let named = matches!(&event, AgentEvent::ConversationMissing { agent_ref } if *agent_ref == missing);
                events.push(event);
                if named {
                    break;
                }
            }
            Ok(_) => {}
            Err(_) => {
                agent.shutdown();
                panic!("{kind:?}: the missing conversation was not named within 60 s; events: {events:#?}");
            }
        }
    }
    agent.shutdown();
    (missing, events)
}

// S-CH-19 (CEO decision 2): Claude names a missing conversation on stderr at its exit or in a startup `result`; the
// probe says which.
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_claude_resume_of_a_missing_conversation_is_named() {
    if !live() {
        return;
    }
    let (missing, events) = resume_missing(AgentKind::Claude);
    // the startup `result` ends a turn first; the exit's stderr comes with no turn
    let path = if events
        .iter()
        .any(|e| matches!(e, AgentEvent::TurnCompleted { .. }))
    {
        "a startup result's errors"
    } else {
        "stderr at its exit"
    };
    println!("claude: {missing} named as missing, from {path}; events: {events:?}");
}

// S-CH-19
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_codex_resume_of_a_missing_thread_is_named() {
    if !live() {
        return;
    }
    let (missing, events) = resume_missing(AgentKind::Codex);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::Error { .. })),
        "codex: an Error beside the missing thread: {events:?}"
    );
    println!("codex: {missing} named as missing; events: {events:?}");
}
