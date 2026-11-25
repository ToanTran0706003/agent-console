//! What the Files tab reads of a session's folder (S-DT-4..7, S-DT-9, S-SE-8): entries with Git ignore flags,
//! one file for the viewer, and the matches of the filter box. `root` is the session's folder (its worktree, or the
//! project's folder for a folder session); nothing outside it is ever listed or read.

use crate::error::ErrorCode;

use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::agents::b64::b64_encode;
use crate::git::diff::ensure_inside;
use crate::git::{run_git_allow_codes, run_git_stdin_allow_codes};
use crate::model::{FileBody, FileEntry, FileKind, FileMatches, FileRead};
use crate::{CoreError, Result};

/// A file bigger than this is not read: the viewer says so instead (1 MB).
pub const MAX_FILE_BYTES: u64 = 1_048_576;
/// A picture bigger than this is not read: the viewer says so instead (20 MB).
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
/// The most paths the filter box gets back.
pub const MAX_MATCHES: usize = 300;
/// How many files the filter looks at in a folder that is not a repository (there `git ls-files` has nothing to say).
const MAX_WALK: usize = 50_000;
/// How much of a file is looked at for NUL bytes, as git does it.
const BINARY_SNIFF: usize = 8192;

fn outside() -> CoreError {
    CoreError::coded(
        ErrorCode::PathOutsideWorktree,
        "Path must stay inside the worktree",
    )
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
        return Err(CoreError::coded(
            ErrorCode::PathNotFolder,
            format!("{dir} is not a folder"),
        ));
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

/// What picture `head` (the start of a file) is, by its first bytes and never by the name: png, jpeg, gif and webp have a
/// signature; for the two-letter bmp and for the ico the next field has to make sense as well. An svg is text, so it has to
/// be named `*.svg` too, or a `.html` or `.md` file with an `<svg>` in it would stop being shown as the text it is.
pub(crate) fn image_mime(head: &[u8], path: &str) -> Option<&'static str> {
    let le32 = |at: usize| {
        head.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
    };
    if head.starts_with(b"\x89PNG\r\n\x1a\n") && head.get(12..16) == Some(b"IHDR") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if head.starts_with(b"BM")
        && matches!(le32(14), Some(12 | 40 | 52 | 56 | 64 | 108 | 124))
    {
        Some("image/bmp")
    } else if head.starts_with(&[0, 0, 1, 0]) && is_ico(head, le32(14), le32(18)) {
        Some("image/x-icon")
    } else if path.to_ascii_lowercase().ends_with(".svg") && is_svg(head) {
        Some("image/svg+xml")
    } else {
        None
    }
}

/// An icon directory: at least one entry, whose data (`size` bytes at `offset`) starts after the directory.
fn is_ico(head: &[u8], size: Option<u32>, offset: Option<u32>) -> bool {
    let count = head
        .get(4..6)
        .map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    count > 0
        && head.get(9) == Some(&0)
        && size.is_some_and(|n| n > 0)
        && offset.is_some_and(|at| at as usize >= 6 + 16 * count)
}

/// Markup that opens (after a byte order mark and blanks) with `<` and has an `<svg` element near its start.
fn is_svg(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with('<') && text.contains("<svg")
}

/// One file for the viewer. A picture (`image_mime`) up to `MAX_IMAGE_BYTES` comes back as its own bytes in base64. Any
/// other file over `MAX_FILE_BYTES`, or a picture over its cap, is not read (its size is still told). Of the rest, one with
/// a NUL byte near its start is binary and any other is text (invalid UTF-8 shows as U+FFFD, a byte order mark is dropped).
/// A path that leaves `root` is refused by `resolve` before anything is opened, whatever the file is.
pub fn read_file(root: &Path, path: &str) -> Result<FileRead> {
    let at = resolve(root, path)?;
    let meta = fs::metadata(&at)?;
    if !meta.is_file() {
        return Err(CoreError::coded(
            ErrorCode::PathNotFile,
            format!("{path} is not a file"),
        ));
    }
    read_open_file(fs::File::open(at)?, path)
}

pub(crate) fn read_open_file(mut file: fs::File, path: &str) -> Result<FileRead> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(CoreError::coded(
            ErrorCode::PathNotFile,
            format!("{path} is not a file"),
        ));
    }
    let too_large = |size| FileRead {
        path: path.to_string(),
        size,
        body: FileBody::TooLarge,
    };
    // what the file is comes from its start; only then is it known how much of it may be read
    let mut bytes = Vec::new();
    (&mut file)
        .take(BINARY_SNIFF as u64)
        .read_to_end(&mut bytes)?;
    let mime = image_mime(&bytes, path);
    let cap = if mime.is_some() {
        MAX_IMAGE_BYTES
    } else {
        MAX_FILE_BYTES
    };
    if meta.len() > cap {
        return Ok(too_large(meta.len()));
    }
    file.take(cap + 1 - bytes.len() as u64)
        .read_to_end(&mut bytes)?;
    let size = bytes.len() as u64;
    if size > cap {
        return Ok(too_large(size));
    }
    let body = if let Some(mime) = mime {
        FileBody::Image {
            mime: mime.to_string(),
            data: b64_encode(&bytes),
        }
    } else if bytes.iter().take(BINARY_SNIFF).any(|&byte| byte == 0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    // S-GL-13
    #[test]
    fn outside_path_is_path_outside_worktree() {
        let root = crate::testing::temp_dir();
        let error = resolve(root.path(), "../outside").unwrap_err();
        assert_eq!(error.code(), crate::error::ErrorCode::PathOutsideWorktree);
        assert_eq!(error.to_string(), "Path must stay inside the worktree");
    }
}
