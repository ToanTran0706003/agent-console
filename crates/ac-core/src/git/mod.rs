pub mod diff;
pub mod local_files;
pub mod status;
pub mod worktree;

use std::io::{self, Write};
use std::path::Path;
use std::process::Stdio;

use crate::error::ErrorCode;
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
        if let Self::HostWorktree { host, repo, path } = self {
            let (_, repo, root) = Self::Host(host.clone()).host_context(repo)?;
            if cwd != path || posix_path(path)? != *path {
                return Err(remote_refusal());
            }
            let script = format!("{TRUSTED_WORK_ROOT}{WORKTREE_GUARD}\ncd -- \"$2\" || exit 97\n[ \"$(pwd -P)\" = \"$2\" ] || exit 97\nverify_worktree \"$1\" \"$2\" \"$3\" || exit 97\nshift 3\nexec \"$@\"");
            let argv = [
                ["-c", &script, "sh", &root, path, &repo, program].as_slice(),
                args,
            ]
            .concat();
            return crate::hosts::exec::host_argv(host, None, "sh", &argv)
                .map_err(|_| remote_refusal());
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

    pub fn run_git_stdin(
        &self,
        cwd: &Path,
        args: &[&str],
        input: &str,
    ) -> Result<String, GitError> {
        match self {
            Self::Local => run_git_stdin(cwd, args, input),
            // Existing bounded proc API has no stdin writer. Do not silently drop input or use an unbounded spawn.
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
            crate::monitor::remote::read_wsl_running,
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
        let mut command = proc::cmd(program);
        command.args(argv).stdin(Stdio::null());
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
    #[error("Invalid base upstream: {0}")]
    InvalidBaseUpstream(String),
    #[error("Remote Git operation refused")]
    RemoteOperationRefused,
    #[error("Git refs must not start with '-'")]
    RefStartsWithDash,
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
            Self::InvalidBaseUpstream(_) => ErrorCode::InvalidBaseUpstream,
            Self::RemoteOperationRefused => ErrorCode::RemoteGitOperationRefused,
            Self::RefStartsWithDash => ErrorCode::GitRefStartsWithDash,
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
mod tests {
    use super::*;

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
