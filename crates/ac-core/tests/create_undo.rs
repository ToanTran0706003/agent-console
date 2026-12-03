use std::sync::Arc;

use ac_core::events::RecordingSink;
use ac_core::git::run_git;
use ac_core::model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::testing::{temp_dir, TestDir, TestRepo};
use ac_core::Core;
use rusqlite::Connection;

const FAIL_INSERT: &str = "CREATE TRIGGER fail_session_insert BEFORE INSERT ON sessions
     BEGIN SELECT RAISE(ABORT, 'forced insert failure'); END;";

/// Drop order at the end of each test: `db`, then `core`, then the temp folders.
fn setup() -> (TestDir, TestRepo, Core, String, Connection) {
    let data = temp_dir();
    let repo = TestRepo::new();
    let core =
        Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let db = Connection::open(data.path().join("agent-console.db")).unwrap();
    (data, repo, core, project.id, db)
}

fn worktrees(repo: &TestRepo) -> usize {
    let out = run_git(&repo.path, &["worktree", "list", "--porcelain"]).unwrap();
    out.lines()
        .filter(|line| line.starts_with("worktree "))
        .count()
}

fn branches(repo: &TestRepo) -> Vec<String> {
    let out = run_git(&repo.path, &["branch", "--format=%(refname:short)"]).unwrap();
    out.lines().map(str::to_owned).collect()
}

fn input(project_id: &str, name: Option<&str>, branch: Option<&str>) -> CreateSessionInput {
    CreateSessionInput {
        project_id: project_id.into(),
        agent: AgentKind::Claude,
        mode: SessionMode::Chat,
        name: name.map(Into::into),
        branch: branch.map(Into::into),
        ..Default::default()
    }
}

// S-CW-7
#[test]
fn failed_insert_removes_the_new_worktree_and_its_new_branch() {
    let (_data, repo, core, project_id, db) = setup();
    db.execute_batch(FAIL_INSERT).unwrap();
    let (before_trees, before_branches) = (worktrees(&repo), branches(&repo));

    let error = core
        .create_session(input(&project_id, Some("undo-me"), None))
        .unwrap_err();

    assert!(
        error.to_string().contains("forced insert failure"),
        "{error}"
    );
    assert_eq!(worktrees(&repo), before_trees);
    assert_eq!(branches(&repo), before_branches);
    drop(db);
    drop(core);
}

// S-CW-7, S-CW-10
#[test]
fn failed_insert_keeps_an_existing_branch() {
    let (_data, repo, core, project_id, db) = setup();
    run_git(&repo.path, &["branch", "feature/keep"]).unwrap();
    db.execute_batch(FAIL_INSERT).unwrap();
    let before_trees = worktrees(&repo);

    core.create_session(input(&project_id, Some("keep"), Some("feature/keep")))
        .unwrap_err();

    assert_eq!(worktrees(&repo), before_trees);
    assert!(branches(&repo).contains(&"feature/keep".to_string()));
    drop(db);
    drop(core);
}

// S-CW-7
#[test]
fn create_works_again_after_a_failed_insert() {
    let (_data, repo, core, project_id, db) = setup();
    db.execute_batch(FAIL_INSERT).unwrap();
    let (before_trees, before_branches) = (worktrees(&repo), branches(&repo).len());
    core.create_session(input(&project_id, Some("retry-me"), None))
        .unwrap_err();
    db.execute_batch("DROP TRIGGER fail_session_insert")
        .unwrap();

    core.create_session(input(&project_id, Some("retry-me"), None))
        .unwrap();

    assert_eq!(worktrees(&repo), before_trees + 1);
    assert_eq!(branches(&repo).len(), before_branches + 1);
    let rows: i64 = db
        .query_row("SELECT count(*) FROM sessions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    drop(db);
    drop(core);
}
