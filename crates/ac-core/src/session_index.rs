use crate::{db::Db, settings::SettingsService, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Hit {
    pub session_id: String,
    pub title: String,
    pub snippet: String,
    pub at: String,
}

pub struct SessionIndex {
    db: Arc<Db>,
    settings: Arc<SettingsService>,
}

impl SessionIndex {
    pub fn new(db: Arc<Db>, settings: Arc<SettingsService>) -> Self {
        Self { db, settings }
    }
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Hit>> {
        if limit == 0 || !self.settings.get()?.usage.session_search {
            return Ok(vec![]);
        }
        // Quote words so user text never becomes FTS operators or invalid MATCH syntax.
        let terms: Vec<_> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(|word| format!("\"{word}\""))
            .collect();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.db.conn();
        let mut stmt = conn.prepare(
            "WITH matches AS (
               SELECT session_id, at, snippet(session_search_index, 3, '', '', '…', 32) AS excerpt,
                      rank AS score
               FROM session_search_index WHERE session_search_index MATCH ?1
             ), ranked AS (
               SELECT *, row_number() OVER (PARTITION BY session_id ORDER BY score, at DESC) AS n
               FROM matches
             )
             SELECT s.id, s.title, ranked.excerpt, ranked.at
             FROM ranked JOIN sessions s ON s.id = ranked.session_id
             WHERE n = 1 ORDER BY score, ranked.at DESC, s.id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![terms.join(" AND "), limit.min(1000) as i64], |r| {
            Ok(Hit {
                session_id: r.get(0)?,
                title: r.get(1)?,
                snippet: r.get(2)?,
                at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn clear_index(&self) -> Result<()> {
        self.db
            .conn()
            .execute("DELETE FROM session_search_index", [])?;
        Ok(())
    }
}

/// Runs in the settings transaction: enabling backfills, disabling removes the searchable copy.
pub(crate) fn set_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    conn.execute("DELETE FROM session_search_index", [])?;
    if enabled {
        conn.execute(
            "INSERT INTO session_search_index(session_id, seq, at, text)
                      SELECT session_id, seq, at, text FROM session_search_text WHERE text <> ''",
            [],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::RecordingSink, model::SettingsPatch, settings_blocks::UsageSettings};
    use rusqlite::params;
    use serde_json::json;

    fn service() -> SessionIndex {
        let db = Arc::new(Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/ours','folder','red','t'); INSERT INTO hosts(id,kind,name) VALUES ('local','local','local'); INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES ('s','p','local','Login fix','triton','claude','chat','sleeping','t','t');").unwrap();
        let settings = Arc::new(SettingsService::new(db.clone(), RecordingSink::new()));
        SessionIndex::new(db, settings)
    }
    fn enable(svc: &SessionIndex, enabled: bool) {
        svc.settings
            .set(SettingsPatch {
                usage: Some(UsageSettings {
                    session_search: enabled,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
    }
    fn append(svc: &SessionIndex, seq: i64, text: &str) {
        svc.db.conn().execute("INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',?1,'2026-11-18T12:00:00Z',?2)", params![seq, json!({"type":"assistant_text","id":seq.to_string(),"text":text}).to_string()]).unwrap();
    }

    // S-SE-14
    #[test]
    fn se_search_indexes_existing_and_new_transcript_text_and_clears() {
        let svc = service();
        append(&svc, 1, "We fixed the login timeout yesterday.");
        assert!(svc.search("timeout", 20).unwrap().is_empty());
        enable(&svc, true);
        let hits = svc.search("timeout", 20).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].session_id, "s");
        assert_eq!(hits[0].title, "Login fix");
        assert!(hits[0].snippet.contains("timeout"));
        assert_eq!(hits[0].at, "2026-11-18T12:00:00Z");
        append(&svc, 2, "The regression is now covered.");
        assert_eq!(svc.search("regression", 20).unwrap().len(), 1);
        svc.clear_index().unwrap();
        assert!(svc.search("timeout", 20).unwrap().is_empty());
        let count: i64 = svc
            .db
            .conn()
            .query_row("SELECT count(*) FROM transcript", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2, "clearing search must preserve conversations");
    }

    // S-SE-14
    #[test]
    fn se_search_turning_off_removes_index_and_stops_new_index_writes() {
        let svc = service();
        enable(&svc, true);
        append(&svc, 1, "private word");
        assert_eq!(svc.search("private", 20).unwrap().len(), 1);
        enable(&svc, false);
        append(&svc, 2, "private again");
        assert!(svc.search("private", 20).unwrap().is_empty());
        let count: i64 = svc
            .db
            .conn()
            .query_row("SELECT count(*) FROM session_search_index", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
        enable(&svc, true);
        assert_eq!(
            svc.search("private", 20).unwrap().len(),
            1,
            "one hit per session"
        );
    }

    // S-SE-14
    #[test]
    fn se_search_treats_input_as_text_honors_limit_and_removes_deleted_sessions() {
        let svc = service();
        enable(&svc, true);
        append(&svc, 1, "hello world");
        append(&svc, 2, "hello again");
        assert!(svc.search("", 20).unwrap().is_empty());
        assert!(svc.search("hello", 0).unwrap().is_empty());
        assert!(svc.search("\" OR * : --", 20).is_ok());
        assert_eq!(svc.search("hello", 1).unwrap().len(), 1);
        svc.db
            .conn()
            .execute("DELETE FROM sessions WHERE id='s'", [])
            .unwrap();
        assert!(svc.search("hello", 20).unwrap().is_empty());
        assert_eq!(
            svc.db
                .conn()
                .query_row("SELECT count(*) FROM session_search_index", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    // S-SE-14
    #[test]
    fn se_search_indexes_questions_answers_and_updates_without_stale_text() {
        let svc = service();
        enable(&svc, true);
        for (seq, event) in [
            (
                1,
                json!({"type":"question_asked","questions":[{"question":"Should we retry the connection?"}]}),
            ),
            (
                2,
                json!({"type":"question_resolved","answers":[["Use exponential backoff"]]}),
            ),
            (
                3,
                json!({"type":"tool_started","input":{"command":"cargo test"}}),
            ),
        ] {
            svc.db.conn().execute("INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',?1,'2026-11-18T12:00:00Z',?2)", params![seq, event.to_string()]).unwrap();
        }
        assert_eq!(svc.search("connection", 10).unwrap().len(), 1);
        assert_eq!(svc.search("backoff", 10).unwrap().len(), 1);
        assert_eq!(svc.search("cargo", 10).unwrap().len(), 1);
        svc.db
            .conn()
            .execute(
                "UPDATE transcript SET event_json=?1 WHERE session_id='s' AND seq=1",
                [json!({"type":"assistant_text","text":"The replacement succeeded"}).to_string()],
            )
            .unwrap();
        assert!(svc.search("connection", 10).unwrap().is_empty());
        assert_eq!(svc.search("replacement", 10).unwrap().len(), 1);
    }
}
