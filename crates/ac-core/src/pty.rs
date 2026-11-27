use crate::error::ErrorCode;
use crate::hosts::maintenance::OperationPermit;
use crate::{CoreError, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ts_rs::TS;

pub const BACKLOG_CAP: usize = 256 * 1024;

/// Keystroke writes a PTY's writer thread keeps waiting behind the one in flight (S-RS-3).
pub const INPUT_QUEUE: usize = 256;
/// A write in flight for this long means the program is not reading its input: new keys are refused at once.
pub const INPUT_STALL: Duration = Duration::from_secs(5);
/// How long a gated write waits for its turn and its write, as `agents/process.rs` does.
pub const WRITE_WAIT: Duration = Duration::from_secs(30);

const OUTPUT_INTERVAL: Duration = Duration::from_millis(16);
const OUTPUT_CAP: usize = 64 * 1024;

#[derive(Default)]
struct OutputBatch {
    last_read: Option<Instant>,
    deadline: Option<Instant>,
    pending: String,
}

impl OutputBatch {
    // The forwarder takes any batch due at `now` before pushing this read.
    fn push(&mut self, now: Instant, chunk: String) -> Option<String> {
        if self
            .last_read
            .replace(now)
            .is_none_or(|last| now.duration_since(last) >= OUTPUT_INTERVAL)
        {
            return Some(chunk);
        }

        let room = OUTPUT_CAP - self.pending.len();
        if chunk.len() < room {
            if self.pending.is_empty() {
                self.pending = chunk;
                self.deadline = Some(now + OUTPUT_INTERVAL);
            } else {
                self.pending.push_str(&chunk);
            }
            return None;
        }
        if self.pending.is_empty() {
            return Some(chunk);
        }

        let split = chunk.floor_char_boundary(room);
        self.pending.push_str(&chunk[..split]);
        let ready = self.flush();
        if split < chunk.len() {
            self.pending = chunk;
            self.pending.drain(..split);
            self.deadline = Some(if self.pending.len() >= OUTPUT_CAP {
                now
            } else {
                now + OUTPUT_INTERVAL
            });
        }
        ready
    }

    fn due(&mut self, now: Instant) -> Option<String> {
        if now >= self.deadline? {
            self.flush()
        } else {
            None
        }
    }

    fn flush(&mut self) -> Option<String> {
        self.deadline.take()?;
        Some(std::mem::take(&mut self.pending))
    }
}

fn forward_output(entry: &Entry, reads: mpsc::Receiver<(Instant, String)>) {
    use mpsc::RecvTimeoutError::{Disconnected, Timeout};

    let mut batch = OutputBatch::default();
    loop {
        let read = match batch.deadline {
            Some(deadline) => {
                reads.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => reads.recv().map_err(|_| Disconnected),
        };
        match read {
            Ok((now, chunk)) => {
                if let Some(output) = batch.due(now) {
                    entry.publish(output);
                }
                if let Some(output) = batch.push(now, chunk) {
                    entry.publish(output);
                }
            }
            Err(Timeout) => {
                if let Some(output) = batch.due(Instant::now()) {
                    entry.publish(output);
                }
            }
            Err(Disconnected) => {
                if let Some(output) = batch.flush() {
                    entry.publish(output);
                }
                break;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PtyInfo {
    pub id: String,
    pub pid: Option<u32>,
    pub started_at: String,
    pub title: Option<String>,
}

pub struct PtySpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

type BytesHook = Box<dyn Fn(&[u8]) + Send>;
type Subscriber = Box<dyn Fn(String) + Send>;

pub struct PtyHooks {
    pub on_bytes: BytesHook,
    pub on_exit: Box<dyn FnOnce(Option<i32>) + Send>,
}

impl PtyHooks {
    pub fn none() -> Self {
        Self {
            on_bytes: Box::new(|_| {}),
            on_exit: Box::new(|_| {}),
        }
    }
}

/// ConPTY opens every session with the cursor-position query `ESC[6n`, and `PtyManager::open` has already
/// answered it. A viewer that saw it would answer too (xterm.js does, for the backlog it replays as well), and the
/// second `ESC[1;1R` reaches the shell as the F3 key: PSReadLine binds it to "search for the next character typed",
/// so the first key the user types is lost. The query is at the very start of the first read.
// ponytail: a read that ends inside the 4 bytes would keep the query; ConPTY writes it with the rest of its opening burst.
fn without_startup_query(first_read: &[u8]) -> &[u8] {
    first_read.strip_prefix(b"\x1b[6n").unwrap_or(first_read)
}

/// Retains an incomplete trailing UTF-8 character until the next read.
#[derive(Default)]
pub struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut output = String::new();
        let mut consumed = 0;
        while consumed < self.pending.len() {
            match std::str::from_utf8(&self.pending[consumed..]) {
                Ok(valid) => {
                    output.push_str(valid);
                    consumed = self.pending.len();
                }
                Err(error) => {
                    let valid_end = consumed + error.valid_up_to();
                    output
                        .push_str(std::str::from_utf8(&self.pending[consumed..valid_end]).unwrap());
                    consumed = valid_end;
                    match error.error_len() {
                        Some(len) => {
                            output.push('\u{fffd}');
                            consumed += len;
                        }
                        None => break,
                    }
                }
            }
        }
        self.pending.drain(..consumed);
        output
    }

    fn finish(&mut self) -> String {
        let tail = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending.clear();
        tail
    }
}

pub struct Backlog {
    cap: usize,
    buf: String,
}

impl Backlog {
    pub fn new(cap: usize) -> Self {
        Self {
            cap,
            buf: String::new(),
        }
    }

    pub fn push(&mut self, s: &str) {
        self.buf.push_str(s);
        if self.buf.len() > self.cap {
            let mut start = self.buf.len() - self.cap;
            while !self.buf.is_char_boundary(start) {
                start += 1;
            }
            self.buf.drain(..start);
        }
    }

    pub fn snapshot(&self) -> String {
        self.buf.clone()
    }
}

/// What a PTY's writer thread is given (S-RS-3).
enum InputJob {
    /// Keys and pastes. The keys queued behind it are joined into the same write; the permits go after the write.
    Keys {
        data: String,
        permits: Vec<OperationPermit>,
    },
    /// A gated write (a team task): written at most once, and never after its caller gave up (`taken`, as the agents'
    /// `LineWriter` does).
    Gated {
        data: String,
        taken: Arc<AtomicBool>,
        reply: mpsc::Sender<Result<()>>,
    },
}

/// The way to a PTY's writer thread. The thread ends when this is dropped (the PTY exited, was killed or forgotten) and
/// its queue is empty, or after a write failed; it then drops the PTY's input.
struct Input {
    jobs: mpsc::SyncSender<InputJob>,
    /// When the write in flight started; `None` while the thread waits for work.
    busy: Arc<Mutex<Option<Instant>>>,
    /// The thread's last write failed, so it ended.
    failed: Arc<AtomicBool>,
}

impl Input {
    /// `keep` lives as long as the thread (a test keeps the program's own input open with it).
    fn spawn(sink: Box<dyn Write + Send>, keep: impl Send + 'static) -> Self {
        let (jobs, queue) = mpsc::sync_channel(INPUT_QUEUE);
        let busy = Arc::new(Mutex::new(None));
        let failed = Arc::new(AtomicBool::new(false));
        let (writing, failing) = (busy.clone(), failed.clone());
        std::thread::spawn(move || {
            let _keep = keep;
            if let Err(error) = write_input(sink, &queue, &writing) {
                failing.store(true, Ordering::Release);
                // never the keys themselves (S-UB-14)
                tracing::debug!(%error, "terminal input write failed");
            }
        });
        Self { jobs, busy, failed }
    }
}

/// The writer thread: one write at a time, with the keys queued behind it joined into the next one. Returns when the
/// queue is closed and empty, or with the error of a failed write.
fn write_input(
    mut sink: Box<dyn Write + Send>,
    queue: &mpsc::Receiver<InputJob>,
    busy: &Mutex<Option<Instant>>,
) -> std::io::Result<()> {
    let mut write = |data: &str, sent: &mut usize| {
        *busy.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let result = crate::proc::write_counted(&mut sink, data.as_bytes(), sent)
            .and_then(|()| sink.flush());
        *busy.lock().unwrap_or_else(PoisonError::into_inner) = None;
        result
    };
    let mut next = None;
    while let Some(job) = next.take().or_else(|| queue.recv().ok()) {
        match job {
            InputJob::Keys { mut data, permits } => {
                let mut held = vec![permits];
                while let Ok(job) = queue.try_recv() {
                    match job {
                        InputJob::Keys {
                            data: more,
                            permits,
                        } => {
                            data.push_str(&more);
                            held.push(permits);
                        }
                        gated => {
                            next = Some(gated);
                            break;
                        }
                    }
                }
                write(&data, &mut 0)?;
                drop(held);
            }
            InputJob::Gated { data, taken, reply } => {
                if taken.swap(true, Ordering::AcqRel) {
                    // its caller gave up: nothing of it is written
                    continue;
                }
                let mut sent = 0;
                let result = write(&data, &mut sent);
                let _ = reply.send(result.as_ref().map(|_| ()).map_err(|e| match sent {
                    0 => CoreError::Process(format!("{}: {e}", crate::agents::UNSENT)),
                    _ => CoreError::Process(format!("terminal input write was cut short: {e}")),
                }));
                result?;
            }
        }
    }
    Ok(())
}

fn stalled(key: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::PtyInputStalled,
        format!("PTY input stalled: {key}"),
    )
}

fn input_failed(key: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::PtyInputFailed,
        format!("PTY input failed: {key}"),
    )
}

fn exited(key: &str) -> CoreError {
    CoreError::coded(ErrorCode::PtyExited, format!("PTY exited: {key}"))
}

struct Entry {
    info: PtyInfo,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    /// Taken (so the writer thread ends) when the program exits.
    writer: Mutex<Option<Input>>,
    killer: Mutex<Box<dyn Child + Send + Sync>>,
    /// Kill-on-close job of the program's tree: closing it (kill, forget, app exit or crash) ends what the program
    /// left behind too.
    job: Mutex<crate::proc::JobGuard>,
    backlog: Mutex<Backlog>,
    subscriber: Mutex<Option<Subscriber>>,
    alive: AtomicBool,
}

impl Entry {
    fn publish(&self, data: String) {
        if data.is_empty() {
            return;
        }
        // Same lock order as subscribe: the snapshot and subscriber swap are atomic
        // with respect to publishing, so attachment neither loses nor repeats bytes.
        let mut backlog = self.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        backlog.push(&data);
        let subscriber = self
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drop(backlog);
        if let Some(subscriber) = subscriber.as_ref() {
            subscriber(data);
        }
    }

    fn kill(&self) -> Result<bool> {
        // The root is killed first (its exit code tells a stop from a normal exit); closing the job then ends what is
        // left, also after the program exited on its own.
        let _close_job = CloseJob(&self.job);
        if !self.alive.load(Ordering::Acquire) {
            return Ok(false);
        }
        #[cfg(windows)]
        if let Some(pid) = self.info.pid {
            let tree_killed = crate::proc::cmd("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .output()
                .is_ok_and(|output| output.status.success());
            // The child can already have exited after taskkill succeeds.
            let fallback = self
                .killer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .kill();
            if tree_killed {
                return Ok(true);
            }
            return fallback.map(|()| true).map_err(CoreError::from);
        }
        self.killer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .kill()?;
        Ok(true)
    }
}

struct CloseJob<'a>(&'a Mutex<crate::proc::JobGuard>);

impl Drop for CloseJob<'_> {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
    }
}

enum Slot {
    Starting(Arc<()>),
    Ready(Arc<Entry>),
}

impl Slot {
    fn entry(&self) -> Option<&Arc<Entry>> {
        match self {
            Self::Starting(_) => None,
            Self::Ready(entry) => Some(entry),
        }
    }

    fn active(&self) -> bool {
        self.entry()
            .is_none_or(|entry| entry.alive.load(Ordering::Acquire))
    }
}

// Remove only our own reservation on spawn failure or cancellation. A newer
// open after forget must never be removed or overwritten by this operation.
pub(crate) struct Reservation<'a> {
    manager: &'a PtyManager,
    key: &'a str,
    token: Arc<()>,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut entries = self
            .manager
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if matches!(entries.get(self.key), Some(Slot::Starting(token)) if Arc::ptr_eq(token, &self.token))
        {
            entries.remove(self.key);
        }
    }
}

pub struct PtyManager {
    entries: Mutex<HashMap<String, Slot>>,
    settings: Option<Arc<crate::settings::SettingsService>>,
    #[cfg(test)]
    pub(crate) before_spawn: Mutex<Option<SpawnHook>>,
    #[cfg(test)]
    pub(crate) before_kill: Mutex<Option<SpawnHook>>,
    /// Test seams: this manager's [`INPUT_STALL`] and [`WRITE_WAIT`].
    #[cfg(test)]
    pub(crate) input_stall: Mutex<Duration>,
    #[cfg(test)]
    pub(crate) write_wait: Mutex<Duration>,
}

#[cfg(test)]
type SpawnHook = Box<dyn FnOnce(&str) + Send>;

impl PtyManager {
    pub fn new() -> Arc<PtyManager> {
        Arc::new(Self {
            entries: Mutex::new(HashMap::new()),
            settings: None,
            #[cfg(test)]
            before_spawn: Mutex::new(None),
            #[cfg(test)]
            before_kill: Mutex::new(None),
            #[cfg(test)]
            input_stall: Mutex::new(INPUT_STALL),
            #[cfg(test)]
            write_wait: Mutex::new(WRITE_WAIT),
        })
    }

    pub fn with_settings(settings: Arc<crate::settings::SettingsService>) -> Arc<Self> {
        Arc::new(Self {
            entries: Mutex::new(HashMap::new()),
            settings: Some(settings),
            #[cfg(test)]
            before_spawn: Mutex::new(None),
            #[cfg(test)]
            before_kill: Mutex::new(None),
            #[cfg(test)]
            input_stall: Mutex::new(INPUT_STALL),
            #[cfg(test)]
            write_wait: Mutex::new(WRITE_WAIT),
        })
    }

    pub fn open(&self, key: &str, spec: PtySpec, hooks: PtyHooks) -> Result<()> {
        self.open_checked(key, spec, hooks, None, &|| Ok(()))
    }

    pub(crate) fn reserve_restore<'a>(&'a self, key: &'a str) -> Result<Reservation<'a>> {
        let limit = self
            .settings
            .as_ref()
            .map(|settings| settings.get().map(|s| s.terminal.max_terminals))
            .transpose()?
            .unwrap_or(256);
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.get(key).is_some_and(Slot::active) {
            return Err(CoreError::coded(
                ErrorCode::PtyAlreadyAlive,
                format!("PTY already alive: {key}"),
            ));
        }
        if entries.values().filter(|slot| slot.active()).count() >= usize::from(limit) {
            return Err(CoreError::coded(ErrorCode::TerminalLimit, format!("Too many terminals open (limit {limit}). Close one or raise the limit in Settings.")));
        }
        let reservation = Reservation {
            manager: self,
            key,
            token: Arc::new(()),
        };
        entries.insert(key.to_owned(), Slot::Starting(reservation.token.clone()));
        drop(entries);
        Ok(reservation)
    }

    pub(crate) fn open_checked(
        &self,
        key: &str,
        spec: PtySpec,
        hooks: PtyHooks,
        reserved: Option<Reservation<'_>>,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        let reservation = match reserved {
            Some(reservation) => reservation,
            None => self.reserve_restore(key)?,
        };
        let pair = native_pty_system()
            .openpty(size(spec.cols, spec.rows))
            .map_err(pty_error)?;
        let mut reader = pair.master.try_clone_reader().map_err(pty_error)?;
        let writer = pair.master.take_writer().map_err(pty_error)?;
        // portable-pty enables INHERIT_CURSOR: ConPTY requests the initial cursor
        // position (CSI 6 n) even when no UI is attached yet. The reader thread keeps
        // that query out of what a viewer sees: the reply belongs to this write alone.
        #[cfg(windows)]
        let writer = {
            let mut writer = writer;
            writer.write_all(b"\x1b[1;1R")?;
            writer
        };
        let mut command = CommandBuilder::new(&spec.program);
        command.args(&spec.args);
        command.cwd(&spec.cwd);
        for (name, value) in &spec.env {
            command.env(name, value);
        }
        command.env("TERM", "xterm-256color");
        #[cfg(test)]
        {
            let hook = self.before_spawn.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(key);
            }
        }
        valid()?;
        let child = pair.slave.spawn_command(command).map_err(pty_error)?;
        drop(pair.slave);
        #[cfg(windows)]
        let job = child
            .as_raw_handle()
            .map(crate::proc::JobGuard::from_handle)
            .unwrap_or_default();
        #[cfg(not(windows))]
        let job = crate::proc::JobGuard::default();
        let entry = Arc::new(Entry {
            info: PtyInfo {
                id: key.into(),
                pid: child.process_id(),
                started_at: chrono::Utc::now().to_rfc3339(),
                title: Some(spec.program),
            },
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(Some(Input::spawn(writer, ()))),
            killer: Mutex::new(child),
            job: Mutex::new(job),
            backlog: Mutex::new(Backlog::new(BACKLOG_CAP)),
            subscriber: Mutex::new(None),
            alive: AtomicBool::new(true),
        });
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(entries.get(key), Some(Slot::Starting(token)) if Arc::ptr_eq(token, &reservation.token))
        {
            drop(entries);
            entry.kill()?;
            let _ = entry
                .killer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .wait();
            return Err(CoreError::coded(
                ErrorCode::PtyStartCancelled,
                format!("PTY start cancelled: {key}"),
            ));
        }
        entries.insert(key.to_owned(), Slot::Ready(entry.clone()));
        drop(entries);
        // ConPTY may keep the output pipe open until ClosePseudoConsole. Wait
        // separately so closing the master can run while the reader drains output.
        let waiting = entry.clone();
        let waiter = std::thread::spawn(move || {
            // Keep access to the original Child for the kill fallback. In 0.9,
            // WinChildKiller::kill incorrectly reports successful termination as
            // an error; the original WinChild::kill avoids that cloned-killer bug.
            let status = loop {
                let mut child = waiting
                    .killer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                match child.try_wait() {
                    Ok(Some(_)) => break child.wait(),
                    Err(error) => break Err(error),
                    Ok(None) => {}
                }
                drop(child);
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            let master = waiting
                .master
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            drop(master);
            waiting
                .writer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            status
        });
        std::thread::spawn(move || {
            std::thread::scope(|scope| {
                // Limit read-ahead when the subscriber is slow.
                // ponytail: a subscriber stuck inside its callback stalls the reader (and so `on_exit`), exactly as the
                // direct publish did before batching; the subscriber is a non-blocking Tauri channel send.
                let (send, reads) = mpsc::sync_channel(16);
                let output_entry = &entry;
                let forwarder = scope.spawn(move || forward_output(output_entry, reads));
                let mut utf8 = Utf8Stream::default();
                let mut buffer = [0; 8 * 1024];
                let mut first_read = cfg!(windows);
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(len) => {
                            let now = Instant::now();
                            (hooks.on_bytes)(&buffer[..len]);
                            let mut bytes = &buffer[..len];
                            if std::mem::take(&mut first_read) {
                                bytes = without_startup_query(bytes);
                            }
                            let chunk = utf8.push(bytes);
                            if !chunk.is_empty() {
                                let _ = send.send((now, chunk));
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                let tail = utf8.finish();
                if !tail.is_empty() {
                    let _ = send.send((Instant::now(), tail));
                }
                drop(send);
                let _ = forwarder.join();
            });
            let code = waiter
                .join()
                .ok()
                .and_then(std::result::Result::ok)
                .map(|status| status.exit_code() as i32);
            entry.alive.store(false, Ordering::Release);
            (hooks.on_exit)(code);
        });
        Ok(())
    }

    pub fn subscribe(&self, key: &str, on_data: Box<dyn Fn(String) + Send>) -> Result<String> {
        let entry = self.entry(key)?;
        let backlog = entry.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        *entry
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(on_data);
        Ok(backlog.snapshot())
    }

    /// Gives `on_data` the backlog and then the live output, in that order, with no gap and no repeat: output that
    /// arrives while the backlog is being handed over waits for it.
    pub fn watch(&self, key: &str, on_data: Box<dyn Fn(String) + Send>) -> Result<()> {
        let sink = Arc::new(Mutex::new(on_data));
        let backlog_turn = sink.lock().unwrap_or_else(PoisonError::into_inner);
        let live = sink.clone();
        let backlog = self.subscribe(
            key,
            Box::new(move |data| (live.lock().unwrap_or_else(PoisonError::into_inner))(data)),
        )?;
        if !backlog.is_empty() {
            backlog_turn(backlog);
        }
        Ok(())
    }

    /// Keys and pastes (S-RS-3): handed to the PTY's writer thread, never waiting for the pipe. Keys refused here never
    /// reach the terminal: [pty_exited] / [pty_not_found]; [pty_input_stalled] while the write in flight is older than
    /// [`INPUT_STALL`] or the queue is full; [pty_input_failed] after the thread's last write failed.
    pub fn write(&self, key: &str, data: &str) -> Result<()> {
        self.write_keys(key, data, Vec::new())
    }

    /// [`Self::write`] with the host permits the write needs: they are let go after the write itself, as before S-RS-3.
    pub(crate) fn write_keys(
        &self,
        key: &str,
        data: &str,
        permits: Vec<OperationPermit>,
    ) -> Result<()> {
        let entry = self.entry(key)?;
        let input = entry.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let input = input
            .as_ref()
            .filter(|_| entry.alive.load(Ordering::Acquire))
            .ok_or_else(|| exited(key))?;
        if input.failed.load(Ordering::Acquire) {
            return Err(input_failed(key));
        }
        let stall = self.input_stall();
        if input
            .busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|since| since.elapsed() >= stall)
        {
            return Err(stalled(key));
        }
        input
            .jobs
            .try_send(InputJob::Keys {
                data: data.to_owned(),
                permits,
            })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => stalled(key),
                mpsc::TrySendError::Disconnected(_) => input_failed(key),
            })
    }

    /// Refusals before the gate (no writer, the program ended) have not handed any bytes off. After the gate, an `Err`
    /// that `agents::is_unsent` knows put no byte in the terminal; any other may follow a partial write. The write
    /// waits its turn behind the keys before it, at most [`WRITE_WAIT`]; one its caller gave up on is never written.
    pub(crate) fn write_gated(
        &self,
        key: &str,
        data: &str,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        let jobs = {
            let entry = self.entry(key)?;
            let input = entry.writer.lock().unwrap_or_else(PoisonError::into_inner);
            input
                .as_ref()
                .filter(|_| entry.alive.load(Ordering::Acquire))
                .ok_or_else(|| exited(key))?
                .jobs
                .clone()
        };
        gate()?;
        let (reply, answer) = mpsc::channel();
        let taken = Arc::new(AtomicBool::new(false));
        let queued = jobs.try_send(InputJob::Gated {
            data: data.to_owned(),
            taken: taken.clone(),
            reply,
        });
        // the thread may end once the PTY's own sender is gone
        drop(jobs);
        if queued.is_err() {
            return Err(CoreError::Process(format!(
                "{}: the terminal is not taking input",
                crate::agents::UNSENT
            )));
        }
        match answer.recv_timeout(self.write_wait()) {
            Ok(result) => result,
            // nobody took it, so nobody will write it
            Err(_) if !taken.swap(true, Ordering::AcqRel) => {
                Err(CoreError::Process(crate::agents::UNSENT.into()))
            }
            Err(_) => Err(CoreError::Process(
                "terminal input write did not finish".into(),
            )),
        }
    }

    #[cfg(test)]
    fn input_stall(&self) -> Duration {
        *self.input_stall.lock().unwrap()
    }
    #[cfg(not(test))]
    fn input_stall(&self) -> Duration {
        INPUT_STALL
    }
    #[cfg(test)]
    fn write_wait(&self) -> Duration {
        *self.write_wait.lock().unwrap()
    }
    #[cfg(not(test))]
    fn write_wait(&self) -> Duration {
        WRITE_WAIT
    }

    /// Stops the PTY's writer thread: the next write fails at once (S-UB-14).
    #[cfg(test)]
    pub(crate) fn close_writer_for_test(&self, key: &str) -> Result<()> {
        self.entry(key)?.writer.lock().unwrap().take();
        Ok(())
    }

    /// The PTY's keys go to `sink` from now on; the program's own input stays open, unused, while this writer lives.
    #[cfg(test)]
    pub(crate) fn writer_for_test(&self, key: &str, sink: Box<dyn Write + Send>) {
        let entry = self.entry(key).unwrap();
        let mut input = entry.writer.lock().unwrap();
        let own = input.take();
        *input = Some(Input::spawn(sink, own));
    }

    pub fn resize(&self, key: &str, cols: u16, rows: u16) -> Result<()> {
        let entry = self.entry(key)?;
        let master = entry.master.lock().unwrap_or_else(PoisonError::into_inner);
        master
            .as_ref()
            .ok_or_else(|| CoreError::coded(ErrorCode::PtyExited, format!("PTY exited: {key}")))?
            .resize(size(cols, rows))
            .map_err(pty_error)
    }

    pub fn kill(&self, key: &str) -> Result<()> {
        self.kill_if_alive(key).map(|_| ())
    }

    /// Whether this call requested termination of a live PTY.
    pub(crate) fn kill_if_alive(&self, key: &str) -> Result<bool> {
        self.entry(key)?.kill()
    }

    pub fn list(&self) -> Vec<PtyInfo> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let mut infos: Vec<_> = entries
            .values()
            .filter_map(Slot::entry)
            .filter(|entry| entry.alive.load(Ordering::Acquire))
            .map(|entry| entry.info.clone())
            .collect();
        infos.sort_by(|a, b| a.id.cmp(&b.id));
        infos
    }

    /// Discard a closed terminal's backlog, subscriber and process handles. The slot goes under the registry lock and the
    /// process tree is killed after it is let go (`taskkill` takes a moment): every other terminal keeps answering
    /// (S-RS-10).
    pub fn forget(&self, key: &str) -> Result<()> {
        let removed = self
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
        #[cfg(test)]
        {
            let hook = self.before_kill.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(key);
            }
        }
        // ponytail: a kill that fails leaves no slot to try again from (it kept the slot before S-RS-10); put it back
        // if a kill ever fails in practice (taskkill and TerminateProcess both refused).
        if let Some(entry) = removed.as_ref().and_then(Slot::entry) {
            entry.kill()?;
        }
        Ok(())
    }

    /// Whether the key has a terminal at all, running or ended.
    #[cfg(test)]
    pub(crate) fn has(&self, key: &str) -> bool {
        self.entry(key).is_ok()
    }

    pub fn is_alive(&self, key: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .and_then(Slot::entry)
            .is_some_and(|entry| entry.alive.load(Ordering::Acquire))
    }

    /// What each live terminal's whole process tree uses now, by terminal key (S-VM-4). A terminal that ended, or
    /// whose program is in no job, is not listed. The registry lock is held to copy the list only, never across a
    /// reading of a job.
    pub(crate) fn usage_all(&self) -> Vec<(String, crate::proc::JobUsage)> {
        self.usage_with_unknown().0
    }

    pub(crate) fn usage_with_unknown(&self) -> (Vec<(String, crate::proc::JobUsage)>, Vec<String>) {
        let live: Vec<_> = {
            let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            entries
                .iter()
                .filter_map(|(key, slot)| Some((key.clone(), slot.entry()?.clone())))
                .collect()
        };
        let mut unknown = Vec::new();
        let rows = live
            .into_iter()
            .filter(|(_, entry)| entry.alive.load(Ordering::Acquire))
            .filter_map(|(key, entry)| {
                let usage = match entry.job.try_lock() {
                    Ok(job) => job.usage(),
                    Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner().usage(),
                    Err(std::sync::TryLockError::WouldBlock) => None,
                };
                match usage {
                    Some(usage) => Some((key, usage)),
                    None => {
                        unknown.push(key);
                        None
                    }
                }
            })
            .collect();
        (rows, unknown)
    }

    pub fn kill_all(&self) {
        let entries: Vec<_> = {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            entries.retain(|_, slot| matches!(slot, Slot::Ready(_)));
            entries.values().filter_map(Slot::entry).cloned().collect()
        };
        for entry in entries {
            if let Err(error) = entry.kill() {
                tracing::warn!(%error, "cannot kill PTY during shutdown");
            }
        }
    }

    fn entry(&self, key: &str) -> Result<Arc<Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .and_then(Slot::entry)
            .cloned()
            .ok_or_else(|| {
                CoreError::coded(ErrorCode::PtyNotFound, format!("not found: PTY: {key}"))
            })
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        self.kill_all();
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn pty_error(error: impl std::fmt::Display) -> CoreError {
    CoreError::Process(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-GL-13
    #[test]
    fn missing_pty_has_specific_ipc_code() {
        let error = PtyManager::new().write("missing", "").unwrap_err();
        assert_eq!(
            crate::error::ipc_error(&error),
            "[pty_not_found] not found: PTY: missing"
        );
    }

    // S-TM-5
    #[test]
    fn burst_coalesces_into_one_chunk() {
        let start = Instant::now();
        let mut batch = OutputBatch::default();
        let mut output = Vec::new();
        for i in 0..100 {
            output.extend(batch.push(start + Duration::from_micros(i * 50), "x".into()));
        }
        assert!(output.len() <= 2, "burst emitted {} chunks", output.len());
        assert!(batch.due(start + OUTPUT_INTERVAL).is_none());
        output.extend(batch.due(start + OUTPUT_INTERVAL + Duration::from_micros(50)));
        assert_eq!(output, ["x".to_string(), "x".repeat(99)]);
    }

    // S-TM-5
    #[test]
    fn first_chunk_after_idle_flushes_at_once() {
        let start = Instant::now();
        let mut batch = OutputBatch::default();
        let second = start + Duration::from_millis(1);
        assert_eq!(batch.push(start, "a".into()).as_deref(), Some("a"));
        assert_eq!(
            batch.push(second, "b".into()),
            None,
            "nearby read must wait"
        );
        let idle = second + OUTPUT_INTERVAL;
        assert_eq!(batch.due(idle).as_deref(), Some("b"));
        assert_eq!(batch.push(idle, "c".into()).as_deref(), Some("c"));
    }

    // S-TM-5
    #[test]
    fn chunk_never_exceeds_64k() {
        let start = Instant::now();
        for last in ["xx", "🙂"] {
            let mut batch = OutputBatch::default();
            let mut output = Vec::new();
            output.extend(batch.push(start, "a".into()));
            for _ in 0..7 {
                output.extend(batch.push(start, "b".repeat(8 * 1024)));
            }
            output.extend(batch.push(start, "b".repeat(8 * 1024 - 1)));
            output.extend(batch.push(start, last.into()));
            assert_eq!(
                output.len(),
                2,
                "the byte cap should flush one queued batch"
            );
            assert!(output[1].len() <= OUTPUT_CAP);
            assert_eq!(output[1].len(), OUTPUT_CAP - usize::from(last == "🙂"));
            output.extend(batch.due(start + OUTPUT_INTERVAL));
            assert_eq!(
                output.concat(),
                format!("a{}{last}", "b".repeat(OUTPUT_CAP - 1))
            );
        }
    }

    // S-TM-5
    #[cfg(windows)]
    #[test]
    fn forwarder_ends_with_pty() {
        enum Event {
            Output(String, std::thread::ThreadId),
            Exit(Option<i32>, std::thread::ThreadId),
        }

        let dir = crate::testing::temp_dir();
        let manager = PtyManager::new();
        let (events, received) = std::sync::mpsc::channel();
        let raw = Arc::new(Mutex::new(Vec::new()));
        let bytes = raw.clone();
        let exited = events.clone();
        manager
            .open(
                "forwarder",
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: dir.path().to_path_buf(),
                    env: vec![("PTY_TEST_MARKER".into(), "pty-forwarder-marker".into())],
                    cols: 80,
                    rows: 24,
                },
                PtyHooks {
                    on_bytes: Box::new(move |chunk| bytes.lock().unwrap().extend_from_slice(chunk)),
                    on_exit: Box::new(move |code| {
                        let _ = exited.send(Event::Exit(code, std::thread::current().id()));
                    }),
                },
            )
            .unwrap();
        let mut output = manager
            .subscribe(
                "forwarder",
                Box::new(move |chunk| {
                    let _ = events.send(Event::Output(chunk, std::thread::current().id()));
                }),
            )
            .unwrap();
        manager
            .write("forwarder", "echo %PTY_TEST_MARKER%\r\nexit 0\r\n")
            .unwrap();

        let mut forwarding_thread = None;
        let (code, exit_thread) = loop {
            match received.recv_timeout(Duration::from_secs(10)).unwrap() {
                Event::Output(chunk, thread) => {
                    output.push_str(&chunk);
                    assert_eq!(*forwarding_thread.get_or_insert(thread), thread);
                }
                Event::Exit(code, thread) => break (code, thread),
            }
        };
        assert_eq!(code, Some(0));
        assert!(
            output.contains("pty-forwarder-marker"),
            "missing child output"
        );
        assert_eq!(
            output,
            String::from_utf8_lossy(without_startup_query(&raw.lock().unwrap()))
        );
        assert!(!manager.is_alive("forwarder"));
        assert_ne!(
            forwarding_thread.unwrap(),
            exit_thread,
            "output and exit ran on the same thread"
        );
    }

    // S-TM-5
    #[test]
    fn utf8_split_across_reads_is_joined() {
        let start = Instant::now();
        let mut utf8 = Utf8Stream::default();
        let mut batch = OutputBatch::default();
        let text = "a🙂b".as_bytes();
        assert_eq!(batch.push(start, "echo".into()).as_deref(), Some("echo"));
        assert_eq!(
            batch.push(start, utf8.push(&text[..3])),
            None,
            "partial read must wait for the batch"
        );
        assert_eq!(batch.push(start, utf8.push(&text[3..])), None);
        assert_eq!(batch.due(start + OUTPUT_INTERVAL).as_deref(), Some("a🙂b"));
    }

    // S-SE-3: closing a terminal ends what its program left behind, even after the program itself exited (job object).
    #[cfg(windows)]
    #[test]
    fn forgetting_a_terminal_ends_descendants_of_its_exited_program() {
        let dir = crate::testing::temp_dir();
        let command = crate::proc::tests::tree_command(dir.path());
        let manager = PtyManager::new();
        manager
            .open(
                "tree",
                PtySpec {
                    program: command.get_program().to_string_lossy().into_owned(),
                    args: command
                        .get_args()
                        .map(|a| a.to_string_lossy().into_owned())
                        .collect(),
                    cwd: dir.path().to_path_buf(),
                    env: command
                        .get_envs()
                        .filter_map(|(k, v)| {
                            Some((
                                k.to_string_lossy().into_owned(),
                                v?.to_string_lossy().into_owned(),
                            ))
                        })
                        .collect(),
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .unwrap();
        crate::proc::tests::release_tree(dir.path());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let pid: u32 = loop {
            let text = std::fs::read_to_string(dir.path().join("pid")).unwrap_or_default();
            if let (Ok(pid), false) = (text.trim().parse(), manager.is_alive("tree")) {
                break pid;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the program did not start its child and exit"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let descendant = crate::testing::running_process(pid);
        manager.forget("tree").unwrap();
        crate::testing::wait_for_process_exit(&descendant);
    }

    // S-RS-10
    #[cfg(windows)]
    #[test]
    fn forget_does_not_hold_entries_while_killing() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = crate::testing::temp_dir();
        let spec = || PtySpec {
            program: "cmd.exe".into(),
            args: vec!["/D".into(), "/Q".into()],
            cwd: dir.path().to_path_buf(),
            env: vec![],
            cols: 80,
            rows: 24,
        };
        let manager = PtyManager::new();
        for key in ["one", "two"] {
            manager.open(key, spec(), PtyHooks::none()).unwrap();
        }
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        *manager.before_kill.lock().unwrap() = Some(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(10));
        }));
        let forgetting = manager.clone();
        let forget = std::thread::spawn(move || forgetting.forget("one"));
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let asking = manager.clone();
        let (answer_tx, answer_rx) = mpsc::channel();
        let ask = std::thread::spawn(move || answer_tx.send(asking.is_alive("two")).unwrap());
        let answered = answer_rx.recv_timeout(Duration::from_millis(50));
        release_tx.send(()).unwrap();
        forget.join().unwrap().unwrap();
        ask.join().unwrap();
        manager.kill_all();
        assert_eq!(
            answered,
            Ok(true),
            "another terminal waited for the kill of a forgotten one"
        );
    }

    // S-TM-2
    #[test]
    fn slow_spawn_does_not_block_other_keys() {
        use std::sync::mpsc;
        use std::time::Duration;
        let spec = || PtySpec {
            program: "definitely-missing-pty-program".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            env: vec![],
            cols: 80,
            rows: 24,
        };
        let manager = PtyManager::new();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        *manager.before_spawn.lock().unwrap() = Some(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        let opening = manager.clone();
        let spawn = std::thread::spawn(move || opening.open("slow", spec(), PtyHooks::none()));
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let querying = manager.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let query = std::thread::spawn(move || {
            assert!(matches!(
                querying.open("slow", spec(), PtyHooks::none()),
                Err(CoreError::Coded {
                    code: ErrorCode::PtyAlreadyAlive,
                    ..
                })
            ));
            assert!(!querying.is_alive("other"));
            assert!(matches!(
                querying.write("other", ""),
                Err(CoreError::Coded {
                    code: ErrorCode::PtyNotFound,
                    ..
                })
            ));
            done_tx.send(()).unwrap();
        });
        let responsive = done_rx.recv_timeout(Duration::from_millis(500)).is_ok();
        release_tx.send(()).unwrap();
        assert!(spawn.join().unwrap().is_err());
        query.join().unwrap();
        assert!(responsive, "another key waited for the slow PTY spawn");
        assert!(
            matches!(
                manager.open("slow", spec(), PtyHooks::none()),
                Err(CoreError::Process(_))
            ),
            "failed spawn left its key reserved"
        );
    }

    // S-SE-3
    #[cfg(windows)]
    #[test]
    fn pty_cap_list_and_kill() {
        use crate::{
            db::Db, events::RecordingSink, model::SettingsPatch, settings::SettingsService,
        };
        let settings = Arc::new(SettingsService::new(
            Arc::new(Db::open_in_memory().unwrap()),
            RecordingSink::new(),
        ));
        let mut terminal = crate::settings_blocks::TerminalSettings {
            max_terminals: 2,
            ..Default::default()
        };
        settings
            .set(SettingsPatch {
                terminal: Some(terminal.clone()),
                ..Default::default()
            })
            .unwrap();
        let manager = PtyManager::with_settings(settings.clone());
        let spec = || PtySpec {
            program: "cmd.exe".into(),
            args: vec!["/D".into(), "/Q".into()],
            cwd: std::env::temp_dir(),
            env: vec![],
            cols: 80,
            rows: 24,
        };
        manager.open("one", spec(), PtyHooks::none()).unwrap();
        manager.open("two", spec(), PtyHooks::none()).unwrap();
        let result = manager.open("three", spec(), PtyHooks::none());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Too many terminals open (limit 2). Close one or raise the limit in Settings."
        );
        let listed = manager.list();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            listed.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["one", "two"]
        );
        for info in listed {
            assert!(info.pid.is_some_and(|pid| pid > 0));
            assert!(chrono::DateTime::parse_from_rfc3339(&info.started_at).is_ok());
        }
        terminal.max_terminals = 3;
        settings
            .set(SettingsPatch {
                terminal: Some(terminal),
                ..Default::default()
            })
            .unwrap();
        manager.open("three", spec(), PtyHooks::none()).unwrap();
        manager.kill("one").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while manager.is_alive("one") {
            assert!(
                std::time::Instant::now() < deadline,
                "killed terminal did not exit"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(manager.list().len(), 2);
        manager.open("four", spec(), PtyHooks::none()).unwrap();
        manager.kill_all();
    }

    // S-VM-4: every live terminal is read through its job, by its key; one that ended is not listed.
    #[cfg(windows)]
    #[test]
    fn usage_all_lists_live_terminals_only() {
        let manager = PtyManager::new();
        let spec = || PtySpec {
            program: "cmd.exe".into(),
            args: vec!["/D".into(), "/Q".into()],
            cwd: std::env::temp_dir(),
            env: vec![],
            cols: 80,
            rows: 24,
        };
        manager.open("one", spec(), PtyHooks::none()).unwrap();
        manager.open("two", spec(), PtyHooks::none()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let both = loop {
            let mut usage = manager.usage_all();
            usage.sort_by(|a, b| a.0.cmp(&b.0));
            if usage.len() == 2 {
                break usage;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no usage for both terminals: {usage:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(
            both.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            ["one", "two"]
        );
        for (key, usage) in &both {
            assert!(
                usage.processes >= 1 && usage.ram_bytes > 0,
                "{key}: {usage:?}"
            );
        }
        manager.kill("one").unwrap();
        while manager.is_alive("one") {
            assert!(
                std::time::Instant::now() < deadline,
                "killed terminal did not exit"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let left = manager.usage_all();
        assert_eq!(
            left.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            ["two"]
        );
        manager.kill_all();
    }

    // S-TM-1
    #[cfg(windows)]
    #[test]
    fn subscriber_panic_does_not_poison_later_pty_operations() {
        let manager = PtyManager::new();
        manager
            .open(
                "panic",
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: std::env::temp_dir(),
                    env: vec![],
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .unwrap();
        let entry = manager.entry("panic").unwrap();
        manager
            .subscribe("panic", Box::new(|_| panic!("subscriber failed")))
            .unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || entry.publish("output".into())
        ))
        .is_err());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            manager.subscribe("panic", Box::new(|_| {})).unwrap();
            manager.write("panic", "echo recovered\r\n").unwrap();
            assert!(manager.is_alive("panic"));
        }));
        manager.kill_all();
        assert!(result.is_ok(), "subscriber panic poisoned PTY operations");
    }

    #[test]
    fn utf8_stream_joins_split_char() {
        let mut u = Utf8Stream::default();
        let b = "xđy".as_bytes();
        assert_eq!(u.push(&b[..2]), "x");
        assert_eq!(u.push(&b[2..]), "đy");
        for text in ["ữ", "🙂", "xđữ🙂y"] {
            for split in 0..=text.len() {
                let mut u = Utf8Stream::default();
                let first = u.push(&text.as_bytes()[..split]);
                assert_eq!(first + &u.push(&text.as_bytes()[split..]), text);
            }
        }
    }

    #[test]
    fn startup_cursor_query_is_dropped_from_the_start_of_the_first_read_only() {
        assert_eq!(
            without_startup_query(b"\x1b[6n\x1b[?9001hPS> "),
            b"\x1b[?9001hPS> "
        );
        assert_eq!(without_startup_query(b"\x1b[6n"), b"");
        assert_eq!(without_startup_query(b"hello"), b"hello");
        // a later query is the program's own, and a viewer has to answer it
        assert_eq!(without_startup_query(b"a\x1b[6n"), b"a\x1b[6n");
        assert_eq!(without_startup_query(b""), b"");
    }

    #[test]
    fn utf8_stream_replaces_invalid() {
        let mut u = Utf8Stream::default();
        assert_eq!(u.push(&[0x61, 0xff, 0x62]), "a\u{fffd}b");
        assert_eq!(u.push(&[0xe1]), "");
        assert_eq!(u.push(&[0x80, b'a']), "\u{fffd}a");
    }

    #[test]
    fn backlog_caps_at_char_boundary() {
        let mut b = Backlog::new(10);
        b.push("đđđđđđ");
        let s = b.snapshot();
        assert!(s.len() <= 10 && s.chars().all(|c| c == 'đ'));
        assert_eq!(s, "đđđđđ");
        b.push("🙂x");
        assert_eq!(b.snapshot(), "đđ🙂x");
        let mut b = Backlog::new(0);
        b.push("ữ🙂");
        assert_eq!(b.snapshot(), "");
    }

    /// A PTY input pipe for the input tests: it keeps every write call apart, tells `entered` when its first call
    /// starts, and holds that call until `release` sends or goes away.
    struct GatedSink {
        entered: Option<mpsc::Sender<()>>,
        release: Option<mpsc::Receiver<()>>,
        writes: Arc<Mutex<Vec<String>>>,
    }
    impl Write for GatedSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if let Some(entered) = self.entered.take() {
                let _ = entered.send(());
            }
            if let Some(release) = self.release.take() {
                let _ = release.recv();
            }
            self.writes
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(buf).into_owned());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct GatedPty {
        manager: Arc<PtyManager>,
        entered: mpsc::Receiver<()>,
        release: mpsc::Sender<()>,
        writes: Arc<Mutex<Vec<String>>>,
    }

    /// A live `cmd.exe` PTY whose input goes to a [`GatedSink`] instead of the program.
    #[cfg(windows)]
    fn gated_pty(key: &str) -> GatedPty {
        let manager = PtyManager::new();
        manager
            .open(
                key,
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: std::env::temp_dir(),
                    env: vec![],
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .unwrap();
        let (entered_tx, entered) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let writes = Arc::new(Mutex::new(Vec::new()));
        manager.writer_for_test(
            key,
            Box::new(GatedSink {
                entered: Some(entered_tx),
                release: Some(release_rx),
                writes: writes.clone(),
            }),
        );
        GatedPty {
            manager,
            entered,
            release,
            writes,
        }
    }

    /// The sink's write calls once what it was given ends with `last` (or after 5 s).
    fn written_until(writes: &Mutex<Vec<String>>, last: &str) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let calls = writes.lock().unwrap().clone();
            if calls.concat().ends_with(last) || Instant::now() >= deadline {
                return calls;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // S-RS-3
    #[cfg(windows)]
    #[test]
    fn write_returns_while_the_pipe_is_blocked() {
        let pty = gated_pty("blocked");
        let writing = pty.manager.clone();
        let (done_tx, done) = mpsc::channel();
        let keys = std::thread::spawn(move || {
            let started = Instant::now();
            let sent = (0..100)
                .filter(|_| writing.write("blocked", "k").is_ok())
                .count();
            let _ = done_tx.send((started.elapsed(), sent));
        });
        let answer = done.recv_timeout(Duration::from_secs(2));
        let _ = pty.release.send(());
        keys.join().unwrap();
        pty.manager.kill_all();
        let (took, sent) = answer.expect("a key waited for the blocked pipe");
        assert!(
            took < Duration::from_millis(50),
            "100 keys took {took:?} behind a blocked pipe"
        );
        assert_eq!(sent, 100);
    }

    // S-RS-3
    #[cfg(windows)]
    #[test]
    fn keys_queued_during_a_write_go_out_as_one_write_in_order() {
        let pty = gated_pty("join");
        let writing = pty.manager.clone();
        let first = std::thread::spawn(move || writing.write("join", "a"));
        pty.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let writing = pty.manager.clone();
        let (queued_tx, queued) = mpsc::channel();
        let rest = std::thread::spawn(move || {
            let result = writing
                .write("join", "b")
                .and_then(|()| writing.write("join", "c"));
            let _ = queued_tx.send(());
            result
        });
        // b and c wait while a is in the pipe
        let _ = queued.recv_timeout(Duration::from_secs(1));
        pty.release.send(()).unwrap();
        first.join().unwrap().unwrap();
        rest.join().unwrap().unwrap();
        let calls = written_until(&pty.writes, "c");
        pty.manager.kill_all();
        assert_eq!(
            calls,
            ["a", "bc"],
            "keys typed during a write must go out, in order, as the next write"
        );
    }

    // S-RS-3
    #[cfg(windows)]
    #[test]
    fn stalled_input_is_refused_fast() {
        let pty = gated_pty("stall");
        *pty.manager.input_stall.lock().unwrap() = Duration::from_millis(100);
        let writing = pty.manager.clone();
        let first = std::thread::spawn(move || writing.write("stall", "a"));
        pty.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let writing = pty.manager.clone();
        let (answer_tx, answer) = mpsc::channel();
        let late = std::thread::spawn(move || {
            let started = Instant::now();
            let result = writing.write("stall", "b");
            let _ = answer_tx.send((result, started.elapsed()));
        });
        let answer = answer.recv_timeout(Duration::from_secs(1));
        let _ = pty.release.send(());
        first.join().unwrap().unwrap();
        late.join().unwrap();
        pty.manager.kill_all();
        let (result, took) = answer.expect("a key behind a stalled write waited for it");
        assert!(
            matches!(
                result,
                Err(CoreError::Coded {
                    code: ErrorCode::PtyInputStalled,
                    ..
                })
            ),
            "{result:?}"
        );
        assert!(
            took < Duration::from_millis(10),
            "the refusal took {took:?}"
        );
    }

    // S-RS-3, S-UB-5: the writer is busy with keys; a gated write's caller gives up (unsent), and the writer, once
    // free, never writes it.
    #[cfg(windows)]
    #[test]
    fn a_gated_write_its_caller_gave_up_is_never_written() {
        let pty = gated_pty("gave-up");
        *pty.manager.write_wait.lock().unwrap() = Duration::from_millis(100);
        let writing = pty.manager.clone();
        let first = std::thread::spawn(move || writing.write("gave-up", "a"));
        pty.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let writing = pty.manager.clone();
        let (answer_tx, answer) = mpsc::channel();
        let gated = std::thread::spawn(move || {
            let _ = answer_tx.send(writing.write_gated("gave-up", "b", &mut || Ok(())));
        });
        let answer = answer.recv_timeout(Duration::from_secs(1));
        pty.release.send(()).unwrap();
        first.join().unwrap().unwrap();
        gated.join().unwrap();
        pty.manager.write("gave-up", "c").unwrap();
        let calls = written_until(&pty.writes, "c");
        pty.manager.kill_all();
        assert_eq!(
            calls.concat(),
            "ac",
            "the writer wrote a gated write whose caller was told it was not sent"
        );
        assert!(
            matches!(&answer, Ok(Err(error)) if crate::agents::is_unsent(error)),
            "{answer:?}"
        );
    }

    // S-RS-3: keys are joined only while a write is in flight; an idle key goes at once, alone.
    #[cfg(windows)]
    #[test]
    fn first_key_after_idle_is_written_at_once() {
        let pty = gated_pty("idle");
        pty.release.send(()).unwrap();
        for (key, calls) in [("a", vec!["a"]), ("b", vec!["a", "b"])] {
            let started = Instant::now();
            pty.manager.write("idle", key).unwrap();
            let seen = written_until(&pty.writes, key);
            let took = started.elapsed();
            assert_eq!(seen, calls);
            assert!(
                took < Duration::from_millis(50),
                "an idle key took {took:?} to reach the pipe"
            );
        }
        pty.manager.kill_all();
    }
}
