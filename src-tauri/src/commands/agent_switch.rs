use ac_core::agent_switch::model::{HandoffLabels, HandoffPreview, SwitchTarget};
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// What switching the session to `target` would do (S-SW-4); no side effect. It reads git and asks the target agent's
/// CLI who is logged in, so it stays off the async workers.
#[tauri::command]
pub async fn handoff_preview(
    app: AppHandle,
    id: String,
    target: SwitchTarget,
    labels: HandoffLabels,
) -> Result<HandoffPreview, String> {
    let core = state::core(&app)?;
    blocking(move || ac_core::agent_switch::service::handoff_preview(&core, &id, &target, &labels))
        .await
}
