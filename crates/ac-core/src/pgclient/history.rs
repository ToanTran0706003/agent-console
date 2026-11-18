use rusqlite::params;

use super::{
    bounded_text,
    model::{DbError, DbHistoryEntry, DbQuerySource},
};
use crate::db::Db;

pub(super) const MAX_AGENT_HISTORY_BYTES: usize = 64 * 1024;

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
    let sql = bounded_text(&entry.sql, MAX_AGENT_HISTORY_BYTES);
    let error = entry
        .error
        .as_deref()
        .map(|error| bounded_text(error, MAX_AGENT_HISTORY_BYTES));
    let mut db = db.conn();
    let tx = db.transaction()?;
    let stored_id: Option<String> = tx.query_row(
        "INSERT INTO db_query_history (id, connection_id, sql, source, session_id, started_at, duration_ms, rows, error)
         VALUES (?1, (SELECT id FROM db_connections WHERE id = ?2), ?3, 'agent', ?4, ?5, ?6, ?7, ?8)
         RETURNING connection_id",
        params![entry.id, connection_id, sql.as_ref(), entry.session_id, entry.started_at,
                entry.duration_ms, entry.rows, error.as_deref()],
        |row| row.get(0),
    )?;
    tx.execute(
        "DELETE FROM db_query_history WHERE id IN (
             SELECT id FROM db_query_history WHERE connection_id IS ?1 AND source = 'agent'
             ORDER BY started_at DESC, id DESC LIMIT -1 OFFSET 1000
         )",
        [stored_id.as_deref()],
    )?;
    tx.commit()?;
    Ok(stored_id)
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

#[cfg(test)]
mod tests {
    use super::*;

    // S-DB-9
    #[test]
    fn agent_history_prunes_by_connection_and_bounds_each_text_field() {
        let db = Db::open_in_memory().unwrap();
        db.conn().execute_batch(
            "INSERT INTO db_connections (id, name, host, port, \"database\", username, sslmode, color, created_at)
             VALUES ('db', 'db', 'host', 5432, 'db', 'user', 'disable', 'blue', 'now'),
                    ('other', 'other', 'host', 5432, 'db', 'user', 'disable', 'blue', 'now');
             INSERT INTO db_query_history (id, connection_id, sql, source, started_at)
             VALUES ('user', 'db', 'SELECT 1', 'user', '2025-01-01'),
                    ('other', 'other', 'SELECT 1', 'agent', '2025-01-01');",
        ).unwrap();
        for (prefix, id) in [("bound", Some("db")), ("unbound", Some("deleted"))] {
            for number in 0..1002 {
                let text = if number == 1001 {
                    "😀".repeat(20_000)
                } else {
                    "SELECT 1".into()
                };
                let entry = DbHistoryEntry {
                    id: format!("{prefix}-{number:04}"),
                    sql: text.clone(),
                    error: Some(text),
                    source: DbQuerySource::Agent,
                    session_id: None,
                    started_at: "2026-01-01".into(),
                    duration_ms: None,
                    rows: None,
                };
                let stored_id = record_agent(&db, id, &entry).unwrap();
                assert_eq!(stored_id.as_deref(), id.filter(|id| *id == "db"));
            }
            let latest = list(&db, if prefix == "bound" { "db" } else { "" }, 1, None).unwrap();
            assert_eq!(latest[0].id, format!("{prefix}-1001"));
            for text in [&latest[0].sql, latest[0].error.as_ref().unwrap()] {
                assert!(text.len() <= 64 * 1024);
                assert!(text.ends_with('…'));
            }
            let db = db.conn();
            let (count, oldest): (usize, String) = db
                .query_row(
                    "SELECT count(*), min(id) FROM db_query_history
                 WHERE source = 'agent' AND connection_id IS ?1",
                    [id.filter(|id| *id == "db")],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!((count, oldest), (1000, format!("{prefix}-0002")));
        }
        assert_eq!(list(&db, "other", 1, None).unwrap()[0].id, "other");
        assert_eq!(
            list(&db, "db", 1, Some("bound-0002")).unwrap()[0].id,
            "user"
        );
    }
}
