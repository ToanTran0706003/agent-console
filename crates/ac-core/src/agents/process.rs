use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

use crate::{proc, CoreError, Result};

const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

fn read_lines(mut reader: impl BufRead, cap: usize, mut on_line: impl FnMut(String)) {
    let mut bytes = Vec::new();
    let mut oversized = false;
    let mut warned = false;
    loop {
        let chunk = match reader.fill_buf() {
            Ok([]) => {
                if !oversized && !bytes.is_empty() {
                    on_line(String::from_utf8_lossy(&bytes).into_owned());
                }
                break;
            }
            Ok(chunk) => chunk,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                tracing::debug!(%e, "agent pipe read failed");
                break;
            }
        };
        let newline = chunk.iter().position(|b| *b == b'\n');
        let count = newline.unwrap_or(chunk.len());
        if !oversized {
            if count > cap.saturating_sub(bytes.len()) {
                oversized = true;
                bytes.clear();
                if !warned {
                    tracing::warn!(cap, "discarding oversized agent line");
                    warned = true;
                }
            } else {
                bytes.extend_from_slice(&chunk[..count]);
            }
        }
        reader.consume(count + usize::from(newline.is_some()));
        if newline.is_some() {
            if !oversized {
                let mut line = String::from_utf8_lossy(&bytes).into_owned();
                line.push('\n');
                on_line(line);
            }
            bytes.clear();
            oversized = false;
        }
    }
}

pub struct LineProcess {
    child: Arc<Mutex<Child>>,
    job: proc::JobGuard,
    stdin: mpsc::Sender<String>,
    pid: u32,
}

impl LineProcess {
    pub fn spawn(
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        mut on_line: Box<dyn FnMut(String) + Send>,
        on_exit: Box<dyn FnOnce(Option<i32>) + Send>,
    ) -> Result<LineProcess> {
        let mut child = proc::cmd(program)
            .args(args)
            .current_dir(cwd)
            .envs(env.iter().cloned())
            // after the user's environment: it does not take this back (names are not case-sensitive on Windows)
            .env(proc::NO_CWD_SEARCH, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        let job = proc::JobGuard::new(&child);
        let mut stdin = child.stdin.take().expect("piped stdin");
        // The queue is unbounded; its size is bounded by what the user sends.
        let (input_tx, input_rx) = mpsc::channel::<String>();
        // Detached: shutdown kills the process to break a blocked pipe write,
        // and must never wait for this thread.
        thread::spawn(move || {
            for line in input_rx {
                if let Err(e) = stdin
                    .write_all(line.as_bytes())
                    .and_then(|_| stdin.write_all(b"\n"))
                    .and_then(|_| stdin.flush())
                {
                    tracing::debug!(%e, "agent pipe write failed");
                    break;
                }
            }
        });
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let child = Arc::new(Mutex::new(child));
        let reader_child = child.clone();
        thread::spawn(move || {
            read_lines(BufReader::new(stdout), MAX_LINE_BYTES, &mut on_line);
            // Do not hold the child mutex across a blocking wait: a process can close
            // stdout while still alive, and shutdown must still be able to kill it.
            let code = loop {
                let mut child = reader_child.lock().unwrap();
                match child.try_wait() {
                    Ok(Some(_)) => break child.wait().ok().and_then(|s| s.code()),
                    Err(e) => {
                        tracing::debug!(%e, "agent wait failed");
                        break None;
                    }
                    Ok(None) => {}
                }
                drop(child);
                thread::sleep(Duration::from_millis(10));
            };
            on_exit(code);
        });
        thread::spawn(move || {
            read_lines(BufReader::new(stderr), MAX_LINE_BYTES, |line| {
                tracing::debug!(line = %line.trim_end(), "agent stderr");
            });
        });
        Ok(Self {
            child,
            job,
            stdin: input_tx,
            pid,
        })
    }

    pub fn write_line(&self, line: &str) -> Result<()> {
        self.stdin
            .send(line.to_owned())
            .map_err(|_| CoreError::Process("agent input is closed".into()))
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// S-VM-4: what the CLI and everything it started use now; `None` once the job is closed or when none was made.
    pub fn usage(&self) -> Option<proc::JobUsage> {
        self.job.usage()
    }

    pub fn kill_tree(&mut self) {
        let job_closed = self.job.close();
        #[cfg(windows)]
        let tree_killed = job_closed
            || match proc::cmd("taskkill")
                .args(["/T", "/F", "/PID", &self.pid.to_string()])
                .output()
            {
                Ok(output) if output.status.success() => true,
                Ok(output) => {
                    tracing::debug!(stderr = %String::from_utf8_lossy(&output.stderr), "taskkill failed; falling back to Child::kill");
                    false
                }
                Err(e) => {
                    tracing::debug!(%e, "taskkill failed; falling back to Child::kill");
                    false
                }
            };
        #[cfg(not(windows))]
        let tree_killed = job_closed;
        let mut child = self.child.lock().unwrap();
        if !tree_killed {
            let _ = child.kill();
        }
        let _ = child.wait();
    }
}

impl Drop for LineProcess {
    fn drop(&mut self) {
        self.kill_tree();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-CH-2: a fake CLI streams an unterminated oversized line before a valid one.
    #[test]
    fn capped_reader_recovers_from_a_fake_cli_without_newlines() {
        let mut child = proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "agents::process::tests::line_fixture",
                "--nocapture",
            ])
            .env("AC_LINE_FIXTURE", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = Vec::new();
        read_lines(
            BufReader::with_capacity(64, child.stdout.take().unwrap()),
            8,
            |line| {
                assert!(line.len() <= 9);
                lines.push(line);
            },
        );
        assert!(child.wait().unwrap().success());
        assert!(lines.iter().any(|line| line == "valid\n"));
    }

    #[test]
    fn line_fixture() {
        if std::env::var_os("AC_LINE_FIXTURE").is_some() {
            let mut stdout = std::io::stdout().lock();
            for _ in 0..1024 {
                stdout.write_all(&[b'x'; 1024]).unwrap();
            }
            stdout.write_all(b"\nvalid\n").unwrap();
        }
    }

    // S-TEAM-12 (M10-T27 review round 2, C): a chat agent runs in a worktree too, and its program may be npm's `codex.cmd`,
    // which runs `node` through cmd.exe, which looks in the current folder first. The user's own environment (the launch
    // settings of the agent) does not take the variable back.
    #[test]
    fn a_chat_agent_never_looks_in_its_own_folder_for_programs() {
        let exe = std::env::current_exe().unwrap();
        let args = [
            "--exact",
            "agents::process::tests::env_fixture",
            "--nocapture",
        ]
        .map(String::from);
        let dir = tempfile::tempdir().unwrap();
        // the launch settings of the user say 0 (this process may carry the variable itself: the user's own is what counts)
        let env = [
            (
                "nodefaultcurrentdirectoryinexepath".to_owned(),
                "0".to_owned(),
            ),
            ("AC_ENV_FIXTURE".to_owned(), "1".to_owned()),
        ];
        let (tx, rx) = mpsc::channel();
        let _process = LineProcess::spawn(
            &exe,
            &args,
            dir.path(),
            &env,
            Box::new(move |line| {
                let _ = tx.send(line);
            }),
            Box::new(|_| {}),
        )
        .unwrap();
        let mut lines = Vec::new();
        while let Ok(line) = rx.recv_timeout(Duration::from_secs(30)) {
            lines.push(line);
        }
        assert!(
            lines.iter().any(|line| line.trim() == "no-cwd-search=1"),
            "{lines:?}"
        );
    }

    #[test]
    fn env_fixture() {
        if std::env::var_os("AC_ENV_FIXTURE").is_some() {
            let value = std::env::var("NoDefaultCurrentDirectoryInExePath").unwrap_or_default();
            println!("\nno-cwd-search={value}");
        }
    }

    // S-CH-2: discard an oversized line and resume at the next complete line.
    #[test]
    fn line_cap_discards_oversized_lines_and_preserves_following_lines() {
        let mut lines = Vec::new();
        read_lines(
            BufReader::with_capacity(3, &b"0123456789\nvalid\n12345678\nend"[..]),
            8,
            |line| lines.push(line),
        );
        assert_eq!(lines, ["valid\n", "12345678\n", "end"]);
    }

    // S-CH-1: cleanup must still reach descendants after the CLI root exits.
    #[cfg(windows)]
    #[test]
    fn drop_ends_descendants_of_an_exited_root() {
        let dir = tempfile::tempdir().unwrap();
        let command = crate::proc::tests::tree_command(dir.path());
        let args = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let env = command
            .get_envs()
            .filter_map(|(k, v)| {
                v.map(|v| {
                    (
                        k.to_string_lossy().into_owned(),
                        v.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect::<Vec<_>>();
        let process = LineProcess::spawn(
            Path::new(command.get_program()),
            &args,
            dir.path(),
            &env,
            Box::new(|_| {}),
            Box::new(|_| {}),
        )
        .unwrap();
        crate::proc::tests::release_tree(dir.path());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !dir.path().join("pid").exists()
            || process.child.lock().unwrap().try_wait().unwrap().is_none()
        {
            assert!(
                std::time::Instant::now() < deadline,
                "fixture root did not exit"
            );
            thread::sleep(Duration::from_millis(10));
        }
        // the file can exist before its content: wait for a whole pid
        let pid: u32 = loop {
            let text = std::fs::read_to_string(dir.path().join("pid")).unwrap_or_default();
            if let Ok(pid) = text.trim().parse() {
                break pid;
            }
            assert!(std::time::Instant::now() < deadline, "no pid");
            thread::sleep(Duration::from_millis(10));
        };
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{
                GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        assert!(
            !handle.is_null(),
            "descendant is not running: {}",
            std::io::Error::last_os_error()
        );
        let is_running = || {
            let mut code = 0;
            assert_ne!(unsafe { GetExitCodeProcess(handle, &mut code) }, 0);
            code == 259
        };
        assert!(is_running(), "descendant ended before cleanup");
        drop(process);
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while is_running() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let survived = is_running();
        unsafe {
            CloseHandle(handle);
        }
        assert!(!survived, "descendant {pid} survived dropping LineProcess");
    }
}
