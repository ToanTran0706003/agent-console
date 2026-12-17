use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, ComposerDraft, CreateSessionInput, DraftKind, SessionMode,
};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::Core;
use std::path::Path;
use std::sync::Arc;

fn open(path: &Path) -> Core {
    Core::open_with_runtime(path, RecordingSink::new(), Arc::new(NoopRuntime)).unwrap()
}

fn session(core: &Core, path: &Path) -> String {
    let project = core
        .projects
        .add(AddProjectInput {
            path: path.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    core.sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap()
        .id
}

#[test]
fn m33_draft_roundtrip() {
    let data = ac_core::testing::temp_dir();
    let core = open(data.path());
    let draft = ComposerDraft {
        kind: DraftKind::Session,
        session_id: session(&core, data.path()),
        text: "Xin chào\nnext".into(),
        attachments: vec!["docs/a.txt".into(), "images/b.png".into()],
        revision: 1,
    };
    assert!(!data.path().join("images/b.png").exists());
    assert_eq!(core.draft_put(draft.clone()).unwrap(), draft);
    drop(core);

    let core = open(data.path());
    let saved = core
        .draft_get(DraftKind::Session, &draft.session_id)
        .unwrap()
        .unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.text, "Xin chào\nnext");
    assert_eq!(saved.attachments, ["docs/a.txt", "images/b.png"]);
}

#[test]
fn m33_draft_stale_save_cannot_replace_newer() {
    let data = ac_core::testing::temp_dir();
    let core = open(data.path());
    let draft = ComposerDraft {
        kind: DraftKind::Db,
        session_id: "workspace".into(),
        text: "new".into(),
        attachments: vec![],
        revision: 2,
    };
    core.draft_put(draft.clone()).unwrap();
    core.draft_put(draft.clone()).unwrap();
    for revision in [1, 2] {
        assert!(core
            .draft_put(ComposerDraft {
                revision,
                text: "old".into(),
                ..draft.clone()
            })
            .is_err());
    }
    assert!(core.draft_remove(DraftKind::Db, "workspace", 1).is_err());
    let saved = core.draft_get(DraftKind::Db, "workspace").unwrap().unwrap();
    assert_eq!(saved.text, "new");
    core.draft_remove(DraftKind::Db, "workspace", 2).unwrap();
    core.draft_remove(DraftKind::Db, "workspace", 2).unwrap();
    assert_eq!(core.draft_get(DraftKind::Db, "workspace").unwrap(), None);
}

#[test]
fn m33_draft_kinds_have_independent_revisions_and_session_lifetimes() {
    let data = ac_core::testing::temp_dir();
    let core = open(data.path());
    let session_id = session(&core, data.path());
    let prefix = "x".repeat(199_999);
    let text = format!("{prefix}🐙\n ");
    let session_draft = ComposerDraft {
        kind: DraftKind::Session,
        session_id: session_id.clone(),
        text: text.clone(),
        attachments: vec![],
        revision: 1,
    };
    let db_draft = ComposerDraft {
        kind: DraftKind::Db,
        ..session_draft.clone()
    };
    assert_eq!(core.draft_put(session_draft.clone()).unwrap().text, prefix);
    assert_eq!(core.draft_put(db_draft.clone()).unwrap().text, text);
    core.sessions.delete(&session_id, false).unwrap();
    assert_eq!(
        core.draft_get(DraftKind::Session, &session_id).unwrap(),
        None
    );
    assert_eq!(
        core.draft_get(DraftKind::Db, &session_id).unwrap(),
        Some(db_draft)
    );
    assert!(core.draft_put(session_draft).is_err());
}

#[test]
fn m33_draft_reports_unavailable_selected_attachments() {
    let data = ac_core::testing::temp_dir();
    let core = open(data.path());
    let session_id = session(&core, data.path());
    let other_project = data.path().join("other-project");
    std::fs::create_dir(&other_project).unwrap();
    let unselected_id = session(&core, &other_project);
    let existing = data.path().join("exists.txt");
    let missing = data.path().join("missing.txt");
    std::fs::write(&existing, "keep on disk").unwrap();
    let unc = r"\\server\share\missing.txt".to_owned();
    core.draft_put(ComposerDraft {
        kind: DraftKind::Session,
        session_id: session_id.clone(),
        text: String::new(),
        attachments: vec![
            existing.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            unc.clone(),
        ],
        revision: 1,
    })
    .unwrap();
    assert_eq!(
        core.draft_attachments_missing(DraftKind::Session, &session_id)
            .unwrap(),
        [missing.to_string_lossy().into_owned(), unc]
    );
    assert!(core
        .draft_attachments_missing(DraftKind::Session, &unselected_id)
        .unwrap()
        .is_empty());
}
