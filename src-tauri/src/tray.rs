//! The reference app's appearance.12 (S-SE-8): with "Thu nhỏ xuống khay khi đóng" on, closing the main window hides it and puts an
//! icon in the tray, so running sessions go on. A click on the icon, its "Open" item, or launching the app again
//! brings the window back; "Quit" quits. The icon lives only while the window is hidden.
use crate::notify::APP_NAME;
use ac_core::model::Language;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Window};

const ID: &str = "main";

pub(crate) fn remove(app: &AppHandle) {
    let _ = app.remove_tray_by_id(ID);
}

pub(crate) fn set_count_text(app: &AppHandle, text: &str) -> Result<(), String> {
    if !valid_count_text(text) {
        return Err("Invalid tray tooltip".into());
    }
    if let Some(tray) = app.tray_by_id(ID) {
        tray.set_tooltip(Some(if text.is_empty() { APP_NAME } else { text }))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn valid_count_text(text: &str) -> bool {
    text.chars().count() <= 256 && !text.chars().any(char::is_control)
}

#[cfg(test)]
#[test]
fn m34_tray_count_text_limits_unicode_and_controls() {
    assert!(valid_count_text(&"ổ".repeat(256)));
    assert!(!valid_count_text(&"ổ".repeat(257)));
    assert!(!valid_count_text("1\n2"));
    assert!(!valid_count_text("1\u{007f}"));
    assert!(valid_count_text(""));
}

/// The settings, when the core is open: whether a close should hide, and the language of the tray menu.
fn settings(app: &AppHandle) -> Option<ac_core::model::Settings> {
    app.try_state::<crate::state::AppState>()?
        .core
        .settings
        .get()
        .ok()
}

/// If closing should hide the window, return the menu language from the same settings read.
pub fn hides_on_close(window: &Window) -> Option<Language> {
    let settings = settings(window.app_handle())?;
    settings
        .appearance
        .minimize_to_tray_on_close
        .then(|| settings.language.resolved())
}

pub fn hide(window: &Window, language: Language) -> tauri::Result<()> {
    let app = window.app_handle();
    if app.tray_by_id(ID).is_none() {
        let vi = language == Language::Vi;
        let open = MenuItem::with_id(
            app,
            "open",
            format!("{} {APP_NAME}", if vi { "Mở" } else { "Open" }),
            true,
            None::<&str>,
        )?;
        let quit = MenuItem::with_id(
            app,
            "quit",
            if vi { "Thoát" } else { "Quit" },
            true,
            None::<&str>,
        )?;
        let mut tray = TrayIconBuilder::with_id(ID)
            .tooltip(APP_NAME)
            .menu(&Menu::with_items(app, &[&open, &quit])?)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id.as_ref() {
                "open" => show(app),
                "quit" => crate::quit::request_quit(app, false),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
    }
    window.hide()?;
    crate::window_visible::set(app, false);
    // S-NT-1: hidden in the tray is away, whether or not hiding blurred the window.
    crate::window_focus_to_core(app, false);
    Ok(())
}

/// Brings the main window back (from the tray, or when the app is launched again) and drops the tray icon.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let mut restored = true;
        for result in [window.show(), window.unminimize(), window.set_focus()] {
            if let Err(e) = result {
                restored = false;
                tracing::warn!("could not bring the window back: {e}");
            }
        }
        crate::window_visible::sync(&window.as_ref().window());
        if restored {
            let _ = app.remove_tray_by_id(ID);
        }
    }
}
