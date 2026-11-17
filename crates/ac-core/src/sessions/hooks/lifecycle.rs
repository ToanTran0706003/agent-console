use crate::db::{sessions as queries, Db};
use crate::events::{CoreEvent, EventSink};
use crate::ids::now_rfc3339;
use crate::model::{Session, SessionMode, SessionState};
use crate::Result;

pub(crate) fn recover_after_restart(db: &Db, sink: &dyn EventSink) -> Result<Vec<Session>> {
    let changed = {
        let mut conn = db.conn();
        let tx = conn.transaction()?;
        let mut changed = Vec::new();
        for mut session in queries::list(&tx)? {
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
            queries::save(&tx, &session)?;
            changed.push(session);
        }
        tx.commit()?;
        changed
    };
    for session in &changed {
        sink.emit(CoreEvent::SessionChanged(session.clone()));
    }
    Ok(changed)
}
