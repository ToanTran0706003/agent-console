use std::sync::Arc;

use ac_core::agents::event::AgentEvent;
use ac_core::db::Db;
use ac_core::events::{CoreEvent, RecordingSink};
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
        .unwrap(),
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

// S-CW-9
#[test]
fn rename_from_first_message_renames_branch_once() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let (old, new) = svc
        .rename_from_first_message(&s.id, "Fix the total rounding bug please")
        .unwrap()
        .unwrap();
    assert_eq!(new, old.replace(&s.creature, "fix-the-total-rounding"));
    let g = svc.get(&s.id).unwrap();
    assert_eq!(g.title, "Fix the total rounding");
    assert!(!g.auto_named);
    assert_eq!(svc.rename_from_first_message(&s.id, "again").unwrap(), None);
    let transcript = svc.open(&s.id).unwrap();
    assert_eq!(
        transcript[0].event,
        AgentEvent::Notice {
            text: format!("Renamed branch {old} → {new}")
        }
    );
}

#[test]
fn rename_from_unsluggable_message_keeps_branch() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(svc.rename_from_first_message(&s.id, "🙂🙂").unwrap(), None);
    let saved = svc.get(&s.id).unwrap();
    assert!(saved.worktree.unwrap().branch.ends_with(&s.creature));
    assert_eq!(saved.title, "🙂🙂");
    assert!(!saved.auto_named);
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
    assert_eq!(
        svc.rename_from_first_message(&s.id, "A folder session title here")
            .unwrap(),
        None
    );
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
