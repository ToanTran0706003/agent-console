pub mod account_history;
mod account_scan;
mod account_switch;
pub mod accounts;
pub mod admit;
pub mod agent_switch;
pub mod agents;
pub mod auth;
pub mod background;
pub mod chat_image;
pub mod cleanup;
pub mod commit_message;
pub mod crash;
pub mod db;
pub mod diagnostics;
mod drafts;
pub mod error;
pub mod events;
pub mod files;
pub mod fonts;
pub mod git;
pub mod health;
pub mod host_client;
pub mod hosts;
pub mod ids;
pub mod keybindings_file;
pub mod ledger;
pub mod login;
pub mod meeting;
pub mod model;
pub mod monitor;
pub mod names;
pub mod notify_rules;
pub mod open;
pub mod ops;
pub mod orca_import;
pub mod pgclient;
pub mod power;
pub mod proc;
mod project_removal;
pub mod projects;
pub mod pty;
pub mod recovery;
mod redact;
pub mod session_index;
pub mod sessions;
pub mod settings;
pub mod settings_blocks;
pub mod shell_wrappers;
pub mod storage;
pub mod tabs;
pub mod team;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod usage;
pub mod usage_analytics;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

pub use error::{CoreError, Result};
pub use sessions::hooks::spawn::terminal_available_shells;

use accounts::AccountService;
use db::Db;
use events::EventSink;
use hosts::HostService;
use ledger::service::LedgerService;
use login::LoginService;
use model::{Session, SessionMode};
use power::{KeepAwakeGuard, PowerSink};
use projects::ProjectService;
use pty::PtyManager;
use sessions::{
    queue::QueueStore,
    router::RuntimeRouter,
    runtime::{NoopRuntime, SessionRuntime},
    runtime_chat::ChatRuntime,
    terminal::TerminalRuntime,
    SessionService,
};
use settings::SettingsService;
use usage::UsageTracker;

pub use model::RunningWork;

/// Everything the app can do, behind one handle. Every service is an `Arc` so that runtimes
/// and other services can hold clones of the ones they need.
pub struct Core {
    pub(crate) ssh_checks: hosts::ssh_check::SshChecks,
    pub(crate) reboots: hosts::reboot::RebootRuns,
    ops: OnceLock<ops::OpsService>,
    recovery: OnceLock<recovery::RecoveryService>,
    monitor: OnceLock<std::io::Result<monitor::service::MonitorService>>,
    /// The CPU total of each job at the last `monitor_sessions` call that measured it, and the percent it showed.
    session_cpu: Mutex<monitor::CpuMarks>,
    pub db: Arc<Db>,
    pub accounts: Arc<AccountService>,
    pub settings: Arc<SettingsService>,
    pub projects: Arc<ProjectService>,
    pub hosts: Arc<HostService>,
    pub sessions: Arc<SessionService>,
    pub pty: Arc<PtyManager>,
    pub terminal: Arc<TerminalRuntime>,
    pub chat: Arc<ChatRuntime>,
    pub team: Arc<team::TeamService>,
    pub queue: Arc<QueueStore>,
    pub usage: Arc<UsageTracker>,
    pub ledger: Arc<LedgerService>,
    pub login: Arc<LoginService>,
    pub pg: Arc<pgclient::PgClient>,
    /// S-SW-*: made here, not lazily, so persisted scheduled sends and offers fire after a restart (ARCHITECTURE §17.1).
    pub switch: Arc<agent_switch::service::SwitchService>,
    pub power: Arc<Mutex<KeepAwakeGuard>>,
    pub rt: Option<Arc<tokio::runtime::Runtime>>,
    pub data_dir: PathBuf,
    pub(crate) orca_root: Option<PathBuf>,
    pub(crate) orca_sync: Mutex<()>,
    pub(crate) cleanup: cleanup::Scheduler,
    health_cache: health::HealthCache,
    sink: Arc<dyn EventSink>,
    switch_ask: Mutex<Option<account_switch::PendingSwitch>>,
}

impl Core {
    pub fn deletion_waive_archive(
        &self,
        job_id: &str,
        attempt: u32,
    ) -> Result<model::SessionDeleteResult> {
        self.sessions.waive_archive(job_id, attempt)
    }

    pub fn terminal_send_text(&self, id: &str, text: &str) -> Result<()> {
        self.send_terminal_attempt(id, text, None)
    }

    /// A read-only split-view peek, with a bounded backlog tail only for shell terminals.
    pub fn session_peek(&self, id: &str, lines: Option<u32>) -> Result<model::SessionPeek> {
        let session = self.sessions.get(id)?;
        let mut peek = self.sessions.peek(id)?;
        if session.mode == SessionMode::Terminal && session.agent == model::AgentKind::Blank {
            let lines = lines.unwrap_or(3).clamp(1, 14) as usize;
            let bytes = (8192 * lines.max(3) / 3).min(16 * 1024);
            if let Some(raw) = self
                .pty
                .backlog_tail(&sessions::terminal::terminal_key(&session), bytes)
            {
                peek.terminal_tail = sessions::peek::screen_tail(&raw, lines);
            }
        }
        Ok(peek)
    }

    pub fn running_work(&self) -> RunningWork {
        let mut uncounted = false;
        let mut remote_terminals = std::collections::HashSet::new();
        let sessions = self
            .sessions
            .list()
            .map(|sessions| {
                remote_terminals.extend(
                    sessions
                        .iter()
                        .filter(|session| {
                            session.mode == SessionMode::Terminal && session.host_id != "local"
                        })
                        .map(|session| session.id.clone()),
                );
                sessions
                    .into_iter()
                    .filter(|session| {
                        session.mode == SessionMode::Chat
                            && matches!(
                                session.state,
                                model::SessionState::Working | model::SessionState::NeedsPermission
                            )
                    })
                    .count() as u32
            })
            .unwrap_or_else(|_| {
                // If the state cannot be read, keep the confirmation rather than silently stopping work.
                tracing::warn!("could not count running sessions");
                uncounted = true;
                0
            });
        let list = self.pty.list_checked().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not count hosted terminals");
            uncounted = true;
            self.pty
                .list()
                .into_iter()
                .filter(|info| !info.hosted)
                .collect()
        });
        let keep = self
            .settings
            .get()
            .map(|settings| settings.terminal.keep_terminals_running)
            .unwrap_or_else(|_| {
                uncounted = true;
                false
            });
        let kept_local_terminals = if keep {
            list.iter().filter(|info| info.hosted).count() as u32
        } else {
            0
        };
        let kept_remote_terminals = list
            .iter()
            .filter(|info| !info.hosted && remote_terminals.contains(&info.id))
            .count() as u32;
        RunningWork {
            sessions,
            terminals: list.len() as u32 - kept_local_terminals - kept_remote_terminals,
            kept_local_terminals,
            kept_remote_terminals,
            uncounted,
        }
    }
    pub fn host_stop_all_local(&self, keys: &[String]) -> Result<u32> {
        if keys.is_empty() {
            return Ok(0);
        }
        let tabs = crate::tabs::get(&self.db)?;
        let sessions = self.sessions.list()?;
        for key in keys {
            let owner = if let Some(id) = key.strip_prefix("tab:") {
                tabs.workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.tabs)
                    .find(|tab| tab.id == id)
                    .map(|tab| tab.session_id.as_str())
            } else {
                Some(key.strip_suffix(":shell").unwrap_or(key))
            };
            if owner
                .and_then(|id| sessions.iter().find(|session| session.id == id))
                .is_some_and(|session| session.host_id != "local")
            {
                return Err(CoreError::Conflict("local terminal owner changed".into()));
            }
        }
        self.terminal.host_stop_all_local(keys)
    }

    pub fn ops(&self) -> &ops::OpsService {
        self.ops.get_or_init(|| {
            ops::OpsService::new(
                Arc::new(ops::ProcRunner),
                self.sessions.clone(),
                self.team.clone(),
                self.data_dir.clone(),
            )
        })
    }
    pub fn recovery(&self) -> &recovery::RecoveryService {
        self.recovery.get_or_init(|| {
            self.sessions
                .recovery_service()
                .with_terminal(self.sessions.clone(), self.terminal.clone())
                .with_team(self.team.clone())
        })
    }
    /// Starts the sampler only when monitoring is first used. Its callbacks own service Arcs,
    /// never Core or its initialization lock, so joining the sampler cannot deadlock on Core.
    pub fn monitor(&self) -> Result<&monitor::service::MonitorService> {
        self.monitor
            .get_or_init(|| {
                let settings = self.settings.clone();
                let hosts = self.hosts.clone();
                let service = monitor::service::MonitorService::start(
                    self.db.clone(),
                    self.sessions.event_sink(),
                    move || match settings.get() {
                        Ok(settings) => {
                            let mount = settings.worktree_root.as_deref().and_then(worktree_drive);
                            (settings.team, mount)
                        }
                        Err(error) => {
                            tracing::warn!("could not read monitor settings: {error}");
                            (Default::default(), None)
                        }
                    },
                    move || match hosts.list() {
                        Ok(rows) => monitor::service::probe_candidates(rows),
                        Err(error) => {
                            tracing::warn!("could not read monitor hosts: {error}");
                            Vec::new()
                        }
                    },
                )?;
                let (pty, chat, sessions) =
                    (self.pty.clone(), self.chat.clone(), self.sessions.clone());
                let mut marks = monitor::CpuMarks::default();
                service.set_limits_sampler(
                    Box::new(move |epoch| {
                        let (mut raw, mut busy) = pty.usage_with_unknown();
                        let (agents, chat_busy) = chat.usage_all();
                        busy.extend(chat_busy);
                        raw.extend(agents);
                        let now = std::time::Instant::now();
                        let cores =
                            std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
                        hosts::watchdog::local_limit_usage(
                            &mut marks, epoch, now, cores, raw, &busy,
                        )
                    }),
                    Arc::new(move |f| sessions.notify_limit(f)),
                );
                self.team.set_local_snapshot(service.local_reader());
                Ok(service)
            })
            .as_ref()
            .map_err(|error| std::io::Error::new(error.kind(), error.to_string()).into())
    }

    pub fn monitor_snapshot(&self) -> Result<Vec<monitor::HostSnapshot>> {
        Ok(self.monitor()?.snapshot())
    }

    pub fn monitor_history(&self, host_id: &str) -> Result<Vec<monitor::Sample>> {
        Ok(self.monitor()?.history(host_id))
    }

    pub fn monitor_watch(&self, host_id: &str) -> Result<()> {
        self.monitor()?.watch(host_id);
        Ok(())
    }

    /// What each session's whole process tree uses now (S-VM-4): every terminal and every chat agent whose process sits
    /// in a job; a session without one is not listed. Computed on the call, there is no sampler thread: the UI asks every
    /// 5 s while it is visible. The registries are read first, and the CPU marks are locked only for the arithmetic, so no
    /// terminal, agent or Core lock is held across a job query.
    pub fn monitor_sessions(&self) -> Vec<monitor::SessionUsage> {
        let mut raw = self.pty.usage_all();
        let (agents, busy) = self.chat.usage_all();
        raw.extend(agents);
        // taken after the readings: a mark is never dated before the total it holds was read
        let now = std::time::Instant::now();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let rows = monitor::session_usage(
            &mut self
                .session_cpu
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            now,
            cores,
            raw,
            &busy,
        );
        monitor::by_session(rows)
    }

    /// Blocking: callers must keep the local OS probes off async workers.
    pub fn host_info(&self, host_id: &str) -> Result<monitor::HostInfo> {
        if host_id != "local" {
            return Err(CoreError::Invalid(
                "host info is only available for this computer for now".into(),
            ));
        }
        Ok(monitor::info::local_host_info())
    }

    /// Answers a held terminal hook first, then an existing chat request.
    pub fn answer_permission(
        &self,
        session_id: &str,
        request_id: &str,
        decision: agents::event::PermissionDecision,
    ) -> Result<()> {
        if team::hooks::answer(&self.team, session_id, request_id, decision.clone())? {
            Ok(())
        } else {
            self.chat
                .answer_permission(session_id, request_id, decision)
        }
    }

    /// Which git, Claude and Codex the app finds (`fresh`: probe again, as Settings' checks do; otherwise the last probe
    /// for the configured CLI paths, see `HealthCache`).
    pub fn health(&self, fresh: bool) -> Result<health::HealthReport> {
        let settings = self.settings.get()?;
        Ok(self.health_cache.get(
            fresh,
            settings.claude_path.as_deref(),
            settings.codex_path.as_deref(),
            health::detect_system,
        ))
    }

    /// Local opt-in token analytics. SQLite caches survive service and application restarts.
    pub fn usage_stats(
        &self,
        range: Option<settings_blocks::usage::UsageRange>,
    ) -> Result<usage_analytics::UsageStats> {
        usage_analytics::UsageAnalytics::new(
            self.db.clone(),
            self.settings.clone(),
            self.accounts.clone(),
        )
        .stats(range)
    }

    pub fn session_search(&self, query: &str, limit: usize) -> Result<Vec<session_index::Hit>> {
        session_index::SessionIndex::new(self.db.clone(), self.settings.clone())
            .search(query, limit)
    }

    pub fn session_search_status(&self) -> Result<session_index::SessionSearchStatus> {
        session_index::SessionIndex::new(self.db.clone(), self.settings.clone()).status()
    }

    pub fn create_session(&self, input: model::CreateSessionInput) -> Result<model::Session> {
        let session = self.sessions.create(input)?;
        self.ledger.on_session_created(&session)?;
        self.sessions.get(&session.id)
    }

    /// Opens the app data: creates `data_dir` and `agent-console.db` inside it, migrates the
    /// schema. Fails with a readable error (never a panic) when the folder or database is unusable.
    pub fn open(data_dir: &Path, sink: Arc<dyn EventSink>) -> Result<Core> {
        Self::open_app(data_dir, sink, None)
    }

    pub fn open_with_host(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        host: host_client::HostPaths,
    ) -> Result<Core> {
        Self::open_app(data_dir, sink, Some(HostStartup::Native(host)))
    }

    #[doc(hidden)]
    #[cfg(all(windows, feature = "testing"))]
    pub fn open_with_host_fixture(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        pipe: Option<tokio::io::DuplexStream>,
    ) -> Result<Core> {
        Self::open_inner(
            data_dir,
            sink,
            None,
            None,
            &[],
            Some(HostStartup::Fixture(pipe)),
        )
    }

    fn open_app(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        host: Option<HostStartup>,
    ) -> Result<Core> {
        // Testing builds never discover the user's real Orca installation.
        #[cfg(any(test, feature = "testing"))]
        let root = None;
        #[cfg(not(any(test, feature = "testing")))]
        let root = orca_import::data_dir();
        Self::open_inner(data_dir, sink, None, root, &[], host)
    }

    /// `open` with System default's folders the test names (`AccountService::set_primary_for_test`), set before
    /// `open` shares the accounts' history (S-AC-15).
    #[cfg(any(test, feature = "testing"))]
    pub fn open_with_primaries(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        primaries: &[(model::Provider, PathBuf)],
    ) -> Result<Core> {
        Self::open_inner(data_dir, sink, None, None, primaries, None)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn open_with_orca_root(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        root: Option<PathBuf>,
    ) -> Result<Core> {
        Self::open_inner(data_dir, sink, None, root, &[], None)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn open_with_runtime(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        runtime: Arc<dyn SessionRuntime>,
    ) -> Result<Core> {
        Self::open_inner(data_dir, sink, Some(runtime), None, &[], None)
    }

    fn open_inner(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        runtime: Option<Arc<dyn SessionRuntime>>,
        orca_root: Option<PathBuf>,
        primaries: &[(model::Provider, PathBuf)],
        host: Option<HostStartup>,
    ) -> Result<Core> {
        std::fs::create_dir_all(data_dir)?;
        if let Some(HostStartup::Native(paths)) = &host {
            if std::fs::canonicalize(&paths.root)? != std::fs::canonicalize(data_dir)? {
                return Err(CoreError::coded(
                    error::ErrorCode::HostUnavailable,
                    "terminal host data root mismatch",
                ));
            }
            paths.check_logon()?;
        }
        // Token files of a run that did not end cleanly (S-TEAM-10); no agent of this run exists yet.
        team::launch::remove_stale(data_dir);
        let db = Arc::new(Db::open(&data_dir.join("agent-console.db"))?);
        ops::backup::sweep_incomplete(&db, data_dir)?;
        sessions::queue::QueueStore::backfill(&db)?;
        #[cfg(windows)]
        let backend = Box::new(power::Win32Power::new());
        #[cfg(not(windows))]
        let backend = Box::new(power::NoopPower);
        let power = Arc::new(Mutex::new(KeepAwakeGuard::new(backend)));
        let sink: Arc<dyn EventSink> = Arc::new(PowerSink::new(sink, power.clone(), db.clone())?);
        let keybindings = data_dir.join("keybindings.json");
        let settings = Arc::new(
            SettingsService::new(db.clone(), sink.clone())
                .with_keybindings_file(keybindings.clone()),
        );
        if !keybindings.exists() {
            keybindings_file::write_or_warn(&keybindings, &settings.get()?.shortcuts);
        }
        let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
        let hosts = Arc::new(HostService::new(db.clone()));
        hosts.ensure_local()?;
        let pty = PtyManager::with_settings(settings.clone());
        let host_bindings = if let Some(host) = host {
            let bindings = Arc::new(host_client::HostBindings::new(db.clone()));
            match host {
                HostStartup::Native(paths) => pty.configure_host(paths, bindings.clone())?,
                #[cfg(all(windows, feature = "testing"))]
                HostStartup::Fixture(pipe) => pty.configure_host_fixture(pipe, bindings.clone())?,
            }
            Some(bindings)
        } else {
            None
        };
        let terminal = TerminalRuntime::new(pty.clone(), settings.clone());
        let accounts = Arc::new(AccountService::new(db.clone()));
        #[cfg(any(test, feature = "testing"))]
        for (provider, dir) in primaries {
            accounts.set_primary_for_test(*provider, dir.clone());
        }
        #[cfg(not(any(test, feature = "testing")))]
        let _ = primaries;
        // S-AC-2: `claude` / `codex` typed in a terminal go through the wrappers, which read the choice at each run. A
        // failure leaves those terminals without them and never stops the app.
        let shell = shell_wrappers::shell_root(data_dir);
        if let Err(error) = shell_wrappers::install(&shell) {
            tracing::warn!("could not write the terminal wrappers: {error}");
        }
        accounts.set_shell_root(shell);
        // S-AC-15: account folders made before history was shared join the store, before anything can start in them. A
        // failure leaves that history private and never stops the app.
        if let Err(error) = account_history::share_accounts(&accounts, &data_dir.join("accounts")) {
            tracing::warn!("could not share account history: {error}");
        }
        terminal.set_accounts(accounts.clone());
        terminal.set_identities(hosts.identities.clone());
        let router = Arc::new(
            RuntimeRouter::new(terminal.clone(), Arc::new(NoopRuntime))
                .with_accounts(accounts.clone()),
        );
        let sessions = SessionService::new(
            db.clone(),
            sink.clone(),
            runtime.unwrap_or_else(|| router.clone()),
            settings.clone(),
            Arc::clone(&projects),
        );
        terminal.set_reporter(sessions.clone());
        sessions.set_accounts(accounts.clone());
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
        );
        #[cfg(any(test, feature = "testing"))]
        let secrets = Arc::new(pgclient::secrets::MemoryStore::default());
        #[cfg(not(any(test, feature = "testing")))]
        let secrets = Arc::new(pgclient::secrets::KeyringStore);
        let pg = pgclient::PgClient::new(db.clone(), secrets, rt.handle().clone());
        let queue = Arc::new(QueueStore::new(db.clone()));
        let usage = Arc::new(UsageTracker::new(db.clone(), sink.clone()));
        let chat = ChatRuntime::new(
            sessions.clone(),
            accounts.clone(),
            settings.clone(),
            queue.clone(),
            sink.clone(),
            rt.handle().clone(),
        );
        chat.set_usage(usage.clone());
        router.set_chat(chat.clone());
        let team = team::TeamService::new(
            data_dir.to_path_buf(),
            sessions.clone(),
            chat.clone(),
            Arc::clone(&projects),
            settings.clone(),
            sink.clone(),
            rt.handle().clone(),
        );
        // Before any session starts: an agent resumed at restart may be a team lead.
        chat.set_team(Arc::downgrade(&team));
        terminal.set_team(Arc::downgrade(&team));
        team.set_terminal(Arc::downgrade(&terminal));
        let login = Arc::new(LoginService::new(settings.clone(), data_dir.to_path_buf()));
        let ledger = Arc::new(LedgerService::new(
            db.clone(),
            Arc::clone(&projects),
            sessions.clone(),
            accounts.clone(),
            settings.clone(),
            sink.clone(),
        ));
        sessions.resume_deletions()?;
        if let Some(bindings) = host_bindings {
            pty.with_startup_recovery(|| {
                let hosted =
                    host_client::reattach_bindings(&db, &sessions, &terminal, bindings.list()?)?;
                sessions.recover_with_hosted(&hosted)
            })?;
        } else {
            sessions.recover_after_restart()?;
        }
        // An install that already holds a project or an account is not on its first run (S-OB-2): the welcome flow is not for it.
        if !settings.get()?.onboarding_done
            && (!projects.list()?.is_empty() || !accounts.list()?.is_empty())
        {
            settings.set(model::SettingsPatch {
                onboarding_done: Some(true),
                ..Default::default()
            })?;
        }
        let cleanup = cleanup::Scheduler::start(
            settings.clone(),
            Arc::clone(&projects),
            sessions.clone(),
            pty.clone(),
        );
        let core = Core {
            reboots: Default::default(),
            recovery: OnceLock::new(),
            ops: OnceLock::new(),
            monitor: OnceLock::new(),
            session_cpu: Mutex::new(Default::default()),
            cleanup,
            db,
            accounts,
            settings,
            projects,
            ssh_checks: hosts::ssh_check::SshChecks::default(),
            hosts,
            sessions,
            pty,
            terminal,
            chat,
            team,
            queue,
            usage,
            ledger,
            login,
            pg,
            switch: Arc::default(),
            power,
            rt: Some(rt),
            data_dir: data_dir.to_path_buf(),
            orca_root,
            orca_sync: Mutex::new(()),
            health_cache: Default::default(),
            sink,
            switch_ask: Mutex::new(None),
        };
        core.resume_project_removals();
        if let Err(error) = core.sync_orca_accounts() {
            tracing::warn!("could not sync Orca accounts: {error}");
        }
        // the choice as the rows have it at this start, whatever changed them since the last run (S-AC-2)
        core.accounts.republish_pointers();
        if let Err(error) = background::sweep(&core.data_dir, core.settings.clone()) {
            tracing::warn!("could not sweep backgrounds: {error}");
        }
        // Resume an interrupted or failed backfill without blocking application startup.
        if core.settings.get()?.usage.session_search && session_index::needs_backfill(&core.db)? {
            let db = core.db.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("session-search-backfill".into())
                .spawn(move || {
                    if let Err(error) = session_index::backfill(&db, |_| {}) {
                        tracing::warn!("could not backfill session search index: {error}");
                    }
                })
            {
                tracing::warn!("could not start session search backfill: {error}");
            }
        }
        Ok(core)
    }

    pub fn project_add_remote(
        &self,
        input: model::AddRemoteProjectInput,
    ) -> Result<model::Project> {
        self.projects.add_remote(&self.hosts, input)
    }

    pub fn project_attach_repo(&self, input: model::AttachRepoInput) -> Result<model::Project> {
        self.projects
            .attach_repo(&self.hosts, &self.sessions.worktrees, input)
    }

    pub fn project_detach_repo(&self, project_id: &str, repo_id: &str) -> Result<model::Project> {
        self.projects
            .detach_repo(&self.sessions.worktrees, project_id, repo_id)
    }

    pub fn project_set_local_repo_path(
        &self,
        project_id: &str,
        repo_id: &str,
        path: Option<&str>,
    ) -> Result<model::Project> {
        self.projects
            .set_local_repo_path(&self.sessions.worktrees, project_id, repo_id, path)
    }

    pub fn host_set_repo_path(
        &self,
        host_id: &str,
        repo_id: &str,
        path: Option<&str>,
    ) -> Result<()> {
        self.hosts.set_repo_path(repo_id, host_id, path)?;
        self.projects.announce()?;
        Ok(())
    }

    /// End agents using this login before removing its account and isolated login folder (S-AC-9).
    pub fn remove_account(&self, id: &str) -> Result<Vec<model::Account>> {
        let _removal = self.accounts.begin_removal(id)?;
        let account = self.accounts.get(id)?;
        for session in self.sessions.list()? {
            if session.account_id.as_deref() == Some(id) {
                if session.mode == SessionMode::Chat && self.chat.is_running(&session.id) {
                    self.chat.sleep(&session.id)?;
                } else if session.mode == SessionMode::Terminal
                    && self.terminal.is_running(&session.id)
                {
                    self.sleep_session(&session.id)?;
                }
            }
        }
        let root = self.data_dir.join("accounts");
        // S-AC-9 S-AC-15: whether its conversations live in the shared store, asked before its links go.
        let shared = account.source.as_deref() != Some("orca")
            && account.config_dir.as_deref().is_some_and(|dir| {
                self.accounts
                    .primary_dir(account.provider)
                    .is_ok_and(|store| {
                        account_history::is_shared(account.provider, Path::new(dir), &store)
                    })
            });
        accounts::forget_folder(&account, &root);
        if account.source.as_deref() != Some("orca") && account
            .config_dir
            .as_deref()
            .map(std::path::Path::new)
            .is_some_and(|dir| dir.parent() == Some(root.as_path()) && !matches!(std::fs::symlink_metadata(dir), Err(error) if error.kind() == std::io::ErrorKind::NotFound))
        {
            return Err(CoreError::Invalid(match account.provider {
                model::Provider::Claude => "Couldn't delete this Claude account's folder. Quit any Claude running in this account, then remove it again.",
                model::Provider::Codex => "Couldn't delete this Codex account's folder. Quit any Codex running in this account, then remove it again.",
            }.into()));
        }
        if shared {
            self.accounts.remove_kept_history(id)?;
        } else {
            self.accounts.remove(id)?;
        }
        self.accounts.list()
    }

    /// S-AC-17: the Claude auth variables Termplex's own environment has, by name (never a value). Settings › Accounts ›
    /// Claude warns about each: it overrides System default's login, and managed accounts do not use it.
    pub fn accounts_env_warning(&self) -> Vec<String> {
        accounts::inherited_auth_vars()
    }

    /// Restart in place (S-AC-16): each terminal that still runs sleeps, not as a stop by the user, then starts again; the
    /// start reads the choice and resumes the conversation (T04a). One that fails does not keep the others on the old
    /// account: the first error is returned after all of them.
    fn restart_in_place<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
        let mut first = None;
        for id in ids {
            if !self.terminal.is_running(id) {
                continue;
            }
            let restarted = self.terminal.sleep_automatically(id).and_then(|()| {
                // ponytail: polls the PTY's end (the kill ends its process tree in the background); an exit signal if it
                // matters
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while self.pty.is_alive(id) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                self.wake_session(id).map(|_| ())
            });
            if let Err(error) = restarted {
                tracing::warn!(%id, %error, "terminal not restarted on the new account");
                first.get_or_insert(error);
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// The folder a launch of `provider` on `account` runs in: the CLAUDE_CONFIG_DIR / CODEX_HOME of its environment (the
    /// account's, or the launch settings' on System default), else System default's. `None` when the account refuses the
    /// launch.
    fn launch_folder(
        &self,
        settings: &model::Settings,
        provider: model::Provider,
        account: Option<&model::Account>,
    ) -> Option<PathBuf> {
        let (agent, variable) = match provider {
            model::Provider::Claude => (model::AgentKind::Claude, "CLAUDE_CONFIG_DIR"),
            model::Provider::Codex => (model::AgentKind::Codex, "CODEX_HOME"),
        };
        let env = accounts::agent_env(settings, agent, account).ok()?;
        env.iter()
            .rev()
            .find(|(name, _)| name.eq_ignore_ascii_case(variable))
            .map(|(_, dir)| PathBuf::from(dir))
            .or_else(|| self.accounts.primary_dir(provider).ok())
    }

    /// Codex terminal: find and record the thread, then sleep and start with `codex resume <thread>`. It starts fresh, with
    /// a notice, when no thread is found.
    ///
    /// S-AC-16: the thread is the newest rollout of the session's folder written since its PTY started that no other live
    /// session holds, looked for in the folder the restart's launch uses (`codex_thread::find_thread`). When none is found
    /// it keeps a thread recorded before (the one its run resumed). Team members are refused, as they are never asked
    /// about a Claude switch either; a session that no longer runs is returned as it is.
    pub fn restart_on_choice(&self, session_id: &str) -> Result<Session> {
        let session = self.sessions.get(session_id)?;
        if session.agent != model::AgentKind::Codex
            || session.mode != SessionMode::Terminal
            || session.host_id != "local"
            || session.team.is_some()
        {
            return Err(CoreError::Invalid(
                "only a local Codex terminal session restarts on the Codex choice".into(),
            ));
        }
        if !self.save_codex_thread(&session, true)? {
            return Ok(session);
        }
        self.restart_in_place([session_id])?;
        self.sessions.get(session_id)
    }

    fn save_codex_thread(&self, session: &Session, notify: bool) -> Result<bool> {
        let Some(since) = self
            .pty
            .list()
            .into_iter()
            .find(|pty| pty.id == session.id)
            .and_then(|pty| chrono::DateTime::parse_from_rfc3339(&pty.started_at).ok())
            .map(std::time::SystemTime::from)
        else {
            return Ok(false);
        };
        {
            // two restarts never claim the same thread
            static FINDING: Mutex<()> = Mutex::new(());
            let _finding = FINDING.lock().unwrap_or_else(PoisonError::into_inner);
            let account = self.accounts.current(model::Provider::Codex)?;
            let mut taken = Vec::new();
            for other in self.sessions.list()? {
                if other.id != session.id
                    && !matches!(
                        other.state,
                        model::SessionState::Exited | model::SessionState::Error
                    )
                {
                    taken.extend(self.sessions.agent_ref(&other.id)?);
                }
            }
            let thread = self
                .launch_folder(
                    &self.settings.get()?,
                    model::Provider::Codex,
                    account.as_ref(),
                )
                .and_then(|folder| {
                    sessions::codex_thread::find_thread(
                        &folder,
                        Path::new(&session.cwd),
                        since,
                        &taken,
                    )
                });
            match thread {
                Some(thread) => self.sessions.set_agent_ref(&session.id, &thread)?,
                None if notify && self.sessions.agent_ref(&session.id)?.is_none() => {
                    let text = match &account {
                        Some(account) => format!("notice.codex_fresh|{}", account.label),
                        None => "notice.codex_fresh_system".into(),
                    };
                    self.sessions
                        .append_event(&session.id, agents::event::AgentEvent::Notice { text })?;
                }
                None => {}
            }
        }
        Ok(true)
    }

    /// Links the history of every account folder Termplex made into System default's folder (S-AC-15). Imported folders
    /// are never shared.
    pub fn share_account_history(&self) -> Result<()> {
        account_history::share_accounts(&self.accounts, &self.data_dir.join("accounts"))
    }

    /// The hidden sign-in (S-AC-7), then the history of the account it added or moved joins the store (S-AC-15): a new
    /// account's folder, or the folder an imported account moves to on "Sign in again" (S-AC-13). Sharing that fails is
    /// logged and never fails the sign-in.
    pub fn account_login(
        &self,
        provider: model::Provider,
        account_id: Option<&str>,
        request_id: &str,
        on_url: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Vec<model::Account>> {
        let (accounts, added) =
            self.login
                .login_staged(&self.accounts, provider, account_id, request_id, on_url)?;
        if let Err(error) = self.share_account_history() {
            tracing::warn!("could not share account history after a sign-in: {error}");
        }
        if let (model::Provider::Codex, Some(id)) = (provider, added) {
            return self.select_account(provider, Some(&id));
        }
        Ok(accounts)
    }

    /// Who is logged in under System default (`None`) or a listed account's folder of `provider`, asked of the CLI
    /// (S-AC-5). Any other folder is `NotFound`: the window cannot make the CLI run in a folder it names (S-AC-14). A listed
    /// folder that is gone is logged out, without starting the CLI, which would make it again.
    pub fn auth_status(
        &self,
        provider: model::Provider,
        config_dir: Option<&str>,
    ) -> Result<auth::AuthStatus> {
        if let Some(dir) = config_dir {
            let listed = self
                .accounts
                .list()?
                .iter()
                .any(|a| a.provider == provider && a.config_dir.as_deref() == Some(dir));
            if !listed {
                return Err(CoreError::NotFound(format!("account folder {dir}")));
            }
            if !Path::new(dir).is_dir() {
                return Ok(auth::AuthStatus {
                    state: auth::AuthState::LoggedOut,
                    method: None,
                    email: None,
                    plan: None,
                    organization: None,
                });
            }
        }
        let settings = self.settings.get()?;
        let program = match provider {
            model::Provider::Claude => settings.claude_path,
            model::Provider::Codex => settings.codex_path,
        };
        Ok(auth::check(provider, config_dir, program.as_deref()))
    }

    /// Moves a chat session to the agent or account the user confirmed, with the brief as confirmed (S-SW-1, S-SW-4).
    pub fn switch_agent(
        &self,
        id: &str,
        input: agent_switch::model::SwitchAgentInput,
    ) -> Result<agent_switch::model::SwitchResult> {
        agent_switch::service::switch_agent(self, id, &input)
    }

    /// Ends a session's process and keeps its worktree and transcript: a chat session's agent (`ChatRuntime::sleep`),
    /// a terminal session's PTY. The mode picks the runtime because only that one owns the process.
    pub fn sleep_session(&self, id: &str) -> Result<Session> {
        let session = self.sessions.get(id)?;
        if session.mode == SessionMode::Chat {
            if let Some(crate::model::TeamRole::Worker { lead_id }) = session.team {
                self.team.stop_session(&lead_id, id)?;
                return self.sessions.get(id);
            }
        }
        match session.mode {
            SessionMode::Chat => self.chat.sleep(id),
            SessionMode::Terminal => {
                self.terminal.sleep(id)?;
                self.sessions.get(id)
            }
        }
    }

    /// Starts it again: a chat session resumes its agent conversation, a terminal session gets a new PTY.
    pub fn wake_session(&self, id: &str) -> Result<Session> {
        let session = self.sessions.get(id)?;
        match session.mode {
            SessionMode::Chat => self.chat.wake(id),
            SessionMode::Terminal => {
                let _launch = self.accounts.launch_guard();
                sessions::hooks::lifecycle::clear_user_stopped(&self.db.conn(), id)?;
                self.terminal.start(&session)?;
                self.sessions.get(id)
            }
        }
    }

    /// What `pty_open(restart = true)` runs before `attach` (S-TM-3): an owned remote session restarts as before
    /// (`restart_remote`); a local terminal session whose PTY is not alive wakes, with Wake's launch guard and its
    /// clearing of the user-stopped mark. Anything else: nothing.
    pub fn restart_terminal(&self, id: &str) -> Result<()> {
        let session = self.sessions.get(id)?;
        if self.sessions.remote_worktree_repo(&session)?.is_some() {
            return self.terminal.restart_remote(&session);
        }
        if session.mode == SessionMode::Terminal && !self.pty.is_alive(id) {
            self.wake_session(id)?;
        }
        Ok(())
    }

    /// The title bar's tabs as the last run left them (S-SH-4, M28-T06): every workspace with its tabs, and the open one.
    pub fn tabs_get(&self) -> Result<model::TabsState> {
        tabs::get(&self.db)
    }

    /// Opens a session, a file or a diff as a tab of its session's workspace, or a new terminal tab there (M27-T01), and
    /// that workspace. The shell a terminal tab names must be installed: it is refused here, before the tab is made.
    pub fn tabs_open(&self, target: model::TabTarget) -> Result<model::WorkspaceTabs> {
        if target.kind == model::TabKind::Terminal {
            if let Some(shell) = &target.shell {
                sessions::hooks::spawn::installed_tab_shell(shell)?;
            }
        }
        tabs::open(&self.db, target)
    }

    /// Makes a tab the active one of its workspace and that workspace the open one; `None`: no workspace is open.
    pub fn tabs_activate(&self, id: Option<&str>) -> Result<Option<model::WorkspaceTabs>> {
        tabs::activate(&self.db, id)
    }

    /// Stops terminal shells before removing their tabs. A failed stop leaves its tab open for retry.
    pub fn tabs_close(&self, ids: &[String]) -> Result<()> {
        self.terminal
            .end_tabs_then(ids, |stopped| tabs::close(&self.db, stopped))
    }

    pub fn tabs_pin(&self, id: &str, pinned: bool) -> Result<model::WorkspaceTabs> {
        tabs::pin(&self.db, id, pinned)
    }

    pub fn tabs_move(&self, id: &str, to: usize) -> Result<model::WorkspaceTabs> {
        tabs::move_to(&self.db, id, to)
    }

    /// Attaches a terminal tab's view to its shell (M27-T01), starting the shell in the session's folder when none runs:
    /// the first view since the launch, or after the shell exited. The view's subscription comes back, as from `pty_open`.
    pub fn term_open(
        &self,
        tab_id: &str,
        cols: u16,
        rows: u16,
        on_data: pty::Subscriber,
        on_lost: pty::OnLost,
    ) -> Result<pty::PtyAttach> {
        let (session_id, shell) = tabs::terminal(&self.db, tab_id)?;
        let session = self.sessions.get(&session_id)?;
        let attached = self.terminal.attach_tab(
            tab_id,
            &session,
            shell.as_deref(),
            cols,
            rows,
            on_data,
            on_lost,
            Arc::downgrade(&self.sessions.event_sink()),
        )?;
        // The tab may have been closed, or its session deleted, while its shell started: that shell has no tab to keep it.
        if let Err(gone) = tabs::terminal(&self.db, tab_id) {
            self.terminal.end_tabs(&[tab_id.to_owned()])?;
            return Err(gone);
        }
        Ok(attached)
    }

    /// Keystrokes and pastes for a terminal tab's shell, through the route its view's `term_open` left: no database.
    pub fn term_write(&self, tab_id: &str, data: &str) -> Result<()> {
        self.terminal.write_tab(tab_id, data)
    }

    pub fn term_resize(&self, tab_id: &str, cols: u16, rows: u16) -> Result<()> {
        self.terminal.resize_tab(tab_id, cols, rows)
    }

    /// The view parsed `units` more of its subscription's output (S-RS-5); no database.
    pub fn term_ack(&self, tab_id: &str, subscription: u32, units: u32) -> Result<()> {
        self.terminal
            .ack(&sessions::terminal::tab_key(tab_id), subscription, units)
    }

    /// The view went (S-RS-4): its subscription ends, never a newer view's. The shell runs on until its tab is closed.
    pub fn term_detach(&self, tab_id: &str, subscription: u32) -> Result<()> {
        self.terminal
            .detach(&sessions::terminal::tab_key(tab_id), subscription)
    }

    /// Whether a terminal tab's shell runs a command now (M27-T02), asked before the tab closes; no database.
    pub fn term_running_work(&self, tab_id: &str) -> bool {
        self.pty.runs_work(&sessions::terminal::tab_key(tab_id))
    }

    pub fn host_view_open(
        &self,
        key: &str,
        from_seq: &str,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(model::HostViewEvent) -> bool + Send>,
    ) -> Result<model::HostViewAttach> {
        self.host_view_open_with_loss(key, from_seq, cols, rows, on_data, Box::new(|_| {}))
    }

    pub fn host_view_open_with_loss(
        &self,
        key: &str,
        from_seq: &str,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(model::HostViewEvent) -> bool + Send>,
        on_lost: Box<dyn FnOnce(model::HostViewAttach) + Send>,
    ) -> Result<model::HostViewAttach> {
        let from_seq = host_client::view::seq(from_seq)?;
        let adopt = !self.pty.is_alive(key)
            && !self.pty.exit_verified(key)
            && self.pty.has_host_binding(key)?;
        let session = if let Some(tab_id) = key.strip_prefix("tab:") {
            let (owner, _) = tabs::terminal(&self.db, tab_id)?;
            if adopt {
                let session = self.sessions.get(&owner)?;
                self.terminal.reattach_hosted_tab(
                    tab_id,
                    &session,
                    Arc::downgrade(&self.sessions.event_sink()),
                )?;
            }
            None
        } else {
            let session = self
                .sessions
                .get(key.strip_suffix(":shell").unwrap_or(key))?;
            if sessions::terminal::terminal_key(&session) != key || session.host_id != "local" {
                return Err(host_client::unavailable());
            }
            if adopt {
                self.terminal.reattach_hosted(key, &session)?;
            }
            Some(session)
        };
        let view = self
            .pty
            .host_view_open(key, from_seq, cols, rows, on_data, on_lost)?;
        if let Some(session) = session.as_ref() {
            self.terminal.route_hosted_session(key, session);
        }
        Ok(view)
    }

    pub fn host_view_ack(&self, key: &str, subscription: &str, seq: &str) -> Result<()> {
        self.pty.host_views.ack(key, subscription, seq)
    }

    pub fn host_view_detach(&self, key: &str, subscription: &str) -> Result<()> {
        self.pty.host_views.detach(key, subscription)
    }

    pub fn shutdown(&self) {
        self.cancel_checks(None);
        self.terminal.begin_shutdown();
        self.pg.close_all();
        self.cleanup.stop();
        // First: nothing new starts and every waiting team call is released while the agents are stopped.
        self.team.shutdown();
        self.reboots.shutdown();
        // A deliberate exit is not a chat crash; leave its state for restart recovery.
        self.chat.begin_shutdown();
        self.sessions.stop_running();
        // Also close inactive handles and any chat started directly through Core::chat.
        self.chat.shutdown();
        self.login.shutdown();
        match self.settings.get() {
            Ok(settings) if !settings.terminal.keep_terminals_running => {
                self.pty.end_hosted_for_quit()
            }
            Err(error) => {
                tracing::warn!(%error, "could not read terminal lifetime setting on quit")
            }
            _ => {}
        }
        self.pty.shutdown();
        self.hosts.identities.shutdown();
        self.power
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .release();
    }
}

enum HostStartup {
    Native(host_client::HostPaths),
    #[cfg(all(windows, feature = "testing"))]
    Fixture(Option<tokio::io::DuplexStream>),
}

impl Drop for Core {
    fn drop(&mut self) {
        self.cancel_checks(None);
        self.terminal.begin_shutdown();
        self.hosts.identities.shutdown();
        self.cleanup.stop();
        self.team.shutdown();
        self.reboots.shutdown();
        self.pty.shutdown();
        // The agents' callbacks and the runtime's workers end here, while this Core still holds the chat runtime. One that
        // upgraded the runtime's weak self and ran on would hold its last reference: the runtime's drop (its agents ended,
        // its database closed) would then run on that thread after this one, with the data folder still in use.
        // ponytail: each wait is capped at twice KILL_WAIT; a worker stuck longer (a 30 s write to an agent that reads
        // nothing) is left behind, as before.
        let cap = agents::process::KILL_WAIT * 2;
        self.chat.close_callbacks(cap);
        if let Some(rt) = self.rt.take().and_then(|rt| Arc::try_unwrap(rt).ok()) {
            // On a thread of its own: a runtime may not wait inside an async context (a `#[tokio::test]`).
            let _ = std::thread::spawn(move || rt.shutdown_timeout(cap)).join();
        }
    }
}

/// UNC, relative and unset worktree roots have no Windows drive mount.
fn worktree_drive(root: &str) -> Option<String> {
    let root = PathBuf::from(root);
    match root.components().next() {
        Some(std::path::Component::Prefix(prefix)) => match prefix.kind() {
            std::path::Prefix::Disk(drive) | std::path::Prefix::VerbatimDisk(drive) => {
                Some(format!("{}:", char::from(drive).to_ascii_uppercase()))
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod quit_tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::model::{AddMode, AddProjectInput, CreateSessionInput, SessionState};
    use crate::sessions::state::StateInput;

    // S-SE-10
    // A failed session read is unknown work, never a fabricated count.
    #[test]
    fn running_work_reports_uncounted_sessions() {
        let dir = crate::testing::temp_dir();
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime))
            .unwrap();
        core.db
            .conn()
            .execute_batch("ALTER TABLE sessions RENAME TO unavailable_sessions")
            .unwrap();
        assert!(core.sessions.list().is_err());
        assert_eq!(
            serde_json::to_value(core.running_work()).unwrap(),
            serde_json::json!({
                "sessions": 0, "terminals": 0, "kept_local_terminals": 0, "kept_remote_terminals": 0, "uncounted": true
            })
        );
    }

    // S-SE-10
    // general.7b counts busy chats, not idle processes or terminal session states.
    #[test]
    fn running_work_counts_busy_chats() {
        let dir = crate::testing::temp_dir();
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime))
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                mode: SessionMode::Chat,
                ..Default::default()
            })
            .unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::UserSent)
            .unwrap();
        assert_eq!(core.running_work().sessions, 1);
        for event in [
            agents::event::AgentEvent::PermissionRequested {
                request_id: "permission".into(),
                tool: "Bash".into(),
                input: serde_json::json!({}),
                reason: None,
                choices: None,
                deadline: "later".into(),
            },
            agents::event::AgentEvent::QuestionAsked {
                request_id: "question".into(),
                questions: Vec::new(),
                deadline: "later".into(),
            },
        ] {
            core.sessions
                .set_state_input(&session.id, StateInput::UserStopped)
                .unwrap();
            core.sessions
                .set_state_input(&session.id, StateInput::UserSent)
                .unwrap();
            core.sessions
                .set_state_input(&session.id, StateInput::Agent(&event))
                .unwrap();
            assert_eq!(
                core.sessions.get(&session.id).unwrap().state,
                SessionState::NeedsPermission
            );
            assert_eq!(core.running_work().sessions, 1);
        }
        for input in [StateInput::UserStopped, StateInput::Slept] {
            core.sessions.set_state_input(&session.id, input).unwrap();
            assert_eq!(core.running_work(), RunningWork::default());
        }
    }

    // S-SE-10
    // Include auxiliary PTYs even when they have no session row; exclude exited PTYs.
    #[cfg(windows)]
    #[test]
    fn running_work_counts_live_terminals() {
        let dir = crate::testing::temp_dir();
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime))
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                mode: SessionMode::Chat,
                ..Default::default()
            })
            .unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::UserSent)
            .unwrap();
        core.pty
            .open(
                "auxiliary",
                pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: dir.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                pty::PtyHooks::none(),
            )
            .unwrap();
        assert_eq!(
            core.running_work(),
            RunningWork {
                sessions: 1,
                terminals: 1,
                kept_local_terminals: 0,
                kept_remote_terminals: 0,
                uncounted: false,
            }
        );
        core.sessions
            .set_state_input(&session.id, StateInput::UserStopped)
            .unwrap();
        assert_eq!(
            core.running_work(),
            RunningWork {
                sessions: 0,
                terminals: 1,
                kept_local_terminals: 0,
                kept_remote_terminals: 0,
                uncounted: false,
            }
        );
        core.pty.write("auxiliary", "exit\r\n").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while core.pty.is_alive("auxiliary") {
            assert!(
                std::time::Instant::now() < deadline,
                "terminal did not exit"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(core.running_work(), RunningWork::default());
    }
}

#[cfg(test)]
mod auth_status_tests {
    use super::*;
    use crate::{auth::AuthState, error::ErrorCode, model::Provider};

    // S-AC-5 S-AC-14: the window asks about System default or a listed account's folder only. Any other folder starts
    // nothing, and a listed folder that is gone is not made again by the CLI.
    #[cfg(windows)]
    #[test]
    fn auth_status_refuses_a_folder_that_is_not_an_account() {
        let data = crate::testing::temp_dir();
        let core = Core::open(data.path(), Arc::new(events::NullSink)).unwrap();
        let log = data.path().join("cli.log");
        let program = data.path().join("claude-status.cmd");
        std::fs::write(
            &program,
            format!(
                "@echo off\r\necho %*>>\"{}\"\r\necho {{\"loggedIn\":true,\"email\":\"x@example.com\"}}\r\n",
                log.display()
            ),
        )
        .unwrap();
        core.settings
            .set(model::SettingsPatch {
                claude_path: Some(Some(program.to_string_lossy().into())),
                ..Default::default()
            })
            .unwrap();
        let calls = || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .count()
        };
        let elsewhere = data.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let refused = core
            .auth_status(Provider::Claude, elsewhere.to_str())
            .unwrap_err();
        assert_eq!(refused.code(), ErrorCode::NotFound, "{refused}");
        assert_eq!(
            calls(),
            0,
            "the CLI was started on a folder that is no account"
        );
        let listed = data.path().join("listed");
        std::fs::create_dir_all(&listed).unwrap();
        core.accounts
            .add(Provider::Claude, "listed", listed.to_str())
            .unwrap();
        // the folder of a Claude account is not a Codex account's
        assert_eq!(
            core.auth_status(Provider::Codex, listed.to_str())
                .unwrap_err()
                .code(),
            ErrorCode::NotFound
        );
        assert_eq!(calls(), 0);
        assert_eq!(
            core.auth_status(Provider::Claude, listed.to_str())
                .unwrap()
                .state,
            AuthState::LoggedIn
        );
        assert_eq!(
            core.auth_status(Provider::Claude, None).unwrap().state,
            AuthState::LoggedIn
        );
        assert_eq!(calls(), 2);
        std::fs::remove_dir_all(&listed).unwrap();
        assert_eq!(
            core.auth_status(Provider::Claude, listed.to_str())
                .unwrap()
                .state,
            AuthState::LoggedOut
        );
        assert_eq!(calls(), 2);
        assert!(!listed.exists());
        core.shutdown();
    }
}

#[cfg(test)]
mod monitor_tests {
    use super::*;

    #[test]
    fn monitor_is_lazy_and_core_watch_uses_the_same_service() {
        let data = crate::testing::temp_dir();
        let core = Core::open(data.path(), Arc::new(events::NullSink)).unwrap();
        assert!(core.monitor.get().is_none());
        assert_eq!(
            core.host_info("wsl:Ubuntu").unwrap_err().to_string(),
            "host info is only available for this computer for now"
        );
        assert!(core.monitor.get().is_none());
        core.host_info("local").unwrap();
        assert!(core.monitor.get().is_none());
        core.monitor_watch("local").unwrap();
        let service = core.monitor().unwrap();
        assert!(std::ptr::eq(service, core.monitor().unwrap()));
        assert_eq!(service.watched(), ["local"]);
        assert!(core.monitor_history("missing").unwrap().is_empty());
        assert!(core
            .monitor_snapshot()
            .unwrap()
            .iter()
            .all(|s| s.host_id == "local"));
        core.shutdown();
        drop(core);
    }

    // S-VM-4: Core reads each terminal through its job. A chat session's shell counts for the session, a sign-in
    // terminal for none; the call starts no sampler.
    #[cfg(windows)]
    #[test]
    fn monitor_sessions_reads_terminals_and_folds_the_shell() {
        let data = crate::testing::temp_dir();
        let core = Core::open(data.path(), Arc::new(events::NullSink)).unwrap();
        assert!(core.monitor_sessions().is_empty());
        let spec = || pty::PtySpec {
            program: "cmd.exe".into(),
            args: vec!["/D".into(), "/Q".into()],
            cwd: std::env::temp_dir(),
            env: vec![],
            env_remove: Vec::new(),
            cols: 80,
            rows: 24,
        };
        // `t1` is a terminal session's key, `c1:shell` the shell of chat session `c1`, `login:x` a sign-in.
        for key in ["t1", "c1:shell", "login:x"] {
            core.pty.open(key, spec(), pty::PtyHooks::none()).unwrap();
        }
        let first = core.monitor_sessions();
        let ids: Vec<_> = first.iter().map(|u| u.session_id.as_str()).collect();
        assert_eq!(ids, ["c1", "t1"]);
        // the first sight of a session reads 0.0
        assert!(first.iter().all(|u| u.processes >= 1 && u.cpu_pct == 0.0));
        let second = core.monitor_sessions();
        assert_eq!(second.len(), 2);
        assert!(second.iter().all(|u| (0.0..=100.0).contains(&u.cpu_pct)));
        assert!(core.monitor.get().is_none(), "no sampler thread is started");
        core.shutdown();
    }

    #[cfg(windows)]
    #[test]
    fn monitor_worktree_drive_uses_windows_prefix() {
        for (root, expected) in [
            (r"C:\work\trees", Some("C:")),
            ("d:/work/trees", Some("D:")),
            (r"\\?\E:\work\trees", Some("E:")),
            (r"\\server\share\trees", None),
            (r"\\?\UNC\server\share", None),
            ("relative/path", None),
            ("", None),
        ] {
            assert_eq!(worktree_drive(root).as_deref(), expected, "{root}");
        }
    }
}
