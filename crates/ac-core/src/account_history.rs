//! Shared history (S-AC-15). Each provider has one history store: System default's folder. The history folders of every
//! account Termplex made are junctions into it, Claude's `history.jsonl` is one file under two names (a hard link), and a
//! Codex account's own `config.toml` points `sqlite_home` at the store. Logins, settings and every other file stay
//! private to the account.
//!
//! The store is the person's own `~/.claude` or `~/.codex`, so nothing in it is ever overwritten, truncated or deleted:
//! - an entry moves in only by a rename that fails when its name is taken there (`move_new`: no replace flag, so a name
//!   taken first, or meanwhile by another process, keeps the store's bytes);
//! - the store's `history.jsonl` is made only when it is missing (`create_new`), and is otherwise opened only to append;
//! - the store's `config.toml`, login files and settings are never opened;
//! - the only things made in the store are its missing history folders, empty, and an empty `history.jsonl`.
//!
//! Removal unlinks every junction first and never walks into one (`unlink_shared`).

use std::path::Path;
#[cfg(windows)]
use std::{collections::HashSet, io::Write};

use crate::{
    accounts::{self, AccountService},
    model::{Account, Provider},
    CoreError, Result,
};

pub const CLAUDE_HISTORY_DIRS: [&str; 9] = [
    "projects",
    "session-env",
    "file-history",
    "shell-snapshots",
    "todos",
    "paste-cache",
    "tasks",
    "plans",
    "transcripts",
];
pub const CODEX_HISTORY_DIRS: [&str; 3] = ["sessions", "archived_sessions", "rollout-migrations"];
pub const CLAUDE_HISTORY_FILE: &str = "history.jsonl";
pub const MERGE_SUFFIX: &str = ".termplex-merge";
/// Ends the one line Termplex writes in a Codex account's own `config.toml`, so that the line is found again.
#[cfg(windows)]
const SQLITE_HOME_MARK: &str = "# termplex: Codex history shared across accounts";
#[cfg(windows)]
const CODEX_CONFIG: &str = "config.toml";
#[cfg(windows)]
const ANOTHER_DRIVE: &str = "the store is on another drive";
/// `IO_REPARSE_TAG_MOUNT_POINT`: a directory junction.
#[cfg(windows)]
const JUNCTION_TAG: u32 = 0xA000_0003;
/// `ERROR_NOT_SAME_DEVICE`.
#[cfg(windows)]
const NOT_SAME_DEVICE: i32 = 17;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShareReport {
    pub linked: Vec<String>,
    pub kept_private: Vec<(String, String)>, // (name, why): another drive, a link failed
    pub conflicts: u32,                      // entries left in <name>.termplex-merge
}

#[cfg(windows)]
impl ShareReport {
    fn keep(&mut self, name: &str, why: impl std::fmt::Display) {
        self.kept_private.push((name.to_owned(), why.to_string()));
    }
}

/// One share at a time in this process: two would move the same entries.
static SHARING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn history_dirs(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &CLAUDE_HISTORY_DIRS,
        Provider::Codex => &CODEX_HISTORY_DIRS,
    }
}

/// `share` works only in a folder `ensure_owned` accepts, with the store as System default's folder: a real folder (not a
/// link) named `claude-…` / `codex-…`, spelled without `.` or `..`, neither inside nor holding the store.
fn refuse_unless_owned(account_dir: &Path, store: &Path) -> Result<()> {
    let root = account_dir.parent().ok_or_else(accounts::not_owned)?;
    accounts::ensure_owned_among(account_dir, root, Ok(vec![store.to_path_buf()]))?;
    match std::fs::symlink_metadata(account_dir) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Ok(()),
        _ => Err(accounts::not_owned()),
    }
}

/// Links an account folder's history into `store` (the provider's primary folder), merging what it holds first.
/// Refuses a folder `ensure_owned` refuses. Creates a missing history folder in the store (an empty folder only).
pub fn share(provider: Provider, account_dir: &Path, store: &Path) -> Result<ShareReport> {
    let _one = SHARING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    refuse_unless_owned(account_dir, store)?;
    #[cfg(windows)]
    {
        let account_dir = &std::path::absolute(account_dir)?;
        let store = &std::path::absolute(store)?;
        let mut report = ShareReport::default();
        for name in history_dirs(provider) {
            share_folder(account_dir, store, name, &mut report);
        }
        match provider {
            Provider::Claude => share_prompt_history(account_dir, store, &mut report),
            // The thread database goes with the conversations: only when every one of their folders is shared.
            Provider::Codex
                if CODEX_HISTORY_DIRS
                    .iter()
                    .all(|name| report.linked.iter().any(|linked| linked == name)) =>
            {
                point_sqlite_home(account_dir, store, &mut report)
            }
            Provider::Codex => report.keep(CODEX_CONFIG, "the history folders are not all shared"),
        }
        Ok(report)
    }
    #[cfg(not(windows))]
    {
        let _ = provider;
        Err(CoreError::coded(
            crate::error::ErrorCode::DirectoryJunctionRequiresWindows,
            "Directory junctions require Windows",
        ))
    }
}

/// `<store>/projects/*/<id>.jsonl` exists (one level, no read of the file): a Claude conversation the store holds. An id
/// that is not a plain name (letters, digits, `-`) finds nothing.
pub fn claude_transcript_exists(store: &Path, id: &str) -> bool {
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let file = format!("{id}.jsonl");
    plain
        && std::fs::read_dir(store.join("projects")).is_ok_and(|projects| {
            projects
                .flatten()
                .any(|project| project.path().join(&file).is_file())
        })
}

/// Whether a launch on `account` (`None`: System default) keeps its conversations in its provider's store: System default
/// is the store, and a managed account is when its history folders are junctions into it (S-AC-15).
fn uses_store(accounts: &AccountService, account: Option<&Account>) -> bool {
    let Some(account) = account else {
        return true;
    };
    account.config_dir.as_deref().is_some_and(|dir| {
        accounts
            .primary_dir(account.provider)
            .is_ok_and(|store| conversations_shared(account.provider, Path::new(dir), &store))
    })
}

/// Every history folder of the account is a junction to the store's: the account sees the store's conversations,
/// whatever became of Claude's `history.jsonl` (the prompt history, which the CLI may rewrite apart from the store's).
fn conversations_shared(provider: Provider, account_dir: &Path, store: &Path) -> bool {
    #[cfg(windows)]
    {
        history_dirs(provider).iter().all(|name| {
            let mine = account_dir.join(name);
            matches!(kind(&mine), Ok(Kind::Junction)) && same_path(&mine, &store.join(name))
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (provider, account_dir, store);
        false
    }
}

/// Whether a launch on `account` sees the conversation of the session's last launch, which was on `before` (an account id;
/// `None`: System default): both keep their conversations in the store (S-AC-16). An account removed since counts as one,
/// since removing an unshared account cleared its sessions' conversations (S-AC-9).
pub(crate) fn launch_shares(
    accounts: &AccountService,
    before: Option<&str>,
    account: Option<&Account>,
) -> bool {
    let before = match before.map(|id| accounts.get(id)) {
        None | Some(Err(CoreError::NotFound(_))) => true,
        Some(Ok(before)) => uses_store(accounts, Some(&before)),
        Some(Err(_)) => false,
    };
    before && uses_store(accounts, account)
}

/// Every history folder of the account is a junction to the store's (and for Claude the file is one hard-linked file).
pub fn is_shared(provider: Provider, account_dir: &Path, store: &Path) -> bool {
    #[cfg(windows)]
    {
        conversations_shared(provider, account_dir, store)
            && (provider != Provider::Claude
                || same_file(
                    &account_dir.join(CLAUDE_HISTORY_FILE),
                    &store.join(CLAUDE_HISTORY_FILE),
                ))
    }
    #[cfg(not(windows))]
    {
        let _ = (provider, account_dir, store);
        false
    }
}

/// Removes every junction under the account folder without walking into one (`git::worktree::unlink_junctions`).
pub fn unlink_shared(account_dir: &Path) -> Result<()> {
    // Walking a link would reach the folder it leads to: only a real folder is walked.
    match std::fs::symlink_metadata(account_dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(CoreError::Invalid(format!(
                "{} is not a folder Termplex made",
                account_dir.display()
            )))
        }
        Ok(_) => {}
    }
    #[cfg(windows)]
    crate::git::worktree::unlink_junctions(account_dir).map_err(|error| {
        CoreError::Invalid(format!(
            "the account's history links could not be removed: {error}"
        ))
    })?;
    Ok(())
}

/// Shares every account folder Termplex made, both providers (S-AC-15). An imported account's folder, and any folder
/// `ensure_owned` refuses, is never linked. No launch starts while it runs. The first failure is returned after every
/// account had its turn.
pub(crate) fn share_accounts(accounts: &AccountService, root: &Path) -> Result<()> {
    let mut first_failure = None;
    let _no_launch = accounts.pause_launches();
    for account in accounts.list()? {
        // The other app's folder: only read (S-AC-13, S-AC-14).
        if account.source.as_deref() == Some("orca") {
            continue;
        }
        let Some(dir) = account.config_dir.as_deref().map(Path::new) else {
            continue;
        };
        if accounts.ensure_owned(dir, root).is_err() || !dir.is_dir() {
            continue;
        }
        match accounts
            .primary_dir(account.provider)
            .and_then(|store| share(account.provider, dir, &store))
        {
            Ok(report) if report.kept_private.is_empty() && report.conflicts == 0 => {}
            Ok(report) => {
                tracing::warn!(account = %account.id, ?report, "history shared in part");
            }
            Err(error) => {
                tracing::warn!(account = %account.id, %error, "history not shared");
                first_failure.get_or_insert(error);
            }
        }
    }
    first_failure.map_or(Ok(()), Err)
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Missing,
    Folder,
    File,
    Junction,
    /// A symbolic link or another name-surrogate point: never followed, never shared.
    OtherLink,
}

/// What `path` itself is; a link is never followed.
#[cfg(windows)]
fn kind(path: &Path) -> std::io::Result<Kind> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Kind::Missing),
        Err(error) => Err(error),
        Ok(meta) if meta.file_type().is_symlink() => Ok(
            if crate::git::worktree::reparse_tag(path)? == JUNCTION_TAG {
                Kind::Junction
            } else {
                Kind::OtherLink
            },
        ),
        Ok(meta) if meta.is_dir() => Ok(Kind::Folder),
        Ok(_) => Ok(Kind::File),
    }
}

/// Both paths lead to the same folder or file once resolved.
#[cfg(windows)]
fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => false,
    }
}

/// The volume and file index of `path` (its target when `follow`), read through a handle that asks for attributes only.
#[cfg(windows)]
fn file_id(path: &Path, follow: bool) -> std::io::Result<(u32, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    };
    let flags = if follow {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT
    };
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(flags)
        .open(path)?;
    // SAFETY: BY_HANDLE_FILE_INFORMATION is plain data, for which all zero bytes are a valid value.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is live for the call, and `info` is a BY_HANDLE_FILE_INFORMATION it may write.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((
        info.dwVolumeSerialNumber,
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}

/// One file under two names (a hard link), neither of them a link.
#[cfg(windows)]
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((kind(a), kind(b)), (Ok(Kind::File), Ok(Kind::File)))
        && matches!((file_id(a, false), file_id(b, false)), (Ok(a), Ok(b)) if a == b)
}

#[cfg(windows)]
fn same_volume(a: &Path, b: &Path) -> std::io::Result<bool> {
    Ok(file_id(a, true)?.0 == file_id(b, true)?.0)
}

/// Moves `from` to `to`, a file or a folder, and fails when `to` exists. One call, with no replace flag: the name is
/// checked and taken in the same step, so a file another process makes at `to` meanwhile is never replaced. No copy
/// flag either, so nothing is copied to another drive.
#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both are NUL-terminated UTF-16 paths that live for the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// `path` as a NUL-terminated wide string, absolute, in the `\\?\` spelling when it is long.
#[cfg(windows)]
fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    // `absolute` resolves `.`, `..` and `/`, which the `\\?\` spelling would take literally.
    let full = std::path::absolute(path)?;
    let mut text: Vec<u16> = full.as_os_str().encode_wide().collect();
    let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
    if text.len() >= 248 && !text.starts_with(&verbatim) {
        let unc: Vec<u16> = r"\\".encode_utf16().collect();
        text = if text.starts_with(&unc) {
            r"\\?\UNC\"
                .encode_utf16()
                .chain(text[2..].iter().copied())
                .collect()
        } else {
            verbatim.into_iter().chain(text).collect()
        };
    }
    text.push(0);
    Ok(text)
}

/// A junction at `link` to the store's folder `target`, checked once made.
#[cfg(windows)]
fn make_junction(target: &Path, link: &Path) -> std::result::Result<(), String> {
    // cmd expands `%NAME%` even inside quotes, so such a path could name another folder.
    if [target, link]
        .iter()
        .any(|path| path.as_os_str().to_string_lossy().contains('%'))
    {
        return Err("a path holds %".into());
    }
    crate::sessions::hooks::worktree::directory_junction(target, link)
        .map_err(|error| error.to_string())?;
    if matches!(kind(link), Ok(Kind::Junction)) && same_path(link, target) {
        return Ok(());
    }
    if matches!(kind(link), Ok(Kind::Junction)) {
        // our own link, to the wrong place: only the link goes
        let _ = std::fs::remove_dir(link);
    }
    Err("the link does not lead to the store".into())
}

/// `<name>.termplex-merge` and `<name>.<n>.termplex-merge` folders of the account: what waits to move into the store.
#[cfg(windows)]
fn waiting_folders(account: &Path, name: &str) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(account) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            let file_name = entry.file_name();
            let Some(rest) = file_name
                .to_str()
                .and_then(|text| text.strip_prefix(name))
                .and_then(|text| text.strip_suffix(MERGE_SUFFIX))
            else {
                return false;
            };
            rest.is_empty()
                || rest
                    .strip_prefix('.')
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|entry| entry.path())
        .filter(|path| matches!(kind(path), Ok(Kind::Folder)))
        .collect();
    found.sort();
    found
}

/// Moves the account's own folder `mine` aside under the first free waiting name.
#[cfg(windows)]
fn set_aside(account: &Path, name: &str, mine: &Path) -> std::io::Result<std::path::PathBuf> {
    for n in 1..100 {
        let waiting = account.join(if n == 1 {
            format!("{name}{MERGE_SUFFIX}")
        } else {
            format!("{name}.{n}{MERGE_SUFFIX}")
        });
        if !matches!(kind(&waiting), Ok(Kind::Missing)) {
            continue;
        }
        match move_new(mine, &waiting) {
            Ok(()) => return Ok(waiting),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::other("no free waiting name"))
}

/// The link could not be made: the folder that was set aside goes back.
#[cfg(windows)]
fn put_back(waiting: &Path, mine: &Path) {
    match kind(mine) {
        Ok(Kind::Missing) => {
            let _ = move_new(waiting, mine);
        }
        // Something made the folder meanwhile (a CLI starting): the entries go back where their names are free.
        Ok(Kind::Folder) => {
            merge_into(waiting, mine);
        }
        _ => {}
    }
}

/// Moves each entry of `from` into `to` where its name is free there. A folder on both sides is merged entry by entry;
/// anything else whose name `to` has stays in `from`. `from` goes when it is left empty. Nothing in `to` is replaced or
/// removed. Answers the number of entries left in `from`.
#[cfg(windows)]
fn merge_into(from: &Path, to: &Path) -> u32 {
    let Ok(entries) = std::fs::read_dir(from) else {
        return 1;
    };
    let mut left = 0;
    for entry in entries {
        let Ok(entry) = entry else {
            left += 1;
            continue;
        };
        let source = entry.path();
        let target = to.join(entry.file_name());
        left += match (kind(&source), kind(&target)) {
            (Ok(_), Ok(Kind::Missing)) => match move_new(&source, &target) {
                Ok(()) => 0,
                // Taken meanwhile: two folders still merge, anything else waits.
                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists
                        && matches!(
                            (kind(&source), kind(&target)),
                            (Ok(Kind::Folder), Ok(Kind::Folder))
                        ) =>
                {
                    merge_into(&source, &target)
                }
                Err(_) => 1,
            },
            (Ok(Kind::Folder), Ok(Kind::Folder)) => merge_into(&source, &target),
            _ => 1,
        };
    }
    // `remove_dir` removes only an empty folder.
    let _ = std::fs::remove_dir(from);
    left
}

/// One history folder: the account's own folder waits aside, a junction to the store's takes its name, then its entries
/// move into the store. The link is made before anything moves, so that a link that cannot be made puts the folder back
/// whole.
#[cfg(windows)]
fn share_folder(account: &Path, store: &Path, name: &str, report: &mut ShareReport) {
    let mine = account.join(name);
    let shared = store.join(name);
    // Only a missing history folder is made in the store, empty. One that is there, or a file, is left as it is.
    if let Err(error) = std::fs::create_dir_all(&shared) {
        return report.keep(name, error);
    }
    match same_volume(account, &shared) {
        Ok(true) => {}
        Ok(false) => return report.keep(name, ANOTHER_DRIVE),
        Err(error) => return report.keep(name, error),
    }
    let mut aside = None;
    let linked = match kind(&mine) {
        Ok(Kind::Missing) => false,
        Ok(Kind::Junction) if same_path(&mine, &shared) => true,
        Ok(Kind::Junction | Kind::OtherLink) => {
            return report.keep(name, "a link to another folder")
        }
        Ok(Kind::File) => return report.keep(name, "a file, not a folder"),
        Ok(Kind::Folder) => match set_aside(account, name, &mine) {
            Ok(waiting) => {
                aside = Some(waiting);
                false
            }
            Err(error) => return report.keep(name, format!("it cannot be moved: {error}")),
        },
        Err(error) => return report.keep(name, error),
    };
    if !linked {
        if let Err(error) = make_junction(&shared, &mine) {
            if let Some(waiting) = &aside {
                put_back(waiting, &mine);
            }
            return report.keep(name, format!("the link could not be made: {error}"));
        }
    }
    for waiting in waiting_folders(account, name) {
        report.conflicts += merge_into(&waiting, &shared);
    }
    report.linked.push(name.to_owned());
}

/// `history.jsonl` (Claude): the account's lines are appended to the store's file once, and the account's file becomes a
/// hard link to it.
#[cfg(windows)]
fn share_prompt_history(account: &Path, store: &Path, report: &mut ShareReport) {
    let name = CLAUDE_HISTORY_FILE;
    let mine = account.join(name);
    let shared = store.join(name);
    let waiting = account.join(format!("{name}{MERGE_SUFFIX}"));
    // Made only when it is missing, empty, so that there is a file to link to; one that is there is never opened here.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&shared)
    {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return report.keep(name, error),
    }
    if !matches!(kind(&shared), Ok(Kind::File)) {
        return report.keep(name, "the store's history.jsonl is not a file");
    }
    match same_volume(account, &shared) {
        Ok(true) => {}
        Ok(false) => return report.keep(name, ANOTHER_DRIVE),
        Err(error) => return report.keep(name, error),
    }
    // Lines an earlier share set aside, and could not add then, join the store first.
    if matches!(kind(&waiting), Ok(Kind::File)) {
        match append_new_lines(&waiting, &shared) {
            Ok(()) => {
                let _ = std::fs::remove_file(&waiting);
            }
            Err(error) => return report.keep(name, error),
        }
    }
    match kind(&mine) {
        Ok(Kind::Missing) => {}
        Ok(Kind::File) if same_file(&mine, &shared) => {
            report.linked.push(name.to_owned());
            return;
        }
        // The account's own file, or one the CLI split off by writing a new file: it waits aside while the link is made.
        Ok(Kind::File) => {
            if let Err(error) = move_new(&mine, &waiting) {
                return report.keep(name, format!("it cannot be moved: {error}"));
            }
        }
        Ok(_) => return report.keep(name, "not a file"),
        Err(error) => return report.keep(name, error),
    }
    // `hard_link` fails when `mine` exists: it never replaces a file.
    if let Err(error) = std::fs::hard_link(&shared, &mine) {
        if matches!(kind(&waiting), Ok(Kind::File)) && matches!(kind(&mine), Ok(Kind::Missing)) {
            let _ = move_new(&waiting, &mine);
        }
        return if error.raw_os_error() == Some(NOT_SAME_DEVICE) {
            report.keep(name, ANOTHER_DRIVE)
        } else {
            report.keep(name, format!("the link could not be made: {error}"))
        };
    }
    if matches!(kind(&waiting), Ok(Kind::File)) {
        match append_new_lines(&waiting, &shared) {
            // Every line is in the store: the account's old copy goes.
            Ok(()) => {
                let _ = std::fs::remove_file(&waiting);
            }
            // It waits for the next share; the link stands.
            Err(error) => report.keep(&format!("{name}{MERGE_SUFFIX}"), error),
        }
    }
    report.linked.push(name.to_owned());
}

#[cfg(windows)]
fn without_cr(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// Appends to `to` the lines of `from` that `to` does not have yet, in their order. `to` is opened only to append: it is
/// never made, truncated or rewritten, so its own lines stay byte for byte.
#[cfg(windows)]
fn append_new_lines(from: &Path, to: &Path) -> std::io::Result<()> {
    let ours = std::fs::read(to)?;
    let theirs = std::fs::read(from)?;
    let mut known: HashSet<&[u8]> = ours.split(|b| *b == b'\n').map(without_cr).collect();
    let mut added = Vec::new();
    for line in theirs.split(|b| *b == b'\n').map(without_cr) {
        if !line.is_empty() && known.insert(line) {
            added.extend_from_slice(line);
            added.push(b'\n');
        }
    }
    if added.is_empty() {
        return Ok(());
    }
    if !ours.is_empty() && !ours.ends_with(b"\n") {
        added.insert(0, b'\n');
    }
    let mut file = std::fs::OpenOptions::new().append(true).open(to)?;
    file.write_all(&added)?;
    // on disk before the account's copy goes
    file.sync_all()
}

/// `text` as a TOML basic string: quoted, with `\`, `"` and control characters escaped.
#[cfg(windows)]
fn toml_basic_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_ascii_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A line Termplex wrote (marked), whatever store it named.
#[cfg(windows)]
fn is_marked(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("sqlite_home") && line.ends_with(SQLITE_HOME_MARK)
}

/// Whether the config sets its own top-level `sqlite_home` (before its first table).
#[cfg(windows)]
fn sets_sqlite_home(config: &str) -> bool {
    for line in config.lines() {
        let line = line.trim_start();
        if line.starts_with('[') {
            return false;
        }
        if ["sqlite_home", "\"sqlite_home\"", "'sqlite_home'"]
            .iter()
            .any(|key| {
                line.strip_prefix(key)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
            })
        {
            return true;
        }
    }
    false
}

/// The config with `line` first and no other marked line; `None` when the config sets its own `sqlite_home`.
#[cfg(windows)]
fn with_sqlite_home(current: &str, line: &str) -> Option<String> {
    let rest: String = current
        .split_inclusive('\n')
        .filter(|old| !is_marked(old))
        .collect();
    (!sets_sqlite_home(&rest)).then(|| format!("{line}\n{rest}"))
}

/// The account's own `config.toml`, as it is: `""` when there is none, `Err` when it is not a plain file.
#[cfg(windows)]
fn read_config(path: &Path) -> std::result::Result<String, String> {
    match kind(path) {
        Ok(Kind::Missing) => Ok(String::new()),
        Ok(Kind::File) => std::fs::read_to_string(path).map_err(|error| error.to_string()),
        Ok(_) => Err("config.toml is not a file".into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Codex: the account's own `config.toml` gets one marked first line, `sqlite_home = "<store>"`, and is replaced whole
/// (a new file, then a rename over the account's own one). The store's `config.toml` is never opened.
#[cfg(windows)]
fn point_sqlite_home(account: &Path, store: &Path, report: &mut ShareReport) {
    let config = account.join(CODEX_CONFIG);
    let Some(store_text) = store.to_str() else {
        return report.keep(CODEX_CONFIG, "the store's path is not text");
    };
    let line = format!(
        "sqlite_home = {} {SQLITE_HOME_MARK}",
        toml_basic_string(store_text)
    );
    for _ in 0..5 {
        let current = match read_config(&config) {
            Ok(current) => current,
            Err(why) => return report.keep(CODEX_CONFIG, why),
        };
        let Some(next) = with_sqlite_home(&current, &line) else {
            return report.keep(CODEX_CONFIG, "it sets its own sqlite_home");
        };
        if next == current {
            return;
        }
        let temp = account.join(format!(
            "{CODEX_CONFIG}.{}.termplex-tmp",
            crate::ids::new_id()
        ));
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .and_then(|mut file| {
                file.write_all(next.as_bytes())?;
                file.sync_all()
            });
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temp);
            return report.keep(CODEX_CONFIG, error);
        }
        // A Codex that wrote meanwhile wins: the line then goes on its content.
        if read_config(&config).as_deref() == Ok(current.as_str()) {
            // The account's own file, replaced on purpose; `refuse_unless_owned` put the account outside the store.
            match std::fs::rename(&temp, &config) {
                Ok(()) => return,
                Err(error) => {
                    let _ = std::fs::remove_file(&temp);
                    return report.keep(CODEX_CONFIG, error);
                }
            }
        }
        let _ = std::fs::remove_file(&temp);
    }
    report.keep(CODEX_CONFIG, "config.toml kept changing")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn toml_line_escapes_and_replaces_only_its_own_line() {
        assert_eq!(
            toml_basic_string("C:\\Users\\a \"b\"\u{1}"),
            "\"C:\\\\Users\\\\a \\\"b\\\"\\u0001\""
        );
        let line = format!("sqlite_home = \"D:\\\\new\" {SQLITE_HOME_MARK}");
        let old = format!(
            "sqlite_home = \"D:\\\\old\" {SQLITE_HOME_MARK}\r\nmodel = \"o3\"\r\n[a]\r\nx = 1\r\n"
        );
        assert_eq!(
            with_sqlite_home(&old, &line).unwrap(),
            format!("{line}\nmodel = \"o3\"\r\n[a]\r\nx = 1\r\n")
        );
        assert_eq!(with_sqlite_home("", &line).unwrap(), format!("{line}\n"));
        // the person's own key wins, at the top level only
        assert!(with_sqlite_home("'sqlite_home' = 'x'\n", &line).is_none());
        assert!(with_sqlite_home("[t]\nsqlite_home = 'x'\n", &line).is_some());
    }

    #[test]
    fn new_lines_are_appended_once_and_the_old_ones_stay() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        std::fs::write(&to, b"s1\r\ns2").unwrap();
        std::fs::write(&from, b"a1\ns2\na1\n\na2").unwrap();
        append_new_lines(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"s1\r\ns2\na1\na2\n");
        append_new_lines(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"s1\r\ns2\na1\na2\n");
    }

    #[test]
    fn a_move_never_replaces_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        std::fs::write(&from, "mine").unwrap();
        std::fs::write(&to, "theirs").unwrap();
        let error = move_new(&from, &to).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "theirs");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "mine");
        // a folder onto a folder, empty or not, is refused too
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(a.join("x")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert!(move_new(&a, &b).is_err());
        assert!(a.join("x").is_dir() && b.is_dir() && !b.join("x").exists());
        // and a free name is taken
        move_new(&from, &dir.path().join("free")).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("free")).unwrap(),
            "mine"
        );
    }
}
