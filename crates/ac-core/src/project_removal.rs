use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::PoisonError,
};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::{
    error::ErrorCode,
    events::CoreEvent,
    model::{ProjectRemovalPreview, ProjectRemovalResult, Session},
    pty::PtyInfo,
    sessions::terminal::{tab_key, terminal_key},
    Core, CoreError, Result,
};

struct Review {
    preview: ProjectRemovalPreview,
    terminal_tabs: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize)]
struct RuntimeIdentity {
    chat_generation: Option<String>,
    terminals: BTreeMap<String, Option<PtyInfo>>,
}

fn review(conn: &Connection, id: &str) -> Result<Review> {
    let project_exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?;
    if !project_exists {
        return Err(CoreError::NotFound(format!("project {id}")));
    }
    let mut session_query =
        conn.prepare("SELECT id FROM sessions WHERE project_id = ?1 ORDER BY id")?;
    let session_ids = session_query
        .query_map([id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut token = DefaultHasher::new();
    (id, &session_ids).hash(&mut token);
    let mut queue_query = conn.prepare(
        "SELECT q.id, q.session_id, q.text, q.attachments_json FROM queued_messages q
         JOIN sessions s ON s.id = q.session_id WHERE s.project_id = ?1 ORDER BY q.id",
    )?;
    let mut queue = queue_query.query([id])?;
    let mut queued_messages = 0u32;
    while let Some(row) = queue.next()? {
        for column in 0..4 {
            row.get::<_, String>(column)?.hash(&mut token);
        }
        queued_messages += 1;
    }
    queued_messages.hash(&mut token);

    let mut transcript_query = conn.prepare(
        "SELECT t.session_id, t.seq FROM transcript t JOIN sessions s ON s.id = t.session_id
         WHERE s.project_id = ?1 ORDER BY t.session_id, t.seq",
    )?;
    let mut transcript = transcript_query.query([id])?;
    let mut transcript_items = 0u32;
    while let Some(row) = transcript.next()? {
        (row.get::<_, String>(0)?, row.get::<_, i64>(1)?).hash(&mut token);
        transcript_items += 1;
    }
    transcript_items.hash(&mut token);

    let mut tabs_query = conn.prepare(
        "SELECT t.session_id, t.id FROM workspace_tabs t JOIN sessions s ON s.id = t.session_id
         WHERE s.project_id = ?1 AND t.kind = 'terminal' ORDER BY t.id",
    )?;
    let mut tabs = tabs_query.query([id])?;
    let mut terminal_tabs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    while let Some(row) = tabs.next()? {
        terminal_tabs
            .entry(row.get(0)?)
            .or_default()
            .push(tab_key(&row.get::<_, String>(1)?));
    }
    terminal_tabs.hash(&mut token);
    Ok(Review {
        preview: ProjectRemovalPreview {
            token: format!("{:016x}", token.finish()),
            session_ids,
            queued_messages,
            transcript_items,
        },
        terminal_tabs,
    })
}

fn stale() -> CoreError {
    CoreError::coded(
        ErrorCode::SessionChangedDuringDeletion,
        "Project removal preview changed",
    )
}

fn journal_format_error() -> CoreError {
    CoreError::coded(ErrorCode::Internal, "Invalid project removal journal entry")
}

impl Core {
    pub fn project_remove_preview(&self, id: &str) -> Result<ProjectRemovalPreview> {
        Ok(review(&self.db.conn(), id)?.preview)
    }

    /// Commit the reviewed data loss before touching any runtime.
    pub fn remove_project(&self, id: &str, token: &str) -> Result<ProjectRemovalResult> {
        let _reservation = self
            .sessions
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut reviewed = review(&self.db.conn(), id)?;
        if reviewed.preview.token != token {
            return Err(stale());
        }
        let mut sessions: Vec<_> = self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| s.project_id == id)
            .collect();
        sessions.sort_by(|a, b| a.id.cmp(&b.id));
        if !sessions
            .iter()
            .map(|s| &s.id)
            .eq(&reviewed.preview.session_ids)
        {
            return Err(stale());
        }
        for session in &sessions {
            if self.sessions.remote_worktree_repo(session)?.is_some() {
                return Err(CoreError::Invalid(
                    "Delete owned remote sessions before removing the project".into(),
                ));
            }
        }

        let keys: Vec<Vec<String>> = sessions
            .iter()
            .map(|session| {
                let mut keys = reviewed
                    .terminal_tabs
                    .remove(&session.id)
                    .unwrap_or_default();
                keys.extend([session.id.clone(), terminal_key(session)]);
                keys.sort_unstable();
                keys.dedup();
                keys
            })
            .collect();
        let terminal_locks: Vec<_> = keys
            .iter()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let (captured, lost_changed) = self.terminal.with_project_removal_locks(&terminal_locks, || {
            self.chat.with_project_removal_locks(&reviewed.preview.session_ids, || {
                let running: BTreeMap<_, _> = self.pty.list().into_iter().map(|mut pty| {
                    pty.title = None;
                    (pty.id.clone(), pty)
                }).collect();
                let captured: Vec<_> = sessions.iter().zip(keys).map(|(session, keys)| RuntimeIdentity {
                    chat_generation: self.chat.project_removal_generation(&session.id),
                    terminals: keys.into_iter().map(|key| {
                        let identity = running.get(&key).cloned();
                        (key, identity)
                    }).collect(),
                }).collect();
                let lost_changed = self.projects.remove_with(id, |tx| {
                    if review(tx, id)?.preview.token != token {
                        return Err(stale());
                    }
                    let remote_owned: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM sessions s JOIN worktrees w ON w.id = s.worktree_id
                         WHERE s.project_id = ?1 AND w.remote_repo_path IS NOT NULL)",
                        [id], |row| row.get(0),
                    )?;
                    if remote_owned {
                        return Err(CoreError::Invalid("Delete owned remote sessions before removing the project".into()));
                    }
                    for (session, runtime) in sessions.iter().zip(&captured) {
                        let json = serde_json::to_string(runtime).map_err(|_| journal_format_error())?;
                        tx.execute(
                            "INSERT INTO project_removal_journal VALUES (?1, ?2, ?3)",
                            params![id, session.id, json],
                        )?;
                    }
                    Ok(())
                })?;
                Ok((captured, lost_changed))
            })
        })?;

        let mut cleanup_pending = false;
        for (session, runtime) in sessions.iter().zip(captured) {
            if let Err(error) = self.finish_project_removal(id, &session.id, runtime, Some(session))
            {
                tracing::warn!(%error, "Project removal cleanup is pending");
                cleanup_pending = true;
                self.sink.emit(CoreEvent::SessionRemoved {
                    id: session.id.clone(),
                });
            }
        }
        if let Err(error) = self.projects.announce_removal(lost_changed) {
            tracing::warn!(%error, "Could not announce committed project removal");
        }
        Ok(ProjectRemovalResult { cleanup_pending })
    }

    fn finish_project_removal(
        &self,
        project: &str,
        id: &str,
        runtime: RuntimeIdentity,
        session: Option<&Session>,
    ) -> Result<()> {
        let mut failure = self
            .chat
            .stop_removed_project_chat(id, runtime.chat_generation.as_deref())
            .err();
        for (key, identity) in runtime.terminals {
            if let Err(error) = self
                .terminal
                .stop_removed_project_terminal(&key, identity.as_ref())
            {
                failure.get_or_insert(error);
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        self.chat.forget(id);
        if let Some(session) = session {
            self.sessions.forget_removed(session)?;
        }
        self.db.conn().execute(
            "DELETE FROM project_removal_journal WHERE project_id = ?1 AND session_id = ?2",
            [project, id],
        )?;
        Ok(())
    }

    pub(crate) fn resume_project_removals(&self) {
        let load = || -> Result<Vec<(String, String, String)>> {
            let conn = self.db.conn();
            let mut statement = conn.prepare(
                "SELECT project_id, session_id, runtime_json FROM project_removal_journal",
            )?;
            let rows =
                statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        };
        match load() {
            Ok(entries) => {
                for (project, id, json) in entries {
                    let result = serde_json::from_str(&json)
                        .map_err(|_| journal_format_error())
                        .and_then(|runtime| {
                            self.finish_project_removal(&project, &id, runtime, None)
                        });
                    if let Err(error) = result {
                        tracing::warn!(%error, "Project removal cleanup is pending");
                    }
                }
            }
            Err(error) => tracing::warn!(%error, "Could not read project removal journal"),
        }
    }
}
