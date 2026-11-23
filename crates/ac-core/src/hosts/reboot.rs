//! SSH reboot preflight and explicitly requested maintenance runner.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::maintenance::{
    self, MaintEffect, MaintInput, Maintenance, Phase, WaitMode, WorkSnapshot,
};
use super::{
    exec::host_argv,
    gate::{HostGate, Priority},
};
use crate::model::{Host, HostKind, Session, SessionMode, SessionState};
use std::sync::{Arc, Condvar, Mutex};
use std::{
    cell::RefCell,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

const CHECK_MAX_AGE_MS: u64 = 60_000;
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const WAIT_INTERVAL: Duration = Duration::from_secs(1);
const FOLLOW_INTERVAL: Duration = Duration::from_secs(5);
const NOT_REBOOTED_AFTER: Duration = Duration::from_secs(180);
const NOT_BACK_AFTER: Duration = Duration::from_secs(600);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const SSH_DISCONNECTED: i32 = 255;

struct RunState {
    maintenance: Maintenance,
    hold: Option<maintenance::HoldGuard>,
    finished: bool,
    send_started: Option<Instant>,
    stop_follow: bool,
    back_pending: bool,
}
struct RunJob {
    state: Mutex<RunState>,
    wake: Condvar,
}
impl RunJob {
    fn new(maintenance: Maintenance) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(RunState {
                maintenance,
                hold: None,
                finished: false,
                send_started: None,
                stop_follow: false,
                back_pending: false,
            }),
            wake: Condvar::new(),
        })
    }
    fn status(&self) -> Maintenance {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .maintenance
            .clone()
    }
    fn apply(&self, input: MaintInput, now: Instant) -> Vec<MaintEffect> {
        let key = match &input {
            MaintInput::Start(_) => "start",
            MaintInput::Drained(_) => "drained",
            MaintInput::Tick(_) => "tick",
            MaintInput::Cancel => "cancel",
            MaintInput::Sent => "sent",
            MaintInput::Back => "back",
            MaintInput::NotBack => "not_back",
            MaintInput::NotRebooted => "not_rebooted",
            MaintInput::Failed(_) => "failed",
            MaintInput::Observe { .. } => "observe",
        };
        let (effects, hold) = {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let (next, effects) = maintenance::step(&state.maintenance, input, now);
            super::gate::ops_log(&next.host_id, None, "reboot", key);
            state.maintenance = next;
            let hold = if effects.contains(&MaintEffect::Release) {
                state.hold.take()
            } else {
                None
            };
            (effects, hold)
        };
        drop(hold);
        effects
    }
    fn cancel(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.back_pending {
            return;
        }
        if state.send_started.is_some() {
            // The one send cannot be undone. Cancel only ends its follow.
            if matches!(state.maintenance.phase, Phase::Sending | Phase::Following) {
                state.stop_follow = true;
                state.maintenance.error = Some("reboot_already_sent".into());
                super::gate::ops_log(&state.maintenance.host_id, None, "reboot", "already_sent");
            }
        } else {
            let (next, _) =
                maintenance::step(&state.maintenance, MaintInput::Cancel, Instant::now());
            state.maintenance = next;
            super::gate::ops_log(&state.maintenance.host_id, None, "reboot", "cancel");
            let hold = state.hold.take();
            drop(state);
            drop(hold);
            self.wake.notify_all();
            return;
        }
        drop(state);
        self.wake.notify_all();
    }
    /// Called only by the gate predicate, after admission and immediately before spawn.
    fn admit_send(
        &self,
        checked_at_ms: u64,
        age_ms: impl FnOnce() -> u64,
    ) -> std::result::Result<std::sync::MutexGuard<'_, RunState>, SendOutcome> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.maintenance.phase != Phase::Sending || state.send_started.is_some() {
            return Err(SendOutcome::Cancelled);
        }
        if age_ms().saturating_sub(checked_at_ms) > CHECK_MAX_AGE_MS {
            return Err(SendOutcome::Stale);
        }
        Ok(state)
    }
    fn back(&self, now: Instant, detect: impl FnOnce() -> crate::Result<()>) {
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.maintenance.phase != Phase::Following || state.stop_follow {
                return;
            }
            // This transition arbitrates Back vs Cancel. Keep the hold through T06.
            state.maintenance = maintenance::step(&state.maintenance, MaintInput::Back, now).0;
            state.back_pending = true;
        }
        let result = detect();
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.back_pending = false;
        if result.is_err() {
            state.maintenance.phase = Phase::Failed;
            state.maintenance.error = Some("reboot_lost_detection_failed".into());
        }
        super::gate::ops_log(
            &state.maintenance.host_id,
            None,
            "reboot",
            if result.is_ok() { "back" } else { "failed" },
        );
        let hold = state.hold.take();
        drop(state);
        drop(hold);
    }
    fn active(&self) -> bool {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        matches!(
            state.maintenance.phase,
            Phase::Waiting | Phase::Sending | Phase::Following
        ) && !state.stop_follow
    }
}

#[derive(Default)]
pub(crate) struct RebootRuns {
    jobs: Mutex<(bool, std::collections::HashMap<String, Arc<RunJob>>)>,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}
impl RebootRuns {
    fn reserve(&self, maintenance: Maintenance) -> crate::Result<Arc<RunJob>> {
        let mut jobs = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if jobs.0
            || jobs.1.get(&maintenance.host_id).is_some_and(|job| {
                job.active()
                    || !job
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .finished
            })
        {
            return Err(crate::CoreError::Conflict("reboot_running".into()));
        }
        let job = RunJob::new(maintenance);
        jobs.1.insert(job.status().host_id, job.clone());
        Ok(job)
    }
    pub(crate) fn shutdown(&self) {
        {
            let mut jobs = self
                .jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            jobs.0 = true;
            for job in jobs.1.values() {
                job.cancel();
            }
        }
        for thread in self
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
        {
            let _ = thread.join();
        }
    }
}

fn validate_start(host: &Host, typed_name: &str, mode: &WaitMode) -> crate::Result<()> {
    if host.kind != HostKind::Ssh || !host.enabled || typed_name.trim() != host.name {
        return Err(crate::CoreError::Invalid(
            "reboot_name_or_host_invalid".into(),
        ));
    }
    if matches!(mode, WaitMode::AfterTurns { max_wait_min } if !(1..=240).contains(max_wait_min)) {
        return Err(crate::CoreError::Invalid("reboot_mode_invalid".into()));
    }
    Ok(())
}
fn reboot_argv(
    host: &Host,
    permission: RebootPermission,
) -> crate::Result<(std::path::PathBuf, Vec<std::ffi::OsString>)> {
    match permission {
        RebootPermission::Root => host_argv(host, None, "reboot", &[]),
        RebootPermission::Sudo => host_argv(host, None, "sudo", &["-n", "reboot"]),
        _ => Err(crate::CoreError::Invalid(
            "reboot_permission_refused".into(),
        )),
    }
}
trait RebootIo {
    fn now(&self) -> Instant;
    fn age_ms(&self) -> u64;
    fn snapshot(&mut self) -> crate::Result<WorkSnapshot>;
    fn check(&mut self) -> crate::Result<RebootCheck>;
    fn boot(&mut self, budget: Duration) -> crate::Result<Option<String>>;
    fn send(&mut self, job: &RunJob, check: &RebootCheck) -> crate::Result<SendOutcome>;
    fn back(&mut self, linux: &str) -> crate::Result<()>;
    fn wait(&mut self, job: &RunJob, duration: Duration);
}

enum SendOutcome {
    Cancelled,
    Stale,
    Sent(Option<i32>),
}

fn run_reboot(job: &RunJob, io: &mut impl RebootIo) {
    // This guard owns cleanup even if an injected or production transport panics.
    struct Finish<'a>(&'a RunJob);
    impl Drop for Finish<'_> {
        fn drop(&mut self) {
            if self.0.active() {
                self.0.apply(
                    MaintInput::Failed("reboot_runner_stopped".into()),
                    Instant::now(),
                );
            }
            let hold = {
                let mut s = self
                    .0
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                s.finished = true;
                if s.back_pending {
                    s.maintenance.phase = Phase::Failed;
                    s.maintenance.error = Some("reboot_lost_detection_failed".into());
                    s.back_pending = false;
                }
                s.hold.take()
            };
            drop(hold);
        }
    }
    let _finish = Finish(job);
    if run_reboot_inner(job, io).is_err() {
        job.apply(MaintInput::Failed("reboot_io_failed".into()), io.now());
    }
}
fn run_reboot_inner(job: &RunJob, io: &mut impl RebootIo) -> crate::Result<()> {
    if !job.active() {
        return Ok(());
    }
    let mut check = io.check()?;
    if !check.allowed {
        job.apply(MaintInput::Failed("reboot_check_refused".into()), io.now());
        return Ok(());
    }
    let snapshot = io.snapshot()?;
    let now = snapshot.read_at;
    let effects = job.apply(MaintInput::Start(snapshot), now);
    if !effects.contains(&MaintEffect::Hold) {
        job.apply(
            MaintInput::Failed("reboot_confirmation_changed".into()),
            io.now(),
        );
        return Ok(());
    }
    let Some(hold) = maintenance::hold_for_op_until(&job.status().host_id, &|| !job.active())
    else {
        return Ok(());
    };
    {
        let mut state = job
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.maintenance.phase == Phase::Cancelled {
            drop(state);
            drop(hold);
            return Ok(());
        }
        state.hold = Some(hold);
    }
    // Always capture after the permit wait; never reuse Start's snapshot.
    let snapshot = io.snapshot()?;
    let now = snapshot.read_at;
    let mut effects = job.apply(MaintInput::Drained(snapshot), now);
    loop {
        if !job.active() {
            return Ok(());
        }
        if effects.contains(&MaintEffect::AskAgain) {
            super::gate::ops_log(&job.status().host_id, None, "reboot", "ask_again");
        }
        if effects.contains(&MaintEffect::Send) {
            break;
        }
        io.wait(job, WAIT_INTERVAL);
        if !job.active() {
            return Ok(());
        }
        let snapshot = io.snapshot()?;
        let now = snapshot.read_at;
        effects = job.apply(MaintInput::Tick(snapshot), now);
    }
    let Some(before) = io.boot(CHECK_TIMEOUT)? else {
        job.apply(MaintInput::Failed("reboot_boot_unknown".into()), io.now());
        return Ok(());
    };
    if io.age_ms().saturating_sub(check.checked_at_ms) > CHECK_MAX_AGE_MS
        || matches!(job.status().mode, WaitMode::AfterTurns { .. })
    {
        check = io.check()?;
    }
    if !check.allowed || io.age_ms().saturating_sub(check.checked_at_ms) > CHECK_MAX_AGE_MS {
        job.apply(MaintInput::Failed("reboot_check_refused".into()), io.now());
        return Ok(());
    }
    loop {
        match io.send(job, &check)? {
            SendOutcome::Cancelled => return Ok(()),
            SendOutcome::Stale => {
                // No process started: release the slot, refresh T13, then re-enter the gate.
                if !job.active() {
                    return Ok(());
                }
                check = io.check()?;
                if !check.allowed
                    || io.age_ms().saturating_sub(check.checked_at_ms) > CHECK_MAX_AGE_MS
                {
                    job.apply(MaintInput::Failed("reboot_check_refused".into()), io.now());
                    return Ok(());
                }
            }
            SendOutcome::Sent(code) => {
                if !matches!(code, None | Some(0)) && code != Some(SSH_DISCONNECTED) {
                    job.apply(MaintInput::Failed("reboot_send_refused".into()), io.now());
                    return Ok(());
                }
                break;
            }
        }
    }
    let sent = job
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .send_started
        .expect("admitted send");
    job.apply(MaintInput::Sent, sent);
    let mut next_read = sent + FOLLOW_INTERVAL;
    let deadline = sent + NOT_BACK_AFTER;
    while job.active() {
        let mark = next_read.min(deadline);
        let mut now = io.now();
        while job.active() && now < mark {
            io.wait(job, mark.saturating_duration_since(now));
            now = io.now();
        }
        if !job.active() {
            break;
        }
        // A deadline concludes only from a read that STARTED at or after it; a read that started earlier and
        // returned late schedules one more. The start is taken before the gate wait, so it is never later than the
        // real spawn.
        let started = now;
        let past_three = started >= sent + NOT_REBOOTED_AFTER;
        let past_ten = started >= deadline;
        // The 3-minute boundary caps a read even when the previous sample was offline; the read after 10 minutes
        // gets a full budget.
        let read_deadline = if past_ten {
            started + CHECK_TIMEOUT
        } else if past_three {
            deadline
        } else {
            sent + NOT_REBOOTED_AFTER
        };
        let budget = CHECK_TIMEOUT.min(read_deadline.saturating_duration_since(started));
        let boot = io.boot(budget).ok().flatten();
        let now = io.now();
        job.apply(
            MaintInput::Tick(WorkSnapshot {
                working: vec![],
                frozen: vec![],
                read_at: now,
            }),
            now,
        );
        if !job.active() {
            break;
        }
        match boot {
            Some(linux) if linux != before => {
                job.back(now, || io.back(&linux));
                break;
            }
            Some(_) if past_three => {
                job.apply(MaintInput::NotRebooted, now);
                break;
            }
            _ if past_ten => {
                job.apply(MaintInput::NotBack, now);
                break;
            }
            _ => {}
        }
        // Skip missed marks instead of overlapping reads or accumulating a backlog.
        next_read += FOLLOW_INTERVAL;
        while next_read < now {
            next_read += FOLLOW_INTERVAL;
        }
    }
    Ok(())
}

struct CoreRebootIo {
    host: Host,
    sessions: Arc<crate::sessions::SessionService>,
    db: Arc<crate::db::Db>,
    job: Option<std::sync::Weak<RunJob>>,
    tmux: fn(&Host, &str) -> Option<bool>,
}
impl CoreRebootIo {
    fn send_with(
        &self,
        job: &RunJob,
        check: &RebootCheck,
        gate: &HostGate,
        admitted: impl FnOnce(),
        clock: impl Fn() -> (Instant, u64),
        spawn: impl FnOnce(std::process::Command) -> std::io::Result<std::process::Child>,
    ) -> crate::Result<SendOutcome> {
        let (program, args) = reboot_argv(&self.host, check.permission)?;
        let mut command = crate::proc::cmd(program);
        command.args(args).stdin(std::process::Stdio::null());
        let mut skipped = SendOutcome::Cancelled;
        let result = gate.run_if_guarded_with_code(
            &self.host.id,
            admitted,
            || match job.admit_send(check.checked_at_ms, || clock().1) {
                Err(outcome) => {
                    skipped = outcome;
                    None
                }
                Ok(guard) => Some(guard),
            },
            |guard| {
                guard.send_started = Some(clock().0);
                crate::hosts::gate::ops_log(&guard.maintenance.host_id, None, "reboot", "sending");
            },
            command,
            CHECK_TIMEOUT,
            spawn,
        )?;
        Ok(result.map_or(skipped, |(_, code)| SendOutcome::Sent(code)))
    }
}
impl RebootIo for CoreRebootIo {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn age_ms(&self) -> u64 {
        monotonic_ms()
    }
    fn snapshot(&mut self) -> crate::Result<WorkSnapshot> {
        let sessions = self.sessions.list()?;
        let leads: std::collections::HashSet<_> = sessions
            .iter()
            .filter(|s| s.host_id == self.host.id && s.team == Some(crate::model::TeamRole::Lead))
            .map(|s| s.id.as_str())
            .collect();
        let mut working = vec![];
        for s in &sessions {
            let belongs = s.host_id == self.host.id
                || matches!(&s.team, Some(crate::model::TeamRole::Worker { lead_id }) if leads.contains(lead_id.as_str()));
            if !belongs {
                continue;
            }
            if matches!(
                s.state,
                SessionState::Starting
                    | SessionState::Working
                    | SessionState::NeedsPermission
                    | SessionState::Sleeping
                    | SessionState::Disconnected
            ) {
                working.push(s.id.clone());
            }
        }
        // Queued deliveries are held, not running turns: waiting on them would
        // deadlock maintenance because the hold deliberately prevents their start.
        working.sort();
        working.dedup();
        Ok(WorkSnapshot {
            working,
            frozen: vec![],
            read_at: self.now(),
        })
    }
    fn check(&mut self) -> crate::Result<RebootCheck> {
        Ok(reboot_check_with(
            &self.host,
            &self.sessions.list()?,
            |command, priority| {
                if self
                    .job
                    .as_ref()
                    .and_then(std::sync::Weak::upgrade)
                    .is_some_and(|job| !job.active())
                {
                    return Ok(None);
                }
                HostGate::global().run_with_code(
                    &self.host.id,
                    priority,
                    None,
                    command,
                    CHECK_TIMEOUT,
                )
            },
        ))
    }
    fn boot(&mut self, budget: Duration) -> crate::Result<Option<String>> {
        let _deadline = super::gate::CommandDeadline::new(budget);
        Ok(super::health::read_now(&self.host)?
            .and_then(|h| h.boot_id)
            .and_then(|s| super::boot::parse_linux_boot_id(&s)))
    }
    fn send(&mut self, job: &RunJob, check: &RebootCheck) -> crate::Result<SendOutcome> {
        self.send_with(
            job,
            check,
            HostGate::global(),
            || {},
            || (self.now(), self.age_ms()),
            |mut command| command.spawn(),
        )
    }
    fn back(&mut self, linux: &str) -> crate::Result<()> {
        crate::recovery::RecoveryService::new(self.db.clone()).detect_rebooted_host(
            &self.host,
            &super::boot::BootId {
                windows: None,
                linux: Some(linux.into()),
            },
            &mut self.tmux,
        )
    }
    fn wait(&mut self, job: &RunJob, duration: Duration) {
        let state = job
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(
            state.maintenance.phase,
            Phase::Waiting | Phase::Sending | Phase::Following
        ) && !state.stop_follow
        {
            drop(
                job.wake
                    .wait_timeout(state, duration)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RebootPermission {
    Root,
    Sudo,
    SudoNeedsPassword,
    Denied,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DirtyWorktree {
    pub session_id: Option<String>,
    pub path: String,
    pub uncommitted: u32,
    pub not_on_remote: Option<u32>,
    /// Set when `git status` was not run here because Git could run a configured
    /// filter or fsmonitor program: a warning, and `uncommitted` is then not a clean 0.
    pub status_skipped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RebootCheck {
    pub host_id: String,
    pub allowed: bool,
    pub reason: Option<String>,
    pub permission: RebootPermission,
    pub sudoers_hint: Option<String>,
    pub sessions: Vec<String>,
    pub working: Vec<String>,
    pub live_tmux: u32,
    pub dirty: Vec<DirtyWorktree>,
    pub reboot_required: Option<bool>,
    pub updates: Option<u32>,
    pub security_updates: Option<u32>,
    #[ts(type = "number")]
    pub checked_at_ms: u64,
}

pub const REBOOT_CHECK_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "uid=$(id -u) || exit 97\n",
    "user=$(id -un) || exit 97\n",
    "echo @@uid; echo \"$uid\"\n",
    "echo @@user; echo \"$user\"\n",
    "echo @@sudo\n",
    // `sudo -n -l reboot` prints only the path, with no NOPASSWD tag: list the rules.
    "if [ \"$uid\" = 0 ]; then code=0; else sudo -n -l 2>&1; code=$?; fi\n",
    "echo; echo @@code; echo \"$code\"; echo @@end\n",
);

// Same Ubuntu file assumptions as health.rs, without its unrelated system/unit reads.
// Empty sections let the existing pure health parser decode just these safety fields.
pub const REBOOT_STATUS_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "echo @@boot; echo @@os; echo @@reboot\n",
    "if [ -r /var/run/reboot-required ]; then echo 1; else echo 0; fi\n",
    "echo; echo @@updates\n",
    "if [ -r /var/lib/update-notifier/updates-available ]; then cat /var/lib/update-notifier/updates-available; else echo @@missing; fi\n",
    "echo; echo @@failed; echo @@df; echo @@end\n",
);

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const REBOOT_PATHS: [&str; 2] = ["/usr/sbin/reboot", "/sbin/reboot"];
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const PASSWORD_REQUIRED: &str = "sudo: a password is required";
// Filters (clean/smudge/process) and fsmonitor are programs Git may run while it reads a worktree.
// `git_argv` always passes `-c core.fsmonitor=false`, so this query always has that one line.
// No backslash: ssh words with one are refused (login shell must be POSIX), hence `[.]`.
const UNSAFE_GIT_CONFIG: &str = "^(filter[.].*|core[.]fsmonitor)$";
const OWN_FSMONITOR_FLAG: &str = "command\tcore.fsmonitor false";

fn probe_sections(stdout: &str) -> Option<(u32, &str, &str, i32)> {
    let text = stdout.trim().strip_prefix("@@uid\n")?;
    let (uid, text) = text.split_once("\n@@user\n")?;
    let (user, text) = text.split_once("\n@@sudo\n")?;
    let (sudo, text) = text
        .strip_prefix("@@code\n")
        .map(|text| ("", text))
        .or_else(|| text.split_once("\n@@code\n"))?;
    let code = text.strip_suffix("\n@@end")?.parse().ok()?;
    if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_digit()) || !valid_user(user) {
        return None;
    }
    Some((uid.parse().ok()?, user, sudo.trim(), code))
}

/// A complete probe frame and a successful transport are required for permission.
/// Passwordless `Sudo` needs a NOPASSWD rule for the reboot path (or ALL) in the rule listing:
/// a successful listing, or the bare path, only proves the right to list.
pub fn parse_sudo_l(stdout: &str, code: Option<i32>) -> RebootPermission {
    if code != Some(0) {
        return RebootPermission::Unknown;
    }
    let Some((uid, _, text, sudo_code)) = probe_sections(stdout) else {
        return RebootPermission::Unknown;
    };
    if uid == 0 {
        return if text.is_empty() && sudo_code == 0 {
            RebootPermission::Root
        } else {
            RebootPermission::Unknown
        };
    }
    match sudo_code {
        0 if nopasswd_covers_reboot(text) => RebootPermission::Sudo,
        // Listed without a NOPASSWD rule for reboot, or unreadable: a password is needed.
        0 => RebootPermission::SudoNeedsPassword,
        1 if text == PASSWORD_REQUIRED => RebootPermission::SudoNeedsPassword,
        1 if denied_listing(text) => RebootPermission::Denied,
        _ => RebootPermission::Unknown,
    }
}

/// Reads the rule lines of `sudo -l`: `(runas) [TAG: ]command[, [TAG: ]command]...`, after the
/// "User .. may run the following commands on .." line. As in sudoers, a tag holds for the
/// commands after it and the last rule naming the command (or ALL) decides. Anything it cannot read
/// whole (a line that is not a full rule, a wildcard pattern) could override a grant, so it means "a
/// password is needed"; sudo itself still enforces the real rule when the reboot runs.
fn nopasswd_covers_reboot(listing: &str) -> bool {
    let is_header =
        |l: &&str| l.starts_with("User ") && l.contains(" may run the following commands on ");
    let mut granted = false;
    for rule in listing.lines().skip_while(|l| !is_header(l)).skip(1) {
        if rule.trim().is_empty() {
            continue;
        }
        let Some((runas, commands)) = rule
            .trim_start()
            .strip_prefix('(')
            .and_then(|r| r.split_once(") "))
        else {
            return false;
        };
        let users: Vec<_> = runas
            .split(':')
            .next()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .collect();
        // A negated user list is not read: no grant.
        if runas.contains('!') {
            return false;
        }
        if !(users.contains(&"root") || users.contains(&"ALL")) {
            continue;
        }
        let mut nopasswd = false;
        for mut command in commands.split(", ") {
            while let Some((tag, rest)) = command.split_once(": ").filter(|(tag, _)| {
                !tag.is_empty() && tag.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
            }) {
                match tag {
                    "NOPASSWD" => nopasswd = true,
                    "PASSWD" => nopasswd = false,
                    _ => {}
                }
                command = rest;
            }
            let (negated, command) = command
                .strip_prefix('!')
                .map_or((false, command), |c| (true, c));
            if command == "ALL" || REBOOT_PATHS.contains(&command) {
                granted = nopasswd && !negated;
            } else if !plain_other_command(command) {
                return false;
            }
        }
    }
    granted
}

/// True only for a command the parser can prove does not cover a bare `reboot`: one absolute path
/// to a file (not a folder, no `//` or `/.`, no digest, quote or pattern) whose name is not
/// `reboot`, with or without arguments. ponytail: no sudoers matching; the rest means "needs password".
fn plain_other_command(command: &str) -> bool {
    let path = command.split(' ').next().unwrap_or("");
    path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains("//")
        && !path.contains("/.")
        && !command.contains(['*', '?', '[', ']', '\\', '"', '\'', ':', '(', ')'])
        && path.rsplit('/').next() != Some("reboot")
}

/// Ignore global/system configuration and our own flag (passed exactly once).
/// Repository-controlled or unrecognized output is unsafe.
fn unsafe_git_config(config: &str) -> bool {
    let lines: Vec<_> = config
        .lines()
        .filter(|line| !matches!(line.split_once('\t'), Some(("global" | "system", _))))
        .collect();
    lines.len() > 1 || lines.iter().any(|line| *line != OWN_FSMONITOR_FLAG)
}

fn denied_listing(text: &str) -> bool {
    let Some((user, rest)) = text
        .strip_prefix("Sorry, user ")
        .and_then(|s| s.split_once(" is not allowed to execute '"))
    else {
        return false;
    };
    let Some((path, hostname)) = rest.split_once("' as root on ") else {
        return false;
    };
    let Some(hostname) = hostname.strip_suffix('.') else {
        return false;
    };
    valid_user(user)
        && REBOOT_PATHS.contains(&path)
        && !hostname.is_empty()
        && hostname
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn valid_user(user: &str) -> bool {
    let bytes = user.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || *b == b'_')
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Process-wide monotonic clock shared by the preflight and T15's age rule.
pub fn monotonic_ms() -> u64 {
    static BASE: OnceLock<Instant> = OnceLock::new();
    BASE.get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn check_with(
    host: &Host,
    sessions: &[Session],
    probe: impl FnOnce() -> (String, Option<i32>),
    mut git: impl FnMut(&str, &[&str]) -> Option<String>,
    mut tmux: impl FnMut(&Session) -> bool,
    health: impl FnOnce() -> Option<super::health::HostHealth>,
) -> RebootCheck {
    let mut check = RebootCheck {
        host_id: host.id.clone(),
        allowed: false,
        reason: None,
        permission: RebootPermission::Unknown,
        sudoers_hint: None,
        sessions: vec![],
        working: vec![],
        live_tmux: 0,
        dirty: vec![],
        reboot_required: None,
        updates: None,
        security_updates: None,
        checked_at_ms: monotonic_ms(),
    };
    if host.kind != HostKind::Ssh || !host.enabled {
        check.reason = Some(
            if host.kind != HostKind::Ssh {
                "ssh_only"
            } else {
                "host_disabled"
            }
            .into(),
        );
        return check;
    }
    let (stdout, code) = probe();
    check.permission = parse_sudo_l(&stdout, code);
    check.reason = match check.permission {
        RebootPermission::Root | RebootPermission::Sudo => None,
        RebootPermission::SudoNeedsPassword => Some("sudo_needs_password".into()),
        RebootPermission::Denied => Some("permission_denied".into()),
        RebootPermission::Unknown => Some("permission_unknown".into()),
    };
    if code == Some(0) && check.permission != RebootPermission::Root {
        check.sudoers_hint = probe_sections(&stdout).and_then(|(_, user, _, _)| {
            valid_user(user).then(|| format!("{user} ALL=(root) NOPASSWD: /usr/sbin/reboot"))
        });
    }
    for s in sessions.iter().filter(|s| s.host_id == host.id) {
        check.sessions.push(s.id.clone());
        if s.state == SessionState::Working {
            check.working.push(s.id.clone());
        }
        if tmux(s) {
            check.live_tmux += 1;
        }
        let Some(worktree) = &s.worktree else {
            continue;
        };
        if check.dirty.iter().any(|d| d.path == worktree.path) {
            continue;
        }
        // Status can run a configured filter or fsmonitor program on the host: never run it
        // when one is configured, or when the query itself failed.
        // ponytail: query and status are two git calls. A filter written to the repo's config in
        // between needs write access to it as the same user, who can already run any program
        // there, so the window is accepted (CEO ruling 22/11); one call would need git ≥ 2.40
        // `--attr-source`, newer than Ubuntu 22.04's git.
        let config = git(
            &worktree.path,
            &["config", "--show-scope", "--get-regexp", UNSAFE_GIT_CONFIG],
        );
        let skipped = config.as_deref().is_some_and(unsafe_git_config);
        let status = config
            .filter(|_| !skipped)
            .and_then(|_| git(&worktree.path, &["status", "--porcelain=v2"]));
        // The interface has no unknown uncommitted count: refuse a partial check.
        if status.is_none() && !skipped && check.reason.is_none() {
            check.reason = Some("git_status_failed".into());
        }
        let uncommitted = status
            .as_deref()
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                ["1 ", "2 ", "u ", "? "]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
            })
            .count() as u32;
        let not_on_remote = git(
            &worktree.path,
            &["rev-list", "--count", "HEAD", "--not", "--remotes"],
        )
        .and_then(|s| s.trim().parse().ok());
        check.dirty.push(DirtyWorktree {
            session_id: Some(s.id.clone()),
            path: worktree.path.clone(),
            uncommitted,
            not_on_remote,
            status_skipped: skipped.then(|| "git_config_unsafe".into()),
        });
    }
    if let Some(health) = health() {
        check.reboot_required = health.reboot_required;
        check.updates = health.updates;
        check.security_updates = health.security_updates;
    }
    check.allowed = check.reason.is_none();
    check
}

/// The transport seam sees every argv built by the production preflight.
fn reboot_check_with(
    host: &Host,
    sessions: &[Session],
    send: impl FnMut(
        std::process::Command,
        Priority,
    ) -> crate::Result<Option<(crate::proc::Captured, Option<i32>)>>,
) -> RebootCheck {
    let send = RefCell::new(send);
    let run = |argv: crate::Result<(std::path::PathBuf, Vec<std::ffi::OsString>)>| {
        let (program, args) = argv.ok()?;
        let mut command = crate::proc::cmd(program);
        command.args(args).stdin(std::process::Stdio::null());
        send.borrow_mut()(command, Priority::User).ok().flatten()
    };
    check_with(
        host,
        sessions,
        || match run(host_argv(
            host,
            None,
            "sh",
            &["-c", REBOOT_CHECK_SCRIPT, "sh"],
        )) {
            Some((captured, code)) => (captured.stdout, code),
            _ => (String::new(), None),
        },
        |path, args| {
            // Only reboot preflight suppresses optional index writes and hooks;
            // the shared builder still supplies core.fsmonitor=false.
            let args = [
                ["--no-optional-locks", "-c", "core.hooksPath=/dev/null"].as_slice(),
                args,
            ]
            .concat();
            let argv = crate::git::Runner::Host(host.clone())
                .git_argv(Path::new(path), &args)
                .map_err(crate::CoreError::from);
            run(argv)
                .filter(|(_, code)| *code == Some(0))
                .map(|(captured, _)| captured.stdout)
        },
        |s| {
            if s.mode != SessionMode::Terminal || s.worktree.is_none() {
                return false;
            }
            let Ok(id) = uuid::Uuid::parse_str(&s.id) else {
                return false;
            };
            if id.hyphenated().to_string() != s.id {
                return false;
            }
            let socket = format!("ac-{}", s.id);
            let target = format!("=ac-{}", &id.simple().to_string()[24..]);
            run(host_argv(
                host,
                None,
                "tmux",
                &["-L", &socket, "has-session", "-t", &target],
            ))
            .is_some_and(|(_, code)| code == Some(0))
        },
        || {
            run(host_argv(
                host,
                None,
                "sh",
                &["-c", REBOOT_STATUS_SCRIPT, "sh"],
            ))
            .filter(|(_, code)| *code == Some(0))
            .and_then(|(captured, _)| super::health::parse_health(&captured.stdout))
        },
    )
}

impl crate::Core {
    pub fn reboot_start(
        &self,
        host_id: String,
        typed_name: String,
        mode: WaitMode,
    ) -> crate::Result<Maintenance> {
        let host = self.hosts.get(&host_id)?;
        validate_start(&host, &typed_name, &mode)?;
        let mut io = CoreRebootIo {
            host,
            sessions: self.sessions.clone(),
            db: self.db.clone(),
            job: None,
            tmux: crate::recovery::has_session,
        };
        let snapshot = io.snapshot()?;
        if matches!(mode, WaitMode::Now { confirmed_cut } if confirmed_cut != snapshot.working.len() as u32)
        {
            return Err(crate::CoreError::Invalid(
                "reboot_confirmation_changed".into(),
            ));
        }
        let mut threads = self
            .reboots
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Reap completed workers before storing the next one.
        let mut at = 0;
        while at < threads.len() {
            if threads[at].is_finished() {
                let _ = threads.swap_remove(at).join();
            } else {
                at += 1;
            }
        }
        let initial = Maintenance::new(host_id, mode, snapshot.working, snapshot.read_at);
        let job = self.reboots.reserve(initial.clone())?;
        io.job = Some(Arc::downgrade(&job));
        let run = job.clone();
        match std::thread::Builder::new()
            .name("host-reboot".into())
            .spawn(move || run_reboot(&run, &mut io))
        {
            Ok(thread) => threads.push(thread),
            Err(error) => {
                job.apply(
                    MaintInput::Failed("reboot_thread_failed".into()),
                    Instant::now(),
                );
                job.state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .finished = true;
                return Err(error.into());
            }
        }
        Ok(initial)
    }
    pub fn reboot_cancel(&self, host_id: String) -> crate::Result<()> {
        let job = self
            .reboots
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .1
            .get(&host_id)
            .cloned();
        if let Some(job) = job {
            job.cancel();
        }
        Ok(())
    }
    pub fn reboot_status(&self, host_id: String) -> crate::Result<Option<Maintenance>> {
        Ok(self
            .reboots
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .1
            .get(&host_id)
            .map(|job| job.status()))
    }
    pub fn reboot_check(&self, host_id: String) -> crate::Result<RebootCheck> {
        let host = self.hosts.get(&host_id)?;
        let sessions = self.sessions.list()?;
        Ok(reboot_check_with(&host, &sessions, |command, priority| {
            HostGate::global().run_with_code(&host.id, priority, None, command, CHECK_TIMEOUT)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HostKind, SessionState};

    // S-UB-7, S-UB-8: production command construction, gate and spawn arbitration.
    #[test]
    fn production_cancel_and_shutdown_at_spawn_boundary() {
        for shutdown in [false, true] {
            for cancel_before_spawn in [false, true] {
                let io = core_io_fixture();
                let runs = RebootRuns::default();
                let job = runs
                    .reserve(Maintenance::new(
                        io.host.id.clone(),
                        WaitMode::Now { confirmed_cut: 0 },
                        vec![],
                        io.now(),
                    ))
                    .unwrap();
                job.state.lock().unwrap().maintenance.phase = Phase::Sending;
                let mut fake = FakeRun::new(&[], 5);
                let mut check = fake.check().unwrap();
                check.checked_at_ms = 0;
                let now = Instant::now();
                let mut spawns = 0;
                let result = io
                    .send_with(
                        &job,
                        &check,
                        &HostGate::default(),
                        || {
                            if cancel_before_spawn {
                                if shutdown {
                                    runs.shutdown();
                                } else {
                                    job.cancel();
                                }
                            }
                        },
                        || (now, 0),
                        |_| {
                            assert!(job.state.try_lock().is_err(), "job guard must span spawn");
                            spawns += 1;
                            let mut harmless = crate::proc::cmd("cmd.exe");
                            harmless.args(["/D", "/C", "exit", "0"]);
                            harmless
                                .stdout(std::process::Stdio::piped())
                                .stderr(std::process::Stdio::piped());
                            harmless.spawn()
                        },
                    )
                    .unwrap();
                if cancel_before_spawn {
                    assert!(matches!(result, SendOutcome::Cancelled));
                    assert_eq!(spawns, 0);
                    assert!(job.state.lock().unwrap().send_started.is_none());
                    assert_eq!(job.status().phase, Phase::Cancelled);
                } else {
                    assert!(matches!(result, SendOutcome::Sent(Some(0))));
                    assert_eq!(spawns, 1);
                    assert_eq!(job.state.lock().unwrap().send_started, Some(now));
                    if shutdown {
                        runs.shutdown();
                    } else {
                        job.cancel();
                    }
                    assert_eq!(job.status().error.as_deref(), Some("reboot_already_sent"));
                    assert!(matches!(
                        io.send_with(
                            &job,
                            &check,
                            &HostGate::default(),
                            || {},
                            || (now, 0),
                            |_| panic!("must never retry")
                        )
                        .unwrap(),
                        SendOutcome::Cancelled
                    ));
                }
            }
        }
    }

    // S-UB-7: admission and even the final decision are not evidence of a spawn.
    #[test]
    fn production_failed_or_expired_spawn_is_not_sent() {
        for expire in [false, true] {
            let io = core_io_fixture();
            let job = RunJob::new(Maintenance::new(
                io.host.id.clone(),
                WaitMode::Now { confirmed_cut: 0 },
                vec![],
                io.now(),
            ));
            job.state.lock().unwrap().maintenance.phase = Phase::Sending;
            let mut fake = FakeRun::new(&[], 5);
            let check = fake.check().unwrap();
            let result = io.send_with(
                &job,
                &check,
                &HostGate::default(),
                || {},
                || {
                    if expire {
                        std::mem::forget(super::super::gate::CommandDeadline::new(Duration::ZERO));
                    }
                    (io.now(), 0)
                },
                |_| {
                    assert!(!expire, "expiry after decision must not spawn");
                    Err(std::io::Error::other("injected spawn failure"))
                },
            );
            assert!(result.is_err());
            assert!(job.state.lock().unwrap().send_started.is_none());
            job.cancel();
            assert_eq!(job.status().phase, Phase::Cancelled);
            assert!(job.status().error.is_none());
        }
    }

    // S-UB-7, S-UB-8: cancellation must acquire the job lock while capture still waits.
    #[test]
    fn production_cancel_after_spawn_does_not_wait_for_output() {
        for shutdown in [false, true] {
            let io = core_io_fixture();
            let runs = Arc::new(RebootRuns::default());
            let job = runs
                .reserve(Maintenance::new(
                    io.host.id.clone(),
                    WaitMode::Now { confirmed_cut: 0 },
                    vec![],
                    io.now(),
                ))
                .unwrap();
            job.state.lock().unwrap().maintenance.phase = Phase::Sending;
            let mut fake = FakeRun::new(&[], 5);
            let check = fake.check().unwrap();
            let dir = tempfile::TempDir::new().unwrap();
            let release = dir.path().join("release");
            let (spawned, got) = std::sync::mpsc::channel();
            let other = job.clone();
            let other_runs = runs.clone();
            let marker = release.clone();
            let cancel = std::thread::spawn(move || {
                got.recv_timeout(Duration::from_secs(5)).unwrap();
                if shutdown {
                    other_runs.shutdown();
                } else {
                    other.cancel();
                }
                assert_eq!(other.status().error.as_deref(), Some("reboot_already_sent"));
                std::fs::write(marker, "release").unwrap();
            });
            let result = io
                .send_with(
                    &job,
                    &check,
                    &HostGate::default(),
                    || {},
                    || (io.now(), 0),
                    |_| {
                        let mut command = crate::proc::cmd(std::env::current_exe().unwrap());
                        command
                            .args([
                                "--exact",
                                "hosts::reboot::tests::reboot_spawn_wait_fixture",
                                "--nocapture",
                            ])
                            .env("AC_REBOOT_SPAWN_RELEASE", &release)
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped());
                        let child = command.spawn()?;
                        spawned.send(()).unwrap();
                        Ok(child)
                    },
                )
                .unwrap();
            cancel.join().unwrap();
            assert!(matches!(result, SendOutcome::Sent(Some(0))));
            assert!(matches!(
                io.send_with(
                    &job,
                    &check,
                    &HostGate::default(),
                    || {},
                    || (io.now(), 0),
                    |_| panic!("must never retry")
                )
                .unwrap(),
                SendOutcome::Cancelled
            ));
        }
    }

    #[test]
    fn reboot_spawn_wait_fixture() {
        let Some(marker) = std::env::var_os("AC_REBOOT_SPAWN_RELEASE") else {
            return;
        };
        let marker = std::path::PathBuf::from(marker);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !marker.exists() {
            assert!(
                Instant::now() < deadline,
                "guard held while waiting for process output"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn core_io_fixture() -> CoreRebootIo {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
            INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','.','main');
            INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1);
            INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path) VALUES ('wt','r','/srv/work','b','main','now','/srv/repo');
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id) VALUES
            ('019a9c20-1234-7000-8000-000000000001','p','wt','ssh:demo','demo','otter','claude','terminal','needs_permission','now','now','-/old');").unwrap();
        let sink = Arc::new(crate::events::NullSink);
        let sessions = crate::sessions::SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
            Arc::new(crate::settings::SettingsService::new(
                db.clone(),
                sink.clone(),
            )),
            Arc::new(crate::projects::ProjectService::new(db.clone(), sink)),
        );
        CoreRebootIo {
            host: crate::hosts::HostService::new(db.clone())
                .get("ssh:demo")
                .unwrap(),
            sessions,
            db,
            job: None,
            tmux: |_, _| Some(false),
        }
    }

    // S-UB-8
    #[test]
    fn permission_blocked_team_turn_counts_as_working() {
        let mut io = core_io_fixture();
        io.db
            .conn()
            .execute_batch("UPDATE sessions SET team_role='lead';")
            .unwrap();
        assert_eq!(
            io.snapshot().unwrap().working,
            ["019a9c20-1234-7000-8000-000000000001"]
        );
    }

    // S-UB-7, S-UB-8: all I/O and time are injected; never contact a host.
    struct FakeRun {
        now: Instant,
        wall: std::time::SystemTime,
        reads: std::collections::VecDeque<Option<String>>,
        elapsed: u64,
        checks: usize,
        sends: usize,
        lost: usize,
        code: Option<i32>,
        refused: bool,
        refuse_refresh: bool,
        cancel_wait: bool,
        panic_wait: bool,
        job: Option<Arc<RunJob>>,
        back_error: bool,
        cancel_send: bool,
        read_delay: Duration,
        read_starts: Vec<Instant>,
        clock: Arc<std::sync::atomic::AtomicU64>,
        gate: Option<Arc<HostGate>>,
        core_back: Option<CoreRebootIo>,
        read_budgets: Vec<Duration>,
        /// Added once to the next follow read past its budget (gate or transport slack).
        read_overrun: Duration,
    }
    impl FakeRun {
        fn new(reads: &[Option<&str>], elapsed: u64) -> Self {
            Self {
                now: Instant::now(),
                wall: std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000),
                reads: reads.iter().map(|s| s.map(str::to_owned)).collect(),
                elapsed,
                checks: 0,
                sends: 0,
                lost: 0,
                code: Some(0),
                refused: false,
                refuse_refresh: false,
                cancel_wait: false,
                panic_wait: false,
                job: None,
                back_error: false,
                cancel_send: false,
                read_delay: Duration::ZERO,
                read_starts: vec![],
                clock: Arc::new(std::sync::atomic::AtomicU64::new(61_000)),
                gate: None,
                core_back: None,
                read_budgets: vec![],
                read_overrun: Duration::ZERO,
            }
        }
    }
    impl RebootIo for FakeRun {
        fn now(&self) -> Instant {
            self.now
        }
        fn age_ms(&self) -> u64 {
            self.clock.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn snapshot(&mut self) -> crate::Result<WorkSnapshot> {
            self.now += Duration::from_nanos(1);
            Ok(WorkSnapshot {
                working: vec![],
                frozen: vec![],
                read_at: self.now,
            })
        }
        fn check(&mut self) -> crate::Result<RebootCheck> {
            self.checks += 1;
            let mut c = check_with(
                &host(HostKind::Ssh),
                &[],
                || {
                    (
                        "@@uid\n0\n@@user\nroot\n@@sudo\n\n@@code\n0\n@@end\n".into(),
                        Some(0),
                    )
                },
                |_, _| None,
                |_| false,
                || None,
            );
            c.allowed = !(self.refused || self.refuse_refresh && self.checks > 1);
            c.checked_at_ms = if self.checks > 1 { self.age_ms() } else { 0 };
            c.sudoers_hint = Some("fake-secret-key".into());
            c.dirty.push(DirtyWorktree {
                session_id: None,
                path: "fake-secret-path".into(),
                uncommitted: 1,
                not_on_remote: None,
                status_skipped: Some("fake-secret-output".into()),
            });
            Ok(c)
        }
        fn boot(&mut self, budget: Duration) -> crate::Result<Option<String>> {
            assert!(
                self.read_starts.len() < 130,
                "follow ignored the injected monotonic deadline"
            );
            self.read_starts.push(self.now);
            self.read_budgets.push(budget);
            if self.read_starts.len() > 1 {
                self.now += self.read_delay.min(budget);
                self.now += std::mem::take(&mut self.read_overrun);
                if self.read_delay > budget {
                    return Ok(None);
                }
            }
            Ok(self.reads.pop_front().flatten())
        }
        fn send(&mut self, job: &RunJob, check: &RebootCheck) -> crate::Result<SendOutcome> {
            let gate = self.gate.clone().unwrap_or_default();
            Ok(gate
                .run_with(&job.status().host_id, Priority::User, None, || {
                    let mut guard = match job.admit_send(check.checked_at_ms, || self.age_ms()) {
                        Ok(guard) => guard,
                        Err(outcome) => return outcome,
                    };
                    guard.send_started = Some(self.now());
                    crate::hosts::gate::ops_log(
                        &guard.maintenance.host_id,
                        None,
                        "reboot",
                        "sending",
                    );
                    drop(guard);
                    assert_eq!(check.permission, RebootPermission::Root);
                    self.sends += 1;
                    if self.cancel_send {
                        job.cancel();
                    }
                    SendOutcome::Sent(self.code)
                })
                .unwrap())
        }
        fn back(&mut self, linux: &str) -> crate::Result<()> {
            if let Some(job) = self.job.as_ref().filter(|_| self.back_error) {
                assert!(
                    maintenance::held(&job.status().host_id),
                    "hold released before T06"
                );
                job.cancel();
                assert_eq!(job.status().phase, Phase::Back, "Back already won");
            }
            self.lost += 1;
            if self.back_error && self.core_back.is_none() {
                return Err(crate::CoreError::Process("fake-secret-output".into()));
            }
            if let Some(core) = &mut self.core_back {
                core.back(linux)?;
            }
            Ok(())
        }
        fn wait(&mut self, job: &RunJob, duration: Duration) {
            assert!(!self.panic_wait, "injected transport panic");
            if self.cancel_wait {
                job.cancel();
            }
            self.now += if self.elapsed == 5 {
                duration
            } else {
                Duration::from_secs(self.elapsed)
            };
        }
    }
    fn run_fake(io: &mut FakeRun) -> std::sync::Arc<RunJob> {
        let job = RunJob::new(Maintenance::new(
            format!("test:{}", uuid::Uuid::new_v4()),
            WaitMode::Now { confirmed_cut: 0 },
            vec![],
            io.now,
        ));
        io.job = Some(job.clone());
        run_reboot(&job, io);
        job
    }
    // S-UB-7
    #[test]
    fn typed_name_must_match_exactly() {
        let h = host(HostKind::Ssh);
        for name in ["demo", "Demo!", "", "Demo\nextra"] {
            assert!(validate_start(&h, name, &WaitMode::default()).is_err());
        }
        assert!(validate_start(&h, "  Demo  ", &WaitMode::default()).is_ok());
    }
    // S-UB-7
    #[test]
    fn stale_check_redone_before_send() {
        let mut io = FakeRun::new(&[Some("old"), Some("new")], 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!((io.checks, io.sends), (2, 1));
        let mut io = FakeRun::new(&[], 5);
        io.refused = true;
        assert_eq!(run_fake(&mut io).status().phase, Phase::Failed);
        assert_eq!(io.sends, 0);
        let mut io = FakeRun::new(&[Some("old")], 5);
        io.refuse_refresh = true;
        let job = run_fake(&mut io);
        assert_eq!(job.status().phase, Phase::Failed);
        assert_eq!((io.checks, io.sends), (2, 0));
        assert!(!maintenance::held(&job.status().host_id));
    }
    // S-UB-7
    #[test]
    fn sudo_n_reboot_argv() {
        for (permission, expected) in [
            (RebootPermission::Root, vec!["reboot"]),
            (RebootPermission::Sudo, vec!["sudo", "-n", "reboot"]),
        ] {
            let (program, args) = reboot_argv(&host(HostKind::Ssh), permission).unwrap();
            let (want_program, want_args) =
                host_argv(&host(HostKind::Ssh), None, expected[0], &expected[1..]).unwrap();
            assert!(program == want_program && args == want_args);
        }
        assert!(reboot_argv(&host(HostKind::Ssh), RebootPermission::Unknown).is_err());
    }
    // S-UB-7
    #[test]
    fn connection_drop_after_send_is_expected() {
        for code in [Some(255), None] {
            let mut io = FakeRun::new(&[Some("old"), Some("new")], 5);
            io.code = code;
            assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
            assert_eq!(io.sends, 1);
        }
    }
    // S-UB-7
    #[test]
    fn follow_until_linux_boot_changes() {
        let mut io = FakeRun::new(&[Some("old"), Some("old"), Some("new")], 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!(io.sends, 1);
    }
    // S-UB-7
    #[test]
    fn same_boot_after_3min_not_rebooted() {
        let mut io = FakeRun::new(&[Some("old"); 37], 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::NotRebooted);
        assert_eq!(io.lost, 0);
        assert_eq!(io.read_starts.len(), 37);
    }
    // S-UB-7
    #[test]
    fn boot_changes_at_three_minute_mark() {
        let mut reads = vec![Some("old"); 36];
        reads.push(Some("new"));
        let mut io = FakeRun::new(&reads, 5);
        io.core_back = Some(core_io_fixture());
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!(io.read_starts.len(), 37);
        assert_eq!(io.lost, 1);
        assert_eq!(
            crate::recovery::RecoveryService::new(io.core_back.as_ref().unwrap().db.clone())
                .lost_list()
                .unwrap()
                .len(),
            1
        );
    }

    // S-UB-7: neither absent samples nor an unanswered boundary read confirm the old boot.
    #[test]
    fn no_answer_at_three_minute_mark_keeps_following() {
        let mut reads = vec![Some("old"); 36];
        reads.extend([None, Some("new")]);
        let mut io = FakeRun::new(&reads, 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!(io.read_starts.len(), 38);
        let mut io = FakeRun::new(&[Some("old"), Some("new")], 180);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!(io.read_starts.len(), 2);
    }
    // S-UB-7
    #[test]
    fn not_back_after_10min() {
        let mut io = FakeRun::new(&[Some("old"), None], 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::NotBack);
        assert_eq!(io.lost, 0);
    }
    // S-UB-7
    #[test]
    fn offline_mid_reboot_keeps_waiting() {
        let mut io = FakeRun::new(&[Some("old"), None, None, Some("new")], 5);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        assert_eq!(io.sends, 1);
    }
    // S-UB-7
    #[test]
    fn follow_uses_monotonic_clock() {
        let mut io = FakeRun::new(&[Some("old"); 37], 5);
        // Skew wall time independently; advancing the monotonic fake never writes it.
        io.wall -= Duration::from_secs(3600);
        let wall = io.wall;
        let monotonic = io.now;
        let job = run_fake(&mut io);
        assert_eq!(job.status().phase, Phase::NotRebooted);
        assert_eq!(job.status().since_send_s, Some(180));
        assert_eq!(io.wall, wall);
        assert_eq!(io.read_starts.len(), 37);
        assert!(io.now.duration_since(monotonic) >= NOT_REBOOTED_AFTER);
    }

    // S-UB-7, S-UB-8
    #[test]
    fn cancel_can_win_while_send_waits_for_gate() {
        for shutdown in [false, true] {
            with_busy_gate(|gate, host_id, releases| {
                let runs = Arc::new(RebootRuns::default());
                let mut io = FakeRun::new(&[Some("old")], 5);
                io.gate = Some(gate.clone());
                let job = runs
                    .reserve(Maintenance::new(
                        host_id.clone(),
                        WaitMode::Now { confirmed_cut: 0 },
                        vec![],
                        io.now,
                    ))
                    .unwrap();
                let runner = job.clone();
                let (sent, got) = std::sync::mpsc::channel();
                runs.threads
                    .lock()
                    .unwrap()
                    .push(std::thread::spawn(move || {
                        run_reboot(&runner, &mut io);
                        sent.send(io.sends).unwrap();
                    }));
                wait_queued(&gate, &host_id);
                let other = job.clone();
                let cancel = std::thread::spawn(move || {
                    if shutdown {
                        runs.shutdown();
                    } else {
                        other.cancel();
                    }
                });
                let deadline = Instant::now() + Duration::from_secs(2);
                let cancelled = loop {
                    if job
                        .state
                        .try_lock()
                        .is_ok_and(|s| s.maintenance.phase == Phase::Cancelled)
                    {
                        break true;
                    }
                    if Instant::now() >= deadline {
                        break false;
                    }
                    std::thread::yield_now();
                };
                releases.clear();
                cancel.join().unwrap();
                assert!(cancelled, "job.state held across gate wait");
                assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), 0);
            });
        }
    }

    // S-UB-7
    #[test]
    fn stale_check_after_gate_admission_is_redone() {
        with_busy_gate(|gate, host_id, releases| {
            let mut io = FakeRun::new(&[Some("old"), Some("new")], 5);
            io.gate = Some(gate.clone());
            io.clock.store(59_000, std::sync::atomic::Ordering::SeqCst);
            let clock = io.clock.clone();
            let job = RunJob::new(Maintenance::new(
                host_id.clone(),
                WaitMode::Now { confirmed_cut: 0 },
                vec![],
                io.now,
            ));
            let runner = std::thread::spawn(move || {
                run_reboot(&job, &mut io);
                (io.checks, io.sends)
            });
            wait_queued(&gate, &host_id);
            clock.store(61_000, std::sync::atomic::Ordering::SeqCst);
            releases.clear();
            assert_eq!(runner.join().unwrap(), (2, 1));
        });
    }

    fn wait_queued(gate: &HostGate, host_id: &str) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while gate.users(host_id) != 1 {
            assert!(Instant::now() < deadline, "send did not queue");
            std::thread::yield_now();
        }
    }

    fn with_busy_gate(
        test: impl FnOnce(Arc<HostGate>, String, &mut Vec<std::sync::mpsc::Sender<()>>),
    ) {
        let gate = Arc::new(HostGate::default());
        let host_id = format!("test:{}", uuid::Uuid::new_v4());
        std::thread::scope(|scope| {
            let mut releases = vec![];
            for _ in 0..4 {
                let (release, wait) = std::sync::mpsc::channel();
                let (started, ready) = std::sync::mpsc::channel();
                let gate = gate.clone();
                let host_id = host_id.clone();
                releases.push(release);
                scope.spawn(move || {
                    gate.run_with(&host_id, Priority::User, None, || {
                        started.send(()).unwrap();
                        let _ = wait.recv_timeout(Duration::from_secs(5));
                    })
                });
                ready.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            test(gate, host_id, &mut releases);
        });
    }

    // S-UB-7, S-UB-8
    #[test]
    fn cancel_between_boot_read_and_back_skips_lost_detection() {
        let mut io = FakeRun::new(&[Some("new")], 5);
        let mut maintenance = Maintenance::new(
            format!("test:{}", uuid::Uuid::new_v4()),
            WaitMode::Now { confirmed_cut: 0 },
            vec![],
            io.now,
        );
        maintenance.phase = Phase::Following;
        let job = RunJob::new(maintenance);
        job.state.lock().unwrap().send_started = Some(io.now);
        let boot = io.boot(CHECK_TIMEOUT).unwrap().unwrap();
        assert!(job.active());
        // Cancel lands after the runner's active check, immediately before the Back transition.
        job.cancel();
        job.back(io.now(), || io.back(&boot));
        assert_eq!(io.lost, 0);
    }

    // S-UB-7, S-UB-8
    #[test]
    fn back_keeps_hold_until_lost_detection_and_reports_error() {
        let mut io = FakeRun::new(&[Some("old"), Some("new")], 5);
        io.back_error = true;
        let core = core_io_fixture();
        core.db.conn().execute_batch("CREATE TRIGGER fail_lost BEFORE UPDATE OF lost_reason ON sessions BEGIN SELECT RAISE(ABORT,'fake-secret-output'); END;").unwrap();
        io.core_back = Some(core);
        let job = run_fake(&mut io);
        assert_eq!(job.status().phase, Phase::Failed);
        assert_eq!(
            job.status().error.as_deref(),
            Some("reboot_lost_detection_failed")
        );
        assert!(!maintenance::held(&job.status().host_id));
    }

    // S-UB-7
    #[test]
    fn slow_reads_follow_send_marks_without_overlapping() {
        for (delay, interval) in [(3, 5), (5, 5), (12, 15)] {
            let mut io = FakeRun::new(&[Some("old"), Some("old"), Some("new")], 5);
            io.read_delay = Duration::from_secs(delay);
            run_fake(&mut io);
            assert_eq!(
                io.read_starts[2].duration_since(io.read_starts[1]),
                Duration::from_secs(interval)
            );
        }
    }

    // S-UB-7
    #[test]
    fn slow_reads_cannot_overrun_follow_deadlines() {
        let mut io = FakeRun::new(&[Some("old")], 5);
        io.read_delay = Duration::from_secs(30);
        let job = run_fake(&mut io);
        let sent = job.state.lock().unwrap().send_started.unwrap();
        assert_eq!(job.status().phase, Phase::NotBack);
        // NotBack comes only from a read started at the 10-minute mark, bounded by one full read budget.
        assert_eq!(*io.read_starts.last().unwrap(), sent + NOT_BACK_AFTER);
        assert_eq!(*io.read_budgets.last().unwrap(), CHECK_TIMEOUT);
        assert_eq!(io.now.duration_since(sent), NOT_BACK_AFTER + CHECK_TIMEOUT);
        let follow = 1..io.read_starts.len() - 1;
        for (&start, &budget) in io.read_starts[follow.clone()]
            .iter()
            .zip(&io.read_budgets[follow])
        {
            let elapsed = start.duration_since(sent);
            assert_eq!(elapsed.as_secs() % 5, 0);
            let deadline = if elapsed < NOT_REBOOTED_AFTER {
                NOT_REBOOTED_AFTER
            } else {
                NOT_BACK_AFTER
            };
            assert!(budget <= CHECK_TIMEOUT.min(deadline - elapsed));
        }
    }

    // S-UB-7
    #[test]
    fn same_boot_slow_read_stops_at_three_minutes() {
        let mut io = FakeRun::new(&[Some("old"); 50], 5);
        io.read_delay = Duration::from_secs(3);
        let job = run_fake(&mut io);
        let sent = job.state.lock().unwrap().send_started.unwrap();
        assert_eq!(job.status().phase, Phase::NotRebooted);
        // A fresh read starts at the boundary; its bounded transport may finish later.
        assert_eq!(*io.read_starts.last().unwrap(), sent + NOT_REBOOTED_AFTER);
        assert_eq!(
            io.now.duration_since(sent),
            NOT_REBOOTED_AFTER + io.read_delay
        );
    }

    // S-UB-7: a read that started at 2:59 and returned at 3:01 with the old boot never concludes NotRebooted.
    #[test]
    fn late_read_started_before_three_minutes_needs_another_read() {
        let mut io = FakeRun::new(&[Some("old"); 3], 179);
        io.read_overrun = Duration::from_secs(2);
        let job = run_fake(&mut io);
        let sent = job.state.lock().unwrap().send_started.unwrap();
        assert_eq!(io.read_starts[1].duration_since(sent).as_secs(), 179);
        assert_eq!(io.read_starts.len(), 3, "concluded from the 2:59 read");
        assert!(io.read_starts[2] >= sent + NOT_REBOOTED_AFTER);
        assert_eq!(job.status().phase, Phase::NotRebooted);
    }

    // S-UB-7: likewise an unanswered read that started at 9:59 and returned at 10:01 never concludes NotBack.
    #[test]
    fn late_read_started_before_ten_minutes_needs_another_read() {
        let mut io = FakeRun::new(&[Some("old"), None, None], 599);
        io.read_overrun = Duration::from_secs(2);
        let job = run_fake(&mut io);
        let sent = job.state.lock().unwrap().send_started.unwrap();
        assert_eq!(io.read_starts[1].duration_since(sent).as_secs(), 599);
        assert_eq!(io.read_starts.len(), 3, "concluded from the 9:59 read");
        assert!(io.read_starts[2] >= sent + NOT_BACK_AFTER);
        assert_eq!(io.read_budgets[2], CHECK_TIMEOUT);
        assert_eq!(job.status().phase, Phase::NotBack);
    }

    // S-UB-7, S-UB-8
    #[test]
    fn cancel_after_admission_does_not_undo_or_retry_send() {
        let mut io = FakeRun::new(&[Some("old")], 5);
        io.cancel_send = true;
        let job = run_fake(&mut io);
        assert_eq!(io.sends, 1);
        assert_eq!(job.status().phase, Phase::Following);
        assert_eq!(job.status().error.as_deref(), Some("reboot_already_sent"));
        assert!(!maintenance::held(&job.status().host_id));
    }
    // S-UB-7
    #[test]
    fn back_marks_lost_and_offers_restore() {
        let mut io = FakeRun::new(&[Some("old"), Some("new")], 5);
        let core = core_io_fixture();
        let recovery = crate::recovery::RecoveryService::new(core.db.clone());
        assert!(recovery.lost_list().unwrap().is_empty());
        io.core_back = Some(core);
        assert_eq!(run_fake(&mut io).status().phase, Phase::Back);
        let lost = recovery.lost_list().unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].session_id, "019a9c20-1234-7000-8000-000000000001");
        assert_eq!(lost[0].reason, crate::recovery::LostReason::HostRebooted);
    }
    // S-UB-7
    #[test]
    fn second_start_is_refused() {
        let runs = RebootRuns::default();
        let m = Maintenance::new("one".into(), WaitMode::default(), vec![], Instant::now());
        let first = runs.reserve(m.clone()).unwrap();
        assert!(matches!(
            runs.reserve(m.clone()),
            Err(crate::CoreError::Conflict(_))
        ));
        first.cancel();
        first.state.lock().unwrap().finished = true;
        assert!(runs.reserve(m).is_ok());
    }
    // S-UB-7, S-UB-8
    #[test]
    fn every_step_logged_without_secrets() {
        for fail_back in [false, true] {
            let mut io = FakeRun::new(
                &[
                    Some("fake-secret-old-boot"),
                    None,
                    Some("fake-secret-new-boot"),
                ],
                5,
            );
            io.back_error = fail_back;
            let events = super::super::gate::log_capture::capture_global(|| {
                run_fake(&mut io);
            });
            let host_id = io.job.as_ref().unwrap().status().host_id;
            let ops: Vec<_> = events
                .iter()
                .filter(|e| e.target == "ac::ops" && e.fields.get("host") == Some(&host_id))
                .collect();
            let outcomes: Vec<_> = ops.iter().map(|e| e.fields["outcome"].as_str()).collect();
            assert_eq!(
                outcomes,
                [
                    "start",
                    "drained",
                    "sending",
                    "sent",
                    "tick",
                    "tick",
                    if fail_back { "failed" } else { "back" }
                ]
            );
            for event in ops {
                assert_eq!(event.fields["action"], "reboot");
                assert!(event
                    .fields
                    .keys()
                    .all(|k| ["host", "session", "action", "outcome"].contains(&k.as_str())));
                for value in event.fields.values() {
                    for secret in [
                        "fake-secret-key",
                        "fake-secret-path",
                        "fake-secret-output",
                        "fake-secret-old-boot",
                        "fake-secret-new-boot",
                    ] {
                        assert!(!value.contains(secret), "secret leaked in operation field");
                    }
                }
            }
        }
    }

    // S-UB-8: cancelling a drain never interrupts an admitted delivery.
    #[test]
    fn cancel_during_drain_releases_hold_without_interrupting_delivery() {
        let host_id = format!("test:{}", uuid::Uuid::new_v4());
        let permit = maintenance::permit(&host_id).unwrap();
        let mut io = FakeRun::new(&[], 5);
        let job = RunJob::new(Maintenance::new(
            host_id.clone(),
            WaitMode::Now { confirmed_cut: 0 },
            vec![],
            io.now,
        ));
        let other = job.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            run_reboot(&other, &mut io);
            tx.send(io.sends).unwrap();
        });
        maintenance::wait_until_held(&host_id);
        job.cancel();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 0);
        assert!(!maintenance::held(&host_id));
        assert_eq!(maintenance::active_permits(&host_id), 1);
        drop(permit);
        thread.join().unwrap();
    }

    // S-UB-7, S-UB-8
    #[test]
    fn cancel_and_panic_end_follow_and_release_hold() {
        let mut io = FakeRun::new(&[Some("old")], 5);
        io.cancel_wait = true;
        let job = run_fake(&mut io);
        assert_eq!(job.status().phase, Phase::Following);
        assert_eq!(job.status().error.as_deref(), Some("reboot_already_sent"));
        assert_eq!(io.sends, 1);
        assert!(!maintenance::held(&job.status().host_id));
        let mut io = FakeRun::new(&[Some("old")], 5);
        io.panic_wait = true;
        let job = RunJob::new(Maintenance::new(
            format!("test:{}", uuid::Uuid::new_v4()),
            WaitMode::Now { confirmed_cut: 0 },
            vec![],
            io.now,
        ));
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_reboot(&job, &mut io)))
                .is_err()
        );
        assert_eq!(job.status().phase, Phase::Failed);
        assert!(!maintenance::held(&job.status().host_id));
    }

    // Independent security expectations: do not derive these from production constants.
    const EXPECTED_PROBE: &str = "export LC_ALL=C\nuid=$(id -u) || exit 97\nuser=$(id -un) || exit 97\necho @@uid; echo \"$uid\"\necho @@user; echo \"$user\"\necho @@sudo\nif [ \"$uid\" = 0 ]; then code=0; else sudo -n -l 2>&1; code=$?; fi\necho; echo @@code; echo \"$code\"; echo @@end\n";
    const EXPECTED_STATUS: &str = "export LC_ALL=C\necho @@boot; echo @@os; echo @@reboot\nif [ -r /var/run/reboot-required ]; then echo 1; else echo 0; fi\necho; echo @@updates\nif [ -r /var/lib/update-notifier/updates-available ]; then cat /var/lib/update-notifier/updates-available; else echo @@missing; fi\necho; echo @@failed; echo @@df; echo @@end\n";

    // Decode the single-quoted POSIX words, including escaped apostrophes.
    fn decoded_words(line: &str) -> Vec<String> {
        let (mut words, mut word, mut started, mut quoted) =
            (Vec::new(), String::new(), false, false);
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match (quoted, c) {
                (true, '\'') => quoted = false,
                (true, c) => word.push(c),
                (false, '\'') => (quoted, started) = (true, true),
                (false, '\\') => {
                    assert!(chars.next() == Some('\''), "invalid shell escape");
                    word.push('\'');
                    started = true;
                }
                (false, ' ') if started => {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
                (false, ' ') => {}
                _ => panic!("unexpected unquoted shell word"),
            }
        }
        assert!(!quoted, "unclosed shell quote");
        if started {
            words.push(word);
        }
        words
    }

    fn read_only_script(text: &str) -> bool {
        let text = text.replacen("sudo -n -l", "permission-list", 1);
        !text
            .split(|c: char| c.is_whitespace() || "'\";&|()<>`$/".contains(c))
            .any(|word| {
                [
                    "sudo",
                    "reboot",
                    "shutdown",
                    "systemctl",
                    "poweroff",
                    "halt",
                ]
                .contains(&word)
            })
    }

    // S-UB-7
    #[test]
    fn forbidden_word_scan_rejects_shell_operators_and_extra_sudo() {
        assert!(read_only_script(EXPECTED_PROBE));
        assert!(read_only_script(EXPECTED_STATUS));
        for script in [
            "true&reboot|true",
            "true|reboot&true",
            "sudo -n -l; sudo -n true",
        ] {
            assert!(!read_only_script(script), "unsafe script accepted");
        }
        for operator in [";", "&", "|", "(", ")", "<", ">", "`", "$(", "\n", "\t"] {
            assert!(!read_only_script(&format!(
                "true{operator}reboot{operator}true"
            )));
        }
    }

    // S-UB-7
    #[test]
    fn production_refuses_incomplete_probe_and_failed_outer_exit() {
        let framed = include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt");
        let root = include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt");
        for (stdout, code) in [
            ("/usr/sbin/reboot", Some(0)),
            ("(root) NOPASSWD: /usr/sbin/reboot", Some(0)),
            ("@@uid\n0\n@@user\nroot", Some(0)),
            (framed.trim_end().trim_end_matches("@@end"), Some(0)),
            (framed, Some(1)),
            (framed, None),
            (root, Some(1)),
            (root, None),
        ] {
            let mut sent = 0;
            let check = reboot_check_with(&host(HostKind::Ssh), &[], |_, _| {
                sent += 1;
                Ok(Some((
                    crate::proc::Captured {
                        success: code == Some(0),
                        stdout: if sent == 1 {
                            stdout.into()
                        } else {
                            String::new()
                        },
                        stderr: String::new(),
                    },
                    code,
                )))
            });
            assert!(
                check.permission == RebootPermission::Unknown,
                "incomplete or failed probe granted permission"
            );
            assert!(!check.allowed);
        }
    }

    fn host(kind: HostKind) -> Host {
        Host {
            id: "ssh:demo".into(),
            kind,
            name: "Demo".into(),
            distro: None,
            target: Some("demo".into()),
            work_root: Some("/srv/work".into()),
            enabled: true,
        }
    }

    fn session(id: &str, path: &str) -> Session {
        serde_json::from_value(serde_json::json!({
            "id": id, "project_id": "p", "worktree": {"id":"wt", "repo_id":"r", "path":path,"branch":"demo","base_ref":"main"},
            "cwd":path, "host_id":"ssh:demo", "account_id":null,"parent_id":null,
            "title":"Demo","creature":"cat","auto_named":false,"agent":"claude","mode":"terminal",
            "state":"working","work_status":"todo","note":"","pinned":false,"ticket":null,"unread":false,
            "last_seen_seq":null,"created_at":"","updated_at":"","permission_mode":"ask",
            "model":null,"effort":null,"context_usage":null,"cost_usd":null
        })).unwrap()
    }

    // S-UB-7
    #[test]
    fn reboot_refuses_local_wsl_docker() {
        for kind in [
            HostKind::Local,
            HostKind::Wsl,
            HostKind::Docker,
            HostKind::Ssh,
        ] {
            let mut host = host(kind);
            if kind == HostKind::Ssh {
                host.enabled = false;
            }
            let c = check_with(
                &host,
                &[],
                || panic!("must not probe"),
                |_, _| panic!("must not git"),
                |_| panic!("must not tmux"),
                || panic!("must not read health"),
            );
            assert!(!c.allowed);
            assert_eq!(
                c.reason.as_deref(),
                Some(if kind == HostKind::Ssh {
                    "host_disabled"
                } else {
                    "ssh_only"
                })
            );
        }
    }

    // S-UB-7
    #[test]
    fn parse_sudo_l_table() {
        for (text, code, expected) in [
            (
                "@@uid\n0\n@@user\nroot\n@@sudo\n/usr/sbin/reboot\n@@code\n0\n@@end",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                "@@uid\n0\n@@user\nroot\n@@sudo\n\n@@code\n1\n@@end",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                "junk\n(root) NOPASSWD: /usr/sbin/reboot",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt"),
                Some(0),
                RebootPermission::Root,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt"),
                Some(0),
                RebootPermission::Sudo,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-listed.txt"),
                Some(0),
                RebootPermission::SudoNeedsPassword,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt"),
                Some(0),
                RebootPermission::SudoNeedsPassword,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-denied.txt"),
                Some(0),
                RebootPermission::Denied,
            ),
            ("garbage", Some(0), RebootPermission::Unknown),
            ("(root) NOPASSWD: /usr/sbin/reboot\njunk", Some(0), RebootPermission::Unknown),
            ("sudo: a password is required\njunk", Some(1), RebootPermission::Unknown),
            ("Sorry, user demo is not allowed to execute '/usr/sbin/reboot' as root on demo-box. junk", Some(1), RebootPermission::Unknown),
            ("@@uid\n0\n@@user\njunk\nroot\n@@sudo\n\n@@code\n0\n@@end", Some(0), RebootPermission::Unknown),
            ("/usr/sbin/reboot", None, RebootPermission::Unknown),
            ("/usr/sbin/reboot", Some(0), RebootPermission::Unknown),
            ("/usr/sbin/reboot", Some(1), RebootPermission::Unknown),
            (
                "sudo: a password is required",
                Some(1),
                RebootPermission::Unknown,
            ),
            (
                "(root) NOPASSWD: /usr/sbin/reboot",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                "(root) NOPASSWD: /usr/sbin/reboot other",
                Some(0),
                RebootPermission::Unknown,
            ),
            ("@@uid\n0\n@@user\nroot", Some(0), RebootPermission::Unknown),
        ] {
            assert_eq!(parse_sudo_l(text, code), expected);
        }
    }

    fn framed_listing(rules: &str) -> String {
        format!(
            "@@uid\n1000\n@@user\ndemo\n@@sudo\nMatching Defaults entries for demo on demo-box:\n    env_reset, use_pty\n\nUser demo may run the following commands on demo-box:\n{rules}\n\n@@code\n0\n@@end\n"
        )
    }

    // S-UB-7
    #[test]
    fn sudo_is_granted_only_by_a_nopasswd_rule_for_reboot_or_all() {
        use RebootPermission::{Sudo, SudoNeedsPassword};
        for (rules, expected) in [
            ("    (root) NOPASSWD: /usr/sbin/reboot", Sudo),
            ("    (root) NOPASSWD: /sbin/reboot", Sudo),
            ("    (ALL) NOPASSWD: /sbin/reboot", Sudo),
            ("    (ALL : ALL) NOPASSWD: ALL", Sudo),
            ("    (root) NOPASSWD: SETENV: /usr/sbin/reboot", Sudo),
            // The tag carries over to the next command of the same rule.
            ("    (ALL) NOPASSWD: /usr/bin/apt, /usr/sbin/reboot", Sudo),
            (
                "    (root) /usr/bin/apt\n    (root) NOPASSWD: /usr/sbin/reboot",
                Sudo,
            ),
            // Listed, but the rule asks for a password.
            ("    (root) /usr/sbin/reboot", SudoNeedsPassword),
            ("    (root) PASSWD: /usr/sbin/reboot", SudoNeedsPassword),
            ("    (ALL) ALL", SudoNeedsPassword),
            // NOPASSWD on another command only.
            ("    (root) NOPASSWD: /usr/bin/apt", SudoNeedsPassword),
            (
                "    (root) NOPASSWD: /usr/sbin/reboot-all",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: /usr/bin/apt\n    (root) /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: /usr/bin/apt, PASSWD: /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            // Sudoers uses the last matching rule.
            (
                "    (root) NOPASSWD: /usr/sbin/reboot\n    (root) /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL, !/usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            // Arguments restrict the command; another user is not root.
            (
                "    (root) NOPASSWD: /usr/sbin/reboot now",
                SudoNeedsPassword,
            ),
            (
                "    (operator) NOPASSWD: /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            ("    (ALL, !root) NOPASSWD: ALL", SudoNeedsPassword),
            // Malformed or empty: never a grant.
            ("", SudoNeedsPassword),
            ("garbage", SudoNeedsPassword),
            ("/usr/sbin/reboot", SudoNeedsPassword),
            ("    (root NOPASSWD: /usr/sbin/reboot", SudoNeedsPassword),
            ("    NOPASSWD: /usr/sbin/reboot", SudoNeedsPassword),
            // A line after a grant that is not a whole rule (wrapped, or malformed) could override it: no grant.
            (
                "    (root) NOPASSWD: /usr/sbin/reboot\n        /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD:\n        /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            // A later pattern may cover reboot and the parser does not match patterns: no grant.
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /usr/sbin/reb*",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL, PASSWD: /usr/sbin/*",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) /usr/sbin/reboot *",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /usr/sbin/reboo[t]",
                SudoNeedsPassword,
            ),
            // A folder, another spelling of the path, a digest, an inline runas: not read, no grant.
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /usr/sbin/",
                SudoNeedsPassword,
            ),
            ("    (root) NOPASSWD: ALL, !/usr/sbin/", SudoNeedsPassword),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /usr//sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /bin/../sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /usr/sbin/reboot \"\"",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: sha256:abc /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (ALL : ALL) NOPASSWD: ALL, (root) PASSWD: /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (!root, ALL) PASSWD: /usr/sbin/reboot\n    (root) NOPASSWD: /usr/sbin/reboot",
                SudoNeedsPassword,
            ),
            (
                "    (root) NOPASSWD: ALL\n    (root) PASSWD: /opt/bin/reboot",
                SudoNeedsPassword,
            ),
        ] {
            assert_eq!(
                parse_sudo_l(&framed_listing(rules), Some(0)),
                expected,
                "{rules:?}"
            );
        }
        // A rule line outside the "may run the following commands" section is not a rule.
        assert_eq!(
            parse_sudo_l(
                "@@uid\n1000\n@@user\ndemo\n@@sudo\n(root) NOPASSWD: /usr/sbin/reboot\n@@code\n0\n@@end\n",
                Some(0)
            ),
            SudoNeedsPassword
        );
        // Without the probe frame the reply stays Unknown, rule or not.
        let framed = framed_listing("    (root) NOPASSWD: /usr/sbin/reboot");
        for text in [
            "User demo may run the following commands on demo-box:\n    (root) NOPASSWD: /usr/sbin/reboot",
            framed.trim_end().trim_end_matches("@@end"),
        ] {
            assert_eq!(parse_sudo_l(text, Some(0)), RebootPermission::Unknown);
        }
        assert_eq!(parse_sudo_l(&framed, Some(0)), Sudo);
    }

    // S-UB-7
    #[test]
    fn production_grants_sudo_only_for_a_nopasswd_rule() {
        for (stdout, permission, allowed, reason) in [
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt"),
                RebootPermission::Sudo,
                true,
                None,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-listed.txt"),
                RebootPermission::SudoNeedsPassword,
                false,
                Some("sudo_needs_password"),
            ),
        ] {
            let mut sent = 0;
            let check = reboot_check_with(&host(HostKind::Ssh), &[], |_, _| {
                sent += 1;
                Ok(Some((
                    crate::proc::Captured {
                        success: true,
                        stdout: if sent == 1 {
                            stdout.into()
                        } else {
                            String::new()
                        },
                        stderr: String::new(),
                    },
                    Some(0),
                )))
            });
            assert_eq!(check.permission, permission);
            assert_eq!(check.allowed, allowed);
            assert_eq!(check.reason.as_deref(), reason);
        }
    }

    // S-UB-7
    #[test]
    fn root_needs_no_sudo() {
        let c = inspect_preflight(&host(HostKind::Ssh), "/srv/work/a", true);
        assert!(c.allowed);
        assert_eq!(c.permission, RebootPermission::Root);
        assert_eq!(c.sudoers_hint, None);
    }

    // S-UB-7
    #[test]
    fn dirty_and_unpushed_counted_per_worktree() {
        let mut other = session("other", "/srv/work/other");
        other.host_id = "ssh:other".into();
        let mut idle = session("b", "/srv/work/b");
        idle.state = SessionState::WaitingInput;
        let sessions = [
            session("a", "/srv/work/a"),
            idle,
            session("same", "/srv/work/a"),
            other,
        ];
        let mut calls = Vec::new();
        let c = check_with(
            &host(HostKind::Ssh),
            &sessions,
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt").into(),
                    Some(0),
                )
            },
            |path, args| {
                calls.push((path.to_owned(), args.join(" ")));
                Some(match args[0] {
                    "config" => "command\tcore.fsmonitor false\n".into(),
                    "status" => "1 .M N... 100644 100644 100644 a b demo\n? untracked\n".into(),
                    _ => "3\n".into(),
                })
            },
            |s| s.id == "a",
            || {
                super::super::health::parse_health(include_str!(
                    "../../../../fixtures/protocol/ubuntu/health-2404.txt"
                ))
            },
        );
        assert_eq!(c.sessions, ["a", "b", "same"]);
        assert_eq!(c.working, ["a", "same"]);
        assert_eq!(c.live_tmux, 1);
        assert_eq!(c.dirty.len(), 2);
        assert_eq!(calls.len(), 6);
        assert!(c.dirty.iter().all(|d| d.uncommitted == 2
            && d.not_on_remote == Some(3)
            && d.status_skipped.is_none()));
        assert_eq!(
            (c.reboot_required, c.updates, c.security_updates),
            (Some(true), Some(12), Some(5))
        );
        assert_eq!(
            c.sudoers_hint.as_deref(),
            Some("demo ALL=(root) NOPASSWD: /usr/sbin/reboot")
        );
    }

    // S-UB-7
    #[test]
    fn no_upstream_counts_commits_not_on_remotes() {
        // A real disposable repository with no remote and no upstream: every local
        // commit must be counted, rather than relying on @{upstream} or branch ahead.
        let dir = tempfile::tempdir().unwrap();
        let runner = crate::git::Runner::Local;
        for args in [
            vec!["init", "--initial-branch=main"],
            vec!["config", "user.name", "Demo"],
            vec!["config", "user.email", "demo@example.invalid"],
            vec![
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "demo",
            ],
        ] {
            runner.run_git(dir.path(), &args).unwrap();
        }
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| runner.run_git(dir.path(), args).ok(),
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, Some(1));
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| {
                assert!(
                    args[0] == "config"
                        || args == ["status", "--porcelain=v2"]
                        || args == ["rev-list", "--count", "HEAD", "--not", "--remotes"]
                );
                Some(if args[0] == "rev-list" { "5" } else { "" }.into())
            },
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, Some(5));
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| (args[0] != "rev-list").then(String::new),
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, None);
    }

    // S-UB-7
    #[test]
    fn sudoers_hint_validates_host_user_and_failed_status_refuses() {
        for user in [
            "demo",
            "_demo-1",
            "",
            "Root",
            "1demo",
            "demo ALL=ALL",
            "demo\nroot",
            &"a".repeat(33),
        ] {
            let text = include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt")
                .replace("\ndemo\n", &format!("\n{user}\n"));
            let c = check_with(
                &host(HostKind::Ssh),
                &[],
                || (text, Some(0)),
                |_, _| None,
                |_| false,
                || None,
            );
            assert!(!c.allowed);
            assert_eq!(
                c.sudoers_hint.is_some(),
                ["demo", "_demo-1"].contains(&user)
            );
        }
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into(),
                    Some(0),
                )
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert!(!c.allowed);
        assert_eq!(c.reason.as_deref(), Some("git_status_failed"));
    }

    // S-UB-7
    #[test]
    fn check_never_sends_reboot() {
        inspect_preflight(&host(HostKind::Ssh), "/srv/work/a", false);
    }

    // S-UB-7
    #[test]
    fn reboot_git_status_never_runs_post_index_change_hook() {
        let dir = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let global_config = global.path().join("gitconfig");
        std::fs::write(&global_config, "").unwrap();
        // Isolate the disposable repo from injected Git configuration (the agent
        // environment may disable hooks globally) and from the machine's own
        // filters (git-lfs). Never print process argv.
        let run = |args: &[&str]| {
            let output = crate::proc::cmd("git")
                .current_dir(dir.path())
                .env_remove("GIT_CONFIG_COUNT")
                .env_remove("GIT_CONFIG_PARAMETERS")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", &global_config)
                .args(args)
                .output()
                .expect("local Git could not start");
            assert!(output.status.success(), "local Git failed");
            String::from_utf8(output.stdout).unwrap()
        };
        run(&["init", "--initial-branch=main"]);
        std::fs::write(dir.path().join("tracked"), "initial\n").unwrap();
        run(&["add", "tracked"]);
        run(&[
            "-c",
            "user.name=Demo",
            "-c",
            "user.email=demo@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "initial",
        ]);
        let hook = dir.path().join(".git/hooks/post-index-change");
        let marker = dir.path().join("hook-marker");
        let hooks_path = hook.parent().unwrap().to_str().unwrap().replace('\\', "/");
        run(&["config", "core.hooksPath", &hooks_path]);
        let marker_path = marker.to_str().unwrap().replace('\\', "/");
        std::fs::write(
            &hook,
            format!(
                "#!/bin/sh\necho touched > {}\n",
                super::super::exec::sh_quote(&marker_path)
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(dir.path().join("tracked"), "initial\n").unwrap();
        let mut git_calls = 0;
        reboot_check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            |command, _| {
                let args = command.get_args().last().unwrap().to_str().unwrap();
                let words = decoded_words(args);
                let stdout = if words.get(5).is_some_and(|w| w == "git") {
                    git_calls += 1;
                    let git_args: Vec<_> = words[6..].iter().map(String::as_str).collect();
                    assert!(
                        git_args.contains(&"--no-optional-locks"),
                        "reboot Git permits optional index writes"
                    );
                    assert!(
                        git_args
                            .windows(2)
                            .any(|pair| pair == ["-c", "core.hooksPath=/dev/null"]),
                        "reboot Git permits hooks"
                    );
                    let output = run(&git_args);
                    assert!(
                        !marker.exists(),
                        "reboot git argv executed post-index-change hook"
                    );
                    output
                } else {
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into()
                };
                Ok(Some((
                    crate::proc::Captured {
                        success: true,
                        stdout,
                        stderr: String::new(),
                    },
                    Some(0),
                )))
            },
        );
        assert_eq!(git_calls, 3);
        assert!(!marker.exists());
    }

    /// The production preflight for one worktree over a recording transport. `config` is the
    /// host's reply to the Git config query (`None`: the query fails). Returns every Git
    /// subcommand the preflight sent, and the check.
    fn preflight_with_git_config(config: Option<&str>) -> (Vec<String>, RebootCheck) {
        let mut sent = Vec::new();
        let check = reboot_check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            |command, _| {
                let words = decoded_words(command.get_args().last().unwrap().to_str().unwrap());
                let (stdout, code) = if words.get(5).is_some_and(|w| w == "git") {
                    let sub = words[6..]
                        .iter()
                        .find(|w| ["config", "status", "rev-list"].contains(&w.as_str()))
                        .unwrap()
                        .clone();
                    sent.push(sub.clone());
                    match (sub.as_str(), config) {
                        ("config", Some(text)) => (text.to_owned(), Some(0)),
                        ("config", None) => (String::new(), Some(255)),
                        _ => (String::new(), Some(0)),
                    }
                } else if words.get(2).is_some_and(|w| w.contains("@@uid")) {
                    (
                        include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into(),
                        Some(0),
                    )
                } else {
                    (String::new(), Some(0))
                };
                Ok(Some((
                    crate::proc::Captured {
                        success: code == Some(0),
                        stdout,
                        stderr: String::new(),
                    },
                    code,
                )))
            },
        );
        (sent, check)
    }

    fn assert_status_skipped_for(configs: &[&str]) {
        for config in configs {
            let (sent, c) = preflight_with_git_config(Some(config));
            assert!(
                !sent.iter().any(|s| s == "status"),
                "git status ran with {config:?} configured"
            );
            assert_eq!(c.dirty.len(), 1, "{config:?}");
            assert_eq!(c.dirty[0].uncommitted, 0, "{config:?}");
            assert_eq!(
                c.dirty[0].status_skipped.as_deref(),
                Some("git_config_unsafe"),
                "{config:?}"
            );
            // A warning on that worktree, not a refusal of the whole check.
            assert!(c.allowed && c.reason.is_none(), "{config:?}");
        }
    }

    // S-UB-7
    #[test]
    fn git_filter_configured_never_runs_status() {
        assert_status_skipped_for(&[
            "local\tfilter.x.clean cat\n",
            "local\tfilter.x.process git-lfs filter-process\n",
            "command\tcore.fsmonitor false\nlocal\tfilter.x.clean cat\n",
            // Unreadable output is not proof that nothing is configured.
            "filter.x.clean cat without a scope\n",
        ]);
    }

    // S-UB-7
    #[test]
    fn git_fsmonitor_configured_never_runs_status() {
        assert_status_skipped_for(&[
            "local\tcore.fsmonitor true\n",
            "local\tcore.fsmonitor false\n",
            "worktree\tcore.fsmonitor /srv/hook\ncommand\tcore.fsmonitor false\n",
            // The builder passes our flag once: a second identical entry is not ours.
            "command\tcore.fsmonitor false\ncommand\tcore.fsmonitor false\n",
            "\ncommand\tcore.fsmonitor false\n",
        ]);
    }

    // S-UB-7
    #[test]
    fn git_status_runs_when_only_our_own_fsmonitor_flag_is_present() {
        // The shared builder always passes `-c core.fsmonitor=false`: scope `command`.
        for config in ["command\tcore.fsmonitor false\n", ""] {
            let (sent, c) = preflight_with_git_config(Some(config));
            assert_eq!(sent, ["config", "status", "rev-list"], "{config:?}");
            assert_eq!(c.dirty[0].status_skipped, None, "{config:?}");
        }
        // A failed config query is a failed check: status is not run on a guess.
        let (sent, c) = preflight_with_git_config(None);
        assert_eq!(sent, ["config", "rev-list"]);
        assert_eq!(c.dirty[0].status_skipped, None);
        assert_eq!(c.reason.as_deref(), Some("git_status_failed"));
    }

    // S-OPS-6
    #[test]
    fn git_config_scope_table() {
        for (config, unsafe_expected) in [
            ("global\tfilter.lfs.clean cat\n", false),
            ("system\tfilter.lfs.smudge cat\n", false),
            (
                "global\tcore.fsmonitor hook\ncommand\tcore.fsmonitor false\n",
                false,
            ),
            ("local\tfilter.lfs.clean cat\n", true),
            ("worktree\tcore.fsmonitor false\n", true),
            ("unknown\tfilter.lfs.clean cat\n", true),
            ("command\tcore.fsmonitor false\n", false),
        ] {
            assert_eq!(
                unsafe_git_config(config),
                unsafe_expected,
                "scope classified incorrectly"
            );
        }
    }

    // S-UB-7
    #[test]
    fn real_git_filter_and_fsmonitor_are_never_run_by_the_reboot_check() {
        let dir = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let global_config = global.path().join("gitconfig");
        std::fs::write(&global_config, "").unwrap();
        // The machine's own filters (git-lfs) and injected config must not leak in.
        let git = |args: &[&str]| {
            crate::proc::cmd("git")
                .current_dir(dir.path())
                .env_remove("GIT_CONFIG_COUNT")
                .env_remove("GIT_CONFIG_PARAMETERS")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", &global_config)
                .args(args)
                .output()
                .expect("local Git could not start")
        };
        let ok = |args: &[&str]| assert!(git(args).status.success(), "local Git failed");
        ok(&["init", "--initial-branch=main"]);
        std::fs::write(dir.path().join("tracked"), "initial\n").unwrap();
        std::fs::write(dir.path().join(".gitattributes"), "tracked filter=x\n").unwrap();
        ok(&["add", "tracked", ".gitattributes"]);
        ok(&[
            "-c",
            "user.name=Demo",
            "-c",
            "user.email=demo@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "initial",
        ]);
        let marker = dir.path().join("filter-marker");
        let marker_path = marker.to_str().unwrap().replace('\\', "/");
        // A new mtime makes git re-read the file through its clean filter.
        let touch = || {
            std::thread::sleep(Duration::from_millis(50));
            std::fs::write(dir.path().join("tracked"), "initial\n").unwrap();
        };
        let preflight = || {
            let mut sent = Vec::new();
            let c = reboot_check_with(
                &host(HostKind::Ssh),
                &[session("a", "/srv/work/a")],
                |command, _| {
                    let words = decoded_words(command.get_args().last().unwrap().to_str().unwrap());
                    if words.get(5).is_none_or(|w| w != "git") {
                        let probe =
                            include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt");
                        return Ok(Some((
                            crate::proc::Captured {
                                success: true,
                                stdout: if words[2].contains("@@uid") {
                                    probe.into()
                                } else {
                                    String::new()
                                },
                                stderr: String::new(),
                            },
                            Some(0),
                        )));
                    }
                    let args: Vec<_> = words[6..].iter().map(String::as_str).collect();
                    sent.push(
                        args.iter()
                            .find(|a| ["config", "status", "rev-list"].contains(a))
                            .unwrap()
                            .to_string(),
                    );
                    let output = git(&args);
                    Ok(Some((
                        crate::proc::Captured {
                            success: output.status.success(),
                            stdout: String::from_utf8(output.stdout).unwrap(),
                            stderr: String::new(),
                        },
                        output.status.code(),
                    )))
                },
            );
            (sent, c)
        };

        // Control: with this filter configured a plain `git status` does run it.
        ok(&[
            "config",
            "filter.x.clean",
            &format!(
                "echo touched >> {}; cat",
                super::super::exec::sh_quote(&marker_path)
            ),
        ]);
        touch();
        ok(&["status", "--porcelain=v2"]);
        assert!(
            marker.exists(),
            "control: the filter must run in plain status"
        );
        std::fs::remove_file(&marker).unwrap();

        touch();
        let (sent, c) = preflight();
        assert_eq!(sent, ["config", "rev-list"]);
        assert!(!marker.exists(), "the reboot check ran a configured filter");
        assert_eq!(
            c.dirty[0].status_skipped.as_deref(),
            Some("git_config_unsafe")
        );

        ok(&["config", "--unset", "filter.x.clean"]);
        ok(&["config", "core.fsmonitor", "demo-hook"]);
        let (sent, c) = preflight();
        assert_eq!(sent, ["config", "rev-list"]);
        assert_eq!(
            c.dirty[0].status_skipped.as_deref(),
            Some("git_config_unsafe")
        );

        // Nothing configured: status runs, and the real query output is understood.
        ok(&["config", "--unset", "core.fsmonitor"]);
        std::fs::write(dir.path().join("new"), "x\n").unwrap();
        let (sent, c) = preflight();
        assert_eq!(sent, ["config", "status", "rev-list"]);
        assert_eq!(c.dirty[0].status_skipped, None);
        assert_eq!(c.dirty[0].uncommitted, 1);
    }

    // S-UB-7
    #[test]
    fn reboot_argv_table() {
        for target in ["demo", "user@demo", "demo-box.lan"] {
            let mut h = host(HostKind::Ssh);
            h.target = Some(target.into());
            for path in ["/srv/work/a", "/srv/work/a b ' ; $(false) [x]"] {
                inspect_preflight(&h, path, false);
            }
        }
    }

    fn inspect_preflight(host: &Host, path: &str, root: bool) -> RebootCheck {
        let id = "019a9c20-1234-7000-8000-12345678abcd";
        let quote = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let expected = [
            quote(&["sh", "-c", EXPECTED_PROBE, "sh"]),
            quote(&[
                "tmux",
                "-L",
                &format!("ac-{id}"),
                "has-session",
                "-t",
                "=ac-5678abcd",
            ]),
            quote(&[
                "sh",
                "-c",
                "cd -- \"$1\" || exit 97; shift; exec \"$@\"",
                "sh",
                path,
                "git",
                "-c",
                "core.fsmonitor=false",
                "--no-optional-locks",
                "-c",
                "core.hooksPath=/dev/null",
                "config",
                "--show-scope",
                "--get-regexp",
                "^(filter[.].*|core[.]fsmonitor)$",
            ]),
            quote(&[
                "sh",
                "-c",
                "cd -- \"$1\" || exit 97; shift; exec \"$@\"",
                "sh",
                path,
                "git",
                "-c",
                "core.fsmonitor=false",
                "--no-optional-locks",
                "-c",
                "core.hooksPath=/dev/null",
                "status",
                "--porcelain=v2",
            ]),
            quote(&[
                "sh",
                "-c",
                "cd -- \"$1\" || exit 97; shift; exec \"$@\"",
                "sh",
                path,
                "git",
                "-c",
                "core.fsmonitor=false",
                "--no-optional-locks",
                "-c",
                "core.hooksPath=/dev/null",
                "rev-list",
                "--count",
                "HEAD",
                "--not",
                "--remotes",
            ]),
            quote(&["sh", "-c", EXPECTED_STATUS, "sh"]),
        ];
        let mut sent = 0;
        let c = reboot_check_with(host, &[session(id, path)], |command, priority| {
            assert!(priority == Priority::User);
            assert!(command.get_program() == "ssh.exe");
            let args: Vec<_> = command.get_args().collect();
            let prefix = [
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=8",
                "-o",
                "ServerAliveInterval=10",
                "-o",
                "ServerAliveCountMax=3",
                "-o",
                "ControlMaster=no",
                "-o",
                "ControlPath=none",
                "--",
                host.target.as_deref().unwrap(),
            ];
            assert!(args.len() == prefix.len() + 1);
            assert!(args[..prefix.len()]
                .iter()
                .copied()
                .eq(prefix.iter().map(std::ffi::OsStr::new)));
            let words = decoded_words(args.last().unwrap().to_str().unwrap());
            assert!(words == expected[sent], "unexpected preflight argv");
            assert!(!words.iter().any(|word| word == "sudo"), "sudo argv sent");
            if words[0] == "sh" {
                assert!(
                    read_only_script(&words[2]),
                    "forbidden command in preflight"
                );
            }
            let stdout = match sent {
                0 if root => {
                    // Inspect the complete root branch of the script actually sent.
                    let (_, branch) = words[2].split_once("if [ \"$uid\" = 0 ]; then ").unwrap();
                    let (root_branch, _) = branch.split_once("else ").unwrap();
                    assert!(read_only_script(root_branch));
                    assert!(!root_branch.contains("sudo"));
                    assert_eq!(words[2].matches("sudo ").count(), 1);
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into()
                }
                0 => include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt").into(),
                2 => "command\tcore.fsmonitor false\n".into(),
                4 => "3".into(),
                5 => "@@boot\n@@os\n@@reboot\n1\n@@updates\n12 updates can be applied immediately.\n5 of these updates are standard security updates.\n@@failed\n@@df\n@@end\n".into(),
                _ => String::new(),
            };
            sent += 1;
            Ok(Some((
                crate::proc::Captured {
                    success: true,
                    stdout,
                    stderr: String::new(),
                },
                Some(0),
            )))
        });
        assert_eq!(sent, expected.len());
        assert!(c.allowed);
        assert_eq!(
            (c.reboot_required, c.updates, c.security_updates),
            (Some(true), Some(12), Some(5))
        );
        c
    }

    // S-UB-7
    #[test]
    fn permission_refusal_survives_git_failure() {
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt").into(),
                    Some(0),
                )
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert_eq!(c.reason.as_deref(), Some("sudo_needs_password"));
    }

    // S-UB-7
    #[test]
    fn snapshot_age_starts_before_permission_read() {
        let start = std::cell::Cell::new(0);
        let c = check_with(
            &host(HostKind::Ssh),
            &[],
            || {
                start.set(monotonic_ms());
                std::thread::sleep(Duration::from_millis(30));
                (String::new(), None)
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert!(
            c.checked_at_ms <= start.get(),
            "snapshot must age from the earliest safety read"
        );
    }
}
