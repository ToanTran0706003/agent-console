use ac_core::model::UsageSnapshot;
use tauri::AppHandle;

use crate::state;

/// The latest rate-limit reading of every account and window, for the status bar. `usage-changed` carries the next ones.
#[tauri::command]
pub async fn usage_list(app: AppHandle) -> Result<Vec<UsageSnapshot>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.usage.list()).await
}

#[tauri::command]
pub async fn usage_stats(
    app: AppHandle,
    range: Option<ac_core::settings_blocks::usage::UsageRange>,
) -> Result<ac_core::usage_analytics::UsageStats, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.usage_stats(range)).await
}

#[tauri::command]
pub async fn session_search(
    app: AppHandle,
    query: String,
) -> Result<Vec<ac_core::session_index::Hit>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.session_search(&query, 50)).await
}

#[tauri::command]
pub async fn session_search_status(
    app: AppHandle,
) -> Result<ac_core::session_index::SessionSearchStatus, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.session_search_status()).await
}
