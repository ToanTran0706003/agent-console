CREATE TABLE backups (id TEXT PRIMARY KEY, host_id TEXT REFERENCES hosts(id) ON DELETE SET NULL, host_name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('work','distro')),
  reason TEXT NOT NULL CHECK (reason IN ('manual','before_stop','before_reboot','before_cleanup')),
  path TEXT NOT NULL, bytes INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, manifest TEXT NOT NULL DEFAULT '[]');   -- S-OPS-6
