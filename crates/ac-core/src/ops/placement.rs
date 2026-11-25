//! S-OPS-9: which host has room for a new worktree. `rank_hosts` is pure; `Core::placement_suggest` gathers its inputs.
//! The app only suggests (Q8): the user's last choice stays selected.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::monitor::{HostState, Sample};

/// A reading older than this does not count (S-OPS-9).
pub const FRESH_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlacementBlock {
    Disabled,
    Stopped,
    Offline,
    NoReading,
    PreflightFailed,
    NoRepoMapping,
    Held,
    Alert,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HostChoice {
    pub host_id: String,
    pub cpu_pct: Option<f32>,
    #[ts(type = "number | null")]
    pub free_ram_mb: Option<u64>,
    pub free_disk_gb: Option<f32>,
    pub blocked: Option<PlacementBlock>,
    pub suggested: bool,
}

/// What `rank_hosts` needs to know of one host. `local` is this computer.
#[derive(Debug, Clone)]
pub struct PlacementInput {
    pub host_id: String,
    pub enabled: bool,
    pub state: HostState,
    pub sample: Option<Sample>,
    pub free_disk_gb: Option<f32>,
    /// The last preflight passed and found the agent (always true for this computer).
    pub preflight_ok: bool,
    /// The repository has a path on this host (S-VM-10; always true for this computer).
    pub repo_mapped: bool,
    pub held: bool,
    pub alert: bool,
}

fn blocked(input: &PlacementInput, now_ms: u64) -> Option<PlacementBlock> {
    let fresh = input
        .sample
        .as_ref()
        .is_some_and(|s| s.at_ms <= now_ms && now_ms - s.at_ms <= FRESH_MS);
    Some(if !input.enabled {
        PlacementBlock::Disabled
    } else if input.state == HostState::Stopped {
        PlacementBlock::Stopped
    } else if input.state == HostState::Unreachable {
        PlacementBlock::Offline
    } else if input.state != HostState::Running || !fresh {
        PlacementBlock::NoReading
    } else if !input.preflight_ok {
        PlacementBlock::PreflightFailed
    } else if !input.repo_mapped {
        PlacementBlock::NoRepoMapping
    } else if input.held {
        PlacementBlock::Held
    } else if input.alert {
        PlacementBlock::Alert
    } else {
        return None;
    })
}

/// Free RAM share, then idle CPU, both in whole percent so that near-equal hosts tie (and a tie goes to `local`).
fn headroom(sample: &Sample) -> (u64, u64) {
    let free = sample.ram_total_mb.saturating_sub(sample.ram_used_mb);
    let ram = (free * 100).checked_div(sample.ram_total_mb).unwrap_or(0);
    (ram, 100 - sample.cpu_pct.clamp(0.0, 100.0).round() as u64)
}

/// Eligible hosts first, most headroom first; then the blocked ones in input order. At most one is suggested.
pub fn rank_hosts(inputs: &[PlacementInput], now_ms: u64) -> Vec<HostChoice> {
    let mut ranked: Vec<_> = inputs
        .iter()
        .map(|input| {
            let blocked = blocked(input, now_ms);
            let sample = input.sample.as_ref();
            let room = sample.filter(|_| blocked.is_none()).map(headroom);
            let choice = HostChoice {
                host_id: input.host_id.clone(),
                cpu_pct: sample.map(|s| s.cpu_pct),
                free_ram_mb: sample.map(|s| s.ram_total_mb.saturating_sub(s.ram_used_mb)),
                free_disk_gb: input.free_disk_gb,
                blocked,
                suggested: false,
            };
            (room, input.host_id == "local", choice)
        })
        .collect();
    // Stable: equal keys keep the input order.
    ranked.sort_by(|(a, a_local, _), (b, b_local, _)| (b, b_local).cmp(&(a, a_local)));
    let mut out: Vec<HostChoice> = ranked.into_iter().map(|(_, _, choice)| choice).collect();
    if let Some(best) = out.first_mut().filter(|c| c.blocked.is_none()) {
        best.suggested = true;
    }
    out
}

impl crate::Core {
    /// S-OPS-9: every host this repository could get a worktree on, ranked, with at most one suggested. Starts the
    /// monitor if nothing did yet; its first reading comes within seconds, so a host may show `no_reading` until then.
    pub fn placement_suggest(
        &self,
        agent: crate::model::AgentKind,
        repo_id: &str,
    ) -> crate::error::Result<Vec<HostChoice>> {
        let repo = self
            .projects
            .list()?
            .into_iter()
            .flat_map(|project| project.repos)
            .find(|repo| repo.id == repo_id)
            .ok_or_else(|| crate::error::CoreError::NotFound(format!("repo {repo_id}")))?;
        let snapshots = self.monitor()?.snapshot();
        let mut inputs = Vec::new();
        for host in self.hosts.list()? {
            let local = host.id == "local";
            let snapshot = snapshots.iter().find(|s| s.host_id == host.id);
            let preflight_ok = local
                || self.hosts.latest_preflight(&host.id)?.is_some_and(|p| {
                    p.ok && match agent {
                        crate::model::AgentKind::Claude => p.claude.is_some(),
                        crate::model::AgentKind::Codex => p.codex.is_some(),
                        crate::model::AgentKind::Blank => true,
                    }
                });
            let free_disk_gb = if local {
                crate::admit::free_disk_bytes(std::path::Path::new(&repo.path))
                    .map(|bytes| bytes as f32 / (1024.0 * 1024.0 * 1024.0))
            } else {
                // ponytail: the root mount stands for the work folder's disk; read the work root's mount if they differ.
                snapshot.and_then(|s| {
                    s.disks
                        .iter()
                        .find(|d| d.mount == "/")
                        .or(s.disks.first())
                        .map(|d| d.free_gb)
                })
            };
            inputs.push(PlacementInput {
                enabled: host.enabled,
                state: snapshot.map_or(HostState::NoData, |s| s.state),
                sample: snapshot.and_then(|s| s.sample.clone()),
                free_disk_gb,
                preflight_ok,
                repo_mapped: local || self.hosts.repo_path(repo_id, &host.id)?.is_some(),
                held: crate::hosts::maintenance::held(&host.id),
                alert: snapshot.is_some_and(|s| !s.alerts.is_empty()),
                host_id: host.id,
            });
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        Ok(rank_hosts(&inputs, now_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000_000;

    fn host(id: &str, cpu: f32, used_mb: u64) -> PlacementInput {
        PlacementInput {
            host_id: id.into(),
            enabled: true,
            state: HostState::Running,
            sample: Some(Sample {
                at_ms: NOW - 1_000,
                cpu_pct: cpu,
                ram_used_mb: used_mb,
                ram_total_mb: 16_000,
                swap_used_mb: 0,
                swap_total_mb: 0,
            }),
            free_disk_gb: Some(50.0),
            preflight_ok: true,
            repo_mapped: true,
            held: false,
            alert: false,
        }
    }

    fn ids(choices: &[HostChoice]) -> Vec<&str> {
        choices.iter().map(|c| c.host_id.as_str()).collect()
    }

    fn suggested(choices: &[HostChoice]) -> Vec<&str> {
        choices
            .iter()
            .filter(|c| c.suggested)
            .map(|c| c.host_id.as_str())
            .collect()
    }

    // S-OPS-9
    #[test]
    fn rank_table() {
        type Change = fn(&mut PlacementInput);
        let blocks: [(Change, PlacementBlock); 8] = [
            (|h| h.enabled = false, PlacementBlock::Disabled),
            (|h| h.state = HostState::Stopped, PlacementBlock::Stopped),
            (
                |h| h.state = HostState::Unreachable,
                PlacementBlock::Offline,
            ),
            (|h| h.state = HostState::NoData, PlacementBlock::NoReading),
            (|h| h.preflight_ok = false, PlacementBlock::PreflightFailed),
            (|h| h.repo_mapped = false, PlacementBlock::NoRepoMapping),
            (|h| h.held = true, PlacementBlock::Held),
            (|h| h.alert = true, PlacementBlock::Alert),
        ];
        for (change, block) in blocks {
            let mut input = host("ssh:box", 1.0, 1_000);
            change(&mut input);
            let out = rank_hosts(&[input], NOW);
            assert_eq!(out[0].blocked, Some(block));
            assert!(!out[0].suggested, "{block:?}");
        }
        // Free RAM share first, then CPU.
        let out = rank_hosts(
            &[
                host("local", 10.0, 12_000),
                host("ssh:a", 80.0, 4_000),
                host("ssh:b", 20.0, 4_000),
            ],
            NOW,
        );
        assert_eq!(ids(&out), ["ssh:b", "ssh:a", "local"]);
        assert_eq!(suggested(&out), ["ssh:b"]);
        // A tie goes to this computer.
        let out = rank_hosts(
            &[host("ssh:a", 20.2, 4_000), host("local", 19.9, 4_000)],
            NOW,
        );
        assert_eq!(ids(&out), ["local", "ssh:a"]);
        assert_eq!(suggested(&out), ["local"]);
        // Blocked hosts come last, keep their order and are never suggested.
        let mut off = host("ssh:off", 0.0, 0);
        off.enabled = false;
        let out = rank_hosts(&[off, host("local", 50.0, 8_000)], NOW);
        assert_eq!(ids(&out), ["local", "ssh:off"]);
        assert_eq!(suggested(&out), ["local"]);
        assert_eq!(out[1].cpu_pct, Some(0.0));
    }

    // S-OPS-9
    #[test]
    fn no_fresh_reading_not_suggested() {
        let mut stale = host("local", 1.0, 1_000);
        stale.sample.as_mut().unwrap().at_ms = NOW - FRESH_MS - 1;
        let mut none = host("ssh:a", 1.0, 1_000);
        none.sample = None;
        let out = rank_hosts(&[stale, none], NOW);
        assert!(out
            .iter()
            .all(|c| c.blocked == Some(PlacementBlock::NoReading) && !c.suggested));
        let mut edge = host("local", 1.0, 1_000);
        edge.sample.as_mut().unwrap().at_ms = NOW - FRESH_MS;
        assert_eq!(suggested(&rank_hosts(&[edge], NOW)), ["local"]);
    }

    // S-OPS-9
    #[test]
    fn held_host_not_suggested() {
        let mut held = host("ssh:a", 0.0, 0);
        held.held = true;
        let out = rank_hosts(&[held, host("local", 90.0, 15_000)], NOW);
        assert_eq!(out[0].host_id, "local");
        assert_eq!(suggested(&out), ["local"]);
        assert_eq!(out[1].blocked, Some(PlacementBlock::Held));
        let mut only = host("ssh:a", 0.0, 0);
        only.held = true;
        assert!(suggested(&rank_hosts(&[only], NOW)).is_empty());
    }
}
