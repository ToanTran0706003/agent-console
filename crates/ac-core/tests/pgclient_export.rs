#![cfg(feature = "testing")]

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::db::Db;
use ac_core::pgclient::export::DbExportFormat::{Csv, Json, Markdown};
use ac_core::pgclient::model::DbErrorKind;
use ac_core::pgclient::secrets::MemoryStore;
use ac_core::pgclient::test_cluster::cluster;
use ac_core::pgclient::PgClient;
use tokio_postgres::SimpleQueryMessage;

fn service() -> (tokio::runtime::Runtime, Arc<Db>, Arc<PgClient>) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let pg = PgClient::new(
        db.clone(),
        Arc::new(MemoryStore::default()),
        rt.handle().clone(),
    );
    (rt, db, pg)
}

// Read the exported dialect, retaining the distinction between bare and quoted empty fields.
fn csv_records(text: &str) -> Vec<Vec<Option<String>>> {
    let mut text = text.strip_prefix('\u{feff}').unwrap();
    let mut records = Vec::new();
    while !text.is_empty() {
        let mut record = Vec::new();
        loop {
            if let Some(quoted) = text.strip_prefix('"') {
                let mut rest = quoted;
                let mut value = String::new();
                loop {
                    let (prefix, suffix) = rest.split_once('"').unwrap();
                    value.push_str(prefix);
                    if let Some(next) = suffix.strip_prefix('"') {
                        value.push('"');
                        rest = next;
                    } else {
                        text = suffix;
                        break;
                    }
                }
                record.push(Some(value));
            } else {
                let end = text.find([',', '\r', '\n', '"']).unwrap();
                record.push((end != 0).then(|| text[..end].to_owned()));
                text = &text[end..];
            }
            if let Some(rest) = text.strip_prefix(',') {
                text = rest;
            } else {
                text = text.strip_prefix("\r\n").unwrap();
                break;
            }
        }
        records.push(record);
    }
    records
}

// S-DB-3
#[test]
fn export_csv_and_json_match_2500_rows_of_server_text() {
    let Some(cluster) = cluster() else { return };
    let (rt, _, pg) = service();
    rt.block_on(async {
        let saved = pg
            .save(cluster.input("postgres"), false)
            .await
            .unwrap()
            .connection;
        let client = cluster.client("postgres").await;
        let sql = r#"SELECT n AS id,
            CASE WHEN n % 2 = 0 THEN n || E',Tiếng Việt 😀 "x"\r\n' ELSE '' END AS note,
            NULL::text AS absent, n % 2 = 0 AS flag, (n / 100.0)::numeric(9, 2) AS amount,
            timestamptz '2026-11-18 12:30+00' + n * interval '1 second' AS stamp
            FROM generate_series(1, 2500) AS n ORDER BY n"#;
        let columns = ["id", "note", "absent", "flag", "amount", "stamp"];
        let expected: Vec<Vec<_>> = client
            .simple_query(sql)
            .await
            .unwrap()
            .iter()
            .filter_map(|msg| match msg {
                SimpleQueryMessage::Row(row) => Some(
                    (0..columns.len())
                        .map(|i| row.get(i).map(str::to_owned))
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(expected.len(), 2500);

        let dir = tempfile::tempdir().unwrap();
        for (format, name) in [(Csv, "sample.csv"), (Json, "sample.json")] {
            let path = dir.path().join(name);
            fs::write(&path, "old contents").unwrap();
            let done = pg
                .export("export-test", &saved.id, "postgres", sql, format, &path)
                .await
                .unwrap();
            let text = fs::read_to_string(path).unwrap();
            assert_eq!((done.rows, done.bytes), (2500, text.len() as u64));
            assert!(no_part(dir.path()));
            if format == Csv {
                let csv = csv_records(&text);
                assert_eq!(csv[0], columns.map(|name| Some(name.to_owned())));
                assert_eq!(csv[1..], expected);
            } else {
                let json: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
                assert_eq!(json.len(), expected.len());
                for (object, row) in json.iter().zip(&expected) {
                    assert_eq!(object.as_object().unwrap().len(), columns.len());
                    for (name, value) in columns.iter().zip(row) {
                        assert_eq!(object[*name], serde_json::json!(value));
                    }
                }
                assert!(text.starts_with(
                    r#"[{"id":"1","note":"","absent":null,"flag":"f","amount":"0.01","stamp":"#
                ));
            }
        }
    });
}

// S-DB-3
#[test]
fn export_empty_results_and_duplicate_json_columns() {
    let Some(cluster) = cluster() else { return };
    let (rt, _, pg) = service();
    rt.block_on(async {
        let saved = pg
            .save(cluster.input("postgres"), false)
            .await
            .unwrap()
            .connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty");
        for (format, expected) in [(Csv, "\u{feff}id,message\r\n"), (Json, "[]")] {
            let done = pg
                .export(
                    "export-test",
                    &saved.id,
                    "postgres",
                    "SELECT 1 AS id, '' AS message WHERE false",
                    format,
                    &path,
                )
                .await
                .unwrap();
            assert_eq!((done.rows, done.bytes), (0, expected.len() as u64));
            assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        }
        pg.export(
            "export-test",
            &saved.id,
            "postgres",
            "/* comment 😀 */ SELECT 'á' AS x, 'b' AS x, 'c' AS x; -- end",
            Json,
            &path,
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"[{"x":"á","x_2":"b","x_3":"c"}]"#
        );
    });
}

// S-DB-3 S-DB-12
#[test]
fn export_refuses_write_or_script() {
    let Some(cluster) = cluster() else { return };
    let (rt, db, pg) = service();
    rt.block_on(async {
        let saved = pg.save(cluster.input("postgres"), false).await.unwrap().connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("result");
        let rejected = ["DELETE FROM t", "COMMIT; SELECT 1", "SELECT 1; SELECT 2"];
        for sql in rejected {
            let error = pg.export("export-test", &saved.id, "postgres", sql, Csv, &path).await.unwrap_err();
            assert_eq!(error.kind, DbErrorKind::Invalid);
            assert_eq!(error.message, "export needs one SELECT, VALUES, TABLE or WITH … SELECT");
            assert!(!path.exists() && no_part(dir.path()));
        }
        let error = pg.export("export-test", &saved.id, "postgres", "SELECT set_config('application_name', 'changed', false)", Csv, &path).await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Invalid);
        assert!(!path.exists() && no_part(dir.path()));
        let missing = dir.path().join("missing").join("result");
        assert_eq!(pg.export("export-test", &saved.id, "postgres", "SELECT 1", Csv, &missing).await.unwrap_err().kind, DbErrorKind::Invalid);
        let failed = "SELECT 1/0";
        let error = pg.export("export-test", &saved.id, "postgres", failed, Json, &path).await.unwrap_err();
        assert_eq!(error.sqlstate.as_deref(), Some("22012"));
        assert!(!path.exists() && no_part(dir.path()));

        let late_failure = "SELECT 1 / (1001 - n) FROM generate_series(1, 1001) n";
        fs::write(&path, "keep this file").unwrap();
        let error = pg.export("export-test", &saved.id, "postgres", late_failure, Csv, &path).await.unwrap_err();
        assert_eq!(error.sqlstate.as_deref(), Some("22012"));
        assert!(no_part(dir.path()));
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep this file");

        let success = "SELECT 1";
        pg.export("export-test", &saved.id, "postgres", success, Csv, &path).await.unwrap();
        let connection = db.conn();
        let mut query = connection.prepare(
            "SELECT sql, source, started_at, duration_ms, rows, error FROM db_query_history
             WHERE connection_id = ?1 AND sql IN ('SELECT 1/0', 'SELECT 1') AND (rows IS NOT NULL OR sql = 'SELECT 1/0')
             ORDER BY sql"
        ).unwrap();
        let history = query.query_map([&saved.id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, Option<i64>>(4)?, row.get::<_, Option<String>>(5)?))
        }).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(history.len(), 2);
        for entry in &history {
            assert_eq!(entry.1, "user");
            assert!(!entry.2.is_empty());
            assert!(entry.3 >= 0);
        }
        assert_eq!((&*history[0].0, history[0].4, history[0].5.as_deref()), (success, Some(1), None));
        assert_eq!((&*history[1].0, history[1].4, history[1].5.as_deref()), (failed, None, Some("division by zero")));
    });
}

// S-DB-3 S-DB-12
#[test]
fn export_runs_read_only() {
    let Some(cluster) = cluster() else { return };
    let (rt, _, pg) = service();
    rt.block_on(async {
        let database = "export_session";
        let admin = cluster.client("postgres").await;
        admin.batch_execute("CREATE DATABASE export_session").await.unwrap();
        let server = cluster.client(database).await;
        server.batch_execute("CREATE SEQUENCE export_seq").await.unwrap();
        let mut input = cluster.input(database);
        input.write_enabled = true;
        let saved = pg.save(input, false).await.unwrap().connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("modes.json");
        pg.export("export-test", &saved.id, database,
            "SELECT current_setting('default_transaction_read_only') AS default_mode, current_setting('transaction_read_only') AS tx_mode",
            Json, &path).await.unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"[{"default_mode":"on","tx_mode":"on"}]"#);

        let error = pg.export("export-test", &saved.id, database, "SELECT nextval('export_seq')", Json, &path).await.unwrap_err();
        assert_eq!(error.sqlstate.as_deref(), Some("25006"));
        assert!(!server.query_one("SELECT is_called FROM export_seq", &[]).await.unwrap().get::<_, bool>(0));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let count: i64 = admin.query_one(
                "SELECT count(*) FROM pg_stat_activity WHERE application_name = 'Agent Console' AND datname = $1",
                &[&database],
            ).await.unwrap().get(0);
            if count == 0 {
                break;
            }
            assert!(Instant::now() < deadline, "{count} export sessions remain");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    });
}

// S-DB-12
#[test]
fn export_markdown_escapes_pipes_and_newlines() {
    let cluster = cluster().expect("AC_PG_BIN must point to the temporary PostgreSQL binaries");
    let (rt, _, pg) = service();
    rt.block_on(async {
        let saved = pg.save(cluster.input("postgres"), false).await.unwrap().connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows.md");
        let sql = r#"SELECT E'a|b\r\nc\rd\ne' AS "head|line", NULL::text AS absent,
            E'\\|<script>&*x*' AS markup, 'Tiếng Việt 😀' AS unicode"#;
        let done = pg.export("markdown", &saved.id, "postgres", sql, Markdown, &path).await.unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, "| head\\|line | absent | markup | unicode |\n| --- | --- | --- | --- |\n| a\\|b<br>c<br>d<br>e |  | \\\\\\|&lt;script&gt;&amp;\\*x\\* | Tiếng Việt 😀 |\n");
        assert_eq!((done.rows, done.bytes), (1, text.len() as u64));
        assert!(no_part(dir.path()));
        let done = pg.export("markdown", &saved.id, "postgres", "SELECT 1 AS id WHERE false", Markdown, &path).await.unwrap();
        assert_eq!(done.rows, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), "| id |\n| --- |\n");
    });
}

// S-DB-12
#[test]
fn export_cancel_deletes_part_file() {
    let cluster = cluster().expect("AC_PG_BIN must point to the temporary PostgreSQL binaries");
    let (rt, _, pg) = service();
    rt.block_on(async {
        let server = cluster.client("postgres").await;
        server.batch_execute("CREATE DATABASE export_cancel").await.unwrap();
        let saved = pg.save(cluster.input("export_cancel"), false).await.unwrap().connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keep.csv");
        fs::write(&path, "previous export").unwrap();
        let other = dir.path().join("other.id.part");
        fs::write(&other, "other export").unwrap();
        let export = pg.export("cancel-export", &saved.id, "export_cancel",
            "SELECT n, pg_sleep(0.01) FROM generate_series(1, 1000) n /* m17_cancel_export */", Csv, &path);
        let job = tokio::spawn(export);
        let deadline = Instant::now() + Duration::from_secs(5);
        let pid: i32 = loop {
            let active = server.query_opt("SELECT pid FROM pg_stat_activity WHERE application_name = 'Agent Console' AND datname = 'export_cancel' AND state = 'active' AND query LIKE 'FETCH %'", &[]).await.unwrap();
            if let Some(active) = active { break active.get(0); }
            if job.is_finished() { panic!("export ended before its slow FETCH: {:?}", job.await); }
            assert!(Instant::now() < deadline, "export never reached PostgreSQL");
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        let start = Instant::now();
        pg.cancel("cancel-export").await.unwrap();
        let result = tokio::time::timeout(Duration::from_millis(950), job).await;
        assert!(result.is_ok(), "cancel did not stop export within one second");
        assert_eq!(result.unwrap().unwrap().unwrap_err().kind, DbErrorKind::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(1));
        while server.query_one("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1)", &[&pid]).await.unwrap().get::<_, bool>(0) {
            assert!(start.elapsed() < Duration::from_secs(1), "cancelled export backend still exists");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "previous export");
        assert_eq!(fs::read_to_string(&other).unwrap(), "other export");
        fs::remove_file(other).unwrap();
        assert!(no_part(dir.path()));
        pg.export("cancel-export", &saved.id, "export_cancel", "SELECT 1", Csv, &path).await.unwrap();
        assert!(no_part(dir.path()));
    });
}

// S-DB-12
#[test]
fn export_admission_preserves_cursor_and_observes_pre_poll_cancel_and_close() {
    let cluster = cluster().expect("AC_PG_BIN must point to the temporary PostgreSQL binaries");
    let (rt, _, pg) = service();
    rt.block_on(async {
        let saved = pg
            .save(cluster.input("postgres"), false)
            .await
            .unwrap()
            .connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows.csv");
        pg.run(
            "shared",
            &saved.id,
            "postgres",
            "SELECT generate_series(1, 2500)",
            None,
            None,
        )
        .await
        .unwrap();
        let pending = pg.export("shared", &saved.id, "postgres", "SELECT 42", Csv, &path);
        assert_eq!(
            pg.fetch("shared").await.unwrap_err().kind,
            DbErrorKind::Invalid
        );
        assert_eq!(
            pg.export("shared", &saved.id, "postgres", "SELECT 1", Csv, &path)
                .await
                .unwrap_err()
                .kind,
            DbErrorKind::Invalid
        );
        pg.cancel("shared").await.unwrap();
        assert_eq!(pending.await.unwrap_err().kind, DbErrorKind::Cancelled);
        assert!(!path.exists() && no_part(dir.path()));
        let page = pg.fetch("shared").await.unwrap();
        assert_eq!(page.rows.len(), 1000);
        assert_eq!(page.rows[0][0].as_deref(), Some("1001"));
        pg.export("shared", &saved.id, "postgres", "SELECT 42", Csv, &path)
            .await
            .unwrap();
        assert_eq!(pg.fetch("shared").await.unwrap().rows.len(), 500);
        pg.close_tab("shared").await.unwrap();
        for close in [false, true] {
            let pending = pg.export("closing", &saved.id, "postgres", "SELECT 42", Csv, &path);
            if close {
                pg.close_tab("closing").await.unwrap();
            } else {
                pg.disconnect(&saved.id);
            }
            assert_eq!(pending.await.unwrap_err().kind, DbErrorKind::Cancelled);
            assert!(no_part(dir.path()));
        }
    });
}

// S-DB-12: A locked partial file must not be reported as deleted.
#[cfg(windows)]
#[test]
fn export_reports_partial_cleanup_failure_instead_of_claiming_cancelled() {
    use std::os::windows::fs::OpenOptionsExt;
    let cluster = cluster().expect("temporary PostgreSQL binaries are required");
    let (rt, _, pg) = service();
    rt.block_on(async {
        let saved = pg
            .save(cluster.input("postgres"), false)
            .await
            .unwrap()
            .connection;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows.csv");
        let job = tokio::spawn(pg.export(
            "locked-part",
            &saved.id,
            "postgres",
            "SELECT pg_sleep(20)",
            Csv,
            &path,
        ));
        let deadline = Instant::now() + Duration::from_secs(5);
        let part = loop {
            if let Some(entry) = fs::read_dir(dir.path()).unwrap().next() {
                break entry.unwrap().path();
            }
            assert!(Instant::now() < deadline, "no export partial file");
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        // Allow the export's read/write handle, but deny delete while our test owns this handle.
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2)
            .open(&part)
            .unwrap();
        pg.cancel("locked-part").await.unwrap();
        let error = job.await.unwrap().unwrap_err();
        // Release and remove our own fixture before asserting, including on the RED path.
        drop(lock);
        fs::remove_file(&part).unwrap();
        assert_eq!(error.kind, DbErrorKind::Internal);
        assert!(error.message.contains("partial export"));
        assert!(!path.exists() && no_part(dir.path()));
    });
}

/// No export left a temporary `<name>.<id>.part` file behind.
fn no_part(dir: &std::path::Path) -> bool {
    fs::read_dir(dir).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".part")
    })
}
