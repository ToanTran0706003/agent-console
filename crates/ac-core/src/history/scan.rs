//! The history scan (S-HI-6, S-HI-7). It lists the roots, opens only the session files (Claude:
//! `<root>\projects\<folder>\*.jsonl`, one level down and no deeper), reads only the bytes added since the last scan,
//! and writes the index in batches of at most `BATCH` files, the connection free between them (S-RS-9 style). It runs
//! on a thread of its own at below-normal priority and yields between files (CEO N2).

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension};

use super::claude::{self, Acc};
use super::{provider_of, row_id, Root, RootsFn};
use crate::db::Db;
use crate::events::{CoreEvent, EventSink};
use crate::model::{AgentKind, HistoryScanStatus};
use crate::Result;

/// Files written in one hold of the connection.
pub(crate) const BATCH: usize = 500;
/// The shortest time between two progress events: at most 4 a second (S-HI-7). 260 ms, not 250: an event reaches the
/// window a little after its time is taken, so four exact gaps could still put five events inside one second.
pub(crate) const EVENT_GAP: Duration = Duration::from_millis(260);

/// One entry of a folder listing. Listing a folder never opens the files in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    /// Milliseconds since 1970.
    pub mtime: i64,
}

/// The scanner's only way to the disk, so that a test can record what it opened.
pub trait Files: Send + Sync {
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>>;
    /// Opens `path` for reading, positioned at `offset`. Never for writing.
    fn open_at(&self, path: &Path, offset: u64) -> std::io::Result<Box<dyn Read + Send>>;
}

pub struct DiskFiles;

impl Files for DiskFiles {
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            // On Windows the listing carries the metadata: no file is opened here. A link is neither a file nor a
            // folder, so it is skipped.
            let meta = entry.metadata()?;
            if !meta.is_dir() && !meta.is_file() {
                continue;
            }
            out.push(Entry {
                path: entry.path(),
                is_dir: meta.is_dir(),
                size: if meta.is_file() { meta.len() } else { 0 },
                mtime: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as i64),
            });
        }
        Ok(out)
    }

    fn open_at(&self, path: &Path, offset: u64) -> std::io::Result<Box<dyn Read + Send>> {
        // std opens with read, write and delete sharing: the CLI keeps appending while the scan reads.
        let mut file = std::fs::File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        Ok(Box::new(file))
    }
}

/// What the index knows of a file from the last scan.
#[derive(Debug, Clone, Copy)]
struct Known {
    root_id: i64,
    size: u64,
    mtime: i64,
    offset: u64,
    unreadable: bool,
}

/// One file's new state, waiting for its batch.
struct Write {
    root_id: i64,
    agent: AgentKind,
    path: String,
    size: u64,
    mtime: i64,
    offset: u64,
    unreadable: bool,
    acc: Acc,
}

#[derive(Default)]
struct State {
    status: HistoryScanStatus,
    /// A rescan was asked for while a scan ran: it goes again when it ends.
    again: bool,
    last_emit: Option<Instant>,
    thread: Option<JoinHandle<()>>,
}

pub(crate) struct Scanner {
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
    roots: RootsFn,
    pub(crate) files: Arc<dyn Files>,
    state: Mutex<State>,
    stop: AtomicBool,
}

impl Scanner {
    pub(crate) fn new(
        db: Arc<Db>,
        sink: Arc<dyn EventSink>,
        roots: RootsFn,
        files: Arc<dyn Files>,
    ) -> Arc<Scanner> {
        Arc::new(Scanner {
            db,
            sink,
            roots,
            files,
            state: Mutex::default(),
            stop: AtomicBool::new(false),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn status(&self) -> HistoryScanStatus {
        self.lock().status.clone()
    }

    /// Starts a scan on its own thread and returns at once. While one runs, it is asked to go once more when it ends.
    pub(crate) fn start(self: &Arc<Self>) -> Result<()> {
        let mut state = self.lock();
        if state.status.running {
            state.again = true;
            return Ok(());
        }
        if self.stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let me = Arc::clone(self);
        // A thread that ended is only detached here; `shutdown` joins the running one.
        match spawn_below_normal("history-scan", move || me.run()) {
            Ok(thread) => {
                state.status.running = true;
                state.thread = Some(thread);
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Runs a scan on the calling thread (tests and the speed probe).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn scan_now(&self) {
        self.lock().status.running = true;
        self.run();
    }

    /// Stops a running scan between two files and waits for its thread.
    pub(crate) fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let thread = self.lock().thread.take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn run(&self) {
        loop {
            if let Err(error) = self.scan() {
                tracing::warn!(%error, "the history scan failed");
            }
            let mut state = self.lock();
            if state.again && !self.stopped() {
                state.again = false;
                continue;
            }
            state.again = false;
            state.status.running = false;
            state.last_emit = Some(Instant::now());
            let status = state.status.clone();
            drop(state);
            // The one event at the end, whatever the gap.
            self.sink.emit(CoreEvent::HistoryScan(status));
            return;
        }
    }

    /// A progress event, unless the last one went less than `EVENT_GAP` ago.
    fn progress(&self) {
        let mut state = self.lock();
        if state.last_emit.is_some_and(|at| at.elapsed() < EVENT_GAP) {
            return;
        }
        state.last_emit = Some(Instant::now());
        let status = state.status.clone();
        drop(state);
        self.sink.emit(CoreEvent::HistoryScan(status));
    }

    fn scan(&self) -> Result<()> {
        let roots = self.register((self.roots)())?;
        let mut found = Vec::new();
        // Only the rows of a root whose listing ended without an error can be dropped as gone.
        let mut walked = HashSet::new();
        for (root_id, root) in &roots {
            if self.stopped() {
                return Ok(());
            }
            match root.agent {
                AgentKind::Claude => match self.walk_claude(&root.path) {
                    Ok(files) => {
                        walked.insert(*root_id);
                        found.extend(files.into_iter().map(|e| (*root_id, root.agent, e)));
                    }
                    Err(error) => {
                        tracing::warn!(%error, root = %root.path.display(), "could not list a history root")
                    }
                },
                // No Codex parser until T01's Codex half records the format (M25-T01 BLOCKED line): its roots are
                // registered and not read, so no Codex file is listed as "cannot read".
                AgentKind::Codex | AgentKind::Blank => {}
            }
        }
        {
            let mut state = self.lock();
            state.status.files_total = found.len() as u32;
            state.status.files_done = 0;
        }
        self.progress();
        let known = self.known()?;
        let present: HashSet<String> = found.iter().map(|(_, _, e)| key(&e.path)).collect();
        let gone: Vec<String> = known
            .iter()
            .filter(|(path, k)| walked.contains(&k.root_id) && !present.contains(*path))
            .map(|(path, _)| path.clone())
            .collect();
        for chunk in gone.chunks(BATCH) {
            self.drop_files(chunk)?;
            self.db.between_steps()?;
        }
        let mut batch = Vec::new();
        for (root_id, agent, entry) in found {
            if self.stopped() {
                break;
            }
            std::thread::yield_now();
            let path = key(&entry.path);
            if let Some(write) = self.read_file(root_id, agent, &path, &entry, known.get(&path)) {
                batch.push(write);
            }
            if batch.len() >= BATCH {
                self.write(&mut batch)?;
                self.db.between_steps()?;
            }
            self.lock().status.files_done += 1;
            self.progress();
        }
        if !batch.is_empty() {
            self.write(&mut batch)?;
        }
        self.count()
    }

    /// Saves the roots of this run and returns every root the index knows, older ones included: a login folder that is
    /// no longer an account still holds conversations (S-HI-5).
    fn register(&self, roots: Vec<Root>) -> Result<Vec<(i64, Root)>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        for root in &roots {
            let Some(provider) = provider_of(root.agent) else {
                continue;
            };
            tx.execute(
                "INSERT INTO history_roots(provider, path, account_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT(provider, path) DO UPDATE SET account_id = excluded.account_id",
                params![provider, root.path.to_string_lossy(), root.account_id],
            )?;
        }
        let all = {
            let mut stmt =
                tx.prepare("SELECT id, provider, path, account_id FROM history_roots ORDER BY id")?;
            let rows = stmt.query_map([], |r| {
                let provider: String = r.get(1)?;
                Ok((
                    r.get::<_, i64>(0)?,
                    Root {
                        agent: if provider == "codex" {
                            AgentKind::Codex
                        } else {
                            AgentKind::Claude
                        },
                        path: PathBuf::from(r.get::<_, String>(2)?),
                        account_id: r.get(3)?,
                    },
                ))
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        tx.commit()?;
        Ok(all)
    }

    /// `<root>\projects\<folder>\*.jsonl`. Sub-folders of a conversation folder (a subagent's own files) are not
    /// conversations, and nothing else in the root is listed.
    fn walk_claude(&self, root: &Path) -> std::io::Result<Vec<Entry>> {
        let folders = match self.files.list(&root.join("projects")) {
            Ok(folders) => folders,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for folder in folders.into_iter().filter(|e| e.is_dir) {
            let files = match self.files.list(&folder.path) {
                Ok(files) => files,
                // Removed while the scan ran.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            out.extend(files.into_iter().filter(|f| {
                !f.is_dir
                    && f.path
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("jsonl"))
            }));
        }
        Ok(out)
    }

    /// What the index knows of every file, read 500 rows at a time.
    fn known(&self) -> Result<HashMap<String, Known>> {
        let mut known = HashMap::new();
        let mut after = String::new();
        loop {
            let page = {
                let conn = self.db.conn();
                let mut stmt = conn.prepare(
                    r#"SELECT path, root_id, size, mtime, "offset", unreadable FROM history_files
                       WHERE path > ?1 ORDER BY path LIMIT ?2"#,
                )?;
                let rows = stmt.query_map(params![after, BATCH as i64], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        Known {
                            root_id: r.get(1)?,
                            size: r.get::<_, i64>(2)? as u64,
                            mtime: r.get(3)?,
                            offset: r.get::<_, i64>(4)? as u64,
                            unreadable: r.get(5)?,
                        },
                    ))
                })?;
                rows.collect::<std::result::Result<Vec<_>, _>>()?
            };
            let full = page.len() == BATCH;
            if let Some((last, _)) = page.last() {
                after = last.clone();
            }
            known.extend(page);
            if !full {
                return Ok(known);
            }
        }
    }

    /// Reads what is new in one file. `None` when it is unchanged (it is not opened) or cannot be opened now.
    fn read_file(
        &self,
        root_id: i64,
        agent: AgentKind,
        path: &str,
        entry: &Entry,
        known: Option<&Known>,
    ) -> Option<Write> {
        if let Some(k) = known {
            if k.root_id == root_id && k.size == entry.size && k.mtime == entry.mtime {
                return None;
            }
        }
        // A grown file is read from where the last read ended, on top of what it found. A shrunk or replaced file, or
        // one whose earlier reads found no conversation, is read again from the start.
        let resume = match known {
            Some(k)
                if k.root_id == root_id
                    && !k.unreadable
                    && k.offset > 0
                    && entry.size >= k.offset =>
            {
                self.load(path).ok().flatten().map(|acc| (k.offset, acc))
            }
            _ => None,
        };
        let had_readable = resume.is_some();
        let (offset, acc) = resume.unwrap_or_default();
        let parsed = self
            .files
            .open_at(&entry.path, offset)
            .and_then(|reader| claude::read(BufReader::new(reader), acc, 0));
        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(error) => {
                tracing::warn!(%error, file = %entry.path.display(), "could not read a session file");
                return None;
            }
        };
        if parsed.lines.unknown > 0 {
            tracing::debug!(
                unknown = parsed.lines.unknown,
                file = %entry.path.display(),
                "lines of a kind the parser does not know were skipped"
            );
        }
        let end = offset + parsed.consumed;
        let mut acc = parsed.acc;
        if acc.cli_session_id.is_empty() {
            acc.cli_session_id = entry
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        Some(Write {
            root_id,
            agent,
            path: path.to_string(),
            size: entry.size,
            mtime: entry.mtime,
            offset: end,
            unreadable: end > 0 && !had_readable && parsed.lines.read == 0,
            acc,
        })
    }

    /// What earlier reads of a file found, when they found a conversation.
    fn load(&self, path: &str) -> Result<Option<Acc>> {
        Ok(self
            .db
            .conn()
            .query_row(
                "SELECT cli_session_id, folder, branch, model, title, first_prompt, last_text, messages, created_at,
                        updated_at
                 FROM history_sessions WHERE path = ?1 AND messages > 0",
                [path],
                |r| {
                    Ok(Acc {
                        cli_session_id: r.get(0)?,
                        folder: r.get(1)?,
                        branch: r.get(2)?,
                        model: r.get(3)?,
                        title: r.get(4)?,
                        first_prompt: r.get(5)?,
                        last_text: r.get(6)?,
                        messages: r.get::<_, i64>(7)? as u32,
                        created_at: r.get(8)?,
                        updated_at: r.get(9)?,
                    })
                },
            )
            .optional()?)
    }

    /// Writes one batch in one transaction, and counts the index for the status.
    fn write(&self, batch: &mut Vec<Write>) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        for w in batch.drain(..) {
            let Some(provider) = provider_of(w.agent) else {
                continue;
            };
            tx.execute(
                r#"INSERT INTO history_files(path, root_id, size, mtime, "offset", unreadable)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                   ON CONFLICT(path) DO UPDATE SET root_id = excluded.root_id, size = excluded.size,
                     mtime = excluded.mtime, "offset" = excluded."offset", unreadable = excluded.unreadable"#,
                params![
                    w.path,
                    w.root_id,
                    w.size as i64,
                    w.mtime,
                    w.offset as i64,
                    w.unreadable
                ],
            )?;
            let id = row_id(w.agent, &w.acc.cli_session_id, w.root_id);
            tx.execute(
                "DELETE FROM history_sessions WHERE path = ?1 AND id <> ?2",
                params![w.path, id],
            )?;
            let at = stamp(w.mtime);
            let created = if w.acc.created_at.is_empty() {
                &at
            } else {
                &w.acc.created_at
            };
            let updated = if w.acc.updated_at.is_empty() {
                &at
            } else {
                &w.acc.updated_at
            };
            tx.execute(
                "INSERT INTO history_sessions(id, root_id, agent, cli_session_id, folder, branch, model, title,
                   first_prompt, last_text, messages, created_at, updated_at, path)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(id) DO UPDATE SET root_id = excluded.root_id, folder = excluded.folder,
                   branch = excluded.branch, model = excluded.model, title = excluded.title,
                   first_prompt = excluded.first_prompt, last_text = excluded.last_text,
                   messages = excluded.messages, created_at = excluded.created_at,
                   updated_at = excluded.updated_at, path = excluded.path",
                params![
                    id,
                    w.root_id,
                    provider,
                    w.acc.cli_session_id,
                    w.acc.folder,
                    w.acc.branch,
                    w.acc.model,
                    w.acc.title,
                    w.acc.first_prompt,
                    w.acc.last_text,
                    w.acc.messages,
                    created,
                    updated,
                    w.path
                ],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.count()
    }

    /// Counts the index for the status.
    fn count(&self) -> Result<()> {
        let (sessions, unreadable): (i64, i64) = self.db.conn().query_row(
            "SELECT (SELECT count(*) FROM history_sessions),
                    (SELECT count(*) FROM history_files WHERE unreadable = 1)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut state = self.lock();
        state.status.sessions = sessions as u32;
        state.status.unreadable = unreadable as u32;
        Ok(())
    }

    /// Drops the rows of files that are gone, their search text with them (CEO N1).
    fn drop_files(&self, paths: &[String]) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        for path in paths {
            tx.execute("DELETE FROM history_sessions WHERE path = ?1", [path])?;
            tx.execute("DELETE FROM history_files WHERE path = ?1", [path])?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A file time as the index writes times: UTC, ISO 8601, milliseconds.
fn stamp(mtime: i64) -> String {
    chrono::DateTime::from_timestamp_millis(mtime)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Spawns a thread that runs at below-normal priority (CEO N2), so the scan never competes with the window.
pub(crate) fn spawn_below_normal<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<JoinHandle<T>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            below_normal();
            work()
        })
}

fn below_normal() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: the pseudo handle of the calling thread needs no closing, and the call changes only its priority.
        if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "could not lower the history scan's priority");
        }
    }
}
