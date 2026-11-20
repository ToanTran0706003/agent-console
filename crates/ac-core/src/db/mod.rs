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
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;",
        )?;
        migrate(&mut conn)?;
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

/// Brings the schema to the latest version, with foreign keys off while the migrations run and on again after.
///
/// SQLite ignores `PRAGMA foreign_keys` inside a transaction, and every migration runs in one. Changing a table that
/// others refer to (`hosts` in 0019: its `kind` CHECK) means dropping and recreating it, which is only safe with
/// foreign keys off (sqlite.org/lang_altertable.html, "Making Other Kinds Of Table Schema Changes"; the
/// `rusqlite_migration` docs advise the same). So a migration that deletes rows must delete their children itself:
/// `ON DELETE` actions do not fire here.
fn migrate(conn: &mut Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let migrated = migrations().to_latest(conn).map_err(|e| match e {
        rusqlite_migration::Error::RusqliteError { err, .. } => CoreError::Db(err),
        other => CoreError::Invalid(format!("database migration failed: {other}")),
    });
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    migrated
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("migrations/0001_init.sql")),
        M::up(include_str!("migrations/0002_ledger.sql")),
        M::up(include_str!("migrations/0003_permission_mode.sql")),
        M::up(include_str!("migrations/0004_agent_controls.sql")),
        M::up(include_str!("migrations/0005_account_identity.sql")),
        M::up(include_str!("migrations/0006_virtual_usage_snapshots.sql")),
        M::up(include_str!("migrations/0007_orca_import.sql")),
        M::up(include_str!("migrations/0008_source_control_naming.sql")),
        M::up(include_str!("migrations/0009_usage_analytics.sql")),
        M::up(include_str!("migrations/0010_worktree_base_commit.sql")),
        M::up(include_str!("migrations/0011_session_last_seen.sql")),
        M::up(include_str!("migrations/0012_db_client.sql")),
        M::up(include_str!("migrations/0013_search_backfill.sql")),
        M::up(include_str!("migrations/0014_lifetime_counters.sql")),
        M::up(include_str!("migrations/0015_search_status.sql")),
        M::up(include_str!("migrations/0017_team.sql")),
        M::up(include_str!("migrations/0019_hosts_remote.sql")),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many entries of `migrations()` end with `0017_team.sql` (0001 to 0015 and 0017: there is no 0016).
    const THROUGH_0017: usize = 16;

    type HostRow = (String, String, String, Option<String>, bool);

    fn host_rows(conn: &Connection) -> Vec<HostRow> {
        let mut stmt = conn
            .prepare("SELECT id, kind, name, distro, enabled FROM hosts ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    /// Every table, index, trigger and view that is not `hosts` or its new neighbour, with the SQL that made it.
    fn schema_but_hosts(conn: &Connection) -> Vec<(String, String, Option<String>)> {
        let mut stmt = conn
            .prepare(
                "SELECT type, name, sql FROM sqlite_master \
                 WHERE tbl_name NOT IN ('hosts', 'project_hosts') ORDER BY type, name",
            )
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn number(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    // M11-T14: `hosts.kind` has a CHECK that allows only 'local' and 'wsl' and SQLite cannot change a CHECK, so the table
    // is rebuilt, while `sessions.host_id` refers to it. A database as the installed app has it must come out with
    // every host and session, the same foreign keys and the new columns empty.
    #[test]
    fn migration_keeps_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrations().to_version(&mut conn, THROUGH_0017).unwrap();
        conn.execute_batch(
            "INSERT INTO hosts(id, kind, name, distro, enabled) VALUES \
               ('local', 'local', 'PC', NULL, 1), ('wsl:Ubuntu', 'wsl', 'Ubuntu', 'Ubuntu', 0), \
               ('wsl:Debian', 'wsl', 'Debian', 'Debian', 1); \
             INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't'); \
             INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) VALUES \
               ('s1', 'p', 'local', 'a', 'triton', 'claude', 'chat', 'sleeping', 't', 't'), \
               ('s2', 'p', 'wsl:Ubuntu', 'b', 'triton', 'claude', 'chat', 'sleeping', 't', 't');",
        )
        .unwrap();
        let rows = host_rows(&conn);
        assert_eq!(rows.len(), 3);
        let schema = schema_but_hosts(&conn);
        let host_indexes = number(&conn, "SELECT count(*) FROM pragma_index_list('hosts')");

        migrate(&mut conn).unwrap();

        assert_eq!(
            host_rows(&conn),
            rows,
            "ids, kinds, names, distros and enabled flags are unchanged"
        );
        let filled = number(
            &conn,
            "SELECT count(*) FROM hosts WHERE target IS NOT NULL OR work_root IS NOT NULL",
        );
        assert_eq!(filled, 0, "the new columns start empty");
        assert_eq!(number(&conn, "SELECT count(*) FROM sessions"), 2);
        assert_eq!(
            number(&conn, "SELECT count(*) FROM sessions WHERE (id = 's1' AND host_id = 'local') OR (id = 's2' AND host_id = 'wsl:Ubuntu')"),
            2,
            "every session still points at its host"
        );
        assert_eq!(
            schema_but_hosts(&conn),
            schema,
            "no other table, index, trigger or view changed"
        );
        assert_eq!(
            number(&conn, "SELECT count(*) FROM pragma_index_list('hosts')"),
            host_indexes,
            "the primary key index of hosts is still there"
        );

        // nothing is orphaned and the foreign keys guard again
        assert_eq!(
            number(&conn, "SELECT count(*) FROM pragma_foreign_key_check"),
            0
        );
        assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
        let ghost = "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
                     VALUES ('s3', 'p', 'ghost', 'c', 'triton', 'claude', 'chat', 'sleeping', 't', 't')";
        assert!(
            conn.execute(ghost, []).is_err(),
            "a session needs a host that exists"
        );
        assert!(
            conn.execute("DELETE FROM hosts WHERE id = 'local'", [])
                .is_err(),
            "a host with sessions is not deleted"
        );

        // the new kinds work, `enabled` still defaults to 1, anything else still fails the CHECK, and an insert that
        // names only the old columns (tests and `accounts.rs` do) still works
        conn.execute_batch(
            "INSERT INTO hosts(id, kind, name, target) VALUES ('ssh:box', 'ssh', 'box', 'box'), ('docker:c', 'docker', 'c', 'c'); \
             INSERT INTO hosts(id, kind, name) VALUES ('wsl:Alpine', 'wsl', 'Alpine');",
        )
        .unwrap();
        assert_eq!(
            number(&conn, "SELECT enabled FROM hosts WHERE id = 'ssh:box'"),
            1
        );
        assert!(conn
            .execute(
                "INSERT INTO hosts(id, kind, name) VALUES ('x', 'nfs', 'x')",
                []
            )
            .is_err());
    }

    // `project_hosts`: the repo path of a project on a host, one per project and host (M11-T17 reads it).
    #[test]
    fn project_hosts_follow_their_project_and_host() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        assert_eq!(
            number(&conn, "PRAGMA foreign_keys"),
            1,
            "`init` hands out a connection that enforces them"
        );
        conn.execute_batch(
            "INSERT INTO hosts(id, kind, name, target) VALUES ('ssh:box', 'ssh', 'box', 'box'); \
             INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES \
               ('p', 'p', 'C:/p', 'folder', 'red', 't'), ('q', 'q', 'C:/q', 'folder', 'red', 't'),                ('r', 'r', 'C:/r', 'folder', 'red', 't'); \
             INSERT INTO project_hosts(project_id, host_id, repo_path) VALUES \
               ('p', 'ssh:box', '/home/dev/p'), ('q', 'ssh:box', '/home/dev/q');",
        )
        .unwrap();
        for (what, sql) in [
            (
                "one repo path per project and host",
                "INSERT INTO project_hosts VALUES ('p', 'ssh:box', '/other')",
            ),
            (
                "the project must exist",
                "INSERT INTO project_hosts VALUES ('ghost', 'ssh:box', '/x')",
            ),
            (
                "the host must exist",
                "INSERT INTO project_hosts VALUES ('p', 'ghost', '/x')",
            ),
            (
                "a repo path is required",
                "INSERT INTO project_hosts(project_id, host_id) VALUES ('r', 'ssh:box')",
            ),
        ] {
            assert!(conn.execute(sql, []).is_err(), "{what}");
        }
        conn.execute("DELETE FROM projects WHERE id = 'p'", [])
            .unwrap();
        assert_eq!(number(&conn, "SELECT count(*) FROM project_hosts"), 1);
        conn.execute("DELETE FROM hosts WHERE id = 'ssh:box'", [])
            .unwrap();
        assert_eq!(number(&conn, "SELECT count(*) FROM project_hosts"), 0);
    }
}
