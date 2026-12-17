ALTER TABLE deletion_journal ADD COLUMN archive_attempt INTEGER NOT NULL DEFAULT 0;
ALTER TABLE deletion_journal ADD COLUMN archive_error TEXT;
ALTER TABLE deletion_journal ADD COLUMN waived_attempt INTEGER;
