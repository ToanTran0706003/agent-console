//! Export diagnostics (S-SE-15): allowlisted settings, versions and build information, without logs.
//! Written by Windows' own `tar.exe` (no dependency).

use std::path::{Path, PathBuf};

use regex::Regex;

use crate::error::{CoreError, Result};

/// Writes `dest` (a `.zip`) and returns its size in bytes. Legacy log/user arguments are ignored.
pub fn export(
    dest: &Path,
    _logs_dir: &Path,
    versions: &str,
    settings: &serde_json::Value,
    _home: Option<&str>,
    _user: Option<&str>,
) -> Result<u64> {
    if !dest
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err(CoreError::Invalid(
            "The diagnostics file must end in .zip".into(),
        ));
    }
    match std::fs::symlink_metadata(dest) {
        Ok(_) => {
            return Err(CoreError::Invalid(
                "The diagnostics destination already exists".into(),
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let stage = std::env::temp_dir().join(format!(
        "agent-console-diagnostics-{}",
        crate::ids::new_id()
    ));
    let result = (|| {
        std::fs::create_dir_all(&stage)?;
        std::fs::write(stage.join("versions.txt"), safe_versions(versions))?;
        std::fs::write(stage.join("build.txt"), build_info())?;
        std::fs::write(
            stage.join("README.txt"),
            "Agent Console diagnostics\n\nIncluded files:\n\
             README.txt - this inventory\n\
             settings.json - allowlisted settings; text values are presence-only\n\
             versions.txt - CLI and WebView version numbers\n\
             build.txt - app version, OS version/build, target triple and build profile\n\n\
             Logs are not included. No log content or tracing output is copied.\n",
        )?;
        let settings = serde_json::to_string_pretty(&safe_settings(settings))
            .map_err(std::io::Error::other)?;
        std::fs::write(stage.join("settings.json"), settings)?;
        zip(&stage, dest)
    })();
    if let Err(error) = std::fs::remove_dir_all(&stage) {
        tracing::warn!(%error, "could not remove diagnostics staging folder");
    }
    result?;
    Ok(std::fs::metadata(dest)?.len())
}

/// Explicit field allowlist. New fields (including nested fields) are excluded until reviewed.
/// Only named numeric/boolean fields and literal enum choices retain values; text is presence-only.
fn safe_settings(settings: &serde_json::Value) -> serde_json::Value {
    use serde_json::{json, Value};
    let mut out = json!({});
    let groups = [
        ("", "ui_scale keep_awake permission_timeout_secs notify_permission notify_turn_done onboarding_done orca_import_enabled", "default_branch_prefix claude_path codex_path worktree_root"),
        ("terminal", "font_size font_weight font_weight_bold line_height cursor_blink scrollback scroll_sensitivity fast_scroll_sensitivity scroll_on_input copy_on_select copy_trims_gutter right_click_paste allow_osc52 min_contrast use_separate_light padding_x padding_y middle_click_paste bell_notify attention_highlight max_terminals", "font_family word_separator theme_dark theme_light color_overrides shell"),
        ("network", "", "proxy_url proxy_bypass"),
        ("agents_launch", "trust_workspace", ""),
        ("chat", "contrast font_size code_font_size turn_diffs enter_queues scroll_on_send mark_new", "font_family"),
        ("appearance", "show_git_ignored show_pinned_in_groups cache_timer cache_timer_ttl_secs minimize_to_tray_on_close", "app_font_family"),
        ("statusbar", "show_claude show_codex", ""),
        ("notifications", "enabled suppress_when_focused session_error session_exited", ""),
        ("general", "confirm_close_running confirm_delete_worktree", "open_in open_in_default"),
        ("quick_commands", "", "items"),
        ("source_control", "auto_rename_branch auto_name_session ai_enabled", "recipes custom_command"),
        ("worktree", "nest_by_project refresh_local_base auto_resume_on_restart idle_sleep_minutes", "default_model default_effort"),
        ("cleanup", "merged unchanged inactive inactive_days", "pinned runs confirmed_rules_hash confirmed_session_ids"),
        ("usage", "claude_enabled codex_enabled session_search", ""),
        ("shortcuts", "", "bindings terminal_policy"),
        ("sidebar", "show_done collapsed", "group_by sort_by layout"),
        ("claude_defaults", "", "permission_mode"),
        ("codex_defaults", "", "permission_mode"),
    ];
    for (group, scalars, text) in groups {
        let source = if group.is_empty() {
            settings
        } else {
            &settings[group]
        };
        let target = if group.is_empty() {
            &mut out
        } else {
            out[group] = json!({});
            &mut out[group]
        };
        for key in scalars.split_whitespace() {
            if let Some(value) = source.get(key) {
                if value.is_boolean() || value.is_number() || value.is_null() {
                    target[key] = value.clone();
                }
            }
        }
        for key in text.split_whitespace() {
            if let Some(value) = source.get(key) {
                target[key] = presence(value);
            }
        }
    }
    for (group, key, choices) in [
        ("", "theme", "system dark light"),
        ("", "language", "vi en"),
        ("", "keep_awake", "auto on off"),
        ("", "default_agent", "claude codex blank"),
        ("", "default_mode", "chat terminal"),
        ("terminal", "cursor_style", "block bar underline"),
        ("terminal", "gpu", "auto on off"),
        ("chat", "width", "comfortable wide full"),
        ("statusbar", "usage_display", "used remaining"),
        ("cleanup", "keep_when", "uncommitted any_local_files"),
        ("usage", "scope", "this_app all"),
        ("usage", "range", "d7 d30 d90 all"),
    ] {
        let source = if group.is_empty() {
            settings
        } else {
            &settings[group]
        };
        if let Some(value) = source.get(key) {
            let safe = value
                .as_str()
                .is_some_and(|s| choices.split_whitespace().any(|v| v == s));
            let target = if group.is_empty() {
                &mut out
            } else {
                &mut out[group]
            };
            target[key] = if safe { value.clone() } else { presence(value) };
        }
    }
    for agent in ["claude", "codex"] {
        let extras = &settings["agents_launch"][agent];
        if let Some(args) = extras.get("args") {
            out["agents_launch"][agent]["args"] = presence(args);
        }
        if let Some(env) = extras["env"].as_array() {
            out["agents_launch"][agent]["env"] = Value::Array(
                env.iter()
                    .filter_map(|pair| {
                        // Env is Vec<(String, String)>; preserve only names, never values.
                        let name = pair.get(0)?.as_str()?;
                        Some(json!([name, "<set>"]))
                    })
                    .collect(),
            );
        }
    }
    out
}

fn presence(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    let empty = match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    };
    Value::String(if empty { "<empty>" } else { "<set>" }.into())
}

/// Version output is untrusted CLI stdout. Keep version tokens, never arbitrary text.
fn version_number(text: &str) -> Option<&str> {
    static VERSION: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let pattern = VERSION.get_or_init(|| {
        Regex::new(
            r"^[0-9]+(?:\.[0-9]+)+(?:\.windows\.[0-9]+|-(?:alpha|beta|rc|preview)(?:\.[0-9]+)?)?$",
        )
        .unwrap()
    });
    text.split_whitespace()
        .map(|token| token.strip_prefix('v').unwrap_or(token))
        .find(|token| pattern.is_match(token))
}

fn safe_versions(versions: &str) -> String {
    ["git", "claude", "codex", "webview"]
        .into_iter()
        .map(|name| {
            let version = versions.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key == name).then(|| version_number(value)).flatten()
            });
            format!("{name}: {}\n", version.unwrap_or("not found"))
        })
        .collect()
}

fn build_info() -> String {
    format!(
        "app: {}\nos: {}\nwindows_version: {}\ntarget: {}\nprofile: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        windows_version(),
        env!("AC_BUILD_TARGET"),
        env!("AC_BUILD_PROFILE"),
    )
}

fn windows_version() -> String {
    if !cfg!(windows) {
        return "not applicable".into();
    }
    let root =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut command = crate::proc::cmd(root.join("System32").join("cmd.exe"));
    command.args(["/d", "/c", "ver"]);
    windows_version_with(command, std::time::Duration::from_secs(5))
}

fn windows_version_with(command: std::process::Command, timeout: std::time::Duration) -> String {
    crate::proc::run_capture(command, timeout)
        .filter(|output| output.success)
        .and_then(|output| {
            // Localized ver output is allowed; only its numeric OS version/build is retained.
            output
                .stdout
                .split(|c: char| !c.is_ascii_digit() && c != '.')
                .find_map(version_number)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "unavailable".into())
}

fn zip(stage: &Path, dest: &Path) -> std::io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = parent.join(format!(".diagnostics-{}.zip", crate::ids::new_id()));
    // Reserve an unpredictable name without replacing anything already on disk.
    drop(
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?,
    );
    let result = (|| {
        // By absolute path: a tar.exe planted in the working folder or on PATH is never run.
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let tar = root.join("System32").join("tar.exe");
        let output = crate::proc::cmd(&tar)
            .arg("-a")
            .arg("-c")
            .arg("-f")
            .arg(&temp)
            .arg("-C")
            .arg(stage)
            .args(["README.txt", "build.txt", "versions.txt", "settings.json"])
            .output()?;
        if !output.status.success() {
            tracing::warn!(stderr = %String::from_utf8_lossy(&output.stderr), code = ?output.status.code(), "diagnostics tar failed");
            return Err(std::io::Error::other(format!(
                "tar.exe could not write the diagnostics zip (exit code: {})",
                output
                    .status
                    .code()
                    .map_or_else(|| "unknown".into(), |code| code.to_string())
            )));
        }
        rename_new(&temp, dest)
    })();
    if let Err(error) = std::fs::remove_file(&temp) {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(%error, "could not remove diagnostics temporary archive");
        }
    }
    result
}

#[cfg(windows)]
fn rename_new(source: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    // std::fs::rename replaces files on Windows. MoveFileW atomically refuses an existing destination.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(source: *const u16, dest: *const u16) -> i32;
    }
    let wide = |path: &Path| -> std::io::Result<Vec<u16>> {
        let value: Vec<_> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "path contains NUL",
            ));
        }
        Ok(value.into_iter().chain(Some(0)).collect())
    };
    let source = wide(source)?;
    let dest = wide(dest)?;
    // SAFETY: both buffers are NUL-terminated and live until the synchronous call returns.
    if unsafe { MoveFileW(source.as_ptr(), dest.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn rename_new(source: &Path, dest: &Path) -> std::io::Result<()> {
    // Atomic no-clobber publication on other platforms; the caller removes the temporary name.
    std::fs::hard_link(source, dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-SE-15: a stuck OS version probe must not hang diagnostics export.
    #[cfg(windows)]
    #[test]
    fn windows_version_probe_times_out() {
        let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut command = crate::proc::cmd(root.join("System32").join("cmd.exe"));
        command.args(["/d", "/c", "ping -n 30 127.0.0.1 >nul & echo 10.0.12345"]);
        let timeout = std::time::Duration::from_millis(200);
        let start = std::time::Instant::now();
        let version = windows_version_with(command, timeout);
        assert!(
            start.elapsed() < timeout + std::time::Duration::from_secs(10),
            "version probe exceeded deadline: {:?}",
            start.elapsed()
        );
        assert_eq!(version, "unavailable");
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn export_contains_only_settings_versions_build_and_readme_without_logs_or_paths() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        std::fs::write(
            logs.join("Alice@example.com.log"),
            "2026-11-18T01:02:03Z INFO ac_core::app: private-log-secret\ncontinuation-secret\n",
        )
        .unwrap();
        let dest = dir.path().join("diag.zip");
        export(
            &dest,
            &logs,
            "app: 0.1.0\ngit: git version 2.47.1.windows.2\nclaude: 2.1.42 (Claude Code)\ncodex: codex-cli 0.104.0\nwebview: 142.0.1.2\nclaude: C:\\Users\\Alice\\secret.exe\ncodex: alice@example.com\nunknown: private-version-secret",
            &settings_json(),
            Some(r"C:\Users\Alice"),
            Some("Alice"),
        )
        .unwrap();
        let out = dir.path().join("out");
        unpack(&dest, &out);
        let mut files: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(
            files,
            ["README.txt", "build.txt", "settings.json", "versions.txt"]
        );
        let absolute_drive = Regex::new(r"(?i)[a-z]:[\\/]").unwrap();
        let temporary_path = dir.path().to_string_lossy();
        for file in &files {
            let text = std::fs::read_to_string(out.join(file)).unwrap();
            for secret in [
                "private-log-secret",
                "continuation-secret",
                "Alice",
                "alice@example.com",
                "private-version-secret",
            ] {
                assert!(!text.contains(secret), "{secret} leaked in {file}: {text}");
            }
            assert!(!absolute_drive.is_match(&text));
            assert!(!text.contains(temporary_path.as_ref()));
        }
        let readme = std::fs::read_to_string(out.join("README.txt")).unwrap();
        for file in &files {
            assert!(readme.contains(file), "missing {file} in README");
        }
        assert!(readme.contains("Logs are not included"));
        let versions = std::fs::read_to_string(out.join("versions.txt")).unwrap();
        for version in ["2.47.1.windows.2", "2.1.42", "0.104.0", "142.0.1.2"] {
            assert!(versions.contains(version), "missing {version}: {versions}");
        }
        let build = std::fs::read_to_string(out.join("build.txt")).unwrap();
        for field in [
            "app: ",
            "os: windows",
            "windows_version: ",
            "target: ",
            "profile: ",
        ] {
            assert!(build.contains(field), "missing {field}: {build}");
        }
    }

    #[cfg(windows)]
    fn unpack(dest: &Path, out: &Path) {
        std::fs::create_dir_all(out).unwrap();
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("tar.exe");
        assert!(crate::proc::cmd(tar)
            .arg("-xf")
            .arg(dest)
            .arg("-C")
            .arg(out)
            .status()
            .unwrap()
            .success());
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn settings_export_uses_an_allowlist_before_serialization() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("diag.zip");
        let mut settings = serde_json::to_value(crate::model::Settings::default()).unwrap();
        settings["agents_launch"]["claude"]["env"] =
            serde_json::json!([["ANTHROPIC_API_KEY", "sk-private"]]);
        settings["agents_launch"]["claude"]["args"] = "--secret=private".into();
        settings["network"]["proxy_url"] = "http://u:p@host".into();
        settings["claude_path"] = r"C:\Users\Alice\private.exe".into();
        settings["new_field"] = "future-secret".into();
        settings["terminal"]["new_field"] = "future-secret".into();
        export(&dest, dir.path(), "", &settings, None, None).unwrap();
        let out = dir.path().join("out");
        unpack(&dest, &out);
        let text = std::fs::read_to_string(out.join("settings.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        for secret in [
            "sk-private",
            "--secret=private",
            "http://u:p@host",
            "Alice",
            "private.exe",
            "future-secret",
            "new_field",
        ] {
            assert!(!text.contains(secret), "{secret} leaked in {text}");
        }
        assert_eq!(
            value["agents_launch"]["claude"]["env"],
            serde_json::json!([["ANTHROPIC_API_KEY", "<set>"]])
        );
        assert_eq!(value["claude_path"], "<set>");
        assert_eq!(value["theme"], "system");
        assert_eq!(value["terminal"]["font_size"], 13);
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn export_refuses_existing_files_folders_and_links_without_changing_them() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let file = dir.path().join("file.zip");
        std::fs::write(&file, "keep me").unwrap();
        let folder = dir.path().join("folder.zip");
        std::fs::create_dir(&folder).unwrap();
        for dest in [&file, &folder] {
            let error = export(dest, &logs, "", &settings_json(), None, None).unwrap_err();
            assert!(error.to_string().contains("already exists"), "{error}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep me");
        assert!(folder.is_dir());
        let link = dir.path().join("link.zip");
        // Directory junctions do not require Developer Mode / symlink privileges on Windows.
        assert!(crate::proc::cmd("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&folder)
            .output()
            .unwrap()
            .status
            .success());
        let error = export(&link, &logs, "", &settings_json(), None, None).unwrap_err();
        assert!(error.to_string().contains("already exists"), "{error}");
        std::fs::remove_dir(&link).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn tar_failure_has_a_fixed_message_and_removes_the_temporary_archive() {
        let dir = tempfile::tempdir().unwrap();
        let error = zip(
            &dir.path().join("private-stage-secret"),
            &dir.path().join("diag.zip"),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("tar.exe could not write the diagnostics zip (exit code: "),
            "{error}"
        );
        assert!(
            !error.to_string().contains("private-stage-secret"),
            "{error}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    // S-SE-15
    #[cfg(windows)]
    #[test]
    fn export_writes_zip_with_versions_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(
            logs.join("agent-console.log.2026-11-18"),
            "2026-11-18T01:02:03Z INFO ac_core::app: connect postgres://u:p@h/db for Alice\n",
        )
        .unwrap();
        let dest = dir.path().join("out").join("diag.zip");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let settings = serde_json::json!({"claude_path": r"C:\Users\Alice\bin\claude.exe"});
        let size = export(
            &dest,
            &logs,
            "app: 0.1.0\nclaude: 2.1",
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
        let settings = std::fs::read_to_string(out.join("settings.json")).unwrap();
        assert!(
            !settings.contains("Alice") && settings.contains("<set>"),
            "{settings}"
        );
        assert!(std::fs::read_to_string(out.join("versions.txt"))
            .unwrap()
            .contains("claude: 2.1"));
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
