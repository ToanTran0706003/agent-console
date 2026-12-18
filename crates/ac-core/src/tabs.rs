//! The tabs of the title bar, per workspace (S-SH-4, M28-T06). A workspace is a worktree, a folder project on one host, or
//! a session whose worktree row is gone. Its tabs are sessions, files, diffs and (M27-T01) terminals: plain shells
//! "Terminal 1", "Terminal 2", … that run in the folder of their session. The UI changes one tab at a time and the core
//! keeps them for the next launch. A tab's workspace is not stored: it follows from its session (`KEYS`), so a tab never
//! sits in the wrong one. A tab never outlives its session (`ON DELETE CASCADE`).
use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::Db;
use crate::error::ErrorCode;
use crate::ids::{new_id, now_rfc3339};
use crate::model::{TabKind, TabRef, TabTarget, TabsState, WorkspaceTabs};
use crate::{CoreError, Result};

/// More tabs than this are refused: a guard against a runaway client, not a limit a user meets.
pub const MAX_TABS: usize = 500;

/// Each session's workspace key. Migration 0029 holds a copy of this rule, for the tabs it moved.
const KEYS: &str = "SELECT s.id AS session_id, \
    CASE WHEN w.id IS NOT NULL THEN 'wt:' || w.id \
         WHEN p.kind = 'folder' THEN 'dir:' || p.id || '@' || s.host_id \
         ELSE 's:' || s.id END AS key \
    FROM sessions s JOIN projects p ON p.id = s.project_id LEFT JOIN worktrees w ON w.id = s.worktree_id";

/// A terminal tab's shell runs on this computer or in a WSL distro (M27-T01, M27-T08b): a session on an SSH host or in a
/// container gets none.
pub(crate) fn not_on_this_computer() -> CoreError {
    CoreError::coded(
        ErrorCode::LocalHostRequired,
        "a terminal tab runs a shell on this computer only",
    )
}

fn kind_name(kind: TabKind) -> &'static str {
    match kind {
        TabKind::Session => "session",
        TabKind::File => "file",
        TabKind::Diff => "diff",
        TabKind::Terminal => "terminal",
    }
}

/// Every tab with its workspace key, in order: by place, which keeps a workspace's tabs in the order of its strip.
fn tabs(conn: &Connection, key: Option<&str>) -> Result<Vec<(String, TabRef)>> {
    let mut statement = conn.prepare_cached(&format!(
        "WITH k AS ({KEYS}) SELECT k.key, t.id, t.kind, t.session_id, t.target, t.pinned, t.shell \
         FROM workspace_tabs t JOIN k ON k.session_id = t.session_id \
         WHERE ?1 IS NULL OR k.key = ?1 ORDER BY t.position, t.rowid"
    ))?;
    let rows = statement.query_map([key], |row| {
        let kind = match row.get::<_, String>(2)?.as_str() {
            "file" => TabKind::File,
            "diff" => TabKind::Diff,
            "terminal" => TabKind::Terminal,
            _ => TabKind::Session,
        };
        Ok((
            row.get(0)?,
            TabRef {
                id: row.get(1)?,
                kind,
                session_id: row.get(3)?,
                target: row.get(4)?,
                pinned: row.get(5)?,
                shell: row.get(6)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The lowest number no terminal tab of the workspace `key` holds (M27-T01), so a new terminal is "Terminal 1" again once
/// the older ones are closed (reference: src/renderer/src/store/terminals/tabs/creation/terminal-tab-draft.ts:69-70,86).
fn free_terminal_number(conn: &Connection, key: &str) -> Result<u32> {
    let mut statement = conn.prepare_cached(&format!(
        "WITH k AS ({KEYS}) SELECT t.target FROM workspace_tabs t JOIN k ON k.session_id = t.session_id \
         WHERE k.key = ?1 AND t.kind = 'terminal'"
    ))?;
    let taken = statement
        .query_map([key], |row| row.get::<_, Option<String>>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|target| target?.parse::<u32>().ok())
        .collect::<HashSet<_>>();
    Ok((1..).find(|n| !taken.contains(n)).unwrap_or(u32::MAX))
}

/// A workspace from its tabs (in order) and its row of `open_workspaces`, if any. Pinned tabs come first.
fn workspace(conn: &Connection, key: String, mut tabs: Vec<TabRef>) -> Result<WorkspaceTabs> {
    tabs.sort_by_key(|tab| !tab.pinned);
    let row: Option<(Option<String>, String)> = conn
        .query_row(
            "SELECT active_tab, last_visit FROM open_workspaces WHERE workspace_key = ?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (active, last_visit) = row.map_or((None, None), |(active, visit)| (active, Some(visit)));
    let active = active.filter(|id| tabs.iter().any(|tab| &tab.id == id));
    Ok(WorkspaceTabs {
        key,
        tabs,
        active,
        last_visit,
    })
}

fn one(conn: &Connection, key: &str) -> Result<WorkspaceTabs> {
    let tabs = tabs(conn, Some(key))?
        .into_iter()
        .map(|(_, tab)| tab)
        .collect();
    workspace(conn, key.to_string(), tabs)
}

/// The workspace key of the tab `id`.
fn key_of_tab(conn: &Connection, id: &str) -> Result<String> {
    conn.query_row(
        &format!("WITH k AS ({KEYS}) SELECT k.key FROM workspace_tabs t JOIN k ON k.session_id = t.session_id WHERE t.id = ?1"),
        [id],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| CoreError::NotFound(format!("tab {id}")))
}

/// Makes `id` the active tab of `key` and `key` the open workspace.
fn activate_in(conn: &Connection, key: &str, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE open_workspaces SET is_current = 0 WHERE is_current = 1 AND workspace_key <> ?1",
        [key],
    )?;
    conn.execute(
        "INSERT INTO open_workspaces(workspace_key, active_tab, last_visit, is_current) VALUES (?1, ?2, ?3, 1) \
         ON CONFLICT(workspace_key) DO UPDATE SET active_tab = excluded.active_tab, last_visit = excluded.last_visit, is_current = 1",
        params![key, id, now_rfc3339()],
    )?;
    Ok(())
}

/// Writes a workspace's tabs in `order`, in the places they already hold among all tabs.
fn write_order(conn: &Connection, order: &[&str]) -> Result<()> {
    let mut place = conn.prepare_cached("SELECT position FROM workspace_tabs WHERE id = ?1")?;
    let mut places = order
        .iter()
        .map(|id| place.query_row([id], |row| row.get::<_, i64>(0)))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    places.sort_unstable();
    let mut update =
        conn.prepare_cached("UPDATE workspace_tabs SET position = ?2 WHERE id = ?1")?;
    for (id, position) in order.iter().zip(places) {
        update.execute(params![id, position])?;
    }
    Ok(())
}

/// Every workspace that has tabs, with its tabs in order, and the open one.
pub fn get(db: &Db) -> Result<TabsState> {
    read(&db.conn())
}

fn read(conn: &Connection) -> Result<TabsState> {
    let mut grouped: Vec<(String, Vec<TabRef>)> = Vec::new();
    for (key, tab) in tabs(conn, None)? {
        match grouped.iter_mut().find(|(k, _)| *k == key) {
            Some((_, tabs)) => tabs.push(tab),
            None => grouped.push((key, vec![tab])),
        }
    }
    let current: Option<String> = conn
        .query_row(
            "SELECT workspace_key FROM open_workspaces WHERE is_current = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let workspaces = grouped
        .into_iter()
        .map(|(key, tabs)| workspace(conn, key, tabs))
        .collect::<Result<Vec<_>>>()?;
    let current = current.filter(|key| workspaces.iter().any(|w| &w.key == key));
    Ok(TabsState {
        workspaces,
        current,
    })
}

/// Opens `target`: adds its tab at the end of its session's workspace unless it is there, makes it that workspace's active
/// tab and that workspace the open one. A terminal tab is always a new one (M27-T01), numbered with the lowest number free
/// in its workspace and keeping the shell it names; its shell starts when its view asks (`term_open`).
pub fn open(db: &Db, target: TabTarget) -> Result<WorkspaceTabs> {
    let kind = kind_name(target.kind);
    let fits = match (&target.kind, target.target.as_deref()) {
        (TabKind::Session | TabKind::Terminal, None) => true,
        (TabKind::Session | TabKind::Terminal, Some(_)) | (_, None) => false,
        (_, Some(text)) => !text.is_empty(),
    };
    if !fits {
        return Err(CoreError::Invalid(match target.kind {
            TabKind::Session => "a session tab has no target".into(),
            TabKind::Terminal => "a terminal tab has no target: the core numbers it".into(),
            _ => format!("a {kind} tab needs a target"),
        }));
    }
    match (&target.kind, target.shell.as_deref()) {
        (_, None) => {}
        (TabKind::Terminal, Some(shell)) => crate::sessions::hooks::spawn::known_tab_shell(shell)?,
        (_, Some(_)) => {
            return Err(CoreError::Invalid(format!("a {kind} tab has no shell")));
        }
    }
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    read(&tx)?;
    let (key, host, host_kind): (String, String, Option<String>) = tx
        .query_row(
            &format!(
                "WITH k AS ({KEYS}) SELECT k.key, s.host_id, h.kind FROM k JOIN sessions s ON s.id = k.session_id \
                 LEFT JOIN hosts h ON h.id = s.host_id WHERE k.session_id = ?1"
            ),
            [&target.session_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("session {}", target.session_id)))?;
    let terminal = target.kind == TabKind::Terminal;
    // M27-T08b: a WSL session's terminal runs in its distro (`wsl_terminal_argv`); SSH and Docker stay refused
    if terminal && host != "local" && host_kind.as_deref() != Some("wsl") {
        return Err(not_on_this_computer());
    }
    let found: Option<String> = if terminal {
        None
    } else {
        tx.query_row(
            "SELECT id FROM workspace_tabs WHERE session_id = ?1 AND kind = ?2 AND ifnull(target, '') = ifnull(?3, '')",
            params![target.session_id, kind, target.target],
            |row| row.get(0),
        )
        .optional()?
    };
    let id = match found {
        Some(id) => id,
        None => {
            let count: i64 =
                tx.query_row("SELECT count(*) FROM workspace_tabs", [], |row| row.get(0))?;
            if count >= MAX_TABS as i64 {
                return Err(CoreError::Invalid(format!(
                    "at most {MAX_TABS} tabs are open"
                )));
            }
            let number = if terminal {
                Some(free_terminal_number(&tx, &key)?.to_string())
            } else {
                target.target
            };
            let id = new_id();
            tx.execute(
                "INSERT INTO workspace_tabs(id, session_id, kind, target, position, pinned, shell) \
                 SELECT ?1, ?2, ?3, ?4, ifnull(max(position), -1) + 1, 0, ?5 FROM workspace_tabs",
                params![id, target.session_id, kind, number, target.shell],
            )?;
            id
        }
    };
    activate_in(&tx, &key, &id)?;
    let opened = one(&tx, &key)?;
    tx.commit()?;
    Ok(opened)
}

/// The session and the shell of the terminal tab `id` (M27-T01): what its shell needs to start. Another kind is refused.
pub fn terminal(db: &Db, id: &str) -> Result<(String, Option<String>)> {
    let row: Option<(String, String, Option<String>)> = db
        .conn()
        .query_row(
            "SELECT session_id, kind, shell FROM workspace_tabs WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    match row {
        None => Err(CoreError::NotFound(format!("tab {id}"))),
        Some((session, kind, shell)) if kind == "terminal" => Ok((session, shell)),
        Some(_) => Err(CoreError::Invalid(format!("tab {id} is not a terminal"))),
    }
}

/// Makes `tab` the active tab of its workspace and that workspace the open one; `None` leaves no workspace open.
pub fn activate(db: &Db, tab: Option<&str>) -> Result<Option<WorkspaceTabs>> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    read(&tx)?;
    let opened = match tab {
        None => {
            tx.execute(
                "UPDATE open_workspaces SET is_current = 0 WHERE is_current = 1",
                [],
            )?;
            None
        }
        Some(id) => {
            let key = key_of_tab(&tx, id)?;
            activate_in(&tx, &key, id)?;
            Some(one(&tx, &key)?)
        }
    };
    tx.commit()?;
    Ok(opened)
}

/// Removes the tabs whose shells have already stopped or never started (missing ids are skipped).
/// A workspace left with no tab is no longer open.
pub fn close(db: &Db, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    read(&tx)?;
    {
        let mut delete = tx.prepare_cached("DELETE FROM workspace_tabs WHERE id = ?1")?;
        for id in ids {
            delete.execute([id])?;
        }
    }
    tx.execute(
        &format!(
            "DELETE FROM open_workspaces WHERE workspace_key NOT IN \
             (SELECT k.key FROM workspace_tabs t JOIN ({KEYS}) k ON k.session_id = t.session_id)"
        ),
        [],
    )?;
    tx.commit()?;
    Ok(())
}

/// Pins or unpins a tab: it moves to the end of the pinned tabs of its workspace, or to the start of the others.
pub fn pin(db: &Db, id: &str, pinned: bool) -> Result<WorkspaceTabs> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    read(&tx)?;
    let key = key_of_tab(&tx, id)?;
    let tabs = one(&tx, &key)?.tabs;
    let others = || tabs.iter().filter(|tab| tab.id != id);
    let order: Vec<&str> = others()
        .filter(|tab| tab.pinned)
        .map(|tab| tab.id.as_str())
        .chain([id])
        .chain(
            others()
                .filter(|tab| !tab.pinned)
                .map(|tab| tab.id.as_str()),
        )
        .collect();
    write_order(&tx, &order)?;
    tx.execute(
        "UPDATE workspace_tabs SET pinned = ?2 WHERE id = ?1",
        params![id, pinned],
    )?;
    let changed = one(&tx, &key)?;
    tx.commit()?;
    Ok(changed)
}

/// Moves a tab to index `to` of its workspace, kept inside its group (pinned or not).
pub fn move_to(db: &Db, id: &str, to: usize) -> Result<WorkspaceTabs> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    read(&tx)?;
    let key = key_of_tab(&tx, id)?;
    let tabs = one(&tx, &key)?.tabs;
    let pinned_count = tabs.iter().filter(|tab| tab.pinned).count();
    let pinned = tabs.iter().any(|tab| tab.id == id && tab.pinned);
    let (start, end) = if pinned {
        (0, pinned_count - 1)
    } else {
        (pinned_count, tabs.len() - 1)
    };
    let mut order: Vec<&str> = tabs
        .iter()
        .map(|tab| tab.id.as_str())
        .filter(|other| *other != id)
        .collect();
    order.insert(to.clamp(start, end), id);
    write_order(&tx, &order)?;
    let changed = one(&tx, &key)?;
    tx.commit()?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{TabKind, TabRef};
    use crate::CoreError;
    use rusqlite::Connection;

    /// Entries of the migration list that end with 0027, 0028 and 0029 (there is no 0016 and no 0018).
    const THROUGH_0027: usize = 25;
    const THROUGH_0028: usize = 26;
    const THROUGH_0029: usize = 27;

    /// A repo project `r` with worktrees `w1` (session `a`) and `w2` (sessions `b`, `b2`); a folder project `f` with
    /// sessions `c` and `d` on this PC and `e` on WSL; `g`, a session of `r` whose worktree row is gone.
    fn rows(conn: &Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local', 'local', 'pc');
             INSERT INTO hosts(id, kind, name, distro) VALUES ('wsl:Ubuntu', 'wsl', 'Ubuntu', 'Ubuntu');
             INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES
               ('r', 'r', 'C:/r', 'repo', 'red', 't'), ('f', 'f', 'C:/f', 'folder', 'red', 't');
             INSERT INTO repos(id, project_id, name, path, default_branch) VALUES ('r1', 'r', 'r', 'C:/r', 'main');
             INSERT INTO worktrees(id, repo_id, path, branch, base_ref, created_at) VALUES
               ('w1', 'r1', 'C:/w/1', 'one', 'main', 't'), ('w2', 'r1', 'C:/w/2', 'two', 'main', 't');",
        )
        .unwrap();
        for (id, project, worktree, host) in [
            ("a", "r", Some("w1"), "local"),
            ("b", "r", Some("w2"), "local"),
            ("b2", "r", Some("w2"), "local"),
            ("c", "f", None, "local"),
            ("d", "f", None, "local"),
            ("e", "f", None, "wsl:Ubuntu"),
            ("g", "r", None, "local"),
        ] {
            conn.execute(
                "INSERT INTO sessions(id, project_id, worktree_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, 't', 'otter', 'claude', 'chat', 'waiting_input', 't', 't')",
                rusqlite::params![id, project, worktree, host],
            )
            .unwrap();
        }
    }

    fn fixture() -> Db {
        let db = Db::open_in_memory().unwrap();
        rows(&db.conn());
        db
    }

    fn session_tab(id: &str) -> TabTarget {
        TabTarget {
            session_id: id.into(),
            kind: TabKind::Session,
            target: None,
            shell: None,
        }
    }

    fn file_tab(id: &str, path: &str) -> TabTarget {
        TabTarget {
            session_id: id.into(),
            kind: TabKind::File,
            target: Some(path.into()),
            shell: None,
        }
    }

    pub(super) fn terminal_tab(id: &str) -> TabTarget {
        TabTarget {
            session_id: id.into(),
            kind: TabKind::Terminal,
            target: None,
            shell: None,
        }
    }

    /// The numbers of a workspace's terminal tabs, in order.
    fn numbers(workspace: &WorkspaceTabs) -> Vec<&str> {
        workspace
            .tabs
            .iter()
            .filter(|tab| tab.kind == TabKind::Terminal)
            .map(|tab| tab.target.as_deref().unwrap())
            .collect()
    }

    fn keys(state: &TabsState) -> Vec<&str> {
        state.workspaces.iter().map(|w| w.key.as_str()).collect()
    }

    /// Each tab as `(session, target, pinned)`, in order.
    fn shape(tabs: &[TabRef]) -> Vec<(&str, Option<&str>, bool)> {
        tabs.iter()
            .map(|t| (t.session_id.as_str(), t.target.as_deref(), t.pinned))
            .collect()
    }

    fn count(db: &Db, sql: &str) -> i64 {
        db.conn().query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// The id of the last tab `open` returns: the one it added.
    fn add(db: &Db, target: TabTarget) -> String {
        open(db, target).unwrap().tabs.last().unwrap().id.clone()
    }

    // S-SH-4: a worktree, a folder project on one host, or the session alone
    #[test]
    fn workspace_keys_follow_the_worktree_the_folder_project_and_the_host() {
        let db = fixture();
        let key = |id: &str| open(&db, session_tab(id)).unwrap().key;
        assert_eq!(key("a"), "wt:w1");
        assert_eq!(key("b"), "wt:w2");
        assert_eq!(key("b2"), "wt:w2", "two sessions of one worktree share it");
        assert_eq!(key("c"), "dir:f@local");
        assert_eq!(
            key("d"),
            "dir:f@local",
            "the sessions of a folder project share it"
        );
        assert_eq!(key("e"), "dir:f@wsl:Ubuntu", "per host");
        assert_eq!(key("g"), "s:g");
    }

    // S-SH-4: the tabs follow their session when its worktree row goes
    #[test]
    fn a_session_whose_worktree_row_is_gone_has_a_workspace_of_its_own() {
        let db = fixture();
        open(&db, session_tab("a")).unwrap();
        open(&db, file_tab("a", "src/main.rs")).unwrap();
        // `ON DELETE SET NULL`
        db.conn()
            .execute("DELETE FROM worktrees WHERE id = 'w1'", [])
            .unwrap();
        let state = get(&db).unwrap();
        assert_eq!(keys(&state), ["s:a"]);
        assert_eq!(
            shape(&state.workspaces[0].tabs),
            [("a", None, false), ("a", Some("src/main.rs"), false)]
        );
        // a row that still names a worktree that is not there (foreign keys were off) is alone too
        db.conn()
            .execute_batch(
                "PRAGMA foreign_keys = OFF; UPDATE sessions SET worktree_id = 'nowhere' WHERE id = 'b'; PRAGMA foreign_keys = ON;",
            )
            .unwrap();
        assert_eq!(open(&db, session_tab("b")).unwrap().key, "s:b");
    }

    // S-SH-4: open adds a tab once, at the end of its workspace, and opens it there
    #[test]
    fn open_adds_a_tab_once_and_opens_its_workspace() {
        let db = fixture();
        let session = add(&db, session_tab("b"));
        let opened = open(&db, file_tab("b2", "README.md")).unwrap();
        assert_eq!(opened.key, "wt:w2");
        assert_eq!(
            shape(&opened.tabs),
            [("b", None, false), ("b2", Some("README.md"), false)]
        );
        assert_eq!(opened.tabs[0].kind, TabKind::Session);
        assert_eq!(opened.tabs[1].kind, TabKind::File);
        assert_eq!(opened.active.as_ref(), Some(&opened.tabs[1].id));
        // the same thing again selects its tab and adds none
        let again = open(&db, session_tab("b")).unwrap();
        assert_eq!(again.tabs.len(), 2);
        assert_eq!(again.active.as_ref(), Some(&session));
        // another workspace becomes the open one; the first keeps its tabs and its active tab
        open(&db, session_tab("c")).unwrap();
        let state = get(&db).unwrap();
        assert_eq!(keys(&state), ["wt:w2", "dir:f@local"]);
        assert_eq!(state.current.as_deref(), Some("dir:f@local"));
        assert_eq!(state.workspaces[0].active.as_ref(), Some(&session));
        assert!(state.workspaces.iter().all(|w| w.last_visit.is_some()));
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM open_workspaces WHERE is_current = 1"
            ),
            1
        );
    }

    // S-SH-4
    #[test]
    fn open_refuses_an_unknown_session_and_a_target_that_does_not_fit_the_kind() {
        let db = fixture();
        assert!(matches!(
            open(&db, session_tab("ghost")),
            Err(CoreError::NotFound(_))
        ));
        let mut with_target = session_tab("a");
        with_target.target = Some("x".into());
        assert!(matches!(open(&db, with_target), Err(CoreError::Invalid(_))));
        for kind in [TabKind::File, TabKind::Diff] {
            for target in [None, Some(String::new())] {
                let refused = open(
                    &db,
                    TabTarget {
                        session_id: "a".into(),
                        kind,
                        target,
                        shell: None,
                    },
                );
                assert!(matches!(refused, Err(CoreError::Invalid(_))), "{kind:?}");
            }
        }
        assert_eq!(count(&db, "SELECT count(*) FROM workspace_tabs"), 0);
    }

    // S-SH-4: a guard against a runaway client
    #[test]
    fn open_refuses_a_tab_past_the_cap() {
        let db = fixture();
        for n in 0..MAX_TABS {
            open(&db, file_tab("a", &format!("{n}.rs"))).unwrap();
        }
        assert!(matches!(
            open(&db, file_tab("a", "one-more.rs")),
            Err(CoreError::Invalid(_))
        ));
        // an open tab still opens
        assert_eq!(
            open(&db, file_tab("a", "0.rs")).unwrap().tabs.len(),
            MAX_TABS
        );
    }

    // S-SH-4: activate opens a tab's workspace; none leaves no workspace open
    #[test]
    fn activate_sets_the_active_tab_and_the_open_workspace() {
        let db = fixture();
        let a = add(&db, session_tab("a"));
        add(&db, file_tab("a", "x.rs"));
        add(&db, session_tab("c"));
        let opened = activate(&db, Some(&a)).unwrap().unwrap();
        assert_eq!(opened.key, "wt:w1");
        assert_eq!(opened.active.as_ref(), Some(&a));
        assert_eq!(get(&db).unwrap().current.as_deref(), Some("wt:w1"));
        assert_eq!(activate(&db, None).unwrap(), None);
        let state = get(&db).unwrap();
        assert_eq!(state.current, None);
        assert_eq!(
            state.workspaces[0].active.as_ref(),
            Some(&a),
            "a workspace keeps its active tab"
        );
        assert!(matches!(
            activate(&db, Some("ghost")),
            Err(CoreError::NotFound(_))
        ));
    }

    // S-SH-4: close removes tabs; a workspace left with none is no longer open
    #[test]
    fn close_removes_tabs_and_an_emptied_workspace() {
        let db = fixture();
        let a = add(&db, session_tab("a"));
        let file = add(&db, file_tab("a", "x.rs"));
        let c = add(&db, session_tab("c"));
        close(&db, &[file, "ghost".into()]).unwrap();
        let state = get(&db).unwrap();
        assert_eq!(state.workspaces[0].tabs.len(), 1);
        assert_eq!(state.workspaces[0].tabs[0].id, a);
        assert_eq!(
            state.workspaces[0].active, None,
            "the closed tab was active"
        );
        close(&db, &[c]).unwrap();
        let state = get(&db).unwrap();
        assert_eq!(keys(&state), ["wt:w1"]);
        assert_eq!(state.current, None, "the open workspace lost its last tab");
        assert_eq!(count(&db, "SELECT count(*) FROM open_workspaces"), 1);
    }

    #[test]
    fn m33_tabs_failed_load_cannot_be_closed() {
        let db = fixture();
        let id = add(&db, file_tab("a", "x.rs"));
        db.conn()
            .execute(
                "UPDATE workspace_tabs SET target = x'0102' WHERE id = ?1",
                [&id],
            )
            .unwrap();
        assert!(get(&db).is_err());
        assert!(close(&db, &[id]).is_err(), "unreadable tab was removed");
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM workspace_tabs WHERE target = x'0102'"
            ),
            1
        );
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM open_workspaces WHERE is_current = 1"
            ),
            1
        );
    }

    // S-SH-7: pin goes to the end of the pinned tabs, unpin to the start of the others, inside the tab's workspace
    #[test]
    fn pin_keeps_pinned_tabs_first_in_their_workspace() {
        let db = fixture();
        let ids: Vec<String> = ["1", "2", "3"]
            .iter()
            .map(|p| add(&db, file_tab("a", p)))
            .collect();
        add(&db, session_tab("c"));
        let order = |w: &WorkspaceTabs| {
            shape(&w.tabs)
                .into_iter()
                .map(|(_, t, p)| (t.unwrap().to_string(), p))
                .collect::<Vec<_>>()
        };
        let pinned = pin(&db, &ids[2], true).unwrap();
        assert_eq!(
            order(&pinned),
            [("3".into(), true), ("1".into(), false), ("2".into(), false)]
        );
        pin(&db, &ids[1], true).unwrap();
        let unpinned = pin(&db, &ids[2], false).unwrap();
        assert_eq!(
            order(&unpinned),
            [("2".into(), true), ("3".into(), false), ("1".into(), false)]
        );
        let state = get(&db).unwrap();
        assert_eq!(order(&state.workspaces[0]), order(&unpinned));
        assert_eq!(shape(&state.workspaces[1].tabs), [("c", None, false)]);
        assert!(matches!(
            pin(&db, "ghost", true),
            Err(CoreError::NotFound(_))
        ));
    }

    // S-SH-7: a move stays inside its group and its workspace
    #[test]
    fn move_stays_inside_the_group_and_the_workspace() {
        let db = fixture();
        let ids: Vec<String> = ["1", "2", "3", "4"]
            .iter()
            .map(|p| add(&db, file_tab("a", p)))
            .collect();
        add(&db, session_tab("b"));
        add(&db, session_tab("b2"));
        pin(&db, &ids[0], true).unwrap();
        pin(&db, &ids[1], true).unwrap();
        let targets = |w: &WorkspaceTabs| {
            w.tabs
                .iter()
                .map(|t| t.target.clone().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            targets(&move_to(&db, &ids[0], 3).unwrap()),
            ["2", "1", "3", "4"]
        );
        assert_eq!(
            targets(&move_to(&db, &ids[3], 0).unwrap()),
            ["2", "1", "4", "3"]
        );
        let state = get(&db).unwrap();
        assert_eq!(targets(&state.workspaces[0]), ["2", "1", "4", "3"]);
        assert_eq!(
            shape(&state.workspaces[1].tabs),
            [("b", None, false), ("b2", None, false)],
            "the other workspace is untouched"
        );
        assert!(matches!(
            move_to(&db, "ghost", 0),
            Err(CoreError::NotFound(_))
        ));
    }

    // S-SH-4: a tab never outlives its session
    #[test]
    fn deleting_a_session_removes_its_tabs() {
        let db = fixture();
        add(&db, session_tab("a"));
        add(&db, file_tab("a", "x.rs"));
        add(&db, session_tab("b"));
        db.conn()
            .execute("DELETE FROM sessions WHERE id = 'a'", [])
            .unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM workspace_tabs WHERE session_id = 'a'"
            ),
            0
        );
        assert_eq!(keys(&get(&db).unwrap()), ["wt:w2"]);
    }

    // S-SH-4 (M27-T01): "Terminal n" takes the lowest number free in its workspace, as the reference app does
    #[test]
    fn terminal_tab_takes_the_lowest_free_number_of_its_workspace() {
        let db = fixture();
        add(&db, session_tab("a"));
        let opened: Vec<String> = (0..3).map(|_| add(&db, terminal_tab("a"))).collect();
        let workspace = open(&db, session_tab("a")).unwrap();
        assert_eq!(numbers(&workspace), ["1", "2", "3"]);
        assert!(
            workspace
                .tabs
                .iter()
                .all(|tab| tab.shell.is_none() && !tab.pinned),
            "no shell named: the default one"
        );
        // another workspace counts on its own
        assert_eq!(numbers(&open(&db, terminal_tab("c")).unwrap()), ["1"]);
        close(&db, &[opened[1].clone()]).unwrap();
        let reopened = open(&db, terminal_tab("a")).unwrap();
        assert_eq!(
            numbers(&reopened),
            ["1", "3", "2"],
            "the free number, at the end"
        );
        assert_eq!(reopened.key, "wt:w1");
        assert_eq!(reopened.active.as_ref(), Some(&reopened.tabs[3].id));
        assert_eq!(
            numbers(&open(&db, terminal_tab("a")).unwrap()),
            ["1", "3", "2", "4"]
        );
    }

    // S-SH-4 (M27-T01): the sessions of one workspace (a folder project, two sessions of a worktree) share the numbers
    #[test]
    fn terminal_numbers_count_across_the_sessions_of_a_folder_workspace() {
        let db = fixture();
        let first = add(&db, terminal_tab("c"));
        add(&db, terminal_tab("d"));
        let opened = open(&db, terminal_tab("c")).unwrap();
        assert_eq!(opened.key, "dir:f@local");
        assert_eq!(numbers(&opened), ["1", "2", "3"]);
        assert_eq!(
            shape(&opened.tabs),
            [
                ("c", Some("1"), false),
                ("d", Some("2"), false),
                ("c", Some("3"), false)
            ]
        );
        close(&db, &[first]).unwrap();
        assert_eq!(
            shape(&open(&db, terminal_tab("d")).unwrap().tabs),
            [
                ("d", Some("2"), false),
                ("c", Some("3"), false),
                ("d", Some("1"), false)
            ]
        );
        add(&db, terminal_tab("b"));
        assert_eq!(numbers(&open(&db, terminal_tab("b2")).unwrap()), ["1", "2"]);
    }

    // S-SH-4 (M27-T01): only the terminal kind changes the target rule
    #[test]
    fn a_terminal_tab_needs_no_target_and_a_session_tab_still_refuses_one() {
        let db = fixture();
        let opened = open(&db, terminal_tab("a")).unwrap();
        assert_eq!(opened.tabs[0].kind, TabKind::Terminal);
        assert_eq!(opened.tabs[0].target.as_deref(), Some("1"));
        let mut numbered = terminal_tab("a");
        numbered.target = Some("7".into());
        assert!(
            matches!(open(&db, numbered), Err(CoreError::Invalid(_))),
            "the core numbers a terminal tab"
        );
        let mut with_target = session_tab("a");
        with_target.target = Some("x".into());
        assert!(matches!(open(&db, with_target), Err(CoreError::Invalid(_))));
        for kind in [TabKind::File, TabKind::Diff] {
            let mut no_target = file_tab("a", "x.rs");
            no_target.kind = kind;
            no_target.target = None;
            assert!(matches!(open(&db, no_target), Err(CoreError::Invalid(_))));
        }
        // a shell is a terminal's only
        for mut other in [session_tab("a"), file_tab("a", "x.rs")] {
            other.shell = Some("cmd".into());
            assert!(matches!(open(&db, other), Err(CoreError::Invalid(_))));
        }
        assert_eq!(count(&db, "SELECT count(*) FROM workspace_tabs"), 1);
        assert!(matches!(
            terminal(&db, &opened.tabs[0].id),
            Ok((session, None)) if session == "a"
        ));
        let session = add(&db, session_tab("a"));
        assert!(matches!(
            terminal(&db, &session),
            Err(CoreError::Invalid(_))
        ));
        assert!(matches!(
            terminal(&db, "ghost"),
            Err(CoreError::NotFound(_))
        ));
    }

    // S-SH-4 (M27-T01, M27-T08b): a session on an SSH host or in a container gets no terminal tab, before any row is written
    #[test]
    fn a_terminal_tab_of_a_remote_session_is_refused() {
        let db = fixture();
        db.conn()
            .execute_batch(
                "INSERT INTO hosts(id, kind, name, target) VALUES ('ssh:box', 'ssh', 'box', 'box'), ('docker:ctr', 'docker', 'ctr', 'ctr');
                 INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) VALUES
                   ('ssh', 'f', 'ssh:box', 't', 'otter', 'claude', 'terminal', 'sleeping', 't', 't'),
                   ('ctr', 'f', 'docker:ctr', 't', 'otter', 'claude', 'terminal', 'sleeping', 't', 't');",
            )
            .unwrap();
        for (session, key) in [("ssh", "dir:f@ssh:box"), ("ctr", "dir:f@docker:ctr")] {
            let refused = open(&db, terminal_tab(session)).unwrap_err();
            assert_eq!(refused.code(), ErrorCode::LocalHostRequired, "{refused}");
            assert_eq!(count(&db, "SELECT count(*) FROM workspace_tabs"), 0);
            // its other tabs still open
            assert_eq!(open(&db, session_tab(session)).unwrap().key, key);
            tabs_close_all(&db);
        }
    }

    // S-SH-4 (M27-T08b): a session on a WSL host gets terminal tabs like one of this computer, numbered in its workspace
    #[test]
    fn a_terminal_tab_of_a_wsl_session_opens() {
        let db = fixture();
        let opened = open(&db, terminal_tab("e")).unwrap();
        assert_eq!(opened.key, "dir:f@wsl:Ubuntu");
        assert_eq!(numbers(&opened), ["1"]);
        assert_eq!(opened.active.as_deref(), Some(opened.tabs[0].id.as_str()));
        assert_eq!(
            terminal(&db, &opened.tabs[0].id).unwrap(),
            ("e".to_string(), None)
        );
        assert_eq!(numbers(&open(&db, terminal_tab("e")).unwrap()), ["1", "2"]);
    }

    fn tabs_close_all(db: &Db) {
        db.conn().execute("DELETE FROM workspace_tabs", []).unwrap();
    }

    // S-SH-4 (M27-T01): the shell a terminal tab names is kept with it; an unknown one is refused
    #[test]
    fn a_terminal_tab_keeps_the_shell_it_names() {
        let db = fixture();
        let mut cmd = terminal_tab("a");
        cmd.shell = Some("cmd".into());
        let opened = open(&db, cmd).unwrap();
        assert_eq!(opened.tabs[0].shell.as_deref(), Some("cmd"));
        assert_eq!(
            terminal(&db, &opened.tabs[0].id).unwrap(),
            ("a".to_string(), Some("cmd".to_string()))
        );
        assert_eq!(
            get(&db).unwrap().workspaces[0].tabs[0].shell.as_deref(),
            Some("cmd")
        );
        let mut unknown = terminal_tab("a");
        unknown.shell = Some("fish".into());
        assert!(matches!(open(&db, unknown), Err(CoreError::Invalid(_))));
        assert_eq!(count(&db, "SELECT count(*) FROM workspace_tabs"), 1);
    }

    /// A workspace as `(key, [(session, pinned)], active session)`, without the tab ids (an upgrade makes new ones).
    type Migrated = (String, Vec<(String, bool)>, Option<String>);

    /// What `get` returns after an upgrade, and the open workspace.
    fn migrated(db: &Db) -> (Vec<Migrated>, Option<String>) {
        let state = get(db).unwrap();
        let workspaces = state
            .workspaces
            .iter()
            .map(|w| {
                let active = w.active.as_ref().map(|id| {
                    w.tabs
                        .iter()
                        .find(|t| &t.id == id)
                        .unwrap()
                        .session_id
                        .clone()
                });
                let tabs = w
                    .tabs
                    .iter()
                    .map(|t| (t.session_id.clone(), t.pinned))
                    .collect();
                (w.key.clone(), tabs, active)
            })
            .collect();
        (workspaces, state.current)
    }

    fn workspace(key: &str, tabs: &[(&str, bool)], active: Option<&str>) -> Migrated {
        (
            key.into(),
            tabs.iter()
                .map(|(id, pinned)| ((*id).into(), *pinned))
                .collect(),
            active.map(Into::into),
        )
    }

    // S-SH-4, S-SH-7: the upgrade from 0028 keeps every tab, its order, its pin and the focus
    #[test]
    fn migration_moves_the_tabs_of_0028_into_their_workspaces() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("tabs.db");
        {
            let db = Db::open_at_version(&path, THROUGH_0028);
            let conn = db.conn();
            rows(&conn);
            conn.execute_batch(
                "INSERT INTO open_tabs(session_id, position, focused, pinned) VALUES
                   ('b', 0, 0, 1), ('c', 1, 0, 1), ('a', 2, 0, 0), ('d', 3, 1, 0), ('b2', 4, 0, 0), ('g', 5, 0, 0);
                 PRAGMA foreign_keys = OFF;
                 INSERT INTO open_tabs(session_id, position, focused, pinned) VALUES ('gone', 6, 0, 0);
                 PRAGMA foreign_keys = ON;",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(
            migrated(&db),
            (
                vec![
                    workspace("wt:w2", &[("b", true), ("b2", false)], None),
                    workspace("dir:f@local", &[("c", true), ("d", false)], Some("d")),
                    workspace("wt:w1", &[("a", false)], None),
                    workspace("s:g", &[("g", false)], None),
                ],
                Some("dir:f@local".into())
            )
        );
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM sqlite_master WHERE name = 'open_tabs'"
            ),
            0,
            "the old table is gone"
        );
        drop(db);
    }

    /// Every row of `workspace_tabs` with its rowid (the tie-break of `position`), and every row of `open_workspaces`.
    type Rows = (
        Vec<(i64, String, String, String, Option<String>, i64, bool)>,
        Vec<(String, Option<String>, String, bool)>,
    );

    fn raw_rows(db: &Db) -> Rows {
        let conn = db.conn();
        let tabs = conn
            .prepare("SELECT rowid, id, session_id, kind, target, position, pinned FROM workspace_tabs ORDER BY rowid")
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let open = conn
            .prepare("SELECT workspace_key, active_tab, last_visit, is_current FROM open_workspaces ORDER BY workspace_key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        (tabs, open)
    }

    // S-SH-4, S-SH-7 (M27-T01): 0030 rebuilds `workspace_tabs` so that it takes terminal tabs and their shell; every tab
    // keeps its id, place, pin and workspace, and every workspace its active tab and the open one stays open
    #[test]
    fn upgrade_from_0029_keeps_every_tab_place_pin_and_active_tab() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("tabs.db");
        let rows_before = {
            let db = Db::open_at_version(&path, THROUGH_0029);
            rows(&db.conn());
            // `t7` is written before `t5` and shares its place: only the rowid orders them, against the order of the ids
            db.conn()
                .execute_batch(
                    "INSERT INTO workspace_tabs(id, session_id, kind, target, position, pinned) VALUES
                       ('t1', 'b', 'session', NULL, 0, 1), ('t2', 'a', 'file', 'src/x.rs', 1, 0),
                       ('t3', 'b2', 'diff', 'staged:y.rs', 2, 0), ('t4', 'c', 'session', NULL, 3, 1),
                       ('t7', 'a', 'file', 'src/y.rs', 4, 0), ('t5', 'a', 'session', NULL, 4, 0),
                       ('t6', 'd', 'file', 'z.md', 5, 0), ('t8', 'g', 'session', NULL, 6, 0);
                     INSERT INTO open_workspaces(workspace_key, active_tab, last_visit, is_current) VALUES
                       ('wt:w2', 't3', '2026-12-01T00:00:00Z', 0), ('dir:f@local', 't6', '2026-12-02T00:00:00Z', 1),
                       ('wt:w1', NULL, '2026-12-03T00:00:00Z', 0), ('s:g', 't8', '2026-12-04T00:00:00Z', 0);",
                )
                .unwrap();
            raw_rows(&db)
        };
        let db = Db::open(&path).unwrap();
        assert_eq!(raw_rows(&db), rows_before);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM workspace_tabs WHERE shell IS NOT NULL"
            ),
            0,
            "no tab has a shell yet"
        );
        let state = get(&db).unwrap();
        let ids = |w: &WorkspaceTabs| w.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            state
                .workspaces
                .iter()
                .map(|w| (w.key.as_str(), ids(w), w.active.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("wt:w2", vec!["t1".to_string(), "t3".into()], Some("t3")),
                // by place, then by rowid: `t7` before `t5`
                ("wt:w1", vec!["t2".into(), "t7".into(), "t5".into()], None),
                ("dir:f@local", vec!["t4".into(), "t6".into()], Some("t6")),
                ("s:g", vec!["t8".into()], Some("t8")),
            ]
        );
        assert_eq!(state.current.as_deref(), Some("dir:f@local"));
        assert!(state.workspaces[0].tabs[0].pinned && state.workspaces[2].tabs[0].pinned);
        assert!(state
            .workspaces
            .iter()
            .flat_map(|w| &w.tabs)
            .all(|t| t.kind != TabKind::Terminal && t.shell.is_none()));
        // the rebuilt table keeps every rule of 0029 and takes terminal tabs
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM pragma_index_list('workspace_tabs') WHERE name = 'workspace_tabs_once'"
            ),
            1
        );
        let terminal = add(&db, terminal_tab("a"));
        for bad in [
            "INSERT INTO workspace_tabs(id, session_id, kind, target, position) VALUES ('x', 'a', 'file', 'src/x.rs', 9)",
            "INSERT INTO workspace_tabs(id, session_id, kind, target, position) VALUES ('x', 'a', 'session', 'z', 9)",
            "INSERT INTO workspace_tabs(id, session_id, kind, target, position) VALUES ('x', 'a', 'browser', 'z', 9)",
            "INSERT INTO workspace_tabs(id, session_id, kind, target, position, shell) VALUES ('x', 'a', 'file', 'q', 9, 'cmd')",
            "INSERT INTO workspace_tabs(id, session_id, kind, target, position) VALUES ('x', 'ghost', 'file', 'q', 9)",
        ] {
            assert!(db.conn().execute(bad, []).is_err(), "{bad}");
        }
        assert_eq!(count(&db, "PRAGMA foreign_keys"), 1);
        assert_eq!(
            count(&db, "SELECT count(*) FROM pragma_foreign_key_check"),
            0
        );
        // the foreign keys of the rebuilt table still act: a session's tabs go with it, an active tab leaves a gap
        db.conn()
            .execute("DELETE FROM sessions WHERE id = 'a'", [])
            .unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM workspace_tabs WHERE session_id = 'a'"
            ),
            0
        );
        assert!(!get(&db)
            .unwrap()
            .workspaces
            .iter()
            .any(|w| w.tabs.iter().any(|t| t.id == terminal)));
        db.conn()
            .execute("DELETE FROM sessions WHERE id = 'g'", [])
            .unwrap();
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM open_workspaces WHERE workspace_key = 's:g' AND active_tab IS NULL"
            ),
            1
        );
        drop(db);
    }

    // S-SH-4: the upgrade from 0027, before tabs could be pinned
    #[test]
    fn migration_moves_the_tabs_of_0027_into_their_workspaces() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("tabs.db");
        {
            let db = Db::open_at_version(&path, THROUGH_0027);
            let conn = db.conn();
            rows(&conn);
            conn.execute_batch(
                "INSERT INTO open_tabs(session_id, position, focused) VALUES ('e', 0, 1), ('a', 1, 0);",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(
            migrated(&db),
            (
                vec![
                    workspace("dir:f@wsl:Ubuntu", &[("e", false)], Some("e")),
                    workspace("wt:w1", &[("a", false)], None),
                ],
                Some("dir:f@wsl:Ubuntu".into())
            )
        );
        drop(db);
    }
}

/// The shells of terminal tabs (M27-T01), through `Core`: real shells of this computer, so Windows only.
#[cfg(all(test, windows))]
mod shells {
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use crate::model::{AddMode, AddProjectInput, TabKind, TabTarget};
    use crate::sessions::terminal::tab_key;
    use crate::Core;

    /// The folder every shell of these tests should start in: its name is in a shell's prompt.
    const FOLDER: &str = "tab-cwd-proof";

    fn open_core(data: &Path) -> Core {
        Core::open(data, crate::events::RecordingSink::new()).unwrap()
    }

    /// A folder project at `<data>/tab-cwd-proof` with the sleeping chat sessions `ids`: nothing runs until a tab asks.
    fn sessions(core: &Core, data: &Path, ids: &[&str]) {
        let folder = data.join(FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: folder.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        for id in ids {
            core.db
                .conn()
                .execute(
                    "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
                     VALUES (?1, ?2, 'local', 't', 'otter', 'claude', 'chat', 'sleeping', 't', 't')",
                    rusqlite::params![id, project.id],
                )
                .unwrap();
        }
    }

    fn open_tab(core: &Core, session: &str, shell: Option<&str>) -> String {
        let opened = core
            .tabs_open(TabTarget {
                session_id: session.into(),
                kind: TabKind::Terminal,
                target: None,
                shell: shell.map(Into::into),
            })
            .unwrap();
        opened.tabs.last().unwrap().id.clone()
    }

    /// Attaches a view to the tab's shell (wide, so a prompt never wraps); what it prints lands in the returned text.
    fn attach(core: &Core, tab: &str) -> Arc<Mutex<String>> {
        let seen = Arc::new(Mutex::new(String::new()));
        let sink = seen.clone();
        let attached = core
            .term_open(
                tab,
                400,
                30,
                Box::new(move |data| {
                    sink.lock().unwrap().push_str(&data);
                    true
                }),
                Box::new(|| {}),
            )
            .unwrap();
        assert!(attached.subscription.is_some());
        seen
    }

    fn wait_for(seen: &Mutex<String>, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !seen.lock().unwrap().contains(text) {
            assert!(
                Instant::now() < deadline,
                "no {text:?} in {:?}",
                seen.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The process of the tab's shell, held open so that its end can be awaited.
    fn shell_process(core: &Core, tab: &str) -> std::os::windows::io::OwnedHandle {
        let key = tab_key(tab);
        let pid = core
            .pty
            .list()
            .into_iter()
            .find(|pty| pty.id == key)
            .and_then(|pty| pty.pid)
            .expect("the tab's shell runs");
        crate::testing::running_process(pid)
    }

    fn running(core: &Core, tab: &str) -> bool {
        let key = tab_key(tab);
        core.pty.is_alive(&key) || core.pty.list().iter().any(|pty| pty.id == key)
    }

    // S-SH-4 (M27-T01): the shell starts in the session's folder, with the default shell of a chat session's terminal
    #[test]
    fn a_terminal_tab_shell_starts_in_the_session_folder() {
        let data = crate::testing::temp_dir();
        let core = open_core(data.path());
        sessions(&core, data.path(), &["s"]);
        assert!(core.sessions.get("s").unwrap().cwd.ends_with(FOLDER));
        let tab = open_tab(&core, "s", None);
        assert!(
            !running(&core, &tab),
            "a tab's shell starts when its view asks"
        );
        let seen = attach(&core, &tab);
        assert!(running(&core, &tab));
        // the prompt names the folder the shell runs in
        wait_for(&seen, FOLDER);
        // a second view (the output now goes to it) attaches to the same shell, never a second one
        let before = core.pty.list().len();
        let seen = attach(&core, &tab);
        assert_eq!(core.pty.list().len(), before);
        // keys and sizes go to it through the tab's id
        core.term_write(&tab, "echo typed-into-the-tab\r").unwrap();
        wait_for(&seen, "typed-into-the-tab");
        core.term_resize(&tab, 120, 40).unwrap();
        core.pty.kill_all_and_wait();
    }

    // S-SH-4 (M27-T01): closing a terminal tab ends its shell, and only that one
    #[test]
    fn closing_a_terminal_tab_ends_its_shell() {
        let data = crate::testing::temp_dir();
        let core = open_core(data.path());
        sessions(&core, data.path(), &["s"]);
        let closed = open_tab(&core, "s", Some("cmd"));
        let kept = open_tab(&core, "s", Some("cmd"));
        wait_for(&attach(&core, &closed), FOLDER);
        wait_for(&attach(&core, &kept), FOLDER);
        let process = shell_process(&core, &closed);
        core.tabs_close(std::slice::from_ref(&closed)).unwrap();
        crate::testing::wait_for_process_exit_within(&process, 10_000);
        assert!(!running(&core, &closed));
        assert!(
            core.term_write(&closed, "x").is_err(),
            "nothing to write to"
        );
        assert!(running(&core, &kept), "the other tab's shell runs on");
        core.pty.kill_all_and_wait();
    }

    /// Polls `done` for up to 30 seconds.
    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    // S-SH-4 (M27-T02): closing a terminal tab asks while its shell runs a command: a process in the shell's job beside the
    // shell itself. No shell yet, an idle one and an ended one run nothing. Measured on Windows 11 (build 26300, 09/12/2026):
    // an idle shell's job holds the shell alone (pwsh.exe, powershell.exe or cmd.exe), no conhost, which ConPTY runs outside
    // it; while `ping` runs it holds the shell and PING.EXE.
    #[test]
    fn a_terminal_tab_runs_work_only_while_its_shell_runs_a_command() {
        let data = crate::testing::temp_dir();
        let core = open_core(data.path());
        sessions(&core, data.path(), &["s"]);
        let tab = open_tab(&core, "s", Some("cmd"));
        assert!(!core.term_running_work(&tab), "no shell has started");
        let seen = attach(&core, &tab);
        wait_for(&seen, FOLDER);
        assert!(!core.term_running_work(&tab), "an idle shell runs nothing");
        // about four seconds of work, which then ends by itself and leaves the shell idle again
        core.term_write(&tab, "ping -n 5 127.0.0.1\r").unwrap();
        wait_until("the ping runs", || core.term_running_work(&tab));
        wait_until("the ping ended", || !core.term_running_work(&tab));
        let process = shell_process(&core, &tab);
        core.term_write(&tab, "exit\r").unwrap();
        crate::testing::wait_for_process_exit_within(&process, 10_000);
        wait_until("the shell's end is known", || {
            !core.pty.is_alive(&tab_key(&tab))
        });
        assert!(!core.term_running_work(&tab), "an ended shell runs nothing");
        core.pty.kill_all_and_wait();
    }

    // S-SH-4 (M27-T08b): a terminal tab of a WSL session whose distro is stopped (or whose state cannot be read) starts no
    // shell: Termplex never boots a distro unasked (`wsl.exe -d` would). The view gets the refusal and offers the start. No
    // real `wsl.exe` runs here: the distro list is a pretend one, and a spawn would fail the test before it starts anything.
    #[test]
    fn a_stopped_distro_starts_no_shell() {
        let data = crate::testing::temp_dir();
        let core = open_core(data.path());
        core.db
            .conn()
            .execute_batch(
                "INSERT INTO hosts(id, kind, name, distro, work_root) VALUES
                   ('wsl:Ac-Test-Stopped', 'wsl', 'Ac-Test-Stopped', 'Ac-Test-Stopped', '/home/demo/work');
                 INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('r', 'r', 'C:/r', 'repo', 'red', 't');
                 INSERT INTO repos(id, project_id, name, path, default_branch) VALUES ('r1', 'r', 'r', 'C:/r', 'main');
                 INSERT INTO worktrees(id, repo_id, path, branch, base_ref, created_at) VALUES
                   ('w1', 'r1', '/home/demo/work/ac-wt-w1', 'one', 'main', 't');
                 INSERT INTO sessions(id, project_id, worktree_id, host_id, title, creature, agent, mode, state, created_at, updated_at)
                   VALUES ('s', 'r', 'w1', 'wsl:Ac-Test-Stopped', 't', 'otter', 'claude', 'terminal', 'sleeping', 't', 't');
                 INSERT INTO workspace_tabs(id, session_id, kind, target, position, pinned) VALUES ('t1', 's', 'terminal', '1', 0, 0);",
            )
            .unwrap();
        let session = core.sessions.get("s").unwrap();
        assert_eq!(session.cwd, "/home/demo/work/ac-wt-w1");
        let sink = Arc::downgrade(&core.sessions.event_sink());
        for (what, list) in [
            ("another distro runs", Some(vec!["Other".to_string()])),
            ("none runs", Some(vec![])),
            ("the list cannot be read", None),
        ] {
            *core.pty.before_spawn.lock().unwrap() = Some(Box::new(|key: &str| {
                panic!("{key} spawned: a stopped distro starts no shell")
            }));
            let asked = std::cell::Cell::new(false);
            let refused = core
                .terminal
                .attach_tab_on(
                    "t1",
                    &session,
                    None,
                    80,
                    24,
                    Box::new(|_| true),
                    Box::new(|| {}),
                    sink.clone(),
                    || {
                        asked.set(true);
                        list
                    },
                )
                .unwrap_err();
            assert_eq!(
                refused.code(),
                crate::error::ErrorCode::RemoteTerminalRefused,
                "{what}: {refused}"
            );
            assert!(asked.get(), "{what}: the distro list is read");
            assert!(!running(&core, "t1"), "{what}");
            assert!(core.term_write("t1", "x").is_err(), "{what}");
        }
        core.pty.before_spawn.lock().unwrap().take();
    }

    // S-SH-4 (M27-T01): a session's terminal tabs go with it, and so do their shells
    #[test]
    fn deleting_a_session_ends_its_terminal_tabs_shells() {
        let data = crate::testing::temp_dir();
        let core = open_core(data.path());
        sessions(&core, data.path(), &["gone", "kept"]);
        let tabs = [
            open_tab(&core, "gone", Some("cmd")),
            open_tab(&core, "gone", Some("cmd")),
        ];
        let other = open_tab(&core, "kept", Some("cmd"));
        for tab in tabs.iter().chain([&other]) {
            wait_for(&attach(&core, tab), FOLDER);
        }
        let processes: Vec<_> = tabs.iter().map(|tab| shell_process(&core, tab)).collect();
        core.sessions.delete("gone", false).unwrap();
        for (tab, process) in tabs.iter().zip(&processes) {
            crate::testing::wait_for_process_exit_within(process, 10_000);
            assert!(!running(&core, tab));
        }
        assert!(
            running(&core, &other),
            "another session's tab keeps its shell"
        );
        let state = core.tabs_get().unwrap();
        assert_eq!(state.workspaces.len(), 1);
        assert_eq!(state.workspaces[0].tabs.len(), 1);
        assert_eq!(state.workspaces[0].tabs[0].id, other);
        core.pty.kill_all_and_wait();
    }

    // S-SH-4 (M27-T01): the shell a tab names is kept across a restart; the tab comes back without a shell, and its view's
    // first ask starts that shell again in the same folder
    #[test]
    fn a_terminal_tab_remembers_its_shell() {
        let data = crate::testing::temp_dir();
        let tab = {
            let core = open_core(data.path());
            sessions(&core, data.path(), &["s"]);
            assert!(core
                .tabs_open(TabTarget {
                    session_id: "s".into(),
                    kind: TabKind::Terminal,
                    target: None,
                    shell: Some("fish".into()),
                })
                .is_err());
            let tab = open_tab(&core, "s", Some("cmd"));
            wait_for(&attach(&core, &tab), "Microsoft Windows");
            core.pty.kill_all_and_wait();
            tab
        };
        let core = open_core(data.path());
        let state = core.tabs_get().unwrap();
        let kept = &state.workspaces[0].tabs[0];
        assert_eq!(
            (kept.id.as_str(), kept.target.as_deref()),
            (tab.as_str(), Some("1"))
        );
        assert_eq!(kept.shell.as_deref(), Some("cmd"));
        assert!(!running(&core, &tab), "nothing starts at launch");
        let seen = attach(&core, &tab);
        // cmd's banner: neither PowerShell prints it
        wait_for(&seen, "Microsoft Windows");
        wait_for(&seen, FOLDER);
        core.pty.kill_all_and_wait();
    }
}
