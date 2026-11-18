#![cfg(feature = "testing")]

use std::{sync::Arc, time::Duration};

use ac_core::{
    events::RecordingSink,
    model::ProjectPatch,
    pgclient::{
        bridge::ToolCall,
        model::{DbErrorKind, DbQuerySource},
        parse_uri,
        test_cluster::{cluster, TestCluster},
    },
    Core,
};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio_postgres::Client;

const SESSION: &str = "agent-session";
const UNBOUND: &str = "no database is bound to this project for agents";

struct Fixture {
    core: Core,
    sink: Arc<RecordingSink>,
    _dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let sink = RecordingSink::new();
        let core = Core::open(dir.path(), sink.clone()).unwrap();
        core.db.conn().execute_batch(
            "INSERT INTO projects (id,name,root_path,kind,color,created_at)
             VALUES ('project','Agent project','.','folder','blue','2026-01-01');
             INSERT INTO sessions (id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
             VALUES ('agent-session','project','local','Agent session','fox','codex','chat','sleeping','2026-01-01','2026-01-01');",
        ).unwrap();
        Self {
            core,
            sink,
            _dir: dir,
        }
    }

    fn bind(&self, id: Option<&str>) {
        let mut config = self.core.projects.get("project").unwrap().config;
        config.workflow.db_connection_id = id.map(str::to_owned);
        self.core
            .projects
            .update(
                "project",
                ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();
    }

    async fn setup(&self, cluster: &TestCluster, database: &str) -> (String, Client) {
        cluster
            .client("postgres")
            .await
            .batch_execute(&format!("CREATE DATABASE {database}"))
            .await
            .unwrap();
        let admin = cluster.client(database).await;
        admin.batch_execute(
            "CREATE TABLE t (id int PRIMARY KEY, a int NOT NULL DEFAULT 2, parent int REFERENCES t(id));
             INSERT INTO t (id) VALUES (1), (2);
             CREATE VIEW v AS SELECT a FROM t;
             CREATE SEQUENCE s;
             ANALYZE t;",
        ).await.unwrap();
        let mut input = cluster.input(database);
        input.write_enabled = true;
        input.agent_access = true;
        let id = self.core.pg.save(input).unwrap().id;
        self.bind(Some(&id));
        (id, admin)
    }

    async fn call(&self, tool: &str, arguments: Value, use_id: &str) -> Result<Value, String> {
        self.core
            .db_bridge
            .call_for_test(ToolCall {
                session_id: SESSION.into(),
                tool: tool.into(),
                arguments,
                tool_use_id: Some(use_id.into()),
            })
            .await
    }
}

fn with_fixture(test: impl AsyncFnOnce(&Fixture)) {
    let fixture = Fixture::new();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(test(&fixture));
}

// S-DB-4
// S-DB-9
#[test]
fn pgclient_agent_dispatch_and_unbound_audit() {
    with_fixture(async |fixture| {
        for (tool, args, message) in [
            ("other", json!({}), "unknown tool"),
            ("db_query", json!({"sql":4}), "sql"),
            (
                "db_query",
                json!({"sql":"SELECT 1","database":"other"}),
                "database",
            ),
            ("db_list_tables", json!({"schema":false}), "schema"),
            ("db_describe_table", json!({"schema":"public"}), "table"),
            ("db_query", json!({"sql":"SELECT 1"}), UNBOUND),
        ] {
            let error = fixture.call(tool, args, "rejected-call").await.unwrap_err();
            assert!(error.contains(message), "{error:?}");
        }
        let entries = fixture.core.pg.history("", 50, None).unwrap();
        assert_eq!(entries.len(), 6);
        assert!(entries.iter().all(|entry| {
            entry.source == DbQuerySource::Agent
                && entry.session_id.as_deref() == Some(SESSION)
                && entry.error.is_some()
                && entry.duration_ms.is_some()
        }));
        let events: Vec<_> = fixture
            .sink
            .events()
            .into_iter()
            .filter(|event| event.name() == "db://agent-query")
            .collect();
        assert_eq!(events.len(), 6);
        let payload = events.last().unwrap().payload();
        assert_eq!(payload["connection_id"], "");
        assert_eq!(payload["tool"], "db_query");
        assert_eq!(payload["tool_use_id"], "rejected-call");
        assert_eq!(payload["entry"]["error"], UNBOUND);
    });
}

// S-DB-4
#[test]
fn pgclient_agent_refuses_explain_before_connecting_and_audits() {
    with_fixture(async |fixture| {
        let mut input = parse_uri("postgres://agent@localhost/database?sslmode=disable").unwrap();
        // No server can be reached: rejection must happen before opening a backend.
        input.host = "invalid\0host".into();
        input.agent_access = true;
        let id = fixture.core.pg.save(input).unwrap().id;
        fixture.bind(Some(&id));
        let expected =
            "EXPLAIN is not available to agents; run the query itself (results are capped)";
        for sql in [
            "EXPLAIN SELECT 1",
            "EXPLAIN (VERBOSE) SELECT repeat('x', 50000000)",
            "EXPLAIN SELECT 1 WHERE 'a' = repeat('x', 50000000)",
            "EXPLAIN ANALYZE SELECT 1",
            "EXPLAIN (ANALYZE FALSE) SELECT 1",
            "explain select 1",
            "/* leading comment */ -- another comment\nEXPLAIN SELECT 1",
        ] {
            let error = fixture
                .call("db_query", json!({"sql":sql}), "explain")
                .await
                .unwrap_err();
            assert_eq!(error, expected, "{sql}");
            let history = fixture.core.pg.history(&id, 50, None).unwrap();
            let entry = history.iter().find(|entry| entry.sql == sql).unwrap();
            assert_eq!(entry.error.as_deref(), Some(expected));
            assert_eq!(entry.source, DbQuerySource::Agent);
            assert_eq!(entry.session_id.as_deref(), Some(SESSION));
        }
    });
}

// S-DB-4
#[test]
fn pgclient_agent_streams_read_only_text_up_to_both_limits() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, _) = fixture.setup(&cluster, "agent_read").await;
        let run = |sql| fixture.core.pg.agent_query(SESSION, &id, sql);
        let result = run("SELECT 7 AS n, NULL::text AS absent, current_database() AS db, current_setting('transaction_read_only') AS ro").await.unwrap();
        assert_eq!(
            result
                .columns
                .iter()
                .map(|column| (column.name.as_str(), column.type_name.as_str()))
                .collect::<Vec<_>>(),
            [
                ("n", "int4"),
                ("absent", "text"),
                ("db", "name"),
                ("ro", "text")
            ]
        );
        assert_eq!(
            result.rows,
            [vec![
                Some("7".into()),
                None,
                Some("agent_read".into()),
                Some("on".into())
            ]]
        );
        assert!(!result.truncated);
        let result = run("SELECT n FROM generate_series(1, 501) AS n")
            .await
            .unwrap();
        assert_eq!(result.rows.len(), 500);
        assert!(result.truncated);
        assert!(
            !run("SELECT n FROM generate_series(1, 500) AS n")
                .await
                .unwrap()
                .truncated
        );
        let result = run("SELECT repeat('é', 65536) FROM generate_series(1, 3)")
            .await
            .unwrap();
        assert_eq!(result.rows.len(), 2);
        assert_eq!(
            result
                .rows
                .iter()
                .flatten()
                .flatten()
                .map(String::len)
                .sum::<usize>(),
            256 * 1024
        );
        assert!(result.truncated);
        assert_eq!(
            run("SELECT true, 'a'::char(3)").await.unwrap().rows,
            [vec![Some("true".into()), Some("a".into())]]
        );
        let shown = fixture
            .call("db_query", json!({"sql":"SHOW work_mem"}), "show")
            .await
            .unwrap();
        assert_eq!(shown["rows"].as_array().unwrap().len(), 1);
        assert!(!shown["rows"][0][0].as_str().unwrap().is_empty());
        assert_eq!(
            run("SHOW transaction_read_only").await.unwrap().rows,
            [vec![Some("on".into())]]
        );
    });
}

// S-DB-4
#[test]
fn pgclient_agent_keeps_a_bounded_prefix_of_an_oversized_row() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, _) = fixture.setup(&cluster, "agent_large_row").await;
        let pg = &fixture.core.pg;
        let result = pg
            .agent_query(SESSION, &id, "SELECT repeat('x', 50000000) AS payload")
            .await
            .unwrap();
        assert!(result.truncated);
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0][0].as_ref().unwrap().len(), 262_144);
        assert_eq!(result.columns[0].name, "payload");
        assert_eq!(result.columns[0].type_name, "text");
        assert_eq!(pg.agent_max_row_bytes(), 262_145 + 7 + 4);

        let result = pg
            .agent_query(
                SESSION,
                &id,
                "SELECT NULL::text AS payload, repeat('é', 100000) AS payload, repeat('😀', 5000000)",
            )
            .await
            .unwrap();
        assert!(result.truncated);
        assert_eq!(result.rows[0][0], None);
        assert_eq!(result.rows[0][1].as_ref().unwrap().len(), 200_000);
        assert_eq!(result.rows[0][2].as_ref().unwrap().len(), 62_144);
        assert!(pg.agent_max_row_bytes() < 500_000);
    });
}

// S-DB-4
// S-DB-9
#[test]
fn pgclient_agent_caps_the_error_shared_by_reply_history_and_event() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, _) = fixture.setup(&cluster, "agent_error_limit").await;
        let error = fixture
            .call(
                "db_query",
                json!({"sql":"SELECT repeat('é', 100000)::int"}),
                "error",
            )
            .await
            .unwrap_err();
        assert!(error.len() <= 2048);
        assert!(error.ends_with("… (SQLSTATE 22P02)"));
        let history = fixture.core.pg.history(&id, 1, None).unwrap();
        assert_eq!(history[0].error.as_deref(), Some(error.as_str()));
        let event = fixture
            .sink
            .events()
            .into_iter()
            .find(|event| event.name() == "db://agent-query")
            .unwrap();
        assert_eq!(event.payload()["entry"]["error"], error);
    });
}

// S-DB-4
#[test]
fn pgclient_agent_rejects_writes_and_enforces_statement_and_lock_timeouts() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, admin) = fixture.setup(&cluster, "agent_guards").await;
        let run = |sql| fixture.core.pg.agent_query(SESSION, &id, sql);
        for sql in [
            "INSERT INTO t (id) VALUES (3)",
            "CREATE TABLE forbidden(a int)",
            "SELECT pg_terminate_backend(1)",
        ] {
            assert_eq!(
                run(sql).await.unwrap_err().kind,
                DbErrorKind::Rejected,
                "{sql}"
            );
        }
        let error = run("SELECT 1; SELECT 2").await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Invalid);
        assert_eq!(error.message, "one statement per call");
        assert_eq!(
            run("/* empty */").await.unwrap_err().message,
            "one statement per call"
        );
        let row = admin
            .query_one(
                "SELECT count(*), to_regclass('public.forbidden') IS NULL FROM t",
                &[],
            )
            .await
            .unwrap();
        assert_eq!((row.get::<_, i64>(0), row.get::<_, bool>(1)), (2, true));
        fixture.core.pg.set_agent_timeouts(
            Duration::from_millis(150),
            Duration::from_secs(15),
            Duration::from_secs(60),
        );
        let error = run("SELECT pg_sleep(20)").await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Timeout);
        assert_eq!(error.sqlstate.as_deref(), Some("57014"));
        fixture.core.pg.set_agent_timeouts(
            Duration::from_secs(15),
            Duration::from_secs(15),
            Duration::from_secs(60),
        );
        admin
            .batch_execute("BEGIN; LOCK TABLE t IN ACCESS EXCLUSIVE MODE")
            .await
            .unwrap();
        let error = run("SELECT * FROM t").await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Timeout);
        assert_eq!(error.sqlstate.as_deref(), Some("55P03"));
        admin.batch_execute("ROLLBACK").await.unwrap();
    });
}

async fn backends(admin: &Client, active_only: bool) -> Vec<i32> {
    admin
        .query(
            "SELECT pid FROM pg_stat_activity
         WHERE application_name = 'Agent Console (agent)' AND datname = current_database()
           AND (NOT $1 OR (state = 'active' AND wait_event = 'PgSleep')) ORDER BY pid",
            &[&active_only],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect()
}

// S-DB-4
#[test]
fn pgclient_agent_message_cap_discards_rows() {
    message_cap_case("row");
}

// S-DB-4
#[test]
fn pgclient_agent_message_cap_discards_errors() {
    message_cap_case("error");
}

// S-DB-4
#[test]
fn pgclient_agent_message_cap_discards_notices() {
    message_cap_case("notice");
}

fn message_cap_case(kind: &str) {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let database = format!("agent_message_cap_{kind}");
        let (id, admin) = fixture.setup(&cluster, &database).await;
        // Below the server-side result truncation limit, so DataRow itself exceeds the cap.
        let cap = 64 * 1024;
        fixture.core.pg.set_agent_message_cap(cap);
        admin
            .batch_execute(&format!(
                "CREATE FUNCTION cap_error() RETURNS text LANGUAGE plpgsql AS $$
               BEGIN RAISE EXCEPTION '%', repeat('x', {}); END $$;
             CREATE FUNCTION cap_notice() RETURNS text LANGUAGE plpgsql AS $$
               BEGIN RAISE NOTICE '%', repeat('x', {}); RETURN 'ok'; END $$;",
                2 * cap,
                2 * cap,
            ))
            .await
            .unwrap();
        for mode in [
            ac_core::pgclient::model::DbSslMode::Disable,
            ac_core::pgclient::model::DbSslMode::Prefer,
        ] {
            let mut input = cluster.input(&database);
            input.id = Some(id.clone());
            input.agent_access = true;
            input.sslmode = mode;
            fixture.core.pg.save(input).unwrap();
            let sql = match kind {
                "row" => format!("SELECT repeat('x', {})", 2 * cap),
                "error" => "SELECT cap_error()".into(),
                "notice" => "SELECT cap_notice()".into(),
                _ => unreachable!(),
            };
            let pg = &fixture.core.pg;
            let pid = pg
                .agent_query(SESSION, &id, "SELECT pg_backend_pid()")
                .await
                .unwrap()
                .rows[0][0]
                .clone()
                .unwrap();
            let error = pg
                .agent_query(SESSION, &id, &sql)
                .await
                .expect_err("agent must reject oversized backend message");
            assert!(
                error.message.contains("message larger than"),
                "{mode:?}: {sql}: {error:?}"
            );
            assert!(error
                .message
                .contains("connection was closed (results are capped)"));
            wait_for(async || {
                (!backends(&admin, false)
                    .await
                    .iter()
                    .any(|p| p.to_string() == pid))
                .then_some(())
            })
            .await;
            let next = pg
                .agent_query(SESSION, &id, "SELECT pg_backend_pid(), 1")
                .await
                .unwrap();
            assert_ne!(next.rows[0][0].as_deref(), Some(pid.as_str()));
            assert_eq!(next.rows[0][1].as_deref(), Some("1"));
        }
    });
}

async fn wait_for<T>(mut observe: impl AsyncFnMut() -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(value) = observe().await {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("PostgreSQL backend did not reach the requested state")
}

// S-DB-4
#[test]
fn pgclient_agent_pool_is_independent_bounded_and_closes_backends() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, admin) = fixture.setup(&cluster, "agent_pool").await;
        let pg = &fixture.core.pg;
        let run = || pg.agent_query(SESSION, &id, "SELECT pg_sleep(1)");
        let mut peak = 0;
        let (a, b, c, ()) = tokio::join!(run(), run(), run(), async {
            wait_for(async || {
                peak = peak.max(backends(&admin, false).await.len());
                (backends(&admin, true).await.len() == 2).then_some(())
            })
            .await;
            for i in 0..8 {
                assert_eq!(
                    pg.run(&format!("tab-{i}"), &id, "agent_pool", "SELECT 1", None)
                        .await
                        .unwrap()
                        .results[0]
                        .rows
                        .len(),
                    1
                );
            }
        });
        assert!(a.is_ok() && b.is_ok() && c.is_ok(), "{a:?} {b:?} {c:?}");
        assert_eq!(peak, 2);
        assert_eq!(backends(&admin, false).await.len(), 2);

        pg.set_agent_timeouts(
            Duration::from_secs(15),
            Duration::from_millis(75),
            Duration::from_secs(60),
        );
        let (_, _, result) = tokio::join!(run(), run(), async {
            wait_for(async || (backends(&admin, true).await.len() == 2).then_some(())).await;
            run().await
        });
        assert_eq!(result.unwrap_err().kind, DbErrorKind::Timeout);

        pg.disconnect(&id);
        wait_for(async || backends(&admin, false).await.is_empty().then_some(())).await;
        pg.set_agent_timeouts(
            Duration::from_secs(15),
            Duration::from_secs(15),
            Duration::from_millis(200),
        );
        pg.agent_query(SESSION, &id, "SELECT 1").await.unwrap();
        assert_eq!(backends(&admin, false).await.len(), 1);
        wait_for(async || backends(&admin, false).await.is_empty().then_some(())).await;
        pg.set_agent_timeouts(
            Duration::from_secs(15),
            Duration::from_secs(15),
            Duration::from_secs(60),
        );
        pg.agent_query(SESSION, &id, "SELECT 1").await.unwrap();
        let mut input = cluster.input("agent_pool");
        input.id = Some(id.clone());
        input.agent_access = true;
        pg.save(input).unwrap();
        wait_for(async || backends(&admin, false).await.is_empty().then_some(())).await;
        pg.agent_query(SESSION, &id, "SELECT 1").await.unwrap();
        pg.close_all();
        wait_for(async || backends(&admin, false).await.is_empty().then_some(())).await;
    });
}

// S-DB-4
// S-DB-9
#[test]
fn pgclient_agent_dispatch_metadata_and_audit_follow_the_current_binding() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, _) = fixture.setup(&cluster, "agent_audit").await;
        let listed = fixture
            .call("db_list_tables", json!({}), "list")
            .await
            .unwrap();
        assert_eq!(
            listed,
            json!({"tables":[{"name":"t","kind":"table","row_estimate":2}, {"name":"v","kind":"view","row_estimate":null}], "truncated":false})
        );
        let described = fixture
            .call("db_describe_table", json!({"table":"t"}), "describe")
            .await
            .unwrap();
        assert_eq!(
            described["columns"][1],
            json!({"name":"a","type":"integer","nullable":false,"default":"2"})
        );
        assert_eq!(described["primary_key"]["name"], "t_pkey");
        assert_eq!(described["indexes"][0]["name"], "t_pkey");
        assert_eq!(described["foreign_keys"][0]["name"], "t_parent_fkey");
        assert_eq!(described["truncated"], false);
        let query = fixture
            .call("db_query", json!({"sql":"SELECT 17 AS n"}), "query")
            .await
            .unwrap();
        assert_eq!(query["rows"], json!([["17"]]));
        let error = fixture
            .call("db_query", json!({"sql":"SELECT 1/0"}), "failure")
            .await
            .unwrap_err();
        assert!(
            error.contains("division by zero") && error.contains("SQLSTATE 22012"),
            "{error}"
        );
        fixture.bind(None);
        assert_eq!(
            fixture
                .call("db_query", json!({"sql":"SELECT 17 AS n"}), "unbound")
                .await
                .unwrap_err(),
            UNBOUND
        );
        fixture.bind(Some(&id));
        let mut input = cluster.input("agent_audit");
        input.id = Some(id.clone());
        fixture.core.pg.save(input).unwrap();
        assert_eq!(
            fixture
                .call("db_list_tables", json!({}), "disabled")
                .await
                .unwrap_err(),
            UNBOUND
        );

        let history = fixture.core.pg.history(&id, 50, None).unwrap();
        assert_eq!(history.len(), 5);
        assert!(history
            .iter()
            .all(|entry| entry.source == DbQuerySource::Agent
                && entry.session_id.as_deref() == Some(SESSION)));
        assert!(history
            .iter()
            .any(|entry| entry.sql == "db_describe_table('public', 't')" && entry.rows == Some(3)));
        assert!(history
            .iter()
            .any(|entry| entry.error.as_deref() == Some(error.as_str())));
        let events: Vec<_> = fixture
            .sink
            .events()
            .into_iter()
            .filter(|event| event.name() == "db://agent-query")
            .map(|event| event.payload())
            .collect();
        assert_eq!(events.len(), 6);
        for (event, id) in events.iter().zip([
            "list", "describe", "query", "failure", "unbound", "disabled",
        ]) {
            assert_eq!(event["tool_use_id"], id);
            assert_eq!(event["entry"]["session_id"], SESSION);
        }
    });
}

// S-DB-4
#[test]
fn pgclient_agent_caps_metadata_entries_and_serialized_bytes() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (_, admin) = fixture.setup(&cluster, "agent_metadata_limits").await;
        let tables: String = (0..505)
            .map(|i| format!("CREATE TABLE many.t{i:03} (a int);"))
            .collect();
        let columns = (0..505)
            .map(|i| format!("c{i:03} int"))
            .collect::<Vec<_>>()
            .join(", ");
        admin
            .batch_execute(&format!(
                "CREATE SCHEMA many; {tables} CREATE TABLE wide ({columns});
                 CREATE TABLE long_default (a int, b text DEFAULT '{}');",
                "x".repeat(300_000),
            ))
            .await
            .unwrap();

        let list = fixture
            .call("db_list_tables", json!({"schema":"many"}), "list")
            .await
            .unwrap();
        assert_eq!(list["truncated"], true);
        let tables = list["tables"].as_array().unwrap();
        assert_eq!(tables.len(), 500);
        assert_eq!(tables[0]["name"], "t000");
        assert_eq!(tables[499]["name"], "t499");

        for (table, count) in [("wide", 500), ("long_default", 1)] {
            let described = fixture
                .call("db_describe_table", json!({"table":table}), "describe")
                .await
                .unwrap();
            assert_eq!(described["truncated"], true, "{table}");
            assert_eq!(described["columns"].as_array().unwrap().len(), count);
            assert!(serde_json::to_vec(&described).unwrap().len() <= 256 * 1024);
        }
    });
}

// S-DB-4
// S-DB-9
#[test]
fn pgclient_agent_dropping_the_call_cancels_and_discards_the_backend() {
    let Some(cluster) = cluster() else { return };
    with_fixture(async |fixture| {
        let (id, admin) = fixture.setup(&cluster, "agent_cancel").await;
        let mut call =
            Box::pin(fixture.call("db_query", json!({"sql":"SELECT pg_sleep(20)"}), "dropped"));
        let pid = tokio::select! {
            result = call.as_mut() => panic!("query finished early: {result:?}"),
            pid = wait_for(async || backends(&admin, true).await.first().copied()) => pid,
        };
        drop(call);
        wait_for(async || (!backends(&admin, false).await.contains(&pid)).then_some(())).await;
        let result = fixture
            .core
            .pg
            .agent_query(SESSION, &id, "SELECT pg_backend_pid()")
            .await
            .unwrap();
        assert_ne!(result.rows[0][0].as_deref(), Some(pid.to_string().as_str()));
        let events = wait_for(async || {
            let events: Vec<_> = fixture
                .sink
                .events()
                .into_iter()
                .filter(|event| event.name() == "db://agent-query")
                .collect();
            (!events.is_empty()).then_some(events)
        })
        .await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload()["tool_use_id"], "dropped");
        assert!(events[0].payload()["entry"]["error"].is_string());
    });
}
