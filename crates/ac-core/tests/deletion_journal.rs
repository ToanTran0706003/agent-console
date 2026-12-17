use ac_core::{
    events::RecordingSink, git::run_git, model::*, sessions::runtime::SessionRuntime,
    testing::TestRepo, Core, Result,
};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Arc,
    },
};

#[derive(Default)]
struct Runtime {
    starts: AtomicUsize,
    stops: AtomicUsize,
    running: AtomicBool,
    timeout: AtomicBool,
    edit: std::sync::Mutex<Option<std::path::PathBuf>>,
}
impl SessionRuntime for Runtime {
    fn start(&self, _: &Session) -> Result<()> {
        self.starts.fetch_add(1, SeqCst);
        self.running.store(true, SeqCst);
        Ok(())
    }
    fn stop(&self, _: &str) -> Result<()> {
        self.stops.fetch_add(1, SeqCst);
        if self.timeout.load(SeqCst) {
            return Ok(());
        }
        if let Some(path) = self.edit.lock().unwrap().take() {
            std::fs::write(path, "late edit").unwrap();
        }
        self.running.store(false, SeqCst);
        Ok(())
    }
    fn is_running(&self, _: &str) -> bool {
        self.running.load(SeqCst)
    }
}
fn open(repo: &TestRepo, rt: &Arc<Runtime>) -> Core {
    Core::open_with_runtime(
        &repo.dir.path().join("data"),
        RecordingSink::new(),
        rt.clone(),
    )
    .unwrap()
}
fn fixture(repo: &TestRepo) -> (Core, Arc<Runtime>, Session) {
    let rt = Arc::new(Runtime::default());
    let core = open(repo, &rt);
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            ..Default::default()
        })
        .unwrap();
    rt.start(&s).unwrap();
    (core, rt, s)
}

#[test]
fn m33_delete_refusal_does_not_stop() {
    for reason in ["dirty", "detached", "remote"] {
        let repo = TestRepo::new();
        let (core, rt, s) = fixture(&repo);
        let path = Path::new(&s.cwd);
        match reason {
            "dirty" => std::fs::write(path.join("note.txt"), "unsaved\n").unwrap(),
            "detached" => {
                run_git(path, &["switch", "--detach"]).unwrap();
                run_git(path, &["commit", "--allow-empty", "-m", "unique"]).unwrap();
            }
            _ => {
                core.db
                    .conn()
                    .execute("UPDATE worktrees SET remote_repo_path='/unavailable'", [])
                    .unwrap();
            }
        }
        let result = core.sessions.delete(&s.id, false);
        assert!(result.is_err(), "{reason}");
        let stop_calls = rt.stops.load(SeqCst);
        assert_eq!(stop_calls, 0);
        assert!(rt.is_running(&s.id));
        assert_eq!(core.sessions.get(&s.id).unwrap(), s);
        if reason == "dirty" {
            assert_eq!(
                std::fs::read_to_string(path.join("note.txt")).unwrap(),
                "unsaved\n"
            );
        }
        assert_eq!(
            core.db
                .conn()
                .query_row("SELECT count(*) FROM deletion_journal", [], |r| r
                    .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
}
#[test]
fn m33_delete_cancel_names_loss_and_preserves_work() {
    let repo = TestRepo::new();
    let (core, rt, s) = fixture(&repo);
    let path = Path::new(&s.cwd);
    let exclude = repo.path.join(".git/info/exclude");
    std::fs::write(exclude, "cache.bin\nnew.bin\n").unwrap();
    std::fs::write(path.join("notes.txt"), "unsaved\n").unwrap();
    std::fs::write(path.join("cache.bin"), "local").unwrap();
    core.db
        .conn()
        .execute(
            "INSERT INTO transcript(session_id,seq,at,event_json) VALUES(?1,1,'now','{}')",
            [&s.id],
        )
        .unwrap();
    core.db
        .conn()
        .execute(
            "INSERT INTO queued_messages(id,session_id,position,text) VALUES('q',?1,0,'pending')",
            [&s.id],
        )
        .unwrap();
    let preview = core.sessions.delete_preview(&s.id).unwrap();
    assert!(preview.uncommitted.contains(&"notes.txt".into()));
    assert!(preview.local_files.paths.contains(&"cache.bin".into()));
    assert_eq!(
        std::fs::read_to_string(path.join("notes.txt")).unwrap(),
        "unsaved\n"
    );
    assert_eq!(
        std::fs::read_to_string(path.join("cache.bin")).unwrap(),
        "local"
    );
    assert_eq!(core.sessions.get(&s.id).unwrap(), s);
    assert_eq!(rt.stops.load(SeqCst), 0);
    std::fs::remove_file(path.join("notes.txt")).unwrap();
    let shown = core.sessions.delete_preview(&s.id).unwrap().local_files;
    std::fs::write(path.join("new.bin"), "new").unwrap();
    assert!(core
        .sessions
        .delete_with_local_files(&s.id, false, &shown)
        .is_err());
    assert_eq!(rt.stops.load(SeqCst), 0);
    assert_eq!(core.db.conn().query_row("SELECT event_json,text FROM transcript JOIN queued_messages USING(session_id) WHERE session_id=?1", [&s.id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).unwrap(), ("{}".into(),"pending".into()));
}

fn stage(core: &Core) -> String {
    core.db
        .conn()
        .query_row("SELECT stage FROM deletion_journal", [], |row| row.get(0))
        .unwrap()
}

#[cfg(windows)]
fn lock_tracked_file(session: &Session) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(Path::new(&session.cwd).join("README.md"))
        .unwrap()
}

#[cfg(windows)]
#[test]
fn m33_leftover_failure_keeps_session() {
    let repo = TestRepo::new();
    let (core, _, session) = fixture(&repo);
    core.db
        .conn()
        .execute(
            "INSERT INTO transcript(session_id,seq,at,event_json) VALUES(?1,1,'now','{}')",
            [&session.id],
        )
        .unwrap();
    let locked = lock_tracked_file(&session);

    let error = core.sessions.delete(&session.id, false).unwrap_err();
    assert!(Path::new(&session.cwd).join("README.md").is_file());
    let listed = run_git(&repo.path, &["worktree", "list", "--porcelain"]).unwrap();
    assert_eq!(
        listed
            .lines()
            .filter(|line| line.starts_with("worktree "))
            .count(),
        1
    );
    assert_eq!(core.sessions.get(&session.id).unwrap(), session);
    assert_eq!(stage(&core), "Stopped");
    let (recorded_error, transcript): (String, String) = core.db.conn().query_row(
        "SELECT error, event_json FROM deletion_journal JOIN transcript USING(session_id) WHERE session_id=?1",
        [&session.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).unwrap();
    assert_eq!(transcript, "{}");
    assert_eq!(recorded_error, error.to_string());
    assert_eq!(
        error.code(),
        ac_core::error::ErrorCode::WorktreeCleanupPending
    );
    drop(locked);
}

#[cfg(windows)]
#[test]
fn m33_leftover_retry_after_releasing_file() {
    let repo = TestRepo::new();
    let (core, _, session) = fixture(&repo);
    let locked = lock_tracked_file(&session);
    assert!(core.sessions.delete(&session.id, false).is_err());
    drop(locked);
    core.sessions.delete(&session.id, false).unwrap();
    assert_eq!(stage(&core), "RowsRemoved");
    assert!(!Path::new(&session.cwd).exists());
    assert!(core.sessions.get(&session.id).is_err());
}

#[cfg(windows)]
#[test]
fn m33_leftover_retry_after_manual_cleanup() {
    let repo = TestRepo::new();
    let (core, _, session) = fixture(&repo);
    let locked = lock_tracked_file(&session);
    assert!(core.sessions.delete(&session.id, false).is_err());
    drop(locked);
    std::fs::remove_dir_all(&session.cwd).unwrap();

    core.sessions.delete(&session.id, false).unwrap();
    assert_eq!(stage(&core), "RowsRemoved");
    assert!(core.sessions.get(&session.id).is_err());
}

#[cfg(windows)]
#[test]
fn m33_leftover_replaced_checkout_is_kept() {
    for linked in [false, true] {
        let repo = TestRepo::new();
        let (core, rt, session) = fixture(&repo);
        let locked = lock_tracked_file(&session);
        assert!(core.sessions.delete(&session.id, false).is_err());
        drop(locked);
        let path = Path::new(&session.cwd);
        std::fs::rename(path, path.with_extension("original")).unwrap();
        if linked {
            run_git(
                &repo.path,
                &["worktree", "add", "--detach", &session.cwd, "HEAD"],
            )
            .unwrap();
        } else {
            std::fs::create_dir(path).unwrap();
        }
        std::fs::write(path.join("notes.txt"), "keep").unwrap();
        drop(core);

        let core = open(&repo, &rt);
        let error = core.sessions.delete(&session.id, false).unwrap_err();
        assert_eq!(
            error.code(),
            ac_core::error::ErrorCode::WorktreeCleanupPending
        );
        assert_eq!(stage(&core), "Stopped");
        assert_eq!(
            core.sessions.get(&session.id).unwrap().worktree,
            session.worktree
        );
        assert_eq!(
            std::fs::read_to_string(path.join("notes.txt")).unwrap(),
            "keep"
        );
        assert_eq!(path.join(".git").is_file(), linked);
    }
}

#[cfg(windows)]
#[test]
fn m33_leftover_preview_and_replay_after_restart() {
    use ac_core::error::ErrorCode;

    let repo = TestRepo::new();
    let (core, rt, session) = fixture(&repo);
    let locked = lock_tracked_file(&session);
    assert!(core.sessions.delete(&session.id, false).is_err());
    drop(core);

    let core = open(&repo, &rt);
    let error = core.sessions.delete_preview(&session.id).unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorktreeCleanupPending);
    assert_eq!(error.to_string(), session.cwd);
    assert_eq!(stage(&core), "Stopped");
    assert!(core.sessions.get(&session.id).is_ok());
    drop(locked);
    drop(core);

    let core = open(&repo, &rt);
    assert!(!Path::new(&session.cwd).exists());
    assert_eq!(stage(&core), "RowsRemoved");
    assert!(core.sessions.get(&session.id).is_err());
}

#[cfg(windows)]
#[test]
fn m33_leftover_retry_keeps_a_nested_repository() {
    let repo = TestRepo::new();
    let (core, _, session) = fixture(&repo);
    let locked = lock_tracked_file(&session);
    assert!(core.sessions.delete(&session.id, false).is_err());
    drop(locked);
    let nested = Path::new(&session.cwd).join("nested");
    std::fs::create_dir(&nested).unwrap();
    run_git(&nested, &["init", "--bare"]).unwrap();

    let error = core.sessions.delete(&session.id, false).unwrap_err();
    assert_eq!(
        error.code(),
        ac_core::error::ErrorCode::WorktreeCleanupPending
    );
    assert_eq!(stage(&core), "Stopped");
    assert!(core.sessions.get(&session.id).is_ok());
    assert!(nested.join("HEAD").is_file());
}

#[test]
fn m33_delete_resume_missing_path() {
    for fail in ["FilesRemoved", "RowsRemoved"] {
        let repo = TestRepo::new();
        let (core, rt, s) = fixture(&repo);
        core.db.conn().execute_batch(&format!("CREATE TEMP TRIGGER fault BEFORE UPDATE OF stage ON deletion_journal WHEN NEW.stage='{fail}' BEGIN SELECT RAISE(ABORT,'crash'); END;")).unwrap();
        assert!(core.sessions.delete(&s.id, false).is_err());
        assert!(!Path::new(&s.cwd).exists());
        assert_eq!(
            stage(&core),
            if fail == "FilesRemoved" {
                "Stopped"
            } else {
                "FilesRemoved"
            }
        );
        assert!(core.sessions.get(&s.id).is_ok());
        drop(core);
        let starts = rt.starts.load(SeqCst);
        let core = open(&repo, &rt);
        let session_count: usize = core
            .db
            .conn()
            .query_row("SELECT count(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(session_count, 0);
        assert_eq!(stage(&core), "RowsRemoved");
        assert_eq!(rt.stops.load(SeqCst), 1);
        assert_eq!(rt.starts.load(SeqCst), starts);
    }
}

#[test]
fn m33_delete_fault_before_checked_and_stopped() {
    for (operation, stops) in [("INSERT", 0), ("UPDATE OF stage", 1)] {
        let repo = TestRepo::new();
        let (core, rt, s) = fixture(&repo);
        core.db.conn().execute_batch(&format!("CREATE TEMP TRIGGER fault BEFORE {operation} ON deletion_journal BEGIN SELECT RAISE(ABORT,'crash'); END;")).unwrap();
        assert!(core.sessions.delete(&s.id, false).is_err());
        assert_eq!(rt.stops.load(SeqCst), stops);
        assert!(Path::new(&s.cwd).exists());
        if stops == 1 {
            assert_eq!(stage(&core), "Checked");
            drop(core);
            let core = open(&repo, &rt);
            assert!(core.sessions.get(&s.id).is_ok());
            assert_eq!(rt.stops.load(SeqCst), stops);
            assert!(Path::new(&s.cwd).exists());
        }
    }
}

#[test]
fn m33_delete_replaced_checkout_is_never_removed() {
    let repo = TestRepo::new();
    let (core, rt, s) = fixture(&repo);
    core.db.conn().execute_batch("CREATE TEMP TRIGGER fault BEFORE UPDATE OF stage ON deletion_journal WHEN NEW.stage='FilesRemoved' BEGIN SELECT RAISE(ABORT,'crash'); END;").unwrap();
    assert!(core.sessions.delete(&s.id, false).is_err());
    drop(core);
    run_git(&repo.path, &["worktree", "add", "--detach", &s.cwd, "HEAD"]).unwrap();
    let core = open(&repo, &rt);
    assert!(core.sessions.get(&s.id).is_ok());
    assert!(core.sessions.delete(&s.id, false).is_err());
    assert!(Path::new(&s.cwd).join("README.md").exists());
    assert_eq!(stage(&core), "Stopped");
    assert_eq!(rt.stops.load(SeqCst), 1);
}

#[test]
fn m33_delete_timeout_and_late_edit_keep_session() {
    for timeout in [true, false] {
        let repo = TestRepo::new();
        let (core, rt, s) = fixture(&repo);
        rt.timeout.store(timeout, SeqCst);
        let note = Path::new(&s.cwd).join("late.txt");
        if !timeout {
            *rt.edit.lock().unwrap() = Some(note.clone());
        }
        assert!(core.sessions.delete(&s.id, false).is_err());
        assert_eq!(stage(&core), if timeout { "Checked" } else { "Stopped" });
        let job: String = core
            .db
            .conn()
            .query_row(
                "SELECT id FROM deletion_journal WHERE error IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(core.sessions.get(&s.id).is_ok());
        assert!(Path::new(&s.cwd).exists());
        rt.timeout.store(false, SeqCst);
        if !timeout {
            assert_eq!(std::fs::read_to_string(&note).unwrap(), "late edit");
            std::fs::remove_file(note).unwrap();
        }
        core.sessions.delete(&s.id, false).unwrap();
        assert_eq!(stage(&core), "RowsRemoved");
        assert_eq!(rt.stops.load(SeqCst), if timeout { 2 } else { 1 });
        assert_eq!(
            core.db
                .conn()
                .query_row("SELECT id FROM deletion_journal", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            job
        );
    }
}

#[test]
fn m33_delete_shared_worktree_keeps_other_session_and_files() {
    let repo = TestRepo::new();
    let (core, _, s) = fixture(&repo);
    core.db.conn().execute(
        "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
         SELECT 'other',project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at FROM sessions WHERE id=?1",
        [&s.id],
    ).unwrap();
    let note = Path::new(&s.cwd).join("notes.txt");
    std::fs::write(&note, "shared").unwrap();
    assert!(!core.sessions.delete(&s.id, true).unwrap());
    assert_eq!(core.sessions.get("other").unwrap().worktree, s.worktree);
    assert_eq!(std::fs::read_to_string(note).unwrap(), "shared");
    assert_eq!(stage(&core), "RowsRemoved");
}

#[test]
fn m33_delete_retry_after_restart_stops_again() {
    let repo = TestRepo::new();
    let (core, rt, s) = fixture(&repo);
    let note = Path::new(&s.cwd).join("late.txt");
    *rt.edit.lock().unwrap() = Some(note.clone());
    assert!(core.sessions.delete(&s.id, false).is_err());
    assert_eq!(stage(&core), "Stopped");
    assert_eq!(rt.stops.load(SeqCst), 1);

    std::fs::remove_file(note).unwrap();
    rt.start(&s).unwrap();
    core.sessions.delete(&s.id, false).unwrap();
    assert_eq!(rt.stops.load(SeqCst), 2);
    assert_eq!(stage(&core), "RowsRemoved");
    assert!(core.sessions.get(&s.id).is_err());
    let pending: usize = core
        .db
        .conn()
        .query_row(
            "SELECT count(*) FROM deletion_journal WHERE session_id=?1 AND stage!='RowsRemoved'",
            [&s.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending, 0);
}
