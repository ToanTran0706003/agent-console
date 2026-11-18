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
    pub(crate) fn enabled(&self) -> bool {
        self.merged || self.unchanged || self.inactive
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
}
