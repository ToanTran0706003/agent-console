//! S-OPS-11: dev servers. The listening TCP ports of a host, each matched to the session that owns it. This computer
//! reads `netstat.exe -ano` and matches the pid against the processes of each session's job (S-VM-4); a WSL or SSH host
//! reads `ss -ltnHp` through the host gate and matches the pid against the session tree of the host's last watchdog
//! scan (S-UB-10). Reading never opens or forwards a port: "Mở" is a separate click (S-VM-12).
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::monitor::ListeningPort;
use crate::proc::JobUsage;

/// A listing is read again once it is this old (S-OPS-11).
pub const PERIOD: Duration = Duration::from_secs(20);
const NETSTAT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DevServer {
    pub host_id: String,
    pub port: u16,
    pub address: String,
    pub pid: Option<u32>,
    pub program: Option<String>,
    pub session_id: Option<String>,
}

/// An address as a listing prints it, brackets and `%scope` gone. Anything that is not hex digits, `:`, `.` or `*` (at
/// most 45 characters, the longest IPv6 text) is not an address.
fn split_local(local: &str) -> Option<(String, u16)> {
    let (address, port) = local.rsplit_once(':')?;
    let address = address.trim_start_matches('[').trim_end_matches(']');
    let address = address.split_once('%').map_or(address, |(a, _)| a);
    let plain = (1..=45).contains(&address.len())
        && address
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'*'));
    let port: u16 = port.parse().ok()?;
    (plain && port != 0).then(|| (address.to_owned(), port))
}

/// The listening TCP rows of `netstat.exe -ano`, IPv4 and IPv6, one per port (the first address seen). The state column
/// is translated on some Windows languages, so a listener is recognised by its shape instead: a `TCP` row whose foreign
/// address has port 0. Rows of other states (a connection has a foreign port), UDP rows and the headers are dropped.
pub fn parse_netstat_ano(stdout: &str) -> Vec<(ListeningPort, u32)> {
    let mut by_port = BTreeMap::new();
    for line in stdout.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let [proto, local, foreign, _state, pid] = cols[..] else {
            continue;
        };
        if !proto.eq_ignore_ascii_case("tcp") || !foreign.ends_with(":0") {
            continue;
        }
        let (Some((address, port)), Ok(pid)) = (split_local(local), pid.parse::<u32>()) else {
            continue;
        };
        by_port.entry(port).or_insert((address, pid));
    }
    by_port
        .into_iter()
        .map(|(port, (address, pid))| {
            (
                ListeningPort {
                    port,
                    address,
                    process: None,
                },
                pid,
            )
        })
        .collect()
}

/// `ss -ltnHp`: like `ss -ltnH`, plus the `users:(("name",pid=N,fd=M))` field when the socket is the user's own (`ss`
/// shows other users' sockets without it). One row per port. The pid is the line's last `pid=`: `ss` prints a process
/// name as it is and before its own pid, so a process named `a",pid=1,` cannot pass a pid of its choosing (with
/// several processes on one socket, the last one's).
pub fn parse_ss_ltnp(stdout: &str) -> Vec<(ListeningPort, Option<u32>, Option<String>)> {
    let mut by_port = BTreeMap::new();
    for line in stdout.lines() {
        let Some((address, port)) = line.split_whitespace().nth(3).and_then(split_local) else {
            continue;
        };
        let users = line.split_once("users:((\"").map(|(_, rest)| rest);
        let program = users
            .and_then(|u| u.split_once('"'))
            .map(|(name, _)| name.to_owned())
            .filter(|name| !name.is_empty());
        let pid = users
            .and_then(|u| u.rsplit_once(",pid="))
            .and_then(|(_, rest)| rest.split(',').next()?.parse().ok());
        by_port.entry(port).or_insert((address, pid, program));
    }
    by_port
        .into_iter()
        .map(|(port, (address, pid, program))| {
            (
                ListeningPort {
                    port,
                    address,
                    process: program.clone(),
                },
                pid,
                program,
            )
        })
        .collect()
}

/// The dev servers of a WSL or SSH host from its `ss -ltnHp`. A socket's session comes only from `tree`, the session
/// tree of the host's last watchdog scan ([`crate::hosts::watchdog::session_tree`]): a pid in it is that session's, a
/// pid outside it belongs to no session of the app ("ngoài app"). Without a tree nothing is known, so no pid is given
/// either. The system's resolvers are no dev servers.
pub fn remote_rows(host_id: &str, stdout: &str, tree: Option<&[(u32, String)]>) -> Vec<DevServer> {
    parse_ss_ltnp(stdout)
        .into_iter()
        .filter(|(port, ..)| !crate::hosts::ports::is_resolver(&port.address, port.port))
        .map(|(port, pid, program)| {
            let pid = pid.filter(|_| tree.is_some());
            DevServer {
                host_id: host_id.into(),
                port: port.port,
                address: port.address,
                pid,
                program,
                session_id: tree
                    .zip(pid)
                    .and_then(|(tree, pid)| tree.iter().find(|(p, _)| *p == pid))
                    .map(|(_, id)| id.clone()),
            }
        })
        .collect()
}

pub fn match_owner(pid: Option<u32>, owners: &HashMap<u32, String>) -> Option<String> {
    owners.get(&pid?).cloned()
}

/// Session id by pid, from the job readings of the terminals and agents (`<session>`, `<session>:shell`). Other keys
/// (an ephemeral terminal) own nothing.
pub(crate) fn owners(raw: &[(String, JobUsage)]) -> HashMap<u32, String> {
    let mut owners = HashMap::new();
    for (key, usage) in raw {
        let id = key.strip_suffix(":shell").unwrap_or(key);
        if id.contains(':') {
            continue;
        }
        for pid in &usage.pids {
            owners.insert(*pid, id.to_owned());
        }
    }
    owners
}

/// The last listing of each host and when it was read.
#[derive(Default)]
pub struct DevServerCache(Mutex<HashMap<String, (Instant, Vec<DevServer>)>>);

impl DevServerCache {
    /// The listing of `host_id`: the last one while it is younger than [`PERIOD`]; else, while the host is `active`
    /// (watched, or it runs a session of the app), a new one from `read`; else nothing, and nothing is read.
    pub fn get(
        &self,
        host_id: &str,
        now: Instant,
        active: bool,
        read: impl FnOnce() -> crate::Result<Vec<DevServer>>,
    ) -> crate::Result<Vec<DevServer>> {
        if let Some((at, rows)) = self.lock().get(host_id) {
            if now.saturating_duration_since(*at) < PERIOD {
                return Ok(rows.clone());
            }
        }
        if !active {
            self.lock().remove(host_id);
            return Ok(Vec::new());
        }
        let rows = read()?;
        self.lock().insert(host_id.into(), (now, rows.clone()));
        Ok(rows)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Vec<DevServer>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl crate::Core {
    /// S-OPS-11: the dev servers of `host_id` ("local" or a WSL/SSH host), at most [`PERIOD`] old. A host that is not
    /// watched and runs no session of the app is not read.
    ///
    /// ponytail: read when asked (the UI asks every 20 s while a card or the host panel shows), not by a timer of its
    /// own; a background reader if something must react to a port while nothing is on screen.
    pub fn dev_servers(&self, host_id: &str) -> crate::Result<Vec<DevServer>> {
        let mut raw = self.pty.usage_all();
        raw.extend(self.chat.usage_all().0);
        // A session runs when its terminal or agent has a job here; a remote session's job (its ssh) counts for its host.
        let live: Vec<&str> = raw
            .iter()
            .map(|(key, _)| key.strip_suffix(":shell").unwrap_or(key))
            .collect();
        let running = self
            .sessions
            .list()?
            .iter()
            .any(|s| s.host_id == host_id && live.contains(&s.id.as_str()));
        if host_id != "local" {
            let host = self.hosts.get(host_id)?;
            // Docker containers keep S-VM-12 only (S-OPS-11).
            if !matches!(
                host.kind,
                crate::model::HostKind::Wsl | crate::model::HostKind::Ssh
            ) {
                return Err(crate::CoreError::Invalid(format!(
                    "dev servers are listed for this computer, WSL and SSH hosts only: {host_id}"
                )));
            }
        }
        let active = running || self.monitor()?.watched().iter().any(|w| w == host_id);
        self.ops()
            .dev_servers
            .get(host_id, Instant::now(), active, || {
                if host_id == "local" {
                    let out = self.ops().runner.local(
                        Path::new("netstat.exe"),
                        &[OsString::from("-ano")],
                        NETSTAT_TIMEOUT,
                    )?;
                    let owners = owners(&raw);
                    Ok(parse_netstat_ano(&out.stdout)
                        .into_iter()
                        .map(|(port, pid)| DevServer {
                            host_id: "local".into(),
                            port: port.port,
                            address: port.address,
                            pid: Some(pid),
                            program: None,
                            session_id: match_owner(Some(pid), &owners),
                        })
                        .collect())
                } else {
                    let host = self.hosts.get(host_id)?;
                    crate::hosts::ports::require_enabled(&host)?;
                    // `-p` gives the pid of the SSH user's own sockets; the session comes from the watchdog's tree only.
                    let (program, args) =
                        crate::hosts::exec::host_argv(&host, None, "ss", &["-ltnHp"])?;
                    let out = crate::hosts::ports::run_listing_with(
                        crate::hosts::gate::HostGate::global(),
                        &host,
                        &program,
                        &args,
                        crate::monitor::remote::read_wsl_running,
                    )
                    .filter(|out| out.success)
                    .ok_or_else(|| {
                        crate::CoreError::Process("the host could not list its ports".into())
                    })?;
                    let tree =
                        crate::hosts::watchdog::session_tree(&self.db, host_id, Instant::now());
                    Ok(remote_rows(host_id, &out.stdout, tree.as_deref()))
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn fixture() -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/protocol/ops/netstat-ano.txt"),
        )
        .unwrap()
    }

    // S-OPS-11
    #[test]
    fn parse_netstat_ano_fixture() {
        let rows = parse_netstat_ano(&fixture());
        let port = |n: u16| rows.iter().find(|(p, _)| p.port == n).cloned();
        // IPv4 wildcard, loopback, and the IPv6 rows of the same port fold into one.
        assert_eq!(port(135).unwrap().0.address, "0.0.0.0");
        assert_eq!(port(135).unwrap().1, 1996);
        assert_eq!(port(6768).unwrap().0.address, "127.0.0.1");
        // IPv6 only.
        assert_eq!(
            port(42050).unwrap(),
            (
                ListeningPort {
                    port: 42050,
                    address: "::1".into(),
                    process: None
                },
                9048
            )
        );
        // Connections, TIME_WAIT and UDP rows are not listeners.
        for gone in [50123, 50124, 50125, 5353] {
            assert!(port(gone).is_none(), "{gone}");
        }
        let ports: Vec<u16> = rows.iter().map(|(p, _)| p.port).collect();
        let mut sorted = ports.clone();
        sorted.dedup();
        assert_eq!(ports, sorted);
        // A translated state word does not matter.
        let german = "  TCP    0.0.0.0:3000           0.0.0.0:0              ABHÖREN         77\n";
        assert_eq!(parse_netstat_ano(german)[0].1, 77);
    }

    // S-OPS-11
    #[test]
    fn parse_ss_ltnp_users_field() {
        let out = "LISTEN 0 511 0.0.0.0:3000 0.0.0.0:* users:((\"node\",pid=4321,fd=20))\n\
                   LISTEN 0 4096 [::]:5173 [::]:* users:((\"node\",pid=99,fd=3),(\"node\",pid=98,fd=3))\n\
                   LISTEN 0 128 127.0.0.1:5432 0.0.0.0:*\n\
                   LISTEN 0 128 [::1]:x [::]:*\n";
        let rows = parse_ss_ltnp(out);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].0.port, 3000);
        assert_eq!(
            (rows[0].1, rows[0].2.as_deref()),
            (Some(4321), Some("node"))
        );
        assert_eq!((rows[1].0.address.as_str(), rows[1].1), ("::", Some(98)));
        assert_eq!((rows[2].1, rows[2].2.clone()), (None, None));
    }

    // S-OPS-11
    #[test]
    fn foreign_socket_has_no_owner() {
        let owners = HashMap::from([(10, "s1".to_string())]);
        assert_eq!(match_owner(Some(11), &owners), None);
        assert_eq!(match_owner(None, &owners), None);
        assert_eq!(match_owner(Some(10), &owners).as_deref(), Some("s1"));
    }

    // S-OPS-11
    #[test]
    fn local_owner_by_session_job() {
        let job = |pids: &[u32]| JobUsage {
            pids: pids.to_vec(),
            ..JobUsage::default()
        };
        let raw = vec![
            ("s1".to_string(), job(&[100, 101])),
            ("s2:shell".to_string(), job(&[200])),
            ("ephemeral:abc".to_string(), job(&[300])),
        ];
        let owners = owners(&raw);
        assert_eq!(match_owner(Some(101), &owners).as_deref(), Some("s1"));
        assert_eq!(match_owner(Some(200), &owners).as_deref(), Some("s2"));
        assert_eq!(match_owner(Some(300), &owners), None);
    }

    // S-OPS-11
    #[test]
    fn read_only_while_watched_or_running() {
        let cache = DevServerCache::default();
        let reads = Cell::new(0);
        let read = || {
            reads.set(reads.get() + 1);
            Ok(vec![DevServer {
                host_id: "local".into(),
                port: 3000,
                address: "::".into(),
                pid: Some(1),
                program: None,
                session_id: None,
            }])
        };
        let t0 = Instant::now();
        assert!(cache.get("local", t0, false, read).unwrap().is_empty());
        assert_eq!(reads.get(), 0);
        assert_eq!(cache.get("local", t0, true, read).unwrap().len(), 1);
        // Within the period the last listing is shown, even if nothing is watched any more.
        assert_eq!(
            cache
                .get("local", t0 + PERIOD / 2, false, read)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(reads.get(), 1);
        // Past it: read again only while active.
        assert_eq!(
            cache.get("local", t0 + PERIOD, true, read).unwrap().len(),
            1
        );
        assert_eq!(reads.get(), 2);
        assert!(cache
            .get("local", t0 + PERIOD * 2, false, read)
            .unwrap()
            .is_empty());
        assert_eq!(reads.get(), 2);
    }

    // S-OPS-11
    #[test]
    fn read_never_forwards() {
        // The reading code names no forward: listing a port never opens one (S-VM-12 "Mở" is its own click).
        let code = include_str!("devservers.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for opener in [
            "port_forward",
            ".forwards",
            "Forwards",
            "ssh_forward_argv",
            ".open(",
        ] {
            assert!(!code.contains(opener), "{opener}");
        }
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        // Nothing runs and nothing is watched: this computer is not read.
        assert!(core.dev_servers("local").unwrap().is_empty());
        #[cfg(windows)]
        {
            core.monitor_watch("local").unwrap();
            let rows = core.dev_servers("local").unwrap();
            assert!(!rows.is_empty(), "Windows always listens on some TCP port");
            assert!(rows
                .iter()
                .all(|r| r.session_id.is_none() && r.host_id == "local"));
        }
    }
    // S-OPS-11
    #[test]
    fn owner_by_session_tree_only() {
        let ss = "LISTEN 0 511 0.0.0.0:3000 0.0.0.0:* users:((\"node\",pid=4321,fd=20))\n\
                  LISTEN 0 4096 [::]:5173 [::]:* users:((\"node\",pid=99,fd=3))\n\
                  LISTEN 0 128 127.0.0.1:5432 0.0.0.0:*\n\
                  LISTEN 0 4096 127.0.0.53%lo:53 0.0.0.0:*\n\
                  LISTEN 0 511 0.0.0.0:8080 0.0.0.0:* users:((\"a\",pid=4321,\",pid=777,fd=3))\n";
        // The last watchdog scan's session tree: 4321 runs under the tmux server of s1.
        let tree = [(4321, "s1".to_string()), (4400, "s2".to_string())];
        let rows = remote_rows("ssh:box", ss, Some(&tree));
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.port, r.pid, r.program.as_deref(), r.session_id.as_deref()))
            .collect();
        // In the tree: its session. Outside it: no session ("ngoài app"). No pid (another user's socket): unknown.
        // The system resolver is no dev server.
        assert_eq!(
            seen,
            [
                (3000, Some(4321), Some("node"), Some("s1")),
                (5173, Some(99), Some("node"), None),
                (5432, None, None, None),
                // ss prints a process name as it is: one named `a",pid=4321,` cannot borrow a pid of the tree.
                (8080, Some(777), Some("a"), None),
            ]
        );
        assert!(rows.iter().all(|r| r.host_id == "ssh:box"));
    }

    // S-OPS-11
    #[test]
    fn stale_scan_gives_no_owner() {
        use crate::hosts::watchdog::{session_tree, History, WatchdogReport, SCAN_PERIOD};
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let now = Instant::now();
        let put = |age: Duration, ok: bool| {
            let mut history = History::default();
            history.scanned = Some(now.checked_sub(age).unwrap());
            let report = WatchdogReport {
                host_id: "ssh:box".into(),
                ok,
                procs: vec![],
                owner: vec![(4321, "s1".into())],
                findings: vec![],
                skipped: 0,
            };
            core.db
                .2
                .lock()
                .unwrap()
                .insert("ssh:box".into(), (history, report));
        };
        let tree = || session_tree(&core.db, "ssh:box", now);
        assert_eq!(tree(), None, "no scan yet");
        put(Duration::from_secs(5), true);
        assert_eq!(tree(), Some(vec![(4321, "s1".to_string())]));
        put(SCAN_PERIOD * 3, true);
        assert_eq!(tree(), None, "a scan three periods old");
        put(Duration::ZERO, false);
        assert_eq!(tree(), None, "a failed scan");
        // Without a tree no socket has an owner, and none reads "ngoài app": no pid is shown.
        let ss = "LISTEN 0 511 0.0.0.0:3000 0.0.0.0:* users:((\"node\",pid=4321,fd=20))\n";
        let rows = remote_rows("ssh:box", ss, None);
        assert_eq!(
            rows.iter()
                .map(|r| (r.port, r.pid, r.session_id.as_deref()))
                .collect::<Vec<_>>(),
            [(3000, None, None)]
        );
    }
}
