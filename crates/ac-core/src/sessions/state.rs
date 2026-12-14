use super::terminal::CodexOsc;
use crate::agents::event::AgentEvent;
use crate::model::SessionState;

#[derive(Debug)]
pub enum StateInput<'a> {
    Spawned,
    TerminalReady,
    RemoteEnded(SessionState),
    RemoteLaunchUncertain,
    Agent(&'a AgentEvent),
    InteractiveWait,
    UserSent,
    UserStopped,
    Slept,
    Woke,
    ProcessExited { code: Option<i32>, terminal: bool },
    MarkedDone,
    Codex(CodexOsc),
}

pub fn next_state(current: SessionState, ev: &StateInput) -> SessionState {
    use SessionState::*;
    match (current, ev) {
        (_, StateInput::RemoteLaunchUncertain) => Disconnected,
        (state, StateInput::RemoteEnded(next)) if state != Sleeping => *next,
        // A Codex terminal's own word on what it does (`OSC 7501`). Working and Blocked come from wherever the session
        // is awake, as the first output of a Done or Error one does (`UserSent`); Done and Idle end a turn only, so a
        // session the user marked done, or that failed, stays so, as it did when the quiet of the output said Idle.
        (
            Starting | Working | WaitingInput | NeedsPermission | Done | Error,
            StateInput::Codex(CodexOsc::Working),
        ) => Working,
        (
            Starting | Working | WaitingInput | NeedsPermission | Done | Error,
            StateInput::Codex(CodexOsc::Blocked),
        ) => NeedsPermission,
        (
            Starting | Working | NeedsPermission,
            StateInput::Codex(CodexOsc::Done | CodexOsc::Idle),
        ) => WaitingInput,
        (Starting | Working | WaitingInput, StateInput::Agent(AgentEvent::Notice { text }))
            if text == "notice.team_trust" || text == "notice.team_open_terminal" =>
        {
            NeedsPermission
        }
        (_, StateInput::Spawned) => Starting,
        (_, StateInput::Slept) => Sleeping,
        (_, StateInput::MarkedDone) => Done,
        (Starting | WaitingInput | Done, StateInput::UserSent) => Working,
        (Starting, StateInput::Agent(AgentEvent::SessionStarted { .. })) => WaitingInput,
        (Starting, StateInput::TerminalReady) => WaitingInput,
        // A request needs you whenever it comes while the agent is awake: during a turn, after the turn's end (a
        // background task) or while the agent starts. The answer hands the session back to the agent (Working).
        (
            Starting | WaitingInput | Working,
            StateInput::Agent(
                AgentEvent::PermissionRequested { .. } | AgentEvent::QuestionAsked { .. },
            )
            | StateInput::InteractiveWait,
        ) => NeedsPermission,
        (
            NeedsPermission,
            StateInput::Agent(
                AgentEvent::PermissionResolved { .. } | AgentEvent::QuestionResolved { .. },
            ),
        ) => Working,
        (Working | NeedsPermission, StateInput::Agent(AgentEvent::TurnCompleted { .. })) => {
            WaitingInput
        }
        (Starting | Working | NeedsPermission, StateInput::UserStopped) => WaitingInput,
        // S-CH-19: a conversation the agent could not resume is an error too
        (
            state,
            StateInput::Agent(AgentEvent::Error { .. } | AgentEvent::ConversationMissing { .. }),
        ) if state != Exited && state != Disconnected => Error,
        (Error, StateInput::UserSent) => Working,
        (Sleeping, StateInput::Woke) => Starting,
        (state, StateInput::ProcessExited { code, terminal }) if state != Sleeping => {
            if *code == Some(0) && *terminal {
                Exited
            } else {
                Error
            }
        }
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use super::next_state;
    use super::StateInput;
    use crate::agents::event::{AgentEvent, PermissionDecision};
    use crate::model::SessionState;
    use crate::model::SessionState::{
        Done, Error, Exited, NeedsPermission, Sleeping, Starting, WaitingInput, Working,
    };
    use crate::sessions::terminal::CodexOsc;

    // S-CH-19
    #[test]
    fn a_missing_conversation_fails_every_state_but_exited_and_disconnected() {
        for state in [
            Starting,
            Working,
            NeedsPermission,
            WaitingInput,
            Error,
            Done,
            Sleeping,
            Exited,
            SessionState::Disconnected,
        ] {
            let expected = if matches!(state, Exited | SessionState::Disconnected) {
                state
            } else {
                Error
            };
            assert_eq!(
                next_state(
                    state,
                    &StateInput::Agent(&AgentEvent::ConversationMissing {
                        agent_ref: "abc".into()
                    })
                ),
                expected,
                "{state:?}"
            );
        }
    }

    // S-CH-12
    #[test]
    fn subagent_events_do_not_change_session_state() {
        use serde_json::json;
        for value in [
            json!({"type":"task_started","id":"tool","description":"Check","agent_type":null,"background":false}),
            json!({"type":"task_progress","id":"tool","description":"Checking"}),
            json!({"type":"task_finished","id":"tool","status":"failed","summary":null}),
        ] {
            let event: AgentEvent = serde_json::from_value(value).unwrap();
            for state in [
                Starting,
                Working,
                NeedsPermission,
                WaitingInput,
                Done,
                Error,
                Sleeping,
                Exited,
            ] {
                assert_eq!(next_state(state, &StateInput::Agent(&event)), state);
            }
        }
    }

    fn permission() -> AgentEvent {
        AgentEvent::PermissionRequested {
            request_id: "1".into(),
            tool: "Bash".into(),
            input: serde_json::json!({}),
            reason: None,
            choices: None,
            deadline: "t".into(),
        }
    }

    fn question() -> AgentEvent {
        AgentEvent::QuestionAsked {
            request_id: "2".into(),
            questions: Vec::new(),
            deadline: "t".into(),
        }
    }

    fn turn_completed() -> AgentEvent {
        AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: None,
            output_tokens: None,
            cost_usd: None,
        }
    }

    // S-GL-7, S-NT-1: a permission or a question that comes after the turn's end (a background task) or while the
    // agent starts needs you, as one during a turn does.
    #[test]
    fn a_request_while_waiting_or_starting_needs_you() {
        let (perm, ask) = (permission(), question());
        for from in [WaitingInput, Starting] {
            for input in [
                StateInput::Agent(&perm),
                StateInput::Agent(&ask),
                StateInput::InteractiveWait,
            ] {
                assert_eq!(
                    next_state(from, &input),
                    NeedsPermission,
                    "from {from:?} on {input:?}"
                );
            }
        }
    }

    // S-GL-7, S-NT-1: the answer hands the session back to the agent, and the agent's next turn end leaves it waiting.
    #[test]
    fn a_request_answered_after_the_turn_ends_in_waiting_input() {
        let perm = permission();
        let allowed = AgentEvent::PermissionResolved {
            request_id: "1".into(),
            decision: PermissionDecision::Allow,
            auto: false,
            app_closed: false,
        };
        let ask = question();
        let answered = AgentEvent::QuestionResolved {
            request_id: "2".into(),
            answers: Some(vec![vec!["Yes".into()]]),
            auto: false,
            app_closed: false,
        };
        let done = turn_completed();
        for (request, answer) in [(&perm, &allowed), (&ask, &answered)] {
            let mut state = WaitingInput;
            let mut seen = vec![state];
            for event in [request, answer, &done] {
                state = next_state(state, &StateInput::Agent(event));
                seen.push(state);
            }
            assert_eq!(
                seen,
                [WaitingInput, NeedsPermission, Working, WaitingInput],
                "{request:?}"
            );
        }
    }

    #[test]
    fn transition_table() {
        let started = AgentEvent::SessionStarted {
            agent_ref: "r".into(),
            model: None,
            run_id: None,
        };
        let perm = AgentEvent::PermissionRequested {
            request_id: "1".into(),
            tool: "Bash".into(),
            input: serde_json::json!({}),
            reason: None,
            choices: None,
            deadline: "t".into(),
        };
        let resolved = AgentEvent::PermissionResolved {
            request_id: "1".into(),
            decision: PermissionDecision::Allow,
            auto: false,
            app_closed: false,
        };
        let done = AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: None,
            output_tokens: None,
            cost_usd: None,
        };
        let err = AgentEvent::Error {
            message: "x".into(),
        };
        let cases: Vec<(SessionState, StateInput, SessionState)> = vec![
            (Done, StateInput::Spawned, Starting),
            (Starting, StateInput::UserSent, Working),
            (WaitingInput, StateInput::UserSent, Working),
            (Done, StateInput::UserSent, Working),
            (Starting, StateInput::Agent(&started), WaitingInput),
            (Starting, StateInput::TerminalReady, WaitingInput),
            (Working, StateInput::TerminalReady, Working),
            (NeedsPermission, StateInput::TerminalReady, NeedsPermission),
            (Sleeping, StateInput::TerminalReady, Sleeping),
            (Working, StateInput::Agent(&perm), NeedsPermission),
            (NeedsPermission, StateInput::Agent(&resolved), Working),
            (Working, StateInput::Agent(&done), WaitingInput),
            (NeedsPermission, StateInput::Agent(&done), WaitingInput),
            (Working, StateInput::UserStopped, WaitingInput),
            (Starting, StateInput::UserStopped, WaitingInput),
            (NeedsPermission, StateInput::UserStopped, WaitingInput),
            (Working, StateInput::Agent(&err), Error),
            (Exited, StateInput::Agent(&err), Exited),
            (Error, StateInput::UserSent, Working),
            (Working, StateInput::Slept, Sleeping),
            (Sleeping, StateInput::Woke, Starting),
            (
                Working,
                StateInput::ProcessExited {
                    code: Some(0),
                    terminal: true,
                },
                Exited,
            ),
            (
                Working,
                StateInput::ProcessExited {
                    code: Some(0),
                    terminal: false,
                },
                Error,
            ),
            (
                Working,
                StateInput::ProcessExited {
                    code: Some(1),
                    terminal: true,
                },
                Error,
            ),
            (
                Sleeping,
                StateInput::ProcessExited {
                    code: None,
                    terminal: false,
                },
                Sleeping,
            ),
            (Working, StateInput::MarkedDone, Done),
            (WaitingInput, StateInput::Agent(&done), WaitingInput),
            (Starting, StateInput::Woke, Starting),
            (Done, StateInput::UserStopped, Done),
            // S-TEAM-12: a Codex terminal's OSC 7501 states
            (Starting, StateInput::Codex(CodexOsc::Working), Working),
            (Starting, StateInput::Codex(CodexOsc::Idle), WaitingInput),
            (WaitingInput, StateInput::Codex(CodexOsc::Working), Working),
            (
                Working,
                StateInput::Codex(CodexOsc::Blocked),
                NeedsPermission,
            ),
            (
                NeedsPermission,
                StateInput::Codex(CodexOsc::Working),
                Working,
            ),
            (Working, StateInput::Codex(CodexOsc::Done), WaitingInput),
            (Working, StateInput::Codex(CodexOsc::Idle), WaitingInput),
            (
                NeedsPermission,
                StateInput::Codex(CodexOsc::Idle),
                WaitingInput,
            ),
            (
                WaitingInput,
                StateInput::Codex(CodexOsc::Idle),
                WaitingInput,
            ),
            (Done, StateInput::Codex(CodexOsc::Working), Working),
            (Error, StateInput::Codex(CodexOsc::Blocked), NeedsPermission),
            (Done, StateInput::Codex(CodexOsc::Idle), Done),
            (Error, StateInput::Codex(CodexOsc::Done), Error),
            (Sleeping, StateInput::Codex(CodexOsc::Working), Sleeping),
            (Sleeping, StateInput::Codex(CodexOsc::Blocked), Sleeping),
            (Exited, StateInput::Codex(CodexOsc::Working), Exited),
            (Exited, StateInput::Codex(CodexOsc::Idle), Exited),
        ];
        for (from, input, to) in cases {
            assert_eq!(next_state(from, &input), to, "from {from:?}");
        }
    }
}
