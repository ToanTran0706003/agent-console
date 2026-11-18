use rusqlite::params;

use super::model::{DbError, DbHistoryEntry, DbQuerySource};
use crate::db::Db;

pub(super) fn record(db: &Db, connection_id: &str, entry: &DbHistoryEntry) -> Result<(), DbError> {
    let source = match entry.source {
        DbQuerySource::User => "user",
        DbQuerySource::Agent => "agent",
    };
    db.conn().execute(
        "INSERT INTO db_query_history (id, connection_id, sql, source, session_id, started_at, duration_ms, rows, error)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![entry.id, connection_id, entry.sql, source, entry.session_id, entry.started_at,
                entry.duration_ms, entry.rows, entry.error],
    )?;
    Ok(())
}

pub(super) fn record_agent(
    db: &Db,
    connection_id: Option<&str>,
    entry: &DbHistoryEntry,
) -> Result<Option<String>, DbError> {
    Ok(db.conn().query_row(
        "INSERT INTO db_query_history (id, connection_id, sql, source, session_id, started_at, duration_ms, rows, error)
         VALUES (?1, (SELECT id FROM db_connections WHERE id = ?2), ?3, 'agent', ?4, ?5, ?6, ?7, ?8)
         RETURNING connection_id",
        params![entry.id, connection_id, entry.sql, entry.session_id, entry.started_at,
                entry.duration_ms, entry.rows, entry.error],
        |row| row.get(0),
    )?)
}

pub(super) fn list(
    db: &Db,
    connection_id: &str,
    limit: i64,
    before: Option<&str>,
) -> Result<Vec<DbHistoryEntry>, DbError> {
    let db = db.conn();
    let mut query = db.prepare(
        "SELECT id, sql, source, session_id, started_at, duration_ms, rows, error
         FROM db_query_history
         WHERE connection_id IS NULLIF(?1, '') AND (?2 IS NULL OR (started_at, id) < (
             SELECT started_at, id FROM db_query_history WHERE id = ?2 AND connection_id IS NULLIF(?1, '')
         ))
         ORDER BY started_at DESC, id DESC LIMIT ?3",
    )?;
    let entries = query.query_map(params![connection_id, before, limit.clamp(1, 500)], |row| {
        let source = match row.get_ref(2)?.as_str()? {
            "user" => DbQuerySource::User,
            "agent" => DbQuerySource::Agent,
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        Ok(DbHistoryEntry {
            id: row.get(0)?,
            sql: row.get(1)?,
            source,
            session_id: row.get(3)?,
            started_at: row.get(4)?,
            duration_ms: row.get(5)?,
            rows: row.get(6)?,
            error: row.get(7)?,
        })
    })?;
    Ok(entries.collect::<rusqlite::Result<_>>()?)
}
