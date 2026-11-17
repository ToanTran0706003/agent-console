pub(crate) mod sessions;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::{CoreError, Result};

/// The SQLite database: one connection behind a mutex, shared by every service.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    /// Opens (creating it if needed) the database file and brings the schema up to date.
    pub fn open(path: &Path) -> Result<Db> {
        Db::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Db> {
        Db::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Db> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        migrations().to_latest(&mut conn).map_err(|e| match e {
            rusqlite_migration::Error::RusqliteError { err, .. } => CoreError::Db(err),
            other => CoreError::Invalid(format!("database migration failed: {other}")),
        })?;
        // System default is a virtual row. ON DELETE SET NULL preserves legacy sessions.
        let tx = conn.transaction()?;
        // A pre-existing installation must not look like a first run after its legacy default row disappears.
        tx.execute("INSERT INTO settings(key, value_json) SELECT 'onboarding_done', 'true' WHERE EXISTS(SELECT 1 FROM accounts WHERE config_dir IS NULL) ON CONFLICT(key) DO UPDATE SET value_json = 'true'", [])?;
        tx.execute("DELETE FROM accounts WHERE config_dir IS NULL", [])?;
        tx.commit()?;
        Ok(Db(Arc::new(Mutex::new(conn))))
    }

    /// The connection. Keep the guard short-lived: every service shares it.
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("migrations/0001_init.sql")),
        M::up(include_str!("migrations/0002_ledger.sql")),
        M::up(include_str!("migrations/0003_permission_mode.sql")),
        M::up(include_str!("migrations/0004_agent_controls.sql")),
        M::up("ALTER TABLE accounts ADD COLUMN organization TEXT; ALTER TABLE accounts ADD COLUMN last_authenticated_at TEXT;"),
        M::up("CREATE TABLE usage_snapshots_virtual (account_id TEXT NOT NULL, provider TEXT NOT NULL CHECK (provider IN ('claude','codex')), window TEXT NOT NULL, used_percent REAL NOT NULL, resets_at TEXT, observed_at TEXT NOT NULL, PRIMARY KEY(account_id, window));
            INSERT OR REPLACE INTO usage_snapshots_virtual SELECT CASE WHEN a.config_dir IS NULL THEN 'system:' || a.provider ELSE a.id END, a.provider, u.window, u.used_percent, u.resets_at, u.observed_at FROM usage_snapshots u JOIN accounts a ON a.id = u.account_id;
            DROP TABLE usage_snapshots; ALTER TABLE usage_snapshots_virtual RENAME TO usage_snapshots;"),
        M::up(include_str!("migrations/0007_orca_import.sql")),
    ])
}
