#![allow(clippy::result_large_err)] // Keep the structured PgClient error intact over IPC.

use std::sync::Arc;

use ac_core::pgclient::model::DbCatalog;
use ac_core::pgclient::model::{
    DbConnection, DbConnectionInput, DbError, DbExplain, DbHistoryEntry, DbObject, DbObjectKind,
    DbPage, DbRun, DbSchema, DbServerInfo, DbTableInfo,
};
use ac_core::pgclient::model::{DbConnectionState, DbSaveOutcome};
use ac_core::pgclient::script::{self, DbStatement};
use ac_core::pgclient::{parse_uri, PgClient};
use tauri::AppHandle;

use crate::state;

fn pg(app: &AppHandle) -> Result<Arc<PgClient>, DbError> {
    Ok(state::core_with_error_detail(app)
        .map_err(DbError::internal)?
        .pg
        .clone())
}

async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, DbError> + Send + 'static,
) -> Result<T, DbError> {
    tauri::async_runtime::spawn_blocking(call)
        .await
        .map_err(|error| DbError::internal(error.to_string()))?
}

#[tauri::command]
pub async fn db_connections_list(app: AppHandle) -> Result<Vec<DbConnection>, DbError> {
    let pg = pg(&app)?;
    blocking(move || pg.list()).await
}

#[tauri::command]
pub async fn db_connection_save(
    app: AppHandle,
    input: DbConnectionInput,
    accept_unsafe_role: bool,
) -> Result<DbSaveOutcome, DbError> {
    pg(&app)?.save(input, accept_unsafe_role).await
}

#[tauri::command]
pub async fn db_connection_duplicate(
    app: AppHandle,
    id: String,
    name: String,
) -> Result<DbConnection, DbError> {
    let pg = pg(&app)?;
    blocking(move || pg.duplicate(&id, &name)).await
}

#[tauri::command]
pub async fn db_connection_status(app: AppHandle) -> Result<Vec<DbConnectionState>, DbError> {
    let pg = pg(&app)?;
    blocking(move || pg.status()).await
}

#[tauri::command]
pub async fn db_connection_delete(app: AppHandle, id: String) -> Result<(), DbError> {
    let pg = pg(&app)?;
    blocking(move || pg.delete(&id)).await
}

#[tauri::command]
pub async fn db_connection_test(
    app: AppHandle,
    input: DbConnectionInput,
) -> Result<DbServerInfo, DbError> {
    pg(&app)?.test(input).await
}

#[tauri::command]
pub fn db_parse_uri(uri: String) -> Result<DbConnectionInput, DbError> {
    parse_uri(&uri)
}

#[tauri::command]
pub async fn db_disconnect(app: AppHandle, id: String) -> Result<(), DbError> {
    let pg = pg(&app)?;
    blocking(move || {
        pg.disconnect(&id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn db_databases(app: AppHandle, connection_id: String) -> Result<Vec<String>, DbError> {
    pg(&app)?.databases(&connection_id).await
}

#[tauri::command]
pub async fn db_schemas(
    app: AppHandle,
    connection_id: String,
    database: String,
) -> Result<Vec<DbSchema>, DbError> {
    pg(&app)?.schemas(&connection_id, &database).await
}

#[tauri::command]
pub async fn db_catalog(
    app: AppHandle,
    connection_id: String,
    database: String,
) -> Result<DbCatalog, DbError> {
    pg(&app)?.catalog(&connection_id, &database).await
}

#[tauri::command]
pub async fn db_objects(
    app: AppHandle,
    connection_id: String,
    database: String,
    schema: String,
) -> Result<Vec<DbObject>, DbError> {
    pg(&app)?.objects(&connection_id, &database, &schema).await
}

#[tauri::command]
pub async fn db_table_info(
    app: AppHandle,
    connection_id: String,
    database: String,
    schema: String,
    name: String,
) -> Result<DbTableInfo, DbError> {
    pg(&app)?
        .table_info(&connection_id, &database, &schema, &name)
        .await
}

#[tauri::command]
pub async fn db_object_ddl(
    app: AppHandle,
    connection_id: String,
    database: String,
    schema: String,
    name: String,
    kind: DbObjectKind,
    signature: Option<String>,
) -> Result<String, DbError> {
    pg(&app)?
        .ddl(
            &connection_id,
            &database,
            &schema,
            &name,
            kind,
            signature.as_deref(),
        )
        .await
}

/// Async: a sync command runs on the main thread, and a long script's parse must not (S-RS-10).
#[tauri::command]
pub async fn db_split(sql: String) -> Vec<DbStatement> {
    script::split(&sql)
}

#[tauri::command]
pub async fn db_run(
    app: AppHandle,
    tab_id: String,
    connection_id: String,
    database: String,
    sql: String,
    explain: Option<DbExplain>,
    prod_confirm: Option<String>,
) -> Result<DbRun, DbError> {
    pg(&app)?
        .run(
            &tab_id,
            &connection_id,
            &database,
            &sql,
            explain,
            prod_confirm.as_deref(),
        )
        .await
}

#[tauri::command]
pub async fn db_fetch(app: AppHandle, tab_id: String) -> Result<DbPage, DbError> {
    pg(&app)?.fetch(&tab_id).await
}

#[tauri::command]
pub async fn db_cancel(app: AppHandle, tab_id: String) -> Result<(), DbError> {
    pg(&app)?.cancel(&tab_id).await
}

#[tauri::command]
pub async fn db_close_tab(app: AppHandle, tab_id: String) -> Result<(), DbError> {
    pg(&app)?.close_tab(&tab_id).await
}

#[tauri::command]
pub async fn db_history(
    app: AppHandle,
    connection_id: String,
    limit: i64,
    before: Option<String>,
) -> Result<Vec<DbHistoryEntry>, DbError> {
    let pg = pg(&app)?;
    blocking(move || pg.history(&connection_id, limit, before.as_deref())).await
}

#[tauri::command]
pub async fn db_export(
    app: AppHandle,
    tab_id: String,
    connection_id: String,
    database: String,
    sql: String,
    format: ac_core::pgclient::export::DbExportFormat,
    path: std::path::PathBuf,
) -> Result<ac_core::pgclient::export::DbExportDone, DbError> {
    pg(&app)?
        .export(&tab_id, &connection_id, &database, &sql, format, &path)
        .await
}

#[cfg(test)]
mod tests {
    // S-RS-10
    #[test]
    fn db_split_is_async() {
        let line = include_str!("db.rs")
            .lines()
            .find(|line| line.contains("fn db_split("))
            .unwrap();
        // A sync command runs on the main thread, and the parse of a long script must not.
        assert!(
            line.starts_with("pub async fn db_split("),
            "db_split must be async: {line}"
        );
    }
}
