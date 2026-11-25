use std::sync::Arc;

use ac_core::agents::event::{AgentEvent, PermissionDecision};
use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::hosts::HostService;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, Session};
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use serde_json::json;

/// A folder project (no git, no worktree) with one session on a service that runs nothing.
fn session() -> (ac_core::testing::TestDir, Arc<SessionService>, Session) {
    let dir = ac_core::testing::temp_dir();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let service = SessionService::new(
        db,
        sink,
        Arc::new(NoopRuntime),
        settings,
        Arc::clone(&projects),
    );
    let project = projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let created = service
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("peek".into()),
            ..Default::default()
        })
        .unwrap();
    (dir, service, created)
}

// S-SV-3
#[test]
fn peek_reads_the_tail_and_leaves_the_read_marks_alone() {
    let (_dir, service, s) = session();
    service
        .append_event(
            &s.id,
            AgentEvent::AssistantText {
                id: "m1:0".into(),
                text: "Pushing the branch.".into(),
            },
        )
        .unwrap();
    service
        .append_event(
            &s.id,
            AgentEvent::PermissionRequested {
                request_id: "req-1".into(),
                tool: "Bash".into(),
                input: json!({"command": "git push"}),
                reason: None,
                choices: None,
                deadline: "2026-11-17T10:10:00Z".into(),
            },
        )
        .unwrap();
    assert!(
        service.get(&s.id).unwrap().unread,
        "events nobody has seen make the session unread"
    );

    let peek = service.peek(&s.id).unwrap();
    assert_eq!(peek.session_id, s.id);
    assert_eq!(peek.last_agent_text.as_deref(), Some("Pushing the branch."));
    let pending = peek.pending_permission.unwrap();
    assert_eq!(
        (
            pending.request_id.as_str(),
            pending.tool.as_str(),
            pending.input_summary.as_str()
        ),
        ("req-1", "Bash", "git push")
    );
    assert!(
        service.get(&s.id).unwrap().unread,
        "peeking is not reading: the session stays unread"
    );

    // once the request is answered it is no longer pending
    service
        .append_event(
            &s.id,
            AgentEvent::PermissionResolved {
                request_id: "req-1".into(),
                decision: PermissionDecision::Allow,
                auto: false,
                app_closed: false,
            },
        )
        .unwrap();
    assert!(service.peek(&s.id).unwrap().pending_permission.is_none());
}

#[test]
fn peek_looks_at_the_newest_200_rows_only_and_an_unknown_session_is_an_error() {
    let (_dir, service, s) = session();
    service
        .append_event(
            &s.id,
            AgentEvent::PermissionRequested {
                request_id: "ancient".into(),
                tool: "Bash".into(),
                input: json!({"command": "ls"}),
                reason: None,
                choices: None,
                deadline: "2026-11-17T10:10:00Z".into(),
            },
        )
        .unwrap();
    for n in 0..200 {
        service
            .append_event(
                &s.id,
                AgentEvent::Notice {
                    text: format!("note {n}"),
                },
            )
            .unwrap();
    }
    // 201 rows in all: the request fell out of the window
    assert!(service.peek(&s.id).unwrap().pending_permission.is_none());
    assert!(service.peek("nope").is_err());
}

// S-TEAM-4
#[test]
fn pending_permission_risk_uses_session_cwd() {
    let (dir, service, s) = session();
    for (tool, input, risky) in [
        ("Bash", json!({"command":"git push"}), true),
        (
            "Write",
            json!({"file_path":dir.path().join("inside.txt")}),
            false,
        ),
        (
            "Write",
            json!({"file_path":dir.path().parent().unwrap().join("outside.txt")}),
            true,
        ),
        ("Write", json!({"file_path":"inside.txt"}), false),
    ] {
        service
            .append_event(
                &s.id,
                AgentEvent::PermissionRequested {
                    request_id: "r".into(),
                    tool: tool.into(),
                    input,
                    reason: None,
                    choices: None,
                    deadline: "2026-11-17T10:10:00Z".into(),
                },
            )
            .unwrap();
        let pending = service.peek(&s.id).unwrap().pending_permission.unwrap();
        assert_eq!(serde_json::to_value(pending).unwrap()["risky"], risky);
    }
}
