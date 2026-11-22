//! Pure maintenance decisions. The runner owns I/O and applies the returned effects.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaitMode {
    AfterTurns { max_wait_min: u32 },
    Now { confirmed_cut: u32 },
}

impl Default for WaitMode {
    fn default() -> Self {
        Self::AfterTurns { max_wait_min: 30 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Waiting,
    Sending,
    Following,
    Back,
    NotRebooted,
    NotBack,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Maintenance {
    pub host_id: String,
    pub phase: Phase,
    pub mode: WaitMode,
    pub working: Vec<String>,
    pub waited_s: u32,
    pub since_send_s: Option<u32>,
    pub error: Option<String>,
    started_at: Instant,
    quiet_since: Option<Instant>,
    sent_at: Option<Instant>,
    asked_again: bool,
}

impl Maintenance {
    pub fn new(host_id: String, mode: WaitMode, mut working: Vec<String>, now: Instant) -> Self {
        working.sort();
        working.dedup();
        Self {
            host_id,
            phase: Phase::Waiting,
            mode,
            quiet_since: working.is_empty().then_some(now),
            working,
            waited_s: 0,
            since_send_s: None,
            error: None,
            started_at: now,
            sent_at: None,
            asked_again: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum MaintInput {
    Start,
    /// A complete, fresh host snapshot before Start/Tick: include Starting
    /// agents in working, and frozen turns in frozen. IDs are counted once.
    Observe {
        working: Vec<String>,
        frozen: Vec<String>,
    },
    Tick,
    Cancel,
    Sent,
    Back,
    NotRebooted,
    NotBack,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaintEffect {
    Hold,
    Release,
    Send,
    AskAgain,
}

fn holds() -> &'static std::sync::Mutex<std::collections::HashMap<String, usize>> {
    static HOLDS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, usize>>> =
        std::sync::OnceLock::new();
    HOLDS.get_or_init(Default::default)
}

/// The runner keeps one guard through Waiting, Sending and Following. Release
/// effects drop that guard; the pure machine never mutates the registry.
pub struct HoldGuard {
    host_id: String,
}
impl Drop for HoldGuard {
    fn drop(&mut self) {
        let mut holds = holds()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(count) = holds.get_mut(&self.host_id) {
            *count -= 1;
            if *count == 0 {
                holds.remove(&self.host_id);
            }
        }
    }
}
pub fn hold_for_op(host_id: &str) -> HoldGuard {
    *holds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(host_id.into())
        .or_default() += 1;
    HoldGuard {
        host_id: host_id.into(),
    }
}
pub fn held(host_id: &str) -> bool {
    holds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains_key(host_id)
}
pub fn check(host_id: &str) -> crate::Result<()> {
    if held(host_id) {
        Err(crate::CoreError::Conflict("host_maintenance".into()))
    } else {
        Ok(())
    }
}

pub fn step(m: &Maintenance, input: MaintInput, now: Instant) -> (Maintenance, Vec<MaintEffect>) {
    if !matches!(m.phase, Phase::Waiting | Phase::Sending | Phase::Following) {
        return (m.clone(), vec![]);
    }
    let mut next = m.clone();
    let mut effects = vec![];
    match input {
        MaintInput::Cancel => {
            next.phase = Phase::Cancelled;
            effects.push(MaintEffect::Release);
        }
        MaintInput::Failed(error) => {
            next.phase = Phase::Failed;
            next.error = Some(error);
            effects.push(MaintEffect::Release);
        }
        MaintInput::Sent if m.phase == Phase::Sending => {
            next.phase = Phase::Following;
            next.sent_at = Some(now);
            next.since_send_s = Some(0);
        }
        MaintInput::Back | MaintInput::NotRebooted | MaintInput::NotBack
            if m.phase == Phase::Following =>
        {
            next.phase = match input {
                MaintInput::Back => Phase::Back,
                MaintInput::NotRebooted => Phase::NotRebooted,
                _ => Phase::NotBack,
            };
            effects.push(MaintEffect::Release);
        }
        MaintInput::Observe { working, frozen } if m.phase == Phase::Waiting => {
            next.working = working.into_iter().chain(frozen).collect();
            next.working.sort();
            next.working.dedup();
            if next.working.is_empty() {
                next.quiet_since.get_or_insert(now);
            } else {
                next.quiet_since = None;
            }
        }
        MaintInput::Start if m.phase == Phase::Waiting => match m.mode {
            WaitMode::Now { confirmed_cut } => {
                if confirmed_cut != m.working.len() as u32 {
                    return (m.clone(), vec![]);
                }
                next.phase = Phase::Sending;
                effects.extend([MaintEffect::Hold, MaintEffect::Send]);
            }
            WaitMode::AfterTurns { max_wait_min } => {
                if !(1..=240).contains(&max_wait_min) {
                    return (m.clone(), vec![]);
                }
                next.started_at = now;
                next.waited_s = 0;
                next.asked_again = false;
                next.quiet_since = next.working.is_empty().then_some(now);
                effects.push(MaintEffect::Hold);
            }
        },
        MaintInput::Tick if m.phase == Phase::Waiting => {
            next.waited_s = now
                .saturating_duration_since(m.started_at)
                .as_secs()
                .min(u32::MAX as u64) as u32;
            if let WaitMode::AfterTurns { max_wait_min } = m.mode {
                if !(1..=240).contains(&max_wait_min) || m.asked_again {
                    return (m.clone(), vec![]);
                }
                if next.waited_s >= max_wait_min * 60 {
                    next.asked_again = true;
                    effects.push(MaintEffect::AskAgain);
                } else if m.working.is_empty()
                    && m.quiet_since.is_some_and(|since| {
                        now.saturating_duration_since(since) >= Duration::from_secs(15)
                    })
                {
                    next.phase = Phase::Sending;
                    effects.push(MaintEffect::Send);
                }
            }
        }
        MaintInput::Tick if m.phase == Phase::Following => {
            next.since_send_s = m.sent_at.map(|sent| {
                now.saturating_duration_since(sent)
                    .as_secs()
                    .min(u32::MAX as u64) as u32
            });
        }
        _ => {}
    }
    (next, effects)
}

// S-UB-8
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        events::RecordingSink,
        model::{AddMode, AddProjectInput, CreateSessionInput},
        sessions::runtime::NoopRuntime,
        Core,
    };
    use std::sync::Arc;
    fn rig(
        alias: &str,
    ) -> (
        tempfile::TempDir,
        Core,
        crate::model::Session,
        crate::model::Host,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime))
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let mut session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                ..Default::default()
            })
            .unwrap();
        let host = core.hosts.add_ssh(alias).unwrap();
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1,lost_reason='host_rebooted' WHERE id=?2",
                [&host.id, &session.id],
            )
            .unwrap();
        session.host_id = host.id.clone();
        (dir, core, session, host)
    }
    #[test]
    fn holds_block_create_quick_restore_worker() {
        let (_dir, core, s, host) = rig("maintenance-create");
        let _hold = hold_for_op(&host.id);
        let input = CreateSessionInput {
            project_id: s.project_id.clone(),
            host_id: Some(host.id.clone()),
            ..Default::default()
        };
        assert!(
            matches!(core.sessions.create(input.clone()), Err(crate::CoreError::Conflict(ref k)) if k=="host_maintenance")
        );
        assert!(
            matches!(core.sessions.create_worker(input,&s.id,crate::model::PermissionMode::Ask), Err(crate::CoreError::Conflict(ref k)) if k=="host_maintenance")
        );
        assert!(
            matches!(core.terminal.host_quick_terminal(&host,80,24,Box::new(|_|{})),Err(crate::CoreError::Conflict(ref k)) if k=="host_maintenance")
        );
        assert_eq!(
            core.recovery().restore(vec![s.id], false)[0].outcome,
            crate::recovery::RestoreOutcome::Failed {
                reason: "host_maintenance".into()
            }
        );
    }
    #[test]
    fn terminal_input_refused_while_waiting() {
        let (_dir, core, s, host) = rig("maintenance-input");
        let _hold = hold_for_op(&host.id);
        assert!(
            matches!(core.terminal.write(&s,"secret input"),Err(crate::CoreError::Conflict(ref k)) if k=="host_maintenance")
        );
    }
    #[test]
    fn cancel_releases_everything_as_before() {
        let (_dir, core, s, host) = rig("maintenance-cancel");
        let before = core.sessions.get(&s.id).unwrap();
        let h = hold_for_op(&host.id);
        let nested = hold_for_op(&host.id);
        assert!(held(&host.id));
        drop(nested);
        assert!(held(&host.id));
        let t = Instant::now();
        let m = Maintenance::new(host.id.clone(), WaitMode::default(), vec![s.id.clone()], t);
        let (m, e) = step(&m, MaintInput::Cancel, t);
        assert_eq!(m.phase, Phase::Cancelled);
        assert_eq!(e, vec![MaintEffect::Release]);
        drop(h);
        assert!(!held(&host.id));
        assert_eq!(core.sessions.get(&s.id).unwrap(), before);
    }
    fn waiting(now: Instant) -> Maintenance {
        Maintenance::new(
            "ssh:maintenance-test".into(),
            WaitMode::default(),
            vec!["a".into(), "b".into()],
            now,
        )
    }
    fn observe(m: &Maintenance, ids: &[&str], now: Instant) -> Maintenance {
        step(
            m,
            MaintInput::Observe {
                working: ids.iter().map(|s| (*s).into()).collect(),
                frozen: vec![],
            },
            now,
        )
        .0
    }
    #[test]
    fn waits_for_15s_quiet_of_every_agent() {
        let t = Instant::now();
        let m = waiting(t);
        let m = observe(&m, &["b"], t + Duration::from_secs(20));
        assert_eq!(
            step(&m, MaintInput::Tick, t + Duration::from_secs(40))
                .0
                .phase,
            Phase::Waiting
        );
        let m = observe(&m, &[], t + Duration::from_secs(41));
        assert_eq!(
            step(&m, MaintInput::Tick, t + Duration::from_secs(55))
                .0
                .phase,
            Phase::Waiting
        );
        let m = observe(&m, &["a"], t + Duration::from_secs(55));
        let m = observe(&m, &[], t + Duration::from_secs(56));
        let (m, effects) = step(&m, MaintInput::Tick, t + Duration::from_secs(71));
        assert_eq!(m.phase, Phase::Sending);
        assert_eq!(effects, vec![MaintEffect::Send]);
    }
    #[test]
    fn max_wait_asks_again_never_sends() {
        let t = Instant::now();
        let mut m = waiting(t);
        m.mode = WaitMode::AfterTurns { max_wait_min: 1 };
        let (m, effects) = step(&m, MaintInput::Tick, t + Duration::from_secs(60));
        assert_eq!(m.phase, Phase::Waiting);
        assert_eq!(effects, vec![MaintEffect::AskAgain]);
        let m = observe(&m, &[], t + Duration::from_secs(61));
        assert_eq!(
            step(&m, MaintInput::Tick, t + Duration::from_secs(100))
                .0
                .phase,
            Phase::Waiting
        );
        for invalid in [0, 241] {
            let mut m = waiting(t);
            m.mode = WaitMode::AfterTurns {
                max_wait_min: invalid,
            };
            assert_eq!(step(&m, MaintInput::Start, t), (m, vec![]));
        }
    }
    #[test]
    fn now_needs_second_confirm_with_count() {
        let t = Instant::now();
        let mut m = waiting(t);
        for count in [0, 1, 3] {
            m.mode = WaitMode::Now {
                confirmed_cut: count,
            };
            assert_eq!(step(&m, MaintInput::Start, t), (m.clone(), vec![]));
        }
        m.mode = WaitMode::Now { confirmed_cut: 2 };
        let (m, e) = step(&m, MaintInput::Start, t);
        assert_eq!(m.phase, Phase::Sending);
        assert_eq!(e, vec![MaintEffect::Hold, MaintEffect::Send]);
    }
    #[test]
    fn frozen_session_counts_as_cut() {
        let t = Instant::now();
        let m = waiting(t);
        let (mut m, _) = step(
            &m,
            MaintInput::Observe {
                working: vec!["a".into()],
                frozen: vec!["a".into(), "frozen".into()],
            },
            t,
        );
        assert_eq!(m.working, ["a", "frozen"]);
        m.mode = WaitMode::Now { confirmed_cut: 1 };
        assert_eq!(step(&m, MaintInput::Start, t), (m.clone(), vec![]));
        m.mode = WaitMode::Now { confirmed_cut: 2 };
        assert_eq!(step(&m, MaintInput::Start, t).0.phase, Phase::Sending);
    }
    #[test]
    fn machine_table() {
        let t = Instant::now();
        for phase in [
            Phase::Waiting,
            Phase::Sending,
            Phase::Following,
            Phase::Back,
            Phase::NotRebooted,
            Phase::NotBack,
            Phase::Cancelled,
            Phase::Failed,
        ] {
            for input in [
                MaintInput::Start,
                MaintInput::Observe {
                    working: vec!["c".into()],
                    frozen: vec![],
                },
                MaintInput::Tick,
                MaintInput::Cancel,
                MaintInput::Sent,
                MaintInput::Back,
                MaintInput::NotRebooted,
                MaintInput::NotBack,
                MaintInput::Failed("failure".into()),
            ] {
                let mut m = waiting(t);
                m.phase = phase;
                let (next, effects) = step(&m, input.clone(), t);
                let active = matches!(phase, Phase::Waiting | Phase::Sending | Phase::Following);
                let expected = match (&input, phase) {
                    (MaintInput::Cancel, _) if active => Phase::Cancelled,
                    (MaintInput::Failed(_), _) if active => Phase::Failed,
                    (MaintInput::Sent, Phase::Sending) => Phase::Following,
                    (MaintInput::Back, Phase::Following) => Phase::Back,
                    (MaintInput::NotBack, Phase::Following) => Phase::NotBack,
                    (MaintInput::NotRebooted, Phase::Following) => Phase::NotRebooted,
                    _ => phase,
                };
                assert_eq!(next.phase, expected, "{phase:?} {input:?}");
                if !active {
                    assert_eq!(next, m);
                    assert!(effects.is_empty());
                }
            }
        }
        assert_eq!(
            serde_json::to_string(&Phase::NotRebooted).unwrap(),
            "\"not_rebooted\""
        );
    }
}
