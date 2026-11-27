//! S-HD-4: an agent event is stored with bounded text, so one large tool input or diff cannot grow the database
//! without end. The Changes view reads diffs from git, not from here, so it still shows them whole.

use serde_json::Value;

use super::event::AgentEvent;
use crate::model::TranscriptItem;

/// Bytes kept of each JSON string inside a tool's input.
pub const MAX_STORED_VALUE: usize = 64 * 1024;
/// Bytes kept of a file change's diff.
pub const MAX_STORED_DIFF: usize = 512 * 1024;
/// Bytes of each string of a `ToolStarted` input that go to the window (S-RS-2); the stored row keeps up to
/// `MAX_STORED_VALUE`, and `transcript_item` reads it.
pub const IPC_VALUE_HEAD: usize = 8 * 1024;
/// Bytes of a `FileChanged` diff that go to the window (S-RS-2); the stored row keeps up to `MAX_STORED_DIFF`.
pub const IPC_DIFF_HEAD: usize = 32 * 1024;

/// `s` cut to at most `max` bytes at a character boundary, then `… [+N]` with N the characters left out.
pub fn cap_text(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut cut = max;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}… [+{}]", &s[..cut], s[cut..].chars().count())
}

/// `v` with every string value capped by [`cap_text`]; keys, numbers and the shape stay as they are.
pub fn cap_json(v: &Value, max: usize) -> Value {
    match v {
        Value::String(text) => Value::String(cap_text(text, max)),
        Value::Array(items) => Value::Array(items.iter().map(|item| cap_json(item, max)).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), cap_json(value, max)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The row as the window gets it (S-RS-2): a tool's input and a file change's diff cut to their heads, the rest
/// unchanged. `PermissionRequested` is never cut: the user approves what the card shows.
pub fn ipc_item(item: &TranscriptItem) -> TranscriptItem {
    TranscriptItem {
        seq: item.seq,
        at: item.at.clone(),
        event: cap_to(item.event.clone(), IPC_VALUE_HEAD, IPC_DIFF_HEAD),
    }
}

/// The event as it is stored and shown: a tool's input and a file change's diff are capped, the rest is unchanged.
pub fn cap_event(event: AgentEvent) -> AgentEvent {
    cap_to(event, MAX_STORED_VALUE, MAX_STORED_DIFF)
}

fn cap_to(event: AgentEvent, value_max: usize, diff_max: usize) -> AgentEvent {
    match event {
        AgentEvent::ToolStarted { id, name, input } => AgentEvent::ToolStarted {
            id,
            name,
            input: cap_json(&input, value_max),
        },
        AgentEvent::FileChanged {
            id,
            path,
            kind,
            diff,
        } => AgentEvent::FileChanged {
            id,
            path,
            kind,
            diff: diff.map(|diff| cap_text(&diff, diff_max)),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-HD-4
    #[test]
    fn small_values_unchanged() {
        assert_eq!(cap_text("héllo", 64), "héllo");
        let input = json!({"file_path": "a.rs", "n": 3, "list": ["x", {"y": true}]});
        assert_eq!(cap_json(&input, 64), input);
    }

    // S-HD-4
    #[test]
    fn cap_text_keeps_char_boundary() {
        // "ấ" is 3 bytes; a cut at 4 bytes would split the second one.
        assert_eq!(cap_text("ấấấ", 4), "ấ… [+2]");
        // An emoji is 4 bytes.
        assert_eq!(cap_text("a😀b", 3), "a… [+2]");
        assert_eq!(cap_text("abcdef", 3), "abc… [+3]");
    }

    // S-HD-4
    #[test]
    fn cap_json_keeps_structure() {
        let long = "x".repeat(10);
        let input = json!({"content": long, "nested": {"edits": [{"old": long, "keep": 1}]}});
        assert_eq!(
            cap_json(&input, 4),
            json!({"content": "xxxx… [+6]", "nested": {"edits": [{"old": "xxxx… [+6]", "keep": 1}]}})
        );
    }

    // S-HD-4
    #[test]
    fn tool_input_and_diff_are_capped() {
        let big = "y".repeat(MAX_STORED_VALUE + 10);
        let AgentEvent::ToolStarted { input, name, .. } = cap_event(AgentEvent::ToolStarted {
            id: "t".into(),
            name: "Write".into(),
            input: json!({"file_path": "big.txt", "content": big}),
        }) else {
            panic!("kind changed")
        };
        assert_eq!(name, "Write");
        assert_eq!(input["file_path"], "big.txt");
        assert!(input["content"].as_str().unwrap().ends_with("… [+10]"));
        let diff = "+line\n".repeat(MAX_STORED_DIFF / 6 + 100);
        let AgentEvent::FileChanged {
            diff: Some(kept),
            path,
            ..
        } = cap_event(AgentEvent::FileChanged {
            id: "f".into(),
            path: "big.txt".into(),
            kind: "update".into(),
            diff: Some(diff.clone()),
        })
        else {
            panic!("kind changed")
        };
        assert_eq!(path, "big.txt");
        assert!(
            kept.len() < diff.len() && kept.len() <= MAX_STORED_DIFF + 16,
            "{}",
            kept.len()
        );
        assert!(kept.ends_with(&format!("… [+{}]", diff.len() - MAX_STORED_DIFF)));
    }
}
