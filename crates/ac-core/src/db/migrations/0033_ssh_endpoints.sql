ALTER TABLE hosts ADD COLUMN ssh_config_route INTEGER NOT NULL DEFAULT 0 CHECK(ssh_config_route IN (0,1));
ALTER TABLE hosts ADD COLUMN ssh_requires_endpoint INTEGER NOT NULL DEFAULT 0 CHECK(ssh_requires_endpoint IN (0,1));
CREATE TABLE ssh_endpoints (
    host_id TEXT PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE,
    address TEXT NOT NULL,
    port INTEGER NOT NULL CHECK(port BETWEEN 1 AND 65535),
    user TEXT NOT NULL,
    key_path TEXT,
    UNIQUE(address,port,user)
);
