use std::path::{Component, Path, PathBuf};

use super::{run_git, run_git_allow_codes, run_git_stdin, GitError};

pub fn ensure_inside(worktree: &Path, rel: &str) -> Result<PathBuf, GitError> {
    let path = Path::new(rel);
    let joined = worktree.join(path);
    if path.components().any(|component| {
        matches!(
            component,
            Component::Prefix(_) | Component::RootDir | Component::ParentDir
        )
    }) || !joined.starts_with(worktree)
    {
        return Err(GitError::Invalid(
            "Path must stay inside the worktree".into(),
        ));
    }
    Ok(joined)
}

fn is_tracked(worktree: &Path, path: &str) -> Result<bool, GitError> {
    run_git_allow_codes(
        worktree,
        &["ls-files", "--error-unmatch", "--", path],
        &[0, 1],
    )
    .map(|output| !output.is_empty())
}

pub fn diff_file(worktree: &Path, path: &str, staged: bool) -> Result<String, GitError> {
    ensure_inside(worktree, path)?;
    if staged {
        run_git(worktree, &["diff", "--cached", "--", path])
    } else if is_tracked(worktree, path)? {
        run_git(worktree, &["diff", "--", path])
    } else {
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        run_git_allow_codes(worktree, &["diff", "--no-index", "--", null, path], &[0, 1])
    }
}

pub fn diff_file_with_base(
    worktree: &Path,
    path: &str,
    staged: bool,
    preference: crate::settings_blocks::source_control::CompareBase,
) -> Result<String, GitError> {
    ensure_inside(worktree, path)?;
    if !staged && is_tracked(worktree, path)? {
        if let Some(base) = super::status::compare_base(worktree, preference)? {
            return run_git(worktree, &["diff", &base, "--", path]);
        }
    }
    diff_file(worktree, path, staged)
}

pub fn stage(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["add", "--"];
    for path in paths {
        ensure_inside(worktree, path)?;
        args.push(path);
    }
    if paths.is_empty() {
        return Ok(());
    }
    run_git(worktree, &args).map(|_| ())
}

pub fn unstage(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["restore", "--staged", "--"];
    for path in paths {
        ensure_inside(worktree, path)?;
        args.push(path);
    }
    if paths.is_empty() {
        return Ok(());
    }
    run_git(worktree, &args).map(|_| ())
}

pub fn discard(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let resolved = paths
        .iter()
        .map(|path| ensure_inside(worktree, path))
        .collect::<Result<Vec<_>, _>>()?;
    for (path, resolved) in paths.iter().zip(resolved) {
        if is_tracked(worktree, path)? {
            run_git(
                worktree,
                &["restore", "--worktree", "--source=HEAD", "--", path],
            )?;
        } else {
            let failed = |error: std::io::Error| GitError::Failed {
                args: format!("discard {path}"),
                stderr: error.to_string(),
            };
            // Resolve the parent, not the target: an outside link itself may be removed,
            // but deleting one of its children must never reach outside the worktree.
            let parent = resolved
                .parent()
                .ok_or_else(|| GitError::Invalid("Path must stay inside the worktree".into()))?;
            let parent = std::fs::canonicalize(parent).map_err(&failed)?;
            if !parent.starts_with(std::fs::canonicalize(worktree).map_err(&failed)?) {
                return Err(GitError::Invalid(
                    "Path must stay inside the worktree".into(),
                ));
            }
            let meta = std::fs::symlink_metadata(&resolved).map_err(&failed)?;
            let result = if meta.file_type().is_symlink() {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::FileTypeExt;
                    if meta.file_type().is_symlink_dir() {
                        std::fs::remove_dir(&resolved)
                    } else {
                        std::fs::remove_file(&resolved)
                    }
                }
                #[cfg(not(windows))]
                std::fs::remove_file(&resolved)
            } else if meta.is_dir() {
                std::fs::remove_dir_all(&resolved)
            } else {
                std::fs::remove_file(&resolved)
            };
            result.map_err(failed)?;
        }
    }
    Ok(())
}

pub fn commit(worktree: &Path, message: &str) -> Result<(), GitError> {
    if message.trim().is_empty() {
        return Err(GitError::Invalid("Commit message is empty".into()));
    }
    run_git_stdin(worktree, &["commit", "-F", "-"], message).map(|_| ())
}

pub fn commit_command_text(message: &str) -> String {
    format!("git commit -m '{}'", message.replace('\'', "''"))
}
