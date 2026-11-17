-- S-PM-1: how freely the agent of a chat session may act without asking; kept so Wake starts it the same way.
ALTER TABLE sessions ADD COLUMN permission_mode TEXT NOT NULL DEFAULT 'ask'
  CHECK (permission_mode IN ('ask','accept_edits','plan','bypass'));
