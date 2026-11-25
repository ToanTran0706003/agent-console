#![cfg(feature = "testing")]

use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::db::Db;
use ac_core::pgclient::model::{
    DbConnection, DbConnectionStatus, DbEnvironment, DbErrorKind, DbRoleCheck, Password,
};
use ac_core::pgclient::secrets::{MemoryStore, SecretStore};
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use ac_core::pgclient::PgClient;
use tokio_postgres::Client;

fn service() -> (Arc<Db>, Arc<MemoryStore>, Arc<PgClient>) {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let secrets = Arc::new(MemoryStore::default());
    let pg = PgClient::new(
        db.clone(),
        secrets.clone(),
        tokio::runtime::Handle::current(),
    );
    (db, secrets, pg)
}

async fn prod(
    cluster: &TestCluster,
    database: &str,
    write: bool,
) -> (Arc<PgClient>, DbConnection, Client) {
    cluster
        .client("postgres")
        .await
        .batch_execute(&format!("CREATE DATABASE {database}"))
        .await
        .unwrap();
    let admin = cluster.client(database).await;
    admin
        .batch_execute("CREATE TABLE t(a int); INSERT INTO t VALUES(1); CREATE SEQUENCE probe")
        .await
        .unwrap();
    let (_, _, pg) = service();
    let mut input = cluster.input(database);
    input.environment = DbEnvironment::Prod;
    input.write_enabled = write;
    let saved = pg.save(input, false).await.unwrap().connection;
    (pg, saved, admin)
}

async fn unchanged(admin: &Client) {
    let row = admin
        .query_one("SELECT (SELECT a FROM t), is_called FROM probe", &[])
        .await
        .unwrap();
    assert_eq!(row.get::<_, i32>(0), 1);
    assert!(
        !row.get::<_, bool>(1),
        "even the first SELECT nextval must not run"
    );
}

// S-DB-13
#[tokio::test]
async fn prod_write_without_typed_name_refused_before_any_statement() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN; never skip DB safety");
    let (pg, saved, admin) = prod(&cluster, "m17_prod_missing", true).await;
    let outcome = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "SELECT nextval('probe'); UPDATE t SET a=2",
            None,
            None,
        )
        .await;
    assert!(
        matches!(outcome, Err(ref e) if e.kind == DbErrorKind::ProdConfirm),
        "must refuse before any statement: {outcome:?}"
    );
    unchanged(&admin).await;
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn prod_write_with_wrong_name_refused() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (pg, saved, admin) = prod(&cluster, "m17_prod_wrong", true).await;
    for name in [
        "wrong".to_string(),
        format!("{} ", saved.database),
        saved.database.to_uppercase(),
    ] {
        let outcome = pg
            .run(
                "prod",
                &saved.id,
                &saved.database,
                "UPDATE t SET a=2",
                None,
                Some(&name),
            )
            .await;
        assert!(
            matches!(outcome, Err(ref e) if e.kind == DbErrorKind::ProdConfirm),
            "must reject {name:?}: {outcome:?}"
        );
    }
    unchanged(&admin).await;
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn prod_write_with_typed_name_runs_after_write_confirm() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (pg, saved, admin) = prod(&cluster, "m17_prod_allowed", false).await;
    let refused = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "UPDATE t SET a=2",
            None,
            Some(&saved.database),
        )
        .await;
    assert!(
        matches!(refused, Err(ref e) if e.kind == DbErrorKind::Rejected),
        "typed name cannot enable writes: {refused:?}"
    );
    let mut input = cluster.input(&saved.database);
    input.id = Some(saved.id.clone());
    input.environment = DbEnvironment::Prod;
    input.write_enabled = true;
    pg.save(input, false).await.unwrap();
    let missing = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "UPDATE t SET a=2",
            None,
            None,
        )
        .await;
    assert!(
        matches!(missing, Err(ref e) if e.kind == DbErrorKind::ProdConfirm),
        "write-enabled still needs typed name: {missing:?}"
    );
    let run = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "UPDATE t SET a=2",
            None,
            Some(&saved.database),
        )
        .await
        .unwrap();
    assert!(!run.read_only);
    assert_eq!(
        admin
            .query_one("SELECT a FROM t", &[])
            .await
            .unwrap()
            .get::<_, i32>(0),
        2
    );
    pg.close_tab("prod").await.unwrap();
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn prod_read_needs_no_name() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (pg, saved, _admin) = prod(&cluster, "m17_prod_read", true).await;
    assert_eq!(
        saved.environment,
        DbEnvironment::Prod,
        "Save/list must retain the environment"
    );
    let run = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "SELECT a FROM t",
            None,
            None,
        )
        .await
        .unwrap();
    assert!(run.read_only);
    assert_eq!(run.results[0].rows[0][0].as_deref(), Some("1"));
    pg.close_tab("prod").await.unwrap();
    drop(pg);
}

// S-DB-13 — CEO14:06: confirm the actual target, never a different saved default.
#[tokio::test]
async fn prod_confirm_matches_run_target_not_saved_default() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (pg, saved, admin) = prod(&cluster, "m17_prod_target", true).await;
    let mut input = cluster.input("postgres");
    input.id = Some(saved.id.clone());
    input.environment = DbEnvironment::Prod;
    input.write_enabled = true;
    pg.save(input, false).await.unwrap();
    let refused = pg
        .run(
            "prod",
            &saved.id,
            &saved.database,
            "UPDATE t SET a=2",
            None,
            Some("postgres"),
        )
        .await;
    assert!(
        matches!(refused, Err(ref e) if e.kind == DbErrorKind::ProdConfirm),
        "saved default must not confirm another target: {refused:?}"
    );
    unchanged(&admin).await;
    pg.run(
        "prod",
        &saved.id,
        &saved.database,
        "UPDATE t SET a=2",
        None,
        Some(&saved.database),
    )
    .await
    .unwrap();
    assert_eq!(
        admin
            .query_one("SELECT a FROM t", &[])
            .await
            .unwrap()
            .get::<_, i32>(0),
        2
    );
    pg.close_tab("prod").await.unwrap();
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn save_with_agent_access_and_superuser_needs_accept() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (_, secrets, pg) = service();
    let mut input = cluster.input("postgres");
    input.password = Some(Password("old-private".into()));
    let saved = pg.save(input.clone(), false).await.unwrap().connection;
    input.id = Some(saved.id.clone());
    input.name = "Rejected edit".into();
    input.agent_access = true;
    input.password = Some(Password("rejected-private".into()));
    let outcome = pg.save(input.clone(), false).await;
    assert!(
        matches!(outcome, Err(ref e) if e.kind == DbErrorKind::UnsafeRole),
        "superuser agent access requires accept: {outcome:?}"
    );
    assert_eq!(pg.get(&saved.id).unwrap(), saved);
    assert_eq!(
        secrets.get(&saved.id).unwrap().as_deref(),
        Some("old-private")
    );
    let accepted = pg.save(input, true).await.unwrap();
    assert!(matches!(
        accepted.role,
        DbRoleCheck::Unsafe {
            superuser: true,
            ..
        }
    ));
    assert!(accepted.connection.agent_access);
    let admin = cluster.client("postgres").await;
    admin
        .batch_execute("CREATE ROLE m17_safe_role LOGIN")
        .await
        .unwrap();
    let mut safe = cluster.input("postgres");
    safe.username = "m17_safe_role".into();
    safe.agent_access = true;
    assert_eq!(pg.save(safe, false).await.unwrap().role, DbRoleCheck::Safe);
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn save_unreachable_server_saves_with_unchecked_role() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (_, _, pg) = service();
    // This owned socket never answers PostgreSQL, proving the whole probe has a five-second deadline.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut input = cluster.input("postgres");
    input.port = listener.local_addr().unwrap().port();
    let start = Instant::now();
    let saved = pg.save(input, false).await.unwrap();
    assert_eq!(
        saved.role,
        DbRoleCheck::Unchecked {
            kind: DbErrorKind::Timeout
        }
    );
    assert!(start.elapsed() < Duration::from_secs(7));
    assert_eq!(pg.get(&saved.connection.id).unwrap(), saved.connection);
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn duplicate_copies_password_inside_core_and_resets_write_and_agent() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (_, secrets, pg) = service();
    let mut input = cluster.input("postgres");
    input.environment = DbEnvironment::Staging;
    input.write_enabled = true;
    input.agent_access = true;
    input.password = Some(Password("duplicate-private".into()));
    let original = pg.save(input, true).await.unwrap().connection;
    let result = pg.duplicate(&original.id, "Staging (copy)");
    assert!(result.is_ok(), "duplicate must succeed: {result:?}");
    let copy = result.unwrap();
    assert_ne!(copy.id, original.id);
    assert_eq!(copy.name, "Staging (copy)");
    assert_eq!(copy.environment, DbEnvironment::Staging);
    assert_eq!(
        (
            copy.host,
            copy.port,
            copy.database,
            copy.username,
            copy.sslmode,
            copy.color
        ),
        (
            original.host,
            original.port,
            original.database,
            original.username,
            original.sslmode,
            original.color
        )
    );
    assert!(!copy.write_enabled && !copy.agent_access && copy.has_password);
    assert_eq!(
        secrets.get(&copy.id).unwrap().as_deref(),
        Some("duplicate-private")
    );
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn duplicate_never_returns_password() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (_, _, pg) = service();
    let mut input = cluster.input("postgres");
    input.password = Some(Password("ipc-private-canary".into()));
    let original = pg.save(input, false).await.unwrap();
    let result = pg.duplicate(&original.connection.id, "Safe copy");
    assert!(
        result.is_ok(),
        "duplicate must return a connection: {result:?}"
    );
    let copy = result.unwrap();
    let serialized = serde_json::to_string(&copy).unwrap();
    assert!(!serialized.contains("ipc-private-canary"));
    assert!(serde_json::to_value(&copy)
        .unwrap()
        .get("password")
        .is_none());
    assert!(!format!("{copy:?}").contains("ipc-private-canary"));
    assert!(copy.has_password);
    drop(pg);
}

// S-DB-13
#[tokio::test]
async fn status_lists_connected_without_network() {
    let cluster = cluster().expect("M17 requires AC_PG_BIN");
    let (db, _, pg) = service();
    let saved = pg
        .save(cluster.input("postgres"), false)
        .await
        .unwrap()
        .connection;
    assert!(pg
        .status()
        .unwrap()
        .iter()
        .any(|s| s.id == saved.id && s.status == DbConnectionStatus::Idle));
    pg.databases(&saved.id).await.unwrap();
    let trap = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    trap.set_nonblocking(true).unwrap();
    db.conn()
        .execute(
            "UPDATE db_connections SET port=?1 WHERE id=?2",
            rusqlite::params![trap.local_addr().unwrap().port(), saved.id],
        )
        .unwrap();
    for _ in 0..10 {
        assert!(pg
            .status()
            .unwrap()
            .iter()
            .any(|s| s.id == saved.id && s.status == DbConnectionStatus::Connected));
    }
    assert!(
        matches!(trap.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "status must not connect to the stored endpoint"
    );
    pg.disconnect(&saved.id);
    assert!(pg
        .status()
        .unwrap()
        .iter()
        .any(|s| s.id == saved.id && s.status == DbConnectionStatus::Idle));
    drop(pg);
}
