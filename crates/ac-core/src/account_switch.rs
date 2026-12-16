//! DC-68. Approval belongs to one snapshot. No operation lock is acquired while launches are paused.
use super::*;
use events::{CoreEvent, SwitchAsk, SwitchAskSession, SwitchReview};
use model::{Account, AgentKind, Provider, SessionState};

pub(super) enum PendingSwitch {
    Review(SwitchReview, Vec<Run>),
    Resume(SwitchReview),
}

pub(super) enum Run {
    Chat(String),
    Terminal(Arc<()>),
}

fn changed() -> CoreError {
    CoreError::Conflict("Account or session changed. Review the switch again.".into())
}

impl Core {
    fn switch_target(&self, provider: Provider, id: Option<&str>) -> Result<Option<Account>> {
        let Some(id) = id else { return Ok(None) };
        self.accounts.check_available(id)?;
        let account = self.accounts.get(id)?;
        if account.provider != provider {
            return Err(CoreError::coded(
                error::ErrorCode::AccountProviderMismatch,
                "the account belongs to another provider",
            ));
        }
        if accounts::ensure_signed_in(&account, &self.settings.get()?).is_err() {
            return Err(CoreError::coded(
                error::ErrorCode::AccountSignedOut,
                "Sign in to this account again before selecting it.",
            ));
        }
        Ok(Some(account))
    }

    fn switch_runs(&self, provider: Provider, target: Option<&str>) -> Result<Vec<(Session, Run)>> {
        let mut runs = Vec::new();
        let agent = match provider {
            Provider::Claude => AgentKind::Claude,
            Provider::Codex => AgentKind::Codex,
        };
        for session in self.sessions.list()? {
            if session.host_id != "local"
                || session.agent != agent
                || session.account_id.as_deref() == target
            {
                continue;
            }
            let run = match session.mode {
                SessionMode::Chat => self.chat.switch_generation(&session.id).map(Run::Chat),
                SessionMode::Terminal => {
                    let run = self.terminal.switch_generation(&session.id);
                    if self.pty.is_alive(&session.id) != run.is_some() {
                        return Err(changed());
                    }
                    run.map(Run::Terminal)
                }
            };
            if let Some(run) = run {
                if session.team.is_some() {
                    return Err(CoreError::Conflict(
                        "Stop the affected team before switching accounts.".into(),
                    ));
                }
                runs.push((session, run));
            }
        }
        runs.sort_by(|a, b| a.0.id.cmp(&b.0.id));
        Ok(runs)
    }

    /// The legacy folder-only command cannot approve a switch to a login that does not exist yet.
    pub fn add_isolated_account(&self, provider: Provider, label: &str) -> Result<Vec<Account>> {
        let _pending = self
            .switch_ask
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let _gate = self.accounts.pause_launches();
        if provider == Provider::Codex
            && self.sessions.list()?.iter().any(|s| {
                s.host_id == "local"
                    && s.agent == AgentKind::Codex
                    && (self.chat.is_running(&s.id)
                        || self.pty.is_alive(&s.id)
                        || self.terminal.switch_generation(&s.id).is_some())
            })
        {
            return Err(CoreError::Conflict(
                "Sign in before switching a running Codex session.".into(),
            ));
        }
        self.accounts
            .add_isolated(provider, label, &self.data_dir.join("accounts"))?;
        self.accounts.list()
    }

    pub fn select_account(&self, provider: Provider, id: Option<&str>) -> Result<Vec<Account>> {
        let target = self.switch_target(provider, id)?;
        let mut pending = self
            .switch_ask
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let gate = self.accounts.pause_launches();
        if let Some(id) = id {
            self.accounts.check_available(id)?;
        }
        let previous_id = self.accounts.current(provider)?.map(|a| a.id);
        *pending = None;
        if previous_id.as_deref() == id {
            return self.accounts.select(provider, id);
        }
        let affected = self.switch_runs(provider, id)?;
        if affected.is_empty() {
            return self.accounts.select(provider, id);
        }
        let (sessions, runs) = affected
            .into_iter()
            .map(|(s, run)| {
                (
                    SwitchAskSession {
                        session_id: s.id,
                        title: s.title,
                        resumes: false,
                    },
                    run,
                )
            })
            .unzip();
        let review = SwitchReview {
            provider,
            previous_id,
            target_id: id.map(str::to_owned),
            review: SwitchAsk {
                id: ids::new_id(),
                account_label: target.map(|a| a.label),
                sessions,
            },
        };
        *pending = Some(PendingSwitch::Review(review.clone(), runs));
        let accounts = self.accounts.list()?;
        drop(gate);
        drop(pending);
        self.sink.emit(CoreEvent::AccountSwitchReview(review));
        Ok(accounts)
    }

    /// Confirm stops the reviewed generations only. A competing launch invalidates the final check.
    pub fn account_switch_confirm(&self, id: &str, approve: bool) -> Result<Option<SwitchAsk>> {
        let mut pending = self
            .switch_ask
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !matches!(&*pending, Some(PendingSwitch::Review(r,_)) if r.review.id == id) {
            return Err(CoreError::NotFound("account switch review".into()));
        }
        let Some(PendingSwitch::Review(mut r, runs)) = pending.take() else {
            unreachable!()
        };
        if !approve {
            return Ok(None);
        }
        let target = self.switch_target(r.provider, r.target_id.as_deref())?;
        let current = || self.accounts.current(r.provider).map(|a| a.map(|a| a.id));
        let affected = {
            let _gate = self.accounts.pause_launches();
            if current()? != r.previous_id {
                return Err(changed());
            }
            self.switch_runs(r.provider, r.target_id.as_deref())?
        };
        if affected.len() != runs.len() {
            return Err(changed());
        }
        for ((s, run), (listed, old)) in affected.iter().zip(r.review.sessions.iter().zip(&runs)) {
            let same = match (run, old) {
                (Run::Chat(a), Run::Chat(b)) => a == b,
                (Run::Terminal(a), Run::Terminal(b)) => Arc::ptr_eq(a, b),
                _ => false,
            };
            if !same || s.id != listed.session_id || s.account_id != r.previous_id {
                return Err(changed());
            }
        }
        for (s, run) in &affected {
            match run {
                Run::Chat(generation) => self.chat.stop_for_switch(&s.id, generation)?,
                Run::Terminal(token) => {
                    if s.agent == AgentKind::Codex && !self.save_codex_thread(s, false)? {
                        return Err(changed());
                    }
                    self.terminal.stop_for_switch(&s.id, token)?;
                }
            }
        }
        let _gate = self.accounts.pause_launches();
        if current()? != r.previous_id
            || !self
                .switch_runs(r.provider, r.target_id.as_deref())?
                .is_empty()
        {
            return Err(changed());
        }
        let mut refs = std::collections::HashMap::new();
        for s in self.sessions.list()? {
            if let Some(reference) = self.sessions.agent_ref(&s.id)? {
                *refs.entry(reference).or_insert(0usize) += 1;
            }
        }
        let folder = self.launch_folder(&self.settings.get()?, r.provider, target.as_ref());
        let shared = account_history::launch_shares(
            &self.accounts,
            r.previous_id.as_deref(),
            target.as_ref(),
        );
        for listed in &mut r.review.sessions {
            let s = self.sessions.get(&listed.session_id)?;
            if s.account_id != r.previous_id || s.state != SessionState::Sleeping {
                return Err(changed());
            }
            listed.resumes = shared
                && self.sessions.agent_ref(&s.id)?.is_some_and(|reference| {
                    refs.get(&reference) == Some(&1)
                        && !reference.is_empty()
                        && (s.mode != SessionMode::Terminal
                            || s.agent != AgentKind::Claude
                            || folder.as_ref().is_some_and(|f| {
                                account_history::claude_transcript_exists(f, &reference)
                            }))
                });
        }
        self.switch_target(r.provider, r.target_id.as_deref())?;
        self.accounts.select(r.provider, r.target_id.as_deref())?;
        r.review.id = ids::new_id();
        let offer = r.review.clone();
        *pending = Some(PendingSwitch::Resume(r));
        Ok(Some(offer))
    }

    pub fn account_switch_answer(
        &self,
        ask_id: &str,
        restart: Vec<String>,
        _always_restart: bool,
    ) -> Result<()> {
        let mut pending = self
            .switch_ask
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !matches!(&*pending, Some(PendingSwitch::Resume(r)) if r.review.id == ask_id) {
            return Err(CoreError::NotFound("account switch offer".into()));
        }
        let Some(PendingSwitch::Resume(r)) = pending.take() else {
            unreachable!()
        };
        if self.accounts.current(r.provider)?.map(|a| a.id) != r.target_id {
            return Err(changed());
        }
        let mut first = None;
        for listed in r.review.sessions {
            if !restart.contains(&listed.session_id) {
                continue;
            }
            let result = (|| {
                let s = self.sessions.get(&listed.session_id)?;
                if s.state != SessionState::Sleeping
                    || s.account_id != r.previous_id
                    || !matches!(
                        (s.agent, r.provider),
                        (AgentKind::Claude, Provider::Claude) | (AgentKind::Codex, Provider::Codex)
                    )
                    || s.host_id != "local"
                    || s.team.is_some()
                {
                    return Err(changed());
                }
                if !listed.resumes {
                    self.db.conn().execute(
                        "UPDATE sessions SET agent_ref = NULL WHERE id = ?1",
                        [&s.id],
                    )?;
                }
                self.wake_session(&s.id).map(|_| ())
            })();
            if let Err(error) = result {
                first.get_or_insert(error);
            }
        }
        first.map_or(Ok(()), Err)
    }
}
