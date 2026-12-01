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

use std::path::{Path, PathBuf};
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

// M25-T01: the session files the two CLIs write, and where a conversation can be resumed (PROTOCOLS "Session files on
// disk"). CEO P1: the CLIs run with their default login, through the CLI only, as the tests above do. These tests open
// only the files their own conversations wrote: Claude's by exact path (the folder-name rule applied to the test's own
// folder, and the session id the CLI returned); Codex's by listing the file NAMES of that day's `sessions` folder and
// opening the one whose name carries the thread id. They never list another project folder and never open a credential
// file. The test conversations stay in the CLIs' own history, as every live test's do.
//
// `AC_LIVE_HISTORY_COPY=<folder>` also copies each file as it is after its first two turns, which is how the fixtures in
// `fixtures/history/` were made (their README says how they were scrubbed).

const SECOND_PROMPT: &str = "Reply with only the word ok.";
const RECALL_PROMPT: &str = "What code word did I give you earlier in this conversation? Reply with only that word, or with the word none if there was none.";

fn remember_prompt(word: &str) -> String {
    format!("Remember the code word {word} for later in this conversation. Reply with only the word noted.")
}

/// A word no model guesses: it can only come from the conversation.
fn code_word() -> String {
    format!("kestrel{}", &uuid::Uuid::new_v4().simple().to_string()[..4])
}

/// One launch of an agent: the conversation it ran in, and the text of each answer.
struct Talk {
    agent_ref: Option<String>,
    answers: Vec<String>,
    /// Why the launch ended before its last prompt was answered (an error or an exit), if it did.
    ended: Option<String>,
}

/// Starts the agent in `cwd` (resuming `resume_ref` when given) as the app does, sends each prompt as its own turn and
/// collects the answers. The prompts need no tool: a permission request is denied.
fn talk(
    kind: AgentKind,
    model: &str,
    cwd: &Path,
    resume_ref: Option<&str>,
    prompts: &[&str],
) -> Talk {
    let (tx, rx) = mpsc::channel();
    let mut agent = spawn_agent(
        kind,
        SpawnOptions {
            session_id: "live-history".into(),
            cwd: cwd.to_path_buf(),
            account: None,
            resume_ref: resume_ref.map(str::to_owned),
            model: Some(model.into()),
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
    let mut talk = Talk {
        agent_ref: None,
        answers: Vec::new(),
        ended: None,
    };
    'prompts: for prompt in prompts {
        if let Err(error) = agent.send(prompt, &[]) {
            talk.ended = Some(format!("send: {error}"));
            break;
        }
        let deadline = Instant::now() + TURN_TIMEOUT;
        let mut answer = String::new();
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Inbound::PermissionAsk { request_id, .. }) => agent
                    .answer_permission(
                        &request_id,
                        &PermissionDecision::Deny {
                            reason: Some("no tool is needed".into()),
                        },
                    )
                    .expect("the answer is written"),
                Ok(Inbound::QuestionAsk { request_id, .. }) => agent
                    .answer_question(&request_id, None)
                    .expect("the refusal is written"),
                Ok(Inbound::Event(AgentEvent::SessionStarted { agent_ref, .. })) => {
                    talk.agent_ref = Some(agent_ref)
                }
                Ok(Inbound::Event(AgentEvent::AssistantText { text, .. })) => {
                    answer.push_str(&text)
                }
                Ok(Inbound::Event(AgentEvent::TurnCompleted { .. })) => {
                    talk.answers.push(answer);
                    break;
                }
                Ok(Inbound::Event(AgentEvent::Error { message })) => {
                    talk.ended = Some(message);
                    break 'prompts;
                }
                Ok(Inbound::Event(AgentEvent::Exited { code, .. })) => {
                    talk.ended = Some(format!("exited with {code:?}"));
                    break 'prompts;
                }
                Ok(_) => {}
                Err(_) => {
                    agent.shutdown();
                    panic!("no end of turn within {TURN_TIMEOUT:?}");
                }
            }
        }
    }
    agent.shutdown();
    talk
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"))
}

/// The CLIs' default login folders (or the folder the environment names), as the history scanner's roots.
fn claude_home() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home().join(".claude"), PathBuf::from)
}

fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME").map_or_else(|| home().join(".codex"), PathBuf::from)
}

/// Claude's folder under `projects` for a working folder: every character that is not an ASCII letter or digit becomes
/// `-`. The test proves it by opening the exact path; it never lists the folder to look.
fn claude_project_folder(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The rollout file of `thread`: the file names of today's `sessions\YYYY\MM\DD` folder (local date, then UTC date), and
/// only the file whose name carries the thread id is opened.
fn codex_rollout(thread: &str) -> PathBuf {
    let days = [
        chrono::Local::now().date_naive(),
        chrono::Utc::now().date_naive(),
    ];
    for day in days {
        let folder = codex_home()
            .join("sessions")
            .join(day.format("%Y").to_string())
            .join(day.format("%m").to_string())
            .join(day.format("%d").to_string());
        let Ok(names) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in names.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.contains(thread) && name.ends_with(".jsonl") {
                return entry.path();
            }
        }
    }
    panic!("no rollout file named for thread {thread} in today's sessions folder");
}

/// Every line of a JSON-lines file, parsed.
fn json_lines(path: &Path) -> Vec<serde_json::Value> {
    let text = read_text(path).unwrap_or_else(|| panic!("cannot read {}", path.display()));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}: {line}", path.display()))
        })
        .collect()
}

/// A line's kind: Claude's `type`; Codex's `type` and, under it, `payload.type` (`response_item/message`).
fn line_kind(line: &serde_json::Value) -> String {
    let kind = line["type"].as_str().unwrap_or("?").to_owned();
    match line["payload"]["type"].as_str() {
        Some(sub) => format!("{kind}/{sub}"),
        None => kind,
    }
}

/// The JSON paths of a line, down to `depth` levels; an array is `[]` and its items' paths go under it.
fn paths(
    value: &serde_json::Value,
    prefix: &str,
    depth: usize,
    out: &mut std::collections::BTreeSet<String>,
) {
    if depth == 0 {
        return;
    }
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                out.insert(path.clone());
                paths(inner, &path, depth - 1, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                paths(item, &format!("{prefix}[]"), depth, out);
            }
        }
        _ => {}
    }
}

/// Each kind of line in the file, with every JSON path it has (for `--nocapture`, and for the record in PROTOCOLS).
fn shape(
    lines: &[serde_json::Value],
) -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
    let mut shape = std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    for line in lines {
        paths(line, "", 4, shape.entry(line_kind(line)).or_default());
    }
    shape
}

/// Every (kind, path) the history parser reads is in the file.
fn assert_reads(name: &str, lines: &[serde_json::Value], reads: &[(&str, &str)]) {
    let shape = shape(lines);
    let missing: Vec<_> = reads
        .iter()
        .filter(|(kind, path)| !shape.get(*kind).is_some_and(|paths| paths.contains(*path)))
        .collect();
    assert!(
        missing.is_empty(),
        "{name}: missing {missing:?}; the file has {shape:#?}"
    );
}

/// Copies the file for the fixtures when `AC_LIVE_HISTORY_COPY` names a folder.
/// The folder must be outside the repository: the raw copy holds the account ids, the system prompt and the user's
/// instruction files, and one `git add -A` would publish a copy left in the working tree.
fn keep_copy(path: &Path, name: &str) {
    if let Some(folder) = std::env::var_os("AC_LIVE_HISTORY_COPY") {
        let folder = PathBuf::from(folder);
        std::fs::create_dir_all(&folder).expect("the copy folder");
        let folder = folder.canonicalize().expect("the copy folder");
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("the repository");
        assert!(
            !folder.starts_with(&repo),
            "AC_LIVE_HISTORY_COPY must name a folder outside the repository ({}): the raw copy holds account ids, \
             the system prompt and the user's instruction files",
            folder.display()
        );
        std::fs::copy(path, folder.join(name)).expect("the copy");
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/history")
        .join(name)
}

/// What the history parser reads from a Claude session file (PROTOCOLS "Session files on disk").
const CLAUDE_READS: &[(&str, &str)] = &[
    ("user", "sessionId"),
    ("user", "cwd"),
    ("user", "gitBranch"),
    ("user", "timestamp"),
    ("user", "version"),
    ("user", "message.role"),
    ("user", "message.content"),
    ("assistant", "sessionId"),
    ("assistant", "timestamp"),
    ("assistant", "message.model"),
    ("assistant", "message.content"),
    ("assistant", "message.content[].type"),
    ("assistant", "message.content[].text"),
];

// M25-T01: not live, so it runs in every check: the recorded fixture keeps every field the parser reads (an edit of
// the fixture, a scrub for one, cannot drop one unseen).
#[test]
fn claude_fixture_has_the_fields_the_parser_reads() {
    assert_reads(
        "claude fixture",
        &json_lines(&fixture("claude-session.jsonl")),
        CLAUDE_READS,
    );
}

/// What the history parser reads from a Codex rollout file (PROTOCOLS "Session files on disk").
const CODEX_READS: &[(&str, &str)] = &[
    ("session_meta", "payload.id"),
    ("session_meta", "payload.cwd"),
    ("session_meta", "payload.timestamp"),
    ("session_meta", "payload.cli_version"),
    ("turn_context", "payload.model"),
    ("event_msg/user_message", "timestamp"),
    ("event_msg/user_message", "payload.message"),
    ("event_msg/agent_message", "timestamp"),
    ("event_msg/agent_message", "payload.message"),
];

// M25-T01 (1) and (3)
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_claude_session_file_and_resume_folder() {
    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
    let (own, other) = (TestRepo::new(), TestRepo::new());
    let word = code_word();
    let first = talk(
        AgentKind::Claude,
        &model,
        &own.path,
        None,
        &[remember_prompt(&word).as_str(), SECOND_PROMPT],
    );
    assert_eq!(
        (first.ended.as_deref(), first.answers.len()),
        (None, 2),
        "two turns"
    );
    let id = first
        .agent_ref
        .expect("SessionStarted carries the session id");

    let file = claude_home()
        .join("projects")
        .join(claude_project_folder(&own.path))
        .join(format!("{id}.jsonl"));
    assert!(
        file.is_file(),
        "the folder-name rule gives {}, and there is no file there",
        file.display()
    );
    keep_copy(&file, "claude-session.jsonl");
    let lines = json_lines(&file);
    println!(
        "claude {id}: {} lines, shape {:#?}",
        lines.len(),
        shape(&lines)
    );
    assert_reads("claude live file", &lines, CLAUDE_READS);
    assert_reads(
        "claude fixture",
        &json_lines(&fixture("claude-session.jsonl")),
        CLAUDE_READS,
    );

    // (1) From another folder the CLI finds the conversation too. The plan believed it would not; claude 2.1.333 on
    // 02/12/2026 answered with the code word (PROTOCOLS "Session files on disk"). Where the turns of that resume go
    // matters to the scanner: the conversation's own file, or a file under the other folder's name (exact paths only).
    let elsewhere = talk(
        AgentKind::Claude,
        &model,
        &other.path,
        Some(&id),
        &[RECALL_PROMPT],
    );
    let under_other = claude_home()
        .join("projects")
        .join(claude_project_folder(&other.path))
        .join(format!("{id}.jsonl"));
    println!(
        "claude resume from another folder: ended {:?}, answers {:?}, session {:?}; the own file went from {} to {} lines; a file of the id under the other folder: {}",
        elsewhere.ended,
        elsewhere.answers,
        elsewhere.agent_ref,
        lines.len(),
        json_lines(&file).len(),
        under_other.is_file()
    );
    assert!(
        elsewhere.ended.is_none() && elsewhere.answers.iter().any(|a| a.contains(&word)),
        "claude 2.1.333 finds the conversation from another folder"
    );
    // (3) From its own folder it does, and the agent knows the earlier turn.
    let back = talk(
        AgentKind::Claude,
        &model,
        &own.path,
        Some(&id),
        &[RECALL_PROMPT],
    );
    // Where the resumed turns went, for the scanner: the same file growing, or a file of a new id (exact paths only).
    let grown = json_lines(&file).len();
    let new_file = back
        .agent_ref
        .as_deref()
        .filter(|new| *new != id)
        .map(|new| file.with_file_name(format!("{new}.jsonl")));
    println!(
        "claude resume in its folder: ended {:?}, answers {:?}, session {:?}; the file went from {} to {grown} lines; a file of the new id: {:?}",
        back.ended,
        back.answers,
        back.agent_ref,
        lines.len(),
        new_file.as_deref().map(Path::is_file)
    );
    assert!(
        back.ended.is_none() && back.answers.iter().any(|a| a.contains(&word)),
        "the resumed agent knows the code word"
    );
    // Which folder the file's lines name after both resumes: the scanner takes a conversation's folder from them.
    let mut cwds = std::collections::BTreeMap::<&str, usize>::new();
    for line in json_lines(&file) {
        let Some(cwd) = line["cwd"].as_str() else {
            continue;
        };
        let which = if Path::new(cwd) == own.path {
            "own"
        } else if Path::new(cwd) == other.path {
            "other"
        } else {
            "neither"
        };
        *cwds.entry(which).or_default() += 1;
    }
    println!("claude: the cwd of the file's lines after both resumes: {cwds:?}");
}

/// `codex exec` as a terminal user runs it, in `cwd`; returns its standard output.
fn codex_exec(cwd: &Path, args: &[&str]) -> String {
    let program = ac_core::proc::resolve_program("codex").expect("codex on PATH");
    let mut command = ac_core::proc::cmd(program);
    command.current_dir(cwd).args(args);
    let out = ac_core::proc::run_capture(command, TURN_TIMEOUT).expect("codex exec ends");
    assert!(out.success, "codex {args:?}: {}", out.stderr);
    out.stdout
}

// M25-T01 (2) and (3)
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]
fn live_codex_rollout_file_and_resume_both_ways() {
    if !live() {
        return;
    }
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let own = TestRepo::new();
    let word = code_word();
    let first = talk(
        AgentKind::Codex,
        &model,
        &own.path,
        None,
        &[remember_prompt(&word).as_str(), SECOND_PROMPT],
    );
    assert_eq!(
        (first.ended.as_deref(), first.answers.len()),
        (None, 2),
        "two turns"
    );
    let id = first
        .agent_ref
        .expect("SessionStarted carries the thread id");

    let file = codex_rollout(&id);
    keep_copy(&file, "codex-rollout.jsonl");
    let lines = json_lines(&file);
    println!(
        "codex {id}: {} lines, shape {:#?}",
        lines.len(),
        shape(&lines)
    );
    assert_reads("codex live file", &lines, CODEX_READS);
    assert_reads(
        "codex fixture",
        &json_lines(&fixture("codex-rollout.jsonl")),
        CODEX_READS,
    );

    // (2) The terminal CLI continues a thread the app server started...
    let answer = codex_exec(
        &own.path,
        &[
            "exec",
            "-m",
            model.as_str(),
            "resume",
            id.as_str(),
            RECALL_PROMPT,
        ],
    );
    println!("codex exec resume of the app server's thread: {answer:?}");
    assert!(
        answer.contains(&word),
        "codex exec resume knows the code word"
    );
    // ...and the app server continues a thread the terminal CLI started.
    let word = code_word();
    let started = codex_exec(
        &own.path,
        &[
            "exec",
            "--json",
            "-m",
            model.as_str(),
            remember_prompt(&word).as_str(),
        ],
    );
    let thread = started
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|event| event["thread_id"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no thread id in codex exec --json: {started}"));
    let back = talk(
        AgentKind::Codex,
        &model,
        &own.path,
        Some(&thread),
        &[RECALL_PROMPT],
    );
    println!(
        "codex app server resume of a terminal thread: ended {:?}, answers {:?}",
        back.ended, back.answers
    );
    assert!(
        back.ended.is_none() && back.answers.iter().any(|a| a.contains(&word)),
        "the resumed agent knows the code word"
    );
}
