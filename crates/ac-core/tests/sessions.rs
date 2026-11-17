use std::sync::Arc;

use ac_core::agents::event::AgentEvent;
use ac_core::db::Db;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::git::{run_git, worktree::list_branches};
use ac_core::hosts::HostService;
use ac_core::model::*;
use ac_core::names::CREATURES;
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::{NoopRuntime, SessionRuntime};
use ac_core::sessions::state::StateInput;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use ac_core::testing::TestRepo;
use ac_core::{Core, CoreError, Result};

fn services(
    runtime: Arc<dyn SessionRuntime>,
) -> (
    Arc<SessionService>,
    Arc<RecordingSink>,
    Arc<ProjectService>,
    Arc<Db>,
) {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let svc = SessionService::new(
        db.clone(),
        sink.clone(),
        runtime,
        settings,
        Arc::clone(&projects),
    );
    (svc, sink, projects, db)
}

fn core_with(r: &TestRepo) -> (Arc<SessionService>, Arc<RecordingSink>, Project) {
    let (svc, sink, projects, _) = services(Arc::new(NoopRuntime));
    let p = projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    (svc, sink, p)
}

fn folder_with(
    runtime: Arc<dyn SessionRuntime>,
) -> (
    tempfile::TempDir,
    Arc<SessionService>,
    Arc<RecordingSink>,
    Project,
    Arc<Db>,
) {
    let dir = tempfile::tempdir().unwrap();
    let (svc, sink, projects, db) = services(runtime);
    let p = projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    (dir, svc, sink, p, db)
}

// S-CW-7
#[test]
fn create_defaults_to_creature_branch_from_default() {
    let r = TestRepo::new();
    let (svc, sink, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    assert!(CREATURES.contains(&s.creature.as_str()) && s.title == s.creature && s.auto_named);
    let wt = s.worktree.clone().unwrap();
    assert_eq!(wt.branch, format!("test-user/{}", s.creature));
    assert_eq!(wt.base_ref, "main");
    assert!(std::path::Path::new(&s.cwd).join("README.md").exists());
    assert_eq!(s.state, SessionState::Starting);
    assert!(matches!(
        sink.events().last(),
        Some(CoreEvent::SessionChanged(_))
    ));
}

#[test]
fn create_uses_every_input_field() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let parent = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("Sửa tổng tiền".into()),
            base_ref: Some("develop".into()),
            agent: AgentKind::Codex,
            mode: SessionMode::Terminal,
            parent_id: Some(parent.id.clone()),
            note: Some("n1".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(s.title, "Sửa tổng tiền");
    assert!(!s.auto_named);
    assert_eq!(
        s.worktree.as_ref().unwrap().branch,
        "test-user/sua-tong-tien"
    );
    assert_eq!(s.worktree.as_ref().unwrap().base_ref, "develop");
    assert_eq!((s.agent, s.mode), (AgentKind::Codex, SessionMode::Terminal));
    assert_eq!(s.parent_id.as_deref(), Some(parent.id.as_str()));
    assert_eq!(s.note, "n1");
}

#[test]
fn create_with_existing_branch_checks_it_out() {
    let r = TestRepo::new();
    r.branch("feat/x");
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            branch: Some("feat/x".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(s.worktree.unwrap().branch, "feat/x");
    assert_eq!(
        ac_core::git::run_git(
            std::path::Path::new(&s.cwd),
            &["rev-parse", "--abbrev-ref", "HEAD"]
        )
        .unwrap()
        .trim(),
        "feat/x"
    );
}

#[test]
fn two_creates_get_distinct_paths() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let a = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let b = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    assert_ne!(a.cwd, b.cwd);
    assert_ne!(a.worktree.unwrap().branch, b.worktree.unwrap().branch);
    assert_eq!(svc.list().unwrap().len(), 2);
}

// S-CW-10: the core still refuses a NEW branch that collides (git's own message, nothing created). The Create dialog never
// sends one: it asks `branch_plan` first and sends the branch it chose ("Existing branch", or a free name).
#[test]
fn same_explicit_name_twice_fails_cleanly() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    svc.create(CreateSessionInput {
        project_id: p.id.clone(),
        name: Some("same".into()),
        ..Default::default()
    })
    .unwrap();
    let e = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            ..Default::default()
        })
        .unwrap_err();
    assert!(e.to_string().contains("already exists"));
    assert_eq!(svc.list().unwrap().len(), 1);
    assert_eq!(
        list_branches(&r.path)
            .unwrap()
            .iter()
            .filter(|b| b.contains("same"))
            .count(),
        1
    );
}

#[test]
fn git_error_inserts_nothing() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let e = svc.create(CreateSessionInput {
        project_id: p.id.clone(),
        base_ref: Some("no-such-ref".into()),
        ..Default::default()
    });
    assert!(e.is_err());
    assert!(svc.list().unwrap().is_empty());
}

/// `branch_plan` of an input with only these fields.
fn plan(
    svc: &SessionService,
    project: &Project,
    name: Option<&str>,
    branch: Option<&str>,
) -> Option<BranchPlan> {
    svc.branch_plan(&CreateSessionInput {
        project_id: project.id.clone(),
        name: name.map(Into::into),
        branch: branch.map(Into::into),
        ..Default::default()
    })
    .unwrap()
}

/// Two spellings of one folder (git prints `C:/a/b`, the core builds `C:\a\b`).
fn same_dir(a: &str, b: &str) -> bool {
    std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
}

// S-CW-10
#[test]
fn branch_plan_of_a_new_name_is_free_and_is_the_branch_create_makes() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let planned = plan(&svc, &p, Some("Sửa tổng tiền"), None).unwrap();
    assert_eq!(
        planned,
        BranchPlan {
            branch: "test-user/sua-tong-tien".into(),
            exists: false,
            checked_out_at: None,
            free_name: "test-user/sua-tong-tien".into(),
        }
    );
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("Sửa tổng tiền".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(s.worktree.unwrap().branch, planned.branch);
}

// S-CW-10
#[test]
fn branch_plan_of_a_name_whose_branch_was_left_behind_offers_a_free_name() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            ..Default::default()
        })
        .unwrap();
    // while the session lives its worktree has the branch
    let busy = plan(&svc, &p, Some("same"), None).unwrap();
    assert!(busy.exists && same_dir(busy.checked_out_at.as_deref().unwrap(), &s.cwd));
    // after it is deleted the branch stays, checked out nowhere
    svc.delete(&s.id, false).unwrap();
    assert_eq!(
        plan(&svc, &p, Some("same"), None),
        Some(BranchPlan {
            branch: "test-user/same".into(),
            exists: true,
            checked_out_at: None,
            free_name: "test-user/same-2".into(),
        })
    );
}

// S-CW-10
#[test]
fn branch_plan_of_a_given_branch_says_where_it_is_checked_out() {
    let r = TestRepo::new();
    r.branch("feat/x");
    r.branch("feat/x-2");
    let (svc, _, p) = core_with(&r);
    let main = plan(&svc, &p, None, Some("main")).unwrap();
    assert!(
        main.exists
            && same_dir(
                main.checked_out_at.as_deref().unwrap(),
                &r.path.to_string_lossy()
            )
    );
    let feat = plan(&svc, &p, None, Some("feat/x")).unwrap();
    assert_eq!(
        (feat.exists, feat.checked_out_at, feat.free_name.as_str()),
        (true, None, "feat/x-3")
    );
    let new = plan(&svc, &p, None, Some("feat/new")).unwrap();
    assert!(!new.exists && new.free_name == "feat/new");
}

// S-CW-10: nothing to decide: an automatic creature name is always free, an emoji has no slug, a folder has no branch
#[test]
fn branch_plan_is_none_when_the_branch_is_not_chosen_yet() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    assert_eq!(plan(&svc, &p, None, None), None);
    assert_eq!(plan(&svc, &p, Some("🙂"), None), None);
    let (_dir, folder_svc, _, folder, _) = folder_with(Arc::new(NoopRuntime));
    assert_eq!(plan(&folder_svc, &folder, Some("notes"), None), None);
    assert!(svc
        .branch_plan(&CreateSessionInput {
            project_id: "missing".into(),
            name: Some("x".into()),
            ..Default::default()
        })
        .is_err());
}

// S-CW-10: "Existing branch": the name stays the title, the work goes on the branch that was left behind
#[test]
fn create_on_the_existing_branch_of_a_name_keeps_the_name_as_its_title() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let first = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            ..Default::default()
        })
        .unwrap();
    svc.delete(&first.id, false).unwrap();
    let planned = plan(&svc, &p, Some("same"), None).unwrap();
    let again = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            branch: Some(planned.branch.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((again.title.as_str(), again.auto_named), ("same", false));
    assert_eq!(again.worktree.as_ref().unwrap().branch, planned.branch);
    assert_eq!(
        run_git(
            std::path::Path::new(&again.cwd),
            &["rev-parse", "--abbrev-ref", "HEAD"]
        )
        .unwrap()
        .trim(),
        planned.branch
    );
}

// S-CW-10: "New branch" with no name typed: the free name beside the taken one; the taken branch is not touched
#[test]
fn create_on_the_free_name_beside_a_taken_branch_leaves_that_branch_alone() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let first = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            ..Default::default()
        })
        .unwrap();
    let planned = plan(&svc, &p, Some("same"), None).unwrap();
    assert_eq!(planned.free_name, "test-user/same-2");
    let second = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("same".into()),
            branch: Some(planned.free_name.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(second.title, "same");
    assert_eq!(second.worktree.unwrap().branch, "test-user/same-2");
    assert_eq!(
        svc.get(&first.id).unwrap().worktree.unwrap().branch,
        "test-user/same"
    );
    // and the plan moves on to the next free name
    assert_eq!(
        plan(&svc, &p, Some("same"), None).unwrap().free_name,
        "test-user/same-3"
    );
}

// S-CW-7, S-CW-10: with a name and a branch the folder is named after the name, not nested under the branch's prefix
#[test]
fn create_with_a_name_and_a_branch_puts_the_worktree_in_the_names_folder() {
    let r = TestRepo::new();
    r.branch("feat/x");
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("Sửa tổng tiền".into()),
            branch: Some("feat/x".into()),
            ..Default::default()
        })
        .unwrap();
    let dir = std::path::Path::new(&s.cwd);
    assert_eq!(dir.file_name().unwrap(), "sua-tong-tien");
    assert_eq!(dir.parent().unwrap().file_name().unwrap(), "repo");
    assert_eq!(s.worktree.unwrap().branch, "feat/x");
    // a branch alone still names its folder after the branch, as before
    let b = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            branch: Some("feat/x-2".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(std::path::Path::new(&b.cwd).ends_with("feat/x-2"));
}

// S-CW-10: git refuses a second worktree on a branch that is checked out: its reason comes back, nothing is created
#[test]
fn create_on_a_branch_checked_out_elsewhere_fails_with_gits_reason_and_inserts_nothing() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let e = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            branch: Some("main".into()),
            ..Default::default()
        })
        .unwrap_err()
        .to_string();
    assert!(e.contains("main"), "{e}");
    assert!(
        e.contains("already checked out") || e.contains("already used by worktree"),
        "{e}"
    );
    assert!(svc.list().unwrap().is_empty());
}

// S-SB-7
#[test]
fn delete_dirty_worktree_keeps_session() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    std::fs::write(std::path::Path::new(&s.cwd).join("README.md"), "dirty").unwrap();
    assert!(svc.delete(&s.id, false).is_err());
    assert_eq!(svc.list().unwrap().len(), 1);
}

// S-SB-7
#[test]
fn delete_clean_removes_row_and_dir() {
    let r = TestRepo::new();
    let (svc, sink, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    assert!(svc.delete(&s.id, true).unwrap());
    assert!(!std::path::Path::new(&s.cwd).exists());
    assert!(svc.list().unwrap().is_empty());
    assert!(sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::SessionRemoved { .. })));
}

#[test]
fn append_event_bumps_seq_state_and_unread() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    svc.set_state_input(&s.id, StateInput::UserSent).unwrap();
    let it = svc
        .append_event(
            &s.id,
            AgentEvent::TurnCompleted {
                duration_ms: None,
                input_tokens: None,
                output_tokens: None,
                cost_usd: None,
            },
        )
        .unwrap();
    assert_eq!(it.seq, 1);
    let g = svc.get(&s.id).unwrap();
    assert_eq!(g.state, SessionState::WaitingInput);
    assert!(g.unread);
    assert_eq!(svc.open(&s.id).unwrap().len(), 1);
    assert!(!svc.get(&s.id).unwrap().unread);
}

// S-CH-9
#[test]
fn focused_session_stays_read() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    svc.open(&s.id).unwrap();
    svc.append_event(&s.id, AgentEvent::Notice { text: "x".into() })
        .unwrap();
    assert!(!svc.get(&s.id).unwrap().unread);
    svc.set_focused(None);
    svc.append_event(&s.id, AgentEvent::Notice { text: "y".into() })
        .unwrap();
    assert!(svc.get(&s.id).unwrap().unread);
    svc.mark_read(&s.id).unwrap();
    assert!(!svc.get(&s.id).unwrap().unread);
    svc.mark_unread(&s.id).unwrap();
    assert!(svc.get(&s.id).unwrap().unread);
}

#[test]
fn update_title_clears_auto_named_and_patches() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let u = svc
        .update(
            &s.id,
            SessionPatch {
                title: Some("T".into()),
                note: Some("N".into()),
                pinned: Some(true),
                work_status: Some(WorkStatus::InReview),
            },
        )
        .unwrap();
    assert_eq!(
        (
            u.title.as_str(),
            u.note.as_str(),
            u.pinned,
            u.work_status,
            u.auto_named
        ),
        ("T", "N", true, WorkStatus::InReview, false)
    );
}

// S-CW-9, S-SE-12: title and generated branch are renamed once; the live cwd stays put.
#[test]
fn rename_from_first_message_renames_the_title_and_branch_once() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let branch = "test-user/fix-the-total-rounding-bug-please";
    svc.rename_from_first_message(&s.id, "Fix the total rounding bug please")
        .unwrap();
    let g = svc.get(&s.id).unwrap();
    assert_eq!(g.title, "Fix the total rounding");
    assert!(!g.auto_named);
    assert_eq!(g.cwd, s.cwd);
    assert_eq!(g.worktree.unwrap().branch, branch);
    assert_eq!(
        run_git(
            std::path::Path::new(&s.cwd),
            &["rev-parse", "--abbrev-ref", "HEAD"]
        )
        .unwrap()
        .trim(),
        branch
    );
    assert!(list_branches(&r.path)
        .unwrap()
        .iter()
        .any(|b| b.contains("fix-the-total")));
    assert!(svc.open(&s.id).unwrap().is_empty());
    // a second message names nothing again
    svc.rename_from_first_message(&s.id, "again").unwrap();
    assert_eq!(svc.get(&s.id).unwrap().title, "Fix the total rounding");
    assert_eq!(svc.get(&s.id).unwrap().worktree.unwrap().branch, branch);
}

// S-CW-9
#[test]
fn first_message_names_the_session_whatever_its_characters_are() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    svc.rename_from_first_message(&s.id, "🙂🙂").unwrap();
    let saved = svc.get(&s.id).unwrap();
    assert!(saved.worktree.unwrap().branch.ends_with(&s.creature));
    assert_eq!(saved.title, "🙂🙂");
    assert!(!saved.auto_named);
}

// S-CW-9: a first message with no words (only an attachment) must not blank the title
#[test]
fn a_first_message_without_words_keeps_the_creature_title_and_waits_for_the_next() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    svc.rename_from_first_message(&s.id, "  \n ").unwrap();
    let kept = svc.get(&s.id).unwrap();
    assert_eq!(kept.title, s.creature);
    assert!(kept.auto_named);
    svc.rename_from_first_message(&s.id, "now with words")
        .unwrap();
    assert_eq!(svc.get(&s.id).unwrap().title, "now with words");
}

#[test]
fn folder_session_preserves_directory_and_input_fields() {
    let (dir, svc, _, p, db) = folder_with(Arc::new(NoopRuntime));
    db.conn()
        .execute(
            "INSERT INTO accounts(id, provider, label) VALUES ('account', 'codex', 'Test')",
            [],
        )
        .unwrap();
    db.conn()
        .execute(
            "INSERT INTO hosts(id, kind, name) VALUES ('host', 'local', 'Test')",
            [],
        )
        .unwrap();
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            host_id: Some("host".into()),
            account_id: Some("account".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(s.worktree.is_none());
    assert_eq!(std::path::Path::new(&s.cwd), dir.path());
    assert_eq!(s.host_id, "host");
    assert_eq!(s.account_id.as_deref(), Some("account"));
    assert_eq!(svc.get(&s.id).unwrap(), s);
    svc.rename_from_first_message(&s.id, "A folder session title here")
        .unwrap();
    assert_eq!(svc.get(&s.id).unwrap().title, "A folder session title");
    assert!(!svc.delete(&s.id, true).unwrap());
    assert!(dir.path().exists());
}

struct FailingRuntime;
impl SessionRuntime for FailingRuntime {
    fn start(&self, _: &Session) -> Result<()> {
        Err(CoreError::Process("start failed".into()))
    }
    fn stop(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn is_running(&self, _: &str) -> bool {
        false
    }
}

#[test]
fn runtime_failure_keeps_session_and_records_error_in_order() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(FailingRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(svc.list().unwrap().len(), 1);
    assert_eq!(svc.get(&s.id).unwrap().state, SessionState::Error);
    let events = sink.events();
    let tail = &events[events.len() - 3..];
    assert!(matches!(&tail[0], CoreEvent::SessionChanged(s) if s.state == SessionState::Starting));
    assert!(
        matches!(&tail[1], CoreEvent::TranscriptAppended { session_id, item } if session_id == &s.id && item.seq == 1 && item.event == AgentEvent::Error { message: "start failed".into() })
    );
    assert!(matches!(&tail[2], CoreEvent::SessionChanged(s) if s.state == SessionState::Error));
}

#[test]
fn mark_unread_without_transcript_and_unchanged_state_events() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    svc.mark_unread(&s.id).unwrap();
    assert!(svc.get(&s.id).unwrap().unread);
    svc.mark_read(&s.id).unwrap();
    assert!(!svc.get(&s.id).unwrap().unread);
    let count = sink.events().len();
    svc.set_state_input(&s.id, StateInput::Woke).unwrap();
    assert_eq!(sink.events().len(), count);
    svc.set_state_input(&s.id, StateInput::UserSent).unwrap();
    assert_eq!(sink.events().len(), count + 1);
    assert!(svc.open("missing").is_err());
    assert!(svc.mark_read("missing").is_err());
    assert!(svc.mark_unread("missing").is_err());
    assert!(svc.update("missing", SessionPatch::default()).is_err());
    assert!(svc.delete("missing", false).is_err());
}

#[test]
fn concurrent_appends_have_contiguous_sequences() {
    let (_dir, svc, _, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    std::thread::scope(|scope| {
        for i in 0..12 {
            let svc = &svc;
            let id = &s.id;
            scope.spawn(move || {
                svc.append_event(
                    id,
                    AgentEvent::Notice {
                        text: i.to_string(),
                    },
                )
                .unwrap()
            });
        }
    });
    assert_eq!(
        svc.open(&s.id)
            .unwrap()
            .iter()
            .map(|it| it.seq)
            .collect::<Vec<_>>(),
        (1..=12).collect::<Vec<_>>()
    );
}

#[test]
fn core_open_wires_noop_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert!(core.sessions.list().unwrap().is_empty());
    assert!(!NoopRuntime.is_running("missing"));
}
