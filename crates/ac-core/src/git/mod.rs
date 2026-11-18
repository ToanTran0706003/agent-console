pub mod diff;
pub mod status;
pub mod worktree;

use std::io::{self, Write};
use std::path::Path;
use std::process::Stdio;

use crate::{proc, CoreError};

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git is not installed or not on PATH")]
    Missing,
    #[error("{stderr}")]
    Failed { args: String, stderr: String },
    #[error("{0}")]
    Invalid(String),
}

impl From<GitError> for CoreError {
    fn from(error: GitError) -> Self {
        Self::Git(error.to_string())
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
        return Err(GitError::Invalid("Git refs must not start with '-'".into()));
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
    if let Ok(head) = run_git(
        repo,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) {
        if let Some(branch) = head.trim().strip_prefix("origin/") {
            return Ok(branch.to_string());
        }
    }
    for branch in ["main", "master"] {
        let reference = format!("refs/heads/{branch}");
        if run_git(repo, &["show-ref", "--verify", "--quiet", &reference]).is_ok() {
            return Ok(branch.to_string());
        }
    }
    // symbolic-ref also names the branch of a repository without commits, where rev-parse fails; a detached HEAD
    // still falls back to rev-parse.
    run_git(repo, &["symbolic-ref", "--short", "HEAD"])
        .or_else(|_| run_git(repo, &["rev-parse", "--abbrev-ref", "HEAD"]))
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
