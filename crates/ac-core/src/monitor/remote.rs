//! Remote hosts, read through one long-lived `sh` loop per host (S-VM-7; PROTOCOLS "Remote hosts" answers 4 and 9).
//!
//! RED STATE: signatures only, every body is a wrong constant so the tests below fail on values.

use std::ffi::OsString;

use super::local::CpuTimes;
use super::{DiskUsage, Sample};

/// The constant probe loop. Argument `$1` is the interval in seconds.
pub const PROBE_SCRIPT: &str = "";

/// `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`, written by hand.
#[allow(dead_code)]
pub(crate) fn valid_target(_s: &str) -> bool {
    false
}

/// `wsl.exe` arguments of the probe process of one distro.
#[allow(dead_code)]
pub(crate) fn probe_argv_wsl(_distro: &str, _interval_s: u32) -> Option<Vec<OsString>> {
    None
}

/// `docker` arguments of the probe process of one container.
#[allow(dead_code)]
pub(crate) fn probe_argv_docker(_name: &str, _interval_s: u32) -> Option<Vec<OsString>> {
    None
}

/// `/proc/stat`, every counter mapped to the `GetSystemTimes` shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuStat {
    pub total: CpuTimes,
    pub cores: Vec<CpuTimes>,
}

/// `/proc/meminfo` in whole MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemInfo {
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub swap_used_mb: u64,
    pub swap_total_mb: u64,
}

/// Bytes received and sent, summed over every interface but `lo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub fn parse_proc_stat(_text: &str) -> Option<CpuStat> {
    None
}

pub fn parse_meminfo(_text: &str) -> Option<MemInfo> {
    None
}

pub fn parse_df(_text: &str) -> Vec<DiskUsage> {
    Vec::new()
}

pub fn parse_net_dev(_text: &str) -> Option<NetCounters> {
    None
}

pub fn parse_uptime(_text: &str) -> Option<u64> {
    None
}

pub fn parse_ss(_text: &str) -> Vec<(String, u16)> {
    Vec::new()
}

/// One block of the probe loop, parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeBlock {
    pub epoch_s: u64,
    pub cpu: Option<CpuStat>,
    pub mem: Option<MemInfo>,
    pub net: Option<NetCounters>,
    pub uptime_s: Option<u64>,
    pub disks: Vec<DiskUsage>,
    pub listeners: Vec<(String, u16)>,
}

/// What two blocks say about a host.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteReading {
    pub sample: Option<Sample>,
    pub per_core: Vec<f32>,
    pub disks: Vec<DiskUsage>,
    pub net_rx_bps: Option<u64>,
    pub net_tx_bps: Option<u64>,
    pub uptime_s: Option<u64>,
}

pub fn parse_block(_text: &str) -> Option<ProbeBlock> {
    None
}

pub fn reading(_prev: &ProbeBlock, _now: &ProbeBlock) -> RemoteReading {
    RemoteReading {
        sample: None,
        per_core: Vec::new(),
        disks: Vec::new(),
        net_rx_bps: None,
        net_tx_bps: None,
        uptime_s: None,
    }
}

/// `(name, VERSION digit)` of every distro of `wsl.exe -l -v`.
pub fn parse_wsl_lv(_bytes: &[u8]) -> Vec<(String, Option<u8>)> {
    Vec::new()
}

/// Running to Stopped only after three reads in a row without the distro.
#[derive(Debug, Clone, Default)]
pub struct Debounce {
    running: bool,
}

impl Debounce {
    pub fn feed(&mut self, _running_now: bool) -> bool {
        self.running
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub fn is_running(_running_now: &[String], _distro: &str) -> bool {
    false
}

pub fn may_probe(_distro: &str, _running_now: &[String]) -> bool {
    false
}

/// One row of `docker stats --no-stream --format "{{json .}}"`.
#[derive(Debug, Clone, PartialEq)]
pub struct DockerStat {
    pub name: String,
    pub cpu_pct: f32,
    pub mem_used_mb: u64,
    pub mem_limit_mb: u64,
}

pub fn parse_docker_stats(_text: &str) -> Vec<DockerStat> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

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

        let second = parse_block(&second_block(&text)).unwrap();
        let r = reading(&first, &second);
        let sample = r.sample.clone().expect("a sample");
        assert_eq!(sample.at_ms, 1_795_091_213_000);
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

        // no second passed: no rate, but the sample stands
        let same_second = with_line(&second_block(&text), "@@begin", "@@begin 1795091203");
        let r = reading(&first, &parse_block(&same_second).unwrap());
        assert_eq!((r.net_rx_bps, r.net_tx_bps), (None, None));
        assert!(r.sample.is_some());
        // a counter that went back (an interface was removed, the VM restarted): no rate for that direction only
        let reset = with_line(
            &second_block(&text),
            "  eth0:",
            "  eth0:     100     517    0    0    0     0          0        27   105626     531    0    0    0     0       0          0",
        );
        let r = reading(&first, &parse_block(&reset).unwrap());
        assert_eq!((r.net_rx_bps, r.net_tx_bps), (None, Some(500)));
        // CPU counters that did not move: no percentage (keep the older block), the cores are still answered
        let frozen = with_line(&text, "@@begin", "@@begin 1795091213");
        let r = reading(&first, &parse_block(&frozen).unwrap());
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
    #[test]
    fn probe_script_reads_only_proc_df_ss() {
        let script = PROBE_SCRIPT;
        assert!(
            !script.is_empty() && script.len() < 1_024,
            "{} bytes",
            script.len()
        );
        assert!(!script.contains('\r'), "CRLF would break `sh`");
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
