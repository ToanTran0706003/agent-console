use std::path::PathBuf;

use ac_core::model::{AddProjectInput, Project, ProjectPatch, ScanResult};
use tauri::AppHandle;

use crate::state;

/// Runs a core call that touches git or the disk off the async workers.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> ac_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn projects_list(app: AppHandle) -> Result<Vec<Project>, String> {
    state::core(&app)?
        .projects
        .list()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn project_scan_folder(app: AppHandle, path: String) -> Result<ScanResult, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.scan_folder(&PathBuf::from(path))).await
}

#[tauri::command]
pub async fn project_add(app: AppHandle, input: AddProjectInput) -> Result<Vec<Project>, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.add(input)).await
}

#[tauri::command]
pub async fn project_clone(
    app: AppHandle,
    url: String,
    dest_dir: String,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.clone(&url, &PathBuf::from(dest_dir))).await
}

#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    name: String,
    parent_dir: String,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.create(&name, &PathBuf::from(parent_dir))).await
}

#[tauri::command]
pub async fn project_update(
    app: AppHandle,
    id: String,
    patch: ProjectPatch,
) -> Result<Project, String> {
    state::core(&app)?
        .projects
        .update(&id, patch)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn project_remove(app: AppHandle, id: String) -> Result<(), String> {
    state::core(&app)?
        .projects
        .remove(&id)
        .map_err(|e| e.to_string())
}
