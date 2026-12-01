#![cfg(feature = "testing")]
//! S-RS-9: long database work lets other work run between its steps.
//!
//! These tests time how long another thread waits for the connection, so they live in a binary of their own and run
//! one at a time: inside the library's parallel suite, the machine's load alone can add tens of milliseconds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::hosts::HostService;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput};
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use ac_core::Core;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn count(db: &Db, sql: &str, id: &str) -> i64 {
    db.conn().query_row(sql, [id], |r| r.get(0)).unwrap()
}

/// The longest time another thread waited for the connection while `work` ran.
fn longest_wait(db: &Arc<Db>, work: impl FnOnce()) -> Duration {
    let done = Arc::new(AtomicBool::new(false));
    let prober = {
        let (db, done) = (db.clone(), done.clone());
        std::thread::spawn(move || {
            let mut worst = Duration::ZERO;
            while !done.load(Ordering::SeqCst) {
                let asked = Instant::now();
                drop(db.conn());
                worst = worst.max(asked.elapsed());
                std::thread::sleep(Duration::from_millis(1));
            }
            worst
        })
    };
    work();
    done.store(true, Ordering::SeqCst);
    prober.join().unwrap()
}

/// `rows` settings of about 2 KB each, keyed `<prefix>.<n>`, in one transaction.
fn put(db: &Db, prefix: &str, rows: usize) {
    let mut conn = db.conn();
    let tx = conn.transaction().unwrap();
    let value = format!("\"{}\"", "v".repeat(2000));
    for i in 0..rows {
        tx.execute(
            "INSERT INTO settings(key, value_json) VALUES (?1, ?2)",
            rusqlite::params![format!("{prefix}.{i}"), value],
        )
        .unwrap();
    }
    tx.commit().unwrap();
}

// S-RS-9
#[test]
fn second_compact_never_holds_the_connection_long() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = ac_core::testing::temp_dir();
    let core =
        Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap();
    // 40 MB of deleted rows in front of 10 MB of kept ones, so the steps have pages to move
    let churn = |round: usize| {
        put(&core.db, "probe", 20_000);
        put(&core.db, &format!("kept{round}"), 5_000);
        core.db
            .conn()
            .execute("DELETE FROM settings WHERE key LIKE 'probe.%'", [])
            .unwrap();
    };
    churn(1);
    core.storage_compact().unwrap();
    churn(2);
    let started = Instant::now();
    let worst = longest_wait(&core.db, || {
        core.storage_compact().unwrap();
    });
    let total = started.elapsed();
    // Steps mean no wait comes near the whole compaction. A fixed 50 ms alone failed on a loaded machine (57.8 and
    // 63.7 ms in two merge gates on 01/12/2026), so the bound also scales with the machine: a third of the total.
    // One hold for the whole compaction still fails, since then the wait is about the total.
    assert!(
        worst <= Duration::from_millis(50).max(total / 3),
        "another thread waited {worst:?} for the connection (the compaction took {total:?})"
    );
    let free: i64 = core
        .db
        .conn()
        .pragma_query_value(None, "freelist_count", |r| r.get(0))
        .unwrap();
    assert_eq!(free, 0, "every free page given back");
}

// S-RS-9
#[test]
fn deleting_a_long_session_lets_other_work_run() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = ac_core::testing::temp_dir();
    let folder = ac_core::testing::temp_dir();
    let db = Arc::new(Db::open(&dir.path().join("agent-console.db")).unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let sessions = SessionService::new(
        db.clone(),
        sink,
        Arc::new(NoopRuntime),
        settings,
        Arc::clone(&projects), // ProjectService::clone is the git clone
    );
    let project = projects
        .add(AddProjectInput {
            path: folder.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let session = sessions
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    {
        let mut conn = db.conn();
        let tx = conn.transaction().unwrap();
        tx.execute(
            r#"INSERT INTO settings(key, value_json) VALUES ('usage', '{"session_search":true}')
               ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json"#,
            [],
        )
        .unwrap();
        let turn_end = serde_json::to_string(&AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: Some(10),
            output_tokens: Some(5),
            cost_usd: None,
        })
        .unwrap();
        for seq in 1..=50_000i64 {
            // every 25th row ends a turn, as in a real session; the last delete transaction takes those
            let event = if seq % 25 == 0 {
                turn_end.clone()
            } else {
                format!(r#"{{"type":"notice","text":"row {seq} of a long session"}}"#)
            };
            tx.execute(
                "INSERT INTO transcript(session_id, seq, at, event_json) VALUES (?1, ?2, '2026-11-27T00:00:00Z', ?3)",
                rusqlite::params![session.id, seq, event],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let search_rows = "SELECT COUNT(*) FROM session_search_rows WHERE session_id = ?1";
    assert_eq!(count(&db, search_rows, &session.id), 48_000, "search is on");

    let worst = longest_wait(&db, || {
        sessions.delete(&session.id, false).unwrap();
    });

    assert!(
        worst <= Duration::from_millis(100),
        "another thread waited {worst:?} for the connection"
    );
    let rows = "SELECT COUNT(*) FROM transcript WHERE session_id = ?1";
    assert_eq!(count(&db, rows, &session.id), 0);
    assert_eq!(count(&db, search_rows, &session.id), 0);
    let indexed = "SELECT COUNT(*) FROM session_search_index WHERE session_id = ?1";
    assert_eq!(count(&db, indexed, &session.id), 0);
}
