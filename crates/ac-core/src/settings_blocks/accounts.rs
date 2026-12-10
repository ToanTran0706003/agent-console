use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Settings › Accounts (S-AC-16).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AccountsSettings {
    /// What a Claude switch does to the running Claude terminals on the old account.
    pub running_claude: RunningSwitch,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunningSwitch {
    #[default]
    Ask,
    Restart,
    Keep,
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-AC-16
    #[test]
    fn running_claude_is_ask_by_default_and_when_absent() {
        let expected = serde_json::json!({ "running_claude": "ask" });
        assert_eq!(
            serde_json::to_value(AccountsSettings::default()).unwrap(),
            expected
        );
        assert_eq!(
            serde_json::to_value(serde_json::from_str::<AccountsSettings>("{}").unwrap()).unwrap(),
            expected
        );
    }
}
