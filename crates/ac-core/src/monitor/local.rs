//! This computer, read from Windows (ARCHITECTURE §13.1).
//!
//! RED STATE: signatures only, every body is a wrong constant so the tests below fail on values.

use super::{DiskUsage, Sample};

/// `GetSystemTimes` counters in 100 ns ticks. `kernel` INCLUDES `idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

pub fn cpu_percent(_prev: CpuTimes, _now: CpuTimes) -> Option<f32> {
    None
}

/// `GlobalMemoryStatusEx` in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemoryBytes {
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
}

fn build_sample(_at_ms: u64, _cpu_pct: f32, _m: MemoryBytes) -> Sample {
    Sample {
        at_ms: 0,
        cpu_pct: 0.0,
        ram_used_mb: 0,
        ram_total_mb: 0,
        swap_used_mb: 0,
        swap_total_mb: 0,
    }
}

fn disks_from(_mask: u32, _query: impl FnMut(char) -> Option<(u64, u64)>) -> Vec<DiskUsage> {
    Vec::new()
}

pub fn cpu_times() -> Option<CpuTimes> {
    None
}

pub fn sample(_prev: CpuTimes) -> Option<(Sample, CpuTimes)> {
    None
}

pub fn disks() -> Vec<DiskUsage> {
    Vec::new()
}

pub fn uptime_s() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(idle: u64, kernel: u64, user: u64) -> CpuTimes {
        CpuTimes { idle, kernel, user }
    }

    #[test]
    fn cpu_percent_from_deltas() {
        let prev = ticks(1_000, 5_000, 2_000);
        // Kernel time includes idle time: busy = (kernel + user) - idle, out of kernel + user.
        let table = [
            ("half busy", ticks(1_100, 5_100, 2_100), Some(50.0)),
            ("a quarter busy", ticks(1_150, 5_150, 2_050), Some(25.0)),
            ("all idle", ticks(1_200, 5_200, 2_000), Some(0.0)),
            ("no idle tick", ticks(1_000, 5_100, 2_100), Some(100.0)),
            (
                "idle ahead of kernel + user is clamped",
                ticks(1_300, 5_100, 2_100),
                Some(0.0),
            ),
            ("no tick passed", prev, None),
            ("only idle moved", ticks(1_010, 5_000, 2_000), None),
            ("idle went backwards", ticks(999, 5_100, 2_100), None),
            ("kernel went backwards", ticks(1_100, 4_999, 2_100), None),
            ("user went backwards", ticks(1_100, 5_100, 1_999), None),
        ];
        for (what, now, want) in table {
            assert_eq!(cpu_percent(prev, now), want, "{what}");
        }
    }

    #[test]
    fn swap_is_page_file_part() {
        // (total RAM, free RAM, commit limit, free commit) in MiB
        let mem = |t: u64, a: u64, tp: u64, ap: u64| MemoryBytes {
            total_phys: t << 20,
            avail_phys: a << 20,
            total_page_file: tp << 20,
            avail_page_file: ap << 20,
        };
        // (memory, ram used, ram total, swap used, swap total)
        let table = [
            // 16 GiB RAM + 8 GiB page file; 20 GiB committed, 15 GiB of RAM in use: 5 GiB sit in the page file
            (
                "pages out",
                mem(16_384, 1_024, 24_576, 4_096),
                (15_360, 16_384, 5_120, 8_192),
            ),
            // the commit fits in RAM: nothing in the page file
            (
                "fits in RAM",
                mem(16_384, 8_192, 24_576, 20_480),
                (8_192, 16_384, 0, 8_192),
            ),
            // no page file at all
            (
                "no page file",
                mem(8_192, 4_096, 8_192, 4_096),
                (4_096, 8_192, 0, 0),
            ),
            // nonsense (limit below RAM, free above total) saturates instead of wrapping
            (
                "saturates",
                mem(4_096, 8_192, 1_024, 2_048),
                (0, 4_096, 0, 0),
            ),
        ];
        for (what, m, (ram_used, ram_total, swap_used, swap_total)) in table {
            let s = build_sample(1_700_000_000_123, 12.5, m);
            assert_eq!(s.at_ms, 1_700_000_000_123, "{what}: at_ms");
            assert_eq!(s.cpu_pct, 12.5, "{what}: cpu_pct");
            assert_eq!(s.ram_used_mb, ram_used, "{what}: ram_used_mb");
            assert_eq!(s.ram_total_mb, ram_total, "{what}: ram_total_mb");
            assert_eq!(s.swap_used_mb, swap_used, "{what}: swap_used_mb");
            assert_eq!(s.swap_total_mb, swap_total, "{what}: swap_total_mb");
        }
    }

    #[test]
    fn disks_skip_unready() {
        const GIB: u64 = 1 << 30;
        // GetLogicalDrives bits: 0 = A:, 2 = C:, 3 = D:, 4 = E:, 25 = Z:
        let mask: u32 = 1 | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 25);
        let mut asked = Vec::new();
        let found = disks_from(mask, |letter| {
            asked.push(letter);
            match letter {
                'A' => Some((GIB / 2, 2 * GIB)),
                'C' => Some((120 * GIB + GIB / 4, 476 * GIB)),
                'E' => Some((0, 64 * GIB)),
                // not ready: an empty card reader, a disconnected network drive
                _ => None,
            }
        });
        let disk = |mount: &str, free_gb, total_gb| DiskUsage {
            mount: mount.into(),
            free_gb,
            total_gb,
        };
        assert_eq!(
            found,
            [
                disk("A:", 0.5, 2.0),
                disk("C:", 120.25, 476.0),
                disk("E:", 0.0, 64.0),
            ]
        );
        // only the drives in the mask are asked, in letter order
        assert_eq!(asked, ['A', 'C', 'D', 'E', 'Z']);
    }

    #[cfg(windows)]
    #[test]
    fn local_probe_some_on_windows() {
        let first = cpu_times().expect("GetSystemTimes");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let (s, _next) = sample(first).expect("a sample 200 ms after the first reading");
        assert!(s.ram_total_mb > 0, "{s:?}");
        assert!(s.ram_used_mb <= s.ram_total_mb, "{s:?}");
        assert!(s.swap_used_mb <= s.swap_total_mb, "{s:?}");
        assert!((0.0..=100.0).contains(&s.cpu_pct), "{s:?}");
        assert!(s.at_ms > 1_600_000_000_000, "not epoch milliseconds: {s:?}");

        let system_drive = std::env::var("SystemDrive").expect("SystemDrive is set on Windows");
        let disks = disks();
        let system = disks
            .iter()
            .find(|d| d.mount.eq_ignore_ascii_case(&system_drive))
            .unwrap_or_else(|| panic!("{system_drive} not in {disks:?}"));
        assert!(
            system.total_gb > 0.0 && system.free_gb <= system.total_gb,
            "{system:?}"
        );
        assert!(uptime_s() > 0);
    }
}
