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
            account: None,
            resume_ref: None,
            model: Some(model),
            effort: None,
            program: None,
            extra_env: Vec::new(),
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
            // the commands and the mode of the agent are not part of what a turn does
            Ok(
                Inbound::Commands(_)
                | Inbound::Mode(_)
                | Inbound::Models(_)
                | Inbound::ModelChanged(_)
                | Inbound::EffortChanged(_),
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
