use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::accounts::{account_env, AccountService};
use crate::agents::event::AgentEvent;
use crate::model::{Account, AgentKind, Provider, Session, SessionMode};
use crate::pty::{PtyHooks, PtyManager, PtySpec};
use crate::settings::SettingsService;
use crate::{CoreError, Result};

use super::runtime::{RuntimeReporter, SessionRuntime};
use super::state::StateInput;

pub const IDLE_AFTER: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq, Eq)]
pub enum Activity {
    Busy,
    Idle,
    Bell,
}

pub struct ActivityTracker {
    idle_after: Duration,
    last_bytes: Option<Instant>,
    busy: bool,
}

impl ActivityTracker {
    pub fn new(idle_after: Duration) -> Self {
        Self {
            idle_after,
            last_bytes: None,
            busy: false,
        }
    }

    pub fn on_bytes(&mut self, now: Instant, bytes: &[u8]) -> Vec<Activity> {
        if bytes.is_empty() {
            return Vec::new();
        }
        let mut activities = Vec::new();
        if !self.busy {
            activities.push(Activity::Busy);
            self.busy = true;
        }
        self.last_bytes = Some(now);
        if bytes.contains(&0x07) {
            activities.push(Activity::Bell);
        }
        activities
    }

    pub fn tick(&mut self, now: Instant) -> Option<Activity> {
        if self.busy
            && self
                .last_bytes
                .is_some_and(|last| now.saturating_duration_since(last) >= self.idle_after)
        {
            self.busy = false;
            Some(Activity::Idle)
        } else {
            None
        }
    }
}

pub fn terminal_command(
    agent: AgentKind,
    resume_ref: Option<&str>,
    which: impl Fn(&str) -> bool,
) -> (String, Vec<String>) {
    match agent {
        AgentKind::Claude => (
            "claude".into(),
            resume_ref
                .map(|r| vec!["--resume".into(), r.into()])
                .unwrap_or_default(),
        ),
        AgentKind::Codex => ("codex".into(), vec![]),
        AgentKind::Blank => (
            if which("pwsh.exe") {
                "pwsh.exe"
            } else {
                "powershell.exe"
            }
            .into(),
            vec![],
        ),
    }
}

pub fn terminal_key(session: &Session) -> String {
    match session.mode {
        SessionMode::Terminal => session.id.clone(),
        SessionMode::Chat => format!("{}:shell", session.id),
    }
}

pub fn terminal_env(agent: AgentKind, account: Option<&Account>) -> Vec<(String, String)> {
    if agent == AgentKind::Blank {
        return vec![];
    }
    account.map(account_env).unwrap_or_default()
}

pub struct TerminalRuntime {
    pty: Arc<PtyManager>,
    settings: Arc<SettingsService>,
    accounts: OnceLock<Arc<AccountService>>,
    // SessionService owns the router and this runtime. A weak back-reference
    // avoids keeping that entire cycle (and its PTYs) alive after Core is dropped.
    reporter: OnceLock<Weak<dyn RuntimeReporter>>,
    trackers: Mutex<HashMap<String, ActivityTracker>>,
    exited: Condvar,
    weak_self: Weak<TerminalRuntime>,
}

impl TerminalRuntime {
    pub fn new(pty: Arc<PtyManager>, settings: Arc<SettingsService>) -> Arc<TerminalRuntime> {
        let runtime = Arc::new_cyclic(|weak| Self {
            pty,
            settings,
            accounts: OnceLock::new(),
            reporter: OnceLock::new(),
            trackers: Mutex::new(HashMap::new()),
            exited: Condvar::new(),
            weak_self: weak.clone(),
        });
        let weak = Arc::downgrade(&runtime);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(runtime) = weak.upgrade() else { break };
            let mut trackers = runtime.trackers.lock().unwrap();
            for (id, tracker) in trackers.iter_mut() {
                if runtime.pty.is_alive(id) {
                    if let Some(activity) = tracker.tick(Instant::now()) {
                        runtime.report_activity(id, activity);
                    }
                }
            }
        });
        runtime
    }

    pub fn set_reporter(&self, r: Arc<dyn RuntimeReporter>) {
        let _ = self.reporter.set(Arc::downgrade(&r));
    }

    pub fn set_accounts(&self, a: Arc<AccountService>) {
        let _ = self.accounts.set(a);
    }

    fn reporter(&self) -> Option<Arc<dyn RuntimeReporter>> {
        self.reporter.get().and_then(Weak::upgrade)
    }

    fn report_activity(&self, id: &str, activity: Activity) {
        let Some(reporter) = self.reporter() else {
            return;
        };
        match activity {
            Activity::Busy => reporter.report(id, StateInput::UserSent),
            Activity::Idle => reporter.report(
                id,
                StateInput::Agent(&AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                }),
            ),
            Activity::Bell => reporter.bell(id),
        }
    }

    pub fn open_shell(&self, session: &Session, cols: u16, rows: u16) -> Result<()> {
        let (program, args) = terminal_command(AgentKind::Blank, None, on_path);
        self.pty.open(
            &terminal_key(session),
            PtySpec {
                program,
                args,
                cwd: PathBuf::from(&session.cwd),
                env: vec![],
                cols,
                rows,
            },
            PtyHooks::none(),
        )
    }

    /// What `pty_open` does: start the session's PTY when none is running (a terminal session after its exit, or
    /// a chat session's shell on first use), fit it to the view, then give `on_data` the backlog followed by the
    /// live output, in that order.
    pub fn attach(
        &self,
        session: &Session,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<()> {
        let key = terminal_key(session);
        if !self.pty.is_alive(&key) {
            let started = match session.mode {
                SessionMode::Terminal => self.start(session),
                SessionMode::Chat => self.open_shell(session, cols, rows),
            };
            // A view mounted twice in a row (React dev mode) asks twice: the loser only finds it running.
            match started {
                Err(CoreError::Conflict(_)) => {}
                other => other?,
            }
        }
        self.pty.resize(&key, cols, rows)?;
        // The subscriber takes the same lock, so output that arrives while the backlog is still being sent waits for it.
        let sink = Arc::new(Mutex::new(on_data));
        let backlog_turn = sink.lock().unwrap();
        let live = sink.clone();
        let backlog = self
            .pty
            .subscribe(&key, Box::new(move |data| (live.lock().unwrap())(data)))?;
        if !backlog.is_empty() {
            backlog_turn(backlog);
        }
        Ok(())
    }

    /// Sleep for a terminal session, whose process is its PTY: the state goes to Sleeping first, so the exit the kill
    /// causes is recorded and leaves it there, then the PTY ends. Its wake is `start`.
    pub fn sleep(&self, session_id: &str) -> Result<()> {
        if let Some(reporter) = self.reporter() {
            reporter.report(session_id, StateInput::Slept);
        }
        self.stop(session_id)
    }

    /// Keystrokes and pastes from the Terminal tab: to the session's own PTY (`terminal_key`).
    pub fn write(&self, session: &Session, data: &str) -> Result<()> {
        self.pty.write(&terminal_key(session), data)
    }

    pub fn resize(&self, session: &Session, cols: u16, rows: u16) -> Result<()> {
        self.pty.resize(&terminal_key(session), cols, rows)
    }
}

impl SessionRuntime for TerminalRuntime {
    fn start(&self, session: &Session) -> Result<()> {
        // Serialize start, bytes, ticker and exit so an immediate exit cannot be
        // overwritten by Spawned/Idle, and a previous run cannot end a restart.
        let mut trackers = self.trackers.lock().unwrap();
        if self.pty.is_alive(&session.id) {
            return Err(CoreError::Conflict(format!(
                "PTY already alive: {}",
                session.id
            )));
        }
        // PtyManager clears alive just before invoking on_exit. Finish reporting
        // that exit before starting a replacement under the same key.
        while trackers.contains_key(&session.id) {
            trackers = self.exited.wait(trackers).unwrap();
            if self.pty.is_alive(&session.id) {
                return Err(CoreError::Conflict(format!(
                    "PTY already alive: {}",
                    session.id
                )));
            }
        }
        let reporter = self.reporter();
        if let Some(r) = &reporter {
            r.report(&session.id, StateInput::Spawned);
        }
        let result = (|| {
            let settings = self.settings.get()?;
            let resume_ref = reporter
                .as_ref()
                .map(|r| r.agent_ref(&session.id))
                .transpose()?
                .flatten();
            let (mut program, args) =
                terminal_command(session.agent, resume_ref.as_deref(), on_path);
            let override_path = match session.agent {
                AgentKind::Claude => settings.claude_path,
                AgentKind::Codex => settings.codex_path,
                AgentKind::Blank => None,
            };
            if let Some(path) = override_path {
                program = path;
            }
            let account = match (session.agent, self.accounts.get()) {
                (AgentKind::Blank, _) | (_, None) => None,
                (agent, Some(accounts)) => match &session.account_id {
                    Some(id) => Some(accounts.get(id)?),
                    None => accounts.default_for(match agent {
                        AgentKind::Claude => Provider::Claude,
                        AgentKind::Codex => Provider::Codex,
                        AgentKind::Blank => unreachable!(),
                    })?,
                },
            };
            trackers.insert(session.id.clone(), ActivityTracker::new(IDLE_AFTER));
            let bytes_runtime = self.weak_self.clone();
            let exit_runtime = self.weak_self.clone();
            let bytes_id = session.id.clone();
            let exit_id = session.id.clone();
            self.pty.open(
                &session.id,
                PtySpec {
                    program,
                    args,
                    cwd: PathBuf::from(&session.cwd),
                    env: terminal_env(session.agent, account.as_ref()),
                    cols: 80,
                    rows: 24,
                },
                PtyHooks {
                    on_bytes: Box::new(move |bytes| {
                        let Some(runtime) = bytes_runtime.upgrade() else {
                            return;
                        };
                        let mut trackers = runtime.trackers.lock().unwrap();
                        if let Some(tracker) = trackers.get_mut(&bytes_id) {
                            for activity in tracker.on_bytes(Instant::now(), bytes) {
                                runtime.report_activity(&bytes_id, activity);
                            }
                        }
                    }),
                    on_exit: Box::new(move |code| {
                        let Some(runtime) = exit_runtime.upgrade() else {
                            return;
                        };
                        let mut trackers = runtime.trackers.lock().unwrap();
                        trackers.remove(&exit_id);
                        if let Some(r) = runtime.reporter() {
                            r.exited(&exit_id, code);
                        }
                        runtime.exited.notify_all();
                    }),
                },
            )
        })();
        if result.is_err() {
            trackers.remove(&session.id);
            if let Some(r) = reporter {
                r.exited(&session.id, None);
            }
            self.exited.notify_all();
            // SessionService::create appends Error with the returned spawn error.
        }
        result
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        if self.pty.is_alive(session_id) {
            self.pty.kill(session_id)
        } else {
            Ok(())
        }
    }

    fn is_running(&self, session_id: &str) -> bool {
        self.pty.is_alive(session_id)
    }
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionState, WorkStatus};

    fn mk_session(id: &str, mode: SessionMode) -> Session {
        Session {
            id: id.into(),
            project_id: "p".into(),
            worktree: None,
            cwd: std::env::temp_dir().to_string_lossy().into_owned(),
            host_id: "local".into(),
            account_id: None,
            parent_id: None,
            title: "test".into(),
            creature: "triton".into(),
            auto_named: true,
            agent: AgentKind::Blank,
            mode,
            state: SessionState::Starting,
            work_status: WorkStatus::InProgress,
            note: String::new(),
            pinned: false,
            ticket: None,
            unread: false,
            created_at: String::new(),
            updated_at: String::new(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
        }
    }

    #[test]
    fn terminal_command_per_agent() {
        assert_eq!(
            terminal_command(AgentKind::Claude, None, |_| true),
            ("claude".into(), vec![])
        );
        assert_eq!(
            terminal_command(AgentKind::Claude, Some("abc"), |_| true),
            ("claude".into(), vec!["--resume".into(), "abc".into()])
        );
        assert_eq!(
            terminal_command(AgentKind::Codex, Some("abc"), |_| true),
            ("codex".into(), vec![])
        );
        assert_eq!(
            terminal_command(AgentKind::Blank, None, |p| p == "pwsh.exe").0,
            "pwsh.exe"
        );
        assert_eq!(
            terminal_command(AgentKind::Blank, None, |_| false).0,
            "powershell.exe"
        );
    }

    #[test]
    fn terminal_env_uses_account_folder() {
        let mut a = crate::model::Account {
            id: "1".into(),
            provider: crate::model::Provider::Claude,
            label: "x".into(),
            config_dir: Some("D:\\cfg".into()),
            is_default: true,
        };
        assert_eq!(
            terminal_env(AgentKind::Claude, Some(&a)),
            vec![("CLAUDE_CONFIG_DIR".into(), "D:\\cfg".into())]
        );
        a.provider = crate::model::Provider::Codex;
        assert_eq!(
            terminal_env(AgentKind::Codex, Some(&a)),
            vec![("CODEX_HOME".into(), "D:\\cfg".into())]
        );
        assert!(terminal_env(AgentKind::Blank, Some(&a)).is_empty());
        assert!(terminal_env(AgentKind::Claude, None).is_empty());
    }

    #[test]
    fn tracker_reports_transitions_once() {
        let t0 = Instant::now();
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(a.on_bytes(t0, b"x"), vec![Activity::Busy]);
        for i in 1..20 {
            assert!(a
                .on_bytes(t0 + Duration::from_millis(500 * i), b"y")
                .is_empty());
            assert_eq!(a.tick(t0 + Duration::from_millis(500 * i)), None);
        }
    }

    #[test]
    fn tracker_idle_after_two_seconds() {
        let t0 = Instant::now();
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(a.tick(t0 + Duration::from_secs(2)), None);
        a.on_bytes(t0, b"x");
        assert_eq!(a.tick(t0 + Duration::from_millis(1999)), None);
        assert_eq!(a.tick(t0 + Duration::from_secs(2)), Some(Activity::Idle));
        assert_eq!(a.tick(t0 + Duration::from_secs(5)), None);
        assert_eq!(
            a.on_bytes(t0 + Duration::from_secs(6), b"z"),
            vec![Activity::Busy]
        );
    }

    #[test]
    fn tracker_bell() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(
            a.on_bytes(Instant::now(), b"a\x07"),
            vec![Activity::Busy, Activity::Bell]
        );
        assert_eq!(
            a.on_bytes(Instant::now(), b"\x07\x07"),
            vec![Activity::Bell]
        );
    }

    #[test]
    fn terminal_key_by_mode() {
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Terminal)), "s");
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Chat)), "s:shell");
    }
}
