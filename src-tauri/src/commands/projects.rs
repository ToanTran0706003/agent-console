use std::path::PathBuf;

use ac_core::model::{
    AddProjectInput, AddRemoteProjectInput, AttachRepoInput, Project, ProjectPatch,
    ProjectRemovalPreview, ProjectRemovalResult, ScanResult,
};
use tauri::AppHandle;

use super::blocking;
use crate::state;

#[tauri::command]
pub async fn branch_prefix_check(prefix: String) -> Result<Option<String>, String> {
    blocking(move || Ok(ac_core::projects::branch_prefix_check(&prefix))).await
}

#[tauri::command]
pub async fn branch_name_preview(
    app: AppHandle,
    project_id: Option<String>,
) -> Result<String, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.branch_name_preview(project_id.as_deref())).await
}

#[tauri::command]
pub async fn projects_list(app: AppHandle) -> Result<Vec<Project>, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.list()).await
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
pub async fn project_add_remote(
    app: AppHandle,
    input: AddRemoteProjectInput,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.project_add_remote(input)).await
}

#[tauri::command]
pub async fn project_attach_repo(
    app: AppHandle,
    input: AttachRepoInput,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.project_attach_repo(input)).await
}

#[tauri::command]
pub async fn project_detach_repo(
    app: AppHandle,
    project_id: String,
    repo_id: String,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.project_detach_repo(&project_id, &repo_id)).await
}

#[tauri::command]
pub async fn project_set_local_repo_path(
    app: AppHandle,
    project_id: String,
    repo_id: String,
    path: Option<String>,
) -> Result<Project, String> {
    let core = state::core(&app)?;
    blocking(move || core.project_set_local_repo_path(&project_id, &repo_id, path.as_deref())).await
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
    let core = state::core(&app)?;
    blocking(move || core.projects.update(&id, patch)).await
}

#[tauri::command]
pub async fn project_remove_preview(
    app: AppHandle,
    id: String,
) -> Result<ProjectRemovalPreview, String> {
    let core = state::core(&app)?;
    blocking(move || core.project_remove_preview(&id)).await
}

#[tauri::command]
pub async fn project_remove(
    app: AppHandle,
    id: String,
    token: String,
) -> Result<ProjectRemovalResult, String> {
    let core = state::core(&app)?;
    blocking(move || core.remove_project(&id, &token)).await
}

#[tauri::command]
pub async fn project_dir_list(
    app: AppHandle,
    project_id: String,
    rel_dir: String,
) -> Result<Vec<ac_core::model::FileEntry>, String> {
    let core = state::core(&app)?;
    blocking(move || core.projects.dir_list(&project_id, &rel_dir)).await
}
