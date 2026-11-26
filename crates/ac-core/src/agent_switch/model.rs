//! The types of a switch of agent in a session (S-SW-*, ARCHITECTURE §17.3). Times are RFC 3339 strings.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{AgentKind, PermissionMode, Session};

/// The agent and account a session should go on with (S-SW-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SwitchTarget {
    pub agent: AgentKind,
    /// `None`: the account stored for that agent's parked conversation, else the provider's selected one.
    pub account_id: Option<String>,
}

/// The headings of a brief, in the user's language (S-SW-7); the UI sends them, the core never translates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HandoffLabels {
    pub original_request: String,
    /// "Đã làm ({agent})"
    pub done_by: String,
    pub changes: String,
    pub next_step: String,
    /// "Trong lúc đó {agent} đã làm"
    pub since_other: String,
    /// "Đã chạy {n} lệnh, sửa {m} file"
    pub ran: String,
    /// The worktree's uncommitted counts (S-SW-6 "Thay đổi"): "{staged}", "{changed}" and "{untracked}" (M15-T04).
    pub uncommitted: String,
}

/// Why a switch cannot happen now (S-SW-4, ARCHITECTURE §17.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SwitchBlock {
    Working,
    AskOpen,
    Starting,
    TerminalSession,
    TeamMember,
    SameConversation,
    NotInstalled,
    NotSignedIn,
}

/// What a switch would do, with no side effect (S-SW-4, S-SW-6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HandoffPreview {
    pub target: SwitchTarget,
    pub account_label: Option<String>,
    /// The target agent resumes its own parked conversation.
    pub resume: bool,
    pub brief: String,
    pub est_tokens: u32,
    pub truncated: bool,
    pub mode_from: PermissionMode,
    pub mode_to: PermissionMode,
    pub mode_changed: bool,
    pub blocked: Option<SwitchBlock>,
    pub old_agent_limited: bool,
}

/// The switch the user confirmed (S-SW-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SwitchAgentInput {
    pub target: SwitchTarget,
    /// The brief as confirmed; "" sends nothing; at most 64 KiB.
    pub brief: String,
    pub remind_on_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SwitchResult {
    Switched {
        session: Session,
        handoff_id: Option<String>,
    },
    ResumeFailed {
        session: Session,
    },
    Refused {
        block: SwitchBlock,
    },
}

/// At most once (S-SW-8, the M13-T10 rule of ARCHITECTURE §15.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DeliveryState {
    Pending,
    HandedOff,
    Delivered,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Handoff {
    pub id: String,
    pub session_id: String,
    pub from_agent: AgentKind,
    pub to_agent: AgentKind,
    pub account_changed: bool,
    pub resumed: bool,
    pub text: String,
    pub est_tokens: u32,
    pub state: DeliveryState,
    pub created_at: String,
    pub sent_at: Option<String>,
}

/// The limit that stopped the session's current agent (S-SW-11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LimitHit {
    pub agent: AgentKind,
    pub window: Option<String>,
    /// Only when the CLI names a model (PROTOCOLS "Usage limits").
    pub model: Option<String>,
    pub resets_at: Option<String>,
    pub observed_at: String,
}

/// 90 % or more of a window is used (S-SW-13); in memory only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NearLimit {
    pub window: String,
    pub used_percent: f64,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScheduledState {
    Pending,
    HandedOff,
    Delivered,
    Uncertain,
    Cancelled,
}

/// A message to send again at a limit's reset time (S-SW-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScheduledSend {
    pub id: String,
    pub session_id: String,
    pub agent: AgentKind,
    pub due_at: String,
    pub state: ScheduledState,
    /// The first 200 characters of the message.
    pub preview: String,
}

/// `Session.switch`: empty for a session that never switched and has no limit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SwitchState {
    /// The session went on with another agent or account at least once (it has a parked conversation).
    pub switched: bool,
    pub limit: Option<LimitHit>,
    pub near_limit: Option<NearLimit>,
    /// The session's pending scheduled send.
    pub scheduled: Option<ScheduledSend>,
    /// The S-SW-15 offer to go back to this agent.
    pub switch_back: Option<AgentKind>,
}

/// One action of the limit notice (S-SW-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum LimitAction {
    SwitchAccount { account_id: String, label: String },
    SwitchModel { model: String, display: String },
    SwitchAgent { agent: AgentKind },
    Wait { at: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LimitNotice {
    pub hit: LimitHit,
    /// In the order of S-SW-12.
    pub actions: Vec<LimitAction>,
}
