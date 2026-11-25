#![cfg(feature = "testing")]

use ac_core::db::Db;

fn has_environment(db: &Db) -> bool {
    db.conn()
        .prepare("PRAGMA table_info(db_connections)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .any(|name| name.unwrap() == "environment")
}

const SAVED: &str = r#"INSERT INTO db_connections
    (id,name,host,port,"database",username,sslmode,color,write_enabled,agent_access,created_at,last_used_at)
    VALUES ('old','Sales','fixture.invalid',12345,'sales','reader','disable','#b45309',1,1,'created','used');
    INSERT INTO db_query_history (id,connection_id,sql,source,started_at)
    VALUES ('query','old','SELECT 1','user','started');"#;

// S-DB-13
#[test]
fn migration_m17_keeps_connections() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("migration.db");
    {
        let old = Db::open_at_version(&path, 22);
        old.conn().execute_batch(SAVED).unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert!(
        has_environment(&db),
        "M17 must append the environment column"
    );
    let row: (String, String, bool, bool, String, String, String) = db.conn().query_row(
        "SELECT name, environment, write_enabled, agent_access, created_at, last_used_at, host FROM db_connections WHERE id='old'",
        [], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?,row.get(6)?)),
    ).unwrap();
    assert_eq!(
        row,
        (
            "Sales".into(),
            "none".into(),
            true,
            true,
            "created".into(),
            "used".into(),
            "fixture.invalid".into()
        )
    );
    assert_eq!(
        db.conn()
            .query_row(
                "SELECT sql FROM db_query_history WHERE id='query'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "SELECT 1"
    );
    drop(db);
    assert!(
        has_environment(&Db::open(&path).unwrap()),
        "migration must reopen safely"
    );
}

// S-DB-13
#[test]
fn environment_checked() {
    let db = Db::open_in_memory().unwrap();
    assert!(
        has_environment(&db),
        "environment must exist before testing its CHECK"
    );
    db.conn().execute_batch(SAVED).unwrap();
    for value in ["none", "dev", "staging", "prod"] {
        assert!(db
            .conn()
            .execute("UPDATE db_connections SET environment=?1", [value])
            .is_ok());
    }
    for value in [Some("production"), Some("PROD"), Some(""), None] {
        assert!(
            db.conn()
                .execute("UPDATE db_connections SET environment=?1", [value])
                .is_err(),
            "must reject {value:?}"
        );
    }
}
