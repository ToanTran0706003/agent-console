use std::path::PathBuf;

use serde_json::Value;

pub const CLAUDE_EDIT: &str = "claude-edit.jsonl";
/// S-SW-11: the SYNTHETIC usage-limit captures of M15-T01 (`fixtures/protocol/limits/README.md`).
pub const CLAUDE_LIMIT_REJECTED: &str = "limits/claude-limit-rejected.jsonl";
pub const CLAUDE_LIMIT_MODEL: &str = "limits/claude-limit-model.jsonl";
pub const CODEX_LIMIT_REACHED: &str = "limits/codex-limit-reached.jsonl";
pub const CODEX_LIMIT_MODEL: &str = "limits/codex-limit-model.jsonl";

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/protocol")
        .join(name)
}

fn rows(name: &str, direction: &str) -> Vec<Value> {
    std::fs::read_to_string(fixture_path(name))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["_dir"] == direction)
        .map(|row| row["msg"].clone())
        .collect()
}

pub fn cli_to_host(name: &str) -> Vec<String> {
    rows(name, "cli->host")
        .iter()
        .map(Value::to_string)
        .collect()
}

pub fn host_to_cli(name: &str) -> Vec<Value> {
    rows(name, "host->cli")
}

pub fn kind_name(inbound: &super::Inbound) -> &'static str {
    use super::{event::AgentEvent, Inbound};
    match inbound {
        Inbound::PermissionAsk { .. } => "permission_ask",
        Inbound::Commands(_) => "commands",
        Inbound::QuestionAsk { .. } => "question_ask",
        Inbound::Mode(_) => "mode",
        Inbound::Models(_) => "models",
        Inbound::ModelChanged(_) => "model_changed",
        Inbound::EffortChanged(_) => "effort_changed",
        Inbound::FastChanged(_) => "fast_changed",
        Inbound::TurnFailed => "turn_failed",
        Inbound::Event(event) => match event {
            AgentEvent::SessionStarted { .. } => "session_started",
            AgentEvent::UserMessage { .. } => "user_message",
            AgentEvent::AssistantText { .. } => "assistant_text",
            AgentEvent::AssistantDelta { .. } => "assistant_delta",
            AgentEvent::Thinking { .. } => "thinking",
            AgentEvent::ToolStarted { .. } => "tool_started",
            AgentEvent::ToolFinished { .. } => "tool_finished",
            AgentEvent::TaskStarted { .. } => "task_started",
            AgentEvent::TaskProgress { .. } => "task_progress",
            AgentEvent::TaskStep { .. } => "task_step",
            AgentEvent::TaskFinished { .. } => "task_finished",
            AgentEvent::FileChanged { .. } => "file_changed",
            AgentEvent::PermissionRequested { .. } => "permission_requested",
            AgentEvent::PermissionResolved { .. } => "permission_resolved",
            AgentEvent::QuestionAsked { .. } => "question_asked",
            AgentEvent::QuestionResolved { .. } => "question_resolved",
            AgentEvent::TurnCompleted { .. } => "turn_completed",
            AgentEvent::ContextUsage { .. } => "context_usage",
            AgentEvent::RateLimit { .. } => "rate_limit",
            AgentEvent::LimitReached { .. } => "limit_reached",
            AgentEvent::AgentSwitched { .. } => "agent_switched",
            AgentEvent::Notice { .. } => "notice",
            AgentEvent::Error { .. } => "error",
            AgentEvent::ConversationMissing { .. } => "conversation_missing",
            AgentEvent::Exited { .. } => "exited",
            AgentEvent::Unknown { .. } => "unknown",
        },
    }
}
