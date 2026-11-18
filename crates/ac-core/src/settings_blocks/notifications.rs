use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct NotificationsSettings {
    pub enabled: bool,
    pub suppress_when_focused: bool,
    pub session_error: bool,
    pub session_exited: bool,
}

impl Default for NotificationsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            suppress_when_focused: true,
            session_error: true,
            session_exited: true,
        }
    }
}

impl NotificationsSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-9, S-NT-2
    #[test]
    fn se_notifications_defaults_round_trip_and_missing_keys() {
        let expected = json!({
            "enabled": true,
            "suppress_when_focused": true,
            "session_error": true,
            "session_exited": true
        });
        let defaults = NotificationsSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: NotificationsSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: NotificationsSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([
            {"enabled": false},
            {"suppress_when_focused": false},
            {"session_error": false},
            {"session_exited": false}
        ])
        .as_array()
        .unwrap()
        {
            let settings: NotificationsSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            for (key, value) in value.as_object().unwrap() {
                assert_eq!(&encoded[key], value);
            }
            assert_eq!(
                serde_json::from_value::<NotificationsSettings>(encoded).unwrap(),
                settings
            );
        }
    }
}
