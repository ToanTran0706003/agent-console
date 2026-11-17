-- S-SE-12: retain provenance independently of the editable session title.
-- Old sessions have no provable branch provenance and are never auto-renamed.
ALTER TABLE sessions ADD COLUMN auto_branch TEXT;
ALTER TABLE sessions ADD COLUMN first_prompt_named INTEGER NOT NULL DEFAULT 0;
