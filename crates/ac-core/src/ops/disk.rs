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

/// Never remove a worktree or its parent. Keep contents of shared worktrees, and only
/// allow ignored build output in a worktree when its sole session has no live process.
fn cleanup_blocked(
    path: &str,
    category: CleanupCategory,
    worktrees: &[(String, String, bool)],
) -> bool {
    let path = path.trim_end_matches('/');
    let build = matches!(
        category,
        CleanupCategory::BuildOutput | CleanupCategory::NodeModules
    );
    let inside = |path: &str, root: &str| {
        path.strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    if worktrees.iter().any(|(root, _, _)| {
        let root = root.trim_end_matches('/');
        root == path || inside(root, path)
    }) {
        return true;
    }
    let mut owners = worktrees
        .iter()
        .filter(|(root, _, _)| inside(path, root.trim_end_matches('/')));
    match owners.next() {
        Some((_, _, live)) => owners.next().is_some() || (build && *live),
        None => build,
    }
}

/// The report of one scan's output (`host_id`, `ok` and `scanned_at` are the caller's). A build folder is cleanable only
/// if git ignores it and it sits in an app worktree with one idle session. Without `@@end`, or after `@@partial`,
/// the report is partial.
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
        if cleanup_blocked(path, category, worktrees)
            || (matches!(
                category,
                CleanupCategory::BuildOutput | CleanupCategory::NodeModules
            ) && !ignored.contains(&path))
        {
            continue;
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
        let (host, root) = self.disk_host(host_id)?;
        let worktrees = self.disk_worktrees(&host.id)?;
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

    /// S-OPS-13: deletes `items` of the last scan of `host_id` after the user's two presses. Refused unless every item
    /// is in that scan's cleanable list with the same kind, the scan is at most ten minutes old and `confirmed_kb` is
    /// their total. Then the op slot (refused while agents work), the backup rule, a maintenance hold, and one run of
    /// [`CLEANUP_SCRIPT`], which checks every path again on the host. The scan is used up: the next cleanup needs a new
    /// one.
    pub fn disk_cleanup(
        &self,
        host_id: &str,
        items: &[CleanupItem],
        confirmed_kb: u64,
        backup_id: Option<&str>,
    ) -> Result<CleanupReport> {
        let result = self.cleanup_checked(host_id, items, confirmed_kb, backup_id);
        let (outcome, report) = match &result {
            Ok(report) => ("done", Some(report)),
            Err(error) if error.code() == crate::error::ErrorCode::HostBusy => return result,
            Err(CoreError::Process(_)) => ("failed", None),
            Err(_) => ("refused", None),
        };
        // Counts and sizes only, never a path (M14 logging rule).
        tracing::info!(
            target: "ac::ops",
            host = host_id,
            session = "",
            action = OpKind::Cleanup.action(),
            outcome,
            deleted = report.map_or(0, |r| r.deleted.len()),
            skipped = report.map_or(0, |r| r.skipped.len()),
            freed_kb = report.map_or(0, |r| r.freed_kb),
        );
        result
    }

    fn cleanup_checked(
        &self,
        host_id: &str,
        items: &[CleanupItem],
        confirmed_kb: u64,
        backup_id: Option<&str>,
    ) -> Result<CleanupReport> {
        let (host, root) = self.disk_host(host_id)?;
        let mut paths = std::collections::HashSet::new();
        if items.is_empty() || !items.iter().all(|item| paths.insert(item.path.as_str())) {
            return Err(CoreError::Invalid("cleanup_items".into()));
        }
        // One remote call: the paths must fit on one Windows command line (32 767 characters, the script included).
        if items.iter().map(|item| item.path.len() + 16).sum::<usize>() > ARGS_BUDGET {
            return Err(CoreError::Invalid("cleanup_too_many".into()));
        }
        let scan = self
            .disk_report(&host.id)
            .filter(|scan| fresh(&scan.scanned_at, std::time::SystemTime::now()))
            .ok_or_else(|| CoreError::Conflict("cleanup_scan_stale".into()))?;
        let picked: Vec<BigItem> = items
            .iter()
            .map(|item| {
                scan.cleanable
                    .iter()
                    .find(|c| c.path == item.path && c.category == Some(item.category))
                    .cloned()
                    .ok_or_else(|| CoreError::Conflict("cleanup_not_scanned".into()))
            })
            .collect::<Result<_>>()?;
        if picked.iter().map(|item| item.kb).sum::<u64>() != confirmed_kb {
            return Err(CoreError::Conflict("cleanup_total_changed".into()));
        }
        // Recheck after the host hold as well, once any admitted session joins have finished.
        let recheck = || -> Result<()> {
            let worktrees = self.disk_worktrees(&host.id)?;
            if items
                .iter()
                .any(|item| cleanup_blocked(&item.path, item.category, &worktrees))
            {
                return Err(CoreError::Conflict("cleanup_session_live".into()));
            }
            Ok(())
        };
        recheck()?;
        let _slot = self.guard(&host.id, None, OpKind::Cleanup)?;
        let need = self.backup_need(&host.id, OpKind::Cleanup)?;
        super::backup::require_backup(
            &self.sessions.db,
            &host.id,
            need,
            backup_id,
            std::time::SystemTime::now(),
        )?;
        let _hold = crate::hosts::maintenance::hold_for_op(&host.id);
        recheck()?;
        let sessions = self.sessions.list()?;
        let working =
            crate::hosts::maintenance::working_on(&host.id, &sessions, &self.team.queued_leads()?);
        if !working.is_empty() {
            return Err(super::Busy {
                working,
                op_running: None,
                held: false,
            }
            .conflict(&host.id, OpKind::Cleanup));
        }
        let mut args = vec![root.as_str()];
        for item in &picked {
            args.push(item.category.map_or("", kind_word));
            args.push(&item.path);
        }
        let out = self.runner.remote(
            &host,
            Priority::User,
            CLEANUP_SCRIPT,
            &args,
            CLEANUP_TIMEOUT,
        );
        // Whatever happened on the host, this scan is used up.
        self.disk_reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&host.id);
        let out = out.map_err(|_| CoreError::Process("op_cleanup_failed".into()))?;
        let mut report = parse_cleanup(&out.stdout, &picked);
        report.host_id = host.id;
        Ok(report)
    }

    /// An enabled WSL or SSH host and its valid work folder: the only hosts a scan or a cleanup runs on.
    fn disk_host(&self, host_id: &str) -> Result<(crate::model::Host, String)> {
        let host = crate::hosts::HostService::new(self.sessions.db.clone()).get(host_id)?;
        if !host.enabled || !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
            return Err(CoreError::Invalid("disk_scan_host".into()));
        }
        let root = host
            .work_root
            .clone()
            .filter(|root| crate::hosts::valid_work_root(root))
            .ok_or_else(|| CoreError::Invalid("disk_scan_work_root".into()))?;
        Ok((host, root))
    }

    /// The app worktrees on `host_id`: (path, session id, whether the session may still have a process there).
    fn disk_worktrees(&self, host_id: &str) -> Result<Vec<(String, String, bool)>> {
        Ok(self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| s.host_id == host_id)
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
            .collect())
    }
}

/// What one cleanup may take, the host gate's wait included.
pub const CLEANUP_TIMEOUT: Duration = Duration::from_secs(300);
/// How old the scan behind a cleanup may be (S-OPS-13).
const SCAN_MAX_AGE: Duration = Duration::from_secs(600);
/// What the kinds and paths of one cleanup may take on the command line (bytes, 16 per item for the kind and quoting).
const ARGS_BUDGET: usize = 24 * 1024;

/// Whether a scan taken at `scanned_at` (RFC 3339) is at most [`SCAN_MAX_AGE`] old at `now`.
fn fresh(scanned_at: &str, now: std::time::SystemTime) -> bool {
    chrono::DateTime::parse_from_rfc3339(scanned_at)
        .ok()
        .and_then(|at| now.duration_since(std::time::SystemTime::from(at)).ok())
        .is_some_and(|age| age <= SCAN_MAX_AGE)
}

/// `$1` is the work folder, then one `<kind> <path>` pair per item. Each path is checked again on the host right before
/// it is deleted, cheap checks first: absolute, no `.`/`..`/`//`, the exact shape of its kind under the home folder, the
/// work folder or `/tmp`; then it exists, is no symbolic link, its folder really lies under that base (no link on the
/// way), it belongs to the user running the script, an old `/tmp` entry is still older than 7 days and a build folder
/// is still ignored by git. A path that fails is skipped. Deletion never uses `sudo` and stays on one file system.
/// Output names items by number, never by path: `@@deleted <n>` or `@@skipped <n> <reason>`, then `@@end`. No item
/// starts after 240 s (inside [`CLEANUP_TIMEOUT`]): the script then ends without `@@end`, so a slow host still reports
/// what it did and the rest is not reached.
pub const CLEANUP_SCRIPT: &str = r#"export LC_ALL=C
root="${1%/}"; shift
home="${HOME%/}"
uid=$(id -u)
end=$(( $(date +%s) + 240 ))
phys() { (cd -P "$1" 2>/dev/null && pwd -P); }
n=0
while [ $# -ge 2 ]; do
  [ "$(date +%s)" -lt "$end" ] || exit 0
  kind="$1"; p="$2"; shift 2; n=$((n + 1)); why=; base=; rest=
  case "$kind" in
    user_cache) base=$home; rest=/.cache ;;
    npm_cache) base=$home; rest=/.npm/_cacache ;;
    cargo_cache) base=$home; rest=/.cargo/registry/cache ;;
    trash) base=$home; rest=/.local/share/Trash ;;
    build_output) base=$root; rest=target ;;
    node_modules) base=$root; rest=node_modules ;;
    old_tmp) base=/tmp ;;
  esac
  case "$p" in /*) ;; *) why=outside ;; esac
  case "$p/" in */./*|*/../*|*//*) why=outside ;; esac
  if [ -z "$why" ]; then
    case "$base" in /?*) ;; *) why=kind ;; esac
    case "$kind" in
      build_output|node_modules) case "$p" in "$base"/*/"$rest") ;; *) why=kind ;; esac ;;
      old_tmp) case "${p#/tmp/}" in "$p"|*/*) why=kind ;; esac ;;
      *) [ "$p" = "$base$rest" ] || why=kind ;;
    esac
  fi
  if [ -z "$why" ]; then
    pb=$(phys "$base")
    if [ -L "$p" ]; then why=link
    elif [ ! -e "$p" ]; then why=missing
    elif [ -z "$pb" ]; then why=link
    elif case "$(phys "${p%/*}")/" in "$pb"/*) false ;; *) true ;; esac; then why=link
    elif [ "$(stat -c %u "$p" 2>/dev/null)" != "$uid" ]; then why=owner
    elif [ "$kind" = old_tmp ] && [ -z "$(find "$p" -maxdepth 0 -mtime +7 2>/dev/null)" ]; then why=recent
    elif { [ "$kind" = build_output ] || [ "$kind" = node_modules ]; } && ! git -C "${p%/*}" check-ignore -q -- "$p" 2>/dev/null; then why=tracked
    fi
  fi
  if [ -n "$why" ]; then echo "@@skipped $n $why"; continue; fi
  rm -rf --one-file-system -- "$p" 2>/dev/null
  if [ -e "$p" ] || [ -L "$p" ]; then echo "@@skipped $n failed"; else echo "@@deleted $n"; fi
done
echo @@end
"#;

/// The word [`CLEANUP_SCRIPT`] knows a kind by (its serde name).
fn kind_word(category: CleanupCategory) -> &'static str {
    match category {
        CleanupCategory::BuildOutput => "build_output",
        CleanupCategory::NodeModules => "node_modules",
        CleanupCategory::UserCache => "user_cache",
        CleanupCategory::NpmCache => "npm_cache",
        CleanupCategory::CargoCache => "cargo_cache",
        CleanupCategory::Trash => "trash",
        CleanupCategory::OldTmp => "old_tmp",
    }
}

/// One item the user picked from the last scan's cleanable list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CleanupItem {
    pub path: String,
    pub category: CleanupCategory,
}

/// Why the host left an item in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SkipReason {
    /// Not an absolute plain path under the home folder, the work folder or `/tmp`.
    Outside,
    /// Not the exact shape of its kind.
    Kind,
    /// A symbolic link, or a link on the way to it.
    Link,
    Missing,
    /// Belongs to another user.
    Owner,
    /// A `/tmp` entry younger than 7 days.
    Recent,
    /// A build folder git no longer ignores.
    Tracked,
    /// `rm` left it in place.
    Failed,
    /// The script ended before this item.
    NotReached,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkippedItem {
    pub item: BigItem,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CleanupReport {
    pub host_id: String,
    /// The script ran to its end.
    pub complete: bool,
    pub deleted: Vec<BigItem>,
    pub skipped: Vec<SkippedItem>,
    /// The scanned size of what was deleted.
    #[ts(type = "number")]
    pub freed_kb: u64,
}

/// The report of one run of [`CLEANUP_SCRIPT`] over `items` (in the order they were sent). An item without a line was
/// not reached; an unknown reason counts as a failure.
pub fn parse_cleanup(text: &str, items: &[BigItem]) -> CleanupReport {
    let mut outcome: Vec<Option<Option<SkipReason>>> = vec![None; items.len()];
    let mut complete = false;
    for line in text.lines() {
        let mut words = line.trim_end_matches('\r').split(' ');
        let (tag, n, reason) = (words.next(), words.next(), words.next());
        if tag == Some("@@end") {
            complete = true;
            continue;
        }
        let Some(slot) = n
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| outcome.get_mut(i))
        else {
            continue;
        };
        match (tag, reason) {
            (Some("@@deleted"), None) => *slot = Some(None),
            (Some("@@skipped"), Some(reason)) => {
                *slot = Some(Some(
                    serde_json::from_value(serde_json::Value::String(reason.into()))
                        .unwrap_or(SkipReason::Failed),
                ))
            }
            _ => {}
        }
    }
    let mut report = CleanupReport {
        host_id: String::new(),
        complete,
        deleted: vec![],
        skipped: vec![],
        freed_kb: 0,
    };
    for (item, outcome) in items.iter().zip(outcome) {
        match outcome {
            Some(None) => {
                report.freed_kb += item.kb;
                report.deleted.push(item.clone());
            }
            reason => report.skipped.push(SkippedItem {
                item: item.clone(),
                reason: reason.flatten().unwrap_or(SkipReason::NotReached),
            }),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{JobPhase, RecordedCall, RecordingRunner};
    use std::path::{Path, PathBuf};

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
        // Maintenance holds are process-wide and keyed by host id, and tests run in parallel: each test gets its own
        // host, so a hold taken by another test (an accepted cleanup holds its host) never refuses this one.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let alias = format!(
            "disk-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let host = core.hosts.add_ssh(&alias).unwrap();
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

    /// A session `id` in state `state` on `host` whose worktree (same id) is at `path`.
    fn worktree_session(core: &crate::Core, host: &str, id: &str, path: &str, state: &str) {
        core.db.conn().execute_batch("INSERT OR IGNORE INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/work','folder','red','now'); INSERT OR IGNORE INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','/repo','main');").unwrap();
        core.db.conn().execute("INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at) VALUES (?1,'r',?2,?1,'main','now')", rusqlite::params![id, path]).unwrap();
        core.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'p',?1,?3,'Demo','otter','claude','terminal',?2,'now','now')", rusqlite::params![id, state, host]).unwrap();
    }

    /// The fixture scanned `age` ago on the test host while `s1` (app-w1) slept: four cleanable items, 3 550 000 KB.
    fn scanned(ops: &OpsService, host: &crate::model::Host, age: Duration) -> DiskReport {
        let mut report = parse_disk_scan(SCAN, &[("/work/app-w1".into(), "s1".into(), false)]);
        report.host_id = host.id.clone();
        report.scanned_at =
            chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now() - age).to_rfc3339();
        ops.disk_reports
            .lock()
            .unwrap()
            .insert(host.id.clone(), report.clone());
        report
    }

    fn items(report: &DiskReport) -> Vec<CleanupItem> {
        report
            .cleanable
            .iter()
            .map(|i| CleanupItem {
                path: i.path.clone(),
                category: i.category.unwrap(),
            })
            .collect()
    }

    fn key(result: Result<CleanupReport>) -> String {
        match result {
            Err(CoreError::Conflict(key) | CoreError::Invalid(key)) => key,
            other => panic!("not a refusal: {other:?}"),
        }
    }

    /// The host's answers to an accepted cleanup: the backup rule's status read of `s1` (failed, so a backup is only
    /// offered), then the script's `stdout`.
    fn answers(runner: &RecordingRunner, stdout: &str) {
        let mut results = runner.results.lock().unwrap();
        results.push_back(Err(CoreError::Process("status".into())));
        results.push_back(Ok(crate::proc::Captured {
            success: true,
            stdout: stdout.into(),
            stderr: String::new(),
        }));
    }

    const ALL_DELETED: &str = "@@deleted 1\n@@deleted 2\n@@deleted 3\n@@deleted 4\n@@end\n";

    // S-OPS-13
    #[test]
    fn disk_cleanup_keeps_a_shared_worktree_after_the_scan() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        let report = scanned(&ops, &host, Duration::ZERO);
        core.db.conn().execute(
            "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
             SELECT 's2',project_id,worktree_id,host_id,'Second','otter','codex','terminal','sleeping',created_at,updated_at
             FROM sessions WHERE id='s1'",
            [],
        ).unwrap();
        let target = CleanupItem {
            path: "/work/app-w1/target".into(),
            category: CleanupCategory::BuildOutput,
        };
        let refreshed = parse_disk_scan(SCAN, &ops.disk_worktrees(&host.id).unwrap());
        answers(&runner, ALL_DELETED);
        let cleanup = ops.disk_cleanup(&host.id, &[target], 2_000_000, None);
        assert_eq!(key(cleanup), "cleanup_session_live");
        assert!(!refreshed
            .cleanable
            .iter()
            .any(|item| item.path == "/work/app-w1/target"));
        assert!(runner.calls.lock().unwrap().is_empty());
        assert_eq!(report.cleanable.len(), 4);
    }

    #[test]
    fn cleanup_refused_on_stale_scan() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        let cache = CleanupItem {
            path: "/home/dev/.cache".into(),
            category: CleanupCategory::UserCache,
        };
        // No scan yet, then one eleven minutes old: refused before the host is asked.
        assert_eq!(
            key(ops.disk_cleanup(&host.id, std::slice::from_ref(&cache), 1_200_000, None)),
            "cleanup_scan_stale"
        );
        let report = scanned(&ops, &host, Duration::from_secs(660));
        assert_eq!(
            key(ops.disk_cleanup(&host.id, &items(&report), report.cleanable_kb, None)),
            "cleanup_scan_stale"
        );
        assert!(runner.calls.lock().unwrap().is_empty());
        // Nine minutes old is still fresh.
        let report = scanned(&ops, &host, Duration::from_secs(540));
        answers(&runner, ALL_DELETED);
        let done = ops
            .disk_cleanup(&host.id, &items(&report), report.cleanable_kb, None)
            .unwrap();
        assert_eq!((done.deleted.len(), done.freed_kb), (4, 3_550_000));
    }

    // S-OPS-13
    #[test]
    fn cleanup_refused_on_changed_total() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        let report = scanned(&ops, &host, Duration::ZERO);
        assert_eq!(
            key(ops.disk_cleanup(&host.id, &items(&report), report.cleanable_kb + 1, None)),
            "cleanup_total_changed"
        );
        // Two items with the total of all four.
        let caches = &items(&report)[..2];
        assert_eq!(
            key(ops.disk_cleanup(&host.id, caches, report.cleanable_kb, None)),
            "cleanup_total_changed"
        );
        assert!(runner.calls.lock().unwrap().is_empty());
        answers(&runner, "@@deleted 1\n@@deleted 2\n@@end\n");
        let done = ops.disk_cleanup(&host.id, caches, 1_500_000, None).unwrap();
        assert_eq!(done.freed_kb, 1_500_000);
    }

    // S-OPS-13
    #[test]
    fn cleanup_refused_for_unscanned_path() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        scanned(&ops, &host, Duration::ZERO);
        let item = |path: &str, category| CleanupItem {
            path: path.into(),
            category,
        };
        for (items, expected) in [
            // Listed among the biggest only, not cleanable.
            (
                vec![item("/home/dev/projects", CleanupCategory::UserCache)],
                "cleanup_not_scanned",
            ),
            // A scanned path under another kind.
            (
                vec![item("/home/dev/.cache", CleanupCategory::Trash)],
                "cleanup_not_scanned",
            ),
            // The live session's build folder the scan left out.
            (
                vec![item(
                    "/work/app-w2/node_modules",
                    CleanupCategory::NodeModules,
                )],
                "cleanup_not_scanned",
            ),
            (vec![], "cleanup_items"),
            (
                vec![
                    item("/home/dev/.cache", CleanupCategory::UserCache),
                    item("/home/dev/.cache", CleanupCategory::UserCache),
                ],
                "cleanup_items",
            ),
            // More than one command line carries.
            (
                vec![item(
                    &format!("/tmp/{}", "x".repeat(25_000)),
                    CleanupCategory::OldTmp,
                )],
                "cleanup_too_many",
            ),
        ] {
            let kb = if items.len() == 2 {
                2_400_000
            } else {
                1_200_000
            };
            assert_eq!(
                key(ops.disk_cleanup(&host.id, &items, kb, None)),
                expected,
                "{:.200}",
                format!("{items:?}")
            );
        }
        // The build folder of a session that came back since the scan.
        core.db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id='s1'",
                [],
            )
            .unwrap();
        let target = [item("/work/app-w1/target", CleanupCategory::BuildOutput)];
        assert_eq!(
            key(ops.disk_cleanup(&host.id, &target, 2_000_000, None)),
            "cleanup_session_live"
        );
        assert!(runner.calls.lock().unwrap().is_empty());
        core.db
            .conn()
            .execute("UPDATE sessions SET state='sleeping' WHERE id='s1'", [])
            .unwrap();
        answers(&runner, "@@deleted 1\n@@end\n");
        let done = ops
            .disk_cleanup(&host.id, &target, 2_000_000, None)
            .unwrap();
        assert_eq!(done.deleted[0].path, "/work/app-w1/target");
    }

    // S-OPS-13
    #[test]
    fn cleanup_refused_while_working() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        worktree_session(&core, &host.id, "s2", "/work/app-w2", "working");
        let report = scanned(&ops, &host, Duration::ZERO);
        let caches = &items(&report)[..2];
        let error = ops
            .disk_cleanup(&host.id, caches, 1_500_000, None)
            .unwrap_err();
        assert_eq!(error.code(), crate::error::ErrorCode::HostBusy);
        assert!(runner.calls.lock().unwrap().is_empty());
        // The scan is still there once the agent is done; two worktrees now, so two status reads first.
        core.db
            .conn()
            .execute("UPDATE sessions SET state='sleeping' WHERE id='s2'", [])
            .unwrap();
        let mut results = runner.results.lock().unwrap();
        results.push_back(Err(CoreError::Process("status".into())));
        drop(results);
        answers(&runner, "@@deleted 1\n@@deleted 2\n@@end\n");
        assert!(ops.disk_cleanup(&host.id, caches, 1_500_000, None).is_ok());
    }

    // S-OPS-13
    #[test]
    fn cleanup_script_constant() {
        let script = CLEANUP_SCRIPT;
        for word in [
            "sudo",
            "eval",
            "-delete",
            "-exec",
            "xargs",
            "chmod",
            "chown",
            "mv ",
            "cp ",
            "> ",
            ">>",
            "tee",
            "--no-preserve-root",
            "/home",
            "/work",
            "/root",
            "C:",
        ] {
            assert!(!script.contains(word), "{word}");
        }
        // One deletion, of the checked argument only, on one file system.
        assert_eq!(script.matches("rm ").count(), 1);
        assert!(script.contains(r#"rm -rf --one-file-system -- "$p""#));
        // Data comes in as arguments: the work folder, then kind and path pairs.
        assert!(script.contains(r#"root="${1%/}"; shift"#));
        assert!(script.contains(r#"kind="$1"; p="$2"; shift 2"#));
        // The output never echoes a path.
        for echoed in script.split("echo ").skip(1) {
            let text = echoed.split(';').next().unwrap();
            assert!(
                !text.contains("$p") && !text.contains("$root") && !text.contains("$home"),
                "{text}"
            );
        }
    }

    /// Runs the real [`CLEANUP_SCRIPT`] with sh (Git for Windows' here, as the finder tests do) and `home` as HOME:
    /// `$1` is `root`, then the pairs. A path may start with `@home` or `@root`, put in as is (cygpath would fold a
    /// `..`); a Windows path becomes an MSYS path. `fake` is one command first on PATH.
    fn run_cleanup(
        home: &Path,
        root: &Path,
        pairs: &[(&str, String)],
        fake: Option<(&str, &str)>,
    ) -> String {
        let bin = fake.map(|(name, body)| {
            let dir = home.parent().unwrap().join("fake-bin");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
            dir.to_string_lossy().into_owned()
        });
        let list: String = pairs
            .iter()
            .map(|(kind, path)| format!("{kind}\n{path}\n"))
            .collect();
        let out = crate::hosts::conversation::tests::run_sh(
            home,
            r#"if [ -n "$T_BIN" ]; then PATH="$(cygpath -u "$T_BIN" 2>/dev/null || printf '%s' "$T_BIN"):$PATH"; fi
posix() { case "$1" in [A-Za-z]:*) cygpath -u "$1" ;; *) printf '%s\n' "$1" ;; esac; }
r=$(posix "$T_ROOT")
set -- "$r"
while IFS= read -r kind && IFS= read -r p; do
  case "$p" in @home*) p="$HOME${p#@home}" ;; @root*) p="$r${p#@root}" ;; *) p=$(posix "$p") ;; esac
  set -- "$@" "$kind" "$p"
done <<EOF
$T_PAIRS
EOF
sh -c "$T_SCRIPT" sh "$@""#,
            &[
                ("T_SCRIPT", CLEANUP_SCRIPT),
                ("T_ROOT", &root.to_string_lossy()),
                ("T_PAIRS", &list),
                ("T_BIN", bin.as_deref().unwrap_or("")),
            ],
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// The folder sh calls `/tmp` (on Windows the msys mount of the user's temp folder).
    fn sh_tmp(home: &Path) -> PathBuf {
        let out = crate::hosts::conversation::tests::run_sh(
            home,
            "cygpath -w /tmp 2>/dev/null || echo /tmp",
            &[],
        );
        PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
    }

    fn git(dir: &Path, args: &[&str]) {
        crate::git::run_git(dir, args).unwrap();
    }

    use crate::testing::dir_link as link;

    // S-OPS-13
    #[test]
    fn cleanup_script_rechecks_each_path() {
        let dir = crate::testing::temp_dir();
        let (home, root) = (dir.path().join("home"), dir.path().join("work"));
        let app = root.join("app");
        for folder in [
            home.join(".cache/x"),
            home.join(".npm/_cacache/y"),
            app.join("target/debug"),
            app.join("node_modules/pkg"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        git(&app, &["init", "-q"]);
        std::fs::write(app.join(".gitignore"), "target/\n").unwrap();
        let tmp = sh_tmp(&home);
        let old = tempfile::Builder::new()
            .prefix("ac-t13-old-")
            .tempfile_in(&tmp)
            .unwrap();
        old.as_file()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(10 * 86_400))
            .unwrap();
        let young = tempfile::Builder::new()
            .prefix("ac-t13-new-")
            .tempfile_in(&tmp)
            .unwrap();
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let out = run_cleanup(
            &home,
            &root,
            &[
                ("user_cache", "@home/.cache".into()),
                ("user_cache", "@home/.npm/_cacache".into()),
                ("build_output", "@root/app/target".into()),
                ("node_modules", "@root/app/node_modules".into()),
                ("old_tmp", text(old.path())),
                ("old_tmp", text(young.path())),
                ("build_output", "@root/app/gone/target".into()),
                ("user_cache", "/srv/ac-none/.cache".into()),
                ("build_output", "relative/target".into()),
                ("build_output", "@root/app/../app/target".into()),
                ("trash", "@home/.cache".into()),
                ("cargo_cache", "@root/app/target".into()),
                ("old_tmp", "/tmp/a/b".into()),
                ("unknown", "@home/.npm/_cacache".into()),
            ],
            None,
        );
        assert_eq!(
            out,
            "@@deleted 1\n@@skipped 2 kind\n@@deleted 3\n@@skipped 4 tracked\n@@deleted 5\n@@skipped 6 recent\n\
             @@skipped 7 missing\n@@skipped 8 kind\n@@skipped 9 outside\n@@skipped 10 outside\n@@skipped 11 kind\n\
             @@skipped 12 kind\n@@skipped 13 kind\n@@skipped 14 kind\n@@end\n"
        );
        assert!(
            !home.join(".cache").exists() && !app.join("target").exists() && !old.path().exists()
        );
        assert!(home.join(".npm/_cacache/y").exists() && app.join("node_modules/pkg").exists());
        assert!(young.path().exists() && app.join(".gitignore").exists());
    }

    // S-OPS-13
    #[test]
    fn symlink_and_foreign_owner_skipped() {
        let dir = crate::testing::temp_dir();
        let (home, root) = (dir.path().join("home"), dir.path().join("work"));
        let elsewhere = dir.path().join("elsewhere");
        for folder in [
            home.join(".cache/x"),
            root.join("app2"),
            elsewhere.join("t/x"),
            elsewhere.join("real3/target/x"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        // The folder itself is a link; then a link on the way to a real `target`.
        link(&elsewhere.join("t"), &root.join("app2/target"));
        link(&elsewhere.join("real3"), &root.join("app3"));
        let out = run_cleanup(
            &home,
            &root,
            &[
                ("build_output", "@root/app2/target".into()),
                ("build_output", "@root/app3/target".into()),
            ],
            None,
        );
        assert_eq!(out, "@@skipped 1 link\n@@skipped 2 link\n@@end\n");
        assert!(elsewhere.join("t/x").exists() && elsewhere.join("real3/target/x").exists());
        // Another user's folder: `id` answers another uid.
        let out = run_cleanup(
            &home,
            &root,
            &[("user_cache", "@home/.cache".into())],
            Some(("id", "echo 4242")),
        );
        assert_eq!(out, "@@skipped 1 owner\n@@end\n");
        assert!(home.join(".cache/x").exists());
        // The same folder for its owner.
        let out = run_cleanup(&home, &root, &[("user_cache", "@home/.cache".into())], None);
        assert_eq!(out, "@@deleted 1\n@@end\n");
    }

    // S-OPS-13
    #[test]
    fn cleanup_script_stops_on_its_clock() {
        let dir = crate::testing::temp_dir();
        let (home, root) = (dir.path().join("home"), dir.path().join("work"));
        std::fs::create_dir_all(home.join(".cache").join("x")).unwrap();
        // `date` answers 1000 at the start, then 2000: the 240 s are over before the first item.
        let date = r#"if [ -e "$0.n" ]; then echo 2000; else : > "$0.n"; echo 1000; fi"#;
        let out = run_cleanup(
            &home,
            &root,
            &[("user_cache", "@home/.cache".into())],
            Some(("date", date)),
        );
        assert_eq!(out, "");
        assert!(home.join(".cache").join("x").exists());
    }

    // S-OPS-13
    #[test]
    fn report_parsed_and_logged_without_paths() {
        let (_dir, core, runner, ops, host) = setup();
        worktree_session(&core, &host.id, "s1", "/work/app-w1", "sleeping");
        let report = scanned(&ops, &host, Duration::ZERO);
        answers(
            &runner,
            "@@deleted 1\n@@skipped 2 owner\n@@deleted 3\n@@end\n",
        );
        let mut done = None;
        let events = crate::hosts::gate::log_capture::capture(|| {
            done = Some(ops.disk_cleanup(&host.id, &items(&report), report.cleanable_kb, None));
        });
        let done = done.unwrap().unwrap();
        assert_eq!(
            paths(&done.deleted),
            ["/home/dev/.cache", "/work/app-w1/target"]
        );
        let skipped: Vec<_> = done
            .skipped
            .iter()
            .map(|s| (s.item.path.as_str(), s.reason))
            .collect();
        assert_eq!(
            skipped,
            [
                ("/home/dev/.npm/_cacache", SkipReason::Owner),
                ("/tmp/old-build", SkipReason::NotReached)
            ]
        );
        assert_eq!(
            (done.freed_kb, done.complete, done.host_id.as_str()),
            (3_200_000, true, host.id.as_str())
        );
        // One run of the constant script; the paths go in as arguments.
        let calls = runner.calls.lock().unwrap();
        let RecordedCall::Remote(_, priority, script, args, timeout) = calls.last().unwrap() else {
            panic!("not a remote call");
        };
        assert_eq!(
            (*priority, *script, *timeout),
            (Priority::User, CLEANUP_SCRIPT, CLEANUP_TIMEOUT)
        );
        assert_eq!(
            args,
            &[
                "/work",
                "user_cache",
                "/home/dev/.cache",
                "npm_cache",
                "/home/dev/.npm/_cacache",
                "build_output",
                "/work/app-w1/target",
                "old_tmp",
                "/tmp/old-build"
            ]
        );
        drop(calls);
        // One log line with counts and size, and no path anywhere in the log.
        let lines: Vec<_> = events
            .iter()
            .filter(|e| e.fields.get("action").map(String::as_str) == Some("op_cleanup"))
            .collect();
        assert_eq!(lines.len(), 1, "{events:?}");
        for (field, value) in [
            ("outcome", "done"),
            ("deleted", "2"),
            ("skipped", "2"),
            ("freed_kb", "3200000"),
        ] {
            assert_eq!(
                lines[0].fields.get(field).map(String::as_str),
                Some(value),
                "{field}"
            );
        }
        let ops_lines = events.iter().filter(|e| e.target == "ac::ops");
        assert!(ops_lines.clone().count() >= 1);
        for line in ops_lines {
            assert!(line.fields.values().all(|v| !v.contains('/')), "{line:?}");
        }
        // The scan is used up.
        assert_eq!(ops.disk_report(&host.id), None);
        assert_eq!(
            key(ops.disk_cleanup(&host.id, &items(&report), report.cleanable_kb, None)),
            "cleanup_scan_stale"
        );
        // A run that never answered: failed, and the scan is used up as well.
        scanned(&ops, &host, Duration::ZERO);
        let mut results = runner.results.lock().unwrap();
        results.push_back(Err(CoreError::Process("status".into())));
        results.push_back(Err(CoreError::Process("timeout".into())));
        drop(results);
        let events = crate::hosts::gate::log_capture::capture(|| {
            let failed = ops.disk_cleanup(&host.id, &items(&report), report.cleanable_kb, None);
            assert!(matches!(failed, Err(CoreError::Process(key)) if key == "op_cleanup_failed"));
        });
        assert!(events
            .iter()
            .any(|e| e.fields.get("outcome").map(String::as_str) == Some("failed")));
        assert_eq!(ops.disk_report(&host.id), None);
        // The parser alone: an unknown reason is a failure, numbers out of range are ignored, no `@@end` is partial.
        let parsed = parse_cleanup(
            "@@skipped 1 weird\n@@deleted 9\n@@deleted 0\n",
            &report.cleanable[..1],
        );
        assert_eq!(
            (parsed.skipped[0].reason, parsed.complete),
            (SkipReason::Failed, false)
        );
    }
}
