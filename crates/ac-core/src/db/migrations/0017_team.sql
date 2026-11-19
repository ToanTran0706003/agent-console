-- S-TEAM-1/10: a team lead, or a worker of one; NULL for every other session.
ALTER TABLE sessions ADD COLUMN team_role TEXT CHECK (team_role IN ('lead','worker'));
ALTER TABLE sessions ADD COLUMN team_lead_id TEXT REFERENCES sessions(id) ON DELETE SET NULL;
CREATE INDEX sessions_team_lead ON sessions(team_lead_id) WHERE team_lead_id IS NOT NULL;
