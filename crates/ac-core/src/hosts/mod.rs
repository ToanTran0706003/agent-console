use crate::error::ErrorCode;
pub mod boot;
pub mod conversation;
pub(crate) mod endpoint;
pub mod exec;
pub mod gate;
pub mod health;
pub mod maintenance;
pub mod ports;
pub mod preflight;
pub mod reboot;
pub(crate) mod ssh_check;
mod ssh_config_hosts;
pub(crate) mod ssh_identity;
mod ssh_trust;
pub mod sshkey;
pub mod watchdog;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use crate::db::Db;
use crate::model::{Host, HostKind, HostPatch, SshEndpoint};
use crate::projects::remote::{ensure_location_free, ensure_other_location};
use crate::{proc, CoreError, Result};

/// WSL output is UTF-16LE (a Unix `wsl` and test fixtures may print UTF-8).
/// Drop the leading BOM and NULs, preserving line boundaries for each parser.
pub(crate) fn decode_wsl_output(bytes: &[u8]) -> String {
    let text = if looks_like_utf16le(bytes) {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .replace('\0', "")
}

/// Docker Desktop's own two distros, `docker-desktop` and `docker-desktop-data`, are not places to run sessions:
/// hidden, whatever their case (S-VM-2, M11 plan "Edge cases"). Exactly those two names: a distro that only starts
/// with one of them (or contains it) is an ordinary distro.
pub(crate) fn is_hidden_distro(name: &str) -> bool {
    ["docker-desktop", "docker-desktop-data"]
        .iter()
        .any(|hidden| name.eq_ignore_ascii_case(hidden))
}

/// Parses the output of `wsl.exe -l -q`: distro names, with CRs and blank lines
/// removed, duplicate names kept once and Docker Desktop's distros left out.
pub fn parse_wsl_list(bytes: &[u8]) -> Vec<String> {
    let text = decode_wsl_output(bytes);
    let mut names: Vec<String> = Vec::new();
    for line in text
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_hidden_distro(l))
    {
        if !names.iter().any(|n| n == line) {
            names.push(line.to_string());
        }
    }
    names
}

/// An even number of bytes that starts with the UTF-16LE BOM, or whose second byte of each of the
/// first four pairs is 0 (ASCII text in UTF-16LE, which is what `wsl.exe` prints: no BOM).
fn looks_like_utf16le(bytes: &[u8]) -> bool {
    bytes.len().is_multiple_of(2)
        && !bytes.is_empty()
        && (bytes.starts_with(&[0xFF, 0xFE])
            || bytes.iter().take(8).skip(1).step_by(2).all(|&b| b == 0))
}

/// Whether `s` may name a host that is reached through a command line: an SSH alias or a container name. It is
/// `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`, written out by hand (no regex crate): 1 to 64 ASCII letters, digits and
/// `.` `_` `@` `-`, and the first one a letter or digit. An alias that starts with `-` would become an ssh option
/// (`-oProxyCommand=...`), and a space, a quote or a shell character has no place in a name that ends up in an
/// argument list (ARCHITECTURE §13.4). Anything outside ASCII fails, and so does a trailing newline: the check is on
/// every byte, not on lines.
pub fn valid_target(s: &str) -> bool {
    let bytes = s.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'-'))
}

/// Whether `s` may be the work folder of a remote host: an absolute POSIX path (starts with `/`) of at most 4096
/// bytes (Linux `PATH_MAX`), with no control character (NUL, newline, tab, ...) and no `..` segment. The root itself
/// (`/`, `//`, `/.`) is refused too: M11-T17 deletes worktrees only "under" the work folder, and everything is under `/`.
/// A path to open on a host passes the same rule (M11-T20, `open::vscode_remote_uri`), so `pub(crate)`.
pub(crate) fn valid_work_root(s: &str) -> bool {
    s.starts_with('/')
        && s.len() <= 4096
        && !s.chars().any(char::is_control)
        && !s.split('/').any(|segment| segment == "..")
        && s.split('/')
            .any(|segment| !segment.is_empty() && segment != ".")
}

/// The names on the `Host` lines of an OpenSSH client config, each once, in file order (M11-T14, S-VM-8).
///
/// The keyword is read case-insensitively and may be followed by spaces, tabs or one `=`; a name that starts a `#`
/// comment ends the line. Only names that pass [`valid_target`] are kept, so a wildcard (`*`, `?`), a negation (`!`),
/// an option-shaped name (`-o...`), a quoted name and anything outside ASCII are dropped, and so is every other
/// keyword (`HostName`, `Match`, ...). A `Host` line inside a `Match` block still counts.
///
/// ponytail: `Include` is not followed (that would read other files of `.ssh`, which this app never does) and nothing
/// but `Host` is looked at; add `Include` here only if someone's aliases live in an included file.
pub fn parse_ssh_config(text: &str) -> Vec<String> {
    let mut aliases: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim_start_matches([' ', '\t']);
        let Some(end) = line.find([' ', '\t', '=']) else {
            continue;
        };
        let (keyword, rest) = line.split_at(end);
        if !keyword.eq_ignore_ascii_case("host") {
            continue;
        }
        let rest = rest.trim_start_matches([' ', '\t']);
        let rest = rest.strip_prefix('=').unwrap_or(rest);
        let names = rest
            .split([' ', '\t'])
            .filter(|name| !name.is_empty())
            .take_while(|name| !name.starts_with('#'));
        for name in names {
            if valid_target(name) && !aliases.iter().any(|known| known == name) {
                aliases.push(name.to_string());
            }
        }
    }
    aliases
}

/// The user's home folder: `USERPROFILE`, else `HOME` (the order [`crate::usage_analytics`] uses to find the agents'
/// folders); `None` when neither is an absolute path, so a bad environment never reads a file relative to the
/// current folder.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

/// The one file of `.ssh` this app reads. Never another (keys, `known_hosts`, an included file).
fn ssh_config_path(home: &Path) -> PathBuf {
    home.join(".ssh").join("config")
}

/// How much of the config is read: far more than any real one, so a huge or endless file (a link to a device) cannot
/// fill the memory. ponytail: a longer file loses its tail, and its last line may be cut; nobody's config is that long.
const SSH_CONFIG_LIMIT: u64 = 1 << 20;

/// The aliases of the config file at `path`. A file that is not there (the normal case on a machine that never used
/// ssh aliases) or that cannot be read is an empty list, not an error; bytes that are not UTF-8 cost only their line.
fn read_ssh_aliases(path: &Path) -> Vec<String> {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(SSH_CONFIG_LIMIT).read_to_end(&mut bytes));
    match read {
        Ok(_) => parse_ssh_config(&String::from_utf8_lossy(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            tracing::debug!("the ssh config was not read: {}", e.kind());
            Vec::new()
        }
    }
}

/// Uses precisely the same bounded config file as the alias picker; never follows Include or opens identities.
pub(crate) fn ssh_aliases_using_key(config: &Path, key: &Path) -> Vec<String> {
    let mut bytes = Vec::new();
    if std::fs::File::open(config)
        .and_then(|file| file.take(SSH_CONFIG_LIMIT).read_to_end(&mut bytes))
        .is_err()
    {
        return vec![];
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let home = config
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new(""));
    let Ok(key) = key.canonicalize() else {
        return vec![];
    };
    let aliases = parse_ssh_config(text);
    aliases
        .into_iter()
        .filter(|alias| {
            let mut applies = true;
            for line in text.lines() {
                let line = line.trim();
                let Some(end) = line.find([' ', '\t', '=']) else {
                    continue;
                };
                let keyword = &line[..end];
                let value = line[end..].trim_start_matches([' ', '\t', '=']);
                if keyword.eq_ignore_ascii_case("Host") {
                    let mut matched = false;
                    let mut excluded = false;
                    for pattern in value
                        .split_whitespace()
                        .take_while(|word| !word.starts_with('#'))
                    {
                        let (negated, pattern) = pattern
                            .strip_prefix('!')
                            .map_or((false, pattern), |s| (true, s));
                        let pattern = regex::escape(pattern)
                            .replace("\\*", ".*")
                            .replace("\\?", ".");
                        let yes = regex::Regex::new(&format!("(?i)^{pattern}$"))
                            .is_ok_and(|p| p.is_match(alias));
                        matched |= yes && !negated;
                        excluded |= yes && negated;
                    }
                    applies = matched && !excluded;
                } else if keyword.eq_ignore_ascii_case("Match") {
                    applies = false;
                } else if applies && keyword.eq_ignore_ascii_case("IdentityFile") {
                    let value = if let Some(quoted) = value.strip_prefix('"') {
                        quoted.split('"').next().unwrap_or("")
                    } else {
                        value.split_whitespace().next().unwrap_or("")
                    };
                    let path = if let Some(tail) = value
                        .strip_prefix("~/")
                        .or_else(|| value.strip_prefix("~\\"))
                    {
                        home.join(tail)
                    } else {
                        let path = PathBuf::from(value);
                        if path.is_absolute() {
                            path
                        } else {
                            home.join(path)
                        }
                    };
                    if !value.contains('%') && path.canonicalize().is_ok_and(|p| p == key) {
                        return true;
                    }
                }
            }
            false
        })
        .collect()
}

/// The `Host` aliases of `~/.ssh/config`, for the "add an SSH host" picker (S-VM-8). Reads that one file only.
pub fn ssh_aliases() -> Vec<String> {
    home_dir()
        .map(|home| read_ssh_aliases(&ssh_config_path(&home)))
        .unwrap_or_default()
}

const HOST_SELECT: &str = "SELECT h.id, h.kind, h.name, h.distro, h.enabled, h.target, h.work_root,
    h.ssh_config_route, h.ssh_requires_endpoint, e.address, e.port, e.user, e.key_path
    FROM hosts h LEFT JOIN ssh_endpoints e ON h.id=e.host_id";

type HostRow = (
    String,
    String,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    bool,
    bool,
    Option<SshEndpoint>,
);

fn read_host_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<HostRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        match r.get::<_, Option<String>>(9)? {
            Some(address) => Some(SshEndpoint {
                address,
                port: r
                    .get::<_, i64>(10)
                    .ok()
                    .and_then(|p| p.try_into().ok())
                    .unwrap_or(0),
                user: r.get(11)?,
                key_path: r.get::<_, Option<String>>(12)?.map(PathBuf::from),
                known_hosts: PathBuf::new(),
            }),
            None => None,
        },
    ))
}

fn host_from_row(
    conn: &rusqlite::Connection,
    (
        id,
        kind,
        name,
        distro,
        enabled,
        target,
        work_root,
        ssh_config_route,
        requires_endpoint,
        mut ssh_endpoint,
    ): HostRow,
) -> Result<Host> {
    if requires_endpoint != ssh_endpoint.is_some() {
        return Err(endpoint::invalid());
    }
    if let Some(ep) = &mut ssh_endpoint {
        ep.known_hosts = Path::new(conn.path().ok_or_else(endpoint::invalid)?)
            .parent()
            .ok_or_else(endpoint::invalid)?
            .join("ssh")
            .join("known_hosts");
    }
    let kind = match kind.as_str() {
        "local" => HostKind::Local,
        "wsl" => HostKind::Wsl,
        "ssh" => HostKind::Ssh,
        "docker" => HostKind::Docker,
        other => {
            return Err(CoreError::coded(
                ErrorCode::UnknownHostKind,
                format!("unknown host kind {other:?}"),
            ))
        }
    };
    let host = Host {
        id,
        kind,
        name,
        distro,
        enabled,
        target,
        work_root,
        ssh_checked: (kind == HostKind::Ssh).then_some(requires_endpoint),
        ssh_endpoint,
        ssh_config_route,
    };
    if requires_endpoint || ssh_config_route || host.id.starts_with("ssh:direct:") {
        endpoint::validate(&host)?;
    }
    Ok(host)
}

fn load_host(conn: &Connection, id: &str) -> Result<Host> {
    let row = conn
        .query_row(
            &format!("{HOST_SELECT} WHERE h.id = ?1"),
            [id],
            read_host_row,
        )
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("host {id:?}")))?;
    host_from_row(conn, row)
}

/// The machines sessions run on. `local` always exists; WSL distros are added by [`HostService::detect`] and start
/// disabled; an SSH host or a Docker container is added by the user (M11-T14) and starts enabled, because the user named
/// it on purpose. Nothing here starts a process: `ssh`, `docker` and `wsl` are never run by the code of this module
/// except the harmless `wsl.exe -l -q` of `detect`.
pub struct HostService {
    pub(crate) identities: Arc<ssh_identity::AgentLeases>,
    db: Arc<Db>,
    last_preflight: std::sync::Mutex<
        std::collections::HashMap<String, (Host, crate::monitor::Preflight, std::time::Instant)>,
    >,
    /// The ssh forwards that this app has open (M11-T19, S-VM-12): in memory only, none is ever made again at start.
    forwards: ports::Forwards,
}

impl HostService {
    pub fn new(db: Arc<Db>) -> HostService {
        HostService {
            identities: Arc::new(ssh_identity::AgentLeases::new(Arc::new(
                ssh_identity::WindowsSshAgent,
            ))),
            db,
            last_preflight: Default::default(),
            forwards: ports::Forwards::default(),
        }
    }

    /// Makes sure the `local` row exists and carries this computer's current name (`COMPUTERNAME`).
    pub fn ensure_local(&self) -> Result<()> {
        let name = std::env::var("COMPUTERNAME")
            .ok()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "localhost".to_string());
        self.db.conn().execute(
            "INSERT INTO hosts(id, kind, name, distro, enabled) VALUES ('local', 'local', ?1, NULL, 1) \
             ON CONFLICT(id) DO UPDATE SET kind = 'local', name = excluded.name, enabled = 1",
            [name],
        )?;
        Ok(())
    }

    /// This computer first, then the others by name. Rows of Docker Desktop's distros that an earlier version of the
    /// app stored stay in the database but are not listed.
    pub fn list(&self) -> Result<Vec<Host>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(&format!(
            "{HOST_SELECT} ORDER BY h.kind != 'local', h.name COLLATE NOCASE, h.id"
        ))?;
        let rows = stmt.query_map([], read_host_row)?;
        let mut hosts = Vec::new();
        for row in rows {
            let host = host_from_row(&conn, row?)?;
            if host.kind == HostKind::Wsl && host.distro.as_deref().is_some_and(is_hidden_distro) {
                continue;
            }
            hosts.push(host);
        }
        Ok(hosts)
    }

    pub fn get(&self, id: &str) -> Result<Host> {
        load_host(&self.db.conn(), id)
    }

    /// Asks `wsl.exe -l -q` which distros exist and adds the unseen ones as disabled hosts. A missing
    /// or failing `wsl.exe` means "no distros", never an error.
    pub fn detect(&self) -> Result<Vec<Host>> {
        let output = proc::cmd("wsl.exe")
            .args(["-l", "-q"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout);
        self.detect_with(output)
    }

    /// Adds an SSH host by its alias (`ssh:<alias>`, enabled, no work folder yet). The alias must pass [`valid_target`];
    /// an alias that is already a host is a conflict and changes nothing. Nothing is run or contacted.
    pub fn add_ssh(&self, alias: &str) -> Result<Host> {
        self.add_remote("ssh", "SSH alias", alias)
    }

    /// Adds a Docker container as a host (`docker:<name>`), under the same rules as [`HostService::add_ssh`].
    pub fn add_docker(&self, container: &str) -> Result<Host> {
        self.add_remote("docker", "container name", container)
    }

    pub(crate) fn insert_configured_alias(&self, alias: &str) -> Result<Host> {
        exec::plain_name(Some(alias))?;
        let id = format!("ssh:{alias}");
        let added = self.db.conn().execute(
            "INSERT INTO hosts(id,kind,name,enabled,target,ssh_config_route)
             SELECT ?1,'ssh',?2,1,?2,1 WHERE NOT EXISTS (SELECT 1 FROM hosts WHERE name=?2 COLLATE NOCASE)
             ON CONFLICT(id) DO NOTHING",
            params![id, alias],
        )?;
        if added == 0 {
            return Err(CoreError::coded(
                ErrorCode::HostAlreadyExists,
                "Host already exists",
            ));
        }
        self.get(&id)
    }

    /// `kind` is the stored kind and the id prefix; `what` names the target in the messages, which never repeat the input
    /// when it is refused (it may hold a control character).
    fn add_remote(&self, kind: &str, what: &str, target: &str) -> Result<Host> {
        if !valid_target(target) {
            return Err(CoreError::coded(ErrorCode::InvalidHostTarget, format!(
                "not a valid {what}: use 1 to 64 letters, digits, '.', '_', '@' or '-', starting with a letter or digit"
            )));
        }
        let id = format!("{kind}:{target}");
        let added = self.db.conn().execute(
            "INSERT INTO hosts(id, kind, name, distro, enabled, target, work_root) VALUES (?1, ?2, ?3, NULL, 1, ?3, NULL) \
             ON CONFLICT(id) DO NOTHING",
            params![id, kind, target],
        )?;
        if added == 0 {
            return Err(CoreError::coded(
                ErrorCode::HostAlreadyExists,
                format!("{what} {target} is already a host"),
            ));
        }
        self.get(&id)
    }

    /// Enables or disables a host and sets (`Some(Some(path))`) or clears (`Some(None)`) its work folder; a field the
    /// patch leaves out stays. The folder must be an absolute POSIX path (`valid_work_root`). This computer has no work
    /// folder and is always on, so a patch that gives it one or switches it off is refused. All of the patch or none of
    /// it: it is checked before anything is written, and written by one statement. Switching a host off also ends its
    /// port forwards (M11-T19).
    pub fn update(&self, id: &str, patch: HostPatch) -> Result<Host> {
        let operation = self.db.host_operation(id);
        let _operation = operation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let HostPatch { enabled, work_root } = patch;
        if let Some(Some(folder)) = &work_root {
            if !valid_work_root(folder) {
                return Err(CoreError::coded(
                    ErrorCode::InvalidHostWorkFolder, "a work folder must be an absolute path on the host: it starts with '/', has no '..' segment and no control character, is not the root, and has at most 4096 bytes",
                ));
            }
        }
        let host = self.get(id)?;
        if host.kind == HostKind::Local {
            if matches!(work_root, Some(Some(_))) {
                return Err(CoreError::coded(
                    ErrorCode::LocalHostHasNoWorkFolder,
                    "this computer has no work folder",
                ));
            }
            if enabled == Some(false) {
                return Err(CoreError::coded(
                    ErrorCode::LocalHostAlwaysOn,
                    "this computer is always on",
                ));
            }
        }
        // Lock order cache -> DB: a watchdog scan writes its report under the cache lock, so the
        // row change and the cache invalidation are one step for it.
        let mut watchdog = self.db.2.lock().unwrap();
        let changed = self.db.conn().execute(
            "UPDATE hosts SET enabled = COALESCE(?2, enabled), \
             work_root = CASE WHEN ?3 THEN ?4 ELSE work_root END WHERE id = ?1
             AND (NOT ?3 OR work_root IS ?4 OR kind = 'local' OR NOT EXISTS (
                 SELECT 1 FROM sessions s JOIN worktrees w ON w.id = s.worktree_id
                 WHERE s.host_id = ?1 AND w.remote_repo_path IS NOT NULL))",
            params![id, enabled, work_root.is_some(), work_root.flatten()],
        )?;
        if changed == 0 {
            return Err(CoreError::coded(
                ErrorCode::HostWorkFolderInUse,
                "work folder is in use by remote worktrees",
            ));
        }
        watchdog.invalidate(id);
        drop(watchdog);
        self.last_preflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        if enabled == Some(false) {
            // a host that is switched off is asked nothing, and its port forwards (M11-T19) end with it
            self.forwards.stop_host(id);
            self.identities.end(id);
        }
        self.get(id)
    }

    /// Removes host configuration only. Related sessions and project mappings keep their host.
    pub fn remove(&self, id: &str) -> Result<()> {
        let operation = self.db.host_operation(id);
        let _operation = operation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Lock order cache -> DB, as in `update`.
        let mut watchdog = self.db.2.lock().unwrap();
        let conn = self.db.conn();
        let kind: String = conn
            .query_row("SELECT kind FROM hosts WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("host {id:?}")))?;
        if kind == "local" {
            return Err(CoreError::coded(
                ErrorCode::LocalHostAlwaysOn,
                "this computer is always on",
            ));
        }
        let removed = conn.execute(
            "DELETE FROM hosts WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM sessions WHERE host_id = ?1)
               AND NOT EXISTS (SELECT 1 FROM repo_hosts WHERE host_id = ?1)",
            [id],
        )?;
        if removed == 0 {
            return Err(CoreError::coded(
                ErrorCode::HostInUse,
                "this host is used by sessions or projects",
            ));
        }
        drop(conn);
        watchdog.invalidate(id);
        drop(watchdog);
        self.last_preflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        self.forwards.stop_host(id);
        self.identities.release(id).map_err(|_| {
            CoreError::Process("host removed but SSH agent identity cleanup failed".into())
        })
    }

    /// Returns the configured path for this repository and host.
    pub fn repo_path(&self, repo_id: &str, host_id: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .conn()
            .query_row(
                "SELECT repo_path FROM repo_hosts WHERE repo_id = ?1 AND host_id = ?2",
                params![repo_id, host_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn repo_branches(&self, repo_id: &str, host_id: &str) -> Result<Vec<String>> {
        let host = self.get(host_id)?;
        let path = self.repo_path(repo_id, host_id)?.ok_or_else(|| {
            CoreError::coded(
                ErrorCode::RemoteRepositoryPathMissing,
                "Remote repository path is missing",
            )
        })?;
        Ok(crate::git::worktree::list_branches_with_runner(
            &crate::git::Runner::Host(host),
            Path::new(&path),
        )?)
    }

    /// A mapping is configuration only. Creating a session verifies the path on the host.
    pub fn set_repo_path(&self, repo_id: &str, host_id: &str, path: Option<&str>) -> Result<()> {
        let path = path.map(crate::git::posix_path).transpose();
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load_host(&tx, host_id)?.kind == HostKind::Local {
            return Err(CoreError::coded(
                ErrorCode::LocalHostUsesLocalRepo,
                "This computer uses the local repository path",
            ));
        }
        let path = path?;
        let current: Option<String> = tx
            .query_row(
                "SELECT mapping.repo_path FROM repos repo
             LEFT JOIN repo_hosts mapping ON mapping.repo_id = repo.id AND mapping.host_id = ?2
             WHERE repo.id = ?1",
                params![repo_id, host_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("repository {repo_id:?}")))?;
        let saved = current.as_deref().map(crate::git::posix_path).transpose();
        if saved.is_ok_and(|saved| saved == path) {
            return Ok(());
        }
        if let Some(path) = path {
            ensure_location_free(&tx, host_id, &path, Some(repo_id))?;
            tx.execute(
                "INSERT INTO repo_hosts(repo_id, host_id, repo_path) VALUES (?1, ?2, ?3)
                 ON CONFLICT(repo_id, host_id) DO UPDATE SET repo_path = excluded.repo_path",
                params![repo_id, host_id, path],
            )?;
        } else {
            ensure_other_location(&tx, repo_id, Some(host_id))?;
            tx.execute(
                "DELETE FROM repo_hosts WHERE repo_id = ?1 AND host_id = ?2",
                params![repo_id, host_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Opens `path` of the host `id` in VS Code Remote (S-VM-13, [`crate::open::open_remote_in_editor`]); `NotFound` when
    /// there is no such host. Blocking, for up to five seconds (the wait for `code`): call it off the UI thread. It starts
    /// `code` only; VS Code connects by itself afterwards, and `wsl+` BOOTS a stopped distro, so offer it for a running host.
    pub fn open_vscode(&self, id: &str, path: &str) -> Result<()> {
        crate::open::open_remote_in_editor(&self.get(id)?, path)
    }

    /// [`HostService::detect`] on output already in hand (`None`: `wsl.exe` was not available).
    pub fn detect_with(&self, output: Option<Vec<u8>>) -> Result<Vec<Host>> {
        let distros = output.map(|b| parse_wsl_list(&b)).unwrap_or_default();
        {
            let conn = self.db.conn();
            for distro in distros {
                conn.execute(
                    "INSERT OR IGNORE INTO hosts(id, kind, name, distro, enabled) VALUES (?1, 'wsl', ?2, ?2, 0)",
                    params![format!("wsl:{distro}"), distro],
                )?;
            }
        }
        self.list()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    fn service() -> HostService {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        svc
    }

    fn host(svc: &HostService, id: &str) -> Host {
        svc.list()
            .unwrap()
            .into_iter()
            .find(|h| h.id == id)
            .unwrap_or_else(|| panic!("no host {id}"))
    }

    fn utf16le(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    // S-VM-8
    // The hand-written form of `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`: an alias that starts with `-` would become an ssh
    // option (`-oProxyCommand=...`), and the rest is what no shell, argument list or file name should ever see.
    #[test]
    fn target_rejects_dash_space_meta() {
        let rejected = [
            "-oProxyCommand=x",
            "-",
            "-a",
            "--",
            "a b",
            " a",
            "a ",
            "a\tb",
            "a;b",
            "a|b",
            "a&b",
            "a&&b",
            "a$b",
            "$(id)",
            "a`b`",
            "a'b",
            "a\"b",
            "a\nb",
            "a\n",
            "\na",
            "a\rb",
            "a\0b",
            "\0",
            "a/b",
            "/a",
            "a\\b",
            "a*",
            "a?",
            "a!",
            "a#",
            "a%",
            "a(b)",
            "a<b",
            "a>b",
            ".a",
            "_a",
            "@a",
            "",
            "\u{e9}",
            "caf\u{e9}",
            "ubuntu-\u{1ee9}",
            "a\u{a0}b",
            "\u{ff55}buntu",
        ];
        for bad in rejected {
            assert!(!valid_target(bad), "{bad:?} must be rejected");
        }
        assert!(
            !valid_target(&"a".repeat(65)),
            "65 characters is one too many"
        );
        let accepted = [
            "ubuntu",
            "Ubuntu-22.04",
            "my-box.lan",
            "user@host",
            "a",
            "Z",
            "0",
            "9lives",
            "a_b",
            "a.b-c_d@e",
        ];
        for ok in accepted {
            assert!(valid_target(ok), "{ok:?} must be accepted");
        }
        assert!(valid_target(&"a".repeat(64)), "64 characters is the limit");
    }

    // S-VM-8
    #[test]
    fn add_rejects_bad_targets_and_never_echoes_them() {
        let svc = service();
        for bad in [
            "-oProxyCommand=x",
            "a b",
            "a;b",
            "a\nb",
            "a\0b",
            "a/b",
            "",
            "caf\u{e9}",
            &"a".repeat(65),
        ] {
            for err in [
                svc.add_ssh(bad).unwrap_err(),
                svc.add_docker(bad).unwrap_err(),
            ] {
                let CoreError::Coded {
                    code: ErrorCode::InvalidHostTarget,
                    detail: text,
                } = &err
                else {
                    panic!("{bad:?}: expected Invalid, got {err:?}");
                };
                assert!(
                    !text.chars().any(char::is_control),
                    "{bad:?}: the error repeats a control character: {text:?}"
                );
                assert!(
                    bad.is_empty() || !text.contains(bad),
                    "{bad:?}: the error repeats the input"
                );
                assert!(!text.contains("not implemented"), "{bad:?}: {text}");
            }
        }
        let ids: Vec<_> = svc.list().unwrap().into_iter().map(|h| h.id).collect();
        assert_eq!(ids, ["local"], "a refused add leaves no row");
    }

    // S-VM-8
    #[test]
    fn add_ssh_and_docker_create_enabled_hosts() {
        let svc = service();
        let ssh = svc.add_ssh("build-box").unwrap();
        assert_eq!(
            ssh,
            Host {
                id: "ssh:build-box".into(),
                kind: HostKind::Ssh,
                name: "build-box".into(),
                distro: None,
                enabled: true,
                target: Some("build-box".into()),
                ssh_endpoint: None,
                ssh_config_route: false,
                ssh_checked: Some(false),
                work_root: None,
            }
        );
        let docker = svc.add_docker("web.1").unwrap();
        assert_eq!(docker.id, "docker:web.1");
        assert_eq!(docker.kind, HostKind::Docker);
        assert_eq!(docker.name, "web.1");
        assert_eq!(docker.target.as_deref(), Some("web.1"));
        assert!(docker.enabled);
        assert_eq!(docker.distro, None);
        assert_eq!(docker.work_root, None);
        assert_eq!(serde_json::to_value(docker.kind).unwrap(), "docker");

        // this computer first, then by name; what was returned is what was stored
        let listed = svc.list().unwrap();
        let ids: Vec<_> = listed.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["local", "ssh:build-box", "docker:web.1"]);
        assert_eq!(listed[1], ssh);
        assert_eq!(listed[2], docker);

        // the same alias again is refused and changes nothing; an alias and a container of one name are two hosts
        svc.update(
            "ssh:build-box",
            HostPatch {
                enabled: Some(false),
                work_root: None,
            },
        )
        .unwrap();
        assert!(matches!(
            svc.add_ssh("build-box"),
            Err(CoreError::Coded {
                code: ErrorCode::HostAlreadyExists,
                ..
            })
        ));
        assert!(!host(&svc, "ssh:build-box").enabled, "not re-enabled");
        assert!(matches!(
            svc.add_docker("web.1"),
            Err(CoreError::Coded {
                code: ErrorCode::HostAlreadyExists,
                ..
            })
        ));
        svc.add_docker("build-box").unwrap();
        assert_eq!(svc.list().unwrap().len(), 4);
    }

    // S-VM-8
    #[test]
    fn host_update_sets_enabled_and_work_folder() {
        let svc = service();
        svc.add_ssh("box").unwrap();
        let none = HostPatch::default();
        assert_eq!(
            svc.update("ssh:box", none).unwrap(),
            host(&svc, "ssh:box"),
            "an empty patch changes nothing"
        );

        let off = HostPatch {
            enabled: Some(false),
            work_root: None,
        };
        let h = svc.update("ssh:box", off).unwrap();
        assert!(!h.enabled);
        assert_eq!(h.work_root, None);

        let folder = HostPatch {
            enabled: None,
            work_root: Some(Some("/home/dev/work".into())),
        };
        let h = svc.update("ssh:box", folder).unwrap();
        assert!(!h.enabled, "a key that is absent leaves the field alone");
        assert_eq!(h.work_root.as_deref(), Some("/home/dev/work"));
        assert_eq!(host(&svc, "ssh:box"), h, "stored, not only returned");

        let clear = HostPatch {
            enabled: Some(true),
            work_root: Some(None),
        };
        let h = svc.update("ssh:box", clear).unwrap();
        assert!(h.enabled);
        assert_eq!(h.work_root, None);

        // a WSL distro has a work folder too, and keeps its distro
        svc.detect_with(Some(utf16le("Ubuntu\r\n"))).unwrap();
        let folder = HostPatch {
            enabled: Some(true),
            work_root: Some(Some("/home/dev/ac".into())),
        };
        let h = svc.update("wsl:Ubuntu", folder).unwrap();
        assert!(h.enabled);
        assert_eq!(h.distro.as_deref(), Some("Ubuntu"));
        assert_eq!(h.work_root.as_deref(), Some("/home/dev/ac"));
        assert_eq!(h.kind, HostKind::Wsl);
    }

    // S-VM-8
    #[test]
    fn host_update_rejects_bad_work_folders_and_changes_nothing() {
        let svc = service();
        svc.add_docker("ctr").unwrap();
        let keep = HostPatch {
            enabled: None,
            work_root: Some(Some("/srv/ok".into())),
        };
        svc.update("docker:ctr", keep).unwrap();
        let too_long = format!("/{}", "a".repeat(4096));
        let bad_folders = [
            "",
            "work",
            "./work",
            "~",
            "~/work",
            "C:\\work",
            "\\srv\\work",
            "/",
            "//",
            "/./",
            "/.",
            "/a/../b",
            "/..",
            "/a/..",
            "/a/../",
            "/a\0b",
            "/a\nb",
            "/a\rb",
            "/a\tb",
            "/a\u{7f}b",
            &too_long,
        ];
        for bad in bad_folders {
            let patch = HostPatch {
                enabled: Some(false),
                work_root: Some(Some(bad.to_string())),
            };
            let err = svc.update("docker:ctr", patch).unwrap_err();
            let CoreError::Coded {
                code: ErrorCode::InvalidHostWorkFolder,
                detail: text,
            } = &err
            else {
                panic!("{bad:?}: expected Invalid, got {err:?}");
            };
            assert!(
                !text.chars().any(char::is_control) && !text.contains("not implemented"),
                "{bad:?}: {text:?}"
            );
            let h = host(&svc, "docker:ctr");
            assert!(h.enabled, "{bad:?}: all of the patch or none of it");
            assert_eq!(h.work_root.as_deref(), Some("/srv/ok"), "{bad:?}");
        }
        let longest = format!("/{}", "a".repeat(4095));
        for ok in [
            "/home/dev/work",
            "/home/dev/work/",
            "/srv/with space",
            "/a/..b",
            "/a/b..",
            "/a/.hidden",
            "/a//b",
            longest.as_str(),
        ] {
            let patch = HostPatch {
                enabled: None,
                work_root: Some(Some(ok.to_string())),
            };
            let h = svc.update("docker:ctr", patch).unwrap();
            assert_eq!(h.work_root.as_deref(), Some(ok));
        }
    }

    // S-VM-8
    #[test]
    fn host_update_knows_its_hosts() {
        let svc = service();
        let folder = HostPatch {
            enabled: None,
            work_root: Some(Some("/home/x".into())),
        };
        let err = svc.update("local", folder).unwrap_err();
        assert_eq!(err.code(), ErrorCode::LocalHostHasNoWorkFolder);
        assert_eq!(host(&svc, "local").work_root, None);
        let clear = HostPatch {
            enabled: None,
            work_root: Some(None),
        };
        svc.update("local", clear.clone()).unwrap();

        let err = svc.update("ssh:nope", clear).unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");
    }

    // S-VM-8
    // This computer is always on (lead ruling): no patch disables `local`, and the refusal changes nothing. Any other
    // host can still be switched off.
    #[test]
    fn host_update_keeps_this_computer_on() {
        let svc = service();
        let off = HostPatch {
            enabled: Some(false),
            work_root: None,
        };
        let off_and_clear = HostPatch {
            enabled: Some(false),
            work_root: Some(None),
        };
        for patch in [off.clone(), off_and_clear] {
            let err = svc.update("local", patch).unwrap_err();
            let CoreError::Coded {
                code: ErrorCode::LocalHostAlwaysOn,
                detail: text,
            } = &err
            else {
                panic!("expected Invalid, got {err:?}");
            };
            assert!(
                text.contains("always on") && !text.contains("not implemented"),
                "{text}"
            );
            assert!(
                host(&svc, "local").enabled,
                "a refused patch changes nothing"
            );
        }

        // switching it on, or leaving it alone, is not a change
        let on = HostPatch {
            enabled: Some(true),
            work_root: Some(None),
        };
        assert!(svc.update("local", on).unwrap().enabled);
        assert!(svc.update("local", HostPatch::default()).unwrap().enabled);

        // a distro or a remote host is the user's to switch off
        svc.detect_with(Some(utf16le("Ubuntu\r\n"))).unwrap();
        assert!(!svc.update("wsl:Ubuntu", off.clone()).unwrap().enabled);
        svc.add_ssh("box").unwrap();
        assert!(!svc.update("ssh:box", off).unwrap().enabled);
    }

    // S-VM-13
    // "Mở trong VS Code" names its host by id: an id that is no host is not found, and this computer is no remote host. Both
    // are answered before `code` is looked for. No row of this test may be one that VS Code could be started for.
    #[test]
    fn open_vscode_looks_the_host_up_by_id() {
        let svc = service();
        let err = svc.open_vscode("ssh:nope", "/srv/w").unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");
        let err = svc.open_vscode("local", "/srv/w").unwrap_err();
        assert_eq!(err.code(), ErrorCode::VsCodeRemoteOpenFailed);
        let text = err.to_string();
        assert!(
            text.contains("remote") && !text.contains("not implemented"),
            "{text}"
        );
    }

    // The patch crosses IPC as JSON: only an explicit `null` clears the folder.
    #[test]
    fn host_patch_json_null_clears_the_folder() {
        let p: HostPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(p, HostPatch::default());
        let p: HostPatch = serde_json::from_str(r#"{"work_root":null}"#).unwrap();
        assert_eq!(p.work_root, Some(None));
        assert_eq!(p.enabled, None);
        let p: HostPatch =
            serde_json::from_str(r#"{"enabled":false,"work_root":"/srv/w"}"#).unwrap();
        assert_eq!(
            p,
            HostPatch {
                enabled: Some(false),
                work_root: Some(Some("/srv/w".into())),
            }
        );
    }

    const SSH_CONFIG: [&str; 28] = [
        "\u{feff}Host build-box",
        "# my machines",
        "    HostName 10.0.0.5",
        "    User root",
        "    IdentityFile ~/.ssh/id_ed25519",
        "HOST staging prod.example.com # the second one",
        "host=lower",
        "Host = spaced",
        "Host\ttabbed",
        "  Host   indented-ok  ",
        "Host *",
        "Host *.internal",
        "Host !blocked dev?",
        "Host mixed * good-after-star",
        "Host -oProxyCommand=evil",
        "Host \"quoted\"",
        "Host good\u{a0}bad",
        "Hostname not-an-alias",
        "HostKeyAlgorithms ssh-ed25519",
        "Match host build-box exec \"true\"",
        "    Host inside-match",
        "Include other.conf",
        "Host build-box",
        "Host user@box",
        "Host \u{e9}t\u{e9}",
        "Host",
        "Host #only-a-comment",
        "Host last.one",
    ];
    const SSH_ALIASES: [&str; 12] = [
        "build-box",
        "staging",
        "prod.example.com",
        "lower",
        "spaced",
        "tabbed",
        "indented-ok",
        "mixed",
        "good-after-star",
        "inside-match",
        "user@box",
        "last.one",
    ];

    // S-VM-8
    // Host lines only: no wildcard, no negation, no other keyword, no option-shaped name; each name once, in order.
    #[test]
    fn ssh_config_aliases_only() {
        let text = SSH_CONFIG.join("\n");
        assert_eq!(parse_ssh_config(&text), SSH_ALIASES);
        assert_eq!(
            parse_ssh_config(&text.replace('\n', "\r\n")),
            SSH_ALIASES,
            "CRLF line ends"
        );
        assert!(parse_ssh_config("").is_empty());
        assert!(parse_ssh_config("User me\nHostName x\n").is_empty());

        // the same through a file in a temp folder (never the real home)
        let dir = temp_dir();
        let file = dir.path().join("config");
        std::fs::write(&file, text).unwrap();
        assert_eq!(read_ssh_aliases(&file), SSH_ALIASES);
    }

    #[test]
    fn ssh_config_reads_only_dot_ssh_config() {
        let home = temp_dir();
        let ssh = home.path().join(".ssh");
        assert_eq!(ssh_config_path(home.path()), ssh.join("config"));
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(
            ssh.join("config"),
            "Include other.conf\nHost from-config\nHost *\n",
        )
        .unwrap();
        std::fs::write(ssh.join("other.conf"), "Host from-include\n").unwrap();
        std::fs::write(ssh.join("known_hosts"), "Host from-known-hosts\n").unwrap();
        std::fs::write(ssh.join("id_ed25519"), "Host from-a-key\n").unwrap();
        assert_eq!(
            read_ssh_aliases(&ssh_config_path(home.path())),
            ["from-config"],
            "an Include is not followed and no other file of .ssh is read"
        );
    }

    #[test]
    fn ssh_aliases_of_a_missing_or_unreadable_file_are_empty() {
        let dir = temp_dir();
        assert!(read_ssh_aliases(&dir.path().join("none")).is_empty());
        assert!(
            read_ssh_aliases(dir.path()).is_empty(),
            "a folder where the file should be"
        );
    }

    #[test]
    fn ssh_config_is_read_leniently_and_only_up_to_a_limit() {
        let dir = temp_dir();
        let file = dir.path().join("config");
        // not UTF-8: the bad bytes cost their own line, not the file
        std::fs::write(&file, b"Host ok\n\xff\xfe Host\nHost also-ok\n").unwrap();
        assert_eq!(read_ssh_aliases(&file), ["ok", "also-ok"]);
        // 1 MiB is far beyond any config; the rest of a huge (or endless) file is not read
        let mut big = String::from("Host early\n");
        big.push_str(&"#".repeat(1 << 20));
        big.push_str("\nHost late\n");
        std::fs::write(&file, big).unwrap();
        assert_eq!(read_ssh_aliases(&file), ["early"]);
    }

    // PROTOCOLS "Remote hosts" answer 1: the bytes `wsl.exe -l -q` printed on a real machine (UTF-16LE, no BOM, CRLF).
    #[test]
    fn parse_wsl_list_recorded_fixture() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote/wsl-l-q.utf16le.bin");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(parse_wsl_list(&bytes), ["Ubuntu", "Ubuntu-22.04"]);
    }
}
