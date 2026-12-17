use std::path::Path;

use crate::model::{GitFileStatus, GitStatus};

use super::{run_git, GitError};

pub fn parse_porcelain_v2(z_output: &str) -> GitStatus {
    let mut status = GitStatus {
        branch: String::new(),
        upstream: None,
        ahead: 0,
        behind: 0,
        files: Vec::new(),
        review: None,
    };
    let mut records = z_output
        .split('\0')
        .map(|record| record.strip_suffix('\r').unwrap_or(record));
    while let Some(record) = records.next() {
        if let Some(branch) = record.strip_prefix("# branch.head ") {
            status.branch = branch.to_string();
        } else if let Some(upstream) = record.strip_prefix("# branch.upstream ") {
            status.upstream = Some(upstream.to_string());
        } else if let Some(ab) = record.strip_prefix("# branch.ab ") {
            if let Some((ahead, behind)) = ab.split_once(' ') {
                status.ahead = ahead
                    .strip_prefix('+')
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                status.behind = behind
                    .strip_prefix('-')
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
            }
        } else if let Some(path) = record.strip_prefix("? ") {
            status.files.push(GitFileStatus {
                path: path.to_string(),
                index: '?',
                worktree: '?',
                renamed_from: None,
            });
        } else {
            let (field_count, renamed_from) = if record.starts_with("1 ") {
                (8, None)
            } else if record.starts_with("2 ") {
                (9, records.next().map(str::to_string))
            } else if record.starts_with("u ") {
                (10, None)
            } else {
                continue;
            };
            let mut fields = record.splitn(field_count + 1, ' ');
            fields.next();
            let Some(xy) = fields.next() else {
                continue;
            };
            let mut xy = xy.chars();
            let (Some(index), Some(worktree), None) = (xy.next(), xy.next(), xy.next()) else {
                continue;
            };
            let Some(path) = fields.nth(field_count - 2) else {
                continue;
            };
            status.files.push(GitFileStatus {
                path: path.to_string(),
                index,
                worktree,
                renamed_from,
            });
        }
    }
    status
}

pub fn status(worktree: &Path) -> Result<GitStatus, GitError> {
    status_with_runner(&super::Runner::Local, worktree)
}

pub fn status_with_runner(runner: &super::Runner, worktree: &Path) -> Result<GitStatus, GitError> {
    let output = porcelain_status(runner, worktree)?;
    let mut status = parse_porcelain_v2(&output);
    if !status
        .files
        .iter()
        .any(|file| !matches!(file.index, '.' | '?'))
    {
        return Ok(status);
    }
    let Some(head) = output
        .split('\0')
        .find_map(|line| line.strip_prefix("# branch.oid "))
    else {
        return Ok(status);
    };
    let Ok(review) = super::diff::review_commit_with_runner(runner, worktree) else {
        return Ok(status);
    };
    let branch_matches = match review.branch_ref.as_deref() {
        Some(branch) => branch.strip_prefix("refs/heads/") == Some(status.branch.as_str()),
        None => status.branch == "(detached)",
    };
    // The porcelain records contain the reviewed index entries and their object IDs.
    if branch_matches
        && review.head.as_deref().unwrap_or("(initial)") == head.trim_end_matches('\r')
        && porcelain_status(runner, worktree).is_ok_and(|current| current == output)
    {
        status.review = Some(review);
    }
    Ok(status)
}

fn porcelain_status(runner: &super::Runner, worktree: &Path) -> Result<String, GitError> {
    runner.run_git(
        worktree,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )
}

pub(crate) fn refresh_after_write(
    runner: &super::Runner,
    worktree: &Path,
) -> Result<GitStatus, GitError> {
    status_with_runner(runner, worktree).map_err(|error| match runner {
        super::Runner::Local => error,
        _ => GitError::ChangesRefreshFailed(Box::new(error)),
    })
}

/// None preserves today's index/worktree diff. Prefer the actual full upstream
/// ref, avoiding ambiguity between a local and remote branch of the same name.
pub fn compare_base(
    worktree: &Path,
    preference: crate::settings_blocks::source_control::CompareBase,
) -> Result<Option<String>, GitError> {
    if preference == crate::settings_blocks::source_control::CompareBase::Upstream
        && status(worktree)?.upstream.is_some()
    {
        return run_git(
            worktree,
            &["rev-parse", "--symbolic-full-name", "@{upstream}"],
        )
        .map(|value| Some(value.trim().to_string()));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-CG-1, S-CG-4
    #[test]
    fn parses_branch_headers_and_ordinary_entries() {
        let out = "# branch.oid abc\0# branch.head feature/x\0# branch.upstream origin/feature/x\0# branch.ab +2 -1\0\
1 M. N... 100644 100644 100644 h1 h2 src/a.rs\0\
1 .M N... 100644 100644 100644 h1 h2 src/b.rs\0\
? new.txt\0! target/x\0";
        let s = parse_porcelain_v2(out);
        assert_eq!(s.branch, "feature/x");
        assert_eq!(s.upstream.as_deref(), Some("origin/feature/x"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!(s.files.len(), 3);
        assert_eq!(
            (
                s.files[0].path.as_str(),
                s.files[0].index,
                s.files[0].worktree
            ),
            ("src/a.rs", 'M', '.')
        );
        assert_eq!((s.files[1].index, s.files[1].worktree), ('.', 'M'));
        assert_eq!(
            (s.files[2].path.as_str(), s.files[2].index),
            ("new.txt", '?')
        );
    }

    #[test]
    fn parses_rename_and_unicode_paths() {
        let out = "# branch.head main\0\
2 R. N... 100644 100644 100644 h1 h2 R100 docs/ghi chú.md\0docs/old name.md\0\
1 .M N... 100644 100644 100644 h1 h2 thư mục/tệp.txt\0";
        let s = parse_porcelain_v2(out);
        assert_eq!(s.files.len(), 2);
        assert_eq!(s.files[0].path, "docs/ghi chú.md");
        assert_eq!(s.files[0].renamed_from.as_deref(), Some("docs/old name.md"));
        assert_eq!(s.files[0].index, 'R');
        assert_eq!(s.files[1].path, "thư mục/tệp.txt");
    }

    #[test]
    fn parses_unmerged_and_detached() {
        let out = "# branch.head (detached)\0u UU N... 100644 100644 100644 100644 h1 h2 h3 conflict.txt\0";
        let s = parse_porcelain_v2(out);
        assert_eq!(s.branch, "(detached)");
        assert_eq!((s.files[0].index, s.files[0].worktree), ('U', 'U'));
        assert_eq!((s.ahead, s.behind), (0, 0));
    }

    #[test]
    fn partially_staged_file_has_both_columns() {
        let s = parse_porcelain_v2(
            "# branch.head main\x001 MM N... 100644 100644 100644 h1 h2 a.txt\0",
        );
        assert_eq!((s.files[0].index, s.files[0].worktree), ('M', 'M'));
    }

    #[test]
    fn parses_cr_records_and_preserves_path_whitespace() {
        let s = parse_porcelain_v2(
            "# branch.head main\r\0# branch.ab +12 -34\r\0\
2 R. N... 100644 100644 100644 h1 h2 R100 new name.txt\r\0old name.txt\r\0\
1 .M N... 100644 100644 100644 h1 h2  spaced name.txt \r\0? thư mục/new file.txt\r\0",
        );
        assert_eq!(s.branch, "main");
        assert_eq!((s.ahead, s.behind), (12, 34));
        assert_eq!(s.files[0].renamed_from.as_deref(), Some("old name.txt"));
        assert_eq!(s.files[1].path, " spaced name.txt ");
        assert_eq!(s.files[2].path, "thư mục/new file.txt");
        assert_eq!((s.files[2].index, s.files[2].worktree), ('?', '?'));
    }

    #[test]
    fn empty_and_malformed_records_do_not_panic() {
        let empty = parse_porcelain_v2("");
        assert!(empty.files.is_empty());
        assert_eq!(empty.upstream, None);
        assert_eq!((empty.ahead, empty.behind), (0, 0));
        let s = parse_porcelain_v2("# branch.ab nope\0unknown\0\x001 M\0u UU\0");
        assert!(s.files.is_empty());
    }
}
