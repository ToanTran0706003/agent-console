use std::{
    thread,
    time::{Duration, Instant},
};

use ac_core::{
    events::{CoreEvent, RecordingSink},
    model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode, SessionState},
    sessions::runtime::SessionRuntime,
    testing::TestRepo,
    Core,
};

#[test]
fn m33_project_commit_failure_keeps_running() {
    let repo = TestRepo::new();
    let data = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);

    let fixture = data.path().join("claude-init-only.jsonl");
    let recording = include_str!("../../../fixtures/protocol/claude-commands.jsonl");
    let find = |direction, kind| {
        recording
            .lines()
            .find(|line| {
                let object: serde_json::Value = serde_json::from_str(line).unwrap();
                object["_dir"] == direction && object["msg"]["type"] == kind
            })
            .unwrap()
    };
    std::fs::write(
        &fixture,
        [
            find("host->cli", "control_request"),
            find("cli->host", "control_response"),
            find("host->cli", "user"),
        ]
        .join("\n"),
    )
    .unwrap();
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![(
            "AC_FAKE_FIXTURE".into(),
            fixture.to_string_lossy().into_owned(),
        )],
    );
    let sessions: Vec<_> = (0..2)
        .map(|_| {
            core.sessions
                .create(CreateSessionInput {
                    project_id: project.id.clone(),
                    agent: AgentKind::Claude,
                    mode: SessionMode::Chat,
                    ..Default::default()
                })
                .unwrap()
        })
        .collect();
    let deadline = Instant::now() + Duration::from_secs(10);
    while sessions
        .iter()
        .any(|s| core.chat.commands(&s.id).is_empty())
    {
        assert!(
            Instant::now() < deadline,
            "fake agents did not finish initializing"
        );
        thread::sleep(Duration::from_millis(10));
    }

    let counts =
        || {
            core.db.conn().query_row(
        "SELECT (SELECT COUNT(*) FROM sessions), (SELECT COUNT(*) FROM queued_messages),
                (SELECT COUNT(*) FROM transcript)", [],
        |row| Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?, row.get::<_, u32>(2)?)),
    ).unwrap()
        };
    {
        let conn = core.db.conn();
        conn.execute("DELETE FROM transcript", []).unwrap();
        for seq in 1..=4 {
            conn.execute("INSERT INTO transcript (session_id, seq, at, event_json) VALUES (?1, ?2, 'now', '{}')", rusqlite::params![sessions[0].id, seq]).unwrap();
        }
        for position in 0..3 {
            conn.execute("INSERT INTO queued_messages (id, session_id, position, text) VALUES (?1, ?2, ?3, 'queued')", rusqlite::params![format!("q{position}"), sessions[0].id, position]).unwrap();
        }
        // A deferred constraint fails the commit after the cascaded deletes have run.
        conn.execute_batch("CREATE TABLE removal_parent (id TEXT PRIMARY KEY);
            CREATE TABLE removal_violation (id TEXT REFERENCES removal_parent(id) DEFERRABLE INITIALLY DEFERRED);
            CREATE TRIGGER fail_remove AFTER DELETE ON projects BEGIN
                INSERT INTO removal_violation VALUES ('missing');
            END;").unwrap();
    }
    assert_eq!(counts(), (2, 3, 4));
    assert!(sessions.iter().all(|s| core.chat.is_running(&s.id)));

    let preview = core.project_remove_preview(&project.id).unwrap();
    assert_eq!(preview.session_ids.len(), 2);
    assert_eq!((preview.queued_messages, preview.transcript_items), (3, 4));
    let result = core.remove_project(&project.id, &preview.token);
    let remaining = counts();
    let both_alive = sessions.iter().all(|s| core.chat.is_running(&s.id));
    let events = sink.events();
    let slept_sessions = sessions
        .iter()
        .filter(|affected| {
            events.iter().any(|event| {
                matches!(event, CoreEvent::SessionChanged(session)
                    if session.id == affected.id && session.state == SessionState::Sleeping)
            })
        })
        .count();
    core.shutdown();

    assert!(matches!(result, Err(ac_core::CoreError::Db(_))));
    assert_eq!(
        slept_sessions, 0,
        "project removal stopped agents before the DB commit"
    );
    assert!(both_alive);
    assert_eq!(remaining, (2, 3, 4));
}

fn project_with_terminal(
    repo: &TestRepo,
    data: &ac_core::testing::TestDir,
) -> (Core, ac_core::model::Session) {
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Blank,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    (core, session)
}

#[test]
fn stale_preview_and_owned_remote_preflight_preserve_running_terminal() {
    let repo = TestRepo::new();
    let data = ac_core::testing::temp_dir();
    let (core, session) = project_with_terminal(&repo, &data);
    assert!(core.pty.is_alive(&session.id));
    let preview = core.project_remove_preview(&session.project_id).unwrap();
    core.db.conn().execute(
        "INSERT INTO queued_messages (id, session_id, position, text) VALUES ('new', ?1, 0, 'unreviewed')",
        [&session.id],
    ).unwrap();
    let stale = core
        .remove_project(&session.project_id, &preview.token)
        .unwrap_err();
    assert_eq!(
        stale.code(),
        ac_core::error::ErrorCode::SessionChangedDuringDeletion
    );
    assert!(core.pty.is_alive(&session.id));

    core.db
        .conn()
        .execute("UPDATE worktrees SET remote_repo_path='/remote'", [])
        .unwrap();
    let preview = core.project_remove_preview(&session.project_id).unwrap();
    assert_eq!(preview.queued_messages, 1);
    let remote = core
        .remove_project(&session.project_id, &preview.token)
        .unwrap_err();
    assert_eq!(
        remote.to_string(),
        "Delete owned remote sessions before removing the project"
    );
    assert!(core.pty.is_alive(&session.id));
    assert!(core.sessions.get(&session.id).is_ok());
    assert!(core.projects.get(&session.project_id).is_ok());
    assert_eq!(journal_count(&core), 0);
    core.shutdown();
}

fn journal_count(core: &Core) -> u32 {
    core.db
        .conn()
        .query_row("SELECT COUNT(*) FROM project_removal_journal", [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn removal_reports_pending_exit_and_replays_the_original_instance_after_reopen() {
    let repo = TestRepo::new();
    let data = ac_core::testing::temp_dir();
    let (core, session) = project_with_terminal(&repo, &data);
    let terminal = core
        .pty
        .list()
        .into_iter()
        .find(|pty| pty.id == session.id)
        .unwrap();
    let db = core.db.clone();
    core.pty.probe_forget(
        &session.id,
        Box::new(move || {
            let remains: bool = db
                .conn()
                .query_row("SELECT EXISTS(SELECT 1 FROM projects)", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert!(!remains, "cleanup must follow the commit");
            Err(ac_core::CoreError::Process(
                "injected PTY cleanup failure".into(),
            ))
        }),
    );
    let preview = core.project_remove_preview(&session.project_id).unwrap();
    let removed = core
        .remove_project(&session.project_id, &preview.token)
        .unwrap();
    assert!(removed.cleanup_pending);
    assert!(core.pty.is_alive(&session.id));
    assert!(core.sessions.get(&session.id).is_err());
    assert!(core.projects.get(&session.project_id).is_err());
    assert!(std::path::Path::new(&session.cwd).is_dir());
    assert!(repo.path.is_dir());
    assert_eq!(journal_count(&core), 1);

    let json: String = core
        .db
        .conn()
        .query_row(
            "SELECT runtime_json FROM project_removal_journal WHERE session_id = ?1",
            [&session.id],
            |row| row.get(0),
        )
        .unwrap();
    let runtime: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        runtime["terminals"][&session.id]["started_at"],
        terminal.started_at
    );
    assert_eq!(
        runtime["terminals"][&session.id]["pid"],
        serde_json::json!(terminal.pid)
    );
    assert!(matches!(
        core.remove_project(&session.project_id, &preview.token),
        Err(ac_core::CoreError::NotFound(_))
    ));
    assert_eq!(journal_count(&core), 1);
    core.shutdown();
    drop(core);

    let reopened = Core::open(data.path(), RecordingSink::new()).unwrap();
    assert_eq!(journal_count(&reopened), 0);
    assert!(reopened.projects.get(&session.project_id).is_err());
    assert!(std::path::Path::new(&session.cwd).is_dir());
}
