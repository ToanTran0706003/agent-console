pub mod accounts;
pub mod agents;
pub mod db;
pub mod error;
pub mod events;
pub mod files;
pub mod git;
pub mod health;
pub mod hosts;
pub mod ids;
pub mod ledger;
pub mod model;
pub mod names;
pub mod notify_rules;
pub mod open;
pub mod power;
pub mod proc;
pub mod projects;
pub mod pty;
pub mod sessions;
pub mod settings;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod usage;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub use error::{CoreError, Result};

use accounts::AccountService;
use db::Db;
use events::EventSink;
use hosts::HostService;
use ledger::service::LedgerService;
use model::{AppInfo, Session, SessionMode};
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

/// Everything the app can do, behind one handle. Every service is an `Arc` so that runtimes
/// and other services can hold clones of the ones they need.
pub struct Core {
    pub db: Arc<Db>,
    pub accounts: Arc<AccountService>,
    pub settings: Arc<SettingsService>,
    pub projects: Arc<ProjectService>,
    pub hosts: Arc<HostService>,
    pub sessions: Arc<SessionService>,
    pub pty: Arc<PtyManager>,
    pub terminal: Arc<TerminalRuntime>,
    pub chat: Arc<ChatRuntime>,
    pub queue: Arc<QueueStore>,
    pub usage: Arc<UsageTracker>,
    pub ledger: Arc<LedgerService>,
    pub power: Arc<Mutex<KeepAwakeGuard>>,
    pub rt: Option<Arc<tokio::runtime::Runtime>>,
    pub data_dir: PathBuf,
}

impl Core {
    pub fn create_session(&self, input: model::CreateSessionInput) -> Result<model::Session> {
        let session = self.sessions.create(input)?;
        self.ledger.on_session_created(&session)?;
        self.sessions.get(&session.id)
    }

    /// Opens the app data: creates `data_dir` and `agent-console.db` inside it, migrates the
    /// schema. Fails with a readable error (never a panic) when the folder or database is unusable.
    pub fn open(data_dir: &Path, sink: Arc<dyn EventSink>) -> Result<Core> {
        Self::open_inner(data_dir, sink, None)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn open_with_runtime(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        runtime: Arc<dyn SessionRuntime>,
    ) -> Result<Core> {
        Self::open_inner(data_dir, sink, Some(runtime))
    }

    fn open_inner(
        data_dir: &Path,
        sink: Arc<dyn EventSink>,
        runtime: Option<Arc<dyn SessionRuntime>>,
    ) -> Result<Core> {
        std::fs::create_dir_all(data_dir)?;
        let db = Arc::new(Db::open(&data_dir.join("agent-console.db"))?);
        #[cfg(windows)]
        let backend = Box::new(power::Win32Power::new());
        #[cfg(not(windows))]
        let backend = Box::new(power::NoopPower);
        let power = Arc::new(Mutex::new(KeepAwakeGuard::new(backend)));
        let sink: Arc<dyn EventSink> = Arc::new(PowerSink::new(sink, power.clone(), db.clone())?);
        let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
        let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
        let hosts = Arc::new(HostService::new(db.clone()));
        hosts.ensure_local()?;
        let pty = PtyManager::new();
        let terminal = TerminalRuntime::new(pty.clone(), settings.clone());
        let accounts = Arc::new(AccountService::new(db.clone()));
        terminal.set_accounts(accounts.clone());
        let router = Arc::new(RuntimeRouter::new(terminal.clone(), Arc::new(NoopRuntime)));
        let sessions = SessionService::new(
            db.clone(),
            sink.clone(),
            runtime.unwrap_or_else(|| router.clone()),
            settings.clone(),
            Arc::clone(&projects),
        );
        terminal.set_reporter(sessions.clone());
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
        );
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
        let ledger = Arc::new(LedgerService::new(
            db.clone(),
            Arc::clone(&projects),
            sessions.clone(),
            accounts.clone(),
            settings.clone(),
            sink,
        ));
        sessions.recover_after_restart()?;
        Ok(Core {
            db,
            accounts,
            settings,
            projects,
            hosts,
            sessions,
            pty,
            terminal,
            chat,
            queue,
            usage,
            ledger,
            power,
            rt: Some(rt),
            data_dir: data_dir.to_path_buf(),
        })
    }

    /// Ends a session's process and keeps its worktree and transcript: a chat session's agent (`ChatRuntime::sleep`),
    /// a terminal session's PTY. The mode picks the runtime because only that one owns the process.
    pub fn sleep_session(&self, id: &str) -> Result<Session> {
        match self.sessions.get(id)?.mode {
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
                self.terminal.start(&session)?;
                self.sessions.get(id)
            }
        }
    }

    pub fn shutdown(&self) {
        // A deliberate exit is not a chat crash; leave its state for restart recovery.
        self.chat.begin_shutdown();
        self.sessions.stop_running();
        // Also close inactive handles and any chat started directly through Core::chat.
        self.chat.shutdown();
        self.pty.kill_all();
        self.power
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .release();
    }

    /// App and tool versions for the About page; a tool that is missing or fails is `None`.
    pub fn app_info(&self) -> AppInfo {
        AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: self.data_dir.to_string_lossy().into_owned(),
            git_version: proc::first_line_of("git", &["--version"]),
            claude_version: proc::first_line_of("claude", &["--version"]),
            codex_version: proc::first_line_of("codex", &["--version"]),
            default_ledger_template: ledger::DEFAULT_LEDGER_TEMPLATE.into(),
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take().and_then(|rt| Arc::try_unwrap(rt).ok()) {
            rt.shutdown_background();
        }
    }
}
