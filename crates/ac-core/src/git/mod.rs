pub mod diff;
pub mod local_files;
pub mod status;
pub mod worktree;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use crate::error::ErrorCode;
use crate::hosts::gate::{remaining, CommandDeadline, HostGate, Priority};
use crate::{proc, CoreError};

/// Selects the execution machine; remote paths are POSIX strings, never local filesystem paths.
pub enum Runner {
    Local,
    Host(crate::model::Host),
    HostWorktree {
        host: crate::model::Host,
        repo: String,
        path: String,
    },
}

#[derive(Clone, Copy)]
enum HostInvocation {
    Standard,
    IndexWrite,
    Commit,
}

// Keep guarded Git's exit codes distinct from the transport's own failures and the worktree guard.
const WRITE_RESULT: &str = r#"
    "$@"
    result=$?
    [ "$result" -eq 0 ] && exit 0
    [ "$result" -le 128 ] && exit 98
    exit 99
"#;

// Fixed shell text; all paths and command arguments arrive as positional parameters.
pub(crate) const TRUSTED_WORK_ROOT: &str = r#"
    trusted_work_root() {
        root=$(cd -- "$1" && pwd -P) && [ "$root" = "$1" ] && [ -r "$root" ] && [ -x "$root" ] || return 97
        trusted_uid=$(id -u) || return 97
        case "$trusted_uid" in ''|*[!0-9]*) return 97 ;; esac
        ancestor=$root
        while :; do
            owner=$(stat -c %u -- "$ancestor") && mode=$(stat -c %a -- "$ancestor") || return 97
            case "$owner" in ''|*[!0-9]*) return 97 ;; esac
            case "$mode" in ''|*[!0-7]*) return 97 ;; esac
            [ "${#mode}" -le 4 ] || return 97
            [ "$owner" = "$trusted_uid" ] || [ "$owner" = 0 ] || return 97
            permissions=$((0$mode))
            if [ "$ancestor" = "$root" ]; then
                [ $((permissions & 0022)) -eq 0 ] || return 97
            else
                [ $((permissions & 0022)) -eq 0 ] || [ $((permissions & 01000)) -ne 0 ] || return 97
            fi
            [ "$ancestor" != / ] || break
            ancestor=${ancestor%/*}
            [ -n "$ancestor" ] || ancestor=/
        done
    }
"#;

pub(crate) const WORKTREE_GUARD: &str = r#"
    verify_worktree() {
        trusted_work_root "$1" || return 97
        [ "${2%/*}" = "$root" ] && [ ! -L "$2" ] || return 97
        actual=$(cd -- "$2" && pwd -P) && [ "$actual" = "$2" ] || return 97
        top=$(git -C "$actual" rev-parse --show-toplevel) && physical=$(cd -- "$top" && pwd -P) && [ "$physical" = "$actual" ] || return 97
        common=$(git -C "$3" rev-parse --path-format=absolute --git-common-dir) && common=$(realpath -e -- "$common") || return 97
        owned=$(git -C "$actual" rev-parse --path-format=absolute --git-common-dir) && owned=$(realpath -e -- "$owned") && [ "$owned" = "$common" ] || return 97
        admin=$(git -C "$actual" rev-parse --absolute-git-dir) && admin=$(realpath -e -- "$admin") || return 97
        [ "${admin%/*}" = "$common/worktrees" ] || return 97
        [ -f "$actual/.git" ] && [ ! -L "$actual/.git" ] || return 97
        backlink=$(cat -- "$admin/gitdir") && [ "$(basename -- "$backlink")" = .git ] || return 97
        backlink_dir=$(cd -- "$admin" && cd -- "$(dirname -- "$backlink")" && pwd -P) && [ "$backlink_dir" = "$actual" ] || return 97
        registration=$(git -C "$3" worktree list --porcelain) || return 97
        printf '%s' "$registration" | grep -Fx -- "worktree $top" >/dev/null || return 97
    }
"#;

pub(crate) fn remote_refusal() -> GitError {
    GitError::RemoteOperationRefused
}

pub(crate) fn posix_path(path: &str) -> Result<String, GitError> {
    if !crate::hosts::valid_work_root(path) {
        return Err(remote_refusal());
    }
    Ok(format!(
        "/{}",
        path.split('/')
            .filter(|s| !s.is_empty() && *s != ".")
            .collect::<Vec<_>>()
            .join("/")
    ))
}

impl Runner {
    pub(crate) fn host_argv(
        &self,
        cwd: &str,
        program: &str,
        args: &[&str],
    ) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>), GitError> {
        self.host_argv_for(cwd, program, args, HostInvocation::Standard)
    }

    fn host_argv_for(
        &self,
        cwd: &str,
        program: &str,
        args: &[&str],
        invocation: HostInvocation,
    ) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>), GitError> {
        if let Self::HostWorktree { host, repo, path } = self {
            let (_, repo, root) = Self::Host(host.clone()).host_context(repo)?;
            if cwd != path || posix_path(path)? != *path {
                return Err(remote_refusal());
            }
            let run = match invocation {
                HostInvocation::Standard => r#"exec "$@""#,
                HostInvocation::IndexWrite | HostInvocation::Commit => WRITE_RESULT,
            };
            let script = format!("{TRUSTED_WORK_ROOT}{WORKTREE_GUARD}\ncd -- \"$2\" || exit 97\n[ \"$(pwd -P)\" = \"$2\" ] || exit 97\nverify_worktree \"$1\" \"$2\" \"$3\" </dev/null || exit 97\nshift 3\n{run}");
            let argv = [
                ["-c", &script, "sh", &root, path, &repo, program].as_slice(),
                args,
            ]
            .concat();
            return if matches!(invocation, HostInvocation::Commit) {
                crate::hosts::exec::host_argv_with_stdin(host, "sh", &argv)
            } else {
                crate::hosts::exec::host_argv(host, None, "sh", &argv)
            }
            .map_err(|_| remote_refusal());
        }
        if !matches!(invocation, HostInvocation::Standard) {
            return Err(remote_refusal());
        }
        let (host, cwd, _) = self.host_context(cwd)?;
        crate::hosts::exec::host_argv(host, Some(&cwd), program, args).map_err(|_| remote_refusal())
    }

    pub(crate) fn host_context(
        &self,
        repo: &str,
    ) -> Result<(&crate::model::Host, String, String), GitError> {
        let Self::Host(host) = self else {
            return Err(remote_refusal());
        };
        if !host.enabled {
            return Err(remote_refusal());
        }
        let repo = posix_path(repo)?;
        let root = posix_path(host.work_root.as_deref().ok_or_else(remote_refusal)?)?;
        crate::hosts::exec::host_argv(host, Some(&repo), "git", &[])
            .map_err(|_| remote_refusal())?;
        Ok((host, repo, root))
    }

    pub fn run_git(&self, cwd: &Path, args: &[&str]) -> Result<String, GitError> {
        self.run_git_allow_codes(cwd, args, &[0])
    }

    /// Shared remote Git command builder, also used by reboot's injected transport.
    pub(crate) fn git_argv(
        &self,
        cwd: &Path,
        args: &[&str],
    ) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>), GitError> {
        let args = [["-c", "core.fsmonitor=false"].as_slice(), args].concat();
        self.host_argv(cwd.to_str().ok_or_else(remote_refusal)?, "git", &args)
    }

    pub fn run_git_allow_codes(
        &self,
        cwd: &Path,
        args: &[&str],
        codes: &[i32],
    ) -> Result<String, GitError> {
        match self {
            Self::Local => run_git_allow_codes(cwd, args, codes),
            Self::Host(_) | Self::HostWorktree { .. } => {
                let (program, argv) = self.git_argv(cwd, args)?;
                self.capture_allow_codes(&program, &argv, codes)
            }
        }
    }

    pub(super) fn run_remote_index_write(&self, cwd: &str, args: &[&str]) -> Result<(), GitError> {
        self.run_remote_write(
            cwd,
            args,
            "index change",
            GitError::RemoteIndexWriteUncertain,
        )
    }

    pub(super) fn undo_commit_ref(
        &self,
        cwd: &Path,
        branch: &str,
        parent: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        let args = [
            "update-ref",
            "--no-deref",
            "-m",
            "termplex: undo commit",
            branch,
            parent,
            commit,
        ];
        match self {
            Self::Local => self.run_git(cwd, &args).map(|_| ()),
            _ => self.run_remote_write(
                cwd.to_str().ok_or_else(remote_refusal)?,
                &args,
                "commit undo",
                GitError::RemoteCommitUndoUncertain,
            ),
        }
    }

    fn run_remote_write(
        &self,
        cwd: &str,
        args: &[&str],
        action: &str,
        uncertain: GitError,
    ) -> Result<(), GitError> {
        let Self::HostWorktree { host, .. } = self else {
            return Err(remote_refusal());
        };
        let safe_args = [["-c", "core.fsmonitor=false"].as_slice(), args].concat();
        let (program, argv) =
            self.host_argv_for(cwd, "git", &safe_args, HostInvocation::IndexWrite)?;
        let capture = HostGate::global().run_if_with_code(
            &host.id,
            Priority::User,
            None,
            || crate::recovery::wsl_ready(host, changes_wsl_running),
            remote_command(&program, &argv),
            Duration::from_secs(30),
        );
        match capture {
            Ok(Some((output, Some(0)))) if output.success => Ok(()),
            Ok(Some((output, Some(98)))) => Err(remote_write_failed(action, output.stderr)),
            Ok(None | Some((_, Some(97)))) => Err(remote_refusal()),
            _ => Err(uncertain),
        }
    }

    pub fn run_git_stdin(
        &self,
        cwd: &Path,
        args: &[&str],
        input: &str,
    ) -> Result<String, GitError> {
        match self {
            Self::Local => run_git_stdin(cwd, args, input),
            Self::HostWorktree { host, .. }
                if args == ["commit", "-F", "-"] || args == diff::REVIEWED_COMMIT_ARGS =>
            {
                let args = [["-c", "core.fsmonitor=false"].as_slice(), args].concat();
                let (program, argv) = self.host_argv_for(
                    cwd.to_str().ok_or_else(remote_refusal)?,
                    "git",
                    &args,
                    HostInvocation::Commit,
                )?;
                let command = remote_command(&program, &argv);
                let timeout = Duration::from_secs(30);
                let _deadline = CommandDeadline::new(timeout);
                HostGate::global()
                    .run_with(&host.id, Priority::User, None, || {
                        if remaining(timeout).is_zero()
                            || !crate::recovery::wsl_ready(host, changes_wsl_running)
                        {
                            return Err(remote_refusal());
                        }
                        let budget = remaining(timeout);
                        if budget.is_zero() {
                            return Err(remote_refusal());
                        }
                        match proc::run_capture_with_stdin(command, budget, input.as_bytes()) {
                            Ok((output, Some(0))) if !remaining(timeout).is_zero() => {
                                Ok(output.stdout)
                            }
                            Ok((output, Some(98))) if !remaining(timeout).is_zero() => {
                                Err(remote_write_failed("commit", output.stderr))
                            }
                            Ok((_, Some(97))) | Err(proc::StdinCaptureError::NotStarted) => {
                                Err(remote_refusal())
                            }
                            _ => Err(GitError::RemoteCommitUncertain),
                        }
                    })
                    .ok_or_else(remote_refusal)?
            }
            Self::Host(_) | Self::HostWorktree { .. } => Err(remote_refusal()),
        }
    }

    pub(crate) fn capture(
        &self,
        program: &Path,
        argv: &[std::ffi::OsString],
    ) -> Result<String, GitError> {
        self.capture_allow_codes(program, argv, &[0])
    }

    pub(super) fn capture_allow_codes(
        &self,
        program: &Path,
        argv: &[std::ffi::OsString],
        codes: &[i32],
    ) -> Result<String, GitError> {
        self.capture_allow_codes_with(
            crate::hosts::gate::HostGate::global(),
            program,
            argv,
            codes,
            changes_wsl_running,
        )
    }

    /// [`Runner::capture_allow_codes`] on `gate`, with the reader of the running distros passed in: the host is asked only
    /// if the distro is running at the moment the gate lets the command start, and the reader is not asked before that.
    pub(crate) fn capture_allow_codes_with(
        &self,
        gate: &crate::hosts::gate::HostGate,
        program: &Path,
        argv: &[std::ffi::OsString],
        codes: &[i32],
        read_running: impl FnOnce() -> Option<Vec<String>>,
    ) -> Result<String, GitError> {
        let command = remote_command(program, argv);
        let host = match self {
            Self::Host(host) | Self::HostWorktree { host, .. } => host,
            Self::Local => return Err(remote_refusal()),
        };
        let (output, code) = gate
            .run_if_with_code(
                &host.id,
                crate::hosts::gate::Priority::User,
                None,
                || crate::recovery::wsl_ready(host, read_running),
                command,
                std::time::Duration::from_secs(30),
            )
            .map_err(|_| remote_refusal())?
            .ok_or_else(remote_refusal)?;
        if !code.is_some_and(|code| codes.contains(&code)) {
            return Err(remote_refusal());
        }
        Ok(output.stdout)
    }
}

pub(crate) fn changes_wsl_running() -> Option<Vec<String>> {
    #[cfg(test)]
    if changes_tests::recording() {
        return Some(vec!["changes-fixture".into()]);
    }
    crate::monitor::remote::read_wsl_running()
}

fn remote_write_failed(action: &str, stderr: String) -> GitError {
    GitError::Failed {
        args: action.into(),
        stderr: if stderr.trim().is_empty() {
            format!("Remote Git {action} failed")
        } else {
            stderr
        },
    }
}

fn remote_command(program: &Path, argv: &[std::ffi::OsString]) -> std::process::Command {
    let mut command = proc::cmd(program);
    command.args(argv);
    #[cfg(test)]
    if changes_tests::recording() {
        return changes_tests::transport(command);
    }
    #[cfg(test)]
    let command = tests::recording_transport(command);
    command
}

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git is not installed or not on PATH")]
    Missing,
    #[error("{stderr}")]
    Failed { args: String, stderr: String },
    #[error("{0}")]
    Invalid(String),
    #[error("Path must stay inside the worktree")]
    PathOutsideWorktree,
    #[error("Commit message is empty")]
    CommitMessageEmpty,
    #[error("HEAD, branch or staged tree changed since review")]
    CommitReviewChanged,
    #[error("The reviewed branch moved; no changes were applied")]
    CommitUndoBranchMoved,
    #[error("HEAD was detached at review")]
    CommitUndoDetached,
    #[error("Undo requires a local branch and a commit with the reviewed HEAD as its only parent")]
    CommitUndoUnavailable,
    #[error("Invalid base upstream: {0}")]
    InvalidBaseUpstream(String),
    #[error("Remote Git operation refused")]
    RemoteOperationRefused,
    #[error("Remote commit outcome is uncertain")]
    RemoteCommitUncertain,
    #[error("Remote undo outcome is uncertain")]
    RemoteCommitUndoUncertain,
    #[error("Remote index change outcome is uncertain")]
    RemoteIndexWriteUncertain,
    #[error("Git change succeeded, but status refresh failed: {0}")]
    ChangesRefreshFailed(Box<GitError>),
    #[error("Git refs must not start with '-'")]
    RefStartsWithDash,
    #[error("worktree cleanup pending at {path}: {source}")]
    LeftoverCleanup { path: PathBuf, source: io::Error },
    #[error("{detail}")]
    BranchRefused {
        code: crate::error::ErrorCode,
        detail: String,
    },
}

impl GitError {
    pub(crate) fn code(&self) -> ErrorCode {
        match self {
            Self::Missing => ErrorCode::GitMissing,
            Self::PathOutsideWorktree => ErrorCode::PathOutsideWorktree,
            Self::CommitMessageEmpty => ErrorCode::CommitMessageEmpty,
            Self::CommitReviewChanged => ErrorCode::CommitReviewChanged,
            Self::CommitUndoBranchMoved => ErrorCode::CommitUndoBranchMoved,
            Self::CommitUndoDetached => ErrorCode::CommitUndoDetached,
            Self::CommitUndoUnavailable => ErrorCode::CommitUndoUnavailable,
            Self::RemoteCommitUndoUncertain => ErrorCode::RemoteCommitUndoUncertain,
            Self::InvalidBaseUpstream(_) => ErrorCode::InvalidBaseUpstream,
            Self::RemoteOperationRefused => ErrorCode::RemoteGitOperationRefused,
            Self::RemoteCommitUncertain => ErrorCode::RemoteCommitUncertain,
            Self::RemoteIndexWriteUncertain => ErrorCode::RemoteIndexWriteUncertain,
            Self::ChangesRefreshFailed(_) => ErrorCode::GitChangesRefreshFailed,
            Self::RefStartsWithDash => ErrorCode::GitRefStartsWithDash,
            Self::LeftoverCleanup { .. } => ErrorCode::WorktreeCleanupPending,
            Self::BranchRefused { code, .. } => *code,
            Self::Failed { .. } | Self::Invalid(_) => ErrorCode::Git,
        }
    }
}

impl From<GitError> for CoreError {
    fn from(error: GitError) -> Self {
        let code = error.code();
        if code == ErrorCode::Git {
            return Self::Git(error.to_string());
        }
        Self::coded(code, format!("git: {error}"))
    }
}

fn io_error(args: &[&str], error: io::Error) -> GitError {
    GitError::Failed {
        args: args.join(" "),
        stderr: error.to_string(),
    }
}

fn command(cwd: &Path, args: &[&str]) -> std::process::Command {
    let mut command = proc::cmd("git");
    command
        .current_dir(cwd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("LC_ALL", "C")
        .env("LANGUAGE", "")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn run(
    cwd: &Path,
    args: &[&str],
    input: Option<&str>,
    allowed_codes: &[i32],
) -> Result<String, GitError> {
    let mut command = command(cwd, args);
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound && cwd.is_dir() {
            GitError::Missing
        } else {
            io_error(args, error)
        }
    })?;
    let (output, written) = if let Some(input) = input {
        let mut stdin = child.stdin.take().expect("stdin was piped");
        // Drain stdout/stderr while writing so large input cannot deadlock on full pipes.
        std::thread::scope(|scope| {
            let writer = scope.spawn(move || stdin.write_all(input.as_bytes()));
            let output = child.wait_with_output();
            (output, writer.join().expect("stdin writer panicked"))
        })
    } else {
        (child.wait_with_output(), Ok(()))
    };
    let output = output.map_err(|error| io_error(args, error))?;
    if !output
        .status
        .code()
        .is_some_and(|code| allowed_codes.contains(&code))
    {
        return Err(GitError::Failed {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    written.map_err(|error| io_error(args, error))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn run_git(cwd: &Path, args: &[&str]) -> Result<String, GitError> {
    run_git_allow_codes(cwd, args, &[0])
}

pub(crate) fn validate_ref_argument(reference: &str) -> Result<(), GitError> {
    if reference.starts_with('-') {
        return Err(GitError::RefStartsWithDash);
    }
    Ok(())
}

pub fn run_git_allow_codes(
    cwd: &Path,
    args: &[&str],
    allowed_codes: &[i32],
) -> Result<String, GitError> {
    run(cwd, args, None, allowed_codes)
}

pub fn run_git_stdin(cwd: &Path, args: &[&str], stdin: &str) -> Result<String, GitError> {
    run(cwd, args, Some(stdin), &[0])
}

/// Like `run_git_stdin`, for a command whose exit code 1 is an answer too (`check-ignore`: nothing ignored).
pub fn run_git_stdin_allow_codes(
    cwd: &Path,
    args: &[&str],
    stdin: &str,
    allowed_codes: &[i32],
) -> Result<String, GitError> {
    run(cwd, args, Some(stdin), allowed_codes)
}

pub fn git_version() -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let version = run_git(&cwd, &["--version"]).ok()?;
    version
        .trim()
        .strip_prefix("git version ")
        .map(str::to_string)
}

pub fn is_repo(path: &Path) -> bool {
    path.join(".git").exists()
}

pub fn default_branch(repo: &Path) -> Result<String, GitError> {
    default_branch_with_runner(&Runner::Local, repo)
}

pub(crate) fn default_branch_with_runner(runner: &Runner, repo: &Path) -> Result<String, GitError> {
    if let Ok(head) = runner.run_git(
        repo,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        if let Some(branch) = head.trim().strip_prefix("origin/") {
            return Ok(branch.to_string());
        }
    }
    for branch in ["main", "master"] {
        let reference = format!("refs/heads/{branch}");
        if runner
            .run_git(repo, &["show-ref", "--verify", "--quiet", &reference])
            .is_ok()
        {
            return Ok(branch.to_string());
        }
    }
    // symbolic-ref also names the branch of a repository without commits, where rev-parse fails; a detached HEAD
    // still falls back to rev-parse.
    runner
        .run_git(repo, &["symbolic-ref", "--short", "HEAD"])
        .or_else(|_| runner.run_git(repo, &["rev-parse", "--abbrev-ref", "HEAD"]))
        .map(|branch| branch.trim().to_string())
}

pub fn user_name(repo: &Path) -> Option<String> {
    run_git(repo, &["config", "user.name"])
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod changes_tests {
    use super::*;
    use crate::settings_blocks::source_control::CompareBase;
    use std::{cell::RefCell, collections::VecDeque, process::Command, sync::Arc};

    const REPO: &str = "/fixture/original";
    const WORKTREE: &str = "/fixture/work/ac-wt-w1";
    const STATUS: &[&str] = &[
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--untracked-files=all",
    ];
    const COMMIT: &[&str] = &["commit", "-F", "-"];
    const MODIFIED: &str =
        r"printf '# branch.head demo\0001 .M N... 100644 100644 100644 0 0 edit\000? other\000'";
    const STAGED: &str =
        r"printf '# branch.head demo\0001 M. N... 100644 100644 100644 0 0 edit\000? other\000'";
    const COMMITTED: &str = r"printf '# branch.head demo\000? other\000'";

    type Call = (&'static [&'static str], String);

    thread_local! {
        static CALLS: RefCell<Option<VecDeque<Call>>> = const { RefCell::new(None) };
    }

    pub(super) fn recording() -> bool {
        CALLS.with_borrow(Option::is_some)
    }

    fn expect_calls(calls: &[(&'static [&'static str], &str)]) {
        CALLS.replace(Some(
            calls
                .iter()
                .map(|(args, response)| (*args, (*response).into()))
                .collect(),
        ));
    }

    fn assert_calls_consumed() {
        assert!(
            CALLS.take().unwrap().is_empty(),
            "remote Git calls were skipped"
        );
    }

    pub(super) fn transport(command: Command) -> Command {
        let (args, response) = CALLS.with_borrow_mut(|calls| {
            calls
                .as_mut()
                .unwrap()
                .pop_front()
                .expect("unexpected remote Git call")
        });
        let argv = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect::<Vec<_>>();
        let words = [
            "sh",
            "/fixture/work",
            WORKTREE,
            REPO,
            "git",
            "-c",
            "core.fsmonitor=false",
        ]
        .into_iter()
        .chain(args.iter().copied())
        .collect::<Vec<_>>();
        if command.get_program() == "ssh.exe" {
            assert!(argv[argv.len() - 3..argv.len() - 1] == ["--", "changes-fixture"]);
            let script = argv.last().unwrap();
            let tail = words
                .iter()
                .map(|word| crate::hosts::exec::sh_quote(word))
                .collect::<Vec<_>>()
                .join(" ");
            assert!(script.contains("verify_worktree()"));
            assert!(
                script.ends_with(&tail),
                "SSH arguments or saved worktree differ from expected"
            );
        } else {
            assert!(command.get_program() == "wsl.exe");
            assert!(argv[..5] == ["-d", "changes-fixture", "--exec", "sh", "-c"]);
            assert!(argv[5].contains(WORKTREE_GUARD));
            assert!(
                argv[6..] == words,
                "WSL arguments or saved worktree differ from expected"
            );
        }
        tests::recording_child(&response)
    }

    fn session(kind: &str) -> (Arc<crate::db::Db>, Arc<crate::sessions::SessionService>) {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        let host = format!("{kind}:changes-fixture");
        {
            let conn = db.conn();
            conn.execute(
                "INSERT INTO hosts(id,kind,name,distro,target,work_root,enabled) VALUES (?1,?2,'Fixture',?3,?4,'/fixture/work',1)",
                rusqlite::params![host, kind, (kind == "wsl").then_some("changes-fixture"), (kind == "ssh").then_some("changes-fixture")],
            ).unwrap();
            conn.execute_batch(
                "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','Fixture','.','repo','blue','now');
                 INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','Fixture','.','main');",
            ).unwrap();
            conn.execute(
                "INSERT INTO repo_hosts VALUES ('r',?1,?2)",
                rusqlite::params![host, REPO],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path) VALUES ('w1','r',?1,'demo','main','now',?2)",
                [WORKTREE, REPO],
            ).unwrap();
            conn.execute(
                "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
                 VALUES ('s1','p','w1',?1,'Fixture','otter','claude','terminal','disconnected','now','now')",
                [&host],
            ).unwrap();
            conn.execute("UPDATE repo_hosts SET repo_path='/fixture/moved'", [])
                .unwrap();
        }
        let sink = crate::events::RecordingSink::new();
        let service = crate::sessions::SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
            Arc::new(crate::settings::SettingsService::new(
                db.clone(),
                sink.clone(),
            )),
            Arc::new(crate::projects::ProjectService::new(db.clone(), sink)),
        );
        (db, service)
    }

    fn write(
        sessions: &crate::sessions::SessionService,
        command: &str,
        values: &[&str],
    ) -> crate::Result<crate::model::GitStatus> {
        let paths: Vec<String> = values.iter().map(|path| (*path).into()).collect();
        sessions.change_git_worktree("s1", |runner, worktree| match command {
            "add" => diff::stage_with_runner(runner, worktree, &paths),
            "restore" => diff::unstage_with_runner(runner, worktree, &paths),
            "commit" => diff::commit_with_runner(runner, Path::new(worktree), values[0]),
            _ => unreachable!(),
        })
    }

    #[test]
    fn remote_commit_uses_saved_pair() {
        for host in ["ssh", "wsl"] {
            let (_, sessions) = session(host);
            expect_calls(&[
                (STATUS, MODIFIED),
                (
                    &[
                        "--literal-pathspecs",
                        "-c",
                        "core.fsmonitor=false",
                        "diff",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--cached",
                        "--",
                        "edit",
                    ],
                    "printf 'diff for edit'",
                ),
                (STATUS, MODIFIED),
                (&["--literal-pathspecs", "add", "--", "edit"], "exit 0"),
                (STATUS, STAGED),
                (STATUS, STAGED),
                (
                    &["--literal-pathspecs", "restore", "--staged", "--", "edit"],
                    "exit 0",
                ),
                (STATUS, MODIFIED),
                (STATUS, MODIFIED),
                (&["--literal-pathspecs", "add", "--", "edit"], "exit 0"),
                (STATUS, STAGED),
                (COMMIT, "message=$(cat); [ \"$message\" = '- change' ]"),
                (STATUS, COMMITTED),
            ]);
            let (runner, path) = sessions.git_context("s1").unwrap();
            let status = status::status_with_runner(&runner, Path::new(&path)).unwrap();
            assert_eq!(status.files.len(), 2);
            assert_eq!(
                diff::diff_file_with_runner(
                    &runner,
                    &path,
                    "edit",
                    true,
                    CompareBase::RepositoryDefault
                )
                .unwrap(),
                "diff for edit"
            );
            let staged = write(&sessions, "add", &["edit", "stale"])
                .expect("stage should use the saved remote worktree");
            assert_eq!(staged.files[0].index, 'M');
            let unstaged = write(&sessions, "restore", &["edit"]).unwrap();
            assert_eq!(unstaged.files[0].worktree, 'M');
            write(&sessions, "add", &["edit"]).unwrap();
            let committed = write(&sessions, "commit", &["- change\n"]).unwrap();
            assert_eq!(
                committed
                    .files
                    .iter()
                    .map(|file| (file.path.as_str(), file.index))
                    .collect::<Vec<_>>(),
                [("other", '?')]
            );
            assert_calls_consumed();
        }
    }

    #[test]
    fn remote_changes_refuse_missing_host_and_reassigned_worktree() {
        let (db, sessions) = session("ssh");
        expect_calls(&[
            (STATUS, MODIFIED),
            (&["--literal-pathspecs", "add", "--", "edit"], "exit 97"),
        ]);
        assert_eq!(
            write(&sessions, "add", &["edit"]).unwrap_err().code(),
            ErrorCode::RemoteGitOperationRefused
        );
        assert_calls_consumed();
        db.conn().execute_batch("PRAGMA foreign_keys=OFF; DELETE FROM hosts WHERE id='ssh:changes-fixture'; PRAGMA foreign_keys=ON;").unwrap();
        expect_calls(&[]);
        assert_eq!(
            write(&sessions, "commit", &["refuse"]).unwrap_err().code(),
            ErrorCode::NotFound
        );
        assert_calls_consumed();
    }

    #[test]
    fn remote_changes_validate_all_paths_and_use_literal_pathspecs() {
        let (_, sessions) = session("wsl");
        expect_calls(&[]);
        for invalid in [
            "../elsewhere",
            "/etc/passwd",
            "C:/outside",
            "nested\\leaf",
            ".",
            "nested/..",
        ] {
            for command in ["add", "restore"] {
                assert_eq!(
                    write(&sessions, command, &["edit", invalid])
                        .unwrap_err()
                        .code(),
                    ErrorCode::PathOutsideWorktree
                );
            }
        }
        assert_calls_consumed();
        expect_calls(&[
            (
                STATUS,
                r"printf '? *\000? ?\000? [a]\000? :(glob)\000? a\000'",
            ),
            (
                &[
                    "--literal-pathspecs",
                    "add",
                    "--",
                    "*",
                    "?",
                    "[a]",
                    ":(glob)",
                ],
                "exit 0",
            ),
            (STATUS, r"printf '? a\000'"),
        ]);
        let result = write(&sessions, "add", &["*", "?", "[a]", ":(glob)"]).unwrap();
        assert_eq!(result.files[0].path, "a");
        assert_calls_consumed();
    }

    #[test]
    fn remote_commit_failure_disconnect_and_refresh_failure_are_distinct() {
        let repo = crate::testing::TestRepo::new();
        std::fs::write(repo.path.join("edit"), "staged change").unwrap();
        run_git(&repo.path, &["add", "--", "edit"]).unwrap();
        let hook = repo.path.join(".git/hooks/pre-commit");
        std::fs::write(
            &hook,
            "#!/bin/sh\nprintf 'pre-commit refused' >&2\nexit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let before = run_git(&repo.path, &["rev-parse", "HEAD"]).unwrap();
        let cwd = repo.path.to_str().unwrap().replace('\\', "/");
        let script = format!(
            "set -- git -C {} -c core.hooksPath=.git/hooks commit -F -\n{WRITE_RESULT}",
            crate::hosts::exec::sh_quote(&cwd)
        );
        let (_, sessions) = session("ssh");
        expect_calls(&[(COMMIT, &script)]);
        let error = write(&sessions, "commit", &["message"]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Git);
        assert!(error.to_string().contains("pre-commit refused"));
        assert_eq!(run_git(&repo.path, &["rev-parse", "HEAD"]).unwrap(), before);
        assert_calls_consumed();

        expect_calls(&[(COMMIT, "cat >/dev/null; exit 255")]);
        let error = write(&sessions, "commit", &["message"]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::RemoteCommitUncertain);
        assert!(error.to_string().contains("outcome is uncertain"));
        assert_calls_consumed();

        expect_calls(&[(COMMIT, "cat >/dev/null"), (STATUS, "exit 255")]);
        let error = write(&sessions, "commit", &["message"]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::GitChangesRefreshFailed);
        assert!(error.to_string().contains("succeeded"));
        assert_calls_consumed();
    }

    #[test]
    fn remote_reviewed_commit_and_undo_use_the_saved_worktree() {
        const HEAD: &str = "1111111111111111111111111111111111111111";
        const TREE: &str = "2222222222222222222222222222222222222222";
        const COMMIT: &str = "3333333333333333333333333333333333333333";
        const BRANCH: &str = "refs/heads/demo";
        const CHECK: &[&str] = &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)%00%(objectname)%00%(symref)",
            BRANCH,
        ];
        const UPDATE: &[&str] = &[
            "update-ref",
            "--no-deref",
            "-m",
            "termplex: undo commit",
            BRANCH,
            HEAD,
            COMMIT,
        ];
        const METADATA: &[&str] = &[
            "--no-replace-objects",
            "show",
            "--no-patch",
            "--no-notes",
            "--no-show-signature",
            "--format=%T%x00%P",
            COMMIT,
            "--",
        ];
        let (_, sessions) = session("ssh");
        let (runner, path) = sessions.git_context("s1").unwrap();
        let path = Path::new(&path);
        let review = crate::model::CommitReview {
            head: Some(HEAD.into()),
            branch_ref: Some(BRANCH.into()),
            tree: TREE.into(),
        };
        let metadata = format!("printf '%s\\000%s\\n' '{TREE}' '{HEAD}'");
        let tip = format!("printf '%s\\000%s\\000\\n' '{BRANCH}' '{COMMIT}'");
        expect_calls(&[
            (&["rev-parse", "--verify", "--quiet", "HEAD"], &format!("printf '%s\\n' '{HEAD}'")),
            (&["symbolic-ref", "--quiet", "--no-recurse", "HEAD"], &format!("printf '%s\\n' '{BRANCH}'")),
            (&["write-tree"], &format!("printf '%s\\n' '{TREE}'")),
            (diff::REVIEWED_COMMIT_ARGS, &format!("message=$(cat); [ \"$message\" = 'reviewed' ] && printf '[demo {COMMIT}] %s\\n' \"$message\"")),
            (METADATA, &metadata),
            (METADATA, &metadata),
            (CHECK, &tip),
            (UPDATE, "exit 0"),
            (METADATA, &metadata),
            (CHECK, &tip),
            (UPDATE, "exit 255"),
        ]);
        let result = diff::commit_reviewed_with_runner(&runner, path, "reviewed", &review).unwrap();
        assert_eq!(result.commit, COMMIT);
        assert!(result.matches_review);
        diff::undo_reviewed_commit_with_runner(&runner, path, &result.commit, &review).unwrap();
        assert!(matches!(
            diff::undo_reviewed_commit_with_runner(&runner, path, &result.commit, &review),
            Err(GitError::RemoteCommitUndoUncertain)
        ));
        assert_calls_consumed();
    }

    #[test]
    fn remote_index_write_reports_an_interrupted_transport() {
        let (_, sessions) = session("wsl");
        expect_calls(&[
            (STATUS, MODIFIED),
            (&["--literal-pathspecs", "add", "--", "edit"], "exit 255"),
        ]);
        assert_eq!(
            write(&sessions, "add", &["edit"]).unwrap_err().code(),
            ErrorCode::RemoteIndexWriteUncertain
        );
        assert_calls_consumed();
    }

    #[test]
    fn remote_index_write_ignores_stale_selection() {
        let (_, sessions) = session("ssh");
        expect_calls(&[(STATUS, MODIFIED)]);
        let status = write(&sessions, "restore", &["edit", "removed"]).unwrap();
        assert_eq!(status.files.len(), 2);
        assert_calls_consumed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use crate::hosts::exec::rows::docker;
    use crate::hosts::gate::{CommandDeadline, HostGate, Priority};

    const COMMIT_FROM_STDIN: &[&str] = &["commit", "-F", "-"];
    const OWNED_WORKTREE: &str = "/fixture/work/owned";
    const MULTILINE_MESSAGE: &str = "-- Tiếng Việt 'quotes' \"double quotes\"\r\n第二行 🐢\n-end\n";

    thread_local! {
        static TRANSPORT_SCRIPT: Cell<Option<&'static str>> = const { Cell::new(None) };
    }

    pub(super) fn recording_transport(command: Command) -> Command {
        let Some(script) = TRANSPORT_SCRIPT.get() else {
            return command;
        };
        assert!(command.get_program() == "docker");
        let argv = command.get_args().collect::<Vec<_>>();
        assert!(argv[..5] == ["exec", "-i", "stdin-fixture", "sh", "-c"]);
        assert!(argv[5].to_str().unwrap().contains(WORKTREE_GUARD));
        assert!(
            argv[6..]
                == [
                    "sh",
                    "/fixture/work",
                    OWNED_WORKTREE,
                    "/fixture/repo",
                    "git",
                    "-c",
                    "core.fsmonitor=false",
                    "commit",
                    "-F",
                    "-"
                ]
        );

        recording_child(script)
    }

    pub(super) fn recording_child(script: &str) -> Command {
        let mut child = proc::cmd(if cfg!(windows) {
            let git = proc::resolve_program("git").expect("Git is needed for tests");
            git_bash_for(&git)
                .expect("Git Bash alongside Git is needed for the recording transport")
        } else {
            "bash".into()
        });
        child.args(["-c", script]);
        child
    }

    fn git_bash_for(git: &Path) -> Option<std::path::PathBuf> {
        git.parent()?
            .ancestors()
            .flat_map(|root| [root.join("bin/bash.exe"), root.join("usr/bin/bash.exe")])
            .find(|path| path.is_file())
    }

    #[test]
    fn git_bash_lookup_handles_git_for_windows_layouts() {
        for (git, bash) in [
            ("cmd/git.exe", "bin/bash.exe"),
            ("bin/git.exe", "bin/bash.exe"),
            ("mingw64/bin/git.exe", "usr/bin/bash.exe"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let git_path = root.path().join(git);
            let bash = root.path().join(bash);
            for file in [&git_path, &bash] {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, []).unwrap();
            }
            let located = git_bash_for(&git_path).and_then(|path| path.canonicalize().ok());
            assert!(
                located.is_some_and(|path| path == bash.canonicalize().unwrap()),
                "Git Bash lookup failed for {git}"
            );
        }
    }

    fn commit_runner(id: &str) -> Runner {
        let mut host = docker("stdin-fixture");
        host.id = id.into();
        host.work_root = Some("/fixture/work".into());
        Runner::HostWorktree {
            host,
            repo: "/fixture/repo".into(),
            path: OWNED_WORKTREE.into(),
        }
    }

    fn recorded_commit(
        id: &str,
        script: &'static str,
        input: &str,
        timeout: Duration,
    ) -> Result<String, GitError> {
        let _deadline = CommandDeadline::new(timeout);
        TRANSPORT_SCRIPT.set(Some(script));
        let result =
            commit_runner(id).run_git_stdin(Path::new(OWNED_WORKTREE), COMMIT_FROM_STDIN, input);
        TRANSPORT_SCRIPT.set(None);
        result
    }

    #[test]
    fn guarded_stdin_reaches_only_owned_worktree() {
        let id = "docker:stdin-owned";
        let runner = commit_runner(id);
        let Runner::HostWorktree { host, .. } = &runner else {
            unreachable!();
        };
        TRANSPORT_SCRIPT.set(Some("exit 0"));
        for (runner, path, args) in [
            (
                &Runner::Host(host.clone()),
                OWNED_WORKTREE,
                COMMIT_FROM_STDIN,
            ),
            (&runner, "/fixture/work/other", COMMIT_FROM_STDIN),
            (&runner, OWNED_WORKTREE, &["hash-object", "--stdin"][..]),
        ] {
            assert!(matches!(
                runner.run_git_stdin(Path::new(path), args, MULTILINE_MESSAGE),
                Err(GitError::RemoteOperationRefused)
            ));
        }
        let input = MULTILINE_MESSAGE.repeat(2048);
        let result = recorded_commit(id, "cat", &input, Duration::from_secs(5));
        assert!(
            result
                .as_deref()
                .is_ok_and(|output| output.as_bytes() == input.as_bytes()),
            "the verified commit should receive byte-exact stdin before EOF, got {:?}",
            result.err()
        );
        assert!(matches!(
            recorded_commit(id, "exit 97", MULTILINE_MESSAGE, Duration::from_secs(5)),
            Err(GitError::RemoteOperationRefused)
        ));
    }

    #[test]
    fn guarded_stdin_failures_are_uncertain_and_release_admission() {
        let gate = HostGate::global();
        let id = "docker:stdin-fixture";
        let input = "x".repeat(1024 * 1024);
        for (failure, script, timeout) in [
            ("early exit", "exit 0", Duration::from_secs(5)),
            ("blocked input", "exec sleep 20", Duration::from_millis(300)),
            (
                "oversized output",
                "cat >/dev/null; head -c 16777217 /dev/zero",
                Duration::from_secs(5),
            ),
            (
                "lost connection",
                "cat >/dev/null; exit 255",
                Duration::from_secs(5),
            ),
            (
                "deadline after EOF",
                "cat >/dev/null; exec sleep 20",
                Duration::from_millis(300),
            ),
        ] {
            // Hold three slots so a single leaked slot prevents the following capture.
            gate.run_with(id, Priority::User, None, || {
                gate.run_with(id, Priority::User, None, || {
                    gate.run_with(id, Priority::User, None, || {
                        let start = Instant::now();
                        let error =
                            recorded_commit(id, script, &input, timeout).expect_err(failure);
                        assert!(
                            error.to_string().contains("outcome is uncertain"),
                            "{failure}: expected an uncertain outcome, got {error}"
                        );
                        assert!(
                            start.elapsed() < timeout + Duration::from_secs(3),
                            "{failure}"
                        );
                        assert!(
                            recorded_commit(id, "cat", "probe", Duration::from_secs(2))
                                .is_ok_and(|s| s == "probe"),
                            "host permit leaked after {failure}"
                        );
                    })
                })
            })
            .flatten()
            .flatten()
            .unwrap();
        }
    }

    // S-GL-13
    #[test]
    fn git_refusals_keep_specific_ipc_codes_and_details() {
        use crate::error::ipc_error;

        for (error, expected) in [
            (
                remote_refusal(),
                "[remote_git_operation_refused] git: Remote Git operation refused",
            ),
            (
                validate_ref_argument("-ref").unwrap_err(),
                "[git_ref_starts_with_dash] git: Git refs must not start with '-'",
            ),
        ] {
            assert_eq!(ipc_error(&CoreError::from(error)), expected);
        }
    }

    // S-VM-10. Green API: Runner::Local; run_git(&self, &Path, &[&str]) ->
    // Result<String, GitError>; run_git_stdin(&self, &Path, &[&str], &str) ->
    // Result<String, GitError>; run_git_allow_codes(&self, &Path, &[&str], &[i32])
    // -> Result<String, GitError>. The absent Runner is the intended red boundary.
    #[test]
    fn runner_local_unchanged() {
        let repo = crate::testing::TestRepo::new();
        let runner = super::Runner::Local;
        for args in [
            vec!["status", "--porcelain=v2", "--branch"],
            vec!["rev-parse", "HEAD"],
            vec!["log", "-1", "--format=%s"],
        ] {
            let expected = run_git(&repo.path, &args).unwrap();
            assert!(runner.run_git(&repo.path, &args).unwrap() == expected);
            // Inspect only: do not print command lines, even on assertion failure.
            let cmd = command(&repo.path, &args);
            assert!(cmd.get_program() == "git");
            assert!(cmd.get_current_dir() == Some(repo.path.as_path()));
            assert!(cmd.get_args().eq(args.iter().map(std::ffi::OsStr::new)));
        }
        let args = ["hash-object", "--stdin"];
        let input = "private temp repository\n";
        assert!(
            runner.run_git_stdin(&repo.path, &args, input).unwrap()
                == run_git_stdin(&repo.path, &args, input).unwrap()
        );
        let args = ["show-ref", "--verify", "--quiet", "refs/heads/absent"];
        assert!(
            runner
                .run_git_allow_codes(&repo.path, &args, &[0, 1])
                .unwrap()
                == run_git_allow_codes(&repo.path, &args, &[0, 1]).unwrap()
        );
        assert!(runner.run_git(&repo.path, &args).is_err());
        let worktree = repo.dir.path().join("local-worktree");
        worktree::add_worktree(&repo.path, &worktree, "local-test", "main", true).unwrap();
        assert!(
            runner
                .run_git(&worktree, &["branch", "--show-current"])
                .unwrap()
                == "local-test\n"
        );
        worktree::remove_worktree(&repo.path, &worktree, false).unwrap();
        assert!(!worktree.exists());
    }

    // S-SE-5: Git diagnostics used by branch deletion must not depend on the UI locale.
    #[test]
    fn r8_git_pins_diagnostic_locale() {
        let command = command(Path::new("."), &["--version"]);
        let env: std::collections::HashMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("LC_ALL")),
            Some(&Some(std::ffi::OsStr::new("C")))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("LANGUAGE")),
            Some(&Some(std::ffi::OsStr::new("")))
        );
    }

    #[test]
    fn run_git_stdin_passes_input() {
        let dir = crate::testing::temp_dir();
        assert_eq!(
            run_git_stdin(dir.path(), &["hash-object", "--stdin"], "hi\n")
                .unwrap()
                .trim(),
            "45b983be36b73c0788dc9cbcb76cbb80fc7bb057"
        );
    }

    #[test]
    fn run_git_stdin_reports_git_failure() {
        let dir = crate::testing::temp_dir();
        let err = run_git_stdin(dir.path(), &["no-such-subcommand"], "hi\n").unwrap_err();
        assert!(
            matches!(err, GitError::Failed { ref stderr, .. } if stderr.contains("no-such-subcommand"))
        );
    }
}
