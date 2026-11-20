//! This computer, read straight from Windows (ARCHITECTURE §13.1): CPU from `GetSystemTimes`, memory from
//! `GlobalMemoryStatusEx`, disks from `GetLogicalDrives` + `GetDriveTypeW` + `GetDiskFreeSpaceExW`, uptime from
//! `GetTickCount64`.
//!
//! The arithmetic is pure and tested without the OS; only `os` talks to Windows, and off Windows it finds
//! nothing so the crate still compiles. This module keeps no state: the sampler (M11-T04) holds the previous
//! [`CpuTimes`] and hands it to [`sample`] on its own timer.

use std::time::{SystemTime, UNIX_EPOCH};

use super::{DiskUsage, Sample};

const MIB: u64 = 1024 * 1024;

/// `GetSystemTimes` counters in 100 ns ticks, summed over all logical processors.
/// `kernel` INCLUDES `idle`, so busy time is `kernel + user - idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// The share of all logical processors that was busy between two readings, 0..=100.
/// `None` when no tick passed or a counter went backwards: keep the older reading and try again later.
pub fn cpu_percent(prev: CpuTimes, now: CpuTimes) -> Option<f32> {
    let idle = now.idle.checked_sub(prev.idle)?;
    let kernel = now.kernel.checked_sub(prev.kernel)?;
    let user = now.user.checked_sub(prev.user)?;
    let total = kernel.saturating_add(user);
    if total == 0 {
        return None;
    }
    // Multiply first so a whole-number percentage stays exact; idle ahead of kernel + user clamps to 0 %.
    let busy = total as f64 - idle as f64;
    Some((busy * 100.0 / total as f64).clamp(0.0, 100.0) as f32)
}

/// What `GlobalMemoryStatusEx` reports, in bytes. The page-file pair is the commit limit (RAM plus the page
/// files) and what is left of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemoryBytes {
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
}

/// A [`Sample`] from one memory reading; every figure is whole MiB, rounded down.
///
/// - RAM: total = `ullTotalPhys`; used = total - `ullAvailPhys`.
/// - Swap is the page-file part of the commit figures: total = `ullTotalPageFile - ullTotalPhys`;
///   free = `ullAvailPageFile - ullAvailPhys`; used = total - free, which is the commit charge minus the RAM
///   in use.
///
/// Every subtraction saturates at 0, so an odd reading gives 0, never a wrapped number.
///
/// `swap_total_mb` is exact: the commit limit is RAM plus the page files, so the difference is the page files.
/// `swap_used_mb` is only an UPPER ESTIMATE: commit that was granted but never touched counts as used, so on a
/// busy machine it can read far above what is really in the page file. The real figure comes from PDH
/// (`\Paging File(_Total)\% Usage`, M11-T03). The API reports the smaller of the system and the process commit
/// limit; this process has no limit of its own.
fn build_sample(at_ms: u64, cpu_pct: f32, m: MemoryBytes) -> Sample {
    let swap_total = m.total_page_file.saturating_sub(m.total_phys);
    let swap_free = m.avail_page_file.saturating_sub(m.avail_phys);
    Sample {
        at_ms,
        cpu_pct,
        ram_used_mb: m.total_phys.saturating_sub(m.avail_phys) / MIB,
        ram_total_mb: m.total_phys / MIB,
        swap_used_mb: swap_total.saturating_sub(swap_free) / MIB,
        swap_total_mb: swap_total / MIB,
    }
}

/// Unix epoch milliseconds now.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Bytes as GiB (1024^3), divided in `f64` so a big disk keeps its digits before the narrowing to `f32`.
fn gib(bytes: u64) -> f32 {
    (bytes as f64 / (1u64 << 30) as f64) as f32
}

/// The `GetDriveTypeW` values of the drives worth measuring: a fixed disk and a RAM disk. Any other kind
/// (removable, CD-ROM, remote, unknown) is never queried: reading it can hang on a dead network share or raise the
/// system's "no disk in the drive" dialog for an empty reader. (windows-sys keeps these constants behind a feature
/// that is not enabled, so they are written out here.)
const DRIVE_FIXED: u32 = 3;
const DRIVE_RAMDISK: u32 = 6;

/// The local disks named by a `GetLogicalDrives` bitmask (bit 0 = `A:`) that `query` can measure, in letter order.
///
/// `drive_type(letter)` is the `GetDriveTypeW` value of a drive in the mask. Only [`DRIVE_FIXED`] and
/// [`DRIVE_RAMDISK`] go on to `query`, so a removable, CD-ROM or network drive is never queried.
/// `query(letter)` returns the `(free, total)` bytes of that drive; `None` means it cannot be measured (a locked
/// volume, say): the drive is left out, it is not an error. `mount` is the drive letter and a colon, `"C:"`,
/// without a trailing backslash.
fn disks_from(
    mask: u32,
    drive_type: impl Fn(char) -> u32,
    mut query: impl FnMut(char) -> Option<(u64, u64)>,
) -> Vec<DiskUsage> {
    ('A'..='Z')
        .enumerate()
        .filter(|&(bit, _)| (mask >> bit) & 1 == 1)
        .filter(|&(_, letter)| matches!(drive_type(letter), DRIVE_FIXED | DRIVE_RAMDISK))
        .filter_map(|(_, letter)| {
            let (free, total) = query(letter)?;
            Some(DiskUsage {
                mount: format!("{letter}:"),
                free_gb: gib(free),
                total_gb: gib(total),
            })
        })
        .collect()
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    use windows_sys::Win32::System::SystemInformation::{
        GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    use super::{CpuTimes, MemoryBytes};

    /// A `FILETIME` as one 64-bit count of 100 ns ticks.
    fn ticks(t: &FILETIME) -> u64 {
        // SAFETY: field reads only, no union: plain u32 halves of a FILETIME that a successful call filled in.
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    /// The CPU counters now; `None` when `GetSystemTimes` fails.
    pub fn cpu_times() -> Option<CpuTimes> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: the three out-pointers are distinct, valid, writable FILETIMEs that outlive the call.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        Some(CpuTimes {
            idle: ticks(&idle),
            kernel: ticks(&kernel),
            user: ticks(&user),
        })
    }

    /// Seconds since boot, from `GetTickCount64`.
    pub fn uptime_s() -> u64 {
        // SAFETY: the call takes no arguments and no pointers.
        let ms = unsafe { GetTickCount64() };
        ms / 1000
    }

    pub(super) fn memory() -> Option<MemoryBytes> {
        let mut m = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: m is a live, writable MEMORYSTATUSEX and its dwLength holds the structure size, as the API
        // requires.
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return None;
        }
        // SAFETY: field reads only, no union: plain u64 fields that the successful call above filled in.
        Some(MemoryBytes {
            total_phys: m.ullTotalPhys,
            avail_phys: m.ullAvailPhys,
            total_page_file: m.ullTotalPageFile,
            avail_page_file: m.ullAvailPageFile,
        })
    }

    /// The `GetLogicalDrives` bitmask, bit 0 = `A:`; 0 when the call fails.
    pub(super) fn drive_mask() -> u32 {
        // SAFETY: the call takes no arguments and no pointers.
        unsafe { GetLogicalDrives() }
    }

    /// The root path of drive `letter` (`'A'..='Z'`), `X:\`, as NUL-terminated UTF-16.
    fn root(letter: char) -> [u16; 4] {
        [
            u16::from(letter as u8),
            u16::from(b':'),
            u16::from(b'\\'),
            0,
        ]
    }

    /// What `GetDriveTypeW` says drive `letter` is: 2 removable, 3 fixed, 4 remote, 5 CD-ROM, 6 RAM disk, 0 or 1
    /// when unknown. It classifies the drive without reading its media.
    pub(super) fn drive_type(letter: char) -> u32 {
        let root = root(letter);
        // SAFETY: root is NUL-terminated and outlives the call.
        unsafe { GetDriveTypeW(root.as_ptr()) }
    }

    /// `(free, total)` bytes of drive `letter` (`'A'..='Z'`) for the calling user; `None` when the drive is not
    /// ready.
    pub(super) fn disk_bytes(letter: char) -> Option<(u64, u64)> {
        let root = root(letter);
        let mut free = 0u64;
        let mut total = 0u64;
        // SAFETY: root is NUL-terminated and outlives the call; free and total are writable u64s; the third
        // out-parameter is optional and null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        (ok != 0).then_some((free, total))
    }
}

#[cfg(not(windows))]
mod os {
    use super::{CpuTimes, MemoryBytes};

    pub fn cpu_times() -> Option<CpuTimes> {
        None
    }

    pub fn uptime_s() -> u64 {
        0
    }

    pub(super) fn memory() -> Option<MemoryBytes> {
        None
    }

    pub(super) fn drive_mask() -> u32 {
        0
    }

    pub(super) fn drive_type(_letter: char) -> u32 {
        0
    }

    pub(super) fn disk_bytes(_letter: char) -> Option<(u64, u64)> {
        None
    }
}

pub use os::{cpu_times, uptime_s};

/// Total physical RAM in MiB, read independently of CPU sampling.
pub fn ram_total_mb() -> Option<u64> {
    Some(os::memory()?.total_phys / MIB)
}

/// One reading of this computer: CPU since `prev` (a [`cpu_times`] reading or the baseline an earlier call
/// returned), memory now. Returns the sample and the baseline for the next call.
///
/// `None` when an OS call fails or the CPU counters gave no usable delta ([`cpu_percent`]): keep `prev` and
/// try again on the next tick. Makes no allocation.
pub fn sample(prev: CpuTimes) -> Option<(Sample, CpuTimes)> {
    let now = cpu_times()?;
    let cpu_pct = cpu_percent(prev, now)?;
    Some((build_sample(now_ms(), cpu_pct, os::memory()?), now))
}

/// The local disks of this computer (fixed and RAM disks) in letter order, `mount` like `"C:"`. Removable,
/// CD-ROM and network drives are never queried; a disk that cannot be measured is left out.
pub fn disks() -> Vec<DiskUsage> {
    disks_from(os::drive_mask(), os::drive_type, os::disk_bytes)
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

    // GetDriveTypeW values: 0 unknown, 1 no root dir, 2 removable, 3 fixed, 4 remote, 5 CD-ROM, 6 RAM disk
    const FIXED: u32 = 3;

    #[test]
    fn disks_skip_unready() {
        const GIB: u64 = 1 << 30;
        // GetLogicalDrives bits: 0 = A:, 2 = C:, 3 = D:, 4 = E:, 25 = Z:
        let mask: u32 = 1 | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 25);
        let mut asked = Vec::new();
        let found = disks_from(
            mask,
            |_| FIXED,
            |letter| {
                asked.push(letter);
                match letter {
                    'A' => Some((GIB / 2, 2 * GIB)),
                    'C' => Some((120 * GIB + GIB / 4, 476 * GIB)),
                    'E' => Some((0, 64 * GIB)),
                    // not ready: a locked volume, say
                    _ => None,
                }
            },
        );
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

    #[test]
    fn disks_only_fixed() {
        const GIB: u64 = 1 << 30;
        let drive_type = |letter: char| match letter {
            'A' => 2, // a floppy or an empty card reader
            'C' | 'I' => 3,
            'D' => 5,
            'E' => 4, // a mapped network share, maybe a dead one
            'F' => 6,
            'G' => 0,
            'H' => 1,
            _ => panic!("{letter} is not in the mask"),
        };
        let mask = "ACDEFGHI"
            .chars()
            .fold(0u32, |m, l| m | (1 << (l as u32 - 'A' as u32)));
        let mut asked = Vec::new();
        let found = disks_from(mask, drive_type, |letter| {
            // the query is what hangs on a dead share and prompts for an empty reader
            assert!(
                matches!(letter, 'C' | 'F' | 'I'),
                "queried {letter}: only fixed and RAM disks may be measured"
            );
            asked.push(letter);
            Some((GIB, 2 * GIB))
        });
        assert_eq!(asked, ['C', 'F', 'I']);
        let mounts: Vec<_> = found.iter().map(|d| d.mount.as_str()).collect();
        assert_eq!(mounts, ["C:", "F:", "I:"]);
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
