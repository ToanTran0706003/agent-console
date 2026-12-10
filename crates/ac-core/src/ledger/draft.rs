use crate::error::ErrorCode;
use std::{borrow::Cow, collections::VecDeque, path::Path, process::Stdio, time::Duration};

use tokio::io::AsyncWriteExt;

use crate::{
    agents::event::AgentEvent,
    model::{Account, TranscriptItem},
    CoreError, Result,
};

pub const DRAFT_INSTRUCTIONS: &str = "You are writing one entry for a project ledger. Fill the template below using ONLY facts from the session transcript and the diff.\nOutput ONLY the filled Markdown section, starting with its \"## \" heading. Keep the template's lines and labels.\nUnder \"Tried, rejected\" list every approach the session tried and abandoned, one per line as \"  - <approach> — evidence: <why it was rejected>\". Write \"  - none\" if there were none.\nWrite \"unknown\" for anything the transcript does not show. Never invent test results or commit ids.";

pub const DRAFT_INPUT_CHARS: usize = 40_000;
const MAX_OPEN_TOOLS: usize = 256;
const MAX_FAILURE_MESSAGE_CHARS: usize = 120;
const MIN_FAILURE_MESSAGE_CHARS: usize = 41; // 40 message characters plus the ellipsis.

pub fn useful_lines(transcript: &[TranscriptItem]) -> Vec<String> {
    let mut state = UsefulLines::default();
    transcript
        .iter()
        .filter_map(|item| state.line(&item.event).map(|(line, _)| line))
        .collect()
}

fn cut(text: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    match text.char_indices().nth(limit) {
        Some((end, _)) => {
            let last = text[..end].char_indices().next_back().unwrap().0;
            format!("{}…", &text[..last])
        }
        None => text.into(),
    }
}

#[derive(Default)]
struct UsefulLines {
    tools: VecDeque<OpenTool>,
}

struct OpenTool {
    id: String,
    name: String,
    input: String,
}

struct FailureSummary {
    prefix: String,
    message: String,
}

impl FailureSummary {
    fn new(prefix: String, message: &str) -> Self {
        Self {
            prefix,
            message: cut(message.trim_start(), MAX_FAILURE_MESSAGE_CHARS),
        }
    }

    fn size_at(&self, message_limit: usize) -> usize {
        self.prefix.chars().count() + self.message.chars().count().min(message_limit) + 1
    }
}

impl UsefulLines {
    fn take_tool(&mut self, id: &str) -> Option<OpenTool> {
        let index = self.tools.iter().position(|tool| tool.id == id)?;
        self.tools.remove(index)
    }

    // A failure also has a compact form that leaves out verbose tool input.
    fn line(&mut self, event: &AgentEvent) -> Option<(String, Option<FailureSummary>)> {
        let line = match event {
            AgentEvent::UserMessage { text, .. } => format!("[user] {}", cut(text, 2000)),
            AgentEvent::AssistantText { text, .. } => format!("[agent] {}", cut(text, 2000)),
            AgentEvent::Notice { text } => format!("[notice] {}", cut(text, 2000)),
            AgentEvent::FileChanged { kind, path, .. } => {
                format!("[file {}] {}", cut(kind, 2000), cut(path, 2000))
            }
            AgentEvent::Error { message } => {
                return Some((
                    format!("[error] {}", cut(message, 2000)),
                    Some(FailureSummary::new("[error] ".into(), message)),
                ));
            }
            AgentEvent::ToolStarted { id, name, input } => {
                self.take_tool(id);
                if self.tools.len() == MAX_OPEN_TOOLS {
                    self.tools.pop_front();
                }
                self.tools.push_back(OpenTool {
                    id: id.clone(),
                    name: cut(name, 2000),
                    input: cut(&input.to_string(), 300),
                });
                return None;
            }
            AgentEvent::ToolFinished {
                id,
                ok,
                output_preview,
            } => {
                let started = self.take_tool(id);
                if *ok {
                    return None;
                }
                let preview = cut(output_preview, 1700);
                return Some(match started {
                    Some(OpenTool { name, input, .. }) => (
                        format!("[tool {name}] {input} → failed: {preview}"),
                        Some(FailureSummary::new(
                            format!("[tool {name}] failed: "),
                            output_preview,
                        )),
                    ),
                    None => (
                        format!("[tool] failed: {preview}"),
                        Some(FailureSummary::new(
                            "[tool] failed: ".into(),
                            output_preview,
                        )),
                    ),
                });
            }
            AgentEvent::TurnCompleted { .. }
            | AgentEvent::SessionStarted { .. }
            | AgentEvent::Exited { .. } => {
                self.tools.clear();
                return None;
            }
            _ => return None,
        };
        Some((line, None))
    }
}

struct PromptLine {
    order: usize,
    text: String,
    size: usize,
}

impl PromptLine {
    fn new(order: usize, text: String) -> Self {
        let size = text.chars().count() + 1;
        Self { order, text, size }
    }
}

#[derive(Default)]
struct PromptLines {
    lines: VecDeque<PromptLine>,
    size: usize,
}

impl PromptLines {
    fn push(&mut self, line: PromptLine) {
        self.size += line.size;
        self.lines.push_back(line);
    }

    fn push_recent(&mut self, line: PromptLine) {
        self.push(line);
        while self.size > DRAFT_INPUT_CHARS {
            self.drop_oldest();
        }
    }

    fn drop_oldest(&mut self) -> usize {
        let removed = self.lines.pop_front().map_or(0, |line| line.size);
        self.size -= removed;
        removed
    }
}

#[derive(Default)]
struct Failures {
    full: PromptLines,
    compact: Vec<(usize, FailureSummary)>,
    compact_min_size: usize,
    count: usize,
    overflowed: bool,
}

impl Failures {
    fn push(&mut self, full: PromptLine, compact: FailureSummary) {
        // Bound storage by the number of minimum-length summaries that could fit.
        let min_size = compact.size_at(MIN_FAILURE_MESSAGE_CHARS);
        if self.compact.len() == self.count && self.compact_min_size + min_size <= DRAFT_INPUT_CHARS
        {
            self.compact.push((full.order, compact));
            self.compact_min_size += min_size;
        }
        self.count += 1;

        if !self.overflowed {
            if self.full.size + full.size <= DRAFT_INPUT_CHARS {
                self.full.push(full);
            } else {
                self.full = PromptLines::default();
                self.overflowed = true;
            }
        }
    }

    fn fit_compact(mut self, available: usize) -> (PromptLines, String) {
        let marker = loop {
            let omitted = self.count - self.compact.len();
            let marker = if omitted == 0 {
                String::new()
            } else {
                format!("({omitted} additional failures omitted)\n")
            };
            if self.compact_min_size + marker.len() <= available {
                break marker;
            }
            let (_, summary) = self.compact.pop().expect("omission marker fits");
            self.compact_min_size -= summary.size_at(MIN_FAILURE_MESSAGE_CHARS);
        };
        let limit = if marker.is_empty() {
            self.compact_message_limit(available)
        } else {
            MIN_FAILURE_MESSAGE_CHARS
        };
        let mut lines = PromptLines::default();
        for (order, summary) in self.compact {
            let message = cut(&summary.message, limit);
            lines.push(PromptLine::new(order, summary.prefix + &message));
        }
        (lines, marker)
    }

    fn compact_message_limit(&self, available: usize) -> usize {
        let mut low = MIN_FAILURE_MESSAGE_CHARS;
        let mut high = MAX_FAILURE_MESSAGE_CHARS;
        while low < high {
            let limit = (low + high).div_ceil(2);
            let size: usize = self
                .compact
                .iter()
                .map(|(_, summary)| summary.size_at(limit))
                .sum();
            if size <= available {
                low = limit;
            } else {
                high = limit - 1;
            }
        }
        low
    }
}

/// Consumes chronological pages, retaining only prompt-sized line buffers and open tool pairs.
#[derive(Default)]
pub(crate) struct DraftTranscript {
    useful: UsefulLines,
    order: usize,
    context: PromptLines,
    successful: PromptLines,
    failed_agent: PromptLines,
    pending_agent: PromptLines,
    failures: Failures,
    turn_failed: bool,
    turn_completed: bool,
}

impl DraftTranscript {
    pub(crate) fn push_page(&mut self, page: &[TranscriptItem]) {
        for item in page {
            self.push(&item.event);
        }
    }

    fn push(&mut self, event: &AgentEvent) {
        let trailing_error = self.turn_completed && matches!(event, AgentEvent::Error { .. });
        // Both adapters emit Error after TurnCompleted. A queued user message or
        // an app notice can be recorded between these two adapter events.
        if self.turn_completed
            && matches!(
                event,
                AgentEvent::Error { .. }
                    | AgentEvent::AssistantText { .. }
                    | AgentEvent::ToolStarted { .. }
                    | AgentEvent::ToolFinished { .. }
                    | AgentEvent::TurnCompleted { .. }
                    | AgentEvent::SessionStarted { .. }
                    | AgentEvent::Exited { .. }
            )
        {
            self.turn_failed |= trailing_error;
            self.finish_turn();
        }
        match event {
            AgentEvent::TurnCompleted { .. } => self.turn_completed = true,
            AgentEvent::UserMessage { steered: false, .. } if !self.turn_completed => {
                self.finish_turn();
            }
            AgentEvent::SessionStarted { .. } | AgentEvent::Exited { .. } => self.finish_turn(),
            _ => {}
        }

        let Some((line, summary)) = self.useful.line(event) else {
            return;
        };
        self.order += 1;
        let line = PromptLine::new(self.order, line);
        if let Some(summary) = summary {
            // An Error immediately after completion belongs to the turn just finalized.
            self.turn_failed |= !trailing_error;
            self.failures.push(line, summary);
        } else if matches!(event, AgentEvent::AssistantText { .. }) {
            self.pending_agent.push_recent(line);
        } else {
            self.context.push_recent(line);
        }
    }

    fn finish_turn(&mut self) {
        let target = if self.turn_completed && !self.turn_failed {
            &mut self.successful
        } else {
            &mut self.failed_agent
        };
        for line in std::mem::take(&mut self.pending_agent).lines {
            target.push_recent(line);
        }
        self.turn_completed = false;
        self.turn_failed = false;
    }

    pub(crate) fn prompt(mut self, diff: &str, template: &str) -> String {
        const TEMPLATE_START: &str = "\n\n<template>\n";
        const TRANSCRIPT_START: &str = "\n</template>\n\n<transcript>\n";
        const DIFF_START: &str = "</transcript>\n\n<diff>\n";
        const END: &str = "\n</diff>";

        self.finish_turn();
        let diff = capped_diff(diff);
        let capacity = DRAFT_INPUT_CHARS
            - DRAFT_INSTRUCTIONS.chars().count()
            - TEMPLATE_START.len()
            - TRANSCRIPT_START.len()
            - DIFF_START.len()
            - END.len();
        let (template, lines, marker, remaining) =
            self.fit_transcript(template, capacity, diff.chars().count());
        let mut prompt =
            format!("{DRAFT_INSTRUCTIONS}{TEMPLATE_START}{template}{TRANSCRIPT_START}");
        for line in lines {
            prompt.push_str(&line.text);
            prompt.push('\n');
        }
        prompt.push_str(&marker);
        prompt.push_str(DIFF_START);
        prompt.push_str(&cut(&diff, remaining));
        prompt.push_str(END);
        prompt
    }

    fn fit_transcript(
        mut self,
        template: &str,
        capacity: usize,
        diff_size: usize,
    ) -> (String, Vec<PromptLine>, String, usize) {
        let (failures, marker) = if self.failures.overflowed || self.failures.full.size > capacity {
            self.failures.fit_compact(capacity)
        } else {
            (self.failures.full, String::new())
        };
        let capacity = capacity - marker.len();
        let template = cut(template, capacity - failures.size);
        let available = capacity - template.chars().count();
        let mut total =
            failures.size + self.context.size + self.successful.size + self.failed_agent.size;
        while self.successful.size > 0 && total + diff_size > available {
            total -= self.successful.drop_oldest();
        }
        for lines in [&mut self.context, &mut self.failed_agent] {
            while lines.size > 0 && total > available {
                total -= lines.drop_oldest();
            }
        }

        let mut lines: Vec<_> = failures
            .lines
            .into_iter()
            .chain(self.successful.lines)
            .chain(self.context.lines)
            .chain(self.failed_agent.lines)
            .collect();
        lines.sort_unstable_by_key(|line| line.order);
        (template, lines, marker, available - total)
    }
}

pub fn build_draft_prompt(transcript: &[TranscriptItem], diff: &str, template: &str) -> String {
    let mut lines = DraftTranscript::default();
    lines.push_page(transcript);
    lines.prompt(diff, template)
}

fn capped_diff(diff: &str) -> Cow<'_, str> {
    const DIFF_BYTES: usize = 60_000;
    if diff.len() <= DIFF_BYTES {
        return Cow::Borrowed(diff);
    }
    let mut end = DIFF_BYTES;
    while !diff.is_char_boundary(end) {
        end -= 1;
    }
    Cow::Owned(format!(
        "{}\n[… diff truncated: {} bytes omitted …]\n",
        &diff[..end],
        diff.len() - end
    ))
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
        .args([
            "-p",
            "--output-format",
            "json",
            "--max-turns",
            "1",
            "--tools",
            "",
            "--strict-mcp-config",
        ])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let model = &settings.source_control.ledger_model;
    if !model.is_empty() {
        command.args(["--model", model]);
    }
    command
        // the launch settings, then the account's login folder last (S-AC-2)
        .envs(crate::accounts::agent_env(
            settings,
            crate::model::AgentKind::Claude,
            account,
        )?)
        // after the user's and the account's environment: neither takes this back (names are not case-sensitive on Windows)
        .env(crate::proc::NO_CWD_SEARCH, "1");
    // a managed Claude launch has no API key (S-AC-17)
    for name in crate::accounts::agent_env_remove(crate::model::AgentKind::Claude, account) {
        command.env_remove(name);
    }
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
        // signed in (S-AC-17): the launch guard finds the login file by name and asks no CLI
        std::fs::write(dir.path().join(".credentials.json"), "").unwrap();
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
                settings.agents_launch.claude.env = vec![("USER_LAUNCH".into(), "set".into())];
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
            // the account's folder, whatever the launch settings hold (S-AC-2)
            assert!(env.contains(&(
                "CLAUDE_CONFIG_DIR".into(),
                dir.path().to_string_lossy().into_owned()
            )));
            // a launch setting that names a login folder is refused for the account, and applies on System default
            settings.agents_launch.claude.env =
                vec![("CLAUDE_CONFIG_DIR".into(), "user-dir".into())];
            let refused = draft_command(Some(&account), &settings, dir.path()).unwrap_err();
            assert_eq!(refused.code(), ErrorCode::AccountEnvOverride, "{refused}");
            let system = draft_command(None, &settings, dir.path()).unwrap();
            assert!(system
                .as_std()
                .get_envs()
                .any(|(key, value)| key == "CLAUDE_CONFIG_DIR"
                    && value == Some(std::ffi::OsStr::new("user-dir"))));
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

    // S-LG-3
    #[test]
    fn ledger_review_paged_transcript_matches_whole_read() {
        let items: Vec<_> = (1..=5_000)
            .map(|seq| {
                let event = match seq {
                    1_000 => AgentEvent::ToolStarted {
                        id: "cross-page".into(),
                        name: "Edit".into(),
                        input: json!("attempt"),
                    },
                    1_001 => AgentEvent::ToolFinished {
                        id: "cross-page".into(),
                        ok: false,
                        output_preview: "rejected".into(),
                    },
                    _ => AgentEvent::Notice {
                        text: format!("row {seq} {}", "x".repeat(80)),
                    },
                };
                item(seq, event)
            })
            .collect();
        let whole = build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE);
        let mut paged = DraftTranscript::default();
        for page in items.chunks(1_000) {
            paged.push_page(page);
        }
        let paged = paged.prompt("", DEFAULT_LEDGER_TEMPLATE);
        assert!(
            paged.contains("[tool Edit] \"attempt\" → failed: rejected"),
            "a tool started on one page must keep its name and input on the next"
        );
        assert!(
            paged == whole,
            "paged and whole reads must yield the same prompt"
        );
    }

    // S-LG-3
    #[test]
    fn ledger_review_interrupted_turns_clear_open_tool_pairs() {
        let mut draft = DraftTranscript::default();
        for i in 0..1_000 {
            draft.push(&AgentEvent::ToolStarted {
                id: i.to_string(),
                name: "Edit".into(),
                input: json!(null),
            });
            draft.push(&AgentEvent::TurnCompleted {
                duration_ms: None,
                input_tokens: None,
                output_tokens: None,
                cost_usd: None,
            });
        }
        assert_eq!(
            draft.useful.tools.len(),
            0,
            "interrupted turns in the same process must clear unfinished tool pairs"
        );
    }

    // S-LG-3
    #[test]
    fn ledger_review_caps_open_tool_pairs_oldest_first() {
        let mut useful = UsefulLines::default();
        for i in 0..257 {
            useful.line(&AgentEvent::ToolStarted {
                id: i.to_string(),
                name: format!("Edit{i}"),
                input: json!(null),
            });
        }
        assert_eq!(useful.tools.len(), 256, "open tool pairs must stay bounded");
        for (id, prefix) in [
            ("0", "[tool]"),
            ("1", "[tool Edit1]"),
            ("256", "[tool Edit256]"),
        ] {
            let (line, _) = useful
                .line(&AgentEvent::ToolFinished {
                    id: id.into(),
                    ok: false,
                    output_preview: "rejected".into(),
                })
                .unwrap();
            assert!(
                line.starts_with(prefix),
                "unexpected tool pairing for ID {id}"
            );
        }
    }

    // S-LG-3
    #[test]
    fn ledger_review_shortens_failure_messages_before_omitting_lines() {
        let message_start = format!("permission denied {}", "ế".repeat(30));
        let mut draft = DraftTranscript::default();
        for i in 0..400 {
            let id = i.to_string();
            draft.push(&AgentEvent::ToolStarted {
                id: id.clone(),
                name: format!("Edit{i:04}"),
                input: json!(null),
            });
            draft.push(&AgentEvent::ToolFinished {
                id,
                ok: false,
                output_preview: format!("{message_start}{}", "ế".repeat(1_800)),
            });
        }
        let prompt = draft.prompt("", DEFAULT_LEDGER_TEMPLATE);
        assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
        assert_eq!(
            prompt
                .lines()
                .filter(|line| line.starts_with("[tool "))
                .count(),
            400,
            "all failures must fit after shortening their messages"
        );
        for (i, line) in prompt
            .lines()
            .filter(|line| line.starts_with("[tool "))
            .enumerate()
        {
            assert!(
                line.starts_with(&format!("[tool Edit{i:04}] failed: {message_start}")),
                "failure {i} must retain the operation name and message start"
            );
        }
        assert!(!prompt.contains("additional failures omitted"));
    }

    // S-LG-3
    #[test]
    fn ledger_review_error_after_completion_keeps_agent_explanation() {
        let mut items = vec![
            item(
                1,
                AgentEvent::AssistantText {
                    id: "failed".into(),
                    text: "explanation of the aborted edit".into(),
                },
            ),
            item(
                2,
                AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                },
            ),
            item(
                4,
                AgentEvent::Error {
                    message: "edit aborted".into(),
                },
            ),
        ];
        items.extend((5..35).map(|seq| {
            item(
                seq,
                AgentEvent::Notice {
                    text: "later context ".repeat(150),
                },
            )
        }));
        let prompt = build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE);
        assert!(prompt.contains("[error] edit aborted"));
        assert!(
            prompt.contains("[agent] explanation of the aborted edit"),
            "an error emitted after completion must protect the failed turn's agent text"
        );
        items.insert(
            2,
            item(
                3,
                AgentEvent::UserMessage {
                    text: "queued request".into(),
                    attachments: vec![],
                    steered: false,
                },
            ),
        );
        let prompt = build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE);
        assert!(prompt.contains("[agent] explanation of the aborted edit"));
    }

    // S-LG-3
    #[test]
    fn ledger_review_failure_overflow_preserves_evidence_and_counts_omissions() {
        let items: Vec<_> = (0..5_000)
            .flat_map(|i| {
                [
                    item(
                        2 * i,
                        AgentEvent::ToolStarted {
                            id: i.to_string(),
                            name: format!("Edit{i:04}"),
                            input: json!("input ".repeat(60)),
                        },
                    ),
                    item(
                        2 * i + 1,
                        AgentEvent::ToolFinished {
                            id: i.to_string(),
                            ok: false,
                            output_preview: format!("permission denied {}", "ế".repeat(1_800)),
                        },
                    ),
                ]
            })
            .collect();
        let prompt = build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE);
        let kept: Vec<_> = prompt
            .lines()
            .filter(|line| line.starts_with("[tool"))
            .collect();
        assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
        assert!(
            !kept.is_empty()
                && kept.iter().enumerate().all(|(i, line)| {
                    line.starts_with(&format!("[tool Edit{i:04}]"))
                        && line.contains("permission denied")
                }),
            "kept failures must include the operation name and error message, oldest first"
        );
        assert!(kept.len() < 5_000);
        assert!(prompt.contains(&format!(
            "({} additional failures omitted)",
            5_000 - kept.len()
        )));
    }

    // S-LG-3
    #[test]
    fn ledger_review_diff_respects_utf8_byte_cap() {
        let diff = format!("a{} after byte cap", "ế".repeat(25_000));
        let prompt = build_draft_prompt(&[], &diff, "");
        let body = prompt.split_once("<diff>\n").unwrap().1;
        assert!(
            body.starts_with(&format!("a{}\n", "ế".repeat(19_999))),
            "the diff must stop at the UTF-8 boundary before 60,000 bytes"
        );
        assert!(!body.contains("after byte cap"));
        assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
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
        assert!(p.contains("[user]"));
        assert!(p.chars().count() <= DRAFT_INPUT_CHARS);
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
        let prompt = build_draft_prompt(&items, &"ế".repeat(45_000), "");
        assert!(prompt.contains(&format!("[notice] {}…", "ế".repeat(1999))));
        assert!(prompt.contains(&format!(
            "{}\n[… diff truncated: 75000 bytes omitted …]",
            "ế".repeat(20_000)
        )));
        assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
    }
}
