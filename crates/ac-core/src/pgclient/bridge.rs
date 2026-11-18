//! Per-launch MCP transport for the app's PostgreSQL tools.
use std::{fmt, future::Future, io, path::Path, pin::Pin, sync::Arc};

use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncWrite};

use crate::{model::AgentKind, Result as CoreResult};

#[cfg(windows)]
use {
    serde::{Deserialize, Serialize},
    std::{
        collections::HashMap,
        sync::{Mutex, PoisonError},
    },
    tokio::{
        io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader},
        net::windows::named_pipe::{
            ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
        },
        sync::mpsc,
        task::JoinHandle,
        time::{self, Duration, Instant},
    },
};

pub const BRIDGE_ARG: &str = "--db-bridge";
pub const SERVER_NAME: &str = "agent_console_db";
pub const PIPE_ENV: &str = "AC_DB_BRIDGE_PIPE";
pub const TOKEN_ENV: &str = "AC_DB_BRIDGE_TOKEN";

#[cfg(windows)]
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
/// A bridge that never connects must not leave a usable name and token behind (they sit in the agent's env).
#[cfg(windows)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);

pub struct BridgeLaunch {
    pub pipe: String,
    pub token: String,
}

impl fmt::Debug for BridgeLaunch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeLaunch").finish_non_exhaustive()
    }
}

pub struct ToolCall {
    pub session_id: String,
    pub tool: String,
    pub arguments: Value,
    pub tool_use_id: Option<String>,
}

pub type ToolHandler = Arc<
    dyn Fn(ToolCall) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> + Send + Sync,
>;

pub fn launch(
    agent: AgentKind,
    exe: &Path,
    config: &BridgeLaunch,
) -> (Vec<String>, Vec<(String, String)>) {
    let exe = exe.to_string_lossy();
    let args = match agent {
        AgentKind::Claude => vec![
            "--mcp-config".into(),
            json!({"mcpServers":{(SERVER_NAME):{"command":exe,"args":[BRIDGE_ARG]}}}).to_string(),
        ],
        AgentKind::Codex => vec![
            "-c".into(),
            format!("mcp_servers.{SERVER_NAME}.command={}", json!(exe)),
            "-c".into(),
            format!("mcp_servers.{SERVER_NAME}.args={}", json!([BRIDGE_ARG])),
            "-c".into(),
            format!(
                "mcp_servers.{SERVER_NAME}.env_vars={}",
                json!([PIPE_ENV, TOKEN_ENV])
            ),
        ],
        AgentKind::Blank => return (vec![], vec![]),
    };
    let env = vec![
        (PIPE_ENV.into(), config.pipe.clone()),
        (TOKEN_ENV.into(), config.token.clone()),
    ];
    (args, env)
}

pub fn run_from_env() -> i32 {
    let (Ok(pipe), Ok(token)) = (std::env::var(PIPE_ENV), std::env::var(TOKEN_ENV)) else {
        eprintln!("Missing {PIPE_ENV} or {TOKEN_ENV}");
        return 2;
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .and_then(|runtime| {
            let result = runtime.block_on(serve_stdio(
                tokio::io::BufReader::new(tokio::io::stdin()),
                tokio::io::stdout(),
                &pipe,
                &token,
            ));
            // A blocking stdin read can still be pending when the server closes the pipe.
            runtime.shutdown_background();
            result
        });
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Database bridge: {error}");
            1
        }
    }
}

#[cfg(windows)]
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Authentication<'a> {
    #[serde(borrow)]
    token: std::borrow::Cow<'a, str>,
}

#[cfg(windows)]
#[derive(Deserialize, Serialize)]
struct PipeCall {
    tool: String,
    arguments: Value,
    tool_use_id: Option<String>,
}

#[cfg(windows)]
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum PipeReply {
    Ok(Value),
    Error(String),
}

#[cfg(windows)]
pub async fn serve_stdio<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    input: R,
    output: W,
    pipe: &str,
    token: &str,
) -> io::Result<()> {
    serve_mcp(input, output, connect(pipe), token).await
}

#[cfg(windows)]
async fn serve_mcp<P: AsyncRead + AsyncWrite + Unpin>(
    input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
    pipe: impl Future<Output = io::Result<P>>,
    token: &str,
) -> io::Result<()> {
    let mut pipe = BufReader::new(pipe.await?);
    time::timeout(AUTH_TIMEOUT, async {
        write_json(
            pipe.get_mut(),
            &Authentication {
                token: token.into(),
            },
        )
        .await?;
        let mut line = Vec::new();
        if !read_frame(&mut pipe, &mut line, FrameSource::Pipe).await? {
            return Err(pipe_closed());
        }
        if !serde_json::from_slice::<Value>(&line).is_ok_and(|ack| ack == json!({"auth":"ok"})) {
            return Err(invalid_message());
        }
        Ok(())
    })
    .await
    .map_err(|_| {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "database bridge authentication timed out",
        )
    })??;

    let (send, mut receive) = mpsc::channel(16);
    tokio::select! {
        // EOF cancels the current call even when another request is waiting in the queue.
        biased;
        ended = queue_stdin(input, send) => ended,
        served = async {
            loop {
                let line = tokio::select! {
                    line = receive.recv() => match line {
                        Some(line) => line,
                        None => return Ok(()),
                    },
                    error = unexpected_pipe_read(&mut pipe) => return Err(error),
                };
                if let Some(reply) = mcp_reply(&line, &mut pipe).await? {
                    tokio::select! {
                        written = write_json(&mut output, &reply) => written?,
                        error = unexpected_pipe_read(&mut pipe) => return Err(error),
                    }
                }
            }
        } => served,
    }
}

#[cfg(windows)]
async fn queue_stdin(
    mut input: impl AsyncBufRead + Unpin,
    send: mpsc::Sender<Vec<u8>>,
) -> io::Result<()> {
    loop {
        let mut line = Vec::new();
        if !read_frame(&mut input, &mut line, FrameSource::Stdin).await?
            || send.send(line).await.is_err()
        {
            return Ok(());
        }
    }
}

#[cfg(windows)]
async fn input_ended(input: &mut (impl AsyncBufRead + Unpin)) -> io::Result<()> {
    if input.fill_buf().await?.is_empty() {
        return Ok(());
    }
    // The next request is buffered. Leave it unread until the current one finishes.
    std::future::pending().await
}

#[cfg(windows)]
async fn unexpected_pipe_read(pipe: &mut (impl AsyncBufRead + Unpin)) -> io::Error {
    match pipe.fill_buf().await {
        Ok([]) => pipe_closed(),
        Ok(_) => io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected database bridge reply",
        ),
        Err(error) => error,
    }
}

#[cfg(windows)]
fn pipe_closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "database bridge pipe closed")
}

#[cfg(not(windows))]
pub async fn serve_stdio<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    _input: R,
    _output: W,
    _pipe: &str,
    _token: &str,
) -> io::Result<()> {
    Err(unsupported())
}

#[cfg(windows)]
async fn mcp_reply(
    line: &[u8],
    pipe: &mut BufReader<impl AsyncRead + AsyncWrite + Unpin>,
) -> io::Result<Option<Value>> {
    let Ok(request) = serde_json::from_slice::<Value>(line) else {
        return Ok(Some(rpc_error(&Value::Null, -32700, "Parse error")));
    };
    let id = request.get("id").unwrap_or(&Value::Null);
    let method = request["method"].as_str();
    if request["jsonrpc"] != "2.0"
        || method.is_none()
        || !(id.is_null() || id.is_string() || id.is_number())
    {
        return Ok(Some(rpc_error(&Value::Null, -32600, "Invalid Request")));
    }
    let Some(method) = method.filter(|_| request.get("id").is_some()) else {
        return Ok(None);
    };
    let params = &request["params"];
    let result = match method {
        "initialize" => {
            let version = match params["protocolVersion"].as_str() {
                Some("2025-11-25") => "2025-11-25",
                _ => "2025-06-18",
            };
            json!({
                "protocolVersion": version, "capabilities": {"tools":{}},
                "serverInfo":{"name":"agent-console-db","version":env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" => json!({}),
        "tools/list" => tool_list(),
        "tools/call" => {
            let Some(tool) = params["name"].as_str() else {
                return Ok(Some(rpc_error(id, -32602, "Invalid params")));
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let call = PipeCall {
                tool: tool.into(),
                arguments,
                tool_use_id: params["_meta"]["claudecode/toolUseId"]
                    .as_str()
                    .map(str::to_owned),
            };
            write_json(pipe.get_mut(), &call).await?;
            let mut line = Vec::new();
            if !read_frame(pipe, &mut line, FrameSource::ToolReply).await? {
                return Err(pipe_closed());
            }
            let reply = serde_json::from_slice(&line).map_err(|_| invalid_message())?;
            let (text, is_error) = match reply {
                PipeReply::Ok(value) => (value.to_string(), false),
                PipeReply::Error(message) => (message, true),
            };
            json!({"content":[{"type":"text","text":text}],"isError":is_error})
        }
        _ => return Ok(Some(rpc_error(id, -32601, "Method not found"))),
    };
    Ok(Some(json!({"jsonrpc":"2.0","id":id,"result":result})))
}

#[cfg(windows)]
fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[cfg(windows)]
fn tool_list() -> Value {
    let string = json!({"type":"string"});
    let tool = |name, description, properties, required| {
        json!({
            "name":name,
            "description":format!("{description} Limits: 15 s, 500 rows, 256 KB."),
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":true},
        })
    };
    json!({"tools":[
        tool("db_list_tables", "List tables in the bound database (read-only).",
            json!({"schema": string}), json!([])),
        tool("db_describe_table", "Describe a table in the bound database (read-only).",
            json!({"schema": string, "table": string}), json!(["table"])),
        tool("db_query", "Run read-only SQL on the bound database.",
            json!({"sql": string}), json!(["sql"])),
    ]})
}

#[cfg(windows)]
async fn write_json(
    output: &mut (impl AsyncWrite + Unpin),
    value: &impl Serialize,
) -> io::Result<()> {
    write_frame(output, serde_json::to_vec(value)?).await
}

#[cfg(windows)]
async fn write_frame(output: &mut (impl AsyncWrite + Unpin), mut line: Vec<u8>) -> io::Result<()> {
    line.push(b'\n');
    output.write_all(&line).await?;
    output.flush().await
}

// Cell text is capped before JSON escapes it and adds the row and column structure.
#[cfg(windows)]
const MAX_REPLY_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[cfg(windows)]
#[derive(PartialEq, Eq)]
enum FrameSource {
    Pipe,
    Stdin,
    ToolReply,
}

#[cfg(windows)]
async fn read_frame(
    input: &mut (impl AsyncBufRead + Unpin),
    line: &mut Vec<u8>,
    source: FrameSource,
) -> io::Result<bool> {
    let max_frame_bytes = match source {
        FrameSource::ToolReply => MAX_REPLY_FRAME_BYTES,
        FrameSource::Pipe | FrameSource::Stdin => 1024 * 1024,
    };
    line.clear();
    let mut discarding = false;
    loop {
        let available = input.fill_buf().await?;
        if available.is_empty() {
            return if source != FrameSource::Stdin && !line.is_empty() {
                Err(invalid_message())
            } else {
                Ok(false)
            };
        }
        let newline = available.iter().position(|&byte| byte == b'\n');
        let len = newline.unwrap_or(available.len());
        if !discarding {
            if len > max_frame_bytes - line.len() {
                if source != FrameSource::Stdin {
                    return Err(invalid_message());
                }
                eprintln!(
                    "Database bridge: dropping stdin line larger than {max_frame_bytes} bytes"
                );
                line.clear();
                discarding = true;
            } else {
                line.extend_from_slice(&available[..len]);
            }
        }
        input.consume(len + usize::from(newline.is_some()));
        if newline.is_some() {
            if !discarding {
                return Ok(true);
            }
            discarding = false;
        }
    }
}

#[cfg(windows)]
fn invalid_message() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid database bridge message",
    )
}

#[cfg(windows)]
async fn connect(pipe: &str) -> io::Result<NamedPipeClient> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match ClientOptions::new().open(pipe) {
            Ok(client) => return Ok(client),
            Err(error)
                if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline =>
            {
                time::sleep_until((Instant::now() + Duration::from_millis(20)).min(deadline)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

pub struct BridgeServer {
    #[cfg(any(windows, test, feature = "testing"))]
    handler: ToolHandler,
    #[cfg(windows)]
    registry: Mutex<BridgeRegistry>,
}

#[cfg(windows)]
#[derive(Default)]
struct BridgeRegistry {
    closed: bool,
    sessions: HashMap<String, SessionPipe>,
}

#[cfg(windows)]
struct SessionPipe(JoinHandle<()>);

#[cfg(windows)]
impl Drop for SessionPipe {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl BridgeServer {
    pub fn new(handler: ToolHandler) -> Self {
        #[cfg(not(any(windows, test, feature = "testing")))]
        let _ = handler;
        Self {
            #[cfg(any(windows, test, feature = "testing"))]
            handler,
            #[cfg(windows)]
            registry: Mutex::default(),
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub async fn call_for_test(&self, call: ToolCall) -> Result<Value, String> {
        (self.handler)(call).await
    }

    /// Register in the app's Tokio runtime context.
    #[cfg(windows)]
    pub fn register(&self, session_id: &str) -> CoreResult<BridgeLaunch> {
        self.register_pipe(session_id, pipe_name(), (CONNECT_TIMEOUT, AUTH_TIMEOUT))
    }

    #[cfg(windows)]
    fn register_pipe(
        &self,
        session_id: &str,
        pipe: String,
        (connect_timeout, auth_timeout): (Duration, Duration),
    ) -> CoreResult<BridgeLaunch> {
        let mut registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        if registry.closed {
            return Err(
                io::Error::new(io::ErrorKind::BrokenPipe, "database bridge server closed").into(),
            );
        }
        let runtime = tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
        let listener = create_pipe(&pipe)?;
        let token = crate::ids::secret_token();
        let handler = self.handler.clone();
        let expected = token.clone();
        let id = session_id.to_owned();
        let task = runtime.spawn(async move {
            let _ = serve_pipe(
                listener,
                &id,
                expected,
                (connect_timeout, auth_timeout),
                &handler,
            )
            .await;
        });
        registry
            .sessions
            .insert(session_id.to_owned(), SessionPipe(task));
        Ok(BridgeLaunch { pipe, token })
    }

    #[cfg(not(windows))]
    pub fn register(&self, _session_id: &str) -> CoreResult<BridgeLaunch> {
        Err(unsupported().into())
    }

    pub fn unregister(&self, session_id: &str) {
        #[cfg(windows)]
        self.registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sessions
            .remove(session_id);
        #[cfg(not(windows))]
        let _ = session_id;
    }

    pub(crate) fn close_all(&self) {
        #[cfg(windows)]
        {
            let mut registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
            registry.closed = true;
            registry.sessions.clear();
        }
    }
}

#[cfg(not(windows))]
fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "database bridge requires Windows named pipes",
    )
}

#[cfg(windows)]
fn pipe_name() -> String {
    format!(r"\\.\pipe\agent-console-db-{}", crate::ids::secret_token())
}

#[cfg(windows)]
fn create_pipe(name: &str) -> io::Result<NamedPipeServer> {
    use std::{mem, ptr};
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, GENERIC_WRITE},
        Security::{
            AddAccessAllowedAce, GetLengthSid, InitializeAcl, InitializeSecurityDescriptor,
            SetSecurityDescriptorDacl, ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, SECURITY_ATTRIBUTES,
            SECURITY_DESCRIPTOR,
        },
    };

    with_user_sid(|sid| {
        // SAFETY: with_user_sid keeps the valid SID backing allocation alive for this call.
        let sid_len = unsafe { GetLengthSid(sid) } as usize;
        let len = mem::size_of::<ACL>() + mem::offset_of!(ACCESS_ALLOWED_ACE, SidStart) + sid_len;
        let mut storage = vec![0u32; len.div_ceil(mem::size_of::<u32>())];
        let acl = storage.as_mut_ptr().cast::<ACL>();
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let descriptor_ptr = ptr::from_mut(&mut descriptor).cast();
        // SAFETY: storage is DWORD-aligned and sized for the header and sole ACE.
        // The SID, initialized DACL, and descriptor all outlive CreateNamedPipeW.
        unsafe {
            if InitializeAcl(acl, len as u32, ACL_REVISION) == 0
                || AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_READ | GENERIC_WRITE, sid) == 0
                || InitializeSecurityDescriptor(descriptor_ptr, 1) == 0
                || SetSecurityDescriptorDacl(descriptor_ptr, 1, acl, 0) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut attributes = SECURITY_ATTRIBUTES {
                nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor_ptr,
                bInheritHandle: 0,
            };
            ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .max_instances(1)
                .create_with_security_attributes_raw(name, ptr::from_mut(&mut attributes).cast())
        }
    })
}

#[cfg(windows)]
fn with_user_sid<T>(
    use_sid: impl FnOnce(windows_sys::Win32::Security::PSID) -> io::Result<T>,
) -> io::Result<T> {
    use std::{
        mem,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::ERROR_INSUFFICIENT_BUFFER,
        Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    // SAFETY: OpenProcessToken writes a handle on success. OwnedHandle closes it once.
    let token = unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(token)
    };
    let mut len = 0;
    // SAFETY: a zero-length null buffer asks for the required size; len is writable.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            ptr::null_mut(),
            0,
            &mut len,
        )
    };
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
        return Err(error);
    }
    let mut buffer = vec![0usize; (len as usize).div_ceil(mem::size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<TOKEN_USER>();
    // SAFETY: the buffer has TOKEN_USER alignment and at least len writable bytes.
    // On success the TOKEN_USER and the SID it points to both live in that buffer.
    let sid = unsafe {
        if GetTokenInformation(token.as_raw_handle(), TokenUser, info.cast(), len, &mut len) == 0 {
            return Err(io::Error::last_os_error());
        }
        (*info).User.Sid
    };
    use_sid(sid)
}

#[cfg(windows)]
async fn serve_pipe(
    pipe: NamedPipeServer,
    session_id: &str,
    token: String,
    (connect_timeout, auth_timeout): (Duration, Duration),
    handler: &ToolHandler,
) -> io::Result<()> {
    let Ok(connected) = time::timeout(connect_timeout, pipe.connect()).await else {
        tracing::warn!("the database bridge did not connect in time; its pipe is closed");
        return Ok(());
    };
    connected?;
    serve_authenticated(pipe, session_id, &token, auth_timeout, handler).await
}

#[cfg(windows)]
async fn serve_authenticated(
    pipe: impl AsyncRead + AsyncWrite + Unpin,
    session_id: &str,
    token: &str,
    auth_timeout: Duration,
    handler: &ToolHandler,
) -> io::Result<()> {
    let mut pipe = BufReader::new(pipe);
    let mut line = Vec::new();
    let authenticated = matches!(
        time::timeout(
            auth_timeout,
            read_frame(&mut pipe, &mut line, FrameSource::Pipe)
        )
        .await,
        Ok(Ok(true))
    ) && serde_json::from_slice::<Authentication<'_>>(&line)
        .is_ok_and(|auth| token_matches(token, &auth.token));
    if !authenticated {
        tracing::warn!("database bridge authentication failed");
        return Ok(());
    }
    write_json(pipe.get_mut(), &json!({"auth":"ok"})).await?;
    while read_frame(&mut pipe, &mut line, FrameSource::Pipe).await? {
        let call: PipeCall = serde_json::from_slice(&line).map_err(|_| invalid_message())?;
        let call = handler(ToolCall {
            session_id: session_id.to_owned(),
            tool: call.tool,
            arguments: call.arguments,
            tool_use_id: call.tool_use_id,
        });
        let outcome = tokio::select! {
            outcome = call => outcome,
            ended = input_ended(&mut pipe) => return ended,
        };
        let reply = match outcome {
            Ok(value) => PipeReply::Ok(value),
            Err(message) => PipeReply::Error(message),
        };
        let mut frame = serde_json::to_vec(&reply)?;
        if frame.len() > MAX_REPLY_FRAME_BYTES {
            frame = br#"{"error":"the result is too large"}"#.to_vec();
        }
        write_frame(pipe.get_mut(), frame).await?;
    }
    Ok(())
}

#[cfg(windows)]
fn token_matches(expected: &str, provided: &str) -> bool {
    if expected.len() != provided.len() {
        return false;
    }
    let diff = expected
        .bytes()
        .zip(provided.bytes())
        .fold(0, |diff, (a, b)| std::hint::black_box(diff | (a ^ b)));
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-DB-4
    #[test]
    fn launch_quotes_exe_and_keeps_token_out_of_arguments() {
        let exe = Path::new(r#"C:\Program Files\Agent Console\ac.exe"#);
        let config = BridgeLaunch {
            pipe: r"\\.\pipe\test".into(),
            token: "secret".into(),
        };
        let (args, env) = launch(AgentKind::Claude, exe, &config);
        assert_eq!(
            args,
            [
                "--mcp-config",
                r#"{"mcpServers":{"agent_console_db":{"args":["--db-bridge"],"command":"C:\\Program Files\\Agent Console\\ac.exe"}}}"#,
            ]
        );
        let expected_env = [
            ("AC_DB_BRIDGE_PIPE".into(), config.pipe),
            ("AC_DB_BRIDGE_TOKEN".into(), config.token),
        ];
        assert_eq!(env, expected_env);
        let config = BridgeLaunch {
            pipe: expected_env[0].1.clone(),
            token: expected_env[1].1.clone(),
        };
        let (args, env) = launch(AgentKind::Codex, exe, &config);
        assert_eq!(
            args,
            [
                "-c",
                r#"mcp_servers.agent_console_db.command="C:\\Program Files\\Agent Console\\ac.exe""#,
                "-c",
                r#"mcp_servers.agent_console_db.args=["--db-bridge"]"#,
                "-c",
                r#"mcp_servers.agent_console_db.env_vars=["AC_DB_BRIDGE_PIPE","AC_DB_BRIDGE_TOKEN"]"#,
            ]
        );
        assert_eq!(env, expected_env);
        assert_eq!(
            launch(AgentKind::Codex, Path::new("C:\\a\"b.exe"), &config).0[1],
            r#"mcp_servers.agent_console_db.command="C:\\a\"b.exe""#
        );
        assert_eq!(launch(AgentKind::Blank, exe, &config), (vec![], vec![]));
    }

    #[cfg(windows)]
    mod windows {
        use super::*;
        use tokio::io::{duplex, BufReader};
        use tokio::time::{timeout, Duration};

        async fn incoming(read: &mut (impl AsyncBufRead + Unpin)) -> Value {
            let mut line = String::new();
            timeout(Duration::from_secs(5), read.read_line(&mut line))
                .await
                .unwrap()
                .unwrap();
            serde_json::from_str(&line).unwrap()
        }

        async fn send(out: &mut (impl AsyncWrite + Unpin), request: Value) {
            out.write_all(format!("{request}\n").as_bytes())
                .await
                .unwrap();
            out.flush().await.unwrap();
        }

        fn duplex_pipe(
            session_id: &str,
            token: &str,
            deadline: Duration,
            handler: ToolHandler,
        ) -> (tokio::io::DuplexStream, JoinHandle<io::Result<()>>) {
            let (client, server) = duplex(8192);
            let (session_id, token) = (session_id.to_owned(), token.to_owned());
            let task = tokio::spawn(async move {
                serve_authenticated(server, &session_id, &token, deadline, &handler).await
            });
            (client, task)
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_delivers_a_query_result_with_escaped_cell_text_at_the_byte_limit() {
            let text = "\u{1}".repeat(256 * 1024);
            let result = json!({
                "columns": [{"name": "value", "type_name": "text"}],
                "rows": [[text]], "truncated": false, "duration_ms": 1,
            });
            let (pipe, _app) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new({
                    let result = result.clone();
                    move |_| {
                        let result = result.clone();
                        Box::pin(async move { Ok(result) })
                    }
                }),
            );
            let (client, bridge) = duplex(8192);
            let (read, mut write) = tokio::io::split(client);
            let (input, output) = tokio::io::split(bridge);
            let task = tokio::spawn(serve_mcp(
                BufReader::new(input),
                output,
                std::future::ready(Ok(pipe)),
                "token",
            ));
            send(
                &mut write,
                json!({
                    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": "db_query", "arguments": {"sql": "SELECT 'value'"}}
                }),
            )
            .await;
            let mut read = BufReader::new(read);
            let mut line = String::new();
            let length = timeout(Duration::from_secs(5), read.read_line(&mut line))
                .await
                .unwrap()
                .unwrap();
            assert!(
                length > 0,
                "bridge closed before replying to a bounded query"
            );
            let reply = serde_json::from_str::<Value>(&line).unwrap();
            let content = reply["result"]["content"][0]["text"].as_str().unwrap();
            assert_eq!(serde_json::from_str::<Value>(content).unwrap(), result);
            write.shutdown().await.unwrap();
            task.await.unwrap().unwrap();
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_reports_an_oversized_reply_and_serves_the_next_tool_call() {
            let (pipe, app) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new(|call| {
                    Box::pin(async move {
                        Ok(if call.arguments["large"] == true {
                            json!("x".repeat(8 * 1024 * 1024))
                        } else {
                            json!({"rows": [["next"]]})
                        })
                    })
                }),
            );
            let (client, bridge) = duplex(8192);
            let (read, mut write) = tokio::io::split(client);
            let (input, output) = tokio::io::split(bridge);
            let task = tokio::spawn(serve_mcp(
                BufReader::new(input),
                output,
                std::future::ready(Ok(pipe)),
                "token",
            ));
            let mut read = BufReader::new(read);
            for (id, large) in [(1, true), (2, false)] {
                send(
                    &mut write,
                    json!({
                        "jsonrpc":"2.0", "id":id, "method":"tools/call",
                        "params":{"name":"db_query", "arguments":{"large":large}}
                    }),
                )
                .await;
                let mut line = String::new();
                let bytes = timeout(Duration::from_secs(5), read.read_line(&mut line))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(bytes > 0, "the bridge closed before answering call {id}");
                let reply: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(reply["id"], id);
                assert_eq!(reply["result"]["isError"], large);
                assert_eq!(
                    reply["result"]["content"][0]["text"],
                    if large {
                        "the result is too large"
                    } else {
                        r#"{"rows":[["next"]]}"#
                    }
                );
            }
            write.shutdown().await.unwrap();
            task.await.unwrap().unwrap();
            app.await.unwrap().unwrap();
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_skips_an_oversized_line_and_answers_the_next_ping() {
            let (pipe, _app) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new(|_| panic!("ping should not call the app")),
            );
            let (client, bridge) = duplex(8192);
            let (read, mut write) = tokio::io::split(client);
            let (input, output) = tokio::io::split(bridge);
            let task = tokio::spawn(serve_mcp(
                BufReader::new(input),
                output,
                std::future::ready(Ok(pipe)),
                "token",
            ));
            timeout(Duration::from_secs(5), async {
                let chunk = [b'x'; 8192];
                for _ in 0..128 {
                    write.write_all(&chunk).await.unwrap();
                }
                write.write_all(b"x").await.unwrap();
                write.write_all(b"\n").await.unwrap();
                send(&mut write, json!({"jsonrpc":"2.0","id":1,"method":"ping"})).await;
            })
            .await
            .unwrap();
            assert_eq!(
                incoming(&mut BufReader::new(read)).await,
                json!({"jsonrpc":"2.0","id":1,"result":{}})
            );
            write.shutdown().await.unwrap();
            task.await.unwrap().unwrap();
        }

        async fn require_auth_ack(close_pipe: bool) {
            let (pipe, app) = duplex(8192);
            let mut app = BufReader::new(app);
            let (client, bridge) = duplex(8192);
            let (read, mut write) = tokio::io::split(client);
            let (input, output) = tokio::io::split(bridge);
            let mut read = BufReader::new(read);
            let task = tokio::spawn(serve_mcp(
                BufReader::new(input),
                output,
                std::future::ready(Ok(pipe)),
                "token",
            ));
            for (id, method) in ["initialize", "ping", "tools/list"].into_iter().enumerate() {
                send(&mut write, json!({"jsonrpc":"2.0","id":id,"method":method})).await;
            }
            assert_eq!(incoming(&mut app).await, json!({"token":"token"}));
            if close_pipe {
                // Leave the pipe open briefly so queued requests are present before it closes.
                tokio::time::sleep(Duration::from_millis(100)).await;
                drop(app);
            }
            let mut reply = String::new();
            timeout(Duration::from_secs(6), read.read_line(&mut reply))
                .await
                .expect("the bridge must close stdout after authentication fails")
                .unwrap();
            assert!(reply.is_empty(), "MCP replied before auth ACK: {reply}");
            let error = timeout(Duration::from_secs(1), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap_err();
            assert_eq!(
                error.kind(),
                if close_pipe {
                    io::ErrorKind::BrokenPipe
                } else {
                    io::ErrorKind::TimedOut
                }
            );
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_times_out_without_auth_ack_and_sends_no_reply() {
            require_auth_ack(false).await;
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_sends_no_reply_when_the_pipe_closes_before_auth_ack() {
            require_auth_ack(true).await;
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_claude_and_codex_sequences() {
            let handler: ToolHandler = Arc::new(|call| {
                Box::pin(async move {
                    if call.tool == "db_query" {
                        Ok(json!({
                            "session": call.session_id,
                            "tool_use_id": call.tool_use_id,
                            "arguments": call.arguments,
                        }))
                    } else {
                        Err("app refused".into())
                    }
                })
            });
            for version in ["2025-11-25", "2025-06-18", "unknown"] {
                let (pipe, _server) =
                    duplex_pipe("s", "token", Duration::from_secs(5), handler.clone());
                let (client, bridge) = duplex(8192);
                let (read, mut write) = tokio::io::split(client);
                let (input, output) = tokio::io::split(bridge);
                let (mut read, mut id) = (BufReader::new(read), 0);
                let task = tokio::spawn(async move {
                    serve_mcp(
                        BufReader::new(input),
                        output,
                        std::future::ready(Ok(pipe)),
                        "token",
                    )
                    .await
                });
                if version == "2025-11-25" {
                    send(&mut write, json!({"jsonrpc":"2.0","id":"server-discover-probe-1","method":"server/discover"})).await;
                    let reply = incoming(&mut read).await;
                    assert_eq!(reply["id"], "server-discover-probe-1");
                    assert_eq!(reply["error"]["code"], -32601);
                }
                send(&mut write, json!({"jsonrpc":"2.0","id":id,"method":"initialize","params":{"protocolVersion":version}})).await;
                let reply = incoming(&mut read).await;
                let negotiated = if version == "unknown" {
                    "2025-06-18"
                } else {
                    version
                };
                assert_eq!(
                    reply,
                    json!({"jsonrpc":"2.0","id":id,"result":{
                        "protocolVersion": negotiated,
                        "capabilities":{"tools":{}},
                        "serverInfo":{"name":"agent-console-db","version":env!("CARGO_PKG_VERSION")}
                    }})
                );
                send(
                    &mut write,
                    json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                )
                .await;
                for notification_id in [json!("notification-1"), Value::Null] {
                    send(
                        &mut write,
                        json!({"jsonrpc":"2.0","id":notification_id,"method":"notifications/initialized"}),
                    )
                    .await;
                    assert_eq!(
                        incoming(&mut read).await,
                        json!({"jsonrpc":"2.0","id":notification_id,"error":{"code":-32601,"message":"Method not found"}})
                    );
                }
                id += 1;
                send(&mut write, json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":{"_meta":{"progressToken":3}}})).await;
                let reply = incoming(&mut read).await;
                assert_eq!(reply["id"], id);
                let tools = reply["result"]["tools"].as_array().unwrap();
                assert_eq!(tools.len(), 3);
                for (tool, (name, required)) in tools.iter().zip([
                    ("db_list_tables", json!([])),
                    ("db_describe_table", json!(["table"])),
                    ("db_query", json!(["sql"])),
                ]) {
                    assert_eq!(tool["name"], name);
                    assert_eq!(tool["annotations"]["readOnlyHint"], true);
                    assert_eq!(tool["inputSchema"]["required"], required);
                    for hint in ["read-only", "15 s", "500 rows", "256 KB"] {
                        assert!(tool["description"].as_str().unwrap().contains(hint));
                    }
                }
                assert_eq!(
                    tools[0]["inputSchema"]["properties"]["schema"]["type"],
                    "string"
                );
                id += 1;
                let mut params = json!({"name":"db_query","arguments":{"sql":"select 1"}});
                let tool_use_id = (version == "2025-11-25").then_some("toolu_1");
                if let Some(tool_use_id) = tool_use_id {
                    params["_meta"] = json!({"claudecode/toolUseId":tool_use_id});
                }
                send(
                    &mut write,
                    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":params}),
                )
                .await;
                let reply = incoming(&mut read).await;
                assert_eq!(reply["result"]["isError"], false);
                assert_eq!(reply["result"]["content"][0]["type"], "text");
                assert_eq!(
                    serde_json::from_str::<Value>(
                        reply["result"]["content"][0]["text"].as_str().unwrap()
                    )
                    .unwrap(),
                    json!({"session":"s","tool_use_id":tool_use_id,"arguments":{"sql":"select 1"}})
                );
                id += 1;
                send(&mut write, json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"db_list_tables"}})).await;
                let reply = incoming(&mut read).await;
                assert_eq!(
                    reply["result"],
                    json!({"content":[{"type":"text","text":"app refused"}],"isError":true})
                );
                id += 1;
                send(&mut write, json!({"jsonrpc":"2.0","id":id,"method":"ping"})).await;
                assert_eq!(
                    incoming(&mut read).await,
                    json!({"jsonrpc":"2.0","id":id,"result":{}})
                );
                id += 1;
                send(
                    &mut write,
                    json!({"jsonrpc":"2.0","id":id,"method":"other"}),
                )
                .await;
                assert_eq!(incoming(&mut read).await["error"]["code"], -32601);
                write.write_all(b"\xff\n").await.unwrap();
                let reply = incoming(&mut read).await;
                assert_eq!(reply["id"], Value::Null);
                assert_eq!(reply["error"]["code"], -32700);
                write.shutdown().await.unwrap();
                assert!(timeout(Duration::from_secs(5), task)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_ok());
            }
        }

        async fn authenticate_pipe(
            pipe: &mut BufReader<impl AsyncRead + AsyncWrite + Unpin>,
            token: &str,
        ) {
            send(pipe.get_mut(), json!({"token":token})).await;
            assert_eq!(incoming(pipe).await, json!({"auth":"ok"}));
        }

        async fn call_pipe(read: &mut BufReader<impl AsyncRead + AsyncWrite + Unpin>) -> Value {
            send(
                read.get_mut(),
                json!({"tool":"db_list_tables","arguments":{},"tool_use_id":null}),
            )
            .await;
            incoming(read).await
        }

        // S-DB-4
        #[tokio::test]
        async fn sessions_authenticate_and_unregister_revokes_open_clients() {
            let handler: ToolHandler =
                Arc::new(|call| Box::pin(async move { Ok(json!(call.session_id)) }));
            let server = BridgeServer::new(handler.clone());
            assert!(server.registry.lock().unwrap().sessions.is_empty());
            let a = server.register("a").unwrap();
            let b = server.register("b").unwrap();
            assert!(a.pipe != b.pipe, "sessions must use distinct pipes");
            assert!(a.token != b.token, "sessions must use distinct tokens");
            for (id, token) in [("a", &a.token), ("b", &b.token)] {
                let (client, _task) =
                    duplex_pipe(id, token, Duration::from_secs(5), handler.clone());
                let mut client = BufReader::new(client);
                authenticate_pipe(&mut client, token).await;
                assert_eq!(call_pipe(&mut client).await, json!({"ok":id}));
            }
            let open = |name: &str| ClientOptions::new().write(false).open(name);
            let mut first = BufReader::new(open(&a.pipe).unwrap());
            let _second = open(&b.pipe).unwrap();
            assert_eq!(first.get_ref().info().unwrap().max_instances, 1);
            assert!(open(&a.pipe).is_err());
            server.unregister("a");
            timeout(Duration::from_secs(2), expect_closed(&mut first))
                .await
                .unwrap();
            assert!(open(&a.pipe).is_err());
            assert!(server.registry.lock().unwrap().sessions.contains_key("b"));
        }

        async fn expect_closed(read: &mut (impl AsyncBufRead + Unpin)) {
            let mut line = Vec::new();
            let result = timeout(Duration::from_secs(5), read.read_until(b'\n', &mut line))
                .await
                .expect("pipe did not close");
            assert!(
                matches!(result, Ok(0)) || result.is_err(),
                "unexpected pipe reply"
            );
            assert!(line.is_empty(), "pipe sent bytes before closing");
        }

        // S-DB-4
        #[tokio::test]
        async fn wrong_token_closes_pipe_permanently() {
            let (client, task) = duplex_pipe(
                "s",
                &"a".repeat(64),
                Duration::from_secs(5),
                Arc::new(|_| panic!("unauthenticated call")),
            );
            let mut client = BufReader::new(client);
            send(client.get_mut(), json!({"token":"x".repeat(64)})).await;
            expect_closed(&mut client).await;
            task.await.unwrap().unwrap();
            assert!(client
                .get_mut()
                .write_all(b"another attempt\n")
                .await
                .is_err());
        }

        // S-DB-4
        #[tokio::test]
        async fn rejects_tool_call_before_authentication() {
            let (client, task) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new(|_| panic!("unauthenticated call")),
            );
            let mut client = BufReader::new(client);
            send(
                client.get_mut(),
                json!({
                    "token":"token", "tool":"db_list_tables", "arguments":{}, "tool_use_id":null
                }),
            )
            .await;
            expect_closed(&mut client).await;
            task.await.unwrap().unwrap();
        }

        // S-DB-4
        #[tokio::test]
        async fn authentication_requires_a_complete_line_before_the_deadline() {
            for partial in [false, true] {
                let (client, task) = duplex_pipe(
                    "s",
                    "token",
                    Duration::from_millis(75),
                    Arc::new(|_| panic!("unauthenticated call")),
                );
                let mut client = BufReader::new(client);
                if partial {
                    client
                        .get_mut()
                        .write_all(br#"{"token":"token"}"#)
                        .await
                        .unwrap();
                }
                timeout(Duration::from_secs(2), expect_closed(&mut client))
                    .await
                    .unwrap();
                task.await.unwrap().unwrap();
            }
        }

        // S-DB-4
        #[tokio::test]
        async fn rejects_oversized_authentication_and_request_lines() {
            for authenticated in [false, true] {
                let (client, task) = duplex_pipe(
                    "s",
                    "token",
                    Duration::from_secs(5),
                    Arc::new(|call| Box::pin(async move { Ok(json!(call.tool)) })),
                );
                let mut client = BufReader::new(client);
                if authenticated {
                    authenticate_pipe(&mut client, "token").await;
                    assert_eq!(call_pipe(&mut client).await, json!({"ok":"db_list_tables"}));
                }
                // Rejection need not wait for a newline or a writer to finish.
                let mut line = vec![b' '; 1024 * 1024 + 1];
                line[0] = b'{';
                let _ = timeout(Duration::from_secs(2), client.get_mut().write_all(&line))
                    .await
                    .unwrap();
                expect_closed(&mut client).await;
                assert_eq!(task.await.unwrap().is_err(), authenticated);
            }
        }

        // S-DB-4
        #[tokio::test]
        async fn replaced_pipe_closes_and_credentials_are_redacted() {
            let server = BridgeServer::new(Arc::new(|call| {
                Box::pin(async move { Ok(json!(call.session_id)) })
            }));
            let old = server.register("s").unwrap();
            let mut client =
                BufReader::new(ClientOptions::new().write(false).open(&old.pipe).unwrap());
            let replacement = server.register("s").unwrap();
            timeout(Duration::from_secs(2), expect_closed(&mut client))
                .await
                .unwrap();
            assert!(ClientOptions::new().write(false).open(&old.pipe).is_err());
            let debug = format!("{replacement:?}");
            assert!(!debug.contains(&replacement.pipe) && !debug.contains(&replacement.token));
            let suffix = replacement
                .pipe
                .strip_prefix(r"\\.\pipe\agent-console-db-")
                .unwrap();
            assert!(suffix.len() == 64 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }

        // S-DB-4
        #[tokio::test]
        async fn registration_refuses_an_existing_pipe_name() {
            let name = pipe_name();
            let _existing = ServerOptions::new().max_instances(1).create(&name).unwrap();
            let server = BridgeServer::new(Arc::new(|_| panic!("pipe name already in use")));
            assert!(server
                .register_pipe("s", name, (CONNECT_TIMEOUT, Duration::from_secs(5)))
                .is_err());
            assert!(server.registry.lock().unwrap().sessions.is_empty());
        }

        // S-DB-4
        #[tokio::test]
        async fn a_pipe_nobody_connects_to_closes_at_its_deadline() {
            let server = BridgeServer::new(Arc::new(|_| panic!("nobody connected")));
            let launch = server
                .register_pipe("s", pipe_name(), (Duration::from_millis(100), AUTH_TIMEOUT))
                .unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
            assert!(
                ClientOptions::new().open(&launch.pipe).is_err(),
                "the name and token must die when the bridge never connected"
            );
        }

        // S-DB-4
        #[tokio::test]
        async fn registration_after_close_all_does_not_create_a_pipe() {
            let server = BridgeServer::new(Arc::new(|_| panic!("bridge server is closed")));
            server.close_all();
            let name = pipe_name();
            assert!(
                server
                    .register_pipe("s", name.clone(), (CONNECT_TIMEOUT, Duration::from_secs(5)))
                    .is_err(),
                "registration must fail after close_all"
            );
            let _unused_pipe = ServerOptions::new()
                .first_pipe_instance(true)
                .create(&name)
                .expect("registration must not create a pipe after close_all");
        }

        // S-DB-4
        #[tokio::test]
        async fn pipe_dacl_allows_only_the_current_user_sid() {
            use std::{mem, os::windows::io::AsRawHandle, ptr};
            use windows_sys::Win32::{
                Foundation::ERROR_INSUFFICIENT_BUFFER,
                Security::{
                    EqualSid, GetAce, GetKernelObjectSecurity, GetSecurityDescriptorDacl,
                    ACCESS_ALLOWED_ACE, DACL_SECURITY_INFORMATION,
                },
            };
            let pipe = create_pipe(&pipe_name()).unwrap();
            let handle = pipe.as_raw_handle();
            // SAFETY: the live handle is used synchronously, and all output pointers are writable.
            // Descriptor storage is pointer-aligned, lives through the DACL/SID checks, and is
            // sized with the length returned by the first GetKernelObjectSecurity call.
            unsafe {
                let mut len = 0;
                assert_eq!(
                    GetKernelObjectSecurity(
                        handle,
                        DACL_SECURITY_INFORMATION,
                        ptr::null_mut(),
                        0,
                        &mut len
                    ),
                    0
                );
                assert_eq!(
                    io::Error::last_os_error().raw_os_error(),
                    Some(ERROR_INSUFFICIENT_BUFFER as i32)
                );
                let mut storage = vec![0usize; (len as usize).div_ceil(mem::size_of::<usize>())];
                let descriptor = storage.as_mut_ptr().cast();
                assert_ne!(
                    GetKernelObjectSecurity(
                        handle,
                        DACL_SECURITY_INFORMATION,
                        descriptor,
                        len,
                        &mut len
                    ),
                    0
                );
                let mut present = 0;
                let mut defaulted = 0;
                let mut acl = ptr::null_mut();
                assert_ne!(
                    GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted),
                    0
                );
                assert!(present != 0 && !acl.is_null());
                assert_eq!((*acl).AceCount, 1);
                let mut ace = ptr::null_mut();
                assert_ne!(GetAce(acl, 0, &mut ace), 0);
                let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                assert_eq!((*ace).Header.AceType, 0); // ACCESS_ALLOWED_ACE_TYPE
                assert_eq!((*ace).Mask, 0x0012_019f); // FILE_GENERIC_READ | FILE_GENERIC_WRITE
                with_user_sid(|sid| {
                    assert_ne!(EqualSid(ptr::addr_of_mut!((*ace).SidStart).cast(), sid), 0);
                    Ok(())
                })
                .unwrap();
            }
        }

        // S-DB-4
        #[tokio::test]
        async fn stdio_ends_when_pipe_closes_with_stdin_open() {
            let (pipe, server) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new(|_| Box::pin(async { Ok(json!(null)) })),
            );
            let (client, bridge) = duplex(8192);
            let (read, mut write) = tokio::io::split(client);
            let (input, output) = tokio::io::split(bridge);
            let task = tokio::spawn(async move {
                serve_mcp(
                    BufReader::new(input),
                    output,
                    std::future::ready(Ok(pipe)),
                    "token",
                )
                .await
            });
            send(&mut write, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"db_list_tables"}})).await;
            assert_eq!(
                incoming(&mut BufReader::new(read)).await["result"]["content"][0]["text"],
                "null"
            );
            server.abort();
            assert!(timeout(Duration::from_secs(5), task)
                .await
                .unwrap()
                .unwrap()
                .is_err());
            drop(write);
        }

        // S-DB-4
        #[tokio::test]
        async fn stdin_eof_ends_the_bridge_during_a_tool_call_with_a_queued_request() {
            let called = Arc::new(tokio::sync::Notify::new());
            let signal = called.clone();
            let (pipe, app) = duplex_pipe(
                "s",
                "token",
                Duration::from_secs(5),
                Arc::new(move |_| {
                    signal.notify_one();
                    Box::pin(std::future::pending())
                }),
            );
            let (input, mut client) = duplex(8192);
            let bridge = tokio::spawn(serve_mcp(
                BufReader::new(input),
                tokio::io::sink(),
                std::future::ready(Ok(pipe)),
                "token",
            ));
            send(
                &mut client,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"db_query"}}),
            )
            .await;
            timeout(Duration::from_secs(2), called.notified())
                .await
                .unwrap();
            send(&mut client, json!({"jsonrpc":"2.0","id":2,"method":"ping"})).await;
            client.shutdown().await.unwrap();
            timeout(Duration::from_secs(1), bridge)
                .await
                .expect("stdin EOF must end the bridge even with a queued request")
                .unwrap()
                .unwrap();
            timeout(Duration::from_secs(2), app)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
    }
}
