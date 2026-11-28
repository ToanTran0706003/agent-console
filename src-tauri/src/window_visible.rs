use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, Window};

pub struct WindowVisible(Mutex<Option<Instant>>);

impl Default for WindowVisible {
    fn default() -> Self {
        Self(Mutex::new(Some(Instant::now())))
    }
}

pub fn next_visible(previous: bool, width: u32, height: u32, minimised: bool) -> Option<bool> {
    let visible = width > 0 && height > 0 && !minimised;
    (previous != visible).then_some(visible)
}

pub fn is_visible(app: &AppHandle) -> bool {
    visible_since(app).is_some()
}

pub fn visible_since(app: &AppHandle) -> Option<Instant> {
    app.try_state::<WindowVisible>()
        .and_then(|state| recorded_since(&state))
}

fn recorded_since(state: &WindowVisible) -> Option<Instant> {
    *state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn record_visible(state: &WindowVisible, visible: bool, now: Instant) -> bool {
    let mut since = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let changed = since.is_some() != visible;
    if changed {
        *since = visible.then_some(now);
    }
    changed
}

/// Shares deduplication across resize, focus, and tray hooks.
pub fn set(app: &AppHandle, visible: bool) {
    let Some(state) = app.try_state::<WindowVisible>() else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if record_visible(&state, visible, Instant::now()) {
        tracing::debug!(visible, "window-visible");
        if let Err(e) = window.emit("window-visible", visible) {
            tracing::warn!("could not emit window-visible: {e}");
        }
    }
}

/// Focus loss alone is not hiding: query visibility, size, and minimisation.
pub fn sync(window: &Window) {
    let Some(state) = window.try_state::<WindowVisible>() else {
        return;
    };
    let (Ok(size), Ok(minimised), Ok(shown)) = (
        window.inner_size(),
        window.is_minimized(),
        window.is_visible(),
    ) else {
        return;
    };
    let previous = recorded_since(&state).is_some();
    if let Some(visible) = next_visible(previous, size.width, size.height, minimised || !shown) {
        set(window.app_handle(), visible);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-RS-22
    #[test]
    fn ui_heartbeat_hide_restore_between_ticks_restarts_clock() {
        let state = WindowVisible::default();
        let start = Instant::now();
        assert!(record_visible(&state, false, start));
        assert_eq!(recorded_since(&state), None);
        let restored = start + std::time::Duration::from_secs(1);
        assert!(record_visible(&state, true, restored));
        assert_eq!(recorded_since(&state), Some(restored));
        assert!(!record_visible(
            &state,
            true,
            restored + std::time::Duration::from_secs(1)
        ));
        assert_eq!(
            recorded_since(&state),
            Some(restored),
            "an unchanged visible signal must not postpone the clock"
        );
    }

    // S-BG-6, S-BG-8: visibility input for pausing when hidden, without a Tauri runtime.
    #[test]
    fn next_visible_emits_only_visibility_changes() {
        for (previous, width, height, minimised, expected) in [
            (true, 0, 0, false, Some(false)),
            (false, 800, 600, false, Some(true)),
            (true, 800, 600, false, None),
            (true, 800, 600, true, Some(false)),
            (false, 0, 0, false, None),
        ] {
            assert_eq!(next_visible(previous, width, height, minimised), expected);
        }
    }

    // S-BG-6, S-BG-8: resizing, focus and tray hooks must not repeat an unchanged state.
    #[test]
    fn dedup_updates_state_once_per_change() {
        let state = WindowVisible::default();
        for visible in [true, false, false, true, true, false] {
            let previous = recorded_since(&state).is_some();
            assert_eq!(
                record_visible(&state, visible, Instant::now()),
                previous != visible
            );
            assert_eq!(recorded_since(&state).is_some(), visible);
        }
    }
}
