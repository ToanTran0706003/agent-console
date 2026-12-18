use std::collections::BTreeSet;

use crate::agents::event::{AgentEvent, PermissionDecision};
use crate::db::{sessions as queries, Db};
use crate::events::{CoreEvent, EventSink};
use crate::ids::now_rfc3339;
use crate::model::{Session, SessionMode, SessionState, TeamRole, TranscriptItem};
use crate::Result;

/// The boot of this computer (M13-T05). An unreadable marker is Unknown, never evidence of a reboot.
pub(crate) fn windows_boot_marker() -> Option<String> {
    crate::hosts::boot::windows_boot_part()
}

pub(crate) fn record_team_stop(
    conn: &rusqlite::Connection,
    id: &str,
    boot_marker: fn() -> Option<String>,
) -> Result<bool> {
    // Capture the turn before stop/restart changes the state. Preserve the recovery id on retries.
    conn.execute("INSERT OR IGNORE INTO settings(key,value_json) SELECT 'team.cut:' || id,json_quote(?2) FROM sessions WHERE id=?1 AND team_role IS NOT NULL AND state IN ('working','needs_permission')", rusqlite::params![id, crate::ids::new_id()])?;
    let changed = conn.execute(
        "UPDATE sessions SET lost_reason=stop.reason, lost_dismissed=0
         FROM (SELECT CASE WHEN boot_id IS NOT NULL AND ?2 IS NOT NULL AND boot_id<>?2
                 THEN 'host_rebooted' ELSE 'app_stopped' END AS reason FROM sessions WHERE id=?1) AS stop
         WHERE id=?1 AND team_role IS NOT NULL AND host_id='local'
           AND (lost_reason IS NOT stop.reason OR lost_dismissed<>0)",
        rusqlite::params![id, boot_marker()],
    )?;
    clear_team_live(conn, id)?;
    Ok(changed != 0)
}

pub(crate) fn clear_team_live(conn: &rusqlite::Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM settings WHERE key='team.live:' || ?1", [id])?;
    Ok(())
}

pub(crate) fn mark_user_stopped(conn: &rusqlite::Connection, id: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings(key,value_json) VALUES ('team.stopped:' || ?1,'true')",
        [id],
    )?;
    Ok(())
}

pub(crate) fn clear_user_stopped(conn: &rusqlite::Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM settings WHERE key='team.stopped:' || ?1", [id])?;
    Ok(())
}

pub(crate) fn is_user_stopped(conn: &rusqlite::Connection, id: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.stopped:' || ?1)",
        [id],
        |r| r.get(0),
    )?)
}

pub(crate) fn record_team_boot(conn: &rusqlite::Connection, id: &str) -> Result<bool> {
    // Internal durable launch marker: WaitingInput does not tell us whether a
    // chat process was still live when the app died. Explicit ends remove it.
    conn.execute("INSERT OR REPLACE INTO settings(key,value_json) SELECT 'team.live:' || id,'true' FROM sessions WHERE id=?1 AND team_role IS NOT NULL AND host_id='local'", [id])?;
    let lost = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sessions WHERE id=?1 AND team_role IS NOT NULL
                       AND host_id='local' AND lost_reason IS NOT NULL)",
        [id],
        |row| row.get(0),
    )?;
    conn.execute(
        "UPDATE sessions SET boot_id=?2, lost_reason=NULL, lost_boot_id=NULL, lost_dismissed=0
         WHERE id=?1 AND team_role IS NOT NULL AND host_id='local'",
        rusqlite::params![id, windows_boot_marker()],
    )?;
    Ok(lost)
}

pub(crate) fn recover_after_restart(
    db: &Db,
    sink: &dyn EventSink,
    remote: Option<&crate::recovery::RecoveryService>,
    hosted: &std::collections::HashMap<String, crate::host_client::HostedRecovery>,
) -> Result<(Vec<Session>, Vec<String>)> {
    let (detected, remote_changed) = remote.map_or((Ok(()), false), |remote| remote.startup());
    let result = detected.and_then(|()| {
        recover_after_restart_with_boot_marker(db, sink, windows_boot_marker, hosted)
    });
    if remote_changed || result.as_ref().is_ok_and(|(_, _, changed)| *changed) {
        sink.emit(CoreEvent::LostChanged);
    }
    result.map(|(changed, resume, _)| (changed, resume))
}

/// Injectable boot reader: no global test state, and no T05 module dependency.
fn recover_after_restart_with_boot_marker(
    db: &Db,
    sink: &dyn EventSink,
    boot_marker: fn() -> Option<String>,
    hosted: &std::collections::HashMap<String, crate::host_client::HostedRecovery>,
) -> Result<(Vec<Session>, Vec<String>, bool)> {
    let (changed, resume, appended, lost_changed) = {
        let mut conn = db.conn();
        let mut tx = conn.transaction()?;
        let mut changed = Vec::new();
        let mut resume = Vec::new();
        let mut appended = Vec::new();
        let mut lost_changed = false;
        for mut session in queries::list(&tx)? {
            if let Some(outcome) = hosted.get(&session.id) {
                let state = match outcome {
                    crate::host_client::HostedRecovery::Exited => {
                        clear_team_live(&tx, &session.id)?;
                        SessionState::Exited
                    }
                    crate::host_client::HostedRecovery::Attached => SessionState::Working,
                    crate::host_client::HostedRecovery::Unavailable => SessionState::Disconnected,
                };
                if session.state != state {
                    session.state = state;
                    session.updated_at = now_rfc3339();
                    queries::save(&tx, &session)?;
                    changed.push(session);
                }
                continue;
            }
            let worker = matches!(session.team, Some(TeamRole::Worker { .. }));
            if !worker
                && session.mode == SessionMode::Chat
                && session.state == SessionState::Working
            {
                resume.push(session.id.clone());
            }
            // Recheck a deliberate app stop too: the computer may have rebooted
            // between shutdown and this open, while its state was already Sleeping.
            if session.team.is_some()
                && (matches!(
                    session.state,
                    SessionState::Starting | SessionState::Working | SessionState::NeedsPermission
                ) || tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.live:' || ?1)",
                    [&session.id],
                    |r| r.get::<_, bool>(0),
                )? || (session.mode == SessionMode::Terminal
                    && session.state == SessionState::WaitingInput)
                    || tx
                        .query_row(
                            "SELECT lost_reason='app_stopped' FROM sessions WHERE id=?1",
                            [&session.id],
                            |r| r.get::<_, Option<bool>>(0),
                        )?
                        .unwrap_or(false))
            {
                lost_changed |= record_team_stop(&tx, &session.id, boot_marker)?;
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
            // A turn was cut only where one ran (S-CH-14); a worker keeps its own notice wherever it stood.
            let cut = worker
                || matches!(
                    session.state,
                    SessionState::Working | SessionState::NeedsPermission
                );
            session.state = state;
            session.updated_at = now_rfc3339();
            if session.mode == SessionMode::Chat && cut {
                // All of a session's rows or none of them; a session whose transcript cannot be read (or written)
                // still moves to its new state, as before, and never blocks the other sessions' recovery.
                let closed = (|| -> Result<(Vec<TranscriptItem>, Session)> {
                    let savepoint = tx.savepoint()?;
                    let (permissions, questions) = open_requests(&savepoint, &session.id)?;
                    let notice = AgentEvent::Notice {
                        text: if worker {
                            "notice.team_app_closed"
                        } else {
                            "notice.turn_interrupted_app_closed"
                        }
                        .into(),
                    };
                    // These rows describe the dead process in the transcript only.
                    let events = permissions
                        .into_iter()
                        .map(|request_id| AgentEvent::PermissionResolved {
                            request_id,
                            decision: PermissionDecision::Deny { reason: None },
                            auto: true,
                            app_closed: true,
                        })
                        .chain(questions.into_iter().map(|request_id| {
                            AgentEvent::QuestionResolved {
                                request_id,
                                answers: None,
                                auto: true,
                                app_closed: true,
                            }
                        }))
                        .chain(std::iter::once(notice));
                    let last_seq: i64 = savepoint.query_row(
                        "SELECT last_seq FROM sessions WHERE id=?1",
                        [&session.id],
                        |row| row.get(0),
                    )?;
                    let mut items = Vec::new();
                    for (seq, event) in (last_seq + 1..).zip(events) {
                        let item = TranscriptItem {
                            seq,
                            at: session.updated_at.clone(),
                            event,
                        };
                        queries::append(&savepoint, &session, &item, false)?;
                        items.push(item);
                    }
                    let saved = queries::get(&savepoint, &session.id)?;
                    savepoint.commit()?;
                    Ok((items, saved))
                })();
                match closed {
                    Ok((items, saved)) => {
                        appended.extend(items.into_iter().map(|item| (session.id.clone(), item)));
                        session = saved;
                    }
                    Err(error) => {
                        tracing::warn!(id = %session.id, %error, "cannot close the requests of a session after restart");
                        // never resume a session whose notice is missing
                        resume.retain(|id| id != &session.id);
                        queries::save(&tx, &session)?;
                    }
                }
            } else {
                queries::save(&tx, &session)?;
            }
            changed.push(session);
        }
        tx.commit()?;
        (changed, resume, appended, lost_changed)
    };
    for (session_id, item) in appended {
        sink.emit(CoreEvent::TranscriptAppended { session_id, item });
    }
    for session in &changed {
        sink.emit(CoreEvent::SessionChanged(session.clone()));
    }
    Ok((changed, resume, lost_changed))
}

fn open_requests(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mut permissions = BTreeSet::new();
    let mut questions = BTreeSet::new();
    // An unresolved request can be older than the visible tail.
    for item in queries::transcript(conn, id)? {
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
    Ok((permissions, questions))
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
    // Terminal sessions are left out: they have no reliable idle signal.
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
            let (permissions, questions) = open_requests(&tx, &session.id)?;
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

    // S-UB-5
    #[test]
    fn team_stop_reason_reboot_vs_app_stop() {
        let db = crate::db::Db::open_in_memory().unwrap();
        db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
            INSERT INTO hosts(id,kind,name) VALUES ('local','local','Local');
            INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,team_role,created_at,updated_at,boot_id) VALUES
            ('lead','p','local','lead','otter','claude','chat','working','lead','now','now','boot-a');").unwrap();
        // Same boot as recorded (the real marker is this computer's counter since T05).
        super::recover_after_restart_with_boot_marker(
            &db,
            RecordingSink::new().as_ref(),
            || Some("boot-a".into()),
            &Default::default(),
        )
        .unwrap();
        let reason: Option<String> = db
            .conn()
            .query_row(
                "SELECT lost_reason FROM sessions WHERE id='lead'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reason.as_deref(), Some("app_stopped"));
        // A live chat member can be idle when the app dies. Its durable launch
        // marker, rather than WaitingInput alone, distinguishes it from a stop.
        for role in ["lead", "worker"] {
            super::record_team_boot(&db.conn(), "lead").unwrap();
            db.conn().execute("UPDATE sessions SET state='waiting_input', team_role=?1, team_lead_id=CASE WHEN ?1='worker' THEN 'lead' ELSE NULL END, boot_id='boot-a', lost_reason=NULL WHERE id='lead'", [role]).unwrap();
            super::recover_after_restart_with_boot_marker(
                &db,
                RecordingSink::new().as_ref(),
                || Some("boot-b".into()),
                &Default::default(),
            )
            .unwrap();
            let reason: Option<String> = db
                .conn()
                .query_row(
                    "SELECT lost_reason FROM sessions WHERE id='lead'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(reason.as_deref(), Some("host_rebooted"), "idle chat {role}");
        }
        // An idle-looking member deliberately ended earlier has no live marker.
        super::record_team_boot(&db.conn(), "lead").unwrap();
        super::clear_team_live(&db.conn(), "lead").unwrap();
        db.conn()
            .execute(
                "UPDATE sessions SET state='waiting_input', lost_reason=NULL WHERE id='lead'",
                [],
            )
            .unwrap();
        super::recover_after_restart_with_boot_marker(
            &db,
            RecordingSink::new().as_ref(),
            || Some("boot-b".into()),
            &Default::default(),
        )
        .unwrap();
        let reason: Option<String> = db
            .conn()
            .query_row(
                "SELECT lost_reason FROM sessions WHERE id='lead'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reason, None);
        for (marker, expected) in [
            (
                (|| Some("boot-a".to_owned())) as fn() -> Option<String>,
                "app_stopped",
            ),
            (
                (|| Some("boot-b".to_owned())) as fn() -> Option<String>,
                "host_rebooted",
            ),
            ((|| None) as fn() -> Option<String>, "app_stopped"),
        ] {
            for role in ["lead", "worker"] {
                db.conn().execute("UPDATE sessions SET state='working', team_role=?1, team_lead_id=CASE WHEN ?1='worker' THEN 'lead' ELSE NULL END, boot_id='boot-a', lost_reason=NULL WHERE id='lead'", [role]).unwrap();
                let (_, resume, _) = super::recover_after_restart_with_boot_marker(
                    &db,
                    RecordingSink::new().as_ref(),
                    marker,
                    &Default::default(),
                )
                .unwrap();
                // S-TEAM-10 as before M13: a working chat lead resumes, a worker never does.
                let resumed: &[&str] = if role == "lead" { &["lead"] } else { &[] };
                assert_eq!(resume, resumed, "auto-resume of a working chat {role}");
                let reason: String = db
                    .conn()
                    .query_row(
                        "SELECT lost_reason FROM sessions WHERE id='lead'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(reason, expected, "{role}");
            }
        }
        // A graceful app exit already put the member to sleep; a subsequent
        // reboot still changes its reason when the core opens again.
        db.conn()
            .execute(
                "UPDATE sessions SET state='sleeping', lost_reason='app_stopped' WHERE id='lead'",
                [],
            )
            .unwrap();
        super::recover_after_restart_with_boot_marker(
            &db,
            RecordingSink::new().as_ref(),
            || Some("boot-b".into()),
            &Default::default(),
        )
        .unwrap();
        let reason: String = db
            .conn()
            .query_row(
                "SELECT lost_reason FROM sessions WHERE id='lead'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reason, "host_rebooted");
    }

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
        let dir = crate::testing::temp_dir();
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
