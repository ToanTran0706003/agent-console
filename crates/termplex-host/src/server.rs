use crate::protocol::{ErrorKind, HostError, HostResult};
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
    let token = std::fs::read_to_string(root.join("token"))
        .map_err(|_| HostError::new(ErrorKind::Unauthenticated, "host token unavailable"))?;
    if token.len() != 64 || !token.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(HostError::new(
            ErrorKind::Unauthenticated,
            "invalid host token",
        ));
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(HostError::io)?
        .block_on(windows::run_pipe(pipe, token))
}

#[cfg(windows)]
mod windows {
    use crate::protocol::{
        decode, decode_lengths, encode, ErrorKind, Frame, Header, HostError, HostResult, Message,
        PROTOCOL,
    };
    use std::{sync::Arc, time::Duration};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    pub(super) async fn run_pipe(pipe: String, token: String) -> HostResult<()> {
        let path = format!(r"\\.\pipe\{pipe}");
        let mut listener = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&path)
            .map_err(HostError::io)?;
        let token = Arc::<str>::from(token);
        loop {
            listener.connect().await.map_err(HostError::io)?;
            let client = listener;
            listener = ServerOptions::new().create(&path).map_err(HostError::io)?;
            let token = Arc::clone(&token);
            tokio::spawn(async move {
                let _ = serve(client, &token).await;
            });
        }
    }

    async fn serve(mut client: NamedPipeServer, token: &str) -> HostResult<()> {
        let Ok(Ok(Some(hello))) =
            tokio::time::timeout(Duration::from_secs(5), receive(&mut client)).await
        else {
            return Ok(());
        };
        let Message::Hello {
            token: presented,
            protocol,
            claim: None,
        } = hello.header.message
        else {
            return Ok(());
        };
        if token != presented || protocol != PROTOCOL {
            return Ok(());
        }
        reply(
            &mut client,
            hello.header.id,
            None,
            Message::HelloOk {
                protocol: PROTOCOL,
                epoch: 0,
            },
        )
        .await?;

        while let Some(request) = receive(&mut client).await? {
            let (terminal, message) = match request.header.message {
                Message::List => (
                    None,
                    Message::Listed {
                        terminals: Vec::new(),
                    },
                ),
                _ => (
                    request.header.terminal,
                    Message::Failure {
                        error: HostError::new(ErrorKind::Invalid, "operation unavailable"),
                    },
                ),
            };
            reply(&mut client, request.header.id, terminal, message).await?;
        }
        Ok(())
    }

    async fn receive(client: &mut NamedPipeServer) -> HostResult<Option<Frame>> {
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
        client: &mut NamedPipeServer,
        id: u64,
        terminal: Option<String>,
        message: Message,
    ) -> HostResult<()> {
        let frame = Frame {
            header: Header {
                id,
                terminal,
                epoch: None,
                message,
            },
            body: Vec::new(),
        };
        let (prefix, header) = encode(&frame)?;
        client.write_all(&prefix).await.map_err(HostError::io)?;
        client.write_all(&header).await.map_err(HostError::io)
    }
}
