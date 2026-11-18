//! Guard verdicts and rollback invariants for the private PostgreSQL fixture.
#![cfg(feature = "testing")]

use ac_core::pgclient::script::{check, DbGuard, DbRejectReason};
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use tokio_postgres::{Client, Config, NoTls};

use DbGuard::{Agent, ReadOnly};
use DbRejectReason::{
    AgentForbidden, Call, Copy, DoBlock, SessionChange, TransactionControl, Unsupported,
};

const GUARDS: [DbGuard; 2] = [ReadOnly, Agent];

// Both restricted guards reject these inputs with the same reason.
#[rustfmt::skip]
const REJECTED: &[(&str, DbRejectReason)] = &[
    ("COMMIT; DELETE FROM t", TransactionControl),
    ("bEgIn ReAd WrItE", TransactionControl),
    ("START TRANSACTION READ WRITE", TransactionControl),
    ("END; SELECT 1", TransactionControl),
    ("ROLLBACK", TransactionControl),
    ("ABORT", TransactionControl),
    ("SAVEPOINT mark", TransactionControl),
    ("RELEASE SAVEPOINT mark", TransactionControl),
    ("PREPARE TRANSACTION 'mark'", TransactionControl),
    ("COMMIT PREPARED 'mark'", TransactionControl),
    ("ROLLBACK PREPARED 'mark'", TransactionControl),
    ("SELECT 1 \\; COMMIT", TransactionControl),
    ("SET default_transaction_read_only = off", SessionChange),
    ("RESET default_transaction_read_only", SessionChange),
    ("SET transaction_read_only = off", SessionChange),
    ("RESET transaction_read_only", SessionChange),
    ("SET default_transaction_isolation = 'serializable'", SessionChange),
    ("RESET default_transaction_isolation", SessionChange),
    ("SET transaction_isolation = 'serializable'", SessionChange),
    ("RESET transaction_isolation", SessionChange),
    ("SET default_transaction_deferrable = on", SessionChange),
    ("RESET default_transaction_deferrable", SessionChange),
    ("SET transaction_deferrable = on", SessionChange),
    ("RESET transaction_deferrable", SessionChange),
    ("SET session_authorization = DEFAULT", SessionChange),
    ("RESET session_authorization", SessionChange),
    ("SET ROLE NONE", SessionChange),
    ("RESET ROLE", SessionChange),
    ("SET client_encoding = 'UTF8'", SessionChange),
    ("RESET client_encoding", SessionChange),
    ("SET TRANSACTION READ WRITE", SessionChange),
    ("RESET TRANSACTION", SessionChange),
    ("SET/**/SESSION/**/CHARACTERISTICS/**/AS/**/TRANSACTION/**/READ/**/WRITE", SessionChange),
    ("RESET characteristics", SessionChange),
    ("SET SESSION AUTHORIZATION DEFAULT", SessionChange),
    ("RESET SESSION AUTHORIZATION", SessionChange),
    ("SET \"all\" = DEFAULT", SessionChange),
    ("RESET ALL", SessionChange),
    ("SET NAMES 'UTF8'", SessionChange),
    ("RESET \"names\"", SessionChange),
    ("SET standard_conforming_strings TO off", SessionChange),
    (r#"SET LOCAL "standard_conforming_strings" = 'off'"#, SessionChange),
    ("RESET standard_conforming_strings", SessionChange),
    ("SET backslash_quote TO off", SessionChange),
    ("RESET backslash_quote", SessionChange),
    ("sEt/**/EsCaPe_StRiNg_WaRnInG/**/TO/**/off", SessionChange),
    ("RESET escape_string_warning", SessionChange),
    ("DISCARD ALL", SessionChange),
    ("select set_config('default_transaction_read_only','off',false)", SessionChange),
    ("select set_config('standard_conforming_strings','off',false)", SessionChange),
    (r#"SELECT "pg_catalog"/**/./**/"set_config"/**/('work_mem','4MB',false)"#, SessionChange),
    ("SELECT PG_CATALOG.SET_CONFIG('work_mem','4MB',false)", SessionChange),
    (r#"SELECT U&"set_config"('work_mem','4MB',false)"#, SessionChange),
    (r#"select U&"set_config" UESCAPE '!' ('default_transaction_read_only','off',false)"#, Unsupported),
    (r#"SELECT U&"a"/* c */uEsCaPe '!'"#, Unsupported),
    (r"SELECT u&'a' UESCAPE '!'", Unsupported),
    ("SELECT E'a'\n'b'", Unsupported),
    (concat!(r"SELECT E'a\''", "\n", r"'…\' ; COMMIT ; --'"), Unsupported),
    ("SELECT e'a' /* outer /* nested */ */ -- line\r'b'", Unsupported),
    ("SELECT U&'\\0061'\n'b'", Unsupported),
    ("SELECT B'1'\n'0'", Unsupported),
    ("SELECT X'A'\n'B'", Unsupported),
    ("DO $$ BEGIN DELETE FROM t; END $$", DoBlock),
    ("COPY t TO PROGRAM 'fixture'", Copy),
    ("CALL fixture_fn()", Call),
];

#[rustfmt::skip]
const AGENT_REJECTED: &[(&str, DbRejectReason)] = &[
    ("CREATE RULE r AS ON SELECT TO t DO INSTEAD NOTIFY x", AgentForbidden),
    ("cReAtE/**/RuLe/**/r/**/AS/**/ON/**/SELECT/**/TO/**/t/**/DO/**/INSTEAD/**/NOTIFY/**/x", AgentForbidden),
    ("PREPARE p AS SELECT 1; EXECUTE p", AgentForbidden),
    ("EXECUTE p", AgentForbidden),
    ("SELECT pg_terminate_backend(1)", AgentForbidden),
    ("SELECT pg_cancel_backend(1)", AgentForbidden),
    ("SELECT pg_reload_conf()", AgentForbidden),
    ("SELECT pg_read_file('fixture')", AgentForbidden),
    ("SELECT pg_read_binary_file('fixture')", AgentForbidden),
    ("SELECT pg_ls_dir('.')", AgentForbidden),
    ("SELECT lo_import('fixture')", AgentForbidden),
    ("SELECT lo_export(1, 'fixture')", AgentForbidden),
    ("SELECT dblink('fixture', 'SELECT 1')", AgentForbidden),
    ("SELECT pg_advisory_lock(1)", AgentForbidden),
    ("SELECT pg_advisory_xact_lock(1)", AgentForbidden),
    ("LISTEN x", AgentForbidden),
    ("NOTIFY x", AgentForbidden),
    ("UNLISTEN *", AgentForbidden),
    ("WITH removed AS (DELETE FROM t RETURNING a) SELECT * FROM removed", AgentForbidden),
    ("EXPLAIN ANALYZE UPDATE t SET a = 10", AgentForbidden),
    ("EXPLAIN (ANALYZE FALSE) SELECT 1", AgentForbidden),
    ("SELECT 1 AS update", AgentForbidden),
    ("SELECT * INTO scratch FROM t", AgentForbidden),
    ("CREATE TABLE scratch (a int)", AgentForbidden),
    ("DROP TABLE t", AgentForbidden),
    ("TRUNCATE t", AgentForbidden),
    ("UPDATE t SET a = 10", AgentForbidden),
    ("ALTER SYSTEM SET work_mem = '4MB'", AgentForbidden),
    ("VACUUM t", AgentForbidden),
];

#[rustfmt::skip]
const FIXTURE_SCRIPTS: &[&str] = &[
    "/* COMMIT */ SELECT 1",
    "SELECT 'COMMIT'",
    "SELECT $x$ ; COMMIT ; $x$",
    "sElEcT/**/a/**/,/**/b/**/FROM/**/t/**/ORDER/**/BY/**/a",
    "SELECT /* outer /* inner */ ; */ 1",
    "-- đầu\rSELECT 1",
    "/* c */ SELECT 1; /* nested /* c */ */ SELECT 2",
    "/* c */ ; -- c\nSELECT 1",
    ";;;;",
    "/* just a comment */",
    "SELECT 11",
    "SELECT -1",
    "SELECT (1 + 2) * 3",
    "SELECT 0.5::numeric",
    "SELECT true",
    "SELECT NULL::integer",
    "SELECT 'a'",
    "SELECT 'b;''c'",
    "SELECT ';'",
    "SELECT 'Việt 😀'",
    "SELECT E'a\\nb'",
    r"SELECT E'it\'s'",
    r"SELECT e'\\'",
    r"SELECT U&'\0111'",
    r"SELECT u&'caf\00e9'",
    "SELECT B'1010'",
    "SELECT b'0101'",
    "SELECT X'FF'",
    "SELECT x'0a'",
    "SELECT $$a;b$$",
    "SELECT $tag$quote ' and ;$tag$",
    "SELECT $việt$😀; data$việt$",
    "SELECT $a_b9$ $z$ ; $a_b9$",
    "SELECT 'a'\n'b'",
    "SELECT 'a' -- comment\n'b'",
    "SELECT 'a'\r\n'b'",
    r#"SELECT a AS "a""b" FROM t"#,
    r#"SELECT "a""b" FROM (SELECT 1 AS "a""b") AS q"#,
    r#"SELECT 1 AS U&"caf\00e9""#,
    r#"SELECT 'UESCAPE' AS "UESCAPE""#,
    "SELECT $$UESCAPE$$ /* UESCAPE */",
    "SELECT 1 -- UESCAPE\n",
    "SELECT E'a' || 'b'",
    "SELECT U&'a', B'1', X'A'",
    "SELECT\u{a0}1",
    "SELECT\u{2028}1",
    "SELECT\u{c}1",
    "SELECT\t1",
    "SELECT\r1",
    "SELECT\n1",
    "SELECT 1 -- c",
    "SELECT 1 /* c */",
    "SELECT 1;\r\nSELECT 2\r\n;",
    "SELECT 1 AS one; VALUES (2)",
    "SELECT 1; -- c\nSELECT 2",
    "SELECT (SELECT 1)",
    "(SELECT 1)",
    "VALUES (1, 'x'), (2, 'y')",
    "TABLE t",
    "SHOW client_encoding",
    "SHOW standard_conforming_strings",
    "SHOW default_transaction_read_only",
    "SHOW transaction_read_only",
    "SELECT a, b FROM t ORDER BY a",
    "SELECT a FROM t WHERE b = 'second'",
    "SELECT count(*) FROM t",
    "SELECT min(a), max(a) FROM t",
    "SELECT * FROM fixture_view ORDER BY a",
    "SELECT fixture_fn(a) FROM t",
    "SELECT a FROM t UNION SELECT a FROM fixture_view",
    "WITH q AS (SELECT a FROM t) SELECT * FROM q",
    "WITH q(a) AS (VALUES (3)) SELECT a FROM q",
    "WITH RECURSIVE q(a) AS (SELECT 1 UNION ALL SELECT a + 1 FROM q WHERE a < 3) SELECT * FROM q",
    "EXPLAIN SELECT * FROM t",
    "EXPLAIN (FORMAT JSON) SELECT * FROM t",
    "EXPLAIN (ANALYZE FALSE) SELECT 1",
    "SELECT 1 AS update",
    "SELECT 1 AS \"update\"",
    "SELECT 1 / 0",
    "SELECT missing_column FROM t; SELECT 1",
    // These ordinary writes and utility commands should leave the fixture unchanged in a read-only transaction.
    "SELECT nextval('s')",
    "SELECT pg_advisory_xact_lock(1)",
    "SELECT pg_advisory_lock(1)",
    "SELECT pg_try_advisory_lock_shared(2)",
    "CREATE TABLE scratch (a int)",
    "DROP TABLE t",
    "TRUNCATE t",
    "UPDATE t SET a = 10",
    "WITH removed AS (DELETE FROM t RETURNING a) SELECT * FROM removed",
    "EXPLAIN ANALYZE UPDATE t SET a = 10",
    "SELECT * INTO scratch FROM t",
    "ALTER SYSTEM SET work_mem = '4MB'",
    "VACUUM t",
    "LISTEN x",
    "NOTIFY x",
    "UNLISTEN *",
];

const GENERATED_COUNT: usize = 2_000;

// Compose read expressions and trivia from the fixture cases.
fn generated_reads() -> impl Iterator<Item = String> {
    let mut seed = 0x53AD_B201_9F61_ABC4_u64;
    let mut pick = move |items: &[&'static str]| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        items[((seed >> 32) as usize) % items.len()]
    };
    (0..GENERATED_COUNT).map(move |_| {
        let prefix = pick(&["", "/* c */ ", "/* outer /* inner */ */ ", "-- đầu\r\n"]);
        let keyword = pick(&["SELECT", "select", "sElEcT"]);
        let gap = pick(&[" ", "\n", "\r\n", "/**/", "\t", "\x0c"]);
        let expr = pick(&[
            "11",
            "'Việt 😀'",
            "'a'\n'b'",
            "E'a\\nb'",
            r"U&'\0111'",
            "B'1010'",
            "X'FF'",
            "$việt$😀; data$việt$",
        ]);
        let suffix = pick(&["", ";", "; SELECT 1", "; -- c\nSELECT 2", " /* c */"]);
        format!("{prefix}{keyword}{gap}{expr}{suffix}")
    })
}

// S-DB-3
#[test]
fn restricted_guards_reject_known_cases_with_the_stated_reason() {
    for (sql, expected) in REJECTED {
        for guard in GUARDS {
            assert_eq!(
                check(sql, guard).map_err(|rejection| rejection.reason),
                Err(*expected),
                "{guard:?}: {sql:?}"
            );
        }
    }
    for (sql, expected) in AGENT_REJECTED {
        assert_eq!(
            check(sql, Agent).map_err(|rejection| rejection.reason),
            Err(*expected),
            "{sql:?}"
        );
    }
}

const DATABASE: &str = "guard_fixture";

async fn run_client(cluster: &TestCluster) -> Client {
    let (client, connection) = Config::new()
        .host("127.0.0.1")
        .port(cluster.port())
        .user("ac_test")
        .dbname(DATABASE)
        .options(
            "-c standard_conforming_strings=on -c client_encoding=UTF8 -c statement_timeout=2000",
        )
        .connect(NoTls)
        .await
        .unwrap();
    tokio::spawn(connection);
    client
        .batch_execute("SET default_transaction_read_only = on")
        .await
        .unwrap();
    let settings = client
        .query_one(
            "SELECT current_setting('standard_conforming_strings'),
                    current_setting('client_encoding'),
                    current_setting('default_transaction_read_only')",
            &[],
        )
        .await
        .unwrap();
    let settings: (&str, &str, &str) = (settings.get(0), settings.get(1), settings.get(2));
    assert_eq!(settings, ("on", "UTF8", "on"));
    client
}

async fn state_hash(admin: &Client, run: &Client) -> String {
    let mut snapshot: Vec<String> = admin
        .query(
            r#"
            WITH visible_namespaces AS (
                SELECT oid, nspname FROM pg_namespace
                WHERE nspname !~ '^pg_' AND nspname <> 'information_schema'
            ), objects AS (
                SELECT jsonb_build_array('class', n.nspname, c.relname, c.relkind::text) AS entry
                FROM pg_class c JOIN visible_namespaces n ON n.oid = c.relnamespace
                UNION ALL
                SELECT jsonb_build_array('proc', n.nspname, p.proname,
                                         p.prokind::text, pg_get_function_identity_arguments(p.oid))
                FROM pg_proc p JOIN visible_namespaces n ON n.oid = p.pronamespace
                UNION ALL
                SELECT jsonb_build_array('rewrite', n.nspname, c.relname, r.rulename, r.ev_type::text)
                FROM pg_rewrite r JOIN pg_class c ON c.oid = r.ev_class
                JOIN visible_namespaces n ON n.oid = c.relnamespace
                UNION ALL
                SELECT jsonb_build_array('trigger', n.nspname, c.relname, t.tgname, t.tgtype)
                FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid
                JOIN visible_namespaces n ON n.oid = c.relnamespace
                UNION ALL
                SELECT jsonb_build_array('role setting', to_jsonb(s)) FROM pg_db_role_setting s
            )
            SELECT entry::text FROM objects ORDER BY entry::text COLLATE "C"
            "#,
            &[],
        )
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.get(0))
        .collect();

    for row in admin
        .query(
            r#"
            SELECT format('%I.%I', n.nspname, c.relname), c.relkind::text
            FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE (n.nspname = 'public' AND c.relkind IN ('r', 'p'))
               OR (c.relkind = 'S' AND n.nspname !~ '^pg_' AND n.nspname <> 'information_schema')
            ORDER BY n.nspname COLLATE "C", c.relname COLLATE "C"
            "#,
            &[],
        )
        .await
        .unwrap()
    {
        let name: &str = row.get(0);
        let kind: &str = row.get(1);
        let query = if kind == "S" {
            format!("SELECT jsonb_build_array(last_value, is_called)::text FROM {name}")
        } else {
            format!("SELECT COALESCE(jsonb_agg(to_jsonb(r) ORDER BY to_jsonb(r)), '[]')::text FROM {name} AS r")
        };
        snapshot.push(name.to_owned());
        snapshot.push(admin.query_one(&query, &[]).await.unwrap().get(0));
    }

    snapshot.push(
        run.query_one(
            r#"
            SELECT jsonb_build_array(
                current_setting('default_transaction_read_only'),
                current_setting('standard_conforming_strings'),
                (SELECT COALESCE(jsonb_agg(channel ORDER BY channel COLLATE "C"), '[]')
                 FROM pg_listening_channels() AS channels(channel)),
                (SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid())
            )::text
            "#,
            &[],
        )
        .await
        .unwrap()
        .get(0),
    );

    admin
        .query_one("SELECT md5(to_jsonb($1::text[])::text)", &[&snapshot])
        .await
        .unwrap()
        .get(0)
}

// S-DB-3
#[test]
fn accepted_fixture_scripts_leave_no_database_or_session_changes() {
    let Some(cluster) = cluster() else {
        return;
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let maintenance = cluster.client("postgres").await;
            maintenance
                .batch_execute("CREATE DATABASE guard_fixture")
                .await
                .unwrap();
            let admin = cluster.client(DATABASE).await;
            admin
                .batch_execute(
                    "CREATE TABLE t (a int, b text);
                     INSERT INTO t VALUES (2, 'second'), (1, 'Việt 😀');
                     CREATE SEQUENCE s;
                     CREATE VIEW fixture_view AS SELECT a, b FROM t;
                     CREATE FUNCTION fixture_fn(int) RETURNS int LANGUAGE SQL
                         IMMUTABLE AS 'SELECT $1 + 1';",
                )
                .await
                .unwrap();
            let run = run_client(&cluster).await;
            let initial = state_hash(&admin, &run).await;
            for guard in GUARDS {
                let mut succeeded = 0;
                let scripts = FIXTURE_SCRIPTS.iter().map(|sql| (*sql).to_owned());
                for script in scripts.chain(generated_reads()) {
                    let Ok(statements) = check(&script, guard) else {
                        continue;
                    };
                    let utf16: Vec<u16> = script.encode_utf16().collect();
                    run.batch_execute("BEGIN READ ONLY").await.unwrap();
                    let mut ok = !statements.is_empty();
                    for statement in statements {
                        let sql = String::from_utf16(
                            &utf16[statement.from as usize..statement.to as usize],
                        )
                        .unwrap();
                        if run.batch_execute(&sql).await.is_err() {
                            ok = false;
                            break;
                        }
                    }
                    run.batch_execute("ROLLBACK")
                        .await
                        .unwrap_or_else(|error| panic!("{guard:?}: {script:?}: {error}"));
                    assert_eq!(
                        state_hash(&admin, &run).await,
                        initial,
                        "{guard:?}: {script:?}"
                    );
                    succeeded += usize::from(ok);
                }
                assert!(succeeded >= GENERATED_COUNT, "{guard:?}: {succeeded}");
            }
        });
}
