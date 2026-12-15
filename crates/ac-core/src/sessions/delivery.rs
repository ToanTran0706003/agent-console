//! The transcript supplies ordering. Only a confirmed writer can settle an attempt.
use super::SessionService;
use crate::agents::event::{AgentEvent, PermissionDecision};
use crate::events::{CoreEvent, EventSink};
use crate::ids::new_id;
use crate::model::{DeliveryItem, DeliveryRetry, DeliveryRow, MessageDeliveryState, SessionMode};
use crate::{Core, CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) enum Response {
    Permission(PermissionDecision),
    Question(Option<Vec<Vec<String>>>),
}

#[derive(Default, Clone, Copy)]
pub(super) struct Origin<'a> {
    pub direct: bool,
    pub client: Option<&'a str>,
    pub parent: Option<&'a str>,
}

pub(super) fn conflict() -> CoreError {
    CoreError::Conflict("delivery is no longer available".into())
}

impl Origin<'_> {
    pub fn claim(&self, conn: &Connection, session: &str) -> Result<()> {
        let Some(parent) = self.parent else {
            return Ok(());
        };
        let claimed = conn.execute(
            "UPDATE delivery SET discarded=1
             WHERE id=?1 AND session_id=?2 AND discarded=0 AND state!='delivered'",
            params![parent, session],
        )?;
        if claimed != 1 {
            return Err(conflict());
        }
        Ok(())
    }
}

pub(super) fn existing(conn: &Connection, session: &str, client: &str) -> Result<Option<bool>> {
    Ok(conn
        .query_row(
            "SELECT state='delivered' FROM delivery WHERE session_id=?1 AND client_id=?2",
            [session, client],
            |r| r.get(0),
        )
        .optional()?)
}

pub(super) fn confirm(conn: &Connection, id: &str) -> Result<()> {
    if conn.execute(
        "UPDATE delivery SET state='delivered',error=NULL WHERE id=?1 AND state='attempted'",
        [id],
    )? != 1
    {
        return Err(conflict());
    }
    Ok(())
}

impl SessionService {
    pub(super) fn delivery_changed(&self, session: &str) {
        self.sink.emit(CoreEvent::DeliveryChanged {
            session_id: session.into(),
        });
    }

    pub(super) fn record_message(
        &self,
        session: &str,
        run: &str,
        text: &str,
        files: &[String],
        steered: bool,
        origin: Origin<'_>,
    ) -> Result<String> {
        let id = new_id();
        let attachments = serde_json::to_string(files).map_err(|_| conflict())?;
        let event = AgentEvent::UserMessage {
            text: text.into(),
            attachments: files.to_vec(),
            steered,
        };
        self.append_event_after_commit(
            session, event, None,
            |tx,seq| {
                origin.claim(tx,session)?;
                tx.execute(
                    "INSERT INTO delivery(id,session_id,seq,run_token,state,text,attachments,steered,client_id,parent_id)
                     VALUES (?1,?2,?3,?4,'attempted',?5,?6,?7,?8,?9)",
                    params![id,session,seq,run,text,attachments,steered,origin.client,origin.parent],
                )?;
                Ok(())
            },
            |_| {},
        )?;
        Ok(id)
    }

    pub(super) fn settle_delivery(
        &self,
        session: &str,
        id: &str,
        result: &Result<()>,
        unsent: bool,
    ) -> Result<()> {
        let saved = match result {
            Ok(()) => confirm(&self.db.conn(), id),
            // A proven zero-byte failure permits the original client to submit again (S-RS-13).
            Err(_) if unsent => self
                .db
                .conn()
                .execute(
                    "UPDATE delivery SET state='failed',client_id=NULL,error='m33.deliveryFailed'
                 WHERE id=?1 AND state='attempted'",
                    [id],
                )
                .map(|_| ())
                .map_err(CoreError::from),
            Err(_) => Ok(()),
        };
        self.delivery_changed(session);
        saved
    }
}

fn item(r: &rusqlite::Row<'_>) -> rusqlite::Result<DeliveryItem> {
    Ok(DeliveryItem {
        id: r.get(0)?,
        session_id: r.get(1)?,
        request_id: r.get(2)?,
        state: match r.get::<_, String>(3)?.as_str() {
            "delivered" => MessageDeliveryState::Delivered,
            "failed" => MessageDeliveryState::Failed,
            _ => MessageDeliveryState::Attempted,
        },
        error: r.get(4)?,
    })
}

impl Core {
    pub fn delivery_list(&self, session_id: &str) -> Result<Vec<DeliveryRow>> {
        let rows = {
            let conn = self.db.conn();
            let mut stmt = conn.prepare("SELECT id,session_id,request_id,state,error,seq,run_token,ask_token,secret FROM delivery
                WHERE session_id=?1 AND discarded=0 AND state!='delivered' ORDER BY seq,rowid")?;
            let rows = stmt
                .query_map([session_id], |r| {
                    Ok((
                        item(r)?,
                        r.get(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, bool>(8)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        Ok(rows
            .into_iter()
            .map(|(item, seq, run, token, secret)| {
                let retry = match &item.request_id {
                    Some(req) if !self.chat.live_ask(session_id, req, &run, token.as_deref()) => {
                        DeliveryRetry::Ended
                    }
                    Some(_) if secret => DeliveryRetry::Reenter,
                    _ => DeliveryRetry::Retry,
                };
                DeliveryRow { item, seq, retry }
            })
            .collect())
    }

    pub fn delivery_discard(&self, id: &str) -> Result<()> {
        let session: String = self.db.conn().query_row(
            "UPDATE delivery SET discarded=1
             WHERE id=?1 AND discarded=0 AND state!='delivered' RETURNING session_id",
            [id],
            |r| r.get(0),
        )?;
        self.sessions.delivery_changed(&session);
        Ok(())
    }

    pub fn delivery_retry(&self, id: &str) -> Result<DeliveryItem> {
        let (session, request, run, token, secret, response, text, files, steered) =
            self.db.conn().query_row(
                "SELECT session_id,request_id,run_token,ask_token,secret,response,text,attachments,steered
                 FROM delivery WHERE id=?1 AND discarded=0 AND state!='delivered'",
                [id],
                |r| Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, bool>(8)?,
                )),
            ).optional()?.ok_or_else(conflict)?;
        let result = if let Some(req) = request {
            if !self.chat.live_ask(&session, &req, &run, token.as_deref()) {
                return Err(conflict());
            }
            if secret {
                return Err(CoreError::Invalid("Answer this question again".into()));
            }
            let answer =
                serde_json::from_str(&response.ok_or_else(conflict)?).map_err(|_| conflict())?;
            self.chat.retry_answer(
                &session,
                &req,
                token.as_deref().ok_or_else(conflict)?,
                answer,
                id,
            )
        } else if self.sessions.get(&session)?.mode == SessionMode::Terminal {
            self.send_terminal_attempt(&session, &text, Some(id))
        } else {
            self.chat.retry_message(
                &session,
                &text,
                serde_json::from_str(&files).map_err(|_| conflict())?,
                steered,
                id,
            )
        };
        let child = self
            .db
            .conn()
            .query_row(
                "SELECT id,session_id,request_id,state,error FROM delivery WHERE parent_id=?1",
                [id],
                item,
            )
            .optional()?;
        match child {
            Some(child) => Ok(child),
            None => {
                result?;
                Err(conflict())
            }
        }
    }

    pub(crate) fn send_terminal_attempt(
        &self,
        session: &str,
        text: &str,
        parent: Option<&str>,
    ) -> Result<()> {
        let current = self.sessions.get(session)?;
        if current.mode != SessionMode::Terminal || current.agent == crate::model::AgentKind::Blank
        {
            return Err(super::input_guard::refused());
        }
        let run = self.terminal.delivery_token(session);
        let id = self.sessions.record_message(
            session,
            &run,
            text,
            &[],
            false,
            Origin {
                parent,
                client: None,
                direct: false,
            },
        )?;
        let result = self.terminal.send_text_for_run(&current, text, &run);
        let unsent = result.as_ref().is_err_and(|e| {
            e.code() == crate::error::ErrorCode::InputRefusedPrompt || crate::agents::is_unsent(e)
        });
        self.sessions
            .settle_delivery(session, &id, &result, unsent)?;
        result
    }
}
