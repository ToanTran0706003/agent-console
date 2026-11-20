use std::collections::BTreeSet;
use std::path::Path;

use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};
use serde::{de::DeserializeOwned, Serialize};

use crate::admit::QueueReason;
use crate::ids::{new_id, now_rfc3339};
use crate::meeting::model::*;
use crate::model::AgentKind;
use crate::{CoreError, Result};

use super::Db;

pub struct NewMeeting {
    pub project_id: String,
    pub repo_path: String,
    pub problem: String,
    pub peers: Vec<MeetingPeer>,
    pub round_limit: u32,
    pub token_budget: u64,
}

#[derive(Default)]
pub struct MeetingPatch {
    pub state: Option<MeetingState>,
    pub round: Option<u32>,
    pub round_limit: Option<u32>,
    pub extra_round_queued: Option<bool>,
    pub token_budget: Option<u64>,
    pub warned_80: Option<bool>,
    pub pause_reason: Option<Option<String>>,
    pub head_commit: Option<String>,
    pub minutes_turn_id: Option<Option<String>>,
    pub minutes_status: Option<MinutesStatus>,
    pub incomplete_discussion: Option<bool>,
    pub handoff_session_id: Option<Option<String>>,
}

const TURN_SELECT: &str = "SELECT t.id, t.meeting_id, t.seq, t.agent, p.role, p.model,
    t.round, t.kind, t.status, t.wait, t.attempt, t.text, t.tokens, t.denials_json,
    t.error, t.started_at, t.finished_at
    FROM meeting_turns t JOIN meeting_peers p ON p.meeting_id = t.meeting_id AND p.agent = t.agent";

const MESSAGE_SELECT: &str =
    "SELECT id, meeting_id, seq, target, text, state, delivered_round, created_at
    FROM meeting_messages";

fn state_text(value: impl Serialize) -> Result<String> {
    match serde_json::to_value(value).map_err(invalid_json)? {
        serde_json::Value::String(text) => Ok(text),
        _ => Err(CoreError::Invalid("expected a meeting enum string".into())),
    }
}

fn invalid_json(error: serde_json::Error) -> CoreError {
    CoreError::Invalid(format!("meeting data: {error}"))
}

fn invalid_column(index: usize, error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
}

fn optional_state<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<T>> {
    row.get::<_, Option<String>>(index)?
        .map(|value| {
            serde_json::from_value(serde_json::Value::String(value))
                .map_err(|e| invalid_column(index, e))
        })
        .transpose()
}

fn state<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    optional_state(row, index)?.ok_or_else(|| {
        rusqlite::Error::InvalidColumnType(
            index,
            row.as_ref().column_name(index).unwrap_or_default().into(),
            Type::Null,
        )
    })
}

fn required<T>(value: Option<T>, id: &str) -> Result<T> {
    value.ok_or_else(|| CoreError::NotFound(id.into()))
}

fn changed(rows: usize, id: &str) -> Result<()> {
    required((rows > 0).then_some(()), id)
}

fn bump(conn: &Connection, meeting_id: &str) -> Result<()> {
    changed(
        conn.execute(
            "UPDATE meetings SET rev = rev + 1, updated_at = ?2 WHERE id = ?1",
            params![meeting_id, now_rfc3339()],
        )?,
        meeting_id,
    )
}

fn next_seq(conn: &Connection, meeting_id: &str) -> Result<u64> {
    required(
        conn.query_row(
            "UPDATE meetings SET next_seq = next_seq + 1 WHERE id = ?1 RETURNING next_seq - 1",
            [meeting_id],
            |row| row.get(0),
        )
        .optional()?,
        meeting_id,
    )
}

fn files_of(
    conn: &Connection,
    meeting_id: &str,
    message_id: Option<&str>,
) -> Result<Vec<MeetingAttachment>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, kind, bytes, delivered FROM meeting_attachments
         WHERE meeting_id = ?1 AND message_id IS ?2 ORDER BY rowid",
    )?;
    let rows = stmt.query_map(params![meeting_id, message_id], |row| {
        Ok(MeetingAttachment {
            id: row.get(0)?,
            name: row.get(1)?,
            kind: state(row, 2)?,
            bytes: row.get(3)?,
            delivered: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn insert_files(
    conn: &Connection,
    meeting_id: &str,
    message_id: Option<&str>,
    files: &[MeetingAttachment],
) -> Result<()> {
    let mut stmt = conn.prepare(
        "INSERT INTO meeting_attachments (id, meeting_id, message_id, name, kind, bytes, delivered)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for file in files {
        stmt.execute(params![
            file.id,
            meeting_id,
            message_id,
            file.name,
            state_text(file.kind)?,
            file.bytes,
            file.delivered
        ])?;
    }
    Ok(())
}

fn meeting_at(conn: &Connection, id: &str) -> Result<Meeting> {
    let (mut meeting, minutes_id, minutes_status, incomplete) = required(conn.query_row(
        "SELECT project_id, repo_path, head_commit, problem, state, round, round_limit, extra_round_queued,
         rev, token_budget, warned_80, pause_reason, handoff_session_id, created_at, updated_at,
         minutes_turn_id, minutes_status, incomplete_discussion FROM meetings WHERE id = ?1", [id],
        |row| Ok((Meeting {
            id: id.into(),
            project_id: row.get(0)?,
            repo_path: row.get(1)?,
            head_commit: row.get(2)?,
            problem: row.get(3)?,
            peers: Vec::new(),
            state: state(row, 4)?,
            round: row.get(5)?,
            round_limit: row.get(6)?,
            extra_round_queued: row.get(7)?,
            rev: row.get(8)?,
            token_budget: row.get::<_, i64>(9)? as u64,
            tokens_used: None,
            peer_usage: Vec::new(),
            warned_80: row.get(10)?,
            pause_reason: row.get(11)?,
            minutes: None,
            handoff_session_id: row.get(12)?,
            attachments: Vec::new(),
            created_at: row.get(13)?,
            updated_at: row.get(14)?,
        }, row.get::<_, Option<String>>(15)?, optional_state(row, 16)?, row.get(17)?)),
    ).optional()?, id)?;

    let mut stmt = conn.prepare(
        "SELECT agent, role, model FROM meeting_peers WHERE meeting_id = ?1 ORDER BY rowid",
    )?;
    meeting.peers = stmt
        .query_map([id], |row| {
            Ok(MeetingPeer {
                agent: state(row, 0)?,
                role: row.get(1)?,
                model: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    meeting.peer_usage = meeting
        .peers
        .iter()
        .map(|peer| MeetingPeerUsage {
            agent: peer.agent,
            tokens: None,
        })
        .collect();
    let mut stmt = conn.prepare(
        "SELECT agent, tokens FROM meeting_turns WHERE meeting_id = ?1 AND tokens IS NOT NULL",
    )?;
    let usage = stmt.query_map([id], |row| {
        Ok((state::<AgentKind>(row, 0)?, row.get::<_, i64>(1)? as u64))
    })?;
    for report in usage {
        let (agent, tokens) = report?;
        meeting.tokens_used = Some(meeting.tokens_used.unwrap_or(0).saturating_add(tokens));
        if let Some(peer) = meeting
            .peer_usage
            .iter_mut()
            .find(|peer| peer.agent == agent)
        {
            peer.tokens = Some(peer.tokens.unwrap_or(0).saturating_add(tokens));
        }
    }
    if let (Some(turn_id), Some(status)) = (minutes_id, minutes_status) {
        meeting.minutes = conn.query_row(
            "SELECT id, agent, round FROM meeting_turns WHERE id = ?1 AND meeting_id = ?2 AND kind = 'minutes'",
            params![turn_id, id], |row| Ok(MeetingMinutes {
                turn_id: row.get(0)?, author: state(row, 1)?, status, source_round: row.get(2)?,
                incomplete_discussion: incomplete,
            }),
        ).optional()?;
    }
    meeting.attachments = files_of(conn, id, None)?;
    Ok(meeting)
}

fn turn(row: &Row<'_>) -> rusqlite::Result<MeetingTurn> {
    let denials: String = row.get(13)?;
    Ok(MeetingTurn {
        id: row.get(0)?,
        meeting_id: row.get(1)?,
        seq: row.get(2)?,
        agent: state(row, 3)?,
        role: row.get(4)?,
        model: row.get(5)?,
        round: row.get(6)?,
        kind: state(row, 7)?,
        status: state(row, 8)?,
        wait: optional_state(row, 9)?,
        attempt: row.get(10)?,
        text: row.get(11)?,
        tokens: row.get::<_, Option<i64>>(12)?.map(|value| value as u64),
        denials: serde_json::from_str(&denials).map_err(|e| invalid_column(13, e))?,
        error: row.get(14)?,
        started_at: row.get(15)?,
        finished_at: row.get(16)?,
    })
}

fn turn_at(conn: &Connection, id: &str) -> Result<MeetingTurn> {
    required(
        conn.query_row(&format!("{TURN_SELECT} WHERE t.id = ?1"), [id], turn)
            .optional()?,
        id,
    )
}

fn message(row: &Row<'_>) -> rusqlite::Result<MeetingMessage> {
    let target = if row.get_ref(3)?.as_str()? == "all" {
        MeetingTarget::All
    } else {
        MeetingTarget::Peer {
            agent: state(row, 3)?,
        }
    };
    Ok(MeetingMessage {
        id: row.get(0)?,
        meeting_id: row.get(1)?,
        seq: row.get(2)?,
        target,
        text: row.get(4)?,
        attachments: Vec::new(),
        state: state(row, 5)?,
        delivered_round: row.get(6)?,
        created_at: row.get(7)?,
    })
}

fn fill_files(conn: &Connection, message: &mut MeetingMessage) -> Result<()> {
    message.attachments = files_of(conn, &message.meeting_id, Some(&message.id))?;
    Ok(())
}

fn message_at(conn: &Connection, id: &str) -> Result<MeetingMessage> {
    let mut row = required(
        conn.query_row(&format!("{MESSAGE_SELECT} WHERE id = ?1"), [id], message)
            .optional()?,
        id,
    )?;
    fill_files(conn, &mut row)?;
    Ok(row)
}

fn messages_at(
    conn: &Connection,
    meeting_id: &str,
    filter: Option<&str>,
) -> Result<Vec<MeetingMessage>> {
    let mut stmt = conn.prepare(&format!(
        "{MESSAGE_SELECT} WHERE meeting_id = ?1 AND (?2 IS NULL OR state = ?2) ORDER BY seq"
    ))?;
    let mut messages = stmt
        .query_map(params![meeting_id, filter], message)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for row in &mut messages {
        fill_files(conn, row)?;
    }
    Ok(messages)
}

fn discussion_position(conn: &Connection, meeting_id: &str) -> Result<(MeetingState, u32)> {
    required(
        conn.query_row(
            "SELECT state, round FROM meetings WHERE id = ?1",
            [meeting_id],
            |row| Ok((state(row, 0)?, row.get(1)?)),
        )
        .optional()?,
        meeting_id,
    )
}

pub(crate) fn discussion_accepts_messages(state: MeetingState) -> bool {
    !matches!(
        state,
        MeetingState::Ready | MeetingState::WritingMinutes | MeetingState::Finished
    )
}

fn update_related(
    conn: &Connection,
    ids: &[String],
    sql: &str,
    values: impl Fn(&mut rusqlite::Statement<'_>, &str) -> rusqlite::Result<String>,
) -> Result<()> {
    let mut stmt = conn.prepare(sql)?;
    let mut meetings = BTreeSet::new();
    for id in ids {
        meetings.insert(required(values(&mut stmt, id).optional()?, id)?);
    }
    for meeting_id in meetings {
        bump(conn, &meeting_id)?;
    }
    Ok(())
}

impl Db {
    pub fn meeting_insert(&self, new: &NewMeeting) -> Result<Meeting> {
        validate_definition(&new.problem, &new.peers, new.round_limit)?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let id = new_id();
        // Token counts and budgets use all 64 bits of the SQLite integer. Arithmetic happens on u64 in Rust.
        changed(tx.execute(
            "INSERT INTO meetings (id, project_id, repo_path, problem, state, round_limit, rev, token_budget, created_at, updated_at)
             SELECT ?1, id, ?3, ?4, 'ready', ?5, 1, ?6, ?7, ?7 FROM projects WHERE id = ?2",
            params![id, new.project_id, new.repo_path, new.problem, new.round_limit, new.token_budget as i64, now_rfc3339()],
        )?, &new.project_id)?;
        for peer in &new.peers {
            tx.execute(
                "INSERT INTO meeting_peers (meeting_id, agent, role, model) VALUES (?1, ?2, ?3, ?4)",
                params![id, state_text(peer.agent)?, peer.role, peer.model],
            )?;
        }
        let created = meeting_at(&tx, &id)?;
        tx.commit()?;
        Ok(created)
    }

    pub fn meeting_get(&self, id: &str) -> Result<Meeting> {
        meeting_at(&self.conn(), id)
    }

    pub fn meeting_list(&self) -> Result<Vec<Meeting>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id FROM meetings ORDER BY created_at DESC, id DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|id| meeting_at(&conn, &id?)).collect()
    }

    pub fn meeting_patch(&self, id: &str, patch: &MeetingPatch) -> Result<Meeting> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        changed(tx.execute(
            "UPDATE meetings SET state = coalesce(?2, state), round = coalesce(?3, round),
             round_limit = coalesce(?4, round_limit), extra_round_queued = coalesce(?5, extra_round_queued),
             token_budget = coalesce(?6, token_budget), warned_80 = coalesce(?7, warned_80),
             pause_reason = CASE WHEN ?8 THEN ?9 ELSE pause_reason END, head_commit = coalesce(?10, head_commit),
             minutes_turn_id = CASE WHEN ?11 THEN ?12 ELSE minutes_turn_id END,
             minutes_status = coalesce(?13, minutes_status), incomplete_discussion = coalesce(?14, incomplete_discussion),
             handoff_session_id = CASE WHEN ?15 THEN ?16 ELSE handoff_session_id END,
             rev = rev + 1, updated_at = ?17 WHERE id = ?1",
            params![id, patch.state.map(state_text).transpose()?, patch.round, patch.round_limit, patch.extra_round_queued,
                patch.token_budget.map(|value| value as i64), patch.warned_80,
                patch.pause_reason.is_some(), patch.pause_reason.as_ref().and_then(|value| value.as_deref()),
                patch.head_commit, patch.minutes_turn_id.is_some(), patch.minutes_turn_id.as_ref().and_then(|value| value.as_deref()),
                patch.minutes_status.map(state_text).transpose()?, patch.incomplete_discussion,
                patch.handoff_session_id.is_some(), patch.handoff_session_id.as_ref().and_then(|value| value.as_deref()),
                now_rfc3339()],
        )?, id)?;
        let saved = meeting_at(&tx, id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn meeting_delete(&self, id: &str) -> Result<()> {
        changed(
            self.conn()
                .execute("DELETE FROM meetings WHERE id = ?1", [id])?,
            id,
        )
    }

    pub fn attachment_insert(
        &self,
        meeting_id: &str,
        message_id: Option<&str>,
        files: &[MeetingAttachment],
    ) -> Result<()> {
        if files.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if let Some(id) = message_id {
            required(
                tx.query_row(
                    "SELECT 1 FROM meeting_messages WHERE id = ?1 AND meeting_id = ?2",
                    params![id, meeting_id],
                    |_| Ok(()),
                )
                .optional()?,
                id,
            )?;
        }
        insert_files(&tx, meeting_id, message_id, files)?;
        bump(&tx, meeting_id)?;
        Ok(tx.commit()?)
    }

    pub fn attachments_mark_delivered(&self, ids: &[String]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        update_related(
            &tx,
            ids,
            "UPDATE meeting_attachments SET delivered = 1 WHERE id = ?1 RETURNING meeting_id",
            |stmt, id| stmt.query_row([id], |row| row.get(0)),
        )?;
        Ok(tx.commit()?)
    }

    pub fn turn_insert(
        &self,
        meeting_id: &str,
        agent: AgentKind,
        round: u32,
        kind: TurnKind,
        attempt: u32,
    ) -> Result<MeetingTurn> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let id = new_id();
        let seq = next_seq(&tx, meeting_id)?;
        changed(tx.execute(
            "INSERT INTO meeting_turns (id, meeting_id, seq, agent, round, kind, status, attempt, started_at)
             SELECT ?1, meeting_id, ?3, agent, ?5, ?6, 'running', ?7, ?8
             FROM meeting_peers WHERE meeting_id = ?2 AND agent = ?4",
            params![id, meeting_id, seq, state_text(agent)?, round, state_text(kind)?, attempt, now_rfc3339()],
        )?, meeting_id)?;
        bump(&tx, meeting_id)?;
        let saved = turn_at(&tx, &id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn turn_set_text(&self, turn_id: &str, text: &str) -> Result<()> {
        changed(
            self.conn().execute(
                "UPDATE meeting_turns SET text = ?2 WHERE id = ?1 AND status = 'running'",
                params![turn_id, text],
            )?,
            turn_id,
        )
    }

    pub fn turn_set_wait(&self, turn_id: &str, wait: Option<QueueReason>) -> Result<MeetingTurn> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let meeting_id: String = required(tx.query_row(
            "UPDATE meeting_turns SET wait = ?2, status = CASE WHEN ?2 IS NULL THEN 'running' ELSE 'queued' END
             WHERE id = ?1 AND status IN ('queued', 'running') RETURNING meeting_id",
            params![turn_id, wait.map(state_text).transpose()?], |row| row.get(0),
        ).optional()?, turn_id)?;
        bump(&tx, &meeting_id)?;
        let saved = turn_at(&tx, turn_id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn turn_finish(
        &self,
        turn_id: &str,
        status: TurnStatus,
        text: &str,
        tokens: Option<u64>,
        error: Option<&str>,
        denials: &[MeetingDenial],
    ) -> Result<MeetingTurn> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let denials: Vec<_> = denials
            .iter()
            .map(|event| MeetingDenial {
                tool: event.tool.clone(),
                summary: event.summary.chars().take(200).collect(),
            })
            .collect();
        let result = tx.query_row(
            "UPDATE meeting_turns SET status = ?2, text = ?3, tokens = ?4, error = ?5, denials_json = ?6,
             wait = NULL, finished_at = ?7 WHERE id = ?1 RETURNING meeting_id",
            params![turn_id, state_text(status)?, text, tokens.map(|value| value as i64), error,
                serde_json::to_string(&denials).map_err(invalid_json)?, now_rfc3339()],
            |row| row.get::<_, String>(0),
        ).optional();
        let meeting_id = match result {
            Err(rusqlite::Error::SqliteFailure(details, _))
                if status == TurnStatus::Complete
                    && details.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE =>
            {
                return Err(CoreError::Conflict(
                    "meeting already has a complete answer for this turn".into(),
                ));
            }
            other => required(other?, turn_id)?,
        };
        bump(&tx, &meeting_id)?;
        let saved = turn_at(&tx, turn_id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn turns_of(&self, meeting_id: &str) -> Result<Vec<MeetingTurn>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{TURN_SELECT} WHERE t.meeting_id = ?1 ORDER BY t.seq"
        ))?;
        let rows = stmt.query_map([meeting_id], turn)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn page(
        &self,
        meeting_id: &str,
        before_seq: Option<u64>,
        limit: u32,
    ) -> Result<MeetingPage> {
        let conn = self.conn();
        let limit = limit.clamp(1, 100) as usize;
        let before = before_seq.and_then(|seq| i64::try_from(seq).ok());
        let mut stmt = conn.prepare(
            "SELECT id, seq, is_turn FROM (
                SELECT id, seq, 1 AS is_turn FROM meeting_turns WHERE meeting_id = ?1 AND (?2 IS NULL OR seq < ?2)
                UNION ALL
                SELECT id, seq, 0 AS is_turn FROM meeting_messages WHERE meeting_id = ?1 AND (?2 IS NULL OR seq < ?2)
             ) ORDER BY seq DESC LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![meeting_id, before, limit + 1], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut page = MeetingPage {
            turns: Vec::new(),
            messages: Vec::new(),
            next_before_seq: None,
        };
        if rows.len() > limit {
            page.next_before_seq = Some(rows[limit - 1].1);
        }
        for (id, _, is_turn) in rows.iter().take(limit).rev() {
            if *is_turn {
                page.turns.push(turn_at(&conn, id)?);
            } else {
                page.messages.push(message_at(&conn, id)?);
            }
        }
        Ok(page)
    }

    pub fn message_insert(
        &self,
        meeting_id: &str,
        target: &MeetingTarget,
        text: &str,
        files: &[MeetingAttachment],
    ) -> Result<MeetingMessage> {
        self.insert_message(meeting_id, target, text, files, false)
    }

    pub(crate) fn message_enqueue(
        &self,
        meeting_id: &str,
        target: &MeetingTarget,
        text: &str,
        files: &[MeetingAttachment],
    ) -> Result<MeetingMessage> {
        self.insert_message(meeting_id, target, text, files, true)
    }

    fn insert_message(
        &self,
        meeting_id: &str,
        target: &MeetingTarget,
        text: &str,
        files: &[MeetingAttachment],
        require_open: bool,
    ) -> Result<MeetingMessage> {
        let target = match target {
            MeetingTarget::All => "all",
            MeetingTarget::Peer {
                agent: AgentKind::Claude,
            } => "claude",
            MeetingTarget::Peer {
                agent: AgentKind::Codex,
            } => "codex",
            MeetingTarget::Peer {
                agent: AgentKind::Blank,
            } => return Err(CoreError::Invalid("invalid meeting message target".into())),
        };
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if require_open && !discussion_accepts_messages(discussion_position(&tx, meeting_id)?.0) {
            return Err(CoreError::Conflict(
                "meeting discussion is closed to messages".into(),
            ));
        }
        let id = new_id();
        let seq = next_seq(&tx, meeting_id)?;
        tx.execute(
            "INSERT INTO meeting_messages (id, meeting_id, seq, target, text, state, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6)",
            params![id, meeting_id, seq, target, text, now_rfc3339()],
        )?;
        insert_files(&tx, meeting_id, Some(&id), files)?;
        bump(&tx, meeting_id)?;
        let saved = message_at(&tx, &id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn messages_of(&self, meeting_id: &str) -> Result<Vec<MeetingMessage>> {
        messages_at(&self.conn(), meeting_id, None)
    }

    pub(crate) fn deliver_meeting_messages(
        &self,
        data_dir: &Path,
        meeting_id: &str,
        boundary_round: u32,
    ) -> Result<Vec<MeetingMessage>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if boundary_round == 0
            || discussion_position(&tx, meeting_id)? != (MeetingState::Running, boundary_round)
        {
            return Ok(Vec::new());
        }
        let mut messages = messages_at(&tx, meeting_id, Some("queued"))?;
        if messages.is_empty() {
            return Ok(messages);
        }
        let files: Vec<_> = messages
            .iter()
            .flat_map(|msg| msg.attachments.iter().cloned())
            .collect();
        crate::meeting::evidence::deliver_then(data_dir, meeting_id, &files, || {
            for message in &mut messages {
                tx.execute(
                    "UPDATE meeting_attachments SET delivered = 1 WHERE message_id = ?1",
                    [&message.id],
                )?;
                tx.execute(
                    "UPDATE meeting_messages SET state = 'delivered', delivered_round = ?2 WHERE id = ?1",
                    params![message.id, boundary_round],
                )?;
                message.state = MessageState::Delivered;
                message.delivered_round = Some(boundary_round);
                for file in &mut message.attachments {
                    file.delivered = true;
                }
            }
            bump(&tx, meeting_id)?;
            tx.commit()?;
            Ok(messages)
        })
    }

    pub(crate) fn unanswered_meeting_messages(&self, meeting_id: &str) -> Result<u32> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        discussion_position(&tx, meeting_id)?;
        let changed = tx.execute(
            "UPDATE meeting_messages SET state = 'unanswered' WHERE meeting_id = ?1 AND state = 'queued'",
            [meeting_id],
        )?;
        let count = u32::try_from(changed)
            .map_err(|_| CoreError::Invalid("too many queued meeting messages".into()))?;
        if count > 0 {
            bump(&tx, meeting_id)?;
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn message_set_state(
        &self,
        ids: &[String],
        state: MessageState,
        delivered_round: Option<u32>,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let state = state_text(state)?;
        update_related(&tx, ids,
            "UPDATE meeting_messages SET state = ?2, delivered_round = ?3 WHERE id = ?1 RETURNING meeting_id",
            |stmt, id| stmt.query_row(params![id, state, delivered_round], |row| row.get(0)),
        )?;
        Ok(tx.commit()?)
    }

    pub fn peer_ref(&self, meeting_id: &str, agent: AgentKind) -> Result<Option<String>> {
        required(
            self.conn()
                .query_row(
                    "SELECT cli_ref FROM meeting_peers WHERE meeting_id = ?1 AND agent = ?2",
                    params![meeting_id, state_text(agent)?],
                    |row| row.get(0),
                )
                .optional()?,
            meeting_id,
        )
    }

    pub fn peer_set_ref(
        &self,
        meeting_id: &str,
        agent: AgentKind,
        cli_ref: Option<&str>,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        changed(
            tx.execute(
                "UPDATE meeting_peers SET cli_ref = ?3 WHERE meeting_id = ?1 AND agent = ?2",
                params![meeting_id, state_text(agent)?, cli_ref],
            )?,
            meeting_id,
        )?;
        bump(&tx, meeting_id)?;
        Ok(tx.commit()?)
    }
}
