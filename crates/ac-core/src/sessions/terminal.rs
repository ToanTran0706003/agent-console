use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, Weak};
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
    /// Any BEL byte, the one that ends a window title included: the session turns unread.
    Bell,
    /// A BEL that rings (see `tracker_the_bel_that_ends_a_title_does_not_ring`): what a toast is for.
    Ring,
}

/// Where the output is, as far as a bell goes. ConPTY ends the window title it sends (`ESC ] 0 ; title BEL`) with a BEL
/// that rings nothing, and so do the OSC strings a shell writes (prompt marks, the working folder); a BEL inside a DCS,
/// SOS, PM or APC string is payload. The terminal on screen reads them the same way. Fixed state: no payload is kept.
/// (CAN and SUB end a string on screen too; here only ST, an ESC and, for OSC, a BEL do.)
#[derive(Clone, Copy)]
enum Escape {
    Text,
    /// Right after an ESC.
    Esc,
    /// Inside `ESC ]`, up to its BEL, its ST or the ESC that cuts it short.
    Osc,
    /// Inside `ESC P`, `ESC X`, `ESC ^` or `ESC _`, up to its ST or the ESC that cuts it short.
    Str,
}

impl Escape {
    /// Moves over one byte; true when that byte is a bell that rings.
    fn step(&mut self, byte: u8) -> bool {
        let (next, rings) = match (*self, byte) {
            (_, 0x1b) => (Self::Esc, false),
            (Self::Osc, 0x07) => (Self::Text, false),
            (Self::Osc, _) => (Self::Osc, false),
            (Self::Str, _) => (Self::Str, false),
            (Self::Esc, b']') => (Self::Osc, false),
            (Self::Esc, b'P' | b'X' | b'^' | b'_') => (Self::Str, false),
            (state, 0x07) => (state, true),
            _ => (Self::Text, false),
        };
        *self = next;
        rings
    }
}

pub struct ActivityTracker {
    idle_after: Duration,
    last_bytes: Option<Instant>,
    busy: bool,
    escape: Escape,
    /// The last byte was C2, the first of a C1 control in UTF-8.
    c2: bool,
}

impl ActivityTracker {
    pub fn new(idle_after: Duration) -> Self {
        Self {
            idle_after,
            last_bytes: None,
            busy: false,
            escape: Escape::Text,
            c2: false,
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
        let mut rang = false;
        for &byte in bytes {
            if self.c2 && (0x80..0xa0).contains(&byte) {
                // A C1 control is U+0080..U+009F, `C2 80..C2 9F` in UTF-8, and means the ESC sequence of the same
                // letter: U+009D is ESC ], U+009C is ESC \. A lone 0x9D or 0x9C ends some other character (ờ is
                // E1 BB 9D).
                self.escape.step(0x1b);
                self.escape.step(byte - 0x40);
            } else {
                rang |= self.escape.step(byte);
            }
            self.c2 = byte == 0xc2;
        }
        if bytes.contains(&0x07) {
            activities.push(Activity::Bell);
        }
        if rang {
            activities.push(Activity::Ring);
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
        AgentKind::Blank => (super::hooks::spawn::shell(which), vec![]),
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
    operations: Mutex<HashMap<String, Weak<Mutex<()>>>>,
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
            operations: Mutex::new(HashMap::new()),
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

    fn operation(&self, id: &str) -> Arc<Mutex<()>> {
        let mut operations = self
            .operations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        operations.retain(|_, operation| operation.strong_count() > 0);
        if let Some(operation) = operations.get(id).and_then(Weak::upgrade) {
            return operation;
        }
        let operation = Arc::new(Mutex::new(()));
        operations.insert(id.into(), Arc::downgrade(&operation));
        operation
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
            Activity::Ring => reporter.ring(id),
        }
    }

    pub fn open_shell(&self, session: &Session, cols: u16, rows: u16) -> Result<()> {
        let operation = self.operation(&session.id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let settings = self.settings.get()?;
        let (program, args) = terminal_command(AgentKind::Blank, None, on_path);
        let mut spec = PtySpec {
            program,
            args,
            cwd: PathBuf::from(&session.cwd),
            env: vec![],
            cols,
            rows,
        };
        super::hooks::spawn::command_spec(&settings, AgentKind::Blank, &mut spec)?;
        self.pty
            .open(&terminal_key(session), spec, PtyHooks::none())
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
        self.pty.watch(&key, on_data)
    }

    /// Sleep for a terminal session, whose process is its PTY: the state goes to Sleeping first, so the exit the kill
    /// causes is recorded and leaves it there, then the PTY ends. Its wake is `start`.
    pub fn sleep(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.sleep_locked(session_id)
    }

    /// "Dừng" in Settings › Terminal: a PTY that runs a terminal session is put to sleep (a user stop, so no error
    /// state and no toast, S-NT-2); any other PTY (a chat session's shell, a sign-in) is just killed.
    pub fn kill(&self, key: &str) -> Result<()> {
        let session_pty = self.trackers.lock().unwrap().contains_key(key);
        if session_pty {
            self.sleep(key)
        } else {
            self.pty.kill(key)
        }
    }

    /// Stop every live PTY using the same session state transitions as a single kill.
    pub fn kill_all(&self) -> Result<u32> {
        self.kill_all_entries(self.pty.list())
    }

    fn kill_all_entries(
        &self,
        entries: impl IntoIterator<Item = crate::pty::PtyInfo>,
    ) -> Result<u32> {
        let mut ended = 0;
        let mut error = None;
        for entry in entries {
            let operation = self.operation(&entry.id);
            let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
            if !self.pty.is_alive(&entry.id) {
                continue;
            }
            if self.trackers.lock().unwrap().contains_key(&entry.id) {
                if let Some(reporter) = self.reporter() {
                    reporter.report(&entry.id, StateInput::Slept);
                }
            }
            match self.pty.kill_if_alive(&entry.id) {
                Ok(true) => ended += 1,
                Ok(false) | Err(CoreError::NotFound(_)) => {}
                Err(failure) => {
                    error.get_or_insert(failure);
                }
            }
        }
        error.map_or(Ok(ended), Err)
    }

    fn sleep_locked(&self, session_id: &str) -> Result<()> {
        if let Some(reporter) = self.reporter() {
            reporter.report(session_id, StateInput::Slept);
        }
        self.stop_locked(session_id)
    }

    fn stop_locked(&self, session_id: &str) -> Result<()> {
        if self.pty.is_alive(session_id) {
            self.pty.kill(session_id)
        } else {
            Ok(())
        }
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
    fn forget(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.pty.forget(session_id)?;
        self.pty.forget(&format!("{session_id}:shell"))
    }

    fn start(&self, session: &Session) -> Result<()> {
        let operation = self.operation(&session.id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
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
            let account = match (session.agent, self.accounts.get()) {
                (AgentKind::Blank, _) | (_, None) => None,
                (agent, Some(accounts)) => accounts.default_for(match agent {
                    AgentKind::Claude => Provider::Claude,
                    AgentKind::Codex => Provider::Codex,
                    AgentKind::Blank => unreachable!(),
                })?,
            };
            if let Some(reporter) = reporter.as_ref() {
                reporter.bind_account(&session.id, account.as_ref().map(|a| a.id.as_str()))?;
            }
            let resume_ref = reporter
                .as_ref()
                .map(|r| r.agent_ref(&session.id))
                .transpose()?
                .flatten();
            let (mut program, args) =
                terminal_command(session.agent, resume_ref.as_deref(), on_path);
            let override_path = match session.agent {
                AgentKind::Claude => settings.claude_path.clone(),
                AgentKind::Codex => settings.codex_path.clone(),
                AgentKind::Blank => None,
            };
            if let Some(path) = override_path {
                program = path;
            }
            let mut spec = PtySpec {
                program,
                args,
                cwd: PathBuf::from(&session.cwd),
                env: terminal_env(session.agent, account.as_ref()),
                cols: 80,
                rows: 24,
            };
            super::hooks::spawn::command_spec(&settings, session.agent, &mut spec)?;
            trackers.insert(session.id.clone(), ActivityTracker::new(IDLE_AFTER));
            let bytes_runtime = self.weak_self.clone();
            let exit_runtime = self.weak_self.clone();
            let bytes_id = session.id.clone();
            let exit_id = session.id.clone();
            self.pty.open(
                &session.id,
                spec,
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
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.stop_locked(session_id)
    }

    fn stop_then(&self, session_id: &str, change: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        // An exit callback can run while deletion is still removing the worktree.
        if self.is_running(session_id) {
            self.sleep_locked(session_id)?;
        }
        change()
    }

    fn is_running(&self, session_id: &str) -> bool {
        self.pty.is_alive(session_id)
    }
}

fn on_path(program: &str) -> bool {
    crate::proc::resolve_program(program).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionState, WorkStatus};

    // S-SE-3: a snapshot can outlive a sign-in PTY or an exited shell.
    #[cfg(windows)]
    #[test]
    fn kill_all_skips_ptys_forgotten_before_their_turn() {
        kill_all_with_stale_snapshot(true);
    }

    // S-SE-3
    #[cfg(windows)]
    #[test]
    fn kill_all_does_not_count_ptys_dead_before_their_turn() {
        kill_all_with_stale_snapshot(false);
    }

    #[cfg(windows)]
    fn kill_all_with_stale_snapshot(forget: bool) {
        let data = tempfile::tempdir().unwrap();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        for key in ["a-live", "b-stale", "c-live"] {
            core.pty
                .open(
                    key,
                    PtySpec {
                        program: "cmd.exe".into(),
                        args: vec!["/D".into(), "/Q".into()],
                        cwd: data.path().to_path_buf(),
                        env: vec![],
                        cols: 80,
                        rows: 24,
                    },
                    PtyHooks::none(),
                )
                .unwrap();
        }
        let entries = core.pty.list().into_iter().inspect(|entry| {
            if entry.id == "b-stale" {
                if forget {
                    core.pty.forget(&entry.id).unwrap();
                } else {
                    core.pty.kill(&entry.id).unwrap();
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while core.pty.is_alive(&entry.id) {
                        assert!(Instant::now() < deadline, "PTY did not exit");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        });
        let result = core.terminal.kill_all_entries(entries);
        core.pty.kill_all();
        assert_eq!(result.unwrap(), 2);
    }

    // S-TM-2, S-TM-3
    #[cfg(windows)]
    #[test]
    fn concurrent_wake_and_sleep_ends_sleeping_without_live_pty() {
        use crate::{
            events::RecordingSink,
            model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch},
            Core,
        };
        use std::sync::mpsc;
        let data = tempfile::tempdir().unwrap();
        let core = Core::open(data.path(), RecordingSink::new()).unwrap();
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some("cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        core.sleep_session(&session.id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while core.pty.is_alive(&session.id)
            || core
                .terminal
                .trackers
                .lock()
                .unwrap()
                .contains_key(&session.id)
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        *core.pty.before_spawn.lock().unwrap() = Some(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        let core = Arc::new(core);
        let waking = core.clone();
        let id = session.id.clone();
        let wake = std::thread::spawn(move || waking.wake_session(&id));
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let sleeping = core.clone();
        let id = session.id.clone();
        let (slept_tx, slept_rx) = mpsc::channel();
        let sleep = std::thread::spawn(move || {
            let result = sleeping.sleep_session(&id);
            slept_tx.send(()).unwrap();
            result
        });
        let returned_during_start = slept_rx.recv_timeout(Duration::from_millis(500)).is_ok();
        let state_during_start = core.sessions.get(&session.id).unwrap().state;
        release_tx.send(()).unwrap();
        wake.join().unwrap().unwrap();
        sleep.join().unwrap().unwrap();
        // Cleanup before asserting so even a regression leaves no shell behind.
        let deadline = Instant::now() + Duration::from_secs(5);
        while core.pty.is_alive(&session.id) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let live = core.pty.is_alive(&session.id);
        core.pty.kill_all();
        assert_eq!(
            state_during_start,
            SessionState::Starting,
            "sleep changed state before wake finished starting"
        );
        assert!(
            !returned_during_start,
            "sleep returned before wake finished starting"
        );
        assert!(!live, "wake left a live PTY after sleep");
        assert_eq!(
            core.sessions.get(&session.id).unwrap().state,
            SessionState::Sleeping
        );
    }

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
            last_seen_seq: None,
            created_at: String::new(),
            updated_at: String::new(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
            team: None,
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
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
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
            vec![Activity::Busy, Activity::Bell, Activity::Ring]
        );
        assert_eq!(
            a.on_bytes(Instant::now(), b"\x07\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
    }

    // S-NT-1: ConPTY sends a shell's window title as `ESC ] 0 ; title BEL`, when the shell starts and whenever its
    // title changes: that BEL still turns the session unread (`Bell`), but it is no bell to toast about (`Ring`)
    #[test]
    fn tracker_the_bel_that_ends_a_title_does_not_ring() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        let now = Instant::now();
        assert_eq!(
            a.on_bytes(
                now,
                b"\x1b[m\x1b]0;C:\\windows\\system32\\cmd.exe\x07\x1b[?25h"
            ),
            vec![Activity::Busy, Activity::Bell]
        );
        // a title that arrives in two reads, and one that ends with ESC \ instead of BEL
        assert!(a.on_bytes(now, b"\x1b]0;C:\\win").is_empty());
        assert_eq!(
            a.on_bytes(now, b"dows\\cmd.exe - exit\x07"),
            vec![Activity::Bell]
        );
        assert!(a.on_bytes(now, b"\x1b]2;title\x1b\\").is_empty());
    }

    // S-NT-1
    #[test]
    fn tracker_a_bel_after_a_title_or_inside_another_sequence_rings() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        let now = Instant::now();
        assert_eq!(
            a.on_bytes(now, b"\x1b]0;t\x07\x07"),
            vec![Activity::Busy, Activity::Bell, Activity::Ring]
        );
        assert_eq!(
            a.on_bytes(now, b"\x1b[31m\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
        // a title cut short by the next escape sequence ends there
        assert_eq!(
            a.on_bytes(now, b"\x1b]0;t\x1b[0m\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
    }

    /// The characters ờ (E1 BB 9D), Ờ (E1 BB 9C), ĝ (C4 9D) and Ŝ (C5 9C): the output is UTF-8, so the 0x9C and 0x9D in
    /// them end those characters and are no C1 controls.
    const BYTES_9C_AND_9D: &str = "th\u{1edd} \u{1edc} \u{11d}\u{15c}";

    /// `stream` rings `expected` times however its reads are cut: in one, in two at every offset, byte by byte. (The
    /// tracker says `Ring` once per read, so `stream` holds one bell that rings at most.)
    fn assert_rings(stream: &[u8], expected: usize) {
        let count = |reads: &[&[u8]]| {
            let mut tracker = ActivityTracker::new(IDLE_AFTER);
            let now = Instant::now();
            reads
                .iter()
                .flat_map(|read| tracker.on_bytes(now, read))
                .filter(|activity| *activity == Activity::Ring)
                .count()
        };
        assert_eq!(count(&[stream]), expected, "{stream:?} in one read");
        for at in 1..stream.len() {
            let cut = count(&[&stream[..at], &stream[at..]]);
            assert_eq!(cut, expected, "{stream:?} cut at {at}");
        }
        let bytes: Vec<&[u8]> = stream.chunks(1).collect();
        assert_eq!(count(&bytes), expected, "{stream:?} a byte at a time");
    }

    // S-NT-1: whatever the reads are, ESC ] .. BEL rings nothing and a bell after ESC ] .. ESC \ rings once
    #[test]
    fn tracker_reads_cut_anywhere_ring_as_the_whole_does() {
        assert_rings(b"\x1b[m\x1b]0;C:\\windows\\cmd.exe\x07\x1b[?25h", 0);
        assert_rings(b"\x1b]0;title\x1b\\", 0);
        assert_rings(b"\x1b]0;title\x1b\\\x07", 1);
        assert_rings(b"\x1b]0;title\x07\x07", 1);
    }

    // S-NT-1: a title that holds the bytes 0x9C and 0x9D still ends at its BEL or its ESC \
    #[test]
    fn tracker_the_bytes_9c_and_9d_inside_a_title_do_not_end_it() {
        let title = BYTES_9C_AND_9D;
        assert!(title.as_bytes().contains(&0x9c) && title.as_bytes().contains(&0x9d));
        assert_rings(format!("\x1b]0;{title}\x07").as_bytes(), 0);
        assert_rings(format!("\x1b]0;{title}\x07\x07").as_bytes(), 1);
        assert_rings(format!("\x1b]0;{title}\x1b\\\x07").as_bytes(), 1);
    }

    // S-NT-1: a C1 control is U+0080..U+009F, so `C2 9D` is OSC and `C2 9C` is ST, the same as ESC ] and ESC \;
    // a lone 0x9D or 0x9C is the middle of some other character
    #[test]
    fn tracker_c1_osc_and_st_are_the_utf8_code_points_u009d_and_u009c() {
        assert_rings(b"\xc2\x9d0;t\x07", 0);
        assert_rings(b"\xc2\x9d0;t\x07\x07", 1);
        assert_rings(b"\xc2\x9d0;t\xc2\x9c\x07", 1);
        assert_rings(b"\xc2\x9d0;t\x1b\\\x07", 1);
        assert_rings(b"\x1b]0;t\xc2\x9c\x07", 1);
        assert_rings(b"\x9d0;t\x07", 1);
        assert_rings(b"\x1b]0;t\x9c\x07", 0);
    }

    // S-NT-1: a BEL inside a DCS, SOS, PM or APC string is its payload, whether it was opened as ESC P, ESC X, ESC ^ or
    // ESC _ or as its C1 control; the string ends at ST, and a bell right after that rings once
    #[test]
    fn tracker_a_bel_inside_a_dcs_sos_pm_or_apc_string_does_not_ring() {
        let starts = ["\x1bP", "\x1bX", "\x1b^", "\x1b_"];
        for start in starts
            .into_iter()
            .chain(["\u{90}", "\u{98}", "\u{9e}", "\u{9f}"])
        {
            let assert_after =
                |rest: &str, expected| assert_rings(format!("{start}{rest}").as_bytes(), expected);
            assert_after("q\x07\x07\x1b\\", 0);
            assert_after("q\x07\x1b\\\x07", 1);
            assert_after("q\x07\u{9c}\x07", 1);
            assert_after(&format!("{BYTES_9C_AND_9D}\x07\x1b\\\x07"), 1);
        }
    }

    #[test]
    fn terminal_key_by_mode() {
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Terminal)), "s");
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Chat)), "s:shell");
    }
}
