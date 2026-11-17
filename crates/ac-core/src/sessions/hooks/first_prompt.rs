use crate::db::{sessions as queries, Db};
use crate::events::{CoreEvent, EventSink};
use crate::ids::now_rfc3339;
use crate::names::first_words;
use crate::Result;

pub(crate) fn rename_from_first_message(
    db: &Db,
    sink: &dyn EventSink,
    id: &str,
    text: &str,
) -> Result<()> {
    let title = first_words(text, 4);
    let session = {
        let conn = db.conn();
        let mut session = queries::get(&conn, id)?;
        if !session.auto_named || title.is_empty() {
            return Ok(());
        }
        session.title = title;
        session.auto_named = false;
        session.updated_at = now_rfc3339();
        queries::save(&conn, &session)?;
        session
    };
    sink.emit(CoreEvent::SessionChanged(session));
    Ok(())
}
