//! A private PostgreSQL cluster for tests (DB_CLIENT.md §10): never the user's servers.
use std::sync::Arc;

use super::model::DbConnectionInput;

pub struct TestCluster {
    port: u16,
}

impl TestCluster {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The dialog's fields for this cluster: host 127.0.0.1, its port, user `ac_test`, sslmode disable, no password.
    pub fn input(&self, database: &str) -> DbConnectionInput {
        let _ = database;
        todo!("DB-R1 job schema")
    }

    /// A plain client on `database`; its connection task runs on the current tokio runtime.
    pub async fn client(&self, database: &str) -> tokio_postgres::Client {
        let _ = database;
        todo!("DB-R1 job schema")
    }
}

/// This test binary's cluster, started on first use and stopped when the last test holding it drops it; `None`, with
/// a printed reason naming `AC_PG_BIN`, when no PostgreSQL binaries are found (the test then returns early).
pub fn cluster() -> Option<Arc<TestCluster>> {
    todo!("DB-R1 job schema")
}
