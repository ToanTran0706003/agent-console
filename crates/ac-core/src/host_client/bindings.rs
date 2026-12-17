use crate::{CoreError, Db, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

const PREFIX: &str = "terminal.host:";
const EPOCH_KEY: &str = "terminal.host_epoch";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BindingPhase {
    Reserved,
    Attached,
    Ended,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HostBinding {
    pub key: String,
    pub terminal: String,
    pub epoch: u64,
    pub phase: BindingPhase,
}

pub struct HostBindings {
    db: Arc<Db>,
    controller: Mutex<Option<(u64, Arc<AtomicBool>)>>,
}

impl HostBindings {
    pub fn new(db: Arc<Db>) -> Self {
        Self {
            db,
            controller: Mutex::new(None),
        }
    }

    pub fn reserve_epoch(&self, host_epoch: u64) -> Result<u64> {
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let next = host_epoch
            .max(epoch(&tx)?)
            .checked_add(1)
            .filter(|next| *next != u64::MAX)
            .ok_or_else(|| CoreError::Invalid("terminal host controller epoch exhausted".into()))?;
        save(&tx, EPOCH_KEY, &next.to_string())?;
        tx.commit()?;
        Ok(next)
    }

    pub(super) fn accept(&self, epoch: u64, active: Arc<AtomicBool>) {
        *self.controller.lock().unwrap() = Some((epoch, active));
    }

    pub fn put(&self, binding: &HostBinding) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.authorize(&tx, binding.epoch)?;
        let json = serde_json::to_string(binding).map_err(|_| invalid())?;
        save(&tx, &setting_key(&binding.key), &json)?;
        tx.commit()?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Result<Option<HostBinding>> {
        value(&self.db.conn(), &setting_key(key))?
            .map(|raw| parse(&raw))
            .transpose()
    }

    pub fn list(&self) -> Result<Vec<HostBinding>> {
        let conn = self.db.conn();
        let mut query = conn.prepare(
            "SELECT value_json FROM settings WHERE substr(key,1,length(?1))=?1 ORDER BY key",
        )?;
        let rows = query.query_map([PREFIX], |row| row.get::<_, String>(0))?;
        rows.map(|row| parse(&row?)).collect()
    }

    pub(super) fn current_epoch(&self) -> Result<u64> {
        epoch(&self.db.conn())
    }

    pub(super) fn record_host_loss(
        &self,
        observed_epoch: u64,
        binding: &HostBinding,
        forget: bool,
    ) -> Result<bool> {
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let key = setting_key(&binding.key);
        if epoch(&tx)? != observed_epoch
            || value(&tx, &key)?
                .as_deref()
                .map(parse::<HostBinding>)
                .transpose()?
                .as_ref()
                != Some(binding)
        {
            return Ok(false);
        }
        if forget {
            tx.execute("DELETE FROM settings WHERE key=?1", [&key])?;
        } else {
            let mut ended = binding.clone();
            ended.phase = BindingPhase::Ended;
            save(
                &tx,
                &key,
                &serde_json::to_string(&ended).map_err(|_| invalid())?,
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn remove(&self, key: &str, epoch: u64) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.authorize(&tx, epoch)?;
        tx.execute("DELETE FROM settings WHERE key=?1", [setting_key(key)])?;
        tx.commit()?;
        Ok(())
    }

    fn authorize(&self, conn: &Connection, expected: u64) -> Result<()> {
        let current = self.controller.lock().unwrap();
        if !current.as_ref().is_some_and(|(accepted, active)| {
            *accepted == expected && active.load(Ordering::Acquire)
        }) || epoch(conn)? != expected
        {
            return Err(CoreError::Conflict(
                "terminal host controller was replaced".into(),
            ));
        }
        Ok(())
    }
}

fn setting_key(key: &str) -> String {
    format!("{PREFIX}{key}")
}

fn invalid() -> CoreError {
    CoreError::Invalid("invalid terminal host binding".into())
}

fn parse<T: for<'de> Deserialize<'de>>(raw: &str) -> Result<T> {
    serde_json::from_str(raw).map_err(|_| invalid())
}

fn value(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value_json FROM settings WHERE key=?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

fn epoch(conn: &Connection) -> Result<u64> {
    value(conn, EPOCH_KEY)?
        .map(|s| parse(&s))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn save(conn: &Connection, key: &str, raw: &str) -> Result<()> {
    conn.execute("INSERT INTO settings (key,value_json) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json", params![key, raw])?;
    Ok(())
}
