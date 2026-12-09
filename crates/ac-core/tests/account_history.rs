//! Shared history (S-AC-15): the history folders of every account Termplex made are junctions into System default's
//! folder, the store. In these tests the store is always a temp folder the test names (`Core::open_with_primaries`, or
//! `share` called with it), never the real `~/.claude` or `~/.codex`.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ac_core::account_history::{
    is_shared, share, CLAUDE_HISTORY_DIRS, CLAUDE_HISTORY_FILE, CODEX_HISTORY_DIRS, MERGE_SUFFIX,
};
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, Provider, SessionMode,
};
use ac_core::testing::{temp_dir, TestDir};
use ac_core::Core;

/// `IO_REPARSE_TAG_MOUNT_POINT`: a directory junction.
const JUNCTION_TAG: u32 = 0xA000_0003;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn history_dirs(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &CLAUDE_HISTORY_DIRS,
        Provider::Codex => &CODEX_HISTORY_DIRS,
    }
}

fn login_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
    }
}

fn prefix(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

/// The reparse tag of `path` itself (the link, never its target), or `None` for a path that is not a reparse point.
fn reparse_tag(path: &Path) -> Option<u32> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileAttributeTagInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_TAG_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let attributes = std::fs::symlink_metadata(path).ok()?.file_attributes();
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .unwrap();
    let mut info = FILE_ATTRIBUTE_TAG_INFO {
        FileAttributes: 0,
        ReparseTag: 0,
    };
    // SAFETY: the handle is live for the call, and `info` is a FILE_ATTRIBUTE_TAG_INFO of the size passed.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    assert_ne!(ok, 0, "{}", path.display());
    Some(info.ReparseTag)
}

/// A junction (by its reparse tag) that resolves to `target`.
fn is_junction_to(link: &Path, target: &Path) -> bool {
    reparse_tag(link) == Some(JUNCTION_TAG)
        && link.canonicalize().ok() == Some(target.canonicalize().unwrap())
}

/// A regular file or folder: no reparse point at all.
fn is_plain(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok() && reparse_tag(path).is_none()
}

type Stamp = (PathBuf, u64, SystemTime, Vec<u8>);

/// Every file under `dir`, links not followed: path, size, modification time and bytes (test data only).
fn files(dir: &Path) -> Vec<Stamp> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let meta = std::fs::symlink_metadata(&path).unwrap();
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            out.extend(files(&path));
        } else {
            out.push((
                path.clone(),
                meta.len(),
                meta.modified().unwrap(),
                std::fs::read(&path).unwrap(),
            ));
        }
    }
    out.sort();
    out
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A store (System default's folder) holding a stand-in login of its own, and an account folder Termplex made under
/// `<data>/accounts`, holding a login, settings and other private files.
struct Layout {
    _dir: TestDir,
    store: PathBuf,
    account: PathBuf,
}

fn layout(provider: Provider) -> Layout {
    let dir = temp_dir();
    let store = dir.path().join(format!("primary-{}", prefix(provider)));
    write(&store.join(login_name(provider)), "System default's login");
    let account = dir
        .path()
        .join("data")
        .join("accounts")
        .join(format!("{}-0193ab", prefix(provider)));
    write(&account.join(login_name(provider)), "the account's login");
    write(&account.join("settings.json"), "{\"theme\":\"dark\"}");
    Layout {
        _dir: dir,
        store,
        account,
    }
}

fn core_with_primaries(dir: &Path) -> (Core, PathBuf, PathBuf) {
    let claude = dir.join("primary-claude");
    let codex = dir.join("primary-codex");
    for store in [&claude, &codex] {
        std::fs::create_dir_all(store).unwrap();
    }
    write(&claude.join(".credentials.json"), "System default's login");
    write(&codex.join("auth.json"), "System default's login");
    let core = Core::open_with_primaries(
        &dir.join("data"),
        RecordingSink::new(),
        &[
            (Provider::Claude, claude.clone()),
            (Provider::Codex, codex.clone()),
        ],
    )
    .unwrap();
    (core, claude, codex)
}

// S-AC-15: after `share`, each history folder is a junction into the store, and the login, the settings and every other
// file stay private, regular files inside the account's folder.
#[test]
fn sharing_links_every_history_folder_and_keeps_logins_private() {
    for provider in [Provider::Claude, Provider::Codex] {
        let l = layout(provider);
        let first = history_dirs(provider)[0];
        // history the account already had moves into the store
        write(
            &l.account.join(first).join("p").join("conv.jsonl"),
            "a conversation",
        );
        // private folders and files that are never linked
        let private: &[&str] = match provider {
            Provider::Claude => &["sessions", "plugins"],
            Provider::Codex => &["log", "tmp", ".tmp", ".sandbox", "secrets"],
        };
        for name in private {
            write(&l.account.join(name).join("x"), "private");
        }
        if provider == Provider::Claude {
            write(&l.account.join(".claude.json"), "{\"userID\":\"a\"}");
            write(
                &l.account.join(CLAUDE_HISTORY_FILE),
                "{\"display\":\"a1\"}\n",
            );
        }
        let report = share(provider, &l.account, &l.store).unwrap();
        assert!(
            report.kept_private.is_empty(),
            "{provider:?}: {:?}",
            report.kept_private
        );
        assert_eq!(report.conflicts, 0, "{provider:?}");
        for name in history_dirs(provider) {
            assert!(
                report.linked.iter().any(|linked| linked == name),
                "{provider:?}: {name} not reported linked"
            );
            assert!(
                is_junction_to(&l.account.join(name), &l.store.join(name)),
                "{provider:?}: {name} is not a junction into the store"
            );
        }
        assert_eq!(
            std::fs::read_to_string(l.store.join(first).join("p").join("conv.jsonl")).unwrap(),
            "a conversation",
            "{provider:?}: the account's history did not move into the store"
        );
        assert!(
            !l.account.join(format!("{first}{MERGE_SUFFIX}")).exists(),
            "{provider:?}: an empty merge folder is left"
        );
        // logins and settings stay private: regular files, with their own bytes
        for (name, text) in [
            (login_name(provider), "the account's login"),
            ("settings.json", "{\"theme\":\"dark\"}"),
        ] {
            let path = l.account.join(name);
            assert!(is_plain(&path), "{provider:?}: {name} is a link");
            assert!(std::fs::metadata(&path).unwrap().is_file());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(
            std::fs::read_to_string(l.store.join(login_name(provider))).unwrap(),
            "System default's login",
            "{provider:?}: the store's login changed"
        );
        assert!(!l.store.join("settings.json").exists());
        for name in private {
            assert!(
                is_plain(&l.account.join(name)),
                "{provider:?}: {name} was linked"
            );
            assert!(
                !l.store.join(name).exists(),
                "{provider:?}: {name} reached the store"
            );
        }
        if provider == Provider::Claude {
            assert!(is_plain(&l.account.join(".claude.json")));
            assert!(!l.store.join(".claude.json").exists());
            // one file under two names: a line written through the account's name is in the store's
            let history = l.account.join(CLAUDE_HISTORY_FILE);
            assert!(is_plain(&history), "history.jsonl must be a hard link");
            assert!(report.linked.iter().any(|name| name == CLAUDE_HISTORY_FILE));
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&history)
                .unwrap()
                .write_all(b"{\"display\":\"a2\"}\n")
                .unwrap();
            assert_eq!(
                std::fs::read_to_string(l.store.join(CLAUDE_HISTORY_FILE)).unwrap(),
                "{\"display\":\"a1\"}\n{\"display\":\"a2\"}\n"
            );
        }
        assert!(is_shared(provider, &l.account, &l.store), "{provider:?}");
        // a second share changes nothing and still reports every folder
        let again = share(provider, &l.account, &l.store).unwrap();
        assert_eq!(again.linked, report.linked, "{provider:?}");
        assert!(again.kept_private.is_empty() && again.conflicts == 0);
    }
}

// S-AC-15: a name already in the store keeps the store's bytes; the account's copy waits in `<name>.termplex-merge`.
// The store's own `history.jsonl` lines stay byte for byte, and only the account's new lines are appended.
#[test]
fn merging_never_overwrites_the_store() {
    for provider in [Provider::Claude, Provider::Codex] {
        let l = layout(provider);
        let name = history_dirs(provider)[0];
        let store_dir = l.store.join(name);
        let account_dir = l.account.join(name);
        write(&store_dir.join("p").join("same.jsonl"), "the store's bytes");
        write(&store_dir.join("kept.jsonl"), "only in the store");
        write(
            &account_dir.join("p").join("same.jsonl"),
            "the account's bytes",
        );
        write(
            &account_dir.join("p").join("mine.jsonl"),
            "only in the account",
        );
        write(&account_dir.join("q").join("new.jsonl"), "a new folder");
        // a file in the account where the store has a folder, and a folder where the store has a file
        write(&store_dir.join("r").join("x"), "store folder");
        write(&account_dir.join("r"), "account file");
        write(&store_dir.join("s"), "store file");
        write(&account_dir.join("s").join("y"), "account folder");
        let original_history = "{\"display\":\"s1\"}\n{\"display\":\"s2\"}\n";
        if provider == Provider::Claude {
            write(&l.store.join(CLAUDE_HISTORY_FILE), original_history);
            write(
                &l.account.join(CLAUDE_HISTORY_FILE),
                "{\"display\":\"a1\"}\n{\"display\":\"s2\"}\n",
            );
        }
        let before: Vec<Stamp> = files(&l.store)
            .into_iter()
            .filter(|(path, ..)| !path.ends_with(CLAUDE_HISTORY_FILE))
            .collect();
        let report = share(provider, &l.account, &l.store).unwrap();
        assert_eq!(report.conflicts, 3, "{provider:?}: {report:?}");
        assert!(is_junction_to(&account_dir, &store_dir), "{provider:?}");
        // every file the store had keeps its bytes and time
        for (path, len, modified, bytes) in &before {
            let meta = std::fs::metadata(path).unwrap();
            assert_eq!(
                (
                    meta.len(),
                    meta.modified().unwrap(),
                    std::fs::read(path).unwrap()
                ),
                (*len, *modified, bytes.clone()),
                "{provider:?}: {} changed",
                path.display()
            );
        }
        // what was free moved in, what was taken waits in the merge folder
        assert_eq!(
            std::fs::read_to_string(store_dir.join("p").join("mine.jsonl")).unwrap(),
            "only in the account"
        );
        assert_eq!(
            std::fs::read_to_string(store_dir.join("q").join("new.jsonl")).unwrap(),
            "a new folder"
        );
        let waiting = l.account.join(format!("{name}{MERGE_SUFFIX}"));
        assert_eq!(
            std::fs::read_to_string(waiting.join("p").join("same.jsonl")).unwrap(),
            "the account's bytes"
        );
        assert_eq!(
            std::fs::read_to_string(waiting.join("r")).unwrap(),
            "account file"
        );
        assert_eq!(
            std::fs::read_to_string(waiting.join("s").join("y")).unwrap(),
            "account folder"
        );
        assert!(!waiting.join("p").join("mine.jsonl").exists());
        if provider == Provider::Claude {
            let after = std::fs::read_to_string(l.store.join(CLAUDE_HISTORY_FILE)).unwrap();
            assert!(
                after.starts_with(original_history),
                "the store's history lines changed: {after:?}"
            );
            assert_eq!(&after[original_history.len()..], "{\"display\":\"a1\"}\n");
        }
        // sharing again keeps waiting, and still never writes over the store
        let again = share(provider, &l.account, &l.store).unwrap();
        assert_eq!(again.conflicts, 3, "{provider:?}");
        assert_eq!(
            std::fs::read_to_string(store_dir.join("p").join("same.jsonl")).unwrap(),
            "the store's bytes"
        );
        if provider == Provider::Claude {
            assert_eq!(
                std::fs::read_to_string(l.store.join(CLAUDE_HISTORY_FILE)).unwrap(),
                format!("{original_history}{{\"display\":\"a1\"}}\n")
            );
        }
    }
}

// S-AC-9 S-AC-15: removing an account unlinks its history first. Files written through its junctions stay in the store,
// the store keeps every history folder, and the account's folder is gone. A session whose conversation was in the
// shared store keeps its resume reference.
#[test]
fn removing_an_account_leaves_the_shared_history_intact() {
    let dir = temp_dir();
    let (core, claude_store, codex_store) = core_with_primaries(dir.path());
    let root = dir.path().join("data").join("accounts");
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: project_dir.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    for (provider, store) in [
        (Provider::Claude, &claude_store),
        (Provider::Codex, &codex_store),
    ] {
        let account = core.accounts.add_isolated(provider, "a", &root).unwrap();
        core.accounts.select(provider, Some(&account.id)).unwrap();
        let folder = PathBuf::from(account.config_dir.clone().unwrap());
        write(&folder.join(login_name(provider)), "the account's login");
        core.share_account_history().unwrap();
        let name = history_dirs(provider)[0];
        assert!(is_junction_to(&folder.join(name), &store.join(name)));
        // written by the account's CLI, through its junction
        write(
            &folder.join(name).join("p").join("conv.jsonl"),
            "a conversation",
        );
        if provider == Provider::Claude {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(folder.join(CLAUDE_HISTORY_FILE))
                .unwrap()
                .write_all(b"{\"display\":\"typed\"}\n")
                .unwrap();
        }
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id.clone(),
                agent: match provider {
                    Provider::Claude => AgentKind::Claude,
                    Provider::Codex => AgentKind::Codex,
                },
                mode: SessionMode::Chat,
                account_id: Some(account.id.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            core.sessions
                .get(&session.id)
                .unwrap()
                .account_id
                .as_deref(),
            Some(account.id.as_str())
        );
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET agent_ref = 'conv-1' WHERE id = ?1",
                [&session.id],
            )
            .unwrap();
        core.remove_account(&account.id).unwrap();
        assert!(
            std::fs::symlink_metadata(&folder).is_err(),
            "{provider:?}: the account's folder is left"
        );
        assert_eq!(
            std::fs::read_to_string(store.join(name).join("p").join("conv.jsonl")).unwrap(),
            "a conversation",
            "{provider:?}: the shared history was deleted"
        );
        for name in history_dirs(provider) {
            assert!(
                is_plain(&store.join(name)) && store.join(name).is_dir(),
                "{provider:?}: {name}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(store.join(login_name(provider))).unwrap(),
            "System default's login"
        );
        if provider == Provider::Claude {
            assert_eq!(
                std::fs::read_to_string(store.join(CLAUDE_HISTORY_FILE)).unwrap(),
                "{\"display\":\"typed\"}\n"
            );
        }
        assert_eq!(
            core.sessions.agent_ref(&session.id).unwrap().as_deref(),
            Some("conv-1"),
            "{provider:?}: a conversation in the shared store lost its resume reference"
        );
    }
    drop(core);
}

// S-AC-9: when a junction cannot be unlinked (held open here), nothing is deleted: the account, its folder, its login
// and the store all stay, with the "Couldn't delete" message.
#[test]
fn a_failed_unlink_deletes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp_dir();
    let (core, store, _) = core_with_primaries(dir.path());
    let root = dir.path().join("data").join("accounts");
    let account = core
        .accounts
        .add_isolated(Provider::Claude, "a", &root)
        .unwrap();
    let folder = PathBuf::from(account.config_dir.clone().unwrap());
    write(&folder.join(".credentials.json"), "the account's login");
    write(&folder.join("settings.json"), "{}");
    core.share_account_history().unwrap();
    write(
        &folder.join("projects").join("p").join("conv.jsonl"),
        "a conversation",
    );
    let store_before = files(&store);
    // the junction itself, opened for reading without FILE_SHARE_DELETE: it cannot be removed while this is open (an
    // open for attributes only would not count)
    let held = std::fs::OpenOptions::new()
        .access_mode(0x1 | 0x80) // FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES
        .share_mode(0x1 | 0x2) // FILE_SHARE_READ | FILE_SHARE_WRITE
        .custom_flags(0x0200_0000 | 0x0020_0000) // FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT
        .open(folder.join("projects"))
        .unwrap();
    let error = core.remove_account(&account.id).unwrap_err().to_string();
    assert!(error.contains("Couldn't delete"), "{error}");
    assert!(
        core.accounts.get(&account.id).is_ok(),
        "the account was removed"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join(".credentials.json")).unwrap(),
        "the account's login",
        "the login was deleted"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("settings.json")).unwrap(),
        "{}"
    );
    assert_eq!(files(&store), store_before, "the store changed");
    drop(held);
    core.remove_account(&account.id).unwrap();
    assert!(std::fs::symlink_metadata(&folder).is_err());
    assert_eq!(files(&store), store_before, "the store changed");
    drop(core);
}

/// The first line `share` gives a Codex account's own `config.toml`.
fn sqlite_line(store: &Path) -> String {
    let escaped = store
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!("sqlite_home = \"{escaped}\" # termplex: Codex history shared across accounts")
}

// S-AC-15: the account's own config.toml gets one marked `sqlite_home` line, first, and keeps the rest; the store's
// config.toml keeps its bytes. A config that sets its own `sqlite_home` is left as it is.
#[test]
fn codex_sqlite_home_is_written_only_in_the_account_config() {
    let l = layout(Provider::Codex);
    write(&l.store.join("config.toml"), "model = \"o3\"\n");
    let store_config = files(&l.store);
    let own = "[projects.'D:\\src']\ntrust_level = \"trusted\"\n";
    write(&l.account.join("config.toml"), own);
    for _ in 0..2 {
        share(Provider::Codex, &l.account, &l.store).unwrap();
        let text = std::fs::read_to_string(l.account.join("config.toml")).unwrap();
        assert_eq!(text, format!("{}\n{own}", sqlite_line(&l.store)));
        assert_eq!(
            files(&l.store),
            store_config,
            "the store's config.toml changed"
        );
    }
    // nothing else is left in the account's folder: no temp file
    let mut names: Vec<_> = std::fs::read_dir(&l.account)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = ["auth.json", "config.toml", "settings.json"]
        .iter()
        .chain(CODEX_HISTORY_DIRS.iter())
        .map(|name| name.to_string())
        .collect();
    expected.sort();
    assert_eq!(names, expected);
    // an account without a config.toml gets one holding only the line
    let fresh = layout(Provider::Codex);
    share(Provider::Codex, &fresh.account, &fresh.store).unwrap();
    assert_eq!(
        std::fs::read_to_string(fresh.account.join("config.toml")).unwrap(),
        format!("{}\n", sqlite_line(&fresh.store))
    );
    assert!(!fresh.store.join("config.toml").exists());
    // a config with its own sqlite_home is not written
    let theirs = layout(Provider::Codex);
    let text = "sqlite_home = \"D:\\\\mine\"\nmodel = \"o3\"\n";
    write(&theirs.account.join("config.toml"), text);
    let report = share(Provider::Codex, &theirs.account, &theirs.store).unwrap();
    assert_eq!(
        std::fs::read_to_string(theirs.account.join("config.toml")).unwrap(),
        text
    );
    assert!(report
        .kept_private
        .iter()
        .any(|(name, _)| name == "config.toml"));
}

// S-AC-15 S-AC-14: an imported account's folder is never linked, wherever it is, and `share` refuses every folder
// that is not Termplex's.
#[test]
fn an_imported_account_folder_is_never_linked() {
    let dir = temp_dir();
    let (core, store, _) = core_with_primaries(dir.path());
    let root = dir.path().join("data").join("accounts");
    // the other app's folders, holding history of their own: one in its own place, one that even looks like ours
    let others = [
        dir.path().join("other-app").join("claude-profile1"),
        root.join("claude-0imp0rted"),
    ];
    let mut stamps = Vec::new();
    for (i, other) in others.iter().enumerate() {
        write(&other.join(".credentials.json"), "the other app's login");
        write(
            &other.join("projects").join("p").join("conv.jsonl"),
            "theirs",
        );
        let account = core
            .accounts
            .add(
                Provider::Claude,
                &format!("a{i}"),
                Some(&other.to_string_lossy()),
            )
            .unwrap();
        core.db
            .conn()
            .execute(
                "UPDATE accounts SET source = 'orca', external_id = ?2 WHERE id = ?1",
                [&account.id, &format!("p{i}")],
            )
            .unwrap();
        stamps.push(files(other));
    }
    let store_before = files(&store);
    core.share_account_history().unwrap();
    for (other, before) in others.iter().zip(&stamps) {
        assert_eq!(
            &files(other),
            before,
            "{}: the other app's folder changed",
            other.display()
        );
        assert!(is_plain(&other.join("projects")), "{}", other.display());
        for name in CLAUDE_HISTORY_DIRS {
            assert!(
                name == "projects" || std::fs::symlink_metadata(other.join(name)).is_err(),
                "{name} was made in {}",
                other.display()
            );
        }
        assert!(!other.join(CLAUDE_HISTORY_FILE).exists());
    }
    assert_eq!(files(&store), store_before, "the store changed");
    assert_eq!(core.accounts.list().unwrap().len(), 2);
    // `share` itself refuses a folder `ensure_owned` would refuse
    let refused = |dir: &Path, store: &Path| {
        share(Provider::Claude, dir, store)
            .err()
            .is_some_and(|error| error.code() == ac_core::error::ErrorCode::AccountFolderNotOwned)
    };
    // a name that is not ours
    let named = root.join("profile1");
    std::fs::create_dir_all(&named).unwrap();
    assert!(refused(&named, &store));
    // a folder inside the store
    let inside = store.join("claude-inner");
    std::fs::create_dir_all(&inside).unwrap();
    assert!(refused(&inside, &store));
    // a folder that holds the store
    let holder = root.join("claude-holder");
    let held_store = holder.join("store");
    std::fs::create_dir_all(&held_store).unwrap();
    assert!(refused(&holder, &held_store));
    // a junction named like ours
    let link = root.join("claude-link");
    ac_core::testing::dir_link(&others[0], &link);
    assert!(refused(&link, &store));
    std::fs::remove_dir(&link).unwrap();
    assert_eq!(
        files(&others[0]),
        stamps[0],
        "the other app's folder changed"
    );
    assert_eq!(files(&store).len(), store_before.len(), "the store changed");
    drop(core);
}

// S-AC-15: Core::open shares the folders of accounts made before, and a store that cannot be written leaves it working,
// with the account's history private and whole.
#[test]
fn core_open_shares_existing_account_folders_and_survives_a_failure() {
    let dir = temp_dir();
    let data = dir.path().join("data");
    let root = data.join("accounts");
    // accounts made before sharing existed, each with history of its own
    let made = {
        let core = Core::open(&data, RecordingSink::new()).unwrap();
        let made: Vec<_> = [Provider::Claude, Provider::Codex]
            .into_iter()
            .map(|provider| {
                let account = core.accounts.add_isolated(provider, "a", &root).unwrap();
                let folder = PathBuf::from(account.config_dir.unwrap());
                let name = history_dirs(provider)[0];
                write(
                    &folder.join(name).join("p").join("old.jsonl"),
                    "older history",
                );
                (provider, folder)
            })
            .collect();
        core.shutdown();
        made
    };
    let (core, claude_store, codex_store) = core_with_primaries(dir.path());
    for (provider, folder) in &made {
        let store = match provider {
            Provider::Claude => &claude_store,
            Provider::Codex => &codex_store,
        };
        assert!(
            is_shared(*provider, folder, store),
            "{provider:?}: Core::open did not share the account's folder"
        );
        let name = history_dirs(*provider)[0];
        assert_eq!(
            std::fs::read_to_string(store.join(name).join("p").join("old.jsonl")).unwrap(),
            "older history"
        );
    }
    core.shutdown();
    drop(core);
    // a store that cannot be written: a file where the folder should be
    let broken = temp_dir();
    let data = broken.path().join("data");
    let folders: Vec<_> = {
        let core = Core::open(&data, RecordingSink::new()).unwrap();
        let folders = [Provider::Claude, Provider::Codex]
            .into_iter()
            .map(|provider| {
                let account = core
                    .accounts
                    .add_isolated(provider, "a", &data.join("accounts"))
                    .unwrap();
                (provider, PathBuf::from(account.config_dir.unwrap()))
            })
            .collect();
        core.shutdown();
        folders
    };
    let mut primaries = Vec::new();
    let mut before = Vec::new();
    for (provider, folder) in &folders {
        let name = history_dirs(*provider)[0];
        write(
            &folder.join(name).join("p").join("old.jsonl"),
            "older history",
        );
        before.push(files(folder));
        let not_a_folder = broken.path().join(format!("primary-{}", prefix(*provider)));
        write(&not_a_folder, "a file, not a folder");
        primaries.push((*provider, not_a_folder));
    }
    let core = Core::open_with_primaries(&data, RecordingSink::new(), &primaries)
        .expect("Core::open must survive a store that cannot be written");
    assert_eq!(core.accounts.list().unwrap().len(), 2);
    for (((provider, folder), before), (_, not_a_folder)) in
        folders.iter().zip(&before).zip(&primaries)
    {
        assert_eq!(
            &files(folder),
            before,
            "{provider:?}: the account's history changed"
        );
        assert!(is_plain(&folder.join(history_dirs(*provider)[0])));
        // no thread database is pointed at a store whose history is not shared
        assert!(!folder.join("config.toml").exists(), "{provider:?}");
        assert_eq!(
            std::fs::read_to_string(not_a_folder).unwrap(),
            "a file, not a folder"
        );
    }
    core.shutdown();
    drop(core);
}

// S-AC-15: a sign-in that adds an account shares the new folder's history at once.
#[test]
fn a_new_account_shares_its_history_after_sign_in() {
    let dir = temp_dir();
    let (core, claude_store, _) = core_with_primaries(dir.path());
    // a fake Claude: any sign-in succeeds, and the status says x@example.com is signed in
    let program = dir.path().join("claude-fake.cmd");
    std::fs::write(
        &program,
        "@echo off\r\nif \"%1 %2\"==\"auth status\" (echo {\"loggedIn\":true,\"email\":\"x@example.com\"}& exit /b 0)\r\nexit /b 0\r\n",
    )
    .unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            claude_path: Some(Some(program.to_string_lossy().into_owned())),
            ..Default::default()
        })
        .unwrap();
    let account = core
        .account_login(Provider::Claude, None, "add", |_| {})
        .unwrap()
        .remove(0);
    let folder = PathBuf::from(account.config_dir.unwrap());
    assert!(
        is_shared(Provider::Claude, &folder, &claude_store),
        "the new account's history is private"
    );
    drop(core);
}
