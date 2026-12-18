//! S-AC-2: one account choice per provider drives every process Termplex starts. Each row of the matrix starts a spawn
//! path on the fake agent (`fake-agent`, never a real CLI); the fake agent writes `AC_FAKE_ENV_JSON`, the login folders it
//! was started on, and each cell checks that the folder is the column's. The folders are temp folders the test made, and
//! nothing reads or writes them.
#![cfg(windows)]

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ac_core::{
    error::ErrorCode,
    events::RecordingSink,
    ledger::DEFAULT_LEDGER_TEMPLATE,
    model::*,
    settings_blocks::{source_control::RecipeAgent, TeamSettings},
    team::mcp::{CreateWorkerArgs, TeamOps},
    testing::{temp_dir, TestDir, TestRepo},
    Core,
};
use serde_json::Value;

/// Every shipped file that starts a `claude` or `codex` process, with the rows of this matrix that start it. The source
/// guard `every_cli_spawn_is_in_the_account_matrix` fails when the files that call `find_cli`, `pty_program` or
/// `LineProcess::spawn` are not exactly these. A file with no row starts its CLI on one named folder, never on the choice.
const SPAWN_PATHS: &[(&str, &[Row])] = &[
    (
        "crates/ac-core/src/agents/claude.rs",
        &[
            Row::ChatClaude,
            Row::ChatRestart,
            Row::ChatWake,
            Row::TeamWorker,
        ],
    ),
    (
        "crates/ac-core/src/agents/codex.rs",
        &[Row::ChatCodex, Row::TeamWorkerCodex],
    ),
    (
        "crates/ac-core/src/sessions/terminal.rs",
        &[
            Row::TerminalClaude,
            Row::TerminalCodex,
            Row::PlusInWorktree,
            Row::PlusInWorktreeCodex,
            Row::TerminalWake,
        ],
    ),
    (
        "crates/ac-core/src/commit_message.rs",
        &[Row::FirstPrompt, Row::CommitMessage],
    ),
    ("crates/ac-core/src/ledger/draft.rs", &[Row::LedgerDraft]),
    // `claude` / `codex` typed in a terminal: the wrapper runs the CLI this file finds (M30-T03b)
    (
        "crates/ac-core/src/shell_wrappers.rs",
        &[Row::TerminalTab, Row::ChatShell],
    ),
    ("crates/ac-core/src/account_scan.rs", &SCAN_ROWS),
    // the status check of one account's folder (`auth::check`)
    ("crates/ac-core/src/auth.rs", &[]),
    // the sign-in, only in a folder Termplex made (S-AC-14)
    ("crates/ac-core/src/login.rs", &[]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    ChatClaude,
    ChatCodex,
    ChatRestart,
    ChatWake,
    TerminalClaude,
    TerminalCodex,
    PlusInWorktree,
    PlusInWorktreeCodex,
    TeamWorker,
    TeamWorkerCodex,
    FirstPrompt,
    CommitMessage,
    LedgerDraft,
    /// a Claude terminal session started on another choice, then slept and started again on this one (S-AC-16)
    TerminalWake,
    /// `claude` typed in a terminal tab (cmd), through the wrapper
    TerminalTab,
    /// `claude` typed in a chat session's shell (the default shell), through the wrapper
    ChatShell,
    ScanClaude,
    ScanCodex,
}

const SCAN_ROWS: [Row; 2] = [Row::ScanClaude, Row::ScanCodex];

/// The rows of `account_matrix_a_terminal_tab_and_the_chat_shell_follow_the_choice`: a shell runs on, then switches.
const SHELL_ROWS: [Row; 2] = [Row::TerminalTab, Row::ChatShell];

const ROWS: [Row; 14] = [
    Row::ChatClaude,
    Row::ChatCodex,
    Row::ChatRestart,
    Row::ChatWake,
    Row::TerminalClaude,
    Row::TerminalCodex,
    Row::PlusInWorktree,
    Row::PlusInWorktreeCodex,
    Row::TeamWorker,
    Row::TeamWorkerCodex,
    Row::FirstPrompt,
    Row::CommitMessage,
    Row::LedgerDraft,
    Row::TerminalWake,
];

/// The rows that launch twice, on another choice and then on the column's: what a switch does to a conversation (S-AC-16).
const SWITCH_ROWS: [Row; 3] = [Row::ChatRestart, Row::ChatWake, Row::TerminalWake];

/// The conversation the first launch of a chat row made (the fake agent reports none of its own).
const CONVERSATION: &str = "conversation-of-the-first-launch";

impl Row {
    fn provider(self) -> Provider {
        match self {
            Row::ChatCodex
            | Row::TerminalCodex
            | Row::PlusInWorktreeCodex
            | Row::TeamWorkerCodex
            | Row::ScanCodex => Provider::Codex,
            _ => Provider::Claude,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    SystemDefault,
    A,
    B,
}

const COLUMNS: [Column; 3] = [Column::SystemDefault, Column::A, Column::B];

impl Column {
    /// Another column: where a restart or a wake was started before the choice moved to this one.
    fn before(self) -> Column {
        match self {
            Column::SystemDefault => Column::B,
            Column::A => Column::SystemDefault,
            Column::B => Column::A,
        }
    }

    /// An account the session row names that is not this column's: the helpers must not read it.
    fn other(self) -> Column {
        match self {
            Column::A => Column::B,
            _ => Column::A,
        }
    }
}

/// The only row of the Claude replay: it waits for an interrupt that never comes, so the process lives until the app
/// ends it.
const GATE: &str =
    r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#;

struct Matrix {
    core: Core,
    folder_project: Project,
    repo_project: Project,
    env_json: PathBuf,
    /// The fake agent's arguments (`AC_FAKE_ARGS_LOG`), as `env_json`.
    args_json: PathBuf,
    /// The conversation a switch row's first launch made: what its second launch resumes when history is shared.
    first_conversation: std::cell::RefCell<Option<String>>,
    /// Every launch of the next rows must be refused: a short wait that must find no fake agent (S-AC-17).
    refusing: std::cell::Cell<bool>,
    /// What the row's last launch answered (its `Result`, as text), for a refusal's code.
    outcome: std::cell::RefCell<String>,
    /// The launch settings' own login folders: what System default runs on here.
    system: [PathBuf; 2],
    claude: [Account; 2],
    codex: [Account; 2],
    _repo: TestRepo,
    _work: TestDir,
    data: TestDir,
}

fn index(provider: Provider) -> usize {
    match provider {
        Provider::Claude => 0,
        Provider::Codex => 1,
    }
}

impl Matrix {
    fn new() -> Matrix {
        let data = temp_dir();
        let work = temp_dir();
        let core = Core::open(data.path(), RecordingSink::new()).unwrap();
        let repo = TestRepo::new();
        let folder_project = core
            .projects
            .add(AddProjectInput {
                path: work.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let repo_project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into_owned(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let mut config = repo_project.config.clone();
        config.ticket_pattern = Some(r"TICKET-\d+".into());
        config.ledger = Some(LedgerConfig {
            path: "docs/LEDGER.md".into(),
            template: DEFAULT_LEDGER_TEMPLATE.into(),
        });
        config.workflow.team_skip_spawn_confirm = true;
        let repo_project = core
            .projects
            .update(
                &repo_project.id,
                ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();
        let folder = |parent: &str, name: &str| {
            let dir = data.path().join(parent).join(name);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        };
        // where Termplex makes an account's folder, so that a terminal's wrapper can name it (M30-T03b); signed in: its
        // login file is there (S-AC-17 looks for it by name only), empty, as nothing ever reads it
        let account = |provider, name: &str| {
            let dir = folder("accounts", name);
            std::fs::write(dir.join(login_file(provider)), "").unwrap();
            core.accounts
                .add(provider, name, Some(&dir.to_string_lossy()))
                .unwrap()
        };
        let claude = [
            account(Provider::Claude, "claude-a"),
            account(Provider::Claude, "claude-b"),
        ];
        let codex = [
            account(Provider::Codex, "codex-a"),
            account(Provider::Codex, "codex-b"),
        ];
        let system = [
            folder("logins", "system-claude"),
            folder("logins", "system-codex"),
        ];
        std::fs::write(data.path().join("gate.jsonl"), GATE).unwrap();
        let fake = env!("CARGO_BIN_EXE_fake-agent").to_owned();
        let mut source_control = core.settings.get().unwrap().source_control;
        source_control.ai_enabled = true;
        source_control.auto_rename_branch = true;
        source_control.recipes.commit_message.agent = RecipeAgent::Claude;
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(fake.clone())),
                codex_path: Some(Some(fake)),
                source_control: Some(source_control),
                // the limits are the product's; the machine that runs the tests may be short of RAM or disk
                team: Some(TeamSettings {
                    max_workers_per_session: 4,
                    max_workers_global: 8,
                    min_free_ram_mb: 0,
                    min_free_disk_gb: 0,
                    token_budget: 0,
                }),
                ..Default::default()
            })
            .unwrap();
        core.team.set_confirm_wait(Duration::from_secs(5));
        let matrix = Matrix {
            env_json: data.path().join("env.json"),
            args_json: data.path().join("args.json"),
            first_conversation: Default::default(),
            refusing: Default::default(),
            outcome: Default::default(),
            core,
            folder_project,
            repo_project,
            system,
            claude,
            codex,
            _repo: repo,
            _work: work,
            data,
        };
        matrix.choose(Column::SystemDefault, false);
        matrix
    }

    fn account(&self, provider: Provider, column: Column) -> Option<&Account> {
        let accounts = match provider {
            Provider::Claude => &self.claude,
            Provider::Codex => &self.codex,
        };
        match column {
            Column::SystemDefault => None,
            Column::A => Some(&accounts[0]),
            Column::B => Some(&accounts[1]),
        }
    }

    /// The folder a launch of `provider` must name in `column`.
    fn expected(&self, provider: Provider, column: Column) -> String {
        match self.account(provider, column) {
            Some(account) => account.config_dir.clone().unwrap(),
            None => self.system[index(provider)].to_string_lossy().into_owned(),
        }
    }

    /// Removes the login file from the column's account folders: the account is signed out (S-AC-17).
    fn sign_out(&self, column: Column) {
        for provider in [Provider::Claude, Provider::Codex] {
            let dir = PathBuf::from(self.expected(provider, column));
            std::fs::remove_file(dir.join(login_file(provider))).unwrap();
        }
    }

    /// Selects the column's account for both providers. The launch settings name the fake agent's files, and on System
    /// default (or when `override_folders`) the launch settings' own login folders too.
    fn choose(&self, column: Column, override_folders: bool) {
        for provider in [Provider::Claude, Provider::Codex] {
            self.core
                .accounts
                .select(
                    provider,
                    self.account(provider, column).map(|a| a.id.as_str()),
                )
                .unwrap();
        }
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/protocol");
        let mut launch = self.core.settings.get().unwrap().agents_launch;
        let folders = override_folders || column == Column::SystemDefault;
        let env = |fixture: PathBuf, variable: &str, folder: &Path| {
            let mut env = vec![
                (
                    "AC_FAKE_FIXTURE".to_owned(),
                    fixture.to_string_lossy().into_owned(),
                ),
                (
                    "AC_FAKE_ENV_JSON".to_owned(),
                    self.env_json.to_string_lossy().into_owned(),
                ),
                (
                    "AC_FAKE_ARGS_LOG".to_owned(),
                    self.args_json.to_string_lossy().into_owned(),
                ),
            ];
            if folders {
                env.push((variable.to_owned(), folder.to_string_lossy().into_owned()));
            }
            env
        };
        launch.claude.env = env(
            self.data.path().join("gate.jsonl"),
            "CLAUDE_CONFIG_DIR",
            &self.system[0],
        );
        launch.codex.env = env(
            fixtures.join("codex-app-server-turn.jsonl"),
            "CODEX_HOME",
            &self.system[1],
        );
        self.core
            .settings
            .set(SettingsPatch {
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
    }

    fn session(&self, repo: bool, agent: AgentKind, mode: SessionMode, name: &str) -> Session {
        self.create(CreateSessionInput {
            project_id: if repo {
                self.repo_project.id.clone()
            } else {
                self.folder_project.id.clone()
            },
            name: Some(name.into()),
            agent,
            mode,
            ..Default::default()
        })
    }

    fn create(&self, input: CreateSessionInput) -> Session {
        self.core.create_session(input).unwrap()
    }

    /// What the next fake agent reported: `None` when none started within `wait`. The report is taken away, so the next
    /// launch can be told from this one.
    fn take_launch(&self, wait: Duration) -> Option<Value> {
        let start = Instant::now();
        while !self.env_json.exists() {
            if start.elapsed() > wait {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = std::fs::read_to_string(&self.env_json).unwrap();
        std::fs::remove_file(&self.env_json).unwrap();
        Some(serde_json::from_str(&text).unwrap())
    }

    fn launched(&self) -> Option<Value> {
        self.take_launch(Duration::from_secs(20))
    }

    /// The arguments of the agent that just started (a helper writes none): taken away, as `take_launch`.
    fn take_args(&self) -> Vec<String> {
        let text = wait_for_file(&self.args_json, "the fake agent's arguments");
        std::fs::remove_file(&self.args_json).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn block_on<T>(&self, future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn stop(&self, id: &str) {
        let _ = self.core.sleep_session(id);
    }

    /// The branch-name helper runs at a session's first message only in the first prompt's row: in any other row its
    /// report would be taken for the agent's.
    fn name_branches(&self, on: bool) {
        let mut source_control = self.core.settings.get().unwrap().source_control;
        source_control.recipes.branch_name.agent = if on {
            RecipeAgent::Claude
        } else {
            RecipeAgent::None
        };
        self.core
            .settings
            .set(SettingsPatch {
                source_control: Some(source_control),
                ..Default::default()
            })
            .unwrap();
    }

    /// Starts `row` with the choice on `column` and answers what its fake agent reported (`None`: nothing started).
    fn run(&self, row: Row, column: Column, overridden: bool) -> Option<Value> {
        let name = format!(
            "{row:?} {column:?}{}",
            if overridden { " overridden" } else { "" }
        );
        let _ = std::fs::remove_file(&self.env_json);
        let _ = std::fs::remove_file(&self.args_json);
        self.first_conversation.replace(None);
        self.outcome.replace(String::new());
        match row {
            Row::ChatClaude | Row::ChatCodex => {
                let agent = match row {
                    Row::ChatClaude => AgentKind::Claude,
                    _ => AgentKind::Codex,
                };
                let session = self.session(false, agent, SessionMode::Chat, &name);
                let sent = self.core.chat.send(&session.id, "hello", vec![], false);
                let launch = self.wait_unless(overridden);
                eprintln!("{name}: send {sent:?}");
                self.outcome.replace(format!("{sent:?}"));
                self.stop(&session.id);
                launch
            }
            Row::ChatRestart | Row::ChatWake => {
                // The agent started on another choice; the restart or the wake reads the choice again.
                self.choose(column.before(), false);
                let session = self.session(false, AgentKind::Claude, SessionMode::Chat, &name);
                self.core
                    .chat
                    .send(&session.id, "hello", vec![], false)
                    .unwrap();
                let first = self.launched();
                assert!(first.is_some(), "{name}: the first start");
                self.take_args();
                // the conversation the agent reported on the first launch
                self.core
                    .sessions
                    .set_agent_ref(&session.id, CONVERSATION)
                    .unwrap();
                self.first_conversation.replace(Some(CONVERSATION.into()));
                self.choose(column, overridden);
                let again = if row == Row::ChatRestart {
                    self.core.chat.restart(&session.id).map(|_| ())
                } else {
                    self.stop(&session.id);
                    self.core
                        .chat
                        .send(&session.id, "again", vec![], false)
                        .map(|_| ())
                };
                let launch = self.wait_for_switch(overridden);
                eprintln!("{name}: {again:?}");
                self.outcome.replace(format!("{again:?}"));
                self.stop(&session.id);
                launch
            }
            Row::TerminalClaude | Row::TerminalCodex => {
                let agent = match row {
                    Row::TerminalClaude => AgentKind::Claude,
                    _ => AgentKind::Codex,
                };
                let created = self.core.create_session(CreateSessionInput {
                    project_id: self.folder_project.id.clone(),
                    name: Some(name.clone()),
                    agent,
                    mode: SessionMode::Terminal,
                    ..Default::default()
                });
                let launch = self.wait_unless(overridden);
                // a terminal's start that fails is told in its transcript
                self.outcome.replace(match &created {
                    Ok(session) => self.last_item(&session.id),
                    Err(error) => format!("{error:?}"),
                });
                if let Ok(session) = created {
                    self.stop(&session.id);
                }
                launch
            }
            Row::TerminalWake => {
                self.choose(column.before(), false);
                let session = self.session(false, AgentKind::Claude, SessionMode::Terminal, &name);
                assert!(self.launched().is_some(), "{name}: the first start");
                // the conversation the first start named, and its transcript as the CLI writes it into the store
                let first = value_of(&self.take_args(), "--session-id");
                if let Some(id) = &first {
                    let transcript = self.system[0].join("projects").join("matrix");
                    std::fs::create_dir_all(&transcript).unwrap();
                    std::fs::write(transcript.join(format!("{id}.jsonl")), "{}\n").unwrap();
                }
                self.first_conversation.replace(first);
                self.stop(&session.id);
                // a sleep does not wait for the PTY to end; a start before then is refused
                wait_for(
                    || !self.core.pty.is_alive(&session.id),
                    "the terminal's PTY ended",
                );
                self.choose(column, overridden);
                let again = self.core.wake_session(&session.id);
                let launch = self.wait_for_switch(overridden);
                let again = again.map(|s| s.state);
                eprintln!("{name}: {again:?}");
                self.outcome.replace(format!("{again:?}"));
                self.stop(&session.id);
                launch
            }
            Row::PlusInWorktree | Row::PlusInWorktreeCodex => {
                // "+" in the worktree of a session that is already there
                let first = self.session(true, AgentKind::Blank, SessionMode::Chat, &name);
                let created = self.core.create_session(CreateSessionInput {
                    project_id: self.repo_project.id.clone(),
                    worktree_id: first.worktree.as_ref().map(|w| w.id.clone()),
                    agent: if row == Row::PlusInWorktree {
                        AgentKind::Claude
                    } else {
                        AgentKind::Codex
                    },
                    mode: SessionMode::Terminal,
                    ..Default::default()
                });
                let launch = self.wait_unless(overridden);
                // a terminal's start that fails is told in its transcript
                self.outcome.replace(match &created {
                    Ok(session) => self.last_item(&session.id),
                    Err(error) => format!("{error:?}"),
                });
                if let Ok(session) = created {
                    self.stop(&session.id);
                }
                launch
            }
            Row::TeamWorker | Row::TeamWorkerCodex => {
                let agent = if row == Row::TeamWorker {
                    AgentKind::Claude
                } else {
                    AgentKind::Codex
                };
                let lead = self.create(CreateSessionInput {
                    project_id: self.repo_project.id.clone(),
                    team: Some(true),
                    name: Some(name.clone()),
                    agent,
                    ..Default::default()
                });
                let reply = self.core.team.create_worker(
                    &lead.id,
                    CreateWorkerArgs {
                        title: "Matrix".into(),
                        agent,
                        task: "Report the login folder.".into(),
                        edit: false,
                    },
                );
                let launch = self.wait_unless(overridden);
                eprintln!("{name}: {reply:?}");
                // a worker needs its lead, which runs on the same choice
                self.outcome
                    .replace(format!("{reply:?} lead: {}", self.last_item(&lead.id)));
                let _ = self.core.team.stop_all(&lead.id);
                launch
            }
            Row::FirstPrompt | Row::CommitMessage | Row::LedgerDraft => {
                // The session row names another account than the choice (its last launch was elsewhere): a helper
                // follows the choice, never the row. The first prompt names a branch only of a session the app named.
                let session = self.create(CreateSessionInput {
                    project_id: self.repo_project.id.clone(),
                    name: (row != Row::FirstPrompt).then(|| format!("TICKET-12 {name}")),
                    agent: AgentKind::Claude,
                    mode: SessionMode::Chat,
                    ..Default::default()
                });
                let other = self.account(Provider::Claude, column.other()).unwrap();
                self.core
                    .sessions
                    .bind_launch_account(&session.id, Some(other), false)
                    .unwrap();
                match row {
                    Row::FirstPrompt => {
                        self.name_branches(true);
                        let named = self
                            .core
                            .sessions
                            .rename_from_first_message(&session.id, "fix the login page");
                        self.name_branches(false);
                        eprintln!("{name}: {named:?}");
                        self.outcome.replace(format!("{named:?}"));
                    }
                    Row::CommitMessage => {
                        let message = self.block_on(self.core.commit_message_suggest(&session.id));
                        eprintln!("{name}: {message:?}");
                        self.outcome.replace(format!("{message:?}"));
                    }
                    _ => {
                        let draft = self.block_on(self.core.ledger.draft(&session.id, false));
                        let draft = draft.map(|d| (d.source, d.note));
                        eprintln!("{name}: {draft:?}");
                        self.outcome.replace(format!("{draft:?}"));
                    }
                }
                self.take_launch(Duration::from_secs(if overridden || self.refusing.get() {
                    1
                } else {
                    10
                }))
            }
            Row::ScanClaude | Row::ScanCodex => {
                unreachable!("scan rows run together in accounts_scan")
            }
            Row::TerminalTab | Row::ChatShell => {
                unreachable!("{row:?} runs in account_matrix_a_terminal_tab_and_the_chat_shell_follow_the_choice")
            }
        }
    }

    /// The last item of a session's transcript, as text: where a start that failed says why.
    fn last_item(&self, id: &str) -> String {
        format!("{:?}", self.core.sessions.transcript_tail(id, 1))
    }

    fn wait_for_switch(&self, overridden: bool) -> Option<Value> {
        let launch = self.wait_unless(overridden)?;
        // The fake publishes its environment first. Stopping it now can lose the resume arguments.
        wait_for(|| self.args_json.exists(), "the fake agent's arguments");
        Some(launch)
    }

    /// The report of the launch the row just made; when the launch settings override a managed account, a short wait
    /// that must find none.
    fn wait_unless(&self, overridden: bool) -> Option<Value> {
        if overridden || self.refusing.get() {
            self.take_launch(Duration::from_secs(2))
        } else {
            self.launched()
        }
    }
}

impl Drop for Matrix {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

fn value_of(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

/// The login file of an account folder, which the launch guard finds by name (S-AC-17).
fn login_file(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
    }
}

fn variable(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

// S-AC-2
#[test]
fn account_matrix_every_agent_and_helper_uses_the_choice() {
    let m = Matrix::new();
    let mut wrong = Vec::new();
    for column in COLUMNS {
        for row in ROWS {
            m.choose(column, false);
            let provider = row.provider();
            let want = m.expected(provider, column);
            match m.run(row, column, false) {
                None => wrong.push(format!("{row:?} on {column:?}: no fake agent started")),
                Some(env) => {
                    let got = env[variable(provider)].as_str().map(str::to_owned);
                    if got.as_deref() != Some(want.as_str()) {
                        wrong.push(format!("{row:?} on {column:?}: {got:?}, want {want:?}"));
                    }
                }
            }
        }
    }
    // A launch setting that names a login folder never moves a managed account's launch to it: the launch is refused,
    // and no fake agent starts.
    for row in [
        Row::ChatClaude,
        Row::ChatCodex,
        Row::TerminalClaude,
        Row::TerminalCodex,
        Row::FirstPrompt,
        Row::CommitMessage,
        Row::LedgerDraft,
    ] {
        m.choose(Column::A, true);
        if let Some(env) = m.run(row, Column::A, true) {
            wrong.push(format!(
                "{row:?} on A with the launch settings' folder: started on {}",
                env[variable(row.provider())]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// S-AC-16: with every account's history shared into System default's folder, a launch after a switch (a chat's restart,
// a chat's wake, a Claude terminal's next start) runs on the new choice and resumes the conversation of the launch before
// it, whichever column it comes from.
#[test]
fn account_matrix_a_launch_after_a_switch_resumes_the_conversation() {
    let m = Matrix::new();
    m.core
        .accounts
        .set_primary_for_test(Provider::Claude, m.system[0].clone());
    m.core
        .accounts
        .set_primary_for_test(Provider::Codex, m.system[1].clone());
    m.core.share_account_history().unwrap();
    let mut wrong = Vec::new();
    for column in COLUMNS {
        for row in SWITCH_ROWS {
            m.choose(column, false);
            let want = m.expected(Provider::Claude, column);
            let Some(env) = m.run(row, column, false) else {
                wrong.push(format!("{row:?} on {column:?}: no fake agent started"));
                continue;
            };
            if env["claude"].as_str() != Some(want.as_str()) {
                wrong.push(format!(
                    "{row:?} on {column:?}: on {}, want {want:?}",
                    env["claude"]
                ));
            }
            let args = m.take_args();
            match m.first_conversation.borrow().as_deref() {
                None => wrong.push(format!(
                    "{row:?} on {column:?}: the first launch named no conversation"
                )),
                Some(id) if !args.windows(2).any(|pair| pair == ["--resume", id]) => wrong.push(
                    format!("{row:?} on {column:?}: {args:?}, want --resume {id}"),
                ),
                Some(_) => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// S-AC-2: audit proof 3's setup. The session row names B (its last launch), the choice is A: the next start is on A.
#[test]
fn the_choice_is_read_at_each_launch_not_from_the_session_row() {
    let m = Matrix::new();
    m.choose(Column::A, false);
    let session = m.session(false, AgentKind::Claude, SessionMode::Chat, "row on B");
    m.core
        .sessions
        .bind_launch_account(&session.id, Some(&m.claude[1]), false)
        .unwrap();
    m.core
        .chat
        .send(&session.id, "hello", vec![], false)
        .unwrap();
    let env = m.launched().expect("the agent started");
    assert_eq!(
        env["claude"].as_str(),
        Some(m.expected(Provider::Claude, Column::A).as_str())
    );
}

/// How a line is typed into the shells of the shell rows.
#[derive(Debug, Clone, Copy)]
enum ShellKind {
    Cmd,
    PowerShell,
}

impl ShellKind {
    /// Names the fake agent's report file in the shell, for what is typed after it.
    fn set_report(self, file: &Path) -> String {
        match self {
            ShellKind::Cmd => format!("set \"AC_FAKE_ENV_JSON={}\"\r", file.display()),
            ShellKind::PowerShell => format!("$env:AC_FAKE_ENV_JSON = '{}'\r", file.display()),
        }
    }

    /// Check the wrapper before dispatching anything from the shell.
    fn locate(self, cli: &str, probe: &Path) -> String {
        match self {
            ShellKind::Cmd => format!(
                "where {cli} > \"{0}.partial\" 2>&1 & move /y \"{0}.partial\" \"{0}\" >nul\r",
                probe.display()
            ),
            ShellKind::PowerShell => format!(
                "(Get-Command {cli} -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source \
                 | Set-Content -Encoding ascii -LiteralPath '{0}.partial'; Move-Item -Force -LiteralPath '{0}.partial' \
                 -Destination '{0}'\r",
                probe.display()
            ),
        }
    }
}

fn wait_for(mut done: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_file(file: &Path, what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text;
        }
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

// S-AC-2: both CLIs must resolve to the test wrappers in cmd and PowerShell before we run them.
#[test]
fn account_matrix_a_terminal_tab_and_the_chat_shell_follow_the_choice() {
    // Each shell inherits only a private Windows profile. Never mutate the parallel test harness.
    if std::env::var_os("AC_WRAPPER_TEST_CHILD").is_none() {
        let profile = temp_dir();
        let mut child = ac_core::proc::cmd(std::env::current_exe().unwrap());
        child.env_clear();
        for name in ["PATH", "SystemRoot", "ComSpec", "PATHEXT"] {
            if let Some(value) = std::env::var_os(name) {
                child.env(name, value);
            }
        }
        for name in [
            "HOME",
            "USERPROFILE",
            "TEMP",
            "TMP",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            child.env(name, profile.path());
        }
        let status = child
            .env("AC_WRAPPER_TEST_CHILD", "1")
            .args([
                "--exact",
                "account_matrix_a_terminal_tab_and_the_chat_shell_follow_the_choice",
            ])
            .status()
            .unwrap();
        assert!(status.success(), "isolated wrapper test failed");
        return;
    }
    assert!(
        !std::env::vars_os().any(|(key, _)| {
            let key = key.to_string_lossy().to_ascii_uppercase();
            ["CLAUDE_", "CODEX_", "ORCA_"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
        }),
        "provider variable reached wrapper child"
    );
    let m = Matrix::new();
    m.choose(Column::A, false);
    let session = m.session(false, AgentKind::Claude, SessionMode::Chat, "shells");
    // Only the two shells should be live. A running chat agent would require DC-68 approval.
    m.core.chat.sleep(&session.id).unwrap();
    let tab = m
        .core
        .tabs_open(TabTarget {
            session_id: session.id.clone(),
            kind: TabKind::Terminal,
            target: None,
            shell: Some("cmd".into()),
        })
        .unwrap()
        .tabs
        .last()
        .unwrap()
        .id
        .clone();
    m.core
        .term_open(&tab, 200, 30, Box::new(|_| true), Box::new(|| {}))
        .unwrap();
    m.core.terminal.open_shell(&session, 200, 30).unwrap();
    let chat_shell = ac_core::sessions::terminal::terminal_key(&session);
    type Write<'a> = Box<dyn Fn(&str) + 'a>;
    let shells: [(Row, ShellKind, Write); 2] = [
        (
            Row::TerminalTab,
            ShellKind::Cmd,
            Box::new(|line| m.core.term_write(&tab, line).unwrap()),
        ),
        (
            Row::ChatShell,
            ShellKind::PowerShell,
            Box::new(|line| m.core.pty.write(&chat_shell, line).unwrap()),
        ),
    ];
    for provider in [Provider::Claude, Provider::Codex] {
        let cli = variable(provider);
        let wrapper = m
            .data
            .path()
            .join("shell")
            .join("bin")
            .join(format!("{cli}.cmd"));
        let wrapper = std::fs::canonicalize(wrapper).unwrap();
        for (row, kind, write) in &shells {
            assert!(SHELL_ROWS.contains(row));
            write(&kind.set_report(&m.env_json));
            let probe = m.data.path().join(format!("{row:?}-{cli}.where"));
            write(&kind.locate(cli, &probe));
            let found = wait_for_file(&probe, "wrapper lookup");
            let first = found
                .lines()
                .map(str::trim)
                .find(|line| Path::new(line).extension().is_some())
                .unwrap_or_default();
            assert!(
                std::fs::canonicalize(first).is_ok_and(|found| found == wrapper),
                "{row:?}: {cli} did not resolve to the fake wrapper"
            );
        }
        for column in COLUMNS {
            let account = m.account(provider, column);
            m.core
                .select_account(provider, account.map(|a| a.id.as_str()))
                .unwrap();
            assert!(
                m.core
                    .accounts
                    .current(provider)
                    .unwrap()
                    .as_ref()
                    .map(|a| &a.id)
                    == account.map(|a| &a.id),
                "selection pending {provider:?} {column:?}"
            );
            let want = account.and_then(|a| a.config_dir.as_deref());
            for (row, _, write) in &shells {
                let _ = std::fs::remove_file(&m.env_json);
                write(&format!("{cli}\r"));
                let env = m.launched().expect("fake wrapper did not run");
                assert!(
                    env[cli].as_str() == want,
                    "wrong wrapper {row:?} {provider:?} {column:?}"
                );
            }
        }
    }
    m.core.pty.kill_all_and_wait();
}

// S-AC-2: discovering System default must ignore both the selected account and inherited credentials.
#[test]
fn account_matrix_scan_uses_only_system_folders_without_keys() {
    const CHILD: &str = "AC_MATRIX_SCAN_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let temp = temp_dir();
        let mut child = ac_core::proc::cmd(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "account_matrix_scan_uses_only_system_folders_without_keys",
            ])
            .env(CHILD, "1")
            .env("AC_FAKE_ENV_JSON", temp.path().join("scan"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME");
        for name in ac_core::accounts::CLAUDE_AUTH_VARS
            .into_iter()
            .chain(["OPENAI_API_KEY", "CODEX_API_KEY"])
        {
            child.env(name, "fixture");
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "scan matrix child failed: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }
    let m = Matrix::new();
    let report = PathBuf::from(std::env::var_os("AC_FAKE_ENV_JSON").unwrap());
    for row in SCAN_ROWS {
        let provider = row.provider();
        m.core
            .accounts
            .set_primary_for_test(provider, m.system[index(provider)].clone());
    }
    for column in COLUMNS {
        m.choose(column, false);
        let rows = m.core.accounts_scan(|_| {}).unwrap();
        for row in SCAN_ROWS {
            let provider = row.provider();
            let scan = rows
                .iter()
                .find(|r| r.provider == provider && r.source == ScanSource::SystemDefault)
                .unwrap();
            assert_eq!(scan.problem, None, "{row:?} on {column:?}");
            let path = report.with_extension(variable(provider));
            let env: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            std::fs::remove_file(path).unwrap();
            let expected = m.expected(provider, Column::SystemDefault);
            assert!(
                env[variable(provider)].as_str() == Some(expected.as_str()),
                "{row:?} on {column:?}: wrong folder"
            );
            let other = if provider == Provider::Claude {
                "codex"
            } else {
                "claude"
            };
            assert!(
                env[other].is_null(),
                "{row:?} inherited another login folder"
            );
            assert_eq!(
                env["auth_vars"],
                serde_json::json!([]),
                "{row:?} on {column:?}"
            );
        }
    }
}

// S-AC-2: the list the source guard compares with names each row once.
#[test]
fn every_row_has_a_spawn_path() {
    for row in ROWS.into_iter().chain(SHELL_ROWS).chain(SCAN_ROWS) {
        assert_eq!(
            SPAWN_PATHS
                .iter()
                .filter(|(_, rows)| rows.contains(&row))
                .count(),
            1,
            "{row:?}"
        );
    }
}

// S-AC-17: B's login file is gone, so every launch path on B is refused with AccountSignedOut before any CLI starts, and
// none runs on another login instead. The switch rows' first launch is on A, which is still signed in.
#[test]
fn a_signed_out_account_is_refused_on_every_launch_path() {
    let m = Matrix::new();
    m.sign_out(Column::B);
    m.refusing.set(true);
    let mut wrong = Vec::new();
    for row in ROWS {
        m.choose(Column::B, false);
        if m.run(row, Column::B, false).is_some() {
            wrong.push(format!("{row:?} on B: unexpected launch"));
        }
        // the refusal names B's account; the first prompt falls back to its own name, as on any helper failure
        let outcome = m.outcome.take();
        let label = &m.account(row.provider(), Column::B).unwrap().label;
        if row != Row::FirstPrompt
            && !(outcome.contains("Sign in to this account again")
                && outcome.contains(label.as_str()))
        {
            wrong.push(format!(
                "{row:?} on B: sign-in message={}, names account={}",
                outcome.contains("Sign in to this account again"),
                outcome.contains(label.as_str())
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// S-AC-17: a managed account whose folder is gone is refused, and the folder is not made again (Claude would make it and
// run signed out).
#[test]
fn a_missing_account_folder_is_refused_not_created() {
    let m = Matrix::new();
    let dir = PathBuf::from(m.expected(Provider::Claude, Column::B));
    std::fs::remove_dir_all(&dir).unwrap();
    m.refusing.set(true);
    let mut wrong = Vec::new();
    for row in [Row::ChatClaude, Row::TerminalClaude, Row::CommitMessage] {
        m.choose(Column::B, false);
        if let Some(env) = m.run(row, Column::B, false) {
            wrong.push(format!(
                "{row:?}: a fake agent started on {}",
                env["claude"]
            ));
        }
        let outcome = m.outcome.take();
        if !outcome.contains("claude-b: Sign in to this account again") {
            wrong.push(format!("{row:?}: {outcome}"));
        }
        if dir.exists() {
            wrong.push(format!("{row:?}: the folder was made again"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// S-AC-17 (S-AC-2): a signed-out Codex account cannot be selected, and the choice stays where it was.
#[test]
fn selecting_a_signed_out_codex_account_is_refused() {
    let m = Matrix::new();
    m.choose(Column::A, false);
    m.sign_out(Column::B);
    let error = m
        .core
        .select_account(Provider::Codex, Some(&m.codex[1].id))
        .expect_err("a signed-out Codex account was selected");
    assert_eq!(error.code(), ErrorCode::AccountSignedOut, "{error}");
    assert_eq!(
        error.to_string(),
        "Sign in to this account again before selecting it."
    );
    assert_eq!(
        m.core
            .accounts
            .current(Provider::Codex)
            .unwrap()
            .map(|a| a.id),
        Some(m.codex[0].id.clone())
    );
}

// S-AC-17: with ANTHROPIC_API_KEY in Termplex's own environment (a child test process, so no other test sees it), no
// managed Claude launch has it; System default keeps it, as the user's own set-up. Only names are compared.
#[test]
fn managed_claude_launches_never_see_the_api_key() {
    const CHILD: &str = "AC_TEST_API_KEY_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let out = ac_core::proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "managed_claude_launches_never_see_the_api_key",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("ANTHROPIC_API_KEY", "test")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let m = Matrix::new();
    let mut wrong = Vec::new();
    for column in COLUMNS {
        for row in ROWS
            .into_iter()
            .filter(|r| r.provider() == Provider::Claude)
        {
            m.choose(column, false);
            let want: Vec<&str> = match column {
                Column::SystemDefault => vec!["ANTHROPIC_API_KEY"],
                _ => vec![],
            };
            match m.run(row, column, false) {
                None => wrong.push(format!("{row:?} on {column:?}: no fake agent started")),
                Some(env) => {
                    let got: Vec<&str> = env["auth_vars"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_str)
                        .collect();
                    if got != want {
                        wrong.push(format!("{row:?} on {column:?}: {got:?}, want {want:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// S-AC-16: each Codex successor must keep the original thread, including a switch back to System default.
#[test]
fn account_matrix_switch_rows_resume_on_every_path() {
    const THREAD: &str = "01a1e4aa-a550-7443-916f-f463151a6e61";
    let m = Matrix::new();
    for provider in [Provider::Claude, Provider::Codex] {
        m.core
            .accounts
            .set_primary_for_test(provider, m.system[index(provider)].clone());
    }
    m.core.share_account_history().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/protocol/codex-app-server-turn.jsonl");
    let resume = m.data.path().join("resume.jsonl");
    std::fs::write(
        &resume,
        std::fs::read_to_string(fixture)
            .unwrap()
            .replace("thread/start", "thread/resume"),
    )
    .unwrap();
    for column in COLUMNS {
        for (mode, restart) in [
            (SessionMode::Chat, true),
            (SessionMode::Chat, false),
            (SessionMode::Terminal, false),
        ] {
            let log = m
                .data
                .path()
                .join(format!("{column:?}-{restart}-rpc.jsonl"));
            let configure = |choice, second| {
                m.choose(choice, false);
                let mut launch = m.core.settings.get().unwrap().agents_launch;
                let env = &mut launch.codex.env;
                if mode == SessionMode::Terminal || second {
                    let path = if mode == SessionMode::Terminal {
                        m.data.path().join("gate.jsonl")
                    } else {
                        resume.clone()
                    };
                    env.iter_mut()
                        .find(|(name, _)| name == "AC_FAKE_FIXTURE")
                        .unwrap()
                        .1 = path.to_string_lossy().into_owned();
                }
                if mode == SessionMode::Chat && second {
                    env.push(("AC_FAKE_LOG".into(), log.to_string_lossy().into_owned()));
                }
                m.core
                    .settings
                    .set(SettingsPatch {
                        agents_launch: Some(launch),
                        ..Default::default()
                    })
                    .unwrap();
            };
            configure(column.before(), false);
            let session = m.session(
                false,
                AgentKind::Codex,
                mode,
                &format!("{mode:?}-{column:?}-{restart}"),
            );
            if mode == SessionMode::Chat {
                m.core
                    .chat
                    .send(&session.id, "hello", vec![], false)
                    .unwrap();
            }
            let first = m.launched().expect("first launch");
            assert!(first["codex"].as_str() == Some(&m.expected(Provider::Codex, column.before())));
            m.take_args();
            if !restart {
                m.core.sleep_session(&session.id).unwrap();
                wait_for(|| !m.core.pty.is_alive(&session.id), "old process exit");
            }
            m.core.sessions.set_agent_ref(&session.id, THREAD).unwrap();
            configure(column, true);
            if restart {
                m.core.chat.restart(&session.id).unwrap();
            } else {
                m.core.wake_session(&session.id).unwrap();
            }
            let next = m.launched().expect("successor");
            assert!(next["codex"].as_str() == Some(&m.expected(Provider::Codex, column)));
            if mode == SessionMode::Terminal {
                assert!(m.take_args() == ["resume", THREAD]);
            } else {
                m.take_args();
                wait_for(
                    || {
                        std::fs::read_to_string(&log)
                            .unwrap_or_default()
                            .lines()
                            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                            .any(|v| {
                                v["method"] == "thread/resume" && v["params"]["threadId"] == THREAD
                            })
                    },
                    "resume of the original Codex thread",
                );
            }
            m.stop(&session.id);
        }
    }
}
