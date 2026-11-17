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
            let result = if resolved.is_dir() {
                std::fs::remove_dir_all(&resolved)
            } else {
                std::fs::remove_file(&resolved)
            };
            result.map_err(|error| GitError::Failed {
                args: format!("discard {path}"),
                stderr: error.to_string(),
            })?;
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
