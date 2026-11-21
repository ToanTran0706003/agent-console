CREATE TABLE team_pending_new (
  id TEXT PRIMARY KEY,
  lead_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('worker','message')),
  worker_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  ord INTEGER NOT NULL,
  payload TEXT NOT NULL,
  created_at TEXT NOT NULL
);
INSERT INTO team_pending_new SELECT * FROM team_pending;
DROP TABLE team_pending;
ALTER TABLE team_pending_new RENAME TO team_pending;
