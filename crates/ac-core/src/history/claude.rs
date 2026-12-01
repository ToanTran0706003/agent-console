//! Claude Code session files (PROTOCOLS "Session files on disk"): `<root>\projects\<folder name>\<session id>.jsonl`.
//!
//! The parser reads only the fields of the PROTOCOLS table: `sessionId`, `cwd`, `gitBranch`, `timestamp`, `isMeta`,
//! `isSidechain`, and `message` (`role`, `model`, and the text of `content`) of `user` and `assistant` lines. Every
//! other kind is known by name and skipped: its content (the API request, the attachments, the account ids, the hooks'
//! command lines) is never deserialized into anything the index keeps.

use std::collections::VecDeque;
use std::io::BufRead;

use serde::Deserialize;

use crate::model::HistoryTurn;

/// The kinds Claude Code 2.1.333 writes (T01). A line of another kind is counted and skipped.
const KNOWN: &[&str] = &[
    "user",
    "assistant",
    "ai-title",
    "last-prompt",
    "attachment",
    "system",
    "api-request",
    "api-request-blob",
    "api-request-shape",
    "session-owner",
    "queue-operation",
    "data-flow-records",
    "atis-latch",
    "derived-from",
];

/// The longest title, in characters: the first line of the first prompt is cut here.
const TITLE_CHARS: usize = 200;

/// The name Claude Code gives the folder of a conversation under `projects`: the full path of the folder it started
/// in, with every character that is not an ASCII letter or digit replaced by `-` (T01). It loses information, so it is
/// only ever a check: the folder of a conversation is the `cwd` of its first `user` line (CEO, 02/12/2026).
pub fn project_folder_name(folder: &str) -> String {
    folder.to_string() // RED stub (M25-T02)
}

/// What the index keeps of one conversation: the columns of `history_sessions` that the file fills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Acc {
    pub cli_session_id: String,
    pub folder: String,
    pub branch: Option<String>,
    pub model: Option<String>,
    pub title: String,
    pub first_prompt: String,
    pub last_text: String,
    pub messages: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// How the lines of one read went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Lines {
    /// Lines of a known kind.
    pub read: u32,
    /// Lines that are not JSON, have no `type`, or have a kind this parser does not know: counted, never fatal.
    pub unknown: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Parsed {
    pub acc: Acc,
    pub lines: Lines,
    /// Bytes of whole lines read. A last line without its `\n` is still being written: it is left for the next read.
    pub consumed: u64,
    /// The last `keep` turns, oldest first.
    pub turns: Vec<HistoryTurn>,
}

#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Turn {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "gitBranch")]
    git_branch: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "isMeta", default)]
    is_meta: bool,
    #[serde(rename = "isSidechain", default)]
    is_sidechain: bool,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    model: Option<String>,
    content: Option<serde_json::Value>,
}

/// Reads the whole lines of `reader` on top of `acc` (what earlier reads of the same file found), keeping the last
/// `keep` turns.
// RED stub (M25-T02): reads nothing yet.
pub(crate) fn read(_reader: impl BufRead, acc: Acc, _keep: usize) -> std::io::Result<Parsed> {
    Ok(Parsed {
        acc,
        ..Default::default()
    })
}

#[allow(dead_code)]
fn read_real(mut reader: impl BufRead, acc: Acc, keep: usize) -> std::io::Result<Parsed> {
    let mut parser = Parser {
        acc,
        lines: Lines::default(),
        turns: VecDeque::new(),
        keep,
    };
    let mut buf = Vec::new();
    let mut consumed = 0u64;
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 || buf.last() != Some(&b'\n') {
            break;
        }
        consumed += n as u64;
        let line = buf.trim_ascii();
        if !line.is_empty() {
            parser.line(line);
        }
    }
    Ok(Parsed {
        acc: parser.acc,
        lines: parser.lines,
        consumed,
        turns: parser.turns.into(),
    })
}

struct Parser {
    acc: Acc,
    lines: Lines,
    turns: VecDeque<HistoryTurn>,
    keep: usize,
}

impl Parser {
    fn line(&mut self, line: &[u8]) {
        let kind = match serde_json::from_slice::<Kind>(line) {
            Ok(Kind { kind: Some(kind) }) if KNOWN.contains(&kind.as_str()) => kind,
            _ => {
                self.lines.unknown += 1;
                return;
            }
        };
        self.lines.read += 1;
        if kind != "user" && kind != "assistant" {
            return;
        }
        // A user or assistant line that does not have the shape of the table is still of a known kind: it is read,
        // and nothing is taken from it.
        let Ok(turn) = serde_json::from_slice::<Turn>(line) else {
            return;
        };
        if turn.is_sidechain {
            return;
        }
        self.stamp(&turn);
        if kind == "user" {
            self.user(&turn);
        } else {
            self.assistant(&turn);
        }
    }

    /// What every turn line says about the conversation: its id, times and branch.
    fn stamp(&mut self, turn: &Turn) {
        if self.acc.cli_session_id.is_empty() {
            if let Some(id) = turn.session_id.as_deref().filter(|id| !id.is_empty()) {
                self.acc.cli_session_id = id.to_string();
            }
        }
        if let Some(at) = turn.timestamp.as_deref().filter(|at| !at.is_empty()) {
            if self.acc.created_at.is_empty() || at < self.acc.created_at.as_str() {
                self.acc.created_at = at.to_string();
            }
            if at > self.acc.updated_at.as_str() {
                self.acc.updated_at = at.to_string();
            }
        }
        if let Some(branch) = turn.git_branch.as_deref().filter(|b| !b.is_empty()) {
            self.acc.branch = Some(branch.to_string());
        }
    }

    fn user(&mut self, turn: &Turn) {
        // The folder of a conversation is the cwd of its first user line (CEO, 02/12/2026).
        if self.acc.folder.is_empty() {
            if let Some(cwd) = turn.cwd.as_deref().filter(|cwd| !cwd.is_empty()) {
                self.acc.folder = cwd.to_string();
            }
        }
        if turn.is_meta {
            return;
        }
        // A user line whose content is only tool results is not a prompt.
        let Some(text) = turn
            .message
            .as_ref()
            .and_then(|m| m.content.as_ref())
            .and_then(text_of)
        else {
            return;
        };
        if self.acc.first_prompt.is_empty() {
            self.acc.title = title_of(&text);
            self.acc.first_prompt = text.clone();
        }
        self.turn("user", text, turn);
    }

    fn assistant(&mut self, turn: &Turn) {
        let Some(message) = turn.message.as_ref() else {
            return;
        };
        if let Some(model) = message
            .model
            .as_deref()
            .filter(|m| !m.is_empty() && *m != "<synthetic>")
        {
            self.acc.model = Some(model.to_string());
        }
        if let Some(text) = message.content.as_ref().and_then(text_of) {
            self.turn("assistant", text, turn);
        }
    }

    fn turn(&mut self, role: &str, text: String, turn: &Turn) {
        self.acc.messages += 1;
        self.acc.last_text = text.clone();
        if self.keep == 0 {
            return;
        }
        if self.turns.len() == self.keep {
            self.turns.pop_front();
        }
        self.turns.push_back(HistoryTurn {
            role: role.into(),
            text,
            at: turn.timestamp.clone().unwrap_or_default(),
        });
    }
}

/// The text of a message: a string, or the `text` of its `text` blocks. `None` when it has no text (tool use, tool
/// results, images).
fn text_of(content: &serde_json::Value) -> Option<String> {
    let text = match content {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
            .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// The first line of the first prompt that has text, cut to `TITLE_CHARS`.
fn title_of(prompt: &str) -> String {
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    line.chars().take(TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/history/claude-session.jsonl"),
        )
        .unwrap()
    }

    // S-HI-1
    #[test]
    fn folder_name_rule_matches_what_the_cli_wrote() {
        assert_eq!(project_folder_name(r"C:\work\demo"), "C--work-demo");
        assert_eq!(
            project_folder_name(r"D:\agent-console-wt\m25.t02\.tmpXygDAL"),
            "D--agent-console-wt-m25-t02--tmpXygDAL"
        );
        // Đ (U+0110) and ứ (U+1EE9) are letters, but not ASCII ones.
        assert_eq!(
            project_folder_name("C:/Users/\u{110}\u{1ee9}c/x y"),
            "C--Users---c-x-y"
        );
    }

    // S-HI-1
    #[test]
    fn claude_fixture_parses_the_read_fields() {
        let parsed = read(&fixture()[..], Acc::default(), 3).unwrap();
        assert_eq!(parsed.lines.unknown, 0, "every kind of the fixture is known");
        assert_eq!(parsed.lines.read, 52);
        assert_eq!(parsed.consumed, fixture().len() as u64);
        let acc = parsed.acc;
        assert_eq!(acc.folder, r"C:\work\demo");
        assert_eq!(acc.branch.as_deref(), Some("main"));
        assert_eq!(acc.model.as_deref(), Some("claude-haiku-5-5"));
        assert_eq!(acc.title, "first prompt");
        assert_eq!(acc.first_prompt, "first prompt");
        assert_eq!(acc.last_text, "ok");
        assert_eq!(acc.messages, 4, "two prompts and two answers");
        assert_eq!(acc.created_at, "2026-12-01T20:59:48.509Z");
        assert_eq!(acc.updated_at, "2026-12-01T20:59:51.929Z");
        assert!(acc.cli_session_id.starts_with("b5dd48c2"));
        let roles: Vec<_> = parsed.turns.iter().map(|t| t.role.as_str()).collect();
        assert_eq!(roles, ["assistant", "user", "assistant"]);
    }

    // S-HI-6
    #[test]
    fn a_line_still_being_written_is_left_for_the_next_read() {
        let mut bytes = fixture();
        let whole = bytes.len() as u64;
        bytes.extend_from_slice(br#"{"type":"user","message":{"content":"half"#);
        let parsed = read(&bytes[..], Acc::default(), 0).unwrap();
        assert_eq!(parsed.consumed, whole);
        assert_eq!(parsed.acc.messages, 4);
    }

    // S-HI-1
    #[test]
    fn tool_results_and_meta_lines_are_not_prompts() {
        let lines = concat!(
            r#"{"type":"user","sessionId":"s","cwd":"C:\\a","timestamp":"2026-01-01T00:00:00Z","isMeta":true,"message":{"role":"user","content":"meta"}}"#,
            "\n",
            r#"{"type":"user","sessionId":"s","cwd":"C:\\b","timestamp":"2026-01-01T00:00:01Z","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}"#,
            "\n",
            r#"{"type":"user","sessionId":"s","cwd":"C:\\b","timestamp":"2026-01-01T00:00:02Z","message":{"role":"user","content":[{"type":"text","text":"\n  real prompt\nmore"}]}}"#,
            "\n",
        );
        let acc = read(lines.as_bytes(), Acc::default(), 0).unwrap().acc;
        assert_eq!(acc.folder, r"C:\a", "the folder is the first user line's cwd");
        assert_eq!(acc.title, "real prompt");
        assert_eq!(acc.messages, 1);
    }
}
