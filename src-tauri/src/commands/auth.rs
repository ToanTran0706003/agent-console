use ac_core::auth::AuthStatus;
use ac_core::model::{Provider, PtyChunk, Session};
use tauri::ipc::Channel;
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// Open the provider's captured HTTPS sign-in URL in the system browser, never in the WebView.
#[tauri::command]
pub async fn open_login_url(url: String) -> Result<(), String> {
    if ac_core::login::parse_login_url(&url).as_deref() != Some(url.as_str()) {
        return Err("invalid sign-in URL".into());
    }
    blocking(move || {
        ac_core::proc::cmd("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .status()?;
        Ok(())
    })
    .await
}

/// Install-docs pages the Agents pane may open (exact URLs, nothing else).
const DOCS_URLS: [&str; 2] = [
    "https://docs.anthropic.com/en/docs/claude-code/setup",
    "https://github.com/openai/codex",
];

fn is_docs_url(url: &str) -> bool {
    DOCS_URLS.contains(&url)
}

/// Open an allow-listed docs page in the system browser (no shell: rundll32 gets the URL as one argument).
#[tauri::command]
pub async fn open_docs_url(url: String) -> Result<(), String> {
    if !is_docs_url(&url) {
        return Err("this link is not allowed".into());
    }
    blocking(move || {
        ac_core::proc::cmd("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .status()?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod docs_url_tests {
    // S-SE-4
    #[test]
    fn only_the_listed_docs_urls_open() {
        assert!(super::is_docs_url("https://github.com/openai/codex"));
        assert!(super::is_docs_url(
            "https://docs.anthropic.com/en/docs/claude-code/setup"
        ));
        for bad in [
            "https://github.com/openai/codex/../evil",
            "https://github.com/openai/codex?x=1",
            "http://github.com/openai/codex",
            "file:///C:/Windows/System32/calc.exe",
            "",
        ] {
            assert!(!super::is_docs_url(bad), "{bad}");
        }
    }
}

/// Who is logged in under this login folder (`None`: the CLI's own default). The CLI is started, which takes up to a
/// couple of seconds: off the async workers.
#[tauri::command]
pub async fn auth_status(
    app: AppHandle,
    provider: Provider,
    config_dir: Option<String>,
) -> Result<AuthStatus, String> {
    let core = state::core(&app)?;
    blocking(move || {
        let settings = core.settings.get()?;
        let program = match provider {
            Provider::Claude => settings.claude_path,
            Provider::Codex => settings.codex_path,
        };
        Ok(ac_core::auth::check(
            provider,
            config_dir.as_deref(),
            program.as_deref(),
        ))
    })
    .await
}

/// Starts the CLI's own sign-in in a terminal of its own and attaches the sign-in dialog to it: the backlog and then the
/// live output arrive through `on_data` (like `pty_open`). The answer is the login's id; its end is the event `login-ended`.
#[tauri::command]
pub async fn login_open(
    app: AppHandle,
    provider: Provider,
    config_dir: Option<String>,
    cols: u16,
    rows: u16,
    on_data: Channel<PtyChunk>,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.login.open(
            provider,
            config_dir.as_deref(),
            cols,
            rows,
            Box::new(move |data| {
                let _ = on_data.send(PtyChunk { data });
            }),
        )
    })
    .await
}

#[tauri::command]
pub async fn login_write(app: AppHandle, id: String, data: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.login.write(&id, &data)).await
}

#[tauri::command]
pub async fn login_resize(app: AppHandle, id: String, cols: u16, rows: u16) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.login.resize(&id, cols, rows)).await
}

/// Cancels the sign-in (and ends what it started); one that is already over is not an error.
#[tauri::command]
pub async fn login_close(app: AppHandle, id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.login.close(&id)).await
}

/// Moves a chat session to another account of its provider (S-AC-8).
#[tauri::command]
pub async fn session_set_account(
    app: AppHandle,
    session_id: String,
    account_id: String,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    // ending the agent waits for its process
    blocking(move || core.switch_session_account(&session_id, &account_id)).await
}
