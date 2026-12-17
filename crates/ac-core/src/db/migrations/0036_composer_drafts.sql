CREATE TABLE composer_drafts (
    kind TEXT NOT NULL CHECK (kind IN ('session', 'db')),
    session_id TEXT NOT NULL,
    session_ref TEXT GENERATED ALWAYS AS (CASE WHEN kind = 'session' THEN session_id END) STORED
        REFERENCES sessions(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    attachments TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY (kind, session_id)
);
CREATE INDEX composer_drafts_session ON composer_drafts(session_ref);
