use ac_core::model::{TabTarget, TabsState, WorkspaceTabs};
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// S-SH-4 (M28-T06): every workspace with its tabs as the last run left them, and the open one.
#[tauri::command]
pub async fn tabs_get(app: AppHandle) -> Result<TabsState, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_get()).await
}

/// Opens a session, a file or a diff as a tab of its session's workspace, and that workspace.
#[tauri::command]
pub async fn tabs_open(app: AppHandle, target: TabTarget) -> Result<WorkspaceTabs, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_open(target)).await
}

/// Makes a tab the active one of its workspace and that workspace the open one; `null`: none is open.
#[tauri::command]
pub async fn tabs_activate(
    app: AppHandle,
    id: Option<String>,
) -> Result<Option<WorkspaceTabs>, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_activate(id.as_deref())).await
}

#[tauri::command]
pub async fn tabs_close(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_close(&ids)).await
}

#[tauri::command]
pub async fn tabs_pin(app: AppHandle, id: String, pinned: bool) -> Result<WorkspaceTabs, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_pin(&id, pinned)).await
}

#[tauri::command]
pub async fn tabs_move(app: AppHandle, id: String, to: usize) -> Result<WorkspaceTabs, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_move(&id, to)).await
}

#[cfg(test)]
mod tests {
    // S-RS-10: the tabs live in the database, so they wait off the async workers like every other command that touches it.
    #[test]
    fn tabs_commands_run_through_blocking() {
        let source = include_str!("tabs.rs");
        for (head, call) in [
            ("fn tabs_get(", "blocking(move||core.tabs_get()).await"),
            (
                "fn tabs_open(",
                "blocking(move||core.tabs_open(target)).await",
            ),
            (
                "fn tabs_activate(",
                "blocking(move||core.tabs_activate(id.as_deref())).await",
            ),
            (
                "fn tabs_close(",
                "blocking(move||core.tabs_close(&ids)).await",
            ),
            (
                "fn tabs_pin(",
                "blocking(move||core.tabs_pin(&id,pinned)).await",
            ),
            (
                "fn tabs_move(",
                "blocking(move||core.tabs_move(&id,to)).await",
            ),
        ] {
            let handler = source
                .split_once(head)
                .unwrap()
                .1
                .split_once("\n}")
                .unwrap()
                .0;
            let compact: String = handler.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(
                compact.contains(call),
                "{head} must run through blocking: {compact}"
            );
        }
    }
}
