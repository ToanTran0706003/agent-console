use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AppearanceSettings {
    pub app_font_family: String,
    pub show_git_ignored: bool,
    pub show_pinned_in_groups: bool,
    pub cache_timer: bool,
    pub cache_timer_ttl_secs: u32,
    /// appearance.12: closing the window hides it to the tray instead of quitting, so running sessions go on.
    pub minimize_to_tray_on_close: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            app_font_family: String::new(),
            show_git_ignored: true,
            show_pinned_in_groups: false,
            cache_timer: false,
            cache_timer_ttl_secs: 300,
            minimize_to_tray_on_close: false,
        }
    }
}

impl AppearanceSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if !matches!(self.cache_timer_ttl_secs, 300 | 3600) {
            return Err(crate::CoreError::Invalid(
                "appearance.cache_timer_ttl_secs must be 300 or 3600".into(),
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-8
    #[test]
    fn se_appearance_defaults_round_trip_and_missing_keys() {
        let expected = json!({"app_font_family":"","show_git_ignored":true,"show_pinned_in_groups":false,"cache_timer":false,"cache_timer_ttl_secs":300,"minimize_to_tray_on_close":false});
        let defaults = AppearanceSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: AppearanceSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: AppearanceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        for value in json!([{"cache_timer_ttl_secs":3600}]).as_array().unwrap() {
            let settings: AppearanceSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(
                serde_json::from_value::<AppearanceSettings>(encoded).unwrap(),
                settings
            );
        }
    }

    // S-SE-8
    #[test]
    fn se_appearance_validation_bounds() {
        for value in json!([{"cache_timer_ttl_secs":0},{"cache_timer_ttl_secs":299},{"cache_timer_ttl_secs":301},{"cache_timer_ttl_secs":3601}]).as_array().unwrap() {
            let settings: AppearanceSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_err(), "accepted {value}");
        }
    }
}
