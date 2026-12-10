use ac_core::model::{Account, OrcaImportStatus, Provider};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn sync_orca_accounts(app: AppHandle) -> Result<OrcaImportStatus, String> {
    let core = state::core(&app)?;
    blocking(move || core.sync_orca_accounts()).await
}

#[tauri::command]
pub async fn accounts_list(app: AppHandle) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || core.accounts.list()).await
}

/// A second login of a provider on a folder of its own, made under the app data. Every account command answers with the
/// whole list, so the UI never has to merge one: the new account is the one with this provider and label. No command
/// registers a folder the caller names (S-AC-14).
#[tauri::command]
pub async fn account_add_isolated(
    app: AppHandle,
    provider: Provider,
    label: String,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.accounts
            .add_isolated(provider, &label, &core.data_dir.join("accounts"))?;
        core.accounts.list()
    })
    .await
}

#[tauri::command]
pub async fn account_select(
    app: AppHandle,
    provider: Provider,
    id: Option<String>,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        if provider == Provider::Claude {
            if let Some(id) = id.as_deref() {
                let account = core.accounts.get(id)?;
                let settings = core.settings.get()?;
                let status = ac_core::auth::check(
                    provider,
                    account.config_dir.as_deref(),
                    settings.claude_path.as_deref(),
                );
                if status.state != ac_core::auth::AuthState::LoggedIn {
                    return Err(ac_core::CoreError::Invalid(
                        "Sign in to this Claude account again before selecting it.".into(),
                    ));
                }
            }
        }
        core.select_account(provider, id.as_deref())
    })
    .await
}

/// The answer to "Switched to <account>" (S-AC-16): which listed terminals restart, and whether to restart from now on.
#[tauri::command]
pub async fn account_switch_answer(
    app: AppHandle,
    ask_id: String,
    restart: Vec<String>,
    always_restart: bool,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.account_switch_answer(&ask_id, restart, always_restart)).await
}

#[tauri::command]
pub async fn account_login(
    app: AppHandle,
    provider: Provider,
    account_id: Option<String>,
    request_id: String,
    on_url: tauri::ipc::Channel<ac_core::model::PtyChunk>,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.account_login(provider, account_id.as_deref(), &request_id, move |data| {
            let _ = on_url.send(ac_core::model::PtyChunk { data });
        })
    })
    .await
}

#[tauri::command]
pub async fn account_login_cancel(app: AppHandle, request_id: String) -> Result<(), String> {
    state::core(&app)?.login.cancel_account_login(&request_id);
    Ok(())
}

/// Removing an account made by `account_add_isolated` also deletes its folder, which holds the login.
#[tauri::command]
pub async fn account_remove(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || core.remove_account(&id)).await
}

#[tauri::command]
pub async fn account_set_default(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || core.accounts.set_default(&id)).await
}
