use crate::agents::event::AgentEvent;
use crate::model::SessionState;

#[derive(Debug)]
pub enum StateInput<'a> {
    Codex(super::terminal::CodexOsc),
    Spawned,
    TerminalReady,
    Agent(&'a AgentEvent),
    UserSent,
    UserStopped,
    Slept,
    Woke,
    ProcessExited { code: Option<i32>, terminal: bool },
    MarkedDone,
}

pub fn next_state(current: SessionState, ev: &StateInput) -> SessionState {
    use SessionState::*;
    match (current, ev) {
        (Starting | Working | WaitingInput | NeedsPermission | Done | Error, StateInput::Codex(state)) => {
            match state {
                super::terminal::CodexOsc::Working => Working,
                super::terminal::CodexOsc::Blocked => NeedsPermission,
                super::terminal::CodexOsc::Done | super::terminal::CodexOsc::Idle => WaitingInput,
            }
        }
        (Starting | Working | WaitingInput, StateInput::Agent(AgentEvent::Notice { text }))
            if text == "notice.team_trust" =>
        {
            NeedsPermission
        }
        (_, StateInput::Spawned) => Starting,
        (_, StateInput::Slept) => Sleeping,
        (_, StateInput::MarkedDone) => Done,
        (Starting | WaitingInput | Done, StateInput::UserSent) => Working,
        (Starting, StateInput::Agent(AgentEvent::SessionStarted { .. })) => WaitingInput,
        (Starting, StateInput::TerminalReady) => WaitingInput,
        (
            Working,
            StateInput::Agent(
                AgentEvent::PermissionRequested { .. } | AgentEvent::QuestionAsked { .. },
            ),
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
        (state, StateInput::Agent(AgentEvent::Error { .. })) if state != Exited => Error,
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
        ];
        for (from, input, to) in cases {
            assert_eq!(next_state(from, &input), to, "from {from:?}");
        }
    }
}
