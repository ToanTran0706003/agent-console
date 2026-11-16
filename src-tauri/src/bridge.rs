use ac_core::events::{CoreEvent, EventSink};
use tauri::{AppHandle, Emitter};

/// Forwards core events to the window as Tauri events (names and payloads: ARCHITECTURE §6.2).
pub struct TauriSink(pub AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, ev: CoreEvent) {
        if let Err(e) = self.0.emit(ev.name(), ev.payload()) {
            tracing::warn!("could not emit {}: {e}", ev.name());
        }
    }
}
