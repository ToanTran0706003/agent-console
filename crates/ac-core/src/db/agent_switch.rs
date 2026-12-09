//! The SQL of a switch of agent (S-SW-*, ARCHITECTURE §17.2).
use rusqlite::{params, types::Type, Connection, Row};

use super::sessions::{decode, encode};
use crate::agent_switch::model::{ScheduledSend, SwitchState};
use crate::ids::now_rfc3339;
use crate::model::{AgentKind, PermissionMode};

/// A conversation the session left (a `session_conversations` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Parked {
    pub agent: AgentKind,
    /// `accounts.id`, or "" for System default.
    pub account_key: String,
    /// `None` after a failed resume.
    pub agent_ref: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission_mode: Option<PermissionMode>,
    pub left_seq: i64,
}

/// The session's parked conversations, the one it left last first.
pub(crate) fn parked(conn: &Connection, session_id: &str) -> crate::Result<Vec<Parked>> {
    let mut statement = conn.prepare(
        "SELECT agent, account_key, agent_ref, model, effort, permission_mode, left_seq FROM session_conversations
         WHERE session_id = ?1 ORDER BY left_seq DESC, left_at DESC",
    )?;
    let rows = statement.query_map([session_id], |row| {
        Ok(Parked {
            agent: decode(row, 0)?,
            account_key: row.get(1)?,
            agent_ref: row.get(2)?,
            model: row.get(3)?,
            effort: row.get(4)?,
            permission_mode: match row.get::<_, Option<String>>(5)? {
                Some(_) => Some(decode(row, 5)?),
                None => None,
            },
            left_seq: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The conversation a session is on: the `sessions` columns a switch parks and sets (ARCHITECTURE §17.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pointers {
    pub agent: AgentKind,
    pub agent_ref: Option<String>,
    /// `None`: System default.
    pub account_id: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission_mode: PermissionMode,
    /// The current agent's `LimitHit`, as stored.
    pub limit_json: Option<String>,
}

pub(crate) fn pointers(conn: &Connection, session_id: &str) -> crate::Result<Pointers> {
    Ok(conn.query_row(
        "SELECT agent, agent_ref, account_id, model, effort, permission_mode, limit_json FROM sessions WHERE id = ?1",
        [session_id],
        |row| {
            Ok(Pointers {
                agent: decode(row, 0)?,
                agent_ref: row.get(1)?,
                account_id: row.get(2)?,
                model: row.get(3)?,
                effort: row.get(4)?,
                permission_mode: decode(row, 5)?,
                limit_json: row.get(6)?,
            })
        },
    )?)
}

/// S-SW-11: keeps the `LimitHit` (as JSON) that stopped the current agent's turn, or with `None` forgets it. True when
/// the row changed.
pub(crate) fn set_limit(
    conn: &Connection,
    session_id: &str,
    limit_json: Option<&str>,
) -> crate::Result<bool> {
    Ok(conn.execute(
        "UPDATE sessions SET limit_json = ?2 WHERE id = ?1 AND limit_json IS NOT ?2",
        params![session_id, limit_json],
    )? > 0)
}

/// The session goes on with `to`. The CLI's cost counter starts again with the new process, and the context meter
/// waits for the new conversation's own report (S-CX-1).
pub(crate) fn point(conn: &Connection, session_id: &str, to: &Pointers) -> crate::Result<()> {
    conn.execute(
        "UPDATE sessions SET agent = ?2, agent_ref = ?3, account_id = ?4, model = ?5, effort = ?6, permission_mode = ?7,
         limit_json = ?8, agent_cost_usd = 0, context_usage = NULL, updated_at = ?9 WHERE id = ?1",
        params![
            session_id,
            encode(&to.agent)?,
            to.agent_ref,
            to.account_id,
            to.model,
            to.effort,
            encode(&to.permission_mode)?,
            to.limit_json,
            now_rfc3339()
        ],
    )?;
    Ok(())
}

/// Parks `current` under `account_key`, left at transcript row `left_seq` (S-SW-7) with the reset time of the limit it
/// left with, if any. One row per agent and account: a newer one replaces it.
pub(crate) fn park(
    conn: &Connection,
    session_id: &str,
    current: &Pointers,
    account_key: &str,
    left_seq: i64,
    limited_until: Option<&str>,
    remind_on_reset: bool,
) -> crate::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO session_conversations(session_id, agent, account_key, agent_ref, model, effort,
         permission_mode, left_seq, left_at, limited_until, remind_on_reset)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            session_id,
            encode(&current.agent)?,
            account_key,
            current.agent_ref,
            current.model,
            current.effort,
            encode(&current.permission_mode)?,
            left_seq,
            now_rfc3339(),
            limited_until,
            remind_on_reset
        ],
    )?;
    Ok(())
}

/// The session is on that conversation again: it is no longer parked.
pub(crate) fn unpark(
    conn: &Connection,
    session_id: &str,
    agent: AgentKind,
    account_key: &str,
) -> crate::Result<()> {
    conn.execute(
        "DELETE FROM session_conversations WHERE session_id = ?1 AND agent = ?2 AND account_key = ?3",
        params![session_id, encode(&agent)?, account_key],
    )?;
    Ok(())
}

/// The parked conversation could not be resumed: the next switch to it starts a new one, with the brief (S-SW-4).
pub(crate) fn forget_ref(
    conn: &Connection,
    session_id: &str,
    agent: AgentKind,
    account_key: &str,
) -> crate::Result<()> {
    conn.execute(
        "UPDATE session_conversations SET agent_ref = NULL WHERE session_id = ?1 AND agent = ?2 AND account_key = ?3",
        params![session_id, encode(&agent)?, account_key],
    )?;
    Ok(())
}

/// The brief as the user confirmed it, `pending` until its first byte is written (S-SW-8).
pub(crate) fn insert_handoff(
    conn: &Connection,
    id: &str,
    session_id: &str,
    from: AgentKind,
    to: AgentKind,
    resumed: bool,
    text: &str,
) -> crate::Result<()> {
    conn.execute(
        "INSERT INTO handoffs(id, session_id, from_agent, to_agent, account_changed, resumed, text, est_tokens, state,
         created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
        params![
            id,
            session_id,
            encode(&from)?,
            encode(&to)?,
            from == to,
            resumed,
            text,
            u32::try_from(text.chars().count().div_ceil(4)).unwrap_or(u32::MAX),
            now_rfc3339()
        ],
    )?;
    Ok(())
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
