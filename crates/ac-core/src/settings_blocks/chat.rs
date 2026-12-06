use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ChatWidth {
    Comfortable,
    Wide,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ChatSettings {
    pub contrast: u8,
    pub font_family: String,
    pub font_size: u8,
    pub code_font_size: u8,
    pub width: ChatWidth,
    pub turn_diffs: bool,
    pub enter_queues: bool,
    pub scroll_on_send: bool,
    pub mark_new: bool,
}

impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            contrast: 100,
            font_family: String::new(),
            font_size: 13,
            code_font_size: 12,
            width: ChatWidth::Comfortable,
            turn_diffs: true,
            enter_queues: true,
            scroll_on_send: true,
            mark_new: true,
        }
    }
}

impl ChatSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if !(50..=150).contains(&self.contrast) {
            return Err(crate::CoreError::Invalid(
                "chat.contrast must be 50-150".into(),
            ));
        }
        if !(12..=20).contains(&self.font_size) {
            return Err(crate::CoreError::Invalid(
                "chat.font_size must be 12-20".into(),
            ));
        }
        if !(10..=18).contains(&self.code_font_size) {
            return Err(crate::CoreError::Invalid(
                "chat.code_font_size must be 10-18".into(),
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-7
    #[test]
    fn se_chat_defaults_round_trip_and_missing_keys() {
        let expected = json!({"contrast":100,"font_family":"","font_size":13,"code_font_size":12,"width":"comfortable","turn_diffs":true,"enter_queues":true,"scroll_on_send":true,"mark_new":true});
        let defaults = ChatSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert!(defaults.validate().is_ok());
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            let decoded: ChatSettings = serde_json::from_value(missing).unwrap();
            assert_eq!(decoded, defaults, "missing {key}");
        }
        let empty: ChatSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, defaults);
        let saved: ChatSettings = serde_json::from_str(r#"{"font_size":14}"#).unwrap();
        assert_eq!(saved.font_size, 14);
        for value in json!([{"contrast":50,"font_size":12,"code_font_size":10},{"contrast":150,"font_size":20,"code_font_size":18,"width":"wide"},{"width":"full"}]).as_array().unwrap() {
            let settings: ChatSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok(), "{value}");
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(serde_json::from_value::<ChatSettings>(encoded).unwrap(), settings);
        }
    }

    // S-SE-7
    #[test]
    fn se_chat_validation_bounds() {
        for value in json!([{"contrast":49},{"contrast":151},{"font_size":11},{"font_size":21},{"code_font_size":9},{"code_font_size":19}]).as_array().unwrap() {
            let settings: ChatSettings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_err(), "accepted {value}");
        }
    }
}
