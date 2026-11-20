CREATE TABLE meetings (
  id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
  repo_path TEXT NOT NULL, head_commit TEXT, problem TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('ready','running','awaiting_user','paused','stopped','writing_minutes','finished')),
  round INTEGER NOT NULL DEFAULT 0, round_limit INTEGER NOT NULL CHECK (round_limit BETWEEN 1 AND 10),
  extra_round_queued INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 0, next_seq INTEGER NOT NULL DEFAULT 1,
  token_budget INTEGER NOT NULL DEFAULT 0, warned_80 INTEGER NOT NULL DEFAULT 0, pause_reason TEXT,
  minutes_turn_id TEXT, minutes_status TEXT CHECK (minutes_status IN ('draft','final','failed')),
  incomplete_discussion INTEGER NOT NULL DEFAULT 0, handoff_session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE TABLE meeting_peers (
  meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex')), role TEXT NOT NULL, model TEXT, cli_ref TEXT,
  PRIMARY KEY (meeting_id, agent)
);
CREATE TABLE meeting_turns (
  id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, seq INTEGER NOT NULL,
  agent TEXT NOT NULL, round INTEGER NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('analysis','critique','minutes')),
  status TEXT NOT NULL CHECK (status IN ('queued','running','complete','interrupted','failed')), attempt INTEGER NOT NULL,
  wait TEXT, text TEXT NOT NULL DEFAULT '', tokens INTEGER, denials_json TEXT NOT NULL DEFAULT '[]', error TEXT,
  started_at TEXT, finished_at TEXT, UNIQUE (meeting_id, agent, round, kind, attempt)
);
CREATE UNIQUE INDEX meeting_turns_one_answer ON meeting_turns(meeting_id, agent, round, kind) WHERE status = 'complete';
CREATE INDEX meeting_turns_timeline ON meeting_turns(meeting_id, seq);

CREATE TABLE meeting_messages (
  id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, seq INTEGER NOT NULL,
  target TEXT NOT NULL CHECK (target IN ('all','claude','codex')), text TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('queued','delivered','unanswered')), delivered_round INTEGER, created_at TEXT NOT NULL
);
CREATE INDEX meeting_messages_timeline ON meeting_messages(meeting_id, seq);

CREATE TABLE meeting_attachments (
  id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  message_id TEXT REFERENCES meeting_messages(id) ON DELETE CASCADE, name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('text','image')), bytes INTEGER NOT NULL, delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX meeting_attachments_parent ON meeting_attachments(meeting_id, message_id);

-- Foreign-key detaches happen outside the meeting write methods.
CREATE TRIGGER meeting_link_detached AFTER UPDATE OF project_id, handoff_session_id ON meetings
WHEN NEW.rev = OLD.rev AND (
  (OLD.project_id IS NOT NULL AND NEW.project_id IS NULL) OR
  (OLD.handoff_session_id IS NOT NULL AND NEW.handoff_session_id IS NULL)
)
BEGIN
  UPDATE meetings SET rev = rev + 1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = NEW.id;
END;
