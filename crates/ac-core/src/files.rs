//! What the Files tab reads of a session's folder (S-DT-4..7, S-SE-8): entries with Git ignore flags,
//! one file for the viewer, and the matches of the filter box. `root` is the session's folder (its worktree, or the
//! project's folder for a folder session); nothing outside it is ever listed or read.

use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::git::diff::ensure_inside;
use crate::git::{run_git_allow_codes, run_git_stdin_allow_codes};
use crate::model::{FileBody, FileEntry, FileKind, FileMatches, FileRead};
use crate::{CoreError, Result};

/// A file bigger than this is not read: the viewer says so instead (1 MB).
pub const MAX_FILE_BYTES: u64 = 1_048_576;
/// The most paths the filter box gets back.
pub const MAX_MATCHES: usize = 300;
/// How many files the filter looks at in a folder that is not a repository (there `git ls-files` has nothing to say).
const MAX_WALK: usize = 50_000;
/// How much of a file is looked at for NUL bytes, as git does it.
const BINARY_SNIFF: usize = 8192;

fn outside() -> CoreError {
    CoreError::Invalid("Path must stay inside the worktree".into())
}

/// `rel` (relative to `root`, `/` or `\`, "" for `root` itself) as a real path that is inside `root`. A `..` or an absolute
/// path is refused by name; a symlink or junction that leads out of `root` is refused once its target is known.
fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let joined = if rel.is_empty() {
        root.to_path_buf()
    } else {
        ensure_inside(root, rel).map_err(|_| outside())?
    };
    let real = fs::canonicalize(&joined).map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            CoreError::NotFound(rel.to_string())
        } else {
            e.into()
        }
    })?;
    if real.starts_with(fs::canonicalize(root)?) {
        Ok(real)
    } else {
        Err(outside())
    }
}

/// The key git is asked about: a folder with a trailing slash, so that a pattern such as `target/` matches it.
fn ignore_key(entry: &FileEntry) -> String {
    match entry.kind {
        FileKind::Dir => format!("{}/", entry.path),
        FileKind::File => entry.path.clone(),
    }
}

/// Which of `keys` git ignores (`.gitignore`, `.git/info/exclude`, the global file). A tracked file is never ignored. When git
/// cannot say (a folder that is not a repository, a path inside a submodule, git missing) nothing is marked ignored.
fn ignored(root: &Path, keys: &[String]) -> HashSet<String> {
    // Asked with the index, check-ignore scans every index entry for each name (1.5 s for 5k names in a 25k-file worktree,
    // docs/reviews/PERF.md); against the patterns alone it is cheap. So the patterns pick the candidates and only those
    // are asked again with the index, where a tracked file drops out. ponytail: a folder of thousands of matching names
    // (an expanded node_modules/) still pays names x index; read `git ls-files -- <dir>` once if that shows up.
    let candidates = check_ignore(root, keys, &["--no-index"]);
    check_ignore(root, &candidates, &[]).into_iter().collect()
}

fn check_ignore(root: &Path, keys: &[String], extra: &[&str]) -> Vec<String> {
    if keys.is_empty() {
        return Vec::new();
    }
    let input: String = keys.iter().flat_map(|key| [key.as_str(), "\0"]).collect();
    // check-ignore reads file names, but rejects the runner's implicit `literal` pathspec magic.
    let args = [
        &["--no-literal-pathspecs", "check-ignore", "-z", "--stdin"],
        extra,
    ]
    .concat();
    match run_git_stdin_allow_codes(root, &args, &input, &[0, 1]) {
        Ok(out) => out
            .split('\0')
            .filter(|key| !key.is_empty())
            .map(str::to_string)
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// What is directly inside the folder `dir` of `root` ("" is `root`): folders first, then files, each in name order ignoring
/// case. `.git` is left out; ignored entries are flagged for the UI's appearance setting. A symlink counts as a file.
pub fn list_dir(root: &Path, dir: &str) -> Result<Vec<FileEntry>> {
    let dir = dir.strip_suffix('/').unwrap_or(dir);
    let at = resolve(root, dir)?;
    if !at.is_dir() {
        return Err(CoreError::Invalid(format!("{dir} is not a folder")));
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(&at)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let kind = if item.file_type()?.is_dir() {
            FileKind::Dir
        } else {
            FileKind::File
        };
        let path = if dir.is_empty() {
            name.clone()
        } else {
            format!("{dir}/{name}")
        };
        entries.push(FileEntry {
            name,
            path,
            kind,
            ignored: false,
        });
    }
    let hidden = ignored(root, &entries.iter().map(ignore_key).collect::<Vec<_>>());
    for entry in &mut entries {
        entry.ignored = hidden.contains(&ignore_key(entry));
    }
    entries.sort_by(|a, b| {
        (a.kind == FileKind::File)
            .cmp(&(b.kind == FileKind::File))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

/// One file for the viewer. A file over `MAX_FILE_BYTES` is not read (its size is still told); one with a NUL byte near
/// its start is binary; any other is text (invalid UTF-8 shows as U+FFFD, a byte order mark is dropped).
pub fn read_file(root: &Path, path: &str) -> Result<FileRead> {
    let at = resolve(root, path)?;
    let meta = fs::metadata(&at)?;
    if !meta.is_file() {
        return Err(CoreError::Invalid(format!("{path} is not a file")));
    }
    read_open_file(fs::File::open(at)?, path)
}

pub(crate) fn read_open_file(file: fs::File, path: &str) -> Result<FileRead> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(CoreError::Invalid(format!("{path} is not a file")));
    }
    let too_large = |size| FileRead {
        path: path.to_string(),
        size,
        body: FileBody::TooLarge,
    };
    if meta.len() > MAX_FILE_BYTES {
        return Ok(too_large(meta.len()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    let size = bytes.len() as u64;
    if size > MAX_FILE_BYTES {
        return Ok(too_large(size));
    }
    let body = if bytes.iter().take(BINARY_SNIFF).any(|&byte| byte == 0) {
        FileBody::Binary
    } else {
        let text = String::from_utf8_lossy(&bytes);
        FileBody::Text {
            text: text.strip_prefix('\u{feff}').unwrap_or(&text).to_string(),
        }
    };
    Ok(FileRead {
        path: path.to_string(),
        size,
        body,
    })
}

/// Every file git would list for `root`: tracked, and untracked but not ignored. Without a repository, a walk of the folder.
fn all_files(root: &Path) -> Vec<String> {
    let listed = run_git_allow_codes(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
        &[0],
    );
    match listed {
        Ok(out) => out
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect(),
        Err(_) => walk(root),
    }
}

fn walk(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![String::new()];
    while let Some(dir) = pending.pop() {
        let Ok(read) = fs::read_dir(root.join(&dir)) else {
            continue;
        };
        for item in read.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            let rel = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            match item.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(rel),
                Ok(_) => found.push(rel),
                Err(_) => {}
            }
            if found.len() >= MAX_WALK {
                return found;
            }
        }
    }
    found
}

/// The files whose path contains `query` (ignoring case), at most `MAX_MATCHES`, in path order. A file git lists but that is
/// no longer on disk (deleted, not yet committed as deleted) is left out. An empty query matches nothing.
pub fn find_files(root: &Path, query: &str) -> Result<FileMatches> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(FileMatches {
            paths: Vec::new(),
            truncated: false,
        });
    }
    let mut paths: Vec<String> = all_files(root)
        .into_iter()
        .filter(|path| path.to_lowercase().contains(&needle) && root.join(path).is_file())
        .collect();
    paths.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    paths.dedup();
    let truncated = paths.len() > MAX_MATCHES;
    paths.truncate(MAX_MATCHES);
    Ok(FileMatches { paths, truncated })
}
