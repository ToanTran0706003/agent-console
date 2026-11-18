//! A light PostgreSQL client (docs/design/DB_CLIENT.md): saved connections and their passwords, server connections
//! opened on demand, and the schema browser. Nothing here opens a socket or spawns a task before the user first opens
//! a connection (§1b).
pub mod model;
pub mod schema;
pub mod secrets;
#[cfg(any(test, feature = "testing"))]
pub mod test_cluster;
