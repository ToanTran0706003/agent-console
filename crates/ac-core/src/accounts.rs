use std::{path::Path, sync::Arc};

use rusqlite::{params, OptionalExtension};

use crate::{
    db::Db,
    ids::new_id,
    model::{Account, Provider},
    CoreError, Result,
};

pub struct AccountService {
    db: Arc<Db>,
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
    })
}

const SELECT: &str = "SELECT id, provider, label, config_dir, is_default FROM accounts";

impl AccountService {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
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
            return Err(CoreError::Invalid("account label is empty".into()));
        }
        if config_dir.is_some_and(|dir| {
            Path::new(dir)
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        }) {
            return Err(CoreError::Invalid(
                "account config folder contains ..".into(),
            ));
        }
        if config_dir.is_some_and(|dir| !Path::new(dir).is_dir()) {
            return Err(CoreError::Invalid(
                "account config folder does not exist".into(),
            ));
        }
        let conn = self.db.conn();
        let provider_key = provider_name(provider);
        let duplicate: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1 AND label = ?2)",
            params![provider_key, label],
            |r| r.get(0),
        )?;
        if duplicate {
            return Err(CoreError::Conflict("account label already exists".into()));
        }
        let is_default = !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1)",
            [provider_key],
            |r| r.get::<_, bool>(0),
        )?;
        let account = Account {
            id: new_id(),
            provider,
            label: label.into(),
            config_dir: config_dir.map(str::to_owned),
            is_default,
        };
        conn.execute("INSERT INTO accounts(id, provider, label, config_dir, is_default) VALUES (?1, ?2, ?3, ?4, ?5)", params![account.id, provider_key, account.label, account.config_dir, is_default])?;
        Ok(account)
    }

    /// The label is what a person sees in the pickers; it stays unique within its provider, as on `add`.
    pub fn rename(&self, id: &str, label: &str) -> Result<()> {
        let label = label.trim();
        if label.is_empty() {
            return Err(CoreError::Invalid("account label is empty".into()));
        }
        let account = self.get(id)?;
        let conn = self.db.conn();
        let taken: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1 AND label = ?2 AND id <> ?3)",
            params![provider_name(account.provider), label, id],
            |r| r.get(0),
        )?;
        if taken {
            return Err(CoreError::Conflict("account label already exists".into()));
        }
        conn.execute(
            "UPDATE accounts SET label = ?2 WHERE id = ?1",
            params![id, label],
        )?;
        Ok(())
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
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let account = tx
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))?;
        // A conversation lives in the folder of its account: after this, neither the sessions on it nor (when it was the
        // default) the ones that follow the default can resume it.
        tx.execute(
            "UPDATE sessions SET agent_ref = NULL WHERE account_id = ?1",
            [id],
        )?;
        if account.is_default {
            tx.execute(
                "UPDATE sessions SET agent_ref = NULL WHERE account_id IS NULL AND agent = ?1",
                [provider_name(account.provider)],
            )?;
        }
        tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        if account.is_default {
            tx.execute("UPDATE accounts SET is_default = 1 WHERE id = (SELECT id FROM accounts WHERE provider = ?1 ORDER BY id LIMIT 1)", [provider_name(account.provider)])?;
        }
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
            let old: Option<String> = tx
                .query_row(
                    "SELECT id FROM accounts WHERE provider = ?1 AND is_default = 1",
                    [provider],
                    |r| r.get(0),
                )
                .optional()?;
            // A session that follows the default is on the folder of the account that is the default now: moving the
            // default must not move it, or its conversation could not be resumed. It stays on `old`, by name.
            if let Some(old) = old.filter(|old| old != id) {
                tx.execute(
                    "UPDATE sessions SET account_id = ?1 WHERE account_id IS NULL AND agent = ?2",
                    params![old, provider],
                )?;
            }
            tx.execute(
                "UPDATE accounts SET is_default = (id = ?1) WHERE provider = ?2",
                params![id, provider],
            )?;
            tx.commit()?;
        }
        self.list()
    }

    pub fn default_for(&self, provider: Provider) -> Result<Option<Account>> {
        Ok(self
            .db
            .conn()
            .query_row(
                &format!("{SELECT} WHERE provider = ?1 AND is_default = 1"),
                [provider_name(provider)],
                row_account,
            )
            .optional()?)
    }
}

/// Deletes the login folder `add_isolated` made for an account, so no token files stay behind when it is removed. A
/// folder anywhere else was the person's own and stays. `root` is the folder the isolated ones are made under.
pub fn forget_folder(account: &Account, root: &Path) {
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
        assert!(a.is_default);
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
        assert_eq!(s.default_for(Provider::Claude).unwrap().unwrap().id, a.id);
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
    fn rename_keeps_labels_unique_within_a_provider() {
        let s = svc();
        let a = s.add(Provider::Claude, "work", None).unwrap();
        s.add(Provider::Claude, "home", None).unwrap();
        s.add(Provider::Codex, "work", None).unwrap();
        s.rename(&a.id, "  office ").unwrap();
        assert_eq!(s.get(&a.id).unwrap().label, "office");
        s.rename(&a.id, "office").unwrap(); // its own name is not a clash
        assert!(matches!(
            s.rename(&a.id, "home"),
            Err(CoreError::Conflict(_))
        ));
        assert!(matches!(s.rename(&a.id, "   "), Err(CoreError::Invalid(_))));
        assert!(matches!(
            s.rename("missing", "x"),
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
            .add_isolated(Provider::Codex, "second", &root.path().join("accounts"))
            .is_err());
        assert_eq!(
            std::fs::read_dir(root.path().join("accounts"))
                .unwrap()
                .count(),
            before
        );
    }

    // S-AC-9: a conversation lives in its account's folder; the default moving must not strand the sessions that follow it.
    #[test]
    fn a_session_that_follows_the_default_stays_on_its_account_when_the_default_moves() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        let b = s.add(Provider::Claude, "b", None).unwrap();
        let other = s.add(Provider::Codex, "c", None).unwrap();
        seed_session(&s, "follows", "claude", None, Some("ref-1"));
        seed_session(&s, "pinned", "claude", Some(&b.id), Some("ref-2"));
        seed_session(&s, "codex", "codex", None, Some("ref-3"));
        s.set_default(&b.id).unwrap();
        assert_eq!(
            session_row(&s, "follows"),
            (Some(a.id.clone()), Some("ref-1".into()))
        );
        assert_eq!(
            session_row(&s, "pinned"),
            (Some(b.id.clone()), Some("ref-2".into()))
        );
        assert_eq!(session_row(&s, "codex"), (None, Some("ref-3".into())));
        // setting the default that already is leaves everything alone
        seed_session(&s, "later", "claude", None, None);
        s.set_default(&b.id).unwrap();
        assert_eq!(session_row(&s, "later").0, None);
        let _ = other;
    }

    // S-AC-9: the conversation of a removed account cannot be resumed under another one.
    #[test]
    fn removing_an_account_ends_the_conversations_that_lived_in_it() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        let b = s.add(Provider::Claude, "b", None).unwrap();
        seed_session(&s, "on-b", "claude", Some(&b.id), Some("ref-b"));
        seed_session(&s, "on-a", "claude", Some(&a.id), Some("ref-a"));
        seed_session(&s, "follows-a", "claude", None, Some("ref-f"));
        s.remove(&a.id).unwrap(); // `a` was the default
        assert_eq!(session_row(&s, "on-a"), (None, None));
        assert_eq!(session_row(&s, "follows-a"), (None, None));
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
