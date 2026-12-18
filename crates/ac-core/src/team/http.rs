//! A bounded HTTP/1.1 transport for the local team service. Request data is never logged.
use super::hooks::StatusHook;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::{JoinHandle, JoinSet},
    time::{timeout, Duration},
};

const HEAD_LIMIT: usize = 16 * 1024;
const BODY_LIMIT: usize = 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Server-wide handler limit, held until each blocking handler returns.
const MAX_HANDLERS: usize = 64;

// A blocking handler can observe its own connection lifetime without changing the route API.
thread_local! {
    static DISCONNECTED: std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn disconnect_signal() -> Arc<std::sync::atomic::AtomicBool> {
    DISCONNECTED
        .with(|slot| slot.borrow().clone())
        .unwrap_or_default()
}

struct ConnectionLifetime(Arc<std::sync::atomic::AtomicBool>);
impl Drop for ConnectionLifetime {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

pub enum Route {
    Mcp,
    Hook,
    LaunchHook(Arc<StatusGrant>),
    Notify,
}
pub type Handler = Arc<dyn Fn(Route, &str, Vec<u8>) -> HttpReply + Send + Sync>;
pub struct HttpReply {
    pub status: u16,
    pub body: Vec<u8>,
}

pub struct StatusGrant {
    // A distinct profile path is the ordinary terminal's opaque launch identity.
    profile: Option<PathBuf>,
    publish: Arc<dyn Fn(StatusHook) + Send + Sync>,
}

impl StatusGrant {
    pub(super) fn status_only(&self) -> bool {
        self.profile.is_some()
    }
}

struct TokenEntry {
    session_id: String,
    token: String,
    lead: bool,
    status: Option<Arc<StatusGrant>>,
}

#[derive(Default)]
pub struct Tokens {
    entries: Mutex<Vec<TokenEntry>>,
    in_flight: Mutex<HashMap<String, Weak<Semaphore>>>,
}
impl Tokens {
    pub(super) fn fresh_token() -> String {
        format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        )
    }

    pub fn issue(&self, session_id: &str, lead: bool) -> String {
        let token = Self::fresh_token();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries.retain(|entry| entry.session_id != session_id);
        entries.push(TokenEntry {
            session_id: session_id.to_owned(),
            token: token.clone(),
            lead,
            status: None,
        });
        token
    }

    pub(super) fn register_status(
        &self,
        session_id: &str,
        token: String,
        profile: PathBuf,
        publish: Arc<dyn Fn(StatusHook) + Send + Sync>,
    ) -> Option<PathBuf> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let old = entries
            .iter()
            .position(|entry| entry.session_id == session_id)
            .and_then(|index| entries.swap_remove(index).status)
            .and_then(|grant| grant.profile.clone());
        entries.push(TokenEntry {
            session_id: session_id.to_owned(),
            token,
            lead: false,
            status: Some(Arc::new(StatusGrant {
                profile: Some(profile),
                publish,
            })),
        });
        old
    }

    pub(super) fn attach_team_status(
        &self,
        session_id: &str,
        publish: Arc<dyn Fn(StatusHook) + Send + Sync>,
    ) -> bool {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(entry) = entries
            .iter_mut()
            .find(|entry| entry.session_id == session_id && entry.status.is_none())
        else {
            return false;
        };
        entry.status = Some(Arc::new(StatusGrant {
            profile: None,
            publish,
        }));
        true
    }

    pub(super) fn revoke_status(
        &self,
        session_id: &str,
        profile: Option<&Path>,
    ) -> Option<PathBuf> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let index = entries.iter().position(|entry| {
            entry.session_id == session_id
                && entry
                    .status
                    .as_ref()
                    .and_then(|grant| grant.profile.as_deref())
                    .is_some_and(|current| profile.is_none_or(|profile| current == profile))
        })?;
        entries.swap_remove(index).status.as_ref()?.profile.clone()
    }

    pub(super) fn has_status(&self, session_id: &str) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|entry| {
                entry.session_id == session_id
                    && entry
                        .status
                        .as_ref()
                        .is_some_and(|grant| grant.status_only())
            })
    }

    pub(super) fn drain_status_profiles(&self) -> Vec<PathBuf> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let mut profiles = Vec::new();
        entries.retain(|entry| {
            if let Some(profile) = entry
                .status
                .as_ref()
                .and_then(|grant| grant.profile.as_ref())
            {
                profiles.push(profile.clone());
                false
            } else {
                true
            }
        });
        profiles
    }

    pub(super) fn publish_status(
        &self,
        session_id: &str,
        grant: &Arc<StatusGrant>,
        status: Option<StatusHook>,
    ) -> bool {
        // Serialize publication with replacement and revocation, including requests already admitted at the HTTP head.
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if !entries.iter().any(|entry| {
            entry.session_id == session_id
                && entry
                    .status
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, grant))
        }) {
            return false;
        }
        if let Some(status) = status {
            (grant.publish)(status);
        }
        true
    }

    pub fn revoke(&self, session_id: &str) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|entry| entry.session_id != session_id);
    }

    pub fn resolve(&self, header: Option<&str>) -> Option<(String, bool)> {
        self.resolve_grant(header).map(|(sid, lead, _)| (sid, lead))
    }

    fn resolve_grant(
        &self,
        header: Option<&str>,
    ) -> Option<(String, bool, Option<Arc<StatusGrant>>)> {
        let candidate = header?.strip_prefix("Bearer ")?.as_bytes();
        if candidate.len() != 64 {
            return None;
        }
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found = None;
        // Ponytail: O(64 * active sessions), bounded by the app's live session count.
        // Black-box every accumulated XOR so the optimizer cannot substitute an early-exit comparison.
        for (index, entry) in entries.iter().enumerate() {
            let mut difference = 0u8;
            for (a, b) in candidate.iter().zip(entry.token.as_bytes()) {
                difference = std::hint::black_box(difference | (a ^ b));
            }
            if difference == 0 {
                found = Some(index);
            }
        }
        found.map(|index| {
            let entry = &entries[index];
            (entry.session_id.clone(), entry.lead, entry.status.clone())
        })
    }

    fn acquire_session(&self, session_id: &str) -> std::result::Result<OwnedSemaphorePermit, u16> {
        let mut sessions = self
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Only live connection permits own these semaphores. Keep the map bounded and
        // preserve accounting across token rotation/revocation for the same session.
        sessions.retain(|_, slots| slots.strong_count() > 0);
        let slots = sessions
            .get(session_id)
            .and_then(Weak::upgrade)
            .unwrap_or_else(|| {
                let slots = Arc::new(Semaphore::new(16));
                sessions.insert(session_id.to_owned(), Arc::downgrade(&slots));
                slots
            });
        slots.try_acquire_owned().map_err(|_| 503u16)
    }
}

pub struct LoopbackServer {
    pub port: u16,
    task: JoinHandle<()>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    #[cfg(test)]
    bound_addr: std::net::SocketAddr,
}
impl LoopbackServer {
    pub fn start(
        rt: &tokio::runtime::Handle,
        tokens: Arc<Tokens>,
        handler: Handler,
    ) -> crate::Result<Self> {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let bound_addr = listener.local_addr()?;
        let port = bound_addr.port();
        listener.set_nonblocking(true)?;
        let _entered = rt.enter();
        let listener = TcpListener::from_std(listener)?;
        let (stop, mut stopping) = tokio::sync::oneshot::channel();
        let task = rt.spawn(async move {
            let slots = Arc::new(Semaphore::new(64));
            let handler_slots = Arc::new(Semaphore::new(MAX_HANDLERS));
            let mut connections = JoinSet::new();
            let mut accept_error_logged = false;
            loop {
                tokio::select! {
                    biased;
                    _ = &mut stopping => break,
                    _ = connections.join_next(), if !connections.is_empty() => {}
                    accepted = listener.accept() => {
                        let (mut stream, _) = match accepted {
                            Ok(connection) => connection,
                            Err(_) => {
                                if !accept_error_logged {
                                    tracing::warn!("team HTTP accept failed; retrying");
                                    accept_error_logged = true;
                                }
                                tokio::time::sleep(Duration::from_millis(50)).await;
                                continue;
                            }
                        };
                        let Ok(slot) = slots.clone().try_acquire_owned() else {
                            // Finish the fixed rejection (including socket write readiness) without
                            // spawning unbounded overload tasks or admitting another handler.
                            let _ = timeout(READ_TIMEOUT, write_reply(&mut stream, empty(503))).await;
                            continue;
                        };
                        let tokens = tokens.clone();
                        let handler = handler.clone();
                        let handler_slots = handler_slots.clone();
                        connections.spawn(async move {
                            let _slot = slot;
                            serve(stream, port, tokens, handler, handler_slots).await;
                        });
                    }
                }
            }
            drop(listener);
            // Service shutdown has resolved held waits. Give their empty replies a bounded drain
            // before JoinSet drops sockets; incomplete/misbehaving clients cannot hold shutdown open.
            let _ = timeout(Duration::from_secs(1), async {
                while connections.join_next().await.is_some() {}
            }).await;
        });
        Ok(Self {
            port,
            task,
            stop: Some(stop),
            #[cfg(test)]
            bound_addr,
        })
    }

    pub(super) fn shutdown(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        // Dropping the JoinSet also aborts all asynchronous connection tasks. A running
        // blocking handler finishes on its own; it must enforce its application wait cap.
        if self.stop.is_some() {
            self.task.abort();
        }
    }
}

fn empty(status: u16) -> HttpReply {
    HttpReply {
        status,
        body: Vec::new(),
    }
}

async fn serve(
    mut stream: TcpStream,
    port: u16,
    tokens: Arc<Tokens>,
    handler: Handler,
    handler_slots: Arc<Semaphore>,
) {
    let mut session_slot = None;
    let reply = match timeout(READ_TIMEOUT, read_head(&mut stream)).await {
        Ok(Ok(head)) => match parse_head(&head, port, &tokens, &mut session_slot) {
            Ok(request) => {
                let mut body = vec![0; request.length];
                match timeout(READ_TIMEOUT, stream.read_exact(&mut body)).await {
                    Ok(Ok(_)) => {
                        let Ok(handler_slot) = handler_slots.try_acquire_owned() else {
                            let _ =
                                timeout(READ_TIMEOUT, write_reply(&mut stream, empty(503))).await;
                            return;
                        };
                        let lifetime = ConnectionLifetime(Arc::default());
                        let disconnected = lifetime.0.clone();
                        let task = tokio::task::spawn_blocking(move || {
                            let _handler_slot = handler_slot;
                            DISCONNECTED.with(|slot| *slot.borrow_mut() = Some(disconnected));
                            let reply = (handler)(request.route, &request.session_id, body);
                            DISCONNECTED.with(|slot| *slot.borrow_mut() = None);
                            reply
                        });
                        let mut extra = [0u8; 1];
                        tokio::select! {
                            // EOF/error means disconnect; extra data violates one-request framing.
                            biased;
                            _ = stream.read(&mut extra) => return,
                            reply = task => reply.unwrap_or_else(|_| empty(500)),
                        }
                    }
                    Ok(Err(_)) => return,
                    Err(_) => empty(408),
                }
            }
            Err(status) => empty(status),
        },
        Ok(Err(status)) => empty(status),
        Err(_) => empty(408),
    };
    // Disconnection, including a client abandoning a long-poll, is an ordinary I/O error.
    let _ = timeout(READ_TIMEOUT, write_reply(&mut stream, reply)).await;
}

async fn read_head(stream: &mut TcpStream) -> std::result::Result<Vec<u8>, u16> {
    let mut head = Vec::new();
    // Read only the head: an oversized declared body is rejected before any body read.
    loop {
        if head.len() == HEAD_LIMIT {
            return Err(431);
        }
        let byte = stream.read_u8().await.map_err(|_| 400u16)?;
        head.push(byte);
        if head.ends_with(b"\r\n\r\n") {
            return Ok(head);
        }
    }
}

struct Request {
    route: Route,
    session_id: String,
    length: usize,
}

fn parse_head(
    head: &[u8],
    port: u16,
    tokens: &Tokens,
    session_slot: &mut Option<OwnedSemaphorePermit>,
) -> std::result::Result<Request, u16> {
    let head = std::str::from_utf8(head).map_err(|_| 400u16)?;
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().ok_or(400u16)?.split(' ');
    let method = request_line.next().ok_or(400u16)?;
    let path = request_line.next().ok_or(400u16)?;
    if method.is_empty()
        || path.is_empty()
        || request_line.next() != Some("HTTP/1.1")
        || request_line.next().is_some()
    {
        return Err(400);
    }
    let mut host = None;
    let mut auth = None;
    let mut length = None;
    let mut origin = false;
    let mut transfer_encoding = false;
    for line in lines.take_while(|line| !line.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(400u16)?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
            || value.bytes().any(|c| c != b'\t' && (c < 32 || c == 127))
        {
            return Err(400);
        }
        let value = value.trim_matches([' ', '\t']);
        if name.eq_ignore_ascii_case("host") {
            if host.replace(value).is_some() {
                return Err(403);
            }
        } else if name.eq_ignore_ascii_case("authorization") {
            if auth.replace(value).is_some() {
                return Err(401);
            }
        } else if name.eq_ignore_ascii_case("content-length") {
            if length.is_some() || value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
                return Err(400);
            }
            let n = value.parse::<u64>().map_err(|_| 413u16)?;
            if n > BODY_LIMIT as u64 {
                return Err(413);
            }
            length = Some(n as usize);
        } else if name.eq_ignore_ascii_case("origin") {
            origin = true;
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            transfer_encoding = true;
        }
    }
    if origin || host != Some(format!("127.0.0.1:{port}").as_str()) {
        return Err(403);
    }
    let (session_id, is_lead, status) = tokens.resolve_grant(auth).ok_or(401u16)?;
    *session_slot = Some(tokens.acquire_session(&session_id)?);
    if transfer_encoding {
        return Err(400);
    }
    let (route, sid) = if path == "/mcp" {
        if !is_lead {
            return Err(403);
        }
        (Route::Mcp, None)
    } else if let Some(sid) = path.strip_prefix("/hook/") {
        (status.map_or(Route::Hook, Route::LaunchHook), Some(sid))
    } else if let Some(sid) = path.strip_prefix("/notify/") {
        if status.is_some_and(|grant| grant.status_only()) {
            return Err(403);
        }
        (Route::Notify, Some(sid))
    } else {
        return Err(404);
    };
    if let Some(sid) = sid {
        if sid.is_empty()
            || sid.len() > 64
            || !sid.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(404);
        }
        if sid != session_id {
            return Err(403);
        }
    }
    if method != "POST" {
        return Err(405);
    }
    let length = length.ok_or(411u16)?;
    Ok(Request {
        route,
        session_id,
        length,
    })
}

async fn write_reply(stream: &mut TcpStream, reply: HttpReply) -> std::io::Result<()> {
    let reason = match reply.status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Response",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", reply.status);
    if reply.status == 405 {
        head.push_str("Allow: POST\r\n");
    }
    if !reply.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        reply.body.len()
    ));
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&reply.body).await?;
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{timeout, Duration},
    };

    fn setup() -> (LoopbackServer, Arc<Tokens>, String) {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let handler: Handler = Arc::new(|_, _, _| HttpReply {
            status: 202,
            body: vec![],
        });
        let server =
            LoopbackServer::start(&tokio::runtime::Handle::current(), tokens.clone(), handler)
                .unwrap();
        (server, tokens, token)
    }
    fn request(
        port: u16,
        token: &str,
        method: &str,
        path: &str,
        extra: &str,
        body: &str,
    ) -> String {
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len())
    }
    async fn exchange(port: u16, request: &str) -> String {
        timeout(Duration::from_secs(3), async {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut bytes = vec![];
            stream.read_to_end(&mut bytes).await.unwrap();
            String::from_utf8(bytes).unwrap()
        })
        .await
        .expect("server did not close the connection")
    }
    fn status(reply: &str, code: u16) {
        assert!(
            reply.starts_with(&format!("HTTP/1.1 {code} ")),
            "unexpected status: {reply}"
        );
        assert!(reply.contains("Connection: close\r\n"));
    }

    // S-TEAM-5
    #[tokio::test]
    async fn rejects_bad_token_with_401() {
        let (s, _, token) = setup();
        for auth in [
            "".to_string(),
            format!("Authorization: Bearer {}\r\n", "0".repeat(64)),
            format!("Authorization: bearer {token}\r\n"),
        ] {
            let reply = exchange(s.port, &format!("POST /unknown HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{auth}Content-Length: 0\r\n\r\n", s.port)).await;
            status(&reply, 401);
            assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, "");
            assert!(!reply.contains("WWW-Authenticate"));
        }
    }
    // S-TEAM-5
    #[tokio::test]
    async fn binds_loopback_only() {
        let (s, _, _) = setup();
        assert_eq!(s.bound_addr.ip(), std::net::Ipv4Addr::LOCALHOST);
        let stream = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        assert!(stream.peer_addr().unwrap().ip().is_loopback());
        drop(s);
        tokio::task::yield_now().await;
    }
    // S-TEAM-5
    #[tokio::test]
    async fn connection_65_gets_503() {
        let (s, _, token) = setup();
        let mut clients = Vec::new();
        for _ in 0..64 {
            let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
            client.write_all(b"POST /mcp HTTP/1.1\r\n").await.unwrap();
            clients.push(client);
        }
        // FIFO acceptance means these incomplete heads occupy all slots before the next accept.
        status(
            &exchange(s.port, &request(s.port, &token, "POST", "/mcp", "", "")).await,
            503,
        );
        drop(clients);
    }
    // S-TEAM-5
    #[tokio::test]
    async fn framing_and_auth_precede_routes() {
        let (s, _, token) = setup();
        for path in ["/mcp", "/hook/other", "/unknown"] {
            status(
                &exchange(s.port, &request(s.port, "wrong", "GET", path, "", "")).await,
                401,
            );
        }
        let base = request(s.port, &token, "POST", "/mcp", "", "");
        status(
            &exchange(s.port, &base.replace("Content-Length: 0\r\n", "")).await,
            411,
        );
        for framing in [
            "Transfer-Encoding: chunked",
            "Content-Length: -1",
            "Content-Length: 0\r\nContent-Length: 0",
        ] {
            status(
                &exchange(s.port, &base.replace("Content-Length: 0", framing)).await,
                400,
            );
        }
        status(
            &exchange(s.port, &base.replace("/mcp", "/unknown")).await,
            404,
        );
        status(
            &exchange(s.port, &base.replace("Host:", "hOsT:")).await,
            202,
        );
    }
    // S-TEAM-5
    #[tokio::test]
    async fn exact_size_limits_are_accepted() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let handler: Handler = Arc::new(|_, _, body| HttpReply {
            status: 200,
            body: body.len().to_string().into_bytes(),
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        let base = request(s.port, &token, "POST", "/mcp", "", "");
        let pad = "x".repeat(16384 - base.len() - 9);
        let req = request(
            s.port,
            &token,
            "POST",
            "/mcp",
            &format!("X-Pad: {pad}\r\n"),
            "",
        );
        assert_eq!(req.len(), 16384);
        status(&exchange(s.port, &req).await, 200);
        let reply = exchange(
            s.port,
            &request(s.port, &token, "POST", "/mcp", "", &"x".repeat(1048576)),
        )
        .await;
        status(&reply, 200);
        assert!(reply.ends_with("\r\n\r\n1048576"));
    }
    // S-TEAM-5
    #[tokio::test]
    async fn recorded_clients_run_one_replays() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let handler: Handler = Arc::new(|route, sid, body| {
            assert!(matches!(route, Route::Mcp));
            assert_eq!(sid, "lead-1");
            let message: serde_json::Value = serde_json::from_slice(&body).unwrap();
            if message["method"]
                .as_str()
                .unwrap()
                .starts_with("notifications/")
            {
                HttpReply {
                    status: 202,
                    body: vec![],
                }
            } else {
                HttpReply { status: 200, body }
            }
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        for recording in [
            include_str!("../../../../fixtures/protocol/team-mcp-claude.http.txt"),
            include_str!("../../../../fixtures/protocol/team-mcp-codex.http.txt"),
        ] {
            let first_run = recording
                .split("===== run 1:")
                .nth(1)
                .unwrap()
                .split("===== run 2:")
                .next()
                .unwrap()
                .replace("\r\n", "\n");
            for recorded in first_run.split("##### request ").skip(1) {
                let recorded = recorded
                    .split_once('\n')
                    .unwrap()
                    .1
                    .split("##### response ")
                    .next()
                    .unwrap();
                let (head, body) = recorded.split_once("\n\n").unwrap();
                let body = body.lines().next().unwrap_or("");
                let head = head
                    .replace("<token>", &token)
                    .replace("<port>", &s.port.to_string())
                    .replace('\n', "\r\n");
                let req = format!("{head}\r\n\r\n{body}");
                let reply = exchange(s.port, &req).await;
                let expected = if head.starts_with("GET ") {
                    405
                } else if body.contains("notifications/initialized") {
                    202
                } else {
                    200
                };
                status(&reply, expected);
                assert!(!reply.to_lowercase().contains("mcp-session-id"));
                if expected == 200 {
                    assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, body);
                }
            }
        }
    }
    // S-TEAM-5
    #[tokio::test]
    async fn stalled_head_and_body_time_out() {
        let (s, _, token) = setup();
        let mut head_client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        head_client
            .write_all(b"POST /mcp HTTP/1.1\r\n")
            .await
            .unwrap();
        let mut body_client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        body_client
            .write_all(
                request(s.port, &token, "POST", "/mcp", "", "")
                    .replace("Content-Length: 0", "Content-Length: 1")
                    .as_bytes(),
            )
            .await
            .unwrap();
        for mut client in [head_client, body_client] {
            let mut reply = String::new();
            timeout(Duration::from_secs(12), client.read_to_string(&mut reply))
                .await
                .unwrap()
                .unwrap();
            status(&reply, 408);
        }
    }
    // S-TEAM-5
    #[tokio::test]
    async fn rejects_foreign_host_and_origin() {
        let (s, _, token) = setup();
        for host in [
            "evil.example".into(),
            "localhost:1".into(),
            format!("127.0.0.1:{}@evil.example", s.port),
        ] {
            status(&exchange(s.port, &format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n")).await, 403);
        }
        status(
            &exchange(
                s.port,
                &request(s.port, &token, "POST", "/mcp", "oRiGiN: null\r\n", ""),
            )
            .await,
            403,
        );
    }
    // S-TEAM-5
    #[tokio::test]
    async fn body_over_limit_413() {
        let (s, _, token) = setup();
        let req = request(s.port, &token, "POST", "/mcp", "", "")
            .replace("Content-Length: 0", "Content-Length: 1048577");
        status(&exchange(s.port, &req).await, 413);
    }
    // S-TEAM-5
    #[tokio::test]
    async fn get_is_405() {
        let (s, _, token) = setup();
        for method in ["GET", "DELETE", "PUT"] {
            for path in ["/mcp", "/hook/lead-1", "/notify/lead-1"] {
                let req = request(
                    s.port,
                    &token,
                    method,
                    path,
                    "MCP-Protocol-Version: arbitrary\r\n",
                    "",
                )
                .replace("Content-Length: 0\r\n", "");
                let reply = exchange(s.port, &req).await;
                status(&reply, 405);
                assert!(reply.contains("Allow: POST\r\n"));
                assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, "");
                assert!(!reply.to_lowercase().contains("mcp-session-id"));
            }
        }
    }
    // S-TEAM-5
    #[test]
    fn token_is_64_hex_and_unique() {
        let tokens = Tokens::default();
        let mut seen = HashSet::new();
        for i in 0..1000 {
            let sid = format!("session-{i}");
            let lead = i % 2 == 0;
            let token = tokens.issue(&sid, lead);
            assert_eq!(token.len(), 64);
            assert!(token
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
            assert_eq!(
                tokens.resolve(Some(&format!("Bearer {token}"))),
                Some((sid, lead))
            );
            assert!(seen.insert(token));
        }
    }

    #[test]
    fn m35_status_hook_admitted_generation_is_fenced() {
        let tokens = Tokens::default();
        let reports = Arc::new(Mutex::new(Vec::new()));
        let publish = {
            let reports = reports.clone();
            Arc::new(move |event| reports.lock().unwrap().push(event))
        };
        let first = PathBuf::from("first/settings.json");
        let second = PathBuf::from("second/settings.json");
        let old = Tokens::fresh_token();
        tokens.register_status("session-1", old.clone(), first.clone(), publish.clone());
        let head = request(1234, &old, "POST", "/hook/session-1", "", "");
        let admitted = parse_head(head.as_bytes(), 1234, &tokens, &mut None)
            .ok()
            .unwrap();
        let Route::LaunchHook(old_grant) = admitted.route else {
            panic!("expected status-only scope");
        };
        let new = Tokens::fresh_token();
        assert_eq!(
            tokens.register_status("session-1", new.clone(), second.clone(), publish),
            Some(first.clone())
        );
        assert!(tokens.revoke_status("session-1", Some(&first)).is_none());
        assert!(!tokens.publish_status("session-1", &old_grant, Some(StatusHook::PromptSubmitted)));
        assert!(reports.lock().unwrap().is_empty());
        let head = request(1234, &new, "POST", "/hook/session-1", "", "");
        let current = parse_head(head.as_bytes(), 1234, &tokens, &mut None)
            .ok()
            .unwrap();
        let Route::LaunchHook(current_grant) = current.route else {
            panic!("expected status-only scope");
        };
        assert!(!tokens.publish_status("other", &current_grant, Some(StatusHook::Started)));
        assert!(tokens.publish_status("session-1", &current_grant, Some(StatusHook::Started)));
        assert_eq!(*reports.lock().unwrap(), vec![StatusHook::Started]);
        assert_eq!(
            tokens.revoke_status("session-1", Some(&second)),
            Some(second)
        );
        assert!(!tokens.publish_status(
            "session-1",
            &current_grant,
            Some(StatusHook::PromptSubmitted)
        ));
        assert_eq!(*reports.lock().unwrap(), vec![StatusHook::Started]);
    }
    // S-TEAM-5
    #[tokio::test]
    async fn revoked_token_401() {
        let (s, tokens, old) = setup();
        let new = tokens.issue("lead-1", true);
        status(
            &exchange(s.port, &request(s.port, &old, "POST", "/mcp", "", "")).await,
            401,
        );
        status(
            &exchange(s.port, &request(s.port, &new, "POST", "/mcp", "", "")).await,
            202,
        );
        tokens.revoke("lead-1");
        status(
            &exchange(s.port, &request(s.port, &new, "POST", "/mcp", "", "")).await,
            401,
        );
    }
    // S-TEAM-5
    #[tokio::test]
    async fn header_over_limit_431() {
        let (s, _, token) = setup();
        let req = request(
            s.port,
            &token,
            "POST",
            "/mcp",
            &format!("X-Pad: {}\r\n", "x".repeat(16384)),
            "",
        );
        status(&exchange(s.port, &req).await, 431);
    }
    // S-TEAM-5
    #[tokio::test]
    async fn hook_token_must_match_sid() {
        let (s, _, token) = setup();
        for route in ["hook", "notify"] {
            status(
                &exchange(
                    s.port,
                    &request(s.port, &token, "POST", &format!("/{route}/lead-2"), "", ""),
                )
                .await,
                403,
            );
            status(
                &exchange(
                    s.port,
                    &request(s.port, &token, "POST", &format!("/{route}/lead-1"), "", ""),
                )
                .await,
                202,
            );
            for invalid in ["", "a_b", "a/b", "%61", &"a".repeat(65)] {
                status(
                    &exchange(
                        s.port,
                        &request(
                            s.port,
                            &token,
                            "POST",
                            &format!("/{route}/{invalid}"),
                            "",
                            "",
                        ),
                    )
                    .await,
                    404,
                );
            }
        }
    }
    // S-TEAM-5
    #[tokio::test]
    async fn post_mcp_reaches_handler_with_session_id() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let handler: Handler = Arc::new(|route, sid, body| {
            assert!(matches!(route, Route::Mcp));
            assert_eq!(sid, "lead-1");
            assert_eq!(body, b"{\"method\":\"initialize\"}");
            HttpReply {
                status: 200,
                body: b"{}".to_vec(),
            }
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        let reply = exchange(
            s.port,
            &request(
                s.port,
                &token,
                "POST",
                "/mcp",
                "mCp-PrOtOcOl-VeRsIoN: 2026-07-28\r\n",
                "{\"method\":\"initialize\"}",
            ),
        )
        .await;
        status(&reply, 200);
        assert!(reply.contains("Content-Type: application/json\r\nContent-Length: 2\r\n"));
        assert!(reply.ends_with("\r\n\r\n{}"));
        assert!(!reply.to_lowercase().contains("mcp-session-id"));
    }
    // S-TEAM-5
    #[tokio::test]
    async fn slot_released_after_client_disconnect() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = std::sync::Mutex::new(release_rx);
        let handler: Handler = Arc::new(move |_, _, body| {
            if body == b"wait" {
                started_tx.send(()).unwrap();
                let _ = release_rx.lock().unwrap().recv();
            }
            HttpReply {
                status: 202,
                body: vec![],
            }
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        client
            .write_all(request(s.port, &token, "POST", "/mcp", "", "wait").as_bytes())
            .await
            .unwrap();
        timeout(Duration::from_secs(2), started_rx.recv())
            .await
            .unwrap()
            .unwrap();
        drop(client);
        // Keep all 64 successors open: every one must have a slot, not just a TCP backlog entry.
        let mut clients = Vec::new();
        for _ in 0..64 {
            let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
            client.write_all(b"POST /mcp HTTP/1.1\r\n").await.unwrap();
            clients.push(client);
        }
        for mut client in clients {
            let tail = format!(
                "Host: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n",
                s.port
            );
            client.write_all(tail.as_bytes()).await.unwrap();
            let mut reply = String::new();
            timeout(Duration::from_secs(3), client.read_to_string(&mut reply))
                .await
                .unwrap()
                .unwrap();
            status(&reply, 202);
        }
        release_tx.send(()).unwrap();
    }

    // S-TEAM-5
    #[tokio::test]
    async fn running_handlers_cap_503() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let other = tokens.issue("lead-2", true);
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
        let (finished_tx, mut finished_rx) = tokio::sync::mpsc::unbounded_channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let handler: Handler = Arc::new(move |_, _, body| {
            if body == b"wait" {
                started_tx.send(()).unwrap();
                let _ = release_rx.lock().unwrap().recv();
                finished_tx.send(()).unwrap();
            }
            empty(202)
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        // Each signal counts one more running handler before its client disconnects.
        for _ in 0..64 {
            let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
            client
                .write_all(request(s.port, &token, "POST", "/mcp", "", "wait").as_bytes())
                .await
                .unwrap();
            timeout(Duration::from_secs(2), started_rx.recv())
                .await
                .unwrap()
                .unwrap();
            drop(client);
        }
        // A different authenticated session must share the server-wide handler cap.
        let rejected = exchange(s.port, &request(s.port, &other, "POST", "/mcp", "", "")).await;
        assert!(finished_rx.try_recv().is_err());
        drop(release_tx);
        for _ in 0..64 {
            timeout(Duration::from_secs(2), finished_rx.recv())
                .await
                .unwrap()
                .unwrap();
        }
        let recovered = timeout(Duration::from_secs(2), async {
            loop {
                let reply =
                    exchange(s.port, &request(s.port, &other, "POST", "/mcp", "", "")).await;
                if reply.starts_with("HTTP/1.1 202 ") {
                    break reply;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        status(&rejected, 503);
        assert_eq!(rejected.split_once("\r\n\r\n").unwrap().1, "");
        status(&recovered, 202);
    }

    // S-TEAM-5
    #[tokio::test]
    async fn per_session_in_flight_cap_503() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let other = tokens.issue("lead-2", true);
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let handler: Handler = Arc::new(move |_, _, body| {
            if body == b"wait" {
                started_tx.send(()).unwrap();
                let _ = release_rx.lock().unwrap().recv();
            }
            empty(202)
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        let mut clients = Vec::new();
        for _ in 0..16 {
            let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
            client
                .write_all(request(s.port, &token, "POST", "/mcp", "", "wait").as_bytes())
                .await
                .unwrap();
            clients.push(client);
        }
        // Each handler signals before waiting for the shared receiver lock.
        for _ in 0..16 {
            timeout(Duration::from_secs(2), started_rx.recv())
                .await
                .unwrap()
                .unwrap();
        }
        let rejected = exchange(s.port, &request(s.port, &token, "POST", "/mcp", "", "")).await;
        let admitted = exchange(s.port, &request(s.port, &other, "POST", "/mcp", "", "")).await;
        // Disconnect must return the per-session permit while all handlers still wait.
        drop(clients.pop());
        let recovered = timeout(Duration::from_secs(2), async {
            loop {
                let reply =
                    exchange(s.port, &request(s.port, &token, "POST", "/mcp", "", "")).await;
                if reply.starts_with("HTTP/1.1 202 ") {
                    break reply;
                }
                tokio::task::yield_now().await;
            }
        })
        .await;
        drop(release_tx);
        status(&rejected, 503);
        assert!(rejected.ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"));
        status(&admitted, 202);
        status(&recovered.unwrap(), 202);
    }

    // S-TEAM-5
    #[tokio::test]
    async fn worker_token_cannot_call_mcp() {
        let (s, tokens, _) = setup();
        let token = tokens.issue("worker-1", false);
        let reply = exchange(s.port, &request(s.port, &token, "POST", "/mcp", "", "")).await;
        status(&reply, 403);
        assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, "");
        for route in ["hook", "notify"] {
            status(
                &exchange(
                    s.port,
                    &request(
                        s.port,
                        &token,
                        "POST",
                        &format!("/{route}/worker-1"),
                        "",
                        "",
                    ),
                )
                .await,
                202,
            );
            status(
                &exchange(
                    s.port,
                    &request(s.port, &token, "POST", &format!("/{route}/lead-1"), "", ""),
                )
                .await,
                403,
            );
        }
    }

    // S-TEAM-5
    #[tokio::test]
    async fn localhost_host_is_403() {
        let (s, _, token) = setup();
        let req = request(s.port, &token, "POST", "/mcp", "", "").replace("127.0.0.1", "localhost");
        let reply = exchange(s.port, &req).await;
        status(&reply, 403);
        assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, "");
    }

    // S-TEAM-5
    #[tokio::test]
    async fn extra_bytes_close_connection_while_handler_waits() {
        let tokens = Arc::new(Tokens::default());
        let token = tokens.issue("lead-1", true);
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let started_tx = Mutex::new(Some(started_tx));
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let handler: Handler = Arc::new(move |_, _, _| {
            started_tx.lock().unwrap().take().unwrap().send(()).unwrap();
            let _ = release_rx.lock().unwrap().recv();
            empty(202)
        });
        let s = LoopbackServer::start(&tokio::runtime::Handle::current(), tokens, handler).unwrap();
        let mut client = TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        client
            .write_all(request(s.port, &token, "POST", "/mcp", "", "").as_bytes())
            .await
            .unwrap();
        timeout(Duration::from_secs(2), started_rx)
            .await
            .unwrap()
            .unwrap();
        client.write_all(b"x").await.unwrap();
        let mut reply = Vec::new();
        let closed = timeout(Duration::from_secs(1), client.read_to_end(&mut reply)).await;
        drop(release_tx);
        assert!(
            closed.is_ok(),
            "extra bytes must close the connection while the handler is blocked"
        );
        assert!(
            reply.is_empty(),
            "protocol errors must not deliver the handler reply"
        );
    }
}
