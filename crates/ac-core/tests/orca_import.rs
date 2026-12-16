use std::{fs, path::Path};

use ac_core::testing::TestDir;
use ac_core::{
    events::RecordingSink,
    model::{Provider, SettingsPatch},
    Core,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

struct Fixture {
    root: std::path::PathBuf,
    core: Core,
    temp: TestDir,
}
impl Fixture {
    fn new() -> Self {
        let temp = ac_core::testing::temp_dir();
        let root = temp.path().join("orca");
        fs::create_dir_all(root.join("profiles/local-default")).unwrap();
        let core = Core::open_with_orca_root(
            &temp.path().join("app"),
            RecordingSink::new(),
            Some(root.clone()),
        )
        .unwrap();
        Self { temp, root, core }
    }
    fn settings(&self) -> Value {
        for name in ["claude", "codex"] {
            fs::create_dir_all(self.root.join(name)).unwrap();
        }
        json!({
            "claudeManagedAccounts": [
                {"id":"c", "email":"c@example.com", "managedAuthPath":self.root.join("claude"), "managedAuthRuntime":"host", "organizationName":"Team", "lastAuthenticatedAt":"2026-11-17T01:00:00Z"},
                {"id":"wsl", "email":"wsl@example.com", "managedAuthPath":self.root.join("claude"), "managedAuthRuntime":"wsl"},
                {"id":"missing", "email":"missing@example.com", "managedAuthPath":self.root.join("missing")}
            ],
            "codexManagedAccounts": [{"id":"x", "email":"x@example.com", "managedHomePath":self.root.join("codex"), "workspaceLabel":"Work"}],
            "activeClaudeManagedAccountIdsByRuntime":{"host":"c"},
            "activeCodexManagedAccountIdsByRuntime":{"host":"x"}
        })
    }
    fn db(&self, settings: &Value) -> Connection {
        let db =
            Connection::open(self.root.join("profiles/local-default/profile-state.db")).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS profile_state_documents(domain TEXT PRIMARY KEY, payload TEXT, domain_version INTEGER, revision INTEGER, updated_at TEXT, content_hash TEXT);").unwrap();
        db.execute(
            "INSERT OR REPLACE INTO profile_state_documents(domain,payload) VALUES ('settings',?1)",
            params![settings.to_string()],
        )
        .unwrap();
        db
    }
    fn legacy(&self, profile: &str, settings: &Value) {
        let dir = self.root.join("profiles").join(profile);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("orca-data.json"),
            json!({"settings":settings}).to_string(),
        )
        .unwrap();
    }
}

// S-AC-13
#[test]
fn imports_host_accounts_from_live_wal_and_legacy_and_deduplicates_paths() {
    let f = Fixture::new();
    let data = f.settings();
    let db = f.db(&data); // keep WAL open: import sees committed rows without writing the source
    f.legacy("duplicate", &data);
    let before = fs::read(f.root.join("profiles/local-default/profile-state.db")).unwrap();
    let result = f.core.sync_orca_accounts().unwrap();
    assert!(result.detected);
    assert_eq!((result.claude, result.codex), (1, 1));
    assert_eq!(result.accounts.len(), 2);
    assert!(result
        .accounts
        .iter()
        .all(|a| a.source.as_deref() == Some("orca")));
    let claude = f
        .core
        .accounts
        .default_for(Provider::Claude)
        .unwrap()
        .unwrap();
    assert_eq!(claude.external_id.as_deref(), Some("c"));
    assert_eq!(claude.organization.as_deref(), Some("Team"));
    assert_eq!(
        claude.last_authenticated_at.as_deref(),
        Some("2026-11-17T01:00:00Z")
    );
    assert!(f
        .core
        .accounts
        .default_for(Provider::Codex)
        .unwrap()
        .is_some());
    assert_eq!(
        fs::read(f.root.join("profiles/local-default/profile-state.db")).unwrap(),
        before
    );
    drop(db);
    assert!(f.temp.path().is_dir());
}

// S-AC-13
#[test]
fn legacy_fallback_updates_and_removes_links_without_changing_later_selection() {
    let f = Fixture::new();
    let mut data = f.settings();
    f.db(&json!({"unrelated":true}));
    f.legacy("local-default", &data);
    f.core.sync_orca_accounts().unwrap();
    f.core.accounts.select(Provider::Claude, None).unwrap();
    data["claudeManagedAccounts"][0]["email"] = json!("updated@example.com");
    f.legacy("local-default", &data);
    let result = f.core.sync_orca_accounts().unwrap();
    assert!(result
        .accounts
        .iter()
        .any(|a| a.label == "updated@example.com"));
    assert!(f
        .core
        .accounts
        .default_for(Provider::Claude)
        .unwrap()
        .is_none());
    data["claudeManagedAccounts"] = json!([]);
    f.legacy("local-default", &data);
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 1);
    assert!(f.root.join("claude").is_dir());
}

// S-AC-13
#[test]
fn removed_import_stays_forgotten_after_reopen_and_never_deletes_orca_folder() {
    let f = Fixture::new();
    f.legacy("local-default", &f.settings());
    let accounts = f.core.sync_orca_accounts().unwrap().accounts;
    let account = accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    fs::write(f.root.join("claude/keep"), "credentials stand-in").unwrap();
    f.core.remove_account(&account.id).unwrap();
    assert!(Path::new(account.config_dir.as_deref().unwrap()).is_dir());
    assert_eq!(
        fs::read_to_string(f.root.join("claude/keep")).unwrap(),
        "credentials stand-in"
    );
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 1);
    let reopened = Core::open_with_orca_root(
        &f.temp.path().join("app"),
        RecordingSink::new(),
        Some(f.root.clone()),
    )
    .unwrap();
    assert_eq!(reopened.sync_orca_accounts().unwrap().accounts.len(), 1);
}

// S-AC-13
#[test]
fn disabling_import_detaches_only_links_and_reenabling_does_not_reset_selection() {
    let f = Fixture::new();
    assert!(f.core.settings.get().unwrap().orca_import_enabled);
    f.legacy("local-default", &f.settings());
    f.core.sync_orca_accounts().unwrap();
    f.core
        .accounts
        .add(
            Provider::Claude,
            "manual",
            Some(f.temp.path().to_str().unwrap()),
        )
        .unwrap();
    f.core
        .settings
        .set(SettingsPatch {
            orca_import_enabled: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 1);
    assert!(f.root.join("claude").is_dir());
    f.core
        .settings
        .set(SettingsPatch {
            orca_import_enabled: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 3);
    assert!(f
        .core
        .accounts
        .default_for(Provider::Claude)
        .unwrap()
        .is_none());
}

// S-AC-13
#[test]
fn unreadable_or_locked_source_does_not_fail_or_detach_existing_accounts() {
    let f = Fixture::new();
    let db = f.db(&f.settings());
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 2);
    // A locked DB is skipped; its obsolete legacy file must not overwrite current metadata.
    let mut stale = f.settings();
    stale["claudeManagedAccounts"][0]["email"] = json!("stale@example.com");
    f.legacy("local-default", &stale);
    db.execute_batch(
        "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE;",
    )
    .unwrap();
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 2);
    assert!(f
        .core
        .accounts
        .list()
        .unwrap()
        .iter()
        .any(|a| a.label == "c@example.com"));
    db.execute_batch("ROLLBACK;").unwrap();
    drop(db);
    fs::write(
        f.root.join("profiles/local-default/profile-state.db"),
        "invalid SQLite",
    )
    .unwrap();
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 2);
}

// S-AC-13
#[test]
fn existing_account_path_is_reused_and_its_selection_is_preserved() {
    let f = Fixture::new();
    let data = f.settings();
    let existing = f
        .core
        .accounts
        .add(
            Provider::Codex,
            "manual",
            Some(f.root.join("codex").to_str().unwrap()),
        )
        .unwrap();
    f.legacy("local-default", &data);
    let result = f.core.sync_orca_accounts().unwrap();
    assert_eq!(result.accounts.len(), 2);
    assert!(result.accounts.iter().any(|a| a.id == existing.id));
    let reused = result
        .accounts
        .iter()
        .find(|a| a.id == existing.id)
        .unwrap();
    assert_eq!(reused.source.as_deref(), Some("orca"));
    assert_eq!(reused.label, "x@example.com");
    assert_eq!(
        f.core
            .accounts
            .default_for(Provider::Codex)
            .unwrap()
            .unwrap()
            .id,
        existing.id
    );
}

// S-AC-13
#[test]
fn malformed_settings_document_preserves_links() {
    let f = Fixture::new();
    let db = f.db(&f.settings());
    f.core.sync_orca_accounts().unwrap();
    db.execute(
        "UPDATE profile_state_documents SET payload='{' WHERE domain='settings'",
        [],
    )
    .unwrap();
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 2);
}

// S-AC-13
#[test]
fn startup_import_preserves_the_original_cli_path_and_does_not_create_missing_sources() {
    let f = Fixture::new();
    f.legacy("local-default", &f.settings());
    let reopened = Core::open_with_orca_root(
        &f.temp.path().join("startup"),
        RecordingSink::new(),
        Some(f.root.clone()),
    )
    .unwrap();
    let accounts = reopened.accounts.list().unwrap();
    assert_eq!(accounts.len(), 2);
    let claude = accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    assert_eq!(claude.config_dir.as_deref(), f.root.join("claude").to_str());
    assert!(!f
        .root
        .join("profiles/local-default/profile-state.db")
        .exists());
    assert!(!f
        .root
        .join("profiles/local-default/profile-state.db-wal")
        .exists());
    assert!(!f
        .root
        .join("profiles/local-default/profile-state.db-shm")
        .exists());
}

// S-AC-13
#[test]
fn disappeared_import_clears_the_sessions_account_and_resume_reference() {
    let f = Fixture::new();
    let mut data = f.settings();
    f.legacy("local-default", &data);
    let result = f.core.sync_orca_accounts().unwrap();
    let account = result
        .accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    f.core.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/temp','folder','red','t');").unwrap();
    f.core.db.conn().execute("INSERT INTO sessions(id,project_id,host_id,account_id,title,creature,agent,mode,state,agent_ref,created_at,updated_at) VALUES ('s','p','local',?1,'s','triton','claude','chat','sleeping','resume','t','t')", [&account.id]).unwrap();
    data["claudeManagedAccounts"] = json!([]);
    f.legacy("local-default", &data);
    f.core.sync_orca_accounts().unwrap();
    let refs: (Option<String>, Option<String>) = f
        .core
        .db
        .conn()
        .query_row(
            "SELECT account_id,agent_ref FROM sessions WHERE id='s'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(refs, (None, None));
    assert!(f.root.join("claude").is_dir());
}

// S-AC-13
#[test]
fn linked_folder_is_never_forgotten_even_if_it_is_under_the_app_root() {
    let f = Fixture::new();
    let root = f.temp.path().join("app/accounts");
    let folder = root.join("linked");
    fs::create_dir_all(&folder).unwrap();
    let mut data = f.settings();
    data["claudeManagedAccounts"][0]["managedAuthPath"] = json!(folder);
    f.legacy("local-default", &data);
    let result = f.core.sync_orca_accounts().unwrap();
    let account = result
        .accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    ac_core::accounts::forget_folder(account, &root);
    assert!(folder.is_dir());
    f.core.remove_account(&account.id).unwrap();
    assert!(folder.is_dir());
}

// S-AC-13
#[test]
fn first_import_does_not_override_a_manually_selected_account() {
    let f = Fixture::new();
    let manual = f
        .core
        .accounts
        .add(
            Provider::Claude,
            "manual",
            Some(f.temp.path().to_str().unwrap()),
        )
        .unwrap();
    f.core
        .accounts
        .select(Provider::Claude, Some(&manual.id))
        .unwrap();
    f.legacy("local-default", &f.settings());
    f.core.sync_orca_accounts().unwrap();
    assert_eq!(
        f.core
            .accounts
            .default_for(Provider::Claude)
            .unwrap()
            .unwrap()
            .id,
        manual.id
    );
}

// S-AC-13
#[test]
fn reauthentication_never_recreates_a_disappeared_orca_folder() {
    let f = Fixture::new();
    f.legacy("local-default", &f.settings());
    let result = f.core.sync_orca_accounts().unwrap();
    let account = result
        .accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    // A deliberately nonexistent executable keeps the red test from ever running a real CLI.
    f.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(
                f.temp
                    .path()
                    .join("missing-cli.exe")
                    .to_string_lossy()
                    .into(),
            )),
            ..Default::default()
        })
        .unwrap();
    fs::remove_dir(f.root.join("claude")).unwrap();
    assert!(f
        .core
        .login
        .account_login(
            &f.core.accounts,
            Provider::Claude,
            Some(&account.id),
            "missing-folder",
            |_| {}
        )
        .is_err());
    assert!(!f.root.join("claude").exists());
}

// S-AC-13 S-AC-14: a profile on System default's folder, inside it or holding it would be System default under another
// name. It is skipped, not counted, and not an error: an earlier link to it goes, as for a profile that disappeared.
#[test]
fn import_skips_a_profile_on_a_primary_folder() {
    let f = Fixture::new();
    let home = f.temp.path().join("home");
    let claude_primary = home.join(".claude");
    let codex_primary = f.temp.path().join("codex-home");
    for dir in [&claude_primary.join("sub"), &codex_primary] {
        fs::create_dir_all(dir).unwrap();
    }
    let mut data = f.settings();
    for (id, path) in [
        ("is", &claude_primary),
        ("inside", &claude_primary.join("sub")),
        ("holds", &home),
    ] {
        data["claudeManagedAccounts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": id, "email": format!("{id}@example.com"), "managedAuthPath": path, "managedAuthRuntime": "host"}));
    }
    data["codexManagedAccounts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "codex-is", "email": "codex-is@example.com", "managedHomePath": codex_primary}));
    f.legacy("local-default", &data);
    // before the folders are known as System default's, every profile is linked
    assert_eq!(f.core.sync_orca_accounts().unwrap().accounts.len(), 6);
    f.core
        .accounts
        .set_primary_for_test(Provider::Claude, claude_primary.clone());
    f.core
        .accounts
        .set_primary_for_test(Provider::Codex, codex_primary.clone());
    let result = f.core.sync_orca_accounts().unwrap();
    assert_eq!((result.claude, result.codex), (1, 1));
    let mut ids: Vec<_> = result
        .accounts
        .iter()
        .map(|a| a.external_id.clone().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["c", "x"]);
    for dir in [&claude_primary.join("sub"), &codex_primary] {
        assert!(dir.is_dir());
    }
}

#[test]
fn account_scan_uses_only_the_chosen_profile_in_place() {
    use ac_core::model::ScanSource;
    let f = Fixture::new();
    f.legacy("local-default", &f.settings());
    let login = f.root.join("codex/auth.json");
    fs::write(&login, "fixture").unwrap();
    let scan = || {
        f.core
            .accounts_scan(|_| {})
            .unwrap()
            .into_iter()
            .filter(|row| row.source == ScanSource::Orca)
            .collect::<Vec<_>>()
    };
    let rows = scan();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| !r.added));
    assert!(f.core.accounts.list().unwrap().is_empty());
    assert!(f.core.account_use_scanned(Provider::Codex, "c").is_err());
    let accounts = f.core.account_use_scanned(Provider::Codex, "x").unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts[0].config_dir.as_deref(),
        login.parent().unwrap().to_str()
    );
    assert!(accounts[0].is_default);
    assert_eq!(fs::read_to_string(login).unwrap(), "fixture");
    assert_eq!(scan().iter().filter(|r| r.added).count(), 1);
    f.core.accounts.remove(&accounts[0].id).unwrap();
    assert!(f.core.account_use_scanned(Provider::Codex, "x").is_err());
    f.core
        .settings
        .set(SettingsPatch {
            orca_import_enabled: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(scan().is_empty());
}
