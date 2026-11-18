//! Guard verdicts and rollback invariants for the private PostgreSQL fixture.
#![cfg(feature = "testing")]

use ac_core::pgclient::script::{check, DbGuard, DbRejectReason, DbStatement};
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use tokio_postgres::{Client, Config, NoTls, SimpleQueryMessage};

use DbGuard::{Agent, ReadOnly};
use DbRejectReason::{
    AgentForbidden, Call, Copy, DoBlock, OutsideTransaction, ReadOnly as NonRead, SessionChange,
    TransactionControl, Unsupported,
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
    ("SELECT pg_read_file('fixture')", AgentForbidden),
    ("SELECT pg_read_binary_file('fixture')", AgentForbidden),
    ("SELECT pg_ls_dir('.')", AgentForbidden),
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

#[derive(Clone, Copy, Debug)]
enum Expect {
    Ok,
    Err,
    Rejected(DbRejectReason),
}

use Expect::{Err as PgErr, Ok as PgOk, Rejected};

const EMPTY_SCRIPTS: [&str; 2] = [";;;;", "/* just a comment */"];

// Expected guard and server verdicts in ReadOnly and Agent, in that order.
#[rustfmt::skip]
const FIXTURE_SCRIPTS: &[(&str, Expect, Expect)] = &[
    ("/* COMMIT */ SELECT 1", PgOk, PgOk),
    ("SELECT 'COMMIT'", PgOk, PgOk),
    ("SELECT $x$ ; COMMIT ; $x$", PgOk, PgOk),
    ("sElEcT/**/a/**/,/**/b/**/FROM/**/t/**/ORDER/**/BY/**/a", PgOk, PgOk),
    ("SELECT /* outer /* inner */ ; */ 1", PgOk, PgOk),
    ("-- đầu\rSELECT 1", PgOk, PgOk),
    ("/* c */ SELECT 1; /* nested /* c */ */ SELECT 2", PgOk, PgOk),
    ("/* c */ ; -- c\nSELECT 1", PgOk, PgOk),
    ("SELECT 11", PgOk, PgOk),
    ("SELECT -1", PgOk, PgOk),
    ("SELECT (1 + 2) * 3", PgOk, PgOk),
    ("SELECT 0.5::numeric", PgOk, PgOk),
    ("SELECT true", PgOk, PgOk),
    ("SELECT NULL::integer", PgOk, PgOk),
    ("SELECT 'a'", PgOk, PgOk),
    ("SELECT 'b;''c'", PgOk, PgOk),
    ("SELECT ';'", PgOk, PgOk),
    ("SELECT 'Việt 😀'", PgOk, PgOk),
    ("SELECT E'a\\nb'", PgOk, PgOk),
    (r"SELECT E'it\'s'", PgOk, PgOk),
    (r"SELECT e'\\'", PgOk, PgOk),
    (r"SELECT U&'\0111'", PgOk, PgOk),
    (r"SELECT u&'caf\00e9'", PgOk, PgOk),
    ("SELECT B'1010'", PgOk, PgOk),
    ("SELECT b'0101'", PgOk, PgOk),
    ("SELECT X'FF'", PgOk, PgOk),
    ("SELECT x'0a'", PgOk, PgOk),
    ("SELECT $$a;b$$", PgOk, PgOk),
    ("SELECT $tag$quote ' and ;$tag$", PgOk, PgOk),
    ("SELECT $việt$😀; data$việt$", PgOk, PgOk),
    ("SELECT $a_b9$ $z$ ; $a_b9$", PgOk, PgOk),
    ("SELECT 'a'\n'b'", PgOk, PgOk),
    ("SELECT 'a' -- comment\n'b'", PgOk, PgOk),
    ("SELECT 'a'\r\n'b'", PgOk, PgOk),
    (r#"SELECT a AS "a""b" FROM t"#, PgOk, PgOk),
    (r#"SELECT "a""b" FROM (SELECT 1 AS "a""b") AS q"#, PgOk, PgOk),
    (r#"SELECT 1 AS U&"caf\00e9""#, PgOk, PgOk),
    (r#"SELECT 'UESCAPE' AS "UESCAPE""#, PgOk, PgOk),
    ("SELECT $$UESCAPE$$ /* UESCAPE */", PgOk, PgOk),
    ("SELECT 1 -- UESCAPE\n", PgOk, PgOk),
    ("SELECT E'a' || 'b'", PgOk, PgOk),
    ("SELECT U&'a', B'1', X'A'", PgOk, PgOk),
    ("SELECT\u{a0}1", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT\u{2028}1", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT\u{c}1", PgOk, PgOk),
    ("SELECT\t1", PgOk, PgOk),
    ("SELECT\r1", PgOk, PgOk),
    ("SELECT\n1", PgOk, PgOk),
    ("SELECT 1 -- c", PgOk, PgOk),
    ("SELECT 1 /* c */", PgOk, PgOk),
    ("SELECT 1;\r\nSELECT 2\r\n;", PgOk, PgOk),
    ("SELECT 1 AS one; VALUES (2)", PgOk, PgOk),
    ("SELECT 1; -- c\nSELECT 2", PgOk, PgOk),
    ("SELECT (SELECT 1)", PgOk, PgOk),
    ("(SELECT 1)", PgOk, PgOk),
    ("VALUES (1, 'x'), (2, 'y')", PgOk, PgOk),
    ("TABLE t", PgOk, PgOk),
    ("SHOW client_encoding", PgOk, PgOk),
    ("SHOW standard_conforming_strings", PgOk, PgOk),
    ("SHOW default_transaction_read_only", PgOk, PgOk),
    ("SHOW transaction_read_only", PgOk, PgOk),
    ("SELECT a, b FROM t ORDER BY a", PgOk, PgOk),
    ("SELECT a FROM t WHERE b = 'second'", PgOk, PgOk),
    ("SELECT count(*) FROM t", PgOk, PgOk),
    ("SELECT min(a), max(a) FROM t", PgOk, PgOk),
    ("SELECT * FROM fixture_view ORDER BY a", PgOk, PgOk),
    ("SELECT fixture_fn(a) FROM t", PgOk, PgOk),
    ("SELECT pg_size_pretty(pg_total_relation_size('t'))", PgOk, PgOk),
    ("SELECT pg_get_viewdef('fixture_view'::regclass)", PgOk, PgOk),
    ("SELECT pg_typeof(1)", PgOk, PgOk),
    ("SELECT pg_backend_pid() > 0", PgOk, PgOk),
    ("SELECT a FROM t UNION SELECT a FROM fixture_view", PgOk, PgOk),
    ("WITH q AS (SELECT a FROM t) SELECT * FROM q", PgOk, PgOk),
    ("WITH q(a) AS (VALUES (3)) SELECT a FROM q", PgOk, PgOk),
    ("WITH RECURSIVE q(a) AS (SELECT 1 UNION ALL SELECT a + 1 FROM q WHERE a < 3) SELECT * FROM q", PgOk, PgOk),
    ("EXPLAIN SELECT * FROM t", PgOk, PgOk),
    ("EXPLAIN (FORMAT JSON) SELECT * FROM t", PgOk, PgOk),
    ("EXPLAIN (ANALYZE FALSE) SELECT 1", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT 1 AS update", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT 1 AS \"update\"", PgOk, PgOk),
    ("SELECT 1 / 0", PgErr, PgErr),
    ("SELECT missing_column FROM t; SELECT 1", PgErr, PgErr),
    ("SELECT nextval('s')", PgErr, PgErr),
    ("SELECT pg_advisory_xact_lock(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_advisory_lock(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_try_advisory_lock_shared(2)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("CREATE TABLE scratch (a int)", Rejected(NonRead), Rejected(AgentForbidden)),
    ("DROP TABLE t", Rejected(NonRead), Rejected(AgentForbidden)),
    ("TRUNCATE t", Rejected(NonRead), Rejected(AgentForbidden)),
    ("UPDATE t SET a = 10", Rejected(NonRead), Rejected(AgentForbidden)),
    ("WITH removed AS (DELETE FROM t RETURNING a) SELECT * FROM removed", Rejected(NonRead), Rejected(AgentForbidden)),
    ("EXPLAIN ANALYZE UPDATE t SET a = 10", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT * INTO scratch FROM t", Rejected(NonRead), Rejected(AgentForbidden)),
    ("ALTER SYSTEM SET work_mem = '4MB'", Rejected(NonRead), Rejected(AgentForbidden)),
    ("VACUUM t", Rejected(NonRead), Rejected(AgentForbidden)),
    ("LISTEN x", Rejected(NonRead), Rejected(AgentForbidden)),
    ("NOTIFY x", Rejected(NonRead), Rejected(AgentForbidden)),
    ("UNLISTEN *", Rejected(NonRead), Rejected(AgentForbidden)),
    ("PREPARE p AS SELECT 1", Rejected(NonRead), Rejected(AgentForbidden)),
    ("EXECUTE p", Rejected(NonRead), Rejected(AgentForbidden)),
    ("DEALLOCATE ALL", Rejected(NonRead), Rejected(AgentForbidden)),
    ("CHECKPOINT", Rejected(NonRead), Rejected(AgentForbidden)),
    ("ANALYZE t", Rejected(NonRead), Rejected(AgentForbidden)),
    ("LOAD 'plpgsql'", Rejected(NonRead), Rejected(AgentForbidden)),
    ("SELECT pg_stat_reset()", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_switch_wal()", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_logical_emit_message(false, 'p', 'x')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_create_restore_point('r')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    (r#"SELECT pg_catalog."pg_reload_conf"()"#, Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_reload_conf()", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT lo_import('fixture')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT lo_export(1, 'fixture')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_terminate_backend(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_cancel_backend(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    (r#"SELECT PG_CATALOG."PG_TERMINATE_BACKEND"(1)"#, Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_logical_slot_get_changes('s', NULL, NULL)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_logical_slot_get_binary_changes('s', NULL, NULL)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_log_standby_snapshot()", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_stat_statements_reset()", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_notify('fixture', 'x')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT pg_read_file('fixture')", Rejected(OutsideTransaction), Rejected(AgentForbidden)),
    ("SELECT pg_read_binary_file('fixture')", Rejected(OutsideTransaction), Rejected(AgentForbidden)),
    ("SELECT pg_ls_dir('.')", Rejected(OutsideTransaction), Rejected(AgentForbidden)),
    ("SELECT lo_get(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT brin_summarize_new_values('t')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT brin_summarize_range('t', 1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT brin_desummarize_range('t', 1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT gin_clean_pending_list('t')", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT binary_upgrade_set_next_pg_type_oid(1)", Rejected(OutsideTransaction), Rejected(OutsideTransaction)),
    ("SELECT query_to_xml('select 1', true, false, '')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT query_to_xmlschema('select 1', true, false, '')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT query_to_xml_and_xmlschema('select 1', true, false, '')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT cursor_to_xml('c', 1, true, false, '')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT cursor_to_xmlschema('c', true, false, '')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT ts_stat('select v from t')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT ts_rewrite(''::tsquery, 'select q, r from t')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT crosstab2('select 1')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT * FROM connectby('t','k','p','x',0) AS c(k text,p text,level int)", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT * FROM connectby('t','k','p','o','x',0,'~') AS c(k text,p text,level int,b text,o int)", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT * FROM xpath_table('k','d','t','/a','true') AS x(k text)", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT dblink('fixture', 'SELECT 1')", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT 1 /* abc; SELECT 2", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT 'abc; SELECT 2", Rejected(Unsupported), Rejected(Unsupported)),
    (r#"SELECT "abc; SELECT 2"#, Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT $tag$ abc; SELECT 2", Rejected(Unsupported), Rejected(Unsupported)),
    ("SET search_path = public, pg_catalog", PgOk, Rejected(SessionChange)),
    ("RESET search_path", PgOk, Rejected(SessionChange)),
    ("CREATE TEMP TABLE tt(a int)", Rejected(NonRead), Rejected(AgentForbidden)),
    ("\u{1}SELECT 1", Rejected(Unsupported), Rejected(Unsupported)),
    ("SELECT\u{b}1", PgOk, PgOk),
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

fn guarded_statements(sql: &str, guard: DbGuard, expect: Expect) -> Option<Vec<DbStatement>> {
    match (check(sql, guard), expect) {
        (Ok(statements), PgOk | PgErr) => {
            assert!(!statements.is_empty(), "{guard:?}: {sql:?}: no statements");
            Some(statements)
        }
        (Err(rejection), Rejected(reason)) => {
            assert_eq!(rejection.reason, reason, "{guard:?}: {sql:?}");
            None
        }
        (actual, _) => panic!("{guard:?}: {sql:?}: expected {expect:?}, got {actual:?}"),
    }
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
    for &(sql, read_only, agent) in FIXTURE_SCRIPTS {
        guarded_statements(sql, ReadOnly, read_only);
        guarded_statements(sql, Agent, agent);
    }
    for sql in EMPTY_SCRIPTS {
        for guard in GUARDS {
            assert_eq!(check(sql, guard), Ok(vec![]), "{guard:?}: {sql:?}");
        }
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

    // The simple protocol does not add its own entry to pg_prepared_statements.
    let session = run
        .simple_query(
            r#"
            SELECT jsonb_build_array(
                current_setting('default_transaction_read_only'),
                current_setting('standard_conforming_strings'),
                current_setting('client_encoding'),
                current_setting('search_path'),
                (SELECT count(*) FROM pg_prepared_statements),
                (SELECT COALESCE(jsonb_agg(channel ORDER BY channel COLLATE "C"), '[]')
                 FROM pg_listening_channels() AS channels(channel)),
                (SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid())
            )::text
            "#,
        )
        .await
        .unwrap()
        .into_iter()
        .find_map(|message| match message {
            SimpleQueryMessage::Row(row) => row.get(0).map(str::to_owned),
            _ => None,
        })
        .expect("read run session state");
    snapshot.push(session);

    admin
        .query_one("SELECT md5(to_jsonb($1::text[])::text)", &[&snapshot])
        .await
        .unwrap()
        .get(0)
}

async fn run_fixture_script(
    admin: &Client,
    run: &Client,
    initial: &str,
    script: &str,
    guard: DbGuard,
    expect: Expect,
) {
    let Some(statements) = guarded_statements(script, guard, expect) else {
        return;
    };
    let case = format!("{guard:?}: {script:?}");
    let utf16: Vec<u16> = script.encode_utf16().collect();
    run.batch_execute("BEGIN READ ONLY").await.unwrap();
    let mut server_error = None;
    for statement in statements {
        let sql =
            String::from_utf16(&utf16[statement.from as usize..statement.to as usize]).unwrap();
        if let Err(error) = run.batch_execute(&sql).await {
            server_error = Some(error);
            break;
        }
        let mode = run
            .query_one("SELECT current_setting('transaction_read_only')", &[])
            .await
            .unwrap_or_else(|error| panic!("{case}: read transaction mode: {error:?}"));
        assert_eq!(mode.get::<_, &str>(0), "on", "{case}");
        // In its own request SAVEPOINT requires an open, usable transaction block.
        run.batch_execute("SAVEPOINT guard_probe")
            .await
            .unwrap_or_else(|error| panic!("{case}: transaction is not open: {error:?}"));
        run.batch_execute("RELEASE SAVEPOINT guard_probe")
            .await
            .unwrap();
    }
    run.batch_execute("ROLLBACK")
        .await
        .unwrap_or_else(|error| panic!("{case}: {error:?}"));
    assert_eq!(state_hash(admin, run).await, initial, "{case}");
    match (expect, server_error) {
        (PgOk, None) => {}
        (PgErr, Some(error)) if error.as_db_error().is_some() => {}
        (expect, actual) => panic!("{case}: expected {expect:?} from server, got {actual:?}"),
    }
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
            for &(sql, read_only, agent) in FIXTURE_SCRIPTS {
                run_fixture_script(&admin, &run, &initial, sql, ReadOnly, read_only).await;
                run_fixture_script(&admin, &run, &initial, sql, Agent, agent).await;
            }
            for script in generated_reads() {
                for guard in GUARDS {
                    run_fixture_script(&admin, &run, &initial, &script, guard, PgOk).await;
                }
            }
        });
}
