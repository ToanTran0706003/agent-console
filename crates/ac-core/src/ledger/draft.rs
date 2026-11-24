use crate::error::ErrorCode;
use std::{collections::HashMap, path::Path, process::Stdio, time::Duration};

use tokio::io::AsyncWriteExt;

use crate::{
    accounts::account_env,
    agents::event::AgentEvent,
    model::{Account, TranscriptItem},
    CoreError, Result,
};

pub const DRAFT_INSTRUCTIONS: &str = "You are writing one entry for a project ledger. Fill the template below using ONLY facts from the session transcript and the diff.\nOutput ONLY the filled Markdown section, starting with its \"## \" heading. Keep the template's lines and labels.\nUnder \"Tried, rejected\" list every approach the session tried and abandoned, one per line as \"  - <approach> — evidence: <why it was rejected>\". Write \"  - none\" if there were none.\nWrite \"unknown\" for anything the transcript does not show. Never invent test results or commit ids.";

fn cut(text: &str, limit: usize) -> String {
    let end = text
        .char_indices()
        .nth(limit)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    if end < text.len() {
        format!("{}…", &text[..end])
    } else {
        text.into()
    }
}

pub fn build_draft_prompt(transcript: &[TranscriptItem], diff: &str, template: &str) -> String {
    let items = &transcript[transcript.len().saturating_sub(200)..];
    let mut tools = HashMap::new();
    let mut lines = Vec::new();
    for item in items {
        let (prefix, text) = match &item.event {
            AgentEvent::UserMessage { text, .. } => ("[user]".into(), text.clone()),
            AgentEvent::AssistantText { text, .. } => ("[agent]".into(), text.clone()),
            AgentEvent::Notice { text } => ("[notice]".into(), text.clone()),
            AgentEvent::Error { message } => ("[error]".into(), message.clone()),
            AgentEvent::FileChanged { kind, path, .. } => {
                (format!("[file {}]", cut(kind, 2000)), path.clone())
            }
            AgentEvent::ToolStarted { id, name, input } => {
                tools.insert(id, (name, input));
                continue;
            }
            AgentEvent::ToolFinished {
                id,
                ok,
                output_preview,
            } => {
                let Some((name, input)) = tools.remove(id) else {
                    continue;
                };
                (
                    format!("[tool {}]", cut(name, 2000)),
                    format!(
                        "{} → {}: {}",
                        cut(&input.to_string(), 300),
                        if *ok { "ok" } else { "failed" },
                        output_preview
                    ),
                )
            }
            _ => continue,
        };
        lines.push(format!("{prefix} {}", cut(&text, 2000)));
    }
    let mut end = diff.len().min(60_000);
    while !diff.is_char_boundary(end) {
        end -= 1;
    }
    let diff = if end < diff.len() {
        format!(
            "{}\n[… diff truncated: {} bytes omitted …]\n",
            &diff[..end],
            diff.len() - end
        )
    } else {
        diff.into()
    };
    format!("{DRAFT_INSTRUCTIONS}\n\n<template>\n{template}\n</template>\n\n<transcript>\n{}\n</transcript>\n\n<diff>\n{diff}\n</diff>", lines.join("\n"))
}

pub fn normalize_draft(md: &str, ticket: &str, title: &str) -> String {
    if super::file::heading_ticket(md.lines().next().unwrap_or("")) == Some(ticket) {
        md.into()
    } else {
        format!("## {ticket} — {title}\n\n{md}")
    }
}

pub async fn run_draft(
    prompt: &str,
    account: Option<&Account>,
    settings: &crate::model::Settings,
    cwd: &Path,
) -> Result<String> {
    let mut command = draft_command(account, settings, cwd)?;
    let mut child = command.spawn()?;
    #[cfg(windows)]
    let _job = child.raw_handle().map(crate::proc::JobGuard::from_handle);
    let mut stdin = child.stdin.take().ok_or_else(|| {
        CoreError::coded(
            ErrorCode::DraftAgentStdinUnavailable,
            "Draft agent stdin is unavailable",
        )
    })?;
    // Drain stdout and stderr while writing; large prompts must not deadlock on a full pipe.
    let output = tokio::time::timeout(Duration::from_secs(180), async {
        let write = async {
            stdin.write_all(prompt.as_bytes()).await?;
            stdin.shutdown().await?;
            drop(stdin);
            Ok::<_, std::io::Error>(())
        };
        tokio::try_join!(write, child.wait_with_output()).map(|(_, output)| output)
    })
    .await
    .map_err(|_| {
        CoreError::coded(
            ErrorCode::DraftAgentTimedOut,
            "Draft agent timed out after 180 seconds",
        )
    })??;
    if !output.status.success() {
        return Err(crate::proc::process_exit_error(
            ErrorCode::DraftAgentFailed,
            "Draft agent",
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        // A serde error can quote a value it read; it goes to the private log only.
        crate::proc::warn_process_output("Draft agent", &e.to_string());
        CoreError::coded(
            ErrorCode::InvalidDraftAgentJson,
            "Draft agent returned invalid JSON.",
        )
    })?;
    let result = value["result"].as_str().ok_or_else(|| {
        CoreError::coded(
            ErrorCode::DraftAgentResultMissing,
            "Draft agent JSON has no string result",
        )
    })?;
    if value["is_error"].as_bool() == Some(true) {
        crate::proc::warn_process_output("Draft agent", result);
        return Err(CoreError::coded(
            ErrorCode::DraftAgentFailed,
            "Draft agent reported an error.",
        ));
    }
    Ok(result.into())
}

fn draft_command(
    account: Option<&Account>,
    settings: &crate::model::Settings,
    cwd: &Path,
) -> Result<tokio::process::Command> {
    let name = settings.claude_path.as_deref().unwrap_or("claude");
    let program = crate::proc::find_cli(name)?;
    let mut command = tokio::process::Command::from(crate::proc::cmd(program));
    command
        .args(["-p", "--output-format", "json"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(account) = account {
        command.envs(account_env(account));
    }
    command
        .envs(crate::sessions::hooks::spawn::launch_env(
            settings,
            crate::model::AgentKind::Claude,
        ))
        // after the user's and the account's environment: neither takes this back (names are not case-sensitive on Windows)
        .env(crate::proc::NO_CWD_SEARCH, "1");
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        agents::event::AgentEvent, ledger::DEFAULT_LEDGER_TEMPLATE, model::TranscriptItem,
    };
    use serde_json::json;

    // S-CH-13
    #[test]
    fn claude_edits_reach_the_draft_prompt() {
        use crate::agents::{claude, fixtures, Inbound};

        let mut state = claude::ClaudeParseState::default();
        let items: Vec<_> = fixtures::cli_to_host(fixtures::CLAUDE_EDIT)
            .iter()
            .flat_map(|line| claude::parse_line(line, &mut state))
            .filter_map(|inbound| match inbound {
                Inbound::Event(event) => Some(event),
                _ => None,
            })
            .enumerate()
            .map(|(i, event)| TranscriptItem {
                seq: i as i64 + 1,
                at: String::new(),
                event,
            })
            .collect();
        let prompt = build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE);
        assert!(
            prompt.contains(r"[file modify] C:\work\edit.txt"),
            "the ledger prompt must include the Claude edit"
        );
    }

    // S-SE-3: inspect the draft command without starting a CLI.
    #[test]
    fn draft_spec_receives_launch_env() {
        let dir = tempfile::tempdir().unwrap();
        let account = Account {
            id: "draft-account".into(),
            provider: crate::model::Provider::Claude,
            label: "draft".into(),
            config_dir: Some(dir.path().to_string_lossy().into_owned()),
            is_default: true,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        };
        for configured in [false, true] {
            let mut settings = crate::model::Settings {
                claude_path: Some(
                    std::env::current_exe()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                ),
                ..Default::default()
            };
            if configured {
                settings.network.proxy_url = Some("http://localhost:8080".into());
                settings.agents_launch.claude.env = vec![
                    ("USER_LAUNCH".into(), "set".into()),
                    ("CLAUDE_CONFIG_DIR".into(), "user-dir".into()),
                ];
            }
            let command = draft_command(Some(&account), &settings, dir.path()).unwrap();
            let env: Vec<_> = command
                .as_std()
                .get_envs()
                .filter_map(|(key, value)| {
                    value.map(|value| {
                        (
                            key.to_string_lossy().into_owned(),
                            value.to_string_lossy().into_owned(),
                        )
                    })
                })
                .collect();
            for (key, value) in [
                ("HTTPS_PROXY", "http://localhost:8080"),
                ("USER_LAUNCH", "set"),
            ] {
                assert_eq!(
                    env.contains(&(key.into(), value.into())),
                    configured,
                    "{key}"
                );
            }
            assert!(env.contains(&(
                "CLAUDE_CONFIG_DIR".into(),
                if configured {
                    "user-dir".into()
                } else {
                    dir.path().to_string_lossy().into_owned()
                }
            )));
        }
    }

    // S-SE-3 (SEC): the CLI is often npm's `.cmd` shim, which runs `node` through cmd.exe, and cmd.exe looks in the current
    // folder first: the checkout of the session. The variable stops that; the user's launch settings do not take it back
    // (Windows names are not case-sensitive).
    #[test]
    fn ledger_draft_spawn_has_no_cwd_search() {
        let dir = crate::testing::temp_dir();
        for user_value in [None, Some("0")] {
            let mut settings = crate::model::Settings {
                claude_path: Some(
                    std::env::current_exe()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                ),
                ..Default::default()
            };
            if let Some(value) = user_value {
                settings.agents_launch.claude.env =
                    vec![("nodefaultcurrentdirectoryinexepath".into(), value.into())];
            }
            let command = draft_command(None, &settings, dir.path()).unwrap();
            let set: Vec<_> = command
                .as_std()
                .get_envs()
                .filter(|(name, _)| name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH))
                .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
                .collect();
            assert_eq!(set, [Some("1".to_owned())], "user value {user_value:?}");
        }
    }

    fn item(seq: i64, event: AgentEvent) -> TranscriptItem {
        TranscriptItem {
            seq,
            at: String::new(),
            event,
        }
    }

    #[test]
    fn prompt_is_bounded() {
        let items: Vec<_> = (0..500)
            .map(|i| {
                item(
                    i,
                    AgentEvent::UserMessage {
                        text: "x".repeat(5000),
                        attachments: vec![],
                        steered: false,
                    },
                )
            })
            .collect();
        let p = build_draft_prompt(&items, &"d".repeat(200_000), DEFAULT_LEDGER_TEMPLATE);
        assert_eq!(p.matches("[user]").count(), 200);
        assert!(p.contains("[… diff truncated: 140000 bytes omitted …]"));
        assert!(p.len() < 200 * 2_100 + 61_000 + 2_000);
        assert!(p.starts_with(DRAFT_INSTRUCTIONS));
    }

    #[test]
    fn prompt_pairs_tool_runs() {
        let items = vec![
            item(
                1,
                AgentEvent::ToolStarted {
                    id: "t1".into(),
                    name: "Bash".into(),
                    input: json!({"command":"cargo test --all-features"}),
                },
            ),
            item(
                2,
                AgentEvent::ToolFinished {
                    id: "t1".into(),
                    ok: false,
                    output_preview: "1 failed".into(),
                },
            ),
        ];
        assert!(
            build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE).contains(
                "[tool Bash] {\"command\":\"cargo test --all-features\"} → failed: 1 failed"
            )
        );
    }

    #[test]
    fn normalize_adds_heading_when_missing() {
        assert_eq!(
            normalize_draft("- **Fix**: x", "TICKET-12", "Gift"),
            "## TICKET-12 — Gift\n\n- **Fix**: x"
        );
        assert_eq!(
            normalize_draft("## TICKET-12 — G\n- a", "TICKET-12", "Gift"),
            "## TICKET-12 — G\n- a"
        );
        assert!(normalize_draft("## TICKET-123 — G", "TICKET-12", "Gift")
            .starts_with("## TICKET-12 — Gift\n\n"));
    }

    #[test]
    fn prompt_cuts_unicode_on_char_boundaries() {
        let items = vec![item(
            1,
            AgentEvent::Notice {
                text: "ế".repeat(3000),
            },
        )];
        let prompt = build_draft_prompt(&items, &"ế".repeat(20_001), "");
        assert!(prompt.contains(&format!("[notice] {}…", "ế".repeat(2000))));
        assert!(prompt.contains("[… diff truncated: 3 bytes omitted …]"));
    }
}
