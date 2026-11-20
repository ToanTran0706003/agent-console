use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::admit::QueueReason;
use crate::model::AgentKind;
use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MeetingState {
    Ready,
    Running,
    AwaitingUser,
    Paused,
    Stopped,
    WritingMinutes,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingPeer {
    pub agent: AgentKind,
    pub role: String,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreateMeetingInput {
    pub project_id: String,
    pub repo_id: Option<String>,
    pub problem: String,
    pub peers: Vec<MeetingPeer>,
    pub attachments: Vec<String>,
    pub round_limit: Option<u32>,
    #[ts(type = "number | null")]
    pub token_budget: Option<u64>,
}

impl CreateMeetingInput {
    pub fn effective_round_limit(&self) -> u32 {
        self.round_limit.unwrap_or(3)
    }

    pub fn validate(&self) -> Result<()> {
        validate_definition(&self.problem, &self.peers, self.effective_round_limit())
    }
}

pub(crate) fn validate_definition(
    problem: &str,
    peers: &[MeetingPeer],
    round_limit: u32,
) -> Result<()> {
    if problem.len() > 64 * 1024 || problem.trim().is_empty() {
        return Err(CoreError::Invalid("notice.aim_invalid_problem".into()));
    }
    if peers.len() != 2
        || !peers.iter().any(|peer| peer.agent == AgentKind::Claude)
        || !peers.iter().any(|peer| peer.agent == AgentKind::Codex)
        || peers.iter().any(|peer| peer.role.len() > 4 * 1024)
    {
        return Err(CoreError::Invalid("notice.aim_invalid_peers".into()));
    }
    if !(1..=10).contains(&round_limit) {
        return Err(CoreError::Invalid("notice.aim_invalid_round_limit".into()));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Meeting {
    pub id: String,
    pub project_id: Option<String>,
    pub repo_path: String,
    pub head_commit: Option<String>,
    pub problem: String,
    pub peers: Vec<MeetingPeer>,
    pub state: MeetingState,
    pub round: u32,
    pub round_limit: u32,
    pub extra_round_queued: bool,
    #[ts(type = "number")]
    pub rev: u64,
    #[ts(type = "number")]
    pub token_budget: u64,
    #[ts(type = "number | null")]
    pub tokens_used: Option<u64>,
    pub peer_usage: Vec<MeetingPeerUsage>,
    pub warned_80: bool,
    pub pause_reason: Option<String>,
    pub minutes: Option<MeetingMinutes>,
    pub handoff_session_id: Option<String>,
    pub attachments: Vec<MeetingAttachment>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingPeerUsage {
    pub agent: AgentKind,
    #[ts(type = "number | null")]
    pub tokens: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AttachmentKind {
    Text,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingAttachment {
    pub id: String,
    pub name: String,
    pub kind: AttachmentKind,
    #[ts(type = "number")]
    pub bytes: u64,
    pub delivered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingDenial {
    pub tool: String,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TurnKind {
    Analysis,
    Critique,
    Minutes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TurnStatus {
    Queued,
    Running,
    Complete,
    Interrupted,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingTurn {
    pub id: String,
    pub meeting_id: String,
    #[ts(type = "number")]
    pub seq: u64,
    pub agent: AgentKind,
    pub role: String,
    pub model: Option<String>,
    pub round: u32,
    pub kind: TurnKind,
    pub status: TurnStatus,
    pub wait: Option<QueueReason>,
    pub attempt: u32,
    pub text: String,
    #[ts(type = "number | null")]
    pub tokens: Option<u64>,
    pub denials: Vec<MeetingDenial>,
    pub error: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "target", rename_all = "snake_case")]
#[ts(export)]
pub enum MeetingTarget {
    All,
    Peer { agent: AgentKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageState {
    Queued,
    Delivered,
    Unanswered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingMessage {
    pub id: String,
    pub meeting_id: String,
    #[ts(type = "number")]
    pub seq: u64,
    pub target: MeetingTarget,
    pub text: String,
    pub attachments: Vec<MeetingAttachment>,
    pub state: MessageState,
    pub delivered_round: Option<u32>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MinutesStatus {
    Draft,
    Final,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingMinutes {
    pub turn_id: String,
    pub author: AgentKind,
    pub status: MinutesStatus,
    pub source_round: u32,
    pub incomplete_discussion: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MeetingPage {
    pub turns: Vec<MeetingTurn>,
    pub messages: Vec<MeetingMessage>,
    #[ts(type = "number | null")]
    pub next_before_seq: Option<u64>,
}
