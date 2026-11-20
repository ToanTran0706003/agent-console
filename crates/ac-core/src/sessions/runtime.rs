use crate::model::Session;
use crate::Result;

use super::state::StateInput;

pub trait RuntimeReporter: Send + Sync {
    fn bind_account(&self, _session_id: &str, _account_id: Option<&str>) -> Result<()> {
        Ok(())
    }
    fn agent_ref(&self, _session_id: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn report(&self, session_id: &str, input: StateInput<'_>);
    fn bell(&self, session_id: &str);
    /// The terminal rang its bell: a BEL that is not the end of a window title. `bell` is told of both; this one is
    /// what a toast is for (`notifications.5`). Nothing by default.
    fn ring(&self, _session_id: &str) {}
    fn exited(&self, session_id: &str, code: Option<i32>);
}

/// Process lifecycle seam; session persistence and worktrees belong to `SessionService`.
pub trait SessionRuntime: Send + Sync {
    fn supports_remote_terminal(&self) -> bool {
        false
    }
    fn start(&self, session: &Session) -> Result<()>;
    fn stop(&self, session_id: &str) -> Result<()>;
    /// Lifecycle checks again immediately before sleep. Stateful runtimes serialize this with sends.
    fn sleep_if(&self, session_id: &str, prepare: &mut dyn FnMut() -> Result<bool>) -> Result<()> {
        if prepare()? {
            self.stop(session_id)?;
        }
        Ok(())
    }
    fn stop_then(&self, session_id: &str, change: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        self.stop(session_id)?;
        change()
    }
    fn forget(&self, _session_id: &str) -> Result<()> {
        Ok(())
    }
    fn is_running(&self, session_id: &str) -> bool;
}

pub struct NoopRuntime;

impl SessionRuntime for NoopRuntime {
    fn start(&self, _session: &Session) -> Result<()> {
        Ok(())
    }

    fn stop(&self, _session_id: &str) -> Result<()> {
        Ok(())
    }

    fn is_running(&self, _session_id: &str) -> bool {
        false
    }
}
