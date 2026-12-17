use std::{path::Path, sync::Arc};

use ac_core::{
    events::RecordingSink,
    git::run_git,
    model::{
        AddMode, AddProjectInput, BranchKeptReason, BranchMergeProof, CreateSessionInput, Session,
        SessionDeleteResult,
    },
    sessions::runtime::NoopRuntime,
    testing::{temp_dir, TestDir, TestRepo},
    Core,
};

struct Fixture {
    core: Core,
    data: TestDir,
    repo: TestRepo,
    session: Session,
}

fn open(data: &TestDir) -> Core {
    Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime)).unwrap()
}

impl Fixture {
    fn new() -> Self {
        let repo = TestRepo::new();
        let data = temp_dir();
        let core = open(&data);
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
                ..Default::default()
            })
            .unwrap();
        let fixture = Self {
            core,
            data,
            repo,
            session,
        };
        fixture.merge_work("reviewed work");
        fixture
    }

    fn branch(&self) -> &str {
        &self.session.worktree.as_ref().unwrap().branch
    }

    fn merge_work(&self, subject: &str) {
        run_git(
            Path::new(&self.session.cwd),
            &["commit", "--allow-empty", "-m", subject],
        )
        .unwrap();
        run_git(
            &self.repo.path,
            &["merge", "--no-ff", "-m", subject, self.branch()],
        )
        .unwrap();
    }

    fn proof(&self) -> BranchMergeProof {
        self.core
            .sessions
            .delete_preview(&self.session.id)
            .unwrap()
            .branch_proof
            .unwrap()
    }

    fn source_tip(&self) -> Option<String> {
        run_git(
            &self.repo.path,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/heads/{}", self.branch()),
            ],
        )
        .ok()
    }

    fn delete(&self, proof: Option<&BranchMergeProof>) -> SessionDeleteResult {
        let result = self
            .core
            .sessions
            .delete_reviewed(&self.session.id, true, None, proof)
            .unwrap();
        assert!(self.core.sessions.get(&self.session.id).is_err());
        result
    }
}

#[test]
fn m33_branch_tip_changed_is_kept() {
    let f = Fixture::new();
    let reviewed = f.proof();
    f.merge_work("later merge");
    let new_tip = f.source_tip();
    assert_ne!(
        new_tip.as_deref().map(str::trim),
        Some(reviewed.branch_tip.as_str())
    );
    let result = f.delete(Some(&reviewed));
    assert!(!result.branch_deleted);
    assert_eq!(result.branch_kept, Some(BranchKeptReason::BranchChanged));
    assert_eq!(f.source_tip(), new_tip);
}

#[test]
fn valid_unchanged_proof_removes_branch() {
    let f = Fixture::new();
    let proof = f.proof();
    assert_eq!(proof.target, "refs/heads/main");
    assert_eq!(proof.branch_tip, f.source_tip().unwrap().trim());
    assert!(f.delete(Some(&proof)).branch_deleted);
    assert!(f.source_tip().is_none());
}

#[test]
fn absent_proof_keeps_branch() {
    let f = Fixture::new();
    assert_eq!(
        f.delete(None).branch_kept,
        Some(BranchKeptReason::MergeUnproved)
    );
    assert!(f.source_tip().is_some());
}

#[test]
fn changed_target_keeps_branch() {
    let f = Fixture::new();
    let proof = f.proof();
    run_git(
        &f.repo.path,
        &["commit", "--allow-empty", "-m", "target advanced"],
    )
    .unwrap();
    assert_eq!(
        f.delete(Some(&proof)).branch_kept,
        Some(BranchKeptReason::MergeUnproved)
    );
    assert!(f.source_tip().is_some());
}

#[test]
fn wrong_merge_result_keeps_branch() {
    let f = Fixture::new();
    let mut proof = f.proof();
    proof.result = proof.base.clone();
    assert_eq!(
        f.delete(Some(&proof)).branch_kept,
        Some(BranchKeptReason::MergeUnproved)
    );
    assert!(f.source_tip().is_some());
}

#[test]
fn branch_checked_out_elsewhere_is_kept() {
    let f = Fixture::new();
    let proof = f.proof();
    let second = f.data.path().join("second");
    run_git(
        &f.repo.path,
        &[
            "worktree",
            "add",
            "--force",
            second.to_str().unwrap(),
            f.branch(),
        ],
    )
    .unwrap();
    assert_eq!(
        f.delete(Some(&proof)).branch_kept,
        Some(BranchKeptReason::MergeUnproved)
    );
    assert!(second.is_dir());
    assert!(f.source_tip().is_some());
}

#[test]
fn restart_rechecks_the_persisted_merge_proof() {
    for move_target in [false, true] {
        let f = Fixture::new();
        let proof = f.proof();
        f.core
            .db
            .conn()
            .execute_batch(
                "CREATE TEMP TRIGGER fail_files_removed BEFORE UPDATE OF stage ON deletion_journal
             WHEN NEW.stage = 'FilesRemoved' BEGIN SELECT RAISE(ABORT, 'test crash'); END;",
            )
            .unwrap();
        let err = f
            .core
            .sessions
            .delete_reviewed(&f.session.id, true, None, Some(&proof))
            .unwrap_err();
        assert!(err.to_string().contains("test crash"), "{err}");
        assert!(!Path::new(&f.session.cwd).exists());
        let recorded: String = f
            .core
            .db
            .conn()
            .query_row(
                "SELECT branch_proof FROM deletion_journal WHERE session_id = ?1",
                [&f.session.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<BranchMergeProof>(&recorded).unwrap(),
            proof
        );
        let Fixture {
            core,
            data,
            repo,
            session,
        } = f;
        drop(core);
        if move_target {
            run_git(
                &repo.path,
                &["commit", "--allow-empty", "-m", "target advanced"],
            )
            .unwrap();
        }
        let reopened = Fixture {
            core: open(&data),
            data,
            repo,
            session,
        };
        assert!(reopened.core.sessions.get(&reopened.session.id).is_err());
        assert_eq!(reopened.source_tip().is_some(), move_target);
    }
}
