use std::sync::{Arc, RwLock};

use crate::accounts::AccountService;
use crate::model::{Session, SessionMode};
use crate::Result;

use super::runtime::SessionRuntime;

pub struct RuntimeRouter {
    terminal: Arc<dyn SessionRuntime>,
    chat: RwLock<Arc<dyn SessionRuntime>>,
    accounts: Option<Arc<AccountService>>,
}

impl RuntimeRouter {
    pub fn new(terminal: Arc<dyn SessionRuntime>, chat: Arc<dyn SessionRuntime>) -> RuntimeRouter {
        Self {
            terminal,
            chat: RwLock::new(chat),
            accounts: None,
        }
    }

    pub(crate) fn with_accounts(mut self, accounts: Arc<AccountService>) -> Self {
        self.accounts = Some(accounts);
        self
    }

    /// Core wires chat after constructing the SessionService it consumes.
    pub(crate) fn set_chat(&self, chat: Arc<dyn SessionRuntime>) {
        *self.chat.write().unwrap() = chat;
    }

    fn chat(&self) -> Arc<dyn SessionRuntime> {
        self.chat.read().unwrap().clone()
    }
}

impl SessionRuntime for RuntimeRouter {
    fn has_pending(&self, id: &str) -> bool {
        self.chat().has_pending(id)
    }

    fn reconnect_plan(&self, id: &str) -> Option<crate::model::ReconnectPlan> {
        self.terminal.reconnect_plan(id)
    }
    fn supports_remote_terminal(&self) -> bool {
        self.terminal.supports_remote_terminal()
    }
    fn sleep_if(&self, session_id: &str, prepare: &mut dyn FnMut() -> Result<bool>) -> Result<()> {
        self.chat().sleep_if(session_id, prepare)
    }

    fn start(&self, session: &Session) -> Result<()> {
        match session.mode {
            SessionMode::Terminal => {
                let _launch = self.accounts.as_ref().map(|a| a.launch_guard());
                self.terminal.start(session)
            }
            SessionMode::Chat => self.chat().start(session),
        }
    }

    fn start_if(
        &self,
        s: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<bool> {
        match s.mode {
            SessionMode::Chat => self.chat().start_if(s, allow, permits),
            SessionMode::Terminal => {
                let _launch = self.accounts.as_ref().map(|a| a.launch_guard());
                self.terminal.start_if(s, allow, permits)
            }
        }
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        let terminal = self.terminal.stop(session_id);
        let chat = self.chat().stop(session_id);
        terminal.and(chat)
    }

    fn is_running(&self, session_id: &str) -> bool {
        let terminal = self.terminal.is_running(session_id);
        let chat = self.chat().is_running(session_id);
        terminal || chat
    }

    fn survives_app_exit(&self, id: &str) -> bool {
        self.terminal.survives_app_exit(id) && !self.chat().is_running(id)
    }

    fn with_delete_lock(
        &self,
        session_id: &str,
        change: &mut crate::sessions::runtime::DeleteOperation<'_>,
    ) -> Result<()> {
        self.terminal.with_delete_lock(session_id, &mut |terminal| {
            self.chat().with_delete_lock(session_id, &mut |chat| {
                change(&mut |stopped| {
                    terminal(stopped)?;
                    chat(stopped)
                })
            })
        })
    }

    fn forget(&self, session_id: &str) -> Result<()> {
        self.terminal.forget(session_id)?;
        self.chat().forget(session_id)
    }
}
