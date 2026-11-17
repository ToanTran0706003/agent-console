use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct UsageSettings {
    pub claude_enabled: bool,
    pub codex_enabled: bool,
    pub scope: UsageScope,
    pub range: UsageRange,
    pub session_search: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UsageScope {
    #[default]
    ThisApp,
    All,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UsageRange {
    D7,
    #[default]
    D30,
    D90,
    All,
}

impl UsageSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-SE-14
    #[test]
    fn se_usage_defaults_are_private_and_match_the_contract() {
        let expected = serde_json::json!({
            "claude_enabled": false, "codex_enabled": false, "scope": "this_app",
            "range": "d30", "session_search": false
        });
        assert_eq!(
            serde_json::to_value(UsageSettings::default()).unwrap(),
            expected
        );
        assert_eq!(
            serde_json::to_value(serde_json::from_str::<UsageSettings>("{}").unwrap()).unwrap(),
            expected
        );
    }
}
