//! The SQL of a switch of agent (S-SW-*, ARCHITECTURE §17.2).
use rusqlite::{types::Type, Row};

use super::sessions::decode;
use crate::agent_switch::model::{ScheduledSend, SwitchState};

/// The `Session.switch` columns and join of `db::sessions::SELECT`, read by [`switch_state`]. The partial unique index
/// `scheduled_sends_one_pending` keeps the join to one row per session.
pub(crate) const COLUMNS: &str = "s.limit_json, s.switch_back, \
    EXISTS(SELECT 1 FROM session_conversations c WHERE c.session_id = s.id), \
    q.id, q.agent, q.due_at, q.state, q.text";
pub(crate) const JOIN: &str =
    "LEFT JOIN scheduled_sends q ON q.session_id = s.id AND q.state = 'pending'";

/// `Session.switch` from [`COLUMNS`], the first at `first`. `near_limit` lives in memory only (S-SW-13).
pub(crate) fn switch_state(row: &Row<'_>, first: usize) -> rusqlite::Result<SwitchState> {
    let limit = row
        .get::<_, Option<String>>(first)?
        .map(|text| {
            serde_json::from_str(&text).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(first, Type::Text, Box::new(e))
            })
        })
        .transpose()?;
    let switch_back = match row.get::<_, Option<String>>(first + 1)? {
        Some(_) => Some(decode(row, first + 1)?),
        None => None,
    };
    let scheduled = match row.get::<_, Option<String>>(first + 3)? {
        Some(id) => Some(ScheduledSend {
            id,
            session_id: row.get(0)?,
            agent: decode(row, first + 4)?,
            due_at: row.get(first + 5)?,
            state: decode(row, first + 6)?,
            preview: row.get::<_, String>(first + 7)?.chars().take(200).collect(),
        }),
        None => None,
    };
    Ok(SwitchState {
        switched: row.get(first + 2)?,
        limit,
        near_limit: None,
        scheduled,
        switch_back,
    })
}
