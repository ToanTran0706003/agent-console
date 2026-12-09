-- M27-T01 (S-SH-4): terminal tabs. A workspace holds plain shells, "Terminal 1", "Terminal 2", ..., beside its sessions,
-- files and diffs. A terminal tab belongs to a session of its workspace like every tab (so it has a workspace and goes with
-- its session); its `target` is its number, which the core gives; `shell` is the shell it runs (`pwsh`, `powershell`,
-- `cmd`, `git-bash` or `wsl`, checked by the core), NULL for the default shell of Settings > Terminal. A terminal tab's
-- shell does not survive a restart: the row stays and a new shell starts in the same folder when the tab is shown.
--
-- `workspace_tabs.kind` has a CHECK that SQLite cannot alter, so the table is rebuilt the way
-- sqlite.org/lang_altertable.html ("Making Other Kinds Of Table Schema Changes") says: a new table, a copy, a drop, a rename,
-- the index again. That recipe needs foreign keys OFF, which `db::migrate` sets around the whole run. Every row keeps its
-- id, rowid (the tie-break of `position`), session, kind, target, place and pin. `open_workspaces.active_tab` names the
-- table, so it points at the rebuilt one with the same ids; no trigger or view refers to it.
CREATE TABLE workspace_tabs_new (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('session', 'file', 'diff', 'terminal')),
  target TEXT,
  position INTEGER NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
  shell TEXT CHECK (shell IS NULL OR kind = 'terminal'),
  CHECK ((kind = 'session') = (target IS NULL))
);
INSERT INTO workspace_tabs_new(rowid, id, session_id, kind, target, position, pinned)
  SELECT rowid, id, session_id, kind, target, position, pinned FROM workspace_tabs;
DROP TABLE workspace_tabs;
ALTER TABLE workspace_tabs_new RENAME TO workspace_tabs;
CREATE UNIQUE INDEX workspace_tabs_once ON workspace_tabs(session_id, kind, ifnull(target, ''));
