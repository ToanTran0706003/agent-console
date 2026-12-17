use crate::model::{Host, Session, SessionState};
use crate::Result;

use super::state::StateInput;

pub struct RemoteTerminalContext {
    pub host: Host,
    pub repo: String,
}

pub trait RuntimeReporter: Send + Sync {
    fn remote_missing(
        &self,
        id: &str,
        _host: &Host,
        _boot: &crate::hosts::boot::BootId,
        _stopped: bool,
    ) -> Result<()> {
        self.remote_ended(id, SessionState::Exited);
        Ok(())
    }
    fn reconnect_changed(&self, _id: &str) {}
    fn remote_is_lost(&self, _id: &str) -> Result<bool> {
        Ok(false)
    }
    fn detect_remote_loss(&self, _host: &Host) -> Result<()> {
        Ok(())
    }
    fn record_remote_boot(
        &self,
        _id: &str,
        _host: &Host,
        _health: Option<&crate::hosts::health::HostHealth>,
    ) -> Result<()> {
        Ok(())
    }
    fn record_retry_boot(
        &self,
        id: &str,
        host: &Host,
        health: Option<&crate::hosts::health::HostHealth>,
    ) -> Result<()> {
        self.record_remote_boot(id, host, health)
    }
    fn terminal_host_operation(&self, _id: &str) -> Result<std::sync::Arc<std::sync::Mutex<()>>> {
        Err(crate::CoreError::Invalid(
            "Remote terminal operation refused".into(),
        ))
    }
    fn terminal_host(&self, _id: &str) -> Result<Host> {
        Err(crate::CoreError::Invalid(
            "Remote terminal operation refused".into(),
        ))
    }
    fn remote_ended(&self, id: &str, state: SessionState) {
        self.report(id, StateInput::RemoteEnded(state));
    }
    fn terminal_session(&self, _id: &str) -> Result<Option<Session>> {
        Ok(None)
    }
    fn remote_terminal(&self, _session: &Session) -> Result<Option<RemoteTerminalContext>> {
        Ok(None)
    }
    /// Records a launch on `account` (`None`: System default) as the session's last (S-AC-16).
    fn bind_account(
        &self,
        _session_id: &str,
        _account: Option<&crate::model::Account>,
    ) -> Result<()> {
        Ok(())
    }
    /// Records the conversation a local Claude terminal starts under the id Termplex chose (S-AC-16).
    fn set_agent_ref(&self, _session_id: &str, _agent_ref: &str) -> Result<()> {
        Ok(())
    }
    fn agent_ref(&self, _session_id: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn report(&self, session_id: &str, input: StateInput<'_>);
    fn report_restore_start(&self, session_id: &str) -> bool {
        self.report(session_id, StateInput::Spawned);
        false
    }
    fn bell(&self, session_id: &str);
    /// The terminal rang its bell: a BEL that is not the end of a window title. `bell` is told of both; this one is
    /// what a toast is for (`notifications.5`). Nothing by default.
    fn ring(&self, _session_id: &str) {}
    fn exited(&self, session_id: &str, code: Option<i32>);
}

/// Called under both operation locks. Pass true to verify an already stopped job without stopping it again.
pub type DeleteOperation<'a> = dyn FnMut(&mut dyn FnMut(bool) -> Result<()>) -> Result<()> + 'a;

/// Process lifecycle seam; session persistence and worktrees belong to `SessionService`.
pub trait SessionRuntime: Send + Sync {
    /// Whether this session has an open chat permission request or question.
    fn has_pending(&self, _id: &str) -> bool {
        false
    }
    fn reconnect_plan(&self, _id: &str) -> Option<crate::model::ReconnectPlan> {
        None
    }
    fn supports_remote_terminal(&self) -> bool {
        false
    }
    fn start(&self, session: &Session) -> Result<()>;
    /// The caller holds the maintenance permits of the start (S-UB-8) until it returns.
    fn start_if(
        &self,
        s: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        _permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<bool> {
        if allow()? {
            self.start(s)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn stop(&self, session_id: &str) -> Result<()>;
    /// Lifecycle checks again immediately before sleep. Stateful runtimes serialize this with sends.
    fn sleep_if(&self, session_id: &str, prepare: &mut dyn FnMut() -> Result<bool>) -> Result<()> {
        if prepare()? {
            self.stop(session_id)?;
        }
        Ok(())
    }
    fn with_delete_lock(
        &self,
        session_id: &str,
        change: &mut crate::sessions::runtime::DeleteOperation<'_>,
    ) -> Result<()> {
        change(&mut |stopped| {
            if stopped {
                Ok(())
            } else {
                self.stop(session_id)
            }
        })
    }
    fn forget(&self, _session_id: &str) -> Result<()> {
        Ok(())
    }
    fn is_running(&self, session_id: &str) -> bool;

    fn survives_app_exit(&self, _id: &str) -> bool {
        false
    }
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
