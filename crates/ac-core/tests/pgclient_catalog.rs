#![cfg(feature = "testing")]

use std::sync::{Arc, Mutex};
use std::time::Instant;

use ac_core::db::Db;
use ac_core::pgclient::model::{DbCatalog, DbObjectKind};
use ac_core::pgclient::secrets::MemoryStore;
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use ac_core::pgclient::PgClient;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};
use tokio_postgres::Client;

// Count actual frontend requests, not calls to a Rust wrapper. Only this test's temp cluster is reachable.
struct Wire {
    port: u16,
    requests: Arc<Mutex<Vec<(u8, String)>>>,
    task: JoinHandle<()>,
}

impl Wire {
    async fn new(cluster: &TestCluster) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let target = cluster.port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (client, _) = accepted.unwrap();
                        let recorded = recorded.clone();
                        clients.spawn(async move {
                            let server = TcpStream::connect(("127.0.0.1", target)).await.unwrap();
                            let (mut input, mut output) = client.into_split();
                            let (mut response, mut upstream) = server.into_split();
                            let send = async {
                                let size = input.read_u32().await?;
                                let mut startup = vec![0; size as usize - 4];
                                input.read_exact(&mut startup).await?;
                                upstream.write_u32(size).await?;
                                upstream.write_all(&startup).await?;
                                loop {
                                    let tag = input.read_u8().await?;
                                    let size = input.read_u32().await?;
                                    let mut bytes = vec![0; size as usize - 4];
                                    input.read_exact(&mut bytes).await?;
                                    if tag == b'Q' || tag == b'P' {
                                        recorded.lock().unwrap().push((tag, String::from_utf8_lossy(&bytes).into_owned()));
                                    }
                                    upstream.write_u8(tag).await?;
                                    upstream.write_u32(size).await?;
                                    upstream.write_all(&bytes).await?;
                                }
                                #[allow(unreachable_code)]
                                Ok::<_, std::io::Error>(())
                            };
                            tokio::select! {
                                _ = send => {},
                                _ = tokio::io::copy(&mut response, &mut output) => {},
                            }
                        });
                    },
                    _ = clients.join_next(), if !clients.is_empty() => {},
                }
            }
        });
        Self {
            port,
            requests,
            task,
        }
    }

    fn clear(&self) {
        self.requests.lock().unwrap().clear();
    }
    fn batch(&self) -> String {
        let requests = self.requests.lock().unwrap();
        assert_eq!(
            requests.len(),
            1,
            "catalog must send exactly one frontend query"
        );
        assert_eq!(
            requests[0].0, b'Q',
            "one simple-query batch, no prepare round trips"
        );
        requests[0].1.clone()
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Fixture {
    pg: Arc<PgClient>,
    admin: Client,
    wire: Wire,
    id: String,
    database: String,
    _cluster: Arc<TestCluster>,
}

impl Fixture {
    async fn new(name: &str) -> Self {
        let cluster = cluster().expect("M17 requires AC_PG_BIN; never skip catalog tests");
        cluster
            .client("postgres")
            .await
            .batch_execute(&format!("CREATE DATABASE {name}"))
            .await
            .unwrap();
        let admin = cluster.client(name).await;
        let wire = Wire::new(&cluster).await;
        let pg = PgClient::new(
            Arc::new(Db::open_in_memory().unwrap()),
            Arc::new(MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let mut input = cluster.input(name);
        input.port = wire.port;
        let id = pg.save(input, false).await.unwrap().connection.id;
        // Warm the existing introspection pool before counting catalog requests.
        pg.schemas(&id, name).await.unwrap();
        wire.clear();
        Self {
            pg,
            admin,
            wire,
            id,
            database: name.into(),
            _cluster: cluster,
        }
    }
    async fn catalog(&self) -> DbCatalog {
        self.pg.catalog(&self.id, &self.database).await.unwrap()
    }
}

// S-DB-14
#[tokio::test]
async fn catalog_one_round_trip_lists_schemas_tables_columns_fks() {
    let f = Fixture::new("catalog_structure").await;
    f.admin
        .batch_execute(
            r#"
        CREATE SCHEMA z_empty; CREATE SCHEMA a_sales;
        CREATE TABLE a_sales.customer (a int, b int, PRIMARY KEY (b,a));
        CREATE TABLE a_sales.orders (id bigint PRIMARY KEY, x int NOT NULL, y int, old text,
            FOREIGN KEY (x,y) REFERENCES a_sales.customer(b,a));
        ALTER TABLE a_sales.orders DROP COLUMN old;
        COMMENT ON TABLE a_sales.orders IS 'Đơn hàng';
        CREATE VIEW a_sales.v AS SELECT id FROM a_sales.orders;
        CREATE MATERIALIZED VIEW a_sales.mv AS SELECT id FROM a_sales.orders;
        CREATE TABLE a_sales.part (id int) PARTITION BY RANGE(id);
        CREATE FOREIGN DATA WRAPPER catalog_dummy;
        CREATE SERVER catalog_dummy FOREIGN DATA WRAPPER catalog_dummy;
        CREATE FOREIGN TABLE a_sales.remote(id int) SERVER catalog_dummy;
        CREATE FUNCTION a_sales.total() RETURNS int LANGUAGE SQL AS 'SELECT 1';
        CREATE FUNCTION a_sales.total(x int) RETURNS int LANGUAGE SQL AS 'SELECT x';
    "#,
        )
        .await
        .unwrap();
    let result = f.catalog().await;
    f.wire.batch();
    assert!(!result.truncated);
    assert!(!result.read_at.is_empty());
    assert_eq!(
        result
            .schemas
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["a_sales", "public", "z_empty"]
    );
    let sales = &result.schemas[0];
    assert_eq!(sales.functions, ["total"]);
    let orders = sales.relations.iter().find(|r| r.name == "orders").unwrap();
    assert_eq!(orders.comment.as_deref(), Some("Đơn hàng"));
    assert_eq!(
        orders
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["id", "x", "y"]
    );
    assert_eq!(orders.columns[0].type_name, "bigint");
    assert!(orders.columns[0].primary_key && !orders.columns[0].nullable);
    assert!(!orders.columns[1].nullable);
    assert!(orders.columns[2].nullable);
    let fk = &orders.foreign_keys[0];
    assert_eq!(fk.columns, ["x", "y"]);
    assert_eq!(fk.ref_columns, ["b", "a"]);
    assert_eq!((&*fk.ref_schema, &*fk.ref_table), ("a_sales", "customer"));
    for (name, kind) in [
        ("v", DbObjectKind::View),
        ("mv", DbObjectKind::MaterializedView),
        ("part", DbObjectKind::PartitionedTable),
        ("remote", DbObjectKind::ForeignTable),
    ] {
        assert_eq!(
            sales
                .relations
                .iter()
                .find(|r| r.name == name)
                .unwrap()
                .kind,
            kind
        );
    }
}

// S-DB-14
#[tokio::test]
async fn catalog_excludes_system_schemas() {
    let f = Fixture::new("catalog_schemas").await;
    f.admin.batch_execute("CREATE SCHEMA visible; CREATE TABLE visible.t(id int); CREATE TEMP TABLE hidden_temp(id int)").await.unwrap();
    let result = f.catalog().await;
    assert!(result.schemas.iter().any(|s| s.name == "visible"));
    assert!(result.schemas.iter().all(|s| s.name != "pg_catalog"
        && s.name != "information_schema"
        && !s.name.starts_with("pg_toast")
        && !s.name.starts_with("pg_temp_")));
}

// S-DB-14
#[tokio::test]
async fn catalog_caps_and_marks_truncated() {
    let f = Fixture::new("catalog_relation_cap").await;
    // A simple-query batch is one implicit transaction: keep its relation locks bounded.
    for first in (0..20_001).step_by(500) {
        let sql = (first..(first + 500).min(20_001))
            .map(|i| format!("CREATE TABLE public.t{i:05}();"))
            .collect::<String>();
        f.admin.batch_execute(&sql).await.unwrap();
    }
    let result = f.catalog().await;
    assert!(result.truncated, "relation cap must be visible");
    assert_eq!(
        result
            .schemas
            .iter()
            .map(|s| s.relations.len())
            .sum::<usize>(),
        20_000
    );
    assert_eq!(result.schemas[0].relations[0].name, "t00000");
    assert_eq!(result.schemas[0].relations.last().unwrap().name, "t19999");
}

// S-DB-14
#[tokio::test]
async fn catalog_column_cap_and_marks_truncated() {
    let columns = Fixture::new("catalog_column_cap").await;
    let fields = (0..1_001)
        .map(|i| format!("c{i} int"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = (0..100)
        .map(|i| format!("CREATE TABLE t{i:03}({fields});"))
        .collect::<String>();
    columns.admin.batch_execute(&sql).await.unwrap();
    let result = columns.catalog().await;
    assert!(result.truncated, "column cap must be visible");
    assert!(
        result
            .schemas
            .iter()
            .flat_map(|s| &s.relations)
            .map(|r| r.columns.len())
            .sum::<usize>()
            == 100_000
    );
    assert!(serde_json::to_vec(&result).unwrap().len() <= 8 * 1024 * 1024);
}

// S-DB-14
#[tokio::test]
async fn catalog_json_cap_and_marks_truncated() {
    let bytes = Fixture::new("catalog_byte_cap").await;
    bytes
        .admin
        .batch_execute("CREATE TABLE a(id int); CREATE TABLE z(id int)")
        .await
        .unwrap();
    bytes
        .admin
        .batch_execute(&format!(
            "COMMENT ON TABLE a IS '{}';",
            "界\\\"".repeat(1_500_000)
        ))
        .await
        .unwrap();
    let result = bytes.catalog().await;
    assert!(
        result.truncated,
        "escaped UTF-8 JSON byte cap must be visible"
    );
    assert!(serde_json::to_vec(&result).unwrap().len() <= 8 * 1024 * 1024);
    assert!(
        !result
            .schemas
            .iter()
            .flat_map(|s| &s.relations)
            .any(|r| r.name == "z"),
        "truncate the suffix in schema order"
    );
}

// S-DB-14
#[tokio::test]
async fn catalog_reads_only() {
    let f = Fixture::new("catalog_readonly").await;
    f.admin
        .batch_execute(
            r#"
        CREATE SEQUENCE probe;
        CREATE FUNCTION public.format_type(oid, integer) RETURNS text LANGUAGE plpgsql AS
        $$BEGIN PERFORM nextval('probe'); RETURN 'unsafe'; END$$;
        CREATE FUNCTION public.touch() RETURNS bigint LANGUAGE SQL AS $$SELECT nextval('probe')$$;
        CREATE TABLE t(id int);
        ALTER DATABASE catalog_readonly SET search_path=public,pg_catalog;
    "#,
        )
        .await
        .unwrap();
    f.pg.disconnect(&f.id);
    f.wire.clear();
    let result = f.catalog().await;
    let batch = f.wire.batch().to_uppercase();
    assert!(batch.trim_start().starts_with("BEGIN READ ONLY"));
    assert!(batch
        .trim_end_matches('\0')
        .trim_end()
        .ends_with("ROLLBACK;"));
    assert_eq!(
        result
            .schemas
            .iter()
            .flat_map(|s| &s.relations)
            .find(|r| r.name == "t")
            .unwrap()
            .columns[0]
            .type_name,
        "integer"
    );
    assert!(!f
        .admin
        .query_one("SELECT is_called FROM probe", &[])
        .await
        .unwrap()
        .get::<_, bool>(0));
    let backend = f.admin.query("SELECT state, xact_start FROM pg_stat_activity WHERE datname='catalog_readonly' AND pid<>pg_backend_pid()", &[]).await.unwrap();
    assert!(
        backend.iter().all(|r| r.get::<_, String>(0) == "idle"
            && r.get::<_, Option<std::time::SystemTime>>(1).is_none()),
        "ROLLBACK leaves the introspection client outside any transaction"
    );
}

// S-DB-14: run explicitly with --ignored when AC_PG_BIN is available; never silently skip on this machine.
#[tokio::test]
#[ignore = "requires AC_PG_BIN and records the 1000-table cold-connect budget"]
async fn catalog_1000_tables_within_budget() {
    assert!(
        std::env::var_os("AC_PG_BIN").is_some(),
        "set AC_PG_BIN for the performance test"
    );
    let f = Fixture::new("catalog_budget").await;
    let sql = (0..1_000)
        .map(|i| format!("CREATE TABLE t{i:04}(id bigint PRIMARY KEY, value text);"))
        .collect::<String>();
    f.admin.batch_execute(&sql).await.unwrap();
    f.pg.disconnect(&f.id);
    f.wire.clear();
    let started = Instant::now();
    let result = f.catalog().await;
    let elapsed = started.elapsed();
    assert_eq!(
        result
            .schemas
            .iter()
            .map(|s| s.relations.len())
            .sum::<usize>(),
        1_000
    );
    assert!(!result.truncated);
    f.wire.batch();
    eprintln!(
        "catalog: cold connect + 1000 tables = {elapsed:?}, {} JSON bytes",
        serde_json::to_vec(&result).unwrap().len()
    );
    assert!(
        elapsed.as_secs_f64() <= 1.0,
        "DB_CLIENT §1b budget exceeded: {elapsed:?}"
    );
}
