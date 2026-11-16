use std::ffi::OsStr;
use std::process::{Command, Stdio};

/// Windows `CREATE_NO_WINDOW`: a console program started by a GUI app gets no console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The only way the core starts a process (git, version probes, agents, editors):
/// no console window on Windows, stdin closed.
pub fn cmd(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Runs `program args…` and returns the first line of its stdout, trimmed.
/// `None` when the program is missing, exits with an error, or prints nothing.
pub fn first_line_of(program: &str, args: &[&str]) -> Option<String> {
    let out = cmd(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_line_of_reads_the_version_line() {
        let v = first_line_of("git", &["--version"]).expect("git must be installed");
        assert!(v.starts_with("git version"), "{v}");
    }

    #[test]
    fn first_line_of_is_none_for_a_missing_program() {
        assert_eq!(
            first_line_of("agent-console-no-such-program", &["--version"]),
            None
        );
    }

    #[test]
    fn first_line_of_is_none_when_the_program_fails() {
        assert_eq!(first_line_of("git", &["no-such-subcommand"]), None);
    }
}
