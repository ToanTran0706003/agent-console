use ac_core::model::{Account, Provider};
use tauri::AppHandle;

use super::blocking;
use crate::state;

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
pub async fn account_rename(
    app: AppHandle,
    id: String,
    label: String,
) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    core.accounts
        .rename(&id, &label)
        .map_err(|e| e.to_string())?;
    core.accounts.list().map_err(|e| e.to_string())
}

/// Removing an account made by `account_add_isolated` also deletes its folder, which holds the login.
#[tauri::command]
pub async fn account_remove(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    let account = core.accounts.get(&id).map_err(|e| e.to_string())?;
    core.accounts.remove(&id).map_err(|e| e.to_string())?;
    ac_core::accounts::forget_folder(&account, &core.data_dir.join("accounts"));
    core.accounts.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_set_default(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    state::core(&app)?
        .accounts
        .set_default(&id)
        .map_err(|e| e.to_string())
}
