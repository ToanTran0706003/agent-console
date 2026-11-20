use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::LazyLock;

use serde_json::Value;

use crate::agents::event::AgentEvent;
use crate::model::{PendingPermission, SessionPeek, TranscriptItem};

/// The longest `input_summary`, in characters.
const SUMMARY_CHARS: usize = 200;

/// Whether answering this request requires opening the session for confirmation.
pub fn permission_risk(tool: &str, input: &Value, cwd: &Path) -> bool {
    static RISKY_COMMAND: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)\bgit\s+push\b|\b(rm|rmdir|del|erase|rd|ri)\b|Remove-Item|\b(curl|wget|iwr|irm|scp|ssh)\b|Invoke-(WebRequest|RestMethod)|npm\s+publish")
            .expect("valid permission risk regex")
    });
    if matches!(tool, "WebFetch" | "WebSearch") {
        return true;
    }
    let command = match input.get("command") {
        Some(Value::String(command)) => command.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let git_push = command.split([';', '&', '|', '\r', '\n']).any(|statement| {
        let mut words = statement
            .split_whitespace()
            .map(|word| word.trim_matches(['\'', '"', '`']));
        while let Some(word) = words.next() {
            let program = word.rsplit(['\\', '/']).next().unwrap_or(word);
            if !program.eq_ignore_ascii_case("git") && !program.eq_ignore_ascii_case("git.exe") {
                continue;
            }
            let mut args = words.clone();
            while let Some(arg) = args.next() {
                if !arg.starts_with('-') {
                    if arg.eq_ignore_ascii_case("push") {
                        return true;
                    }
                    break;
                }
                if matches!(arg, "-C" | "-c" | "--git-dir" | "--work-tree") {
                    args.next();
                }
            }
        }
        false
    });
    if git_push || RISKY_COMMAND.is_match(&command) {
        return true;
    }
    if !matches!(tool, "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        return false;
    }
    if input
        .get("changes")
        .and_then(Value::as_array)
        .is_some_and(|changes| {
            changes.iter().any(|change| {
                change["kind"]["type"] == "delete"
                    || change["path"]
                        .as_str()
                        .is_some_and(|file| path_outside_cwd(file, cwd))
            })
        })
    {
        return true;
    }
    let file = input.get("file_path").and_then(Value::as_str).or_else(|| {
        (tool == "NotebookEdit")
            .then(|| input.get("notebook_path").and_then(Value::as_str))
            .flatten()
    });
    file.is_some_and(|file| path_outside_cwd(file, cwd))
}

fn path_outside_cwd(file: &str, cwd: &Path) -> bool {
    let path = Path::new(file);
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return true;
    }
    // Root-only and drive-relative Windows paths do not resolve against cwd unambiguously.
    if !path.is_absolute()
        && (path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))))
    {
        return true;
    }
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut components = resolved.components();
    !cwd.components().all(|part| {
        components.next().is_some_and(|other| {
            part.as_os_str().to_string_lossy().to_lowercase()
                == other.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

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
/// - `last_error` is the newest error, unless the user wrote after it (a retry has been sent);
/// - `last_notice` is the text of the newest notice, whatever came after it, except that a notice that the worker waited for
///   the user (`notice.team_trust`, `notice.team_open_terminal`) is stale once a request for a permission or a message of
///   the user follows it: it is skipped, and an older notice shows as it would without it.
pub fn peek_from_items(session_id: &str, cwd: &Path, items: &[TranscriptItem]) -> SessionPeek {
    let mut answered = HashSet::new();
    let mut pending_permission = None;
    let mut last_agent_text = None;
    let mut last_error = None;
    let mut last_notice = None;
    let mut user_spoke_after = false; // a `UserMessage` is newer than the item being looked at
    let mut turn_after = false; // a request for a permission or a `UserMessage` is newer than the item being looked at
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
                    risky: permission_risk(tool, input, cwd),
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
            AgentEvent::Notice { text }
                if last_notice.is_none()
                    && !(turn_after
                        && matches!(
                            text.as_str(),
                            "notice.team_trust" | "notice.team_open_terminal"
                        )) =>
            {
                last_notice = Some(text.clone());
            }
            AgentEvent::UserMessage { .. } => user_spoke_after = true,
            _ => {}
        }
        turn_after |= matches!(
            item.event,
            AgentEvent::PermissionRequested { .. } | AgentEvent::UserMessage { .. }
        );
    }
    SessionPeek {
        session_id: session_id.to_owned(),
        pending_permission,
        last_agent_text,
        last_error,
        last_notice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::event::{AgentEvent, PermissionDecision};
    use crate::model::TranscriptItem;
    use serde_json::{json, Value};

    // S-TEAM-4
    #[test]
    fn permission_risk_table() {
        let cwd = std::path::Path::new(r"C:\W");
        for (tool, input, expected) in [
            ("Bash", json!({"command":"git push"}), true),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git push'"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git -C x push origin'"#}),
                true,
            ),
            ("Bash", json!({"command":r#"bash -lc "git push""#}), true),
            (
                "Bash",
                json!({"command":r#""C:\Program Files\Git\cmd\git.exe" push"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'Remove-Item -Recurse x'"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git status'"#}),
                false,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'Set-Content -Path mode.txt -Value ok'"#}),
                false,
            ),
            (
                "Bash",
                json!({"command":r#"bash -lc "/usr/bin/git -C x 'push' origin""#}),
                true,
            ),
            ("Bash", json!({"command":"`git.exe` `push`"}), true),
            ("Bash", json!({"command":"git -C x push"}), true),
            ("Bash", json!({"command":"git --git-dir=y push"}), true),
            ("Bash", json!({"command":"git -c a=b push"}), true),
            ("Bash", json!({"command":"git\tpush"}), true),
            ("Bash", json!({"command":"git    push"}), true),
            ("PowerShell", json!({"command":"ri -Recurse x"}), true),
            ("Bash", json!({"command":"git status; git push"}), true),
            ("Bash", json!({"command":"echo push"}), false),
            ("Bash", json!({"command":"git log --grep push"}), false),
            (
                "Bash",
                json!({"command":"GIT.EXE --work-tree x --git-dir y push"}),
                true,
            ),
            (
                "Bash",
                json!({"command":"git status && git -C x push"}),
                true,
            ),
            (
                "Bash",
                json!({"command":"git status || git -C x push"}),
                true,
            ),
            ("Bash", json!({"command":"echo x | git -C x push"}), true),
            ("Bash", json!({"command":"git status\ngit -C x push"}), true),
            ("Bash", json!({"command":"git -C push status"}), false),
            ("Bash", json!({"command":"git --git-dir push log"}), false),
            ("Bash", json!({"command":"rm a"}), true),
            ("PowerShell", json!({"command":"Remove-Item a"}), true),
            ("Bash", json!({"command":"curl example.com"}), true),
            ("WebFetch", json!({"url":"https://example.com"}), true),
            ("Write", json!({"file_path":r"C:\other\a"}), true),
            ("Write", json!({"file_path":r"a\..\b"}), true),
            ("Write", json!({"file_path":r"C:\W\a"}), false),
            ("Bash", json!({"command":"ls"}), false),
            ("Bash", json!({"command":"git status"}), false),
            ("Bash", json!({"command":"npm test"}), false),
            ("Edit", json!({"file_path":r"c:\w\a"}), false),
            ("WebSearch", json!({"query":"rust"}), true),
            ("Bash", json!({"command":["GIT", "PUSH", "origin"]}), true),
            ("Bash", json!({"command":"npm publish"}), true),
            (
                "Bash",
                json!({"command":"Invoke-RestMethod example.com"}),
                true,
            ),
            ("Write", json!({"file_path":r"C:\Work\a"}), true),
            ("MultiEdit", json!({"file_path":r"src\a"}), false),
            (
                "NotebookEdit",
                json!({"notebook_path":r"C:\other\a.ipynb"}),
                true,
            ),
            ("NotebookEdit", json!({"file_path":r"src\a.ipynb"}), false),
            ("Read", json!({"file_path":r"C:\other\a"}), false),
        ] {
            assert_eq!(
                permission_risk(tool, &input, cwd),
                expected,
                "{tool} {input}"
            );
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_changes_outside() {
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            let inside = json!({"path":r"C:\W\a", "kind":{"type":"add"}, "diff":"hi\n"});
            assert!(!permission_risk(
                tool,
                &json!({"changes":[inside.clone()]}),
                Path::new(r"C:\W")
            ));
            for path in [r"C:\other\b", r"src\..\b", r"\W\b", r"C:b"] {
                assert!(
                    permission_risk(
                        tool,
                        &json!({"changes":[inside.clone(), {"path":path,"kind":{"type":"update"}}]}),
                        Path::new(r"C:\W")
                    ),
                    "{tool} {path}"
                );
            }
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_delete_inside() {
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            assert!(permission_risk(
                tool,
                &json!({"changes":[{"path":r"C:\W\a", "kind":{"type":"delete"}}]}),
                Path::new(r"C:\W")
            ));
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_command_approval() {
        use crate::agents::codex::{parse_line, CodexParseState};
        use crate::agents::Inbound;
        for command in [
            json!("git push"),
            json!(["git", "-C", "x", "push"]),
            json!(
                r#""C:\work\AppData\Local\Programs\PowerShell\7\pwsh.exe" -Command 'git -C x push origin'"#
            ),
        ] {
            let mut state = CodexParseState::default();
            parse_line(&json!({"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":command}}}).to_string(), &mut state);
            let approval = parse_line(
                r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"itemId":"c1"}}"#,
                &mut state,
            );
            let Inbound::PermissionAsk { tool, input, .. } = &approval[0] else {
                panic!("expected approval")
            };
            assert_eq!(input["command"], command);
            assert!(permission_risk(tool, input, Path::new(r"C:\W")), "{input}");
        }
    }

    // S-TEAM-4
    #[test]
    fn peek_marks_pending_risky_permission() {
        let peek = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[item(1, ask("r", json!({"command":"git push"})))],
        );
        assert_eq!(
            serde_json::to_value(peek.pending_permission.unwrap()).unwrap()["risky"],
            true
        );
    }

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
        peek_from_items("s", Path::new(r"C:\W"), &[item(1, ask("r", input))])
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
        let p = peek_from_items("s1", Path::new(r"C:\W"), &items);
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
            Path::new(r"C:\W"),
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
            Path::new(r"C:\W"),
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
            peek_from_items("s", Path::new(r"C:\W"), &items)
                .last_agent_text
                .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn an_empty_transcript_has_nothing_to_show() {
        let p = peek_from_items("s", Path::new(r"C:\W"), &[]);
        assert_eq!(p.session_id, "s");
        assert!(
            p.pending_permission.is_none()
                && p.last_agent_text.is_none()
                && p.last_error.is_none()
                && p.last_notice.is_none()
        );
    }

    // S-TEAM-10
    #[test]
    fn peek_reports_newest_notice() {
        let notice = |text: &str| AgentEvent::Notice { text: text.into() };
        let text = |t: &str| AgentEvent::AssistantText {
            id: "m".into(),
            text: t.into(),
        };
        // the newest notice wins, whatever follows it (text, a message of the user, an error) and whatever precedes it
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, notice("notice.team_budget_80")),
                item(2, notice("notice.team_app_closed")),
                item(3, text("hello")),
                item(
                    4,
                    AgentEvent::UserMessage {
                        text: "go on".into(),
                        attachments: vec![],
                        steered: false,
                    },
                ),
                item(
                    5,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
            ],
        );
        assert_eq!(p.last_notice.as_deref(), Some("notice.team_app_closed"));
        // the notice does not take the place of the agent's text or of its error
        assert_eq!(p.last_agent_text.as_deref(), Some("hello"));
        assert_eq!(p.last_error.as_deref(), Some("boom"));
        // a notice with its parameter keeps it: the part after `|` is the UI's `{handle}`
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[item(1, notice("notice.team_worker_start_failed|w3"))],
        );
        assert_eq!(
            p.last_notice.as_deref(),
            Some("notice.team_worker_start_failed|w3")
        );
    }

    // S-TEAM-10 (UI request): a terminal worker's "needs you" notice is about the moment it waited for the user (the trust
    // prompt of Claude, a prompt of Codex); once the worker asks for a permission or the user's turn is in, the notice is
    // stale and a later low-risk request must not be shown as the trust tile
    #[test]
    fn peek_drops_trust_notice_after_newer_request() {
        let notice = |text: &str| AgentEvent::Notice { text: text.into() };
        let user = AgentEvent::UserMessage {
            text: "the task".into(),
            attachments: vec![],
            steered: false,
        };
        let resolved = AgentEvent::PermissionResolved {
            request_id: "r".into(),
            decision: PermissionDecision::Allow,
            auto: false,
        };
        let last = |events: Vec<AgentEvent>| {
            let items: Vec<_> = events
                .into_iter()
                .enumerate()
                .map(|(at, event)| item(at as i64 + 1, event))
                .collect();
            peek_from_items("s", Path::new(r"C:\W"), &items).last_notice
        };
        for key in ["notice.team_trust", "notice.team_open_terminal"] {
            // a newer request (open or answered) or a newer message of the user ends it
            assert_eq!(
                last(vec![notice(key), ask("r", json!({"command":"ls"}))]),
                None,
                "{key}: a newer open request"
            );
            assert_eq!(
                last(vec![
                    notice(key),
                    ask("r", json!({"command":"ls"})),
                    resolved.clone()
                ]),
                None,
                "{key}: a newer request that was answered"
            );
            assert_eq!(
                last(vec![notice(key), user.clone()]),
                None,
                "{key}: a newer user turn"
            );
            // the pending request itself is still reported
            let items = [
                item(1, notice(key)),
                item(2, ask("r", json!({"command":"ls"}))),
            ];
            let p = peek_from_items("s", Path::new(r"C:\W"), &items);
            assert_eq!(
                p.pending_permission.map(|p| p.request_id).as_deref(),
                Some("r")
            );
            // a notice that is newer than the request or the turn is current: kept
            assert_eq!(
                last(vec![ask("r", json!({"command":"ls"})), notice(key)]),
                Some(key.to_owned()),
                "{key}: the request came first"
            );
            assert_eq!(
                last(vec![user.clone(), notice(key)]),
                Some(key.to_owned()),
                "{key}: the turn came first"
            );
            // and so is one that only has text, an error or another notice after it
            assert_eq!(
                last(vec![
                    notice(key),
                    AgentEvent::AssistantText {
                        id: "m".into(),
                        text: "hi".into()
                    },
                    AgentEvent::Error {
                        message: "boom".into()
                    },
                ]),
                Some(key.to_owned()),
                "{key}: nothing of the worker's own turn after it"
            );
        }
        // any other notice stays whatever follows it
        for other in [
            "notice.team_codex_own_server",
            "notice.team_app_closed",
            "notice.team_worker_start_failed|w3",
        ] {
            assert_eq!(
                last(vec![notice(other), ask("r", json!({"command":"ls"}))]),
                Some(other.to_owned()),
                "{other}: a request follows"
            );
            assert_eq!(
                last(vec![notice(other), user.clone()]),
                Some(other.to_owned()),
                "{other}: a user turn follows"
            );
        }
        // a stale trust notice is skipped, not replaced by nothing: an older notice of another kind shows as before
        assert_eq!(
            last(vec![
                notice("notice.team_codex_own_server"),
                notice("notice.team_trust"),
                user.clone(),
            ]),
            Some("notice.team_codex_own_server".to_owned())
        );
    }

    // S-TEAM-10
    #[test]
    fn peek_has_no_notice_when_the_transcript_has_none() {
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(
                    1,
                    AgentEvent::AssistantText {
                        id: "m".into(),
                        text: "hi".into(),
                    },
                ),
                item(
                    2,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
            ],
        );
        assert_eq!(p.last_notice, None);
        assert_eq!(
            peek_from_items("s", Path::new(r"C:\W"), &[]).last_notice,
            None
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
            Path::new(r"C:\W"),
            &[
                item(1, ask("a", json!({"command":"ls"}))),
                item(2, resolved("b")),
            ],
        );
        assert_eq!(open.pending_permission.unwrap().request_id, "a");
        let done = peek_from_items(
            "s",
            Path::new(r"C:\W"),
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
            Path::new(r"C:\W"),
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
