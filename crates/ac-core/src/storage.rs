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

/// Pages one Compact step gives back (2 MiB at 4 KiB pages); the connection is free between steps (S-RS-9). Kept
/// under SQLite's automatic checkpoint (1000 log pages): a bigger step also writes the log back while it holds the
/// connection (measured 27/11: 2048 pages held it for 88-112 ms, 512 for at most 14).
pub const COMPACT_STEP_PAGES: u32 = 512;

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

/// Gives back the pages deleted rows left free, then writes the log back into the file (S-HD-5, S-RS-9).
///
/// A database made before M21 is converted first by one `VACUUM` that holds the connection (other work waits, as
/// before). After that the free pages go back `COMPACT_STEP_PAGES` at a time, with the connection free between
/// steps. Refused when the drive has less free space than the database, since the conversion writes a full copy.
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
    {
        let conn = db.conn();
        // 2 = INCREMENTAL
        if conn.pragma_query_value(None, "auto_vacuum", |r| r.get::<_, i64>(0))? != 2 {
            conn.execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA auto_vacuum = INCREMENTAL; VACUUM;",
            )?;
        }
    }
    let mut last = i64::MAX;
    loop {
        let conn = db.conn();
        let free: i64 = conn.pragma_query_value(None, "freelist_count", |r| r.get(0))?;
        // ends too when a step gave nothing back, so a database the VACUUM could not convert never loops
        if free == 0 || free >= last {
            break;
        }
        last = free;
        compact_step(&conn)?;
        drop(conn);
        db.between_steps()?;
    }
    db.conn()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(CompactResult {
        before,
        after: db_bytes(dir),
    })
}

/// Gives back up to `COMPACT_STEP_PAGES` free pages. The pragma returns one row per page it frees, so every row is
/// read: `execute_batch` steps it once and frees a single page.
fn compact_step(conn: &rusqlite::Connection) -> Result<()> {
    let mut step = conn.prepare(&format!("PRAGMA incremental_vacuum({COMPACT_STEP_PAGES})"))?;
    let mut freed = step.query([])?;
    while freed.next()?.is_some() {}
    Ok(())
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
        put(db, "probe", rows);
    }

    /// `rows` settings of about 2 KB each, keyed `<prefix>.<n>`, in one transaction.
    fn put(db: &Db, prefix: &str, rows: usize) {
        let mut conn = db.conn();
        let tx = conn.transaction().unwrap();
        let value = format!("\"{}\"", "v".repeat(2000));
        for i in 0..rows {
            tx.execute(
                "INSERT INTO settings(key, value_json) VALUES (?1, ?2)",
                rusqlite::params![format!("{prefix}.{i}"), value],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }

    fn pragma(db: &Db, name: &str) -> i64 {
        db.conn()
            .pragma_query_value(None, name, |r| r.get(0))
            .unwrap()
    }

    /// The longest time another thread waited for the connection while `work` ran.
    fn longest_wait(db: &Db, work: impl FnOnce()) -> std::time::Duration {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        let done = std::sync::Arc::new(AtomicBool::new(false));
        let prober = {
            let (db, done) = (db.clone(), done.clone());
            std::thread::spawn(move || {
                let mut worst = Duration::ZERO;
                while !done.load(Ordering::SeqCst) {
                    let asked = Instant::now();
                    drop(db.conn());
                    worst = worst.max(asked.elapsed());
                    std::thread::sleep(Duration::from_millis(1));
                }
                worst
            })
        };
        work();
        done.store(true, Ordering::SeqCst);
        prober.join().unwrap()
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

    // S-RS-9
    #[test]
    fn second_compact_never_holds_the_connection_long() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        // 40 MB of deleted rows in front of 10 MB of kept ones, so the steps have pages to move
        let churn = |round: usize| {
            put(&db, "probe", 20_000);
            put(&db, &format!("kept{round}"), 5_000);
            db.conn()
                .execute("DELETE FROM settings WHERE key LIKE 'probe.%'", [])
                .unwrap();
        };
        churn(1);
        compact_with(&db, dir.path(), None).unwrap();
        churn(2);
        let worst = longest_wait(&db, || {
            compact_with(&db, dir.path(), None).unwrap();
        });
        assert!(
            worst <= std::time::Duration::from_millis(50),
            "another thread waited {worst:?} for the connection"
        );
        assert_eq!(
            pragma(&db, "freelist_count"),
            0,
            "every free page given back"
        );
    }

    // S-RS-9
    #[test]
    fn a_compact_step_gives_back_a_whole_step() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        put(&db, "probe", 10_000);
        db.conn()
            .execute("DELETE FROM settings WHERE key LIKE 'probe.%'", [])
            .unwrap();
        let before = pragma(&db, "freelist_count");
        assert!(
            before > i64::from(COMPACT_STEP_PAGES),
            "{before} free pages"
        );
        compact_step(&db.conn()).unwrap();
        assert_eq!(
            pragma(&db, "freelist_count"),
            before - i64::from(COMPACT_STEP_PAGES)
        );
    }

    // S-RS-9
    #[test]
    fn new_database_frees_pages_in_steps() {
        let dir = crate::testing::temp_dir();
        let db = open(dir.path());
        assert_eq!(pragma(&db, "auto_vacuum"), 2, "INCREMENTAL");
    }

    // S-RS-9: a database made before M21 is converted by its first Compact, which keeps every row.
    #[test]
    fn first_compact_converts_an_old_database() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join(DB_FILE);
        drop(Db::open_at_version(&path, 1));
        let db = Db::open(&path).unwrap();
        assert_eq!(pragma(&db, "auto_vacuum"), 0, "made before M21");
        fill(&db, 200);
        compact_with(&db, dir.path(), None).unwrap();
        assert_eq!(pragma(&db, "auto_vacuum"), 2, "INCREMENTAL");
        assert_eq!(count(&db), 200);
    }
}
