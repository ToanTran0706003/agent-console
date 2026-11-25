ALTER TABLE db_connections ADD COLUMN environment TEXT NOT NULL DEFAULT 'none'
    CHECK (environment IN ('none', 'dev', 'staging', 'prod'));
