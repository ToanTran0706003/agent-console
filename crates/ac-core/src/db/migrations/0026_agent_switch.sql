-- M15 (S-SW-*, ARCHITECTURE §17.2): switch agent in a session.
-- Parked conversations: one row per (session, agent, account) that is NOT the current one.
-- The current conversation stays in sessions.agent / agent_ref / account_id / model / effort / permission_mode.
CREATE TABLE session_conversations (
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex')),
  account_key TEXT NOT NULL,             -- accounts.id, or '' for System default
  agent_ref TEXT,                        -- Claude session_id / Codex thread id; NULL after a failed resume
  model TEXT, effort TEXT, permission_mode TEXT,
  left_seq INTEGER NOT NULL,             -- transcript seq when the session switched away (S-SW-7 "since")
  left_at TEXT NOT NULL,
  limited_until TEXT,                    -- the reset time of the limit it left with, if any
  remind_on_reset INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (session_id, agent, account_key));
CREATE TABLE handoffs (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  from_agent TEXT NOT NULL, to_agent TEXT NOT NULL, account_changed INTEGER NOT NULL DEFAULT 0,
  resumed INTEGER NOT NULL, text TEXT NOT NULL, est_tokens INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','handed_off','delivered','uncertain')),
  created_at TEXT NOT NULL, sent_at TEXT);
CREATE TABLE scheduled_sends (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  agent TEXT NOT NULL, account_key TEXT NOT NULL, text TEXT NOT NULL, attachments_json TEXT NOT NULL DEFAULT '[]',
  due_at TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','handed_off','delivered','uncertain','cancelled')),
  created_at TEXT NOT NULL, sent_at TEXT);
CREATE UNIQUE INDEX scheduled_sends_one_pending ON scheduled_sends(session_id) WHERE state = 'pending';
ALTER TABLE sessions ADD COLUMN limit_json TEXT;          -- the current agent's LimitHit, NULL when none
ALTER TABLE sessions ADD COLUMN switch_back TEXT CHECK (switch_back IN ('claude','codex'));   -- the S-SW-15 offer
