//! Worker change notifications and the worker information shared with a lead.
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::clean;
use crate::agents::event::AgentEvent;
use crate::db::sessions::OpenRequest;
use crate::model::{SessionPeek, SessionState, TranscriptItem};

/// The longest one `team_wait` blocks.
pub const WAIT_CAP: Duration = Duration::from_secs(600);
// ponytail: after the waiter observes TurnCompleted, it waits at most 300 ms for Error; a later Error is reported on
// the next call.
pub(super) const SETTLE: Duration = Duration::from_millis(300);
pub const ANSWER_MAX: usize = 8_000;
const SUMMARY_MAX: usize = 4_000;
const FILES_MAX: usize = 50;
const TOOL_NAME_MAX: usize = 80;
/// The most characters of the `last_line` of `team_status`.
const LINE_MAX: usize = 200;

/// ponytail: one signal for the whole app: a row or state change of ANY team worker wakes every waiter, which
/// re-reads its own roster and sleeps again (CPU/DB cost grows with leads x worker rows; the call never returns
/// early, so lead calls do not grow). Upgrade path: one signal per lead.
#[derive(Default)]
pub struct TeamSignal {
    revision: Mutex<u64>,
    changed: Condvar,
}

impl TeamSignal {
    pub(crate) fn revision(&self) -> u64 {
        *self.revision.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn bump(&self) {
        let mut revision = self.revision.lock().unwrap_or_else(PoisonError::into_inner);
        *revision = revision.wrapping_add(1);
        self.changed.notify_all();
    }

    pub(crate) fn wait_for_change(&self, seen: u64, remaining: Duration) {
        let revision = self.revision.lock().unwrap_or_else(PoisonError::into_inner);
        drop(
            self.changed
                .wait_timeout_while(revision, remaining, |revision| *revision == seen)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

/// How long a wait that asked for `timeout_s` seconds blocks: what it asked for, never more than the cap.
pub fn wait_budget(timeout_s: u64, cap: Duration) -> Duration {
    Duration::from_secs(timeout_s).min(cap)
}

/// The one word the lead reads for the state of a worker.
pub fn lead_state(state: SessionState) -> &'static str {
    use SessionState::*;
    match state {
        Starting | Working => "running",
        WaitingInput | Done => "done",
        Error => "error",
        NeedsPermission | Disconnected => "needs_you",
        Sleeping | Exited => "stopped",
    }
}

#[derive(Serialize)]
pub struct WaitReport {
    worker: String,
    state: String,
    turn_ok: Option<bool>,
    summary: String,
    files_changed: Vec<String>,
    tokens: Option<u64>,
    needs: Option<String>,
}

/// Build a report from the worker's recent transcript and a fixed description of its open request.
pub(super) fn wait_report(
    worker: &str,
    state: SessionState,
    items: &[TranscriptItem],
    open_request: Option<&OpenRequest>,
) -> Value {
    let mut report = WaitReport {
        worker: worker.into(),
        state: lead_state(state).into(),
        turn_ok: None,
        summary: String::new(),
        files_changed: Vec::new(),
        tokens: None,
        needs: open_request.map(|request| match &request.tool {
            Some(tool) => {
                let tool: String = clean(tool, false).chars().take(TOOL_NAME_MAX).collect();
                format!("permission: {tool}")
            }
            None => "question".into(),
        }),
    };
    let events = || items.iter().rev().map(|item| &item.event);
    let turn_end = |event: &AgentEvent| {
        matches!(
            event,
            AgentEvent::TurnCompleted { .. } | AgentEvent::Error { .. }
        )
    };
    let turn_start = |event: &AgentEvent| {
        matches!(
            event,
            AgentEvent::UserMessage { .. } | AgentEvent::SessionStarted { .. }
        )
    };
    let turn = events().take_while(|event| !turn_start(event));
    let mut from_end = turn.clone().skip_while(|event| !turn_end(event));
    let end = from_end.next();
    let ended_with_error = matches!(end, Some(AgentEvent::Error { .. }));
    // Both adapters write the usage row immediately before the failure from the same frame.
    let completion = if ended_with_error {
        from_end.next()
    } else {
        end
    };
    let completion = completion.filter(|event| matches!(event, AgentEvent::TurnCompleted { .. }));
    let failed = ended_with_error || state == SessionState::Error;
    if failed && report.state == "done" {
        report.state = "error".into();
    }
    if let Some(AgentEvent::TurnCompleted {
        input_tokens,
        output_tokens,
        ..
    }) = completion
    {
        report.tokens = input_tokens.or(*output_tokens).map(|_| {
            input_tokens
                .unwrap_or(0)
                .saturating_add(output_tokens.unwrap_or(0))
        });
    }
    if failed || completion.is_some() {
        report.turn_ok = Some(!failed);
    }
    let mut remaining = ANSWER_MAX - json_chars(&report);
    if let Some(text) = events().find_map(|event| match event {
        AgentEvent::AssistantText { text, .. } => Some(text),
        _ => None,
    }) {
        for ch in clean(text, true).chars().take(SUMMARY_MAX) {
            let width = if matches!(ch, '"' | '\\' | '\n' | '\r' | '\t') {
                2
            } else {
                1
            };
            if width > remaining {
                break;
            }
            report.summary.push(ch);
            remaining -= width;
        }
    }
    let mut turn_end_rows = 1 + usize::from(ended_with_error && completion.is_some());
    for event in turn {
        if turn_end(event) {
            if turn_end_rows == 0 {
                break;
            }
            turn_end_rows -= 1;
        }
        if let AgentEvent::FileChanged { path, .. } = event {
            let path = clean(path, false);
            if !path.is_empty()
                && !report.files_changed.contains(&path)
                && push_answer_entry(&mut report.files_changed, &mut remaining, path)
                && report.files_changed.len() == FILES_MAX
            {
                break;
            }
        }
    }
    report.files_changed.reverse();
    serde_json::to_value(report).expect("wait report serializes")
}

pub(super) fn json_chars(value: &impl Serialize) -> usize {
    serde_json::to_string(value)
        .expect("team wait answer serializes")
        .chars()
        .count()
}

/// Append a roster or restore entry only when it fits in the answer (array delimiters are already budgeted).
pub(super) fn push_answer_entry<T: Serialize>(
    items: &mut Vec<T>,
    remaining: &mut usize,
    item: T,
) -> bool {
    let width = json_chars(&item) + usize::from(!items.is_empty());
    if width > *remaining {
        return false;
    }
    *remaining -= width;
    items.push(item);
    true
}

/// The last line of the worker's last words that says something, as one short line.
pub fn last_line(peek: &SessionPeek) -> Option<String> {
    let text = clean(peek.last_agent_text.as_deref()?, true);
    let line = text.lines().rfind(|line| !line.trim().is_empty())?;
    Some(clean(line.trim(), false).chars().take(LINE_MAX).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-TEAM-5
    #[test]
    fn wait_report_is_structured_and_capped() {
        use crate::agents::event::AgentEvent;
        let mut items = Vec::new();
        let mut push = |event| {
            items.push(TranscriptItem {
                seq: 0,
                at: String::new(),
                event,
            })
        };
        push(AgentEvent::AssistantText {
            id: "a".into(),
            text: format!("\u{202e}{}", "ế".repeat(4500)),
        });
        push(AgentEvent::ToolFinished {
            id: "tool".into(),
            ok: true,
            output_preview: "private output".into(),
        });
        for i in 0..55 {
            push(AgentEvent::FileChanged {
                id: i.to_string(),
                path: format!("file{i}"),
                kind: "modify".into(),
                diff: Some("private diff".into()),
            });
        }
        push(AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: Some(3),
            output_tokens: Some(4),
            cost_usd: None,
        });
        let report = wait_report("w1", SessionState::WaitingInput, &items, None);
        assert_eq!(
            report["worker"], "w1",
            "wait must return the structured worker report"
        );
        assert_eq!(report["state"], "done");
        assert_eq!(report["turn_ok"], true);
        assert_eq!(report["tokens"], 7);
        assert_eq!(report["summary"], "ế".repeat(4000));
        assert_eq!(report["files_changed"].as_array().unwrap().len(), 50);
        assert!(report["needs"].is_null());

        items.push(TranscriptItem {
            seq: 0,
            at: String::new(),
            event: AgentEvent::PermissionRequested {
                request_id: "r".into(),
                tool: "Read".into(),
                input: json!({"private":"private input"}),
                reason: None,
                deadline: String::new(),
                choices: None,
            },
        });
        for item in &mut items {
            if let AgentEvent::FileChanged { path, .. } = &mut item.event {
                *path += &"ế".repeat(400);
            }
        }
        let permission = OpenRequest {
            request_id: "r".into(),
            tool: Some("Read".into()),
        };
        let report = wait_report(
            "w1",
            SessionState::NeedsPermission,
            &items,
            Some(&permission),
        );
        assert_eq!(report["needs"], "permission: Read");
        let encoded = report.to_string();
        assert!(encoded.chars().count() <= 8000);
        assert!(!encoded.contains("private"));

        let question = format!("\u{202E}{}", "\"ế\n".repeat(500));
        items.push(TranscriptItem {
            seq: 0,
            at: String::new(),
            event: AgentEvent::QuestionAsked {
                request_id: "q".into(),
                questions: vec![crate::agents::event::AskQuestion {
                    header: "Question".into(),
                    question,
                    options: Vec::new(),
                    multi_select: false,
                    allow_other: true,
                    secret: false,
                }],
                deadline: String::new(),
            },
        });
        let question = OpenRequest {
            request_id: "q".into(),
            tool: None,
        };
        let report = wait_report("w1", SessionState::NeedsPermission, &items, Some(&question));
        assert_eq!(report["needs"], "question");
        assert!(report.to_string().chars().count() <= ANSWER_MAX);
    }

    fn peek(text: Option<&str>, error: Option<&str>) -> SessionPeek {
        SessionPeek {
            session_id: "w".into(),
            pending_permission: None,
            last_agent_text: text.map(str::to_owned),
            last_error: error.map(str::to_owned),
            last_notice: None,
            last_turn_completed: None,
            terminal_tail: Vec::new(),
        }
    }

    // S-TEAM-11
    #[test]
    fn every_state_has_one_word_for_the_lead() {
        use SessionState::*;
        for (state, word) in [
            (Starting, "running"),
            (Working, "running"),
            (WaitingInput, "done"),
            (Done, "done"),
            (Error, "error"),
            (NeedsPermission, "needs_you"),
            (Sleeping, "stopped"),
            (Exited, "stopped"),
        ] {
            assert_eq!(lead_state(state), word, "{state:?}");
        }
    }

    // S-TEAM-5
    #[test]
    fn quiet_ten_minute_worker_costs_at_most_two_calls() {
        let calls = 600u64.div_ceil(WAIT_CAP.as_secs()) + 1;
        assert!(
            calls <= 2,
            "a quiet ten-minute worker costs {calls} lead calls"
        );
    }

    #[test]
    fn the_lead_waits_what_it_asked_up_to_the_cap() {
        assert_eq!(WAIT_CAP, Duration::from_secs(600));
        assert_eq!(wait_budget(601, WAIT_CAP), Duration::from_secs(600));
        assert_eq!(wait_budget(600, WAIT_CAP), Duration::from_secs(600));
        assert_eq!(wait_budget(10, WAIT_CAP), Duration::from_secs(10));
        assert_eq!(wait_budget(0, WAIT_CAP), Duration::ZERO);
        assert_eq!(wait_budget(u64::MAX, WAIT_CAP), Duration::from_secs(600));
    }

    #[test]
    fn the_last_line_is_one_short_line() {
        assert_eq!(last_line(&peek(None, None)), None);
        assert_eq!(last_line(&peek(Some(" \n\t\n"), None)), None);
        assert_eq!(
            last_line(&peek(Some("one\n\n  two  \n\n"), None)),
            Some("two".into())
        );
        assert_eq!(
            last_line(&peek(Some("a\u{202E}b"), None)),
            Some("ab".into())
        );
        let long = "x".repeat(500);
        assert_eq!(
            last_line(&peek(Some(&long), None)).unwrap().chars().count(),
            200
        );
    }
}
