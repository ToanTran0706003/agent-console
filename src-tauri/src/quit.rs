use std::sync::{mpsc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ac_core::RunningWork;
use tauri::{AppHandle, Emitter, Listener, Manager, Window};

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
        || (work.sessions == 0
            && work.terminals == 0
            && work.kept_local_terminals == 0
            && work.kept_remote_terminals == 0
            && !work.uncounted)
    {
        QuitAction::Exit
    } else {
        QuitAction::Ask(work)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum QuitRequest {
    Prepare(u64),
    Exit,
    Ignore,
}

#[derive(Default)]
enum QuitPhase {
    #[default]
    Idle,
    Preparing,
    Ready(RunningWork),
    Published(RunningWork),
    Exiting,
}

#[derive(Default)]
pub(crate) struct QuitGate {
    generation: u64,
    phase: QuitPhase,
    shutdown_started: bool,
}

impl QuitGate {
    pub(crate) fn is_quitting(&self) -> bool {
        !matches!(self.phase, QuitPhase::Idle)
    }

    fn request(&mut self, force: bool) -> QuitRequest {
        if matches!(self.phase, QuitPhase::Exiting) {
            QuitRequest::Ignore
        } else if force || matches!(self.phase, QuitPhase::Published(_)) {
            self.phase = QuitPhase::Exiting;
            QuitRequest::Exit
        } else if matches!(self.phase, QuitPhase::Idle) {
            self.generation += 1;
            self.phase = QuitPhase::Preparing;
            QuitRequest::Prepare(self.generation)
        } else {
            QuitRequest::Ignore
        }
    }

    fn is_preparing(&self, generation: u64) -> bool {
        self.generation == generation && matches!(self.phase, QuitPhase::Preparing)
    }

    fn finish_preparing(
        &mut self,
        generation: u64,
        confirm: Result<bool, String>,
        work: RunningWork,
    ) -> QuitAction {
        if !self.is_preparing(generation) {
            return QuitAction::Ignore;
        }
        let action = decide_quit(false, confirm, work, false);
        match &action {
            QuitAction::Exit => self.phase = QuitPhase::Exiting,
            QuitAction::Ask(work) => self.phase = QuitPhase::Ready(work.clone()),
            QuitAction::Ignore => {}
        }
        action
    }

    fn ready_work(&self, generation: u64) -> Option<RunningWork> {
        match &self.phase {
            QuitPhase::Ready(work) if self.generation == generation => Some(work.clone()),
            _ => None,
        }
    }

    fn finish_publishing(&mut self, generation: u64, emitted: bool) {
        if let Some(work) = self.ready_work(generation) {
            self.phase = if emitted {
                QuitPhase::Published(work)
            } else {
                QuitPhase::Idle
            };
        }
    }

    pub(crate) fn pending_work(&self) -> Option<RunningWork> {
        match &self.phase {
            QuitPhase::Published(work) => Some(work.clone()),
            _ => None,
        }
    }

    pub(crate) fn cancel(&mut self) {
        if !matches!(self.phase, QuitPhase::Exiting) {
            self.phase = QuitPhase::Idle;
        }
    }

    pub(crate) fn start_shutdown(&mut self) -> bool {
        self.phase = QuitPhase::Exiting;
        !std::mem::replace(&mut self.shutdown_started, true)
    }
}

pub(crate) fn gate(app: &AppHandle) -> MutexGuard<'_, QuitGate> {
    app.state::<Mutex<QuitGate>>()
        .inner()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

// ponytail: a tray Quit landing in the few ms while a close reads the tray setting is dropped if that close hides to
// the tray (the user clicks Quit again); track a queued quit in the gate if that ever shows up.
pub(crate) fn close(window: &Window) {
    let request = gate(window.app_handle()).request(false);
    if request == QuitRequest::Ignore {
        return;
    }
    let window = window.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let app = window.app_handle();
        let generation = match request {
            QuitRequest::Prepare(generation) => generation,
            QuitRequest::Exit => return shutdown_and_exit(app),
            QuitRequest::Ignore => return,
        };
        let Some(language) = tray::hides_on_close(&window) else {
            check_work(app, generation);
            return;
        };
        let owner = window.clone();
        if let Err(error) = app.run_on_main_thread(move || {
            let app = owner.app_handle();
            if !gate(app).is_preparing(generation) {
                return;
            }
            close_or_request(
                || match tray::hide(&owner, language) {
                    Ok(()) => {
                        let mut current = gate(app);
                        if current.is_preparing(generation) {
                            current.cancel();
                        }
                        true
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not hide to the tray");
                        false
                    }
                },
                || {
                    let app = app.clone();
                    tauri::async_runtime::spawn_blocking(move || check_work(&app, generation));
                },
            );
        }) {
            tracing::warn!(%error, "could not schedule hiding to the tray");
            check_work(app, generation);
        }
    });
}

fn close_or_request(hide: impl FnOnce() -> bool, request: impl FnOnce()) {
    if !hide() {
        request();
    }
}

pub(crate) fn request_quit(app: &AppHandle, force: bool) {
    let request = gate(app).request(force);
    if request == QuitRequest::Ignore {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || match request {
        QuitRequest::Prepare(generation) => check_work(&app, generation),
        QuitRequest::Exit => shutdown_and_exit(&app),
        QuitRequest::Ignore => {}
    });
}

fn check_work(app: &AppHandle, generation: u64) {
    if !gate(app).is_preparing(generation) {
        return;
    }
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
    let action = gate(app).finish_preparing(generation, confirm, work);
    match action {
        QuitAction::Ignore => {}
        QuitAction::Exit => shutdown_and_exit(app),
        QuitAction::Ask(_) => {
            let owner = app.clone();
            if let Err(error) = app.run_on_main_thread(move || publish(&owner, generation)) {
                gate(app).finish_publishing(generation, false);
                tracing::warn!(%error, "could not schedule quit request");
            }
        }
    }
}

fn publish(app: &AppHandle, generation: u64) {
    if gate(app).ready_work(generation).is_none() {
        return;
    }
    tray::show(app);
    // Showing the window can dispatch callbacks. Check the generation again before emitting.
    let work = gate(app).ready_work(generation);
    let Some(work) = work else { return };
    let result = app.emit("app://quit-requested", &work);
    gate(app).finish_publishing(generation, result.is_ok());
    if let Err(error) = result {
        tracing::warn!(%error, "could not emit quit request");
    }
}

const DRAFT_FLUSH_TIMEOUT: Duration = Duration::from_millis(1500);

fn await_draft_flush<C: FnOnce()>(
    timeout: Duration,
    publish: impl FnOnce(mpsc::SyncSender<()>) -> Option<C>,
) -> bool {
    let (acknowledge, confirmation) = mpsc::sync_channel(1);
    let Some(unlisten) = publish(acknowledge) else {
        return false;
    };
    let confirmed = confirmation.recv_timeout(timeout).is_ok();
    unlisten();
    confirmed
}

fn flush_renderer_drafts(app: &AppHandle) {
    let confirmed = await_draft_flush(DRAFT_FLUSH_TIMEOUT, |acknowledge| {
        let listener = app.listen("app://draft-flush-complete", move |_| {
            let _ = acknowledge.try_send(());
        });
        if let Err(error) = app.emit("app://draft-flush-requested", ()) {
            app.unlisten(listener);
            tracing::warn!(%error, "could not request composer draft flush");
            return None;
        }
        Some(move || app.unlisten(listener))
    });
    if !confirmed {
        tracing::warn!("composer draft flush did not confirm before quit");
    }
}

// ponytail: a Windows sign-out that arrives while this worker is shutting down finds shutdown started and does not
// wait for it; give session end a bounded wait on the worker if quits ever race sign-outs in practice.
fn shutdown_and_exit(app: &AppHandle) {
    // AppHandle::exit can exit directly if its event cannot be queued.
    flush_renderer_drafts(app);
    crate::shutdown(app);
    let owner = app.clone();
    if app.run_on_main_thread(move || owner.exit(0)).is_err() {
        app.exit(0);
    }
}

#[cfg(test)]
mod quit_tests {
    use super::*;

    #[test]
    fn m33_quit_waits_for_confirmed_draft_flush() {
        let cleaned = std::cell::Cell::new(false);
        assert!(await_draft_flush(
            std::time::Duration::from_millis(50),
            |ack: std::sync::mpsc::SyncSender<()>| {
                ack.send(()).unwrap();
                Some(|| cleaned.set(true))
            }
        ));
        assert!(cleaned.get());
    }

    #[test]
    fn m33_quit_continues_after_draft_flush_times_out() {
        let cleaned = &std::cell::Cell::new(false);
        assert!(!await_draft_flush(
            std::time::Duration::from_millis(5),
            |ack: std::sync::mpsc::SyncSender<()>| {
                Some(move || {
                    cleaned.set(true);
                    drop(ack);
                })
            }
        ));
        assert!(cleaned.get());
    }

    // S-RS-22
    #[test]
    fn ui_heartbeat_is_suppressed_in_each_quit_phase() {
        let mut gate = QuitGate::default();
        assert!(!gate.is_quitting());
        assert_eq!(gate.request(false), QuitRequest::Prepare(1));
        assert!(gate.is_quitting(), "Preparing");
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        assert_eq!(
            gate.finish_preparing(1, Ok(true), work.clone()),
            QuitAction::Ask(work)
        );
        assert!(gate.is_quitting(), "Ready");
        gate.finish_publishing(1, true);
        assert!(gate.is_quitting(), "Published");
        gate.cancel();
        assert!(!gate.is_quitting(), "cancel returns to Idle");
        assert_eq!(gate.request(true), QuitRequest::Exit);
        assert!(gate.is_quitting(), "Exiting");
        gate.cancel();
        assert!(gate.is_quitting(), "cancel cannot undo Exiting");
    }

    fn prepare_ask(gate: &mut QuitGate, work: RunningWork) -> u64 {
        let QuitRequest::Prepare(generation) = gate.request(false) else {
            panic!("expected a new quit request");
        };
        assert_eq!(
            gate.finish_preparing(generation, Ok(true), work.clone()),
            QuitAction::Ask(work)
        );
        generation
    }

    // S-SE-10
    #[test]
    fn quit_two_normal_requests_before_publish_ask_once_without_exiting() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };

        assert_eq!(gate.request(false), QuitRequest::Prepare(1));
        assert_eq!(gate.request(false), QuitRequest::Ignore);
        assert_eq!(
            gate.finish_preparing(1, Ok(true), work.clone()),
            QuitAction::Ask(work.clone())
        );
        assert_eq!(
            gate.request(false),
            QuitRequest::Ignore,
            "a normal request before publication joins the first request"
        );
        assert_eq!(gate.pending_work(), None);
        assert_eq!(gate.ready_work(1), Some(work.clone()));
        gate.finish_publishing(1, true);
        assert_eq!(gate.ready_work(1), None);
        assert_eq!(gate.pending_work(), Some(work));
    }

    // S-SE-10
    #[test]
    fn quit_two_force_requests_exit_exactly_once() {
        let mut gate = QuitGate::default();
        let exits = (0..2)
            .filter(|_| gate.request(true) == QuitRequest::Exit)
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
        assert_eq!(gate.request(false), QuitRequest::Prepare(1));
        assert_eq!(gate.request(true), QuitRequest::Exit);
        assert_eq!(gate.finish_preparing(1, Ok(true), work), QuitAction::Ignore);
    }

    // S-SE-10
    #[test]
    fn quit_ask_decided_before_exit_is_not_published_after_exit() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        let generation = prepare_ask(&mut gate, work);
        assert_eq!(gate.request(true), QuitRequest::Exit);
        assert_eq!(gate.ready_work(generation), None);
        gate.finish_publishing(generation, true);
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
        let cancelled = prepare_ask(&mut gate, work.clone());
        assert_eq!(gate.ready_work(cancelled), Some(work.clone()));
        gate.cancel();
        assert_eq!(gate.ready_work(cancelled), None);

        let generation = prepare_ask(&mut gate, work.clone());
        assert_eq!(gate.ready_work(cancelled), None);
        gate.finish_publishing(cancelled, true);
        assert_eq!(gate.pending_work(), None);
        assert_eq!(gate.ready_work(generation), Some(work.clone()));
        gate.finish_publishing(generation, true);
        assert_eq!(gate.pending_work(), Some(work));
    }

    // S-SE-10
    #[test]
    fn quit_shutdown_suppresses_requests_and_publication() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            uncounted: true,
            ..Default::default()
        };
        let generation = prepare_ask(&mut gate, work);
        assert!(gate.start_shutdown());
        gate.cancel();
        assert_eq!(gate.pending_work(), None);
        assert_eq!(gate.ready_work(generation), None);
        for force in [false, true] {
            assert_eq!(gate.request(force), QuitRequest::Ignore);
        }
    }

    // S-SE-10
    #[test]
    fn quit_second_request_exits() {
        let mut gate = QuitGate::default();
        let work = RunningWork {
            sessions: 1,
            ..Default::default()
        };
        let generation = prepare_ask(&mut gate, work.clone());
        gate.finish_publishing(generation, true);
        assert_eq!(gate.pending_work(), Some(work));
        assert_eq!(gate.request(false), QuitRequest::Exit);
        assert_eq!(gate.pending_work(), None);
    }

    // S-SE-10
    #[test]
    fn quit_confirmation_respects_setting_and_running_work() {
        let kept = RunningWork {
            kept_local_terminals: 2,
            ..Default::default()
        };
        assert_eq!(
            decide_quit(false, Ok(true), kept.clone(), false),
            QuitAction::Ask(kept)
        );
        let remote = RunningWork {
            kept_remote_terminals: 2,
            ..Default::default()
        };
        assert_eq!(
            decide_quit(false, Ok(false), remote.clone(), false),
            QuitAction::Exit
        );
        assert_eq!(
            decide_quit(false, Ok(true), remote.clone(), false),
            QuitAction::Ask(remote)
        );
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
            kept_local_terminals: 2,
            kept_remote_terminals: 2,
            uncounted: true,
        };
        for confirm in [Ok(false), Ok(true), Err("settings unavailable".into())] {
            assert_eq!(
                decide_quit(true, confirm, work.clone(), false),
                QuitAction::Exit
            );
        }
        let mut gate = QuitGate::default();
        prepare_ask(&mut gate, work);
        assert_eq!(gate.request(true), QuitRequest::Exit);
        assert_eq!(gate.pending_work(), None);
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
        let mut gate = QuitGate::default();
        let work = RunningWork {
            terminals: 1,
            ..Default::default()
        };
        let generation = prepare_ask(&mut gate, work.clone());
        gate.finish_publishing(generation, true);
        gate.cancel();
        assert_eq!(gate.pending_work(), None);

        let generation = prepare_ask(&mut gate, work.clone());
        gate.finish_publishing(generation, true);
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
