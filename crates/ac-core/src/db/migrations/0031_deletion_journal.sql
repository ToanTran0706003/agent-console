CREATE TABLE deletion_journal (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    delete_branch INTEGER NOT NULL,
    stage TEXT NOT NULL CHECK(stage IN ('Checked','Stopped','FilesRemoved','RowsRemoved')),
    worktree_path TEXT NOT NULL,
    identity TEXT NOT NULL,
    registration TEXT,
    local_files TEXT NOT NULL,
    error TEXT
);
CREATE UNIQUE INDEX deletion_pending_session ON deletion_journal(session_id) WHERE stage != 'RowsRemoved';
