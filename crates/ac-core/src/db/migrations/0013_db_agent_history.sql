-- A tool call can be refused without a saved connection, including after a project is unbound.
-- The session identifier is part of the audit record even if the session is later deleted.
ALTER TABLE db_query_history RENAME TO db_query_history_previous;
DROP INDEX db_query_history_connection_started;

CREATE TABLE db_query_history (
    id TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT REFERENCES db_connections(id) ON DELETE CASCADE,
    sql TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('user','agent')),
    session_id TEXT,
    started_at TEXT NOT NULL,
    duration_ms INTEGER,
    rows INTEGER,
    error TEXT,
    CHECK (source = 'agent' OR connection_id IS NOT NULL)
);

INSERT INTO db_query_history (id, connection_id, sql, source, session_id, started_at, duration_ms, rows, error)
SELECT id, connection_id, sql, source, session_id, started_at, duration_ms, rows, error
FROM db_query_history_previous;
DROP TABLE db_query_history_previous;
CREATE INDEX db_query_history_connection_started ON db_query_history (connection_id, started_at);
