use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HostsOpsSettings {
    pub auto_reconnect: bool,
    pub watchdog: WatchdogSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WatchdogSettings {
    pub rules: Vec<crate::hosts::watchdog::Rule>,
    pub off_hosts: Vec<String>,
}

impl Default for WatchdogSettings {
    fn default() -> Self {
        Self {
            rules: crate::hosts::watchdog::default_rules(),
            off_hosts: Vec::new(),
        }
    }
}

impl Default for HostsOpsSettings {
    fn default() -> Self {
        Self {
            auto_reconnect: true,
            watchdog: Default::default(),
        }
    }
}

impl HostsOpsSettings {
    pub fn validate(&self) -> crate::Result<()> {
        Ok(())
    }
}
