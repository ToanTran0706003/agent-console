use super::model::{MeetingPeerUsage, MeetingTurn};
use crate::model::AgentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Pause,
}

/// A zero limit is unlimited.
pub fn level(used: u64, limit: u64) -> Level {
    // Same thresholds as team::budget_level.
    if limit == 0 {
        Level::Ok
    } else if used >= limit {
        Level::Pause
    } else if u128::from(used) * 5 >= u128::from(limit) * 4 {
        Level::Warn
    } else {
        Level::Ok
    }
}

pub struct Usage {
    pub per_agent: Vec<MeetingPeerUsage>,
    pub total: Option<u64>,
}

/// Each turn row holds one attempt's usage report.
pub fn usage(turns: &[MeetingTurn]) -> Usage {
    let mut total: Option<u64> = None;
    let mut per_agent: Vec<_> = [AgentKind::Claude, AgentKind::Codex]
        .into_iter()
        .map(|agent| MeetingPeerUsage {
            agent,
            tokens: None,
        })
        .collect();
    for turn in turns {
        if let Some(tokens) = turn.tokens {
            total = Some(total.unwrap_or(0).saturating_add(tokens));
            if let Some(peer) = per_agent.iter_mut().find(|peer| peer.agent == turn.agent) {
                peer.tokens = Some(peer.tokens.unwrap_or(0).saturating_add(tokens));
            }
        }
    }
    Usage { per_agent, total }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossing {
    None,
    Warn80,
    Pause100,
}

pub fn crossing(before: Level, after: Level, warned_80: bool) -> Crossing {
    match (before, after) {
        (Level::Ok, Level::Warn) if !warned_80 => Crossing::Warn80,
        (previous, Level::Pause) if previous != Level::Pause => Crossing::Pause100,
        _ => Crossing::None,
    }
}
