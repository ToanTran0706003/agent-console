//! S-HD-5: how much room the app's data takes, and giving back what deleted rows left behind.

use std::fs;
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::db::Db;
use crate::error::ErrorCode;
use crate::{CoreError, Result};

/// The database file inside the data folder.
pub const DB_FILE: &str = "agent-console.db";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StorageInfo {
    /// The database and its write-ahead log.
    #[ts(type = "number")]
    pub db_bytes: u64,
    /// The copies made before schema changes (S-HD-1).
    #[ts(type = "number")]
    pub backups_bytes: u64,
    /// Free space on the data folder's drive; null when Windows cannot tell.
    #[ts(type = "number | null")]
    pub free_bytes: Option<u64>,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CompactResult {
    #[ts(type = "number")]
    pub before: u64,
    #[ts(type = "number")]
    pub after: u64,
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn db_bytes(dir: &Path) -> u64 {
    size(&dir.join(DB_FILE)) + size(&dir.join(format!("{DB_FILE}-wal")))
}

/// Files directly in `dir` (the backups folder has no subfolders).
fn folder_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub(crate) fn info_with(dir: &Path, free_bytes: Option<u64>) -> StorageInfo {
    StorageInfo {
        db_bytes: db_bytes(dir),
        backups_bytes: folder_bytes(&dir.join(crate::db::backup::DIR)),
        free_bytes,
        folder: dir.to_string_lossy().into_owned(),
    }
}

/// Writes the log back into the file and rebuilds it without free pages, holding the one connection (other work
/// waits). Refused when the drive has less free space than the database, since VACUUM writes a full copy.
pub(crate) fn compact_with(db: &Db, dir: &Path, free_bytes: Option<u64>) -> Result<CompactResult> {
    let before = db_bytes(dir);
    if free_bytes.is_some_and(|free| free < before) {
        return Err(CoreError::coded(
            ErrorCode::StorageSpace,
            format!(
                "compacting needs {before} bytes free on the drive of {}",
                dir.display()
            ),
        ));
    }
    db.conn().execute_batch(
        "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
    )?;
    Ok(CompactResult {
        before,
        after: db_bytes(dir),
    })
}

impl crate::Core {
    pub fn storage_info(&self) -> StorageInfo {
        info_with(
            &self.data_dir,
            crate::admit::free_disk_bytes(&self.data_dir),
        )
    }

    pub fn storage_compact(&self) -> Result<CompactResult> {
        compact_with(
            &self.db,
            &self.data_dir,
            crate::admit::free_disk_bytes(&self.data_dir),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(dir: &Path) -> Db {
        Db::open(&dir.join(DB_FILE)).unwrap()
    }

    fn fill(db: &Db, rows: usize) {
        let conn = db.conn();
        let value = format!("\"{}\"", "v".repeat(2000));
        for i in 0..rows {
            conn.execute(
                "INSERT INTO settings(key, value_json) VALUES (?1, ?2)",
                rusqlite::params![format!("probe.{i}"), value],
            )
            .unwrap();
        }
    }

    fn count(db: &Db) -> i64 {
        db.conn()
            .query_row(
                "SELECT COUNT(*) FROM settings WHERE key LIKE 'probe.%'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    // S-HD-5
    #[test]
    fn info_counts_wal_and_backups() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        fill(&db, 50);
        let backups = dir.path().join(crate::db::backup::DIR);
        fs::create_dir_all(&backups).unwrap();
        fs::write(
            backups.join("agent-console-v1-20260101-000000.db"),
            vec![0u8; 100],
        )
        .unwrap();
        let info = info_with(dir.path(), Some(7));
        let expected =
            size(&dir.path().join(DB_FILE)) + size(&dir.path().join(format!("{DB_FILE}-wal")));
        assert!(expected > 0);
        assert_eq!(info.db_bytes, expected);
        assert_eq!(info.backups_bytes, 100);
        assert_eq!(info.free_bytes, Some(7));
        assert_eq!(info.folder, dir.path().to_string_lossy());
    }

    // S-HD-5
    #[test]
    fn compact_keeps_every_row() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        fill(&db, 200);
        db.conn()
            .execute("DELETE FROM settings WHERE key LIKE 'probe.1%'", [])
            .unwrap();
        let kept = count(&db);
        compact_with(&db, dir.path(), None).unwrap();
        assert_eq!(count(&db), kept);
        assert_eq!(
            size(&dir.path().join(format!("{DB_FILE}-wal"))),
            0,
            "the log is written back"
        );
    }

    // S-HD-5
    #[test]
    fn compact_shrinks_after_delete() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        fill(&db, 500);
        db.conn()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        db.conn()
            .execute("DELETE FROM settings WHERE key LIKE 'probe.%'", [])
            .unwrap();
        let done = compact_with(&db, dir.path(), Some(u64::MAX)).unwrap();
        assert!(done.after < done.before, "{done:?}");
        assert_eq!(done.after, db_bytes(dir.path()));
    }

    // S-HD-5
    #[test]
    fn compact_refused_without_space() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        fill(&db, 20);
        let error = compact_with(&db, dir.path(), Some(1)).unwrap_err();
        assert!(
            matches!(
                error,
                CoreError::Coded {
                    code: ErrorCode::StorageSpace,
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(count(&db), 20);
    }
}
