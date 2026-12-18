use crate::controller::Controller;
use crate::end::EndAction;
use crate::protocol::{
    EndMode, ErrorKind, Frame, HostError, HostResult, Message, SignalKind, Spec,
};
use crate::terminals::TerminalOutput;
use std::sync::{Arc, Mutex};

pub trait TerminalBackend: Send + Sync {
    fn apply(&self, _request: Frame) -> HostResult<Message> {
        Err(HostError::new(ErrorKind::Invalid, "operation unavailable"))
    }

    fn spawn(
        &self,
        _spec: &Spec,
        _output: Arc<TerminalOutput>,
    ) -> HostResult<Arc<dyn TerminalProcess>> {
        Err(HostError::new(
            ErrorKind::Invalid,
            "terminal launch unavailable",
        ))
    }
}

pub trait TerminalProcess: Send + Sync {
    fn identity(&self) -> (u32, u64);
    fn write(&self, bytes: &[u8]) -> HostResult<u32>;
    fn resize(&self, cols: u16, rows: u16) -> HostResult<()>;
    fn signal(&self, kind: SignalKind, end_mode: EndMode) -> HostResult<()>;
    fn end_action(&self, action: EndAction, mode: EndMode) -> HostResult<()> {
        match action {
            EndAction::Interrupt => self.signal(SignalKind::Interrupt, mode),
            EndAction::ShellExit => self.write(b"exit\r").map(|_| ()),
            EndAction::TerminateJob => self.signal(SignalKind::End, mode),
            EndAction::CloseInput => Err(HostError::new(ErrorKind::Invalid, "cannot close input")),
            EndAction::Wait | EndAction::Finished => Ok(()),
        }
    }
    fn unjobbed(&self) -> bool {
        false
    }
    fn live_descendants(&self) -> bool {
        false
    }
}

pub fn dispatch_mutation(
    controller: &Mutex<Controller>,
    backend: &dyn TerminalBackend,
    connection: u64,
    request: Frame,
) -> Message {
    // Keep the check and effect under the same lock as takeover.
    let owner = controller.lock().unwrap();
    if request
        .header
        .epoch
        .is_none_or(|epoch| owner.authorize(connection, epoch).is_err())
    {
        return Message::Refused {
            reason: ErrorKind::Replaced,
        };
    }
    match backend.apply(request) {
        Ok(reply) => reply,
        Err(error) => Message::Failure { error },
    }
}
