use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct LaunchExtras {
    pub args: String,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AgentsLaunchSettings {
    pub claude: LaunchExtras,
    pub codex: LaunchExtras,
    // ponytail: CLI trust configuration formats are unconfirmed; store the choice without writing CLI files.
    pub trust_workspace: bool,
}

impl Default for AgentsLaunchSettings {
    fn default() -> Self {
        Self {
            claude: LaunchExtras::default(),
            codex: LaunchExtras::default(),
            trust_workspace: true,
        }
    }
}

impl AgentsLaunchSettings {
    pub fn validate(&self) -> crate::Result<()> {
        for extras in [&self.claude, &self.codex] {
            if extras
                .env
                .iter()
                .any(|(key, _)| key.trim().is_empty() || key.contains('='))
            {
                return Err(crate::CoreError::Invalid(
                    "agents_launch env keys must be non-empty and contain no '='".into(),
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

    // S-SE-3
    #[test]
    fn agents_launch_defaults_and_serde_contract() {
        let defaults: AgentsLaunchSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(defaults, AgentsLaunchSettings::default());
        assert_eq!(
            serde_json::to_value(defaults).unwrap(),
            json!({"claude":{"args":"","env":[]},"codex":{"args":"","env":[]},"trust_workspace":true})
        );
        let value = json!({"claude":{"args":"--verbose","env":[["A","1"]]},"codex":{"args":"","env":[]},"trust_workspace":false});
        let settings: AgentsLaunchSettings = serde_json::from_value(value.clone()).unwrap();
        settings.validate().unwrap();
        assert_eq!(serde_json::to_value(settings).unwrap(), value);
    }

    // S-SE-3
    #[test]
    fn agents_launch_validate_env_keys() {
        for agent in ["claude", "codex"] {
            for key in ["", "  ", "A=B"] {
                let settings: AgentsLaunchSettings =
                    serde_json::from_value(json!({agent:{"env":[[key,"value"]]}})).unwrap();
                assert!(settings.validate().is_err(), "accepted {agent} key {key:?}");
            }
            let settings: AgentsLaunchSettings =
                serde_json::from_value(json!({agent:{"env":[["A",""],["B","x=y"]]}})).unwrap();
            settings.validate().unwrap();
        }
    }
}
