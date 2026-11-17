use std::io::{self, Read};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::proc::cmd;
use crate::{CoreError, Result};

/// How long `open_in_editor` waits for `code` to say whether it started. The launcher returns at once; a slow start of
/// the editor itself is not waited for.
const EDITOR_WAIT: Duration = Duration::from_secs(5);

const CODE_NOT_FOUND: &str = "VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.";

fn ensure_exists(path: &Path) -> Result<()> {
    if path.exists() {
        Ok(())
    } else {
        Err(CoreError::Invalid("Path does not exist".into()))
    }
}

/// The command line that opens `path` in VS Code. On Windows `code` is `code.cmd`, which `Command::new("code")` does not
/// find even when VS Code is installed, so it goes through `cmd /C`.
pub fn editor_command(path: &Path) -> (String, Vec<String>) {
    let path = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        ("cmd".into(), vec!["/C".into(), "code".into(), path])
    } else {
        ("code".into(), vec![path])
    }
}

/// What the end of `code` says. `cmd` reports a command it cannot find with exit code 9009, or with 1 and a line saying
/// "not recognized"; either is the one message that tells the user how to put `code` on the PATH.
pub fn interpret_editor_exit(code: Option<i32>, stderr: &str) -> Result<()> {
    if code == Some(0) {
        return Ok(());
    }
    if code == Some(9009) || stderr.contains("not recognized") {
        return Err(CoreError::Invalid(CODE_NOT_FOUND.into()));
    }
    let said = stderr.trim();
    Err(CoreError::Process(match (code, said.is_empty()) {
        (Some(c), true) => format!("VS Code did not open the folder (exit code {c})"),
        (Some(c), false) => format!("VS Code did not open the folder (exit code {c}): {said}"),
        (None, _) => "VS Code ended without an exit code".into(),
    }))
}

/// Windows only: is there a `code` launcher (`code.cmd`, `code.exe`…) on the PATH? `cmd` answers a missing command in the
/// language of the system, so on a Vietnamese Windows the "not recognized" text of `interpret_editor_exit` would never match.
#[cfg(windows)]
fn code_on_path() -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    std::env::split_paths(&path).any(|dir| {
        extensions
            .split(';')
            .filter(|ext| !ext.is_empty())
            .any(|ext| dir.join(format!("code{ext}")).is_file())
    })
}

/// Opens `path` in VS Code and waits up to five seconds to learn whether `code` started. Rejects, with the way to fix it,
/// when `code` is not on the PATH.
pub fn open_in_editor(path: &Path) -> Result<()> {
    ensure_exists(path)?;
    #[cfg(windows)]
    if !code_on_path() {
        return Err(CoreError::Invalid(CODE_NOT_FOUND.into()));
    }
    let (program, args) = editor_command(path);
    let mut child = cmd(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                CoreError::Invalid(CODE_NOT_FOUND.into())
            } else {
                CoreError::Process(format!("could not start VS Code: {e}"))
            }
        })?;
    // Read stderr on a thread: if the editor keeps the pipe open after the launcher is gone, a plain read would never return.
    let (tx, rx) = mpsc::channel();
    if let Some(mut stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            let _ = tx.send(text);
        });
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr = rx
                    .recv_timeout(Duration::from_millis(500))
                    .unwrap_or_default();
                return interpret_editor_exit(status.code(), &stderr);
            }
            Ok(None) if started.elapsed() < EDITOR_WAIT => {
                std::thread::sleep(Duration::from_millis(25))
            }
            Ok(None) => return Ok(()), // still starting: the editor is on its way
            Err(e) => return Err(CoreError::Process(format!("could not start VS Code: {e}"))),
        }
    }
}

/// Explorer answers 1 even when it worked (and 0, or nothing, when it handed the folder to a window that was already
/// open): only another code is worth a log line.
pub fn explorer_should_report(code: Option<i32>) -> bool {
    !matches!(code, None | Some(0) | Some(1))
}

/// Opens `path` in the system's file manager. It does not wait for it and does not judge its exit code: a thread only
/// reaps the process and logs an odd code.
pub fn open_folder(path: &Path) -> Result<()> {
    ensure_exists(path)?;
    let mut child = cmd(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn()
    .map_err(|e| CoreError::Process(format!("could not open the folder: {e}")))?;
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            if explorer_should_report(status.code()) {
                tracing::warn!(%status, "the file manager ended with an unexpected exit code");
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const NOT_FOUND: &str = "VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.";

    #[test]
    fn editor_command_uses_cmd_wrapper() {
        let (prog, args) = editor_command(Path::new("C:\\w\\my repo"));
        if cfg!(windows) {
            assert_eq!(prog, "cmd");
            assert_eq!(args, vec!["/C", "code", "C:\\w\\my repo"]);
        } else {
            assert_eq!(prog, "code");
            assert_eq!(args, vec!["C:\\w\\my repo"]);
        }
    }

    #[test]
    fn interpret_editor_exit_maps_not_found() {
        assert!(interpret_editor_exit(Some(0), "").is_ok());
        let e = interpret_editor_exit(Some(9009), "")
            .unwrap_err()
            .to_string();
        assert!(e.contains("Install 'code' command in PATH"), "{e}");
        assert_eq!(e, NOT_FOUND);
        assert!(interpret_editor_exit(
            Some(1),
            "'code' is not recognized as an internal or external command"
        )
        .is_err());
    }

    #[test]
    fn interpret_editor_exit_says_what_else_went_wrong() {
        let e = interpret_editor_exit(Some(3), "cannot open C:\\x\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("code 3") && e.contains("cannot open C:\\x"),
            "{e}"
        );
        assert!(interpret_editor_exit(None, "").is_err());
        // a "not recognized" line is the missing command whatever the exit code says
        assert_eq!(
            interpret_editor_exit(
                Some(255),
                "x is not recognized as an internal or external command"
            )
            .unwrap_err()
            .to_string(),
            NOT_FOUND
        );
    }

    #[test]
    fn open_rejects_missing_path() {
        let missing = Path::new("C:\\definitely\\missing\\x");
        assert_eq!(
            open_in_editor(missing).unwrap_err().to_string(),
            "Path does not exist"
        );
        assert_eq!(
            open_folder(missing).unwrap_err().to_string(),
            "Path does not exist"
        );
    }

    #[test]
    fn open_folder_ignores_explorer_exit_code() {
        // Explorer answers 1 even when it worked, and 0 or nothing when it handed the folder to a running window.
        assert!(!explorer_should_report(Some(1)));
        assert!(!explorer_should_report(Some(0)));
        assert!(!explorer_should_report(None));
        assert!(explorer_should_report(Some(2)));
    }
}
