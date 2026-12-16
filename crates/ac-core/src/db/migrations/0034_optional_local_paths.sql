-- db::migrate disables foreign keys so dropping the old tables cannot cascade to their dependents.
CREATE TABLE projects_new (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, root_path TEXT,
  kind TEXT NOT NULL CHECK (kind IN ('repo','group','folder')),
  color TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0, sort INTEGER NOT NULL DEFAULT 0,
  config_json TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL);
INSERT INTO projects_new(rowid, id, name, root_path, kind, color, hidden, sort, config_json, created_at)
SELECT rowid, id, name, root_path, kind, color, hidden, sort, config_json, created_at FROM projects;

CREATE TABLE repos_new (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL, path TEXT UNIQUE, default_branch TEXT NOT NULL);
INSERT INTO repos_new(rowid, id, project_id, name, path, default_branch)
SELECT rowid, id, project_id, name, path, default_branch FROM repos;

DROP TABLE repos;
DROP TABLE projects;
ALTER TABLE projects_new RENAME TO projects;
ALTER TABLE repos_new RENAME TO repos;
