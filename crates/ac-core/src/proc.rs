use std::ffi::OsStr;
use std::process::{Child, Command, Stdio};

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

/// The program and arguments that start `program args…` the way a person types it. On Windows a bare name goes through
/// `cmd.exe /D /C`: an npm-installed CLI (Codex) is a `.cmd` shim, which `CreateProcess` does not find by its bare name.
/// A path (a configured override) is started as it is.
pub fn cli_argv(program: &str, args: &[&str]) -> (String, Vec<String>) {
    let bare = !program.contains(['\\', '/']);
    if cfg!(windows) && bare {
        let argv = ["/D", "/C", program]
            .into_iter()
            .chain(args.iter().copied());
        ("cmd.exe".into(), argv.map(String::from).collect())
    } else {
        (program.into(), args.iter().map(|a| (*a).into()).collect())
    }
}

/// [`cmd`] for [`cli_argv`]: how version probes and login checks start an agent CLI.
pub fn cli(program: &str, args: &[&str]) -> Command {
    let (program, args) = cli_argv(program, args);
    let mut command = cmd(program);
    command.args(args);
    command
}

/// Ends a child together with what it started (on Windows `taskkill /T`: the `cmd.exe` wrapper of [`cli`] is not the CLI).
pub fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    let _ = cmd("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

/// What a command printed and whether it succeeded.
pub struct Captured {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command to its end for at most `timeout` and collects what it prints. `None` when it does not start or does
/// not end in time (the process and what it started are then ended).
pub fn run_capture(mut command: Command, timeout: std::time::Duration) -> Option<Captured> {
    fn drain(mut pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let (stdout, stderr) = (drain(child.stdout.take()?), drain(child.stderr.take()?));
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                kill_tree(&mut child);
                return None;
            }
        }
    };
    Some(Captured {
        success: status.success(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Runs `program args…` and returns the first line of its stdout, trimmed.
/// `None` when the program is missing, exits with an error, or prints nothing.
pub fn first_line_of(program: &str, args: &[&str]) -> Option<String> {
    let out = cli(program, args).output().ok()?;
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

    // S-AC-6: the npm-installed Codex is `codex.cmd`; a bare `codex` must still start.
    #[cfg(windows)]
    #[test]
    fn a_cmd_shim_on_path_is_found_by_its_bare_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fakecli.cmd"), "@echo fakecli 1.2.3\n").unwrap();
        let path = format!(
            "{};{}",
            dir.path().display(),
            std::env::var("PATH").unwrap()
        );
        let out = cli("fakecli", &[])
            .env("PATH", path)
            .output()
            .expect("fakecli starts");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "fakecli 1.2.3");
    }

    #[test]
    fn a_path_is_started_as_it_is_and_a_bare_name_through_cmd_on_windows() {
        let (program, args) = cli_argv("D:\\tools\\codex.cmd", &["login"]);
        assert_eq!(
            (program.as_str(), args),
            ("D:\\tools\\codex.cmd", vec!["login".to_string()])
        );
        let (program, args) = cli_argv("codex", &["login", "status"]);
        if cfg!(windows) {
            assert_eq!(
                (program.as_str(), args),
                (
                    "cmd.exe",
                    ["/D", "/C", "codex", "login", "status"]
                        .map(String::from)
                        .to_vec()
                )
            );
        } else {
            assert_eq!(
                (program.as_str(), args),
                ("codex", vec!["login".to_string(), "status".to_string()])
            );
        }
    }
}
