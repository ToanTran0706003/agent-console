use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SetupPolicy {
    Ask,
    #[default]
    RunByDefault,
    SkipByDefault,
}

impl SetupPolicy {
    pub fn should_run(&self, choice: Option<bool>) -> bool {
        choice.unwrap_or(matches!(self, Self::RunByDefault))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ProjectWorkflow {
    pub icon: Option<String>,
    pub base_ref: Option<String>,
    pub worktree_root: Option<String>,
    pub setup_script: String,
    pub setup_policy: SetupPolicy,
    pub wait_for_setup: bool,
    pub archive_script: String,
    pub linked_paths: Vec<String>,
    pub trust_workspace: Option<bool>,
    pub team_skip_spawn_confirm: bool,
}

impl ProjectWorkflow {
    pub fn validate(&self) -> crate::Result<()> {
        self.normalized().map(|_| ())
    }

    /// Picker input may start with one separator; persisted paths stay relative and unique.
    pub fn normalized(&self) -> crate::Result<Self> {
        let mut normalized = self.clone();
        let mut seen = std::collections::HashSet::new();
        normalized.linked_paths = self
            .linked_paths
            .iter()
            .map(|path| {
                let path = path.trim();
                path.strip_prefix(['/', '\\']).unwrap_or(path).to_owned()
            })
            .filter(|path| seen.insert(path.clone()))
            .collect();
        normalized.validate_normalized()?;
        Ok(normalized)
    }

    fn validate_normalized(&self) -> crate::Result<()> {
        use crate::CoreError;
        for (name, value, max) in [
            ("icon", self.icon.as_deref(), 128),
            ("base_ref", self.base_ref.as_deref(), 1024),
            ("worktree_root", self.worktree_root.as_deref(), 32767),
            ("setup_script", Some(self.setup_script.as_str()), 8000),
            ("archive_script", Some(self.archive_script.as_str()), 8000),
        ] {
            if value.is_some_and(|v| v.chars().count() > max || v.contains('\0')) {
                return Err(CoreError::Invalid(format!(
                    "{name} must be at most {max} characters without NUL"
                )));
            }
        }
        if self
            .worktree_root
            .as_ref()
            .is_some_and(|root| root.trim().is_empty())
        {
            return Err(CoreError::Invalid("worktree_root must not be blank".into()));
        }
        if let Some(root) = &self.worktree_root {
            let path = std::path::Path::new(root.trim());
            if !path.is_absolute()
                && (path.has_root()
                    || matches!(
                        path.components().next(),
                        Some(std::path::Component::Prefix(_))
                    ))
            {
                return Err(CoreError::Invalid(
                    "worktree_root must be absolute or relative without a drive prefix or root"
                        .into(),
                ));
            }
        }
        if let Some(base) = &self.base_ref {
            crate::git::validate_ref_argument(base)
                .map_err(|error| CoreError::Invalid(error.to_string()))?;
            if matches!(base.as_str(), "HEAD" | "@")
                || base.contains(['~', '^'])
                || base.contains("@{")
            {
                return Err(CoreError::Invalid(
                    "base_ref must not be a relative ref".into(),
                ));
            }
        }
        if self.linked_paths.len() > 32 {
            return Err(CoreError::Invalid(
                "linked_paths allows at most 32 paths".into(),
            ));
        }
        for path in &self.linked_paths {
            if path.is_empty()
                || path
                    .split(['/', '\\'])
                    .any(|part| part.eq_ignore_ascii_case(".git"))
                || path.chars().count() > 4096
                || path.starts_with(['/', '\\'])
                || path.contains(':')
                || path
                    .chars()
                    .any(|c| c.is_control() || "\"<>|?*".contains(c))
                || path.split(['/', '\\']).any(|part| {
                    part == ".." || part == "." || part.is_empty() || part.ends_with([' ', '.'])
                })
            {
                return Err(CoreError::Invalid(format!(
                    "linked_paths must be relative paths without '..' or '.git': {path}"
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-TEAM-7
    #[test]
    fn project_workflow_team_confirm_defaults_to_ask() {
        let old: ProjectWorkflow =
            serde_json::from_value(json!({"setup_script":"echo ok"})).unwrap();
        assert_eq!(
            serde_json::to_value(&old).unwrap()["team_skip_spawn_confirm"],
            false
        );
        let skip: ProjectWorkflow =
            serde_json::from_value(json!({"team_skip_spawn_confirm":true})).unwrap();
        assert_eq!(
            serde_json::to_value(skip).unwrap()["team_skip_spawn_confirm"],
            true
        );
    }

    // S-SE-5
    #[cfg(windows)]
    #[test]
    fn g2_project_root_rejects_drive_dependent_paths() {
        for root in ["C:wt", "\\wt", "/wt", " C:wt "] {
            let error = ProjectWorkflow {
                worktree_root: Some(root.into()),
                ..Default::default()
            }
            .validate()
            .expect_err("drive-dependent worktree root must be refused");
            assert!(error.to_string().contains("worktree_root"));
        }
        for root in ["wt", "../wt", "C:/wt", "\\\\host\\share\\wt"] {
            ProjectWorkflow {
                worktree_root: Some(root.into()),
                ..Default::default()
            }
            .validate()
            .unwrap();
        }
    }

    // S-SE-5
    #[test]
    fn g2_project_root_rejects_blank_and_nul() {
        for root in ["", " \t ", "wt\0bad"] {
            assert!(
                ProjectWorkflow {
                    worktree_root: Some(root.into()),
                    ..Default::default()
                }
                .validate()
                .is_err(),
                "accepted {root:?}"
            );
        }
    }

    // S-SE-5: a project base is stable and cannot be interpreted as a Git option.
    #[test]
    fn r8_project_rejects_relative_and_option_bases() {
        for base in ["HEAD", "@", "HEAD~1", "main^", "main@{1}", "-R", "--detach"] {
            let block = ProjectWorkflow {
                base_ref: Some(base.into()),
                ..Default::default()
            };
            assert!(block.validate().is_err(), "accepted {base}");
        }
        for base in ["main", "origin/main", "refs/heads/main", "0123456789abcdef"] {
            ProjectWorkflow {
                base_ref: Some(base.into()),
                ..Default::default()
            }
            .validate()
            .unwrap();
        }
    }

    // S-SE-5
    #[test]
    fn g2_project_defaults_roundtrip_and_validation() {
        assert_eq!(
            serde_json::to_value(ProjectWorkflow::default()).unwrap(),
            json!({
            "icon":null,"base_ref":null,"worktree_root":null,"setup_script":"",
            "setup_policy":"run_by_default","wait_for_setup":false,"archive_script":"",
            "linked_paths":[],"trust_workspace":null,"team_skip_spawn_confirm":false})
        );
        let value = json!({"icon":"Folder","base_ref":"develop","worktree_root":"C:/wt",
            "setup_script":"echo ok","setup_policy":"ask","wait_for_setup":true,
            "archive_script":"echo bye","linked_paths":[".env","node_modules"],"trust_workspace":false,"team_skip_spawn_confirm":false});
        let block: ProjectWorkflow = serde_json::from_value(value.clone()).unwrap();
        block.validate().unwrap();
        assert_eq!(serde_json::to_value(block).unwrap(), value);
        for path in [
            "../secret",
            "a/../b",
            "a\\..\\b",
            "//absolute",
            "C:\\absolute",
            "\\\\host\\share",
            "",
            ".",
            "a:stream",
            ".git",
            "a/.GIT/config",
        ] {
            let block: ProjectWorkflow =
                serde_json::from_value(json!({"linked_paths":[path]})).unwrap();
            assert!(block.validate().is_err(), "{path}");
        }
        for value in [
            json!({"setup_script":"x".repeat(8001)}),
            json!({"archive_script":"x".repeat(8001)}),
            json!({"linked_paths":(0..33).map(|n| format!("x{n}")).collect::<Vec<_>>()}),
        ] {
            let block: ProjectWorkflow = serde_json::from_value(value).unwrap();
            assert!(block.validate().is_err());
        }
        let block: ProjectWorkflow = serde_json::from_value(
            json!({"setup_script":"đ".repeat(8000),"linked_paths":vec!["x";32]}),
        )
        .unwrap();
        block.validate().unwrap();
    }
}
