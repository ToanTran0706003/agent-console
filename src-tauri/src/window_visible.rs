use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Window};

pub struct WindowVisible(AtomicBool);

impl Default for WindowVisible {
    fn default() -> Self {
        Self(AtomicBool::new(true))
    }
}

pub fn next_visible(previous: bool, width: u32, height: u32, minimised: bool) -> Option<bool> {
    let visible = width > 0 && height > 0 && !minimised;
    (previous != visible).then_some(visible)
}

fn update_visible(state: &AtomicBool, visible: bool) -> bool {
    state.swap(visible, Ordering::Relaxed) != visible
}

/// Shares deduplication across resize, focus, and tray hooks.
pub fn set(app: &AppHandle, visible: bool) {
    let Some(state) = app.try_state::<WindowVisible>() else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if update_visible(&state.0, visible) {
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
    let previous = state.0.load(Ordering::Relaxed);
    if let Some(visible) = next_visible(previous, size.width, size.height, minimised || !shown) {
        set(window.app_handle(), visible);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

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
        let state = AtomicBool::new(true);
        for visible in [true, false, false, true, true, false] {
            let previous = state.load(Ordering::Relaxed);
            assert_eq!(update_visible(&state, visible), previous != visible);
            assert_eq!(state.load(Ordering::Relaxed), visible);
        }
    }
}
