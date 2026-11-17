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
    ])
}
