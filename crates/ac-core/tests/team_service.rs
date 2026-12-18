//! M10-T14, M10-T15: the team service. Fake agents (`fake-agent`, a replay that only waits for an interrupt, so it
//! stays alive) play the CLIs; the loopback endpoint, its tokens and the git worktrees are real. What a CLI would
//! report (a finished turn, an error) the tests append to the worker's transcript, the way the runtime does.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ac_core::admit::QueueReason;
use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentDefaults, AgentKind, CreateSessionInput, PermissionMode,
    Project, ProjectPatch, SendOutcome, Session, SessionState, SettingsPatch, TeamRole,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::sessions::runtime_chat::Delivery;
use ac_core::settings_blocks::TeamSettings;
use ac_core::team::mcp::{CreateWorkerArgs, TeamOps};
use ac_core::team::{SpawnRequest, TeamService};
use ac_core::testing::TestRepo;
use ac_core::{Core, CoreError};
use serde_json::{json, Value};

/// The only row of the fake agent's replay: it waits for an interrupt that never comes, so the process lives until
/// the app ends it.
const GATE: &str =
    r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#;

/// What a plain Claude chat session is started with today (S-PM-1): the baseline `non_team_spawn_args_unchanged` pins.
const CLAUDE_ARGS: [&str; 12] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--permission-mode",
    "manual",
    "--allow-dangerously-skip-permissions",
    "--permission-prompt-tool",
    "stdio",
    "--include-partial-messages",
];

/// The CLIs of a core are the fake agent (it replays `gate.jsonl` of the data folder and logs its arguments there).
fn fake_agents(core: &Core, data: &Path) {
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                data.join("gate.jsonl").to_string_lossy().into(),
            ),
            (
                "AC_FAKE_ARGS_LOG".into(),
                data.join("args.json").to_string_lossy().into(),
            ),
        ],
    );
    // A test must never reach the user's real Codex.
    core.chat
        .set_test_program(AgentKind::Codex, "C:/nope/codex.exe".into(), vec![]);
}

struct Fixture {
    core: Core,
    sink: Arc<RecordingSink>,
    project: Project,
    data: PathBuf,
    args: PathBuf,
    repo: TestRepo,
    _data: ac_core::testing::TestDir,
}

impl Fixture {
    fn new() -> Fixture {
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
        std::fs::write(data.path().join("gate.jsonl"), GATE).unwrap();
        let args = data.path().join("args.json");
        fake_agents(&core, data.path());
        let fixture = Fixture {
            core,
            sink,
            project,
            data: data.path().to_path_buf(),
            args,
            repo,
            _data: data,
        };
        // The limits are the product's; the machine that runs the tests may be short of RAM or disk.
        fixture.limits(4, 8);
        fixture
    }

    fn limits(&self, per_session: u8, global: u8) {
        self.core
            .settings
            .set(SettingsPatch {
                team: Some(TeamSettings {
                    max_workers_per_session: per_session,
                    max_workers_global: global,
                    min_free_ram_mb: 0,
                    min_free_disk_gb: 0,
                    token_budget: 0,
                }),
                ..Default::default()
            })
            .unwrap();
    }

    fn skip_confirm(&self) {
        // The project does not ask. A call that asks anyway fails in seconds, not after the ten minutes of the product.
        self.core.team.set_confirm_wait(Duration::from_secs(5));
        self.set_skip_confirm(true);
    }

    /// The project asks again before it creates a worker (the default).
    fn ask_again(&self) {
        self.set_skip_confirm(false);
    }

    fn set_skip_confirm(&self, skip: bool) {
        let mut config = self.project.config.clone();
        config.workflow.team_skip_spawn_confirm = skip;
        self.core
            .projects
            .update(
                &self.project.id,
                ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();
    }

    fn create(&self, team: bool, agent: AgentKind) -> Session {
        self.core
            .sessions
            .create(CreateSessionInput {
                project_id: self.project.id.clone(),
                team: team.then_some(true),
                agent,
                ..Default::default()
            })
            .unwrap()
    }

    fn lead(&self) -> Session {
        self.create(true, AgentKind::Claude)
    }

    /// What the last started agent was launched with; the log is cleared so the next start can be told from it.
    fn take_args(&self) -> Vec<String> {
        wait_for("the agent's arguments", || self.args.exists());
        let args = serde_json::from_str(&std::fs::read_to_string(&self.args).unwrap()).unwrap();
        std::fs::remove_file(&self.args).unwrap();
        args
    }

    fn workers(&self) -> Vec<Session> {
        self.core
            .sessions
            .list()
            .unwrap()
            .into_iter()
            .filter(|s| matches!(s.team, Some(TeamRole::Worker { .. })))
            .collect()
    }

    fn endpoint(&self, lead: &Session) -> Endpoint {
        let text = std::fs::read_to_string(self.data.join("team").join(&lead.id).join("mcp.json"))
            .expect("the lead's mcp.json");
        let config: Value = serde_json::from_str(&text).unwrap();
        let server = &config["mcpServers"]["ac_team"];
        Endpoint {
            port: server["url"]
                .as_str()
                .unwrap()
                .strip_prefix("http://127.0.0.1:")
                .unwrap()
                .strip_suffix("/mcp")
                .unwrap()
                .parse()
                .unwrap(),
            token: server["headers"]["Authorization"]
                .as_str()
                .unwrap()
                .strip_prefix("Bearer ")
                .unwrap()
                .into(),
        }
    }

    fn wait_for_request(&self) -> SpawnRequest {
        wait_for("a spawn request", || !self.core.team.requests().is_empty());
        self.core.team.requests().remove(0)
    }

    fn transcript(&self, id: &str) -> Vec<AgentEvent> {
        ac_core::testing::transcript_items(&self.core.sessions, id)
            .into_iter()
            .map(|item| item.event)
            .collect()
    }

    /// A new `create_worker` call on its own thread (it may wait for the user).
    fn create_in_thread(
        &self,
        lead: &Session,
        args: CreateWorkerArgs,
    ) -> Receiver<Result<Value, CoreError>> {
        let (team, lead_id) = (self.core.team.clone(), lead.id.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(team.create_worker(&lead_id, args));
        });
        rx
    }

    /// The team token budget in tokens; 0 is off.
    fn budget(&self, tokens: u64) {
        let mut team = self.core.settings.get().unwrap().team;
        team.token_budget = tokens;
        self.core
            .settings
            .set(SettingsPatch {
                team: Some(team),
                ..Default::default()
            })
            .unwrap();
    }

    /// The session of the lead's worker `w<n>`: the app names it `<creature>-w<n>`.
    fn worker(&self, lead: &Session, handle: &str) -> Session {
        let name = format!("{}-{handle}", lead.creature);
        self.workers()
            .into_iter()
            .find(|w| w.title == name)
            .unwrap_or_else(|| panic!("no worker {name}"))
    }

    /// What the CLI reports when a turn ends: the tokens it used.
    fn finish_turn(&self, id: &str, input: u64, output: u64) {
        self.core
            .sessions
            .append_event(
                id,
                AgentEvent::TurnCompleted {
                    duration_ms: Some(10),
                    input_tokens: Some(input),
                    output_tokens: Some(output),
                    cost_usd: None,
                },
            )
            .unwrap();
    }

    fn notices(&self, id: &str) -> Vec<String> {
        self.transcript(id)
            .into_iter()
            .filter_map(|e| match e {
                AgentEvent::Notice { text } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// The app closes and starts again on the same data. Every agent ends, each session keeps the state it had (a
    /// deliberate exit is not a crash), and the new run finds them as a restart does.
    fn restart(&mut self) {
        let had_process: Vec<String> = self
            .core
            .sessions
            .list()
            .unwrap()
            .into_iter()
            .filter(|s| self.core.chat.is_running(&s.id))
            .map(|s| s.id)
            .collect();
        self.core.shutdown();
        // The closing app stores each agent's exit; wait for them, or they race with the next start's own writes.
        wait_for("the agents' exits to be stored", || {
            had_process.iter().all(|id| {
                self.transcript(id)
                    .iter()
                    .any(|e| matches!(e, AgentEvent::Exited { .. }))
            })
        });
        let sink = RecordingSink::new();
        let core = Core::open(&self.data, sink.clone()).unwrap();
        fake_agents(&core, &self.data);
        self.sink = sink;
        self.core = core;
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

struct Endpoint {
    port: u16,
    token: String,
}

struct ToolReply {
    is_error: bool,
    text: String,
}

fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn finish<T>(rx: &Receiver<T>, what: &str) -> T {
    rx.recv_timeout(Duration::from_secs(20))
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

fn worker_args(title: &str, task: &str, edit: bool) -> CreateWorkerArgs {
    CreateWorkerArgs {
        title: title.into(),
        agent: AgentKind::Claude,
        task: task.into(),
        edit,
    }
}

fn request(port: u16, token: Option<&str>, body: &str) -> String {
    let auth = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// One request on a new connection, the way both CLIs send it; the server closes after its reply.
fn http(port: u16, token: Option<&str>, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream
        .write_all(request(port, token, body).as_bytes())
        .unwrap();
    let mut reply = Vec::new();
    // a refusal may reset the connection after its reply: keep what arrived
    let _ = stream.read_to_end(&mut reply);
    let reply = String::from_utf8_lossy(&reply).into_owned();
    let status = reply
        .split(' ')
        .nth(1)
        .unwrap_or_else(|| panic!("no HTTP reply: {reply:?}"))
        .parse()
        .unwrap();
    let body = reply
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    (status, body)
}

fn rpc(method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string()
}

fn tool(ep: &Endpoint, name: &str, arguments: Value) -> ToolReply {
    let (status, body) = http(
        ep.port,
        Some(&ep.token),
        &rpc("tools/call", json!({"name":name,"arguments":arguments})),
    );
    assert_eq!(status, 200, "{body}");
    let reply: Value = serde_json::from_str(&body).unwrap();
    ToolReply {
        is_error: reply["result"]["isError"].as_bool().unwrap(),
        text: reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .into(),
    }
}

fn arg_after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args.iter().position(|a| a == flag).expect(flag);
    &args[at + 1]
}

// S-TEAM-13
#[test]
fn non_team_session_starts_no_listener() {
    let f = Fixture::new();
    assert!(!f.core.team.is_listening());
    let plain = f.create(false, AgentKind::Claude);
    assert!(f.core.chat.is_running(&plain.id));
    assert!(
        !f.core.team.is_listening(),
        "a session without a team starts no endpoint"
    );
    assert!(!f.data.join("team").exists(), "and writes no team files");
    f.core.team.tick().unwrap();
    assert!(!f.core.team.is_listening(), "and nothing polls for it");
    // the first team lead is what starts it
    f.lead();
    assert!(f.core.team.is_listening(), "a team lead gets the endpoint");
}

#[test]
fn non_team_spawn_args_unchanged() {
    let f = Fixture::new();
    f.create(false, AgentKind::Claude);
    let plain = f.take_args();
    assert_eq!(
        plain, CLAUDE_ARGS,
        "a session without a team is started as before"
    );
    // A lead gets exactly those plus the endpoint: the config file and the allow rule for its tools.
    let lead = f.lead();
    let lead_args = f.take_args();
    assert_eq!(lead_args[..CLAUDE_ARGS.len()], plain[..]);
    let team = &lead_args[CLAUDE_ARGS.len()..];
    let config = f.data.join("team").join(&lead.id).join("mcp.json");
    assert_eq!(
        team,
        [
            "--mcp-config",
            config.to_string_lossy().as_ref(),
            "--allowedTools",
            "mcp__ac_team"
        ]
    );
}

// S-TEAM-7
#[test]
fn create_worker_asks_first_by_default() {
    let f = Fixture::new();
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    let call = {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(tool(
                &ep,
                "team_create_worker",
                json!({"title":"Fix login","agent":"claude","task":"Fix the login bug.","edit":true}),
            ));
        });
        rx
    };
    let request = f.wait_for_request();
    assert_eq!(request.lead_id, lead.id);
    assert_eq!(request.title, "Fix login");
    assert_eq!(request.agent, AgentKind::Claude);
    assert!(request.edit);
    assert!(
        f.workers().is_empty(),
        "nothing starts before the user answers"
    );
    // the UI is told right after the request is listed, not at the same instant: wait for the event
    wait_for("the UI to be told of the request", || {
        f.sink.events().iter().any(
            |e| matches!(e, CoreEvent::TeamChanged(v) if v.lead_id == lead.id && v.spawn_requests.len() == 1),
        )
    });
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    let reply = finish(&call, "the MCP reply");
    assert!(!reply.is_error, "{}", reply.text);
    assert_eq!(
        serde_json::from_str::<Value>(&reply.text).unwrap(),
        json!({"worker":"w1","status":"started"})
    );
    assert_eq!(f.workers().len(), 1);
    assert!(f.core.team.requests().is_empty());
    assert!(f.core.team.answer_spawn(&request.request_id, true).is_err());
}

#[test]
fn denied_request_is_a_tool_error_and_starts_nothing() {
    let f = Fixture::new();
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    let (tx, call) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(tool(
            &ep,
            "team_create_worker",
            json!({"title":"Fix login","agent":"claude","task":"Fix it.","edit":false}),
        ));
    });
    let request = f.wait_for_request();
    f.core
        .team
        .answer_spawn(&request.request_id, false)
        .unwrap();
    let reply = finish(&call, "the MCP reply");
    assert!(reply.is_error);
    assert_eq!(reply.text, "denied by the user");
    assert!(f.workers().is_empty());
    assert!(f.core.team.requests().is_empty());
}

#[test]
fn spawn_request_carries_task_text() {
    let f = Fixture::new();
    let lead = f.lead();
    let task = "Làm theo bước: 1) đọc README 2) sửa lỗi\nline two".to_owned();
    let call = f.create_in_thread(&lead, worker_args("Sửa lỗi đăng nhập", &task, false));
    let request = f.wait_for_request();
    assert_eq!(request.task, task);
    assert_eq!(request.title, "Sửa lỗi đăng nhập");
    assert!(!request.edit);
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!(view.spawn_requests.len(), 1);
    assert_eq!(view.spawn_requests[0].request_id, request.request_id);
    assert_eq!(view.spawn_requests[0].task, task);
    f.core
        .team
        .answer_spawn(&request.request_id, false)
        .unwrap();
    assert!(finish(&call, "the denial").is_err());
}

#[test]
fn spawn_request_times_out_as_denied() {
    let f = Fixture::new();
    let lead = f.lead();
    f.core.team.set_confirm_wait(Duration::from_millis(300));
    let denied = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Slow", "No one answers.", true));
    assert!(matches!(denied, Err(CoreError::Invalid(text)) if text == "denied by the user"));
    assert!(f.core.team.requests().is_empty());
    assert!(
        f.workers().is_empty(),
        "no permission is ever allowed by a timeout"
    );
}

#[test]
fn skip_confirm_starts_directly() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    let reply = f
        .core
        .team
        .create_worker(
            &lead.id,
            worker_args("Fix login", "Fix the login bug.", false),
        )
        .unwrap();
    assert_eq!(reply, json!({"worker":"w1","status":"started"}));
    assert!(f.core.team.requests().is_empty());
    let workers = f.workers();
    assert_eq!(workers.len(), 1);
    assert!(f.transcript(&workers[0].id).iter().any(
        |e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Fix the login bug.")
    ));
}

// S-TEAM-5
#[test]
fn lead_cannot_address_other_leads_worker() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead_a = f.lead();
    let lead_b = f.lead();
    f.core
        .team
        .create_worker(&lead_a.id, worker_args("A's job", "Do A.", false))
        .unwrap();
    let a_worker = f.workers().remove(0);
    // Lead B names A's handle over the wire with its own token: no such worker for B.
    let b = f.endpoint(&lead_b);
    let reply = tool(&b, "team_stop", json!({"worker":"w1"}));
    assert!(reply.is_error, "B stopped A's worker: {}", reply.text);
    assert!(
        f.core.chat.is_running(&a_worker.id),
        "A's worker is untouched"
    );
    // B's own w1 is another session, and stopping it leaves A's alone.
    let started = tool(
        &b,
        "team_create_worker",
        json!({"title":"B's job","agent":"claude","task":"Do B.","edit":false}),
    );
    assert!(!started.is_error, "{}", started.text);
    let b_worker = f
        .workers()
        .into_iter()
        .find(|w| w.id != a_worker.id)
        .unwrap();
    assert_eq!(
        b_worker.team,
        Some(TeamRole::Worker {
            lead_id: lead_b.id.clone()
        })
    );
    assert!(!tool(&b, "team_stop", json!({"worker":"w1"})).is_error);
    assert!(!f.core.chat.is_running(&b_worker.id));
    assert!(f.core.chat.is_running(&a_worker.id));
    // A reaches its own worker through its own token.
    let a = f.endpoint(&lead_a);
    assert!(!tool(&a, "team_stop", json!({"worker":"w1"})).is_error);
    assert!(!f.core.chat.is_running(&a_worker.id));
}

#[test]
fn worker_gets_explicit_mode_and_no_team_args() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.take_args();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Review", "Read the code.", false))
        .unwrap();
    let args = f.take_args();
    let worker = f.workers().remove(0);
    // a read-only Claude worker is in Plan; the CLI is told so
    assert_eq!(worker.permission_mode, PermissionMode::Plan);
    assert_eq!(arg_after(&args, "--permission-mode"), "plan");
    for team_arg in ["--mcp-config", "--allowedTools"] {
        assert!(
            !args.iter().any(|a| a == team_arg),
            "{team_arg} in {args:?}"
        );
    }
    assert!(!args.iter().any(|a| a.contains("ac_team")), "{args:?}");
    assert!(
        std::env::var_os("AC_TEAM_TOKEN").is_none(),
        "no token reaches this process' environment"
    );
    // the worker is not a lead: no endpoint files, and it is the app that named it
    assert!(!f.data.join("team").join(&worker.id).exists());
    assert_eq!(
        worker.team,
        Some(TeamRole::Worker {
            lead_id: lead.id.clone()
        })
    );
    assert_eq!(worker.title, format!("{}-w1", lead.creature));
    let (lead_tree, tree) = (lead.worktree.as_ref().unwrap(), worker.worktree.unwrap());
    assert_eq!(tree.branch, format!("team/{}/1-review", lead.creature));
    assert_eq!(tree.base_ref, lead_tree.branch);
    // an editing worker of an Ask lead asks as much as the lead
    f.core
        .team
        .create_worker(&lead.id, worker_args("Fix", "Change the code.", true))
        .unwrap();
    let args = f.take_args();
    assert_eq!(arg_after(&args, "--permission-mode"), "manual");
    let edit = f
        .workers()
        .into_iter()
        .find(|w| w.title.ends_with("-w2"))
        .unwrap();
    assert_eq!(edit.permission_mode, PermissionMode::Ask);
}

#[test]
fn claude_worker_never_gets_skip_permissions_flag() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .settings
        .set(SettingsPatch {
            claude_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::Bypass,
            }),
            ..Default::default()
        })
        .unwrap();
    let lead = f.lead();
    let lead_args = f.take_args();
    assert_eq!(
        arg_after(&lead_args, "--permission-mode"),
        "bypassPermissions"
    );
    assert!(
        lead_args
            .iter()
            .any(|a| a == "--allow-dangerously-skip-permissions"),
        "everything else keeps the flag: {lead_args:?}"
    );
    for (title, edit, mode) in [("Edit", true, "acceptEdits"), ("Read", false, "plan")] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", edit))
            .unwrap();
        let args = f.take_args();
        assert_eq!(arg_after(&args, "--permission-mode"), mode);
        assert!(
            !args
                .iter()
                .any(|a| a == "--allow-dangerously-skip-permissions"),
            "a team worker can never be put in Bypass at the CLI either: {args:?}"
        );
        assert!(!args.iter().any(|a| a.to_lowercase().contains("bypass")));
    }
}

#[test]
fn worker_branch_skips_existing_numbers() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    // creature names are reused after a lead is deleted, and its workers keep their branches
    f.repo.branch(&format!("team/{}/1-old-job", lead.creature));
    // and a session may already carry the next worker name
    f.core
        .sessions
        .create(CreateSessionInput {
            project_id: f.project.id.clone(),
            name: Some(format!("{}-w2", lead.creature)),
            ..Default::default()
        })
        .unwrap();
    let reply = f
        .core
        .team
        .create_worker(&lead.id, worker_args("New job", "Do it.", false))
        .unwrap();
    assert_eq!(reply, json!({"worker":"w3","status":"started"}));
    let worker = f
        .workers()
        .into_iter()
        .next()
        .expect("the worker of the lead");
    assert_eq!(
        worker.worktree.unwrap().branch,
        format!("team/{}/3-new-job", lead.creature)
    );
    assert_eq!(worker.title, format!("{}-w3", lead.creature));
}

#[test]
fn queued_worker_starts_when_slot_frees() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    let first = f
        .core
        .team
        .create_worker(&lead.id, worker_args("First", "One.", false))
        .unwrap();
    assert_eq!(first, json!({"worker":"w1","status":"started"}));
    let second = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Second", "Two.", true))
        .unwrap();
    assert_eq!(
        second,
        json!({"worker":"w2","status":"queued","position":1})
    );
    assert_eq!(
        f.workers().len(),
        1,
        "a worker over the limit is queued, never refused"
    );
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!((view.running, view.per_session_limit), (1, 1));
    assert_eq!(view.queued.len(), 1);
    let queued = &view.queued[0];
    assert_eq!(
        (
            queued.handle.as_str(),
            queued.title.as_str(),
            queued.position,
            queued.reason
        ),
        ("w2", "Second", 1, QueueReason::SessionLimit)
    );
    assert!(queued.edit);
    f.core.team.tick().unwrap();
    assert_eq!(f.workers().len(), 1, "no slot yet");
    // the slot frees
    let stopped = f.core.team.stop(&lead.id, "w1").unwrap();
    assert_eq!(stopped["worker"], "w1");
    f.core.team.tick().unwrap();
    // drain() skips while another tick holds the restore gate; that tick starts the queued worker itself.
    wait_for("the queued worker to start", || {
        let view = f.core.team.view(&lead.id).unwrap();
        view.queued.is_empty() && view.running == 1
    });
    let second = f
        .workers()
        .into_iter()
        .find(|w| w.title.ends_with("-w2"))
        .expect("the queued worker started");
    assert!(f.core.chat.is_running(&second.id));
    assert!(f
        .transcript(&second.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Two.")));
    assert!(f.sink.events().iter().any(
        |e| matches!(e, CoreEvent::TeamChanged(v) if v.lead_id == lead.id && v.queued.len() == 1)
    ));
}

#[test]
fn queued_worker_starts_from_the_background_tick() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_millis(100));
    let lead = f.lead();
    for (title, status) in [("First", "started"), ("Second", "queued")] {
        let reply = f
            .core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
        assert_eq!(reply["status"], status);
    }
    f.core.team.stop(&lead.id, "w1").unwrap();
    wait_for("the queue to drain by itself", || {
        f.core.team.view(&lead.id).unwrap().queued.is_empty()
    });
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 1);
}

#[test]
fn tick_never_starts_past_the_global_cap() {
    let f = Fixture::new();
    f.skip_confirm();
    // the lead has room, the app does not: the per-lead check alone would pick the queued worker
    f.limits(4, 1);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("First", "One.", false))
        .unwrap();
    let second = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Second", "Two.", false))
        .unwrap();
    assert_eq!(second["status"], "queued");
    for _ in 0..2 {
        f.core.team.tick().unwrap();
        let view = f.core.team.view(&lead.id).unwrap();
        assert_eq!(f.workers().len(), 1);
        assert_eq!(view.queued.len(), 1);
        assert_eq!(view.queued[0].reason, QueueReason::GlobalLimit);
    }
    // the cap lifts with the setting: the next tick starts it
    f.limits(4, 2);
    f.core.team.tick().unwrap();
    assert!(f.core.team.view(&lead.id).unwrap().queued.is_empty());
    assert_eq!(f.workers().len(), 2);
}

#[test]
fn stop_all_stops_running_workers_and_drops_the_queue() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(2, 8);
    let lead = f.lead();
    for title in ["One", "Two", "Three"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 1);
    assert_eq!(f.core.team.stop_all(&lead.id).unwrap(), 2);
    for worker in f.workers() {
        assert!(!f.core.chat.is_running(&worker.id));
    }
    let view = f.core.team.view(&lead.id).unwrap();
    assert!(view.queued.is_empty());
    assert_eq!(view.running, 0);
    f.core.team.tick().unwrap();
    assert_eq!(f.workers().len(), 2, "a dropped entry never starts");
}

// S-TEAM-9
#[test]
fn stop_all_drops_queue_and_denies_requests() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let (lead, other) = (f.lead(), f.lead());
    // each lead has a worker at work and one in the queue
    for lead in [&lead, &other] {
        for (title, status) in [("First", "started"), ("Second", "queued")] {
            let reply = f
                .core
                .team
                .create_worker(&lead.id, worker_args(title, "Work.", false))
                .unwrap();
            assert_eq!(reply["status"], status);
        }
    }
    // then the project asks again: two requests of the lead and one of the other wait for the user
    f.ask_again();
    f.core.team.set_confirm_wait(Duration::from_secs(60));
    let ours = [
        f.create_in_thread(&lead, worker_args("Third", "Three.", false)),
        f.create_in_thread(&lead, worker_args("Fourth", "Four.", false)),
    ];
    let theirs = f.create_in_thread(&other, worker_args("Theirs", "Not ours.", false));
    wait_for("three requests", || f.core.team.requests().len() == 3);
    let at = Instant::now();
    // "stop means stop": the running worker, the queue and what waits for the user
    assert_eq!(f.core.team.stop_all(&lead.id).unwrap(), 1);
    for call in &ours {
        let reply = finish(call, "the refusal");
        assert!(
            matches!(&reply, Err(CoreError::Invalid(text)) if text == "denied by the user"),
            "{reply:?}"
        );
    }
    assert!(
        at.elapsed() < Duration::from_secs(20),
        "the calls were refused at once, not when the wait ran out"
    );
    let view = f.core.team.view(&lead.id).unwrap();
    assert!(view.queued.is_empty());
    assert!(view.spawn_requests.is_empty());
    assert_eq!(view.running, 0);
    f.core.team.tick().unwrap();
    assert_eq!(
        f.workers()
            .iter()
            .filter(|w| w.team
                == Some(TeamRole::Worker {
                    lead_id: lead.id.clone()
                }))
            .count(),
        1,
        "what the lead had asked for never starts"
    );
    // the other lead is left alone: its worker, its queue and its question
    let view = f.core.team.view(&other.id).unwrap();
    assert_eq!((view.running, view.queued.len()), (1, 1));
    let request = f.wait_for_request();
    assert_eq!(request.lead_id, other.id);
    assert_eq!(f.core.team.requests().len(), 1);
    f.core
        .team
        .answer_spawn(&request.request_id, false)
        .unwrap();
    assert!(finish(&theirs, "the other lead's refusal").is_err());
}

// S-TEAM-10
#[test]
fn stale_team_dirs_removed_at_start() {
    let data = ac_core::testing::temp_dir();
    let stale = data.path().join("team").join("old-lead");
    std::fs::create_dir_all(&stale).unwrap();
    std::fs::write(stale.join("mcp.json"), "{}").unwrap();
    std::fs::write(stale.join("auth.txt"), "Authorization: Bearer old").unwrap();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    assert!(
        !stale.exists(),
        "a team directory of an earlier run survived the start"
    );
    assert!(!core.team.is_listening());
}

#[test]
fn lead_exit_revokes_token() {
    let f = Fixture::new();
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    let dir = f.data.join("team").join(&lead.id);
    let (status, _) = http(ep.port, Some(&ep.token), &rpc("ping", json!({})));
    assert_eq!(status, 200);
    // the agent ends: the chat runtime tells the team service
    f.core.sleep_session(&lead.id).unwrap();
    wait_for("the lead's team files to go", || !dir.exists());
    let (status, body) = http(ep.port, Some(&ep.token), "");
    assert_eq!(status, 401, "the old token still works");
    assert!(body.is_empty());
    // waking the lead gives it a fresh endpoint; the old token stays dead
    f.core.wake_session(&lead.id).unwrap();
    let again = f.endpoint(&lead);
    assert_ne!(again.token, ep.token);
    let (status, _) = http(again.port, Some(&again.token), &rpc("ping", json!({})));
    assert_eq!(status, 200);
    let (status, _) = http(ep.port, Some(&ep.token), "");
    assert_eq!(status, 401);
}

#[test]
fn pending_request_denied_when_lead_exits() {
    let f = Fixture::new();
    let lead = f.lead();
    let call = f.create_in_thread(&lead, worker_args("Wait", "Waiting for the user.", true));
    let request = f.wait_for_request();
    f.core.sleep_session(&lead.id).unwrap();
    let reply = finish(&call, "the denial");
    assert!(
        matches!(reply, Err(CoreError::Invalid(text)) if text == "denied by the user"),
        "the lead is gone: no one is left to answer"
    );
    assert!(f.core.team.requests().is_empty());
    assert!(f.workers().is_empty());
    // a late answer finds nothing to allow
    assert!(f.core.team.answer_spawn(&request.request_id, true).is_err());
    assert!(f
        .core
        .team
        .view(&lead.id)
        .unwrap()
        .spawn_requests
        .is_empty());
}

#[test]
fn retried_create_worker_does_not_duplicate() {
    let f = Fixture::new();
    let lead = f.lead();
    let args = || worker_args("Same job", "Do it once.", false);
    let first = f.create_in_thread(&lead, args());
    let request = f.wait_for_request();
    // the client gave up (a tool timeout) and the model asks again while the first is still pending
    let retry = f.create_in_thread(&lead, args());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        f.core.team.requests().len(),
        1,
        "one question for the user, not two"
    );
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    let (first, retry) = (
        finish(&first, "the first call"),
        finish(&retry, "the retry"),
    );
    assert_eq!(first.unwrap(), json!({"worker":"w1","status":"started"}));
    assert_eq!(retry.unwrap(), json!({"worker":"w1","status":"started"}));
    // and once more after it finished
    let later = f.core.team.create_worker(&lead.id, args()).unwrap();
    assert_eq!(later, json!({"worker":"w1","status":"started"}));
    assert_eq!(f.workers().len(), 1);
    assert!(f.core.team.requests().is_empty());
    // another task is another worker (it asks, as the project asks)
    let other = f.create_in_thread(&lead, worker_args("Same job", "Do something else.", false));
    let request = f.wait_for_request();
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    assert_eq!(finish(&other, "another task").unwrap()["worker"], "w2");
}

#[test]
fn client_disconnect_still_starts_the_worker_after_allow() {
    let f = Fixture::new();
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    {
        let mut stream = TcpStream::connect(("127.0.0.1", ep.port)).unwrap();
        let body = rpc(
            "tools/call",
            json!({"name":"team_create_worker","arguments":{"title":"Gone","agent":"claude","task":"Client leaves.","edit":false}}),
        );
        stream
            .write_all(request(ep.port, Some(&ep.token), &body).as_bytes())
            .unwrap();
        // the client's tool timeout: it closes while the call waits for the user
    }
    let request = f.wait_for_request();
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    wait_for("the worker to start without a client", || {
        f.workers().len() == 1
    });
}

#[test]
fn project_mcp_json_naming_ac_team_blocks_the_lead() {
    let f = Fixture::new();
    // the lead does not start, says so with the UI's notice key, and leaves no endpoint behind
    let stopped_with = |lead: &Session, key: &str| {
        !f.core.chat.is_running(&lead.id)
            && f.transcript(&lead.id)
                .iter()
                .any(|e| matches!(e, AgentEvent::Error { message } if message == key))
            && !f.data.join("team").join(&lead.id).exists()
    };
    // another server of the project does not
    f.repo
        .commit_file(".mcp.json", r#"{"mcpServers":{"docs":{"command":"docs"}}}"#);
    let fine = f.lead();
    assert!(f.core.chat.is_running(&fine.id));
    // a server of the same name could inherit the allow rule `mcp__ac_team`; so could one that Claude names the same,
    // or one whose tools start like ours
    for name in ["ac_team", "ac.team", "ac team", "ac_team_x"] {
        f.repo.commit_file(
            ".mcp.json",
            &json!({"mcpServers": {"docs": {"command": "docs"}, name: {"command": "mine"}}})
                .to_string(),
        );
        let lead = f.lead();
        assert!(
            stopped_with(&lead, "notice.team_mcp_name_taken"),
            "{name}: {:?}",
            f.transcript(&lead.id)
        );
    }
    // a file that does not parse is not known to be free, whatever it says: the UI is told it could not be checked
    for text in [
        r#"{"mcpServers":{"ac_team":{"command":"mine"},"#,
        r#"{"mcpServers":{"docs":{"command":"#,
    ] {
        f.repo.commit_file(".mcp.json", text);
        let lead = f.lead();
        assert!(
            stopped_with(&lead, "notice.team_mcp_unreadable"),
            "{text}: {:?}",
            f.transcript(&lead.id)
        );
    }
}

#[test]
fn codex_lead_gets_endpoint_args_and_env_only_for_its_child() {
    let f = Fixture::new();
    // the Codex program of this test does not exist: the start fails and leaves no endpoint behind
    let lead = f.create(true, AgentKind::Codex);
    assert!(!f.core.chat.is_running(&lead.id));
    assert!(!f.data.join("team").join(&lead.id).exists());
    let (args, env) = f.core.team.lead_launch(&lead).unwrap();
    let url = args[1]
        .strip_prefix("mcp_servers.ac_team.url=\"http://127.0.0.1:")
        .and_then(|rest| rest.strip_suffix("/mcp\""))
        .unwrap_or_else(|| panic!("{args:?}"));
    let port: u16 = url.parse().unwrap();
    // five `-c` pairs: url, enabled (M10-T27 P3), token variable, approval mode, timeout
    assert_eq!(args.len(), 10);
    assert_eq!(args[0], "-c");
    assert!(args
        .iter()
        .any(|arg| arg == "mcp_servers.ac_team.enabled=true"));
    assert_eq!(env.len(), 1);
    assert_eq!(env[0].0, "AC_TEAM_TOKEN");
    assert_eq!(env[0].1.len(), 64);
    assert!(
        std::env::var_os("AC_TEAM_TOKEN").is_none(),
        "the token is for the child's environment only"
    );
    let (status, _) = http(port, Some(&env[0].1), &rpc("ping", json!({})));
    assert_eq!(status, 200);
    f.core.team.lead_exited(&lead.id);
    let (status, _) = http(port, Some(&env[0].1), "");
    assert_eq!(status, 401);
}

#[test]
fn only_a_team_lead_gets_an_endpoint() {
    let f = Fixture::new();
    let plain = f.create(false, AgentKind::Claude);
    assert!(f.core.team.lead_launch(&plain).is_err());
    assert!(f.core.team.view(&plain.id).is_err());
    assert!(!f.core.team.is_listening());
    assert!(f
        .core
        .team
        .create_worker(&plain.id, worker_args("No", "No lead.", false))
        .is_err());
    assert!(f.workers().is_empty());
}

// S-TEAM-8
#[test]
fn stop_drops_a_queued_worker_before_it_ever_starts() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    for title in ["First", "Second"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 1);
    let stopped = f.core.team.stop(&lead.id, "w2").unwrap();
    assert_eq!(stopped, json!({"worker":"w2","status":"stopped"}));
    assert!(f.core.team.view(&lead.id).unwrap().queued.is_empty());
    // the slot frees and there is nothing left to start
    f.core.team.stop(&lead.id, "w1").unwrap();
    f.core.team.tick().unwrap();
    assert_eq!(f.workers().len(), 1);
    assert!(f.core.team.stop(&lead.id, "w2").is_err(), "it is gone");
}

#[test]
fn the_same_call_after_its_queued_worker_was_dropped_is_a_new_job() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    let call = |title: &str| {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Same task.", false))
    };
    assert_eq!(call("First").unwrap()["status"], "started");
    assert_eq!(
        call("Second").unwrap(),
        json!({"worker":"w2","status":"queued","position":1})
    );
    // the lead ends: its queue is dropped, its first worker goes on
    f.core.sleep_session(&lead.id).unwrap();
    wait_for("the queue to be dropped", || {
        f.core.team.view(&lead.id).unwrap().queued.is_empty()
    });
    f.core.wake_session(&lead.id).unwrap();
    // asked again, w2 no longer exists: this is a new worker, not the answer of the old call
    assert_eq!(
        call("Second").unwrap(),
        json!({"worker":"w3","status":"queued","position":1})
    );
}

// M10-T15: team_wait, team_send, team_status, the budget, the finished worker.

// S-TEAM-11
#[test]
fn wait_reports_worker_error() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .team
        .set_wait(Duration::from_secs(50), Duration::from_millis(50));
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    for title in ["First", "Second"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (first, second) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    // both work: a wait that asks for no time says so, and names who it looked at
    let busy = f.core.team.wait(&lead.id, "w1", 0).unwrap();
    assert_eq!(
        busy,
        json!({"state":"running","workers":[{"worker":"w1","state":"running"}]})
    );
    let busy = f.core.team.wait(&lead.id, "any", 0).unwrap();
    assert_eq!(
        busy,
        json!({"state":"running","workers":[
            {"worker":"w1","state":"running"},{"worker":"w2","state":"running"}]})
    );
    // the second one runs out of quota while the lead waits for either of them
    let waiting = {
        let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
        std::thread::spawn(move || {
            let at = Instant::now();
            let reply = team.wait(&lead_id, "any", 30);
            (reply, at.elapsed())
        })
    };
    std::thread::sleep(Duration::from_millis(300));
    f.core
        .sessions
        .append_event(
            &second.id,
            AgentEvent::AssistantText {
                id: "m1".into(),
                text: "Tried twice.\nGave up.".into(),
            },
        )
        .unwrap();
    f.core
        .sessions
        .append_event(
            &second.id,
            AgentEvent::Error {
                message: "Usage limit reached".into(),
            },
        )
        .unwrap();
    let (reply, took) = waiting.join().unwrap();
    assert!(
        took < Duration::from_secs(10),
        "the wait ended when the worker failed, not at its end: {took:?}"
    );
    assert_eq!(
        reply.unwrap(),
        json!({"worker":"w2","state":"error","turn_ok":false,"summary":"Tried twice.\nGave up.","files_changed":[],"tokens":null,"needs":null})
    );
    // the lead asks the way its agent does, over the wire: a failed worker is an answer, not a tool error
    let call = tool(&ep, "team_wait", json!({"worker":"w2","timeout_s":5}));
    assert!(!call.is_error, "{}", call.text);
    let told: Value = serde_json::from_str(&call.text).unwrap();
    assert_eq!(told["worker"], "w2");
    assert_eq!(told["state"], "error");
    assert_eq!(told["turn_ok"], false);
    assert!(!call.text.contains("Usage limit reached"));
    // the other worker is still at work and says so
    assert_eq!(
        f.core.team.wait(&lead.id, "w1", 0).unwrap()["state"],
        "running"
    );
    assert!(f.core.chat.is_running(&first.id));
}

#[test]
fn wait_reports_done_needs_you_and_stopped() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .team
        .set_wait(Duration::from_secs(50), Duration::from_millis(50));
    let lead = f.lead();
    for title in ["One", "Two", "Three"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (one, two) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    let state = |handle: &str| f.core.team.wait(&lead.id, handle, 0).unwrap();
    // a turn that ended: the worker is done and its last words are the lead's answer
    f.core
        .sessions
        .append_event(
            &one.id,
            AgentEvent::AssistantText {
                id: "m1".into(),
                text: "Fixed it.\u{202E}".into(),
            },
        )
        .unwrap();
    f.finish_turn(&one.id, 3, 4);
    // `any` is the first worker that has something new to say, and it says it once
    let news = state("any");
    assert_eq!(
        (news["worker"].as_str(), news["state"].as_str()),
        (Some("w1"), Some("done"))
    );
    assert_eq!(state("any")["state"], "running", "w1 was told already");
    // asked for by name, a worker answers every time
    assert_eq!(
        state("w1"),
        json!({"worker":"w1","state":"done","turn_ok":true,"summary":"Fixed it.","files_changed":[],"tokens":7,"needs":null})
    );
    // a permission nobody answered: the worker needs the user, not the lead
    f.core
        .sessions
        .append_event(
            &two.id,
            AgentEvent::PermissionRequested {
                request_id: "r1".into(),
                tool: "Bash".into(),
                input: json!({"command":"git push"}),
                reason: None,
                deadline: "2099-01-01T00:00:00Z".into(),
                choices: None,
            },
        )
        .unwrap();
    let asked = state("any");
    assert_eq!(
        (asked["worker"].as_str(), asked["state"].as_str()),
        (Some("w2"), Some("needs_you"))
    );
    assert_eq!(state("w2")["state"], "needs_you");
    // stopped on purpose: the history stays and the lead is told so
    f.core.team.stop(&lead.id, "w3").unwrap();
    let stopped = state("any");
    assert_eq!(
        (stopped["worker"].as_str(), stopped["state"].as_str()),
        (Some("w3"), Some("stopped"))
    );
    assert_eq!(state("w3")["state"], "stopped");
    assert_eq!(state("any")["state"], "done", "all three were told");
}

#[test]
fn wait_returns_within_cap() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Slow", "Take your time.", false))
        .unwrap();
    // The test cap is shorter than the product's. A lead that asks for more than the cap
    // gets "running" back at the cap, and one that asks for less gets it back when it asked. The lower bounds are
    // exact (the clock cannot run backwards); the upper ones are generous, so a slow machine does not fail them.
    let cap = Duration::from_secs(4);
    f.core.team.set_wait(cap, Duration::from_millis(50));
    let took = |seconds: u64| {
        let at = Instant::now();
        let reply = f.core.team.wait(&lead.id, "w1", seconds).unwrap();
        assert_eq!(reply["state"], "running", "{reply}");
        at.elapsed()
    };
    let past = took(51);
    assert!(
        past >= cap && past < cap * 3,
        "asked for 51 s, the cap is {cap:?}: {past:?}"
    );
    // it came back when it asked, well before the cap: that is what tells the two answers apart
    let short = took(1);
    assert!(
        short >= Duration::from_secs(1) && short < cap,
        "asked for 1 s: {short:?}"
    );
}

#[test]
fn wait_errors_when_lead_exits() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .team
        .set_wait(Duration::from_secs(50), Duration::from_millis(50));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Long", "A long job.", false))
        .unwrap();
    let ep = f.endpoint(&lead);
    // a long wait is in flight, over the wire, when the lead's agent ends and its token is revoked
    let (tx, call) = channel();
    std::thread::spawn(move || {
        let at = Instant::now();
        let reply = tool(&ep, "team_wait", json!({"worker":"w1","timeout_s":50}));
        let _ = tx.send((reply, at.elapsed()));
    });
    std::thread::sleep(Duration::from_millis(300));
    f.core.sleep_session(&lead.id).unwrap();
    let (reply, took) = finish(&call, "the wait to end");
    assert!(reply.is_error, "{}", reply.text);
    assert_eq!(reply.text, "the team lead is not running");
    assert!(
        took < Duration::from_secs(10),
        "it did not wait its 50 s out: {took:?}"
    );
}

#[test]
fn wait_for_nothing_ends_at_once() {
    let f = Fixture::new();
    let lead = f.lead();
    // a lead that has no worker has nothing to wait for; the 50 s are not spent on it
    let at = Instant::now();
    let error = f.core.team.wait(&lead.id, "any", 50).unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "no workers"),
        "{error:?}"
    );
    assert!(at.elapsed() < Duration::from_secs(5));
    let error = f.core.team.wait(&lead.id, "w4", 50).unwrap_err();
    assert!(matches!(&error, CoreError::Invalid(text) if text == "no such worker: w4"));
}

#[test]
fn send_to_unknown_handle_errors() {
    let f = Fixture::new();
    f.skip_confirm();
    let (lead, other) = (f.lead(), f.lead());
    f.core
        .team
        .create_worker(&lead.id, worker_args("Mine", "Do mine.", false))
        .unwrap();
    let mine = f.worker(&lead, "w1");
    // a handle that was never given
    let error = f.core.team.send(&lead.id, "w9", "Hello.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "no such worker: w9"),
        "{error:?}"
    );
    // the same over the wire: a tool error that says so
    let reply = tool(
        &f.endpoint(&lead),
        "team_send",
        json!({"worker":"w9","text":"Hello."}),
    );
    assert_eq!(
        (reply.is_error, reply.text.as_str()),
        (true, "no such worker: w9")
    );
    // another lead's handle: `w1` is this lead's, the other lead has none
    let theirs = f.endpoint(&other);
    let reply = tool(
        &theirs,
        "team_send",
        json!({"worker":"w1","text":"Not yours."}),
    );
    assert_eq!(
        (reply.is_error, reply.text.as_str()),
        (true, "no such worker: w1")
    );
    let reply = tool(&theirs, "team_wait", json!({"worker":"w1","timeout_s":1}));
    assert_eq!(
        (reply.is_error, reply.text.as_str()),
        (true, "no such worker: w1")
    );
    // nothing reached the lead's worker
    assert!(f.core.queue.list(&mine.id).unwrap().is_empty());
    assert!(!f
        .transcript(&mine.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Not yours.")));
}

#[test]
fn send_reaches_a_running_worker_or_waits_in_its_queue() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    for title in ["First", "Second"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let first = f.worker(&lead, "w1");
    let send =
        |handle: &str, text: &str| tool(&ep, "team_send", json!({"worker":handle,"text":text}));
    // the first worker is in the middle of its turn: the message waits for the end of it
    let reply = send("w1", "Also add tests.");
    assert!(!reply.is_error, "{}", reply.text);
    assert_eq!(
        serde_json::from_str::<Value>(&reply.text).unwrap(),
        json!({"status":"queued"})
    );
    let waiting = f.core.queue.list(&first.id).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].text, "Also add tests.");
    // its turn is over: the message goes in at once, without what hides in the text
    f.finish_turn(&first.id, 1, 1);
    let reply = send("w1", "Now the docs.\u{202E}");
    assert_eq!(
        serde_json::from_str::<Value>(&reply.text).unwrap(),
        json!({"status":"sent"})
    );
    assert!(f
        .transcript(&first.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Now the docs.")));
    // the second worker is still in the queue: there is no one to tell yet
    let reply = send("w2", "Hurry.");
    assert_eq!(
        (reply.is_error, reply.text.as_str()),
        (true, "worker w2 has not started yet")
    );
    // a stopped worker is not woken by a message: only its user starts it again
    f.core.team.stop(&lead.id, "w1").unwrap();
    let reply = send("w1", "Wake up.");
    assert_eq!(
        (reply.is_error, reply.text.as_str()),
        (true, "worker w1 is stopped")
    );
    assert!(!f.core.chat.is_running(&first.id));
}

#[test]
fn status_reports_every_worker_and_the_queued_ones() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(2, 8);
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    for title in ["Fix login", "Write docs", "Third"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (first, second) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    f.core
        .sessions
        .append_event(
            &first.id,
            AgentEvent::AssistantText {
                id: "m1".into(),
                text: "Looking at it.\n\nTests are red in auth.rs\u{202E}\n".into(),
            },
        )
        .unwrap();
    f.core
        .sessions
        .append_event(
            &second.id,
            AgentEvent::Error {
                message: "boom".into(),
            },
        )
        .unwrap();
    let reply = tool(&ep, "team_status", json!({}));
    assert!(!reply.is_error, "{}", reply.text);
    let status: Value = serde_json::from_str(&reply.text).unwrap();
    assert_eq!(
        status,
        json!({"paused": false, "workers": [
            {"worker":"w1","title":"Fix login","agent":"claude","state":"running","last_line":"Tests are red in auth.rs"},
            {"worker":"w2","title":"Write docs","agent":"claude","state":"error","last_line":null},
            {"worker":"w3","title":"Third","agent":"claude","state":"queued","position":1,"last_line":null}
        ]})
    );
    // what the lead is told is the team's state: no token, no task
    assert!(!reply.text.contains(&ep.token));
    assert!(!reply.text.contains("Work."));
}

// S-TEAM-9
#[test]
fn finished_worker_process_ends() {
    let f = Fixture::new();
    f.skip_confirm();
    // only the ticks of this test look at the workers
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    for title in ["Done", "Busy", "Asked"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (done, busy, asked) = (
        f.worker(&lead, "w1"),
        f.worker(&lead, "w2"),
        f.worker(&lead, "w3"),
    );
    // two workers end their turn; the third is at work. One of the two has a message waiting for its next turn.
    f.finish_turn(&done.id, 5, 5);
    f.finish_turn(&asked.id, 5, 5);
    f.core.queue.push(&asked.id, "Next, please.", &[]).unwrap();
    // the idle time is the product's 60 s: a worker that has just finished is left alone
    f.core.team.tick().unwrap();
    for w in [&done, &busy, &asked] {
        assert!(f.core.chat.is_running(&w.id), "{}", w.title);
    }
    // the test's idle time is short
    f.core.team.set_idle_sleep(Duration::from_millis(300));
    f.core.team.tick().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    f.core.team.tick().unwrap();
    assert!(
        !f.core.chat.is_running(&done.id),
        "a worker that finished its task ends its process"
    );
    assert_eq!(
        f.core.sessions.get(&done.id).unwrap().state,
        SessionState::Sleeping
    );
    // its history stays
    let history = f.transcript(&done.id);
    assert!(history
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Work.")));
    assert!(history
        .iter()
        .any(|e| matches!(e, AgentEvent::TurnCompleted { .. })));
    // a worker at work goes on, and so does one that has a message waiting
    assert!(f.core.chat.is_running(&busy.id));
    assert!(f.core.chat.is_running(&asked.id));
    // the message is taken back: that worker has nothing left to do, and its idle time starts now
    f.core.queue.clear(&asked.id).unwrap();
    f.core.team.tick().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    f.core.team.tick().unwrap();
    assert!(!f.core.chat.is_running(&asked.id));
    // the lead and the worker at work are untouched; the tile of a finished worker is dimmed by its state
    assert!(f.core.chat.is_running(&lead.id));
    assert!(f.core.chat.is_running(&busy.id));
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 1);
}

// S-TEAM-11
#[test]
fn budget_pauses_team_at_100() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(1000);
    let lead = f.lead();
    let ep = f.endpoint(&lead);
    for title in ["First", "Second"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (first, second) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    // 60%: the lead's own turns count, and so do the workers'
    f.finish_turn(&lead.id, 100, 100);
    f.finish_turn(&first.id, 200, 200);
    f.core.team.tick().unwrap();
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!(
        (view.tokens_used, view.token_budget, view.paused),
        (600, 1000, false)
    );
    assert!(f.notices(&lead.id).is_empty());
    // 100%: every worker sleeps, the lead is told, the UI is told
    f.finish_turn(&second.id, 200, 200);
    f.core.team.tick().unwrap();
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!((view.tokens_used, view.paused), (1000, true));
    for w in [&first, &second] {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
        assert_eq!(
            f.core.sessions.get(&w.id).unwrap().state,
            SessionState::Sleeping
        );
    }
    assert!(f.core.chat.is_running(&lead.id), "the lead stays");
    assert_eq!(f.notices(&lead.id), ["notice.team_budget_paused"]);
    assert!(f
        .sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::TeamChanged(v) if v.lead_id == lead.id && v.paused)));
    // told once, not at every tick
    f.core.team.tick().unwrap();
    assert_eq!(f.notices(&lead.id).len(), 1);
    // a new worker is refused until the budget is raised, and the user is not asked about it
    f.ask_again();
    let refused = tool(
        &ep,
        "team_create_worker",
        json!({"title":"Third","agent":"claude","task":"More.","edit":false}),
    );
    assert_eq!(
        (refused.is_error, refused.text.as_str()),
        (true, "team paused: budget reached")
    );
    assert!(f.core.team.requests().is_empty());
    assert_eq!(f.workers().len(), 2);
    // the user raises the budget: the team goes on
    f.skip_confirm();
    f.budget(5000);
    assert!(!f.core.team.view(&lead.id).unwrap().paused);
    let reply = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Third", "More.", false))
        .unwrap();
    assert_eq!(reply, json!({"worker":"w3","status":"started"}));
}

// S-TEAM-11
#[test]
fn budget_80_notice_once() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Only", "Work.", false))
        .unwrap();
    let worker = f.worker(&lead, "w1");
    let told = || f.notices(&lead.id);
    f.finish_turn(&worker.id, 300, 400);
    f.core.team.tick().unwrap();
    assert!(told().is_empty(), "70% is not 80%");
    f.finish_turn(&worker.id, 50, 50);
    for _ in 0..3 {
        f.core.team.tick().unwrap();
    }
    assert_eq!(told(), ["notice.team_budget_80"], "once, not at every tick");
    // more tokens, still under the budget: not told again, and the team works on
    f.finish_turn(&worker.id, 40, 40);
    f.core.team.tick().unwrap();
    assert_eq!(told().len(), 1);
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!((view.tokens_used, view.paused), (880, false));
    assert!(f.core.chat.is_running(&worker.id));
    // with room again, the next time it comes close the lead is told again
    f.budget(2000);
    f.core.team.tick().unwrap();
    f.finish_turn(&worker.id, 400, 400);
    f.core.team.tick().unwrap();
    assert_eq!(told(), ["notice.team_budget_80", "notice.team_budget_80"]);
    // budget off: nothing is paused, whatever was used
    f.budget(0);
    f.core.team.tick().unwrap();
    assert!(!f.core.team.view(&lead.id).unwrap().paused);
}

#[test]
fn a_paused_team_starts_nothing_from_its_queue() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(100);
    let lead = f.lead();
    for (title, status) in [("First", "started"), ("Second", "queued")] {
        let reply = f
            .core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
        assert_eq!(reply["status"], status);
    }
    f.finish_turn(&f.worker(&lead, "w1").id, 60, 60);
    f.core.team.tick().unwrap();
    // the first worker sleeps, so its slot is free; the queued one waits for the budget, not for the slot
    assert!(f.core.team.view(&lead.id).unwrap().paused);
    f.core.team.tick().unwrap();
    assert_eq!(f.workers().len(), 1, "nothing starts while paused");
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 1);
    // the budget is raised: it starts
    f.budget(1000);
    f.core.team.tick().unwrap();
    assert!(f.core.team.view(&lead.id).unwrap().queued.is_empty());
    assert_eq!(f.workers().len(), 2);
}

// S-TEAM-10
#[test]
fn status_after_restart_reports_stopped() {
    let mut f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    for title in ["Fix login", "Write docs"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (working, finished) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    // the second worker had ended its turn before the app was closed; the first was at work
    f.finish_turn(&finished.id, 3, 4);
    f.restart();
    // no agent came back by itself
    for w in [&lead, &working, &finished] {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
    }
    assert_eq!(
        f.core.sessions.get(&working.id).unwrap().state,
        SessionState::Sleeping
    );
    assert_eq!(f.notices(&working.id), ["notice.team_app_closed"]);
    // the user wakes the lead; it asks where its team stands: the worker that was cut off is stopped, and the one
    // that had finished is done
    f.core.wake_session(&lead.id).unwrap();
    let ep = f.endpoint(&lead);
    let reply = tool(&ep, "team_status", json!({}));
    assert!(!reply.is_error, "{}", reply.text);
    let status: Value = serde_json::from_str(&reply.text).unwrap();
    let rows = status["workers"].as_array().unwrap();
    let row = |handle: &str| rows.iter().find(|r| r["worker"] == handle).unwrap();
    assert_eq!(rows.len(), 2, "{status}");
    assert_eq!(row("w1")["state"], "stopped");
    assert_eq!(row("w2")["state"], "done");
    assert!(!reply.text.contains(&ep.token));
    // the wait says the same at once, and a message does not bring the worker back
    let at = Instant::now();
    let waited = f.core.team.wait(&lead.id, "w1", 50).unwrap();
    assert!(at.elapsed() < Duration::from_secs(5));
    assert_eq!(waited["state"], "stopped");
    let error = f.core.team.send(&lead.id, "w1", "Carry on.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "worker w1 is stopped"),
        "{error:?}"
    );
    assert!(!f.core.chat.is_running(&working.id));
    // new workers do not reuse a number of the run before
    f.skip_confirm();
    let reply = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Next", "More.", false))
        .unwrap();
    assert_eq!(reply["worker"], "w3");
}

#[test]
fn shutdown_releases_a_waiting_call_as_denied() {
    let f = Fixture::new();
    let lead = f.lead();
    let call = f.create_in_thread(&lead, worker_args("Waiting", "Never answered.", false));
    f.wait_for_request();
    f.core.team.shutdown();
    let reply = finish(&call, "the denial");
    assert!(
        matches!(reply, Err(CoreError::Invalid(text)) if text == "denied by the user"),
        "the app is closing: nothing is allowed"
    );
    assert!(f.core.team.requests().is_empty());
    assert!(!f.core.team.is_listening());
    assert!(f.workers().is_empty());
}

// S-TEAM-7
#[test]
fn ninth_waiting_create_worker_is_refused() {
    let f = Fixture::new();
    // A call that is wrongly left waiting ends after this, not after the ten minutes of the product.
    f.core.team.set_confirm_wait(Duration::from_secs(8));
    let lead = f.lead();
    let other = f.lead();
    let ask = |n: usize| worker_args("Job", &format!("Task {n}."), false);
    let waiting: Vec<_> = (1..=8).map(|n| f.create_in_thread(&lead, ask(n))).collect();
    wait_for("eight spawn requests", || f.core.team.requests().len() == 8);
    // a ninth is refused at once, and the user is not asked about it
    let ninth = f.core.team.create_worker(&lead.id, ask(9));
    assert!(
        matches!(&ninth, Err(CoreError::Invalid(text)) if text == "too many requests waiting"),
        "{ninth:?}"
    );
    assert_eq!(f.core.team.requests().len(), 8);
    // another lead has its own places
    let theirs = f.create_in_thread(&other, ask(100));
    wait_for("the other lead's request", || {
        f.core.team.requests().len() == 9
    });
    // an answer gives its place back, once the answered call has left its wait: it ends with the worker it started
    let first = f.core.team.requests().remove(0);
    assert_eq!(first.lead_id, lead.id);
    f.core.team.answer_spawn(&first.request_id, true).unwrap();
    let answered: usize = first
        .task
        .trim_start_matches("Task ")
        .trim_end_matches('.')
        .parse()
        .unwrap();
    finish(&waiting[answered - 1], "the answered call").unwrap();
    let again = f.create_in_thread(&lead, ask(10));
    wait_for("the freed place to be used", || {
        f.core
            .team
            .requests()
            .iter()
            .filter(|r| r.lead_id == lead.id)
            .count()
            == 8
    });
    f.core.team.shutdown();
    // the answered call has ended and been read above
    let others = waiting
        .iter()
        .enumerate()
        .filter(|(n, _)| n + 1 != answered)
        .map(|(_, call)| call);
    for call in others.chain([&theirs, &again]) {
        let _ = finish(call, "the end of a waiting call");
    }
}

// S-TEAM-7
#[test]
fn deny_cooldown_skips_new_prompt() {
    let f = Fixture::new();
    // long enough that no slow machine outlasts it between the denial and the next call
    f.core.team.set_deny_cooldown(Duration::from_secs(60));
    // a prompt that is wrongly shown again ends after this, not after the ten minutes of the product
    f.core.team.set_confirm_wait(Duration::from_secs(4));
    let lead = f.lead();
    let other = f.lead();
    let first = f.create_in_thread(&lead, worker_args("Job", "First.", false));
    let request = f.wait_for_request();
    f.core
        .team
        .answer_spawn(&request.request_id, false)
        .unwrap();
    assert!(finish(&first, "the denial").is_err());
    // the user just said no: the same lead asking again is denied without a new question
    let seen = f.sink.events().len();
    let again = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Job", "Second.", false));
    assert!(
        matches!(&again, Err(CoreError::Invalid(text)) if text == "denied by the user"),
        "{again:?}"
    );
    assert!(
        !f.sink
            .events()
            .iter()
            .skip(seen)
            .any(|e| matches!(e, CoreEvent::TeamChanged(v) if !v.spawn_requests.is_empty())),
        "the user was asked again"
    );
    assert!(f.workers().is_empty());
    // another lead is asked as usual
    let theirs = f.create_in_thread(&other, worker_args("Job", "Theirs.", false));
    let request = f.wait_for_request();
    assert_eq!(request.lead_id, other.id);
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    finish(&theirs, "the other lead's worker").unwrap();
    // the pause ends by itself: that lead is denied once with a short one, and after more than it, asked again
    f.core.team.set_deny_cooldown(Duration::from_millis(300));
    let denied = f.create_in_thread(&other, worker_args("Job", "Theirs again.", false));
    let request = f.wait_for_request();
    f.core
        .team
        .answer_spawn(&request.request_id, false)
        .unwrap();
    assert!(finish(&denied, "the second denial").is_err());
    std::thread::sleep(Duration::from_millis(900));
    let later = f.create_in_thread(&other, worker_args("Job", "Third.", false));
    let request = f.wait_for_request();
    assert_eq!(request.lead_id, other.id);
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    assert_eq!(finish(&later, "the worker").unwrap()["status"], "started");
}

// S-TEAM-8
#[test]
fn queue_is_capped_per_lead() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    let ask = |lead: &Session, n: usize| {
        f.core.team.create_worker(
            &lead.id,
            worker_args(&format!("Job {n}"), &format!("Task {n}."), false),
        )
    };
    assert_eq!(ask(&lead, 0).unwrap()["status"], "started");
    for n in 1..=31 {
        assert_eq!(ask(&lead, n).unwrap()["status"], "queued", "{n}");
    }
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 31);
    // Two requests wait for the user while one place is left; both are allowed: the first to come takes the place, the
    // other is refused when it is to be queued (the check under the lock), and gives its number back.
    f.ask_again();
    let (first, second) = (
        f.create_in_thread(&lead, worker_args("Race", "Race one.", false)),
        f.create_in_thread(&lead, worker_args("Race", "Race two.", false)),
    );
    wait_for("two spawn requests", || f.core.team.requests().len() == 2);
    for request in f.core.team.requests() {
        f.core.team.answer_spawn(&request.request_id, true).unwrap();
    }
    let results = [
        finish(&first, "the first call"),
        finish(&second, "the second call"),
    ];
    let (queued, refused): (Vec<_>, Vec<_>) = results.iter().partition(|r| r.is_ok());
    assert_eq!((queued.len(), refused.len()), (1, 1), "{results:?}");
    assert!(
        matches!(refused[0], Err(CoreError::Invalid(text)) if text == "team queue is full"),
        "{results:?}"
    );
    let taken = queued[0].as_ref().unwrap()["worker"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 32);
    // a lead whose queue is full is refused before the user is asked about the worker
    let seen = f.sink.events().len();
    let full = ask(&lead, 33);
    assert!(
        matches!(&full, Err(CoreError::Invalid(text)) if text == "team queue is full"),
        "{full:?}"
    );
    assert!(f.core.team.requests().is_empty());
    assert!(
        !f.sink
            .events()
            .iter()
            .skip(seen)
            .any(|e| matches!(e, CoreEvent::TeamChanged(v) if !v.spawn_requests.is_empty())),
        "the user was asked about a worker that cannot wait anywhere"
    );
    // another lead's queue is its own
    f.skip_confirm();
    let other = f.lead();
    assert_eq!(ask(&other, 100).unwrap()["status"], "started");
    assert_eq!(ask(&other, 101).unwrap()["status"], "queued");
    // a place frees when an entry leaves; the call refused in the race did not use up its number
    f.core.team.stop(&lead.id, "w2").unwrap();
    let again = ask(&lead, 34).unwrap();
    assert_eq!(again["status"], "queued");
    let released = if taken == "w33" { "w34" } else { "w33" };
    assert_eq!(again["worker"], released);
}

// S-TEAM-8
#[test]
fn capped_lead_does_not_block_other_leads() {
    let f = Fixture::new();
    f.skip_confirm();
    // two for each lead, two in the whole app
    f.limits(2, 2);
    let (a, b) = (f.lead(), f.lead());
    let ask = |lead: &Session, n: usize| {
        f.core
            .team
            .create_worker(
                &lead.id,
                worker_args(&format!("Job {n}"), &format!("Task {n}."), false),
            )
            .unwrap()
    };
    assert_eq!(ask(&a, 1)["status"], "started");
    assert_eq!(ask(&a, 2)["status"], "started");
    // A's third waits first in line, held back by A's own cap; B's first waits behind it, held back by the app's
    assert_eq!(ask(&a, 3)["status"], "queued");
    assert_eq!(ask(&b, 4)["status"], "queued");
    let waiting = |lead: &Session| f.core.team.view(&lead.id).unwrap().queued;
    assert_eq!(waiting(&a)[0].reason, QueueReason::SessionLimit);
    assert_eq!(waiting(&b)[0].reason, QueueReason::GlobalLimit);
    assert!(waiting(&a)[0].position < waiting(&b)[0].position);
    // room for one more in the app: A is still at its own cap, so B's worker goes, not A's that came first
    f.limits(2, 3);
    f.core.team.tick().unwrap();
    assert!(waiting(&b).is_empty(), "B's worker started");
    let of_b = |w: &Session| {
        w.team
            == Some(TeamRole::Worker {
                lead_id: b.id.clone(),
            })
    };
    assert_eq!(f.workers().iter().filter(|w| of_b(w)).count(), 1);
    let of_a = waiting(&a);
    assert_eq!(of_a.len(), 1);
    assert_eq!(of_a[0].reason, QueueReason::SessionLimit);
}

// S-TEAM-8
#[test]
fn queued_reason_refreshes_when_cap_changes() {
    let f = Fixture::new();
    f.skip_confirm();
    // the app holds one worker; the lead alone could hold four
    f.limits(4, 1);
    let lead = f.lead();
    for title in ["First", "Second"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let reason = || f.core.team.view(&lead.id).unwrap().queued[0].reason;
    assert_eq!(reason(), QueueReason::GlobalLimit);
    // the limits change: now the lead's own cap is what holds the worker back, and the next tick says so
    f.limits(1, 8);
    f.core.team.tick().unwrap();
    assert_eq!(reason(), QueueReason::SessionLimit);
    let last_told = f
        .sink
        .events()
        .into_iter()
        .rev()
        .find_map(|e| match e {
            CoreEvent::TeamChanged(v) if v.lead_id == lead.id => Some(v),
            _ => None,
        })
        .expect("the UI was told");
    assert_eq!(last_told.queued[0].reason, QueueReason::SessionLimit);
    // and back
    f.limits(4, 1);
    f.core.team.tick().unwrap();
    assert_eq!(reason(), QueueReason::GlobalLimit);
    assert_eq!(f.workers().len(), 1, "nothing started");
}

// S-TEAM-7
#[test]
fn a_replaced_lead_agent_loses_its_waiting_requests_and_queue() {
    let f = Fixture::new();
    f.limits(1, 8);
    let lead = f.lead();
    let old = f.endpoint(&lead);
    // one worker running, one queued, one request waiting for the user
    for (task, status) in [("One.", "started"), ("Two.", "queued")] {
        let call = f.create_in_thread(&lead, worker_args("Job", task, false));
        let request = f.wait_for_request();
        f.core.team.answer_spawn(&request.request_id, true).unwrap();
        assert_eq!(finish(&call, task).unwrap()["status"], status);
    }
    let waiting = f.create_in_thread(&lead, worker_args("Job", "Three.", false));
    f.wait_for_request();
    assert_eq!(f.core.team.view(&lead.id).unwrap().queued.len(), 1);
    // a new agent of the same lead starts before the end of the old one was reported
    f.core.team.lead_launch(&lead).unwrap();
    let reply = finish(&waiting, "the denial");
    assert!(
        matches!(&reply, Err(CoreError::Invalid(text)) if text == "denied by the user"),
        "{reply:?}"
    );
    let view = f.core.team.view(&lead.id).unwrap();
    assert!(view.spawn_requests.is_empty());
    assert!(
        view.queued.is_empty(),
        "what the old agent asked for is not the new agent's"
    );
    // the old agent's token is dead and the new one works
    let (status, _) = http(old.port, Some(&old.token), &rpc("ping", json!({})));
    assert_eq!(status, 401);
    let new = f.endpoint(&lead);
    assert_ne!(new.token, old.token);
    let (status, _) = http(new.port, Some(&new.token), &rpc("ping", json!({})));
    assert_eq!(status, 200);
    assert_eq!(f.workers().len(), 1, "the worker that runs goes on");
}

// S-TEAM-7
#[test]
fn the_user_reads_and_the_worker_gets_text_without_control_or_bidi_characters() {
    let f = Fixture::new();
    f.limits(1, 8);
    // only this test's own tick starts the queued worker: the background tick may not pick it first
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    let first = f.create_in_thread(&lead, worker_args("First", "One.", false));
    let request = f.wait_for_request();
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    finish(&first, "the first worker").unwrap();
    // text with which a lead could make its request read differently from what it asks
    let call = f.create_in_thread(
        &lead,
        worker_args(
            "Fix\u{202E}gnp.exe\u{1b}[31m",
            "Do it.\u{0}\nThen\u{2066}this\u{7}.",
            false,
        ),
    );
    let request = f.wait_for_request();
    assert_eq!(request.title, "Fixgnp.exe[31m");
    assert_eq!(request.task, "Do it.\nThenthis.");
    f.core.team.answer_spawn(&request.request_id, true).unwrap();
    assert_eq!(
        finish(&call, "the queued worker").unwrap()["status"],
        "queued"
    );
    assert_eq!(
        f.core.team.view(&lead.id).unwrap().queued[0].title,
        "Fixgnp.exe[31m"
    );
    // the worker is given what the user read
    f.core.team.stop(&lead.id, "w1").unwrap();
    f.core.team.tick().unwrap();
    let second = f
        .workers()
        .into_iter()
        .find(|w| w.title.ends_with("-w2"))
        .expect("the queued worker started");
    assert!(f
        .transcript(&second.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Do it.\nThenthis.")));
}

// M10-T15, review round 1. The rules the CEO ruled: a message to a worker that the app put to sleep wakes it, through
// the limits and the budget (R1); `wait` for any worker tells each piece of news once (R2); a worker in error ends its
// process like a finished one (R3); a worker the user woke while the team is paused stays awake (R4); a worker the app
// put to sleep still reads "done" (R5).

/// What the app does with workers that ended their turn and were left alone (S-TEAM-9): after the idle time it ends
/// their processes. The tests' idle time is short, and only their own ticks look at the workers.
fn idle_out(f: &Fixture, workers: &[&Session]) {
    f.core.team.set_idle_sleep(Duration::from_millis(200));
    f.core.team.tick().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    f.core.team.tick().unwrap();
    for w in workers {
        assert!(
            !f.core.chat.is_running(&w.id),
            "{} did not go to sleep",
            w.title
        );
    }
}

// S-TEAM-9
#[test]
fn send_wakes_a_worker_the_app_put_to_sleep() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write docs.", false))
        .unwrap();
    let docs = f.worker(&lead, "w1");
    f.finish_turn(&docs.id, 1, 1);
    idle_out(&f, &[&docs]);
    // the lead asks for more: the worker runs again, and this message is what it is woken with
    let reply = f
        .core
        .team
        .send(&lead.id, "w1", "Now the changelog.")
        .unwrap();
    assert_eq!(reply, json!({"status":"sent"}));
    assert!(f.core.chat.is_running(&docs.id));
    assert!(f.transcript(&docs.id).iter().any(
        |e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Now the changelog.")
    ));
    // it takes a place among the limits again, and the lead's tile says so
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 1);
}

// S-TEAM-11
#[test]
fn a_worker_the_app_put_to_sleep_still_reads_done_and_is_not_news() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.core
        .team
        .set_wait(Duration::from_secs(20), Duration::from_millis(50));
    let lead = f.lead();
    for title in ["Docs", "Slow"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (docs, slow) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    f.core
        .sessions
        .append_event(
            &docs.id,
            AgentEvent::AssistantText {
                id: "m1".into(),
                text: "Docs are written.".into(),
            },
        )
        .unwrap();
    f.finish_turn(&docs.id, 1, 1);
    // the lead hears of it once, while the worker is still alive
    assert_eq!(
        f.core.team.wait(&lead.id, "any", 5).unwrap()["worker"],
        "w1"
    );
    idle_out(&f, &[&docs]);
    assert_eq!(
        f.core.sessions.get(&docs.id).unwrap().state,
        SessionState::Sleeping
    );
    // asleep for lack of work is not "stopped": the lead reads that it is done, with its last words
    assert_eq!(
        f.core.team.wait(&lead.id, "w1", 0).unwrap(),
        json!({"worker":"w1","state":"done","turn_ok":true,"summary":"Docs are written.","files_changed":[],"tokens":2,"needs":null})
    );
    let status = f.core.team.status(&lead.id).unwrap();
    assert_eq!(status["workers"][0]["state"], "done");
    // and going to sleep is not a change: a wait for any worker goes on waiting for the one that is still at work
    let waiting = {
        let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
        std::thread::spawn(move || {
            let at = Instant::now();
            (team.wait(&lead_id, "any", 30), at.elapsed())
        })
    };
    std::thread::sleep(Duration::from_millis(500));
    f.finish_turn(&slow.id, 1, 1);
    let (reply, took) = waiting.join().unwrap();
    assert_eq!(reply.unwrap()["worker"], "w2");
    assert!(took < Duration::from_secs(15), "{took:?}");
}

// S-TEAM-8
#[test]
fn a_message_does_not_wake_a_sleeping_worker_past_the_leads_cap() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("First", "One.", false))
        .unwrap();
    let first = f.worker(&lead, "w1");
    f.finish_turn(&first.id, 1, 1);
    idle_out(&f, &[&first]);
    // its place went to another worker: the lead is at its cap of one
    let second = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Second", "Two.", false))
        .unwrap();
    assert_eq!(second["status"], "started");
    let error = f
        .core
        .team
        .send(&lead.id, "w1", "Back to work.")
        .unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "worker w1 is stopped and cannot start now: this team already runs as many workers as it may"),
        "{error:?}"
    );
    let heard = |id: &str| {
        f.transcript(id)
            .iter()
            .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Back to work."))
    };
    assert!(!f.core.chat.is_running(&first.id));
    assert!(!heard(&first.id), "a refused message reaches no one");
    // a place frees: the same message wakes it
    f.core.team.stop(&lead.id, "w2").unwrap();
    assert_eq!(
        f.core.team.send(&lead.id, "w1", "Back to work.").unwrap(),
        json!({"status":"sent"})
    );
    assert!(f.core.chat.is_running(&first.id));
    assert!(heard(&first.id));
}

// S-TEAM-8
#[test]
fn a_message_does_not_wake_a_sleeping_worker_past_the_apps_cap() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(4, 1);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let (a, b) = (f.lead(), f.lead());
    f.core
        .team
        .create_worker(&a.id, worker_args("Mine", "One.", false))
        .unwrap();
    let mine = f.worker(&a, "w1");
    f.finish_turn(&mine.id, 1, 1);
    idle_out(&f, &[&mine]);
    // the app's one place is taken by a worker of another lead
    let theirs = f
        .core
        .team
        .create_worker(&b.id, worker_args("Theirs", "Two.", false))
        .unwrap();
    assert_eq!(theirs["status"], "started");
    let error = f.core.team.send(&a.id, "w1", "Back to work.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "worker w1 is stopped and cannot start now: the app already runs as many workers as it may"),
        "{error:?}"
    );
    assert!(!f.core.chat.is_running(&mine.id));
    f.core.team.stop(&b.id, "w1").unwrap();
    assert_eq!(
        f.core.team.send(&a.id, "w1", "Back to work.").unwrap(),
        json!({"status":"sent"})
    );
    assert!(f.core.chat.is_running(&mine.id));
}

// S-TEAM-11
#[test]
fn a_message_does_not_wake_a_sleeping_worker_while_the_team_is_paused() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write docs.", false))
        .unwrap();
    let docs = f.worker(&lead, "w1");
    f.finish_turn(&docs.id, 1, 1);
    idle_out(&f, &[&docs]);
    // the team used all of its budget
    f.finish_turn(&lead.id, 600, 600);
    assert!(f.core.team.view(&lead.id).unwrap().paused);
    let error = f.core.team.send(&lead.id, "w1", "More docs.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "team paused: budget reached"),
        "{error:?}"
    );
    assert!(!f.core.chat.is_running(&docs.id));
    // the user raises the budget: the message wakes the worker
    f.budget(100_000);
    assert_eq!(
        f.core.team.send(&lead.id, "w1", "More docs.").unwrap(),
        json!({"status":"sent"})
    );
    assert!(f.core.chat.is_running(&docs.id));
}

// S-TEAM-11
#[test]
fn a_paused_team_sends_nothing_even_to_a_running_worker() {
    let f = Fixture::new();
    f.skip_confirm();
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Busy", "Work.", false))
        .unwrap();
    let busy = f.worker(&lead, "w1");
    f.finish_turn(&lead.id, 600, 600);
    assert!(f.core.team.view(&lead.id).unwrap().paused);
    let error = f.core.team.send(&lead.id, "w1", "More.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "team paused: budget reached"),
        "{error:?}"
    );
    assert!(f.core.queue.list(&busy.id).unwrap().is_empty());
    assert!(!f
        .transcript(&busy.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "More.")));
}

// S-TEAM-9
#[test]
fn a_worker_stopped_on_purpose_is_not_woken_by_a_message() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    for title in ["User", "Lead", "Team"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let workers: Vec<Session> = ["w1", "w2", "w3"]
        .iter()
        .map(|handle| f.worker(&lead, handle))
        .collect();
    for w in &workers {
        f.finish_turn(&w.id, 1, 1);
    }
    idle_out(&f, &workers.iter().collect::<Vec<_>>());
    let refused = |handle: &str| {
        let error = f
            .core
            .team
            .send(&lead.id, handle, "Back to work.")
            .unwrap_err();
        assert!(
            matches!(&error, CoreError::Invalid(text) if *text == format!("worker {handle} is stopped")),
            "{handle}: {error:?}"
        );
    };
    // w1: its user wakes it by hand and stops it again
    f.core.wake_session(&workers[0].id).unwrap();
    assert!(f.core.chat.is_running(&workers[0].id));
    f.core.sleep_session(&workers[0].id).unwrap();
    refused("w1");
    // w2: the lead stops it
    f.core.team.stop(&lead.id, "w2").unwrap();
    refused("w2");
    // w3: the user stops the whole team
    f.core.team.stop_all(&lead.id).unwrap();
    refused("w3");
    for w in &workers {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
    }
}

// S-TEAM-11
#[test]
fn wait_for_any_worker_never_reports_the_same_news_twice() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    for title in ["One", "Two", "Three"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (one, two) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    let any = |seconds: u64| f.core.team.wait(&lead.id, "any", seconds).unwrap();
    f.core
        .team
        .set_wait(Duration::from_secs(2), Duration::from_millis(50));
    // w1 finishes: the lead is told, once
    f.finish_turn(&one.id, 1, 1);
    let first = any(10);
    assert_eq!(
        (first["worker"].as_str(), first["state"].as_str()),
        (Some("w1"), Some("done"))
    );
    // nothing new: the next wait blocks until its cap, it does not tell w1 again
    let at = Instant::now();
    let again = any(10);
    assert_eq!(again["state"], "running", "{again}");
    assert!(
        at.elapsed() >= Duration::from_secs(2),
        "it did not wait: {:?}",
        at.elapsed()
    );
    assert_eq!(
        again["workers"],
        json!([
            {"worker":"w1","state":"done"},
            {"worker":"w2","state":"running"},
            {"worker":"w3","state":"running"}
        ])
    );
    // a wait that is blocked wakes for the next worker that finishes
    f.core
        .team
        .set_wait(Duration::from_secs(20), Duration::from_millis(50));
    let blocked = {
        let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
        std::thread::spawn(move || team.wait(&lead_id, "any", 30))
    };
    std::thread::sleep(Duration::from_millis(300));
    f.finish_turn(&two.id, 1, 1);
    assert_eq!(blocked.join().unwrap().unwrap()["worker"], "w2");
    // asked for by name a worker answers every time, and still it is not news again
    f.core
        .team
        .set_wait(Duration::from_secs(1), Duration::from_millis(50));
    assert_eq!(
        f.core.team.wait(&lead.id, "w1", 0).unwrap()["state"],
        "done"
    );
    assert_eq!(any(5)["state"], "running");
    // a new turn is news again, though the word is the same
    assert_eq!(
        f.core.team.send(&lead.id, "w1", "One more thing.").unwrap(),
        json!({"status":"sent"})
    );
    f.finish_turn(&one.id, 1, 1);
    assert_eq!(any(5)["worker"], "w1");
}

// S-TEAM-11
#[test]
fn a_new_lead_agent_is_told_again_what_the_old_one_was_told() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .team
        .set_wait(Duration::from_secs(1), Duration::from_millis(50));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Done", "Work.", false))
        .unwrap();
    f.finish_turn(&f.worker(&lead, "w1").id, 1, 1);
    let any = || f.core.team.wait(&lead.id, "any", 5).unwrap();
    assert_eq!(any()["worker"], "w1");
    let already = any();
    assert_eq!(already["state"], "done", "told already");
    assert!(already.get("worker").is_none());
    // the lead's agent is replaced by a new one, which knows nothing of it
    f.core.team.lead_launch(&lead).unwrap();
    assert_eq!(any()["worker"], "w1");
}

// S-TEAM-9
#[test]
fn an_error_worker_ends_its_process_and_keeps_its_card_and_its_error() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Broken", "Work.", false))
        .unwrap();
    let broken = f.worker(&lead, "w1");
    for event in [
        AgentEvent::AssistantText {
            id: "m1".into(),
            text: "Tried twice.".into(),
        },
        AgentEvent::Error {
            message: "Usage limit reached".into(),
        },
    ] {
        f.core.sessions.append_event(&broken.id, event).unwrap();
    }
    // the CLI reported the error and is still there
    assert_eq!(
        f.core.sessions.get(&broken.id).unwrap().state,
        SessionState::Error
    );
    assert!(f.core.chat.is_running(&broken.id));
    idle_out(&f, &[&broken]);
    wait_for("the exit to be stored", || {
        f.transcript(&broken.id)
            .iter()
            .any(|e| matches!(e, AgentEvent::Exited { .. }))
    });
    // the process is gone, and with it the place it held; the card and the error stay
    assert_eq!(
        f.core.sessions.get(&broken.id).unwrap().state,
        SessionState::Error
    );
    assert_eq!(
        f.core.team.wait(&lead.id, "w1", 0).unwrap(),
        json!({"worker":"w1","state":"error","turn_ok":false,"summary":"Tried twice.","files_changed":[],"tokens":null,"needs":null})
    );
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 0);
    let next = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Next", "More.", false))
        .unwrap();
    assert_eq!(next["status"], "started", "the lead's one place is free");
}

// S-TEAM-11
#[test]
fn a_worker_the_user_woke_while_the_team_is_paused_is_left_running() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Mine", "Work.", false))
        .unwrap();
    let mine = f.worker(&lead, "w1");
    f.finish_turn(&mine.id, 600, 600);
    // the team pauses: the worker sleeps and the lead is told
    f.core.team.tick().unwrap();
    assert!(!f.core.chat.is_running(&mine.id));
    assert_eq!(f.notices(&lead.id), ["notice.team_budget_paused"]);
    // the user wakes it by hand: the pause keeps the app from starting workers, not the user
    f.core.wake_session(&mine.id).unwrap();
    for _ in 0..3 {
        f.core.team.tick().unwrap();
    }
    assert!(
        f.core.chat.is_running(&mine.id),
        "the pause put to sleep a worker its user woke"
    );
    assert_eq!(f.notices(&lead.id).len(), 1);
    // the app itself starts nothing while the team is paused
    let refused = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Another", "More.", false));
    assert!(
        matches!(&refused, Err(CoreError::Invalid(text)) if text == "team paused: budget reached"),
        "{refused:?}"
    );
}

// S-TEAM-5
#[test]
fn a_lead_has_at_most_four_waits_at_a_time() {
    let f = Fixture::new();
    f.skip_confirm();
    // The four waits must still be held when the fifth call comes: a loaded machine may be late by seconds.
    f.core
        .team
        .set_wait(Duration::from_secs(8), Duration::from_millis(50));
    let (lead, other) = (f.lead(), f.lead());
    for lead in [&lead, &other] {
        f.core
            .team
            .create_worker(&lead.id, worker_args("Slow", "Take your time.", false))
            .unwrap();
    }
    let (registered, waits) = channel();
    let lead_id = lead.id.clone();
    f.core.team.set_test_point(move |phase, id| {
        if phase == "team_wait_call" && id == lead_id {
            registered.send(()).unwrap();
        }
    });
    let calls: Vec<_> = (0..4)
        .map(|_| {
            let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
            std::thread::spawn(move || team.wait(&lead_id, "w1", 30))
        })
        .collect();
    for _ in 0..4 {
        finish(&waits, "team_wait registration");
    }
    // a fifth is refused at once; it does not hold a thread of the app for its wait
    let at = Instant::now();
    let fifth = f.core.team.wait(&lead.id, "w1", 30);
    assert!(
        matches!(&fifth, Err(CoreError::Invalid(text)) if text == "too many team_wait calls at once"),
        "{fifth:?}"
    );
    assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
    // another lead has its own four places
    assert_eq!(
        f.core.team.wait(&other.id, "w1", 0).unwrap()["state"],
        "running"
    );
    // the places come back when the calls end
    for call in calls {
        assert_eq!(call.join().unwrap().unwrap()["state"], "running");
    }
    assert_eq!(
        f.core.team.wait(&lead.id, "w1", 0).unwrap()["state"],
        "running"
    );
}

// S-TEAM-5
#[test]
fn a_worker_has_at_most_twenty_messages_waiting() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Busy", "Work.", false))
        .unwrap();
    let busy = f.worker(&lead, "w1");
    // the worker is in its turn: every message waits for the end of it
    for n in 1..=20 {
        let reply = f
            .core
            .team
            .send(&lead.id, "w1", &format!("Message {n}."))
            .unwrap();
        assert_eq!(reply, json!({"status":"queued"}), "{n}");
    }
    let error = f.core.team.send(&lead.id, "w1", "Message 21.").unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "worker w1 already has 20 messages waiting"),
        "{error:?}"
    );
    assert_eq!(f.core.queue.list(&busy.id).unwrap().len(), 20);
}

/// Runs `stop_all` of the lead once, right before a worker of the team would start.
fn stop_all_before_the_next_spawn(f: &Fixture, lead: &Session) -> Arc<AtomicBool> {
    let team = Arc::downgrade(&f.core.team);
    let (lead_id, fired) = (lead.id.clone(), Arc::new(AtomicBool::new(false)));
    let hook_fired = fired.clone();
    f.core.team.set_before_spawn(move || {
        // the user presses "stop the whole team" in the gap
        if !hook_fired.swap(true, Ordering::SeqCst) {
            team.upgrade().unwrap().stop_all(&lead_id).unwrap();
        }
    });
    fired
}

// S-TEAM-9
#[test]
fn stop_all_between_the_allow_and_the_spawn_starts_nothing() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    let lead = f.lead();
    // the lead's own start is the only one so far
    f.take_args();
    let fired = stop_all_before_the_next_spawn(&f, &lead);
    let reply = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Late", "Too late.", false));
    assert!(
        matches!(&reply, Err(CoreError::Conflict(text)) if text == "the team was stopped"),
        "{reply:?}"
    );
    assert!(fired.load(Ordering::SeqCst));
    // no agent was started for it, and nobody was handed its task
    assert!(!f.args.exists(), "an agent was started");
    for w in f.workers() {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
        assert!(!f
            .transcript(&w.id)
            .iter()
            .any(|e| matches!(e, AgentEvent::UserMessage { .. })));
    }
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 0);
    // the place it held is free again: with a limit of one, the next worker starts at once
    let next = f
        .core
        .team
        .create_worker(&lead.id, worker_args("Next", "On time.", false))
        .unwrap();
    assert_eq!(next["status"], "started");
}

// S-TEAM-9
#[test]
fn stop_all_after_a_queued_worker_was_picked_and_before_it_spawns_starts_nothing() {
    let f = Fixture::new();
    f.skip_confirm();
    f.limits(1, 8);
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    for (title, task, status) in [("First", "One.", "started"), ("Second", "Two.", "queued")] {
        let reply = f
            .core
            .team
            .create_worker(&lead.id, worker_args(title, task, false))
            .unwrap();
        assert_eq!(reply["status"], status);
    }
    // the place frees and the second worker is next; the user stops the team as the tick starts it
    f.core.team.stop(&lead.id, "w1").unwrap();
    let fired = stop_all_before_the_next_spawn(&f, &lead);
    f.core.team.tick().unwrap();
    assert!(fired.load(Ordering::SeqCst));
    for w in f.workers() {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
        assert!(!f
            .transcript(&w.id)
            .iter()
            .any(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Two.")));
    }
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!((view.running, view.queued.len()), (0, 0));
    // the user stopped it: nobody is told that a worker failed to start
    assert!(f.notices(&lead.id).is_empty(), "{:?}", f.notices(&lead.id));
}

// S-TEAM-9
#[test]
fn a_message_whose_gate_refuses_never_starts_a_sleeping_agent() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Mine", "Work.", false))
        .unwrap();
    let mine = f.worker(&lead, "w1");
    f.core.sleep_session(&mine.id).unwrap();
    assert!(!f.core.chat.is_running(&mine.id));
    let wakes = |id: &str| {
        f.transcript(id)
            .iter()
            .filter(|e| matches!(e, AgentEvent::UserMessage { text, .. } if text == "Wake up."))
            .count()
    };
    let refused = f
        .core
        .chat
        .send_gated(&mine.id, "Wake up.", &mut |delivery| {
            assert_eq!(delivery, Delivery::Wake);
            Err(CoreError::Invalid("not now".into()))
        });
    assert!(
        matches!(&refused, Err(CoreError::Invalid(text)) if text == "not now"),
        "{refused:?}"
    );
    assert!(!f.core.chat.is_running(&mine.id));
    assert_eq!(wakes(&mine.id), 0);
    assert_eq!(
        f.core.sessions.get(&mine.id).unwrap().state,
        SessionState::Sleeping
    );
    // a gate that lets it start: the agent runs and the message is in
    let sent = f
        .core
        .chat
        .send_gated(&mine.id, "Wake up.", &mut |_| Ok(()))
        .unwrap();
    assert_eq!(sent, SendOutcome::Sent);
    assert!(f.core.chat.is_running(&mine.id));
    assert_eq!(wakes(&mine.id), 1);
    // while the agent is in its turn the gate hears how many messages wait already
    let mut heard = Vec::new();
    let queued = f
        .core
        .chat
        .send_gated(&mine.id, "Later.", &mut |delivery| {
            heard.push(delivery);
            Ok(())
        })
        .unwrap();
    assert!(matches!(queued, SendOutcome::Queued { .. }), "{queued:?}");
    assert_eq!(heard, [Delivery::Queue(0)]);
}

/// A message to the session that stays in the runtime's gate, with the session's lock held, until the sender is used or
/// dropped; the gate then lets it go on if `admit`, else refuses it. The receiver says that the message is in the gate.
fn message_in_the_gate(
    f: &Fixture,
    id: &str,
    admit: bool,
) -> (
    Receiver<()>,
    Sender<()>,
    JoinHandle<Result<SendOutcome, CoreError>>,
) {
    let (inside, entered) = channel();
    let (go, wait) = channel::<()>();
    let (chat, id) = (f.core.chat.clone(), id.to_owned());
    let message = std::thread::spawn(move || {
        chat.send_gated(&id, "Back to work.", &mut |_| {
            inside.send(()).unwrap();
            let _ = wait.recv();
            if admit {
                Ok(())
            } else {
                Err(CoreError::Invalid("held".into()))
            }
        })
    });
    (entered, go, message)
}

/// What the lead gets for a message to a worker that was stopped on purpose.
#[track_caller]
fn assert_stopped_on_purpose(f: &Fixture, lead: &Session, handle: &str) {
    let error = f
        .core
        .team
        .send(&lead.id, handle, "Back to work.")
        .expect_err("a message started a worker that was stopped on purpose");
    assert!(
        matches!(&error, CoreError::Invalid(text) if *text == format!("worker {handle} is stopped")),
        "{error:?}"
    );
}

// S-TEAM-9
#[test]
fn stop_all_forgets_the_idle_sleeps_before_it_puts_a_running_worker_to_sleep() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    for title in ["Idle", "Busy"] {
        f.core
            .team
            .create_worker(&lead.id, worker_args(title, "Work.", false))
            .unwrap();
    }
    let (idle, busy) = (f.worker(&lead, "w1"), f.worker(&lead, "w2"));
    // w1 ended its turn and the app put it to sleep; w2 is at work
    f.finish_turn(&idle.id, 1, 1);
    idle_out(&f, &[&idle]);
    assert!(f.core.chat.idle_slept(&idle.id));
    assert!(f.core.chat.is_running(&busy.id));
    // putting w2 to sleep takes a while (a message to it holds its lock): the user stops the whole team meanwhile
    let (entered, go, held) = message_in_the_gate(&f, &busy.id, false);
    finish(&entered, "the message to w2 to be in the gate");
    let stop = {
        let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
        std::thread::spawn(move || team.stop_all(&lead_id))
    };
    // w1 is stopped before w2 is looked at, and not after: a message in that time must not start it
    let deadline = Instant::now() + Duration::from_secs(3);
    while f.core.chat.idle_slept(&idle.id) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let forgotten = !f.core.chat.idle_slept(&idle.id);
    let (refused, stopped) = std::thread::scope(|scope| {
        // Only send if w1 was forgotten, and bound the wait so a blocked send cannot hold w2's gate forever.
        let refused = if forgotten {
            let (done, received) = channel();
            let (f, lead) = (&f, &lead);
            scope.spawn(move || {
                assert_stopped_on_purpose(f, lead, "w1");
                let _ = done.send(());
            });
            received.recv_timeout(Duration::from_secs(3)).is_ok()
        } else {
            false
        };
        go.send(()).unwrap();
        held.join().unwrap().unwrap_err();
        (refused, stop.join().unwrap().unwrap())
    });
    assert!(
        forgotten,
        "stop_all left w1 free to be started by a message while it put w2 to sleep"
    );
    assert!(refused, "a message to stopped w1 waited for the gate of w2");
    assert_eq!(stopped, 1, "w2 was the only one running");
    for w in [&idle, &busy] {
        assert!(!f.core.chat.is_running(&w.id), "{}", w.title);
    }
}

/// The lead's message to a worker the app put to sleep has passed the limits and is about to start its agent when the
/// user stops the worker (`stop`); the stop must end the agent that message starts.
fn stop_while_a_message_starts_a_sleeping_worker(
    stop: impl FnOnce(&TeamService, &str) -> Result<(), CoreError> + Send + 'static,
) {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write docs.", false))
        .unwrap();
    let docs = f.worker(&lead, "w1");
    f.finish_turn(&docs.id, 1, 1);
    idle_out(&f, &[&docs]);
    let (entered, go, message) = message_in_the_gate(&f, &docs.id, true);
    finish(&entered, "the message to w1 to be in the gate");
    // the stop waits for the worker's lock, that is for the message, and ends what it started
    let stopper = {
        let (team, lead_id) = (f.core.team.clone(), lead.id.clone());
        std::thread::spawn(move || stop(&team, &lead_id))
    };
    // time for the stop to look at the worker; whatever it saw, the end is the same
    std::thread::sleep(Duration::from_millis(300));
    go.send(()).unwrap();
    assert_eq!(message.join().unwrap().unwrap(), SendOutcome::Sent);
    stopper.join().unwrap().unwrap();
    assert!(
        !f.core.chat.is_running(&docs.id),
        "the message started the worker after the stop"
    );
    assert_stopped_on_purpose(&f, &lead, "w1");
}

// S-TEAM-9
#[test]
fn stopping_a_worker_waits_for_a_message_that_is_starting_it() {
    stop_while_a_message_starts_a_sleeping_worker(|team, lead_id| {
        team.stop(lead_id, "w1").map(drop)
    });
}

// S-TEAM-9
#[test]
fn stopping_the_team_waits_for_a_message_that_is_starting_a_worker() {
    stop_while_a_message_starts_a_sleeping_worker(|team, lead_id| team.stop_all(lead_id).map(drop));
}

// S-TEAM-9
#[test]
fn the_idle_tick_of_the_sessions_does_not_free_a_worker_stopped_on_purpose() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Broken", "Work.", false))
        .unwrap();
    let broken = f.worker(&lead, "w1");
    f.core
        .sessions
        .append_event(
            &broken.id,
            AgentEvent::Error {
                message: "Usage limit reached".into(),
            },
        )
        .unwrap();
    // the app ends the process of the worker in error, which keeps its state: the session idle sleep looks at it again
    idle_out(&f, &[&broken]);
    wait_for("the exit to be stored", || {
        f.transcript(&broken.id)
            .iter()
            .any(|e| matches!(e, AgentEvent::Exited { .. }))
    });
    // the lead stops it
    f.core.team.stop(&lead.id, "w1").unwrap();
    assert_stopped_on_purpose(&f, &lead, "w1");
    // the session idle sleep (S-SE-5) is on, and the worker has been still for long
    f.core
        .settings
        .set(serde_json::from_value(json!({"worktree":{"idle_sleep_minutes":5}})).unwrap())
        .unwrap();
    f.core
        .db
        .conn()
        .execute(
            "UPDATE sessions SET updated_at=?2 WHERE id=?1",
            [broken.id.as_str(), "2026-01-01T00:00:00Z"],
        )
        .unwrap();
    assert_eq!(
        f.core.sessions.tick(chrono::Utc::now()).unwrap(),
        vec![broken.id.clone()]
    );
    // what the app ended for lack of work may be started by a message; this was stopped on purpose
    assert_stopped_on_purpose(&f, &lead, "w1");
    assert!(!f.core.chat.is_running(&broken.id));
}

// M10-T16: the user's "Chạy lại" / "Đổi sang Claude/Codex" on a worker (`TeamService::retry`), and the two things the
// commands read (`view`) and write (`sleep_session`) for it.

/// The Codex of this core is the fake agent replaying a recorded app-server turn: it starts, takes the task, asks
/// for a permission and waits for the answer, so its process lives until the app ends it.
fn codex_agents(core: &Core) {
    core.chat.set_test_program(
        AgentKind::Codex,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol/codex-app-server-turn.jsonl")
                .to_string_lossy()
                .into_owned(),
        )],
    );
}

/// What the CLI reports when a worker runs out of quota.
fn fail(f: &Fixture, id: &str) {
    f.core
        .sessions
        .append_event(
            id,
            AgentEvent::Error {
                message: "Usage limit reached".into(),
            },
        )
        .unwrap();
}

/// The lines of the user in a session's transcript, oldest first: the task, then what was said to the worker since.
fn user_lines(f: &Fixture, id: &str) -> Vec<String> {
    f.transcript(id)
        .into_iter()
        .filter_map(|e| match e {
            AgentEvent::UserMessage { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// How many times the UI was told about the lead's team.
fn team_changes(f: &Fixture, lead: &Session) -> usize {
    f.sink
        .events()
        .iter()
        .filter(|e| matches!(e, CoreEvent::TeamChanged(v) if v.lead_id == lead.id))
        .count()
}

// S-TEAM-11
#[test]
fn retry_switches_agent() {
    let f = Fixture::new();
    f.skip_confirm();
    codex_agents(&f.core);
    let lead = f.lead();
    f.core
        .team
        .create_worker(
            &lead.id,
            worker_args("Fix login", "Fix the login bug.", true),
        )
        .unwrap();
    let old = f.worker(&lead, "w1");
    assert_eq!(old.agent, AgentKind::Claude);
    f.finish_turn(&old.id, 3, 4);
    fail(&f, &old.id);
    assert_eq!(
        f.core.sessions.get(&old.id).unwrap().state,
        SessionState::Error
    );
    let told = team_changes(&f, &lead);

    let new = f
        .core
        .team
        .retry(&old.id, Some(AgentKind::Codex))
        .expect("the worker is replaced");

    // the old worker stays a sleeping worker of the lead, with its history and its error
    let old_now = f.core.sessions.get(&old.id).unwrap();
    assert_eq!(old_now.state, SessionState::Sleeping);
    assert!(!f.core.chat.is_running(&old.id));
    assert_eq!(old_now.team, old.team);
    assert!(f
        .transcript(&old.id)
        .iter()
        .any(|e| matches!(e, AgentEvent::Error { message } if message == "Usage limit reached")));
    // the returned session is the new one: the other agent, the same lead, the next handle, the same title and task
    assert_ne!(new.id, old.id);
    assert_eq!(f.core.sessions.get(&new.id).unwrap().id, new.id);
    assert_eq!(new.agent, AgentKind::Codex);
    assert_eq!(
        new.team,
        Some(TeamRole::Worker {
            lead_id: lead.id.clone()
        })
    );
    assert_eq!(new.title, format!("{}-w2", lead.creature));
    let tree = new.worktree.as_ref().unwrap();
    assert_eq!(tree.branch, format!("team/{}/2-fix-login", lead.creature));
    assert_eq!(tree.base_ref, lead.worktree.as_ref().unwrap().branch);
    assert_eq!(f.workers().len(), 2);
    assert_eq!(
        user_lines(&f, &new.id),
        ["Fix the login bug."],
        "the task, once"
    );
    assert!(f.core.chat.is_running(&new.id));
    // the rules of every worker: never above the lead (an editing worker of an Ask lead asks), never bypass
    assert_eq!(new.permission_mode, PermissionMode::Ask);
    // the lead finds it under the title it gave, and the old one stopped
    let status = f.core.team.status(&lead.id).unwrap();
    let rows = status["workers"].as_array().unwrap();
    let row = |handle: &str| rows.iter().find(|r| r["worker"] == handle).unwrap();
    assert_eq!(row("w2")["title"], "Fix login");
    assert_eq!(row("w2")["agent"], "codex");
    assert_eq!(row("w1")["state"], "stopped");
    // the UI was told, and the view it was given counts the replacement alone
    assert!(team_changes(&f, &lead) > told);
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 1);
}

// S-TEAM-11
#[test]
fn retry_none_wakes_and_continues() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write the docs.", false))
        .unwrap();
    let worker = f.worker(&lead, "w1");
    fail(&f, &worker.id);
    f.core.sleep_session(&worker.id).unwrap();
    assert!(!f.core.chat.is_running(&worker.id));
    let told = team_changes(&f, &lead);

    let back = f
        .core
        .team
        .retry(&worker.id, None)
        .expect("the worker wakes");

    assert_eq!(back.id, worker.id);
    assert!(f.core.chat.is_running(&worker.id));
    assert_ne!(
        f.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Sleeping
    );
    assert_eq!(
        user_lines(&f, &worker.id),
        ["Write the docs.", "Continue the task where you stopped."]
    );
    assert_eq!(f.workers().len(), 1, "no other worker");
    assert!(team_changes(&f, &lead) > told);
}

// S-TEAM-11
#[test]
fn retry_none_queues_behind_a_running_turn() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write the docs.", false))
        .unwrap();
    let worker = f.worker(&lead, "w1");
    // the worker is at work: the line waits for the end of its turn, as every message does
    assert_eq!(
        f.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Working
    );
    let back = f.core.team.retry(&worker.id, None).unwrap();
    assert_eq!(back.id, worker.id);
    let waiting = f.core.chat.queued(&worker.id).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].text, "Continue the task where you stopped.");
    assert_eq!(user_lines(&f, &worker.id), ["Write the docs."]);
}

// S-TEAM-10
#[test]
fn retry_works_after_restart() {
    let mut f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(
            &lead.id,
            worker_args("Fix login", "Fix the login bug.", true),
        )
        .unwrap();
    let old = f.worker(&lead, "w1");
    f.restart();
    codex_agents(&f.core);
    // what the run before remembered is gone: the worker was cut off by the closing app, and so was its lead
    assert!(!f.core.chat.is_running(&lead.id));
    assert_eq!(
        f.core.sessions.get(&old.id).unwrap().state,
        SessionState::Sleeping
    );
    assert_eq!(f.notices(&old.id), ["notice.team_app_closed"]);

    // "Đổi sang Codex": the task is read from the worker's stored transcript
    let new = f
        .core
        .team
        .retry(&old.id, Some(AgentKind::Codex))
        .expect("a worker of the run before can be switched");
    assert_eq!(new.agent, AgentKind::Codex);
    assert_eq!(
        new.team,
        Some(TeamRole::Worker {
            lead_id: lead.id.clone()
        })
    );
    assert_eq!(new.title, format!("{}-w2", lead.creature), "a new number");
    assert_eq!(
        new.worktree.as_ref().unwrap().branch,
        format!("team/{}/2-fix-login", lead.creature),
        "the title lives on in the branch of the worker it replaces"
    );
    assert_eq!(user_lines(&f, &new.id), ["Fix the login bug."]);
    assert_eq!(
        f.core.sessions.get(&old.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!f.core.chat.is_running(&old.id));

    // "Chạy tiếp" on the worker that stayed: it wakes with no question to the limits and goes on
    let back = f.core.team.retry(&old.id, None).unwrap();
    assert_eq!(back.id, old.id);
    assert!(f.core.chat.is_running(&old.id));
    assert_eq!(
        user_lines(&f, &old.id),
        ["Fix the login bug.", "Continue the task where you stopped."]
    );
}

// S-TEAM-11
#[test]
fn retry_refuses_non_worker() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let lead = f.lead();
    let plain = f.create(false, AgentKind::Claude);
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write the docs.", false))
        .unwrap();
    // the control: a worker is retried, or a retry that refused everything would pass the rest of this test
    let docs = f.worker(&lead, "w1");
    f.core
        .team
        .retry(&docs.id, None)
        .expect("a team worker is retried");
    let before = f.core.sessions.list().unwrap();
    for id in [lead.id.as_str(), plain.id.as_str(), "no-such-session"] {
        for agent in [None, Some(AgentKind::Claude), Some(AgentKind::Codex)] {
            assert!(
                f.core.team.retry(id, agent).is_err(),
                "{id} {agent:?} is not a team worker"
            );
        }
    }
    // nothing was started, stopped or woken
    assert_eq!(f.core.sessions.list().unwrap(), before);
    assert!(f.core.chat.is_running(&lead.id) && f.core.chat.is_running(&plain.id));
    assert!(user_lines(&f, &lead.id).is_empty());
    // a worker whose lead was deleted is an ordinary session again
    f.core.chat.sleep(&lead.id).unwrap();
    f.core.sessions.delete(&lead.id, false).unwrap();
    assert!(f.core.sessions.get(&docs.id).unwrap().team.is_none());
    assert!(f.core.team.retry(&docs.id, None).is_err());
    assert!(f
        .core
        .team
        .retry(&docs.id, Some(AgentKind::Claude))
        .is_err());
}

// S-TEAM-11
#[test]
fn retry_refuses_while_paused() {
    let f = Fixture::new();
    f.skip_confirm();
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(
            &lead.id,
            worker_args("Fix login", "Fix the login bug.", true),
        )
        .unwrap();
    let worker = f.worker(&lead, "w1");
    fail(&f, &worker.id);
    f.finish_turn(&worker.id, 600, 600);
    assert!(f.core.team.view(&lead.id).unwrap().paused);
    let error = f
        .core
        .team
        .retry(&worker.id, Some(AgentKind::Codex))
        .unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "team paused: budget reached"),
        "{error:?}"
    );
    // refused before anything was touched: the failed worker is as it was, and nothing new exists
    assert_eq!(f.workers().len(), 1);
    assert!(f.core.chat.is_running(&worker.id));
    assert_eq!(
        f.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Error
    );
}

// S-TEAM-11
#[test]
fn retry_none_while_paused_keeps_worker_running() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    f.budget(1000);
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Mine", "Work.", false))
        .unwrap();
    let mine = f.worker(&lead, "w1");
    f.finish_turn(&mine.id, 600, 600);
    // the team pauses: the worker sleeps
    f.core.team.tick().unwrap();
    assert!(!f.core.chat.is_running(&mine.id));
    // the user's own "Chạy tiếp" is not the app's start: the pause leaves the worker running
    f.core.team.retry(&mine.id, None).unwrap();
    for _ in 0..3 {
        f.core.team.tick().unwrap();
    }
    assert!(
        f.core.chat.is_running(&mine.id),
        "the pause put to sleep a worker its user woke"
    );
    assert_eq!(f.notices(&lead.id), ["notice.team_budget_paused"]);
}

// S-TEAM-11
#[test]
fn retry_is_refused_when_a_limit_stops_the_new_worker() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core.team.set_tick_every(Duration::from_secs(3600));
    let (lead, other) = (f.lead(), f.lead());
    for lead in [&lead, &other] {
        f.core
            .team
            .create_worker(&lead.id, worker_args("Job", "Do it.", false))
            .unwrap();
    }
    let mine = f.worker(&lead, "w1");
    fail(&f, &mine.id);
    f.core.sleep_session(&mine.id).unwrap();
    // the other lead's worker holds the app's one place
    f.limits(4, 1);
    let error = f
        .core
        .team
        .retry(&mine.id, Some(AgentKind::Claude))
        .unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text.contains("the app already runs as many workers as it may")),
        "{error:?}"
    );
    // it is told now, not queued for later; nothing was created and the number it took is free again
    assert_eq!(f.workers().len(), 2);
    assert!(f.core.team.view(&lead.id).unwrap().queued.is_empty());
    f.limits(4, 8);
    let new = f
        .core
        .team
        .retry(&mine.id, Some(AgentKind::Claude))
        .unwrap();
    assert_eq!(new.title, format!("{}-w2", lead.creature));
}

// S-TEAM-11
#[test]
fn retry_never_gives_a_worker_bypass() {
    let f = Fixture::new();
    f.skip_confirm();
    f.core
        .settings
        .set(SettingsPatch {
            claude_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::Bypass,
            }),
            ..Default::default()
        })
        .unwrap();
    let lead = f.lead();
    assert_eq!(lead.permission_mode, PermissionMode::Bypass);
    f.take_args();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Edit", "Change it.", true))
        .unwrap();
    f.take_args();
    let old = f.worker(&lead, "w1");
    assert_eq!(old.permission_mode, PermissionMode::AcceptEdits);
    fail(&f, &old.id);
    // the same agent again is a plain replacement, under the same rules as the first worker
    let new = f.core.team.retry(&old.id, Some(AgentKind::Claude)).unwrap();
    assert_eq!(new.agent, AgentKind::Claude);
    assert_eq!(new.permission_mode, PermissionMode::AcceptEdits);
    let args = f.take_args();
    assert_eq!(arg_after(&args, "--permission-mode"), "acceptEdits");
    assert!(!args.iter().any(
        |a| a == "--allow-dangerously-skip-permissions" || a.to_lowercase().contains("bypass")
    ));
}

// S-TEAM-11
#[test]
fn sleep_works_on_errored_worker() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Broken", "Work.", false))
        .unwrap();
    let worker = f.worker(&lead, "w1");
    fail(&f, &worker.id);
    assert_eq!(
        f.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Error
    );
    // the CLI reported the error and is still there; "Bỏ qua" puts it to sleep like any session
    assert!(f.core.chat.is_running(&worker.id));
    let slept = f.core.sleep_session(&worker.id).unwrap();
    assert_eq!(slept.state, SessionState::Sleeping);
    assert_eq!(
        f.core.sessions.get(&worker.id).unwrap().state,
        SessionState::Sleeping
    );
    assert!(!f.core.chat.is_running(&worker.id));
    // asleep already: sleeping it again still succeeds
    assert_eq!(
        f.core.sleep_session(&worker.id).unwrap().state,
        SessionState::Sleeping
    );
}

// S-TEAM-9
#[test]
fn view_of_idle_lead_is_zeroed() {
    let f = Fixture::new();
    // a lead that never asked for anything: its tile still has a header
    let lead = f.lead();
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!(view.lead_id, lead.id);
    assert!(view.queued.is_empty() && view.spawn_requests.is_empty());
    assert_eq!(
        (view.running, view.per_session_limit, view.tokens_used),
        (0, 4, 0)
    );
    assert_eq!((view.token_budget, view.paused), (0, false));
    // and one that sleeps
    f.core.sleep_session(&lead.id).unwrap();
    assert_eq!(f.core.team.view(&lead.id).unwrap().running, 0);
    // the limit and the budget are the settings'
    f.limits(2, 8);
    f.budget(500);
    let view = f.core.team.view(&lead.id).unwrap();
    assert_eq!((view.per_session_limit, view.token_budget), (2, 500));
    // what is not a lead has no team view
    let plain = f.create(false, AgentKind::Claude);
    assert!(f.core.team.view(&plain.id).is_err());
}

// S-TEAM-11
#[test]
fn retry_keeps_a_read_only_worker_read_only() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Review", "Read the code.", false))
        .unwrap();
    let old = f.worker(&lead, "w1");
    assert_eq!(old.permission_mode, PermissionMode::Plan);
    fail(&f, &old.id);
    let new = f.core.team.retry(&old.id, Some(AgentKind::Claude)).unwrap();
    assert_eq!(new.permission_mode, PermissionMode::Plan);
    assert_eq!(
        new.worktree.as_ref().unwrap().branch,
        format!("team/{}/2-review", lead.creature)
    );
}

// S-TEAM-11
#[test]
fn a_second_click_on_a_worker_being_switched_is_refused() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(
            &lead.id,
            worker_args("Fix login", "Fix the login bug.", false),
        )
        .unwrap();
    let old = f.worker(&lead, "w1");
    fail(&f, &old.id);
    // the user clicks again in the gap before the first switch has started its worker
    let second = Arc::new(std::sync::Mutex::new(None));
    let (team, old_id, kept) = (Arc::downgrade(&f.core.team), old.id.clone(), second.clone());
    let clicked = AtomicBool::new(false);
    f.core.team.set_before_spawn(move || {
        if !clicked.swap(true, Ordering::SeqCst) {
            let reply = team
                .upgrade()
                .unwrap()
                .retry(&old_id, Some(AgentKind::Claude));
            *kept.lock().unwrap() = Some(reply);
        }
    });
    let new = f.core.team.retry(&old.id, Some(AgentKind::Claude)).unwrap();
    let second = second.lock().unwrap().take().expect("the second click");
    assert!(
        matches!(&second, Err(CoreError::Conflict(text)) if text == "this worker is already being retried"),
        "{second:?}"
    );
    assert_eq!(f.workers().len(), 2, "one replacement, not two");
    assert_eq!(new.title, format!("{}-w2", lead.creature));
    // the worker is free again when the call ends: the user may switch it once more
    f.core.team.set_before_spawn(|| {});
    assert!(f.core.team.retry(&old.id, Some(AgentKind::Claude)).is_ok());
    assert_eq!(f.workers().len(), 3);
}

// S-TEAM-10
#[test]
fn retry_refuses_while_the_app_closes() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    f.core
        .team
        .create_worker(&lead.id, worker_args("Docs", "Write the docs.", false))
        .unwrap();
    let worker = f.worker(&lead, "w1");
    f.core.sleep_session(&worker.id).unwrap();
    // the app closes: no agent starts and no session changes any more
    f.core.team.shutdown();
    for agent in [None, Some(AgentKind::Claude)] {
        let error = f.core.team.retry(&worker.id, agent).unwrap_err();
        assert!(
            matches!(&error, CoreError::Invalid(text) if text == "the app is closing"),
            "{error:?}"
        );
    }
    assert!(!f.core.chat.is_running(&worker.id));
    assert_eq!(f.workers().len(), 1);
}

// S-TEAM-11
#[test]
fn retry_switch_never_uses_continue_as_task() {
    let f = Fixture::new();
    f.skip_confirm();
    let lead = f.lead();
    // the Codex of this core cannot start: the worker is made, and its task never reaches it
    let args = CreateWorkerArgs {
        agent: AgentKind::Codex,
        ..worker_args("Docs", "Write the docs.", false)
    };
    assert!(f.core.team.create_worker(&lead.id, args).is_err());
    let worker = f.worker(&lead, "w1");
    assert!(user_lines(&f, &worker.id).is_empty());
    // "Chạy lại" once Codex starts: the line the worker is given is no task
    codex_agents(&f.core);
    f.core.team.retry(&worker.id, None).unwrap();
    assert_eq!(
        user_lines(&f, &worker.id),
        ["Continue the task where you stopped."]
    );
    // switching it must not hand that line to a new worker as its task: refused, and nothing is touched
    let error = f
        .core
        .team
        .retry(&worker.id, Some(AgentKind::Claude))
        .unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(text) if text == "this worker was never given a task"),
        "{error:?}"
    );
    assert!(f.core.chat.is_running(&worker.id));
    assert_eq!(f.workers().len(), 1);
}
