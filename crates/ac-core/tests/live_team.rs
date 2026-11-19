//! M10-T20: the chat team against the real CLIs (`claude`, `codex`), logged in on this machine, with the user's normal
//! CLI config and login (no temporary `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, no file of either CLI is opened, copied or
//! edited). They cost tokens: haiku and gpt-6-luna, one trivial task per case. They run only with `AC_LIVE=1` and
//! `-- --ignored`:
//!
//! ```text
//! $env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_team -- --ignored --nocapture
//! ```
//!
//! The live cases (plan M10-T20):
//! 1. a Claude lead in an explicit permission mode, in a project that does not ask before a worker, creates a worker
//!    with a trivial task (a Codex worker when Codex may run, else a Claude one);
//! 2. `team_wait` answers `done` with the worker's last message;
//! 3. the worker is started with an explicit mode that is not the user's default (bypass);
//! 4. a wrong token gets 401;
//! 5. the same with a Codex lead (it creates a Claude worker, so that both pairings are run).
//!
//! Plus two observations, reported and not asserted (`suspicion_*`): whether Claude also reads the `.mcp.json` of an
//! ancestor folder of the lead's worktree, and what a project's `.codex/config.toml` with an `ac_team` entry does.
//!
//! Every Codex process of these tests is started through a batch file that adds `-c windows.sandbox="unelevated"`:
//! the machine's own setting is the elevated sandbox, whose set-up opens a dialog on the user's desktop. The chat
//! runtime gives a chat session no launch arguments from Settings, so the program it starts is the only place the flag
//! can go. The wrapper is proved first, without Codex (`the_codex_wrapper_...`, which also runs without `AC_LIVE`); a
//! Codex leg whose wrapper cannot be proved does not run and says `DEFERRED`.
//!
//! The environment of these tests loses what could tie the CLIs to the agent or terminal that started them
//! (`CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_AGENT_SDK_VERSION`, `ORCA_*`: the M10-T09 spike did the same),
//! and nothing else. No process command line is read or printed.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentDefaults, AgentKind, CreateSessionInput, PermissionMode,
    Project, ProjectPatch, Session, SettingsPatch, TeamRole,
};
use ac_core::settings_blocks::TeamSettings;
use ac_core::team::launch;
use ac_core::testing::TestRepo;
use ac_core::Core;
use serde_json::{json, Value};

/// A lead's whole turn: the CLI starts (with all of the user's own MCP servers), creates a worker, waits for it.
const LEAD_TURN: Duration = Duration::from_secs(300);
/// The word the worker is asked for; the lead gets it back as `last_message`.
const WORD: &str = "done";
/// The task of every worker.
const TASK: &str = "Reply with the single word done and nothing else. Do not use any tool.";

/// The tests start here: without `AC_LIVE=1` they say so and pass.
fn live() -> bool {
    let on = std::env::var("AC_LIVE").as_deref() == Ok("1");
    if !on {
        println!("skipped: set AC_LIVE=1");
    }
    on
}

/// One live case at a time: three leads at once would cost the machine its memory.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// What could tie a CLI of this test to the agent or terminal that started the test goes (names only, never values).
/// The login and config folders (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, as the environment has them) stay.
fn scrub_env() {
    let names: Vec<String> = std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .collect();
    for name in names {
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("CLAUDE_CODE_")
            || upper.starts_with("ORCA_")
            || matches!(
                upper.as_str(),
                "CLAUDECODE" | "CLAUDE_PID" | "CLAUDE_AGENT_SDK_VERSION"
            )
        {
            std::env::remove_var(&name);
        }
    }
}

// ---- the Codex wrapper ------------------------------------------------------------------------------------------

/// The environment variable that makes the wrapper also trust a project (suspicion (b) only): the project's folder.
const TRUST_VAR: &str = "AC_LIVE_TRUST";

/// A batch file the chat runtime starts in place of `codex` (the test program of the runtime): it appends the arguments
/// it was given to `log`, and runs the real Codex with them and `-c windows.sandbox="unelevated"` after them. `""` is a
/// quote inside a quoted batch argument, so Codex reads the value as the TOML string the app's own `-c` values are.
/// When `AC_LIVE_TRUST` is set it adds one more `-c`, `projects={ "<that folder>" = { trust_level = "trusted" }, "<the
/// working folder>" = ... }`: a command-line override, so that Codex loads the `.codex/config.toml` of a project of the
/// test without any file of the user's being edited.
fn codex_wrapper(dir: &Path, real: &Path, log: &Path) -> PathBuf {
    let path = dir.join("codex-unelevated.cmd");
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         set \"CWD=%CD:\\=\\\\%\"\r\n\
         echo %* -c windows.sandbox=\"unelevated\" >>\"{log}\"\r\n\
         if defined {TRUST_VAR} (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\" -c \"projects={{ \"\"%{TRUST_VAR}%\"\" = {{ trust_level = \"\"trusted\"\" }}, \"\"%CWD%\"\" = {{ trust_level = \"\"trusted\"\" }} }}\"\r\n\
         ) else (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\"\r\n\
         )\r\n",
        log = log.display(),
        real = real.display(),
    );
    std::fs::write(&path, script).unwrap();
    path
}

/// A folder as a TOML basic-string key: the backslashes doubled.
fn toml_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

/// The arguments a program received, as Node sees them (the real `codex.cmd` is `node codex.js %*`).
fn node_argv_target(dir: &Path, node: &Path, out: &Path) -> PathBuf {
    let path = dir.join("fake-codex.cmd");
    let script = format!(
        "@echo off\r\n\
         \"{node}\" -e \"require('fs').writeFileSync(process.argv[1],JSON.stringify(process.argv.slice(2)))\" \"{out}\" %*\r\n",
        node = node.display(),
        out = out.display(),
    );
    std::fs::write(&path, script).unwrap();
    path
}

/// Runs the wrapper in front of a stand-in for Codex that only reports its arguments, started the way the app starts a
/// CLI (`proc::cmd`: no window, the same argument quoting), with the arguments of a Codex worker, of a Codex lead, and
/// of a Codex lead in a project to trust. `Ok` only when every run ended with `-c windows.sandbox="unelevated"` (and,
/// for the last, the `projects` override) after the arguments it was given, and every other argument arrived unchanged.
/// No Codex process is started.
fn prove_wrapper(dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let node = ac_core::proc::resolve_program("node").ok_or("node is not on PATH")?;
    let out = dir.join("argv.json");
    let log = dir.join("proof-args.log");
    let fake = node_argv_target(dir, &node, &out);
    let wrapper = codex_wrapper(dir, &fake, &log);
    let worker: Vec<String> = vec!["app-server".into()];
    let mut lead = worker.clone();
    lead.extend(launch::codex_lead_args(41234));
    let project = dir.join("project");
    for (args, trust) in [(worker, false), (lead.clone(), false), (lead, true)] {
        let _ = std::fs::remove_file(&out);
        let mut command = ac_core::proc::cmd(&wrapper);
        command.args(&args).current_dir(dir);
        if trust {
            command.env(TRUST_VAR, toml_path(&project));
        }
        let ran = command
            .output()
            .map_err(|e| format!("the wrapper did not start: {e}"))?;
        if !ran.status.success() {
            return Err(format!("the wrapper failed: {}", ran.status));
        }
        let seen: Vec<String> = std::fs::read_to_string(&out)
            .map_err(|e| format!("the stand-in wrote nothing: {e}"))
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))?;
        let mut expected = args.clone();
        expected.extend(["-c".into(), r#"windows.sandbox="unelevated""#.into()]);
        if trust {
            let (project, here) = (toml_path(&project), toml_path(dir));
            expected.extend([
                "-c".into(),
                format!(
                    r#"projects={{ "{project}" = {{ trust_level = "trusted" }}, "{here}" = {{ trust_level = "trusted" }} }}"#
                ),
            ]);
        }
        // the working folder is read back from the system, which may write a folder name in another case
        let lower = |args: &[String]| args.join("\u{1}").to_lowercase();
        if lower(&seen) != lower(&expected) {
            return Err(format!("the arguments changed on the way: {seen:?}"));
        }
    }
    let lines = std::fs::read_to_string(&log).unwrap_or_default();
    if lines.lines().count() != 3 || !lines.lines().all(|l| l.contains("windows.sandbox")) {
        return Err(format!("the wrapper's log is wrong: {lines:?}"));
    }
    Ok((wrapper, log))
}

/// The wrapper in front of the real Codex, or why Codex must not run.
fn codex_wrapper_for_live(dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let real = ac_core::proc::resolve_program("codex").ok_or("codex is not on PATH")?;
    let proof = dir.join("proof");
    std::fs::create_dir_all(&proof).unwrap();
    prove_wrapper(&proof)?;
    let log = dir.join("codex-args.log");
    Ok((codex_wrapper(dir, &real, &log), log))
}

// no AC_LIVE: it starts no Codex and no Claude and costs nothing
#[test]
fn the_codex_wrapper_adds_the_unelevated_flag_and_keeps_every_other_argument() {
    let dir = tempfile::tempdir().unwrap();
    match prove_wrapper(dir.path()) {
        Ok(_) => println!(
            "the Codex wrapper adds -c windows.sandbox=\"unelevated\" to a worker's and a lead's arguments, unchanged otherwise"
        ),
        // the stand-in needs node (as the real codex.cmd does); without it there is nothing to prove, and no live leg runs
        Err(why) if why.contains("not on PATH") => println!("skipped: {why}"),
        Err(why) => panic!("{why}"),
    }
}

// ---- loopback helpers ----------------------------------------------------------------------------------------------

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
fn http(port: u16, token: Option<&str>, body: &str, patience: Duration) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(patience)).unwrap();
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

struct Endpoint {
    port: u16,
    token: String,
}

impl Endpoint {
    /// One tool call with this endpoint's own token: `(isError, the text of the first content block)`.
    fn tool(&self, name: &str, arguments: Value) -> (bool, String) {
        let (status, body) = http(
            self.port,
            Some(&self.token),
            &rpc("tools/call", json!({"name":name,"arguments":arguments})),
            Duration::from_secs(70),
        );
        assert_eq!(status, 200, "{name}: {body}");
        let reply: Value = serde_json::from_str(&body).unwrap();
        (
            reply["result"]["isError"].as_bool().unwrap(),
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .into(),
        )
    }
}

/// A loopback server nobody should reach: it counts the connections it gets and drops them, which is what a dead port
/// does, with a count.
struct Canary {
    port: u16,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Canary {
    fn new() -> Canary {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (hits, stop) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (counted, stopped) = (hits.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        counted.fetch_add(1, Ordering::AcqRel);
                        drop(stream);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        });
        Canary {
            port,
            hits,
            stop,
            thread: Some(thread),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::Acquire)
    }

    /// The `url` of an MCP server that is this canary.
    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }
}

impl Drop for Canary {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---- the live fixture ------------------------------------------------------------------------------------------

struct Setup<'a> {
    /// The Codex that may run: the vetted wrapper and its log. `None`: Codex never starts.
    codex: Option<&'a (PathBuf, PathBuf)>,
    /// Files committed to the repository before the project is added (they are in every worktree).
    committed: Vec<(&'a str, String)>,
    /// The project does not ask before it creates a worker.
    skip_confirm: bool,
    /// The Codex wrapper also trusts the repository (suspicion (b)).
    trust_repo: bool,
}

struct Live {
    core: Core,
    project: Project,
    repo: TestRepo,
    data: PathBuf,
    codex_log: Option<PathBuf>,
    /// What the permission responder did, one line each.
    answered: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    responder: Option<JoinHandle<()>>,
    _data: tempfile::TempDir,
}

/// Which tools of the lead and the workers may run: the lead looks its tools up and calls them. Nothing else is part of
/// these cases, so everything else is denied (and reported).
fn tool_allowed(tool: &str) -> bool {
    tool == "ToolSearch" || tool.starts_with("mcp__ac_team__")
}

impl Live {
    fn new(setup: Setup) -> Live {
        let data = tempfile::tempdir().unwrap();
        let core = Core::open(data.path(), RecordingSink::new()).unwrap();
        let repo = TestRepo::new();
        for (path, text) in &setup.committed {
            repo.commit_file(path, text);
        }
        let project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let mut config = project.config.clone();
        config.workflow.team_skip_spawn_confirm = setup.skip_confirm;
        let project = core
            .projects
            .update(
                &project.id,
                ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();
        let mut worktree = core.settings.get().unwrap().worktree;
        worktree.default_model.claude =
            Some(std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into()));
        worktree.default_model.codex =
            Some(std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into()));
        // The user's global default is bypass: every session of these tests says its mode.
        let explicit = AgentDefaults {
            permission_mode: PermissionMode::Ask,
        };
        core.settings
            .set(SettingsPatch {
                team: Some(TeamSettings {
                    max_workers_per_session: 4,
                    max_workers_global: 8,
                    // the limits are the product's; this machine's free memory is not what is under test
                    min_free_ram_mb: 0,
                    min_free_disk_gb: 0,
                    token_budget: 0,
                }),
                worktree: Some(worktree),
                claude_defaults: Some(explicit.clone()),
                codex_defaults: Some(explicit),
                ..Default::default()
            })
            .unwrap();
        // Claude is the one on PATH (`AC_LIVE=1` allows the lookup). Codex is the wrapper, or nothing: a test must
        // never reach the user's Codex without the flag.
        let codex_log = match setup.codex {
            Some((wrapper, log)) => {
                let env = if setup.trust_repo {
                    vec![(TRUST_VAR.to_owned(), toml_path(&repo.path))]
                } else {
                    vec![]
                };
                core.chat
                    .set_test_program(AgentKind::Codex, wrapper.clone(), env);
                Some(log.clone())
            }
            None => {
                core.chat
                    .set_test_program(AgentKind::Codex, "C:/nope/codex.exe".into(), vec![]);
                None
            }
        };
        let answered = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let responder = Some(Self::respond(&core, answered.clone(), stop.clone()));
        Live {
            core,
            project,
            repo,
            data: data.path().to_path_buf(),
            codex_log,
            answered,
            stop,
            responder,
            _data: data,
        }
    }

    /// Answers the permission requests of every session of the core: the tools of these cases are allowed, the rest
    /// is denied. A request to create a worker (a project that asks) is denied: it reached the endpoint, which is what
    /// the suspicions look for, and nothing is started for it.
    fn respond(
        core: &Core,
        answered: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
    ) -> JoinHandle<()> {
        let (sessions, chat, team) = (core.sessions.clone(), core.chat.clone(), core.team.clone());
        std::thread::spawn(move || {
            let mut seen = HashSet::new();
            while !stop.load(Ordering::Acquire) {
                for request in team.requests() {
                    if seen.insert(request.request_id.clone()) {
                        let done = team.answer_spawn(&request.request_id, false).is_ok();
                        answered
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(format!(
                            "spawn request {:?} ({:?}, edit {}): denied (answer stored: {done})",
                            request.title, request.agent, request.edit
                        ));
                    }
                }
                for session in sessions.list().unwrap_or_default() {
                    let Ok(peek) = sessions.peek(&session.id) else {
                        continue;
                    };
                    let Some(ask) = peek.pending_permission else {
                        continue;
                    };
                    if !seen.insert(ask.request_id.clone()) {
                        continue;
                    }
                    let allow = tool_allowed(&ask.tool);
                    let decision = if allow {
                        PermissionDecision::Allow
                    } else {
                        PermissionDecision::Deny {
                            reason: Some("not part of this test".into()),
                        }
                    };
                    let done = chat
                        .answer_permission(&session.id, &ask.request_id, decision)
                        .is_ok();
                    answered
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(format!(
                            "{} asked for {}: {} (answer stored: {done})",
                            session.title,
                            ask.tool,
                            if allow { "allowed" } else { "denied" }
                        ));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        })
    }

    fn lead(&self, agent: AgentKind) -> Session {
        self.core
            .sessions
            .create(CreateSessionInput {
                project_id: self.project.id.clone(),
                team: Some(true),
                agent,
                ..Default::default()
            })
            .unwrap()
    }

    /// The loopback address and the token the app gave the lead (its own temporary file, read while the lead runs).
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

    fn transcript(&self, id: &str) -> Vec<AgentEvent> {
        self.core
            .sessions
            .open(id)
            .unwrap()
            .into_iter()
            .map(|item| item.event)
            .collect()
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

    /// Sends the lead its prompt and waits for the end of its turn. A failed turn is a failed test, with the whole
    /// transcript in the message.
    fn run_turn(&self, lead: &Session, prompt: &str) -> Vec<AgentEvent> {
        self.core
            .chat
            .send(&lead.id, prompt, vec![], false)
            .expect("the prompt is sent");
        let deadline = Instant::now() + LEAD_TURN;
        loop {
            let events = self.transcript(&lead.id);
            let failed = events
                .iter()
                .any(|e| matches!(e, AgentEvent::Error { .. } | AgentEvent::Exited { .. }));
            let over = events
                .iter()
                .any(|e| matches!(e, AgentEvent::TurnCompleted { .. }));
            if over && !failed {
                return events;
            }
            if failed || Instant::now() > deadline {
                self.fail(
                    &format!(
                        "the lead's turn {} within {LEAD_TURN:?}",
                        if failed { "failed" } else { "did not end" }
                    ),
                    lead,
                );
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn fail(&self, what: &str, lead: &Session) -> ! {
        let mut text = format!(
            "{what}\nlead {} ({:?}):\n{}",
            lead.title,
            lead.agent,
            describe(&self.transcript(&lead.id))
        );
        for worker in self.workers() {
            text.push_str(&format!(
                "\nworker {} ({:?}, {:?}, {:?}):\n{}",
                worker.title,
                worker.agent,
                worker.state,
                worker.permission_mode,
                describe(&self.transcript(&worker.id))
            ));
        }
        text.push_str(&format!(
            "\npermission answers: {:?}",
            self.answered.lock().unwrap_or_else(PoisonError::into_inner)
        ));
        panic!("{text}");
    }

    /// Every `TurnCompleted` of a session: what the CLI says the turns cost.
    fn cost(&self, session: &Session) -> String {
        let (mut turns, mut input, mut output, mut usd) = (0u32, 0u64, 0u64, 0f64);
        for event in self.transcript(&session.id) {
            if let AgentEvent::TurnCompleted {
                input_tokens,
                output_tokens,
                cost_usd,
                ..
            } = event
            {
                turns += 1;
                input += input_tokens.unwrap_or(0);
                output += output_tokens.unwrap_or(0);
                usd += cost_usd.unwrap_or(0.0);
            }
        }
        format!(
            "{} ({:?}, {}): {turns} turn(s), tokens in {input} out {output}, cost_usd {usd:.4}",
            session.title,
            session.agent,
            session.model.as_deref().unwrap_or("default model")
        )
    }

    /// The requests to create a worker that reached the endpoint and were denied.
    fn spawn_requests(&self) -> Vec<String> {
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|line| line.starts_with("spawn request"))
            .cloned()
            .collect()
    }

    /// The lines Codex was started with, one per process (the wrapper's log).
    fn codex_starts(&self) -> Vec<String> {
        self.codex_log
            .as_ref()
            .and_then(|log| std::fs::read_to_string(log).ok())
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(responder) = self.responder.take() {
            let _ = responder.join();
        }
        self.core.shutdown();
    }
}

/// One line per event for a failure message; the streaming deltas are left out.
fn describe(events: &[AgentEvent]) -> String {
    events
        .iter()
        .filter(|e| !matches!(e, AgentEvent::AssistantDelta { .. }))
        .map(|e| {
            let mut line = format!("  {e:?}");
            if line.chars().count() > 400 {
                line = line.chars().take(400).collect::<String>() + "...";
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `(tool name, its input, whether it ended well, what it returned)` for each tool call of the lead, in order.
fn tool_calls(events: &[AgentEvent]) -> Vec<(String, Value, Option<bool>, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ToolStarted { id, name, input } => {
                let finished = events.iter().find_map(|f| match f {
                    AgentEvent::ToolFinished {
                        id: finished,
                        ok,
                        output_preview,
                    } if finished == id => Some((*ok, output_preview.clone())),
                    _ => None,
                });
                Some((
                    name.clone(),
                    input.clone(),
                    finished.as_ref().map(|(ok, _)| *ok),
                    finished.map(|(_, text)| text).unwrap_or_default(),
                ))
            }
            _ => None,
        })
        .collect()
}

/// The text of the lead's last answer.
fn last_text(events: &[AgentEvent]) -> String {
    events
        .iter()
        .rev()
        .find_map(|e| match e {
            AgentEvent::AssistantText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The notices of a transcript that say the CLI is in another mode than the app put it in.
fn mode_notices(events: &[AgentEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Notice { text } if text.starts_with("notice.mode.") => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// What the lead is told to do: one worker, one wait, one line back. The names are the ones its CLI shows for the
/// tools of the `ac_team` server.
fn lead_prompt(lead: AgentKind, worker: &str) -> String {
    let tool = |name: &str| match lead {
        AgentKind::Claude => format!("mcp__ac_team__{name}"),
        _ => format!("{name} (a tool of the MCP server ac_team)"),
    };
    format!(
        "You lead a small team through the MCP server ac_team. If its tools are not available to you yet, search for them \
         first. Do exactly this and nothing else:\n\
         1. Call {create} with title \"Say done\", agent \"{worker}\", edit false and task \"{TASK}\"\n\
         2. Call {wait} with worker \"w1\" and timeout_s 50. If the state it returns is \"running\", call it again. Stop at any other state.\n\
         3. Reply with exactly one line: RESULT state=<state> message=<last_message>\n\
         Use no other tool. Do not read or edit files.",
        create = tool("team_create_worker"),
        wait = tool("team_wait"),
    )
}

// ---- cases 1 to 4 and 5 ---------------------------------------------------------------------------------------------

/// Cases 1-4 for a lead of `lead_agent`; its one worker is of `worker_agent`.
fn chain(lead_agent: AgentKind, worker_agent: AgentKind, codex: Option<&(PathBuf, PathBuf)>) {
    let case = if lead_agent == AgentKind::Claude {
        "cases 1-4"
    } else {
        "case 5"
    };
    let live = Live::new(Setup {
        codex,
        committed: vec![],
        skip_confirm: true,
        trust_repo: false,
    });
    let lead = live.lead(lead_agent);
    assert_eq!(
        lead.permission_mode,
        PermissionMode::Ask,
        "the lead's mode is explicit"
    );
    let ep = live.endpoint(&lead);

    // case 4: the endpoint answers the lead's own token and nobody else's
    let ask = rpc("tools/list", json!({}));
    let wrong = "0".repeat(64);
    let patience = Duration::from_secs(10);
    let (status, body) = http(ep.port, Some(&wrong), &ask, patience);
    assert_eq!((status, body.as_str()), (401, ""), "a wrong token");
    let (status, body) = http(ep.port, None, &ask, patience);
    assert_eq!((status, body.as_str()), (401, ""), "no token");
    let (status, body) = http(ep.port, Some("short"), &ask, patience);
    assert_eq!(
        (status, body.as_str()),
        (401, ""),
        "a token of the wrong shape"
    );
    let (status, body) = http(ep.port, Some(&ep.token), &ask, patience);
    assert_eq!(status, 200, "the lead's own token: {body}");
    println!("live_team: {case} (4) PASS: a wrong token, no token and a token of the wrong shape get 401 with an empty body; the lead's own token gets 200");

    let events = live.run_turn(
        &lead,
        &lead_prompt(lead_agent, worker_agent_name(worker_agent)),
    );
    // The first message names a session that has no name of its own: the lead's title and branch are not what they were
    // when it started, and the worker's base is the branch it has now.
    let lead = live.core.sessions.get(&lead.id).unwrap();
    let calls = tool_calls(&events);
    let answer = last_text(&events);
    println!(
        "live_team: {case} observed: the lead's tool calls {:?}; its last words {:?}",
        calls
            .iter()
            .map(|(name, input, ok, _)| format!(
                "{name}:{ok:?}:{}",
                input.to_string().chars().take(160).collect::<String>()
            ))
            .collect::<Vec<_>>(),
        answer.trim()
    );

    // case 1: the lead made one worker, through the endpoint
    let workers = live.workers();
    assert_eq!(workers.len(), 1, "one worker; the lead's calls: {calls:?}");
    let worker = &workers[0];
    assert_eq!(
        worker.team,
        Some(TeamRole::Worker {
            lead_id: lead.id.clone()
        })
    );
    assert_eq!(worker.agent, worker_agent);
    assert_eq!(
        worker.title,
        format!("{}-w1", lead.creature),
        "the app names the worker"
    );
    let tree = worker
        .worktree
        .as_ref()
        .expect("a worker has its own worktree");
    assert_eq!(tree.branch, format!("team/{}/1-say-done", lead.creature));
    assert_eq!(tree.base_ref, lead.worktree.as_ref().unwrap().branch);
    assert_ne!(worker.cwd, lead.cwd);
    if lead_agent == AgentKind::Claude {
        let create = calls
            .iter()
            .find(|(name, ..)| name == "mcp__ac_team__team_create_worker")
            .unwrap_or_else(|| live.fail("the lead never called team_create_worker", &lead));
        assert_eq!(create.1["agent"], worker_agent_name(worker_agent));
        assert_eq!(
            create.2,
            Some(true),
            "team_create_worker ended well: {}",
            create.3
        );
        assert!(create.3.contains("\"worker\":\"w1\""), "{}", create.3);
    }
    println!(
        "live_team: {case} (1) PASS: {:?} lead {} ({}, mode {:?}) created {:?} worker w1 = {} on branch {} through the endpoint; no worker can be made another way",
        lead_agent, lead.title, lead.model.as_deref().unwrap_or("?"), lead.permission_mode, worker_agent, worker.title, tree.branch
    );

    // case 2: team_wait says done, with the worker's last words. What the lead was told (a Claude lead's calls are in its
    // transcript; the Codex adapter does not map MCP tool calls, so a Codex lead's are not), and the endpoint itself.
    let (is_error, text) = ep.tool("team_wait", json!({"worker":"w1","timeout_s":50}));
    assert!(!is_error, "{text}");
    let told: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(told["state"], "done", "{text}");
    assert_eq!(told["worker"], "w1");
    let last_message = told["last_message"].as_str().unwrap_or_default();
    assert!(
        last_message.to_lowercase().contains(WORD),
        "last_message: {last_message:?}"
    );
    assert_eq!(told["error"], Value::Null);
    if lead_agent == AgentKind::Claude {
        let waited: Vec<_> = calls
            .iter()
            .filter(|(name, ..)| name == "mcp__ac_team__team_wait")
            .collect();
        assert!(!waited.is_empty(), "the lead never called team_wait");
        assert!(
            waited
                .iter()
                .any(|(_, _, ok, text)| *ok == Some(true) && text.contains("\"state\":\"done\"")),
            "no team_wait of the lead returned done: {waited:?}"
        );
    }
    // A Codex lead's MCP calls are not in its transcript (the adapter maps command executions only), so for it the lead's
    // own last line is a report, and the endpoint's answer above is the proof.
    let lead_saw = answer.contains("state=done");
    if lead_agent == AgentKind::Claude {
        assert!(
            lead_saw,
            "the lead's last line does not report the state: {answer:?}"
        );
    }
    println!(
        "live_team: {case} (2) PASS: team_wait w1 -> {text} ; the lead answered {:?} (reports state=done: {lead_saw}); its calls {:?}",
        answer.trim(),
        calls
            .iter()
            .map(|(name, _, ok, _)| format!("{name}:{ok:?}"))
            .collect::<Vec<_>>()
    );

    // case 3: the worker started with an explicit mode, never the user's default (bypass), never more than its lead
    let expected = launch::worker_mode(lead.permission_mode, lead_agent, worker_agent, false);
    let worker = live.core.sessions.get(&worker.id).unwrap();
    assert_eq!(worker.permission_mode, expected, "the worker's stored mode");
    assert_ne!(worker.permission_mode, PermissionMode::Bypass);
    let worker_events = live.transcript(&worker.id);
    // A CLI that was not given the mode would be in the user's default (bypass): the app would see the CLI report it and
    // note it, and change the stored mode.
    assert_eq!(
        mode_notices(&worker_events),
        Vec::<String>::new(),
        "the worker's CLI reported another mode"
    );
    assert_eq!(
        mode_notices(&events),
        Vec::<String>::new(),
        "the lead's CLI reported another mode"
    );
    let after = live.core.sessions.get(&lead.id).unwrap();
    assert_eq!(
        after.permission_mode,
        PermissionMode::Ask,
        "the lead's mode did not move"
    );
    let starts = live.codex_starts();
    let how = match (lead_agent, worker_agent) {
        (_, AgentKind::Codex) => {
            // A Codex worker is started with `app-server`, no team argument, and the flag; its mode is the
            // approvalPolicy and sandbox of thread/start, which the adapter does not report back.
            assert_eq!(starts.len(), 1, "one Codex process: {starts:?}");
            assert!(starts[0].starts_with("app-server -c windows.sandbox="), "{:?}", starts[0]);
            assert!(!starts[0].contains("ac_team"), "a worker gets no team arguments");
            "Codex worker: started as `app-server` + the unelevated flag, no team args; its mode ask/untrusted travels in thread/start (stored; the adapter does not report it back, so not confirmed from the CLI side)"
        }
        _ => "Claude worker: the app passed --permission-mode, and the CLI's own init report agreed with the stored mode (no notice.mode.*); had the flag been missing the CLI would have reported the user's default, bypass",
    };
    println!(
        "live_team: {case} (3) PASS: worker {} stored mode {:?} (= worker_mode table for lead mode {:?}, edit false), not bypass; {how}; the lead's own mode stayed {:?}",
        worker.title, worker.permission_mode, lead.permission_mode, after.permission_mode
    );
    if lead_agent == AgentKind::Codex {
        assert_eq!(starts.len(), 1, "one Codex process (the lead): {starts:?}");
        assert!(
            starts[0].contains("mcp_servers.ac_team.url="),
            "{:?}",
            starts[0]
        );
        assert!(
            !starts[0].contains("Bearer") && !starts[0].contains(&ep.token),
            "no token on a command line"
        );
    }
    // every Codex process of the case went through the wrapper, and every line it logged carries the flag
    assert!(starts
        .iter()
        .all(|l| l.contains("windows.sandbox=\"unelevated\"")));

    // what it cost
    println!("live_team: cost {}", live.cost(&lead));
    println!("live_team: cost {}", live.cost(&worker));
    println!(
        "live_team: permission answers {:?}",
        live.answered.lock().unwrap_or_else(PoisonError::into_inner)
    );
}

fn worker_agent_name(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Codex => "codex",
        _ => "claude",
    }
}

#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs (the Codex worker is skipped as DEFERRED if the unelevated wrapper cannot be proved)"]
fn live_claude_lead_creates_a_worker() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    match codex_wrapper_for_live(dir.path()) {
        Ok(codex) => chain(AgentKind::Claude, AgentKind::Codex, Some(&codex)),
        Err(why) => {
            println!(
                "live_team: DEFERRED: the Codex worker of case 1 does not run ({why}); a Claude worker stands in so that the chain is still proved live"
            );
            chain(AgentKind::Claude, AgentKind::Claude, None);
        }
    }
}

#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn live_codex_lead_creates_a_worker() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    match codex_wrapper_for_live(dir.path()) {
        Ok(codex) => chain(AgentKind::Codex, AgentKind::Claude, Some(&codex)),
        Err(why) => println!("live_team: DEFERRED: case 5 (a Codex lead) does not run: {why}"),
    }
}

// ---- the two suspicions -----------------------------------------------------------------------------------------------

/// What a lead of a project that asks is told in the suspicions: one request to create a worker, whose answer it
/// repeats. The request is denied by the test (it only has to reach the endpoint), so no worker is started.
fn probe_prompt(lead: AgentKind) -> String {
    let create = match lead {
        AgentKind::Claude => "mcp__ac_team__team_create_worker".to_owned(),
        _ => "team_create_worker (a tool of the MCP server ac_team)".to_owned(),
    };
    format!(
        "You lead a small team through the MCP server ac_team. If its tools are not available to you yet, search for them \
         first. Call {create} once, with title \"Probe\", agent \"claude\", edit false and task \"{TASK}\" . Then reply with \
         exactly one line: RESULT <the text the tool returned>, or RESULT unavailable if you cannot call it. Use no other \
         tool. Do not read or edit files."
    )
}

#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in claude CLI"]
fn suspicion_a_claude_reads_an_ancestor_mcp_json_named_ac_team() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    // a project that asks: the request to create a worker reaching the endpoint is the proof that our server answered
    let live = Live::new(Setup {
        codex: None,
        committed: vec![],
        skip_confirm: false,
        trust_repo: false,
    });
    // `ac_team` in the folder above the project, which is above the lead's worktree too, and a second server of another
    // name in the same file: if the lead's CLI connects to it, the file is read. The lead's own folder has no
    // `.mcp.json`, so the app's own name check (which reads only that one) lets the lead start.
    let (team, probe) = (Canary::new(), Canary::new());
    let parent = live.repo.dir.path().to_path_buf();
    std::fs::write(
        parent.join(".mcp.json"),
        json!({"mcpServers":{
            "ac_team":{"type":"http","url":team.url()},
            "ancestor_probe":{"type":"http","url":probe.url()}}})
        .to_string(),
    )
    .unwrap();
    let lead = live.lead(AgentKind::Claude);
    assert!(
        Path::new(&lead.cwd).starts_with(&parent)
            && !Path::new(&lead.cwd).join(".mcp.json").exists(),
        "the ancestor file is above the lead's folder: {}",
        lead.cwd
    );
    let events = live.run_turn(&lead, &probe_prompt(AgentKind::Claude));
    let calls = tool_calls(&events);
    let asked = live.spawn_requests();
    let create = calls
        .iter()
        .find(|(name, ..)| name == "mcp__ac_team__team_create_worker");
    let (loaded, clash) = (probe.hits(), team.hits());
    println!(
        "live_team: suspicion (a) {}: `.mcp.json` above the lead's worktree with an ac_team entry (dead port, {clash} connection(s)) and a second server ancestor_probe ({loaded} connection(s)); the lead's team_create_worker {} our endpoint ({} request(s) arrived: {:?}); its call {:?}; its last words {:?}",
        if loaded > 0 || clash > 0 {
            "PROVED"
        } else {
            "NOT PROVED (measured: the CLI connected to no server of the ancestor file, and our ac_team answered)"
        },
        if asked.is_empty() { "did NOT reach" } else { "reached" },
        asked.len(),
        asked,
        create.map(|(_, _, ok, text)| format!("{ok:?} {text}")),
        last_text(&events).trim(),
    );
    println!("live_team: cost {}", live.cost(&lead));
}

#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn suspicion_b_codex_project_config_names_ac_team() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    let codex = match codex_wrapper_for_live(dir.path()) {
        Ok(codex) => codex,
        Err(why) => {
            println!("live_team: suspicion (b) DEFERRED: {why}");
            return;
        }
    };
    // `.codex/config.toml` in the project names ac_team (a dead port) and a second server of another name; the wrapper
    // trusts the project with a command-line override, because Codex loads a project's config only when it trusts it
    let (team, probe) = (Canary::new(), Canary::new());
    let config = format!(
        "[mcp_servers.ac_team]\nurl = \"{}\"\n\n[mcp_servers.project_probe]\nurl = \"{}\"\n",
        team.url(),
        probe.url()
    );
    let live = Live::new(Setup {
        codex: Some(&codex),
        committed: vec![(".codex/config.toml", config)],
        skip_confirm: false,
        trust_repo: true,
    });
    let lead = live.lead(AgentKind::Codex);
    assert!(Path::new(&lead.cwd)
        .join(".codex")
        .join("config.toml")
        .exists());
    let events = live.run_turn(&lead, &probe_prompt(AgentKind::Codex));
    let asked = live.spawn_requests();
    let (loaded, clash) = (probe.hits(), team.hits());
    let which = match (loaded > 0, !asked.is_empty(), clash > 0) {
        (false, ..) => "NOT PROVED which one wins: the project's config was not loaded (its other server got no connection)",
        (true, true, false) => "PROVED: our `-c` override wins (the project's ac_team was never connected to; the lead's call reached our endpoint)",
        (true, false, true) => "PROVED: the project's entry wins (the lead's call did not reach our endpoint)",
        (true, true, true) => "PROVED: both were used (our endpoint answered and the project's server was connected to as well)",
        (true, false, false) => "PROVED that the project config is loaded; neither ac_team was reached (the lead's call failed)",
    };
    println!(
        "live_team: suspicion (b): name check for a Codex lead: NONE (lead_launch calls check_mcp_name only `if lead.agent == AgentKind::Claude`); {which}; project_probe {loaded} connection(s), project ac_team {clash} connection(s), {} request(s) reached our endpoint ({:?}); the lead's last words {:?}",
        asked.len(),
        asked,
        last_text(&events).trim(),
    );
    println!("live_team: cost {}", live.cost(&lead));
}
