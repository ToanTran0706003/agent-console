-- M28-T06 (S-SH-4): tabs per workspace. A workspace is a worktree, a folder project on one host, or a session whose
-- worktree row is gone. A tab's workspace is not stored: it follows from its session (`tabs.rs`, `KEYS`), so a tab never
-- sits in the wrong workspace. A tab goes with its session.
CREATE TABLE workspace_tabs (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('session', 'file', 'diff')),
  target TEXT,
  position INTEGER NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
  CHECK ((kind = 'session') = (target IS NULL))
);
CREATE UNIQUE INDEX workspace_tabs_once ON workspace_tabs(session_id, kind, ifnull(target, ''));

CREATE TABLE open_workspaces (
  workspace_key TEXT PRIMARY KEY,
  active_tab TEXT REFERENCES workspace_tabs(id) ON DELETE SET NULL,
  last_visit TEXT NOT NULL,
  is_current INTEGER NOT NULL DEFAULT 0 CHECK (is_current IN (0, 1))
);
CREATE UNIQUE INDEX open_workspaces_one_current ON open_workspaces(is_current) WHERE is_current = 1;

-- The tabs of 0027/0028 become session tabs with their position and pin. A row whose session is gone stays behind:
-- foreign keys are off while migrations run.
INSERT INTO workspace_tabs(id, session_id, kind, target, position, pinned)
  SELECT lower(hex(randomblob(16))), t.session_id, 'session', NULL, t.position, t.pinned
  FROM open_tabs t JOIN sessions s ON s.id = t.session_id;

-- One open workspace per key. The old focused tab's workspace is the open one, with that tab active. The key is the rule
-- of `KEYS` in tabs.rs as it stands at 0029.
INSERT INTO open_workspaces(workspace_key, active_tab, last_visit, is_current)
  SELECT k.key, max(CASE WHEN o.focused = 1 THEN k.id END), strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), max(o.focused)
  FROM (
    SELECT t.id, t.session_id,
      CASE WHEN w.id IS NOT NULL THEN 'wt:' || w.id
           WHEN p.kind = 'folder' THEN 'dir:' || p.id || '@' || s.host_id
           ELSE 's:' || s.id END AS key
    FROM workspace_tabs t JOIN sessions s ON s.id = t.session_id JOIN projects p ON p.id = s.project_id
    LEFT JOIN worktrees w ON w.id = s.worktree_id
  ) k JOIN open_tabs o ON o.session_id = k.session_id
  GROUP BY k.key;

DROP TABLE open_tabs;
