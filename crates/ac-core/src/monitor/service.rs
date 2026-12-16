//! Local monitor sampling, bounded history, resource alerts and watch leases, and the probe processes of watched
//! WSL and SSH hosts (S-VM-7).

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::remote::{self, Debounce, ProbeChild, RemoteReading};
use super::{local, pdh, pdh::PdhReading, Alert, DiskUsage, HostSnapshot, HostState, Sample};
use crate::hosts::health::HostHealth;
use crate::model::{Host as HostRow, HostKind};
use crate::settings_blocks::TeamSettings;

const CAPACITY: usize = 720;
const TICK: Duration = Duration::from_secs(5);
const LEASE: Duration = Duration::from_secs(30);

/// Called only for ticks after the sampler's baseline collect.
fn pdh_should_reopen(failures: &mut u8, has_reading: bool) -> bool {
    *failures = if has_reading {
        0
    } else {
        failures.saturating_add(1)
    };
    if *failures >= 3 {
        *failures = 0;
        true
    } else {
        false
    }
}

/// One hour of samples, oldest first, with storage allocated once.
pub struct Ring(VecDeque<Sample>);

impl Default for Ring {
    fn default() -> Self {
        Self(VecDeque::with_capacity(CAPACITY))
    }
}

impl Ring {
    pub fn push(&mut self, sample: Sample) {
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(sample);
    }

    pub fn to_vec(&self) -> Vec<Sample> {
        self.0.iter().cloned().collect()
    }
}

/// Resource thresholds of zero are disabled; an unknown resource never alerts.
pub fn alerts(history: &[Sample], free_disk_gb: Option<f32>, team: &TeamSettings) -> Vec<Alert> {
    alerts_from(history.iter(), history.last(), free_disk_gb, team)
}

fn alerts_from<'a>(
    history: impl Iterator<Item = &'a Sample>,
    newest: Option<&Sample>,
    free_disk_gb: Option<f32>,
    team: &TeamSettings,
) -> Vec<Alert> {
    let mut result = Vec::new();
    if let Some(newest) = newest {
        let mut oldest = newest.at_ms;
        let mut sum = 0.0f64;
        let mut count = 0u64;
        for sample in
            history.filter(|s| s.at_ms <= newest.at_ms && newest.at_ms - s.at_ms <= 60_000)
        {
            oldest = oldest.min(sample.at_ms);
            sum += f64::from(sample.cpu_pct);
            count += 1;
        }
        if newest.at_ms - oldest >= 55_000 && count > 0 && sum / count as f64 >= 90.0 {
            result.push(Alert::HighCpu);
        }
        if team.min_free_ram_mb > 0
            && newest.ram_total_mb.saturating_sub(newest.ram_used_mb)
                < u64::from(team.min_free_ram_mb)
        {
            result.push(Alert::LowRam);
        }
    }
    if team.min_free_disk_gb > 0
        && free_disk_gb.is_some_and(|free| f64::from(free) < f64::from(team.min_free_disk_gb))
    {
        result.push(Alert::LowDisk);
    }
    result
}

#[derive(Default)]
pub struct WatchLeases(BTreeMap<String, Instant>);

impl WatchLeases {
    pub fn watch(&mut self, host_id: &str, now: Instant) {
        self.0
            .retain(|_, last| now.saturating_duration_since(*last) < LEASE);
        self.0.insert(host_id.into(), now);
    }

    pub fn watched(&mut self, now: Instant) -> Vec<String> {
        self.0
            .retain(|_, last| now.saturating_duration_since(*last) < LEASE);
        self.0.keys().cloned().collect()
    }
}

/// A remote host: its newest snapshot (only while it is watched) and its hour of samples (kept for the sparkline).
#[derive(Default)]
struct RemoteEntry {
    ring: Ring,
    snapshot: Option<HostSnapshot>,
    health: Option<HostHealth>,
}

#[derive(Default)]
struct State {
    reopen: std::collections::BTreeSet<String>,
    ring: Ring,
    latest: Option<HostSnapshot>,
    leases: WatchLeases,
    /// By host id (`wsl:<distro>`, `ssh:<alias>`).
    remote: BTreeMap<String, RemoteEntry>,
}

impl State {
    /// What a probe's reader found: the host runs, these are its numbers. A reading without a CPU percentage
    /// (the first block, a counter that did not move) keeps the last sample on show.
    fn publish_remote(&mut self, host_id: &str, reading: RemoteReading) {
        let entry = self.remote.entry(host_id.into()).or_default();
        if let Some(sample) = &reading.sample {
            entry.ring.push(sample.clone());
        }
        let sample = reading
            .sample
            .or_else(|| entry.snapshot.as_ref().and_then(|s| s.sample.clone()));
        entry.snapshot = Some(HostSnapshot {
            health: entry.health.clone(),
            host_id: host_id.into(),
            state: HostState::Running,
            sample,
            per_core: reading.per_core,
            disks: reading.disks,
            net_rx_bps: reading.net_rx_bps,
            net_tx_bps: reading.net_tx_bps,
            uptime_s: reading.uptime_s,
            alerts: Vec::new(),
        });
    }

    /// No numbers, one word: "stopped" (the `--running` reads say so) or "unreachable" (ssh could not connect). The
    /// first block of a probe takes the word back.
    fn set_remote_state(&mut self, host_id: &str, state: HostState) {
        let entry = self.remote.entry(host_id.into()).or_default();
        entry.snapshot = Some(HostSnapshot {
            health: entry.health.clone(),
            host_id: host_id.into(),
            state,
            sample: None,
            per_core: Vec::new(),
            disks: Vec::new(),
            net_rx_bps: None,
            net_tx_bps: None,
            uptime_s: None,
            alerts: Vec::new(),
        });
    }

    /// The host runs again: a snapshot that says "stopped" is no longer true (numbers follow with the first block).
    fn clear_remote_stopped(&mut self, host_id: &str) {
        if let Some(entry) = self.remote.get_mut(host_id) {
            if entry
                .snapshot
                .as_ref()
                .is_some_and(|s| s.state == HostState::Stopped)
            {
                entry.snapshot = None;
            }
        }
    }

    /// Nobody watches the host any more: its numbers are old, drop them (the hour of samples stays).
    fn clear_remote(&mut self, host_id: &str) {
        if let Some(entry) = self.remote.get_mut(host_id) {
            entry.snapshot = None;
        }
    }

    fn tick(
        &mut self,
        prev: &mut Option<local::CpuTimes>,
        source: impl FnOnce(local::CpuTimes) -> Option<(Sample, local::CpuTimes)>,
        pdh: Option<PdhReading>,
        disks: Vec<DiskUsage>,
        uptime_s: u64,
        (team, mount): (TeamSettings, Option<String>),
    ) {
        let reading = pdh.unwrap_or_else(|| {
            self.latest
                .as_ref()
                .map(|snapshot| PdhReading {
                    per_core: snapshot.per_core.clone(),
                    net_rx_bps: snapshot.net_rx_bps,
                    net_tx_bps: snapshot.net_tx_bps,
                    page_file_pct: None,
                })
                .unwrap_or_default()
        });
        let sample = prev.and_then(source).map(|(mut sample, next)| {
            *prev = Some(next);
            if let Some(pct) = reading.page_file_pct {
                sample.swap_used_mb =
                    (sample.swap_total_mb as f64 * f64::from(pct.clamp(0.0, 100.0)) / 100.0) as u64;
            }
            self.ring.push(sample.clone());
            sample
        });
        let free_disk = mount.and_then(|mount| {
            disks
                .iter()
                .find(|d| d.mount.eq_ignore_ascii_case(&mount))
                .map(|d| d.free_gb)
        });
        let alerts = alerts_from(self.ring.0.iter(), self.ring.0.back(), free_disk, &team);
        let sample = sample.or_else(|| self.latest.as_ref().and_then(|s| s.sample.clone()));
        self.latest = Some(HostSnapshot {
            health: None,
            host_id: "local".into(),
            state: HostState::Running,
            sample,
            per_core: reading.per_core,
            disks,
            net_rx_bps: reading.net_rx_bps,
            net_tx_bps: reading.net_tx_bps,
            uptime_s: Some(uptime_s),
            alerts,
        });
    }
}

/// How often `wsl.exe -l -q --running` is read while a WSL host is watched.
const READ_EVERY: Duration = Duration::from_secs(10);
/// A `--running` read older than this is not trusted to start a process (the reads keep failing).
const READ_FRESH: Duration = Duration::from_secs(30);
/// How long ending a probe waits for its reader thread; after that the thread is left to end with its pipe.
const JOIN_LIMIT: Duration = Duration::from_secs(2);
/// How long the end of an SSH probe waits for the exit code of ssh: the pipe of a process that ended closes a moment
/// before Windows says so.
const EXIT_WAIT: Duration = Duration::from_millis(250);
/// How long the wait of an SSH host (see [`Backoff`]) is kept after its lease ended: a host that refuses us is not
/// asked again at once by watching it again, and one that nobody watched for this long starts from scratch.
const WAIT_KEPT: Duration = Duration::from_secs(600);

/// Unix epoch milliseconds now: the clock of every sample, remote ones too.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

type ReadRunning = Box<dyn FnMut() -> Option<Vec<String>> + Send>;
type SpawnProbe = Box<dyn FnMut(&HostRow) -> io::Result<ProbeChild> + Send>;
type ReadHealth = Arc<dyn Fn(&HostRow, &dyn Fn() -> bool) -> Option<HostHealth> + Send + Sync>;

/// What the probes ask of the outside world; tests put a pretend host here, so no WSL is ever started by a test.
struct Env {
    watchdog: Option<crate::hosts::watchdog::Sampler>,
    health: ReadHealth,
    /// `wsl.exe -l -q --running`; `None` when it could not be read.
    running: ReadRunning,
    /// The probe process of one host, from its row. Called only for a distro that the latest `--running` read lists.
    spawn: SpawnProbe,
    now_ms: fn() -> u64,
    /// The monotonic clock of the readers (how far apart two blocks arrived).
    clock: Arc<dyn Fn() -> Instant + Send + Sync>,
}

impl Env {
    fn real(db: Arc<crate::db::Db>, sink: Arc<dyn crate::events::EventSink>) -> Self {
        Self {
            watchdog: Some(crate::hosts::watchdog::Sampler::new(db.clone())),
            health: Arc::new(move |host, watched| {
                let health = crate::hosts::health::read_background(host, watched)
                    .ok()
                    .flatten()?;
                crate::hosts::health::save_read(&db, sink.clone(), host, &health).ok()?;
                Some(health)
            }),
            running: Box::new(remote::read_wsl_running),
            spawn: Box::new(remote::spawn_host_probe),
            now_ms,
            clock: Arc::new(Instant::now),
        }
    }
}

/// A probe process and the thread that reads its blocks.
struct Running {
    health: Arc<Mutex<ProbeHealth>>,
    reader: JoinHandle<()>,
    child: ProbeChild,
    /// Set when the probe is ended: a reader that could not be joined in time (and so outlives it) publishes nothing
    /// after that.
    ended: Arc<AtomicBool>,
    /// Set by the reader at the first block: the connection worked.
    seen: Arc<AtomicBool>,
}

struct ProbeHealth {
    last_block: Instant,
    bad: u8,
}

impl ProbeHealth {
    fn new(now: Instant) -> Self {
        Self {
            last_block: now,
            bad: 0,
        }
    }
    fn block(&mut self, now: Instant, readable: bool) {
        self.last_block = now;
        self.bad = if readable {
            0
        } else {
            self.bad.saturating_add(1)
        };
    }
    fn no_data(&self, now: Instant) -> bool {
        self.bad >= 2 || now.saturating_duration_since(self.last_block) >= Duration::from_secs(30)
    }
}

fn publish_timeout(state: &Mutex<State>, health: &Mutex<ProbeHealth>, id: &str, now: Instant) {
    publish_timeout_with(state, health, id, now, || {});
}

fn publish_timeout_with(
    state: &Mutex<State>,
    health: &Mutex<ProbeHealth>,
    id: &str,
    now: Instant,
    boundary: impl FnOnce(),
) {
    let mut state = lock(state);
    let no_data = health.lock().unwrap().no_data(now);
    boundary();
    if no_data {
        state.set_remote_state(id, HostState::NoData);
    }
}

impl Running {
    /// Ends the process (and what it started) and waits for the reader to see the end of its pipe.
    fn stop(self, limit: Duration) {
        let Self {
            reader,
            child,
            ended,
            ..
        } = self;
        ended.store(true, Ordering::SeqCst);
        drop(child);
        remote::join_within(reader, limit);
    }
}

/// What an SSH host is made to wait. It has no `--running` reads to pace it: the next try is not before `retry_at`,
/// and `fails` counts the probes in a row that ended or failed to start without showing a block.
#[derive(Clone, Copy, Default)]
struct Backoff {
    retry_at: Option<Instant>,
    fails: u32,
}

struct Host {
    last_health: Option<Instant>,
    health_job: Option<JoinHandle<()>>,
    health_active: Arc<AtomicBool>,
    /// The row the probe is built from (`host_argv` checks it again at every start).
    row: HostRow,
    distro: String,
    debounce: Debounce,
    /// A `--running` read has been put through the debounce: before that nothing is known about the host.
    fed: bool,
    probe: Option<Running>,
    /// A probe starts only after more `--running` reads than this: set when one ended or could not start.
    restart_after: u64,
    /// SSH only. It outlives the host (see `RemoteProbes::waits`).
    backoff: Backoff,
}

impl Host {
    fn health_step(&mut self, now: Instant, state: &Arc<Mutex<State>>, env: &Env) {
        if let Some(job) = self.health_job.take() {
            if !job.is_finished() {
                self.health_job = Some(job);
                return;
            }
            let _ = job.join();
        }
        if self.last_health.is_some_and(|last| {
            now.saturating_duration_since(last) < crate::hosts::health::HEALTH_PERIOD
        }) {
            return;
        }
        self.last_health = Some(now);
        let (state, read, active, row) = (
            Arc::clone(state),
            Arc::clone(&env.health),
            Arc::clone(&self.health_active),
            self.row.clone(),
        );
        // At most one bounded health job per host. Gate/SSH waits must not stall local sampling.
        self.health_job = thread::Builder::new()
            .name("ac-host-health".into())
            .spawn(move || {
                let watched = || {
                    active.load(Ordering::SeqCst)
                        && lock(&state)
                            .leases
                            .watched(Instant::now())
                            .contains(&row.id)
                };
                if let Some(health) = read(&row, &watched) {
                    let mut state = lock(&state);
                    // A job may finish after its lease ended, or after this host was watched anew.
                    if !active.load(Ordering::SeqCst)
                        || !state.leases.watched(Instant::now()).contains(&row.id)
                    {
                        return;
                    }
                    let entry = state.remote.entry(row.id).or_default();
                    if let Some(snapshot) = &mut entry.snapshot {
                        snapshot.health = Some(health.clone());
                    }
                    entry.health = Some(health);
                }
            })
            .ok();
    }

    /// The row is cloned here, once per lease: an edited row (a new alias, a new folder) applies at the next lease.
    /// Whether the host is still wanted at all is asked again at every pass (`probe_candidates`), so a host that is
    /// switched off is ended within a tick.
    fn new(row: &HostRow) -> Self {
        Self {
            last_health: None,
            health_job: None,
            health_active: Arc::new(AtomicBool::new(true)),
            row: row.clone(),
            distro: row.distro.clone().unwrap_or_default(),
            debounce: Debounce::default(),
            fed: false,
            probe: None,
            restart_after: 0,
            backoff: Backoff::default(),
        }
    }

    fn end_probe(&mut self, reads: u64, limit: Duration) {
        if let Some(running) = self.probe.take() {
            running.stop(limit);
        }
        self.restart_after = reads;
    }

    /// SSH: the probe ended, or did not start, at `now`. The next try waits 10 s after a probe that showed a block (a
    /// good connection that dropped), else twice as long as the wait before: 20 s, 40 s, up to 320 s. A host that is
    /// down, or that refuses the key, is never asked in a loop.
    fn retry_later(&mut self, now: Instant, seen: bool) {
        let wait = &mut self.backoff;
        wait.fails = if seen { 0 } else { (wait.fails + 1).min(5) };
        wait.retry_at = Some(now + Duration::from_secs(10 << wait.fails));
    }

    /// An SSH probe ended by itself. 255 is what `ssh` exits with when it could not connect or lost the connection
    /// (`BatchMode` never asks anything): the host is "unreachable". Any other end leaves no numbers and no word.
    fn ssh_ended(&mut self, now: Instant, state: &Mutex<State>, limit: Duration) {
        let Some(mut running) = self.probe.take() else {
            return;
        };
        let code = running.child.exit_code(EXIT_WAIT);
        let seen = running.seen.load(Ordering::SeqCst);
        running.stop(limit);
        self.retry_later(now, seen);
        let mut state = lock(state);
        if code == Some(255) {
            state.set_remote_state(&self.row.id, HostState::Unreachable);
        } else {
            state.clear_remote(&self.row.id);
        }
    }

    /// SSH has no `--running` read and no debounce: a watched host gets its probe as soon as its wait is over.
    fn ssh_step(&mut self, now: Instant, state: &Arc<Mutex<State>>, env: &mut Env) {
        if self.probe.is_some() || self.backoff.retry_at.is_some_and(|at| now < at) {
            return;
        }
        match start_probe(state, env, &self.row) {
            Ok(running) => self.probe = Some(running),
            Err(error) => {
                tracing::debug!(%error, host = %self.row.id, "could not start the probe process");
                self.retry_later(now, false);
            }
        }
    }
}

/// Starts the probe process of a host and the reader thread `ac-probe-<host id>` that turns its blocks into
/// snapshots of the host. The first block gives no CPU percentage yet; every later one is compared with the block
/// before it and stamped with OUR clock.
fn start_probe(state: &Arc<Mutex<State>>, env: &mut Env, host: &HostRow) -> io::Result<Running> {
    let mut child = (env.spawn)(host)?;
    let stdout = child
        .take_stdout()
        .ok_or_else(|| io::Error::other("the probe has no stdout"))?;
    let (shared, id, now_ms) = (Arc::clone(state), host.id.clone(), env.now_ms);
    let health = Arc::new(Mutex::new(ProbeHealth::new((env.clock)())));
    let observed_health = health.clone();
    let observed_state = shared.clone();
    let observed_id = id.clone();
    let (ended, seen) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (flag, saw, clock) = (
        Arc::clone(&ended),
        Arc::clone(&seen),
        Arc::clone(&env.clock),
    );
    let reader = thread::Builder::new()
        .name(format!("ac-probe-{}", host.id))
        .spawn(move || {
            remote::read_probe_observed(
                stdout,
                || clock(),
                now_ms,
                |reading| {
                    // `Running::stop` sets the flag before `forget` clears the numbers, and both look at the state
                    // under its lock: a reader that outlived its probe cannot bring old numbers back
                    let mut state = lock(&shared);
                    if !flag.load(Ordering::SeqCst) {
                        saw.store(true, Ordering::SeqCst);
                        state.publish_remote(&id, reading);
                    }
                },
                |now, readable| {
                    let mut state = lock(&observed_state);
                    if !flag.load(Ordering::SeqCst) {
                        let mut health = observed_health.lock().unwrap();
                        health.block(now, readable);
                        if health.no_data(now) {
                            state.set_remote_state(&observed_id, HostState::NoData);
                        }
                    }
                },
            );
        })?;
    Ok(Running {
        health,
        reader,
        child,
        ended,
        seen,
    })
}

/// The probe processes of the watched WSL and SSH hosts: one per host, started and ended by [`RemoteProbes::pass`],
/// which the sampler thread calls on every tick. Owned by that thread; dropping it ends every probe.
struct RemoteProbes {
    state: Arc<Mutex<State>>,
    env: Env,
    hosts: BTreeMap<String, Host>,
    /// The names of the latest successful `--running` read.
    running_now: Vec<String>,
    /// When the last SCHEDULED read was made (every 10 s); a read forced by a new host does not move it.
    last_scheduled: Option<Instant>,
    /// A host was added that no read has judged yet.
    force_read: bool,
    last_ok: Option<Instant>,
    /// Successful reads since something was last watched.
    reads: u64,
    /// How long ending a probe waits for its reader.
    join_limit: Duration,
    /// The wait of every SSH host whose lease ended, and when it ended: put back when the host is watched again, and
    /// dropped after [`WAIT_KEPT`] without a watch.
    waits: BTreeMap<String, (Backoff, Instant)>,
}

impl RemoteProbes {
    fn new(state: Arc<Mutex<State>>, env: Env) -> Self {
        Self {
            state,
            env,
            hosts: BTreeMap::new(),
            running_now: Vec::new(),
            last_scheduled: None,
            force_read: false,
            last_ok: None,
            reads: 0,
            join_limit: JOIN_LIMIT,
            waits: BTreeMap::new(),
        }
    }

    /// One look at what is watched, with `now` as the clock. `wanted` is the row of every WSL and SSH host whose
    /// lease is alive.
    ///
    /// - A host that nobody watches any more: its probe is ended and its numbers are dropped. Nothing watched at all:
    ///   no process and no `--running` read.
    /// - While something is watched, `wsl.exe -l -q --running` is read every 10 s (it starts nothing) and each read
    ///   goes through the host's [`Debounce`]. A host that is new gets one more read at once, which judges that host
    ///   only; a failed read judges nobody.
    /// - A distro that the debounce calls Running AND that the latest read lists gets ONE probe process. Nothing is
    ///   ever started for a distro that the latest read lacks, however the debounce stands: `wsl.exe -d` would boot it.
    /// - A probe that ends by itself most likely means the distro stopped. It is not restarted before a `--running`
    ///   read that is newer than its end lists the distro again, and the host becomes Stopped only through the
    ///   debounce. A probe that cannot start waits for the next read too, so a failing one cannot spin.
    /// - An SSH host has none of that: its probe starts at once and ends only when ssh ends. The next try waits as
    ///   [`Host::retry_later`] says, also after the lease ended and the host is watched again (for [`WAIT_KEPT`]), and
    ///   `wsl.exe` is not read when only SSH hosts are watched.
    fn pass(&mut self, now: Instant, wanted: &[HostRow]) {
        let reopen = std::mem::take(&mut lock(&self.state).reopen);
        for id in reopen {
            if let Some(host) = self.hosts.get_mut(&id) {
                host.end_probe(self.reads, self.join_limit);
                host.backoff = Backoff::default();
                self.force_read |= host.row.kind == HostKind::Wsl;
                lock(&self.state).clear_remote(&id);
            }
            self.waits.remove(&id);
        }
        self.waits
            .retain(|_, (_, since)| now.saturating_duration_since(*since) < WAIT_KEPT);
        let gone: Vec<String> = self
            .hosts
            .keys()
            .filter(|id| !wanted.iter().any(|row| &row.id == *id))
            .cloned()
            .collect();
        for id in gone {
            self.forget(&id, now);
        }
        if wanted.is_empty() {
            self.last_scheduled = None;
            self.force_read = false;
            self.last_ok = None;
            self.running_now.clear();
            self.reads = 0;
            return;
        }
        for row in wanted {
            if !self.hosts.contains_key(&row.id) {
                let mut host = Host::new(row);
                if let Some((backoff, _)) = self.waits.remove(&row.id) {
                    host.backoff = backoff;
                }
                self.hosts.insert(row.id.clone(), host);
                // a WSL host that no read has judged yet: read now, not at the next 10 s mark
                self.force_read |= row.kind == HostKind::Wsl;
            }
        }
        let reads = self.reads;
        let join_limit = self.join_limit;
        for host in self.hosts.values_mut() {
            if let Some(probe) = &host.probe {
                publish_timeout(&self.state, &probe.health, &host.row.id, now);
            }
            if host.probe.as_ref().is_some_and(|p| p.reader.is_finished()) {
                if host.row.kind == HostKind::Ssh {
                    host.ssh_ended(now, &self.state, join_limit);
                } else {
                    host.end_probe(reads, join_limit);
                }
            }
        }
        let wsl_watched = self.hosts.values().any(|h| h.row.kind == HostKind::Wsl);
        let scheduled = wsl_watched
            && self
                .last_scheduled
                .is_none_or(|t| now.saturating_duration_since(t) >= READ_EVERY);
        if scheduled || self.force_read {
            if scheduled {
                self.last_scheduled = Some(now);
            }
            self.force_read = false;
            if let Some(list) = (self.env.running)() {
                for host in self
                    .hosts
                    .values_mut()
                    .filter(|h| h.row.kind == HostKind::Wsl)
                {
                    // a read that a new host forced judges that host only. The others are judged by the scheduled
                    // reads, so that watching more hosts cannot make a running one reach Stopped sooner.
                    if scheduled || !host.fed {
                        host.debounce.feed(remote::is_running(&list, &host.distro));
                        host.fed = true;
                    }
                }
                self.running_now = list;
                self.last_ok = Some(now);
                self.reads += 1;
            }
        }
        let fresh = self
            .last_ok
            .is_some_and(|t| now.saturating_duration_since(t) < READ_FRESH);
        let Self {
            state,
            env,
            hosts,
            running_now,
            reads,
            join_limit,
            ..
        } = self;
        for (id, host) in hosts.iter_mut() {
            if host.row.kind == HostKind::Ssh {
                host.ssh_step(now, state, env);
                host.health_step(now, state, env);
                continue;
            }
            if !host.fed {
                continue;
            }
            if !host.debounce.is_running() {
                host.end_probe(*reads, *join_limit);
                lock(state).set_remote_state(id, HostState::Stopped);
                continue;
            }
            lock(state).clear_remote_stopped(id);
            if fresh && remote::may_probe(&host.distro, running_now) {
                host.health_step(now, state, env);
            }
            if host.probe.is_none()
                && fresh
                && *reads > host.restart_after
                && remote::may_probe(&host.distro, running_now)
            {
                match start_probe(state, env, &host.row) {
                    Ok(running) => host.probe = Some(running),
                    Err(error) => {
                        tracing::debug!(%error, host = %id, "could not start the probe process");
                        host.restart_after = *reads;
                    }
                }
            }
        }
    }

    /// Ends the probe of a host that is no longer watched and drops its numbers. The wait of an SSH host stays.
    fn forget(&mut self, host_id: &str, now: Instant) {
        if let Some(mut host) = self.hosts.remove(host_id) {
            host.health_active.store(false, Ordering::SeqCst);
            if let Some(running) = host.probe.take() {
                running.stop(self.join_limit);
            }
            if host.backoff.retry_at.is_some() {
                self.waits.insert(host_id.into(), (host.backoff, now));
            }
        }
        lock(&self.state).clear_remote(host_id);
    }
}

impl Drop for RemoteProbes {
    fn drop(&mut self) {
        self.pass(Instant::now(), &[]);
    }
}

/// One pass of the sampler thread over the leases: which WSL and SSH hosts are watched right now, and what their
/// probes do.
fn remote_pass(
    state: &Mutex<State>,
    probes: &mut RemoteProbes,
    hosts: &dyn Fn() -> Vec<HostRow>,
    now: Instant,
) {
    let watched = lock(state).leases.watched(now);
    // the hosts list is asked for only when a WSL or SSH host is watched at all
    let wanted: Vec<HostRow> = if watched
        .iter()
        .any(|id| id.starts_with("wsl:") || id.starts_with("ssh:"))
    {
        hosts()
            .into_iter()
            .filter(|row| watched.contains(&row.id))
            .collect()
    } else {
        Vec::new()
    };
    probes.pass(now, &wanted);
}

/// Probe named WSL distributions and enabled SSH machines with a valid alias or checked endpoint.
/// Sessions and probes share endpoint validation. Missing checked metadata never falls back to an alias.
pub fn probe_candidates(list: Vec<HostRow>) -> Vec<HostRow> {
    list.into_iter()
        .filter(|host| match host.kind {
            HostKind::Wsl => host.distro.is_some(),
            HostKind::Ssh => host.enabled && crate::hosts::endpoint::validate(host).is_ok(),
            _ => false,
        })
        .collect()
}

/// A single local sampler. Dropping it wakes and joins its thread.
pub struct MonitorService {
    watchdog: Option<crate::hosts::watchdog::SamplerHandle>,
    state: Arc<Mutex<State>>,
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl MonitorService {
    pub(crate) fn set_limits_sampler(
        &self,
        sample: Box<dyn FnMut(Instant) -> Vec<crate::hosts::watchdog::LocalSample> + Send>,
        notify: Arc<dyn Fn(&crate::hosts::watchdog::Finding) + Send + Sync>,
    ) {
        if let Some(watchdog) = &self.watchdog {
            watchdog.configure(sample, notify);
        }
    }
    pub fn watchdog_report(&self, host_id: &str) -> crate::hosts::watchdog::WatchdogReport {
        self.watchdog
            .as_ref()
            .expect("production monitor has a watchdog")
            .report(host_id)
    }
    pub fn monitor_reopen(&self, host_id: String) {
        let mut state = lock(&self.state);
        state.leases.watch(&host_id, Instant::now());
        state.reopen.insert(host_id);
    }
    /// `deps` supplies current Team settings and the worktree-root drive mount (e.g. `C:`),
    /// or `None` when the drive is unknown. It runs once per tick on the sampler thread.
    /// `hosts` lists the rows that may be probed (see [`probe_candidates`]); it runs on the same thread, and only
    /// while a `wsl:` or `ssh:` host is watched. A watched host gets a probe process (see `RemoteProbes`).
    /// Neither may take a lock the caller holds while dropping the service: Drop joins that thread.
    pub fn start(
        db: Arc<crate::db::Db>,
        sink: Arc<dyn crate::events::EventSink>,
        deps: impl Fn() -> (TeamSettings, Option<String>) + Send + 'static,
        hosts: impl Fn() -> Vec<HostRow> + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::start_with(deps, hosts, Env::real(db, sink), TICK)
    }

    fn start_with(
        deps: impl Fn() -> (TeamSettings, Option<String>) + Send + 'static,
        hosts: impl Fn() -> Vec<HostRow> + Send + 'static,
        env: Env,
        tick: Duration,
    ) -> std::io::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        let watchdog = env.watchdog.as_ref().map(|w| w.handle.clone());
        let (stop, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("ac-monitor".into())
            .spawn(move || {
                // dropped when this thread ends: that ends every probe process and joins its reader
                let mut probes = RemoteProbes::new(Arc::clone(&shared), env);
                // PDH handles are not Send: create, use and drop them on this thread.
                let mut pdh = pdh::PdhSampler::open();
                let _ = pdh.collect();
                let mut pdh_failures = 0;
                let mut prev = local::cpu_times();
                let disks = local::disks();
                let uptime_s = local::uptime_s();
                lock(&shared).latest = Some(HostSnapshot {
                    health: None,
                    host_id: "local".into(),
                    state: HostState::Running,
                    sample: None,
                    per_core: Vec::new(),
                    disks,
                    net_rx_bps: None,
                    net_tx_bps: None,
                    uptime_s: Some(uptime_s),
                    alerts: Vec::new(),
                });
                while matches!(
                    receiver.recv_timeout(tick),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    if prev.is_none() {
                        prev = local::cpu_times();
                    }
                    let sample = prev.and_then(local::sample);
                    let reading = pdh.collect();
                    if pdh_should_reopen(&mut pdh_failures, reading.is_some()) {
                        pdh = pdh::PdhSampler::open();
                        let _ = pdh.collect();
                    }
                    let disks = local::disks();
                    let uptime = local::uptime_s();
                    let deps = deps();
                    lock(&shared).tick(&mut prev, |_| sample, reading, disks, uptime, deps);
                    remote_pass(&shared, &mut probes, &hosts, Instant::now());
                    if let Some(watchdog) = &mut probes.env.watchdog {
                        let state = shared.clone();
                        watchdog.tick(
                            Instant::now(),
                            Arc::new(move |id| {
                                lock(&state)
                                    .leases
                                    .watched(Instant::now())
                                    .iter()
                                    .any(|host| host == id)
                            }),
                        );
                    }
                }
            })?;
        Ok(Self {
            watchdog,
            state,
            stop,
            thread: Some(thread),
        })
    }

    /// Reads this computer's latest snapshot, for the team's CPU check (S-OPS-10).
    pub(crate) fn local_reader(&self) -> crate::team::LocalSnapshot {
        let state = self.state.clone();
        Arc::new(move || lock(&state).latest.clone())
    }

    /// This computer, then every remote host that has numbers to show or is known to be stopped.
    pub fn snapshot(&self) -> Vec<HostSnapshot> {
        let state = lock(&self.state);
        state
            .latest
            .iter()
            .cloned()
            .chain(state.remote.values().filter_map(|r| r.snapshot.clone()))
            .collect()
    }

    pub fn history(&self, host_id: &str) -> Vec<Sample> {
        let state = lock(&self.state);
        if host_id == "local" {
            state.ring.to_vec()
        } else {
            state
                .remote
                .get(host_id)
                .map(|r| r.ring.to_vec())
                .unwrap_or_default()
        }
    }

    pub fn watch(&self, host_id: &str) {
        self.watch_at(host_id, Instant::now());
    }

    pub fn watched(&self) -> Vec<String> {
        self.watched_at(Instant::now())
    }

    pub(crate) fn watch_at(&self, host_id: &str, now: Instant) {
        lock(&self.state).leases.watch(host_id, now);
    }

    pub(crate) fn watched_at(&self, now: Instant) -> Vec<String> {
        lock(&self.state).leases.watched(now)
    }
}

impl Drop for MonitorService {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::super::HostState;
    use super::*;

    // S-UB-13
    #[test]
    fn no_data_timeout_does_not_overwrite_concurrent_block() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let now = Instant::now();
        pass_at(&state, &mut probes, now, 0, &["ssh:box"]);
        let health = probes.hosts["ssh:box"]
            .probe
            .as_ref()
            .unwrap()
            .health
            .clone();
        let published = std::sync::atomic::AtomicBool::new(false);
        // Try the reader precisely after the timeout's health read, before publishing.
        // With the old health -> state order it publishes a valid block here,
        // then the stale timeout overwrites that block with NoData.
        publish_timeout_with(
            &state,
            &health,
            "ssh:box",
            now + Duration::from_secs(30),
            || {
                thread::scope(|scope| {
                    scope
                        .spawn(|| {
                            if let Ok(mut reading) = state.try_lock() {
                                health
                                    .lock()
                                    .unwrap()
                                    .block(now + Duration::from_secs(30), true);
                                reading.set_remote_state("ssh:box", HostState::Running);
                                published.store(true, Ordering::SeqCst);
                            }
                        })
                        .join()
                        .unwrap();
                });
            },
        );
        if published.load(Ordering::SeqCst) {
            assert_eq!(remote(&state, "ssh:box").unwrap().state, HostState::Running);
        } else {
            let mut reading = lock(&state);
            health
                .lock()
                .unwrap()
                .block(now + Duration::from_secs(30), true);
            reading.set_remote_state("ssh:box", HostState::Running);
        }
        assert_eq!(remote(&state, "ssh:box").unwrap().state, HostState::Running);
        drop(probes);
    }

    // S-UB-13
    #[test]
    fn no_data_after_30s_or_two_bad_blocks() {
        let now = Instant::now();
        let mut health = ProbeHealth::new(now);
        assert!(!health.no_data(now + Duration::from_secs(29)));
        assert!(health.no_data(now + Duration::from_secs(30)));
        health.block(now + Duration::from_secs(30), true);
        assert!(!health.no_data(now + Duration::from_secs(31)));
        health.block(now + Duration::from_secs(31), false);
        assert!(!health.no_data(now + Duration::from_secs(31)));
        health.block(now + Duration::from_secs(32), false);
        assert!(health.no_data(now + Duration::from_secs(32)));
        health.block(now + Duration::from_secs(33), true);
        assert!(!health.no_data(now + Duration::from_secs(33)));

        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let clock = Arc::new(Mutex::new(now));
        let reader_clock = clock.clone();
        probes.env.clock = Arc::new(move || *reader_clock.lock().unwrap());
        pass_at(&state, &mut probes, now, 0, &["ssh:box"]);
        pass_at(&state, &mut probes, now, 29, &["ssh:box"]);
        assert!(remote(&state, "ssh:box").is_none());
        pass_at(&state, &mut probes, now, 30, &["ssh:box"]);
        assert_eq!(remote(&state, "ssh:box").unwrap().state, HostState::NoData);
        *clock.lock().unwrap() = now + Duration::from_secs(30);
        fake.print(0, &block(1));
        wait_for("a valid block clears NoData", || {
            remote(&state, "ssh:box").filter(|s| s.state == HostState::Running)
        });
        *clock.lock().unwrap() = now + Duration::from_secs(31);
        fake.print(0, "@@begin 1\n@@end\n");
        wait_for("one unreadable block", || {
            (probes.hosts["ssh:box"]
                .probe
                .as_ref()
                .unwrap()
                .health
                .lock()
                .unwrap()
                .bad
                == 1)
                .then_some(())
        });
        assert_eq!(remote(&state, "ssh:box").unwrap().state, HostState::Running);
        *clock.lock().unwrap() = now + Duration::from_secs(32);
        fake.print(0, "@@begin bad\n@@end\n");
        wait_for("two unreadable blocks", || {
            remote(&state, "ssh:box").filter(|s| s.state == HostState::NoData)
        });
        *clock.lock().unwrap() = now + Duration::from_secs(33);
        fake.print(0, &block(2));
        wait_for("good data recovers", || {
            remote(&state, "ssh:box").filter(|s| s.state == HostState::Running)
        });
    }

    // S-UB-13
    #[test]
    fn reopen_replaces_probe_process() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let now = Instant::now();
        pass_at(&state, &mut probes, now, 0, &["ssh:box"]);
        assert_eq!(fake.spawned(), ["box"]);
        lock(&state).reopen.insert("ssh:box".into());
        pass_at(&state, &mut probes, now, 1, &["ssh:box"]);
        assert!(fake.pipes.lock().unwrap()[0].is_none());
        assert_eq!(fake.spawned(), ["box", "box"]);
        assert_eq!(fake.readers.load(SeqCst), 1);
        fake.print(1, &block(1));
        assert_eq!(
            wait_for("fresh probe", || remote(&state, "ssh:box")).state,
            HostState::Running
        );
        drop(probes);
        assert_eq!(fake.readers.load(SeqCst), 0);
    }

    fn sample(at_ms: u64, cpu_pct: f32) -> Sample {
        Sample {
            at_ms,
            cpu_pct,
            ram_used_mb: 700,
            ram_total_mb: 1000,
            swap_used_mb: 900,
            swap_total_mb: 1000,
        }
    }

    fn team() -> TeamSettings {
        TeamSettings {
            min_free_ram_mb: 200,
            min_free_disk_gb: 4,
            ..TeamSettings::default()
        }
    }

    // S-VM-7
    #[test]
    fn watch_lease_expires() {
        // Exercise the service boundary without a sampler or a real remote process.
        let (stop, _receiver) = mpsc::channel();
        let service = MonitorService {
            watchdog: None,
            state: Arc::new(Mutex::new(State::default())),
            stop,
            thread: None,
        };
        let t0 = Instant::now();
        service.watch_at("wsl:Ubuntu", t0);
        assert_eq!(service.watched(), ["wsl:Ubuntu"]);
        assert_eq!(
            service.watched_at(t0 + Duration::from_secs(29)),
            ["wsl:Ubuntu"]
        );
        service.watch_at("wsl:Ubuntu", t0 + Duration::from_secs(29));
        assert_eq!(
            service.watched_at(t0 + Duration::from_secs(30)),
            ["wsl:Ubuntu"]
        );
        assert_eq!(
            service.watched_at(t0 + Duration::from_secs(58)),
            ["wsl:Ubuntu"]
        );
        assert!(service.watched_at(t0 + Duration::from_secs(59)).is_empty());
        service.watch("local");
        assert_eq!(service.watched(), ["local"]);

        let t0 = Instant::now() + Duration::from_secs(30);
        service.watch_at("wsl:Debian", t0);
        assert_eq!(
            service.watched_at(t0 + Duration::from_secs(29)),
            ["wsl:Debian"]
        );
        assert!(service.watched_at(t0 + Duration::from_secs(30)).is_empty());
    }

    #[test]
    fn ring_keeps_last_hour() {
        let mut ring = Ring::default();
        for i in 0..721 {
            ring.push(sample(i * 5000, 0.0));
        }
        let history = ring.to_vec();
        assert_eq!(history.len(), 720);
        assert_eq!(history.first().unwrap().at_ms, 5000);
        assert_eq!(history.last().unwrap().at_ms, 3_600_000);
        assert!(history.windows(2).all(|w| w[0].at_ms < w[1].at_ms));
    }

    // S-VM-6
    #[test]
    fn alerts_cpu_60s_avg() {
        let mut history: Vec<_> = (0..=12).map(|i| sample(i * 5000, 90.0)).collect();
        assert_eq!(alerts(&history, None, &team()), [Alert::HighCpu]);
        assert_eq!(alerts(&history[1..], None, &team()), [Alert::HighCpu]);
        assert!(alerts(&history[2..], None, &team()).is_empty());
        for s in &mut history {
            s.cpu_pct = 50.0;
        }
        history.last_mut().unwrap().cpu_pct = 100.0;
        assert!(alerts(&history, None, &team()).is_empty());
        for s in &mut history {
            s.cpu_pct = 89.9;
        }
        assert!(alerts(&history, None, &team()).is_empty());
        history.insert(0, sample(0, 100.0));
        for s in &mut history[1..] {
            s.at_ms += 65_000;
        }
        assert!(alerts(&history, None, &team()).is_empty());
        assert!(alerts(&[], None, &team()).is_empty());
    }

    // S-VM-6
    #[test]
    fn alerts_ram_disk_use_team_thresholds() {
        let mut s = sample(0, 0.0);
        s.ram_used_mb = 801;
        assert_eq!(
            alerts(&[s.clone()], Some(3.9), &team()),
            [Alert::LowRam, Alert::LowDisk]
        );
        assert_eq!(alerts(&[s.clone()], None, &team()), [Alert::LowRam]);
        s.ram_used_mb = 800;
        assert!(alerts(&[s.clone()], Some(4.0), &team()).is_empty());
        s.ram_used_mb = u64::MAX;
        assert_eq!(alerts(&[s], Some(100.0), &team()), [Alert::LowRam]);
        assert_eq!(alerts(&[], Some(0.0), &team()), [Alert::LowDisk]);
    }

    // S-VM-6
    #[test]
    fn zero_threshold_off() {
        let mut s = sample(0, 0.0);
        s.ram_used_mb = s.ram_total_mb;
        assert_eq!(
            alerts(&[s.clone()], Some(0.0), &team()),
            [Alert::LowRam, Alert::LowDisk]
        );
        let off = TeamSettings {
            min_free_ram_mb: 0,
            min_free_disk_gb: 0,
            ..team()
        };
        assert!(alerts(&[s], Some(0.0), &off).is_empty());
    }

    #[test]
    fn lease_ends_30s_after_last_watch() {
        let now = Instant::now();
        let mut leases = WatchLeases::default();
        assert!(leases.watched(now).is_empty());
        leases.watch("a", now);
        leases.watch("b", now);
        leases.watch("a", now + Duration::from_secs(20));
        assert_eq!(leases.watched(now + Duration::from_secs(30)), ["a"]);
        assert_eq!(leases.watched(now + Duration::from_secs(49)), ["a"]);
        assert!(leases.watched(now + Duration::from_secs(50)).is_empty());
    }

    #[test]
    fn tick_builds_local_snapshot() {
        let baseline = local::CpuTimes {
            idle: 1,
            kernel: 2,
            user: 3,
        };
        let next = local::CpuTimes {
            idle: 2,
            kernel: 3,
            user: 4,
        };
        let mut prev = Some(baseline);
        let mut state = State::default();
        let disk = DiskUsage {
            mount: "D:".into(),
            free_gb: 2.0,
            total_gb: 100.0,
        };
        state.tick(
            &mut prev,
            |p| {
                assert_eq!(p, baseline);
                Some((sample(123, 12.0), next))
            },
            Some(PdhReading {
                per_core: vec![10.0, 14.0],
                net_rx_bps: Some(1234),
                net_tx_bps: Some(5678),
                page_file_pct: Some(25.0),
            }),
            vec![disk.clone()],
            42,
            (team(), Some("d:".into())),
        );
        let snapshot = state.latest.as_ref().expect("tick must publish a snapshot");
        assert_eq!(snapshot.host_id, "local");
        assert_eq!(snapshot.state, HostState::Running);
        assert_eq!(snapshot.sample.as_ref().unwrap().at_ms, 123);
        assert_eq!(snapshot.sample.as_ref().unwrap().swap_used_mb, 250);
        assert_eq!(snapshot.per_core, [10.0, 14.0]);
        assert_eq!(snapshot.net_rx_bps, Some(1234));
        assert_eq!(snapshot.net_tx_bps, Some(5678));
        assert_eq!(snapshot.disks, [disk]);
        assert_eq!(snapshot.uptime_s, Some(42));
        assert_eq!(snapshot.alerts, [Alert::LowDisk]);
        assert_eq!(prev, Some(next));
        assert_eq!(state.ring.to_vec(), [snapshot.sample.clone().unwrap()]);
        state.tick(&mut prev, |_| None, None, vec![], 43, (team(), None));
        assert_eq!(prev, Some(next), "failed sample must keep baseline");
        assert_eq!(
            state.ring.to_vec().len(),
            1,
            "failed tick must not invent history"
        );
        let snapshot = state.latest.as_ref().unwrap();
        assert_eq!(snapshot.sample, state.ring.0.back().cloned());
        assert_eq!(snapshot.per_core, [10.0, 14.0]);
        assert_eq!(snapshot.net_rx_bps, Some(1234));
        assert_eq!(snapshot.net_tx_bps, Some(5678));
        state.tick(
            &mut prev,
            |_| Some((sample(456, 0.0), baseline)),
            None,
            vec![],
            44,
            (team(), None),
        );
        let snapshot = state.latest.as_ref().unwrap();
        assert_eq!(snapshot.sample.as_ref().unwrap().swap_used_mb, 900);
        assert_eq!(snapshot.per_core, [10.0, 14.0]);
        assert_eq!(snapshot.net_rx_bps, Some(1234));
        assert_eq!(snapshot.net_tx_bps, Some(5678));

        // A failed local sample still uses the newest history for resource alerts.
        state.ring.push(sample(60_000, 95.0));
        for i in 1..=12 {
            let mut s = sample(60_000 + i * 5000, 95.0);
            s.ram_used_mb = 950;
            state.ring.push(s);
        }
        state.tick(&mut prev, |_| None, None, vec![], 45, (team(), None));
        assert_eq!(
            state.latest.as_ref().unwrap().alerts,
            [Alert::HighCpu, Alert::LowRam]
        );
    }

    #[test]
    fn tick_clamps_page_file_percent() {
        let baseline = local::CpuTimes {
            idle: 1,
            kernel: 2,
            user: 3,
        };
        for (pct, expected) in [(-10.0, 0), (150.0, 1000), (25.0, 250)] {
            let mut state = State::default();
            state.tick(
                &mut Some(baseline),
                |_| Some((sample(0, 0.0), baseline)),
                Some(PdhReading {
                    page_file_pct: Some(pct),
                    ..PdhReading::default()
                }),
                vec![],
                0,
                (team(), None),
            );
            assert_eq!(
                state.latest.unwrap().sample.unwrap().swap_used_mb,
                expected,
                "page-file percent {pct}"
            );
        }
    }

    #[test]
    fn pdh_reopens_after_3_failures() {
        let mut failures = 0;
        for _ in 0..2 {
            assert!(!pdh_should_reopen(&mut failures, false));
        }
        assert_eq!(failures, 2);
        assert!(!pdh_should_reopen(&mut failures, true));
        assert_eq!(failures, 0, "a reading breaks the failure streak");
        for _ in 0..2 {
            assert!(!pdh_should_reopen(&mut failures, false));
        }
        assert!(pdh_should_reopen(&mut failures, false));
        assert_eq!(failures, 0, "reopening starts a new failure streak");
        assert!(!pdh_should_reopen(&mut failures, false));
    }

    #[test]
    fn service_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MonitorService>();
    }

    #[cfg(windows)]
    #[test]
    fn service_starts_and_stops() {
        let service = MonitorService::start(
            Arc::new(crate::db::Db::open_in_memory().unwrap()),
            Arc::new(crate::events::NullSink),
            || (team(), None),
            Vec::new,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let first = loop {
            let snapshots = service.snapshot();
            if !snapshots.is_empty() {
                break snapshots;
            }
            assert!(
                Instant::now() < deadline,
                "gave up waiting for the first snapshot"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].state, HostState::Running);
        assert!(first[0].sample.is_none());
        assert!(first[0].uptime_s.is_some());
        assert!(first[0].alerts.is_empty());
        let deadline = Instant::now() + Duration::from_secs(20);
        while service.history("local").is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!service.history("local").is_empty());
        assert!(service.history("missing").is_empty());
        service.watch("remote");
        assert_eq!(service.watched(), ["remote"]);
        let stop = Instant::now();
        drop(service);
        assert!(
            stop.elapsed() < Duration::from_secs(1),
            "drop must wake and join the thread"
        );
    }

    // --- the probe processes of watched WSL hosts, against a pretend host: no process and no WSL in these tests

    use std::io::Read;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};

    use crate::hosts::exec::rows;

    /// The pretend host: what `--running` says and the pipes of the probe processes it was asked to start.
    #[derive(Default)]
    struct Fake {
        running: Mutex<Option<Vec<String>>>,
        reads: AtomicUsize,
        spawned: Mutex<Vec<String>>,
        /// One sender per started probe; `None` once that process ended (killed, or by itself).
        pipes: Mutex<Vec<Option<mpsc::Sender<Vec<u8>>>>>,
        /// Pipes that a reader thread still holds.
        readers: AtomicUsize,
        /// A process that does not end when it is told to: its pipe stays open.
        stubborn: AtomicBool,
        /// What each started probe exited with, once it ended by itself (`None`: it runs, or it was ended by us).
        exits: Mutex<Vec<Option<i32>>>,
    }

    impl Fake {
        fn new(running: &[&str]) -> Arc<Fake> {
            let fake = Arc::new(Fake::default());
            fake.set_running(Some(running));
            fake
        }

        fn set_running(&self, running: Option<&[&str]>) {
            *self.running.lock().unwrap() =
                running.map(|names| names.iter().map(|n| n.to_string()).collect());
        }

        fn spawned(&self) -> Vec<String> {
            self.spawned.lock().unwrap().clone()
        }

        /// Probe `n` prints `text`.
        fn print(&self, n: usize, text: &str) {
            self.pipes.lock().unwrap()[n]
                .as_ref()
                .expect("the probe still runs")
                .send(text.as_bytes().to_vec())
                .unwrap();
        }

        /// Probe `n` ends: killed, or by itself because its distro stopped.
        fn end(&self, n: usize) {
            self.pipes.lock().unwrap()[n] = None;
        }

        /// Probe `n` ends by itself with `code`: ssh exits 255 when it could not connect or lost the connection.
        fn end_with(&self, n: usize, code: i32) {
            self.exits.lock().unwrap()[n] = Some(code);
            self.end(n);
        }
    }

    /// The read end of a pretend probe's stdout; its end of file is the end of the process.
    struct Pipe {
        rx: mpsc::Receiver<Vec<u8>>,
        pending: Vec<u8>,
        fake: Arc<Fake>,
    }

    impl Read for Pipe {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pending.is_empty() {
                match self.rx.recv() {
                    Ok(chunk) => self.pending = chunk,
                    Err(_) => return Ok(0),
                }
            }
            let n = out.len().min(self.pending.len());
            out[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            Ok(n)
        }
    }

    impl Drop for Pipe {
        fn drop(&mut self) {
            self.fake.readers.fetch_sub(1, SeqCst);
        }
    }

    fn fake_env(fake: &Arc<Fake>) -> Env {
        let (for_read, for_spawn) = (Arc::clone(fake), Arc::clone(fake));
        Env {
            watchdog: None,
            health: Arc::new(|_, _| None),
            running: Box::new(move || {
                for_read.reads.fetch_add(1, SeqCst);
                for_read.running.lock().unwrap().clone()
            }),
            spawn: Box::new(move |row| {
                let (tx, rx) = mpsc::channel();
                let n = {
                    let mut pipes = for_spawn.pipes.lock().unwrap();
                    pipes.push(Some(tx));
                    pipes.len() - 1
                };
                for_spawn.exits.lock().unwrap().push(None);
                // the distro of a WSL host, the alias of an SSH host
                let name = row.distro.clone().or_else(|| row.target.clone());
                for_spawn
                    .spawned
                    .lock()
                    .unwrap()
                    .push(name.unwrap_or_default());
                for_spawn.readers.fetch_add(1, SeqCst);
                let (killer, asked) = (Arc::clone(&for_spawn), Arc::clone(&for_spawn));
                Ok(ProbeChild::new(
                    Box::new(Pipe {
                        rx,
                        pending: Vec::new(),
                        fake: Arc::clone(&for_spawn),
                    }),
                    // killing the process closes its pipe, unless it is a stubborn one
                    Box::new(move || {
                        if !killer.stubborn.load(SeqCst) {
                            killer.end(n);
                        }
                    }),
                )
                .with_exit(Box::new(move |_wait| asked.exits.lock().unwrap()[n])))
            }),
            now_ms: || 1_800_000_000_000,
            // every look at the clock is 10 s after the one before: blocks are never too close together
            clock: {
                let (base, ticks) = (Instant::now(), AtomicU64::new(0));
                Arc::new(move || base + Duration::from_secs(10 * ticks.fetch_add(1, SeqCst)))
            },
        }
    }

    fn new_probes(fake: &Arc<Fake>) -> (Arc<Mutex<State>>, RemoteProbes) {
        let state = Arc::new(Mutex::new(State::default()));
        let probes = RemoteProbes::new(Arc::clone(&state), fake_env(fake));
        (state, probes)
    }

    // S-UB-6
    #[test]
    fn health_read_does_not_block_sampler() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let (started, reading) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let blocked = Mutex::new(blocked);
        probes.env.health = Arc::new(move |_, _| {
            started.send(()).unwrap();
            blocked.lock().unwrap().recv().unwrap();
            None
        });
        let (done, finished) = mpsc::channel();
        let sampler = thread::spawn(move || {
            lock(&state).leases.watch("ssh:box", Instant::now());
            remote_pass(&state, &mut probes, &known_hosts, Instant::now());
            done.send(()).unwrap();
            probes
        });
        reading.recv_timeout(Duration::from_secs(3)).unwrap();
        let responsive = finished.recv_timeout(Duration::from_secs(1)).is_ok();
        release.send(()).unwrap();
        drop(sampler.join().unwrap());
        assert!(
            responsive,
            "a gated health read must not block the monitor sampler"
        );
    }

    // S-UB-6
    #[test]
    fn health_every_60s_only_while_watched() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        probes.env.health = Arc::new(move |_, _| {
            counted.fetch_add(1, SeqCst);
            None
        });
        let base = Instant::now();
        pass_at(&state, &mut probes, base, 0, &[]);
        assert_eq!(calls.load(SeqCst), 0);
        for t in [0, 20, 40, 59] {
            pass_at(&state, &mut probes, base, t, &["ssh:box"]);
        }
        assert_eq!(calls.load(SeqCst), 1);
        pass_at(&state, &mut probes, base, 60, &["ssh:box"]);
        assert_eq!(calls.load(SeqCst), 2);
        pass_at(&state, &mut probes, base, 90, &[]);
        pass_at(&state, &mut probes, base, 150, &[]);
        assert_eq!(calls.load(SeqCst), 2);
    }

    // S-UB-6
    #[test]
    fn stopped_distro_never_read() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        probes.env.health = Arc::new(move |_, _| {
            counted.fetch_add(1, SeqCst);
            None
        });
        let base = Instant::now();
        for t in [0, 10, 20, 60] {
            pass_at(&state, &mut probes, base, t, &["wsl:Ubuntu"]);
        }
        assert_eq!(calls.load(SeqCst), 0);
        fake.set_running(Some(&["Ubuntu"]));
        for t in [70, 80, 90] {
            pass_at(&state, &mut probes, base, t, &["wsl:Ubuntu"]);
        }
        assert_eq!(calls.load(SeqCst), 1);
        fake.set_running(Some(&[]));
        for t in [100, 120, 150] {
            pass_at(&state, &mut probes, base, t, &["wsl:Ubuntu"]);
        }
        assert_eq!(calls.load(SeqCst), 1);
    }

    // S-UB-6
    #[test]
    fn incomplete_block_keeps_last_good() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let complete = include_str!("../../../../fixtures/protocol/ubuntu/health-2404.txt");
        let first = AtomicBool::new(true);
        probes.env.health = Arc::new(move |_, _| {
            let text = if first.swap(false, SeqCst) {
                complete
            } else {
                "@@boot\ntruncated"
            };
            crate::hosts::health::parse_health(text)
        });
        let base = Instant::now();
        pass_at(&state, &mut probes, base, 0, &["ssh:box"]);
        let good = lock(&state)
            .remote
            .get("ssh:box")
            .and_then(|r| r.health.clone());
        assert!(good.is_some(), "complete block must be published");
        fake.print(0, &block(1));
        assert_eq!(
            wait_for("snapshot with health", || remote(&state, "ssh:box")).health,
            good
        );
        for t in [20, 40, 60] {
            pass_at(&state, &mut probes, base, t, &["ssh:box"]);
        }
        assert_eq!(lock(&state).remote["ssh:box"].health, good);
        fake.print(0, &block(2));
        let snapshot = wait_for("new sample retaining health", || {
            remote(&state, "ssh:box").filter(|s| s.sample.is_some())
        });
        assert_eq!(snapshot.health, good);
    }

    /// The hosts the app knows and may probe: WSL distros and SSH hosts.
    fn known_hosts() -> Vec<HostRow> {
        let wsl = ["Ubuntu", "Debian", "Ubuntu-22.04", "docker-desktop"].map(rows::wsl);
        let ssh = ["box", "down"].map(rows::ssh);
        wsl.into_iter().chain(ssh).collect()
    }

    /// A pass `secs` seconds after `t0`, after the leases of `watch` were renewed at that moment.
    fn pass_at(
        state: &Arc<Mutex<State>>,
        probes: &mut RemoteProbes,
        t0: Instant,
        secs: u64,
        watch: &[&str],
    ) {
        let now = t0 + Duration::from_secs(secs);
        for id in watch {
            lock(state).leases.watch(id, now);
        }
        remote_pass(state, probes, &known_hosts, now);
        // Pretend transports return immediately; finish their jobs before assertions on this injected tick.
        for host in probes.hosts.values_mut() {
            if let Some(job) = host.health_job.take() {
                job.join().unwrap();
            }
        }
    }

    fn remote(state: &Arc<Mutex<State>>, id: &str) -> Option<HostSnapshot> {
        lock(state)
            .remote
            .get(id)
            .and_then(|entry| entry.snapshot.clone())
    }

    fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(found) = check() {
                return found;
            }
            assert!(Instant::now() < deadline, "gave up waiting for {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until the reader of the probe of `id` has seen the end of its pipe.
    fn wait_for_end(probes: &RemoteProbes, id: &str) {
        wait_for("the reader to end", || {
            probes
                .hosts
                .get(id)
                .and_then(|h| h.probe.as_ref())
                .filter(|p| p.reader.is_finished())
                .map(|_| ())
        });
    }

    /// A block of the pretend host, `n` counts 10 s steps: one core, 20 % busy per step, 1000 of 2000 MiB used.
    fn block(n: u64) -> String {
        format!(
            "@@begin {}\n@@stat\ncpu  {u} 0 {u} {i} 0 0 0 0 0 0\ncpu0 {u} 0 {u} {i} 0 0 0 0 0 0\n@@meminfo\nMemTotal: 2048000 kB\nMemAvailable: 1024000 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n@@net\n@@uptime\n{}.50 1.00\n@@df\n@@ss\n@@end\n",
            1_000 + 10 * n,
            60 + 10 * n,
            u = 100 * n,
            i = 800 * n,
        )
    }

    // S-VM-7
    #[test]
    fn probe_starts_on_lease_and_stops_after() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        // nobody watches: no read, no process
        pass_at(&state, &mut probes, t0, 0, &[]);
        assert_eq!((fake.reads.load(SeqCst), fake.spawned().len()), (0, 0));
        // a lease on one WSL host: one read, one probe, for that host and no other
        pass_at(&state, &mut probes, t0, 1, &["wsl:Ubuntu"]);
        assert_eq!(fake.reads.load(SeqCst), 1);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        assert_eq!(fake.readers.load(SeqCst), 1);
        // the first block has no CPU percentage yet, the second has; both say the host runs
        fake.print(0, &block(1));
        let first = wait_for("the first snapshot", || remote(&state, "wsl:Ubuntu"));
        assert_eq!(first.state, HostState::Running);
        assert!(first.sample.is_none() && first.per_core.is_empty());
        fake.print(0, &block(2));
        let second = wait_for("a sample", || {
            remote(&state, "wsl:Ubuntu").filter(|s| s.sample.is_some())
        });
        let sample = second.sample.clone().unwrap();
        assert_eq!(sample.at_ms, 1_800_000_000_000, "stamped with our clock");
        assert!((sample.cpu_pct - 20.0).abs() < 0.01, "{sample:?}");
        assert_eq!((sample.ram_used_mb, sample.ram_total_mb), (1_000, 2_000));
        assert_eq!(second.per_core.len(), 1);
        assert!(second.alerts.is_empty());
        assert_eq!(lock(&state).remote["wsl:Ubuntu"].ring.to_vec(), [sample]);
        // passes between two reads read nothing and keep the one probe; the next read is 10 s after the last
        pass_at(&state, &mut probes, t0, 6, &[]);
        assert_eq!(fake.reads.load(SeqCst), 1);
        pass_at(&state, &mut probes, t0, 11, &[]);
        assert_eq!(fake.reads.load(SeqCst), 2);
        // a renewed lease lives 30 s from its renewal
        pass_at(&state, &mut probes, t0, 21, &["wsl:Ubuntu"]);
        pass_at(&state, &mut probes, t0, 50, &[]);
        assert_eq!((fake.spawned().len(), fake.readers.load(SeqCst)), (1, 1));
        assert_eq!(fake.reads.load(SeqCst), 4);
        // 30 s after the last renewal the probe is ended and joined, and the old numbers are gone
        pass_at(&state, &mut probes, t0, 51, &[]);
        assert_eq!(fake.readers.load(SeqCst), 0, "the reader thread has ended");
        assert!(
            fake.pipes.lock().unwrap()[0].is_none(),
            "the process was ended"
        );
        assert!(remote(&state, "wsl:Ubuntu").is_none());
        assert_eq!(lock(&state).remote["wsl:Ubuntu"].ring.to_vec().len(), 1);
        // unwatched again: no reads, no process
        for secs in [61, 71, 81] {
            pass_at(&state, &mut probes, t0, secs, &[]);
        }
        assert_eq!((fake.reads.load(SeqCst), fake.spawned().len()), (4, 1));
        // watched later: a new probe
        pass_at(&state, &mut probes, t0, 100, &["wsl:Ubuntu"]);
        assert_eq!(fake.spawned(), ["Ubuntu", "Ubuntu"]);
        assert_eq!(fake.readers.load(SeqCst), 1);
        // dropping the probes (the service ends) leaves nothing behind
        drop(probes);
        assert_eq!(fake.readers.load(SeqCst), 0);
        assert!(fake.pipes.lock().unwrap().iter().all(Option::is_none));
    }

    // S-VM-2, S-VM-7
    #[test]
    fn probe_not_restarted_while_not_running() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["wsl:Ubuntu"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        // the probe ends by itself and the distro is gone: it must not be started again, that would boot it
        fake.end(0);
        wait_for_end(&probes, "wsl:Ubuntu");
        fake.set_running(Some(&[]));
        pass_at(&state, &mut probes, t0, 5, &watch);
        // two reads without it: the debounce still says Running, the latest read lacks it
        pass_at(&state, &mut probes, t0, 10, &watch);
        pass_at(&state, &mut probes, t0, 20, &watch);
        assert_eq!(
            fake.spawned(),
            ["Ubuntu"],
            "no process for a distro that is not running"
        );
        assert!(
            remote(&state, "wsl:Ubuntu").is_none(),
            "not stopped yet: one or two reads are not an answer"
        );
        // the third read in a row says Stopped
        pass_at(&state, &mut probes, t0, 30, &watch);
        assert_eq!(
            remote(&state, "wsl:Ubuntu").unwrap().state,
            HostState::Stopped
        );
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        assert_eq!(fake.readers.load(SeqCst), 0);
        // it runs again (the user started it): at once Running, and only now a probe
        fake.set_running(Some(&["Ubuntu"]));
        pass_at(&state, &mut probes, t0, 40, &watch);
        assert_eq!(fake.spawned(), ["Ubuntu", "Ubuntu"]);
        assert!(
            remote(&state, "wsl:Ubuntu").is_none(),
            "the stopped mark is gone, numbers follow the first block"
        );
    }

    // S-VM-7
    #[test]
    fn probe_restarts_only_after_a_read_that_lists_the_distro() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["wsl:Ubuntu"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        fake.end(0);
        wait_for_end(&probes, "wsl:Ubuntu");
        // the read that listed the distro is older than the end of its probe: no restart on it
        pass_at(&state, &mut probes, t0, 5, &watch);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        // a newer read lists it again: a glitch of the probe, not of the distro
        pass_at(&state, &mut probes, t0, 10, &watch);
        assert_eq!(fake.spawned(), ["Ubuntu", "Ubuntu"]);
    }

    // S-VM-7
    #[test]
    fn probe_that_cannot_start_waits_for_the_next_read() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let tries = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&tries);
        probes.env.spawn = Box::new(move |_| {
            counted.fetch_add(1, SeqCst);
            Err(io::Error::other("no wsl.exe"))
        });
        let t0 = Instant::now();
        let watch = ["wsl:Ubuntu"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(tries.load(SeqCst), 1);
        // not again on the passes between two reads, so a probe that fails at once cannot spin
        pass_at(&state, &mut probes, t0, 5, &watch);
        assert_eq!(tries.load(SeqCst), 1);
        pass_at(&state, &mut probes, t0, 10, &watch);
        assert_eq!(tries.load(SeqCst), 2);
        assert!(fake.spawned().is_empty());
    }

    // S-VM-7
    // An SSH host is probed through ssh (BatchMode, no prompt) like a WSL distro, while it is watched. It has no list
    // of running hosts to ask first: `wsl.exe` is never read for it.
    #[test]
    fn ssh_probe_starts_on_lease_and_stops_after() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        pass_at(&state, &mut probes, t0, 0, &[]);
        assert!(fake.spawned().is_empty());
        pass_at(&state, &mut probes, t0, 1, &["ssh:box"]);
        assert_eq!(fake.spawned(), ["box"]);
        assert_eq!(
            fake.reads.load(SeqCst),
            0,
            "no `--running` read for an SSH host"
        );
        // blocks give numbers as for WSL
        fake.print(0, &block(1));
        let first = wait_for("the first snapshot", || remote(&state, "ssh:box"));
        assert_eq!(first.state, HostState::Running);
        fake.print(0, &block(2));
        let second = wait_for("a sample", || {
            remote(&state, "ssh:box").filter(|s| s.sample.is_some())
        });
        assert!((second.sample.unwrap().cpu_pct - 20.0).abs() < 0.01);
        // renewed leases keep the one probe: nothing is read and nothing is started again
        for secs in [6, 11, 16] {
            pass_at(&state, &mut probes, t0, secs, &["ssh:box"]);
        }
        assert_eq!((fake.spawned().len(), fake.reads.load(SeqCst)), (1, 0));
        // 30 s after the last renewal the probe is ended, joined, and the old numbers are gone
        pass_at(&state, &mut probes, t0, 47, &[]);
        assert_eq!(fake.readers.load(SeqCst), 0, "the reader thread has ended");
        assert!(
            fake.pipes.lock().unwrap()[0].is_none(),
            "the process was ended"
        );
        assert!(remote(&state, "ssh:box").is_none());
        assert_eq!(fake.spawned().len(), 1);
        // watched again: a new probe; dropping the probes leaves nothing behind
        pass_at(&state, &mut probes, t0, 60, &["ssh:box"]);
        assert_eq!(fake.spawned(), ["box", "box"]);
        drop(probes);
        assert_eq!(fake.readers.load(SeqCst), 0);
    }

    // S-VM-7
    // A WSL host and an SSH host watched together: `--running` is read for the WSL host only, and a WSL host that
    // stops does not touch the SSH probe.
    #[test]
    fn ssh_and_wsl_hosts_are_probed_side_by_side() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["wsl:Ubuntu", "ssh:box"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(fake.reads.load(SeqCst), 1);
        // the hosts are walked by id: ssh before wsl
        assert_eq!(fake.spawned(), ["box", "Ubuntu"]);
        fake.set_running(Some(&[]));
        for secs in [10, 20, 30] {
            pass_at(&state, &mut probes, t0, secs, &watch);
        }
        assert_eq!(
            remote(&state, "wsl:Ubuntu").unwrap().state,
            HostState::Stopped
        );
        assert!(
            fake.pipes.lock().unwrap()[0].is_some(),
            "the SSH probe lives on"
        );
        assert_eq!(
            remote(&state, "ssh:box").unwrap().state,
            HostState::NoData,
            "after 30 s without a block the live SSH probe has no data"
        );
        assert_eq!(fake.spawned().len(), 2);
    }

    // S-VM-7
    // ssh exits 255 when it cannot connect, authenticate or verify the host key (BatchMode never asks) and when a
    // connection is lost: the host is "unreachable". The next try waits 20 s, then 40, 80 ... (at most 320 s) while
    // no block was seen, so an unreachable host or a refused key is never asked in a loop; a probe that showed a
    // block was a good connection and its end starts the count again at 10 s.
    #[test]
    fn ssh_exit_255_is_unreachable_and_never_retried_in_a_loop() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["ssh:down"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(fake.spawned(), ["down"]);
        fake.end_with(0, 255);
        wait_for_end(&probes, "ssh:down");
        pass_at(&state, &mut probes, t0, 5, &watch);
        assert_eq!(
            remote(&state, "ssh:down").unwrap().state,
            HostState::Unreachable
        );
        // the next try is 20 s after the end (at 25 s): however many passes come before, nothing starts
        for secs in [10, 15, 20, 24] {
            pass_at(&state, &mut probes, t0, secs, &watch);
            assert_eq!(fake.spawned().len(), 1, "at {secs} s");
        }
        pass_at(&state, &mut probes, t0, 25, &watch);
        assert_eq!(fake.spawned().len(), 2);
        assert_eq!(
            remote(&state, "ssh:down").unwrap().state,
            HostState::Unreachable,
            "still said until a block arrives"
        );
        // it fails again: the wait doubles (the end is seen at 30 s, the next try is at 70 s)
        fake.end_with(1, 255);
        wait_for_end(&probes, "ssh:down");
        pass_at(&state, &mut probes, t0, 30, &watch);
        for secs in [35, 45, 55, 65, 69] {
            pass_at(&state, &mut probes, t0, secs, &watch);
            assert_eq!(fake.spawned().len(), 2, "at {secs} s");
        }
        pass_at(&state, &mut probes, t0, 70, &watch);
        assert_eq!(fake.spawned().len(), 3);
        // this one shows a block and then drops: a good connection, the count starts again (10 s after the end)
        fake.print(2, &block(1));
        // a block takes the word "unreachable" back: the host answered
        let shown = wait_for("a block", || {
            remote(&state, "ssh:down").filter(|s| s.state == HostState::Running)
        });
        assert!(shown.sample.is_none(), "the first block has no percentage");
        fake.end_with(2, 255);
        wait_for_end(&probes, "ssh:down");
        pass_at(&state, &mut probes, t0, 75, &watch);
        assert_eq!(
            remote(&state, "ssh:down").unwrap().state,
            HostState::Unreachable
        );
        pass_at(&state, &mut probes, t0, 84, &watch);
        assert_eq!(fake.spawned().len(), 3);
        pass_at(&state, &mut probes, t0, 85, &watch);
        assert_eq!(fake.spawned().len(), 4);
        // never a read of WSL on the way
        assert_eq!(fake.reads.load(SeqCst), 0);
    }

    // S-VM-7
    // A probe that ends with another code than 255 drops the numbers, says nothing about the host, and waits too.
    #[test]
    fn ssh_probe_that_ends_otherwise_clears_the_numbers_and_waits() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["ssh:box"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(fake.spawned(), ["box"]);
        fake.print(0, &block(1));
        wait_for("numbers", || remote(&state, "ssh:box"));
        fake.end_with(0, 1);
        wait_for_end(&probes, "ssh:box");
        pass_at(&state, &mut probes, t0, 5, &watch);
        assert!(remote(&state, "ssh:box").is_none(), "old numbers are gone");
        // it had shown a block: the next try is 10 s after the end
        pass_at(&state, &mut probes, t0, 14, &watch);
        assert_eq!(fake.spawned().len(), 1);
        pass_at(&state, &mut probes, t0, 15, &watch);
        assert_eq!(fake.spawned().len(), 2);
    }

    // S-VM-7
    // The wait of an SSH host outlives its lease: watching a host that refuses us again does not ask it at once.
    // Two failures in a row: the second is seen at 30 s, so the next try is at 70 s. The lease ends 30 s after the
    // last watch (at 60 s) and the host is forgotten; watched again at 65 s, inside the wait, nothing starts.
    #[test]
    fn ssh_backoff_survives_the_end_of_the_lease() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["ssh:down"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        fake.end_with(0, 255);
        wait_for_end(&probes, "ssh:down");
        pass_at(&state, &mut probes, t0, 5, &watch);
        pass_at(&state, &mut probes, t0, 25, &watch);
        assert_eq!(fake.spawned().len(), 2);
        fake.end_with(1, 255);
        wait_for_end(&probes, "ssh:down");
        pass_at(&state, &mut probes, t0, 30, &watch);
        // nobody watches any more: the lease is over at 60 s, the host is forgotten and says nothing
        pass_at(&state, &mut probes, t0, 61, &[]);
        assert!(remote(&state, "ssh:down").is_none());
        for secs in [65, 66, 69] {
            pass_at(&state, &mut probes, t0, secs, &watch);
            assert_eq!(fake.spawned().len(), 2, "at {secs} s");
        }
        pass_at(&state, &mut probes, t0, 70, &watch);
        assert_eq!(fake.spawned().len(), 3, "the wait is over at 70 s");
    }

    // S-VM-7
    // The wait is forgotten after 10 minutes without a watch. One failure (a 20 s wait), the lease ends at 35 s; the
    // host is watched again 599 s after it was forgotten: the count is still there, the second failure in a row waits
    // 40 s. Watched again after 600 s: the count is gone, the first failure waits 20 s.
    #[test]
    fn ssh_backoff_is_forgotten_after_ten_minutes_unwatched() {
        for (unwatched, wait) in [(599, 40), (600, 20)] {
            let fake = Fake::new(&[]);
            let (state, mut probes) = new_probes(&fake);
            let t0 = Instant::now();
            let watch = ["ssh:down"];
            pass_at(&state, &mut probes, t0, 0, &watch);
            fake.end_with(0, 255);
            wait_for_end(&probes, "ssh:down");
            pass_at(&state, &mut probes, t0, 5, &watch);
            pass_at(&state, &mut probes, t0, 36, &[]);
            // the wait of 25 s is over by then, so a probe starts at once either way
            let back = 36 + unwatched;
            pass_at(&state, &mut probes, t0, back, &watch);
            assert_eq!(fake.spawned().len(), 2, "after {unwatched} s");
            fake.end_with(1, 255);
            wait_for_end(&probes, "ssh:down");
            pass_at(&state, &mut probes, t0, back + 5, &watch);
            let next = back + 5 + wait;
            pass_at(&state, &mut probes, t0, next - 1, &watch);
            assert_eq!(fake.spawned().len(), 2, "after {unwatched} s: too early");
            pass_at(&state, &mut probes, t0, next, &watch);
            assert_eq!(fake.spawned().len(), 3, "after {unwatched} s: on time");
        }
    }

    // S-VM-7
    // A probe that cannot start (no ssh.exe, a row that host_argv refuses) is tried again later, never in a loop,
    // and nothing is said about the host.
    #[test]
    fn ssh_probe_that_cannot_start_waits_longer_each_time() {
        let fake = Fake::new(&[]);
        let (state, mut probes) = new_probes(&fake);
        let tries = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&tries);
        probes.env.spawn = Box::new(move |_| {
            counted.fetch_add(1, SeqCst);
            Err(io::Error::other("no ssh.exe"))
        });
        let t0 = Instant::now();
        let watch = ["ssh:box"];
        pass_at(&state, &mut probes, t0, 0, &watch);
        assert_eq!(tries.load(SeqCst), 1);
        for secs in [5, 10, 15, 19] {
            pass_at(&state, &mut probes, t0, secs, &watch);
            assert_eq!(tries.load(SeqCst), 1, "at {secs} s");
        }
        pass_at(&state, &mut probes, t0, 20, &watch);
        assert_eq!(tries.load(SeqCst), 2);
        for secs in [30, 59] {
            pass_at(&state, &mut probes, t0, secs, &watch);
            assert_eq!(tries.load(SeqCst), 2, "at {secs} s");
        }
        pass_at(&state, &mut probes, t0, 60, &watch);
        assert_eq!(tries.load(SeqCst), 3);
        assert!(remote(&state, "ssh:box").is_none());
        assert!(fake.spawned().is_empty());
    }

    // S-VM-8
    // What the monitor may probe: a WSL row that names its distro (enabled or not: its numbers show as soon as it
    // runs) and an ENABLED SSH row that has its alias. This computer, a Docker container, a switched-off SSH host and
    // a row without a name are not probed.
    #[test]
    fn probe_candidates_are_wsl_rows_and_enabled_ssh_rows() {
        let mut off = rows::ssh("off");
        off.enabled = false;
        let dir = crate::testing::temp_dir();
        let mut direct = rows::ssh("direct");
        direct.id = "ssh:direct:38b41b84-90ce-4dd9-82c5-3008f08e4531".into();
        direct.ssh_checked = Some(true);
        direct.target = None;
        direct.ssh_endpoint = Some(crate::model::SshEndpoint {
            address: "host.test".into(),
            port: 22,
            user: "Dev".into(),
            key_path: Some(dir.path().join("key")),
            known_hosts: dir.path().join("known_hosts"),
        });
        let mut disabled = direct.clone();
        disabled.enabled = false;
        let mut lost = rows::ssh("lost");
        lost.ssh_checked = Some(true);
        let mut no_alias = rows::ssh("noalias");
        no_alias.target = None;
        let mut no_distro = rows::wsl("nodistro");
        no_distro.distro = None;
        let mut stopped_wsl = rows::wsl("Alpine");
        stopped_wsl.enabled = false;
        let mut local = rows::wsl("x");
        local.id = "local".into();
        local.kind = crate::model::HostKind::Local;
        local.distro = None;
        let list = vec![
            local,
            rows::wsl("Ubuntu"),
            stopped_wsl,
            no_distro,
            rows::ssh("box"),
            off,
            no_alias,
            direct,
            disabled,
            lost,
            rows::docker("ctr"),
        ];
        let ids: Vec<String> = probe_candidates(list).into_iter().map(|h| h.id).collect();
        assert_eq!(
            ids,
            [
                "wsl:Ubuntu",
                "wsl:Alpine",
                "ssh:box",
                "ssh:direct:38b41b84-90ce-4dd9-82c5-3008f08e4531"
            ]
        );
    }

    // S-VM-2
    #[test]
    fn host_watched_later_is_judged_by_a_fresh_read() {
        let fake = Fake::new(&["Ubuntu", "Debian"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        pass_at(&state, &mut probes, t0, 0, &["wsl:Ubuntu"]);
        assert_eq!(fake.reads.load(SeqCst), 1);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        // 3 s later a second host is watched: its state is not guessed from a read that never asked about it, and a
        // process is not started on a read that is older than the host's first pass
        pass_at(&state, &mut probes, t0, 3, &["wsl:Debian"]);
        assert_eq!(
            fake.reads.load(SeqCst),
            2,
            "a new host is judged by a read of its own"
        );
        assert_eq!(fake.spawned(), ["Ubuntu", "Debian"]);
        assert!(remote(&state, "wsl:Debian").is_none());
        // the read fails for a third host: nothing is known about it, so it is not said to be stopped
        fake.set_running(None);
        pass_at(&state, &mut probes, t0, 5, &["wsl:Ubuntu-22.04"]);
        assert_eq!(fake.reads.load(SeqCst), 3);
        assert!(remote(&state, "wsl:Ubuntu-22.04").is_none());
        // the next read that works judges it
        fake.set_running(Some(&["Ubuntu", "Debian"]));
        pass_at(&state, &mut probes, t0, 15, &[]);
        assert_eq!(
            remote(&state, "wsl:Ubuntu-22.04").unwrap().state,
            HostState::Stopped
        );
        assert_eq!(fake.spawned(), ["Ubuntu", "Debian"]);
    }

    // S-VM-2
    #[test]
    fn forced_read_judges_only_new_hosts() {
        let fake = Fake::new(&["Ubuntu"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let both = ["wsl:Ubuntu", "wsl:Debian"];
        pass_at(&state, &mut probes, t0, 0, &["wsl:Ubuntu"]);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
        // Debian is watched 3 s later, and Ubuntu is not in the read that this forces: that read judges Debian only
        fake.set_running(Some(&["Debian"]));
        pass_at(&state, &mut probes, t0, 3, &both);
        assert_eq!(fake.spawned(), ["Ubuntu", "Debian"]);
        // the scheduled reads, 10 s apart, are the ones that count a miss: Ubuntu has had one at 13 s and one at 23 s
        pass_at(&state, &mut probes, t0, 13, &both);
        pass_at(&state, &mut probes, t0, 23, &both);
        assert!(
            remote(&state, "wsl:Ubuntu").is_none(),
            "Ubuntu stays Running: two misses are not an answer"
        );
        assert!(
            fake.pipes.lock().unwrap()[0].is_some(),
            "its probe lives on"
        );
        // the third scheduled read says Stopped
        pass_at(&state, &mut probes, t0, 33, &both);
        assert_eq!(
            remote(&state, "wsl:Ubuntu").unwrap().state,
            HostState::Stopped
        );
        assert!(fake.pipes.lock().unwrap()[0].is_none());
        assert!(fake.pipes.lock().unwrap()[1].is_some(), "Debian runs on");
    }

    // S-VM-7
    #[test]
    fn detached_reader_does_not_publish_after_forget() {
        let fake = Fake::new(&["Ubuntu"]);
        // a process that does not end when it is told to: its pipe stays open and its reader cannot be joined
        fake.stubborn.store(true, SeqCst);
        let (state, mut probes) = new_probes(&fake);
        probes.join_limit = Duration::from_millis(50);
        let t0 = Instant::now();
        pass_at(&state, &mut probes, t0, 0, &["wsl:Ubuntu"]);
        fake.print(0, &block(1));
        wait_for("the first snapshot", || remote(&state, "wsl:Ubuntu"));
        // the lease ends: the probe is forgotten and its numbers dropped, the reader is left behind
        pass_at(&state, &mut probes, t0, 31, &[]);
        assert!(remote(&state, "wsl:Ubuntu").is_none());
        assert_eq!(fake.readers.load(SeqCst), 1, "the reader is still there");
        // it reads one more block, which would give a sample: nothing may be published any more
        fake.print(0, &block(2));
        thread::sleep(Duration::from_millis(150));
        assert!(remote(&state, "wsl:Ubuntu").is_none());
        assert!(lock(&state).remote["wsl:Ubuntu"].ring.to_vec().is_empty());
        // let the pretend process end, and the reader with it
        fake.end(0);
        wait_for("the reader to end", || {
            (fake.readers.load(SeqCst) == 0).then_some(())
        });
    }

    // S-VM-2
    #[test]
    fn stopped_distro_never_spawned() {
        let fake = Fake::new(&["Ubuntu", "docker-desktop"]);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        let watch = ["wsl:Ubuntu-22.04", "wsl:docker-desktop", "wsl:Debian"];
        for secs in [0, 10, 20, 30] {
            pass_at(&state, &mut probes, t0, secs, &watch);
        }
        // not in the read: never started, shown as stopped; Docker Desktop's distro is never probed even when listed
        assert!(fake.spawned().is_empty(), "{:?}", fake.spawned());
        for id in ["wsl:Ubuntu-22.04", "wsl:Debian"] {
            assert_eq!(
                remote(&state, id).unwrap().state,
                HostState::Stopped,
                "{id}"
            );
        }
        assert!(remote(&state, "wsl:docker-desktop").is_none());
        // a host that is not in the app's list is not watched at all
        pass_at(&state, &mut probes, t0, 40, &["wsl:Gone"]);
        assert!(fake.spawned().is_empty());
        assert!(remote(&state, "wsl:Gone").is_none());
    }

    // S-VM-7
    #[test]
    fn failed_running_read_starts_nothing() {
        let fake = Fake::new(&[]);
        fake.set_running(None);
        let (state, mut probes) = new_probes(&fake);
        let t0 = Instant::now();
        pass_at(&state, &mut probes, t0, 0, &["wsl:Ubuntu"]);
        // the read failed: nothing is known, so nothing is started and nothing is said to be stopped
        assert_eq!(fake.reads.load(SeqCst), 1);
        assert!(fake.spawned().is_empty());
        assert!(remote(&state, "wsl:Ubuntu").is_none());
        // a failed read is not repeated on every pass
        pass_at(&state, &mut probes, t0, 5, &[]);
        assert_eq!(fake.reads.load(SeqCst), 1);
        fake.set_running(Some(&["Ubuntu"]));
        pass_at(&state, &mut probes, t0, 10, &[]);
        assert_eq!(fake.spawned(), ["Ubuntu"]);
    }

    // S-VM-7
    #[cfg(windows)]
    #[test]
    fn service_runs_probes_on_its_tick() {
        let fake = Fake::new(&["Ubuntu"]);
        let (tick, ticks) = mpsc::channel();
        let service = MonitorService::start_with(
            move || {
                let _ = tick.send(());
                (team(), None)
            },
            || vec![rows::wsl("Ubuntu")],
            fake_env(&fake),
            Duration::from_millis(30),
        )
        .unwrap();
        assert!(service.snapshot().iter().all(|s| s.host_id == "local"));
        service.watch("wsl:Ubuntu");
        // Local sampler startup can be slow. Observe actual ticks before checking probe progress.
        let deadline = Instant::now() + Duration::from_secs(30);
        let next_tick = || {
            ticks
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("monitor tick");
        };
        while fake.spawned().is_empty() {
            next_tick();
        }
        fake.print(0, &block(1));
        fake.print(0, &block(2));
        let found = loop {
            next_tick();
            if let Some(sample) = service
                .snapshot()
                .into_iter()
                .find(|s| s.host_id == "wsl:Ubuntu" && s.sample.is_some())
            {
                break sample;
            }
        };
        assert_eq!(found.state, HostState::Running);
        assert_eq!(service.history("wsl:Ubuntu").len(), 1);
        assert_eq!(service.snapshot()[0].host_id, "local");
        // dropping the service ends the probe and joins its reader
        drop(service);
        assert_eq!(fake.readers.load(SeqCst), 0);
    }
}
