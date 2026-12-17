#![cfg(feature = "testing")]

use std::path::{Path, PathBuf};

use ac_core::db::Db;
use rusqlite::{ffi, types::Value, Connection};

// Migration file numbers skip 0016 and 0018.
const THROUGH_0033: usize = 31;
const THROUGH_0034: usize = 32;
const THROUGH_0038: usize = 36;

const SAVED: &str = r#"
    INSERT INTO projects(rowid,id,name,root_path,kind,color,hidden,sort,config_json,created_at) VALUES
      (10,'folder','Folder','C:/folder','folder','red',0,7,'{}','t'),
      (30,'group','Group','C:/group','group','blue',1,3,'{"ticket_pattern":"DEMO-[0-9]+"}','t'),
      (50,'local','Local','C:/local','repo','green',0,5,'{}','t');
    INSERT INTO repos(rowid,id,project_id,name,path,default_branch) VALUES
      (20,'a','group','Group A','C:/group/a','main'),
      (40,'b','group','Group B','C:/group/b','develop'),
      (60,'local','local','Local','C:/local','main');
    INSERT INTO hosts(id,kind,name) VALUES
      ('local','local','PC'), ('ssh:old','ssh','Old'), ('ssh:new','ssh','New');
    INSERT INTO repo_hosts(repo_id,host_id,repo_path) VALUES
      ('a','ssh:old','/srv/repo'), ('a','ssh:new','/srv/repo'), ('b','ssh:old','/srv/repo');
    INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,base_commit,remote_repo_path) VALUES
      ('shared','a','C:/trees/shared','shared','main','t','abc',NULL),
      ('remote','b','/srv/trees/remote','remote','develop','t','def','/srv/repo');
    INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES
      ('old','group','shared','ssh:old','Old','triton','claude','chat','sleeping','t','t'),
      ('local','group','shared','local','Local','otter','codex','terminal','sleeping','t','t'),
      ('remote','group','remote','ssh:new','Remote','otter','codex','terminal','disconnected','t','t');
    INSERT INTO settings(key,value_json) VALUES ('onboarding_done','true'), ('fixture','{"value":42}');
    INSERT INTO ledger_drafts(id,session_id,project_id,ticket,body_md,status,created_at)
      VALUES ('draft','old','group','DEMO-42','Draft','draft','t');
    INSERT INTO meetings(id,project_id,repo_path,problem,state,round_limit,handoff_session_id,created_at,updated_at)
      VALUES ('meeting','group','C:/group/a','Problem','ready',1,'old','t','t');
    INSERT INTO deletion_journal(id,session_id,delete_branch,stage,worktree_path,identity,registration,local_files,error) VALUES
      ('pending','old',1,'Checked','C:/trees/shared','{}',NULL,'[]','fixture error'),
      ('done','removed',0,'RowsRemoved','/srv/trees/done','{}','{}','[]',NULL);
"#;

const ROOTLESS: &str = "
    INSERT INTO projects(id,name,root_path,kind,color,created_at)
      VALUES ('rootless','Rootless',NULL,'group','red','t');
    INSERT INTO repos(id,project_id,name,path,default_branch) VALUES
      ('remote-a','rootless','Remote A',NULL,'main'),
      ('remote-b','rootless','Remote B',NULL,'main');
";

fn populated_0033(path: &Path) -> Db {
    let db = Db::open_at_version(path, THROUGH_0033);
    db.conn().execute_batch(SAVED).unwrap();
    db
}

fn version(conn: &Connection) -> usize {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn rows(conn: &Connection, sql: &str) -> Vec<Vec<Value>> {
    let mut stmt = conn.prepare(sql).unwrap();
    let columns = stmt.column_count();
    stmt.query_map([], |row| {
        (0..columns).map(|column| row.get(column)).collect()
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

fn saved_rows(conn: &Connection, rowid: bool) -> Vec<(&'static str, Vec<Vec<Value>>)> {
    [
        "projects",
        "repos",
        "hosts",
        "repo_hosts",
        "worktrees",
        "sessions",
        "settings",
        "ledger_drafts",
        "meetings",
        "deletion_journal",
        "lifetime_counters",
    ]
    .into_iter()
    .map(|table| {
        let rowid = if rowid { "rowid, " } else { "" };
        let columns = if table == "deletion_journal" {
            "id,session_id,delete_branch,stage,worktree_path,identity,registration,local_files,error"
        } else {
            "*"
        };
        (
            table,
            rows(
                conn,
                &format!("SELECT {rowid}{columns} FROM {table} ORDER BY rowid"),
            ),
        )
    })
    .collect()
}

fn schema(conn: &Connection) -> Vec<(String, String, String, Option<String>)> {
    conn.prepare("SELECT type,name,tbl_name,sql FROM sqlite_master ORDER BY type,name")
        .unwrap()
        .query_map([], |row| {
            let sql = row.get::<_, Option<String>>(3)?.map(|sql| {
                sql.replace("\"projects\"", "projects")
                    .replace("\"repos\"", "repos")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, sql))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn pre_0034_backup(dir: &Path) -> PathBuf {
    let copies: Vec<_> = std::fs::read_dir(dir.join("db-backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);
    assert!(copies[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("agent-console-v31-"));
    copies.into_iter().next().unwrap()
}

#[test]
fn v33_preserves_local_and_mixed_rows() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let before = saved_rows(&populated_0033(&path).conn(), true);

    let db = Db::open(&path).unwrap();
    let conn = db.conn();
    assert_eq!(saved_rows(&conn, true), before);
    let rootless = conn.execute_batch(ROOTLESS);
    assert!(
        rootless.is_ok(),
        "NULL local paths must be accepted: {rootless:?}"
    );
    assert_eq!(version(&conn), THROUGH_0038);
    assert_eq!(
        rows(
            &conn,
            "SELECT DISTINCT archive_attempt,archive_error,waived_attempt FROM deletion_journal"
        ),
        vec![vec![Value::Integer(0), Value::Null, Value::Null]]
    );
    assert_eq!(
        rows(&conn, "SELECT count(*) FROM repos WHERE path IS NULL"),
        vec![vec![Value::Integer(2)]]
    );
    assert!(rows(&conn, "PRAGMA foreign_key_check").is_empty());
    assert_eq!(
        rows(&conn, "PRAGMA foreign_keys"),
        vec![vec![Value::Integer(1)]]
    );

    let duplicate = conn
        .execute(
            "INSERT INTO repos VALUES ('dup','group','Duplicate','C:/group/a','main')",
            [],
        )
        .unwrap_err();
    assert!(
        matches!(duplicate, rusqlite::Error::SqliteFailure(error, _) if error.extended_code == ffi::SQLITE_CONSTRAINT_UNIQUE)
    );

    conn.execute("DELETE FROM projects WHERE id='group'", [])
        .unwrap();
    for table in ["repo_hosts", "worktrees", "sessions", "ledger_drafts"] {
        assert!(
            rows(&conn, &format!("SELECT * FROM {table}")).is_empty(),
            "cascade left rows in {table}"
        );
    }
    assert_eq!(
        rows(
            &conn,
            "SELECT project_id,handoff_session_id,rev FROM meetings"
        ),
        vec![vec![Value::Null, Value::Null, Value::Integer(2)]]
    );
    assert!(rows(&conn, "PRAGMA foreign_key_check").is_empty());
}

#[test]
fn fresh_and_upgraded_schemas_match_with_only_local_paths_relaxed() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let mut expected = schema(&Db::open_at_version(&path, THROUGH_0033).conn());
    for (_, name, _, sql) in &mut expected {
        let column = match name.as_str() {
            "projects" => "root_path",
            "repos" => "path",
            _ => continue,
        };
        let sql = sql.as_mut().unwrap();
        *sql = sql.replace(
            &format!("{column} TEXT NOT NULL"),
            &format!("{column} TEXT"),
        );
    }
    let upgraded = Db::open_at_version(&path, THROUGH_0034);
    let fresh = Db::open_at_version(&dir.path().join("fresh.db"), THROUGH_0034);
    let upgraded_schema = schema(&upgraded.conn());
    assert_eq!(upgraded_schema, schema(&fresh.conn()));
    assert_eq!(upgraded_schema.len(), expected.len());
    for (actual, expected) in upgraded_schema.iter().zip(&expected) {
        assert_eq!(actual, expected);
    }
}

#[test]
fn failed_0034_rolls_back_and_names_the_backup() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let (before, old_schema) = {
        let db = populated_0033(&path);
        let conn = db.conn();
        // Force the second replacement table creation to fail after migration DDL has run.
        conn.execute("CREATE TABLE repos_new (marker TEXT)", [])
            .unwrap();
        (saved_rows(&conn, true), schema(&conn))
    };

    let error = Db::open(&path).err().expect("0034 must fail").to_string();
    assert!(error.contains("table repos_new already exists"), "{error}");
    let backup = pre_0034_backup(dir.path());
    assert!(
        error.contains(backup.file_name().unwrap().to_str().unwrap()),
        "{error}"
    );
    let conn = Connection::open(&path).unwrap();
    assert_eq!(version(&conn), THROUGH_0033);
    assert_eq!(schema(&conn), old_schema);
    assert_eq!(saved_rows(&conn, true), before);
    assert!(rows(&conn, "PRAGMA foreign_key_check").is_empty());
}

#[test]
fn pre_0034_backup_restores_on_a_copy() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    let (before, old_schema) = {
        let db = populated_0033(&path);
        let conn = db.conn();
        // VACUUM INTO can renumber rowids. The database upgrade itself must preserve them.
        (saved_rows(&conn, false), schema(&conn))
    };
    {
        let upgraded = Db::open(&path).unwrap();
        upgraded.conn().execute_batch(ROOTLESS).unwrap();
    }

    let restored = dir.path().join("restored.db");
    std::fs::copy(pre_0034_backup(dir.path()), &restored).unwrap();
    assert_eq!(version(&Connection::open(&restored).unwrap()), THROUGH_0033);
    let old = Db::open_at_version(&restored, THROUGH_0033);
    let conn = old.conn();
    assert_eq!(schema(&conn), old_schema);
    assert_eq!(saved_rows(&conn, false), before);
    assert!(rows(&conn, "PRAGMA foreign_key_check").is_empty());
}
