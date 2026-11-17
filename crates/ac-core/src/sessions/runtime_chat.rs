use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use crate::accounts::AccountService;
use crate::agents::event::{AgentEvent, AskQuestion, PermissionDecision};
use crate::agents::{AgentHandle, Attachment, Inbound, ModeChange, SpawnOptions};
use crate::events::{CoreEvent, EventSink};
use crate::ids::new_id;
use crate::model::{
    AgentCommand, AgentKind, AgentModel, PermissionMode, Provider, QueuedMessage, SendOutcome,
    Session, SessionState,
};
use crate::settings::SettingsService;
use crate::usage::UsageTracker;
use crate::{CoreError, Result};
use chrono::{DateTime, Utc};
use serde_json::Value;

use super::queue::QueueStore;
use super::runtime::SessionRuntime;
use super::state::StateInput;
use super::SessionService;

#[derive(Default)]
struct AgentState {
    generation: String,
    active: bool,
    usage_account: Option<String>,
    // Outer None means never bound; Some(None) means the CLI's System default.
    launch_account: Option<Option<String>>,
}

#[derive(Default)]
struct RunningAgent {
    // Outbound operations are serialized per session. Readers never acquire
    // either of these locks, so a full stdin pipe cannot stall stdout draining.
    operation: Mutex<()>,
    handle: Mutex<Option<Box<dyn AgentHandle>>>,
    state: Mutex<AgentState>,
}

struct PendingAsk {
    token: String,
    /// The questions of a question (S-CH-11); `None` for a permission request.
    questions: Option<Vec<AskQuestion>>,
    choices: Vec<PermissionDecision>,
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
    pending: Mutex<HashMap<(String, String), PendingAsk>>,
    weak_self: Weak<Self>,
    usage: OnceLock<Arc<UsageTracker>>,
    shutting_down: AtomicBool,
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
            queue,
            sink,
            rt,
            handles: Mutex::new(HashMap::new()),
            commands: Mutex::new(HashMap::new()),
            models: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            weak_self: weak.clone(),
            usage: OnceLock::new(),
            shutting_down: AtomicBool::new(false),
            #[cfg(any(test, feature = "testing"))]
            test_programs: Mutex::new(Vec::new()),
        })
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
        let selected = match model.as_deref() {
            Some(value) => models.iter().find(|m| m.value == value),
            None => models.iter().find(|m| m.is_default),
        };
        if model.as_ref().is_some_and(|m| m.trim().is_empty())
            || effort.as_ref().is_some_and(|e| e.trim().is_empty())
        {
            return Err(CoreError::Invalid(
                "Model and effort must not be empty".into(),
            ));
        }
        if !models.is_empty()
            && ((model.is_some() && selected.is_none())
                || effort
                    .as_ref()
                    .is_some_and(|e| selected.is_none_or(|m| !m.supported_efforts.contains(e))))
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
                    if let Some(effort) = session.effort {
                        handle.restore_effort(&effort)?;
                    }
                    Ok(())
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

    pub(crate) fn launch_account(&self, id: &str) -> Option<Option<String>> {
        self.existing_agent(id)?
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .launch_account
            .clone()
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
        self.sessions()?.get(id)?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.send_locked(id, text, attachments, steer, None)
    }

    fn send_locked(
        &self,
        id: &str,
        text: &str,
        attachments: Vec<String>,
        steer: bool,
        drain_generation: Option<&str>,
    ) -> Result<SendOutcome> {
        if text.trim().is_empty() && attachments.is_empty() {
            return Err(CoreError::Invalid("empty message".into()));
        }
        for path in &attachments {
            Attachment::from_path(path)?;
        }
        let sessions = self.sessions()?;
        if sessions.get(id)?.agent == AgentKind::Blank {
            return Err(CoreError::Invalid("blank sessions have no agent".into()));
        }
        sessions.rename_from_first_message(id, text)?;
        let agent = self.agent(id);
        {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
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
                let queued = self.queue.push(id, text, &attachments)?;
                self.emit_queue(id)?;
                return Ok(SendOutcome::Queued { queued });
            }
        }
        if !self.is_running(id) {
            if drain_generation.is_some() {
                return Err(CoreError::Conflict("agent exited".into()));
            }
            let session = sessions.set_state_input(id, StateInput::Woke)?;
            self.start_locked(&session)?;
        }
        {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.active {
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
            sessions.append_event(
                id,
                AgentEvent::UserMessage {
                    text: text.into(),
                    attachments: attachments.clone(),
                    steered: steer,
                },
            )?;
            // Publish Working before writing: the reader may deliver a permission
            // or complete the whole turn before the stdin write returns.
            sessions.set_state_input(id, StateInput::UserSent)?;
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        let handle = handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?;
        let prefix = sessions.take_first_message_prefix(id);
        let prefixed = prefix
            .as_ref()
            .map(|prefix| format!("{prefix}\n\n---\n\n{text}"));
        let text = prefixed.as_deref().unwrap_or(text);
        let result = if steer {
            handle.steer(text, &attachments)
        } else {
            handle.send(text, &attachments)
        };
        if let Err(error) = result {
            if let Some(prefix) = prefix {
                sessions.set_first_message_prefix(id, prefix);
            }
            let event = AgentEvent::Error {
                message: error.to_string(),
            };
            let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            sessions.append_event(id, event.clone())?;
            sessions.set_state_input(id, StateInput::Agent(&event))?;
            return Err(error);
        }
        Ok(SendOutcome::Sent)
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
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let message = self
            .queue
            .list(id)?
            .into_iter()
            .find(|m| m.id == queued_id)
            .ok_or_else(|| CoreError::NotFound(format!("queued message {queued_id}")))?;
        self.send_locked(id, &message.text, message.attachments, true, None)?;
        self.queue.remove(id, queued_id)?;
        self.emit_queue(id)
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

    /// Empties the session's queue (the UI's Clear all) and announces it.
    pub fn queue_clear(&self, id: &str) -> Result<Vec<QueuedMessage>> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.queue.clear(id)?;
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

    pub fn interrupt(&self, id: &str) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let sessions = self.sessions()?;
            self.cancel_pending(id)?;
            sessions.append_event(
                id,
                AgentEvent::Notice {
                    text: "notice.stopped".into(),
                },
            )?;
            sessions.set_state_input(id, StateInput::UserStopped)?;
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .interrupt()
    }

    pub fn answer_permission(
        &self,
        id: &str,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<()> {
        self.resolve(id, request_id, decision, false, None)
    }

    /// Answers a question of the agent (S-CH-11): per question what was picked or typed, `None` to refuse.
    pub fn answer_question(
        &self,
        id: &str,
        request_id: &str,
        answers: Option<Vec<Vec<String>>>,
    ) -> Result<()> {
        self.resolve_question(id, request_id, answers, false, None)
    }

    /// Takes the pending ask of that kind (a late answer, or the wrong kind, finds nothing); `check` can refuse it and leave it open.
    fn take_pending(
        &self,
        id: &str,
        request_id: &str,
        token: Option<&str>,
        question: bool,
        check: impl FnOnce(&PendingAsk) -> Result<()>,
    ) -> Result<PendingAsk> {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (id.into(), request_id.into());
        let Some(ask) = pending.get(&key).filter(|ask| {
            ask.questions.is_some() == question && token.is_none_or(|token| ask.token == token)
        }) else {
            return Err(CoreError::Invalid(
                "This request was already answered".into(),
            ));
        };
        check(ask)?;
        Ok(pending.remove(&key).expect("checked pending request"))
    }

    fn resolve_question(
        &self,
        id: &str,
        request_id: &str,
        answers: Option<Vec<Vec<String>>>,
        auto: bool,
        token: Option<&str>,
    ) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let ask = self.take_pending(id, request_id, token, true, |ask| {
                let asked = ask.questions.as_deref().unwrap_or_default();
                match &answers {
                    Some(given)
                        if given.len() != asked.len()
                            || given.iter().any(|a| {
                                a.is_empty() || a.iter().any(|text| text.trim().is_empty())
                            }) =>
                    {
                        Err(CoreError::Invalid("every question needs an answer".into()))
                    }
                    _ => Ok(()),
                }
            })?;
            // A secret goes to the agent and never into the transcript.
            let kept = answers.as_ref().map(|given| {
                ask.questions
                    .iter()
                    .flatten()
                    .zip(given)
                    .map(|(q, a)| {
                        if q.secret {
                            vec!["••••••".to_string()]
                        } else {
                            a.clone()
                        }
                    })
                    .collect()
            });
            self.sessions()?.append_event(
                id,
                AgentEvent::QuestionResolved {
                    request_id: request_id.into(),
                    answers: kept,
                    auto,
                },
            )?;
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .answer_question(request_id, answers.as_deref())
    }

    fn resolve(
        &self,
        id: &str,
        request_id: &str,
        decision: PermissionDecision,
        auto: bool,
        token: Option<&str>,
    ) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            // The adapter keeps the original input for the protocol answer.
            self.take_pending(id, request_id, token, false, |ask| {
                if matches!(
                    decision,
                    PermissionDecision::Allow | PermissionDecision::Deny { .. }
                ) || ask.choices.contains(&decision)
                {
                    Ok(())
                } else {
                    Err(CoreError::Invalid(
                        "This permission decision was not offered".into(),
                    ))
                }
            })?;
            // Persist before stdin: a fast tool result must follow its resolution
            // in the transcript without blocking the reader on the writer lock.
            self.sessions()?.append_event(
                id,
                AgentEvent::PermissionResolved {
                    request_id: request_id.into(),
                    decision: decision.clone(),
                    auto,
                },
            )?;
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .answer_permission(request_id, &decision)
    }

    // Caller holds this session's state lock; never write to a stopped process.
    fn cancel_pending(&self, id: &str) -> Result<()> {
        let requests = {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            let keys = pending
                .keys()
                .filter(|(session, _)| session == id)
                .cloned()
                .collect::<Vec<_>>();
            keys.into_iter()
                .map(|key| {
                    let ask = pending.remove(&key).expect("listed pending request");
                    (key.1, ask.questions.is_some())
                })
                .collect::<Vec<_>>()
        };
        let sessions = self.sessions()?;
        for (request_id, question) in requests {
            sessions.append_event(
                id,
                if question {
                    AgentEvent::QuestionResolved {
                        request_id,
                        answers: None,
                        auto: true,
                    }
                } else {
                    AgentEvent::PermissionResolved {
                        request_id,
                        decision: PermissionDecision::Deny {
                            reason: Some("stopped".into()),
                        },
                        auto: true,
                    }
                },
            )?;
        }
        Ok(())
    }

    /// Notes an ask nobody has answered: returns its token, its deadline and when the timer runs out.
    fn register(
        &self,
        id: &str,
        request_id: &str,
        questions: Option<Vec<AskQuestion>>,
        choices: Vec<PermissionDecision>,
    ) -> Result<(String, DateTime<Utc>, tokio::time::Instant)> {
        let seconds = self.settings.get()?.permission_timeout_secs;
        let invalid_timeout = || CoreError::Invalid("permission timeout is out of range".into());
        let duration = i64::try_from(seconds)
            .ok()
            .and_then(chrono::Duration::try_seconds)
            .ok_or_else(invalid_timeout)?;
        let deadline = Utc::now()
            .checked_add_signed(duration)
            .ok_or_else(invalid_timeout)?;
        let timer = tokio::time::Instant::now()
            .checked_add((deadline - Utc::now()).to_std().unwrap_or_default())
            .ok_or_else(invalid_timeout)?;
        let token = new_id();
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                (id.into(), request_id.into()),
                PendingAsk {
                    token: token.clone(),
                    questions,
                    choices,
                },
            );
        Ok((token, deadline, timer))
    }

    /// Refuses the ask when nobody has answered by the deadline: a permission is denied, a question declined.
    fn arm(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        token: String,
        timer: tokio::time::Instant,
    ) {
        let runtime = Arc::downgrade(self);
        let id = id.to_owned();
        self.rt.spawn(async move {
            tokio::time::sleep_until(timer).await;
            if let Some(runtime) = runtime.upgrade() {
                // Process writes are blocking; keep both runtime timer workers free.
                tokio::task::spawn_blocking(move || {
                    let question = runtime
                        .pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&(id.clone(), request_id.clone()))
                        .map(|ask| ask.questions.is_some());
                    let result = if question == Some(true) {
                        runtime.resolve_question(&id, &request_id, None, true, Some(&token))
                    } else {
                        let decision = PermissionDecision::Deny {
                            reason: Some("auto-denied: no answer before deadline".into()),
                        };
                        runtime.resolve(&id, &request_id, decision, true, Some(&token))
                    };
                    if let Err(error) = result {
                        tracing::debug!(%id, %request_id, %error, "ask deadline already resolved");
                    }
                });
            }
        });
    }

    fn permission_ask(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        tool: String,
        input: Value,
        choices: Vec<PermissionDecision>,
    ) -> Result<()> {
        let (token, deadline, timer) = self.register(id, &request_id, None, choices.clone())?;
        self.sessions()?.append_event(
            id,
            AgentEvent::PermissionRequested {
                request_id: request_id.clone(),
                tool,
                input,
                reason: None,
                deadline: deadline.to_rfc3339(),
                choices: (!choices.is_empty()).then_some(choices),
            },
        )?;
        self.arm(id, request_id, token, timer);
        Ok(())
    }

    fn question_ask(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        questions: Vec<AskQuestion>,
    ) -> Result<()> {
        let (token, deadline, timer) =
            self.register(id, &request_id, Some(questions.clone()), vec![])?;
        self.sessions()?.append_event(
            id,
            AgentEvent::QuestionAsked {
                request_id: request_id.clone(),
                questions,
                deadline: deadline.to_rfc3339(),
            },
        )?;
        self.arm(id, request_id, token, timer);
        Ok(())
    }

    fn drain(self: &Arc<Self>, id: &str, generation: &str) {
        // Never write from the stdout reader. A full stdin pipe must leave that
        // reader free to consume output while the outbound worker is blocked.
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
            let result = (|| -> Result<()> {
                if let Some(message) = runtime.queue.list(&id)?.into_iter().next() {
                    if runtime.send_locked(
                        &id,
                        &message.text,
                        message.attachments,
                        false,
                        Some(&generation),
                    )? == SendOutcome::Sent
                    {
                        runtime.queue.remove(&id, &message.id)?;
                        runtime.emit_queue(&id)?;
                    }
                }
                Ok(())
            })();
            if let Err(error) = result {
                tracing::debug!(%id, %error, "queued message retained");
            }
        });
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
            sessions.set_state_input(&session.id, StateInput::Spawned)?;
        }
        let result = (|| {
            let settings = self.settings.get()?;
            let provider = match session.agent {
                AgentKind::Claude => Provider::Claude,
                AgentKind::Codex => Provider::Codex,
                AgentKind::Blank => unreachable!(),
            };
            let account = self.accounts.default_for(provider)?;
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
            sessions.bind_launch_account(&session.id, account.as_ref().map(|a| a.id.as_str()))?;
            let opts = SpawnOptions {
                session_id: session.id.clone(),
                cwd: PathBuf::from(&session.cwd),
                account,
                resume_ref: sessions.agent_ref(&session.id)?,
                model: session.model.clone(),
                effort: session.effort.clone(),
                permission_mode: session.permission_mode,
                program: match session.agent {
                    AgentKind::Claude => settings.claude_path.clone(),
                    AgentKind::Codex => settings.codex_path.clone(),
                    AgentKind::Blank => None,
                }
                .map(PathBuf::from),
                extra_env: super::hooks::spawn::launch_env(&settings, session.agent),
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
                    opts.extra_env = program.extra_env.clone();
                }
                opts
            };
            let weak = self.weak_self.clone();
            let id = session.id.clone();
            let callback_generation = generation.clone();
            let callback_agent = Arc::downgrade(&agent);
            super::hooks::spawn::chat_agent(
                &settings,
                session.agent,
                opts,
                Arc::new(move |inbound| {
                    let Some(runtime) = weak.upgrade() else {
                        return;
                    };
                    let Some(agent) = callback_agent.upgrade() else {
                        return;
                    };
                    let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
                    if state.generation == callback_generation
                        && (state.active
                            || matches!(inbound, Inbound::Event(AgentEvent::Exited { .. })))
                    {
                        let completed =
                            matches!(inbound, Inbound::Event(AgentEvent::TurnCompleted { .. }));
                        let initialized = matches!(inbound, Inbound::Models(_));
                        let exited = matches!(inbound, Inbound::Event(AgentEvent::Exited { .. }));
                        if exited {
                            state.active = false;
                        }
                        runtime.on_inbound(&id, inbound, state.usage_account.as_deref());
                        drop(state);
                        if initialized {
                            runtime.protocol_write(&id, &callback_generation, true);
                        }
                        if completed {
                            runtime.protocol_write(&id, &callback_generation, false);
                            runtime.drain(&id, &callback_generation);
                        }
                        if exited {
                            runtime.release_handle(&id, &callback_generation);
                        }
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
                *agent.handle.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
                Ok(())
            }
            Err(error) => {
                agent
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .active = false;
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

    fn stop_locked(&self, id: &str) -> Result<()> {
        let agent = self.agent(id);
        let pending = {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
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

    pub fn sleep(&self, id: &str) -> Result<Session> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.sleep_locked(id)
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

    fn sleep_locked(&self, id: &str) -> Result<Session> {
        let agent = self.agent(id);
        let sessions = self.sessions()?;
        {
            let mut state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.active = false;
            self.cancel_pending(id)?;
            sessions.set_state_input(id, StateInput::Slept)?;
        }
        self.stop_locked(id)?;
        sessions.get(id)
    }

    pub fn wake(&self, id: &str) -> Result<Session> {
        self.sessions()?.get(id)?;
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sessions = self.sessions()?;
        let session = sessions.set_state_input(id, StateInput::Woke)?;
        self.start_locked(&session)?;
        sessions.get(id)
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
                Inbound::Event(event @ AgentEvent::Exited { code }) => {
                    self.cancel_pending(session_id)?;
                    sessions.append_event(session_id, event)?;
                    if !self.shutting_down.load(Ordering::Acquire)
                        && sessions.get(session_id)?.state != SessionState::Sleeping
                    {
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
                    sessions.append_event(session_id, event.clone())?;
                    sessions.set_state_input(session_id, StateInput::Agent(&event))?;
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

impl SessionRuntime for ChatRuntime {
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
            state.active = false;
        }
        self.stop_locked(session_id)
    }

    fn stop_then(&self, session_id: &str, change: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let agent = self.agent(session_id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.stop_locked(session_id)?;
        change()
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

    // S-SB-7, S-CH-10
    #[test]
    fn forget_only_discards_stopped_session_runtime_memory() {
        let dir = tempfile::tempdir().unwrap();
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
        let dir = tempfile::tempdir().unwrap();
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
        events::RecordingSink,
        model::{AddMode, AddProjectInput, CreateSessionInput},
    };

    struct FailingHandle {
        failed: bool,
        messages: Arc<Mutex<Vec<String>>>,
    }
    impl AgentHandle for FailingHandle {
        fn send(&mut self, text: &str, _: &[String]) -> Result<()> {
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

    // S-CH-6, S-LG-2: failed sends and steering must restore state and the first-message context.
    #[test]
    fn failed_send_restores_state_reports_error_and_keeps_prefix() {
        for steer in [false, true] {
            let data = tempfile::tempdir().unwrap();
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
                messages: messages.clone(),
            }));
            core.sessions
                .set_first_message_prefix(&session.id, "prior context".into());
            assert!(core.chat.send(&session.id, "first", vec![], steer).is_err());
            assert_ne!(
                core.sessions.get(&session.id).unwrap().state,
                SessionState::Working
            );
            assert!(core.sessions.open(&session.id).unwrap().iter().any(|i| matches!(&i.event, AgentEvent::Error { message } if message.contains("write failed"))));
            assert_eq!(
                core.chat.send(&session.id, "retry", vec![], false).unwrap(),
                SendOutcome::Sent
            );
            assert_eq!(messages.lock().unwrap()[1], "prior context\n\n---\n\nretry");
        }
    }
}
