// M15-T02: the agent switch tables (ARCHITECTURE §17.2), `Session.switch` and the two new transcript events.
use std::sync::Arc;

use ac_core::{
    agent_switch::model::{LimitHit, ScheduledState, SwitchState},
    agents::event::AgentEvent,
    db::Db,
    events::RecordingSink,
    model::*,
    sessions::runtime::NoopRuntime,
    testing::{temp_dir, TestDir, TestRepo},
    Core,
};
use rusqlite::{types::Value, Connection, Error, ErrorCode};

// Migration versions count list entries, not filenames (0016 and 0018 do not exist).
const THROUGH_0025: usize = 23;

fn rows(conn: &Connection, table: &str, width: Option<usize>) -> Vec<Vec<Value>> {
    let mut statement = conn
        .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
        .unwrap();
    let width = width.unwrap_or(statement.column_count());
    statement
        .query_map([], |row| (0..width).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

fn assert_constraint(error: Error) {
    assert!(
        matches!(
            error,
            Error::SqliteFailure(ref failure, _) if failure.code == ErrorCode::ConstraintViolation
        ),
        "expected a constraint violation, got {error:?}"
    );
}

/// Two chat sessions; `s` has a transcript and a queued message.
fn seed(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO hosts(id, kind, name, target, work_root, enabled)
         VALUES ('ssh:box', 'ssh', 'Box', 'box', '/srv/work', 0);
         INSERT INTO projects(id, name, root_path, kind, color, created_at)
         VALUES ('p', 'Project', 'C:/p', 'folder', 'red', 'before');
         INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state,
                              note, agent_ref, created_at, updated_at)
         VALUES ('s', 'p', 'ssh:box', 'Chat', 'triton', 'claude', 'chat', 'sleeping',
                 'keep', 'conversation-1', 'before', 'later'),
                ('t', 'p', 'ssh:box', 'Other', 'triton', 'codex', 'chat', 'sleeping',
                 '', 'thread-1', 'before', 'later');
         INSERT INTO transcript(session_id, seq, at, event_json)
         VALUES ('s', 1, 'before', '{\"type\":\"user_message\",\"text\":\"hi\"}'),
                ('s', 2, 'before', '{\"type\":\"turn_completed\"}');
         INSERT INTO queued_messages(id, session_id, position, text) VALUES ('q', 's', 0, 'next');",
    )
    .unwrap();
}

struct Fixture {
    core: Core,
    session: Session,
    _repo: TestRepo,
    _dir: TestDir,
}

/// A real chat session made through the core (fields drop in order: the core before its folder).
fn fixture() -> Fixture {
    let dir = temp_dir();
    let core =
        Core::open_with_runtime(dir.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    Fixture {
        core,
        session,
        _repo: repo,
        _dir: dir,
    }
}

// S-SW-1
#[test]
fn migration_m15_keeps_rows() {
    let dir = temp_dir();
    let path = dir.path().join("migration.db");
    let (sessions, transcript, queued) = {
        let db = Db::open_at_version(&path, THROUGH_0025);
        let conn = db.conn();
        seed(&conn);
        (
            rows(&conn, "sessions", None),
            rows(&conn, "transcript", None),
            rows(&conn, "queued_messages", None),
        )
    };
    let db = Db::open(&path).unwrap();
    let conn = db.conn();
    assert_eq!(rows(&conn, "sessions", Some(sessions[0].len())), sessions);
    assert_eq!(rows(&conn, "transcript", None), transcript);
    assert_eq!(rows(&conn, "queued_messages", None), queued);
    let added: (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT limit_json, switch_back FROM sessions WHERE id = 's'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(added, (None, None));
    for table in ["session_conversations", "handoffs", "scheduled_sends"] {
        assert_eq!(count(&conn, table), 0, "{table}");
    }
}

// S-SW-1
#[test]
fn conversation_row_per_agent_and_account() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    seed(&conn);
    let park = |agent: &str, account: &str| {
        conn.execute(
            "INSERT INTO session_conversations(session_id, agent, account_key, agent_ref, left_seq, left_at)
             VALUES ('s', ?1, ?2, 'ref', 2, 'now')",
            [agent, account],
        )
    };
    park("codex", "").unwrap();
    park("codex", "account-2").unwrap();
    park("claude", "").unwrap();
    assert_constraint(park("codex", "").unwrap_err());
    assert_constraint(park("blank", "").unwrap_err());
    assert_eq!(count(&conn, "session_conversations"), 3);
    conn.execute("DELETE FROM sessions WHERE id = 's'", [])
        .unwrap();
    assert_eq!(count(&conn, "session_conversations"), 0);
}

// S-SW-1
#[test]
fn scheduled_send_one_pending_per_session() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    seed(&conn);
    let schedule = |id: &str, session: &str, state: &str| {
        conn.execute(
            "INSERT INTO scheduled_sends(id, session_id, agent, account_key, text, due_at, state, created_at)
             VALUES (?1, ?2, 'claude', '', 'go on', 'later', ?3, 'now')",
            [id, session, state],
        )
    };
    schedule("a", "s", "pending").unwrap();
    assert_constraint(schedule("b", "s", "pending").unwrap_err());
    schedule("c", "s", "cancelled").unwrap();
    schedule("d", "s", "delivered").unwrap();
    schedule("e", "t", "pending").unwrap();
    conn.execute(
        "UPDATE scheduled_sends SET state = 'handed_off' WHERE id = 'a'",
        [],
    )
    .unwrap();
    schedule("f", "s", "pending").unwrap();
}

// S-SW-1
#[test]
fn handoff_and_scheduled_state_checked() {
    let db = Db::open_in_memory().unwrap();
    let conn = db.conn();
    seed(&conn);
    let handoff = |id: &str, state: &str| {
        conn.execute(
            "INSERT INTO handoffs(id, session_id, from_agent, to_agent, resumed, text, est_tokens, state, created_at)
             VALUES (?1, 's', 'claude', 'codex', 0, 'brief', 12, ?2, 'now')",
            [id, state],
        )
    };
    for state in ["pending", "handed_off", "delivered", "uncertain"] {
        handoff(state, state).unwrap();
    }
    assert_constraint(handoff("cancelled", "cancelled").unwrap_err());
    assert_constraint(handoff("sent", "sent").unwrap_err());
    let schedule = |state: &str| {
        conn.execute(
            "INSERT INTO scheduled_sends(id, session_id, agent, account_key, text, due_at, state, created_at)
             VALUES ('x', 's', 'claude', '', 'go on', 'later', ?1, 'now')",
            [state],
        )
    };
    assert_constraint(schedule("sent").unwrap_err());
    schedule("cancelled").unwrap();
    assert_constraint(
        conn.execute(
            "UPDATE sessions SET switch_back = 'blank' WHERE id = 's'",
            [],
        )
        .unwrap_err(),
    );
    conn.execute(
        "UPDATE sessions SET switch_back = 'codex' WHERE id = 's'",
        [],
    )
    .unwrap();
}

// S-SW-1
#[test]
fn session_switch_state_defaults() {
    let fx = fixture();
    assert_eq!(fx.session.switch, SwitchState::default());
    let stored = fx.core.sessions.get(&fx.session.id).unwrap();
    assert_eq!(stored.switch, SwitchState::default());
    // A session serialized before M15 has no `switch`.
    let mut old = serde_json::to_value(&stored).unwrap();
    old.as_object_mut().unwrap().remove("switch").unwrap();
    let old: Session = serde_json::from_value(old).unwrap();
    assert_eq!(old.switch, SwitchState::default());
}

// S-SW-1
#[test]
fn session_switch_state_read_from_rows() {
    let fx = fixture();
    let id = fx.session.id.as_str();
    let text = "é".repeat(150) + &"x".repeat(100);
    {
        let conn = fx.core.db.conn();
        conn.execute(
            "UPDATE sessions SET switch_back = 'codex', limit_json = ?2 WHERE id = ?1",
            [
                id,
                r#"{"agent":"claude","window":"five_hour","model":null,"resets_at":"2026-11-20T07:30:00Z","observed_at":"2026-11-20T04:46:41Z"}"#,
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO session_conversations(session_id, agent, account_key, agent_ref, left_seq, left_at)
             VALUES (?1, 'codex', '', 'thread-1', 4, 'now')",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scheduled_sends(id, session_id, agent, account_key, text, due_at, state, created_at)
             VALUES ('old', ?1, 'claude', '', 'old', '2026-11-19T07:30:00Z', 'cancelled', 'now'),
                    ('later', ?1, 'claude', '', ?2, '2026-11-20T07:30:00Z', 'pending', 'now')",
            [id, text.as_str()],
        )
        .unwrap();
    }
    let switch = fx.core.sessions.get(id).unwrap().switch;
    assert!(switch.switched);
    assert_eq!(
        switch.limit,
        Some(LimitHit {
            agent: AgentKind::Claude,
            window: Some("five_hour".into()),
            model: None,
            resets_at: Some("2026-11-20T07:30:00Z".into()),
            observed_at: "2026-11-20T04:46:41Z".into(),
        })
    );
    assert_eq!(switch.switch_back, Some(AgentKind::Codex));
    assert_eq!(switch.near_limit, None);
    let scheduled = switch.scheduled.clone().unwrap();
    assert_eq!(
        (
            scheduled.id.as_str(),
            scheduled.session_id.as_str(),
            scheduled.agent,
            scheduled.state,
            scheduled.due_at.as_str(),
        ),
        (
            "later",
            id,
            AgentKind::Claude,
            ScheduledState::Pending,
            "2026-11-20T07:30:00Z"
        )
    );
    assert_eq!(scheduled.preview.chars().count(), 200);
    assert!(text.starts_with(&scheduled.preview));
    let listed = fx.core.sessions.list().unwrap();
    assert_eq!(
        listed.iter().find(|s| s.id == id).map(|s| &s.switch),
        Some(&switch)
    );
}

// S-SW-1
#[test]
fn agent_switched_and_limit_reached_roundtrip() {
    let cases = [
        (
            AgentEvent::LimitReached {
                window: Some("five_hour".into()),
                model: None,
                resets_at: Some("2026-11-20T07:30:00Z".into()),
                message: None,
            },
            serde_json::json!({"type": "limit_reached", "window": "five_hour", "model": null,
                               "resets_at": "2026-11-20T07:30:00Z"}),
        ),
        (
            AgentEvent::AgentSwitched {
                from: AgentKind::Claude,
                to: AgentKind::Codex,
                account_changed: false,
                handoff_id: Some("h1".into()),
                est_tokens: Some(812),
            },
            serde_json::json!({"type": "agent_switched", "from": "claude", "to": "codex",
                               "account_changed": false, "handoff_id": "h1", "est_tokens": 812}),
        ),
    ];
    for (event, json) in cases {
        assert_eq!(serde_json::to_value(&event).unwrap(), json);
        assert_eq!(serde_json::from_value::<AgentEvent>(json).unwrap(), event);
    }
}
