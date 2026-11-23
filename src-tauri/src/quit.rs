use std::sync::{Mutex, MutexGuard, PoisonError};

use ac_core::RunningWork;
use tauri::{AppHandle, Emitter, Manager, Window};

use crate::{state, tray};

#[derive(Debug, PartialEq, Eq)]
enum QuitAction {
    Exit,
    Ask(RunningWork),
    Ignore,
}

fn decide_quit(
    force: bool,
    confirm_setting: Result<bool, String>,
    work: RunningWork,
    shutting_down: bool,
) -> QuitAction {
    if shutting_down {
        QuitAction::Ignore
    } else if force
        || !confirm_setting.unwrap_or(true)
        || (work.sessions == 0 && work.terminals == 0 && !work.uncounted)
    {
        QuitAction::Exit
    } else {
        QuitAction::Ask(work)
    }
}

#[derive(Default)]
pub(crate) struct QuitGate {
    generation: u64,
    pending: Option<RunningWork>,
    exiting: bool,
    shutdown_started: bool,
}

impl QuitGate {
    fn request(
        &mut self,
        force: bool,
        confirm: Result<bool, String>,
        work: RunningWork,
    ) -> QuitAction {
        let action = decide_quit(force || self.pending.is_some(), confirm, work, self.exiting);
        match &action {
            QuitAction::Exit => self.begin_exit(),
            QuitAction::Ask(work) => {
                self.generation += 1;
                self.pending = Some(work.clone());
            }
            QuitAction::Ignore => {}
        }
        action
    }

    pub(crate) fn pending_work(&self) -> Option<RunningWork> {
        self.pending.clone()
    }

    pub(crate) fn cancel(&mut self) {
        self.pending = None;
    }

    fn begin_exit(&mut self) {
        self.exiting = true;
        self.pending = None;
    }

    pub(crate) fn start_shutdown(&mut self) -> bool {
        self.begin_exit();
        !std::mem::replace(&mut self.shutdown_started, true)
    }

    // Hold the gate through publication so cancel or exit cannot overtake it.
    fn publish(&self, generation: u64, emit: impl FnOnce(&RunningWork)) {
        if !self.exiting && self.generation == generation {
            if let Some(work) = &self.pending {
                emit(work);
            }
        }
    }
}

pub(crate) fn gate(app: &AppHandle) -> MutexGuard<'_, QuitGate> {
    app.state::<Mutex<QuitGate>>()
        .inner()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn close(window: &Window) {
    close_or_request(
        || {
            if !tray::hides_on_close(window) {
                return false;
            }
            match tray::hide(window) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, "could not hide to the tray");
                    false
                }
            }
        },
        || request_quit(window.app_handle(), false),
    );
}

fn close_or_request(hide: impl FnOnce() -> bool, request: impl FnOnce()) {
    if !hide() {
        request();
    }
}

pub(crate) fn request_quit(app: &AppHandle, force: bool) {
    let immediate = {
        let mut current = gate(app);
        // A force or repeated request can proceed while another request is reading work.
        (current.exiting || force || current.pending.is_some())
            .then(|| current.request(force, Ok(true), RunningWork::default()))
    };
    if let Some(action) = immediate {
        if action == QuitAction::Exit {
            exit(app);
        }
        return;
    }

    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (confirm, work) = match app.try_state::<state::AppState>() {
            Some(state) => (
                state
                    .core
                    .settings
                    .get()
                    .map(|settings| settings.general.confirm_close_running)
                    .map_err(|error| error.to_string()),
                state.core.running_work(),
            ),
            None => (Ok(true), RunningWork::default()),
        };
        let (action, generation) = {
            let mut current = gate(&app);
            let action = current.request(false, confirm, work);
            (action, current.generation)
        };
        match action {
            QuitAction::Ignore => {}
            QuitAction::Exit => exit(&app),
            QuitAction::Ask(_) => {
                let owner = app.clone();
                // Tray and window operations use the event loop. Acquire the gate there
                // so shutdown on that thread cannot deadlock waiting for publication.
                if let Err(error) = app.run_on_main_thread(move || {
                    gate(&owner).publish(generation, |work| {
                        tray::show(&owner);
                        if let Err(error) = owner.emit("app://quit-requested", work) {
                            tracing::warn!(%error, "could not emit quit request");
                        }
                    });
                }) {
                    tracing::warn!(%error, "could not schedule quit request");
                }
            }
        }
    });
}

fn exit(app: &AppHandle) {
    let owner = app.clone();
    // Run shutdown before AppHandle::exit, which can exit directly if its event cannot be queued.
    if app
        .run_on_main_thread(move || {
            crate::shutdown(&owner);
            owner.exit(0);
        })
        .is_err()
    {
        crate::shutdown(app);
        app.exit(0);
    }
}

#[cfg(test)]
mod quit_tests {
    use super::*;

    // S-SE-10
    #[test]
    fn quit_two_force_requests_exit_exactly_once() {
        let mut gate = QuitGate::default();
        let exits = (0..2)
            .filter(|_| gate.request(true, Ok(true), Default::default()) == QuitAction::Exit)
            .count();
        assert_eq!(exits, 1);
        assert!(gate.start_shutdown());
        assert!(!gate.start_shutdown());
    }

    // S-SE-10
    #[test]
    fn quit_request_finishing_work_read_after_exit_does_nothing() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        assert_eq!(
            gate.request(true, Ok(true), Default::default()),
            QuitAction::Exit
        );
        let late = gate.request(false, Ok(true), work);
        assert!(!matches!(late, QuitAction::Ask(_) | QuitAction::Exit));
    }

    // S-SE-10
    #[test]
    fn quit_ask_decided_before_exit_is_not_published_after_exit() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work)
        );
        let generation = gate.generation;
        assert_eq!(
            gate.request(true, Ok(true), Default::default()),
            QuitAction::Exit
        );
        let mut emitted = 0;
        gate.publish(generation, |_| emitted += 1);
        assert_eq!(emitted, 0);
        assert_eq!(gate.pending_work(), None);
    }

    // S-SE-10
    #[test]
    fn quit_cancel_drops_stale_publish_even_after_new_ask() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            terminals: 1,
            ..Default::default()
        };
        gate.request(false, Ok(true), work.clone());
        let cancelled = gate.generation;
        assert_eq!(gate.pending_work(), Some(work.clone()));
        gate.cancel();
        assert_eq!(gate.pending_work(), None);
        let mut emitted = Vec::new();
        gate.publish(cancelled, |work| emitted.push(work.clone()));
        assert!(emitted.is_empty());
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        gate.publish(cancelled, |work| emitted.push(work.clone()));
        assert!(emitted.is_empty());
        gate.publish(gate.generation, |work| emitted.push(work.clone()));
        assert_eq!(emitted, vec![work]);
    }

    // S-SE-10
    #[test]
    fn quit_shutdown_suppresses_requests_and_publication() {
        let mut gate = QuitGate::default();
        gate.request(
            false,
            Ok(true),
            RunningWork {
                uncounted: true,
                ..Default::default()
            },
        );
        let generation = gate.generation;
        assert!(gate.start_shutdown());
        gate.cancel();
        assert_eq!(gate.pending_work(), None);
        gate.publish(generation, |_| panic!("published after shutdown"));
        for force in [false, true] {
            assert_eq!(
                gate.request(force, Ok(true), Default::default()),
                QuitAction::Ignore
            );
        }
    }

    // S-SE-10
    #[test]
    fn quit_second_request_exits() {
        let work = RunningWork {
            sessions: 1,
            terminals: 0,
            ..Default::default()
        };
        let mut gate = QuitGate::default();
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        assert_eq!(gate.pending_work(), Some(work.clone()));
        assert_eq!(
            gate.request(false, Err("settings unavailable".into()), work),
            QuitAction::Exit
        );
        assert_eq!(gate.pending, None);
    }

    // S-SE-10
    #[test]
    fn quit_confirmation_respects_setting_and_running_work() {
        for sessions in [0, 1, 2] {
            for terminals in [0, 1, 2] {
                let work = RunningWork {
                    sessions,
                    terminals,
                    ..Default::default()
                };
                assert_eq!(
                    decide_quit(false, Ok(false), work.clone(), false),
                    QuitAction::Exit
                );
                let expected = if sessions > 0 || terminals > 0 {
                    QuitAction::Ask(work.clone())
                } else {
                    QuitAction::Exit
                };
                assert_eq!(decide_quit(false, Ok(true), work, false), expected);
            }
        }
    }

    // S-SE-10
    #[test]
    fn quit_force_always_exits() {
        let work = RunningWork {
            sessions: 1,
            terminals: 2,
            uncounted: true,
        };
        for confirm in [Ok(false), Ok(true), Err("settings unavailable".into())] {
            assert_eq!(
                decide_quit(true, confirm, work.clone(), false),
                QuitAction::Exit
            );
        }
        let mut gate = QuitGate::default();
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        assert_eq!(gate.request(true, Ok(true), work), QuitAction::Exit);
        assert_eq!(gate.pending, None);
    }

    // S-SE-10
    #[test]
    fn quit_settings_error_asks_when_work_may_be_running() {
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        assert_eq!(
            decide_quit(
                false,
                Err("settings unavailable".into()),
                work.clone(),
                false
            ),
            QuitAction::Ask(work)
        );
        assert_eq!(
            decide_quit(
                false,
                Err("settings unavailable".into()),
                Default::default(),
                false
            ),
            QuitAction::Exit
        );
    }

    // S-SE-10
    #[test]
    fn quit_uncounted_work_asks_unless_setting_off() {
        let work = RunningWork {
            uncounted: true,
            ..Default::default()
        };
        assert_eq!(
            decide_quit(false, Ok(true), work.clone(), false),
            QuitAction::Ask(work.clone())
        );
        assert_eq!(decide_quit(false, Ok(false), work, false), QuitAction::Exit);
    }

    // S-SE-10
    #[test]
    fn quit_cancel_then_request_asks_again() {
        let work = RunningWork {
            terminals: 1,
            ..Default::default()
        };
        let mut gate = QuitGate::default();
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        gate.cancel();
        assert_eq!(gate.pending, None);
        assert_eq!(
            gate.request(false, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        assert_eq!(gate.pending_work(), Some(work));
    }

    // S-SE-10
    #[test]
    fn close_hides_to_tray_without_asking() {
        let mut hides = 0;
        let mut requests = 0;
        close_or_request(
            || {
                hides += 1;
                true
            },
            || requests += 1,
        );
        assert_eq!((hides, requests), (1, 0));
        close_or_request(|| false, || requests += 1);
        assert_eq!(requests, 1);
    }
}
