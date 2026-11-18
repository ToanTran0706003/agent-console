//! Export diagnostics (S-SE-15): the logs, the versions and the settings in one zip, redacted, written by Windows'
//! own `tar.exe` (no dependency).

use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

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
        let logs = stage.join("logs");
        std::fs::create_dir_all(&logs)?;
        for log in newest_logs(logs_dir) {
            let tail = read_log_tail(&log)?;
            let name = log.file_name().expect("a listed file has a name");
            std::fs::write(
                logs.join(name),
                safe_logs(&String::from_utf8_lossy(&tail), home, user),
            )?;
        }
        std::fs::write(stage.join("versions.txt"), redact(versions, home, user))?;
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

fn read_log_tail(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(MAX_LOG_BYTES as u64);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    // take also bounds the read if the active log grows after metadata was read.
    file.take(MAX_LOG_BYTES as u64).read_to_end(&mut tail)?;
    if start > 0 {
        let skip = tail
            .iter()
            .position(|&b| b == b'\n')
            .map_or(tail.len(), |n| n + 1);
        tail.drain(..skip);
    }
    Ok(tail)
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

fn safe_logs(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    static HEADER: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    // tracing_subscriber::fmt, ANSI disabled: timestamp, padded level, target, message.
    let header = HEADER.get_or_init(|| Regex::new(
        r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z\s+(?:WARN|ERROR|INFO)\s+([A-Za-z0-9_:]+): "
    ).unwrap());
    let mut out = String::new();
    for line in text.lines() {
        let Some(captures) = header.captures(line) else {
            continue;
        };
        // This module forwards raw agent stderr. Exclude its entire target at every level.
        if captures[1] == *"ac_core::agents::process"
            || captures[1].starts_with("ac_core::agents::process::")
            || (captures[1] == *"ac_core::settings"
                && line[captures.get(0).unwrap().end()..].starts_with("ignoring setting"))
        {
            continue;
        }
        out.push_str(&redact(line, home, user));
        out.push('\n');
    }
    out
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
            .args(["logs", "versions.txt", "settings.json"])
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

/// Hides secrets (secret-named values, Authorization headers, URL user info, connection strings), e-mail addresses,
/// the home folder and the user name.
pub fn redact(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    static CONNINFO: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (conninfo, pair) = CONNINFO.get_or_init(|| {
        let pair = r#"([a-z_][a-z0-9_]*)\s*=\s*(?:'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*"|[^\s;]+)"#;
        (
            Regex::new(&format!(r"(?i)\b{pair}(?:[\s;]+{pair})+")).unwrap(),
            Regex::new(&format!(r"(?i)\b{pair}")).unwrap(),
        )
    });
    // Discard a complete run only when one of its actual keys identifies conninfo.
    let mut text = conninfo
        .replace_all(text, |run: &regex::Captures<'_>| {
            if pair.captures_iter(&run[0]).any(|field| {
                matches!(
                    field[1].to_ascii_lowercase().as_str(),
                    "host"
                        | "hostaddr"
                        | "port"
                        | "dbname"
                        | "user"
                        | "password"
                        | "passfile"
                        | "sslmode"
                        | "sslkey"
                        | "sslcert"
                        | "service"
                        | "options"
                        | "application_name"
                )
            }) {
                "<redacted>".to_owned()
            } else {
                run[0].to_owned()
            }
        })
        .into_owned();
    static PATTERNS: std::sync::OnceLock<Vec<(Regex, &'static str)>> = std::sync::OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        // JSON held by a tracing field is escaped (`\"password\":\"x\"`, `\\\"` when escaped twice): a quote may carry
        // backslashes, and a value may be `\"x\"`, which ends at the first quote with one or two backslashes (three
        // or more is a quote inside the value).
        // ponytail: escaped twice or more, a value runs on to the next quote with one or two backslashes, or to the
        // last escaped quote of the line (more is hidden, never less); one pattern per escape level, closing on the
        // opening's own backslash count, would make it exact.
        let quote = r#"(?:\\*["'])?"#;
        let quoted = r#"'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*"|\\+"(?:[^\\]|\\+[^\\"]|\\{3,}")*\\+""#;
        vec![
            (
                Regex::new(r"(?i)postgres(?:ql)?://\S+").unwrap(),
                "postgres://<redacted>",
            ),
            (
                Regex::new(&format!(r"(?i){quote}\b[a-z0-9_.-]*(?:password|passwd|secret|token|api_key|apikey)[a-z0-9_.-]*{quote}\s*[:=]\s*(?:{quoted}|[^\s;]+)")).unwrap(),
                "<redacted>",
            ),
            (
                // Whatever the scheme (Basic, Bearer, Negotiate, Digest ...): a quoted value ends at its closing quote,
                // anything else is the whole rest of the line, which is where a header value ends.
                Regex::new(&format!(r"(?i){quote}\b[a-z0-9_.-]*authorization{quote}\s*[:=]\s*(?:{quoted}|[^\r\n]*)")).unwrap(),
                "<redacted>",
            ),
            (
                Regex::new(r"(?i)\b([a-z][a-z0-9+.-]*://)[^/\s@]+@").unwrap(),
                "${1}<redacted>@",
            ),
            (
                Regex::new(r"(?i)\bBearer\s+\S+|\bsk-[A-Za-z0-9_-]+").unwrap(),
                "<redacted>",
            ),
            (
                Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(),
                "<email>",
            ),
        ]
    });
    for (pattern, replacement) in patterns {
        text = pattern.replace_all(&text, *replacement).into_owned();
    }
    for (value, replacement) in [(home, "%USERPROFILE%"), (user, "<user>")] {
        let Some(value) = value.filter(|value| value.chars().count() >= 3) else {
            continue;
        };
        // JSON escapes backslashes: hide both spellings of a path.
        for spelling in [
            value.to_owned(),
            value.replace('\\', r"\\"),
            value.replace('\\', "/"),
        ] {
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
    fn logs_redact_secret_names_authorization_and_url_credentials() {
        let mut failures = Vec::new();
        for (input, expected) in [
            ("PGPASSWORD=privateSecret", "<redacted>"),
            ("DB_PASSWD: privateSecret", "<redacted>"),
            ("MY_SECRET_VALUE='privateSecret with spaces'", "<redacted>"),
            (
                "ACCESS_TOKEN_SUFFIX=\"privateSecret with spaces\"",
                "<redacted>",
            ),
            ("\"CUSTOM_API_KEY\": \"privateSecret\"", "<redacted>"),
            ("'SERVICE_APIKEY': 'privateSecret'", "<redacted>"),
            ("Authorization: Basic dTpw", "<redacted>"),
            ("Authorization: Bearer x", "<redacted>"),
            (
                "https://alice:privateSecret@host/api",
                "https://<redacted>@host/api",
            ),
            ("socks5://u:p@h", "socks5://<redacted>@h"),
            // Authorization of any scheme: the whole value, to the end of the header (or of its JSON string).
            ("Authorization: Negotiate dTpw", "<redacted>"),
            (
                r#"Authorization: Digest username="u", response="privateSecret""#,
                "<redacted>",
            ),
            ("Proxy-Authorization: NTLM privateSecret", "<redacted>"),
            // A header block inside a Debug string: `\nAuthorization` has no word boundary before the name.
            (
                r#"req="GET / HTTP/1.1\r\nAuthorization: Negotiate privateSecret\r\n""#,
                r#"req="GET / HTTP/1.1\r\<redacted>"#,
            ),
            ("authorization: negotiate privateSecret", "<redacted>"),
            ("authorization=Negotiate privateSecret", "<redacted>"),
            (
                r#"{"Authorization": "Negotiate privateSecret", "Accept": "*/*"}"#,
                r#"{<redacted>, "Accept": "*/*"}"#,
            ),
            (
                r#"{"proxy-authorization":"Digest username=\"u\", response=\"privateSecret\"","Accept":"*/*"}"#,
                r#"{<redacted>,"Accept":"*/*"}"#,
            ),
            // JSON inside a tracing field is escaped: every quote carries backslashes (more when escaped twice).
            (
                r#"error="{\"password\":\"privateSecret\"}""#,
                r#"error="{<redacted>}""#,
            ),
            (
                r#"error="{\"token\": \"privateSecret with spaces\"}""#,
                r#"error="{<redacted>}""#,
            ),
            (
                r#"error="{\"api_key\":\"privateSecret\",\"user\":\"u\"}""#,
                r#"error="{<redacted>,\"user\":\"u\"}""#,
            ),
            (
                r#"error="{\\\"password\\\":\\\"privateSecret\\\"}""#,
                r#"error="{<redacted>}""#,
            ),
            (
                r#"error="{\"password\":\"a\\\"privateSecret\"}""#,
                r#"error="{<redacted>}""#,
            ),
            (
                r#"error="{\"Authorization\":\"Negotiate privateSecret\"}""#,
                r#"error="{<redacted>}""#,
            ),
            (
                r#"error="{\"Authorization\":\"Digest username=\\\"u\\\", response=\\\"privateSecret\\\"\"}""#,
                r#"error="{<redacted>}""#,
            ),
        ] {
            let line = format!("2026-11-18T01:02:03Z WARN ac_core::app: {input}\n");
            let output = safe_logs(&line, None, None);
            if output != line.replace(input, expected) {
                failures.push(format!("{input} => {output:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // Escaped JSON without secrets and words that merely look like the names stay as they are.
        for fields in [
            r#"error="{\"user\":\"u\",\"code\":1}""#,
            "authorized=true author=bob",
        ] {
            let line = format!("2026-11-18T01:02:03Z WARN ac_core::app: {fields}\n");
            assert_eq!(safe_logs(&line, None, None), line);
        }
    }

    // S-SE-15
    #[test]
    fn versions_redact_prefixed_secret_names() {
        assert_eq!(redact("PGPASSWORD=privateSecret", None, None), "<redacted>");
    }

    // S-SE-15
    #[test]
    fn logs_drop_legacy_raw_settings_warnings_only() {
        let unsafe_lines = concat!(
            "2026-11-18T01:02:03Z WARN ac_core::settings: ignoring setting \"network\": stored value is not JSON: mistyped-proxy-secret\n",
            "2026-11-18T01:02:03Z WARN ac_core::settings: ignoring setting \"network\": cannot decode \"https://alice:privateSecret@host\"\n",
        );
        let safe_lines = concat!(
            "2026-11-18T01:02:03Z WARN ac_core::settings: unrelated warning\n",
            "2026-11-18T01:02:03Z INFO ac_core::app: ignoring setting elsewhere\n",
        );
        assert_eq!(
            safe_logs(&format!("{unsafe_lines}{safe_lines}"), None, None),
            safe_lines
        );
    }

    // S-SE-15
    #[test]
    fn logs_preserve_tracing_fields_but_redact_conninfo_runs() {
        for fields in ["session_id=abc error=failed", "code=1 stderr=failed"] {
            let line = format!("2026-11-18T01:02:03Z WARN ac_core::app: {fields}\n");
            assert_eq!(safe_logs(&line, None, None), line);
        }
        let line =
            "2026-11-18T01:02:03Z WARN ac_core::app: host=db user=u password='a b' dbname=x\n";
        assert_eq!(
            safe_logs(line, None, None),
            "2026-11-18T01:02:03Z WARN ac_core::app: <redacted>\n"
        );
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
    fn log_export_only_keeps_safe_levels_and_targets_and_redacts_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        std::fs::write(logs.join("app.log"), concat!(
            "2026-11-18T01:02:03Z DEBUG ac_core::app: debug-secret\n",
            "2026-11-18T01:02:03Z TRACE ac_core::app: trace-secret\n",
            "2026-11-18T01:02:03Z  INFO ac_core::agents::process: stdout-secret\n",
            "2026-11-18T01:02:03Z  WARN ac_core::agents::process: stderr-secret\n",
            "unstructured-secret INFO ac_core::app: fake\n",
            "continuation-secret\n",
            "2026-11-18T01:02:03Z  INFO ac_core::app: safe-info\n",
            "2026-11-18T01:02:03Z  WARN ac_core::app: password='a b'\n",
            "2026-11-18T01:02:03Z ERROR ac_core::app: host=private-db user=private-user password='c d' dbname=private-dbname\n",
            "2026-11-18T01:02:03Z  INFO ac_core::app: Bearer bearer-secret sk-secret api_key=api-secret token='token secret'\n"
        )).unwrap();
        let dest = dir.path().join("diag.zip");
        export(&dest, &logs, "", &settings_json(), None, None).unwrap();
        let out = dir.path().join("out");
        unpack(&dest, &out);
        let log = std::fs::read_to_string(out.join("logs/app.log")).unwrap();
        for secret in [
            "debug-secret",
            "trace-secret",
            "stdout-secret",
            "stderr-secret",
            "unstructured-secret",
            "continuation-secret",
            "a b",
            "c d",
            "private-db",
            "private-user",
            "private-dbname",
            "bearer-secret",
            "sk-secret",
            "api-secret",
            "token secret",
        ] {
            assert!(!log.contains(secret), "{secret} leaked in {log}");
        }
        assert_eq!(log.lines().count(), 4);
        assert!(log.contains("safe-info"));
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
    fn bounded_log_tail_discards_the_first_partial_line() {
        use std::io::{Seek, SeekFrom, Write};
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        std::fs::create_dir(&logs).unwrap();
        let mut file = std::fs::File::create(logs.join("large.log")).unwrap();
        file.set_len((MAX_LOG_BYTES + 100) as u64).unwrap();
        file.seek(SeekFrom::Start(100)).unwrap();
        file.write_all(b"2026-11-18T01:02:03Z INFO ac_core::app: partial-secret\n")
            .unwrap();
        let final_line = b"\n2026-11-18T01:02:03Z INFO ac_core::app: complete\n";
        file.seek(SeekFrom::End(-(final_line.len() as i64)))
            .unwrap();
        file.write_all(final_line).unwrap();
        drop(file);
        let dest = dir.path().join("diag.zip");
        export(&dest, &logs, "", &settings_json(), None, None).unwrap();
        let out = dir.path().join("out");
        unpack(&dest, &out);
        let log = std::fs::read_to_string(out.join("logs/large.log")).unwrap();
        assert!(!log.contains("partial-secret"), "{log}");
        assert!(log.contains("complete"));
        assert_eq!(
            redact("C:/Users/Alice/private", Some(r"C:\Users\Alice"), None),
            "%USERPROFILE%/private"
        );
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
            "2026-11-18T01:02:03Z INFO ac_core::app: connect postgres://u:p@h/db for Alice\n",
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
            !settings.contains("Alice") && settings.contains("<set>"),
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
