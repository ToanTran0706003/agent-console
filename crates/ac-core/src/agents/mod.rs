use crate::error::ErrorCode;
pub mod b64;
pub mod cap;
pub mod claude;
pub mod codex;
pub mod event;
#[cfg(any(test, feature = "testing"))]
pub mod fixtures;
pub mod process;

use crate::model::{AgentCommand, AgentKind, AgentModel, PermissionMode};
use crate::{CoreError, Result};
use event::{AgentEvent, AskQuestion, PermissionDecision};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

pub type InboundFn = Arc<dyn Fn(Inbound) + Send + Sync>;

/// What the text of a `CoreError::Process` starts with when the adapter is sure that nothing of a message reached the
/// agent (the input pipe was closed, or the writer never took the line): [`is_unsent`].
pub const UNSENT: &str = "agent input is closed";

/// Whether `error`, returned by `AgentHandle::send_gated` after its gate had agreed, says that no byte of the message
/// reached the agent. Any other error may follow a partial delivery.
pub fn is_unsent(error: &CoreError) -> bool {
    matches!(error, CoreError::Process(text) if text.starts_with(UNSENT))
        || matches!(error, CoreError::Coded { code: crate::error::ErrorCode::HostReplaced, detail } if detail == UNSENT)
}

pub trait AgentHandle: Send {
    fn send(&mut self, text: &str, attachments: &[String]) -> Result<()>;
    fn steer(&mut self, text: &str, attachments: &[String]) -> Result<()>;
    /// Ask permission immediately before the first task write, after fallible preparation. An `Err` after the gate agreed
    /// means the message may have reached the agent, unless [`is_unsent`] says it did not.
    fn send_gated(
        &mut self,
        text: &str,
        attachments: &[String],
        steer: bool,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        gate()?;
        if steer {
            self.steer(text, attachments)
        } else {
            self.send(text, attachments)
        }
    }
    /// A direct user send may outlive the IPC call. Synchronous handles already confirmed on return.
    fn submit_direct(
        &mut self,
        text: &str,
        attachments: &[String],
        steer: bool,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<Option<process::Pending>> {
        self.send_gated(text, attachments, steer, gate)?;
        Ok(None)
    }
    fn interrupt(&mut self) -> Result<()>;
    fn answer_permission(&mut self, request_id: &str, decision: &PermissionDecision) -> Result<()>;
    /// Answers a question the agent asked (`Inbound::QuestionAsk`): per question the labels picked or the text typed,
    /// `None` to refuse (S-CH-11).
    fn answer_question(&mut self, request_id: &str, answers: Option<&[Vec<String>]>) -> Result<()>;
    /// Puts the agent in that permission mode (S-PM-1) and says whether it is done or still to be confirmed.
    fn set_permission_mode(&mut self, mode: PermissionMode) -> Result<ModeChange>;
    /// S-MD-1: changes the model and effort; Claude confirms each control reply.
    fn set_model_settings(
        &mut self,
        _model: Option<String>,
        _effort: Option<String>,
    ) -> Result<ModeChange> {
        Err(CoreError::coded(
            ErrorCode::ModelControlsUnavailable,
            "Model controls are unavailable",
        ))
    }
    /// S-MD-1: Fast on or off; Claude confirms it, Codex sends it with the next turn.
    fn set_fast(&mut self, _fast: bool) -> Result<ModeChange> {
        Err(CoreError::coded(
            ErrorCode::ModelControlsUnavailable,
            "Model controls are unavailable",
        ))
    }
    /// S-MD-1: once the agent is initialized, applies the saved effort (`effort`, the session's) and Fast it started
    /// with, before the first message.
    fn restore_settings(&mut self, _effort: Option<&str>) -> Result<()> {
        Ok(())
    }
    /// S-CX-1: refreshed after a Claude result, supplied as notifications by Codex.
    fn request_context(&mut self) -> Result<()> {
        Ok(())
    }
    /// S-CX-2: compact using the agent's own protocol.
    fn compact(&mut self) -> Result<()> {
        Err(CoreError::coded(
            ErrorCode::CompactionUnavailable,
            "Compaction is unavailable",
        ))
    }
    /// S-VM-4: what the agent's whole process tree uses now. `None` when the adapter has no process in a job.
    fn usage(&self) -> Option<crate::proc::JobUsage> {
        None
    }
    /// What ends the agent's process tree without this handle's lock (S-RS-6): `None` when the adapter has no process.
    fn killer(&self) -> Option<process::ProcessKiller> {
        None
    }
    fn shutdown(&mut self);
    /// A switch may proceed only when the adapter can prove the process tree was stopped.
    fn shutdown_verified(&mut self) -> bool {
        false
    }
}

/// What `AgentHandle::set_permission_mode` achieved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeChange {
    /// The adapter applies it itself (Codex: from the next turn): the new mode is the session's now.
    Applied,
    /// The agent was asked and will report the mode it took with `Inbound::Mode`; the session keeps its mode until then.
    Asked,
}

pub struct SpawnOptions {
    pub session_id: String,
    pub cwd: PathBuf,
    pub resume_ref: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// S-MD-1: Fast as the session last set it; `None` follows the CLI.
    pub fast: Option<bool>,
    pub program: Option<PathBuf>,
    /// The whole environment the agent gets on top of Termplex's own: `accounts::agent_env` (S-AC-2), the launch
    /// settings with the account's login folder last.
    pub env: Vec<(String, String)>,
    /// Names removed from the agent's environment after it is built: `accounts::agent_env_remove` (S-AC-17).
    pub env_remove: Vec<String>,
    /// What the agent starts in (S-PM-1): the one the session had when it slept.
    pub permission_mode: PermissionMode,
}

/// The effort an Ultracode session saves: Claude's xhigh plus `ultracode` (S-MD-1).
pub const ULTRACODE: &str = "ultracode";

/// S-MD-1: a model's effort levels weakest first, whatever order the agent lists them in; a level without a known rank
/// keeps its place after the known ones.
pub(crate) fn sort_efforts(levels: &mut [String]) {
    const RANK: [&str; 9] = [
        "none", "off", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
    ];
    levels.sort_by_key(|level| RANK.iter().position(|r| r == level).unwrap_or(RANK.len()));
}

pub fn spawn_agent(
    kind: AgentKind,
    opts: SpawnOptions,
    on_inbound: InboundFn,
) -> Result<Box<dyn AgentHandle>> {
    match kind {
        AgentKind::Claude => Ok(Box::new(claude::ClaudeHandle::spawn(opts, on_inbound)?)),
        AgentKind::Codex => Ok(Box::new(codex::CodexHandle::spawn(opts, on_inbound)?)),
        AgentKind::Blank => Err(CoreError::coded(
            ErrorCode::BlankSessionHasNoAgent,
            "blank sessions have no agent",
        )),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    Event(AgentEvent),
    PermissionAsk {
        request_id: String,
        tool: String,
        input: Value,
        choices: Vec<PermissionDecision>,
    },
    /// The slash commands the agent offers (S-CH-10); an adapter whose agent has none never sends it.
    Commands(Vec<AgentCommand>),
    /// The agent stopped to ask the user something (S-CH-11); answered with `AgentHandle::answer_question`.
    QuestionAsk {
        request_id: String,
        questions: Vec<AskQuestion>,
    },
    /// The permission mode the agent says it is in (S-PM-1): the answer to our request, or a change of its own
    /// (it leaves plan mode when the plan is approved). Modes the app has no name for are not reported.
    Mode(PermissionMode),
    Models(Vec<AgentModel>),
    ModelChanged(Option<String>),
    EffortChanged(Option<String>),
    /// Claude confirmed a Fast change (S-MD-1).
    FastChanged(bool),
    /// S-CH-20: the turn failed. Sent right before that turn's `TurnCompleted`, so the queue is held before the turn's
    /// end would send it. Not for a usage limit (that is `LimitReached`) and not for an interrupted turn.
    TurnFailed,
}

/// S-CH-20: puts `Inbound::TurnFailed` right before the turn's `TurnCompleted`, so the queue is held before that end
/// would send it.
fn turn_failed(inbound: &mut Vec<Inbound>) {
    let end = inbound
        .iter()
        .position(|i| matches!(i, Inbound::Event(event::AgentEvent::TurnCompleted { .. })))
        .unwrap_or(inbound.len());
    inbound.insert(end, Inbound::TurnFailed);
}

#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    Image {
        path: PathBuf,
        media_type: &'static str,
    },
    File {
        path: PathBuf,
    },
}

impl Attachment {
    pub fn from_path(p: &str) -> Result<Attachment> {
        let path = PathBuf::from(p);
        if !path.is_file() {
            return Err(CoreError::coded(
                ErrorCode::AttachmentNotFile,
                format!("attachment is not a file: {p}"),
            ));
        }
        let path = std::path::absolute(path)?;
        // S-IMG-1: the content decides, not the name.
        let mut head = [0u8; 64];
        let read = std::io::Read::read(&mut std::fs::File::open(&path)?, &mut head)?;
        let Some(media_type) = crate::chat_image::chat_mime(&head[..read]) else {
            return Ok(Attachment::File { path });
        };
        if path.metadata()?.len() > 5 * 1024 * 1024 {
            return Err(CoreError::coded(
                ErrorCode::ImageTooLarge,
                format!(
                    "Image is larger than 5 MB: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
            ));
        }
        Ok(Attachment::Image { path, media_type })
    }

    pub(crate) fn image_media_type(path: &std::path::Path) -> Option<&'static str> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "png" => Some("image/png"),
            "jpg" | "jpeg" => Some("image/jpeg"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            _ => None,
        }
    }
}

pub fn ts_to_rfc3339(unix_secs: i64) -> String {
    chrono::DateTime::from_timestamp(unix_secs, 0)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

fn preview(content: &Value) -> String {
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<String>(),
        _ => String::new(),
    };
    text.chars().take(400).collect()
}

#[cfg(test)]
mod tests {
    use super::Attachment;

    // S-IMG-1
    #[test]
    fn attachment_classified_by_content() {
        let dir = crate::testing::temp_dir();
        let png =
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";
        let fake = dir.path().join("notes.png");
        std::fs::write(&fake, "just text").unwrap();
        let real = dir.path().join("shot.dat");
        std::fs::write(&real, png).unwrap();
        assert!(matches!(
            Attachment::from_path(fake.to_str().unwrap()).unwrap(),
            Attachment::File { .. }
        ));
        assert!(matches!(
            Attachment::from_path(real.to_str().unwrap()).unwrap(),
            Attachment::Image {
                media_type: "image/png",
                ..
            }
        ));
    }
}
