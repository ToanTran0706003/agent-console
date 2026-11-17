use std::sync::Arc;

use crate::model::{Session, SessionMode};
use crate::Result;

use super::runtime::SessionRuntime;

pub struct RuntimeRouter {
    terminal: Arc<dyn SessionRuntime>,
    chat: Arc<dyn SessionRuntime>,
}

impl RuntimeRouter {
    pub fn new(terminal: Arc<dyn SessionRuntime>, chat: Arc<dyn SessionRuntime>) -> RuntimeRouter {
        Self { terminal, chat }
    }
}

impl SessionRuntime for RuntimeRouter {
    fn start(&self, session: &Session) -> Result<()> {
        match session.mode {
            SessionMode::Terminal => self.terminal.start(session),
            SessionMode::Chat => self.chat.start(session),
        }
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        let terminal = self.terminal.stop(session_id);
        let chat = self.chat.stop(session_id);
        terminal.and(chat)
    }

    fn is_running(&self, session_id: &str) -> bool {
        let terminal = self.terminal.is_running(session_id);
        let chat = self.chat.is_running(session_id);
        terminal || chat
    }
}
