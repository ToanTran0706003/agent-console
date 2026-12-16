//! S-HD-1: a complete copy of the database before its schema changes, so an update that goes wrong loses nothing.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::{CoreError, Result};

/// The folder next to the database that holds the copies.
pub(crate) const DIR: &str = "db-backups";
/// How many copies stay after a successful migration.
pub(crate) const KEEP: usize = 3;

/// Writes `<db dir>/db-backups/agent-console-v<from>-<yyyymmdd-HHMMss>.db` with `VACUUM INTO`, which reads through this
/// connection and so includes what is still in the write-ahead log. The target path is bound, never put into the SQL.
/// A clash adds `-2`, `-3` …; an existing file is never replaced. A failed copy leaves no partial file behind.
pub(crate) fn backup_before_migration(
    conn: &Connection,
    db_path: &Path,
    from: usize,
) -> Result<PathBuf> {
    let dir = db_path.parent().unwrap_or_else(|| Path::new(".")).join(DIR);
    let refuse = |detail: String| {
        CoreError::Invalid(format!(
            "could not back up the database before updating it: {detail}. Free some space in {} and start again.",
            dir.display()
        ))
    };
    fs::create_dir_all(&dir).map_err(|e| refuse(e.to_string()))?;
    let stem = format!(
        "agent-console-v{from}-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let mut target = dir.join(format!("{stem}.db"));
    let mut n = 2;
    while target.exists() {
        target = dir.join(format!("{stem}-{n}.db"));
        n += 1;
    }
    let text = target.to_str().ok_or_else(|| {
        refuse(format!(
            "the path {} is not valid Unicode",
            target.display()
        ))
    })?;
    if let Err(error) = conn.execute("VACUUM INTO ?1", [text]) {
        let _ = fs::remove_file(&target);
        return Err(refuse(error.to_string()));
    }
    Ok(target)
}

/// Keeps the `keep` newest copies (by modification time) and deletes the rest. Only files this module names are touched.
pub(crate) fn prune_backups(dir: &Path, keep: usize) -> Result<()> {
    let generated = regex::Regex::new(
        r"^agent-console-v(0|[1-9][0-9]*)-([0-9]{8}-[0-9]{6})(?:-([2-9]|[1-9][0-9]+))?\.db$",
    )
    .expect("valid backup filename pattern");
    let mut copies = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = generated.captures(&name).is_some_and(|parts| {
            parts[1].parse::<usize>().is_ok()
                && chrono::NaiveDateTime::parse_from_str(&parts[2], "%Y%m%d-%H%M%S").is_ok()
                && parts
                    .get(3)
                    .is_none_or(|n| n.as_str().parse::<i32>().is_ok())
        });
        if !ours || !entry.file_type()?.is_file() {
            continue;
        }
        copies.push((entry.metadata()?.modified()?, entry.path()));
    }
    copies.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, path) in copies.into_iter().skip(keep) {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn version(path: &Path) -> i64 {
        Connection::open(path)
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    fn copies(dir: &Path) -> Vec<PathBuf> {
        let Ok(read) = fs::read_dir(dir.join(DIR)) else {
            return Vec::new();
        };
        let mut all: Vec<_> = read.map(|e| e.unwrap().path()).collect();
        all.sort();
        all
    }

    fn old_db(path: &Path) -> i64 {
        let db = Db::open_at_version(path, 22);
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('probe', '\"kept\"')",
                [],
            )
            .unwrap();
        drop(db);
        version(path)
    }

    // S-HD-1
    #[test]
    fn old_schema_is_copied_before_migrating() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        let before = old_db(&path);
        drop(Db::open(&path).unwrap());
        let made = copies(dir.path());
        assert_eq!(made.len(), 1, "{made:?}");
        let name = made[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with(&format!("agent-console-v{before}-")),
            "{name}"
        );
        assert_eq!(version(&made[0]), before, "the copy keeps the old schema");
        let kept: String = Connection::open(&made[0])
            .unwrap()
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'probe'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, "\"kept\"");
        assert!(version(&path) > before, "the database itself was migrated");
    }

    // S-HD-1
    #[test]
    fn new_database_is_not_copied() {
        let dir = crate::testing::temp_dir();
        drop(Db::open(&dir.path().join("agent-console.db")).unwrap());
        assert!(copies(dir.path()).is_empty());
    }

    // S-HD-1
    #[test]
    fn current_schema_is_not_copied() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        drop(Db::open(&path).unwrap());
        drop(Db::open(&path).unwrap());
        assert!(copies(dir.path()).is_empty());
    }

    // S-HD-1
    #[test]
    fn backup_failure_blocks_migration() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        let before = old_db(&path);
        fs::write(dir.path().join(DIR), "a file where the folder should be").unwrap();
        let error = Db::open(&path)
            .err()
            .expect("the open must fail")
            .to_string();
        assert!(error.contains("could not back up the database"), "{error}");
        assert_eq!(version(&path), before, "nothing was migrated");
    }

    // S-HD-1
    #[test]
    fn only_three_backups_are_kept() {
        let dir = crate::testing::temp_dir();
        let folder = dir.path().join(DIR);
        fs::create_dir_all(&folder).unwrap();
        for i in 0..5 {
            let file = folder.join(format!("agent-console-v{i}-20260101-00000{i}.db"));
            fs::write(&file, "x").unwrap();
            let at = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + i);
            fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
        fs::write(folder.join("notes.txt"), "not ours").unwrap();
        prune_backups(&folder, KEEP).unwrap();
        let names: Vec<_> = copies(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "agent-console-v2-20260101-000002.db",
                "agent-console-v3-20260101-000003.db",
                "agent-console-v4-20260101-000004.db",
                "notes.txt"
            ]
        );
    }

    // S-HD-1
    #[test]
    fn pruning_recognizes_only_generated_collision_names() {
        let dir = crate::testing::temp_dir();
        for suffix in ["-2", "-10", "-1", "-02", "-manual"] {
            let name = format!("agent-console-v22-20260101-000000{suffix}.db");
            fs::write(dir.path().join(name), "x").unwrap();
        }
        prune_backups(dir.path(), 0).unwrap();
        for suffix in ["-2", "-10", "-1", "-02", "-manual"] {
            let name = format!("agent-console-v22-20260101-000000{suffix}.db");
            assert_eq!(
                dir.path().join(name).exists(),
                !matches!(suffix, "-2" | "-10")
            );
        }
    }

    #[test]
    fn migration_prunes_to_three() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        let folder = dir.path().join(DIR);
        fs::create_dir_all(&folder).unwrap();
        for i in 1..=4 {
            let file = folder.join(format!("agent-console-v1-2020010{i}-000000.db"));
            fs::write(&file, "x").unwrap();
            let at = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + i);
            fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
        old_db(&path);
        drop(Db::open(&path).unwrap());
        assert_eq!(copies(dir.path()).len(), KEEP);
    }

    // S-HD-1
    #[test]
    fn backup_path_is_bound_not_formatted() {
        let dir = crate::testing::temp_dir();
        let nested = dir.path().join("it's here");
        fs::create_dir_all(&nested).unwrap();
        let path = nested.join("agent-console.db");
        old_db(&path);
        drop(Db::open(&path).unwrap());
        assert_eq!(copies(&nested).len(), 1);
    }
}
