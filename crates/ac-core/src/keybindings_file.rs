use std::io::{Read, Write};
use std::path::Path;
use std::sync::PoisonError;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings_blocks::shortcuts::{ShortcutsSettings, SHORTCUT_ACTIONS};
use crate::{model::SettingsPatch, Core, CoreError, Result};

const KEYBINDINGS_MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KeybindingIssue {
    pub action: Option<String>,
    pub binding: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KeybindingsReload {
    /// Number of valid action entries plus a valid terminal_policy, when supplied.
    pub applied: u32,
    pub invalid: Vec<KeybindingIssue>,
}

impl Core {
    pub fn keybindings_path(&self) -> String {
        self.data_dir
            .join("keybindings.json")
            .to_string_lossy()
            .into_owned()
    }

    /// Explicit import; SQLite remains authoritative. Invalid entries keep their current value.
    pub fn keybindings_reload(&self) -> Result<KeybindingsReload> {
        let _guard = self
            .settings
            .shortcuts_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut bytes = Vec::new();
        std::fs::File::open(self.data_dir.join("keybindings.json"))
            .and_then(|file| {
                file.take((KEYBINDINGS_MAX_BYTES + 1) as u64)
                    .read_to_end(&mut bytes)
            })
            .map_err(|error| {
                CoreError::Invalid(format!("could not read keybindings file: {error}"))
            })?;
        if bytes.len() > KEYBINDINGS_MAX_BYTES {
            return Err(CoreError::Invalid(
                "keybindings file is larger than 256 KiB".into(),
            ));
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
            CoreError::Invalid(format!("could not parse keybindings file: {error}"))
        })?;
        let object = value.as_object().ok_or_else(|| {
            CoreError::Invalid("keybindings file must contain a JSON object".into())
        })?;
        let mut block = self.settings.get()?.shortcuts;
        let mut report = KeybindingsReload {
            applied: 0,
            invalid: Vec::new(),
        };
        if let Some(bindings) = object.get("bindings") {
            if let Some(bindings) = bindings.as_object() {
                // Unique object keys and this allowlist bound applied actions to SHORTCUT_ACTIONS.len().
                for (action, value) in bindings {
                    if !SHORTCUT_ACTIONS.contains(&action.as_str()) {
                        report.invalid.push(KeybindingIssue {
                            action: Some(action.clone()),
                            binding: None,
                            reason: format!("unknown shortcut action: {action}"),
                        });
                        continue;
                    }
                    match serde_json::from_value::<Vec<String>>(value.clone()) {
                        Ok(combos) => {
                            // Validate an entire action together: list positions can encode session slots.
                            let candidate = ShortcutsSettings {
                                bindings: [(action.clone(), combos.clone())].into(),
                                ..Default::default()
                            };
                            if let Err(error) = candidate.validate() {
                                let binding = combos
                                    .iter()
                                    .find(|combo| {
                                        let one = ShortcutsSettings {
                                            bindings: [(action.clone(), vec![(*combo).clone()])]
                                                .into(),
                                            ..Default::default()
                                        };
                                        one.validate().is_err()
                                    })
                                    .cloned();
                                report.invalid.push(KeybindingIssue {
                                    action: Some(action.clone()),
                                    binding,
                                    reason: error.to_string(),
                                });
                            } else {
                                block.bindings.insert(action.clone(), combos);
                                report.applied += 1;
                            }
                        }
                        Err(_) => report.invalid.push(KeybindingIssue {
                            action: Some(action.clone()),
                            binding: None,
                            reason: "bindings must be an array of shortcut strings".into(),
                        }),
                    }
                }
            } else {
                report.invalid.push(KeybindingIssue {
                    action: None,
                    binding: None,
                    reason: "bindings must be an object".into(),
                });
            }
        }
        if let Some(value) = object.get("terminal_policy") {
            match serde_json::from_value(value.clone()) {
                Ok(policy) => {
                    block.terminal_policy = policy;
                    report.applied += 1;
                }
                Err(_) => report.invalid.push(KeybindingIssue {
                    action: None,
                    binding: None,
                    reason: "terminal_policy must be app_first or terminal_first".into(),
                }),
            }
        }
        // Same validation, persistence and event path as a UI edit, while holding shortcuts_lock.
        // Even an all-invalid import rewrites the authoritative block and removes invalid entries.
        self.settings.set_inner(
            SettingsPatch {
                shortcuts: Some(block),
                ..Default::default()
            },
            false,
            false,
        )?;
        Ok(report)
    }
}

/// A pretty-printed ShortcutsSettings object, with no wrapper or version fields.
pub(crate) fn write(path: &Path, block: &ShortcutsSettings) -> crate::Result<()> {
    let bytes = serde_json::to_vec_pretty(block)
        .map_err(|error| crate::CoreError::Invalid(format!("keybindings: {error}")))?;
    let temp = path.with_file_name(format!(".keybindings-{}.tmp", crate::ids::new_id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        // std::fs::rename replaces the destination on Windows as well as Unix.
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(Into::into)
}

pub(crate) fn write_or_warn(path: &Path, block: &ShortcutsSettings) {
    if let Err(error) = write(path, block) {
        tracing::warn!("could not write keybindings file: {error}");
    }
}
