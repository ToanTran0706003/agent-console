use crate::error::ErrorCode;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::hosts::exec::remote_name;
use crate::hosts::ports::require_enabled;
use crate::hosts::valid_work_root;
use crate::model::{Host, HostKind};
use crate::proc::cmd;
use crate::{CoreError, Result};

/// How long `open_in_editor` waits for `code` to say whether it started. The launcher returns at once; a slow start of
/// the editor itself is not waited for.
const EDITOR_WAIT: Duration = Duration::from_secs(5);

const CODE_NOT_FOUND: &str = "VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.";

/// Launch a configured program directly. Only a complete "{path}" argument is
/// substituted; std's batch-file argument quoting keeps shell metacharacters literal.
pub fn open_in(
    settings: &crate::settings_blocks::GeneralSettings,
    id: &str,
    path: &Path,
) -> Result<()> {
    ensure_exists(path)?;
    let entry = settings
        .open_in
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| {
            CoreError::coded(
                ErrorCode::UnknownOpenIn,
                format!("unknown open_in id: {id}"),
            )
        })?;
    let program = crate::proc::resolve_program(&entry.program).ok_or_else(|| {
        CoreError::coded(
            ErrorCode::OpenInProgramMissing,
            format!("{} not found on PATH", entry.program),
        )
    })?;
    let args: Vec<OsString> = entry
        .args
        .iter()
        .map(|arg| {
            if arg == "{path}" {
                path.as_os_str().to_owned()
            } else {
                OsString::from(arg)
            }
        })
        .collect();
    let mut child = cmd(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            CoreError::coded(
                ErrorCode::OpenInLaunchFailed,
                format!("could not start {}: {error}", entry.label),
            )
        })?;
    std::thread::spawn(move || {
        if let Err(error) = child.wait() {
            tracing::warn!("could not reap open_in program: {error}");
        }
    });
    Ok(())
}

fn ensure_exists(path: &Path) -> Result<()> {
    if path.exists() {
        Ok(())
    } else {
        Err(CoreError::coded(
            ErrorCode::PathMissing,
            "Path does not exist",
        ))
    }
}

/// The `code` launcher found on the PATH (`code.cmd` on Windows), or the message that says how to put it there.
fn code_launcher() -> Result<PathBuf> {
    crate::proc::resolve_program("code")
        .ok_or_else(|| CoreError::coded(ErrorCode::VsCodeCliMissing, CODE_NOT_FOUND))
}

/// The command line that opens `path` in VS Code: the `code` launcher found on the PATH (`code.cmd` on Windows), started
/// directly. Never through `cmd /C`: a folder named `x&md,y` would run `md` there, while std quotes a batch file's
/// arguments safely.
pub fn editor_command(path: &Path) -> Result<(PathBuf, Vec<OsString>)> {
    Ok((code_launcher()?, vec![path.as_os_str().to_owned()]))
}

/// What the end of `code` says. `cmd` reports a command it cannot find with exit code 9009, or with 1 and a line saying
/// "not recognized"; either is the one message that tells the user how to put `code` on the PATH.
pub fn interpret_editor_exit(code: Option<i32>, stderr: &str) -> Result<()> {
    if code == Some(0) {
        return Ok(());
    }
    if code == Some(9009) || stderr.contains("not recognized") {
        return Err(CoreError::coded(
            ErrorCode::VsCodeCliMissing,
            CODE_NOT_FOUND,
        ));
    }
    let said = stderr.trim();
    let Some(c) = code else {
        return Err(CoreError::coded(
            ErrorCode::VsCodeNoExitCode,
            "VS Code ended without an exit code",
        ));
    };
    let detail = if said.is_empty() {
        format!("VS Code did not open the folder (exit code {c})")
    } else {
        format!("VS Code did not open the folder (exit code {c}): {said}")
    };
    Err(CoreError::coded(ErrorCode::VsCodeOpenFailed, detail))
}

/// Opens `path` in VS Code and waits up to five seconds to learn whether `code` started. Rejects, with the way to fix it,
/// when `code` is not on the PATH.
pub fn open_in_editor(path: &Path) -> Result<()> {
    ensure_exists(path)?;
    let (program, args) = editor_command(path)?;
    run_editor(program, args)
}

fn goto_location(mut location: OsString, line: u32, column: Option<u32>) -> Result<OsString> {
    if line == 0 || column == Some(0) {
        return Err(CoreError::Invalid(
            "Line and column must be at least 1".into(),
        ));
    }
    location.push(format!(":{line}"));
    if let Some(column) = column {
        location.push(format!(":{column}"));
    }
    Ok(location)
}

fn goto_args(path: &Path, line: u32, column: Option<u32>) -> Result<Vec<OsString>> {
    Ok(vec![
        "-g".into(),
        goto_location(path.as_os_str().to_owned(), line, column)?,
    ])
}

pub(crate) fn local_disk_path(path: &Path) -> bool {
    matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
}

/// Opens an existing absolute file at a 1-based line/column, through the same launcher and errors as `open_in_editor`.
pub fn open_in_editor_at(path: &Path, line: u32, column: Option<u32>) -> Result<()> {
    if !local_disk_path(path) || !path.is_absolute() || !path.is_file() {
        return Err(CoreError::coded(
            ErrorCode::PathMissing,
            "Path does not exist",
        ));
    }
    let args = goto_args(path, line, column)?;
    run_editor(code_launcher()?, args)
}

/// Starts the `code` launcher with `args` and waits up to five seconds to learn whether it started: what `open_in_editor` and
/// `open_remote_in_editor` share.
fn run_editor(program: PathBuf, args: Vec<OsString>) -> Result<()> {
    let mut child = cmd(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                CoreError::coded(ErrorCode::VsCodeCliMissing, CODE_NOT_FOUND)
            } else {
                CoreError::coded(
                    ErrorCode::VsCodeLaunchFailed,
                    format!("could not start VS Code: {e}"),
                )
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
            Err(e) => {
                return Err(CoreError::coded(
                    ErrorCode::VsCodeLaunchFailed,
                    format!("could not start VS Code: {e}"),
                ))
            }
        }
    }
}

/// A refusal of [`vscode_remote_uri`]. The text is fixed: it never repeats what was refused, which may hold a control
/// character.
fn refuse(why: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::VsCodeRemoteOpenFailed,
        format!("not opened in VS Code Remote: {why}"),
    )
}

/// The segments of an absolute POSIX path as the host reads it: an empty segment (`//`, a trailing `/`) and `.` are nothing.
/// A `..` never gets here (`valid_work_root` refuses it). Case counts: the hosts are Linux.
fn segments(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .collect()
}

/// `segments` as the path of a URI: `/` before each, and every byte of a segment outside `A-Z a-z 0-9 - . _ ~` as `%XX`
/// (capital hex, one per UTF-8 byte). So a folder name holds no `/`, `?`, `#`, `%`, space, quote or any other character that a
/// URI, a command line or a batch file reads as more than text; `%` itself is `%25`.
fn uri_path(segments: &[&str]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut path = String::new();
    for segment in segments {
        path.push('/');
        for &byte in segment.as_bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                path.push(char::from(byte));
            } else {
                path.push('%');
                path.push(char::from(HEX[usize::from(byte >> 4)]));
                path.push(char::from(HEX[usize::from(byte & 15)]));
            }
        }
    }
    path
}

/// The authority of a container: `attached-container+` and the lowercase hex of the UTF-8 bytes of the JSON
/// `{"containerName":"/<name>"}`, no spaces (`/demo-ctr` gives the hex of `fixtures/protocol/remote/vscode-remote-uris.txt`).
///
/// ponytail: BEST EFFORT. VS Code does not officially support this form (a maintainer, 2021: "Not officially supported"; the
/// hex is the community spelling; PROTOCOLS "Remote hosts" answer 8), and no VS Code was started to try it. If the user's VS
/// Code takes another spelling (the plain container name), `code` says so and that message comes back as the error; change
/// the authority here then.
fn container_authority(name: &str) -> String {
    let json = serde_json::json!({ "containerName": format!("/{name}") }).to_string();
    let hex: String = json.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("attached-container+{hex}")
}

/// The VS Code Remote URI that opens `path` on `host` (S-VM-13): `vscode-remote://<authority><path>`, the authority being
/// `wsl+<distro>`, `ssh-remote+<alias>` or, best effort, `attached-container+<hex>` ([`container_authority`]). The forms are
/// those of PROTOCOLS "Remote hosts" answer 8, BELIEVED from the documentation: VS Code was never started to try them.
///
/// Everything is checked again on EVERY call, because a database row is not trusted (`host_from_row` checks nothing) and a
/// caller may pass anything. Nothing is run, so a refusal starts no process:
/// - this computer is not a remote host, and a host that is switched off is not opened (`require_enabled`);
/// - the name (WSL: `distro`; SSH and Docker: `target`, which must be there) is checked by `exec::remote_name`, the rules of
///   `host_argv`: `valid_target`, no `@-` (after the `@` of `user@host` ssh reads the host, and `a@-oProxyCommand=x` would
///   make it an option), and for a container no `@` at all. It is never taken from the id. After that it holds only letters,
///   digits and `.` `_` `@` `-`, so it needs no escaping in the authority;
/// - the host has a work folder that passes `valid_work_root` (checked again too), and `path` passes it as well: an absolute
///   POSIX path, at most 4096 bytes, no control character, no `..` segment (`~` and `$HOME` cannot be resolved when the URI
///   is built, PROTOCOLS answer 8);
/// - `path` is the work folder or under it, compared as `/` segments with the empty and `.` ones dropped: `/srv/w` is not
///   under `/srv/w2`, and `/srv/w//a/./b/` is `/srv/w/a/b`. The URI holds the path that was compared, normalized, never
///   the text as it was given.
///
/// The path is encoded by [`uri_path`]: nothing of it can end the path, start a query, or be read by a command line or a
/// batch file as anything but text. Every error text is fixed.
///
/// ponytail: the check is lexical. A symlink inside the work folder that points outside it is followed by the host when VS
/// Code opens the folder; resolving it (`realpath` on the host) would start a process, and opening is read-only. The delete
/// of M11-T17 does resolve it.
pub fn vscode_remote_uri(host: &Host, path: &str) -> Result<String> {
    let name = require_enabled(host)
        .and_then(|()| remote_name(host))
        .map_err(|error| CoreError::coded(ErrorCode::VsCodeRemoteOpenFailed, error.to_string()))?;
    let root = host
        .work_root
        .as_deref()
        .filter(|root| valid_work_root(root))
        .ok_or_else(|| refuse("the host has no usable work folder"))?;
    if !valid_work_root(path) {
        return Err(refuse("the path is not an absolute path on the host"));
    }
    let path = segments(path);
    if !path.starts_with(&segments(root)) {
        return Err(refuse("the path is not in the work folder of the host"));
    }
    let authority = match host.kind {
        HostKind::Wsl => format!("wsl+{name}"),
        HostKind::Ssh => format!("ssh-remote+{name}"),
        HostKind::Docker => container_authority(name),
        // `remote_name` has refused this computer already
        HostKind::Local => return Err(refuse("this computer is not a remote host")),
    };
    Ok(format!("vscode-remote://{authority}{}", uri_path(&path)))
}

/// The command line that opens `path` of `host` in VS Code Remote: the same `code` launcher as [`editor_command`], started
/// directly with exactly two arguments, `--folder-uri` and the URI of [`vscode_remote_uri`]. Never a shell string: the URI
/// holds only letters, digits and `- . _ ~ / % + : @`, so it is one argument for std's batch-file quoting of `code.cmd` and
/// for the launcher. The URI comes first: a row that is refused never looks for `code`.
pub fn remote_editor_command(host: &Host, path: &str) -> Result<(PathBuf, Vec<OsString>)> {
    let uri = vscode_remote_uri(host, path)?;
    Ok((code_launcher()?, vec!["--folder-uri".into(), uri.into()]))
}

/// Opens `path` of `host` in VS Code Remote (S-VM-13) and waits up to five seconds to learn whether `code` started, as
/// [`open_in_editor`] does: the same launcher, the same wait and the same messages (`code` not on the PATH, its exit code and
/// what it said). It cannot tell whether VS Code then connects to the host, and VS Code (not this app) boots a stopped WSL
/// distro when it does. Rejects a row that [`vscode_remote_uri`] refuses before anything is started.
pub fn open_remote_in_editor(host: &Host, path: &str) -> Result<()> {
    let (program, args) = remote_editor_command(host, path)?;
    #[cfg(windows)]
    check_remote_batch_length(&program, &args[1])?;
    run_editor(program, args)
}

/// The validated Remote URI followed by a numeric position, added after percent encoding; exactly three arguments.
pub fn remote_goto_command(
    host: &Host,
    path: &str,
    line: u32,
    column: Option<u32>,
) -> Result<(PathBuf, Vec<OsString>)> {
    let uri = vscode_remote_uri(host, path)?;
    let location = goto_location(uri.into(), line, column)?;
    Ok((
        code_launcher()?,
        vec!["--goto".into(), "--file-uri".into(), location],
    ))
}

/// Opens a Remote file at its position, retaining remote path refusals, batch length limit, wait and error handling.
pub fn open_remote_in_editor_at(
    host: &Host,
    path: &str,
    line: u32,
    column: Option<u32>,
) -> Result<()> {
    let (program, args) = remote_goto_command(host, path, line, column)?;
    #[cfg(windows)]
    check_remote_batch_length(&program, &args[2])?;
    run_editor(program, args)
}

#[cfg(windows)]
fn check_remote_batch_length(program: &Path, uri: &std::ffi::OsStr) -> Result<()> {
    let batch = program.extension().and_then(|extension| extension.to_str());
    if !batch.is_some_and(|extension| {
        extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
    }) {
        return Ok(());
    }
    // shortcut: cmd limits batch command lines to 8191 UTF-16 units. Rust 1.96's
    // append_bat_arg adds seven units per percent; the URI is ASCII. OsStr::len
    // upper-bounds the launcher's UTF-16 length; 1024 reserves fixed flags, quotes
    // and the path prefix. Larger URIs need a non-batch launcher.
    let uri = uri.as_encoded_bytes();
    let estimated = uri.len()
        + 7 * uri.iter().filter(|&&byte| byte == b'%').count()
        + program.as_os_str().len()
        + 1024;
    if estimated > 8191 {
        return Err(refuse(
            "the URI exceeds the VS Code Windows batch launcher length limit",
        ));
    }
    Ok(())
}

/// Explorer answers 1 even when it worked (and 0, or nothing, when it handed the folder to a window that was already
/// open): only another code is worth a log line.
pub fn explorer_should_report(code: Option<i32>) -> bool {
    !matches!(code, None | Some(0) | Some(1))
}

/// Opens `path` in the system's file manager. It does not wait for it and does not judge its exit code: a thread only
/// reaps the process and logs an odd code.
pub fn open_folder(path: &Path) -> Result<()> {
    let mut child = folder_command(path)?.spawn().map_err(|e| {
        CoreError::coded(
            ErrorCode::OpenFolderFailed,
            format!("could not open the folder: {e}"),
        )
    })?;
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            if explorer_should_report(status.code()) {
                tracing::warn!(%status, "the file manager ended with an unexpected exit code");
            }
        }
    });
    Ok(())
}

fn folder_command(path: &Path) -> Result<std::process::Command> {
    ensure_exists(path)?;
    if !path.is_dir() {
        return Err(CoreError::coded(
            ErrorCode::OpenFolderFailed,
            "Path is not a folder",
        ));
    }
    let mut command = cmd(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    });
    command.arg(path);
    Ok(command)
}

/// S-IMG-4: the one argument that makes Explorer open the folder of `path` with the file selected. Explorer reads it
/// raw, so the path is quoted here and passed through `raw_arg` (a Windows path cannot contain `"`).
pub fn reveal_arg(path: &Path) -> OsString {
    let mut arg = OsString::from("/select,\"");
    arg.push(path.as_os_str());
    arg.push("\"");
    arg
}

/// S-IMG-4: shows `path` selected in its folder. The path must exist.
pub fn reveal_file(path: &Path) -> Result<()> {
    ensure_exists(path)?;
    let mut command = cmd("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(reveal_arg(path));
    }
    #[cfg(not(windows))]
    command.arg(path.parent().unwrap_or(path));
    spawn_explorer(command)
}

/// Picture names `open_file` hands to the default app. Anything else is refused, so a program, a script or a shortcut
/// that happens to hold picture bytes is never run.
const OPENABLE: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// S-IMG-4: opens `path` in its default app. Refuses a folder and any name that is not a picture's.
pub fn open_file(path: &Path) -> Result<()> {
    let picture = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPENABLE.contains(&e.to_ascii_lowercase().as_str()));
    if path.is_dir() || !picture {
        return Err(CoreError::coded(
            ErrorCode::ImageRefused,
            format!("only a picture file can be opened: {}", path.display()),
        ));
    }
    ensure_exists(path)?;
    let mut command = cmd("explorer.exe");
    command.arg(path);
    spawn_explorer(command)
}

fn spawn_explorer(mut command: std::process::Command) -> Result<()> {
    let mut child = command.spawn().map_err(|e| {
        CoreError::coded(
            ErrorCode::OpenFolderFailed,
            format!("could not start Explorer: {e}"),
        )
    })?;
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            if explorer_should_report(status.code()) {
                tracing::warn!(%status, "Explorer ended with an unexpected exit code");
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use super::*;
    use crate::hosts::exec::rows::{docker, ssh, wsl};
    use crate::model::HostKind;

    const NOT_FOUND: &str = "VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.";

    // S-VI-7, S-TM-4
    #[test]
    fn goto_args_name_line_and_column() {
        let path = Path::new(r"C:\work\thư mục & x\main.rs");
        assert_eq!(
            goto_args(path, 42, Some(7)).unwrap(),
            [
                OsString::from("-g"),
                OsString::from(r"C:\work\thư mục & x\main.rs:42:7")
            ]
        );
        assert_eq!(
            goto_args(path, 42, None).unwrap()[1],
            OsString::from(r"C:\work\thư mục & x\main.rs:42")
        );
        assert!(goto_args(path, 0, None).is_err());
        assert!(goto_args(path, 42, Some(0)).is_err());
    }

    // S-VI-7, S-TM-4
    #[test]
    fn goto_refuses_relative_paths_and_non_files_without_starting_code() {
        let temp = crate::testing::temp_dir();
        assert!(open_in_editor_at(Path::new("src/main.rs"), 3, None).is_err());
        assert!(open_in_editor_at(temp.path(), 3, None).is_err());
        assert!(open_in_editor_at(&temp.path().join("missing.rs"), 3, None).is_err());
    }

    // S-VI-7, S-TM-4
    #[cfg(windows)]
    #[test]
    fn local_disk_path_refuses_network_and_device_paths() {
        for (path, expected) in [
            (r"C:\a.rs", true),
            (r"\\?\C:\a.rs", true),
            (r"\\host\share\a.rs", false),
            (r"\\?\UNC\host\share\a.rs", false),
            (r"\\.\pipe\x", false),
            (r"src\a.rs", false),
        ] {
            assert_eq!(local_disk_path(Path::new(path)), expected, "{path}");
        }
    }

    // S-VI-7, S-TM-4, S-VM-13
    #[test]
    fn remote_goto_puts_line_after_the_encoded_path() {
        let installed = crate::proc::resolve_program("code");
        for (host, expected, column) in [
            (
                wsl("Ubuntu"),
                "vscode-remote://wsl+Ubuntu/home/u/w/src/a%20b.ts:42:7",
                Some(7),
            ),
            (
                ssh("box"),
                "vscode-remote://ssh-remote+box/home/u/w/src/a%20b.ts:42:7",
                Some(7),
            ),
            (
                wsl("Ubuntu"),
                "vscode-remote://wsl+Ubuntu/home/u/w/src/a%20b.ts:42",
                None,
            ),
        ] {
            match remote_goto_command(&at(host, "/home/u/w"), "/home/u/w/src/a b.ts", 42, column) {
                Ok((program, args)) => {
                    assert_eq!(Some(program), installed);
                    assert_eq!(
                        args,
                        [
                            OsString::from("--goto"),
                            OsString::from("--file-uri"),
                            OsString::from(expected)
                        ]
                    );
                }
                Err(error) => {
                    assert!(installed.is_none());
                    assert_eq!(error.code(), ErrorCode::VsCodeCliMissing);
                }
            }
        }
    }

    // S-VI-7, S-TM-4, S-VM-13
    #[test]
    fn remote_goto_refuses_what_vscode_remote_uri_refuses() {
        let mut off = at(wsl("Ubuntu"), "/srv/w");
        off.enabled = false;
        let mut local = off.clone();
        local.enabled = true;
        local.kind = HostKind::Local;
        for (host, path) in [
            (at(wsl("Ubuntu"), "/srv/w"), "/etc/a.ts"),
            (at(ssh("box"), "/srv/w"), "/srv/w/../a.ts"),
            (off, "/srv/w/a.ts"),
            (local, "/srv/w/a.ts"),
        ] {
            let expected = vscode_remote_uri(&host, path).unwrap_err();
            let actual = remote_goto_command(&host, path, 42, Some(7)).unwrap_err();
            assert_eq!(actual.code(), expected.code());
            assert_eq!(actual.to_string(), expected.to_string());
        }
    }

    // S-IMG-4
    #[test]
    fn reveal_argv_selects_file() {
        assert_eq!(
            reveal_arg(Path::new(r"C:\Users\demo\a b\shot.png")),
            OsString::from(r#"/select,"C:\Users\demo\a b\shot.png""#)
        );
    }

    // S-IMG-4: refused before anything is started.
    #[test]
    fn open_file_refuses_programs() {
        let dir = crate::testing::temp_dir();
        for name in [
            "x.exe",
            "x.bat",
            "x.cmd",
            "x.ps1",
            "x.lnk",
            "x.png.exe",
            "noext",
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, b"\x89PNG\r\n\x1a\n").unwrap();
            let error = open_file(&path).unwrap_err();
            assert!(
                matches!(
                    error,
                    CoreError::Coded {
                        code: ErrorCode::ImageRefused,
                        ..
                    }
                ),
                "{name}: {error:?}"
            );
        }
        let folder = dir.path().join("pictures.png");
        std::fs::create_dir(&folder).unwrap();
        assert!(matches!(
            open_file(&folder).unwrap_err(),
            CoreError::Coded {
                code: ErrorCode::ImageRefused,
                ..
            }
        ));
    }

    // S-VM-13: only Windows batch launchers have this limit; percent escaping counts.
    #[cfg(windows)]
    #[test]
    fn vscode_remote_batch_length_limit() {
        let escaped = OsString::from("%20".repeat(800));
        for launcher in ["C:\\synthetic\\code.CMD", "C:\\synthetic\\code.bAt"] {
            assert!(check_remote_batch_length(Path::new(launcher), &escaped).is_err());
            assert!(check_remote_batch_length(
                Path::new(launcher),
                OsStr::new("vscode-remote://ssh-remote+fake/srv/w")
            )
            .is_ok());
        }
        assert!(check_remote_batch_length(Path::new("C:\\synthetic\\code.exe"), &escaped).is_ok());
    }

    // S-SE-10
    #[test]
    fn se_open_in_rejects_missing_program_path_and_id() {
        use crate::settings_blocks::general::{GeneralSettings, OpenIn};
        let dir = tempfile::tempdir().unwrap();
        let settings = GeneralSettings {
            open_in: vec![OpenIn {
                id: "missing".into(),
                label: "Missing".into(),
                program: "ac-editor-that-does-not-exist-12345".into(),
                args: vec!["{path}".into()],
            }],
            ..Default::default()
        };
        assert!(
            matches!(open_in(&settings, "missing", dir.path()), Err(CoreError::Coded { code: ErrorCode::OpenInProgramMissing, detail } ) if detail.ends_with("not found on PATH"))
        );
        assert!(matches!(
            open_in(&settings, "unknown", dir.path()),
            Err(CoreError::Coded {
                code: ErrorCode::UnknownOpenIn,
                ..
            })
        ));
        assert_eq!(
            open_in(&settings, "missing", &dir.path().join("gone"))
                .unwrap_err()
                .to_string(),
            "Path does not exist"
        );
    }

    // S-SE-10
    #[cfg(windows)]
    #[test]
    fn se_open_in_passes_ampersand_folder_as_one_argument() {
        use crate::settings_blocks::general::{GeneralSettings, OpenIn};
        let dir = crate::testing::temp_dir();
        let folder = dir.path().join("x&md,injected");
        std::fs::create_dir(&folder).unwrap();
        let seen = dir.path().join("seen.txt");
        let runner = dir.path().join("editor.cmd");
        std::fs::write(&runner, format!(
            "@echo off\r\nif not exist \"%~2\" exit /b 3\r\nif not \"%~1\"==\"--folder\" exit /b 4\r\nif not \"%~3\"==\"prefix-{{path}}\" exit /b 5\r\nif not \"%~4\"==\"\" exit /b 6\r\necho \"%~2\"> \"{}\"\r\n",
            seen.display()
        )).unwrap();
        let settings = GeneralSettings {
            open_in: vec![OpenIn {
                id: "editor".into(),
                label: "Editor".into(),
                program: runner.to_string_lossy().into_owned(),
                args: vec!["--folder".into(), "{path}".into(), "prefix-{path}".into()],
            }],
            ..Default::default()
        };
        open_in(&settings, "editor", &folder).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let expected = format!("\"{}\"", folder.display());
        let mut recorded = String::new();
        while Instant::now() < deadline {
            recorded = std::fs::read_to_string(&seen).unwrap_or_default();
            if recorded.trim() == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(recorded.trim(), expected);
        assert!(!dir.path().join("injected").exists());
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
    fn open_folder_refuses_a_file() {
        let dir = crate::testing::temp_dir();
        let file = dir.path().join("plain-file.txt");
        std::fs::write(&file, b"test").unwrap();
        assert_eq!(
            folder_command(&file).err().map(|error| error.code()),
            Some(ErrorCode::OpenFolderFailed),
            "an existing file must be rejected before starting the file manager",
        );
        assert!(folder_command(dir.path()).is_ok());
    }

    #[test]
    fn open_folder_ignores_explorer_exit_code() {
        // Explorer answers 1 even when it worked, and 0 or nothing when it handed the folder to a running window.
        assert!(!explorer_should_report(Some(1)));
        assert!(!explorer_should_report(Some(0)));
        assert!(!explorer_should_report(None));
        assert!(explorer_should_report(Some(2)));
    }

    /// `host` with the work folder `root`.
    fn at(mut host: Host, root: &str) -> Host {
        host.work_root = Some(root.into());
        host
    }

    /// `base` reached by `name` (the distro of a WSL host, the target of the others), with the work folder `/srv/w`.
    fn named(base: &Host, name: Option<&str>) -> Host {
        let mut host = at(base.clone(), "/srv/w");
        let field = if host.kind == HostKind::Wsl {
            &mut host.distro
        } else {
            &mut host.target
        };
        *field = name.map(str::to_owned);
        host
    }

    /// A VS Code Remote refusal must omit the input and control characters from its detail.
    fn assert_refused<T: std::fmt::Debug>(result: Result<T>, what: &str, input: &str) -> String {
        let text = match result {
            Err(CoreError::Coded {
                code: ErrorCode::VsCodeRemoteOpenFailed,
                detail,
            }) => detail,
            other => panic!("{what}: expected a VS Code Remote error, got {other:?}"),
        };
        assert!(!text.contains("not implemented"), "{what}: {text}");
        assert!(!text.chars().any(char::is_control), "{what}: {text:?}");
        assert!(
            input.len() < 4 || !text.contains(input),
            "{what}: the error repeats the input: {text:?}"
        );
        text
    }

    /// The URIs of the `code --folder-uri <uri>` lines of the recorded forms (PROTOCOLS "Remote hosts" answer 8), in file order.
    fn recorded_folder_uris() -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote/vscode-remote-uris.txt");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        text.lines()
            .filter_map(|line| line.strip_prefix("code --folder-uri "))
            .filter_map(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
            .collect()
    }

    // S-VM-13
    // The three recorded forms (PROTOCOLS "Remote hosts" answer 8: BELIEVED from the documentation, VS Code was never
    // started), the hex of the container, and the percent-encoding of the path.
    #[test]
    fn vscode_remote_uri_table() {
        // the `--folder-uri` lines of the fixture, in file order: WSL, SSH, attached container
        let rows = [
            (wsl("Ubuntu"), "/home/demo/work", "/home/demo/work/proj"),
            (ssh("demo-host"), "/home/demo/work", "/home/demo/work/proj"),
            (docker("demo-ctr"), "/workspace", "/workspace/proj"),
        ];
        let recorded = recorded_folder_uris();
        assert_eq!(recorded.len(), rows.len(), "{recorded:?}");
        for ((host, root, path), want) in rows.into_iter().zip(&recorded) {
            let id = host.id.clone();
            let uri = vscode_remote_uri(&at(host, root), path).unwrap();
            assert_eq!(&uri, want, "{id}");
        }

        // the container enters the hex as "/<name>" in the compact JSON; these strings were computed outside this code
        for (name, hex) in [
            (
                "demo-ctr",
                "7b22636f6e7461696e65724e616d65223a222f64656d6f2d637472227d",
            ),
            (
                "web.1",
                "7b22636f6e7461696e65724e616d65223a222f7765622e31227d",
            ),
            (
                "a_B-2.x",
                "7b22636f6e7461696e65724e616d65223a222f615f422d322e78227d",
            ),
            ("0", "7b22636f6e7461696e65724e616d65223a222f30227d"),
        ] {
            let uri = vscode_remote_uri(&at(docker(name), "/workspace"), "/workspace/p").unwrap();
            assert_eq!(
                uri,
                format!("vscode-remote://attached-container+{hex}/workspace/p"),
                "{name}"
            );
        }

        // a distro and an alias are the authority as they are; `user@host` is an alias too
        for (host, authority) in [
            (wsl("Ubuntu-22.04"), "wsl+Ubuntu-22.04"),
            (ssh("user@build-box.lan"), "ssh-remote+user@build-box.lan"),
            (ssh("my_box-2"), "ssh-remote+my_box-2"),
        ] {
            let uri = vscode_remote_uri(&at(host, "/srv/w"), "/srv/w/p").unwrap();
            assert_eq!(uri, format!("vscode-remote://{authority}/srv/w/p"));
        }

        // every byte of a folder name outside `A-Z a-z 0-9 - . _ ~` is `%XX` (capital hex, one per UTF-8 byte): the `%` itself,
        // `#` and `?` too, so that a folder name can never end the path or start a query or a fragment
        let encoded = [
            ("a b", "a%20b"),
            ("100%", "100%25"),
            ("%2F", "%252F"),
            ("a#b", "a%23b"),
            ("a?b", "a%3Fb"),
            ("caf\u{e9}", "caf%C3%A9"),
            ("\u{1b0}", "%C6%B0"),
            ("d\u{1ef1} \u{e1}n", "d%E1%BB%B1%20%C3%A1n"),
            ("\u{1f600}", "%F0%9F%98%80"),
            ("\u{a0}", "%C2%A0"),
            ("a+b", "a%2Bb"),
            ("a&b", "a%26b"),
            ("a=b", "a%3Db"),
            ("a,b", "a%2Cb"),
            ("a;b", "a%3Bb"),
            ("a:b", "a%3Ab"),
            ("a@b", "a%40b"),
            ("$x", "%24x"),
            ("it's", "it%27s"),
            ("\"q\"", "%22q%22"),
            ("a\\b", "a%5Cb"),
            ("a|b", "a%7Cb"),
            ("<a>", "%3Ca%3E"),
            ("(a)", "%28a%29"),
            ("[a]", "%5Ba%5D"),
            ("{a}", "%7Ba%7D"),
            ("!", "%21"),
            ("*", "%2A"),
            ("`", "%60"),
            ("^", "%5E"),
            // what stays as it is
            ("A-z_0.9~", "A-z_0.9~"),
            (".hidden", ".hidden"),
            ("a..b", "a..b"),
        ];
        let host = at(ssh("box"), "/srv/w");
        for (raw, want) in encoded {
            for (path, want_path) in [
                (format!("/srv/w/{raw}"), format!("/srv/w/{want}")),
                (format!("/srv/w/x/{raw}/y"), format!("/srv/w/x/{want}/y")),
            ] {
                let uri = vscode_remote_uri(&host, &path).unwrap();
                assert_eq!(
                    uri,
                    format!("vscode-remote://ssh-remote+box{want_path}"),
                    "{raw:?}"
                );
                // nothing that a URI, a command line or a batch file reads as more than text is left
                assert!(
                    uri.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-._~/%+:@".contains(c)),
                    "{uri}"
                );
            }
        }
    }

    // S-VM-13 (SEC)
    // The folder to open is the work folder of the host or under it, compared as normalized `/` segments: `/srv/w2` is not
    // under `/srv/w`, a `..` is no path, and the URI holds the normalized path that was compared.
    #[test]
    fn vscode_path_must_be_under_work_root() {
        let uri = |root: &str, path: &str| vscode_remote_uri(&at(ssh("box"), root), path);
        let ok_long = format!("/srv/w/{}", "a".repeat(4089));
        assert_eq!(ok_long.len(), 4096);
        for (root, path, want) in [
            ("/srv/w", "/srv/w", "/srv/w"),
            ("/srv/w", "/srv/w/", "/srv/w"),
            ("/srv/w/", "/srv/w", "/srv/w"),
            ("/srv/w", "/srv/w/a", "/srv/w/a"),
            ("/srv/w", "/srv/w//a/./b/", "/srv/w/a/b"),
            ("/srv//w/.", "/srv/w/a", "/srv/w/a"),
            ("/srv/w", "/srv/w/w", "/srv/w/w"),
            ("/srv/w", "/srv/w/a b", "/srv/w/a%20b"),
            ("/srv/w", "/srv/w/..b/c..", "/srv/w/..b/c.."),
            ("/srv/w", ok_long.as_str(), ok_long.as_str()),
        ] {
            assert_eq!(
                uri(root, path).unwrap(),
                format!("vscode-remote://ssh-remote+box{want}"),
                "{root} {path}"
            );
        }

        let too_long = format!("/srv/w/{}", "a".repeat(4090));
        assert_eq!(too_long.len(), 4097);
        for bad in [
            // next to the folder, or above it
            "/srv/w2",
            "/srv/w2/a",
            "/srv/ww",
            "/srv/W",
            "/srv/./w2",
            "/./srv/w2",
            "/srv//w2",
            "/srv/w2/",
            "/srv",
            "/",
            "//",
            "/etc/passwd",
            // `..` is refused, even where it would stay inside
            "/srv/w/../w2",
            "/srv/w/..",
            "/srv/w/a/..",
            "/srv/w/a/../b",
            "/srv/w/a/../../x",
            "/srv/w/../../etc",
            // not an absolute path of the host
            "",
            " ",
            "srv/w/a",
            "./srv/w",
            "w/a",
            "~",
            "~/w",
            "$HOME/w",
            "${HOME}/w",
            "C:\\srv\\w",
            "\\srv\\w",
            "file:///srv/w",
            "vscode-remote://wsl+x/srv/w",
            // a control character or too long
            "/srv/w/a\nb",
            "/srv/w/a\rb",
            "/srv/w/a\tb",
            "/srv/w/a\0b",
            "/srv/w/\u{7f}",
            "/srv/w/\u{85}",
            too_long.as_str(),
        ] {
            assert_refused(uri("/srv/w", bad), "path", bad);
        }

        // the folder of the host is checked again too: a stored row is not trusted
        let long_root = format!("/{}", "a".repeat(4096));
        for bad_root in [
            "",
            "w",
            "srv/w",
            "./w",
            "~",
            "~/w",
            "C:\\w",
            "/",
            "//",
            "/.",
            "/./",
            "/srv/../w",
            "/..",
            "/srv/w/..",
            "/srv/w\n",
            "/srv/w\0",
            "/srv/\u{7f}w",
            long_root.as_str(),
        ] {
            for path in ["/srv/w", "/srv/w/a", bad_root] {
                assert_refused(uri(bad_root, path), "root", "");
            }
        }
        // no work folder at all: there is nothing for the path to be under
        assert_refused(
            vscode_remote_uri(&ssh("box"), "/srv/w"),
            "no work folder",
            "/srv/w",
        );
        // and the text never repeats the path (`assert_refused` looks for it)
        assert_refused(uri("/srv/w", "/srv/zzpath\n"), "path", "zzpath");
    }

    // S-VM-13 (SEC)
    // A stored row is not trusted (`host_from_row` checks nothing): a name that ssh, wsl or docker could read as an option
    // never reaches a URI, and nothing is taken from the id.
    #[test]
    fn vscode_refuses_bad_targets() {
        let bases = [wsl("x"), ssh("x"), docker("x")];
        // an option, an `@-`, nothing; and for a container an `@` at all
        for base in &bases {
            for bad in ["-oProxyCommand=x", "a@-x", ""] {
                assert_refused(
                    vscode_remote_uri(&named(base, Some(bad)), "/srv/w/a"),
                    &format!("{:?} {bad:?}", base.kind),
                    bad,
                );
            }
            assert_refused(
                vscode_remote_uri(&named(base, None), "/srv/w/a"),
                "no name",
                "",
            );
        }
        assert_refused(
            vscode_remote_uri(&named(&bases[2], Some("a@b")), "/srv/w/a"),
            "docker a@b",
            "a@b",
        );

        // the other names that are no host name, for every kind
        let long = "a".repeat(65);
        for bad in [
            "-d",
            "a b",
            "a;b",
            "a|b",
            "a&b",
            "$(id)",
            "a'b",
            "a\"b",
            "a\nb",
            "a\0b",
            "a/b",
            "a\\b",
            "a%20b",
            "a#b",
            "a?b",
            "caf\u{e9}",
            ".a",
            "@a",
            long.as_str(),
        ] {
            for base in &bases {
                assert_refused(
                    vscode_remote_uri(&named(base, Some(bad)), "/srv/w/a"),
                    &format!("{:?}", base.kind),
                    bad,
                );
            }
        }

        // `user@host` is an alias
        let uri = vscode_remote_uri(&named(&bases[1], Some("user@host")), "/srv/w/a").unwrap();
        assert_eq!(uri, "vscode-remote://ssh-remote+user@host/srv/w/a");
        assert!(vscode_remote_uri(&named(&bases[0], Some("Ubuntu-22.04")), "/srv/w/a").is_ok());

        // this computer is not a remote host, and a host that is switched off is not asked, whatever its name and folder
        let mut local = named(&bases[1], Some("box"));
        local.kind = HostKind::Local;
        assert_refused(vscode_remote_uri(&local, "/srv/w/a"), "local", "");
        for base in &bases {
            let mut off = named(base, Some("box"));
            off.enabled = false;
            assert_refused(vscode_remote_uri(&off, "/srv/w/a"), "switched off", "");
        }

        // the name is the distro or the target, never the id
        for base in &bases {
            let mut host = named(base, Some("good"));
            host.id = "evil:evil".into();
            host.name = "evil".into();
            let uri = vscode_remote_uri(&host, "/srv/w/a").unwrap();
            assert!(!uri.contains("evil"), "{uri}");
        }
        let mut host = named(&bases[1], Some("good"));
        host.distro = Some("evil".into());
        let uri = vscode_remote_uri(&host, "/srv/w/a").unwrap();
        assert_eq!(uri, "vscode-remote://ssh-remote+good/srv/w/a");
    }

    // S-VM-13 (SEC)
    // `code --folder-uri <uri>`: two arguments and no more, the URI whole in the second, through the same `code` that
    // `editor_command` finds. The built Command is only read: nothing is started, and this test never changes the PATH (it is
    // the PATH of every test of the process). Where `code` is installed the program must be that file; where it is not, a good
    // row gets the message that says how to install it, never a refusal. `tests/open_editor.rs` puts a stand-in `code` first
    // on the PATH of a process of its own and starts it.
    #[test]
    fn open_remote_builds_one_folder_uri_argument() {
        let installed = crate::proc::resolve_program("code");
        for (host, root, path) in [
            (wsl("Ubuntu"), "/home/demo/work", "/home/demo/work/proj"),
            (ssh("demo-host"), "/home/demo/work", "/home/demo/work/proj"),
            (docker("demo-ctr"), "/workspace", "/workspace/proj"),
        ] {
            let host = at(host, root);
            let uri = vscode_remote_uri(&host, path).unwrap();
            match remote_editor_command(&host, path) {
                Ok((program, args)) => {
                    assert_eq!(
                        Some(&program),
                        installed.as_ref(),
                        "{}: the same `code` as the local open",
                        host.id
                    );
                    assert_eq!(args, [OsString::from("--folder-uri"), OsString::from(&uri)]);
                    // what `open_in_editor` starts: the program and these two arguments, nothing else
                    let mut command = cmd(&program);
                    command.args(&args);
                    assert_eq!(command.get_program(), program.as_os_str());
                    assert_eq!(
                        command.get_args().collect::<Vec<_>>(),
                        [OsStr::new("--folder-uri"), OsStr::new(&uri)]
                    );
                }
                Err(error) => {
                    assert!(installed.is_none(), "{}: {error}", host.id);
                    assert_eq!(error.to_string(), NOT_FOUND, "{}", host.id);
                }
            }
        }

        // a folder name that would split or end a command line, or run a command in a batch file, becomes URI text that none
        // of them reads as more than text
        let host = at(ssh("box"), "/srv/w");
        let awkward = "/srv/w/x&md,injected %PATH% 100% \"q\" ^c |d <e> (f) !g; =h '";
        let uri = vscode_remote_uri(&host, awkward).unwrap();
        assert!(!uri.contains("%PATH%"), "{uri}");
        assert!(
            !uri.contains([' ', '&', ',', '"', '^', '|', '<', '>', '(', ')', '!', ';', '=', '\'']),
            "{uri}"
        );

        // a refused row never gets as far as `code`: what comes back is the refusal, whether `code` is installed or not
        // (`open_remote_in_editor` is not called here: a bug that let a row through would start the user's own VS Code)
        assert_refused(remote_editor_command(&host, "/etc"), "outside", "/etc");
        let mut off = host.clone();
        off.enabled = false;
        assert_refused(remote_editor_command(&off, "/srv/w"), "switched off", "");
    }
}
