CREATE TABLE ledger_drafts (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  ticket TEXT NOT NULL,
  body_md TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('draft','written','discarded')),
  created_at TEXT NOT NULL,
  written_at TEXT);
CREATE INDEX ledger_drafts_session ON ledger_drafts(session_id);
