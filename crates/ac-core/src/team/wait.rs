//! What `team_wait` and `team_status` tell a lead about one of its workers (S-TEAM-11). Pure: no process, no database,
//! no clock. The text of a worker is the lead's input, so it loses the characters that hide or change what it says.
use std::time::Duration;

use serde_json::{json, Value};

use super::clean;
use crate::model::{Session, SessionPeek, SessionState};

/// The longest one `team_wait` blocks.
pub const WAIT_CAP: Duration = Duration::from_secs(50);
/// How often a waiting call looks at its workers.
pub const WAIT_EVERY: Duration = Duration::from_millis(500);
/// The most characters of a worker's last words, or of its error, the lead is given.
const TEXT_MAX: usize = 20_000;
/// The most characters of the `last_line` of `team_status`.
const LINE_MAX: usize = 200;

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

/// What `team_wait` answers for a worker without its handle: `None` while the worker is at work, else its state, its
/// last words and its error. The lead reads the text of another agent: it loses the characters that hide or change
/// what it says, and a very long one is cut (never inside a character).
pub fn wait_result(session: &Session, peek: &SessionPeek) -> Option<Value> {
    let state = lead_state(session.state);
    if state == "running" {
        return None;
    }
    let told = |text: Option<&str>| {
        text.map(|text| clean(text, true).chars().take(TEXT_MAX).collect::<String>())
    };
    Some(json!({
        "state": state,
        "last_message": told(peek.last_agent_text.as_deref()),
        "error": told(peek.last_error.as_deref()),
    }))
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
    use crate::model::{AgentKind, SessionMode, WorkStatus};
    use serde_json::json;

    fn session(state: SessionState) -> Session {
        Session {
            limits: Default::default(),
            team_limits: Default::default(),
            reconnect: None,
            id: "w".into(),
            project_id: "p".into(),
            worktree: None,
            cwd: String::new(),
            host_id: "local".into(),
            account_id: None,
            parent_id: None,
            title: "otter-w1".into(),
            creature: "otter".into(),
            auto_named: false,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            state,
            work_status: WorkStatus::InProgress,
            note: String::new(),
            pinned: false,
            ticket: None,
            unread: false,
            last_seen_seq: None,
            created_at: String::new(),
            updated_at: String::new(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
            team: None,
        }
    }

    fn peek(text: Option<&str>, error: Option<&str>) -> SessionPeek {
        SessionPeek {
            session_id: "w".into(),
            pending_permission: None,
            last_agent_text: text.map(str::to_owned),
            last_error: error.map(str::to_owned),
            last_notice: None,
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

    // S-TEAM-11
    #[test]
    fn a_working_worker_has_no_result() {
        for state in [SessionState::Starting, SessionState::Working] {
            assert_eq!(
                wait_result(&session(state), &peek(Some("half way"), None)),
                None
            );
        }
        // the same words, once the worker stopped working, are the answer
        assert!(wait_result(
            &session(SessionState::WaitingInput),
            &peek(Some("half way"), None)
        )
        .is_some());
    }

    // S-TEAM-11
    #[test]
    fn a_worker_that_is_not_busy_carries_its_last_words_and_its_error() {
        let failed = wait_result(
            &session(SessionState::Error),
            &peek(Some("Tried twice.\nGave up."), Some("Usage limit reached")),
        );
        assert_eq!(
            failed,
            Some(
                json!({"state":"error","last_message":"Tried twice.\nGave up.","error":"Usage limit reached"})
            )
        );
        for (state, word) in [
            (SessionState::WaitingInput, "done"),
            (SessionState::Done, "done"),
            (SessionState::NeedsPermission, "needs_you"),
            (SessionState::Sleeping, "stopped"),
            (SessionState::Exited, "stopped"),
        ] {
            assert_eq!(
                wait_result(&session(state), &peek(None, None)),
                Some(json!({"state":word,"last_message":null,"error":null})),
                "{state:?}"
            );
        }
    }

    #[test]
    fn what_the_lead_reads_loses_hidden_characters_and_is_capped() {
        let told = wait_result(
            &session(SessionState::Error),
            &peek(
                Some("ok\u{202E}\u{E0041}x\u{7}"),
                Some("bad\u{200B}\u{1b}[31m"),
            ),
        )
        .unwrap();
        assert_eq!(told["last_message"], "okx");
        assert_eq!(told["error"], "bad[31m");
        // a long answer is cut at 20000 characters, never inside one
        let long = "ế".repeat(25_000);
        let told = wait_result(&session(SessionState::Done), &peek(Some(&long), None)).unwrap();
        assert_eq!(
            told["last_message"].as_str().unwrap().chars().count(),
            20_000
        );
        let told = wait_result(&session(SessionState::Error), &peek(None, Some(&long))).unwrap();
        assert!(told["error"].as_str().unwrap().chars().count() <= 20_000);
    }

    #[test]
    fn the_lead_waits_what_it_asked_up_to_the_cap() {
        assert_eq!(WAIT_CAP, Duration::from_secs(50));
        assert_eq!(WAIT_EVERY, Duration::from_millis(500));
        assert_eq!(wait_budget(51, WAIT_CAP), Duration::from_secs(50));
        assert_eq!(wait_budget(50, WAIT_CAP), Duration::from_secs(50));
        assert_eq!(wait_budget(10, WAIT_CAP), Duration::from_secs(10));
        assert_eq!(wait_budget(0, WAIT_CAP), Duration::ZERO);
        assert_eq!(wait_budget(u64::MAX, WAIT_CAP), Duration::from_secs(50));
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
