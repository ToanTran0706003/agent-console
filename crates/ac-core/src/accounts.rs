use crate::error::ErrorCode;
use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard},
};

use rusqlite::{params, OptionalExtension};

use crate::{
    db::Db,
    ids::new_id,
    model::{Account, Provider},
    CoreError, Result,
};

pub struct AccountService {
    db: Arc<Db>,
    launches: RwLock<()>,
    leaving: Mutex<HashSet<String>>,
}

/// Clears the marker on success and on every error path, without admitting a second removal.
pub(crate) struct AccountRemoval<'a> {
    service: &'a AccountService,
    id: String,
}

impl Drop for AccountRemoval<'_> {
    fn drop(&mut self) {
        self.service
            .leaving
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
    }
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

fn row_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<Account> {
    let provider: String = row.get(1)?;
    Ok(Account {
        id: row.get(0)?,
        provider: match provider.as_str() {
            "claude" => Provider::Claude,
            "codex" => Provider::Codex,
            _ => return Err(rusqlite::Error::InvalidQuery),
        },
        label: row.get(2)?,
        config_dir: row.get(3)?,
        is_default: row.get(4)?,
        organization: row.get(5)?,
        last_authenticated_at: row.get(6)?,
        source: row.get(7)?,
        external_id: row.get(8)?,
    })
}

const SELECT: &str = "SELECT id, provider, label, config_dir, is_default, organization, last_authenticated_at, source, external_id FROM accounts";

impl AccountService {
    pub fn new(db: Arc<Db>) -> Self {
        Self {
            db,
            launches: RwLock::new(()),
            leaving: Mutex::new(HashSet::new()),
        }
    }

    /// Keep selection, binding and spawning together so removal sees every earlier launch.
    pub(crate) fn launch_guard(&self) -> RwLockReadGuard<'_, ()> {
        self.launches.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn begin_removal(&self, id: &str) -> Result<AccountRemoval<'_>> {
        let _launches = self
            .launches
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if !self
            .leaving
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned())
        {
            return Err(CoreError::coded(
                ErrorCode::AccountRemoving,
                "This account is being removed.",
            ));
        }
        Ok(AccountRemoval {
            service: self,
            id: id.to_owned(),
        })
    }

    pub fn list(&self) -> Result<Vec<Account>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY id"))?;
        let accounts = stmt
            .query_map([], row_account)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(accounts)
    }

    pub fn get(&self, id: &str) -> Result<Account> {
        self.db
            .conn()
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))
    }

    pub fn add(
        &self,
        provider: Provider,
        label: &str,
        config_dir: Option<&str>,
    ) -> Result<Account> {
        let label = label.trim();
        if label.is_empty() {
            return Err(CoreError::coded(
                ErrorCode::AccountLabelEmpty,
                "account label is empty",
            ));
        }
        if config_dir.is_some_and(|dir| {
            Path::new(dir)
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        }) {
            return Err(CoreError::coded(
                ErrorCode::AccountConfigParentTraversal,
                "account config folder contains ..",
            ));
        }
        if config_dir.is_some_and(|dir| !Path::new(dir).is_dir()) {
            return Err(CoreError::coded(
                ErrorCode::AccountConfigMissing,
                "account config folder does not exist",
            ));
        }
        let conn = self.db.conn();
        let provider_key = provider_name(provider);
        let duplicate: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1 AND label = ?2)",
            params![provider_key, label],
            |r| r.get(0),
        )?;
        if duplicate && provider == Provider::Claude {
            return Err(CoreError::coded(
                ErrorCode::AccountExists,
                "account label already exists",
            ));
        }
        let is_default = provider == Provider::Codex;
        let account = Account {
            id: new_id(),
            provider,
            label: label.into(),
            config_dir: config_dir.map(str::to_owned),
            is_default,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        };
        if is_default {
            conn.execute(
                "UPDATE accounts SET is_default = 0 WHERE provider = ?1",
                [provider_key],
            )?;
        }
        conn.execute("INSERT INTO accounts(id, provider, label, config_dir, is_default) VALUES (?1, ?2, ?3, ?4, ?5)", params![account.id, provider_key, account.label, account.config_dir, is_default])?;
        Ok(account)
    }

    /// Identity belongs to the CLI login, never a user-entered display name.
    pub fn authenticated(&self, id: &str, email: &str, organization: Option<&str>) -> Result<()> {
        self.get(id)?;
        self.db.conn().execute(
            "UPDATE accounts SET label = ?2, organization = ?3, last_authenticated_at = ?4 WHERE id = ?1",
            params![id, email, organization, crate::ids::now_rfc3339()],
        )?;
        Ok(())
    }

    /// Commit the CLI identity and Codex selection together, only after a successful sign-in.
    pub fn add_authenticated(
        &self,
        provider: Provider,
        email: &str,
        dir: &Path,
        organization: Option<&str>,
    ) -> Result<Account> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let provider_key = provider_name(provider);
        if provider == Provider::Claude {
            let duplicate: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1 AND lower(label) = lower(?2) AND organization IS ?3)", params![provider_key, email, organization], |r| r.get(0))?;
            if duplicate {
                return Err(CoreError::coded(
                    ErrorCode::ClaudeAccountExists,
                    "This Claude account is already added.",
                ));
            }
        }
        let account = Account {
            id: new_id(),
            provider,
            label: email.into(),
            config_dir: Some(dir.to_string_lossy().into()),
            is_default: provider == Provider::Codex,
            organization: organization.map(str::to_owned),
            last_authenticated_at: Some(crate::ids::now_rfc3339()),
            source: None,
            external_id: None,
        };
        if account.is_default {
            tx.execute(
                "UPDATE accounts SET is_default = 0 WHERE provider = ?1",
                [provider_key],
            )?;
        }
        tx.execute("INSERT INTO accounts(id,provider,label,config_dir,is_default,organization,last_authenticated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![account.id, provider_key, account.label, account.config_dir, account.is_default, account.organization, account.last_authenticated_at])?;
        tx.commit()?;
        Ok(account)
    }

    pub fn select(&self, provider: Provider, id: Option<&str>) -> Result<Vec<Account>> {
        if let Some(id) = id {
            if self.get(id)?.provider != provider {
                return Err(CoreError::coded(
                    ErrorCode::AccountProviderMismatch,
                    "the account belongs to another provider",
                ));
            }
            self.set_default(id)
        } else {
            self.db.conn().execute(
                "UPDATE accounts SET is_default = 0 WHERE provider = ?1",
                [provider_name(provider)],
            )?;
            self.list()
        }
    }

    /// An account on a folder of its own under `root`, made here: the second login of a provider, which must not
    /// share the first one's files. The folder is removed again when the account cannot be added.
    pub fn add_isolated(&self, provider: Provider, label: &str, root: &Path) -> Result<Account> {
        let id = new_id();
        let dir = root.join(format!(
            "{}-{}",
            provider_name(provider),
            &id[id.len() - 12..]
        ));
        std::fs::create_dir_all(&dir)?;
        let added = self.add(provider, label, Some(&dir.to_string_lossy()));
        if added.is_err() {
            let _ = std::fs::remove_dir(&dir);
        }
        added
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.remove_inner(id, true)
    }

    pub(crate) fn remove_imported(&self, id: &str) -> Result<()> {
        self.remove_inner(id, false)
    }

    fn remove_inner(&self, id: &str, remember: bool) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let account = tx
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))?;
        if remember && account.source.as_deref() == Some("orca") {
            if let Some(external_id) = account.external_id {
                tx.execute("INSERT OR IGNORE INTO orca_account_exclusions(provider, external_id) VALUES (?1, ?2)", params![provider_name(account.provider), external_id])?;
            }
        }
        // Only conversations launched under this account lose their resume reference.
        tx.execute(
            "UPDATE sessions SET agent_ref = NULL WHERE account_id = ?1",
            [id],
        )?;
        tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM usage_snapshots WHERE account_id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_default(&self, id: &str) -> Result<Vec<Account>> {
        {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let account = tx
                .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
                .optional()?
                .ok_or_else(|| CoreError::NotFound(id.into()))?;
            let provider = provider_name(account.provider);
            // Running processes retain their environment. Selection only affects future launches.
            tx.execute(
                "UPDATE accounts SET is_default = (id = ?1) WHERE provider = ?2",
                params![id, provider],
            )?;
            tx.commit()?;
        }
        self.list()
    }

    pub fn default_for(&self, provider: Provider) -> Result<Option<Account>> {
        let account: Option<Account> = self
            .db
            .conn()
            .query_row(
                &format!("{SELECT} WHERE provider = ?1 AND is_default = 1"),
                [provider_name(provider)],
                row_account,
            )
            .optional()?;
        if account.as_ref().is_some_and(|account| {
            self.leaving
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&account.id)
        }) {
            return Err(CoreError::coded(
                ErrorCode::AccountRemoving,
                "This account is being removed.",
            ));
        }
        Ok(account)
    }
}

/// Deletes the login folder `add_isolated` made for an account, so no token files stay behind when it is removed. A
/// folder anywhere else was the person's own and stays. `root` is the folder the isolated ones are made under.
pub fn forget_folder(account: &Account, root: &Path) {
    if account.source.as_deref() == Some("orca") {
        return;
    }
    if let Some(dir) = account.config_dir.as_deref().map(Path::new) {
        // `components()` normalizes interior `.` segments: inspect the original spelling too.
        if dir
            .as_os_str()
            .as_encoded_bytes()
            .split(|b| *b == b'/' || (cfg!(windows) && *b == b'\\'))
            .any(|part| part == b"." || part == b"..")
            || dir.parent() != Some(root)
        {
            return;
        }
        if let (Ok(dir_path), Ok(root_path)) = (dir.canonicalize(), root.canonicalize()) {
            if dir_path != root_path && dir_path.starts_with(&root_path) {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

/// The variable that points a provider's CLI at a login folder, when there is one (`None`: the CLI's own default).
pub fn config_env(provider: Provider, config_dir: Option<&str>) -> Vec<(String, String)> {
    config_dir
        .map(|dir| {
            let name = match provider {
                Provider::Claude => "CLAUDE_CONFIG_DIR",
                Provider::Codex => "CODEX_HOME",
            };
            vec![(name.into(), dir.into())]
        })
        .unwrap_or_default()
}

pub fn account_env(acc: &Account) -> Vec<(String, String)> {
    config_env(acc.provider, acc.config_dir.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Db,
        model::{Account, Provider},
    };
    use std::sync::Arc;

    fn svc() -> AccountService {
        AccountService::new(Arc::new(Db::open_in_memory().unwrap()))
    }

    #[test]
    fn add_validates_label_and_folder() {
        let s = svc();
        assert!(s.add(Provider::Claude, "  ", None).is_err());
        assert!(s
            .add(Provider::Claude, "p1", Some("C:/definitely/missing"))
            .is_err());
        let dir = tempfile::tempdir().unwrap();
        let a = s
            .add(Provider::Claude, "p1", Some(dir.path().to_str().unwrap()))
            .unwrap();
        assert!(!a.is_default);
        assert!(s.add(Provider::Claude, "p1", None).is_err());
        assert!(s.add(Provider::Codex, "p1", None).is_ok());
    }

    #[test]
    fn set_default_keeps_one_per_provider() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        let b = s.add(Provider::Claude, "b", None).unwrap();
        let list = s.set_default(&b.id).unwrap();
        assert_eq!(
            list.iter()
                .filter(|x| x.provider == Provider::Claude && x.is_default)
                .count(),
            1
        );
        assert_eq!(s.default_for(Provider::Claude).unwrap().unwrap().id, b.id);
        s.remove(&b.id).unwrap();
        assert!(s.default_for(Provider::Claude).unwrap().is_none());
        assert!(!s.get(&a.id).unwrap().is_default);
    }

    /// A session row with just what the account rules look at. `agent_ref` is what a resume would use.
    fn seed_session(
        s: &AccountService,
        id: &str,
        agent: &str,
        account: Option<&str>,
        agent_ref: Option<&str>,
    ) {
        let conn = s.db.conn();
        conn.execute("INSERT OR IGNORE INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'p', 'C:/p', 'folder', 'red', 't')", []).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local', 'local', 'pc')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions(id, project_id, host_id, account_id, title, creature, agent, mode, state, agent_ref, created_at, updated_at) \
             VALUES (?1, 'p', 'local', ?2, 't', 'triton', ?3, 'chat', 'waiting_input', ?4, 't', 't')",
            params![id, account, agent, agent_ref],
        )
        .unwrap();
    }

    fn session_row(s: &AccountService, id: &str) -> (Option<String>, Option<String>) {
        s.db.conn()
            .query_row(
                "SELECT account_id, agent_ref FROM sessions WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    // S-AC-4
    #[test]
    fn authentication_updates_email_organization_and_time() {
        let s = svc();
        let a = s.add(Provider::Claude, "work", None).unwrap();
        s.authenticated(&a.id, "work@example.com", Some("Org"))
            .unwrap();
        let updated = s.get(&a.id).unwrap();
        assert_eq!(updated.label, "work@example.com");
        assert_eq!(updated.organization.as_deref(), Some("Org"));
        assert!(updated.last_authenticated_at.is_some());
        assert!(matches!(
            s.authenticated("missing", "x@example.com", None),
            Err(CoreError::NotFound(_))
        ));
    }

    // S-AC-3
    #[test]
    fn an_isolated_account_gets_its_own_new_folder_under_the_root() {
        let s = svc();
        let root = tempfile::tempdir().unwrap();
        let a = s
            .add_isolated(Provider::Codex, "second", &root.path().join("accounts"))
            .unwrap();
        let dir = std::path::PathBuf::from(a.config_dir.clone().unwrap());
        assert!(dir.is_dir());
        assert!(dir.starts_with(root.path().join("accounts")));
        let b = s
            .add_isolated(Provider::Codex, "third", &root.path().join("accounts"))
            .unwrap();
        assert_ne!(a.config_dir, b.config_dir);
        // a label that is taken leaves no folder behind
        let before = std::fs::read_dir(root.path().join("accounts"))
            .unwrap()
            .count();
        assert!(s
            .add_isolated(Provider::Codex, "", &root.path().join("accounts"))
            .is_err());
        assert_eq!(
            std::fs::read_dir(root.path().join("accounts"))
                .unwrap()
                .count(),
            before
        );
    }

    // S-AC-2 S-AC-9: selection does not mutate running sessions or their resume references.
    #[test]
    fn selection_does_not_rewrite_running_session_accounts_or_resume_references() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        let b = s.add(Provider::Claude, "b", None).unwrap();
        let other = s.add(Provider::Codex, "c", None).unwrap();
        seed_session(&s, "follows", "claude", None, Some("ref-1"));
        seed_session(&s, "pinned", "claude", Some(&b.id), Some("ref-2"));
        seed_session(&s, "codex", "codex", None, Some("ref-3"));
        s.set_default(&b.id).unwrap();
        assert_eq!(session_row(&s, "follows"), (None, Some("ref-1".into())));
        assert_eq!(
            session_row(&s, "pinned"),
            (Some(b.id.clone()), Some("ref-2".into()))
        );
        assert_eq!(session_row(&s, "codex"), (None, Some("ref-3".into())));
        // setting the default that already is leaves everything alone
        seed_session(&s, "later", "claude", None, None);
        s.set_default(&b.id).unwrap();
        assert_eq!(session_row(&s, "later").0, None);
        let _ = (other, a);
    }

    // S-AC-9: the conversation of a removed account cannot be resumed under another one.
    #[test]
    fn removing_an_account_ends_the_conversations_that_lived_in_it() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        let b = s.add(Provider::Claude, "b", None).unwrap();
        s.set_default(&a.id).unwrap();
        seed_session(&s, "on-b", "claude", Some(&b.id), Some("ref-b"));
        seed_session(&s, "on-a", "claude", Some(&a.id), Some("ref-a"));
        seed_session(&s, "follows-a", "claude", None, Some("ref-f"));
        s.remove(&a.id).unwrap(); // `a` was the default
        assert_eq!(session_row(&s, "on-a"), (None, None));
        assert_eq!(session_row(&s, "follows-a"), (None, Some("ref-f".into())));
        assert_eq!(
            session_row(&s, "on-b"),
            (Some(b.id.clone()), Some("ref-b".into()))
        );
    }

    // S-AC-3
    #[test]
    fn removing_an_isolated_account_deletes_its_folder_and_never_one_the_person_chose() {
        let s = svc();
        let root = tempfile::tempdir().unwrap();
        let accounts_root = root.path().join("accounts");
        let mine = s
            .add_isolated(Provider::Claude, "mine", &accounts_root)
            .unwrap();
        let theirs_dir = root.path().join("theirs");
        std::fs::create_dir_all(&theirs_dir).unwrap();
        let theirs = s
            .add(
                Provider::Claude,
                "theirs",
                Some(&theirs_dir.to_string_lossy()),
            )
            .unwrap();
        forget_folder(&theirs, &accounts_root);
        assert!(theirs_dir.is_dir());
        forget_folder(&mine, &accounts_root);
        assert!(!Path::new(mine.config_dir.as_deref().unwrap()).exists());
        // a folder that is only named like one of ours is not ours: it must sit directly under the root
        let nested = Account {
            config_dir: Some(accounts_root.join("a").join("b").to_string_lossy().into()),
            ..theirs.clone()
        };
        std::fs::create_dir_all(nested.config_dir.as_deref().unwrap()).unwrap();
        forget_folder(&nested, &accounts_root);
        assert!(Path::new(nested.config_dir.as_deref().unwrap()).is_dir());
    }

    #[test]
    fn account_env_maps_provider_to_variable() {
        let mut a = Account {
            id: "1".into(),
            provider: Provider::Claude,
            label: "x".into(),
            config_dir: Some("D:\\cfg".into()),
            is_default: true,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        };
        assert_eq!(
            account_env(&a),
            vec![("CLAUDE_CONFIG_DIR".into(), "D:\\cfg".into())]
        );
        a.provider = Provider::Codex;
        assert_eq!(
            account_env(&a),
            vec![("CODEX_HOME".into(), "D:\\cfg".into())]
        );
        a.config_dir = None;
        assert!(account_env(&a).is_empty());
    }
}
