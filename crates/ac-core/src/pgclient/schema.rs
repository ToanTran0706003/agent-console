//! The schema browser's catalog queries and the DDL tab (S-DB-2). Every function takes an open client on the
//! database to inspect; `PgClient` picks and caches that client.
use tokio_postgres::Client;

use super::model::{DbError, DbObject, DbObjectKind, DbSchema, DbServerInfo, DbTableInfo};

/// `SHOW server_version`, the role, and whether it is a superuser or may write some table (the S-DB-1 role warning).
pub async fn server_info(client: &Client) -> Result<DbServerInfo, DbError> {
    let _ = client;
    todo!("DB-R1 job schema")
}

/// Databases the role may CONNECT to, without templates, sorted by name.
pub async fn databases(client: &Client) -> Result<Vec<String>, DbError> {
    let _ = client;
    todo!("DB-R1 job schema")
}

/// User schemas first, then the system ones; never pg_toast* or pg_temp_*.
pub async fn schemas(client: &Client) -> Result<Vec<DbSchema>, DbError> {
    let _ = client;
    todo!("DB-R1 job schema")
}

/// Relations and routines of one schema, sorted by name (then signature).
pub async fn objects(client: &Client, schema: &str) -> Result<Vec<DbObject>, DbError> {
    let _ = (client, schema);
    todo!("DB-R1 job schema")
}

/// Columns, indexes, constraints, triggers, row estimate and size of a table, view, materialized view or foreign table.
pub async fn table_info(client: &Client, schema: &str, name: &str) -> Result<DbTableInfo, DbError> {
    let _ = (client, schema, name);
    todo!("DB-R1 job schema")
}

/// The DDL tab: SQL that recreates the object. `signature` picks a routine overload.
pub async fn ddl(
    client: &Client,
    schema: &str,
    name: &str,
    kind: DbObjectKind,
    signature: Option<&str>,
) -> Result<String, DbError> {
    let _ = (client, schema, name, kind, signature);
    todo!("DB-R1 job schema")
}
