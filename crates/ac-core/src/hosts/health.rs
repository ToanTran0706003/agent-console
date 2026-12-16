//! Read-only Ubuntu health. Host output is data, never shell input.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::monitor::DiskUsage;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{
    exec::host_argv,
    gate::{HostGate, Priority},
};
use crate::{
    model::{Host, HostKind},
    monitor::remote,
    proc, CoreError, Result,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HostHealth {
    #[ts(type = "number")]
    pub read_at_ms: u64,
    pub boot_id: Option<String>,
    pub os: Option<String>,
    pub reboot_required: Option<bool>,
    pub reboot_packages: Vec<String>,
    pub updates: Option<u32>,
    pub security_updates: Option<u32>,
    pub failed_units: Option<Vec<String>>,
    pub disks: Vec<DiskUsage>,
}

// No backslash in a remote shell word: host_argv deliberately refuses it for SSH.
// Files are read as text, never sourced. No host-supplied value is executed.
// No /var/run/reboot-required file means no reboot is pending (Ubuntu writes it when one is): 0, not unknown.
pub const HEALTH_SCRIPT: &str = concat!(
    "export LC_ALL=C\n",
    "echo @@boot\n",
    "if [ -r /proc/sys/kernel/random/boot_id ]; then cat /proc/sys/kernel/random/boot_id; else echo @@missing; fi\n",
    "echo; echo @@os\n",
    "if [ -r /etc/os-release ]; then cat /etc/os-release; else echo @@missing; fi\n",
    "echo; echo @@reboot\n",
    "if [ -r /var/run/reboot-required ]; then echo 1; if [ -r /var/run/reboot-required.pkgs ]; then cat /var/run/reboot-required.pkgs; fi; else echo 0; fi\n",
    "echo; echo @@updates\n",
    "if [ -r /var/lib/update-notifier/updates-available ]; then cat /var/lib/update-notifier/updates-available; else echo @@missing; fi\n",
    "echo; echo @@failed\n",
    "if command -v systemctl; then systemctl --failed --no-legend --plain || echo @@error; else echo @@absent; fi\n",
    "echo; echo @@df\n",
    "df -Pk\n",
    "echo @@end\n",
);

pub(crate) const HEALTH_PERIOD: Duration = Duration::from_secs(60);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const HEALTH_TIMEOUT: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const UPDATE_TOTAL_SUFFIX: &str = " updates can be applied immediately.";
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const SECURITY_SUFFIXES: [&str; 2] = [
    " of these updates are standard security updates.",
    " of these updates are security updates.",
];

/// Reject a truncated, missing, repeated or out-of-order section, rather than clearing good data.
pub fn parse_health(text: &str) -> Option<HostHealth> {
    const SECTIONS: [&str; 7] = [
        "@@boot",
        "@@os",
        "@@reboot",
        "@@updates",
        "@@failed",
        "@@df",
        "@@end",
    ];
    let mut blocks: [Vec<&str>; 6] = Default::default();
    let mut next = 0;
    let mut complete = false;
    for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if SECTIONS.contains(&line) {
            if SECTIONS.get(next) != Some(&line) {
                return None;
            }
            next += 1;
            if next == SECTIONS.len() {
                complete = true;
                break;
            }
        } else if next > 0 {
            blocks[next - 1].push(line);
        }
    }
    if !complete {
        return None;
    }
    let first = |i: usize| {
        blocks[i]
            .first()
            .copied()
            .filter(|s| !s.starts_with("@@"))
            .map(str::to_owned)
    };
    let os = blocks[1].iter().find_map(|line| {
        let value = line.strip_prefix("PRETTY_NAME=")?.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        (!value.is_empty()).then(|| value.to_owned())
    });
    let count = |suffix: &str| {
        blocks[3]
            .iter()
            .find_map(|line| line.strip_suffix(suffix)?.parse::<u32>().ok())
    };
    let failed_units = if blocks[4]
        .iter()
        .any(|s| ["@@absent", "@@error"].contains(s))
    {
        None
    } else {
        Some(
            blocks[4]
                .iter()
                .filter_map(|line| {
                    let unit = line.split_whitespace().next()?;
                    // command -v prints the systemctl path; it is not a failed unit.
                    (!unit.starts_with('/') && unit.contains('.')).then(|| unit.to_owned())
                })
                .take(50)
                .collect(),
        )
    };
    Some(HostHealth {
        read_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        boot_id: first(0)
            .as_deref()
            .and_then(super::boot::parse_linux_boot_id),
        os,
        reboot_required: match blocks[2].first().copied() {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        },
        reboot_packages: blocks[2]
            .iter()
            .skip(1)
            .filter(|s| !s.starts_with("@@"))
            .take(20)
            .map(|s| (*s).to_owned())
            .collect(),
        updates: count(UPDATE_TOTAL_SUFFIX).or_else(|| {
            blocks[3]
                .contains(&"1 update can be applied immediately.")
                .then_some(1)
        }),
        security_updates: SECURITY_SUFFIXES.iter().find_map(|suffix| count(suffix)),
        failed_units,
        disks: remote::parse_df(&blocks[5].join("\n")),
    })
}

/// Blocking, bounded on-demand read. A stopped or unknown WSL distro is never entered.
pub fn read_now(host: &Host) -> Result<Option<HostHealth>> {
    read(host, Priority::User, None)
}

pub(crate) fn save_read(
    db: &std::sync::Arc<crate::db::Db>,
    sink: std::sync::Arc<dyn crate::events::EventSink>,
    host: &Host,
    health: &HostHealth,
) -> Result<()> {
    use rusqlite::OptionalExtension;
    let previous: Option<String> = db
        .conn()
        .query_row(
            "SELECT boot_id FROM host_boots WHERE host_id=?1",
            [&host.id],
            |r| r.get(0),
        )
        .optional()?;
    let now = super::boot::BootId::from_health(host.kind, Some(health));
    super::boot::save_host_read(db, host, health)?;
    if previous.as_deref() != Some(now.to_string().as_str()) {
        crate::recovery::RecoveryService::new(db.clone())
            .with_sink(sink)
            .detect_host(host, &now)?;
    }
    Ok(())
}

pub(crate) fn read_background(
    host: &Host,
    watched: &dyn Fn() -> bool,
) -> Result<Option<HostHealth>> {
    read_if(host, Priority::Background, Some(HEALTH_PERIOD), watched)
}

fn read(host: &Host, priority: Priority, period: Option<Duration>) -> Result<Option<HostHealth>> {
    read_if(host, priority, period, &|| true)
}

fn read_if(
    host: &Host,
    priority: Priority,
    period: Option<Duration>,
    allowed: &dyn Fn() -> bool,
) -> Result<Option<HostHealth>> {
    read_via(host, allowed, remote::read_wsl_running, |command, ready| {
        HostGate::global().run_if(&host.id, priority, period, ready, command, HEALTH_TIMEOUT)
    })
}

/// [`read_if`] over a `run` (the gate in production) that gets the command and the check to make right after admission,
/// and a reader of the running distros. A spent budget is kept apart from "no reading": the restore that asked for the
/// boot has a budget of its own, and the callers that only want a reading take `.ok()`.
pub(crate) fn read_via(
    host: &Host,
    allowed: &dyn Fn() -> bool,
    read_running: impl FnOnce() -> Option<Vec<String>>,
    run: impl FnOnce(
        std::process::Command,
        Box<dyn FnOnce() -> bool + '_>,
    ) -> Result<Option<proc::Captured>>,
) -> Result<Option<HostHealth>> {
    if !matches!(host.kind, HostKind::Ssh | HostKind::Wsl | HostKind::Docker) {
        return Err(CoreError::Invalid(
            "health requires an Ubuntu remote host".into(),
        ));
    }
    let (program, args) = host_argv(host, None, "sh", &["-c", HEALTH_SCRIPT, "sh"])?;
    let mut command = proc::cmd(program);
    command.args(args);
    // Rechecked after admission: a background read may have waited in the gate.
    // The token is read last, after the WSL list read that may take seconds.
    let ready = move || crate::recovery::wsl_ready(host, read_running) && allowed();
    let captured = run(command, Box::new(ready));
    if matches!(captured, Err(CoreError::DeadlineExceeded)) {
        return Err(CoreError::DeadlineExceeded);
    }
    Ok(captured
        .ok()
        .flatten()
        .filter(|captured| captured.success)
        .and_then(|captured| parse_health(&captured.stdout)))
}

#[cfg(test)]
mod tests {
    // S-UB-1
    #[test]
    fn host_boot_saved_on_read() {
        let db = std::sync::Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id, kind, name, target, enabled) VALUES ('ssh:demo', 'ssh', 'Demo', 'demo', 1)").unwrap();
        let host = crate::hosts::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let mut health = parse_health(include_str!(
            "../../../../fixtures/protocol/ubuntu/health-2404.txt"
        ))
        .unwrap();
        for (linux, read_at) in [
            (Some("01234567-89ab-cdef-0123-456789abcdef"), 42),
            (Some("fedcba98-7654-3210-fedc-ba9876543210"), 1),
            (None, 0),
        ] {
            health.boot_id = linux.map(str::to_owned);
            health.read_at_ms = read_at;
            save_read(
                &db,
                std::sync::Arc::new(crate::events::NullSink),
                &host,
                &health,
            )
            .unwrap();
            let saved: (String, String) = db
                .conn()
                .query_row(
                    "SELECT boot_id, read_at FROM host_boots WHERE host_id = 'ssh:demo'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                saved,
                (format!("-/{}", linux.unwrap_or("-")), read_at.to_string())
            );
            let count: i64 = db
                .conn()
                .query_row("SELECT count(*) FROM host_boots", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 1);
        }
    }
    use super::*;
    const U24: &str = include_str!("../../../../fixtures/protocol/ubuntu/health-2404.txt");
    const U22: &str = include_str!("../../../../fixtures/protocol/ubuntu/health-2204.txt");

    // S-UB-3
    // The boot of a restore is read with a budget of its own: a gate that ran it out is an error the restore reports
    // as a timeout, not "no reading" (which would be a refused restore). Every other failure stays "no reading".
    #[test]
    fn health_read_keeps_a_spent_budget_an_error() {
        let host = Host {
            id: "ssh:demo".into(),
            kind: HostKind::Ssh,
            name: "Demo".into(),
            distro: None,
            target: Some("demo".into()),
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: Some(false),
            work_root: Some("/srv/work".into()),
            enabled: true,
        };
        let spent = read_via(
            &host,
            &|| true,
            || None,
            |_, _| Err(CoreError::DeadlineExceeded),
        );
        assert!(matches!(spent, Err(CoreError::DeadlineExceeded)));
        for other in [Ok(None), Err(CoreError::Process("no start".into()))] {
            assert_eq!(
                read_via(&host, &|| true, || None, |_, _| other).unwrap(),
                None
            );
        }
        // Production wiring: a restore budget that is already spent stops the read before any process starts.
        let _budget = crate::hosts::gate::CommandDeadline::new(Duration::ZERO);
        assert!(matches!(read_now(&host), Err(CoreError::DeadlineExceeded)));
        assert!(matches!(
            crate::hosts::preflight::preflight_for_restore(&host),
            Err(CoreError::DeadlineExceeded)
        ));
        assert_eq!(
            crate::hosts::preflight::preflight(&host)
                .unwrap()
                .reason
                .as_deref(),
            Some("timeout")
        );
    }

    // S-UB-6
    #[test]
    fn parse_health_ubuntu_2404() {
        let h = parse_health(U24).expect("complete 24.04 health block");
        assert_eq!(h.os.as_deref(), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(
            h.boot_id.as_deref(),
            Some("11111111-1111-4111-8111-111111111111")
        );
        assert_eq!(h.reboot_required, Some(true));
        assert_eq!(h.reboot_packages, ["linux-image-demo", "libc6"]);
        assert_eq!((h.updates, h.security_updates), (Some(12), Some(5)));
        assert_eq!(h.failed_units, Some(vec!["demo.service".into()]));
        assert_eq!(h.disks.len(), 2);
        assert_eq!(h.disks[1].mount, "/srv/demo data");
        assert!(h.read_at_ms > 0);
        assert!(serde_json::to_value(h).unwrap().get("readAtMs").is_some());
    }

    // S-UB-6
    #[test]
    fn parse_health_ubuntu_2204() {
        let h = parse_health(U22).expect("complete 22.04 health block");
        assert_eq!(h.os.as_deref(), Some("Ubuntu 22.04.5 LTS"));
        assert_eq!((h.updates, h.security_updates), (Some(0), Some(0)));
        assert_eq!(h.failed_units, Some(vec![]));
        assert_eq!(h.disks.len(), 1);
    }

    // S-UB-6
    #[test]
    fn parse_health_missing_files_are_none() {
        for section in [
            "@@boot",
            "@@os",
            "@@reboot",
            "@@updates",
            "@@failed",
            "@@df",
            "@@end",
        ] {
            assert!(
                parse_health(&U24.replace(section, "")).is_none(),
                "missing {section}"
            );
        }
        let h = parse_health("@@boot\n@@missing\n@@os\n@@missing\n@@reboot\n@@missing\n@@updates\n@@missing\n@@failed\n@@absent\n@@df\n@@end\n").unwrap();
        assert_eq!(h.boot_id, None);
        assert_eq!(h.os, None);
        assert_eq!(h.reboot_required, None);
        assert_eq!((h.updates, h.security_updates), (None, None));
        assert_eq!(h.failed_units, None);
    }

    // S-UB-6
    #[test]
    fn lists_are_capped() {
        let packages = "demo-package\n".repeat(30);
        let units = "demo.service loaded failed failed demo\n".repeat(60);
        let disks = (0..300)
            .map(|i| format!("/dev/demo{i} 1048576 100 1048476 1% /demo{i}\n"))
            .collect::<String>();
        let h = parse_health(&format!(
            "@@boot\n@@os\n@@reboot\n1\n{packages}@@updates\n@@failed\n{units}@@df\n{disks}@@end\n"
        ))
        .unwrap();
        assert_eq!(h.reboot_packages.len(), 20);
        assert_eq!(h.failed_units.unwrap().len(), 50);
        assert_eq!(h.disks.len(), 256);
    }

    // S-UB-6
    #[test]
    fn health_script_is_constant_and_read_only() {
        for section in [
            "@@boot",
            "@@os",
            "@@reboot",
            "@@updates",
            "@@failed",
            "@@df",
            "@@end",
        ] {
            assert!(HEALTH_SCRIPT.contains(section), "missing section {section}");
        }
        for banned in [
            "sudo", "apt ", "apt-get", "rm ", "curl", "wget", ">", "$1", "\\",
        ] {
            assert!(!HEALTH_SCRIPT.contains(banned), "unsafe script token");
        }
        assert!(HEALTH_SCRIPT.contains("command -v systemctl"));
        assert!(HEALTH_SCRIPT.contains("df -Pk"));
    }
}
