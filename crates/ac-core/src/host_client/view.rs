use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use termplex_host::protocol::{Frame, Message};

use super::{expect_ok, unavailable, HostClient};
use crate::{
    error::ErrorCode,
    model::{HostViewAttach, HostViewEvent},
    CoreError, Result,
};

pub(crate) type ViewOutput = Box<dyn Fn(HostViewEvent) -> bool + Send>;
pub(crate) type ViewLost = Box<dyn FnOnce(HostViewAttach) + Send>;

#[derive(Clone, Default)]
pub(crate) struct HostViews(Arc<Mutex<Registry>>);

#[derive(Default)]
struct Registry {
    closed: bool,
    active: HashMap<(String, u64), Arc<View>>,
}

struct View {
    client: Arc<HostClient>,
    terminal: String,
    delivered: AtomicU64,
    acked: Mutex<u64>,
}

pub(crate) fn seq(value: &str) -> Result<u64> {
    value
        .parse::<u64>()
        .ok()
        .filter(|number| number.to_string() == value)
        .ok_or_else(|| CoreError::Invalid("invalid terminal sequence".into()))
}

impl HostViews {
    pub(crate) fn close(&self) {
        let mut views = self.0.lock().unwrap();
        views.closed = true;
        views.active.clear();
    }

    pub(crate) fn open(
        &self,
        key: &str,
        client: Arc<HostClient>,
        terminal: &str,
        from_seq: u64,
        on_data: ViewOutput,
        on_lost: ViewLost,
    ) -> Result<HostViewAttach> {
        let (id, packets) = client.subscribe(terminal, from_seq)?;
        let view = Arc::new(View {
            client,
            terminal: terminal.to_owned(),
            delivered: AtomicU64::new(from_seq.saturating_sub(1)),
            acked: Mutex::new(from_seq.saturating_sub(1)),
        });
        let key = (key.to_owned(), id);
        let mut views = self.0.lock().unwrap();
        if views.closed || views.active.contains_key(&key) {
            drop(views);
            let _ = view.client.unsubscribe(terminal, id);
            return Err(unavailable());
        }
        views.active.insert(key.clone(), view.clone());
        drop(views);

        let registry = self.clone();
        let worker_view = view.clone();
        let worker_key = key.clone();
        let spawn = std::thread::Builder::new()
            .name("terminal-host-view".into())
            .spawn(move || {
                let mut finished = false;
                for packet in packets {
                    if !registry.contains(&worker_key, &worker_view) {
                        return;
                    }
                    let Some(event) = worker_view.event(id, packet) else {
                        break;
                    };
                    let exit = matches!(event, HostViewEvent::Exit { .. });
                    if !on_data(event) {
                        break;
                    }
                    if exit {
                        finished = true;
                        break;
                    }
                }
                if registry.remove(&worker_key, &worker_view) {
                    let _ = worker_view.client.unsubscribe(&worker_view.terminal, id);
                    if !finished {
                        on_lost(HostViewAttach {
                            terminal: worker_view.terminal.clone(),
                            subscription: id.to_string(),
                        });
                    }
                }
            });
        if let Err(error) = spawn {
            self.remove(&key, &view);
            let _ = view.client.unsubscribe(terminal, id);
            return Err(error.into());
        }
        Ok(HostViewAttach {
            terminal: terminal.to_owned(),
            subscription: id.to_string(),
        })
    }

    pub(crate) fn ack(&self, key: &str, subscription: &str, parsed: &str) -> Result<()> {
        let id = seq(subscription)?;
        let parsed = seq(parsed)?;
        let key = (key.to_owned(), id);
        let view = self.0.lock().unwrap().active.get(&key).cloned();
        if let Some(view) = view {
            let mut acked = view.acked.lock().unwrap();
            if parsed > view.delivered.load(Ordering::Acquire) {
                return Err(CoreError::Invalid(
                    "acknowledgement exceeds delivered terminal output".into(),
                ));
            }
            if parsed > *acked && self.contains(&key, &view) {
                expect_ok(view.client.terminal(
                    &view.terminal,
                    Message::Ack {
                        subscription: id,
                        seq: parsed,
                    },
                    Vec::new(),
                )?)?;
                *acked = parsed;
            }
        }
        Ok(())
    }

    pub(crate) fn detach(&self, key: &str, subscription: &str) -> Result<()> {
        let id = seq(subscription)?;
        let view = self.0.lock().unwrap().active.remove(&(key.to_owned(), id));
        if let Some(view) = view {
            let _acked = view.acked.lock().unwrap();
            match view.client.unsubscribe(&view.terminal, id) {
                Err(error) if error.code() == ErrorCode::PtyNotFound || !view.client.active() => {}
                result => result?,
            }
        }
        Ok(())
    }

    fn contains(&self, key: &(String, u64), view: &Arc<View>) -> bool {
        self.0
            .lock()
            .unwrap()
            .active
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, view))
    }

    fn remove(&self, key: &(String, u64), view: &Arc<View>) -> bool {
        let mut views = self.0.lock().unwrap();
        if views
            .active
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, view))
        {
            views.active.remove(key);
            true
        } else {
            false
        }
    }
}

impl View {
    fn event(&self, id: u64, packet: Frame) -> Option<HostViewEvent> {
        if packet.header.terminal.as_deref() != Some(self.terminal.as_str()) {
            return None;
        }
        let terminal = self.terminal.clone();
        let sub = id.to_string();
        Some(match packet.header.message {
            Message::SnapshotBegin {
                subscription,
                from_seq,
                to_seq,
                bytes,
            } if subscription == id => HostViewEvent::SnapshotBegin {
                terminal,
                subscription: sub,
                from_seq: from_seq.to_string(),
                to_seq: to_seq.to_string(),
                bytes,
            },
            Message::SnapshotChunk { subscription, seq } if subscription == id => {
                self.delivered.fetch_max(seq, Ordering::Release);
                HostViewEvent::SnapshotChunk {
                    terminal,
                    subscription: sub,
                    seq: seq.to_string(),
                    bytes: packet.body,
                }
            }
            Message::SnapshotEnd {
                subscription,
                to_seq,
            } if subscription == id => HostViewEvent::SnapshotEnd {
                terminal,
                subscription: sub,
                to_seq: to_seq.to_string(),
            },
            Message::Output { subscription, seq } if subscription == id => {
                self.delivered.fetch_max(seq, Ordering::Release);
                HostViewEvent::Output {
                    terminal,
                    subscription: sub,
                    seq: seq.to_string(),
                    bytes: packet.body,
                }
            }
            Message::DataGap {
                subscription,
                from_seq,
                to_seq,
            } if subscription == id => HostViewEvent::DataGap {
                terminal,
                subscription: sub,
                from_seq: from_seq.to_string(),
                to_seq: to_seq.to_string(),
            },
            Message::Exit { subscription, exit } if subscription == id => HostViewEvent::Exit {
                terminal,
                subscription: sub,
                code: exit.code,
            },
            _ => return None,
        })
    }
}
