use ac_core::auth::AuthStatus;
use ac_core::model::{Provider, PtyChunk, Session};
use tauri::ipc::Channel;
use tauri::AppHandle;

use super::blocking;
use crate::state;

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
    state::core(&app)?
        .login
        .write(&id, &data)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn login_resize(app: AppHandle, id: String, cols: u16, rows: u16) -> Result<(), String> {
    state::core(&app)?
        .login
        .resize(&id, cols, rows)
        .map_err(|e| e.to_string())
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
