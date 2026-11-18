#![cfg(feature = "testing")]

use std::time::Instant;

use ac_core::pgclient::{
    model::{DbConstraintKind, DbErrorKind, DbObjectKind},
    schema,
    test_cluster::TestCluster,
};
use tokio_postgres::{Client, Config, NoTls};

async fn database(pg: &TestCluster, name: &str) -> Client {
    pg.client("postgres")
        .await
        .batch_execute(&format!("CREATE DATABASE {name}"))
        .await
        .unwrap();
    pg.client(name).await
}

async fn reader(pg: &TestCluster, database: &str, role: &str) -> Client {
    let (client, connection) = Config::new()
        .host("127.0.0.1")
        .port(pg.port())
        .user(role)
        .dbname(database)
        .connect(NoTls)
        .await
        .unwrap();
    tokio::spawn(connection);
    client
}

// S-DB-2
#[test]
fn pgclient_server_info_reports_write_privileges() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_server_info").await;
        client
            .batch_execute("CREATE TABLE sample (id int); CREATE ROLE schema_info_reader LOGIN; GRANT pg_read_all_data TO schema_info_reader")
            .await
            .unwrap();
        let info = schema::server_info(&client).await.unwrap();
        assert!(!info.server_version.is_empty());
        assert_eq!(info.user, "ac_test");
        assert!(info.superuser && info.can_write);
        let read_only = reader(&pg, "schema_server_info", "schema_info_reader").await;
        let info = schema::server_info(&read_only).await.unwrap();
        assert_eq!(info.user, "schema_info_reader");
        assert!(!info.superuser && !info.can_write);
    });
}

// S-DB-2
#[test]
fn pgclient_databases_filter_templates_and_connect_privileges() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_db_list").await;
        database(&pg, "schema_db_private").await;
        client
            .batch_execute("CREATE ROLE schema_db_reader LOGIN; REVOKE CONNECT ON DATABASE schema_db_private FROM PUBLIC")
            .await
            .unwrap();
        let client = reader(&pg, "schema_db_list", "schema_db_reader").await;
        let names = schema::databases(&client).await.unwrap();
        assert!(names.iter().any(|name| name == "schema_db_list"));
        for hidden in ["template0", "template1", "schema_db_private"] {
            assert!(!names.iter().any(|name| name == hidden));
        }
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    });
}

// S-DB-2
#[test]
fn pgclient_schemas_order_system_entries_last_and_hide_internal_schemas() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_namespace_list").await;
        client
            .batch_execute(r#"CREATE SCHEMA z_test; CREATE SCHEMA "_user"; CREATE TEMP TABLE temp_table (id int)"#)
            .await
            .unwrap();
        let schemas = schema::schemas(&client).await.unwrap();
        let entries: Vec<_> = schemas.iter().map(|s| (s.name.as_str(), s.system)).collect();
        assert_eq!(
            entries,
            [
                ("_user", false),
                ("public", false),
                ("z_test", false),
                ("information_schema", true),
                ("pg_catalog", true),
            ]
        );
        assert!(schema::objects(&client, "_user").await.unwrap().is_empty());
        let error = schema::objects(&client, "missing").await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::NotFound);
    });
}

// S-DB-2
#[test]
fn pgclient_objects_show_kinds_overloads_and_estimates() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_object_list").await;
        client
            .batch_execute(
                "
            CREATE TABLE base (id int, measure numeric);
            INSERT INTO base VALUES (1, 10), (2, 20);
            CREATE TABLE part (id int) PARTITION BY RANGE (id);
            CREATE TABLE child PARTITION OF part FOR VALUES FROM (0) TO (10);
            CREATE VIEW view_object AS SELECT * FROM base;
            CREATE MATERIALIZED VIEW material AS SELECT * FROM base;
            CREATE FOREIGN DATA WRAPPER demo_wrapper;
            CREATE SERVER demo_server FOREIGN DATA WRAPPER demo_wrapper;
            CREATE FOREIGN TABLE remote (id int) SERVER demo_server OPTIONS (label 'remote data');
            CREATE SEQUENCE seq;
            CREATE FUNCTION over(a int) RETURNS int LANGUAGE sql AS 'SELECT a';
            CREATE FUNCTION over(b text) RETURNS text LANGUAGE sql AS 'SELECT b';
            CREATE PROCEDURE proc() LANGUAGE sql AS 'SELECT 1';
            CREATE AGGREGATE total(int) (SFUNC = int4pl, STYPE = int, INITCOND = '0');
        ",
            )
            .await
            .unwrap();
        let objects = schema::objects(&client, "public").await.unwrap();
        use DbObjectKind::*;
        assert_eq!(
            objects
                .iter()
                .map(|o| (o.name.as_str(), o.kind, o.signature.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("base", Table, None),
                ("child", Table, None),
                ("material", MaterializedView, None),
                ("over", Function, Some("a integer")),
                ("over", Function, Some("b text")),
                ("part", PartitionedTable, None),
                ("proc", Procedure, Some("")),
                ("remote", ForeignTable, None),
                ("seq", Sequence, None),
                ("total", Aggregate, Some("integer")),
                ("view_object", View, None)
            ]
        );
        assert_eq!(objects[0].row_estimate, None);
        client.batch_execute("ANALYZE base").await.unwrap();
        assert_eq!(
            schema::objects(&client, "public").await.unwrap()[0].row_estimate,
            Some(2)
        );
        assert_eq!(
            schema::ddl(&client, "public", "over", Function, None)
                .await
                .unwrap_err()
                .kind,
            DbErrorKind::Invalid
        );
        assert_eq!(
            schema::ddl(
                &client,
                "public",
                "over",
                Function,
                Some("c double precision")
            )
            .await
            .unwrap_err()
            .kind,
            DbErrorKind::NotFound
        );
        assert!(
            schema::ddl(&client, "public", "over", Function, Some("b text"))
                .await
                .unwrap()
                .contains("over(b text)")
        );
        assert!(
            schema::ddl(&client, "public", "total", Aggregate, Some("integer"))
                .await
                .unwrap()
                .starts_with("-- ")
        );
        assert!(schema::ddl(&client, "public", "remote", ForeignTable, None)
            .await
            .unwrap()
            .contains("SERVER demo_server OPTIONS (label 'remote data');"));
    });
}

// S-DB-2
#[test]
fn pgclient_table_info_reports_columns_constraints_indexes_and_triggers() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_table_info").await;
        client.batch_execute("
            CREATE TABLE parent (a int, b int, PRIMARY KEY (a, b));
            CREATE TABLE child (
                id int GENERATED ALWAYS AS IDENTITY,
                alt bigint GENERATED BY DEFAULT AS IDENTITY,
                a int NOT NULL DEFAULT 1,
                b int,
                computed int GENERATED ALWAYS AS (a + b) STORED,
                span int4range,
                CONSTRAINT z_pk PRIMARY KEY (id),
                CONSTRAINT a_unique UNIQUE (a, b),
                CONSTRAINT b_fk FOREIGN KEY (a, b) REFERENCES parent (a, b),
                CONSTRAINT c_check CHECK (b > 0),
                CONSTRAINT d_exclude EXCLUDE USING gist (span WITH &&)
            );
            CREATE INDEX a_alt ON child (alt);
            COMMENT ON TABLE child IS 'table comment';
            COMMENT ON COLUMN child.a IS 'column comment';
            CREATE FUNCTION trig() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
            CREATE TRIGGER before_insert BEFORE INSERT ON child FOR EACH ROW EXECUTE FUNCTION trig();
            ALTER TABLE child DISABLE TRIGGER before_insert;
            CREATE VIEW child_view AS SELECT a FROM child;
        ").await.unwrap();
        let version: String = client.query_one("SHOW server_version_num", &[]).await.unwrap().get(0);
        if version.parse::<u32>().unwrap() >= 180000 {
            client.batch_execute("ALTER TABLE child ADD COLUMN virtual_sum int GENERATED ALWAYS AS (a + b) VIRTUAL").await.unwrap();
        }
        let info = schema::table_info(&client, "public", "child").await.unwrap();
        assert_eq!(info.kind, DbObjectKind::Table);
        assert_eq!(info.comment.as_deref(), Some("table comment"));
        assert!(info.total_bytes.is_some_and(|size| size > 0));
        assert_eq!(info.columns[0].default.as_deref(), Some("GENERATED ALWAYS AS IDENTITY"));
        assert_eq!(info.columns[1].default.as_deref(), Some("GENERATED BY DEFAULT AS IDENTITY"));
        assert_eq!(info.columns[2].name, "a");
        assert_eq!(info.columns[2].data_type, "integer");
        assert!(!info.columns[2].nullable);
        assert_eq!(info.columns[2].default.as_deref(), Some("1"));
        assert_eq!(info.columns[2].comment.as_deref(), Some("column comment"));
        assert!(info.columns[3].nullable);
        assert_eq!(info.columns[4].default.as_deref(), Some("GENERATED ALWAYS AS ((a + b)) STORED"));
        if version.parse::<u32>().unwrap() >= 180000 {
            assert_eq!(info.columns[6].default.as_deref(), Some("GENERATED ALWAYS AS ((a + b)) VIRTUAL"));
        }
        assert_eq!(info.indexes.iter().map(|index| index.name.as_str()).collect::<Vec<_>>(),
            ["z_pk", "a_alt", "a_unique", "d_exclude"]);
        assert!(info.indexes[0].primary && info.indexes[0].unique);
        assert_eq!(
            info.constraints.iter().map(|constraint| constraint.kind).collect::<Vec<_>>(),
            [
                DbConstraintKind::PrimaryKey,
                DbConstraintKind::Unique,
                DbConstraintKind::ForeignKey,
                DbConstraintKind::Check,
                DbConstraintKind::Exclusion,
            ],
        );
        assert!(info.constraints[2].definition.contains("FOREIGN KEY (a, b) REFERENCES parent(a, b)"));
        assert_eq!(info.triggers.len(), 1);
        assert_eq!(info.triggers[0].name, "before_insert");
        assert!(!info.triggers[0].enabled);
        let view = schema::table_info(&client, "public", "child_view").await.unwrap();
        assert!(view.indexes.is_empty());
        assert_eq!(view.total_bytes, None);
        for (name, kind) in [
            ("child_id_seq", DbErrorKind::Invalid),
            ("trig", DbErrorKind::Invalid),
            ("missing", DbErrorKind::NotFound),
        ] {
            assert_eq!(schema::table_info(&client, "public", name).await.unwrap_err().kind, kind);
        }
    });
}

// S-DB-2
#[test]
fn pgclient_ddl_small_table_golden() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_golden").await;
        client
            .batch_execute(r#"CREATE TABLE "A table" ("odd""name" int NOT NULL, note text DEFAULT 'a''b'); COMMENT ON TABLE "A table" IS 'it''s here'"#)
            .await
            .unwrap();
        let ddl = schema::ddl(&client, "public", "A table", DbObjectKind::Table, None).await.unwrap();
        assert_eq!(
            ddl,
            "CREATE TABLE public.\"A table\" (\n    \"odd\"\"name\" integer NOT NULL,\n    note text DEFAULT 'a''b'::text\n);\n\nCOMMENT ON TABLE public.\"A table\" IS 'it''s here';"
        );
    });
}

// S-DB-2
#[test]
fn pgclient_ddl_round_trips_in_dependency_order() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let original = database(&pg, "schema_roundtrip_source").await;
        let restored = database(&pg, "schema_roundtrip_target").await;
        original.batch_execute(r#"
            CREATE SCHEMA "Demo schema";
            CREATE FOREIGN DATA WRAPPER demo_wrapper;
            CREATE SERVER demo_server FOREIGN DATA WRAPPER demo_wrapper;
            CREATE SEQUENCE "Demo schema".seq AS smallint INCREMENT 2 MINVALUE 3 MAXVALUE 99 START 9 CACHE 4 CYCLE;
            CREATE TABLE "Demo schema".parent (a int, b int, PRIMARY KEY (a, b)) WITH (fillfactor=75);
            CREATE UNLOGGED TABLE "Demo schema".scratch (note text);
            CREATE TABLE "Demo schema".child (
                id int GENERATED ALWAYS AS IDENTITY (START WITH 9 INCREMENT BY 3),
                alt bigint GENERATED BY DEFAULT AS IDENTITY,
                a int NOT NULL DEFAULT 1, b int DEFAULT 2,
                txt text COLLATE "C" DEFAULT 'it''s',
                computed int GENERATED ALWAYS AS (a + b) STORED,
                FOREIGN KEY (a, b) REFERENCES "Demo schema".parent (a, b),
                CONSTRAINT positive CHECK (a > 0),
                UNIQUE (a, b)
            );
            CREATE INDEX a_child ON "Demo schema".child (b);
            CREATE FUNCTION "Demo schema".trigger_fn() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
            CREATE TRIGGER guard BEFORE INSERT ON "Demo schema".child FOR EACH ROW EXECUTE FUNCTION "Demo schema".trigger_fn();
            COMMENT ON TABLE "Demo schema".child IS 'table''s comment';
            COMMENT ON COLUMN "Demo schema".child.txt IS 'column''s comment';
            CREATE TABLE "Demo schema".part (id int PRIMARY KEY) PARTITION BY RANGE (id);
            CREATE TABLE "Demo schema".piece PARTITION OF "Demo schema".part (CONSTRAINT piece_check CHECK (id > 1))
                FOR VALUES FROM (1) TO (9) WITH (fillfactor=80);
            CREATE FOREIGN TABLE "Demo schema".remote (id int) SERVER demo_server OPTIONS (origin 'a''b');
            CREATE VIEW "Demo schema".v AS SELECT a, txt FROM "Demo schema".child;
            CREATE MATERIALIZED VIEW "Demo schema".mv AS SELECT * FROM "Demo schema".v;
            CREATE INDEX mv_index ON "Demo schema".mv (a);
            CREATE FUNCTION "Demo schema".echo(a int) RETURNS int LANGUAGE sql AS 'SELECT a';
            CREATE FUNCTION "Demo schema".echo(b text) RETURNS text LANGUAGE sql AS 'SELECT b';
            CREATE PROCEDURE "Demo schema".p() LANGUAGE sql AS 'SELECT 1';
        "#).await.unwrap();
        restored.batch_execute(r#"
            CREATE SCHEMA "Demo schema";
            CREATE FOREIGN DATA WRAPPER demo_wrapper;
            CREATE SERVER demo_server FOREIGN DATA WRAPPER demo_wrapper;
        "#).await.unwrap();
        let namespace = "Demo schema";
        let objects = schema::objects(&original, namespace).await.unwrap();
        let order = [
            "seq", "parent", "scratch", "trigger_fn", "child", "child_id_seq", "child_alt_seq", "part",
            "piece", "remote", "v", "mv", "echo", "p",
        ];
        let mut compared = 0;
        for name in order {
            for object in objects.iter().filter(|object| object.name == name) {
                let signature = object.signature.as_deref();
                let before = schema::ddl(&original, namespace, name, object.kind, signature).await.unwrap();
                if !matches!(name, "child_id_seq" | "child_alt_seq") {
                    // CREATE TABLE already creates both identity sequences.
                    restored.batch_execute(&before).await.unwrap_or_else(|error| panic!("{error:?}\n{before}"));
                }
                let after = schema::ddl(&restored, namespace, name, object.kind, signature).await.unwrap();
                assert_eq!(before, after, "{name} {signature:?}");
                compared += 1;
            }
        }
        assert_eq!(compared, objects.len());
        assert_eq!(schema::objects(&restored, namespace).await.unwrap().len(), compared);
    });
}

// S-DB-2
#[test]
#[ignore = "performance probe on a local PostgreSQL cluster"]
fn pgclient_tree_1000_tables() {
    let Some(pg) = ac_core::pgclient::test_cluster::cluster() else {
        return;
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let client = database(&pg, "schema_perf").await;
        client
            .batch_execute("DO $$ BEGIN FOR i IN 1..1000 LOOP EXECUTE format('CREATE TABLE t%s (id int)', i); END LOOP; END $$")
            .await
            .unwrap();
        let start = Instant::now();
        let client = pg.client("schema_perf").await;
        schema::databases(&client).await.unwrap();
        schema::schemas(&client).await.unwrap();
        assert_eq!(schema::objects(&client, "public").await.unwrap().len(), 1000);
        let elapsed = start.elapsed();
        println!("pgclient_tree_1000_tables: {} ms", elapsed.as_millis());
        assert!(elapsed <= std::time::Duration::from_secs(1));
    });
}
