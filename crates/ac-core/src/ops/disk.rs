//! S-OPS-12: disk usage of a WSL or SSH host. One constant, read-only script lists the 50 biggest folders under the home
//! and the work folder and the items S-OPS-13 may clean; `parse_disk_scan` turns its output into a report. Nothing here
//! deletes, and nothing scans by itself: a scan is a job that only the user's click starts (`disk_scan`).
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{OpJob, OpKind, OpsService};
use crate::hosts::gate::Priority;
use crate::model::{HostKind, SessionState};
use crate::{CoreError, Result};

/// What the whole scan may take, the host gate's wait included (S-OPS-12).
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(120);

/// `$1` is the work folder. The script stops each part on its own clock (70 + 30 + 10 s, inside [`SCAN_TIMEOUT`]) and
/// prints `@@partial` when one was cut short, so a scan that runs out of time still shows what it found. `-x`/`-xdev`
/// keep `du` and `find` on one file system; symbolic links are never followed or listed. Paths are data, one per line.
/// Read-only: nothing is written, moved or deleted. A host without `timeout` runs each part without a limit. GNU `du`
/// counts a folder once across its arguments, so the work folder comes first: inside the home it still gets its own
/// two levels.
pub const DISK_SCAN_SCRIPT: &str = r#"export LC_ALL=C
root="$1"
command -v timeout >/dev/null 2>&1 || timeout() { shift; "$@"; }
printf '@@home\t%s\n' "$HOME"
printf '@@root\t%s\n' "$root"
echo @@top
top=$(timeout 70 du -xk --max-depth=2 "$root" "$HOME" 2>/dev/null; echo "@@rc $?")
case "$top" in *"@@rc 124") echo @@partial ;; esac
printf '%s\n' "$top" | grep -v '^@@rc ' | sort -nr | head -n 52
cands=$(
  for d in "$HOME/.cache" "$HOME/.npm/_cacache" "$HOME/.cargo/registry/cache" "$HOME/.local/share/Trash"; do
    [ -d "$d" ] && [ ! -L "$d" ] && printf '%s\n' "$d"
  done
  find "$root" -xdev -maxdepth 6 -type d \( -name target -o -name node_modules \) -prune -print 2>/dev/null | head -n 500
  find /tmp -xdev -mindepth 1 -maxdepth 1 -user "$(id -u)" -mtime +7 ! -type l 2>/dev/null | head -n 200
)
echo @@cand
printf '%s\n' "$cands" | timeout 30 sh -c 'while IFS= read -r d; do [ -n "$d" ] && du -sxk -- "$d" 2>/dev/null; done'
[ $? -eq 124 ] && echo @@partial
echo @@ignored
printf '%s\n' "$cands" | grep -E '/(target|node_modules)$' | timeout 10 sh -c 'while IFS= read -r d; do git -C "${d%/*}" check-ignore -q -- "$d" 2>/dev/null && printf "%s\n" "$d"; done'
[ $? -eq 124 ] && echo @@partial
echo @@end
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CleanupCategory {
    BuildOutput,
    NodeModules,
    UserCache,
    NpmCache,
    CargoCache,
    Trash,
    OldTmp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BigItem {
    pub path: String,
    #[ts(type = "number")]
    pub kb: u64,
    pub category: Option<CleanupCategory>,
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiskReport {
    pub host_id: String,
    /// The script ran and answered; false when the host could not be asked (the lists are then empty).
    pub ok: bool,
    /// Every part finished in time; false shows a partial report.
    pub complete: bool,
    pub scanned_at: String,
    pub top: Vec<BigItem>,
    pub cleanable: Vec<BigItem>,
    #[ts(type = "number")]
    pub cleanable_kb: u64,
}

/// The last report of each host (in memory only, ARCHITECTURE §16.2).
pub(crate) type DiskReports = Arc<Mutex<HashMap<String, DiskReport>>>;

/// `<kb>\t<absolute path>` as `du -k` prints it.
fn du_line(line: &str) -> Option<(u64, &str)> {
    let (kb, path) = line.split_once('\t')?;
    path.starts_with('/').then_some(())?;
    Some((kb.trim().parse().ok()?, path))
}

/// The allow-list kind of a candidate path (S-OPS-13), from its shape only; `home` has no trailing slash.
fn category(path: &str, home: &str) -> Option<CleanupCategory> {
    let name = path.rsplit('/').next()?;
    let in_home = |rest: &str| !home.is_empty() && path.strip_prefix(home) == Some(rest);
    Some(if in_home("/.cache") {
        CleanupCategory::UserCache
    } else if in_home("/.npm/_cacache") {
        CleanupCategory::NpmCache
    } else if in_home("/.cargo/registry/cache") {
        CleanupCategory::CargoCache
    } else if in_home("/.local/share/Trash") {
        CleanupCategory::Trash
    } else if path
        .strip_prefix("/tmp/")
        .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
    {
        CleanupCategory::OldTmp
    } else if name == "target" {
        CleanupCategory::BuildOutput
    } else if name == "node_modules" {
        CleanupCategory::NodeModules
    } else {
        return None;
    })
}

/// The app worktree (`path`, session id, whether its session has a live process) that holds `path`, strictly inside: a
/// worktree that is itself named `target` is never a build folder.
fn worktree_of<'a>(
    path: &str,
    worktrees: &'a [(String, String, bool)],
) -> Option<&'a (String, String, bool)> {
    worktrees.iter().find(|(root, _, _)| {
        path.strip_prefix(root.trim_end_matches('/'))
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The report of one scan's output (`host_id`, `ok` and `scanned_at` are the caller's). A build folder is cleanable only
/// if git ignores it and it sits in an app worktree whose session has no live process; the other kinds only by their
/// place. Without `@@end`, or after `@@partial`, the report is partial.
pub fn parse_disk_scan(text: &str, worktrees: &[(String, String, bool)]) -> DiskReport {
    let (mut section, mut home, mut root) = ("", "", "");
    let (mut top, mut cands, mut ignored) = (vec![], vec![], vec![]);
    let (mut ended, mut partial) = (false, false);
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("@@home\t") {
            home = value.trim_end_matches('/');
        } else if let Some(value) = line.strip_prefix("@@root\t") {
            root = value.trim_end_matches('/');
        } else if line == "@@end" {
            ended = true;
        } else if line == "@@partial" {
            partial = true;
        } else if line.starts_with("@@") {
            section = line;
        } else {
            match section {
                "@@top" => top.extend(du_line(line)),
                "@@cand" => cands.extend(du_line(line)),
                "@@ignored" if line.starts_with('/') => ignored.push(line),
                _ => {}
            }
        }
    }
    // The session of a worktree folder or of anything inside it.
    let session = |path: &str| {
        worktrees
            .iter()
            .find(|(root, _, _)| root.trim_end_matches('/') == path.trim_end_matches('/'))
            .or_else(|| worktree_of(path, worktrees))
            .map(|(_, id, _)| id.clone())
    };
    let top: Vec<BigItem> = top
        .into_iter()
        .filter(|(_, path)| {
            let path = path.trim_end_matches('/');
            !path.is_empty() && path != home && path != root
        })
        .take(50)
        .map(|(kb, path)| BigItem {
            path: path.into(),
            kb,
            category: None,
            session_id: session(path),
        })
        .collect();
    let mut cleanable: Vec<BigItem> = Vec::new();
    for (kb, path) in cands {
        let Some(category) = category(path, home) else {
            continue;
        };
        if matches!(
            category,
            CleanupCategory::BuildOutput | CleanupCategory::NodeModules
        ) {
            let live = worktree_of(path, worktrees).map(|(_, _, live)| *live);
            if live != Some(false) || !ignored.contains(&path) {
                continue;
            }
        }
        if cleanable.iter().any(|item| item.path == path) {
            continue;
        }
        cleanable.push(BigItem {
            path: path.into(),
            kb,
            category: Some(category),
            session_id: session(path),
        });
    }
    DiskReport {
        host_id: String::new(),
        ok: true,
        complete: ended && !partial,
        scanned_at: String::new(),
        cleanable_kb: cleanable.iter().map(|i| i.kb).sum(),
        top,
        cleanable,
    }
}

impl OpsService {
    /// S-OPS-12: starts a scan of an enabled WSL or SSH host as a job, through the host gate as the user's own action, at
    /// most [`SCAN_TIMEOUT`]. Only the Quét click calls this. It reads, so a working agent does not block it; another op
    /// on the host or a maintenance hold does.
    pub fn disk_scan(&self, host_id: &str) -> Result<OpJob> {
        let host = crate::hosts::HostService::new(self.sessions.db.clone()).get(host_id)?;
        if !host.enabled || !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
            return Err(CoreError::Invalid("disk_scan_host".into()));
        }
        let root = host
            .work_root
            .clone()
            .filter(|root| crate::hosts::valid_work_root(root))
            .ok_or_else(|| CoreError::Invalid("disk_scan_work_root".into()))?;
        let worktrees: Vec<(String, String, bool)> = self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| s.host_id == host.id)
            .filter_map(|s| {
                // Conservative: a session that may still have a process on the host counts as live.
                let live = self.sessions.is_running(&s.id)
                    || matches!(
                        s.state,
                        SessionState::Starting
                            | SessionState::Working
                            | SessionState::NeedsPermission
                            | SessionState::WaitingInput
                            | SessionState::Disconnected
                    );
                Some((s.worktree?.path, s.id, live))
            })
            .collect();
        // Not `guard`: a read-only scan does not wait for working agents, only for another op or a hold.
        let slot = self.guard_snapshot(&host.id, None, OpKind::DiskScan, &[], &[])?;
        let runner = self.runner.clone();
        let reports = self.disk_reports.clone();
        Ok(self.start_job(
            OpKind::DiskScan,
            Some(host.id.clone()),
            None,
            slot,
            move |control| {
                let out = runner.remote(
                    &host,
                    Priority::User,
                    DISK_SCAN_SCRIPT,
                    &[root.as_str()],
                    SCAN_TIMEOUT,
                );
                if control.cancelled() {
                    return Err(CoreError::Process("op_cancelled".into()));
                }
                let (text, ok) = match out {
                    Ok(out) => (out.stdout, out.success),
                    Err(_) => (String::new(), false),
                };
                let mut report = parse_disk_scan(&text, &worktrees);
                report.host_id = host.id.clone();
                report.ok = ok;
                report.complete &= ok;
                report.scanned_at = crate::ids::now_rfc3339();
                reports
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(host.id.clone(), report);
                if ok {
                    Ok(())
                } else {
                    control.set_error_key("op_disk_scan_failed");
                    Err(CoreError::Process("op_disk_scan_failed".into()))
                }
            },
            || {},
        ))
    }

    /// The last scan of `host_id`, if one ran since the app started.
    pub fn disk_report(&self, host_id: &str) -> Option<DiskReport> {
        self.disk_reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(host_id)
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{JobPhase, RecordedCall, RecordingRunner};

    const SCAN: &str = "@@home\t/home/dev\n@@root\t/work\n@@top\n\
        9000000\t/home/dev\n5000000\t/work\n3000000\t/work/app-w1\n1200000\t/home/dev/.cache\n\
        @@cand\n\
        1200000\t/home/dev/.cache\n300000\t/home/dev/.npm/_cacache\n\
        2000000\t/work/app-w1/target\n800000\t/work/app-w2/node_modules\n700000\t/work/app-w3/target\n\
        400000\t/work/other/target\n50000\t/tmp/old-build\n90000\t/home/dev/projects\n\
        @@ignored\n/work/app-w1/target\n/work/app-w2/node_modules\n/work/other/target\n@@end\n";

    fn worktrees() -> Vec<(String, String, bool)> {
        vec![
            ("/work/app-w1".into(), "s1".into(), false),
            ("/work/app-w2".into(), "s2".into(), true),
            ("/work/app-w3/".into(), "s3".into(), false),
        ]
    }

    fn paths(items: &[BigItem]) -> Vec<&str> {
        items.iter().map(|i| i.path.as_str()).collect()
    }

    // S-OPS-12
    #[test]
    fn parse_disk_scan_fixture() {
        let report = parse_disk_scan(SCAN, &worktrees());
        assert!(report.complete && report.ok);
        // The home and work folders themselves are not "under" them.
        assert_eq!(paths(&report.top), ["/work/app-w1", "/home/dev/.cache"]);
        assert_eq!(report.top[0].session_id.as_deref(), Some("s1"));
        assert_eq!(
            paths(&report.cleanable),
            [
                "/home/dev/.cache",
                "/home/dev/.npm/_cacache",
                "/work/app-w1/target",
                "/tmp/old-build"
            ]
        );
        let kinds: Vec<_> = report.cleanable.iter().map(|i| i.category).collect();
        assert_eq!(
            kinds,
            [
                Some(CleanupCategory::UserCache),
                Some(CleanupCategory::NpmCache),
                Some(CleanupCategory::BuildOutput),
                Some(CleanupCategory::OldTmp)
            ]
        );
        assert_eq!(report.cleanable[2].session_id.as_deref(), Some("s1"));
        assert_eq!(
            report.cleanable_kb,
            1_200_000 + 300_000 + 2_000_000 + 50_000
        );
        // Without the home line no path counts as a cache of the home folder.
        let homeless = parse_disk_scan(&SCAN.replacen("@@home\t/home/dev\n", "", 1), &worktrees());
        assert!(!paths(&homeless.cleanable).contains(&"/home/dev/.cache"));
    }

    // S-OPS-12
    #[test]
    fn disk_scan_script_constant_read_only() {
        for word in [
            "rm ", "rmdir", "mv ", "cp ", "sudo", "truncate", "shred", "> ", ">>", "tee", "chmod",
            "chown", "eval", "dd ", "-delete", "-exec", "unlink", "ln ",
        ] {
            assert!(!DISK_SCAN_SCRIPT.contains(word), "{word}");
        }
        // One file system, no link followed, data as the one argument.
        assert!(DISK_SCAN_SCRIPT.contains("du -xk") && DISK_SCAN_SCRIPT.contains("-xdev"));
        assert!(DISK_SCAN_SCRIPT.contains("root=\"$1\""));
        assert!(!DISK_SCAN_SCRIPT.contains("$2"));
        for find in DISK_SCAN_SCRIPT.lines().filter(|l| l.contains("find ")) {
            assert!(!find.contains(" -L") && !find.contains("-follow"), "{find}");
        }
    }

    // S-OPS-12
    #[test]
    fn live_session_build_dir_not_cleanable() {
        let report = parse_disk_scan(SCAN, &worktrees());
        assert!(!paths(&report.cleanable).contains(&"/work/app-w2/node_modules"));
        // The same folder once its session has no live process.
        let mut stopped = worktrees();
        stopped[1].2 = false;
        let report = parse_disk_scan(SCAN, &stopped);
        assert!(paths(&report.cleanable).contains(&"/work/app-w2/node_modules"));
    }

    // S-OPS-12
    #[test]
    fn tracked_build_dir_not_cleanable() {
        let report = parse_disk_scan(SCAN, &worktrees());
        // Not ignored by git (app-w3), or outside any app worktree (other): never cleanable.
        assert!(!paths(&report.cleanable).contains(&"/work/app-w3/target"));
        assert!(!paths(&report.cleanable).contains(&"/work/other/target"));
        // A folder that is no allow-list kind is listed nowhere as cleanable.
        assert!(!paths(&report.cleanable).contains(&"/home/dev/projects"));
        // The same folder once git ignores it.
        let ignored = SCAN.replace("@@ignored\n", "@@ignored\n/work/app-w3/target\n");
        let report = parse_disk_scan(&ignored, &worktrees());
        assert!(paths(&report.cleanable).contains(&"/work/app-w3/target"));
        // A worktree that is itself named `target` is never cleaned as a build folder, even when git ignores it.
        let named = "@@home\t/home/dev\n@@root\t/work\n@@cand\n100\t/work/target\n@@ignored\n/work/target\n@@end\n";
        let worktree = [("/work/target".to_string(), "s4".to_string(), false)];
        assert!(parse_disk_scan(named, &worktree).cleanable.is_empty());
    }

    // S-OPS-12
    #[test]
    fn timeout_gives_partial_report() {
        // The host cut the build-folder part short: what came before is shown, the report says it is partial.
        let cut = SCAN.replace("@@ignored\n", "@@partial\n@@ignored\n");
        let report = parse_disk_scan(&cut, &worktrees());
        assert!(!report.complete && report.ok);
        assert_eq!(report.top.len(), 2);
        // The app's own deadline: nothing after the candidates arrived, no @@end.
        let report = parse_disk_scan(&SCAN[..SCAN.find("@@ignored").unwrap()], &worktrees());
        assert!(!report.complete);
        // Without the git answers no build folder is cleanable; the caches still are.
        assert_eq!(
            paths(&report.cleanable),
            [
                "/home/dev/.cache",
                "/home/dev/.npm/_cacache",
                "/tmp/old-build"
            ]
        );
    }

    fn setup() -> (
        crate::testing::TestDir,
        crate::Core,
        Arc<RecordingRunner>,
        OpsService,
        crate::model::Host,
    ) {
        let dir = crate::testing::temp_dir();
        let core = crate::Core::open(dir.path(), Arc::new(crate::events::NullSink)).unwrap();
        let host = core.hosts.add_ssh("demo").unwrap();
        let host = core
            .hosts
            .update(
                &host.id,
                crate::model::HostPatch {
                    work_root: Some(Some("/work".into())),
                    ..Default::default()
                },
            )
            .unwrap();
        let runner = Arc::new(RecordingRunner::default());
        let ops = OpsService::new(
            runner.clone(),
            core.sessions.clone(),
            core.team.clone(),
            dir.path().into(),
        );
        (dir, core, runner, ops, host)
    }

    fn finished(ops: &OpsService, id: &str) -> OpJob {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let job = ops.ops_jobs().into_iter().find(|j| j.id == id).unwrap();
            if job.phase != JobPhase::Running {
                return job;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the scan job never ended"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    // S-OPS-12
    #[test]
    fn scan_never_runs_by_itself() {
        let (_dir, core, runner, ops, host) = setup();
        // Opening the app, listing hosts and reading the report or the jobs never asks the host.
        let _ = core.hosts.list().unwrap();
        assert_eq!(ops.disk_report(&host.id), None);
        assert!(ops.ops_jobs().is_empty());
        std::thread::sleep(Duration::from_millis(50));
        assert!(runner.calls.lock().unwrap().is_empty());
        // The click does, once, with the constant script and the work folder as its only argument.
        runner
            .results
            .lock()
            .unwrap()
            .push_back(Ok(crate::proc::Captured {
                success: true,
                stdout: SCAN.into(),
                stderr: String::new(),
            }));
        let job = ops.disk_scan(&host.id).unwrap();
        assert_eq!(job.kind, OpKind::DiskScan);
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        let RecordedCall::Remote(id, priority, script, args, timeout) = &calls[0] else {
            panic!("not a remote call");
        };
        assert_eq!(
            (id.as_str(), *priority, *script, args.as_slice(), *timeout),
            (
                host.id.as_str(),
                Priority::User,
                DISK_SCAN_SCRIPT,
                &["/work".to_string()][..],
                SCAN_TIMEOUT
            )
        );
        drop(calls);
        let report = ops.disk_report(&host.id).unwrap();
        assert!(report.ok && report.complete && !report.scanned_at.is_empty());
        assert_eq!(report.host_id, host.id);
    }

    // S-OPS-12
    #[test]
    fn failed_scan_is_reported_and_refusals() {
        let (_dir, core, runner, ops, host) = setup();
        runner
            .results
            .lock()
            .unwrap()
            .push_back(Err(CoreError::Process("op_process_failed".into())));
        let job = ops.disk_scan(&host.id).unwrap();
        let job = finished(&ops, &job.id);
        assert_eq!(
            (job.phase, job.error.as_deref()),
            (JobPhase::Failed, Some("op_disk_scan_failed"))
        );
        let report = ops.disk_report(&host.id).unwrap();
        assert!(!report.ok && !report.complete && report.top.is_empty());
        // This computer, a container, and a host without a work folder are not scanned.
        for id in [
            "local".to_string(),
            core.hosts.add_docker("box").unwrap().id,
        ] {
            assert!(ops.disk_scan(&id).is_err(), "{id}");
        }
        let bare = core.hosts.add_ssh("bare").unwrap();
        assert!(ops.disk_scan(&bare.id).is_err());
        assert_eq!(runner.calls.lock().unwrap().len(), 1);
    }
}
