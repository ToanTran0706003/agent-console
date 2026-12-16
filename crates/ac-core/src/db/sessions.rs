use std::collections::HashSet;
use std::sync::LazyLock;

use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};
use serde::{de::DeserializeOwned, Serialize};

use crate::agents::event::AgentEvent;
use crate::model::{PermissionMode, Session, TeamRole, TranscriptItem, TranscriptPage, Worktree};
use crate::{CoreError, Result};

/// The session row; `Session.switch` comes from column 36 on (`agent_switch::COLUMNS`).
static SELECT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT s.id, s.project_id, s.host_id, s.account_id, s.parent_id, \
    s.title, s.creature, s.auto_named, s.agent, s.mode, s.state, s.work_status, \
    s.note, s.pinned, s.ticket, s.last_seq > s.seen_seq, s.created_at, s.updated_at, \
    w.id, w.repo_id, w.path, w.branch, w.base_ref, NULLIF(COALESCE(w.path, p.root_path), '') AS cwd, \
    s.permission_mode, s.model, s.effort, s.context_usage, s.cost_usd, s.last_seen_seq, s.team_role, s.team_lead_id, \
    s.ram_limit_mb, s.cpu_limit_pct, s.team_ram_limit_mb, s.team_cpu_limit_pct, {} \
    FROM sessions s JOIN projects p ON p.id = s.project_id \
    LEFT JOIN worktrees w ON w.id = s.worktree_id {}",
        super::agent_switch::COLUMNS,
        super::agent_switch::JOIN
    )
});

pub(super) fn decode<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_value(serde_json::Value::String(text))
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e)))
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<String> {
    match serde_json::to_value(value).map_err(invalid)? {
        serde_json::Value::String(text) => Ok(text),
        _ => Err(CoreError::Invalid("expected a session enum string".into())),
    }
}

fn invalid(e: serde_json::Error) -> CoreError {
    CoreError::Invalid(format!("session data: {e}"))
}

fn session(row: &Row<'_>) -> rusqlite::Result<Session> {
    let worktree = match row.get::<_, Option<String>>(18)? {
        Some(id) => Some(Worktree {
            id,
            repo_id: row.get(19)?,
            path: row.get(20)?,
            branch: row.get(21)?,
            base_ref: row.get(22)?,
        }),
        None => None,
    };
    Ok(Session {
        limits: Some(
            crate::model::SessionLimits {
                ram_mb: row.get(32)?,
                cpu_pct: row.get(33)?,
            }
            .normalized(),
        ),
        team_limits: Some(
            crate::model::SessionLimits {
                ram_mb: row.get(34)?,
                cpu_pct: row.get(35)?,
            }
            .normalized(),
        ),
        reconnect: None,
        watchdog_frozen: None,
        stalled_since: None,
        queue_hold: None,
        fast: None,
        switch: super::agent_switch::switch_state(row, 36)?,
        team: match (
            row.get::<_, Option<String>>(30)?.as_deref(),
            row.get::<_, Option<String>>(31)?,
        ) {
            (Some("lead"), _) => Some(TeamRole::Lead),
            (Some("worker"), Some(lead_id)) => Some(TeamRole::Worker { lead_id }),
            _ => None,
        },
        id: row.get(0)?,
        project_id: row.get(1)?,
        host_id: row.get(2)?,
        account_id: row.get(3)?,
        parent_id: row.get(4)?,
        title: row.get(5)?,
        creature: row.get(6)?,
        auto_named: row.get(7)?,
        agent: decode(row, 8)?,
        mode: decode(row, 9)?,
        state: decode(row, 10)?,
        work_status: decode(row, 11)?,
        note: row.get(12)?,
        pinned: row.get(13)?,
        ticket: row.get(14)?,
        unread: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
        worktree,
        cwd: row.get(23)?,
        permission_mode: decode(row, 24)?,
        model: row.get(25)?,
        effort: row.get(26)?,
        context_usage: row
            .get::<_, Option<String>>(27)?
            .map(|text| {
                serde_json::from_str(&text).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(27, Type::Text, Box::new(e))
                })
            })
            .transpose()?,
        cost_usd: row.get(28)?,
        last_seen_seq: row.get(29)?,
    })
}

pub(crate) fn list(conn: &Connection) -> Result<Vec<Session>> {
    let mut stmt = conn.prepare(&format!("{} ORDER BY s.created_at, s.rowid", *SELECT))?;
    let rows = stmt.query_map([], session)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn team_workers(conn: &Connection, lead_id: &str) -> Result<Vec<Session>> {
    let mut stmt = conn.prepare(&format!(
        "{} WHERE s.team_lead_id = ?1 AND s.team_role = 'worker' ORDER BY s.created_at, s.rowid",
        *SELECT
    ))?;
    let rows = stmt.query_map([lead_id], session)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn get(conn: &Connection, id: &str) -> Result<Session> {
    conn.query_row(&format!("{} WHERE s.id = ?1", *SELECT), [id], session)
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("session {id}")))
}

pub(crate) fn insert(
    conn: &mut Connection,
    s: &Session,
    base_commit: Option<&str>,
    remote_repo: Option<&str>,
    joining_worktree: bool,
) -> Result<()> {
    let tx = conn.transaction()?;
    if let Some(w) = s.worktree.as_ref().filter(|_| !joining_worktree) {
        tx.execute(
            "INSERT INTO worktrees(id, repo_id, path, branch, base_ref, created_at, base_commit, remote_repo_path) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                w.id,
                w.repo_id,
                w.path,
                w.branch,
                w.base_ref,
                s.created_at,
                base_commit,
                remote_repo
            ],
        )?;
    }
    tx.execute(
        "INSERT INTO sessions(id, project_id, worktree_id, host_id, account_id, parent_id, \
         title, creature, auto_named, agent, mode, state, work_status, note, pinned, ticket, created_at, updated_at, \
         permission_mode, model, effort, team_role, team_lead_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)",
        params![s.id, s.project_id, s.worktree.as_ref().map(|w| &w.id), s.host_id,
            s.account_id, s.parent_id, s.title, s.creature, s.auto_named,
            encode(&s.agent)?, encode(&s.mode)?, encode(&s.state)?, encode(&s.work_status)?,
            s.note, s.pinned, s.ticket, s.created_at, s.updated_at, encode(&s.permission_mode)?, s.model, s.effort,
            team_columns(&s.team).0, team_columns(&s.team).1],
    )?;
    if joining_worktree {
        if let Some(w) = &s.worktree {
            // Sharing disables the pending branch rename for every session on this checkout.
            tx.execute(
                "UPDATE sessions SET auto_branch = NULL WHERE worktree_id = ?1 AND auto_branch IS NOT NULL",
                [&w.id],
            )?;
        }
    } else if s.auto_named {
        tx.execute(
            "UPDATE sessions SET auto_branch = ?2 WHERE id = ?1",
            params![s.id, s.worktree.as_ref().map(|w| &w.branch)],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn worktree_for_join(
    conn: &Connection,
    id: &str,
    project_id: &str,
    repo_id: Option<&str>,
    host_id: &str,
) -> Result<Worktree> {
    conn.query_row(
        "SELECT w.id,w.repo_id,w.path,w.branch,w.base_ref
         FROM worktrees w JOIN repos r ON r.id=w.repo_id
         WHERE w.id=?1 AND r.project_id=?2 AND (?3 IS NULL OR w.repo_id=?3)
           AND EXISTS (SELECT 1 FROM sessions WHERE worktree_id=w.id AND project_id=?2 AND host_id=?4)
           AND NOT EXISTS (
               SELECT 1 FROM sessions
               WHERE worktree_id=w.id AND (project_id<>?2 OR host_id<>?4 OR team_role='worker')
           )",
        params![id, project_id, repo_id, host_id],
        |row| Ok(Worktree {
            id: row.get(0)?,
            repo_id: row.get(1)?,
            path: row.get(2)?,
            branch: row.get(3)?,
            base_ref: row.get(4)?,
        }),
    )
    .optional()?
    .ok_or_else(|| CoreError::Invalid(
        "worktree of another project/repo/host, worktree not found, or worktree reserved for a team worker".into(),
    ))
}

/// Every persisted reference counts, including sleeping, done and exited sessions.
pub(crate) fn worktree_has_other_session(
    conn: &Connection,
    w: &str,
    session: &str,
) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sessions WHERE worktree_id=?1 AND id<>?2)",
        [w, session],
        |row| row.get(0),
    )?)
}

pub(crate) fn worktree_remote_repo(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT remote_repo_path FROM worktrees WHERE id = ?1",
        [id],
        |row| row.get(0),
    )?)
}

pub(crate) fn auto_branch(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT auto_branch FROM sessions WHERE id = ?1",
        [id],
        |row| row.get(0),
    )?)
}

pub(crate) fn set_boot_id(
    conn: &Connection,
    id: &str,
    boot: &crate::hosts::boot::BootId,
) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET boot_id = ?2 WHERE id = ?1",
        params![id, boot.to_string()],
    )?;
    Ok(())
}

/// Stores the permission mode (S-PM-1) and nothing else of the session.
pub(crate) fn set_permission_mode(conn: &Connection, id: &str, mode: PermissionMode) -> Result<()> {
    let changed = conn.execute(
        "UPDATE sessions SET permission_mode = ?2 WHERE id = ?1",
        params![id, encode(&mode)?],
    )?;
    if changed == 0 {
        return Err(CoreError::NotFound(format!("session {id}")));
    }
    Ok(())
}

/// Caller keeps the connection guard across reading and saving the session.
pub(crate) fn save(conn: &Connection, s: &Session) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET title = ?2, auto_named = ?3, state = ?4, work_status = ?5, \
         note = ?6, pinned = ?7, updated_at = ?8, model = ?9, effort = ?10, context_usage = ?11, cost_usd = ?12 WHERE id = ?1",
        params![
            s.id,
            s.title,
            s.auto_named,
            encode(&s.state)?,
            encode(&s.work_status)?,
            s.note,
            s.pinned,
            s.updated_at,
            s.model,
            s.effort,
            s.context_usage.as_ref().map(serde_json::to_string).transpose().map_err(invalid)?,
            s.cost_usd
        ],
    )?;
    Ok(())
}

fn team_columns(team: &Option<TeamRole>) -> (Option<&str>, Option<&str>) {
    match team {
        Some(TeamRole::Lead) => (Some("lead"), None),
        Some(TeamRole::Worker { lead_id }) => (Some("worker"), Some(lead_id)),
        None => (None, None),
    }
}

/// Transcript rows one delete batch removes; the connection is free between batches (S-RS-9).
pub(crate) const DELETE_BATCH: usize = 2_000;

/// Deletes the session's transcript before its row goes, so `delete` has little left to cascade: oldest rows first,
/// one short transaction per batch, the connection free between batches (S-RS-9). The `turn_completed` rows stay:
/// `delete` counts a removed worker's spend from them in the same transaction as the session row (S-TEAM-15). They
/// are found by the start of `event_json`, which `append` always writes with serde, the `type` tag first.
// ponytail: a crash between batches leaves the session in the list with only its newest rows and its turn ends; the
// user had asked to delete it, and deleting it again finishes the job.
pub(crate) fn delete_transcript_in_batches(db: &super::Db, session_id: &str) -> Result<()> {
    loop {
        let deleted = db.conn().execute(
            r#"DELETE FROM transcript WHERE rowid IN
               (SELECT rowid FROM transcript WHERE session_id = ?1
                  AND event_json NOT GLOB '{"type":"turn_completed"*' ORDER BY seq LIMIT ?2)"#,
            params![session_id, DELETE_BATCH as i64],
        )?;
        if deleted < DELETE_BATCH {
            return Ok(());
        }
        db.between_steps()?;
    }
}

pub(crate) fn delete(conn: &mut Connection, s: &Session) -> Result<()> {
    let tx = conn.transaction()?;
    if let Some(TeamRole::Worker { lead_id }) = get(&tx, &s.id)?.team {
        let used = count_tokens(&tx, &s.id, TokenCount::default())?.tokens;
        if used > 0 {
            let spent = removed_worker_tokens(&tx, &lead_id)?.saturating_add(used);
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value_json) VALUES ('team.spent:' || ?1, ?2)",
                params![lead_id, spent.to_string()],
            )?;
        }
    }
    if tx.execute("UPDATE deletion_journal SET stage='RowsRemoved',error=NULL WHERE session_id=?1 AND stage='FilesRemoved'", [&s.id])? != 1 {
        return Err(CoreError::Conflict("deletion stage changed".into()));
    }
    tx.execute("DELETE FROM sessions WHERE id = ?1", [&s.id])?;
    if s.team == Some(TeamRole::Lead) {
        forget_deleted_team_budgets(&tx)?;
    }
    if let Some(w) = &s.worktree {
        tx.execute(
            "DELETE FROM worktrees WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM sessions WHERE worktree_id=?1)",
            [&w.id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn forget_deleted_team_budgets(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM settings WHERE (key GLOB 'team.budget:*' OR key GLOB 'team.spent:*') AND NOT EXISTS (
            SELECT 1 FROM sessions WHERE id=substr(settings.key,instr(settings.key,':')+1)
        )",
        [],
    )?;
    Ok(())
}

pub(crate) fn removed_worker_tokens(conn: &Connection, lead_id: &str) -> Result<u64> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM settings WHERE key='team.spent:' || ?1",
            [lead_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(raw
        .map(|raw| serde_json::from_str(&raw).map_err(invalid))
        .transpose()?
        .unwrap_or_default())
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TokenCount {
    pub(crate) seq: i64,
    pub(crate) tokens: u64,
}

/// Adds the completed turns after the last counted transcript row.
pub(crate) fn count_tokens(conn: &Connection, id: &str, seen: TokenCount) -> Result<TokenCount> {
    let newest = transcript_page(conn, id, None, 1)?
        .items
        .last()
        .map(|item| item.seq);
    let Some(newest) = newest.filter(|seq| *seq > seen.seq) else {
        return Ok(seen);
    };
    let limit = (newest - seen.seq).min(500) as u32;
    let mut counted = seen;
    let mut before = None;
    loop {
        let page = transcript_page(conn, id, before, limit)?;
        let mut reached = !page.has_more;
        for item in page.items.iter().rev() {
            if item.seq <= seen.seq {
                reached = true;
                break;
            }
            counted.seq = counted.seq.max(item.seq);
            if let AgentEvent::TurnCompleted {
                input_tokens,
                output_tokens,
                ..
            } = &item.event
            {
                counted.tokens = counted
                    .tokens
                    .saturating_add(input_tokens.unwrap_or(0))
                    .saturating_add(output_tokens.unwrap_or(0));
            }
        }
        match page.items.first() {
            Some(oldest) if !reached => before = Some(oldest.seq),
            _ => return Ok(counted),
        }
    }
}

pub(crate) fn transcript(conn: &Connection, id: &str) -> Result<Vec<TranscriptItem>> {
    let mut stmt = conn
        .prepare("SELECT seq, at, CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 ORDER BY seq")?;
    let rows = stmt.query_map([id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    let mut items = Vec::new();
    for row in rows {
        let (seq, at, json) = row?;
        items.push(TranscriptItem {
            seq,
            at,
            event: AgentEvent::decode_stored(&json),
        });
    }
    Ok(items)
}

pub(crate) fn task_transcript(conn: &Connection, id: &str) -> Result<Vec<TranscriptItem>> {
    // ponytail: one session-index scan to rank metadata, then read the payloads for 200 tasks
    // with their start and finish rows (tool and lifecycle kind each) and the latest 20 step/progress rows, plus session markers.
    let mut stmt = conn.prepare(
        "WITH events AS (
            SELECT seq,
                   CASE WHEN json_valid(event_json) THEN event_json END AS body
            FROM transcript WHERE session_id = ?1
         ), classified AS (
            SELECT seq, body ->> 'type' AS kind,
                   CASE WHEN body ->> 'type' = 'task_step'
                        THEN body ->> 'task_id' ELSE body ->> 'id' END AS task_id,
                   CASE body ->> 'type'
                     WHEN 'session_started' THEN 'marker' WHEN 'exited' THEN 'marker'
                     WHEN 'task_started' THEN 'start' WHEN 'tool_started' THEN 'start'
                     WHEN 'task_finished' THEN 'finish' WHEN 'tool_finished' THEN 'finish'
                     ELSE 'detail'
                   END AS role,
                   body ->> 'type' IN ('task_started', 'task_progress', 'task_finished', 'task_step') OR
                     (body ->> 'type' = 'tool_started' AND body ->> 'name' IN ('Agent', 'Task')) AS is_task
            FROM events
            WHERE body ->> 'type' IN ('task_started', 'task_progress', 'task_finished', 'task_step',
                                      'tool_started', 'tool_finished', 'session_started', 'exited')
         ), by_task AS (
            SELECT *, MAX(is_task) OVER (PARTITION BY task_id) AS known_task,
                      MAX(seq) OVER (PARTITION BY task_id) AS latest
            FROM classified
            WHERE task_id IS NOT NULL OR role = 'marker'
         ), ranked AS (
            SELECT seq, role,
                   DENSE_RANK() OVER (PARTITION BY role = 'marker' ORDER BY latest DESC) AS task_rank,
                   ROW_NUMBER() OVER (
                     -- A tool row and a lifecycle row complete each other (description, agent type): one of each kind.
                     PARTITION BY task_id, role, CASE WHEN role = 'detail' THEN '' ELSE kind END
                     ORDER BY CASE WHEN role = 'start' THEN seq ELSE -seq END
                   ) AS row_rank
            FROM by_task
            WHERE known_task OR role = 'marker'
         )
         SELECT t.seq, t.at, CAST(t.event_json AS BLOB)
         FROM ranked AS r CROSS JOIN transcript AS t ON t.session_id = ?1 AND t.seq = r.seq
         WHERE r.role = 'marker' OR (r.task_rank <= 200 AND r.row_rank <= CASE r.role WHEN 'detail' THEN 20 ELSE 1 END)
         ORDER BY t.seq",
    )?;
    let rows = stmt.query_map([id], |row| {
        let json: Vec<u8> = row.get(2)?;
        Ok(TranscriptItem {
            seq: row.get(0)?,
            at: row.get(1)?,
            event: AgentEvent::decode_stored(&json),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn transcript_page(
    conn: &Connection,
    id: &str,
    before_seq: Option<i64>,
    limit: u32,
) -> Result<TranscriptPage> {
    let limit = if limit == 0 { 200 } else { limit.min(1000) };
    read_transcript_page(conn, id, before_seq, i64::from(limit))
}

pub(crate) fn transcript_end(conn: &Connection, id: &str) -> Result<Option<i64>> {
    Ok(conn.query_row(
        "SELECT MAX(seq) FROM transcript WHERE session_id = ?1",
        [id],
        |row| row.get(0),
    )?)
}

/// Read a bounded chronological page through the sequence captured at the start of the scan.
pub(crate) fn transcript_page_forward(
    conn: &Connection,
    id: &str,
    after: Option<i64>,
    through: i64,
) -> Result<Vec<TranscriptItem>> {
    let comparison = if after.is_some() { ">" } else { ">=" };
    let mut stmt = conn.prepare(&format!(
        "SELECT seq, at, CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 AND seq {comparison} ?2 AND seq <= ?3 ORDER BY seq LIMIT 1000"
    ))?;
    let rows = stmt.query_map(params![id, after.unwrap_or(i64::MIN), through], |row| {
        let json: Vec<u8> = row.get(2)?;
        Ok(TranscriptItem {
            seq: row.get(0)?,
            at: row.get(1)?,
            event: AgentEvent::decode_stored(&json),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn open_transcript_page(
    conn: &Connection,
    id: &str,
    limit: u32,
    waiting_for_user: bool,
) -> Result<TranscriptPage> {
    let limit = i64::from(if limit == 0 { 200 } else { limit });
    let page = read_transcript_page(conn, id, None, limit)?;
    if !waiting_for_user || !page.has_more {
        return Ok(page);
    }
    let first = page.items[0].seq;
    let Some(oldest) = oldest_pending_before(conn, id, first)? else {
        return Ok(page);
    };
    // Count rows rather than subtracting sequence numbers: there may be gaps.
    let older_count = conn.query_row(
        "SELECT COUNT(*) FROM transcript WHERE session_id = ?1 AND seq >= ?2 AND seq < ?3",
        params![id, oldest, first],
        |row| row.get(0),
    )?;
    let mut older = read_transcript_page(conn, id, Some(first), older_count)?;
    older.items.extend(page.items);
    Ok(older)
}

fn oldest_pending_before(conn: &Connection, id: &str, before_seq: i64) -> Result<Option<i64>> {
    Ok(open_request(conn, id, Some(before_seq))?.map(|(seq, _)| seq))
}

pub(crate) struct OpenRequest {
    pub request_id: String,
    /// The tool from a permission request. A question has no tool.
    pub tool: Option<String>,
}

pub(crate) fn latest_open_request(conn: &Connection, id: &str) -> Result<Option<OpenRequest>> {
    Ok(open_request(conn, id, None)?.map(|(_, request)| request))
}

/// Without a cursor, return the newest open request. With a cursor, find the oldest before it.
fn open_request(
    conn: &Connection,
    id: &str,
    oldest_before: Option<i64>,
) -> Result<Option<(i64, OpenRequest)>> {
    // Keep the scan inside SQLite. Only candidate events cross into Rust, where
    // the same decoder as the transcript decides whether they are readable.
    let mut stmt = conn.prepare(
        "SELECT seq, CAST(event_json AS BLOB) FROM transcript
         WHERE session_id = ?1
           AND CASE WHEN json_valid(event_json) THEN json_extract(event_json, '$.type') END
               IN ('permission_requested', 'permission_resolved', 'question_asked', 'question_resolved')
         ORDER BY seq DESC",
    )?;
    let mut rows = stmt.query([id])?;
    let mut resolved_permissions = HashSet::new();
    let mut resolved_questions = HashSet::new();
    let mut oldest = None;
    while let Some(row) = rows.next()? {
        let seq: i64 = row.get(0)?;
        let json: Vec<u8> = row.get(1)?;
        let request = match AgentEvent::decode_stored(&json) {
            AgentEvent::PermissionResolved { request_id, .. } => {
                resolved_permissions.insert(request_id);
                continue;
            }
            AgentEvent::QuestionResolved { request_id, .. } => {
                resolved_questions.insert(request_id);
                continue;
            }
            AgentEvent::PermissionRequested {
                request_id, tool, ..
            } if !resolved_permissions.contains(&request_id) => OpenRequest {
                request_id,
                tool: Some(tool),
            },
            AgentEvent::QuestionAsked { request_id, .. }
                if !resolved_questions.contains(&request_id) =>
            {
                OpenRequest {
                    request_id,
                    tool: None,
                }
            }
            _ => continue,
        };
        match oldest_before {
            None => return Ok(Some((seq, request))),
            Some(before) if seq < before => oldest = Some((seq, request)),
            Some(_) => {}
        }
    }
    Ok(oldest)
}

fn read_transcript_page(
    conn: &Connection,
    id: &str,
    before_seq: Option<i64>,
    limit: i64,
) -> Result<TranscriptPage> {
    // Both bounds use the existing (session_id, seq) primary-key index. An
    // inclusive maximum includes every sequence when there is no cursor.
    let comparison = if before_seq.is_some() { "<" } else { "<=" };
    let mut stmt = conn.prepare(&format!(
        "SELECT seq, at, CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 AND seq {comparison} ?2 ORDER BY seq DESC LIMIT ?3"
    ))?;
    let rows = stmt.query_map(
        params![id, before_seq.unwrap_or(i64::MAX), limit + 1],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        },
    )?;
    let mut items = Vec::new();
    let mut has_more = false;
    for row in rows {
        let (seq, at, json) = row?;
        if items.len() as i64 == limit {
            has_more = true;
            break;
        }
        items.push(TranscriptItem {
            seq,
            at,
            event: AgentEvent::decode_stored(&json),
        });
    }
    items.reverse();
    Ok(TranscriptPage { items, has_more })
}

/// One row as stored (S-RS-2).
pub(crate) fn transcript_item(conn: &Connection, id: &str, seq: i64) -> Result<TranscriptItem> {
    conn.query_row(
        "SELECT at, CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 AND seq = ?2",
        params![id, seq],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)),
    )
    .optional()?
    .map(|(at, json)| TranscriptItem {
        seq,
        at,
        event: AgentEvent::decode_stored(&json),
    })
    .ok_or_else(|| CoreError::NotFound(format!("transcript row {seq} of session {id}")))
}

pub(crate) fn mark_read(conn: &Connection, id: &str, unread: bool) -> Result<()> {
    let changed = conn.execute(
        "UPDATE sessions SET seen_seq = last_seq - ?2, \
         last_seen_seq = CASE WHEN ?2 THEN last_seen_seq ELSE \
         (SELECT MAX(seq) FROM transcript WHERE session_id = ?1) END WHERE id = ?1",
        params![id, i64::from(unread)],
    )?;
    if changed == 0 {
        return Err(CoreError::NotFound(format!("session {id}")));
    }
    Ok(())
}

pub(crate) fn append(
    conn: &Connection,
    s: &Session,
    item: &TranscriptItem,
    focused: bool,
) -> Result<()> {
    conn.execute(
        "INSERT INTO transcript(session_id, seq, at, event_json) VALUES (?1, ?2, ?3, ?4)",
        params![
            s.id,
            item.seq,
            item.at,
            serde_json::to_string(&item.event).map_err(invalid)?
        ],
    )?;
    conn.execute(
        "UPDATE sessions SET last_seq = ?2, seen_seq = CASE WHEN ?3 THEN ?2 ELSE seen_seq END, \
         last_seen_seq = CASE WHEN ?3 THEN ?2 ELSE last_seen_seq END WHERE id = ?1",
        params![s.id, item.seq, focused],
    )?;
    save(conn, s)
}
