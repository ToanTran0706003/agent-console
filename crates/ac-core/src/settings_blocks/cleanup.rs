use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::cleanup::CleanupRun;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum KeepWhen {
    Uncommitted,
    #[default]
    AnyLocalFiles,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct CleanupSettings {
    /// The master switch of the automatic runs. A block saved before the switch existed has none (null), and then
    /// automatic cleanup is on while any rule is on, as it always was. A stored value wins: false pauses every
    /// automatic run and keeps the saved rules. The switch is not a rule: it is not part of the review fingerprint
    /// and it never changes what a review covers.
    pub enabled: Option<bool>,
    pub merged: bool,
    pub unchanged: bool,
    pub inactive: bool,
    pub inactive_days: u16,
    pub keep_when: KeepWhen,
    pub pinned: Vec<String>,
    pub runs: Vec<CleanupRun>,
    pub confirmed_rules_hash: Option<String>,
    pub confirmed_session_ids: Vec<String>,
}

impl Default for CleanupSettings {
    fn default() -> Self {
        Self {
            enabled: None,
            merged: false,
            unchanged: false,
            inactive: false,
            inactive_days: 30,
            keep_when: KeepWhen::AnyLocalFiles,
            pinned: Vec::new(),
            runs: Vec::new(),
            confirmed_rules_hash: None,
            confirmed_session_ids: Vec::new(),
        }
    }
}

impl CleanupSettings {
    /// Whether automatic cleanup runs: the stored switch when there is one, else (an old block) whether any rule is on.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
            .unwrap_or(self.merged || self.unchanged || self.inactive)
    }

    /// Canonical, collision-free fingerprint; receipts and confirmation are not rules.
    pub(crate) fn rules_hash(&self) -> String {
        serde_json::to_string(&(
            self.merged,
            self.unchanged,
            self.inactive,
            self.inactive_days,
            self.keep_when,
            &self.pinned,
        ))
        .expect("cleanup rules serialize")
    }

    /// True when every worktree these rules can remove, `old` could remove too: a rule turned off, more inactive
    /// days, `keep_when` back to any_local_files, more pins. A review of `old` still covers such a change.
    pub(crate) fn only_narrows(&self, old: &Self) -> bool {
        (old.merged || !self.merged)
            && (old.unchanged || !self.unchanged)
            && (old.inactive || !self.inactive)
            && self.inactive_days >= old.inactive_days
            && (self.keep_when == KeepWhen::AnyLocalFiles || old.keep_when == KeepWhen::Uncommitted)
            && old.pinned.iter().all(|id| self.pinned.contains(id))
    }
}

impl CleanupSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if !(1..=3650).contains(&self.inactive_days) {
            return Err(crate::CoreError::Invalid(
                "inactive_days must be between 1 and 3650".into(),
            ));
        }
        if self.pinned.len() > 500 {
            return Err(crate::CoreError::Invalid(
                "cleanup pinned must contain at most 500 sessions".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-SE-13
    #[test]
    fn cleanup_defaults_and_validation() {
        let defaults = serde_json::to_value(CleanupSettings::default()).unwrap();
        assert_eq!(defaults["inactive_days"], 30);
        assert_eq!(defaults["keep_when"], "any_local_files");
        for days in [0, 3651] {
            let block: CleanupSettings = serde_json::from_value(serde_json::json!({
                "inactive_days": days
            }))
            .unwrap();
            assert!(block.validate().is_err(), "accepted {days}");
        }
        let block: CleanupSettings = serde_json::from_value(serde_json::json!({
            "pinned": vec!["session"; 501]
        }))
        .unwrap();
        assert!(block.validate().is_err());
    }

    // S-SE-13 (M20-T18): an old block has no master switch and keeps its meaning; a stored switch wins.
    #[test]
    fn cleanup_enabled_absent_means_any_rule() {
        let block =
            |json: serde_json::Value| -> CleanupSettings { serde_json::from_value(json).unwrap() };
        // No key, or null: automatic cleanup is on exactly when a rule is on (nothing is migrated).
        for (json, any_rule) in [
            (serde_json::json!({}), false),
            (serde_json::json!({ "merged": true }), true),
            (serde_json::json!({ "unchanged": true }), true),
            (serde_json::json!({ "inactive": true }), true),
            (
                serde_json::json!({ "merged": true, "unchanged": true, "inactive": true }),
                true,
            ),
            (serde_json::json!({ "enabled": null }), false),
            (
                serde_json::json!({ "enabled": null, "inactive": true }),
                true,
            ),
        ] {
            let parsed = block(json.clone());
            assert_eq!(parsed.enabled, None, "{json}");
            assert_eq!(parsed.enabled(), any_rule, "{json}");
        }
        assert_eq!(CleanupSettings::default().enabled, None);
        // A stored value wins in both directions.
        assert!(
            block(serde_json::json!({ "enabled": true })).enabled(),
            "on with no rule: nothing to remove, but on"
        );
        let paused = block(serde_json::json!({
            "enabled": false, "merged": true, "unchanged": true, "inactive": true,
            "inactive_days": 45, "pinned": ["a"]
        }));
        assert!(!paused.enabled(), "false pauses every automatic run");
        // ... and keeps the saved rules through a save and a reload.
        let reloaded: CleanupSettings =
            serde_json::from_str(&serde_json::to_string(&paused).unwrap()).unwrap();
        assert_eq!(reloaded, paused);
        assert_eq!(reloaded.enabled, Some(false));
        assert!(reloaded.merged && reloaded.unchanged && reloaded.inactive);
        assert_eq!(reloaded.inactive_days, 45);
        assert_eq!(reloaded.pinned, vec!["a".to_string()]);
        // The switch is not a rule: the review fingerprint and the "can only remove less" check ignore it.
        let mut on = paused.clone();
        on.enabled = Some(true);
        assert_eq!(on.rules_hash(), paused.rules_hash());
        assert!(on.only_narrows(&paused) && paused.only_narrows(&on));
    }
}
