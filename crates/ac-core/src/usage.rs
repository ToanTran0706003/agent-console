use std::sync::Arc;

use chrono::Utc;
use rusqlite::params;

use crate::db::Db;
use crate::events::{CoreEvent, EventSink};
use crate::model::{Account, Provider, UsageSnapshot};
use crate::Result;

pub struct UsageTracker {
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
}

impl UsageTracker {
    pub fn new(db: Arc<Db>, sink: Arc<dyn EventSink>) -> Self {
        Self { db, sink }
    }

    pub fn record(
        &self,
        account_id: &str,
        provider: Provider,
        window: &str,
        used_percent: f64,
        resets_at: Option<String>,
    ) -> Result<()> {
        let conn = self.db.conn();
        let provider_key = match provider {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
        };
        let valid: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE id = ?1 AND provider = ?2)",
            params![account_id, provider_key],
            |r| r.get(0),
        )?;
        if !valid && account_id != format!("system:{provider_key}") {
            return Err(crate::CoreError::NotFound(account_id.into()));
        }
        conn.execute(
            "INSERT INTO usage_snapshots(account_id, window, used_percent, resets_at, observed_at, provider) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(account_id, window) DO UPDATE SET \
             used_percent = excluded.used_percent, resets_at = excluded.resets_at, \
             observed_at = excluded.observed_at",
            params![account_id, window, used_percent, resets_at, Utc::now().to_rfc3339(), provider_key],
        )?;
        drop(conn);
        self.sink.emit(CoreEvent::UsageChanged(UsageSnapshot {
            account_id: account_id.into(),
            provider,
            window: window.into(),
            used_percent,
            resets_at,
        }));
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<UsageSnapshot>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(
            "SELECT u.account_id, u.provider, u.window, u.used_percent, u.resets_at \
             FROM usage_snapshots u \
             ORDER BY u.account_id, u.window",
        )?;
        let rows = stmt.query_map([], |row| {
            let provider: String = row.get(1)?;
            Ok(UsageSnapshot {
                account_id: row.get(0)?,
                provider: match provider.as_str() {
                    "claude" => Provider::Claude,
                    "codex" => Provider::Codex,
                    _ => return Err(rusqlite::Error::InvalidQuery),
                },
                window: row.get(2)?,
                used_percent: row.get(3)?,
                resets_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub fn account_for_usage(
    session_account: Option<&str>,
    provider: Provider,
    accounts: &[Account],
) -> Option<String> {
    session_account.map(str::to_owned).or_else(|| {
        accounts
            .iter()
            .find(|a| a.provider == provider && a.is_default)
            .map(|a| a.id.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::AccountService;
    use crate::db::Db;
    use crate::events::{CoreEvent, RecordingSink};
    use crate::model::{Account, Provider};
    use std::sync::Arc;

    fn acc(id: &str, provider: Provider, is_default: bool) -> Account {
        Account {
            id: id.into(),
            provider,
            label: id.into(),
            config_dir: None,
            is_default,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        }
    }

    // S-ST-1
    #[test]
    fn record_upserts_and_emits() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let sink = RecordingSink::new();
        let account = AccountService::new(db.clone())
            .add(Provider::Claude, "acc1", None)
            .unwrap();
        let u = UsageTracker::new(db.clone(), sink.clone());
        assert!(u.list().unwrap().is_empty());
        u.record(&account.id, Provider::Claude, "seven_day", 50.0, None)
            .unwrap();
        let reset = Some("2026-11-20T00:00:00Z".to_owned());
        u.record(
            &account.id,
            Provider::Claude,
            "seven_day",
            82.0,
            reset.clone(),
        )
        .unwrap();
        let l = u.list().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].account_id, account.id);
        assert_eq!(l[0].provider, Provider::Claude);
        assert_eq!(l[0].window, "seven_day");
        assert_eq!(l[0].used_percent, 82.0);
        assert_eq!(l[0].resets_at, reset);
        let events = sink.events();
        assert_eq!(events.len(), 2);
        assert!(
            matches!(&events[0], CoreEvent::UsageChanged(s) if s.used_percent == 50.0 && s.resets_at.is_none())
        );
        assert!(matches!(&events[1], CoreEvent::UsageChanged(s) if s == &l[0]));
        assert_eq!(events[1].name(), "usage-changed");
        assert_eq!(events[1].payload(), serde_json::to_value(&l[0]).unwrap());
        let observed: String = db
            .conn()
            .query_row("SELECT observed_at FROM usage_snapshots", [], |r| r.get(0))
            .unwrap();
        assert!(chrono::DateTime::parse_from_rfc3339(&observed).is_ok());
    }

    #[test]
    fn account_for_usage_falls_back_to_default() {
        let accs = vec![
            acc("a", Provider::Claude, false),
            acc("b", Provider::Claude, true),
            acc("c", Provider::Codex, true),
        ];
        assert_eq!(
            account_for_usage(Some("a"), Provider::Claude, &accs).as_deref(),
            Some("a")
        );
        assert_eq!(
            account_for_usage(None, Provider::Claude, &accs).as_deref(),
            Some("b")
        );
        assert_eq!(
            account_for_usage(None, Provider::Codex, &accs).as_deref(),
            Some("c")
        );
        assert_eq!(account_for_usage(None, Provider::Codex, &[]), None);
        assert_eq!(
            account_for_usage(None, Provider::Claude, &[acc("a", Provider::Claude, false)]),
            None
        );
    }

    // S-ST-1
    #[test]
    fn usage_keeps_accounts_and_windows_separate() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let accounts = AccountService::new(db.clone());
        let a = accounts.add(Provider::Claude, "a", None).unwrap();
        let b = accounts.add(Provider::Codex, "b", None).unwrap();
        let u = UsageTracker::new(db, RecordingSink::new());
        u.record(&a.id, a.provider, "seven_day", 140.0, None)
            .unwrap();
        u.record(
            &a.id,
            a.provider,
            "five_hour",
            12.0,
            Some("2020-01-01T00:00:00Z".into()),
        )
        .unwrap();
        u.record(&b.id, b.provider, "seven_day", 16.0, None)
            .unwrap();
        u.record(&a.id, a.provider, "five_hour", 0.0, None).unwrap();
        let rows = u.list().unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows
            .iter()
            .any(|s| s.account_id == a.id && s.window == "seven_day" && s.used_percent == 140.0));
        assert!(rows.iter().any(|s| s.account_id == a.id
            && s.window == "five_hour"
            && s.used_percent == 0.0
            && s.resets_at.is_none()));
        assert!(rows.iter().any(|s| s.account_id == b.id
            && s.provider == Provider::Codex
            && s.used_percent == 16.0));
    }

    #[test]
    fn usage_failed_record_does_not_emit() {
        let sink = RecordingSink::new();
        let u = UsageTracker::new(Arc::new(Db::open_in_memory().unwrap()), sink.clone());
        assert!(u
            .record("missing", Provider::Claude, "seven_day", 50.0, None)
            .is_err());
        assert!(sink.events().is_empty());
    }

    // S-AC-1 S-ST-1
    #[test]
    fn orca_virtual_system_default_usage_needs_no_account_record() {
        let sink = RecordingSink::new();
        let db = Arc::new(Db::open_in_memory().unwrap());
        let u = UsageTracker::new(db.clone(), sink);
        u.record("system:claude", Provider::Claude, "seven_day", 42.0, None)
            .unwrap();
        assert_eq!(u.list().unwrap()[0].account_id, "system:claude");
        assert!(AccountService::new(db).list().unwrap().is_empty());
    }
}
