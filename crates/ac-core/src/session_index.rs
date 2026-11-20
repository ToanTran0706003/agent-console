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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionSearchStatus {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    #[ts(type = "number")]
    pub searchable_sessions: u64,
    #[serde(default)]
    pub backfill_complete: bool,
}

pub struct SessionIndex {
    db: Arc<Db>,
    settings: Arc<SettingsService>,
}

const STATUS_SQL: &str = "SELECT (SELECT count(*) FROM sessions s WHERE EXISTS (
             SELECT 1 FROM session_search_rows r
             WHERE r.session_id = s.id)),
            upper_rowid IS NOT NULL AND cursor >= upper_rowid
     FROM session_search_progress WHERE id=1";

impl SessionIndex {
    pub fn new(db: Arc<Db>, settings: Arc<SettingsService>) -> Self {
        Self { db, settings }
    }

    /// Read only: one result row from DB metadata, no file discovery or backfill work.
    pub fn status(&self) -> Result<SessionSearchStatus> {
        let conn = self.db.conn();
        let enabled: bool = conn.query_row("SELECT coalesce((SELECT json_extract(value_json, '$.session_search') FROM settings WHERE key='usage'), 0)", [], |r| r.get(0))?;
        if !enabled {
            return Ok(SessionSearchStatus::default());
        }
        Ok(conn.query_row(STATUS_SQL, [], |r| {
            Ok(SessionSearchStatus {
                enabled,
                searchable_sessions: r.get(0)?,
                backfill_complete: r.get(1)?,
            })
        })?)
    }
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Hit>> {
        if limit == 0 || !self.settings.get()?.usage.session_search {
            return Ok(vec![]);
        }
        // Quote words so user text never becomes FTS operators or invalid MATCH syntax.
        let mut terms: Vec<_> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(|word| format!("\"{word}\""))
            .collect();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        terms.last_mut().unwrap().push('*');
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
}

/// Runs in the settings transaction; rebuilding starts only after commit.
pub(crate) fn reset_index(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM session_search_index", [])?;
    conn.execute("DELETE FROM session_search_rows", [])?;
    conn.execute(
        "UPDATE session_search_progress SET cursor = 0, upper_rowid = NULL WHERE id = 1",
        [],
    )?;
    Ok(())
}

/// Completed indexes need only this singleton lookup at startup, never a transcript scan.
pub(crate) fn needs_backfill(db: &Db) -> Result<bool> {
    Ok(db.conn().query_row(
        "SELECT (upper_rowid IS NULL OR cursor < upper_rowid)
         FROM session_search_progress WHERE id = 1",
        [],
        |r| r.get(0),
    )?)
}

/// Release the shared connection between bounded transactions so opt-out can interrupt.
pub(crate) fn backfill(db: &Db, mut after_chunk: impl FnMut(usize)) -> Result<()> {
    loop {
        let rows = {
            let mut conn = db.conn();
            let tx = conn.transaction()?;
            let enabled: bool = tx.query_row("SELECT coalesce((SELECT json_extract(value_json, '$.session_search') FROM settings WHERE key='usage'), 0)", [], |r| r.get(0))?;
            if !enabled {
                return Ok(());
            }
            // Read inside each chunk transaction: concurrent rebuilders share progress,
            // and an off/on transition resets both cursor and range atomically with the wipe.
            let (cursor, upper): (i64, Option<i64>) = tx.query_row(
                "SELECT cursor, upper_rowid FROM session_search_progress WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let upper = match upper {
                Some(upper) => upper,
                None => {
                    let upper: i64 =
                        tx.query_row("SELECT coalesce(max(rowid), 0) FROM transcript", [], |r| {
                            r.get(0)
                        })?;
                    tx.execute(
                        "UPDATE session_search_progress SET upper_rowid = ?1 WHERE id = 1",
                        [upper],
                    )?;
                    upper
                }
            };
            if cursor >= upper {
                tx.commit()?;
                return Ok(());
            }
            let ids = {
                let mut stmt = tx.prepare("SELECT rowid FROM transcript WHERE rowid > ?1 AND rowid <= ?2 ORDER BY rowid LIMIT 500")?;
                let rows = stmt.query_map(params![cursor, upper], |r| r.get::<_, i64>(0))?;
                rows.collect::<std::result::Result<Vec<_>, _>>()?
            };
            let Some(&last) = ids.last() else {
                // Rows may have been deleted since the range was captured.
                tx.execute(
                    "UPDATE session_search_progress SET cursor = ?1 WHERE id = 1",
                    [upper],
                )?;
                tx.commit()?;
                return Ok(());
            };
            // Inserts/updates arriving between chunks are already covered by the triggers.
            tx.execute(
                "INSERT OR REPLACE INTO session_search_index(rowid, session_id, seq, at, text)
                SELECT t.rowid, v.session_id, v.seq, v.at, v.text FROM session_search_text v
                JOIN transcript t ON t.session_id=v.session_id AND t.seq=v.seq
                WHERE t.rowid > ?1 AND t.rowid <= ?2 AND v.text <> ''",
                params![cursor, last],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO session_search_rows(transcript_rowid, session_id)
                 SELECT t.rowid, v.session_id FROM session_search_text v
                 JOIN transcript t ON t.session_id=v.session_id AND t.seq=v.seq
                 WHERE t.rowid > ?1 AND t.rowid <= ?2 AND v.text <> ''",
                params![cursor, last],
            )?;
            tx.execute(
                "UPDATE session_search_progress SET cursor = ?1 WHERE id = 1",
                [last],
            )?;
            tx.commit()?;
            ids.len()
        };
        after_chunk(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::RecordingSink, model::SettingsPatch, settings_blocks::UsageSettings};
    use rusqlite::params;
    use serde_json::json;

    fn service() -> SessionIndex {
        let db = Arc::new(Db::open_in_memory().unwrap());
        service_with_db(db)
    }
    fn service_with_db(db: Arc<Db>) -> SessionIndex {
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

    // S-SE-14: reading status must use an indexed count, never scan FTS or sort hits.
    #[test]
    fn se_search_status_query_uses_regular_covering_index() {
        let svc = service();
        let conn = svc.db.conn();
        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {STATUS_SQL}"))
            .unwrap();
        let plan = stmt
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap()
            .join("\n");
        assert!(
            !plan.contains("session_search_index"),
            "status must not touch FTS: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "status must not sort hits: {plan}"
        );
        assert!(
            plan.contains("COVERING INDEX"),
            "status must count through an index: {plan}"
        );
        assert!(
            plan.contains("session_search_rows_session (session_id=?)") && !plan.contains("SCAN r"),
            "status must probe each session instead of scanning indexed transcript rows: {plan}"
        );
    }

    // S-SE-14: count only indexed sessions across backfill, edits, deletion and opt-out.
    #[test]
    fn se_search_status_count_tracks_index_lifecycle() {
        let svc = service();
        append(&svc, 1, "existing");
        append(&svc, 2, "");
        enable(&svc, true);
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        svc.db.conn().execute_batch("INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) SELECT 'other',project_id,host_id,title,creature,agent,mode,state,created_at,updated_at FROM sessions WHERE id='s'; INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('other',1,'t','{\"type\":\"assistant_text\",\"text\":\"\"}');").unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        svc.db
            .conn()
            .execute(
                "UPDATE transcript SET event_json=?1 WHERE session_id='other'",
                [json!({"type":"assistant_text","text":"new"}).to_string()],
            )
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 2);
        append(&svc, 3, "another hit in same session");
        assert_eq!(svc.status().unwrap().searchable_sessions, 2);
        svc.db
            .conn()
            .execute_batch("DELETE FROM transcript WHERE session_id='s' AND seq=1")
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 2);
        svc.db
            .conn()
            .execute_batch("UPDATE transcript SET event_json='{}' WHERE session_id='s'")
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        svc.db
            .conn()
            .execute_batch("DELETE FROM sessions WHERE id='other'")
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 0);
        append(&svc, 4, "rebuild me");
        enable(&svc, false);
        assert_eq!(svc.status().unwrap().searchable_sessions, 0);
        enable(&svc, true);
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        backfill(&svc.db, |_| {}).unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
    }

    // S-SE-14: upgrading an existing index preserves its count and saved progress.
    #[test]
    fn se_search_status_upgrade_preserves_existing_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent-console.db");
        let svc = service_with_db(Arc::new(Db::open(&path).unwrap()));
        append(&svc, 1, "existing");
        append(&svc, 2, "another hit");
        enable(&svc, true);
        // Recreate the v14 shape: the FTS copy and its triggers already exist,
        // but the regular count index has not been installed yet.
        svc.db
            .conn()
            .execute_batch("DROP INDEX sessions_team_lead; ALTER TABLE sessions DROP COLUMN team_lead_id; ALTER TABLE sessions DROP COLUMN team_role; DROP TABLE session_search_rows; DROP TABLE project_hosts; PRAGMA user_version=14;")
            .unwrap();
        drop(svc);
        let db = Arc::new(Db::open(&path).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), RecordingSink::new()));
        let svc = SessionIndex::new(db, settings);
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        assert!(svc.status().unwrap().backfill_complete);
        append(&svc, 3, "new hit after upgrade");
        assert_eq!(svc.status().unwrap().searchable_sessions, 1);
        assert_eq!(svc.search("existing", 1).unwrap().len(), 1);
        svc.db
            .conn()
            .execute_batch("DELETE FROM sessions WHERE id='s'")
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 0);
    }

    // S-SE-14: status counts sessions, not hits, and never advances a pending backfill.
    #[test]
    fn se_search_status_counts_sessions_and_reports_pending_backfill() {
        let mut svc = service();
        append(&svc, 1, "first");
        append(&svc, 2, "second");
        assert_eq!(
            serde_json::to_value(svc.status().unwrap()).unwrap(),
            json!({
                "enabled": false, "searchable_sessions": 0, "backfill_complete": false,
            })
        );
        let db = svc.db.clone();
        Arc::get_mut(&mut svc.settings)
            .unwrap()
            .search_backfill_hook = Some(Box::new(move |_| {
            db.conn().execute_batch("CREATE TEMP VIEW session_search_text AS SELECT * FROM forced_status_backfill_failure;").unwrap();
        }));
        // Force a second chunk so the injected failure leaves a durable pending range.
        for seq in 3..=501 {
            append(&svc, seq, "later");
        }
        enable(&svc, true);
        assert_eq!(
            serde_json::to_value(svc.status().unwrap()).unwrap(),
            json!({
                "enabled": true, "searchable_sessions": 1, "backfill_complete": false,
            })
        );
        svc.db
            .conn()
            .execute_batch("DROP VIEW temp.session_search_text")
            .unwrap();
        backfill(&svc.db, |_| {}).unwrap();
        assert!(svc.status().unwrap().backfill_complete);
        svc.db
            .conn()
            .execute("DELETE FROM sessions WHERE id='s'", [])
            .unwrap();
        assert_eq!(svc.status().unwrap().searchable_sessions, 0);
        enable(&svc, false);
        assert!(!svc.status().unwrap().enabled);
    }

    // S-SE-14
    #[test]
    fn se_search_complete_backfill_reopen_reads_no_transcript_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent-console.db");
        let svc = service_with_db(Arc::new(Db::open(&path).unwrap()));
        for seq in 1..=1200 {
            append(&svc, seq, "complete");
        }
        enable(&svc, true);
        drop(svc);
        let core = crate::Core::open(dir.path(), RecordingSink::new()).unwrap();
        let mut rows = 0;
        backfill(&core.db, |count| rows += count).unwrap();
        assert_eq!(rows, 0, "a complete index must not reread transcript rows");
        core.shutdown();
    }

    // S-SE-14
    #[test]
    fn se_search_failed_second_chunk_reopen_resumes_saved_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent-console.db");
        let mut svc = service_with_db(Arc::new(Db::open(&path).unwrap()));
        for seq in 1..=1200 {
            append(&svc, seq, "recoverable");
        }
        let db = svc.db.clone();
        Arc::get_mut(&mut svc.settings)
            .unwrap()
            .search_backfill_hook = Some(Box::new(move |_| {
            db.conn().execute_batch("CREATE TEMP VIEW session_search_text AS SELECT * FROM forced_second_chunk_failure;").unwrap();
        }));
        enable(&svc, true);
        drop(svc);
        let db = Db::open(&path).unwrap();
        let mut chunks = Vec::new();
        backfill(&db, |rows| chunks.push(rows)).unwrap();
        assert_eq!(
            chunks,
            vec![500, 200],
            "resume must skip committed chunk one"
        );
        assert_eq!(
            db.conn()
                .query_row("SELECT count(*) FROM session_search_index", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1200
        );
    }

    // S-SE-14
    #[test]
    fn se_search_off_on_rebuilds_and_preserves_between_chunk_writes() {
        let mut svc = service();
        for seq in 1..=1200 {
            append(&svc, seq, "original");
        }
        enable(&svc, true);
        enable(&svc, false);
        let db = svc.db.clone();
        let chunks = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = chunks.clone();
        Arc::get_mut(&mut svc.settings)
            .unwrap()
            .search_backfill_hook = Some(Box::new(move |rows| {
            let mut chunks = observed.lock().unwrap();
            chunks.push(rows);
            if chunks.len() == 1 {
                db.conn()
                    .execute(
                        "UPDATE transcript SET event_json=?1 WHERE seq=1000",
                        [json!({"type":"assistant_text","text":"replacement"}).to_string()],
                    )
                    .unwrap();
                db.conn().execute("INSERT INTO transcript(session_id,seq,at,event_json) VALUES ('s',1201,'t',?1)", [json!({"type":"assistant_text","text":"new arrival"}).to_string()]).unwrap();
            }
        }));
        enable(&svc, true);
        assert_eq!(*chunks.lock().unwrap(), vec![500, 500, 200]);
        assert_eq!(svc.search("replacement", 1).unwrap().len(), 1);
        assert_eq!(svc.search("arrival", 1).unwrap().len(), 1);
        assert_eq!(
            svc.db
                .conn()
                .query_row("SELECT count(*) FROM session_search_index", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1201
        );
    }

    // S-SE-14
    #[test]
    fn se_search_settings_transaction_observes_off_between_on_writers() {
        let mut svc = service();
        for seq in 1..=1200 {
            append(&svc, seq, &format!("row{seq}"));
        }
        let db = svc.db.clone();
        let once = std::sync::atomic::AtomicBool::new(false);
        Arc::get_mut(&mut svc.settings)
            .unwrap()
            .search_backfill_hook = Some(Box::new(move |_| {
            if once.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            // A is paused after chunk one. B has read on; C commits off before B writes on.
            let mut writer_b = SettingsService::new(db.clone(), RecordingSink::new());
            let db_c = db.clone();
            writer_b.before_write_hook = Some(Box::new(move || {
                SettingsService::new(db_c.clone(), RecordingSink::new())
                    .set(SettingsPatch {
                        usage: Some(UsageSettings::default()),
                        ..Default::default()
                    })
                    .unwrap();
            }));
            writer_b
                .set(SettingsPatch {
                    usage: Some(UsageSettings {
                        session_search: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .unwrap();
        }));
        enable(&svc, true);
        assert!(svc.settings.get().unwrap().usage.session_search);
        for seq in 1..=1200 {
            assert_eq!(
                svc.search(&format!("row{seq}"), 1).unwrap().len(),
                1,
                "row {seq}"
            );
        }
        let count: i64 = svc
            .db
            .conn()
            .query_row("SELECT count(*) FROM session_search_index", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(count, 1200);
    }

    // S-SE-14
    #[test]
    fn se_search_failed_backfill_keeps_settings_event_and_reopen_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("agent-console.db")).unwrap());
        let mut svc = service_with_db(db.clone());
        for seq in 1..=1200 {
            append(&svc, seq, &format!("row{seq}"));
        }
        let sink = RecordingSink::new();
        let mut settings = SettingsService::new(db.clone(), sink.clone());
        let inject = db.clone();
        settings.search_backfill_hook = Some(Box::new(move |_| {
            inject.conn().execute_batch("CREATE TEMP VIEW session_search_text AS SELECT * FROM forced_second_chunk_failure;").unwrap();
        }));
        svc.settings = Arc::new(settings);
        let result = svc.settings.set(SettingsPatch {
            usage: Some(UsageSettings {
                session_search: true,
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(
            result.is_ok(),
            "committed settings must succeed: {result:?}"
        );
        assert!(svc.settings.get().unwrap().usage.session_search);
        assert!(sink.events().iter().any(|event| matches!(event, crate::events::CoreEvent::SettingsChanged(saved) if saved.usage.session_search)));
        let count: i64 = db
            .conn()
            .query_row("SELECT count(*) FROM session_search_index", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(count, 500);
        drop(svc);
        drop(db);
        let core = crate::Core::open(dir.path(), RecordingSink::new()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let count: i64 = core
                .db
                .conn()
                .query_row("SELECT count(*) FROM session_search_index", [], |r| {
                    r.get(0)
                })
                .unwrap();
            if count == 1200 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "reopen left {count} indexed rows"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for seq in 1..=1200 {
            assert_eq!(
                core.session_search(&format!("row{seq}"), 1).unwrap().len(),
                1
            );
        }
        core.shutdown();
    }

    // S-SE-14
    #[test]
    fn se_search_backfill_commits_in_chunks_and_opt_out_wins() {
        for stop in [false, true] {
            let mut svc = service();
            for seq in 1..=1200 {
                append(
                    &svc,
                    seq,
                    match seq {
                        1 => "firstchunk",
                        1200 => "lastchunk",
                        _ => "middlechunk",
                    },
                );
            }
            let chunks = Arc::new(std::sync::Mutex::new(Vec::new()));
            let observed = chunks.clone();
            let db = svc.db.clone();
            Arc::get_mut(&mut svc.settings)
                .unwrap()
                .search_backfill_hook = Some(Box::new(move |rows| {
                let conn = db.conn();
                assert!(
                    conn.is_autocommit(),
                    "backfill must release the settings transaction and connection"
                );
                observed.lock().unwrap().push(rows);
                drop(conn);
                if stop {
                    SettingsService::new(db.clone(), RecordingSink::new())
                        .set(SettingsPatch {
                            usage: Some(UsageSettings::default()),
                            ..Default::default()
                        })
                        .unwrap();
                }
            }));
            enable(&svc, true);
            assert_eq!(
                *chunks.lock().unwrap(),
                if stop { vec![500] } else { vec![500, 500, 200] }
            );
            if !stop {
                assert_eq!(svc.search("firstchunk", 20).unwrap().len(), 1);
                assert_eq!(svc.search("lastchunk", 20).unwrap().len(), 1);
                enable(&svc, false);
            }
            assert_eq!(
                svc.db
                    .conn()
                    .query_row("SELECT count(*) FROM session_search_index", [], |r| r
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }

    // S-SE-14
    #[test]
    fn se_search_last_word_is_a_prefix() {
        let svc = service();
        append(&svc, 1, "login timeout");
        enable(&svc, true);
        assert_eq!(svc.search("timeo", 20).unwrap().len(), 1);
        assert_eq!(svc.search("login timeo", 20).unwrap().len(), 1);
        assert!(svc.search("log timeo", 20).unwrap().is_empty());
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
        enable(&svc, false);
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
