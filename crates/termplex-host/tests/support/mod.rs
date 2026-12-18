use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use termplex_host::protocol::{read_frame, write_frame, Frame, Header, HostResult, Message};
use termplex_host::security::{create_private_root, pipe_name, HostManifest};
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, ERROR_PIPE_BUSY},
    System::{Pipes::PeekNamedPipe, Threading::CREATE_NO_WINDOW},
};

const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);

pub struct HostProcess {
    child: Option<TestChild>,
    _temp: TempDir,
    pub pipe: String,
    pub root: PathBuf,
}

impl HostProcess {
    pub fn start() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let (root, pipe) = prepare(temp.path(), "test");
        let binary = root.join("termplex-host.exe");
        let child = spawn(&binary, &root, &pipe);
        let mut host = Self {
            child: Some(child),
            _temp: temp,
            pipe,
            root,
        };
        host.await_manifest();
        host
    }

    fn await_manifest(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        let child = self.child.as_mut().unwrap();
        loop {
            if let Some(status) = child.try_wait() {
                let mut diagnostic = String::new();
                child
                    .0
                    .stderr
                    .take()
                    .unwrap()
                    .read_to_string(&mut diagnostic)
                    .unwrap();
                panic!("host exited before publishing manifest ({status}): {diagnostic}");
            }
            match fs::read(self.root.join("host.json")) {
                Ok(bytes) => {
                    let manifest: HostManifest = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(manifest.pid, child.0.id());
                    assert_eq!(manifest.pipe, self.pipe);
                    return;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => panic!("could not read private host manifest: {error}"),
            }
            assert!(
                Instant::now() < deadline,
                "private host manifest did not appear"
            );
            thread::sleep(POLL);
        }
    }

    pub fn connect(&self) -> File {
        let path = format!(r"\\.\pipe\{}", self.pipe);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(file) => return file,
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound
                        || error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) =>
                {
                    assert!(Instant::now() < deadline, "private host pipe did not open");
                    let code = unsafe {
                        windows_sys::Win32::System::Threading::WaitForSingleObject(
                            self.child.as_ref().unwrap().0.as_raw_handle(),
                            0,
                        )
                    };
                    assert_eq!(
                        code,
                        windows_sys::Win32::Foundation::WAIT_TIMEOUT,
                        "host exited before pipe connect"
                    );
                    thread::sleep(POLL);
                }
                Err(error) => panic!("could not open private host pipe: {error}"),
            }
        }
    }

    pub fn hello(&self, client: &mut File, claim: Option<u64>, expected_epoch: u64) {
        self.send_hello(client, 1, claim);
        let reply = read_reply(client).unwrap().expect("hello reply");
        assert_eq!(reply.header.id, 1);
        assert!(
            matches!(reply.header.message, Message::HelloOk { protocol: 1, epoch } if epoch == expected_epoch)
        );
    }

    pub fn send_hello(&self, client: &mut File, protocol: u32, claim: Option<u64>) {
        send(
            client,
            1,
            Message::Hello {
                token: fs::read_to_string(self.root.join("token")).unwrap(),
                protocol,
                claim,
            },
        );
    }

    #[allow(dead_code)]
    pub fn start_core_driver(&self, data: &Path) -> Child {
        self.start_core_driver_copy(data, &std::env::current_exe().unwrap())
    }

    #[allow(dead_code)]
    pub fn start_core_driver_copy(&self, data: &Path, binary: &Path) -> Child {
        assert!(
            data == self._temp.path(),
            "driver data must belong to the fixture"
        );
        Command::new(binary)
            .args(["--exact", "m34_core_driver", "--ignored", "--nocapture"])
            .env("TERMPLEX_CRASH_FIXTURE", data.join("driver.json"))
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[allow(dead_code)]
    pub fn child_handle(&self) -> std::os::windows::io::RawHandle {
        self.child.as_ref().unwrap().0.as_raw_handle()
    }

    pub fn stop(&mut self) {
        drop(self.child.take());
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn prepare(data_root: &Path, version: &str) -> (PathBuf, String) {
    let parent = data_root.join("host");
    fs::create_dir_all(&parent).unwrap();
    let root = parent.join(version);
    create_private_root(&root).unwrap();
    let binary = root.join("termplex-host.exe");
    fs::copy(env!("CARGO_BIN_EXE_termplex-host"), binary).unwrap();
    let pipe = pipe_name(&root).unwrap();
    (root, pipe)
}

pub struct TestChild(Child);

impl TestChild {
    pub fn try_wait(&mut self) -> Option<ExitStatus> {
        self.0.try_wait().unwrap()
    }
}

impl Drop for TestChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

pub fn spawn(binary: &Path, root: &Path, pipe: &str) -> TestChild {
    TestChild(
        Command::new(binary)
            .arg("--root")
            .arg(root)
            .arg("--pipe")
            .arg(pipe)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    )
}

pub fn send(client: &mut File, id: u64, message: Message) {
    write_frame(
        client,
        &Frame {
            header: Header {
                id,
                terminal: None,
                epoch: None,
                message,
            },
            body: Vec::new(),
        },
    )
    .unwrap();
}

pub fn read_reply(client: &File) -> HostResult<Option<Frame>> {
    struct DeadlineReader<'a>(&'a File, Instant);

    impl Read for DeadlineReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            loop {
                let mut available = 0;
                let ok = unsafe {
                    PeekNamedPipe(
                        self.0.as_raw_handle(),
                        null_mut(),
                        0,
                        null_mut(),
                        &mut available,
                        null_mut(),
                    )
                };
                if ok == 0 {
                    let error = io::Error::last_os_error();
                    return if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                        Ok(0)
                    } else {
                        Err(error)
                    };
                }
                if available != 0 {
                    let len = buf.len().min(available as usize);
                    return self.0.read(&mut buf[..len]);
                }
                if Instant::now() >= self.1 {
                    return Err(io::Error::from(io::ErrorKind::TimedOut));
                }
                thread::sleep(POLL);
            }
        }
    }

    read_frame(&mut DeadlineReader(client, Instant::now() + TIMEOUT))
}
