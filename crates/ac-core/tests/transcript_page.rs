use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ac_core::{
    agents::event::AgentEvent,
    events::NullSink,
    model::{Session, SessionState},
    sessions::runtime::{NoopRuntime, SessionRuntime},
    sessions::state::StateInput,
    testing::{temp_dir, TestDir},
    Core,
};
use rusqlite::ffi;

fn session(dir: &TestDir) -> Core {
    session_with_runtime(dir, Arc::new(NoopRuntime))
}

fn session_with_runtime(dir: &TestDir, runtime: Arc<dyn SessionRuntime>) -> Core {
    let core = Core::open_with_runtime(dir.path(), Arc::new(NullSink), runtime).unwrap();
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/p','folder','blue','now');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
         VALUES ('s','p','local','s','s','claude','chat','sleeping','now','now');",
    ).unwrap();
    core
}

// S-CH-17
#[test]
fn open_reads_one_page() {
    unsafe extern "C" fn deny_json_extract(
        _: *mut c_void,
        action: c_int,
        _: *const c_char,
        function: *const c_char,
        _: *const c_char,
        _: *const c_char,
    ) -> c_int {
        // SQLite passes the function name as a NUL-terminated second argument.
        if action == ffi::SQLITE_FUNCTION
            && !function.is_null()
            && unsafe { CStr::from_ptr(function) } == c"json_extract"
        {
            return ffi::SQLITE_DENY;
        }
        ffi::SQLITE_OK
    }

    let dir = temp_dir();
    let core = session(&dir);
    core.db
        .conn()
        .execute_batch(
            r#"BEGIN;
               WITH RECURSIVE rows(seq) AS (VALUES(1) UNION ALL SELECT seq + 1 FROM rows WHERE seq < 20000)
               INSERT INTO transcript(session_id,seq,at,event_json)
               SELECT 's',seq,'now','{"type":"notice","text":"ready"}' FROM rows;
               UPDATE sessions SET last_seq=20000, state='needs_permission' WHERE id='s';
               COMMIT;"#,
        )
        .unwrap();

    // The callback has no context pointer and only applies to this test's connection.
    assert_eq!(
        unsafe {
            ffi::sqlite3_set_authorizer(
                core.db.conn().handle(),
                Some(deny_json_extract),
                ptr::null_mut(),
            )
        },
        ffi::SQLITE_OK
    );
    let opened = core.sessions.open("s", 0);
    assert_eq!(
        unsafe { ffi::sqlite3_set_authorizer(core.db.conn().handle(), None, ptr::null_mut()) },
        ffi::SQLITE_OK
    );
    assert!(
        opened.is_ok(),
        "opening a session without runtime pending requests must skip the scan: {opened:?}"
    );
    let page = opened.unwrap();
    assert_eq!(page.items.len(), 200, "open must return one default page");
    assert!(page.has_more);
    assert!(page.items.iter().map(|item| item.seq).eq(19_801..=20_000));
    let wider = core.sessions.open("s", 1_200).unwrap();
    assert_eq!(wider.items.len(), 1_200);
    assert!(wider.has_more);
}

// S-CH-17
#[test]
fn open_page_includes_older_pending_request() {
    struct TestRuntime(AtomicBool);
    impl SessionRuntime for TestRuntime {
        fn has_pending(&self, id: &str) -> bool {
            id == "s" && self.0.load(Ordering::Relaxed)
        }

        fn start(&self, _: &Session) -> ac_core::Result<()> {
            Ok(())
        }

        fn stop(&self, _: &str) -> ac_core::Result<()> {
            Ok(())
        }

        fn is_running(&self, _: &str) -> bool {
            false
        }
    }

    let dir = temp_dir();
    let runtime = Arc::new(TestRuntime(AtomicBool::new(true)));
    let core = session_with_runtime(&dir, runtime.clone());
    let rows = [
        r#"{"type":"permission_requested","request_id":"closed","tool":"Read","input":null,"deadline":"later"}"#,
        r#"{"type":"question_asked","request_id":"closed","questions":[],"deadline":"later"}"#,
        r#"{"type":"permission_requested","request_id":"shared","tool":"Read","input":null,"deadline":"later"}"#,
        r#"{"type":"question_asked","request_id":"shared","questions":[],"deadline":"later"}"#,
        r#"{"type":"permission_resolved","request_id":"closed","decision":{"type":"allow"},"auto":false}"#,
        r#"{"type":"question_resolved","request_id":"closed","answers":null,"auto":true}"#,
        r#"{"type":"permission_resolved","request_id":"shared""#,
        r#"{"type":"notice","text":"newest"}"#,
    ];
    {
        let mut conn = core.db.conn();
        let tx = conn.transaction().unwrap();
        for (index, raw) in rows.iter().enumerate() {
            tx.execute(
                "INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',?1,'now',?2)",
                rusqlite::params![index + 1, raw],
            )
            .unwrap();
        }
        tx.execute(
            "UPDATE sessions SET last_seq=8, state='needs_permission' WHERE id='s'",
            [],
        )
        .unwrap();
        tx.commit().unwrap();
    }

    let page = core.sessions.open("s", 1).unwrap();
    assert_eq!(
        page.items.first().map(|item| item.seq),
        Some(3),
        "open must extend to the oldest unresolved request"
    );
    assert!(page.items.iter().map(|item| item.seq).eq(3..=8));
    assert!(page.has_more);
    assert!(matches!(page.items[4].event, AgentEvent::Unknown { .. }));

    core.sessions
        .append_event(
            "s",
            AgentEvent::decode(r#"{"type":"permission_resolved","request_id":"shared","decision":{"type":"allow"},"auto":false}"#),
        )
        .unwrap();
    // The synthetic transcript has another ask outstanding, as the chat runtime tracks in memory.
    core.sessions
        .set_state_input("s", StateInput::InteractiveWait)
        .unwrap();
    let page = core.sessions.open("s", 1).unwrap();
    assert!(page.items.iter().map(|item| item.seq).eq(4..=9));

    core.sessions
        .append_event(
            "s",
            AgentEvent::decode(
                r#"{"type":"question_resolved","request_id":"shared","answers":null,"auto":true}"#,
            ),
        )
        .unwrap();
    assert_eq!(core.sessions.get("s").unwrap().state, SessionState::Working);
    runtime.0.store(false, Ordering::Relaxed);
    let page = core.sessions.open("s", 1).unwrap();
    assert!(page.items.iter().map(|item| item.seq).eq([10]));
    assert!(page.has_more);
}

// S-CH-17
#[test]
fn open_still_marks_read() {
    let dir = temp_dir();
    let core = session(&dir);
    let notice = || AgentEvent::Notice { text: "new".into() };
    core.sessions.append_event("s", notice()).unwrap();
    assert!(core.sessions.get("s").unwrap().unread);

    core.sessions.open("s", 1).unwrap();
    let session = core.sessions.get("s").unwrap();
    assert!(!session.unread, "open must mark the session read");
    assert_eq!(session.last_seen_seq, Some(1));
    core.sessions.append_event("s", notice()).unwrap();
    let session = core.sessions.get("s").unwrap();
    assert!(!session.unread, "open must focus the session");
    assert_eq!(session.last_seen_seq, Some(2));
}
