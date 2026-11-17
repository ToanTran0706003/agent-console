-- Cache contains counts and scope metadata only, never transcript content.
CREATE TABLE usage_file_cache (
  path TEXT NOT NULL, provider TEXT NOT NULL,
  size INTEGER NOT NULL, mtime TEXT NOT NULL, totals_json TEXT NOT NULL,
  PRIMARY KEY (path, provider));

CREATE VIRTUAL TABLE session_search_index USING fts5(
  session_id UNINDEXED, seq UNINDEXED, at UNINDEXED, text,
  tokenize = 'unicode61');

-- Keep the searchable copy restricted to conversation content from our own database.
CREATE VIEW session_search_text AS
SELECT session_id, seq, at,
  trim(coalesce(json_extract(event_json, '$.text'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.summary'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.output_preview'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.message'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.input'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.questions'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.answers'), '') || ' ' ||
       coalesce(json_extract(event_json, '$.diff'), '')) AS text
FROM transcript WHERE json_valid(event_json);

CREATE TRIGGER session_search_insert AFTER INSERT ON transcript
WHEN coalesce((SELECT json_extract(value_json, '$.session_search')
               FROM settings WHERE key = 'usage'), 0) = 1
BEGIN
  INSERT INTO session_search_index(session_id, seq, at, text)
    SELECT session_id, seq, at, text FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> '';
END;

CREATE TRIGGER session_search_delete AFTER DELETE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE session_id = old.session_id AND seq = old.seq;
END;

CREATE TRIGGER session_search_update AFTER UPDATE ON transcript
BEGIN
  DELETE FROM session_search_index WHERE session_id = old.session_id AND seq = old.seq;
  INSERT INTO session_search_index(session_id, seq, at, text)
    SELECT session_id, seq, at, text FROM session_search_text
    WHERE session_id = new.session_id AND seq = new.seq AND text <> ''
      AND coalesce((SELECT json_extract(value_json, '$.session_search')
                    FROM settings WHERE key = 'usage'), 0) = 1;
END;
