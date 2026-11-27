#![cfg(feature = "testing")]
//! S-RS-9: long database work lets other work run between its steps.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::hosts::HostService;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput};
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;

fn count(db: &Db, sql: &str, id: &str) -> i64 {
    db.conn().query_row(sql, [id], |r| r.get(0)).unwrap()
}

// S-RS-9
#[test]
fn deleting_a_long_session_lets_other_work_run() {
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
        for seq in 1..=50_000i64 {
            tx.execute(
                "INSERT INTO transcript(session_id, seq, at, event_json) VALUES (?1, ?2, '2026-11-27T00:00:00Z', ?3)",
                rusqlite::params![
                    session.id,
                    seq,
                    format!(r#"{{"type":"notice","text":"row {seq} of a long session"}}"#)
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let search_rows = "SELECT COUNT(*) FROM session_search_rows WHERE session_id = ?1";
    assert_eq!(count(&db, search_rows, &session.id), 50_000, "search is on");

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
    sessions.delete(&session.id, false).unwrap();
    done.store(true, Ordering::SeqCst);
    let worst = prober.join().unwrap();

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
