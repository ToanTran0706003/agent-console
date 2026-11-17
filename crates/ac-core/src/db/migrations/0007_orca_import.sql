ALTER TABLE accounts ADD COLUMN source TEXT;
ALTER TABLE accounts ADD COLUMN external_id TEXT;
CREATE TABLE orca_import_state (provider TEXT PRIMARY KEY NOT NULL);
CREATE TABLE orca_account_exclusions (
    provider TEXT NOT NULL,
    external_id TEXT NOT NULL,
    PRIMARY KEY (provider, external_id)
);
