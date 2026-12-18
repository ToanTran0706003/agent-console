use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use termplex_host::{
    backend::{TerminalBackend, TerminalProcess},
    protocol::{EndMode, ExitInfo, ExitReason, HostResult, SignalKind, Spec},
    terminals::{TerminalOutput, Terminals},
};

const ID: &str = "c3598e01-ac8d-4bae-9b75-0a8517753f21";

#[derive(Default)]
struct Process {
    actions: Mutex<Vec<&'static str>>,
    output: Mutex<Option<Arc<TerminalOutput>>>,
}

struct Backend(Arc<Process>);
impl TerminalBackend for Backend {
    fn spawn(&self, _: &Spec, output: Arc<TerminalOutput>) -> HostResult<Arc<dyn TerminalProcess>> {
        *self.0.output.lock().unwrap() = Some(output);
        Ok(self.0.clone())
    }
}

impl TerminalProcess for Process {
    fn identity(&self) -> (u32, u64) {
        (42, 100)
    }
    fn write(&self, bytes: &[u8]) -> HostResult<u32> {
        assert_eq!(bytes, b"exit\r");
        self.actions.lock().unwrap().push("shell exit");
        Ok(bytes.len() as u32)
    }
    fn resize(&self, _: u16, _: u16) -> HostResult<()> {
        Ok(())
    }
    fn signal(&self, kind: SignalKind, _: EndMode) -> HostResult<()> {
        match kind {
            SignalKind::Interrupt => self.actions.lock().unwrap().push("interrupt"),
            SignalKind::End => {
                self.actions.lock().unwrap().push("terminate");
                let output = self.output.lock().unwrap();
                output.as_ref().unwrap().record(b"final output");
                output.as_ref().unwrap().finish(ExitInfo {
                    code: Some(1),
                    reason: ExitReason::Ended,
                });
            }
        }
        Ok(())
    }
}

fn spec(root: &std::path::Path, mode: EndMode) -> Spec {
    Spec {
        program: "fixture".into(),
        args: Vec::new(),
        cwd: root.into(),
        env: Vec::new(),
        env_remove: Vec::new(),
        cols: 80,
        rows: 24,
        end_mode: mode,
    }
}

#[test]
fn m34_end_three_then_two_seconds() {
    use termplex_host::end::{EndAction, EndState};
    let start = Instant::now();
    for (mode, second) in [
        (EndMode::ShellExit, EndAction::ShellExit),
        (EndMode::CloseInput, EndAction::CloseInput),
    ] {
        let mut state = EndState::begin(start, mode);
        assert_eq!(state.next(start, false, false), EndAction::Interrupt);
        assert_eq!(
            state.next(start + Duration::from_millis(2999), false, false),
            EndAction::Wait
        );
        assert_eq!(
            state.next(start + Duration::from_millis(3000), false, false),
            second
        );
        assert_eq!(
            state.next(start + Duration::from_millis(4999), true, false),
            EndAction::Wait
        );
        assert_eq!(
            state.next(start + Duration::from_millis(5000), true, false),
            EndAction::TerminateJob
        );
        assert_eq!(
            state.next(start + Duration::from_millis(5001), true, false),
            EndAction::Wait
        );
        assert_eq!(
            state.next(start + Duration::from_millis(5001), true, true),
            EndAction::Finished
        );
    }
    let root = tempfile::tempdir().unwrap();
    let process = Arc::new(Process::default());
    let host =
        Terminals::with_backend(root.path().into(), Arc::new(Backend(process.clone()))).unwrap();
    host.create_or_attach(ID, Some(spec(root.path(), EndMode::ShellExit)), false)
        .unwrap();
    host.signal(ID, SignalKind::End).unwrap();
    let start = Instant::now();
    assert_eq!(*process.actions.lock().unwrap(), ["interrupt"]);
    host.tick(start + Duration::from_millis(3100));
    assert_eq!(
        *process.actions.lock().unwrap(),
        ["interrupt", "shell exit"]
    );
    host.tick(start + Duration::from_millis(5100));
    assert_eq!(
        *process.actions.lock().unwrap(),
        ["interrupt", "shell exit", "terminate"]
    );
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        fs,
        io::{self, Write},
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        path::Path,
        process::Command,
        thread,
    };
    use termplex_host::{
        end::EndAction,
        protocol::{ErrorKind, Frame, Header, HostError, Message, TerminalState},
        windows_conpty::NativeBackend,
    };
    use windows_sys::Win32::{
        Foundation::{FILETIME, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::{
            Console::SetConsoleCtrlHandler,
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcess, TerminateProcess,
                WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE,
            },
        },
    };

    struct DenyFirstStop {
        attempts: Arc<Mutex<Vec<(u32, u64)>>>,
    }
    impl TerminalBackend for DenyFirstStop {
        fn spawn(
            &self,
            spec: &Spec,
            output: Arc<TerminalOutput>,
        ) -> HostResult<Arc<dyn TerminalProcess>> {
            Ok(Arc::new(DeniedProcess {
                native: NativeBackend.spawn(spec, output)?,
                attempts: self.attempts.clone(),
            }))
        }
    }
    struct DeniedProcess {
        native: Arc<dyn TerminalProcess>,
        attempts: Arc<Mutex<Vec<(u32, u64)>>>,
    }
    impl TerminalProcess for DeniedProcess {
        fn identity(&self) -> (u32, u64) {
            self.native.identity()
        }
        fn write(&self, bytes: &[u8]) -> HostResult<u32> {
            self.native.write(bytes)
        }
        fn resize(&self, cols: u16, rows: u16) -> HostResult<()> {
            self.native.resize(cols, rows)
        }
        fn signal(&self, kind: SignalKind, mode: EndMode) -> HostResult<()> {
            self.native.signal(kind, mode)
        }
        fn unjobbed(&self) -> bool {
            self.native.unjobbed()
        }
        fn live_descendants(&self) -> bool {
            self.native.live_descendants()
        }
        fn end_action(&self, action: EndAction, mode: EndMode) -> HostResult<()> {
            if action == EndAction::TerminateJob {
                let mut attempts = self.attempts.lock().unwrap();
                attempts.push(self.identity());
                if attempts.len() == 1 {
                    return Err(HostError {
                        code: ErrorKind::Io,
                        message: "fixture denied kill".into(),
                        written: None,
                    });
                }
            }
            self.native.end_action(action, mode)
        }
    }

    fn creation_time(handle: windows_sys::Win32::Foundation::HANDLE) -> u64 {
        let mut born = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        assert_ne!(
            unsafe { GetProcessTimes(handle, &mut born, &mut exit, &mut kernel, &mut user) },
            0
        );
        (u64::from(born.dwHighDateTime) << 32) | u64::from(born.dwLowDateTime)
    }

    struct Running(OwnedHandle);
    impl Running {
        fn new(pid: u32, born: u64) -> Self {
            let handle = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    pid,
                )
            };
            assert!(!handle.is_null());
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            assert_eq!(creation_time(handle.as_raw_handle()), born);
            Self(handle)
        }
        fn alive(&self) -> bool {
            unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_TIMEOUT }
        }
    }
    impl Drop for Running {
        fn drop(&mut self) {
            if self.alive() {
                unsafe {
                    TerminateProcess(self.0.as_raw_handle(), 1);
                }
            }
            assert_eq!(
                unsafe { WaitForSingleObject(self.0.as_raw_handle(), 5000) },
                WAIT_OBJECT_0
            );
        }
    }

    fn until<T>(mut check: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(value) = check() {
                return value;
            }
            assert!(Instant::now() < deadline, "fixture milestone timed out");
            thread::sleep(Duration::from_millis(25));
        }
    }

    fn fixture_args(name: &str) -> Vec<String> {
        vec![
            "--ignored".into(),
            "--exact".into(),
            name.into(),
            "--nocapture".into(),
        ]
    }

    #[test]
    #[ignore = "subprocess fixture"]
    fn fixture_graceful_shell() {
        assert_ne!(unsafe { SetConsoleCtrlHandler(None, 1) }, 0);
        fs::write("ready", []).unwrap();
        let mut line = String::new();
        io::stdin().read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), "exit");
        println!("final-graceful-line");
        io::stdout().flush().unwrap();
    }

    #[test]
    #[ignore = "subprocess fixture"]
    fn fixture_root() {
        #[allow(clippy::zombie_processes)]
        let _child = Command::new(std::env::current_exe().unwrap())
            .args(fixture_args("native::fixture_child"))
            .spawn()
            .unwrap();
    }

    #[test]
    #[ignore = "subprocess fixture"]
    fn fixture_child() {
        assert_ne!(unsafe { SetConsoleCtrlHandler(None, 1) }, 0);
        fs::write(
            "child",
            format!(
                "{} {}",
                std::process::id(),
                creation_time(unsafe { GetCurrentProcess() })
            ),
        )
        .unwrap();
        thread::sleep(Duration::from_secs(15));
    }

    fn native_spec(root: &Path, name: &str) -> Spec {
        let mut spec = spec(root, EndMode::ShellExit);
        spec.program = std::env::current_exe().unwrap();
        spec.args = fixture_args(name);
        spec
    }

    #[test]
    fn m34_end_drains_output_and_keeps_failed_stop() {
        let dir = tempfile::tempdir().unwrap();
        let host = Terminals::new(dir.path().into()).unwrap();
        host.controller().lock().unwrap().claim(1, 1).unwrap();
        host.connect(1);
        let (info, _) = host
            .create_or_attach(
                ID,
                Some(native_spec(dir.path(), "native::fixture_graceful_shell")),
                false,
            )
            .unwrap();
        let running = Running::new(info.pid, info.creation_time);
        until(|| dir.path().join("ready").exists().then_some(()));
        let reply = host
            .dispatch(
                1,
                1,
                Frame {
                    header: Header {
                        id: 1,
                        terminal: Some(ID.into()),
                        epoch: Some(1),
                        message: Message::Subscribe { from_seq: 0 },
                    },
                    body: Vec::new(),
                },
            )
            .unwrap();
        assert!(matches!(reply.header.message, Message::Subscribed { .. }));
        host.signal(ID, SignalKind::End).unwrap();
        let mut body = Vec::new();
        let exit = until(|| {
            host.tick(Instant::now());
            while let Some(event) = host.next_event(1, Instant::now()) {
                body.extend(event.body);
                if let Message::Exit { exit, .. } = event.header.message {
                    return Some(exit);
                }
            }
            None
        });
        assert!(String::from_utf8_lossy(&body).contains("final-graceful-line"));
        assert_eq!(exit.reason, ExitReason::Ended);
        assert_eq!(exit.code, Some(0));
        assert!(!running.alive());
        assert!(host.next_event(1, Instant::now()).is_none());
        let history = fs::read(dir.path().join("host/history").join(format!("{ID}.log"))).unwrap();
        let mut records = history.as_slice();
        let mut persisted = Vec::new();
        while !records.is_empty() {
            let count = u32::from_le_bytes(records[8..12].try_into().unwrap()) as usize;
            persisted.extend_from_slice(&records[12..12 + count]);
            records = &records[12 + count..];
        }
        assert!(String::from_utf8_lossy(&persisted).contains("final-graceful-line"));
        host.forget(ID).unwrap();
        drop(running);
        drop(host);
        let dir = tempfile::tempdir().unwrap();

        let attempts = Arc::new(Mutex::new(Vec::new()));
        let host = Terminals::with_backend(
            dir.path().into(),
            Arc::new(DenyFirstStop {
                attempts: attempts.clone(),
            }),
        )
        .unwrap();
        let (first, _) = host
            .create_or_attach(
                ID,
                Some(native_spec(dir.path(), "native::fixture_child")),
                false,
            )
            .unwrap();
        let stubborn = Running::new(first.pid, first.creation_time);
        until(|| dir.path().join("child").exists().then_some(()));
        host.signal(ID, SignalKind::End).unwrap();
        let start = Instant::now();
        host.tick(start + Duration::from_millis(3100));
        host.tick(start + Duration::from_millis(5100));
        let failed = host.list().pop().unwrap();
        assert_eq!(failed.state, TerminalState::Ending);
        assert!(failed.exit.is_none());
        assert!(stubborn.alive());
        assert_eq!(host.forget(ID).unwrap_err().code, ErrorKind::StillRunning);
        assert_eq!(
            (failed.pid, failed.creation_time),
            (first.pid, first.creation_time)
        );
        host.signal(ID, SignalKind::End).unwrap();
        let identity = (first.pid, first.creation_time);
        assert_eq!(*attempts.lock().unwrap(), [identity, identity]);
        until(|| {
            host.list()
                .pop()
                .filter(|info| info.state == TerminalState::Exited)
        });
        assert!(!stubborn.alive());
        host.forget(ID).unwrap();
    }

    #[test]
    fn m34_several_stubborn_terminals_force_step_in_parallel() {
        let dir = tempfile::tempdir().unwrap();
        let host = Terminals::new(dir.path().into()).unwrap();
        let mut ids = Vec::new();
        let mut processes = Vec::new();
        for i in 0..3 {
            let cwd = dir.path().join(i.to_string());
            fs::create_dir(&cwd).unwrap();
            let id = format!("c3598e01-ac8d-4bae-9b75-0a8517753f2{i}");
            let (info, _) = host
                .create_or_attach(&id, Some(native_spec(&cwd, "native::fixture_child")), false)
                .unwrap();
            processes.push(Running::new(info.pid, info.creation_time));
            until(|| cwd.join("child").exists().then_some(()));
            ids.push(id);
        }
        let start = Instant::now();
        for id in &ids {
            host.signal(id, SignalKind::End).unwrap();
        }
        until(|| {
            host.tick(Instant::now());
            host.list()
                .iter()
                .all(|info| {
                    info.state == TerminalState::Exited
                        && info.exit.is_some()
                        && !info.live_descendants
                })
                .then_some(())
        });
        let elapsed = start.elapsed();
        eprintln!("native parallel force stop elapsed: {elapsed:?}");
        assert!(elapsed >= Duration::from_secs(5));
        assert!(elapsed < Duration::from_secs(12));
        assert!(processes.iter().all(|process| !process.alive()));
        for id in ids {
            host.forget(&id).unwrap();
        }
    }
    #[test]
    fn m34_end_after_root_exit_still_stops_children() {
        let dir = tempfile::tempdir().unwrap();
        let host = Terminals::new(dir.path().into()).unwrap();
        host.create_or_attach(
            ID,
            Some(native_spec(dir.path(), "native::fixture_root")),
            false,
        )
        .unwrap();
        let (child_pid, born) = until(|| {
            let contents = fs::read_to_string(dir.path().join("child")).ok()?;
            let (pid, born) = contents.split_once(' ')?;
            Some((pid.parse().ok()?, born.parse().ok()?))
        });
        let child = Running::new(child_pid, born);
        until(|| {
            host.list()
                .pop()
                .filter(|info| info.exit.is_some() && info.live_descendants)
        });
        let start = Instant::now();
        host.signal(ID, SignalKind::End).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(child.alive(), "child was forced before grace elapsed");
        let mut repeated = false;
        until(|| {
            host.tick(Instant::now());
            if !repeated && start.elapsed() >= Duration::from_secs(4) {
                host.signal(ID, SignalKind::End).unwrap();
                repeated = true;
            }
            (!child.alive()).then_some(())
        });
        assert!(repeated);
        assert!(start.elapsed() >= Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(8));
        until(|| host.forget(ID).ok());
    }
}
