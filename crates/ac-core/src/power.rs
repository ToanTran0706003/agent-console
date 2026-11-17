use std::sync::{Arc, Mutex, PoisonError};

use crate::db::Db;
use crate::events::{CoreEvent, EventSink, NullSink};
use crate::model::KeepAwake;
use crate::settings::SettingsService;
use crate::Result;

pub fn should_hold(mode: KeepAwake, any_working: bool) -> bool {
    match mode {
        KeepAwake::On => true,
        KeepAwake::Off => false,
        KeepAwake::Auto => any_working,
    }
}

pub trait PowerBackend: Send {
    fn hold(&mut self, on: bool);
}

pub struct KeepAwakeGuard {
    backend: Box<dyn PowerBackend>,
    holding: bool,
}

impl KeepAwakeGuard {
    pub fn new(backend: Box<dyn PowerBackend>) -> Self {
        Self {
            backend,
            holding: false,
        }
    }

    pub fn set(&mut self, mode: KeepAwake, any_working: bool) {
        let on = should_hold(mode, any_working);
        if on != self.holding {
            self.backend.hold(on);
            self.holding = on;
        }
    }

    pub fn release(&mut self) {
        self.set(KeepAwake::Off, false);
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        self.release();
    }
}

pub struct NoopPower;

impl PowerBackend for NoopPower {
    fn hold(&mut self, _on: bool) {}
}

#[cfg(windows)]
pub struct Win32Power {
    sender: Option<std::sync::mpsc::Sender<bool>>,
    ack: std::sync::mpsc::Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
    #[cfg(test)]
    thread_ids: Arc<Mutex<Vec<std::thread::ThreadId>>>,
}

#[cfg(windows)]
impl Win32Power {
    pub fn new() -> Self {
        use std::sync::mpsc;
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
        };

        let (sender, receiver) = mpsc::channel();
        let (ack_sender, ack) = mpsc::channel();
        #[cfg(test)]
        let thread_ids = Arc::new(Mutex::new(Vec::new()));
        #[cfg(test)]
        let ids = thread_ids.clone();
        let thread = std::thread::spawn(move || {
            while let Ok(on) = receiver.recv() {
                #[cfg(test)]
                ids.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(std::thread::current().id());
                let flags = if on {
                    ES_CONTINUOUS | ES_SYSTEM_REQUIRED
                } else {
                    ES_CONTINUOUS
                };
                // SAFETY: this API has no pointer arguments. This dedicated
                // thread stays alive to own the per-thread execution state.
                if unsafe { SetThreadExecutionState(flags) } == 0 {
                    tracing::warn!("cannot update Windows execution state");
                }
                if ack_sender.send(()).is_err() {
                    break;
                }
            }
        });
        Self {
            sender: Some(sender),
            ack,
            thread: Some(thread),
            #[cfg(test)]
            thread_ids,
        }
    }

    #[cfg(test)]
    fn thread_ids_for_test(&self) -> Vec<std::thread::ThreadId> {
        self.thread_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(windows)]
impl Default for Win32Power {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl PowerBackend for Win32Power {
    fn hold(&mut self, on: bool) {
        if self
            .sender
            .as_ref()
            .is_some_and(|sender| sender.send(on).is_ok())
        {
            let _ = self.ack.recv();
        }
    }
}

#[cfg(windows)]
impl Drop for Win32Power {
    fn drop(&mut self) {
        self.hold(false);
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct PowerSink {
    inner: Arc<dyn EventSink>,
    power: Arc<Mutex<KeepAwakeGuard>>,
    db: Arc<Db>,
}

impl PowerSink {
    pub fn new(
        inner: Arc<dyn EventSink>,
        power: Arc<Mutex<KeepAwakeGuard>>,
        db: Arc<Db>,
    ) -> Result<Self> {
        let sink = Self { inner, power, db };
        sink.refresh(None)?;
        Ok(sink)
    }

    fn refresh(&self, mode: Option<KeepAwake>) -> Result<()> {
        // Serialize decisions so a delayed event cannot overwrite a newer
        // database state with an earlier any_working result.
        let mut power = self.power.lock().unwrap_or_else(PoisonError::into_inner);
        let mode = match mode {
            Some(mode) => mode,
            None => {
                SettingsService::new(self.db.clone(), Arc::new(NullSink))
                    .get()?
                    .keep_awake
            }
        };
        let any_working = self.db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE state = 'working')",
            [],
            |row| row.get(0),
        )?;
        power.set(mode, any_working);
        Ok(())
    }
}

impl EventSink for PowerSink {
    fn emit(&self, ev: CoreEvent) {
        let mode = match &ev {
            CoreEvent::SessionChanged(_) => Some(None),
            CoreEvent::SettingsChanged(s) => Some(Some(s.keep_awake)),
            _ => None,
        };
        self.inner.emit(ev);
        if let Some(mode) = mode {
            if let Err(error) = self.refresh(mode) {
                tracing::warn!(%error, "cannot update keep awake");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::events::{CoreEvent, EventSink, RecordingSink};
    use crate::model::{KeepAwake as Mode, Settings};
    use std::sync::{Arc, Mutex};

    // S-ST-2
    #[test]
    fn should_hold_rules() {
        assert!(should_hold(Mode::On, false));
        assert!(should_hold(Mode::On, true));
        assert!(!should_hold(Mode::Off, true));
        assert!(!should_hold(Mode::Off, false));
        assert!(should_hold(Mode::Auto, true));
        assert!(!should_hold(Mode::Auto, false));
    }

    struct Fake(Arc<Mutex<Vec<bool>>>);
    impl PowerBackend for Fake {
        fn hold(&mut self, on: bool) {
            self.0.lock().unwrap().push(on);
        }
    }

    // S-ST-2
    #[test]
    fn set_only_calls_backend_on_change() {
        let log = Arc::new(Mutex::new(vec![]));
        let mut k = KeepAwakeGuard::new(Box::new(Fake(log.clone())));
        k.set(Mode::Auto, true);
        k.set(Mode::Auto, true);
        k.set(Mode::Auto, false);
        k.set(Mode::Off, false);
        assert_eq!(*log.lock().unwrap(), vec![true, false]);
        k.set(Mode::On, false);
        k.release();
        k.release();
        assert_eq!(*log.lock().unwrap(), vec![true, false, true, false]);
    }

    #[cfg(windows)]
    #[test]
    fn win32_backend_calls_from_one_dedicated_thread() {
        let mut w = Win32Power::new();
        w.hold(true);
        w.hold(false);
        w.hold(true);
        let ids = w.thread_ids_for_test();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|id| *id == ids[0]));
        assert_ne!(ids[0], std::thread::current().id());
    }

    #[test]
    fn power_sink_holds_while_working() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        db.conn().execute_batch(
            "INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p','p','C:/p','folder','blue','now');
             INSERT INTO hosts(id, kind, name) VALUES ('local','local','PC');
             INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at)
             VALUES ('s1','p','local','s1','s1','claude','chat','working','now','now'),
                    ('s2','p','local','s2','s2','codex','chat','working','now','now');"
        ).unwrap();
        let log = Arc::new(Mutex::new(vec![]));
        let inner = RecordingSink::new();
        let power = Arc::new(Mutex::new(KeepAwakeGuard::new(Box::new(Fake(log.clone())))));
        let sink = PowerSink {
            inner: inner.clone(),
            power,
            db: db.clone(),
        };
        let emit = |id: &str| {
            let s = crate::db::sessions::get(&db.conn(), id).unwrap();
            sink.emit(CoreEvent::SessionChanged(s));
        };
        emit("s1");
        emit("s1");
        db.conn()
            .execute(
                "UPDATE sessions SET state = 'waiting_input' WHERE id = 's1'",
                [],
            )
            .unwrap();
        emit("s1");
        assert_eq!(*log.lock().unwrap(), vec![true]);
        db.conn()
            .execute(
                "UPDATE sessions SET state = 'needs_permission' WHERE id = 's2'",
                [],
            )
            .unwrap();
        emit("s2");
        assert_eq!(*log.lock().unwrap(), vec![true, false]);
        sink.emit(CoreEvent::SettingsChanged(Settings {
            keep_awake: Mode::On,
            ..Default::default()
        }));
        assert_eq!(*log.lock().unwrap(), vec![true, false, true]);
        sink.emit(CoreEvent::ProjectsChanged(vec![]));
        assert_eq!(*log.lock().unwrap(), vec![true, false, true]);
        sink.emit(CoreEvent::SettingsChanged(Settings {
            keep_awake: Mode::Off,
            ..Default::default()
        }));
        db.conn()
            .execute(
                "INSERT INTO settings(key,value_json) VALUES ('keep_awake','\"off\"')",
                [],
            )
            .unwrap();
        db.conn()
            .execute("UPDATE sessions SET state = 'working' WHERE id = 's1'", [])
            .unwrap();
        emit("s1");
        assert_eq!(*log.lock().unwrap(), vec![true, false, true, false]);
        assert_eq!(inner.events().len(), 8);
    }
}
