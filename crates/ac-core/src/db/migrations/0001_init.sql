CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, root_path TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('repo','group','folder')),
  color TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0, sort INTEGER NOT NULL DEFAULT 0,
  config_json TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL);
CREATE TABLE repos (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL, path TEXT NOT NULL UNIQUE, default_branch TEXT NOT NULL);
CREATE TABLE hosts (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('local','wsl')),
  name TEXT NOT NULL, distro TEXT, enabled INTEGER NOT NULL DEFAULT 1);
CREATE TABLE accounts (
  id TEXT PRIMARY KEY, provider TEXT NOT NULL CHECK (provider IN ('claude','codex')),
  label TEXT NOT NULL, config_dir TEXT, is_default INTEGER NOT NULL DEFAULT 0);
CREATE TABLE worktrees (
  id TEXT PRIMARY KEY, repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE, branch TEXT NOT NULL, base_ref TEXT NOT NULL, created_at TEXT NOT NULL);
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  worktree_id TEXT REFERENCES worktrees(id) ON DELETE SET NULL,
  host_id TEXT NOT NULL REFERENCES hosts(id),
  account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
  parent_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  title TEXT NOT NULL, creature TEXT NOT NULL, auto_named INTEGER NOT NULL DEFAULT 1,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex','blank')),
  mode TEXT NOT NULL CHECK (mode IN ('chat','terminal')),
  state TEXT NOT NULL, work_status TEXT NOT NULL DEFAULT 'in_progress',
  note TEXT NOT NULL DEFAULT '', pinned INTEGER NOT NULL DEFAULT 0,
  ticket TEXT, agent_ref TEXT,          -- claude session_id / codex thread id, for resume
  last_seq INTEGER NOT NULL DEFAULT 0, seen_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE transcript (
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL, at TEXT NOT NULL, event_json TEXT NOT NULL,
  PRIMARY KEY (session_id, seq));
CREATE TABLE queued_messages (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, text TEXT NOT NULL, attachments_json TEXT NOT NULL DEFAULT '[]');
CREATE TABLE settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
CREATE TABLE usage_snapshots (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, window TEXT NOT NULL,
  used_percent REAL NOT NULL, resets_at TEXT, observed_at TEXT NOT NULL,
  PRIMARY KEY (account_id, window));
