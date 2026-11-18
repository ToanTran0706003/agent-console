use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QuickCommandAction {
    TerminalCommand,
    AgentPrompt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum QuickCommandScope {
    Global,
    Project { project_id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuickCommand {
    pub id: String,
    pub label: String,
    pub action: QuickCommandAction,
    pub agent: crate::model::AgentKind,
    pub command: String,
    pub prompt: String,
    #[serde(default = "default_append_enter")]
    pub append_enter: bool,
    pub scope: QuickCommandScope,
}

fn default_append_enter() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct QuickCommandsSettings {
    pub items: Vec<QuickCommand>,
}

#[allow(clippy::derivable_impls)] // The block contract requires an explicit Default.
impl Default for QuickCommandsSettings {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl QuickCommandsSettings {
    pub fn validate(&self) -> crate::Result<()> {
        let mut ids = BTreeSet::new();
        for item in &self.items {
            if item.id.trim().is_empty() || !ids.insert(&item.id) {
                return Err(crate::CoreError::Invalid(
                    "quick command ids must be non-empty and unique".into(),
                ));
            }
            if item.label.chars().count() > 80 {
                return Err(crate::CoreError::Invalid(
                    "quick command label must be at most 80 characters".into(),
                ));
            }
            if item.command.chars().count() > 4000 {
                return Err(crate::CoreError::Invalid(
                    "quick command command must be at most 4000 characters".into(),
                ));
            }
            if item.prompt.chars().count() > 6000 {
                return Err(crate::CoreError::Invalid(
                    "quick command prompt must be at most 6000 characters".into(),
                ));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-11: limits count Unicode characters, not UTF-8 bytes.
    #[test]
    fn se_quick_commands_text_limits() {
        let mut settings: QuickCommandsSettings = serde_json::from_value(json!({"items":[{
            "id":"x", "label":"X", "action":"agent_prompt", "agent":"claude",
            "command":"é".repeat(4000), "prompt":"😀".repeat(6000), "scope":{"type":"global"}
        }]}))
        .unwrap();
        assert!(settings.validate().is_ok());
        settings.items[0].command.push('é');
        assert!(settings
            .validate()
            .unwrap_err()
            .to_string()
            .contains("4000 characters"));
        settings.items[0].command.pop();
        settings.items[0].prompt.push('😀');
        assert!(settings
            .validate()
            .unwrap_err()
            .to_string()
            .contains("6000 characters"));
    }

    // S-SE-11
    #[test]
    fn se_quick_commands_defaults_round_trip_and_missing_keys() {
        let expected = json!({"items":[]});
        let defaults = QuickCommandsSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: QuickCommandsSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: QuickCommandsSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([{"items":[{"id":"x","label":"é".repeat(80),"action":"terminal_command","agent":"claude","command":"x".repeat(4000),"prompt":"","scope":{"type":"global"}}]},{"items":[{"id":"p","label":"Prompt","action":"agent_prompt","agent":"codex","command":"","prompt":"hi","append_enter":false,"scope":{"type":"project","project_id":"p1"}}]}]).as_array().unwrap() {
            let settings: QuickCommandsSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            assert_eq!(settings.items[0].append_enter, value["items"][0]["append_enter"].as_bool().unwrap_or(true));
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(serde_json::from_value::<QuickCommandsSettings>(encoded).unwrap(), settings);
        }
    }

    // S-SE-11
    #[test]
    fn se_quick_commands_validation_bounds() {
        for value in json!([{"items":[{"id":"","label":"X","action":"terminal_command","agent":"claude","command":"ls","prompt":"","scope":{"type":"global"}}]},{"items":[{"id":"x","label":"é".repeat(81),"action":"terminal_command","agent":"claude","command":"ls","prompt":"","scope":{"type":"global"}}]},{"items":[{"id":"x","label":"X","action":"terminal_command","agent":"claude","command":"é".repeat(4001),"prompt":"","scope":{"type":"global"}}]},{"items":[{"id":"x","label":"X","action":"terminal_command","agent":"claude","command":"ls","prompt":"","scope":{"type":"global"}},{"id":"x","label":"X","action":"terminal_command","agent":"claude","command":"ls","prompt":"","scope":{"type":"global"}}]}]).as_array().unwrap() {
            let settings: QuickCommandsSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_err(), "accepted {value}");
        }
    }
}
