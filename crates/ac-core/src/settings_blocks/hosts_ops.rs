use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HostsOpsSettings {
    pub auto_reconnect: bool,
}

impl Default for HostsOpsSettings {
    fn default() -> Self {
        Self {
            auto_reconnect: true,
        }
    }
}

impl HostsOpsSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
