//! Remote hosts, read through one long-lived `sh` loop per host (S-VM-7; PROTOCOLS "Remote hosts" answers 4 and 9):
//! the constant probe script, the pure parsers of what it prints, the WSL state of a distro, and the private argv
//! builder of the probe process for WSL and Docker (ARCHITECTURE §13.4).
//!
//! Nothing here starts a process. The probe process belongs to `service` (M11-T06 part B), which runs the argv built
//! here through `proc::cmd`. M11-T15 replaces the builders with `host_argv`.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::Stdio;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::local::{cpu_percent, CpuTimes};
use super::{DiskUsage, Sample};
use crate::model::Host;
use crate::proc::{self, JobGuard};

/// The probe loop, run as `sh -c <this> sh <interval>`: one block per interval, the first one at once.
///
/// - It is a constant. No user, agent or host text is ever spliced into it. The only variable input is the interval in
///   `$1`, a number from our code; anything but a whole number of at least 1 becomes 10.
/// - Its first line sets `PATH` to the Linux system folders: `wsl.exe --exec` ends the `PATH` with the Windows folders
///   (PROTOCOLS answer 1, trap 4), and no Windows program may stand in for `grep`, `df` or `sleep`.
/// - It reads nothing but four `/proc` files, `df` and `ss`, and writes nothing. Every command ends in `2>/dev/null`,
///   so a host without `ss` gives an empty section, not a lost block.
/// - It cannot spin: `sleep` is its only pause and the loop exits when `sleep` fails. It also exits when the write of
///   `@@end` fails (a closed stdout; the default SIGPIPE usually ends it sooner). Not proved on Linux: a killed
///   `wsl.exe` was measured to leave no loop behind (PROTOCOLS answer 9), a killed `docker exec` was not.
/// - Written with explicit `\n`: the line endings of this source file cannot reach `sh`.
///
/// The block format is that of `fixtures/protocol/remote/probe-block.txt`, without its `@@self` section.
pub const PROBE_SCRIPT: &str = concat!(
    "PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin\n",
    "i=${1:-10}\n",
    "[ \"$i\" -ge 1 ] 2>/dev/null || i=10\n",
    "while :; do\n",
    "echo \"@@begin $(date +%s 2>/dev/null)\"\n",
    "echo @@stat\n",
    "grep '^cpu' /proc/stat 2>/dev/null\n",
    "echo @@meminfo\n",
    "grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo 2>/dev/null\n",
    "echo @@net\n",
    "cat /proc/net/dev 2>/dev/null\n",
    "echo @@uptime\n",
    "cat /proc/uptime 2>/dev/null\n",
    "echo @@df\n",
    "df -Pk 2>/dev/null\n",
    "echo @@ss\n",
    "ss -ltnH 2>/dev/null\n",
    "echo @@end && sleep \"$i\" || exit\n",
    "done\n",
);

/// The longest interval a builder accepts (an hour). 0 is refused: `sleep 0` would make the loop a busy loop.
const MAX_INTERVAL_S: u32 = 3_600;

/// What a block may hold, however much a host prints: at most this many cores, disks and listeners are read from one
/// block, and no memory figure goes above this many MiB (2^40 MiB is one EiB). The text of a host is data: it gets no
/// say over how much we keep or over numbers that no machine has.
const MAX_ITEMS: usize = 256;
const MAX_MB: u64 = 1 << 40;
/// A mount point longer than this many characters is cut: it is a label to show, never a path to use.
const MAX_MOUNT_CHARS: usize = 256;

/// A target (distro, container, SSH alias) is `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` (ARCHITECTURE §13.4), written by
/// hand. The first character is a letter or a digit, so a target is never read as an option (`-oProxyCommand=x`), and
/// nothing in the set means anything to a shell, to `wsl.exe` or to `docker`.
pub(crate) fn valid_target(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'@' | b'-'))
}

/// A target that passed [`valid_target`] and an interval that is a real pause: the only inputs a builder accepts.
fn probe_ok(target: &str, interval_s: u32) -> bool {
    valid_target(target) && (1..=MAX_INTERVAL_S).contains(&interval_s)
}

/// The arguments of `wsl.exe` for the probe process of one distro: `-d D --exec sh -c <script> sh <interval>`.
///
/// Where every element comes from: `-d`, `--exec`, `sh`, `-c` and the second `sh` (argv[0] of the script) are
/// constants; [`PROBE_SCRIPT`] is a constant; `D` is the distro, an argv element of its own that matched
/// [`valid_target`]; the interval is a number printed in decimal. No shell of ours is between `wsl.exe` and `sh`
/// (`--exec`), and no text but the interval reaches the script (PROTOCOLS answers 1 and 9: the script arrived
/// intact). `None` for a bad target or interval: nothing is built, so nothing can reach a process.
///
/// `wsl.exe -d` BOOTS a stopped distro. Call this only for a distro that [`may_probe`] allows.
// ponytail: M11-T15 replaces this builder with `host_argv`.
pub(crate) fn probe_argv_wsl(distro: &str, interval_s: u32) -> Option<Vec<OsString>> {
    probe_ok(distro, interval_s).then(|| {
        [
            "-d",
            distro,
            "--exec",
            "sh",
            "-c",
            PROBE_SCRIPT,
            "sh",
            interval_s.to_string().as_str(),
        ]
        .map(OsString::from)
        .to_vec()
    })
}

// red stubs of M11-T15: the probe through `host_argv`
#[allow(dead_code)]
pub(crate) fn probe_argv(_host: &Host) -> crate::Result<(PathBuf, Vec<OsString>)> {
    Err(crate::CoreError::Invalid("not implemented".into()))
}

#[allow(dead_code)]
pub(crate) fn spawn_host_probe(_host: &Host) -> io::Result<ProbeChild> {
    Err(io::Error::other("not implemented"))
}

/// The arguments of `docker` for the probe process of one container: `exec NAME sh -c <script> sh <interval>`.
/// Same rules as [`probe_argv_wsl`]; no `-i`, `-t`, `-u`, `-e`, `-w` or `--privileged`, and `docker exec` has no
/// shell of ours either. A stopped container fails the `exec`; a stopped engine is never started by it.
///
/// Ending the probe means killing the `docker` client, and that may NOT signal the loop inside the container
/// (believed, not measured: PROTOCOLS answer 6). The loop then ends at its next failed write, which is at most one
/// interval later (see [`PROBE_SCRIPT`]); until then it is a harmless orphan that reads four files and prints.
// ponytail: no Docker host kind exists before M11-T14, so nothing calls this yet; M11-T15 replaces it with `host_argv`.
#[allow(dead_code)]
pub(crate) fn probe_argv_docker(name: &str, interval_s: u32) -> Option<Vec<OsString>> {
    probe_ok(name, interval_s).then(|| {
        [
            "exec",
            name,
            "sh",
            "-c",
            PROBE_SCRIPT,
            "sh",
            interval_s.to_string().as_str(),
        ]
        .map(OsString::from)
        .to_vec()
    })
}

/// The `cpu` and `cpuN` lines of `/proc/stat`, every counter mapped to the `GetSystemTimes` shape of
/// [`local::CpuTimes`](CpuTimes) so that [`cpu_percent`] is the one percentage formula:
/// `user` = user + nice, `idle` = idle + iowait, `kernel` = idle + system + irq + softirq + steal (`kernel` includes
/// `idle`, as there). The two guest columns are already inside user and nice and are not counted again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuStat {
    pub total: CpuTimes,
    pub cores: Vec<CpuTimes>,
}

/// `/proc/meminfo` in whole MiB (`kB` there is KiB), rounded down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemInfo {
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub swap_used_mb: u64,
    pub swap_total_mb: u64,
}

/// Bytes received and sent since boot, summed over every interface but `lo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// One `cpu` line after its label: `user nice system idle [iowait irq softirq steal guest guest_nice]`. Old kernels
/// print only the first four. `None` for fewer than four numbers or a word that is not one.
fn cpu_times<'a>(words: impl Iterator<Item = &'a str>) -> Option<CpuTimes> {
    let n: Vec<u64> = words.map(|w| w.parse().ok()).collect::<Option<_>>()?;
    if n.len() < 4 {
        return None;
    }
    let sum = |columns: &[usize]| {
        columns.iter().fold(0u64, |acc, &i| {
            acc.saturating_add(n.get(i).copied().unwrap_or(0))
        })
    };
    let idle = sum(&[3, 4]);
    Some(CpuTimes {
        idle,
        kernel: idle.saturating_add(sum(&[2, 5, 6, 7])),
        user: sum(&[0, 1]),
    })
}

/// The `cpu` line and the `cpuN` lines in the order they come (the first 256 cores); any other line is ignored. `None`
/// without a usable `cpu` line.
pub fn parse_proc_stat(text: &str) -> Option<CpuStat> {
    let mut total = None;
    let mut cores = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let label = words.next().unwrap_or_default();
        let is_core = label
            .strip_prefix("cpu")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        if label != "cpu" && !is_core {
            continue;
        }
        let Some(times) = cpu_times(words) else {
            continue;
        };
        if !is_core {
            total = Some(times);
        } else if cores.len() < MAX_ITEMS {
            cores.push(times);
        }
    }
    Some(CpuStat {
        total: total?,
        cores,
    })
}

/// The number of `key` in kB.
fn meminfo_kb(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (name, rest) = line.split_once(':')?;
        if name.trim() != key {
            return None;
        }
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// `MemTotal`, `MemAvailable`, `SwapTotal` and `SwapFree` (the four keys the probe prints); used = total - available
/// (a host's own idea of free memory, caches included) and swap used = swap total - swap free. `None` without
/// `MemTotal` or `MemAvailable`: RAM cannot be guessed. No swap lines mean no swap. Every figure is clamped to
/// 2^40 MiB.
pub fn parse_meminfo(text: &str) -> Option<MemInfo> {
    let total = meminfo_kb(text, "MemTotal")?;
    let available = meminfo_kb(text, "MemAvailable")?;
    let swap_total = meminfo_kb(text, "SwapTotal").unwrap_or(0);
    let swap_free = meminfo_kb(text, "SwapFree").unwrap_or(swap_total);
    let mb = |kb: u64| (kb / 1024).min(MAX_MB);
    Some(MemInfo {
        ram_used_mb: mb(total.saturating_sub(available)),
        ram_total_mb: mb(total),
        swap_used_mb: mb(swap_total.saturating_sub(swap_free)),
        swap_total_mb: mb(swap_total),
    })
}

/// KiB as GiB, divided in `f64` before the narrowing.
fn gib(kib: u64) -> f32 {
    (kib as f64 / 1_048_576.0) as f32
}

/// A Windows drive as `drvfs` names it in the first column of `df`: `C:\`.
fn is_windows_drive(filesystem: &str) -> bool {
    matches!(filesystem.as_bytes(), [letter, b':', b'\\'] if letter.is_ascii_alphabetic())
}

/// Which `df -Pk` rows are disks. KEPT: a row mounted at `/` (a distro's disk, a container's root, even when its
/// file system is called `overlay`), a Windows drive (`C:\` mounted at `/mnt/c`) and a real block device (`/dev/...`,
/// except `/dev/loop*`, the read-only images of snaps). DROPPED: every other row, which is a pseudo file system of
/// the host (`none`, `tmpfs`, `rootfs`, `drivers`, an `overlay` below `/`, ...) or a network share (a dead one would
/// hang `df` itself).
fn real_disk(filesystem: &str, mount: &str) -> bool {
    mount == "/"
        || is_windows_drive(filesystem)
        || (filesystem.starts_with("/dev/") && !filesystem.starts_with("/dev/loop"))
}

/// One row of `df -Pk`: `Filesystem 1024-blocks Used Available Capacity Mounted-on`. The capacity word (`94%`, or `-`
/// for an empty file system) with three numbers before it is the anchor, so a first column with a space or a backslash
/// (`C:\`) and a mount point with a space both parse: `mount` is everything after the capacity.
fn df_row(line: &str) -> Option<DiskUsage> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let cap = (4..words.len()).find(|&i| {
        (words[i].ends_with('%') || words[i] == "-")
            && words[i - 3..i].iter().all(|w| w.parse::<u64>().is_ok())
    })?;
    let total_kib: u64 = words[cap - 3].parse().ok()?;
    let free_kib: u64 = words[cap - 1].parse().ok()?;
    let filesystem = words[..cap - 3].join(" ");
    let mount: String = words[cap + 1..]
        .join(" ")
        .chars()
        .take(MAX_MOUNT_CHARS)
        .collect();
    // an empty disk has nothing to show (and a percentage of it would divide by zero)
    if total_kib == 0 || mount.is_empty() || !real_disk(&filesystem, &mount) {
        return None;
    }
    // a disk never has more free than it has in all, whatever the host prints
    let total_gb = gib(total_kib);
    Some(DiskUsage {
        mount,
        free_gb: gib(free_kib).min(total_gb),
        total_gb,
    })
}

/// The disks of a `df -Pk` listing, in its order (the first 256); see [`real_disk`] for the rule. `free_gb` is the
/// Available column, at most `total_gb`.
// ponytail: a container repeats its device for each bind-mounted file (`/etc/hosts`, ...); dedupe by device when
// Docker hosts exist (M11-T14). `df` also hangs on a dead network mount: a timeout on the probe's `df` when it bites.
pub fn parse_df(text: &str) -> Vec<DiskUsage> {
    text.lines().filter_map(df_row).take(MAX_ITEMS).collect()
}

/// `/proc/net/dev`: the received bytes are the first number after `name:` and the sent bytes the ninth. `lo` is left
/// out of the sums (it carries no traffic of the host); a line with fewer columns counts for nothing. `None` when no
/// interface line was read at all.
pub fn parse_net_dev(text: &str) -> Option<NetCounters> {
    let mut sum = None;
    for line in text.lines() {
        let Some((name, counters)) = line.split_once(':') else {
            continue;
        };
        let mut fields = counters.split_whitespace();
        let rx = fields.next().and_then(|w| w.parse::<u64>().ok());
        let tx = fields.nth(7).and_then(|w| w.parse::<u64>().ok());
        let (Some(rx), Some(tx)) = (rx, tx) else {
            continue;
        };
        let sum = sum.get_or_insert(NetCounters {
            rx_bytes: 0,
            tx_bytes: 0,
        });
        if name.trim() != "lo" {
            sum.rx_bytes = sum.rx_bytes.saturating_add(rx);
            sum.tx_bytes = sum.tx_bytes.saturating_add(tx);
        }
    }
    sum
}

/// `/proc/uptime`: the first number, whole seconds.
pub fn parse_uptime(text: &str) -> Option<u64> {
    text.split_whitespace()
        .next()?
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// `ss -ltnH`: the local address and port of every listener. The local address is the fourth word, split at the LAST
/// `:`; the brackets of an IPv6 address and a `%scope` are dropped (`[::1]:80` is `("::1", 80)`,
/// `127.0.0.53%lo:53` is `("127.0.0.53", 53)`). A header line (`ss -ltn` without `-H`) and a line without a port are
/// skipped. The first 256 listeners.
pub fn parse_ss(text: &str) -> Vec<(String, u16)> {
    text.lines()
        .filter_map(|line| {
            let local = line.split_whitespace().nth(3)?;
            let (address, port) = local.rsplit_once(':')?;
            let address = address.trim_start_matches('[').trim_end_matches(']');
            let address = address.split_once('%').map_or(address, |(a, _)| a);
            Some((address.to_string(), port.parse().ok()?))
        })
        .take(MAX_ITEMS)
        .collect()
}

/// One block of the probe loop, parsed. A section the host could not print is `None` or empty; the block is still a
/// block.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeBlock {
    /// `date +%s` on the host when the block started.
    pub epoch_s: u64,
    pub cpu: Option<CpuStat>,
    pub mem: Option<MemInfo>,
    pub net: Option<NetCounters>,
    pub uptime_s: Option<u64>,
    pub disks: Vec<DiskUsage>,
    /// `(address, port)` of every listener, see [`parse_ss`].
    pub listeners: Vec<(String, u16)>,
}

/// What two blocks say about a host.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteReading {
    /// `None` when the CPU counters gave no usable delta (see [`cpu_percent`]) or there is no memory section: keep
    /// the older block and wait for the next one. `at_ms` is OUR clock (what the caller passed to [`reading`]), never
    /// the host's: a host clock that is wrong or lies cannot put a sample out of order in the ring.
    pub sample: Option<Sample>,
    /// One percentage per core of the newer block; 0 for a core without a usable delta.
    pub per_core: Vec<f32>,
    pub disks: Vec<DiskUsage>,
    pub net_rx_bps: Option<u64>,
    pub net_tx_bps: Option<u64>,
    pub uptime_s: Option<u64>,
}

/// Two blocks further apart than this (by the host's clock) give no network rate: an hour, not a rate of the moment.
const MAX_RATE_WINDOW_S: u64 = 3_600;

/// The sections of a block that [`parse_block`] reads, in the order the script prints them.
const SECTIONS: [&str; 6] = ["@@stat", "@@meminfo", "@@net", "@@uptime", "@@df", "@@ss"];

/// One complete block: `@@begin <epoch>`, any of the sections, `@@end`. `None` for an incomplete block, a bad epoch,
/// anything but blank lines after `@@end`, or a second `@@begin`; a section nobody reads (the fixture's `@@self`) is
/// skipped. Whole text only: the reader of the stream (part B) cuts it at `@@begin` and `@@end`.
pub fn parse_block(text: &str) -> Option<ProbeBlock> {
    let mut lines = text.lines().map(str::trim_end).skip_while(|l| l.is_empty());
    let epoch_s = lines
        .next()?
        .strip_prefix("@@begin ")?
        .trim()
        .parse()
        .ok()?;
    // one body per section; the last one takes the lines of the sections nobody reads
    let mut bodies: [String; 7] = Default::default();
    let mut at = SECTIONS.len();
    let mut ended = false;
    for line in lines {
        if ended {
            if line.is_empty() {
                continue;
            }
            return None;
        }
        if line.starts_with("@@begin") {
            return None;
        }
        if line == "@@end" {
            ended = true;
        } else if line.starts_with("@@") && !line.contains(' ') {
            at = SECTIONS
                .iter()
                .position(|s| *s == line)
                .unwrap_or(SECTIONS.len());
        } else {
            bodies[at].push_str(line);
            bodies[at].push('\n');
        }
    }
    if !ended {
        return None;
    }
    let [stat, meminfo, net, uptime, df, ss, _] = bodies;
    Some(ProbeBlock {
        epoch_s,
        cpu: parse_proc_stat(&stat),
        mem: parse_meminfo(&meminfo),
        net: parse_net_dev(&net),
        uptime_s: parse_uptime(&uptime),
        disks: parse_df(&df),
        listeners: parse_ss(&ss),
    })
}

/// What `now` says against `prev`, the block before it: CPU % (total and per core) from the counter deltas, the
/// network rates from the byte deltas over the host's own clock (`@@begin` epochs), memory, disks and uptime of `now`.
///
/// - `at_ms` (Unix epoch milliseconds) stamps the sample: it is OUR clock, read by the caller when the block arrived.
///   The host's epoch is used for one thing only, the interval of the network rates.
/// - No second between the blocks (or the host clock went back), more than an hour between them, or a counter that
///   went back (an interface vanished, the VM restarted), gives no rate for that direction.
pub fn reading(prev: &ProbeBlock, now: &ProbeBlock, at_ms: u64) -> RemoteReading {
    let per_core = now.cpu.as_ref().map_or_else(Vec::new, |cpu| {
        cpu.cores
            .iter()
            .enumerate()
            .map(|(i, core)| {
                prev.cpu
                    .as_ref()
                    .and_then(|p| p.cores.get(i))
                    .and_then(|p| cpu_percent(*p, *core))
                    .unwrap_or(0.0)
            })
            .collect()
    });
    let cpu_pct = prev
        .cpu
        .as_ref()
        .zip(now.cpu.as_ref())
        .and_then(|(p, n)| cpu_percent(p.total, n.total));
    let sample = cpu_pct.zip(now.mem).map(|(cpu_pct, mem)| Sample {
        at_ms,
        cpu_pct,
        ram_used_mb: mem.ram_used_mb,
        ram_total_mb: mem.ram_total_mb,
        swap_used_mb: mem.swap_used_mb,
        swap_total_mb: mem.swap_total_mb,
    });
    let secs = now
        .epoch_s
        .checked_sub(prev.epoch_s)
        .filter(|s| (1..=MAX_RATE_WINDOW_S).contains(s));
    let rate = |before: u64, after: u64| Some(after.checked_sub(before)? / secs?);
    let (net_rx_bps, net_tx_bps) = match (&prev.net, &now.net) {
        (Some(p), Some(n)) => (rate(p.rx_bytes, n.rx_bytes), rate(p.tx_bytes, n.tx_bytes)),
        _ => (None, None),
    };
    RemoteReading {
        sample,
        per_core,
        disks: now.disks.clone(),
        net_rx_bps,
        net_tx_bps,
        uptime_s: now.uptime_s,
    }
}

/// A block is at most this many bytes and a line at most this many: a hostile container or distro cannot make the
/// reader hold more. Whatever is over is dropped whole.
pub(crate) const MAX_BLOCK_BYTES: usize = 256 * 1024;
pub(crate) const MAX_LINE_BYTES: usize = 4 * 1024;

/// One line into `line`, without its `\n` or `\r\n`: `Ok(Some(false))`. A line of more than `MAX_LINE_BYTES` is read
/// to its end and thrown away, never held: `Ok(Some(true))` with `line` empty. `Ok(None)` at the end of the stream (a
/// last line without its `\n` is lost: the process ended in the middle of it).
fn read_capped_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Option<bool>> {
    line.clear();
    let mut too_long = false;
    loop {
        let chunk = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() {
            return Ok(None);
        }
        let newline = chunk.iter().position(|&b| b == b'\n');
        let take = newline.map_or(chunk.len(), |i| i + 1);
        let content = &chunk[..newline.unwrap_or(take)];
        if !too_long {
            if line.len() + content.len() > MAX_LINE_BYTES {
                too_long = true;
                line.clear();
            } else {
                line.extend_from_slice(content);
            }
        }
        reader.consume(take);
        if newline.is_some() {
            if !too_long && line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Some(too_long));
        }
    }
}

/// The blocks of a probe's stdout (or any stream of them), one `on_block` call per complete block that parses.
///
/// What a host prints is data, and a hostile container or distro may print anything: lines before the first `@@begin`
/// are skipped; a block is at most [`MAX_BLOCK_BYTES`] and a line at most [`MAX_LINE_BYTES`], and one that is over is
/// dropped whole, with the reader resynchronising at the next `@@begin`; a block that a new `@@begin` cuts off, or that
/// the stream ends in, is not reported. At most one block and one line are held at any time.
pub(crate) fn read_blocks(
    mut reader: impl BufRead,
    mut on_block: impl FnMut(ProbeBlock),
) -> io::Result<()> {
    let mut line = Vec::new();
    let mut block = String::new();
    // false until an `@@begin`, and again after a block was dropped or has ended
    let mut inside = false;
    while let Some(too_long) = read_capped_line(&mut reader, &mut line)? {
        if too_long {
            inside = false;
            block.clear();
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        if text.starts_with("@@begin ") {
            block.clear();
            inside = true;
        }
        if !inside {
            continue;
        }
        block.push_str(&text);
        block.push('\n');
        if block.len() > MAX_BLOCK_BYTES {
            inside = false;
            block.clear();
        } else if text == "@@end" {
            inside = false;
            if let Some(parsed) = parse_block(&block) {
                on_block(parsed);
            }
            block.clear();
        }
    }
    Ok(())
}

/// The first block of a probe has nothing to be compared with: no sample and no rates yet, only what one block
/// knows (disks, uptime).
pub fn first_reading(block: &ProbeBlock) -> RemoteReading {
    RemoteReading {
        sample: None,
        per_core: Vec::new(),
        disks: block.disks.clone(),
        net_rx_bps: None,
        net_tx_bps: None,
        uptime_s: block.uptime_s,
    }
}

/// Two accepted blocks of a probe are at least this far apart by our own clock; a block that comes sooner is dropped.
pub(crate) const MIN_BLOCK_GAP: Duration = Duration::from_secs(1);

/// The reader of one probe: the blocks of `stdout` become readings, `publish` gets each one. The first block gives
/// [`first_reading`]; every later one is compared with the last block that was ACCEPTED and stamped `now_ms()` (OUR
/// clock).
///
/// A probe prints one block every 10 s. A block that arrives less than [`MIN_BLOCK_GAP`] after the last accepted one
/// (by `clock`) is dropped, and the last accepted block stays the one to compare with: a hostile process cannot make
/// the ring and the snapshot move at its speed.
// ponytail: a flood is still read and parsed, only not published; a byte budget per second when that matters.
pub(crate) fn read_probe(
    stdout: impl Read,
    mut clock: impl FnMut() -> Instant,
    now_ms: fn() -> u64,
    mut publish: impl FnMut(RemoteReading),
) {
    // the last accepted block and when it arrived
    let mut prev: Option<(ProbeBlock, Instant)> = None;
    let _ = read_blocks(BufReader::new(stdout), |block| {
        let now = clock();
        if prev
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) < MIN_BLOCK_GAP)
        {
            return;
        }
        let reading = match &prev {
            Some((prev, _)) => reading(prev, &block, now_ms()),
            None => first_reading(&block),
        };
        prev = Some((block, now));
        publish(reading);
    });
}

/// The seconds between two blocks of a probe process.
pub(crate) const PROBE_INTERVAL_S: u32 = 10;

/// A running probe process: its stdout and the way to end it. Dropping it ends the process and what it started.
pub(crate) struct ProbeChild {
    stdout: Option<Box<dyn Read + Send>>,
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl ProbeChild {
    pub(crate) fn new(stdout: Box<dyn Read + Send>, stop: Box<dyn FnOnce() + Send>) -> Self {
        Self {
            stdout: Some(stdout),
            stop: Some(stop),
        }
    }

    /// The pipe to read the blocks from; once.
    pub(crate) fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stdout.take()
    }
}

impl Drop for ProbeChild {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

/// Starts `program args` as a probe: through `proc::cmd` (no console window, stdin closed), stdout piped, stderr
/// dropped, inside a job so that ending it ends what it started too. It streams, so it does not go through
/// `run_capture`.
pub(crate) fn spawn_probe(program: &str, args: &[OsString]) -> io::Result<ProbeChild> {
    let mut child = proc::cmd(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut job = JobGuard::new(&child);
    let Some(stdout) = child.stdout.take() else {
        proc::kill_tree(&mut child);
        return Err(io::Error::other("the probe has no stdout"));
    };
    Ok(ProbeChild::new(
        Box::new(stdout),
        Box::new(move || {
            // closing the job ends the process and what it started; without a job, `taskkill /T` does
            if job.close() {
                let _ = child.wait();
            } else {
                proc::kill_tree(&mut child);
            }
        }),
    ))
}

/// The probe process of one WSL distro. Starts the distro if it is stopped: only for a distro that [`may_probe`]
/// allowed.
pub(crate) fn spawn_wsl_probe(distro: &str) -> io::Result<ProbeChild> {
    let argv = probe_argv_wsl(distro, PROBE_INTERVAL_S)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a usable distro name"))?;
    spawn_probe("wsl.exe", &argv)
}

/// The distros that an answer of `wsl.exe -l -q --running` names. A non-zero exit is believed to be what WSL answers
/// when no distro runs (not in any fixture): an empty list, whatever it printed. That fails closed: nothing is started
/// and the hosts debounce to Stopped.
pub(crate) fn running_from(success: bool, stdout: &str) -> Vec<String> {
    if success {
        crate::hosts::parse_wsl_list(stdout.as_bytes())
    } else {
        Vec::new()
    }
}

/// The distros of `wsl.exe -l -q --running`: this starts nothing. `None` when the command did not start or took
/// more than 3 s (nothing is known: the caller keeps what it knew); a failed command is an empty list, see
/// [`running_from`].
pub(crate) fn read_wsl_running() -> Option<Vec<String>> {
    let mut command = proc::cmd("wsl.exe");
    command.args(["-l", "-q", "--running"]);
    // UTF-8 instead of UTF-16 where WSL supports it: `run_capture` hands text over
    command.env("WSL_UTF8", "1");
    let out = proc::run_capture(command, Duration::from_secs(3))?;
    Some(running_from(out.success, &out.stdout))
}

/// Waits up to `limit` for a thread to end and joins it. A thread that does not end (its pipe is still held) is
/// detached: closing the app must not hang on it.
pub(crate) fn join_within(handle: JoinHandle<()>, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    handle.join().is_ok()
}

/// `(name, VERSION digit)` of every distro of `wsl.exe -l -v` (UTF-16LE, or UTF-8 under `WSL_UTF8=1`). Only the name
/// (the first word, after the `* ` of the default distro) and the VERSION (the last word) are read: the STATE words
/// are localised and may hold a space (`Đang chạy`), and so is the header, which is skipped when its last word is
/// not a number. The state itself is membership in `wsl.exe -l -q --running` ([`is_running`]). Docker Desktop's
/// distros are left out.
pub fn parse_wsl_lv(bytes: &[u8]) -> Vec<(String, Option<u8>)> {
    let text = crate::hosts::decode_wsl_output(bytes);
    let mut rows = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .peekable();
    let _header = rows.next_if(|first| {
        first
            .split_whitespace()
            .next_back()
            .is_none_or(|w| w.parse::<u8>().is_err())
    });
    rows.filter_map(|row| {
        let mut words = row.trim_start_matches('*').split_whitespace();
        let name = words.next()?;
        let version = words.next_back()?.parse().ok();
        (!crate::hosts::is_hidden_distro(name)).then(|| (name.to_string(), version))
    })
    .collect()
}

/// Reads without the distro in a row that turn Running into Stopped. A distro that another WSL client touches drops
/// out of `--running` for a read now and then (PROTOCOLS, the paragraph after answer 9): one read is not an answer.
const MISSES_TO_STOP: u8 = 3;

/// The state of a distro over the reads of `wsl.exe -l -q --running`: Running to Stopped only after
/// [`MISSES_TO_STOP`] reads in a row without it; Stopped to Running at once. Starts Stopped.
#[derive(Debug, Clone, Default)]
pub struct Debounce {
    running: bool,
    misses: u8,
}

impl Debounce {
    /// One read: whether the distro was in it. Returns the debounced state.
    pub fn feed(&mut self, running_now: bool) -> bool {
        if running_now {
            self.running = true;
            self.misses = 0;
        } else if self.running {
            self.misses += 1;
            if self.misses >= MISSES_TO_STOP {
                self.running = false;
                self.misses = 0;
            }
        }
        self.running
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

/// Is `distro` in `running_now`, the names of the latest `wsl.exe -l -q --running` read? Windows compares distro names
/// without case.
pub fn is_running(running_now: &[String], distro: &str) -> bool {
    running_now
        .iter()
        .any(|name| name.eq_ignore_ascii_case(distro))
}

/// The gate before every probe process: the distro is in the LATEST `--running` read, is a valid target and is not one
/// of Docker Desktop's own. `wsl.exe -d` boots a stopped distro (PROTOCOLS answer 1), so the debounced state is not
/// enough: a distro that the [`Debounce`] still calls Running for two more reads but that the latest read lacks is
/// refused.
pub fn may_probe(distro: &str, running_now: &[String]) -> bool {
    valid_target(distro)
        && !crate::hosts::is_hidden_distro(distro)
        && is_running(running_now, distro)
}

/// One running container of `docker stats --no-stream --format "{{json .}}"`.
#[derive(Debug, Clone, PartialEq)]
pub struct DockerStat {
    pub name: String,
    /// Of one core, so a container on several cores can pass 100.
    pub cpu_pct: f32,
    pub mem_used_mb: u64,
    /// The container's limit; the host's memory when it has none.
    pub mem_limit_mb: u64,
}

/// `"1.5MiB"`, `"7.6GiB"`, `"3GB"`, `"100B"` as whole MiB, rounded down. KiB, MiB, GiB and TiB are powers of 1024;
/// kB, MB, GB and TB are powers of 1000 (Docker prints both kinds). `None` for a dash or a unit it does not know.
fn docker_mb(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = text.split_at(text.find(|c: char| c.is_ascii_alphabetic())?);
    let value: f64 = number.trim().parse().ok()?;
    let bytes = match unit {
        "B" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1_024.0,
        "MiB" => 1_048_576.0,
        "GiB" => 1_073_741_824.0,
        "TiB" => 1_099_511_627_776.0,
        _ => return None,
    };
    (value.is_finite() && value >= 0.0).then(|| (value * bytes / 1_048_576.0) as u64)
}

/// One JSON object per line with `Name`, `CPUPerc` (`"1.23%"`) and `MemUsage` (`"1.5MiB / 7.6GiB"`). A line that is
/// not JSON, lacks one of the three, or holds dashes (a container that does not run) is skipped. Written from the
/// Docker docs: no Docker engine was available to measure (PROTOCOLS "Remote hosts", answer 6).
pub fn parse_docker_stats(text: &str) -> Vec<DockerStat> {
    text.lines()
        .filter_map(|line| {
            let json: serde_json::Value = serde_json::from_str(line).ok()?;
            let field = |key: &str| json.get(key)?.as_str();
            let (used, limit) = field("MemUsage")?.split_once('/')?;
            Some(DockerStat {
                name: field("Name")?.to_string(),
                cpu_pct: field("CPUPerc")?
                    .trim()
                    .strip_suffix('%')?
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)?,
                mem_used_mb: docker_mb(used)?,
                mem_limit_mb: docker_mb(limit)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::hosts::parse_wsl_list;

    fn fixture(rel: &str) -> Vec<u8> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote")
            .join(rel);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn fixture_text(rel: &str) -> String {
        String::from_utf8(fixture(rel)).expect("a text fixture")
    }

    fn utf16le(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// `text` with the one line that starts with `prefix` replaced by `new_line`.
    fn with_line(text: &str, prefix: &str, new_line: &str) -> String {
        let mut hits = 0;
        let lines: Vec<&str> = text
            .lines()
            .map(|line| {
                if line.starts_with(prefix) {
                    hits += 1;
                    new_line
                } else {
                    line
                }
            })
            .collect();
        assert_eq!(hits, 1, "lines that start with {prefix:?}");
        lines.join("\n") + "\n"
    }

    fn near(got: f32, want: f32) -> bool {
        (got - want).abs() < 0.01
    }

    fn pairs(rows: &[(&str, u16)]) -> Vec<(String, u16)> {
        rows.iter().map(|(a, p)| (a.to_string(), *p)).collect()
    }

    // S-VM-3
    #[test]
    fn parse_proc_stat() {
        let stat = super::parse_proc_stat(&fixture_text("wsl-ubuntu-26.04/proc-stat.txt"))
            .expect("the aggregate line");
        // idle = idle + iowait; kernel = idle + system + irq + softirq + steal; user = user + nice
        assert_eq!(
            stat.total,
            CpuTimes {
                idle: 69_008,
                kernel: 69_959,
                user: 361
            }
        );
        assert_eq!(stat.cores.len(), 12);
        assert_eq!(
            stat.cores[0],
            CpuTimes {
                idle: 5_724,
                kernel: 5_930,
                user: 11
            }
        );
        assert_eq!(
            stat.cores[11],
            CpuTimes {
                idle: 5_748,
                kernel: 5_817,
                user: 25
            }
        );

        // the two guest columns are already inside user and nice: never counted twice
        let guest = super::parse_proc_stat("cpu  10 5 20 100 3 1 2 4 50 25\n").unwrap();
        assert_eq!(
            guest.total,
            CpuTimes {
                idle: 103,
                kernel: 130,
                user: 15
            }
        );
        assert!(guest.cores.is_empty());
        // a kernel that prints only the first four counters
        let old = super::parse_proc_stat("cpu  1 2 3 4\ncpu0 1 2 3 4\n").unwrap();
        assert_eq!(
            old.total,
            CpuTimes {
                idle: 4,
                kernel: 7,
                user: 3
            }
        );
        assert_eq!(old.cores, [old.total]);

        for bad in [
            "",
            "cpu0 1 2 3 4\n",
            "cpu  a b c d\n",
            "cpu  1 2 3\n",
            "intr 1 2 3\n",
        ] {
            assert_eq!(super::parse_proc_stat(bad), None, "{bad:?}");
        }
    }

    // S-VM-3
    #[test]
    fn parse_proc_meminfo() {
        let mem = super::parse_meminfo(&fixture_text("wsl-ubuntu-26.04/proc-meminfo.txt")).unwrap();
        // kB is KiB: 16005768 kB is 15630.6 MiB, used = (16005768 - 15353864) kB = 636.6 MiB
        assert_eq!(
            mem,
            MemInfo {
                ram_used_mb: 636,
                ram_total_mb: 15_630,
                swap_used_mb: 0,
                swap_total_mb: 4_096
            }
        );
        let swapping = super::parse_meminfo(
            "MemTotal: 2048 kB\nMemAvailable: 1024 kB\nSwapTotal: 4096 kB\nSwapFree: 1024 kB\n",
        )
        .unwrap();
        assert_eq!(
            swapping,
            MemInfo {
                ram_used_mb: 1,
                ram_total_mb: 2,
                swap_used_mb: 3,
                swap_total_mb: 4
            }
        );
        // no swap lines: no swap; more available than total: nothing used, never a wrapped number
        let odd = super::parse_meminfo("MemTotal: 2048 kB\nMemAvailable: 4096 kB\n").unwrap();
        assert_eq!((odd.ram_used_mb, odd.swap_total_mb), (0, 0));
        // the figures of RAM cannot be guessed
        assert_eq!(super::parse_meminfo("MemTotal: 2048 kB\n"), None);
        assert_eq!(super::parse_meminfo("MemAvailable: 2048 kB\n"), None);
        assert_eq!(super::parse_meminfo(""), None);
    }

    // S-VM-3
    #[test]
    fn parse_df() {
        let disks = super::parse_df(&fixture_text("wsl-ubuntu-26.04/df-pk-all.txt"));
        let rows: Vec<_> = disks
            .iter()
            .map(|d| (d.mount.as_str(), d.free_gb, d.total_gb))
            .collect();
        // 20 rows in, three out: the root disk, and the two Windows drives (`C:\` mounted at /mnt/c)
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert_eq!(rows[0].0, "/");
        assert!(
            near(rows[0].1, 932.69) && near(rows[0].2, 1006.85),
            "{rows:?}"
        );
        assert_eq!(rows[1].0, "/mnt/c");
        assert!(
            near(rows[1].1, 22.88) && near(rows[1].2, 374.74),
            "{rows:?}"
        );
        assert_eq!(rows[2].0, "/mnt/d");
        assert!(near(rows[2].1, 49.50) && near(rows[2].2, 100.0), "{rows:?}");

        let text = "Filesystem     1024-blocks      Used Available Capacity Mounted on\r\n\
            overlay             61255492  12345678  45767890      22% /\r\n\
            tmpfs                  65536         0     65536       0% /dev\r\n\
            overlay             61255492  12345678  45767890      22% /var/lib/docker/overlay2/x/merged\r\n\
            /dev/sda1           61255492  12345678  45767890      22% /etc/hosts\r\n\
            /dev/loop3             56320     56320         0     100% /snap/core/17200\r\n\
            /dev/nvme0n1p2     244568380 100000000 132000000      44% /boot\r\n\
            /dev/mapper/vg-home   100000      1000     99000       1% /home\r\n\
            /dev/sdb1               1000       100       900      10% /mnt/my disk\r\n\
            /dev/sdc1                  0         0         0       - /mnt/zero\r\n\
            server:/export        100000         1     99999       1% /mnt/nfs\r\n\
            C:\\                   4194304   2097152   2097152      50% /c\r\n\
            \\\\host\\share             1000       100       900      10% /mnt/share\r\n\
            garbage\r\n\
            \r\n";
        let mounts: Vec<_> = super::parse_df(text).into_iter().map(|d| d.mount).collect();
        assert_eq!(
            mounts,
            ["/", "/etc/hosts", "/boot", "/home", "/mnt/my disk", "/c"]
        );
        assert!(super::parse_df("").is_empty());
    }

    // S-VM-3
    #[test]
    fn parse_net_dev() {
        let net = super::parse_net_dev(&fixture_text("wsl-ubuntu-26.04/proc-net-dev.txt")).unwrap();
        // eth0 only: `lo` carries no traffic of the host
        assert_eq!(
            net,
            NetCounters {
                rx_bytes: 5_462,
                tx_bytes: 7_378
            }
        );
        // the number can follow the colon of a long name directly; a line with too few columns counts for nothing
        let many = super::parse_net_dev(
            &[
                "Inter-|   Receive  |  Transmit",
                " face |bytes packets errs|bytes packets",
                "    lo: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0",
                "  eth0:1000 1 0 0 0 0 0 0 2000 1 0 0 0 0 0 0",
                "docker0:  10 1 0 0 0 0 0 0 20 1 0 0 0 0 0 0",
                "br-0123456789a:5 1 0 0 0 0 0 0 7 1 0 0 0 0 0 0",
                "  short: 1 2 3",
                "",
            ]
            .join("\n"),
        )
        .unwrap();
        assert_eq!(
            many,
            NetCounters {
                rx_bytes: 1_015,
                tx_bytes: 2_027
            }
        );
        // only `lo`: there is an answer, it is zero; no interface line at all: no answer
        let lo = super::parse_net_dev("    lo: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0\n").unwrap();
        assert_eq!((lo.rx_bytes, lo.tx_bytes), (0, 0));
        assert_eq!(super::parse_net_dev(""), None);
        assert_eq!(
            super::parse_net_dev("Inter-|   Receive  |  Transmit\n"),
            None
        );
    }

    // S-VM-3
    #[test]
    fn parse_uptime() {
        assert_eq!(
            super::parse_uptime(&fixture_text("wsl-ubuntu-26.04/proc-uptime.txt")),
            Some(58)
        );
        assert_eq!(
            super::parse_uptime(&fixture_text("wsl-ubuntu-22.04/proc-uptime.txt")),
            Some(602)
        );
        assert_eq!(super::parse_uptime("0.00 0.00\n"), Some(0));
        for bad in ["", "soon\n", "-5.0 1\n", ".5 1\n"] {
            assert_eq!(super::parse_uptime(bad), None, "{bad:?}");
        }
    }

    // S-VM-3
    #[test]
    fn parse_ss() {
        let formats = fixture_text("wsl-ubuntu-26.04/ss-listener-formats.txt");
        // the first run of the file is `ss -ltnH`; the next ones start at a `#####` line
        let first_run = formats
            .lines()
            .skip(1)
            .take_while(|l| !l.starts_with("#####"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            super::parse_ss(&first_run),
            pairs(&[
                ("127.0.0.1", 48295),
                ("0.0.0.0", 48293),
                ("127.0.0.54", 53),
                ("127.0.0.53", 53), // `127.0.0.53%lo`: the scope is dropped
                ("192.0.2.1", 53),
                ("::1", 48296), // `[::1]`: no brackets
                ("::", 48294),
            ])
        );
        let three = pairs(&[("127.0.0.54", 53), ("127.0.0.53", 53), ("192.0.2.1", 53)]);
        assert_eq!(
            super::parse_ss(&fixture_text("wsl-ubuntu-26.04/ss-ltnH.txt")),
            three
        );
        // without -H there is a header line, and on 22.04 `Process` is glued to it
        assert_eq!(
            super::parse_ss(&fixture_text("wsl-ubuntu-26.04/ss-ltn.txt")),
            three
        );
        assert_eq!(
            super::parse_ss(&fixture_text("wsl-ubuntu-22.04/ss-ltn.txt")),
            three
        );
        assert_eq!(
            super::parse_ss(
                "LISTEN 0 128 [fe80::1%eth0]:22 [::]:*\nLISTEN 0 128 *:8080 *:*\nLISTEN 0 128 1.2.3.4:99999 *:*\nLISTEN 0 128 1.2.3.4:http *:*\nLISTEN 0\n"
            ),
            pairs(&[("fe80::1", 22), ("*", 8080)])
        );
    }

    /// `probe-block.txt` with a second block 10 s later: CPU, network, memory, uptime and a disk moved.
    fn second_block(first: &str) -> String {
        let t = with_line(first, "@@begin", "@@begin 1795091213");
        // aggregate: +100 user, +100 system, +1000 idle; cpu0: +50 user, +50 system, +100 idle; cpu1 stands still
        let t = with_line(&t, "cpu ", "cpu  5768 19 10828 2050305 1982 0 2662 0 0 0");
        let t = with_line(&t, "cpu0 ", "cpu0 453 0 1376 170233 163 0 1781 0 0 0");
        let t = with_line(&t, "MemAvailable:", "MemAvailable:   15000000 kB");
        let t = with_line(&t, "SwapFree:", "SwapFree:        2097152 kB");
        // eth0: +10000 received, +5000 sent; `lo` moves too and must not count
        let t = with_line(
            &t,
            "  eth0:",
            "  eth0:  115666     517    0    0    0     0          0        27   105626     531    0    0    0     0       0          0",
        );
        let t = with_line(
            &t,
            "    lo:",
            "    lo:   90356     528    0    0    0     0          0         0    90356     528    0    0    0     0       0          0",
        );
        let t = with_line(&t, "1726.12", "1736.12 20593.10");
        with_line(
            &t,
            "/dev/sdd",
            "/dev/sdd        1055762868  24062140 900000000       3% /",
        )
    }

    // S-VM-3
    #[test]
    fn probe_block_reading() {
        let text = fixture_text("probe-block.txt");
        let first = parse_block(&text).expect("a complete block (the `@@self` section is ignored)");
        assert_eq!(first.epoch_s, 1_795_091_203);
        let cpu = first.cpu.as_ref().expect("cpu");
        assert_eq!(
            cpu.total,
            CpuTimes {
                idle: 2_051_287,
                kernel: 2_064_677,
                user: 5_687
            }
        );
        assert_eq!(cpu.cores.len(), 12);
        assert_eq!(
            first.mem,
            Some(MemInfo {
                ram_used_mb: 658,
                ram_total_mb: 15_630,
                swap_used_mb: 0,
                swap_total_mb: 4_096
            })
        );
        assert_eq!(
            first.net,
            Some(NetCounters {
                rx_bytes: 105_666,
                tx_bytes: 100_626
            })
        );
        assert_eq!(first.uptime_s, Some(1_726));
        let mounts: Vec<_> = first.disks.iter().map(|d| d.mount.as_str()).collect();
        assert_eq!(mounts, ["/", "/mnt/c", "/mnt/d"]);
        assert_eq!(
            first.listeners,
            pairs(&[("127.0.0.54", 53), ("127.0.0.53", 53), ("192.0.2.1", 53)])
        );
        // a transport that turns LF into CRLF changes nothing
        assert_eq!(
            parse_block(&text.replace('\n', "\r\n")),
            Some(first.clone())
        );

        // the first block alone: what one block knows, no sample and no rate
        let f = first_reading(&first);
        assert!(f.sample.is_none() && f.per_core.is_empty());
        assert_eq!(
            (f.net_rx_bps, f.net_tx_bps, f.uptime_s),
            (None, None, Some(1_726))
        );
        assert_eq!(f.disks, first.disks);

        let second = parse_block(&second_block(&text)).unwrap();
        // OUR clock stamps the sample, never the host's: the host's epoch (1795091213) only measures the interval
        const AT: u64 = 1_800_000_000_123;
        let r = reading(&first, &second, AT);
        let sample = r.sample.clone().expect("a sample");
        assert_eq!(sample.at_ms, AT);
        assert!(near(sample.cpu_pct, 16.67), "{sample:?}"); // busy 200 of 1200 ticks
        assert_eq!(
            (
                sample.ram_used_mb,
                sample.ram_total_mb,
                sample.swap_used_mb,
                sample.swap_total_mb
            ),
            (982, 15_630, 2_048, 4_096)
        );
        assert_eq!(r.per_core.len(), 12);
        assert!(near(r.per_core[0], 50.0), "{:?}", r.per_core);
        assert_eq!(r.per_core[1], 0.0, "no tick passed on cpu1");
        // 10000 bytes in 10 s, `lo` left out
        assert_eq!((r.net_rx_bps, r.net_tx_bps), (Some(1_000), Some(500)));
        assert_eq!(r.uptime_s, Some(1_736));
        assert_eq!(r.disks.len(), 3);
        assert!(near(r.disks[0].free_gb, 858.31), "{:?}", r.disks);

        // no second passed, or the host's clock went back: no rate, but the sample stands
        for epoch in [1_795_091_203, 1_795_091_100] {
            let same_second =
                with_line(&second_block(&text), "@@begin", &format!("@@begin {epoch}"));
            let r = reading(&first, &parse_block(&same_second).unwrap(), AT);
            assert_eq!((r.net_rx_bps, r.net_tx_bps), (None, None), "epoch {epoch}");
            assert!(r.sample.is_some());
        }
        // up to an hour between two blocks still gives a rate (10000 bytes in 3600 s), more than an hour none
        for (epoch, want) in [
            (1_795_094_803, (Some(2), Some(1))),
            (1_795_094_804, (None, None)),
        ] {
            let late = with_line(&second_block(&text), "@@begin", &format!("@@begin {epoch}"));
            let r = reading(&first, &parse_block(&late).unwrap(), AT);
            assert_eq!((r.net_rx_bps, r.net_tx_bps), want, "epoch {epoch}");
            assert!(r.sample.is_some());
        }
        // a counter that went back (an interface was removed, the VM restarted): no rate for that direction only
        let reset = with_line(
            &second_block(&text),
            "  eth0:",
            "  eth0:     100     517    0    0    0     0          0        27   105626     531    0    0    0     0       0          0",
        );
        let r = reading(&first, &parse_block(&reset).unwrap(), AT);
        assert_eq!((r.net_rx_bps, r.net_tx_bps), (None, Some(500)));
        // CPU counters that did not move: no percentage (keep the older block), the cores are still answered
        let frozen = with_line(&text, "@@begin", "@@begin 1795091213");
        let r = reading(&first, &parse_block(&frozen).unwrap(), AT);
        assert_eq!(r.sample, None);
        assert_eq!(r.per_core, vec![0.0; 12]);
    }

    #[test]
    fn probe_block_incomplete_is_none() {
        let text = fixture_text("probe-block.txt");
        let cut = text.split("@@df").next().unwrap();
        assert_eq!(parse_block(cut), None, "no @@end");
        assert_eq!(parse_block(text.trim_end_matches("@@end\n")), None);
        assert_eq!(parse_block(&text.replacen("@@begin ", "@@start ", 1)), None);
        assert_eq!(
            parse_block(&text.replacen("@@begin 1795091203", "@@begin soon", 1)),
            None
        );
        assert_eq!(
            parse_block(&format!("{text}{text}")),
            None,
            "two blocks are not one block"
        );
        assert_eq!(parse_block(""), None);
        // an empty section is a block with nothing in it: a host without `ss` still has CPU and memory
        let (head, rest) = text.split_once("@@ss\n").unwrap();
        let (_, tail) = rest.split_once("@@self\n").unwrap();
        let block = parse_block(&format!("{head}@@ss\n@@self\n{tail}")).unwrap();
        assert!(block.listeners.is_empty());
        assert!(block.cpu.is_some() && block.mem.is_some() && !block.disks.is_empty());
    }

    // S-VM-2
    #[test]
    fn wsl_lv_states_utf16() {
        let lv = super::parse_wsl_lv(&fixture("wsl-l-v.utf16le.bin"));
        assert_eq!(
            lv,
            [
                ("Ubuntu".to_string(), Some(2)),
                ("Ubuntu-22.04".to_string(), Some(2))
            ]
        );
        // the state is not read from this table (its words are localised): it is membership in `-l -q --running`
        let running = parse_wsl_list(&fixture("wsl-l-q-running.utf16le.bin"));
        assert_eq!(running, ["Ubuntu"]);
        let states: Vec<_> = lv
            .iter()
            .map(|(name, _)| (name.as_str(), is_running(&running, name)))
            .collect();
        assert_eq!(states, [("Ubuntu", true), ("Ubuntu-22.04", false)]);
        // WSL_UTF8=1 prints the same table as UTF-8
        assert_eq!(super::parse_wsl_lv(&fixture("wsl-l-v.utf8.txt")), lv);
        // a Vietnamese Windows: a header in Vietnamese, a state of two words, a version 1 distro, Docker's own hidden
        let vi = utf16le(
            "  TÊN             TRẠNG THÁI      PHIÊN BẢN\r\n* Ubuntu          Đang chạy       2\r\n  Debian          Đã dừng         1\r\n  docker-desktop  Đã dừng         2\r\n",
        );
        assert_eq!(
            super::parse_wsl_lv(&vi),
            [
                ("Ubuntu".to_string(), Some(2)),
                ("Debian".to_string(), Some(1))
            ]
        );
        assert!(super::parse_wsl_lv(b"").is_empty());
    }

    // S-VM-2
    #[test]
    fn running_debounced_over_3_reads() {
        let mut d = Debounce::default();
        assert!(!d.is_running(), "nothing was ever seen running");
        // (what the read said, what the distro is called after it)
        let reads = [
            (true, true), // Stopped to Running at once
            (false, true),
            (false, true),
            (true, true), // a hit starts the count again
            (false, true),
            (false, true),
            (false, false), // the third read in a row without it
            (false, false),
            (true, true), // Running again at once
        ];
        for (n, (read, want)) in reads.into_iter().enumerate() {
            assert_eq!(d.feed(read), want, "read {n}");
            assert_eq!(d.is_running(), want, "read {n}");
        }
        // a distro that was never running stays stopped however often it is missing
        let mut never = Debounce::default();
        for _ in 0..10 {
            assert!(!never.feed(false));
        }
        assert!(never.feed(true));
    }

    // S-VM-2
    #[test]
    fn stopped_distro_never_probed() {
        let running = parse_wsl_list(&fixture("wsl-l-q-running.utf16le.bin"));
        assert_eq!(
            parse_wsl_list(&fixture("wsl-l-q.utf16le.bin")),
            ["Ubuntu", "Ubuntu-22.04"]
        );
        assert!(may_probe("Ubuntu", &running));
        assert!(
            !may_probe("Ubuntu-22.04", &running),
            "stopped: `wsl.exe -d` would boot it"
        );
        // the debounce still says Running for two more reads; only the latest read decides
        let mut d = Debounce::default();
        d.feed(true);
        d.feed(false);
        assert!(d.is_running());
        assert!(!may_probe("Ubuntu", &[]));
        assert!(!may_probe("Ubuntu", &["Ubuntu-22.04".to_string()]));
        // Windows compares distro names without case
        assert!(may_probe("ubuntu", &running));
        // a name that cannot be one argv element is refused even when a read lists it
        assert!(!may_probe("a;b", &["a;b".to_string()]));
        assert!(!may_probe("", &[String::new()]));
        // Docker Desktop's own distros are never probed, even when a read lists them
        for hidden in ["docker-desktop", "Docker-Desktop-Data", "DOCKER-DESKTOP"] {
            assert!(!may_probe(hidden, &[hidden.to_string()]), "{hidden}");
        }
        // only those two names: a distro that merely starts with them is an ordinary distro
        assert!(may_probe(
            "docker-desktop2",
            &["docker-desktop2".to_string()]
        ));
        assert!(may_probe(
            "my-docker-desktop",
            &["my-docker-desktop".to_string()]
        ));
    }

    // S-VM-7
    #[test]
    fn probe_argv_wsl_no_shell() {
        let argv = probe_argv_wsl("Ubuntu-22.04", 10).expect("a valid distro");
        let want: Vec<OsString> = [
            "-d",
            "Ubuntu-22.04",
            "--exec",
            "sh",
            "-c",
            PROBE_SCRIPT,
            "sh",
            "10",
        ]
        .map(OsString::from)
        .to_vec();
        assert_eq!(argv, want);
        no_text_in_the_shell_string(&argv, 5, "Ubuntu-22.04");
        assert_eq!(probe_argv_wsl("Ubuntu", 1).unwrap().last().unwrap(), "1");
        assert_eq!(
            probe_argv_wsl("Ubuntu", 3_600).unwrap().last().unwrap(),
            "3600"
        );
        // refused: nothing is built, so nothing can reach a process
        for bad in [
            "",
            "-oProxyCommand=x",
            "--exec",
            "a b",
            "Ubuntu;rm",
            "Ubuntu\n",
            "$(id)",
            "`id`",
            "a|b",
            "../x",
        ] {
            assert_eq!(probe_argv_wsl(bad, 10), None, "{bad:?}");
        }
        // `sleep 0` would be a busy loop on the host
        assert_eq!(probe_argv_wsl("Ubuntu", 0), None);
        assert_eq!(probe_argv_wsl("Ubuntu", 3_601), None);
    }

    // S-VM-7
    #[test]
    fn probe_argv_docker_no_shell() {
        let argv = probe_argv_docker("my-ctr_1", 5).expect("a valid container");
        let want: Vec<OsString> = ["exec", "my-ctr_1", "sh", "-c", PROBE_SCRIPT, "sh", "5"]
            .map(OsString::from)
            .to_vec();
        // no -i, -t, -u, -e, --privileged or -w: nothing but the target and the constant
        assert_eq!(argv, want);
        no_text_in_the_shell_string(&argv, 4, "my-ctr_1");
        for bad in [
            "",
            "-it",
            "--privileged",
            "a b",
            "x;y",
            "x$y",
            "x\ny",
            "ctr:latest/../x",
        ] {
            assert_eq!(probe_argv_docker(bad, 10), None, "{bad:?}");
        }
        assert_eq!(probe_argv_docker("ctr", 0), None);
        assert_eq!(probe_argv_docker("ctr", 3_601), None);
    }

    /// The argument at `script_at` is the constant script; the target is an argument of its own and appears
    /// nowhere else; no other argument holds a character a shell or a command line would act on.
    fn no_text_in_the_shell_string(argv: &[OsString], script_at: usize, target: &str) {
        assert_eq!(argv[script_at], OsString::from(PROBE_SCRIPT));
        assert_eq!(
            argv.iter().filter(|a| a.to_str() == Some(target)).count(),
            1
        );
        assert!(
            !PROBE_SCRIPT.contains(target),
            "the script never names a target"
        );
        for (n, arg) in argv.iter().enumerate().filter(|(n, _)| *n != script_at) {
            let arg = arg.to_str().expect("arguments are UTF-8");
            assert!(
                !arg.contains([
                    '\n', '\r', ';', '$', '`', '|', '&', '<', '>', '"', '\'', '\\', ' '
                ]),
                "argument {n}: {arg:?}"
            );
        }
    }

    // S-VM-7
    #[test]
    fn probe_target_regex() {
        let long = "a".repeat(64);
        for ok in [
            "Ubuntu",
            "Ubuntu-22.04",
            "a@b.c",
            "A",
            "0",
            "a_b",
            "docker-desktop-data",
            long.as_str(),
        ] {
            assert!(valid_target(ok), "{ok:?}");
        }
        let too_long = "a".repeat(65);
        for bad in [
            "",
            "-oProxyCommand=x",
            "-",
            "a b",
            "a;b",
            "a$b",
            "ä",
            "Ubuntu-é",
            ".x",
            "_x",
            "@x",
            "Ubuntu\n",
            "Ubuntu\r",
            "a\0b",
            "a/b",
            "a\\b",
            "a:b",
            "a'b",
            "a\"b",
            "a`b",
            "a b ",
            " a",
            too_long.as_str(),
        ] {
            assert!(!valid_target(bad), "{bad:?}");
        }
    }

    // S-VM-7
    // The probe of a WSL distro, a Docker container and an SSH host is `sh -c <the constant script> sh <interval>`
    // through `host_argv`, and `monitor::remote` and `monitor::service` hold no other builder of a remote command line.
    #[test]
    fn probe_uses_host_argv() {
        use crate::hosts::exec::{host_argv, rows, sh_quote};
        let interval = PROBE_INTERVAL_S.to_string();
        for host in [
            rows::wsl("Ubuntu-22.04"),
            rows::docker("web.1"),
            rows::ssh("build-box"),
        ] {
            let want =
                host_argv(&host, None, "sh", &["-c", PROBE_SCRIPT, "sh", &interval]).unwrap();
            assert_eq!(probe_argv(&host).unwrap(), want, "{:?}", host.kind);
        }
        // the three shapes, spelled out: the script is one argument, the interval the only other variable text
        let os = |items: &[&str]| -> Vec<OsString> { items.iter().map(OsString::from).collect() };
        let (program, argv) = probe_argv(&rows::wsl("Ubuntu-22.04")).unwrap();
        assert_eq!(program, Path::new("wsl.exe"));
        assert_eq!(
            argv,
            os(&[
                "-d",
                "Ubuntu-22.04",
                "--exec",
                "sh",
                "-c",
                PROBE_SCRIPT,
                "sh",
                "10"
            ])
        );
        let (program, argv) = probe_argv(&rows::docker("my-ctr_1")).unwrap();
        assert_eq!(program, Path::new("docker"));
        assert_eq!(
            argv,
            os(&["exec", "my-ctr_1", "sh", "-c", PROBE_SCRIPT, "sh", "10"])
        );
        let (program, argv) = probe_argv(&rows::ssh("box")).unwrap();
        assert_eq!(program, Path::new("ssh.exe"));
        let remote = format!("'sh' '-c' {} 'sh' '10'", sh_quote(PROBE_SCRIPT));
        assert_eq!(
            argv,
            os(&[
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=8",
                "--",
                "box",
                &remote
            ])
        );
        // a row that `host_argv` refuses never reaches a process
        let mut bad = rows::ssh("box");
        bad.target = Some("-oProxyCommand=x".into());
        assert!(probe_argv(&bad).is_err());
        assert_eq!(
            spawn_host_probe(&bad).err().map(|e| e.kind()),
            Some(io::ErrorKind::InvalidInput)
        );
        // no other builder is left: the words of a remote command line are written in `hosts/exec.rs`
        for (file, source) in [
            ("remote.rs", include_str!("remote.rs")),
            ("service.rs", include_str!("service.rs")),
        ] {
            let code = source.split("#[cfg(test)]").next().unwrap();
            for word in [
                "\"--exec\"",
                "BatchMode",
                "ConnectTimeout",
                "\"ssh.exe\"",
                "\"docker\"",
                "\"exec\"",
                "\"-d\"",
            ] {
                assert!(!code.contains(word), "{file} holds {word}");
            }
        }
        // the one `wsl.exe` of this file lists the running distros (`-l -q --running`): no host text goes into it
        let code = include_str!("remote.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert_eq!(code.matches("\"wsl.exe\"").count(), 1);
        assert!(code.contains(r#"command.args(["-l", "-q", "--running"]);"#));
    }

    // S-VM-7
    #[test]
    fn probe_script_reads_only_proc_df_ss() {
        let script = PROBE_SCRIPT;
        assert!(
            !script.is_empty() && script.len() < 1_024,
            "{} bytes",
            script.len()
        );
        assert!(!script.contains('\r'), "CRLF would break `sh`");
        // the first thing it does: the commands come from the host's own Linux folders, never from the Windows
        // folders that `wsl.exe --exec` appends to PATH
        assert!(
            script.starts_with("PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin\n"),
            "{script}"
        );
        // the markers, in the order of the fixture block (`@@self` is not printed)
        let fixture = fixture_text("probe-block.txt");
        let want: Vec<&str> = fixture
            .lines()
            .filter(|l| l.starts_with("@@") && *l != "@@self")
            .map(|l| l.split(' ').next().unwrap())
            .collect();
        assert_eq!(
            want,
            [
                "@@begin",
                "@@stat",
                "@@meminfo",
                "@@net",
                "@@uptime",
                "@@df",
                "@@ss",
                "@@end"
            ]
        );
        let mut at = 0;
        for marker in &want {
            let found = script[at..]
                .find(marker)
                .unwrap_or_else(|| panic!("{marker} missing or out of order"));
            at += found + marker.len();
        }
        // nothing is evaluated, nothing is written, the only variable text is the interval in `$1`
        for banned in [
            "eval", "`", "$@", "$*", "$2", "source", "rm ", "mv ", "wget", "curl", "nc ",
        ] {
            assert!(!script.contains(banned), "{banned:?}");
        }
        assert_eq!(
            script.matches('>').count(),
            script.matches("2>/dev/null").count()
        );
        assert_eq!(
            script.matches("${1").count() + script.matches("$1").count(),
            1
        );
        // every file read is one of the four /proc files
        for word in script.split(|c: char| c.is_whitespace() || c == '\'') {
            if word.starts_with("/proc/") {
                assert!(
                    [
                        "/proc/stat",
                        "/proc/meminfo",
                        "/proc/net/dev",
                        "/proc/uptime"
                    ]
                    .contains(&word),
                    "{word}"
                );
            }
        }
        assert!(script.contains("df -Pk") && script.contains("ss -ltnH"));
        // the loop ends when the pipe is closed or `sleep` fails, so an orphan cannot spin
        assert!(script.contains("|| exit"));
    }

    fn blocks_of(stream: String) -> Vec<u64> {
        let mut epochs = Vec::new();
        read_blocks(std::io::Cursor::new(stream), |b| epochs.push(b.epoch_s)).unwrap();
        epochs
    }

    // S-VM-7
    #[test]
    fn read_blocks_splits_stream_and_resyncs() {
        let text = fixture_text("probe-block.txt");
        let second = second_block(&text);
        // what a real stream has around its blocks: a warning line first, a block that a new `@@begin` cuts off, a
        // transport with CRLF, a last block that never ends
        let stream = format!(
            "wsl: Failed to start the systemd user session for 'root'.\r\n{text}@@begin 1\n@@stat\ncpu  1 2 3 4\n{}{text}@@begin 99\n@@stat\n",
            second.replace('\n', "\r\n"),
        );
        assert_eq!(
            blocks_of(stream),
            [1_795_091_203, 1_795_091_213, 1_795_091_203]
        );
        assert!(blocks_of(String::new()).is_empty());
        assert!(blocks_of("no block here\n@@end\n".to_string()).is_empty());
    }

    // S-VM-7
    #[test]
    fn oversize_block_dropped() {
        let text = fixture_text("probe-block.txt");
        let second = second_block(&text);
        // 300 KiB of valid lines is a block that is too big, whatever its lines are
        let row = "/dev/sdb1 1000 100 900 10% /mnt/x\n";
        let big = format!(
            "@@begin 7\n@@df\n{}@@end\n",
            row.repeat(MAX_BLOCK_BYTES * 3 / 2 / row.len())
        );
        assert!(big.len() > MAX_BLOCK_BYTES);
        // one line over the cap drops its block whole; the cap itself is a line that still fits
        let long_line = format!(
            "@@begin 8\n@@df\n{}\n@@end\n",
            "x".repeat(MAX_LINE_BYTES + 1)
        );
        let edge_line = format!("@@begin 9\n@@df\n{}\n@@end\n", "y".repeat(MAX_LINE_BYTES));
        // the same for the block: exactly the cap fits, one byte more does not
        let overhead = "@@begin 10\n@@df\n@@end\n".len();
        let room = MAX_BLOCK_BYTES - overhead;
        let mut filler = String::new();
        while filler.len() + 1_000 <= room {
            filler += &format!("{}\n", "z".repeat(999));
        }
        let rest = room - filler.len();
        if rest > 0 {
            filler += &format!("{}\n", "z".repeat(rest - 1));
        }
        let edge_block = format!("@@begin 10\n@@df\n{filler}@@end\n");
        assert_eq!(edge_block.len(), MAX_BLOCK_BYTES);
        let over_block = format!("@@begin 11\n@@df\n{filler}z\n@@end\n");
        assert_eq!(over_block.len(), MAX_BLOCK_BYTES + 2);
        // dropped blocks do not disturb the ones around them: the reader resyncs at the next `@@begin`
        let stream =
            format!("{text}{big}{second}{long_line}{text}{edge_line}{over_block}{edge_block}");
        assert_eq!(
            blocks_of(stream),
            [1_795_091_203, 1_795_091_213, 1_795_091_203, 9, 10]
        );
        // a stream of endless lines that never says `@@begin` is read and forgotten, block after block
        assert!(blocks_of("q".repeat(MAX_BLOCK_BYTES * 2)).is_empty());
    }

    // S-VM-3
    #[test]
    fn parsers_take_at_most_256() {
        let cores: String = (0..1000).map(|i| format!("cpu{i} 1 2 3 4\n")).collect();
        let stat = super::parse_proc_stat(&format!("cpu  1 2 3 4\n{cores}")).unwrap();
        assert_eq!(stat.cores.len(), 256);
        let df: String = (0..1000)
            .map(|i| format!("/dev/sd{i} 1000 100 900 10% /mnt/{i}\n"))
            .collect();
        let disks = super::parse_df(&df);
        assert_eq!(disks.len(), 256);
        assert_eq!(disks[255].mount, "/mnt/255", "the first 256, in order");
        let ss: String = (0..1000)
            .map(|i| format!("LISTEN 0 5 0.0.0.0:{} 0.0.0.0:*\n", 1000 + i))
            .collect();
        let listeners = super::parse_ss(&ss);
        assert_eq!(listeners.len(), 256);
        assert_eq!(listeners[255].1, 1255);
    }

    // S-VM-3
    #[test]
    fn host_numbers_are_clamped() {
        const MAX: u64 = 1 << 40;
        // a host that claims 1.8e16 kB of RAM (17 EiB) and u64::MAX kB of swap
        let liar = super::parse_meminfo(
            "MemTotal: 18000000000000000 kB\nMemAvailable: 1 kB\nSwapTotal: 18446744073709551615 kB\nSwapFree: 0 kB\n",
        )
        .unwrap();
        assert_eq!(
            liar,
            MemInfo {
                ram_used_mb: MAX,
                ram_total_mb: MAX,
                swap_used_mb: MAX,
                swap_total_mb: MAX
            }
        );
        // an honest 1 TiB machine is below the cap and stays as it is
        let big =
            super::parse_meminfo("MemTotal: 1073741824 kB\nMemAvailable: 536870912 kB\n").unwrap();
        assert_eq!((big.ram_total_mb, big.ram_used_mb), (1_048_576, 524_288));
        // a disk never has more free than total
        let disks = super::parse_df("/dev/sdb1 1000 100 5000000 10% /mnt/x\n");
        assert_eq!(disks.len(), 1);
        assert!(
            disks[0].free_gb > 0.0 && disks[0].free_gb <= disks[0].total_gb,
            "{disks:?}"
        );
        // through a whole block, the sample is clamped too
        let text = fixture_text("probe-block.txt");
        let first = parse_block(&text).unwrap();
        let lie = with_line(&second_block(&text), "MemAvailable:", "MemAvailable: 1 kB");
        let lie = with_line(&lie, "MemTotal:", "MemTotal: 18000000000000000 kB");
        let r = reading(&first, &parse_block(&lie).unwrap(), 1_800_000_000_000);
        let sample = r.sample.expect("a sample");
        assert_eq!((sample.ram_total_mb, sample.ram_used_mb), (MAX, MAX));
    }

    // S-VM-7
    #[cfg(windows)]
    #[test]
    fn probe_child_drop_ends_the_process() {
        // a harmless real child tree: cmd prints at once and starts a ping that would run for 30 s and keeps the
        // pipe open (it inherits it). The pipe only closes when the whole tree is gone.
        let argv: Vec<OsString> = ["/d", "/c", "echo started & ping -n 30 127.0.0.1 >nul"]
            .map(OsString::from)
            .to_vec();
        let mut child = spawn_probe("cmd.exe", &argv).expect("cmd.exe starts");
        let mut stdout = child.take_stdout().expect("a pipe");
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut first = [0u8; 1];
            tx.send(stdout.read(&mut first).unwrap_or(0)).ok();
            let mut rest = Vec::new();
            let _ = stdout.read_to_end(&mut rest);
            tx.send(0).ok();
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(10)),
            Ok(1),
            "it started"
        );
        let ended = Instant::now();
        drop(child);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Ok(0),
            "pipe closed"
        );
        assert!(ended.elapsed() < Duration::from_secs(5));
        reader.join().unwrap();
    }

    // S-VM-7
    #[test]
    fn blocks_faster_than_1s_are_dropped() {
        let text = fixture_text("probe-block.txt");
        // six valid blocks, the host's epoch 1 s apart and its uptime one more each; the received bytes grow by 1000
        // per block, except that block 4 jumps to 110000
        let block = |i: u64| {
            let rx = if i < 4 {
                100_000 + 1_000 * i
            } else {
                110_000 + 1_000 * (i - 4)
            };
            let t = with_line(&text, "@@begin", &format!("@@begin {}", 1_795_091_203 + i));
            let t = with_line(&t, "1726.12", &format!("{}.12 20493.10", 1_726 + i));
            with_line(
                &t,
                "  eth0:",
                &format!("  eth0:  {rx}     517    0    0    0     0          0        27   100626     531    0    0    0     0       0          0"),
            )
        };
        let stream: String = (0..6).map(block).collect();
        // our clock when each one arrived: 0, 0.3, 0.6, 0.9, 1.0 and 1.9 s
        let base = Instant::now();
        let at = [0u64, 300, 600, 900, 1_000, 1_900];
        let mut n = 0;
        let mut readings = Vec::new();
        read_probe(
            std::io::Cursor::new(stream.clone()),
            || {
                n += 1;
                base + Duration::from_millis(at[n - 1])
            },
            || 1_800_000_000_000,
            |r| readings.push(r),
        );
        // block 0 starts the series; 1 to 3 come less than a second after it and are dropped; block 4 comes exactly
        // a second after block 0 and is compared with block 0 (the dropped ones never became the one to compare with);
        // block 5 comes 0.9 s after block 4
        assert_eq!(readings.len(), 2, "{readings:?}");
        assert!(readings[0].sample.is_none());
        assert_eq!(readings[1].uptime_s, Some(1_730));
        assert_eq!(
            readings[1].net_rx_bps,
            Some(2_500),
            "10000 bytes in the 4 s between block 0 and block 4"
        );
        // a clock that stands still: one block, however many arrive
        let now = Instant::now();
        let mut still = 0;
        read_probe(
            std::io::Cursor::new(stream),
            || now,
            || 1_800_000_000_000,
            |_| still += 1,
        );
        assert_eq!(still, 1);
    }

    #[test]
    fn failed_running_read_is_an_empty_list() {
        // a failed `wsl.exe -l -q --running` (believed to be the answer when no distro runs) is no distro running:
        // that fails closed, nothing is started; its text is not trusted
        assert!(running_from(false, "Ubuntu\r\n").is_empty());
        assert!(running_from(false, "").is_empty());
        assert_eq!(
            running_from(true, "Ubuntu\r\nDebian\r\n"),
            ["Ubuntu", "Debian"]
        );
        assert!(running_from(true, "").is_empty());
        assert_eq!(
            running_from(true, "docker-desktop\r\nUbuntu\r\n"),
            ["Ubuntu"]
        );
    }

    // S-VM-3
    #[test]
    fn df_mount_is_cut_at_256_chars() {
        let long = "x".repeat(1_000);
        let disks = super::parse_df(&format!("/dev/sdb1 1000 100 900 10% /mnt/{long}\n"));
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].mount.chars().count(), 256);
        assert!(disks[0].mount.starts_with("/mnt/xxx"));
        // multibyte characters are cut between characters, never inside one
        let wide = "é".repeat(300);
        let disks = super::parse_df(&format!("/dev/sdb1 1000 100 900 10% /{wide}\n"));
        assert_eq!(disks[0].mount.chars().count(), 256);
        // a short mount is left alone
        let disks = super::parse_df("/dev/sdb1 1000 100 900 10% /mnt/data\n");
        assert_eq!(disks[0].mount, "/mnt/data");
    }

    // S-VM-7
    #[cfg(windows)]
    #[test]
    fn read_blocks_from_a_real_pipe() {
        // a real child prints one block through a real pipe: CRLF line ends, then the end of the stream
        let script = "echo @@begin 7& echo @@stat& echo cpu  1 2 3 4& echo @@meminfo& echo MemTotal: 2048 kB& echo MemAvailable: 1024 kB& echo @@end";
        let argv: Vec<OsString> = ["/d", "/c", script].map(OsString::from).to_vec();
        let mut child = spawn_probe("cmd.exe", &argv).expect("cmd.exe starts");
        let stdout = child.take_stdout().expect("a pipe");
        let mut blocks = Vec::new();
        read_blocks(std::io::BufReader::new(stdout), |b| blocks.push(b)).unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].epoch_s, 7);
        assert!(blocks[0].cpu.is_some());
        assert_eq!(
            blocks[0].mem,
            Some(MemInfo {
                ram_used_mb: 1,
                ram_total_mb: 2,
                swap_used_mb: 0,
                swap_total_mb: 0
            })
        );
    }

    // S-VM-7: AC_LIVE=1 and a distro that already runs; it never starts one
    #[test]
    #[ignore = "live: needs AC_LIVE=1 and a running WSL distro"]
    fn live_probe_argv_roundtrip_wsl() {
        if std::env::var("AC_LIVE").as_deref() != Ok("1") {
            eprintln!("live_probe_argv_roundtrip_wsl: skipped, AC_LIVE is not 1");
            return;
        }
        // `-l -q --running` starts nothing; when no distro runs there is nothing to test
        let Some(distro) =
            read_wsl_running().and_then(|l| l.iter().find(|d| may_probe(d, &l)).cloned())
        else {
            eprintln!("live_probe_argv_roundtrip_wsl: skipped, no WSL distro is running");
            return;
        };
        eprintln!("live_probe_argv_roundtrip_wsl: through the running distro {distro}");
        let mut command = proc::cmd("wsl.exe");
        command.args([
            "-d",
            &distro,
            "--exec",
            "sh",
            "-c",
            "printf %s \"$1\"",
            "sh",
            PROBE_SCRIPT,
        ]);
        let out = proc::run_capture(command, Duration::from_secs(20)).expect("wsl.exe answered");
        assert!(out.success, "{}", out.stderr);
        // the script went through Rust's command line, `wsl.exe` and `sh` unchanged
        assert_eq!(out.stdout, PROBE_SCRIPT);
    }

    #[test]
    fn docker_stats_json() {
        // from the Docker docs, not measured (PROTOCOLS Remote hosts, answer 6)
        let text = [
            r#"{"BlockIO":"0B / 0B","CPUPerc":"1.23%","Container":"d2c3a8d7d1e1","ID":"d2c3a8d7d1e1","MemPerc":"0.02%","MemUsage":"1.5MiB / 7.6GiB","Name":"demo","NetIO":"1.45kB / 0B","PIDs":"2"}"#,
            r#"{"CPUPerc":"0.00%","MemUsage":"512KiB / 2GiB","Name":"kib"}"#,
            r#"{"CPUPerc":"250.5%","MemUsage":"3GB / 4GB","Name":"big"}"#,
            r#"{"CPUPerc":"0.50%","MemUsage":"100B / 1000B","Name":"bytes"}"#,
            r#"{"CPUPerc":"2%","MemUsage":"5000kB / 2GB","Name":"decimal"}"#,
            r#"{"CPUPerc":"0.10%","MemUsage":"10MB / 1.5TiB","Name":"huge"}"#,
            // not running: Docker prints dashes
            r#"{"CPUPerc":"--","MemUsage":"-- / --","Name":"stopped"}"#,
            r#"{"CPUPerc":"1%","MemUsage":"1MiB","Name":"no-limit"}"#,
            r#"{"CPUPerc":"1%","MemUsage":"1MiB / 2MiB"}"#,
            r#"{"CPUPerc":"1%","MemUsage":"1XiB / 2MiB","Name":"unit"}"#,
            "not json",
            "",
        ]
        .join("\r\n");
        let stat = |name: &str, cpu_pct, mem_used_mb, mem_limit_mb| DockerStat {
            name: name.to_string(),
            cpu_pct,
            mem_used_mb,
            mem_limit_mb,
        };
        assert_eq!(
            parse_docker_stats(&text),
            [
                stat("demo", 1.23, 1, 7_782),
                stat("kib", 0.0, 0, 2_048),
                // GB is 10^9 bytes, GiB is 2^30: 3 GB = 2861 MiB, 4 GB = 3814 MiB
                stat("big", 250.5, 2_861, 3_814),
                stat("bytes", 0.5, 0, 0),
                stat("decimal", 2.0, 4, 1_907),
                stat("huge", 0.1, 9, 1_572_864),
            ]
        );
    }
}
