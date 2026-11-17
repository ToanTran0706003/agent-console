use std::sync::{Arc, Mutex, PoisonError};

use crate::model::{Project, Settings};

/// Something the core tells the UI about. Each milestone adds its own variants
/// (ARCHITECTURE §6.2): M0 the settings one, M1 the project list.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    SettingsChanged(Settings),
    ProjectsChanged(Vec<Project>),
}

impl CoreEvent {
    /// The event name the UI listens to (kebab-case).
    pub fn name(&self) -> &'static str {
        match self {
            CoreEvent::SettingsChanged(_) => "settings-changed",
            CoreEvent::ProjectsChanged(_) => "projects-changed",
        }
    }

    /// The JSON the UI receives: the inner value of a tuple variant, the object of a struct variant.
    pub fn payload(&self) -> serde_json::Value {
        match self {
            CoreEvent::SettingsChanged(s) => to_json(s),
            CoreEvent::ProjectsChanged(p) => to_json(p),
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
