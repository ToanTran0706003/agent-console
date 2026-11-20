use std::path::{Component, Path, PathBuf};

use super::{run_git, run_git_allow_codes, run_git_stdin, GitError};

pub fn ensure_inside(worktree: &Path, rel: &str) -> Result<PathBuf, GitError> {
    let path = Path::new(rel);
    let joined = worktree.join(path);
    if path.components().any(|component| {
        matches!(
            component,
            Component::Prefix(_) | Component::RootDir | Component::ParentDir
        )
    }) || !joined.starts_with(worktree)
    {
        return Err(GitError::Invalid(
            "Path must stay inside the worktree".into(),
        ));
    }
    Ok(joined)
}

fn is_tracked(worktree: &Path, path: &str) -> Result<bool, GitError> {
    run_git_allow_codes(
        worktree,
        &["ls-files", "--error-unmatch", "--", path],
        &[0, 1],
    )
    .map(|output| !output.is_empty())
}

pub fn diff_file(worktree: &Path, path: &str, staged: bool) -> Result<String, GitError> {
    ensure_inside(worktree, path)?;
    if staged {
        run_git(worktree, &["diff", "--cached", "--", path])
    } else if is_tracked(worktree, path)? {
        run_git(worktree, &["diff", "--", path])
    } else {
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        run_git_allow_codes(worktree, &["diff", "--no-index", "--", null, path], &[0, 1])
    }
}

pub fn diff_file_with_base(
    worktree: &Path,
    path: &str,
    staged: bool,
    preference: crate::settings_blocks::source_control::CompareBase,
) -> Result<String, GitError> {
    ensure_inside(worktree, path)?;
    if !staged && is_tracked(worktree, path)? {
        if let Some(base) = super::status::compare_base(worktree, preference)? {
            return run_git(worktree, &["diff", &base, "--", path]);
        }
    }
    diff_file(worktree, path, staged)
}

/// Remote paths stay strings; neither ensure_inside nor any Windows filesystem API sees them.
pub fn diff_file_with_runner(
    runner: &super::Runner,
    worktree: &str,
    path: &str,
    staged: bool,
    preference: crate::settings_blocks::source_control::CompareBase,
) -> Result<String, GitError> {
    if matches!(runner, super::Runner::Local) {
        return diff_file_with_base(Path::new(worktree), path, staged, preference);
    }
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.chars().any(char::is_control)
        || path.split('/').any(|s| s == "..")
    {
        return Err(super::remote_refusal());
    }
    // Path is only an opaque adapter for Runner's shared signature; it is never opened locally.
    let cwd = Path::new(worktree);
    let options = ["--literal-pathspecs", "-c", "core.fsmonitor=false"];
    let run = |args: &[&str]| runner.run_git(cwd, &[options.as_slice(), args].concat());
    let diff = ["diff", "--no-ext-diff", "--no-textconv"];
    if staged {
        return run(&[diff.as_slice(), &["--cached", "--", path]].concat());
    }
    let tracked = !run(&["ls-files", "--", path])?.is_empty();
    if tracked {
        if preference == crate::settings_blocks::source_control::CompareBase::Upstream
            && super::status::status_with_runner(runner, cwd)?
                .upstream
                .is_some()
        {
            let base = run(&["rev-parse", "--verify", "@{upstream}^{commit}"])?;
            let base = base.strip_suffix('\n').unwrap_or(&base);
            if !matches!(base.len(), 40 | 64) || !base.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(super::remote_refusal());
            }
            return run(&[diff.as_slice(), &[base, "--", path]].concat());
        }
        run(&[diff.as_slice(), &["--", path]].concat())
    } else {
        // --no-index reads the filesystem directly, including paths behind symlinked parents.
        const UNTRACKED_DIFF: &str = r#"
            folder=$(pwd -P) || exit 97
            actual=$(realpath -e -- "$1") || exit 97
            [ "$actual" = "$folder/$1" ] && [ -f "$actual" ] || exit 97
            exec git --literal-pathspecs diff --no-ext-diff --no-textconv --no-index -- /dev/null "$1"
        "#;
        let (program, argv) =
            runner.host_argv(worktree, "sh", &["-c", UNTRACKED_DIFF, "sh", path])?;
        super::Runner::capture_allow_codes(&program, &argv, &[0, 1])
    }
}

pub fn stage(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["add", "--"];
    for path in paths {
        ensure_inside(worktree, path)?;
        args.push(path);
    }
    if paths.is_empty() {
        return Ok(());
    }
    run_git(worktree, &args).map(|_| ())
}

pub fn unstage(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["restore", "--staged", "--"];
    for path in paths {
        ensure_inside(worktree, path)?;
        args.push(path);
    }
    if paths.is_empty() {
        return Ok(());
    }
    run_git(worktree, &args).map(|_| ())
}

/// Tracked paths go back to HEAD; untracked files and folders go to the Recycle Bin, never a permanent delete.
pub fn discard(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    discard_with(worktree, paths, &recycle)
}

pub(crate) fn discard_with(
    worktree: &Path,
    paths: &[String],
    trash: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<(), GitError> {
    let resolved = paths
        .iter()
        .map(|path| ensure_inside(worktree, path))
        .collect::<Result<Vec<_>, _>>()?;
    for (path, resolved) in paths.iter().zip(resolved) {
        if is_tracked(worktree, path)? {
            run_git(
                worktree,
                &["restore", "--worktree", "--source=HEAD", "--", path],
            )?;
        } else {
            let failed = |error: std::io::Error| GitError::Failed {
                args: format!("discard {path}"),
                stderr: error.to_string(),
            };
            // Resolve the parent, not the target: an outside link itself may be removed,
            // but deleting one of its children must never reach outside the worktree.
            let parent = resolved
                .parent()
                .ok_or_else(|| GitError::Invalid("Path must stay inside the worktree".into()))?;
            let parent = std::fs::canonicalize(parent).map_err(&failed)?;
            if !parent.starts_with(std::fs::canonicalize(worktree).map_err(&failed)?) {
                return Err(GitError::Invalid(
                    "Path must stay inside the worktree".into(),
                ));
            }
            let meta = std::fs::symlink_metadata(&resolved).map_err(&failed)?;
            // A link is removed itself (its target is untouched, nothing is lost); real files and folders are recycled.
            let result = if meta.file_type().is_symlink() {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::FileTypeExt;
                    if meta.file_type().is_symlink_dir() {
                        std::fs::remove_dir(&resolved)
                    } else {
                        std::fs::remove_file(&resolved)
                    }
                }
                #[cfg(not(windows))]
                std::fs::remove_file(&resolved)
            } else {
                trash(&resolved)
            };
            result.map_err(failed)?;
        }
    }
    Ok(())
}

/// The real Recycle Bin. Testing builds delete instead: tests never fill the user's Recycle Bin (the discard logic is
/// tested with an injected trash).
fn recycle(path: &Path) -> std::io::Result<()> {
    #[cfg(any(test, feature = "testing"))]
    return if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    #[cfg(all(windows, not(any(test, feature = "testing"))))]
    {
        use windows_sys::Win32::UI::Shell::{
            SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
            FOF_NO_CONNECTED_ELEMENTS, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
        };
        let from = shell_path(path)?;
        let mut operation = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            // No extra "move to Recycle Bin?" prompt (the app already confirmed), but Windows asks before anything
            // would be deleted for good instead of recycled.
            // No connected elements: the shell would treat `x.html` and its `x_files` folder as one unit and recycle both.
            fFlags: (FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_WANTNUKEWARNING
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_NO_CONNECTED_ELEMENTS) as u16,
            ..Default::default()
        };
        // SAFETY: `from` is a double-NUL-terminated wide string that outlives the call; the struct is fully initialized.
        let code = unsafe { SHFileOperationW(&mut operation) };
        if code != 0 {
            return Err(std::io::Error::other(format!(
                "could not move it to the Recycle Bin (shell error {code:#x})"
            )));
        }
        if operation.fAnyOperationsAborted != 0 {
            return Err(std::io::Error::other(
                "moving it to the Recycle Bin was cancelled",
            ));
        }
        Ok(())
    }
    #[cfg(all(not(windows), not(any(test, feature = "testing"))))]
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// A plain absolute path for the shell API (it does not accept the verbatim prefix, does not reliably take `/` as a
/// separator and resolves a relative path against the process's current folder), double-NUL terminated. Anything else
/// is refused: nothing is deleted.
#[cfg_attr(any(not(windows), feature = "testing"), allow(dead_code))]
fn shell_path(path: &Path) -> std::io::Result<Vec<u16>> {
    let text = path.to_string_lossy();
    let plain = match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(unc), _) => format!(r"\\{unc}"),
        (None, Some(local)) => local.to_owned(),
        (None, None) => text.into_owned(),
    };
    // A git path joined to the worktree (`dir/sub/x.txt`) keeps its `/`: make every separator a `\` before any check.
    let plain = plain.replace('/', r"\");
    let bytes = plain.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\";
    let unc =
        plain.starts_with(r"\\") && !plain.starts_with(r"\\?\") && !plain.starts_with(r"\\.\");
    if !(drive || unc) {
        return Err(std::io::Error::other(
            "this path cannot be moved to the Recycle Bin; nothing was deleted",
        ));
    }
    // The shell API is limited to MAX_PATH: a longer path is refused here, plainly.
    if plain.encode_utf16().count() >= 260 {
        return Err(std::io::Error::other(
            "the path is too long for the Recycle Bin (260 characters); nothing was deleted",
        ));
    }
    // A `.` or `..` step is a relative step the shell resolves to another path than the one the checks looked at: refuse it.
    if plain.split('\\').any(|name| matches!(name, "." | "..")) {
        return Err(std::io::Error::other(
            "a '.' or '..' step cannot go to the Recycle Bin; nothing was deleted",
        ));
    }
    // The shell trims a trailing dot or space from a name (`note.txt.` is `note.txt`), so it could pick another file than the
    // one the checks looked at: refuse such a name. Not names, so skipped: `C:`, or for `\\server\share` the two empty parts
    // before the server, then the server and the share.
    let before_names = if drive { 1 } else { 4 };
    if plain
        .split('\\')
        .skip(before_names)
        .any(|name| name.ends_with(['.', ' ']))
    {
        return Err(std::io::Error::other(
            "a name ending in a dot or a space cannot go to the Recycle Bin; nothing was deleted",
        ));
    }
    Ok(plain.encode_utf16().chain([0, 0]).collect())
}

pub fn commit(worktree: &Path, message: &str) -> Result<(), GitError> {
    if message.trim().is_empty() {
        return Err(GitError::Invalid("Commit message is empty".into()));
    }
    run_git_stdin(worktree, &["commit", "-F", "-"], message).map(|_| ())
}

pub fn commit_command_text(message: &str) -> String {
    format!("git commit -m '{}'", message.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // S-CG-1: an untracked file or folder goes to the Recycle Bin (undoable), never a permanent delete.
    #[test]
    fn discard_sends_untracked_paths_to_the_trash_and_restores_tracked_ones() {
        let r = crate::testing::TestRepo::new();
        r.commit_file("a.txt", "1\n");
        std::fs::write(r.path.join("a.txt"), "changed\n").unwrap();
        std::fs::write(r.path.join("junk.txt"), "x").unwrap();
        std::fs::create_dir_all(r.path.join("dir/sub")).unwrap();
        std::fs::write(r.path.join("dir/sub/n.txt"), "x").unwrap();
        let trashed = Mutex::new(Vec::new());
        let trash = |path: &Path| {
            trashed.lock().unwrap().push(path.to_path_buf());
            Ok(())
        };
        discard_with(
            &r.path,
            &["a.txt".into(), "junk.txt".into(), "dir".into()],
            &trash,
        )
        .unwrap();
        assert_eq!(
            *trashed.lock().unwrap(),
            [r.path.join("junk.txt"), r.path.join("dir")]
        );
        assert!(trashed
            .lock()
            .unwrap()
            .iter()
            .all(|path| path.is_absolute()));
        // The trash moved nothing here, and discard itself deleted nothing.
        assert!(r.path.join("junk.txt").exists() && r.path.join("dir/sub/n.txt").exists());
        assert_eq!(
            std::fs::read_to_string(r.path.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "1\n"
        );
    }

    // S-CG-1: a trash failure is reported, and the path is not deleted instead.
    #[test]
    fn a_trash_failure_keeps_the_file() {
        let r = crate::testing::TestRepo::new();
        r.commit_file("a.txt", "1\n");
        std::fs::write(r.path.join("junk.txt"), "x").unwrap();
        let trash = |_: &Path| Err(std::io::Error::other("the Recycle Bin refused"));
        let error = discard_with(&r.path, &["junk.txt".into()], &trash).unwrap_err();
        assert!(
            error.to_string().contains("the Recycle Bin refused"),
            "{error}"
        );
        assert!(r.path.join("junk.txt").exists());
    }

    // S-CG-1: the shell API needs a plain absolute path: no verbatim prefix, double-NUL terminated.
    #[test]
    fn the_shell_path_is_plain_and_double_nul_terminated() {
        let shell =
            |path: &str| shell_path(Path::new(path)).map(|wide| String::from_utf16_lossy(&wide));
        assert_eq!(
            shell(r"\\?\C:\work\junk.txt").unwrap(),
            concat!(r"C:\work\junk.txt", "\0\0")
        );
        assert_eq!(
            shell(r"C:\work\dir").unwrap(),
            concat!(r"C:\work\dir", "\0\0")
        );
        // A verbatim UNC path stays a UNC path, never a relative "UNC\server\…".
        assert_eq!(
            shell(r"\\?\UNC\server\share\w\x").unwrap(),
            concat!(r"\\server\share\w\x", "\0\0")
        );
        assert_eq!(
            shell(r"\\server\share\x").unwrap(),
            concat!(r"\\server\share\x", "\0\0")
        );
        // Relative, device and too-long paths are refused: the shell would resolve or fail them its own way.
        for refused in [r"UNC\server\share\x", r"work\x", r"\\.\C:\x", r"\x"] {
            assert!(shell(refused).is_err(), "{refused}");
        }
        let long = format!(r"C:\{}", "a".repeat(257));
        assert!(shell(&long).unwrap_err().to_string().contains("too long"));
    }

    // S-CG-1: the shell trims a trailing dot or space from a name (`note.txt.` is `note.txt`), so it could recycle another
    // file than the one that was checked. Such a path is refused before the shell call, nothing is deleted.
    #[test]
    fn the_shell_path_refuses_a_name_that_ends_in_a_dot_or_a_space() {
        for refused in [
            r"C:\work\note.txt.",
            r"C:\work\dir \x",
            r"C:\work\a.\b",
            r"C:\work\note.txt ",
            r"C:\work\...",
            // a git-style relative path keeps its `/` once it is joined to the worktree
            r"C:\work\dir./x",
            r"C:\work\dir/x.",
            r"\\?\C:\work\note.txt.",
            r"\\?\UNC\server\share\dir.\x",
            r"\\server\share\x ",
            // `.` and `..` are relative steps the shell resolves to another path than the one that was checked (with the git
            // `/` too)
            r"C:\work\.\x",
            r"C:\work\..\x",
            r"C:\work\dir/./x",
            r"C:\work\dir/../x",
            r"\\?\C:\work\..\x",
        ] {
            match shell_path(Path::new(refused)) {
                Ok(_) => panic!("{refused} was accepted"),
                Err(error) => assert!(
                    error.to_string().ends_with("; nothing was deleted"),
                    "{refused}: {error}"
                ),
            }
        }
        // Dots and spaces inside a name, a trailing separator and the drive or server and share names themselves are not
        // trimmed by the shell.
        for kept in [
            r"C:\work\.hidden",
            r"C:\work\a b\c.d",
            r"C:\work\dir\",
            r"\\server.\share\x",
        ] {
            assert!(shell_path(Path::new(kept)).is_ok(), "{kept}");
        }
    }

    // S-CG-1: spaces and non-ASCII letters inside a name reach the shell exactly: the buffer is the path in UTF-16 plus two NULs.
    #[test]
    fn the_shell_path_keeps_spaces_and_non_ascii_names_exactly() {
        let name = r"C:\work\ghi chú.txt";
        let expected: Vec<u16> = concat!(r"C:\work\ghi chú.txt", "\0\0")
            .encode_utf16()
            .collect();
        assert_eq!(shell_path(Path::new(name)).unwrap(), expected);
        assert_eq!(expected[14], 0x00FA, "ú is one UTF-16 unit");
    }

    // S-CG-1: a git path joined to the worktree keeps its `/` (`C:\work\dir/sub/x.txt`), which the shell API does not take as a
    // separator reliably, so a file in a subfolder would fail to recycle: it reaches the shell with `\` only.
    #[test]
    fn the_shell_path_turns_slashes_into_backslashes() {
        let expected: Vec<u16> = concat!(r"C:\work\dir\sub\x.txt", "\0\0")
            .encode_utf16()
            .collect();
        for joined in [r"C:\work\dir/sub/x.txt", r"\\?\C:\work\dir/sub/x.txt"] {
            assert_eq!(shell_path(Path::new(joined)).unwrap(), expected, "{joined}");
        }
    }
}
