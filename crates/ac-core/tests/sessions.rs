use ac_core::error::ErrorCode;
use std::path::Path;
use std::sync::Arc;

use ac_core::agents::event::AgentEvent;
use ac_core::db::Db;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::git::{run_git, worktree::list_branches};
use ac_core::hosts::HostService;
use ac_core::model::*;
use ac_core::names::CREATURES;
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::{NoopRuntime, RuntimeReporter, SessionRuntime};
use ac_core::sessions::state::StateInput;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use ac_core::testing::TestRepo;
use ac_core::{Core, CoreError, Result};

// S-TEAM-10
#[test]
fn migration_0017_on_db_at_0015() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("legacy.sqlite");
    let mut conn = rusqlite::Connection::open(&path).unwrap();
    let migration_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/db/migrations");
    let mut paths: Vec<_> = std::fs::read_dir(migration_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap().to_str().unwrap() < "0016")
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 15);
    let sql: Vec<_> = paths
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    rusqlite_migration::Migrations::new(
        sql.iter()
            .map(|sql| rusqlite_migration::M::up(sql))
            .collect(),
    )
    .to_latest(&mut conn)
    .unwrap();
    conn.execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','legacy','C:/legacy','folder','blue','now');
        INSERT INTO hosts(id,kind,name) VALUES ('local','local','Local');
        INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES ('old','p','local','kept','otter','claude','chat','working','now','now');").unwrap();
    drop(conn);
    let db = Arc::new(Db::open(&path).unwrap());
    assert_eq!(
        db.conn()
            .query_row(
                "SELECT team_role, team_lead_id FROM sessions WHERE id='old'",
                [],
                |row| Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?
                ))
            )
            .unwrap(),
        (None, None)
    );
    let sink = RecordingSink::new();
    let svc = SessionService::new(
        db.clone(),
        sink.clone(),
        Arc::new(NoopRuntime),
        Arc::new(SettingsService::new(db.clone(), sink.clone())),
        Arc::new(ProjectService::new(db, sink)),
    );
    let session = svc.get("old").unwrap();
    assert_eq!(session.title, "kept");
    assert_eq!(
        serde_json::to_value(session).unwrap()["team"],
        serde_json::Value::Null
    );
}

#[test]
fn create_team_lead_round_trips() {
    let (_dir, svc, sink, p, db) = folder_with(Arc::new(NoopRuntime));
    for agent in [AgentKind::Claude, AgentKind::Codex] {
        for mode in [SessionMode::Chat, SessionMode::Terminal] {
            for flag in [Some(true), Some(false), None] {
                let mut value = serde_json::to_value(CreateSessionInput {
                    project_id: p.id.clone(),
                    agent,
                    mode,
                    ..Default::default()
                })
                .unwrap();
                if let Some(flag) = flag {
                    value["team"] = flag.into();
                }
                let s = svc.create(serde_json::from_value(value).unwrap()).unwrap();
                let expected = if flag == Some(true) {
                    serde_json::json!({"role":"lead"})
                } else {
                    serde_json::Value::Null
                };
                assert_eq!(serde_json::to_value(&s).unwrap()["team"], expected);
                assert_eq!(
                    serde_json::to_value(svc.get(&s.id).unwrap()).unwrap()["team"],
                    expected
                );
                assert!(svc.list().unwrap().contains(&s));
                assert!(sink
                    .events()
                    .iter()
                    .any(|event| matches!(event, CoreEvent::SessionChanged(found) if found == &s)));
            }
        }
    }
    assert_eq!(
        db.conn()
            .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn blank_cannot_lead_team() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(NoopRuntime));
    let mut value = serde_json::to_value(CreateSessionInput {
        project_id: p.id,
        agent: AgentKind::Blank,
        mode: SessionMode::Terminal,
        ..Default::default()
    })
    .unwrap();
    value["team"] = true.into();
    let before = sink.events().len();
    assert!(
        matches!(svc.create(serde_json::from_value(value).unwrap()), Err(CoreError::Coded { code: ErrorCode::BlankTerminalCannotLead, detail } ) if detail == "a blank terminal cannot lead a team")
    );
    assert!(svc.list().unwrap().is_empty());
    assert_eq!(sink.events().len(), before);
}

// S-TEAM-10
#[test]
fn deleting_lead_orphans_workers_as_plain_sessions() {
    let (_dir, svc, _, p, db) = folder_with(Arc::new(NoopRuntime));
    let input = || CreateSessionInput {
        project_id: p.id.clone(),
        ..Default::default()
    };
    let lead = svc.create(input()).unwrap();
    let worker = svc.create(input()).unwrap();
    db.conn()
        .execute(
            "UPDATE sessions SET team_role='lead' WHERE id=?1",
            [&lead.id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE sessions SET team_role='worker', team_lead_id=?2 WHERE id=?1",
            rusqlite::params![worker.id, lead.id],
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(svc.get(&worker.id).unwrap()).unwrap()["team"],
        serde_json::json!({"role":"worker", "lead_id":lead.id})
    );
    svc.delete(&lead.id, false).unwrap();
    assert_eq!(
        db.conn()
            .query_row(
                "SELECT team_lead_id FROM sessions WHERE id=?1",
                [&worker.id],
                |row| row.get::<_, Option<String>>(0)
            )
            .unwrap(),
        None
    );
    assert_eq!(
        serde_json::to_value(svc.get(&worker.id).unwrap()).unwrap()["team"],
        serde_json::Value::Null
    );
    assert!(matches!(svc.get(&lead.id), Err(CoreError::NotFound(_))));
}

// S-TEAM-10
#[test]
fn team_role_check_rejects_boss() {
    let (_dir, svc, _, p, db) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    let error = db
        .conn()
        .execute("UPDATE sessions SET team_role='boss' WHERE id=?1", [&s.id])
        .unwrap_err();
    assert!(
        matches!(error, rusqlite::Error::SqliteFailure(code, _) if code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK)
    );
}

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

// S-SE-5: exercise refresh through create, with all repositories confined to TempDir.
#[test]
fn g2b_create_refreshes_checked_out_base_bare() {
    g2b_create_refreshed_base("main", false);
}

// S-SE-5
#[test]
fn g2b_create_refreshes_remote_ref_base_bare() {
    g2b_create_refreshed_base("origin/main", false);
}

// S-SE-5: same regression over bundle transport when the sandbox refuses MSYS sh.
#[test]
fn g2b_create_refreshes_checked_out_base_bundle() {
    g2b_create_refreshed_base("main", true);
}

// S-SE-5
#[test]
fn g2b_create_refreshes_remote_ref_base_bundle() {
    g2b_create_refreshed_base("origin/main", true);
}

fn g2b_create_refreshed_base(base: &str, bundle: bool) {
    let source = TestRepo::new();
    let remote = source.dir.path().join(if bundle {
        "remote.bundle"
    } else {
        "remote.git"
    });
    if !bundle {
        run_git(
            source.dir.path(),
            &["init", "--bare", remote.to_str().unwrap()],
        )
        .unwrap();
    }
    run_git(
        &source.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    let publish = || {
        let args = if bundle {
            vec!["bundle", "create", remote.to_str().unwrap(), "main"]
        } else {
            vec!["push", "origin", "main"]
        };
        run_git(&source.path, &args).unwrap();
    };
    publish();
    let local = TestRepo::new();
    run_git(
        &local.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    run_git(
        &local.path,
        &["fetch", "origin", "main:refs/remotes/origin/main"],
    )
    .unwrap();
    run_git(&local.path, &["reset", "--hard", "origin/main"]).unwrap();
    let old = run_git(&local.path, &["rev-parse", "main"]).unwrap();
    source.commit_file("new.txt", "remote tip");
    publish();
    let tip = run_git(&source.path, &["rev-parse", "HEAD"]).unwrap();
    let (svc, sink, projects, db) = services(Arc::new(NoopRuntime));
    SettingsService::new(db, sink)
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"refresh_local_base":true}}))
                .unwrap(),
        )
        .unwrap();
    let project = projects
        .add(AddProjectInput {
            path: local.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = svc
        .create(CreateSessionInput {
            project_id: project.id,
            base_ref: Some(base.into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        run_git(Path::new(&session.cwd), &["rev-parse", "HEAD"]).unwrap(),
        tip
    );
    assert_eq!(
        run_git(&local.path, &["rev-parse", "main"]).unwrap(),
        old,
        "checked-out local branch must stay unchanged"
    );
}

// S-SE-5: fetch failure is non-fatal and visible through the existing notice event.
#[test]
fn g2b_create_failed_fetch_warns_and_keeps_local_base() {
    let repo = TestRepo::new();
    let missing = repo.dir.path().join("missing.git");
    run_git(
        &repo.path,
        &["remote", "add", "origin", missing.to_str().unwrap()],
    )
    .unwrap();
    let old = run_git(&repo.path, &["rev-parse", "main"]).unwrap();
    let (svc, sink, projects, db) = services(Arc::new(NoopRuntime));
    SettingsService::new(db, sink)
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"refresh_local_base":true}}))
                .unwrap(),
        )
        .unwrap();
    let project = projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let start = std::time::Instant::now();
    let session = svc
        .create(CreateSessionInput {
            project_id: project.id,
            base_ref: Some("main".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(start.elapsed() < std::time::Duration::from_secs(35));
    assert_eq!(
        run_git(Path::new(&session.cwd), &["rev-parse", "HEAD"]).unwrap(),
        old
    );
    assert!(svc.transcript_tail(&session.id, 100).unwrap().iter().any(|item| matches!(&item.event, AgentEvent::Notice { text } if text == "notice.base_refresh_failed")));
}

// S-SE-5: a pending fetch must not reserve the global create/delete lock.
#[test]
fn g2b_pending_fetch_does_not_block_other_creates() {
    use std::time::{Duration, Instant};
    let repo = TestRepo::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/silent.git", listener.local_addr().unwrap());
    run_git(&repo.path, &["remote", "add", "origin", &url]).unwrap();
    run_git(&repo.path, &["config", "http.proxy", ""]).unwrap();
    let (svc, sink, projects, db) = services(Arc::new(NoopRuntime));
    SettingsService::new(db, sink)
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{"refresh_local_base":true}}))
                .unwrap(),
        )
        .unwrap();
    let project = projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let folder = ac_core::testing::temp_dir();
    let other = projects
        .add(AddProjectInput {
            path: folder.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    std::thread::scope(|scope| {
        let svc = &svc;
        let fetching = scope.spawn(move || {
            svc.create(CreateSessionInput {
                project_id: project.id,
                base_ref: Some("main".into()),
                ..Default::default()
            })
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        let connection = loop {
            match listener.accept() {
                Ok((connection, _)) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        Instant::now() < deadline,
                        "Git did not reach the test remote"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("{error}"),
            }
        };
        let (send, receive) = std::sync::mpsc::channel();
        scope.spawn(move || {
            send.send(svc.create(CreateSessionInput {
                project_id: other.id,
                ..Default::default()
            }))
            .unwrap()
        });
        let result = receive.recv_timeout(Duration::from_secs(3));
        drop(connection);
        drop(listener);
        fetching.join().unwrap().unwrap();
        result
            .expect("another create was blocked by the fetch")
            .unwrap();
    });
}

fn folder_with(
    runtime: Arc<dyn SessionRuntime>,
) -> (
    ac_core::testing::TestDir,
    Arc<SessionService>,
    Arc<RecordingSink>,
    Project,
    Arc<Db>,
) {
    let dir = ac_core::testing::temp_dir();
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

// S-CH-1
#[test]
fn transcript_page_newest_and_walk_to_start() {
    let (_dir, svc, _, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    assert!(svc
        .transcript_page(&s.id, None, 2)
        .unwrap()
        .items
        .is_empty());
    for n in 1..=5 {
        svc.append_event(
            &s.id,
            AgentEvent::Notice {
                text: n.to_string(),
            },
        )
        .unwrap();
    }
    let newest = svc.transcript_page(&s.id, None, 2).unwrap();
    assert_eq!(
        newest.items.iter().map(|i| i.seq).collect::<Vec<_>>(),
        vec![4, 5]
    );
    assert!(newest.has_more);
    let older = svc
        .transcript_page(&s.id, Some(newest.items[0].seq), 2)
        .unwrap();
    assert_eq!(
        older.items.iter().map(|i| i.seq).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert!(older.has_more);
    let first = svc
        .transcript_page(&s.id, Some(older.items[0].seq), 2)
        .unwrap();
    assert_eq!(
        first.items.iter().map(|i| i.seq).collect::<Vec<_>>(),
        vec![1]
    );
    assert!(!first.has_more);
    let end = svc.transcript_page(&s.id, Some(1), 2).unwrap();
    assert!(end.items.is_empty());
    assert!(!end.has_more);
    // Paging is read-only; opening the five-row transcript marks it read.
    assert!(svc.get(&s.id).unwrap().unread);
    assert_eq!(svc.open(&s.id, 0).unwrap().items.len(), 5);
    assert!(!svc.get(&s.id).unwrap().unread);
    assert!(matches!(
        svc.transcript_page("missing", None, 2),
        Err(CoreError::NotFound(_))
    ));
    let json = serde_json::to_value(&newest).unwrap();
    assert_eq!(json["has_more"], true);
    assert_eq!(json["items"][0]["seq"], 4);
    assert_eq!(
        json["items"][0]["event"],
        serde_json::json!({"type":"notice", "text":"4"})
    );
}

// S-CH-1
#[test]
fn transcript_page_limit_clamp_and_session_isolation() {
    let (_dir, svc, _, p, db) = folder_with(Arc::new(NoopRuntime));
    let input = || CreateSessionInput {
        project_id: p.id.clone(),
        ..Default::default()
    };
    let s = svc.create(input()).unwrap();
    let other = svc.create(input()).unwrap();
    svc.append_event(
        &other.id,
        AgentEvent::Notice {
            text: "other".into(),
        },
    )
    .unwrap();
    for n in 1..=1001 {
        svc.append_event(
            &s.id,
            AgentEvent::Notice {
                text: n.to_string(),
            },
        )
        .unwrap();
    }
    for (limit, expected) in [
        (0, 200),
        (1, 1),
        (1000, 1000),
        (1001, 1000),
        (u32::MAX, 1000),
    ] {
        let page = svc.transcript_page(&s.id, None, limit).unwrap();
        assert_eq!(page.items.len(), expected);
        assert_eq!(page.items.last().unwrap().seq, 1001);
        assert!(page.has_more);
    }
    let page = svc.transcript_page(&s.id, Some(1001), 1000).unwrap();
    assert_eq!(page.items.len(), 1000);
    assert!(!page.has_more);
    assert_eq!(
        svc.transcript_page(&other.id, None, 1000)
            .unwrap()
            .items
            .len(),
        1
    );
    let conn = db.conn();
    let plan: String = conn.query_row(
        "EXPLAIN QUERY PLAN SELECT seq, at, event_json FROM transcript WHERE session_id = ?1 AND seq < ?2 ORDER BY seq DESC LIMIT ?3",
        rusqlite::params![s.id, 1001, 1001], |row| row.get(3),
    ).unwrap();
    assert!(
        plan.contains("INDEX") && plan.contains("session_id=? AND seq<?"),
        "{plan}"
    );
    assert!(!plan.contains("TEMP B-TREE"), "{plan}");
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
            local_branch: None,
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
            local_branch: None,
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

/// `origin` is a bare repository in the same TempDir, and `origin/feature` exists only as a remote-tracking branch at
/// `main`'s commit: no local `feature`. Nothing is fetched.
fn with_remote_feature(r: &TestRepo) {
    let remote = r.dir.path().join("remote.git");
    run_git(r.dir.path(), &["init", "--bare", remote.to_str().unwrap()]).unwrap();
    run_git(
        &r.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    run_git(
        &r.path,
        &["update-ref", "refs/remotes/origin/feature", "main"],
    )
    .unwrap();
}

/// A session created on `branch` only, in the project of `p`.
fn create_on(svc: &SessionService, p: &Project, branch: &str) -> Session {
    svc.create(CreateSessionInput {
        project_id: p.id.clone(),
        branch: Some(branch.into()),
        ..Default::default()
    })
    .unwrap()
}

// S-CW-10: picking `origin/feature` makes the local branch `feature` that tracks it, never a detached HEAD, and the
// folder is named after `feature`, not nested under the remote's name
#[test]
fn create_on_a_remote_only_branch_makes_a_local_branch_that_tracks_it() {
    let r = TestRepo::new();
    with_remote_feature(&r);
    let (svc, _, p) = core_with(&r);
    let s = create_on(&svc, &p, "origin/feature");
    let dir = Path::new(&s.cwd);
    let git = |args: &[&str]| run_git(dir, args).unwrap().trim().to_owned();
    assert_eq!(git(&["rev-parse", "--abbrev-ref", "HEAD"]), "feature");
    assert_eq!(dir.parent().unwrap().file_name().unwrap(), "repo");
    assert_eq!(dir.file_name().unwrap(), "feature");
    assert_eq!(
        git(&["rev-parse", "--abbrev-ref", "feature@{upstream}"]),
        "origin/feature"
    );
    assert_eq!(s.worktree.as_ref().unwrap().branch, "feature");
}

// S-CW-10: the agent's commits on a remote pick are on the local branch, so they survive the delete
#[test]
fn commits_on_a_remote_pick_survive_delete() {
    let r = TestRepo::new();
    with_remote_feature(&r);
    let (svc, _, p) = core_with(&r);
    let s = create_on(&svc, &p, "origin/feature");
    let dir = Path::new(&s.cwd);
    std::fs::write(dir.join("work.txt"), "agent work").unwrap();
    run_git(dir, &["add", "work.txt"]).unwrap();
    run_git(dir, &["commit", "-m", "agent work"]).unwrap();
    let commit = run_git(dir, &["rev-parse", "HEAD"]).unwrap();
    // not merged into its upstream: the branch is kept
    assert!(!svc.delete(&s.id, true).unwrap());
    assert_eq!(
        run_git(&r.path, &["rev-parse", "--verify", "refs/heads/feature"]).ok(),
        Some(commit)
    );
}

// S-CW-10: the plan of a remote-only branch names the local branch Create works on; New branch takes a name that is
// neither local nor on a remote
#[test]
fn branch_plan_of_a_remote_only_branch_names_its_local_branch() {
    let r = TestRepo::new();
    with_remote_feature(&r);
    let (svc, _, p) = core_with(&r);
    assert_eq!(
        plan(&svc, &p, None, Some("origin/feature")),
        Some(BranchPlan {
            branch: "origin/feature".into(),
            exists: true,
            checked_out_at: None,
            free_name: "feature-2".into(),
            local_branch: Some("feature".into()),
        })
    );
    run_git(
        &r.path,
        &["update-ref", "refs/remotes/origin/feature-2", "main"],
    )
    .unwrap();
    assert_eq!(
        plan(&svc, &p, None, Some("origin/feature"))
            .unwrap()
            .free_name,
        "feature-3"
    );
}

// S-SB-7: a delete never drops commits that are on no branch
#[test]
fn delete_refuses_commits_that_are_on_no_branch() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let dir = Path::new(&s.cwd);
    run_git(dir, &["switch", "--detach"]).unwrap();
    std::fs::write(dir.join("loose.txt"), "on no branch").unwrap();
    run_git(dir, &["add", "loose.txt"]).unwrap();
    run_git(dir, &["commit", "-m", "on no branch"]).unwrap();
    let error = svc.delete(&s.id, false).unwrap_err();
    assert_eq!(
        error.code(),
        ErrorCode::WorktreeCommitsOnNoBranch,
        "{error}"
    );
    assert!(dir.join("loose.txt").exists());
    assert!(svc.get(&s.id).is_ok());
    // once the commits are on a branch the delete goes ahead
    run_git(dir, &["switch", "-c", "keep-it"]).unwrap();
    svc.delete(&s.id, false).unwrap();
    assert!(!dir.exists());
    assert!(run_git(&r.path, &["rev-parse", "--verify", "refs/heads/keep-it"]).is_ok());
}

// S-SB-7: a row written before remote picks made local branches names `origin/feature`; its delete never says the
// branch was kept, since there is no local branch to keep
#[test]
fn a_branch_that_is_not_local_is_never_reported_as_kept() {
    let r = TestRepo::new();
    with_remote_feature(&r);
    let (svc, _, projects, db) = services(Arc::new(NoopRuntime));
    let p = projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let dir = Path::new(&s.cwd);
    run_git(dir, &["switch", "--detach", "origin/feature"]).unwrap();
    db.conn()
        .execute(
            "UPDATE worktrees SET branch='origin/feature' WHERE id=?1",
            [&s.worktree.as_ref().unwrap().id],
        )
        .unwrap();
    assert!(svc.delete(&s.id, true).unwrap());
    assert!(!dir.exists());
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

// S-SB-7: the dialog lists a dirty worktree's changes (the first 20, with the total) and the refusal names the first
// files
#[test]
fn delete_preview_and_the_dirty_refusal_name_the_files() {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let cwd = Path::new(&s.cwd);
    for i in 0..25 {
        std::fs::write(cwd.join(format!("f{i:02}.txt")), "new").unwrap();
    }
    std::fs::write(cwd.join("README.md"), "edited").unwrap();

    let preview = svc.delete_preview(&s.id).unwrap();
    assert_eq!(preview.uncommitted.len(), 20, "{preview:?}");
    assert_eq!(preview.uncommitted_total, 26, "{preview:?}");
    assert!(
        preview.uncommitted.contains(&"README.md".to_string()),
        "{preview:?}"
    );
    assert!(
        preview.uncommitted.contains(&"f00.txt".to_string()),
        "{preview:?}"
    );

    let error = svc.delete(&s.id, false).unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorktreeDirty, "{error}");
    let text = error.to_string();
    assert!(text.contains("f00.txt"), "{text}");
    assert!(text.contains("(+21)"), "{text}");
    assert!(svc.get(&s.id).is_ok());
    assert!(cwd.join("f24.txt").exists());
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
    assert!(!svc.delete(&s.id, true).unwrap());
    assert!(!std::path::Path::new(&s.cwd).exists());
    assert!(svc.list().unwrap().is_empty());
    assert!(sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::SessionRemoved { .. })));
}

// S-VM-10
#[test]
fn legacy_remote_host_id_does_not_redirect_a_local_worktree() {
    let repo = TestRepo::new();
    let (sessions, _, projects, db) = services(Arc::new(NoopRuntime));
    let project = projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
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
    let hosts = HostService::new(db.clone());
    let host = hosts.add_ssh("unused-fixture").unwrap();
    db.conn()
        .execute(
            "UPDATE sessions SET host_id = ?2 WHERE id = ?1",
            [&session.id, &host.id],
        )
        .unwrap();
    assert!(matches!(
        sessions.git_context(&session.id).unwrap().0,
        ac_core::git::Runner::Local
    ));
    assert_eq!(
        sessions.worktree_path(&session.id).unwrap(),
        Path::new(&session.cwd)
    );
    sessions.delete(&session.id, false).unwrap();
    assert!(!Path::new(&session.cwd).exists());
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
    assert_eq!(svc.open(&s.id, 0).unwrap().items.len(), 1);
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
    svc.open(&s.id, 0).unwrap();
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

// S-NT-1
#[test]
fn a_terminal_ring_is_told_to_the_sink_for_every_session_and_a_bell_alone_tells_it_nothing() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    let rings = || {
        sink.events()
            .into_iter()
            .filter_map(|e| match e {
                CoreEvent::TerminalBell(session) => Some(session),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // Any BEL turns the session unread, as it always did, and says nothing to the notifier.
    svc.bell(&s.id);
    assert!(svc.get(&s.id).unwrap().unread);
    assert!(rings().is_empty());
    // A ring is told with the session as stored, and for the open session too: only the notifier knows whether the
    // window has the focus, and an open session in a window that lost it must toast.
    svc.open(&s.id, 0).unwrap();
    svc.ring(&s.id);
    let heard = rings();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].id, s.id);
    assert!(!heard[0].unread);
    svc.set_focused(None);
    svc.ring(&s.id);
    assert_eq!(rings().len(), 2);
}

/// The `SessionChanged` events for `id` the sink got after the first `from`.
fn changes_of(sink: &RecordingSink, id: &str, from: usize) -> Vec<Session> {
    sink.events()
        .into_iter()
        .skip(from)
        .filter_map(|e| match e {
            CoreEvent::SessionChanged(session) if session.id == id => Some(session),
            _ => None,
        })
        .collect()
}

// S-NT-1: the window in the background, minimised or in the tray is away. The open session's finished turn is unread
// then (so it toasts), and turns read when the window has the focus again.
#[test]
fn the_open_session_turns_unread_while_the_window_is_away() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    svc.open(&s.id, 0).unwrap();
    svc.set_state_input(&s.id, StateInput::UserSent).unwrap();
    svc.set_window_focused(false);
    let done = || AgentEvent::TurnCompleted {
        duration_ms: None,
        input_tokens: None,
        output_tokens: None,
        cost_usd: None,
    };
    svc.append_event(&s.id, done()).unwrap();
    let away = svc.get(&s.id).unwrap();
    assert_eq!(away.state, SessionState::WaitingInput);
    assert!(
        away.unread,
        "a turn that ended while the window was away is unread"
    );

    let before = sink.events().len();
    svc.set_window_focused(true);
    assert!(!svc.get(&s.id).unwrap().unread);
    let told = changes_of(&sink, &s.id, before);
    assert_eq!(told.len(), 1, "the session turned read is announced once");
    assert!(!told[0].unread);

    // Back on screen, the open session stays read as before, and focusing a window with nothing unread says nothing.
    svc.set_state_input(&s.id, StateInput::UserSent).unwrap();
    svc.append_event(&s.id, done()).unwrap();
    assert!(!svc.get(&s.id).unwrap().unread);
    let before = sink.events().len();
    svc.set_window_focused(true);
    assert!(changes_of(&sink, &s.id, before).is_empty());
    // A session that is not open stays unread when the window comes back.
    svc.set_focused(None);
    svc.set_window_focused(false);
    svc.append_event(&s.id, AgentEvent::Notice { text: "x".into() })
        .unwrap();
    svc.set_window_focused(true);
    assert!(svc.get(&s.id).unwrap().unread);
}

// S-NT-1
#[test]
fn a_bell_in_the_open_session_counts_while_the_window_is_away() {
    let (_dir, svc, sink, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    svc.open(&s.id, 0).unwrap();
    // On screen in a focused window, a bell is seen.
    svc.bell(&s.id);
    assert!(!svc.get(&s.id).unwrap().unread);
    svc.set_window_focused(false);
    let before = sink.events().len();
    svc.bell(&s.id);
    assert!(svc.get(&s.id).unwrap().unread);
    let told = changes_of(&sink, &s.id, before);
    assert_eq!(told.len(), 1);
    assert!(told[0].unread);
    svc.set_window_focused(true);
    assert!(!svc.get(&s.id).unwrap().unread);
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
    assert!(svc.open(&s.id, 0).unwrap().items.is_empty());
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
    assert!(svc.open("missing", 0).is_err());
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
        svc.open(&s.id, 0)
            .unwrap()
            .items
            .iter()
            .map(|it| it.seq)
            .collect::<Vec<_>>(),
        (1..=12).collect::<Vec<_>>()
    );
}

// S-SE-7: the last explicit read is stable while more transcript items arrive.
#[test]
fn last_seen_seq_tracks_reads_and_focused_appends_not_mark_unread() {
    let (_dir, svc, sink, p, db) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    let append = || {
        svc.append_event(
            &s.id,
            AgentEvent::Notice {
                text: "message".into(),
            },
        )
        .unwrap()
    };
    append();
    let second = append();
    svc.mark_read(&s.id).unwrap();
    let seen = |session: Session| {
        serde_json::to_value(session)
            .unwrap()
            .get("last_seen_seq")
            .cloned()
    };
    assert_eq!(
        seen(svc.get(&s.id).unwrap()),
        Some(serde_json::json!(second.seq))
    );
    let third = append();
    svc.mark_unread(&s.id).unwrap();
    assert_eq!(
        seen(svc.list().unwrap().remove(0)),
        Some(serde_json::json!(second.seq))
    );
    svc.open(&s.id, 0).unwrap();
    assert_eq!(
        seen(svc.get(&s.id).unwrap()),
        Some(serde_json::json!(third.seq))
    );
    let fourth = append(); // a focused append is seen as it arrives, like seen_seq: the line agrees with the unread dot
    assert_eq!(
        seen(svc.get(&s.id).unwrap()),
        Some(serde_json::json!(fourth.seq))
    );
    svc.mark_read(&s.id).unwrap();
    assert_eq!(
        seen(svc.get(&s.id).unwrap()),
        Some(serde_json::json!(fourth.seq))
    );
    assert!(
        matches!(sink.events().last(), Some(CoreEvent::SessionChanged(session))
        if seen(session.clone()) == Some(serde_json::json!(fourth.seq)))
    );
    let stored: Option<i64> = db
        .conn()
        .query_row(
            "SELECT last_seen_seq FROM sessions WHERE id = ?1",
            [&s.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, Some(fourth.seq));
}

// S-SE-7: no transcript means no read boundary, including manual unread/read.
#[test]
fn last_seen_seq_is_null_for_an_empty_transcript() {
    let (_dir, svc, _, p, _) = folder_with(Arc::new(NoopRuntime));
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap();
    svc.mark_unread(&s.id).unwrap();
    svc.mark_read(&s.id).unwrap();
    let value = serde_json::to_value(svc.get(&s.id).unwrap()).unwrap();
    assert_eq!(value.get("last_seen_seq"), Some(&serde_json::Value::Null));
}

#[test]
fn core_open_wires_noop_sessions() {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert!(core.sessions.list().unwrap().is_empty());
    assert!(!NoopRuntime.is_running("missing"));
}

fn g2_workflow(core: &Core, project: &Project, value: serde_json::Value) {
    let mut config = project.config.clone();
    config.workflow = serde_json::from_value(value).unwrap();
    core.projects
        .update(
            &project.id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
}

fn g2_core(repo: &TestRepo) -> (Core, Project) {
    let core = Core::open_with_runtime(
        &repo.dir.path().join("data"),
        RecordingSink::new(),
        Arc::new(NoopRuntime),
    )
    .unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    (core, project)
}

// S-SE-5: a branch lock must not leave a row pointing at a successfully removed worktree.
#[test]
fn r8_delete_survives_branch_delete_failure() {
    let repo = TestRepo::new();
    let (svc, _, project) = core_with(&repo);
    let session = svc
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    let w = session.worktree.as_ref().unwrap();
    let lock = repo
        .path
        .join(".git/refs/heads")
        .join(format!("{}.lock", w.branch));
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "locked").unwrap();
    let result = svc.delete(&session.id, true);
    std::fs::remove_file(lock).unwrap();
    assert!(!result.unwrap(), "branch remains, deletion succeeds");
    assert!(svc.get(&session.id).is_err());
    assert!(!Path::new(&session.cwd).exists());
    assert!(list_branches(&repo.path).unwrap().contains(&w.branch));
}

// S-SE-5: a worktree folder the user deleted by hand must not make the session undeletable.
#[test]
fn delete_succeeds_when_the_worktree_folder_is_gone() {
    let repo = TestRepo::new();
    let (svc, _, project) = core_with(&repo);
    let session = svc
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    std::fs::remove_dir_all(&session.cwd).unwrap();
    svc.delete(&session.id, false).unwrap();
    assert!(svc.get(&session.id).is_err());
    let list = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(&repo.path)
        .output()
        .unwrap();
    let list = String::from_utf8_lossy(&list.stdout);
    assert_eq!(list.matches("worktree ").count(), 1, "{list}");
}

/// S-SB-7: a session's worktree holds `notes.txt`; then `break_it` (given the repo and the worktree, answering where the
/// repo is now) makes Git unable to read the worktree. The delete removes only the session: it answers `false`, and
/// the folder, the file and the branch all stay.
fn delete_keeps_the_folder_of_a_broken_worktree(
    break_it: impl FnOnce(&Path, &Path) -> std::path::PathBuf,
) {
    let r = TestRepo::new();
    let (svc, _, p) = core_with(&r);
    let s = svc
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let w = s.worktree.clone().unwrap();
    let cwd = Path::new(&s.cwd);
    std::fs::write(cwd.join("notes.txt"), "keep me").unwrap();
    let repo_now = break_it(&r.path, cwd);

    let preview = svc.delete_preview(&s.id).unwrap();
    assert!(preview.broken, "{preview:?}");
    assert_eq!(preview.local_files, LocalOnlyFiles::default());
    assert!(!svc.delete(&s.id, true).unwrap());
    assert!(svc.get(&s.id).is_err());
    assert_eq!(
        std::fs::read_to_string(cwd.join("notes.txt")).unwrap(),
        "keep me"
    );
    assert!(list_branches(&repo_now).unwrap().contains(&w.branch));
}

// S-SB-7: a repo that was moved or renamed leaves a worktree Git cannot read; Delete still removes the session
#[test]
fn delete_keeps_the_folder_of_a_worktree_whose_repo_was_moved() {
    delete_keeps_the_folder_of_a_broken_worktree(|repo, _| {
        let moved = repo.with_file_name("repo-moved");
        std::fs::rename(repo, &moved).unwrap();
        moved
    });
}

// S-SB-7: the admin entry named by the worktree's `.git` file is gone
#[test]
fn delete_keeps_the_folder_when_the_admin_entry_is_gone() {
    delete_keeps_the_folder_of_a_broken_worktree(|repo, worktree| {
        let link = std::fs::read_to_string(worktree.join(".git")).unwrap();
        let admin = link.trim().strip_prefix("gitdir:").unwrap().trim();
        std::fs::remove_dir_all(admin).unwrap();
        repo.to_path_buf()
    });
}

// S-SB-7: the worktree's `.git` file is gone
#[test]
fn delete_keeps_the_folder_when_its_git_file_is_gone() {
    delete_keeps_the_folder_of_a_broken_worktree(|repo, worktree| {
        std::fs::remove_file(worktree.join(".git")).unwrap();
        repo.to_path_buf()
    });
}

// S-SE-5 / S-SE-13: manual and cleanup deletion preserve the source behind an ignored junction.
#[cfg(windows)]
#[test]
fn r8_delete_and_cleanup_preserve_linked_source() {
    let repo = TestRepo::new();
    repo.commit_file(".gitignore", "node_modules/\n");
    let (core, project) = g2_core(&repo);
    let source = repo.path.join("node_modules/shared");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("value"), "keep").unwrap();
    g2_workflow(
        &core,
        &project,
        serde_json::json!({"linked_paths":["node_modules/shared"]}),
    );
    core.settings
        .set(
            serde_json::from_value(
                serde_json::json!({"cleanup":{"unchanged":true,"keep_when":"uncommitted"}}),
            )
            .unwrap(),
        )
        .unwrap();
    for cleanup in [false, true] {
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                ..Default::default()
            })
            .unwrap();
        let link = Path::new(&session.cwd).join("node_modules/shared");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        // A junction the agent made itself (not a linked path), pointing at the main repo root.
        let stray = Path::new(&session.cwd).join("node_modules/main-repo");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(stray.to_string_lossy().replace('/', "\\"))
            .arg(repo.path.to_string_lossy().replace('/', "\\"))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        if cleanup {
            // `unchanged` waits a day after the last activity (S-SE-13), so age the row like the cleanup unit tests do.
            core.db
                .conn()
                .execute(
                    "UPDATE sessions SET state='sleeping', updated_at='2000-01-01T00:00:00Z' WHERE id=?1",
                    [&session.id],
                )
                .unwrap();
            let run = ac_core::cleanup::run(
                &core,
                ac_core::cleanup::Trigger::Manual,
                Some(vec![session.id.clone()]),
            )
            .unwrap();
            assert!(run.errors.is_empty(), "{:?}", run.errors);
            assert_eq!(run.removed.len(), 1);
        } else {
            core.sessions.delete(&session.id, false).unwrap();
        }
        assert!(
            repo.path.join(".gitignore").exists(),
            "main repo was followed"
        );
        assert!(repo.path.join(".git").exists(), "main repo was followed");
        assert!(!Path::new(&session.cwd).exists());
        assert_eq!(
            std::fs::read_to_string(source.join("value")).unwrap(),
            "keep"
        );
    }
}

/// Writes `text` to `file` (a `/` path) under `root`, with the folders above it.
fn write_in(root: &Path, file: &str, text: &str) {
    let path = root.join(file.split('/').collect::<std::path::PathBuf>());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// S-SB-7 fixture: the repo ignores `.env*`, `*.db`, `node_modules/` and `target/`; the main checkout's `.env` is "A"
/// and a linked path, so a new worktree gets a copy of it.
fn with_local_files(r: &TestRepo) -> (Core, Project) {
    r.commit_file(".gitignore", ".env*\n*.db\nnode_modules/\ntarget/\n");
    std::fs::write(r.path.join(".env"), "A").unwrap();
    let (core, p) = g2_core(r);
    g2_workflow(&core, &p, serde_json::json!({"linked_paths":[".env"]}));
    (core, p)
}

/// A new session of `p` with the `.env` copy edited, a local database, and rebuild output in its worktree.
fn with_edited_env(core: &Core, p: &Project) -> Session {
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let cwd = Path::new(&s.cwd);
    assert_eq!(std::fs::read_to_string(cwd.join(".env")).unwrap(), "A");
    std::fs::write(cwd.join(".env"), "B").unwrap();
    write_in(cwd, "local.db", "rows");
    write_in(cwd, "node_modules/x/index.js", "rebuilt");
    write_in(cwd, "target/debug/a", "rebuilt");
    s
}

// S-SB-7: the dialog's list holds the edited `.env` copy and the local database, never rebuild output; a delete without
// the tick is refused and touches nothing
#[test]
fn delete_lists_local_only_files_and_refuses_without_the_tick() {
    let r = TestRepo::new();
    let (core, p) = with_local_files(&r);
    let s = with_edited_env(&core, &p);
    let cwd = Path::new(&s.cwd);
    assert_eq!(
        core.sessions.delete_preview(&s.id).unwrap().local_files,
        LocalOnlyFiles {
            paths: vec![".env".into(), "local.db".into()],
            total: 2,
            complete: true,
        }
    );
    let error = core.sessions.delete(&s.id, false).unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorktreeHasLocalFiles, "{error}");
    assert!(core.sessions.get(&s.id).is_ok());
    assert_eq!(std::fs::read_to_string(cwd.join(".env")).unwrap(), "B");
    assert!(cwd.join("local.db").exists());
}

// S-SB-7: the delete goes on only with the list the user saw, read again once the agent stopped
#[test]
fn a_confirmed_delete_removes_them_and_a_changed_list_is_refused() {
    let r = TestRepo::new();
    let (core, p) = with_local_files(&r);
    let s = with_edited_env(&core, &p);
    let cwd = Path::new(&s.cwd);
    let shown = core.sessions.delete_preview(&s.id).unwrap().local_files;
    write_in(cwd, "other.db", "more rows");
    let error = core
        .sessions
        .delete_with_local_files(&s.id, false, &shown)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorktreeHasLocalFiles, "{error}");
    assert!(core.sessions.get(&s.id).is_ok());
    for file in [".env", "local.db", "other.db"] {
        assert!(cwd.join(file).exists(), "{file}");
    }
    let fresh = core.sessions.delete_preview(&s.id).unwrap().local_files;
    assert_eq!(fresh.total, 3);
    core.sessions
        .delete_with_local_files(&s.id, false, &fresh)
        .unwrap();
    assert!(core.sessions.get(&s.id).is_err());
    assert!(!cwd.exists());
    assert_eq!(std::fs::read_to_string(r.path.join(".env")).unwrap(), "A");
}

// S-SB-7: an unedited linked copy is the main checkout's bytes and rebuild output comes back with a build: neither is
// listed, and the delete needs no tick
#[test]
fn an_unedited_linked_copy_and_rebuild_output_are_not_listed() {
    let r = TestRepo::new();
    let (core, p) = with_local_files(&r);
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let cwd = Path::new(&s.cwd);
    write_in(cwd, "node_modules/x/index.js", "rebuilt");
    write_in(cwd, "target/debug/a", "rebuilt");
    assert_eq!(
        core.sessions.delete_preview(&s.id).unwrap().local_files,
        LocalOnlyFiles {
            paths: vec![],
            total: 0,
            complete: true,
        }
    );
    core.sessions.delete(&s.id, false).unwrap();
    assert!(!cwd.exists());
}

// S-SB-7: a linked folder is a junction; removal only unlinks it, so it is never listed
#[cfg(windows)]
#[test]
fn a_linked_folder_is_never_listed() {
    let r = TestRepo::new();
    r.commit_file(".gitignore", "shared\n");
    let (core, p) = g2_core(&r);
    write_in(&r.path, "shared/value", "keep");
    g2_workflow(&core, &p, serde_json::json!({"linked_paths":["shared"]}));
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            ..Default::default()
        })
        .unwrap();
    let link = Path::new(&s.cwd).join("shared");
    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(
        core.sessions
            .delete_preview(&s.id)
            .unwrap()
            .local_files
            .total,
        0
    );
    core.sessions.delete(&s.id, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path.join("shared/value")).unwrap(),
        "keep"
    );
}

// S-SE-13: cleanup keeps its own rule; keeping only uncommitted work still removes a worktree with local-only files
#[test]
fn cleanup_keeping_only_uncommitted_still_removes_ignored_files() {
    let r = TestRepo::new();
    let (core, p) = with_local_files(&r);
    core.settings
        .set(
            serde_json::from_value(
                serde_json::json!({"cleanup":{"unchanged":true,"keep_when":"uncommitted"}}),
            )
            .unwrap(),
        )
        .unwrap();
    let s = with_edited_env(&core, &p);
    // `unchanged` waits a day after the last activity (S-SE-13)
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET state='sleeping', updated_at='2000-01-01T00:00:00Z' WHERE id=?1",
            [&s.id],
        )
        .unwrap();
    let run = ac_core::cleanup::run(
        &core,
        ac_core::cleanup::Trigger::Manual,
        Some(vec![s.id.clone()]),
    )
    .unwrap();
    assert!(run.errors.is_empty(), "{:?}", run.errors);
    assert_eq!(run.removed.len(), 1);
    assert!(!Path::new(&s.cwd).exists());
}

// S-SE-5
#[test]
fn g2_root_base_defaults_and_overrides() {
    let r = TestRepo::new();
    let (core, p) = g2_core(&r);
    let global = r.dir.path().join("global");
    let local = r.dir.path().join("local");
    for (i, root, nest, base) in [
        (0, None, true, "main"),
        (1, None, false, "main"),
        (2, Some(&local), true, "develop"),
        (3, Some(&local), false, "main"),
    ] {
        core.settings
            .set(
                serde_json::from_value(
                    serde_json::json!({"worktree_root":global,"worktree":{"nest_by_project":nest}}),
                )
                .unwrap(),
            )
            .unwrap();
        g2_workflow(
            &core,
            &p,
            serde_json::json!({"worktree_root":root,"base_ref":"develop"}),
        );
        let s = core
            .sessions
            .create(CreateSessionInput {
                project_id: p.id.clone(),
                name: Some(format!("case{i}")),
                base_ref: if i == 2 { None } else { Some("main".into()) },
                ..Default::default()
            })
            .unwrap();
        let parent = root.unwrap_or(&global);
        let parent = if nest {
            parent.join("repo")
        } else {
            parent.clone()
        };
        assert_eq!(Path::new(&s.cwd), parent.join(format!("case{i}")));
        assert_eq!(s.worktree.unwrap().base_ref, base);
    }
    g2_workflow(&core, &p, serde_json::json!({"base_ref":"missing-g2"}));
    let error = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id,
            ..Default::default()
        })
        .unwrap_err();
    assert!(matches!(
        error,
        CoreError::Coded {
            code: ErrorCode::BaseRefMissing,
            detail,
        } if detail.contains("missing-g2")
    ));
}

// S-SE-5: relative project roots resolve from the repository, including its parent.
#[test]
fn g2_relative_project_root_is_absolute() {
    let r = TestRepo::new();
    let (core, p) = g2_core(&r);
    g2_workflow(&core, &p, serde_json::json!({"worktree_root":" ../wt "}));
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id,
            name: Some("relative-root".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(Path::new(&session.cwd).is_absolute());
    assert_eq!(
        Path::new(&session.cwd).canonicalize().unwrap(),
        r.dir
            .path()
            .join("wt/repo/relative-root")
            .canonicalize()
            .unwrap()
    );
}

// S-SE-5: refresh reaches create and advances a base not checked out anywhere.
#[test]
fn g2_create_refreshes_unoccupied_base() {
    g2_create_refresh_fixture(false);
}

// S-SE-5: same create-level regression with sandbox-safe bundle transport.
#[test]
fn g2_create_refresh_bundle_unoccupied_base() {
    g2_create_refresh_fixture(true);
}

fn g2_create_refresh_fixture(bundle: bool) {
    let r = TestRepo::new();
    let remote = r.dir.path().join(if bundle {
        "remote.bundle"
    } else {
        "remote.git"
    });
    if !bundle {
        run_git(r.dir.path(), &["init", "--bare", remote.to_str().unwrap()]).unwrap();
    }
    run_git(
        &r.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    let publish = || {
        let args = if bundle {
            vec!["bundle", "create", remote.to_str().unwrap(), "main"]
        } else {
            vec!["push", "origin", "main"]
        };
        run_git(&r.path, &args).unwrap();
    };
    publish();
    let local = r.dir.path().join("local");
    std::fs::create_dir(&local).unwrap();
    run_git(&local, &["init", "-b", "scratch"]).unwrap();
    run_git(
        &local,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    run_git(&local, &["fetch", "origin", "main:main"]).unwrap();
    run_git(&local, &["checkout", "--detach", "main"]).unwrap();
    r.commit_file("new.txt", "newer remote commit");
    publish();
    let (core, _) = g2_core(&r);
    let project = core
        .projects
        .add(AddProjectInput {
            path: local.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({
                "worktree":{"refresh_local_base":true}
            }))
            .unwrap(),
        )
        .unwrap();
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            base_ref: Some("main".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        run_git(Path::new(&session.cwd), &["rev-parse", "HEAD"]).unwrap(),
        run_git(&r.path, &["rev-parse", "HEAD"]).unwrap()
    );
}

// S-SE-5: a refused deletion must have no archive-script side effects.
#[cfg(windows)]
#[test]
fn g2_dirty_delete_does_not_run_archive() {
    let r = TestRepo::new();
    let (core, p) = g2_core(&r);
    let marker = r.path.join("archived");
    // First prove this script actually runs in this environment on a clean deletion.
    g2_workflow(
        &core,
        &p,
        serde_json::json!({"archive_script":
        "[IO.File]::WriteAllText((Join-Path $env:AC_ROOT_PATH 'archived'), 'ran')"}),
    );
    let create = |name: &str| {
        core.sessions
            .create(CreateSessionInput {
                project_id: p.id.clone(),
                name: Some(name.into()),
                ..Default::default()
            })
            .unwrap()
    };
    let clean = create("clean-archive");
    core.sessions.delete(&clean.id, false).unwrap();
    assert!(marker.exists(), "archive fixture must run");
    std::fs::remove_file(&marker).unwrap();
    for (name, staged) in [("dirty-archive", false), ("staged-archive", true)] {
        let dirty = create(name);
        std::fs::write(Path::new(&dirty.cwd).join("README.md"), "dirty").unwrap();
        if staged {
            run_git(Path::new(&dirty.cwd), &["add", "README.md"]).unwrap();
        }
        assert!(core.sessions.delete(&dirty.id, false).is_err());
        assert!(!marker.exists(), "refused delete ran archive");
        assert!(core.sessions.get(&dirty.id).is_ok());
    }
}

// S-SE-5
#[test]
fn g2_model_and_effort_defaults_are_saved_per_agent() {
    let r = TestRepo::new();
    let (core, p) = g2_core(&r);
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({"worktree":{
        "default_model":{"claude":"claude-choice","codex":"codex-choice"},
        "default_effort":{"claude":"high","codex":"low"}}}))
            .unwrap(),
        )
        .unwrap();
    for (agent, model, effort) in [
        (AgentKind::Claude, Some("claude-choice"), Some("high")),
        (AgentKind::Codex, Some("codex-choice"), Some("low")),
        (AgentKind::Blank, None, None),
    ] {
        let s = core
            .sessions
            .create(CreateSessionInput {
                project_id: p.id.clone(),
                agent,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(s.model.as_deref(), model);
        assert_eq!(s.effort.as_deref(), effort);
        assert_eq!(core.sessions.get(&s.id).unwrap().model, s.model);
    }
}

// S-SE-5 / S-GL-13
#[cfg(windows)]
#[test]
fn stderr_is_private_on_waited_setup_exit() {
    let repo = TestRepo::new();
    let (core, project) = g2_core(&repo);
    g2_workflow(
        &core,
        &project,
        serde_json::json!({
            "setup_script": "[Console]::Error.WriteLine('sk-test-SECRET-123'); exit 1",
            "wait_for_setup": true
        }),
    );
    let error = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap_err();
    let detail = error.to_string();
    let ipc = ac_core::error::ipc_error(&error);
    let session = core.sessions.list().unwrap().pop().unwrap();
    let rows = core.sessions.transcript_tail(&session.id, 100).unwrap();
    let message = rows
        .iter()
        .find_map(|row| match &row.event {
            AgentEvent::Error { message } => Some(message),
            _ => None,
        })
        .unwrap();
    for (surface, value) in [("detail", &detail), ("IPC", &ipc), ("transcript", message)] {
        assert!(
            !value.contains("sk-test-SECRET-123"),
            "setup {surface} leaked stderr"
        );
    }
    assert_eq!(
        error.code(),
        ac_core::error::ErrorCode::WorktreeScriptFailed
    );
    assert_eq!(detail, "setup script failed (exit code 1).");
    assert_eq!(
        ipc,
        "[worktree_script_failed] setup script failed (exit code 1)."
    );
    assert_eq!(message, &detail);
}

// S-SE-5
#[cfg(windows)]
#[test]
fn g2_setup_policy_env_wait_and_background_notice() {
    let r = TestRepo::new();
    let (core, p) = g2_core(&r);
    let script = "if ($env:NoDefaultCurrentDirectoryInExePath -ne '1') { exit 92 }; [IO.File]::WriteAllLines((Join-Path $env:AC_WORKTREE_PATH 'env.txt'), @($env:AC_ROOT_PATH, $env:AC_WORKTREE_PATH, $env:AC_WORKSPACE_NAME)); exit 0";
    for (i, policy, run, expected) in [
        (0, "run_by_default", None, true),
        (1, "skip_by_default", None, false),
        (2, "ask", None, false),
        (3, "ask", Some(true), true),
        (4, "run_by_default", Some(false), false),
        (5, "skip_by_default", Some(true), true),
        (6, "ask", Some(false), false),
        (7, "run_by_default", Some(true), true),
        (8, "skip_by_default", Some(false), false),
    ] {
        g2_workflow(
            &core,
            &p,
            serde_json::json!({"setup_script":script,"setup_policy":policy,"wait_for_setup":true}),
        );
        let mut input = serde_json::to_value(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some(format!("setup{i}")),
            ..Default::default()
        })
        .unwrap();
        input["run_setup"] = serde_json::json!(run);
        let s = core
            .sessions
            .create(serde_json::from_value(input).unwrap())
            .unwrap();
        let file = Path::new(&s.cwd).join("env.txt");
        assert_eq!(file.exists(), expected, "{policy} {run:?}");
        if expected {
            assert_eq!(
                std::fs::read_to_string(file)
                    .unwrap()
                    .lines()
                    .collect::<Vec<_>>(),
                [r.path.to_str().unwrap(), s.cwd.as_str(), s.title.as_str()]
            );
        }
    }
    g2_workflow(
        &core,
        &p,
        serde_json::json!({"setup_script":"exit 7","wait_for_setup":true}),
    );
    let error = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("fail-wait".into()),
            ..Default::default()
        })
        .unwrap_err();
    assert!(error.to_string().contains("setup"));
    assert!(r.dir.path().join(".worktrees/repo/fail-wait/.git").exists());
    for (name, script, notice) in [
        ("bg-fail", "exit 7", "notice.setup_failed"),
        ("bg-ok", "exit 0", "notice.setup_done"),
    ] {
        g2_workflow(&core, &p, serde_json::json!({"setup_script":script}));
        let s = core
            .sessions
            .create(CreateSessionInput {
                project_id: p.id.clone(),
                name: Some(name.into()),
                ..Default::default()
            })
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            if core
                .sessions
                .transcript_tail(&s.id, 100)
                .unwrap()
                .iter()
                .any(|i| matches!(&i.event, AgentEvent::Notice {text} if text == notice))
            {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "missing {notice}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

// S-SE-5
#[cfg(windows)]
#[test]
fn g2_linked_paths_and_archive_before_remove() {
    let r = TestRepo::new();
    // S-SE-5: archive runs only on a clean worktree; managed local paths are ignored.
    r.commit_file(".gitignore", "shared/\n.env\n");
    let (core, p) = g2_core(&r);
    std::fs::create_dir(r.path.join("shared")).unwrap();
    std::fs::write(r.path.join("shared/value"), "one").unwrap();
    std::fs::write(r.path.join(".env"), "original").unwrap();
    g2_workflow(
        &core,
        &p,
        serde_json::json!({"linked_paths":["shared",".env","missing"],
        "archive_script":"if (!(Test-Path $env:AC_WORKTREE_PATH)) { exit 9 }; if ($env:NoDefaultCurrentDirectoryInExePath -ne '1') { exit 92 }; [IO.File]::WriteAllText((Join-Path $env:AC_ROOT_PATH 'archived'), $env:AC_WORKSPACE_NAME); [IO.Directory]::Delete((Join-Path $env:AC_WORKTREE_PATH 'shared')); [IO.File]::Delete((Join-Path $env:AC_WORKTREE_PATH '.env'))"}),
    );
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            name: Some("linked".into()),
            ..Default::default()
        })
        .unwrap();
    let cwd = Path::new(&s.cwd);
    assert_eq!(
        std::fs::read_to_string(cwd.join("shared/value")).unwrap(),
        "one"
    );
    std::fs::write(r.path.join("shared/value"), "two").unwrap();
    assert_eq!(
        std::fs::read_to_string(cwd.join("shared/value")).unwrap(),
        "two"
    );
    std::fs::write(r.path.join(".env"), "new").unwrap();
    assert_eq!(
        std::fs::read_to_string(cwd.join(".env")).unwrap(),
        "original"
    );
    // S-SB-7: the `.env` copy ("original") differs from the main checkout's ("new"), so it is a local-only file the
    // user confirms; the linked folder is a junction and never listed
    let shown = core.sessions.delete_preview(&s.id).unwrap().local_files;
    assert_eq!(shown.paths, [".env"]);
    core.sessions
        .delete_with_local_files(&s.id, false, &shown)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path.join("archived")).unwrap(),
        "linked"
    );
    assert!(r.path.join("shared/value").exists());
    g2_workflow(&core, &p, serde_json::json!({"archive_script":"exit 3"}));
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id,
            name: Some("archive-fail".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(core.sessions.delete(&s.id, false).is_err());
    assert!(Path::new(&s.cwd).exists());
    assert!(core.sessions.get(&s.id).is_ok());
}
