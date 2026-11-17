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

#[tauri::command]
pub async fn account_remove(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    let core = state::core(&app)?;
    core.accounts.remove(&id).map_err(|e| e.to_string())?;
    core.accounts.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_set_default(app: AppHandle, id: String) -> Result<Vec<Account>, String> {
    state::core(&app)?
        .accounts
        .set_default(&id)
        .map_err(|e| e.to_string())
}
