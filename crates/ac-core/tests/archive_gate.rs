#![cfg(windows)]

use ac_core::{
    error::{ArchiveError, ErrorCode},
    events::RecordingSink,
    git::run_git,
    model::*,
    testing::TestRepo,
    Core,
};
use std::path::Path;

fn open(repo: &TestRepo) -> Core {
    Core::open(&repo.dir.path().join("data"), RecordingSink::new()).unwrap()
}

fn create(core: &Core, project_id: &str) -> Session {
    core.sessions
        .create(CreateSessionInput {
            project_id: project_id.into(),
            ..Default::default()
        })
        .unwrap()
}

fn fixture() -> (TestRepo, Core, Session) {
    let repo = TestRepo::new();
    repo.commit_file(".gitignore", "shared/\n");
    std::fs::create_dir(repo.path.join("shared")).unwrap();
    let core = open(&repo);
    let mut project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    project.config.workflow.archive_script =
        "[Console]::Error.WriteLine('private-output'); exit 9".into();
    project.config.workflow.linked_paths = vec!["shared".into()];
    core.projects
        .update(
            &project.id,
            ProjectPatch {
                config: Some(project.config),
                ..Default::default()
            },
        )
        .unwrap();
    let session = create(&core, &project.id);
    (repo, core, session)
}

fn kept(core: &Core, session: &Session) {
    assert!(
        core.sessions.get(&session.id).is_ok(),
        "session row removed"
    );
    let path = Path::new(&session.cwd);
    assert!(path.join(".git").exists(), "checkout removed");
    assert!(
        path.join("shared").symlink_metadata().unwrap().is_symlink(),
        "archive failure reached link cleanup"
    );
}

fn fail_archive(core: &Core, session: &Session) -> (String, u32) {
    let result = core.sessions.delete(&session.id, false);
    assert!(
        result.is_err(),
        "archive exit 9 must block removal, got {result:?}"
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code(), ErrorCode::ArchiveFailed);
    assert!(failure.to_string().contains("exit code 9"));
    assert!(!failure.to_string().contains("private-output"));
    kept(core, session);
    let (job, attempt, error, stage): (String, u32, String, String) = core.db.conn().query_row(
        "SELECT id,archive_attempt,archive_error,stage FROM deletion_journal WHERE session_id=?1",
        [&session.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    ).unwrap();
    assert_eq!(stage, "Stopped");
    assert!(!error.contains("private-output"));
    let error: ArchiveError = serde_json::from_str(&error).unwrap();
    assert_eq!(error, ArchiveError::ExitCode { code: 9 });
    assert_eq!(
        core.sessions
            .delete_preview(&session.id)
            .unwrap()
            .archive_failure,
        Some(ArchiveFailure {
            job_id: job.clone(),
            attempt,
            error,
            delete_branch: false,
        })
    );
    (job, attempt)
}

#[test]
fn m33_archive_failure_blocks_remove() {
    let (_repo, core, session) = fixture();
    assert_eq!(fail_archive(&core, &session).1, 1);
}

#[test]
fn m33_archive_removing_the_script_does_not_clear_the_block() {
    let (_repo, core, session) = fixture();
    let (job, attempt) = fail_archive(&core, &session);
    let mut config = core.projects.get(&session.project_id).unwrap().config;
    config.workflow.archive_script.clear();
    core.projects
        .update(
            &session.project_id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(fail_archive(&core, &session), (job, attempt));
}

#[test]
fn m33_archive_waiver_refuses_stale_attempt_and_another_job() {
    let (_repo, core, session) = fixture();
    let other = create(&core, &session.project_id);
    let (job, old) = fail_archive(&core, &session);
    let (same_job, current) = fail_archive(&core, &session);
    let (other_job, other_attempt) = fail_archive(&core, &other);
    assert_eq!(job, same_job);
    assert_eq!(current, old + 1);
    assert_ne!(job, other_job);
    assert_eq!(other_attempt, old);
    assert!(core.deletion_waive_archive(&job, old).is_err());
    assert!(core.deletion_waive_archive(&other_job, current).is_err());
    kept(&core, &session);
    kept(&core, &other);
    core.deletion_waive_archive(&job, current).unwrap();
    assert!(!Path::new(&session.cwd).exists());
    assert!(core.sessions.get(&session.id).is_err());
    kept(&core, &other);
}

#[test]
fn m33_archive_waiver_before_persistence_does_not_survive_restart() {
    let (repo, core, session) = fixture();
    let (job, attempt) = fail_archive(&core, &session);
    core.db
        .conn()
        .execute_batch(
            "CREATE TEMP TRIGGER crash BEFORE UPDATE OF waived_attempt ON deletion_journal
         BEGIN SELECT RAISE(ABORT,'crash before waiver'); END;",
        )
        .unwrap();
    let error = core.deletion_waive_archive(&job, attempt).unwrap_err();
    assert!(error.to_string().contains("crash before waiver"));
    drop(core);
    let core = open(&repo);
    kept(&core, &session);
    assert_eq!(fail_archive(&core, &session), (job, attempt + 1));
}

#[test]
fn m33_archive_waiver_after_persistence_resumes_with_checks() {
    let (repo, core, session) = fixture();
    let (job, attempt) = fail_archive(&core, &session);
    // A dirty edit prevents the resumed operation from reaching Git removal.
    let note = Path::new(&session.cwd).join("late.txt");
    std::fs::write(&note, "keep").unwrap();
    let error = core.deletion_waive_archive(&job, attempt).unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorktreeDirty);
    assert_eq!(
        core.db
            .conn()
            .query_row(
                "SELECT waived_attempt FROM deletion_journal WHERE id=?1",
                [&job],
                |r| r.get::<_, u32>(0),
            )
            .unwrap(),
        attempt
    );
    drop(core);
    let core = open(&repo);
    kept(&core, &session);
    std::fs::remove_file(note).unwrap();
    core.sessions.delete(&session.id, false).unwrap();
    assert!(!Path::new(&session.cwd).exists());
    assert!(core.sessions.get(&session.id).is_err());
}

#[test]
fn m33_archive_failure_blocks_row_removal_when_checkout_disappears() {
    let (repo, core, session) = fixture();
    let (job, attempt) = fail_archive(&core, &session);
    // Emulate a checkout independently removed while the journal is paused.
    std::fs::remove_dir(Path::new(&session.cwd).join("shared")).unwrap();
    run_git(&repo.path, &["worktree", "remove", "--force", &session.cwd]).unwrap();
    assert!(!Path::new(&session.cwd).exists());
    drop(core);
    let core = open(&repo);
    assert!(core.sessions.get(&session.id).is_ok());
    assert!(core.sessions.delete(&session.id, false).is_err());
    core.deletion_waive_archive(&job, attempt).unwrap();
    assert!(core.sessions.get(&session.id).is_err());
}
