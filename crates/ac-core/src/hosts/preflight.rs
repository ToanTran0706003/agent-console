//! Preflight per host (S-VM-9; PROTOCOLS "Remote hosts" answer 3 and "Consequences for M11 tasks", T16): what a session
//! needs from a host, asked by one constant `sh` script that prints `key=value` lines.
//!
//! It runs on the USER'S ACTION only (enable a host, create a session). `wsl.exe -d` BOOTS a stopped distro (2.2 s), so
//! the monitor never calls it; the monitor reads `wsl -l -v` instead.
//!
//! The command is built by [`host_argv`], the only builder of a remote command line (ARCHITECTURE §13.4). The script is a
//! constant: the work folder is its `$1`, never a part of its text, and no user, agent or database text is spliced in.
//! What the host prints is data ([`parse_preflight_output`]); a command that fails, or does not answer in time, fails the
//! preflight (`ok` is false) with a stable reason code (see [`Preflight::reason`]).

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use super::exec::host_argv;
use super::{valid_work_root, HostService};
use crate::model::{AgentKind, Host, HostKind};
use crate::monitor::{local, DiskUsage, Preflight, SignedIn};
use crate::ops::wsl::{distro_base, LXSS_KEY};
use crate::ops::{OpsRunner, ProcRunner};
use crate::proc::{self, Captured};
use crate::Result;

/// How long the preflight command may run before it fails closed (`timeout`). It must outlast a cold start of a stopped
/// WSL distro (2.2 s, PROTOCOLS answer 1), ssh's own `ConnectTimeout=8`, and the version and status checks
/// (up to 5 s for the login shell and each CLI version/sign-in check: see [`PREFLIGHT_SCRIPT`]).
pub const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(35);

/// The preflight script, run as `sh -c <this> sh <work folder>`. It prints some of the lines of the spike's recorded
/// outputs (`fixtures/protocol/remote/wsl-ubuntu-*/preflight-work-*.txt`, which hold more keys: the parser ignores an
/// unknown one). The spike's own script text was not kept in the repo, so this script is new.
///
/// - It is a constant. The work folder is `$1` (`w`), always inside double quotes; the optional arguments select SSH,
///   Docker or a cached source and PATH. No host, user or agent text is part of the script.
/// - It prints `key=value` lines, `preflight=1` first. For each of `git`, `tmux`, `claude` and `codex`: `<tool>.found` is
///   `1` (a native program: its `.version` follows, the first line of `--version`, or of `-V` for tmux), `0` or
///   `windows-interop` (the only hit is under `/mnt/`: a Windows install seen through WSL interop, not a Linux program,
///   so it counts as missing). `$HOME/.local/bin` is looked at first, then the interactive login shell's PATH, skipping
///   Windows interop hits. `path.source` and `path.value` record the PATH used (or the previous PATH on failure),
///   with cached values supplied as positional arguments on later checks. Then `work.exists` (`1` or `0`) and,
///   for a folder that is there, `work.free_kb` from `df -Pk`.
/// - The PATH probe needs a new session so a terminal stop cannot suspend its timer. When only foreground timeout
///   is supported, capture to a private temporary file so descendants cannot keep the capture pipe open.
/// - Claude and Codex version and sign-in checks run under `timeout 5` when available (`$3` of `tool` is left
///   unquoted to pass both words). A missing version counts as a missing CLI. Sign-in checks discard both streams
///   and print only `<tool>.auth_exit`.
/// - Its text has no backslash: ssh refuses a word with one (the login shell may not be POSIX, `hosts::exec`), so `put`
///   prints a newline kept in a variable and not a `\n` escape. It is built from lines written with `\n` escapes, so the
///   line endings of this source file cannot reach `sh`.
///
/// ponytail: three known ceilings.
/// 1. A Linux program under `/mnt/` (a tool on an NFS mount) reads as a Windows one: the script does not know the kind of
///    the host. Add a host kind argument if that happens.
/// 2. A filesystem name with a space in the `df` line shifts its columns, and the free room is then wrong or absent. Read
///    the `Available` column from the end of the line if that happens.
/// 3. A host without `timeout` falls back to its original PATH and runs the CLIs plain: one that hangs there ends the
///    preflight with `timeout` after [`PREFLIGHT_TIMEOUT`] (it fails closed). Put a timer around the call in `sh` if such
///    a host shows up.
pub const PREFLIGHT_SCRIPT: &str = concat!(
    "w=$1\n",
    "nl='\n'\n",
    "put() { printf '%s=%s%s' \"$1\" \"$2\" \"$nl\"; }\n",
    "source=fallback\n",
    "if [ \"$#\" -ge 3 ]; then source=$2; PATH=$3; export PATH\n",
    "elif [ \"${2-}\" != docker ] && command -v timeout >/dev/null 2>&1; then\n",
    "shell=${SHELL:-/bin/sh}; [ -x \"$shell\" ] || shell=/bin/sh\n",
    "probe() {\n",
    "if setsid -w timeout -s KILL 5 true >/dev/null 2>&1; then\n",
    "setsid -w timeout -s KILL 5 \"$@\"\n",
    "elif timeout --foreground -s KILL 5 true >/dev/null 2>&1; then\n",
    "out=$(mktemp) || return 1\n",
    "trap 'rm -f -- \"$out\"' EXIT\n",
    "timeout --foreground -s KILL 5 \"$@\" >\"$out\" && cat \"$out\"\n",
    "else return 1; fi\n",
    "}\n",
    "if raw=$(probe \"$shell\" -i -l -c 'printf \"\n%s\n%s\n%s\n\" __TERMPLEX_PATH_BEGIN_7A5D__ \"$PATH\" __TERMPLEX_PATH_END_7A5D__' </dev/null 2>/dev/null); then\n",
    "resolved=$(printf '%s' \"$raw\" | LC_ALL=C awk -v ssh=\"${2-}\" '\n",
    "$0 == \"__TERMPLEX_PATH_BEGIN_7A5D__\" { state=1; next }\n",
    "$0 == \"__TERMPLEX_PATH_END_7A5D__\" { if (state==2) print value; exit }\n",
    "state==1 {\n",
    "    if (length($0)<=16384 && $0 !~ /[[:cntrl:]]/ && (ssh!=\"ssh\" || index($0,sprintf(\"%c\",92))==0)) { value=$0; state=2 } else state=0\n",
    "    next\n",
    "}\n",
    "state==2 { state=0 }')\n",
    "if [ -n \"$resolved\" ]; then PATH=$resolved; export PATH; source=shell; fi\n",
    "fi\n",
    "fi\n",
    "tm=; command -v timeout >/dev/null 2>&1 && tm='timeout 5'\n",
    super::exec::native_tool_lookup!(),
    "tool() {\n",
    "native_tool \"$1\"\n",
    "if [ -z \"$f\" ]; then put \"$1.found\" \"$interop\"; return; fi\n",
    "put \"$1.found\" 1\n",
    "v=$($3 \"$f\" \"$2\" 2>/dev/null | head -n 1)\n",
    "put \"$1.version\" \"$v\"\n",
    "if [ -n \"$4\" ] && [ -n \"$v\" ]; then\n",
    "$3 \"$f\" \"$4\" status </dev/null >/dev/null 2>&1\n",
    "put \"$1.auth_exit\" \"$?\"\n",
    "fi\n",
    "}\n",
    "put preflight 1\n",
    "if [ \"${2-}\" != docker ]; then put path.source \"$source\"; put path.value \"$PATH\"; fi\n",
    "tool git --version\n",
    "tool tmux -V\n",
    "tool claude --version \"$tm\" auth\n",
    "tool codex --version \"$tm\" login\n",
    "if [ -d \"$w\" ]; then put work.exists 1; put work.free_kb \"$(df -Pk -- \"$w\" 2>/dev/null | { read -r h; read -r f t u a r; printf %s \"$a\"; })\"; else put work.exists 0; fi\n",
);

/// What a host prints is data: at most this many lines are read, and a version is at most this many characters.
const MAX_LINES: usize = 64;
const MAX_VERSION_CHARS: usize = 100;
// Leave room for the guards and arguments in the Windows command-line limit.
const MAX_PATH_BYTES: usize = 16 * 1024;

#[derive(Clone)]
struct CheckedPath {
    source: &'static str,
    value: String,
}

struct PathSlot {
    host: Host,
    path: Mutex<Option<CheckedPath>>,
}

// Replace the slot on recheck so an in-flight preflight cannot refill an invalidated cache.
static PATH_CACHE: LazyLock<Mutex<HashMap<String, Arc<PathSlot>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn path_slot(host: &Host) -> Option<Arc<PathSlot>> {
    if !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
        return None;
    }
    let mut cache = PATH_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = cache.entry(host.id.clone()).or_insert_with(|| {
        Arc::new(PathSlot {
            host: host.clone(),
            path: Mutex::new(None),
        })
    });
    if entry.host != *host {
        *entry = Arc::new(PathSlot {
            host: host.clone(),
            path: Mutex::new(None),
        });
    }
    Some(entry.clone())
}

pub(crate) fn path_env(host: &Host) -> Option<String> {
    let cache = PATH_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let slot = cache.get(&host.id).filter(|slot| slot.host == *host)?;
    let path = slot
        .path
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    path.as_ref().map(|path| format!("PATH={}", path.value))
}

fn forget_path(id: &str) {
    PATH_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(id);
}

fn parse_checked_path(host: &Host, stdout: &str) -> Option<CheckedPath> {
    let lines: HashMap<_, _> = stdout
        .lines()
        .take(MAX_LINES)
        .filter_map(|line| line.split_once('='))
        .collect();
    let source = match *lines.get("path.source")? {
        "shell" => "shell",
        "fallback" => "fallback",
        _ => return None,
    };
    if source == "fallback" {
        tracing::info!("Remote preflight uses fallback PATH");
    }
    let value = *lines.get("path.value")?;
    (!value.is_empty()
        && value.len() <= MAX_PATH_BYTES
        && !value.chars().any(char::is_control)
        && (host.kind != HostKind::Ssh || !value.contains('\\')))
    .then(|| CheckedPath {
        source,
        value: value.into(),
    })
}

/// A preflight that did not pass before it could look at the host: `reachable` only when the script ran.
fn failed(reachable: bool, reason: &str) -> Preflight {
    Preflight {
        reachable,
        reason: Some(reason.into()),
        ..Preflight::default()
    }
}

/// The answer of the preflight script, read as data (it comes from the host; PROTOCOLS "Remote hosts" answer 3):
/// `key=value` lines, unknown keys and lines without `=` ignored, a key printed twice read from its last line, at most
/// [`MAX_LINES`] lines.
///
/// - No `preflight=1` line: not the script's answer, `bad_output` (and not `reachable`). The same when `work.exists` is
///   not `0` or `1`: the answer stopped short.
/// - `ok` requires the work folder, native Git and tmux. `reason` reports the first failed host requirement.
///   [`agent_ready`] checks the selected CLI and its sign-in when a session needs an agent.
/// - A tool counts when its `found` is `1` and its `version` is not empty; `windows-interop` and any other word are
///   missing. A version is cut to [`MAX_VERSION_CHARS`] and has no control character.
/// - `free_disk_gb` is `work.free_kb` (KiB) in GiB, of a folder that is there. [`preflight_with`], which knows the kind
///   of the host, corrects it for WSL.
///
/// - An installed CLI's status exit code 0 means signed in, 1 means signed out (PROTOCOLS §5), and other results
///   mean its sign-in could not be confirmed.
pub fn parse_preflight_output(stdout: &str) -> Preflight {
    let lines: HashMap<&str, &str> = stdout
        .lines()
        .take(MAX_LINES)
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key, value.trim()))
        .collect();
    if lines.get("preflight") != Some(&"1") {
        return failed(false, "bad_output");
    }
    let work_exists = match lines.get("work.exists") {
        Some(&"1") => true,
        Some(&"0") => false,
        _ => return failed(true, "bad_output"),
    };
    let tool = |name: &str| -> Option<String> {
        if lines.get(format!("{name}.found").as_str()) != Some(&"1") {
            return None;
        }
        let version: String = lines
            .get(format!("{name}.version").as_str())?
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_VERSION_CHARS)
            .collect();
        let version = version.trim();
        (!version.is_empty()).then(|| version.to_owned())
    };
    let (git, tmux) = (tool("git"), tool("tmux"));
    let (claude, codex) = (tool("claude"), tool("codex"));
    let sign_in = |exit_key: &str| match lines.get(exit_key).copied() {
        Some("0") => Some(true),
        Some("1") => Some(false),
        _ => None,
    };
    let signed_in = SignedIn {
        claude: claude.as_ref().and_then(|_| sign_in("claude.auth_exit")),
        codex: codex.as_ref().and_then(|_| sign_in("codex.auth_exit")),
    };
    let reason = if !work_exists {
        Some("work_missing")
    } else if git.is_none() {
        Some("no_git")
    } else if tmux.is_none() {
        Some("no_tmux")
    } else {
        None
    };
    let free_disk_gb = lines
        .get("work.free_kb")
        .filter(|_| work_exists)
        .and_then(|kb| kb.parse::<u64>().ok())
        .map(|kb| (kb as f64 / (1024.0 * 1024.0)) as f32);
    Preflight {
        ok: reason.is_none(),
        reachable: true,
        git,
        claude,
        codex,
        signed_in,
        tmux,
        free_disk_gb,
        reason: reason.map(String::from),
    }
}

/// Checks the session's agent after the host requirements passed.
pub(crate) fn agent_ready(
    p: &Preflight,
    agent: AgentKind,
) -> std::result::Result<(), &'static str> {
    let (installed, status, missing, signed_out, unknown) = match agent {
        AgentKind::Blank => return Ok(()),
        AgentKind::Claude => (
            p.claude.is_some(),
            p.signed_in.claude,
            "no_claude",
            "claude_not_signed_in",
            "claude_sign_in_unknown",
        ),
        AgentKind::Codex => (
            p.codex.is_some(),
            p.signed_in.codex,
            "no_codex",
            "codex_not_signed_in",
            "codex_sign_in_unknown",
        ),
    };
    if !installed {
        return Err(missing);
    }
    match status {
        Some(true) => Ok(()),
        Some(false) => Err(signed_out),
        None => Err(unknown),
    }
}

/// The free GiB of the drive that `path` (a Windows path like `C:\Users\x`) is on, among the disks of this computer
/// (`mount` is `"C:"`). A path without a drive letter (a UNC path, a relative one) names no disk.
fn drive_free_gb(path: &str, disks: &[DiskUsage]) -> Option<f32> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    if !matches!(
        path.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..]
    ) {
        return None;
    }
    let drive = &path[..2];
    disks
        .iter()
        .find(|disk| disk.mount.eq_ignore_ascii_case(drive))
        .map(|disk| disk.free_gb)
}

/// Reads the selected WSL distro's registered BasePath without starting the distro.
fn windows_drive_free_gb(host: &Host) -> Option<f32> {
    let distro = host.distro.as_deref()?;
    let registry = ProcRunner
        .local(
            Path::new("reg.exe"),
            &["query".into(), LXSS_KEY.into(), "/s".into()],
            Duration::from_secs(3),
        )
        .ok()?;
    if !registry.success {
        return None;
    }
    let base = distro_base(&registry.stdout, distro)?;
    drive_free_gb(base.to_str()?, &local::disks())
}

/// Starts `program args` and waits for it for at most [`PREFLIGHT_TIMEOUT`]; `Ok(None)` when it does not start or does
/// not end in time (it is then ended, with what it started). The one error kept apart is `DeadlineExceeded`: a spent
/// budget is not "no answer" for a caller that has a budget of its own (a restore).
fn run_host(host: &Host, program: &Path, args: &[OsString]) -> Result<Option<Captured>> {
    run_host_with(
        super::gate::HostGate::global(),
        host,
        program,
        args,
        crate::monitor::remote::read_wsl_running,
    )
}

/// [`run_host`] on `gate`, with the reader of the running distros passed in: the host is asked only if the distro is
/// running at the moment the gate lets the command start, and the reader is not asked before that.
pub(crate) fn run_host_with(
    gate: &super::gate::HostGate,
    host: &Host,
    program: &Path,
    args: &[OsString],
    read_running: impl FnOnce() -> Option<Vec<String>>,
) -> Result<Option<Captured>> {
    let mut command = proc::cmd(program);
    command.args(args);
    gate.run_if(
        &host.id,
        super::gate::Priority::User,
        None,
        || crate::recovery::wsl_ready(host, read_running),
        command,
        PREFLIGHT_TIMEOUT,
    )
}

/// [`preflight`] with the way to run the command and to read the Windows drive passed in, so that the tests need no
/// process. `run` gets the program and arguments of [`host_argv`]; `windows_free_gb` is called only for a WSL host with a
/// figure to correct.
///
/// In order, each step ending the preflight with its reason:
/// 1. This computer: `local_host`.
/// 2. No work folder, or one that `valid_work_root` refuses (a database row is not trusted): `no_work_root`. No process.
/// 3. `host_argv` refuses the row (a bad name, a backslash for ssh): an error, no process.
/// 4. `run` gives nothing (no start, no answer in time): `timeout`. It fails closed.
/// 5. The command did not end well (ssh 255 when it cannot connect, `wsl.exe` for a distro that is not there, `docker exec`
///    for a container that does not run): `unreachable`, whatever it printed. A warning on stderr is not a failure: a cold
///    start of a distro writes one and exits 0.
/// 6. [`parse_preflight_output`].
/// 7. WSL only: the free room is the smaller of the `df` figure and what the Windows drive has left. The work folder is a
///    folder inside a virtual disk, a file on that drive, and `df` inside the distro reports the disk it sees (977 GB free
///    here, against 25 GiB left on `C:`: PROTOCOLS "Consequences for M11 tasks", T16). A drive that could not be read
///    gives no figure: the `df` number is known to overstate, so it is never shown alone.
fn preflight_with(
    host: &Host,
    run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
    windows_free_gb: impl FnOnce() -> Option<f32>,
) -> Result<Preflight> {
    if host.kind == HostKind::Local {
        return Ok(failed(false, "local_host"));
    }
    let Some(work_root) = host.work_root.as_deref().filter(|w| valid_work_root(w)) else {
        return Ok(failed(false, "no_work_root"));
    };
    let slot = path_slot(host);
    let cached = slot.as_ref().and_then(|slot| {
        slot.path
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    });
    let mut words = vec!["-c", PREFLIGHT_SCRIPT, "sh", work_root];
    if let Some(path) = &cached {
        words.extend([path.source, path.value.as_str()]);
    } else if host.kind == HostKind::Docker {
        words.push("docker");
    } else if host.kind == HostKind::Ssh {
        words.push("ssh");
    }
    let (program, args) = host_argv(host, None, "sh", &words)?;
    let Some(captured) = run(program.as_path(), args.as_slice()) else {
        return Ok(failed(false, "timeout"));
    };
    if !captured.success {
        return Ok(failed(false, "unreachable"));
    }
    let mut preflight = parse_preflight_output(&captured.stdout);
    if preflight.reachable {
        let checked = parse_checked_path(host, &captured.stdout);
        if let (Some(slot), Some(checked), None) = (slot, checked, cached) {
            slot.path
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_insert(checked);
        }
    }
    if host.kind == HostKind::Wsl {
        preflight.free_disk_gb = preflight
            .free_disk_gb
            .and_then(|df_gb| windows_free_gb().map(|drive_gb| drive_gb.min(df_gb)));
    }
    Ok(preflight)
}

/// Asks `host` what it has to offer a session (S-VM-9): runs [`PREFLIGHT_SCRIPT`] on it.
///
/// Blocking: call it off the UI thread. The remote probe is bounded by [`PREFLIGHT_TIMEOUT`]. It starts a process (`wsl.exe`, `docker`,
/// `ssh.exe`), and `wsl.exe -d` BOOTS a stopped distro, so it runs on the user's action only (enable a host, create a
/// session), never from the monitor. A failed preflight is an answer (`ok: false` and a reason code), not an error; an
/// error is a row that `host_argv` refuses.
pub fn preflight(host: &Host) -> Result<Preflight> {
    preflight_via(host, false, |program, args| run_host(host, program, args))
}

/// [`preflight`] for a restore, which has a budget of its own: a command that the gate ended because its budget was spent
/// is `Err(DeadlineExceeded)`, so that the restore reports a timeout and not a failed preflight.
pub(crate) fn preflight_for_restore(host: &Host) -> Result<Preflight> {
    preflight_via(host, true, |program, args| run_host(host, program, args))
}

/// [`preflight_with`] over a `run` that can tell a spent budget from "no answer"; `deadline_is_error` keeps the former
/// an error, otherwise it is the `timeout` answer, as it always was.
pub(crate) fn preflight_via(
    host: &Host,
    deadline_is_error: bool,
    run: impl FnOnce(&Path, &[OsString]) -> Result<Option<Captured>>,
) -> Result<Preflight> {
    let spent = std::cell::Cell::new(false);
    let preflight = preflight_with(
        host,
        |program, args| match run(program, args) {
            Err(crate::CoreError::DeadlineExceeded) => {
                spent.set(true);
                None
            }
            other => other.ok().flatten(),
        },
        || windows_drive_free_gb(host),
    )?;
    if deadline_is_error && spent.get() {
        return Err(crate::CoreError::DeadlineExceeded);
    }
    Ok(preflight)
}

impl HostService {
    /// [`preflight`] of the host `id`; `NotFound` when there is no such host.
    pub fn preflight(&self, id: &str) -> Result<Preflight> {
        let host = self.get(id)?;
        forget_path(id);
        let result = preflight(&host)?;
        self.last_preflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.into(), (host, result.clone(), std::time::Instant::now()));
        Ok(result)
    }

    /// The last explicit preflight, at most ten minutes old and for the same configuration. Never starts a probe.
    pub fn latest_preflight(&self, id: &str) -> Result<Option<Preflight>> {
        let host = self.get(id)?;
        Ok(self
            .last_preflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .filter(|(checked, _, at)| *checked == host && at.elapsed() <= Duration::from_secs(600))
            .map(|(_, result, _)| result.clone()))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use super::*;
    use crate::db::Db;
    use crate::hosts::exec::rows::{docker, ssh, wsl};
    use crate::hosts::exec::sh_quote;
    use crate::CoreError;

    // S-OPS-1
    #[test]
    fn preflight_cache_cleared_on_host_change() {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        let host = svc.add_ssh("fixture").unwrap();
        let host = svc
            .update(
                &host.id,
                crate::model::HostPatch {
                    enabled: None,
                    work_root: Some(Some("/work".into())),
                },
            )
            .unwrap();
        let seed = || {
            svc.last_preflight.lock().unwrap().insert(
                host.id.clone(),
                (
                    host.clone(),
                    Preflight::default(),
                    std::time::Instant::now(),
                ),
            );
        };
        seed();
        assert!(svc.latest_preflight(&host.id).unwrap().is_some());
        svc.update(
            &host.id,
            crate::model::HostPatch {
                enabled: Some(false),
                work_root: None,
            },
        )
        .unwrap();
        assert!(!svc.last_preflight.lock().unwrap().contains_key(&host.id));
        svc.update(
            &host.id,
            crate::model::HostPatch {
                enabled: Some(true),
                work_root: None,
            },
        )
        .unwrap();
        assert!(svc.latest_preflight(&host.id).unwrap().is_none());
        seed();
        svc.remove(&host.id).unwrap();
        assert!(!svc.last_preflight.lock().unwrap().contains_key(&host.id));
    }

    // S-OPS-1
    #[test]
    fn preflight_cache_expires_after_ten_minutes() {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        let host = svc.add_ssh("fixture").unwrap();
        for (seconds, fresh) in [(599, true), (601, false)] {
            // Windows counts `Instant` from boot: in the first ten minutes such an old instant does not exist yet.
            let Some(at) = std::time::Instant::now().checked_sub(Duration::from_secs(seconds))
            else {
                return;
            };
            svc.last_preflight
                .lock()
                .unwrap()
                .insert(host.id.clone(), (host.clone(), Preflight::default(), at));
            assert_eq!(svc.latest_preflight(&host.id).unwrap().is_some(), fresh);
        }
    }

    /// The recorded output of a preflight on a real distro (PROTOCOLS "Remote hosts" answer 3).
    fn fixture(distro: &str, work_exists: bool) -> String {
        let name = if work_exists { "exists" } else { "missing" };
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../fixtures/protocol/remote/wsl-ubuntu-{distro}/preflight-work-{name}.txt"
        ));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// A command that ended well and printed `stdout`. It also wrote the systemd warning of a cold start of a distro on
    /// stderr and exited 0 (PROTOCOLS answer 1): that is no failure, so every good run here carries one.
    fn answer(stdout: &str) -> Captured {
        Captured {
            success: true,
            stdout: stdout.into(),
            stderr: "wsl: Failed to start the systemd user session for 'root'.\n".into(),
        }
    }

    /// One host of every remote kind, with the same work folder (or none).
    fn remote_hosts(work_root: Option<&str>) -> [Host; 3] {
        [wsl("Ubuntu-22.04"), ssh("build-box"), docker("web.1")].map(|host| Host {
            work_root: work_root.map(String::from),
            ..host
        })
    }

    // S-VM-9
    // The recorded output on both distros, with the work folder there and not there.
    #[test]
    fn parse_preflight_output() {
        // (distro, work folder there, git, tmux, free KiB of the work folder)
        let table = [
            (
                "22.04",
                true,
                "git version 2.34.1",
                "tmux 3.2a",
                Some(1_000_538_364_u64),
            ),
            ("22.04", false, "git version 2.34.1", "tmux 3.2a", None),
            (
                "26.04",
                true,
                "git version 2.53.0",
                "tmux 3.6",
                Some(8_002_884),
            ),
            ("26.04", false, "git version 2.53.0", "tmux 3.6", None),
        ];
        for (distro, exists, git, tmux, free_kb) in table {
            let what = format!("Ubuntu {distro}, work folder there: {exists}");
            let got = super::parse_preflight_output(&fixture(distro, exists));
            // KiB in the output, GiB in the answer; only a folder that is there has a free room
            let free = got.free_disk_gb.map(f64::from);
            let want_free = free_kb.map(|kb| kb as f64 / 1_048_576.0);
            assert_eq!(free.is_some(), want_free.is_some(), "{what}");
            if let (Some(gb), Some(want)) = (free, want_free) {
                assert!((gb - want).abs() < 1e-3, "{what}: {gb}");
            }
            let want = Preflight {
                ok: exists,
                reachable: true,
                git: Some(git.into()),
                tmux: Some(tmux.into()),
                free_disk_gb: got.free_disk_gb,
                reason: (!exists).then(|| "work_missing".to_string()),
                // claude.found=0 and codex.found=windows-interop (a Windows install seen through WSL interop, not a
                // Linux one): both None; nothing measured sign-in
                ..Preflight::default()
            };
            assert_eq!(got, want, "{what}");
        }
    }

    // S-VM-9
    // ok needs the work folder, git and tmux; the reason is the first one that fails, in that order.
    #[test]
    fn parse_preflight_output_reason_is_the_first_failing_item() {
        // (git, tmux, work folder there) -> reason
        let table = [
            (true, true, true, None),
            (false, true, true, Some("no_git")),
            (true, false, true, Some("no_tmux")),
            (false, false, true, Some("no_git")),
            (true, true, false, Some("work_missing")),
            (false, false, false, Some("work_missing")),
        ];
        for (git, tmux, work, reason) in table {
            let what = format!("git {git}, tmux {tmux}, work folder {work}");
            let text = format!(
                "preflight=1\ngit.found={}\ngit.version=git 2.34\ntmux.found={}\ntmux.version=tmux 3.2\nwork.exists={}\n",
                u8::from(git),
                u8::from(tmux),
                u8::from(work)
            );
            let got = super::parse_preflight_output(&text);
            assert_eq!(got.reason.as_deref(), reason, "{what}");
            assert_eq!(got.ok, reason.is_none(), "{what}");
            // no claude and no codex is no reason to fail: the agent of a session is checked when it is created
            assert!(
                got.reachable && got.claude.is_none() && got.codex.is_none(),
                "{what}"
            );
        }
    }

    // S-VM-9
    // `claude` and `codex` count when they run natively on the host: found (1) and a version. Only native tools have a sign-in result.
    #[test]
    fn parse_preflight_output_reads_native_agents_only() {
        let head = "preflight=1\ngit.found=1\ngit.version=git version 2.34.1\ntmux.found=1\ntmux.version=tmux 3.2a\nwork.exists=1\n";
        let with = |lines: &str| super::parse_preflight_output(&format!("{head}{lines}"));

        let got = with(
            "claude.found=1\nclaude.version=2.1.326 (Claude Code)\nclaude.auth_exit=0\ncodex.found=1\ncodex.version=codex-cli 0.166.0\ncodex.auth_exit=0\n",
        );
        assert_eq!(got.claude.as_deref(), Some("2.1.326 (Claude Code)"));
        assert_eq!(got.codex.as_deref(), Some("codex-cli 0.166.0"));
        assert!(got.ok, "{got:?}");
        assert_eq!(got.signed_in.claude, Some(true));
        assert_eq!(got.signed_in.codex, Some(true));

        // a Windows program seen through WSL interop is missing, and so is one that printed no version (a hung one)
        let got = with(
            "claude.found=windows-interop\nclaude.version=2.1.0\nclaude.auth_exit=1\ncodex.found=1\ncodex.version=\ncodex.auth_exit=1\n",
        );
        assert_eq!((got.claude, got.codex), (None, None));
        assert!(got.ok);
    }

    #[test]
    fn preflight_checks_remote_sign_in() {
        let [_, host, _] = remote_hosts(Some("/srv/w"));
        let base = "preflight=1\ngit.found=1\ngit.version=git 2.34\ntmux.found=1\ntmux.version=tmux 3.2\nwork.exists=1\n";
        let cli = |name: &str, status: Option<u8>| {
            status
                .map(|exit| {
                    format!("{name}.found=1\n{name}.version=1.0\n{name}.auth_exit={exit}\n")
                })
                .unwrap_or_default()
        };
        let cases = [
            (Some(0), Some(0), Some(true), Some(true)),
            (Some(1), Some(0), Some(false), Some(true)),
            (Some(0), Some(1), Some(true), Some(false)),
            (None, None, None, None),
            (Some(124), Some(0), None, Some(true)),
            (Some(0), Some(2), Some(true), None),
        ];
        for (claude, codex, want_claude, want_codex) in cases {
            let stdout = format!("{base}{}{}", cli("claude", claude), cli("codex", codex));
            let got = preflight_with(&host, |_, _| Some(answer(&stdout)), || None).unwrap();
            assert_eq!(
                (
                    got.ok,
                    got.signed_in.claude,
                    got.signed_in.codex,
                    got.reason.as_deref()
                ),
                (true, want_claude, want_codex, None),
                "status codes: Claude {claude:?}, Codex {codex:?}"
            );
        }
    }

    #[test]
    fn agent_ready_checks_only_the_selected_agent() {
        use crate::model::AgentKind;

        for (agent, missing, signed_out, unknown) in [
            (
                AgentKind::Claude,
                "no_claude",
                "claude_not_signed_in",
                "claude_sign_in_unknown",
            ),
            (
                AgentKind::Codex,
                "no_codex",
                "codex_not_signed_in",
                "codex_sign_in_unknown",
            ),
        ] {
            for (installed, status, want) in [
                (true, Some(true), Ok(())),
                (true, Some(false), Err(signed_out)),
                (true, None, Err(unknown)),
                (false, Some(true), Err(missing)),
            ] {
                let mut preflight = Preflight {
                    claude: Some("Claude 1.0".into()),
                    codex: Some("Codex 1.0".into()),
                    signed_in: SignedIn {
                        claude: Some(false),
                        codex: Some(false),
                    },
                    ..Preflight::default()
                };
                match agent {
                    AgentKind::Claude => {
                        preflight.claude = installed.then(|| "Claude 1.0".into());
                        preflight.signed_in.claude = status;
                    }
                    AgentKind::Codex => {
                        preflight.codex = installed.then(|| "Codex 1.0".into());
                        preflight.signed_in.codex = status;
                    }
                    AgentKind::Blank => unreachable!(),
                }
                assert_eq!(agent_ready(&preflight, agent), want, "{agent:?}");
                assert_eq!(agent_ready(&preflight, AgentKind::Blank), Ok(()));
            }
        }
    }

    #[test]
    fn preflight_script_discards_sign_in_output() {
        let home = tempfile::tempdir().unwrap();
        let wrapper = r#"
mkdir -p "$HOME/.local/bin" || exit 2
for cli in git tmux claude codex; do
    cat >"$HOME/.local/bin/$cli" <<'FAKE'
#!/bin/sh
case "${0##*/}:$1:$2" in
    *:--version:|tmux:-V:) printf '%s\n' 'fixture 1.0'; exit 0 ;;
    claude:auth:status|codex:login:status)
        echo fake-private-stdout
        echo fake-private-stderr >&2
        [ "${0##*/}" = codex ]
        ;;
    *) exit 2 ;;
esac
FAKE
    chmod +x "$HOME/.local/bin/$cli" || exit 2
done
exec sh -c "$T_PREFLIGHT" sh "$HOME" docker
"#;
        let result = crate::hosts::conversation::tests::run_sh(
            home.path(),
            wrapper,
            &[("T_PREFLIGHT", PREFLIGHT_SCRIPT)],
        );
        assert!(result.status.success());
        let stdout = String::from_utf8(result.stdout).unwrap();
        assert!(!stdout.contains("fake-private-stdout"));
        assert!(!String::from_utf8_lossy(&result.stderr).contains("fake-private-stderr"));
        let got = super::parse_preflight_output(&stdout);
        assert_eq!(got.signed_in.claude, Some(false));
        assert_eq!(got.signed_in.codex, Some(true));
    }

    fn preflight_with_fake_shell(mode: &str) -> String {
        let home = tempfile::tempdir().unwrap();
        let output = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"
PATH=/usr/bin:/bin
mkdir -p "$HOME/rc bin" "$HOME/.local/bin" || exit 2
for tool in git tmux claude codex; do
    cat >"$HOME/rc bin/$tool" <<'STUB'
#!/bin/sh
case "$1" in --version|-V) echo 'rc fixture 1.0';; esac
STUB
    chmod +x "$HOME/rc bin/$tool" || exit 2
done
cat >"$HOME/rc" <<'RC'
PATH="$HOME/rc bin:$PATH"; export PATH
RC
cat >"$HOME/login" <<'LOGIN'
#!/bin/sh
[ "$1:$2:$3" = '-i:-l:-c' ] || exit 2
if [ "$T_MODE" = hang ]; then sleep 20; fi
if [ "$T_MODE" = noise ]; then echo 'path.source=bogus before'; fi
if [ "$T_MODE" = terminal ]; then stty -echo </dev/tty 2>/dev/null || :; fi
. "$HOME/rc"
/bin/sh -c "$4" || exit 2
if [ "$T_MODE" = noise ]; then echo 'claude.found=0 after'; fi
LOGIN
chmod +x "$HOME/login" || exit 2
export SHELL="$HOME/login"
if [ "$T_MODE" = hang ]; then
    cp "$HOME/rc bin/claude" "$HOME/.local/bin/claude"
    cp "$HOME/rc bin/codex" "$HOME/.local/bin/codex"
fi
if [ "$T_MODE" = terminal ]; then
    if ! command -v script >/dev/null 2>&1; then
        echo 'skip: no script utility for pseudo-terminal test'
        exit 0
    fi
    exec timeout -k 2 10 script -qec 'exec sh -c "$T_PREFLIGHT" sh "$HOME"' /dev/null </dev/null
fi
exec sh -c "$T_PREFLIGHT" sh "$HOME"
"#,
            &[("T_PREFLIGHT", PREFLIGHT_SCRIPT), ("T_MODE", mode)],
        );
        assert!(
            output.status.success(),
            "preflight fixture exited with {}",
            output.status
        );
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn preflight_finds_cli_on_rc_path() {
        let stdout = preflight_with_fake_shell("normal");
        let got = super::parse_preflight_output(&stdout);
        assert_eq!(got.claude.as_deref(), Some("rc fixture 1.0"));
        assert_eq!(got.codex.as_deref(), Some("rc fixture 1.0"));
        assert!(stdout.lines().any(|line| line == "path.source=shell"));
    }

    #[test]
    fn preflight_path_probe_survives_a_controlling_terminal() {
        let start = std::time::Instant::now();
        let stdout = preflight_with_fake_shell("terminal");
        if stdout.trim() == "skip: no script utility for pseudo-terminal test" {
            eprintln!("{}", stdout.trim());
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(stdout.lines().any(|line| line == "path.source=shell"));
        assert_eq!(
            super::parse_preflight_output(&stdout).claude.as_deref(),
            Some("rc fixture 1.0")
        );
    }

    #[test]
    fn preflight_script_runs_probe_in_new_session() {
        assert!(PREFLIGHT_SCRIPT.contains("setsid -w"));
        assert!(PREFLIGHT_SCRIPT.contains("timeout --foreground"));
    }

    #[test]
    fn preflight_ignores_rc_noise() {
        let stdout = preflight_with_fake_shell("noise");
        assert_eq!(
            super::parse_preflight_output(&stdout).claude.as_deref(),
            Some("rc fixture 1.0")
        );
        assert!(stdout.lines().any(|line| line == "path.source=shell"));
        assert!(!stdout.contains("bogus before") && !stdout.contains("0 after"));
    }

    #[test]
    fn preflight_falls_back_when_shell_hangs() {
        let start = std::time::Instant::now();
        let stdout = preflight_with_fake_shell("hang");
        assert!(start.elapsed() >= Duration::from_secs(4));
        assert!(start.elapsed() < Duration::from_secs(15));
        assert_eq!(
            super::parse_preflight_output(&stdout).claude.as_deref(),
            Some("rc fixture 1.0")
        );
        assert!(stdout.lines().any(|line| line == "path.source=fallback"));
    }

    #[test]
    fn preflight_path_cache_reused_and_invalidated() {
        let mut host = wsl("path-cache-fixture");
        host.work_root = Some("/srv/work".into());
        let path = "/opt/rc bin:/usr/bin:/bin";
        let stdout = format!("preflight=1\npath.source=shell\npath.value={path}\nwork.exists=1\n");
        preflight_with(
            &host,
            |_, args| {
                assert_eq!(args.last().unwrap(), "/srv/work");
                Some(answer(&stdout))
            },
            || None,
        )
        .unwrap();
        assert_eq!(path_env(&host), Some(format!("PATH={path}")));
        preflight_with(
            &host,
            |_, args| {
                assert_eq!(
                    &args[args.len() - 2..],
                    [OsString::from("shell"), OsString::from(path)]
                );
                Some(answer(&stdout))
            },
            || None,
        )
        .unwrap();

        forget_path(&host.id);
        assert_eq!(path_env(&host), None);
        preflight_with(
            &host,
            |_, args| {
                assert_eq!(args.last().unwrap(), "/srv/work");
                Some(answer(&stdout))
            },
            || None,
        )
        .unwrap();
        host.work_root = Some("/srv/new-work".into());
        assert_eq!(path_env(&host), None);
        forget_path(&host.id);
    }

    // S-VM-9
    // Anything that is not the answer of the preflight script is `bad_output`.
    #[test]
    fn parse_preflight_output_bad_output() {
        // no `preflight=1` line: not the script, whatever else it prints
        for text in ["", "garbage", "preflight=0\nwork.exists=1\n"] {
            let want = Preflight {
                reason: Some("bad_output".into()),
                ..Preflight::default()
            };
            assert_eq!(super::parse_preflight_output(text), want, "{text:?}");
        }
        // the script ran, but its answer stops before `work.exists` or does not say 0 or 1: reached, and still bad
        for text in ["preflight=1\n", "preflight=1\nwork.exists=2\n"] {
            let got = super::parse_preflight_output(text);
            assert!(got.reachable && !got.ok, "{text:?}");
            assert_eq!(got.reason.as_deref(), Some("bad_output"), "{text:?}");
        }
    }

    // S-VM-9
    // What a host prints is data: line ends, unknown keys, noise, a repeated key, odd or huge values.
    #[test]
    fn parse_preflight_output_is_data_not_trusted() {
        let text = fixture("22.04", true);
        let want = super::parse_preflight_output(&text);
        assert!(want.ok, "{want:?}");

        // CRLF, keys of a newer script, noise lines and blank lines change nothing
        assert_eq!(
            super::parse_preflight_output(&text.replace('\n', "\r\n")),
            want
        );
        let noisy = format!("Welcome to the box\nsome=thing\n=\n\n{text}new.key=1\nmore noise");
        assert_eq!(super::parse_preflight_output(&noisy), want);

        // a key printed twice: the later line wins (a banner comes before the script's own lines)
        let got = super::parse_preflight_output(&format!("{text}work.exists=0\n"));
        assert_eq!(got.reason.as_deref(), Some("work_missing"));

        // a version is one short line of printable text
        let long = "x".repeat(10_000);
        let odd = format!(
            "preflight=1\ngit.found=1\ngit.version={long}\ntmux.found=1\ntmux.version=  tmux\t3.2a\u{1b}[31m  \nwork.exists=1\n"
        );
        let got = super::parse_preflight_output(&odd);
        assert_eq!(got.git, Some("x".repeat(MAX_VERSION_CHARS)));
        assert_eq!(got.tmux.as_deref(), Some("tmux3.2a[31m"));

        // lines past the cap are not read: a flood cannot move the answer
        let flood = format!(
            "preflight=1\n{}work.exists=1\n",
            "noise\n".repeat(MAX_LINES)
        );
        let got = super::parse_preflight_output(&flood);
        assert_eq!(got.reason.as_deref(), Some("bad_output"));

        // free room: a whole number of KiB, and only of a folder that is there
        let free = |free_kb: &str, exists: u8| {
            let text = format!("preflight=1\nwork.exists={exists}\nwork.free_kb={free_kb}\n");
            super::parse_preflight_output(&text).free_disk_gb
        };
        assert_eq!(free("1048576", 1), Some(1.0));
        assert_eq!((free("abc", 1), free("-5", 1)), (None, None));
        assert_eq!(free("1048576", 0), None);
    }

    // S-VM-9
    // A host that does not answer fails the preflight, with a code, and is never `ok`.
    #[test]
    fn fails_closed_on_timeout() {
        // a stopped distro takes 2.2 s to start (PROTOCOLS answer 1) and a silent ssh host 8 s (ConnectTimeout=8)
        assert!(PREFLIGHT_TIMEOUT > Duration::from_millis(2_200 + 8_000));
        for host in remote_hosts(Some("/srv/w")) {
            let asked = Cell::new(false);
            let run = |_: &Path, _: &[OsString]| {
                asked.set(true);
                None
            };
            let got = preflight_with(&host, run, || Some(25.0)).unwrap();
            let want = Preflight {
                reason: Some("timeout".into()),
                ..Preflight::default()
            };
            assert!(asked.get(), "{:?}: the command was never run", host.kind);
            assert_eq!(got, want, "{:?}", host.kind);
        }
    }

    // S-UB-3
    // A spent gate budget is an error of its own for a restore (which reports a timeout), and the same `timeout` answer as
    // ever for every other caller; no other failure is ever more than the answer.
    #[test]
    fn preflight_spent_budget_is_an_error_only_for_a_restore() {
        for host in remote_hosts(Some("/srv/w")) {
            let timeout = Preflight {
                reason: Some("timeout".into()),
                ..Preflight::default()
            };
            for restore in [false, true] {
                let spent = preflight_via(&host, restore, |_, _| Err(CoreError::DeadlineExceeded));
                if restore {
                    assert!(matches!(spent, Err(CoreError::DeadlineExceeded)));
                } else {
                    assert_eq!(spent.unwrap(), timeout, "{:?}", host.kind);
                }
                for other in [Ok(None), Err(CoreError::Process("no start".into()))] {
                    assert_eq!(
                        preflight_via(&host, restore, |_, _| other).unwrap(),
                        timeout
                    );
                }
            }
        }
    }

    // S-VM-9
    // `ssh` ends with 255 when it cannot connect, `wsl.exe` with 0xFFFFFFFF for a distro that is not there, `docker exec`
    // with an error for a container that does not run: a command that did not end well is never believed, whatever it
    // printed.
    #[test]
    fn preflight_unreachable_when_the_command_fails() {
        for host in remote_hosts(Some("/srv/w")) {
            let failed = Captured {
                success: false,
                stdout: fixture("22.04", true),
                stderr: "ssh: connect to host build-box port 22: Connection timed out".into(),
            };
            let got = preflight_with(&host, |_, _| Some(failed), || Some(25.0)).unwrap();
            let want = Preflight {
                reason: Some("unreachable".into()),
                ..Preflight::default()
            };
            assert_eq!(got, want, "{:?}", host.kind);
        }
    }

    // S-VM-9
    // The work folder is one whole word of the command, and the script is the constant: nothing of the folder is
    // spliced into a shell text. The answer, with the stderr warning of a cold start, passes.
    #[test]
    fn preflight_runs_the_host_argv() {
        for work in ["/srv/w", "/srv/it's $(id) `id`; here", "/srv/\"q\" && *"] {
            for host in remote_hosts(Some(work)) {
                let seen = RefCell::new(Vec::new());
                let run = |_: &Path, args: &[OsString]| {
                    *seen.borrow_mut() = args.to_vec();
                    Some(answer(&fixture("22.04", true)))
                };
                let got = preflight_with(&host, run, || Some(25.0)).unwrap();
                assert!(got.ok, "{:?}: {got:?}", host.kind);
                let args: Vec<String> = seen
                    .take()
                    .iter()
                    .map(|a| a.to_string_lossy().into())
                    .collect();
                let last = args.last().map_or("", String::as_str);
                if host.kind == HostKind::Ssh {
                    // one command line of quoted words
                    assert!(
                        last.ends_with(&format!(" {} 'ssh'", sh_quote(work))),
                        "{work}"
                    );
                    assert!(last.contains(&sh_quote(PREFLIGHT_SCRIPT)), "{work}");
                } else {
                    // one argument per word
                    if host.kind == HostKind::Docker {
                        assert_eq!(last, "docker");
                        assert_eq!(args[args.len() - 2], work);
                    } else {
                        assert_eq!(last, work, "{:?}", host.kind);
                    }
                    assert!(
                        args.iter().any(|a| a == PREFLIGHT_SCRIPT),
                        "{:?}",
                        host.kind
                    );
                }
            }
        }
    }

    // S-VM-9
    // A stored row is not trusted (`host_from_row` checks nothing): what `host_argv` refuses is an error, and nothing runs.
    #[test]
    fn preflight_refuses_what_host_argv_refuses() {
        let host = Host {
            target: Some("-oProxyCommand=x".into()),
            work_root: Some("/srv/w".into()),
            ..ssh("a")
        };
        let started = Cell::new(false);
        let run = |_: &Path, _: &[OsString]| {
            started.set(true);
            None
        };
        let err = preflight_with(&host, run, || None).unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)), "{err:?}");
        assert!(!started.get(), "a process was started");
    }

    // S-VM-9
    // Where there is nothing to ask, nothing is started: this computer has no preflight, and a host without a valid work
    // folder cannot say whether the folder is there.
    #[test]
    fn preflight_starts_no_process_when_it_cannot_ask() {
        let local = Host {
            kind: HostKind::Local,
            work_root: Some("/srv/w".into()),
            ..wsl("Ubuntu")
        };
        let mut cases = vec![(local, "local_host")];
        for work in [None, Some(""), Some("work"), Some("/a/../b")] {
            cases.extend(remote_hosts(work).map(|host| (host, "no_work_root")));
        }
        for (host, reason) in cases {
            let what = format!("{:?} {:?}", host.kind, host.work_root);
            let started = Cell::new(false);
            let run = |_: &Path, _: &[OsString]| {
                started.set(true);
                None
            };
            let got = preflight_with(&host, run, || Some(25.0)).unwrap();
            let want = Preflight {
                reason: Some(reason.into()),
                ..Preflight::default()
            };
            assert!(!started.get(), "{what}: a process was started");
            assert_eq!(got, want, "{what}");
        }
    }

    // S-VM-9
    // `df` of a WSL distro is the virtual disk (977 GB free here against 25 GiB left on C:): the room is the smaller of it
    // and the Windows drive. SSH and Docker hosts have the plain `df` of the work folder and never ask Windows.
    #[test]
    fn preflight_wsl_free_disk_is_the_smaller_one() {
        let df = super::parse_preflight_output(&fixture("22.04", true))
            .free_disk_gb
            .unwrap();
        assert!(df > 900.0, "{df}");
        // (the free room in the answer, whether the Windows drive was read)
        let room = |host: &Host, drive: Option<f32>| {
            let asked = Cell::new(false);
            let read_drive = || {
                asked.set(true);
                drive
            };
            let run = |_: &Path, _: &[OsString]| Some(answer(&fixture("22.04", true)));
            let got = preflight_with(host, run, read_drive).unwrap();
            (got.free_disk_gb, asked.get())
        };

        let [distro, ssh_host, docker_host] = remote_hosts(Some("/srv/w"));
        assert_eq!(
            room(&distro, Some(25.2)),
            (Some(25.2), true),
            "the drive holds less"
        );
        assert_eq!(
            room(&distro, Some(2000.0)),
            (Some(df), true),
            "df holds less"
        );
        // an unknown drive is an unknown room, never the df figure that overstates
        assert_eq!(room(&distro, None), (None, true));
        for host in [ssh_host, docker_host] {
            assert_eq!(
                room(&host, Some(25.2)),
                (Some(df), false),
                "{:?}",
                host.kind
            );
        }
    }

    // S-VM-9
    // Distro BasePath can use another drive or a verbatim Windows prefix.
    #[test]
    fn windows_drive_of_a_path() {
        let disk = |mount: &str, free_gb| DiskUsage {
            mount: mount.into(),
            free_gb,
            total_gb: 500.0,
        };
        let disks = [disk("C:", 25.2), disk("D:", 49.0)];
        let table = [
            (r"C:\Users\demo\AppData\Local", Some(25.2)),
            (r"d:\wsl", Some(49.0)),
            (r"\\?\D:\WSL imported", Some(49.0)),
            (r"D:relative", None),
            (r"E:\x", None),
            (r"\\server\share\x", None),
        ];
        for (path, want) in table {
            assert_eq!(drive_free_gb(path, &disks), want, "{path:?}");
        }
    }

    // S-VM-9
    // The script is a constant that every remote kind accepts: ssh refuses a word with a backslash, and a CR or a NUL
    // would reach `sh`.
    #[test]
    fn preflight_script_is_a_constant_every_host_accepts() {
        assert!(!PREFLIGHT_SCRIPT.is_empty() && PREFLIGHT_SCRIPT.is_ascii());
        assert!(!PREFLIGHT_SCRIPT.contains(['\\', '\r', '\0']));
        for host in remote_hosts(Some("/srv/w")) {
            let args = ["-c", PREFLIGHT_SCRIPT, "sh", "/srv/w"];
            assert!(
                host_argv(&host, None, "sh", &args).is_ok(),
                "{:?}",
                host.kind
            );
        }
    }

    // S-VM-9
    // The host is looked up by id in the database: a host that is not there is an error, and this computer has no
    // preflight.
    #[test]
    fn host_service_preflight_looks_the_host_up() {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        let err = svc.preflight("ssh:nope").unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");
        let local = svc.preflight("local").unwrap();
        assert_eq!(local.reason.as_deref(), Some("local_host"));
    }
}
