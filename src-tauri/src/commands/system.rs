use std::path::PathBuf;

use super::blocking;

/// Enumerates installed font families off the UI thread without opening an app or process.
#[tauri::command]
pub async fn fonts_installed() -> Result<Vec<ac_core::fonts::FontInfo>, String> {
    blocking(|| Ok(crate::fonts::installed_fonts())).await
}
/// Shell availability uses the same read-only lookup as terminal spawning.
#[tauri::command]
pub async fn terminal_available_shells(
) -> Result<ac_core::settings_blocks::terminal::AvailableShells, String> {
    blocking(|| Ok(ac_core::terminal_available_shells())).await
}

/// Checks the configured command without starting a process. It stats files (an unreachable network share can stall
/// that), so it runs off the main thread.
#[tauri::command]
pub async fn app_command_check(command: String) -> Result<bool, String> {
    blocking(move || {
        Ok(ac_core::proc::app_command_check(
            &command,
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("PATHEXT").as_deref(),
        ))
    })
    .await
}

/// Open a folder with the program and argument template stored in General settings.
#[tauri::command]
pub async fn open_in(app: tauri::AppHandle, id: String, path: String) -> Result<(), String> {
    let core = crate::state::core(&app)?;
    blocking(move || {
        let settings = core.settings.get()?;
        ac_core::open::open_in(&settings.general, &id, &PathBuf::from(path))
    })
    .await
}

/// Opens a folder in VS Code (`cmd /C code <path>`), waiting up to five seconds to learn whether it started. Rejects with
/// the way to put `code` on the PATH when it is not installed, and with "Path does not exist" for a folder that is gone.
#[tauri::command]
pub async fn open_in_editor(path: String) -> Result<(), String> {
    blocking(move || ac_core::open::open_in_editor(&PathBuf::from(path))).await
}

#[tauri::command]
pub async fn open_in_editor_at(
    app: tauri::AppHandle,
    host_id: String,
    path: String,
    line: u32,
    column: Option<u32>,
) -> Result<(), String> {
    let core = crate::state::core(&app)?;
    blocking(move || {
        let host = core.hosts.get(&host_id)?;
        if host.kind == ac_core::model::HostKind::Local {
            ac_core::open::open_in_editor_at(&PathBuf::from(path), line, column)
        } else {
            ac_core::open::open_remote_in_editor_at(&host, &path, line, column)
        }
    })
    .await
}

/// S-IMG-4: opens a chat picture in its default app after the S-IMG-3 checks.
#[tauri::command]
pub async fn open_file(
    app: tauri::AppHandle,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let core = crate::state::core(&app)?;
    blocking(move || core.chat_image_open(&session_id, &path)).await
}

/// S-IMG-4: shows a chat picture selected in its folder after the S-IMG-3 checks.
#[tauri::command]
pub async fn reveal_file(
    app: tauri::AppHandle,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let core = crate::state::core(&app)?;
    blocking(move || core.chat_image_reveal(&session_id, &path)).await
}

/// Opens a folder in Explorer. Rejects with "Path does not exist" for a folder that is gone; Explorer's exit code is ignored.
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    blocking(move || ac_core::open::open_folder(&PathBuf::from(path))).await
}

/// Opens a web address in the default browser (a link the user clicked in a terminal or the chat). Only http and https
/// with a host; the browser gets the address as `url` normalised it, so no space or quote reaches its command line.
#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    let url = web_url(&url)?;
    blocking(move || {
        ac_core::proc::cmd("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .status()?;
        Ok(())
    })
    .await
}

/// Reads copied files or saves a copied image, returning the attachment paths.
#[tauri::command]
pub async fn attachments_from_clipboard(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        use tauri::Manager;
        blocking(move || {
            Ok(crate::clipboard::read_attachments(|| {
                app.path().app_data_dir().map_err(|err| {
                    tracing::warn!(error = %err, "could not find the app data folder");
                    "could not find the app data folder".to_owned()
                })
            }))
        })
        .await
        .map_err(|err| {
            // Only a panicked reader gets here: its message stays in the log.
            tracing::warn!(error = %err, "the clipboard reader failed");
            "could not read the clipboard".to_owned()
        })?
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Ok(Vec::new())
    }
}

fn web_url(text: &str) -> Result<String, String> {
    let url = tauri::Url::parse(text).map_err(|e| format!("not a web address: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(format!("only http and https links open: {}", url.scheme()));
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::web_url;

    #[test]
    fn only_http_and_https_addresses_open_and_they_go_out_normalised() {
        for good in [
            "https://example.com",
            "http://localhost:5173/a?b=1#c",
            "HTTPS://Example.COM/path",
        ] {
            assert!(web_url(good).is_ok(), "{good}");
        }
        assert_eq!(
            web_url("https://example.com/a b\"c").unwrap(),
            "https://example.com/a%20b%22c"
        );
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "vscode://file/c:/x",
            "mailto:a@example.com",
            r"C:\Windows\notepad.exe",
            "example.com",
            "https://",
            "",
        ] {
            assert!(web_url(bad).is_err(), "{bad}");
        }
    }
}
