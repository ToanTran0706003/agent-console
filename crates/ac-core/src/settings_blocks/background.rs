use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackgroundFit {
    Cover,
    Contain,
    Tile,
    Center,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct BackgroundSettings {
    pub file: String,
    pub source_name: String,
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    pub bytes: u32,
    pub fit: BackgroundFit,
    pub dim: u8,
    pub blur: bool,
    pub paused: bool,
    pub pause_inactive: bool,
    pub panel_transparency: u8,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            file: String::new(),
            source_name: String::new(),
            animated: false,
            width: 0,
            height: 0,
            bytes: 0,
            fit: BackgroundFit::Cover,
            dim: 40,
            blur: false,
            paused: false,
            pause_inactive: true,
            panel_transparency: 0,
        }
    }
}

impl BackgroundSettings {
    pub fn validate(&self) -> crate::Result<()> {
        use crate::background::{
            is_background_name, MAX_ANIMATED_BYTES, MAX_ANIMATED_PIXELS, MAX_SIDE,
            MAX_STATIC_PIXELS,
        };
        use crate::CoreError;

        if !self.file.is_empty() && !is_background_name(&self.file) {
            return Err(CoreError::Invalid(
                "background.file is not a stored background name".into(),
            ));
        }
        if self.dim > 80 {
            return Err(CoreError::Invalid("background.dim must be 0-80".into()));
        }
        if self.panel_transparency > 30 {
            return Err(CoreError::Invalid(
                "background.panel_transparency must be 0-30".into(),
            ));
        }
        if self.file.is_empty() {
            if !self.source_name.is_empty()
                || self.animated
                || self.width != 0
                || self.height != 0
                || self.bytes != 0
            {
                return Err(CoreError::Invalid(
                    "background: fields set without a file".into(),
                ));
            }
        } else {
            let max_pixels = if self.animated {
                MAX_ANIMATED_PIXELS
            } else {
                MAX_STATIC_PIXELS
            };
            if !(1..=MAX_SIDE).contains(&self.width)
                || !(1..=MAX_SIDE).contains(&self.height)
                || self.bytes > MAX_ANIMATED_BYTES
                || u64::from(self.width) * u64::from(self.height) > u64::from(max_pixels)
            {
                return Err(CoreError::Invalid("background: size out of range".into()));
            }
        }
        if self.source_name.chars().count() > 120
            || self
                .source_name
                .chars()
                .any(crate::background::invalid_source_name_char)
        {
            return Err(CoreError::Invalid(
                "background.source_name is invalid".into(),
            ));
        }
        Ok(())
    }
}
