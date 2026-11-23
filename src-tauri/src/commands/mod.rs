pub mod accounts;
pub mod app;
pub mod auth;
pub mod background;
pub mod cleanup;
pub mod db;
pub mod files;
pub mod git;
pub mod hosts;
pub mod ledger;
pub mod monitor;
pub mod notify;
pub mod ops;
pub mod projects;
pub mod pty;
pub mod sessions;
pub mod system;
pub mod team;
pub mod ubuntu;
pub mod usage;

/// Runs a core call that touches git or the disk off the async workers.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> ac_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
