//! Session history (M25, S-HI-1 to S-HI-7): an index of the conversations Claude Code and Codex stored on this
//! computer, under the system default folders and every managed account's login folder.
//!
//! Read only: the scan opens session files and nothing else in the roots (credential files sit beside them), and it
//! never writes, moves or deletes anything there. The index keeps only the fields of PROTOCOLS "Session files on disk",
//! and the rows of a file that is gone go with it on the next scan.

pub mod claude;
pub mod codex;
pub mod scan;

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rusqlite::types::Value;
use rusqlite::OptionalExtension;

use crate::db::Db;
use crate::events::EventSink;
use crate::model::{
    Account, AgentKind, HistoryDetail, HistoryPage, HistoryQuery, HistoryRow, HistoryScanStatus,
    HistoryScope, HistorySort, Provider,
};
use crate::{CoreError, Result};

/// A folder an agent CLI keeps its conversations under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub agent: AgentKind,
    pub path: PathBuf,
    /// `None` for the system default folder.
    pub account_id: Option<String>,
}

/// The roots of the next scan, asked for at its start.
pub type RootsFn = Arc<dyn Fn() -> Vec<Root> + Send + Sync>;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;
/// The turns the details show (S-HI-3).
const LAST_TURNS: usize = 3;
/// The columns of a `HistoryRow`, over `history_sessions s`, `history_roots r` and `history_files f`.
const ROW: &str = "s.id, s.agent, s.cli_session_id, s.title, s.folder, s.branch, s.model, r.account_id, s.messages, \
                   s.created_at, s.updated_at, f.unreadable";
const FROM: &str = "FROM history_sessions s JOIN history_roots r ON r.id = s.root_id \
                    JOIN history_files f ON f.path = s.path";

pub(crate) fn provider_of(agent: AgentKind) -> Option<&'static str> {
    match agent {
        AgentKind::Claude => Some("claude"),
        AgentKind::Codex => Some("codex"),
        AgentKind::Blank => None,
    }
}

/// `"<agent>:<cli session id>:<root id>"`.
pub(crate) fn row_id(agent: AgentKind, cli_session_id: &str, root_id: i64) -> String {
    format!(
        "{}:{cli_session_id}:{root_id}",
        provider_of(agent).unwrap_or("blank")
    )
}

/// The system default folders: Claude `CLAUDE_CONFIG_DIR` or `%USERPROFILE%\.claude`, Codex `CODEX_HOME` or
/// `%USERPROFILE%\.codex`.
#[cfg(not(any(test, feature = "testing")))]
pub fn default_roots() -> Vec<Root> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let pick = |var: &str, dot: &str| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(dot)))
    };
    [
        (AgentKind::Claude, pick("CLAUDE_CONFIG_DIR", ".claude")),
        (AgentKind::Codex, pick("CODEX_HOME", ".codex")),
    ]
    .into_iter()
    .filter_map(|(agent, path)| {
        path.map(|path| Root {
            agent,
            path,
            account_id: None,
        })
    })
    .collect()
}

/// Testing builds never read the user's real folders.
#[cfg(any(test, feature = "testing"))]
pub fn default_roots() -> Vec<Root> {
    Vec::new()
}

/// The roots of a scan: every managed account's login folder, then the system default folders. A folder that is both
/// is the account's, because the root decides the account a resume uses.
pub fn roots(defaults: Vec<Root>, accounts: &[Account]) -> Vec<Root> {
    let mut out: Vec<Root> = accounts
        .iter()
        .filter_map(|account| {
            let dir = account.config_dir.as_deref().filter(|d| !d.is_empty())?;
            Some(Root {
                agent: match account.provider {
                    Provider::Claude => AgentKind::Claude,
                    Provider::Codex => AgentKind::Codex,
                },
                path: PathBuf::from(dir),
                account_id: Some(account.id.clone()),
            })
        })
        .collect();
    for root in defaults {
        if !out
            .iter()
            .any(|r| r.agent == root.agent && same_folder(&r.path, &root.path))
        {
            out.push(root);
        }
    }
    out
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let trim = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    trim(a) == trim(b)
}

/// A folder as the queries compare folders: backslashes, no trailing one.
fn folder_key(folder: &str) -> String {
    folder.replace('/', "\\").trim_end_matches('\\').to_string()
}

/// The search words as an FTS5 query: each word quoted, so user text never becomes an operator; the last one a prefix.
fn match_terms(text: &str) -> Option<String> {
    let mut terms: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\""))
        .collect();
    terms.last_mut()?.push('*');
    Some(terms.join(" AND "))
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<HistoryRow> {
    let agent: String = r.get(1)?;
    Ok(HistoryRow {
        id: r.get(0)?,
        agent: if agent == "codex" {
            AgentKind::Codex
        } else {
            AgentKind::Claude
        },
        cli_session_id: r.get(2)?,
        title: r.get(3)?,
        folder: r.get(4)?,
        branch: r.get(5)?,
        model: r.get(6)?,
        account_id: r.get(7)?,
        messages: r.get::<_, i64>(8)? as u32,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        readable: !r.get::<_, bool>(11)?,
    })
}

/// The command that continues a conversation, run in its folder.
fn resume_command(agent: AgentKind, cli_session_id: &str) -> String {
    match agent {
        AgentKind::Codex => format!("codex resume {cli_session_id}"),
        _ => format!("claude --resume {cli_session_id}"),
    }
}

pub struct HistoryService {
    db: Arc<Db>,
    scanner: Arc<scan::Scanner>,
}

impl HistoryService {
    pub fn new(db: Arc<Db>, sink: Arc<dyn EventSink>, roots: RootsFn) -> HistoryService {
        HistoryService::with_files(db, sink, roots, Arc::new(scan::DiskFiles))
    }

    pub fn with_files(
        db: Arc<Db>,
        sink: Arc<dyn EventSink>,
        roots: RootsFn,
        files: Arc<dyn scan::Files>,
    ) -> HistoryService {
        HistoryService {
            scanner: scan::Scanner::new(db.clone(), sink, roots, files),
            db,
        }
    }

    /// Starts a background scan and returns at once (S-HI-7).
    pub fn rescan(&self) -> Result<()> {
        self.scanner.start()
    }

    /// Starts the first scan `delay` from now, on a thread that only waits (Q4: 30 s after the window shows). The
    /// waiting thread holds no service: when the app closes first, nothing runs and the database is not kept open.
    pub fn rescan_after(&self, delay: Duration) {
        let scanner = Arc::downgrade(&self.scanner);
        let waiter = std::thread::Builder::new()
            .name("history-scan-wait".into())
            .spawn(move || {
                std::thread::sleep(delay);
                let Some(scanner) = scanner.upgrade() else {
                    return;
                };
                if let Err(error) = scanner.start() {
                    tracing::warn!(%error, "could not start the history scan");
                }
            });
        if let Err(error) = waiter {
            tracing::warn!(%error, "could not schedule the history scan");
        }
    }

    pub fn status(&self) -> HistoryScanStatus {
        self.scanner.status()
    }

    /// Stops a running scan between two files and waits for it.
    pub fn shutdown(&self) {
        self.scanner.shutdown();
    }

    /// One page of the History panel (S-HI-2), from the index only.
    pub fn list(&self, query: &HistoryQuery) -> Result<HistoryPage> {
        let limit = match query.limit {
            0 => DEFAULT_LIMIT,
            n => n.min(MAX_LIMIT),
        } as usize;
        let sort = query.sort.unwrap_or(HistorySort::Updated);
        let key = match sort {
            HistorySort::Updated => "s.updated_at",
            HistorySort::Created => "s.created_at",
        };
        let mut sql = format!("SELECT {ROW} {FROM} WHERE 1");
        let mut args: Vec<Value> = Vec::new();
        /// Adds a text argument and returns its number in the query.
        fn arg(args: &mut Vec<Value>, value: String) -> usize {
            args.push(Value::Text(value));
            args.len()
        }
        match query.scope.unwrap_or(HistoryScope::All) {
            HistoryScope::All => {}
            HistoryScope::Folder => {
                let folder = query
                    .folder
                    .as_deref()
                    .filter(|f| !f.is_empty())
                    .ok_or_else(|| CoreError::Invalid("the Folder scope needs a folder".into()))?;
                let n = arg(&mut args, folder_key(folder));
                sql += &format!(" AND lower(replace(s.folder, '/', '\\')) = lower(?{n})");
            }
            HistoryScope::Project => {
                let id = query.project_id.as_deref().ok_or_else(|| {
                    CoreError::Invalid("the Project scope needs a project".into())
                })?;
                let root: String = self
                    .db
                    .conn()
                    .query_row("SELECT root_path FROM projects WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .ok_or_else(|| CoreError::NotFound(format!("project {id}")))?;
                let n = arg(&mut args, folder_key(&root));
                let p = arg(&mut args, id.to_string());
                // The project's folder, a folder inside it, or the worktree of one of its sessions.
                sql += &format!(
                    " AND (lower(replace(s.folder, '/', '\\')) = lower(?{n})
                       OR lower(substr(replace(s.folder, '/', '\\'), 1, length(?{n}) + 1)) = lower(?{n} || '\\')
                       OR EXISTS (SELECT 1 FROM sessions x JOIN worktrees w ON w.id = x.worktree_id
                                  WHERE x.project_id = ?{p}
                                    AND lower(replace(w.path, '/', '\\')) = lower(replace(s.folder, '/', '\\'))))"
                );
            }
        }
        if let Some(terms) = match_terms(&query.text) {
            let n = arg(&mut args, terms);
            sql += &format!(
                " AND s.rowid IN (SELECT rowid FROM history_fts WHERE history_fts MATCH ?{n})"
            );
        }
        // A file it cannot read is never hidden: it has no messages, and the panel lists it with its path (S-HI-6).
        if !query.show_empty {
            sql += " AND (s.messages > 0 OR f.unreadable = 1)";
        }
        if let Some(before) = query.before.as_deref() {
            let (at, id) = before
                .split_once('|')
                .ok_or_else(|| CoreError::Invalid("the history page cursor is not valid".into()))?;
            let a = arg(&mut args, at.to_string());
            let b = arg(&mut args, id.to_string());
            sql += &format!(" AND ({key}, s.id) < (?{a}, ?{b})");
        }
        args.push(Value::Integer(limit as i64 + 1));
        sql += &format!(" ORDER BY {key} DESC, s.id DESC LIMIT ?{}", args.len());
        let mut rows = {
            let conn = self.db.conn();
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(args), row)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let next = if rows.len() > limit {
            rows.truncate(limit);
            rows.last().map(|r| {
                let at = match sort {
                    HistorySort::Updated => &r.updated_at,
                    HistorySort::Created => &r.created_at,
                };
                format!("{at}|{}", r.id)
            })
        } else {
            None
        };
        Ok(HistoryPage { rows, next })
    }

    /// The details of one conversation (S-HI-3).
    pub fn detail(&self, id: &str) -> Result<HistoryDetail> {
        let found = self
            .db
            .conn()
            .query_row(
                &format!("SELECT {ROW}, s.first_prompt, s.path {FROM} WHERE s.id = ?1"),
                [id],
                |r| Ok((row(r)?, r.get::<_, String>(12)?, r.get::<_, String>(13)?)),
            )
            .optional()?;
        let (row, first_prompt, log_path) =
            found.ok_or_else(|| CoreError::NotFound(format!("history session {id}")))?;
        // The last turns are read from the file when asked: the index keeps only the last text, for search.
        let last_turns = match row.agent {
            AgentKind::Claude => self
                .scanner
                .files
                .open_at(Path::new(&log_path), 0)
                .and_then(|file| {
                    claude::read(BufReader::new(file), claude::Acc::default(), LAST_TURNS)
                })
                .map(|parsed| parsed.turns)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "could not read the last turns of a conversation");
                    Vec::new()
                }),
            AgentKind::Codex | AgentKind::Blank => Vec::new(),
        };
        let resume_command = resume_command(row.agent, &row.cli_session_id);
        Ok(HistoryDetail {
            row,
            first_prompt,
            last_turns,
            log_path,
            resume_command,
        })
    }
}

impl Drop for HistoryService {
    fn drop(&mut self) {
        self.scanner.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::scan::{DiskFiles, Entry, Files};
    use super::*;
    use crate::events::{CoreEvent, RecordingSink};
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    const ID_A: &str = "00000000-0000-4000-8000-00000000000a";
    const ID_B: &str = "00000000-0000-4000-8000-00000000000b";
    const MARKER: &str = "zzmarkerzz";

    /// The disk, with a record of what the scan listed and opened, and an optional pause per open.
    #[derive(Default)]
    struct Recorder {
        opened: Mutex<Vec<(PathBuf, u64)>>,
        delay: Duration,
    }

    impl Recorder {
        fn opened(&self) -> Vec<(PathBuf, u64)> {
            self.opened.lock().unwrap().clone()
        }
        fn clear(&self) {
            self.opened.lock().unwrap().clear();
        }
    }

    impl Files for Recorder {
        fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
            DiskFiles.list(dir)
        }
        fn open_at(&self, path: &Path, offset: u64) -> std::io::Result<Box<dyn Read + Send>> {
            std::thread::sleep(self.delay);
            self.opened
                .lock()
                .unwrap()
                .push((path.to_path_buf(), offset));
            DiskFiles.open_at(path, offset)
        }
    }

    /// A Claude root and a Codex root in a temp folder. The service goes before the folder.
    struct World {
        svc: HistoryService,
        files: Arc<Recorder>,
        db: Arc<Db>,
        claude: PathBuf,
        codex: PathBuf,
        dir: crate::testing::TestDir,
    }

    fn world() -> World {
        world_with(Duration::ZERO, RecordingSink::new())
    }

    fn world_with(delay: Duration, sink: Arc<dyn EventSink>) -> World {
        let dir = crate::testing::temp_dir();
        let claude = dir.path().join("claude");
        let codex = dir.path().join("codex");
        std::fs::create_dir_all(claude.join("projects")).unwrap();
        std::fs::create_dir_all(codex.join("sessions")).unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        let files = Arc::new(Recorder {
            delay,
            ..Default::default()
        });
        let found = vec![
            Root {
                agent: AgentKind::Claude,
                path: claude.clone(),
                account_id: None,
            },
            Root {
                agent: AgentKind::Codex,
                path: codex.clone(),
                account_id: None,
            },
        ];
        let svc = HistoryService::with_files(
            db.clone(),
            sink,
            Arc::new(move || found.clone()),
            files.clone(),
        );
        World {
            svc,
            files,
            db,
            claude,
            codex,
            dir,
        }
    }

    impl World {
        fn put(&self, folder: &str, name: &str, bytes: &[u8]) -> PathBuf {
            let dir = self.claude.join("projects").join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{name}.jsonl"));
            std::fs::write(&path, bytes).unwrap();
            path
        }
        fn scan(&self) {
            self.svc.scanner.scan_now();
        }
        fn all(&self) -> Vec<HistoryRow> {
            self.svc
                .list(&HistoryQuery {
                    show_empty: true,
                    limit: 200,
                    ..Default::default()
                })
                .unwrap()
                .rows
        }
        fn count(&self, sql: &str) -> i64 {
            self.db.conn().query_row(sql, [], |r| r.get(0)).unwrap()
        }
    }

    fn fixture() -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/history/claude-session.jsonl"),
        )
        .unwrap()
    }

    fn fixture_id() -> String {
        claude::read(&fixture()[..], claude::Acc::default(), 0)
            .unwrap()
            .acc
            .cli_session_id
    }

    /// The fixture as the conversation `id`.
    fn session(id: &str) -> Vec<u8> {
        String::from_utf8(fixture())
            .unwrap()
            .replace(&fixture_id(), id)
            .into_bytes()
    }

    fn user_line(id: &str, text: &str, at: &str) -> String {
        serde_json::json!({
            "type": "user", "sessionId": id, "cwd": r"C:\work\demo", "gitBranch": "main", "timestamp": at,
            "message": { "role": "user", "content": text }
        })
        .to_string()
            + "\n"
    }

    // S-HI-1
    #[test]
    fn claude_fixture_parses_to_one_row() {
        let w = world();
        let id = fixture_id();
        let path = w.put("C--work-demo", &id, &fixture());
        w.scan();
        let rows = w.all();
        assert_eq!(rows.len(), 1, "{rows:?}");
        let row = &rows[0];
        assert!(row.id.starts_with(&format!("claude:{id}:")), "{}", row.id);
        assert_eq!(row.agent, AgentKind::Claude);
        assert_eq!(row.cli_session_id, id);
        assert_eq!(row.title, "first prompt");
        assert_eq!(row.folder, r"C:\work\demo");
        assert_eq!(claude::project_folder_name(&row.folder), "C--work-demo");
        assert_eq!(row.branch.as_deref(), Some("main"));
        assert_eq!(row.model.as_deref(), Some("claude-haiku-5-5"));
        assert_eq!(row.account_id, None);
        assert_eq!(row.messages, 4);
        assert_eq!(row.created_at, "2026-12-01T20:59:48.509Z");
        assert_eq!(row.updated_at, "2026-12-01T20:59:51.929Z");
        assert!(row.readable);
        let detail = w.svc.detail(&row.id).unwrap();
        assert_eq!(detail.first_prompt, "first prompt");
        let turns: Vec<_> = detail
            .last_turns
            .iter()
            .map(|t| (t.role.as_str(), t.text.as_str()))
            .collect();
        assert_eq!(
            turns,
            [
                ("assistant", "noted"),
                ("user", "second prompt"),
                ("assistant", "ok")
            ]
        );
        assert_eq!(detail.log_path, path.to_string_lossy());
        assert_eq!(detail.resume_command, format!("claude --resume {id}"));
        let status = w.svc.status();
        assert_eq!(
            (
                status.running,
                status.files_done,
                status.files_total,
                status.sessions
            ),
            (false, 1, 1, 1)
        );
    }

    // S-HI-6
    #[test]
    fn unknown_lines_are_counted_not_fatal() {
        let mut bytes = b"not json\n{\"type\":\"brand-new-kind\",\"x\":1}\n{}\n".to_vec();
        bytes.extend(session(ID_A));
        let parsed = claude::read(&bytes[..], claude::Acc::default(), 0).unwrap();
        assert_eq!(parsed.lines.unknown, 3);
        assert_eq!(parsed.lines.read, 52);
        assert_eq!(parsed.acc.messages, 4);
        let w = world();
        w.put("C--work-demo", ID_A, &bytes);
        w.scan();
        let rows = w.all();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].readable);
        assert_eq!(rows[0].title, "first prompt");
    }

    // S-HI-6
    #[test]
    fn file_with_no_readable_line_is_listed_unreadable() {
        let w = world();
        let path = w.put(
            "C--x",
            "broken",
            b"not json\n{\"type\":\"brand-new-kind\"}\n",
        );
        w.scan();
        // Empty conversations are hidden by default; a file it cannot read is not.
        let page = w.svc.list(&HistoryQuery::default()).unwrap();
        assert_eq!(
            page.rows.len(),
            1,
            "a file it cannot read is listed, never hidden"
        );
        let row = &page.rows[0];
        assert!(!row.readable);
        assert_eq!(row.cli_session_id, "broken");
        assert_eq!(
            w.svc.detail(&row.id).unwrap().log_path,
            path.to_string_lossy()
        );
        assert_eq!(w.svc.status().unreadable, 1);
    }

    // S-HI-6
    #[test]
    fn scanner_reads_only_session_files() {
        let w = world();
        for (root, name) in [
            (&w.claude, ".credentials.json"),
            (&w.claude, "settings.json"),
            (&w.claude, "history.jsonl"),
            (&w.codex, "auth.json"),
        ] {
            std::fs::write(root.join(name), "{}\n").unwrap();
        }
        let day = w.codex.join("sessions").join("2026").join("12").join("02");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("rollout-2026-12-02T00-00-00-x.jsonl"), "{}\n").unwrap();
        let session = w.put("C--work-demo", ID_A, &session(ID_A));
        let folder = session.parent().unwrap().to_path_buf();
        std::fs::write(folder.join("notes.txt"), "x").unwrap();
        let subagents = folder.join(ID_A).join("subagents");
        std::fs::create_dir_all(&subagents).unwrap();
        std::fs::write(subagents.join("agent-a.jsonl"), fixture()).unwrap();
        w.scan();
        let opened: Vec<PathBuf> = w.files.opened().into_iter().map(|(p, _)| p).collect();
        // Codex files wait for their parser (M25-T01 BLOCKED line): none is opened.
        assert_eq!(opened, [session]);
        assert_eq!(w.all().len(), 1);
    }

    // S-HI-7
    #[test]
    fn rescan_reads_only_new_bytes() {
        let w = world();
        let a = w.put("C--work-demo", ID_A, &session(ID_A));
        w.put("C--work-demo", ID_B, &session(ID_B));
        w.scan();
        let size = fixture().len() as u64;
        let offset: i64 =
            w.db.conn()
                .query_row(
                    r#"SELECT "offset" FROM history_files WHERE path = ?1"#,
                    [a.to_string_lossy()],
                    |r| r.get(0),
                )
                .unwrap();
        assert_eq!(offset as u64, size, "the offset is recorded");
        w.files.clear();
        let mut file = std::fs::OpenOptions::new().append(true).open(&a).unwrap();
        std::io::Write::write_all(
            &mut file,
            user_line(ID_A, "third prompt", "2026-12-01T21:10:00.000Z").as_bytes(),
        )
        .unwrap();
        drop(file);
        w.scan();
        assert_eq!(
            w.files.opened(),
            [(a.clone(), size)],
            "only the grown file is opened, at its offset"
        );
        let row = w
            .all()
            .into_iter()
            .find(|r| r.cli_session_id == ID_A)
            .unwrap();
        assert_eq!(row.messages, 5);
        assert_eq!(
            row.title, "first prompt",
            "the earlier read is kept, not read again"
        );
        assert_eq!(row.updated_at, "2026-12-01T21:10:00.000Z");
        let hits = w
            .svc
            .list(&HistoryQuery {
                text: "third".into(),
                ..Default::default()
            })
            .unwrap()
            .rows;
        assert_eq!(hits.len(), 1, "the new text is searchable");
    }

    // S-HI-7
    #[test]
    fn shrunk_file_is_read_again() {
        let w = world();
        let a = w.put("C--work-demo", ID_A, &session(ID_A));
        w.scan();
        w.files.clear();
        std::fs::write(&a, user_line(ID_A, "new start", "2026-12-02T01:00:00.000Z")).unwrap();
        w.scan();
        assert_eq!(w.files.opened(), [(a.clone(), 0)]);
        let rows = w.all();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].title.as_str(), rows[0].messages), ("new start", 1));
    }

    // S-HI-6 (CEO N1)
    #[test]
    fn rows_of_deleted_files_are_dropped() {
        let w = world();
        let a = w.put("C--work-demo", ID_A, &session(ID_A));
        w.put("C--work-demo", ID_B, &session(ID_B));
        w.scan();
        assert_eq!(w.all().len(), 2);
        std::fs::remove_file(&a).unwrap();
        w.scan();
        let rows = w.all();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cli_session_id, ID_B);
        assert_eq!(w.count("SELECT count(*) FROM history_files"), 1);
        assert_eq!(
            w.count("SELECT count(*) FROM history_fts"),
            1,
            "the search text goes with the row"
        );
        let hits = w
            .svc
            .list(&HistoryQuery {
                text: "first prompt".into(),
                ..Default::default()
            })
            .unwrap()
            .rows;
        assert_eq!(hits.len(), 1);
    }

    // S-HI-6 (CEO N1), S-SE-15
    #[cfg(windows)]
    #[test]
    fn diagnostics_export_never_contains_history_text() {
        let w = world();
        let bytes = String::from_utf8(session(ID_A))
            .unwrap()
            .replace("first prompt", MARKER);
        w.put("C--work-demo", ID_A, bytes.as_bytes());
        w.scan();
        assert_eq!(w.all()[0].title, MARKER, "the index holds the text");
        let settings = crate::settings::SettingsService::new(w.db.clone(), RecordingSink::new());
        let json = serde_json::to_value(settings.get().unwrap()).unwrap();
        let dest = w.dir.path().join("diagnostics.zip");
        crate::diagnostics::export(
            &dest,
            &w.dir.path().join("logs"),
            "app: 0.1.0",
            &json,
            None,
            None,
        )
        .unwrap();
        let out = w.dir.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("tar.exe");
        assert!(crate::proc::cmd(tar)
            .arg("-xf")
            .arg(&dest)
            .arg("-C")
            .arg(&out)
            .status()
            .unwrap()
            .success());
        let mut seen = 0;
        for entry in std::fs::read_dir(&out).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(
                !text.contains(MARKER) && !text.contains(r"C:\work\demo"),
                "{text}"
            );
            seen += 1;
        }
        assert!(seen > 0);
    }

    // S-HI-7 (S-RS-9 style)
    #[test]
    fn scan_holds_the_connection_one_batch_at_a_time() {
        let w = world();
        let files = 1_200;
        for i in 0..files {
            let id = format!("00000000-0000-4000-8000-{i:012}");
            w.put(
                "C--work-demo",
                &id,
                user_line(&id, "hi", "2026-12-02T01:00:00.000Z").as_bytes(),
            );
        }
        // Another thread takes the connection again and again, and notes the files the index holds each time.
        let done = Arc::new(AtomicBool::new(false));
        let prober = {
            let (db, done) = (w.db.clone(), done.clone());
            std::thread::spawn(move || {
                let mut seen: Vec<i64> = vec![];
                while !done.load(Ordering::SeqCst) {
                    let n: i64 = db
                        .conn()
                        .query_row("SELECT count(*) FROM history_files", [], |r| r.get(0))
                        .unwrap();
                    if seen.last() != Some(&n) {
                        seen.push(n);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                seen
            })
        };
        w.scan();
        done.store(true, Ordering::SeqCst);
        let mut seen = prober.join().unwrap();
        assert_eq!(w.count("SELECT count(*) FROM history_files"), files);
        seen.push(files);
        seen.dedup();
        for pair in seen.windows(2) {
            assert!(
                pair[1] - pair[0] <= scan::BATCH as i64,
                "one hold wrote {} files: {seen:?}",
                pair[1] - pair[0]
            );
        }
        assert!(
            seen.iter().any(|&n| n > 0 && n < files),
            "other work ran between batches: {seen:?}"
        );
    }

    #[derive(Default)]
    struct TimedSink(Mutex<Vec<(Instant, HistoryScanStatus)>>);

    impl EventSink for TimedSink {
        fn emit(&self, ev: CoreEvent) {
            if let CoreEvent::HistoryScan(status) = ev {
                self.0.lock().unwrap().push((Instant::now(), status));
            }
        }
    }

    // S-HI-7
    #[test]
    fn scan_events_are_at_most_four_a_second() {
        let sink = Arc::new(TimedSink::default());
        // 300 files at 5 ms an open: the scan takes about a second and a half.
        let w = world_with(Duration::from_millis(5), sink.clone());
        let files = 300;
        for i in 0..files {
            let id = format!("00000000-0000-4000-8000-{i:012}");
            w.put(
                "C--work-demo",
                &id,
                user_line(&id, "hi", "2026-12-02T01:00:00.000Z").as_bytes(),
            );
        }
        w.scan();
        let events = sink.0.lock().unwrap().clone();
        let progress: Vec<Instant> = events
            .iter()
            .filter(|(_, s)| s.running)
            .map(|(at, _)| *at)
            .collect();
        for (i, at) in progress.iter().enumerate() {
            let within = progress[i..]
                .iter()
                .take_while(|t| t.duration_since(*at) < Duration::from_secs(1))
                .count();
            assert!(within <= 4, "{within} progress events within a second");
        }
        assert!(
            progress.len() >= 4,
            "the scan reported its progress: {} events",
            progress.len()
        );
        let ends: Vec<_> = events.iter().filter(|(_, s)| !s.running).collect();
        assert_eq!(ends.len(), 1, "one event at the end");
        let end = &ends[0].1;
        assert_eq!(
            (end.files_done, end.files_total, end.sessions),
            (files, files, files)
        );
        assert!(events.last().is_some_and(|(_, s)| !s.running));
    }

    /// Paths of the fields PROTOCOLS "Session files on disk" lists for `user` and `assistant` lines (`[]` = every
    /// item), plus the two flags the parser reads.
    const READ: &[&str] = &[
        "type",
        "sessionId",
        "cwd",
        "gitBranch",
        "timestamp",
        "version",
        "isMeta",
        "isSidechain",
        "message.role",
        "message.model",
        "message.content",
        "message.content[].type",
        "message.content[].text",
    ];

    /// Puts the marker in every text the parser must not read: every field of every other kind, and every field of a
    /// turn outside `READ`. The kind stays, so every line is still read.
    fn mark(value: &mut serde_json::Value, path: &str, turn: bool) {
        match value {
            serde_json::Value::String(text) => {
                if path != "type" && !(turn && READ.contains(&path)) {
                    *text = MARKER.into();
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    mark(item, &format!("{path}[]"), turn);
                }
            }
            serde_json::Value::Object(fields) => {
                for (key, item) in fields.iter_mut() {
                    let inner = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    mark(item, &inner, turn);
                }
            }
            _ => {}
        }
    }

    // S-HI-6 (CEO, T01 review r1)
    #[test]
    fn index_keeps_nothing_outside_the_read_fields() {
        let mut out = String::new();
        for line in String::from_utf8(session(ID_A)).unwrap().lines() {
            let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
            let turn = matches!(value["type"].as_str(), Some("user" | "assistant"));
            mark(&mut value, "", turn);
            out += &value.to_string();
            out.push('\n');
        }
        assert!(
            out.matches(MARKER).count() > 50,
            "the marker is in the file"
        );
        let w = world();
        w.put("C--work-demo", ID_A, out.as_bytes());
        w.scan();
        let rows = w.all();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].title.as_str(), rows[0].messages),
            ("first prompt", 4)
        );
        let tables: Vec<String> = {
            let conn = w.db.conn();
            let mut stmt = conn
                .prepare(
                    "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'history%'",
                )
                .unwrap();
            let names = stmt.query_map([], |r| r.get(0)).unwrap();
            names.collect::<std::result::Result<_, _>>().unwrap()
        };
        assert!(tables.len() >= 5, "{tables:?}");
        for table in tables {
            let conn = w.db.conn();
            let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
            let columns = stmt.column_count();
            let mut rows = stmt.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                for i in 0..columns {
                    let held = match row.get_ref(i).unwrap() {
                        rusqlite::types::ValueRef::Text(bytes)
                        | rusqlite::types::ValueRef::Blob(bytes) => {
                            bytes.windows(MARKER.len()).any(|w| w == MARKER.as_bytes())
                        }
                        _ => false,
                    };
                    assert!(!held, "{table} holds text from outside the read fields");
                }
            }
        }
    }

    // CEO N2
    #[cfg(windows)]
    #[test]
    fn scan_thread_runs_below_normal() {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, GetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: reads the calling thread's own priority through its pseudo handle.
        let priority = scan::spawn_below_normal("history-scan-test", || unsafe {
            GetThreadPriority(GetCurrentThread())
        })
        .unwrap()
        .join()
        .unwrap();
        assert_eq!(priority, THREAD_PRIORITY_BELOW_NORMAL);
    }

    // S-HI-2
    #[test]
    fn list_scopes_searches_hides_empty_and_pages() {
        let w = world();
        w.put("C--work-demo", ID_A, &session(ID_A));
        let other = user_line(ID_B, "about the parser", "2026-12-02T02:00:00.000Z")
            .replace(r"C:\\work\\demo", r"D:\\elsewhere");
        w.put("D--elsewhere", ID_B, other.as_bytes());
        w.put("C--work-demo", "empty", b"");
        w.scan();
        let list = |query: HistoryQuery| w.svc.list(&HistoryQuery { limit: 1, ..query }).unwrap();
        let first = list(HistoryQuery::default());
        assert_eq!(first.rows[0].cli_session_id, ID_B, "the newest first");
        let second = list(HistoryQuery {
            before: first.next.clone(),
            ..Default::default()
        });
        assert_eq!(second.rows[0].cli_session_id, ID_A);
        assert_eq!(second.next, None, "the empty conversation is hidden");
        let shown = w
            .svc
            .list(&HistoryQuery {
                show_empty: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(shown.rows.len(), 3);
        let folder = list(HistoryQuery {
            scope: Some(HistoryScope::Folder),
            folder: Some("c:/work/demo/".into()),
            ..Default::default()
        });
        assert_eq!(folder.rows[0].cli_session_id, ID_A);
        let found = list(HistoryQuery {
            text: "pars".into(),
            ..Default::default()
        });
        assert_eq!(
            found.rows[0].cli_session_id, ID_B,
            "the last word is a prefix"
        );
        let created = list(HistoryQuery {
            sort: Some(HistorySort::Created),
            ..Default::default()
        });
        assert_eq!(created.rows[0].cli_session_id, ID_B);
    }
}
