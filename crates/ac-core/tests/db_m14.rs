use ac_core::db::Db;
use rusqlite::{types::Value, Connection, Error, ErrorCode};

// Migration versions count list entries, not filenames (0016 and 0018 do not exist).
const THROUGH_0022: usize = 20;

fn rows(conn: &Connection, table: &str, width: Option<usize>) -> Vec<Vec<Value>> {
    let mut statement = conn
        .prepare(&format!("SELECT * FROM {table} ORDER BY id"))
        .unwrap();
    let width = width.unwrap_or(statement.column_count());
    statement
        .query_map([], |row| (0..width).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn assert_constraint(error: Error) {
    assert!(
        matches!(
            error,
            Error::SqliteFailure(ref failure, _) if failure.code == ErrorCode::ConstraintViolation
        ),
        "expected a constraint violation, got {error:?}"
    );
}

// S-OPS-6
#[test]
fn migration_m14_keeps_rows() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let (mut hosts, sessions) = {
        let db = Db::open_at_version(&path, THROUGH_0022);
        let conn = db.conn();
        conn.execute_batch(
            "INSERT INTO hosts(id, kind, name, target, work_root, enabled)
             VALUES ('ssh:box', 'ssh', 'Box', 'box', '/srv/work', 0);
             INSERT INTO projects(id, name, root_path, kind, color, created_at)
             VALUES ('p', 'Project', 'C:/p', 'folder', 'red', 'before');
             INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state,
                                  note, agent_ref, team_role, team_lead_id, created_at, updated_at)
             VALUES ('lead', 'p', 'ssh:box', 'Lead', 'triton', 'claude', 'terminal', 'sleeping',
                     'keep lead', 'conversation-lead', 'lead', NULL, 'before', 'later'),
                    ('worker', 'p', 'ssh:box', 'Worker', 'triton', 'codex', 'terminal', 'sleeping',
                     'keep worker', 'conversation-worker', 'worker', 'lead', 'before', 'later');",
        )
        .unwrap();
        (rows(&conn, "hosts", None), rows(&conn, "sessions", None))
    };
    for host in &mut hosts {
        host.extend([Value::Integer(0), Value::Integer(0)]);
    }
    for id in ["first", "second"] {
        let db = Db::open(&path).unwrap();
        let conn = db.conn();
        assert_eq!(rows(&conn, "hosts", None), hosts);
        assert_eq!(rows(&conn, "sessions", Some(sessions[0].len())), sessions);
        conn.execute(
            "INSERT INTO backups(id, host_id, host_name, kind, reason, path, created_at)
             VALUES (?1, 'ssh:box', 'Box', 'work', 'manual', 'C:/backups/work', 'now')",
            [id],
        )
        .unwrap();
        assert_eq!(
            rows(&conn, "backups", None).len(),
            if id == "first" { 1 } else { 2 }
        );
    }
}

// S-OPS-6
#[test]
fn backup_survives_host_removal() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    assert_eq!(
        conn.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    conn.execute_batch(
        "INSERT INTO hosts(id, kind, name) VALUES ('ssh:box', 'ssh', 'Box');
         INSERT INTO backups(id, host_id, host_name, kind, reason, path, created_at)
         VALUES ('b', 'ssh:box', 'Box', 'work', 'manual', 'C:/backups/work', 'now');",
    )
    .unwrap();
    conn.execute("DELETE FROM hosts WHERE id = 'ssh:box'", [])
        .unwrap();
    let backup: (Option<String>, String) = conn
        .query_row(
            "SELECT host_id, host_name FROM backups WHERE id = 'b'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(backup, (None, "Box".into()));
    assert_eq!(rows(&conn, "backups", None).len(), 1);
}

// S-OPS-6
#[test]
fn backup_kind_and_reason_checked() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    for kind in ["work", "distro"] {
        for reason in ["manual", "before_stop", "before_reboot", "before_cleanup"] {
            conn.execute(
                "INSERT INTO backups(id, host_name, kind, reason, path, created_at)
                 VALUES (?1, 'Box', ?2, ?3, 'C:/backups/item', 'now')",
                rusqlite::params![format!("{kind}-{reason}"), kind, reason],
            )
            .unwrap();
        }
    }
    for (kind, reason) in [("vm", "manual"), ("work", "auto")] {
        assert_constraint(
            conn.execute(
                "INSERT INTO backups(id, host_name, kind, reason, path, created_at)
                 VALUES ('bad', 'Box', ?1, ?2, 'C:/backups/item', 'now')",
                [kind, reason],
            )
            .unwrap_err(),
        );
    }
    let defaults: i64 = conn
        .query_row(
            "SELECT count(*) FROM backups WHERE bytes = 0 AND complete = 0 AND manifest = '[]'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(defaults, 8);
    assert_eq!(rows(&conn, "backups", None).len(), 8);
}
