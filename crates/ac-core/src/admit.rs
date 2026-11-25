use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings_blocks::TeamSettings;

pub struct Load {
    pub running_global: u32,
    pub running_for_lead: u32,
    pub terminals_open: u32,
    pub free_ram_mb: Option<u64>,
    pub free_disk_gb: Option<u64>,
    /// The lead's computer has been CPU-bound for a minute (the S-VM-6 alert); unknown never blocks (S-OPS-10).
    pub high_cpu: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QueueReason {
    SessionLimit,
    GlobalLimit,
    TerminalLimit,
    LowMemory,
    LowDisk,
    HighCpu,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    Start,
    Queue(QueueReason),
}

/// Checks session, global, terminal, memory, disk, then CPU limits, in that order.
/// Unknown probes never block; zero resource thresholds disable their checks.
pub fn admit(load: &Load, s: &TeamSettings, max_terminals: u16, terminal: bool) -> Admission {
    let reason = if load.running_for_lead >= u32::from(s.max_workers_per_session) {
        QueueReason::SessionLimit
    } else if load.running_global >= u32::from(s.max_workers_global) {
        QueueReason::GlobalLimit
    } else if terminal && load.terminals_open >= u32::from(max_terminals) {
        QueueReason::TerminalLimit
    } else if s.min_free_ram_mb > 0
        && load
            .free_ram_mb
            .is_some_and(|free| free < u64::from(s.min_free_ram_mb))
    {
        QueueReason::LowMemory
    } else if s.min_free_disk_gb > 0
        && load
            .free_disk_gb
            .is_some_and(|free| free < u64::from(s.min_free_disk_gb))
    {
        QueueReason::LowDisk
    } else if load.high_cpu == Some(true) {
        QueueReason::HighCpu
    } else {
        return Admission::Start;
    };
    Admission::Queue(reason)
}

/// FIFO, but a lead at its cap does not block later entries from other leads.
// Keep the explicit lifetime of the planned public interface.
#[allow(clippy::needless_lifetimes)]
pub fn next_admissible<'a, T>(
    queue: &'a [T],
    lead_of: impl Fn(&T) -> &str,
    running_for: impl Fn(&str) -> u32,
    cap: u32,
) -> Option<usize> {
    queue
        .iter()
        .position(|entry| running_for(lead_of(entry)) < cap)
}

/// Available physical memory in MiB; unknown off Windows or on API failure.
#[cfg(windows)]
pub fn free_ram_mb() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        dwMemoryLoad: 0,
        ullTotalPhys: 0,
        ullAvailPhys: 0,
        ullTotalPageFile: 0,
        ullAvailPageFile: 0,
        ullTotalVirtual: 0,
        ullAvailVirtual: 0,
        ullAvailExtendedVirtual: 0,
    };
    // SAFETY: status is writable, initialized, and has the required structure size.
    let success = unsafe { GlobalMemoryStatusEx(&mut status) };
    (success != 0).then_some(status.ullAvailPhys / (1024 * 1024))
}

/// Available disk space to the caller in GiB; unknown off Windows or on failure.
pub fn free_disk_gb(path: &Path) -> Option<u64> {
    free_disk_bytes(path).map(|bytes| bytes / (1024 * 1024 * 1024))
}

/// Available disk space to the caller in bytes; unknown off Windows or on failure.
#[cfg(windows)]
pub fn free_disk_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return None;
    }
    wide.push(0);
    let mut available = 0;
    // SAFETY: wide is NUL-terminated and alive during the call; available is writable.
    // The unused output parameters may be null according to the API contract.
    let success = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (success != 0).then_some(available)
}

#[cfg(not(windows))]
pub fn free_ram_mb() -> Option<u64> {
    None
}

#[cfg(not(windows))]
pub fn free_disk_bytes(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle() -> Load {
        Load {
            running_global: 0,
            running_for_lead: 0,
            terminals_open: 0,
            free_ram_mb: Some(4096),
            free_disk_gb: Some(20),
            high_cpu: Some(false),
        }
    }

    // S-OPS-10
    #[test]
    fn high_cpu_queues_worker() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.high_cpu = Some(true);
        assert_eq!(
            admit(&load, &settings, 256, false),
            Admission::Queue(QueueReason::HighCpu)
        );
        load.high_cpu = Some(false);
        assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
        // Checked after the disk.
        load.high_cpu = Some(true);
        load.free_disk_gb = Some(0);
        assert_eq!(
            admit(&load, &settings, 256, false),
            Admission::Queue(QueueReason::LowDisk)
        );
    }

    // S-OPS-10
    #[test]
    fn unknown_cpu_never_queues() {
        let mut load = idle();
        load.high_cpu = None;
        assert_eq!(
            admit(&load, &TeamSettings::default(), 256, false),
            Admission::Start
        );
    }

    // S-TEAM-8
    #[test]
    fn per_session_cap_queues_fifth() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.running_global = 4;
        load.running_for_lead = 3;
        assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
        for count in [4, 5, u32::MAX] {
            load.running_for_lead = count;
            assert_eq!(
                admit(&load, &settings, 256, false),
                Admission::Queue(QueueReason::SessionLimit)
            );
        }
    }

    // S-TEAM-8
    #[test]
    fn global_cap_fifo_across_projects() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.running_global = 7;
        assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
        for count in [8, 9, u32::MAX] {
            load.running_global = count;
            assert_eq!(
                admit(&load, &settings, 256, false),
                Admission::Queue(QueueReason::GlobalLimit)
            );
        }
        let mut queue = vec!["project-b/lead-1", "project-a/lead-2", "project-b/lead-1"];
        for expected in ["project-b/lead-1", "project-a/lead-2", "project-b/lead-1"] {
            let index = next_admissible(&queue, |lead| *lead, |_| 0, 4).unwrap();
            assert_eq!(index, 0);
            assert_eq!(queue.remove(index), expected);
        }
        assert_eq!(next_admissible(&queue, |lead| *lead, |_| 0, 4), None);
    }

    // S-TEAM-8
    #[test]
    fn fair_queue_skips_capped_lead() {
        let queue = ["a", "a", "b", "c"];
        assert_eq!(
            next_admissible(
                &queue,
                |lead| *lead,
                |lead| if lead == "a" { 4 } else { 0 },
                4
            ),
            Some(2)
        );
        assert_eq!(next_admissible(&queue, |lead| *lead, |_| 4, 4), None);
        assert_eq!(next_admissible(&queue, |lead| *lead, |_| 5, 4), None);
        assert_eq!(next_admissible(&queue, |lead| *lead, |_| 0, 0), None);
        assert_eq!(next_admissible(&queue, |lead| *lead, |_| 3, 4), Some(0));
    }

    // S-TEAM-8
    #[test]
    fn low_memory_queues() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.free_ram_mb = Some(1535);
        assert_eq!(
            admit(&load, &settings, 256, false),
            Admission::Queue(QueueReason::LowMemory)
        );
        for free in [1536, 1537, u64::MAX] {
            load.free_ram_mb = Some(free);
            assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
        }
    }

    // S-TEAM-8
    #[test]
    fn low_disk_queues() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.free_disk_gb = Some(4);
        assert_eq!(
            admit(&load, &settings, 256, false),
            Admission::Queue(QueueReason::LowDisk)
        );
        for free in [5, 6, u64::MAX] {
            load.free_disk_gb = Some(free);
            assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
        }
    }

    // S-TEAM-8
    #[test]
    fn terminal_counts_toward_max_terminals() {
        let settings = TeamSettings::default();
        let mut load = idle();
        load.terminals_open = 1;
        assert_eq!(admit(&load, &settings, 2, true), Admission::Start);
        for count in [2, 3, u32::MAX] {
            load.terminals_open = count;
            assert_eq!(
                admit(&load, &settings, 2, true),
                Admission::Queue(QueueReason::TerminalLimit)
            );
            assert_eq!(admit(&load, &settings, 2, false), Admission::Start);
        }
        assert_eq!(
            admit(&idle(), &settings, 0, true),
            Admission::Queue(QueueReason::TerminalLimit)
        );
    }

    // S-TEAM-8
    #[cfg(windows)]
    #[test]
    fn probes_return_some_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_ram_mb().is_some());
        assert!(free_disk_gb(dir.path()).is_some());
        assert_eq!(free_disk_gb(&dir.path().join("missing")), None);
        assert_eq!(free_disk_gb(&dir.path().join("bad\0path")), None);
    }

    #[test]
    fn none_probes_never_block() {
        let mut load = idle();
        load.free_ram_mb = None;
        load.free_disk_gb = None;
        assert_eq!(
            admit(&load, &TeamSettings::default(), 256, false),
            Admission::Start
        );
    }

    #[test]
    fn zero_threshold_is_off() {
        let settings = TeamSettings {
            min_free_ram_mb: 0,
            min_free_disk_gb: 0,
            ..TeamSettings::default()
        };
        let mut load = idle();
        load.free_ram_mb = Some(0);
        load.free_disk_gb = Some(0);
        assert_eq!(admit(&load, &settings, 256, false), Admission::Start);
    }

    #[test]
    fn admission_reason_priority() {
        let settings = TeamSettings::default();
        let mut load = Load {
            running_global: 8,
            running_for_lead: 4,
            terminals_open: 2,
            free_ram_mb: Some(0),
            free_disk_gb: Some(0),
            high_cpu: Some(true),
        };
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::SessionLimit)
        );
        load.running_for_lead = 0;
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::GlobalLimit)
        );
        load.running_global = 0;
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::TerminalLimit)
        );
        load.terminals_open = 0;
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::LowMemory)
        );
        load.free_ram_mb = None;
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::LowDisk)
        );
        load.free_disk_gb = None;
        assert_eq!(
            admit(&load, &settings, 2, true),
            Admission::Queue(QueueReason::HighCpu)
        );
    }

    #[test]
    fn queue_reason_wire_names() {
        for (reason, name) in [
            (QueueReason::SessionLimit, "session_limit"),
            (QueueReason::GlobalLimit, "global_limit"),
            (QueueReason::TerminalLimit, "terminal_limit"),
            (QueueReason::LowMemory, "low_memory"),
            (QueueReason::LowDisk, "low_disk"),
            (QueueReason::HighCpu, "high_cpu"),
        ] {
            let json = format!("\"{name}\"");
            assert_eq!(serde_json::to_string(&reason).unwrap(), json);
            assert_eq!(serde_json::from_str::<QueueReason>(&json).unwrap(), reason);
        }
    }
}
