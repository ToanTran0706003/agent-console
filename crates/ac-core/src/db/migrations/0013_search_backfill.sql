-- One durable rebuild range; NULL upper_rowid means it has not started yet.
CREATE TABLE session_search_progress (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  cursor INTEGER NOT NULL,
  upper_rowid INTEGER);
INSERT INTO session_search_progress VALUES (1, 0, NULL);

-- Align FTS rowids with transcript rowids for indexed replacement/deletion.
-- Older search copies used independently allocated rowids and must rebuild once.
DELETE FROM session_search_index;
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
END;

CREATE TRIGGER session_search_delete AFTER DELETE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE rowid = old.rowid;
END;

CREATE TRIGGER session_search_update AFTER UPDATE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE rowid = old.rowid;
  INSERT OR REPLACE INTO session_search_index(rowid, session_id, seq, at, text)
    SELECT new.rowid, session_id, seq, at, text FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> ''
      AND coalesce((SELECT json_extract(value_json, '$.session_search')
                    FROM settings WHERE key = 'usage'), 0) = 1;
END;
