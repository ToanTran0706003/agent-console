//! Reads account metadata only. Orca's database and CLI folders are never written here.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::PoisonError,
    time::Duration,
};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

use crate::{
    ids::new_id,
    model::{OrcaImportStatus, Provider},
    Core, Result,
};

pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("orca"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support/orca"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .map(|p| p.join("orca"))
    }
}

struct Imported {
    provider: Provider,
    external_id: String,
    path: PathBuf,
    canonical_path: PathBuf,
    email: String,
    organization: Option<String>,
    authenticated_at: Option<String>,
    active: bool,
}

#[derive(Default)]
struct Snapshot {
    detected: bool,
    complete: bool,
    accounts: Vec<Imported>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

fn read_db(path: &Path) -> rusqlite::Result<Option<Value>> {
    // URI mode=ro and READ_ONLY both forbid accidentally creating or changing the source.
    let absolute = path
        .canonicalize()
        .map_err(|_| rusqlite::Error::InvalidPath(path.into()))?;
    let path = absolute
        .to_string_lossy()
        .trim_start_matches("\\\\?\\")
        .replace('\\', "/");
    let encoded: String = path
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"/-._~:".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let uri = format!("file:{encoded}?mode=ro");
    for attempt in 0..3 {
        let result = (|| {
            let conn = Connection::open_with_flags(
                &uri,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
            )?;
            conn.busy_timeout(Duration::from_millis(35))?;
            let payload: Option<String> = conn
                .query_row(
                    "SELECT payload FROM profile_state_documents WHERE domain='settings'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            payload
                .map(|p| {
                    serde_json::from_str::<Value>(&p)
                        .ok()
                        .filter(Value::is_object)
                        .ok_or(rusqlite::Error::InvalidQuery)
                })
                .transpose()
        })();
        match &result {
            Err(rusqlite::Error::SqliteFailure(error, _))
                if attempt < 2
                    && matches!(
                        error.code,
                        rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                    ) =>
            {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => return result,
        }
    }
    unreachable!()
}

fn scan(root: Option<&Path>) -> Snapshot {
    let Some(root) = root else {
        return Snapshot {
            complete: true,
            ..Default::default()
        };
    };
    match root.try_exists() {
        Ok(false) => {
            return Snapshot {
                complete: true,
                ..Default::default()
            }
        }
        Err(_) => {
            return Snapshot {
                detected: true,
                complete: false,
                ..Default::default()
            }
        }
        Ok(true) => {}
    }
    let mut snapshot = Snapshot {
        detected: true,
        complete: true,
        accounts: Vec::new(),
    };
    let profiles = root.join("profiles");
    let entries = match std::fs::read_dir(&profiles) {
        Ok(entries) => entries,
        Err(error) => {
            snapshot.complete = error.kind() == std::io::ErrorKind::NotFound;
            return snapshot;
        }
    };
    let mut dirs = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) if entry.path().is_dir() => dirs.push(entry.path()),
            Ok(_) => {}
            Err(_) => snapshot.complete = false,
        }
    }
    dirs.sort_by_key(|p| {
        (
            p.file_name().is_none_or(|n| n != "local-default"),
            p.clone(),
        )
    });
    let mut seen = HashSet::new();
    for dir in dirs {
        let db_path = dir.join("profile-state.db");
        let db = if db_path.exists() {
            match read_db(&db_path) {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!("skipping unreadable Orca profile: {error}");
                    snapshot.complete = false;
                    continue;
                }
            }
        } else {
            None
        };
        let needs_legacy = db.as_ref().is_none_or(|s| {
            !s.get("claudeManagedAccounts").is_some_and(Value::is_array)
                || !s.get("codexManagedAccounts").is_some_and(Value::is_array)
        });
        let legacy = if needs_legacy {
            let path = dir.join("orca-data.json");
            match std::fs::read(&path) {
                Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                    Ok(value) => value.get("settings").cloned(),
                    Err(_) => {
                        snapshot.complete = false;
                        None
                    }
                },
                Err(error) => {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        snapshot.complete = false;
                    }
                    None
                }
            }
        } else {
            None
        };
        for (provider, key, path_key, runtime_key, active_key, legacy_active, org_key) in [
            (
                Provider::Claude,
                "claudeManagedAccounts",
                "managedAuthPath",
                "managedAuthRuntime",
                "activeClaudeManagedAccountIdsByRuntime",
                "activeClaudeManagedAccountId",
                "organizationName",
            ),
            (
                Provider::Codex,
                "codexManagedAccounts",
                "managedHomePath",
                "managedHomeRuntime",
                "activeCodexManagedAccountIdsByRuntime",
                "activeCodexManagedAccountId",
                "workspaceLabel",
            ),
        ] {
            let settings = db
                .as_ref()
                .filter(|s| s.get(key).is_some_and(Value::is_array))
                .or(legacy.as_ref());
            let Some(settings) = settings else { continue };
            let Some(accounts) = settings.get(key).and_then(Value::as_array) else {
                continue;
            };
            let active = settings
                .get(active_key)
                .and_then(|v| v.get("host"))
                .or_else(|| settings.get(legacy_active))
                .and_then(Value::as_str);
            for account in accounts {
                if account
                    .get(runtime_key)
                    .and_then(Value::as_str)
                    .is_some_and(|r| r != "host")
                {
                    continue;
                }
                let (Some(id), Some(email), Some(path)) = (
                    text(account, "id"),
                    text(account, "email"),
                    text(account, path_key),
                ) else {
                    continue;
                };
                let path = PathBuf::from(path);
                if !path.is_absolute() || !path.is_dir() {
                    continue;
                }
                let Ok(canonical_path) = path.canonicalize() else {
                    snapshot.complete = false;
                    continue;
                };
                if !seen.insert((provider_key(provider), canonical_path.clone())) {
                    continue;
                }
                snapshot.accounts.push(Imported {
                    provider,
                    active: active == Some(id.as_str()),
                    external_id: id,
                    path,
                    canonical_path,
                    email,
                    organization: text(account, org_key),
                    authenticated_at: text(account, "lastAuthenticatedAt"),
                });
            }
        }
    }
    snapshot
}

fn provider_key(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

/// Keeps sync from importing the reference app's profile `external_id` again: after Remove, and after "Sign in again"
/// moved the account into a folder of Termplex's own (S-AC-13).
pub(crate) fn exclude(
    tx: &rusqlite::Transaction<'_>,
    provider: Provider,
    external_id: &str,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO orca_account_exclusions(provider, external_id) VALUES (?1, ?2)",
        params![provider_key(provider), external_id],
    )?;
    Ok(())
}

impl Core {
    /// Reconciles metadata into our DB; the injected root is the only source in testing builds.
    pub fn sync_orca_accounts(&self) -> Result<OrcaImportStatus> {
        let _guard = self
            .orca_sync
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut snapshot = scan(self.orca_root.as_deref());
        // A profile on System default's folder, inside it or holding it would be System default under another name: it is
        // skipped, as an unusable profile is, and is not an error (S-AC-13, S-AC-14).
        snapshot
            .accounts
            .retain(|account| !self.accounts.touches_system_default(&account.path));
        let enabled = self.settings.get()?.orca_import_enabled;
        let mut retained = HashSet::new();
        if enabled {
            let existing = self.accounts.list()?;
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            for provider in [Provider::Claude, Provider::Codex] {
                let key = provider_key(provider);
                let first: bool = !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM orca_import_state WHERE provider=?1)",
                    [key],
                    |r| r.get::<_, bool>(0),
                )?;
                let has_default = existing
                    .iter()
                    .any(|a| a.provider == provider && a.is_default);
                let mut selected = false;
                let mut imported = false;
                for account in snapshot.accounts.iter().filter(|a| a.provider == provider) {
                    let excluded: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM orca_account_exclusions WHERE provider=?1 AND external_id=?2)", params![key, account.external_id], |r| r.get(0))?;
                    if excluded {
                        continue;
                    }
                    let previous = existing
                        .iter()
                        .find(|a| {
                            a.provider == provider
                                && a.config_dir.as_deref().is_some_and(|p| {
                                    Path::new(p).canonicalize().ok().as_ref()
                                        == Some(&account.canonical_path)
                                })
                        })
                        .or_else(|| {
                            existing.iter().find(|a| {
                                a.provider == provider
                                    && a.source.as_deref() == Some("orca")
                                    && a.external_id.as_deref() == Some(&account.external_id)
                            })
                        });
                    let id = previous.map(|a| a.id.clone()).unwrap_or_else(new_id);
                    let select = first && !has_default && !selected && account.active;
                    if select {
                        selected = true;
                    }
                    tx.execute("INSERT INTO accounts(id,provider,label,config_dir,is_default,organization,last_authenticated_at,source,external_id) VALUES (?1,?2,?3,?4,?5,?6,?7,'orca',?8) ON CONFLICT(id) DO UPDATE SET label=excluded.label, config_dir=excluded.config_dir, is_default=excluded.is_default, organization=excluded.organization, last_authenticated_at=excluded.last_authenticated_at, source=excluded.source, external_id=excluded.external_id",
                        params![id, key, account.email, account.path.to_string_lossy(), previous.is_some_and(|a| a.is_default) || select, account.organization, account.authenticated_at, account.external_id])?;
                    retained.insert(id);
                    imported = true;
                }
                if first && imported {
                    tx.execute(
                        "INSERT OR IGNORE INTO orca_import_state(provider) VALUES (?1)",
                        [key],
                    )?;
                }
            }
            tx.commit()?;
        }
        if !enabled || snapshot.complete {
            for account in self.accounts.list()? {
                if account.source.as_deref() == Some("orca") && !retained.contains(&account.id) {
                    self.accounts.remove_imported(&account.id)?;
                }
            }
        }
        // an import can select an account (S-AC-2): the terminals' wrappers read the choice from the pointer files
        self.accounts.republish_pointers();
        Ok(OrcaImportStatus {
            detected: snapshot.detected,
            claude: snapshot
                .accounts
                .iter()
                .filter(|a| a.provider == Provider::Claude)
                .count() as u32,
            codex: snapshot
                .accounts
                .iter()
                .filter(|a| a.provider == Provider::Codex)
                .count() as u32,
            accounts: self.accounts.list()?,
        })
    }
}

impl Core {
    pub(crate) fn scanned_profiles(&self) -> Result<Vec<crate::model::Account>> {
        if !self.settings.get()?.orca_import_enabled {
            return Ok(Vec::new());
        }
        let snapshot = scan(self.orca_root.as_deref());
        let existing = self.accounts.list()?;
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        for profile in snapshot.accounts {
            let key = provider_key(profile.provider);
            if self.accounts.touches_system_default(&profile.path)
                || !seen.insert((key, profile.external_id.clone()))
                || self.db.conn().query_row("SELECT EXISTS(SELECT 1 FROM orca_account_exclusions WHERE provider=?1 AND external_id=?2)",params![key,profile.external_id],|r|r.get::<_,bool>(0))? {
                continue;
            }
            let previous = existing.iter().find(|a| {
                a.provider == profile.provider
                    && a.config_dir
                        .as_deref()
                        .and_then(|dir| Path::new(dir).canonicalize().ok())
                        .as_ref()
                        == Some(&profile.canonical_path)
            });
            rows.push(crate::model::Account {
                id: previous.map(|a| a.id.clone()).unwrap_or_default(),
                provider: profile.provider,
                label: profile.email,
                organization: profile.organization,
                config_dir: Some(profile.path.to_string_lossy().into_owned()),
                is_default: false,
                last_authenticated_at: profile.authenticated_at,
                source: Some("orca".into()),
                external_id: Some(profile.external_id),
            });
        }
        Ok(rows)
    }

    pub fn account_use_scanned(
        &self,
        provider: Provider,
        external_id: &str,
    ) -> Result<Vec<crate::model::Account>> {
        let id = {
            let _guard = self
                .orca_sync
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let row = self
                .scanned_profiles()?
                .into_iter()
                .find(|a| a.provider == provider && a.external_id.as_deref() == Some(external_id))
                .ok_or_else(|| crate::CoreError::NotFound("sign-in".into()))?;
            if row.id.is_empty() {
                crate::accounts::ensure_signed_in(&row, &self.settings.get()?)?;
                let id = new_id();
                self.db.conn().execute("INSERT INTO accounts(id,provider,label,config_dir,is_default,organization,last_authenticated_at,source,external_id) VALUES (?1,?2,?3,?4,0,?5,?6,'orca',?7)",
                    params![id,provider_key(provider),row.label,row.config_dir,row.organization,row.last_authenticated_at,external_id])?;
                id
            } else {
                row.id
            }
        };
        self.select_account(provider, Some(&id))
    }
}
