use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{default_branch, run_git, GitError};

impl super::Runner {
    pub fn add_worktree_with<F>(
        &self,
        repo: &str,
        slug: &str,
        branch: &str,
        base: &str,
        new_branch: bool,
        capture: &mut F,
    ) -> Result<String, GitError>
    where
        F: FnMut(&Path, &[std::ffi::OsString]) -> Result<String, GitError>,
    {
        let (host, repo, root) = self.host_context(repo)?;
        if slug.is_empty()
            || !slug.as_bytes()[0].is_ascii_alphanumeric()
            || !slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(super::remote_refusal());
        }
        super::validate_ref_argument(branch)?;
        super::validate_ref_argument(base)?;
        if branch.is_empty() || base.is_empty() {
            return Err(super::remote_refusal());
        }
        let path = super::posix_path(&format!("{root}/{slug}"))?;
        let args = if new_branch {
            vec!["worktree", "add", "-b", branch, &path, base]
        } else {
            vec!["worktree", "add", &path, branch]
        };
        let (program, argv) = crate::hosts::exec::host_argv(host, Some(&repo), "git", &args)
            .map_err(|_| super::remote_refusal())?;
        capture(&program, &argv).map_err(|_| super::remote_refusal())?;
        Ok(path)
    }

    pub fn remove_worktree_with<F>(
        &self,
        repo: &str,
        path: &str,
        _force: bool,
        capture: &mut F,
    ) -> Result<(), GitError>
    where
        F: FnMut(&Path, &[std::ffi::OsString]) -> Result<String, GitError>,
    {
        let (host, repo, root) = self.host_context(repo)?;
        let descendant = |path: &str| -> Result<String, GitError> {
            let path = super::posix_path(path)?;
            if !path.starts_with(&format!("{root}/")) {
                return Err(super::remote_refusal());
            }
            Ok(path)
        };
        let path = descendant(path)?;
        let (program, argv) =
            crate::hosts::exec::host_argv(host, Some(&repo), "realpath", &["-e", "--", &path])
                .map_err(|_| super::remote_refusal())?;
        let output = capture(&program, &argv).map_err(|_| super::remote_refusal())?;
        // Exactly one POSIX pathname, optionally terminated by one LF. Do not trim untrusted output.
        let resolved = descendant(output.strip_suffix('\n').unwrap_or(&output))?;
        if resolved != path {
            return Err(super::remote_refusal());
        }
        let (program, argv) = crate::hosts::exec::host_argv(
            host,
            Some(&resolved),
            "git",
            &["status", "--porcelain", "--untracked-files=all"],
        )
        .map_err(|_| super::remote_refusal())?;
        if !capture(&program, &argv)
            .map_err(|_| super::remote_refusal())?
            .is_empty()
        {
            return Err(super::remote_refusal());
        }
        // Never force, prune, rm, or retry: Git remains the final guard against dirty/untracked worktrees.
        let (program, argv) = crate::hosts::exec::host_argv(
            host,
            Some(&repo),
            "git",
            &["worktree", "remove", &resolved],
        )
        .map_err(|_| super::remote_refusal())?;
        capture(&program, &argv).map_err(|_| super::remote_refusal())?;
        Ok(())
    }
}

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
    use crate::git::{GitError, Runner};
    use crate::hosts::exec::host_argv;
    use crate::model::{Host, HostKind};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    // S-VM-10. Assumed green seam (no implementation in this red package):
    // Runner::Host(Host)
    // add_worktree_with<F>(&self, repo: &str, slug: &str, branch: &str, base: &str,
    //   new_branch: bool, capture: &mut F) -> Result<String, GitError>
    // remove_worktree_with<F>(&self, repo: &str, path: &str, force: bool,
    //   capture: &mut F) -> Result<(), GitError>
    // where F: FnMut(&Path, &[OsString]) -> Result<String, GitError>.
    // The callback is the ONLY execution boundary: synthetic responses, never a host process.
    // Success returns the normalized absolute Linux target, not a Windows PathBuf.
    struct HostCall {
        program: PathBuf,
        argv: Vec<OsString>,
    }

    fn host(kind: HostKind) -> Host {
        Host {
            id: "synthetic-host".into(),
            kind,
            name: "Synthetic".into(),
            distro: Some("Ubuntu".into()),
            enabled: true,
            target: Some("test-box".into()),
            work_root: Some("/srv//work/./".into()),
        }
    }

    fn record(calls: &mut Vec<HostCall>, program: &Path, argv: &[OsString]) {
        calls.push(HostCall {
            program: program.to_path_buf(),
            argv: argv.to_vec(),
        });
    }

    fn expect_call(call: &HostCall, host: &Host, program: &str, args: &[&str]) {
        let expected = host_argv(host, Some("/srv/repos/project"), program, args).unwrap();
        // Never dump program/argv in diagnostics.
        assert!(call.program == expected.0, "transport executable differs");
        assert!(call.argv == expected.1, "transport arguments differ");
    }

    // S-VM-10: create from the project's host repo, never its local checkout.
    #[test]
    fn remote_worktree_under_work_root_only() {
        for kind in [HostKind::Wsl, HostKind::Docker, HostKind::Ssh] {
            let h = host(kind);
            for new_branch in [true, false] {
                let mut calls = Vec::new();
                let result = Runner::Host(h.clone())
                    .add_worktree_with(
                        "/srv//repos/./project/",
                        "session-17",
                        "topic/test",
                        "main",
                        new_branch,
                        &mut |program: &Path, argv: &[OsString]| {
                            record(&mut calls, program, argv);
                            Ok(String::new())
                        },
                    )
                    .unwrap();
                assert!(
                    result == "/srv/work/session-17",
                    "normalized confined target"
                );
                assert!(calls.len() == 1, "one create, no unrelated probe");
                let args = if new_branch {
                    vec![
                        "worktree",
                        "add",
                        "-b",
                        "topic/test",
                        "/srv/work/session-17",
                        "main",
                    ]
                } else {
                    vec!["worktree", "add", "/srv/work/session-17", "topic/test"]
                };
                expect_call(&calls[0], &h, "git", &args);
            }
            // All refusals happen before the injected executor is reached.
            let mut cases = Vec::new();
            for slug in [
                "",
                ".",
                "..",
                "../escape",
                "a/b",
                "/outside",
                "a\\b",
                "a b",
                "a;b",
                "a\nb",
                "a\tb",
                "a\0b",
                "-option",
            ] {
                cases.push((h.clone(), "/srv/repos/project", slug, "topic", "main"));
            }
            for repo in [
                "",
                "relative/repo",
                "/",
                "/srv/../repo",
                "/srv/repo\n",
                "/srv/repo\0",
            ] {
                cases.push((h.clone(), repo, "session-17", "topic", "main"));
            }
            for root in [
                None,
                Some("/"),
                Some("relative"),
                Some("/srv/../work"),
                Some("/srv/work\n"),
            ] {
                let mut invalid = h.clone();
                invalid.work_root = root.map(str::to_owned);
                cases.push((invalid, "/srv/repos/project", "session-17", "topic", "main"));
            }
            let mut disabled = h.clone();
            disabled.enabled = false;
            cases.push((
                disabled,
                "/srv/repos/project",
                "session-17",
                "topic",
                "main",
            ));
            cases.push((
                h.clone(),
                "/srv/repos/project",
                "session-17",
                "-branch",
                "main",
            ));
            cases.push((
                h.clone(),
                "/srv/repos/project",
                "session-17",
                "topic",
                "-base",
            ));
            for (invalid, repo, slug, branch, base) in cases {
                let mut calls = Vec::new();
                let result = Runner::Host(invalid).add_worktree_with(
                    repo,
                    slug,
                    branch,
                    base,
                    true,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        Ok(String::new())
                    },
                );
                assert!(result.is_err(), "invalid create must fail closed");
                assert!(calls.is_empty(), "refused create must not execute");
            }
        }
    }

    // S-VM-10: strict descendant before AND after realpath, with the same stored target identity.
    #[test]
    fn remote_delete_outside_root_refused() {
        // An optional read-only dirtiness check may run in the resolved worktree,
        // or use -C from the guarded repository, before Git removes it without force.
        fn expect_status(call: &HostCall, h: &Host) {
            let target = "/srv/work/session-17";
            let allowed = ["--porcelain", "--porcelain=v1", "--porcelain=v2"]
                .into_iter()
                .any(|format| {
                    [false, true].into_iter().any(|all_untracked| {
                        let mut args = vec!["status", format];
                        if all_untracked {
                            args.push("--untracked-files=all");
                        }
                        let in_worktree = host_argv(h, Some(target), "git", &args).unwrap();
                        let mut from_repo = vec!["-C", target];
                        from_repo.extend(args);
                        let in_repo =
                            host_argv(h, Some("/srv/repos/project"), "git", &from_repo).unwrap();
                        [in_worktree, in_repo]
                            .into_iter()
                            .any(|expected| call.program == expected.0 && call.argv == expected.1)
                    })
                });
            assert!(allowed, "only a guarded git status may precede removal");
        }

        for kind in [HostKind::Wsl, HostKind::Docker, HostKind::Ssh] {
            let h = host(kind);
            let mut invalid_hosts = Vec::new();
            let mut disabled = h.clone();
            disabled.enabled = false;
            invalid_hosts.push((disabled, "/srv/repos/project"));
            for repo in ["", "relative/repo", "/", "/srv/../repo", "/srv/repo\n"] {
                invalid_hosts.push((h.clone(), repo));
            }
            for root in [
                None,
                Some("/"),
                Some("relative"),
                Some("/srv/../work"),
                Some("/srv/work\0"),
            ] {
                let mut invalid = h.clone();
                invalid.work_root = root.map(str::to_owned);
                invalid_hosts.push((invalid, "/srv/repos/project"));
            }
            for (invalid, repo) in invalid_hosts {
                let mut calls = Vec::new();
                let result = Runner::Host(invalid).remove_worktree_with(
                    repo,
                    "/srv/work/session-17",
                    true,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        Ok("/srv/work/session-17\n".into())
                    },
                );
                assert!(result.is_err(), "invalid host or repo must fail closed");
                assert!(calls.is_empty(), "invalid delete must not execute");
            }
            let forbidden = [
                "/outside/session-17",
                "/srv/work-sibling/session-17",
                "/srv/work",
                "/srv/work/",
                "/srv/work/.",
                "/srv/work/../outside",
                "relative/session-17",
                "",
                "/",
                "/srv/work/a\nb",
                "/srv/work/a\rb",
                "/srv/work/a\tb",
                "/srv/work/a\0b",
            ];
            for path in forbidden {
                let mut calls = Vec::new();
                let result = Runner::Host(h.clone()).remove_worktree_with(
                    "/srv/repos/project",
                    path,
                    true,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        Ok("/srv/work/session-17\n".into())
                    },
                );
                assert!(result.is_err(), "lexical escape must be refused");
                assert!(
                    calls.is_empty(),
                    "lexical refusal must not execute even realpath"
                );
            }
            for resolved in forbidden.into_iter().chain([
                // Even another registered worktree of this repo under the same root is unrelated.
                "/srv/work/sibling-registered",
                "/srv/work/resolved-17",
                "/srv/work/session-17\n/extra",
                "  /srv/work/session-17",
                "/srv/work/session-17\n\n",
            ]) {
                let mut calls = Vec::new();
                let result = Runner::Host(h.clone()).remove_worktree_with(
                    "/srv/repos/project",
                    "/srv/work/session-17",
                    true,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        Ok(format!("{resolved}\n"))
                    },
                );
                assert!(
                    result.is_err(),
                    "resolved escape or identity substitution must be refused"
                );
                assert!(calls.len() == 1, "no delete after unsafe realpath output");
                expect_call(
                    &calls[0],
                    &h,
                    "realpath",
                    &["-e", "--", "/srv/work/session-17"],
                );
            }
            // Git's ordinary refusal protects tracked changes and untracked files;
            // a preflight status is optional and cannot replace unforced removal.
            for git_refuses in [false, true] {
                let mut calls = Vec::new();
                let remove = host_argv(
                    &h,
                    Some("/srv/repos/project"),
                    "git",
                    &["worktree", "remove", "/srv/work/session-17"],
                )
                .unwrap();
                let result = Runner::Host(h.clone()).remove_worktree_with(
                    "/srv//repos/./project/",
                    "/srv//work/./session-17/",
                    false,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        if calls.len() == 1 {
                            Ok("/srv/work/session-17\n".into())
                        } else if program == remove.0 && argv == remove.1 {
                            if git_refuses {
                                Err(GitError::Invalid("synthetic dirty worktree refusal".into()))
                            } else {
                                Ok(String::new())
                            }
                        } else {
                            expect_status(calls.last().unwrap(), &h);
                            Ok(String::new())
                        }
                    },
                );
                assert!(
                    result.is_err() == git_refuses,
                    "confined deletion must preserve Git's refusal"
                );
                assert!(
                    matches!(calls.len(), 2 | 3),
                    "resolution, optional status, then exactly one removal"
                );
                expect_call(
                    &calls[0],
                    &h,
                    "realpath",
                    &["-e", "--", "/srv/work/session-17"],
                );
                if calls.len() == 3 {
                    expect_status(&calls[1], &h);
                }
                expect_call(
                    calls.last().unwrap(),
                    &h,
                    "git",
                    &["worktree", "remove", "/srv/work/session-17"],
                );
            }
            let mut calls = Vec::new();
            let result = Runner::Host(h).remove_worktree_with(
                "/srv/repos/project",
                "/srv/work/session-17",
                true,
                &mut |program: &Path, argv: &[OsString]| {
                    record(&mut calls, program, argv);
                    Err(GitError::Invalid("synthetic realpath failure".into()))
                },
            );
            assert!(result.is_err(), "realpath failure must fail closed");
            assert!(
                calls.len() == 1,
                "no delete or prune after realpath failure"
            );
        }
    }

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
