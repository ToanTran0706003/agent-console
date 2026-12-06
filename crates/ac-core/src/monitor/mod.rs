//! The resource monitor (ARCHITECTURE §13): what a computer is doing right now.

use std::collections::HashMap;
use std::time::{Duration, Instant};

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
    pub health: Option<crate::hosts::health::HostHealth>,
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
    NoData,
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

/// What each key was last measured at: its CPU total (100 ns ticks), when it was read, and the percent that reading
/// showed.
pub(crate) type CpuMarks = HashMap<String, (u64, Instant, f32)>;

/// A mark younger than this is neither measured against nor replaced: several UI windows or concurrent calls then read
/// the same number, and a call that carries an older time cannot write an older mark over a newer one.
const MIN_SPAN: Duration = Duration::from_secs(1);

/// One [`SessionUsage`] per reading of `raw`, in its order (S-VM-4). The key of a reading is its terminal key or its
/// session id; [`by_session`] turns keys into sessions. `busy` names the keys that exist but could not be read this
/// time.
///
/// CPU is the share of the WHOLE computer, like `Sample::cpu_pct` (Task Manager style): the CPU time the tree used since
/// its mark, over the wall time since then times the logical `cores`, clamped to 0..=100. A key with no mark (first
/// sight) and a total that went backwards (a new job under the same key) read 0.0. A mark younger than `MIN_SPAN` is
/// left as it is and the percent it showed is read again. `marks` ends holding the keys of `raw` and `busy`: what is
/// gone is forgotten, what was only busy is not.
pub(crate) fn session_usage(
    marks: &mut CpuMarks,
    now: Instant,
    cores: u32,
    raw: Vec<(String, JobUsage)>,
    busy: &[String],
) -> Vec<SessionUsage> {
    let cores = f64::from(cores.max(1));
    marks.retain(|key, _| busy.contains(key) || raw.iter().any(|(read, _)| read == key));
    raw.into_iter()
        .map(|(session_id, job)| {
            let cpu_pct = match marks.get(&session_id).copied() {
                Some((_, at, pct)) if now.saturating_duration_since(at) < MIN_SPAN => pct,
                Some((cpu, at, _)) => {
                    let wall_ticks = now.saturating_duration_since(at).as_nanos() as f64 / 100.0;
                    let used_ticks = job.cpu_100ns.saturating_sub(cpu) as f64;
                    let pct = (used_ticks * 100.0 / (wall_ticks * cores)).clamp(0.0, 100.0) as f32;
                    marks.insert(session_id.clone(), (job.cpu_100ns, now, pct));
                    pct
                }
                None => {
                    marks.insert(session_id.clone(), (job.cpu_100ns, now, 0.0));
                    0.0
                }
            };
            SessionUsage {
                session_id,
                cpu_pct,
                ram_mb: job.ram_bytes / MIB,
                processes: job.processes,
            }
        })
        .collect()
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

/// Whether the agents are signed in on a host. Neither is checked yet (M11-T16, PROTOCOLS "Remote hosts" answer 3: no
/// `claude` or `codex` ran inside a distro), so a value that is absent means "not checked", never "signed out".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SignedIn {
    pub claude: Option<bool>,
    pub codex: Option<bool>,
}

/// What a host has to offer a session (S-VM-9), from `hosts::preflight`. It runs on the user's action only (a Stopped
/// WSL distro is started by it), never from the monitor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Preflight {
    /// Every check that a session needs passed: the host answered, `git` and `tmux` are there and the work folder
    /// exists. A missing `claude` or `codex` does not fail it: the agent of a session is checked when it is created.
    pub ok: bool,
    /// The preflight script ran on the host and printed its answer.
    pub reachable: bool,
    /// The first line of `git --version`; absent when the host has no Linux `git`.
    pub git: Option<String>,
    /// The first line of `claude --version`; absent when the host has no native `claude` (a Windows install seen through
    /// WSL interop does not count).
    pub claude: Option<String>,
    /// The first line of `codex --version`; absent like `claude`.
    pub codex: Option<String>,
    /// Native CLI sign-in from preflight: true for signed in, false for signed out, absent when unknown or missing.
    pub signed_in: SignedIn,
    /// The first line of `tmux -V`; absent when the host has no `tmux`.
    pub tmux: Option<String>,
    /// GiB free for the work folder; absent when it is unknown or the folder is missing. On WSL it is the smaller of
    /// what `df` says in the distro (a virtual disk that claims up to a terabyte) and the free room of the Windows drive.
    pub free_disk_gb: Option<f32>,
    /// Why `ok` is false (the first check that failed): a stable code, never text for the user (the UI translates it).
    /// - `local_host`: this computer has no preflight; nothing was run;
    /// - `no_work_root`: the host has no valid work folder set; nothing was run;
    /// - `timeout`: no answer in time, or the command could not start;
    /// - `unreachable`: the command ran and failed (ssh exit 255, a distro or container that is not there);
    /// - `bad_output`: the command ended well but its answer cannot be read;
    /// - `work_missing`: the work folder does not exist on the host;
    /// - `no_git`: no `git`;
    /// - `no_tmux`: no `tmux`.
    pub reason: Option<String>,
}

/// One TCP port that a host listens on (S-VM-12), from `hosts::ports`. For WSL and SSH hosts it is a listener of `ss`; for
/// a Docker container it is a published port, and `port` is the HOST side (what "Mở" opens at `http://localhost:<port>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ListeningPort {
    pub port: u16,
    /// The address it is bound to, as the host prints it: `0.0.0.0`, `127.0.0.1`, `::`, `::1`, `*`; no brackets and no
    /// `%interface`.
    pub address: String,
    /// The program that holds the port. Always absent for now: `ss -p` needs root on the host.
    pub process: Option<String>,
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
            pids: vec![],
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
            session_usage(
                &mut marks,
                t0,
                cores,
                vec![("a".into(), job(before, 0, 1))],
                &[],
            );
            let used = (cpu_s * TICKS_PER_SEC as f64) as u64;
            let rows = session_usage(
                &mut marks,
                t0 + Duration::from_secs(wall_s),
                cores,
                vec![("a".into(), job(before + used, 0, 1))],
                &[],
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
            &[],
        );
        let rows = session_usage(
            &mut marks,
            t0 + Duration::from_secs(5),
            4,
            vec![("a".into(), job(TICKS_PER_SEC, 0, 1))],
            &[],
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
            &[],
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
            &[],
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
            &[],
        );
        assert_eq!(rows, [row("b", 0.0, 0, 1)]);
        assert_eq!(marks.len(), 1);
    }

    // S-VM-4: two calls less than a second apart (several UI windows, concurrent calls) read the same CPU % and leave
    // the mark where it was, so a call that carries an older time cannot write an older mark over a newer one.
    #[test]
    fn session_cpu_is_not_measured_twice_within_a_second() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let secs = |s: u64| s * TICKS_PER_SEC;
        let mut marks = CpuMarks::new();
        let mut read = |now: Instant, cpu: u64| {
            session_usage(&mut marks, now, 4, vec![("a".into(), job(cpu, 0, 1))], &[])[0].cpu_pct
        };
        assert_eq!(read(at(0), secs(10)), 0.0, "first sight");
        assert_eq!(read(at(5_000), secs(15)), 25.0, "one of 4 cores over 5 s");
        // 0.4 s later, a second window asks: the same 25 %, not what 0.4 s of a jumping total would say
        assert_eq!(read(at(5_400), secs(99)), 25.0, "too soon to measure again");
        // a call that read earlier and arrives late: the same 25 %, and its older time is not written as the mark
        assert_eq!(read(at(4_000), secs(1)), 25.0, "an older call");
        // 2 s after the mark of 5 s, measured against that mark: 8 CPU seconds over 2 s of 4 cores
        assert_eq!(read(at(7_000), secs(23)), 100.0, "the mark was left alone");
    }

    // S-VM-4: a key that exists but could not be read this time (its agent was busy) keeps its mark: the next reading
    // is measured against it, the key is not new again.
    #[test]
    fn session_usage_keeps_the_mark_of_a_busy_key() {
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        let secs = |s: u64| s * TICKS_PER_SEC;
        let mut marks = CpuMarks::new();
        let both = vec![
            ("a".into(), job(secs(10), 0, 1)),
            ("b".into(), job(secs(10), 0, 1)),
        ];
        session_usage(&mut marks, at(0), 4, both, &[]);
        // b is busy: no row for it, but its mark stays; c was never seen and is not kept by that
        let rows = session_usage(
            &mut marks,
            at(5),
            4,
            vec![("a".into(), job(secs(15), 0, 1))],
            &["b".into()],
        );
        assert_eq!(rows, [row("a", 25.0, 0, 1)]);
        let mut kept: Vec<_> = marks.keys().cloned().collect();
        kept.sort();
        assert_eq!(kept, ["a", "b"], "b is busy, not gone");
        // b is read again 10 s after its mark: 10 CPU seconds over 10 s of 4 cores
        let rows = session_usage(
            &mut marks,
            at(10),
            4,
            vec![("b".into(), job(secs(20), 0, 1))],
            &[],
        );
        assert_eq!(
            rows,
            [row("b", 25.0, 0, 1)],
            "measured against the old mark"
        );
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
