-- A regular, covering index for status counts; FTS is read only once on upgrade.
CREATE TABLE session_search_rows (
  transcript_rowid INTEGER PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE);
CREATE INDEX session_search_rows_session ON session_search_rows(session_id);
INSERT INTO session_search_rows SELECT rowid, session_id FROM session_search_index;

DROP TRIGGER session_search_insert;
DROP TRIGGER session_search_delete;
DROP TRIGGER session_search_update;

CREATE TRIGGER session_search_insert AFTER INSERT ON transcript
WHEN coalesce((SELECT json_extract(value_json, '$.session_search')
               FROM settings WHERE key = 'usage'), 0) = 1
BEGIN
  INSERT OR REPLACE INTO session_search_index(rowid, session_id, seq, at, text)
    SELECT new.rowid, session_id, seq, at, text FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> '';
  INSERT OR REPLACE INTO session_search_rows(transcript_rowid, session_id)
    SELECT new.rowid, session_id FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> '';
END;

CREATE TRIGGER session_search_delete AFTER DELETE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE rowid = old.rowid;
  DELETE FROM session_search_rows WHERE transcript_rowid = old.rowid;
END;

CREATE TRIGGER session_search_update AFTER UPDATE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE rowid = old.rowid;
  DELETE FROM session_search_rows WHERE transcript_rowid = old.rowid;
  INSERT OR REPLACE INTO session_search_index(rowid, session_id, seq, at, text)
    SELECT new.rowid, session_id, seq, at, text FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> ''
      AND coalesce((SELECT json_extract(value_json, '$.session_search')
                    FROM settings WHERE key = 'usage'), 0) = 1;
  INSERT OR REPLACE INTO session_search_rows(transcript_rowid, session_id)
    SELECT new.rowid, session_id FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> ''
      AND coalesce((SELECT json_extract(value_json, '$.session_search')
                    FROM settings WHERE key = 'usage'), 0) = 1;
END;
