//! Explicit, restricted host preparation.
use crate::{monitor::Preflight, CoreError, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProvisionKey {
    Git,
    Tmux,
    WorkRoot,
    GitIdentity,
    Claude,
    Codex,
    ClaudeSignedIn,
    CodexSignedIn,
    Disk,
    Apt,
    Sudo,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ItemState {
    Ready,
    Missing,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProvisionItem {
    pub key: ProvisionKey,
    pub state: ItemState,
    pub detail: Option<String>,
    pub fixable: bool,
    pub copy_command: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProvisionReport {
    pub host_id: String,
    pub ready: bool,
    pub items: Vec<ProvisionItem>,
}
// No backslashes: host_argv rejects them for SSH transports.
pub const PROVISION_CHECK_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "echo @@git\ngit --version 2>/dev/null | head -n 1\n",
    "echo @@tmux\ntmux -V 2>/dev/null | head -n 1\n",
    "echo @@workroot\n",
    "if [ -d \"$1\" ] && [ -w \"$1\" ]; then echo ok; elif [ ! -e \"$1\" ]; then echo missing; else echo denied; fi\n",
    "echo @@identity\nname=0; email=0\n",
    "git config --global --get user.name >/dev/null 2>&1 && name=1\n",
    "git config --global --get user.email >/dev/null 2>&1 && email=1\n",
    "echo \"name=$name email=$email\"\n",
    "echo @@apt\nif command -v apt-get >/dev/null 2>&1; then echo yes; else echo no; fi\n",
    "echo @@sudo\n",
    "if command -v sudo >/dev/null 2>&1; then\n",
    "    sudo_error=$(sudo -n -l 2>&1 >/dev/null); code=$?\n",
    "    if [ \"$code\" = 0 ]; then echo nopasswd; else\n",
    "        case $sudo_error in *'a password is required'*) echo password;; *) echo none;; esac\n",
    "    fi\n",
    "else echo none; fi\necho @@end\n",
);
pub const PROVISION_SCRIPT: &str = concat!(
    "[ \"$#\" -ge 2 ] || exit 2\n",
    "PACKAGES=; FOLDER=0\n",
    "while [ \"$#\" -gt 1 ]; do\n",
    "    case $1 in\n",
    "        git) PACKAGES=\"$PACKAGES git\";;\n",
    "        tmux) PACKAGES=\"$PACKAGES tmux\";;\n",
    "        work_root) FOLDER=1;;\n",
    "        *) exit 2;;\n",
    "    esac\n    shift\ndone\nWORK_ROOT=$1\n",
    "if [ -n \"$PACKAGES\" ]; then\n",
    "    sudo apt-get update || exit $?\n",
    "    sudo apt-get install -y --no-upgrade $PACKAGES || exit $?\n",
    "fi\n",
    "if [ \"$FOLDER\" = 1 ]; then mkdir -p -- \"$WORK_ROOT\" || exit $?; fi\n",
    "echo 'provision done'\n",
);
pub const COPY_COMMANDS: &[(ProvisionKey, &str)] = &[
    (ProvisionKey::Claude, "curl -fsSL https://claude.ai/install.sh | bash"),
    (ProvisionKey::Codex, "npm install -g @openai/codex"),
    (ProvisionKey::GitIdentity, "git config --global user.name \"<tên của bạn>\"\ngit config --global user.email \"<email>\""),
    (ProvisionKey::ClaudeSignedIn, "claude auth login"),
    (ProvisionKey::CodexSignedIn, "codex login"),
];

pub fn parse_provision(text: &str, preflight: &Preflight) -> ProvisionReport {
    use ItemState::{Missing, Ready, Unknown};
    use ProvisionKey::*;
    // A duplicate, malformed or unfinished frame is never evidence of readiness.
    let mut sections = std::collections::HashMap::<&str, Vec<&str>>::new();
    let mut current = None;
    let mut complete = false;
    let mut valid = true;
    for line in text.lines().map(str::trim) {
        if let Some(key) = line.strip_prefix("@@") {
            if complete || sections.contains_key(key) {
                valid = false;
            }
            if key == "end" {
                complete = true;
                current = None;
            } else {
                sections.insert(key, vec![]);
                current = Some(key);
            }
        } else if let Some(key) = current {
            sections.get_mut(key).unwrap().push(line);
        } else if !line.is_empty() {
            valid = false;
        }
    }
    let section = |key| -> Option<String> {
        (valid && complete)
            .then(|| sections.get(key).map(|s| s.join("\n")))
            .flatten()
    };
    let git = section("git");
    let tmux = section("tmux");
    let root = section("workroot");
    let identity = section("identity");
    let apt = section("apt");
    let sudo = section("sudo");
    let package_fixable =
        apt.as_deref() == Some("yes") && matches!(sudo.as_deref(), Some("nopasswd" | "password"));
    let version_state = |value: &Option<String>, prefix: &str| match value.as_deref() {
        Some("") => Missing,
        Some(s)
            if s.starts_with(prefix)
                && s.len() > prefix.len()
                && !s.contains('\n')
                && !s.chars().any(char::is_control) =>
        {
            Ready
        }
        _ => Unknown,
    };
    let bool_state = |value| match value {
        Some(true) => Ready,
        Some(false) => Missing,
        None => Unknown,
    };
    let cli_state = |value: &Option<String>| {
        if !preflight.reachable {
            Unknown
        } else if value.as_ref().is_some_and(|v| !v.trim().is_empty()) {
            Ready
        } else {
            Missing
        }
    };
    let mut items = Vec::new();
    let mut add = |key, state, detail, fixable| {
        items.push(ProvisionItem {
            key,
            state,
            detail,
            fixable,
            copy_command: COPY_COMMANDS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, s)| (*s).into()),
        });
    };
    let git_state = version_state(&git, "git version ");
    let tmux_state = version_state(&tmux, "tmux ");
    add(
        Git,
        git_state,
        git.filter(|_| git_state == Ready),
        git_state == Missing && package_fixable,
    );
    add(
        Tmux,
        tmux_state,
        tmux.filter(|_| tmux_state == Ready),
        tmux_state == Missing && package_fixable,
    );
    let root_state = match root.as_deref() {
        Some("ok") => Ready,
        Some("missing" | "denied") => Missing,
        _ => Unknown,
    };
    add(
        WorkRoot,
        root_state,
        root.clone().filter(|_| root_state != Unknown),
        root.as_deref() == Some("missing"),
    );
    let identity_state = match identity.as_deref() {
        Some("name=1 email=1") => Ready,
        Some("name=0 email=0" | "name=1 email=0" | "name=0 email=1") => Missing,
        _ => Unknown,
    };
    add(GitIdentity, identity_state, None, false);
    add(Claude, cli_state(&preflight.claude), None, false);
    add(Codex, cli_state(&preflight.codex), None, false);
    add(
        ClaudeSignedIn,
        bool_state(preflight.signed_in.claude),
        None,
        false,
    );
    add(
        CodexSignedIn,
        bool_state(preflight.signed_in.codex),
        None,
        false,
    );
    let disk = preflight
        .free_disk_gb
        .filter(|v| v.is_finite() && *v >= 0.0);
    add(
        Disk,
        if disk.is_some() { Ready } else { Unknown },
        disk.map(|v| format!("{v:.1} GiB")),
        false,
    );
    add(
        Apt,
        match apt.as_deref() {
            Some("yes") => Ready,
            Some("no") => Missing,
            _ => Unknown,
        },
        None,
        false,
    );
    add(
        Sudo,
        match sudo.as_deref() {
            Some("nopasswd" | "password") => Ready,
            Some("none") => Missing,
            _ => Unknown,
        },
        sudo.filter(|s| matches!(s.as_str(), "nopasswd" | "password" | "none")),
        false,
    );
    ProvisionReport {
        host_id: String::new(),
        ready: git_state == Ready && tmux_state == Ready && root_state == Ready,
        items,
    }
}
fn install_keys(items: &[ProvisionKey]) -> Result<Vec<&'static str>> {
    if items.is_empty() {
        return Err(CoreError::Invalid("provision_key".into()));
    }
    items
        .iter()
        .map(|key| match key {
            ProvisionKey::Git => Ok("git"),
            ProvisionKey::Tmux => Ok("tmux"),
            ProvisionKey::WorkRoot => Ok("work_root"),
            _ => Err(CoreError::Invalid("provision_key".into())),
        })
        .collect()
}
impl crate::Core {
    pub fn provision_check(&self, host_id: &str) -> Result<ProvisionReport> {
        use crate::hosts::gate::{ops_log, Priority};
        let host = self.hosts.get(host_id)?;
        if let Err(error) = provision_host(&host) {
            ops_log(host_id, None, "provision_check", "refused");
            return Err(error);
        }
        let preflight = self.hosts.latest_preflight(host_id)?.unwrap_or_default();
        ops_log(host_id, None, "provision_check", "started");
        let result = self.ops().runner.remote(
            &host,
            Priority::User,
            PROVISION_CHECK_SCRIPT,
            &[host.work_root.as_deref().expect("validated root")],
            std::time::Duration::from_secs(30),
        );
        let (text, success) = match result {
            Ok(output) if output.success => (output.stdout, true),
            _ => (String::new(), false),
        };
        let mut report = parse_provision(&text, &preflight);
        report.host_id = host_id.into();
        ops_log(
            host_id,
            None,
            "provision_check",
            if success { "done" } else { "failed" },
        );
        Ok(report)
    }
    pub fn provision_terminal(
        &self,
        host_id: &str,
        items: Vec<ProvisionKey>,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        use crate::hosts::{gate::ops_log, maintenance};
        let keys = install_keys(&items)
            .inspect_err(|_| ops_log(host_id, None, "provision_install", "refused"))?;
        let host = self.hosts.get(host_id)?;
        provision_host(&host)
            .inspect_err(|_| ops_log(host_id, None, "provision_install", "refused"))?;
        let slot = self.ops().guard(host_id, None, super::OpKind::Provision)?;
        let hold = maintenance::hold_for_op(host_id);
        // Work admitted before the hold may have changed a session while the hold drained.
        let working =
            maintenance::working_on(host_id, &self.sessions.list()?, &self.team.queued_leads()?);
        if !working.is_empty() {
            ops_log(host_id, None, "provision_install", "busy");
            return Err(CoreError::Conflict(format!(
                "ops_busy:{}",
                serde_json::to_string(&super::Busy {
                    working,
                    op_running: None,
                    held: false
                })
                .expect("busy serializes")
            )));
        }
        self.terminal.host_provision_terminal(
            &host,
            &keys,
            cols,
            rows,
            on_data,
            Box::new((slot, hold)),
            #[cfg(test)]
            None,
        )
    }
}
fn provision_host(host: &crate::model::Host) -> Result<()> {
    if !host.enabled
        || !matches!(
            host.kind,
            crate::model::HostKind::Wsl | crate::model::HostKind::Ssh
        )
        || !host
            .work_root
            .as_deref()
            .is_some_and(crate::hosts::valid_work_root)
    {
        return Err(CoreError::Invalid("provision_host".into()));
    }
    Ok(())
}

pub(crate) fn terminal_ready(
    host: &crate::model::Host,
    read_running: impl FnOnce() -> Option<Vec<String>>,
) -> Result<()> {
    provision_host(host)?;
    let root = host.work_root.as_deref().expect("validated root");
    if crate::git::posix_path(root)? != root || !crate::recovery::wsl_ready(host, read_running) {
        return Err(CoreError::Invalid("provision_host".into()));
    }
    Ok(())
}

pub(crate) fn terminal_argv(
    host: &crate::model::Host,
    keys: &[&str],
) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>)> {
    let root = host
        .work_root
        .as_deref()
        .ok_or_else(|| CoreError::Invalid("provision_host".into()))?;
    let words: Vec<_> = ["-c", PROVISION_SCRIPT, "sh"]
        .into_iter()
        .chain(keys.iter().copied())
        .chain([root])
        .collect();
    let (program, mut args) = crate::hosts::exec::host_argv(host, None, "sh", &words)?;
    if host.kind == crate::model::HostKind::Ssh {
        args.insert(0, "-tt".into());
    }
    Ok((program, args))
}

#[cfg(test)]
mod tests {
    use super::*;
    const COMPLETE: &str = "@@git\ngit version 2.43\n@@tmux\ntmux 3.4\n@@workroot\nok\n@@identity\nname=1 email=1\n@@apt\nyes\n@@sudo\nnopasswd\n@@end\n";
    fn item(report: &ProvisionReport, key: ProvisionKey) -> &ProvisionItem {
        report
            .items
            .iter()
            .find(|item| item.key == key)
            .expect("checklist item")
    }
    // S-OPS-1
    #[test]
    fn parse_provision_table() {
        let preflight = Preflight {
            reachable: true,
            claude: Some("1.0".into()),
            codex: Some("1.0".into()),
            ..Default::default()
        };
        assert!(parse_provision(COMPLETE, &preflight).ready);
        for (text, state, fixable) in [
            (COMPLETE.replace("tmux 3.4", ""), ItemState::Missing, true),
            (
                COMPLETE.replace("tmux 3.4", "").replace("yes", "no"),
                ItemState::Missing,
                false,
            ),
            (
                COMPLETE
                    .replace("tmux 3.4", "")
                    .replace("nopasswd", "password"),
                ItemState::Missing,
                true,
            ),
            (
                COMPLETE.replace("tmux 3.4", "unreadable"),
                ItemState::Unknown,
                false,
            ),
            (COMPLETE.replace("@@end", ""), ItemState::Unknown, false),
            (
                COMPLETE.replace("@@tmux\ntmux 3.4\n", ""),
                ItemState::Unknown,
                false,
            ),
        ] {
            let report = parse_provision(&text, &preflight);
            assert!(!report.ready);
            assert_eq!(
                (
                    item(&report, ProvisionKey::Tmux).state,
                    item(&report, ProvisionKey::Tmux).fixable
                ),
                (state, fixable)
            );
        }
        assert_eq!(
            item(&parse_provision("", &preflight), ProvisionKey::Git).state,
            ItemState::Unknown
        );
        let denied = parse_provision(&COMPLETE.replace("\nok\n", "\ndenied\n"), &preflight);
        assert!(!item(&denied, ProvisionKey::WorkRoot).fixable);
        let no_sudo = parse_provision(
            &COMPLETE
                .replace("git version 2.43", "")
                .replace("tmux 3.4", "")
                .replace("nopasswd", "none"),
            &preflight,
        );
        assert_eq!(
            item(&no_sudo, ProvisionKey::Sudo).detail.as_deref(),
            Some("none")
        );
        for key in [ProvisionKey::Git, ProvisionKey::Tmux] {
            assert!(!item(&no_sudo, key).fixable);
        }
    }
    // S-OPS-1
    #[test]
    fn provision_sudo_denied_is_not_password() {
        assert!(PROVISION_CHECK_SCRIPT.contains("sudo -n -l 2>&1 >/dev/null"));
        assert!(PROVISION_CHECK_SCRIPT.contains("*'a password is required'*) echo password;;"));
        assert!(PROVISION_CHECK_SCRIPT.contains("*) echo none;;"));
        assert!(!PROVISION_CHECK_SCRIPT.contains("1) echo password"));
    }
    // S-OPS-2
    #[test]
    fn provision_terminal_refuses_stopped_wsl() {
        let host = crate::hosts::exec::rows::wsl("ac-test-provision");
        let host = crate::model::Host {
            work_root: Some("/work".into()),
            enabled: true,
            ..host
        };
        assert!(terminal_ready(&host, || Some(vec![])).is_err());
        assert!(terminal_ready(&host, || None).is_err());
        assert!(terminal_ready(&host, || Some(vec!["ac-test-provision".into()])).is_ok());
    }
    // S-OPS-2
    #[test]
    fn provision_terminal_refuses_noncanonical_root() {
        for root in ["//work", "/work//child", "/work/./child", "//", "/./"] {
            let host = crate::model::Host {
                work_root: Some(root.into()),
                ..crate::hosts::exec::rows::ssh("fixture")
            };
            assert!(
                terminal_ready(&host, || panic!("SSH needs no WSL read")).is_err(),
                "noncanonical root accepted"
            );
        }
    }
    // S-OPS-1
    #[test]
    fn provision_check_script_constant_read_only() {
        for section in ["git", "tmux", "workroot", "identity", "apt", "sudo", "end"] {
            assert!(PROVISION_CHECK_SCRIPT.contains(&format!("@@{section}")));
        }
        assert_eq!(PROVISION_CHECK_SCRIPT.matches("sudo -n -l").count(), 1);
        assert!(
            !PROVISION_CHECK_SCRIPT.contains("\\"),
            "SSH accepts no backslash"
        );
        for forbidden in [
            "rm ",
            "mkdir",
            "curl",
            "wget",
            "apt-get install",
            "user.name \"",
            "user.email \"",
        ] {
            assert!(!PROVISION_CHECK_SCRIPT.contains(forbidden));
        }
        for line in PROVISION_CHECK_SCRIPT
            .lines()
            .filter(|line| line.contains('>'))
        {
            assert!(!line
                .replace(">/dev/null", "")
                .replace("2>&1", "")
                .contains('>'));
        }
    }
    // S-OPS-2
    #[test]
    fn provision_keys_allowlist() {
        for host in [
            crate::hosts::exec::rows::wsl("ac-test-provision"),
            crate::hosts::exec::rows::ssh("fixture"),
        ] {
            let host = crate::model::Host {
                work_root: Some("/work space".into()),
                ..host
            };
            let (program, args) = terminal_argv(&host, &["git", "tmux", "work_root"]).unwrap();
            assert!(!args.iter().any(|arg| arg == "-u" || arg == "root"));
            if host.kind == crate::model::HostKind::Ssh {
                assert!(program == std::path::Path::new("ssh.exe"));
                assert!(args.first().is_some_and(|arg| arg == "-tt"));
                let expected = [
                    "sh",
                    "-c",
                    PROVISION_SCRIPT,
                    "sh",
                    "git",
                    "tmux",
                    "work_root",
                    "/work space",
                ]
                .map(crate::hosts::exec::sh_quote)
                .join(" ");
                assert!(args.last().is_some_and(|arg| arg == expected.as_str()));
            } else {
                assert!(program.file_stem() == Some(std::ffi::OsStr::new("wsl")));
                assert!(program.extension() == Some(std::ffi::OsStr::new("exe")));
                let expected: Vec<std::ffi::OsString> = [
                    "-d",
                    "ac-test-provision",
                    "--exec",
                    "sh",
                    "-c",
                    PROVISION_SCRIPT,
                    "sh",
                    "git",
                    "tmux",
                    "work_root",
                    "/work space",
                ]
                .map(Into::into)
                .into();
                assert!(args == expected);
            }
        }
        for keys in [
            vec![],
            vec![ProvisionKey::Claude],
            vec![ProvisionKey::Sudo],
            vec![ProvisionKey::Git, ProvisionKey::Codex],
        ] {
            assert!(
                matches!(install_keys(&keys), Err(CoreError::Invalid(ref s)) if s == "provision_key")
            );
        }
        assert_eq!(
            install_keys(&[
                ProvisionKey::Git,
                ProvisionKey::Tmux,
                ProvisionKey::WorkRoot
            ])
            .unwrap(),
            ["git", "tmux", "work_root"]
        );
        for clause in [
            "git)",
            "tmux)",
            "work_root)",
            "*) exit 2",
            "mkdir -p -- \"$WORK_ROOT\"",
        ] {
            assert!(PROVISION_SCRIPT.contains(clause));
        }
    }
    // S-OPS-2
    #[test]
    fn provision_script_never_upgrades() {
        let sudo: Vec<_> = PROVISION_SCRIPT
            .lines()
            .filter(|line| line.contains("sudo"))
            .collect();
        assert_eq!(
            sudo,
            [
                "    sudo apt-get update || exit $?",
                "    sudo apt-get install -y --no-upgrade $PACKAGES || exit $?"
            ]
        );
        for forbidden in [
            "upgrade", "curl", "wget", "| sh", "| bash", "-u root", "claude", "codex",
        ] {
            assert!(!PROVISION_SCRIPT
                .replace("--no-upgrade", "")
                .contains(forbidden));
        }
        assert!(!PROVISION_SCRIPT.contains('\\'));
    }
    // S-OPS-2
    #[test]
    fn agent_clis_are_copy_only() {
        let report = parse_provision(COMPLETE, &Preflight::default());
        for key in [
            ProvisionKey::Claude,
            ProvisionKey::Codex,
            ProvisionKey::ClaudeSignedIn,
            ProvisionKey::CodexSignedIn,
            ProvisionKey::GitIdentity,
        ] {
            let item = item(&report, key);
            assert!(!item.fixable);
            assert!(item.copy_command.is_some());
            assert!(COPY_COMMANDS.iter().any(|(k, _)| *k == key));
        }
        for name in ["claude", "codex"] {
            assert!(!PROVISION_SCRIPT.contains(name));
        }
    }

    struct Fixture {
        core: crate::Core,
        runner: std::sync::Arc<crate::ops::RecordingRunner>,
        dir: tempfile::TempDir,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::Builder::new()
                .prefix("ac-m14-t07-")
                .tempdir()
                .unwrap();
            let core = crate::Core::open(dir.path(), std::sync::Arc::new(crate::events::NullSink))
                .unwrap();
            let runner = std::sync::Arc::new(crate::ops::RecordingRunner::default());
            let ops = crate::ops::OpsService::new(
                runner.clone(),
                core.sessions.clone(),
                core.team.clone(),
                dir.path().into(),
            );
            assert!(core.ops.set(ops).is_ok());
            core.db.conn().execute_batch("INSERT INTO hosts(id,name,kind,target,enabled,work_root) VALUES('provision-test','fixture','ssh','fixture',1,'/work'); INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES('p','p','/work','folder','blue','');").unwrap();
            Self { core, runner, dir }
        }
    }
    // S-OPS-1
    #[test]
    fn provision_check_uses_recording_runner() {
        let f = Fixture::new();
        f.runner
            .results
            .lock()
            .unwrap()
            .push_back(Ok(crate::proc::Captured {
                success: true,
                stdout: COMPLETE.into(),
                stderr: String::new(),
            }));
        let report = f.core.provision_check("provision-test").unwrap();
        assert_eq!(report.host_id, "provision-test");
        assert!(report.ready);
        for key in [
            ProvisionKey::Claude,
            ProvisionKey::Codex,
            ProvisionKey::ClaudeSignedIn,
            ProvisionKey::CodexSignedIn,
            ProvisionKey::Disk,
        ] {
            assert_eq!(item(&report, key).state, ItemState::Unknown);
        }
        let calls = f.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        let crate::ops::RecordedCall::Remote(host, priority, script, args, timeout) = &calls[0]
        else {
            panic!("remote probe only")
        };
        assert_eq!(host, "provision-test");
        assert_eq!(*priority, crate::hosts::gate::Priority::User);
        assert_eq!(*script, PROVISION_CHECK_SCRIPT);
        assert_eq!(args, &["/work"]);
        assert_eq!(*timeout, std::time::Duration::from_secs(30));
        drop(calls);
        let failed = f.core.provision_check("provision-test").unwrap();
        assert!(!failed.ready);
        assert!(failed
            .items
            .iter()
            .all(|item| item.state == ItemState::Unknown));
        for keys in [vec![], vec![ProvisionKey::Claude], vec![ProvisionKey::Sudo]] {
            assert!(
                matches!(f.core.provision_terminal("missing-host", keys, 80, 24, Box::new(|_| {})), Err(CoreError::Invalid(ref s)) if s == "provision_key")
            );
        }
    }
    // S-OPS-2
    #[test]
    fn provision_terminal_refused_while_working() {
        let f = Fixture::new();
        let session = serde_json::from_value(serde_json::json!({
            "id":"worker","project_id":"p","worktree":null,"cwd":"/work","host_id":"provision-test","account_id":null,"parent_id":null,
            "title":"Demo","creature":"cat","auto_named":false,"agent":"claude","mode":"terminal","state":"working",
            "work_status":"todo","note":"","pinned":false,"ticket":null,"unread":false,"last_seen_seq":null,
            "created_at":"","updated_at":"","permission_mode":"ask","model":null,"effort":null,"context_usage":null,"cost_usd":null,"team":null
        })).unwrap();
        crate::db::sessions::insert(&mut f.core.db.conn(), &session, None, None).unwrap();
        let error = f
            .core
            .provision_terminal(
                "provision-test",
                vec![ProvisionKey::Tmux],
                80,
                24,
                Box::new(|_| {}),
            )
            .unwrap_err();
        let busy =
            crate::ops::Busy::from_error(&error.to_string()).expect("guard must return Busy");
        assert_eq!(busy.working, ["worker"]);
        assert!(f.core.pty.list().is_empty());
        assert!(f.runner.calls.lock().unwrap().is_empty());
    }
    // S-OPS-2
    #[test]
    fn pty_input_never_logged() {
        use crate::hosts::{gate, maintenance};
        use std::time::{Duration, Instant};
        let f = Fixture::new();
        let host = f.core.hosts.get("provision-test").unwrap();
        let receipt = f.dir.path().join("receipt");
        let release = f.dir.path().join("release");
        let slot = f
            .core
            .ops()
            .guard(&host.id, None, crate::ops::OpKind::Provision)
            .unwrap();
        let hold = maintenance::hold_for_op(&host.id);
        let (tx, rx) = std::sync::mpsc::channel();
        let events = gate::log_capture::capture_global(|| {
            let id = f
                .core
                .terminal
                .host_provision_terminal(
                    &host,
                    &["tmux"],
                    80,
                    24,
                    Box::new(move |data| {
                        let _ = tx.send(data);
                    }),
                    Box::new((slot, hold)),
                    Some(crate::pty::PtySpec {
                        program: std::env::current_exe()
                            .unwrap()
                            .to_string_lossy()
                            .into_owned(),
                        args: vec![
                            "--exact".into(),
                            "sessions::terminal::sshkey_install_tests::password_fixture".into(),
                            "--nocapture".into(),
                        ],
                        cwd: f.dir.path().into(),
                        env: vec![
                            (
                                "AC_SSHKEY_INPUT_FIXTURE".into(),
                                receipt.to_string_lossy().into_owned(),
                            ),
                            (
                                "AC_SSHKEY_RELEASE_FIXTURE".into(),
                                release.to_string_lossy().into_owned(),
                            ),
                        ],
                        cols: 80,
                        rows: 24,
                    }),
                )
                .unwrap();
            assert!(id.starts_with("host-provision:"));
            assert!(maintenance::held(&host.id));
            gate::ops_log(&host.id, None, "provision_install", "started");
            f.core.pty_write(&id, "provision-test-secret\r").unwrap();
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut output = String::new();
            while !output.contains("FIXTURE_RECEIVED") {
                output.push_str(
                    &rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .unwrap(),
                );
            }
            assert_eq!(
                std::fs::read_to_string(&receipt).unwrap().trim(),
                "provision-test-secret"
            );
            f.core.terminal.quick_resize(&id, 90, 30).unwrap();
            f.core.pty.close_writer_for_test(&id).unwrap();
            assert!(f.core.pty_write(&id, "provision-test-secret\r").is_err());
            std::fs::write(&release, "ok").unwrap();
            while maintenance::held(&host.id) || f.core.terminal.owns_quick(&id) {
                assert!(Instant::now() < deadline, "PTY must exit and release hold");
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(f
                .core
                .ops()
                .guard(&host.id, None, crate::ops::OpKind::Provision)
                .is_ok());
        });
        assert!(!events.is_empty());
        for event in events {
            let logged = format!("{event:?}");
            assert!(!logged.contains("provision-test-secret"));
            let decimal = "provision-test-secret"
                .bytes()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(",");
            assert!(!logged
                .split_whitespace()
                .collect::<String>()
                .contains(&decimal));
        }
    }
}
