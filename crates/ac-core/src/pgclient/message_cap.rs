//! Agent-only PostgreSQL backend framing limit, below the protocol decoder.
use std::{
    io,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub(super) const AGENT_MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

pub(super) struct CappedStream<S> {
    inner: S,
    cap: usize,
    exceeded: Arc<AtomicBool>,
    header: [u8; 5],
    header_len: usize,
    body_left: usize,
    ssl_reply: bool,
    ciphertext: bool,
}

impl<S> CappedStream<S> {
    pub(super) fn new(inner: S, cap: usize, ssl_reply: bool, exceeded: Arc<AtomicBool>) -> Self {
        Self {
            inner,
            cap,
            exceeded,
            header: [0; 5],
            header_len: 0,
            body_left: 0,
            ssl_reply,
            ciphertext: false,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for CappedStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        if self.exceeded.load(Ordering::Relaxed) {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "backend message exceeds agent cap",
            )));
        }
        if self.ciphertext {
            return Pin::new(&mut self.inner).poll_read(cx, buf);
        }
        // Never ask the underlying transport for bytes beyond the current framing boundary.
        // In particular, validate the full header before allowing even one body byte through.
        let limit = if self.ssl_reply {
            1
        } else if self.body_left > 0 {
            self.body_left
        } else {
            5 - self.header_len
        };
        let limit = limit.min(buf.remaining());
        let mut part = ReadBuf::new(buf.initialize_unfilled_to(limit));
        match Pin::new(&mut self.inner).poll_read(cx, &mut part) {
            Poll::Pending => return Poll::Pending,
            Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
            Poll::Ready(Ok(())) => {}
        }
        let bytes = part.filled();
        let count = bytes.len();
        if count == 0 && (self.header_len > 0 || self.body_left > 0) {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete backend message",
            )));
        }
        if self.ssl_reply && count > 0 {
            self.ssl_reply = false;
            self.ciphertext = bytes[0] == b'S';
        } else if self.body_left > 0 {
            self.body_left -= count;
        } else {
            let start = self.header_len;
            self.header[start..start + count].copy_from_slice(bytes);
            self.header_len += count;
            if self.header_len == 5 {
                let length =
                    i32::from_be_bytes(self.header[1..].try_into().expect("four length bytes"));
                if length < 4 {
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid backend message length",
                    )));
                }
                self.body_left = length as usize - 4;
                if self.body_left > self.cap {
                    self.exceeded.store(true, Ordering::Relaxed);
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "backend message exceeds agent cap",
                    )));
                }
                self.header_len = 0;
            }
        }
        buf.advance(count);
        Poll::Ready(Ok(()))
    }
}

impl<S: tokio_postgres::tls::TlsStream> tokio_postgres::tls::TlsStream for CappedStream<S>
where
    S: Unpin,
{
    fn channel_binding(&self) -> tokio_postgres::tls::ChannelBinding {
        self.inner.channel_binding()
    }
}

pub(super) struct CappedTls {
    pub(super) inner: postgres_native_tls::TlsConnector,
    pub(super) cap: usize,
    pub(super) exceeded: Arc<AtomicBool>,
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> tokio_postgres::tls::TlsConnect<S>
    for CappedTls
{
    type Stream = CappedStream<postgres_native_tls::TlsStream<S>>;
    type Error = native_tls::Error;
    type Future =
        Pin<Box<dyn std::future::Future<Output = Result<Self::Stream, Self::Error>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        Box::pin(async move {
            let stream = self.inner.connect(stream).await?;
            Ok(CappedStream::new(stream, self.cap, false, self.exceeded))
        })
    }
}

pub(super) fn cap_error(cap: usize) -> super::model::DbError {
    let size = if cap == AGENT_MAX_MESSAGE_BYTES {
        "8 MiB".to_owned()
    } else {
        format!("{cap} bytes")
    };
    super::model::DbError::new(super::model::DbErrorKind::Closed, format!("The server sent a message larger than {size}; the connection was closed (results are capped)"))
}

impl<S: AsyncWrite + Unpin> AsyncWrite for CappedStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

    fn message(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![tag];
        bytes.extend_from_slice(&((body.len() + 4) as i32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    // S-DB-4
    #[tokio::test]
    async fn pgcap_accepts_exact_cap_and_split_messages_and_headers() {
        let (reader, mut writer) = duplex(1);
        let bytes = [
            message(b'D', &[7; 16]),
            message(b'N', b"ok"),
            message(b'Z', b""),
        ]
        .concat();
        let expected = bytes.clone();
        let send = tokio::spawn(async move {
            writer.write_all(&bytes).await.unwrap();
        });
        let mut stream = CappedStream::new(reader, 16, false, Arc::default());
        let mut actual = Vec::new();
        stream.read_to_end(&mut actual).await.unwrap();
        send.await.unwrap();
        assert_eq!(actual, expected);
    }

    // S-DB-4
    #[tokio::test]
    async fn pgcap_rejects_every_oversized_tag_before_reading_body() {
        for tag in [b'D', b'E', b'N', b'X'] {
            let (reader, mut writer) = duplex(64);
            let bytes = message(tag, &[3; 17]);
            writer.write_all(&bytes).await.unwrap();
            drop(writer);
            let exceeded = Arc::new(AtomicBool::new(false));
            let mut stream = CappedStream::new(reader, 16, false, exceeded.clone());
            let mut actual = Vec::new();
            let error = stream
                .read_to_end(&mut actual)
                .await
                .expect_err("oversized header must fail");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(
                actual.len() <= 5,
                "body was exposed to the protocol decoder"
            );
            assert!(exceeded.load(Ordering::Relaxed));
            let mut unread = Vec::new();
            stream.inner.read_to_end(&mut unread).await.unwrap();
            assert_eq!(unread, vec![3; 17], "body must remain unread");
        }
    }

    // S-DB-4
    #[tokio::test]
    async fn pgcap_handles_ssl_refusal_and_leaves_tls_ciphertext_unparsed() {
        for reply in [b'N', b'S'] {
            let (reader, mut writer) = duplex(64);
            let bytes = [vec![reply], message(b'E', &[3; 17])].concat();
            writer.write_all(&bytes).await.unwrap();
            drop(writer);
            let mut stream = CappedStream::new(reader, 16, true, Arc::default());
            let mut actual = Vec::new();
            let result = stream.read_to_end(&mut actual).await;
            if reply == b'N' {
                assert!(result.is_err(), "plaintext fallback must be capped");
            } else {
                result.unwrap();
                assert_eq!(actual, bytes);
            }
        }
    }
}
