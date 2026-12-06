#![cfg(feature = "testing")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::db::Db;
use ac_core::pgclient::model::{DbErrorKind, DbExplain, DbQuerySource};
use ac_core::pgclient::script::DbRejectReason;
use ac_core::pgclient::secrets::MemoryStore;
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use ac_core::pgclient::PgClient;
use tokio_postgres::Client;

async fn setup(
    cluster: &TestCluster,
    database: &str,
    write: bool,
) -> (Arc<PgClient>, String, Client) {
    cluster
        .client("postgres")
        .await
        .batch_execute(&format!("CREATE DATABASE {database}"))
        .await
        .unwrap();
    let admin = cluster.client(database).await;
    admin
        .batch_execute("CREATE TABLE t(a int); INSERT INTO t VALUES (1), (2); CREATE SEQUENCE s")
        .await
        .unwrap();
    let pg = PgClient::new(
        Arc::new(Db::open_in_memory().unwrap()),
        Arc::new(MemoryStore::default()),
        tokio::runtime::Handle::current(),
    );
    let mut input = cluster.input(database);
    input.write_enabled = write;
    let id = pg.save(input, false).await.unwrap().connection.id;
    (pg, id, admin)
}

async fn backend_counts(admin: &Client) -> (i64, i64) {
    let row = admin.query_one("SELECT count(*), count(*) FILTER (WHERE state LIKE 'idle in transaction%') FROM pg_stat_activity WHERE application_name = 'Termplex' AND datname = current_database()", &[]).await.unwrap();
    (row.get(0), row.get(1))
}

async fn wait_for_backends(admin: &Client, want: (i64, i64)) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let counts = backend_counts(admin).await;
        if counts == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "expected {want:?}, got {counts:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn table_sum(admin: &Client) -> i64 {
    admin
        .query_one("SELECT sum(a) FROM t", &[])
        .await
        .unwrap()
        .get(0)
}

// S-DB-3
#[tokio::test]
async fn read_only_guard_refuses_whole_scripts_and_server_refuses_writes() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_guard";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    for sql in [
        "COMMIT; DELETE FROM t",
        "SET default_transaction_read_only = off; DELETE FROM t",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE; DELETE FROM t",
        "RESET ALL; DELETE FROM t",
        "SELECT set_config('default_transaction_read_only','off',false); DELETE FROM t",
        "DO $$BEGIN DELETE FROM t; END$$",
        "COPY t TO PROGRAM 'cmd /c echo x'",
        "sEt/**/SESSION /*x*/ characteristics as transaction read write; delete from t",
        "SELECT 1/0; COMMIT; DELETE FROM t",
    ] {
        let error = pg
            .run("tab", &id, database, sql, None, None)
            .await
            .unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Rejected, "{sql}");
        assert!(error.rejection.is_some() && error.sqlstate.is_none());
        wait_for_backends(&admin, (0, 0)).await;
        let history = pg.history(&id, 1, None).unwrap();
        assert_eq!(history[0].error.as_deref(), Some(error.message.as_str()));
        assert_unchanged(&admin).await;
    }
    // The guard names a plain write before anything runs; the server's READ ONLY refuses what the guard lets by.
    for sql in ["CREATE TABLE x(a int)", "UPDATE t SET a = a"] {
        let error = pg
            .run("tab", &id, database, sql, None, None)
            .await
            .unwrap_err();
        let reason = error.rejection.as_ref().map(|rejection| rejection.reason);
        assert_eq!(reason, Some(DbRejectReason::ReadOnly), "{sql}: {error:?}");
        assert_unchanged(&admin).await;
    }
    let error = pg
        .run("tab", &id, database, "SELECT nextval('s')", None, None)
        .await
        .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("25006"), "{error:?}");
    assert_unchanged(&admin).await;
    for (sql, expected) in [
        ("/* COMMIT */ SELECT 1", "1"),
        ("SELECT 'COMMIT'", "COMMIT"),
        ("SELECT $x$ ; COMMIT ; $x$", " ; COMMIT ; "),
    ] {
        let result = pg.run("tab", &id, database, sql, None, None).await.unwrap();
        assert_eq!(result.results[0].rows[0][0].as_deref(), Some(expected));
        assert_unchanged(&admin).await;
    }
}

async fn assert_unchanged(admin: &Client) {
    let row = admin.query_one("SELECT count(*), sum(a), (SELECT last_value FROM s), (SELECT is_called FROM s), to_regclass('x') IS NULL FROM t", &[]).await.unwrap();
    assert_eq!(
        (
            row.get::<_, i64>(0),
            row.get::<_, i64>(1),
            row.get::<_, i64>(2),
            row.get::<_, bool>(3),
            row.get::<_, bool>(4)
        ),
        (2, 3, 1, false, true)
    );
}

// S-DB-3
#[tokio::test]
async fn parser_settings_override_database_defaults_at_startup() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_parser_startup";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    admin
        .batch_execute(&format!(
            "ALTER DATABASE {database} SET standard_conforming_strings = off"
        ))
        .await
        .unwrap();
    let baseline = cluster.client(database).await;
    let row = baseline
        .query_one("SHOW standard_conforming_strings", &[])
        .await
        .unwrap();
    assert_eq!(row.get::<_, String>(0), "off");

    let run = pg
        .run(
            "tab",
            &id,
            database,
            r"SELECT current_setting('standard_conforming_strings'),
                      current_setting('client_encoding'),
                      (SELECT reset_val FROM pg_settings WHERE name = 'standard_conforming_strings'),
                      'a\nb'",
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        run.results[0].rows[0],
        [Some("on"), Some("UTF8"), Some("on"), Some(r"a\nb")].map(|s| s.map(str::to_owned))
    );
}

// S-DB-3
#[tokio::test]
async fn paging_releases_the_cursor_on_last_page_rerun_and_close() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_pages";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    let sql = "SELECT i FROM generate_series(1,2500) AS i ORDER BY i";
    let first = pg.run("tab", &id, database, sql, None, None).await.unwrap();
    assert_eq!(first.results[0].rows.len(), 1000);
    assert!(first.results[0].has_more);
    let second = pg.fetch("tab").await.unwrap();
    assert_eq!(second.rows[0][0].as_deref(), Some("1001"));
    assert_eq!(second.rows.len(), 1000);
    assert!(second.has_more);
    let last = pg.fetch("tab").await.unwrap();
    assert_eq!(last.rows[0][0].as_deref(), Some("2001"));
    assert_eq!(last.rows.len(), 500);
    assert!(!last.has_more);
    assert_eq!(
        pg.fetch("tab").await.unwrap_err().kind,
        DbErrorKind::Expired
    );
    wait_for_backends(&admin, (1, 0)).await;

    pg.run("tab", &id, database, sql, None, None).await.unwrap();
    pg.run("tab", &id, database, "SELECT 42", None, None)
        .await
        .unwrap();
    assert_eq!(
        pg.fetch("tab").await.unwrap_err().kind,
        DbErrorKind::Expired
    );
    pg.run("tab", &id, database, sql, None, None).await.unwrap();
    pg.close_tab("tab").await.unwrap();
    wait_for_backends(&admin, (0, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn writes_commit_atomically_and_vacuum_runs_alone() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_writes";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    let result = pg
        .run(
            "tab",
            &id,
            database,
            "UPDATE t SET a=a+2; UPDATE t SET a=a*2",
            None,
            None,
        )
        .await
        .unwrap();
    assert!(!result.read_only);
    assert_eq!(
        result
            .results
            .iter()
            .map(|r| r.rows_affected)
            .collect::<Vec<_>>(),
        [Some(2), Some(2)]
    );
    assert_eq!(table_sum(&admin).await, 14);
    let error = pg
        .run(
            "tab",
            &id,
            database,
            "UPDATE t SET a=0; SELECT 1/0",
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("22012"));
    assert_eq!(table_sum(&admin).await, 14);
    pg.run("tab", &id, database, "VACUUM t", None, None)
        .await
        .unwrap();
    let error = pg
        .run("tab", &id, database, "VACUUM t; SELECT 1", None, None)
        .await
        .unwrap_err();
    assert_eq!(
        error.rejection.unwrap().reason,
        DbRejectReason::MustRunAlone
    );
}

// S-DB-3
#[tokio::test]
async fn write_runs_restore_statement_timeout_on_the_same_backend() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_restore_timeout";
    let (pg, id, _) = setup(&cluster, database, true).await;
    let original = pg
        .run("tab", &id, database, "SELECT pg_backend_pid()", None, None)
        .await
        .unwrap();
    for sql in ["DISCARD ALL", "RESET ALL", "SET statement_timeout = 0"] {
        pg.run("tab", &id, database, sql, None, None).await.unwrap();
        let run = pg
            .run(
                "tab",
                &id,
                database,
                "SHOW statement_timeout; SELECT pg_backend_pid()",
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(run.results[1].rows, original.results[0].rows);
        assert_eq!(run.results[0].rows[0][0].as_deref(), Some("5min"), "{sql}");
    }
}

// S-DB-3
#[tokio::test]
async fn returning_statements_report_rows_affected_in_write_runs() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_returning";
    let (pg, id, _) = setup(&cluster, database, true).await;
    let run = pg
        .run(
            "tab",
            &id,
            database,
            "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d LIMIT 1;
             INSERT INTO t VALUES (3), (4), (5) RETURNING a;
             WITH d AS (SELECT 5 AS a) DELETE FROM t USING d WHERE t.a < d.a RETURNING t.a;
             SELECT a FROM t",
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        run.results
            .iter()
            .map(|result| (result.rows.len(), result.rows_affected))
            .collect::<Vec<_>>(),
        [(1, None), (3, Some(3)), (2, Some(2)), (1, None)]
    );
}

async fn wait_for_sleep(admin: &Client) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if query_is_sleeping(admin).await {
            return;
        }
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn query_is_sleeping(admin: &Client) -> bool {
    admin.query_one("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE application_name = 'Termplex' AND datname = current_database() AND state = 'active' AND wait_event = 'PgSleep')", &[]).await.unwrap().get(0)
}

// S-DB-3
#[tokio::test]
async fn cancelling_or_closing_before_polling_run_prevents_inserts() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_pending_write";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    for _ in 0..50 {
        let running = pg.run(
            "tab",
            &id,
            database,
            "INSERT INTO t VALUES (99)",
            None,
            None,
        );
        let cancel = pg.cancel("tab");
        assert_eq!(running.await.unwrap_err().kind, DbErrorKind::Cancelled);
        cancel.await.unwrap();

        let running = pg.run(
            "tab",
            &id,
            database,
            "INSERT INTO t VALUES (99)",
            None,
            None,
        );
        let close = pg.close_tab("tab");
        assert_eq!(running.await.unwrap_err().kind, DbErrorKind::Closed);
        close.await.unwrap();
    }
    let inserted: i64 = admin
        .query_one("SELECT count(*) FROM t WHERE a = 99", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(inserted, 0);
    // a closed backend leaves pg_stat_activity a moment after its connection closes
    wait_for_backends(&admin, (0, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn cancelling_or_closing_before_polling_fetch_stops_the_page() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_pending_fetch";
    let (pg, id, _) = setup(&cluster, database, false).await;
    let sql = "SELECT generate_series(1, 2500)";
    pg.run("tab", &id, database, sql, None, None).await.unwrap();
    let fetching = pg.fetch("tab");
    let cancel = pg.cancel("tab");
    assert_eq!(fetching.await.unwrap_err().kind, DbErrorKind::Cancelled);
    cancel.await.unwrap();

    pg.run("tab", &id, database, sql, None, None).await.unwrap();
    let fetching = pg.fetch("tab");
    let close = pg.close_tab("tab");
    assert_eq!(fetching.await.unwrap_err().kind, DbErrorKind::Closed);
    close.await.unwrap();
    assert_eq!(
        pg.fetch("tab").await.unwrap_err().kind,
        DbErrorKind::Expired
    );
}

// S-DB-3
#[tokio::test]
async fn cancelling_during_cursor_cleanup_prevents_the_next_statement() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_cancel_preparation";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    pg.run(
        "tab",
        &id,
        database,
        "SELECT generate_series(1,1200)",
        None,
        None,
    )
    .await
    .unwrap();
    let (preparing, resume) = pg.pause_tab_preparation("tab", false);
    let running = pg.run(
        "tab",
        &id,
        database,
        "INSERT INTO t VALUES (99)",
        None,
        None,
    );
    let (result, ()) = tokio::join!(running, async {
        tokio::time::timeout(Duration::from_secs(2), preparing)
            .await
            .unwrap()
            .unwrap();
        pg.cancel("tab").await.unwrap();
        resume.send(()).unwrap();
    });
    assert_eq!(result.unwrap_err().kind, DbErrorKind::Cancelled);
    let inserted: i64 = admin
        .query_one("SELECT count(*) FROM t WHERE a = 99", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(inserted, 0);
}

// S-DB-3
#[tokio::test]
async fn closing_a_running_tab_cancels_the_backend_and_releases_the_slot() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_close_active";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    for tab in 2..=8 {
        pg.run(&tab.to_string(), &id, database, "SELECT 1", None, None)
            .await
            .unwrap();
    }
    let running = pg.run("1", &id, database, "SELECT pg_sleep(30)", None, None);
    let (result, ()) = tokio::join!(running, async {
        wait_for_sleep(&admin).await;
        let full = pg
            .run("9", &id, database, "SELECT 1", None, None)
            .await
            .unwrap_err();
        assert_eq!(full.message, "too many open query tabs for this connection");
        tokio::time::timeout(Duration::from_secs(6), pg.close_tab("1"))
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while query_is_sleeping(&admin).await {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("PostgreSQL is still executing the closed tab's query");
        pg.run("9", &id, database, "SELECT 1", None, None)
            .await
            .unwrap();
    });
    let error = result.unwrap_err();
    assert_eq!(
        (error.kind, error.sqlstate.as_deref()),
        (DbErrorKind::Cancelled, Some("57014"))
    );
}

// S-DB-3
#[tokio::test]
async fn closing_during_a_database_switch_does_not_open_the_replacement() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_close_switch";
    let other = "run_close_switch_target";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    cluster
        .client("postgres")
        .await
        .batch_execute(&format!("CREATE DATABASE {other}"))
        .await
        .unwrap();
    let other_admin = cluster.client(other).await;
    other_admin
        .batch_execute("CREATE TABLE probe(a int)")
        .await
        .unwrap();
    pg.run("tab", &id, database, "SELECT 1", None, None)
        .await
        .unwrap();
    let (switching, resume) = pg.pause_tab_preparation("tab", true);
    let running = pg.run(
        "tab",
        &id,
        other,
        "INSERT INTO probe VALUES (1)",
        None,
        None,
    );
    let (result, ()) = tokio::join!(running, async {
        tokio::time::timeout(Duration::from_secs(2), switching)
            .await
            .unwrap()
            .unwrap();
        // the switch closed the old connection; Postgres drops it from pg_stat_activity a moment later
        wait_for_backends(&admin, (0, 0)).await;
        // The close records its intent before awaiting the busy tab's permit.
        let closing = pg.close_tab("tab");
        tokio::pin!(closing);
        // An implementation may finish closing immediately or wait for the switching run.
        tokio::select! {
            biased;
            result = &mut closing => { result.unwrap(); resume.send(()).unwrap(); }
            _ = std::future::ready(()) => {
                resume.send(()).unwrap();
                closing.await.unwrap();
            }
        }
    });
    let error = result.unwrap_err();
    assert_eq!(
        (error.kind, error.message.as_str()),
        (DbErrorKind::Closed, "the query tab was closed")
    );
    assert_eq!(backend_counts(&other_admin).await, (0, 0));
    let inserted: i64 = other_admin
        .query_one("SELECT count(*) FROM probe", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(inserted, 0);
}

// S-DB-3
#[tokio::test]
async fn cancels_within_one_second_and_allows_the_next_run() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_cancel";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    let running = tokio::spawn({
        let (pg, id) = (pg.clone(), id.clone());
        async move {
            pg.run("tab", &id, database, "SELECT pg_sleep(30)", None, None)
                .await
        }
    });
    wait_for_sleep(&admin).await;
    assert_eq!(
        pg.run("tab", &id, database, "SELECT 1", None, None)
            .await
            .unwrap_err()
            .kind,
        DbErrorKind::Invalid
    );
    assert_eq!(
        pg.fetch("tab").await.unwrap_err().kind,
        DbErrorKind::Invalid
    );
    let error = tokio::time::timeout(Duration::from_secs(1), async {
        pg.cancel("tab").await.unwrap();
        running.await.unwrap().unwrap_err()
    })
    .await
    .unwrap();
    assert_eq!(error.kind, DbErrorKind::Cancelled);
    assert_eq!(error.sqlstate.as_deref(), Some("57014"));
    assert!(pg
        .run("tab", &id, database, "SELECT 42", None, None)
        .await
        .is_ok());
}

// S-DB-3
#[tokio::test]
async fn cancel_does_not_reach_later_runs_or_reuse_the_cancelled_backend() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_cancel_generation";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    let query = "SELECT 1, pg_backend_pid()";
    let mut previous = pg
        .run("tab", &id, database, query, None, None)
        .await
        .unwrap();
    for _ in 0..20 {
        let running = tokio::spawn({
            let (pg, id) = (pg.clone(), id.clone());
            async move {
                pg.run("tab", &id, database, "SELECT pg_sleep(30)", None, None)
                    .await
            }
        });
        wait_for_sleep(&admin).await;
        pg.cancel("tab").await.unwrap();
        assert_eq!(
            running.await.unwrap().unwrap_err().kind,
            DbErrorKind::Cancelled
        );
        let next = pg
            .run("tab", &id, database, query, None, None)
            .await
            .unwrap();
        assert_eq!(next.results[0].rows[0][0].as_deref(), Some("1"));
        assert_ne!(next.results[0].rows[0][1], previous.results[0].rows[0][1]);
        previous = next;
    }

    let delayed_cancel = pg.cancel("tab");
    let running = tokio::spawn({
        let (pg, id) = (pg.clone(), id.clone());
        async move {
            pg.run("tab", &id, database, "SELECT pg_sleep(1), 1", None, None)
                .await
        }
    });
    wait_for_sleep(&admin).await;
    delayed_cancel.await.unwrap();
    let run = running.await.unwrap().unwrap();
    assert_eq!(run.results[0].rows[0][1].as_deref(), Some("1"));
}

// S-DB-3
#[tokio::test]
async fn statement_and_lock_timeouts_are_not_user_cancellation() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_timeout";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    let error = pg
        .run(
            "tab",
            &id,
            database,
            "SET statement_timeout = '200ms'; SELECT pg_sleep(5)",
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind, error.sqlstate.as_deref()),
        (DbErrorKind::Timeout, Some("57014"))
    );
    admin
        .batch_execute("BEGIN; LOCK TABLE t IN ACCESS EXCLUSIVE MODE")
        .await
        .unwrap();
    let error = pg
        .run(
            "tab",
            &id,
            database,
            "SET lock_timeout = '150ms'; SELECT * FROM t",
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind, error.sqlstate.as_deref()),
        (DbErrorKind::Timeout, Some("55P03"))
    );
    admin.batch_execute("ROLLBACK").await.unwrap();
}

// S-DB-3
#[tokio::test]
async fn lock_not_available_keeps_sqlstate_and_maps_to_timeout() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_nowait";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    admin
        .batch_execute("BEGIN; LOCK TABLE t IN ACCESS EXCLUSIVE MODE")
        .await
        .unwrap();
    let error = pg
        .run(
            "tab",
            &id,
            database,
            "LOCK TABLE t IN ACCESS EXCLUSIVE MODE NOWAIT",
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind, error.sqlstate.as_deref()),
        (DbErrorKind::Timeout, Some("55P03"))
    );
    admin.batch_execute("ROLLBACK").await.unwrap();
    wait_for_backends(&admin, (1, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn errors_keep_the_script_position_and_the_execution_sqlstate() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_position";
    let (pg, id, _) = setup(&cluster, database, false).await;
    let sql = "SELECT '😀'; -- comment\n SELECT '😀', missing_column";
    let expected = sql[..sql.find("missing_column").unwrap()]
        .encode_utf16()
        .count() as u32
        + 1;
    let error = pg
        .run("tab", &id, database, sql, None, None)
        .await
        .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("42703"));
    assert_eq!(error.position, Some(expected));

    let sql = "SELECT '😀', missing_column";
    let expected = sql[..sql.find("missing_column").unwrap()]
        .encode_utf16()
        .count() as u32
        + 1;
    let error = pg
        .run(
            "tab",
            &id,
            database,
            sql,
            Some(DbExplain { analyze: false }),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("42703"));
    assert_eq!(error.position, Some(expected));
    let error = pg
        .run("tab", &id, database, "SELECT $1::int; SELECT 1", None, None)
        .await
        .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("42P02"));
}

// S-DB-3
#[tokio::test]
async fn notices_reach_write_runs_read_runs_and_fetches() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_notices";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    let run = pg
        .run(
            "write",
            &id,
            database,
            "DO $$BEGIN RAISE NOTICE 'hi' USING DETAIL = 'detail', HINT = 'hint'; END$$",
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            run.notices[0].severity.as_str(),
            run.notices[0].message.as_str(),
            run.notices[0].detail.as_deref(),
            run.notices[0].hint.as_deref()
        ),
        ("NOTICE", "hi", Some("detail"), Some("hint"))
    );
    admin.batch_execute("CREATE FUNCTION greet(i int) RETURNS int LANGUAGE plpgsql AS $$BEGIN IF i IN (1, 1001) THEN RAISE NOTICE 'row %', i; END IF; RETURN i; END$$").await.unwrap();
    let reader = pg
        .save(cluster.input(database), false)
        .await
        .unwrap()
        .connection;
    let run = pg
        .run(
            "read",
            &reader.id,
            database,
            "SELECT greet(i) FROM generate_series(1,1100) i",
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(run.notices[0].message, "row 1");
    assert_eq!(
        pg.fetch("read").await.unwrap().notices[0].message,
        "row 1001"
    );
}

// S-DB-3
#[tokio::test]
async fn explain_returns_json_and_analyze_delete_always_rolls_back() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_explain";
    let (pg, id, admin) = setup(&cluster, database, true).await;
    for (sql, analyze) in [("SELECT * FROM t", false), ("DELETE FROM t", true)] {
        let run = pg
            .run("tab", &id, database, sql, Some(DbExplain { analyze }), None)
            .await
            .unwrap();
        assert!(run.results.is_empty());
        let plan: serde_json::Value = serde_json::from_str(&run.plan.unwrap()).unwrap();
        assert!(plan[0]["Plan"].is_object());
        assert_unchanged(&admin).await;
    }
    assert_eq!(
        pg.run(
            "tab",
            &id,
            database,
            "SELECT 1; SELECT 2",
            Some(DbExplain { analyze: false }),
            None
        )
        .await
        .unwrap_err()
        .kind,
        DbErrorKind::Invalid
    );
}

// S-DB-11
#[tokio::test]
async fn explain_analyze_includes_buffers() {
    let cluster = cluster().expect("M17 validation requires AC_PG_BIN");
    let database = "run_explain_buffers";
    let (pg, id, _admin) = setup(&cluster, database, false).await;
    let run = pg
        .run(
            "buffers",
            &id,
            database,
            "SELECT * FROM t",
            Some(DbExplain { analyze: true }),
            None,
        )
        .await
        .unwrap();
    let plan: serde_json::Value = serde_json::from_str(&run.plan.unwrap()).unwrap();
    assert!(plan[0]["Plan"]["Shared Hit Blocks"].as_u64().is_some());
}

// S-DB-3
#[tokio::test]
async fn returns_postgres_types_and_text_and_caps_buffered_results() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_types";
    let (pg, id, _) = setup(&cluster, database, false).await;
    let run = pg.run("tab", &id, database, "SET LOCAL TIME ZONE 'UTC'; SELECT 1::int4 AS i, 'abc'::text, true, false, 1.20::numeric, TIMESTAMPTZ '2026-01-01 12:00:00+00', '{\"a\":1}'::json, ARRAY[1,2], NULL::text", None, None).await.unwrap();
    let result = &run.results[1];
    assert_eq!(result.columns[0].name, "i");
    assert_eq!(
        result
            .columns
            .iter()
            .map(|c| c.type_name.as_str())
            .collect::<Vec<_>>(),
        [
            "int4",
            "text",
            "bool",
            "bool",
            "numeric",
            "timestamptz",
            "json",
            "_int4",
            "text"
        ]
    );
    assert_eq!(
        result.rows[0]
            .iter()
            .map(Option::as_deref)
            .collect::<Vec<_>>(),
        [
            Some("1"),
            Some("abc"),
            Some("t"),
            Some("f"),
            Some("1.20"),
            Some("2026-01-01 12:00:00+00"),
            Some("{\"a\":1}"),
            Some("{1,2}"),
            None
        ]
    );
    assert_eq!(result.rows_affected, None);
    let run = pg
        .run(
            "tab",
            &id,
            database,
            "SELECT generate_series(1,10001); SELECT 1",
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(run.results[0].rows.len(), 10000);
    assert!(run.results[0].truncated && !run.results[0].has_more);
}

// S-DB-3
#[tokio::test]
async fn history_records_every_run_and_paginates_newest_first() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_history";
    let (pg, id, _) = setup(&cluster, database, false).await;
    for sql in ["SELECT 1", "SELECT 1/0", "COMMIT"] {
        let _ = pg.run("tab", &id, database, sql, None, None).await;
    }
    let all = pg.history(&id, i64::MAX, None).unwrap();
    assert_eq!(
        all.iter().map(|row| row.sql.as_str()).collect::<Vec<_>>(),
        ["COMMIT", "SELECT 1/0", "SELECT 1"]
    );
    assert_eq!(all[0].source, DbQuerySource::User);
    assert!(all[0].session_id.is_none() && all[0].error.is_some());
    assert!(all[1].error.is_some());
    assert_eq!(all[2].rows, Some(1));
    assert!(all.iter().all(|row| row.duration_ms.is_some()
        && chrono::DateTime::parse_from_rfc3339(&row.started_at).is_ok()));
    assert_eq!(pg.history(&id, 0, None).unwrap(), all[..1]);
    assert_eq!(pg.history(&id, -10, None).unwrap(), all[..1]);
    assert_eq!(pg.history(&id, 500, Some(&all[0].id)).unwrap(), all[1..]);
    for _ in 0..500 {
        assert_eq!(
            pg.run("tab", &id, database, "COMMIT", None, None)
                .await
                .unwrap_err()
                .kind,
            DbErrorKind::Rejected,
        );
    }
    assert_eq!(pg.history(&id, i64::MAX, None).unwrap().len(), 500);
}

// S-DB-3
#[tokio::test]
async fn inactive_cursor_and_tab_close_at_their_own_deadlines() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_idle";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    pg.set_tab_timeouts("tab", Duration::from_millis(40), Duration::from_millis(400));
    pg.run(
        "tab",
        &id,
        database,
        "SELECT generate_series(1,1100)",
        None,
        None,
    )
    .await
    .unwrap();
    wait_for_backends(&admin, (1, 0)).await;
    assert_eq!(
        pg.fetch("tab").await.unwrap_err().kind,
        DbErrorKind::Expired
    );
    wait_for_backends(&admin, (0, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn cleanup_deadline_closes_the_backend_after_rerun_expiry_close_and_error() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_cleanup_deadline";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    let query = "SELECT generate_series(1,1200), pg_backend_pid()";
    let deadline = Duration::from_millis(40);
    let stall = Duration::from_secs(3);
    pg.set_tab_cleanup_timing("rerun", deadline, stall);
    let first = pg
        .run("rerun", &id, database, query, None, None)
        .await
        .unwrap();
    let error = tokio::time::timeout(
        Duration::from_secs(1),
        pg.run("rerun", &id, database, query, None, None),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(error.kind, DbErrorKind::Timeout);
    wait_for_backends(&admin, (0, 0)).await;
    let fresh = pg
        .run("rerun", &id, database, query, None, None)
        .await
        .unwrap();
    assert_ne!(first.results[0].rows[0][1], fresh.results[0].rows[0][1]);
    pg.close_tab("rerun").await.unwrap();

    pg.set_tab_timeouts(
        "expire",
        Duration::from_millis(100),
        Duration::from_secs(10),
    );
    pg.set_tab_cleanup_timing("expire", deadline, stall);
    pg.run("expire", &id, database, query, None, None)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(1), wait_for_backends(&admin, (0, 0)))
        .await
        .unwrap();
    assert_eq!(
        pg.fetch("expire").await.unwrap_err().kind,
        DbErrorKind::Expired
    );

    pg.set_tab_cleanup_timing("close", deadline, stall);
    pg.run("close", &id, database, query, None, None)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(1), pg.close_tab("close"))
        .await
        .unwrap()
        .unwrap();
    wait_for_backends(&admin, (0, 0)).await;

    pg.set_tab_cleanup_timing("error", deadline, stall);
    let error = tokio::time::timeout(
        Duration::from_secs(1),
        pg.run("error", &id, database, "SELECT 1/0", None, None),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(error.sqlstate.as_deref(), Some("22012"));
    wait_for_backends(&admin, (0, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn closing_tab_keeps_its_slot_until_the_backend_stops() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_closing_slot";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    let query = "SELECT generate_series(1,1200)";
    pg.set_tab_cleanup_timing("0", Duration::from_secs(1), Duration::from_millis(300));
    for tab in 0..8 {
        pg.run(&tab.to_string(), &id, database, query, None, None)
            .await
            .unwrap();
    }
    wait_for_backends(&admin, (8, 8)).await;

    let (closed, (), ()) = tokio::join!(
        biased;
        pg.close_tab("0"),
        async {
            let error = pg.run("9", &id, database, query, None, None).await.unwrap_err();
            assert_eq!(error.message, "too many open query tabs for this connection");
            let error = pg.run("0", &id, database, query, None, None).await.unwrap_err();
            assert_eq!(error.message, "a query is already running in this tab");
        },
        async {
            for _ in 0..20 {
                assert!(backend_counts(&admin).await.0 <= 8);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        },
    );
    closed.unwrap();
    pg.run("9", &id, database, query, None, None).await.unwrap();
    wait_for_backends(&admin, (8, 8)).await;
}

// S-DB-3
#[tokio::test]
async fn tab_connections_are_bounded_and_closed_when_the_saved_connection_changes() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_lifecycle";
    let other = "run_lifecycle_target";
    let (pg, id, admin) = setup(&cluster, database, false).await;
    cluster
        .client("postgres")
        .await
        .batch_execute(&format!("CREATE DATABASE {other}"))
        .await
        .unwrap();
    let other_admin = cluster.client(other).await;
    assert_eq!(backend_counts(&admin).await, (0, 0));
    pg.cancel("unknown").await.unwrap();
    pg.close_tab("unknown").await.unwrap();
    assert_eq!(
        pg.fetch("unknown").await.unwrap_err().kind,
        DbErrorKind::Expired
    );
    for tab in 0..8 {
        pg.run(
            &tab.to_string(),
            &id,
            database,
            "SELECT generate_series(1, 1200)",
            None,
            None,
        )
        .await
        .unwrap();
    }
    let error = pg
        .run("ninth", &id, database, "SELECT 1", None, None)
        .await
        .unwrap_err();
    assert_eq!(error.kind, DbErrorKind::Invalid);
    assert_eq!(
        error.message,
        "too many open query tabs for this connection"
    );
    wait_for_backends(&admin, (8, 8)).await;

    pg.run("0", &id, other, "SELECT 1", None, None)
        .await
        .unwrap();
    wait_for_backends(&admin, (7, 7)).await;
    wait_for_backends(&other_admin, (1, 0)).await;
    pg.disconnect(&id);
    wait_for_backends(&admin, (0, 0)).await;
    wait_for_backends(&other_admin, (0, 0)).await;
    assert_eq!(pg.fetch("1").await.unwrap_err().kind, DbErrorKind::Expired);

    pg.run(
        "0",
        &id,
        database,
        "SELECT generate_series(1, 1200)",
        None,
        None,
    )
    .await
    .unwrap();
    let mut input = cluster.input(database);
    input.id = Some(id.clone());
    input.write_enabled = true;
    pg.save(input, false).await.unwrap();
    wait_for_backends(&admin, (0, 0)).await;
    pg.run("0", &id, database, "UPDATE t SET a = 10", None, None)
        .await
        .unwrap();
    assert_eq!(table_sum(&admin).await, 20);
    pg.close_all();
    wait_for_backends(&admin, (0, 0)).await;

    pg.run(
        "0",
        &id,
        database,
        "SELECT generate_series(1, 1200)",
        None,
        None,
    )
    .await
    .unwrap();
    pg.delete(&id).unwrap();
    wait_for_backends(&admin, (0, 0)).await;
}

// S-DB-3
#[tokio::test]
async fn first_page_of_one_thousand_rows_and_ten_columns() {
    let Some(cluster) = cluster() else {
        return;
    };
    let database = "run_perf";
    let (pg, id, _) = setup(&cluster, database, false).await;
    pg.run("tab", &id, database, "SELECT 1", None, None)
        .await
        .unwrap();
    let started = Instant::now();
    let result = pg
        .run(
            "tab",
            &id,
            database,
            "SELECT i, i+1, i+2, i+3, i+4, i+5, i+6, i+7, i+8, i+9 FROM generate_series(1,2500) i",
            None,
            None,
        )
        .await
        .unwrap();
    let elapsed = started.elapsed();
    println!(
        "pgclient first page (1000 rows × 10 columns): {:.2?}",
        elapsed
    );
    assert_eq!(result.results[0].columns.len(), 10);
    assert_eq!(result.results[0].rows.len(), 1000);
    assert!(result.results[0].has_more);
}
