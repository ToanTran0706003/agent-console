//! Read-only SSH reboot preflight. No reboot is sent here.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    exec::host_argv,
    gate::{HostGate, Priority},
};
use crate::model::{Host, HostKind, Session, SessionMode, SessionState};
use std::{
    cell::RefCell,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RebootPermission {
    Root,
    Sudo,
    SudoNeedsPassword,
    Denied,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DirtyWorktree {
    pub session_id: Option<String>,
    pub path: String,
    pub uncommitted: u32,
    pub not_on_remote: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RebootCheck {
    pub host_id: String,
    pub allowed: bool,
    pub reason: Option<String>,
    pub permission: RebootPermission,
    pub sudoers_hint: Option<String>,
    pub sessions: Vec<String>,
    pub working: Vec<String>,
    pub live_tmux: u32,
    pub dirty: Vec<DirtyWorktree>,
    pub reboot_required: Option<bool>,
    pub updates: Option<u32>,
    pub security_updates: Option<u32>,
    #[ts(type = "number")]
    pub checked_at_ms: u64,
}

pub const REBOOT_CHECK_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "uid=$(id -u) || exit 97\n",
    "user=$(id -un) || exit 97\n",
    "echo @@uid; echo \"$uid\"\n",
    "echo @@user; echo \"$user\"\n",
    "echo @@sudo\n",
    "if [ \"$uid\" = 0 ]; then code=0; else sudo -n -l reboot 2>&1; code=$?; fi\n",
    "echo; echo @@code; echo \"$code\"; echo @@end\n",
);

// Same Ubuntu file assumptions as health.rs, without its unrelated system/unit reads.
// Empty sections let the existing pure health parser decode just these safety fields.
pub const REBOOT_STATUS_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "echo @@boot; echo @@os; echo @@reboot\n",
    "if [ -r /var/run/reboot-required ]; then echo 1; else echo 0; fi\n",
    "echo; echo @@updates\n",
    "if [ -r /var/lib/update-notifier/updates-available ]; then cat /var/lib/update-notifier/updates-available; else echo @@missing; fi\n",
    "echo; echo @@failed; echo @@df; echo @@end\n",
);

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const REBOOT_PATHS: [&str; 2] = ["/usr/sbin/reboot", "/sbin/reboot"];
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const PASSWORD_REQUIRED: &str = "sudo: a password is required";

fn probe_sections(stdout: &str) -> Option<(u32, &str, &str, i32)> {
    let text = stdout.trim().strip_prefix("@@uid\n")?;
    let (uid, text) = text.split_once("\n@@user\n")?;
    let (user, text) = text.split_once("\n@@sudo\n")?;
    let (sudo, text) = text
        .strip_prefix("@@code\n")
        .map(|text| ("", text))
        .or_else(|| text.split_once("\n@@code\n"))?;
    let code = text.strip_suffix("\n@@end")?.parse().ok()?;
    if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_digit()) || !valid_user(user) {
        return None;
    }
    Some((uid.parse().ok()?, user, sudo.trim(), code))
}

/// A failed/truncated transport never grants permission. sudo's command-only listing is
/// accepted only with exit zero; a NOPASSWD rule must be the entire listing.
pub fn parse_sudo_l(stdout: &str, code: Option<i32>) -> RebootPermission {
    let (text, code) = if stdout.starts_with("@@uid") {
        if code != Some(0) {
            return RebootPermission::Unknown;
        }
        let Some((uid, _, sudo, sudo_code)) = probe_sections(stdout) else {
            return RebootPermission::Unknown;
        };
        if uid == 0 {
            return if sudo.is_empty() && sudo_code == 0 {
                RebootPermission::Root
            } else {
                RebootPermission::Unknown
            };
        }
        (sudo, Some(sudo_code))
    } else {
        (stdout.trim(), code)
    };
    match code {
        Some(0) if REBOOT_PATHS.contains(&text) => RebootPermission::Sudo,
        Some(0)
            if {
                ["(root) NOPASSWD: ", "(ALL) NOPASSWD: "]
                    .iter()
                    .any(|prefix| {
                        text.strip_prefix(prefix)
                            .is_some_and(|path| REBOOT_PATHS.contains(&path))
                    })
            } =>
        {
            RebootPermission::Sudo
        }
        Some(1) if text == PASSWORD_REQUIRED => RebootPermission::SudoNeedsPassword,
        Some(1) if denied_listing(text) => RebootPermission::Denied,
        _ => RebootPermission::Unknown,
    }
}

fn denied_listing(text: &str) -> bool {
    let Some((user, rest)) = text
        .strip_prefix("Sorry, user ")
        .and_then(|s| s.split_once(" is not allowed to execute '"))
    else {
        return false;
    };
    let Some((path, hostname)) = rest.split_once("' as root on ") else {
        return false;
    };
    let Some(hostname) = hostname.strip_suffix('.') else {
        return false;
    };
    valid_user(user)
        && REBOOT_PATHS.contains(&path)
        && !hostname.is_empty()
        && hostname
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn valid_user(user: &str) -> bool {
    let bytes = user.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || *b == b'_')
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Process-wide monotonic clock shared by the preflight and T15's age rule.
pub fn monotonic_ms() -> u64 {
    static BASE: OnceLock<Instant> = OnceLock::new();
    BASE.get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn check_with(
    host: &Host,
    sessions: &[Session],
    probe: impl FnOnce() -> (String, Option<i32>),
    mut git: impl FnMut(&str, &[&str]) -> Option<String>,
    mut tmux: impl FnMut(&Session) -> bool,
    health: impl FnOnce() -> Option<super::health::HostHealth>,
) -> RebootCheck {
    let mut check = RebootCheck {
        host_id: host.id.clone(),
        allowed: false,
        reason: None,
        permission: RebootPermission::Unknown,
        sudoers_hint: None,
        sessions: vec![],
        working: vec![],
        live_tmux: 0,
        dirty: vec![],
        reboot_required: None,
        updates: None,
        security_updates: None,
        checked_at_ms: monotonic_ms(),
    };
    if host.kind != HostKind::Ssh || !host.enabled {
        check.reason = Some(
            if host.kind != HostKind::Ssh {
                "ssh_only"
            } else {
                "host_disabled"
            }
            .into(),
        );
        return check;
    }
    let (stdout, code) = probe();
    check.permission = parse_sudo_l(&stdout, code);
    check.reason = match check.permission {
        RebootPermission::Root | RebootPermission::Sudo => None,
        RebootPermission::SudoNeedsPassword => Some("sudo_needs_password".into()),
        RebootPermission::Denied => Some("permission_denied".into()),
        RebootPermission::Unknown => Some("permission_unknown".into()),
    };
    if code == Some(0) && check.permission != RebootPermission::Root {
        check.sudoers_hint = probe_sections(&stdout).and_then(|(_, user, _, _)| {
            valid_user(user).then(|| format!("{user} ALL=(root) NOPASSWD: /usr/sbin/reboot"))
        });
    }
    for s in sessions.iter().filter(|s| s.host_id == host.id) {
        check.sessions.push(s.id.clone());
        if s.state == SessionState::Working {
            check.working.push(s.id.clone());
        }
        if tmux(s) {
            check.live_tmux += 1;
        }
        let Some(worktree) = &s.worktree else {
            continue;
        };
        if check.dirty.iter().any(|d| d.path == worktree.path) {
            continue;
        }
        let status = git(&worktree.path, &["status", "--porcelain=v2"]);
        // The interface has no unknown uncommitted count: refuse a partial check.
        if status.is_none() && check.reason.is_none() {
            check.reason = Some("git_status_failed".into());
        }
        let uncommitted = status
            .as_deref()
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                ["1 ", "2 ", "u ", "? "]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
            })
            .count() as u32;
        let not_on_remote = git(
            &worktree.path,
            &["rev-list", "--count", "HEAD", "--not", "--remotes"],
        )
        .and_then(|s| s.trim().parse().ok());
        check.dirty.push(DirtyWorktree {
            session_id: Some(s.id.clone()),
            path: worktree.path.clone(),
            uncommitted,
            not_on_remote,
        });
    }
    if let Some(health) = health() {
        check.reboot_required = health.reboot_required;
        check.updates = health.updates;
        check.security_updates = health.security_updates;
    }
    check.allowed = check.reason.is_none();
    check
}

/// The transport seam sees every argv built by the production preflight.
fn reboot_check_with(
    host: &Host,
    sessions: &[Session],
    send: impl FnMut(
        std::process::Command,
        Priority,
    ) -> crate::Result<Option<(crate::proc::Captured, Option<i32>)>>,
) -> RebootCheck {
    let send = RefCell::new(send);
    let run = |argv: crate::Result<(std::path::PathBuf, Vec<std::ffi::OsString>)>| {
        let (program, args) = argv.ok()?;
        let mut command = crate::proc::cmd(program);
        command.args(args).stdin(std::process::Stdio::null());
        send.borrow_mut()(command, Priority::User).ok().flatten()
    };
    check_with(
        host,
        sessions,
        || match run(host_argv(
            host,
            None,
            "sh",
            &["-c", REBOOT_CHECK_SCRIPT, "sh"],
        )) {
            Some((captured, code)) => (captured.stdout, code),
            _ => (String::new(), None),
        },
        |path, args| {
            let argv = crate::git::Runner::Host(host.clone())
                .git_argv(Path::new(path), args)
                .map_err(crate::CoreError::from);
            run(argv)
                .filter(|(_, code)| *code == Some(0))
                .map(|(captured, _)| captured.stdout)
        },
        |s| {
            if s.mode != SessionMode::Terminal || s.worktree.is_none() {
                return false;
            }
            let Ok(id) = uuid::Uuid::parse_str(&s.id) else {
                return false;
            };
            if id.hyphenated().to_string() != s.id {
                return false;
            }
            let socket = format!("ac-{}", s.id);
            let target = format!("=ac-{}", &id.simple().to_string()[24..]);
            run(host_argv(
                host,
                None,
                "tmux",
                &["-L", &socket, "has-session", "-t", &target],
            ))
            .is_some_and(|(_, code)| code == Some(0))
        },
        || {
            run(host_argv(
                host,
                None,
                "sh",
                &["-c", REBOOT_STATUS_SCRIPT, "sh"],
            ))
            .filter(|(_, code)| *code == Some(0))
            .and_then(|(captured, _)| super::health::parse_health(&captured.stdout))
        },
    )
}

impl crate::Core {
    pub fn reboot_check(&self, host_id: String) -> crate::Result<RebootCheck> {
        let host = self.hosts.get(&host_id)?;
        let sessions = self.sessions.list()?;
        Ok(reboot_check_with(&host, &sessions, |command, priority| {
            HostGate::global().run_with_code(&host.id, priority, None, command, CHECK_TIMEOUT)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HostKind, SessionState};

    fn host(kind: HostKind) -> Host {
        Host {
            id: "ssh:demo".into(),
            kind,
            name: "Demo".into(),
            distro: None,
            target: Some("demo".into()),
            work_root: Some("/srv/work".into()),
            enabled: true,
        }
    }

    fn session(id: &str, path: &str) -> Session {
        serde_json::from_value(serde_json::json!({
            "id": id, "project_id": "p", "worktree": {"id":"wt", "repo_id":"r", "path":path,"branch":"demo","base_ref":"main"},
            "cwd":path, "host_id":"ssh:demo", "account_id":null,"parent_id":null,
            "title":"Demo","creature":"cat","auto_named":false,"agent":"claude","mode":"terminal",
            "state":"working","work_status":"todo","note":"","pinned":false,"ticket":null,"unread":false,
            "last_seen_seq":null,"created_at":"","updated_at":"","permission_mode":"ask",
            "model":null,"effort":null,"context_usage":null,"cost_usd":null
        })).unwrap()
    }

    // S-UB-7
    #[test]
    fn reboot_refuses_local_wsl_docker() {
        for kind in [
            HostKind::Local,
            HostKind::Wsl,
            HostKind::Docker,
            HostKind::Ssh,
        ] {
            let mut host = host(kind);
            if kind == HostKind::Ssh {
                host.enabled = false;
            }
            let c = check_with(
                &host,
                &[],
                || panic!("must not probe"),
                |_, _| panic!("must not git"),
                |_| panic!("must not tmux"),
                || panic!("must not read health"),
            );
            assert!(!c.allowed);
            assert_eq!(
                c.reason.as_deref(),
                Some(if kind == HostKind::Ssh {
                    "host_disabled"
                } else {
                    "ssh_only"
                })
            );
        }
    }

    // S-UB-7
    #[test]
    fn parse_sudo_l_table() {
        for (text, code, expected) in [
            (
                "@@uid\n0\n@@user\nroot\n@@sudo\n/usr/sbin/reboot\n@@code\n0\n@@end",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                "@@uid\n0\n@@user\nroot\n@@sudo\n\n@@code\n1\n@@end",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                "junk\n(root) NOPASSWD: /usr/sbin/reboot",
                Some(0),
                RebootPermission::Unknown,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt"),
                Some(0),
                RebootPermission::Root,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt"),
                Some(0),
                RebootPermission::Sudo,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt"),
                Some(0),
                RebootPermission::SudoNeedsPassword,
            ),
            (
                include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-denied.txt"),
                Some(0),
                RebootPermission::Denied,
            ),
            ("garbage", Some(0), RebootPermission::Unknown),
            ("(root) NOPASSWD: /usr/sbin/reboot\njunk", Some(0), RebootPermission::Unknown),
            ("sudo: a password is required\njunk", Some(1), RebootPermission::Unknown),
            ("Sorry, user demo is not allowed to execute '/usr/sbin/reboot' as root on demo-box. junk", Some(1), RebootPermission::Unknown),
            ("@@uid\n0\n@@user\njunk\nroot\n@@sudo\n\n@@code\n0\n@@end", Some(0), RebootPermission::Unknown),
            ("/usr/sbin/reboot", None, RebootPermission::Unknown),
            ("/usr/sbin/reboot", Some(0), RebootPermission::Sudo),
            ("/usr/sbin/reboot", Some(1), RebootPermission::Unknown),
            (
                "sudo: a password is required",
                Some(1),
                RebootPermission::SudoNeedsPassword,
            ),
            (
                "(root) NOPASSWD: /usr/sbin/reboot",
                Some(0),
                RebootPermission::Sudo,
            ),
            (
                "(root) NOPASSWD: /usr/sbin/reboot other",
                Some(0),
                RebootPermission::Unknown,
            ),
            ("@@uid\n0\n@@user\nroot", Some(0), RebootPermission::Unknown),
        ] {
            assert_eq!(parse_sudo_l(text, code), expected);
        }
    }

    // S-UB-7
    #[test]
    fn root_needs_no_sudo() {
        let c = inspect_preflight(&host(HostKind::Ssh), "/srv/work/a", true);
        assert!(c.allowed);
        assert_eq!(c.permission, RebootPermission::Root);
        assert_eq!(c.sudoers_hint, None);
        assert!(REBOOT_CHECK_SCRIPT.contains("if [ \"$uid\" = 0 ]"));
        assert!(
            REBOOT_CHECK_SCRIPT.find("else").unwrap()
                < REBOOT_CHECK_SCRIPT.find("sudo -n -l reboot").unwrap()
        );
    }

    // S-UB-7
    #[test]
    fn dirty_and_unpushed_counted_per_worktree() {
        let mut other = session("other", "/srv/work/other");
        other.host_id = "ssh:other".into();
        let mut idle = session("b", "/srv/work/b");
        idle.state = SessionState::WaitingInput;
        let sessions = [
            session("a", "/srv/work/a"),
            idle,
            session("same", "/srv/work/a"),
            other,
        ];
        let mut calls = Vec::new();
        let c = check_with(
            &host(HostKind::Ssh),
            &sessions,
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt").into(),
                    Some(0),
                )
            },
            |path, args| {
                calls.push((path.to_owned(), args.join(" ")));
                Some(if args[0] == "status" {
                    "1 .M N... 100644 100644 100644 a b demo\n? untracked\n".into()
                } else {
                    "3\n".into()
                })
            },
            |s| s.id == "a",
            || {
                super::super::health::parse_health(include_str!(
                    "../../../../fixtures/protocol/ubuntu/health-2404.txt"
                ))
            },
        );
        assert_eq!(c.sessions, ["a", "b", "same"]);
        assert_eq!(c.working, ["a", "same"]);
        assert_eq!(c.live_tmux, 1);
        assert_eq!(c.dirty.len(), 2);
        assert_eq!(calls.len(), 4);
        assert!(c
            .dirty
            .iter()
            .all(|d| d.uncommitted == 2 && d.not_on_remote == Some(3)));
        assert_eq!(
            (c.reboot_required, c.updates, c.security_updates),
            (Some(true), Some(12), Some(5))
        );
        assert_eq!(
            c.sudoers_hint.as_deref(),
            Some("demo ALL=(root) NOPASSWD: /usr/sbin/reboot")
        );
    }

    // S-UB-7
    #[test]
    fn no_upstream_counts_commits_not_on_remotes() {
        // A real disposable repository with no remote and no upstream: every local
        // commit must be counted, rather than relying on @{upstream} or branch ahead.
        let dir = tempfile::tempdir().unwrap();
        let runner = crate::git::Runner::Local;
        for args in [
            vec!["init", "--initial-branch=main"],
            vec!["config", "user.name", "Demo"],
            vec!["config", "user.email", "demo@example.invalid"],
            vec![
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "demo",
            ],
        ] {
            runner.run_git(dir.path(), &args).unwrap();
        }
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| runner.run_git(dir.path(), args).ok(),
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, Some(1));
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| {
                assert!(
                    args == ["status", "--porcelain=v2"]
                        || args == ["rev-list", "--count", "HEAD", "--not", "--remotes"]
                );
                Some(if args[0] == "status" { "" } else { "5" }.into())
            },
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, Some(5));
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || (String::new(), None),
            |_, args| (args[0] == "status").then(String::new),
            |_| false,
            || None,
        );
        assert_eq!(c.dirty[0].not_on_remote, None);
    }

    // S-UB-7
    #[test]
    fn sudoers_hint_validates_host_user_and_failed_status_refuses() {
        for user in [
            "demo",
            "_demo-1",
            "",
            "Root",
            "1demo",
            "demo ALL=ALL",
            "demo\nroot",
            &"a".repeat(33),
        ] {
            let text = include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt")
                .replace("\ndemo\n", &format!("\n{user}\n"));
            let c = check_with(
                &host(HostKind::Ssh),
                &[],
                || (text, Some(0)),
                |_, _| None,
                |_| false,
                || None,
            );
            assert!(!c.allowed);
            assert_eq!(
                c.sudoers_hint.is_some(),
                ["demo", "_demo-1"].contains(&user)
            );
        }
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into(),
                    Some(0),
                )
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert!(!c.allowed);
        assert_eq!(c.reason.as_deref(), Some("git_status_failed"));
    }

    // S-UB-7
    #[test]
    fn check_never_sends_reboot() {
        inspect_preflight(&host(HostKind::Ssh), "/srv/work/a", false);
    }

    // S-UB-7
    #[test]
    fn reboot_argv_table() {
        assert!(REBOOT_CHECK_SCRIPT.contains("id -u"));
        assert!(REBOOT_CHECK_SCRIPT.contains("id -un"));
        for target in ["demo", "user@demo", "demo-box.lan"] {
            let mut h = host(HostKind::Ssh);
            h.target = Some(target.into());
            for path in ["/srv/work/a", "/srv/work/a b ' ; $(false) [x]"] {
                inspect_preflight(&h, path, false);
            }
        }
    }

    fn inspect_preflight(host: &Host, path: &str, root: bool) -> RebootCheck {
        use super::super::exec::sh_quote;
        let id = "019a9c20-1234-7000-8000-12345678abcd";
        let quote = |words: &[&str]| {
            words
                .iter()
                .map(|w| sh_quote(w))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let expected = [
            quote(&["sh", "-c", REBOOT_CHECK_SCRIPT, "sh"]),
            quote(&[
                "tmux",
                "-L",
                &format!("ac-{id}"),
                "has-session",
                "-t",
                "=ac-5678abcd",
            ]),
            quote(&[
                "sh",
                "-c",
                "cd -- \"$1\" || exit 97; shift; exec \"$@\"",
                "sh",
                path,
                "git",
                "-c",
                "core.fsmonitor=false",
                "status",
                "--porcelain=v2",
            ]),
            quote(&[
                "sh",
                "-c",
                "cd -- \"$1\" || exit 97; shift; exec \"$@\"",
                "sh",
                path,
                "git",
                "-c",
                "core.fsmonitor=false",
                "rev-list",
                "--count",
                "HEAD",
                "--not",
                "--remotes",
            ]),
            quote(&["sh", "-c", REBOOT_STATUS_SCRIPT, "sh"]),
        ];
        let mut sent = 0;
        let c = reboot_check_with(host, &[session(id, path)], |command, priority| {
            assert!(priority == Priority::User);
            assert!(command.get_program() == "ssh.exe");
            let args: Vec<_> = command.get_args().collect();
            let prefix = [
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=8",
                "-o",
                "ServerAliveInterval=10",
                "-o",
                "ServerAliveCountMax=3",
                "-o",
                "ControlMaster=no",
                "-o",
                "ControlPath=none",
                "--",
                host.target.as_deref().unwrap(),
            ];
            assert!(args.len() == prefix.len() + 1);
            assert!(args[..prefix.len()]
                .iter()
                .copied()
                .eq(prefix.iter().map(std::ffi::OsStr::new)));
            assert!(
                args.last().unwrap() == &std::ffi::OsStr::new(&expected[sent]),
                "unexpected preflight argv"
            );
            // Check executable words, not the reboot-required filename/section markers.
            for arg in &args {
                let text = arg
                    .to_string_lossy()
                    .replace("sudo -n -l reboot", "permission-list");
                for word in text.split(|c: char| {
                    c.is_whitespace() || matches!(c, '\'' | '"' | ';' | '(' | ')' | '/')
                }) {
                    assert!(
                        !["reboot", "shutdown", "systemctl", "poweroff", "halt"].contains(&word),
                        "forbidden command in preflight"
                    );
                }
            }
            let stdout = match sent {
                0 if root => {
                    // Inspect the complete root branch of the script actually sent.
                    assert!(args.last().unwrap().to_string_lossy().contains("if [ \"$uid\" = 0 ]; then code=0; else sudo -n -l reboot 2>&1; code=$?; fi"));
                    assert_eq!(REBOOT_CHECK_SCRIPT.matches("sudo ").count(), 1);
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-root.txt").into()
                }
                0 => include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-nopasswd.txt").into(),
                3 => "3".into(),
                4 => "@@boot\n@@os\n@@reboot\n1\n@@updates\n12 updates can be applied immediately.\n5 of these updates are standard security updates.\n@@failed\n@@df\n@@end\n".into(),
                _ => String::new(),
            };
            sent += 1;
            Ok(Some((
                crate::proc::Captured {
                    success: true,
                    stdout,
                    stderr: String::new(),
                },
                Some(0),
            )))
        });
        assert_eq!(sent, expected.len());
        assert!(c.allowed);
        assert_eq!(
            (c.reboot_required, c.updates, c.security_updates),
            (Some(true), Some(12), Some(5))
        );
        c
    }

    // S-UB-7
    #[test]
    fn permission_refusal_survives_git_failure() {
        let c = check_with(
            &host(HostKind::Ssh),
            &[session("a", "/srv/work/a")],
            || {
                (
                    include_str!("../../../../fixtures/protocol/ubuntu/sudo-l-password.txt").into(),
                    Some(0),
                )
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert_eq!(c.reason.as_deref(), Some("sudo_needs_password"));
    }

    // S-UB-7
    #[test]
    fn snapshot_age_starts_before_permission_read() {
        let start = std::cell::Cell::new(0);
        let c = check_with(
            &host(HostKind::Ssh),
            &[],
            || {
                start.set(monotonic_ms());
                std::thread::sleep(Duration::from_millis(30));
                (String::new(), None)
            },
            |_, _| None,
            |_| false,
            || None,
        );
        assert!(
            c.checked_at_ms <= start.get(),
            "snapshot must age from the earliest safety read"
        );
    }
}
