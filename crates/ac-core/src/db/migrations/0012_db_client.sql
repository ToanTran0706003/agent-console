CREATE TABLE db_connections (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    "database" TEXT NOT NULL,
    username TEXT NOT NULL,
    sslmode TEXT NOT NULL CHECK (sslmode IN ('disable','prefer','require','verify-ca','verify-full')),
    color TEXT NOT NULL,
    write_enabled INTEGER NOT NULL DEFAULT 0,
    agent_access INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    last_used_at TEXT
);

CREATE TABLE db_query_history (
    id TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT NOT NULL REFERENCES db_connections(id) ON DELETE CASCADE,
    sql TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('user','agent')),
    session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    started_at TEXT NOT NULL,
    duration_ms INTEGER,
    rows INTEGER,
    error TEXT
);

CREATE INDEX db_query_history_connection_started ON db_query_history (connection_id, started_at);
