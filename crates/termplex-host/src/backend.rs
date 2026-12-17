use crate::controller::Controller;
use crate::protocol::{ErrorKind, Frame, HostResult, Message};
use std::sync::Mutex;

pub trait TerminalBackend: Send + Sync {
    fn apply(&self, request: Frame) -> HostResult<Message>;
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
