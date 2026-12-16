use ac_core::{events::RecordingSink, model::*, Core};

// S-SE-14: deletion, failed creates and restart cannot shrink the lifetime counter.
#[test]
fn se_lifetime_counter_survives_deletion_and_reopen() {
    let dir = ac_core::testing::temp_dir();
    let folder = ac_core::testing::temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let value = serde_json::to_value(core.usage_stats(None).unwrap()).unwrap();
    assert_eq!(value["sessions_created"], 0);
    let since = value["tracking_since"].as_str().unwrap().to_string();
    assert!(chrono::DateTime::parse_from_rfc3339(&since).is_ok());
    let project = core
        .projects
        .add(AddProjectInput {
            path: folder.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    for _ in 0..2 {
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                ..Default::default()
            })
            .unwrap();
        core.sessions.delete(&session.id, false).unwrap();
    }
    assert!(core
        .sessions
        .create(CreateSessionInput {
            project_id: "missing".into(),
            ..Default::default()
        })
        .is_err());
    let value = serde_json::to_value(core.usage_stats(None).unwrap()).unwrap();
    assert_eq!(value["sessions_created"], 2);
    assert_eq!(value["tracking_since"], since);
    core.shutdown();
    drop(core);
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let value = serde_json::to_value(core.usage_stats(None).unwrap()).unwrap();
    assert_eq!(value["sessions_created"], 2);
    assert_eq!(value["tracking_since"], since);
    core.shutdown();
}

#[test]
fn settings_roundtrip_and_event() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(core.settings.get().unwrap(), Settings::default());
    let s = core
        .settings
        .set(SettingsPatch {
            language: Some(Language::En),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(s.language, Language::En);
    let reopened = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(reopened.settings.get().unwrap().language, Language::En);
    assert_eq!(
        sink.events()
            .iter()
            .filter(|e| e.name() == "settings-changed")
            .count(),
        1
    );
}

#[test]
fn settings_ignore_unknown_keys() {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.db.conn().execute("INSERT INTO settings(key, value_json) VALUES ('from_the_future', '42'), ('theme', '\"purple\"')", []).unwrap();
    let s = core.settings.get().unwrap();
    assert_eq!(s.theme, Theme::System);
}

#[test]
fn core_open_reports_unwritable_dir() {
    let dir = ac_core::testing::temp_dir();
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, "x").unwrap();
    let err = Core::open(&file, RecordingSink::new())
        .err()
        .expect("must fail");
    assert!(!err.to_string().is_empty());
}

#[test]
fn schema_has_all_tables() {
    let db = ac_core::db::Db::open_in_memory().unwrap();
    let n: i64 = db.conn().query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN \
         ('projects','repos','hosts','accounts','worktrees','sessions','transcript','queued_messages','settings','usage_snapshots')",
        [], |r| r.get(0)).unwrap();
    assert_eq!(n, 10);
}

#[test]
fn core_open_reports_corrupt_db() {
    let dir = ac_core::testing::temp_dir();
    std::fs::write(
        dir.path().join("agent-console.db"),
        "this is not a sqlite database, just text".repeat(50),
    )
    .unwrap();
    let err = Core::open(dir.path(), RecordingSink::new())
        .err()
        .expect("must fail, not panic");
    assert!(!err.to_string().is_empty());
}

#[test]
fn file_database_uses_wal_with_normal_synchronous_on_every_open() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("db.sqlite");
    for _ in 0..2 {
        let db = ac_core::db::Db::open(&path).unwrap();
        let conn = db.conn();
        let journal: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        let synchronous: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(journal, "wal");
        assert_eq!(synchronous, 1, "WAL should use synchronous=NORMAL");
    }
}

#[test]
fn opens_a_version_six_database_without_reapplying_migrations() {
    let dir = ac_core::testing::temp_dir();
    let path = dir.path().join("v6.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        for migration in [
            include_str!("../src/db/migrations/0001_init.sql"),
            include_str!("../src/db/migrations/0002_ledger.sql"),
            include_str!("../src/db/migrations/0003_permission_mode.sql"),
            include_str!("../src/db/migrations/0004_agent_controls.sql"),
            "ALTER TABLE accounts ADD COLUMN organization TEXT; ALTER TABLE accounts ADD COLUMN last_authenticated_at TEXT;",
            "CREATE TABLE usage_snapshots_virtual (account_id TEXT NOT NULL, provider TEXT NOT NULL CHECK (provider IN ('claude','codex')), window TEXT NOT NULL, used_percent REAL NOT NULL, resets_at TEXT, observed_at TEXT NOT NULL, PRIMARY KEY(account_id, window));
            INSERT OR REPLACE INTO usage_snapshots_virtual SELECT CASE WHEN a.config_dir IS NULL THEN 'system:' || a.provider ELSE a.id END, a.provider, u.window, u.used_percent, u.resets_at, u.observed_at FROM usage_snapshots u JOIN accounts a ON a.id = u.account_id;
            DROP TABLE usage_snapshots; ALTER TABLE usage_snapshots_virtual RENAME TO usage_snapshots;",
        ] {
            conn.execute_batch(migration).unwrap();
        }
        conn.execute_batch("INSERT INTO accounts(id,provider,label,config_dir,organization,last_authenticated_at) VALUES ('a','claude','work','C:/login','Org','time'); INSERT INTO usage_snapshots VALUES ('system:claude','claude','weekly',42,NULL,'time'); PRAGMA user_version = 6;").unwrap();
    }
    for _ in 0..2 {
        let db = ac_core::db::Db::open(&path).unwrap();
        let conn = db.conn();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        // One per registered migration: 0034_optional_local_paths is the 32nd (0016 and 0018 were never used).
        assert_eq!(version, 32);
        // S-SE-13: upgrading old sessions leaves the unknown creation base nullable.
        let base_columns: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('worktrees') WHERE name='base_commit'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(base_columns, 1);
        // S-SE-12: upgrade legacy databases once, with naming provenance absent.
        let columns: i64 = conn.query_row(
            "SELECT count(*) FROM pragma_table_info('sessions') WHERE name IN ('auto_branch','first_prompt_named')",
            [], |r| r.get(0),
        ).unwrap();
        assert_eq!(columns, 2);
        let identity: (String, String) = conn
            .query_row(
                "SELECT organization,last_authenticated_at FROM accounts WHERE id='a'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(identity, ("Org".into(), "time".into()));
        let usage: f64 = conn
            .query_row(
                "SELECT used_percent FROM usage_snapshots WHERE account_id='system:claude'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(usage, 42.0);
    }
}

// S-AC-8: a database written while sessions had an account of their own (the per-session switch put B on the row) opens
// as it is, and the next launch follows the provider's selection, A, never the row.
#[test]
fn an_old_database_with_session_accounts_opens_and_follows_the_choice() {
    let dir = ac_core::testing::temp_dir();
    let work = ac_core::testing::temp_dir();
    let gate = dir.path().join("gate.jsonl");
    std::fs::write(
        &gate,
        r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#,
    )
    .unwrap();
    let env_log = dir.path().join("env.log");
    let (session, a, b) = {
        let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
        let account = |name: &str| {
            let folder = dir.path().join("accounts").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            // signed in: the launch guard finds the login file by name (S-AC-17); nothing reads it
            std::fs::write(folder.join(".credentials.json"), "").unwrap();
            core.accounts
                .add(Provider::Claude, name, Some(&folder.to_string_lossy()))
                .unwrap()
        };
        let (a, b) = (account("claude-a"), account("claude-b"));
        let mut launch = core.settings.get().unwrap().agents_launch;
        launch.claude.env = vec![
            (
                "AC_FAKE_FIXTURE".into(),
                gate.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_ENV_LOG".into(),
                env_log.to_string_lossy().into_owned(),
            ),
        ];
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").to_owned())),
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: work.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Chat,
                ..Default::default()
            })
            .unwrap();
        // what an older Termplex left behind: the session pinned to B by its own account switch
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET account_id = ?2 WHERE id = ?1",
                [&session.id, &b.id],
            )
            .unwrap();
        core.shutdown();
        (session, a, b)
    };
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert_eq!(
        core.sessions
            .get(&session.id)
            .unwrap()
            .account_id
            .as_deref(),
        Some(b.id.as_str()),
        "the old row is read as it is"
    );
    core.accounts.select(Provider::Claude, Some(&a.id)).unwrap();
    let _ = std::fs::remove_file(&env_log);
    core.chat.send(&session.id, "hello", vec![], false).unwrap();
    let start = std::time::Instant::now();
    while std::fs::read_to_string(&env_log).map_or(true, |text| text.is_empty()) {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "no agent started"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(&env_log).unwrap(),
        a.config_dir.clone().unwrap(),
        "the launch follows the selection, not the session row"
    );
    assert_eq!(
        core.sessions
            .get(&session.id)
            .unwrap()
            .account_id
            .as_deref(),
        Some(a.id.as_str()),
        "the row records the account of the last launch"
    );
    core.shutdown();
}
