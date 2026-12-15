//! What an agent asks the user while it works: permission requests and questions (S-CH-11). Each ask waits in
//! `pending` with a token until it is answered, refused by its deadline timer, or cancelled when the agent stops.

use std::sync::{Arc, PoisonError};

use chrono::Utc;
use serde_json::Value;

use super::ChatRuntime;
use crate::agents::event::{AgentEvent, AskQuestion, PermissionDecision};
use crate::ids::new_id;
use crate::sessions::delivery::{self, Response};
use crate::sessions::state::StateInput;
use crate::{CoreError, Result};

#[derive(Clone)]
pub(super) struct PendingAsk {
    pub(super) seq: i64,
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

    pub(crate) fn live_ask(&self, id: &str, request: &str, run: &str, token: Option<&str>) -> bool {
        let agent = self.agent(id);
        let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.active
            && state.generation == run
            && self
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&(id.into(), request.into()))
                .is_some_and(|a| Some(a.token.as_str()) == token)
    }

    pub(in crate::sessions) fn retry_answer(
        &self,
        id: &str,
        request: &str,
        token: &str,
        response: Response,
        parent: &str,
    ) -> Result<()> {
        self.deliver_answer(id, request, response, false, Some(token), Some(parent))
    }

    fn resolve_question(
        &self,
        id: &str,
        request: &str,
        answers: Option<Vec<Vec<String>>>,
        auto: bool,
        token: Option<&str>,
    ) -> Result<()> {
        self.deliver_answer(id, request, Response::Question(answers), auto, token, None)
    }

    fn resolve(
        &self,
        id: &str,
        request: &str,
        decision: PermissionDecision,
        auto: bool,
        token: Option<&str>,
    ) -> Result<()> {
        self.deliver_answer(
            id,
            request,
            Response::Permission(decision),
            auto,
            token,
            None,
        )
    }

    fn deliver_answer(
        &self,
        id: &str,
        request_id: &str,
        response: Response,
        auto: bool,
        token: Option<&str>,
        parent: Option<&str>,
    ) -> Result<()> {
        let agent = self.agent(id);
        let _operation = agent
            .operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let key = (id.to_owned(), request_id.to_owned());
        let sessions = self.sessions()?;
        let runtime = self.weak_self.upgrade().ok_or_else(delivery::conflict)?;
        let attempt = new_id();
        let (ask, kept, secret) = {
            let state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let ask = self
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key)
                .filter(|a| token.is_none_or(|t| t == a.token))
                .cloned()
                .ok_or_else(|| CoreError::Invalid("This request was already answered".into()))?;
            let mut secret = false;
            let kept = match (&response, &ask.questions) {
                (Response::Permission(decision), None) => {
                    if !matches!(
                        decision,
                        PermissionDecision::Allow | PermissionDecision::Deny { .. }
                    ) && !ask.choices.contains(decision)
                    {
                        return Err(CoreError::Invalid(
                            "This permission decision was not offered".into(),
                        ));
                    }
                    Response::Permission(decision.clone())
                }
                (Response::Question(answers), Some(questions)) => {
                    if answers.as_ref().is_some_and(|given| {
                        given.len() != questions.len()
                            || given
                                .iter()
                                .any(|a| a.is_empty() || a.iter().any(|s| s.trim().is_empty()))
                    }) {
                        return Err(CoreError::Invalid("every question needs an answer".into()));
                    }
                    Response::Question(answers.as_ref().map(|given| {
                        questions
                            .iter()
                            .zip(given)
                            .map(|(q, a)| {
                                if q.secret {
                                    secret = true;
                                    vec!["••••••".to_string()]
                                } else {
                                    a.clone()
                                }
                            })
                            .collect()
                    }))
                }
                _ => {
                    return Err(CoreError::Invalid(
                        "This request was already answered".into(),
                    ))
                }
            };
            let payload = serde_json::to_string(&kept).map_err(|_| delivery::conflict())?;
            let mut conn = sessions.db.conn();
            let tx = conn.transaction()?;
            delivery::Origin {
                direct: false,
                client: None,
                parent,
            }
            .claim(&tx, id)?;
            tx.execute("INSERT INTO delivery(id,session_id,seq,run_token,request_id,ask_token,state,response,secret,parent_id)
                VALUES (?1,?2,?3,?4,?5,?6,'attempted',?7,?8,?9)",rusqlite::params![attempt,id,ask.seq,state.generation,request_id,ask.token,payload,secret,parent])?;
            tx.commit()?;
            *agent
                .answering
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(Default::default());
            (ask, kept, secret)
        };
        let result = {
            let mut handle = agent.handle.lock().unwrap_or_else(PoisonError::into_inner);
            match (handle.as_mut(), &response) {
                (Some(h), Response::Permission(decision)) => {
                    h.answer_permission(request_id, decision)
                }
                (Some(h), Response::Question(answers)) => {
                    h.answer_question(request_id, answers.as_deref())
                }
                (None, _) => Err(CoreError::Process(crate::agents::UNSENT.into())),
            }
        };
        let saved = (|| {
            if let Err(error) = &result {
                sessions.settle_delivery(
                    id,
                    &attempt,
                    &result,
                    crate::agents::is_unsent(error) || matches!(error, CoreError::NotFound(_)),
                )?;
                if secret {
                    return Err(CoreError::Process("Answer this question again".into()));
                }
                return result;
            }
            let _state = agent.state.lock().unwrap_or_else(PoisonError::into_inner);
            let remaining = {
                let pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
                if pending.get(&key).is_none_or(|a| a.token != ask.token) {
                    return delivery::confirm(&sessions.db.conn(), &attempt);
                }
                pending
                    .keys()
                    .any(|k| k.0 == id && k != &key)
                    .then_some(StateInput::InteractiveWait)
            };
            let event = match kept {
                Response::Permission(decision) => AgentEvent::PermissionResolved {
                    request_id: request_id.into(),
                    decision,
                    auto,
                    app_closed: false,
                },
                Response::Question(answers) => AgentEvent::QuestionResolved {
                    request_id: request_id.into(),
                    answers,
                    auto,
                    app_closed: false,
                },
            };
            sessions.append_event_after_commit(
                id,
                event,
                remaining,
                |tx, _| delivery::confirm(tx, &attempt),
                |_| {
                    self.pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&key);
                },
            )?;
            Ok(())
        })();
        runtime.flush_answer_output(&agent, id);
        sessions.delivery_changed(id);
        saved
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
        if !requests.is_empty() {
            sessions.delivery_changed(id);
        }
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
            |_, _| Ok(()),
            |seq| {
                self.pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        (id.into(), request_id.clone()),
                        PendingAsk {
                            seq,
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
