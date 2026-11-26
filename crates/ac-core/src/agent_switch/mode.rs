//! S-SW-10: the pure permission mode map `map_mode` (M15-T04).
use crate::model::{AgentKind, PermissionMode};

/// The mode a session goes on with on `to`, and whether it differs from `mode`. Switching back restores the mode `to`
/// last had in this session (Plan first included), never Bypass. Otherwise Ask and Accept edits carry over, Plan first
/// becomes Ask where only Claude has it, and Bypass becomes Ask (Q1: an agent never starts a conversation without
/// asking; the user turns Bypass on again with its two presses, S-PM-2).
pub fn map_mode(
    mode: PermissionMode,
    to: AgentKind,
    last_on_target: Option<PermissionMode>,
) -> (PermissionMode, bool) {
    use PermissionMode::{Ask, Bypass, Plan};
    let next = match last_on_target {
        Some(last) if last != Bypass && (last != Plan || to == AgentKind::Claude) => last,
        _ => match mode {
            Plan if to == AgentKind::Claude => Plan,
            Plan | Bypass => Ask,
            other => other,
        },
    };
    (next, next != mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentKind::{Claude, Codex};
    use PermissionMode::{AcceptEdits, Ask, Bypass, Plan};

    // S-SW-10
    #[test]
    fn mode_map_table() {
        for (mode, to, last, expected) in [
            (Ask, Codex, None, (Ask, false)),
            (AcceptEdits, Codex, None, (AcceptEdits, false)),
            (Plan, Codex, None, (Ask, true)),
            (Bypass, Codex, None, (Ask, true)),
            // Q1 holds for a new conversation of the same agent too (an account switch).
            (Bypass, Claude, None, (Ask, true)),
            (Plan, Claude, None, (Plan, false)),
            // Back to an agent: the mode it last had here, Plan first included.
            (Ask, Claude, Some(Plan), (Plan, true)),
            (AcceptEdits, Codex, Some(Ask), (Ask, true)),
            (Ask, Codex, Some(AcceptEdits), (AcceptEdits, true)),
            // Never Bypass again: the current mode maps instead.
            (AcceptEdits, Claude, Some(Bypass), (AcceptEdits, false)),
            (Plan, Codex, Some(Bypass), (Ask, true)),
            (Bypass, Claude, Some(Bypass), (Ask, true)),
            // A Plan first Codex cannot have is not restored.
            (AcceptEdits, Codex, Some(Plan), (AcceptEdits, false)),
        ] {
            assert_eq!(
                map_mode(mode, to, last),
                expected,
                "{mode:?} to {to:?}, last {last:?}"
            );
        }
    }
}
