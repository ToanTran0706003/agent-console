//! Export diagnostics (S-SE-15): the logs, the versions and the settings in one zip, redacted, written by Windows'
//! own `tar.exe` (no dependency).

use std::path::{Path, PathBuf};

use regex::Regex;

use crate::error::{CoreError, Result};

/// Newest log files taken, and the tail kept of each.
const MAX_LOG_FILES: usize = 10;
const MAX_LOG_BYTES: usize = 5 * 1024 * 1024;

/// Writes `dest` (a `.zip`) and returns its size in bytes. `home`/`user` are what to hide (the current Windows user).
pub fn export(
    dest: &Path,
    logs_dir: &Path,
    versions: &str,
    settings: &serde_json::Value,
    home: Option<&str>,
    user: Option<&str>,
) -> Result<u64> {
    if !dest
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err(CoreError::Invalid(
            "The diagnostics file must end in .zip".into(),
        ));
    }
    let stage = std::env::temp_dir().join(format!(
        "agent-console-diagnostics-{}",
        crate::ids::new_id()
    ));
    let result = (|| {
        let logs = stage.join("logs");
        std::fs::create_dir_all(&logs)?;
        for log in newest_logs(logs_dir) {
            let bytes = std::fs::read(&log)?;
            let tail = &bytes[bytes.len().saturating_sub(MAX_LOG_BYTES)..];
            let name = log.file_name().expect("a listed file has a name");
            std::fs::write(
                logs.join(name),
                redact(&String::from_utf8_lossy(tail), home, user),
            )?;
        }
        std::fs::write(stage.join("versions.txt"), redact(versions, home, user))?;
        let settings = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
        std::fs::write(stage.join("settings.json"), redact(&settings, home, user))?;
        zip(&stage, dest)
    })();
    let _ = std::fs::remove_dir_all(&stage);
    result?;
    Ok(std::fs::metadata(dest)?.len())
}

fn newest_logs(dir: &Path) -> Vec<PathBuf> {
    let mut logs: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    logs.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    logs.into_iter()
        .take(MAX_LOG_FILES)
        .map(|(_, path)| path)
        .collect()
}

fn zip(stage: &Path, dest: &Path) -> std::io::Result<()> {
    // By absolute path: a tar.exe planted in the working folder or on PATH is never run.
    let root =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let tar = root.join("System32").join("tar.exe");
    let output = crate::proc::cmd(&tar)
        .arg("-a")
        .arg("-c")
        .arg("-f")
        .arg(dest)
        .arg("-C")
        .arg(stage)
        .args(["logs", "versions.txt", "settings.json"])
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(format!(
            "tar.exe could not write the zip: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

/// Hides connection strings (and their passwords), e-mail addresses, the home folder and the user name.
pub fn redact(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    static PATTERNS: std::sync::OnceLock<[(Regex, &str); 3]> = std::sync::OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        [
            (
                Regex::new(r"(?i)postgres(?:ql)?://\S+").unwrap(),
                "postgres://<redacted>",
            ),
            (
                Regex::new(r"(?i)\bpassword\s*=\s*\S+").unwrap(),
                "password=<redacted>",
            ),
            (
                Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(),
                "<email>",
            ),
        ]
    });
    let mut text = text.to_owned();
    for (pattern, replacement) in patterns {
        text = pattern.replace_all(&text, *replacement).into_owned();
    }
    for (value, replacement) in [(home, "%USERPROFILE%"), (user, "<user>")] {
        let Some(value) = value.filter(|value| value.chars().count() >= 3) else {
            continue;
        };
        // JSON escapes backslashes: hide both spellings of a path.
        for spelling in [value.to_owned(), value.replace('\\', r"\\")] {
            let pattern = Regex::new(&format!(r"(?i){}", regex::escape(&spelling))).unwrap();
            text = pattern.replace_all(&text, replacement).into_owned();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-SE-15
    #[test]
    fn redaction_hides_connection_strings_emails_home_and_user() {
        let text = concat!(
            r"opened C:\Users\Alice\proj; postgres://bob:pw@db.internal:5432/app ",
            r#"host=db password=hunter2 mail alice@example.com {"path":"C:\\Users\\Alice\\x"} ALICE"#
        );
        let redacted = redact(text, Some(r"C:\Users\Alice"), Some("Alice"));
        for secret in [
            "Alice",
            "ALICE",
            "hunter2",
            "bob:pw",
            "db.internal",
            "alice@example.com",
        ] {
            assert!(!redacted.contains(secret), "{secret} left in {redacted}");
        }
        assert!(redacted.contains(r"%USERPROFILE%\proj"), "{redacted}");
        assert!(
            redacted.contains("postgres://<redacted>") && redacted.contains("<email>"),
            "{redacted}"
        );
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn export_writes_one_redacted_zip_with_logs_versions_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(
            logs.join("agent-console.log.2026-11-18"),
            "connect postgres://u:p@h/db for Alice\n",
        )
        .unwrap();
        let dest = dir.path().join("out").join("diag.zip");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let settings = serde_json::json!({"claude_path": r"C:\Users\Alice\bin\claude.exe"});
        let size = export(
            &dest,
            &logs,
            "app 0.1.0\nclaude 2.1",
            &settings,
            Some(r"C:\Users\Alice"),
            Some("Alice"),
        )
        .unwrap();
        let bytes = std::fs::read(&dest).unwrap();
        assert_eq!(size, bytes.len() as u64);
        assert_eq!(&bytes[..2], b"PK", "not a zip");
        let out = dir.path().join("x");
        std::fs::create_dir_all(&out).unwrap();
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("tar.exe");
        assert!(crate::proc::cmd(&tar)
            .arg("-x")
            .arg("-f")
            .arg(&dest)
            .arg("-C")
            .arg(&out)
            .status()
            .unwrap()
            .success());
        let log =
            std::fs::read_to_string(out.join("logs").join("agent-console.log.2026-11-18")).unwrap();
        assert!(
            log.contains("postgres://<redacted>")
                && log.contains("<user>")
                && !log.contains("u:p@h"),
            "{log}"
        );
        let settings = std::fs::read_to_string(out.join("settings.json")).unwrap();
        assert!(
            !settings.contains("Alice") && settings.contains("%USERPROFILE%"),
            "{settings}"
        );
        assert!(std::fs::read_to_string(out.join("versions.txt"))
            .unwrap()
            .contains("claude 2.1"));
        assert!(export(
            &dir.path().join("diag.txt"),
            &logs,
            "",
            &settings_json(),
            None,
            None
        )
        .is_err());
    }

    fn settings_json() -> serde_json::Value {
        serde_json::json!({})
    }
}
