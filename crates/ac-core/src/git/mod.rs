pub mod diff;
pub mod local_files;
pub mod status;
pub mod worktree;

use std::io::{self, Write};
use std::path::Path;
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
        self.host_argv_for(cwd, program, args, false)
    }

    fn host_argv_for(
        &self,
        cwd: &str,
        program: &str,
        args: &[&str],
        forward_stdin: bool,
    ) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>), GitError> {
        if let Self::HostWorktree { host, repo, path } = self {
            let (_, repo, root) = Self::Host(host.clone()).host_context(repo)?;
            if cwd != path || posix_path(path)? != *path {
                return Err(remote_refusal());
            }
            let script = format!("{TRUSTED_WORK_ROOT}{WORKTREE_GUARD}\ncd -- \"$2\" || exit 97\n[ \"$(pwd -P)\" = \"$2\" ] || exit 97\nverify_worktree \"$1\" \"$2\" \"$3\" </dev/null || exit 97\nshift 3\nexec \"$@\"");
            let argv = [
                ["-c", &script, "sh", &root, path, &repo, program].as_slice(),
                args,
            ]
            .concat();
            return if forward_stdin {
                crate::hosts::exec::host_argv_with_stdin(host, "sh", &argv)
            } else {
                crate::hosts::exec::host_argv(host, None, "sh", &argv)
            }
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
            Self::HostWorktree { host, .. } if args == ["commit", "-F", "-"] => {
                let args = ["-c", "core.fsmonitor=false", "commit", "-F", "-"];
                let (program, argv) = self.host_argv_for(
                    cwd.to_str().ok_or_else(remote_refusal)?,
                    "git",
                    &args,
                    true,
                )?;
                let command = remote_command(&program, &argv);
                let timeout = Duration::from_secs(30);
                let _deadline = CommandDeadline::new(timeout);
                HostGate::global()
                    .run_with(&host.id, Priority::User, None, || {
                        if remaining(timeout).is_zero()
                            || !crate::recovery::wsl_ready(
                                host,
                                crate::monitor::remote::read_wsl_running,
                            )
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

fn remote_command(program: &Path, argv: &[std::ffi::OsString]) -> std::process::Command {
    let mut command = proc::cmd(program);
    command.args(argv);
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
    #[error("Invalid base upstream: {0}")]
    InvalidBaseUpstream(String),
    #[error("Remote Git operation refused")]
    RemoteOperationRefused,
    #[error("Remote commit outcome is uncertain")]
    RemoteCommitUncertain,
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
            Self::Failed { .. } | Self::Invalid(_) | Self::RemoteCommitUncertain => ErrorCode::Git,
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
