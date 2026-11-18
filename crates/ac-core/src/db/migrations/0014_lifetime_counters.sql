-- Count successful inserts since tracking began, including blank and terminal sessions.
-- Do not infer earlier (possibly deleted) history from the sessions still present.
CREATE TABLE lifetime_counters (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  sessions_created INTEGER NOT NULL DEFAULT 0 CHECK (sessions_created >= 0),
  tracking_since TEXT NOT NULL);
INSERT INTO lifetime_counters VALUES (1, 0, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

CREATE TRIGGER lifetime_session_created AFTER INSERT ON sessions
BEGIN
  UPDATE lifetime_counters SET sessions_created = sessions_created + 1 WHERE id = 1;
END;
