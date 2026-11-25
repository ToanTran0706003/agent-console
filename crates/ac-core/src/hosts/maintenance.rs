//! Pure maintenance decisions. The runner owns I/O and applies the returned effects.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum WaitMode {
    AfterTurns { max_wait_min: u32 },
    Now { confirmed_cut: u32 },
}

impl Default for WaitMode {
    fn default() -> Self {
        Self::AfterTurns { max_wait_min: 30 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Maintenance {
    pub host_id: String,
    pub phase: Phase,
    pub mode: WaitMode,
    pub working: Vec<String>,
    pub waited_s: u32,
    pub since_send_s: Option<u32>,
    pub error: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    started_at: Instant,
    #[serde(skip)]
    #[ts(skip)]
    quiet_since: Option<Instant>,
    #[serde(skip)]
    #[ts(skip)]
    sent_at: Option<Instant>,
    pub asked_again: bool,
    #[serde(skip)]
    #[ts(skip)]
    started: bool,
    /// The hold finished waiting for the admitted operations (`MaintInput::Drained`): only from then on does a snapshot
    /// decide anything.
    #[serde(skip)]
    #[ts(skip)]
    drained: bool,
    #[serde(skip)]
    #[ts(skip)]
    observed_at: Instant,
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
            started: false,
            drained: false,
            observed_at: now,
        }
    }
}

#[derive(Clone, Debug)]
pub enum MaintInput {
    Start(WorkSnapshot),
    /// A complete, fresh host snapshot before Start/Tick: include Starting
    /// agents in working, and frozen turns in frozen. IDs are counted once.
    Observe {
        working: Vec<String>,
        frozen: Vec<String>,
    },
    /// The hold finished waiting for the operations it admitted before it began, with a snapshot read after that. The
    /// first decision (Now, or the start of the 15 s quiet window) is made from it, never from an earlier snapshot.
    Drained(WorkSnapshot),
    /// A fresh snapshot after `Drained`; ignored before it.
    Tick(WorkSnapshot),
    Cancel,
    Sent,
    Back,
    NotRebooted,
    NotBack,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct WorkSnapshot {
    pub working: Vec<String>,
    pub frozen: Vec<String>,
    pub read_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaintEffect {
    Hold,
    Release,
    Send,
    AskAgain,
}

#[derive(Default)]
struct Admission {
    holds: usize,
    active: usize,
    release: Vec<Box<dyn FnOnce() + Send>>,
}
#[derive(Default)]
struct HostAdmission {
    state: std::sync::Mutex<Admission>,
    changed: std::sync::Condvar,
}
fn holds(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<HostAdmission>>> {
    static HOLDS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<HostAdmission>>>,
    > = std::sync::OnceLock::new();
    HOLDS.get_or_init(Default::default)
}
fn admission(host_id: &str) -> std::sync::Arc<HostAdmission> {
    holds()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(host_id.into())
        .or_default()
        .clone()
}

/// Admission is atomic with setting a hold. Keep this alive through the effect.
#[derive(Clone)]
pub struct OperationPermit {
    host_id: String,
    _lease: std::sync::Arc<PermitLease>,
}
struct PermitLease(std::sync::Arc<HostAdmission>);
impl Drop for PermitLease {
    fn drop(&mut self) {
        let mut state = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active -= 1;
        self.0.changed.notify_all();
    }
}
pub fn permit(host_id: &str) -> crate::Result<OperationPermit> {
    let host = admission(host_id);
    let mut state = host
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if state.holds != 0 {
        return Err(crate::CoreError::Conflict("host_maintenance".into()));
    }
    state.active += 1;
    drop(state);
    Ok(OperationPermit {
        host_id: host_id.into(),
        _lease: std::sync::Arc::new(PermitLease(host)),
    })
}

pub(crate) fn permits_for_hosts<'a>(
    hosts: impl IntoIterator<Item = &'a str>,
    inherited: &[OperationPermit],
) -> crate::Result<Vec<OperationPermit>> {
    let mut permits = inherited.to_vec();
    for host in hosts {
        if !permits.iter().any(|permit| permit.host_id == host) {
            permits.push(permit(host)?);
        }
    }
    Ok(permits)
}

/// Registers a retry atomically with release. No service is called under a lock.
pub fn on_release(host_id: &str, retry: impl FnOnce() + Send + 'static) {
    let host = admission(host_id);
    let mut state = host
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if state.holds != 0 {
        state.release.push(Box::new(retry));
    } else {
        drop(state);
        retry();
    }
}

pub(crate) fn session_permits(
    session: &crate::model::Session,
    lead: Option<&crate::model::Session>,
) -> crate::Result<Vec<OperationPermit>> {
    permits_for_hosts(
        std::iter::once(session.host_id.as_str()).chain(lead.map(|s| s.host_id.as_str())),
        &[],
    )
}

/// The runner keeps one guard through Waiting, Sending and Following. Release
/// effects drop that guard; the pure machine never mutates the registry.
pub struct HoldGuard {
    host: std::sync::Arc<HostAdmission>,
}
impl Drop for HoldGuard {
    fn drop(&mut self) {
        let callbacks = {
            let mut state = self
                .host
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.holds -= 1;
            if state.holds == 0 {
                std::mem::take(&mut state.release)
            } else {
                vec![]
            }
        };
        for retry in callbacks {
            retry();
        }
    }
}
pub fn hold_for_op(host_id: &str) -> HoldGuard {
    hold_for_op_until(host_id, &|| false).expect("unconditional maintenance hold")
}

/// Reboot cancellation also releases a hold while an admitted delivery is draining.
/// The admitted operation retains its permit and is never interrupted.
pub(crate) fn hold_for_op_until(host_id: &str, cancelled: &dyn Fn() -> bool) -> Option<HoldGuard> {
    // assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
    const CANCEL_POLL: Duration = Duration::from_millis(50);
    let host = admission(host_id);
    let mut state = host
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.holds += 1;
    host.changed.notify_all();
    let guard = HoldGuard { host: host.clone() };
    while state.active != 0 {
        // Do not invoke the runner while the admission mutex is held: Cancel
        // drops its guard and callbacks may acquire admission again.
        drop(state);
        if cancelled() {
            drop(guard);
            return None;
        }
        state = host
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.active != 0 {
            state = host
                .changed
                .wait_timeout(state, CANCEL_POLL)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
    drop(state);
    Some(guard)
}
pub fn held(host_id: &str) -> bool {
    admission(host_id)
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .holds
        != 0
}
#[cfg(test)]
pub(crate) fn active_permits(host_id: &str) -> usize {
    admission(host_id).state.lock().unwrap().active
}
#[cfg(test)]
pub(crate) fn wait_until_held(host_id: &str) {
    let host = admission(host_id);
    let mut state = host.state.lock().unwrap();
    while state.holds == 0 {
        state = host.changed.wait(state).unwrap();
    }
}
pub fn check(host_id: &str) -> crate::Result<()> {
    if held(host_id) {
        Err(crate::CoreError::Conflict("host_maintenance".into()))
    } else {
        Ok(())
    }
}

/// Working turns and leads whose queued workers can be admitted onto this host.
pub fn working_on(
    host_id: &str,
    sessions: &[crate::model::Session],
    queued_leads: &[String],
) -> Vec<String> {
    use crate::model::{SessionState, TeamRole};
    let mut ids: Vec<String> = sessions
        .iter()
        .filter(|s| {
            s.host_id == host_id
                && matches!(
                    s.state,
                    SessionState::Starting | SessionState::Working | SessionState::NeedsPermission
                )
        })
        .map(|s| s.id.clone())
        .collect();
    for lead in queued_leads {
        if sessions.iter().any(|s| {
            s.host_id == host_id
                && (s.id == *lead
                    || matches!(&s.team, Some(TeamRole::Worker{lead_id}) if lead_id==lead))
        }) {
            ids.push(lead.clone());
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

pub fn step(m: &Maintenance, input: MaintInput, now: Instant) -> (Maintenance, Vec<MaintEffect>) {
    if !matches!(m.phase, Phase::Waiting | Phase::Sending | Phase::Following) {
        return (m.clone(), vec![]);
    }
    let mut next = m.clone();
    let mut effects = vec![];
    if let MaintInput::Start(snapshot)
    | MaintInput::Drained(snapshot)
    | MaintInput::Tick(snapshot) = &input
    {
        // The runner uses the capture instant as decision time; a snapshot after Start must be newer than the last one
        // (Start's own capture says nothing about after the hold drained).
        let fresh = match input {
            MaintInput::Start(_) => !m.started && snapshot.read_at >= m.observed_at,
            MaintInput::Drained(_) => {
                m.started
                    && !m.drained
                    && m.phase == Phase::Waiting
                    && snapshot.read_at > m.observed_at
            }
            _ => {
                (m.drained || m.phase != Phase::Waiting)
                    && m.started
                    && snapshot.read_at > m.observed_at
            }
        };
        if snapshot.read_at != now || !fresh {
            return (m.clone(), vec![]);
        }
        if m.phase == Phase::Waiting {
            next.working = snapshot
                .working
                .iter()
                .chain(&snapshot.frozen)
                .cloned()
                .collect();
            next.working.sort();
            next.working.dedup();
            next.observed_at = snapshot.read_at;
            if next.working.is_empty() {
                next.quiet_since.get_or_insert(now);
            } else {
                next.quiet_since = None;
            }
        }
    }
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
        // Observe has no capture instant: it shows who works, and a working agent ends a quiet window, but it never starts
        // one and never decides (only Drained and the Ticks after it do).
        MaintInput::Observe { working, frozen } if m.phase == Phase::Waiting => {
            next.working = working.into_iter().chain(frozen).collect();
            next.working.sort();
            next.working.dedup();
            if !next.working.is_empty() {
                next.quiet_since = None;
            }
        }
        MaintInput::Start(_) if m.phase == Phase::Waiting && !m.started => match m.mode {
            WaitMode::Now { confirmed_cut } => {
                if confirmed_cut != next.working.len() as u32 {
                    return (m.clone(), vec![]);
                }
                next.started = true;
                effects.push(MaintEffect::Hold);
            }
            WaitMode::AfterTurns { max_wait_min } => {
                if !(1..=240).contains(&max_wait_min) {
                    return (m.clone(), vec![]);
                }
                next.started = true;
                next.started_at = now;
                next.waited_s = 0;
                next.asked_again = false;
                // Start precedes the permit wait. Only a post-hold Tick can
                // establish that no admitted turn is still running.
                next.quiet_since = None;
                effects.push(MaintEffect::Hold);
            }
        },
        MaintInput::Drained(_) | MaintInput::Tick(_) if m.phase == Phase::Waiting => {
            next.drained = true;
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
                } else if next.working.is_empty()
                    && next.quiet_since.is_some_and(|since| {
                        now.saturating_duration_since(since) >= Duration::from_secs(15)
                    })
                {
                    next.phase = Phase::Sending;
                    effects.push(MaintEffect::Send);
                }
            } else if let WaitMode::Now { confirmed_cut } = m.mode {
                if confirmed_cut == next.working.len() as u32 {
                    next.phase = Phase::Sending;
                    effects.push(MaintEffect::Send);
                } else {
                    next.phase = Phase::Cancelled;
                    effects.push(MaintEffect::Release);
                }
            }
        }
        MaintInput::Tick(_) if m.phase == Phase::Following => {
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
    // S-UB-8
    #[test]
    fn tick_before_start_never_sends() {
        let t = Instant::now();
        let m = Maintenance::new("unstarted".into(), WaitMode::default(), vec![], t);
        let now = t + Duration::from_secs(16);
        assert_eq!(
            step(&m, MaintInput::Tick(snapshot(&[], now)), now),
            (m, vec![])
        );
    }

    // S-UB-8
    #[test]
    fn wake_and_blank_send_refused_while_held() {
        let (_dir, core, s, host) = rig("maintenance-wake");
        let _hold = hold_for_op(&host.id);
        assert!(
            matches!(core.wake_session(&s.id), Err(crate::CoreError::Conflict(ref k)) if k == "host_maintenance")
        );
        core.db
            .conn()
            .execute("UPDATE sessions SET agent='blank' WHERE id=?1", [&s.id])
            .unwrap();
        assert!(matches!(
            core.chat.send(&s.id, "message", vec![], false),
            Err(crate::CoreError::Invalid(_))
        ));
        assert!(core.queue.list(&s.id).unwrap().is_empty());
    }

    // S-UB-8
    #[test]
    fn worker_wake_and_restart_check_both_hosts() {
        let (_dir, core, lead, lead_host) = rig("maintenance-wake-lead");
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET team_role='lead' WHERE id=?1",
                [&lead.id],
            )
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: lead.project_id,
                    ..Default::default()
                },
                &lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        let worker_host = core.hosts.add_ssh("maintenance-wake-worker").unwrap();
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1,state='sleeping' WHERE id=?2",
                [&worker_host.id, &worker.id],
            )
            .unwrap();
        for host in [lead_host.id, worker_host.id] {
            let hold = hold_for_op(&host);
            let before = core.sessions.get(&worker.id).unwrap();
            assert!(
                matches!(core.wake_session(&worker.id), Err(crate::CoreError::Conflict(ref key)) if key == "host_maintenance")
            );
            assert!(
                matches!(core.chat.wake(&worker.id), Err(crate::CoreError::Conflict(ref key)) if key == "host_maintenance")
            );
            let mut terminal = before.clone();
            terminal.mode = crate::model::SessionMode::Terminal;
            terminal.state = crate::model::SessionState::Exited;
            assert!(
                matches!(core.terminal.restart_remote(&terminal), Err(crate::CoreError::Conflict(ref key)) if key == "host_maintenance")
            );
            use crate::sessions::runtime::SessionRuntime;
            assert!(
                matches!(core.terminal.start(&terminal), Err(crate::CoreError::Conflict(ref key)) if key == "host_maintenance")
            );
            assert_eq!(core.sessions.get(&worker.id).unwrap(), before);
            drop(hold);
        }
    }

    // S-UB-8
    #[test]
    fn hold_waits_for_inflight_create() {
        use std::sync::{mpsc, Mutex};
        struct Runtime(std::sync::atomic::AtomicBool);
        impl crate::sessions::runtime::SessionRuntime for Runtime {
            fn start(&self, session: &crate::model::Session) -> crate::Result<()> {
                if !matches!(session.team, Some(crate::model::TeamRole::Worker { .. })) {
                    return Ok(());
                }
                check("ssh:maintenance-inflight-create")?;
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }
            fn start_if(
                &self,
                session: &crate::model::Session,
                allow: &mut dyn FnMut() -> crate::Result<bool>,
                permits: &[OperationPermit],
            ) -> crate::Result<bool> {
                if !allow()? {
                    return Ok(false);
                }
                if matches!(session.team, Some(crate::model::TeamRole::Worker { .. })) {
                    assert_eq!(
                        permits.len(),
                        2,
                        "create must forward one permit per distinct host"
                    );
                    self.0.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                Ok(true)
            }
            fn stop(&self, _: &str) -> crate::Result<()> {
                Ok(())
            }
            fn is_running(&self, _: &str) -> bool {
                false
            }
        }
        let dir = crate::testing::temp_dir();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (finish_tx, finish_rx) = mpsc::channel();
        let runtime = Arc::new(Runtime(std::sync::atomic::AtomicBool::new(false)));
        let core =
            Core::open_with_runtime(dir.path(), RecordingSink::new(), runtime.clone()).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let host = core.hosts.add_ssh("maintenance-inflight-create").unwrap();
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &lead.id],
            )
            .unwrap();
        let finish_rx = Mutex::new(finish_rx);
        std::thread::scope(|scope| {
            let create = scope.spawn(|| {
                core.sessions.create_worker_if(
                    CreateSessionInput {
                        project_id: project.id,
                        ..Default::default()
                    },
                    &lead.id,
                    crate::model::PermissionMode::Ask,
                    &|_| {
                        entered_tx.send(()).unwrap();
                        finish_rx.lock().unwrap().recv().unwrap();
                        true
                    },
                )
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let (held_tx, held_rx) = mpsc::channel();
            let held_host = host.id.clone();
            let holding = scope.spawn(move || {
                let guard = hold_for_op(&host.id);
                held_tx.send(()).unwrap();
                guard
            });
            wait_until_held(&held_host);
            let returned_early = held_rx.try_recv().is_ok();
            assert!(!runtime.0.load(std::sync::atomic::Ordering::SeqCst));
            finish_tx.send(()).unwrap();
            create.join().unwrap().unwrap();
            let guard = holding.join().unwrap();
            drop(guard);
            assert!(runtime.0.load(std::sync::atomic::Ordering::SeqCst));
            assert!(
                !returned_early,
                "hold returned before runtime start finished"
            );
        });
    }
    fn rig(
        alias: &str,
    ) -> (
        crate::testing::TestDir,
        Core,
        crate::model::Session,
        crate::model::Host,
    ) {
        let dir = crate::testing::temp_dir();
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
    fn cancel_releases_hold_and_session() {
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
    fn snapshot(ids: &[&str], now: Instant) -> WorkSnapshot {
        WorkSnapshot {
            working: ids.iter().map(|s| (*s).into()).collect(),
            frozen: vec![],
            read_at: now,
        }
    }
    /// The runner's next fresh snapshot: `Drained` right after the hold's wait, `Tick` after that.
    fn fresh(m: &Maintenance, snapshot: WorkSnapshot) -> MaintInput {
        if m.drained {
            MaintInput::Tick(snapshot)
        } else {
            MaintInput::Drained(snapshot)
        }
    }
    fn observe(m: &Maintenance, ids: &[&str], now: Instant) -> Maintenance {
        step(m, fresh(m, snapshot(ids, now)), now).0
    }
    fn tick(m: &Maintenance, now: Instant) -> (Maintenance, Vec<MaintEffect>) {
        let input = fresh(
            m,
            WorkSnapshot {
                working: m.working.clone(),
                frozen: vec![],
                read_at: now,
            },
        );
        step(m, input, now)
    }
    fn start(m: &Maintenance, now: Instant) -> (Maintenance, Vec<MaintEffect>) {
        step(
            m,
            MaintInput::Start(WorkSnapshot {
                working: m.working.clone(),
                frozen: vec![],
                read_at: now,
            }),
            now,
        )
    }
    #[test]
    fn waits_for_15s_quiet_of_every_agent() {
        let t = Instant::now();
        let m = start(&waiting(t), t).0;
        let m = observe(&m, &["b"], t + Duration::from_secs(20));
        assert_eq!(
            tick(&m, t + Duration::from_secs(40)).0.phase,
            Phase::Waiting
        );
        let m = observe(&m, &[], t + Duration::from_secs(41));
        assert_eq!(
            tick(&m, t + Duration::from_secs(55)).0.phase,
            Phase::Waiting
        );
        let m = observe(&m, &["a"], t + Duration::from_secs(55));
        let m = observe(&m, &[], t + Duration::from_secs(56));
        let (m, effects) = tick(&m, t + Duration::from_secs(71));
        assert_eq!(m.phase, Phase::Sending);
        assert_eq!(effects, vec![MaintEffect::Send]);
    }
    #[test]
    fn max_wait_asks_again_never_sends() {
        let t = Instant::now();
        let mut m = waiting(t);
        m.mode = WaitMode::AfterTurns { max_wait_min: 1 };
        let m = start(&m, t).0;
        let (m, effects) = tick(&m, t + Duration::from_secs(60));
        assert_eq!(m.phase, Phase::Waiting);
        assert_eq!(effects, vec![MaintEffect::AskAgain]);
        let m = observe(&m, &[], t + Duration::from_secs(61));
        assert_eq!(
            tick(&m, t + Duration::from_secs(100)).0.phase,
            Phase::Waiting
        );
        for invalid in [0, 241] {
            let mut m = waiting(t);
            m.mode = WaitMode::AfterTurns {
                max_wait_min: invalid,
            };
            assert_eq!(start(&m, t), (m, vec![]));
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
            assert_eq!(start(&m, t), (m.clone(), vec![]));
        }
        m.mode = WaitMode::Now { confirmed_cut: 2 };
        let (m, e) = start(&m, t);
        assert_eq!(m.phase, Phase::Waiting);
        assert_eq!(e, vec![MaintEffect::Hold]);
        let later = t + Duration::from_secs(1);
        assert_eq!(
            step(
                &m,
                MaintInput::Drained(snapshot(&["a", "b", "new"], later)),
                later
            )
            .0
            .phase,
            Phase::Cancelled
        );
        assert_eq!(
            step(&m, MaintInput::Drained(snapshot(&["a", "b"], t)), later),
            (m.clone(), vec![])
        );
        let (m, e) = tick(&m, later);
        assert_eq!(m.phase, Phase::Sending);
        assert_eq!(e, vec![MaintEffect::Send]);
    }
    // S-UB-8
    #[test]
    fn now_count_mismatch_ends_confirmation() {
        let t = Instant::now();
        let m = Maintenance::new(
            "now-mismatch".into(),
            WaitMode::Now { confirmed_cut: 1 },
            vec!["old".into()],
            t,
        );
        let m = start(&m, t).0;
        let later = t + Duration::from_secs(1);
        let (m, effects) = step(
            &m,
            MaintInput::Drained(snapshot(&["old", "new"], later)),
            later,
        );
        assert_eq!(effects, vec![MaintEffect::Release]);
        assert_eq!(m.phase, Phase::Cancelled);
        let after = later + Duration::from_secs(1);
        assert!(step(&m, MaintInput::Tick(snapshot(&["new"], after)), after)
            .1
            .is_empty());
    }

    // S-UB-8
    #[test]
    fn quiet_window_starts_after_permit_wait() {
        let t = Instant::now();
        let m = Maintenance::new("quiet-after-hold".into(), WaitMode::default(), vec![], t);
        let m = start(&m, t).0;
        let first = t + Duration::from_secs(20);
        let (m, effects) = step(&m, MaintInput::Drained(snapshot(&[], first)), first);
        assert!(effects.is_empty());
        assert_eq!(
            tick(&m, first + Duration::from_secs(14)).0.phase,
            Phase::Waiting
        );
        assert_eq!(
            tick(&m, first + Duration::from_secs(15)).1,
            vec![MaintEffect::Send]
        );
    }

    // S-UB-8
    #[test]
    fn start_snapshot_reused_is_refused() {
        let t = Instant::now();
        let m = Maintenance::new(
            "reuse".into(),
            WaitMode::Now { confirmed_cut: 1 },
            vec!["a".into()],
            t,
        );
        let capture = snapshot(&["a"], t);
        let (m, effects) = step(&m, MaintInput::Start(capture.clone()), t);
        assert_eq!(effects, vec![MaintEffect::Hold]);
        // The Start's own capture says nothing about after the hold drained.
        assert_eq!(
            step(&m, MaintInput::Tick(capture.clone()), t),
            (m.clone(), vec![])
        );
        assert_eq!(
            step(&m, MaintInput::Drained(capture), t),
            (m.clone(), vec![])
        );
        let later = t + Duration::from_secs(1);
        assert_eq!(
            step(&m, MaintInput::Drained(snapshot(&["a"], later)), later).1,
            vec![MaintEffect::Send]
        );
    }

    // S-UB-8
    #[test]
    fn observe_before_hold_drained_never_decides() {
        let t = Instant::now();
        let m = Maintenance::new(
            "observe-now".into(),
            WaitMode::Now { confirmed_cut: 2 },
            vec!["a".into(), "b".into()],
            t,
        );
        let m = start(&m, t).0;
        let later = t + Duration::from_secs(1);
        let (m, effects) = step(
            &m,
            MaintInput::Observe {
                working: vec!["a".into(), "b".into()],
                frozen: vec![],
            },
            later,
        );
        assert!(effects.is_empty());
        // A fresh Tick before the hold drained decides nothing either; the Drained snapshot does.
        let (still, effects) = step(&m, MaintInput::Tick(snapshot(&["a", "b"], later)), later);
        assert!(effects.is_empty());
        assert_eq!(still, m);
        assert_eq!(
            step(&m, MaintInput::Drained(snapshot(&["a", "b"], later)), later).1,
            vec![MaintEffect::Send]
        );
        // AfterTurns: an empty Observe between Start and the end of the permit wait starts no quiet window.
        let m = Maintenance::new("observe-quiet".into(), WaitMode::default(), vec![], t);
        let m = start(&m, t).0;
        let m = step(
            &m,
            MaintInput::Observe {
                working: vec![],
                frozen: vec![],
            },
            later,
        )
        .0;
        let drained_at = t + Duration::from_secs(30);
        let (m, effects) = step(
            &m,
            MaintInput::Drained(snapshot(&[], drained_at)),
            drained_at,
        );
        assert!(
            effects.is_empty(),
            "the quiet window began before the hold drained"
        );
        assert!(tick(&m, drained_at + Duration::from_secs(14)).1.is_empty());
        assert_eq!(
            tick(&m, drained_at + Duration::from_secs(15)).1,
            vec![MaintEffect::Send]
        );
    }

    // S-UB-8
    #[test]
    fn frozen_session_counts_as_cut() {
        let t = Instant::now();
        let m = waiting(t);
        let capture = || WorkSnapshot {
            working: vec!["a".into()],
            frozen: vec!["a".into(), "frozen".into()],
            read_at: t,
        };
        let mut m = m;
        m.mode = WaitMode::Now { confirmed_cut: 1 };
        assert_eq!(
            step(&m, MaintInput::Start(capture()), t),
            (m.clone(), vec![])
        );
        m.mode = WaitMode::Now { confirmed_cut: 2 };
        let (m, effects) = step(&m, MaintInput::Start(capture()), t);
        assert_eq!(effects, vec![MaintEffect::Hold]);
        let later = t + Duration::from_secs(1);
        let (m, effects) = step(
            &m,
            MaintInput::Drained(WorkSnapshot {
                read_at: later,
                ..capture()
            }),
            later,
        );
        assert_eq!(m.working, ["a", "frozen"]);
        assert_eq!(effects, vec![MaintEffect::Send]);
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
            for scenario in 0..11 {
                let now = t + Duration::from_secs(if scenario == 3 || scenario == 4 {
                    75
                } else {
                    20
                });
                for input in [
                    MaintInput::Start(snapshot(&["a", "b"], now)),
                    MaintInput::Start(WorkSnapshot {
                        working: vec!["a".into()],
                        frozen: vec!["a".into(), "b".into()],
                        read_at: now,
                    }),
                    MaintInput::Start(snapshot(&[], now)),
                    MaintInput::Start(snapshot(&["a", "b"], t)),
                    MaintInput::Observe {
                        working: vec!["c".into()],
                        frozen: vec![],
                    },
                    MaintInput::Tick(snapshot(&["a", "b"], now)),
                    MaintInput::Tick(WorkSnapshot {
                        working: vec!["a".into()],
                        frozen: vec!["a".into(), "b".into()],
                        read_at: now,
                    }),
                    MaintInput::Tick(snapshot(&[], now)),
                    MaintInput::Tick(snapshot(&["a", "b"], t)),
                    MaintInput::Drained(snapshot(&["a", "b"], now)),
                    MaintInput::Drained(snapshot(&[], now)),
                    MaintInput::Drained(snapshot(&["a", "b"], t)),
                    MaintInput::Cancel,
                    MaintInput::Sent,
                    MaintInput::Back,
                    MaintInput::NotRebooted,
                    MaintInput::NotBack,
                    MaintInput::Failed("failure".into()),
                ] {
                    let mut m = waiting(t);
                    m.phase = phase;
                    m.started = !matches!(scenario, 0 | 7 | 8 | 9);
                    // Scenario 10: started, the hold still waiting for its permits.
                    m.drained = m.started && scenario != 10;
                    match scenario {
                        2 => {
                            m.working.clear();
                            m.quiet_since = Some(t + Duration::from_secs(2));
                        }
                        3 | 4 => m.mode = WaitMode::AfterTurns { max_wait_min: 1 },
                        5 | 8 => m.mode = WaitMode::Now { confirmed_cut: 2 },
                        6 | 9 => m.mode = WaitMode::Now { confirmed_cut: 1 },
                        7 => m.mode = WaitMode::AfterTurns { max_wait_min: 0 },
                        _ => {}
                    }
                    m.asked_again = scenario == 4;
                    m.waited_s = 7;
                    m.sent_at = Some(t + Duration::from_secs(3));
                    m.since_send_s = Some(2);
                    let (next, effects) = step(&m, input.clone(), now);
                    let active =
                        matches!(phase, Phase::Waiting | Phase::Sending | Phase::Following);
                    let mut expected = m.clone();
                    let mut expected_effects = vec![];
                    expected.phase = match (&input, phase) {
                        (MaintInput::Cancel, _) if active => Phase::Cancelled,
                        (MaintInput::Failed(_), _) if active => Phase::Failed,
                        (MaintInput::Sent, Phase::Sending) => Phase::Following,
                        (MaintInput::Back, Phase::Following) => Phase::Back,
                        (MaintInput::NotBack, Phase::Following) => Phase::NotBack,
                        (MaintInput::NotRebooted, Phase::Following) => Phase::NotRebooted,
                        _ => phase,
                    };
                    if active {
                        match (&input, phase) {
                            (MaintInput::Cancel | MaintInput::Failed(_), _) => {
                                expected_effects.push(MaintEffect::Release)
                            }
                            (
                                MaintInput::Back | MaintInput::NotBack | MaintInput::NotRebooted,
                                Phase::Following,
                            ) => expected_effects.push(MaintEffect::Release),
                            (MaintInput::Sent, Phase::Sending) => {
                                expected.sent_at = Some(now);
                                expected.since_send_s = Some(0);
                            }
                            (MaintInput::Observe { .. }, Phase::Waiting) => {
                                expected.working = vec!["c".into()];
                                expected.quiet_since = None;
                            }
                            (MaintInput::Drained(s) | MaintInput::Tick(s), Phase::Waiting)
                                if m.started
                                    && m.drained == matches!(input, MaintInput::Tick(_))
                                    && s.read_at == now
                                    && !m.asked_again =>
                            {
                                expected.drained = true;
                                expected.observed_at = now;
                                expected.working =
                                    s.working.iter().chain(&s.frozen).cloned().collect();
                                expected.working.sort();
                                expected.working.dedup();
                                expected.quiet_since = if s.working.is_empty() {
                                    m.quiet_since.or(Some(now))
                                } else {
                                    None
                                };
                                expected.waited_s = if scenario == 3 { 75 } else { 20 };
                                if scenario == 3 {
                                    expected.asked_again = true;
                                    expected_effects.push(MaintEffect::AskAgain);
                                } else if (scenario == 2 && s.working.is_empty())
                                    || (scenario == 5 && expected.working.len() == 2)
                                {
                                    expected.phase = Phase::Sending;
                                    expected_effects.push(MaintEffect::Send);
                                } else if matches!(m.mode, WaitMode::Now { .. }) {
                                    expected.phase = Phase::Cancelled;
                                    expected_effects.push(MaintEffect::Release);
                                }
                            }
                            (MaintInput::Start(s), Phase::Waiting)
                                if !m.started && s.read_at == now =>
                            {
                                let valid = match m.mode {
                                    WaitMode::Now { confirmed_cut } => {
                                        confirmed_cut
                                            == s.working
                                                .iter()
                                                .chain(&s.frozen)
                                                .collect::<std::collections::HashSet<_>>()
                                                .len()
                                                as u32
                                    }
                                    WaitMode::AfterTurns { max_wait_min } => {
                                        (1..=240).contains(&max_wait_min)
                                    }
                                };
                                if valid {
                                    expected.working =
                                        s.working.iter().chain(&s.frozen).cloned().collect();
                                    expected.working.sort();
                                    expected.working.dedup();
                                    expected.observed_at = now;
                                    expected.quiet_since =
                                        if matches!(m.mode, WaitMode::AfterTurns { .. }) {
                                            None
                                        } else {
                                            s.working.is_empty().then_some(now)
                                        };
                                    expected.started = true;
                                    if matches!(m.mode, WaitMode::AfterTurns { .. }) {
                                        expected.started_at = now;
                                        expected.waited_s = 0;
                                        expected.asked_again = false;
                                    }
                                    expected_effects.push(MaintEffect::Hold);
                                }
                            }
                            (MaintInput::Tick(s), Phase::Following)
                                if m.started && s.read_at == now =>
                            {
                                expected.since_send_s = Some(if scenario == 3 || scenario == 4 {
                                    72
                                } else {
                                    17
                                })
                            }
                            _ => {}
                        }
                        if let MaintInput::Failed(error) = &input {
                            expected.error = Some(error.clone());
                        }
                    }
                    assert_eq!(
                        (next, effects),
                        (expected, expected_effects),
                        "{phase:?} scenario={scenario} {input:?}"
                    );
                }
            }
        }
        assert_eq!(
            serde_json::to_string(&Phase::NotRebooted).unwrap(),
            "\"not_rebooted\""
        );
    }
}
