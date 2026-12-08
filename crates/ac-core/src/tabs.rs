//! The tabs of the title bar, per workspace (S-SH-4, M28-T06). A workspace is a worktree, a folder project on one host, or
//! a session whose worktree row is gone. Its tabs are sessions, files and diffs. The UI changes one tab at a time and the
//! core keeps them for the next launch. A tab's workspace is not stored: it follows from its session (`KEYS`), so a tab
//! never sits in the wrong one. A tab never outlives its session (`ON DELETE CASCADE`).
use rusqlite::{params, Connection, OptionalExtension};

use crate::db::Db;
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

/// Every tab with its workspace key, in order: by place, which keeps a workspace's tabs in the order of its strip.
fn tabs(conn: &Connection, key: Option<&str>) -> Result<Vec<(String, TabRef)>> {
    let mut statement = conn.prepare_cached(&format!(
        "WITH k AS ({KEYS}) SELECT k.key, t.id, t.kind, t.session_id, t.target, t.pinned \
         FROM workspace_tabs t JOIN k ON k.session_id = t.session_id \
         WHERE ?1 IS NULL OR k.key = ?1 ORDER BY t.position, t.rowid"
    ))?;
    let rows = statement.query_map([key], |row| {
        let kind = match row.get::<_, String>(2)?.as_str() {
            "file" => TabKind::File,
            "diff" => TabKind::Diff,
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
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    let conn = db.conn();
    let mut grouped: Vec<(String, Vec<TabRef>)> = Vec::new();
    for (key, tab) in tabs(&conn, None)? {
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
        .map(|(key, tabs)| workspace(&conn, key, tabs))
        .collect::<Result<Vec<_>>>()?;
    let current = current.filter(|key| workspaces.iter().any(|w| &w.key == key));
    Ok(TabsState {
        workspaces,
        current,
    })
}

/// Opens `target`: adds its tab at the end of its session's workspace unless it is there, makes it that workspace's active
/// tab and that workspace the open one.
pub fn open(db: &Db, target: TabTarget) -> Result<WorkspaceTabs> {
    let kind = match target.kind {
        TabKind::Session => "session",
        TabKind::File => "file",
        TabKind::Diff => "diff",
    };
    let fits = match (&target.kind, target.target.as_deref()) {
        (TabKind::Session, None) => true,
        (TabKind::Session, Some(_)) | (_, None) => false,
        (_, Some(text)) => !text.is_empty(),
    };
    if !fits {
        return Err(CoreError::Invalid(format!(
            "a {kind} tab {} a target",
            if target.kind == TabKind::Session {
                "has no"
            } else {
                "needs"
            }
        )));
    }
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    let key: String = tx
        .query_row(
            &format!("WITH k AS ({KEYS}) SELECT key FROM k WHERE session_id = ?1"),
            [&target.session_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("session {}", target.session_id)))?;
    let found: Option<String> = tx
        .query_row(
            "SELECT id FROM workspace_tabs WHERE session_id = ?1 AND kind = ?2 AND ifnull(target, '') = ifnull(?3, '')",
            params![target.session_id, kind, target.target],
            |row| row.get(0),
        )
        .optional()?;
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
            let id = new_id();
            tx.execute(
                "INSERT INTO workspace_tabs(id, session_id, kind, target, position, pinned) \
                 SELECT ?1, ?2, ?3, ?4, ifnull(max(position), -1) + 1, 0 FROM workspace_tabs",
                params![id, target.session_id, kind, target.target],
            )?;
            id
        }
    };
    activate_in(&tx, &key, &id)?;
    let opened = one(&tx, &key)?;
    tx.commit()?;
    Ok(opened)
}

/// Makes `tab` the active tab of its workspace and that workspace the open one; `None` leaves no workspace open.
pub fn activate(db: &Db, tab: Option<&str>) -> Result<Option<WorkspaceTabs>> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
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

/// Removes the tabs (an id that is not a tab is skipped). A workspace left with no tab is no longer open.
pub fn close(db: &Db, ids: &[String]) -> Result<()> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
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

    /// Entries of the migration list that end with 0027 and with 0028 (there is no 0016 and no 0018).
    const THROUGH_0027: usize = 25;
    const THROUGH_0028: usize = 26;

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
        }
    }

    fn file_tab(id: &str, path: &str) -> TabTarget {
        TabTarget {
            session_id: id.into(),
            kind: TabKind::File,
            target: Some(path.into()),
        }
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
