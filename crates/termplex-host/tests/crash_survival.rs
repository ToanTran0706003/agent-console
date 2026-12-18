#![cfg(windows)]

#[path = "fixtures/core_driver.rs"]
mod core_driver;
#[allow(dead_code)]
mod support;

use ac_core::{
    error::ErrorCode,
    host_client::{HostBinding, HostClient, HostPaths},
};
use core_driver::{Control, Ready};
use std::{
    fs,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    path::{Path, PathBuf},
    process::Child,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use support::HostProcess;
use termplex_host::{
    protocol::{ErrorKind, Message, PROTOCOL},
    security::HostManifest,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
            JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
            QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::{
            GetCurrentProcess, GetExitCodeProcess, GetProcessId, GetProcessTimes, OpenProcess,
            WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
    },
};

const WAIT: Duration = Duration::from_secs(25);

fn until<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "fixture deadline elapsed");
        thread::sleep(Duration::from_millis(25));
    }
}

struct Job(OwnedHandle);

impl Job {
    fn new() -> Self {
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        assert!(!handle.is_null());
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        assert_ne!(
            unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            },
            0
        );
        job
    }

    fn assign(&self, process: RawHandle) {
        assert_ne!(
            unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) },
            0
        );
    }

    fn contains(&self, process: RawHandle) -> bool {
        let mut contained = 0;
        assert_ne!(
            unsafe { IsProcessInJob(process, self.0.as_raw_handle(), &mut contained) },
            0
        );
        contained != 0
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        assert_ne!(unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) }, 0);
        until(|| {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            assert_ne!(
                unsafe {
                    QueryInformationJobObject(
                        self.0.as_raw_handle(),
                        JobObjectBasicAccountingInformation,
                        (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                        size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                        null_mut(),
                    )
                },
                0
            );
            (info.ActiveProcesses == 0).then_some(())
        });
    }
}

struct Driver {
    child: Child,
    job: Job,
}

impl Driver {
    fn crash(&mut self) {
        assert!(self.child.try_wait().unwrap().is_none());
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }

    fn wait(&mut self) {
        assert!(until(|| self.child.try_wait().unwrap()).success());
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        self.child.wait().unwrap();
    }
}

struct Fixture {
    job: Job,
    host: HostProcess,
    data: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let job = Job::new();
        let host = HostProcess::start();
        job.assign(host.child_handle());
        let data = host.root.parent().unwrap().parent().unwrap().to_owned();
        Self { job, host, data }
    }

    fn start(&self, hosted: bool, session: Option<String>) -> (Driver, Ready) {
        self.start_with_copy(hosted, session, None, None)
    }

    fn start_with_copy(
        &self,
        hosted: bool,
        session: Option<String>,
        copy: Option<&Path>,
        detached_counter: Option<u64>,
    ) -> (Driver, Ready) {
        let _startup_connection = session.is_none().then(|| {
            let mut connection = self.host.connect();
            self.host.hello(&mut connection, None, 0);
            connection
        });
        for marker in ["driver.go", "ready.json", "quit", "stop"] {
            let path = self.data.join(marker);
            if path.exists() {
                fs::remove_file(path).unwrap();
            }
        }
        fs::write(
            self.data.join("driver.json"),
            serde_json::to_vec(&Control {
                hosted,
                session,
                detached_counter,
            })
            .unwrap(),
        )
        .unwrap();
        let job = Job::new();
        let child = match copy {
            Some(binary) => self.host.start_core_driver_copy(&self.data, binary),
            None => self.host.start_core_driver(&self.data),
        };
        let mut driver = Driver { child, job };
        driver.job.assign(driver.child.as_raw_handle());
        fs::write(self.data.join("driver.go"), []).unwrap();
        let ready = until(|| {
            assert!(
                driver.child.try_wait().unwrap().is_none(),
                "driver died before ready"
            );
            fs::read(self.data.join("ready.json"))
                .ok()
                .map(|bytes| serde_json::from_slice(&bytes).unwrap())
        });
        (driver, ready)
    }

    fn assert_terminal(&self, binding: &HostBinding, identity: (u32, u64)) {
        let mut observer = self.host.connect();
        self.host.hello(&mut observer, None, binding.epoch);
        support::send(&mut observer, 2, Message::List);
        let Message::Listed { terminals } = support::read_reply(&observer)
            .unwrap()
            .unwrap()
            .header
            .message
        else {
            panic!("host did not list its terminals");
        };
        assert_eq!(terminals.len(), 1);
        assert_eq!(terminals[0].terminal, binding.terminal);
        assert_eq!((terminals[0].pid, terminals[0].creation_time), identity);
    }

    fn close(self) {
        let data = self.data.clone();
        drop(self);
        assert!(!data.exists(), "fixture data was not removed");
    }
}

fn identity(handle: RawHandle) -> (u32, u64) {
    let [mut born, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    assert_ne!(
        unsafe { GetProcessTimes(handle, &mut born, &mut exited, &mut kernel, &mut user) },
        0
    );
    (
        unsafe { GetProcessId(handle) },
        (u64::from(born.dwHighDateTime) << 32) | u64::from(born.dwLowDateTime),
    )
}

fn identity_of_current_process() -> (u32, u64) {
    identity(unsafe { GetCurrentProcess() })
}

struct Process {
    handle: OwnedHandle,
    counter: PathBuf,
}

impl Process {
    fn capture(data: &Path, name: &str, job: &Job) -> Self {
        let expected = until(|| {
            let text = fs::read_to_string(data.join(format!("{name}.identity"))).ok()?;
            let (pid, born) = text.split_once(' ')?;
            Some((pid.parse::<u32>().ok()?, born.parse::<u64>().ok()?))
        });
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                expected.0,
            )
        };
        assert!(!handle.is_null(), "fixture process unavailable");
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        assert!(job.contains(handle.as_raw_handle()));
        assert_eq!(identity(handle.as_raw_handle()), expected);
        let process = Self {
            handle,
            counter: data.join(format!("{name}.counter")),
        };
        until(|| (process.counter() != 0).then_some(()));
        process
    }
    fn alive_identity(&self) -> (u32, u64) {
        assert_eq!(
            unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) },
            WAIT_TIMEOUT,
            "fixture process died"
        );
        identity(self.handle.as_raw_handle())
    }
    fn counter(&self) -> u64 {
        let text = match fs::read_to_string(&self.counter) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return 0,
            Err(error) => panic!("counter read failed: {error}"),
        };
        text.split_inclusive('\n')
            .filter_map(|line| line.strip_suffix('\n')?.trim().parse().ok())
            .max()
            .unwrap_or(0)
    }
    fn exited(&self) {
        assert_eq!(
            unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 8000) },
            WAIT_OBJECT_0
        );
    }
}

#[test]
#[ignore = "subprocess fixture"]
fn m34_core_driver() {
    core_driver::run();
}

#[test]
#[ignore = "subprocess fixture"]
fn m34_fixture_shell() {
    core_driver::shell();
}

#[test]
#[ignore = "subprocess fixture"]
fn m34_fixture_descendant() {
    core_driver::descendant();
}

#[test]
fn m34_crash_keeps_root_and_descendant() {
    let fixture = Fixture::new();
    let hosted = std::env::var_os("TERMPLEX_CRASH_RED").is_none();
    let (mut driver, ready) = fixture.start(hosted, None);
    let job = if hosted { &fixture.job } else { &driver.job };
    let root = Process::capture(&fixture.data, "root", job);
    let child = Process::capture(&fixture.data, "child", job);
    let before_root_identity = root.alive_identity();
    let before_child_identity = child.alive_identity();
    let (before_root_counter, before_child_counter) = until(|| {
        let counters = (root.counter(), child.counter());
        (counters.0 >= 2 && counters.1 >= 2).then_some(counters)
    });
    driver.crash();
    let detached_root_counter = root.counter();
    let detached_child_counter = child.counter();
    let (after_root_counter, after_child_counter) = until(|| {
        assert_eq!(root.alive_identity(), before_root_identity);
        assert_eq!(child.alive_identity(), before_child_identity);
        let counters = (root.counter(), child.counter());
        (counters.0 > detached_root_counter
            && counters.0 > before_root_counter
            && counters.1 > detached_child_counter
            && counters.1 > before_child_counter)
            .then_some(counters)
    });
    let after_root_identity = root.alive_identity();
    let after_child_identity = child.alive_identity();
    assert_eq!(after_root_identity, before_root_identity);
    assert_eq!(after_child_identity, before_child_identity);
    assert!(after_root_counter > before_root_counter);
    assert!(after_child_counter > before_child_counter);
    eprintln!("root {before_root_identity:?}: {before_root_counter}->{after_root_counter}; child {before_child_identity:?}: {before_child_counter}->{after_child_counter}");
    let spawn_marker = fs::read_to_string(fixture.data.join("spawn")).unwrap();
    assert_eq!(spawn_marker.lines().count(), 1);
    let (mut reopened, attached) = fixture.start_with_copy(
        true,
        Some(ready.session.clone()),
        None,
        Some(after_root_counter),
    );
    assert_eq!(attached.session, ready.session);
    let original = ready.binding.unwrap();
    let recovered = attached.binding.unwrap();
    assert_eq!(recovered.terminal, original.terminal);
    assert!(recovered.epoch > original.epoch);
    fixture.assert_terminal(&recovered, before_root_identity);
    let mut stale = fixture.host.connect();
    fixture
        .host
        .send_hello(&mut stale, PROTOCOL, Some(original.epoch));
    assert!(
        matches!(support::read_reply(&stale).unwrap().unwrap().header.message, Message::Failure { error } if error.code == ErrorKind::Replaced)
    );
    drop(stale);
    assert_eq!(root.alive_identity(), before_root_identity);
    assert_eq!(child.alive_identity(), before_child_identity);
    assert_eq!(
        fs::read_to_string(fixture.data.join("spawn"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert!(!fs::read_to_string(fixture.data.join("received"))
        .unwrap_or_default()
        .contains("never-resend-fixture"));
    fs::write(fixture.data.join("stop"), []).unwrap();
    reopened.wait();
    root.exited();
    child.exited();
    drop(reopened);
    drop(driver);
    fixture.close();
}

#[test]
fn m34_update_copy_keeps_old_host() {
    let fixture = Fixture::new();
    let (mut original, first) = fixture.start(true, None);
    let root = Process::capture(&fixture.data, "root", &fixture.job);
    let child = Process::capture(&fixture.data, "child", &fixture.job);
    let host_identity = identity(fixture.host.child_handle());
    let root_identity = root.alive_identity();
    let child_identity = child.alive_identity();
    let manifest_path = fixture.host.root.join("host.json");
    let original_manifest = fs::read(&manifest_path).unwrap();
    let old_binary = fs::read(fixture.host.root.join("termplex-host.exe")).unwrap();
    fs::write(fixture.data.join("quit"), []).unwrap();
    original.wait();
    let (root_before, child_before) = (root.counter(), child.counter());
    let updated_binary = fixture.data.join("updated-driver.exe");
    fs::copy(std::env::current_exe().unwrap(), &updated_binary).unwrap();
    fs::write(
        fixture.data.join("unlaunchable-host.exe"),
        b"updated host candidate",
    )
    .unwrap();
    let (mut updated, second) = fixture.start_with_copy(
        true,
        Some(first.session.clone()),
        Some(&updated_binary),
        None,
    );
    let recovered = second.binding.unwrap();
    assert_eq!(recovered.terminal, first.binding.unwrap().terminal);
    fixture.assert_terminal(&recovered, root_identity);
    let (root_after, child_after) = until(|| {
        assert_eq!(
            unsafe { WaitForSingleObject(fixture.host.child_handle(), 0) },
            WAIT_TIMEOUT
        );
        assert_eq!(identity(fixture.host.child_handle()), host_identity);
        assert_eq!(root.alive_identity(), root_identity);
        assert_eq!(child.alive_identity(), child_identity);
        let counters = (root.counter(), child.counter());
        (counters.0 > root_before && counters.1 > child_before).then_some(counters)
    });
    eprintln!("update host {host_identity:?}; root {root_identity:?}: {root_before}->{root_after}; child {child_identity:?}: {child_before}->{child_after}");
    assert!(fs::read(fixture.host.root.join("termplex-host.exe")).unwrap() == old_binary);
    assert!(fs::read(&manifest_path).unwrap() == original_manifest);
    assert_eq!(
        fs::read_to_string(fixture.data.join("spawn"))
            .unwrap()
            .lines()
            .count(),
        1
    );

    // A future protocol announcement must refuse before launching a replacement.
    let mut manifest: HostManifest = serde_json::from_slice(&original_manifest).unwrap();
    manifest.protocol = PROTOCOL + 1;
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let error = HostClient::connect(&HostPaths {
        root: fixture.data.clone(),
        binary: fixture.data.join("unlaunchable-host.exe"),
    })
    .err()
    .expect("newer protocol accepted");
    assert_eq!(error.code(), ErrorCode::HostProtocolNewer);
    fs::write(&manifest_path, original_manifest).unwrap();
    fs::write(fixture.data.join("stop"), []).unwrap();
    updated.wait();
    root.exited();
    child.exited();
    drop(updated);
    drop(original);
    fixture.close();
}

#[test]
fn m34_quit_keeps_and_stop_all_ends() {
    let fixture = Fixture::new();
    let (mut driver, first) = fixture.start(true, None);
    let root = Process::capture(&fixture.data, "root", &fixture.job);
    let child = Process::capture(&fixture.data, "child", &fixture.job);
    let root_identity = root.alive_identity();
    let child_identity = child.alive_identity();
    fs::write(fixture.data.join("quit"), []).unwrap();
    driver.wait();
    let (root_before, child_before) = (root.counter(), child.counter());
    let (root_after, child_after) = until(|| {
        assert_eq!(root.alive_identity(), root_identity);
        assert_eq!(child.alive_identity(), child_identity);
        let counters = (root.counter(), child.counter());
        (counters.0 > root_before && counters.1 > child_before).then_some(counters)
    });
    eprintln!("quit root {root_identity:?}: {root_before}->{root_after}; child {child_identity:?}: {child_before}->{child_after}");
    let (mut reopened, _) = fixture.start(true, Some(first.session));
    fs::write(fixture.data.join("stop"), []).unwrap();
    reopened.wait();
    root.exited();
    child.exited();
    // Last controller detached, no owned work: the host should shut itself down.
    assert_eq!(
        unsafe { WaitForSingleObject(fixture.host.child_handle(), 10_000) },
        WAIT_TIMEOUT
    );
    assert_eq!(
        unsafe { WaitForSingleObject(fixture.host.child_handle(), 10_000) },
        WAIT_OBJECT_0
    );
    let mut exit_code = 0;
    assert_ne!(
        unsafe { GetExitCodeProcess(fixture.host.child_handle(), &mut exit_code) },
        0
    );
    assert_eq!(exit_code, 0, "idle host did not exit cleanly");
    drop(reopened);
    drop(driver);
    fixture.close();

    let fixture = Fixture::new();
    let (mut driver, first) = fixture.start(true, None);
    let root = Process::capture(&fixture.data, "root", &fixture.job);
    let child = Process::capture(&fixture.data, "child", &fixture.job);
    let child_identity = child.alive_identity();
    fs::write(fixture.data.join("quit"), []).unwrap();
    driver.wait();
    fs::write(fixture.data.join("exit-root"), []).unwrap();
    root.exited();
    let child_before = child.counter();
    // Wait beyond the idle grace period with the descendant as the only live terminal process.
    assert_eq!(
        unsafe { WaitForSingleObject(fixture.host.child_handle(), 20_000) },
        WAIT_TIMEOUT
    );
    assert_eq!(child.alive_identity(), child_identity);
    let child_after = child.counter();
    assert!(child_after > child_before);
    eprintln!("descendant-only idle child {child_identity:?}: {child_before}->{child_after}");
    let (mut reopened, _) = fixture.start(true, Some(first.session));
    fs::write(fixture.data.join("stop"), []).unwrap();
    reopened.wait();
    child.exited();
    drop(reopened);
    drop(driver);
    fixture.close();
}
