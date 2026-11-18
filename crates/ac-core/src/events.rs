use std::sync::{Arc, Mutex, PoisonError};

use crate::model::{
    AgentCommand, AgentModel, LedgerBadge, Project, QueuedMessage, Session, Settings,
    TranscriptItem, UsageSnapshot,
};
use crate::pgclient::model::DbHistoryEntry;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct DbAgentQueryEvent {
    /// Empty when the call has no saved connection.
    pub connection_id: String,
    pub entry: DbHistoryEntry,
    pub tool: String,
    pub tool_use_id: Option<String>,
}

/// Something the core tells the UI about. Each milestone adds its own variants
/// (ARCHITECTURE §6.2): settings, projects, sessions and persisted transcript items.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // The shared event contract requires SessionChanged(Session).
pub enum CoreEvent {
    LedgerChanged(LedgerBadge),
    SettingsChanged(Settings),
    UsageChanged(UsageSnapshot),
    ProjectsChanged(Vec<Project>),
    SessionChanged(Session),
    SessionRemoved {
        id: String,
    },
    TranscriptAppended {
        session_id: String,
        item: TranscriptItem,
    },
    AssistantDelta {
        session_id: String,
        id: String,
        delta: String,
    },
    QueueChanged {
        session_id: String,
        items: Vec<QueuedMessage>,
    },
    /// The slash commands the session's agent offers (S-CH-10): sent every time a new process reports them.
    CommandsChanged {
        session_id: String,
        commands: Vec<AgentCommand>,
    },
    /// A sign-in terminal (S-AC-7) ended: `code` is the exit code of the CLI, `None` when it was killed.
    LoginEnded {
        login_id: String,
        code: Option<i32>,
    },
    ModelsChanged {
        session_id: String,
        models: Vec<AgentModel>,
    },
    DbAgentQuery {
        connection_id: String,
        entry: DbHistoryEntry,
        tool: String,
        tool_use_id: Option<String>,
    },
}

impl CoreEvent {
    /// The event name the UI listens to (kebab-case).
    pub fn name(&self) -> &'static str {
        match self {
            CoreEvent::LedgerChanged(_) => "ledger-changed",
            CoreEvent::SettingsChanged(_) => "settings-changed",
            CoreEvent::UsageChanged(_) => "usage-changed",
            CoreEvent::ProjectsChanged(_) => "projects-changed",
            CoreEvent::SessionChanged(_) => "session-changed",
            CoreEvent::SessionRemoved { .. } => "session-removed",
            CoreEvent::TranscriptAppended { .. } => "transcript-appended",
            CoreEvent::AssistantDelta { .. } => "assistant-delta",
            CoreEvent::QueueChanged { .. } => "queue-changed",
            CoreEvent::CommandsChanged { .. } => "commands-changed",
            CoreEvent::LoginEnded { .. } => "login-ended",
            CoreEvent::ModelsChanged { .. } => "models-changed",
            CoreEvent::DbAgentQuery { .. } => "db://agent-query",
        }
    }

    /// The JSON the UI receives: the inner value of a tuple variant, the object of a struct variant.
    pub fn payload(&self) -> serde_json::Value {
        match self {
            CoreEvent::LedgerChanged(b) => to_json(b),
            CoreEvent::SettingsChanged(s) => to_json(s),
            CoreEvent::UsageChanged(s) => to_json(s),
            CoreEvent::ProjectsChanged(p) => to_json(p),
            CoreEvent::SessionChanged(s) => to_json(s),
            CoreEvent::SessionRemoved { id } => serde_json::json!({ "id": id }),
            CoreEvent::TranscriptAppended { session_id, item } => {
                serde_json::json!({ "session_id": session_id, "item": item })
            }
            CoreEvent::AssistantDelta {
                session_id,
                id,
                delta,
            } => {
                serde_json::json!({ "session_id": session_id, "id": id, "delta": delta })
            }
            CoreEvent::QueueChanged { session_id, items } => {
                serde_json::json!({ "session_id": session_id, "items": items })
            }
            CoreEvent::CommandsChanged {
                session_id,
                commands,
            } => serde_json::json!({ "session_id": session_id, "commands": commands }),
            CoreEvent::LoginEnded { login_id, code } => {
                serde_json::json!({ "login_id": login_id, "code": code })
            }
            CoreEvent::ModelsChanged { session_id, models } => {
                serde_json::json!({ "session_id": session_id, "models": models })
            }
            CoreEvent::DbAgentQuery {
                connection_id,
                entry,
                tool,
                tool_use_id,
            } => serde_json::json!({
                "connection_id": connection_id, "entry": entry, "tool": tool,
                "tool_use_id": tool_use_id
            }),
        }
    }
}

fn to_json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    // The core's payload types are plain data, so this cannot fail; null is only a safety net.
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

/// How the core pushes events out. The app implements it over Tauri events.
pub trait EventSink: Send + Sync {
    fn emit(&self, ev: CoreEvent);
}

/// Drops every event.
pub struct NullSink;

impl EventSink for NullSink {
    fn emit(&self, _ev: CoreEvent) {}
}

/// Keeps every event, for tests.
pub struct RecordingSink {
    events: Mutex<Vec<CoreEvent>>,
}

impl RecordingSink {
    pub fn new() -> Arc<RecordingSink> {
        Arc::new(RecordingSink {
            events: Mutex::new(Vec::new()),
        })
    }

    pub fn events(&self) -> Vec<CoreEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl EventSink for RecordingSink {
    fn emit(&self, ev: CoreEvent) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-AC-7
    #[test]
    fn login_ended_has_the_name_and_the_payload_the_ui_listens_to() {
        let event = CoreEvent::LoginEnded {
            login_id: "l".into(),
            code: Some(0),
        };
        assert_eq!(event.name(), "login-ended");
        assert_eq!(
            event.payload(),
            serde_json::json!({ "login_id": "l", "code": 0 })
        );
    }

    // S-CH-10
    #[test]
    fn commands_changed_has_the_name_and_the_payload_the_ui_listens_to() {
        let event = CoreEvent::CommandsChanged {
            session_id: "s".into(),
            commands: vec![AgentCommand {
                name: "compact".into(),
                description: "Free up context".into(),
                argument_hint: Some("<instructions>".into()),
                aliases: vec![],
            }],
        };
        assert_eq!(event.name(), "commands-changed");
        assert_eq!(
            event.payload(),
            serde_json::json!({ "session_id": "s", "commands": [
                { "name": "compact", "description": "Free up context", "argument_hint": "<instructions>", "aliases": [] }
            ] })
        );
    }
}
