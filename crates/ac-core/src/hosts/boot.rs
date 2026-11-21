use crate::model::HostKind;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BootId {
    pub windows: Option<String>,
    pub linux: Option<String>,
}

impl std::fmt::Display for BootId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}/{}",
            self.windows.as_deref().unwrap_or("-"),
            self.linux.as_deref().unwrap_or("-")
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootVerdict {
    Same,
    Changed,
    Unknown,
}

pub fn parse_linux_boot_id(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        }))
    .then(|| text.to_ascii_lowercase())
}

pub fn verdict(kind: HostKind, recorded: &BootId, now: &BootId) -> BootVerdict {
    use BootVerdict::*;
    fn present(part: &Option<String>) -> Option<&str> {
        part.as_deref().filter(|s| !s.is_empty())
    }
    match kind {
        HostKind::Wsl => match (present(&recorded.windows), present(&now.windows)) {
            (Some(a), Some(b)) if a != b => return Changed,
            (Some(_), Some(_)) => {}
            _ => return Unknown,
        },
        HostKind::Ssh | HostKind::Docker => {}
        HostKind::Local => return Unknown,
    }
    match (present(&recorded.linux), present(&now.linux)) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => Same,
        (Some(_), Some(_)) => Changed,
        _ => Unknown,
    }
}

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const WINDOWS_BOOT_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters";
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const WINDOWS_BOOT_VALUE: &str = "BootId";

pub fn windows_boot_part() -> Option<String> {
    static BOOT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    BOOT.get_or_init(|| {
        let program = std::path::PathBuf::from(std::env::var_os("SystemRoot")?)
            .join("System32")
            .join("reg.exe");
        let output = crate::proc::cmd(program)
            .args(["query", WINDOWS_BOOT_KEY, "/v", WINDOWS_BOOT_VALUE])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_windows_boot_part(&String::from_utf8_lossy(&output.stdout))
    })
    .clone()
}

fn parse_windows_boot_part(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next()? != WINDOWS_BOOT_VALUE || words.next()? != "REG_DWORD" {
            return None;
        }
        let value = words.next()?;
        if words.next().is_some() {
            return None;
        }
        let hex = value
            .strip_prefix("0x")
            .or_else(|| value.strip_prefix("0X"))?;
        u32::from_str_radix(hex, 16).ok().map(|n| n.to_string())
    })
}

impl BootId {
    pub fn parse_stored(text: &str) -> Self {
        let Some((windows, linux)) = text.split_once('/') else {
            return Self::default();
        };
        let part = |s: &str| (!s.is_empty() && s != "-").then(|| s.to_owned());
        Self {
            windows: part(windows),
            linux: part(linux),
        }
    }

    pub(crate) fn from_health(kind: HostKind, health: Option<&super::health::HostHealth>) -> Self {
        Self {
            windows: (kind == HostKind::Wsl).then(windows_boot_part).flatten(),
            linux: health
                .and_then(|h| h.boot_id.as_deref())
                .and_then(parse_linux_boot_id),
        }
    }
}

pub(crate) fn save_host_read(
    db: &crate::db::Db,
    host: &crate::model::Host,
    health: &super::health::HostHealth,
) -> crate::Result<()> {
    let boot = BootId::from_health(host.kind, Some(health));
    db.conn().execute(
        "INSERT INTO host_boots(host_id, boot_id, read_at) VALUES (?1, ?2, ?3) ON CONFLICT(host_id) DO UPDATE SET boot_id = excluded.boot_id, read_at = excluded.read_at",
        rusqlite::params![host.id, boot.to_string(), health.read_at_ms.to_string()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const LINUX: &str = "01234567-89ab-cdef-0123-456789abcdef";
    // S-UB-2
    #[test]
    fn stored_boot_round_trips_missing_parts() {
        for text in [
            "17/-",
            "-/-",
            "-/01234567-89ab-cdef-0123-456789abcdef",
            "17/01234567-89ab-cdef-0123-456789abcdef",
        ] {
            assert_eq!(BootId::parse_stored(text).to_string(), text);
        }
        assert_eq!(BootId::parse_stored("old-local-marker"), BootId::default());
    }
    fn boot(windows: Option<&str>, linux: Option<&str>) -> BootId {
        BootId {
            windows: windows.map(str::to_owned),
            linux: linux.map(str::to_owned),
        }
    }

    // S-UB-1
    #[test]
    fn combined_boot_id_format() {
        assert_eq!(
            boot(Some("17"), Some(LINUX)).to_string(),
            format!("17/{LINUX}")
        );
        assert_eq!(boot(None, Some(LINUX)).to_string(), format!("-/{LINUX}"));
        assert_eq!(boot(Some("17"), None).to_string(), "17/-");
        assert_eq!(BootId::default().to_string(), "-/-");
    }

    // S-UB-1
    #[test]
    fn verdict_table() {
        use BootVerdict::*;
        let full = boot(Some("17"), Some(LINUX));
        let changed = "fedcba98-7654-3210-fedc-ba9876543210";
        for (kind, recorded, now, expected) in [
            (HostKind::Wsl, full.clone(), full.clone(), Same),
            (
                HostKind::Wsl,
                full.clone(),
                boot(Some("17"), Some(changed)),
                Changed,
            ),
            (HostKind::Wsl, full.clone(), boot(Some("18"), None), Changed),
            (
                HostKind::Wsl,
                boot(Some("17"), None),
                boot(Some("18"), None),
                Changed,
            ),
            (HostKind::Wsl, full.clone(), boot(Some("17"), None), Unknown),
            (
                HostKind::Wsl,
                boot(None, Some(LINUX)),
                full.clone(),
                Unknown,
            ),
            (HostKind::Wsl, BootId::default(), full.clone(), Unknown),
            (HostKind::Wsl, BootId::default(), BootId::default(), Unknown),
            (
                HostKind::Ssh,
                full.clone(),
                boot(Some("18"), Some(LINUX)),
                Same,
            ),
            (
                HostKind::Ssh,
                boot(None, Some(LINUX)),
                boot(None, Some(changed)),
                Changed,
            ),
            (HostKind::Ssh, full.clone(), boot(None, None), Unknown),
            (
                HostKind::Docker,
                full.clone(),
                boot(None, Some(LINUX)),
                Same,
            ),
            (
                HostKind::Docker,
                full.clone(),
                boot(None, Some(changed)),
                Changed,
            ),
            (HostKind::Local, full.clone(), full.clone(), Unknown),
        ] {
            assert_eq!(
                verdict(kind, &recorded, &now),
                expected,
                "{kind:?}: {recorded} -> {now}"
            );
        }
    }

    // S-UB-1
    #[test]
    fn boot_id_must_be_uuid() {
        assert_eq!(
            parse_linux_boot_id(&format!(" \r\n{LINUX}\n")),
            Some(LINUX.into())
        );
        assert_eq!(
            parse_linux_boot_id(&LINUX.to_uppercase()),
            Some(LINUX.into())
        );
        for invalid in [
            "",
            "@@missing",
            "boot-1",
            "0123456789abcdef0123456789abcdef",
            "01234567-89ab-cdef-0123-456789abcdeg",
            "01234567_89ab-cdef-0123-456789abcdef",
            "{01234567-89ab-cdef-0123-456789abcdef}",
            "01234567-89ab-cdef-0123-456789abcdef extra",
        ] {
            assert_eq!(parse_linux_boot_id(invalid), None);
        }
    }

    // S-UB-1
    #[test]
    fn verdict_ignores_read_times() {
        let text = include_str!("../../../../fixtures/protocol/ubuntu/health-2404.txt");
        let mut a = crate::hosts::health::parse_health(text).unwrap();
        let mut b = a.clone();
        for (first, second) in [(0, u64::MAX), (u64::MAX, 0)] {
            a.read_at_ms = first;
            b.read_at_ms = second;
            let recorded = boot(None, a.boot_id.as_deref());
            let now = boot(None, b.boot_id.as_deref());
            assert_eq!(verdict(HostKind::Ssh, &recorded, &now), BootVerdict::Same);
        }
    }

    // S-UB-1
    #[test]
    fn registry_boot_counter_is_decimal() {
        assert_eq!(
            parse_windows_boot_part(include_str!(
                "../../../../fixtures/protocol/ubuntu/windows-boot-reg.txt"
            )),
            Some("42".into())
        );
        for invalid in [
            "BootId REG_SZ 0x2a",
            "Other REG_DWORD 0x2a",
            "BootId REG_DWORD 0x100000000",
            "BootId REG_DWORD garbage",
        ] {
            assert_eq!(parse_windows_boot_part(invalid), None);
        }
    }
}
