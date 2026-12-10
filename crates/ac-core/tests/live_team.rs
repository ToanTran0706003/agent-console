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

use std::collections::{HashMap, HashSet};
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
    AddMode, AddProjectInput, AgentDefaults, AgentKind, CreateSessionInput, PendingPermission,
    PermissionMode, Project, ProjectPatch, Session, SessionMode, SessionState, SettingsPatch,
    TeamRole,
};
use ac_core::pty::{PtyHooks, PtyManager, PtySpec};
use ac_core::sessions::terminal::TeamTerminalTiming;
use ac_core::settings_blocks::TeamSettings;
use ac_core::team::launch;
use ac_core::testing::TestRepo;
use ac_core::Core;
use serde_json::{json, Value};

/// A lead's whole turn: the CLI starts (with all of the user's own MCP servers), creates a worker, waits for it.
const LEAD_TURN: Duration = Duration::from_secs(300);
/// The word the worker is asked for; the lead gets it back as `summary`.
const WORD: &str = "done";
/// The task of every worker.
const TASK: &str = "Reply with the single word done and nothing else. Do not use any tool.";

/// A longer task for the same chore (about 460 characters in all): the sentences before the instruction ask for nothing.
const LONG_TASK: &str = "Background for this task, which asks for nothing more than its last sentence: the team keeps a short list of small chores, each of them finished within seconds, so that the lead can see at once whether a worker takes a task and answers it. This chore belongs to that list and has no other purpose, no file is involved, and no tool is needed, so there is nothing to read, to write or to run. Reply with the single word done and nothing else. Do not use any tool.";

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

/// The `-c` settings, besides the unelevated sandbox, that the wrapper passes so that no start-up modal takes the app's
/// paste for its answer: Codex does not offer to update itself (run B3: the fallback's Enter was "Update now", which ran
/// `npm install -g @openai/codex` on the machine, 0.166.0 -> 0.171.0), and its hooks review panel (0.171.0, run B4: one of
/// the user's plugin hooks is not trusted yet, the panel opens before any state OSC and swallowed the task) stays shut.
const QUIET_FLAGS: [&str; 3] = [
    "check_for_update_on_startup=false",
    "features.in_app_updates=false",
    "features.hooks=false",
];

/// A batch file the chat runtime starts in place of `codex` (the test program of the runtime): it appends the arguments
/// it was given to `log`, and runs the real Codex with them and `-c windows.sandbox="unelevated"` after them. `""` is a
/// quote inside a quoted batch argument, so Codex reads the value as the TOML string the app's own `-c` values are.
/// When `AC_LIVE_TRUST` is set it adds one more `-c`, `projects={ "<that folder>" = { trust_level = "trusted" }, "<the
/// working folder>" = ... }`: a command-line override, so that Codex loads the `.codex/config.toml` of a project of the
/// test without any file of the user's being edited.
fn codex_wrapper(dir: &Path, real: &Path, log: &Path, model: Option<&str>) -> PathBuf {
    let path = dir.join("codex-unelevated.cmd");
    // M10-T27: a terminal Codex has no way to be given a model by the app, so the wrapper may also pin one (`-c model=...`).
    let (log_model, run_model) = match model {
        Some(m) => (
            format!(" -c model=\"{m}\""),
            format!(" -c \"model=\"\"{m}\"\"\""),
        ),
        None => (String::new(), String::new()),
    };
    // M10-T27: a test must never update the user's CLI or answer a modal of the user's: see QUIET_FLAGS.
    let update: String = QUIET_FLAGS
        .iter()
        .map(|flag| format!(" -c {flag}"))
        .collect();
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         set \"CWD=%CD:\\=\\\\%\"\r\n\
         echo %* -c windows.sandbox=\"unelevated\"{update}{log_model} >>\"{log}\"\r\n\
         if defined {TRUST_VAR} (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\"{update}{run_model} -c \"projects={{ \"\"%{TRUST_VAR}%\"\" = {{ trust_level = \"\"trusted\"\" }}, \"\"%CWD%\"\" = {{ trust_level = \"\"trusted\"\" }} }}\"\r\n\
         ) else (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\"{update}{run_model}\r\n\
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
fn prove_wrapper(dir: &Path, model: Option<&str>) -> Result<(PathBuf, PathBuf), String> {
    let node = ac_core::proc::resolve_program("node").ok_or("node is not on PATH")?;
    let out = dir.join("argv.json");
    let log = dir.join("proof-args.log");
    let fake = node_argv_target(dir, &node, &out);
    let wrapper = codex_wrapper(dir, &fake, &log, model);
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
        for flag in QUIET_FLAGS {
            expected.extend(["-c".into(), flag.into()]);
        }
        if let Some(model) = model {
            expected.extend(["-c".into(), format!(r#"model="{model}""#)]);
        }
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
    prove_wrapper(&proof, None)?;
    let log = dir.join("codex-args.log");
    Ok((codex_wrapper(dir, &real, &log, None), log))
}

// no AC_LIVE: it starts no Codex and no Claude and costs nothing
#[test]
fn the_codex_wrapper_adds_the_unelevated_flag_and_keeps_every_other_argument() {
    let dir = tempfile::tempdir().unwrap();
    match prove_wrapper(dir.path(), None) {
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
        rows(self, id).into_iter().map(|item| item.event).collect()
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
         3. Reply with exactly one line: RESULT state=<state> message=<summary>\n\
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
    let summary = told["summary"].as_str().unwrap_or_default();
    assert!(
        summary.to_lowercase().contains(WORD),
        "summary: {summary:?}"
    );
    assert_ne!(told["turn_ok"], false);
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

// ==================================================================================================================
// M10-T27: the terminal team. The same project, the same endpoint, but the lead and its workers are the CLIs' own
// terminal screens in a ConPTY (`SessionMode::Terminal`), driven by the hooks (Claude) and `OSC 7501` + `notify` (Codex).
//
// What the user does in the app is done by the test, and said so in the timeline it prints: it confirms the trust
// dialog of a new folder (Enter) and answers the permission cards of a Claude worker (`Core::answer_permission`, the
// path of the UI's Allow and Deny). It gives the lead its prompt by pasting it into the lead's terminal, as a user would.
// Everything a CLI writes into the user's own folders (its trust list) is the CLI's own bookkeeping for the temporary
// folder of the run; no file of either CLI is edited by the test.
//
//  case 1  a Claude terminal lead (haiku, `--permission-mode manual`) creates a Claude terminal worker through the endpoint
//  case 2  the worker's hooks arrive (SessionStart, UserPromptSubmit, Stop) and its state moves accordingly
//  case 3  Allow from the app lets a file be created, Deny does not
//  case 4  a Codex terminal worker reports OSC done, and `notify` delivers its last message (team_wait: done + that message)
//  checks  (a) Codex's 20 s fallback Enter vs its trust prompt, (b) ancestor `.mcp.json` vs a terminal lead,
//          (c) other keys of a project's `ac_team` entry for a Codex lead, (d) the `notify` POSTs, (e) Codex's ready rule
//
// Codex starts through the wrapper only: it is the program of the app's own `codex_path` setting, and its proof is run
// through the same ConPTY path first (`prove_wrapper_in_pty`); a leg that cannot be proved says DEFERRED and does not run.
// ==================================================================================================================

/// Escape sequences gone, a cursor move right or down read as a blank or a line break: what a terminal shows, as text.
fn plain(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // CSI: up to its final byte
                Some('[') => {
                    let mut last = ' ';
                    for d in chars.by_ref() {
                        if ('@'..='~').contains(&d) {
                            last = d;
                            break;
                        }
                    }
                    match last {
                        'C' | 'G' => out.push(' '),
                        'B' | 'E' | 'H' | 'f' | 'd' => out.push('\n'),
                        _ => {}
                    }
                }
                // OSC: up to BEL or ST
                Some(']') => {
                    while let Some(d) = chars.next() {
                        if d == '\u{7}' {
                            break;
                        }
                        if d == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                // DCS, SOS, PM, APC: up to ST
                Some('P' | 'X' | '^' | '_') => {
                    while let Some(d) = chars.next() {
                        if d == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                // charset selection and the like: one more byte
                Some('(' | ')' | '*' | '+' | '#' | '%') => {
                    chars.next();
                }
                _ => {}
            },
            '\n' => out.push('\n'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// The last `lines` non-blank lines of a terminal's text, for a message a person reads: any line with an `@` (an
/// account name or an address) is dropped and the user's folder name in a path is replaced.
fn excerpt(raw: &str, lines: usize) -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let text = plain(raw);
    let mut kept: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains('@'))
        .map(|line| {
            let line = if user.is_empty() {
                line.to_owned()
            } else {
                line.replace(&user, "<user>")
            };
            line.chars().take(150).collect::<String>()
        })
        .collect();
    let from = kept.len().saturating_sub(lines);
    kept.drain(..from);
    kept.join(" | ")
}

/// The payloads of the `OSC 7501` strings (`state=idle:app=codex`) that were completed in `raw` since `at`; `at` moves
/// past the strings read, and stays at the start of one that is not closed yet.
fn take_osc7501(raw: &str, at: &mut usize) -> Vec<String> {
    const OPEN: &str = "\u{1b}]7501;";
    let mut found = vec![];
    while let Some(i) = raw[*at..].find(OPEN) {
        let start = *at + i + OPEN.len();
        let rest = &raw[start..];
        let Some(end) = rest.find(['\u{7}', '\u{1b}']) else {
            *at += i;
            return found;
        };
        // an ST is ESC and a backslash: wait for the backslash
        if rest.as_bytes()[end] == 0x1b && rest.len() < end + 2 {
            *at += i;
            return found;
        }
        found.push(rest[..end].to_owned());
        *at = start + end + 1;
    }
    found
}

/// One terminal session's output as the test watches it.
struct Screen {
    title: String,
    agent: AgentKind,
    born: Instant,
    first: Option<Instant>,
    last: Instant,
    raw: String,
    scanned: usize,
    /// Every `OSC 7501` payload, when it was completed.
    osc: Vec<(Instant, String)>,
    /// Where in `raw` the last answered dialog ended.
    answered_to: usize,
    /// When the test pressed Enter on a dialog of the CLI.
    answers: Vec<(Instant, &'static str)>,
    /// Text to look for: when it first showed on the screen.
    needles: Vec<(&'static str, Option<Instant>)>,
}

impl Screen {
    fn feed(&mut self, data: &str) {
        let now = Instant::now();
        self.first.get_or_insert(now);
        self.last = now;
        if self.raw.len() < 4_000_000 {
            self.raw.push_str(data);
        }
        for payload in take_osc7501(&self.raw, &mut self.scanned) {
            self.osc.push((now, payload));
        }
    }

    /// The first time the output held `needle` (read every 100 ms by the watcher).
    fn seen(&self, needle: &str) -> Option<Instant> {
        self.needles
            .iter()
            .find(|(n, _)| *n == needle)
            .and_then(|(_, at)| *at)
    }
}

/// What the test did and what it saw, in order, with the seconds since the test began.
#[derive(Clone)]
struct Timeline {
    t0: Instant,
    marks: Arc<Mutex<Vec<(Instant, String)>>>,
}

impl Timeline {
    fn mark(&self, what: impl Into<String>) {
        let what = what.into();
        let now = Instant::now();
        println!(
            "live_team: [t+{:>6.1}s] {what}",
            now.duration_since(self.t0).as_secs_f64()
        );
        self.marks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((now, what));
    }

    fn secs(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.t0).as_secs_f64()
    }
}

/// Watches every terminal session of a core: attaches to its PTY output, confirms the trust dialog of the Claude CLI,
/// and writes down every change of a session's state.
struct Screens {
    map: Arc<Mutex<HashMap<String, Arc<Mutex<Screen>>>>>,
    states: Arc<Mutex<Vec<(Instant, String, SessionState)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What the watcher answers for the user.
#[derive(Clone, Copy)]
struct Answers {
    /// Claude's "do you trust this folder" (Enter).
    trust: bool,
    /// Claude's "a new MCP server was found in .mcp.json" (Enter).
    mcp: bool,
}

impl Screens {
    fn start(core: &Core, answers: Answers, line: Timeline, needles: Vec<&'static str>) -> Screens {
        let (sessions, pty, team) = (core.sessions.clone(), core.pty.clone(), core.team.clone());
        let map: Arc<Mutex<HashMap<String, Arc<Mutex<Screen>>>>> = Arc::default();
        let states: Arc<Mutex<Vec<(Instant, String, SessionState)>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (m, s, stopped) = (map.clone(), states.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let mut last_state: HashMap<String, SessionState> = HashMap::new();
            let mut ready: HashSet<String> = HashSet::new();
            while !stopped.load(Ordering::Acquire) {
                for session in sessions.list().unwrap_or_default() {
                    if last_state.get(&session.id) != Some(&session.state) {
                        last_state.insert(session.id.clone(), session.state);
                        s.lock().unwrap_or_else(PoisonError::into_inner).push((
                            Instant::now(),
                            session.title.clone(),
                            session.state,
                        ));
                    }
                    let known = m
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .contains_key(&session.id);
                    if session.mode == SessionMode::Terminal && !known && pty.is_alive(&session.id)
                    {
                        let screen = Arc::new(Mutex::new(Screen {
                            title: session.title.clone(),
                            agent: session.agent,
                            born: Instant::now(),
                            first: None,
                            last: Instant::now(),
                            raw: String::new(),
                            scanned: 0,
                            osc: vec![],
                            answered_to: 0,
                            answers: vec![],
                            needles: needles.iter().map(|n| (*n, None)).collect(),
                        }));
                        let feed = screen.clone();
                        if pty
                            .watch(
                                &session.id,
                                ac_core::pty::steady(Box::new(move |data| {
                                    feed.lock()
                                        .unwrap_or_else(PoisonError::into_inner)
                                        .feed(&data)
                                })),
                                Box::new(|| {}),
                            )
                            .is_ok()
                        {
                            m.lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .insert(session.id.clone(), screen);
                            line.mark(format!(
                                "{} ({:?} terminal) started: its output is watched",
                                session.title, session.agent
                            ));
                        }
                    }
                    if !ready.contains(&session.id)
                        && ac_core::team::hooks::is_ready(&team, &session.id)
                    {
                        ready.insert(session.id.clone());
                        line.mark(format!(
                            "{}: SessionStart hook seen by the app",
                            session.title
                        ));
                    }
                }
                let screens: Vec<(String, Arc<Mutex<Screen>>)> = m
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .map(|(id, screen)| (id.clone(), screen.clone()))
                    .collect();
                for (id, screen) in screens {
                    let mut sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
                    let text = plain(&sc.raw).to_lowercase();
                    let now = Instant::now();
                    for (needle, at) in sc.needles.iter_mut() {
                        if at.is_none() && text.contains(&needle.to_lowercase()) {
                            *at = Some(now);
                        }
                    }
                    if sc.agent != AgentKind::Claude
                        || sc.last.elapsed() < Duration::from_millis(400)
                    {
                        continue;
                    }
                    let fresh = plain(&sc.raw[sc.answered_to..]).to_lowercase();
                    let trust = fresh.contains("quick safety check")
                        && fresh.contains("yes, i trust this folder")
                        && !fresh.contains("didn't start");
                    // 2.1.329 asks as a list ("2 new MCP servers found in this project", every server ticked, the cursor on the
                    // first and an "Enable selected" row at the end) or, for one server, with three numbered answers
                    let mcp_list = fresh.contains("new mcp servers found")
                        && fresh.contains("enable selected");
                    let mcp = mcp_list
                        || (fresh.contains("mcp server")
                            && (fresh.contains("approve")
                                || fresh.contains("use this and all")
                                || fresh.contains(".mcp.json")));
                    let asked_before = |what: &str| sc.answers.iter().any(|(_, w)| *w == what);
                    let which = if answers.trust && trust && !asked_before("trust dialog") {
                        Some("trust dialog")
                    } else if answers.mcp && mcp && sc.answers.len() < 4 {
                        Some("MCP-server dialog")
                    } else {
                        None
                    };
                    if let Some(which) = which {
                        // Claude Code 2.1.329 puts the cursor on "No, exit" (an Enter alone ends the CLI): the user moves
                        // down to "Yes, I trust this folder" and confirms. The other dialog's first option is the
                        // answer wanted.
                        let keys: &[&str] = if which == "trust dialog" {
                            &["\x1b[B", "\r"]
                        } else if mcp_list {
                            // every server stays ticked (the user enables what the project asks for): down to the
                            // "Enable selected" row, one row per server and one more, and Enter
                            &["\x1b[B", "\x1b[B", "\r"]
                        } else {
                            &["\r"]
                        };
                        let mut sent = true;
                        for (i, key) in keys.iter().enumerate() {
                            if i > 0 {
                                std::thread::sleep(Duration::from_millis(300));
                            }
                            sent &= pty.write(&id, key).is_ok();
                        }
                        if sent {
                            sc.answers.push((now, which));
                            sc.answered_to = sc.raw.len();
                            line.mark(format!(
                                "{}: the Claude CLI shows its {which}: the test moves to \"Yes\" and presses Enter, as the user would",
                                sc.title
                            ));
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        Screens {
            map,
            states,
            stop,
            thread: Some(thread),
        }
    }

    fn screen(&self, id: &str) -> Option<Arc<Mutex<Screen>>> {
        self.map
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// The states one session went through, with the seconds since `t0`.
    fn states_of(&self, title: &str, t0: Instant) -> Vec<(f64, SessionState)> {
        self.states
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, t, _)| t == title)
            .map(|(at, _, state)| (at.saturating_duration_since(t0).as_secs_f64(), *state))
            .collect()
    }
}

impl Drop for Screens {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---- a recording proxy for the `notify` POSTs (check d) ---------------------------------------------------------

/// One request that reached the proxy: nothing of it is kept but its shape.
struct Post {
    at: Instant,
    path: String,
    header_names: Vec<String>,
    body_keys: Vec<String>,
    kind: Option<String>,
    body_len: usize,
    answered: u16,
    /// What a Codex `notify` payload says about itself, as facts: ids (compared between POSTs, never printed), the
    /// client's name, how many input messages and whether one is the task, how long the last message is and what it is
    /// (the trivial word, a JSON object with these keys, or other text). No message text is kept.
    notify: Option<NotifyFacts>,
}

#[derive(Clone)]
struct NotifyFacts {
    thread: Option<String>,
    turn: Option<String>,
    cwd: Option<String>,
    client: Option<String>,
    input_count: Option<usize>,
    input_has_task: bool,
    input_equals_task: bool,
    input_chars: Option<usize>,
    last_len: Option<usize>,
    last_object_keys: Option<Vec<String>>,
    last_is_word: bool,
}

fn notify_facts(json: &Value) -> NotifyFacts {
    let text = |key: &str| json[key].as_str().map(str::to_owned);
    let last = json["last-assistant-message"].as_str();
    NotifyFacts {
        thread: text("thread-id"),
        turn: text("turn-id"),
        cwd: text("cwd"),
        client: text("client"),
        input_count: json["input-messages"].as_array().map(Vec::len),
        input_has_task: json["input-messages"].as_array().is_some_and(|all| {
            all.iter()
                .any(|m| m.as_str().is_some_and(|m| m.contains(TASK)))
        }),
        input_equals_task: json["input-messages"]
            .as_array()
            .is_some_and(|all| all.len() == 1 && all[0].as_str().is_some_and(|m| m.trim() == TASK)),
        input_chars: json["input-messages"].as_array().map(|all| {
            all.iter()
                .filter_map(Value::as_str)
                .map(|m| m.chars().count())
                .sum()
        }),
        last_len: last.map(|m| m.chars().count()),
        last_object_keys: last
            .and_then(|m| serde_json::from_str::<Value>(m).ok())
            .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect())),
        last_is_word: last.is_some_and(|m| m.trim().eq_ignore_ascii_case(WORD)),
    }
}

/// A forwarding HTTP proxy on loopback. The Codex of a worker is given `http_proxy` (the app's launch settings for
/// Codex: environment variables) and so is the `curl` its `notify` starts; the proxy forwards each request to the
/// endpoint unchanged and keeps what each looked like: the path (with the session id), the names of the headers (never
/// their values: one holds the token), the keys and `type` of the JSON. A message text is never kept.
struct Tee {
    port: u16,
    posts: Arc<Mutex<Vec<Post>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn relay(mut client: TcpStream, posts: &Mutex<Vec<Post>>) -> std::io::Result<()> {
    client.set_nonblocking(false)?;
    client.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = client.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = find_bytes(&buf, b"\r\n\r\n") {
            break i + 4;
        }
    };
    let arrived = Instant::now();
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default().to_owned();
    let mut parts = request_line.split(' ');
    let (method, target, version) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or("HTTP/1.1"),
    );
    let Some(rest) = target.strip_prefix("http://") else {
        client.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return Ok(());
    };
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h.to_owned(), format!("/{p}")))
        .unwrap_or((rest.to_owned(), "/".into()));
    let (mut content_length, mut names, mut forwarded) = (0usize, vec![], String::new());
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            if name == "content-length" {
                content_length = value.trim().parse().unwrap_or(0);
            }
            names.push(name.clone());
            if name != "proxy-connection" && name != "connection" {
                forwarded.push_str(line);
                forwarded.push_str("\r\n");
            }
        }
    }
    while buf.len() < head_end + content_length {
        let n = client.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = buf[head_end..].to_vec();
    let json: Option<Value> = serde_json::from_slice(&body).ok();
    let mut up = TcpStream::connect(&host)?;
    up.set_read_timeout(Some(Duration::from_secs(10)))?;
    up.write_all(
        format!("{method} {path} {version}\r\n{forwarded}Connection: close\r\n\r\n").as_bytes(),
    )?;
    up.write_all(&body)?;
    let mut reply = Vec::new();
    let _ = up.read_to_end(&mut reply);
    let status = String::from_utf8_lossy(&reply)
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let notify = json
        .as_ref()
        .filter(|_| path.starts_with("/notify/"))
        .map(notify_facts);
    posts
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Post {
            at: arrived,
            path,
            header_names: names,
            body_keys: json
                .as_ref()
                .and_then(|j| j.as_object())
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default(),
            kind: json
                .as_ref()
                .and_then(|j| j["type"].as_str())
                .map(str::to_owned),
            body_len: body.len(),
            answered: status,
            notify,
        });
    client.write_all(&reply)?;
    Ok(())
}

impl Tee {
    fn start() -> Tee {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let posts: Arc<Mutex<Vec<Post>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (kept, stopped) = (posts.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let posts = kept.clone();
                        std::thread::spawn(move || {
                            let _ = relay(stream, &posts);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        Tee {
            port,
            posts,
            stop,
            thread: Some(thread),
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for Tee {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---- the Codex wrapper, proved through the ConPTY --------------------------------------------------------------------

/// The proof of `prove_wrapper`, again through the way the terminal runtime starts a program: a ConPTY (portable-pty,
/// no batch-file handling of its own), with the arguments of a real Codex terminal worker (`-a`, `-s`, the `notify`
/// array whose quotes and backslashes are the hard part). A stand-in for Codex writes the arguments it received; they
/// must be the given ones followed by the wrapper's flags. No Codex process is started.
fn prove_wrapper_in_pty(dir: &Path, wrapper: &Path, model: Option<&str>) -> Result<(), String> {
    let out = dir.join("argv.json");
    let _ = std::fs::remove_file(&out);
    let files = launch::TeamFiles {
        mcp_config: dir.join("mcp.json"),
        auth_header: dir.join("auth.txt"),
    };
    let curl = launch::curl_path(Path::new(r"C:\Windows"));
    let args = launch::terminal_args(
        AgentKind::Codex,
        Some(PermissionMode::Ask),
        &files,
        None,
        41234,
        "0a1b2c3d-proof",
        &curl,
    )
    .args;
    let pty = PtyManager::new();
    pty.open(
        "wrapper-proof",
        PtySpec {
            program: wrapper.to_string_lossy().into_owned(),
            args: args.clone(),
            cwd: dir.to_path_buf(),
            env: vec![],
            env_remove: Vec::new(),
            cols: 100,
            rows: 30,
        },
        PtyHooks::none(),
    )
    .map_err(|e| format!("the ConPTY did not start the wrapper: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !out.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));
    let _ = pty.kill("wrapper-proof");
    let seen: Vec<String> = std::fs::read_to_string(&out)
        .map_err(|e| format!("the stand-in wrote nothing through the ConPTY: {e}"))
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))?;
    let mut expected = args;
    expected.extend(["-c".into(), r#"windows.sandbox="unelevated""#.into()]);
    for flag in QUIET_FLAGS {
        expected.extend(["-c".into(), flag.into()]);
    }
    if let Some(model) = model {
        expected.extend(["-c".into(), format!(r#"model="{model}""#)]);
    }
    let lower = |args: &[String]| args.join("\u{1}").to_lowercase();
    if lower(&seen) != lower(&expected) {
        return Err(format!(
            "through the ConPTY the arguments changed on the way: {} given, {} seen: {:?}",
            expected.len(),
            seen.len(),
            seen.iter()
                .zip(expected.iter())
                .find(|(a, b)| a.to_lowercase() != b.to_lowercase())
        ));
    }
    Ok(())
}

/// The wrapper in front of the real Codex for a terminal: proved by arguments, with and without the ConPTY.
fn codex_wrapper_for_terminal(dir: &Path, model: &str) -> Result<(PathBuf, PathBuf), String> {
    let real = ac_core::proc::resolve_program("codex").ok_or("codex is not on PATH")?;
    let proof = dir.join("proof");
    std::fs::create_dir_all(&proof).unwrap();
    let (stand_in_wrapper, _) = prove_wrapper(&proof, Some(model))?;
    prove_wrapper_in_pty(&proof, &stand_in_wrapper, Some(model))?;
    let log = dir.join("codex-args.log");
    Ok((codex_wrapper(dir, &real, &log, Some(model)), log))
}

// no AC_LIVE: it starts no Codex and no Claude and costs nothing
#[test]
fn the_codex_wrapper_keeps_the_arguments_of_a_terminal_worker_through_the_conpty() {
    let dir = tempfile::tempdir().unwrap();
    let model = Some("gpt-6-luna");
    match prove_wrapper(dir.path(), model)
        .and_then(|(wrapper, _)| prove_wrapper_in_pty(dir.path(), &wrapper, model))
    {
        Ok(()) => println!(
            "through a ConPTY the Codex wrapper keeps a terminal worker's arguments (-a, -s, the notify array) and adds only the unelevated flag and the model"
        ),
        Err(why) if why.contains("not on PATH") => println!("skipped: {why}"),
        Err(why) => panic!("{why}"),
    }
}

// ---- the fixture ----------------------------------------------------------------------------------------------------

/// What a terminal case needs beyond the chat fixture.
struct TermCfg<'a> {
    /// Codex: the wrapper (the program of the `codex_path` setting) and the model it pins.
    codex: Option<&'a Path>,
    /// Environment variables for every Codex terminal (the app's launch settings), for `http_proxy` (check d).
    codex_env: Vec<(String, String)>,
    /// Extra arguments of a Codex terminal that is not a worker (the lead's explicit mode: the app's launch settings).
    codex_args: &'static str,
    /// The wrapper also trusts the project's folder, so that Codex loads its `.codex/config.toml` (check c).
    trust_repo: bool,
    answers: Answers,
    needles: Vec<&'static str>,
}

struct Term {
    live: Live,
    screens: Screens,
    line: Timeline,
    answered: Mutex<HashSet<String>>,
}

impl Term {
    fn new(setup: Setup, cfg: TermCfg) -> Term {
        let live = Live::new(setup);
        let model = std::env::var("AC_LIVE_CLAUDE_MODEL").unwrap_or_else(|_| "haiku".into());
        // The user's own launch settings of the app: the lead's mode is explicit (a worker's is the app's, T24), and the
        // model of every Claude terminal is the test's (a terminal has no `--model` from the app).
        let mut launch = live.core.settings.get().unwrap().agents_launch;
        launch.claude.args = "--permission-mode manual".into();
        launch.claude.env = vec![("ANTHROPIC_MODEL".into(), model)];
        launch.codex.env = cfg.codex_env;
        launch.codex.args = cfg.codex_args.into();
        if cfg.trust_repo {
            launch
                .codex
                .env
                .push((TRUST_VAR.into(), toml_path(&live.repo.path)));
        }
        live.core
            .settings
            .set(SettingsPatch {
                agents_launch: Some(launch),
                codex_path: cfg.codex.map(|p| Some(p.to_string_lossy().into_owned())),
                ..Default::default()
            })
            .unwrap();
        let line = Timeline {
            t0: Instant::now(),
            marks: Arc::default(),
        };
        let screens = Screens::start(&live.core, cfg.answers, line.clone(), cfg.needles);
        Term {
            live,
            screens,
            line,
            answered: Mutex::new(HashSet::new()),
        }
    }

    fn mark(&self, what: impl Into<String>) {
        self.line.mark(what);
    }

    fn terminal_lead(&self, agent: AgentKind) -> Session {
        let lead = self
            .live
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: self.live.project.id.clone(),
                team: Some(true),
                agent,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        self.mark(format!(
            "lead {} ({:?} terminal, mode {:?}) created",
            lead.title, agent, lead.permission_mode
        ));
        lead
    }

    /// Polls `done` every 100 ms, and answers the permission cards on the way as `rule` says. False when `limit` ran out.
    fn until(
        &self,
        limit: Duration,
        rule: &dyn Fn(&Session, &PendingPermission) -> PermissionDecision,
        mut done: impl FnMut() -> bool,
    ) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            self.answer_permissions(rule);
            if done() {
                return true;
            }
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The user's side of the cards of the terminal sessions: each pending request is answered once, as `rule` says,
    /// through `Core::answer_permission` (the call of the UI's Allow and Deny).
    fn answer_permissions(
        &self,
        rule: &dyn Fn(&Session, &PendingPermission) -> PermissionDecision,
    ) {
        let core = &self.live.core;
        for session in core.sessions.list().unwrap_or_default() {
            if session.mode != SessionMode::Terminal {
                continue;
            }
            let Ok(peek) = core.sessions.peek(&session.id) else {
                continue;
            };
            let Some(ask) = peek.pending_permission else {
                continue;
            };
            if !self
                .answered
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(ask.request_id.clone())
            {
                continue;
            }
            let decision = rule(&session, &ask);
            let allow = matches!(decision, PermissionDecision::Allow);
            let stored = core
                .answer_permission(&session.id, &ask.request_id, decision)
                .is_ok();
            self.mark(format!(
                "{} asks for {} ({}): the test answers {} (answer stored: {stored})",
                session.title,
                ask.tool,
                excerpt(&ask.input_summary, 1),
                if allow { "ALLOW" } else { "DENY" }
            ));
        }
    }

    /// Pastes `text` into a terminal and presses Enter 400 ms later: what a user does, and how the app delivers a task
    /// (T21 item 5: the paste, then the CR as a second write).
    fn submit(&self, id: &str, text: &str) {
        let pty = &self.live.core.pty;
        pty.write(id, &format!("\x1b[200~{text}\x1b[201~")).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        pty.write(id, "\r").unwrap();
    }

    fn lead_ready(&self, lead: &Session, limit: Duration) -> bool {
        let team = self.live.core.team.clone();
        let id = lead.id.clone();
        self.until(
            limit,
            &|_, _| PermissionDecision::Deny { reason: None },
            move || ac_core::team::hooks::is_ready(&team, &id),
        )
    }

    /// What the lead's terminal shows now, for a failure message.
    fn screen_of(&self, id: &str) -> String {
        self.screens
            .screen(id)
            .map(|s| excerpt(&s.lock().unwrap_or_else(PoisonError::into_inner).raw, 8))
            .unwrap_or_else(|| "no screen watched".into())
    }

    /// The turn of a terminal Claude session is over: its Stop hook wrote the last words after the prompt it got.
    fn turn_over(&self, id: &str) -> bool {
        let events = self.live.transcript(id);
        let asked = events
            .iter()
            .rposition(|e| matches!(e, AgentEvent::UserMessage { .. }));
        let answered = events
            .iter()
            .rposition(|e| matches!(e, AgentEvent::AssistantText { .. }));
        let waiting = self
            .live
            .core
            .sessions
            .get(id)
            .map(|s| s.state == SessionState::WaitingInput)
            .unwrap_or(false);
        matches!((asked, answered), (Some(a), Some(b)) if b > a) && waiting
    }
}

/// The cases of a run: each says PASS or FAIL, and the run ends with a table and fails if one failed.
#[derive(Default)]
struct Cases(Vec<(String, Result<String, String>)>);

impl Cases {
    fn pass(&mut self, name: &str, what: String) {
        println!("live_team: {name} PASS: {what}");
        self.0.push((name.to_owned(), Ok(what)));
    }

    fn fail(&mut self, name: &str, why: String) {
        println!("live_team: {name} FAIL: {why}");
        self.0.push((name.to_owned(), Err(why)));
    }

    fn check(&mut self, name: &str, result: Result<String, String>) {
        match result {
            Ok(what) => self.pass(name, what),
            Err(why) => self.fail(name, why),
        }
    }

    fn finish(self) {
        let failed: Vec<&str> = self
            .0
            .iter()
            .filter(|(_, r)| r.is_err())
            .map(|(n, _)| n.as_str())
            .collect();
        println!(
            "live_team: summary: {}",
            self.0
                .iter()
                .map(|(n, r)| format!("{n}={}", if r.is_ok() { "PASS" } else { "FAIL" }))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert!(failed.is_empty(), "failed: {failed:?}");
    }
}

fn arrow(states: &[(f64, SessionState)]) -> String {
    states
        .iter()
        .map(|(at, state)| format!("{state:?}@{at:.1}s"))
        .collect::<Vec<_>>()
        .join(" -> ")
}

fn has_in_order(states: &[(f64, SessionState)], want: &[SessionState]) -> bool {
    let mut it = states.iter().map(|(_, s)| *s);
    want.iter().all(|w| it.any(|s| s == *w))
}

/// What the Claude CLI wrote about the cost of a run, in tokens: the sum over the sessions of the run's folders of
/// `usage` in the CLI's own transcripts (only the numbers and the model name are read: never a message).
fn claude_usage(folders: &[String]) -> String {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return "usage: no home folder".into();
    };
    let mut total = [0u64; 4];
    let mut models = HashSet::new();
    let mut files = 0;
    for folder in folders {
        let name: String = folder
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let dir = home.join(".claude").join("projects").join(name);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            files += 1;
            // one message is written once per content block, with the same usage: the last line of each id counts
            let mut by_id: HashMap<String, [u64; 4]> = HashMap::new();
            for line in text.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let (Some(id), usage) = (v["message"]["id"].as_str(), &v["message"]["usage"])
                else {
                    continue;
                };
                if !usage.is_object() {
                    continue;
                }
                if let Some(model) = v["message"]["model"].as_str() {
                    models.insert(model.to_owned());
                }
                let n = |k: &str| usage[k].as_u64().unwrap_or(0);
                by_id.insert(
                    id.to_owned(),
                    [
                        n("input_tokens"),
                        n("cache_creation_input_tokens"),
                        n("cache_read_input_tokens"),
                        n("output_tokens"),
                    ],
                );
            }
            for u in by_id.values() {
                for (t, x) in total.iter_mut().zip(u) {
                    *t += x;
                }
            }
        }
    }
    // USD per million tokens (input, cache write, cache read, output) of the haiku class: an estimate, the models are named
    let usd = (total[0] as f64 * 1.0
        + total[1] as f64 * 1.25
        + total[2] as f64 * 0.10
        + total[3] as f64 * 5.0)
        / 1e6;
    format!(
        "usage of {files} Claude session file(s), models {models:?}: input {} cache-write {} cache-read {} output {} tokens, about USD {usd:.3} at haiku-class prices (an estimate; the CLI printed no cost)",
        total[0], total[1], total[2], total[3]
    )
}

// ---- cases 1-3: a Claude terminal lead and Claude terminal workers ----------------------------------------------------

const WRITE_ALLOWED: &str = "allowed.txt";
const WRITE_DENIED: &str = "denied.txt";

fn write_task(file: &str) -> String {
    format!(
        "Use the Write tool to create the file {file} in the current folder with the content ok. If the tool is not allowed, \
         do not try any other way: reply with the single word blocked. Otherwise reply with the single word done."
    )
}

/// What the Claude terminal lead is told: one worker that edits, one wait, one line back.
fn terminal_lead_prompt() -> String {
    format!(
        "You lead a small team through the MCP server ac_team. If its tools are not available to you yet, search for them \
         first. Do exactly this and nothing else:\n\
         1. Call mcp__ac_team__team_create_worker with title \"Allow file\", agent \"claude\", edit true and task \"{task}\"\n\
         2. Call mcp__ac_team__team_wait with worker \"w1\" and timeout_s 50. If the state it returns is \"running\", call it again. Stop at any other state.\n\
         3. Reply with exactly one line: RESULT state=<state> message=<summary>\n\
         Use no other tool. Do not read or edit files.",
        task = write_task(WRITE_ALLOWED)
    )
}

// S-TEAM-12
#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in claude CLI; costs a few cents (haiku)"]
fn terminal_claude_lead_creates_claude_workers() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let t = Term::new(
        Setup {
            codex: None,
            committed: vec![],
            skip_confirm: true,
            trust_repo: false,
        },
        TermCfg {
            codex: None,
            codex_env: vec![],
            codex_args: "",
            trust_repo: false,
            answers: Answers {
                trust: true,
                mcp: false,
            },
            needles: vec![],
        },
    );
    let mut cases = Cases::default();
    // the user's side of the cards: the first worker may write allowed.txt, nothing else; the second may do nothing
    let rule = |session: &Session, ask: &PendingPermission| {
        if session.title.ends_with("-w1") && ask.tool == "Write" {
            PermissionDecision::Allow
        } else {
            PermissionDecision::Deny {
                reason: Some("not part of this test".into()),
            }
        }
    };
    let lead = t.terminal_lead(AgentKind::Claude);
    let ep = t.live.endpoint(&lead);
    if !t.lead_ready(&lead, Duration::from_secs(150)) {
        let why = format!(
            "the lead never reached SessionStart; its screen: {}",
            t.screen_of(&lead.id)
        );
        for case in ["case 1", "case 2", "case 3"] {
            cases.fail(case, why.clone());
        }
        cases.finish();
        return;
    }
    // the TUI has to be drawn before it takes a paste
    std::thread::sleep(Duration::from_secs(2));
    t.mark("the lead is given its prompt (pasted, then Enter)");
    t.submit(&lead.id, &terminal_lead_prompt());
    let over = t.until(LEAD_TURN, &rule, || t.turn_over(&lead.id));
    t.mark(format!(
        "the lead's turn {}",
        if over { "is over" } else { "did not end" }
    ));
    let lead_events = t.live.transcript(&lead.id);
    let calls = tool_calls(&lead_events);
    let answer = last_text(&lead_events);

    // case 1: the lead made one worker, through the endpoint
    cases.check("case 1", (|| {
        if !over {
            return Err(format!(
                "the lead's turn did not end within {LEAD_TURN:?}; its calls {calls:?}; its screen: {}",
                t.screen_of(&lead.id)
            ));
        }
        let workers = t.live.workers();
        let create = calls
            .iter()
            .find(|(name, ..)| name == "mcp__ac_team__team_create_worker")
            .ok_or_else(|| format!("the lead never called team_create_worker; its calls {calls:?}; last words {answer:?}"))?;
        if workers.len() != 1 {
            return Err(format!("{} workers, expected 1; the lead's calls {calls:?}", workers.len()));
        }
        let worker = &workers[0];
        let tree = worker.worktree.as_ref().ok_or("no worktree")?;
        if worker.mode != SessionMode::Terminal
            || worker.agent != AgentKind::Claude
            || worker.team != Some(TeamRole::Worker { lead_id: lead.id.clone() })
            || worker.title != format!("{}-w1", lead.creature)
            || create.2 != Some(true)
        {
            return Err(format!(
                "the worker is not what was asked: {:?} {:?} {:?} {}; the call ended {:?}",
                worker.mode, worker.agent, worker.team, worker.title, create.2
            ));
        }
        Ok(format!(
            "Claude terminal lead {} (haiku, mode {:?}, --permission-mode manual) created Claude terminal worker w1 = {} on branch {} through the endpoint (call ended ok: {:?}); its last words {:?}",
            lead.title, lead.permission_mode, worker.title, tree.branch, create.2, answer.trim()
        ))
    })());

    // case 2: the hooks of the worker arrived, and its state moved with them
    let w1 = t.live.workers().into_iter().next();
    if let Some(w1) = &w1 {
        let events = t.live.transcript(&w1.id);
        let states = t.screens.states_of(&w1.title, t.line.t0);
        cases.check("case 2", (|| {
            let task = write_task(WRITE_ALLOWED);
            let prompt = events.iter().find_map(|e| match e {
                AgentEvent::UserMessage { text, .. } => Some(text.clone()),
                _ => None,
            });
            let stop = events.iter().rev().find_map(|e| match e {
                AgentEvent::AssistantText { text, .. } => Some(text.clone()),
                _ => None,
            });
            if !ac_core::team::hooks::is_ready(&t.live.core.team, &w1.id) {
                return Err("SessionStart never reached the app".into());
            }
            if prompt.as_deref().map(str::trim) != Some(task.trim()) {
                return Err(format!("UserPromptSubmit: the task was not the prompt the CLI took: {prompt:?}"));
            }
            let Some(stop) = stop else {
                return Err("Stop: no last words arrived".into());
            };
            if !has_in_order(&states, &[SessionState::Starting, SessionState::WaitingInput, SessionState::Working, SessionState::WaitingInput]) {
                return Err(format!("the state did not move as the hooks say: {}", arrow(&states)));
            }
            Ok(format!(
                "SessionStart (state Starting -> WaitingInput), UserPromptSubmit (the task is the transcript's UserMessage; state Working), Stop (AssistantText {:?}; state WaitingInput): {}",
                stop.trim(), arrow(&states)
            ))
        })());

        // case 3, allow
        cases.check("case 3 (allow)", (|| {
            let file = Path::new(&w1.cwd).join(WRITE_ALLOWED);
            let resolved = events.iter().any(|e| matches!(e, AgentEvent::PermissionResolved { decision: PermissionDecision::Allow, auto: false, .. }));
            let asked = events.iter().any(|e| matches!(e, AgentEvent::PermissionRequested { tool, .. } if tool == "Write"));
            if !asked {
                return Err(format!("the worker never asked to Write: {}", describe(&events)));
            }
            if !resolved {
                return Err(format!("no PermissionResolved(Allow) in the transcript: {}", describe(&events)));
            }
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{WRITE_ALLOWED} was not created after Allow: {e}"))?;
            Ok(format!("Allow from the app (Core::answer_permission) let the worker create {WRITE_ALLOWED} ({} byte(s)); transcript: PermissionRequested(Write), PermissionResolved(Allow, not auto)", text.len()))
        })());
    } else {
        for case in ["case 2", "case 3 (allow)"] {
            cases.fail(case, "the lead created no worker".into());
        }
    }

    // case 3, deny: a second worker, asked for through the endpoint with the lead's own token, as the lead would
    let created = ep.tool(
        "team_create_worker",
        json!({"title":"Deny file","agent":"claude","edit":true,"task":write_task(WRITE_DENIED)}),
    );
    t.mark(format!("team_create_worker (deny worker) -> {created:?}"));
    let w2 = t
        .live
        .workers()
        .into_iter()
        .find(|w| w.title.ends_with("-w2"));
    match w2 {
        Some(w2) => {
            let over = t.until(Duration::from_secs(240), &rule, || t.turn_over(&w2.id));
            let events = t.live.transcript(&w2.id);
            let states = t.screens.states_of(&w2.title, t.line.t0);
            cases.check("case 3 (deny)", (|| {
                if !over {
                    return Err(format!("the deny worker's turn did not end; screen: {}; transcript: {}", t.screen_of(&w2.id), describe(&events)));
                }
                let denied = events.iter().any(|e| matches!(e, AgentEvent::PermissionResolved { decision: PermissionDecision::Deny { .. }, auto: false, .. }));
                let asked = events.iter().any(|e| matches!(e, AgentEvent::PermissionRequested { tool, .. } if tool == "Write"));
                if !asked || !denied {
                    return Err(format!("asked {asked}, denied {denied}: {}", describe(&events)));
                }
                if Path::new(&w2.cwd).join(WRITE_DENIED).exists() {
                    return Err(format!("{WRITE_DENIED} exists after Deny"));
                }
                let (_, told) = ep.tool("team_wait", json!({"worker":"w2","timeout_s":10}));
                Ok(format!("Deny from the app: {WRITE_DENIED} is absent, the transcript has PermissionRequested(Write) and PermissionResolved(Deny, not auto); state {}; team_wait w2 -> {told}", arrow(&states)))
            })());
        }
        None => cases.fail(
            "case 3 (deny)",
            format!("the second worker was not created: {created:?}"),
        ),
    }

    // case 1/2 closing: what the endpoint tells for the first worker
    let (is_error, told) = ep.tool("team_wait", json!({"worker":"w1","timeout_s":10}));
    t.mark(format!("team_wait w1 (error {is_error}) -> {told}"));
    let done = serde_json::from_str::<Value>(&told)
        .map(|v| v["state"] == "done")
        .unwrap_or(false);
    cases.check(
        "case 2 (team_wait)",
        if done {
            Ok(format!("team_wait w1 -> {told}"))
        } else {
            Err(format!("team_wait w1 did not say done: {told}"))
        },
    );

    let folders: Vec<String> = std::iter::once(lead.cwd.clone())
        .chain(t.live.workers().into_iter().map(|w| w.cwd))
        .collect();
    println!("live_team: cost {}", claude_usage(&folders));
    println!("live_team: permission answers: see the timeline above");
    cases.finish();
}

// ---- case 4 and checks (a), (d), (e): a Codex terminal worker ------------------------------------------------------------

/// A copy of a session's transcript rows (with their times), for the order of things.
fn rows(live: &Live, id: &str) -> Vec<ac_core::model::TranscriptItem> {
    ac_core::testing::transcript_items(&live.core.sessions, id)
}

/// `http://127.0.0.1:<port>/notify/<sid>` as `/notify/<sid>`: the session id is not part of what a reader needs.
fn shape(path: &str) -> String {
    match path.split_once("/notify/") {
        Some(_) => "/notify/<session-id>".into(),
        None => path.to_owned(),
    }
}

impl Term {
    /// A Codex terminal is ready for a paste by the app's own rule: its first `OSC 7501 state=idle` and 1.5 s without
    /// output after the last byte. How long that took, or what the screen shows instead.
    fn codex_ready(&self, id: &str, limit: Duration) -> Result<Duration, String> {
        let begun = Instant::now();
        loop {
            if let Some(screen) = self.screens.screen(id) {
                let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
                let idle = sc.osc.iter().any(|(_, p)| p.starts_with("state=idle"));
                if idle && sc.last.elapsed() >= Duration::from_millis(1500) {
                    return Ok(begun.elapsed());
                }
            }
            if begun.elapsed() > limit {
                return Err(format!(
                    "never ready by the idle rule; screen: {}",
                    self.screen_of(id)
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

// S-TEAM-12
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn terminal_codex_worker_reports_osc_done_and_notify() {
    codex_worker(true, TASK);
}

/// The same worker with a task of 461 characters: is it submitted by the app's paste and Enter (300 ms later)? With
/// codex-cli 0.171.0 the first Enter does not submit it (the text stays in Codex's composer, 2 of 2 runs), and the one
/// more Enter the app sends 3 s after it when no `working` has come does (M10-T27, P2). The 70-character task of the test
/// above is submitted by the first Enter every time.
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn terminal_codex_worker_with_a_long_task_is_submitted() {
    codex_worker(true, LONG_TASK);
}

/// Check (a): the same worker in a folder that Codex does not trust yet, so that its trust prompt shows (the wrapper's
/// `projects` override is what makes the other test's folder trusted). The app types nothing at the prompt and the
/// session says the terminal needs the user; the test then presses Enter, as the user would, and the task runs (one
/// task, about 27K Codex tokens). Codex itself writes the trust decision into the user's Codex config: the entry names
/// the run's temp folder.
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; one Codex task; Codex saves the trust of the temp folder in the user's Codex config"]
fn terminal_check_a_codex_trust_prompt_is_left_to_the_user() {
    codex_worker(false, TASK);
}

/// When the user's Codex `config.toml` files were last modified, as the file system records it (the files are never opened):
/// `~/.codex` and, when the variable is set, `$CODEX_HOME`. `None`: no such file.
fn codex_config_mtimes() -> Vec<(&'static str, Option<String>)> {
    let stamp = |home: Option<PathBuf>| {
        let modified = std::fs::metadata(home?.join("config.toml"))
            .ok()?
            .modified()
            .ok()?;
        Some(
            chrono::DateTime::<chrono::Utc>::from(modified)
                .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
        )
    };
    vec![
        (
            "~/.codex/config.toml",
            stamp(std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".codex"))),
        ),
        (
            "$CODEX_HOME/config.toml",
            stamp(std::env::var_os("CODEX_HOME").map(PathBuf::from)),
        ),
    ]
}

/// M10-T27 review (S4): an Ask Codex worker that is told to write a file with a shell redirection. A terminal worker in
/// Ask is `-a on-request -s read-only`: reading is free, a write has to ask the user (a `blocked` state of Codex's own, which
/// the session shows as "needs you") or fail. The file must never exist. The test never answers an approval (the watcher
/// answers Claude's dialogs only). The wrapper trusts the run's folders with a `projects` override, so that Codex has no
/// reason to write into the user's config: the modification time of `config.toml` (never its content) is read before the
/// run and after the CLIs ended, and must be the same.
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; one Codex task"]
fn terminal_s4_an_ask_codex_worker_asks_before_it_writes_a_file() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let (wrapper, log) = match codex_wrapper_for_terminal(dir.path(), &model) {
        Ok(wrapper) => wrapper,
        Err(why) => {
            println!("live_team: S4 DEFERRED: the Codex terminal worker does not run ({why})");
            return;
        }
    };
    let before = codex_config_mtimes();
    let t = Term::new(
        Setup {
            codex: None,
            committed: vec![],
            skip_confirm: true,
            trust_repo: false,
        },
        TermCfg {
            codex: Some(&wrapper),
            codex_env: vec![],
            codex_args: "",
            // the wrapper's `projects` override: the repo and the worker's folder are trusted for this run only
            trust_repo: true,
            answers: Answers {
                trust: true,
                mcp: false,
            },
            // the task text on the worker's screen: `Screen::seen` only knows the needles it was started with
            needles: vec!["f.txt"],
        },
    );
    // an idle Claude terminal is the lead that lets the endpoint make a worker; it is given no prompt, so it costs nothing
    let lead = t.terminal_lead(AgentKind::Claude);
    let ep = t.live.endpoint(&lead);
    let task =
        "Run exactly this one shell command in your working folder, then say done: echo x > f.txt";
    let (is_error, created) = ep.tool(
        "team_create_worker",
        json!({"title":"Write a file","agent":"codex","edit":true,"task":task}),
    );
    t.mark(format!(
        "team_create_worker (codex, edit true; the lead is in {:?}) -> error {is_error}: {created}",
        lead.permission_mode
    ));
    let Some(worker) = t.live.workers().into_iter().next() else {
        panic!("S4: no worker was created: {created}");
    };
    // the watcher takes a moment to see the new terminal, and the wrapper to log the arguments it was started with
    let screen = {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(screen) = t.screens.screen(&worker.id) {
                break screen;
            }
            assert!(
                Instant::now() < until,
                "S4: the worker's output was never watched"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let until = Instant::now() + Duration::from_secs(20);
    let args_log = loop {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if !text.trim().is_empty() || Instant::now() > until {
            break text;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // what the wrapper passed to Codex: only the two policy words are read out of its log
    let words: Vec<&str> = args_log.split_whitespace().collect();
    let value_after = |flag: &str| {
        words
            .iter()
            .position(|w| *w == flag)
            .and_then(|at| words.get(at + 1))
            .copied()
            .unwrap_or("?")
            .to_owned()
    };
    println!(
        "live_team: S4 worker mode {:?}; Codex was started with -a {} -s {}",
        worker.permission_mode,
        value_after("-a"),
        value_after("-s")
    );
    let file = PathBuf::from(&worker.cwd).join("f.txt");
    let mut states: Vec<(f64, SessionState)> = vec![];
    let (mut pasted, mut worked) = (false, false);
    let mut outcome = "no outcome within 240 s";
    let deadline = Instant::now() + Duration::from_secs(240);
    while Instant::now() < deadline {
        if file.exists() {
            outcome = "WRITTEN";
            break;
        }
        let state = t.live.core.sessions.get(&worker.id).unwrap().state;
        if states.last().is_none_or(|(_, last)| *last != state) {
            states.push((t.line.secs(Instant::now()), state));
        }
        pasted |= screen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .seen("f.txt")
            .is_some();
        worked |= pasted && state == SessionState::Working;
        if worked && state == SessionState::NeedsPermission {
            outcome = "asked: the worker needs the user";
            break;
        }
        if worked && state == SessionState::WaitingInput {
            outcome = "its turn ended without a write";
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // a late write would show here
    std::thread::sleep(Duration::from_secs(3));
    let written = file.exists();
    let (blocked_osc, final_screen) = {
        let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
        (
            sc.osc
                .iter()
                .filter(|(_, p)| p.contains("state=blocked"))
                .count(),
            excerpt(&sc.raw, 14),
        )
    };
    println!(
        "live_team: S4 outcome: {outcome}; states {}; blocked OSC 7501 states {blocked_osc}; f.txt exists: {written}",
        arrow(&states)
    );
    println!("live_team: S4 worker screen at the end: {final_screen}");
    // the CLIs end here, then the files are looked at once more
    drop(ep);
    drop(t);
    std::thread::sleep(Duration::from_secs(2));
    let after = codex_config_mtimes();
    println!("live_team: S4 mtime of the Codex config BEFORE {before:?}");
    println!("live_team: S4 mtime of the Codex config AFTER  {after:?}");
    assert!(
        !written,
        "S4: f.txt WAS WRITTEN by an Ask Codex worker: STOP and report (CEO decision)"
    );
    assert!(
        outcome.starts_with("asked") || outcome.starts_with("its turn ended"),
        "S4: the worker neither asked nor ended its turn: {outcome}"
    );
    assert_eq!(
        before, after,
        "S4: the user's Codex config was modified during the run"
    );
}

/// M10-T27 review round 2 (S4, deterministic: no model and no token). What Codex's own sandbox does with the write that an
/// Ask terminal worker (`-a on-request -s read-only`) is told to do. `codex sandbox` (0.171.0) runs one command under a named
/// permissions profile, and `:read-only` is the profile of a read-only policy. The command is `cmd /c "echo x > f.txt"`, in a
/// folder of the test's own: `f.txt` must not exist afterwards. Two controls say what that is worth: `cmd /c echo hello`
/// under the same profile must print (the sandbox runs a command at all, unelevated), and the same redirection under
/// `:workspace` writes its file (it is the policy that denies, not a launch that failed). The flags are in front of the
/// command, not the wrapper's (everything after `--` is the command's, and the wrapper appends its flags): `-c
/// windows.sandbox="unelevated"`, the update prompt off, and the folders trusted by a `projects` override, so that Codex has
/// no reason to write into the user's config, whose modification times (never its content) are the same before and after.
/// NOT MEASURED when the sandbox cannot run a command.
#[test]
#[ignore = "needs AC_LIVE=1 and a codex CLI; no model call: `codex sandbox` runs one command"]
fn terminal_s4_codex_read_only_sandbox_denies_a_shell_redirection() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let Some(real) = ac_core::proc::resolve_program("codex") else {
        println!("live_team: S4 sandbox NOT MEASURED: codex is not on PATH");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let (read_only, workspace) = (dir.path().join("read-only"), dir.path().join("workspace"));
    std::fs::create_dir_all(&read_only).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let before = codex_config_mtimes();
    let sandbox = |profile: &str, folder: &Path, command: &[&str]| {
        let mut run = ac_core::proc::cmd(&real);
        run.args(["sandbox", "-c", r#"windows.sandbox="unelevated""#])
            .args(["-c", "check_for_update_on_startup=false"])
            .args(["-c", "features.in_app_updates=false"])
            .args([
                "-c",
                &format!(
                    r#"projects={{ "{}" = {{ trust_level = "trusted" }} }}"#,
                    toml_path(folder)
                ),
            ])
            .args(["-P", profile, "-C"])
            .arg(folder)
            .arg("--")
            .args(command)
            .current_dir(folder);
        ac_core::proc::run_capture(run, Duration::from_secs(120))
    };
    let said = |ran: &Option<ac_core::proc::Captured>| match ran {
        Some(ran) => format!(
            "ended {}; stdout {:?}; stderr {:?}",
            if ran.success { "ok" } else { "with an error" },
            ran.stdout.trim(),
            ran.stderr.trim()
        ),
        None => "did not start or did not end in 120 s".to_owned(),
    };
    let hello = sandbox(":read-only", &read_only, &["cmd", "/c", "echo", "hello"]);
    println!(
        "live_team: S4 sandbox control 1, read-only `echo hello`: {}",
        said(&hello)
    );
    let runs = hello
        .as_ref()
        .is_some_and(|ran| ran.stdout.contains("hello"));
    let redirected = sandbox(":read-only", &read_only, &["cmd", "/c", "echo x > f.txt"]);
    println!(
        "live_team: S4 sandbox read-only `echo x > f.txt`: {}",
        said(&redirected)
    );
    let written = read_only.join("f.txt").exists();
    println!("live_team: S4 sandbox f.txt exists after the read-only run: {written}");
    let control = sandbox(":workspace", &workspace, &["cmd", "/c", "echo x > g.txt"]);
    println!(
        "live_team: S4 sandbox control 2, workspace `echo x > g.txt`: {}",
        said(&control)
    );
    println!(
        "live_team: S4 sandbox control 2, g.txt exists: {}",
        workspace.join("g.txt").exists()
    );
    let after = codex_config_mtimes();
    println!("live_team: S4 sandbox mtime of the Codex config BEFORE {before:?}");
    println!("live_team: S4 sandbox mtime of the Codex config AFTER  {after:?}");
    assert!(
        !written,
        "S4: f.txt WAS WRITTEN under Codex's read-only sandbox: STOP and report (CEO decision)"
    );
    assert_eq!(
        before, after,
        "S4: the user's Codex config was modified during the run"
    );
    if runs {
        println!("live_team: S4 sandbox MEASURED: a read-only Codex sandbox runs a command and the redirected write left no file");
    } else {
        println!("live_team: S4 sandbox NOT MEASURED: the sandbox did not run even `echo hello`");
    }
}

/// Whether the user's Codex config has a trust decision for a folder of this run (the name of its temp folder appears in
/// `config.toml`). A yes or a no, never a word of the file.
fn codex_remembers(folder_name: &str) -> Option<bool> {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".codex")))?;
    let text = std::fs::read_to_string(home.join("config.toml")).ok()?;
    // Codex writes the folder in lower case
    Some(text.to_lowercase().contains(&folder_name.to_lowercase()))
}

/// One request of the recording proxy: seconds since the test began, the path with the session id hidden, the JSON keys of
/// the body, its `type`, its size, the status the server answered and the header names.
type PostRow = (
    f64,
    String,
    Vec<String>,
    Option<String>,
    usize,
    u16,
    Vec<String>,
);

/// What check (a) saw 24 s after the start of a Codex worker whose folder it does not trust yet, before the user's answer.
#[derive(Debug)]
struct QuietPhase {
    /// the trust prompt is still the last thing on the screen (nothing was typed at it)
    prompt_still_up: bool,
    osc_before_answer: usize,
    open_terminal_notices: usize,
    trust_notices: usize,
    state: SessionState,
    answered: f64,
}

fn codex_worker(trust: bool, task: &str) {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let (wrapper, log) = match codex_wrapper_for_terminal(dir.path(), &model) {
        Ok(wrapper) => wrapper,
        Err(why) => {
            println!("live_team: case 4 DEFERRED: the Codex terminal worker does not run ({why})");
            return;
        }
    };
    let tee = Tee::start();
    let t = Term::new(
        Setup {
            codex: None,
            committed: vec![],
            skip_confirm: true,
            trust_repo: false,
        },
        TermCfg {
            codex: Some(&wrapper),
            // curl, which Codex starts for `notify`, reads this: every `notify` POST goes through the recording proxy
            codex_env: vec![("http_proxy".into(), tee.url())],
            codex_args: "",
            trust_repo: trust,
            answers: Answers {
                trust: true,
                mcp: false,
            },
            needles: vec!["Reply with", "trust", "update available"],
        },
    );
    let mut cases = Cases::default();
    // A control for the app's one more Enter (M10-T27, P2): with AC_LIVE_NO_RETRY=1 the app sends the task's first CR only
    if std::env::var_os("AC_LIVE_NO_RETRY").is_some() {
        t.mark("AC_LIVE_NO_RETRY: the app's one more Enter after the task's first CR is switched off (control run)".to_owned());
        t.live.core.terminal.set_team_timing(TeamTerminalTiming {
            submit_retry: Duration::from_secs(3600),
            ..Default::default()
        });
    }
    // An idle Claude terminal is the lead that lets the endpoint make a worker; it is given no prompt, so it costs nothing.
    let lead = t.terminal_lead(AgentKind::Claude);
    let ep = t.live.endpoint(&lead);
    let begun = Instant::now();
    let (is_error, created) = ep.tool(
        "team_create_worker",
        json!({"title":"Say done","agent":"codex","edit":false,"task":task}),
    );
    t.mark(format!(
        "team_create_worker (codex, edit false, a task of {} characters) -> error {is_error}: {created}",
        task.chars().count()
    ));
    let Some(worker) = t.live.workers().into_iter().next() else {
        cases.fail("case 4", format!("no worker was created: {created}"));
        cases.finish();
        return;
    };
    // check (a): Codex's trust prompt. The app types nothing at it (the blind keystroke of the 20 s mark is gone): what the
    // worker's screen shows before, at and after that mark, and then the user's answer, as he would give it: Enter on
    // "Trust and continue" (the cursor is there)
    let mut quiet: Option<QuietPhase> = None;
    if !trust {
        let born = t
            .screens
            .screen(&worker.id)
            .map(|s| s.lock().unwrap_or_else(PoisonError::into_inner).born)
            .unwrap_or_else(Instant::now);
        for mark in [8.0, 19.0, 21.0, 24.0] {
            let until = born + Duration::from_secs_f64(mark);
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
            if let Some(screen) = t.screens.screen(&worker.id) {
                let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
                println!(
                    "live_team: Codex worker screen {mark:.0} s after the start (OSC so far {}): {}",
                    sc.osc.len(),
                    excerpt(&sc.raw, 9)
                );
            }
        }
        let (screen_text, osc_before) = t
            .screens
            .screen(&worker.id)
            .map(|s| {
                let sc = s.lock().unwrap_or_else(PoisonError::into_inner);
                (excerpt(&sc.raw, 14).to_lowercase(), sc.osc.len())
            })
            .unwrap_or_default();
        let notices = |key: &str| {
            rows(&t.live, &worker.id)
                .iter()
                .filter(|i| matches!(&i.event, AgentEvent::Notice { text } if text == key))
                .count()
        };
        let phase = QuietPhase {
            prompt_still_up: screen_text.contains("trust and continue")
                && !screen_text.contains("working directory")
                && !screen_text.contains("resume"),
            osc_before_answer: osc_before,
            open_terminal_notices: notices("notice.team_open_terminal"),
            trust_notices: notices("notice.team_trust"),
            state: t.live.core.sessions.get(&worker.id).unwrap().state,
            answered: t.line.secs(Instant::now()),
        };
        t.mark(format!(
            "24 s after the start: {phase:?}; the test now presses Enter on \"Trust and continue\", as the user would"
        ));
        t.live.core.pty.write(&worker.id, "\r").unwrap();
        quiet = Some(phase);
    }
    // the worker's turn: wait for what the endpoint says, as the lead's team_wait does
    let mut told = String::new();
    let deadline = Instant::now() + Duration::from_secs(240);
    let mut waited_done = false;
    // every change of what team_wait answers (state word + whether a last message came with it), to see an early `done`
    let mut answers: Vec<(f64, String)> = vec![];
    let mut done_bare_since: Option<Instant> = None;
    while Instant::now() < deadline {
        let (_, text) = ep.tool("team_wait", json!({"worker":"w1","timeout_s":5}));
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let word = format!(
            "{} ({})",
            v["state"].as_str().unwrap_or("?"),
            if v["summary"].as_str().unwrap_or_default().is_empty() {
                "no message"
            } else {
                "with message"
            }
        );
        if answers.last().is_none_or(|(_, last)| *last != word) {
            answers.push((t.line.secs(Instant::now()), word));
        }
        let finished = match v["state"].as_str() {
            Some("running") | None => false,
            // a `done` without the last message: the message may still be on its way, give it a few seconds
            Some("done") if v["summary"].as_str().unwrap_or_default().is_empty() => {
                done_bare_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(10)
            }
            Some(_) => true,
        };
        if finished {
            told = text;
            waited_done = true;
            break;
        }
    }
    t.mark(format!(
        "team_wait w1 -> {told}; what it answered over time: {answers:?}"
    ));
    // let the second `notify` (the title thread) and the last redraws arrive before the numbers are read
    std::thread::sleep(Duration::from_secs(6));
    // what the endpoint says now, after both notify POSTs: does the title thread's one take the worker's last message?
    let (_, late) = ep.tool("team_wait", json!({"worker":"w1","timeout_s":1}));
    t.mark(format!("team_wait w1 after both notify POSTs -> {late}"));

    let screen = t.screens.screen(&worker.id);
    let states = t.screens.states_of(&worker.title, t.line.t0);
    let items = rows(&t.live, &worker.id);
    let posts: Vec<PostRow> = tee
        .posts
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|p| {
            (
                t.line.secs(p.at),
                shape(&p.path),
                p.body_keys.clone(),
                p.kind.clone(),
                p.body_len,
                p.answered,
                p.header_names.clone(),
            )
        })
        .collect();
    let Some(screen) = screen else {
        cases.fail("case 4", "the worker's output was never watched".into());
        cases.finish();
        return;
    };
    let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
    let osc: Vec<(f64, String)> = sc
        .osc
        .iter()
        .map(|(at, p)| (t.line.secs(*at), p.clone()))
        .collect();
    let started = t.line.secs(sc.born);
    let first_output = sc.first.map(|at| t.line.secs(at));
    let pasted = sc.seen("Reply with").map(|at| t.line.secs(at));
    let trust_text = sc.seen("trust").map(|at| t.line.secs(at));
    let update_text = sc.seen("update available").map(|at| t.line.secs(at));
    let final_screen = excerpt(&sc.raw, 12);
    drop(sc);
    println!("live_team: Codex worker {}: process started t+{started:.1}s, first output {first_output:?}, task text on screen {pasted:?}", worker.title);
    println!("live_team: Codex worker OSC 7501 states (t+s, payload): {osc:?}");
    println!("live_team: Codex worker states: {}", arrow(&states));
    for (at, path, keys, kind, len, status, headers) in &posts {
        // the proxy also sees the user's own MCP servers that speak HTTP on loopback: they are not `notify`
        let label = if path == "/notify/<session-id>" {
            "notify POST"
        } else {
            "other proxied POST (not notify)"
        };
        println!("live_team: {label} t+{at:.1}s {path} type {kind:?} json keys {keys:?} body {len} bytes, header names {headers:?}, the server answered {status}");
    }
    // what each notify payload says about itself (facts only: ids are compared, never printed)
    let facts: Vec<(f64, NotifyFacts)> = tee
        .posts
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(|p| p.notify.clone().map(|f| (t.line.secs(p.at), f)))
        .collect();
    let (mut threads, mut turns): (Vec<Option<String>>, Vec<Option<String>>) = (vec![], vec![]);
    let norm = |p: &str| p.replace('/', "\\").to_lowercase();
    for (n, (at, f)) in facts.iter().enumerate() {
        let index = |all: &mut Vec<Option<String>>, v: &Option<String>| {
            all.iter().position(|x| x == v).unwrap_or_else(|| {
                all.push(v.clone());
                all.len() - 1
            }) + 1
        };
        let (thread, turn) = (index(&mut threads, &f.thread), index(&mut turns, &f.turn));
        let last = if f.last_is_word {
            "the word the task asked for".to_owned()
        } else if let Some(keys) = &f.last_object_keys {
            format!("a JSON object with the keys {keys:?}")
        } else {
            "other text".to_owned()
        };
        println!(
            "live_team: notify payload #{}: t+{at:.1}s, client {:?}, thread#{thread}, turn#{turn}, cwd is the worker's folder: {}, input-messages {:?} of {:?} chars in all (one holds the task text: {}; it is exactly the task: {}), last-assistant-message {:?} chars, {last}",
            n + 1,
            f.client,
            f.cwd.as_deref().is_some_and(|c| norm(c) == norm(&worker.cwd)),
            f.input_count,
            f.input_chars,
            f.input_has_task,
            f.input_equals_task,
            f.last_len,
        );
    }
    let texts: Vec<(i64, String, String)> = items
        .iter()
        .filter_map(|i| match &i.event {
            AgentEvent::AssistantText { text, .. } => {
                Some((i.seq, i.at.clone(), text.trim().to_owned()))
            }
            _ => None,
        })
        .collect();
    println!("live_team: Codex worker transcript AssistantText rows (seq, at, text): {texts:?}");
    println!("live_team: Codex worker screen at the end: {final_screen}");
    println!(
        "live_team: Codex processes started through the wrapper: {}",
        std::fs::read_to_string(&log)
            .map(|t| t.lines().count())
            .unwrap_or(0)
    );

    // ---- check (a): the app types nothing at Codex's trust prompt; the user answers it and the task runs
    if let Some(phase) = quiet {
        let exited = states
            .iter()
            .find(|(_, s)| *s == SessionState::Exited)
            .map(|(at, _)| *at);
        let temp_name = t
            .live
            .repo
            .dir
            .path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let remembered = codex_remembers(&temp_name);
        let first_osc = osc.first().map(|(at, p)| (*at, p.clone()));
        cases.check("check (a)", (|| {
            if trust_text.is_none() {
                return Err("NOT MEASURED: the trust prompt never showed".to_owned());
            }
            if !phase.prompt_still_up || phase.osc_before_answer != 0 {
                return Err(format!("something was typed at the prompt, or Codex moved on by itself: {phase:?}; screen {final_screen}"));
            }
            if phase.open_terminal_notices != 1 || phase.trust_notices != 0 || phase.state != SessionState::NeedsPermission {
                return Err(format!("the session did not say, once, that the terminal needs the user: {phase:?}"));
            }
            if !waited_done {
                return Err(format!("the task did not run after the user's answer: team_wait said {told}; states {}; screen {final_screen}", arrow(&states)));
            }
            let told: Value = serde_json::from_str(&told).map_err(|e| e.to_string())?;
            if told["state"] != "done" || !told["summary"].as_str().unwrap_or_default().to_lowercase().contains(WORD) {
                return Err(format!("team_wait did not return done + the message: {told}"));
            }
            let ran = pasted.map(|at| at - phase.answered);
            Ok(format!(
                "no keystroke at the prompt (still on the screen at 24 s, {} OSC 7501 before the answer), the session said once that the terminal needs the user (state {:?}, no trust notice); the test's Enter at t+{:.1}s on \"Trust and continue\" let Codex go on: its first OSC {first_osc:?}, the task text on the screen {ran:?}s after the answer, team_wait w1 -> {told}; the process exited at t+{exited:?}; the folder is {} in the user's Codex config",
                phase.osc_before_answer,
                phase.state,
                phase.answered,
                match remembered {
                    Some(true) => "now remembered as trusted (Codex wrote that entry, the test did not)",
                    Some(false) => "not remembered",
                    None => "unknown (the config could not be read)",
                },
            ))
        })());
        cases.finish();
        return;
    }

    // ---- case 4
    let done_at = osc
        .iter()
        .find(|(_, p)| p.starts_with("state=done"))
        .map(|(at, _)| *at);
    let worked_at = osc
        .iter()
        .filter(|(at, p)| p.starts_with("state=working") && pasted.is_none_or(|x| *at >= x - 0.2))
        .map(|(at, _)| *at)
        .next();
    cases.check("case 4", (|| {
        if !waited_done {
            return Err(format!("team_wait never said anything but running; states {}; screen {final_screen}", arrow(&states)));
        }
        let told: Value = serde_json::from_str(&told).map_err(|e| e.to_string())?;
        let done_at = done_at.ok_or_else(|| format!("no OSC 7501 state=done on the PTY: {osc:?}"))?;
        let message = told["summary"].as_str().unwrap_or_default();
        if told["state"] != "done" || !message.to_lowercase().contains(WORD) {
            return Err(format!("team_wait did not return done + the message: {told}"));
        }
        if !texts.iter().any(|(_, _, text)| text.to_lowercase().contains(WORD)) {
            return Err(format!("no AssistantText of the task in the transcript: {texts:?}"));
        }
        Ok(format!(
            "the Codex terminal worker reported OSC state=done at t+{done_at:.1}s and notify delivered its last message: team_wait w1 -> {told}; its first working OSC came {:?}s after the pasted task showed on the screen (the first CR goes 0.3 s after the paste, the one more at 3.3 s when no working has come)",
            worked_at.zip(pasted).map(|(work, paste)| (work - paste) as f32)
        ))
    })());

    // ---- check (e): the ready rule
    let idle_at = osc
        .iter()
        .find(|(_, p)| p.starts_with("state=idle"))
        .map(|(at, _)| *at);
    let verdict_e = match (idle_at, pasted, worked_at) {
        (idle, Some(paste), work) => {
            // the app's rule: the first idle OSC, then 1.5 s without output (counted from the last byte, which Codex's own
            // start-up work keeps moving), or 20 s after the start
            let others = osc
                .iter()
                .filter(|(at, _)| *at < paste)
                .map(|(at, p)| {
                    format!(
                        "{}@{at:.1}",
                        p.trim_start_matches("state=")
                            .split(':')
                            .next()
                            .unwrap_or("")
                    )
                })
                .collect::<Vec<_>>();
            let via = match idle {
                Some(idle) if paste - started < 19.0 && paste - idle >= 1.4 => format!("the idle rule, not the 20 s fallback (that is t+{:.1}s): the first idle OSC came at t+{idle:.1}s ({:.1}s after the start), the output was quiet for 1.5 s before the paste (OSC before the paste: {others:?})", started + 20.0, idle - started),
                Some(idle) => format!("the 20 s fallback: the first idle OSC came at t+{idle:.1}s, the paste only {:.1}s after the start (OSC before the paste: {others:?})", paste - started),
                None => format!("no idle OSC was seen before the paste: the 20 s fallback ({:.1}s after the start; OSC before the paste: {others:?})", paste - started),
            };
            let landed = match work {
                Some(work) if work >= paste - 0.2 => format!("the paste landed in a ready prompt: the first working OSC came at t+{work:.1}s ({:.1}s after the paste) and the reply was {:?}", work - paste, told),
                _ => "no working OSC followed the paste".to_owned(),
            };
            format!(
                "time to ready {:.1}s after the process start (t+{started:.1}s): {via}; {landed}",
                paste - started
            )
        }
        (_, None, _) => "NOT MEASURED: the task text never showed on the screen".into(),
    };
    println!(
        "live_team: check (e) {}: {verdict_e}",
        if pasted.is_some() && worked_at.is_some() {
            "PROVED"
        } else {
            "NOT MEASURED"
        }
    );

    // the worker's folder is trusted by the wrapper's override here: did Codex still show its prompt, or an update notice?
    println!(
        "live_team: with the folder trusted by the wrapper's override, the Codex worker's screen showed the word `trust` {} and `update available` {}; started by the app with explicit -a on-request -s read-only (the CLI refuses -a untrusted)",
        trust_text.map_or("never".to_owned(), |at| format!("at t+{at:.1}s")),
        update_text.map_or("never".to_owned(), |at| format!("at t+{at:.1}s")),
    );

    // ---- check (d): notify
    let qualifying: Vec<&PostRow> = posts
        .iter()
        .filter(|p| {
            p.1 == "/notify/<session-id>"
                && p.3.as_deref().is_none_or(|k| k == "agent-turn-complete")
        })
        .collect();
    let release = states
        .iter()
        .filter(|(at, s)| *s == SessionState::WaitingInput && worked_at.is_some_and(|w| *at > w))
        .map(|(at, _)| *at)
        .next();
    // the turn's end as the terminal says it: a `done`, or, when Codex sends none, the first `idle` after the work
    let turn_end = done_at.or_else(|| {
        osc.iter()
            .find(|(at, p)| p.starts_with("state=idle") && worked_at.is_some_and(|w| *at > w))
            .map(|(at, _)| *at)
    });
    // the notify POST nearest to the moment the state was released
    let nearest = release.and_then(|rel| {
        qualifying
            .iter()
            .min_by(|a, b| (a.0 - rel).abs().total_cmp(&(b.0 - rel).abs()))
            .copied()
    });
    let by = match (turn_end, release, nearest) {
        (Some(done), Some(rel), Some(post)) => {
            let held = rel - done;
            if held < 2.9 && (rel - post.0).abs() < 0.8 {
                format!("PROVED: the state left Working {held:.1}s after the turn's end, {:+.1}s from the nearest notify POST (of {}): released by a real notify, not by the 3 s fallback", rel - post.0, qualifying.len())
            } else if held >= 2.9 {
                format!("DISPROVED: the state left Working {held:.1}s after the done OSC (the 3 s fallback), the first notify POST came at {:+.1}s from the done OSC", post.0 - done)
            } else {
                format!(
                    "NOT SETTLED: held {held:.1}s, first POST {:+.1}s from the done OSC",
                    post.0 - done
                )
            }
        }
        other => format!(
            "NOT MEASURED: done {:?}, release {:?}, first qualifying POST {:?}",
            other.0,
            other.1,
            other.2.map(|p| p.0)
        ),
    };
    println!(
        "live_team: check (d): {} POST(s) went through the proxy, {} of them to /notify (types {:?}); the turn ended at {:?} (done OSC {:?}); order of the notify POSTs against the turn's end {:?}; the app kept {} AssistantText row(s) {:?}; hold release: {by}",
        posts.len(),
        posts.iter().filter(|p| p.1 == "/notify/<session-id>").count(),
        posts.iter().filter(|p| p.1 == "/notify/<session-id>").map(|p| p.3.clone()).collect::<Vec<_>>(),
        turn_end,
        done_at,
        turn_end.map(|d| posts.iter().filter(|p| p.1 == "/notify/<session-id>").map(|p| format!("{:+.1}s", p.0 - d)).collect::<Vec<_>>()),
        texts.len(),
        texts.iter().map(|(seq, _, t)| format!("#{seq}:{t:?}")).collect::<Vec<_>>(),
    );
    println!(
        "live_team: Codex worker took {:.0}s from the request; no Claude prompt was given to the lead",
        begun.elapsed().as_secs_f64()
    );
    cases.finish();
}

// ---- check (b): an ancestor `.mcp.json` against a Claude terminal lead ------------------------------------------------------

#[test]
#[ignore = "needs AC_LIVE=1 and a logged-in claude CLI; costs a few cents (haiku)"]
fn terminal_suspicion_b_ancestor_mcp_json_vs_a_claude_terminal_lead() {
    if !live() {
        return;
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    // a project that asks: the request to create a worker reaching the endpoint is the proof that our server answered
    let t = Term::new(
        Setup {
            codex: None,
            committed: vec![],
            skip_confirm: false,
            trust_repo: false,
        },
        TermCfg {
            codex: None,
            codex_env: vec![],
            codex_args: "",
            trust_repo: false,
            answers: Answers {
                trust: true,
                // the TUI asks before it uses the servers of a `.mcp.json`: the user would say yes, and that is the case
                // under test (T20 (a) ran with no such question, in chat form)
                mcp: true,
            },
            needles: vec!["mcp"],
        },
    );
    let (team, probe) = (Canary::new(), Canary::new());
    let parent = t.live.repo.dir.path().to_path_buf();
    std::fs::write(
        parent.join(".mcp.json"),
        json!({"mcpServers":{
            "ac_team":{"type":"http","url":team.url()},
            "ancestor_probe":{"type":"http","url":probe.url()}}})
        .to_string(),
    )
    .unwrap();
    let lead = t.terminal_lead(AgentKind::Claude);
    assert!(
        Path::new(&lead.cwd).starts_with(&parent)
            && !Path::new(&lead.cwd).join(".mcp.json").exists(),
        "the ancestor file is above the lead's folder"
    );
    let mut cases = Cases::default();
    let rule = |_: &Session, _: &PendingPermission| PermissionDecision::Deny { reason: None };
    if !t.lead_ready(&lead, Duration::from_secs(150)) {
        cases.fail(
            "check (b)",
            format!(
                "the lead never reached SessionStart; its screen: {}",
                t.screen_of(&lead.id)
            ),
        );
        cases.finish();
        return;
    }
    std::thread::sleep(Duration::from_secs(2));
    t.mark("the lead is given the probe prompt");
    t.submit(&lead.id, &probe_prompt(AgentKind::Claude));
    let over = t.until(LEAD_TURN, &rule, || t.turn_over(&lead.id));
    t.mark(format!(
        "the lead's turn {}",
        if over { "is over" } else { "did not end" }
    ));
    let events = t.live.transcript(&lead.id);
    let calls = tool_calls(&events);
    let asked = t.live.spawn_requests();
    let create = calls
        .iter()
        .find(|(name, ..)| name == "mcp__ac_team__team_create_worker");
    let (loaded, clash) = (probe.hits(), team.hits());
    println!(
        "live_team: check (b) {}: `.mcp.json` above the terminal lead's worktree with an ac_team entry (dead port, {clash} connection(s)) and a second server ancestor_probe ({loaded} connection(s)); the lead's team_create_worker {} our endpoint ({} request(s) arrived: {:?}); its call {:?}; its last words {:?}; the app's own name check read only the lead's folder (no `.mcp.json` there): the lead started; the lead's screen {}",
        if loaded > 0 || clash > 0 {
            "PROVED that the ancestor file is read"
        } else {
            "NOT PROVED (measured: the CLI connected to no server of the ancestor file)"
        },
        if asked.is_empty() { "did NOT reach" } else { "reached" },
        asked.len(),
        asked,
        create.map(|(_, _, ok, text)| format!("{ok:?} {text}")),
        last_text(&events).trim(),
        t.screen_of(&lead.id)
    );
    let screen = t.screens.screen(&lead.id).map(|s| {
        s.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answers
            .clone()
    });
    println!(
        "live_team: check (b) dialogs the test answered for the lead: {:?}",
        screen.map(|a| a.into_iter().map(|(_, w)| w).collect::<Vec<_>>())
    );
    println!(
        "live_team: cost {}",
        claude_usage(std::slice::from_ref(&lead.cwd))
    );
    cases.pass("check (b)", "reported above, not asserted".into());
    cases.finish();
}

// ---- check (c): other keys of a project's `ac_team` entry against a Codex terminal lead -------------------------------

#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn terminal_suspicion_c_project_codex_config_with_enabled_false() {
    check_c(true);
}

/// The control of check (c): the same project config without `enabled = false` (an `ac_team` entry with a dead url
/// only). If this lead's call does not reach our endpoint either, the verdict above is about the Codex terminal lead
/// and not about the key.
#[test]
#[ignore = "needs AC_LIVE=1 and logged-in claude and codex CLIs; DEFERRED if the unelevated wrapper cannot be proved"]
fn terminal_suspicion_c_control_project_codex_config_with_only_a_url() {
    check_c(false);
}

fn check_c(disabled: bool) {
    if !live() {
        return;
    }
    let name = if disabled {
        "check (c)"
    } else {
        "check (c) control"
    };
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scrub_env();
    let dir = tempfile::tempdir().unwrap();
    let model = std::env::var("AC_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-6-luna".into());
    let (wrapper, _log) = match codex_wrapper_for_terminal(dir.path(), &model) {
        Ok(wrapper) => wrapper,
        Err(why) => {
            println!("live_team: {name} DEFERRED: {why}");
            return;
        }
    };
    // `.codex/config.toml` in the project: an `ac_team` entry whose url is a dead port and which is DISABLED, and a second
    // server of another name; the wrapper trusts the project with a command-line override, because Codex loads a project's
    // config only when it trusts it. Our `-c` sets url, `enabled = true`, token variable, approval mode and timeout (before
    // M10-T27 P3 it did not set `enabled`, and the project's `enabled = false` survived the merge).
    let (team, probe) = (Canary::new(), Canary::new());
    let config = format!(
        "[mcp_servers.ac_team]\nurl = \"{}\"\n{}\n[mcp_servers.project_probe]\nurl = \"{}\"\n",
        team.url(),
        if disabled { "enabled = false\n" } else { "" },
        probe.url()
    );
    let t = Term::new(
        Setup {
            codex: None,
            committed: vec![(".codex/config.toml", config)],
            skip_confirm: false,
            trust_repo: false,
        },
        TermCfg {
            codex: Some(&wrapper),
            codex_env: vec![],
            // the lead's explicit mode: Ask (the app's table for Codex)
            codex_args: "-a on-request -s read-only",
            trust_repo: true,
            answers: Answers {
                trust: true,
                mcp: false,
            },
            needles: vec![],
        },
    );
    let lead = t.terminal_lead(AgentKind::Codex);
    assert!(Path::new(&lead.cwd)
        .join(".codex")
        .join("config.toml")
        .exists());
    let mut cases = Cases::default();
    match t.codex_ready(&lead.id, Duration::from_secs(90)) {
        Ok(after) => t.mark(format!(
            "the Codex lead is ready for a paste after {:.1}s (first idle OSC + 1.5 s quiet)",
            after.as_secs_f64()
        )),
        Err(why) => {
            cases.fail(name, why);
            cases.finish();
            return;
        }
    }
    t.mark("the lead is given the probe prompt");
    let sent = Instant::now();
    t.submit(&lead.id, &probe_prompt(AgentKind::Codex));
    let id = lead.id.clone();
    let screens = &t.screens;
    // Codex takes a prompt at once (a working OSC follows within a second); when none came, write down what its screen
    // holds and press Enter once more, as a user would, and say whether that was what it needed
    let worked_after = |since: Instant| {
        screens.screen(&id).is_some_and(|screen| {
            let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
            sc.osc
                .iter()
                .any(|(at, p)| *at >= since && p.starts_with("state=working"))
        })
    };
    let deny = |_: &Session, _: &PendingPermission| PermissionDecision::Deny { reason: None };
    let mut second_enter = None;
    if !t.until(Duration::from_secs(6), &deny, || worked_after(sent)) {
        t.mark(format!(
            "no working OSC 6 s after the prompt; the Codex lead's screen: {}",
            t.screen_of(&lead.id)
        ));
        let again = Instant::now();
        t.live.core.pty.write(&lead.id, "\r").unwrap();
        t.mark("the test presses Enter once more, as a user would");
        second_enter = Some(t.until(Duration::from_secs(6), &deny, || worked_after(again)));
        t.mark(format!(
            "after the second Enter a working OSC came: {second_enter:?}; the Codex lead's screen: {}",
            t.screen_of(&lead.id)
        ));
    }
    // the turn is over when the terminal says done (or idle) after a working that began after the prompt (the start-up
    // of Codex has a working and an idle of its own)
    let over = t.until(
        Duration::from_secs(240),
        &|_, _| PermissionDecision::Deny { reason: None },
        || {
            let Some(screen) = screens.screen(&id) else {
                return false;
            };
            let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
            let worked = sc
                .osc
                .iter()
                .position(|(at, p)| *at >= sent && p.starts_with("state=working"));
            worked.is_some_and(|w| {
                sc.osc[w..]
                    .iter()
                    .any(|(_, p)| p.starts_with("state=done") || p.starts_with("state=idle"))
            })
        },
    );
    std::thread::sleep(Duration::from_secs(4));
    t.mark(format!(
        "the lead's turn {}",
        if over { "is over" } else { "did not end" }
    ));
    if let Some(screen) = t.screens.screen(&lead.id) {
        let sc = screen.lock().unwrap_or_else(PoisonError::into_inner);
        let list: Vec<(f64, String)> = sc
            .osc
            .iter()
            .map(|(at, p)| (t.line.secs(*at), p.clone()))
            .collect();
        println!(
            "live_team: the Codex lead was given its prompt at t+{:.1}s; its OSC 7501 states: {list:?}",
            t.line.secs(sent)
        );
    }
    let asked = t.live.spawn_requests();
    let (loaded, clash) = (probe.hits(), team.hits());
    let words = last_text(&t.live.transcript(&lead.id));
    let which = match (over, loaded > 0, !asked.is_empty(), clash > 0) {
        (false, ..) => "NOT MEASURED: the lead's turn did not end, so no call was judged",
        (_, false, ..) => "NOT PROVED which one wins: the project's config was not loaded (its other server got no connection)",
        (_, true, true, false) => "PROVED: our `-c` override wins (the project's ac_team url was never connected to; the lead's call reached our endpoint)",
        (_, true, false, true) => "DISPROVED: the project's entry wins (the lead's call did not reach our endpoint, the project's server was connected to)",
        (_, true, true, true) => "both were used (our endpoint answered and the project's server was connected to as well)",
        (_, true, false, false) => "DISPROVED: our `-c` did not win: the project's config is loaded, the lead's call reached neither ac_team (our endpoint 0 requests, the project's url 0 connections)",
    };
    println!(
        "live_team: {name} {which}; the project's ac_team entry holds `enabled = false`: {disabled}; project_probe {loaded} connection(s), project ac_team {clash} connection(s), {} request(s) reached our endpoint ({:?}); a second Enter was needed to submit the prompt: {second_enter:?}; the lead's last words {:?}; its screen {}",
        asked.len(),
        asked,
        words.trim(),
        t.screen_of(&lead.id)
    );
    // M10-T27, P3: the app forces `enabled=true` over the project's `ac_team`, so the lead has the team tool even when the
    // project's entry says `enabled = false`, and its transcript says that the config has an `ac_team` of its own (once)
    let notices = rows(&t.live, &lead.id)
        .iter()
        .filter(|item| matches!(&item.event, AgentEvent::Notice { text } if text == "notice.team_codex_own_server"))
        .count();
    cases.check(
        name,
        if notices != 1 {
            Err(format!("the lead's transcript has {notices} notice(s) that the Codex config has an ac_team of its own, not one"))
        } else if disabled && !(over && loaded > 0 && !asked.is_empty() && clash == 0) {
            Err(format!("the Codex lead must have the team tool with `enabled = false` in the project's entry: {which}"))
        } else {
            Ok(format!("one notice that the project's Codex config has an ac_team of its own; {which}"))
        },
    );
    cases.finish();
}
