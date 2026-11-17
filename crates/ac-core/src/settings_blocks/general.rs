use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpenIn {
    pub id: String,
    pub label: String,
    /// A program name or explicit path, never a shell command line.
    pub program: String,
    /// An argument equal to "{path}" is replaced by the folder as one argument.
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GeneralSettings {
    pub confirm_close_running: bool,
    pub confirm_delete_worktree: bool,
    pub open_in: Vec<OpenIn>,
    pub open_in_default: Option<String>,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            confirm_close_running: true,
            confirm_delete_worktree: true,
            open_in: Vec::new(),
            open_in_default: None,
        }
    }
}

impl GeneralSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if self.open_in.len() > 8 {
            return Err(crate::CoreError::Invalid(
                "general.open_in allows at most 8 entries".into(),
            ));
        }
        let mut ids = BTreeSet::new();
        for entry in &self.open_in {
            if entry.id.trim().is_empty() || !ids.insert(&entry.id) {
                return Err(crate::CoreError::Invalid(
                    "open_in ids must be non-empty and unique".into(),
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

    // S-SE-10
    #[test]
    fn se_general_defaults_round_trip_and_missing_keys() {
        let expected = json!({"confirm_close_running":true,"confirm_delete_worktree":true,"open_in":[],"open_in_default":null});
        let defaults = GeneralSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: GeneralSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: GeneralSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([{"open_in":[{"id":"code","label":"Code","program":"code","args":["{path}"]}],"open_in_default":"code"}]).as_array().unwrap() {
            let settings: GeneralSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(serde_json::from_value::<GeneralSettings>(encoded).unwrap(), settings);
        }
    }

    // S-SE-10
    #[test]
    fn se_general_validation_bounds() {
        let mut at_limit = GeneralSettings {
            open_in: (0..8)
                .map(|id| OpenIn {
                    id: id.to_string(),
                    label: "Editor".into(),
                    program: "code".into(),
                    args: vec![],
                })
                .collect(),
            ..Default::default()
        };
        assert!(at_limit.validate().is_ok());
        at_limit.open_in[0].id = "  ".into();
        assert!(at_limit.validate().is_err());
        for value in json!([{"open_in":[{"id":"","label":"Code","program":"code","args":[]}]},{"open_in":[{"id":"x","label":"X","program":"code","args":[]},{"id":"x","label":"X","program":"code","args":[]}]},{"open_in":[{"id":"x0","label":"Code","program":"code","args":[]},{"id":"x1","label":"Code","program":"code","args":[]},{"id":"x2","label":"Code","program":"code","args":[]},{"id":"x3","label":"Code","program":"code","args":[]},{"id":"x4","label":"Code","program":"code","args":[]},{"id":"x5","label":"Code","program":"code","args":[]},{"id":"x6","label":"Code","program":"code","args":[]},{"id":"x7","label":"Code","program":"code","args":[]},{"id":"x8","label":"Code","program":"code","args":[]}]}]).as_array().unwrap() {
            let settings: GeneralSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_err(), "accepted {value}");
        }
    }
}
