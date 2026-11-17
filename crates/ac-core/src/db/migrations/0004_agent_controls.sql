-- S-MD-1, S-CX-1: NULL model/effort follows the CLI default.
ALTER TABLE sessions ADD COLUMN model TEXT;
ALTER TABLE sessions ADD COLUMN effort TEXT;
ALTER TABLE sessions ADD COLUMN context_usage TEXT;
ALTER TABLE sessions ADD COLUMN cost_usd REAL;
-- Claude reports a cumulative total for its conversation; local commands repeat it.
ALTER TABLE sessions ADD COLUMN agent_cost_usd REAL NOT NULL DEFAULT 0;
