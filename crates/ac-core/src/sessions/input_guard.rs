use super::terminal::ActivityTracker;
use crate::model::SessionState;
use crate::{error::ErrorCode, CoreError, Result};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub(crate) struct GuardState {
    pub state: SessionState,
    pub run_token: String,
    pub reported_run_token: String,
    pub output_seq: u64,
    pub classified_seq: u64,
    pub pending_permission: bool,
    pub pending_question: bool,
}

pub(crate) fn refused() -> CoreError {
    CoreError::coded(ErrorCode::InputRefusedPrompt, "terminal input refused")
}

impl GuardState {
    pub fn new() -> Self {
        Self {
            state: SessionState::Starting,
            run_token: crate::ids::new_id(),
            reported_run_token: String::new(),
            output_seq: 0,
            classified_seq: 0,
            pending_permission: false,
            pending_question: false,
        }
    }

    pub fn invalidate(&mut self) {
        self.reported_run_token.clear();
        self.classified_seq = 0;
        self.state = SessionState::Working;
    }

    pub fn classify_idle(&mut self) {
        self.state = SessionState::WaitingInput;
        self.reported_run_token.clone_from(&self.run_token);
        self.classified_seq = self.output_seq;
    }
}

pub(crate) fn check_no_prompt(state: &GuardState, expect_seq: u64) -> Result<()> {
    if state.state == SessionState::WaitingInput
        && !state.run_token.is_empty()
        && state.run_token == state.reported_run_token
        && state.output_seq == state.classified_seq
        && state.classified_seq == expect_seq
        && !state.pending_permission
        && !state.pending_question
    {
        Ok(())
    } else {
        Err(refused())
    }
}

// The tracker map is also the guard map. Removing a tracker revokes all jobs for its run.
pub(crate) type Trackers = Arc<Mutex<HashMap<String, ActivityTracker>>>;

#[derive(Clone)]
pub(crate) struct Delivery {
    trackers: Trackers,
    pub id: String,
    run_token: String,
    expect_seq: u64,
    #[cfg(test)]
    pub lost_outcomes: Arc<std::sync::atomic::AtomicUsize>,
}

impl Delivery {
    pub fn capture(trackers: &Trackers, id: &str, state: &GuardState) -> Self {
        Self {
            trackers: trackers.clone(),
            id: id.into(),
            run_token: state.run_token.clone(),
            expect_seq: state.classified_seq,
            #[cfg(test)]
            lost_outcomes: Arc::default(),
        }
    }

    pub fn check(&self, consume: bool) -> Result<()> {
        let mut trackers = self.trackers.lock().map_err(|_| refused())?;
        let tracker = trackers.get_mut(&self.id).ok_or_else(refused)?;
        if !tracker.is_hosted() || tracker.guard.run_token != self.run_token {
            return Err(refused());
        }
        check_no_prompt(&tracker.guard, self.expect_seq)?;
        if consume {
            tracker.guard.invalidate();
        }
        Ok(())
    }

    pub fn expect_seq(&self) -> u64 {
        self.expect_seq
    }

    pub fn lost_reply(&self, outcome: &Result<()>) {
        #[cfg(test)]
        self.lost_outcomes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        tracing::warn!(outcome = ?outcome.as_ref().err().map(CoreError::code), "terminal input reply receiver dropped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionState::*;

    #[test]
    fn m33_guard_allow_list() {
        let ready = GuardState {
            state: WaitingInput,
            run_token: "run-1".into(),
            reported_run_token: "run-1".into(),
            output_seq: 42,
            classified_seq: 42,
            pending_permission: false,
            pending_question: false,
        };
        let map = Trackers::default();
        let delivery = Delivery::capture(&map, "s", &ready);
        assert!(delivery.check(false).is_err());
        let mut tracker = ActivityTracker::new(std::time::Duration::ZERO);
        tracker.guard = ready.clone();
        tracker.hosted = Some(true);
        map.lock().unwrap().insert("s".into(), tracker);
        assert!(delivery.check(false).is_ok());
        assert!(check_no_prompt(&ready, 42).is_ok());
        assert!(check_no_prompt(&ready, 41).is_err());
        for state in [
            Starting,
            Working,
            NeedsPermission,
            Error,
            Done,
            Sleeping,
            Exited,
            Disconnected,
        ] {
            assert!(check_no_prompt(
                &GuardState {
                    state,
                    ..ready.clone()
                },
                42
            )
            .is_err());
        }
        for blocked in [
            GuardState {
                reported_run_token: "old".into(),
                ..ready.clone()
            },
            GuardState {
                output_seq: 43,
                ..ready.clone()
            },
            GuardState {
                pending_permission: true,
                ..ready.clone()
            },
            GuardState {
                pending_question: true,
                ..ready.clone()
            },
        ] {
            assert!(check_no_prompt(&blocked, 42).is_err());
        }
    }
}
