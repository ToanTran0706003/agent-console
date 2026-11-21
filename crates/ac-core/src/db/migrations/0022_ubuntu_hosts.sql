CREATE TABLE host_boots (host_id TEXT PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE, boot_id TEXT NOT NULL, read_at TEXT NOT NULL);
ALTER TABLE sessions ADD COLUMN boot_id TEXT;
ALTER TABLE sessions ADD COLUMN lost_boot_id TEXT;
ALTER TABLE sessions ADD COLUMN lost_reason TEXT CHECK (lost_reason IN ('host_rebooted','wsl_restarted','wsl_stopped','app_stopped'));
ALTER TABLE sessions ADD COLUMN lost_dismissed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN ram_limit_mb INTEGER;
ALTER TABLE sessions ADD COLUMN cpu_limit_pct INTEGER;
ALTER TABLE sessions ADD COLUMN team_ram_limit_mb INTEGER;
ALTER TABLE sessions ADD COLUMN team_cpu_limit_pct INTEGER;
CREATE TABLE team_pending (id TEXT PRIMARY KEY, lead_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('worker','message')), worker_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
  ord INTEGER NOT NULL, payload TEXT NOT NULL, created_at TEXT NOT NULL);
