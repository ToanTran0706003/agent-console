use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AgentChoices {
    pub claude: Option<String>,
    pub codex: Option<String>,
}

impl AgentChoices {
    pub fn for_agent(&self, agent: crate::model::AgentKind) -> Option<String> {
        match agent {
            crate::model::AgentKind::Claude => self.claude.clone(),
            crate::model::AgentKind::Codex => self.codex.clone(),
            crate::model::AgentKind::Blank => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorktreeSettings {
    pub nest_by_project: bool,
    pub refresh_local_base: bool,
    pub default_model: AgentChoices,
    pub default_effort: AgentChoices,
    pub auto_resume_on_restart: bool,
    pub idle_sleep_minutes: Option<u32>,
}

impl Default for WorktreeSettings {
    fn default() -> Self {
        Self {
            nest_by_project: true,
            refresh_local_base: false,
            default_model: Default::default(),
            default_effort: Default::default(),
            auto_resume_on_restart: false,
            idle_sleep_minutes: None,
        }
    }
}

impl WorktreeSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if self
            .idle_sleep_minutes
            .is_some_and(|n| !(1..=1440).contains(&n))
        {
            return Err(crate::CoreError::Invalid(
                "idle_sleep_minutes must be between 1 and 1440".into(),
            ));
        }
        for value in [
            &self.default_model.claude,
            &self.default_model.codex,
            &self.default_effort.claude,
            &self.default_effort.codex,
        ]
        .into_iter()
        .flatten()
        {
            if value.chars().count() > 256 || value.contains('\0') {
                return Err(crate::CoreError::Invalid(
                    "Model and effort must be at most 256 characters without NUL".into(),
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

    // S-SE-5
    #[test]
    fn g2_worktree_defaults_roundtrip_and_validation() {
        let expected = json!({"nest_by_project":true,"refresh_local_base":false,
            "default_model":{"claude":null,"codex":null},
            "default_effort":{"claude":null,"codex":null},
            "auto_resume_on_restart":false,"idle_sleep_minutes":null});
        assert_eq!(
            serde_json::to_value(WorktreeSettings::default()).unwrap(),
            expected
        );
        let value = json!({"nest_by_project":false,"refresh_local_base":true,
            "default_model":{"claude":"sonnet","codex":"gpt"},
            "default_effort":{"claude":"high","codex":"low"},
            "auto_resume_on_restart":true,"idle_sleep_minutes":5});
        let block: WorktreeSettings = serde_json::from_value(value.clone()).unwrap();
        block.validate().unwrap();
        assert_eq!(serde_json::to_value(block).unwrap(), value);
        for minutes in [0, 1441, u32::MAX] {
            let block: WorktreeSettings =
                serde_json::from_value(json!({"idle_sleep_minutes":minutes})).unwrap();
            assert!(block.validate().is_err(), "{minutes}");
        }
        for minutes in [1, 4, 5, 1440] {
            let block: WorktreeSettings =
                serde_json::from_value(json!({"idle_sleep_minutes":minutes})).unwrap();
            block.validate().unwrap();
        }
    }
}
