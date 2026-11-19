//! The resource monitor (ARCHITECTURE §13): what a computer is doing right now.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub mod local;
pub mod pdh;

/// One reading of a computer. `at_ms` is Unix epoch milliseconds; every `_mb` field is MiB (1024 * 1024 bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Sample {
    #[ts(type = "number")]
    pub at_ms: u64,
    pub cpu_pct: f32,
    #[ts(type = "number")]
    pub ram_used_mb: u64,
    #[ts(type = "number")]
    pub ram_total_mb: u64,
    #[ts(type = "number")]
    pub swap_used_mb: u64,
    #[ts(type = "number")]
    pub swap_total_mb: u64,
}

/// One disk. `mount` names it the way its host does (`"C:"` on this Windows computer); sizes are GiB (1024^3 bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiskUsage {
    pub mount: String,
    pub free_gb: f32,
    pub total_gb: f32,
}
