use std::sync::Arc;

use ac_core::{
    agents::event::AgentEvent, error::ErrorCode, events::NullSink, sessions::runtime::NoopRuntime,
    Core,
};
use rusqlite::params;

const FUTURE: &str = r#"{ "type": "future_event", "note": "mới" }"#;

fn session(dir: &ac_core::testing::TestDir) -> Core {
    let core =
        Core::open_with_runtime(dir.path(), Arc::new(NullSink), Arc::new(NoopRuntime)).unwrap();
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/p','folder','blue','now');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
         VALUES ('s','p','local','s','s','claude','chat','sleeping','now','now');",
    ).unwrap();
    core
}

fn insert(core: &Core, seq: i64, raw: &str) {
    core.db
        .conn()
        .execute(
            "INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',?1,'now',?2)",
            params![seq, raw],
        )
        .unwrap();
}

// S-CH-15
#[test]
fn unknown_row_never_blocks_open() {
    let dir = ac_core::testing::temp_dir();
    let core = session(&dir);
    insert(&core, 1, FUTURE);
    insert(&core, 2, r#"{"type":"notice","text":"ready"}"#);
    let result = core.sessions.open("s", 0);
    assert!(
        result.is_ok(),
        "unknown row blocked session open: {result:?}"
    );
    let items = result.unwrap().items;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].event, AgentEvent::Unknown { raw: FUTURE.into() });
    assert_eq!(
        items[1].event,
        AgentEvent::Notice {
            text: "ready".into()
        }
    );
}

// S-CH-15
#[test]
fn transcript_page_tolerates_unknown_row() {
    let dir = ac_core::testing::temp_dir();
    let core = session(&dir);
    insert(&core, 1, FUTURE);
    insert(&core, 2, r#"{"type":"notice","text":"ready"}"#);
    let latest = core.sessions.transcript_page("s", None, 1).unwrap();
    let result = core
        .sessions
        .transcript_page("s", Some(latest.items[0].seq), 1);
    assert!(
        result.is_ok(),
        "unknown row blocked the older page: {result:?}"
    );
    let page = result.unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].seq, 1);
    assert_eq!(
        page.items[0].event,
        AgentEvent::Unknown { raw: FUTURE.into() }
    );
}

// S-CH-15
#[test]
fn unknown_is_never_written() {
    let dir = ac_core::testing::temp_dir();
    let core = session(&dir);
    let result = core
        .sessions
        .append_event("s", AgentEvent::Unknown { raw: FUTURE.into() });
    assert!(
        matches!(&result, Err(error) if error.code() == ErrorCode::UnknownTranscriptReadOnly),
        "appended a read-only event or returned the wrong error: {result:?}"
    );
    let count: i64 = core
        .db
        .conn()
        .query_row("SELECT COUNT(*) FROM transcript", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

// S-CH-15
#[test]
fn damaged_row_is_kept_unchanged() {
    let dir = ac_core::testing::temp_dir();
    let core = session(&dir);
    let damaged = format!("  {{\"text\": \"{}ệ\r\n", "x".repeat(2048));
    insert(&core, 1, &damaged);
    let invalid_utf8 = b"{\"type\":\"notice\",\"text\":\"\xff\"}";
    core.db.conn().execute(
        "INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',2,'now',CAST(?1 AS TEXT))",
        [invalid_utf8.as_slice()],
    ).unwrap();
    core.db
        .conn()
        .execute("UPDATE sessions SET last_seq=2 WHERE id='s'", [])
        .unwrap();

    let opened = core.sessions.open("s", 0);
    let newest = core.sessions.transcript_page("s", None, 1);
    let older = core.sessions.transcript_page("s", Some(2), 1);
    assert!(
        opened.is_ok() && newest.is_ok() && older.is_ok(),
        "damaged JSON must allow open and both page reads"
    );
    let damaged_preview = AgentEvent::Unknown {
        raw: damaged[..2048].into(),
    };
    let utf8_preview = AgentEvent::Unknown {
        raw: String::from_utf8_lossy(invalid_utf8).into_owned(),
    };
    let opened = opened.unwrap().items;
    assert_eq!(opened[0].event, damaged_preview);
    assert_eq!(opened[1].event, utf8_preview);
    assert_eq!(older.unwrap().items[0].event, damaged_preview);
    assert_eq!(newest.unwrap().items[0].event, utf8_preview);
    assert_eq!(core.sessions.transcript_tail("s", 2).unwrap(), opened);
    assert_eq!(core.sessions.peek("s").unwrap().last_notice, None);

    let mut config = core.projects.get("p").unwrap().config;
    config.ticket_pattern = Some("AC-[0-9]+".into());
    core.db
        .conn()
        .execute(
            "UPDATE projects SET config_json=?1 WHERE id='p'",
            [serde_json::to_string(&config).unwrap()],
        )
        .unwrap();
    core.sessions
        .append_event(
            "s",
            AgentEvent::UserMessage {
                text: "AC-42 Tiếp tục".into(),
                attachments: vec![],
                steered: false,
            },
        )
        .unwrap();
    assert_eq!(
        core.sessions.get("s").unwrap().ticket.as_deref(),
        Some("AC-42")
    );

    for (seq, expected) in [(1, damaged.as_bytes()), (2, invalid_utf8.as_slice())] {
        let stored: Vec<u8> = core
            .db
            .conn()
            .query_row(
                "SELECT CAST(event_json AS BLOB) FROM transcript WHERE session_id='s' AND seq=?1",
                [seq],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, expected);
    }
}
