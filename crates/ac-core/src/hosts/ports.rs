//! Listening ports and port forward (S-VM-12; PROTOCOLS "Remote hosts" answers 4 and 5 and "Consequences for M11 tasks",
//! T19): which TCP ports a host listens on, and how "Mở" reaches one at `http://localhost:<port>`.
//!
//! - WSL and SSH hosts list `ss -ltnH` ([`parse_ss_ltn`]), run through [`host_argv`], the only builder of a remote command.
//!   A Docker container lists its PUBLISHED ports, `docker port NAME` ([`parse_docker_port`]).
//! - WSL: the port itself, directly. PROVED for a listener on 127.0.0.1 with the default configuration (PROTOCOLS answer 5:
//!   `http://localhost:<port>/` answered in 5.5 ms through `wslrelay`); no process is started.
//! - Docker: the port itself, when the container publishes it. NOT PROVED: no Docker on the machine of the spike.
//! - SSH: a free port on 127.0.0.1 that an `ssh -L` process carries to the remote port ([`Forwards`]). NOT PROVED: no
//!   `ssh -L` was run. The process sits in a [`JobGuard`], so it ends when the forward is stopped, when [`Forwards`] is
//!   dropped and when the app ends: Windows closes the job with the last process that holds it, even if no destructor runs
//!   (`forward_dies_with_the_app` kills a process that holds a forward, with a local `ping` in place of ssh). A process
//!   that cannot be put in a job is not kept: it could outlive the app. Nothing is made again at the next start: the
//!   forwards live in memory only.
//! - A host that is switched off is not asked anything, not even for its ports ([`require_enabled`]), and switching it
//!   off ends its forwards ([`Forwards::stop_host`], called by `HostService::update`).
//!
//! What a host prints is data: a listing keeps only what has the shape of a port and an address, and a command that fails
//! or does not answer in time is an error, never a listing.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::exec::{docker_port_argv, host_argv, ssh_forward_argv};
use super::HostService;
use crate::model::{Host, HostKind};
use crate::monitor::{remote, ListeningPort};
use crate::proc::{self, Captured, JobGuard};
use crate::{CoreError, Result};

/// How long `ss` or `docker port` may take: a cold start of a stopped WSL distro is 2.2 s (PROTOCOLS answer 1) and ssh's own
/// `ConnectTimeout` is 8 s.
const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// How long a new forward is watched before it counts as started: an ssh that cannot forward ends within this time (the port
/// is taken: `ExitOnForwardFailure`; no key, an unknown alias: exit code 255, PROTOCOLS "ssh-failures": 0.04 to 1.3 s).
///
/// ponytail: an ssh that is still connecting after this time (a host that does not answer: `ConnectTimeout=8`) counts as
/// started, so its port may refuse connections for a few seconds and then never work. `open` notices the dead process at the
/// next ask and starts a new one. Wait for the local port to accept connections instead if that proves too rough (a probe
/// connection would reach the remote service, which is why it is not done).
const SETTLE: Duration = Duration::from_millis(1500);

/// How often a new forward is looked at while it settles.
const POLL: Duration = Duration::from_millis(50);

/// How the argv of a forward is made: [`ssh_forward_argv`], or a harmless local process in a test.
type Argv = fn(&Host, u16, u16) -> Result<(PathBuf, Vec<OsString>)>;

/// The system's own port 53 listeners (`127.0.0.54`, `127.0.0.53%lo` and the WSL DNS address: every WSL distro has the
/// three, PROTOCOLS answer 4) are no port to open: port 53 on an address that is neither a wildcard nor the plain loopback.
/// A DNS server of the user's own on `0.0.0.0`, `::`, `*`, `127.0.0.1` or `::1` is listed like any other listener.
///
/// ponytail: a user's DNS server bound to one specific address (not a wildcard, not 127.0.0.1) is hidden too.
pub(crate) fn is_resolver(address: &str, port: u16) -> bool {
    port == 53 && !matches!(address, "0.0.0.0" | "::" | "*" | "127.0.0.1" | "::1")
}

/// An address as `ss -n` and `docker port` print it, brackets and scope already gone: hex digits, `:`, `.` and the `*` of a
/// wildcard, at most 45 characters (the longest IPv6 text). Anything else is not an address a host would print.
fn plain_address(address: &str) -> bool {
    (1..=45).contains(&address.len())
        && address
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'*'))
}

/// One row per port, sorted by port number, with the first address seen for it (a listener on both IPv4 and IPv6 is one
/// port to open). Port 0 and an address that is no address are dropped.
fn listeners(found: impl IntoIterator<Item = (String, u16)>) -> Vec<ListeningPort> {
    let mut by_port = BTreeMap::new();
    for (address, port) in found {
        if port != 0 && plain_address(&address) {
            by_port.entry(port).or_insert(address);
        }
    }
    by_port
        .into_iter()
        .map(|(port, address)| ListeningPort {
            port,
            address,
            process: None,
        })
        .collect()
}

/// The listeners of `ss -ltnH`, or of `ss -ltn` (its header line is skipped): one row per port, sorted by port. The local
/// address is read by [`remote::parse_ss`]: split at the last `:`, brackets and `%scope` dropped, so `0.0.0.0:p`, `[::]:p`,
/// `[::1]:p`, `*:p` and `127.0.0.53%lo:p` all read. The system's own resolvers are left out ([`is_resolver`]); a listener on
/// IPv4 and IPv6 is one row, with its first address.
///
/// ponytail: `process` is always `None`. `ss -p` names the program only for the sockets of the user who runs it (all of them,
/// for root), so a listener of another user would show nothing, and the column is one more thing to parse. Ask `ss -ltnHp`
/// and read its `users:((...))` column if the panel needs the program name.
pub fn parse_ss_ltn(stdout: &str) -> Vec<ListeningPort> {
    listeners(
        remote::parse_ss(stdout)
            .into_iter()
            .filter(|(address, port)| !is_resolver(address, *port)),
    )
}

/// The published TCP ports of `docker port NAME`: lines like `80/tcp -> 0.0.0.0:8080` (and `80/tcp -> [::]:8080`; older
/// Docker wrote `:::8080`). The port is the HOST side, what "Mở" opens. UDP lines and everything that is no mapping are
/// skipped. Sorted by port, one row per port.
///
/// NOT PROVED against a real Docker (none on the machine of the spike, PROTOCOLS answer 6): written from the documentation.
pub fn parse_docker_port(stdout: &str) -> Vec<ListeningPort> {
    listeners(stdout.lines().filter_map(|line| {
        let (container, host) = line.split_once(" -> ")?;
        if !container.trim_end().ends_with("/tcp") {
            return None;
        }
        let (address, port) = host.trim().rsplit_once(':')?;
        let address = address.trim_start_matches('[').trim_end_matches(']');
        Some((address.to_owned(), port.parse().ok()?))
    }))
}

/// Starts `program args` and waits for it for at most [`LIST_TIMEOUT`]; `None` when it does not start or does not end in time
/// (it is then ended, with what it started).
fn run_listing(host: &Host, program: &Path, args: &[OsString]) -> Option<Captured> {
    run_listing_with(
        super::gate::HostGate::global(),
        host,
        program,
        args,
        crate::monitor::remote::read_wsl_running,
    )
}

/// [`run_listing`] on `gate`, with the reader of the running distros passed in: the host is asked only if the distro is
/// running at the moment the gate lets the command start, and the reader is not asked before that.
pub(crate) fn run_listing_with(
    gate: &super::gate::HostGate,
    host: &Host,
    program: &Path,
    args: &[OsString],
    read_running: impl FnOnce() -> Option<Vec<String>>,
) -> Option<Captured> {
    let mut command = proc::cmd(program);
    command.args(args);
    gate.run_if(
        &host.id,
        super::gate::Priority::User,
        None,
        || crate::recovery::wsl_ready(host, read_running),
        command,
        LIST_TIMEOUT,
    )
    .ok()
    .flatten()
}

/// A host that the user switched off is not asked anything, not even for its ports: nothing is started for it (the monitor
/// does not probe it either). Its forwards end when it is switched off, see [`Forwards::stop_host`]. `pub(crate)`: VS Code
/// Remote (M11-T20) is not opened for such a host either.
pub(crate) fn require_enabled(host: &Host) -> Result<()> {
    if host.enabled {
        Ok(())
    } else {
        Err(CoreError::Invalid("the host is switched off".into()))
    }
}

/// The TCP ports `host` listens on (S-VM-12): `ss -ltnH` for a WSL or SSH host, the published ports for a Docker container.
/// Blocking, for up to [`LIST_TIMEOUT`]: call it off the UI thread. It starts a process, and `wsl.exe -d` BOOTS a stopped
/// distro, so ask for a running host only. This computer is an error; so is a host that is switched off, a row that
/// [`host_argv`] or [`docker_port_argv`] refuses (no process is started), a command that fails and one that does not answer
/// in time.
pub fn host_ports(host: &Host) -> Result<Vec<ListeningPort>> {
    host_ports_with(host, |program, args| run_listing(host, program, args))
}

/// [`host_ports`] with the way to run the command passed in, so that the tests need no process.
fn host_ports_with(
    host: &Host,
    run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
) -> Result<Vec<ListeningPort>> {
    require_enabled(host)?;
    let ((program, args), parse): (_, fn(&str) -> Vec<ListeningPort>) =
        if host.kind == HostKind::Docker {
            (docker_port_argv(host)?, parse_docker_port)
        } else {
            // ponytail: no fallback to `netstat` for a host without `ss`; the command fails and so does the listing.
            (host_argv(host, None, "ss", &["-ltnH"])?, parse_ss_ltn)
        };
    let Some(out) = run(&program, &args) else {
        return Err(CoreError::Process(
            "the host did not list its ports in time".into(),
        ));
    };
    if !out.success {
        return Err(CoreError::Process(
            "the host could not list its ports".into(),
        ));
    }
    Ok(parse(&out.stdout))
}

/// A port on 127.0.0.1 that nothing holds now: bind port 0 and let go.
///
/// ponytail: another process can take it before ssh does. ssh then ends (`ExitOnForwardFailure=yes`), the forward says so, and
/// the next "Mở" picks another port.
fn free_loopback_port() -> Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

/// One running ssh forward: its local port and the process, in a job of its own. Dropping it ends ssh and whatever it
/// started.
struct Forward {
    local: u16,
    child: Child,
    job: JobGuard,
}

impl Forward {
    fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Is the process in a job that ends it with the app? Without one it could outlive the app (a crash runs no destructor),
    /// so a forward with no job is refused. Off Windows `JobGuard` makes no job, and nothing asks for one there.
    #[cfg(windows)]
    fn tied_to_app(&self) -> bool {
        self.job.is_assigned()
    }

    #[cfg(not(windows))]
    fn tied_to_app(&self) -> bool {
        true
    }
}

/// The error of a forward whose ssh was over at once: how it ended and nothing else. No program, no argument and no host
/// are in it (ssh says why on its stderr, which nobody reads).
fn ended_at_once(status: ExitStatus) -> CoreError {
    CoreError::Process(format!("the ssh forward ended at once ({status})"))
}

impl Drop for Forward {
    fn drop(&mut self) {
        // closing the job ends the process and what it started; without a job, `taskkill /T` does
        if self.job.close() {
            let _ = self.child.wait();
        } else {
            proc::kill_tree(&mut self.child);
        }
    }
}

/// The ssh processes that carry a port of an SSH host to this computer, one per (host id, remote port). One per app (the
/// [`HostService`] owns it); nothing is saved, so nothing is made again at the next start. Dropping it ends every forward.
pub struct Forwards {
    open: Mutex<HashMap<(String, u16), Forward>>,
    argv: Argv,
    settle: Duration,
}

impl Default for Forwards {
    fn default() -> Self {
        Forwards {
            open: Mutex::default(),
            argv: ssh_forward_argv,
            settle: SETTLE,
        }
    }
}

impl Forwards {
    /// The local port (on 127.0.0.1) that reaches `remote` on the SSH host `host`. The forward of that (host, port) that is
    /// already running is handed out again, not duplicated; one whose ssh has ended (a lost link, 30 s of silence) is
    /// replaced. Otherwise a free port is chosen and `ssh -L` is started in a job (one that gets no job is ended and refused:
    /// it could outlive the app); it must still run [`SETTLE`] later, or the answer is an error and nothing is stored.
    ///
    /// Blocking, for up to [`SETTLE`]: call it off the UI thread. One forward is started at a time (the lock is held while it
    /// settles), so two calls for the same port cannot make two processes.
    pub fn open(&self, host: &Host, remote: u16) -> Result<u16> {
        let key = (host.id.clone(), remote);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(forward) = open.get_mut(&key) {
            if forward.is_running() {
                return Ok(forward.local);
            }
            open.remove(&key);
        }
        let local = free_loopback_port()?;
        let (program, args) = (self.argv)(host, local, remote)?;
        // stdout and stderr go nowhere: nobody reads them, and a full pipe would stop ssh
        let child = proc::cmd(&program)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let job = JobGuard::new(&child);
        // from here `forward` ends the process when it is dropped, on every way out
        let mut forward = Forward { local, child, job };
        if !forward.tied_to_app() {
            // a process that is over already cannot be given a job: that is the news, not the job
            return Err(match forward.child.try_wait()? {
                Some(status) => ended_at_once(status),
                None => CoreError::Process("the ssh forward could not be tied to the app".into()),
            });
        }
        let until = Instant::now() + self.settle;
        loop {
            if let Some(status) = forward.child.try_wait()? {
                return Err(ended_at_once(status));
            }
            if Instant::now() >= until {
                break;
            }
            std::thread::sleep(POLL);
        }
        open.insert(key, forward);
        Ok(local)
    }

    /// Ends the forward of `remote` on `host_id` (ssh and what it started). A forward that is not there is fine.
    pub fn stop(&self, host_id: &str, remote: u16) {
        let forward = self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(host_id.to_owned(), remote));
        // ended here, with the lock already released
        drop(forward);
    }

    /// Ends every forward of the host `host_id`: the host was switched off. A host with none is fine.
    pub fn stop_host(&self, host_id: &str) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let keys: Vec<(String, u16)> = open
            .keys()
            .filter(|(id, _)| id == host_id)
            .cloned()
            .collect();
        let forwards: Vec<Forward> = keys.iter().filter_map(|key| open.remove(key)).collect();
        drop(open);
        // ended here, with the lock already released
        drop(forwards);
    }
}

impl HostService {
    /// The TCP ports of the host `id` ([`host_ports`]); `NotFound` when there is no such host, `Invalid` when it is switched
    /// off. Blocking, and `wsl.exe -d` boots a stopped distro: ask for a running host only.
    pub fn ports(&self, id: &str) -> Result<Vec<ListeningPort>> {
        host_ports(&self.get(id)?)
    }

    /// The port to open at `http://localhost:<port>` for port `port` of the host `id` (S-VM-12); `NotFound` when there is no
    /// such host, `Invalid` when it is switched off. Blocking (an SSH forward settles for up to 1.5 s, `docker port` may take
    /// longer): call it off the UI thread.
    pub fn port_forward(&self, id: &str, port: u16) -> Result<u16> {
        let host = self.get(id)?;
        self.forward(&host, port, |program, args| {
            run_listing(&host, program, args)
        })
    }

    /// Ends the forward of `port` on the host `id`. Nothing to end, or no such host, is fine.
    pub fn port_forward_stop(&self, id: &str, port: u16) -> Result<()> {
        self.forwards.stop(id, port);
        Ok(())
    }

    /// [`HostService::port_forward`] with the way to run `docker port` passed in. Port 0, a host that is switched off and this
    /// computer are refused before anything is started. Then, by kind:
    /// - WSL: `port` itself, and nothing is run;
    /// - Docker: `port` itself, when `docker port` lists it among the published ports, else an error;
    /// - SSH: the local port of [`Forwards::open`].
    ///
    /// ponytail: WSL "directly" holds for the default WSL configuration only; `networkingMode` and `localhostForwarding`
    /// (read by `monitor::info`) were not tried (PROTOCOLS answer 5). Look at them here if someone changes them.
    fn forward(
        &self,
        host: &Host,
        port: u16,
        run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
    ) -> Result<u16> {
        if port == 0 {
            return Err(CoreError::Invalid("a port is 1 to 65535".into()));
        }
        require_enabled(host)?;
        match host.kind {
            HostKind::Local => Err(CoreError::Invalid(
                "this computer is not a remote host".into(),
            )),
            HostKind::Wsl => Ok(port),
            HostKind::Docker => {
                let published = host_ports_with(host, run)?;
                if published.iter().any(|p| p.port == port) {
                    Ok(port)
                } else {
                    Err(CoreError::Invalid(
                        "the container does not publish that port".into(),
                    ))
                }
            }
            HostKind::Ssh => {
                // Keep the fresh lookup and registration atomic with host disable and removal.
                let operation = self.db.host_operation(&host.id);
                let _operation = operation
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let current = self.get(&host.id)?;
                require_enabled(&current)?;
                self.forwards.open(&current, port)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;
    #[cfg(windows)]
    use std::time::Instant;

    use super::*;
    use crate::db::Db;
    use crate::hosts::exec::rows::{docker, ssh, wsl};
    use crate::hosts::exec::{docker_port_argv, host_argv};
    use crate::model::{HostKind, HostPatch};

    /// A recorded file of `fixtures/protocol/remote/`.
    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn row(port: u16, address: &str) -> ListeningPort {
        ListeningPort {
            port,
            address: address.into(),
            process: None,
        }
    }

    fn answer(success: bool, stdout: &str) -> Captured {
        Captured {
            success,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    type Asked = RefCell<Vec<(PathBuf, Vec<OsString>)>>;

    /// A way to run a command that starts nothing: it notes what it was asked to run and answers `stdout`.
    fn says<'a>(
        asked: &'a Asked,
        success: bool,
        stdout: &'a str,
    ) -> impl FnOnce(&Path, &[OsString]) -> Option<Captured> + 'a {
        move |program, args| {
            asked
                .borrow_mut()
                .push((program.to_path_buf(), args.to_vec()));
            Some(answer(success, stdout))
        }
    }

    fn local_host() -> Host {
        Host {
            id: "local".into(),
            kind: HostKind::Local,
            name: "DESKTOP-DEMO".into(),
            distro: None,
            enabled: true,
            target: None,
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: None,
        }
    }

    fn service() -> HostService {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        svc
    }

    /// The patch that switches a host on or off and leaves the rest.
    fn switch(enabled: bool) -> HostPatch {
        HostPatch {
            enabled: Some(enabled),
            ..HostPatch::default()
        }
    }

    // S-VM-12
    // The recorded `ss` output of both distros, in every form: `-H` and with the header line, and the throwaway listeners
    // on IPv4 and IPv6, wildcard and loopback. The three listeners that every WSL distro has on port 53 are the system's
    // own resolver, not something to open: they are not listed.
    #[test]
    fn parse_ss_ltn() {
        // (distro, the lowest of the four throwaway ports: 0.0.0.0, [::], 127.0.0.1 and [::1] follow in this order)
        for (distro, first) in [("22.04", 45240), ("26.04", 48293)] {
            let ours = [
                row(first, "0.0.0.0"),
                row(first + 1, "::"),
                row(first + 2, "127.0.0.1"),
                row(first + 3, "::1"),
            ];
            let formats = fixture(&format!("wsl-ubuntu-{distro}/ss-listener-formats.txt"));
            // three runs, each after a `#####` line: `ss -ltnH`, `ss -ltn` (with its header) and ours only
            let runs: Vec<&str> = formats
                .split("#####")
                .filter(|run| !run.trim().is_empty())
                .collect();
            assert_eq!(runs.len(), 3, "{distro}");
            for run in runs {
                assert_eq!(super::parse_ss_ltn(run), ours, "{distro}: {run}");
            }
            // an idle distro: only the three resolver listeners, and none of them is listed
            for name in ["ss-ltnH.txt", "ss-ltn.txt"] {
                let text = fixture(&format!("wsl-ubuntu-{distro}/{name}"));
                assert!(super::parse_ss_ltn(&text).is_empty(), "{distro} {name}");
            }
        }

        // IPv4 and IPv6 of one port are one row, with the first address; the order is by number, not as text
        let text = "LISTEN 0 5 0.0.0.0:8080 0.0.0.0:*\nLISTEN 0 5 [::]:8080 [::]:*\n\
                    LISTEN 0 5 [::]:10000 [::]:*\nLISTEN 0 5 127.0.0.1:80 0.0.0.0:*\n";
        let rows = super::parse_ss_ltn(text);
        assert_eq!(
            rows,
            [row(80, "127.0.0.1"), row(8080, "0.0.0.0"), row(10000, "::")]
        );
        let text = "LISTEN 0 5 [::]:8080 [::]:*\nLISTEN 0 5 0.0.0.0:8080 0.0.0.0:*\n";
        assert_eq!(super::parse_ss_ltn(text), [row(8080, "::")]);
        // `ss -p` needs root: no row names a process
        assert!(rows.iter().all(|r| r.process.is_none()));

        // the forms of the address: a wildcard, a scope, a bracket
        let text = "LISTEN 0 128 *:3000 *:*\nLISTEN 0 5 [fe80::1%eth0]:8081 [::]:*\n\
                    LISTEN 0 5 [::ffff:127.0.0.1]:8082 [::]:*\n";
        assert_eq!(
            super::parse_ss_ltn(text),
            [
                row(3000, "*"),
                row(8081, "fe80::1"),
                row(8082, "::ffff:127.0.0.1")
            ]
        );

        // port 53: the resolvers of the system (a scoped, a second loopback and an interface address) are hidden; a DNS
        // server of the user's own, on a wildcard or on the plain loopback, is a listener like any other
        let text =
            "LISTEN 0 4096 127.0.0.53%lo:53 0.0.0.0:*\nLISTEN 0 4096 127.0.0.54:53 0.0.0.0:*\n\
                    LISTEN 0 1000 10.255.255.254:53 0.0.0.0:*\nLISTEN 0 5 [fd00::1]:53 [::]:*\n";
        assert!(super::parse_ss_ltn(text).is_empty());
        for own in ["0.0.0.0", "[::]", "*", "127.0.0.1", "[::1]"] {
            let text =
                format!("LISTEN 0 4096 127.0.0.53%lo:53 0.0.0.0:*\nLISTEN 0 5 {own}:53 *:*\n");
            let rows = super::parse_ss_ltn(&text);
            assert_eq!(rows.len(), 1, "{own}: {rows:?}");
            assert_eq!(rows[0].port, 53, "{own}");
        }
        // a resolver address on another port is a listener
        let text = "LISTEN 0 5 127.0.0.53:8053 0.0.0.0:*\n";
        assert_eq!(super::parse_ss_ltn(text), [row(8053, "127.0.0.53")]);

        // what a host prints is data: junk is dropped, never a panic
        let long = format!("LISTEN 0 5 {}:80 *:*\n", "f".repeat(200));
        for junk in [
            "State Recv-Q Send-Q Local Address:Port Peer Address:Port\n",
            "LISTEN 0\n",
            "LISTEN 0 5 1.2.3.4:99999 *:*\n",
            "LISTEN 0 5 evil.example:80 *:*\n",
            long.as_str(),
        ] {
            assert!(super::parse_ss_ltn(junk).is_empty(), "{junk:?}");
        }
    }

    // S-VM-12
    // NOT PROVED against a real Docker (none on this machine, PROTOCOLS "Remote hosts" answer 6): the text is the documented
    // output of `docker port NAME`, one line per published container port and address. The port is the HOST side, the one
    // "Mở" opens; only TCP is listed.
    #[test]
    fn docker_port() {
        let out = "80/tcp -> 0.0.0.0:8080\r\n80/tcp -> [::]:8080\r\n443/tcp -> 0.0.0.0:8443\r\n\
                   53/udp -> 0.0.0.0:5353\r\n5432/tcp -> 127.0.0.1:5432\r\n";
        assert_eq!(
            super::parse_docker_port(out),
            [
                row(5432, "127.0.0.1"),
                row(8080, "0.0.0.0"),
                row(8443, "0.0.0.0")
            ]
        );
        // older Docker wrote the IPv6 mapping as `:::port`
        assert_eq!(
            super::parse_docker_port("80/tcp -> :::8080\n"),
            [row(8080, "::")]
        );
        // nothing published, and what is not a mapping
        for none in [
            "",
            "\n",
            "Error: No such container: web.1\n",
            "80/tcp\n",
            "80/tcp -> \n",
            "80/tcp -> 0.0.0.0:http\n",
            "80/tcp -> 0.0.0.0:0\n",
            "80/tcp -> 0.0.0.0:99999\n",
            "80/udp -> 0.0.0.0:80\n",
            "80 -> 0.0.0.0:80\n",
            "80/tcp -> a\u{7}b:80\n",
        ] {
            assert!(super::parse_docker_port(none).is_empty(), "{none:?}");
        }
    }

    // S-VM-12
    // WSL and SSH ask `ss -ltnH` through `host_argv` (the only builder of a remote command); Docker asks `docker port`.
    // The command is run by `run`, which here starts nothing. A failed command, no answer in time, a refused row and this
    // computer are errors, and no error repeats what the host is called.
    #[test]
    fn host_ports_runs_ss_through_host_argv() {
        let out = "LISTEN 0 5 127.0.0.1:48295 0.0.0.0:*\nLISTEN 0 4096 127.0.0.54:53 0.0.0.0:*\n\
                   LISTEN 0 5 [::]:48294 [::]:*\n";
        for host in [wsl("Ubuntu-22.04"), ssh("build-box")] {
            let asked = Asked::default();
            let rows = host_ports_with(&host, says(&asked, true, out)).unwrap();
            assert_eq!(rows, [row(48294, "::"), row(48295, "127.0.0.1")]);
            let want = host_argv(&host, None, "ss", &["-ltnH"]).unwrap();
            assert_eq!(
                *asked.borrow(),
                std::slice::from_ref(&want),
                "{:?}",
                host.kind
            );
        }
        let host = docker("web.1");
        let asked = Asked::default();
        let rows = host_ports_with(&host, says(&asked, true, "80/tcp -> 0.0.0.0:8080\n")).unwrap();
        assert_eq!(rows, [row(8080, "0.0.0.0")]);
        assert_eq!(*asked.borrow(), [docker_port_argv(&host).unwrap()]);

        // a command that failed says nothing true, even when it printed a list
        for host in [wsl("Ubuntu"), ssh("build-box"), docker("web.1")] {
            let asked = Asked::default();
            let err = host_ports_with(&host, says(&asked, false, out)).unwrap_err();
            assert!(matches!(err, CoreError::Process(_)), "{err:?}");
            assert!(!err.to_string().contains("build-box"), "{err}");
            assert!(!err.to_string().contains("web.1"), "{err}");
            // no answer in time: the process was ended, and that is an error too
            let err = host_ports_with(&host, |_, _| None).unwrap_err();
            assert!(matches!(err, CoreError::Process(_)), "{err:?}");
            assert!(!err.to_string().contains("build-box"), "{err}");
        }

        // this computer has no remote ports; a row that `host_argv` refuses starts nothing
        let never = |_: &Path, _: &[OsString]| -> Option<Captured> { panic!("nothing runs") };
        assert!(matches!(
            host_ports_with(&local_host(), never),
            Err(CoreError::Invalid(_))
        ));
        let mut bad = ssh("box");
        bad.target = Some("-oProxyCommand=x".into());
        assert!(matches!(
            host_ports_with(&bad, never),
            Err(CoreError::Invalid(text)) if !text.contains("not implemented")
        ));
        let mut bad = docker("ctr");
        bad.target = Some("a@-b".into());
        assert!(matches!(
            host_ports_with(&bad, never),
            Err(CoreError::Invalid(text)) if !text.contains("not implemented")
        ));
    }

    // S-VM-12
    // Every kind of host has its own way to a port. WSL: the same number, directly (PROVED with the default configuration,
    // PROTOCOLS answer 5), and nothing is run. Docker: a published HOST port only, read from `docker port`. This computer
    // and port 0: refused, and nothing is run.
    #[test]
    fn port_forward_by_host_kind() {
        let svc = service();
        svc.detect_with(Some(b"Ubuntu\r\n".to_vec())).unwrap();
        // a distro that `detect` found starts switched off, and a host that is off is refused (`disabled_host_is_refused`)
        let wsl_host = svc.update("wsl:Ubuntu", switch(true)).unwrap();
        let docker_host = svc.add_docker("web.1").unwrap();
        let never = |_: &Path, _: &[OsString]| -> Option<Captured> { panic!("nothing runs") };

        for port in [1, 5173, 65535] {
            assert_eq!(svc.forward(&wsl_host, port, never).unwrap(), port);
        }
        for host in [&wsl_host, &docker_host, &svc.add_ssh("box").unwrap()] {
            let err = svc.forward(host, 0, never).unwrap_err();
            assert!(
                matches!(&err, CoreError::Invalid(text) if !text.contains("not implemented")),
                "{err:?}"
            );
        }
        assert!(
            svc.forwards.open.lock().unwrap().is_empty(),
            "nothing was started"
        );
        let err = svc.forward(&local_host(), 80, never).unwrap_err();
        assert!(
            matches!(&err, CoreError::Invalid(text) if !text.contains("not implemented")),
            "{err:?}"
        );

        let published = "80/tcp -> 0.0.0.0:8080\n80/tcp -> [::]:8080\n443/tcp -> 0.0.0.0:8443\n";
        let asked = Asked::default();
        assert_eq!(
            svc.forward(&docker_host, 8080, says(&asked, true, published))
                .unwrap(),
            8080
        );
        assert_eq!(
            svc.forward(&docker_host, 8443, says(&asked, true, published))
                .unwrap(),
            8443
        );
        // the container's own port 80 is not published as 80, and 9999 is not published at all
        for port in [80, 443, 9999] {
            let err = svc
                .forward(&docker_host, port, says(&asked, true, published))
                .unwrap_err();
            assert!(
                matches!(&err, CoreError::Invalid(text) if !text.contains("not implemented")),
                "{port}: {err:?}"
            );
        }
        let want = docker_port_argv(&docker_host).unwrap();
        assert_eq!(*asked.borrow(), vec![want; 5], "one `docker port` per ask");
        // a Docker that does not answer, or fails, publishes nothing
        let err = svc
            .forward(&docker_host, 8080, says(&asked, false, published))
            .unwrap_err();
        assert!(matches!(err, CoreError::Process(_)), "{err:?}");
        let err = svc.forward(&docker_host, 8080, |_, _| None).unwrap_err();
        assert!(matches!(err, CoreError::Process(_)), "{err:?}");
    }

    // S-VM-12
    // The host is looked up by id in the database: a host that is not there is an error, this computer has no ports, and
    // stopping a forward that is not there is fine.
    #[test]
    fn host_service_ports_looks_the_host_up() {
        let svc = service();
        for result in [
            svc.ports("ssh:nope").map(drop),
            svc.port_forward("ssh:nope", 80).map(drop),
        ] {
            assert!(matches!(result, Err(CoreError::NotFound(_))), "{result:?}");
        }
        assert!(matches!(svc.ports("local"), Err(CoreError::Invalid(_))));
        assert!(matches!(
            svc.port_forward("local", 80),
            Err(CoreError::Invalid(_))
        ));
        svc.port_forward_stop("ssh:nope", 80).unwrap();
        svc.port_forward_stop("local", 80).unwrap();
    }

    /// A harmless long-lived local process in place of `ssh.exe`: the same `Forwards` code starts it.
    #[cfg(windows)]
    fn ping(_: &Host, _local: u16, _remote: u16) -> Result<(PathBuf, Vec<OsString>)> {
        let args = ["-n", "60", "127.0.0.1"];
        Ok((PathBuf::from("ping.exe"), args.map(OsString::from).to_vec()))
    }

    /// A process that is gone at once, as an ssh that cannot connect (exit code 255).
    #[cfg(windows)]
    fn gone(_: &Host, _local: u16, _remote: u16) -> Result<(PathBuf, Vec<OsString>)> {
        let args = ["/d", "/c", "exit 255"];
        Ok((PathBuf::from("cmd.exe"), args.map(OsString::from).to_vec()))
    }

    #[cfg(windows)]
    fn forwards_of(argv: Argv, settle: Duration) -> Forwards {
        Forwards {
            argv,
            settle,
            ..Forwards::default()
        }
    }

    #[cfg(windows)]
    fn pid_of(forwards: &Forwards, host_id: &str, remote: u16) -> u32 {
        let open = forwards.open.lock().unwrap();
        open[&(host_id.to_owned(), remote)].child.id()
    }

    /// A handle on a process that outlives it: asking whether it still runs cannot be fooled by a reused process id.
    #[cfg(windows)]
    struct Alive(windows_sys::Win32::Foundation::HANDLE);

    #[cfg(windows)]
    impl Alive {
        fn of(pid: u32) -> Alive {
            use windows_sys::Win32::System::Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            };
            // SAFETY: plain call with a process id and no inheritance; the null result is checked below.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            assert!(!handle.is_null(), "process {pid} is not running");
            Alive(handle)
        }

        fn running(&self) -> bool {
            use windows_sys::Win32::System::Threading::GetExitCodeProcess;
            let mut code = 0;
            // SAFETY: the handle is live (closed only by Drop) and `code` is a writable u32.
            assert_ne!(unsafe { GetExitCodeProcess(self.0, &mut code) }, 0);
            code == 259 // STILL_ACTIVE
        }

        /// Whether the process is gone within 5 s.
        fn ended(&self) -> bool {
            let until = Instant::now() + Duration::from_secs(5);
            while self.running() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            !self.running()
        }
    }

    #[cfg(windows)]
    impl Drop for Alive {
        fn drop(&mut self) {
            // SAFETY: the handle is live and not used again.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
        }
    }

    // S-VM-12
    // A forward is a process in a job of its own: it ends when `port_forward_stop` says so and when the `Forwards` goes (the
    // app), so none is left behind. The process is a local `ping` started through the same code as ssh.
    #[cfg(windows)]
    #[test]
    fn forward_in_job() {
        let host = ssh("build-box");
        let forwards = forwards_of(ping, Duration::from_millis(200));
        let local = forwards.open(&host, 8080).unwrap();
        assert_ne!(local, 0);
        let first = Alive::of(pid_of(&forwards, &host.id, 8080));
        assert!(first.running());
        {
            // in a job: the job holds the process, so closing it (or the app ending) ends it
            let open = forwards.open.lock().unwrap();
            let forward = &open[&(host.id.clone(), 8080)];
            assert_eq!(forward.local, local);
            assert!(forward.job.is_assigned(), "no job was made");
            let until = Instant::now() + Duration::from_secs(5);
            while forward.job.usage().is_none_or(|u| u.processes == 0) {
                assert!(Instant::now() < until, "the job holds no process");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // asked again: the same forward, not a second process
        assert_eq!(forwards.open(&host, 8080).unwrap(), local);
        assert_eq!(forwards.open.lock().unwrap().len(), 1);
        assert!(first.running());

        // stop ends it; stopping what is not there is fine
        forwards.stop(&host.id, 8080);
        assert!(first.ended(), "the forward outlived port_forward_stop");
        assert!(forwards.open.lock().unwrap().is_empty());
        forwards.stop(&host.id, 8080);
        forwards.stop("ssh:nobody", 1);

        // two forwards of one host (two remote ports), and one of another host: all end with the Forwards
        forwards.open(&host, 9090).unwrap();
        forwards.open(&host, 9091).unwrap();
        forwards.open(&ssh("other"), 9090).unwrap();
        let all = [
            Alive::of(pid_of(&forwards, &host.id, 9090)),
            Alive::of(pid_of(&forwards, &host.id, 9091)),
            Alive::of(pid_of(&forwards, "ssh:other", 9090)),
        ];
        assert!(all.iter().all(Alive::running));
        drop(forwards);
        for (n, alive) in all.iter().enumerate() {
            assert!(alive.ended(), "forward {n} outlived the Forwards");
        }
    }

    // S-VM-12
    // A forward that ends at once is no forward: ssh with ExitOnForwardFailure=yes ends when the port is taken, with 255 when it
    // cannot connect. The caller gets an error that names nothing of the command line, and nothing is stored.
    #[cfg(windows)]
    #[test]
    fn forward_that_ends_at_once_is_not_stored() {
        let host = ssh("build-box");
        let forwards = forwards_of(gone, Duration::from_secs(10));
        let started = Instant::now();
        let err = forwards.open(&host, 8080).unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "an ssh that is gone is not waited for: {:?}",
            started.elapsed()
        );
        assert!(
            matches!(&err, CoreError::Process(text) if !text.contains("not implemented")),
            "{err:?}"
        );
        // the exit code is the one thing it says; the program, its arguments and the host are not in it
        assert!(err.to_string().contains("255"), "{err}");
        for secret in ["build-box", "cmd", "/d", "/c", "127.0.0.1"] {
            assert!(!err.to_string().contains(secret), "{err}");
        }
        assert!(forwards.open.lock().unwrap().is_empty(), "nothing stored");
    }

    // S-VM-12
    // A forward whose ssh is gone (a lost link: 30 s of silence ends it) is not handed out again: the next ask starts a new one.
    #[cfg(windows)]
    #[test]
    fn forward_that_died_is_replaced() {
        let host = ssh("build-box");
        let forwards = forwards_of(ping, Duration::from_millis(200));
        forwards.open(&host, 8080).unwrap();
        let first_pid = pid_of(&forwards, &host.id, 8080);
        let first = Alive::of(first_pid);
        {
            let mut open = forwards.open.lock().unwrap();
            let forward = open.get_mut(&(host.id.clone(), 8080)).unwrap();
            forward.child.kill().unwrap();
            forward.child.wait().unwrap();
        }
        assert!(!first.running());
        forwards.open(&host, 8080).unwrap();
        // `first` holds the dead process open, so its id cannot have been given to the new one
        let second_pid = pid_of(&forwards, &host.id, 8080);
        assert_ne!(
            second_pid, first_pid,
            "the dead forward was handed out again"
        );
        assert!(Alive::of(second_pid).running());
        assert_eq!(forwards.open.lock().unwrap().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn bughunt_disable_between_forward_lookup_and_open() {
        let mut svc = service();
        svc.forwards = forwards_of(ping, Duration::from_millis(200));
        svc.add_ssh("box").unwrap();
        // Pause port_forward immediately after its lookup, then finish the concurrent update.
        let snapshot = svc.get("ssh:box").unwrap();
        svc.update("ssh:box", switch(false)).unwrap();
        let result = svc.forward(&snapshot, 8080, |_, _| unreachable!());
        assert!(result.is_err(), "forward opened after disable");
        assert!(svc.forwards.open.lock().unwrap().is_empty());
    }

    // S-VM-12
    // The SSH way through the service: the row comes from the database, the forward is the one of `Forwards` (a local ping
    // in place of ssh.exe), and `port_forward_stop` ends it.
    #[cfg(windows)]
    #[test]
    fn host_service_forwards_an_ssh_host() {
        let mut svc = service();
        svc.forwards = forwards_of(ping, Duration::from_millis(200));
        svc.add_ssh("box").unwrap();
        let local = svc.port_forward("ssh:box", 8080).unwrap();
        assert_eq!(svc.port_forward("ssh:box", 8080).unwrap(), local);
        let running = Alive::of(pid_of(&svc.forwards, "ssh:box", 8080));
        assert!(running.running());
        svc.port_forward_stop("ssh:box", 8080).unwrap();
        assert!(running.ended());
        svc.port_forward_stop("ssh:box", 8080).unwrap();
    }

    // S-VM-12
    // A host that is switched off is asked nothing, not even for its ports, and switching it off ends its forwards. The distro
    // that `detect` found starts switched off, so it is refused until the user switches it on.
    #[cfg(windows)]
    #[test]
    fn disabled_host_is_refused() {
        let mut svc = service();
        svc.forwards = forwards_of(ping, Duration::from_millis(200));
        svc.add_ssh("box").unwrap();
        svc.detect_with(Some(b"Ubuntu\r\n".to_vec())).unwrap();

        // an ssh forward is running; switching its host off ends it
        svc.port_forward("ssh:box", 8080).unwrap();
        let running = Alive::of(pid_of(&svc.forwards, "ssh:box", 8080));
        assert!(running.running());
        svc.update("ssh:box", switch(false)).unwrap();
        assert!(running.ended(), "a host switched off kept its forward");
        assert!(svc.forwards.open.lock().unwrap().is_empty());

        // off, an ssh host and a distro alike have no ports and no forward, and nothing is run for them
        let never = |_: &Path, _: &[OsString]| -> Option<Captured> { panic!("nothing runs") };
        let refused = |result: Result<()>| matches!(result, Err(CoreError::Invalid(_)));
        for id in ["ssh:box", "wsl:Ubuntu"] {
            let host = svc.get(id).unwrap();
            assert!(!host.enabled, "{id}");
            assert!(refused(host_ports_with(&host, never).map(drop)), "{id}");
            assert!(refused(svc.forward(&host, 8080, never).map(drop)), "{id}");
            assert!(refused(svc.ports(id).map(drop)), "{id}");
            assert!(refused(svc.port_forward(id, 8080).map(drop)), "{id}");
        }
        assert!(
            svc.forwards.open.lock().unwrap().is_empty(),
            "nothing was started"
        );

        // switched on again, a host is asked like any other
        svc.update("wsl:Ubuntu", switch(true)).unwrap();
        assert_eq!(svc.port_forward("wsl:Ubuntu", 3000).unwrap(), 3000);
    }

    /// The other process of `forward_dies_with_the_app`, started from this test binary: it holds one forward and waits to be
    /// killed. Run on its own it does nothing.
    #[cfg(windows)]
    #[test]
    fn forward_holder() {
        let Some(dir) = std::env::var_os("AC_FORWARD_HOLDER") else {
            return;
        };
        let forwards = forwards_of(ping, Duration::from_millis(200));
        forwards.open(&ssh("build-box"), 8080).unwrap();
        let pid = pid_of(&forwards, "ssh:build-box", 8080);
        std::fs::write(Path::new(&dir).join("pid"), pid.to_string()).unwrap();
        // the parent ends this process long before; no destructor of ours runs when it does
        std::thread::sleep(Duration::from_secs(30));
    }

    // S-VM-12
    // A forward ends with the app, also when the app does not get to run a destructor (a crash, `TerminateProcess`, the exit of
    // the Tauri event loop): Windows closes the job with the last process that holds it, and the job kills what is in it. The
    // "app" is a second process that holds a forward; it is killed from outside.
    #[cfg(windows)]
    #[test]
    fn forward_dies_with_the_app() {
        let dir = crate::testing::temp_dir();
        let mut app = proc::cmd(std::env::current_exe().unwrap());
        app.args([
            "--exact",
            "hosts::ports::tests::forward_holder",
            "--nocapture",
        ])
        .env("AC_FORWARD_HOLDER", dir.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        let mut app = app.spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        let pid = loop {
            if let Ok(text) = std::fs::read_to_string(dir.path().join("pid")) {
                if let Ok(pid) = text.trim().parse() {
                    break pid;
                }
            }
            assert!(Instant::now() < until, "the app did not open its forward");
            std::thread::sleep(Duration::from_millis(20));
        };
        let forward = Alive::of(pid);
        assert!(forward.running());

        app.kill().unwrap();
        app.wait().unwrap();
        assert!(forward.ended(), "the forward outlived the app that held it");
    }
}
