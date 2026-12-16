#![cfg(windows)]

use std::io::{Error, ErrorKind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode, TabKind, TabTarget,
};
use ac_core::pty::{PtyHooks, PtySpec};
use ac_core::sessions::terminal::tab_key;
use ac_core::testing::{temp_dir, TestDir};
use ac_core::Core;

fn setup() -> (TestDir, Arc<Core>, String) {
    let dir = temp_dir();
    let project_dir = dir.path().join("project");
    std::fs::create_dir(&project_dir).unwrap();
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: project_dir.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Blank,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    (dir, Arc::new(core), session.id)
}

fn open(core: &Core, session: &str) -> String {
    let id = core
        .tabs_open(TabTarget {
            session_id: session.into(),
            kind: TabKind::Terminal,
            target: None,
            shell: Some("cmd".into()),
        })
        .unwrap()
        .active
        .unwrap();
    core.term_open(&id, 80, 24, Box::new(|_| true), Box::new(|| {}))
        .unwrap();
    id
}

fn tabs(core: &Core) -> Vec<String> {
    core.tabs_get()
        .unwrap()
        .workspaces
        .into_iter()
        .flat_map(|workspace| workspace.tabs.into_iter().map(|tab| tab.id))
        .collect()
}

fn denied() -> ac_core::CoreError {
    Error::new(ErrorKind::PermissionDenied, "test refused to stop terminal").into()
}

#[test]
fn m33_failed_kill_keeps_retry_route() {
    let (_dir, core, session) = setup();
    let id = open(&core, &session);
    let key = tab_key(&id);
    let pid = core.pty.list()[0].pid;
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    core.pty.probe_forget(
        &key,
        Box::new(move || {
            if count.fetch_add(1, Ordering::Relaxed) == 0 {
                return Err(denied());
            }
            Ok(())
        }),
    );

    assert!(core.tabs_close(std::slice::from_ref(&id)).is_err());
    assert!(
        core.pty.backlog_tail(&key, 0).is_some(),
        "the failed kill lost its PTY slot"
    );
    assert_eq!(tabs(&core).as_slice(), std::slice::from_ref(&id));
    assert_eq!(
        core.pty.list()[0].pid,
        pid,
        "retry must target the original process"
    );
    core.term_write(&id, "echo still here\r").unwrap();
    core.tabs_close(std::slice::from_ref(&id)).unwrap();
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    assert!(tabs(&core).is_empty());
    assert!(core.pty.backlog_tail(&key, 0).is_none());
}

#[test]
fn m33_kill_failure_does_not_block_other_terminal() {
    let (dir, core, session) = setup();
    let a = open(&core, &session);
    let b = open(&core, &session);
    let other = open(&core, &session);
    let b_key = tab_key(&b);
    let other_key = tab_key(&other);
    let (entered, wait_for_kill) = mpsc::channel();
    let (release, wait_for_release) = mpsc::channel();
    core.pty.probe_forget(
        &b_key,
        Box::new(move || {
            entered.send(()).unwrap();
            wait_for_release
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
            Err(denied())
        }),
    );
    let batch = [a.clone(), b.clone()];
    let closing = core.clone();
    let close = std::thread::spawn(move || closing.tabs_close(&batch));
    wait_for_kill.recv_timeout(Duration::from_secs(10)).unwrap();

    let (observed, wait_for_observation) = mpsc::channel();
    let pty = core.pty.clone();
    let current = core.clone();
    let cwd = dir.path().join("project");
    let checked_b = b.clone();
    let check = std::thread::spawn(move || {
        let other_listed = pty.list().iter().any(|info| info.id == other_key);
        let wrote_other = current.term_write(&other, "echo still here\r").is_ok();
        let wrote_closing = current.term_write(&checked_b, "echo too late\r").is_ok();
        let replaced = pty
            .open(
                &b_key,
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd,
                    env: vec![],
                    env_remove: vec![],
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .is_ok();
        observed
            .send((other_listed, wrote_other, wrote_closing, replaced))
            .unwrap();
    });
    let actual = wait_for_observation.recv_timeout(Duration::from_secs(5));
    release.send(()).unwrap();
    let error = close.join().unwrap().unwrap_err();
    check.join().unwrap();

    assert_eq!(
        actual,
        Ok((true, true, false, false)),
        "a paused close must refuse writes and replacement for its own slot only"
    );
    let kept = tabs(&core);
    assert!(!kept.contains(&a), "the stopped tab should close");
    assert!(kept.contains(&b), "the failed tab should remain");
    let expected = format!("[io] m33.closeFailed {}", serde_json::json!([b]));
    assert_eq!(ac_core::error::ipc_error(&error), expected);
}

#[test]
fn m33_failed_db_close_keeps_stopped_tab_for_retry() {
    let (_dir, core, session) = setup();
    let id = open(&core, &session);
    let key = tab_key(&id);
    core.db
        .conn()
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_close BEFORE DELETE ON workspace_tabs
         BEGIN SELECT RAISE(ABORT, 'test refused to delete tab'); END;",
        )
        .unwrap();

    assert!(core.tabs_close(std::slice::from_ref(&id)).is_err());
    assert!(
        core.pty.backlog_tail(&key, 0).is_none(),
        "stop precedes the DB close"
    );
    assert_eq!(tabs(&core).as_slice(), std::slice::from_ref(&id));
    core.db
        .conn()
        .execute_batch("DROP TRIGGER refuse_close")
        .unwrap();
    core.tabs_close(&[id]).unwrap();
    assert!(tabs(&core).is_empty());
}
