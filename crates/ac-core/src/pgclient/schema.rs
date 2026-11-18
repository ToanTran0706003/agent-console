//! The schema browser's catalog queries and the DDL tab (S-DB-2). Every function takes an open client on the
//! database to inspect; `PgClient` picks and caches that client.
use tokio_postgres::{types::ToSql, Client, Row};

use super::agent::AgentError;
use super::model::{
    DbColumn, DbConstraint, DbConstraintKind, DbError, DbIndex, DbObject, DbObjectKind, DbSchema,
    DbServerInfo, DbTableInfo, DbTrigger,
};

/// `SHOW server_version`, the role, and whether it is a superuser or may write some table (the S-DB-1 role warning).
pub async fn server_info(client: &Client) -> Result<DbServerInfo, DbError> {
    let row = client
        .query_one(
            "SELECT current_setting('server_version'), current_user, rolsuper, EXISTS (
                 SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE c.relkind IN ('r', 'p')
                   AND n.nspname NOT IN ('pg_catalog', 'information_schema')
                   AND n.nspname NOT LIKE 'pg\\_toast%'
                   AND has_table_privilege(c.oid, 'INSERT, UPDATE, DELETE, TRUNCATE')
             )
             FROM pg_roles WHERE rolname = current_user",
            &[],
        )
        .await?;
    Ok(DbServerInfo {
        server_version: row.get(0),
        user: row.get(1),
        superuser: row.get(2),
        can_write: row.get(3),
    })
}

/// Databases the role may CONNECT to, without templates, sorted by name.
pub async fn databases(client: &Client) -> Result<Vec<String>, DbError> {
    Ok(client
        .query(
            "SELECT datname FROM pg_database
             WHERE NOT datistemplate AND datallowconn AND has_database_privilege(datname, 'CONNECT')
             ORDER BY datname",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| row.get(0))
        .collect())
}

/// User schemas first, then the system ones; never pg_toast* or pg_temp_*.
pub async fn schemas(client: &Client) -> Result<Vec<DbSchema>, DbError> {
    Ok(client
        .query(
            "SELECT nspname, nspname = 'information_schema' OR nspname LIKE 'pg\\_%' AS system
             FROM pg_namespace
             WHERE nspname NOT LIKE 'pg\\_toast%' AND nspname NOT LIKE 'pg\\_temp\\_%'
             ORDER BY system, nspname",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| DbSchema {
            name: row.get(0),
            system: row.get(1),
        })
        .collect())
}

/// Relations and routines of one schema, sorted by name (then signature).
pub async fn objects(client: &Client, schema: &str) -> Result<Vec<DbObject>, DbError> {
    let rows = client
        .query(
            "SELECT item.name, item.kind, item.signature, item.estimate, item.routine
             FROM pg_namespace n
             LEFT JOIN LATERAL (
                 SELECT c.relname AS name, c.relkind AS kind, NULL::text AS signature,
                        CASE WHEN c.relkind IN ('r', 'p', 'm', 'f') AND c.reltuples >= 0
                             THEN c.reltuples::bigint END AS estimate, false AS routine
                 FROM pg_class c WHERE c.relnamespace = n.oid AND c.relkind IN ('r','p','v','m','f','S')
                 UNION ALL
                 SELECT p.proname, p.prokind, pg_get_function_identity_arguments(p.oid), NULL, true
                 FROM pg_proc p WHERE p.pronamespace = n.oid
             ) item ON true
             WHERE n.nspname = $1
             ORDER BY item.name, item.signature",
            &[&schema],
        )
        .await?;
    if rows.is_empty() {
        return Err(DbError::not_found(format!(
            "schema {schema} does not exist"
        )));
    }
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let name: Option<String> = row.get(0);
            name.map(|name| DbObject {
                name,
                kind: if row.get(4) {
                    routine_kind(row.get(1))
                } else {
                    relation_kind(row.get(1))
                },
                signature: row.get(2),
                row_estimate: row.get(3),
            })
        })
        .collect())
}

pub(super) type MetadataItems = Vec<(i32, Option<String>)>;

pub(super) async fn agent_tables(
    client: &Client,
    schema: &str,
    max_items: usize,
    max_bytes: usize,
) -> Result<MetadataItems, AgentError> {
    let rows = agent_metadata(
        client,
        "SELECT 0 AS section, c.relname AS ord, pg_catalog.json_build_object(
             'name', c.relname,
             'kind', CASE c.relkind WHEN 'r' THEN 'table' WHEN 'p' THEN 'partitioned_table'
                         WHEN 'v' THEN 'view' WHEN 'm' THEN 'materialized_view' ELSE 'foreign_table' END,
             'row_estimate', CASE WHEN c.relkind IN ('r','p','m','f') AND c.reltuples >= 0
                                  THEN c.reltuples::bigint END
         )::text AS item
         FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = $1 AND c.relkind IN ('r','p','v','m','f')",
        &schema,
        max_items,
        max_bytes,
    )
    .await?;
    if rows.is_empty()
        && client
            .query_opt(
                "SELECT 1 FROM pg_catalog.pg_namespace WHERE nspname = $1",
                &[&schema],
            )
            .await?
            .is_none()
    {
        return Err(DbError::not_found(format!("schema {schema} does not exist")).into());
    }
    Ok(rows)
}

pub(super) async fn agent_table_info(
    client: &Client,
    schema: &str,
    name: &str,
    max_items: usize,
    max_bytes: usize,
) -> Result<(DbObjectKind, MetadataItems), AgentError> {
    let relation = find_relation(client, schema, name).await?;
    let Some(relation) = relation.filter(|relation| relation.kind.is_relation()) else {
        let structureless: bool = client
            .query_one(
                "SELECT EXISTS (
                 SELECT 1 FROM pg_catalog.pg_namespace n
                 JOIN pg_catalog.pg_proc p ON p.pronamespace = n.oid
                 WHERE n.nspname = $1 AND p.proname = $2
             ) OR EXISTS (
                 SELECT 1 FROM pg_catalog.pg_namespace n
                 JOIN pg_catalog.pg_class c ON c.relnamespace = n.oid
                 WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind = 'S'
             )",
                &[&schema, &name],
            )
            .await?
            .try_get(0)?;
        return Err(if structureless {
            DbError::invalid(format!("{schema}.{name} has no table structure"))
        } else {
            missing_object(schema, name)
        }
        .into());
    };
    let sql = format!(
        "(SELECT 0 AS section, 0::bigint AS ord, pg_catalog.json_build_object(
             'name', conname, 'kind', 'primary_key', 'definition', pg_catalog.pg_get_constraintdef(oid, true)
          )::text AS item
          FROM pg_catalog.pg_constraint WHERE conrelid = $1 AND contype = 'p' LIMIT 1)
         UNION ALL
         (SELECT 1, a.attnum::bigint, pg_catalog.json_build_object(
             'name', a.attname, 'type', pg_catalog.format_type(a.atttypid, a.atttypmod),
             'nullable', NOT a.attnotnull, 'default', {COLUMN_VALUE}
          )::text {COLUMN_FROM} LIMIT $3)
         UNION ALL
         (SELECT 2, row_number() OVER (ORDER BY i.indisprimary DESC, c.relname), pg_catalog.json_build_object(
             'name', c.relname, 'definition', pg_catalog.pg_get_indexdef(i.indexrelid),
             'primary', i.indisprimary, 'unique', i.indisunique
          )::text
          FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid = i.indexrelid
          WHERE i.indrelid = $1 ORDER BY i.indisprimary DESC, c.relname LIMIT $3)
         UNION ALL
         (SELECT 3, row_number() OVER (ORDER BY conname), pg_catalog.json_build_object(
             'name', conname, 'kind', 'foreign_key', 'definition', pg_catalog.pg_get_constraintdef(oid, true)
          )::text
          FROM pg_catalog.pg_constraint WHERE conrelid = $1 AND contype = 'f'
          ORDER BY conname LIMIT $3)"
    );
    let items = agent_metadata(client, &sql, &relation.oid, max_items, max_bytes).await?;
    Ok((relation.kind, items))
}

async fn agent_metadata(
    client: &Client,
    items: &str,
    key: &(dyn ToSql + Sync),
    max_items: usize,
    max_bytes: usize,
) -> Result<MetadataItems, tokio_postgres::Error> {
    // NULL marks the first item outside the byte budget. Its text never crosses the wire.
    let sql = format!(
        "SELECT section, CASE WHEN pg_catalog.sum(pg_catalog.octet_length(item)) OVER (
             ORDER BY section, ord ROWS UNBOUNDED PRECEDING
         ) <= $2 THEN item END
         FROM (SELECT * FROM ({items}) AS candidates ORDER BY section, ord LIMIT $3) AS picked
         ORDER BY section, ord"
    );
    client
        .query(&sql, &[key, &(max_bytes as i64), &(max_items as i64 + 1)])
        .await?
        .into_iter()
        .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
        .collect()
}

/// Columns, indexes, constraints, triggers, row estimate and size of a table, view, materialized view or foreign table.
pub async fn table_info(client: &Client, schema: &str, name: &str) -> Result<DbTableInfo, DbError> {
    let Some(relation) = find_relation(client, schema, name).await? else {
        return if find_routines(client, schema, name, None).await?.is_empty() {
            Err(missing_object(schema, name))
        } else {
            Err(DbError::invalid(format!(
                "{schema}.{name} has no table structure"
            )))
        };
    };
    if !relation.kind.is_relation() {
        return Err(DbError::invalid(format!(
            "{schema}.{name} has no table structure"
        )));
    }

    let params: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[&relation.oid];
    let column_sql = format!(
        "SELECT a.attname, format_type(a.atttypid, a.atttypmod), NOT a.attnotnull,
                {COLUMN_VALUE}, col_description(a.attrelid, a.attnum)
         {COLUMN_FROM}"
    );
    let (columns, indexes, constraints, triggers, stats) = tokio::try_join!(
        client.query(&column_sql, params),
        client.query(
            "SELECT c.relname, pg_get_indexdef(i.indexrelid), i.indisprimary, i.indisunique
             FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid
             WHERE i.indrelid = $1 ORDER BY i.indisprimary DESC, c.relname",
            params
        ),
        client.query(CONSTRAINTS, params),
        client.query(
            "SELECT tgname, pg_get_triggerdef(oid, true), tgenabled <> 'D'
             FROM pg_trigger WHERE tgrelid = $1 AND NOT tgisinternal ORDER BY tgname",
            params
        ),
        client.query_one(
            "SELECT CASE WHEN relkind IN ('r', 'p', 'm', 'f') AND reltuples >= 0
                         THEN reltuples::bigint END,
                    CASE WHEN relkind IN ('r', 'p', 'm', 'f') THEN pg_total_relation_size(oid) END,
                    obj_description(oid, 'pg_class')
             FROM pg_class WHERE oid = $1",
            params
        ),
    )?;
    Ok(DbTableInfo {
        kind: relation.kind,
        columns: columns
            .into_iter()
            .map(|row| DbColumn {
                name: row.get(0),
                data_type: row.get(1),
                nullable: row.get(2),
                default: row.get(3),
                comment: row.get(4),
            })
            .collect(),
        indexes: indexes
            .into_iter()
            .map(|row| DbIndex {
                name: row.get(0),
                definition: row.get(1),
                primary: row.get(2),
                unique: row.get(3),
            })
            .collect(),
        constraints: constraints
            .into_iter()
            .map(|row| DbConstraint {
                name: row.get(0),
                kind: match row.get::<_, i8>(1) as u8 {
                    b'p' => DbConstraintKind::PrimaryKey,
                    b'u' => DbConstraintKind::Unique,
                    b'f' => DbConstraintKind::ForeignKey,
                    b'c' => DbConstraintKind::Check,
                    b'x' => DbConstraintKind::Exclusion,
                    _ => unreachable!("constraint query filters by kind"),
                },
                definition: row.get(2),
            })
            .collect(),
        triggers: triggers
            .into_iter()
            .map(|row| DbTrigger {
                name: row.get(0),
                definition: row.get(1),
                enabled: row.get(2),
            })
            .collect(),
        row_estimate: stats.get(0),
        total_bytes: stats.get(1),
        comment: stats.get(2),
    })
}

/// The DDL tab: SQL that recreates the object. `signature` picks a routine overload.
pub async fn ddl(
    client: &Client,
    schema: &str,
    name: &str,
    kind: DbObjectKind,
    signature: Option<&str>,
) -> Result<String, DbError> {
    if matches!(
        kind,
        DbObjectKind::Function | DbObjectKind::Procedure | DbObjectKind::Aggregate
    ) {
        let routines = find_routines(client, schema, name, signature).await?;
        let routine = match routines.as_slice() {
            [] => return Err(missing_object(schema, name)),
            [routine] if routine_kind(routine.get(1)) == kind => routine,
            [_] => return Err(missing_object(schema, name)),
            _ => {
                return Err(DbError::invalid(format!(
                    "several routines are called {schema}.{name}: pass the signature"
                )));
            }
        };
        // ponytail: CREATE AGGREGATE is rare and needs a separate catalog renderer.
        if kind == DbObjectKind::Aggregate {
            return Ok("-- Aggregate DDL is not generated.".into());
        }
        let oid: u32 = routine.get(0);
        let row = client
            .query_one("SELECT pg_get_functiondef($1)", &[&oid])
            .await?;
        return Ok(statement(row.get::<_, &str>(0)));
    }

    let relation = find_relation(client, schema, name)
        .await?
        .filter(|relation| relation.kind == kind)
        .ok_or_else(|| missing_object(schema, name))?;
    let oid = relation.oid;
    let qualified = &relation.qualified;
    match kind {
        DbObjectKind::Table | DbObjectKind::PartitionedTable | DbObjectKind::ForeignTable => {
            table_ddl(client, &relation).await
        }
        DbObjectKind::View | DbObjectKind::MaterializedView => {
            let row = client
                .query_one("SELECT pg_get_viewdef($1::oid, true)", &[&oid])
                .await?;
            let definition = without_terminator(row.get(0));
            if kind == DbObjectKind::View {
                Ok(statement(&format!(
                    "CREATE VIEW {qualified} AS\n{definition}"
                )))
            } else {
                let mut statements = vec![format!(
                    "CREATE MATERIALIZED VIEW {qualified} AS\n{definition}\nWITH DATA"
                )];
                statements.extend(index_ddl(client, oid).await?);
                Ok(script(statements))
            }
        }
        DbObjectKind::Sequence => {
            let row = client.query_one(
                "SELECT format('CREATE SEQUENCE %s AS %s INCREMENT BY %s MINVALUE %s MAXVALUE %s START WITH %s CACHE %s %sCYCLE',
                    $2::text, format_type(seqtypid, NULL), seqincrement, seqmin, seqmax, seqstart,
                    seqcache, CASE WHEN seqcycle THEN '' ELSE 'NO ' END)
                 FROM pg_sequence WHERE seqrelid = $1",
                &[&oid, qualified],
            ).await?;
            Ok(statement(row.get(0)))
        }
        _ => unreachable!("routine DDL is handled above"),
    }
}

const COLUMN_FROM: &str = "
    FROM pg_attribute a
    LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
    WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped
    ORDER BY a.attnum";

const COLUMN_VALUE: &str = "
    CASE a.attidentity
        WHEN 'a' THEN 'GENERATED ALWAYS AS IDENTITY'
        WHEN 'd' THEN 'GENERATED BY DEFAULT AS IDENTITY'
        ELSE CASE a.attgenerated
            WHEN 's' THEN format('GENERATED ALWAYS AS (%s) STORED', pg_get_expr(d.adbin, d.adrelid))
            WHEN 'v' THEN format('GENERATED ALWAYS AS (%s) VIRTUAL', pg_get_expr(d.adbin, d.adrelid))
            ELSE pg_get_expr(d.adbin, d.adrelid)
        END
    END";

const CONSTRAINTS: &str = "
    SELECT conname, contype, pg_get_constraintdef(oid, true)
    FROM pg_constraint
    WHERE conrelid = $1 AND contype IN ('p','u','f','c','x')
    ORDER BY CASE contype WHEN 'p' THEN 1 WHEN 'u' THEN 2 WHEN 'f' THEN 3
                          WHEN 'c' THEN 4 ELSE 5 END, conname";

struct Relation {
    oid: u32,
    kind: DbObjectKind,
    qualified: String,
}

fn relation_kind(code: i8) -> DbObjectKind {
    match code as u8 {
        b'r' => DbObjectKind::Table,
        b'p' => DbObjectKind::PartitionedTable,
        b'v' => DbObjectKind::View,
        b'm' => DbObjectKind::MaterializedView,
        b'f' => DbObjectKind::ForeignTable,
        b'S' => DbObjectKind::Sequence,
        _ => unreachable!("relation query filters by kind"),
    }
}

// pg_proc has no prokind filter: a kind a later server adds reads as a function rather than a panic.
fn routine_kind(code: i8) -> DbObjectKind {
    match code as u8 {
        b'p' => DbObjectKind::Procedure,
        b'a' => DbObjectKind::Aggregate,
        _ => DbObjectKind::Function,
    }
}

fn missing_object(schema: &str, name: &str) -> DbError {
    DbError::not_found(format!("{schema}.{name} does not exist"))
}

async fn find_relation(
    client: &Client,
    schema: &str,
    name: &str,
) -> Result<Option<Relation>, tokio_postgres::Error> {
    Ok(client
        .query_opt(
            "SELECT c.oid, c.relkind, format('%I.%I', n.nspname, c.relname)
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r','p','v','m','f','S')",
            &[&schema, &name],
        )
        .await?
        .map(|row| Relation {
            oid: row.get(0),
            kind: relation_kind(row.get(1)),
            qualified: row.get(2),
        }))
}

async fn find_routines(
    client: &Client,
    schema: &str,
    name: &str,
    signature: Option<&str>,
) -> Result<Vec<Row>, DbError> {
    Ok(client
        .query(
            "SELECT p.oid, p.prokind
             FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
             WHERE n.nspname = $1 AND p.proname = $2
               AND ($3::text IS NULL OR pg_get_function_identity_arguments(p.oid) = $3)",
            &[&schema, &name, &signature],
        )
        .await?)
}

fn without_terminator(sql: &str) -> &str {
    let trimmed = sql.trim_end();
    trimmed.strip_suffix(';').unwrap_or(trimmed).trim_end()
}

fn statement(sql: &str) -> String {
    format!("{};", without_terminator(sql))
}

fn script(statements: Vec<String>) -> String {
    statements
        .iter()
        .map(|sql| statement(sql))
        .collect::<Vec<_>>()
        .join("\n\n")
}

async fn index_ddl(client: &Client, oid: u32) -> Result<Vec<String>, DbError> {
    Ok(client
        .query(
            "SELECT pg_get_indexdef(i.indexrelid) FROM pg_index i
             JOIN pg_class c ON c.oid = i.indexrelid
             WHERE i.indrelid = $1 AND NOT EXISTS (
                 SELECT FROM pg_constraint con
                 WHERE con.conrelid = $1 AND con.conindid = i.indexrelid AND con.contype IN ('p','u','x')
             ) ORDER BY c.relname",
            &[&oid],
        )
        .await?
        .into_iter()
        .map(|row| row.get(0))
        .collect())
}

async fn table_ddl(client: &Client, relation: &Relation) -> Result<String, DbError> {
    let oid = relation.oid;
    let qualified = &relation.qualified;
    let metadata = client
        .query_one(
            "SELECT c.relpersistence = 'u', c.relispartition,
                    CASE WHEN c.relispartition THEN (
                        SELECT format('%I.%I', ns.nspname, p.relname)
                        FROM pg_inherits i JOIN pg_class p ON p.oid = i.inhparent
                        JOIN pg_namespace ns ON ns.oid = p.relnamespace
                        WHERE i.inhrelid = c.oid
                    ) END,
                    pg_get_expr(c.relpartbound, c.oid), pg_get_partkeydef(c.oid),
                    array_to_string(c.reloptions, ', '), quote_ident(s.srvname),
                    (SELECT string_agg(format('%I %L', option_name, option_value), ', ' ORDER BY option_name)
                     FROM pg_options_to_table(f.ftoptions))
             FROM pg_class c
             LEFT JOIN pg_foreign_table f ON f.ftrelid = c.oid
             LEFT JOIN pg_foreign_server s ON s.oid = f.ftserver
             WHERE c.oid = $1",
            &[&oid],
        )
        .await?;

    // ponytail: classic table inheritance (INHERITS), ownership, grants and tablespaces are omitted in v1.
    let partition: bool = metadata.get(1);
    let mut entries = if partition {
        Vec::new()
    } else {
        column_ddl(client, oid).await?
    };
    entries.extend(
        client
            .query(
                "SELECT format('CONSTRAINT %I %s', conname, pg_get_constraintdef(oid, true))
                 FROM pg_constraint
                 WHERE conrelid = $1 AND conparentid = 0 AND conislocal AND contype IN ('p','u','f','c','x')
                 ORDER BY CASE contype WHEN 'p' THEN 1 WHEN 'u' THEN 2 WHEN 'f' THEN 3
                                       WHEN 'c' THEN 4 ELSE 5 END, conname",
                &[&oid],
            )
            .await?
            .into_iter()
            .map(|row| row.get::<_, String>(0)),
    );

    let prefix = match (relation.kind, metadata.get::<_, bool>(0)) {
        (DbObjectKind::ForeignTable, _) => "CREATE FOREIGN TABLE",
        (_, true) => "CREATE UNLOGGED TABLE",
        _ => "CREATE TABLE",
    };
    let mut create = format!("{prefix} {qualified}");
    if partition {
        let parent: &str = metadata.get(2);
        create.push_str(&format!(" PARTITION OF {parent}"));
    }
    if !entries.is_empty() {
        create.push_str(&format!(" (\n    {}\n)", entries.join(",\n    ")));
    } else if !partition {
        create.push_str(" ()");
    }
    if partition {
        let bound: &str = metadata.get(3);
        create.push_str(&format!(" {bound}"));
    }
    if let Some(key) = metadata.get::<_, Option<&str>>(4) {
        create.push_str(&format!(" PARTITION BY {key}"));
    }
    if let Some(options) = metadata.get::<_, Option<&str>>(5) {
        create.push_str(&format!(" WITH ({options})"));
    }
    if let Some(server) = metadata.get::<_, Option<&str>>(6) {
        create.push_str(&format!(" SERVER {server}"));
        if let Some(options) = metadata.get::<_, Option<&str>>(7) {
            create.push_str(&format!(" OPTIONS ({options})"));
        }
    }
    let mut statements = vec![create];
    statements.extend(index_ddl(client, oid).await?);
    let triggers = client
        .query(
            "SELECT pg_get_triggerdef(t.oid, true), quote_ident(t.tgname), t.tgenabled
             FROM pg_trigger t
             WHERE t.tgrelid = $1 AND NOT t.tgisinternal
               AND COALESCE(to_jsonb(t)->>'tgparentid', '0') = '0'
             ORDER BY t.tgname",
            &[&oid],
        )
        .await?;
    for trigger in triggers {
        statements.push(trigger.get(0));
        let action = match trigger.get::<_, i8>(2) as u8 {
            b'D' => "DISABLE",
            b'R' => "ENABLE REPLICA",
            b'A' => "ENABLE ALWAYS",
            _ => continue,
        };
        let name: &str = trigger.get(1);
        statements.push(format!("ALTER TABLE {qualified} {action} TRIGGER {name}"));
    }
    statements.extend(
        client
            .query(
                "SELECT CASE WHEN d.objsubid = 0 THEN format('COMMENT ON TABLE %s IS %L', $2::text, d.description)
                             ELSE format('COMMENT ON COLUMN %s.%I IS %L', $2::text, a.attname, d.description) END
                 FROM pg_description d
                 LEFT JOIN pg_attribute a ON a.attrelid = d.objoid AND a.attnum = d.objsubid
                 WHERE d.objoid = $1 AND d.classoid = 'pg_class'::regclass
                   AND (d.objsubid = 0 OR (a.attnum > 0 AND NOT a.attisdropped))
                 ORDER BY d.objsubid",
                &[&oid, qualified],
            )
            .await?
            .into_iter()
            .map(|row| row.get::<_, String>(0)),
    );
    Ok(script(statements))
}

async fn column_ddl(client: &Client, oid: u32) -> Result<Vec<String>, DbError> {
    let sql = format!(
        "SELECT format('%I %s', a.attname, format_type(a.atttypid, a.atttypmod))
              || COALESCE((
                   SELECT format(' COLLATE %I.%I', n.nspname, c.collname)
                   FROM pg_collation c JOIN pg_namespace n ON n.oid = c.collnamespace
                   JOIN pg_type t ON t.oid = a.atttypid
                   WHERE c.oid = a.attcollation AND c.oid <> t.typcollation
               ), '')
              || COALESCE(
                   CASE WHEN a.attidentity IN ('a', 'd') THEN ' ' || ({COLUMN_VALUE}) || COALESCE((
                       SELECT format(' (SEQUENCE NAME %I.%I INCREMENT BY %s MINVALUE %s MAXVALUE %s START WITH %s CACHE %s %sCYCLE)',
                                     n.nspname, c.relname, s.seqincrement, s.seqmin, s.seqmax,
                                     s.seqstart, s.seqcache, CASE WHEN s.seqcycle THEN '' ELSE 'NO ' END)
                       FROM pg_depend dep JOIN pg_sequence s ON s.seqrelid = dep.objid
                       JOIN pg_class c ON c.oid = s.seqrelid
                       JOIN pg_namespace n ON n.oid = c.relnamespace
                       WHERE dep.classid = 'pg_class'::regclass AND dep.refclassid = 'pg_class'::regclass
                         AND dep.deptype = 'i' AND dep.refobjid = a.attrelid AND dep.refobjsubid = a.attnum
                   ), '')
                   WHEN a.attgenerated IN ('s', 'v') THEN ' ' || ({COLUMN_VALUE})
                   WHEN d.oid IS NOT NULL THEN ' DEFAULT ' || pg_get_expr(d.adbin, d.adrelid)
                   END, '')
              || CASE WHEN a.attnotnull THEN ' NOT NULL' ELSE '' END
         {COLUMN_FROM}"
    );
    Ok(client
        .query(&sql, &[&oid])
        .await?
        .into_iter()
        .map(|row| row.get(0))
        .collect())
}
