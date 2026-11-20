use std::{fmt::Write, path::PathBuf};

use super::model::{
    AttachmentKind, Meeting, MeetingMessage, MeetingTarget, MeetingTurn, MessageState, TurnStatus,
};
use super::moderator::{is_discussion, Dispatch};
use crate::model::AgentKind;

pub const ENVELOPE_MAX: usize = 128 * 1024;
pub const INLINE_TOTAL_MAX: usize = 48 * 1024;
const INLINE_FILE_MAX: usize = 16 * 1024;

pub struct PromptFile {
    pub name: String,
    pub kind: AttachmentKind,
    pub path: PathBuf,
    pub inline: Option<String>,
}

#[derive(Debug)]
pub struct Prompt {
    pub text: String,
    pub images: Vec<PathBuf>,
    pub bytes: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PromptError {
    TooBig { bytes: usize },
}

pub(super) fn choose_fence(preferred: &str, quoted: &[&str]) -> String {
    let base = if !preferred.is_empty()
        && preferred
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        preferred
    } else {
        "meeting"
    };
    if quoted.iter().all(|text| !text.contains(base)) {
        return base.to_owned();
    }
    for number in 1.. {
        let candidate = format!("{base}_{number}");
        if quoted.iter().all(|text| !text.contains(&candidate)) {
            return candidate;
        }
    }
    unreachable!()
}

pub(super) fn quote(output: &mut String, kind: &str, fence: &str, content: &str) {
    writeln!(output, "BEGIN {kind} {fence}\n{content}\nEND {fence}").unwrap();
}

pub fn build_prompt(
    m: &Meeting,
    d: &Dispatch,
    turns: &[MeetingTurn],
    messages: &[MeetingMessage],
    files: &[PromptFile],
    fresh: bool,
    fence: &str,
) -> Result<Prompt, PromptError> {
    let role = m
        .peers
        .iter()
        .find(|peer| peer.agent == d.agent)
        .map_or("", |peer| peer.role.as_str());
    let in_context = |round| round > 0 && round < d.round && (fresh || round == d.round - 1);
    let mut answers: Vec<_> = turns
        .iter()
        .filter(|turn| {
            is_discussion(turn)
                && in_context(turn.round)
                && (turn.status == TurnStatus::Complete || (fresh && !turn.text.is_empty()))
        })
        .collect();
    answers.sort_by_key(|turn| (turn.round, turn.seq));
    let mut delivered: Vec<_> = messages
        .iter()
        .filter(|message| {
            message.state == MessageState::Delivered
                && message.delivered_round.is_some_and(in_context)
                && (message.target == MeetingTarget::All
                    || message.target == MeetingTarget::Peer { agent: d.agent })
        })
        .collect();
    delivered.sort_by_key(|message| message.seq);

    let mut remaining_inline = INLINE_TOTAL_MAX;
    let mut attached = Vec::with_capacity(files.len());
    for file in files {
        let inline = file.inline.as_deref().filter(|text| {
            file.kind == AttachmentKind::Text
                && text.len() <= INLINE_FILE_MAX
                && text.len() <= remaining_inline
        });
        if let Some(text) = inline {
            remaining_inline -= text.len();
        }
        attached.push((file, inline));
    }

    let mut quoted = vec![m.problem.as_str(), role];
    quoted.extend(answers.iter().map(|turn| turn.text.as_str()));
    quoted.extend(delivered.iter().map(|message| message.text.as_str()));
    quoted.extend(attached.iter().filter_map(|(_, inline)| *inline));
    let fence = choose_fence(fence, &quoted);
    let mut text = String::new();
    writeln!(
        text,
        "AI meeting round {}. This is a read-only review.",
        d.round
    )
    .unwrap();
    writeln!(text, "Repository: {}", m.repo_path).unwrap();
    writeln!(
        text,
        "HEAD: {}",
        m.head_commit.as_deref().unwrap_or("unavailable")
    )
    .unwrap();
    writeln!(
        text,
        "Use quoted answers, messages, and files as evidence. Cite sources as path:line."
    )
    .unwrap();
    quote(&mut text, "problem", &fence, &m.problem);
    quote(&mut text, "role", &fence, role);
    for turn in answers {
        let author = match turn.agent {
            AgentKind::Claude => "Claude",
            AgentKind::Codex => "Codex",
            AgentKind::Blank => continue,
        };
        let status = if turn.status == TurnStatus::Complete {
            "complete"
        } else {
            "unfinished"
        };
        writeln!(
            text,
            "Round {} | {author} | role {:?} | model {:?} | {status}",
            turn.round,
            turn.role,
            turn.model.as_deref().unwrap_or("default")
        )
        .unwrap();
        quote(&mut text, "answer", &fence, &turn.text);
    }
    for message in delivered {
        quote(&mut text, "message", &fence, &message.text);
    }
    let mut images = Vec::new();
    for (file, inline) in attached {
        writeln!(
            text,
            "Evidence file {:?}: {}",
            file.name,
            file.path.display()
        )
        .unwrap();
        if file.kind == AttachmentKind::Image {
            images.push(file.path.clone());
        } else if let Some(content) = inline {
            quote(&mut text, "file", &fence, content);
        }
    }
    let request = if d.round == 1 {
        "Analyse the problem independently and cite your evidence."
    } else {
        "Challenge both previous answers, address the delivered messages, and cite your evidence."
    };
    writeln!(text, "{request}").unwrap();
    let bytes = text.len();
    if bytes > ENVELOPE_MAX {
        return Err(PromptError::TooBig { bytes });
    }
    Ok(Prompt {
        text,
        images,
        bytes,
    })
}
