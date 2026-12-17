use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use termplex_host::protocol::{read_frame, write_frame, Frame, Header, HostResult, Message};
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, ERROR_PIPE_BUSY},
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
    System::{Pipes::PeekNamedPipe, Threading::CREATE_NO_WINDOW},
};

const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);

pub struct HostProcess {
    child: Option<Child>,
    _temp: TempDir,
    pipe: String,
    token: String,
}

impl HostProcess {
    pub fn start() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("host").join("test");
        fs::create_dir_all(&root).unwrap();
        let binary = root.join("termplex-host.exe");
        fs::copy(env!("CARGO_BIN_EXE_termplex-host"), &binary).unwrap();
        let token = random_hex();
        fs::write(root.join("token"), &token).unwrap();
        let pipe = format!("termplex-host-test-{}", random_hex());
        let child = spawn(&binary, &root, &pipe);
        Self {
            child: Some(child),
            _temp: temp,
            pipe,
            token,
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
                            self.child.as_ref().unwrap().as_raw_handle(),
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
        send(
            client,
            1,
            Message::Hello {
                token: self.token.clone(),
                protocol: 1,
                claim,
            },
        );
        let reply = read_reply(client).unwrap().expect("hello reply");
        assert_eq!(reply.header.id, 1);
        assert!(
            matches!(reply.header.message, Message::HelloOk { protocol: 1, epoch } if epoch == expected_epoch)
        );
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            child.wait().unwrap();
        }
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

fn random_hex() -> String {
    use std::fmt::Write;

    let mut bytes = [0; 32];
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    assert!(status >= 0, "Windows RNG failed");
    let mut hex = String::with_capacity(64);
    for byte in bytes {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn spawn(binary: &Path, root: &Path, pipe: &str) -> Child {
    Command::new(binary)
        .arg("--root")
        .arg(root)
        .arg("--pipe")
        .arg(pipe)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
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
