use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AgentsLaunchSettings {}

impl AgentsLaunchSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
