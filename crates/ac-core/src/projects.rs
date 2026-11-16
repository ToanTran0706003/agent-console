use std::path::Path;

use crate::git;
use crate::model::{ScanKind, ScanResult, ScannedRepo};
use crate::{CoreError, Result};

fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn scanned_repo(path: &Path) -> Result<ScannedRepo> {
    Ok(ScannedRepo {
        name: folder_name(path),
        path: path.to_string_lossy().into_owned(),
        default_branch: git::default_branch(path)?,
    })
}

pub fn scan_folder(path: &Path) -> Result<ScanResult> {
    if !path.is_dir() {
        return Err(CoreError::Invalid(format!(
            "Folder does not exist: {}",
            path.display()
        )));
    }
    let path = std::path::absolute(path)?;
    let mut repos = Vec::new();
    if git::is_repo(&path) {
        repos.push(scanned_repo(&path)?);
    } else {
        for entry in std::fs::read_dir(&path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let child = entry.path();
            if child.is_dir() && git::is_repo(&child) {
                repos.push(scanned_repo(&child)?);
            }
        }
        repos.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(ScanResult {
        kind: match repos.len() {
            0 => ScanKind::NoGit,
            1 => ScanKind::Repo,
            _ => ScanKind::MultiRepo,
        },
        name: folder_name(&path),
        path: path.to_string_lossy().into_owned(),
        repos,
    })
}
