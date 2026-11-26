//! M17-T12 construction measurement, separate from measured native app startup.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::time::Instant;

use ac_core::db::Db;
use ac_core::pgclient::secrets::MemoryStore;
use ac_core::pgclient::PgClient;

// S-DB-10 — DB_CLIENT §1b: construction has no saved connection, socket or query.
#[test]
#[ignore = "explicit local performance measurement"]
fn empty_pgclient_construction() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let secrets = Arc::new(MemoryStore::default());
    let mut times = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let started = Instant::now();
        let client = PgClient::new(db.clone(), secrets.clone(), runtime.handle().clone());
        times.push(started.elapsed().as_nanos());
        assert!(client.list().unwrap().is_empty());
        assert!(client.status().unwrap().is_empty());
        drop(client);
    }
    times.sort_unstable();
    println!(
        "empty PgClient::new: samples={} median={}ns p90={}ns max={}ns; SQLite/runtime/MemoryStore initialized outside timing; no connection or query",
        times.len(), times[5_000], times[8_999], times[9_999]
    );
}
