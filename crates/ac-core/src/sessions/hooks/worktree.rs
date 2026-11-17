use std::path::{Path, PathBuf};

use crate::settings::SettingsService;
use crate::Result;

pub(crate) fn root(settings: &SettingsService, repo_path: &Path) -> Result<PathBuf> {
    Ok(settings
        .get()?
        .worktree_root
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_path.parent().unwrap_or(repo_path).join(".worktrees")))
}
