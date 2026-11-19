use std::collections::HashSet;

use serde_json::Value;

use crate::agents::event::AgentEvent;
use crate::model::{PendingPermission, SessionPeek, TranscriptItem};

/// The longest `input_summary`, in characters.
const SUMMARY_CHARS: usize = 200;

/// What a tool was asked to do on one line: `input.command`, else `input.file_path`, else the compact JSON of the input,
/// cut to [`SUMMARY_CHARS`] characters (never inside one).
pub(crate) fn input_summary(input: &Value) -> String {
    let text = ["command", "file_path"]
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .map_or_else(|| input.to_string(), str::to_owned);
    truncate_summary(&text)
}

pub(crate) fn truncate_summary(text: &str) -> String {
    text.chars().take(SUMMARY_CHARS).collect()
}

/// What a split view pane shows of a session, from the tail of its transcript (pure).
/// - the pending permission is the newest request with no answer after it;
/// - `last_agent_text` is the newest text of the agent;
/// - `last_error` is the newest error, unless the user wrote after it (a retry has been sent).
pub fn peek_from_items(session_id: &str, items: &[TranscriptItem]) -> SessionPeek {
    let mut answered = HashSet::new();
    let mut pending_permission = None;
    let mut last_agent_text = None;
    let mut last_error = None;
    let mut user_spoke_after = false; // a `UserMessage` is newer than the item being looked at
    for item in items.iter().rev() {
        match &item.event {
            AgentEvent::PermissionResolved { request_id, .. } => {
                answered.insert(request_id.as_str());
            }
            AgentEvent::PermissionRequested {
                request_id,
                tool,
                input,
                deadline,
                ..
            } if pending_permission.is_none() && !answered.contains(request_id.as_str()) => {
                pending_permission = Some(PendingPermission {
                    request_id: request_id.clone(),
                    tool: tool.clone(),
                    input_summary: input_summary(input),
                    deadline: deadline.clone(),
                });
            }
            AgentEvent::AssistantText { text, .. } if last_agent_text.is_none() => {
                last_agent_text = Some(text.clone());
            }
            AgentEvent::Error { message } if last_error.is_none() && !user_spoke_after => {
                last_error = Some(message.clone());
            }
            AgentEvent::UserMessage { .. } => user_spoke_after = true,
            _ => {}
        }
    }
    SessionPeek {
        session_id: session_id.to_owned(),
        pending_permission,
        last_agent_text,
        last_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::event::{AgentEvent, PermissionDecision};
    use crate::model::TranscriptItem;
    use serde_json::{json, Value};

    fn item(seq: i64, event: AgentEvent) -> TranscriptItem {
        TranscriptItem {
            seq,
            at: "2026-11-16T10:00:00Z".into(),
            event,
        }
    }

    fn ask(request_id: &str, input: Value) -> AgentEvent {
        AgentEvent::PermissionRequested {
            request_id: request_id.into(),
            tool: "Bash".into(),
            input,
            reason: None,
            choices: None,
            deadline: "2026-11-16T10:05:00Z".into(),
        }
    }

    fn summary(input: Value) -> String {
        peek_from_items("s", &[item(1, ask("r", input))])
            .pending_permission
            .unwrap()
            .input_summary
    }

    // S-SV-3
    #[test]
    fn peek_finds_unresolved_permission_and_last_text() {
        let items = vec![
            item(
                1,
                AgentEvent::AssistantText {
                    id: "m1".into(),
                    text: "hello".into(),
                },
            ),
            item(
                2,
                AgentEvent::PermissionRequested {
                    request_id: "req-1".into(),
                    tool: "Bash".into(),
                    input: json!({"command":"git push"}),
                    reason: None,
                    choices: None,
                    deadline: "2026-11-16T10:00:00Z".into(),
                },
            ),
            item(
                3,
                AgentEvent::PermissionResolved {
                    request_id: "req-1".into(),
                    decision: PermissionDecision::Allow,
                    auto: false,
                },
            ),
            item(
                4,
                AgentEvent::PermissionRequested {
                    request_id: "r2".into(),
                    tool: "Write".into(),
                    input: json!({"file_path":"C:\\w\\a.txt"}),
                    reason: None,
                    choices: None,
                    deadline: "2026-11-16T10:05:00Z".into(),
                },
            ),
        ];
        let p = peek_from_items("s1", &items);
        let pp = p.pending_permission.unwrap();
        assert_eq!(
            (pp.request_id.as_str(), pp.input_summary.as_str()),
            ("r2", "C:\\w\\a.txt")
        );
        assert_eq!(
            (pp.tool.as_str(), pp.deadline.as_str()),
            ("Write", "2026-11-16T10:05:00Z")
        );
        assert_eq!(p.last_agent_text.as_deref(), Some("hello"));
        assert_eq!(p.session_id, "s1");
    }

    #[test]
    fn peek_clears_error_after_user_message() {
        let p = peek_from_items(
            "s",
            &[
                item(
                    1,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
                item(
                    2,
                    AgentEvent::UserMessage {
                        text: "retry".into(),
                        attachments: vec![],
                        steered: false,
                    },
                ),
            ],
        );
        assert_eq!(p.last_error, None);
    }

    #[test]
    fn an_error_stays_until_the_user_speaks_and_the_newest_one_wins() {
        let err = |m: &str| AgentEvent::Error { message: m.into() };
        let text = |t: &str| AgentEvent::AssistantText {
            id: "m".into(),
            text: t.into(),
        };
        let p = peek_from_items(
            "s",
            &[
                item(1, err("first")),
                item(2, text("a note")),
                item(3, err("second")),
            ],
        );
        assert_eq!(p.last_error.as_deref(), Some("second"));
        assert_eq!(p.last_agent_text.as_deref(), Some("a note"));
    }

    #[test]
    fn the_newest_text_wins_and_deltas_notices_and_tools_are_not_text() {
        let items = [
            item(
                1,
                AgentEvent::AssistantText {
                    id: "m1".into(),
                    text: "old".into(),
                },
            ),
            item(
                2,
                AgentEvent::AssistantText {
                    id: "m2".into(),
                    text: "new".into(),
                },
            ),
            item(
                3,
                AgentEvent::AssistantDelta {
                    id: "m3".into(),
                    delta: "partial".into(),
                },
            ),
            item(
                4,
                AgentEvent::Notice {
                    text: "note".into(),
                },
            ),
            item(
                5,
                AgentEvent::ToolStarted {
                    id: "t".into(),
                    name: "Bash".into(),
                    input: json!({}),
                },
            ),
        ];
        assert_eq!(
            peek_from_items("s", &items).last_agent_text.as_deref(),
            Some("new")
        );
    }

    #[test]
    fn an_empty_transcript_has_nothing_to_show() {
        let p = peek_from_items("s", &[]);
        assert_eq!(p.session_id, "s");
        assert!(
            p.pending_permission.is_none() && p.last_agent_text.is_none() && p.last_error.is_none()
        );
    }

    #[test]
    fn a_request_answered_later_is_not_pending_and_an_answer_for_another_request_does_not_hide_it()
    {
        let resolved = |id: &str| AgentEvent::PermissionResolved {
            request_id: id.into(),
            decision: PermissionDecision::Deny { reason: None },
            auto: true,
        };
        let open = peek_from_items(
            "s",
            &[
                item(1, ask("a", json!({"command":"ls"}))),
                item(2, resolved("b")),
            ],
        );
        assert_eq!(open.pending_permission.unwrap().request_id, "a");
        let done = peek_from_items(
            "s",
            &[
                item(1, ask("a", json!({"command":"ls"}))),
                item(2, resolved("a")),
            ],
        );
        assert!(done.pending_permission.is_none());
    }

    #[test]
    fn the_newest_unanswered_request_wins_when_several_are_open() {
        let p = peek_from_items(
            "s",
            &[
                item(1, ask("first", json!({"command":"one"}))),
                item(2, ask("second", json!({"command":"two"}))),
            ],
        );
        let pp = p.pending_permission.unwrap();
        assert_eq!(
            (pp.request_id.as_str(), pp.input_summary.as_str()),
            ("second", "two")
        );
    }

    #[test]
    fn input_summary_prefers_command_then_file_path_then_compact_json() {
        assert_eq!(
            summary(json!({"command":"git push","file_path":"x"})),
            "git push"
        );
        assert_eq!(
            summary(json!({"file_path":"C:\\w\\a.txt","content":"hi"})),
            "C:\\w\\a.txt"
        );
        assert_eq!(
            summary(json!({"pattern":"TODO","path":"."})),
            r#"{"path":".","pattern":"TODO"}"#
        );
        // a `command` that is not text does not count
        assert_eq!(
            summary(json!({"command":["a","b"]})),
            r#"{"command":["a","b"]}"#
        );
        assert_eq!(summary(json!("just text")), r#""just text""#);
    }

    #[test]
    fn input_summary_is_cut_to_200_chars_in_every_case_and_never_inside_a_character() {
        let long = "đ".repeat(300);
        for input in [
            json!({"command": long}),
            json!({"file_path": long}),
            json!({"other": long}),
        ] {
            let s = summary(input);
            assert_eq!(s.chars().count(), 200);
        }
        assert_eq!(summary(json!({"command":"a".repeat(200)})).len(), 200);
        assert_eq!(summary(json!({"command":"a".repeat(201)})).len(), 200);
    }
}
