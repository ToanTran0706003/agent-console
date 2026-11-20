//! Listening ports and port forward (S-VM-12; PROTOCOLS "Remote hosts" answers 4 and 5 and "Consequences for M11 tasks",
//! T19). The red stub of M11-T19: the types and the signatures, and nothing that works.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;
use std::time::Duration;

use super::exec::ssh_forward_argv;
use super::HostService;
use crate::model::Host;
use crate::monitor::ListeningPort;
use crate::proc::{Captured, JobGuard};
use crate::{CoreError, Result};

/// How the argv of a forward is made: `ssh_forward_argv`, or a harmless local process in a test.
type Argv = fn(&Host, u16, u16) -> Result<(PathBuf, Vec<OsString>)>;

fn not_implemented<T>() -> Result<T> {
    Err(CoreError::Invalid("not implemented".into()))
}

/// The listeners of `ss -ltnH` (also with its header line).
pub fn parse_ss_ltn(_stdout: &str) -> Vec<ListeningPort> {
    Vec::new()
}

/// The published ports of `docker port NAME`.
pub fn parse_docker_port(_stdout: &str) -> Vec<ListeningPort> {
    Vec::new()
}

/// The ports `host` listens on.
pub fn host_ports(host: &Host) -> Result<Vec<ListeningPort>> {
    host_ports_with(host, |_, _| None)
}

fn host_ports_with(
    _host: &Host,
    _run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
) -> Result<Vec<ListeningPort>> {
    not_implemented()
}

/// One running ssh forward.
#[allow(dead_code)]
struct Forward {
    local: u16,
    child: Child,
    job: JobGuard,
}

/// The ssh processes that carry a port of an SSH host to this computer.
#[allow(dead_code)]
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
            settle: Duration::from_millis(1500),
        }
    }
}

impl Forwards {
    /// The local port that reaches `remote` on the SSH host `host`.
    pub fn open(&self, _host: &Host, _remote: u16) -> Result<u16> {
        not_implemented()
    }

    /// Ends the forward of `remote` on `host_id`.
    pub fn stop(&self, _host_id: &str, _remote: u16) {}
}

impl HostService {
    /// The listening ports of the host `id`.
    pub fn ports(&self, _id: &str) -> Result<Vec<ListeningPort>> {
        not_implemented()
    }

    /// The local port to open for port `port` of the host `id`.
    pub fn port_forward(&self, _id: &str, _port: u16) -> Result<u16> {
        not_implemented()
    }

    /// Ends the forward of `port` on the host `id`.
    pub fn port_forward_stop(&self, _id: &str, _port: u16) -> Result<()> {
        not_implemented()
    }

    fn forward(
        &self,
        _host: &Host,
        _port: u16,
        _run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
    ) -> Result<u16> {
        not_implemented()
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
    use crate::model::HostKind;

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
            work_root: None,
        }
    }

    fn service() -> HostService {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        svc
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
            "",
            "\n\n",
            "State Recv-Q Send-Q Local Address:Port Peer Address:Port\n",
            "LISTEN 0\n",
            "LISTEN 0 5 1.2.3.4:http *:*\n",
            "LISTEN 0 5 1.2.3.4:0 *:*\n",
            "LISTEN 0 5 1.2.3.4:99999 *:*\n",
            "LISTEN 0 5 1.2.3.4:-1 *:*\n",
            "LISTEN 0 5 :80 *:*\n",
            "LISTEN 0 5 a\u{7}b:80 *:*\n",
            "LISTEN 0 5 evil.example:80 *:*\n",
            "LISTEN 0 5 <script>:80 *:*\n",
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
            assert_eq!(*asked.borrow(), [want.clone()], "{:?}", host.kind);
            // the shape, written out
            let (program, args) = want;
            match host.kind {
                HostKind::Wsl => {
                    assert_eq!(program, Path::new("wsl.exe"));
                    let words: Vec<_> = args.iter().map(|a| a.to_str().unwrap()).collect();
                    assert_eq!(words, ["-d", "Ubuntu-22.04", "--exec", "ss", "-ltnH"]);
                }
                _ => {
                    assert_eq!(program, Path::new("ssh.exe"));
                    assert_eq!(args.last().unwrap(), "'ss' '-ltnH'");
                }
            }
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
        let wsl_host = svc.get("wsl:Ubuntu").unwrap();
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
    // cannot connect. The caller gets an error that names nothing of the command line, and nothing is stored. A refused row
    // starts nothing at all.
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
        for secret in ["build-box", "cmd", "exit", "127.0.0.1"] {
            assert!(!err.to_string().contains(secret), "{err}");
        }
        assert!(forwards.open.lock().unwrap().is_empty(), "nothing stored");

        // the real argv builder refuses a bad row and port 0 before anything is started
        let real = Forwards::default();
        let mut bad = ssh("box");
        bad.target = Some("-oProxyCommand=x".into());
        for (host, port) in [(&bad, 80), (&ssh("box"), 0), (&local_host(), 80)] {
            let err = real.open(host, port).unwrap_err();
            assert!(
                matches!(&err, CoreError::Invalid(text) if !text.contains("not implemented")),
                "{err:?}"
            );
        }
        assert!(real.open.lock().unwrap().is_empty());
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
}
