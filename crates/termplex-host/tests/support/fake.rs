use std::sync::atomic::{AtomicUsize, Ordering};
use termplex_host::{
    backend::TerminalBackend,
    protocol::{Frame, HostResult, Message},
};

#[derive(Default)]
pub struct RecordingBackend(AtomicUsize);

impl RecordingBackend {
    pub fn effects(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl TerminalBackend for RecordingBackend {
    fn apply(&self, _request: Frame) -> HostResult<Message> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Message::Ok)
    }
}
