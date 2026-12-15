use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError, Weak};
use std::time::{Duration, Instant};

use crate::accounts::AccountService;
use crate::agent_switch::model::{LimitHit, SwitchBlock, SwitchResult};
use crate::agents::event::AgentEvent;
use crate::agents::process::ProcessKiller;
use crate::agents::{AgentHandle, Attachment, Inbound, ModeChange, SpawnOptions, UNSENT};
use crate::db::agent_switch::{self as switch_db, Pointers};
use crate::error::ErrorCode;
use crate::events::{CoreEvent, EventSink};
use crate::ids::{new_id, now_rfc3339};
use crate::model::{
    Account, AgentCommand, AgentKind, AgentModel, PermissionMode, Provider, QueueHold,
    QueuedMessage, SendOutcome, Session, SessionState, TeamRole, TranscriptItem,
};
use crate::settings::SettingsService;
use crate::team::TeamService;
use crate::usage::UsageTracker;
use crate::{CoreError, Result};

use super::delivery::{self, Origin};
use super::queue::QueueStore;
use super::runtime::SessionRuntime;
use super::state::StateInput;
use super::SessionService;

mod asks;
use asks::PendingAsk;

#[derive(Default)]
struct AgentState {
    generation: String,
    active: bool,
    /// The app ended this agent for lack of work (`SessionRuntime::sleep_if`: a session left idle, a team worker that
    /// finished its turn), and nothing has started or stopped it since: a team lead's message may start it again. Every
    /// start and every other sleep clears it.
    idle_slept: bool,
    usage_account: Option<String>,
    // Outer None means never bound; Some(None) means the CLI's System default.
    launch_account: Option<Option<String>>,
    /// Whether this generation got ready (Claude: its reply to `initialize`; Codex: its thread) or ended or failed first:
    /// what `switch_to` waits for, with `RunningAgent::ready`. `None` until one of them comes.
    ready: Option<bool>,
    /// What ends this generation's process tree without the handle's lock (S-RS-6): set with the handle.
    killer: Option<ProcessKiller>,
    /// Stop asked this generation's turn to end and it has not ended yet: the grace timer then ends the agent (S-RS-6).
    stopping: bool,
    /// Stop ended this generation before its process was handed over: the start ends that process (S-RS-6).
    ended_while_starting: bool,
    /// `release_off_account` found this generation in a turn on an account that is no longer the choice: it ends once
    /// the turn is over (S-AC-16).
    off_account: bool,
}

/// What `release_off_account` did to a chat's agent (S-AC-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Release {
    /// No agent runs.
    NotRunning,
    /// It runs on the choice already.
    Same,
    /// It was idle on another account and ended: its next message starts it on the choice.
    Stopped,
    /// It is in a turn on another account: it finishes that turn there and ends then.
    AfterTurn,
}

/// What a send with a client id answered (S-RS-13): its outcome, or its error as the window gets it.
type SentAnswer = std::result::Result<SendOutcome, (ErrorCode, String)>;

/// The session's operation lock if it comes within `wait`: Stop does not wait longer for a send that waits on the agent.
fn lock_within(mutex: &Mutex<()>, wait: Duration) -> Option<MutexGuard<'_, ()>> {
    let deadline = Instant::now() + wait;
    loop {
        match mutex.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() >= deadline => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// How long a switch waits for the new agent to get ready, as the Codex adapter waits for its thread.
const READY_WAIT: Duration = Duration::from_secs(30);

/// How long Stop waits for the session's operation lock before it ends the agent (S-RS-6, ruling 3).
pub const STOP_LOCK_WAIT: Duration = Duration::from_millis(500);
/// How long a turn has to end after Stop asked it to before the agent is ended (S-RS-6).
pub const STOP_GRACE: Duration = Duration::from_secs(10);
/// How many client ids of sends each session remembers (S-RS-13, ruling 7). Memory only.
pub const SENT_IDS_KEPT: usize = 64;
/// How long a working agent may say nothing before its session is marked stalled (S-RS-7).
pub const STALL_AFTER: Duration = Duration::from_secs(300);
/// How often the runtime looks for stalled agents (S-RS-7).
pub const STALL_CHECK: Duration = Duration::from_secs(30);

/// A switch the user confirmed, as `agent_switch::service::switch_agent` worked it out (S-SW-1, ARCHITECTURE §17.1).
pub(crate) struct SwitchPlan {
    pub to: AgentKind,
    /// `None`: System default.
    pub account_id: Option<String>,
    /// The target's own parked conversation; `None` starts a new one.
    pub resume_ref: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: PermissionMode,
    /// The brief as confirmed; `None` sends nothing.
    pub brief: Option<String>,
    pub handoff_id: Option<String>,
    /// The agent the plan was made on: a session that moved meanwhile is not switched.
    pub from: AgentKind,
    /// The current conversation's key in `session_conversations`.
    pub from_key: String,
    pub remind_on_reset: bool,
}

/// What a message sent with [`ChatRuntime::send_gated`] is about to do to the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// It waits for the end of the agent's turn: how many messages wait already.
    Queue(usize),
    /// The agent does not run: it is started for this message.
    Wake,
    /// All runtime checks passed; the message is about to reach the handle.
    Send,
}

#[derive(Clone, Copy)]
enum QueueDelivery<'a> {
    Turn(&'a str, &'a str),
    Released(&'a str),
    Immediate(&'a str),
}

struct DeferredOutput {
    generation: String,
    kind: AgentKind,
    inbound: Inbound,
}

struct RunningAgent {
    // Keep draining stdout while a confirmed answer and its resolution are being recorded.
    answering: Mutex<Option<VecDeque<DeferredOutput>>>,
    // Outbound operations are serialized per session. Readers never acquire
    // either of these locks, so a full stdin pipe cannot stall stdout draining.
    operation: Mutex<()>,
    handle: Mutex<Option<Box<dyn AgentHandle>>>,
    state: Mutex<AgentState>,
    /// Signalled with `state` when `AgentState::ready` is set.
    ready: Condvar,
    /// The answers of the last `SENT_IDS_KEPT` sends that came with a client id, oldest first (S-RS-13). Read and
    /// written under `operation`.
    sent: Mutex<VecDeque<(String, SentAnswer)>>,
    /// When the current generation last said something (S-RS-7): stamped for every inbound.
    last_output: Mutex<Instant>,
}

impl Default for RunningAgent {
    fn default() -> Self {
        Self {
            answering: Mutex::default(),
            operation: Mutex::default(),
            handle: Mutex::default(),
            state: Mutex::default(),
            ready: Condvar::new(),
            sent: Mutex::default(),
            last_output: Mutex::new(Instant::now()),
        }
    }
}

#[cfg(any(test, feature = "testing"))]
struct TestProgram {
    kind: AgentKind,
    program: PathBuf,
    extra_env: Vec<(String, String)>,
}

pub struct ChatRuntime {
    // SessionService owns the router, which owns this runtime. Keep the return
    // link weak so dropping Core releases the services and running processes.
    sessions: Weak<SessionService>,
    accounts: Arc<AccountService>,
    settings: Arc<SettingsService>,
    queue: Arc<QueueStore>,
    sink: Arc<dyn EventSink>,
    rt: tokio::runtime::Handle,
    handles: Mutex<HashMap<String, Arc<RunningAgent>>>,
    /// What each session's agent last offered as slash commands (S-CH-10). In memory: a new process sends it again.
    commands: Mutex<HashMap<String, Vec<AgentCommand>>>,
    models: Mutex<HashMap<String, Vec<AgentModel>>>,
    reported_models: Mutex<Vec<(AgentKind, AgentModel)>>,
    pending: Mutex<HashMap<(String, String), PendingAsk>>,
    weak_self: Weak<Self>,
    usage: OnceLock<Arc<UsageTracker>>,
    /// The team service, for a team lead's endpoint at its start and the end of its agent. Weak: it owns this runtime.
    team: OnceLock<Weak<TeamService>>,
    shutting_down: AtomicBool,
    /// Sessions whose queue a maintenance hold paused (S-UB-8): until it is empty, a new send goes behind it.
    held_backlog: Mutex<std::collections::HashSet<String>>,
    /// `STOP_GRACE` in ms; a test makes it shorter.
    stop_grace_ms: AtomicU64,
    /// `STALL_AFTER` and `STALL_CHECK` in ms; a test makes them shorter and wakes the timer with `stall_rearm`.
    stall_after_ms: AtomicU64,
    stall_check_ms: AtomicU64,
    stall_rearm: Arc<tokio::sync::Notify>,
    /// The agents' callbacks that run now, and whether new ones still reach the runtime (`close_callbacks`).
    callbacks: Arc<(AtomicBool, AtomicUsize)>,
    #[cfg(any(test, feature = "testing"))]
    test_programs: Mutex<Vec<TestProgram>>,
    #[cfg(test)]
    test_drain_done: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    #[cfg(test)]
    test_before_ack: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(any(test, feature = "testing"))]
    #[allow(clippy::type_complexity)]
    before_handoff: Mutex<Option<Arc<dyn Fn(&str) + Send + Sync>>>,
    #[cfg(any(test, feature = "testing"))]
    #[allow(clippy::type_complexity)]
    before_compact_input: Mutex<Option<Arc<dyn Fn(&str) + Send + Sync>>>,
}

impl ChatRuntime {
    pub(crate) fn primary_dir(&self, provider: Provider) -> Result<PathBuf> {
        self.accounts.primary_dir(provider)
    }

    /// The login folder of the account the next launch of `provider` uses (`None`: the CLI's own, which the team service
    /// looks for in the environment): where a Codex lead's own `config.toml` is, for the team's check of its server name.
    pub(crate) fn default_config_dir(&self, provider: Provider) -> Option<String> {
        self.accounts
            .current(provider)
            .ok()
            .flatten()
            .and_then(|account| account.config_dir)
    }

    pub fn new(
        sessions: Arc<SessionService>,
        accounts: Arc<AccountService>,
        settings: Arc<SettingsService>,
        queue: Arc<QueueStore>,
        sink: Arc<dyn EventSink>,
        rt: tokio::runtime::Handle,
    ) -> Arc<ChatRuntime> {
        let runtime = Arc::new_cyclic(|weak| Self {
            sessions: Arc::downgrade(&sessions),
            accounts,
            settings,
            queue,
            sink,
            rt,
            handles: Mutex::new(HashMap::new()),
            commands: Mutex::new(HashMap::new()),
            models: Mutex::new(HashMap::new()),
            reported_models: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
            weak_self: weak.clone(),
            usage: OnceLock::new(),
            team: OnceLock::new(),
            shutting_down: AtomicBool::new(false),
            held_backlog: Mutex::new(std::collections::HashSet::new()),
            stop_grace_ms: AtomicU64::new(STOP_GRACE.as_millis() as u64),
            stall_after_ms: AtomicU64::new(STALL_AFTER.as_millis() as u64),
            stall_check_ms: AtomicU64::new(STALL_CHECK.as_millis() as u64),
            stall_rearm: Arc::new(tokio::sync::Notify::new()),
            callbacks: Arc::default(),
            #[cfg(any(test, feature = "testing"))]
            test_programs: Mutex::new(Vec::new()),
            #[cfg(test)]
            test_drain_done: Mutex::new(None),
            #[cfg(test)]
            test_before_ack: Mutex::new(None),
            #[cfg(any(test, feature = "testing"))]
            before_handoff: Mutex::new(None),
            #[cfg(any(test, feature = "testing"))]
            before_compact_input: Mutex::new(None),
        });
        runtime.spawn_stall_check();
        runtime
    }

    /// One timer per runtime (S-RS-7): every `STALL_CHECK` it looks for stalled agents, off the timer's workers. It
    /// ends with the runtime.
    fn spawn_stall_check(&self) {
        let weak = self.weak_self.clone();
        let rearm = self.stall_rearm.clone();
        self.rt.spawn(async move {
            loop {
                let Some(period) = weak.upgrade().map(|runtime| {
                    Duration::from_millis(runtime.stall_check_ms.load(Ordering::Relaxed))
                }) else {
                    return;
                };
                tokio::select! {
                    _ = tokio::time::sleep(period) => {}
                    // the timing changed (a test): wait again with the new one
                    _ = rearm.notified() => continue,
                }
                let Some(runtime) = weak.upgrade() else {
                    return;
                };
                let _ = tokio::task::spawn_blocking(move || runtime.check_stalls()).await;
            }
        });
    }

    /// S-RS-7: marks the working sessions whose agent has said nothing for `STALL_AFTER`. The silence runs from the
    /// agent's last output or the session's last change, whichever is later: a turn that has just begun is not silent
    /// for the quiet before it. Reads the agents that run only, and stops nothing.
    fn check_stalls(&self) {
        let after = Duration::from_millis(self.stall_after_ms.load(Ordering::Relaxed));
        let Ok(sessions) = self.sessions() else {
            return;
        };
        let agents: Vec<_> = self
            .handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(id, agent)| (id.clone(), agent.clone()))
            .collect();
        for (id, agent) in agents {
            // Held to the mark, as when the agent's output is stamped and its mark cleared: no line comes in between.
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.active {
                continue;
            }
            let output = agent
                .last_output
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .elapsed();
            if output < after {
                continue;
            }
            let Ok(session) = sessions.get(&id) else {
                continue;
            };
            if session.state != SessionState::Working || session.stalled_since.is_some() {
                continue;
            }
            let now = chrono::Utc::now();
            // ponytail: the last change is a wall-clock time in whole seconds; a clock set back reads as no silence.
            let changed = chrono::DateTime::parse_from_rfc3339(&session.updated_at)
                .ok()
                .and_then(|at| (now - at.with_timezone(&chrono::Utc)).to_std().ok())
                .unwrap_or_default();
            let silent = output.min(changed);
            if silent >= after {
                let since = now - chrono::Duration::from_std(silent).unwrap_or_default();
                sessions.set_stalled(
                    &id,
                    Some(since.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
                );
            }
        }
    }

    fn sessions(&self) -> Result<Arc<SessionService>> {
        self.sessions
            .upgrade()
            .ok_or_else(|| CoreError::Process("session service is closed".into()))
    }

    /// The slash commands the session's agent last offered (S-CH-10); empty for an agent that has none, and for a
    /// session whose agent has not started since the app opened.
    pub fn commands(&self, id: &str) -> Vec<AgentCommand> {
        self.commands
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn set_team(&self, team: Weak<TeamService>) {
        let _ = self.team.set(team);
    }

    fn team(&self) -> Option<Arc<TeamService>> {
        self.team.get()?.upgrade()
    }

    pub fn set_usage(&self, u: Arc<UsageTracker>) {
        let _ = self.usage.set(u);
    }

    pub fn models(&self, id: &str) -> Vec<AgentModel> {
        self.models
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    /// S-SE-5: a read-only Settings catalog, available without starting an agent.
    /// Fallbacks first; additional reported ids are sorted so session/report order cannot reorder the picker.
    pub fn agent_models(&self, agent: AgentKind) -> Vec<AgentModel> {
        let fallback: &[(&str, &str)] = match agent {
            // Claude CLI aliases; the initialize catalog is recorded in fixtures/protocol/claude-mode.jsonl.
            AgentKind::Claude => &[
                ("default", "Default"),
                ("sonnet", "Sonnet"),
                ("opus", "Opus"),
                ("haiku", "Haiku"),
            ],
            // Offline evidence: PROTOCOLS.md §Codex (gpt-6-luna), codex-app-server-turn.jsonl (gpt-6.1-sol).
            AgentKind::Codex => &[("gpt-6-luna", "gpt-6-luna"), ("gpt-6.1-sol", "gpt-6.1-sol")],
            AgentKind::Blank => return vec![],
        };
        let mut models: Vec<_> = fallback
            .iter()
            .map(|(value, name)| AgentModel {
                value: (*value).into(),
                display_name: (*name).into(),
                supported_efforts: vec![],
                default_effort: None,
                is_default: *value == "default",
                resolved_model: None,
                ..Default::default()
            })
            .collect();
        let reported = self
            .reported_models
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut extra: Vec<_> = reported
            .iter()
            .filter(|(kind, _)| *kind == agent)
            .map(|(_, model)| model)
            .collect();
        extra.sort_by(|a, b| a.value.cmp(&b.value));
        for model in extra {
            if let Some(existing) = models.iter_mut().find(|m| m.value == model.value) {
                *existing = model.clone();
            } else {
                models.push(model.clone());
            }
        }
        // An alias a reported row runs is that row (S-MD-1).
        let covered: Vec<String> = models.iter().flat_map(|m| m.aliases.clone()).collect();
        models.retain(|m| !covered.contains(&m.value));
        models
    }

    /// S-MD-1: serialize with sends and validate against the catalog actually reported by this agent.
    pub fn set_model_settings(
        &self,
        id: &str,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        if session.mode != crate::model::SessionMode::Chat || session.agent == AgentKind::Blank {
            return Err(CoreError::Invalid(
                "This session has no model controls".into(),
            ));
        }
        let models = self.models(id);
        let selected = offered(&models, model.as_deref());
        if model.as_ref().is_some_and(|m| m.trim().is_empty())
            || effort.as_ref().is_some_and(|e| e.trim().is_empty())
        {
            return Err(CoreError::Invalid(
                "Model and effort must not be empty".into(),
            ));
        }
        if !models.is_empty()
            && ((model.is_some() && selected.is_none())
                || effort.as_ref().is_some_and(|e| {
                    selected.is_none_or(|m| {
                        !(m.supported_efforts.contains(e)
                            || (e == crate::agents::ULTRACODE && m.supports_ultracode))
                    })
                }))
        {
            return Err(CoreError::Invalid(
                "This model or effort was not offered by the agent".into(),
            ));
        }
        if session.model == model && session.effort == effort {
            return Ok(session);
        }
        let change = if self.is_running(id) {
            agent
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
                .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
                .set_model_settings(model.clone(), effort.clone())?
        } else {
            ModeChange::Applied
        };
        match change {
            ModeChange::Asked => Ok(session),
            ModeChange::Applied => sessions.set_model_settings(id, model, effort),
        }
    }

    /// S-MD-1: Fast on or off for this chat, only where the model offers it (off is always allowed). A running Claude
    /// confirms it; Codex takes it with its next turn; a stopped agent gets it when it starts.
    pub fn set_fast(&self, id: &str, fast: bool) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        if session.mode != crate::model::SessionMode::Chat || session.agent == AgentKind::Blank {
            return Err(CoreError::Invalid(
                "This session has no model controls".into(),
            ));
        }
        let models = self.models(id);
        if fast
            && !models.is_empty()
            && !offered(&models, session.model.as_deref()).is_some_and(|m| m.supports_fast)
        {
            return Err(CoreError::Invalid("This model has no Fast mode".into()));
        }
        if session.fast == Some(fast) {
            return Ok(session);
        }
        let change = if self.is_running(id) {
            agent
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
                .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
                .set_fast(fast)?
        } else {
            ModeChange::Applied
        };
        match change {
            ModeChange::Asked => Ok(session),
            ModeChange::Applied => sessions.set_fast(id, Some(fast)),
        }
    }

    /// S-CX-2: compact only an idle, running chat; never inject this into a pending approval or queue.
    pub fn compact(&self, id: &str) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        if session.mode != crate::model::SessionMode::Chat
            || session.agent == AgentKind::Blank
            || session.state != SessionState::WaitingInput
            || !self.is_running(id)
        {
            return Err(CoreError::Invalid(
                "Context can only be compacted in an idle running chat".into(),
            ));
        }
        #[cfg(any(test, feature = "testing"))]
        {
            let hook = self.before_compact_input.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook(id);
            }
        }
        sessions.set_state_input(id, StateInput::UserSent)?;
        let result = agent
            .handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .compact();
        if result.is_err() {
            sessions.set_state_input(id, StateInput::UserStopped)?;
        }
        result
    }

    /// Reader callbacks schedule writes on a worker, preserving stdout drainage under pipe backpressure.
    fn protocol_write(self: &Arc<Self>, id: &str, generation: &str, restore_effort: bool) {
        let runtime = Arc::downgrade(self);
        let id = id.to_owned();
        let generation = generation.to_owned();
        self.rt.spawn_blocking(move || {
            let Some(runtime) = runtime.upgrade() else {
                return;
            };
            let Some(agent) = runtime.existing_agent(&id) else {
                return;
            };
            let _operation = agent
                .operation
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            {
                let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                if !state.active || state.generation != generation {
                    return;
                }
            }
            let result = (|| -> Result<()> {
                let session = runtime.sessions()?.get(&id)?;
                if session.agent != AgentKind::Claude {
                    return Ok(());
                }
                let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(handle) = handle.as_mut() else {
                    return Ok(());
                };
                if restore_effort {
                    handle.restore_settings(session.effort.as_deref())
                } else {
                    handle.request_context()
                }
            })();
            if let Err(error) = result {
                tracing::warn!(%id, %error, "cannot send context/model control");
            }
        });
    }

    pub(crate) fn shutdown(&self) {
        let ids: Vec<_> = self
            .handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect();
        // Snapshot the registry first; shutdown can block on a session's writer.
        for id in ids {
            if let Err(error) = self.stop(&id) {
                tracing::warn!(%id, %error, "cannot stop chat agent during shutdown");
            }
        }
    }

    pub(crate) fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
    }

    /// For `Core::drop`: agent output no longer reaches the runtime, and the callbacks already running get at most `wait`
    /// to end, so none is left holding the runtime (and its database) after the Core has dropped.
    pub(crate) fn close_callbacks(&self, wait: Duration) {
        let (closed, running) = &*self.callbacks;
        closed.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + wait;
        while running.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_test_program(
        &self,
        kind: AgentKind,
        program: PathBuf,
        extra_env: Vec<(String, String)>,
    ) {
        let mut programs = self
            .test_programs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        programs.retain(|entry| entry.kind != kind);
        programs.push(TestProgram {
            kind,
            program,
            extra_env,
        });
    }

    /// Testing seam for blocked writers and protocol-level operations.
    #[cfg(any(test, feature = "testing"))]
    pub fn with_test_handle<T>(
        &self,
        id: &str,
        call: impl FnOnce(&SessionService, &mut dyn AgentHandle) -> Result<T>,
    ) -> Result<T> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        let handle = handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?;
        call(&sessions, handle.as_mut())
    }

    fn agent(&self, id: &str) -> Arc<RunningAgent> {
        self.handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.into())
            .or_default()
            .clone()
    }

    fn existing_agent(&self, id: &str) -> Option<Arc<RunningAgent>> {
        self.handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// What each running agent's whole process tree uses now, by session id (S-VM-4), and apart the ids of the agents
    /// that could not be read because their handle was busy. An agent that does not run, or whose process is in no job,
    /// is in neither list: whether it runs (`state.active`, as `is_running` reads it) is asked before its handle is
    /// tried, because `release_handle` takes the handle of an agent that has just exited, and that is not "busy". The
    /// registry lock is held to copy the list only, and an agent's `state` lock to read that flag only, never together
    /// with its handle. A busy handle is skipped for this reading, never waited for: a send holds it for up to 30 s
    /// while a Codex thread starts, and one slow session must not stall the reading of all the others. The caller keeps
    /// the CPU marks of the busy ones: they exist, they were not read.
    pub(crate) fn usage_all(&self) -> (Vec<(String, crate::proc::JobUsage)>, Vec<String>) {
        let agents: Vec<_> = self
            .handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(id, agent)| (id.clone(), agent.clone()))
            .collect();
        let mut busy = Vec::new();
        let read = agents
            .into_iter()
            .filter_map(|(id, agent)| {
                if !agent
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .active
                {
                    return None;
                }
                let handle = match agent.handle.try_lock() {
                    Ok(handle) => handle,
                    Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => {
                        busy.push(id);
                        return None;
                    }
                };
                match handle.as_ref().and_then(|handle| handle.usage()) {
                    Some(usage) => Some((id, usage)),
                    None => {
                        busy.push(id);
                        None
                    }
                }
            })
            .collect();
        (read, busy)
    }

    /// Release a deleted session's memory, never a running agent.
    pub fn forget(&self, id: &str) {
        let agent = self
            .handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned();
        if let Some(agent) = agent {
            let _operation = agent
                .operation
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .active
            {
                return;
            }
            self.handles
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
        }
        self.commands
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.models
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(session, _), _| session != id);
    }

    pub fn send(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
    ) -> Result<SendOutcome> {
        self.send_with_id(id, text, attachments, steer, None)
    }

    /// `send`, at most once per `client_id` (S-RS-13, ruling 7): a repeat of an id already answered returns that answer
    /// (its outcome or its error) and sends nothing. The answer is kept, under the operation lock, unless it is an error
    /// that [`crate::agents::is_unsent`] calls unsent: nothing reached the agent, so the same id may send for real.
    pub fn send_with_id(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
        client_id: Option<&str>,
    ) -> Result<SendOutcome> {
        self.sessions()?.get(id)?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(client_id) = client_id {
            if let Some(delivered) = delivery::existing(&self.sessions()?.db.conn(), id, client_id)?
            {
                return if delivered {
                    Ok(SendOutcome::Sent)
                } else {
                    Err(delivery::conflict())
                };
            }
            let answered = agent
                .sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find(|(sent, _)| sent == client_id)
                .map(|(_, answer)| answer.clone());
            if let Some(answer) = answered {
                return answer.map_err(|(code, detail)| CoreError::coded(code, detail));
            }
        }
        super::hooks::lifecycle::clear_user_stopped(&self.sessions()?.db.conn(), id)?;
        let result = self.send_locked_admitted(
            id,
            text,
            attachments,
            steer,
            None,
            None,
            &mut |_| Ok(()),
            &[],
            Origin {
                direct: true,
                client: client_id,
                parent: None,
            },
        );
        let answer = match &result {
            Ok(outcome) => Some(Ok(outcome.clone())),
            Err(error) if crate::agents::is_unsent(error) => None,
            Err(error) => Some(Err((error.code(), error.to_string()))),
        };
        if let (Some(client_id), Some(answer)) = (client_id, answer) {
            let mut sent = agent.sent.lock().unwrap_or_else(PoisonError::into_inner);
            sent.push_back((client_id.to_owned(), answer));
            while sent.len() > SENT_IDS_KEPT {
                sent.pop_front();
            }
        }
        result
    }

    pub(crate) fn retry_message(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
        parent: &str,
    ) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        let mut gate = |action| match action {
            Delivery::Queue(_) => Err(CoreError::Conflict(
                "Wait for the current turn to finish".into(),
            )),
            Delivery::Wake if matches!(session.team, Some(TeamRole::Worker { .. })) => Err(
                CoreError::Conflict("Wake the worker before retrying".into()),
            ),
            _ => Ok(()),
        };
        self.send_locked_admitted(
            id,
            text,
            attachments,
            steer,
            None,
            None,
            &mut gate,
            &[],
            Origin {
                client: None,
                direct: true,
                parent: Some(parent),
            },
        )?;
        Ok(())
    }

    /// Ends the agent at once and starts it again on the same conversation (S-RS-6: Khởi động lại).
    pub fn restart(&self, id: &str) -> Result<Session> {
        let session = self.sessions()?.get(id)?;
        if session.mode != crate::model::SessionMode::Chat || session.agent == AgentKind::Blank {
            return Err(CoreError::Invalid(
                "only a chat session's agent can restart".into(),
            ));
        }
        let generation = self
            .agent(id)
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .generation
            .clone();
        self.end_now(id, &generation, None, false)?;
        self.wake(id)
    }

    /// Test seam for `STOP_GRACE`.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_stop_grace(&self, grace: Duration) {
        self.stop_grace_ms
            .store(grace.as_millis() as u64, Ordering::Relaxed);
    }

    /// Test seam for `STALL_AFTER` and `STALL_CHECK`.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_stall_timing(&self, after: Duration, check: Duration) {
        self.stall_after_ms
            .store(after.as_millis() as u64, Ordering::Relaxed);
        self.stall_check_ms
            .store(check.as_millis() as u64, Ordering::Relaxed);
        self.stall_rearm.notify_one();
    }

    /// A message for the session, once `gate` has agreed to what it is about to do (queue behind the turn, or start a
    /// sleeping agent). The gate runs with the session's operation lock held, so nothing else can start, stop or send to
    /// the agent between its answer and the effect; an `Err` from it sends nothing and starts nothing. The gate may
    /// look at other sessions and at the app's limits. It must not call a method of this runtime that takes the
    /// session's operation lock (`send`, `sleep`, `wake`, `clear_idle_sleep`, `stop_for_team`, ...), and for
    /// `Delivery::Queue` and `Delivery::Send`, asked with the state lock held too, none that touches this session.
    /// `Delivery::Wake` may read `idle_slept`. (A session named after its first message is named even when the gate
    /// refuses; a team worker is named by the app.)
    pub fn send_gated(
        &self,
        id: &str,
        text: &str,
        gate: &mut dyn FnMut(Delivery) -> Result<()>,
    ) -> Result<SendOutcome> {
        self.send_gated_admitted(id, text, &[], gate)
    }

    pub(crate) fn send_gated_admitted(
        &self,
        id: &str,
        text: &str,
        permits: &[crate::hosts::maintenance::OperationPermit],
        gate: &mut dyn FnMut(Delivery) -> Result<()>,
    ) -> Result<SendOutcome> {
        self.sessions()?.get(id)?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.send_locked_admitted(
            id,
            text,
            Vec::new(),
            false,
            None,
            None,
            gate,
            permits,
            Origin::default(),
        )
    }

    pub(crate) fn send_claimed(
        &self,
        id: &str,
        text: &str,
        claim: (&str, &str),
        permits: &[crate::hosts::maintenance::OperationPermit],
        gate: &mut dyn FnMut(Delivery) -> Result<()>,
    ) -> Result<SendOutcome> {
        self.sessions()?.get(id)?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.send_locked_admitted(
            id,
            text,
            Vec::new(),
            false,
            None,
            Some(claim),
            gate,
            permits,
            Origin::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn send_locked(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
        queue_delivery: Option<QueueDelivery<'_>>,
        claim: Option<(&str, &str)>,
        gate: &mut dyn FnMut(Delivery) -> Result<()>,
    ) -> Result<SendOutcome> {
        self.send_locked_admitted(
            id,
            text,
            attachments,
            steer,
            queue_delivery,
            claim,
            gate,
            &[],
            Origin::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn send_locked_admitted(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
        queue_delivery: Option<QueueDelivery<'_>>,
        claim: Option<(&str, &str)>,
        gate: &mut dyn FnMut(Delivery) -> Result<()>,
        inherited: &[crate::hosts::maintenance::OperationPermit],
        origin: Origin<'_>,
    ) -> Result<SendOutcome> {
        let drain_generation = match queue_delivery {
            Some(QueueDelivery::Turn(generation, _)) => Some(generation),
            _ => None,
        };
        // Every queued message is marked (per id) before its first byte: a message the agent got whose recording then
        // failed is never handed to the agent again by a drain (at most once, as T10's team messages).
        let queued_id = queue_delivery.map(|delivery| match delivery {
            QueueDelivery::Turn(_, id)
            | QueueDelivery::Released(id)
            | QueueDelivery::Immediate(id) => id,
        });
        if text.trim().is_empty() && attachments.is_empty() {
            return Err(CoreError::Invalid("empty message".into()));
        }
        for path in &attachments {
            Attachment::from_path(path)?;
        }
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        if session.agent == AgentKind::Blank {
            return Err(CoreError::Invalid("blank sessions have no agent".into()));
        }
        let lead = match &session.team {
            Some(crate::model::TeamRole::Worker { lead_id }) => match sessions.get(lead_id) {
                Ok(lead) => Some(lead),
                Err(CoreError::NotFound(_)) => None,
                Err(error) => return Err(error),
            },
            _ => None,
        };
        let mut permits = inherited.to_vec();
        let mut blocked_host = None;
        for host in std::iter::once(&session.host_id).chain(
            lead.as_ref()
                .filter(|lead| lead.host_id != session.host_id)
                .map(|lead| &lead.host_id),
        ) {
            match crate::hosts::maintenance::permits_for_hosts([host.as_str()], &permits) {
                Ok(admitted) => permits = admitted,
                Err(_) => {
                    blocked_host = Some(host);
                    break;
                }
            }
        }
        if let Some(host) = blocked_host {
            drop(permits);
            self.held_backlog
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id.to_owned());
            let runtime = self.weak_self.clone();
            let retry_id = id.to_owned();
            // Retry the host that refused admission, even if its hold was
            // released between refusal and registration.
            crate::hosts::maintenance::on_release(host, move || {
                if let Some(runtime) = runtime.upgrade() {
                    runtime.retry_held(&retry_id);
                }
            });
            if steer || queue_delivery.is_some() {
                return Err(CoreError::Conflict("host_maintenance".into()));
            }
            gate(Delivery::Queue(self.queue.list(id)?.len()))?;
            let queued = self.queue.push(id, text, &attachments)?;
            self.emit_queue(id)?;
            return Ok(SendOutcome::Queued { queued });
        }
        let _permits = permits;
        // A new send cannot bypass an older message whose drain a hold paused. (Any other queue waits for the turn's end,
        // as before.)
        let backlog = {
            let mut held = self
                .held_backlog
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if held.contains(id) && self.queue.list(id)?.is_empty() {
                held.remove(id);
            }
            held.contains(id)
        };
        if queue_delivery.is_none() && backlog {
            gate(Delivery::Queue(self.queue.list(id)?.len()))?;
            let queued = self.queue.push(id, text, &attachments)?;
            self.emit_queue(id)?;
            // S-CH-20: a message of the user's own ends a hold, so that the drain below may send it
            sessions.set_queue_hold(id, None);
            if self.is_running(id) {
                if let Some(runtime) = self.weak_self.upgrade() {
                    runtime.retry_held(id);
                }
            } else {
                // The agent ended meanwhile (a reboot): this send wakes it, as before T14, with the oldest message; the
                // others wait for the turn's end.
                self.held_backlog
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(id);
                if let Some(head) = self.queue.list(id)?.into_iter().next() {
                    self.send_locked(
                        id,
                        &head.text,
                        head.attachments,
                        false,
                        Some(QueueDelivery::Immediate(&head.id)),
                        None,
                        &mut |_| Ok(()),
                    )?;
                }
            }
            return Ok(SendOutcome::Queued { queued });
        }
        sessions.rename_from_first_message(id, text)?;
        let agent = self.agent(id);
        let captured = {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(queue_delivery, Some(QueueDelivery::Released(_)))
                && (!state.active || sessions.get(id)?.state != SessionState::WaitingInput)
            {
                return Err(CoreError::Conflict("queued turn is no longer ready".into()));
            }
            if let Some(generation) = drain_generation {
                if !state.active
                    || state.generation != generation
                    || sessions.get(id)?.state != SessionState::WaitingInput
                {
                    return Err(CoreError::Conflict("queued turn is no longer ready".into()));
                }
            }
            if !steer
                && matches!(
                    sessions.get(id)?.state,
                    SessionState::Working | SessionState::NeedsPermission
                )
            {
                if queue_delivery.is_some() {
                    return Err(CoreError::Conflict("queued turn is no longer ready".into()));
                }
                gate(Delivery::Queue(self.queue.list(id)?.len()))?;
                let queued = self.queue.push_claimed(id, text, &attachments, claim)?;
                self.emit_queue(id)?;
                return Ok(SendOutcome::Queued { queued });
            }
            state.generation.clone()
        };
        let woke = !self.is_running(id);
        if woke {
            if drain_generation.is_some()
                || matches!(queue_delivery, Some(QueueDelivery::Released(_)))
            {
                return Err(CoreError::Conflict("agent exited".into()));
            }
            gate(Delivery::Wake)?;
            let session = sessions.set_state_input(id, StateInput::Woke)?;
            self.start_locked(&session)?;
        }
        let captured = if drain_generation.is_none() {
            agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .generation
                .clone()
        } else {
            captured
        };
        #[cfg(any(test, feature = "testing"))]
        {
            let hook = self.before_handoff.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook(id);
            }
        }
        let attempt;
        {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.active || state.generation != captured {
                return Err(CoreError::Process("agent exited".into()));
            }
            if steer && sessions.get(id)?.state == SessionState::Working {
                sessions.append_event(
                    id,
                    AgentEvent::Notice {
                        text: "notice.steered".into(),
                    },
                )?;
            }
            attempt = sessions.record_message(id, &captured, text, &attachments, steer, origin)?;
            // Publish Working before writing: the reader may deliver a permission
            // or complete the whole turn before the stdin write returns.
            sessions.set_state_input(id, StateInput::UserSent)?;
            // S-SW-11: the turn starts, so the limit that stopped the last one goes, before the first byte for the
            // same reason; a turn the limit stops again sets it again. A failure only leaves it shown longer.
            if let Err(error) = sessions.set_limit(id, None) {
                tracing::warn!(%id, %error, "cannot clear the kept limit");
            }
            // S-CH-20: a message of the user's own ends a hold, before the first byte: its turn may end at once
            if queue_delivery.is_none() {
                sessions.set_queue_hold(id, None);
            }
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(handle) = handle.as_mut() else {
            sessions.settle_delivery(
                id,
                &attempt,
                &Err(CoreError::Process(UNSENT.into())),
                true,
            )?;
            if let Some(queued_id) = queued_id {
                sessions.db.conn().execute(
                    "DELETE FROM settings WHERE key='team.sending:' || ?1",
                    [queued_id],
                )?;
            }
            return Err(CoreError::NotFound(format!("agent handle {id}")));
        };
        let prefix = sessions.take_first_message_prefix(id);
        let prefixed = prefix
            .as_ref()
            .map(|prefix| format!("{prefix}\n\n---\n\n{text}"));
        let text = prefixed.as_deref().unwrap_or(text);
        let mut admitted = false;
        let mut admit = || {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.active || state.generation != captured {
                return Err(CoreError::Process("agent exited".into()));
            }
            if !woke {
                gate(Delivery::Send)?;
            }
            if let Some(queued_id) = queued_id {
                if !self.queue.mark_sending(queued_id)? {
                    return Err(CoreError::Conflict("delivery_uncertain".into()));
                }
            }
            admitted = true;
            Ok(())
        };
        let result = if origin.direct {
            match handle.submit_direct(text, &attachments, steer, &mut admit) {
                Ok(Some(receipt)) => match receipt.poll(Duration::from_millis(250)) {
                    Some(result) => result,
                    None => {
                        sessions.delivery_changed(id);
                        self.watch_delivery(id, &captured, &attempt, receipt);
                        return Ok(SendOutcome::Attempted { id: attempt });
                    }
                },
                Ok(None) => Ok(()),
                Err(error) => Err(error),
            }
        } else {
            handle.send_gated(text, &attachments, steer, &mut admit)
        };
        sessions.settle_delivery(
            id,
            &attempt,
            &result,
            !admitted || result.as_ref().is_err_and(crate::agents::is_unsent),
        )?;
        if let Err(error) = result {
            if let Some(prefix) = prefix {
                sessions.set_first_message_prefix(id, prefix);
            }
            // The agent's pipe took no byte of the message: it is not uncertain, and the next restore may send it.
            if let (Some(queued_id), true) = (queued_id, crate::agents::is_unsent(&error)) {
                if let Err(clear) = sessions.db.conn().execute(
                    "DELETE FROM settings WHERE key='team.sending:' || ?1",
                    [queued_id],
                ) {
                    tracing::warn!(%id, %clear, "cannot take back the sending marker");
                }
            }
            let event = AgentEvent::Error {
                message: error.to_string(),
            };
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            // A send whose wait a forced stop cut short adds no Error and leaves the state as the stop set it: the
            // generation it was for has ended (S-RS-6).
            if state.active && state.generation == captured {
                sessions.append_event(id, event)?;
            }
            // A plain message the agent may have got in part: the user is told it is uncertain, and it leaves the queue so
            // that no drain sends it again or records it as delivered without a word. (Team messages stay uncertain, T10.)
            if let Some(queued_id) = queued_id {
                if !crate::agents::is_unsent(&error)
                    && self.queue.is_sending(queued_id)?
                    && !self.queue.is_team_message(queued_id)?
                {
                    sessions.append_event(
                        id,
                        AgentEvent::Notice {
                            text: "notice.delivery_uncertain".into(),
                        },
                    )?;
                    self.queue.delivered(id, queued_id)?;
                    self.emit_queue(id)?;
                }
            }
            return Err(error);
        }
        if let Some(queued_id) = queued_id {
            // The Codex adapter exposes no accepted/ack event: a successful pipe write cannot retire saved team work.
            if !(self.queue.is_team_message(queued_id)? && session.agent == AgentKind::Codex) {
                #[cfg(test)]
                self.test_ack_point();
                self.queue.delivered(id, queued_id)?;
            }
            self.emit_queue(id)?;
        }
        Ok(SendOutcome::Sent)
    }

    fn watch_delivery(
        &self,
        id: &str,
        run: &str,
        attempt: &str,
        receipt: crate::agents::process::Pending,
    ) {
        let agent = Arc::downgrade(&self.agent(id));
        let runtime = self.weak_self.clone();
        let (id, run, attempt) = (id.to_owned(), run.to_owned(), attempt.to_owned());
        self.rt.spawn_blocking(move || loop {
            let result = receipt.poll(Duration::from_millis(50));
            let Some(agent) = agent.upgrade() else {
                receipt.cancel_unwritten();
                return;
            };
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let live = state.active && state.generation == run;
            let result = match result {
                Some(result) if live || result.as_ref().is_err_and(crate::agents::is_unsent) => {
                    result
                }
                None if live => continue,
                _ if receipt.cancel_unwritten() => Err(CoreError::Process(UNSENT.into())),
                _ => return,
            };
            let Some(sessions) = runtime.upgrade().and_then(|r| r.sessions().ok()) else {
                return;
            };
            if let Err(error) = sessions.settle_delivery(
                &id,
                &attempt,
                &result,
                result.as_ref().is_err_and(crate::agents::is_unsent),
            ) {
                tracing::warn!(%id,%error,"cannot record writer confirmation");
            }
            return;
        });
    }

    fn emit_queue(&self, id: &str) -> Result<Vec<QueuedMessage>> {
        let items = self.queue.list(id)?;
        self.sink.emit(CoreEvent::QueueChanged {
            session_id: id.into(),
            items: items.clone(),
        });
        Ok(items)
    }

    pub fn queue_send_now(&self, id: &str, queued_id: &str) -> Result<Vec<QueuedMessage>> {
        self.queue_send_now_inner(id, queued_id, false)
    }

    pub(crate) fn restore_queue_send_now(
        &self,
        id: &str,
        queued_id: &str,
    ) -> Result<Vec<QueuedMessage>> {
        self.queue_send_now_inner(id, queued_id, true)
    }

    fn queue_send_now_inner(
        &self,
        id: &str,
        queued_id: &str,
        restoring: bool,
    ) -> Result<Vec<QueuedMessage>> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if restoring
            && !agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .active
        {
            return Err(CoreError::Conflict("worker_not_running".into()));
        }
        if self.queue.is_sending(queued_id)? {
            if self.queue.is_team_message(queued_id)? {
                return Err(CoreError::Conflict("delivery_uncertain".into()));
            }
            // A plain message handed off already: only its recording is retried.
            self.queue.delivered(id, queued_id)?;
            return self.emit_queue(id);
        }
        let message = self
            .queue
            .list(id)?
            .into_iter()
            .find(|m| m.id == queued_id)
            .ok_or_else(|| CoreError::NotFound(format!("queued message {queued_id}")))?;
        let saved_team_message = self.queue.is_team_message(queued_id)?;
        // S-CH-20: Steer now (and Resume) ends a hold, before the first byte: the turn may end at once
        self.sessions()?.set_queue_hold(id, None);
        // Explicit Send now may wake; restore has already refused inactive runtimes above.
        // A spawn failure handed nothing to an agent and must remain retryable.
        if !restoring && !self.is_running(id) {
            let sessions = self.sessions()?;
            super::hooks::lifecycle::clear_user_stopped(&sessions.db.conn(), id)?;
            if saved_team_message {
                let session = sessions.set_state_input(id, StateInput::Woke)?;
                self.start_locked(&session)?;
            }
        }
        self.send_locked(
            id,
            &message.text,
            message.attachments,
            true,
            Some(QueueDelivery::Immediate(queued_id)),
            None,
            &mut |delivery| {
                if restoring && delivery == Delivery::Wake {
                    Err(CoreError::Conflict("worker_not_running".into()))
                } else {
                    Ok(())
                }
            },
        )?;
        if saved_team_message && self.sessions()?.get(id)?.agent == AgentKind::Codex {
            return Err(CoreError::Conflict("delivery_uncertain".into()));
        }
        // The Codex adapter currently exposes no accepted/ack event to this runtime.
        // A successful pipe write cannot retire durable recovery work.
        if saved_team_message && self.sessions()?.get(id)?.agent == AgentKind::Codex {
            return Err(CoreError::Conflict("delivery_uncertain".into()));
        }
        self.emit_queue(id)
    }

    /// The messages that wait for the session's next turn, oldest first (read only: nothing is announced).
    pub fn queued(&self, id: &str) -> Result<Vec<QueuedMessage>> {
        self.queue.list(id)
    }

    /// Deletes one queued message (the UI's Delete and Edit) and announces the new queue.
    pub fn queue_remove(&self, id: &str, queued_id: &str) -> Result<Vec<QueuedMessage>> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.queue.remove(id, queued_id)?;
        self.emit_queue(id)
    }

    /// S-CH-20: Resume on a held queue. Lifts the hold, then sends the first queued message the way Steer now does.
    pub fn queue_resume(&self, id: &str) -> Result<Vec<QueuedMessage>> {
        self.sessions()?.set_queue_hold(id, None);
        match self.queue.list(id)?.into_iter().next() {
            Some(first) => self.queue_send_now(id, &first.id),
            None => self.emit_queue(id),
        }
    }

    /// Empties the session's queue (the UI's Clear all) and announces it.
    pub fn queue_clear(&self, id: &str) -> Result<Vec<QueuedMessage>> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.queue.clear(id)?;
        // S-CH-20: nothing waits, so nothing is held
        self.sessions()?.set_queue_hold(id, None);
        self.emit_queue(id)
    }

    /// Puts the session's agent in that permission mode (S-PM-1). A running agent is asked, and the session changes when it
    /// says it took the mode (`Inbound::Mode`) or, for an agent with nothing to confirm, at once; an agent that is not
    /// running has nobody to ask, so the mode is kept and the next start applies it.
    pub fn set_permission_mode(&self, id: &str, mode: PermissionMode) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        // refuse what the session cannot have before the agent hears of it
        super::check_permission_mode(&session, mode)?;
        if session.permission_mode == mode {
            return Ok(session);
        }
        let change = if self.is_running(id) {
            let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
            handle
                .as_mut()
                .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
                .set_permission_mode(mode)?
        } else {
            ModeChange::Applied
        };
        match change {
            ModeChange::Applied => self.apply_mode(id, mode),
            ModeChange::Asked => Ok(session),
        }
    }

    /// Makes `mode` the session's and says so in the transcript, unless it already is.
    fn apply_mode(&self, id: &str, mode: PermissionMode) -> Result<Session> {
        let sessions = self.sessions()?;
        let before = sessions.get(id)?;
        if before.permission_mode == mode {
            return Ok(before);
        }
        let session = sessions.set_permission_mode(id, mode)?;
        sessions.append_event(
            id,
            AgentEvent::Notice {
                text: format!("notice.mode.{}", mode.name()),
            },
        )?;
        Ok(session)
    }

    /// Stop (S-RS-6): within `STOP_LOCK_WAIT` the turn is asked to end and has `STOP_GRACE` to do it; a session whose
    /// lock does not come that soon (a send waiting on an agent that does not answer) has its agent ended at once.
    /// Only the user's Stop comes here; a steer is a send.
    pub fn interrupt(&self, id: &str) -> Result<()> {
        // S-CH-20: what waits is held before the agent hears of the Stop, on both paths below.
        if !self.queue.list(id)?.is_empty() {
            self.sessions()?
                .set_queue_hold(id, Some(QueueHold::Stopped));
        }
        let agent = self.agent(id);
        let Some(_operation) = lock_within(&agent.operation, STOP_LOCK_WAIT) else {
            let generation = agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .generation
                .clone();
            return self.force_stop(id, &generation);
        };
        let grace_for = {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let sessions = self.sessions()?;
            let in_turn = matches!(
                sessions.get(id)?.state,
                SessionState::Working | SessionState::NeedsPermission
            );
            self.cancel_pending(id)?;
            sessions.append_event(
                id,
                AgentEvent::Notice {
                    text: "notice.stopped".into(),
                },
            )?;
            sessions.set_state_input(id, StateInput::UserStopped)?;
            // A Stop pressed again finds the session in WaitingInput: it keeps the first Stop's grace running.
            let in_turn = in_turn && state.active;
            state.stopping |= in_turn;
            in_turn.then(|| state.generation.clone())
        };
        // Armed before the interrupt is written: a write that blocks on an agent that reads nothing ends with the agent.
        if let Some(generation) = grace_for {
            self.arm_stop_grace(id, generation);
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .interrupt()
    }

    /// Ends the turn Stop asked to end if it has not ended `STOP_GRACE` later (S-RS-6).
    fn arm_stop_grace(&self, id: &str, generation: String) {
        let runtime = self.weak_self.clone();
        let id = id.to_owned();
        let grace = Duration::from_millis(self.stop_grace_ms.load(Ordering::Relaxed));
        self.rt.spawn(async move {
            tokio::time::sleep(grace).await;
            // Ending a process tree blocks: keep the runtime's timer workers free.
            tokio::task::spawn_blocking(move || {
                let Some(runtime) = runtime.upgrade() else {
                    return;
                };
                if let Err(error) =
                    runtime.end_now(&id, &generation, Some("notice.stop_forced"), true)
                {
                    tracing::warn!(%id, %error, "cannot end an agent that did not stop");
                }
            });
        });
    }

    /// Ends this generation's agent without the session's operation or handle lock (S-RS-6): whoever holds them (a send
    /// waiting on the agent) finds the generation gone once its wait ends with the process, and the handle is dropped
    /// after the exit (`release_handle`).
    fn force_stop(&self, id: &str, generation: &str) -> Result<()> {
        self.end_now(id, generation, Some("notice.stop_forced"), false)
    }

    /// `force_stop` with or without its notice; `only_if_stopping`: only while the turn Stop asked to end still runs.
    fn end_now(
        &self,
        id: &str,
        generation: &str,
        notice: Option<&str>,
        only_if_stopping: bool,
    ) -> Result<()> {
        let agent = self.agent(id);
        let sessions = self.sessions()?;
        let killer = {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation
                || !state.active
                || (only_if_stopping && !state.stopping)
            {
                return Ok(());
            }
            state.active = false;
            state.idle_slept = false;
            state.stopping = false;
            // no killer yet: the process is being started, and the start ends it
            state.ended_while_starting = state.killer.is_none();
            self.cancel_pending(id)?;
            if let Some(text) = notice {
                sessions.append_event(id, AgentEvent::Notice { text: text.into() })?;
            }
            sessions.set_state_input(id, StateInput::Slept)?;
            state.killer.clone()
        };
        // Off the caller's thread: Stop answers at once, and `taskkill` takes a moment.
        if let Some(killer) = killer {
            self.rt.spawn_blocking(move || killer.kill_tree());
        }
        Ok(())
    }

    fn drain(self: &Arc<Self>, id: &str, generation: &str) {
        self.drain_queued(id, Some(generation.to_owned()));
    }

    fn drain_queued(self: &Arc<Self>, id: &str, generation: Option<String>) {
        // Never write from the stdout reader. A full stdin pipe must leave that
        // reader free to consume output while the outbound worker is blocked.
        let runtime = Arc::downgrade(self);
        let id = id.to_owned();
        self.rt.spawn_blocking(move || {
            let Some(runtime) = runtime.upgrade() else {
                return;
            };
            let Some(agent) = runtime.existing_agent(&id) else {
                return;
            };
            let _operation = agent
                .operation
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let result = (|| -> Result<()> {
                // S-AC-16: a turn that ran on an account no longer chosen ends its agent; the next message, the queue's
                // first, starts it on the choice.
                let released = match generation.as_deref() {
                    Some(generation) => runtime.release_after_turn(&agent, &id, generation)?,
                    None => false,
                };
                // S-CH-20: after a limit, a failed turn or a crash nothing is sent until the user acts. (A release above
                // still ends its agent: Resume or the user's message starts it on the choice.)
                if runtime.sessions()?.queue_hold(&id).is_some() {
                    tracing::debug!(%id, "queue held");
                    return Ok(());
                }
                let mut head = runtime.queue.list(&id)?.into_iter().next();
                // A marked plain message was handed off already: only its recording is retried, never the send. A marked
                // team message stays uncertain (T10): never sent again by itself.
                while let Some(message) = head.as_ref() {
                    if !runtime.queue.is_sending(&message.id)? {
                        break;
                    }
                    if runtime.queue.is_team_message(&message.id)? {
                        return Ok(());
                    }
                    runtime.queue.delivered(&id, &message.id)?;
                    runtime.emit_queue(&id)?;
                    head = runtime.queue.list(&id)?.into_iter().next();
                }
                if let Some(message) = head {
                    if runtime.send_locked(
                        &id,
                        &message.text,
                        message.attachments,
                        false,
                        Some(match generation.as_deref() {
                            _ if released => QueueDelivery::Immediate(&message.id),
                            Some(generation) => QueueDelivery::Turn(generation, &message.id),
                            None => QueueDelivery::Released(&message.id),
                        }),
                        None,
                        &mut |_| Ok(()),
                    )? == SendOutcome::Sent
                    {
                        runtime.emit_queue(&id)?;
                    }
                }
                Ok(())
            })();
            if let Err(error) = result {
                tracing::debug!(%id, %error, "queued message retained");
            }
            #[cfg(test)]
            {
                let done = runtime.test_drain_done.lock().unwrap().clone();
                drop(_operation);
                drop(agent);
                drop(runtime);
                if let Some(done) = done {
                    let _ = done.send(());
                }
            }
        });
    }

    fn retry_held(self: &Arc<Self>, id: &str) {
        self.drain_queued(id, None);
    }

    fn release_handle(self: &Arc<Self>, id: &str, generation: &str) {
        let runtime = Arc::downgrade(self);
        let id = id.to_owned();
        let generation = generation.to_owned();
        self.rt.spawn_blocking(move || {
            let Some(runtime) = runtime.upgrade() else {
                return;
            };
            let Some(agent) = runtime.existing_agent(&id) else {
                return;
            };
            let _operation = agent
                .operation
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let current = {
                let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                state.generation == generation && !state.active
            };
            if current {
                let taken = {
                    agent
                        .handle
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take()
                };
                // Dropping a handle can reap/kill its process. Keep that work off
                // the reader and outside registry, state, and handle guards.
                drop(taken);
            }
        });
    }

    fn start_locked(&self, session: &Session) -> Result<()> {
        self.start_locked_with(
            session,
            |sessions| sessions.set_state_input(&session.id, StateInput::Spawned),
            None,
        )
    }

    /// `launch`: the account to start under (`Some(None)`: System default); `None` follows the provider's selection.
    fn start_locked_with(
        &self,
        session: &Session,
        spawned: impl FnOnce(&SessionService) -> Result<Session>,
        launch: Option<Option<Account>>,
    ) -> Result<()> {
        let _launch = self.accounts.launch_guard();
        if session.agent == AgentKind::Blank {
            return Err(CoreError::Invalid("blank sessions have no agent".into()));
        }
        if self.is_running(&session.id) {
            return Err(CoreError::Conflict(format!(
                "agent already running: {}",
                session.id
            )));
        }
        let sessions = self.sessions()?;
        let agent = self.agent(&session.id);
        self.stop_locked(&session.id)?;
        let generation = new_id();
        {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.generation = generation.clone();
            state.active = true;
            state.idle_slept = false;
            state.ready = None;
            state.killer = None;
            state.stopping = false;
            state.ended_while_starting = false;
            state.off_account = false;
            spawned(&sessions)?;
        }
        let result = (|| {
            let settings = self.settings.get()?;
            let provider = match session.agent {
                AgentKind::Claude => Provider::Claude,
                AgentKind::Codex => Provider::Codex,
                AgentKind::Blank => unreachable!(),
            };
            // the provider's choice, read at each launch (S-AC-2); an agent switch names its own account
            let account = match launch {
                Some(account) => account,
                None => self.accounts.current(provider)?,
            };
            // Before anything records the launch: a refused one keeps the session's account and conversation.
            let env = crate::accounts::agent_env(&settings, session.agent, account.as_ref())?;
            let usage_account = account.as_ref().map(|a| a.id.clone()).unwrap_or_else(|| {
                format!(
                    "system:{}",
                    match provider {
                        Provider::Claude => "claude",
                        Provider::Codex => "codex",
                    }
                )
            });
            {
                let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                state.usage_account = Some(usage_account);
                state.launch_account = Some(account.as_ref().map(|a| a.id.clone()));
            }
            // S-AC-16: on another account the conversation goes on when both share history, else starts fresh, and says so
            sessions.bind_launch(&session.id, account.as_ref())?;
            let opts = SpawnOptions {
                session_id: session.id.clone(),
                cwd: PathBuf::from(&session.cwd),
                resume_ref: sessions.agent_ref(&session.id)?,
                model: session.model.clone(),
                effort: session.effort.clone(),
                // a state change's snapshot comes from the database, which has no Fast
                fast: sessions.fast(&session.id),
                permission_mode: session.permission_mode,
                program: match session.agent {
                    AgentKind::Claude => settings.claude_path.clone(),
                    AgentKind::Codex => settings.codex_path.clone(),
                    AgentKind::Blank => None,
                }
                .map(PathBuf::from),
                env,
                env_remove: crate::accounts::agent_env_remove(session.agent, account.as_ref()),
            };
            #[cfg(any(test, feature = "testing"))]
            let opts = {
                let mut opts = opts;
                if let Some(program) = self
                    .test_programs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .find(|entry| entry.kind == session.agent)
                {
                    opts.program = Some(program.program.clone());
                    // the test's environment stands in for the launch settings; the account's folder still goes last
                    opts.env = crate::accounts::with_account(
                        program.extra_env.clone(),
                        session.agent,
                        account.as_ref(),
                    )?;
                }
                opts
            };
            // A team lead gets the team endpoint (S-TEAM-13: no other session does). Its token reaches the child only
            // through the child's own environment, added after the test seam above, which replaces the environment.
            let (team_args, team_env) = match (&session.team, self.team()) {
                (Some(TeamRole::Lead), Some(team)) => team.lead_launch(session)?,
                (Some(TeamRole::Worker { .. }), _) => (
                    Vec::new(),
                    crate::team::launch::team_agent_env(session.agent),
                ),
                _ => (Vec::new(), Vec::new()),
            };
            let opts = super::hooks::spawn::with_team_env(opts, team_env);
            let team_worker = matches!(session.team, Some(TeamRole::Worker { .. }));
            let weak = self.weak_self.clone();
            let id = session.id.clone();
            let callback_generation = generation.clone();
            let callback_agent = Arc::downgrade(&agent);
            let kind = session.agent;
            let callbacks = self.callbacks.clone();
            super::hooks::spawn::chat_agent(
                &settings,
                session.agent,
                opts,
                Arc::new(move |inbound| {
                    // Counted before the check: `close_callbacks` sees this one running, or this one sees it closed.
                    let (closed, running) = &*callbacks;
                    running.fetch_add(1, Ordering::SeqCst);
                    if !closed.load(Ordering::SeqCst) {
                        if let (Some(runtime), Some(agent)) =
                            (weak.upgrade(), callback_agent.upgrade())
                        {
                            runtime.on_agent_callback(
                                &agent,
                                &id,
                                &callback_generation,
                                kind,
                                inbound,
                            );
                        }
                    }
                    running.fetch_sub(1, Ordering::SeqCst);
                }),
                team_args,
                team_worker,
            )
        })();
        match result {
            Ok(handle) => {
                let killer = handle.killer();
                {
                    let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                    if state.generation == generation && state.ended_while_starting {
                        // Stop ended this generation while it started (S-RS-6): its process goes too.
                        drop(state);
                        let mut handle = handle;
                        handle.shutdown();
                        return Err(CoreError::Process(format!(
                            "{UNSENT}: the agent was stopped while it started"
                        )));
                    }
                    state.killer = killer;
                }
                *agent.handle.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
                Ok(())
            }
            Err(error) => {
                super::hooks::lifecycle::clear_team_live(&sessions.db.conn(), &session.id)?;
                agent
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .active = false;
                // A lead whose start failed after its endpoint was made must not leave the token or the files behind.
                if let Some(team) = self.team() {
                    team.lead_exited(&session.id);
                }
                let event = AgentEvent::Error {
                    message: match &error {
                        CoreError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
                            "notice.cli_missing".into()
                        }
                        _ => error.to_string(),
                    },
                };
                sessions.append_event(&session.id, event)?;
                Err(error)
            }
        }
    }

    fn stop_locked(&self, id: &str) -> Result<()> {
        let agent = self.agent(id);
        let pending = {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let sessions = self.sessions()?;
            if state.active && self.shutting_down.load(Ordering::Acquire) {
                // ponytail: a team stop racing the app's shutdown marks the row here (one LostChanged) and the stop's
                // callback clears it again (a second one from stop_all). A duplicate null event costs one list read.
                // Upgrade path: return the change to the team stop instead of emitting here.
                sessions.record_team_stop(id)?;
            } else {
                super::hooks::lifecycle::clear_team_live(&sessions.db.conn(), id)?;
            }
            state.active = false;
            self.cancel_pending(id)
        };
        let taken = {
            agent
                .handle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
        };
        if let Some(handle) = taken {
            let mut handle = handle;
            handle.shutdown();
        }
        pending
    }

    /// Under the agent's operation lock, a chat whose agent runs on another account than `current` (an account id;
    /// `None`: System default) is stopped the way the app's idle sleep stops it (`sleep_if`) when it is idle. When it is
    /// in a turn, it is marked and stopped at the turn's end (S-AC-16).
    pub(crate) fn release_off_account(
        &self,
        session_id: &str,
        current: Option<&str>,
    ) -> Result<Release> {
        let Some(agent) = self.existing_agent(session_id) else {
            return Ok(Release::NotRunning);
        };
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.active {
            return Ok(Release::NotRunning);
        }
        if state.launch_account.as_ref().map(Option::as_deref) == Some(current) {
            return Ok(Release::Same);
        }
        if self.in_turn(session_id)? {
            state.off_account = true;
            return Ok(Release::AfterTurn);
        }
        self.release_locked(session_id, state)?;
        Ok(Release::Stopped)
    }

    fn in_turn(&self, id: &str) -> Result<bool> {
        Ok(matches!(
            self.sessions()?.get(id)?.state,
            SessionState::Working | SessionState::NeedsPermission
        ))
    }

    /// The idle sleep of `sleep_if`, for an agent on an account that is no longer the choice: remembered as the app's, so
    /// that a team lead's message may start a worker again. Takes the agent's state lock from the caller.
    fn release_locked(&self, id: &str, mut state: MutexGuard<'_, AgentState>) -> Result<()> {
        state.idle_slept = state.active;
        state.active = false;
        state.off_account = false;
        self.sessions()?.set_state_input(id, StateInput::Slept)?;
        drop(state);
        self.stop_locked(id)
    }

    /// At the end of `generation`'s turn, under the operation lock: the agent `release_off_account` marked ends now,
    /// unless another turn began meanwhile (its end comes back here). Whether it ended.
    fn release_after_turn(&self, agent: &RunningAgent, id: &str, generation: &str) -> Result<bool> {
        let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation != generation
            || !state.active
            || !state.off_account
            || self.in_turn(id)?
        {
            return Ok(false);
        }
        self.release_locked(id, state)?;
        Ok(true)
    }

    pub fn sleep(&self, id: &str) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.sleep_locked(id)
    }

    /// Whether the app ended this agent for lack of work (`SessionRuntime::sleep_if`) and nothing has started or stopped
    /// it since: a message of the team lead may start it again.
    pub fn idle_slept(&self, id: &str) -> bool {
        self.existing_agent(id).is_some_and(|agent| {
            agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .idle_slept
        })
    }

    /// From now on the agent counts as stopped on purpose: a message of the team lead does not start it.
    pub(crate) fn clear_idle_sleep(&self, id: &str) -> bool {
        let Some(agent) = self.existing_agent(id) else {
            return false;
        };
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut state.idle_slept)
    }

    /// A stop on purpose by the user or the lead of a team (S-TEAM-9): a running agent is put to sleep, and one the app
    /// put to sleep for lack of work no longer counts as the app's (`idle_slept`): a message does not start it. Both are
    /// decided under the session's operation lock, so that a message that is starting the agent just now has ended
    /// before, and its agent is stopped, or comes after and finds the agent stopped. Whether the agent was running.
    pub fn stop_for_team(&self, id: &str) -> Result<bool> {
        let Some(agent) = self.existing_agent(id) else {
            return Ok(false);
        };
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_running(id) {
            self.sleep_locked(id)?;
            return Ok(true);
        }
        agent
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .idle_slept = false;
        Ok(false)
    }

    /// Stop a running agent and finish a session change before any send or wake can start it again.
    pub fn sleep_then<T>(&self, id: &str, change: impl FnOnce() -> Result<T>) -> Result<T> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_running(id) {
            self.sleep_locked(id)?;
        }
        change()
    }

    /// Puts the agent to sleep, as a stop on purpose: a lead's message no longer wakes it (see `idle_slept`).
    fn sleep_locked(&self, id: &str) -> Result<Session> {
        let agent = self.agent(id);
        let sessions = self.sessions()?;
        if sessions.get(id)?.team == Some(TeamRole::Lead) {
            if let Some(team) = self.team() {
                team.user_stopped_lead(id)?;
            }
        }
        {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.active = false;
            state.idle_slept = false;
            self.cancel_pending(id)?;
            sessions.set_state_input(id, StateInput::Slept)?;
        }
        self.stop_locked(id)?;
        sessions.get(id)
    }

    pub fn wake(&self, id: &str) -> Result<Session> {
        let sessions = self.sessions()?;
        let session = sessions.get(id)?;
        let lead = match &session.team {
            Some(crate::model::TeamRole::Worker { lead_id }) => Some(sessions.get(lead_id)?),
            _ => None,
        };
        let _permits = crate::hosts::maintenance::session_permits(&session, lead.as_ref())?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        super::hooks::lifecycle::clear_user_stopped(&sessions.db.conn(), id)?;
        let session = sessions.set_state_input(id, StateInput::Woke)?;
        self.start_locked(&session)?;
        sessions.get(id)
    }

    pub(crate) fn wake_for_team(&self, id: &str, lost_changed: &mut bool) -> Result<Session> {
        self.wake_for_team_if(id, lost_changed, || {
            self.sessions()?.set_restore_state(id, StateInput::Woke)
        })
    }

    pub(crate) fn wake_for_team_if(
        &self,
        id: &str,
        lost_changed: &mut bool,
        wake: impl FnOnce() -> Result<(Session, bool)>,
    ) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        if super::hooks::lifecycle::is_user_stopped(&sessions.db.conn(), id)? {
            return Err(CoreError::Conflict(crate::team::USER_STOPPED.into()));
        }
        let (session, changed) = wake()?;
        *lost_changed |= changed;
        self.start_locked_with(
            &session,
            |sessions| {
                let (session, changed) = sessions.set_restore_state(id, StateInput::Spawned)?;
                *lost_changed |= changed;
                Ok(session)
            },
            None,
        )?;
        sessions.get(id)
    }

    /// S-SW-1, ARCHITECTURE §17.1: moves session `id` to `plan` at a turn boundary. Under the session's operation lock the
    /// state is checked again; one transaction parks the current conversation, points the session at the target, stores
    /// the brief (`pending`) and appends the divider, and the old agent is muted with it, so that a late event of it
    /// cannot reach the new pointers. The old process ends before the new one starts, under the plan's account and never
    /// the provider's selection (S-SW-1); the brief is written once the new agent is ready. A resume that fails before
    /// ready puts the session back on the conversation it left, without the target's reference (`ResumeFailed`), so that
    /// the next switch starts a new conversation with the brief.
    pub(crate) fn switch_to(&self, id: &str, plan: SwitchPlan) -> Result<SwitchResult> {
        let sessions = self.sessions()?;
        let _permits = crate::hosts::maintenance::session_permits(&sessions.get(id)?, None)?;
        let launch = plan
            .account_id
            .as_deref()
            .map(|account| self.accounts.get(account))
            .transpose()?;
        let to_key = plan.account_id.clone().unwrap_or_default();
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (before, launched) = {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let session = sessions.get(id)?;
            let block = match session.state {
                SessionState::Working => Some(SwitchBlock::Working),
                SessionState::NeedsPermission => Some(SwitchBlock::AskOpen),
                _ if self.has_pending(id) => Some(SwitchBlock::AskOpen),
                SessionState::Starting => Some(SwitchBlock::Starting),
                _ => None,
            };
            if let Some(block) = block {
                return Ok(SwitchResult::Refused { block });
            }
            if session.agent != plan.from {
                return Err(CoreError::Conflict(
                    "the session changed; preview again".into(),
                ));
            }
            let divider = AgentEvent::AgentSwitched {
                from: session.agent,
                to: plan.to,
                account_changed: plan.to == session.agent,
                handoff_id: plan.handoff_id.clone(),
                est_tokens: plan.brief.as_deref().map(|brief| {
                    u32::try_from(brief.chars().count().div_ceil(4)).unwrap_or(u32::MAX)
                }),
            };
            let limited_until = session
                .switch
                .limit
                .as_ref()
                .and_then(|hit| hit.resets_at.as_deref());
            let (before, _) = self.append_with(&sessions, id, divider, |tx, seq| {
                let current = switch_db::pointers(tx, id)?;
                switch_db::park(
                    tx,
                    id,
                    &current,
                    &plan.from_key,
                    seq,
                    limited_until,
                    plan.remind_on_reset,
                )?;
                switch_db::point(
                    tx,
                    id,
                    &Pointers {
                        agent: plan.to,
                        agent_ref: plan.resume_ref.clone(),
                        account_id: plan.account_id.clone(),
                        model: plan.model.clone(),
                        effort: plan.effort.clone(),
                        permission_mode: plan.mode,
                        limit_json: None,
                    },
                )?;
                if let (Some(handoff), Some(brief)) = (&plan.handoff_id, &plan.brief) {
                    switch_db::insert_handoff(
                        tx,
                        handoff,
                        id,
                        current.agent,
                        plan.to,
                        plan.resume_ref.is_some(),
                        brief,
                    )?;
                }
                Ok(current)
            })?;
            state.active = false;
            state.idle_slept = false;
            (before, state.launch_account.clone())
        };
        // The old agent's slash commands and models are not the new one's (S-CH-10): as for an agent not started yet.
        self.commands
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.models
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.sink.emit(CoreEvent::CommandsChanged {
            session_id: id.into(),
            commands: Vec::new(),
        });
        self.sink.emit(CoreEvent::ModelsChanged {
            session_id: id.into(),
            models: Vec::new(),
        });
        // Fast belongs to the old agent's models too.
        sessions.set_fast(id, None)?;
        // T09: the session's scheduled send is cancelled here.
        self.stop_locked(id)?;
        if plan.mode != before.permission_mode {
            sessions.append_event(
                id,
                AgentEvent::Notice {
                    text: format!(
                        "notice.sw_mode_mapped|{}|{}",
                        before.permission_mode.name(),
                        plan.mode.name()
                    ),
                },
            )?;
        }
        super::hooks::lifecycle::clear_user_stopped(&sessions.db.conn(), id)?;
        let started = self.start_locked_with(
            &sessions.get(id)?,
            |sessions| sessions.set_state_input(id, StateInput::Spawned),
            Some(launch),
        );
        let ready = started.is_ok() && {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (state, _) = agent
                .ready
                .wait_timeout_while(state, READY_WAIT, |state| state.ready.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            state.ready == Some(true)
        };
        if !ready && plan.resume_ref.is_some() {
            self.stop_locked(id)?;
            agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .launch_account = launched;
            let notice = AgentEvent::Notice {
                text: "notice.sw_resume_failed".into(),
            };
            let ((), session) = self.append_with(&sessions, id, notice, |tx, _| {
                switch_db::forget_ref(tx, id, plan.to, &to_key)?;
                switch_db::point(tx, id, &before)?;
                switch_db::unpark(tx, id, before.agent, &plan.from_key)
            })?;
            return Ok(SwitchResult::ResumeFailed { session });
        }
        switch_db::unpark(&sessions.db.conn(), id, plan.to, &to_key)?;
        if let (true, Some(brief)) = (ready, plan.brief.as_deref()) {
            // T07: `deliver_once` marks the handoff at its first byte. The brief is no user message: the divider shows it.
            let active = {
                let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                if state.active {
                    sessions.set_state_input(id, StateInput::UserSent)?;
                }
                state.active
            };
            let result = if active {
                agent
                    .handle
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_mut()
                    .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))
                    .and_then(|handle| handle.send(brief, &[]))
            } else {
                Ok(())
            };
            if let Err(error) = result {
                let event = AgentEvent::Error {
                    message: error.to_string(),
                };
                let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                sessions.append_event(id, event)?;
            }
        }
        Ok(SwitchResult::Switched {
            session: sessions.get(id)?,
            handoff_id: plan.handoff_id,
        })
    }

    /// Appends `event` to session `id` in one transaction with `change`, which gets the row's seq: a switch's rows and its
    /// transcript row are written together (ARCHITECTURE §17.2). The session is left Sleeping: none of its agents runs at
    /// that point.
    fn append_with<T>(
        &self,
        sessions: &SessionService,
        id: &str,
        event: AgentEvent,
        change: impl FnOnce(&rusqlite::Transaction<'_>, i64) -> Result<T>,
    ) -> Result<(T, Session)> {
        let (value, item, session) = {
            let focused = sessions
                .focused
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut conn = sessions.db.conn();
            let tx = conn.transaction()?;
            let seq = tx.query_row("SELECT last_seq FROM sessions WHERE id = ?1", [id], |row| {
                row.get::<_, i64>(0)
            })? + 1;
            let value = change(&tx, seq)?;
            let mut session = crate::db::sessions::get(&tx, id)?;
            session.state = SessionState::Sleeping;
            session.updated_at = crate::ids::now_rfc3339();
            let item = TranscriptItem {
                seq,
                at: session.updated_at.clone(),
                event,
            };
            crate::db::sessions::append(
                &tx,
                &session,
                &item,
                sessions.on_screen(focused.as_deref(), id),
            )?;
            let session = crate::db::sessions::get(&tx, id)?;
            tx.commit()?;
            (value, item, session)
        };
        sessions.sink.emit(CoreEvent::TranscriptAppended {
            session_id: id.into(),
            item,
        });
        sessions
            .sink
            .emit(CoreEvent::SessionChanged(session.clone()));
        Ok((value, session))
    }

    fn on_agent_callback(
        self: &Arc<Self>,
        agent: &RunningAgent,
        id: &str,
        generation: &str,
        kind: AgentKind,
        inbound: Inbound,
    ) {
        if let Some(queue) = agent
            .answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            queue.push_back(DeferredOutput {
                generation: generation.to_owned(),
                kind,
                inbound,
            });
            return;
        }
        self.apply_callback(agent, id, generation, kind, inbound);
    }

    fn flush_answer_output(self: &Arc<Self>, agent: &RunningAgent, id: &str) {
        loop {
            let next = {
                let mut queue = agent
                    .answering
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let Some(next) = queue.as_mut().and_then(VecDeque::pop_front) else {
                    *queue = None;
                    return;
                };
                next
            };
            self.apply_callback(agent, id, &next.generation, next.kind, next.inbound);
        }
    }

    fn apply_callback(
        self: &Arc<Self>,
        agent: &RunningAgent,
        id: &str,
        generation: &str,
        kind: AgentKind,
        mut inbound: Inbound,
    ) {
        if let Inbound::Event(
            AgentEvent::SessionStarted { run_id, .. } | AgentEvent::Exited { run_id, .. },
        ) = &mut inbound
        {
            *run_id = Some(generation.to_owned());
        }
        let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation == generation
            && (state.active || matches!(inbound, Inbound::Event(AgentEvent::Exited { .. })))
        {
            *agent
                .last_output
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Instant::now();
            let completed = matches!(inbound, Inbound::Event(AgentEvent::TurnCompleted { .. }));
            let initialized = matches!(inbound, Inbound::Models(_));
            let exited = matches!(inbound, Inbound::Event(AgentEvent::Exited { .. }));
            let ready = match (&inbound, kind) {
                (Inbound::Commands(_) | Inbound::Models(_), AgentKind::Claude)
                | (Inbound::Event(AgentEvent::SessionStarted { .. }), AgentKind::Codex) => {
                    Some(true)
                }
                (Inbound::Event(AgentEvent::Exited { .. } | AgentEvent::Error { .. }), _) => {
                    Some(false)
                }
                _ => None,
            };
            if exited {
                state.active = false;
            }
            if completed || exited {
                // the turn Stop asked to end has ended: no forced end (S-RS-6)
                state.stopping = false;
            }
            self.on_inbound(id, inbound, state.usage_account.as_deref());
            // the agent spoke: its session is not stalled any more (S-RS-7)
            if let Ok(sessions) = self.sessions() {
                sessions.set_stalled(id, None);
            }
            if ready.is_some() && state.ready.is_none() {
                state.ready = ready;
                agent.ready.notify_all();
            }
            drop(state);
            if initialized {
                self.protocol_write(id, generation, true);
            }
            if completed {
                self.protocol_write(id, generation, false);
                self.drain(id, generation);
            }
            if exited {
                self.release_handle(id, generation);
            }
        } else if let Inbound::Event(event @ AgentEvent::Exited { .. }) = inbound {
            // A replacement may already be starting. Preserve the old
            // exit in history without changing the replacement's state.
            if let Err(error) = self
                .sessions()
                .and_then(|sessions| sessions.append_event(id, event))
            {
                tracing::warn!(%id, %error, "cannot append previous agent exit");
            }
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_before_handoff(&self, hook: impl Fn(&str) + Send + Sync + 'static) {
        *self.before_handoff.lock().unwrap() = Some(Arc::new(hook));
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_before_compact_input(&self, hook: impl Fn(&str) + Send + Sync + 'static) {
        *self.before_compact_input.lock().unwrap() = Some(Arc::new(hook));
    }

    fn on_inbound(
        self: &Arc<Self>,
        session_id: &str,
        inbound: Inbound,
        usage_account: Option<&str>,
    ) {
        let result = (|| -> Result<()> {
            let sessions = self.sessions()?;
            match inbound {
                Inbound::Event(AgentEvent::AssistantDelta { id, delta }) => {
                    self.sink.emit(CoreEvent::AssistantDelta {
                        session_id: session_id.into(),
                        id,
                        delta,
                    });
                }
                Inbound::Event(AgentEvent::RateLimit {
                    window,
                    used_percent,
                    resets_at,
                }) => {
                    if let Some(usage) = self.usage.get() {
                        let session = sessions.get(session_id)?;
                        let provider = match session.agent {
                            AgentKind::Claude => Provider::Claude,
                            AgentKind::Codex => Provider::Codex,
                            AgentKind::Blank => return Ok(()),
                        };
                        if let Some(account) = usage_account {
                            usage.record(account, provider, &window, used_percent, resets_at)?;
                        }
                    }
                }
                Inbound::Event(event @ AgentEvent::Exited { code, .. }) => {
                    // A team lead's endpoint ends with its agent. First: a failure below must not leave the token usable.
                    if let Some(team) = self.team() {
                        team.lead_exited(session_id);
                    }
                    self.cancel_pending(session_id)?;
                    sessions.append_event(session_id, event)?;
                    if !self.shutting_down.load(Ordering::Acquire)
                        && sessions.get(session_id)?.state != SessionState::Sleeping
                    {
                        // S-CH-20: a crash holds the queue (an exit the app caused leaves the session Sleeping)
                        if code != Some(0) {
                            sessions.set_queue_hold(session_id, Some(QueueHold::Failed));
                        }
                        sessions.set_state_input(
                            session_id,
                            StateInput::ProcessExited {
                                code,
                                terminal: false,
                            },
                        )?;
                    }
                }
                Inbound::Event(event) => {
                    if let AgentEvent::SessionStarted { agent_ref, .. } = &event {
                        sessions.set_agent_ref(session_id, agent_ref)?;
                    }
                    // S-SW-11: the limit is kept on the session before the event is appended. The adapters send it
                    // before the turn's `TurnCompleted`, so the session carries it when it becomes WaitingInput, and
                    // that change toasts as a limit.
                    if let AgentEvent::LimitReached {
                        window,
                        model,
                        resets_at,
                        ..
                    } = &event
                    {
                        let hit = LimitHit {
                            agent: sessions.get(session_id)?.agent,
                            window: window.clone(),
                            model: model.clone(),
                            resets_at: resets_at.clone(),
                            observed_at: now_rfc3339(),
                        };
                        sessions.set_limit(session_id, Some(&hit))?;
                        // S-CH-20: and the queue waits for the user
                        sessions.set_queue_hold(session_id, Some(QueueHold::Limit));
                    }
                    // S-CH-20: an error in the middle of a turn holds the queue too
                    if matches!(event, AgentEvent::Error { .. }) {
                        sessions.set_queue_hold(session_id, Some(QueueHold::Failed));
                    }
                    sessions.append_event(session_id, event)?;
                }
                Inbound::PermissionAsk {
                    request_id,
                    tool,
                    input,
                    choices,
                } => {
                    self.permission_ask(session_id, request_id, tool, input, choices)?;
                }
                Inbound::QuestionAsk {
                    request_id,
                    questions,
                } => {
                    self.question_ask(session_id, request_id, questions)?;
                }
                Inbound::Mode(mode) => {
                    self.apply_mode(session_id, mode)?;
                }
                Inbound::Models(models) => {
                    let kind = sessions.get(session_id)?.agent;
                    {
                        // Retain what this run learned even after a session is forgotten.
                        let mut reported = self
                            .reported_models
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner);
                        for model in &models {
                            if let Some((_, existing)) = reported
                                .iter_mut()
                                .find(|(agent, m)| *agent == kind && m.value == model.value)
                            {
                                *existing = model.clone();
                            } else if reported.iter().filter(|(agent, _)| *agent == kind).count()
                                < 100
                            {
                                // Bound the run-wide catalog per agent; existing ids still refresh.
                                reported.push((kind, model.clone()));
                            }
                        }
                    }
                    self.models
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(session_id.into(), models.clone());
                    self.sink.emit(CoreEvent::ModelsChanged {
                        session_id: session_id.into(),
                        models,
                    });
                }
                Inbound::ModelChanged(model) => {
                    let s = sessions.get(session_id)?;
                    sessions.set_model_settings(session_id, model, s.effort)?;
                }
                Inbound::EffortChanged(effort) => {
                    let s = sessions.get(session_id)?;
                    sessions.set_model_settings(session_id, s.model, effort)?;
                }
                Inbound::FastChanged(fast) => {
                    sessions.set_fast(session_id, Some(fast))?;
                }
                // S-CH-20: before the `TurnCompleted` that follows starts the drain
                Inbound::TurnFailed => {
                    sessions.set_queue_hold(session_id, Some(QueueHold::Failed));
                }
                Inbound::Commands(commands) => {
                    self.commands
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(session_id.into(), commands.clone());
                    self.sink.emit(CoreEvent::CommandsChanged {
                        session_id: session_id.into(),
                        commands,
                    });
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(%session_id, %error, "cannot route agent event");
        }
    }
}

/// S-MD-1: the catalog row a saved model names, by its full id or one of its aliases; `None` is the default row.
fn offered<'a>(models: &'a [AgentModel], model: Option<&str>) -> Option<&'a AgentModel> {
    match model {
        Some(value) => models
            .iter()
            .find(|m| m.value == value || m.aliases.iter().any(|a| a == value)),
        None => models.iter().find(|m| m.is_default),
    }
}

impl SessionRuntime for ChatRuntime {
    fn has_pending(&self, id: &str) -> bool {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .any(|(session_id, _)| session_id == id)
    }

    fn start_if(
        &self,
        s: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        _permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<bool> {
        // The first pass may call stop/sleep; the second is a pure validation.
        if !allow()? {
            return Ok(false);
        }
        let agent = self.agent(&s.id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !allow()? {
            return Ok(false);
        }
        self.start_locked(s)?;
        Ok(true)
    }
    /// The app's own sleep, for lack of work (the idle sleep of S-SE-5, and of a team worker, S-TEAM-9): it is remembered
    /// as the app's, so that a message of the team lead may start the agent again (`idle_slept`). Any start, and any other
    /// sleep, forgets it. An agent that does not run was not put to sleep by the app: one stopped on purpose, or whose
    /// process ended, is not remembered, and so no message starts it.
    fn sleep_if(&self, session_id: &str, prepare: &mut dyn FnMut() -> Result<bool>) -> Result<()> {
        let agent = self.agent(session_id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !prepare()? {
                return Ok(());
            }
            state.idle_slept = state.active;
            state.active = false;
        }
        self.stop_locked(session_id)
    }

    fn with_delete_lock(
        &self,
        session_id: &str,
        change: &mut crate::sessions::runtime::DeleteOperation<'_>,
    ) -> Result<()> {
        let agent = self.agent(session_id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        change(&mut |stopped| {
            if stopped {
                return Ok(());
            }
            if self.is_running(session_id) {
                self.sleep_locked(session_id)?;
            } else {
                self.stop_locked(session_id)?;
            }
            Ok(())
        })
    }

    fn forget(&self, session_id: &str) -> Result<()> {
        ChatRuntime::forget(self, session_id);
        Ok(())
    }
    fn start(&self, session: &Session) -> Result<()> {
        let agent = self.agent(&session.id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.start_locked(session)
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        let agent = self.agent(session_id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.stop_locked(session_id)
    }

    fn is_running(&self, session_id: &str) -> bool {
        let agent = self
            .handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(session_id)
            .cloned();
        agent.is_some_and(|agent| {
            agent
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .active
        })
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::{events::RecordingSink, model::*, Core};
    use std::time::{Duration, Instant};

    // S-VM-4: a running chat agent is read through its handle, whichever agent it is; a stopped one has no usage.
    #[cfg(windows)]
    #[test]
    fn usage_all_reads_the_process_tree_of_a_running_agent() {
        for kind in [AgentKind::Claude, AgentKind::Codex] {
            let dir = crate::testing::temp_dir();
            let core = Arc::new(Core::open(dir.path(), RecordingSink::new()).unwrap());
            let project = core
                .projects
                .add(AddProjectInput {
                    path: dir.path().to_string_lossy().into(),
                    mode: AddMode::Folder,
                })
                .unwrap()
                .remove(0);
            // Not a busy loop: ping waits about 30 s without using the CPU.
            let program = dir.path().join("agent.cmd");
            std::fs::write(&program, "@echo off\r\nping -n 30 127.0.0.1 >nul\r\n").unwrap();
            core.chat.set_test_program(kind, program, vec![]);
            let session = core
                .sessions
                .create(CreateSessionInput {
                    project_id: project.id,
                    agent: kind,
                    ..Default::default()
                })
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let usage = loop {
                let found = core
                    .chat
                    .usage_all()
                    .0
                    .into_iter()
                    .find(|(id, _)| *id == session.id);
                if let Some((_, usage)) = found {
                    break usage;
                }
                assert!(
                    Instant::now() < deadline,
                    "{kind:?}: no usage for its agent"
                );
                std::thread::sleep(Duration::from_millis(20));
            };
            assert!(
                usage.processes >= 1 && usage.ram_bytes > 0,
                "{kind:?}: {usage:?}"
            );

            // A send can hold the handle for up to 30 s (it waits for a Codex thread): the reading skips that agent, it
            // does not wait for it, and names it, so that its CPU mark is kept (it exists, it was just not read).
            core.monitor_sessions();
            assert!(
                core.session_cpu.lock().unwrap().contains_key(&session.id),
                "{kind:?}: no mark after a reading"
            );
            let busy = core.chat.agent(&session.id);
            let held = busy.handle.lock().unwrap();
            let (done, listed) = std::sync::mpsc::channel();
            let reader = core.clone();
            std::thread::spawn(move || {
                let _ = done.send((reader.chat.usage_all(), reader.monitor_sessions()));
            });
            let ((read, skipped), rows) = listed
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| panic!("{kind:?}: the reading waited for a busy agent"));
            assert!(
                read.iter().all(|(id, _)| *id != session.id),
                "{kind:?}: {read:?}"
            );
            assert_eq!(
                skipped,
                std::slice::from_ref(&session.id),
                "{kind:?}: the busy agent is named"
            );
            assert!(
                rows.iter().all(|row| row.session_id != session.id),
                "{kind:?}: {rows:?}"
            );
            assert!(
                core.session_cpu.lock().unwrap().contains_key(&session.id),
                "{kind:?}: the busy agent lost its mark"
            );
            drop(held);

            core.chat.sleep(&session.id).unwrap();
            let (read, skipped) = core.chat.usage_all();
            assert!(
                read.is_empty() && skipped.is_empty(),
                "{kind:?}: a stopped agent has no usage: {read:?} {skipped:?}"
            );
        }
    }

    // An agent that does not run has nothing to read and nothing to keep, so it is in neither list, whoever holds its
    // handle: `release_handle` takes the handle of an exited agent for a moment, and that moment is not "busy". The
    // same held handle of an agent that runs is busy (a send holds it): it exists, it was just not read.
    #[test]
    fn usage_all_skips_a_stopped_agent_whose_handle_is_held() {
        let dir = crate::testing::temp_dir();
        let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
        let agent = core.chat.agent("agent");
        assert!(!core.chat.is_running("agent"));
        let held = agent.handle.lock().unwrap();
        let (read, busy) = core.chat.usage_all();
        assert!(
            read.is_empty() && busy.is_empty(),
            "a stopped agent is in neither list: {read:?} {busy:?}"
        );
        agent.state.lock().unwrap().active = true;
        let (read, busy) = core.chat.usage_all();
        assert!(read.is_empty(), "{read:?}");
        assert_eq!(
            busy,
            ["agent"],
            "a running agent with a held handle is busy"
        );
        drop(held);
    }

    // S-SB-7, S-CH-10
    #[test]
    fn forget_only_discards_stopped_session_runtime_memory() {
        let dir = crate::testing::temp_dir();
        let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
        let chat = &core.chat;
        let agent = chat.agent("session");
        chat.commands
            .lock()
            .unwrap()
            .insert("session".into(), vec![]);
        chat.models.lock().unwrap().insert("session".into(), vec![]);
        chat.pending.lock().unwrap().insert(
            ("session".into(), "ask".into()),
            PendingAsk {
                seq: 1,
                token: "token".into(),
                questions: None,
                choices: vec![],
            },
        );
        agent.state.lock().unwrap().active = true;
        chat.forget("session");
        assert!(chat.handles.lock().unwrap().contains_key("session"));
        assert!(chat.commands.lock().unwrap().contains_key("session"));
        agent.state.lock().unwrap().active = false;
        chat.forget("session");
        assert!(!chat.handles.lock().unwrap().contains_key("session"));
        assert!(chat.commands.lock().unwrap().is_empty());
        assert!(chat.models.lock().unwrap().is_empty());
        assert!(chat.pending.lock().unwrap().is_empty());
        assert!(!chat.is_running("session"));
        assert!(chat.handles.lock().unwrap().is_empty());
    }

    // S-SB-7, S-CH-1
    #[test]
    fn delete_holds_operation_until_row_is_gone_and_waiting_send_is_not_found() {
        let dir = crate::testing::temp_dir();
        let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        #[cfg(windows)]
        {
            let program = dir.path().join("waiting.cmd");
            std::fs::write(&program, "@echo off\r\ncall :wait >held\r\nexit /b\r\n:wait\r\necho running>running\r\n:loop\r\ngoto loop\r\n").unwrap();
            core.chat
                .set_test_program(AgentKind::Claude, program, vec![]);
        }
        #[cfg(not(windows))]
        core.chat
            .set_test_program(AgentKind::Claude, dir.path().join("missing"), vec![]);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                ..Default::default()
            })
            .unwrap();
        let agent = core.chat.agent(&session.id);
        #[cfg(windows)]
        {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !dir.path().join("running").exists() {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(core.chat.is_running(&session.id));
        }
        #[cfg(not(windows))]
        {
            agent.state.lock().unwrap().active = true;
        }
        // Pause deletion immediately before the DB delete, after runtime.stop.
        let focused = core.sessions.focused.lock().unwrap();
        let sessions = core.sessions.clone();
        let id = session.id.clone();
        let deleting = std::thread::spawn(move || sessions.delete(&id, false));
        let deadline = Instant::now() + Duration::from_secs(5);
        // Never block on `state` here: this thread holds `focused`, and the agent's exit callback holds `state`
        // while it waits for `focused` (append_event) — a blocking lock deadlocked the suite under load.
        loop {
            let stopped = match agent.state.try_lock() {
                Ok(state) => !state.active,
                Err(std::sync::TryLockError::WouldBlock) => true,
                Err(std::sync::TryLockError::Poisoned(e)) => panic!("{e}"),
            };
            if stopped && agent.operation.try_lock().is_err() {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let held = agent.operation.try_lock().is_err();
        let chat = core.chat.clone();
        let id = session.id.clone();
        let sending = std::thread::spawn(move || chat.send(&id, "late", vec![], false));
        drop(focused);
        deleting.join().unwrap().unwrap();
        let result = sending.join().unwrap();
        assert!(held, "delete released operation before deleting the row");
        assert!(matches!(result, Err(CoreError::NotFound(_))));
        assert!(!core.chat.is_running(&session.id));
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            assert!(
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .share_mode(0)
                    .open(dir.path().join("held"))
                    .is_ok(),
                "delete left the agent process alive"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        agents::event::PermissionDecision,
        events::RecordingSink,
        model::{AddMode, AddProjectInput, CreateSessionInput},
    };
    use serde_json::Value;
    use std::time::Duration;

    struct FailingHandle {
        failed: bool,
        /// The write is refused before any byte of it: the adapter says so (`agents::UNSENT`).
        unsent: bool,
        messages: Arc<Mutex<Vec<String>>>,
    }
    fn maintenance_rig() -> (crate::testing::TestDir, crate::Core, Session) {
        maintenance_rig_for(AgentKind::Claude)
    }

    fn maintenance_rig_for(kind: AgentKind) -> (crate::testing::TestDir, crate::Core, Session) {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let mut session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: kind,
                ..Default::default()
            })
            .unwrap();
        let host = core.hosts.add_ssh(&format!("chat-{}", session.id)).unwrap();
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &session.id],
            )
            .unwrap();
        session.host_id = host.id;
        (data, core, session)
    }

    // S-CX-2
    #[test]
    fn failed_codex_compact_write_returns_error_and_restores_idle() {
        let (_data, core, session) = maintenance_rig_for(AgentKind::Codex);
        let id = &session.id;
        // Keep the runtime active independently of the closed pipe, so exit handling
        // cannot reset the session state and hide a failed rollback.
        let agent = core.chat.agent(id);
        agent.state.lock().unwrap().active = true;
        *agent.handle.lock().unwrap() = Some(Box::new(
            crate::agents::codex::CodexHandle::test_with_broken_input_pipe(),
        ));
        core.sessions
            .set_state_input(id, StateInput::Spawned)
            .unwrap();
        core.sessions
            .set_state_input(id, StateInput::UserStopped)
            .unwrap();
        assert_eq!(
            core.sessions.get(id).unwrap().state,
            SessionState::WaitingInput
        );

        let result = core.chat.compact(id);
        assert!(matches!(result, Err(CoreError::Process(_))), "{result:?}");
        assert!(core.chat.is_running(id));
        assert_eq!(
            core.sessions.get(id).unwrap().state,
            SessionState::WaitingInput
        );
    }

    #[test]
    fn m33_delivery_record_failure_is_uncertain() {
        let (data, core, session) = maintenance_rig();
        let id = &session.id;
        let calls = core.chat.test_successful_handle(id);
        core.sessions
            .set_state_input(id, StateInput::Spawned)
            .unwrap();
        core.sessions
            .set_state_input(id, StateInput::TerminalReady)
            .unwrap();
        core.db.conn().execute_batch("CREATE TEMP TRIGGER reject_delivery BEFORE UPDATE OF state ON delivery WHEN NEW.state='delivered' BEGIN SELECT RAISE(ABORT,'record failed'); END;").unwrap();
        assert!(core
            .chat
            .send_with_id(id, "keep me", vec![], false, Some("same"))
            .unwrap_err()
            .to_string()
            .contains("record failed"));
        drop(core);
        let core = crate::Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        assert_eq!(
            core.delivery_list(id).unwrap()[0].item.state,
            crate::model::MessageDeliveryState::Attempted
        );
        assert_eq!(
            core.db
                .conn()
                .query_row("SELECT text FROM delivery WHERE session_id=?1", [id], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "keep me"
        );
        assert!(core
            .chat
            .send_with_id(id, "keep me", vec![], false, Some("same"))
            .is_err());
        let transport_calls = calls.lock().unwrap().len();
        assert_eq!(transport_calls, 1);
    }

    #[test]
    fn m33_delivery_prewrite_and_partial_failure() {
        let (_data, core, session) = maintenance_rig();
        let id = &session.id;
        let calls = core.chat.test_partial_handle(id);
        core.sessions
            .set_state_input(id, StateInput::Spawned)
            .unwrap();
        core.sessions
            .set_state_input(id, StateInput::TerminalReady)
            .unwrap();
        core.db.conn().execute_batch("CREATE TEMP TRIGGER reject_delivery BEFORE INSERT ON delivery BEGIN SELECT RAISE(ABORT,'insert failed'); END;").unwrap();
        assert!(core.chat.send(id, "blocked", vec![], false).is_err());
        assert!(calls.lock().unwrap().is_empty());
        assert!(!core
            .sessions
            .open(id, 0)
            .unwrap()
            .items
            .iter()
            .any(|i| matches!(i.event, AgentEvent::UserMessage { .. })));
        core.db
            .conn()
            .execute_batch("DROP TRIGGER reject_delivery")
            .unwrap();
        assert!(core.chat.send(id, "maybe", vec![], false).is_err());
        let row = core.delivery_list(id).unwrap().remove(0);
        assert_eq!(
            row.item.state,
            crate::model::MessageDeliveryState::Attempted
        );
        assert_eq!(
            core.delivery_retry(&row.item.id).unwrap().state,
            crate::model::MessageDeliveryState::Delivered
        );
        assert!(core.delivery_retry(&row.item.id).is_err());
        assert!(core.delivery_list(id).unwrap().is_empty());
        assert_eq!(*calls.lock().unwrap(), ["maybe", "maybe"]);
    }

    #[test]
    fn m33_secret_answer_requires_reentry() {
        let (_data, core, session) = maintenance_rig();
        let id = &session.id;
        core.chat.test_unsent_handle(id);
        core.sessions
            .set_state_input(id, StateInput::UserSent)
            .unwrap();
        core.chat
            .question_ask(
                id,
                "ask-1".into(),
                vec![crate::agents::event::AskQuestion {
                    header: "Code".into(),
                    question: "Code?".into(),
                    options: vec![],
                    multi_select: false,
                    allow_other: true,
                    secret: true,
                }],
            )
            .unwrap();
        core.chat.test_remove_handle(id);
        assert!(core
            .chat
            .answer_question(id, "ask-1", Some(vec![vec!["never-store-123".into()]]))
            .is_err());
        assert!(core
            .chat
            .pending
            .lock()
            .unwrap()
            .contains_key(&(id.clone(), "ask-1".into())));
        let row = core.delivery_list(id).unwrap().remove(0);
        assert_eq!(row.retry, crate::model::DeliveryRetry::Reenter);
        assert!(core
            .delivery_retry(&row.item.id)
            .unwrap_err()
            .to_string()
            .contains("again"));
        let db = core.db.conn();
        let leaked:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM delivery WHERE response LIKE '%never-store-123%' OR error LIKE '%never-store-123%' OR text LIKE '%never-store-123%') OR EXISTS(SELECT 1 FROM transcript WHERE event_json LIKE '%never-store-123%')",[],|r|r.get(0)).unwrap();
        assert!(!leaked);
        drop(db);
        core.delivery_discard(&row.item.id).unwrap();
        assert!(core
            .chat
            .pending
            .lock()
            .unwrap()
            .contains_key(&(id.clone(), "ask-1".into())));
    }

    #[test]
    fn m33_answer_failure_keeps_pending() {
        let (_data, core, session) = maintenance_rig();
        let id = &session.id;
        core.chat.test_unsent_handle(id);
        core.sessions
            .set_state_input(id, StateInput::UserSent)
            .unwrap();
        core.chat
            .permission_ask(id, "ask-1".into(), "Read".into(), Value::Null, vec![])
            .unwrap();
        core.chat.test_remove_handle(id);
        assert!(core
            .chat
            .answer_permission(id, "ask-1", PermissionDecision::Deny { reason: None })
            .is_err());
        let pending = core
            .chat
            .pending
            .lock()
            .unwrap()
            .keys()
            .map(|(_, key)| (key.clone(), ()))
            .collect::<std::collections::HashMap<_, _>>();
        assert!(pending.contains_key("ask-1"));
        assert!(!core
            .sessions
            .open(id, 0)
            .unwrap()
            .items
            .iter()
            .any(|item| matches!(item.event, AgentEvent::PermissionResolved { .. })));
    }

    #[test]
    fn m33_send_failure_does_not_look_delivered() {
        let (_data, core, session) = maintenance_rig();
        let id = &session.id;
        core.chat.test_unsent_handle(id);
        core.sessions
            .set_state_input(id, StateInput::Spawned)
            .unwrap();
        core.sessions
            .set_state_input(id, StateInput::TerminalReady)
            .unwrap();
        let path = _data.path().join("notes.txt");
        std::fs::write(&path, "notes").unwrap();
        let files = vec![path.to_string_lossy().into_owned()];
        assert!(core.chat.send(id, "keep me", files.clone(), false).is_err());
        let row: (String, String, String) = core
            .db
            .conn()
            .query_row(
                "SELECT state,text,attachments FROM delivery WHERE session_id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "failed".into(),
                "keep me".into(),
                serde_json::to_string(&files).unwrap()
            )
        );
    }

    // S-CH-17
    #[test]
    fn failed_second_request_append_does_not_keep_session_waiting() {
        for question in [false, true] {
            let (_data, core, session) = maintenance_rig();
            let id = &session.id;
            core.chat.test_unsent_handle(id);
            core.sessions
                .set_state_input(id, StateInput::UserSent)
                .unwrap();
            core.chat
                .permission_ask(id, "first".into(), "Read".into(), Value::Null, vec![])
                .unwrap();
            assert_eq!(
                core.sessions.get(id).unwrap().state,
                SessionState::NeedsPermission
            );

            core.db
                .conn()
                .execute_batch(
                    "CREATE TEMP TRIGGER reject_second_request BEFORE INSERT ON transcript
                     WHEN json_extract(NEW.event_json, '$.request_id') = 'second'
                     BEGIN SELECT RAISE(ABORT, 'request write failed'); END;",
                )
                .unwrap();
            let error = if question {
                core.chat.question_ask(id, "second".into(), vec![])
            } else {
                core.chat
                    .permission_ask(id, "second".into(), "Read".into(), Value::Null, vec![])
            }
            .unwrap_err();
            assert!(error.to_string().contains("request write failed"));
            core.chat
                .answer_permission(id, "first", PermissionDecision::Allow)
                .unwrap();
            assert_eq!(
                core.sessions.get(id).unwrap().state,
                SessionState::Working,
                "answering the only visible request must leave NeedsPermission after a failed append"
            );
        }
    }

    // S-UB-8
    #[test]
    fn release_drain_never_wakes_stopped_worker() {
        let (_data, core, session) = maintenance_rig();
        core.queue.push(&session.id, "old", &[]).unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::UserStopped)
            .unwrap();
        let mut wakes = 0;
        let result = core.chat.send_locked(
            &session.id,
            "old",
            vec![],
            false,
            Some(QueueDelivery::Released("unused")),
            None,
            &mut |delivery| {
                if delivery == Delivery::Wake {
                    wakes += 1;
                }
                Err(CoreError::Conflict("test refuses wake".into()))
            },
        );
        assert!(result.is_err());
        assert_eq!(wakes, 0, "release must not request a process start");
        assert_eq!(core.queue.list(&session.id).unwrap().len(), 1);
    }

    // S-UB-8
    #[test]
    fn released_backlog_precedes_normal_and_steer() {
        for steer in [false, true] {
            let (_data, core, session) = maintenance_rig();
            let drains = core.chat.test_watch_drains();
            let received = core.chat.test_successful_handle(&session.id);
            core.sessions
                .set_state_input(&session.id, StateInput::Spawned)
                .unwrap();
            let agent = core.chat.agent(&session.id);
            let operation = agent.operation.lock().unwrap();
            let hold = crate::hosts::maintenance::hold_for_op(&session.host_id);
            core.chat
                .send_locked(&session.id, "old", vec![], false, None, None, &mut |_| {
                    Ok(())
                })
                .unwrap();
            // The operation lock deliberately delays every release drain.
            drop(hold);
            let outcome = core
                .chat
                .send_locked(&session.id, "new", vec![], steer, None, None, &mut |_| {
                    Ok(())
                })
                .unwrap();
            assert!(matches!(outcome, SendOutcome::Queued { .. }));
            assert!(received.lock().unwrap().is_empty());
            assert_eq!(
                core.queue
                    .list(&session.id)
                    .unwrap()
                    .iter()
                    .map(|m| m.text.as_str())
                    .collect::<Vec<_>>(),
                ["old", "new"]
            );
            drop(operation);
            // Releasing the hold and queuing the new message each schedule a drain.
            for _ in 0..2 {
                drains.recv_timeout(Duration::from_secs(5)).unwrap();
            }
        }
    }

    // S-UB-8
    #[test]
    fn queue_send_now_holds_permit_through_ack() {
        let (_data, core, session) = maintenance_rig();
        core.chat.test_successful_handle(&session.id);
        let message = core.queue.push(&session.id, "old", &[]).unwrap();
        let host = session.host_id.clone();
        *core.chat.test_before_ack.lock().unwrap() = Some(Box::new(move || {
            assert_eq!(
                crate::hosts::maintenance::active_permits(&host),
                1,
                "delivery admission ended before durable acknowledgement"
            );
        }));
        core.chat.queue_send_now(&session.id, &message.id).unwrap();
        assert!(core.queue.list(&session.id).unwrap().is_empty());
    }

    // S-UB-8
    #[test]
    fn sent_message_whose_recording_failed_is_never_sent_again() {
        let (_data, core, session) = maintenance_rig();
        let received = core.chat.test_successful_handle(&session.id);
        core.sessions
            .set_state_input(&session.id, StateInput::Spawned)
            .unwrap();
        core.queue.push(&session.id, "once", &[]).unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::TerminalReady)
            .unwrap();
        // The agent gets the message; the transaction that records it fails.
        core.db
            .conn()
            .execute_batch("CREATE TRIGGER reject_delivered BEFORE DELETE ON queued_messages BEGIN SELECT RAISE(ABORT,'reject delivered'); END;")
            .unwrap();
        let drains = core.chat.test_watch_drains();
        core.chat.test_retry_held(&session.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*received.lock().unwrap(), ["once"]);
        // The next turn's drain finds it at the head again: only the recording may be retried.
        core.chat.test_turn_completed(&session.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            *received.lock().unwrap(),
            ["once"],
            "the agent got it twice"
        );
        core.db
            .conn()
            .execute_batch("DROP TRIGGER reject_delivered;")
            .unwrap();
        core.chat.test_turn_completed(&session.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            *received.lock().unwrap(),
            ["once"],
            "the agent got it twice"
        );
        assert!(core.queue.list(&session.id).unwrap().is_empty());
    }

    // S-UB-8: a plain message whose write failed after bytes may have gone out is shown as uncertain and never sent again;
    // no later drain records it as delivered without a word.
    #[test]
    fn uncertain_plain_write_is_shown_and_never_resent() {
        let (_data, core, session) = maintenance_rig();
        let received = core.chat.test_partial_handle(&session.id);
        core.sessions
            .set_state_input(&session.id, StateInput::Spawned)
            .unwrap();
        core.queue.push(&session.id, "maybe", &[]).unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::TerminalReady)
            .unwrap();
        let drains = core.chat.test_watch_drains();
        core.chat.test_retry_held(&session.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*received.lock().unwrap(), ["maybe"]);
        let notices = || {
            core.sessions
                .open(&session.id, 0)
                .unwrap()
                .items
                .into_iter()
                .filter(|item| {
                    matches!(&item.event, AgentEvent::Notice { text } if text == "notice.delivery_uncertain")
                })
                .count()
        };
        assert_eq!(notices(), 1, "the uncertain message is not shown as such");
        assert!(core.queue.list(&session.id).unwrap().is_empty());
        core.chat.test_turn_completed(&session.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*received.lock().unwrap(), ["maybe"], "sent again");
        assert_eq!(notices(), 1);
    }

    // S-UB-8
    #[test]
    fn queued_drain_holds_permit_through_ack() {
        let (_data, core, session) = maintenance_rig();
        core.chat.test_successful_handle(&session.id);
        core.sessions
            .set_state_input(&session.id, StateInput::Spawned)
            .unwrap();
        core.queue.push(&session.id, "old", &[]).unwrap();
        core.sessions
            .set_state_input(&session.id, StateInput::TerminalReady)
            .unwrap();
        let host = session.host_id.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        *core.chat.test_before_ack.lock().unwrap() = Some(Box::new(move || {
            tx.send(crate::hosts::maintenance::active_permits(&host))
                .unwrap();
        }));
        let drains = core.chat.test_watch_drains();
        core.chat.retry_held(&session.id);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            1,
            "drain admission ended before durable acknowledgement"
        );
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(core.queue.list(&session.id).unwrap().is_empty());
    }
    impl ChatRuntime {
        pub(crate) fn test_ack_point(&self) {
            if let Some(hook) = self.test_before_ack.lock().unwrap().take() {
                hook();
            }
        }
        pub(crate) fn test_watch_drains(&self) -> std::sync::mpsc::Receiver<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            *self.test_drain_done.lock().unwrap() = Some(tx);
            rx
        }
        pub(crate) fn test_turn_completed(self: &Arc<Self>, id: &str) {
            self.on_inbound(
                id,
                Inbound::Event(AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                }),
                None,
            );
            self.retry_held(id);
        }
        pub(crate) fn test_inbound(self: &Arc<Self>, id: &str, event: Inbound) {
            self.on_inbound(id, event, None);
        }
        pub(crate) fn test_remove_handle(&self, id: &str) {
            *self.agent(id).handle.lock().unwrap() = None;
        }
        pub(crate) fn test_exit(self: &Arc<Self>, id: &str) {
            let agent = self.agent(id);
            self.on_agent_callback(
                &agent,
                id,
                "",
                AgentKind::Claude,
                Inbound::Event(AgentEvent::Exited {
                    code: Some(0),
                    run_id: None,
                    stderr_tail: None,
                }),
            );
        }
        /// The drain a maintenance release runs.
        pub(crate) fn test_retry_held(self: &Arc<Self>, id: &str) {
            self.retry_held(id);
        }
        pub(crate) fn test_successful_handle(&self, id: &str) -> Arc<Mutex<Vec<String>>> {
            let messages = Arc::new(Mutex::new(Vec::new()));
            let agent = self.agent(id);
            agent.state.lock().unwrap().active = true;
            *agent.handle.lock().unwrap() = Some(Box::new(FailingHandle {
                failed: true,
                unsent: false,
                messages: messages.clone(),
            }));
            messages
        }
        /// A running agent whose input pipe takes nothing: every write is refused before a byte of it goes out.
        pub(crate) fn test_unsent_handle(&self, id: &str) -> Arc<Mutex<Vec<String>>> {
            let messages = Arc::new(Mutex::new(Vec::new()));
            let agent = self.agent(id);
            agent.state.lock().unwrap().active = true;
            *agent.handle.lock().unwrap() = Some(Box::new(FailingHandle {
                failed: true,
                unsent: true,
                messages: messages.clone(),
            }));
            messages
        }
        /// A running agent whose first write fails after the text may have gone out (`write failed`).
        pub(crate) fn test_partial_handle(&self, id: &str) -> Arc<Mutex<Vec<String>>> {
            let messages = Arc::new(Mutex::new(Vec::new()));
            let agent = self.agent(id);
            agent.state.lock().unwrap().active = true;
            *agent.handle.lock().unwrap() = Some(Box::new(FailingHandle {
                failed: false,
                unsent: false,
                messages: messages.clone(),
            }));
            messages
        }
        pub(crate) fn test_codex_without_thread(&self, id: &str) {
            let agent = self.agent(id);
            agent.state.lock().unwrap().active = true;
            *agent.handle.lock().unwrap() = Some(Box::new(
                crate::agents::codex::CodexHandle::test_without_thread(),
            ));
        }
    }
    impl AgentHandle for FailingHandle {
        fn send(&mut self, text: &str, _: &[String]) -> Result<()> {
            if self.unsent {
                return Err(CoreError::Process(crate::agents::UNSENT.into()));
            }
            self.messages.lock().unwrap().push(text.into());
            if !self.failed {
                self.failed = true;
                Err(CoreError::Process("write failed".into()))
            } else {
                Ok(())
            }
        }
        fn steer(&mut self, text: &str, attachments: &[String]) -> Result<()> {
            self.send(text, attachments)
        }
        fn interrupt(&mut self) -> Result<()> {
            Ok(())
        }
        fn answer_permission(&mut self, _: &str, _: &PermissionDecision) -> Result<()> {
            Ok(())
        }
        fn answer_question(&mut self, _: &str, _: Option<&[Vec<String>]>) -> Result<()> {
            Ok(())
        }
        fn set_permission_mode(&mut self, _: PermissionMode) -> Result<ModeChange> {
            Ok(ModeChange::Applied)
        }
        fn shutdown(&mut self) {}
    }

    // S-UB-5
    #[test]
    fn team_restore_exit_before_handoff_keeps_message_claimable() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let writes = core.chat.test_successful_handle(&worker.id);
        let message = core.queue.push(&worker.id, "saved", &[]).unwrap();
        let weak = Arc::downgrade(&core.chat);
        core.chat
            .set_before_handoff(move |id| weak.upgrade().unwrap().test_exit(id));
        assert!(core
            .chat
            .restore_queue_send_now(&worker.id, &message.id)
            .is_err());
        assert!(!core.queue.is_sending(&message.id).unwrap());
        assert!(writes.lock().unwrap().is_empty());
        assert_eq!(core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5: a write the agent's pipe refused before any byte of it left nothing uncertain behind: the saved message
    // stays in the queue, claimable again by the next restore.
    #[test]
    fn team_restore_unsent_write_keeps_message_claimable() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let writes = core.chat.test_unsent_handle(&worker.id);
        let message = core.queue.push(&worker.id, "saved", &[]).unwrap();
        assert!(core
            .chat
            .restore_queue_send_now(&worker.id, &message.id)
            .is_err());
        assert!(writes.lock().unwrap().is_empty());
        assert!(
            !core.queue.is_sending(&message.id).unwrap(),
            "nothing was written: the marker must not block the retry"
        );
        assert_eq!(core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-CH-6, S-LG-2: failed sends and steering must restore state and the first-message context.
    // S-UB-5
    #[test]
    fn team_message_delivery_acknowledges_only_success() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let agent = core.chat.agent(&worker.id);
        agent.state.lock().unwrap().active = true;
        let messages = Arc::new(Mutex::new(Vec::new()));
        *agent.handle.lock().unwrap() = Some(Box::new(FailingHandle {
            failed: false,
            unsent: false,
            messages: messages.clone(),
        }));
        let message = core.queue.push(&worker.id, "Next task.", &[]).unwrap();
        let count = || {
            core.db
                .conn()
                .query_row(
                    "SELECT count(*) FROM team_pending WHERE id=?1",
                    [&message.id],
                    |r| r.get::<_, u32>(0),
                )
                .unwrap()
        };
        assert_eq!(count(), 1);
        // Auto-drain must refuse a stale turn before it leaves any sending marker.
        {
            let _operation = agent.operation.lock().unwrap();
            assert!(core
                .chat
                .send_locked(
                    &worker.id,
                    &message.text,
                    vec![],
                    false,
                    Some(QueueDelivery::Turn("stale-generation", &message.id)),
                    None,
                    &mut |_| Ok(())
                )
                .is_err());
        }
        assert!(!core.queue.is_sending(&message.id).unwrap());
        assert!(messages.lock().unwrap().is_empty());
        assert!(core.chat.queue_send_now(&worker.id, &message.id).is_err());
        assert_eq!(count(), 1);
        assert_eq!(core.queue.list(&worker.id).unwrap().len(), 1);
        // A write error may follow a partial delivery. Keep the stored id uncertain until the user discards it.
        assert!(core.chat.queue_send_now(&worker.id, &message.id).is_err());
        assert_eq!(*messages.lock().unwrap(), ["Next task."]);
        core.chat.queue_remove(&worker.id, &message.id).unwrap();
        assert!(!core.queue.is_sending(&message.id).unwrap());
        let retry = core.queue.push(&worker.id, "Next task.", &[]).unwrap();
        core.chat.queue_send_now(&worker.id, &retry.id).unwrap();
        assert_eq!(count(), 0);
        assert!(core.queue.list(&worker.id).unwrap().is_empty());
        assert_eq!(*messages.lock().unwrap(), ["Next task.", "Next task."]);
    }

    // S-CH-6, S-LG-2: failed sends and steering must restore state and the first-message context.
    #[test]
    fn failed_send_restores_state_reports_error_and_keeps_prefix() {
        for steer in [false, true] {
            let data = crate::testing::temp_dir();
            let core = crate::Core::open(data.path(), RecordingSink::new()).unwrap();
            let project = core
                .projects
                .add(AddProjectInput {
                    path: data.path().to_string_lossy().into_owned(),
                    mode: AddMode::Folder,
                })
                .unwrap()
                .remove(0);
            let session = core
                .sessions
                .create(CreateSessionInput {
                    project_id: project.id,
                    agent: AgentKind::Blank,
                    ..Default::default()
                })
                .unwrap();
            core.db
                .conn()
                .execute(
                    "UPDATE sessions SET agent='claude' WHERE id=?1",
                    [&session.id],
                )
                .unwrap();
            let agent = core.chat.agent(&session.id);
            agent.state.lock().unwrap().active = true;
            let messages = Arc::new(Mutex::new(Vec::new()));
            *agent.handle.lock().unwrap() = Some(Box::new(FailingHandle {
                failed: false,
                unsent: false,
                messages: messages.clone(),
            }));
            core.sessions
                .set_first_message_prefix(&session.id, "prior context".into());
            assert!(core.chat.send(&session.id, "first", vec![], steer).is_err());
            assert_ne!(
                core.sessions.get(&session.id).unwrap().state,
                SessionState::Working
            );
            assert!(core.sessions.open(&session.id, 0).unwrap().items.iter().any(|i| matches!(&i.event, AgentEvent::Error { message } if message.contains("write failed"))));
            assert_eq!(
                core.chat.send(&session.id, "retry", vec![], false).unwrap(),
                SendOutcome::Sent
            );
            assert_eq!(messages.lock().unwrap()[1], "prior context\n\n---\n\nretry");
        }
    }
}
