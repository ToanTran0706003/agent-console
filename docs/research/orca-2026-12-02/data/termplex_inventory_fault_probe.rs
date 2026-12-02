// Research-only SQLite fault probe. All project and app data are disposable fixtures.
use std::sync::Arc;

use ac_core::events::RecordingSink;
use ac_core::git::run_git;
use ac_core::model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::testing::{temp_dir, TestRepo};
use ac_core::Core;
use rusqlite::Connection;

#[test]
fn local_git_worktree_remains_after_sessions_insert_abort() {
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
    db.execute_batch(
        "CREATE TRIGGER research_abort_session_insert BEFORE INSERT ON sessions
         BEGIN SELECT RAISE(ABORT, 'research fixture forced insert failure'); END;",
    )
    .unwrap();

    let list_worktrees = || {
        let worktrees = run_git(&repo.path, &["worktree", "list", "--porcelain"]).unwrap();
        worktrees.lines().filter(|line| line.starts_with("worktree ")).count()
    };
    let before = list_worktrees();
    let error = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap_err();
    let after = list_worktrees();
    let sessions: i64 = db.query_row("SELECT count(*) FROM sessions", [], |row| row.get(0)).unwrap();
    let worktrees: i64 = db.query_row("SELECT count(*) FROM worktrees", [], |row| row.get(0)).unwrap();
    println!("create_error={error} git_worktrees_before={before} git_worktrees_after={after} db_sessions={sessions} db_worktrees={worktrees}");

    assert!(error.to_string().contains("research fixture forced insert failure"));
    assert_eq!(after, before + 1);
    assert_eq!((sessions, worktrees), (0, 0));
}
