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

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let account = tx
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))?;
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
            tx.execute(
                "UPDATE accounts SET is_default = (id = ?1) WHERE provider = ?2",
                params![id, provider_name(account.provider)],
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

pub fn account_env(acc: &Account) -> Vec<(String, String)> {
    acc.config_dir
        .as_ref()
        .map(|dir| {
            vec![(
                match acc.provider {
                    Provider::Claude => "CLAUDE_CONFIG_DIR",
                    Provider::Codex => "CODEX_HOME",
                }
                .into(),
                dir.clone(),
            )]
        })
        .unwrap_or_default()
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
