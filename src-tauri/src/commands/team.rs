use ac_core::model::{AgentKind, Session};
use ac_core::team::{SpawnRequest, TeamView};
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// What the lead's team looks like now (S-TEAM-9): its queue, its spawn requests, its running workers and its budget.
/// A lead that asked for nothing yet has a zeroed view. `team-changed` brings every later one.
#[tauri::command]
pub async fn team_view(app: AppHandle, lead_id: String) -> Result<TeamView, String> {
    let core = state::core(&app)?;
    blocking(move || core.team.view(&lead_id)).await
}

/// Sets a team's budget, or clears the override so it follows Settings › Team (S-TEAM-15).
#[tauri::command]
pub async fn team_budget_set(
    app: AppHandle,
    lead_id: String,
    budget: Option<u64>,
) -> Result<TeamView, String> {
    let core = state::core(&app)?;
    blocking(move || core.team.set_budget(&lead_id, budget)).await
}

/// Every spawn request that waits for the user, oldest first (S-TEAM-7).
#[tauri::command]
pub async fn team_requests(app: AppHandle) -> Result<Vec<SpawnRequest>, String> {
    Ok(state::core(&app)?.team.requests())
}

/// The user's answer to a spawn request. Rejects when nobody waits for it any more (answered, timed out, its lead ended).
#[tauri::command]
pub async fn team_spawn_answer(
    app: AppHandle,
    request_id: String,
    allow: bool,
) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.team.answer_spawn(&request_id, allow)).await
}

/// "Dừng cả nhóm" (S-TEAM-9): stops the lead's running workers, drops its queue and denies its spawn requests. How many
/// workers were running.
#[tauri::command]
pub async fn team_stop_all(app: AppHandle, lead_id: String) -> Result<u32, String> {
    let core = state::core(&app)?;
    blocking(move || core.team.stop_all(&lead_id)).await
}

/// "Chạy lại" (no agent: the worker wakes and goes on where it stopped) and "Đổi sang Claude/Codex" (the worker sleeps and
/// a new one takes its task): the session that goes on (S-TEAM-11). A worker that cannot start now is refused, not queued.
/// Creating a worktree can take a while: off the async workers.
#[tauri::command]
pub async fn team_worker_retry(
    app: AppHandle,
    worker_id: String,
    agent: Option<AgentKind>,
) -> Result<Session, String> {
    let core = state::core(&app)?;
    blocking(move || core.team.retry(&worker_id, agent)).await
}
