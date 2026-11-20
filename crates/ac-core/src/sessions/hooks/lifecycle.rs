use crate::agents::event::AgentEvent;
use crate::db::{sessions as queries, Db};
use crate::events::{CoreEvent, EventSink};
use crate::ids::now_rfc3339;
use crate::model::{Session, SessionMode, SessionState, TeamRole, TranscriptItem};
use crate::Result;

pub(crate) fn recover_after_restart(
    db: &Db,
    sink: &dyn EventSink,
) -> Result<(Vec<Session>, Vec<String>)> {
    let (changed, resume, notices) = {
        let mut conn = db.conn();
        let mut tx = conn.transaction()?;
        let mut changed = Vec::new();
        let mut resume = Vec::new();
        let mut notices = Vec::new();
        for mut session in queries::list(&tx)? {
            let worker = matches!(session.team, Some(TeamRole::Worker { .. }));
            if !worker
                && session.mode == SessionMode::Chat
                && session.state == SessionState::Working
            {
                resume.push(session.id.clone());
            }
            let state = match (&session.mode, &session.state) {
                (
                    SessionMode::Chat,
                    SessionState::Working | SessionState::NeedsPermission | SessionState::Starting,
                ) => SessionState::Sleeping,
                (
                    SessionMode::Terminal,
                    SessionState::Working
                    | SessionState::NeedsPermission
                    | SessionState::Starting
                    | SessionState::WaitingInput,
                ) => {
                    let owned = session
                        .worktree
                        .as_ref()
                        .map(|worktree| queries::worktree_remote_repo(&tx, &worktree.id))
                        .transpose()?
                        .flatten()
                        .is_some();
                    if owned {
                        SessionState::Disconnected
                    } else {
                        SessionState::Exited
                    }
                }
                _ => continue,
            };
            session.state = state;
            session.updated_at = now_rfc3339();
            if worker && session.mode == SessionMode::Chat {
                let notice = (|| -> Result<TranscriptItem> {
                    let savepoint = tx.savepoint()?;
                    let last_seq: i64 = savepoint.query_row(
                        "SELECT last_seq FROM sessions WHERE id=?1",
                        [&session.id],
                        |row| row.get(0),
                    )?;
                    let item = TranscriptItem {
                        seq: last_seq + 1,
                        at: session.updated_at.clone(),
                        event: AgentEvent::Notice {
                            text: "notice.team_app_closed".into(),
                        },
                    };
                    queries::append(&savepoint, &session, &item, false)?;
                    savepoint.commit()?;
                    Ok(item)
                })();
                match notice {
                    Ok(item) => {
                        notices.push((session.id.clone(), item));
                        session = queries::get(&tx, &session.id)?;
                    }
                    Err(_) => {
                        tracing::warn!(id = %session.id, "cannot append team recovery notice");
                        queries::save(&tx, &session)?;
                    }
                }
            } else {
                queries::save(&tx, &session)?;
            }
            changed.push(session);
        }
        tx.commit()?;
        (changed, resume, notices)
    };
    for (session_id, item) in notices {
        sink.emit(CoreEvent::TranscriptAppended { session_id, item });
    }
    for session in &changed {
        sink.emit(CoreEvent::SessionChanged(session.clone()));
    }
    Ok((changed, resume))
}

pub(crate) fn start(service: &std::sync::Arc<super::super::SessionService>) {
    let service = std::sync::Arc::downgrade(service);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let Some(service) = service.upgrade() else {
            break;
        };
        if service
            .lifecycle_stopped
            .load(std::sync::atomic::Ordering::Acquire)
        {
            break;
        }
        if let Err(error) = tick(&service, chrono::Utc::now()) {
            tracing::warn!(%error, "idle sleep tick failed");
        }
    });
}

fn is_idle(session: &Session, now: chrono::DateTime<chrono::Utc>, minutes: u32) -> bool {
    // Terminal sessions are intentionally excluded: no reliable idle signal and no resume on wake.
    session.mode == SessionMode::Chat
        && matches!(
            session.state,
            SessionState::Starting
                | SessionState::WaitingInput
                | SessionState::Done
                | SessionState::Error
        )
        && chrono::DateTime::parse_from_rfc3339(&session.updated_at)
            .is_ok_and(|at| now.signed_duration_since(at).num_seconds() >= i64::from(minutes) * 60)
}

pub(crate) fn tick(
    service: &super::super::SessionService,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<String>> {
    use crate::agents::event::AgentEvent;
    use std::collections::HashSet;
    let Some(minutes) = service.settings.get()?.worktree.idle_sleep_minutes else {
        return Ok(vec![]);
    };
    let mut slept = Vec::new();
    for session in service
        .list()?
        .into_iter()
        .filter(|s| is_idle(s, now, minutes))
    {
        let mut changed = None;
        let result = service.runtime.sleep_if(&session.id, &mut || {
            let mut conn = service.db.conn();
            let tx = conn.transaction()?;
            let mut session = queries::get(&tx, &session.id)?;
            if !is_idle(&session, now, minutes) {
                return Ok(false);
            }
            let mut permissions = HashSet::new();
            let mut questions = HashSet::new();
            // Full history: an unresolved request can be older than the visible tail.
            for item in queries::transcript(&tx, &session.id)? {
                match item.event {
                    AgentEvent::PermissionRequested { request_id, .. } => {
                        permissions.insert(request_id);
                    }
                    AgentEvent::QuestionAsked { request_id, .. } => {
                        questions.insert(request_id);
                    }
                    AgentEvent::PermissionResolved { request_id, .. } => {
                        permissions.remove(&request_id);
                    }
                    AgentEvent::QuestionResolved { request_id, .. } => {
                        questions.remove(&request_id);
                    }
                    _ => {}
                }
            }
            if !permissions.is_empty() || !questions.is_empty() {
                return Ok(false);
            }
            session.state = SessionState::Sleeping;
            session.updated_at = now.to_rfc3339();
            queries::save(&tx, &session)?;
            tx.commit()?;
            changed = Some(session);
            Ok(true)
        });
        if let Some(session) = changed {
            slept.push(session.id.clone());
            service.sink.emit(CoreEvent::SessionChanged(session));
        }
        if let Err(error) = result {
            tracing::warn!(id = %session.id, %error, "cannot sleep idle session");
        }
    }
    Ok(slept)
}

#[cfg(test)]
mod tests {
    use crate::{
        events::RecordingSink, model::Session, sessions::runtime::SessionRuntime, Core, Result,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct LaunchProbe(Mutex<Vec<String>>);

    impl SessionRuntime for LaunchProbe {
        fn start(&self, session: &Session) -> Result<()> {
            self.0.lock().unwrap().push(session.id.clone());
            Err(crate::CoreError::Process(
                "unexpected recovery launch".into(),
            ))
        }
        fn stop(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn is_running(&self, _: &str) -> bool {
            false
        }
    }

    // S-VM-11: persisted T17 ownership, not the host label, decides recovery.
    // Core::open_with_runtime runs the real startup recovery against a temp SQLite DB;
    // LaunchProbe replaces every runtime start, so no host/agent can be contacted.
    #[test]
    fn restart_never_reattaches() {
        let dir = tempfile::tempdir().unwrap();
        let launch = Arc::new(LaunchProbe::default());
        let core =
            Core::open_with_runtime(dir.path(), RecordingSink::new(), launch.clone()).unwrap();
        core.settings
            .set(
                serde_json::from_value(serde_json::json!({
                    "worktree": { "auto_resume_on_restart": true }
                }))
                .unwrap(),
            )
            .unwrap();
        core.db
            .conn()
            .execute_batch(
                "INSERT INTO projects(id,name,root_path,kind,color,created_at)
             VALUES ('p','Fixture','C:/fixture','repo','blue','now');
             INSERT INTO repos(id,project_id,name,path,default_branch)
             VALUES ('r','p','Fixture','C:/fixture','main');
             INSERT INTO hosts(id,kind,name,target,enabled,work_root)
             VALUES ('ssh:fixture','ssh','Fixture','fixture',1,'/srv/work');",
            )
            .unwrap();
        for (index, state) in ["starting", "working", "needs_permission", "waiting_input"]
            .into_iter()
            .enumerate()
        {
            for owned in [false, true] {
                let id = format!(
                    "019a9c20-1234-7000-8000-{:012x}",
                    index * 2 + usize::from(owned)
                );
                let path = if owned {
                    format!("/srv/work/ac-wt-{id}")
                } else {
                    format!("C:/fixture/{id}")
                };
                let remote_repo: Option<&str> = owned.then_some("/srv/repo");
                core.db.conn().execute(
                    "INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path)
                     VALUES (?1,'r',?2,?1,'main','now',?3)",
                    rusqlite::params![id, path, remote_repo],
                ).unwrap();
                core.db.conn().execute(
                    "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
                     VALUES (?1,'p',?1,'ssh:fixture','Fixture','triton','blank','terminal',?2,'now','now')",
                    rusqlite::params![id, state],
                ).unwrap();
            }
        }
        drop(core);
        // Open twice: recovery is persisted and idempotent, even with auto-resume on.
        for _ in 0..2 {
            let reopened =
                Core::open_with_runtime(dir.path(), RecordingSink::new(), launch.clone()).unwrap();
            assert!(
                launch.0.lock().unwrap().is_empty(),
                "startup must never call the host launch callback"
            );
            let sessions = reopened.sessions.list().unwrap();
            assert_eq!(sessions.len(), 8);
            for session in sessions {
                let owned: bool = reopened
                    .db
                    .conn()
                    .query_row(
                        "SELECT remote_repo_path IS NOT NULL FROM worktrees WHERE id=?1",
                        [&session.id],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(
                    serde_json::to_value(session.state).unwrap(),
                    if owned { "disconnected" } else { "exited" }
                );
            }
        }
    }
}
