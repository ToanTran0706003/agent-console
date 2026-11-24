use ac_core::error::ErrorCode;
use std::sync::Arc;

use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::git::run_git;
use ac_core::hosts::HostService;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput};
use ac_core::projects::ProjectService;
use ac_core::sessions::{runtime::NoopRuntime, SessionService};
use ac_core::settings::SettingsService;
use ac_core::testing::TestRepo;
use ac_core::CoreError;

// S-CG-1
#[test]
fn status_on_real_repo_with_spaces() {
    let r = TestRepo::new();
    r.commit_file("tracked file.txt", "one\n");
    std::fs::write(r.path.join("tracked file.txt"), "two\n").unwrap();
    std::fs::write(r.path.join("mới tạo.txt"), "x\n").unwrap();
    run_git(&r.path, &["add", "--", "tracked file.txt"]).unwrap();
    std::fs::write(r.path.join("tracked file.txt"), "three\n").unwrap();
    let s = ac_core::git::status::status(&r.path).unwrap();
    assert_eq!(s.branch, "main");
    let tracked = s
        .files
        .iter()
        .find(|f| f.path == "tracked file.txt")
        .unwrap();
    assert_eq!((tracked.index, tracked.worktree), ('M', 'M'));
    assert!(s
        .files
        .iter()
        .any(|f| f.path == "mới tạo.txt" && f.index == '?'));
}

fn services() -> (Arc<SessionService>, Arc<ProjectService>) {
    let db = Arc::new(Db::open_in_memory().unwrap());
    HostService::new(db.clone()).ensure_local().unwrap();
    let sink = RecordingSink::new();
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let sessions = SessionService::new(
        db,
        sink,
        Arc::new(NoopRuntime),
        settings,
        Arc::clone(&projects),
    );
    (sessions, projects)
}

#[test]
fn worktree_path_errors_without_worktree() {
    let dir = ac_core::testing::temp_dir();
    let (sessions, projects) = services();
    let project = projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into_owned(),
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
    assert!(session.worktree.is_none());
    let error = sessions.worktree_path(&session.id).unwrap_err();
    assert!(
        matches!(error, CoreError::Coded { code: ErrorCode::SessionWorktreeMissing, ref detail } if detail == "This session has no worktree")
    );
    assert!(error.to_string().contains("no worktree"));
    assert!(matches!(
        sessions.worktree_path("missing"),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn worktree_path_returns_session_worktree() {
    let r = TestRepo::new();
    let (sessions, projects) = services();
    let project = projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = sessions
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        sessions.worktree_path(&session.id).unwrap(),
        std::path::PathBuf::from(session.worktree.unwrap().path)
    );
}
