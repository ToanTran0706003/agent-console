use crate::backend::{TerminalBackend, TerminalProcess};
use crate::controller::Controller;
use crate::end::{EndAction, EndState};
use crate::history::History;
pub use crate::input::PendingWrite;
use crate::input::Writer;
use crate::output::{Output, MIN_RING};
use crate::protocol::{
    is_terminal_id, ErrorKind, ExitInfo, Frame, Guard, Header, HostError, HostResult, Message,
    SignalKind, Spec, TerminalInfo, TerminalState,
};
use crate::subscriptions::{missing, CHUNK};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Condvar, Mutex, Weak,
};
use std::time::{Duration, Instant};

type Claim = (u64, u64);

#[cfg(not(windows))]
struct UnavailableBackend;
#[cfg(not(windows))]
impl TerminalBackend for UnavailableBackend {}

#[derive(Default)]
pub struct TerminalOutput {
    progress: Mutex<Progress>,
    resumed: Condvar,
    history: Option<Mutex<History>>,
    history_error: AtomicBool,
    budget: Option<Arc<RingBudget>>,
}

#[derive(Default)]
struct Progress {
    output: Output,
    ending: bool,
    root_exit: Option<ExitInfo>,
}

impl TerminalOutput {
    fn new(mut output: Output, budget: Arc<RingBudget>) -> Arc<Self> {
        let terminal = Arc::new(Self {
            history_error: AtomicBool::new(output.history_error()),
            history: output.take_history().map(Mutex::new),
            progress: Mutex::new(Progress {
                output,
                ..Progress::default()
            }),
            budget: Some(budget.clone()),
            resumed: Condvar::new(),
        });
        budget.add(&terminal);
        terminal
    }

    pub fn record(&self, bytes: &[u8]) -> bool {
        let history = self.history.as_ref().map(|history| history.lock().unwrap());
        let Ok(end) = self.progress.lock().unwrap().output.push(bytes) else {
            return false;
        };
        if let Some(mut history) = history {
            let mut seq = end - bytes.len() as u64;
            let now = Instant::now();
            for chunk in bytes.chunks(CHUNK) {
                seq += chunk.len() as u64;
                history.push(seq, chunk, now);
            }
            self.history_error.store(history.error, Ordering::Relaxed);
        }
        let mut progress = self.progress.lock().unwrap();
        while progress.output.paused() {
            let (mut next, _) = self
                .resumed
                .wait_timeout(progress, Duration::from_millis(50))
                .unwrap();
            next.output.tick_viewers(Instant::now());
            progress = next;
        }
        true
    }

    #[cfg(windows)]
    pub(crate) fn note_root_exit(&self, exit: ExitInfo) -> ExitInfo {
        self.progress
            .lock()
            .unwrap()
            .root_exit
            .get_or_insert(exit)
            .clone()
    }

    pub(crate) fn drain(&self) {
        self.progress.lock().unwrap().output.drain();
        self.resumed.notify_all();
    }

    /// Publish the single final exit once the reader has drained.
    pub fn finish(&self, exit: ExitInfo) -> bool {
        let mut history = self.history.as_ref().map(|history| history.lock().unwrap());
        if self.progress.lock().unwrap().output.exit().is_some() {
            return false;
        }
        if let Some(history) = &mut history {
            history.flush(Instant::now(), true);
            self.history_error.store(history.error, Ordering::Relaxed);
        }
        let mut progress = self.progress.lock().unwrap();
        if progress.output.exit().is_some() {
            return false;
        }
        progress.output.finish(exit);
        progress.output.set_ring_limit(MIN_RING);
        drop(progress);
        self.resumed.notify_all();
        if let Some(budget) = &self.budget {
            budget.remove(self);
        }
        true
    }

    fn tick(&self, now: Instant) {
        self.progress.lock().unwrap().output.tick_viewers(now);
        self.resumed.notify_all();
        if let Some(history) = &self.history {
            if let Ok(mut history) = history.try_lock() {
                history.flush(now, false);
                self.history_error.store(history.error, Ordering::Relaxed);
            }
        }
    }

    fn unsubscribe(&self, subscription: u64) -> HostResult<()> {
        let result = self
            .progress
            .lock()
            .unwrap()
            .output
            .unsubscribe(subscription);
        self.resumed.notify_all();
        result
    }

    pub(crate) fn admit_input(&self, guard: Guard, expected: Option<u64>) -> HostResult<()> {
        let progress = self.progress.lock().unwrap();
        if progress.output.exit().is_some() || progress.root_exit.is_some() || progress.ending {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "terminal is not accepting input",
            ));
        }
        if guard == Guard::NoPrompt {
            match expected {
                Some(seq) if seq == progress.output.seq() => {}
                Some(seq) if seq > progress.output.seq() => {
                    return Err(HostError::new(
                        ErrorKind::Invalid,
                        "expected output is ahead of the host",
                    ))
                }
                _ => {
                    return Err(HostError::new(
                        ErrorKind::UnseenOutput,
                        "terminal output has not been seen",
                    ))
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct RingBudget(Mutex<Vec<Weak<TerminalOutput>>>);

impl RingBudget {
    fn add(&self, output: &Arc<TerminalOutput>) {
        let mut live = self.0.lock().unwrap();
        live.push(Arc::downgrade(output));
        Self::rebalance(&mut live);
    }

    fn remove(&self, output: &TerminalOutput) {
        let mut live = self.0.lock().unwrap();
        live.retain(|entry| !std::ptr::eq(entry.as_ptr(), output));
        Self::rebalance(&mut live);
    }

    fn rebalance(live: &mut Vec<Weak<TerminalOutput>>) {
        live.retain(|entry| entry.strong_count() != 0);
        let limit = Output::ring_limit(live.len());
        for output in live.iter().filter_map(Weak::upgrade) {
            let mut progress = output.progress.lock().unwrap();
            if progress.output.exit().is_none() {
                progress.output.set_ring_limit(limit);
            }
        }
    }
}

struct Terminal {
    spec: Arc<Spec>,
    process: Arc<dyn TerminalProcess>,
    output: Arc<TerminalOutput>,
    writer: Writer,
    size: Mutex<(u16, u16)>,
    operations: Mutex<()>,
    end: Mutex<Option<EndState>>,
}

impl Terminal {
    fn info(&self, terminal: &str) -> TerminalInfo {
        let (pid, creation_time) = self.process.identity();
        let (cols, rows) = *self.size.lock().unwrap();
        let live_descendants = self.process.live_descendants();
        let progress = self.output.progress.lock().unwrap();
        let final_exit = progress.output.exit();
        let state = if final_exit.is_some() {
            TerminalState::Exited
        } else if progress.ending {
            TerminalState::Ending
        } else {
            TerminalState::Running
        };
        let exit = if progress.ending {
            final_exit
        } else {
            final_exit.or_else(|| progress.root_exit.clone())
        };
        TerminalInfo {
            terminal: terminal.into(),
            pid,
            creation_time,
            state,
            cols,
            rows,
            seq: progress.output.seq(),
            unjobbed: self.process.unjobbed(),
            history_error: self.output.history_error.load(Ordering::Relaxed),
            live_descendants,
            exit,
        }
    }

    fn advance_end(&self, now: Instant, requested: bool) {
        let mut ending = self.end.lock().unwrap();
        if !requested && ending.is_none() {
            return;
        }
        let progress = self.output.progress.lock().unwrap();
        let finished = progress.output.exit().is_some();
        let root_exited = finished || progress.root_exit.is_some();
        drop(progress);
        if finished && !self.process.live_descendants() {
            return;
        }
        if requested && ending.is_none() {
            *ending = Some(EndState::begin(now, self.spec.end_mode));
        }
        let Some(state) = ending.as_mut() else {
            return;
        };
        let action = if requested && state.force_issued() {
            EndAction::TerminateJob
        } else {
            state.next(
                now,
                root_exited,
                finished && !self.process.live_descendants(),
            )
        };
        // A failed action keeps the original scope. A later End can retry the force step.
        let _ = self.process.end_action(action, self.spec.end_mode);
    }
}

enum Slot {
    Starting(Arc<Spec>),
    Ready(Arc<Terminal>),
    Forgotten,
}

pub struct Terminals {
    root: PathBuf,
    entries: Mutex<HashMap<String, Slot>>,
    started: Condvar,
    controller: Arc<Mutex<Controller>>,
    backend: Arc<dyn TerminalBackend>,
    budget: Arc<RingBudget>,
    views: Mutex<HashMap<u64, VecDeque<View>>>,
    next_view: AtomicU64,
}

#[derive(Clone)]
struct View {
    id: u64,
    terminal: String,
    output: Arc<TerminalOutput>,
}

impl Terminals {
    pub fn new(root: PathBuf) -> HostResult<Self> {
        #[cfg(windows)]
        let backend = crate::windows_conpty::NativeBackend;
        #[cfg(not(windows))]
        let backend = UnavailableBackend;
        Self::with_backend(root, Arc::new(backend))
    }

    pub fn with_backend(root: PathBuf, backend: Arc<dyn TerminalBackend>) -> HostResult<Self> {
        if !root.is_absolute() || !root.is_dir() {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "invalid terminal host root",
            ));
        }
        let root = root
            .parent()
            .filter(|parent| parent.file_name().is_some_and(|name| name == "host"))
            .and_then(|parent| parent.parent())
            .map(PathBuf::from)
            .unwrap_or(root);
        Ok(Self {
            root,
            entries: Mutex::default(),
            started: Condvar::new(),
            controller: Arc::default(),
            backend,
            budget: Arc::default(),
            views: Mutex::default(),
            next_view: AtomicU64::new(1),
        })
    }

    pub fn controller(&self) -> &Mutex<Controller> {
        &self.controller
    }

    pub fn connect(&self, connection: u64) {
        self.views.lock().unwrap().entry(connection).or_default();
    }

    pub fn disconnect(&self, connection: u64) {
        self.controller.lock().unwrap().disconnect(connection);
        self.retire_views(connection);
    }

    pub fn retire_views(&self, connection: u64) {
        // Remove the slot so a dispatch racing takeover cannot add another view.
        let views = self.views.lock().unwrap().remove(&connection);
        for view in views.into_iter().flatten() {
            let _ = view.output.unsubscribe(view.id);
        }
    }

    pub fn has_views(&self, connection: u64) -> bool {
        self.views
            .lock()
            .unwrap()
            .get(&connection)
            .is_some_and(|views| !views.is_empty())
    }

    fn subscribe(&self, connection: u64, terminal: &str, from_seq: u64) -> HostResult<u64> {
        let output = self.find(terminal)?.output.clone();
        let id = self
            .next_view
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| HostError::new(ErrorKind::Io, "subscription ids exhausted"))?;
        let mut progress = output.progress.lock().unwrap();
        let mut connections = self.views.lock().unwrap();
        let views = connections.get_mut(&connection).ok_or_else(missing)?;
        if views.len() >= 128 {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "connection has too many subscriptions",
            ));
        }
        progress.output.subscribe_as(connection, id, from_seq)?;
        views.push_back(View {
            id,
            terminal: terminal.to_ascii_lowercase(),
            output: output.clone(),
        });
        Ok(id)
    }

    fn view(&self, connection: u64, terminal: &str, id: u64) -> HostResult<View> {
        self.views
            .lock()
            .unwrap()
            .get(&connection)
            .and_then(|views| {
                views
                    .iter()
                    .find(|view| view.id == id && view.terminal.eq_ignore_ascii_case(terminal))
            })
            .cloned()
            .ok_or_else(missing)
    }

    fn remove_view(&self, connection: u64, id: u64) {
        if let Some(views) = self.views.lock().unwrap().get_mut(&connection) {
            views.retain(|view| view.id != id);
        }
    }

    fn ack(&self, connection: u64, terminal: &str, id: u64, seq: u64) -> HostResult<()> {
        let view = self.view(connection, terminal, id)?;
        let result = view.output.progress.lock().unwrap().output.ack(id, seq);
        view.output.resumed.notify_all();
        result
    }

    fn unsubscribe(&self, connection: u64, terminal: &str, id: u64) -> HostResult<()> {
        let view = self.view(connection, terminal, id)?;
        let result = view.output.unsubscribe(id);
        self.remove_view(connection, id);
        result
    }

    pub fn next_event(&self, connection: u64, now: Instant) -> Option<Frame> {
        let views = {
            let mut connections = self.views.lock().unwrap();
            let views = connections.get_mut(&connection)?;
            if views.is_empty() {
                return None;
            }
            let candidates = views.clone();
            views.rotate_left(1);
            candidates
        };
        for view in views {
            let Ok(mut progress) = view.output.progress.try_lock() else {
                continue;
            };
            let event = progress.output.next_event(view.id, now);
            let still_active = progress.output.contains(view.id);
            drop(progress);
            if !still_active {
                self.remove_view(connection, view.id);
            }
            if let Some((message, body)) = event {
                if !still_active {
                    view.output.resumed.notify_all();
                }
                return Some(Frame {
                    header: Header {
                        id: 0,
                        terminal: Some(view.terminal),
                        epoch: None,
                        message,
                    },
                    body,
                });
            }
        }
        None
    }

    pub fn tick(&self, now: Instant) {
        let terminals = self
            .entries
            .lock()
            .unwrap()
            .values()
            .filter_map(|slot| match slot {
                Slot::Ready(terminal) => Some(terminal.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        for terminal in terminals {
            terminal.output.tick(now);
            terminal.advance_end(now, false);
        }
    }

    pub fn has_owned_work(&self) -> bool {
        self.entries
            .lock()
            .unwrap()
            .values()
            .any(|slot| match slot {
                Slot::Starting(_) => true,
                Slot::Ready(terminal) => terminal
                    .output
                    .progress
                    .lock()
                    .unwrap()
                    .output
                    .exit()
                    .is_none(),
                Slot::Forgotten => false,
            })
    }

    pub fn dispatch(&self, connection: u64, epoch: u64, frame: Frame) -> HostResult<Frame> {
        let Header {
            id,
            terminal,
            epoch: request_epoch,
            message,
        } = frame.header;
        if matches!(message, Message::List) {
            return Ok(reply(
                id,
                None,
                Message::Listed {
                    terminals: self.list(),
                },
            ));
        }
        if !matches!(
            message,
            Message::CreateOrAttach { .. }
                | Message::Write { .. }
                | Message::Resize { .. }
                | Message::Signal { .. }
                | Message::Forget
                | Message::Subscribe { .. }
                | Message::Ack { .. }
                | Message::Unsubscribe { .. }
        ) {
            return Err(HostError::new(ErrorKind::Invalid, "operation unavailable"));
        }
        let target = terminal
            .as_deref()
            .filter(|id| is_terminal_id(id))
            .ok_or_else(|| HostError::new(ErrorKind::Invalid, "invalid terminal id"))?;
        let claim = Some((connection, epoch));
        let result = if request_epoch != Some(epoch) {
            Err(HostError::new(
                ErrorKind::Replaced,
                "controller epoch is stale",
            ))
        } else {
            self.authorize(claim).and_then(|()| match message {
                Message::CreateOrAttach { spec, attach_only } => self
                    .create(target, spec, attach_only, claim)
                    .map(|(info, created)| Message::Attached { info, created }),
                Message::Write { guard, expect_seq } => self
                    .queue_write(connection, epoch, target, frame.body, guard, expect_seq)?
                    .wait()
                    .map(|bytes| Message::Written { bytes }),
                Message::Resize { cols, rows } => self
                    .resize_owned(target, cols, rows, claim)
                    .map(|()| Message::Ok),
                Message::Signal { kind } => {
                    self.signal_owned(target, kind, claim).map(|()| Message::Ok)
                }
                Message::Forget => self.forget_owned(target, claim).map(|()| Message::Ok),
                Message::Subscribe { from_seq } => self
                    .subscribe(connection, target, from_seq)
                    .map(|subscription| Message::Subscribed { subscription }),
                Message::Ack { subscription, seq } => self
                    .ack(connection, target, subscription, seq)
                    .map(|()| Message::Ok),
                Message::Unsubscribe { subscription } => self
                    .unsubscribe(connection, target, subscription)
                    .map(|()| Message::Ok),
                _ => unreachable!("validated terminal operation"),
            })
        };
        let message = match result {
            Ok(message) => message,
            Err(error) if matches!(error.code, ErrorKind::Replaced | ErrorKind::UnseenOutput) => {
                Message::Refused { reason: error.code }
            }
            Err(error) => return Err(error),
        };
        Ok(reply(id, terminal, message))
    }

    pub fn create_or_attach(
        &self,
        terminal: &str,
        spec: Option<Spec>,
        attach_only: bool,
    ) -> HostResult<(TerminalInfo, bool)> {
        self.create(terminal, spec, attach_only, None)
    }

    fn create(
        &self,
        terminal: &str,
        spec: Option<Spec>,
        attach_only: bool,
        claim: Option<Claim>,
    ) -> HostResult<(TerminalInfo, bool)> {
        if !is_terminal_id(terminal) {
            return Err(HostError::new(ErrorKind::Invalid, "invalid terminal id"));
        }
        let canonical = terminal.to_ascii_lowercase();
        let terminal = canonical.as_str();
        let spec = spec.map(Arc::new);
        let mut entries = self.entries.lock().unwrap();
        let launch = loop {
            match entries.get(terminal) {
                Some(Slot::Ready(existing)) => {
                    self.authorize(claim)?;
                    check_spec(spec.as_deref(), &existing.spec)?;
                    let existing = existing.clone();
                    drop(entries);
                    return Ok((existing.info(terminal), false));
                }
                Some(Slot::Starting(pending)) => {
                    check_spec(spec.as_deref(), pending)?;
                    entries = self.started.wait(entries).unwrap();
                }
                Some(Slot::Forgotten) => {
                    return Err(HostError::new(
                        ErrorKind::Conflict,
                        "terminal id was already used",
                    ))
                }
                None => {
                    let launch = spec.as_ref().filter(|_| !attach_only).ok_or_else(|| {
                        HostError::new(ErrorKind::Missing, "terminal does not exist")
                    })?;
                    validate_size(launch.cols, launch.rows)?;
                    if launch.program.as_os_str().is_empty()
                        || !launch.cwd.is_absolute()
                        || !launch.cwd.is_dir()
                    {
                        return Err(HostError::new(
                            ErrorKind::Invalid,
                            "invalid terminal launch path",
                        ));
                    }
                    self.authorize(claim)?;
                    entries.insert(terminal.into(), Slot::Starting(launch.clone()));
                    break launch.clone();
                }
            }
        };
        drop(entries);

        let result = self.spawn(terminal, launch);
        let mut entries = self.entries.lock().unwrap();
        match &result {
            Ok(ready) => {
                entries.insert(terminal.into(), Slot::Ready(ready.clone()));
            }
            Err(_) => {
                entries.remove(terminal);
            }
        }
        self.started.notify_all();
        drop(entries);
        result.map(|ready| (ready.info(terminal), true))
    }

    fn spawn(&self, id: &str, spec: Arc<Spec>) -> HostResult<Arc<Terminal>> {
        let output = TerminalOutput::new(
            Output::new(id.into(), self.root.clone())?,
            self.budget.clone(),
        );
        let start = Writer::start(self.controller.clone(), output.clone(), || {
            self.backend.spawn(&spec, output.clone())
        });
        if start.is_err() {
            self.budget.remove(&output);
        }
        let (writer, process) = start?;
        let size = Mutex::new((spec.cols, spec.rows));
        Ok(Arc::new(Terminal {
            spec,
            process,
            output,
            writer,
            size,
            operations: Mutex::default(),
            end: Mutex::default(),
        }))
    }

    pub fn list(&self) -> Vec<TerminalInfo> {
        let mut terminals = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready(terminal) => Some((key.clone(), terminal.clone())),
                _ => None,
            })
            .collect::<Vec<_>>();
        terminals.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        terminals
            .into_iter()
            .map(|(id, terminal)| terminal.info(&id))
            .collect()
    }

    pub fn write(
        &self,
        terminal: &str,
        bytes: &[u8],
        guard: Guard,
        expect_seq: Option<u64>,
    ) -> HostResult<u32> {
        let claim = self.controller.lock().unwrap().owner();
        let (connection, epoch) =
            claim.ok_or_else(|| HostError::new(ErrorKind::Replaced, "controller is absent"))?;
        self.queue_write(
            connection,
            epoch,
            terminal,
            bytes.to_vec(),
            guard,
            expect_seq,
        )?
        .wait()
    }

    pub fn queue_write(
        &self,
        connection: u64,
        epoch: u64,
        terminal: &str,
        bytes: Vec<u8>,
        guard: Guard,
        expect_seq: Option<u64>,
    ) -> HostResult<PendingWrite> {
        self.authorize(Some((connection, epoch)))?;
        self.find(terminal)?
            .writer
            .enqueue(connection, epoch, bytes, guard, expect_seq)
    }

    pub fn resize(&self, terminal: &str, cols: u16, rows: u16) -> HostResult<()> {
        self.resize_owned(terminal, cols, rows, None)
    }

    fn resize_owned(
        &self,
        terminal: &str,
        cols: u16,
        rows: u16,
        claim: Option<Claim>,
    ) -> HostResult<()> {
        validate_size(cols, rows)?;
        let terminal = self.find(terminal)?;
        let _operation = terminal.operations.lock().unwrap();
        self.authorize(claim)?;
        terminal.output.admit_input(Guard::None, None)?;
        terminal.process.resize(cols, rows)?;
        *terminal.size.lock().unwrap() = (cols, rows);
        Ok(())
    }

    pub fn signal(&self, terminal: &str, kind: SignalKind) -> HostResult<()> {
        self.signal_owned(terminal, kind, None)
    }

    fn signal_owned(
        &self,
        terminal: &str,
        kind: SignalKind,
        claim: Option<Claim>,
    ) -> HostResult<()> {
        let terminal = self.find(terminal)?;
        let _operation = terminal.operations.lock().unwrap();
        self.authorize(claim)?;
        match kind {
            SignalKind::End => {
                let has_live_descendants = terminal.process.live_descendants();
                let mut progress = terminal.output.progress.lock().unwrap();
                if progress.output.exit().is_some() && !has_live_descendants {
                    return Ok(());
                }
                progress.ending = true;
                drop(progress);
                terminal.output.drain();
                terminal.advance_end(Instant::now(), true);
                return Ok(());
            }
            SignalKind::Interrupt => terminal.output.admit_input(Guard::None, None)?,
        }
        terminal.process.signal(kind, terminal.spec.end_mode)
    }

    pub fn forget(&self, terminal: &str) -> HostResult<()> {
        self.forget_owned(terminal, None)
    }

    fn forget_owned(&self, id: &str, claim: Option<Claim>) -> HostResult<()> {
        let id = id.to_ascii_lowercase();
        let terminal = match self.entries.lock().unwrap().get(&id) {
            Some(Slot::Ready(terminal)) => terminal.clone(),
            Some(Slot::Forgotten) => return Ok(()),
            Some(Slot::Starting(_)) => {
                return Err(HostError::new(
                    ErrorKind::StillRunning,
                    "terminal is starting",
                ))
            }
            None => {
                return Err(HostError::new(
                    ErrorKind::Invalid,
                    "terminal does not exist",
                ))
            }
        };
        let _operation = terminal.operations.lock().unwrap();
        self.authorize(claim)?;
        if terminal.process.live_descendants()
            || terminal
                .output
                .progress
                .lock()
                .unwrap()
                .output
                .exit()
                .is_none()
        {
            return Err(HostError::new(
                ErrorKind::StillRunning,
                "terminal still owns live work",
            ));
        }
        let removed = self
            .entries
            .lock()
            .unwrap()
            .insert(id.clone(), Slot::Forgotten);
        drop(removed);
        let mut retired = Vec::new();
        for views in self.views.lock().unwrap().values_mut() {
            views.retain(|view| {
                if view.terminal == id {
                    retired.push(view.clone());
                    false
                } else {
                    true
                }
            });
        }
        for view in retired {
            let _ = view.output.unsubscribe(view.id);
        }
        Ok(())
    }

    fn find(&self, id: &str) -> HostResult<Arc<Terminal>> {
        match self.entries.lock().unwrap().get(&id.to_ascii_lowercase()) {
            Some(Slot::Ready(terminal)) => Ok(terminal.clone()),
            _ => Err(HostError::new(
                ErrorKind::Missing,
                "terminal does not exist",
            )),
        }
    }

    fn authorize(&self, claim: Option<Claim>) -> HostResult<()> {
        if let Some((connection, epoch)) = claim {
            self.controller
                .lock()
                .unwrap()
                .authorize(connection, epoch)?;
        }
        Ok(())
    }
}

fn check_spec(proposed: Option<&Spec>, original: &Spec) -> HostResult<()> {
    if proposed.is_some_and(|spec| spec != original) {
        return Err(HostError::new(
            ErrorKind::Conflict,
            "terminal launch specification changed",
        ));
    }
    Ok(())
}

fn validate_size(cols: u16, rows: u16) -> HostResult<()> {
    let supported = 1..=i16::MAX as u16;
    if !supported.contains(&cols) || !supported.contains(&rows) {
        return Err(HostError::new(ErrorKind::Invalid, "invalid terminal size"));
    }
    Ok(())
}

fn reply(id: u64, terminal: Option<String>, message: Message) -> Frame {
    Frame {
        header: Header {
            id,
            terminal,
            epoch: None,
            message,
        },
        body: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ExitReason;

    #[test]
    fn m34_ring_budget_rebalances_on_start_and_exit() {
        let budget = Arc::new(RingBudget::default());
        let first = TerminalOutput::new(Output::default(), budget.clone());
        let full = vec![b'x'; Output::ring_limit(1)];
        let capacity = || first.progress.lock().unwrap().output.ring_capacity();
        assert!(first.record(&full));
        assert_eq!(capacity(), Output::ring_limit(1));

        let mut others: Vec<_> = (0..64)
            .map(|_| TerminalOutput::new(Output::default(), budget.clone()))
            .collect();
        assert_eq!(capacity(), Output::ring_limit(65));
        assert!(others.pop().unwrap().finish(ExitInfo {
            code: Some(0),
            reason: ExitReason::Natural,
        }));
        assert!(first.record(&full));
        assert_eq!(capacity(), Output::ring_limit(64));
    }
}
