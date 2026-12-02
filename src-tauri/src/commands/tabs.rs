use ac_core::model::TabsState;
use tauri::AppHandle;

use super::blocking;
use crate::state;

/// S-SH-4: the title bar's tabs as the last run left them, in order, only for sessions that still exist.
#[tauri::command]
pub async fn tabs_get(app: AppHandle) -> Result<TabsState, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_get()).await
}

/// S-SH-4: replaces the saved tabs with the whole state of the strip, after a user action; returns what the core kept.
#[tauri::command]
pub async fn tabs_set(app: AppHandle, tabs: TabsState) -> Result<TabsState, String> {
    let core = state::core(&app)?;
    blocking(move || core.tabs_set(tabs)).await
}

#[cfg(test)]
mod tests {
    // S-RS-10: the tabs live in the database, so they wait off the async workers like every other command that touches it.
    #[test]
    fn tabs_commands_run_through_blocking() {
        let source = include_str!("tabs.rs");
        for (head, call) in [
            ("fn tabs_get(", "blocking(move||core.tabs_get()).await"),
            ("fn tabs_set(", "blocking(move||core.tabs_set(tabs)).await"),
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
