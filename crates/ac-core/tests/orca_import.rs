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
#[cfg(windows)]
#[test]
fn reauthentication_runs_the_cli_in_the_linked_orca_folder() {
    let f = Fixture::new();
    f.legacy("local-default", &f.settings());
    let result = f.core.sync_orca_accounts().unwrap();
    let account = result
        .accounts
        .iter()
        .find(|a| a.provider == Provider::Claude)
        .unwrap();
    let program = f.temp.path().join("login.cmd");
    fs::write(&program, "@echo off\r\nif \"%1 %2\"==\"auth status\" (echo {\"loggedIn\":true,\"email\":\"reauth@example.com\"}& exit /b 0)\r\nif not \"%3\"==\"--claudeai\" exit /b 2\r\necho ok>\"%CLAUDE_CONFIG_DIR%\\signed-in\"\r\nexit /b 0\r\n").unwrap();
    f.core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let result = f
        .core
        .login
        .account_login(
            &f.core.accounts,
            Provider::Claude,
            Some(&account.id),
            "linked-reauth",
            |_| {},
        )
        .unwrap();
    let updated = result.iter().find(|a| a.id == account.id).unwrap();
    assert_eq!(updated.config_dir, account.config_dir);
    assert_eq!(updated.label, "reauth@example.com");
    assert_eq!(updated.source.as_deref(), Some("orca"));
    assert!(f.root.join("claude/signed-in").exists());
    assert_eq!(result.len(), 2);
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
