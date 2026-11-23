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
        use crate::hosts::watchdog::Rule;
        for rule in &self.watchdog.rules {
            let valid = match rule {
                Rule::RamMb(mb) => *mb >= 1,
                Rule::CpuPctFor { pct, secs } => *pct >= 1 && *secs >= 1,
                Rule::CompilerCount { names, max } => {
                    *max >= 1
                        && !names.is_empty()
                        && names.iter().all(|name| {
                            (1..=32).contains(&name.len())
                                && name.bytes().all(|b| {
                                    b.is_ascii_alphanumeric()
                                        || matches!(b, b'.' | b'_' | b'+' | b'-')
                                })
                        })
                }
                _ => true,
            };
            if !valid {
                return Err(crate::CoreError::Invalid("invalid watchdog rule".into()));
            }
        }
        for id in &self.watchdog.off_hosts {
            let valid = id == "local"
                || id.split_once(':').is_some_and(|(kind, name)| {
                    matches!(kind, "ssh" | "wsl" | "docker")
                        && crate::hosts::valid_target(name)
                        && !name.contains("@-")
                });
            if !valid {
                return Err(crate::CoreError::Invalid("invalid watchdog host id".into()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // S-UB-9
    #[test]
    fn hosts_ops_invalid_watchdog_not_saved() {
        use crate::hosts::watchdog::Rule;
        let db = std::sync::Arc::new(crate::db::Db::open_in_memory().unwrap());
        let svc =
            crate::settings::SettingsService::new(db.clone(), crate::events::RecordingSink::new());
        let mut valid = HostsOpsSettings::default();
        valid.watchdog.off_hosts =
            vec!["ssh:demo".into(), "wsl:Ubuntu-24.04".into(), "local".into()];
        svc.set(crate::model::SettingsPatch {
            hosts_ops: Some(valid.clone()),
            ..Default::default()
        })
        .unwrap();
        let mut invalid = vec![];
        for rule in [
            Rule::RamMb(0),
            Rule::CpuPctFor { pct: 0, secs: 1 },
            Rule::CpuPctFor { pct: 1, secs: 0 },
            Rule::CompilerCount {
                names: vec![],
                max: 1,
            },
            Rule::CompilerCount {
                names: vec!["rustc".into()],
                max: 0,
            },
        ] {
            let mut block = valid.clone();
            block.watchdog.rules = vec![rule];
            invalid.push(block);
        }
        for name in [
            "".to_owned(),
            "a".repeat(33),
            "bad name".into(),
            "é".into(),
            "a/b".into(),
        ] {
            let mut block = valid.clone();
            block.watchdog.rules = vec![Rule::CompilerCount {
                names: vec![name],
                max: 1,
            }];
            invalid.push(block);
        }
        for id in ["", "ssh:", "ssh:-bad", "other:demo", "ssh:bad\n", "wsl:"] {
            let mut block = valid.clone();
            block.watchdog.off_hosts = vec![id.into()];
            invalid.push(block);
        }
        for block in invalid {
            let result = svc.set(crate::model::SettingsPatch {
                hosts_ops: Some(block),
                ..Default::default()
            });
            assert!(
                matches!(result, Err(crate::CoreError::Invalid { .. })),
                "invalid watchdog accepted"
            );
            assert_eq!(svc.get().unwrap().hosts_ops, valid);
        }
    }
}
