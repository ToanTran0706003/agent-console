use std::ffi::OsStr;
use std::path::{Path, PathBuf};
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

/// Finds a file on PATH, including npm's `.cmd` shims on Windows. Explicit paths are never searched on PATH.
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    resolve_in(
        program,
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("PATHEXT").as_deref(),
    )
}

fn resolve_in(program: &str, path: Option<&OsStr>, _pathext: Option<&OsStr>) -> Option<PathBuf> {
    if program.contains(['\\', '/']) {
        return Path::new(program).is_file().then(|| PathBuf::from(program));
    }
    if program.is_empty() {
        return None;
    }
    #[cfg(windows)]
    let extensions = _pathext
        .unwrap_or_else(|| OsStr::new(".COM;.EXE;.BAT;.CMD"))
        .to_string_lossy();
    for dir in std::env::split_paths(path?) {
        let candidate = dir.join(program);
        if (!cfg!(windows) || Path::new(program).extension().is_some()) && candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        for extension in extensions.split(';').filter(|ext| !ext.is_empty()) {
            let mut name = std::ffi::OsString::from(program);
            name.push(extension);
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// [`resolve_program`] for a configured path or a default name, or the "not found" error the chat shows as
/// `notice.cli_missing` (its kind is `NotFound`).
pub(crate) fn find_cli(program: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let name = program.as_ref().to_string_lossy();
    resolve_program(&name).ok_or_else(|| cli_not_found(&name))
}

pub(crate) fn cli_not_found(program: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("{program} CLI not found on PATH. Install it or set its path in Settings."),
    )
}

/// portable-pty does not use std's batch-file handling. Only PTY login, with fixed literal arguments, needs a shell.
pub fn pty_cli_argv(program: &Path, args: &[&str]) -> (String, Vec<String>) {
    let program = program.to_string_lossy().into_owned();
    let batch = cfg!(windows)
        && Path::new(&program)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    if batch {
        (
            "cmd.exe".into(),
            ["/D", "/C", &program]
                .into_iter()
                .chain(args.iter().copied())
                .map(String::from)
                .collect(),
        )
    } else {
        (program, args.iter().map(|arg| (*arg).into()).collect())
    }
}

/// Ends a child together with what it started (on Windows `taskkill /T`, including node children of CLI shims).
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

#[cfg(test)]
mod tests {
    use super::*;

    // S-AC-6
    #[test]
    fn resolve_in_respects_path_order_and_missing_programs() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) {
            "fakecli.EXE"
        } else {
            "fakecli"
        };
        for dir in [&first, &second] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let path = std::env::join_paths([first.path(), second.path()]).unwrap();
        assert_eq!(
            resolve_in("fakecli", Some(&path), None),
            Some(first.path().join(name))
        );
        let reversed = std::env::join_paths([second.path(), first.path()]).unwrap();
        assert_eq!(
            resolve_in("fakecli", Some(&reversed), None),
            Some(second.path().join(name))
        );
        assert_eq!(resolve_in("missing", Some(&path), None), None);
        assert_eq!(resolve_in("fakecli", None, None), None);
        #[cfg(windows)]
        {
            std::fs::remove_file(first.path().join(name)).unwrap();
            std::fs::write(first.path().join("fakecli.CMD"), "").unwrap();
            assert_eq!(
                resolve_in("fakecli", Some(&path), None),
                Some(first.path().join("fakecli.CMD"))
            );
        }
    }

    // S-AC-6
    #[test]
    fn resolve_in_uses_explicit_paths_only_when_they_are_files() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("fakecli.cmd");
        std::fs::write(&program, "").unwrap();
        assert_eq!(
            resolve_in(program.to_str().unwrap(), None, None),
            Some(program.clone())
        );
        assert_eq!(resolve_in(dir.path().to_str().unwrap(), None, None), None);
        std::fs::remove_file(&program).unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            resolve_in(program.to_str().unwrap(), Some(&path), None),
            None
        );
    }

    // S-AC-6
    #[cfg(windows)]
    #[test]
    fn resolve_in_uses_pathext_order_defaults_and_existing_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        for name in ["fakecli.cmd", "fakecli.exe", "fakecli.cmd.exe", "fakecli"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        assert_eq!(
            resolve_in("fakecli", Some(&path), Some(OsStr::new(".CMD;.EXE"))),
            Some(dir.path().join("fakecli.CMD"))
        );
        assert_eq!(
            resolve_in("fakecli", Some(&path), None),
            Some(dir.path().join("fakecli.EXE"))
        );
        assert_eq!(
            resolve_in("fakecli.cmd", Some(&path), Some(OsStr::new(".EXE"))),
            Some(dir.path().join("fakecli.cmd"))
        );
    }

    // S-AC-6
    #[test]
    fn missing_cli_error_is_actionable_and_keeps_the_not_found_kind() {
        let error = cli_not_found("claude");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            error.to_string(),
            "claude CLI not found on PATH. Install it or set its path in Settings."
        );
    }

    // S-AC-6: the npm-installed Codex is `codex.cmd`; a bare `codex` must still start.
    #[cfg(windows)]
    #[test]
    fn a_cmd_shim_on_path_is_found_by_its_bare_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fakecli.cmd"), "@echo fakecli 1.2.3\n").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        let resolved = resolve_in("fakecli", Some(&path), Some(OsStr::new(".CMD"))).unwrap();
        let out = cmd(resolved).output().expect("fakecli starts");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "fakecli 1.2.3");
    }

    // S-AC-6
    #[test]
    fn a_resolved_path_is_direct_and_only_pty_batch_login_uses_cmd() {
        for name in ["codex.exe", "codex.cmd", "codex.BAT"] {
            let path = std::env::temp_dir().join("tools with spaces").join(name);
            assert_eq!(cmd(&path).get_program(), path.as_os_str());
            let (program, args) = pty_cli_argv(&path, &["login"]);
            if cfg!(windows) && name != "codex.exe" {
                assert_eq!(program, "cmd.exe");
                assert_eq!(args, vec!["/D", "/C", path.to_str().unwrap(), "login"]);
            } else {
                assert_eq!(program, path.to_string_lossy());
                assert_eq!(args, vec!["login"]);
            }
        }
    }
}
