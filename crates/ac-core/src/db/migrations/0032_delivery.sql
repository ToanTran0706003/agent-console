CREATE TABLE delivery (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    run_token TEXT NOT NULL,
    request_id TEXT,
    ask_token TEXT,
    state TEXT NOT NULL CHECK (state IN ('attempted','delivered','failed')),
    error TEXT,
    text TEXT NOT NULL DEFAULT '',
    attachments TEXT NOT NULL DEFAULT '[]',
    steered INTEGER NOT NULL DEFAULT 0,
    response TEXT,
    secret INTEGER NOT NULL DEFAULT 0,
    client_id TEXT,
    parent_id TEXT UNIQUE,
    discarded INTEGER NOT NULL DEFAULT 0,
    UNIQUE(session_id, client_id)
);
CREATE INDEX delivery_session ON delivery(session_id,seq);
