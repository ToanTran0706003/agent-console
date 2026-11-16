use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum PermissionDecision {
    Allow,
    Deny { reason: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum AgentEvent {
    SessionStarted {
        agent_ref: String,
        model: Option<String>,
    },
    UserMessage {
        text: String,
        attachments: Vec<String>,
        steered: bool,
    },
    AssistantText {
        id: String,
        text: String,
    },
    AssistantDelta {
        id: String,
        delta: String,
    },
    Thinking {
        id: String,
        summary: Option<String>,
    },
    ToolStarted {
        id: String,
        name: String,
        #[ts(type = "unknown")]
        input: serde_json::Value,
    },
    ToolFinished {
        id: String,
        ok: bool,
        output_preview: String,
    },
    FileChanged {
        id: String,
        path: String,
        kind: String,
        diff: Option<String>,
    },
    PermissionRequested {
        request_id: String,
        tool: String,
        #[ts(type = "unknown")]
        input: serde_json::Value,
        reason: Option<String>,
        deadline: String,
    },
    PermissionResolved {
        request_id: String,
        decision: PermissionDecision,
        auto: bool,
    },
    TurnCompleted {
        #[ts(type = "number | null")]
        duration_ms: Option<u64>,
        #[ts(type = "number | null")]
        input_tokens: Option<u64>,
        #[ts(type = "number | null")]
        output_tokens: Option<u64>,
        cost_usd: Option<f64>,
    },
    RateLimit {
        window: String,
        used_percent: f64,
        resets_at: Option<String>,
    },
    Notice {
        text: String,
    },
    Error {
        message: String,
    },
    Exited {
        code: Option<i32>,
    },
}

#[cfg(test)]
mod tests {
    use super::{AgentEvent, PermissionDecision};
    use serde_json::json;

    #[test]
    fn permission_decisions_use_tagged_snake_case_json() {
        for (decision, value) in [
            (PermissionDecision::Allow, json!({ "type": "allow" })),
            (
                PermissionDecision::Deny {
                    reason: Some("no".into()),
                },
                json!({ "type": "deny", "reason": "no" }),
            ),
            (
                PermissionDecision::Deny { reason: None },
                json!({ "type": "deny", "reason": null }),
            ),
        ] {
            assert_eq!(serde_json::to_value(&decision).unwrap(), value);
            assert_eq!(
                serde_json::from_value::<PermissionDecision>(value).unwrap(),
                decision
            );
        }
    }

    #[test]
    fn agent_events_round_trip_with_tag_and_snake_case_fields() {
        for (event, value) in [
            (
                AgentEvent::PermissionResolved {
                    request_id: "r".into(),
                    decision: PermissionDecision::Allow,
                    auto: false,
                },
                json!({ "type": "permission_resolved", "request_id": "r", "decision": { "type": "allow" }, "auto": false }),
            ),
            (
                AgentEvent::ToolStarted {
                    id: "tool".into(),
                    name: "Bash".into(),
                    input: json!({ "command": ["git", "status"] }),
                },
                json!({ "type": "tool_started", "id": "tool", "name": "Bash", "input": { "command": ["git", "status"] } }),
            ),
            (
                AgentEvent::TurnCompleted {
                    duration_ms: Some(100),
                    input_tokens: Some(5),
                    output_tokens: Some(8),
                    cost_usd: Some(0.01),
                },
                json!({ "type": "turn_completed", "duration_ms": 100, "input_tokens": 5, "output_tokens": 8, "cost_usd": 0.01 }),
            ),
        ] {
            assert_eq!(serde_json::to_value(&event).unwrap(), value);
            assert_eq!(serde_json::from_value::<AgentEvent>(value).unwrap(), event);
        }
    }
}
