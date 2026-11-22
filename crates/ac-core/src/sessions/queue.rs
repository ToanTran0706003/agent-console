use std::sync::Arc;

use rusqlite::{params, OptionalExtension};

use crate::{db::Db, ids::new_id, model::QueuedMessage, Result};

pub struct QueueStore {
    db: Arc<Db>,
}

const SELECT: &str = "SELECT id, session_id, position, text, attachments_json FROM queued_messages";

fn row_message(row: &rusqlite::Row<'_>) -> rusqlite::Result<QueuedMessage> {
    let attachments: String = row.get(4)?;
    Ok(QueuedMessage {
        id: row.get(0)?,
        session_id: row.get(1)?,
        position: row.get(2)?,
        text: row.get(3)?,
        attachments: serde_json::from_str(&attachments).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                4,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
    })
}

impl QueueStore {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    pub fn push(
        &self,
        session_id: &str,
        text: &str,
        attachments: &[String],
    ) -> Result<QueuedMessage> {
        self.push_claimed(session_id, text, attachments, None)
    }

    /// Move a claimed worker task into the message ledger in the same commit.
    pub(crate) fn push_claimed(
        &self,
        session_id: &str,
        text: &str,
        attachments: &[String],
        claim: Option<(&str, &str)>,
    ) -> Result<QueuedMessage> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        if let Some((id, owner)) = claim {
            if tx.execute(
                "DELETE FROM team_pending WHERE id=?1 AND owner=?2 AND kind='worker'",
                params![id, owner],
            )? == 0
            {
                return Err(crate::CoreError::Conflict(
                    "worker claim was withdrawn".into(),
                ));
            }
        }
        let position = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM queued_messages WHERE session_id = ?1",
            [session_id],
            |row| row.get(0),
        )?;
        let queued = QueuedMessage {
            id: new_id(),
            session_id: session_id.into(),
            position,
            text: text.into(),
            attachments: attachments.to_vec(),
        };
        tx.execute(
            "INSERT INTO queued_messages(id, session_id, position, text, attachments_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![queued.id, session_id, position, text, serde_json::to_string(attachments).expect("string array")],
        )?;
        tx.execute(
            "INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at)
             SELECT ?1,s.team_lead_id,'message',s.id,
               (SELECT COALESCE(MAX(ord),-1)+1 FROM team_pending WHERE lead_id=s.team_lead_id AND kind='message'),?2,?3 FROM sessions s
             WHERE s.id=?4 AND s.team_role='worker' AND s.team_lead_id IS NOT NULL",
            params![
                queued.id,
                serde_json::to_string(&queued).expect("queued data serializes"),
                crate::ids::now_rfc3339(),
                session_id
            ],
        )?;
        tx.commit()?;
        Ok(queued)
    }

    pub fn list(&self, session_id: &str) -> Result<Vec<QueuedMessage>> {
        let conn = self.db.conn();
        let mut statement =
            conn.prepare(&format!("{SELECT} WHERE session_id = ?1 ORDER BY position"))?;
        let messages = statement
            .query_map([session_id], row_message)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(messages)
    }

    pub fn remove(&self, session_id: &str, id: &str) -> Result<()> {
        self.delivered(session_id, id)
    }

    pub(crate) fn is_sending(&self, id: &str) -> Result<bool> {
        Ok(self.db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.sending:' || ?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn is_team_message(&self, id: &str) -> Result<bool> {
        Ok(self.db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM team_pending WHERE kind='message' AND id=?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    /// Commit before handing stored work to a runtime. An uncertain send is never retried automatically.
    pub(crate) fn mark_sending(&self, id: &str) -> Result<bool> {
        Ok(self.db.conn().execute(
            "INSERT OR IGNORE INTO settings(key,value_json) VALUES ('team.sending:' || ?1,'true')",
            [id],
        )? != 0)
    }

    /// Successful delivery and explicit user removal both retire the work atomically.
    pub(crate) fn delivered(&self, session_id: &str, id: &str) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM queued_messages WHERE session_id=?1 AND id=?2",
            params![session_id, id],
        )?;
        tx.execute(
            "DELETE FROM team_pending WHERE kind='message' AND worker_id=?1 AND id=?2",
            params![session_id, id],
        )?;
        tx.execute("DELETE FROM settings WHERE key='team.sending:' || ?2 AND NOT EXISTS(SELECT 1 FROM queued_messages WHERE id=?2) AND NOT EXISTS(SELECT 1 FROM team_pending WHERE id=?2)", params![session_id, id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn pop_front(&self, session_id: &str) -> Result<Option<QueuedMessage>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let message = tx
            .query_row(
                &format!("{SELECT} WHERE session_id = ?1 ORDER BY position LIMIT 1"),
                [session_id],
                row_message,
            )
            .optional()?;
        if let Some(message) = &message {
            tx.execute("DELETE FROM queued_messages WHERE id = ?1", [&message.id])?;
        }
        tx.commit()?;
        Ok(message)
    }

    pub fn clear(&self, session_id: &str) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM settings WHERE key IN (SELECT 'team.sending:' || id FROM queued_messages WHERE session_id=?1)", [session_id])?;
        tx.execute(
            "DELETE FROM queued_messages WHERE session_id = ?1",
            [session_id],
        )?;
        tx.execute(
            "DELETE FROM team_pending WHERE kind='message' AND worker_id=?1",
            [session_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Upgrade old queues once at core open, without sending or changing ids.
    pub(crate) fn backfill(db: &Db) -> Result<()> {
        let mut conn = db.conn();
        let tx = conn.transaction()?;
        let messages: Vec<QueuedMessage> = {
            // Legacy rows have no creation timestamp comparable to the ledger.
            // Keep existing ord values and append legacy messages in enqueue (rowid) order across workers.
            let mut stmt = tx.prepare(&format!("{SELECT} WHERE session_id IN (SELECT id FROM sessions WHERE team_role='worker' AND team_lead_id IS NOT NULL) ORDER BY rowid"))?;
            let rows = stmt
                .query_map([], row_message)?
                .collect::<rusqlite::Result<_>>()?;
            rows
        };
        for message in messages {
            tx.execute(
                "INSERT OR IGNORE INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at)
                 SELECT ?1,s.team_lead_id,'message',s.id,
                 (SELECT COALESCE(MAX(ord),-1)+1 FROM team_pending WHERE lead_id=s.team_lead_id AND kind='message'),?2,?3
                 FROM sessions s WHERE s.id=?4 AND s.team_role='worker' AND s.team_lead_id IS NOT NULL",
                params![message.id, serde_json::to_string(&message).expect("queued data serializes"), crate::ids::now_rfc3339(), message.session_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_store_orders_and_pops() {
        let q = QueueStore::new(Arc::new(Db::open_in_memory().unwrap()));
        q.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','red','now');
            INSERT INTO hosts(id,kind,name) VALUES ('local','local','Local');
            INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES
            ('s1','p','local','one','one','claude','chat','starting','now','now'),
            ('s2','p','local','two','two','claude','chat','starting','now','now');").unwrap();
        let a = q.push("s1", "one", &["C:/work/ế.md".into()]).unwrap();
        let b = q.push("s1", "two", &[]).unwrap();
        let other = q.push("s2", "other", &[]).unwrap();
        assert_eq!(b.position, a.position + 1);
        assert_eq!(q.list("s1").unwrap(), [a.clone(), b.clone()]);
        q.remove("s2", &a.id).unwrap();
        assert_eq!(q.pop_front("s1").unwrap(), Some(a));
        let c = q.push("s1", "three", &[]).unwrap();
        assert_eq!(c.position, b.position + 1);
        q.remove("s1", &b.id).unwrap();
        assert_eq!(q.list("s1").unwrap(), [c]);
        q.clear("s1").unwrap();
        assert!(q.pop_front("s1").unwrap().is_none());
        assert_eq!(q.pop_front("s2").unwrap(), Some(other));
        assert!(q.push("missing", "no orphan", &[]).is_err());
    }
}
