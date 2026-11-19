//! Local monitor sampling, bounded history, resource alerts and watch leases.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::{local, pdh, pdh::PdhReading, Alert, DiskUsage, HostSnapshot, HostState, Sample};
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

#[derive(Default)]
struct State {
    ring: Ring,
    latest: Option<HostSnapshot>,
    leases: WatchLeases,
}

impl State {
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

/// A single local sampler. Dropping it wakes and joins its thread.
pub struct MonitorService {
    state: Arc<Mutex<State>>,
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl MonitorService {
    /// `deps` supplies current Team settings and the worktree-root drive mount (e.g. `C:`),
    /// or `None` when the drive is unknown. It runs once per tick on the sampler thread.
    /// It must not take a lock the caller holds while dropping the service: Drop joins that thread.
    pub fn start(
        deps: impl Fn() -> (TeamSettings, Option<String>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        let (stop, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("ac-monitor".into())
            .spawn(move || {
                // PDH handles are not Send: create, use and drop them on this thread.
                let mut pdh = pdh::PdhSampler::open();
                let _ = pdh.collect();
                let mut pdh_failures = 0;
                let mut prev = local::cpu_times();
                let disks = local::disks();
                let uptime_s = local::uptime_s();
                lock(&shared).latest = Some(HostSnapshot {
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
                    receiver.recv_timeout(TICK),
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
                }
            })?;
        Ok(Self {
            state,
            stop,
            thread: Some(thread),
        })
    }

    pub fn snapshot(&self) -> Vec<HostSnapshot> {
        lock(&self.state).latest.iter().cloned().collect()
    }

    pub fn history(&self, host_id: &str) -> Vec<Sample> {
        if host_id == "local" {
            lock(&self.state).ring.to_vec()
        } else {
            Vec::new()
        }
    }

    pub fn watch(&self, host_id: &str) {
        lock(&self.state).leases.watch(host_id, Instant::now());
    }

    pub fn watched(&self) -> Vec<String> {
        lock(&self.state).leases.watched(Instant::now())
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
        let service = MonitorService::start(|| (team(), None)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while service.snapshot().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let snapshots = service.snapshot();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].state, HostState::Running);
        assert!(snapshots[0].sample.is_none());
        assert!(snapshots[0].uptime_s.is_some());
        assert!(snapshots[0].alerts.is_empty());
        let deadline = Instant::now() + Duration::from_secs(8);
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
}
