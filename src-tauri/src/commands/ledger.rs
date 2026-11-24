use ac_core::model::{DraftResult, LedgerBadge, LedgerDraft, PriorAttempts};
use tauri::AppHandle;

use super::{blocking, ipc_error};
use crate::state;

#[tauri::command]
pub async fn ledger_draft(
    app: AppHandle,
    session_id: String,
    fresh: bool,
) -> Result<DraftResult, String> {
    let core = state::core(&app)?;
    core.ledger
        .draft(&session_id, fresh)
        .await
        .map_err(|error| ipc_error(&error))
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

#[tauri::command]
pub async fn ledger_write(
    app: AppHandle,
    draft_id: String,
    body_md: String,
) -> Result<LedgerDraft, String> {
    let core = state::core(&app)?;
    blocking(move || core.ledger.write(&draft_id, &body_md)).await
}

#[tauri::command]
pub async fn ledger_discard(app: AppHandle, draft_id: String) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.ledger.discard(&draft_id)).await
}

#[tauri::command]
pub async fn ledger_badges(app: AppHandle) -> Result<Vec<LedgerBadge>, String> {
    let core = state::core(&app)?;
    blocking(move || core.ledger.badges()).await
}
