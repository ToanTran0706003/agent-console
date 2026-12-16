use crate::error::ErrorCode;
use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use rusqlite::{params, OptionalExtension};

use crate::{
    db::Db,
    ids::new_id,
    model::{Account, AgentKind, Provider, Settings},
    CoreError, Result,
};

pub struct AccountService {
    db: Arc<Db>,
    launches: RwLock<()>,
    leaving: Mutex<HashSet<String>>,
    /// System default's folders a test named (Claude, Codex); a testing build knows no other.
    #[cfg(any(test, feature = "testing"))]
    primary_for_test: Mutex<[Option<PathBuf>; 2]>,
    /// `<data_dir>/shell` (S-AC-2, M30-T03b): where the choice is written for the terminals' wrappers. `Core::open` sets
    /// it; a service without it (a unit test's) writes nothing.
    shell_root: OnceLock<PathBuf>,
    /// One writer of the pointer files at a time, each writing what the rows say then.
    pointers: Mutex<()>,
}

pub(crate) fn not_owned() -> CoreError {
    CoreError::coded(
        ErrorCode::AccountFolderNotOwned,
        "Termplex signs in only inside a folder it made.",
    )
}

fn non_empty(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// The user's home folder: `USERPROFILE`, else `HOME`.
fn home_from_env(var: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    non_empty(var("USERPROFILE")).or_else(|| non_empty(var("HOME")))
}

/// System default's login folder from an environment: `CLAUDE_CONFIG_DIR` / `CODEX_HOME` when set, else `.claude` /
/// `.codex` in the home folder.
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
fn primary_from_env(
    provider: Provider,
    var: &impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf> {
    let (variable, folder) = match provider {
        Provider::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        Provider::Codex => ("CODEX_HOME", ".codex"),
    };
    non_empty(var(variable))
        .or_else(|| home_from_env(var).map(|home| home.join(folder)))
        .ok_or_else(|| {
            CoreError::Invalid(format!(
                "System default's {} folder is unknown: neither {variable} nor the home folder is set",
                provider_name(provider)
            ))
        })
}

/// Every System default path a sign-in must stay out of (S-AC-1): both providers' folders, and the usual `~/.claude`,
/// `~/.claude.json` and `~/.codex` even when the environment moved the folders elsewhere.
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
fn system_default_paths(var: &impl Fn(&str) -> Option<OsString>) -> Result<Vec<PathBuf>> {
    let mut paths = vec![
        primary_from_env(Provider::Claude, var)?,
        primary_from_env(Provider::Codex, var)?,
    ];
    if let Some(home) = home_from_env(var) {
        for name in [".claude", ".claude.json", ".codex"] {
            paths.push(home.join(name));
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// `path` as the file system resolves it, links followed, compared without case on Windows. A part that does not exist
/// yet is appended as spelled. `None` when it cannot be told, such as a link whose target is gone.
fn resolved(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut base = absolute.as_path();
    let mut rest = Vec::new();
    let found = loop {
        match base.canonicalize() {
            Ok(found) => break found,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && matches!(std::fs::symlink_metadata(base), Err(error) if error.kind() == std::io::ErrorKind::NotFound) =>
            {
                rest.push(base.file_name()?.to_owned());
                base = base.parent()?;
            }
            Err(_) => return None,
        }
    };
    let full = rest.iter().rev().fold(found, |path, part| path.join(part));
    Some(if cfg!(windows) {
        PathBuf::from(full.to_string_lossy().to_lowercase())
    } else {
        full
    })
}

/// `claude-…` or `codex-…`, then letters, digits and `-` only.
fn owned_name(name: &str) -> bool {
    ["claude-", "codex-"].iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|rest| {
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    })
}

/// Spelled with a `.` or `..` part (`components()` drops an inner `.`, so the bytes are read).
fn dotted(path: &Path) -> bool {
    path.as_os_str()
        .as_encoded_bytes()
        .split(|b| *b == b'/' || (cfg!(windows) && *b == b'\\'))
        .any(|part| part == b"." || part == b"..")
}

/// Whether `dir` is, holds or is inside one of `defaults`. When they cannot be told, or a path cannot be resolved, it
/// counts as one.
fn touches_any(dir: &Path, defaults: Result<Vec<PathBuf>>) -> bool {
    let (Ok(defaults), Some(dir)) = (defaults, resolved(dir)) else {
        return true;
    };
    defaults.iter().any(|default| {
        resolved(default)
            .is_none_or(|default| dir.starts_with(&default) || default.starts_with(&dir))
    })
}

/// `AccountService::ensure_owned` with the System default folders given: Ok only for a direct child of `root` named
/// `claude-…` or `codex-…`, spelled without `.` or `..`, not a link, inside `root` once canonical, and neither inside nor
/// holding one of `defaults`. Else AccountFolderNotOwned.
pub(crate) fn ensure_owned_among(
    dir: &Path,
    root: &Path,
    defaults: Result<Vec<PathBuf>>,
) -> Result<()> {
    let named = dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(owned_name);
    if !named || dotted(dir) || dir.parent() != Some(root) {
        return Err(not_owned());
    }
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Err(not_owned()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(not_owned()),
    }
    let (Some(found), Some(root)) = (resolved(dir), resolved(root)) else {
        return Err(not_owned());
    };
    let resolved_name = found
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(owned_name);
    if !resolved_name || found.parent() != Some(root.as_path()) {
        return Err(not_owned());
    }
    if touches_any(dir, defaults) {
        return Err(not_owned());
    }
    Ok(())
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
            #[cfg(any(test, feature = "testing"))]
            primary_for_test: Mutex::new([None, None]),
            shell_root: OnceLock::new(),
            pointers: Mutex::new(()),
        }
    }

    /// Where the pointer files go (`shell_wrappers::shell_root`): set once, by `Core::open`.
    pub(crate) fn set_shell_root(&self, root: PathBuf) {
        let _ = self.shell_root.set(root);
    }

    pub(crate) fn shell_root(&self) -> Option<&Path> {
        self.shell_root.get().map(PathBuf::as_path)
    }

    /// Writes both pointer files from the rows (S-AC-2): what `claude` / `codex` typed in a terminal runs on next. Nothing
    /// without a shell root.
    pub(crate) fn publish_pointers(&self) -> Result<()> {
        let Some(root) = self.shell_root() else {
            return Ok(());
        };
        let _one = self.pointers.lock().unwrap_or_else(PoisonError::into_inner);
        for provider in [Provider::Claude, Provider::Codex] {
            let selected = self.selected(provider)?;
            crate::shell_wrappers::publish_pointer(root, provider, selected.as_ref())?;
        }
        Ok(())
    }

    /// `publish_pointers` after a change that is not a selection (an account added or removed, an import): the change
    /// stands, and a pointer that cannot be written is logged.
    pub(crate) fn republish_pointers(&self) {
        if let Err(error) = self.publish_pointers() {
            tracing::warn!("could not write the account choice for terminals: {error}");
        }
    }

    /// System default's own login folder: CLAUDE_CONFIG_DIR / CODEX_HOME of Termplex's own environment when set, else
    /// %USERPROFILE%\.claude / %USERPROFILE%\.codex (HOME when USERPROFILE is unset). A testing build answers only what
    /// `set_primary_for_test` gave, and is an error otherwise, so no test can reach the real folders.
    pub fn primary_dir(&self, provider: Provider) -> Result<PathBuf> {
        #[cfg(any(test, feature = "testing"))]
        {
            self.primary_for_test
                .lock()
                .unwrap_or_else(PoisonError::into_inner)[provider as usize]
                .clone()
                .ok_or_else(|| {
                    CoreError::Invalid(format!(
                        "testing build: System default's {} folder is only what set_primary_for_test names",
                        provider_name(provider)
                    ))
                })
        }
        #[cfg(not(any(test, feature = "testing")))]
        primary_from_env(provider, &|name: &str| std::env::var_os(name))
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_primary_for_test(&self, provider: Provider, dir: PathBuf) {
        self.primary_for_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner)[provider as usize] = Some(dir);
    }

    /// The System default paths a sign-in, a write or a delete must stay out of, read at each call. A testing build knows
    /// only the folders a test named.
    fn system_defaults(&self) -> Result<Vec<PathBuf>> {
        #[cfg(any(test, feature = "testing"))]
        {
            Ok([Provider::Claude, Provider::Codex]
                .into_iter()
                .filter_map(|provider| self.primary_dir(provider).ok())
                .collect())
        }
        #[cfg(not(any(test, feature = "testing")))]
        system_default_paths(&|name: &str| std::env::var_os(name))
    }

    /// Whether `dir` is, holds or is inside one of System default's folders (S-AC-14). When they cannot be told, or `dir`
    /// cannot be resolved, it counts as one.
    pub(crate) fn touches_system_default(&self, dir: &Path) -> bool {
        touches_any(dir, self.system_defaults())
    }

    /// Ok only for a folder Termplex made. All of these must hold:
    ///  - it is a direct child of `root`, named `claude-…` or `codex-…` (letters, digits and `-`);
    ///  - it is spelled without `.` or `..`, and is inside `root` once canonical;
    ///  - it is neither inside nor holding either provider's primary folder (Claude's also covers %USERPROFILE%\.claude.json).
    ///
    /// Else AccountFolderNotOwned. A link (a junction too) is never one, wherever it points.
    pub(crate) fn ensure_owned(&self, dir: &Path, root: &Path) -> Result<()> {
        ensure_owned_among(dir, root, self.system_defaults())
    }

    /// What production adds with: `ensure_owned` first, then the row.
    pub(crate) fn add_owned(
        &self,
        provider: Provider,
        label: &str,
        dir: &Path,
        root: &Path,
    ) -> Result<Account> {
        self.ensure_owned(dir, root)?;
        self.insert(provider, label, Some(&dir.to_string_lossy()))
    }

    /// Keep selection, binding and spawning together so removal sees every earlier launch.
    pub(crate) fn launch_guard(&self) -> RwLockReadGuard<'_, ()> {
        self.launches.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// No launch binds or spawns while this is held: what `account_history` holds while it moves an account's history
    /// folders, so that no CLI starts in one of them half way.
    pub(crate) fn pause_launches(&self) -> RwLockWriteGuard<'_, ()> {
        self.launches
            .write()
            .unwrap_or_else(PoisonError::into_inner)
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
        Self::list_on(&self.db.conn())
    }

    fn list_on(conn: &rusqlite::Connection) -> Result<Vec<Account>> {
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

    /// Registers any folder: tests only. Production adds with `add_owned`, on a folder Termplex made.
    #[cfg(any(test, feature = "testing"))]
    pub fn add(
        &self,
        provider: Provider,
        label: &str,
        config_dir: Option<&str>,
    ) -> Result<Account> {
        self.insert(provider, label, config_dir)
    }

    fn insert(&self, provider: Provider, label: &str, config_dir: Option<&str>) -> Result<Account> {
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
        drop(conn);
        // a Codex account added is the Codex choice
        self.republish_pointers();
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

    /// "Sign in again" on an imported account, for the same person (S-AC-13): `dir`, the folder Termplex made and the
    /// sign-in ran in, becomes the account's folder. In one transaction the row stops being the import's, takes the
    /// identity and time, and an exclusion keeps sync from importing that profile again. The reference app's folder is
    /// not touched. Refused when `dir` is not Termplex's, or the row is no longer an imported one.
    pub(crate) fn adopt_folder(
        &self,
        id: &str,
        dir: &Path,
        root: &Path,
        email: &str,
        organization: Option<&str>,
    ) -> Result<()> {
        self.ensure_owned(dir, root)?;
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let account = tx
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))?;
        if account.source.as_deref() != Some("orca") {
            return Err(CoreError::Invalid(
                "the account is no longer linked to the other app".into(),
            ));
        }
        if let Some(external_id) = account.external_id.as_deref() {
            crate::orca_import::exclude(&tx, account.provider, external_id)?;
        }
        tx.execute(
            "UPDATE accounts SET config_dir = ?2, source = NULL, external_id = NULL, label = ?3, organization = ?4, last_authenticated_at = ?5 WHERE id = ?1",
            params![id, dir.to_string_lossy(), email, organization, crate::ids::now_rfc3339()],
        )?;
        tx.commit()?;
        drop(conn);
        // a selected account's terminals can now name its new folder
        self.republish_pointers();
        Ok(())
    }

    /// Commit the identity before Core reviews a Codex switch. Never a second row for
    /// the same person (S-AC-3).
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
        // S-AC-3: the same e-mail (any case) in the same organization or workspace is an account already added; the
        // caller deletes the new folder, and a refused Codex add leaves the selection as it was
        let duplicate: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE provider = ?1 AND lower(label) = lower(?2) AND organization IS ?3)", params![provider_key, email, organization], |r| r.get(0))?;
        if duplicate {
            return Err(match provider {
                Provider::Claude => CoreError::coded(
                    ErrorCode::ClaudeAccountExists,
                    "This Claude account is already added.",
                ),
                Provider::Codex => CoreError::coded(
                    ErrorCode::CodexAccountExists,
                    "This Codex account is already added.",
                ),
            });
        }
        let account = Account {
            id: new_id(),
            provider,
            label: email.into(),
            config_dir: Some(dir.to_string_lossy().into()),
            is_default: false,
            organization: organization.map(str::to_owned),
            last_authenticated_at: Some(crate::ids::now_rfc3339()),
            source: None,
            external_id: None,
        };
        tx.execute("INSERT INTO accounts(id,provider,label,config_dir,is_default,organization,last_authenticated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![account.id, provider_key, account.label, account.config_dir, account.is_default, account.organization, account.last_authenticated_at])?;
        tx.commit()?;
        drop(conn);
        Ok(account)
    }

    /// Serialize with pointer refreshes and publish only the changed provider before committing.
    pub fn select(&self, provider: Provider, id: Option<&str>) -> Result<Vec<Account>> {
        let _one = self.pointers.lock().unwrap_or_else(PoisonError::into_inner);
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let mut accounts = Self::list_on(&tx)?;
        let target = if let Some(id) = id {
            let account = accounts
                .iter()
                .find(|a| a.id == id)
                .ok_or_else(|| CoreError::NotFound(id.into()))?;
            if account.provider != provider {
                return Err(CoreError::coded(
                    ErrorCode::AccountProviderMismatch,
                    "the account belongs to another provider",
                ));
            }
            Some(account)
        } else {
            None
        };
        tx.execute(
            "UPDATE accounts SET is_default = (id IS ?1) WHERE provider = ?2",
            params![id, provider_name(provider)],
        )?;
        if let Some(root) = self.shell_root() {
            crate::shell_wrappers::publish_pointer(root, provider, target)?;
            if let Err(error) = tx.commit() {
                let previous = accounts
                    .iter()
                    .find(|a| a.provider == provider && a.is_default);
                crate::shell_wrappers::publish_pointer(root, provider, previous)?;
                return Err(error.into());
            }
        } else {
            tx.commit()?;
        }
        for account in accounts.iter_mut().filter(|a| a.provider == provider) {
            account.is_default = Some(account.id.as_str()) == id;
        }
        Ok(accounts)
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
        self.ensure_owned(&dir, root)?;
        std::fs::create_dir_all(&dir)?;
        let added = self.add_owned(provider, label, &dir, root);
        if added.is_err() {
            let _ = std::fs::remove_dir(&dir);
        }
        added
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.remove_inner(id, true, true)
    }

    /// `remove` for an account whose folder shared its history (S-AC-9, S-AC-15): its conversations are in the store,
    /// so the sessions launched under it keep their resume references.
    pub(crate) fn remove_kept_history(&self, id: &str) -> Result<()> {
        self.remove_inner(id, true, false)
    }

    pub(crate) fn remove_imported(&self, id: &str) -> Result<()> {
        self.remove_inner(id, false, true)
    }

    fn remove_inner(&self, id: &str, remember: bool, forget_conversations: bool) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let account = tx
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id], row_account)
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))?;
        if remember && account.source.as_deref() == Some("orca") {
            if let Some(external_id) = account.external_id.as_deref() {
                crate::orca_import::exclude(&tx, account.provider, external_id)?;
            }
        }
        // Only conversations launched under this account lose their resume reference, and only when they lived in its
        // own folder.
        if forget_conversations {
            tx.execute(
                "UPDATE sessions SET agent_ref = NULL WHERE account_id = ?1",
                [id],
            )?;
        }
        tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM usage_snapshots WHERE account_id = ?1", [id])?;
        tx.commit()?;
        drop(conn);
        // a removed choice leaves System default
        self.republish_pointers();
        Ok(())
    }

    /// Selects `id` for its provider.
    pub fn set_default(&self, id: &str) -> Result<Vec<Account>> {
        self.select(self.get(id)?.provider, Some(id))
    }

    /// The provider's selection; the same as [`AccountService::current`].
    pub fn default_for(&self, provider: Provider) -> Result<Option<Account>> {
        self.current(provider)
    }

    /// The row that is the provider's choice, whatever is happening to it.
    fn selected(&self, provider: Provider) -> Result<Option<Account>> {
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

    /// The provider's choice: the selected account, or None for System default. Every launch reads it here (S-AC-2),
    /// never from a session's row.
    pub fn current(&self, provider: Provider) -> Result<Option<Account>> {
        let account = self.selected(provider)?;
        if let Some(account) = &account {
            self.check_available(&account.id)?;
        }
        Ok(account)
    }

    pub(crate) fn check_available(&self, id: &str) -> Result<()> {
        if self
            .leaving
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(id)
        {
            return Err(CoreError::coded(
                ErrorCode::AccountRemoving,
                "This account is being removed.",
            ));
        }
        Ok(())
    }
}

/// Deletes the login folder `add_isolated` made for an account, so no token files stay behind when it is removed. A
/// folder anywhere else was the person's own and stays. `root` is the folder the isolated ones are made under. The
/// history links go first, without being followed (S-AC-15); when one cannot go, nothing is deleted.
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
                if let Err(error) = crate::account_history::unlink_shared(dir) {
                    tracing::warn!(path = %dir.display(), %error, "account folder kept: a history link is still there");
                    return;
                }
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

/// The four variables that override a Claude login (S-AC-17). A managed Claude launch never has them.
pub const CLAUDE_AUTH_VARS: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "AWS_BEARER_TOKEN_BEDROCK",
];

/// The folder exists (never created here) and holds the login file (metadata only), else the CLI's status is asked
/// once. Otherwise AccountSignedOut.
pub(crate) fn ensure_signed_in(account: &Account, settings: &Settings) -> Result<()> {
    if let Some(dir) = account.config_dir.as_deref().map(Path::new) {
        // never made here: Claude would make a missing folder and run signed out in it (PROTOCOLS §5)
        if !dir.is_dir() {
            return Err(signed_out(account));
        }
        // by its name only: a login file is never opened (S-AC-14)
        if dir.join(login_file(account.provider)).is_file() {
            return Ok(());
        }
    }
    let program = match account.provider {
        Provider::Claude => settings.claude_path.as_deref(),
        Provider::Codex => settings.codex_path.as_deref(),
    };
    match crate::auth::check(account.provider, account.config_dir.as_deref(), program).state {
        crate::auth::AuthState::LoggedIn => Ok(()),
        _ => Err(signed_out(account)),
    }
}

/// A launch on `account` refused: it names the account, and the window offers Sign in again (S-AC-17).
fn signed_out(account: &Account) -> CoreError {
    CoreError::coded(
        ErrorCode::AccountSignedOut,
        format!("{}: Sign in to this account again.", account.label),
    )
}

/// The names of the CLAUDE_AUTH_VARS that Termplex's own environment has. Values are never returned.
pub fn inherited_auth_vars() -> Vec<String> {
    CLAUDE_AUTH_VARS
        .iter()
        .filter(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
        .map(|name| name.to_string())
        .collect()
}

/// What a launch of `agent` on `account` must not inherit (S-AC-17): a managed Claude launch never has CLAUDE_AUTH_VARS,
/// which would beat the account's login. System default keeps them: they are the user's own set-up.
pub(crate) fn agent_env_remove(agent: AgentKind, account: Option<&Account>) -> Vec<String> {
    match (agent, account) {
        (AgentKind::Claude, Some(_)) => CLAUDE_AUTH_VARS.map(String::from).to_vec(),
        _ => Vec::new(),
    }
}

/// The account's own login file, found by name and never opened (S-AC-4, S-AC-14).
pub(crate) fn login_file(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
    }
}

/// The variable that points a provider's CLI at a login folder, when there is one (`None`: the CLI's own default).
pub fn config_env(provider: Provider, config_dir: Option<&str>) -> Vec<(String, String)> {
    config_dir
        .map(|dir| vec![(folder_variable(provider).into(), dir.into())])
        .unwrap_or_default()
}

pub fn account_env(acc: &Account) -> Vec<(String, String)> {
    config_env(acc.provider, acc.config_dir.as_deref())
}

/// The variable that names a provider's login folder.
pub(crate) fn folder_variable(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "CLAUDE_CONFIG_DIR",
        Provider::Codex => "CODEX_HOME",
    }
}

/// The one environment of an agent or helper process (S-AC-2). The order is:
///  1. the launch settings of `agent` (`hooks::spawn::launch_env`);
///  2. then the account's CLAUDE_CONFIG_DIR / CODEX_HOME, last, so nothing after it changes the folder.
///
/// A managed account is refused with AccountEnvOverride when the launch settings set that same variable; on System
/// default they apply (they are the user's own default). A managed account that is not signed in is refused with
/// AccountSignedOut ([`ensure_signed_in`], S-AC-17): a launch never runs on another login instead.
pub(crate) fn agent_env(
    settings: &Settings,
    agent: AgentKind,
    account: Option<&Account>,
) -> Result<Vec<(String, String)>> {
    let env = with_account(
        crate::sessions::hooks::spawn::launch_env(settings, agent),
        agent,
        account,
    )?;
    if let Some(account) = account {
        ensure_signed_in(account, settings)?;
    }
    Ok(env)
}

/// `env` (what the launch settings give, or a test's stand-in for them), then the account's folder last, as
/// [`agent_env`] has it.
pub(crate) fn with_account(
    mut env: Vec<(String, String)>,
    agent: AgentKind,
    account: Option<&Account>,
) -> Result<Vec<(String, String)>> {
    let Some(account) = account else {
        return Ok(env);
    };
    let provider = match agent {
        AgentKind::Claude => Provider::Claude,
        AgentKind::Codex => Provider::Codex,
        AgentKind::Blank => {
            return Err(CoreError::coded(
                ErrorCode::BlankSessionHasNoAgent,
                "a blank session starts no agent on an account",
            ))
        }
    };
    if account.provider != provider {
        return Err(CoreError::coded(
            ErrorCode::AccountProviderMismatch,
            "This account belongs to the other provider.",
        ));
    }
    let variable = folder_variable(provider);
    // Windows names are not case-sensitive
    if env
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(variable))
    {
        return Err(CoreError::coded(
            ErrorCode::AccountEnvOverride,
            format!(
                "Settings › Agents sets {variable}, which would start this on another login. Remove it there, or \
                 select System default."
            ),
        ));
    }
    env.extend(account_env(account));
    Ok(env)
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
    #[ignore = "BUG-core-a-01: Unicode case changes bypass duplicate account detection"]
    fn bughunt_unicode_duplicate() {
        let s = svc();
        let first = tempfile::tempdir().unwrap();
        let next = tempfile::tempdir().unwrap();
        s.add_authenticated(Provider::Codex, "É", first.path(), None)
            .unwrap();
        assert!(
            s.add_authenticated(Provider::Codex, "é", next.path(), None)
                .is_err(),
            "same identity added twice with a Unicode case change"
        );
    }

    #[test]
    fn bughunt_switch_write_failure() {
        let s = svc();
        let root = tempfile::tempdir().unwrap();
        let blocked = root.path().join("shell");
        std::fs::write(&blocked, b"occupied").unwrap();
        let target = s.add(Provider::Claude, "target", None).unwrap();
        s.set_shell_root(blocked);
        assert!(s.select(Provider::Claude, Some(&target.id)).is_err());
        assert!(
            s.current(Provider::Claude).unwrap().is_none(),
            "failed switch replaced System default"
        );
    }

    #[test]
    #[ignore = "BUG-core-a-08: failed Codex insert clears the previous selection"]
    fn bughunt_insert_loses_selection() {
        let s = svc();
        let previous = s.add(Provider::Codex, "previous", None).unwrap();
        s.db.conn()
            .execute_batch(
                "CREATE TRIGGER reject_add BEFORE INSERT ON accounts
                 BEGIN SELECT RAISE(ABORT, 'simulated insert failure'); END;",
            )
            .unwrap();
        assert!(s.add(Provider::Codex, "next", None).is_err());
        assert_eq!(
            s.current(Provider::Codex).unwrap().map(|a| a.id),
            Some(previous.id)
        );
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

    // S-AC-14: a testing build knows no System default folder of its own, so no test can reach the real one.
    #[test]
    fn primary_dir_is_an_error_in_tests_without_an_override() {
        let s = svc();
        for provider in [Provider::Claude, Provider::Codex] {
            assert!(s.primary_dir(provider).is_err(), "{provider:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        s.set_primary_for_test(Provider::Codex, dir.path().to_path_buf());
        assert_eq!(s.primary_dir(Provider::Codex).unwrap(), dir.path());
        assert!(s.primary_dir(Provider::Claude).is_err());
    }

    // S-AC-1 S-AC-14: what production protects, read from Termplex's own environment.
    #[test]
    fn system_default_folders_follow_termplex_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| std::ffi::OsString::from(value))
            }
        };
        let home = env(&[("USERPROFILE", r"C:\Users\me"), ("HOME", r"D:\other")]);
        assert_eq!(
            primary_from_env(Provider::Claude, &home).unwrap(),
            Path::new(r"C:\Users\me").join(".claude")
        );
        assert_eq!(
            primary_from_env(Provider::Codex, &home).unwrap(),
            Path::new(r"C:\Users\me").join(".codex")
        );
        let mut all = system_default_paths(&home).unwrap();
        all.sort();
        let mut expected = vec![
            Path::new(r"C:\Users\me").join(".claude"),
            Path::new(r"C:\Users\me").join(".claude.json"),
            Path::new(r"C:\Users\me").join(".codex"),
        ];
        expected.sort();
        assert_eq!(all, expected);
        let moved = env(&[
            ("CLAUDE_CONFIG_DIR", r"E:\claude"),
            ("CODEX_HOME", r"E:\codex"),
            ("HOME", r"C:\Users\me"),
        ]);
        assert_eq!(
            primary_from_env(Provider::Claude, &moved).unwrap(),
            Path::new(r"E:\claude")
        );
        assert_eq!(
            primary_from_env(Provider::Codex, &moved).unwrap(),
            Path::new(r"E:\codex")
        );
        // the moved folders and the usual ones are all protected
        assert_eq!(system_default_paths(&moved).unwrap().len(), 5);
        let empty = env(&[("CLAUDE_CONFIG_DIR", ""), ("USERPROFILE", "")]);
        assert!(primary_from_env(Provider::Claude, &empty).is_err());
        assert!(system_default_paths(&empty).is_err());
    }

    // S-AC-14: System default's folder, a folder inside it or holding it, an odd spelling, a grandchild of the root and a
    // link are never a folder Termplex made; a direct child named `claude-…` / `codex-…` is.
    #[test]
    fn the_primary_folder_is_never_owned() {
        let s = svc();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("data").join("accounts");
        // System default's folders, placed where only they could be mistaken for ours
        let claude_primary = root.join("claude-home").join(".claude");
        let codex_primary = root.join("codex-primary");
        std::fs::create_dir_all(&claude_primary).unwrap();
        std::fs::create_dir_all(&codex_primary).unwrap();
        s.set_primary_for_test(Provider::Claude, claude_primary.clone());
        s.set_primary_for_test(Provider::Codex, codex_primary.clone());
        let refused = |dir: &Path, root: &Path| match s.ensure_owned(dir, root) {
            Err(error) => error.code() == ErrorCode::AccountFolderNotOwned,
            Ok(()) => false,
        };
        // ours: not made yet, or made
        assert!(s.ensure_owned(&root.join("claude-0193ab"), &root).is_ok());
        let made = root.join("codex-1f2e-77");
        std::fs::create_dir_all(&made).unwrap();
        assert!(s.ensure_owned(&made, &root).is_ok());
        // the primary folder itself, named and placed like one of ours
        assert!(refused(&codex_primary, &root));
        // a folder that holds the primary
        assert!(refused(&root.join("claude-home"), &root));
        // a folder inside the primary: a root that sits in it
        let inside = claude_primary.join("accounts");
        assert!(refused(&inside.join("claude-0193ab"), &inside));
        // spelled with `.` or `..`
        assert!(refused(
            &root.join("..").join("accounts").join("claude-x"),
            &root
        ));
        assert!(refused(&root.join(".").join("claude-x"), &root));
        assert!(refused(
            Path::new(&format!("{}\\claude-a\\..\\claude-b", root.display())),
            &root
        ));
        // a grandchild of the root, and names that are not ours
        assert!(refused(&root.join("claude-a").join("claude-b"), &root));
        for name in ["notes", "claude-", "claude-a_b", "codex-a b", "Claude.x"] {
            assert!(refused(&root.join(name), &root), "{name}");
        }
        // a junction under the root that points at the primary
        #[cfg(windows)]
        {
            let link = root.join("claude-link");
            let made = crate::proc::cmd("cmd.exe")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(&link)
                .arg(&claude_primary)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
            assert!(refused(&link, &root));
            // and one that points at another folder under the root
            let other = root.join("codex-link");
            let made = crate::proc::cmd("cmd.exe")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(&other)
                .arg(made_dir(&root))
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
            assert!(refused(&other, &root));
            std::fs::remove_dir(&link).unwrap();
            std::fs::remove_dir(&other).unwrap();
        }
    }

    #[cfg(windows)]
    fn made_dir(root: &Path) -> std::path::PathBuf {
        let dir = root.join("codex-target");
        std::fs::create_dir_all(&dir).unwrap();
        dir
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

    fn managed(provider: Provider, dir: &str) -> Account {
        Account {
            id: dir.into(),
            provider,
            label: dir.into(),
            config_dir: Some(dir.into()),
            is_default: true,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        }
    }

    // S-AC-2: the account's folder is the last word of every agent's environment; a launch setting that names a login
    // folder is refused for a managed account, and applies on System default (the user's own default).
    #[test]
    fn a_launch_setting_never_overrides_a_managed_account() {
        use crate::model::{AgentKind, Settings};
        let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        for (agent, provider, variable) in [
            (AgentKind::Claude, Provider::Claude, "CLAUDE_CONFIG_DIR"),
            (AgentKind::Codex, Provider::Codex, "CODEX_HOME"),
        ] {
            // signed in: its login file is there (S-AC-17), empty, as nothing reads it
            let folder = crate::testing::temp_dir();
            std::fs::write(folder.path().join(login_file(provider)), "").unwrap();
            let dir = folder.path().to_string_lossy().into_owned();
            let account = managed(provider, &dir);
            let mut settings = Settings::default();
            settings.network.proxy_url = Some("http://proxy:8080".into());
            let launch = match agent {
                AgentKind::Claude => &mut settings.agents_launch.claude,
                _ => &mut settings.agents_launch.codex,
            };
            launch.env = vec![pair("KEPT", "1")];
            let env = agent_env(&settings, agent, Some(&account)).unwrap();
            assert_eq!(env.last(), Some(&pair(variable, &dir)), "{env:?}");
            assert!(env.contains(&pair("KEPT", "1")), "{env:?}");
            assert!(
                env.contains(&pair("HTTPS_PROXY", "http://proxy:8080")),
                "{env:?}"
            );
            assert_eq!(
                agent_env(&settings, agent, None).unwrap(),
                crate::sessions::hooks::spawn::launch_env(&settings, agent),
                "System default: the launch settings alone"
            );
            for spelling in [variable.to_owned(), variable.to_ascii_lowercase()] {
                let launch = match agent {
                    AgentKind::Claude => &mut settings.agents_launch.claude,
                    _ => &mut settings.agents_launch.codex,
                };
                launch.env = vec![pair(&spelling, "user-dir")];
                let error = agent_env(&settings, agent, Some(&account)).unwrap_err();
                assert_eq!(error.code(), ErrorCode::AccountEnvOverride, "{error}");
                assert!(error.to_string().contains(variable), "{error}");
                let system = agent_env(&settings, agent, None).unwrap();
                assert!(system.contains(&pair(&spelling, "user-dir")), "{system:?}");
            }
        }
        // an account of the other provider never reaches an agent
        let codex = managed(Provider::Codex, r"D:\codex");
        assert_eq!(
            agent_env(&Settings::default(), AgentKind::Claude, Some(&codex))
                .unwrap_err()
                .code(),
            ErrorCode::AccountProviderMismatch
        );
    }

    #[test]
    fn current_is_the_selection() {
        let s = svc();
        let a = s.add(Provider::Claude, "a", None).unwrap();
        assert!(s.current(Provider::Claude).unwrap().is_none());
        s.select(Provider::Claude, Some(&a.id)).unwrap();
        assert_eq!(s.current(Provider::Claude).unwrap().unwrap().id, a.id);
        assert!(s.current(Provider::Codex).unwrap().is_none());
    }
}
