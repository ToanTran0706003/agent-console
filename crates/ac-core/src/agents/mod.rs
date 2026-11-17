pub mod b64;
pub mod claude;
pub mod codex;
pub mod event;
#[cfg(any(test, feature = "testing"))]
pub mod fixtures;

use crate::{CoreError, Result};
use event::AgentEvent;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    Event(AgentEvent),
    PermissionAsk {
        request_id: String,
        tool: String,
        input: Value,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    Image {
        path: PathBuf,
        media_type: &'static str,
    },
    File {
        path: PathBuf,
    },
}

impl Attachment {
    pub fn from_path(p: &str) -> Result<Attachment> {
        let path = PathBuf::from(p);
        if !path.is_file() {
            return Err(CoreError::Invalid(format!("attachment is not a file: {p}")));
        }
        let path = std::path::absolute(path)?;
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let media_type = match extension.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            _ => return Ok(Attachment::File { path }),
        };
        Ok(Attachment::Image { path, media_type })
    }
}

pub fn ts_to_rfc3339(unix_secs: i64) -> String {
    chrono::DateTime::from_timestamp(unix_secs, 0)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

fn preview(content: &Value) -> String {
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<String>(),
        _ => String::new(),
    };
    text.chars().take(400).collect()
}
