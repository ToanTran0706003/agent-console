//! S-SW-6, 7: the pure brief builder `build_brief` (M15-T04). No I/O, no clock, no process: the same input gives the same
//! bytes. It reads `UserMessage` (text only), `AssistantText`, `ToolStarted` (name only, for counts), `FileChanged` (path
//! only) and `AgentSwitched`; never a tool's output or input, thinking or an attachment (ARCHITECTURE §17.5).
use std::collections::BTreeSet;

use super::model::HandoffLabels;
use crate::agents::event::AgentEvent;
use crate::model::{AgentKind, TranscriptItem};

pub const BRIEF_MAX_CHARS: usize = 8_000;
pub const BRIEF_TURNS: usize = 4;
pub const EDITED_BRIEF_MAX_BYTES: usize = 64 * 1024;
/// Each section's share of `BRIEF_MAX_CHARS`, its heading included; the last turns get what the others leave.
const NEXT_STEP_CHARS: usize = 2_000;
const ORIGINAL_CHARS: usize = 1_500;
const CHANGES_CHARS: usize = 1_500;
const SINCE_CHARS: usize = 500;
const FILES_SHOWN: usize = 30;
/// Between two sections, and between two turns.
const GAP: &str = "\n\n";

/// What git says about the worktree when the dialog opens (`diff --stat <base>...HEAD`, the status counts).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitFacts {
    pub diff_stat: String,
    pub staged: u32,
    pub changed: u32,
    pub untracked: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BriefInput {
    /// The whole transcript, in seq order.
    pub items: Vec<TranscriptItem>,
    pub from: AgentKind,
    pub to: AgentKind,
    /// `Some`: the target resumes its own conversation, which it left at this seq (S-SW-7).
    pub resume_since_seq: Option<i64>,
    pub git: Option<GitFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub text: String,
    /// `ceil(chars / 4)`.
    pub est_tokens: u32,
    /// A section was cut or a turn left out for room.
    pub truncated: bool,
    /// The unanswered message, whole (S-SW-14 sends it again).
    pub next_step: Option<String>,
}

/// The last `UserMessage` with no `AssistantText` after it: its turn ended with a limit, an error or a stop.
pub fn unanswered(items: &[TranscriptItem]) -> Option<&TranscriptItem> {
    for item in items.iter().rev() {
        match item.event {
            AgentEvent::AssistantText { .. } => return None,
            AgentEvent::UserMessage { .. } => return Some(item),
            _ => {}
        }
    }
    None
}

pub fn build_brief(input: &BriefInput, labels: &HandoffLabels) -> Brief {
    let items = &input.items;
    let agent = agent_name(input.from);
    let next = unanswered(items);
    let next_step = next
        .and_then(|item| user_text(&item.event))
        .map(str::to_owned);
    let mut cut_any = false;
    let mut section = |label: &str, body: &str, share: usize| {
        let heading = format!("## {label}");
        let room = share.saturating_sub(heading.chars().count() + 1);
        let (body, was_cut) = cut(body, room);
        cut_any |= was_cut;
        format!("{heading}\n{body}")
    };
    let next_section = next_step
        .as_deref()
        .map(|text| section(&labels.next_step, &quote(text), NEXT_STEP_CHARS));
    let mut parts = Vec::new();
    match input.resume_since_seq {
        Some(since) => {
            let after: Vec<&TranscriptItem> =
                items.iter().filter(|item| item.seq > since).collect();
            let activity = Activity::of(after.iter().copied());
            if activity.happened() {
                let mut body = Vec::new();
                body.extend(activity.counts(labels));
                body.extend(file_lines(&activity.files));
                body.extend(activity.last_text.map(str::to_owned));
                body.extend(input.git.as_ref().and_then(|git| non_empty(&git.diff_stat)));
                let label = labels.since_other.replace("{agent}", agent);
                parts.push(section(&label, &body.join("\n"), SINCE_CHARS));
            }
        }
        None => {
            let first = items.iter().find(|item| user_text(&item.event).is_some());
            let original = first
                .and_then(|item| user_text(&item.event))
                .map(|text| section(&labels.original_request, text, ORIGINAL_CHARS));
            let changes = changes(items, input.git.as_ref(), labels)
                .map(|body| section(&labels.changes, &body, CHANGES_CHARS));
            let used: usize = [&original, &changes, &next_section]
                .iter()
                .filter_map(|part| part.as_ref())
                .map(|part| part.chars().count() + GAP.len())
                .sum();
            let skip = [first, next]
                .iter()
                .flatten()
                .map(|item| item.seq)
                .collect::<Vec<_>>();
            let heading = format!("## {}", labels.done_by.replace("{agent}", agent));
            let room = BRIEF_MAX_CHARS.saturating_sub(used + heading.chars().count() + 1);
            let turns = turns(items, &skip, labels, room, &mut cut_any)
                .map(|body| format!("{heading}\n{body}"));
            parts.extend([original, turns, changes].into_iter().flatten());
        }
    }
    parts.extend(next_section);
    let text = parts.join(GAP);
    Brief {
        est_tokens: u32::try_from(text.chars().count().div_ceil(4)).unwrap_or(u32::MAX),
        text,
        truncated: cut_any,
        next_step,
    }
}

/// The turns of the current agent's last run (after the last switch from another agent), at most `BRIEF_TURNS`, in
/// order: the user's text (left out when another section shows it), the agent's last message, the counts. The oldest
/// turns go first when there is no room, then the last one is cut.
fn turns(
    items: &[TranscriptItem],
    skip: &[i64],
    labels: &HandoffLabels,
    room: usize,
    cut_any: &mut bool,
) -> Option<String> {
    let run = items
        .iter()
        .rposition(
            |item| matches!(&item.event, AgentEvent::AgentSwitched { from, to, .. } if from != to),
        )
        .map_or(0, |at| at + 1);
    let mut starts: Vec<usize> = (run..items.len())
        .filter(|&i| user_text(&items[i].event).is_some())
        .collect();
    starts = starts.split_off(starts.len().saturating_sub(BRIEF_TURNS));
    let mut blocks: Vec<String> = starts
        .iter()
        .enumerate()
        .filter_map(|(n, &start)| {
            let end = starts.get(n + 1).copied().unwrap_or(items.len());
            let turn = &items[start..end];
            let activity = Activity::of(turn.iter());
            let mut lines = Vec::new();
            if !skip.contains(&turn[0].seq) {
                lines.extend(user_text(&turn[0].event).map(quote));
            }
            lines.extend(activity.last_text.map(str::to_owned));
            lines.extend(activity.counts(labels));
            (!lines.is_empty()).then(|| lines.join("\n"))
        })
        .collect();
    while blocks.len() > 1 && blocks.join(GAP).chars().count() > room {
        blocks.remove(0);
        *cut_any = true;
    }
    let (text, was_cut) = cut(&blocks.join(GAP), room);
    *cut_any |= was_cut;
    (!text.is_empty()).then_some(text)
}

/// The files the session's agents changed, `git diff --stat`, and the uncommitted counts when there are any.
fn changes(
    items: &[TranscriptItem],
    git: Option<&GitFacts>,
    labels: &HandoffLabels,
) -> Option<String> {
    let mut lines = file_lines(&Activity::of(items.iter()).files);
    if let Some(git) = git {
        lines.extend(non_empty(&git.diff_stat));
        if git.staged + git.changed + git.untracked > 0 {
            lines.push(
                labels
                    .uncommitted
                    .replace("{staged}", &git.staged.to_string())
                    .replace("{changed}", &git.changed.to_string())
                    .replace("{untracked}", &git.untracked.to_string()),
            );
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// What the agent did over some items: commands run, files changed, its last message.
#[derive(Default)]
struct Activity<'a> {
    commands: usize,
    files: BTreeSet<&'a str>,
    last_text: Option<&'a str>,
}

impl<'a> Activity<'a> {
    fn of(items: impl Iterator<Item = &'a TranscriptItem>) -> Self {
        let mut activity = Activity::default();
        for item in items {
            match &item.event {
                // The chat's own count (`COMMAND_TOOLS` of `ui/src/features/chat/group.ts`).
                AgentEvent::ToolStarted { name, .. } if name == "Bash" || name == "PowerShell" => {
                    activity.commands += 1
                }
                AgentEvent::FileChanged { path, .. } => {
                    activity.files.insert(path.as_str());
                }
                AgentEvent::AssistantText { text, .. } if !text.trim().is_empty() => {
                    activity.last_text = Some(text.trim())
                }
                _ => {}
            }
        }
        activity
    }

    fn happened(&self) -> bool {
        self.commands > 0 || !self.files.is_empty() || self.last_text.is_some()
    }

    /// "Đã chạy n lệnh, sửa m file", when it ran or changed anything.
    fn counts(&self, labels: &HandoffLabels) -> Option<String> {
        (self.commands > 0 || !self.files.is_empty()).then(|| {
            labels
                .ran
                .replace("{n}", &self.commands.to_string())
                .replace("{m}", &self.files.len().to_string())
        })
    }
}

/// At most `FILES_SHOWN` paths, then "+n".
fn file_lines(files: &BTreeSet<&str>) -> Vec<String> {
    let mut lines: Vec<String> = files
        .iter()
        .take(FILES_SHOWN)
        .map(|path| (*path).to_owned())
        .collect();
    if files.len() > FILES_SHOWN {
        lines.push(format!("+{}", files.len() - FILES_SHOWN));
    }
    lines
}

fn user_text(event: &AgentEvent) -> Option<&str> {
    match event {
        AgentEvent::UserMessage { text, .. } if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    }
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim_end();
    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// A user's message as a quote, line by line.
fn quote(text: &str) -> String {
    text.lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn agent_name(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Claude => "Claude",
        AgentKind::Codex => "Codex",
        AgentKind::Blank => "",
    }
}

/// `text` in at most `max` characters; a longer one ends with "…" and never ends inside what reads as one character
/// (a base and its combining marks, an emoji sequence joined by ZWJ, a flag). Also says whether it cut.
fn cut(text: &str, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text.to_owned(), false);
    }
    if max == 0 {
        return (String::new(), true);
    }
    let mut end = text
        .char_indices()
        .nth(max - 1)
        .map_or(text.len(), |(at, _)| at);
    loop {
        let prev = text[..end].chars().next_back();
        let next = text[end..].chars().next();
        // Between the two letters of a flag: an odd run of regional indicators before the cut, one after it.
        let in_flag = next.is_some_and(regional)
            && text[..end]
                .chars()
                .rev()
                .take_while(|c| regional(*c))
                .count()
                % 2
                == 1;
        let inside = next.is_some_and(extends) || prev == Some('\u{200D}') || in_flag;
        match prev {
            Some(c) if inside => end -= c.len_utf8(),
            _ => break,
        }
    }
    (format!("{}…", &text[..end]), true)
}

/// A mark that belongs to the character before it: combining marks, variation selectors, ZWJ, skin tones, tag letters.
fn extends(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}' | '\u{200D}' | '\u{1F3FB}'..='\u{1F3FF}'
        | '\u{E0020}'..='\u{E007F}')
}

fn regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use AgentKind::{Claude, Codex};

    fn labels() -> HandoffLabels {
        HandoffLabels {
            original_request: "Yêu cầu gốc".into(),
            done_by: "Đã làm ({agent})".into(),
            changes: "Thay đổi".into(),
            next_step: "Việc tiếp theo".into(),
            since_other: "Trong lúc đó {agent} đã làm".into(),
            ran: "Đã chạy {n} lệnh, sửa {m} file".into(),
            uncommitted:
                "Chưa commit: {staged} đã stage, {changed} đã sửa, {untracked} chưa theo dõi".into(),
        }
    }

    fn transcript(events: Vec<AgentEvent>) -> Vec<TranscriptItem> {
        events
            .into_iter()
            .enumerate()
            .map(|(i, event)| TranscriptItem {
                seq: i as i64 + 1,
                at: "2026-11-26T10:00:00Z".into(),
                event,
            })
            .collect()
    }

    fn user(text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.into(),
            attachments: vec![],
            steered: false,
        }
    }

    fn said(text: &str) -> AgentEvent {
        AgentEvent::AssistantText {
            id: "a".into(),
            text: text.into(),
        }
    }

    fn tool(name: &str) -> AgentEvent {
        AgentEvent::ToolStarted {
            id: "t".into(),
            name: name.into(),
            input: json!({"command": "dotnet test"}),
        }
    }

    fn edited(path: &str) -> AgentEvent {
        AgentEvent::FileChanged {
            id: "f".into(),
            path: path.into(),
            kind: "edit".into(),
            diff: None,
        }
    }

    fn turn_end() -> AgentEvent {
        AgentEvent::TurnCompleted {
            duration_ms: Some(5),
            input_tokens: None,
            output_tokens: None,
            cost_usd: None,
        }
    }

    fn switched(from: AgentKind, to: AgentKind) -> AgentEvent {
        AgentEvent::AgentSwitched {
            from,
            to,
            account_changed: from == to,
            handoff_id: None,
            est_tokens: None,
        }
    }

    fn limit() -> AgentEvent {
        AgentEvent::LimitReached {
            window: Some("five_hour".into()),
            model: None,
            resets_at: Some("2026-11-26T16:30:00Z".into()),
            message: None,
        }
    }

    const ORIGINAL: &str =
        "Đồng bộ hoá đơn sang SAP bị lặp khi retry. Tìm nguyên nhân và sửa, có test.";
    const NEXT: &str = "Ok, sửa luôn phần log cho rõ nữa nhé.";

    /// Claude's three turns: the original request, a fix, then a message the limit left unanswered.
    fn claude_work() -> Vec<AgentEvent> {
        vec![
            user(ORIGINAL),
            tool("PowerShell"),
            tool("Read"),
            edited("src/RetryQueueTests.cs"),
            said("Test đỏ: Retry_does_not_resend_same_change."),
            turn_end(),
            user("Sửa luôn đi."),
            tool("PowerShell"),
            edited("src/RetryQueue.cs"),
            edited("src/RetryQueue.cs"),
            said("Nguyên nhân: RetryQueue.Enqueue không kiểm tra ChangeID đã gửi."),
            turn_end(),
            user(NEXT),
            limit(),
            turn_end(),
        ]
    }

    /// Codex's turn after the switch.
    fn codex_work() -> Vec<AgentEvent> {
        vec![
            switched(Claude, Codex),
            user("Thêm log khi retry bị bỏ qua."),
            tool("Bash"),
            tool("Bash"),
            edited("src/RetryLog.cs"),
            said("Đã thêm log, test xanh."),
            turn_end(),
        ]
    }

    const DIFF_STAT: &str = " src/RetryQueue.cs      | 22 ++++++++++++++++------\n src/RetryQueueTests.cs | 41 +++++++++++++++++++++++++++++++++++++++++\n 2 files changed, 59 insertions(+), 4 deletions(-)\n";

    fn git() -> Option<GitFacts> {
        Some(GitFacts {
            diff_stat: DIFF_STAT.into(),
            staged: 0,
            changed: 2,
            untracked: 1,
        })
    }

    fn input(
        events: Vec<AgentEvent>,
        from: AgentKind,
        to: AgentKind,
        since: Option<i64>,
        git: Option<GitFacts>,
    ) -> BriefInput {
        BriefInput {
            items: transcript(events),
            from,
            to,
            resume_since_seq: since,
            git,
        }
    }

    const FIRST_SWITCH: &str = "## Yêu cầu gốc
Đồng bộ hoá đơn sang SAP bị lặp khi retry. Tìm nguyên nhân và sửa, có test.

## Đã làm (Claude)
Test đỏ: Retry_does_not_resend_same_change.
Đã chạy 1 lệnh, sửa 1 file

> Sửa luôn đi.
Nguyên nhân: RetryQueue.Enqueue không kiểm tra ChangeID đã gửi.
Đã chạy 1 lệnh, sửa 1 file

## Thay đổi
src/RetryQueue.cs
src/RetryQueueTests.cs
 src/RetryQueue.cs      | 22 ++++++++++++++++------
 src/RetryQueueTests.cs | 41 +++++++++++++++++++++++++++++++++++++++++
 2 files changed, 59 insertions(+), 4 deletions(-)
Chưa commit: 0 đã stage, 2 đã sửa, 1 chưa theo dõi

## Việc tiếp theo
> Ok, sửa luôn phần log cho rõ nữa nhé.";

    // S-SW-6, S-SW-7
    #[test]
    fn brief_table() {
        let answered = claude_work()[..12].to_vec();
        let mut account = claude_work();
        account.insert(6, switched(Claude, Claude));
        let mut back_to_claude = claude_work()[..6].to_vec();
        back_to_claude.extend(codex_work());
        let mut both = claude_work();
        both.extend(codex_work());
        let cases: [(&str, BriefInput, &str); 6] = [
            ("first switch", input(claude_work(), Claude, Codex, None, git()), FIRST_SWITCH),
            (
                "switch back: Claude resumes its own conversation, left at seq 15",
                input(both, Codex, Claude, Some(15), git()),
                "## Trong lúc đó Codex đã làm
Đã chạy 2 lệnh, sửa 1 file
src/RetryLog.cs
Đã thêm log, test xanh.
 src/RetryQueue.cs      | 22 ++++++++++++++++------
 src/RetryQueueTests.cs | 41 +++++++++++++++++++++++++++++++++++++++++
 2 files changed, 59 insertions(+), 4 deletions(-)",
            ),
            (
                "no git changes: the files the agents changed only",
                input(claude_work(), Claude, Codex, None, Some(GitFacts::default())),
                "## Yêu cầu gốc
Đồng bộ hoá đơn sang SAP bị lặp khi retry. Tìm nguyên nhân và sửa, có test.

## Đã làm (Claude)
Test đỏ: Retry_does_not_resend_same_change.
Đã chạy 1 lệnh, sửa 1 file

> Sửa luôn đi.
Nguyên nhân: RetryQueue.Enqueue không kiểm tra ChangeID đã gửi.
Đã chạy 1 lệnh, sửa 1 file

## Thay đổi
src/RetryQueue.cs
src/RetryQueueTests.cs

## Việc tiếp theo
> Ok, sửa luôn phần log cho rõ nữa nhé.",
            ),
            (
                "nothing unanswered: no next step",
                input(answered, Claude, Codex, None, None),
                "## Yêu cầu gốc
Đồng bộ hoá đơn sang SAP bị lặp khi retry. Tìm nguyên nhân và sửa, có test.

## Đã làm (Claude)
Test đỏ: Retry_does_not_resend_same_change.
Đã chạy 1 lệnh, sửa 1 file

> Sửa luôn đi.
Nguyên nhân: RetryQueue.Enqueue không kiểm tra ChangeID đã gửi.
Đã chạy 1 lệnh, sửa 1 file

## Thay đổi
src/RetryQueue.cs
src/RetryQueueTests.cs",
            ),
            (
                "an account switch: the same agent, a new conversation; its earlier turns still count",
                input(account, Claude, Claude, None, git()),
                FIRST_SWITCH,
            ),
            (
                "a new conversation after the other agent: only the current agent's turns are its work",
                input(back_to_claude, Codex, Claude, None, git()),
                "## Yêu cầu gốc
Đồng bộ hoá đơn sang SAP bị lặp khi retry. Tìm nguyên nhân và sửa, có test.

## Đã làm (Codex)
> Thêm log khi retry bị bỏ qua.
Đã thêm log, test xanh.
Đã chạy 2 lệnh, sửa 1 file

## Thay đổi
src/RetryLog.cs
src/RetryQueueTests.cs
 src/RetryQueue.cs      | 22 ++++++++++++++++------
 src/RetryQueueTests.cs | 41 +++++++++++++++++++++++++++++++++++++++++
 2 files changed, 59 insertions(+), 4 deletions(-)
Chưa commit: 0 đã stage, 2 đã sửa, 1 chưa theo dõi",
            ),
        ];
        for (case, input, expected) in cases {
            let brief = build_brief(&input, &labels());
            assert_eq!(brief.text, expected, "{case}");
            assert_eq!(
                brief.est_tokens as usize,
                expected.chars().count().div_ceil(4),
                "{case}"
            );
            assert!(!brief.truncated, "{case}");
        }
    }

    // S-SW-6
    #[test]
    fn brief_is_deterministic() {
        let input = input(claude_work(), Claude, Codex, None, git());
        let first = build_brief(&input, &labels());
        assert!(
            first.text.contains(ORIGINAL),
            "a brief with content: {:?}",
            first.text
        );
        assert_eq!(build_brief(&input.clone(), &labels()), first);
        let mut both = claude_work();
        both.extend(codex_work());
        let back = input_with(both, Some(15));
        let once = build_brief(&back, &labels());
        assert!(once.text.contains("src/RetryLog.cs"));
        assert_eq!(
            build_brief(&back, &labels()).text.as_bytes(),
            once.text.as_bytes()
        );
    }

    fn input_with(events: Vec<AgentEvent>, since: Option<i64>) -> BriefInput {
        input(events, Codex, Claude, since, git())
    }

    // S-SW-6
    #[test]
    fn brief_cap_8000_chars_never_splits_char() {
        // Precomposed Vietnamese, an emoji of one character and one joined by ZWJ.
        let long = |unit: &str, chars: usize| unit.repeat(chars / unit.chars().count() + 1);
        let next = long("Tiếp tục 👨‍👩‍👧 sửa ", 3_000);
        let mut events = vec![user(&long("Yêu cầu dài 😀 ", 3_000))];
        for turn in 0..6 {
            events.push(user(&long(&format!("Lượt {turn} của người dùng "), 1_500)));
            events.push(tool("Bash"));
            for file in 0..7 {
                events.push(edited(&format!("src/file_{turn}_{file}.rs")));
            }
            events.push(said(&long("Câu trả lời của agent ệ ", 1_500)));
            events.push(turn_end());
        }
        events.push(user(&next));
        events.push(limit());
        let git = GitFacts {
            diff_stat: long(" src/a.rs | 1 +\n", 2_000),
            staged: 1,
            changed: 2,
            untracked: 3,
        };
        let brief = build_brief(&input(events, Claude, Codex, None, Some(git)), &labels());
        let chars = brief.text.chars().count();
        assert!(chars <= BRIEF_MAX_CHARS, "{chars} characters");
        assert!(
            chars > BRIEF_MAX_CHARS - 200,
            "the shares are used: {chars}"
        );
        assert!(brief.truncated);
        assert_eq!(brief.est_tokens as usize, chars.div_ceil(4));
        // The whole message stays for the scheduled send; its section is cut.
        assert_eq!(brief.next_step.as_deref(), Some(next.trim()));
        let sections: Vec<&str> = brief.text.split("\n\n## ").collect();
        assert_eq!(sections.len(), 4, "{sections:?}");
        assert!(sections[0].starts_with("## Yêu cầu gốc\n") && sections[0].ends_with('…'));
        assert!(sections[0].chars().count() <= 1_500);
        assert!(
            sections[3].starts_with("Việc tiếp theo\n> Tiếp tục") && sections[3].ends_with('…')
        );
        assert!(sections[3].chars().count() + 3 <= 2_000);
        // At most 30 paths, then the count of the rest.
        assert!(
            sections[2].contains("src/file_4_1.rs\n+12\n"),
            "{}",
            sections[2]
        );
        // The last turn is kept, the oldest go first.
        assert!(sections[1].contains("Lượt 5"));
        assert!(!sections[1].contains("Lượt 0"));
        for (part, end) in brief
            .text
            .match_indices('…')
            .map(|(at, _)| (&brief.text[..at], at))
        {
            let last = part.chars().next_back().unwrap();
            assert!(
                last != '\u{200D}' && !extends(last),
                "cut inside a character at {end}"
            );
        }

        // What reads as one character is never split.
        for (text, max, expected) in [
            ("Tiếng Việt", 5, "Tiến…"),
            ("Vie\u{0323}\u{0302}t Nam", 4, "Vi…"),
            ("ab👨\u{200D}👩\u{200D}👧c", 5, "ab…"),
            ("ab👨\u{200D}👩\u{200D}👧c", 6, "ab…"),
            ("a🇻🇳b", 3, "a…"),
            ("a🇻🇳🇺🇸b", 4, "a🇻🇳…"),
            ("a👍🏽b", 3, "a…"),
            ("a❤\u{FE0F}b", 3, "a…"),
            ("ngắn", 4, "ngắn"),
            ("😀😀😀", 2, "😀…"),
        ] {
            let (out, was_cut) = cut(text, max);
            assert_eq!(out, expected, "{text:?} in {max}");
            assert_eq!(was_cut, out != text);
            assert!(out.chars().count() <= max);
        }
    }

    // S-SW-6
    #[test]
    fn brief_original_request_is_first_user_message() {
        let mut events = vec![
            AgentEvent::SessionStarted {
                agent_ref: "c1".into(),
                model: None,
                run_id: None,
            },
            AgentEvent::Notice {
                text: "ready".into(),
            },
        ];
        events.extend(claude_work()[..12].to_vec());
        events.extend(codex_work());
        for n in 0..5 {
            events.push(user(&format!("Lượt thêm {n}")));
            events.push(said("Xong."));
        }
        let brief = build_brief(&input_with(events, None), &labels());
        assert!(
            brief.text.starts_with(&format!(
                "## Yêu cầu gốc\n{ORIGINAL}\n\n## Đã làm (Codex)\n"
            )),
            "{}",
            brief.text
        );
        assert_eq!(brief.text.matches(ORIGINAL).count(), 1);
        // The last four turns only.
        assert!(!brief.text.contains("Lượt thêm 0") && brief.text.contains("> Lượt thêm 1\nXong."));
    }

    // S-SW-6
    #[test]
    fn brief_unanswered_last_message_is_next_step() {
        let ends: [(&str, Vec<AgentEvent>); 3] = [
            ("a limit", vec![limit(), turn_end()]),
            (
                "an error",
                vec![AgentEvent::Error {
                    message: "boom".into(),
                }],
            ),
            ("a stop", vec![tool("Bash"), turn_end()]),
        ];
        let multi = "Ok, sửa luôn phần log.\nRồi chạy lại test.";
        for (end, tail) in ends {
            let mut events = claude_work()[..12].to_vec();
            events.push(user(multi));
            events.extend(tail);
            let items = transcript(events.clone());
            assert_eq!(unanswered(&items).map(|item| item.seq), Some(13), "{end}");
            let brief = build_brief(&input(events, Claude, Codex, None, None), &labels());
            assert_eq!(brief.next_step.as_deref(), Some(multi), "{end}");
            assert!(
                brief.text.ends_with(
                    "\n\n## Việc tiếp theo\n> Ok, sửa luôn phần log.\n> Rồi chạy lại test."
                ),
                "{end}: {}",
                brief.text
            );
            // Its text is the next step, not one of the turns.
            assert_eq!(brief.text.matches("Rồi chạy lại test.").count(), 1, "{end}");
        }
        // An answer after it: nothing is unanswered.
        let items = transcript(claude_work()[..12].to_vec());
        assert_eq!(unanswered(&items), None);
        let brief = build_brief(
            &input(claude_work()[..12].to_vec(), Claude, Codex, None, None),
            &labels(),
        );
        assert_eq!(brief.next_step, None);
        assert!(!brief.text.contains("Việc tiếp theo"));
    }

    // S-SW-7
    #[test]
    fn brief_since_section_counts_files_commands_last_message() {
        let mut events = claude_work();
        events.extend(codex_work());
        events.extend([
            user("Đổi tên biến cho rõ."),
            tool("PowerShell"),
            tool("Grep"),
            edited("src/RetryLog.cs"),
            edited("src/RetryQueue.cs"),
            said("Đã đổi tên."),
            turn_end(),
        ]);
        let brief = build_brief(&input_with(events, Some(15)), &labels());
        // Only what happened after seq 15: 3 commands (Grep is no command), 2 files once each, the last message.
        assert_eq!(
            brief.text,
            format!(
                "## Trong lúc đó Codex đã làm\nĐã chạy 3 lệnh, sửa 2 file\nsrc/RetryLog.cs\nsrc/RetryQueue.cs\nĐã đổi tên.\n{}",
                DIFF_STAT.trim_end()
            )
        );
        // Nothing since and nothing unanswered: the box is empty and nothing is sent.
        let mut quiet = claude_work()[..12].to_vec();
        quiet.push(switched(Claude, Codex));
        let brief = build_brief(&input_with(quiet.clone(), Some(12)), &labels());
        assert_eq!(
            (brief.text.as_str(), brief.est_tokens, brief.next_step),
            ("", 0, None)
        );
        // Nothing since, but the message the limit stopped is still unanswered: the next step alone.
        let brief = build_brief(&input_with(claude_work(), Some(15)), &labels());
        assert_eq!(brief.text, format!("## Việc tiếp theo\n> {NEXT}"));
    }

    // S-SW-6
    #[test]
    fn brief_never_includes_tool_output_or_thinking() {
        let planted = vec![
            user(ORIGINAL),
            AgentEvent::UserMessage {
                text: "Xem ảnh này.".into(),
                attachments: vec![r"C:\SECRET-attachment\a.png".into()],
                steered: false,
            },
            AgentEvent::Thinking {
                id: "th".into(),
                summary: Some("SECRET-thinking".into()),
            },
            AgentEvent::ToolStarted {
                id: "t1".into(),
                name: "Bash".into(),
                input: json!({"command": "echo SECRET-command"}),
            },
            AgentEvent::ToolFinished {
                id: "t1".into(),
                ok: true,
                output_preview: "SECRET-output".into(),
            },
            AgentEvent::PermissionRequested {
                request_id: "p".into(),
                tool: "Bash".into(),
                input: json!({"command": "SECRET-permission"}),
                reason: Some("SECRET-reason".into()),
                deadline: "2026-11-26T10:00:00Z".into(),
                choices: None,
            },
            AgentEvent::FileChanged {
                id: "f".into(),
                path: "src/a.rs".into(),
                kind: "edit".into(),
                diff: Some("+SECRET-diff".into()),
            },
            AgentEvent::Error {
                message: "SECRET-error".into(),
            },
            AgentEvent::Notice {
                text: "SECRET-notice".into(),
            },
            said("Đã sửa."),
            user(NEXT),
        ];
        let mut back = planted.clone();
        back.insert(0, switched(Codex, Claude));
        for input in [
            input(planted.clone(), Claude, Codex, None, git()),
            input(back, Claude, Codex, Some(1), git()),
        ] {
            let brief = build_brief(&input, &labels());
            assert!(
                brief.text.contains("Đã sửa.") && brief.text.contains(NEXT),
                "{}",
                brief.text
            );
            assert!(
                brief.text.contains("Đã chạy 1 lệnh, sửa 1 file"),
                "{}",
                brief.text
            );
            assert!(!brief.text.contains("SECRET"), "{}", brief.text);
        }
    }
}
