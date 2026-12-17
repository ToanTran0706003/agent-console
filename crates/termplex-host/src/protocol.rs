use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;

pub const PROTOCOL: u32 = 1;
const MAX_HEADER: usize = 65_536;
const MAX_BODY: usize = 65_536;

pub type HostResult<T> = Result<T, HostError>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostError {
    pub code: ErrorKind,
    pub message: String,
    pub written: Option<u32>,
}

impl HostError {
    pub(crate) fn new(code: ErrorKind, message: &str) -> Self {
        Self {
            code,
            message: message.into(),
            written: None,
        }
    }

    pub(crate) fn io(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            Self::new(ErrorKind::BadFrame, "truncated frame")
        } else {
            Self::new(ErrorKind::Io, "host I/O failed")
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for HostError {}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    BadFrame,
    Unauthenticated,
    Replaced,
    UnsupportedProtocol,
    Missing,
    Conflict,
    UnseenOutput,
    Invalid,
    Io,
    Uncertain,
    StillRunning,
}

pub struct Frame {
    pub header: Header,
    pub body: Vec<u8>,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("id", &self.header.id)
            .field("body_len", &self.body.len())
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub id: u64,
    pub terminal: Option<String>,
    pub epoch: Option<u64>,
    pub message: Message,
}

#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub env_remove: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub end_mode: EndMode,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Guard {
    None,
    NoPrompt,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SignalKind {
    Interrupt,
    End,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EndMode {
    ShellExit,
    CloseInput,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalState {
    Running,
    Ending,
    Exited,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExitReason {
    Natural,
    Ended,
    HostLost,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitInfo {
    pub code: Option<i32>,
    pub reason: ExitReason,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub terminal: String,
    pub pid: u32,
    pub creation_time: u64,
    pub state: TerminalState,
    pub cols: u16,
    pub rows: u16,
    pub seq: u64,
    pub unjobbed: bool,
    pub history_error: bool,
    pub live_descendants: bool,
    pub exit: Option<ExitInfo>,
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Message {
    Hello {
        token: String,
        protocol: u32,
        claim: Option<u64>,
    },
    HelloOk {
        protocol: u32,
        epoch: u64,
    },
    List,
    Listed {
        terminals: Vec<TerminalInfo>,
    },
    CreateOrAttach {
        spec: Option<Spec>,
        attach_only: bool,
    },
    Attached {
        info: TerminalInfo,
        created: bool,
    },
    Subscribe {
        from_seq: u64,
    },
    Subscribed {
        subscription: u64,
    },
    Ack {
        subscription: u64,
        seq: u64,
    },
    Unsubscribe {
        subscription: u64,
    },
    Ok,
    Write {
        guard: Guard,
        expect_seq: Option<u64>,
    },
    Written {
        bytes: u32,
    },
    Resize {
        cols: u16,
        rows: u16,
    },
    Signal {
        kind: SignalKind,
    },
    Forget,
    Output {
        subscription: u64,
        seq: u64,
    },
    SnapshotBegin {
        subscription: u64,
        from_seq: u64,
        to_seq: u64,
        bytes: u32,
    },
    SnapshotChunk {
        subscription: u64,
        seq: u64,
    },
    SnapshotEnd {
        subscription: u64,
        to_seq: u64,
    },
    Exit {
        subscription: u64,
        exit: ExitInfo,
    },
    DataGap {
        subscription: u64,
        from_seq: u64,
        to_seq: u64,
    },
    Replaced {
        epoch: u64,
    },
    Refused {
        reason: ErrorKind,
    },
    Failure {
        error: HostError,
    },
}

pub fn read_frame<R: Read>(reader: &mut R) -> HostResult<Option<Frame>> {
    let mut prefix = [0; 8];
    match reader.read_exact(&mut prefix[..1]) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(HostError::io(error)),
    }
    reader.read_exact(&mut prefix[1..]).map_err(HostError::io)?;
    let (header_len, body_len) = decode_lengths(prefix)?;
    let mut header = vec![0; header_len];
    let mut body = vec![0; body_len];
    reader.read_exact(&mut header).map_err(HostError::io)?;
    reader.read_exact(&mut body).map_err(HostError::io)?;
    decode(&header, body).map(Some)
}

pub fn write_frame<W: Write>(writer: &mut W, frame: &Frame) -> HostResult<()> {
    let (prefix, header) = encode(frame)?;
    writer.write_all(&prefix).map_err(HostError::io)?;
    writer.write_all(&header).map_err(HostError::io)?;
    writer.write_all(&frame.body).map_err(HostError::io)
}

pub(crate) fn decode_lengths(prefix: [u8; 8]) -> HostResult<(usize, usize)> {
    let header = u32::from_le_bytes(prefix[..4].try_into().unwrap()) as usize;
    let body = u32::from_le_bytes(prefix[4..].try_into().unwrap()) as usize;
    if !(1..=MAX_HEADER).contains(&header) || body > MAX_BODY {
        return Err(HostError::new(
            ErrorKind::BadFrame,
            "frame length out of bounds",
        ));
    }
    Ok((header, body))
}

pub(crate) fn decode(header: &[u8], body: Vec<u8>) -> HostResult<Frame> {
    let header = serde_json::from_slice(header)
        .map_err(|_| HostError::new(ErrorKind::BadFrame, "invalid frame header"))?;
    validate(&header, body.len())?;
    Ok(Frame { header, body })
}

pub(crate) fn encode(frame: &Frame) -> HostResult<([u8; 8], Vec<u8>)> {
    validate(&frame.header, frame.body.len())?;
    let header = serde_json::to_vec(&frame.header)
        .map_err(|_| HostError::new(ErrorKind::BadFrame, "invalid frame header"))?;
    if !(1..=MAX_HEADER).contains(&header.len()) || frame.body.len() > MAX_BODY {
        return Err(HostError::new(
            ErrorKind::BadFrame,
            "frame length out of bounds",
        ));
    }
    let mut prefix = [0; 8];
    prefix[..4].copy_from_slice(&(header.len() as u32).to_le_bytes());
    prefix[4..].copy_from_slice(&(frame.body.len() as u32).to_le_bytes());
    Ok((prefix, header))
}

fn validate(header: &Header, body_len: usize) -> HostResult<()> {
    use Message::*;

    match &header.message {
        SnapshotChunk { .. } if body_len == 0 => {
            return Err(HostError::new(ErrorKind::BadFrame, "empty snapshot chunk"));
        }
        Write { .. } | Output { .. } | SnapshotChunk { .. } => {}
        _ if body_len != 0 => {
            return Err(HostError::new(ErrorKind::BadFrame, "unexpected frame body"));
        }
        _ => {}
    }

    if matches!(
        header.message,
        Output { .. }
            | SnapshotBegin { .. }
            | SnapshotChunk { .. }
            | SnapshotEnd { .. }
            | Exit { .. }
            | DataGap { .. }
            | Replaced { .. }
    ) && header.id != 0
    {
        return Err(HostError::new(ErrorKind::BadFrame, "invalid event id"));
    }

    let terminal = header.terminal.as_deref();
    let valid = match header.message {
        Hello { .. } | HelloOk { .. } | List | Listed { .. } | Replaced { .. } => true,
        Ok | Failure { .. } | Refused { .. } => terminal.is_none_or(is_terminal_id),
        _ => terminal.is_some_and(is_terminal_id),
    };
    if !valid {
        return Err(HostError::new(ErrorKind::BadFrame, "invalid terminal id"));
    }
    std::result::Result::Ok(())
}

pub(crate) fn is_terminal_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, ch)| match index {
            8 | 13 | 18 | 23 => ch == b'-',
            _ => ch.is_ascii_hexdigit(),
        })
}
