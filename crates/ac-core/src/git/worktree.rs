use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{run_git, GitError};
use crate::model::BranchMergeProof;

const ADD_REMOTE_WORKTREE: &str = r#"
    trusted_work_root "$1" || exit 97
    shift
    exec git -c core.hooksPath=/dev/null -c core.fsmonitor=false "$@"
"#;

// Keep the canonical-path checks and the mutating command in the same remote invocation.
const REMOVE_REMOTE_WORKTREE: &str = r#"
    trusted_work_root "$1" || exit 97
    [ "${2%/*}" = "$root" ] || exit 97
    if [ ! -e "$2" ] && [ ! -L "$2" ]; then
        ls -A -- "$root" >/dev/null || exit 97
        exit 0
    fi
    verify_worktree "$1" "$2" "$3" || exit 97
    changes=$(git -C "$2" -c core.fsmonitor=false status --porcelain --untracked-files=all --ignored=matching) || exit 97
    [ -z "$changes" ] || exit 97
    verify_worktree "$1" "$2" "$3" || exit 97
    identity=$(stat --printf='%d:%i:%W,' -- "$2" "$admin" "$2/.git") || exit 97
    if [ "$4" = check ]; then printf '%s' "$identity"; exit 0; fi
    [ -z "$5" ] || [ "$identity" = "$5" ] || exit 97
    git -C "$3" -c core.fsmonitor=false worktree remove "$2" || exit 97
    printf removed
"#;

fn remove_remote_script() -> String {
    format!(
        "{}{}{}",
        super::TRUSTED_WORK_ROOT,
        super::WORKTREE_GUARD,
        REMOVE_REMOTE_WORKTREE
    )
}

fn add_remote_script() -> String {
    format!("{}{}", super::TRUSTED_WORK_ROOT, ADD_REMOTE_WORKTREE)
}

impl super::Runner {
    // The plan fixes this signature (S-CW-10 adds `track` after `new_branch`).
    #[allow(clippy::too_many_arguments)]
    pub fn add_worktree_with<F>(
        &self,
        repo: &str,
        slug: &str,
        branch: &str,
        base: &str,
        new_branch: bool,
        track: bool,
        capture: &mut F,
    ) -> Result<String, GitError>
    where
        F: FnMut(&Path, &[std::ffi::OsString]) -> Result<String, GitError>,
    {
        let (host, repo, root) = self.host_context(repo)?;
        // `--track` only makes sense for a new branch from a remote-tracking ref (S-CW-10).
        if track && !new_branch {
            return Err(super::remote_refusal());
        }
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
        let args = if track {
            vec!["worktree", "add", "--track", "-b", branch, &path, base]
        } else if new_branch {
            vec!["worktree", "add", "-b", branch, &path, base]
        } else {
            vec!["worktree", "add", &path, branch]
        };
        let script = add_remote_script();
        let args = [["-c", &script, "sh", &root].as_slice(), &args].concat();
        let (program, argv) = crate::hosts::exec::host_argv(host, Some(&repo), "sh", &args)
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
    ) -> Result<bool, GitError>
    where
        F: FnMut(&Path, &[std::ffi::OsString]) -> Result<String, GitError>,
    {
        self.worktree_operation(repo, path, None, capture)
            .map(|result| result == "removed")
    }

    pub(crate) fn worktree_operation<F>(
        &self,
        repo: &str,
        path: &str,
        expected: Option<&str>,
        capture: &mut F,
    ) -> Result<String, GitError>
    where
        F: FnMut(&Path, &[std::ffi::OsString]) -> Result<String, GitError>,
    {
        let check = expected == Some("");
        let (host, repo, root) = self.host_context(repo)?;
        let path = super::posix_path(path)?;
        if path.rsplit_once('/').map(|(parent, _)| parent) != Some(root.as_str()) {
            return Err(super::remote_refusal());
        }
        let script = remove_remote_script();
        let mut args = vec!["-c", &script, "sh", &root, &path, &repo];
        if let Some(identity) = expected {
            args.extend([if check { "check" } else { "remove" }, identity]);
        }
        let (program, argv) = crate::hosts::exec::host_argv(host, Some(&repo), "sh", &args)
            .map_err(|_| super::remote_refusal())?;
        let result = capture(&program, &argv).map_err(|_| super::remote_refusal())?;
        if check || result.is_empty() || result == "removed" {
            Ok(result)
        } else {
            Err(super::remote_refusal())
        }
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
        return Err(GitError::InvalidBaseUpstream(source));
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
    run_git(repo, &args)
        .map(|_| ())
        .map_err(|error| branch_refusal(error, branch, new_branch))
}

/// `git worktree add --track -b <local> <path> <remote_ref>`: a local branch that tracks the remote one, never a
/// detached HEAD (S-CW-10). "a branch named '<local>' already exists" maps to BranchExists, as in `add_worktree`.
pub fn add_tracking_worktree(
    repo: &Path,
    path: &Path,
    local: &str,
    remote_ref: &str,
) -> Result<(), GitError> {
    super::validate_ref_argument(local)?;
    super::validate_ref_argument(remote_ref)?;
    let path = path_arg(path)?;
    run_git(
        repo,
        &["worktree", "add", "--track", "-b", local, path, remote_ref],
    )
    .map(|_| ())
    .map_err(|error| branch_refusal(error, local, true))
}

/// Git's refusal of `worktree add` on `branch` with its own code: a new branch that exists, or a branch checked out
/// elsewhere. Any other failure stays as Git said it.
fn branch_refusal(error: GitError, branch: &str, new_branch: bool) -> GitError {
    use crate::error::ErrorCode;

    let GitError::Failed { stderr, .. } = &error else {
        return error;
    };
    let last_line = stderr.lines().last();
    let code = if new_branch
        && last_line == Some(format!("fatal: a branch named '{branch}' already exists").as_str())
    {
        ErrorCode::BranchExists
    } else if !new_branch
        && last_line.is_some_and(|line| {
            line.starts_with(&format!("fatal: '{branch}' is already checked out at '"))
                || line.starts_with(&format!(
                    "fatal: '{branch}' is already used by worktree at '"
                ))
        })
    {
        ErrorCode::BranchCheckedOut
    } else {
        return error;
    };
    GitError::BranchRefused {
        code,
        detail: stderr.clone(),
    }
}

/// What a branch name given to Create stands for (S-CW-10). Decided from refs, never from `repo_branches`' list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickedBranch {
    /// `refs/heads/<asked>` exists: `git worktree add <path> <asked>`, as today.
    Local,
    /// `<remote>/<name>` exists only as `refs/remotes/<remote>/<name>`, and `refs/heads/<name>` does not exist:
    /// `git worktree add --track -b <name> <path> refs/remotes/<remote>/<name>`. `commit` is the remote branch's.
    Track {
        local: String,
        remote_ref: String,
        commit: String,
    },
    /// As Track, but `refs/heads/<name>` already exists at the remote branch's commit: `git worktree add <path> <name>`.
    LocalAtRemote { local: String },
    /// None of these: `git worktree add -b <asked> <path> <base>`, as today.
    New,
}

/// `<remote>` is the longest name `git remote` lists such that `asked` starts with `<remote>/`; `<name>` is the rest,
/// never empty and never `HEAD`. `refs/heads/<asked>` wins over a remote reading (a local branch literally named
/// `origin/x` stays Local). Refused with `GitError::BranchRefused { code: ErrorCode::LocalBranchDiffers, .. }` when
/// `refs/heads/<name>` exists at another commit than the remote branch.
pub fn pick_branch(repo: &Path, asked: &str) -> Result<PickedBranch, GitError> {
    pick_branch_with_runner(&super::Runner::Local, repo, asked)
}

pub(crate) fn pick_branch_with_runner(
    runner: &super::Runner,
    repo: &Path,
    asked: &str,
) -> Result<PickedBranch, GitError> {
    super::validate_ref_argument(asked)?;
    if ref_commit(runner, repo, &format!("refs/heads/{asked}"))?.is_some() {
        return Ok(PickedBranch::Local);
    }
    let remotes = runner.run_git(repo, &["remote"])?;
    let remote = remotes
        .lines()
        .map(str::trim)
        .filter(|remote| !remote.is_empty())
        .filter_map(|remote| {
            asked
                .strip_prefix(remote)
                .and_then(|rest| rest.strip_prefix('/'))
                .map(|name| (remote, name))
        })
        .max_by_key(|(remote, _)| remote.len());
    let Some((remote, name)) = remote.filter(|(_, name)| !name.is_empty() && *name != "HEAD")
    else {
        return Ok(PickedBranch::New);
    };
    let remote_ref = format!("refs/remotes/{remote}/{name}");
    let Some(commit) = ref_commit(runner, repo, &remote_ref)? else {
        return Ok(PickedBranch::New);
    };
    match ref_commit(runner, repo, &format!("refs/heads/{name}"))? {
        None => Ok(PickedBranch::Track {
            local: name.to_owned(),
            remote_ref,
            commit,
        }),
        Some(local) if local == commit => Ok(PickedBranch::LocalAtRemote {
            local: name.to_owned(),
        }),
        Some(_) => Err(GitError::BranchRefused {
            code: crate::error::ErrorCode::LocalBranchDiffers,
            detail: format!("local branch {name} is not at {remote}/{name}"),
        }),
    }
}

/// The commit a full ref name points at, or None when the ref does not exist (`rev-parse` exit 1 is an answer).
fn ref_commit(
    runner: &super::Runner,
    repo: &Path,
    reference: &str,
) -> Result<Option<String>, GitError> {
    let commit = runner.run_git_allow_codes(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{reference}^{{commit}}"),
        ],
        &[0, 1],
    )?;
    let commit = commit.trim();
    Ok((!commit.is_empty()).then(|| commit.to_owned()))
}

/// `git rev-parse --verify --quiet refs/heads/<branch>`: exit 1 is `false`, not an error.
pub fn local_branch_exists(repo: &Path, branch: &str) -> Result<bool, GitError> {
    let found = super::run_git_allow_codes(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
        &[0, 1],
    )?;
    Ok(!found.trim().is_empty())
}

/// Whether Git can no longer treat `worktree` as a worktree of `repo` (S-SB-7). True when:
///  - `repo` does not exist (moved or renamed);
///  - or `worktree` exists and: its `.git` does not exist; or `git rev-parse --path-format=absolute --show-toplevel
///    --git-common-dir`, run in it, exits non-zero (the `.git` file points at an admin entry that is gone, or cannot be
///    read); or it answers another top level than `worktree`, or another common folder than the same command answers
///    in `repo` (Git found an enclosing repository, or the folder belongs to another one).
///
/// False when `worktree` is gone and `repo` exists: today's registration path handles that. Folders are compared after
/// `canonicalize`, case-insensitively on Windows. A git that cannot be started is an error, never "broken".
pub fn is_broken(repo: &Path, worktree: &Path) -> Result<bool, GitError> {
    const ARGS: [&str; 4] = [
        "rev-parse",
        "--path-format=absolute",
        "--show-toplevel",
        "--git-common-dir",
    ];
    let exists = |path: &Path| {
        path.try_exists()
            .map_err(|error| super::io_error(&ARGS, error))
    };
    if !exists(repo)? {
        return Ok(true);
    }
    if !exists(worktree)? {
        return Ok(false);
    }
    match worktree.join(".git").symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(super::io_error(&ARGS, error)),
        Ok(_) => {}
    }
    // `None` when Git answered with a non-zero exit: it cannot read the folder as a repository.
    let answer = |cwd: &Path| -> Result<Option<(PathBuf, PathBuf)>, GitError> {
        let output = super::command(cwd, &ARGS).output().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound && cwd.is_dir() {
                GitError::Missing
            } else {
                super::io_error(&ARGS, error)
            }
        })?;
        if !output.status.success() {
            return Ok(None);
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut lines = stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        let (Some(top), Some(common), None) = (lines.next(), lines.next(), lines.next()) else {
            return Err(GitError::Invalid(format!(
                "unexpected answer from git rev-parse: {}",
                stdout.trim()
            )));
        };
        Ok(Some((
            canonical(Path::new(top))?,
            canonical(Path::new(common))?,
        )))
    };
    let Some((top, common)) = answer(worktree)? else {
        return Ok(true);
    };
    let Some((_, repo_common)) = answer(repo)? else {
        return Ok(true);
    };
    Ok(!same_folder(&top, &canonical(worktree)?) || !same_folder(&common, &repo_common))
}

fn canonical(path: &Path) -> Result<PathBuf, GitError> {
    path.canonicalize()
        .map_err(|error| super::io_error(&["rev-parse"], error))
}

/// Two canonical folders are the same; Windows compares names without case.
fn same_folder(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Registration {
    admin: PathBuf,
    created: std::time::SystemTime,
    checkout: std::time::SystemTime,
    link: std::time::SystemTime,
    head: String,
    backlink: String,
}

/// Bind a retry to the linked checkout and its Git administration directory.
pub(crate) fn registration(repo: &Path, path: &Path) -> crate::Result<String> {
    let invalid = || crate::CoreError::Conflict("worktree registration changed".into());
    let metadata = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        other => other?,
    };
    if !metadata.is_dir() || metadata.is_symlink() {
        return Err(invalid());
    }
    let dot = path.join(".git");
    let link = dot.symlink_metadata()?;
    if !link.is_file() {
        return Err(invalid());
    }
    let admin = canonical(Path::new(
        run_git(path, &["rev-parse", "--absolute-git-dir"])?.trim(),
    ))?;
    let common = canonical(Path::new(
        run_git(
            repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?
        .trim(),
    ))?;
    if !admin
        .parent()
        .is_some_and(|p| same_folder(p, &common.join("worktrees")))
    {
        return Err(invalid());
    }
    let backlink = std::fs::read_to_string(admin.join("gitdir"))?;
    if !same_folder(&canonical(&admin.join(backlink.trim()))?, &canonical(&dot)?) {
        return Err(invalid());
    }
    let head = run_git(path, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    serde_json::to_string(&Registration {
        created: admin.metadata()?.created()?,
        admin,
        checkout: metadata.created()?,
        link: link.created()?,
        head,
        backlink,
    })
    .map_err(|_| invalid())
}

// A missing folder alone does not prove that Git has not reassigned its registration.
pub(crate) fn verify_missing_registration(original: &str) -> crate::Result<()> {
    let invalid = || crate::CoreError::Conflict("worktree registration changed".into());
    let old: Registration = serde_json::from_str(original).map_err(|_| invalid())?;
    if old.admin.try_exists()?
        && (old.admin.metadata()?.created()? != old.created
            || std::fs::read_to_string(old.admin.join("gitdir"))? != old.backlink)
    {
        return Err(invalid());
    }
    Ok(())
}

/// Stored in the journal's registration field before invoking Git, after all deletion checks.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct CleanupAttempt {
    pub registration: String,
    admin: PathBuf,
    admin_created: std::time::SystemTime,
    backlink: String,
    target: CheckoutCleanup,
}

impl CleanupAttempt {
    pub fn new(registration: &str, path: &Path) -> crate::Result<Self> {
        let original: Registration = serde_json::from_str(registration)
            .map_err(|_| crate::CoreError::Conflict("worktree registration changed".into()))?;
        Ok(Self {
            registration: registration.into(),
            admin: original.admin,
            admin_created: original.created,
            backlink: original.backlink,
            target: CheckoutCleanup::new(path)?,
        })
    }

    pub fn pending(&self, path: &Path) -> std::io::Result<bool> {
        let metadata = match self.admin.symlink_metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(error) => return Err(error),
        };
        if !metadata.is_dir() || is_link(&metadata) || metadata.created()? != self.admin_created {
            return Ok(true);
        }
        match std::fs::read_to_string(self.admin.join("gitdir")) {
            Ok(backlink) if backlink == self.backlink => {}
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(error) => return Err(error),
        }
        match FileIdentity::read(path) {
            Ok(identity) if identity == self.target.folder => {}
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        }
        match FileIdentity::read(&path.join(".git")) {
            Ok(identity) => Ok(identity != self.target.git_link),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error),
        }
    }

    pub fn remove(&self, path: &Path) -> Result<(), GitError> {
        match self.admin.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => self.target.finish(path),
            Err(error) => Err(leftover_error(path, error)),
            Ok(_) => Err(leftover_error(
                path,
                cleanup_refusal("worktree registration changed"),
            )),
        }
    }
}

fn leftover_error(path: &Path, source: std::io::Error) -> GitError {
    GitError::LeftoverCleanup {
        path: path.to_path_buf(),
        source,
    }
}

fn cleanup_refusal(reason: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, reason)
}

fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FileIdentity {
    created: std::time::SystemTime,
    volume: u64,
    index: [u8; 16],
}

impl FileIdentity {
    fn read(path: &Path) -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
            };
            Self::from_handle(&open_cleanup_handle(
                path,
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_DELETE,
            )?)
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = path.symlink_metadata()?;
            Ok(Self {
                created: metadata.created()?,
                volume: metadata.dev(),
                index: u128::from(metadata.ino()).to_le_bytes(),
            })
        }
    }

    #[cfg(windows)]
    fn from_handle(file: &std::fs::File) -> std::io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
        };
        let mut info = FILE_ID_INFO::default();
        // SAFETY: the handle and output structure are live for the call.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut info as *mut FILE_ID_INFO).cast(),
                std::mem::size_of_val(&info) as u32,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            created: file.metadata()?.created()?,
            volume: info.VolumeSerialNumber,
            index: info.FileId.Identifier,
        })
    }
}

#[cfg(windows)]
fn open_cleanup_handle(
    path: &Path,
    access: u32,
    share_extra: u32,
) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    std::fs::OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | share_extra)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CheckoutCleanup {
    canonical: PathBuf,
    folder: FileIdentity,
    git_link: FileIdentity,
    git_link_text: String,
}

impl CheckoutCleanup {
    fn new(path: &Path) -> std::io::Result<Self> {
        let metadata = path.symlink_metadata()?;
        let dot = path.join(".git");
        let link = dot.symlink_metadata()?;
        if !metadata.is_dir() || is_link(&metadata) || !link.is_file() || is_link(&link) {
            return Err(cleanup_refusal("worktree folder or Git link changed"));
        }
        Ok(Self {
            canonical: path.canonicalize()?,
            folder: FileIdentity::read(path)?,
            git_link: FileIdentity::read(&dot)?,
            git_link_text: std::fs::read_to_string(dot)?,
        })
    }

    fn finish(&self, path: &Path) -> Result<(), GitError> {
        self.remove(path)
            .map_err(|source| leftover_error(path, source))
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        let metadata = match path.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return self.verify_gone(path)
            }
            other => other?,
        };
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(cleanup_refusal("worktree folder changed"));
        }
        // Keep the verified Windows directory open without delete sharing until it is removed by handle.
        #[cfg(windows)]
        let root = {
            use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_READ_ATTRIBUTES};
            open_cleanup_handle(path, DELETE | FILE_READ_ATTRIBUTES, 0)?
        };
        #[cfg(windows)]
        let owned = !is_link(&root.metadata()?) && FileIdentity::from_handle(&root)? == self.folder;
        #[cfg(not(windows))]
        let owned = FileIdentity::read(path)? == self.folder;
        if !owned || !same_folder(&path.canonicalize()?, &self.canonical) {
            return Err(cleanup_refusal("worktree folder changed"));
        }
        self.check_contents(&self.canonical)?;
        #[cfg(windows)]
        {
            remove_open_checkout(&self.canonical, &root)?;
            drop(root);
        }
        #[cfg(not(windows))]
        std::fs::remove_dir_all(&self.canonical)?;
        self.verify_gone(path)
    }

    fn verify_gone(&self, path: &Path) -> std::io::Result<()> {
        for ancestor in path.ancestors() {
            let metadata = match ancestor.symlink_metadata() {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                other => other?,
            };
            let suffix = path.strip_prefix(ancestor).expect("ancestor is a prefix");
            if ancestor == path
                || !metadata.is_dir()
                || is_link(&metadata)
                || !same_folder(&ancestor.canonicalize()?.join(suffix), &self.canonical)
            {
                return Err(cleanup_refusal(
                    "worktree folder is still present or its path changed",
                ));
            }
            return Ok(());
        }
        Err(cleanup_refusal("worktree folder path cannot be verified"))
    }

    fn check_contents(&self, root: &Path) -> std::io::Result<()> {
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            let (mut head, mut objects, mut refs) = (false, false, false);
            for entry in std::fs::read_dir(&dir)? {
                let entry = entry?;
                let path = entry.path();
                let metadata = entry.metadata()?;
                if is_link(&metadata) {
                    return Err(cleanup_refusal("worktree contains a link or reparse point"));
                }
                let name = entry.file_name();
                if name.eq_ignore_ascii_case(".git")
                    && (dir != root
                        || !metadata.is_file()
                        || FileIdentity::read(&path)? != self.git_link
                        || std::fs::read_to_string(&path)? != self.git_link_text)
                {
                    return Err(cleanup_refusal(
                        "worktree contains a different Git repository",
                    ));
                }
                head |= name.eq_ignore_ascii_case("HEAD");
                objects |= name.eq_ignore_ascii_case("objects") && metadata.is_dir();
                refs |= name.eq_ignore_ascii_case("refs") && metadata.is_dir();
                if metadata.is_dir() {
                    pending.push(path);
                }
            }
            if head && objects && refs {
                return Err(cleanup_refusal("worktree contains a bare Git repository"));
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn remove_open_checkout(path: &Path, root: &std::fs::File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
    };
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the verified directory handle and disposition structure are live for the call.
    let ok = unsafe {
        SetFileInformationByHandle(
            root.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), GitError> {
    let dir = path;
    let path = path_arg(path)?;
    if dir
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        // Remove just this registration. A repository-wide prune can also drop other sessions' worktrees.
        return match run_git(repo, &["worktree", "remove", "--", path]) {
            Err(GitError::Failed { stderr, .. })
                if stderr.ends_with(" is not a working tree")
                    && dir
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                remove_stale_worktree_registration(repo, dir)
            }
            result => result.map(|_| ()),
        };
    }
    let cleanup = CheckoutCleanup::new(dir)
        .map_err(|error| super::io_error(&["worktree", "remove"], error))?;
    // S-SE-5 / S-SE-13: `git worktree remove` follows a junction inside the worktree and deletes the junction's target,
    // with or without --force (proved 01/12/2026 with Git 2.53.0.windows.2). Every junction goes first; git runs only
    // when all of them are gone.
    #[cfg(windows)]
    unlink_junctions(dir)?;
    let args = if force {
        vec!["worktree", "remove", "--force", path]
    } else {
        vec!["worktree", "remove", path]
    };
    run_git(repo, &args)?;
    cleanup.finish(dir)
}

fn remove_stale_worktree_registration(repo: &Path, missing: &Path) -> Result<(), GitError> {
    // Git cannot resolve a path with missing parents. Recover its registered spelling by
    // resolving the existing prefix, then give Git the full path so it removes only that entry.
    for ancestor in missing.ancestors().skip(1) {
        let resolved = match ancestor.canonicalize() {
            Ok(resolved) => resolved,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(super::io_error(&["worktree", "remove"], error)),
        };
        let suffix = missing
            .strip_prefix(ancestor)
            .expect("ancestor is a prefix");
        let registered = resolved.join(suffix);
        match registered.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(super::io_error(&["worktree", "remove"], error)),
            Ok(_) => {
                return Err(GitError::Invalid(
                    "Worktree path is no longer missing".into(),
                ))
            }
        }
        let path = path_arg(&registered)?;
        #[cfg(windows)]
        let git_path = path.replace('\\', "/");
        #[cfg(windows)]
        let path = git_path
            .strip_prefix("//?/UNC/")
            .map(|tail| format!("//{tail}"))
            .unwrap_or_else(|| {
                git_path
                    .strip_prefix("//?/")
                    .unwrap_or(&git_path)
                    .to_owned()
            });
        #[cfg(windows)]
        let path = path.as_str();
        return match run_git(repo, &["worktree", "remove", "--", path]) {
            Err(GitError::Failed { stderr, .. }) if stderr.ends_with(" is not a working tree") => {
                Ok(())
            }
            result => result.map(|_| ()),
        };
    }
    Err(GitError::Invalid(
        "Cannot resolve missing worktree path".into(),
    ))
}

/// Name-surrogate bit of a reparse tag (`IsReparseTagNameSurrogate`): the point stands for another path.
#[cfg(windows)]
const REPARSE_NAME_SURROGATE: u32 = 0x2000_0000;
/// `IO_REPARSE_TAG_SYMLINK`.
#[cfg(windows)]
const REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
#[cfg(windows)]
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// S-SE-5 / S-SE-13: unlinks every junction under `root` (a directory reparse point whose tag is a name surrogate
/// other than a symlink; `remove_dir` removes the link, never its target) and never descends into any name-surrogate
/// point. Directory symlinks are left to git, which does not follow them (proved on Git 2.53.0.windows.2), and
/// unlinking a tracked one would make git refuse a clean worktree. A reparse point that is not a name surrogate (a
/// OneDrive placeholder) is a real folder: walked, never unlinked. Any folder it cannot read, or junction it cannot
/// unlink, is an error, so git never runs over a link that is still there.
#[cfg(windows)]
pub(crate) fn unlink_junctions(root: &Path) -> Result<(), GitError> {
    use std::os::windows::fs::MetadataExt;
    let refuse = |path: &Path, error: std::io::Error| {
        GitError::Invalid(format!(
            "worktree not removed: cannot check or unlink the link {}: {error}",
            path.display()
        ))
    };
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| refuse(&dir, e))? {
            let entry = entry.map_err(|e| refuse(&dir, e))?;
            let path = entry.path();
            // On Windows a DirEntry's metadata comes from the directory listing itself: no file is opened (a big
            // node_modules stays cheap) and no link is followed. Only a reparse point is opened, for its tag.
            let attributes = entry
                .metadata()
                .map_err(|e| refuse(&path, e))?
                .file_attributes();
            let directory = attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
            if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                let tag = reparse_tag(&path).map_err(|e| refuse(&path, e))?;
                if tag & REPARSE_NAME_SURROGATE != 0 {
                    if directory && tag != REPARSE_TAG_SYMLINK {
                        std::fs::remove_dir(&path).map_err(|e| refuse(&path, e))?;
                    }
                    continue;
                }
            }
            if directory {
                pending.push(path);
            }
        }
    }
    Ok(())
}

/// The reparse tag of `path` itself, read through a handle that opens the point, not its target.
/// Its own reader rather than `background.rs`'s: that one takes an already open file and returns its own error type.
#[cfg(windows)]
pub(crate) fn reparse_tag(path: &Path) -> std::io::Result<u32> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileAttributeTagInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_TAG_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = FILE_ATTRIBUTE_TAG_INFO {
        FileAttributes: 0,
        ReparseTag: 0,
    };
    // SAFETY: the handle is live for the call, and `info` is a FILE_ATTRIBUTE_TAG_INFO of the size passed.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(info.ReparseTag)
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

pub fn delete_branch_if_at(repo: &Path, branch: &str, commit: &str) -> Result<(), GitError> {
    delete_branch_at(repo, branch, commit, None)
}

fn delete_branch_at(
    repo: &Path,
    branch: &str,
    commit: &str,
    merge: Option<&BranchMergeProof>,
) -> Result<(), GitError> {
    super::validate_ref_argument(branch)?;
    let source = format!("refs/heads/{branch}");
    if let Some(merge) = merge {
        // The merge target and source tip must still match when Git locks the refs.
        let commands = format!(
            "start\nverify {} {}\noption no-deref\ndelete {source} {commit}\nprepare\ncommit\n",
            merge.target, merge.result,
        );
        return super::run_git_stdin(repo, &["update-ref", "--stdin"], &commands).map(|_| ());
    }
    run_git(repo, &["update-ref", "-d", &source, commit]).map(|_| ())
}

pub(crate) fn local_branch_tip(repo: &Path, branch: &str) -> Result<String, GitError> {
    let reference = format!("refs/heads/{branch}");
    run_git(repo, &["check-ref-format", &reference])?;
    run_git(repo, &["show-ref", "--hash", "--verify", &reference]).map(|tip| tip.trim().to_owned())
}

pub(crate) fn branch_merge_proof(
    repo: &Path,
    branch: &str,
    target_branch: &str,
) -> Option<BranchMergeProof> {
    if branch == target_branch {
        return None;
    }
    let branch_tip = local_branch_tip(repo, branch).ok()?;
    let result = local_branch_tip(repo, target_branch).ok()?;
    let commit = run_git(
        repo,
        &["--no-replace-objects", "cat-file", "commit", &result],
    )
    .ok()?;
    let mut parents = commit
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("parent "));
    let base = parents.next()?.to_owned();
    // A two-parent merge identifies both the previous target and the reviewed source directly.
    if parents.next()? != branch_tip || parents.next().is_some() {
        return None;
    }
    for ancestor in [&base, &branch_tip] {
        run_git(
            repo,
            &[
                "--no-replace-objects",
                "merge-base",
                "--is-ancestor",
                ancestor,
                &result,
            ],
        )
        .ok()?;
    }
    Some(BranchMergeProof {
        target: format!("refs/heads/{target_branch}"),
        base,
        result,
        branch_tip,
    })
}

pub(crate) fn delete_merged_branch_if_at(
    repo: &Path,
    branch: &str,
    verified: &BranchMergeProof,
) -> Result<(), GitError> {
    delete_branch_at(repo, branch, &verified.branch_tip, Some(verified))
}

/// The worktree (the main one included) that has `branch` checked out, as an OS path: git refuses a second one on it.
pub fn checked_out_at(repo: &Path, branch: &str) -> Result<Option<String>, GitError> {
    checked_out_at_with_runner(&super::Runner::Local, repo, branch)
}

pub(crate) fn checked_out_at_with_runner(
    runner: &super::Runner,
    repo: &Path,
    branch: &str,
) -> Result<Option<String>, GitError> {
    let list = runner.run_git(repo, &["worktree", "list", "--porcelain"])?;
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
        if !matches!(runner, super::Runner::Local) {
            return path.to_owned();
        }
        Path::new(path)
            .components()
            .collect::<PathBuf>()
            .to_string_lossy()
            .into_owned()
    }))
}

pub fn list_branches(repo: &Path) -> Result<Vec<String>, GitError> {
    list_branches_with_runner(&super::Runner::Local, repo)
}

pub(crate) fn list_branches_with_runner(
    runner: &super::Runner,
    repo: &Path,
) -> Result<Vec<String>, GitError> {
    // Git's short ref names gain extra components when a tag has the same name.
    let refs = runner.run_git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let mut locals: BTreeSet<String> = refs
        .lines()
        .filter_map(|name| name.strip_prefix("refs/heads/"))
        .map(str::to_string)
        .collect();
    let mut remotes: BTreeSet<String> = refs
        .lines()
        .filter_map(|name| name.strip_prefix("refs/remotes/"))
        .filter(|name| !locals.contains(*name) && !name.ends_with("/HEAD"))
        .filter(|name| {
            !name
                .split_once('/')
                .is_some_and(|(_, branch)| locals.contains(branch))
        })
        .map(str::to_string)
        .collect();
    let default = super::default_branch_with_runner(runner, repo)?;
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
    #[test]
    fn reviewed_delete_cas_keeps_a_source_moved_after_validation() {
        use super::{branch_merge_proof, delete_merged_branch_if_at, local_branch_tip, run_git};
        let repo = crate::testing::TestRepo::new();
        run_git(&repo.path, &["switch", "-c", "source"]).unwrap();
        run_git(&repo.path, &["commit", "--allow-empty", "-m", "source"]).unwrap();
        run_git(&repo.path, &["switch", "main"]).unwrap();
        run_git(&repo.path, &["merge", "--no-ff", "-m", "merged", "source"]).unwrap();
        let verified = branch_merge_proof(&repo.path, "source", "main").unwrap();
        assert!(branch_merge_proof(&repo.path, "main", "main").is_none());
        let moved_tip = local_branch_tip(&repo.path, "main").unwrap();
        run_git(
            &repo.path,
            &[
                "update-ref",
                "refs/heads/source",
                &moved_tip,
                &verified.branch_tip,
            ],
        )
        .unwrap();
        assert!(delete_merged_branch_if_at(&repo.path, "source", &verified).is_err());
        assert_eq!(local_branch_tip(&repo.path, "source").unwrap(), moved_tip);
    }

    #[test]
    fn removes_only_the_stale_registration_when_the_worktree_parent_is_missing() {
        let repo = crate::testing::TestRepo::new();
        let root = repo.dir.path();
        // A configured worktree root can be relative to the repository.
        let missing = repo.path.join("..").join("missing").join("checkout");
        let sibling = root.join("sibling").join("checkout");
        super::add_worktree(&repo.path, &missing, "to-remove", "main", true).unwrap();
        super::add_worktree(&repo.path, &sibling, "to-keep", "main", true).unwrap();
        std::fs::rename(missing.parent().unwrap(), root.join("moved-one")).unwrap();
        std::fs::rename(sibling.parent().unwrap(), root.join("moved-two")).unwrap();

        super::remove_worktree(&repo.path, &missing, false).unwrap();

        let list = super::run_git(&repo.path, &["worktree", "list", "--porcelain"]).unwrap();
        assert!(!list.contains("branch refs/heads/to-remove"), "{list}");
        assert!(list.contains("branch refs/heads/to-keep"), "{list}");
        assert!(super::delete_branch(&repo.path, "to-remove").unwrap());
    }

    // S-SB-7: "broken" is Git's own answer about the folder, never a guess
    #[test]
    fn is_broken_only_for_what_git_cannot_read() {
        let repo = crate::testing::TestRepo::new();
        let root = crate::testing::temp_dir();
        let healthy = root.path().join("healthy");
        super::add_worktree(&repo.path, &healthy, "healthy", "main", true).unwrap();
        assert!(!super::is_broken(&repo.path, &healthy).unwrap());
        // A folder that is gone while the repo is there: the registration path handles it.
        let gone = root.path().join("gone");
        super::add_worktree(&repo.path, &gone, "gone", "main", true).unwrap();
        std::fs::remove_dir_all(&gone).unwrap();
        assert!(!super::is_broken(&repo.path, &gone).unwrap());
        // Its `.git` file removed: Git would find the enclosing repo, whose top level differs.
        let inside = repo.path.join(".wt").join("x");
        super::add_worktree(&repo.path, &inside, "inside", "main", true).unwrap();
        std::fs::remove_file(inside.join(".git")).unwrap();
        assert!(super::is_broken(&repo.path, &inside).unwrap());
        // A `.git` Git does not take (an empty folder): Git answers the enclosing repo's top level.
        let empty = repo.path.join(".wt").join("y");
        std::fs::create_dir_all(empty.join(".git")).unwrap();
        assert!(super::is_broken(&repo.path, &empty).unwrap());
        // A repository of its own: another common folder.
        let other = root.path().join("other");
        std::fs::create_dir(&other).unwrap();
        super::run_git(&other, &["init", "-b", "main"]).unwrap();
        assert!(super::is_broken(&repo.path, &other).unwrap());
        // The repo moved: the worktree's `.git` file points at an admin entry that is gone.
        let moved = repo.path.with_file_name("repo-moved");
        std::fs::rename(&repo.path, &moved).unwrap();
        assert!(super::is_broken(&repo.path, &healthy).unwrap());
        assert!(super::is_broken(&moved, &healthy).unwrap());
    }

    /// A Windows link from `link` to `target`: `/J` a junction, `/D` a directory symlink. `false` when cmd refuses
    /// (a directory symlink needs Developer Mode or elevation).
    #[cfg(windows)]
    fn mklink(kind: &str, link: &std::path::Path, target: &std::path::Path) -> bool {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::process::Command::new("cmd")
            .args(["/C", "mklink", kind])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(target.to_string_lossy().replace('/', "\\"))
            .output()
            .unwrap()
            .status
            .success()
    }

    #[cfg(windows)]
    #[test]
    fn leftover_cleanup_propagates_a_locked_file_error() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let root = crate::testing::temp_dir();
        let path = root.path();
        std::fs::write(path.join(".git"), "gitdir: unused").unwrap();
        let file = path.join("locked.txt");
        std::fs::write(&file, "keep").unwrap();
        let cleanup = super::CheckoutCleanup::new(path).unwrap();
        let locked = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&file)
            .unwrap();

        let error = cleanup.finish(path).unwrap_err();
        assert!(matches!(error, super::GitError::LeftoverCleanup { .. }));
        assert!(file.is_file());
        drop(locked);
    }

    #[cfg(windows)]
    #[test]
    fn leftover_cleanup_refuses_a_junction() {
        let root = crate::testing::temp_dir();
        let path = root.path();
        std::fs::write(path.join(".git"), "gitdir: unused").unwrap();
        let cleanup = super::CheckoutCleanup::new(path).unwrap();
        let outside = crate::testing::temp_dir();
        std::fs::write(outside.path().join("keep.txt"), "keep").unwrap();
        let junction = path.join("nested");
        assert!(mklink("/J", &junction, outside.path()));

        let error = cleanup.finish(path).unwrap_err();
        assert!(matches!(error, super::GitError::LeftoverCleanup { .. }));
        assert!(outside.path().join("keep.txt").is_file());
        std::fs::remove_dir(junction).unwrap();
    }

    // S-SE-5 / S-SE-13: `git worktree remove` follows a junction inside the worktree and deletes the junction's TARGET
    // (proved 01/12/2026 with Git 2.53.0.windows.2). Removing a worktree must never follow a junction or a directory
    // symlink, with or without force, however deep the link sits in an ignored folder.
    #[cfg(windows)]
    #[test]
    fn remove_worktree_never_follows_a_junction_or_symlink() {
        let repo = crate::testing::TestRepo::new();
        repo.commit_file(".gitignore", "node_modules/\n");
        for force in [false, true] {
            let outside = crate::testing::temp_dir();
            let keep = |name: &str| {
                let dir = outside.path().join(name);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("keep.txt"), "keep").unwrap();
                dir
            };
            let (direct, deep, linked) = (keep("direct"), keep("deep"), keep("linked"));
            let root = crate::testing::temp_dir();
            let wt = root.path().join(format!("wt-{force}"));
            super::add_worktree(&repo.path, &wt, &format!("b-{force}"), "main", true).unwrap();
            assert!(mklink("/J", &wt.join("node_modules/direct"), &direct));
            assert!(mklink("/J", &wt.join("node_modules/a/b/deep"), &deep));
            let symlinked = mklink("/D", &wt.join("node_modules/linked"), &linked);
            if !symlinked {
                eprintln!("directory symlink case skipped: mklink /D refused on this machine");
            }

            super::remove_worktree(&repo.path, &wt, force).unwrap();

            assert!(
                direct.join("keep.txt").exists(),
                "a junction was followed (force={force})"
            );
            assert!(
                deep.join("keep.txt").exists(),
                "a deep junction was followed (force={force})"
            );
            if symlinked {
                assert!(
                    linked.join("keep.txt").exists(),
                    "a symlink was followed (force={force})"
                );
            }
            assert!(!wt.exists(), "the worktree folder is left (force={force})");
            let list = super::run_git(&repo.path, &["worktree", "list", "--porcelain"]).unwrap();
            assert!(
                !list.contains(&format!("/wt-{force}")),
                "still registered: {list}"
            );
        }
    }

    // S-GL-13
    #[test]
    fn invalid_base_upstream_has_specific_ipc_code() {
        let repo = crate::testing::TestRepo::new();
        super::run_git(
            &repo.path,
            &["config", "branch.main.merge", "refs/tags/local"],
        )
        .unwrap();
        let error = super::refreshed_base_commit(&repo.path, "main").unwrap_err();
        assert_eq!(
            crate::error::ipc_error(&crate::CoreError::from(error)),
            "[invalid_base_upstream] git: Invalid base upstream: refs/tags/local"
        );
    }

    // S-GL-13
    #[test]
    fn worktree_add_codes_branch_refusals() {
        use crate::error::{CoreError, ErrorCode};

        let repo = crate::testing::TestRepo::new();
        let path = repo.dir.path().join("worktree");
        for (new_branch, code) in [
            (true, ErrorCode::BranchExists),
            (false, ErrorCode::BranchCheckedOut),
        ] {
            let git_error =
                super::add_worktree(&repo.path, &path, "main", "HEAD", new_branch).unwrap_err();
            let previous_detail = format!("git: {git_error}");
            let error = CoreError::from(git_error);
            assert_eq!(error.code(), code, "{error}");
            assert_eq!(error.to_string(), previous_detail);
        }
    }
    use crate::git::{GitError, Runner};
    use crate::hosts::exec::host_argv;
    use crate::model::{Host, HostKind};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    // S-VM-10: execute the production guard only against disposable synthetic Git repositories.
    #[test]
    fn remote_remove_preserves_ignored_files() {
        let temp = crate::testing::temp_dir();
        let script = r#"
            set -eu
            case "$2" in /*) temp=$2 ;; *) temp=$(cygpath -u -- "$2") ;; esac
            temp=$(cd "$temp" && pwd -P)
            fixture_root=$temp
            for relative in false true; do
            temp=$fixture_root/$relative
            mkdir "$temp"
            mkdir "$temp/repo" "$temp/work"
            cd "$temp/repo"
            git init -q
            printf 'secret\n' > .gitignore
            git add .gitignore
            git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm initial
            git config worktree.useRelativePaths "$relative"
            git worktree add -qb topic "$temp/work/owned"
            printf 'must survive\n' > "$temp/work/owned/secret"
            if sh -c "$1" sh "$temp/work" "$temp/work/owned" "$temp/repo"; then exit 41; fi
            test -f "$temp/work/owned/secret"
            git worktree add -qb clean "$temp/work/clean"
            ln -s "$temp/work/clean" "$temp/work/alias"
            if sh -c "$1" sh "$temp/work" "$temp/work/alias" "$temp/repo"; then exit 42; fi
            test -f "$temp/work/clean/.git"
            mkdir "$temp/other"
            git -C "$temp/other" init -q
            if sh -c "$1" sh "$temp/work" "$temp/work/clean" "$temp/other"; then exit 43; fi
            test -f "$temp/work/clean/.git"
            # Only the fixture substitutes POSIX metadata: native Windows chmod cannot set 777.
            for mode in 775 777 unreadable; do
                if T17_MODE_PATH="$temp/work" T17_MODE_VALUE="$mode" sh -c "$3" sh "$1" "$temp/work" "$temp/work/clean" "$temp/repo"; then exit 44; fi
                test -f "$temp/work/clean/.git"
                if T17_MODE_PATH="$temp/work" T17_MODE_VALUE="$mode" sh -c "$3" sh "$4" "$temp/work" worktree add -b refused "$temp/work/refused"; then exit 45; fi
                test ! -e "$temp/work/refused"
            done
            if T17_MODE_PATH="$temp" T17_MODE_VALUE=777 sh -c "$3" sh "$1" "$temp/work" "$temp/work/clean" "$temp/repo"; then exit 46; fi
            test -f "$temp/work/clean/.git"
            T17_MODE_PATH="$temp" T17_MODE_VALUE=1777 sh -c "$3" sh "$1" "$temp/work" "$temp/work/clean" "$temp/repo"
            test ! -e "$temp/work/clean"
            if T17_MODE_PATH="$temp/work" T17_MODE_VALUE=777 sh -c "$3" sh "$1" "$temp/work" "$temp/work/clean" "$temp/repo"; then exit 47; fi
            git worktree add -qb clean-again "$temp/work/clean"
            sh -c "$1" sh "$temp/work" "$temp/work/clean" "$temp/repo"
            test ! -e "$temp/work/clean"
            sh -c "$1" sh "$temp/work" "$temp/work/clean" "$temp/repo"
            done
        "#;
        let bash = if cfg!(windows) {
            let git = crate::proc::cmd("where.exe")
                .arg("git.exe")
                .output()
                .unwrap();
            String::from_utf8_lossy(&git.stdout)
                .lines()
                .flat_map(|git| {
                    let parent = Path::new(git).parent().unwrap();
                    [parent.join("bash.exe"), parent.join("../bin/bash.exe")]
                })
                .find(|path| path.is_file())
                .expect("Git Bash alongside the installed Git is required")
        } else {
            PathBuf::from("bash")
        };
        let output = crate::proc::cmd(bash)
            .args([
                "-c",
                script,
                "sh",
                &super::remove_remote_script(),
                temp.path().to_str().unwrap(),
                r#"stat() {
                    if [ "${2-}" = %a ] && [ "${4-}" = "$T17_MODE_PATH" ]; then
                        [ "$T17_MODE_VALUE" != unreadable ] || return 1
                        printf '%s\n' "$T17_MODE_VALUE"
                    else command stat "$@"; fi
                }
                guard=$1; shift; eval "$guard""#,
                &super::add_remote_script(),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "remote removal fixture failed: code={:?}, stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // S-VM-10. Assumed green seam (no implementation in this red package):
    // Runner::Host(Host)
    // add_worktree_with<F>(&self, repo: &str, slug: &str, branch: &str, base: &str,
    //   new_branch: bool, capture: &mut F) -> Result<String, GitError>
    // remove_worktree_with<F>(&self, repo: &str, path: &str, force: bool,
    //   capture: &mut F) -> Result<bool, GitError>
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
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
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
                        false,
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
                let script = super::add_remote_script();
                let args = [["-c", &script, "sh", "/srv/work"].as_slice(), &args].concat();
                expect_call(&calls[0], &h, "sh", &args);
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
                    false,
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

    // S-CW-10, S-VM-10: on a remote host a remote-only branch becomes a local branch that tracks it, never a detached HEAD.
    #[test]
    fn remote_add_tracks_a_remote_only_branch() {
        for kind in [HostKind::Wsl, HostKind::Docker, HostKind::Ssh] {
            let h = host(kind);
            let mut calls = Vec::new();
            let result = Runner::Host(h.clone())
                .add_worktree_with(
                    "/srv//repos/./project/",
                    "session-17",
                    "feature",
                    "refs/remotes/origin/feature",
                    true,
                    true,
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
            let script = super::add_remote_script();
            let args = [
                ["-c", &script, "sh", "/srv/work"].as_slice(),
                &[
                    "worktree",
                    "add",
                    "--track",
                    "-b",
                    "feature",
                    "/srv/work/session-17",
                    "refs/remotes/origin/feature",
                ],
            ]
            .concat();
            expect_call(&calls[0], &h, "sh", &args);
        }
    }

    // S-VM-10: strict descendant before AND after realpath, with the same stored target identity.
    #[test]
    fn remote_delete_outside_root_refused() {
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
            for refused_by_guard_or_git in [true, false] {
                let mut calls = Vec::new();
                let result = Runner::Host(h.clone()).remove_worktree_with(
                    "/srv//repos/./project/",
                    "/srv//work/./session-17/",
                    true,
                    &mut |program: &Path, argv: &[OsString]| {
                        record(&mut calls, program, argv);
                        if refused_by_guard_or_git {
                            Err(GitError::Invalid("synthetic guard refusal".into()))
                        } else {
                            Ok(String::new())
                        }
                    },
                );
                assert_eq!(result.is_err(), refused_by_guard_or_git);
                assert!(calls.len() == 1, "guard and removal share one invocation");
                expect_call(
                    &calls[0],
                    &h,
                    "sh",
                    &[
                        "-c",
                        &super::remove_remote_script(),
                        "sh",
                        "/srv/work",
                        "/srv/work/session-17",
                        "/srv/repos/project",
                    ],
                );
            }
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
        // 5 s, not 2: on a cold GitHub runner inside the parallel library suite, git had not even connected after 2 s
        // (01/12/2026), so the test failed for that reason before it could show the timeout.
        let result = refresh_local_base_with_timeout(&repo.path, "develop", Duration::from_secs(5));
        let elapsed = start.elapsed();
        done.store(true, Ordering::SeqCst);
        server.join().unwrap();
        assert!(
            accepted.load(Ordering::SeqCst),
            "Git must reach the silent remote"
        );
        assert!(
            elapsed < Duration::from_secs(15),
            "fetch exceeded injected timeout: {elapsed:?}"
        );
        assert!(result.unwrap_err().to_string().contains("timeout"));
    }
}
