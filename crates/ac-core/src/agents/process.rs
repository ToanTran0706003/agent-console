use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex, PoisonError, TryLockError,
    },
    thread,
    time::{Duration, Instant},
};

use super::UNSENT;
use crate::{proc, CoreError, Result};

const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

/// How long a caller waits to hear what became of a line it gave the writer thread (a pipe nobody reads blocks it).
const WRITE_WAIT: Duration = Duration::from_secs(30);

/// How long `kill_tree` waits for the ended agent to be reaped: a child that does not end in time is left to its job
/// object, which ends it when the handle is dropped (S-RS-6).
pub const KILL_WAIT: Duration = Duration::from_secs(5);

/// How often the waiter asks whether the agent's own process has ended (S-RS-8).
pub const EXIT_POLL: Duration = Duration::from_millis(100);
/// How long the waiter waits for the end of stdout once the agent's process has ended, before it ends the job: a
/// program the agent started may keep the pipe open (S-RS-8).
pub const EXIT_DRAIN: Duration = Duration::from_secs(2);

/// S-CH-8: how much of what an agent wrote on stderr its failed exit shows.
pub const STDERR_TAIL_MAX_CHARS: usize = 8192;

/// The last STDERR_TAIL_MAX_CHARS characters of what the process wrote on stderr, whole lines where it can.
#[derive(Default)]
pub struct StderrTail(String);

impl StderrTail {
    pub fn push(&mut self, line: &str) {
        self.0.push_str(line.trim_end_matches(['\r', '\n']));
        self.0.push('\n');
        let excess = self.0.chars().count().saturating_sub(STDERR_TAIL_MAX_CHARS);
        if excess == 0 {
            return;
        }
        let cut = self.0.char_indices().nth(excess).map_or(0, |(at, _)| at);
        // from the next whole line, unless that would drop the last line too: then its end
        let start = if self.0[..cut].ends_with('\n') {
            cut
        } else {
            self.0[cut..]
                .find('\n')
                .map(|n| cut + n + 1)
                .filter(|&next| next < self.0.len())
                .unwrap_or(cut)
        };
        self.0.drain(..start);
    }

    /// `None` when empty.
    pub fn text(&self) -> Option<String> {
        let text = self.0.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

/// Ends an agent's process tree from outside the lock that holds its handle (S-RS-6): `LineProcess::killer`.
#[derive(Clone)]
pub struct ProcessKiller {
    child: Arc<Mutex<Child>>,
    pid: u32,
    ended_by_app: Arc<AtomicBool>,
}

impl ProcessKiller {
    /// `taskkill /T /F` on the agent, then `Child::kill`; waits for it at most `KILL_WAIT`. A root that has ended already
    /// is left alone: what it started ends with its job when the handle is dropped. The `Child` kept here holds the
    /// process handle, so the pid cannot name another process meanwhile.
    pub fn kill_tree(&self) {
        if wait_bounded(&self.child, Duration::ZERO).is_some() {
            return;
        }
        self.ended_by_app.store(true, Ordering::Release);
        if !taskkill_tree(self.pid) {
            let _ = self
                .child
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .kill();
        }
        let _ = wait_bounded(&self.child, KILL_WAIT);
    }
}

/// `taskkill /T /F` on `pid` and its descendants: whether it ended them.
#[cfg(windows)]
fn taskkill_tree(pid: u32) -> bool {
    match proc::cmd("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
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
    }
}

#[cfg(not(windows))]
fn taskkill_tree(_pid: u32) -> bool {
    false
}

/// Waits at most `bound` for `child` to end, without holding its lock across the wait: its exit, or `None`.
pub(crate) fn wait_bounded(child: &Mutex<Child>, bound: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + bound;
    loop {
        match child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_wait()
        {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {}
            Err(e) => {
                tracing::debug!(%e, "agent wait failed");
                return None;
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// A line for the writer thread, and the way back to the caller that may wait for the result.
struct Job {
    line: String,
    /// Taken by whoever gets to the line first: the writer, which then writes it, or the caller that gave up waiting.
    taken: Arc<AtomicBool>,
    reply: mpsc::Sender<Result<()>>,
}

/// The writer thread of an agent's stdin, and the way to it.
pub(crate) struct LineWriter {
    tx: mpsc::Sender<Job>,
    wait: Duration,
}

/// A line on its way to the pipe: [`Pending::wait`] says what became of it.
pub struct Pending {
    rx: mpsc::Receiver<Result<()>>,
    taken: Arc<AtomicBool>,
    wait: Duration,
}

impl LineWriter {
    fn spawn(mut sink: impl Write + Send + 'static) -> Self {
        // The queue is unbounded; its size is bounded by what the user sends.
        let (tx, rx) = mpsc::channel::<Job>();
        // Detached: shutdown kills the process to break a blocked pipe write,
        // and must never wait for this thread.
        thread::spawn(move || {
            for job in rx {
                if job.taken.swap(true, Ordering::AcqRel) {
                    // its caller gave up: nothing of it is written
                    continue;
                }
                // At most once: only a failure before the first byte went out is unsent; after it the agent may have it.
                let mut sent = 0;
                let result = proc::write_counted(&mut sink, job.line.as_bytes(), &mut sent)
                    .and_then(|()| proc::write_counted(&mut sink, b"\n", &mut sent))
                    .and_then(|()| sink.flush())
                    .map_err(|e| match sent {
                        0 => CoreError::Process(format!("{UNSENT}: {e}")),
                        _ => CoreError::Process(format!("agent input write was cut short: {e}")),
                    });
                let failed = result.is_err();
                if let Err(e) = &result {
                    tracing::debug!(%e, "agent pipe write failed");
                }
                let _ = job.reply.send(result);
                if failed {
                    break;
                }
            }
        });
        Self {
            tx,
            wait: WRITE_WAIT,
        }
    }

    /// Queues a line. `Err` only when the writer is gone: the line was not queued.
    fn submit(&self, line: &str) -> Result<Pending> {
        let (reply, rx) = mpsc::channel();
        let taken = Arc::new(AtomicBool::new(false));
        self.tx
            .send(Job {
                line: line.to_owned(),
                taken: taken.clone(),
                reply,
            })
            .map_err(|_| CoreError::Process(UNSENT.into()))?;
        Ok(Pending {
            rx,
            taken,
            wait: self.wait,
        })
    }

    #[cfg(test)]
    fn with_sink(sink: impl Write + Send + 'static, wait: Duration) -> Self {
        Self {
            wait,
            ..Self::spawn(sink)
        }
    }
}

impl Pending {
    /// A timeout here transfers the still-live receipt to the background waiter.
    pub(crate) fn poll(&self, timeout: Duration) -> Option<Result<()>> {
        match self.rx.recv_timeout(timeout) {
            Ok(result) => Some(result),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) if !self.taken.swap(true, Ordering::AcqRel) => {
                Some(Err(CoreError::Process(UNSENT.into())))
            }
            Err(_) => Some(Err(CoreError::Process(
                "agent input write did not finish".into(),
            ))),
        }
    }

    pub(crate) fn cancel_unwritten(&self) -> bool {
        !self.taken.swap(true, Ordering::AcqRel)
    }

    /// What became of the line. `Err` that [`super::is_unsent`] knows: nothing of it went out (the writer was gone, the
    /// pipe failed before its first byte, or the writer never took it, and now never will). Any other `Err` may follow a
    /// partial delivery.
    pub(crate) fn wait(self) -> Result<()> {
        match self.rx.recv_timeout(self.wait) {
            Ok(result) => result,
            // No word from the writer: a line nobody took is a line nobody will write.
            Err(_) if !self.taken.swap(true, Ordering::AcqRel) => {
                Err(CoreError::Process(UNSENT.into()))
            }
            Err(_) => Err(CoreError::Process(
                "agent input write did not finish".into(),
            )),
        }
    }
}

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
    /// Shared with the exit waiter, which ends the job when something the agent started keeps its stdout open.
    job: Arc<Mutex<proc::JobGuard>>,
    stdin: LineWriter,
    pid: u32,
    /// S-CH-8: the app ended the running agent (Stop's forced end, Sleep, quit): its exit is not the agent's failure,
    /// so it carries no stderr tail.
    ended_by_app: Arc<AtomicBool>,
}

impl LineProcess {
    pub fn spawn(
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        on_line: Box<dyn FnMut(String) + Send>,
        on_exit: Box<dyn FnOnce(Option<i32>) + Send>,
    ) -> Result<LineProcess> {
        Self::spawn_removing_env(program, args, cwd, env, &[], on_line, on_exit)
    }

    /// `spawn`, with `env_remove` taken out of the child's environment once it is built (S-AC-17: `SpawnOptions.env_remove`).
    pub fn spawn_removing_env(
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        env_remove: &[String],
        on_line: Box<dyn FnMut(String) + Send>,
        on_exit: Box<dyn FnOnce(Option<i32>) + Send>,
    ) -> Result<LineProcess> {
        Self::spawn_with_tail(
            program,
            args,
            cwd,
            env,
            env_remove,
            on_line,
            Box::new(move |code, _| on_exit(code)),
        )
    }

    /// `spawn_removing_env`, and `on_exit` also gets the stderr tail (S-CH-8). The exit waits for stderr's end at most
    /// EXIT_DRAIN.
    pub fn spawn_with_tail(
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        env_remove: &[String],
        on_line: Box<dyn FnMut(String) + Send>,
        on_exit: Box<dyn FnOnce(Option<i32>, Option<String>) + Send>,
    ) -> Result<LineProcess> {
        let mut command = proc::cmd(program);
        command
            .args(args)
            .current_dir(cwd)
            .envs(env.iter().cloned());
        for name in env_remove {
            command.env_remove(name);
        }
        let mut child = command
            // after the user's environment: it does not take this back (names are not case-sensitive on Windows)
            .env(proc::NO_CWD_SEARCH, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        let job = Arc::new(Mutex::new(proc::JobGuard::new(&child)));
        let stdin = LineWriter::spawn(child.stdin.take().expect("piped stdin"));
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let child = Arc::new(Mutex::new(child));
        // Lines go out through this slot; the waiter empties it before `on_exit`, so no line comes after the exit.
        let lines = Arc::new(Mutex::new(Some(on_line)));
        let (stdout_ended, ended) = mpsc::channel::<()>();
        let (stderr_ended, stderr_end) = mpsc::channel::<()>();
        let tail = Arc::new(Mutex::new(StderrTail::default()));
        let reader_tail = tail.clone();
        let ended_by_app = Arc::new(AtomicBool::new(false));
        let waiter_ended_by_app = ended_by_app.clone();
        let reader_lines = lines.clone();
        thread::spawn(move || {
            read_lines(BufReader::new(stdout), MAX_LINE_BYTES, |line| {
                if let Some(on_line) = reader_lines
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_mut()
                {
                    on_line(line);
                }
            });
            let _ = stdout_ended.send(());
        });
        // S-RS-8: the exit is the root's, not the end of stdout, which a program the agent started may hold open.
        let waiter_child = child.clone();
        let waiter_job = job.clone();
        thread::spawn(move || {
            // Never holds the child's lock across a wait: shutdown must still be able to kill it.
            let code = loop {
                match waiter_child
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .try_wait()
                {
                    Ok(Some(status)) => break status.code(),
                    Ok(None) => {}
                    Err(e) => {
                        tracing::debug!(%e, "agent wait failed");
                        break None;
                    }
                }
                thread::sleep(EXIT_POLL);
            };
            if ended.recv_timeout(EXIT_DRAIN).is_err() {
                // Something the agent started still holds its stdout: end the job, then report the exit anyway. A
                // caller still taking a line is slow, not held: wait for it, so no line the pipe holds is lost.
                waiter_job
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .close();
                while matches!(
                    ended.recv_timeout(EXIT_DRAIN),
                    Err(RecvTimeoutError::Timeout)
                ) && matches!(lines.try_lock(), Err(TryLockError::WouldBlock))
                {}
            }
            // S-CH-8: what the agent said last on stderr; a descendant that holds the pipe delays the exit by EXIT_DRAIN
            let _ = stderr_end.recv_timeout(EXIT_DRAIN);
            let tail = if waiter_ended_by_app.load(Ordering::Acquire) {
                None
            } else {
                tail.lock().unwrap_or_else(PoisonError::into_inner).text()
            };
            lines.lock().unwrap_or_else(PoisonError::into_inner).take();
            on_exit(code, tail);
        });
        thread::spawn(move || {
            read_lines(BufReader::new(stderr), MAX_LINE_BYTES, |line| {
                // the tail is the user's to see (S-CH-8): it never goes to the log above debug
                tracing::debug!(line = %line.trim_end(), "agent stderr");
                reader_tail
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(&line);
            });
            let _ = stderr_ended.send(());
        });
        Ok(Self {
            child,
            job,
            stdin,
            pid,
            ended_by_app,
        })
    }

    /// Queues a line for the writer thread and does not wait for it: what became of it is never known.
    pub fn write_line(&self, line: &str) -> Result<()> {
        self.stdin.submit(line).map(drop)
    }

    /// Queues a line for the writer thread; the caller waits for what became of it with [`Pending::wait`], after it has
    /// let go of every lock the reader of the agent's output may need.
    pub(crate) fn submit(&self, line: &str) -> Result<Pending> {
        self.stdin.submit(line)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// What ends this process tree without the lock of the handle that owns it (S-RS-6).
    pub fn killer(&self) -> ProcessKiller {
        ProcessKiller {
            child: self.child.clone(),
            pid: self.pid,
            ended_by_app: self.ended_by_app.clone(),
        }
    }

    /// S-VM-4: what the CLI and everything it started use now; `None` once the job is closed or when none was made.
    pub fn usage(&self) -> Option<proc::JobUsage> {
        self.job
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .usage()
    }

    pub fn kill_tree(&mut self) {
        self.kill_tree_verified();
    }

    pub(crate) fn kill_tree_verified(&mut self) -> bool {
        if wait_bounded(&self.child, Duration::ZERO).is_none() {
            self.ended_by_app.store(true, Ordering::Release);
        }
        let job_closed = self
            .job
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        let tree_killed = job_closed || taskkill_tree(self.pid);
        if !tree_killed {
            let _ = self
                .child
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .kill();
        }
        // S-RS-6: bounded, and without the child's lock across the wait (the reader polls it).
        wait_bounded(&self.child, KILL_WAIT).is_some() && tree_killed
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

    /// A child of this test binary that ends after `AC_SLEEP_FIXTURE` ms (or at once without it).
    fn fixture_child(sleep_ms: Option<u64>) -> Mutex<Child> {
        let mut command = proc::cmd(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "agents::process::tests::sleep_fixture",
                "--nocapture",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(ms) = sleep_ms {
            command.env("AC_SLEEP_FIXTURE", ms.to_string());
        }
        Mutex::new(command.spawn().unwrap())
    }

    #[test]
    fn sleep_fixture() {
        if let Some(ms) = std::env::var("AC_SLEEP_FIXTURE")
            .ok()
            .and_then(|ms| ms.parse().ok())
        {
            thread::sleep(Duration::from_millis(ms));
        }
    }

    // S-RS-6: ending an agent never waits for it without a bound.
    #[test]
    fn wait_bounded_gives_up_on_a_live_child() {
        let child = fixture_child(Some(30_000));
        let started = std::time::Instant::now();
        assert!(wait_bounded(&child, Duration::from_millis(300)).is_none());
        let waited = started.elapsed();
        assert!(
            waited >= Duration::from_millis(300) && waited < Duration::from_secs(5),
            "gave up after {waited:?}"
        );
        let mut child = child.into_inner().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }

    // S-RS-6
    #[test]
    fn wait_bounded_returns_the_exit_of_an_ended_child() {
        let child = fixture_child(None);
        let status = wait_bounded(&child, Duration::from_secs(30));
        assert!(status.is_some_and(|status| status.success()), "{status:?}");
    }

    /// What a fixture's `LineProcess` reported, in the order it reported it.
    #[derive(Debug, PartialEq)]
    enum Report {
        Line(String),
        Exit(Option<i32>),
    }

    /// `LineProcess::spawn` on the fixture test `name` of this binary, run in `dir`.
    fn spawn_fixture(
        dir: &Path,
        name: &str,
        env: &[(&str, &str)],
    ) -> (LineProcess, mpsc::Receiver<Report>) {
        let exe = std::env::current_exe().unwrap();
        let args = ["--exact", name, "--nocapture"].map(String::from);
        let env: Vec<_> = env
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let (tx, rx) = mpsc::channel();
        let lines = tx.clone();
        let process = LineProcess::spawn(
            &exe,
            &args,
            dir,
            &env,
            Box::new(move |line| {
                let _ = lines.send(Report::Line(line));
            }),
            Box::new(move |code| {
                let _ = tx.send(Report::Exit(code));
            }),
        )
        .unwrap();
        (process, rx)
    }

    /// Starts a program of its own that keeps this process's stdout open for `AC_ORPHAN_FIXTURE` ms, says its pid and
    /// ends at once: a CLI that leaves something it started behind.
    #[test]
    // The fixture must exit without waiting: the program it leaves behind is the point.
    #[allow(clippy::zombie_processes)]
    fn orphan_stdout_fixture() {
        if let Some(ms) = std::env::var_os("AC_ORPHAN_FIXTURE") {
            let holder = proc::cmd(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "agents::process::tests::sleep_fixture",
                    "--nocapture",
                ])
                .env("AC_SLEEP_FIXTURE", ms)
                .spawn()
                .unwrap();
            println!("\nholder={}", holder.id());
        }
    }

    // S-RS-8: the exit is noticed within 3 s although a program the CLI started keeps its stdout open; that program is
    // ended with the job.
    #[cfg(windows)]
    #[test]
    fn exit_is_seen_when_a_descendant_keeps_stdout_open() {
        let dir = crate::testing::temp_dir();
        let (_process, reports) = spawn_fixture(
            dir.path(),
            "agents::process::tests::orphan_stdout_fixture",
            &[("AC_ORPHAN_FIXTURE", "30000")],
        );
        // the fixture says its holder's pid and ends: from then on the exit is due
        let mut holder = None;
        let (code, took) = loop {
            match reports.recv_timeout(Duration::from_secs(45)) {
                Ok(Report::Line(line)) => {
                    if let Some(pid) = line.trim().strip_prefix("holder=") {
                        holder = Some((
                            crate::testing::running_process(pid.parse().unwrap()),
                            Instant::now(),
                        ));
                    }
                }
                Ok(Report::Exit(code)) => {
                    let (_, said) = holder.as_ref().expect("the fixture said its holder");
                    break (code, said.elapsed());
                }
                Err(error) => panic!("no exit: {error}"),
            }
        };
        assert!(
            took <= Duration::from_secs(3),
            "the exit was seen {took:?} after it"
        );
        assert_eq!(code, Some(0));
        crate::testing::wait_for_process_exit(&holder.unwrap().0);
    }

    // S-RS-8 guard: what the CLI wrote before it ended reaches the caller before its exit (a 1 MiB line keeps the pipe
    // full when the process ends), and nothing comes after the exit.
    #[test]
    fn lines_before_exit_are_delivered_before_on_exit() {
        let dir = crate::testing::temp_dir();
        let (_process, reports) = spawn_fixture(
            dir.path(),
            "agents::process::tests::line_fixture",
            &[("AC_LINE_FIXTURE", "1")],
        );
        let mut valid = false;
        loop {
            match reports.recv_timeout(Duration::from_secs(30)) {
                Ok(Report::Line(line)) => valid |= line == "valid\n",
                Ok(Report::Exit(_)) => break,
                Err(error) => panic!("no exit: {error}"),
            }
        }
        assert!(valid, "the last line came after the exit or not at all");
        assert!(
            reports.recv_timeout(Duration::from_millis(300)).is_err(),
            "something came after the exit"
        );
    }

    // S-RS-8 guard: one exit, also for a process ended while the waiter watches it.
    #[test]
    fn on_exit_runs_once() {
        let dir = crate::testing::temp_dir();
        let (process, reports) = spawn_fixture(
            dir.path(),
            "agents::process::tests::sleep_fixture",
            &[("AC_SLEEP_FIXTURE", "30000")],
        );
        drop(process);
        let exits = std::iter::from_fn(|| reports.recv_timeout(Duration::from_secs(10)).ok())
            .filter(|report| matches!(report, Report::Exit(_)))
            .count();
        assert_eq!(exits, 1);
    }

    // S-RS-8 guard: a caller that takes longer than both waits over one line while the CLI ends still gets every line
    // the pipe holds before the exit: a slow caller is not a held pipe.
    #[test]
    fn a_slow_caller_gets_every_line_before_the_exit() {
        let dir = crate::testing::temp_dir();
        let exe = std::env::current_exe().unwrap();
        let args = [
            "--exact",
            "agents::process::tests::sleep_fixture",
            "--nocapture",
        ]
        .map(String::from);
        let (tx, reports) = mpsc::channel();
        let lines = tx.clone();
        let mut first = true;
        let _process = LineProcess::spawn(
            &exe,
            &args,
            dir.path(),
            &[],
            Box::new(move |line| {
                // the fixture writes all it has and ends while its first line is being taken
                if std::mem::take(&mut first) {
                    thread::sleep(EXIT_DRAIN * 2 + Duration::from_secs(1));
                }
                let _ = lines.send(Report::Line(line));
            }),
            Box::new(move |code| {
                let _ = tx.send(Report::Exit(code));
            }),
        )
        .unwrap();
        let mut seen = Vec::new();
        loop {
            match reports.recv_timeout(Duration::from_secs(30)) {
                Ok(Report::Line(line)) => seen.push(line),
                Ok(Report::Exit(_)) => break,
                Err(error) => panic!("no exit: {error}"),
            }
        }
        // libtest's summary is the last line the fixture writes
        assert!(
            seen.iter().any(|line| line.starts_with("test result:")),
            "lines before the exit: {seen:?}"
        );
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
        let dir = crate::testing::temp_dir();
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

    /// A pipe that refuses its `fail_at`-th write call (`write_all` of one piece is one call).
    struct FailingSink {
        calls: usize,
        fail_at: usize,
        wrote: Arc<Mutex<Vec<u8>>>,
    }
    impl Write for FailingSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.calls += 1;
            if self.calls == self.fail_at {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "pretend pipe closed",
                ));
            }
            self.wrote.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn writer_failing_at(fail_at: usize) -> (LineWriter, Arc<Mutex<Vec<u8>>>) {
        let wrote = Arc::new(Mutex::new(Vec::new()));
        let sink = FailingSink {
            calls: 0,
            fail_at,
            wrote: wrote.clone(),
        };
        (LineWriter::with_sink(sink, Duration::from_secs(10)), wrote)
    }

    // S-UB-5: the reply of the writer thread is the real result of the write.
    #[test]
    fn a_line_the_writer_wrote_is_reported_written() {
        let (writer, wrote) = writer_failing_at(0);
        writer.submit("task").unwrap().wait().unwrap();
        assert_eq!(*wrote.lock().unwrap(), b"task\n");
    }

    // S-UB-5: an injected writer that fails: the caller is told, and it is told that nothing went out.
    #[test]
    fn a_line_the_pipe_refuses_is_reported_unsent() {
        let (writer, wrote) = writer_failing_at(1);
        let error = writer.submit("task").unwrap().wait().unwrap_err();
        assert!(super::super::is_unsent(&error), "{error}");
        assert!(wrote.lock().unwrap().is_empty());
        // the writer ended with the failed write: the next line is refused at the door, with the closed-input text
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match writer.submit("again") {
                Err(CoreError::Process(text)) => {
                    assert_eq!(text, UNSENT);
                    break;
                }
                Err(error) => panic!("{error}"),
                Ok(_) => {
                    assert!(std::time::Instant::now() < deadline, "writer did not end");
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }

    // S-UB-5: a failure after the whole line went out may have delivered it: that stays uncertain.
    #[test]
    fn a_line_cut_after_its_text_is_not_reported_unsent() {
        let (writer, wrote) = writer_failing_at(2);
        let error = writer.submit("task").unwrap().wait().unwrap_err();
        assert!(!super::super::is_unsent(&error), "{error}");
        assert_eq!(*wrote.lock().unwrap(), b"task");
    }

    /// A pipe that takes `take` bytes of the first write call, then refuses the next one.
    struct PartialSink {
        take: usize,
        wrote: Arc<Mutex<Vec<u8>>>,
    }
    impl Write for PartialSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let mut wrote = self.wrote.lock().unwrap();
            if !wrote.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "pretend pipe closed",
                ));
            }
            let n = self.take.min(buf.len());
            wrote.extend_from_slice(&buf[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // S-UB-5 (at most once): part of the JSON went out before the pipe failed: the agent may have it, so it is not unsent.
    #[test]
    fn a_line_cut_inside_its_text_is_not_reported_unsent() {
        let wrote = Arc::new(Mutex::new(Vec::new()));
        let sink = PartialSink {
            take: 3,
            wrote: wrote.clone(),
        };
        let writer = LineWriter::with_sink(sink, Duration::from_secs(10));
        let error = writer.submit("{\"task\":1}").unwrap().wait().unwrap_err();
        assert!(!super::super::is_unsent(&error), "{error}");
        assert_eq!(*wrote.lock().unwrap(), b"{\"t");
    }

    /// A pipe whose first write call waits for `release`, and that keeps all it is given.
    struct GatedSink {
        release: Option<mpsc::Receiver<()>>,
        wrote: Arc<Mutex<Vec<u8>>>,
    }
    impl Write for GatedSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if let Some(release) = self.release.take() {
                release.recv().unwrap();
            }
            self.wrote.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // S-UB-5: the real writer is busy with a line; the next line's caller gives up (unsent), and the writer, once free,
    // never writes it.
    #[test]
    fn a_line_its_caller_gave_up_is_never_written_by_the_real_writer() {
        let wrote = Arc::new(Mutex::new(Vec::new()));
        let (release, gate) = mpsc::channel();
        let sink = GatedSink {
            release: Some(gate),
            wrote: wrote.clone(),
        };
        let writer = LineWriter::with_sink(sink, Duration::from_millis(100));
        let first = writer.submit("first").unwrap();
        let error = writer.submit("second").unwrap().wait().unwrap_err();
        assert!(super::super::is_unsent(&error), "{error}");
        release.send(()).unwrap();
        let third = writer.submit("third").unwrap();
        first
            .rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        third
            .rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        assert_eq!(
            String::from_utf8(wrote.lock().unwrap().clone()).unwrap(),
            "first
third
",
            "the writer wrote a line whose caller was told it was not sent"
        );
    }

    // S-CH-8: what a failed agent printed is kept within its bound, from a whole line where it can, ending with the
    // last line it printed, whole.
    #[test]
    fn stderr_tail_keeps_the_last_8192_characters() {
        let mut tail = StderrTail::default();
        assert_eq!(tail.text(), None);
        // 20 KB of lines, with a character of two bytes in each, as a CLI on Windows writes them
        let lines: Vec<String> = (0..200)
            .map(|n| format!("dòng {n:03} {}\r\n", "x".repeat(90)))
            .collect();
        for line in &lines {
            tail.push(line);
        }
        let text = tail.text().expect("a tail");
        let chars = text.chars().count();
        assert!(
            (STDERR_TAIL_MAX_CHARS - 200..=STDERR_TAIL_MAX_CHARS).contains(&chars),
            "{chars} characters"
        );
        assert!(
            text.ends_with(lines.last().unwrap().trim_end()),
            "it ends with the last line, whole: {:?}",
            text.lines().last()
        );
        assert!(text.starts_with("dòng "), "it starts at a whole line");
        // one line longer than the bound keeps its end
        let mut long = StderrTail::default();
        long.push("first\n");
        long.push(&format!("{}END\n", "y".repeat(20_000)));
        let text = long.text().unwrap();
        assert!(text.chars().count() <= STDERR_TAIL_MAX_CHARS);
        assert!(
            text.ends_with("yEND") && !text.contains("first"),
            "{}",
            &text[..20]
        );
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
        let dir = crate::testing::temp_dir();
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
        let descendant = crate::testing::running_process(pid);
        drop(process);
        crate::testing::wait_for_process_exit(&descendant);
    }
}
