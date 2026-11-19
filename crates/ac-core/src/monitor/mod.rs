//! The resource monitor (ARCHITECTURE §13): what a computer is doing right now.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub mod info;
pub mod local;
pub mod remote;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostInfo {
    pub os: String,
    pub kernel: Option<String>,
    pub cpu_model: Option<String>,
    pub cores: u32,
    #[ts(type = "number")]
    pub ram_total_mb: u64,
    pub ip: Option<String>,
    pub virt: Virt,
    pub wsl_version: Option<String>,
    pub wslconfig: Option<WslConfig>,
    pub docker: Option<DockerInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Virt {
    BareMetal,
    HyperV,
    Vmware,
    VirtualBox,
    KvmQemu,
    Wsl2,
    Container,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WslConfig {
    #[ts(type = "number | null")]
    pub memory_mb: Option<u64>,
    pub processors: Option<u32>,
    #[ts(type = "number | null")]
    pub swap_mb: Option<u64>,
    pub networking_mode: Option<String>,
    pub localhost_forwarding: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockerContainer {
    pub name: String,
    pub cpu_limit: Option<f32>,
    #[ts(type = "number | null")]
    pub mem_limit_mb: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockerInfo {
    pub engine_cpus: Option<u32>,
    #[ts(type = "number | null")]
    pub engine_mem_mb: Option<u64>,
    pub containers: Vec<DockerContainer>,
}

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
