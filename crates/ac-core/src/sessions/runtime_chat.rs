use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use crate::accounts::AccountService;
use crate::agents::event::AgentEvent;
use crate::agents::{spawn_agent, AgentHandle, Inbound, SpawnOptions};
use crate::events::{CoreEvent, EventSink};
use crate::ids::new_id;
use crate::model::{AgentKind, Provider, Session, SessionState};
use crate::settings::SettingsService;
use crate::{CoreError, Result};

use super::queue::QueueStore;
use super::runtime::SessionRuntime;
use super::state::StateInput;
use super::SessionService;

struct RunningAgent {
    generation: String,
    handle: Option<Box<dyn AgentHandle>>,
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
    _queue: Arc<QueueStore>, // M4-T06 drains one message after TurnCompleted.
    sink: Arc<dyn EventSink>,
    _rt: tokio::runtime::Handle, // M4-T07 schedules permission deadlines here.
    lifecycle: Mutex<()>,
    handles: Mutex<HashMap<String, RunningAgent>>,
    weak_self: Weak<Self>,
    #[cfg(any(test, feature = "testing"))]
    test_programs: Mutex<Vec<TestProgram>>,
}

impl ChatRuntime {
    pub fn new(
        sessions: Arc<SessionService>,
        accounts: Arc<AccountService>,
        settings: Arc<SettingsService>,
        queue: Arc<QueueStore>,
        sink: Arc<dyn EventSink>,
        rt: tokio::runtime::Handle,
    ) -> Arc<ChatRuntime> {
        Arc::new_cyclic(|weak| Self {
            sessions: Arc::downgrade(&sessions),
            accounts,
            settings,
            _queue: queue,
            sink,
            _rt: rt,
            lifecycle: Mutex::new(()),
            handles: Mutex::new(HashMap::new()),
            weak_self: weak.clone(),
            #[cfg(any(test, feature = "testing"))]
            test_programs: Mutex::new(Vec::new()),
        })
    }

    fn sessions(&self) -> Result<Arc<SessionService>> {
        self.sessions
            .upgrade()
            .ok_or_else(|| CoreError::Process("session service is closed".into()))
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_test_program(
        &self,
        kind: AgentKind,
        program: PathBuf,
        extra_env: Vec<(String, String)>,
    ) {
        let mut programs = self.test_programs.lock().unwrap();
        programs.retain(|entry| entry.kind != kind);
        programs.push(TestProgram {
            kind,
            program,
            extra_env,
        });
    }

    /// M4-T05 tests can send through the handle before the M4-T06 send API exists.
    #[cfg(any(test, feature = "testing"))]
    pub fn with_test_handle<T>(
        &self,
        id: &str,
        call: impl FnOnce(&SessionService, &mut dyn AgentHandle) -> Result<T>,
    ) -> Result<T> {
        let _lifecycle = self.lifecycle.lock().unwrap();
        let sessions = self.sessions()?;
        let mut handles = self.handles.lock().unwrap();
        let handle = handles
            .get_mut(id)
            .and_then(|entry| entry.handle.as_mut())
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?;
        call(&sessions, handle.as_mut())
    }

    fn start_locked(&self, session: &Session) -> Result<()> {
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
        sessions.set_state_input(&session.id, StateInput::Spawned)?;
        let generation = new_id();
        let result = (|| {
            let settings = self.settings.get()?;
            let provider = match session.agent {
                AgentKind::Claude => Provider::Claude,
                AgentKind::Codex => Provider::Codex,
                AgentKind::Blank => unreachable!(),
            };
            let account = match &session.account_id {
                Some(id) => Some(self.accounts.get(id)?),
                None => self.accounts.default_for(provider)?,
            };
            let opts = SpawnOptions {
                session_id: session.id.clone(),
                cwd: PathBuf::from(&session.cwd),
                account,
                resume_ref: sessions.agent_ref(&session.id)?,
                model: None,
                program: match session.agent {
                    AgentKind::Claude => settings.claude_path,
                    AgentKind::Codex => settings.codex_path,
                    AgentKind::Blank => None,
                }
                .map(PathBuf::from),
                extra_env: Vec::new(),
            };
            #[cfg(any(test, feature = "testing"))]
            let opts = {
                let mut opts = opts;
                if let Some(program) = self
                    .test_programs
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|entry| entry.kind == session.agent)
                {
                    opts.program = Some(program.program.clone());
                    opts.extra_env = program.extra_env.clone();
                }
                opts
            };
            let weak = self.weak_self.clone();
            let id = session.id.clone();
            let callback_generation = generation.clone();
            spawn_agent(
                session.agent,
                opts,
                Arc::new(move |inbound| {
                    let Some(runtime) = weak.upgrade() else {
                        return;
                    };
                    // Also serializes callbacks with start/send/sleep: an agent can
                    // write its first line (or exit) before spawn_agent returns.
                    let _lifecycle = runtime.lifecycle.lock().unwrap();
                    let (current, running) = runtime
                        .handles
                        .lock()
                        .unwrap()
                        .get(&id)
                        .map(|entry| {
                            (
                                entry.generation == callback_generation,
                                entry.handle.is_some(),
                            )
                        })
                        .unwrap_or_default();
                    if current
                        && (running || matches!(inbound, Inbound::Event(AgentEvent::Exited { .. })))
                    {
                        runtime.on_inbound(&id, inbound);
                    } else if let Inbound::Event(event @ AgentEvent::Exited { .. }) = inbound {
                        // A replacement may already be starting. Preserve the old
                        // exit in history without changing the replacement's state.
                        if let Err(error) = runtime
                            .sessions()
                            .and_then(|sessions| sessions.append_event(&id, event))
                        {
                            tracing::warn!(%id, %error, "cannot append previous agent exit");
                        }
                    }
                }),
            )
        })();
        match result {
            Ok(handle) => {
                self.handles.lock().unwrap().insert(
                    session.id.clone(),
                    RunningAgent {
                        generation,
                        handle: Some(handle),
                    },
                );
                Ok(())
            }
            Err(error) => {
                let event = AgentEvent::Error {
                    message: match &error {
                        CoreError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
                            "notice.cli_missing".into()
                        }
                        _ => error.to_string(),
                    },
                };
                sessions.append_event(&session.id, event.clone())?;
                sessions.set_state_input(&session.id, StateInput::Agent(&event))?;
                Err(error)
            }
        }
    }

    fn stop_locked(&self, id: &str) {
        if let Some(handle) = self
            .handles
            .lock()
            .unwrap()
            .get_mut(id)
            .and_then(|entry| entry.handle.take())
        {
            let mut handle = handle;
            handle.shutdown();
        }
    }

    pub fn sleep(&self, id: &str) -> Result<Session> {
        let _lifecycle = self.lifecycle.lock().unwrap();
        let sessions = self.sessions()?;
        sessions.set_state_input(id, StateInput::Slept)?;
        self.stop_locked(id);
        sessions.get(id)
    }

    pub fn wake(&self, id: &str) -> Result<Session> {
        let _lifecycle = self.lifecycle.lock().unwrap();
        let sessions = self.sessions()?;
        let session = sessions.set_state_input(id, StateInput::Woke)?;
        self.start_locked(&session)?;
        sessions.get(id)
    }

    fn on_inbound(self: &Arc<Self>, session_id: &str, inbound: Inbound) {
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
                    // ponytail: usage snapshots arrive in M7-T03 (UsageTracker hooks this arm)
                    tracing::debug!(%session_id, %window, used_percent, ?resets_at, "agent rate limit");
                }
                Inbound::Event(event @ AgentEvent::Exited { code }) => {
                    self.handles.lock().unwrap().remove(session_id);
                    sessions.append_event(session_id, event)?;
                    if sessions.get(session_id)?.state != SessionState::Sleeping {
                        sessions.set_state_input(
                            session_id,
                            StateInput::ProcessExited {
                                code,
                                terminal: false,
                            },
                        )?;
                    }
                    // M4-T07 resolves pending asks as auto-denied here.
                }
                Inbound::Event(event) => {
                    if let AgentEvent::SessionStarted { agent_ref, .. } = &event {
                        sessions.set_agent_ref(session_id, agent_ref)?;
                    }
                    sessions.append_event(session_id, event.clone())?;
                    sessions.set_state_input(session_id, StateInput::Agent(&event))?;
                    // M4-T06 drains one queued message after TurnCompleted.
                }
                Inbound::PermissionAsk { request_id, .. } => {
                    // M4-T07 persists the request and schedules its deadline.
                    tracing::debug!(%session_id, %request_id, "permission forwarding arrives in M4-T07");
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(%session_id, %error, "cannot route agent event");
        }
    }
}

impl SessionRuntime for ChatRuntime {
    fn start(&self, session: &Session) -> Result<()> {
        let _lifecycle = self.lifecycle.lock().unwrap();
        self.start_locked(session)
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        let _lifecycle = self.lifecycle.lock().unwrap();
        self.stop_locked(session_id);
        Ok(())
    }

    fn is_running(&self, session_id: &str) -> bool {
        self.handles
            .lock()
            .unwrap()
            .get(session_id)
            .is_some_and(|entry| entry.handle.is_some())
    }
}
