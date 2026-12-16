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
    blocking(move || core.add_isolated_account(provider, &label)).await
}

#[tauri::command]
pub async fn account_select(
    app: AppHandle,
    provider: Provider,
    id: Option<String>,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || core.select_account(provider, id.as_deref())).await
}

/// S-AC-17: the names of the Claude auth variables in the app's own environment (never their values).
#[tauri::command]
pub async fn accounts_env_warning(app: AppHandle) -> Result<Vec<String>, String> {
    let core = state::core(&app)?;
    Ok(core.accounts_env_warning())
}

/// Review a local switch before changing the selection. The reply lists the stopped sessions.
#[tauri::command]
pub async fn account_switch_confirm(
    app: AppHandle,
    ask_id: String,
    approve: bool,
) -> Result<Option<ac_core::events::SwitchAsk>, String> {
    let core = state::core(&app)?;
    blocking(move || core.account_switch_confirm(&ask_id, approve)).await
}

/// Resume only the requested sessions. The legacy preference no longer skips review.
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

/// S-AC-7: the code Claude's sign-in page shows, written to that running sign-in's input. Never logged or kept.
#[tauri::command]
pub async fn account_login_code(
    app: AppHandle,
    request_id: String,
    code: String,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.login.account_login_code(&request_id, &code)).await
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
pub async fn accounts_scan(
    app: AppHandle,
    on_row: tauri::ipc::Channel<ac_core::model::ScannedSignIn>,
) -> Result<Vec<ac_core::model::ScannedSignIn>, String> {
    let core = state::core(&app)?;
    blocking(move || {
        core.accounts_scan(|row| {
            let _ = on_row.send(row);
        })
    })
    .await
}

#[tauri::command]
pub async fn account_use_scanned(
    app: AppHandle,
    provider: Provider,
    external_id: String,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    blocking(move || core.account_use_scanned(provider, &external_id)).await
}
