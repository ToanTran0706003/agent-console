-- M11-T14 (S-VM-8): hosts of kind ssh and docker, each with the name it is reached by (`target`: the SSH alias or the
-- container name) and the folder on it that holds the worktrees of its sessions (`work_root`); `project_hosts` is the
-- repo path of a project on a host.
--
-- `hosts.kind` has a CHECK that SQLite cannot alter, and `sessions.host_id` refers to `hosts(id)`, so the table is
-- rebuilt the way sqlite.org/lang_altertable.html ("Making Other Kinds Of Table Schema Changes") says: a new table,
-- a copy, a drop, a rename. That recipe needs foreign keys OFF, which cannot be switched inside this transaction:
-- `db::migrate` turns them off around the whole run and on again after it. Every row keeps its id, kind, name, distro
-- and enabled flag; the new columns are NULL. Only the foreign key of `sessions.host_id` refers to `hosts` (no index,
-- trigger or view does), and it names the table, so it points at the rebuilt one.
CREATE TABLE hosts_new (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('local','wsl','ssh','docker')),
  name TEXT NOT NULL, distro TEXT, enabled INTEGER NOT NULL DEFAULT 1,
  target TEXT, work_root TEXT);
INSERT INTO hosts_new(id, kind, name, distro, enabled) SELECT id, kind, name, distro, enabled FROM hosts;
DROP TABLE hosts;
ALTER TABLE hosts_new RENAME TO hosts;

-- ponytail: no Rust API yet, M11-T17 reads and writes it. One repo path per project and host (S-VM-10).
CREATE TABLE project_hosts (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
  repo_path TEXT NOT NULL,
  PRIMARY KEY (project_id, host_id));
