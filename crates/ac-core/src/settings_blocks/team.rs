use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct TeamSettings {
    pub max_workers_per_session: u8,
    pub max_workers_global: u8,
    pub min_free_ram_mb: u32,
    pub min_free_disk_gb: u32,
    #[ts(type = "number")]
    pub token_budget: u64,
}

impl Default for TeamSettings {
    fn default() -> Self {
        Self {
            max_workers_per_session: 4,
            max_workers_global: 8,
            min_free_ram_mb: 1536,
            min_free_disk_gb: 5,
            token_budget: 0,
        }
    }
}

impl TeamSettings {
    pub fn validate(&self) -> crate::Result<()> {
        for (field, valid) in [
            (
                "max_workers_per_session",
                (1..=8).contains(&self.max_workers_per_session),
            ),
            (
                "max_workers_global",
                (1..=32).contains(&self.max_workers_global),
            ),
            ("min_free_ram_mb", self.min_free_ram_mb <= 65536),
            ("min_free_disk_gb", self.min_free_disk_gb <= 1024),
        ] {
            if !valid {
                return Err(crate::CoreError::Invalid(format!(
                    "team.{field} is out of range"
                )));
            }
        }
        Ok(())
    }
}
