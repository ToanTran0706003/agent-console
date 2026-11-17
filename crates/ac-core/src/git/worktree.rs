use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{default_branch, run_git, GitError};

fn path_arg(path: &Path) -> Result<&str, GitError> {
    path.to_str()
        .ok_or_else(|| GitError::Invalid("worktree path is not valid UTF-8".into()))
}

pub fn add_worktree(
    repo: &Path,
    path: &Path,
    branch: &str,
    base: &str,
    new_branch: bool,
) -> Result<(), GitError> {
    let path = path_arg(path)?;
    let args = if new_branch {
        vec!["worktree", "add", "-b", branch, path, base]
    } else {
        vec!["worktree", "add", path, branch]
    };
    run_git(repo, &args).map(|_| ())
}

pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), GitError> {
    let path = path_arg(path)?;
    let args = if force {
        vec!["worktree", "remove", "--force", path]
    } else {
        vec!["worktree", "remove", path]
    };
    run_git(repo, &args).map(|_| ())
}

pub fn rename_branch(worktree: &Path, old: &str, new: &str) -> Result<(), GitError> {
    run_git(worktree, &["branch", "-m", old, new]).map(|_| ())
}

pub fn delete_branch(repo: &Path, branch: &str) -> Result<bool, GitError> {
    match run_git(repo, &["branch", "-d", branch]) {
        Ok(_) => Ok(true),
        Err(GitError::Failed { stderr, .. }) if stderr.contains("not fully merged") => Ok(false),
        Err(error) => Err(error),
    }
}

/// The worktree (the main one included) that has `branch` checked out, as an OS path: git refuses a second one on it.
pub fn checked_out_at(repo: &Path, branch: &str) -> Result<Option<String>, GitError> {
    let list = run_git(repo, &["worktree", "list", "--porcelain"])?;
    let wanted = format!("branch refs/heads/{branch}");
    // one block per worktree, `worktree <path>` first; git writes the path with `/`
    let found = list
        .split("\n\n")
        .filter(|block| block.lines().any(|line| line == wanted))
        .find_map(|block| {
            block
                .lines()
                .find_map(|line| line.strip_prefix("worktree "))
        });
    Ok(found.map(|path| {
        Path::new(path)
            .components()
            .collect::<PathBuf>()
            .to_string_lossy()
            .into_owned()
    }))
}

pub fn list_branches(repo: &Path) -> Result<Vec<String>, GitError> {
    let all = run_git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    // Local names can contain slashes, and Git may shorten origin/HEAD to origin.
    // Keep the full namespace when identifying locals and remote HEAD aliases.
    let refs = run_git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(refname:short)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let mut locals = BTreeSet::new();
    let mut remote_heads = BTreeSet::new();
    for (reference, short) in refs.lines().filter_map(|line| line.split_once('\0')) {
        if reference.starts_with("refs/heads/") {
            locals.insert(short.to_string());
        } else if reference.ends_with("/HEAD") {
            remote_heads.insert(short.to_string());
        }
    }
    let mut remotes: BTreeSet<String> = all
        .lines()
        .filter(|name| !locals.contains(*name) && !remote_heads.contains(*name))
        .filter(|name| {
            !name
                .split_once('/')
                .is_some_and(|(_, branch)| locals.contains(branch))
        })
        .map(str::to_string)
        .collect();
    let default = default_branch(repo)?;
    let mut branches = Vec::new();
    if locals.remove(&default) {
        branches.push(default);
    } else if let Some(remote) = remotes
        .iter()
        .find(|name| {
            name.split_once('/')
                .is_some_and(|(_, branch)| branch == default)
        })
        .cloned()
    {
        remotes.remove(&remote);
        branches.push(remote);
    }
    branches.extend(locals);
    branches.extend(remotes);
    Ok(branches)
}
