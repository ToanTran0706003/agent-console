//! M21-T01a (S-RS-2): the window gets heads of a row's large values; the stored row stays as S-HD-4 keeps it.

use std::sync::Arc;

use ac_core::agents::cap::IPC_VALUE_HEAD;
use ac_core::agents::event::AgentEvent;
use ac_core::db::Db;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::hosts::HostService;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, Session};
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use ac_core::testing::TestRepo;
use serde_json::{json, Value};

const CONTENT: usize = 60 * 1024;

/// The service is dropped before the repository's temp folder (field order).
struct Rig {
    svc: Arc<SessionService>,
    sink: Arc<RecordingSink>,
    session: Session,
    _repo: TestRepo,
}

/// No agent starts: the runtime is `NoopRuntime`, the rows are appended as an agent's reader would.
fn rig() -> Rig {
    let repo = TestRepo::new();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let svc = SessionService::new(
        db,
        sink.clone(),
        Arc::new(NoopRuntime),
        settings,
        Arc::clone(&projects),
    );
    let project = projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = svc
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    Rig {
        svc,
        sink,
        session,
        _repo: repo,
    }
}

/// A Write of 60 KiB: under the stored cap (64 KiB), over the window's head (8 KiB).
fn write_row(t: &Rig) -> i64 {
    t.svc
        .append_event(
            &t.session.id,
            AgentEvent::ToolStarted {
                id: "tool-1".into(),
                name: "Write".into(),
                input: json!({"file_path": "big.txt", "content": "w".repeat(CONTENT)}),
            },
        )
        .unwrap()
        .seq
}

fn content(event: &AgentEvent) -> Option<String> {
    match event {
        AgentEvent::ToolStarted { input, .. } => input["content"].as_str().map(str::to_owned),
        _ => None,
    }
}

fn assert_head(text: &str) {
    let tail = format!("… [+{}]", CONTENT - IPC_VALUE_HEAD);
    assert!(
        text.len() == IPC_VALUE_HEAD + tail.len() && text.ends_with(&tail),
        "{} bytes reach the window",
        text.len()
    );
}

// S-RS-2
#[test]
fn appended_tool_input_reaches_the_window_as_a_head() {
    let t = rig();
    write_row(&t);
    let shown = t
        .sink
        .events()
        .into_iter()
        .find_map(|event| match event {
            CoreEvent::TranscriptAppended { item, .. } => content(&item.event),
            _ => None,
        })
        .expect("the row is emitted");
    assert_head(&shown);
}

// S-RS-2
#[test]
fn pages_carry_heads() {
    let t = rig();
    write_row(&t);
    let opened = t.svc.open(&t.session.id, 50).unwrap();
    let paged = t.svc.transcript_page(&t.session.id, None, 50).unwrap();
    for page in [opened, paged] {
        let shown = page
            .items
            .iter()
            .find_map(|item| content(&item.event))
            .expect("the row is on the page");
        assert_head(&shown);
    }
}

// S-RS-2
#[test]
fn transcript_item_returns_the_stored_row() {
    let t = rig();
    let seq = write_row(&t);
    let stored = t.svc.transcript_item(&t.session.id, seq).unwrap();
    assert_eq!(stored.seq, seq);
    assert_eq!(content(&stored.event).unwrap(), "w".repeat(CONTENT));
    assert!(t.svc.transcript_item(&t.session.id, seq + 1).is_err());
}

// S-RS-2: the user approves what the card shows.
#[test]
fn permission_request_is_never_cut_for_the_window() {
    let t = rig();
    let input = json!({"command": "x".repeat(CONTENT)});
    t.svc
        .append_event(
            &t.session.id,
            AgentEvent::PermissionRequested {
                request_id: "p1".into(),
                tool: "Bash".into(),
                input: input.clone(),
                reason: None,
                deadline: "2026-11-27T00:00:00Z".into(),
                choices: None,
            },
        )
        .unwrap();
    let shown: Value = t
        .sink
        .events()
        .into_iter()
        .find_map(|event| match event {
            CoreEvent::TranscriptAppended { item, .. } => match item.event {
                AgentEvent::PermissionRequested { input, .. } => Some(input),
                _ => None,
            },
            _ => None,
        })
        .expect("the request is emitted");
    assert_eq!(shown, input);
    let page = t.svc.open(&t.session.id, 50).unwrap();
    assert!(page.items.iter().any(|item| matches!(
        &item.event,
        AgentEvent::PermissionRequested { input: whole, .. } if *whole == input
    )));
}
