//! The SQL of a switch of agent (S-SW-*, ARCHITECTURE §17.2).
use rusqlite::{types::Type, Connection, Row};

use super::sessions::decode;
use crate::agent_switch::model::{ScheduledSend, SwitchState};
use crate::model::{AgentKind, PermissionMode};

/// A conversation the session left (a `session_conversations` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Parked {
    pub agent: AgentKind,
    /// `accounts.id`, or "" for System default.
    pub account_key: String,
    /// `None` after a failed resume.
    pub agent_ref: Option<String>,
    pub permission_mode: Option<PermissionMode>,
    pub left_seq: i64,
}

/// The session's parked conversations, the one it left last first.
pub(crate) fn parked(conn: &Connection, session_id: &str) -> crate::Result<Vec<Parked>> {
    let mut statement = conn.prepare(
        "SELECT agent, account_key, agent_ref, permission_mode, left_seq FROM session_conversations
         WHERE session_id = ?1 ORDER BY left_seq DESC, left_at DESC",
    )?;
    let rows = statement.query_map([session_id], |row| {
        Ok(Parked {
            agent: decode(row, 0)?,
            account_key: row.get(1)?,
            agent_ref: row.get(2)?,
            permission_mode: match row.get::<_, Option<String>>(3)? {
                Some(_) => Some(decode(row, 3)?),
                None => None,
            },
            left_seq: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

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
