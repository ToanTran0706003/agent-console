use std::path::{Component, Path, PathBuf};

use super::{run_git, run_git_allow_codes, GitError, Runner};
use crate::model::{CommitResult, CommitReview, GitStatus};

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
        return Err(GitError::PathOutsideWorktree);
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
    if matches!(runner, Runner::Local) {
        return diff_file_with_base(Path::new(worktree), path, staged, preference);
    }
    validate_remote_file(path).map_err(|_| super::remote_refusal())?;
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
        runner.capture_allow_codes(&program, &argv, &[0, 1])
    }
}

pub fn stage(worktree: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["--literal-pathspecs", "add", "--"];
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
    let mut args = vec!["--literal-pathspecs", "restore", "--staged", "--"];
    for path in paths {
        ensure_inside(worktree, path)?;
        args.push(path);
    }
    if paths.is_empty() {
        return Ok(());
    }
    run_git(worktree, &args).map(|_| ())
}

fn validate_remote_file(path: &str) -> Result<(), GitError> {
    if path.contains('\\')
        || (path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && path.as_bytes().get(1..3) == Some(b":/"))
        || path.chars().any(char::is_control)
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(GitError::PathOutsideWorktree);
    }
    Ok(())
}

pub fn stage_with_runner(
    runner: &Runner,
    worktree: &str,
    paths: &[String],
) -> Result<GitStatus, GitError> {
    match runner {
        Runner::Local => {
            let worktree = Path::new(worktree);
            stage(worktree, paths)?;
            super::status::status(worktree)
        }
        _ => change_remote_index(runner, worktree, paths, true),
    }
}

pub fn unstage_with_runner(
    runner: &Runner,
    worktree: &str,
    paths: &[String],
) -> Result<GitStatus, GitError> {
    match runner {
        Runner::Local => {
            let worktree = Path::new(worktree);
            unstage(worktree, paths)?;
            super::status::status(worktree)
        }
        _ => change_remote_index(runner, worktree, paths, false),
    }
}

fn change_remote_index(
    runner: &Runner,
    worktree: &str,
    paths: &[String],
    stage: bool,
) -> Result<GitStatus, GitError> {
    if !matches!(runner, Runner::HostWorktree { .. }) {
        return Err(super::remote_refusal());
    }
    for path in paths {
        validate_remote_file(path)?;
    }
    // A stale selection may now be absent, in the other group, or a directory with new children.
    let status = super::status::status_with_runner(runner, Path::new(worktree))?;
    let mut args = if stage {
        vec!["--literal-pathspecs", "add", "--"]
    } else {
        vec!["--literal-pathspecs", "restore", "--staged", "--"]
    };
    let boundary = args.len();
    for path in paths {
        let Some(file) = status.files.iter().find(|file| file.path == *path) else {
            continue;
        };
        let changed_side = if stage {
            file.worktree != '.'
        } else {
            !matches!(file.index, '.' | '?')
        };
        if changed_side {
            args.push(path);
        }
    }
    if args.len() == boundary {
        return Ok(status);
    }
    runner.run_remote_index_write(worktree, &args)?;
    super::status::refresh_after_write(runner, Path::new(worktree))
}

/// The path's entry in `git status --porcelain=v2 -z --untracked-files=no -- <path>` has XY `.A`: an intent-to-add entry.
fn is_intent_to_add(worktree: &Path, path: &str) -> Result<bool, GitError> {
    let output = run_git(
        worktree,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=no",
            "--",
            path,
        ],
    )?;
    Ok(super::status::parse_porcelain_v2(&output)
        .files
        .iter()
        .any(|file| file.path == path && (file.index, file.worktree) == ('.', 'A')))
}

/// The index has a gitlink (mode 160000: a submodule) at the path or under it.
fn has_submodule(worktree: &Path, path: &str) -> Result<bool, GitError> {
    let output = run_git(worktree, &["ls-files", "--stage", "-z", "--", path])?;
    Ok(output.split('\0').any(|entry| entry.starts_with("160000 ")))
}

/// A discard error whose text names the path: `<path>: <reason>`.
fn discard_error(path: &str, reason: impl std::fmt::Display) -> GitError {
    GitError::Failed {
        args: format!("discard {path}"),
        stderr: format!("{path}: {reason}"),
    }
}

/// S-CG-1: drops only what is not staged. A path in the index gets its staged version back (`git restore --worktree`,
/// never from HEAD), so a file in the index is never deleted. An intent-to-add path (`git add -N`) leaves the index.
/// Whatever the worktree held at the path goes to the Recycle Bin first (a link is only unlinked). An untracked path
/// goes to the Recycle Bin, as before. A submodule is never changed: the call refuses before any change.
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
    // A submodule's checkout is a whole repository: Discard would send it to the Recycle Bin and leave an empty folder.
    for path in paths {
        if has_submodule(worktree, path)? {
            return Err(discard_error(
                path,
                "Discard does not change a submodule. Open the submodule to discard its changes.",
            ));
        }
    }
    for (path, resolved) in paths.iter().zip(resolved) {
        let failed = |error: std::io::Error| discard_error(path, error);
        check_folder(worktree, &resolved, &failed)?;
        if !is_tracked(worktree, path)? {
            let meta = std::fs::symlink_metadata(&resolved).map_err(&failed)?;
            move_away(&resolved, &meta, trash).map_err(failed)?;
            continue;
        }
        let intent_to_add = is_intent_to_add(worktree, path)?;
        // What the worktree holds goes first, so a trash failure stops before Git changes the file or the index. A
        // missing path (` D`) has nothing to move.
        let trashed = match std::fs::symlink_metadata(&resolved) {
            Ok(meta) => move_away(&resolved, &meta, trash).map_err(&failed)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(failed(error)),
        };
        let result = if intent_to_add {
            // The only change to the index: an intent-to-add entry has no staged version to keep.
            run_git(worktree, &["rm", "--cached", "--quiet", "--", path])
        } else {
            // No `--source`: from the index, never HEAD.
            run_git(worktree, &["restore", "--worktree", "--", path])
        };
        result.map_err(|error| match error {
            GitError::Failed { args, stderr } if trashed => GitError::Failed {
                args,
                stderr: format!("{stderr}\n{path}: the worktree copy is in the Recycle Bin"),
            },
            error => error,
        })?;
    }
    Ok(())
}

/// Checks the folder, not the target: an outside link itself may be removed, but nothing below it may be reached. The
/// nearest folder above the path that exists (a deleted file's folder may be gone too), canonical, is inside the
/// canonical worktree and is a folder: Git would delete a file that stands where the path's folder was, to make room.
fn check_folder(
    worktree: &Path,
    resolved: &Path,
    failed: &dyn Fn(std::io::Error) -> GitError,
) -> Result<(), GitError> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let exists = |folder: &&Path| {
        !matches!(std::fs::symlink_metadata(folder),
            Err(error) if matches!(error.kind(), NotFound | NotADirectory))
    };
    let folder = resolved
        .ancestors()
        .skip(1)
        .find(exists)
        .ok_or(GitError::PathOutsideWorktree)?;
    let folder = std::fs::canonicalize(folder).map_err(failed)?;
    if !folder.starts_with(std::fs::canonicalize(worktree).map_err(failed)?) {
        return Err(GitError::PathOutsideWorktree);
    }
    if !folder.is_dir() {
        return Err(failed(std::io::Error::other(
            "a file stands where its folder was; nothing was changed",
        )));
    }
    Ok(())
}

/// Moves what the worktree holds at the path away. A link is removed itself (its target is untouched, nothing is lost);
/// a real file or folder goes to the trash. True when the trash took it.
fn move_away(
    resolved: &Path,
    meta: &std::fs::Metadata,
    trash: &dyn Fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<bool> {
    if !meta.file_type().is_symlink() {
        return trash(resolved).map(|()| true);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if meta.file_type().is_symlink_dir() {
            return std::fs::remove_dir(resolved).map(|()| false);
        }
    }
    std::fs::remove_file(resolved).map(|()| false)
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
    write_commit(&Runner::Local, worktree, message)
}

pub fn commit_with_runner(
    runner: &Runner,
    worktree: &Path,
    message: &str,
) -> Result<GitStatus, GitError> {
    write_commit(runner, worktree, message)?;
    super::status::refresh_after_write(runner, worktree)
}

fn write_commit(runner: &Runner, worktree: &Path, message: &str) -> Result<(), GitError> {
    if message.trim().is_empty() {
        return Err(GitError::CommitMessageEmpty);
    }
    runner
        .run_git_stdin(worktree, &["commit", "-F", "-"], message)
        .map(|_| ())
}

pub(super) const REVIEWED_COMMIT_ARGS: &[&str] = &[
    "-c",
    "core.abbrev=no",
    "-c",
    "color.ui=never",
    "commit",
    "-F",
    "-",
];

pub fn review_commit_with_runner(
    runner: &Runner,
    worktree: &Path,
) -> Result<CommitReview, GitError> {
    let head = runner.run_git_allow_codes(
        worktree,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
        &[0, 1],
    )?;
    let branch_ref = runner.run_git_allow_codes(
        worktree,
        &["symbolic-ref", "--quiet", "--no-recurse", "HEAD"],
        &[0, 1],
    )?;
    let tree = runner.run_git(worktree, &["write-tree"])?;
    let nonempty = |text: String| (!text.is_empty()).then_some(text);
    Ok(CommitReview {
        head: nonempty(head.trim_end_matches(['\r', '\n']).into()),
        branch_ref: nonempty(branch_ref.trim_end_matches(['\r', '\n']).into()),
        tree: tree.trim().into(),
    })
}

fn object_id(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn commit_summary_id(output: &str) -> Option<&str> {
    let (_, details) = output.lines().next()?.strip_prefix('[')?.split_once(' ')?;
    let (header, _) = details.split_once("] ")?;
    let commit = header.split_whitespace().next_back()?;
    object_id(commit).then_some(commit)
}

fn commit_tree_and_parents(
    runner: &Runner,
    worktree: &Path,
    commit: &str,
) -> Result<(String, String), GitError> {
    let metadata = runner.run_git(
        worktree,
        &[
            "--no-replace-objects",
            "show",
            "--no-patch",
            "--no-notes",
            "--no-show-signature",
            "--format=%T%x00%P",
            commit,
            "--",
        ],
    )?;
    let (tree, parents) = metadata
        .trim_end_matches(['\r', '\n'])
        .split_once('\0')
        .ok_or_else(|| {
            GitError::Invalid("Git did not return the commit tree and parents".into())
        })?;
    Ok((tree.into(), parents.into()))
}

pub fn commit_reviewed_with_runner(
    runner: &Runner,
    worktree: &Path,
    message: &str,
    review: &CommitReview,
) -> Result<CommitResult, GitError> {
    if message.trim().is_empty() {
        return Err(GitError::CommitMessageEmpty);
    }
    if review_commit_with_runner(runner, worktree)? != *review {
        return Err(GitError::CommitReviewChanged);
    }

    let output = runner.run_git_stdin(worktree, REVIEWED_COMMIT_ARGS, message)?;
    // A hook or another process can move HEAD before we read it again.
    let commit = commit_summary_id(&output).ok_or_else(|| {
        GitError::ChangesRefreshFailed(Box::new(GitError::Invalid(
            "Git did not report the new commit ID".into(),
        )))
    })?;
    let comparison = (|| {
        let (tree, parents) = commit_tree_and_parents(runner, worktree, commit)?;
        let differing_paths = if tree == review.tree {
            Vec::new()
        } else {
            runner
                .run_git(
                    worktree,
                    &[
                        "--no-replace-objects",
                        "diff-tree",
                        "-r",
                        "--no-renames",
                        "--name-only",
                        "--no-commit-id",
                        "-z",
                        &review.tree,
                        &tree,
                        "--",
                    ],
                )?
                .split_terminator('\0')
                .map(str::to_owned)
                .collect()
        };
        Ok::<_, GitError>(CommitResult {
            commit: commit.into(),
            matches_review: tree == review.tree && parents == review.head.as_deref().unwrap_or(""),
            differing_paths,
        })
    })();
    comparison.map_err(|error| {
        GitError::ChangesRefreshFailed(Box::new(GitError::Invalid(format!(
            "Could not compare commit {commit} with its review: {error}"
        ))))
    })
}

pub fn undo_reviewed_commit_with_runner(
    runner: &Runner,
    worktree: &Path,
    commit: &str,
    review: &CommitReview,
) -> Result<(), GitError> {
    undo_reviewed_commit(runner, worktree, commit, review, || {})
}

fn undo_reviewed_commit(
    runner: &Runner,
    worktree: &Path,
    commit: &str,
    review: &CommitReview,
    before_update: impl FnOnce(),
) -> Result<(), GitError> {
    let branch = review
        .branch_ref
        .as_deref()
        .ok_or(GitError::CommitUndoDetached)?;
    let parent = review
        .head
        .as_deref()
        .ok_or(GitError::CommitUndoUnavailable)?;
    if !branch.starts_with("refs/heads/") || !object_id(parent) || !object_id(commit) {
        return Err(GitError::CommitUndoUnavailable);
    }
    let (_, actual_parents) = commit_tree_and_parents(runner, worktree, commit)?;
    if actual_parents != parent {
        return Err(GitError::CommitUndoUnavailable);
    }
    let still_at_commit = || {
        let output = runner.run_git(
            worktree,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)%00%(objectname)%00%(symref)",
                branch,
            ],
        )?;
        Ok::<_, GitError>(
            output
                .trim_end_matches(['\r', '\n'])
                .split('\0')
                .eq([branch, commit, ""]),
        )
    };
    if !still_at_commit()? {
        return Err(GitError::CommitUndoBranchMoved);
    }

    before_update();
    match runner.undo_commit_ref(worktree, branch, parent, commit) {
        Err(GitError::Failed { .. }) if still_at_commit().is_ok_and(|current| !current) => {
            Err(GitError::CommitUndoBranchMoved)
        }
        result => result,
    }
}

pub fn commit_command_text(message: &str) -> String {
    format!("git commit -m '{}'", message.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;
    use std::sync::Mutex;

    #[test]
    fn m33_commit_rejects_changed_index() {
        let repo = TestRepo::new();
        let path = &repo.path;
        std::fs::write(path.join("a.txt"), "reviewed").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let review = super::super::status::status(path).unwrap().review.unwrap();
        let original_head = run_git(path, &["rev-parse", "HEAD"]).unwrap();

        std::fs::write(path.join("b.txt"), "added after review").unwrap();
        run_git(path, &["add", "--", "b.txt"]).unwrap();
        assert!(matches!(
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review),
            Err(GitError::CommitReviewChanged)
        ));
        assert_eq!(
            run_git(path, &["rev-parse", "HEAD"]).unwrap(),
            original_head
        );

        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        run_git(
            path,
            &["commit", "--allow-empty", "--only", "-m", "advance HEAD"],
        )
        .unwrap();
        let advanced_head = run_git(path, &["rev-parse", "HEAD"]).unwrap();
        assert_ne!(advanced_head, original_head);
        assert_eq!(run_git(path, &["write-tree"]).unwrap().trim(), review.tree);
        assert!(matches!(
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review),
            Err(GitError::CommitReviewChanged)
        ));
        assert_eq!(
            run_git(path, &["rev-parse", "HEAD"]).unwrap(),
            advanced_head
        );

        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        run_git(path, &["switch", "-c", "same-tip"]).unwrap();
        assert!(matches!(
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review),
            Err(GitError::CommitReviewChanged)
        ));
        assert_eq!(
            run_git(path, &["rev-parse", "HEAD"]).unwrap(),
            advanced_head
        );
    }

    #[test]
    fn m33_commit_postcheck_detects_hook_change() {
        let repo = TestRepo::new();
        let path = &repo.path;
        std::fs::write(path.join("a.txt"), "reviewed").unwrap();
        std::fs::write(path.join("b.txt"), "staged by hook").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        install_hook(&repo, "pre-commit", "git add -- b.txt\ntouch hook-ran\n");

        let result =
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review).unwrap();
        assert!(path.join("hook-ran").is_file());
        assert_eq!(
            result.commit,
            run_git(path, &["rev-parse", "HEAD"]).unwrap().trim()
        );
        assert!(!result.matches_review);
        assert_eq!(result.differing_paths, ["b.txt"]);

        let head = run_git(path, &["rev-parse", "HEAD"]).unwrap();
        std::fs::write(path.join("a.txt"), "another review").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        install_hook(&repo, "pre-commit", "echo 'hook refused' >&2\nexit 1\n");
        let error =
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review).unwrap_err();
        assert!(error.to_string().contains("hook refused"));
        assert_eq!(run_git(path, &["rev-parse", "HEAD"]).unwrap(), head);
    }

    #[test]
    fn m33_commit_returns_created_id_when_a_post_commit_hook_moves_head() {
        let repo = TestRepo::new();
        let path = &repo.path;
        std::fs::write(path.join("a.txt"), "reviewed").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        install_hook(
            &repo,
            "post-commit",
            "git update-ref refs/heads/main HEAD^ HEAD\n",
        );

        let result =
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review).unwrap();
        let head = run_git(path, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(Some(head.trim()), review.head.as_deref());
        assert_ne!(result.commit, head.trim());
        assert_eq!(
            run_git(path, &["log", "-1", "--format=%s", &result.commit])
                .unwrap()
                .trim(),
            "reviewed"
        );
        assert!(result.matches_review);
    }

    fn install_hook(repo: &TestRepo, name: &str, script: &str) {
        run_git(&repo.path, &["config", "core.hooksPath", ".git/hooks"]).unwrap();
        let path = repo.path.join(".git").join("hooks").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn reviewed_commit_on_a(repo: &TestRepo) -> (CommitReview, CommitResult) {
        let path = &repo.path;
        run_git(path, &["switch", "-c", "A"]).unwrap();
        std::fs::write(path.join("a.txt"), "reviewed").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        let result =
            commit_reviewed_with_runner(&Runner::Local, path, "reviewed", &review).unwrap();
        assert!(result.matches_review);
        (review, result)
    }

    #[test]
    fn m33_undo_refuses_competing_update() {
        let repo = TestRepo::new();
        let path = &repo.path;
        let (review, result) = reviewed_commit_on_a(&repo);
        run_git(path, &["switch", "-c", "B"]).unwrap();
        run_git(path, &["commit", "--allow-empty", "-m", "competing"]).unwrap();
        let competing = run_git(path, &["rev-parse", "B"]).unwrap();
        std::fs::write(path.join("other.txt"), "staged and kept").unwrap();
        run_git(path, &["add", "--", "other.txt"]).unwrap();
        std::fs::write(path.join("other.txt"), "working copy").unwrap();
        let index = run_git(path, &["ls-files", "--stage"]).unwrap();
        let error = undo_reviewed_commit(&Runner::Local, path, &result.commit, &review, || {
            run_git(
                path,
                &[
                    "update-ref",
                    "refs/heads/A",
                    competing.trim(),
                    &result.commit,
                ],
            )
            .unwrap();
        })
        .unwrap_err();
        assert!(matches!(error, GitError::CommitUndoBranchMoved));
        for branch in ["A", "B", "HEAD"] {
            assert_eq!(run_git(path, &["rev-parse", branch]).unwrap(), competing);
        }
        assert_eq!(repo.current_branch(), "B");
        assert_eq!(run_git(path, &["ls-files", "--stage"]).unwrap(), index);
        assert_eq!(read(&repo, "other.txt"), "working copy");
    }

    #[test]
    fn m33_undo_targets_reviewed_branch_after_switch() {
        let repo = TestRepo::new();
        let path = &repo.path;
        let (review, result) = reviewed_commit_on_a(&repo);
        run_git(path, &["switch", "-c", "B"]).unwrap();
        let index = run_git(path, &["ls-files", "--stage"]).unwrap();
        undo_reviewed_commit_with_runner(&Runner::Local, path, &result.commit, &review).unwrap();
        assert_eq!(
            run_git(path, &["rev-parse", "A"]).unwrap().trim(),
            review.head.as_deref().unwrap()
        );
        assert_eq!(repo.current_branch(), "B");
        assert_eq!(
            run_git(path, &["rev-parse", "B"]).unwrap().trim(),
            result.commit
        );
        assert_eq!(run_git(path, &["ls-files", "--stage"]).unwrap(), index);
        assert_eq!(read(&repo, "a.txt"), "reviewed");

        run_git(path, &["commit", "--allow-empty", "-m", "advance A"]).unwrap();
        let advanced = run_git(path, &["rev-parse", "B"]).unwrap();
        run_git(path, &["update-ref", "refs/heads/A", advanced.trim()]).unwrap();
        assert!(matches!(
            undo_reviewed_commit_with_runner(&Runner::Local, path, &result.commit, &review),
            Err(GitError::CommitUndoBranchMoved)
        ));
        for branch in ["A", "B"] {
            assert_eq!(run_git(path, &["rev-parse", branch]).unwrap(), advanced);
        }

        run_git(path, &["switch", "--detach"]).unwrap();
        std::fs::write(path.join("a.txt"), "detached review").unwrap();
        run_git(path, &["add", "--", "a.txt"]).unwrap();
        let detached = review_commit_with_runner(&Runner::Local, path).unwrap();
        assert_eq!(detached.branch_ref, None);
        let result =
            commit_reviewed_with_runner(&Runner::Local, path, "detached", &detached).unwrap();
        run_git(path, &["switch", "-c", "attached"]).unwrap();
        assert!(matches!(
            undo_reviewed_commit_with_runner(&Runner::Local, path, &result.commit, &detached),
            Err(GitError::CommitUndoDetached)
        ));
        assert_eq!(
            run_git(path, &["rev-parse", "HEAD"]).unwrap().trim(),
            result.commit
        );
        for branch in ["A", "B"] {
            assert_eq!(run_git(path, &["rev-parse", branch]).unwrap(), advanced);
        }
    }

    #[test]
    fn m33_unborn_commit_has_no_undo() {
        let repo = TestRepo::new();
        let path = &repo.path;
        run_git(path, &["symbolic-ref", "HEAD", "refs/heads/unborn"]).unwrap();
        let review = review_commit_with_runner(&Runner::Local, path).unwrap();
        assert_eq!(review.head, None);
        assert_eq!(review.branch_ref.as_deref(), Some("refs/heads/unborn"));
        let result = commit_reviewed_with_runner(&Runner::Local, path, "first", &review).unwrap();
        assert!(result.matches_review);
        assert!(matches!(
            undo_reviewed_commit_with_runner(&Runner::Local, path, &result.commit, &review),
            Err(GitError::CommitUndoUnavailable)
        ));
        assert_eq!(
            run_git(path, &["rev-parse", "HEAD"]).unwrap().trim(),
            result.commit
        );
    }

    /// A trash that records `(path inside the repo, text)` and then removes the path, the way the Recycle Bin moves it
    /// away.
    struct MovingTrash {
        root: PathBuf,
        got: Mutex<Vec<(String, String)>>,
    }

    impl MovingTrash {
        fn new(r: &TestRepo) -> MovingTrash {
            MovingTrash {
                root: r.path.clone(),
                got: Mutex::new(Vec::new()),
            }
        }

        fn take(&self, path: &Path) -> std::io::Result<()> {
            let name = path
                .strip_prefix(&self.root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                self.got.lock().unwrap().push((name, String::new()));
                return std::fs::remove_dir_all(path);
            }
            let text = std::fs::read_to_string(path)?.replace("\r\n", "\n");
            self.got.lock().unwrap().push((name, text));
            std::fs::remove_file(path)
        }

        fn got(&self) -> Vec<(String, String)> {
            self.got.lock().unwrap().clone()
        }
    }

    fn got(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(path, text)| (path.to_string(), text.to_string()))
            .collect()
    }

    fn read(r: &TestRepo, path: &str) -> String {
        let file = r.path.join(path);
        assert!(file.exists(), "{path} is gone from disk");
        std::fs::read_to_string(file).unwrap().replace("\r\n", "\n")
    }

    fn status_of(r: &TestRepo, path: &str) -> Option<(char, char)> {
        crate::git::status::status(&r.path)
            .unwrap()
            .files
            .into_iter()
            .find(|file| file.path == path)
            .map(|file| (file.index, file.worktree))
    }

    // S-CG-1: a file staged as new and then edited (AM) keeps its staged version; the edit goes to the Recycle Bin.
    #[test]
    fn discard_of_a_staged_new_file_keeps_the_staged_version() {
        let r = TestRepo::new();
        std::fs::write(r.path.join("new.ts"), "v1").unwrap();
        run_git(&r.path, &["add", "--", "new.ts"]).unwrap();
        std::fs::write(r.path.join("new.ts"), "v2").unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["new.ts".into()], &|path| trash.take(path)).unwrap();
        assert_eq!(read(&r, "new.ts"), "v1");
        assert_eq!(trash.got(), got(&[("new.ts", "v2")]));
        assert_eq!(status_of(&r, "new.ts"), Some(('A', '.')));
    }

    // S-CG-1: a partly staged file (MM) keeps its staged part: it gets the index's version back, not HEAD's.
    #[test]
    fn discard_of_a_partly_staged_file_keeps_the_staged_part() {
        let r = TestRepo::new();
        r.commit_file("a.txt", "head\n");
        std::fs::write(r.path.join("a.txt"), "index\n").unwrap();
        run_git(&r.path, &["add", "--", "a.txt"]).unwrap();
        std::fs::write(r.path.join("a.txt"), "worktree\n").unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["a.txt".into()], &|path| trash.take(path)).unwrap();
        assert_eq!(read(&r, "a.txt"), "index\n");
        assert_eq!(diff_file(&r.path, "a.txt", false).unwrap(), "");
        assert!(diff_file(&r.path, "a.txt", true)
            .unwrap()
            .contains("+index"));
        assert_eq!(trash.got(), got(&[("a.txt", "worktree\n")]));
    }

    // S-CG-1: a modified file (M) gets its committed version back, and its edit goes to the Recycle Bin first.
    #[test]
    fn discard_of_a_modified_file_sends_the_edit_to_the_recycle_bin() {
        let r = TestRepo::new();
        r.commit_file("a.txt", "head\n");
        std::fs::write(r.path.join("a.txt"), "edit\n").unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["a.txt".into()], &|path| trash.take(path)).unwrap();
        assert_eq!(read(&r, "a.txt"), "head\n");
        assert_eq!(trash.got(), got(&[("a.txt", "edit\n")]));
    }

    // S-CG-1: a deleted file ( D) comes back; with nothing at the path, the Recycle Bin is not called.
    #[test]
    fn discard_of_a_deleted_file_brings_it_back() {
        let r = TestRepo::new();
        r.commit_file("a.txt", "head\n");
        std::fs::remove_file(r.path.join("a.txt")).unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["a.txt".into()], &|path| trash.take(path)).unwrap();
        assert_eq!(read(&r, "a.txt"), "head\n");
        assert_eq!(trash.got(), got(&[]));
    }

    // S-CG-1: a deleted file whose folder is gone too comes back: the folder check looks at the nearest folder that
    // exists.
    #[test]
    fn discard_of_a_file_in_a_deleted_folder_brings_it_back() {
        let r = TestRepo::new();
        r.commit_file("gone/sub/a.txt", "head\n");
        std::fs::remove_dir_all(r.path.join("gone")).unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["gone/sub/a.txt".into()], &|path| {
            trash.take(path)
        })
        .unwrap();
        assert_eq!(read(&r, "gone/sub/a.txt"), "head\n");
        assert_eq!(trash.got(), got(&[]));
    }

    // S-CG-1: Git would delete a file that stands where a deleted file's folder was, to make room for the folder. Discard
    // refuses instead and changes nothing; that file can be discarded first, to the Recycle Bin.
    #[test]
    fn discard_refuses_when_a_file_stands_where_the_folder_was() {
        let r = TestRepo::new();
        r.commit_file("a/b.txt", "head\n");
        std::fs::remove_dir_all(r.path.join("a")).unwrap();
        std::fs::write(r.path.join("a"), "precious\n").unwrap();
        let trash = MovingTrash::new(&r);
        let error = discard_with(&r.path, &["a/b.txt".into()], &|path| trash.take(path))
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("a/b.txt: "), "{error}");
        assert_eq!(read(&r, "a"), "precious\n");
        assert_eq!(trash.got(), got(&[]));
    }

    // S-CG-1: an intent-to-add file (`git add -N`) goes to the Recycle Bin and its entry leaves the index.
    #[test]
    fn discard_of_an_intent_to_add_file_recycles_it_and_drops_the_entry() {
        let r = TestRepo::new();
        std::fs::write(r.path.join("n.ts"), "draft\n").unwrap();
        run_git(&r.path, &["add", "-N", "--", "n.ts"]).unwrap();
        let trash = MovingTrash::new(&r);
        discard_with(&r.path, &["n.ts".into()], &|path| trash.take(path)).unwrap();
        assert!(!r.path.join("n.ts").exists());
        assert_eq!(trash.got(), got(&[("n.ts", "draft\n")]));
        assert_eq!(run_git(&r.path, &["ls-files", "--", "n.ts"]).unwrap(), "");
    }

    // S-CG-1: when the Recycle Bin refuses a tracked file's edit, nothing changes, and the error names the path.
    #[test]
    fn a_trash_failure_on_a_tracked_file_changes_nothing() {
        let r = TestRepo::new();
        r.commit_file("a.txt", "head\n");
        std::fs::write(r.path.join("a.txt"), "index\n").unwrap();
        run_git(&r.path, &["add", "--", "a.txt"]).unwrap();
        std::fs::write(r.path.join("a.txt"), "edit\n").unwrap();
        let staged = run_git(&r.path, &["diff", "--cached"]).unwrap();
        let trash = |_: &Path| Err(std::io::Error::other("the Recycle Bin refused"));
        let error = discard_with(&r.path, &["a.txt".into()], &trash)
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("a.txt: "), "{error}");
        assert!(error.contains("the Recycle Bin refused"), "{error}");
        assert_eq!(read(&r, "a.txt"), "edit\n");
        assert_eq!(run_git(&r.path, &["diff", "--cached"]).unwrap(), staged);
    }

    // S-CG-1: when Git fails after the edit went to the Recycle Bin, the error says where the edit is.
    #[test]
    fn a_restore_failure_after_the_trash_says_the_copy_is_in_the_recycle_bin() {
        let r = TestRepo::new();
        r.commit_file("a.txt", "head\n");
        std::fs::write(r.path.join("a.txt"), "edit\n").unwrap();
        // Another Git holds the index: `git restore` cannot run.
        let lock = r.path.join(".git").join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let trash = MovingTrash::new(&r);
        let error = discard_with(&r.path, &["a.txt".into()], &|path| trash.take(path))
            .unwrap_err()
            .to_string();
        std::fs::remove_file(lock).unwrap();
        assert!(error.contains("index.lock"), "{error}");
        assert!(
            error.ends_with("a.txt: the worktree copy is in the Recycle Bin"),
            "{error}"
        );
        assert_eq!(trash.got(), got(&[("a.txt", "edit\n")]));
    }

    // S-CG-1: Discard does not change a submodule (a gitlink entry): it refuses, and the submodule's checkout and its edit
    // stay where they are.
    #[test]
    fn discard_refuses_a_submodule_and_changes_nothing() {
        let r = TestRepo::new();
        let lib = r.dir.path().join("lib");
        std::fs::create_dir(&lib).unwrap();
        for args in [
            &["init", "-b", "main"][..],
            &["config", "user.name", "Test User"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
        ] {
            run_git(&lib, args).unwrap();
        }
        std::fs::write(lib.join("a.txt"), "lib\n").unwrap();
        run_git(&lib, &["add", "--", "a.txt"]).unwrap();
        run_git(&lib, &["commit", "-m", "lib"]).unwrap();
        // A local folder as the submodule's URL, so no network.
        run_git(
            &r.path,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "--quiet",
                "../lib",
                "sub",
            ],
        )
        .unwrap();
        run_git(&r.path, &["commit", "-m", "add the submodule"]).unwrap();
        std::fs::write(r.path.join("sub").join("a.txt"), "edit\n").unwrap();
        let trash = MovingTrash::new(&r);
        let result = discard_with(&r.path, &["sub".into()], &|path| trash.take(path));
        assert_eq!(
            trash.got(),
            got(&[]),
            "the submodule's checkout went to the trash"
        );
        assert_eq!(read(&r, "sub/a.txt"), "edit\n");
        assert_eq!(
            result.unwrap_err().to_string(),
            "sub: Discard does not change a submodule. Open the submodule to discard its changes."
        );
    }

    // S-CG-1: an untracked file or folder goes to the Recycle Bin (undoable), never a permanent delete; a tracked file's
    // edit goes there too before the file gets its index version back.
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
            [
                r.path.join("a.txt"),
                r.path.join("junk.txt"),
                r.path.join("dir")
            ]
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
