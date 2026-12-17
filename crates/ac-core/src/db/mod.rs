pub(crate) mod agent_switch;
pub(crate) mod backup;
pub mod meeting;
pub(crate) mod sessions;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::{CoreError, Result};

/// The SQLite database: one connection behind a mutex, shared by every service.
#[derive(Clone)]
pub struct Db(
    Arc<Mutex<Connection>>,
    Arc<Mutex<HostOperations>>,
    pub(crate) Arc<Mutex<crate::hosts::watchdog::Reports>>,
);

type HostOperations = HashMap<String, Weak<Mutex<()>>>;

impl Db {
    /// Opens (creating it if needed) the database file and brings the schema up to date.
    pub fn open(path: &Path) -> Result<Db> {
        Db::init(Connection::open(path)?, Some(path))
    }

    pub fn open_in_memory() -> Result<Db> {
        Db::init(Connection::open_in_memory()?, None)
    }

    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn open_at_version(path: &Path, version: usize) -> Db {
        let mut conn = Connection::open(path).unwrap();
        migrations().to_version(&mut conn, version).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        Db(Arc::new(Mutex::new(conn)), Arc::default(), Arc::default())
    }

    /// `path` is the database file, `None` in memory: only a file is backed up before a schema change (S-HD-1).
    fn init(mut conn: Connection, path: Option<&Path>) -> Result<Db> {
        // S-RS-9: a new database gives free pages back in steps. Set before WAL, which writes the file's header; after
        // that only a VACUUM can change it (the first Compact of an older database does).
        if conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? == 0 {
            conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;")?;
        }
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;",
        )?;
        migrate(&mut conn, path)?;
        // System default is a virtual row. ON DELETE SET NULL preserves legacy sessions.
        let tx = conn.transaction()?;
        // A pre-existing installation must not look like a first run after its legacy default row disappears.
        tx.execute("INSERT INTO settings(key, value_json) SELECT 'onboarding_done', 'true' WHERE EXISTS(SELECT 1 FROM accounts WHERE config_dir IS NULL) ON CONFLICT(key) DO UPDATE SET value_json = 'true'", [])?;
        tx.execute("DELETE FROM accounts WHERE config_dir IS NULL", [])?;
        tx.commit()?;
        Ok(Db(
            Arc::new(Mutex::new(conn)),
            Arc::default(),
            Arc::default(),
        ))
    }

    /// The connection. Keep the guard short-lived: every service shares it.
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs between two steps of long work (S-RS-9): lets a waiting thread take the connection, then writes the
    /// step's log back into the file in a hold of its own, so SQLite's automatic checkpoint never runs inside a step.
    /// The pauses are there because std's `Mutex` is not fair: a loop that locks again at once could keep the
    /// connection for the whole run.
    pub(crate) fn between_steps(&self) -> Result<()> {
        let pause = std::time::Duration::from_millis(1);
        std::thread::sleep(pause);
        self.conn()
            .execute_batch("PRAGMA wal_checkpoint(PASSIVE);")?;
        std::thread::sleep(pause);
        Ok(())
    }

    /// Serialize host updates with launch registration. Acquire before any connection guard.
    pub(crate) fn host_operation(&self, id: &str) -> Arc<Mutex<()>> {
        let mut operations = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        operations.retain(|_, operation| operation.strong_count() > 0);
        if let Some(operation) = operations.get(id).and_then(Weak::upgrade) {
            return operation;
        }
        let operation = Arc::new(Mutex::new(()));
        operations.insert(id.into(), Arc::downgrade(&operation));
        operation
    }
}

/// Brings the schema to the latest version, with foreign keys off while the migrations run and on again after.
///
/// SQLite ignores `PRAGMA foreign_keys` inside a transaction, and every migration runs in one. Changing a table that
/// others refer to (`hosts` in 0019: its `kind` CHECK) means dropping and recreating it, which is only safe with
/// foreign keys off (sqlite.org/lang_altertable.html, "Making Other Kinds Of Table Schema Changes"; the
/// `rusqlite_migration` docs advise the same). So a migration that deletes rows must delete their children itself:
/// `ON DELETE` actions do not fire here.
///
/// S-HD-1: a file database that already has a schema (`user_version` > 0) and has migrations pending is copied first;
/// when the copy fails nothing is migrated, and when a migration fails the error names the copy.
fn migrate(conn: &mut Connection, path: Option<&Path>) -> Result<()> {
    let from: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let pending = migrations()
        .pending_migrations(conn)
        .map_err(|e| CoreError::Invalid(format!("database migration failed: {e}")))?;
    let copy = match path {
        Some(path) if from > 0 && pending > 0 => {
            Some(backup::backup_before_migration(conn, path, from as usize)?)
        }
        _ => None,
    };
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let migrated = migrations().to_latest(conn).map_err(|e| {
        let saved = copy
            .as_ref()
            .map(|p| format!(" The data as it was is in {}.", p.display()))
            .unwrap_or_default();
        match e {
            rusqlite_migration::Error::RusqliteError { err, .. } if saved.is_empty() => {
                CoreError::Db(err)
            }
            other => CoreError::Invalid(format!("database migration failed: {other}.{saved}")),
        }
    });
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    migrated?;
    if let Some(copy) = &copy {
        if let Some(dir) = copy.parent() {
            if let Err(error) = backup::prune_backups(dir, backup::KEEP) {
                tracing::warn!(%error, "old database backups could not be removed");
            }
        }
    }
    Ok(())
}

fn migrations() -> Migrations<'static> {
    // Append only. The schema version is the POSITION of an entry in this vec, not the number in its file name (there
    // is no 0016 and no 0018): a database that has run N entries is at version N. A later migration (for example the
    // former 0018 of rust/db-r3-tools) goes AFTER 0019, at the end, with the next free number; put before it, it would
    // be skipped by every database that already ran 0019, and 0019 would run again.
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
        M::up(include_str!("migrations/0020_meeting.sql")),
        M::up(include_str!("migrations/0021_repo_hosts.sql")),
        M::up(include_str!("migrations/0022_ubuntu_hosts.sql")),
        M::up(include_str!("migrations/0023_team_pending_worker_link.sql")),
        M::up(include_str!("migrations/0024_host_ops.sql")),
        M::up(include_str!("migrations/0025_db_environment.sql")),
        M::up(include_str!("migrations/0026_agent_switch.sql")),
        M::up(include_str!("migrations/0027_open_tabs.sql")),
        M::up(include_str!("migrations/0028_open_tabs_pinned.sql")),
        M::up(include_str!("migrations/0029_workspace_tabs.sql")),
        M::up(include_str!("migrations/0030_terminal_tabs.sql")),
        M::up(include_str!("migrations/0031_deletion_journal.sql")),
        M::up(include_str!("migrations/0032_delivery.sql")),
        M::up(include_str!("migrations/0033_ssh_endpoints.sql")),
        M::up(include_str!("migrations/0034_optional_local_paths.sql")),
        M::up(include_str!("migrations/0035_archive_waiver.sql")),
        M::up(include_str!("migrations/0036_composer_drafts.sql")),
        M::up(include_str!("migrations/0037_project_removal.sql")),
        M::up(include_str!("migrations/0038_delete_branch_proof.sql")),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many entries of `migrations()` end with `0017_team.sql` (0001 to 0015 and 0017: there is no 0016).
    const THROUGH_0017: usize = 16;
    const THROUGH_0019: usize = 17;

    // S-MEET-12
    #[test]
    fn migration_meeting_on_db_at_previous_head() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        let old_hosts = {
            let mut conn = Connection::open(&path).unwrap();
            migrations().to_version(&mut conn, THROUGH_0019).unwrap();
            conn.execute_batch(
                "INSERT INTO hosts(id, kind, name) VALUES ('ssh:fixture', 'ssh', 'Fixture');
                 INSERT INTO projects(id, name, root_path, kind, color, created_at)
                    VALUES ('p', 'Fixture', 'C:/fixture', 'folder', 'red', 't');
                 INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at)
                    VALUES ('s', 'p', 'ssh:fixture', 'Fixture', 'triton', 'claude', 'chat', 'sleeping', 't', 't');",
            ).unwrap();
            host_rows(&conn)
        };
        let db = Db::open(&path).unwrap();
        let conn = db.conn();
        assert_eq!(host_rows(&conn), old_hosts);
        let session: (String, String, String) = conn
            .query_row("SELECT id, project_id, host_id FROM sessions", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();
        assert_eq!(session, ("s".into(), "p".into(), "ssh:fixture".into()));
        for table in [
            "meetings",
            "meeting_peers",
            "meeting_turns",
            "meeting_messages",
            "meeting_attachments",
        ] {
            assert_eq!(number(&conn, &format!("SELECT count(*) FROM {table}")), 0);
        }
        assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
    }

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

    /// The pre-existing schema that migration 0019 must preserve.
    fn schema_but_hosts(conn: &Connection) -> Vec<(String, String, Option<String>)> {
        let mut stmt = conn
            .prepare(
                "SELECT type, name, sql FROM sqlite_master \
                 WHERE tbl_name NOT IN ('hosts', 'project_hosts', 'meetings', 'meeting_peers',
                     'meeting_turns', 'meeting_messages', 'meeting_attachments') ORDER BY type, name",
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

    // S-VM-8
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

        conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        migrations().to_version(&mut conn, THROUGH_0019).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();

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

    // S-VM-10
    #[test]
    fn remote_repo_paths_migrate_only_unambiguous_mappings() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        {
            let db = Db::open_at_version(&path, THROUGH_0019 + 1);
            db.conn()
                .execute_batch(
                    "INSERT INTO hosts(id, kind, name) VALUES ('ssh:box', 'ssh', 'box');
                 INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES
                    ('single', 'Single', 'C:/single', 'repo', 'red', 't'),
                    ('group', 'Group', 'C:/group', 'group', 'blue', 't');
                 INSERT INTO repos(id, project_id, name, path, default_branch) VALUES
                    ('a', 'single', 'a', 'C:/single', 'main'),
                    ('b', 'group', 'b', 'C:/group/b', 'main'),
                    ('c', 'group', 'c', 'C:/group/c', 'main');
                 INSERT INTO project_hosts VALUES
                    ('single', 'ssh:box', '/repo/a'), ('group', 'ssh:box', '/unknown');
                 INSERT INTO worktrees(id, repo_id, path, branch, base_ref, created_at) VALUES
                    ('old', 'a', 'C:/local', 'test', 'main', 't');",
                )
                .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let conn = db.conn();
        let inherited: String = conn
            .query_row(
                "SELECT repo_path FROM repo_hosts WHERE repo_id = 'a' AND host_id = 'ssh:box'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(inherited, "/repo/a");
        assert_eq!(number(&conn, "SELECT count(*) FROM repo_hosts"), 1);
        conn.execute_batch(
            "INSERT INTO repo_hosts VALUES ('b', 'ssh:box', '/repo/b'), ('c', 'ssh:box', '/repo/c');",
        ).unwrap();
        assert_eq!(number(&conn, "SELECT count(*) FROM repo_hosts"), 3);
        assert_eq!(
            number(
                &conn,
                "SELECT count(*) FROM worktrees WHERE remote_repo_path IS NULL"
            ),
            1
        );
        conn.execute("DELETE FROM repos WHERE id = 'b'", [])
            .unwrap();
        assert_eq!(number(&conn, "SELECT count(*) FROM repo_hosts"), 2);
    }

    // `project_hosts` was the schema introduced by the migration for M11-T14.
    #[test]
    fn project_hosts_follow_their_project_and_host() {
        let dir = crate::testing::temp_dir();
        let db = Db::open_at_version(&dir.path().join("agent-console.db"), THROUGH_0019);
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

    // The rebuild moves no session, so a database that already holds a session of a host that is gone (written by a
    // tool, or before foreign keys were enforced) is not made worse by it, and refusing to open would lock the user out
    // of every other session: the migration does not run `foreign_key_check`.
    #[test]
    fn migration_opens_a_database_that_already_has_an_orphaned_session() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrations().to_version(&mut conn, THROUGH_0017).unwrap();
        conn.execute_batch(
            "INSERT INTO hosts(id, kind, name) VALUES ('local', 'local', 'PC'); \
             INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't'); \
             INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) VALUES \
               ('ok', 'p', 'local', 'a', 'triton', 'claude', 'chat', 'sleeping', 't', 't'), \
               ('orphan', 'p', 'gone', 'b', 'triton', 'claude', 'chat', 'sleeping', 't', 't');",
        )
        .unwrap();

        migrate(&mut conn, None).unwrap();

        assert_eq!(number(&conn, "SELECT count(*) FROM sessions"), 2);
        assert_eq!(number(&conn, "SELECT count(*) FROM hosts"), 1);
        assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
    }

    // The path the installed app takes: a file at 0017 opened through `Db::open` (WAL, migrations, foreign keys), twice.
    #[test]
    fn db_open_upgrades_a_file_at_0017_and_reopens_it_unchanged() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            migrations().to_version(&mut conn, THROUGH_0017).unwrap();
            conn.execute_batch(
                "INSERT INTO hosts(id, kind, name, distro, enabled) VALUES \
                   ('local', 'local', 'PC', NULL, 1), ('wsl:Ubuntu', 'wsl', 'Ubuntu', 'Ubuntu', 0); \
                 INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't'); \
                 INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) VALUES \
                   ('s1', 'p', 'local', 'a', 'triton', 'claude', 'chat', 'sleeping', 't', 't'), \
                   ('s2', 'p', 'wsl:Ubuntu', 'b', 'triton', 'claude', 'chat', 'sleeping', 't', 't');",
            )
            .unwrap();
        }
        for _ in 0..2 {
            let db = Db::open(&path).unwrap();
            let conn = db.conn();
            assert_eq!(migrations().pending_migrations(&conn), Ok(0));
            let original: Vec<HostRow> = host_rows(&conn)
                .into_iter()
                .filter(|row| row.0 != "ssh:box")
                .collect();
            assert_eq!(
                original,
                [
                    ("local".into(), "local".into(), "PC".into(), None, true),
                    (
                        "wsl:Ubuntu".into(),
                        "wsl".into(),
                        "Ubuntu".into(),
                        Some("Ubuntu".into()),
                        false
                    ),
                ]
            );
            let on_ubuntu =
                "SELECT count(*) FROM sessions WHERE id = 's2' AND host_id = 'wsl:Ubuntu'";
            assert_eq!(number(&conn, on_ubuntu), 1);
            assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
            assert_eq!(
                number(&conn, "SELECT count(*) FROM pragma_foreign_key_check"),
                0
            );
            // what the app writes next lands in the rebuilt table and survives the next open
            conn.execute(
                "INSERT OR IGNORE INTO hosts(id, kind, name, target, work_root) VALUES ('ssh:box', 'ssh', 'box', 'box', '/srv/w')",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let box_row = "SELECT count(*) FROM hosts WHERE id = 'ssh:box' AND work_root = '/srv/w'";
        assert_eq!(number(&db.conn(), box_row), 1);
    }
}

#[cfg(test)]
mod newer_database {
    use super::*;

    // S-HD-1: what an older build does with a database a newer one wrote (M28-T06: a downgrade past 0029). It refuses
    // it with an error, which the window shows as its start-up error, and changes nothing: no migration, no copy.
    #[test]
    fn a_database_from_a_newer_app_is_refused_and_left_as_it_is() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("agent-console.db");
        drop(Db::open(&path).unwrap());
        let newer = migrations()
            .pending_migrations(&Connection::open_in_memory().unwrap())
            .unwrap()
            + 1;
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", newer)
            .unwrap();
        let refused = Db::open(&path)
            .err()
            .expect("an older app must refuse a newer database");
        assert!(
            refused.to_string().contains("database migration failed"),
            "{refused}"
        );
        let conn = Connection::open(&path).unwrap();
        let version: i32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, newer);
        assert!(!dir.path().join(backup::DIR).exists(), "nothing was copied");
    }
}
