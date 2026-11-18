use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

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

/// Text deltas on their way to the window, merged: one `assistant-delta` per message every `FLUSH` instead of one per
/// token. Each event is a message posted to the window's thread, and Windows queues at most 10 000 of them. Ten
/// sessions streaming unpaced posted 180 000 in two seconds (PERF.md soak); the events past the limit were dropped, and
/// so were IPC answers, after which no invoke ever answered again.
pub struct Coalescing {
    inner: Arc<dyn EventSink>,
    pending: Arc<(Mutex<Vec<Delta>>, Condvar)>,
}

struct Delta {
    session_id: String,
    id: String,
    text: String,
}

/// How long a delta may wait for the ones after it: about two frames.
const FLUSH: Duration = Duration::from_millis(30);

impl Coalescing {
    pub fn new(inner: Arc<dyn EventSink>) -> Coalescing {
        Coalescing::flushing_after(inner, FLUSH)
    }

    fn flushing_after(inner: Arc<dyn EventSink>, after: Duration) -> Coalescing {
        let pending = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let (window, shared) = (inner.clone(), pending.clone());
        // ponytail: one flusher thread for the app's life; it never exits, which only matters for tests
        std::thread::Builder::new()
            .name("delta-flush".into())
            .spawn(move || loop {
                let (list, woken) = &*shared;
                let waiting = list.lock().unwrap_or_else(PoisonError::into_inner);
                drop(
                    woken
                        .wait_while(waiting, |list| list.is_empty())
                        .unwrap_or_else(PoisonError::into_inner),
                );
                std::thread::sleep(after);
                flush(
                    &*window,
                    &mut list.lock().unwrap_or_else(PoisonError::into_inner),
                );
            })
            .expect("start the delta flusher");
        Coalescing { inner, pending }
    }
}

/// Sends what is pending. Called with the list locked, so nothing can be sent between it and the caller's next event.
fn flush(window: &dyn EventSink, pending: &mut Vec<Delta>) {
    for Delta {
        session_id,
        id,
        text,
    } in pending.drain(..)
    {
        window.emit(CoreEvent::AssistantDelta {
            session_id,
            id,
            delta: text,
        });
    }
}

impl EventSink for Coalescing {
    fn emit(&self, ev: CoreEvent) {
        let (list, woken) = &*self.pending;
        let mut pending = list.lock().unwrap_or_else(PoisonError::into_inner);
        match ev {
            CoreEvent::AssistantDelta {
                session_id,
                id,
                delta,
            } => match pending
                .iter_mut()
                .rev()
                .find(|d| d.session_id == session_id)
            {
                Some(last) if last.id == id => last.text.push_str(&delta),
                _ => {
                    pending.push(Delta {
                        session_id,
                        id,
                        text: delta,
                    });
                    woken.notify_one();
                }
            },
            // The text streamed so far goes first: the transcript item that ends a draft must not arrive before it.
            other => {
                flush(&*self.inner, &mut pending);
                self.inner.emit(other);
            }
        }
    }
}

/// The sink the core is opened with: events go to the window, and a session that now needs the user also gets a toast.
pub fn event_sink(app: &AppHandle, notifier: Arc<Notifier>) -> Arc<dyn EventSink> {
    let window = Arc::new(Coalescing::new(Arc::new(TauriSink(app.clone()))));
    Arc::new(NotifyingSink::new(window, notifier, app.clone()))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use ac_core::events::RecordingSink;

    use super::*;

    fn delta(session_id: &str, id: &str, text: &str) -> CoreEvent {
        CoreEvent::AssistantDelta {
            session_id: session_id.into(),
            id: id.into(),
            delta: text.into(),
        }
    }

    fn deltas(events: &[CoreEvent]) -> Vec<(String, String, String)> {
        events
            .iter()
            .filter_map(|ev| match ev {
                CoreEvent::AssistantDelta {
                    session_id,
                    id,
                    delta,
                } => Some((session_id.clone(), id.clone(), delta.clone())),
                _ => None,
            })
            .collect()
    }

    // PERF.md soak: each event is a message posted to the window's thread, which queues at most 10 000.
    #[test]
    fn a_message_streamed_token_by_token_reaches_the_window_merged_and_before_what_ends_it() {
        let window = RecordingSink::new();
        // no timed flush during the loop, however slow the machine: only the other event sends the deltas
        let sink = Coalescing::flushing_after(window.clone(), Duration::from_secs(60));
        for _ in 0..1000 {
            sink.emit(delta("a", "m1", "x"));
            sink.emit(delta("b", "m1", "y"));
        }
        sink.emit(CoreEvent::SessionRemoved { id: "a".into() });
        let events = window.events();
        assert_eq!(
            events.len(),
            3,
            "{} events for 2 000 deltas and one other event",
            events.len()
        );
        assert_eq!(
            deltas(&events),
            vec![
                ("a".into(), "m1".into(), "x".repeat(1000)),
                ("b".into(), "m1".into(), "y".repeat(1000)),
            ]
        );
        assert!(matches!(events[2], CoreEvent::SessionRemoved { .. }));
    }

    #[test]
    fn a_new_message_starts_a_new_delta_and_a_lone_delta_is_not_held_back() {
        let window = RecordingSink::new();
        let sink = Coalescing::new(window.clone());
        sink.emit(delta("a", "m1", "x"));
        sink.emit(delta("a", "m2", "y"));
        sink.emit(delta("a", "m2", "z"));
        let start = Instant::now();
        while deltas(&window.events()).len() < 2 {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "{:?}",
                window.events()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            deltas(&window.events()),
            vec![
                ("a".into(), "m1".into(), "x".into()),
                ("a".into(), "m2".into(), "yz".into()),
            ]
        );
    }
}
