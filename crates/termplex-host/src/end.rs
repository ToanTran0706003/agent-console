use crate::protocol::EndMode;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndAction {
    Interrupt,
    ShellExit,
    CloseInput,
    TerminateJob,
    Wait,
    Finished,
}

pub struct EndState {
    started: Instant,
    mode: EndMode,
    interrupted: bool,
    grace_sent: bool,
    force_issued: bool,
}

impl EndState {
    pub fn begin(now: Instant, mode: EndMode) -> Self {
        Self {
            started: now,
            mode,
            interrupted: false,
            grace_sent: false,
            force_issued: false,
        }
    }

    pub fn next(&mut self, now: Instant, root_exited: bool, job_empty: bool) -> EndAction {
        if root_exited && job_empty {
            return EndAction::Finished;
        }
        if !self.interrupted {
            self.interrupted = true;
            return EndAction::Interrupt;
        }
        let elapsed = now.saturating_duration_since(self.started);
        if self.force_issued {
            EndAction::Wait
        } else if elapsed >= Duration::from_secs(5) {
            self.force_issued = true;
            EndAction::TerminateJob
        } else if elapsed >= Duration::from_secs(3) && !self.grace_sent {
            self.grace_sent = true;
            match self.mode {
                EndMode::ShellExit => EndAction::ShellExit,
                EndMode::CloseInput => EndAction::CloseInput,
            }
        } else {
            EndAction::Wait
        }
    }

    pub(crate) fn force_issued(&self) -> bool {
        self.force_issued
    }
}
