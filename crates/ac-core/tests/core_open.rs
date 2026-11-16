use ac_core::{events::RecordingSink, model::*, Core};

#[test]
fn settings_roundtrip_and_event() {
    let dir = tempfile::tempdir().unwrap();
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
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.db.conn().execute("INSERT INTO settings(key, value_json) VALUES ('from_the_future', '42'), ('theme', '\"purple\"')", []).unwrap();
    let s = core.settings.get().unwrap();
    assert_eq!(s.theme, Theme::System);
}

#[test]
fn core_open_reports_unwritable_dir() {
    let dir = tempfile::tempdir().unwrap();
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
    let dir = tempfile::tempdir().unwrap();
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
