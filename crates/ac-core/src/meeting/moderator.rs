use std::collections::BTreeMap;

use super::model::{Meeting, MeetingMessage, MeetingState, MeetingTurn, TurnKind, TurnStatus};
use crate::model::AgentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dispatch {
    pub agent: AgentKind,
    pub round: u32,
    pub kind: TurnKind,
    pub attempt: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Dispatch(Vec<Dispatch>),
    Hold,
    AwaitUser,
}

fn kind(round: u32) -> TurnKind {
    if round == 1 {
        TurnKind::Analysis
    } else {
        TurnKind::Critique
    }
}

fn dispatch(agent: AgentKind, round: u32, attempt: u32) -> Dispatch {
    Dispatch {
        agent,
        round,
        kind: kind(round),
        attempt,
    }
}

pub(super) fn is_discussion(turn: &MeetingTurn) -> bool {
    turn.round > 0 && turn.kind == kind(turn.round)
}

fn both_complete(turns: &[MeetingTurn], round: u32) -> bool {
    [AgentKind::Claude, AgentKind::Codex].iter().all(|agent| {
        turns.iter().any(|turn| {
            turn.round == round
                && turn.agent == *agent
                && is_discussion(turn)
                && turn.status == TurnStatus::Complete
        })
    })
}

pub fn next_action(m: &Meeting, turns: &[MeetingTurn], _messages: &[MeetingMessage]) -> Action {
    if m.state != MeetingState::Running {
        return Action::Hold;
    }
    let mut round = m.round.max(1);
    if both_complete(turns, round) {
        if round >= 10 || (round >= m.round_limit && !m.extra_round_queued) {
            return Action::AwaitUser;
        }
        round += 1;
    }
    if turns
        .iter()
        .any(|turn| turn.round == round && is_discussion(turn))
    {
        return Action::Hold;
    }
    Action::Dispatch(
        m.peers
            .iter()
            .map(|peer| dispatch(peer.agent, round, 1))
            .collect(),
    )
}

pub fn retry_dispatches(m: &Meeting, turns: &[MeetingTurn]) -> Vec<Dispatch> {
    let round = m.round.max(1);
    m.peers
        .iter()
        .filter_map(|peer| {
            let mut last = None;
            for turn in turns.iter().filter(|turn| {
                turn.round == round && turn.agent == peer.agent && is_discussion(turn)
            }) {
                if turn.status == TurnStatus::Complete {
                    return None;
                }
                if last.is_none_or(|previous: &MeetingTurn| turn.attempt > previous.attempt) {
                    last = Some(turn);
                }
            }
            let attempt = match last {
                None => 1,
                Some(turn)
                    if matches!(turn.status, TurnStatus::Failed | TurnStatus::Interrupted) =>
                {
                    turn.attempt.checked_add(1)?
                }
                Some(_) => return None,
            };
            Some(dispatch(peer.agent, round, attempt))
        })
        .collect()
}

pub fn finish_cutoff(turns: &[MeetingTurn]) -> u32 {
    let mut completed = BTreeMap::new();
    for turn in turns
        .iter()
        .filter(|turn| is_discussion(turn) && turn.status == TurnStatus::Complete)
    {
        let peer = match turn.agent {
            AgentKind::Claude => 0b01,
            AgentKind::Codex => 0b10,
            AgentKind::Blank => continue,
        };
        *completed.entry(turn.round).or_insert(0) |= peer;
    }
    completed
        .into_iter()
        .rev()
        .find_map(|(round, peers)| (peers == 0b11).then_some(round))
        .unwrap_or(0)
}
