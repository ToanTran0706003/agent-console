use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GroupOrder {
    #[default]
    ChangesFirst,
    StagedFirst,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CompareBase {
    #[default]
    RepositoryDefault,
    Upstream,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RecipeAgent {
    Claude,
    Codex,
    Custom,
    #[default]
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Recipe {
    pub agent: RecipeAgent,
    pub args: String,
    pub template: String,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            agent: RecipeAgent::None,
            args: String::new(),
            template: "{basePrompt}".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Recipes {
    pub commit_message: Recipe,
    pub branch_name: Recipe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SourceControlSettings {
    pub group_order: GroupOrder,
    pub compare_base: CompareBase,
    pub auto_rename_branch: bool,
    pub auto_name_session: bool,
    pub ai_enabled: bool,
    pub recipes: Recipes,
    pub ledger_model: String,
    // Stored only. Arbitrary custom command execution is deliberately unsupported.
    pub custom_command: String,
}

impl Default for SourceControlSettings {
    fn default() -> Self {
        Self {
            group_order: GroupOrder::default(),
            compare_base: CompareBase::default(),
            auto_rename_branch: true,
            auto_name_session: true,
            ai_enabled: true,
            recipes: Recipes::default(),
            ledger_model: "haiku".into(),
            custom_command: String::new(),
        }
    }
}

impl SourceControlSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if self.custom_command.chars().count() > 2000 {
            return Err(crate::CoreError::Invalid(
                "source_control.custom_command must be at most 2000 characters".into(),
            ));
        }
        for (name, recipe) in [
            ("commit_message", &self.recipes.commit_message),
            ("branch_name", &self.recipes.branch_name),
        ] {
            for (field, value, limit) in [
                ("template", &recipe.template, 8000),
                ("args", &recipe.args, 2000),
            ] {
                if value.chars().count() > limit {
                    return Err(crate::CoreError::Invalid(format!(
                        "source_control.recipes.{name}.{field} must be at most {limit} characters"
                    )));
                }
            }
        }
        Ok(())
    }
}
