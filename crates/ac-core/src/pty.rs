use crate::error::ErrorCode;
use crate::host_client::view::{HostViews, ViewLost, ViewOutput};
use crate::host_client::{self, BindingPhase, HostBinding, HostBindings, HostClient, HostPaths};
use crate::hosts::maintenance::OperationPermit;
use crate::model::HostViewAttach;
use crate::sessions::input_guard::Delivery;
use crate::{CoreError, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use termplex_host::protocol::{
    EndMode, ErrorKind, ExitInfo, Frame, Message, SignalKind, Spec, TerminalState,
};
use ts_rs::TS;

pub const BACKLOG_CAP: usize = 256 * 1024;

/// Keystroke writes a PTY's writer thread keeps waiting behind the one in flight (S-RS-3).
pub const INPUT_QUEUE: usize = 256;
/// A write in flight for this long means the program is not reading its input: new keys are refused at once.
pub const INPUT_STALL: Duration = Duration::from_secs(5);
/// How long a gated write waits for its turn and its write, as `agents/process.rs` does.
pub const WRITE_WAIT: Duration = Duration::from_secs(30);

// S-RS-5, in UTF-16 code units (a JS string's length; Rust counts them with `encode_utf16().count()`):
/// A paced view owing this many units makes the forwarder stop taking reads, so the reader and then the program wait.
pub const FLOW_HIGH: usize = 512 * 1024;
/// Once held, reading resumes when the view owes less than this.
pub const FLOW_LOW: usize = 128 * 1024;
/// A held view that acknowledges nothing for this long is lost (T04a's path), and the program runs on, backlog only.
pub const ACK_TIMEOUT: Duration = Duration::from_secs(5);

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

/// `ack_timeout`: how long a paced view may owe FLOW_HIGH units without a word (ACK_TIMEOUT; shorter in tests).
fn forward_output(entry: &Entry, reads: mpsc::Receiver<(Instant, String)>, ack_timeout: Duration) {
    use mpsc::RecvTimeoutError::{Disconnected, Timeout};

    let mut batch = OutputBatch::default();
    loop {
        // S-RS-5: no more reads while the view owes too much; the 16-read channel then holds the reader back
        entry.wait_for_room(ack_timeout);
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
    #[serde(default)]
    pub hosted: bool,
    #[serde(default)]
    pub unjobbed: bool,
    #[serde(default)]
    pub history_error: bool,
}

/// What `pty_open` gives the view (S-RS-4): the number of its subscription to the terminal's output, which
/// `pty_detach` and the `pty-lost` event name. None: there is nothing to attach to, and no output will come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PtyAttach {
    pub subscription: Option<u32>,
}

pub struct PtySpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Names removed from the child's environment after it is built (S-AC-17: a managed Claude launch has no API key).
    pub env_remove: Vec<String>,
    pub cols: u16,
    pub rows: u16,
}

type BytesHook = Box<dyn Fn(&[u8]) + Send>;
/// A view's output callback: false when the view did not get the chunk (its channel failed), so it is out of step.
pub type Subscriber = Box<dyn Fn(String) -> bool + Send>;
/// Runs once when a view's subscription is dropped because it missed a chunk.
pub type OnLost = Box<dyn FnOnce() + Send>;

/// `on_data` as a view that never reports a loss (quick terminals, logins and tests).
pub fn steady(on_data: Box<dyn Fn(String) + Send>) -> Subscriber {
    Box::new(move |data| {
        on_data(data);
        true
    })
}

/// The one view a terminal's output goes to.
struct Subscription {
    id: u32,
    on_data: Subscriber,
    on_lost: Option<OnLost>,
    /// Some for a paced view (S-RS-5): one that acknowledges what it parsed.
    flow: Option<Flow>,
}

/// What a paced view was given and has not acknowledged, in UTF-16 units, and since when it has owed without a word.
#[derive(Default)]
struct Flow {
    owed: usize,
    since: Option<Instant>,
}

impl Flow {
    fn given(&mut self, units: usize) {
        if units > 0 && self.owed == 0 {
            self.since = Some(Instant::now());
        }
        self.owed += units;
    }

    fn acked(&mut self, units: usize) {
        self.owed = self.owed.saturating_sub(units);
        // ponytail: any acknowledgement restarts the clock, not each chunk's own; a view that answers is not stuck
        self.since = (self.owed > 0).then(Instant::now);
    }
}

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
pub(crate) enum InputJob {
    /// Keys and pastes. The keys queued behind it are joined into the same write; the permits go after the write.
    Keys {
        data: String,
        permits: Vec<OperationPermit>,
    },
    /// Shell-tab input, acknowledged only after the pipe write and flush.
    Confirmed {
        data: String,
        permits: Vec<OperationPermit>,
        reply: mpsc::Sender<()>,
    },
    /// Automated no-prompt input.
    Gated {
        data: String,
        guard: Delivery,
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

enum InputSink {
    Local(Box<dyn Write + Send>),
    Hosted(Arc<HostedPty>),
}

impl InputSink {
    fn write(&mut self, data: &str, guard: Option<&Delivery>) -> Result<()> {
        let bytes = data.as_bytes();
        match self {
            Self::Local(sink) => {
                if let Some(guard) = guard {
                    guard.check(true)?;
                }
                let mut sent = 0;
                let result =
                    crate::proc::write_counted(sink, bytes, &mut sent).and_then(|()| sink.flush());
                result.map_err(|error| match (sent, guard) {
                    (0, Some(_)) => {
                        CoreError::Process(format!("{}: {error}", crate::agents::UNSENT))
                    }
                    (_, Some(_)) => {
                        CoreError::Process(format!("terminal input write was cut short: {error}"))
                    }
                    (_, None) => error.into(),
                })
            }
            Self::Hosted(host) => match guard {
                Some(guard) => host.client.write_guarded(&host.terminal, guard, bytes),
                None => host.client.write_manual(&host.terminal, bytes),
            },
        }
    }
}

impl Input {
    /// `keep` lives as long as the thread (a test keeps the program's own input open with it).
    fn spawn(sink: Box<dyn Write + Send>, keep: impl Send + 'static) -> Self {
        Self::start(InputSink::Local(sink), keep)
    }

    fn start(sink: InputSink, keep: impl Send + 'static) -> Self {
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
    mut sink: InputSink,
    queue: &mpsc::Receiver<InputJob>,
    busy: &Mutex<Option<Instant>>,
) -> Result<()> {
    let mut write = |data: &str, guard: Option<&Delivery>| {
        *busy.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let result = sink.write(data, guard);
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
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                write(&data, None)?;
                drop(held);
            }
            InputJob::Confirmed {
                data,
                permits,
                reply,
            } => {
                write(&data, None)?;
                drop(permits);
                let _ = reply.send(());
            }
            InputJob::Gated { data, guard, reply } => {
                let outcome = write(&data, Some(&guard));
                let failed = outcome
                    .as_ref()
                    .is_err_and(|error| error.code() != ErrorCode::InputRefusedPrompt);
                if let Err(lost) = reply.send(outcome) {
                    guard.lost_reply(&lost.0);
                }
                if failed {
                    return Err(input_failed(&guard.id));
                }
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

#[cfg(feature = "testing")]
type ExitProbe = Box<dyn FnMut(bool) + Send>;
#[cfg(feature = "testing")]
type ForgetProbe = Box<dyn FnMut() -> Result<()> + Send>;

struct Entry {
    #[cfg(feature = "testing")]
    exit_probe: Mutex<Option<ExitProbe>>,
    #[cfg(feature = "testing")]
    forget_probe: Mutex<Option<ForgetProbe>>,
    info: PtyInfo,
    backing: PtyBacking,
    /// Taken (so the writer thread ends) when the program exits.
    writer: Mutex<Option<Input>>,
    backlog: Mutex<Backlog>,
    subscriber: Mutex<Option<Subscription>>,
    /// Wakes a forwarder held for a paced view (S-RS-5): an acknowledgement, or the view replaced or gone.
    room: Condvar,
    alive: AtomicBool,
    exit_verified: AtomicBool,
}

enum PtyBacking {
    Local(LocalPty),
    Hosted(Arc<HostedPty>),
}

struct LocalPty {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    killer: Mutex<Box<dyn Child + Send + Sync>>,
    job: Mutex<crate::proc::JobGuard>,
}

struct HostedPty {
    client: Arc<HostClient>,
    bindings: Arc<HostBindings>,
    binding: Mutex<Option<HostBinding>>,
    terminal: String,
    identity: (u32, u64),
    subscription: AtomicU64,
    output_seq: AtomicU64,
    end_lock: Mutex<()>,
    forgotten: AtomicBool,
    detaching: AtomicBool,
}

// The host gets five seconds to end the job, then time to drain output and report proof.
const HOST_END_WAIT: Duration = Duration::from_secs(7);

impl HostedPty {
    fn send(&self, message: Message) -> Result<Frame> {
        self.client.terminal(&self.terminal, message, Vec::new())
    }

    fn end(&self, before_wait: impl FnOnce()) -> Result<bool> {
        let _end = self.end_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if self.ended() {
            return Ok(false);
        }
        host_client::expect_ok(self.send(Message::Signal {
            kind: SignalKind::End,
        })?)?;
        before_wait();
        let deadline = Instant::now() + HOST_END_WAIT;
        loop {
            if self.ended() || self.client.terminal_exited(&self.terminal, self.identity)? {
                self.mark_ended()?;
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Err(host_client::response_error(ErrorKind::StillRunning));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    fn ended(&self) -> bool {
        self.binding
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|binding| binding.phase == BindingPhase::Ended)
    }

    fn mark_ended(&self) -> Result<()> {
        let mut binding = self.binding.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(binding) = binding.as_mut() {
            binding.phase = BindingPhase::Ended;
            self.bindings.put(binding)?;
        }
        Ok(())
    }

    fn forget(&self) -> Result<()> {
        let _end = self.end_lock.lock().unwrap_or_else(PoisonError::into_inner);
        // Forget can confirm a stop even if the signal's reply was lost.
        let _ = self.send(Message::Signal {
            kind: SignalKind::End,
        });
        let deadline = Instant::now() + HOST_END_WAIT;
        loop {
            let reply = self.send(Message::Forget)?;
            if matches!(&reply.header.message, Message::Failure { error } if error.code == ErrorKind::StillRunning)
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(25));
                continue;
            }
            host_client::expect_ok(reply)?;
            self.forgotten.store(true, Ordering::Release);
            self.client
                .drop_view(&self.terminal, self.subscription.load(Ordering::Acquire));
            let mut binding = self.binding.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(binding) = binding.as_ref() {
                self.bindings.remove(&binding.key, binding.epoch)?;
            }
            *binding = None;
            return Ok(());
        }
    }
}

impl Entry {
    fn hosted(&self) -> Option<&HostedPty> {
        match &self.backing {
            PtyBacking::Local(_) => None,
            PtyBacking::Hosted(host) => Some(host),
        }
    }

    fn finish(&self, hooks: PtyHooks, code: Option<i32>, verified: bool) {
        #[cfg(feature = "testing")]
        let mut probe = self.exit_probe.lock().unwrap().take();
        #[cfg(feature = "testing")]
        if let Some(probe) = &mut probe {
            probe(true);
        }
        self.exit_verified.store(verified, Ordering::Release);
        self.alive.store(false, Ordering::Release);
        #[cfg(feature = "testing")]
        if let Some(probe) = &mut probe {
            probe(false);
        }
        (hooks.on_exit)(code);
    }

    fn publish(&self, data: String) {
        if data.is_empty() {
            return;
        }
        // Same lock order as subscribe: the snapshot and subscriber swap are atomic
        // with respect to publishing, so attachment neither loses nor repeats bytes.
        let mut backlog = self.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        backlog.push(&data);
        let mut subscriber = self
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drop(backlog);
        let delivered = match subscriber.as_mut() {
            Some(subscription) => {
                let units = subscription
                    .flow
                    .is_some()
                    .then(|| data.encode_utf16().count());
                let delivered = (subscription.on_data)(data);
                if let (true, Some(units), Some(flow)) =
                    (delivered, units, subscription.flow.as_mut())
                {
                    flow.given(units);
                }
                delivered
            }
            None => true,
        };
        if delivered {
            return;
        }
        // S-RS-4: a view that missed a chunk is dropped at once (the backlog has the chunk) and told once, off the lock
        let on_lost = subscriber
            .take()
            .and_then(|subscription| subscription.on_lost);
        drop(subscriber);
        if let Some(on_lost) = on_lost {
            on_lost();
        }
    }

    /// S-RS-5: holds the forwarder, and so the reader and then the program, while a paced view owes FLOW_HIGH units,
    /// until it owes less than FLOW_LOW. A held view that acknowledges nothing for `ack_timeout` is lost (T04a's path)
    /// and the output goes on, backlog only. A newer view, or none, ends the hold. Output nobody paces is never held.
    /// ponytail: a terminal killed while held ends once its view answers or after `ack_timeout` (the reader drains first).
    fn wait_for_room(&self, ack_timeout: Duration) {
        let mut subscriber = self
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut held = None;
        loop {
            let Some(subscription) = subscriber.as_ref() else {
                return;
            };
            let Some(flow) = subscription.flow.as_ref() else {
                return;
            };
            let limit = if held == Some(subscription.id) {
                FLOW_LOW
            } else {
                FLOW_HIGH
            };
            if flow.owed < limit {
                return;
            }
            held = Some(subscription.id);
            let waited = flow.since.map_or(Duration::ZERO, |since| since.elapsed());
            if waited >= ack_timeout {
                let on_lost = subscriber
                    .take()
                    .and_then(|subscription| subscription.on_lost);
                drop(subscriber);
                if let Some(on_lost) = on_lost {
                    on_lost();
                }
                return;
            }
            subscriber = self
                .room
                .wait_timeout(subscriber, ack_timeout - waited)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn kill(&self) -> Result<bool> {
        self.kill_after(|| {})
    }

    fn kill_after(&self, before_wait: impl FnOnce()) -> Result<bool> {
        let local = match &self.backing {
            PtyBacking::Local(local) => local,
            PtyBacking::Hosted(host) => {
                let alive = self.alive.load(Ordering::Acquire);
                return host.end(before_wait).map(|requested| alive && requested);
            }
        };
        // The root is killed first (its exit code tells a stop from a normal exit); closing the job then ends what is
        // left, also after the program exited on its own.
        let _close_job = CloseJob(&local.job);
        local.terminate(self, false)
    }
    fn kill_forget(&self) -> Result<()> {
        #[cfg(feature = "testing")]
        if let Some(probe) = self.forget_probe.lock().unwrap().as_mut() {
            probe()?;
        }
        let local = match &self.backing {
            PtyBacking::Local(local) => local,
            PtyBacking::Hosted(host) => return host.forget(),
        };
        if local.terminate(self, true)? {
            // Windows can return from TerminateProcess before the child actually exits.
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let exited = local
                    .killer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .try_wait()?
                    .is_some();
                if exited {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err(CoreError::Process(format!(
                        "Cannot verify PTY exit: {}",
                        self.info.id
                    )));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        local
            .job
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        Ok(())
    }
}

impl LocalPty {
    fn terminate(&self, entry: &Entry, require_known_exit: bool) -> Result<bool> {
        let alive = entry.alive.load(Ordering::Acquire);
        if !alive {
            if !require_known_exit || entry.exit_verified.load(Ordering::Acquire) {
                return Ok(false);
            }
            let mut child = self.killer.lock().unwrap_or_else(PoisonError::into_inner);
            if child.try_wait().is_ok_and(|status| status.is_some()) {
                return Ok(false);
            }
            // The original Windows handle still names this instance after a failed wait.
            #[cfg(windows)]
            return child.kill().map(|()| true).map_err(CoreError::from);
            #[cfg(not(windows))]
            return Err(CoreError::Process(format!(
                "Cannot verify PTY exit: {}",
                entry.info.id
            )));
        }
        #[cfg(windows)]
        if let Some(pid) = entry.info.pid {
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

fn host_output(
    entry: &Entry,
    host: &HostedPty,
    mut subscription: u64,
    mut events: mpsc::Receiver<Frame>,
    hooks: &PtyHooks,
    recovering: bool,
) -> Result<ExitInfo> {
    let mut utf8 = Utf8Stream::default();
    let mut after_gap = false;
    loop {
        let frame = if after_gap {
            match events.recv_timeout(Duration::from_secs(1)) {
                Ok(frame) => frame,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if host.detaching.load(Ordering::Acquire) {
                        return Err(host_client::unavailable());
                    }
                    let _ = host.client.unsubscribe(&host.terminal, subscription);
                    let from = host.output_seq.load(Ordering::Acquire).saturating_add(1);
                    (subscription, events) = host.client.subscribe(&host.terminal, from)?;
                    host.subscription.store(subscription, Ordering::Release);
                    if host.forgotten.load(Ordering::Acquire) {
                        return Err(host_client::unavailable());
                    }
                    after_gap = false;
                    continue;
                }
                Err(_) => return Err(host.client.disconnected()),
            }
        } else {
            events.recv().map_err(|_| host.client.disconnected())?
        };
        if host.detaching.load(Ordering::Acquire) {
            return Err(host_client::unavailable());
        }
        after_gap = false;
        match frame.header.message {
            Message::Output { seq, .. } | Message::SnapshotChunk { seq, .. } => {
                let previous = host.output_seq.load(Ordering::Acquire);
                if previous.checked_add(frame.body.len() as u64) != Some(seq) {
                    return Err(host_client::unavailable());
                }
                host.output_seq.store(seq, Ordering::Release);
                if !recovering || matches!(frame.header.message, Message::Output { .. }) {
                    (hooks.on_bytes)(&frame.body);
                }
                entry.publish(utf8.push(&frame.body));
                let ack = host_client::expect_ok(host.send(Message::Ack { subscription, seq })?);
                if ack
                    .as_ref()
                    .is_err_and(|error| error.code() == ErrorCode::PtyNotFound)
                {
                    host.client.drop_view(&host.terminal, subscription);
                    (subscription, events) = host
                        .client
                        .subscribe(&host.terminal, seq.saturating_add(1))?;
                    host.subscription.store(subscription, Ordering::Release);
                    if host.forgotten.load(Ordering::Acquire) {
                        return Err(host_client::unavailable());
                    }
                } else {
                    ack?;
                }
                entry.wait_for_room(ACK_TIMEOUT);
            }
            Message::SnapshotBegin { from_seq, .. } => {
                host.output_seq
                    .store(from_seq.saturating_sub(1), Ordering::Release);
                utf8 = Utf8Stream::default();
                (hooks.on_bytes)(&[]);
            }
            Message::SnapshotEnd { to_seq, .. } => {
                if host.output_seq.load(Ordering::Acquire) != to_seq {
                    return Err(host_client::unavailable());
                }
            }
            Message::DataGap { to_seq, .. } => {
                host.output_seq.store(to_seq, Ordering::Release);
                utf8 = Utf8Stream::default();
                (hooks.on_bytes)(&[]);
                entry.reset_host_view();
                after_gap = true;
            }
            Message::Exit { exit, .. } => {
                entry.publish(utf8.finish());
                let _ = host.client.unsubscribe(&host.terminal, subscription);
                return Ok(exit);
            }
            _ => return Err(host_client::unavailable()),
        }
    }
}

impl Entry {
    fn reset_host_view(&self) {
        let mut backlog = self.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        backlog.buf.clear();
        let view = self
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(backlog);
        self.room.notify_all();
        if let Some(on_lost) = view.and_then(|subscription| subscription.on_lost) {
            on_lost();
        }
    }
}

enum Slot {
    Starting(Arc<()>),
    Ready(Arc<Entry>),
    Closing(Arc<Entry>),
    CloseFailed(Arc<Entry>),
}

impl Slot {
    fn entry(&self) -> Option<&Arc<Entry>> {
        match self {
            Self::Starting(_) => None,
            Self::Ready(entry) | Self::Closing(entry) | Self::CloseFailed(entry) => Some(entry),
        }
    }

    fn active(&self) -> bool {
        match self {
            Self::Ready(entry) => entry.alive.load(Ordering::Acquire),
            _ => true,
        }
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
    host: OnceLock<HostConfig>,
    shutting_down: AtomicBool,
    recovering: Mutex<Option<StartupRecovery>>,
    pub(crate) host_views: HostViews,
    /// The number the next view's subscription gets: unique for the app's life, so an old view's detach or loss never
    /// names a newer view.
    next_subscription: AtomicU32,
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

struct HostConfig {
    paths: Option<HostPaths>,
    bindings: Arc<HostBindings>,
    client: Mutex<Option<Arc<HostClient>>>,
}

#[derive(Default)]
struct StartupRecovery {
    access: Option<host_client::HostAccess>,
    readers: Vec<Box<dyn FnOnce() + Send>>,
}

#[cfg(test)]
type SpawnHook = Box<dyn FnOnce(&str) + Send>;

impl PtyManager {
    /// Read-only backlog suffix cut at a UTF-8 boundary; never opens or resizes a PTY.
    pub fn backlog_tail(&self, key: &str, max_bytes: usize) -> Option<String> {
        let entry = self.entry(key).ok()?;
        let backlog = entry.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        let raw = &backlog.buf;
        let mut start = raw.len().saturating_sub(max_bytes);
        while !raw.is_char_boundary(start) {
            start += 1;
        }
        Some(raw[start..].to_owned())
    }

    pub fn new() -> Arc<PtyManager> {
        Arc::new(Self {
            entries: Mutex::new(HashMap::new()),
            settings: None,
            host: OnceLock::new(),
            shutting_down: AtomicBool::new(false),
            recovering: Mutex::new(None),
            host_views: HostViews::default(),
            next_subscription: AtomicU32::new(1),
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
            host: OnceLock::new(),
            shutting_down: AtomicBool::new(false),
            recovering: Mutex::new(None),
            host_views: HostViews::default(),
            next_subscription: AtomicU32::new(1),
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

    pub fn configure_host(&self, paths: HostPaths, bindings: Arc<HostBindings>) -> Result<()> {
        self.host
            .set(HostConfig {
                paths: Some(paths),
                bindings,
                client: Mutex::new(None),
            })
            .map_err(|_| CoreError::Conflict("terminal host already configured".into()))
    }

    #[cfg(test)]
    pub(crate) fn set_host_fixture(&self, client: Arc<HostClient>) {
        *self.host.get().unwrap().client.lock().unwrap() = Some(client);
    }

    #[cfg(all(windows, feature = "testing"))]
    pub(crate) fn configure_host_fixture(
        &self,
        pipe: Option<tokio::io::DuplexStream>,
        bindings: Arc<HostBindings>,
    ) -> Result<()> {
        let client = pipe
            .map(|pipe| HostClient::with_fixture(pipe, &bindings).map(Arc::new))
            .transpose()?;
        self.host
            .set(HostConfig {
                paths: None,
                bindings,
                client: Mutex::new(client),
            })
            .map_err(|_| CoreError::Conflict("terminal host already configured".into()))
    }

    pub(crate) fn open_local(
        &self,
        key: &str,
        spec: PtySpec,
        hooks: PtyHooks,
        end_mode: EndMode,
    ) -> Result<()> {
        let remote = Path::new(&spec.program).file_stem().is_some_and(|name| {
            ["wsl", "ssh", "tmux"]
                .iter()
                .any(|program| name.eq_ignore_ascii_case(program))
        });
        let config = self.host.get().filter(|_| !remote);
        let enabled = match (&self.settings, config) {
            (Some(settings), Some(_)) => settings.get()?.terminal.keep_terminals_running,
            _ => false,
        };
        match (enabled, end_mode) {
            (false, _) => {
                if let Some(config) = config {
                    self.forget_ended_host(key)?;
                    // A lost create reply can leave a live process under this key.
                    if config.bindings.get(key)?.is_some() {
                        return Err(host_client::unavailable());
                    }
                }
                self.open(key, spec, hooks)
            }
            (true, EndMode::CloseInput) => self.open_hosted_checked(key, spec, hooks, &|| Ok(())),
            (true, EndMode::ShellExit) => self.open_hosted(key, spec, hooks, end_mode, &|| Ok(())),
        }
    }

    pub fn open_hosted_checked(
        &self,
        key: &str,
        spec: PtySpec,
        hooks: PtyHooks,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        self.open_hosted(key, spec, hooks, EndMode::CloseInput, valid)
    }

    fn open_hosted(
        &self,
        key: &str,
        spec: PtySpec,
        hooks: PtyHooks,
        end_mode: EndMode,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        let config = self.host.get().ok_or_else(host_client::unavailable)?;
        let allowed = || {
            if self.shutting_down.load(Ordering::Acquire) {
                return Err(start_cancelled(key));
            }
            valid()
        };
        valid()?;
        self.forget_ended_host(key)?;
        let reservation = self.reserve_restore(key)?;
        let client = {
            let mut cached = config.client.lock().unwrap_or_else(PoisonError::into_inner);
            if self.shutting_down.load(Ordering::Acquire) {
                return Err(start_cancelled(key));
            }
            match cached.as_ref() {
                Some(client) if client.active() => client.clone(),
                Some(client) => return Err(client.disconnected()),
                None => {
                    let paths = config.paths.as_ref().ok_or_else(host_client::unavailable)?;
                    let client = Arc::new(HostClient::claim(paths, &config.bindings)?);
                    *cached = Some(client.clone());
                    client
                }
            }
        };
        let title = spec.program.clone();
        let (binding, info, created) =
            client.create_bound(&config.bindings, key, host_spec(spec, end_mode), &allowed)?;
        self.publish_hosted(
            &reservation,
            host_client::HostProcess {
                binding,
                client,
                info,
            },
            hooks,
            Some((title, created)),
            &allowed,
        )
    }

    fn publish_hosted(
        &self,
        reservation: &Reservation<'_>,
        process: host_client::HostProcess,
        hooks: PtyHooks,
        launch: Option<(String, bool)>,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        let config = self.host.get().ok_or_else(host_client::unavailable)?;
        let host_client::HostProcess {
            binding,
            client,
            info,
        } = process;
        let recovering = launch.is_none();
        let (title, created) =
            launch.map_or((None, false), |(title, created)| (Some(title), created));
        let key = reservation.key;
        let host = Arc::new(HostedPty {
            client,
            bindings: config.bindings.clone(),
            terminal: binding.terminal.clone(),
            identity: (info.pid, info.creation_time),
            binding: Mutex::new(Some(binding)),
            subscription: AtomicU64::new(0),
            output_seq: AtomicU64::new(0),
            end_lock: Mutex::new(()),
            forgotten: AtomicBool::new(false),
            detaching: AtomicBool::new(false),
        });
        let (subscription, events) = host.client.subscribe(&host.terminal, 0)?;
        host.subscription.store(subscription, Ordering::Release);
        let entry = Arc::new(Entry {
            #[cfg(feature = "testing")]
            exit_probe: Mutex::new(None),
            #[cfg(feature = "testing")]
            forget_probe: Mutex::new(None),
            info: PtyInfo {
                id: key.into(),
                pid: Some(info.pid),
                started_at: chrono::Utc::now().to_rfc3339(),
                title,
                hosted: true,
                unjobbed: info.unjobbed,
                history_error: info.history_error,
            },
            backing: PtyBacking::Hosted(host.clone()),
            writer: Mutex::new(Some(Input::start(InputSink::Hosted(host.clone()), ()))),
            backlog: Mutex::new(Backlog::new(BACKLOG_CAP)),
            subscriber: Mutex::new(None),
            room: Condvar::new(),
            alive: AtomicBool::new(true),
            exit_verified: AtomicBool::new(false),
        });
        let published = valid().and_then(|()| {
            self.publish_reserved(reservation, &entry)
                .then_some(())
                .ok_or_else(|| start_cancelled(key))
        });
        if let Err(error) = published {
            let _ = host.client.unsubscribe(&host.terminal, subscription);
            if created && !self.shutting_down.load(Ordering::Acquire) {
                host.forget()?;
            }
            return Err(error);
        }
        let start = move || {
            std::thread::spawn(move || {
                if !host.detaching.load(Ordering::Acquire) {
                    (hooks.on_bytes)(&[]);
                }
                let exit = host_output(&entry, &host, subscription, events, &hooks, recovering);
                entry
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                match exit {
                    Ok(exit) => {
                        if let Err(error) = host.mark_ended() {
                            tracing::warn!(%error, "could not record hosted terminal exit");
                        }
                        entry.finish(hooks, exit.code, true);
                    }
                    Err(error) => {
                        tracing::debug!(%error, "terminal host output disconnected");
                        host.client
                            .drop_view(&host.terminal, host.subscription.load(Ordering::Acquire));
                        if !host.detaching.load(Ordering::Acquire) {
                            entry.finish(
                                hooks,
                                None,
                                host.ended() || host.forgotten.load(Ordering::Acquire),
                            );
                        }
                    }
                }
            });
        };
        let mut startup = self.recovering.lock().unwrap();
        if let Some(startup) = startup.as_mut().filter(|_| recovering) {
            startup.readers.push(Box::new(start));
        } else {
            start();
        }
        Ok(())
    }

    pub(crate) fn with_startup_recovery<T>(
        &self,
        recover: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        *self.recovering.lock().unwrap() = Some(StartupRecovery::default());
        let result = recover();
        let startup = self.recovering.lock().unwrap().take().unwrap();
        if result.is_ok() {
            for start in startup.readers {
                start();
            }
        }
        result
    }

    pub fn adopt_hosted(&self, key: &str, hooks: PtyHooks) -> Result<host_client::HostedRecovery> {
        use host_client::{Adoption, HostedRecovery};

        let Some(config) = self.host.get() else {
            return Ok(HostedRecovery::Unavailable);
        };
        let Some(binding) = config.bindings.get(key)? else {
            return Ok(HostedRecovery::Unavailable);
        };
        if binding.phase == BindingPhase::Ended {
            return Ok(HostedRecovery::Exited);
        }
        if self.is_hosted(key) && self.is_alive(key) {
            return Ok(HostedRecovery::Attached);
        }
        let reservation = self.reserve_entry(key, None)?;
        match self
            .recovery_access(config)?
            .recover(&config.bindings, binding)?
        {
            Adoption::Live(process) => {
                if let Err(error) =
                    self.publish_hosted(&reservation, process, hooks, None, &|| Ok(()))
                {
                    tracing::debug!(%error, "could not subscribe to the recovered terminal");
                    return Ok(HostedRecovery::Unavailable);
                }
                Ok(HostedRecovery::Attached)
            }
            Adoption::Exited => Ok(HostedRecovery::Exited),
            Adoption::Unavailable => Ok(HostedRecovery::Unavailable),
        }
    }

    fn recovery_access(&self, config: &HostConfig) -> Result<host_client::HostAccess> {
        use host_client::HostAccess;
        let access = {
            let mut recovery = self.recovering.lock().unwrap();
            if let Some(access) = recovery.as_ref().and_then(|state| state.access.clone()) {
                access
            } else {
                let mut cached = config.client.lock().unwrap_or_else(PoisonError::into_inner);
                let access = match cached.as_ref().filter(|client| client.active()) {
                    Some(client) => HostAccess::Live(client.clone()),
                    None => match config.paths.as_ref() {
                        Some(paths) => HostAccess::discover(paths, &config.bindings)?,
                        None => HostAccess::Unknown,
                    },
                };
                if let HostAccess::Live(client) = &access {
                    *cached = Some(client.clone());
                }
                if let Some(state) = recovery.as_mut() {
                    state.access = Some(access.clone());
                }
                access
            }
        };
        Ok(access)
    }

    fn forget_ended_host(&self, key: &str) -> Result<()> {
        if self
            .entry(key)
            .is_ok_and(|entry| entry.info.hosted && entry.exit_verified.load(Ordering::Acquire))
        {
            self.forget(key)?;
        }
        Ok(())
    }

    fn publish_reserved(&self, reservation: &Reservation<'_>, entry: &Arc<Entry>) -> bool {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(entries.get(reservation.key), Some(Slot::Starting(token)) if Arc::ptr_eq(token, &reservation.token))
        {
            return false;
        }
        entries.insert(reservation.key.to_owned(), Slot::Ready(entry.clone()));
        true
    }

    pub fn output_seq(&self, key: &str) -> Option<u64> {
        let entry = self.entry(key).ok()?;
        Some(entry.hosted()?.output_seq.load(Ordering::Acquire))
    }

    pub fn is_hosted(&self, key: &str) -> bool {
        self.entry(key).is_ok_and(|entry| entry.info.hosted)
    }

    pub(crate) fn has_host_binding(&self, key: &str) -> Result<bool> {
        Ok(self
            .host
            .get()
            .map(|host| host.bindings.get(key))
            .transpose()?
            .flatten()
            .is_some())
    }

    pub(crate) fn reserve_restore<'a>(&'a self, key: &'a str) -> Result<Reservation<'a>> {
        let limit = self
            .settings
            .as_ref()
            .map(|settings| settings.get().map(|s| s.terminal.max_terminals))
            .transpose()?
            .unwrap_or(256);
        self.reserve_entry(key, Some(limit))
    }

    fn reserve_entry<'a>(&'a self, key: &'a str, limit: Option<u16>) -> Result<Reservation<'a>> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(start_cancelled(key));
        }
        if entries.get(key).is_some_and(Slot::active) {
            return Err(CoreError::coded(
                ErrorCode::PtyAlreadyAlive,
                format!("PTY already alive: {key}"),
            ));
        }
        if let Some(limit) = limit {
            if entries.values().filter(|slot| slot.active()).count() >= usize::from(limit) {
                return Err(CoreError::coded(ErrorCode::TerminalLimit, format!("Too many terminals open (limit {limit}). Close one or raise the limit in Settings.")));
            }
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
        // after the environment is built: neither Termplex's own nor the launch settings' keeps these (S-AC-17)
        for name in &spec.env_remove {
            command.env_remove(name);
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
            #[cfg(feature = "testing")]
            exit_probe: Mutex::new(None),
            #[cfg(feature = "testing")]
            forget_probe: Mutex::new(None),
            info: PtyInfo {
                id: key.into(),
                pid: child.process_id(),
                started_at: chrono::Utc::now().to_rfc3339(),
                title: Some(spec.program),
                hosted: false,
                unjobbed: false,
                history_error: false,
            },
            backing: PtyBacking::Local(LocalPty {
                master: Mutex::new(Some(pair.master)),
                killer: Mutex::new(child),
                job: Mutex::new(job),
            }),
            writer: Mutex::new(Some(Input::spawn(writer, ()))),
            backlog: Mutex::new(Backlog::new(BACKLOG_CAP)),
            subscriber: Mutex::new(None),
            room: Condvar::new(),
            alive: AtomicBool::new(true),
            exit_verified: AtomicBool::new(false),
        });
        if !self.publish_reserved(&reservation, &entry) {
            entry.kill()?;
            if let PtyBacking::Local(local) = &entry.backing {
                let _ = local
                    .killer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .wait();
            }
            return Err(start_cancelled(key));
        }
        // ConPTY may keep the output pipe open until ClosePseudoConsole. Wait
        // separately so closing the master can run while the reader drains output.
        let waiting = entry.clone();
        let waiter = std::thread::spawn(move || {
            let PtyBacking::Local(local) = &waiting.backing else {
                unreachable!("local PTY waiter requires a local process");
            };
            // Keep access to the original Child for the kill fallback. In 0.9,
            // WinChildKiller::kill incorrectly reports successful termination as
            // an error; the original WinChild::kill avoids that cloned-killer bug.
            let status = loop {
                let mut child = local.killer.lock().unwrap_or_else(PoisonError::into_inner);
                match child.try_wait() {
                    Ok(Some(_)) => break child.wait(),
                    Err(error) => break Err(error),
                    Ok(None) => {}
                }
                drop(child);
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            let master = local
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
                let forwarder =
                    scope.spawn(move || forward_output(output_entry, reads, ACK_TIMEOUT));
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
            entry.finish(hooks, code, code.is_some());
        });
        Ok(())
    }

    /// Makes `on_data` the terminal's one view, which never reports a loss, and returns the backlog.
    pub fn subscribe(&self, key: &str, on_data: Box<dyn Fn(String) + Send>) -> Result<String> {
        self.replace_subscription(
            key,
            Subscription {
                id: self.next_subscription.fetch_add(1, Ordering::Relaxed),
                on_data: steady(on_data),
                on_lost: None,
                flow: None,
            },
        )
    }

    /// The view before it goes without a word: a newer view of the same terminal replaces it. A paced view owes the
    /// backlog it is about to get.
    fn replace_subscription(&self, key: &str, mut subscription: Subscription) -> Result<String> {
        let entry = self.entry(key)?;
        let backlog = entry.backlog.lock().unwrap_or_else(PoisonError::into_inner);
        let snapshot = backlog.snapshot();
        if let Some(flow) = subscription.flow.as_mut() {
            flow.given(snapshot.encode_utf16().count());
        }
        *entry
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(subscription);
        entry.room.notify_all();
        Ok(snapshot)
    }

    /// Gives `on_data` the backlog and then the live output, in that order, with no gap and no repeat: output that
    /// arrives while the backlog is being handed over waits for it. Returns the number of the view's subscription, which
    /// replaces any before it.
    pub fn watch(&self, key: &str, on_data: Subscriber, on_lost: OnLost) -> Result<u32> {
        self.watch_with(key, on_data, on_lost, None)
    }

    /// As `watch`, for a view that acknowledges with `ack` what it has parsed (S-RS-5): while it owes FLOW_HIGH units the
    /// program waits, and one silent for ACK_TIMEOUT is lost. Quick terminals and logins do not ack, so they `watch`.
    pub fn watch_paced(&self, key: &str, on_data: Subscriber, on_lost: OnLost) -> Result<u32> {
        self.watch_with(key, on_data, on_lost, Some(Flow::default()))
    }

    fn watch_with(
        &self,
        key: &str,
        on_data: Subscriber,
        on_lost: OnLost,
        flow: Option<Flow>,
    ) -> Result<u32> {
        let id = self.next_subscription.fetch_add(1, Ordering::Relaxed);
        let sink = Arc::new(Mutex::new(on_data));
        let backlog_turn = sink.lock().unwrap_or_else(PoisonError::into_inner);
        let live = sink.clone();
        let backlog = self.replace_subscription(
            key,
            Subscription {
                id,
                on_data: Box::new(move |data| {
                    (live.lock().unwrap_or_else(PoisonError::into_inner))(data)
                }),
                on_lost: Some(on_lost),
                flow,
            },
        )?;
        if !backlog.is_empty() && !backlog_turn(backlog) {
            // The view missed the backlog: as a missed chunk, once. Live output waiting for this turn holds the
            // subscriber lock, so the turn ends first; that output may find the loss first.
            drop(backlog_turn);
            let lost = self.take_subscription(key, id);
            if let Some(on_lost) = lost.and_then(|subscription| subscription.on_lost) {
                on_lost();
            }
        }
        Ok(id)
    }

    /// The view `subscription` parsed `units` more of its output (S-RS-5): a forwarder held for it goes on once it owes
    /// less than FLOW_LOW. Another view's number, a view that does not pace, or a terminal already gone: nothing to do.
    pub fn ack(&self, key: &str, subscription: u32, units: u32) -> Result<()> {
        let Ok(entry) = self.entry(key) else {
            return Ok(());
        };
        let mut subscriber = entry
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(flow) = subscriber
            .as_mut()
            .filter(|view| view.id == subscription)
            .and_then(|view| view.flow.as_mut())
        {
            flow.acked(units as usize);
            entry.room.notify_all();
        }
        Ok(())
    }

    /// Ends the view's subscription `subscription` only: a newer view that replaced it stays (S-RS-4). A terminal
    /// already gone has nothing to end.
    pub fn detach(&self, key: &str, subscription: u32) -> Result<()> {
        // it ends without a word, dropped once the slot's lock is let go
        drop(self.take_subscription(key, subscription));
        Ok(())
    }

    /// Takes subscription `id` out of the terminal's view slot if it is still there: a newer one stays.
    fn take_subscription(&self, key: &str, id: u32) -> Option<Subscription> {
        let entry = self.entry(key).ok()?;
        let mut subscriber = entry
            .subscriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if subscriber
            .as_ref()
            .is_some_and(|subscription| subscription.id == id)
        {
            // a forwarder held for this view goes on
            entry.room.notify_all();
            subscriber.take()
        } else {
            None
        }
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
        self.queue_input(
            key,
            InputJob::Keys {
                data: data.to_owned(),
                permits,
            },
        )
    }
    /// Waits for the shell's writer to finish nonempty input. A timeout leaves delivery uncertain, and the writer
    /// keeps the permits until the job finishes or is dropped.
    pub(crate) fn write_confirmed(
        &self,
        key: &str,
        data: &str,
        permits: Vec<OperationPermit>,
    ) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let (reply, answer) = mpsc::channel();
        self.queue_input(
            key,
            InputJob::Confirmed {
                data: data.to_owned(),
                permits,
                reply,
            },
        )?;
        match answer.recv_timeout(self.input_stall()) {
            Ok(()) => Ok(()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(input_failed(key)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(CoreError::coded(
                ErrorCode::PtyInputStalled,
                format!("PTY input write did not finish: {key} (delivery uncertain)"),
            )),
        }
    }

    fn queue_input(&self, key: &str, job: InputJob) -> Result<()> {
        let entry = self.entry_for_write(key)?;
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
        input.jobs.try_send(job).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => stalled(key),
            mpsc::TrySendError::Disconnected(_) => input_failed(key),
        })
    }

    /// Refusals before the gate (no writer, the program ended) have not handed any bytes off. After the gate, an `Err`
    /// that `agents::is_unsent` knows put no byte in the terminal; any other may follow a partial write. The write
    /// waits behind earlier keys. A timeout after enqueue leaves delivery uncertain.
    pub(crate) fn write_gated(
        &self,
        guard: Delivery,
        data: &str,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        guard.check(false)?;
        let key = &guard.id;
        let entry = self.entry_for_write(key)?;
        if entry.info.hosted && data.len() > host_client::MAX_INPUT_BYTES {
            return Err(CoreError::Invalid(
                "guarded terminal input exceeds 64 KiB".into(),
            ));
        }
        let jobs = {
            let input = entry.writer.lock().unwrap_or_else(PoisonError::into_inner);
            input
                .as_ref()
                .filter(|_| entry.alive.load(Ordering::Acquire))
                .ok_or_else(|| exited(key))?
                .jobs
                .clone()
        };
        gate()?;
        if !self
            .entry_for_write(key)
            .is_ok_and(|current| Arc::ptr_eq(&current, &entry))
        {
            return Err(CoreError::Process(format!(
                "{}: the terminal is not taking input",
                crate::agents::UNSENT
            )));
        }
        let (reply, answer) = mpsc::channel();
        let job = InputJob::Gated {
            data: data.to_owned(),
            guard,
            reply,
        };
        let queued = if entry.info.hosted {
            self.write_hosted_guarded(&entry.info.id, job).is_ok()
        } else {
            jobs.try_send(job).is_ok()
        };
        // the thread may end once the PTY's own sender is gone
        drop(jobs);
        if !queued {
            return Err(CoreError::Process(format!(
                "{}: the terminal is not taking input",
                crate::agents::UNSENT
            )));
        }
        match answer.recv_timeout(self.write_wait()) {
            Ok(result) => result,
            Err(_) => Err(CoreError::Process(
                "terminal input write did not finish".into(),
            )),
        }
    }

    pub(crate) fn write_hosted_guarded(&self, key: &str, job: InputJob) -> Result<()> {
        if !self.is_hosted(key) || !matches!(&job, InputJob::Gated { .. }) {
            return Err(crate::sessions::input_guard::refused());
        }
        self.queue_input(key, job)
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

    pub(crate) fn host_view_open(
        &self,
        key: &str,
        from_seq: u64,
        cols: u16,
        rows: u16,
        on_data: ViewOutput,
        on_lost: ViewLost,
    ) -> Result<HostViewAttach> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(host_client::unavailable());
        }
        let entry = self.entry(key)?;
        let host = entry.hosted().ok_or_else(host_client::unavailable)?;
        if entry.alive.load(Ordering::Acquire) {
            host_client::expect_ok(host.send(Message::Resize { cols, rows })?)?;
        }
        self.host_views.open(
            key,
            host.client.clone(),
            &host.terminal,
            from_seq,
            on_data,
            on_lost,
        )
    }

    pub fn resize(&self, key: &str, cols: u16, rows: u16) -> Result<()> {
        let entry = self.entry(key)?;
        let local = match &entry.backing {
            PtyBacking::Local(local) => local,
            PtyBacking::Hosted(host) => {
                return host_client::expect_ok(host.send(Message::Resize { cols, rows })?)
            }
        };
        let master = local.master.lock().unwrap_or_else(PoisonError::into_inner);
        master
            .as_ref()
            .ok_or_else(|| CoreError::coded(ErrorCode::PtyExited, format!("PTY exited: {key}")))?
            .resize(size(cols, rows))
            .map_err(pty_error)
    }

    #[cfg(feature = "testing")]
    pub fn probe_exit(&self, key: &str, probe: ExitProbe) {
        *self.entry(key).unwrap().exit_probe.lock().unwrap() = Some(probe);
    }
    #[cfg(feature = "testing")]
    pub fn probe_forget(&self, key: &str, probe: ForgetProbe) {
        *self.entry(key).unwrap().forget_probe.lock().unwrap() = Some(probe);
    }

    pub fn kill(&self, key: &str) -> Result<()> {
        self.kill_if_alive(key).map(|_| ())
    }

    /// Whether this call ended a live hosted PTY or requested termination of a live in-process PTY.
    pub(crate) fn kill_if_alive(&self, key: &str) -> Result<bool> {
        self.entry(key)?.kill()
    }
    pub(crate) fn kill_if_alive_after(
        &self,
        key: &str,
        before_wait: impl FnOnce(),
    ) -> Result<bool> {
        self.entry(key)?.kill_after(before_wait)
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
    pub(crate) fn matches_entry(&self, info: &PtyInfo) -> bool {
        self.entry(&info.id).is_ok_and(|entry| {
            entry.info.pid == info.pid && entry.info.started_at == info.started_at
        })
    }
    pub(crate) fn confirm_local_exit(&self, key: &str) -> Result<()> {
        let entry = self.entry(key)?;
        let PtyBacking::Local(local) = &entry.backing else {
            return Ok(());
        };
        let deadline = Instant::now() + HOST_END_WAIT;
        loop {
            if entry.exit_verified.load(Ordering::Acquire)
                || local
                    .killer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .try_wait()?
                    .is_some()
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(CoreError::DeadlineExceeded);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    /// Reconcile the application registry with the authenticated host before presenting counts.
    pub fn list_checked(&self) -> Result<Vec<PtyInfo>> {
        let mut infos = self.list();
        let Some(config) = self.host.get() else {
            return Ok(infos);
        };
        let bindings: Vec<_> = config
            .bindings
            .list()?
            .into_iter()
            .filter(|binding| binding.phase != BindingPhase::Ended)
            .collect();
        infos.retain(|info| !info.hosted);
        if bindings.is_empty() {
            return Ok(infos);
        }
        let client = config
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|client| client.active())
            .cloned()
            .ok_or_else(host_client::unavailable)?;
        let terminals = client.list_terminals()?;
        let mut counted = std::collections::HashSet::new();
        for binding in bindings {
            let Some(terminal) = terminals
                .iter()
                .find(|terminal| terminal.terminal == binding.terminal)
            else {
                continue;
            };
            if terminal.state == TerminalState::Exited
                && !terminal.live_descendants
                && terminal.exit.is_some()
            {
                continue;
            }
            if !counted.insert(&terminal.terminal) {
                continue;
            }
            let mut info = self
                .entry(&binding.key)
                .ok()
                .filter(|entry| {
                    entry.hosted().is_some_and(|host| {
                        host.terminal == binding.terminal
                            && host.identity == (terminal.pid, terminal.creation_time)
                    })
                })
                .map(|entry| entry.info.clone())
                .ok_or_else(host_client::unavailable)?;
            info.unjobbed = terminal.unjobbed;
            info.history_error = terminal.history_error;
            infos.push(info);
        }
        infos.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(infos)
    }

    /// Discard a terminal only after its process stops. The closing slot reserves its key while the registry lock is
    /// released for the kill (S-RS-10). Failure leaves the original process and backlog reachable for a retry.
    pub fn forget(&self, key: &str) -> Result<()> {
        let entry = {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            match entries.get_mut(key) {
                None => {
                    drop(entries);
                    return self.forget_retained_host(key);
                }
                Some(Slot::Starting(_)) => {
                    entries.remove(key);
                    return Ok(());
                }
                Some(Slot::Closing(_)) => return Err(closing(key)),
                Some(slot) => {
                    let entry = slot.entry().expect("a ready slot has an entry").clone();
                    *slot = Slot::Closing(entry.clone());
                    entry
                }
            }
        };
        #[cfg(test)]
        {
            let hook = self.before_kill.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(key);
            }
        }
        let stopped = entry.kill_forget();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(entries.get(key), Some(Slot::Closing(current)) if Arc::ptr_eq(current, &entry))
        {
            if stopped.is_ok() {
                entries.remove(key);
            } else {
                entries.insert(key.to_owned(), Slot::CloseFailed(entry));
            }
        } else if stopped.is_ok() {
            return Err(CoreError::Conflict(format!(
                "PTY slot changed while closing: {key}"
            )));
        }
        stopped
    }

    fn forget_retained_host(&self, key: &str) -> Result<()> {
        let Some(config) = self.host.get() else {
            return Ok(());
        };
        let Some(binding) = config.bindings.get(key)? else {
            return Ok(());
        };
        if binding.phase != BindingPhase::Ended {
            return Err(host_client::unavailable());
        }
        let _reservation = self.reserve_entry(key, None)?;
        self.recovery_access(config)?
            .forget_ended(&config.bindings, &binding)
    }

    /// Whether the key has a terminal at all, running or ended.
    pub(crate) fn has(&self, key: &str) -> bool {
        self.entry(key).is_ok()
    }

    pub(crate) fn exit_verified(&self, key: &str) -> bool {
        self.entry(key)
            .is_ok_and(|entry| entry.exit_verified.load(Ordering::Acquire))
    }

    pub fn is_alive(&self, key: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .and_then(Slot::entry)
            .is_some_and(|entry| entry.alive.load(Ordering::Acquire))
    }

    /// Whether the live terminal `key` runs work beside its program (M27-T02): a process in its job other than the program
    /// itself, as a command a shell runs. One that ended, or never started, runs none. One whose job cannot be read, or
    /// whose program is in no job, cannot tell, which counts as work: a close asks first. So does a live `wsl.exe` (M27-T08b):
    /// what runs in the distro is in no job of ours, so its job holds `wsl.exe` alone however busy the shell is (the reference
    /// app skips the job census for WSL and asks, `terminal-host-process-inspection.ts:163-178`).
    pub fn runs_work(&self, key: &str) -> bool {
        let Ok(entry) = self.entry(key) else {
            return false;
        };
        if !entry.alive.load(Ordering::Acquire) {
            return false;
        }
        let program = entry.info.title.as_deref().map(std::path::Path::new);
        if program
            .and_then(std::path::Path::file_name)
            .is_some_and(|name| name.eq_ignore_ascii_case("wsl.exe"))
        {
            return true;
        }
        let PtyBacking::Local(local) = &entry.backing else {
            // The host owns the job handle. Treat live work as unknown for close confirmation.
            return true;
        };
        let ids = local
            .job
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ids();
        ids.is_none_or(|ids| ids.iter().any(|&pid| Some(pid) != entry.info.pid))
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
                let usage = match &entry.backing {
                    PtyBacking::Local(local) => match local.job.try_lock() {
                        Ok(job) => job.usage(),
                        Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner().usage(),
                        Err(std::sync::TryLockError::WouldBlock) => None,
                    },
                    PtyBacking::Hosted(_) => None,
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
            entries.retain(|_, slot| !matches!(slot, Slot::Starting(_)));
            entries.values().filter_map(Slot::entry).cloned().collect()
        };
        for entry in entries {
            if let Err(error) = entry.kill() {
                tracing::warn!(%error, "cannot kill PTY during shutdown");
            }
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn kill_all_and_wait(&self) {
        // Retain the child handles, including shells already killed but not yet reaped.
        let entries: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter_map(Slot::entry)
            .cloned()
            .collect();
        self.kill_all();
        let deadline = Instant::now() + Duration::from_secs(10);
        for entry in entries {
            loop {
                let exited = match &entry.backing {
                    PtyBacking::Local(local) => local
                        .killer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .try_wait()
                        .unwrap_or_else(|error| {
                            panic!("cannot wait for PTY process {:?}: {error}", entry.info.pid)
                        })
                        .is_some(),
                    PtyBacking::Hosted(_) => entry.exit_verified.load(Ordering::Acquire),
                };
                if exited {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "PTY process {:?} ({}) did not exit within 10 s",
                    entry.info.pid,
                    entry.info.id
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    pub(crate) fn end_hosted_for_quit(&self) {
        let entries: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter_map(Slot::entry)
            .filter(|entry| entry.hosted().is_some())
            .cloned()
            .collect();
        std::thread::scope(|scope| {
            for entry in entries {
                scope.spawn(move || {
                    if let Err(error) = entry.kill() {
                        tracing::warn!(%error, key = %entry.info.id, "cannot confirm hosted terminal ended on quit");
                    }
                });
            }
        });
    }
    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.host_views.close();
        let entries = {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            entries.retain(|_, slot| !matches!(slot, Slot::Starting(_)));
            entries
                .values()
                .filter_map(Slot::entry)
                .cloned()
                .collect::<Vec<_>>()
        };
        for entry in &entries {
            if let Some(host) = entry.hosted() {
                host.detaching.store(true, Ordering::Release);
                entry.alive.store(false, Ordering::Release);
                entry.reset_host_view();
                entry
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
            }
        }
        if let Some(host) = self.host.get() {
            if let Some(client) = host
                .client
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
            {
                client.detach();
            }
        }
        for entry in entries {
            if entry.hosted().is_none() {
                if let Err(error) = entry.kill() {
                    tracing::warn!(%error, "cannot kill PTY during shutdown");
                }
            }
        }
    }

    fn entry(&self, key: &str) -> Result<Arc<Entry>> {
        self.find_entry(key, false)
    }
    fn entry_for_write(&self, key: &str) -> Result<Arc<Entry>> {
        self.find_entry(key, true)
    }
    fn find_entry(&self, key: &str, write: bool) -> Result<Arc<Entry>> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if write && matches!(entries.get(key), Some(Slot::Closing(_))) {
            return Err(closing(key));
        }
        entries
            .get(key)
            .and_then(Slot::entry)
            .cloned()
            .ok_or_else(|| {
                CoreError::coded(ErrorCode::PtyNotFound, format!("not found: PTY: {key}"))
            })
    }
}

fn closing(key: &str) -> CoreError {
    CoreError::Conflict(format!("PTY is closing: {key}"))
}

fn start_cancelled(key: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::PtyStartCancelled,
        format!("PTY start cancelled: {key}"),
    )
}

fn host_spec(spec: PtySpec, end_mode: EndMode) -> Spec {
    let PtySpec {
        program,
        args,
        cwd,
        mut env,
        env_remove,
        cols,
        rows,
    } = spec;
    let program = crate::proc::resolve_program(&program).unwrap_or_else(|| PathBuf::from(program));
    env.retain(|(name, _)| {
        !env_remove
            .iter()
            .any(|remove| name.to_lowercase() == remove.to_lowercase())
    });
    env.push(("TERM".into(), "xterm-256color".into()));
    Spec {
        program,
        args,
        cwd,
        env,
        env_remove,
        cols,
        rows,
        end_mode,
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The PATH a PTY starts with when its spec leaves PATH alone: portable-pty's own (this process' environment, then the
/// system's and the user's from the registry), so a tool installed since Termplex started is found. `shell_wrappers` puts
/// the `claude` / `codex` wrappers in front of it (S-AC-2).
pub(crate) fn base_path() -> Option<std::ffi::OsString> {
    CommandBuilder::new("cmd.exe")
        .get_env("PATH")
        .map(std::ffi::OsStr::to_os_string)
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
                    env_remove: Vec::new(),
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
                    env_remove: Vec::new(),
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
            env_remove: Vec::new(),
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
        // Force a stale completion to exercise the ownership check even if a slot was replaced.
        manager.entries.lock().unwrap().remove("one");
        manager.open("one", spec(), PtyHooks::none()).unwrap();
        let replacement = manager.entry("one").unwrap();
        release_tx.send(()).unwrap();
        assert!(forget.join().unwrap().is_err());
        assert!(Arc::ptr_eq(&replacement, &manager.entry("one").unwrap()));
        assert!(manager.is_alive("one"));
        ask.join().unwrap();
        manager.kill_all_and_wait();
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
            env_remove: Vec::new(),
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

    #[cfg(windows)]
    #[test]
    fn test_teardown_waits_for_every_killed_shell() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::{
            Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject,
        };

        let dir = crate::testing::temp_dir();
        let manager = PtyManager::new();
        manager.kill_all_and_wait();
        for key in ["one", "two"] {
            manager
                .open(
                    key,
                    PtySpec {
                        program: "cmd.exe".into(),
                        args: vec!["/D".into(), "/Q".into()],
                        cwd: dir.path().to_path_buf(),
                        env: vec![],
                        env_remove: Vec::new(),
                        cols: 80,
                        rows: 24,
                    },
                    PtyHooks::none(),
                )
                .unwrap();
        }
        let processes: Vec<_> = manager
            .list()
            .into_iter()
            .map(|info| {
                let pid = info.pid.unwrap();
                (pid, crate::testing::running_process(pid))
            })
            .collect();
        manager.kill("one").unwrap();
        manager.kill_all_and_wait();
        let exited: Vec<_> = processes
            .iter()
            // SAFETY: these are owned, live process handles with SYNCHRONIZE access.
            .map(|(_, process)| unsafe { WaitForSingleObject(process.as_raw_handle(), 0) })
            .collect();
        // Release the test folder even if teardown returned too early.
        manager.kill_all();
        for (_, process) in &processes {
            crate::testing::wait_for_process_exit_within(process, 10_000);
        }
        for ((pid, _), status) in processes.iter().zip(exited) {
            assert_eq!(
                status, WAIT_OBJECT_0,
                "teardown returned before process {pid} exited"
            );
        }
        manager.kill_all_and_wait();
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
            env_remove: Vec::new(),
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
            env_remove: Vec::new(),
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
                    env_remove: Vec::new(),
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

    /// A terminal whose program has ended, so the chunks a test publishes are its only output from then on.
    #[cfg(windows)]
    fn ended_pty(key: &str) -> (Arc<PtyManager>, Arc<Entry>) {
        let manager = PtyManager::new();
        let (exited, ended) = mpsc::channel();
        manager
            .open(
                key,
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/C".into(), "exit 0".into()],
                    cwd: std::env::temp_dir(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                PtyHooks {
                    on_bytes: Box::new(|_| {}),
                    on_exit: Box::new(move |_| {
                        let _ = exited.send(());
                    }),
                },
            )
            .unwrap();
        ended.recv_timeout(Duration::from_secs(10)).unwrap();
        let entry = manager.entry(key).unwrap();
        (manager, entry)
    }

    /// A view that keeps all it is given.
    #[cfg(windows)]
    fn keeper() -> (Arc<Mutex<String>>, Subscriber) {
        let kept = Arc::new(Mutex::new(String::new()));
        let sink = kept.clone();
        (
            kept,
            Box::new(move |data| {
                sink.lock().unwrap().push_str(&data);
                true
            }),
        )
    }

    // S-RS-4
    #[cfg(windows)]
    #[test]
    fn detach_drops_only_its_own_subscription() {
        let (manager, entry) = ended_pty("detach");
        let (older, first_view) = keeper();
        let (newer, second_view) = keeper();
        let first = manager
            .watch("detach", first_view, Box::new(|| {}))
            .unwrap();
        let second = manager
            .watch("detach", second_view, Box::new(|| {}))
            .unwrap();
        assert_ne!(first, second);
        // the older view's unmount comes after the newer view's open: the newer view keeps the output
        manager.detach("detach", first).unwrap();
        entry.publish("<kept>".into());
        assert!(newer.lock().unwrap().ends_with("<kept>"));
        assert!(!older.lock().unwrap().contains("<kept>"));
        manager.detach("detach", second).unwrap();
        entry.publish("<after>".into());
        assert!(
            !newer.lock().unwrap().contains("<after>"),
            "a detached view still gets the output"
        );
        // nothing is lost for the next view: the backlog has it
        let backlog = manager.subscribe("detach", Box::new(|_| {})).unwrap();
        assert!(backlog.ends_with("<kept><after>"));
        // a terminal already gone has nothing to end
        manager.forget("detach").unwrap();
        manager.detach("detach", second).unwrap();
    }

    // S-RS-4
    #[cfg(windows)]
    #[test]
    fn a_subscriber_that_fails_is_dropped_and_reported_once() {
        let (manager, entry) = ended_pty("lost");
        let calls = Arc::new(AtomicU32::new(0));
        let lost = Arc::new(AtomicU32::new(0));
        let (counted, reported) = (calls.clone(), lost.clone());
        manager
            .watch(
                "lost",
                // the view's channel fails on its third chunk (the backlog's turn, if any, is one)
                Box::new(move |_| counted.fetch_add(1, Ordering::SeqCst) + 1 != 3),
                Box::new(move || {
                    reported.fetch_add(1, Ordering::SeqCst);
                }),
            )
            .unwrap();
        for chunk in ["<1>", "<2>", "<3>", "<4>"] {
            entry.publish(chunk.into());
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            3,
            "a view that missed a chunk was given more"
        );
        assert_eq!(lost.load(Ordering::SeqCst), 1);
        let backlog = manager.subscribe("lost", Box::new(|_| {})).unwrap();
        assert!(
            backlog.ends_with("<1><2><3><4>"),
            "the backlog lost what the view missed"
        );
    }

    // S-RS-4: the guard. A view that opens again while the output goes on gets the backlog and then the live output,
    // with no chunk missing and none twice.
    #[cfg(windows)]
    #[test]
    fn reattach_replays_the_backlog_without_gap_or_repeat() {
        let (manager, entry) = ended_pty("reattach");
        let (_, first_view) = keeper();
        let first = manager
            .watch("reattach", first_view, Box::new(|| {}))
            .unwrap();
        entry.publish("<one>".into());
        manager.detach("reattach", first).unwrap();
        // nobody watches: only the backlog keeps this
        entry.publish("<two>".into());
        let (again, second_view) = keeper();
        let publisher = {
            let entry = entry.clone();
            std::thread::spawn(move || {
                for at in 0..200 {
                    entry.publish(format!("<live{at}>"));
                }
            })
        };
        manager
            .watch("reattach", second_view, Box::new(|| {}))
            .unwrap();
        publisher.join().unwrap();
        let seen = again.lock().unwrap().clone();
        let start = seen.find("<one>").expect("the backlog was replayed");
        let expected: String = std::iter::once("<one><two>".to_owned())
            .chain((0..200).map(|at| format!("<live{at}>")))
            .collect();
        assert_eq!(&seen[start..], expected);
    }

    /// S-RS-5: the forwarder of an ended terminal's entry, fed by the test as the reader would feed it, and a producer
    /// that sends `chunks` chunks of 16 Ki units, then `end`. The count is how many chunks it has handed over.
    #[cfg(windows)]
    fn fed_forwarder(
        entry: &Arc<Entry>,
        ack_timeout: Duration,
        chunks: usize,
        end: &'static str,
    ) -> (
        std::thread::JoinHandle<()>,
        std::thread::JoinHandle<()>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let (send, reads) = mpsc::sync_channel(16);
        let forwarding = entry.clone();
        let forwarder = std::thread::spawn(move || forward_output(&forwarding, reads, ack_timeout));
        let handed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = handed.clone();
        let producer = std::thread::spawn(move || {
            for _ in 0..chunks {
                send.send((Instant::now(), "x".repeat(16 * 1024))).unwrap();
                counted.fetch_add(1, Ordering::SeqCst);
            }
            send.send((Instant::now(), end.to_owned())).unwrap();
        });
        (forwarder, producer, handed)
    }

    /// What `read` gives once it has not changed for 300 ms (at most 10 s).
    #[cfg(windows)]
    fn settled(read: impl Fn() -> usize) -> usize {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last = read();
        let mut since = Instant::now();
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            let now = read();
            if now != last {
                (last, since) = (now, Instant::now());
            } else if since.elapsed() >= Duration::from_millis(300) {
                break;
            }
        }
        last
    }

    // S-RS-5
    #[cfg(windows)]
    #[test]
    fn reads_stop_at_high_and_resume_below_low() {
        let (manager, entry) = ended_pty("flow");
        let (kept, view) = keeper();
        let id = manager.watch_paced("flow", view, Box::new(|| {})).unwrap();
        // the view owes the backlog it was given (the ended shell's start); what the producer sends is ASCII, a unit a byte
        let (base_bytes, base) = {
            let kept = kept.lock().unwrap();
            (kept.len(), kept.encode_utf16().count())
        };
        let given = || base + kept.lock().unwrap().len() - base_bytes;
        let (forwarder, producer, handed) = fed_forwarder(&entry, ACK_TIMEOUT, 128, "<end>");
        let held = settled(given);
        // a turn of the forwarder can publish twice (a batch that fell due, then a full one) before it looks again
        assert!(
            (FLOW_HIGH..FLOW_HIGH + 2 * OUTPUT_CAP).contains(&held),
            "reads did not stop at FLOW_HIGH: the view was given {held} units"
        );
        assert!(
            handed.load(Ordering::SeqCst) < 128,
            "the reader was never held"
        );
        // owing FLOW_LOW exactly is not below it: still held
        manager
            .ack("flow", id, u32::try_from(held - FLOW_LOW).unwrap())
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            given(),
            held,
            "reads resumed before the view owed less than FLOW_LOW"
        );
        manager.ack("flow", id, 1).unwrap();
        let resumed = settled(given);
        assert!(resumed > held, "reads did not resume below FLOW_LOW");
        // a view that keeps acknowledging gets it all, in order
        let mut acked = held - FLOW_LOW + 1;
        let total = base + 128 * 16 * 1024 + "<end>".len();
        let deadline = Instant::now() + Duration::from_secs(20);
        while given() < total && Instant::now() < deadline {
            let now = given();
            manager
                .ack("flow", id, u32::try_from(now - acked).unwrap())
                .unwrap();
            acked = now;
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(given(), total);
        assert!(kept.lock().unwrap().ends_with("x<end>"));
        producer.join().unwrap();
        forwarder.join().unwrap();
    }

    // S-RS-5: the seam is the forwarder's timeout (200 ms here, ACK_TIMEOUT in the app)
    #[cfg(windows)]
    #[test]
    fn unacknowledged_output_for_5s_loses_the_subscription() {
        let (manager, entry) = ended_pty("stuck");
        let (kept, view) = keeper();
        let lost = Arc::new(AtomicU32::new(0));
        let reported = lost.clone();
        manager
            .watch_paced(
                "stuck",
                view,
                Box::new(move || {
                    reported.fetch_add(1, Ordering::SeqCst);
                }),
            )
            .unwrap();
        let started = Instant::now();
        let (forwarder, producer, _) =
            fed_forwarder(&entry, Duration::from_millis(200), 128, "<end>");
        // the view acknowledges nothing: held for the timeout, then the program runs on
        producer.join().unwrap();
        forwarder.join().unwrap();
        assert_eq!(
            lost.load(Ordering::SeqCst),
            1,
            "a view that acknowledged nothing for the timeout was not lost once"
        );
        assert!(started.elapsed() >= Duration::from_millis(200));
        let given = kept.lock().unwrap().len();
        assert!(
            given < FLOW_HIGH + 2 * OUTPUT_CAP,
            "the lost view was given {given} units"
        );
        let backlog = manager.subscribe("stuck", Box::new(|_| {})).unwrap();
        assert!(
            backlog.ends_with("x<end>"),
            "the output after the loss did not reach the backlog"
        );
    }

    // S-RS-5: the guard. Output nobody watches, or that goes to a view that does not pace (a quick terminal, a login),
    // is never held.
    #[cfg(windows)]
    #[test]
    fn no_subscriber_never_pauses() {
        let (manager, entry) = ended_pty("alone");
        let (kept, steady_view) = keeper();
        let id = manager
            .watch("alone", steady_view, Box::new(|| {}))
            .unwrap();
        // the backlog it was given: the ended shell's start
        let base = kept.lock().unwrap().len();
        for (round, end) in ["<steady>", "<nobody>"].into_iter().enumerate() {
            let started = Instant::now();
            let (forwarder, producer, _) = fed_forwarder(&entry, Duration::from_secs(30), 128, end);
            producer.join().unwrap();
            forwarder.join().unwrap();
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "round {round}: the output was held"
            );
            if round == 0 {
                assert_eq!(
                    kept.lock().unwrap().len(),
                    base + 128 * 16 * 1024 + end.len()
                );
                manager.detach("alone", id).unwrap();
            }
        }
        let backlog = manager.subscribe("alone", Box::new(|_| {})).unwrap();
        assert!(backlog.ends_with("x<nobody>"));
    }

    // S-RS-5: the guard. A view owing less than FLOW_HIGH gets a typed key's echo at once.
    #[cfg(windows)]
    #[test]
    fn typing_echo_is_never_held() {
        let (manager, entry) = ended_pty("echo");
        let (events, seen) = mpsc::channel::<String>();
        let id = manager
            .watch_paced(
                "echo",
                Box::new(move |data| events.send(data).is_ok()),
                Box::new(|| {}),
            )
            .unwrap();
        let (send, reads) = mpsc::sync_channel(16);
        let forwarding = entry.clone();
        let forwarder = std::thread::spawn(move || forward_output(&forwarding, reads, ACK_TIMEOUT));
        // the view owes the backlog it was given (the ended shell's start), then one unit short of FLOW_HIGH
        let base: usize = seen
            .try_iter()
            .map(|data| data.encode_utf16().count())
            .sum();
        send.send((Instant::now(), "x".repeat(FLOW_HIGH - 1 - base)))
            .unwrap();
        let mut owed = base;
        while owed < FLOW_HIGH - 1 {
            owed += seen.recv_timeout(Duration::from_secs(10)).unwrap().len();
        }
        std::thread::sleep(Duration::from_millis(50));
        let typed = Instant::now();
        send.send((Instant::now(), "a".into())).unwrap();
        assert_eq!(
            seen.recv_timeout(Duration::from_secs(2)).as_deref(),
            Ok("a"),
            "the echo was held"
        );
        assert!(typed.elapsed() < Duration::from_millis(500));
        manager
            .ack("echo", id, u32::try_from(FLOW_HIGH).unwrap())
            .unwrap();
        drop(send);
        forwarder.join().unwrap();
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
                    env_remove: Vec::new(),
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

    #[cfg(windows)]
    #[test]
    fn m33_shell_ack_waits_for_writer() {
        let pty = gated_pty("shell-ack");
        let writing = pty.manager.clone();
        let (done_tx, done) = mpsc::channel();
        let task = std::thread::spawn(move || {
            done_tx
                .send(writing.write_confirmed("shell-ack", "x", Vec::new()))
                .unwrap();
        });
        pty.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let early = done.recv_timeout(Duration::from_millis(100));
        pty.release.send(()).unwrap();
        task.join().unwrap();
        let delivered = done.try_recv();
        let writes = written_until(&pty.writes, "x");

        pty.manager.writer_for_test(
            "shell-ack",
            Box::new(std::io::Cursor::new(Box::<[u8]>::default())),
        );
        let failed = pty.manager.write_confirmed("shell-ack", "y", Vec::new());
        pty.manager.kill_all();

        assert!(
            matches!(early, Err(mpsc::RecvTimeoutError::Timeout)),
            "write returned before the sink completed: {early:?}"
        );
        delivered.unwrap().unwrap();
        assert_eq!(writes, ["x"]);
        assert!(
            matches!(
                failed,
                Err(CoreError::Coded {
                    code: ErrorCode::PtyInputFailed,
                    ..
                })
            ),
            "the failed sink returned {failed:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn m33_shell_ack_timeout_keeps_permit_until_delivery_finishes() {
        use crate::hosts::maintenance::{hold_for_op_until, permit};

        let host = "m33-shell-ack-timeout";
        let pty = gated_pty("shell-timeout");
        *pty.manager.input_stall.lock().unwrap() = Duration::from_millis(100);
        let writing = pty.manager.clone();
        let (done_tx, done) = mpsc::channel();
        let permit = permit(host).unwrap();
        let task = std::thread::spawn(move || {
            done_tx
                .send(writing.write_confirmed("shell-timeout", "x", vec![permit]))
                .unwrap();
        });
        pty.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let outcome = done.recv_timeout(Duration::from_secs(2));
        let still_admitted = hold_for_op_until(host, &|| true).is_none();
        pty.release.send(()).unwrap();
        task.join().unwrap();
        let writes = written_until(&pty.writes, "x");
        pty.manager.kill_all();

        assert!(
            matches!(
                outcome,
                Ok(Err(CoreError::Coded {
                    code: ErrorCode::PtyInputStalled,
                    ..
                }))
            ),
            "expected uncertain failure while the sink was paused: {outcome:?}"
        );
        assert!(still_admitted, "the writer dropped its permit on timeout");
        assert_eq!(writes, ["x"]);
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

    #[test]
    fn m33_guard_rechecks_at_writer() {
        use crate::sessions::terminal::ActivityTracker;
        for change in [
            "output",
            "permission",
            "question",
            "restart",
            "manual",
            "host",
            "ready",
            "drop-ready",
            "drop-stale",
        ] {
            let mut tracker = ActivityTracker::new(Duration::ZERO);
            tracker.hosted = Some(true);
            tracker.guard.output_seq = 42;
            tracker.guard.classify_idle();
            let trackers = Arc::new(Mutex::new(std::collections::HashMap::new()));
            let guard = Delivery::capture(&trackers, "s", &tracker.guard);
            trackers.lock().unwrap().insert("s".to_owned(), tracker);
            let (jobs, queue) = mpsc::channel();
            let (release, wait) = mpsc::channel();
            let writes = Arc::new(Mutex::new(Vec::new()));
            let sink = GatedSink {
                entered: None,
                release: None,
                writes: writes.clone(),
            };
            let writer = std::thread::spawn(move || {
                wait.recv().unwrap();
                write_input(InputSink::Local(Box::new(sink)), &queue, &Mutex::new(None)).unwrap();
            });
            let enqueue = || {
                let (reply, answer) = mpsc::channel();
                jobs.send(InputJob::Gated {
                    data: "yes".into(),
                    guard: guard.clone(),
                    reply,
                })
                .unwrap();
                answer
            };
            let answer = enqueue();
            let second = (change == "ready").then(enqueue);
            let answer = (!change.starts_with("drop")).then_some(answer);
            {
                let mut map = trackers.lock().unwrap();
                let current = map.get_mut("s").unwrap();
                match change {
                    "output" | "drop-stale" => current.guard.output_seq += 1,
                    "permission" => current.guard.pending_permission = true,
                    "question" => current.guard.pending_question = true,
                    "manual" => current.guard.invalidate(),
                    "restart" => {
                        current.guard.run_token = "other".into();
                        current.guard.classify_idle();
                    }
                    "host" => current.hosted = Some(false),
                    _ => {}
                }
            }
            drop(jobs);
            release.send(()).unwrap();
            writer.join().unwrap();
            let written = writes.lock().unwrap().concat().into_bytes();
            if matches!(change, "ready" | "drop-ready") {
                assert_eq!(written, b"yes");
                if let Some(answer) = answer {
                    answer.recv().unwrap().unwrap();
                }
            } else {
                assert_eq!(written, b"");
                if let Some(answer) = answer {
                    assert_eq!(
                        answer.recv().unwrap().unwrap_err().code(),
                        ErrorCode::InputRefusedPrompt
                    );
                }
            }
            if let Some(second) = second {
                assert_eq!(
                    second.recv().unwrap().unwrap_err().code(),
                    ErrorCode::InputRefusedPrompt
                );
            }
            assert_eq!(
                guard.lost_outcomes.load(Ordering::Relaxed),
                usize::from(change.starts_with("drop"))
            );
        }
    }

    // S-SH-4 (M27-T08b): the job of a WSL shell holds `wsl.exe` alone however busy the distro is, so a live one always counts
    // as running work (the reference app skips the job census for WSL and asks), and an ended one runs none. The program is
    // a stub named `wsl.exe` (a copy of cmd.exe in a temp folder), never the real one.
    #[cfg(windows)]
    #[test]
    fn a_wsl_terminal_always_runs_work_while_alive() {
        let dir = crate::testing::temp_dir();
        let stub = dir.path().join("wsl.exe");
        let system = std::env::var_os("SystemRoot").expect("SystemRoot");
        std::fs::copy(
            PathBuf::from(system).join("System32").join("cmd.exe"),
            &stub,
        )
        .unwrap();
        let manager = PtyManager::new();
        let (exited, ended) = mpsc::channel();
        let (output, seen) = keeper();
        manager
            .open(
                "tab:wsl",
                PtySpec {
                    program: stub.to_string_lossy().into_owned(),
                    args: vec![
                        "/D".into(),
                        "/Q".into(),
                        "/K".into(),
                        "echo stub-ready".into(),
                    ],
                    cwd: dir.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                PtyHooks {
                    on_bytes: Box::new(|_| {}),
                    on_exit: Box::new(move |_| {
                        let _ = exited.send(());
                    }),
                },
            )
            .unwrap();
        manager.watch("tab:wsl", seen, Box::new(|| {})).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !output.lock().unwrap().contains("stub-ready") {
            assert!(Instant::now() < deadline, "the stub never started");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            manager.runs_work("tab:wsl"),
            "a live WSL shell always counts as busy"
        );
        manager.write("tab:wsl", "exit\r\n").unwrap();
        ended.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!manager.runs_work("tab:wsl"), "an ended one runs nothing");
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

    // S-VI-11, S-SV-3
    #[cfg(windows)]
    #[test]
    fn backlog_tail_is_read_only_and_char_safe() {
        let (manager, entry) = ended_pty("t12-tail");
        *entry.backlog.lock().unwrap() = Backlog::new(BACKLOG_CAP);
        entry.backlog.lock().unwrap().push("aẫb");
        let before = manager.list();
        assert_eq!(manager.backlog_tail("t12-tail", 3).as_deref(), Some("b"));
        assert_eq!(manager.backlog_tail("t12-tail", 4).as_deref(), Some("ẫb"));
        assert_eq!(manager.backlog_tail("t12-tail", 0).as_deref(), Some(""));
        assert_eq!(manager.backlog_tail("missing", 3), None);
        assert_eq!(entry.backlog.lock().unwrap().snapshot(), "aẫb");
        assert_eq!(
            serde_json::to_value(manager.list()).unwrap(),
            serde_json::to_value(before).unwrap()
        );
        assert!(!manager.is_alive("t12-tail"));
    }

    // S-VI-11, S-SV-3
    #[cfg(windows)]
    #[test]
    fn session_peek_tail_only_for_shell_terminals() {
        use crate::model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode};
        let dir = crate::testing::temp_dir();
        let mut core = crate::Core::open_with_runtime(
            dir.path(),
            crate::events::RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let folder = dir.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: folder.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let (manager, entry) = ended_pty("t12-source");
        core.pty = manager;
        *entry.backlog.lock().unwrap() = Backlog::new(BACKLOG_CAP);
        entry
            .backlog
            .lock()
            .unwrap()
            .push("old\n\x1b[32mone\x1b[0m\ntwo\nthree\n");
        for (agent, mode, expected) in [
            (
                AgentKind::Blank,
                SessionMode::Terminal,
                serde_json::json!(["one", "two", "three"]),
            ),
            (
                AgentKind::Claude,
                SessionMode::Terminal,
                serde_json::json!([]),
            ),
            (AgentKind::Claude, SessionMode::Chat, serde_json::json!([])),
        ] {
            let session = core
                .sessions
                .create(CreateSessionInput {
                    project_id: project.id.clone(),
                    agent,
                    mode,
                    ..Default::default()
                })
                .unwrap();
            let key = crate::sessions::terminal::terminal_key(&session);
            core.pty
                .entries
                .lock()
                .unwrap()
                .insert(key, Slot::Ready(entry.clone()));
            let before = core.sessions.get(&session.id).unwrap();
            let peek = serde_json::to_value(core.session_peek(&session.id, None).unwrap()).unwrap();
            assert_eq!(
                peek["terminal_tail"], expected,
                "agent={agent:?}/mode={mode:?}"
            );
            let after = core.sessions.get(&session.id).unwrap();
            assert_eq!((after.unread, after.state), (before.unread, before.state));
        }
    }

    // S-SV-5
    #[test]
    fn session_peek_returns_up_to_requested_shell_lines() {
        use crate::model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode};
        let dir = crate::testing::temp_dir();
        let mut core = crate::Core::open_with_runtime(
            dir.path(),
            crate::events::RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let folder = dir.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: folder.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Blank,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        let (manager, entry) = ended_pty("board-tail");
        core.pty = manager;
        let lines: Vec<String> = (1..=20).map(|n| format!("line {n}")).collect();
        *entry.backlog.lock().unwrap() = Backlog::new(BACKLOG_CAP);
        entry.backlog.lock().unwrap().push(&lines.join("\n"));
        core.pty.entries.lock().unwrap().insert(
            crate::sessions::terminal::terminal_key(&session),
            Slot::Ready(entry),
        );
        for (requested, expected) in [(Some(10), 10), (Some(99), 14), (None, 3), (Some(0), 1)] {
            assert_eq!(
                core.session_peek(&session.id, requested)
                    .unwrap()
                    .terminal_tail,
                lines[20 - expected..]
            );
        }
    }
}
