-- S-SE-13 / R8: the commit a worktree was created from, so a HEAD-relative base cannot hide unpushed work.
ALTER TABLE worktrees ADD COLUMN base_commit TEXT;
