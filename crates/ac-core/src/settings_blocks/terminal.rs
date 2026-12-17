use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

pub const TERMINAL_DEFAULTS_VERSION: u8 = 1;
pub const DEFAULT_TERMINAL_FONT: &str = "JetBrains Mono";
pub const DEFAULT_LINE_HEIGHT: f32 = 1.2;
const PRE_T23_FONT_FAMILY: &str = "Cascadia Mono, Consolas, monospace";
const PRE_T23_LINE_HEIGHT: f32 = 1.0;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Gpu {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "path", rename_all = "snake_case")]
#[ts(export)]
pub enum ShellChoice {
    #[default]
    Auto,
    WindowsPowerShell,
    PowerShell7,
    Cmd,
    GitBash,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AvailableShells {
    pub windows_powershell: bool,
    pub powershell7: bool,
    pub git_bash: bool,
    pub cmd: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct TerminalSettings {
    pub select_without_shift: bool,
    pub font_size: u8,
    pub font_family: String,
    pub font_weight: u16,
    pub font_weight_bold: u16,
    pub line_height: f32,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    pub scrollback: u32,
    pub scroll_sensitivity: f32,
    pub fast_scroll_sensitivity: f32,
    pub scroll_on_input: bool,
    pub copy_on_select: bool,
    pub copy_trims_gutter: bool,
    pub right_click_paste: bool,
    pub allow_osc52: bool,
    pub word_separator: Option<String>,
    pub min_contrast: Option<f32>,
    // Stored only until the WebGL addon is approved.
    pub gpu: Gpu,
    // Empty means the current application token theme, preserving existing colours.
    pub theme_dark: String,
    pub theme_light: String,
    pub use_separate_light: bool,
    pub color_overrides: BTreeMap<String, String>,
    pub padding_x: Option<u8>,
    pub padding_y: Option<u8>,
    pub middle_click_paste: bool,
    pub bell_notify: bool,
    pub attention_highlight: bool,
    pub max_terminals: u16,
    pub keep_terminals_running: bool,
    pub shell: ShellChoice,
    #[serde(default)]
    pub defaults_version: u8,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            select_without_shift: true,
            font_size: 13,
            font_family: DEFAULT_TERMINAL_FONT.into(),
            font_weight: 400,
            font_weight_bold: 700,
            line_height: DEFAULT_LINE_HEIGHT,
            cursor_style: CursorStyle::Block,
            cursor_blink: false,
            scrollback: 10_000,
            scroll_sensitivity: 1.0,
            fast_scroll_sensitivity: 5.0,
            scroll_on_input: true,
            copy_on_select: true,
            copy_trims_gutter: true,
            right_click_paste: true,
            allow_osc52: true,
            word_separator: None,
            min_contrast: None,
            gpu: Gpu::Auto,
            theme_dark: String::new(),
            theme_light: String::new(),
            use_separate_light: true,
            color_overrides: BTreeMap::new(),
            padding_x: None,
            padding_y: None,
            middle_click_paste: false,
            bell_notify: false,
            attention_highlight: false,
            max_terminals: 256,
            keep_terminals_running: false,
            shell: ShellChoice::Auto,
            defaults_version: TERMINAL_DEFAULTS_VERSION,
        }
    }
}

/// The most lines of scrollback a terminal keeps (S-RS-5); a value stored before this cap reads back as the cap.
pub const SCROLLBACK_MAX: u32 = 100_000;

impl TerminalSettings {
    /// S-VI-18: old untouched defaults are upgraded once; explicit later choices survive.
    pub fn upgrade_defaults(&mut self) {
        if self.defaults_version != 0 {
            return;
        }
        if self.font_family == PRE_T23_FONT_FAMILY {
            self.font_family = DEFAULT_TERMINAL_FONT.into();
        }
        if self.line_height == PRE_T23_LINE_HEIGHT {
            self.line_height = DEFAULT_LINE_HEIGHT;
        }
        self.defaults_version = TERMINAL_DEFAULTS_VERSION;
    }

    pub fn validate(&self) -> crate::Result<()> {
        let invalid = |message: &str| crate::CoreError::Invalid(message.into());
        if !(10..=24).contains(&self.font_size) {
            return Err(invalid("terminal.font_size must be 10..=24"));
        }
        for (name, weight) in [
            ("font_weight", self.font_weight),
            ("font_weight_bold", self.font_weight_bold),
        ] {
            if !(100..=900).contains(&weight) {
                return Err(crate::CoreError::Invalid(format!(
                    "terminal.{name} must be 100..=900"
                )));
            }
        }
        if !(1.0..=3.0).contains(&self.line_height) {
            return Err(invalid("terminal.line_height must be 1.0..=3.0"));
        }
        if self.scrollback > SCROLLBACK_MAX {
            return Err(invalid("terminal.scrollback must be 0..=100000"));
        }
        for (name, value) in [
            ("scroll_sensitivity", self.scroll_sensitivity),
            ("fast_scroll_sensitivity", self.fast_scroll_sensitivity),
        ] {
            if !value.is_finite() || value <= 0.0 || value > 100.0 {
                return Err(crate::CoreError::Invalid(format!(
                    "terminal.{name} must be > 0 and <= 100"
                )));
            }
        }
        if self
            .min_contrast
            .is_some_and(|v| !(1.0..=21.0).contains(&v))
        {
            return Err(invalid("terminal.min_contrast must be 1.0..=21.0"));
        }
        if self.color_overrides.values().any(|value| {
            !value.strip_prefix('#').is_some_and(|hex| {
                matches!(hex.len(), 3 | 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
            })
        }) {
            return Err(invalid("terminal.color_overrides must use #rgb or #rrggbb"));
        }
        if !(1..=1024).contains(&self.max_terminals) {
            return Err(invalid("terminal.max_terminals must be 1..=1024"));
        }
        if matches!(&self.shell, ShellChoice::Custom(path) if path.trim().is_empty()) {
            return Err(invalid("terminal.shell custom path must not be empty"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn m34_backend_setting_and_environment() {
        use crate::{db::Db, events::NullSink, model::SettingsPatch, settings::SettingsService};
        use std::sync::Arc;

        let db = Arc::new(Db::open_in_memory().unwrap());
        let service = || SettingsService::new(db.clone(), Arc::new(NullSink));
        let new = service().get().unwrap().terminal;
        let legacy = serde_json::from_value::<TerminalSettings>(json!({"font_size": 16})).unwrap();
        for settings in [new, legacy] {
            assert_eq!(
                serde_json::to_value(settings).unwrap()["keep_terminals_running"],
                false
            );
        }
        for enabled in [true, false] {
            let terminal =
                serde_json::from_value(json!({"keep_terminals_running": enabled})).unwrap();
            service()
                .set(SettingsPatch {
                    terminal: Some(terminal),
                    ..Default::default()
                })
                .unwrap();
            let saved = service().get().unwrap().terminal;
            assert_eq!(
                serde_json::to_value(saved).unwrap()["keep_terminals_running"],
                enabled
            );
        }
    }

    // S-SE-3
    #[test]
    fn terminal_defaults_and_serde_contract() {
        let expected = json!({
            "select_without_shift":true,
            "font_size":13,"font_family":"JetBrains Mono",
            "font_weight":400,"font_weight_bold":700,"line_height":DEFAULT_LINE_HEIGHT,
            "cursor_style":"block","cursor_blink":false,"scrollback":10000,
            "scroll_sensitivity":1.0,"fast_scroll_sensitivity":5.0,"scroll_on_input":true,
            "copy_on_select":true,"copy_trims_gutter":true,"right_click_paste":true,
            "allow_osc52":true,"word_separator":null,"min_contrast":null,"gpu":"auto",
            "theme_dark":"","theme_light":"","use_separate_light":true,"color_overrides":{},
            "padding_x":null,"padding_y":null,"middle_click_paste":false,"bell_notify":false,
            "attention_highlight":false,"max_terminals":256,"keep_terminals_running":false,
            "shell":{"kind":"auto"},"defaults_version":1
        });
        let defaults = TerminalSettings::default();
        defaults.validate().unwrap();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        assert_eq!(DEFAULT_LINE_HEIGHT, 1.2_f32);
        let mut old: TerminalSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(old.defaults_version, 0);
        old.upgrade_defaults();
        assert_eq!(old, defaults);
        assert_eq!(
            serde_json::from_value::<TerminalSettings>(expected).unwrap(),
            defaults
        );
        for shell in [
            json!({"kind":"auto"}),
            json!({"kind":"windows_power_shell"}),
            json!({"kind":"power_shell7"}),
            json!({"kind":"cmd"}),
            json!({"kind":"git_bash"}),
            json!({"kind":"custom","path":"C:\\shell.exe"}),
        ] {
            let settings: TerminalSettings =
                serde_json::from_value(json!({"shell":shell})).unwrap();
            settings.validate().unwrap();
            assert_eq!(serde_json::to_value(settings).unwrap()["shell"], shell);
        }
    }

    // S-SE-3
    #[test]
    fn terminal_validate_bounds() {
        for (key, invalid, valid) in [
            (
                "font_weight",
                vec![json!(0), json!(99), json!(901), json!(65535)],
                vec![json!(100), json!(400), json!(900)],
            ),
            (
                "font_weight_bold",
                vec![json!(0), json!(99), json!(901), json!(65535)],
                vec![json!(100), json!(700), json!(900)],
            ),
            (
                "font_size",
                vec![json!(9), json!(25)],
                vec![json!(10), json!(24)],
            ),
            (
                "line_height",
                vec![json!(0.99), json!(3.01)],
                vec![json!(1.0), json!(3.0)],
            ),
            // S-RS-5
            (
                "scrollback",
                vec![json!(100_001), json!(1_000_000)],
                vec![json!(0), json!(100_000)],
            ),
            (
                "scroll_sensitivity",
                vec![json!(0), json!(-1), json!(100.1)],
                vec![json!(0.01), json!(100)],
            ),
            (
                "fast_scroll_sensitivity",
                vec![json!(0), json!(-1), json!(100.1)],
                vec![json!(0.01), json!(100)],
            ),
            (
                "min_contrast",
                vec![json!(0.9), json!(21.1)],
                vec![Value::Null, json!(1), json!(21)],
            ),
            (
                "max_terminals",
                vec![json!(0), json!(1025)],
                vec![json!(1), json!(1024)],
            ),
            (
                "color_overrides",
                vec![
                    json!({"red":"red"}),
                    json!({"red":"#abcd"}),
                    json!({"red":"#ggg"}),
                    json!({"red":"#12345678"}),
                ],
                vec![json!({"red":"#aBc","blue":"#A012ef"})],
            ),
            (
                "shell",
                vec![
                    json!({"kind":"custom","path":""}),
                    json!({"kind":"custom","path":"  "}),
                ],
                vec![json!({"kind":"custom","path":"C:\\shell.exe"})],
            ),
        ] {
            for value in invalid {
                let settings: TerminalSettings =
                    serde_json::from_value(json!({key:value})).unwrap();
                assert!(settings.validate().is_err(), "accepted {key}={value}");
            }
            for value in valid {
                let settings: TerminalSettings =
                    serde_json::from_value(json!({key:value})).unwrap();
                assert!(settings.validate().is_ok(), "rejected {key}={value}");
            }
        }
    }
}
