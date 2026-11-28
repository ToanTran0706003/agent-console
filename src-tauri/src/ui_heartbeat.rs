use ac_core::model::Language;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::{notify::APP_NAME, quit, state, window_visible};

pub const PING_EVERY: Duration = Duration::from_secs(5);
pub const HANG_AFTER: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct UiHeartbeat {
    last_pong: Mutex<Option<Instant>>,
    asking: AtomicBool,
}

impl UiHeartbeat {
    pub fn pong(&self, _seq: u32, now: Instant) {
        *self.last_pong.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
    }

    fn restart_clock(&self, now: Instant) {
        self.pong(0, now);
        self.asking.store(false, Ordering::Release);
    }
}

pub fn hung(
    now: Instant,
    last_pong: Instant,
    visible_since: Option<Instant>,
    last_tick: Instant,
    asking: bool,
) -> bool {
    !asking
        && now.saturating_duration_since(last_tick) <= PING_EVERY * 3
        && now.saturating_duration_since(last_pong) >= HANG_AFTER
        && visible_since.is_some_and(|since| now.saturating_duration_since(since) >= HANG_AFTER)
}

pub fn start(app: AppHandle) {
    app.state::<UiHeartbeat>().restart_clock(Instant::now());
    std::thread::spawn(move || {
        let mut last_tick = Instant::now();
        let mut seq = 0u32;
        loop {
            std::thread::sleep(PING_EVERY);
            let Some(window) = app.get_webview_window("main") else {
                break;
            };
            let now = Instant::now();
            let heartbeat = app.state::<UiHeartbeat>();
            if now.saturating_duration_since(last_tick) > PING_EVERY * 3 {
                // Sleep resets silence without releasing an already-open dialog.
                heartbeat.pong(0, now);
            }
            let last_pong = heartbeat
                .last_pong
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or(now);
            let ask = !quit::gate(&app).is_quitting()
                && hung(
                    now,
                    last_pong,
                    window_visible::visible_since(&app),
                    last_tick,
                    heartbeat.asking.load(Ordering::Acquire),
                );
            last_tick = now;
            if window_visible::is_visible(&app) {
                seq = seq.wrapping_add(1);
                if let Err(error) = window.emit("ui-ping", seq) {
                    tracing::warn!("could not emit ui-ping: {error}");
                }
            }
            if ask
                && heartbeat
                    .asking
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                show_dialog(&app);
            }
        }
    });
}

fn dialog_words(language: Language) -> (&'static str, &'static str, &'static str, &'static str) {
    match language {
        Language::Vi => (
            APP_NAME,
            "Cửa sổ không phản hồi đã 30 giây. Các phiên vẫn chạy. Tải lại cửa sổ?",
            "Tải lại cửa sổ",
            "Chờ thêm",
        ),
        _ => (
            APP_NAME,
            "The window hasn't responded for 30 seconds. Your sessions keep running. Reload the window?",
            "Reload window",
            "Keep waiting",
        ),
    }
}

fn show_dialog(app: &AppHandle) {
    let language = state::core(app)
        .ok()
        .and_then(|core| core.settings.get().ok())
        .map(|settings| settings.language)
        .unwrap_or(Language::System)
        .resolved();
    let now = Instant::now();
    let heartbeat = app.state::<UiHeartbeat>();
    let last_pong = heartbeat
        .last_pong
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or(now);
    if quit::gate(app).is_quitting()
        || !hung(
            now,
            last_pong,
            window_visible::visible_since(app),
            now,
            false,
        )
    {
        app.state::<UiHeartbeat>().restart_clock(Instant::now());
        return;
    }
    let (title, message, reload, wait) = dialog_words(language);
    let answer_app = app.clone();
    tracing::warn!("ui-heartbeat: requesting hung-window dialog");
    // No parent: the hung webview must not own the system dialog.
    app.dialog()
        .message(message)
        .title(title)
        .buttons(MessageDialogButtons::OkCancelCustom(
            reload.into(),
            wait.into(),
        ))
        .show(move |reload| {
            if reload && !quit::gate(&answer_app).is_quitting() {
                if let Some(window) = answer_app.get_webview_window("main") {
                    if let Err(error) = window.reload() {
                        tracing::warn!("could not reload hung window: {error}");
                    }
                }
            }
            tracing::info!(reload, "ui-heartbeat: dialog answered");
            answer_app
                .state::<UiHeartbeat>()
                .restart_clock(Instant::now());
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    // S-RS-22
    #[test]
    fn dialog_words_match_plan_in_vi_and_en() {
        assert_eq!(
            dialog_words(Language::Vi),
            (
                "Termplex",
                "Cửa sổ không phản hồi đã 30 giây. Các phiên vẫn chạy. Tải lại cửa sổ?",
                "Tải lại cửa sổ",
                "Chờ thêm",
            )
        );
        assert_eq!(
            dialog_words(Language::En),
            (
                "Termplex",
                "The window hasn't responded for 30 seconds. Your sessions keep running. Reload the window?",
                "Reload window",
                "Keep waiting",
            )
        );
    }

    // S-RS-22
    #[test]
    fn hang_rule_table() {
        let start = Instant::now();
        let now = start + Duration::from_secs(31);
        for (label, pong, visible, tick, asking, expected) in [
            (
                "silent visible window",
                start,
                Some(start),
                now - PING_EVERY,
                false,
                true,
            ),
            (
                "recent pong",
                now - Duration::from_secs(4),
                Some(start),
                now - PING_EVERY,
                false,
                false,
            ),
            ("hidden", start, None, now - PING_EVERY, false, false),
            (
                "recently shown",
                start,
                Some(now - Duration::from_secs(10)),
                now - PING_EVERY,
                false,
                false,
            ),
            (
                "dialog open",
                start,
                Some(start),
                now - PING_EVERY,
                true,
                false,
            ),
            (
                "sleep gap",
                start,
                Some(start),
                now - Duration::from_secs(20),
                false,
                false,
            ),
            (
                "30s threshold",
                now - HANG_AFTER,
                Some(now - HANG_AFTER),
                now - PING_EVERY,
                false,
                true,
            ),
            (
                "not yet 30s",
                now - Duration::from_secs(29),
                Some(start),
                now - PING_EVERY,
                false,
                false,
            ),
            (
                "15s tick threshold",
                start,
                Some(start),
                now - PING_EVERY * 3,
                false,
                true,
            ),
            (
                "pong raced sampled time",
                now + Duration::from_millis(1),
                Some(start),
                now - PING_EVERY,
                false,
                false,
            ),
        ] {
            assert_eq!(hung(now, pong, visible, tick, asking), expected, "{label}");
        }
    }

    // S-RS-22
    #[test]
    fn pong_restarts_the_clock() {
        let heartbeat = UiHeartbeat::default();
        let start = Instant::now();
        heartbeat.pong(7, start);
        assert_eq!(*heartbeat.last_pong.lock().unwrap(), Some(start));
        let now = start + Duration::from_secs(31);
        heartbeat.pong(8, now - Duration::from_secs(4));
        assert!(!hung(
            now,
            heartbeat.last_pong.lock().unwrap().unwrap(),
            Some(start),
            now - PING_EVERY,
            false
        ));
    }

    // S-RS-22
    #[test]
    fn wait_restarts_the_clock_and_asks_again_later() {
        let heartbeat = UiHeartbeat::default();
        let start = Instant::now();
        *heartbeat.last_pong.lock().unwrap() = Some(start);
        heartbeat.asking.store(true, Ordering::Relaxed);
        let waited = start + HANG_AFTER;
        heartbeat.restart_clock(waited);
        assert!(!heartbeat.asking.load(Ordering::Relaxed));
        assert_eq!(*heartbeat.last_pong.lock().unwrap(), Some(waited));
        for (elapsed, expected) in [(29, false), (30, true)] {
            let now = waited + Duration::from_secs(elapsed);
            assert_eq!(
                hung(
                    now,
                    heartbeat.last_pong.lock().unwrap().unwrap(),
                    Some(start),
                    now - PING_EVERY,
                    false
                ),
                expected
            );
        }
    }
}
