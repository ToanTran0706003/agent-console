//! Local-only files of a worktree (S-SB-7): what Git ignores and deleting the worktree would lose. Cleanup (S-SE-13)
//! uses the same rebuildable folders and the same list of ignored entries, so cleanup and delete agree.
use std::cmp::Reverse;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::{run_git, GitError};
use crate::model::LocalOnlyFiles;

// ponytail: one fixed list for every project; a per-project list (ProjectConfig) when a repo keeps real data in one of these.
/// Folders a build or an install recreates: an ignored entry inside one never keeps a worktree
/// ("node_modules and build output don't count", workspace-cleanup.11).
pub(crate) const REGENERABLE_DIRS: [&str; 15] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".gradle",
    "coverage",
];

/// The ignored files and folders of a worktree as `!! path` entries: a folder that matches an ignore pattern is one
/// entry (`node_modules/`) instead of every file inside it. The explicit mode keeps a user's own
/// `status.showUntrackedFiles=no` from making git refuse the command.
pub(crate) const IGNORED_STATUS: [&str; 5] = [
    "status",
    "--ignored=matching",
    "--porcelain",
    "-z",
    "--untracked-files=normal",
];

/// Whether a path of `git status --ignored=matching` is, or lies inside, a regenerable folder.
pub(crate) fn is_regenerable(path: &str) -> bool {
    let mut parts = path.split('/');
    // The last part is a file name, or empty after the `/` of a folder entry: never a folder to look up.
    parts.next_back();
    parts.any(|part| REGENERABLE_DIRS.contains(&part))
}

/// A link of any kind is never walked: on Windows every reparse point (a junction or symlink, and the tags std does not
/// call a symlink either), elsewhere a symlink. Its target is not part of the worktree, and removal only unlinks it.
#[cfg(windows)]
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_REPARSE_POINT
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// The limits of one look. Production uses LIMITS; a test passes small ones.
pub(crate) struct Limits {
    /// `!! ` entries of Git's list that are looked at; one more makes the answer incomplete.
    pub entries: usize,
    /// Paths returned; `total` still counts every one found.
    pub listed: usize,
    /// A file bigger than this is not compared with the main checkout: it counts.
    pub file_bytes: u64,
    /// Bytes compared in one look; a file past what is left counts.
    pub total_bytes: u64,
}

pub(crate) const LIMITS: Limits = Limits {
    entries: 5_000,
    listed: 50,
    file_bytes: 4 << 20,
    total_bytes: 64 << 20,
};

/// The local-only files of `worktree`, compared with the main checkout `main`. See [`local_only_files_with`].
pub fn local_only_files(worktree: &Path, main: &Path) -> Result<LocalOnlyFiles, GitError> {
    local_only_files_with(worktree, main, &LIMITS)
}

/// S-SB-7: the entries of [`IGNORED_STATUS`] that removing `worktree` would lose. Skipped: anything in a rebuildable
/// folder ([`is_regenerable`], never walked for a repository: the user is present), a link (removal only unlinks it), and
/// a file whose bytes equal the regular file at the same path in `main`. A folder entry is one row and never compared.
/// The answer depends only on the files, so the same files give an equal value twice.
pub(crate) fn local_only_files_with(
    worktree: &Path,
    main: &Path,
    limits: &Limits,
) -> Result<LocalOnlyFiles, GitError> {
    let raw = run_git(worktree, &IGNORED_STATUS)?;
    let mut entries = raw
        .split('\0')
        .filter_map(|entry| entry.strip_prefix("!! "));
    let mut budget = limits.total_bytes;
    let mut found = Vec::new();
    for entry in entries.by_ref().take(limits.entries) {
        if is_regenerable(entry) {
            continue;
        }
        let relative: PathBuf = entry.split('/').filter(|part| !part.is_empty()).collect();
        let meta = match worktree.join(&relative).symlink_metadata() {
            Ok(meta) => meta,
            // Gone since Git listed it: removal loses nothing.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            // Unreadable: it may hold anything, so it counts.
            Err(_) => {
                found.push(entry.to_owned());
                continue;
            }
        };
        if is_link(&meta) {
            continue;
        }
        if !entry.ends_with('/')
            && meta.is_file()
            && same_as_main(
                &worktree.join(&relative),
                &main.join(&relative),
                meta.len(),
                limits,
                &mut budget,
            )
        {
            continue;
        }
        found.push(entry.to_owned());
    }
    let complete = entries.next().is_none();
    // `.env` names first, then fewer `/`, then byte order.
    found.sort_by_cached_key(|path| {
        let path = path.trim_end_matches('/');
        let name = path.rsplit('/').next().unwrap_or(path);
        (
            Reverse(name.starts_with(".env")),
            path.matches('/').count(),
            path.to_owned(),
        )
    });
    let total = u32::try_from(found.len()).unwrap_or(u32::MAX);
    found.truncate(limits.listed);
    Ok(LocalOnlyFiles {
        paths: found,
        total,
        complete,
    })
}

/// Whether `main` holds a regular file (not a link) with the same `len` bytes as the file at `copy`. Only a file up to
/// `file_bytes` is compared, and only while `budget` lasts; an unreadable file is never the same.
fn same_as_main(copy: &Path, main: &Path, len: u64, limits: &Limits, budget: &mut u64) -> bool {
    match main.symlink_metadata() {
        Ok(meta) if meta.is_file() && !is_link(&meta) && meta.len() == len => {}
        _ => return false,
    }
    if len > limits.file_bytes || len > *budget {
        return false;
    }
    *budget -= len;
    match (read_at_most(copy, len), read_at_most(main, len)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The bytes of `path`, or None when it cannot be read or holds more than `len` bytes.
fn read_at_most(path: &Path, len: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(len.checked_add(1)?)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 == len).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{temp_dir, TestRepo};

    /// Writes `bytes` to `file` (a `/` path) under `root`, with the folders above it.
    fn put(root: &Path, file: &str, bytes: &[u8]) {
        let path = root.join(file.split('/').collect::<PathBuf>());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    const ROOMY: Limits = Limits {
        entries: 1_000,
        listed: 50,
        file_bytes: 1 << 20,
        total_bytes: 1 << 20,
    };

    // S-SB-7: `.env` names come first, the list keeps the first `listed`, and the total counts them all
    #[test]
    fn env_files_come_first_and_the_list_is_cut() {
        let r = TestRepo::new();
        r.commit_file(".gitignore", "*.tmp\n.env*\n");
        r.commit_file("config/app.toml", "port = 1\n");
        let main = temp_dir();
        for i in 0..60 {
            put(&r.path, &format!("f{i:02}.tmp"), b"x");
        }
        put(&r.path, "config/.env.production", b"secret");
        let limits = Limits {
            listed: 10,
            ..ROOMY
        };
        let found = local_only_files_with(&r.path, main.path(), &limits).unwrap();
        assert_eq!(found.paths[0], "config/.env.production");
        assert_eq!(found.paths[1], "f00.tmp");
        assert_eq!(found.paths.len(), limits.listed);
        assert_eq!(found.total, 61);
        assert!(found.complete);
        // the same files give an equal value: the delete compares them
        assert_eq!(
            local_only_files_with(&r.path, main.path(), &limits).unwrap(),
            found
        );
    }

    // S-SB-7: a copy equal to the main checkout's is not listed; one too big to compare, or past the look's
    // allowance, counts, and so does one of the same length with other bytes
    #[test]
    fn a_file_past_the_compare_limit_is_listed() {
        let r = TestRepo::new();
        r.commit_file(".gitignore", "*.bin\n*.txt\n");
        let main = temp_dir();
        for root in [r.path.as_path(), main.path()] {
            put(root, "big.bin", b"0123456789abcdef");
            put(root, "a-same.txt", b"four");
            put(root, "b-same.txt", b"four");
            put(root, "c-same.txt", b"four");
        }
        put(&r.path, "d-other.txt", b"mine");
        put(main.path(), "d-other.txt", b"main");
        let limits = Limits {
            file_bytes: 8,
            total_bytes: 8,
            ..ROOMY
        };
        let found = local_only_files_with(&r.path, main.path(), &limits).unwrap();
        // a-same and b-same use the 8 bytes; c-same is past the allowance
        assert_eq!(found.paths, ["big.bin", "c-same.txt", "d-other.txt"]);
        assert_eq!(found.total, 3);
        // with room for everything only the edited copy is left
        let found = local_only_files_with(&r.path, main.path(), &ROOMY).unwrap();
        assert_eq!(found.paths, ["d-other.txt"]);
    }

    // S-SB-7: Git's list is read up to `entries`; one more makes the answer incomplete
    #[test]
    fn entries_past_the_limit_make_the_list_incomplete() {
        let r = TestRepo::new();
        r.commit_file(".gitignore", "*.tmp\n");
        let main = temp_dir();
        for name in ["a.tmp", "b.tmp", "c.tmp"] {
            put(&r.path, name, b"x");
        }
        let limits = Limits {
            entries: 3,
            ..ROOMY
        };
        let found = local_only_files_with(&r.path, main.path(), &limits).unwrap();
        assert_eq!(
            found,
            LocalOnlyFiles {
                paths: vec!["a.tmp".into(), "b.tmp".into(), "c.tmp".into()],
                total: 3,
                complete: true,
            }
        );
        put(&r.path, "d.tmp", b"x");
        let found = local_only_files_with(&r.path, main.path(), &limits).unwrap();
        assert_eq!(found.total, 3);
        assert!(!found.complete);
    }

    // S-SB-7: rebuild output and links are never listed; an ignored folder is one row
    #[test]
    fn rebuild_output_and_links_are_skipped_and_a_folder_is_one_row() {
        let r = TestRepo::new();
        r.commit_file(".gitignore", "node_modules/\ntarget/\ndata/\nshared\n");
        let main = temp_dir();
        put(&r.path, "node_modules/x/index.js", b"x");
        put(&r.path, "target/debug/a", b"x");
        put(&r.path, "data/one.db", b"x");
        put(&r.path, "data/two.db", b"x");
        put(main.path(), "shared-source/value", b"x");
        crate::testing::dir_link(&main.path().join("shared-source"), &r.path.join("shared"));
        let found = local_only_files_with(&r.path, main.path(), &ROOMY).unwrap();
        assert_eq!(found.paths, ["data/"]);
        assert_eq!(found.total, 1);
    }
}
