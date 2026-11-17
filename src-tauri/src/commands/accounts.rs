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
    state::core(&app)?
        .accounts
        .list()
        .map_err(|e| e.to_string())
}

/// The config folder is checked on disk (a network share can be slow): off the async workers. Every account command
/// answers with the whole list, so the UI never has to merge one.
#[tauri::command]
pub async fn account_add(
    app: AppHandle,
    provider: Provider,
    label: String,
    config_dir: Option<String>,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.accounts.add(provider, &label, config_dir.as_deref())?;
        core.accounts.list()
    })
    .await
}

/// A second login of a provider on a folder of its own, made under the app data. Answers with the whole list: the
/// new account is the one with this provider and label.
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
        core.accounts.select(provider, id.as_deref())
    })
    .await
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
        core.login.account_login(
            &core.accounts,
            provider,
            account_id.as_deref(),
            &request_id,
            move |data| {
                let _ = on_url.send(ac_core::model::PtyChunk { data });
            },
        )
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
    state::core(&app)?
        .accounts
        .set_default(&id)
        .map_err(|e| e.to_string())
}
