mod bindings;
mod discovery;
mod recovery;
pub(crate) mod view;

pub use bindings::{BindingPhase, HostBinding, HostBindings};
pub use recovery::HostedRecovery;
pub(crate) use recovery::{reattach_bindings, Adoption, HostAccess, HostProcess};

use crate::{error::ErrorCode, CoreError, Result};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use termplex_host::protocol::{
    decode, decode_lengths, encode, ErrorKind, Frame, Guard, Header, Message, Spec, TerminalInfo,
    TerminalState, PROTOCOL,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{mpsc as async_mpsc, watch},
};

pub const FOREIGN_LOGON: &str = "foreign_logon";
const TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct HostPaths {
    pub binary: PathBuf,
    pub root: PathBuf,
}

impl HostPaths {
    pub fn check_logon(&self) -> Result<()> {
        #[cfg(windows)]
        return discovery::check_logon(self);
        #[cfg(not(windows))]
        Ok(())
    }
}

pub struct HostClient {
    epoch: u64,
    requests: async_mpsc::Sender<Call>,
    stop: watch::Sender<bool>,
    state: Arc<WireState>,
    next_id: AtomicU64,
}

type View = (String, u64);

#[derive(Default)]
struct WireState {
    active: Arc<AtomicBool>,
    replaced: AtomicBool,
    pending: Mutex<HashMap<u64, Pending>>,
    views: Mutex<HashMap<View, mpsc::SyncSender<Frame>>>,
}

struct Call {
    frame: Frame,
    view: bool,
    deadline: Instant,
    answer: mpsc::Sender<Result<Answer>>,
}

struct Pending {
    terminal: Option<String>,
    view: bool,
    answer: mpsc::Sender<Result<Answer>>,
}

struct Answer {
    frame: Frame,
    events: Option<mpsc::Receiver<Frame>>,
}

impl HostClient {
    #[cfg(all(windows, feature = "testing"))]
    pub(crate) fn with_fixture(
        pipe: tokio::io::DuplexStream,
        bindings: &HostBindings,
    ) -> Result<Self> {
        let mut client = Self::start(|| Ok(pipe))?;
        client.epoch = bindings.reserve_epoch(0)?;
        bindings.accept(client.epoch, client.state.active.clone());
        Ok(client)
    }

    pub fn connect(paths: &HostPaths) -> Result<Self> {
        #[cfg(windows)]
        return Self::hello(
            &discovery::discover(paths, true)?.ok_or_else(unavailable)?,
            None,
        )
        .map(|(_, client)| client);
        #[cfg(not(windows))]
        {
            let _ = paths;
            Err(unavailable())
        }
    }

    pub fn claim(paths: &HostPaths, bindings: &HostBindings) -> Result<Self> {
        Self::claim_host(paths, bindings, true)?.ok_or_else(unavailable)
    }

    pub(super) fn claim_host(
        paths: &HostPaths,
        bindings: &HostBindings,
        start: bool,
    ) -> Result<Option<Self>> {
        #[cfg(windows)]
        let (_, client) = {
            let Some(endpoint) = discovery::discover(paths, start)? else {
                return Ok(None);
            };
            negotiate(bindings, |claim| Self::hello(&endpoint, claim))?
        };
        #[cfg(not(windows))]
        let client = {
            let _ = start;
            Self::connect(paths)?
        };
        bindings.accept(client.epoch, client.state.active.clone());
        Ok(Some(client))
    }

    #[cfg(windows)]
    fn hello(endpoint: &discovery::Endpoint, claim: Option<u64>) -> Result<(u64, HostClient)> {
        use tokio::net::windows::named_pipe::ClientOptions;
        let endpoint = endpoint.clone();
        let token = endpoint.token.clone();
        let mut client = Self::start(move || {
            let deadline = Instant::now() + Duration::from_millis(500);
            let pipe = loop {
                match ClientOptions::new().open(&endpoint.path) {
                    Ok(pipe) => break pipe,
                    Err(error)
                        if error.raw_os_error()
                            == Some(windows_sys::Win32::Foundation::ERROR_PIPE_BUSY as i32)
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => return Err(unavailable()),
                }
            };
            endpoint.verify_peer(&pipe)?;
            Ok(pipe)
        })?;
        let reply = client.request(frame(
            None,
            None,
            Message::Hello {
                token,
                protocol: PROTOCOL,
                claim,
            },
            Vec::new(),
        ))?;
        match reply.header.message {
            Message::HelloOk { protocol, epoch } if protocol == PROTOCOL => {
                client.epoch = claim.unwrap_or(0);
                Ok((epoch, client))
            }
            Message::HelloOk { protocol, .. } if protocol > PROTOCOL => Err(protocol_newer()),
            Message::Failure { error } => Err(response_error(error.code)),
            Message::Refused { reason } => Err(response_error(reason)),
            _ => Err(unavailable()),
        }
    }

    #[cfg(any(windows, test))]
    fn start<T, F>(open: F) -> Result<Self>
    where
        T: AsyncRead + AsyncWrite + Unpin + 'static,
        F: FnOnce() -> Result<T> + Send + 'static,
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (requests, queue) = async_mpsc::channel(32);
        let (stop, mut shutdown) = watch::channel(false);
        let state = Arc::new(WireState::default());
        state.active.store(true, Ordering::Release);
        let wire = state.clone();
        std::thread::Builder::new()
            .name("terminal-host-pipe".into())
            .spawn(move || {
                runtime.block_on(async {
                    if let Ok(pipe) = open() {
                        let (reader, writer) = tokio::io::split(pipe);
                        tokio::select! {
                            biased;
                            _ = shutdown.changed() => {},
                            _ = write_requests(writer, queue, &wire) => {},
                            _ = read_answers(reader, &wire) => {},
                        }
                    }
                });
                wire.active.store(false, Ordering::Release);
                wire.pending.lock().unwrap().clear();
                wire.views.lock().unwrap().clear();
            })?;
        Ok(Self {
            epoch: 0,
            requests,
            stop,
            state,
            next_id: AtomicU64::new(1),
        })
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn active(&self) -> bool {
        self.state.active.load(Ordering::Acquire)
    }

    pub(crate) fn disconnected(&self) -> CoreError {
        if self.state.replaced.load(Ordering::Acquire) {
            replaced()
        } else {
            unavailable()
        }
    }

    pub fn request(&self, frame: Frame) -> Result<Frame> {
        self.exchange(frame, false).map(|answer| answer.frame)
    }

    pub fn terminal(&self, terminal: &str, message: Message, bytes: Vec<u8>) -> Result<Frame> {
        self.request(frame(Some(terminal), Some(self.epoch), message, bytes))
    }

    pub(crate) fn list_terminals(&self) -> Result<Vec<termplex_host::protocol::TerminalInfo>> {
        let reply = self.request(frame(None, Some(self.epoch), Message::List, Vec::new()))?;
        let Message::Listed { terminals } = reply.header.message else {
            return Err(unavailable());
        };
        Ok(terminals)
    }
    pub(crate) fn terminal_exited(&self, terminal: &str, identity: (u32, u64)) -> Result<bool> {
        let terminals = self.list_terminals()?;
        let info = terminals
            .iter()
            .find(|info| info.terminal == terminal && (info.pid, info.creation_time) == identity)
            .ok_or_else(unavailable)?;
        Ok(info.state == TerminalState::Exited && !info.live_descendants && info.exit.is_some())
    }

    pub(crate) fn write_guarded(
        &self,
        terminal: &str,
        guard: &crate::sessions::input_guard::Delivery,
        bytes: &[u8],
    ) -> Result<()> {
        guard.check(true)?;
        self.write_bytes(terminal, Guard::NoPrompt, Some(guard.expect_seq()), bytes)
    }

    pub(crate) fn write_manual(&self, terminal: &str, bytes: &[u8]) -> Result<()> {
        for chunk in bytes.chunks(MAX_INPUT_BYTES) {
            self.write_bytes(terminal, Guard::None, None, chunk)?;
        }
        Ok(())
    }

    fn write_bytes(
        &self,
        terminal: &str,
        guard: Guard,
        expect_seq: Option<u64>,
        bytes: &[u8],
    ) -> Result<()> {
        let reply = self.terminal(
            terminal,
            Message::Write { guard, expect_seq },
            bytes.to_vec(),
        )?;
        match reply.header.message {
            Message::Written { bytes: count } if count as usize == bytes.len() => Ok(()),
            Message::Refused {
                reason: ErrorKind::Replaced,
            } => Err(CoreError::coded(
                ErrorCode::HostReplaced,
                crate::agents::UNSENT,
            )),
            Message::Refused { reason } => Err(response_error(reason)),
            Message::Failure { error } => Err(response_error(error.code)),
            _ => Err(response_error(ErrorKind::Uncertain)),
        }
    }

    pub fn create_bound(
        &self,
        bindings: &HostBindings,
        key: &str,
        spec: Spec,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<(HostBinding, TerminalInfo, bool)> {
        valid()?;
        let (mut binding, fresh) = match bindings.get(key)? {
            Some(binding) => (binding, false),
            None => {
                let binding = HostBinding {
                    key: key.to_owned(),
                    terminal: uuid::Uuid::new_v4().to_string(),
                    epoch: self.epoch,
                    phase: BindingPhase::Reserved,
                };
                bindings.put(&binding)?;
                (binding, true)
            }
        };
        if let Err(error) = valid() {
            if fresh {
                bindings.remove(key, self.epoch)?;
            }
            return Err(error);
        }
        // Once dispatched, a lost reply leaves this UUID reserved for attach-only.
        let reply = self.terminal(
            &binding.terminal,
            Message::CreateOrAttach {
                spec: fresh.then_some(spec),
                attach_only: !fresh,
            },
            Vec::new(),
        )?;
        let (info, created) = match reply.header.message {
            Message::Attached { info, created }
                if info.terminal == binding.terminal && (!created || fresh) =>
            {
                (info, created)
            }
            Message::Failure { error }
                if fresh && matches!(error.code, ErrorKind::Invalid | ErrorKind::Io) =>
            {
                bindings.remove(key, self.epoch)?;
                return Err(response_error(error.code));
            }
            Message::Failure { error } => return Err(response_error(error.code)),
            Message::Refused { reason } => return Err(response_error(reason)),
            _ => return Err(unavailable()),
        };
        binding.epoch = self.epoch;
        binding.phase = if info.state == TerminalState::Exited {
            BindingPhase::Ended
        } else {
            BindingPhase::Attached
        };
        bindings.put(&binding)?;
        Ok((binding, info, created))
    }

    pub fn subscribe(&self, terminal: &str, from_seq: u64) -> Result<(u64, mpsc::Receiver<Frame>)> {
        let answer = self.exchange(
            frame(
                Some(terminal),
                Some(self.epoch),
                Message::Subscribe { from_seq },
                Vec::new(),
            ),
            true,
        )?;
        match (answer.frame.header.message, answer.events) {
            (Message::Subscribed { subscription }, Some(events)) => Ok((subscription, events)),
            (Message::Failure { error }, _) => Err(response_error(error.code)),
            (Message::Refused { reason }, _) => Err(response_error(reason)),
            _ => Err(unavailable()),
        }
    }

    pub fn unsubscribe(&self, terminal: &str, subscription: u64) -> Result<()> {
        self.drop_view(terminal, subscription);
        expect_ok(self.terminal(terminal, Message::Unsubscribe { subscription }, Vec::new())?)
    }

    pub(crate) fn drop_view(&self, terminal: &str, subscription: u64) {
        self.state
            .views
            .lock()
            .unwrap()
            .remove(&(terminal.to_owned(), subscription));
    }

    pub fn detach(&self) {
        self.state.active.store(false, Ordering::Release);
        let _ = self.stop.send(true);
    }

    fn exchange(&self, mut frame: Frame, view: bool) -> Result<Answer> {
        if !self.active() {
            return Err(self.disconnected());
        }
        frame.header.id = self
            .next_id
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| unavailable())?;
        let (answer, receive) = mpsc::channel();
        let deadline = Instant::now() + TIMEOUT;
        self.requests
            .try_send(Call {
                frame,
                view,
                deadline,
                answer,
            })
            .map_err(|_| unavailable())?;
        match receive.recv_timeout(TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                self.detach();
                Err(self.disconnected())
            }
        }
    }
}

pub fn frame(terminal: Option<&str>, epoch: Option<u64>, message: Message, body: Vec<u8>) -> Frame {
    Frame {
        header: Header {
            id: 0,
            terminal: terminal.map(str::to_owned),
            epoch,
            message,
        },
        body,
    }
}

pub fn expect_ok(reply: Frame) -> Result<()> {
    match reply.header.message {
        Message::Ok => Ok(()),
        Message::Refused { reason } => Err(response_error(reason)),
        Message::Failure { error } => Err(response_error(error.code)),
        _ => Err(unavailable()),
    }
}

#[cfg(any(windows, test))]
fn negotiate<T>(
    bindings: &HostBindings,
    mut open: impl FnMut(Option<u64>) -> Result<(u64, T)>,
) -> Result<(u64, T)> {
    for attempt in 0..2 {
        let (observed, reader) = open(None)?;
        drop(reader);
        let epoch = bindings.reserve_epoch(observed)?;
        match open(Some(epoch)) {
            Ok((accepted, client)) if accepted == epoch => return Ok((accepted, client)),
            Err(error) if error.code() == replaced().code() && attempt == 0 => continue,
            Err(error) => return Err(error),
            Ok(_) => return Err(unavailable()),
        }
    }
    Err(replaced())
}

fn replaced() -> CoreError {
    CoreError::coded(
        ErrorCode::HostReplaced,
        "Another Termplex window controls the terminals",
    )
}

#[cfg(any(windows, test))]
fn protocol_newer() -> CoreError {
    CoreError::coded(
        ErrorCode::HostProtocolNewer,
        "terminal host protocol is newer than this Termplex version",
    )
}

pub(crate) fn unavailable() -> CoreError {
    CoreError::coded(ErrorCode::HostUnavailable, "terminal host unavailable")
}

pub fn response_error(kind: ErrorKind) -> CoreError {
    match kind {
        ErrorKind::Replaced => replaced(),
        ErrorKind::UnseenOutput => CoreError::coded(
            ErrorCode::InputRefusedPrompt,
            "host has unclassified terminal output",
        ),
        ErrorKind::Missing => CoreError::coded(
            ErrorCode::PtyNotFound,
            "host terminal or subscription not found",
        ),
        ErrorKind::StillRunning => CoreError::Conflict("host terminal still owns work".into()),
        ErrorKind::Uncertain => CoreError::Process("terminal input outcome is uncertain".into()),
        _ => unavailable(),
    }
}

#[cfg(any(windows, test))]
async fn write_requests(
    mut writer: impl AsyncWrite + Unpin,
    mut queue: async_mpsc::Receiver<Call>,
    state: &WireState,
) -> Result<()> {
    while let Some(call) = queue.recv().await {
        let (prefix, header) = match encode(&call.frame) {
            Ok(parts) => parts,
            Err(_) => {
                let _ = call.answer.send(Err(CoreError::Invalid(
                    "invalid terminal host request".into(),
                )));
                continue;
            }
        };
        let Call {
            frame,
            view,
            deadline,
            answer,
        } = call;
        {
            let mut pending = state.pending.lock().unwrap();
            if Instant::now() >= deadline || pending.len() >= 64 {
                let _ = answer.send(Err(unavailable()));
                continue;
            }
            pending.insert(
                frame.header.id,
                Pending {
                    terminal: frame.header.terminal,
                    view,
                    answer,
                },
            );
        }
        tokio::time::timeout_at(deadline.into(), async {
            writer.write_all(&prefix).await?;
            writer.write_all(&header).await?;
            writer.write_all(&frame.body).await
        })
        .await
        .map_err(|_| unavailable())??;
    }
    Ok(())
}

#[cfg(any(windows, test))]
async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> Result<Frame> {
    let mut prefix = [0; 8];
    reader.read_exact(&mut prefix).await?;
    let (head, body) = decode_lengths(prefix).map_err(|_| unavailable())?;
    let mut header = vec![0; head];
    let mut bytes = vec![0; body];
    reader.read_exact(&mut header).await?;
    reader.read_exact(&mut bytes).await?;
    decode(&header, bytes).map_err(|_| unavailable())
}

#[cfg(any(windows, test))]
async fn read_answers(mut reader: impl AsyncRead + Unpin, state: &WireState) -> Result<()> {
    loop {
        let frame = read_frame(&mut reader).await?;
        if frame.header.id != 0 {
            let call = state
                .pending
                .lock()
                .unwrap()
                .remove(&frame.header.id)
                .ok_or_else(unavailable)?;
            if call.terminal != frame.header.terminal {
                return Err(unavailable());
            }
            let events = match (&frame.header.message, &frame.header.terminal) {
                (Message::Subscribed { subscription }, Some(terminal)) if call.view => {
                    let (send, receive) = mpsc::sync_channel(32);
                    state
                        .views
                        .lock()
                        .unwrap()
                        .insert((terminal.clone(), *subscription), send);
                    Some(receive)
                }
                _ => None,
            };
            let did_replace = matches!(
                &frame.header.message,
                Message::Refused {
                    reason: ErrorKind::Replaced
                }
            );
            if did_replace {
                state.replaced.store(true, Ordering::Release);
            }
            let _ = call.answer.send(Ok(Answer { frame, events }));
            if did_replace {
                return Err(replaced());
            }
        } else {
            let id = match frame.header.message {
                Message::Output { subscription, .. }
                | Message::SnapshotBegin { subscription, .. }
                | Message::SnapshotChunk { subscription, .. }
                | Message::SnapshotEnd { subscription, .. }
                | Message::Exit { subscription, .. }
                | Message::DataGap { subscription, .. } => subscription,
                Message::Replaced { .. } => {
                    state.replaced.store(true, Ordering::Release);
                    return Err(replaced());
                }
                _ => return Err(unavailable()),
            };
            let key = (frame.header.terminal.clone().ok_or_else(unavailable)?, id);
            let mut views = state.views.lock().unwrap();
            if let Some(view) = views.get(&key) {
                match view.try_send(frame) {
                    Ok(()) => {}
                    Err(mpsc::TrySendError::Disconnected(_)) => {
                        views.remove(&key);
                    }
                    Err(mpsc::TrySendError::Full(_)) => return Err(unavailable()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
