use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use crate::{proc, Result};

pub struct LineProcess {
    child: Arc<Mutex<Child>>,
    stdin: Mutex<ChildStdin>,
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
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        let stdin = Mutex::new(child.stdin.take().expect("piped stdin"));
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let child = Arc::new(Mutex::new(child));
        let reader_child = child.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                match reader.read_until(b'\n', &mut bytes) {
                    Ok(0) => break,
                    Ok(_) => on_line(String::from_utf8_lossy(&bytes).into_owned()),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        tracing::debug!(%e, "agent stdout read failed");
                        break;
                    }
                }
            }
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
            let mut reader = BufReader::new(stderr);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                match reader.read_until(b'\n', &mut bytes) {
                    Ok(0) => break,
                    Ok(_) => {
                        tracing::debug!(line = %String::from_utf8_lossy(&bytes).trim_end(), "agent stderr")
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        Ok(Self { child, stdin, pid })
    }

    pub fn write_line(&self, line: &str) -> Result<()> {
        let mut stdin = self.stdin.lock().unwrap();
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn kill_tree(&mut self) {
        if matches!(self.child.lock().unwrap().try_wait(), Ok(Some(_))) {
            return;
        }
        #[cfg(windows)]
        let tree_killed = match proc::cmd("taskkill")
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
        let tree_killed = false;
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
