use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{default_branch, run_git, GitError};

fn path_arg(path: &Path) -> Result<&str, GitError> {
    path.to_str()
        .ok_or_else(|| GitError::Invalid("worktree path is not valid UTF-8".into()))
}

/// Fetch without a force refspec: Git rejects a non-FF update or a branch checked out anywhere.
/// Remote selection follows the local branch's tracking configuration, falling back to origin.
pub fn refresh_local_base(repo: &Path, base: &str) -> Result<(), GitError> {
    super::validate_ref_argument(base)?;
    let local = base.strip_prefix("refs/heads/").unwrap_or(base);
    if run_git(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{local}"),
        ],
    )
    .is_err()
    {
        return Ok(()); // A remote ref or commit has no local branch to advance.
    }
    let remote = run_git(
        repo,
        &["config", "--get", &format!("branch.{local}.remote")],
    )
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "origin".into());
    let source = run_git(repo, &["config", "--get", &format!("branch.{local}.merge")])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("refs/heads/{local}"));
    if !source.starts_with("refs/heads/") {
        return Err(GitError::Invalid(format!(
            "Invalid base upstream: {source}"
        )));
    }
    run_git(repo, &["check-ref-format", &source])?;
    if checked_out_at(repo, local)?.is_some() {
        // An empty refmap prevents custom remote fetch settings from moving other local refs.
        return run_git(repo, &["fetch", "--refmap=", "--", &remote, &source]).map(|_| ());
    }
    run_git(
        repo,
        &[
            "fetch",
            "--refmap=",
            "--",
            &remote,
            &format!("{source}:refs/heads/{local}"),
        ],
    )
    .map(|_| ())
}

pub fn add_worktree(
    repo: &Path,
    path: &Path,
    branch: &str,
    base: &str,
    new_branch: bool,
) -> Result<(), GitError> {
    super::validate_ref_argument(base)?;
    super::validate_ref_argument(branch)?;
    let path = path_arg(path)?;
    let args = if new_branch {
        vec!["worktree", "add", "-b", branch, path, base]
    } else {
        vec!["worktree", "add", path, branch]
    };
    run_git(repo, &args).map(|_| ())
}

pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), GitError> {
    let dir = path;
    let path = path_arg(path)?;
    if !dir.exists() {
        // The user deleted the folder by hand; git refuses `remove` on it, `prune` drops the stale registration.
        return run_git(repo, &["worktree", "prune"]).map(|_| ());
    }
    let args = if force {
        vec!["worktree", "remove", "--force", path]
    } else {
        vec!["worktree", "remove", path]
    };
    run_git(repo, &args)?;
    // Git reports success but leaves the folder when it holds a junction it will not cross. What is left is only links
    // (git refused anything else); std's remove_dir_all unlinks junctions/symlinks without following them.
    if dir.exists() {
        if let Err(error) = std::fs::remove_dir_all(dir) {
            tracing::warn!(path = %dir.display(), %error, "worktree removed but its folder is left");
        }
    }
    Ok(())
}

pub fn rename_branch(worktree: &Path, old: &str, new: &str) -> Result<(), GitError> {
    super::validate_ref_argument(old)?;
    super::validate_ref_argument(new)?;
    run_git(worktree, &["branch", "-m", old, new]).map(|_| ())
}

pub fn delete_branch(repo: &Path, branch: &str) -> Result<bool, GitError> {
    super::validate_ref_argument(branch)?;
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
