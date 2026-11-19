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
                ) => SessionState::Exited,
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
