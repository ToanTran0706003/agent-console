use ac_core::model::UsageSnapshot;
use tauri::AppHandle;

use crate::state;

/// The latest rate-limit reading of every account and window, for the status bar. `usage-changed` carries the next ones.
#[tauri::command]
pub async fn usage_list(app: AppHandle) -> Result<Vec<UsageSnapshot>, String> {
    let core = state::core(&app)?;
    super::blocking(move || core.usage.list()).await
}
