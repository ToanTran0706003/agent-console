use crate::backend::{TerminalBackend, TerminalProcess};
use crate::controller::Controller;
pub use crate::input::PendingWrite;
use crate::input::Writer;
use crate::protocol::{
    is_terminal_id, ErrorKind, ExitInfo, Frame, Guard, Header, HostError, HostResult, Message,
    SignalKind, Spec, TerminalInfo, TerminalState,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

type Claim = (u64, u64);

#[cfg(not(windows))]
struct UnavailableBackend;
#[cfg(not(windows))]
impl TerminalBackend for UnavailableBackend {}

#[derive(Default)]
pub struct TerminalOutput(Mutex<Progress>);

#[derive(Default)]
struct Progress {
    seq: u64,
    ending: bool,
    root_exit: Option<ExitInfo>,
    exit: Option<ExitInfo>,
}

impl TerminalOutput {
    pub fn record(&self, bytes: &[u8]) -> bool {
        let mut progress = self.0.lock().unwrap();
        if progress.exit.is_some() {
            return false;
        }
        let Some(next) = progress.seq.checked_add(bytes.len() as u64) else {
            return false;
        };
        progress.seq = next;
        true
    }

    #[cfg(windows)]
    pub(crate) fn note_root_exit(&self, exit: ExitInfo) -> ExitInfo {
        self.0.lock().unwrap().root_exit.get_or_insert(exit).clone()
    }

    /// Publish the single final exit once the reader has drained.
    pub fn finish(&self, exit: ExitInfo) -> bool {
        let mut progress = self.0.lock().unwrap();
        if progress.exit.is_some() {
            return false;
        }
        progress.exit = Some(exit);
        true
    }

    pub(crate) fn admit_input(&self, guard: Guard, expected: Option<u64>) -> HostResult<()> {
        let progress = self.0.lock().unwrap();
        if progress.exit.is_some() || progress.root_exit.is_some() || progress.ending {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "terminal is not accepting input",
            ));
        }
        if guard == Guard::NoPrompt {
            match expected {
                Some(seq) if seq == progress.seq => {}
                Some(seq) if seq > progress.seq => {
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

struct Terminal {
    spec: Arc<Spec>,
    process: Arc<dyn TerminalProcess>,
    output: Arc<TerminalOutput>,
    writer: Writer,
    size: Mutex<(u16, u16)>,
    operations: Mutex<()>,
}

impl Terminal {
    fn info(&self, terminal: &str) -> TerminalInfo {
        let (pid, creation_time) = self.process.identity();
        let (cols, rows) = *self.size.lock().unwrap();
        let live_descendants = self.process.live_descendants();
        let progress = self.output.0.lock().unwrap();
        let exit = progress.exit.as_ref().or(progress.root_exit.as_ref());
        let state = if exit.is_some() {
            TerminalState::Exited
        } else if progress.ending {
            TerminalState::Ending
        } else {
            TerminalState::Running
        };
        TerminalInfo {
            terminal: terminal.into(),
            pid,
            creation_time,
            state,
            cols,
            rows,
            seq: progress.seq,
            unjobbed: self.process.unjobbed(),
            history_error: false,
            live_descendants,
            exit: exit.cloned(),
        }
    }
}

enum Slot {
    Starting(Arc<Spec>),
    Ready(Arc<Terminal>),
    Forgotten,
}

pub struct Terminals {
    entries: Mutex<HashMap<String, Slot>>,
    started: Condvar,
    controller: Arc<Mutex<Controller>>,
    backend: Arc<dyn TerminalBackend>,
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
        Ok(Self {
            entries: Mutex::default(),
            started: Condvar::new(),
            controller: Arc::default(),
            backend,
        })
    }

    pub fn controller(&self) -> &Mutex<Controller> {
        &self.controller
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

        let result = self.spawn(launch);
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

    fn spawn(&self, spec: Arc<Spec>) -> HostResult<Arc<Terminal>> {
        let output = Arc::<TerminalOutput>::default();
        let (writer, process) = Writer::start(self.controller.clone(), output.clone(), || {
            self.backend.spawn(&spec, output.clone())
        })?;
        let size = Mutex::new((spec.cols, spec.rows));
        Ok(Arc::new(Terminal {
            spec,
            process,
            output,
            writer,
            size,
            operations: Mutex::default(),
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
                let mut progress = terminal.output.0.lock().unwrap();
                if progress.exit.is_some() && !has_live_descendants {
                    return Ok(());
                }
                progress.ending = true;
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
        if terminal.process.live_descendants() || terminal.output.0.lock().unwrap().exit.is_none() {
            return Err(HostError::new(
                ErrorKind::StillRunning,
                "terminal still owns live work",
            ));
        }
        let removed = self.entries.lock().unwrap().insert(id, Slot::Forgotten);
        drop(removed);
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
