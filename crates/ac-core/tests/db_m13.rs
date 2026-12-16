use ac_core::db::Db;
use rusqlite::{types::Value, Connection, Error, ErrorCode};

// Migration versions count list entries, not filenames (0016 and 0018 do not exist).
const THROUGH_0021: usize = 19;

fn seed(conn: &Connection) {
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
                 'keep worker', 'conversation-worker', 'worker', 'lead', 'before', 'later'),
                ('solo', 'p', 'ssh:box', 'Solo', 'triton', 'claude', 'chat', 'sleeping',
                 'keep solo', 'conversation-solo', NULL, NULL, 'before', 'later');",
    )
    .unwrap();
}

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

#[test]
fn migration_m13_keeps_rows() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let (mut hosts, sessions) = {
        let db = Db::open_at_version(&path, THROUGH_0021);
        let conn = db.conn();
        seed(&conn);
        (rows(&conn, "hosts", None), rows(&conn, "sessions", None))
    };
    for host in &mut hosts {
        host.extend([Value::Integer(0), Value::Integer(0)]);
    }
    for _ in 0..2 {
        let db = Db::open(&path).unwrap();
        let conn = db.conn();
        assert_eq!(rows(&conn, "hosts", None), hosts);
        assert_eq!(rows(&conn, "sessions", Some(sessions[0].len())), sessions);
        conn.execute(
            "INSERT OR REPLACE INTO host_boots(host_id, boot_id, read_at)
             VALUES ('ssh:box', 'boot-1', 'now')",
            [],
        )
        .unwrap();
        assert_constraint(
            conn.execute(
                "INSERT INTO host_boots VALUES ('missing', 'boot-2', 'now')",
                [],
            )
            .unwrap_err(),
        );
    }
}

#[test]
fn new_columns_default_off() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("defaults.db");
    {
        let old = Db::open_at_version(&path, THROUGH_0021);
        seed(&old.conn());
    }
    let db = Db::open(&path).unwrap();
    let conn = db.conn();
    conn.execute(
        "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at)
         VALUES ('new', 'p', 'ssh:box', 'New', 'triton', 'codex', 'chat', 'sleeping', 'now', 'now')", [],
    ).unwrap();
    let defaults: i64 = conn
        .query_row(
            "SELECT count(*) FROM sessions WHERE boot_id IS NULL AND lost_boot_id IS NULL
         AND lost_reason IS NULL AND lost_dismissed = 0 AND ram_limit_mb IS NULL
         AND cpu_limit_pct IS NULL AND team_ram_limit_mb IS NULL AND team_cpu_limit_pct IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(defaults, 4);
    assert_constraint(
        conn.execute("UPDATE sessions SET lost_dismissed = NULL", [])
            .unwrap_err(),
    );
}

#[test]
fn team_pending_cascades_with_lead() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    seed(&conn);
    assert_eq!(
        conn.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    conn.execute_batch(
        "INSERT INTO team_pending(id, lead_id, kind, worker_id, ord, payload, created_at) VALUES
         ('w', 'lead', 'worker', 'worker', 0, '{\"task\":\"keep\"}', 'now'),
         ('m', 'lead', 'message', NULL, 1, '{\"text\":\"keep\"}', 'now'),
         ('other', 'solo', 'message', NULL, 0, '{}', 'now');",
    )
    .unwrap();
    for (lead, kind, worker) in [
        ("lead", "unknown", None),
        ("missing", "message", None),
        ("lead", "worker", Some("missing")),
    ] {
        assert_constraint(
            conn.execute(
                "INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at) VALUES ('bad', ?1, ?2, ?3, 0, '{}', 'now')",
                rusqlite::params![lead, kind, worker],
            )
            .unwrap_err(),
        );
    }
    conn.execute("DELETE FROM sessions WHERE id = 'worker'", [])
        .unwrap();
    assert_eq!(rows(&conn, "team_pending", None).len(), 3);
    assert!(conn
        .query_row(
            "SELECT worker_id IS NULL FROM team_pending WHERE id='w'",
            [],
            |r| r.get::<_, bool>(0)
        )
        .unwrap());
    conn.execute("DELETE FROM sessions WHERE id = 'lead'", [])
        .unwrap();
    let remaining = rows(&conn, "team_pending", None);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0][0], Value::Text("other".into()));
    conn.execute("DELETE FROM sessions WHERE id = 'solo'", [])
        .unwrap();
    conn.execute(
        "INSERT INTO host_boots VALUES ('ssh:box', 'boot', 'now')",
        [],
    )
    .unwrap();
    conn.execute("DELETE FROM hosts WHERE id = 'ssh:box'", [])
        .unwrap();
    assert!(rows(&conn, "team_pending", None).is_empty());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM host_boots", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

// S-UB-5
#[test]
fn team_pending_worker_link_upgrade_keeps_rows() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("worker-link.db");
    let before = {
        let db = Db::open_at_version(&path, THROUGH_0021 + 1);
        let conn = db.conn();
        seed(&conn);
        conn.execute_batch("INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at) VALUES ('w','lead','worker','worker',7,'{\"task\":\"keep\"}','before');").unwrap();
        rows(&conn, "team_pending", Some(7))
    };
    for _ in 0..2 {
        let db = Db::open(&path).unwrap();
        assert!(db
            .conn()
            .query_row(
                "SELECT owner IS NULL AND claimed_at IS NULL FROM team_pending WHERE id='w'",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        assert_eq!(rows(&db.conn(), "team_pending", Some(7)), before);
    }
    let db = Db::open(&path).unwrap();
    let conn = db.conn();
    conn.execute("DELETE FROM sessions WHERE id='worker'", [])
        .unwrap();
    let saved = rows(&conn, "team_pending", Some(7));
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0][3], Value::Null);
    assert_eq!(saved[0][5], before[0][5]);
}

#[test]
fn lost_reason_check_rejects_unknown() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    seed(&conn);
    for reason in [
        Some("host_rebooted"),
        Some("wsl_restarted"),
        Some("wsl_stopped"),
        Some("app_stopped"),
        None,
    ] {
        conn.execute("UPDATE sessions SET lost_reason = ?1", [reason])
            .unwrap();
    }
    for reason in ["unknown", "", "HOST_REBOOTED", "host_rebooted "] {
        assert_constraint(
            conn.execute("UPDATE sessions SET lost_reason = ?1", [reason])
                .unwrap_err(),
        );
    }
}
