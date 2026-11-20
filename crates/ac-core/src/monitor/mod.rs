//! The resource monitor (ARCHITECTURE §13): what a computer is doing right now.

use std::collections::HashMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::proc::JobUsage;

pub mod info;
pub mod local;
pub mod pdh;
pub mod remote;
pub mod service;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostSnapshot {
    pub host_id: String,
    pub state: HostState,
    pub sample: Option<Sample>,
    pub per_core: Vec<f32>,
    pub disks: Vec<DiskUsage>,
    #[ts(type = "number | null")]
    pub net_rx_bps: Option<u64>,
    #[ts(type = "number | null")]
    pub net_tx_bps: Option<u64>,
    #[ts(type = "number | null")]
    pub uptime_s: Option<u64>,
    pub alerts: Vec<Alert>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HostState {
    Running,
    Stopped,
    Unreachable,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Alert {
    HighCpu,
    LowRam,
    LowDisk,
}

/// What one session's whole process tree uses now (S-VM-4): the agent and what it started. `cpu_pct` is the share of
/// the whole computer, like `Sample::cpu_pct`; `ram_mb` is MiB. A session with no process in a job is not listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionUsage {
    pub session_id: String,
    pub cpu_pct: f32,
    #[ts(type = "number")]
    pub ram_mb: u64,
    pub processes: u32,
}

const MIB: u64 = 1024 * 1024;

/// Each job's CPU total (100 ns ticks) and when it was read: what the next reading is measured against.
pub(crate) type CpuMarks = HashMap<String, (u64, Instant)>;

/// One [`SessionUsage`] per reading of `raw`, in its order (S-VM-4). The key of a reading is its terminal key or its
/// session id; [`by_session`] turns keys into sessions.
///
/// CPU is the share of the WHOLE computer, like `Sample::cpu_pct` (Task Manager style): the CPU time the tree used since
/// its mark, over the wall time since then times the logical `cores`, clamped to 0..=100. A key with no mark (first
/// sight), a clock that did not move, and a total that went backwards (a new job under the same key) read 0.0. `marks`
/// ends holding exactly the keys of `raw` at `now`, so what is gone is forgotten.
pub(crate) fn session_usage(
    marks: &mut CpuMarks,
    now: Instant,
    cores: u32,
    raw: Vec<(String, JobUsage)>,
) -> Vec<SessionUsage> {
    let cores = f64::from(cores.max(1));
    let mut next = CpuMarks::with_capacity(raw.len());
    let rows = raw
        .into_iter()
        .map(|(session_id, job)| {
            let cpu_pct = marks.get(&session_id).map_or(0.0, |&(cpu, at)| {
                let wall_ticks = now.saturating_duration_since(at).as_nanos() as f64 / 100.0;
                let used_ticks = job.cpu_100ns.saturating_sub(cpu) as f64;
                if wall_ticks > 0.0 {
                    (used_ticks * 100.0 / (wall_ticks * cores)).clamp(0.0, 100.0) as f32
                } else {
                    0.0
                }
            });
            next.insert(session_id.clone(), (job.cpu_100ns, now));
            SessionUsage {
                session_id,
                cpu_pct,
                ram_mb: job.ram_bytes / MIB,
                processes: job.processes,
            }
        })
        .collect();
    *marks = next;
    rows
}

/// One row per session, sorted by id (S-VM-4). A chat session's shell terminal (`<id>:shell`, see
/// `sessions::terminal::terminal_key`) counts for the session; any other key with a colon (a sign-in terminal,
/// `login:<id>`) belongs to no session and is dropped.
pub(crate) fn by_session(rows: Vec<SessionUsage>) -> Vec<SessionUsage> {
    let mut sessions: std::collections::BTreeMap<String, SessionUsage> = Default::default();
    for row in rows {
        let id = row
            .session_id
            .strip_suffix(":shell")
            .unwrap_or(&row.session_id);
        if id.contains(':') {
            continue;
        }
        let whole = sessions
            .entry(id.to_owned())
            .or_insert_with(|| SessionUsage {
                session_id: id.to_owned(),
                cpu_pct: 0.0,
                ram_mb: 0,
                processes: 0,
            });
        // the share of one computer: a sum of jobs never reads above 100
        whole.cpu_pct = (whole.cpu_pct + row.cpu_pct).min(100.0);
        whole.ram_mb = whole.ram_mb.saturating_add(row.ram_mb);
        whole.processes = whole.processes.saturating_add(row.processes);
    }
    sessions.into_values().collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostInfo {
    pub os: String,
    pub kernel: Option<String>,
    pub cpu_model: Option<String>,
    pub cores: u32,
    #[ts(type = "number")]
    pub ram_total_mb: u64,
    pub ip: Option<String>,
    pub virt: Virt,
    pub wsl_version: Option<String>,
    pub wslconfig: Option<WslConfig>,
    pub docker: Option<DockerInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Virt {
    BareMetal,
    HyperV,
    Vmware,
    VirtualBox,
    KvmQemu,
    Wsl2,
    Container,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WslConfig {
    #[ts(type = "number | null")]
    pub memory_mb: Option<u64>,
    pub processors: Option<u32>,
    #[ts(type = "number | null")]
    pub swap_mb: Option<u64>,
    pub networking_mode: Option<String>,
    pub localhost_forwarding: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockerContainer {
    pub name: String,
    pub cpu_limit: Option<f32>,
    #[ts(type = "number | null")]
    pub mem_limit_mb: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockerInfo {
    pub engine_cpus: Option<u32>,
    #[ts(type = "number | null")]
    pub engine_mem_mb: Option<u64>,
    pub containers: Vec<DockerContainer>,
}

/// One reading of a computer. `at_ms` is Unix epoch milliseconds; every `_mb` field is MiB (1024 * 1024 bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Sample {
    #[ts(type = "number")]
    pub at_ms: u64,
    pub cpu_pct: f32,
    #[ts(type = "number")]
    pub ram_used_mb: u64,
    #[ts(type = "number")]
    pub ram_total_mb: u64,
    #[ts(type = "number")]
    pub swap_used_mb: u64,
    #[ts(type = "number")]
    pub swap_total_mb: u64,
}

/// One disk. `mount` names it the way its host does (`"C:"` on this Windows computer); sizes are GiB (1024^3 bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiskUsage {
    pub mount: String,
    pub free_gb: f32,
    pub total_gb: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const TICKS_PER_SEC: u64 = 10_000_000; // job times count 100 ns

    fn job(cpu_100ns: u64, ram_bytes: u64, processes: u32) -> JobUsage {
        JobUsage {
            cpu_100ns,
            ram_bytes,
            processes,
        }
    }

    fn row(id: &str, cpu_pct: f32, ram_mb: u64, processes: u32) -> SessionUsage {
        SessionUsage {
            session_id: id.into(),
            cpu_pct,
            ram_mb,
            processes,
        }
    }

    // S-VM-4: CPU % is the share of the whole computer, like `Sample::cpu_pct`: the CPU time the tree used since the
    // last call, over the wall time since then times the logical cores, clamped to 0..=100.
    #[test]
    fn session_cpu_pct_from_job_totals() {
        let t0 = Instant::now();
        // (what, logical cores, seconds between the calls, CPU seconds the tree used in between, wanted percent)
        let table = [
            ("one of 4 cores flat out", 4, 5, 5.0, 25.0),
            ("all 4 cores flat out", 4, 5, 20.0, 100.0),
            ("more than the cores can give", 4, 5, 60.0, 100.0),
            ("idle", 4, 5, 0.0, 0.0),
            ("half a core of 2 over 10 s", 2, 10, 5.0, 25.0),
            ("a single core machine", 1, 5, 2.5, 50.0),
            ("zero cores read as one", 0, 5, 2.5, 50.0),
            ("no wall time passed", 4, 0, 3.0, 0.0),
        ];
        for (what, cores, wall_s, cpu_s, want) in table {
            let mut marks = CpuMarks::new();
            let before = 7 * TICKS_PER_SEC;
            session_usage(&mut marks, t0, cores, vec![("a".into(), job(before, 0, 1))]);
            let used = (cpu_s * TICKS_PER_SEC as f64) as u64;
            let rows = session_usage(
                &mut marks,
                t0 + Duration::from_secs(wall_s),
                cores,
                vec![("a".into(), job(before + used, 0, 1))],
            );
            assert_eq!(rows.len(), 1, "{what}");
            assert_eq!(rows[0].cpu_pct, want, "{what}");
        }
        // a total that went backwards: the id has a new job now
        let mut marks = CpuMarks::new();
        session_usage(
            &mut marks,
            t0,
            4,
            vec![("a".into(), job(9 * TICKS_PER_SEC, 0, 1))],
        );
        let rows = session_usage(
            &mut marks,
            t0 + Duration::from_secs(5),
            4,
            vec![("a".into(), job(TICKS_PER_SEC, 0, 1))],
        );
        assert_eq!(rows[0].cpu_pct, 0.0, "a total that went backwards");
    }

    // S-VM-4: the first sight of a session reads 0.0; what a call lists is what the next call measures against.
    #[test]
    fn session_usage_forgets_what_is_gone() {
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        let mut marks = CpuMarks::new();
        let one_core = |s: u64| s * TICKS_PER_SEC;
        let rows = session_usage(
            &mut marks,
            at(0),
            4,
            vec![
                ("a".into(), job(one_core(10), 3 * (1 << 20) + 5, 2)),
                ("b".into(), job(one_core(10), 0, 1)),
            ],
        );
        // the first sight: 0.0; the memory is MiB rounded down; the rows keep the order they came in
        assert_eq!(rows, [row("a", 0.0, 3, 2), row("b", 0.0, 0, 1)]);
        let rows = session_usage(
            &mut marks,
            at(5),
            4,
            vec![
                ("a".into(), job(one_core(15), 1 << 20, 1)),
                ("c".into(), job(one_core(99), 0, 1)),
            ],
        );
        assert_eq!(rows, [row("a", 25.0, 1, 1), row("c", 0.0, 0, 1)]);
        let mut kept: Vec<_> = marks.keys().cloned().collect();
        kept.sort();
        assert_eq!(kept, ["a", "c"], "b is gone, so its total is forgotten");
        // b comes back: it is new again, whatever it had used before
        let rows = session_usage(
            &mut marks,
            at(10),
            4,
            vec![("b".into(), job(one_core(500), 0, 1))],
        );
        assert_eq!(rows, [row("b", 0.0, 0, 1)]);
        assert_eq!(marks.len(), 1);
    }

    // S-VM-4: a chat session's shell terminal counts for the session; a sign-in terminal belongs to no session.
    #[test]
    fn by_session_folds_the_shell_and_drops_other_terminals() {
        let rows = vec![
            row("s2", 10.0, 100, 3),
            row("s1:shell", 2.5, 20, 1),
            row("login:abc", 50.0, 900, 4),
            row("s1", 7.5, 300, 5),
            row("odd:key", 1.0, 1, 1),
            row("s3", 80.0, 10, 1),
            row("s3:shell", 40.0, 10, 1),
        ];
        assert_eq!(
            by_session(rows),
            [
                row("s1", 10.0, 320, 6),
                row("s2", 10.0, 100, 3),
                // the sum is the share of one computer too: never above 100
                row("s3", 100.0, 20, 2),
            ]
        );
    }
}
