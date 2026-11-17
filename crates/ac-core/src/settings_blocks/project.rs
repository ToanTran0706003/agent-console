use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ProjectWorkflow {}

impl ProjectWorkflow {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
