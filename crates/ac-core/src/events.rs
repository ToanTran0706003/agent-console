/// One logical event in the ordered message of a window flush (S-RS-11).
#[derive(Debug, Clone, serde::Serialize, ts_rs::TS)]
#[ts(export)]
pub struct WindowEvent {
    pub name: String,
    #[ts(type = "unknown")]
    pub payload: serde_json::Value,
}
use std::sync::{Arc, Mutex, PoisonError};

use crate::model::{
    AgentCommand, AgentModel, LedgerBadge, Project, QueuedMessage, Session, Settings,
    TranscriptItem, UsageSnapshot,
};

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
    LostChanged,
    /// A terminal session rang its bell (S-NT-1, `notifications.5`), with the session as stored. Only the desktop
    /// notifier hears of it: it decides whether a toast is due, and nothing is sent to the window.
    TerminalBell(Session),
    /// Desktop-only notice, never emitted as a new IPC event.
    ResourceLimit {
        session: Session,
        rule: crate::hosts::watchdog::Rule,
    },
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
    DeliveryChanged {
        session_id: String,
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
    /// A terminal tab's shell ended (M27-T01b).
    TermEnded {
        tab_id: String,
        code: Option<i32>,
    },
    ModelsChanged {
        session_id: String,
        models: Vec<AgentModel>,
    },
    /// A team's queue, spawn requests or worker count changed (S-TEAM-8): the lead's whole view.
    TeamChanged(crate::team::TeamView),
    /// After a Claude switch, the running Claude terminals still on the old account, to ask about (S-AC-16).
    AccountSwitchAsk(SwitchAsk),
    AccountSwitchReview(SwitchReview),
}

/// Selection is unchanged until this single-use review is confirmed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SwitchReview {
    pub provider: crate::model::Provider,
    pub previous_id: Option<String>,
    pub target_id: Option<String>,
    pub review: SwitchAsk,
}

/// "Switched to <account>" (S-AC-16): one question per switch; a newer switch replaces it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SwitchAsk {
    pub id: String,
    /// The new choice; `None` is System default.
    pub account_label: Option<String>,
    pub sessions: Vec<SwitchAskSession>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SwitchAskSession {
    pub session_id: String,
    pub title: String,
    /// A restart continues its conversation; otherwise it starts a new one.
    pub resumes: bool,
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
            CoreEvent::LostChanged => "lost-changed",
            CoreEvent::TerminalBell(_) => "terminal-bell",
            CoreEvent::ResourceLimit { .. } => "resource-limit",
            CoreEvent::SessionRemoved { .. } => "session-removed",
            CoreEvent::TranscriptAppended { .. } => "transcript-appended",
            CoreEvent::AssistantDelta { .. } => "assistant-delta",
            CoreEvent::DeliveryChanged { .. } => "delivery-changed",
            CoreEvent::QueueChanged { .. } => "queue-changed",
            CoreEvent::CommandsChanged { .. } => "commands-changed",
            CoreEvent::TermEnded { .. } => "term-ended",
            CoreEvent::ModelsChanged { .. } => "models-changed",
            CoreEvent::TeamChanged(_) => "team-changed",
            CoreEvent::AccountSwitchReview(_) => "account-switch-review",
            CoreEvent::AccountSwitchAsk(_) => "account-switch-ask",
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
            CoreEvent::LostChanged => serde_json::Value::Null,
            CoreEvent::TerminalBell(s) => to_json(s),
            CoreEvent::ResourceLimit { session, rule } => {
                serde_json::json!({ "session": session, "rule": rule })
            }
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
            CoreEvent::DeliveryChanged { session_id } => {
                serde_json::json!({ "session_id": session_id })
            }
            CoreEvent::QueueChanged { session_id, items } => {
                serde_json::json!({ "session_id": session_id, "items": items })
            }
            CoreEvent::CommandsChanged {
                session_id,
                commands,
            } => serde_json::json!({ "session_id": session_id, "commands": commands }),
            CoreEvent::TermEnded { tab_id, code } => {
                serde_json::json!({ "tab_id": tab_id, "code": code })
            }
            CoreEvent::ModelsChanged { session_id, models } => {
                serde_json::json!({ "session_id": session_id, "models": models })
            }
            CoreEvent::TeamChanged(view) => to_json(view),
            CoreEvent::AccountSwitchReview(review) => to_json(review),
            CoreEvent::AccountSwitchAsk(ask) => to_json(ask),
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

    // S-TEAM-8
    #[test]
    fn team_changed_has_the_name_and_the_whole_view_as_payload() {
        let event = CoreEvent::TeamChanged(crate::team::TeamView {
            lead_id: "lead".into(),
            roster_state: crate::team::RosterState::Current,
            queued: vec![crate::team::QueuedWorker {
                queue_id: "q".into(),
                lead_id: "lead".into(),
                handle: "w2".into(),
                title: "Second".into(),
                agent: crate::model::AgentKind::Codex,
                edit: true,
                position: 1,
                reason: crate::admit::QueueReason::SessionLimit,
            }],
            spawn_requests: vec![],
            running: 1,
            per_session_limit: 4,
            tokens_used: 0,
            token_budget: 0,
            budget_custom: false,
            paused: false,
        });
        assert_eq!(event.name(), "team-changed");
        assert_eq!(
            event.payload(),
            serde_json::json!({
                "lead_id": "lead",
                "roster_state": "current",
                "queued": [{ "queue_id": "q", "lead_id": "lead", "handle": "w2", "title": "Second",
                    "agent": "codex", "edit": true, "position": 1, "reason": "session_limit" }],
                "spawn_requests": [], "running": 1, "per_session_limit": 4,
                "tokens_used": 0, "token_budget": 0, "budget_custom": false, "paused": false
            })
        );
    }
}
