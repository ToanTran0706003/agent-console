use std::net::TcpListener;
use std::sync::Arc;

use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::model::PROJECT_COLORS;
use ac_core::pgclient::model::{DbConnectionInput, DbErrorKind, DbSslMode, Password};
use ac_core::pgclient::secrets::{MemoryStore, SecretStore};
use ac_core::pgclient::PgClient;
use ac_core::Core;

fn store() -> (
    tokio::runtime::Runtime,
    Arc<Db>,
    Arc<MemoryStore>,
    Arc<PgClient>,
) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let secrets = Arc::new(MemoryStore::default());
    let pg = PgClient::new(db.clone(), secrets.clone(), rt.handle().clone());
    (rt, db, secrets, pg)
}

fn input(name: &str) -> DbConnectionInput {
    DbConnectionInput {
        id: None,
        name: name.into(),
        host: " 127.0.0.1 ".into(),
        port: 5432,
        database: "sales".into(),
        username: "analyst".into(),
        sslmode: DbSslMode::Disable,
        color: PROJECT_COLORS[0].into(),
        write_enabled: false,
        agent_access: false,
        password: None,
    }
}

// S-DB-1
#[test]
fn stores_and_lists_connections_without_connecting() {
    let (_rt, db, _, pg) = store();
    let zulu = pg.save(input(" Zulu ")).unwrap();
    let upper = pg.save(input("ALPHA")).unwrap();
    let lower = pg.save(input("alpha")).unwrap();
    db.conn()
        .execute(
            "UPDATE db_connections SET created_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
            [&lower.id],
        )
        .unwrap();
    let lower = pg.get(&lower.id).unwrap();

    assert_eq!(zulu.name, "Zulu");
    assert_eq!(zulu.host, "127.0.0.1");
    assert!(zulu.last_used_at.is_none());
    assert_eq!(pg.get(&zulu.id).unwrap(), zulu);
    assert_eq!(pg.list().unwrap(), vec![lower, upper, zulu]);
}

// S-DB-1
#[test]
fn saves_keeps_replaces_and_clears_passwords_without_exposing_them() {
    let (_rt, db, secrets, pg) = store();
    let original = "original-private-password";
    let replacement = "replacement-private-password";
    let mut draft = input("Sales");
    draft.password = Some(Password(original.into()));
    assert!(!format!("{draft:?}").contains(original));
    let saved = pg.save(draft.clone()).unwrap();
    assert!(saved.has_password);
    assert!(pg.list().unwrap()[0].has_password);
    assert_eq!(secrets.get(&saved.id).unwrap().as_deref(), Some(original));

    draft.id = Some(saved.id.clone());
    draft.password = None;
    assert!(pg.save(draft.clone()).unwrap().has_password);
    assert_eq!(secrets.get(&saved.id).unwrap().as_deref(), Some(original));

    draft.password = Some(Password(replacement.into()));
    assert!(pg.save(draft.clone()).unwrap().has_password);
    assert_eq!(
        secrets.get(&saved.id).unwrap().as_deref(),
        Some(replacement)
    );
    let db_dump: String = db.conn().query_row(
        "SELECT id || name || host || port || \"database\" || username || sslmode || color ||
         write_enabled || agent_access || created_at || coalesce(last_used_at, '') FROM db_connections",
        [],
        |row| row.get(0),
    ).unwrap();
    for password in [original, replacement] {
        assert!(!db_dump.contains(password));
        assert!(!serde_json::to_string(&pg.get(&saved.id).unwrap())
            .unwrap()
            .contains(password));
    }
    let password_columns: i64 = db
        .conn()
        .query_row(
            "SELECT count(*) FROM sqlite_schema AS s, pragma_table_info(s.name) AS c
         WHERE s.type = 'table' AND c.name LIKE '%password%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(password_columns, 0);

    draft.password = Some(Password(String::new()));
    assert!(!pg.save(draft).unwrap().has_password);
    assert!(!pg.get(&saved.id).unwrap().has_password);
    assert_eq!(secrets.get(&saved.id).unwrap(), None);
}

// S-DB-1
#[test]
fn rejects_unknown_ids_and_invalid_fields() {
    let (_rt, _, _, pg) = store();
    let mut draft = input("Sales");
    draft.id = Some("missing".into());
    assert_eq!(
        pg.save(draft.clone()).unwrap_err().kind,
        DbErrorKind::NotFound
    );
    assert_eq!(pg.get("missing").unwrap_err().kind, DbErrorKind::NotFound);
    assert_eq!(
        pg.delete("missing").unwrap_err().kind,
        DbErrorKind::NotFound
    );
    draft.id = None;
    for invalid in [
        DbConnectionInput {
            port: 0,
            ..draft.clone()
        },
        DbConnectionInput {
            name: "".into(),
            ..draft.clone()
        },
        DbConnectionInput {
            color: "unknown".into(),
            ..draft
        },
    ] {
        assert_eq!(pg.save(invalid).unwrap_err().kind, DbErrorKind::Invalid);
    }
    assert!(pg.list().unwrap().is_empty());
}

// S-DB-1
#[test]
fn deleting_a_connection_removes_its_password_and_history() {
    let (_rt, db, secrets, pg) = store();
    let mut draft = input("Sales");
    draft.password = Some(Password("secret".into()));
    let saved = pg.save(draft).unwrap();
    db.conn()
        .execute(
            "INSERT INTO db_query_history (id, connection_id, sql, source, started_at)
         VALUES ('query', ?1, 'SELECT 1', 'user', 'now')",
            [&saved.id],
        )
        .unwrap();

    pg.delete(&saved.id).unwrap();
    assert_eq!(secrets.get(&saved.id).unwrap(), None);
    assert!(pg.list().unwrap().is_empty());
    let count: i64 = db
        .conn()
        .query_row("SELECT count(*) FROM db_query_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

// S-DB-1
#[test]
fn testing_an_unreachable_connection_reports_connect_without_saving() {
    let (_core_rt, _, _, pg) = store();
    let caller_rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut draft = input("Offline");
    draft.port = listener.local_addr().unwrap().port();
    drop(listener);
    let error = caller_rt.block_on(pg.test(draft)).unwrap_err();
    assert_eq!(error.kind, DbErrorKind::Connect);
    assert!(
        error.message.starts_with("error connecting to server: "),
        "the cause is part of the message: {}",
        error.message
    );
    assert!(pg.list().unwrap().is_empty());
}

// S-DB-1
#[test]
fn core_opens_with_a_lazy_postgres_service() {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert!(core.pg.list().unwrap().is_empty());
    let saved = core.pg.save(input("Offline")).unwrap();
    assert!(saved.last_used_at.is_none());
    core.shutdown();
}
