use ac_core::model::{DraftResult, PriorAttempts};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn ledger_draft(app: AppHandle, session_id: String) -> Result<DraftResult, String> {
    let core = state::core(&app)?;
    core.ledger
        .draft(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ledger_prior_for_text(
    app: AppHandle,
    project_id: String,
    text: String,
) -> Result<Option<PriorAttempts>, String> {
    let core = state::core(&app)?;
    blocking(move || core.ledger.prior_for_text(&project_id, &text)).await
}
