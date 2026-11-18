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
    refreshed_base_commit(repo, base).map(|_| ())
}

/// Fetches the base and returns a pinned commit without moving a checked-out branch.
pub fn refreshed_base_commit(repo: &Path, base: &str) -> Result<String, GitError> {
    refresh_local_base_with_timeout(repo, base, std::time::Duration::from_secs(30))
}

fn refresh_local_base_with_timeout(
    repo: &Path,
    base: &str,
    timeout: std::time::Duration,
) -> Result<String, GitError> {
    super::validate_ref_argument(base)?;
    let local = base.strip_prefix("refs/heads/").unwrap_or(base);
    let is_local = run_git(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{local}"),
        ],
    )
    .is_ok();
    let remote_base = base.strip_prefix("refs/remotes/").unwrap_or(base);
    let remote_ref = if is_local {
        None
    } else {
        run_git(repo, &["remote"])?
            .lines()
            .filter_map(|remote| {
                remote_base
                    .strip_prefix(&format!("{remote}/"))
                    .map(|branch| (remote.to_owned(), branch.to_owned()))
            })
            .max_by_key(|(remote, _)| remote.len())
    };
    if !is_local && remote_ref.is_none() {
        return run_git(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{base}^{{commit}}"),
            ],
        )
        .map(|commit| commit.trim().to_owned());
    }
    let remote = if let Some((remote, _)) = &remote_ref {
        remote.clone()
    } else {
        run_git(
            repo,
            &["config", "--get", &format!("branch.{local}.remote")],
        )
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "origin".into())
    };
    let source = if let Some((_, branch)) = &remote_ref {
        format!("refs/heads/{branch}")
    } else {
        run_git(repo, &["config", "--get", &format!("branch.{local}.merge")])
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("refs/heads/{local}"))
    };
    if !source.starts_with("refs/heads/") {
        return Err(GitError::Invalid(format!(
            "Invalid base upstream: {source}"
        )));
    }
    run_git(repo, &["check-ref-format", &source])?;
    // A local upstream already names a current local commit and needs no network fetch.
    if remote == "." {
        return run_git(
            repo,
            &["rev-parse", "--verify", &format!("{source}^{{commit}}")],
        )
        .map(|commit| commit.trim().to_owned());
    }
    let fetch = |args: &[&str]| {
        let output =
            crate::proc::run_capture(super::command(repo, args), timeout).ok_or_else(|| {
                GitError::Failed {
                    args: args.join(" "),
                    stderr: "git fetch could not start or exceeded its timeout".into(),
                }
            })?;
        if !output.success {
            return Err(GitError::Failed {
                args: args.join(" "),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(())
    };
    let destination = format!(
        "refs/remotes/{remote}/{}",
        source
            .strip_prefix("refs/heads/")
            .expect("validated source")
    );
    run_git(repo, &["check-ref-format", &destination])?;
    let remote_spec = format!("{source}:{destination}");
    let local_spec = format!("{source}:refs/heads/{local}");
    let mut args = vec!["fetch", "--refmap=", "--", &remote, &remote_spec];
    if is_local && checked_out_at(repo, local)?.is_none() {
        args.push(&local_spec);
    }
    fetch(&args)?;
    run_git(
        repo,
        &[
            "rev-parse",
            "--verify",
            &format!("{destination}^{{commit}}"),
        ],
    )
    .map(|commit| commit.trim().to_owned())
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

#[cfg(test)]
mod tests {
    // S-SE-5: an accepting but silent HTTP remote cannot hold the worktree lock indefinitely.
    #[test]
    fn g2_refresh_dead_remote_is_bounded() {
        use super::*;
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        use std::time::{Duration, Instant};
        let repo = crate::testing::TestRepo::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/silent.git", listener.local_addr().unwrap());
        run_git(&repo.path, &["remote", "add", "origin", &url]).unwrap();
        run_git(&repo.path, &["config", "http.proxy", ""]).unwrap();
        let accepted = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (server_accepted, server_done) = (accepted.clone(), done.clone());
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut connections = Vec::new();
            while !server_done.load(Ordering::SeqCst) && Instant::now() < deadline {
                match listener.accept() {
                    Ok((socket, _)) => {
                        server_accepted.store(true, Ordering::SeqCst);
                        connections.push(socket);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => panic!("{error}"),
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let start = Instant::now();
        let result = refresh_local_base_with_timeout(&repo.path, "develop", Duration::from_secs(2));
        let elapsed = start.elapsed();
        done.store(true, Ordering::SeqCst);
        server.join().unwrap();
        assert!(
            accepted.load(Ordering::SeqCst),
            "Git must reach the silent remote"
        );
        assert!(
            elapsed < Duration::from_secs(10),
            "fetch exceeded injected timeout: {elapsed:?}"
        );
        assert!(result.unwrap_err().to_string().contains("timeout"));
    }
}
