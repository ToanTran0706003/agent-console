use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Action ids match the suffixes of the 11 label keys in
/// ui/src/features/settings/shortcuts.ts, plus the two unassigned session actions and the session navigation
/// (ORCA_GAPS #1). A binding is a list of combos; for the slot actions the position is the slot:
/// `session-cycle` [previous, next] (Ctrl+Shift+ArrowUp / ArrowDown), `session-number` [1..9] (Alt+1..Alt+9).
/// UI contract: palette, create, sidebar, changes, escape, send, steer, permission, panes, reply, open,
/// new-claude-session, new-codex-session, session-cycle, session-number, focus-sessions, go-to-file, open-database,
/// settings.search
/// (Ctrl+Shift+D opens the database view, S-DB-5).
/// Kept here as documentation rather than adding an IPC command.
pub const SHORTCUT_ACTIONS: &[&str] = &[
    "palette",
    "create",
    "sidebar",
    "changes",
    "escape",
    "send",
    "steer",
    "permission",
    "panes",
    "reply",
    "open",
    "new-claude-session",
    "new-codex-session",
    "session-cycle",
    "session-number",
    "focus-sessions",
    "go-to-file",
    "open-database",
    "settings.search",
];

// Priority for Ctrl, Alt or Meta combinations only. Plain keys stay in the terminal,
// except an explicitly opted-in key belonging to the terminal's own UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TerminalPolicy {
    AppFirst,
    TerminalFirst,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ShortcutsSettings {
    pub bindings: BTreeMap<String, Vec<String>>,
    pub terminal_policy: TerminalPolicy,
}

impl Default for ShortcutsSettings {
    fn default() -> Self {
        Self {
            bindings: BTreeMap::new(),
            terminal_policy: TerminalPolicy::AppFirst,
        }
    }
}

impl ShortcutsSettings {
    pub fn validate(&self) -> crate::Result<()> {
        for (action, combos) in &self.bindings {
            if !SHORTCUT_ACTIONS.contains(&action.as_str()) {
                return Err(crate::CoreError::Invalid(format!(
                    "unknown shortcut action: {action}"
                )));
            }
            for combo in combos {
                if !valid_combo(combo) {
                    return Err(crate::CoreError::Invalid(format!(
                        "invalid shortcut combo: {combo}"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn valid_combo(combo: &str) -> bool {
    let mut parts: Vec<_> = combo.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let mut modifiers = std::collections::BTreeSet::new();
    if parts
        .iter()
        .any(|part| !matches!(*part, "Ctrl" | "Alt" | "Shift" | "Meta") || !modifiers.insert(*part))
    {
        return false;
    }
    (key.chars().count() == 1
        && !key.chars().any(char::is_whitespace)
        && !key.chars().any(char::is_control))
        || matches!(
            key,
            "Enter"
                | "Esc"
                | "Escape"
                | "Tab"
                | "Space"
                | "Backspace"
                | "Delete"
                | "Insert"
                | "Home"
                | "End"
                | "PageUp"
                | "PageDown"
                | "ArrowUp"
                | "ArrowDown"
                | "ArrowLeft"
                | "ArrowRight"
                | "CapsLock"
                | "NumLock"
                | "ScrollLock"
                | "Pause"
                | "PrintScreen"
        )
        || (1..=24).any(|n| key == format!("F{n}"))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-6, S-SE-2
    #[test]
    fn se_settings_search_default_and_rebinding() {
        assert!(ShortcutsSettings::default().bindings.is_empty());
        assert!(SHORTCUT_ACTIONS.contains(&"settings.search"));
        for bindings in [
            json!({"settings.search":["Ctrl+Shift+F"]}),
            json!({"settings.search":[]}),
        ] {
            let stored = json!({"bindings": bindings, "terminal_policy":"app_first"});
            let settings: ShortcutsSettings = serde_json::from_value(stored.clone()).unwrap();
            assert!(settings.validate().is_ok());
            assert_eq!(serde_json::to_value(&settings).unwrap(), stored);
            assert_eq!(
                serde_json::from_value::<ShortcutsSettings>(stored).unwrap(),
                settings
            );
        }
    }

    // S-SE-6
    #[test]
    fn se_shortcuts_defaults_round_trip_and_missing_keys() {
        let expected = json!({"bindings":{},"terminal_policy":"app_first"});
        let defaults = ShortcutsSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: ShortcutsSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: ShortcutsSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([{"terminal_policy":"terminal_first"},{"bindings":{"palette":[],"new-claude-session":["Ctrl+Shift+K"],"new-codex-session":["Meta+Enter"]}},{"bindings":{"open":["O","F12","Alt+ArrowUp"]}},{"bindings":{"session-cycle":["Ctrl+Shift+ArrowUp","Ctrl+Shift+ArrowDown"],"session-number":["Alt+1","Alt+2","Alt+3","Alt+4","Alt+5","Alt+6","Alt+7","Alt+8","Alt+9"],"focus-sessions":["Ctrl+Shift+0"],"go-to-file":["Ctrl+P"],"open-database":["Ctrl+Shift+D"]}}]).as_array().unwrap() {
            let settings: ShortcutsSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(serde_json::from_value::<ShortcutsSettings>(encoded).unwrap(), settings);
        }
    }

    // S-SE-6
    #[test]
    fn se_shortcuts_validation_bounds() {
        for action in SHORTCUT_ACTIONS {
            let settings = ShortcutsSettings {
                bindings: BTreeMap::from([(
                    (*action).into(),
                    vec!["Ctrl+Alt+Shift+Meta+K".into()],
                )]),
                ..Default::default()
            };
            assert!(settings.validate().is_ok(), "{action}");
        }
        for modifier in ["Ctrl", "Alt", "Shift", "Meta"] {
            assert!(!valid_combo(&format!("{modifier}+{modifier}+K")));
            assert!(!valid_combo(modifier));
        }
        for value in json!([{"bindings":{"unknown":["Ctrl+K"]}},{"bindings":{"palette":[""]}},{"bindings":{"palette":["Ctrl++K"]}},{"bindings":{"palette":["Ctrl+Ctrl+K"]}},{"bindings":{"palette":["Ctrl+"]}},{"bindings":{"palette":["Ctrl"]}},{"bindings":{"palette":["Hyper+K"]}},{"bindings":{"palette":["Ctrl+K+J"]}},{"bindings":{"palette":["Ctrl+Unknown"]}},{"bindings":{"palette":[" Ctrl+K"]}}]).as_array().unwrap() {
            let settings: ShortcutsSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_err(), "accepted {value}");
        }
    }
}
