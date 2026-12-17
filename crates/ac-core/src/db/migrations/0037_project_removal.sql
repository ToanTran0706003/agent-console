-- The journal is independent of the projects and sessions it outlives.
CREATE TABLE project_removal_journal (
  project_id TEXT NOT NULL,
  session_id TEXT NOT NULL,
  runtime_json TEXT NOT NULL,
  PRIMARY KEY (project_id, session_id)
);
