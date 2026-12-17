#[cfg(not(windows))]
use crate::protocol::ErrorKind;
use crate::protocol::{HostError, HostResult};
use std::path::PathBuf;

#[cfg(not(windows))]
pub fn run(_root: PathBuf, _pipe: String) -> HostResult<()> {
    Err(HostError::new(
        ErrorKind::Io,
        "terminal host is unsupported on this platform",
    ))
}

#[cfg(windows)]
pub fn run(root: PathBuf, pipe: String) -> HostResult<()> {
    let ownership = crate::security::Ownership::acquire(&root, pipe)?;
    let terminals = crate::terminals::Terminals::new(root)?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(HostError::io)?
        .block_on(windows::run_pipe(ownership, terminals))
}

#[cfg(windows)]
mod windows {
    use crate::protocol::{
        decode, decode_lengths, encode, ErrorKind, Frame, Header, HostError, HostResult, Message,
        PROTOCOL,
    };
    use crate::security::{constant_time_eq, Ownership};
    use crate::terminals::Terminals;
    use std::{sync::Arc, time::Duration};
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use tokio::sync::{watch, Semaphore};
    use tokio::time::{timeout_at, Instant};
    use windows_sys::Win32::Foundation::ERROR_NO_DATA;

    const DEADLINE: Duration = Duration::from_secs(5);
    const IDLE_EXIT: Duration = Duration::from_secs(15);
    const CLIENT_LIMIT: usize = 64;

    struct Host {
        token: String,
        terminals: Terminals,
        epoch: watch::Sender<u64>,
    }

    struct Connection {
        id: u64,
        host: Arc<Host>,
    }

    impl Drop for Connection {
        fn drop(&mut self) {
            self.host.terminals.disconnect(self.id);
        }
    }

    pub(super) async fn run_pipe(ownership: Ownership, terminals: Terminals) -> HostResult<()> {
        let path = format!(r"\\.\pipe\{}", ownership.pipe());
        let mut listener = listen(&ownership, &path, true)?;
        let host = Arc::new(Host {
            token: ownership.token()?,
            terminals,
            epoch: watch::Sender::new(0),
        });
        ownership.publish()?;
        let capacity = Arc::new(Semaphore::new(CLIENT_LIMIT));
        let mut clock = tokio::time::interval(Duration::from_millis(100));
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut idle_since = None;
        let mut maintenance: Option<tokio::task::JoinHandle<()>> = None;
        let mut id = 0u64;
        loop {
            let connected = tokio::select! {
                biased;
                connected = listener.connect() => connected,
                now = clock.tick() => {
                    if maintenance.as_ref().is_none_or(|task| task.is_finished()) {
                        let host = Arc::clone(&host);
                        maintenance = Some(tokio::task::spawn_blocking(move || {
                            host.terminals.tick(now.into_std());
                        }));
                    }
                    if capacity.available_permits() == CLIENT_LIMIT && !host.terminals.has_owned_work() {
                        if now - *idle_since.get_or_insert(now) >= IDLE_EXIT {
                            return Ok(());
                        }
                    } else {
                        idle_since = None;
                    }
                    continue;
                }
            };
            idle_since = None;
            let auth_deadline = Instant::now() + DEADLINE;
            let client = listener;
            listener = listen(&ownership, &path, false)?;
            if connected
                .as_ref()
                .is_err_and(|error| error.raw_os_error() == Some(ERROR_NO_DATA as i32))
            {
                continue;
            }
            connected.map_err(HostError::io)?;
            let Ok(permit) = Arc::clone(&capacity).try_acquire_owned() else {
                continue;
            };
            id = id
                .checked_add(1)
                .ok_or_else(|| HostError::new(ErrorKind::Io, "connection ids exhausted"))?;
            let connection = Connection {
                id,
                host: Arc::clone(&host),
            };
            tokio::spawn(async move {
                let _permit = permit;
                let _ = serve(client, connection, auth_deadline).await;
            });
        }
    }

    fn listen(ownership: &Ownership, path: &str, first: bool) -> HostResult<NamedPipeServer> {
        let mut attributes = ownership.pipe_attributes();
        // The descriptor stays alive through each create and the handle is noninheritable.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(
                    path,
                    (&mut attributes as *mut windows_sys::Win32::Security::SECURITY_ATTRIBUTES)
                        .cast(),
                )
        }
        .map_err(HostError::io)
    }

    async fn serve(
        client: NamedPipeServer,
        connection: Connection,
        auth_deadline: Instant,
    ) -> HostResult<()> {
        let (mut reader, mut writer) = tokio::io::split(client);
        let Ok(Ok(Some(hello))) = timeout_at(auth_deadline, receive(&mut reader)).await else {
            return Ok(());
        };
        if Instant::now() >= auth_deadline {
            return Ok(());
        }
        let Message::Hello {
            token: presented,
            protocol,
            claim,
        } = hello.header.message
        else {
            return Ok(());
        };
        if !constant_time_eq(connection.host.token.as_bytes(), presented.as_bytes()) {
            return Ok(());
        }
        let mut current_epoch = connection.host.epoch.subscribe();
        let epoch = authenticate(&connection, protocol, claim);
        let response = match epoch {
            Ok(epoch) => Message::HelloOk {
                protocol: PROTOCOL,
                epoch,
            },
            Err(error) => {
                reply(
                    &mut writer,
                    hello.header.id,
                    None,
                    Message::Failure { error },
                )
                .await?;
                return Ok(());
            }
        };
        reply(&mut writer, hello.header.id, None, response).await?;

        connection.host.terminals.connect(connection.id);
        let mut watch_claim = claim;
        let mut output = tokio::time::interval(Duration::from_millis(2));
        output.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let next = receive(&mut reader);
            tokio::pin!(next);
            let request = loop {
                tokio::select! {
                    biased;
                    epoch = wait_for_takeover(&mut current_epoch, watch_claim.unwrap_or(0)), if watch_claim.is_some() => {
                        connection.host.terminals.retire_views(connection.id);
                        reply(&mut writer, 0, None, Message::Replaced { epoch }).await?;
                        watch_claim = None;
                    }
                    now = output.tick(), if connection.host.terminals.has_views(connection.id) => {
                        if let Some(frame) = connection.host.terminals.next_event(connection.id, now.into_std()) {
                            send_frame(&mut writer, frame).await?;
                        }
                    }
                    frame = &mut next => break frame?,
                }
            };
            let Some(request) = request else {
                return Ok(());
            };
            let id = request.header.id;
            let terminal = request.header.terminal.clone();
            let host = connection.host.clone();
            let connection_id = connection.id;
            let mut dispatch = tokio::task::spawn_blocking(move || {
                host.terminals
                    .dispatch(connection_id, claim.unwrap_or(0), request)
            });
            let result = if let Some(owned_epoch) = watch_claim {
                tokio::select! {
                    biased;
                    epoch = wait_for_takeover(&mut current_epoch, owned_epoch) => {
                        connection.host.terminals.retire_views(connection.id);
                        reply(&mut writer, 0, None, Message::Replaced { epoch }).await?;
                        watch_claim = None;
                        dispatch.await
                    }
                    result = &mut dispatch => result,
                }
            } else {
                dispatch.await
            }
            .map_err(|_| HostError::new(ErrorKind::Io, "terminal dispatch stopped"))?;
            let (terminal, message) = match result {
                Ok(frame) => (frame.header.terminal, frame.header.message),
                Err(error) => (terminal, Message::Failure { error }),
            };
            reply(&mut writer, id, terminal, message).await?;
        }
    }

    async fn wait_for_takeover(current_epoch: &mut watch::Receiver<u64>, owned_epoch: u64) -> u64 {
        *current_epoch
            .wait_for(|epoch| *epoch > owned_epoch)
            .await
            .expect("connection holds watch sender")
    }

    fn authenticate(connection: &Connection, protocol: u32, claim: Option<u64>) -> HostResult<u64> {
        if protocol != PROTOCOL {
            return Err(HostError::new(
                ErrorKind::UnsupportedProtocol,
                "unsupported host protocol",
            ));
        }
        let mut controller = connection.host.terminals.controller().lock().unwrap();
        if let Some(requested) = claim {
            let epoch = controller.claim(connection.id, requested)?;
            connection.host.epoch.send_replace(epoch);
        }
        Ok(controller.epoch())
    }

    async fn receive(client: &mut (impl AsyncRead + Unpin)) -> HostResult<Option<Frame>> {
        let mut prefix = [0; 8];
        if client.read(&mut prefix[..1]).await.map_err(HostError::io)? == 0 {
            return Ok(None);
        }
        client
            .read_exact(&mut prefix[1..])
            .await
            .map_err(HostError::io)?;
        let (header_len, body_len) = decode_lengths(prefix)?;
        let mut header = vec![0; header_len];
        let mut body = vec![0; body_len];
        client
            .read_exact(&mut header)
            .await
            .map_err(HostError::io)?;
        client.read_exact(&mut body).await.map_err(HostError::io)?;
        decode(&header, body).map(Some)
    }

    async fn reply(
        client: &mut (impl AsyncWrite + Unpin),
        id: u64,
        terminal: Option<String>,
        message: Message,
    ) -> HostResult<()> {
        send_frame(
            client,
            Frame {
                header: Header {
                    id,
                    terminal,
                    epoch: None,
                    message,
                },
                body: Vec::new(),
            },
        )
        .await
    }

    async fn send_frame(client: &mut (impl AsyncWrite + Unpin), frame: Frame) -> HostResult<()> {
        let (prefix, header) = encode(&frame)?;
        tokio::time::timeout(DEADLINE, async {
            client.write_all(&prefix).await?;
            client.write_all(&header).await?;
            client.write_all(&frame.body).await
        })
        .await
        .map_err(|_| HostError::new(ErrorKind::Io, "host reply timed out"))?
        .map_err(HostError::io)
    }
}
