use std::sync::Arc;

use ac_core::events::{CoreEvent, EventSink};
use tauri::{AppHandle, Emitter};

use crate::notify::{Notifier, NotifyingSink};

/// Forwards core events to the window as Tauri events (names and payloads: ARCHITECTURE §6.2).
pub struct TauriSink(pub AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, ev: CoreEvent) {
        if let Err(e) = self.0.emit(ev.name(), ev.payload()) {
            tracing::warn!("could not emit {}: {e}", ev.name());
        }
    }
}

/// The sink the core is opened with: events go to the window, and a session that now needs the user also gets a toast.
pub fn event_sink(app: &AppHandle, notifier: Arc<Notifier>) -> Arc<dyn EventSink> {
    let window = Arc::new(TauriSink(app.clone()));
    Arc::new(NotifyingSink::new(window, notifier, app.clone()))
}
