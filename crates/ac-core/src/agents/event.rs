use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum PermissionDecision {
    Allow,
    /// Only offered when the CLI supplies the corresponding suggestion (S-PM-4).
    AllowAlways,
    AllowForSession,
    AllowWithExecpolicy,
    Deny {
        reason: Option<String>,
    },
}

/// One choice offered with a question (S-CH-11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AskOption {
    pub label: String,
    pub description: String,
}

/// One question an agent put to the user (S-CH-11): Claude's `AskUserQuestion`, Codex's `item/tool/requestUserInput`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AskQuestion {
    /// The short chip above the question ("Colour").
    pub header: String,
    pub question: String,
    /// What the agent suggests; empty when the question is free text only.
    pub options: Vec<AskOption>,
    /// More than one option may be picked.
    pub multi_select: bool,
    /// The user may type an answer of their own besides the options.
    pub allow_other: bool,
    /// The answer is a secret: it is shown masked and never kept in the transcript.
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskStatus {
    Completed,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TaskUsage {
    #[ts(type = "number | null")]
    pub total_tokens: Option<u64>,
    #[ts(type = "number | null")]
    pub tool_uses: Option<u64>,
    #[ts(type = "number | null")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum AgentEvent {
    SessionStarted {
        agent_ref: String,
        model: Option<String>,
        /// The app's launch of the agent process this event belongs to (also on its `exited`); null in logs written
        /// before it existed. The core stamps it, the CLIs do not send it.
        #[serde(default)]
        #[ts(optional = nullable)]
        run_id: Option<String>,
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
    /// The id is the parent Agent tool-use id (S-CH-12).
    TaskStarted {
        id: String,
        description: String,
        agent_type: Option<String>,
        background: bool,
    },
    TaskProgress {
        id: String,
        description: String,
        #[serde(default)]
        #[ts(optional = nullable)]
        usage: Option<TaskUsage>,
        #[serde(default)]
        #[ts(optional = nullable)]
        last_tool: Option<String>,
    },
    /// One step inside a running sub-agent (S-TEAM-2). `task_id` is the parent Agent tool-use id (= TaskStarted.id).
    TaskStep {
        task_id: String,
        id: String,
        tool: Option<String>,
        text: String,
        ok: Option<bool>,
        #[serde(default)]
        #[ts(optional = nullable)]
        model: Option<String>,
    },
    TaskFinished {
        id: String,
        status: TaskStatus,
        summary: Option<String>,
        #[serde(default)]
        #[ts(optional = nullable)]
        usage: Option<TaskUsage>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        choices: Option<Vec<PermissionDecision>>,
    },
    PermissionResolved {
        request_id: String,
        decision: PermissionDecision,
        auto: bool,
        #[serde(default)]
        app_closed: bool,
    },
    /// The agent waits for the user's answer to these questions (S-CH-11); it is also what puts the session in `needs_permission`.
    QuestionAsked {
        request_id: String,
        questions: Vec<AskQuestion>,
        deadline: String,
    },
    /// `answers` holds, per question, what was picked or typed; `null` is a refusal to answer (the user's, the deadline's, a stop).
    QuestionResolved {
        request_id: String,
        answers: Option<Vec<Vec<String>>>,
        auto: bool,
        #[serde(default)]
        app_closed: bool,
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
    /// Latest context reading, independent of per-turn token usage (S-CX-1).
    ContextUsage {
        #[ts(type = "number")]
        used_tokens: u64,
        #[ts(type = "number")]
        max_tokens: u64,
        percent: f64,
    },
    RateLimit {
        window: String,
        used_percent: f64,
        resets_at: Option<String>,
    },
    /// S-SW-11: a usage limit stopped the turn, from the CLI's structured fields only (PROTOCOLS "Usage limits"); the
    /// `TurnCompleted` after it ends the turn, so it is never an `Error`.
    LimitReached {
        window: Option<String>,
        /// Only when the CLI names a model.
        model: Option<String>,
        resets_at: Option<String>,
        /// The CLI's own words about the limit (M31-T02a): Claude's `result` text, Codex's `turn.error.message`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        message: Option<String>,
    },
    /// S-SW-5: the session went on with another agent or account (the divider row).
    AgentSwitched {
        from: crate::model::AgentKind,
        to: crate::model::AgentKind,
        account_changed: bool,
        handoff_id: Option<String>,
        est_tokens: Option<u32>,
    },
    Notice {
        text: String,
    },
    Error {
        message: String,
    },
    /// S-CH-19: the agent could not resume this conversation; it is gone (PROTOCOLS "Missing conversation"). The session
    /// keeps `agent_ref` until the user starts a new conversation (`Core::new_conversation`).
    ConversationMissing {
        agent_ref: String,
    },
    Exited {
        code: Option<i32>,
        /// The launch that ended (see `session_started.run_id`): an old process's exit can be stored after its
        /// replacement started, so it ends only the tasks of its own run.
        #[serde(default)]
        #[ts(optional = nullable)]
        run_id: Option<String>,
        /// S-CH-8: the last lines the agent wrote on stderr (`STDERR_TAIL_MAX_CHARS` at most), on an exit with a code
        /// other than 0 that the app did not cause. Shown to the user, never logged above debug.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        stderr_tail: Option<String>,
    },
    /// Read-only preview of an unreadable transcript row (S-CH-15).
    Unknown {
        raw: String,
    },
}

impl AgentEvent {
    const UNKNOWN_PREVIEW_BYTES: usize = 2048;

    /// Decode a stored row, keeping a bounded preview when the event cannot be read.
    pub fn decode(json: &str) -> AgentEvent {
        match serde_json::from_str(json) {
            Ok(event) if !matches!(event, Self::Unknown { .. }) => event,
            _ => Self::unknown(json),
        }
    }

    pub(crate) fn decode_stored(bytes: &[u8]) -> AgentEvent {
        match std::str::from_utf8(bytes) {
            Ok(json) => Self::decode(json),
            Err(_) => Self::unknown(&String::from_utf8_lossy(
                &bytes[..bytes.len().min(Self::UNKNOWN_PREVIEW_BYTES)],
            )),
        }
    }

    fn unknown(json: &str) -> AgentEvent {
        let mut end = json.len().min(Self::UNKNOWN_PREVIEW_BYTES);
        while !json.is_char_boundary(end) {
            end -= 1;
        }
        Self::Unknown {
            raw: json[..end].into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentEvent, PermissionDecision};
    use serde_json::json;

    // S-CH-15
    #[test]
    fn decode_known_and_unknown() {
        assert_eq!(
            AgentEvent::decode(r#"{"type":"notice","text":"ready"}"#),
            AgentEvent::Notice {
                text: "ready".into()
            }
        );
        let prefix = "a".repeat(2047);
        let oversized = format!("{prefix}ệtail");
        for (json, expected) in [
            (r#"{"type":"future_event"}"#, r#"{"type":"future_event"}"#),
            ("{damaged", "{damaged"),
            (
                r#"{"type":"unknown","raw":"nested"}"#,
                r#"{"type":"unknown","raw":"nested"}"#,
            ),
            (oversized.as_str(), prefix.as_str()),
        ] {
            assert_eq!(
                AgentEvent::decode(json),
                AgentEvent::Unknown {
                    raw: expected.into()
                },
                "unreadable JSON should keep its original text up to the byte limit"
            );
        }
    }

    // S-CH-14
    #[test]
    fn resolved_without_app_closed_reads_false() {
        for value in [
            json!({"type":"permission_resolved","request_id":"r","decision":{"type":"allow"},"auto":false}),
            json!({"type":"question_resolved","request_id":"r","answers":null,"auto":true}),
        ] {
            let event: AgentEvent = serde_json::from_value(value).unwrap();
            assert_eq!(
                serde_json::to_value(event).unwrap()["app_closed"],
                false,
                "legacy resolution should default app_closed to false"
            );
        }
    }

    // S-TEAM-2
    #[test]
    fn task_step_round_trips_with_tag_and_snake_case_fields() {
        for (tool, ok) in [
            (Some("Bash"), None),
            (None, Some(true)),
            (None, Some(false)),
        ] {
            let value = json!({"type":"task_step","task_id":"parent","id":"tool",
                "tool":tool,"text":"ls -la","ok":ok,"model":null});
            let event: AgentEvent = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&event).unwrap(), value);
            assert_eq!(serde_json::from_value::<AgentEvent>(value).unwrap(), event);
        }
    }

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
                    app_closed: false,
                },
                json!({ "type": "permission_resolved", "request_id": "r", "decision": { "type": "allow" }, "auto": false, "app_closed": false }),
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
