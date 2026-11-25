//! Stream the text results of one read-only cursor to a file.
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::params;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use tokio::fs::{self, File};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::watch;
use tokio_postgres::{Client, SimpleQueryMessage};
use ts_rs::TS;

use super::connect::connect_raw;
use super::model::{DbError, DbErrorKind};
use super::script::{self, DbGuard};
use super::{get_connection, Endpoint, PgClient};
use crate::ids::{new_id, now_rfc3339};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbExportFormat {
    Csv,
    Json,
    Markdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbExportDone {
    #[ts(type = "number")]
    pub rows: u64,
    #[ts(type = "number")]
    pub bytes: u64,
}

impl PgClient {
    pub fn export(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: &str,
        database: &str,
        sql: &str,
        format: DbExportFormat,
        path: &Path,
    ) -> impl std::future::Future<Output = Result<DbExportDone, DbError>> + Send + 'static {
        let pg = self.clone();
        let reservation = self.tabs.reserve_export(tab_id, connection_id);
        let (connection_id, database, sql, path) = (
            connection_id.to_owned(),
            database.to_owned(),
            sql.to_owned(),
            path.to_owned(),
        );
        async move {
            pg.on_runtime(move |pg| async move {
                let (_reservation, mut cancel) = reservation?;
                let started_at = now_rfc3339();
                let start = Instant::now();
                let result = pg
                    .export_file(&connection_id, &database, &sql, format, &path, &mut cancel)
                    .await;
                // ponytail: share history::record once the run engine lands.
                if let Err(error) = pg.db.conn().execute(
                    "INSERT INTO db_query_history (id, connection_id, sql, source, started_at, duration_ms, rows, error)
                     SELECT ?1, ?2, ?3, 'user', ?4, ?5, ?6, ?7
                     WHERE EXISTS (SELECT 1 FROM db_connections WHERE id = ?2)",
                    params![
                        new_id(),
                        connection_id,
                        sql,
                        started_at,
                        start.elapsed().as_millis() as u64,
                        result.as_ref().ok().map(|done| done.rows),
                        result.as_ref().err().map(|error| &error.message),
                    ],
                ) {
                    tracing::warn!(%error, "Could not record PostgreSQL export in query history");
                }
                result
            })
            .await
        }
    }

    async fn export_file(
        &self,
        connection_id: &str,
        database: &str,
        sql: &str,
        format: DbExportFormat,
        path: &Path,
        cancel: &mut watch::Receiver<bool>,
    ) -> Result<DbExportDone, DbError> {
        check_cancel(cancel)?;
        let statement = export_statement(sql)?;
        let part = part_path(path).await?;
        let connection = get_connection(&self.db.conn(), connection_id)?;
        let password = self.secrets.get(connection_id)?;
        // A concurrent export must not truncate or remove another export's file.
        let file = File::create_new(&part).await.map_err(file_error)?;
        let result = async {
            let connecting = connect_raw(
                Endpoint {
                    host: &connection.host,
                    port: connection.port,
                    user: &connection.username,
                    sslmode: connection.sslmode,
                    password: password.as_deref(),
                },
                database,
            );
            let (client, driver, tls) = tokio::select! {
                biased;
                _ = cancel.changed() => return Err(export_cancelled()),
                result = connecting => result?,
            };
            let mut output = BufWriter::new(file);
            let work = async {
                check_cancel(cancel)?;
                let stream = tokio::select! {
                    biased;
                    _ = cancel.changed() => {
                        let _ = tokio::time::timeout(Duration::from_millis(400), client.cancel_token().cancel_query(tls)).await;
                        Err(export_cancelled())
                    },
                    result = export_cursor(&client, &statement, format, &mut output) => result,
                };
                let rollback_timeout = if stream.as_ref().is_err_and(|error| error.kind == DbErrorKind::Cancelled) {
                    Duration::from_millis(400)
                } else { Duration::from_secs(5) };
                let rollback = tokio::time::timeout(rollback_timeout, client.batch_execute("ROLLBACK")).await;
                drop(client);
                let flush = output.flush().await;
                drop(output);
                let done = stream?;
                rollback.map_err(|_| DbError::new(DbErrorKind::Timeout, "Export rollback timed out"))??;
                flush.map_err(file_error)?;
                // Final rename is the commit point; cancellation before it preserves the old destination.
                check_cancel(cancel)?;
                fs::rename(&part, path).await.map_err(file_error)?;
                Ok(done)
            };
            tokio::pin!(work);
            // Scope the driver to this export, including cancellation/rollback; no detached query survives it.
            tokio::select! {
                result = &mut work => result,
                _ = driver => work.await,
            }
        }
        .await;
        if result.is_err() {
            if let Err(error) = fs::remove_file(&part).await {
                if error.kind() != io::ErrorKind::NotFound {
                    return Err(DbError::internal(format!(
                        "Could not remove partial export {}: {error}",
                        part.display()
                    )));
                }
            }
        }
        result
    }
}

fn export_cancelled() -> DbError {
    DbError::new(DbErrorKind::Cancelled, "Export cancelled")
}

fn check_cancel(cancel: &watch::Receiver<bool>) -> Result<(), DbError> {
    if *cancel.borrow() {
        Err(export_cancelled())
    } else {
        Ok(())
    }
}

fn export_statement(sql: &str) -> Result<String, DbError> {
    let statements = script::split(sql);
    let [statement] = statements.as_slice() else {
        return Err(export_shape_error());
    };
    if !script::cursor_ok(statement) {
        return Err(export_shape_error());
    }
    script::check(sql, DbGuard::ReadOnly).map_err(|rejection| {
        DbError::invalid(format!(
            "Read-only export rejected token {}",
            rejection.token
        ))
    })?;
    let units = sql
        .encode_utf16()
        .skip(statement.from as usize)
        .take((statement.to - statement.from) as usize)
        .collect::<Vec<_>>();
    String::from_utf16(&units).map_err(|_| export_shape_error())
}

fn export_shape_error() -> DbError {
    DbError::invalid("export needs one SELECT, VALUES, TABLE or WITH … SELECT")
}

async fn part_path(path: &Path) -> Result<PathBuf, DbError> {
    let mut name = path
        .file_name()
        .ok_or_else(|| DbError::invalid("Export path needs a file name"))?
        .to_os_string();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !fs::metadata(parent).await.is_ok_and(|info| info.is_dir()) {
        return Err(DbError::invalid("Export parent folder must exist"));
    }
    // unique per export, so no export's target can be another export's temporary file
    name.push(format!(".{}.part", crate::ids::new_id()));
    Ok(path.with_file_name(name))
}

fn file_error(error: io::Error) -> DbError {
    DbError::internal(format!("Export file: {error}"))
}

async fn export_cursor(
    client: &Client,
    statement: &str,
    format: DbExportFormat,
    output: &mut BufWriter<File>,
) -> Result<DbExportDone, DbError> {
    client
        .batch_execute(
            "SET standard_conforming_strings = on;
             SET default_transaction_read_only = on;
             SET statement_timeout = '5min';
             BEGIN READ ONLY",
        )
        .await?;
    // Extended protocol also enforces that DECLARE contains a single SQL statement.
    client
        .execute(
            &format!("DECLARE ac_export NO SCROLL CURSOR FOR {statement}"),
            &[],
        )
        .await?;

    let mut batch = client.simple_query("FETCH 1000 FROM ac_export").await?;
    let mut columns = match batch.iter().find_map(|message| match message {
        SimpleQueryMessage::RowDescription(columns) => {
            Some(columns.iter().map(|col| col.name().to_owned()).collect())
        }
        _ => None,
    }) {
        Some(columns) => columns,
        None => client
            .prepare(statement)
            .await?
            .columns()
            .iter()
            .map(|col| col.name().to_owned())
            .collect::<Vec<_>>(),
    };

    let mut buffer = Vec::new();
    match format {
        DbExportFormat::Csv => {
            buffer.extend_from_slice(b"\xef\xbb\xbf");
            write_csv_row(
                &mut buffer,
                columns.iter().map(|column| Some(column.as_str())),
            )
            .map_err(file_error)?;
        }
        DbExportFormat::Json => {
            make_json_columns_unique(&mut columns);
            buffer.push(b'[');
        }
        DbExportFormat::Markdown => {
            write_markdown_row(&mut buffer, columns.iter().map(|name| Some(name.as_str())))
                .map_err(file_error)?;
            write_markdown_row(&mut buffer, columns.iter().map(|_| Some("---")))
                .map_err(file_error)?;
        }
    }
    output.write_all(&buffer).await.map_err(file_error)?;
    let mut bytes = buffer.len() as u64;
    let mut rows = 0;
    loop {
        let mut fetched = 0;
        for message in batch {
            let SimpleQueryMessage::Row(row) = message else {
                continue;
            };
            buffer.clear();
            let values = (0..columns.len())
                .map(|index| row.try_get(index))
                .collect::<Result<Vec<_>, _>>()?
                .into_iter();
            match format {
                DbExportFormat::Csv => write_csv_row(&mut buffer, values).map_err(file_error)?,
                DbExportFormat::Markdown => {
                    write_markdown_row(&mut buffer, values).map_err(file_error)?
                }
                DbExportFormat::Json => {
                    if rows > 0 {
                        buffer.push(b',');
                    }
                    write_json_row(&mut buffer, columns.iter().map(String::as_str).zip(values))
                        .map_err(|error| file_error(error.into()))?;
                }
            }
            output.write_all(&buffer).await.map_err(file_error)?;
            bytes += buffer.len() as u64;
            rows += 1;
            fetched += 1;
        }
        if fetched < 1000 {
            break;
        }
        batch = client.simple_query("FETCH 1000 FROM ac_export").await?;
    }
    if format == DbExportFormat::Json {
        output.write_all(b"]").await.map_err(file_error)?;
        bytes += 1;
    }
    Ok(DbExportDone { rows, bytes })
}

fn write_markdown_row<'a>(
    writer: &mut impl Write,
    fields: impl Iterator<Item = Option<&'a str>>,
) -> io::Result<()> {
    for field in fields {
        writer.write_all(b"| ")?;
        let mut chars = field.unwrap_or_default().chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\r' | '\n' => {
                    if ch == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    writer.write_all(b"<br>")?;
                }
                '&' => writer.write_all(b"&amp;")?,
                '<' => writer.write_all(b"&lt;")?,
                '>' => writer.write_all(b"&gt;")?,
                '\\' | '|' | '*' | '_' | '`' | '[' | ']' => write!(writer, "\\{ch}")?,
                _ => write!(writer, "{ch}")?,
            }
        }
        writer.write_all(b" ")?;
    }
    writer.write_all(b"|\n")
}

fn make_json_columns_unique(columns: &mut [String]) {
    let mut used: HashSet<String> = columns.iter().cloned().collect();
    let mut next_suffix = HashMap::new();
    for name in columns {
        let suffix = next_suffix.entry(name.clone()).or_insert(1);
        if *suffix == 1 {
            *suffix = 2;
            continue;
        }
        loop {
            let candidate = format!("{name}_{suffix}");
            *suffix += 1;
            if used.insert(candidate.clone()) {
                *name = candidate;
                break;
            }
        }
    }
}

fn write_csv_row<'a>(
    writer: &mut impl Write,
    fields: impl Iterator<Item = Option<&'a str>>,
) -> io::Result<()> {
    for (index, value) in fields.enumerate() {
        if index > 0 {
            writer.write_all(b",")?;
        }
        write_csv_field(writer, value)?;
    }
    writer.write_all(b"\r\n")
}

fn write_csv_field(writer: &mut impl Write, value: Option<&str>) -> io::Result<()> {
    let Some(value) = value else { return Ok(()) };
    if !(value.is_empty()
        || value.starts_with(' ')
        || value.ends_with(' ')
        || value.contains([',', '"', '\r', '\n']))
    {
        return writer.write_all(value.as_bytes());
    }
    writer.write_all(b"\"")?;
    for (index, part) in value.split('"').enumerate() {
        if index > 0 {
            writer.write_all(b"\"\"")?;
        }
        writer.write_all(part.as_bytes())?;
    }
    writer.write_all(b"\"")
}

fn write_json_row<'a>(
    writer: &mut impl Write,
    fields: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> serde_json::Result<()> {
    let mut serializer = serde_json::Serializer::new(writer);
    let mut object = serializer.serialize_map(None)?;
    for (key, value) in fields {
        object.serialize_entry(key, &value)?;
    }
    object.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-DB-3
    #[test]
    fn export_csv_quotes_fields_and_distinguishes_null_from_empty() {
        for (value, expected) in [
            (None, ""),
            (Some(""), "\"\""),
            (Some("Tiếng Việt 😀"), "Tiếng Việt 😀"),
            (Some(" leading"), "\" leading\""),
            (Some("trailing "), "\"trailing \""),
            (Some("one,two"), "\"one,two\""),
            (Some("one\rtwo"), "\"one\rtwo\""),
            (Some("one\ntwo"), "\"one\ntwo\""),
            (Some("one\"two"), "\"one\"\"two\""),
        ] {
            let mut buffer = Vec::new();
            write_csv_field(&mut buffer, value).unwrap();
            assert_eq!(buffer, expected.as_bytes(), "{value:?}");
        }
    }

    // S-DB-3
    #[test]
    fn export_json_escapes_strings_in_column_order_and_distinguishes_null_from_empty() {
        let mut buffer = Vec::new();
        write_json_row(
            &mut buffer,
            [
                ("z\"", Some("Tiếng Việt 😀\"\\\r\n\t\0")),
                ("a", None),
                ("b", Some("")),
            ]
            .into_iter(),
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(buffer).unwrap(),
            r#"{"z\"":"Tiếng Việt 😀\"\\\r\n\t\u0000","a":null,"b":""}"#
        );
    }
}
