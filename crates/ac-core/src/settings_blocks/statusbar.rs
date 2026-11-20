use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UsageDisplay {
    Used,
    Remaining,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct StatusbarSettings {
    pub usage_display: UsageDisplay,
    pub show_claude: bool,
    pub show_codex: bool,
    pub show_monitor: bool,
}

impl Default for StatusbarSettings {
    fn default() -> Self {
        Self {
            usage_display: UsageDisplay::Used,
            show_claude: true,
            show_codex: true,
            show_monitor: true,
        }
    }
}

impl StatusbarSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn statusbar_defaults_include_show_monitor() {
        assert!(StatusbarSettings::default().show_monitor);
        let old: StatusbarSettings = serde_json::from_value(json!({
            "usage_display": "used", "show_claude": true, "show_codex": false
        }))
        .unwrap();
        assert!(old.show_monitor);
        assert!(!old.show_codex);
        let disabled: StatusbarSettings =
            serde_json::from_value(json!({"show_monitor": false})).unwrap();
        assert!(!disabled.show_monitor);
    }

    // S-SE-8
    #[test]
    fn se_statusbar_defaults_round_trip_and_missing_keys() {
        let expected = json!({"usage_display":"used","show_claude":true,"show_codex":true,"show_monitor":true});
        let defaults = StatusbarSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: StatusbarSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: StatusbarSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([{"usage_display":"remaining","show_codex":false}])
            .as_array()
            .unwrap()
        {
            let settings: StatusbarSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(
                serde_json::from_value::<StatusbarSettings>(encoded).unwrap(),
                settings
            );
        }
    }
}
