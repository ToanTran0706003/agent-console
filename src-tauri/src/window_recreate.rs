//! S-RS-22: what "Tải lại cửa sổ" does. `window.reload()` is the native `ICoreWebView2::Reload()`, which cannot
//! commit a navigation in a renderer stuck in JavaScript (M22-T03 AC8), so the main window is destroyed and built
//! again from its configuration, at the place it was. Sessions and PTYs belong to the core and are not touched.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder,
};

use crate::window_visible;

/// True while the main window is being rebuilt: the run hook must not treat the gap as "the last window closed".
#[derive(Default)]
pub struct Recreating(AtomicBool);

impl Recreating {
    pub fn set(&self, value: bool) {
        self.0.store(value, Ordering::SeqCst);
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Destroying the only window raises `ExitRequested` without an exit code; it is refused while the window is being
/// rebuilt. A request with a code is an explicit quit (`AppHandle::exit`) and always goes through.
pub fn exit_blocked(recreating: bool, code: Option<i32>) -> bool {
    recreating && code.is_none()
}

/// Clears [`Recreating`] when it goes out of scope, even when the rebuild panics.
pub struct RecreatingGuard<'a>(&'a Recreating);

impl<'a> RecreatingGuard<'a> {
    pub fn new(flag: &'a Recreating) -> Self {
        flag.set(true);
        Self(flag)
    }
}

impl Drop for RecreatingGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// The main window as it was, in physical pixels: the outer position (what `set_position` takes) and the inner size
/// (what `set_size` takes; the outer size would add the shadow border of an undecorated window again on every reload).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// Where the new window goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Whatever the configured window says (nothing was saved).
    Config,
    /// On the monitor the old window was on, maximised: no size of its own.
    Maximized { x: i32, y: i32 },
    Normal {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
}

pub fn placement(saved: Option<Geometry>) -> Placement {
    match saved {
        None => Placement::Config,
        Some(g) if g.maximized => Placement::Maximized { x: g.x, y: g.y },
        Some(g) => Placement::Normal {
            x: g.x,
            y: g.y,
            width: g.width,
            height: g.height,
        },
    }
}

/// A minimised Windows window reports a place about (-32000, -32000) and a tiny size; restoring that would put the new
/// window off-screen. No saved geometry then: the window-state plugin's place stands.
const OFF_SCREEN_BELOW: i32 = -30_000;

pub fn usable_geometry(
    minimised: bool,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
) -> Option<Geometry> {
    if minimised || x < OFF_SCREEN_BELOW || y < OFF_SCREEN_BELOW {
        return None;
    }
    Some(Geometry {
        x,
        y,
        width,
        height,
        maximized,
    })
}

fn saved_geometry(window: &WebviewWindow) -> Option<Geometry> {
    let position = window.outer_position().ok()?;
    // `set_size` sets the inner size (tao `set_inner_size`, which adds the shadow offsets itself), so read the inner size
    let size = window.inner_size().ok()?;
    usable_geometry(
        window.is_minimized().ok()?,
        position.x,
        position.y,
        size.width,
        size.height,
        window.is_maximized().ok()?,
    )
}

fn apply_placement(window: &WebviewWindow, placement: Placement) -> tauri::Result<()> {
    match placement {
        Placement::Config => {}
        Placement::Maximized { x, y } => {
            window.set_position(PhysicalPosition::new(x, y))?;
            window.maximize()?;
        }
        Placement::Normal {
            x,
            y,
            width,
            height,
        } => {
            window.unmaximize()?;
            window.set_position(PhysicalPosition::new(x, y))?;
            window.set_size(PhysicalSize::new(width, height))?;
        }
    }
    Ok(())
}

/// How long the destroyed window may take to give its label back, and how often a failed build is tried again.
const GONE_WITHIN: Duration = Duration::from_secs(10);
const BUILD_TRIES: u32 = 3;

/// Destroys the main window and builds it again from the first configured window, at the old place. Call it from a
/// thread of its own, never from the main thread or from a callback the main thread waits for: the build is sent to
/// the main thread and waits for it (M22-T01e: the spike built from the dialog's thread and it worked; building from a
/// blocking main-thread callback can deadlock on Windows). `Recreating` is set for the whole call so the run hook
/// refuses the exit that destroying the only window raises.
pub fn recreate_main(app: &AppHandle) -> Result<(), String> {
    // released when this returns or unwinds: a stuck flag would refuse every exit for good
    let flag = app.state::<Recreating>();
    let _recreating = RecreatingGuard::new(&flag);
    recreate(app)
}

fn recreate(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "there is no main window".to_string())?;
    let config = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .ok_or_else(|| "no window is configured".to_string())?;
    let saved = saved_geometry(&window);
    window.destroy().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + GONE_WITHIN;
    while app.get_webview_window("main").is_some() {
        if Instant::now() >= deadline {
            return Err("the old window did not go away".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut last = String::new();
    for attempt in 1..=BUILD_TRIES {
        // Built hidden, but the window-state plugin shows it while it is built (at its own saved place), so it can
        // flash there before `apply_placement` moves it.
        match WebviewWindowBuilder::from_config(app, &config)
            .and_then(|builder| builder.visible(false).build())
        {
            Ok(new) => {
                if let Err(error) = apply_placement(&new, placement(saved)) {
                    tracing::warn!("could not restore the window place: {error}");
                }
                let _ = new.show();
                let _ = new.set_focus();
                window_visible::sync(&new.as_ref().window());
                tracing::info!(attempt, "window-recreate: main window rebuilt");
                return Ok(());
            }
            Err(error) => {
                last = error.to_string();
                tracing::warn!(attempt, "window-recreate: build failed: {last}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-RS-22
    #[test]
    fn exit_is_blocked_only_while_recreating_without_a_code() {
        // the exit that destroying the only window raises has no code
        assert!(exit_blocked(true, None));
        // an explicit quit (AppHandle::exit) carries one and must go through
        assert!(!exit_blocked(true, Some(0)));
        assert!(!exit_blocked(false, None));
        assert!(!exit_blocked(false, Some(0)));
    }

    // S-RS-22
    #[test]
    fn minimised_window_keeps_the_plugin_place() {
        // a minimised Windows window reports about (-32000, -32000) and a tiny size
        assert_eq!(usable_geometry(true, -32000, -32000, 160, 28, false), None);
        assert_eq!(usable_geometry(true, 100, 100, 1100, 700, false), None);
        assert_eq!(usable_geometry(false, -32000, 80, 1100, 700, false), None);
        assert_eq!(usable_geometry(false, 80, -32000, 1100, 700, false), None);
        // a window partly left of the primary monitor is a real place
        assert_eq!(
            usable_geometry(false, -8, -8, 1552, 832, true),
            Some(Geometry {
                x: -8,
                y: -8,
                width: 1552,
                height: 832,
                maximized: true
            })
        );
        assert_eq!(
            usable_geometry(false, -1920, 40, 1100, 700, false).map(|g| g.x),
            Some(-1920)
        );
        // and no saved geometry means the configured window
        assert_eq!(
            placement(usable_geometry(true, -32000, -32000, 160, 28, false)),
            Placement::Config
        );
    }

    // S-RS-22
    #[test]
    fn recreating_flag_is_cleared_after_a_panic() {
        let flag = Recreating::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = RecreatingGuard::new(&flag);
            assert!(flag.get(), "set while the guard lives");
            panic!("the rebuild panicked");
        }));
        assert!(result.is_err());
        assert!(!flag.get(), "the guard releases the flag when it unwinds");
        {
            let _guard = RecreatingGuard::new(&flag);
            assert!(flag.get());
        }
        assert!(!flag.get(), "and when it ends normally");
    }

    // S-RS-22
    #[test]
    fn recreating_flag_is_set_and_cleared() {
        let flag = Recreating::default();
        assert!(!flag.get());
        flag.set(true);
        assert!(flag.get());
        flag.set(false);
        assert!(!flag.get());
    }

    // S-RS-22
    #[test]
    fn placement_keeps_the_old_geometry() {
        let normal = Geometry {
            x: 120,
            y: 80,
            width: 1100,
            height: 700,
            maximized: false,
        };
        assert_eq!(
            placement(Some(normal)),
            Placement::Normal {
                x: 120,
                y: 80,
                width: 1100,
                height: 700
            }
        );
        // maximised: the position (which monitor) is kept, the size is not
        let maximized = Geometry {
            x: -8,
            y: -8,
            width: 1552,
            height: 832,
            maximized: true,
        };
        assert_eq!(
            placement(Some(maximized)),
            Placement::Maximized { x: -8, y: -8 }
        );
        // nothing saved: the configured window
        assert_eq!(placement(None), Placement::Config);
    }
}
