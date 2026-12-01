-- M25-T02: the index of the conversations the agent CLIs stored on this computer (S-HI-1, S-HI-7). It copies only the
-- fields PROTOCOLS "Session files on disk" lists, and the CLI's files are never changed. `offset` is a keyword in
-- SQL, so the queries write it quoted.
CREATE TABLE history_roots (
  id INTEGER PRIMARY KEY,
  provider TEXT NOT NULL CHECK (provider IN ('claude','codex')),
  path TEXT NOT NULL,
  account_id TEXT,
  UNIQUE (provider, path));
CREATE TABLE history_files (
  path TEXT PRIMARY KEY,
  root_id INTEGER NOT NULL REFERENCES history_roots(id) ON DELETE CASCADE,
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  "offset" INTEGER NOT NULL,
  unreadable INTEGER NOT NULL DEFAULT 0);
CREATE INDEX history_files_root ON history_files(root_id);
CREATE TABLE history_sessions (
  id TEXT PRIMARY KEY,
  root_id INTEGER NOT NULL REFERENCES history_roots(id) ON DELETE CASCADE,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex')),
  cli_session_id TEXT NOT NULL,
  folder TEXT NOT NULL,
  branch TEXT,
  model TEXT,
  title TEXT NOT NULL,
  first_prompt TEXT NOT NULL,
  last_text TEXT NOT NULL,
  messages INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  path TEXT NOT NULL REFERENCES history_files(path) ON DELETE CASCADE);
CREATE INDEX history_sessions_updated ON history_sessions(updated_at, id);
CREATE INDEX history_sessions_created ON history_sessions(created_at, id);
CREATE INDEX history_sessions_path ON history_sessions(path);
CREATE INDEX history_sessions_folder ON history_sessions(folder COLLATE NOCASE);
-- The search text, kept in step with history_sessions by the triggers below (rowid = history_sessions.rowid).
CREATE VIRTUAL TABLE history_fts USING fts5(title, folder, branch, model, first_prompt, last_text);
CREATE TRIGGER history_sessions_fts_insert AFTER INSERT ON history_sessions BEGIN
  INSERT INTO history_fts(rowid, title, folder, branch, model, first_prompt, last_text)
  VALUES (new.rowid, new.title, new.folder, coalesce(new.branch, ''), coalesce(new.model, ''), new.first_prompt,
          new.last_text);
END;
CREATE TRIGGER history_sessions_fts_delete AFTER DELETE ON history_sessions BEGIN
  DELETE FROM history_fts WHERE rowid = old.rowid;
END;
CREATE TRIGGER history_sessions_fts_update AFTER UPDATE ON history_sessions BEGIN
  DELETE FROM history_fts WHERE rowid = old.rowid;
  INSERT INTO history_fts(rowid, title, folder, branch, model, first_prompt, last_text)
  VALUES (new.rowid, new.title, new.folder, coalesce(new.branch, ''), coalesce(new.model, ''), new.first_prompt,
          new.last_text);
END;
