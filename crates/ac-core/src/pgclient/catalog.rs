//! Shared, bounded metadata snapshot (S-DB-14). No object definition or user function is executed.
use std::pin::pin;

use futures_util::StreamExt;
use serde::Serialize;
use tokio_postgres::{Client, SimpleQueryMessage};

use super::model::{DbCatalog, DbCatalogRelation, DbCatalogSchema, DbError};
use crate::ids::now_rfc3339;

const MAX_RELATIONS: usize = 20_000;
const MAX_COLUMNS: usize = 100_000;
const MAX_BYTES: usize = 8 * 1024 * 1024;

// Static SQL only: one simple-query message, including both transaction boundaries. The extra row/column
// reveals truncation; the byte window bounds the wire response before large comments reach the client.
const SQL: &str = r#"BEGIN READ ONLY;
SET LOCAL search_path = pg_catalog;
SET LOCAL statement_timeout = '5s';
WITH namespaces AS MATERIALIZED (
    SELECT oid, nspname::text AS name FROM pg_catalog.pg_namespace
    WHERE nspname NOT IN ('pg_catalog', 'information_schema') AND nspname !~ '^pg_(toast|temp_)'
), relations AS MATERIALIZED (
    SELECT c.oid, c.relname::text AS name, c.relkind, n.name AS schema_name
    FROM pg_catalog.pg_class c JOIN namespaces n ON n.oid = c.relnamespace
    WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f')
    ORDER BY n.name COLLATE "C", c.relname COLLATE "C" LIMIT 20001
), primary_keys AS MATERIALIZED (
    SELECT k.conrelid, k.conkey FROM relations r
    JOIN pg_catalog.pg_constraint k ON k.conrelid = r.oid AND k.contype = 'p'
), columns AS MATERIALIZED (
    SELECT a.attrelid, a.attnum,
        pg_catalog.jsonb_build_object('name', a.attname,
            'type_name', pg_catalog.format_type(a.atttypid, a.atttypmod),
            'nullable', NOT a.attnotnull, 'primary_key', COALESCE(a.attnum = ANY(k.conkey), false)) AS data
    FROM relations r JOIN pg_catalog.pg_attribute a ON a.attrelid = r.oid
    LEFT JOIN primary_keys k ON k.conrelid = r.oid
    WHERE a.attnum > 0 AND NOT a.attisdropped
    ORDER BY r.schema_name COLLATE "C", r.name COLLATE "C", a.attnum LIMIT 100001
), column_groups AS (
    SELECT attrelid, pg_catalog.jsonb_agg(data ORDER BY attnum) AS data FROM columns GROUP BY attrelid
), foreign_keys AS (
    SELECT k.conrelid, pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'columns', ARRAY(SELECT a.attname FROM pg_catalog.unnest(k.conkey) WITH ORDINALITY x(num, pos)
            JOIN pg_catalog.pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = x.num ORDER BY x.pos),
        'ref_schema', n.nspname, 'ref_table', c.relname,
        'ref_columns', ARRAY(SELECT a.attname FROM pg_catalog.unnest(k.confkey) WITH ORDINALITY x(num, pos)
            JOIN pg_catalog.pg_attribute a ON a.attrelid = k.confrelid AND a.attnum = x.num ORDER BY x.pos)
        ) ORDER BY k.conname COLLATE "C", k.oid) AS data
    FROM relations r JOIN pg_catalog.pg_constraint k ON k.conrelid = r.oid AND k.contype = 'f'
    JOIN pg_catalog.pg_class c ON c.oid = k.confrelid JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
    GROUP BY k.conrelid
), entries AS (
    SELECT n.name AS schema_name, 0 AS kind, ''::text AS name,
        pg_catalog.jsonb_build_object('name', n.name, 'relations', '[]'::jsonb, 'functions', '[]'::jsonb)::text AS payload,
        false AS oversized FROM namespaces n
    UNION ALL
    SELECT r.schema_name, 1, r.name, pg_catalog.jsonb_build_object(
        'name', r.name, 'kind', CASE r.relkind WHEN 'r' THEN 'table' WHEN 'p' THEN 'partitioned_table'
            WHEN 'v' THEN 'view' WHEN 'm' THEN 'materialized_view' WHEN 'f' THEN 'foreign_table' END,
        'columns', COALESCE(a.data, '[]'::jsonb), 'foreign_keys', COALESCE(f.data, '[]'::jsonb),
        'comment', CASE WHEN pg_catalog.octet_length(d.description) <= 8388608 THEN d.description END)::text,
        COALESCE(pg_catalog.octet_length(d.description) > 8388608, false)
    FROM relations r LEFT JOIN column_groups a ON a.attrelid = r.oid LEFT JOIN foreign_keys f ON f.conrelid = r.oid
    LEFT JOIN pg_catalog.pg_description d ON d.objoid = r.oid AND d.classoid = 'pg_catalog.pg_class'::regclass AND d.objsubid = 0
    UNION ALL
    SELECT DISTINCT n.name, 2, p.proname::text, pg_catalog.to_jsonb(p.proname)::text, false
    FROM namespaces n JOIN pg_catalog.pg_proc p ON p.pronamespace = n.oid WHERE p.prokind <> 'p'
), sizes AS (
    SELECT *, pg_catalog.octet_length(payload) + pg_catalog.octet_length(schema_name) + 64 AS weight FROM entries
), bounded AS (
    SELECT *, pg_catalog.sum(weight) OVER (ORDER BY schema_name COLLATE "C", kind, name COLLATE "C") AS bytes FROM sizes
)
SELECT schema_name, kind::text, CASE WHEN bytes > 8388608 OR oversized THEN NULL ELSE payload END,
    bytes > 8388608 OR oversized, pg_catalog.current_setting('transaction_read_only')
FROM bounded WHERE bytes - weight <= 8388608
ORDER BY schema_name COLLATE "C", kind, name COLLATE "C";
ROLLBACK;"#;

fn json_size(value: &impl Serialize) -> Result<usize, DbError> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len())
        .map_err(|error| DbError::internal(error.to_string()))
}

pub async fn read(client: &Client) -> Result<DbCatalog, DbError> {
    let mut result = DbCatalog {
        schemas: vec![],
        truncated: false,
        read_at: now_rfc3339(),
    };
    let mut bytes = json_size(&result)?;
    let (mut relations, mut columns) = (0, 0);
    let mut failure = None;
    let mut stream = pin!(client.simple_query_raw(SQL).await?);
    while let Some(message) = stream.next().await {
        let row = match message {
            Ok(SimpleQueryMessage::Row(row)) if failure.is_none() => row,
            Err(error) => {
                failure = Some(DbError::from(error));
                continue;
            }
            _ => continue,
        };
        if row.get(4) != Some("on") {
            failure = Some(DbError::internal("Catalog transaction is not read-only"));
            continue;
        }
        if result.truncated {
            continue;
        }
        if row.get(3) == Some("t") {
            result.truncated = true;
            continue;
        }
        let processed = (|| -> Result<(), DbError> {
            let payload = row
                .get(2)
                .ok_or_else(|| DbError::internal("Missing catalog entry"))?;
            match row.get(1) {
                Some("0") => {
                    let schema: DbCatalogSchema = serde_json::from_str(payload)
                        .map_err(|error| DbError::internal(error.to_string()))?;
                    let extra = json_size(&schema)? + usize::from(!result.schemas.is_empty());
                    if bytes + extra > MAX_BYTES {
                        result.truncated = true;
                        return Ok(());
                    }
                    bytes += extra;
                    result.schemas.push(schema);
                }
                Some("1") => {
                    if relations == MAX_RELATIONS {
                        result.truncated = true;
                        return Ok(());
                    }
                    let mut relation: DbCatalogRelation = serde_json::from_str(payload)
                        .map_err(|error| DbError::internal(error.to_string()))?;
                    let remaining = MAX_COLUMNS - columns;
                    let clipped = relation.columns.len() > remaining;
                    relation.columns.truncate(remaining);
                    let schema = result
                        .schemas
                        .last_mut()
                        .ok_or_else(|| DbError::internal("Missing catalog schema"))?;
                    let extra = json_size(&relation)? + usize::from(!schema.relations.is_empty());
                    if bytes + extra > MAX_BYTES {
                        result.truncated = true;
                        return Ok(());
                    }
                    bytes += extra;
                    columns += relation.columns.len();
                    relations += 1;
                    schema.relations.push(relation);
                    result.truncated = clipped;
                }
                Some("2") => {
                    let name: String = serde_json::from_str(payload)
                        .map_err(|error| DbError::internal(error.to_string()))?;
                    let schema = result
                        .schemas
                        .last_mut()
                        .ok_or_else(|| DbError::internal("Missing catalog schema"))?;
                    let extra = json_size(&name)? + usize::from(!schema.functions.is_empty());
                    if bytes + extra > MAX_BYTES {
                        result.truncated = true;
                        return Ok(());
                    }
                    bytes += extra;
                    schema.functions.push(name);
                }
                _ => return Err(DbError::internal("Unknown catalog entry")),
            }
            Ok(())
        })();
        if let Err(error) = processed {
            failure = Some(error);
        }
    }
    // An SQL error skips later statements in a simple-query batch, including its ROLLBACK.
    if let Some(error) = failure {
        let _ = client.batch_execute("ROLLBACK").await;
        return Err(error);
    }
    Ok(result)
}
