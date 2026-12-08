//! The open tabs of the title bar (S-SH-4, M20-T27 phase 1): which sessions the user opened as tabs, in what order, and which
//! one has the focus. The UI keeps the truth while it runs and writes the whole state after every user action; the core keeps
//! it for the next launch. A tab never outlives its session (`ON DELETE CASCADE`).
use std::collections::HashSet;

use rusqlite::params;

use crate::db::Db;
use crate::model::{TabRef, TabsState};
use crate::Result;

/// More tabs than this are cut from the end: a guard against a runaway client, not a limit a user meets.
pub const MAX_TABS: usize = 200;

/// The saved tabs in order, only those whose session exists.
pub fn get(db: &Db) -> Result<TabsState> {
    let conn = db.conn();
    let mut statement = conn.prepare(
        "SELECT t.session_id, t.focused, t.pinned FROM open_tabs t JOIN sessions s ON s.id = t.session_id ORDER BY t.position",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, bool>(1)?,
            row.get::<_, bool>(2)?,
        ))
    })?;
    let mut state = TabsState::default();
    for row in rows {
        let (session_id, focused, pinned) = row?;
        if focused {
            state.focused = Some(session_id.clone());
        }
        state.tabs.push(TabRef { session_id, pinned });
    }
    Ok(state)
}

/// Replaces the saved tabs with `state`, cleaned of duplicates, unknown sessions and a focus that is not a tab.
/// Pinned tabs are stored first, preserving the order within each group.
pub fn set(db: &Db, state: TabsState) -> Result<TabsState> {
    let mut conn = db.conn();
    let transaction = conn.transaction()?;
    let mut seen = HashSet::new();
    let mut tabs = Vec::new();
    {
        let mut exists = transaction.prepare("SELECT 1 FROM sessions WHERE id = ?1")?;
        for tab in state.tabs {
            if tabs.len() == MAX_TABS {
                break;
            }
            if seen.contains(&tab.session_id) || !exists.exists([&tab.session_id])? {
                continue;
            }
            seen.insert(tab.session_id.clone());
            tabs.push(tab);
        }
    }
    tabs.sort_by_key(|tab| !tab.pinned);
    let focused = state.focused.filter(|id| seen.contains(id));
    transaction.execute("DELETE FROM open_tabs", [])?;
    {
        let mut insert = transaction.prepare(
            "INSERT INTO open_tabs(session_id, position, focused, pinned) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (position, tab) in tabs.iter().enumerate() {
            let focus = i64::from(focused.as_deref() == Some(tab.session_id.as_str()));
            insert.execute(params![tab.session_id, position as i64, focus, tab.pinned])?;
        }
    }
    transaction.commit()?;
    Ok(TabsState { tabs, focused })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TabRef;
    use rusqlite::params;

    /// A database holding sessions with the given ids: the rows the `open_tabs` foreign key points at.
    fn db_with_sessions(ids: &[&str]) -> Db {
        let db = Db::open_in_memory().unwrap();
        {
            let conn = db.conn();
            conn.execute("INSERT OR IGNORE INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't')", []).unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local', 'local', 'pc')",
                [],
            )
            .unwrap();
            for id in ids {
                conn.execute(
                    "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
                     VALUES (?1, 'p', 'local', 't', 'otter', 'claude', 'chat', 'waiting_input', 't', 't')",
                    params![id],
                )
                .unwrap();
            }
        }
        db
    }

    fn state(ids: &[&str], focused: Option<&str>) -> TabsState {
        TabsState {
            tabs: ids
                .iter()
                .map(|id| TabRef {
                    session_id: (*id).to_string(),
                    pinned: false,
                })
                .collect(),
            focused: focused.map(str::to_string),
        }
    }

    // S-SH-7
    #[test]
    fn tabs_set_keeps_pinned_tabs_first_in_their_order() {
        let db = db_with_sessions(&["a", "b", "c", "d"]);
        let input = serde_json::from_value(serde_json::json!({
            "tabs": [
                {"session_id": "a"}, {"session_id": "d", "pinned": true},
                {"session_id": "c"}, {"session_id": "b", "pinned": true},
                {"session_id": "a", "pinned": true}, {"session_id": "ghost", "pinned": true}
            ],
            "focused": "c"
        }))
        .unwrap();
        let saved = set(&db, input).unwrap();
        let ids: Vec<_> = saved
            .tabs
            .iter()
            .map(|tab| tab.session_id.as_str())
            .collect();
        assert_eq!(ids, ["d", "b", "a", "c"]);
        assert_eq!(saved.focused.as_deref(), Some("c"));
    }

    // S-SH-7
    #[test]
    fn pinned_round_trips_through_get() {
        let db = db_with_sessions(&["a", "b"]);
        let expected = serde_json::json!({
            "tabs": [{"session_id": "b", "pinned": true}, {"session_id": "a", "pinned": false}],
            "focused": "a"
        });
        set(&db, serde_json::from_value(expected.clone()).unwrap()).unwrap();
        assert_eq!(serde_json::to_value(get(&db).unwrap()).unwrap(), expected);
    }

    // S-SH-7: migrate an existing tab rather than inserting a new tab into the new schema.
    #[test]
    fn migration_adds_pinned_defaulting_to_unpinned() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("tabs.db");
        {
            let db = Db::open_at_version(&path, 25);
            db.conn().execute_batch(
                "INSERT INTO projects(id, name, root_path, kind, color, created_at)
                   VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't');
                 INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local', 'local', 'pc');
                 INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at)
                   VALUES ('a', 'p', 'local', 't', 'otter', 'claude', 'chat', 'waiting_input', 't', 't');
                 INSERT INTO open_tabs(session_id, position, focused) VALUES ('a', 0, 1);",
            ).unwrap();
        }
        let db = Db::open(&path).unwrap();
        let conn = db.conn();
        let saved: (i64, i64) = conn
            .query_row(
                "SELECT pinned, focused FROM open_tabs WHERE session_id = 'a'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(saved, (0, 1));
        assert!(conn.execute("UPDATE open_tabs SET pinned = 2", []).is_err());
    }

    // S-SH-4
    #[test]
    fn tabs_set_then_get_keeps_order_and_focus() {
        let db = db_with_sessions(&["a", "b", "c"]);
        assert_eq!(get(&db).unwrap(), TabsState::default());
        let saved = set(&db, state(&["c", "a", "b"], Some("a"))).unwrap();
        assert_eq!(saved, state(&["c", "a", "b"], Some("a")));
        assert_eq!(get(&db).unwrap(), state(&["c", "a", "b"], Some("a")));
        // a second call replaces the first, it does not merge with it
        set(&db, state(&["b"], None)).unwrap();
        assert_eq!(get(&db).unwrap(), state(&["b"], None));
        set(&db, TabsState::default()).unwrap();
        assert_eq!(get(&db).unwrap(), TabsState::default());
    }

    // S-SH-4
    #[test]
    fn tabs_set_drops_duplicates_unknown_sessions_and_a_stray_focus() {
        let db = db_with_sessions(&["a", "b"]);
        let saved = set(&db, state(&["a", "ghost", "b", "a"], Some("ghost"))).unwrap();
        assert_eq!(saved, state(&["a", "b"], None));
        assert_eq!(get(&db).unwrap(), saved);
        // a focus that is one of the tabs stays
        let saved = set(&db, state(&["a", "b"], Some("b"))).unwrap();
        assert_eq!(saved.focused.as_deref(), Some("b"));
        assert_eq!(get(&db).unwrap().focused.as_deref(), Some("b"));
    }

    // S-SH-4
    #[test]
    fn tabs_set_caps_the_list() {
        let ids: Vec<String> = (0..MAX_TABS + 5).map(|i| format!("s{i}")).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let db = db_with_sessions(&refs);
        let saved = set(&db, state(&refs, refs.last().copied())).unwrap();
        assert_eq!(saved.tabs.len(), MAX_TABS);
        assert_eq!(saved.tabs[0].session_id, "s0");
        // the focused session was among those cut, so nothing has the focus
        assert_eq!(saved.focused, None);
        assert_eq!(get(&db).unwrap(), saved);
    }

    // S-SH-4: a tab never outlives its session
    #[test]
    fn deleting_a_session_removes_its_tab() {
        let db = db_with_sessions(&["a", "b"]);
        set(&db, state(&["a", "b"], Some("a"))).unwrap();
        db.conn()
            .execute("DELETE FROM sessions WHERE id = 'a'", [])
            .unwrap();
        assert_eq!(get(&db).unwrap(), state(&["b"], None));
        // `get` joins the sessions, so the answer above holds without a cascade: the row itself must be gone
        let rows: i64 = db
            .conn()
            .query_row("SELECT count(*) FROM open_tabs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1, "the cascade removes the deleted session's own row");
    }

    // S-SH-4
    #[test]
    fn tabs_get_returns_only_existing_sessions() {
        let db = db_with_sessions(&["a"]);
        set(&db, state(&["a"], None)).unwrap();
        // an orphan row (the foreign key is switched off for this one statement) never reaches the window
        db.conn()
            .execute_batch(
                "PRAGMA foreign_keys = OFF;
                 INSERT INTO open_tabs(session_id, position, focused) VALUES ('orphan', 1, 0);
                 PRAGMA foreign_keys = ON;",
            )
            .unwrap();
        assert_eq!(get(&db).unwrap(), state(&["a"], None));
    }

    // S-SH-4: the migration
    #[test]
    fn migration_adds_open_tabs_with_one_focus_at_most() {
        let db = db_with_sessions(&["a", "b"]);
        let columns: Vec<String> = db
            .conn()
            .prepare("SELECT name FROM pragma_table_info('open_tabs') ORDER BY cid")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(columns, ["session_id", "position", "focused", "pinned"]);
        set(&db, state(&["a", "b"], Some("a"))).unwrap();
        // the unique partial index refuses a second focused tab
        let second = db.conn().execute(
            "UPDATE open_tabs SET focused = 1 WHERE session_id = 'b'",
            [],
        );
        assert!(second.is_err(), "two tabs were focused at once");
    }
}
