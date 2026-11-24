//! What an agent asks the user while it works: permission requests and questions (S-CH-11). Each ask waits in
//! `pending` with a token until it is answered, refused by its deadline timer, or cancelled when the agent stops.

use std::sync::{Arc, PoisonError};

use chrono::Utc;
use serde_json::Value;

use super::ChatRuntime;
use crate::agents::event::{AgentEvent, AskQuestion, PermissionDecision};
use crate::ids::new_id;
use crate::sessions::state::StateInput;
use crate::{CoreError, Result};

pub(super) struct PendingAsk {
    pub(super) token: String,
    /// The questions of a question (S-CH-11); `None` for a permission request.
    pub(super) questions: Option<Vec<AskQuestion>>,
    pub(super) choices: Vec<PermissionDecision>,
}

impl ChatRuntime {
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
    ) -> Result<(PendingAsk, Option<StateInput<'static>>)> {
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
        let ask = pending.remove(&key).expect("checked pending request");
        let remaining = pending
            .keys()
            .any(|(session_id, _)| session_id == id)
            .then_some(StateInput::InteractiveWait);
        Ok((ask, remaining))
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
            let (ask, remaining) = self.take_pending(id, request_id, token, true, |ask| {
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
            self.sessions()?.append_event_with_state(
                id,
                AgentEvent::QuestionResolved {
                    request_id: request_id.into(),
                    answers: kept,
                    auto,
                    app_closed: false,
                },
                remaining,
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
            let (_, remaining) = self.take_pending(id, request_id, token, false, |ask| {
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
            self.sessions()?.append_event_with_state(
                id,
                AgentEvent::PermissionResolved {
                    request_id: request_id.into(),
                    decision: decision.clone(),
                    auto,
                    app_closed: false,
                },
                remaining,
            )?;
        }
        let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
        handle
            .as_mut()
            .ok_or_else(|| CoreError::NotFound(format!("agent handle {id}")))?
            .answer_permission(request_id, &decision)
    }

    // Caller holds this session's state lock; never write to a stopped process.
    pub(super) fn cancel_pending(&self, id: &str) -> Result<()> {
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
                        app_closed: false,
                    }
                } else {
                    AgentEvent::PermissionResolved {
                        request_id,
                        decision: PermissionDecision::Deny {
                            reason: Some("stopped".into()),
                        },
                        auto: true,
                        app_closed: false,
                    }
                },
            )?;
        }
        Ok(())
    }

    fn persist_ask(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        questions: Option<Vec<AskQuestion>>,
        choices: Vec<PermissionDecision>,
        event: impl FnOnce(String, String) -> AgentEvent,
    ) -> Result<()> {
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
        self.sessions()?.append_event_after_commit(
            id,
            event(request_id.clone(), deadline.to_rfc3339()),
            None,
            || {
                self.pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        (id.into(), request_id.clone()),
                        PendingAsk {
                            token: token.clone(),
                            questions,
                            choices,
                        },
                    );
            },
        )?;
        self.arm(id, request_id, token, timer);
        Ok(())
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

    pub(super) fn permission_ask(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        tool: String,
        input: Value,
        choices: Vec<PermissionDecision>,
    ) -> Result<()> {
        self.persist_ask(
            id,
            request_id,
            None,
            choices.clone(),
            |request_id, deadline| AgentEvent::PermissionRequested {
                request_id,
                tool,
                input,
                reason: None,
                deadline,
                choices: (!choices.is_empty()).then_some(choices),
            },
        )
    }

    pub(super) fn question_ask(
        self: &Arc<Self>,
        id: &str,
        request_id: String,
        questions: Vec<AskQuestion>,
    ) -> Result<()> {
        self.persist_ask(
            id,
            request_id,
            Some(questions.clone()),
            vec![],
            |request_id, deadline| AgentEvent::QuestionAsked {
                request_id,
                questions,
                deadline,
            },
        )
    }
}
