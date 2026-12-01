-- M20-T27 (S-SH-4): the session tabs of the title bar, in order, and the focused one. A tab never outlives its session.
CREATE TABLE open_tabs (
  session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  focused INTEGER NOT NULL DEFAULT 0 CHECK (focused IN (0, 1))
);
CREATE UNIQUE INDEX open_tabs_one_focus ON open_tabs(focused) WHERE focused = 1;
