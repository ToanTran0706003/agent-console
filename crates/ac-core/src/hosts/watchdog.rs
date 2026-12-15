//! Process watchdog. Scans are read-only, and command fingerprints stay in memory.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ts_rs::TS;

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const SCAN_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const SCAN_PERIOD: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// One period plus one bounded scan; a longer hole proves no continuity.
const CPU_MAX_GAP_MS: u64 = 40_000;
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const TMUX_SOCKET_PREFIX: &str = "ac-";

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
pub const SCAN_SCRIPT: &str = r#"export LC_ALL=C
proc_root="${1:-/proc}"
clock_ticks=$(getconf CLK_TCK) || clock_ticks=
read_uptime() {
  read -r uptime rest < "$proc_root/uptime" || return 1
  seconds=${uptime%%.*}
  fraction=${uptime#*.}
  case "$seconds" in ''|*[!0-9]*) return 1 ;; esac
  case "$fraction" in [0-9][0-9]) ;; *) return 1 ;; esac
  uptime=$((seconds * 100 + 1$fraction - 100))
}
newline='
'
read_stat() {
  stat=
  separator=
  while IFS= read -r line || [ -n "$line" ]; do
    stat="$stat$separator$line"
    separator='
'
  done < "$1"
  [ -n "$stat" ]
}
# Snapshot field 22 with shell builtins before ps can observe a reused PID.
start_snapshot=' '
for stat_path in "$proc_root"/[0-9]*/stat; do
  [ -r "$stat_path" ] && read_stat "$stat_path" 2>/dev/null || continue
  pid_path=${stat_path%/stat}
  pid=${pid_path##*/}
  fields=${stat##*) }
  [ "$fields" != "$stat" ] || continue
  set -- $fields
  [ "$#" -ge 20 ] || continue
  shift 19
  case "$pid:$1" in *[!0-9:]*|*:) continue ;; esac
  start_snapshot="$start_snapshot$pid:$1 "
done
rows=$({ ps -eo pid=,ppid=,uid=,rss=,etimes=,args= || { echo; echo @@ps_failed; }; } | cut -c1-1024) || exit 1
case "$newline$rows" in *"$newline@@ps_failed") exit 1 ;; esac
uid=$(id -u) || exit 1
timeout_bin=$(command -v timeout) || timeout_bin=
probe_start=
hex='[0-9a-fA-F]'
hex4=$hex$hex$hex$hex
servers=
server_pids=' '
candidates=
set --
for socket in "${TMUX_TMPDIR:-/tmp}/tmux-$uid"/ac-*; do
  [ -S "$socket" ] || continue
  [ -L "$socket" ] && continue
  name=${socket##*/}
  case "$name" in ac-$hex4$hex4-$hex4-$hex4-$hex4-$hex4$hex4$hex4) ;; *) continue ;; esac
  read_uptime || break
  probe_start=${probe_start:-$uptime}
  [ "$((uptime - probe_start))" -lt 400 ] || break
  if [ -n "$timeout_bin" ]; then
    out=$("$timeout_bin" 1 tmux -S "$socket" display-message -p '#{pid} #{socket_path}' && printf .) || continue
  else
    out=$(tmux -S "$socket" display-message -p '#{pid} #{socket_path}' && printf .) || continue
  fi
  out=${out%"$newline".}
  server_pid=${out%% *}
  reported_socket=${out#* }
  case "$server_pid" in ''|0|*[!0-9]*) continue ;; esac
  [ "$reported_socket" != "$out" ] && [ -S "$reported_socket" ] || continue
  set -- "$@" "$socket" "$reported_socket"
  candidates="$candidates
$server_pid $name"
done
# A failed batch may omit rows, so discard the mappings rather than misalign the pairs.
if [ "$#" -gt 0 ] && socket_ids=$(stat -c %d:%i -- "$@" 2>/dev/null); then
  set -- $socket_ids
  while read -r server_pid name; do
    [ -n "$server_pid" ] || continue
    [ "$#" -ge 2 ] || break
    if [ "$1" = "$2" ]; then
      servers="$servers
$server_pid $name"
      server_pids="$server_pids$server_pid "
    fi
    shift 2
  done <<AC_WATCHDOG_CANDIDATES
$candidates
AC_WATCHDOG_CANDIDATES
fi
owned=$server_pids
changed=1
passes=0
# ponytail: cap reversed trees at 64 passes; deeper descendants may lack fingerprints.
while [ "$changed" = 1 ] && [ "$passes" -lt 64 ]; do
  passes=$((passes + 1))
  changed=0
  while read -r pid ppid rest; do
    case "$pid:$ppid" in *[!0-9:]*|:*|*:) continue ;; esac
    case "$owned" in *" $pid "*) continue ;; esac
    case "$owned" in *" $ppid "*) owned="$owned$pid "; changed=1 ;; esac
  done <<AC_WATCHDOG_TREE
$rows
AC_WATCHDOG_TREE
done
tab='	'
records=$(printf '%s
' "$rows" | while read -r pid ppid uid rss elapsed args; do
  [ -n "$pid" ] || exit 1
  case "$pid" in *[!0-9]*) continue ;; esac
  printf 'P %s	%s	%s	%s	%s	' "$pid" "$ppid" "$uid" "$rss" "$elapsed"
  if [ ! -r "$proc_root/$pid/stat" ] || ! read_stat "$proc_root/$pid/stat"; then
    echo
    continue
  fi
  fields=${stat##*) }
  if [ "$fields" = "$stat" ]; then echo; continue; fi
  comm=${stat%)*}
  comm=${comm#*(}
  while :; do
    case "$comm" in
      *"$newline"*) comm="${comm%%"$newline"*}?${comm#*"$newline"}" ;;
      *"$tab"*) comm="${comm%%"$tab"*}?${comm#*"$tab"}" ;;
      *) break ;;
    esac
  done
  printf '%s	%s
' "$comm" "$args"
  set -- $fields
  [ "$#" -ge 20 ] || continue
  stat_ppid=$2
  shift 11
  utime=$1
  stime=$2
  shift 8
  start=$1
  [ "$stat_ppid" = "$ppid" ] || continue
  case "$stat_ppid:$start:$utime:$stime" in *[!0-9:]*) continue ;; esac
  case "$elapsed" in ''|*[!0-9]*) continue ;; esac
  case "$start_snapshot" in *" $pid:$start "*) ;; *) continue ;; esac
  fingerprint=
  case "$server_pids" in *" $pid "*) ;; *)
    case "$owned" in *" $pid "*)
      fingerprint=$(sha256sum "$proc_root/$pid/cmdline") || continue
      fingerprint=${fingerprint%% *}
    ;; esac
  ;; esac
  read_stat "$proc_root/$pid/stat" || continue
  fields=${stat##*) }
  [ "$fields" != "$stat" ] || continue
  set -- $fields
  [ "$#" -ge 20 ] || continue
  shift 19
  end_start=$1
  [ "$start" = "$end_start" ] || continue
  printf '%s
' "S $pid $stat_ppid $start $utime $stime $end_start"
  if [ -n "$fingerprint" ]; then printf '%s
' "C $pid $fingerprint"; fi
done) || exit 1
echo @@clock
printf '%s
' "$clock_ticks"
echo @@ps
printf '%s
' "$records" | sed -n 's/^P //p' || exit 1
echo @@stat
printf '%s
' "$records" | sed -n 's/^S //p' || exit 1
echo @@cmdline
printf '%s
' "$records" | sed -n 's/^C //p' || exit 1
echo @@servers
while IFS= read -r server; do
  [ -n "$server" ] || continue
  case "$records" in *"
S ${server%% *} "*) printf '%s
' "$server" ;; esac
done <<AC_WATCHDOG_SERVERS
$servers
AC_WATCHDOG_SERVERS
[ -n "$timeout_bin" ] || echo '@@warn no_timeout'
echo @@end
"#;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub uid: u32,
    #[ts(type = "number")]
    pub start_ticks: u64,
    #[ts(type = "number")]
    pub rss_mb: u64,
    pub cpu_pct: f32,
    #[ts(type = "number")]
    pub elapsed_s: u64,
    pub comm: String,
    pub args: String,
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Rule {
    RamMb(#[ts(type = "number")] u64),
    CpuPctFor { pct: u32, secs: u32 },
    CompilerCount { names: Vec<String>, max: u32 },
    SessionRam,
    SessionCpu,
    TeamRam,
    TeamCpu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Finding {
    pub rule: Rule,
    pub pids: Vec<u32>,
    pub session_id: Option<String>,
    #[ts(type = "number")]
    pub first_seen_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchdogReport {
    pub host_id: String,
    pub ok: bool,
    pub procs: Vec<ProcInfo>,
    pub owner: Vec<(u32, String)>,
    pub findings: Vec<Finding>,
    /// Records dropped from this scan: a PID that changed or ended mid-scan, an unreadable line.
    pub skipped: u32,
}

pub const SIGNAL_SCRIPT: &str = r#"export LC_ALL=C
set -f
proc_root=/proc
sig=$1
shift
case "$sig" in STOP|CONT|TERM|KILL|CHECK) ;; *) exit 1 ;; esac
[ "$(($# % 3))" -eq 0 ] || exit 1
own_uid=$(id -u) || exit 1
case "$own_uid" in ''|*[!0-9]*) exit 1 ;; esac

same_start() {
  stat=$(cat stat) || return 1
  tail=${stat##*) }
  [ "$tail" != "$stat" ] || return 1
  set -- $tail
  [ "$#" -ge 20 ] || return 1
  case "$1" in Z|X|x) return 1 ;; esac
  shift 19
  [ "$1" = "$start" ]
}

own_process() {
  while read -r field real effective saved fs rest; do
    [ "$field" = Uid: ] || continue
    [ "$real" = "$own_uid" ] && [ "$effective" = "$own_uid" ] &&
      [ "$saved" = "$own_uid" ] && [ "$fs" = "$own_uid" ]
    return
  done < status
  return 1
}

act_pid() (
  pid=$1 start=$2 expected=$3
  case "$pid" in ''|0*|1|*[!0-9]*) echo "refused $pid"; return ;; esac
  cd "$proc_root/$pid" || { echo "changed $pid"; return; }
  own_process || { echo "refused $pid"; return; }
  same_start || { echo "changed $pid"; return; }
  hash=$(sha256sum < cmdline) || { echo "changed $pid"; return; }
  [ "${hash%% *}" = "$expected" ] || { echo "changed $pid"; return; }
  own_process || { echo "refused $pid"; return; }
  # ponytail: a microsecond window remains; pidfd is unavailable from a shell over ssh.
  if [ "$sig" = CHECK ]; then
    same_start && echo "alive $pid" || echo "changed $pid"
  elif same_start && kill -"$sig" "$pid"; then
    echo "signalled $pid"
  elif same_start; then
    echo "refused $pid"
  else
    echo "changed $pid"
  fi
) 2>/dev/null

while [ "$#" -ne 0 ]; do
  act_pid "$1" "$2" "$3"
  shift 3
done"#;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum WatchTarget {
    Process {
        pid: u32,
        #[ts(type = "number")]
        start_ticks: u64,
        fingerprint: String,
    },
    Session {
        session_id: String,
        procs: Vec<ProcIdentity>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProcIdentity {
    pub pid: u32,
    #[ts(type = "number")]
    pub start_ticks: u64,
    pub fingerprint: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WatchAction {
    Freeze,
    Continue,
    Stop,
    ForceStop,
}

#[derive(Default, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ActReport {
    pub signalled: Vec<u32>,
    pub skipped_changed: Vec<u32>,
    pub refused: Vec<u32>,
    pub still_alive_after_stop: Option<bool>,
}

#[derive(Clone)]
struct StopReceipt {
    at: Instant,
    signalled: Vec<ProcIdentity>,
}

const STOP_GRACE: Duration = Duration::from_secs(10);

fn signal_args(signal: &str, pids: &[ProcIdentity]) -> Vec<String> {
    let mut args = vec![
        "-c".into(),
        SIGNAL_SCRIPT.into(),
        "sh".into(),
        signal.into(),
    ];
    for p in pids {
        args.extend([
            p.pid.to_string(),
            p.start_ticks.to_string(),
            p.fingerprint.clone(),
        ]);
    }
    args
}

fn select_targets(
    scan: Option<&(History, WatchdogReport)>,
    target: &WatchTarget,
    action: WatchAction,
) -> (Vec<ProcIdentity>, ActReport) {
    let mut act = ActReport::default();
    let scan = scan.filter(|(_, r)| r.ok);
    let owners = scan.map(|(_, r)| r.owner.as_slice()).unwrap_or_default();
    let candidates = match target {
        WatchTarget::Process { pid, .. } => vec![*pid],
        WatchTarget::Session { session_id, .. } => owners
            .iter()
            .filter_map(|(pid, id)| (id == session_id).then_some(*pid))
            .collect(),
    };
    let procs: BTreeMap<_, _> = scan
        .into_iter()
        .flat_map(|(_, r)| r.procs.iter().map(|p| (p.pid, p)))
        .collect();
    let owned: BTreeSet<_> = owners.iter().map(|(pid, _)| *pid).collect();
    let mut selected = Vec::new();
    for pid in candidates {
        let identity = scan.and_then(|(h, _)| {
            if pid <= 1 || !owned.contains(&pid) {
                return None;
            }
            Some(ProcIdentity {
                pid,
                start_ticks: procs.get(&pid)?.start_ticks,
                fingerprint: h.hashes.get(&pid)?.clone(),
            })
        });
        if let Some(identity) = identity {
            selected.push(identity);
        } else {
            act.refused.push(pid);
        }
    }
    if matches!(target, WatchTarget::Session { .. })
        && matches!(action, WatchAction::Freeze | WatchAction::Continue)
    {
        selected.sort_by_key(|p| {
            let mut depth = 0;
            let mut pid = p.pid;
            while let Some(proc) = procs.get(&pid).filter(|_| owned.contains(&pid)) {
                depth += 1;
                pid = proc.ppid;
            }
            let order = if action == WatchAction::Freeze {
                depth
            } else {
                -depth
            };
            (order, p.pid)
        });
    }
    (selected, act)
}

fn force_candidates(receipt: &StopReceipt, now: Instant) -> &[ProcIdentity] {
    if now.saturating_duration_since(receipt.at) < STOP_GRACE {
        return &[];
    }
    &receipt.signalled
}

fn validate_confirmation(
    scan: Option<&(History, WatchdogReport)>,
    target: &WatchTarget,
    action: WatchAction,
) -> crate::Result<Vec<ProcIdentity>> {
    let (selected, report) = select_targets(scan, target, action);
    let matches = match target {
        WatchTarget::Process {
            pid,
            start_ticks,
            fingerprint,
        } => selected.first().is_some_and(|p| {
            p.pid == *pid && p.start_ticks == *start_ticks && p.fingerprint == *fingerprint
        }),
        WatchTarget::Session { procs, .. } => {
            selected.len() == procs.len()
                && selected.iter().collect::<BTreeSet<_>>() == procs.iter().collect()
        }
    };
    if selected.is_empty() || !report.refused.is_empty() || !matches {
        return Err(confirmation_changed());
    }
    Ok(selected)
}

fn confirmation_changed() -> crate::CoreError {
    crate::CoreError::coded(
        crate::error::ErrorCode::WatchdogProcessesChanged,
        "The processes changed. Review them and try again.",
    )
}

fn local_action(
    target: &WatchTarget,
    action: WatchAction,
    stop_session: impl FnOnce(&str) -> crate::Result<()>,
) -> crate::Result<ActReport> {
    match (target, action) {
        (WatchTarget::Session { session_id, .. }, WatchAction::Stop) => {
            stop_session(session_id)?;
            Ok(ActReport {
                still_alive_after_stop: Some(false),
                ..ActReport::default()
            })
        }
        _ => Err(crate::CoreError::coded(
            crate::error::ErrorCode::WatchdogLocalUnsupported,
            "không hỗ trợ trên máy này",
        )),
    }
}

fn audit_action(
    host_id: &str,
    session_id: Option<&str>,
    action: WatchAction,
    act: impl FnOnce() -> crate::Result<ActReport>,
) -> crate::Result<ActReport> {
    let result = act();
    let action = match action {
        WatchAction::Freeze => "watchdog_freeze",
        WatchAction::Continue => "watchdog_continue",
        WatchAction::Stop => "watchdog_stop",
        WatchAction::ForceStop => "watchdog_force_stop",
    };
    let outcome = match &result {
        Err(_) => "failed",
        Ok(r)
            if r.refused.is_empty()
                && r.skipped_changed.is_empty()
                && (!r.signalled.is_empty() || r.still_alive_after_stop == Some(false)) =>
        {
            "ok"
        }
        Ok(r) if !r.signalled.is_empty() => "partial",
        Ok(_) => "refused",
    };
    super::gate::ops_log(host_id, session_id, action, outcome);
    result
}

pub fn owner_of(procs: &[ProcInfo], tmux_servers: &[(u32, String)]) -> Vec<(u32, String)> {
    let parents: BTreeMap<_, _> = procs.iter().map(|p| (p.pid, p.ppid)).collect();
    let servers: BTreeMap<_, _> = tmux_servers.iter().map(|(pid, id)| (*pid, id)).collect();
    procs
        .iter()
        .filter_map(|p| {
            if servers.contains_key(&p.pid) {
                return None;
            }
            let mut seen = BTreeSet::from([p.pid]);
            let mut ancestor = p.ppid;
            while seen.insert(ancestor) {
                if let Some(id) = servers.get(&ancestor) {
                    return Some((p.pid, (*id).clone()));
                }
                ancestor = *parents.get(&ancestor)?;
            }
            None
        })
        .collect()
}

fn section<'a>(lines: &mut std::str::Lines<'a>, end: &str) -> Option<Vec<&'a str>> {
    let mut records = Vec::new();
    loop {
        let line = lines.next()?;
        if line == end {
            return Some(records);
        }
        records.push(line);
    }
}

/// Complete, ordered sections only, else no scan. Inside them a record that does not parse, or
/// whose PID lacks matching identity records, is skipped and counted. Hashes are optional.
fn parse_scan(text: &str) -> Option<Scan> {
    let mut lines = text.lines();
    let header = lines.next()?;
    let clock_ticks = if header == "@@clock" {
        let value = lines.next()?;
        let ticks = value
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| value.parse::<u64>().ok())
            .flatten()
            .filter(|ticks| *ticks > 0);
        if lines.next()? != "@@ps" {
            return None;
        }
        ticks
    } else if header == "@@ps" {
        None
    } else {
        return None;
    };
    let ps = section(&mut lines, "@@stat")?;
    let stat = section(&mut lines, "@@cmdline")?;
    let cmdline = section(&mut lines, "@@servers")?;
    let mut server_lines = section(&mut lines, "@@end")?;
    let missing_timeout = server_lines.last() == Some(&"@@warn no_timeout");
    if missing_timeout {
        server_lines.pop();
    }
    if lines.any(|l| !l.trim().is_empty()) {
        return None;
    }
    // A PID with two records in one section has no single identity.
    let mut bad = BTreeSet::new();
    let mut stats = BTreeMap::new();
    for line in &stat {
        let record = (|| {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() != 6 {
                return None;
            }
            let start = fields[2].parse::<u64>().ok()?;
            (start == fields[5].parse::<u64>().ok()?).then_some(())?;
            let ticks = fields[3]
                .parse::<u64>()
                .ok()?
                .checked_add(fields[4].parse::<u64>().ok()?)?;
            Some((
                fields[0].parse::<u32>().ok()?,
                (fields[1].parse::<u32>().ok()?, start, ticks),
            ))
        })();
        if let Some((pid, value)) = record {
            if stats.insert(pid, value).is_some() {
                bad.insert(pid);
            }
        }
    }
    let mut hashes = BTreeMap::new();
    for line in &cmdline {
        let Some((pid, hash)) = line.split_once(' ') else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        if hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || hashes.insert(pid, hash.to_ascii_lowercase()).is_some()
        {
            bad.insert(pid);
        }
    }
    let mut procs = Vec::new();
    let mut cpu_ticks = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for line in &ps {
        let record = (|| {
            let mut columns = line.splitn(7, '\t');
            let mut column = || columns.next();
            let pid = column()?.parse::<u32>().ok()?;
            let ppid = column()?.parse::<u32>().ok()?;
            let uid = column()?.parse::<u32>().ok()?;
            let rss_kb = column()?.parse::<u64>().ok()?;
            let elapsed_s = column()?.parse::<u64>().ok()?;
            let comm = column()?;
            let args = column()?;
            (pid != 0).then_some(())?;
            let &(stat_ppid, start_ticks, ticks) = stats.get(&pid)?;
            (ppid == stat_ppid).then_some(())?;
            Some((
                ProcInfo {
                    pid,
                    ppid,
                    uid,
                    start_ticks,
                    rss_mb: rss_kb / 1024,
                    cpu_pct: 0.0,
                    elapsed_s,
                    comm: comm.into(),
                    args: args.chars().take(200).collect(),
                    fingerprint: hashes.get(&pid).cloned(),
                },
                ticks,
            ))
        })();
        if let Some((p, ticks)) = record {
            if !seen.insert(p.pid) {
                bad.insert(p.pid);
            }
            cpu_ticks.insert((p.pid, p.start_ticks), ticks);
            procs.push(p);
        }
    }
    procs.retain(|p| !bad.contains(&p.pid));
    cpu_ticks.retain(|(pid, _), _| !bad.contains(pid));
    hashes.retain(|pid, _| procs.iter().any(|p| p.pid == *pid));
    let mut servers: Vec<(u32, String)> = Vec::new();
    for line in &server_lines {
        let record = (|| {
            let (pid, path) = line.split_once(' ')?;
            let pid = pid.parse::<u32>().ok()?;
            let id = path.rsplit('/').next()?.strip_prefix(TMUX_SOCKET_PREFIX)?;
            (super::conversation::valid_conversation_id(id)
                && procs.iter().any(|p| p.pid == pid)
                && !servers.iter().any(|(p, _)| *p == pid))
            .then(|| (pid, id.to_owned()))
        })();
        servers.extend(record);
    }
    if procs.is_empty() {
        return None;
    }
    // ponytail: T18 must refuse a target without a fingerprint; outside-app PIDs have none.
    // Each kept process used a ps/stat pair and optionally a cmdline record.
    let skipped = (ps.len() + stat.len() + cmdline.len() + server_lines.len()
        - 2 * procs.len()
        - hashes.len()
        - servers.len()) as u32;
    Some(Scan {
        clock_ticks,
        missing_timeout,
        procs,
        servers,
        hashes,
        cpu_ticks,
        skipped,
    })
}
struct Scan {
    clock_ticks: Option<u64>,
    missing_timeout: bool,
    procs: Vec<ProcInfo>,
    servers: Vec<(u32, String)>,
    hashes: BTreeMap<u32, String>,
    cpu_ticks: BTreeMap<(u32, u64), u64>,
    skipped: u32,
}

#[derive(Clone, Default)]
pub(crate) struct History {
    clock_ticks: Option<u64>,
    cpu: BTreeMap<(usize, u32, u64), u64>,
    hashes: BTreeMap<u32, String>,
    samples: BTreeMap<(u32, u64), u64>,
    last_ms: Option<u64>,
    last_rules: Vec<Rule>,
    measured: BTreeSet<(u32, u64)>,
    interval: Option<(u64, u64)>,
    pub(crate) scanned: Option<Instant>,
}
impl History {
    fn report(
        &mut self,
        host: &str,
        scan: Option<Scan>,
        rules: &[Rule],
        now: u64,
    ) -> WatchdogReport {
        let Some(mut scan) = scan else {
            self.measured.clear();
            self.interval = None;
            self.cpu.clear();
            self.hashes.clear();
            self.samples.clear();
            self.last_ms = None;
            self.clock_ticks = None;
            self.scanned = None;
            return unknown(host);
        };
        self.scanned = Some(Instant::now());
        if self
            .last_ms
            .is_some_and(|last| now < last || now - last > CPU_MAX_GAP_MS)
            || self.last_rules != rules
        {
            self.cpu.clear();
        }
        let elapsed = self
            .last_ms
            .and_then(|last| now.checked_sub(last))
            .filter(|ms| *ms > 0 && *ms <= CPU_MAX_GAP_MS)
            .filter(|_| scan.clock_ticks.is_some() && scan.clock_ticks == self.clock_ticks);
        let mut measured = BTreeSet::new();
        if let Some(ms) = elapsed {
            for p in &mut scan.procs {
                let key = (p.pid, p.start_ticks);
                if let Some(delta) = self
                    .samples
                    .get(&key)
                    .and_then(|prev| scan.cpu_ticks.get(&key)?.checked_sub(*prev))
                {
                    p.cpu_pct = (delta as f64 * 100_000.0
                        / (scan.clock_ticks.unwrap() as f64 * ms as f64))
                        as f32;
                    measured.insert(key);
                }
            }
        }
        let interval_start = self.last_ms.unwrap_or(now);
        self.interval = elapsed.map(|ms| (now - ms, now));
        self.measured = measured.clone();
        self.samples = scan.cpu_ticks;
        self.clock_ticks = scan.clock_ticks;
        self.last_ms = Some(now);
        self.last_rules = rules.to_vec();
        self.hashes = scan.hashes;
        for p in &mut scan.procs {
            p.fingerprint = self.hashes.get(&p.pid).cloned();
        }
        let owner = owner_of(&scan.procs, &scan.servers);
        let mut findings = Vec::new();
        let mut above = BTreeSet::new();
        for (index, rule) in rules.iter().enumerate() {
            let mut finding = |pids: Vec<u32>, first_seen_ms| {
                let session_id = pids
                    .first()
                    .and_then(|pid| owner.iter().find(|(p, _)| p == pid))
                    .map(|(_, id)| id.clone());
                let session_id = session_id
                    .filter(|id| pids.iter().all(|pid| owner.contains(&(*pid, id.clone()))));
                findings.push(Finding {
                    rule: rule.clone(),
                    pids,
                    session_id,
                    first_seen_ms,
                });
            };
            match rule {
                Rule::RamMb(mb) => {
                    for p in &scan.procs {
                        if p.rss_mb >= *mb {
                            finding(vec![p.pid], now);
                        }
                    }
                }
                Rule::CpuPctFor { pct, secs } => {
                    for p in &scan.procs {
                        if measured.contains(&(p.pid, p.start_ticks)) && p.cpu_pct >= *pct as f32 {
                            let key = (index, p.pid, p.start_ticks);
                            above.insert(key);
                            let first = *self.cpu.entry(key).or_insert(interval_start);
                            if now.saturating_sub(first) >= u64::from(*secs) * 1000 {
                                finding(vec![p.pid], first);
                            }
                        }
                    }
                }
                Rule::CompilerCount { names, max } => {
                    for name in names.iter().collect::<BTreeSet<_>>() {
                        let pids: Vec<_> = scan
                            .procs
                            .iter()
                            .filter(|p| &p.comm == name)
                            .map(|p| p.pid)
                            .collect();
                        if pids.len() > *max as usize {
                            finding(pids, now);
                        }
                    }
                }
                // T17 supplies the session/team limit evaluation; T16 never acts.
                _ => {}
            }
        }
        self.cpu.retain(|key, _| above.contains(key));
        WatchdogReport {
            host_id: host.into(),
            ok: true,
            procs: scan.procs,
            owner,
            findings,
            skipped: scan.skipped,
        }
    }
}

pub fn default_rules() -> Vec<Rule> {
    vec![
        Rule::RamMb(6144),
        Rule::CpuPctFor {
            pct: 350,
            secs: 120,
        },
        Rule::CompilerCount {
            names: ["cc1", "cc1plus", "clang", "rustc", "javac", "dotnet"]
                .map(str::to_owned)
                .to_vec(),
            max: 6,
        },
    ]
}
fn unknown(host: &str) -> WatchdogReport {
    WatchdogReport {
        host_id: host.into(),
        ok: false,
        procs: vec![],
        owner: vec![],
        findings: vec![],
        skipped: 0,
    }
}
#[derive(Default)]
struct Cadence(BTreeMap<String, u64>);
impl Cadence {
    fn run(
        &mut self,
        host: &str,
        now: u64,
        watched: bool,
        running: bool,
        off: bool,
        runner: impl FnOnce(),
    ) {
        if off || (!watched && !running) {
            self.0.remove(host);
            return;
        }
        if self
            .0
            .get(host)
            .is_some_and(|last| now.saturating_sub(*last) < SCAN_PERIOD.as_millis() as u64)
        {
            return;
        }
        self.0.insert(host.into(), now);
        runner();
    }
}

type ReadScan = Arc<dyn Fn(&crate::model::Host, &dyn Fn() -> bool) -> Option<Scan> + Send + Sync>;
pub(crate) type Watched = Arc<dyn Fn(&str) -> bool + Send + Sync>;
#[derive(Clone)]
pub(crate) struct LocalSample {
    row: crate::monitor::SessionUsage,
    interval: Option<(u64, u64)>,
}
type LocalRead = Box<dyn FnMut(Instant) -> Vec<LocalSample> + Send>;
type Notifier = Arc<dyn Fn(&Finding) + Send + Sync>;
type WeakNotifier = std::sync::Weak<dyn Fn(&Finding) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct SamplerHandle {
    db: Arc<crate::db::Db>,
    sample: Arc<Mutex<Option<LocalRead>>>,
    notify: Arc<Mutex<Option<Notifier>>>,
}
impl SamplerHandle {
    pub(crate) fn configure(&self, sample: LocalRead, notify: Notifier) {
        let mut slot = self.sample.lock().unwrap();
        let mut reports = self.db.2.lock().unwrap();
        reports.notify = Some(Arc::downgrade(&notify));
        reports.revision += 1;
        *self.notify.lock().unwrap() = Some(notify);
        *slot = Some(sample);
    }
    pub(crate) fn report(&self, host: &str) -> WatchdogReport {
        report_for(&self.db, host)
    }
}

/// S-OPS-11: the session tree ([`owner_of`]) of the last scan of `host`, while that scan is at most two scan periods
/// old at `now`. `None` without one: no scan yet, a failed scan, or none for a while (the host is no longer watched,
/// its watchdog is off), since a pid read then may belong to another process by now.
pub(crate) fn session_tree(
    db: &crate::db::Db,
    host: &str,
    now: Instant,
) -> Option<Vec<(u32, String)>> {
    let reports = db.2.lock().unwrap();
    let (history, report) = reports.get(host)?;
    let fresh = history
        .scanned
        .is_some_and(|at| now.saturating_duration_since(at) <= SCAN_PERIOD * 2);
    (report.ok && fresh).then(|| report.owner.clone())
}

fn report_for(db: &Arc<crate::db::Db>, host: &str) -> WatchdogReport {
    loop {
        let revision = db.2.lock().unwrap().revision;
        // No DB guard survives into the cache lock; host disable/delete keep cache -> DB order.
        let enabled = !settings(db).off_hosts.iter().any(|id| id == host)
            && super::HostService::new(db.clone())
                .get(host)
                .is_ok_and(|h| h.enabled);
        let reports = db.2.lock().unwrap();
        if reports.revision != revision {
            continue;
        }
        return if enabled {
            reports
                .get(host)
                .map(|(_, r)| r.clone())
                .unwrap_or_else(|| unknown(host))
        } else {
            unknown(host)
        };
    }
}

fn read_scan(host: &crate::model::Host, allowed: &dyn Fn() -> bool) -> Option<Scan> {
    read_scan_via(
        host,
        allowed,
        crate::monitor::remote::read_wsl_running,
        |command, ready| {
            super::gate::HostGate::global()
                .run_if(
                    &host.id,
                    super::gate::Priority::Background,
                    Some(SCAN_PERIOD),
                    ready,
                    command,
                    SCAN_TIMEOUT,
                )
                .ok()
                .flatten()
        },
    )
}

fn read_scan_via(
    host: &crate::model::Host,
    allowed: &dyn Fn() -> bool,
    running: impl FnOnce() -> Option<Vec<String>>,
    run: impl FnOnce(
        std::process::Command,
        Box<dyn FnOnce() -> bool + '_>,
    ) -> Option<crate::proc::Captured>,
) -> Option<Scan> {
    let (program, args) =
        super::exec::host_argv(host, None, "sh", &["-c", SCAN_SCRIPT, "sh"]).ok()?;
    let mut command = crate::proc::cmd(program);
    command.args(args);
    let result = run(
        command,
        Box::new(|| crate::recovery::wsl_ready(host, running) && allowed()),
    )?;
    result.success.then(|| parse_scan(&result.stdout)).flatten()
}

fn settings(db: &crate::db::Db) -> crate::settings_blocks::hosts_ops::WatchdogSettings {
    let raw: Option<String> = db
        .conn()
        .query_row(
            "SELECT value_json FROM settings WHERE key='hosts_ops'",
            [],
            |r| r.get(0),
        )
        .ok();
    raw.and_then(|s| serde_json::from_str::<crate::settings_blocks::HostsOpsSettings>(&s).ok())
        .unwrap_or_default()
        .watchdog
}
fn running_hosts(db: &crate::db::Db) -> BTreeSet<String> {
    let conn = db.conn();
    let Ok(mut statement) = conn.prepare("SELECT DISTINCT host_id FROM sessions WHERE state IN ('starting','working','needs_permission','waiting_input','disconnected')") else { return BTreeSet::new(); };
    statement
        .query_map([], |r| r.get(0))
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// One bounded read at a time per host; the sampler thread never waits for a scan.
pub(crate) struct Sampler {
    pub(crate) handle: SamplerHandle,
    db: Arc<crate::db::Db>,
    epoch: Instant,
    cadence: Cadence,
    jobs: BTreeMap<String, JoinHandle<()>>,
    reports: Arc<Mutex<Reports>>,
    read: ReadScan,
}
impl Sampler {
    pub(crate) fn new(db: Arc<crate::db::Db>) -> Self {
        Self {
            handle: SamplerHandle {
                db: db.clone(),
                sample: Default::default(),
                notify: Default::default(),
            },
            reports: db.2.clone(),
            db,
            epoch: Instant::now(),
            cadence: Cadence::default(),
            jobs: BTreeMap::new(),
            read: Arc::new(read_scan),
        }
    }
    #[cfg(test)]
    pub(crate) fn report(&self, host: &str) -> WatchdogReport {
        self.handle.report(host)
    }
    pub(crate) fn tick(&mut self, now: Instant, watched: Watched) {
        let rows = self
            .handle
            .sample
            .lock()
            .unwrap()
            .as_mut()
            .map(|sample| sample(self.epoch));
        if let Some(rows) = rows {
            let _ = update_limits(
                &self.db,
                Some(rows),
                None,
                now.saturating_duration_since(self.epoch).as_millis() as u64,
            );
        }
        let config = settings(&self.db);
        let running = running_hosts(&self.db);
        let hosts = super::HostService::new(self.db.clone())
            .list()
            .unwrap_or_default();
        let now_ms = now.saturating_duration_since(self.epoch).as_millis() as u64;
        for host in hosts.into_iter().filter(|h| {
            matches!(
                h.kind,
                crate::model::HostKind::Ssh | crate::model::HostKind::Wsl
            )
        }) {
            let wanted = watched(&host.id) || running.contains(&host.id);
            let off = !host.enabled || config.off_hosts.contains(&host.id);
            if off || !wanted {
                self.reports.lock().unwrap().invalidate(&host.id);
            }
            if self.jobs.get(&host.id).is_some_and(|j| !j.is_finished()) {
                continue;
            }
            if let Some(job) = self.jobs.remove(&host.id) {
                let _ = job.join();
            }
            let (db, read, reports, watched) = (
                self.db.clone(),
                self.read.clone(),
                self.reports.clone(),
                watched.clone(),
            );
            let mut job = None;
            let mut attempted = false;
            let epoch = self.epoch;
            self.cadence.run(
                &host.id,
                now_ms,
                watched(&host.id),
                running.contains(&host.id),
                off,
                || {
                    attempted = true;
                    let host = host.clone();
                    let generation = reports.lock().unwrap().generation(&host.id);
                    job = std::thread::Builder::new()
                        .name("ac-watchdog".into())
                        .spawn(move || {
                            collect_at(&db, &host, &read, &reports, &*watched, generation, || {
                                epoch.elapsed().as_millis() as u64
                            });
                        })
                        .ok();
                },
            );
            if let Some(job) = job {
                self.jobs.insert(host.id, job);
            } else if attempted {
                // Thread creation failed: an old clean report is no longer evidence.
                self.reports.lock().unwrap().invalidate(&host.id);
            }
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Reports {
    entries: BTreeMap<String, (History, WatchdogReport)>,
    generations: BTreeMap<String, u64>,
    warned_no_timeout: BTreeSet<String>,
    revision: u64,
    limits: LimitHistory,
    local: Vec<LocalSample>,
    notify: Option<WeakNotifier>,
    stopped: BTreeMap<(String, WatchTarget), StopReceipt>,
    frozen_sessions: Option<std::sync::Weak<crate::sessions::SessionService>>,
}
impl Reports {
    fn force_receipt(&self, key: &(String, WatchTarget)) -> Option<&StopReceipt> {
        self.stopped.get(key)
    }

    fn confirm_kills(&mut self, key: &(String, WatchTarget), killed: &[u32]) {
        if let Some(receipt) = self.stopped.get_mut(key).filter(|_| !killed.is_empty()) {
            receipt.signalled.retain(|p| !killed.contains(&p.pid));
            if receipt.signalled.is_empty() {
                self.stopped.remove(key);
            }
            self.revision += 1;
        }
    }

    pub(crate) fn track_frozen_sessions(
        &mut self,
        sessions: std::sync::Weak<crate::sessions::SessionService>,
    ) {
        self.frozen_sessions = Some(sessions);
        self.revision += 1;
    }

    fn generation(&self, host: &str) -> u64 {
        self.generations.get(host).copied().unwrap_or_default()
    }
    pub(crate) fn invalidate(&mut self, host: &str) {
        self.revision += 1;
        self.entries.remove(host);
        *self.generations.entry(host.into()).or_default() += 1;
        self.stopped.retain(|(id, _), _| id != host);
    }
}
impl std::ops::Deref for Reports {
    type Target = BTreeMap<String, (History, WatchdogReport)>;
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}
impl std::ops::DerefMut for Reports {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entries
    }
}

#[cfg(test)]
fn collect(
    db: &Arc<crate::db::Db>,
    host: &crate::model::Host,
    read: &ReadScan,
    reports: &Mutex<Reports>,
    watched: &dyn Fn(&str) -> bool,
    clock: impl FnOnce() -> u64,
) {
    let generation = reports.lock().unwrap().generation(&host.id);
    collect_at(db, host, read, reports, watched, generation, clock);
}

fn collect_at(
    db: &Arc<crate::db::Db>,
    host: &crate::model::Host,
    read: &ReadScan,
    reports: &Mutex<Reports>,
    watched: &dyn Fn(&str) -> bool,
    generation: u64,
    clock: impl FnOnce() -> u64,
) {
    if reports.lock().unwrap().generation(&host.id) != generation {
        return;
    }
    let allowed = || {
        let config = settings(db);
        let enabled = super::HostService::new(db.clone())
            .get(&host.id)
            .is_ok_and(|h| h.enabled && h == *host);
        enabled
            && !config.off_hosts.contains(&host.id)
            && (watched(&host.id) || running_hosts(db).contains(&host.id))
    };
    let scan = read(host, &allowed).and_then(|mut scan| {
        let conn = db.conn();
        let mut statement = conn
            .prepare("SELECT id FROM sessions WHERE host_id=?1")
            .ok()?;
        let sessions: BTreeSet<String> = statement
            .query_map([&host.id], |r| r.get(0))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        scan.servers.retain(|(_, id)| sessions.contains(id));
        Some(scan)
    });
    if !allowed() {
        return;
    }
    let (mut history, warn_no_timeout) = {
        let mut reports = reports.lock().unwrap();
        if reports.generation(&host.id) != generation {
            return;
        }
        let warn_no_timeout = scan.as_ref().is_some_and(|scan| scan.missing_timeout)
            && reports.warned_no_timeout.insert(host.id.clone());
        if warn_no_timeout {
            reports.revision += 1;
        }
        let history = reports
            .get(&host.id)
            .map(|(h, _)| h.clone())
            .unwrap_or_default();
        (history, warn_no_timeout)
    };
    if warn_no_timeout {
        tracing::warn!(host_id = %host.id, "watchdog tmux probes have no timeout utility");
    }
    let now = clock();
    let report = history.report(&host.id, scan, &settings(db).rules, now);
    let _ = update_limits_in(db, reports, None, Some((generation, history, report)), now);
}

impl crate::Core {
    pub fn session_set_limits(
        &self,
        id: String,
        limits: crate::model::SessionLimits,
    ) -> crate::Result<crate::model::Session> {
        self.sessions.session_set_limits(id, limits)
    }
    pub fn team_set_limits(
        &self,
        lead_id: String,
        limits: crate::model::SessionLimits,
    ) -> crate::Result<crate::model::Session> {
        self.sessions.team_set_limits(lead_id, limits)
    }
    pub fn watchdog_report(&self, host_id: String) -> crate::Result<WatchdogReport> {
        self.hosts.get(&host_id)?;
        Ok(self.monitor()?.watchdog_report(&host_id))
    }

    pub fn watchdog_act(
        &self,
        host_id: String,
        mut target: WatchTarget,
        action: WatchAction,
    ) -> crate::Result<ActReport> {
        use crate::model::HostKind;

        let host = match self.hosts.get(&host_id) {
            Ok(host) => host,
            Err(error) => return audit_action("unknown", None, action, || Err(error)),
        };
        if let WatchTarget::Session { procs, .. } = &mut target {
            procs.sort_unstable();
        }
        let session_id = match &target {
            WatchTarget::Session { session_id, .. } => Some(session_id.clone()),
            WatchTarget::Process { pid, .. } => self
                .db
                .2
                .lock()
                .unwrap()
                .get(&host_id)
                .and_then(|(_, report)| report.owner.iter().find(|(id, _)| id == pid))
                .map(|(_, owner)| owner.clone()),
        };
        audit_action(
            &host.id,
            session_id
                .as_deref()
                .filter(|id| super::conversation::valid_conversation_id(id)),
            action,
            || match host.kind {
                HostKind::Local => local_action(&target, action, |id| {
                    if self.sessions.get(id)?.host_id != host.id {
                        return Err(crate::CoreError::Invalid(
                            "watchdog session belongs to another host".into(),
                        ));
                    }
                    self.sleep_session(id).map(|_| ())
                }),
                HostKind::Ssh | HostKind::Wsl => {
                    let lock = self.db.host_operation(&format!("watchdog:{}", host.id));
                    let _action = lock.lock().unwrap();
                    let _permit = super::maintenance::permit(&host.id)?;
                    let generation = self.db.2.lock().unwrap().generation(&host.id);
                    ActionDispatch {
                        core: self,
                        host: &host,
                        target: &target,
                        action,
                        generation,
                    }
                    .run()
                }
                HostKind::Docker => Err(crate::CoreError::Invalid(
                    "watchdog action requires an Ubuntu host".into(),
                )),
            },
        )
    }
}

struct ActionDispatch<'a> {
    core: &'a crate::Core,
    host: &'a crate::model::Host,
    target: &'a WatchTarget,
    action: WatchAction,
    generation: u64,
}

impl ActionDispatch<'_> {
    fn run(&self) -> crate::Result<ActReport> {
        let key = (self.host.id.clone(), self.target.clone());
        let force = self.action == WatchAction::ForceStop;
        let (mut pids, mut owners) = {
            let reports = self.core.db.2.lock().unwrap();
            let scan = reports.get(&self.host.id);
            let receipt = reports.force_receipt(&key).filter(|_| force);
            let pids = if let Some(receipt) = receipt {
                let ready = force_candidates(receipt, Instant::now());
                if ready.is_empty() {
                    return Ok(ActReport {
                        refused: receipt.signalled.iter().map(|p| p.pid).collect(),
                        ..ActReport::default()
                    });
                }
                ready.to_vec()
            } else {
                let pids = validate_confirmation(scan, self.target, self.action)?;
                if force {
                    return Ok(ActReport {
                        refused: pids.iter().map(|p| p.pid).collect(),
                        ..ActReport::default()
                    });
                }
                pids
            };
            let owners: BTreeMap<_, _> = scan
                .into_iter()
                .flat_map(|(_, r)| r.owner.iter().cloned())
                .collect();
            (pids, owners)
        };
        if let (true, WatchTarget::Session { session_id, .. }) = (force, self.target) {
            owners.extend(pids.iter().map(|p| (p.pid, session_id.clone())));
        }
        let mut report = ActReport::default();
        let signal = match self.action {
            WatchAction::Freeze => "STOP",
            WatchAction::Continue => "CONT",
            WatchAction::Stop => "TERM",
            WatchAction::ForceStop => "KILL",
        };
        // Keep both the Windows command line and the capture comfortably below their limits.
        const BATCH_SIZE: usize = 64;
        for (index, batch) in pids.chunks(BATCH_SIZE).enumerate() {
            let result = if force {
                check_then_kill(batch, |signal, pids| self.dispatch(signal, pids))
            } else {
                self.dispatch(signal, batch)
            };
            let result = match result {
                Ok(Some(result)) => result,
                Err(error) if report.signalled.is_empty() => return Err(error),
                Ok(None) | Err(_) => {
                    report
                        .refused
                        .extend(pids[index * BATCH_SIZE..].iter().map(|p| p.pid));
                    break;
                }
            };
            if force {
                let mut reports = self.core.db.2.lock().unwrap();
                if reports.generation(&self.host.id) == self.generation {
                    reports.confirm_kills(&key, &result.signalled);
                }
            }
            if self.action != WatchAction::Stop {
                self.update_frozen(&owners, &result.skipped_changed, false);
                self.update_frozen(
                    &owners,
                    &result.signalled,
                    self.action == WatchAction::Freeze,
                );
            }
            report.signalled.extend(result.signalled);
            report.skipped_changed.extend(result.skipped_changed);
            report.refused.extend(result.refused);
        }
        if self.action == WatchAction::Stop && !report.signalled.is_empty() {
            let at = Instant::now();
            let sent: BTreeSet<_> = report.signalled.iter().copied().collect();
            pids.retain(|p| sent.contains(&p.pid));
            std::thread::sleep(STOP_GRACE);
            let mut alive = false;
            let mut complete = true;
            for batch in pids.chunks(BATCH_SIZE) {
                match self.dispatch("CHECK", batch) {
                    Ok(Some(result)) => {
                        complete &= result.refused.is_empty();
                        alive |= !result.signalled.is_empty();
                        self.update_frozen(&owners, &result.skipped_changed, false);
                    }
                    _ => complete = false,
                }
            }
            let mut reports = self.core.db.2.lock().unwrap();
            if reports.generation(&self.host.id) == self.generation {
                report.still_alive_after_stop = (alive || complete).then_some(alive);
                if let Some(previous) = reports.stopped.remove(&key) {
                    pids.extend(
                        previous
                            .signalled
                            .into_iter()
                            .filter(|p| !sent.contains(&p.pid)),
                    );
                }
                reports.stopped.insert(
                    key,
                    StopReceipt {
                        at,
                        signalled: pids,
                    },
                );
                reports.revision += 1;
            }
        }
        if self.action == WatchAction::Freeze {
            self.core.sessions.watchdog_prune_frozen(&self.host.id);
        }
        Ok(report)
    }

    fn update_frozen(&self, owners: &BTreeMap<u32, String>, pids: &[u32], frozen: bool) {
        let mut by_session = BTreeMap::<_, Vec<_>>::new();
        for pid in pids {
            if let Some(owner) = owners.get(pid) {
                by_session.entry(owner).or_default().push(*pid);
            }
        }
        for (session, pids) in by_session {
            self.core
                .sessions
                .watchdog_frozen_changed(&self.host.id, session, &pids, frozen);
        }
    }

    fn dispatch(&self, signal: &str, pids: &[ProcIdentity]) -> crate::Result<Option<ActReport>> {
        let args = signal_args(signal, pids);
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let (program, args) = super::exec::host_argv(self.host, None, "sh", &args)?;
        let mut command = crate::proc::cmd(program);
        command.args(args);
        let changed = std::cell::Cell::new(false);
        let result = super::gate::HostGate::global().run_if_guarded_with_code(
            &self.host.id,
            || {},
            || {
                if !crate::recovery::wsl_ready(self.host, crate::monitor::remote::read_wsl_running)
                {
                    return None;
                }
                let reports = self.core.db.2.lock().unwrap();
                if reports.generation(&self.host.id) != self.generation
                    || !self.host.enabled
                    || !self
                        .core
                        .hosts
                        .get(&self.host.id)
                        .is_ok_and(|host| host == *self.host)
                    || settings(&self.core.db).off_hosts.contains(&self.host.id)
                {
                    return None;
                }
                if signal != "CHECK"
                    && self.action != WatchAction::ForceStop
                    && validate_confirmation(reports.get(&self.host.id), self.target, self.action)
                        .is_err()
                {
                    changed.set(true);
                    return None;
                }
                Some(reports)
            },
            |_| {},
            command,
            SCAN_TIMEOUT,
            |mut command| command.spawn(),
        )?;
        if changed.get() {
            return Err(confirmation_changed());
        }
        result
            .map(|(result, _)| {
                let invalid = || {
                    crate::CoreError::Process(
                        "watchdog command did not return a valid result".into(),
                    )
                };
                if !result.success {
                    return Err(invalid());
                }
                let mut report = ActReport::default();
                let mut lines = result.stdout.lines();
                for p in pids {
                    let (status, pid) = lines
                        .next()
                        .and_then(|line| line.split_once(' '))
                        .ok_or_else(invalid)?;
                    if pid.parse::<u32>().ok() != Some(p.pid) {
                        return Err(invalid());
                    }
                    match status {
                        "alive" if signal == "CHECK" => report.signalled.push(p.pid),
                        "signalled" if signal != "CHECK" => report.signalled.push(p.pid),
                        "changed" => report.skipped_changed.push(p.pid),
                        "refused" => report.refused.push(p.pid),
                        _ => return Err(invalid()),
                    }
                }
                if lines.next().is_some() {
                    return Err(invalid());
                }
                Ok(report)
            })
            .transpose()
    }
}

fn check_then_kill(
    batch: &[ProcIdentity],
    mut dispatch: impl FnMut(&str, &[ProcIdentity]) -> crate::Result<Option<ActReport>>,
) -> crate::Result<Option<ActReport>> {
    let Some(mut checked) = dispatch("CHECK", batch)? else {
        return Ok(None);
    };
    let survivors: Vec<_> = batch
        .iter()
        .filter(|p| checked.signalled.contains(&p.pid))
        .cloned()
        .collect();
    checked.signalled.clear();
    if !survivors.is_empty() {
        let Some(killed) = dispatch("KILL", &survivors)? else {
            return Ok(None);
        };
        checked.signalled = killed.signalled;
        checked.skipped_changed.extend(killed.skipped_changed);
        checked.refused.extend(killed.refused);
    }
    Ok(Some(checked))
}

/// Warn-only evaluator. It has no runtime/process handle and receives a monotonic clock.
#[derive(Clone, Default)]
pub(crate) struct LimitHistory {
    windows: BTreeMap<(String, bool), CpuWindow>,
    above: BTreeMap<(String, bool, bool), u64>,
    #[cfg(test)]
    local_ms: Option<u64>,
}

#[derive(Clone, Default)]
struct CpuWindow {
    last: Option<u64>,
    spans: std::collections::VecDeque<(u64, u64, f64)>,
}

pub(crate) fn local_limit_usage(
    marks: &mut crate::monitor::CpuMarks,
    epoch: Instant,
    now: Instant,
    cores: u32,
    raw: Vec<(String, crate::proc::JobUsage)>,
    busy: &[String],
) -> Vec<LocalSample> {
    let session = |id: &str| id.strip_suffix(":shell").unwrap_or(id).to_owned();
    let mut starts = BTreeMap::new();
    for (id, job) in &raw {
        let start = marks
            .get(id)
            .filter(|(ticks, at, _)| {
                job.cpu_100ns >= *ticks
                    && now.saturating_duration_since(*at) >= Duration::from_secs(1)
            })
            .map(|(_, at, _)| *at);
        starts
            .entry(session(id))
            .and_modify(|at| {
                if *at != start {
                    *at = None;
                }
            })
            .or_insert(start);
    }
    let mut rows =
        crate::monitor::by_session(crate::monitor::session_usage(marks, now, cores, raw, busy));
    rows.retain(|r| !busy.iter().any(|id| session(id) == r.session_id));
    rows.into_iter()
        .map(|row| {
            let interval = starts[&row.session_id].map(|at| {
                (
                    at.saturating_duration_since(epoch).as_millis() as u64,
                    now.saturating_duration_since(epoch).as_millis() as u64,
                )
            });
            LocalSample { row, interval }
        })
        .collect()
}
const LIMIT_CPU_WINDOW_MS: u64 = 60_000;
impl CpuWindow {
    fn average(&mut self, interval: Option<(u64, u64)>, pct: f64) -> Option<f64> {
        let (previous, now) = interval?;
        if self.last == Some(now) {
            return self.value(now);
        }
        if !pct.is_finite() || now <= previous || now - previous > CPU_MAX_GAP_MS {
            self.spans.clear();
            self.last = None;
            return None;
        }
        if self.last != Some(previous) {
            self.spans.clear();
        }
        self.last = Some(now);
        self.spans.push_back((previous, now, pct));
        self.value(now)
    }
    fn value(&mut self, now: u64) -> Option<f64> {
        let start = now.saturating_sub(LIMIT_CPU_WINDOW_MS);
        while self.spans.front().is_some_and(|(_, end, _)| *end <= start) {
            self.spans.pop_front();
        }
        if now < LIMIT_CPU_WINDOW_MS || self.spans.front().is_none_or(|(at, _, _)| *at > start) {
            return None;
        }
        Some(
            self.spans
                .iter()
                .map(|(at, end, pct)| (end - (*at).max(start)) as f64 * pct)
                .sum::<f64>()
                / LIMIT_CPU_WINDOW_MS as f64,
        )
    }
}

/// Local rows originate in JobGuard; remote rows can only originate in an owned T16 tree.
fn update_limits(
    db: &Arc<crate::db::Db>,
    local: Option<Vec<LocalSample>>,
    candidate: Option<(u64, History, WatchdogReport)>,
    now: u64,
) -> crate::Result<Vec<Finding>> {
    update_limits_in(db, &db.2, local, candidate, now)
}

fn update_limits_in(
    db: &Arc<crate::db::Db>,
    reports: &Mutex<Reports>,
    local: Option<Vec<LocalSample>>,
    candidate: Option<(u64, History, WatchdogReport)>,
    now: u64,
) -> crate::Result<Vec<Finding>> {
    loop {
        let mut snapshot = reports.lock().unwrap().clone();
        let revision = snapshot.revision;
        if let Some((generation, h, r)) = &candidate {
            if snapshot.generation(&r.host_id) != *generation {
                return Ok(vec![]);
            }
            snapshot.insert(r.host_id.clone(), (h.clone(), r.clone()));
        }
        if let Some(rows) = &local {
            snapshot.local = rows.clone();
        }
        let notices = compute_limits(db, &mut snapshot, now)?;
        let notify = snapshot.notify.as_ref().and_then(std::sync::Weak::upgrade);
        let frozen_sessions = candidate.as_ref().and_then(|(_, _, report)| {
            snapshot
                .frozen_sessions
                .as_ref()?
                .upgrade()
                .map(|service| (service, &report.host_id))
        });
        let mut cache = reports.lock().unwrap();
        if cache.revision != revision {
            continue;
        }
        snapshot.revision += 1;
        *cache = snapshot;
        drop(cache);
        if let Some((sessions, host)) = frozen_sessions {
            sessions.watchdog_prune_frozen(host);
        }
        if let Some(notify) = notify {
            for finding in &notices {
                notify(finding);
            }
        }
        return Ok(notices);
    }
}

fn compute_limits(
    db: &Arc<crate::db::Db>,
    snapshot: &mut Reports,
    now: u64,
) -> crate::Result<Vec<Finding>> {
    let sessions = crate::db::sessions::list(&db.conn())?;
    let config = settings(db);
    let enabled: BTreeSet<String> = super::HostService::new(db.clone())
        .list()?
        .into_iter()
        .filter(|h| h.enabled && !config.off_hosts.contains(&h.id))
        .map(|h| h.id)
        .collect();
    let history = &mut snapshot.limits;
    let reports = &mut snapshot.entries;
    let mut usage: BTreeMap<String, (u64, Option<f64>, Vec<u32>)> = BTreeMap::new();
    for s in &sessions {
        if !enabled.contains(&s.host_id) {
            continue;
        }
        if s.host_id == "local" {
            if let Some(sample) = snapshot.local.iter().find(|r| r.row.session_id == s.id) {
                let row = &sample.row;
                let average = history
                    .windows
                    .entry((s.id.clone(), false))
                    .or_default()
                    .average(sample.interval, f64::from(row.cpu_pct));
                usage.insert(s.id.clone(), (row.ram_mb, average, vec![]));
            }
        } else if let Some((scan_history, report)) = reports
            .get(&s.host_id)
            .filter(|(_, r)| r.ok && r.skipped == 0)
        {
            let mut total = (0u64, 0.0, vec![]);
            let mut measured = true;
            for p in &report.procs {
                if report.owner.contains(&(p.pid, s.id.clone())) {
                    total.0 = total.0.saturating_add(p.rss_mb);
                    total.1 += f64::from(p.cpu_pct);
                    total.2.push(p.pid);
                    measured &= scan_history.measured.contains(&(p.pid, p.start_ticks));
                }
            }
            if !total.2.is_empty() {
                let window = history.windows.entry((s.id.clone(), false)).or_default();
                let average = if measured {
                    window.average(scan_history.interval, total.1)
                } else {
                    *window = CpuWindow::default();
                    None
                };
                usage.insert(s.id.clone(), (total.0, average, total.2));
            }
        }
    }
    // Findings are replaced, never accumulated, and host-level T16 findings remain untouched.
    for (_, report) in reports.values_mut() {
        report.findings.retain(|f| {
            !matches!(
                f.rule,
                Rule::SessionRam | Rule::SessionCpu | Rule::TeamRam | Rule::TeamCpu
            )
        });
    }
    if enabled.contains("local") {
        reports.entry("local".into()).or_insert_with(|| {
            let mut r = unknown("local");
            r.ok = true;
            (History::default(), r)
        });
    }
    let mut notices = vec![];
    let mut evaluated = BTreeSet::new();
    for s in &sessions {
        for team in [false, true] {
            if team && s.team != Some(crate::model::TeamRole::Lead) {
                continue;
            }
            let limits = if team { &s.team_limits } else { &s.limits }
                .clone()
                .unwrap_or_default();
            let key = (s.id.clone(), team);
            evaluated.insert(key.clone());
            let members: Vec<_> = sessions.iter().filter(|m| m.id == s.id || (team && matches!(&m.team, Some(crate::model::TeamRole::Worker { lead_id }) if lead_id == &s.id))).collect();
            let mut total = (0u64, 0.0, vec![]);
            let mut known = true;
            let mut cpu_known = true;
            for m in members {
                if let Some((ram, cpu, pids)) = usage.get(&m.id) {
                    total.0 = total.0.saturating_add(*ram);
                    if let Some(cpu) = cpu {
                        // ponytail: team CPU sums each member's own last-60 s average;
                        // their window endpoints may differ by at most one scan interval.
                        total.1 += cpu;
                    } else {
                        cpu_known = false;
                    }
                    if m.host_id == s.host_id {
                        total.2.extend(pids);
                    }
                } else if matches!(
                    m.state,
                    crate::model::SessionState::Starting
                        | crate::model::SessionState::Working
                        | crate::model::SessionState::NeedsPermission
                        | crate::model::SessionState::WaitingInput
                        | crate::model::SessionState::Disconnected
                ) {
                    known = false;
                }
            }
            if !known {
                history.windows.remove(&key);
                continue; // Unknown cannot re-arm an existing crossing.
            }
            let average = cpu_known.then_some(total.1);
            for cpu in [false, true] {
                let threshold = if cpu { limits.cpu_pct } else { limits.ram_mb }.filter(|v| *v > 0);
                let crossing = (s.id.clone(), team, cpu);
                let Some(threshold) = threshold else {
                    history.above.remove(&crossing);
                    continue;
                };
                let value = if cpu { average } else { Some(total.0 as f64) };
                let Some(value) = value else {
                    continue;
                };
                if value < f64::from(threshold) {
                    history.above.remove(&crossing);
                    continue;
                }
                // Equality keeps an existing crossing, but does not start a new one.
                if value == f64::from(threshold) && !history.above.contains_key(&crossing) {
                    continue;
                }
                // Crossing state is intentionally in memory: after restart an exceeded limit notifies once.
                let fresh = !history.above.contains_key(&crossing);
                let first = *history.above.entry(crossing).or_insert(now);
                let finding = Finding {
                    rule: match (team, cpu) {
                        (false, false) => Rule::SessionRam,
                        (false, true) => Rule::SessionCpu,
                        (true, false) => Rule::TeamRam,
                        (true, true) => Rule::TeamCpu,
                    },
                    pids: total.2.clone(),
                    session_id: Some(s.id.clone()),
                    first_seen_ms: first,
                };
                if let Some((_, r)) = reports.get_mut(&s.host_id) {
                    r.findings.push(finding.clone());
                }
                if fresh {
                    notices.push(finding);
                }
            }
        }
    }
    history.windows.retain(|key, _| evaluated.contains(key));
    history
        .above
        .retain(|(id, team, _), _| evaluated.contains(&(id.clone(), *team)));
    Ok(notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTION_HASH: &str = "efd47ec660dab039c947a4729f2b14af63852aff5a11617150a5ec93984cf2a3";

    fn signal_pid(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            start_ticks: 42,
            fingerprint: ACTION_HASH.into(),
        }
    }

    fn action_scan() -> (History, WatchdogReport) {
        let mut scan = scan(vec![proc(11, 12), proc(10, 1), proc(12, 10), proc(13, 1)]);
        scan.hashes
            .extend([11, 12].map(|pid| (pid, ACTION_HASH.into())));
        let mut history = History::default();
        let report = history.report("ssh:demo", Some(scan), &[], 0);
        (history, report)
    }

    fn session_target() -> WatchTarget {
        WatchTarget::Session {
            session_id: SESSION.into(),
            procs: [11, 12].map(signal_pid).into(),
        }
    }

    fn process_target(pid: u32) -> WatchTarget {
        WatchTarget::Process {
            pid,
            start_ticks: 42,
            fingerprint: ACTION_HASH.into(),
        }
    }

    // S-UB-10
    #[test]
    fn confirm_refused_when_pid_identity_changed() {
        let (mut history, mut report) = action_scan();
        for (start, hash) in [(43, ACTION_HASH), (42, "changed")] {
            report
                .procs
                .iter_mut()
                .find(|p| p.pid == 11)
                .unwrap()
                .start_ticks = start;
            history.hashes.insert(11, hash.into());
            let scan = (history.clone(), report.clone());
            let error = validate_confirmation(Some(&scan), &process_target(11), WatchAction::Stop)
                .expect_err("a changed start time or fingerprint must invalidate confirmation");
            assert_eq!(
                error.code(),
                crate::error::ErrorCode::WatchdogProcessesChanged
            );
        }
    }

    // S-UB-10
    #[test]
    fn session_confirm_refused_when_tree_changed() {
        let (history, mut report) = action_scan();
        report.owner.retain(|(pid, _)| *pid != 11);
        assert!(
            validate_confirmation(
                Some(&(history, report)),
                &session_target(),
                WatchAction::Stop
            )
            .is_err(),
            "a removed child must invalidate the whole confirmation"
        );
    }

    // S-UB-10
    #[test]
    fn force_stop_reaches_reparented_survivor() {
        let at = Instant::now();
        let (history, mut report) = action_scan();
        report.owner.clear();
        assert!(validate_confirmation(
            Some(&(history, report)),
            &session_target(),
            WatchAction::Stop
        )
        .is_err());
        let receipt = StopReceipt {
            at,
            signalled: vec![signal_pid(11), signal_pid(12)],
        };
        let candidates = force_candidates(&receipt, at + STOP_GRACE);
        let mut signals = Vec::new();
        let result = check_then_kill(candidates, |signal, pids| {
            signals.push(signal.to_owned());
            match signal {
                "CHECK" => {
                    assert_eq!(pids, [signal_pid(11), signal_pid(12)]);
                    Ok(Some(ActReport {
                        signalled: vec![11],
                        skipped_changed: vec![12],
                        ..ActReport::default()
                    }))
                }
                "KILL" => {
                    assert_eq!(pids, [signal_pid(11)]);
                    Ok(Some(ActReport {
                        signalled: vec![11],
                        ..ActReport::default()
                    }))
                }
                _ => panic!("unexpected signal"),
            }
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            result.signalled,
            [11],
            "the receipt must reach a survivor even when the current tree is empty"
        );
        assert_eq!(result.skipped_changed, [12]);
        assert_eq!(signals, ["CHECK", "KILL"]);
    }

    // S-UB-10
    #[test]
    fn failed_force_stop_keeps_receipt() {
        let mut reports = Reports::default();
        let key = ("ssh:demo".into(), session_target());
        reports.stopped.insert(
            key.clone(),
            StopReceipt {
                at: Instant::now() - STOP_GRACE,
                signalled: vec![signal_pid(11), signal_pid(12)],
            },
        );
        let receipt = reports.force_receipt(&key).unwrap();
        let candidates = force_candidates(receipt, Instant::now());
        let fail = check_then_kill(candidates, |signal, _| match signal {
            "CHECK" => Ok(Some(ActReport {
                signalled: vec![11, 12],
                ..ActReport::default()
            })),
            "KILL" => Err(crate::CoreError::Process("test transport error".into())),
            _ => panic!("unexpected signal"),
        });
        assert!(fail.is_err());
        assert_eq!(
            reports.force_receipt(&key).unwrap().signalled,
            [signal_pid(11), signal_pid(12)],
            "an attempt without a confirmed KILL must leave the receipt available for retry"
        );
        reports.confirm_kills(&key, &[11]);
        assert_eq!(
            reports.force_receipt(&key).unwrap().signalled,
            [signal_pid(12)]
        );
        reports.confirm_kills(&key, &[12]);
        assert!(reports.force_receipt(&key).is_none());
    }

    // S-UB-10
    #[test]
    fn signal_script_constant() {
        let first = signal_args("STOP", &[signal_pid(11)]);
        let second = signal_args("CONT", &[signal_pid(12)]);
        assert_eq!(&first[..3], &second[..3]);
        assert_eq!(first[1], SIGNAL_SCRIPT);
        assert!(
            first[3..] == ["STOP", "11", "42", ACTION_HASH],
            "signal and fingerprint must be positional arguments"
        );
        assert!(!SIGNAL_SCRIPT.contains("sudo"));
        assert!(
            SIGNAL_SCRIPT.contains("same_start && kill -\"$sig\" \"$pid\""),
            "the final start-time check and kill must share the same shell line"
        );
        let args: Vec<_> = first.iter().map(String::as_str).collect();
        let (sampler, _) = sampler();
        let ssh = super::super::HostService::new(sampler.db.clone())
            .get("ssh:demo")
            .unwrap();
        assert!(super::super::exec::host_argv(&ssh, None, "sh", &args).is_ok());
    }

    fn signal_on_fake_proc(
        signal: &str,
        rows: &[(u32, u64, u32, &[u8])],
        pids: &[ProcIdentity],
    ) -> String {
        let dir = crate::testing::temp_dir();
        let root = dir.path().join("proc");
        for &(pid, start, uid, cmdline) in rows {
            let path = fake_proc(
                &root,
                &pid.to_string(),
                &format!("{pid} (odd ) name\n) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {start} 0\n"),
                cmdline,
            );
            std::fs::write(
                path.join("status"),
                format!("Name: demo\nUid: {uid} {uid} {uid} {uid}\n"),
            )
            .unwrap();
        }
        let bin = fake_bins(dir.path(), [("id", "echo 1000")]);
        let triples = pids
            .iter()
            .map(|p| format!("{} {} {}", p.pid, p.start_ticks, p.fingerprint))
            .collect::<Vec<_>>()
            .join(" ");
        let script = SIGNAL_SCRIPT.replace("proc_root=/proc", "proc_root=$PROC_ROOT");
        let out = super::super::conversation::tests::run_sh(
            dir.path(),
            r#"
if command -v cygpath >/dev/null 2>&1; then FAKE_BIN=$(cygpath -u "$FAKE_BIN"); PROC_ROOT=$(cygpath -u "$PROC_ROOT"); fi
PATH="$FAKE_BIN:$PATH"; export PATH PROC_ROOT
prefix='kill() { echo "mock $1 $2"; }'
sh -c "$prefix
$SIGNAL" sh "$ACTION" $TRIPLES
"#,
            &[
                ("FAKE_BIN", bin.to_str().unwrap()),
                ("PROC_ROOT", root.to_str().unwrap()),
                ("SIGNAL", &script),
                ("ACTION", signal),
                ("TRIPLES", &triples),
            ],
        );
        assert!(
            out.status.success(),
            "fake proc shell failed: {}",
            out.status
        );
        String::from_utf8(out.stdout).unwrap()
    }

    // S-UB-10
    #[test]
    fn mismatch_skips_pid() {
        let out = signal_on_fake_proc(
            "TERM",
            &[
                (11, 43, 1000, b"demo\0"),
                (12, 42, 1000, b"changed\0"),
                (13, 42, 1000, b"demo\0"),
            ],
            &[signal_pid(11), signal_pid(12), signal_pid(13)],
        );
        assert_eq!(
            out.lines().collect::<Vec<_>>(),
            ["changed 11", "changed 12", "mock -TERM 13", "signalled 13"]
        );
        let check = signal_on_fake_proc(
            "CHECK",
            &[(13, 42, 1000, b"demo\0")],
            &[signal_pid(13), signal_pid(99)],
        );
        assert_eq!(
            check.lines().collect::<Vec<_>>(),
            ["alive 13", "changed 99"]
        );
        let kill = signal_on_fake_proc(
            "KILL",
            &[(13, 42, 1000, b"demo\0"), (99, 43, 1000, b"demo\0")],
            &[signal_pid(13), signal_pid(99)],
        );
        assert_eq!(
            kill.lines().collect::<Vec<_>>(),
            ["mock -KILL 13", "signalled 13", "changed 99"]
        );
    }

    // S-UB-10
    #[test]
    fn pid1_and_other_users_refused() {
        let out = signal_on_fake_proc(
            "TERM",
            &[(1, 42, 1000, b"demo\0"), (12, 42, 1001, b"demo\0")],
            &[signal_pid(1), signal_pid(12)],
        );
        assert_eq!(out.lines().collect::<Vec<_>>(), ["refused 1", "refused 12"]);
    }

    // S-UB-10
    #[test]
    fn target_not_in_last_scan_refused() {
        let scan = action_scan();
        for pid in [13, 99] {
            assert_eq!(
                validate_confirmation(Some(&scan), &process_target(pid), WatchAction::Stop)
                    .unwrap_err()
                    .code(),
                crate::error::ErrorCode::WatchdogProcessesChanged,
                "missing scan fingerprint must refuse pid {pid}"
            );
        }
    }

    // S-UB-10
    #[test]
    fn session_tree_excludes_tmux_server() {
        let pids =
            validate_confirmation(Some(&action_scan()), &session_target(), WatchAction::Freeze)
                .unwrap();
        assert_eq!(
            pids.iter().map(|p| p.pid).collect::<BTreeSet<_>>(),
            BTreeSet::from([11, 12])
        );
    }

    // S-UB-10
    #[test]
    fn freeze_order_top_down_continue_bottom_up() {
        let scan = action_scan();
        for (action, expected) in [
            (WatchAction::Freeze, [12, 11]),
            (WatchAction::Continue, [11, 12]),
        ] {
            let pids = validate_confirmation(Some(&scan), &session_target(), action).unwrap();
            assert_eq!(pids.iter().map(|p| p.pid).collect::<Vec<_>>(), expected);
        }
    }

    // S-UB-10
    #[test]
    fn force_stop_only_after_stop_and_10s() {
        let at = Instant::now();
        let stopped = StopReceipt {
            at,
            signalled: vec![signal_pid(11)],
        };
        assert!(force_candidates(&stopped, at + Duration::from_secs(9)).is_empty());
        assert_eq!(
            force_candidates(&stopped, at + STOP_GRACE),
            [signal_pid(11)]
        );
    }

    // S-UB-10
    #[test]
    fn local_session_stop_only() {
        for action in [
            WatchAction::Freeze,
            WatchAction::Continue,
            WatchAction::ForceStop,
        ] {
            assert!(
                local_action(&session_target(), action, |_| panic!("unexpected stop")).is_err(),
                "local action must be refused"
            );
        }
        assert!(
            local_action(&process_target(11), WatchAction::Stop, |_| panic!(
                "unexpected stop"
            ))
            .is_err()
        );
        let mut stopped = false;
        local_action(&session_target(), WatchAction::Stop, |id| {
            stopped = id == SESSION;
            Ok(())
        })
        .unwrap();
        assert!(stopped);
    }

    // S-UB-10
    #[test]
    fn action_logged_without_cmdline() {
        let logs = super::super::gate::log_capture::capture(|| {
            audit_action("ssh:demo", Some(SESSION), WatchAction::Freeze, || {
                Err(crate::CoreError::Process("private-test-marker".into()))
            })
            .unwrap_err();
        });
        assert_eq!(logs.len(), 1, "each attempted action produces one event");
        assert_eq!(logs[0].target, "ac::ops");
        assert_eq!(logs[0].fields["session"], SESSION);
        assert_eq!(logs[0].fields["action"], "watchdog_freeze");
        assert!(!logs[0]
            .fields
            .values()
            .any(|value| value.contains("private-test-marker")));
    }

    fn limit_db() -> Arc<crate::db::Db> {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,enabled) VALUES ('local','local','PC',1); INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','Demo','/demo','folder','blue','0'); INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role,team_lead_id,ram_limit_mb,team_ram_limit_mb,cpu_limit_pct) VALUES ('lead','p','local','Lead','demo','blank','terminal','working','0','0','lead',NULL,100,150,50), ('worker','p','local','Worker','demo','blank','terminal','working','0','0','worker','lead',NULL,NULL,NULL);").unwrap();
        db
    }
    fn limit_service(
        db: Arc<crate::db::Db>,
        sink: Arc<crate::events::RecordingSink>,
    ) -> Arc<crate::sessions::SessionService> {
        limit_service_with_runtime(db, sink, Arc::new(crate::sessions::runtime::NoopRuntime))
    }
    fn limit_service_with_runtime(
        db: Arc<crate::db::Db>,
        sink: Arc<crate::events::RecordingSink>,
        runtime: Arc<dyn crate::sessions::runtime::SessionRuntime>,
    ) -> Arc<crate::sessions::SessionService> {
        crate::sessions::SessionService::new(
            db.clone(),
            sink.clone(),
            runtime,
            Arc::new(crate::settings::SettingsService::new(
                db.clone(),
                sink.clone(),
            )),
            Arc::new(crate::projects::ProjectService::new(db, sink)),
        )
    }
    fn usage(id: &str, ram_mb: u64, cpu_pct: f32) -> crate::monitor::SessionUsage {
        crate::monitor::SessionUsage {
            session_id: id.into(),
            ram_mb,
            cpu_pct,
            processes: 1,
        }
    }
    fn limits_pass(
        db: &Arc<crate::db::Db>,
        history: &mut LimitHistory,
        rows: Vec<crate::monitor::SessionUsage>,
        now: u64,
    ) -> Vec<Finding> {
        let interval = history.local_ms.replace(now).map(|start| (start, now));
        let rows = rows
            .into_iter()
            .map(|row| LocalSample { row, interval })
            .collect();
        update_limits(db, Some(rows), None, now).unwrap()
    }
    // S-UB-11
    #[test]
    fn session_limit_warns_only() {
        let db = limit_db();
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1)").unwrap();
        db.conn().execute_batch("UPDATE sessions SET id='11111111-1111-4111-8111-111111111111',host_id='ssh:demo',team_role=NULL,team_lead_id=NULL,ram_limit_mb=1 WHERE id='worker'; UPDATE sessions SET team_ram_limit_mb=NULL WHERE id='lead'").unwrap();
        let before: Vec<String> = crate::db::sessions::list(&db.conn())
            .unwrap()
            .iter()
            .map(|s| serde_json::to_string(s).unwrap())
            .collect();
        struct RecordingRuntime(Arc<Mutex<Vec<&'static str>>>);
        impl crate::sessions::runtime::SessionRuntime for RecordingRuntime {
            fn start(&self, _: &crate::model::Session) -> crate::Result<()> {
                self.0.lock().unwrap().push("start");
                Ok(())
            }
            fn stop(&self, _: &str) -> crate::Result<()> {
                self.0.lock().unwrap().push("stop");
                Ok(())
            }
            fn sleep_if(
                &self,
                _: &str,
                _: &mut dyn FnMut() -> crate::Result<bool>,
            ) -> crate::Result<()> {
                self.0.lock().unwrap().push("sleep");
                Ok(())
            }
            fn forget(&self, _: &str) -> crate::Result<()> {
                self.0.lock().unwrap().push("forget");
                Ok(())
            }
            fn is_running(&self, _: &str) -> bool {
                self.0.lock().unwrap().push("is_running");
                true
            }
        }
        let controls = Arc::new(Mutex::new(vec![]));
        let sink = crate::events::RecordingSink::new();
        let service = limit_service_with_runtime(
            db.clone(),
            sink.clone(),
            Arc::new(RecordingRuntime(controls.clone())),
        );
        let mut sampler = Sampler::new(db.clone());
        sampler.handle.configure(
            Box::new(|_| {
                vec![LocalSample {
                    row: usage("lead", 101, 0.0),
                    interval: None,
                }]
            }),
            Arc::new(move |f| service.notify_limit(f)),
        );
        let requested = controls.clone();
        sampler.read = Arc::new(move |host, allowed| {
            read_scan_via(
                host,
                allowed,
                || Some(vec![]),
                |command, ready| {
                    assert!(ready());
                    requested.lock().unwrap().push("scan");
                    let (_, expected) =
                        super::super::exec::host_argv(host, None, "sh", &["-c", SCAN_SCRIPT, "sh"])
                            .unwrap();
                    if !command
                        .get_args()
                        .eq(expected.iter().map(std::ffi::OsStr::new))
                    {
                        requested
                            .lock()
                            .unwrap()
                            .push("signal/kill/stop/freeze/sleep");
                    }
                    Some(crate::proc::Captured {
                        success: true,
                        stdout: FIXTURE.into(),
                        stderr: String::new(),
                    })
                },
            )
        });
        pass(&mut sampler, 0, true);
        pass(&mut sampler, 20_000, true);
        assert!(
            controls
                .lock()
                .unwrap()
                .iter()
                .all(|op| matches!(*op, "scan" | "is_running")),
            "limits must never request process control"
        );
        assert!(controls.lock().unwrap().contains(&"scan"));
        let mut notified: Vec<_> = sink
            .events()
            .into_iter()
            .filter_map(|e| match e {
                crate::events::CoreEvent::ResourceLimit {
                    session,
                    rule: Rule::SessionRam,
                } => Some(session.id),
                _ => None,
            })
            .collect();
        notified.sort();
        assert_eq!(
            notified,
            [SESSION, "lead"],
            "both local and remote limits must notify once"
        );
        let reports = db.2.lock().unwrap();
        for (host, session) in [("local", "lead"), ("ssh:demo", SESSION)] {
            let findings: Vec<_> = reports[host]
                .1
                .findings
                .iter()
                .filter(|f| f.rule == Rule::SessionRam)
                .collect();
            assert_eq!(findings.len(), 1);
            assert_eq!(findings[0].session_id.as_deref(), Some(session));
        }
        drop(reports);
        let after: Vec<String> = crate::db::sessions::list(&db.conn())
            .unwrap()
            .iter()
            .map(|s| serde_json::to_string(s).unwrap())
            .collect();
        assert_eq!(
            before, after,
            "limits cannot change state or persisted session data"
        );
        let source = include_str!("watchdog.rs")
            .split_once("fn update_limits(")
            .unwrap()
            .1
            .split_once("#[cfg(test)]\nmod tests")
            .unwrap()
            .0;
        let tokens = super::super::gate::tests::rust_tokens(source);
        for banned in [
            "kill",
            "signal",
            "stop",
            "freeze",
            "sleep",
            "watchdog_act",
            "ActionDispatch",
            "SIGNAL_SCRIPT",
            "run_capture",
        ] {
            assert!(!tokens.contains(&banned));
        }
    }
    // S-UB-11
    #[test]
    fn team_limit_sums_lead_and_workers() {
        let db = limit_db();
        db.conn()
            .execute(
                "UPDATE sessions SET team_cpu_limit_pct=70 WHERE id='lead'",
                [],
            )
            .unwrap();
        let mut history = LimitHistory::default();
        let notes = limits_pass(
            &db,
            &mut history,
            vec![usage("lead", 80, 40.0), usage("worker", 80, 40.0)],
            0,
        );
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].rule, Rule::TeamRam);
        assert_eq!(notes[0].session_id.as_deref(), Some("lead"));
        for t in [20_000, 40_000, 60_000] {
            let notes = limits_pass(
                &db,
                &mut history,
                vec![usage("lead", 80, 40.0), usage("worker", 80, 40.0)],
                t,
            );
            assert_eq!(notes.len(), usize::from(t == 60_000));
            if t == 60_000 {
                assert_eq!(notes[0].rule, Rule::TeamCpu);
            }
        }
    }
    // S-UB-11
    #[test]
    fn cpu_limit_uses_60s_average() {
        let db = limit_db();
        let mut h = LimitHistory::default();
        for t in [0, 10_000, 30_000, 50_000] {
            assert!(limits_pass(&db, &mut h, vec![usage("lead", 0, 100.0)], t).is_empty());
        }
        // Weighted mean: 50 seconds at 100%, ten at zero = 83.33%.
        let n = limits_pass(&db, &mut h, vec![usage("lead", 0, 0.0)], 60_000);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].rule, Rule::SessionCpu);
        for t in [80_000, 100_000, 120_000] {
            limits_pass(&db, &mut h, vec![usage("lead", 0, 0.0)], t);
        }
        assert!(db.2.lock().unwrap()["local"].1.findings.is_empty());
    }
    // S-UB-11
    #[test]
    fn zero_is_off() {
        let db = limit_db();
        let sink = crate::events::RecordingSink::new();
        let service = limit_service(db.clone(), sink.clone());
        let configured = crate::model::SessionLimits {
            ram_mb: Some(1024),
            cpu_pct: Some(75),
        };
        service
            .session_set_limits("lead".into(), configured.clone())
            .unwrap();
        service
            .team_set_limits("lead".into(), configured.clone())
            .unwrap();
        let reloaded = limit_service(db.clone(), sink.clone()).get("lead").unwrap();
        assert_eq!(reloaded.limits, Some(configured.clone()));
        assert_eq!(reloaded.team_limits, Some(configured));
        let zero = crate::model::SessionLimits {
            ram_mb: Some(0),
            cpu_pct: Some(0),
        };
        service
            .session_set_limits("lead".into(), zero.clone())
            .unwrap();
        let saved = service.team_set_limits("lead".into(), zero).unwrap();
        assert_eq!(saved.limits, Some(crate::model::SessionLimits::default()));
        assert_eq!(
            saved.team_limits,
            Some(crate::model::SessionLimits::default())
        );
        assert!(service
            .team_set_limits("worker".into(), crate::model::SessionLimits::default())
            .is_err());
        assert!(service
            .session_set_limits("missing".into(), crate::model::SessionLimits::default())
            .is_err());
        assert_eq!(sink.events().len(), 4);
        assert_eq!(service.get("lead").unwrap(), saved);
        let mut h = LimitHistory::default();
        for t in (0..=100_000).step_by(20_000) {
            assert!(limits_pass(&db, &mut h, vec![usage("lead", u64::MAX, 999.0)], t).is_empty());
        }
    }
    // S-UB-11
    #[test]
    fn one_notification_per_crossing() {
        let db = limit_db();
        let sink = crate::events::RecordingSink::new();
        let service = limit_service(db.clone(), sink.clone());
        let mut h = LimitHistory::default();
        for (t, ram, count) in [
            (0, 101, 1),
            (1, 102, 0),
            (2, 100, 0),
            (3, 101, 0),
            (4, 99, 0),
            (5, 101, 1),
        ] {
            let notes = limits_pass(&db, &mut h, vec![usage("lead", ram, 0.0)], t);
            assert_eq!(notes.len(), count);
            for f in &notes {
                service.notify_limit(f);
            }
        }
        // Unknown usage is not proof that it fell below the limit.
        limits_pass(&db, &mut h, vec![], 6);
        assert!(limits_pass(&db, &mut h, vec![usage("lead", 101, 0.0)], 7).is_empty());
        assert_eq!(
            sink.events()
                .iter()
                .filter(|e| matches!(e, crate::events::CoreEvent::ResourceLimit { .. }))
                .count(),
            2
        );
    }
    // S-UB-11
    #[test]
    fn local_and_remote_usage_sources() {
        let db = remote_limit_db();
        let sink = crate::events::RecordingSink::new();
        let service = limit_service(db.clone(), sink.clone());
        let sampler = Sampler::new(db.clone());
        sampler.handle.configure(
            Box::new(|_| vec![]),
            Arc::new(move |f| service.notify_limit(f)),
        );
        const LOCAL: &str = "22222222-2222-4222-8222-222222222222";
        db.conn().execute_batch("UPDATE sessions SET id='22222222-2222-4222-8222-222222222222',state='working',ram_limit_mb=100 WHERE id='worker'").unwrap();
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(|_, _| {
            // The fixture's owned worker is deliberately below the limit.
            let mut parsed = parse_scan(FIXTURE).unwrap();
            parsed
                .procs
                .iter_mut()
                .filter(|p| p.pid == 11)
                .for_each(|p| p.rss_mb = 40);
            let mut outside = proc(90, 1);
            outside.rss_mb = 999;
            let mut foreign = proc(31, 30);
            foreign.rss_mb = 999;
            parsed.procs.extend([outside, proc(30, 1), foreign]);
            parsed.servers.push((30, LOCAL.into()));
            Some(parsed)
        });
        collect(&db, &host, &read, &db.2, &|_| true, || 0);
        let raw = vec![(
            LOCAL.into(),
            crate::proc::JobUsage {
                ram_bytes: 101 * 1024 * 1024,
                cpu_100ns: 0,
                processes: 1,
                pids: vec![],
            },
        )];
        let mut rows = crate::monitor::by_session(crate::monitor::session_usage(
            &mut Default::default(),
            Instant::now(),
            1,
            raw,
            &[],
        ));
        rows.push(usage(SESSION, 999, 0.0)); // Wrong Windows source lies above the remote limit.
        let n = limits_pass(&db, &mut LimitHistory::default(), rows, 0);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].session_id.as_deref(), Some(LOCAL));
        assert_eq!(n[0].rule, Rule::SessionRam);
        let reports = db.2.lock().unwrap();
        assert!(reports["ssh:demo"].1.owner.contains(&(11, SESSION.into())));
        assert!(!reports["ssh:demo"]
            .1
            .owner
            .iter()
            .any(|(pid, _)| [90, 31].contains(pid)));
        drop(reports);
        let previous_events = sink.events().len();
        // Next scan: only the remote session's own tree crosses its limit.
        remote_scan(&db, 20_000, 101, 0);
        limits_pass(
            &db,
            &mut LimitHistory::default(),
            vec![usage(LOCAL, 99, 0.0)],
            20_000,
        );
        let events = sink.events();
        let notified: Vec<_> = events
            .iter()
            .skip(previous_events)
            .filter_map(|e| match e {
                crate::events::CoreEvent::ResourceLimit {
                    session,
                    rule: Rule::SessionRam,
                } => Some(session.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(notified, [SESSION], "owned remote usage must be evaluated");
        let reports = db.2.lock().unwrap();
        let findings: Vec<_> = reports["ssh:demo"]
            .1
            .findings
            .iter()
            .filter(|f| f.rule == Rule::SessionRam)
            .collect();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].session_id.as_deref(), Some(SESSION));
    }
    fn remote_limit_db() -> Arc<crate::db::Db> {
        let db = limit_db();
        db.conn().execute_batch("UPDATE sessions SET team_role=NULL,team_lead_id=NULL,state='exited' WHERE id='worker'").unwrap();
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1); UPDATE sessions SET id='11111111-1111-4111-8111-111111111111',host_id='ssh:demo',team_role=NULL,team_ram_limit_mb=NULL WHERE id='lead'; UPDATE sessions SET state='exited' WHERE id='worker'").unwrap();
        db
    }
    fn remote_scan(db: &Arc<crate::db::Db>, ms: u64, ram: u64, ticks: u64) {
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(move |_, _| {
            let mut p = proc(11, 10);
            p.rss_mb = ram;
            let mut s = scan(vec![proc(10, 1), p]);
            s.cpu_ticks.insert((11, 42), ticks);
            Some(s)
        });
        collect(db, &host, &read, &db.2, &|_| true, || ms);
    }

    // S-UB-10
    #[test]
    fn vanished_frozen_pid_clears_flag() {
        let db = remote_limit_db();
        let service = limit_service(db.clone(), crate::events::RecordingSink::new());
        remote_scan(&db, 0, 1, 0);
        service.watchdog_frozen_changed("ssh:demo", SESSION, &[11], true);
        assert_eq!(service.get(SESSION).unwrap().watchdog_frozen, Some(true));
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(|_, _| Some(scan(vec![proc(10, 1)])));
        collect(&db, &host, &read, &db.2, &|_| true, || 1_000);
        assert_eq!(
            service.get(SESSION).unwrap().watchdog_frozen,
            None,
            "the latest scan must drop the vanished frozen PID"
        );
    }
    // S-UB-11
    #[test]
    fn missing_remote_tree_preserves_crossing() {
        let db = remote_limit_db();
        let notices = Arc::new(Mutex::new(vec![]));
        let emitted = notices.clone();
        let notify: Notifier = Arc::new(move |f| emitted.lock().unwrap().push(f.clone()));
        db.2.lock().unwrap().notify = Some(Arc::downgrade(&notify));
        let mut h = LimitHistory::default();
        remote_scan(&db, 0, 101, 0);
        limits_pass(&db, &mut h, vec![], 0);
        assert_eq!(notices.lock().unwrap().len(), 1);
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(|_, _| Some(scan(vec![proc(99, 1)])));
        collect(&db, &host, &read, &db.2, &|_| true, || 20_000);
        limits_pass(&db, &mut h, vec![], 20_000);
        remote_scan(&db, 40_000, 101, 0);
        assert!(
            limits_pass(&db, &mut h, vec![], 40_000).is_empty(),
            "missing tree must not re-arm"
        );
        assert_eq!(
            notices.lock().unwrap().len(),
            1,
            "missing tree must preserve the crossing across scan publication"
        );
    }
    // S-UB-11
    #[test]
    fn busy_local_job_preserves_crossing() {
        let db = limit_db();
        let mut h = LimitHistory::default();
        limits_pass(&db, &mut h, vec![usage("lead", 101, 0.0)], 0);
        let raw = vec![(
            "lead:shell".into(),
            crate::proc::JobUsage {
                ram_bytes: 1024 * 1024,
                ..Default::default()
            },
        )];
        let partial = local_limit_usage(
            &mut Default::default(),
            Instant::now(),
            Instant::now(),
            1,
            raw,
            &["lead".into()],
        );
        assert!(
            partial.is_empty(),
            "a readable shell does not make a busy chat job known"
        );
        update_limits(&db, Some(partial), None, 20_000).unwrap();
        assert!(
            limits_pass(&db, &mut h, vec![usage("lead", 101, 0.0)], 40_000).is_empty(),
            "partial local usage must not re-arm"
        );
    }
    // S-UB-11
    #[cfg(windows)]
    #[test]
    fn incomplete_live_job_ram_preserves_crossing() {
        let (_dir, mut root, job, child) = crate::proc::tests::held_tree();
        let mut repeated = vec![];
        for case in 0..3 {
            let db = limit_db();
            let mut history = LimitHistory::default();
            assert_eq!(
                limits_pass(&db, &mut history, vec![usage("lead", 101, 0.0)], 0).len(),
                1
            );
            // Real live job accounting, with failed/empty PID enumeration or failed working-set reads.
            let reading = job.usage_with_ram(
                |_| {
                    if case == 0 {
                        vec![]
                    } else {
                        vec![root.id(), child]
                    }
                },
                |_, pid| {
                    if case == 2 && pid == root.id() {
                        Some(1024 * 1024)
                    } else {
                        None
                    }
                },
            );
            let (raw, unknown) = match reading {
                Some(row) => (vec![("lead".into(), row)], vec![]),
                None => (vec![], vec!["lead".into()]),
            };
            let epoch = Instant::now();
            let rows = local_limit_usage(&mut Default::default(), epoch, epoch, 1, raw, &unknown);
            update_limits(&db, Some(rows), None, 20_000).unwrap();
            repeated
                .push(limits_pass(&db, &mut history, vec![usage("lead", 102, 0.0)], 40_000).len());
            // Only a complete below-limit sample may re-arm.
            limits_pass(&db, &mut history, vec![usage("lead", 99, 0.0)], 60_000);
            assert_eq!(
                limits_pass(&db, &mut history, vec![usage("lead", 103, 0.0)], 80_000).len(),
                1
            );
        }
        drop(job);
        let _ = root.wait();
        assert_eq!(
            repeated,
            [0, 0, 0],
            "incomplete RAM must not re-arm a live job crossing"
        );
    }
    // S-UB-11
    #[test]
    fn scan_publication_keeps_limit_findings() {
        let db = remote_limit_db();
        let sampler = Sampler::new(db.clone());
        let mut h = LimitHistory::default();
        remote_scan(&db, 0, 101, 0);
        limits_pass(&db, &mut h, vec![], 0);
        remote_scan(&db, 20_000, 102, 0);
        assert!(
            sampler
                .report("ssh:demo")
                .findings
                .iter()
                .any(|f| f.rule == Rule::SessionRam),
            "published scan must include its limit finding"
        );
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(|_, _| None);
        collect(&db, &host, &read, &db.2, &|_| true, || 40_000);
        let failed = sampler.report("ssh:demo");
        assert!(!failed.ok);
        assert!(failed.findings.is_empty());
    }
    // S-UB-11
    #[test]
    fn remote_cpu_consumes_real_intervals_once() {
        let db = remote_limit_db();
        let mut h = LimitHistory::default();
        remote_scan(&db, 0, 0, 0);
        // 20 s idle, 20 s at 100%, 20 s idle: only 33.33%, below 50%.
        for (ms, ticks) in [(20_000, 0), (40_000, 2000), (60_000, 2000)] {
            remote_scan(&db, ms, 0, ticks);
            for offset in [0, 5_000, 10_000, 15_000] {
                assert!(
                    limits_pass(&db, &mut h, vec![], ms + offset).is_empty(),
                    "a cached report is not a new CPU interval"
                );
            }
        }
        remote_scan(&db, 80_000, 0, 4000);
        limits_pass(&db, &mut h, vec![], 80_000);
        let reports = db.2.lock().unwrap();
        let notes = &reports["ssh:demo"].1.findings;
        assert_eq!(
            notes.iter().filter(|f| f.rule == Rule::SessionCpu).count(),
            1,
            "60 s weighted average is now 66.67%"
        );
    }
    // S-UB-11
    #[test]
    fn remote_cpu_requires_contiguous_measured_data() {
        let db = remote_limit_db();
        // A first scan has no delta even when the lifetime total is large.
        remote_scan(&db, 0, 0, 900_000);
        for (ms, ticks) in [(20_000, 902_000), (40_000, 904_000)] {
            remote_scan(&db, ms, 0, ticks);
            assert!(!db.2.lock().unwrap()["ssh:demo"]
                .1
                .findings
                .iter()
                .any(|f| f.rule == Rule::SessionCpu));
        }
        // A missing delta (counter reset) breaks continuity; it is never an idle interval.
        remote_scan(&db, 60_000, 0, 0);
        for (ms, ticks) in [(80_000, 2000), (100_000, 4000)] {
            remote_scan(&db, ms, 0, ticks);
            assert!(!db.2.lock().unwrap()["ssh:demo"]
                .1
                .findings
                .iter()
                .any(|f| f.rule == Rule::SessionCpu));
        }
        remote_scan(&db, 120_000, 0, 6000);
        assert!(
            db.2.lock().unwrap()["ssh:demo"]
                .1
                .findings
                .iter()
                .any(|f| f.rule == Rule::SessionCpu),
            "only 60 contiguous seconds of actual deltas establish CPU usage"
        );
        // A scan gap beyond the bounded scan period discards the old window.
        remote_scan(&db, 180_001, 0, 12_000);
        assert!(!db.2.lock().unwrap()["ssh:demo"]
            .1
            .findings
            .iter()
            .any(|f| f.rule == Rule::SessionCpu));
    }

    // S-UB-11
    #[test]
    fn sampler_callbacks_can_read_report() {
        let db = limit_db();
        let mut sampler = Sampler::new(db.clone());
        let reader = sampler.handle.clone();
        let notifier = sampler.handle.clone();
        let seen = Arc::new(Mutex::new(0));
        let notified = seen.clone();
        sampler.handle.configure(
            Box::new(move |_| {
                assert!(
                    reader.db.2.try_lock().is_ok(),
                    "sampling must run outside the report cache lock"
                );
                reader.report("local");
                vec![LocalSample {
                    row: usage("lead", 101, 0.0),
                    interval: None,
                }]
            }),
            Arc::new(move |_| {
                assert!(
                    notifier.db.2.try_lock().is_ok(),
                    "notification must run outside the report cache lock"
                );
                assert!(notifier
                    .report("local")
                    .findings
                    .iter()
                    .any(|f| f.rule == Rule::SessionRam));
                *notified.lock().unwrap() += 1;
            }),
        );
        pass(&mut sampler, 0, false);
        assert_eq!(*seen.lock().unwrap(), 1);
    }
    const FIXTURE: &str = concat!(
        "@@clock\n100\n",
        include_str!("../../../../fixtures/protocol/ubuntu/ps-2204.txt")
    );
    const SESSION: &str = "11111111-1111-4111-8111-111111111111";
    // S-UB-9
    #[test]
    fn cpu_recent_load_crosses_after_120s_and_stopped_load_resets() {
        let mut h = History::default();
        for t in (0..=140_000).step_by(20_000) {
            let mut text = FIXTURE.to_owned();
            text = text.replace("11 10 420 0 0", &format!("11 10 420 {} 0", t * 400 / 1000));
            let r = h.report("demo", parse_scan(&text), &default_rules(), t);
            let cpu: Vec<_> = r
                .findings
                .iter()
                .filter(|f| matches!(f.rule, Rule::CpuPctFor { .. }))
                .collect();
            assert_eq!(cpu.len(), usize::from(t >= 120_000), "CPU delta at {t}");
            if t > 0 {
                assert_eq!(r.procs[1].cpu_pct, 400.0);
            }
        }
        // The lifetime average can remain high, but a stopped load has no
        // additional ticks and must clear the finding on the very next scan.
        for t in (160_000..=300_000).step_by(20_000) {
            let text = FIXTURE.replace("11 10 420 0 0", "11 10 420 56000 0");
            let r = h.report("demo", parse_scan(&text), &default_rules(), t);
            assert_eq!(r.procs[1].cpu_pct, 0.0);
            assert!(r
                .findings
                .iter()
                .all(|f| !matches!(f.rule, Rule::CpuPctFor { .. })));
        }
    }
    // S-UB-9
    #[test]
    fn stopped_cpu_load_does_not_keep_counting() {
        let mut h = History::default();
        for t in (0..=140_000).step_by(20_000) {
            let r = h.report("demo", parse_scan(FIXTURE), &default_rules(), t);
            assert!(
                r.findings
                    .iter()
                    .all(|f| !matches!(f.rule, Rule::CpuPctFor { .. })),
                "stopped load at {t}"
            );
            assert_eq!(r.procs[1].cpu_pct, 0.0);
        }
    }
    // S-UB-9
    #[test]
    fn cmdline_argument_boundaries_have_distinct_fingerprints() {
        // SHA-256 of argv ["tool", "a b", "c"] and ["tool", "a", "b c"],
        // with each argument NUL-terminated (identical display, different bytes).
        let a = "7fc96b2a22e37bd082c9b8b526907a255ab9b3050c323ad93ff193deb1692138";
        let b = "c6ed64da3caef66865e90017f0806155b1c9369518c8756308c7a7245a189809";
        let text = FIXTURE
            .replace(
                "90bf56cdb5a96d1695f576d800f10a07bf9be5c2462196509ec852ef94f0eab8",
                a,
            )
            .replace("demo-task", "tool a b c");
        let left = parse_scan(&text).expect("framed cmdline fingerprints");
        let right = parse_scan(&text.replace(&format!("11 {a}"), &format!("11 {b}"))).unwrap();
        assert_eq!(left.procs[1].args, right.procs[1].args);
        assert_ne!(left.hashes[&11], right.hashes[&11]);
    }
    // S-UB-9
    #[test]
    fn foreign_host_socket_owns_nothing_here() {
        let (sampler, _) = sampler();
        sampler.db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:other','ssh','Other','other',1); INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('demo','Demo','/demo','folder','blue','0')").unwrap();
        sampler.db.conn().execute("INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'demo','ssh:other','Demo','demo','blank','terminal','working','0','0')", [SESSION]).unwrap();
        let host = super::super::HostService::new(sampler.db.clone())
            .get("ssh:demo")
            .unwrap();
        collect(
            &sampler.db,
            &host,
            &sampler.read,
            &sampler.reports,
            &|_| true,
            || 0,
        );
        assert!(sampler.report("ssh:demo").owner.is_empty());
        sampler
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id='ssh:demo' WHERE id=?1",
                [SESSION],
            )
            .unwrap();
        collect(
            &sampler.db,
            &host,
            &sampler.read,
            &sampler.reports,
            &|_| true,
            || 20_000,
        );
        assert_eq!(
            sampler.report("ssh:demo").owner,
            [(11, SESSION.into()), (12, SESSION.into())]
        );
    }
    // S-UB-9
    #[test]
    fn stat_comm_newlines_never_enter_record_framing() {
        assert!(
            !SCAN_SCRIPT.contains("\"S $stat\""),
            "raw comm can contain newline and parentheses"
        );
        assert!(SCAN_SCRIPT.contains("${stat##*) }"));
        for fixture in [
            FIXTURE,
            include_str!("../../../../fixtures/protocol/ubuntu/ps-2404.txt"),
        ] {
            let text = fixture.replace("demo-worker", "demo )?worker");
            let parsed = parse_scan(&text).expect("normalized newline in comm preserves framing");
            assert_eq!(parsed.procs[1].comm, "demo )?worker");
            assert_eq!(parsed.procs[1].start_ticks, 420);
            assert_eq!(parsed.procs[2].comm, "odd )?comm");
        }
    }
    // S-UB-9
    #[test]
    fn reused_pid_inside_scan_is_not_merged() {
        // PID 10 is also the tmux server: its records go, the rest of the scan stays.
        for stat in ["10 1 100 0 0 999", "10 1 100 0 0"] {
            let parsed = parse_scan(&FIXTURE.replace("10 1 100 0 0 100", stat))
                .expect("one bad record must not reject the scan");
            assert_eq!(
                parsed.procs.iter().map(|p| p.pid).collect::<Vec<_>>(),
                [11, 12],
                "a changed or single stat read cannot establish identity"
            );
            assert!(parsed.servers.is_empty() && !parsed.hashes.contains_key(&10));
            assert_eq!(parsed.skipped, 4);
        }
    }
    // S-UB-9
    #[test]
    fn deleted_readded_alias_has_no_old_watchdog_data() {
        let (mut sampler, _) = sampler();
        pass(&mut sampler, 0, true);
        assert!(sampler.report("ssh:demo").ok);
        let hosts = super::super::HostService::new(sampler.db.clone());
        hosts.remove("ssh:demo").unwrap();
        hosts.add_ssh("demo").unwrap();
        assert!(
            !sampler.report("ssh:demo").ok,
            "re-added alias must not inherit its old report"
        );
        assert!(sampler.reports.lock().unwrap().is_empty());
    }
    // S-UB-9
    #[test]
    fn changed_host_discards_cache_and_inflight_scan() {
        let (mut sampler, _) = sampler();
        sampler
            .db
            .conn()
            .execute("UPDATE hosts SET name='demo' WHERE id='ssh:demo'", [])
            .unwrap();
        pass(&mut sampler, 0, true);
        let db = sampler.db.clone();
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let read: ReadScan = Arc::new(move |_, _| {
            let hosts = super::super::HostService::new(db.clone());
            hosts.remove("ssh:demo").unwrap();
            hosts.add_ssh("demo").unwrap();
            parse_scan(FIXTURE)
        });
        collect(&sampler.db, &host, &read, &sampler.reports, &|_| true, || 1);
        assert!(
            !sampler.report("ssh:demo").ok,
            "old scan must not publish after replacement"
        );
        pass(&mut sampler, 20_000, true);
        assert!(sampler.report("ssh:demo").ok);
        super::super::HostService::new(sampler.db.clone())
            .update(
                "ssh:demo",
                super::super::HostPatch {
                    enabled: None,
                    work_root: Some(Some("/new-root".into())),
                },
            )
            .unwrap();
        assert!(!sampler.report("ssh:demo").ok);
        assert!(sampler.reports.lock().unwrap().is_empty());
    }
    // S-UB-9
    #[test]
    fn unreadable_stat_pid_is_skipped_not_fatal() {
        let parsed = fake_scan(
            &[("11", TEST_STAT), ("12", "")],
            &[("ps", "rm -f 'proc tree/12/stat'; printf '11 1 1000 1024 200 demo\n12 1 1000 1024 200 hidden\n'")],
            &[],
        ).expect("unreadable stat must not fail the scan");
        assert_eq!(parsed.procs.len(), 1);
        assert_eq!(parsed.skipped, 1, "unreadable stat must count as skipped");
    }
    const TEST_STAT: &str = "11 (demo) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 420 0\n";
    // S-UB-9
    #[test]
    fn pid_replaced_during_ps_is_dropped() {
        let parsed = fake_scan(
            &[("11", TEST_STAT), ("12", TEST_STAT)],
            &[(
                "ps",
                r#"printf '11 1 1000 1024 200 old\n12 1 1000 1024 200 demo\n'
printf '11 (replacement) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 421 0\n' > 'proc tree/11/stat'"#,
            )],
            &[],
        )
        .expect("the stable PID must keep the scan valid");
        assert_eq!(
            parsed.procs.iter().map(|p| p.pid).collect::<Vec<_>>(),
            [12],
            "discard the ps record when the same PID and PPID have a different start tick"
        );
    }
    // S-UB-9
    #[test]
    fn socket_alias_is_not_mapped() {
        let parsed = fake_scan(
            &[("11", TEST_STAT), ("12", TEST_STAT)],
            &[
                (
                    "ps",
                    "printf '11 1 1000 1024 200 demo\n12 1 1000 1024 200 demo\n'",
                ),
                (
                    "tmux",
                    r#"case "$2" in
  *ac-000*) pid=11; reported=${2%/*}/ac-00000000-0000-4000-8000-000000000001;;
  *) pid=12; reported=$2;;
esac
case "$5" in '#{pid}') echo "$pid";; *) printf '%s %s\n' "$pid" "$reported";; esac"#,
                ),
            ],
            &[
                "ac-00000000-0000-4000-8000-000000000000",
                "ac-00000000-0000-4000-8000-000000000001",
                &format!("ac-{SESSION}"),
            ],
        )
        .expect("socket alias must not fail the scan");
        assert_eq!(
            parsed.servers,
            [
                (11, "00000000-0000-4000-8000-000000000001".into()),
                (12, SESSION.into()),
            ],
            "a server must only map to the probed socket when the identities match"
        );
    }
    // S-UB-9
    #[test]
    fn hung_tmux_socket_does_not_fail_the_scan() {
        let second_session = "22222222-2222-4222-8222-222222222222";
        let over_budget = "ac-33333333-3333-4333-8333-333333333333";
        let (output, elapsed, _) = fake_scan_timed(
            &[("11", TEST_STAT), ("12", TEST_STAT)],
            &[
                (
                    "ps",
                    "printf '11 1 1000 1024 200 demo\n12 1 1000 1024 200 demo\n'",
                ),
                (
                    "tmux",
                    r#"case "$2" in
  *ac-000*) exec sleep 30;;
  *ac-111*) echo '208.19 0' > 'proc tree/uptime'; exit 1;;
  *ac-222*) echo '208.20 0' > 'proc tree/uptime'; pid=11;;
  *ac-333*) pid=12;;
esac
case "$5" in '#{pid}') echo "$pid";; *) printf '%s %s\n' "$pid" "$2";; esac"#,
                ),
            ],
            &[
                "ac-00000000-0000-4000-8000-000000000000",
                &format!("ac-{SESSION}"),
                &format!("ac-{second_session}"),
                over_budget,
            ],
            None,
        );
        // The fake tmux of the hung socket sleeps 30 s, so any time under 15 s proves that the
        // scan's own `timeout 1` cut it. The bound was 5 s; under the parallel lib suite the MSYS
        // forks of the scan took 5.18 s on this machine (the gate of 02/12/2026). The assertion on
        // the parsed servers below still proves that the scan went on past the hung socket.
        assert!(
            elapsed < Duration::from_secs(15),
            "the hung socket exhausted the probe budget: {elapsed:?}"
        );
        let parsed = parse_scan(&output).expect("a hung socket must leave a valid scan");
        assert_eq!(parsed.servers, [(11, second_session.into())]);
    }
    // S-UB-9
    #[cfg(unix)]
    #[test]
    fn socket_dir_with_newline_keeps_session_mapping() {
        let (output, _, _) = fake_scan_timed(
            &[("11", TEST_STAT)],
            &[
                ("ps", "echo '11 1 1000 1024 200 demo'"),
                (
                    "tmux",
                    r#"case "$5" in '#{pid}') echo 11;; *) printf '11 %s\n' "$2";; esac"#,
                ),
            ],
            &[&format!("ac-{SESSION}")],
            Some("tmux dir\nwith newline"),
        );
        let parsed = parse_scan(&output).expect("a newline must leave a valid scan");
        assert_eq!(
            parsed.servers,
            [(11, SESSION.into())],
            "a newline in the socket directory must preserve the session mapping"
        );
    }
    // S-UB-9
    #[test]
    fn huge_args_do_not_overflow_scan_output() {
        let (output, _, _) = fake_scan_timed(
            &[("11", TEST_STAT)],
            &[(
                "ps",
                r#"args=x
while [ "${#args}" -lt 16384 ]; do args=$args$args; done
echo "11 1 1000 1024 200 $args""#,
            )],
            &[],
            None,
        );
        assert!(
            output.len() < 2048,
            "a single long args field produced {} bytes of stdout",
            output.len()
        );
        let parsed = parse_scan(&output).expect("bounded output must still parse");
        assert_eq!(parsed.procs[0].args.len(), 200);
    }
    // S-UB-9
    #[test]
    fn stale_tmux_socket_is_skipped() {
        let parsed = fake_scan(
            &[("11", TEST_STAT)],
            &[
                ("ps", "echo '11 1 1000 1024 200 demo'"),
                (
                    "tmux",
                    "case \"$2\" in *ac-000*) exit 1;; *) printf '11 %s\\n' \"$2\";; esac",
                ),
            ],
            &[
                "ac-00000000-0000-4000-8000-000000000000",
                &format!("ac-{SESSION}"),
            ],
        )
        .expect("stale socket must not fail the scan");
        assert_eq!(parsed.servers, [(11, SESSION.into())]);
    }
    // S-UB-9
    #[test]
    fn thousand_pids_scan_within_budget() {
        let procs: Vec<_> = (10..1010)
            .map(|pid| {
                let parent = if pid == 11 {
                    10
                } else if pid == 12 {
                    11
                } else {
                    1
                };
                (
                    pid.to_string(),
                    TEST_STAT
                        .replace("11 (", &format!("{pid} ("))
                        .replace("S 1 ", &format!("S {parent} ")),
                )
            })
            .collect();
        let refs: Vec<_> = procs
            .iter()
            .map(|(pid, stat)| (pid.as_str(), stat.as_str()))
            .collect();
        let ps = "echo x >> ps-calls; if [ \"$1\" = -p ]; then p=$2; else p=10; fi; while [ \"$p\" -lt 1010 ]; do parent=1; [ \"$p\" = 11 ] && parent=10; [ \"$p\" = 12 ] && parent=11; echo \"$p $parent 1000 1024 200 demo\"; [ \"$1\" = -p ] && break; p=$((p + 1)); done";
        let hash = format!(
            "echo x >> hash-calls; printf '%s  %s\n' '{}' \"$1\"",
            "ab".repeat(32)
        );
        let (output, elapsed, dir) = fake_scan_timed(
            &refs,
            &[
                ("ps", ps),
                ("tmux", "printf '10 %s\\n' \"$2\""),
                ("sha256sum", &hash),
            ],
            &[&format!("ac-{SESSION}")],
            None,
        );
        let parsed = parse_scan(&output).unwrap();
        let calls = |name| {
            std::fs::read_to_string(dir.path().join(name))
                .unwrap()
                .lines()
                .count()
        };
        assert_eq!(calls("ps-calls"), 1, "one ps snapshot per scan");
        assert_eq!(calls("hash-calls"), 2, "hash both owned non-server PIDs");
        // ponytail: the call counts above are the regression guard; wall time under Git sh on a loaded
        // Windows test machine is ~3-6 s, so only the real scan deadline is asserted here.
        assert!(
            elapsed < SCAN_TIMEOUT,
            "1000 PID scan exceeded the scan deadline: {elapsed:?}"
        );
        assert_eq!(parsed.procs.len(), 1000);
        assert_eq!(parsed.hashes.keys().copied().collect::<Vec<_>>(), [11, 12]);
    }
    // S-UB-9
    #[test]
    fn deep_reversed_tree_is_found_in_bounded_passes() {
        let scan = scan_reversed_tree(50);
        assert_eq!(
            scan.hashes.keys().copied().collect::<Vec<_>>(),
            (11..=60).collect::<Vec<_>>()
        );
    }
    // S-UB-9
    #[test]
    fn deep_tree_stops_at_pass_ceiling() {
        let scan = scan_reversed_tree(65);
        assert_eq!(
            scan.procs.len(),
            66,
            "retain process samples beyond the ceiling"
        );
        assert_eq!(
            scan.hashes.len(),
            64,
            "stop expanding the reversed tree after 64 passes"
        );
    }
    fn scan_reversed_tree(depth: u32) -> Scan {
        use std::fmt::Write;

        let mut ps = String::new();
        let mut procs = Vec::new();
        for pid in (10..=10 + depth).rev() {
            let ppid = if pid == 10 { 1 } else { pid - 1 };
            writeln!(ps, "echo '{pid} {ppid} 1000 1024 200 demo'").unwrap();
            procs.push((
                pid.to_string(),
                TEST_STAT
                    .replace("11 (", &format!("{pid} ("))
                    .replace("S 1 ", &format!("S {ppid} ")),
            ));
        }
        let refs: Vec<_> = procs
            .iter()
            .map(|(pid, stat)| (pid.as_str(), stat.as_str()))
            .collect();
        fake_scan(
            &refs,
            &[
                ("ps", &ps),
                ("tmux", "printf '10 %s\\n' \"$2\""),
                ("sha256sum", &format!("echo '{}  file'", "ab".repeat(32))),
            ],
            &[&format!("ac-{SESSION}")],
        )
        .expect("the reversed tree must produce a valid scan")
    }
    // S-UB-9
    #[test]
    fn clock_ticks_come_from_getconf() {
        let mut history = History::default();
        for (time, ticks) in [(0, 12), (1000, 262)] {
            let stat = TEST_STAT.replace("0 12 3 ", &format!("0 {ticks} 3 "));
            let scan = fake_scan(
                &[("11", &stat)],
                &[
                    ("ps", "echo '11 1 1000 1024 200 demo'"),
                    ("getconf", "echo '201.68 0' > 'proc tree/uptime'; echo 250"),
                ],
                &[],
            );
            let report = history.report("demo", scan, &[], time);
            assert_eq!(
                report.procs[0].cpu_pct,
                if time == 0 { 0.0 } else { 100.0 },
                "CPU must use getconf CLK_TCK=250"
            );
        }
    }
    // S-UB-9
    #[test]
    fn real_scan_script_normalizes_stat_comm() {
        let parsed = fake_scan(
            &[(
                "11",
                "11 (odd )\n\t(comm) S 10 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 420 0\n",
            )],
            &[("ps", "printf '11 10 1000 1024 200 demo\n'")],
            &[],
        )
        .expect("real script framing");
        assert_eq!(parsed.procs.len(), 1);
        assert_eq!(parsed.procs[0].start_ticks, 420);
        assert_eq!(parsed.procs[0].comm, "odd )??(comm");
    }
    // S-UB-9
    #[test]
    fn reused_tmux_server_pid_drops_only_that_pid() {
        let parsed = fake_scan(
            &[
                ("11", "11 (demo) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 420 0\n"),
                ("12", "12 (tmux) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 500 0\n"),
            ],
            &[
                (
                    "ps",
                    "case \"$2\" in 11) echo '11 1 1000 1024 200 demo';; 12) echo '12 1 1000 1024 200 tmux';; *) printf '11 1 1000 1024 200 demo\n12 1 1000 1024 200 tmux\n';; esac",
                ),
                // Replace the PID after the post-ps stat read so the final read must reject it.
                (
                    "sh",
                    r#"prefix='read() {
  command read "$@"
  result=$?
  case "${line-}" in "12 (tmux)"*)
    if [ "$result" = 0 ]; then
      if [ -f seen-12 ]; then
        printf "%s\n" "12 (tmux) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 501 0" > "proc tree/12/stat"
      else
        : > seen-12
      fi
    fi
  ;; esac
  return "$result"
}
'
exec /bin/sh -c "$prefix$2" "$3" "$4""#,
                ),
                ("tmux", "printf '12 %s\\n' \"$2\""),
            ],
            &[&format!("ac-{SESSION}")],
        )
        .expect("one reused PID must not invalidate the scan");
        assert_eq!(parsed.procs.iter().map(|p| p.pid).collect::<Vec<_>>(), [11]);
        assert!(parsed.servers.is_empty());
    }
    // S-UB-9
    #[test]
    fn stable_pid_read_late_in_slow_scan_is_kept() {
        // The one ps snapshot supplies elapsed time even when stat is read later.
        let parsed = fake_scan(
            &[(
                "11",
                "11 (demo) S 1 0 0 0 0 0 0 0 0 0 12 3 0 0 0 0 0 0 420 0\n",
            )],
            &[(
                "ps",
                "[ \"$1\" = -eo ] || exit 1; echo '11 1 1000 1024 200 demo'",
            )],
            &[],
        )
        .expect("a stable PID read late must be kept");
        assert_eq!(parsed.procs.len(), 1);
        assert_eq!(parsed.procs[0].elapsed_s, 200);
    }
    // S-UB-9
    #[test]
    fn old_scan_write_and_host_replace_are_atomic() {
        let (sampler, _) = sampler();
        let db = sampler.db.clone();
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let mut replacer = None;
        let mut deleted_during_write = false;
        collect(
            &db,
            &host,
            &sampler.read,
            &sampler.reports,
            &|_| true,
            || {
                // The old scan has passed its checks and is about to write its report.
                let other = db.clone();
                replacer = Some(std::thread::spawn(move || {
                    let hosts = super::super::HostService::new(other);
                    hosts.remove("ssh:demo").unwrap();
                    hosts.add_ssh("demo").unwrap();
                }));
                std::thread::sleep(Duration::from_millis(300));
                deleted_during_write = super::super::HostService::new(db.clone())
                    .get("ssh:demo")
                    .is_err();
                0
            },
        );
        replacer.unwrap().join().unwrap();
        assert!(
            !deleted_during_write,
            "host row changed while an old scan held the report cache"
        );
        assert!(
            !sampler.report("ssh:demo").ok,
            "old scan data on re-added alias"
        );
        assert!(sampler.reports.lock().unwrap().is_empty());
    }
    /// Runs the real `SCAN_SCRIPT` on a fake proc tree: `procs` are (pid, stat), `bins` are fake
    /// commands first on PATH (`id` prints 1000), `sockets` are tmux socket names in tmux-1000.
    fn fake_scan(procs: &[(&str, &str)], bins: &[(&str, &str)], sockets: &[&str]) -> Option<Scan> {
        parse_scan(&fake_scan_timed(procs, bins, sockets, None).0)
    }
    fn fake_scan_timed(
        procs: &[(&str, &str)],
        bins: &[(&str, &str)],
        sockets: &[&str],
        socket_dir: Option<&str>,
    ) -> (String, Duration, crate::testing::TestDir) {
        let dir = crate::testing::temp_dir();
        let root = dir.path().join("proc tree");
        for (pid, stat) in procs {
            fake_proc(&root, pid, stat, b"demo\0");
        }
        std::fs::write(root.join("uptime"), "204.20 0\n").unwrap();
        let bin = fake_bins(
            dir.path(),
            [("id", "echo 1000"), ("getconf", "echo 100")]
                .into_iter()
                .chain(bins.iter().copied()),
        );
        let socket_root = dir.path().join(socket_dir.unwrap_or(""));
        let tmux = socket_root.join("tmux-1000");
        std::fs::create_dir_all(&tmux).unwrap();
        for name in sockets {
            let path = tmux.join(name);
            // msys reports a system-attribute file with this header as a socket.
            #[cfg(windows)]
            {
                use std::io::Write;
                use std::os::windows::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .attributes(0x4)
                    .open(&path)
                    .unwrap()
                    .write_all(b"!<socket >1 s 00000000-00000000-00000000-00000000")
                    .unwrap();
            }
            #[cfg(unix)]
            std::os::unix::net::UnixListener::bind(&path).unwrap();
        }
        let started = Instant::now();
        let output = super::super::conversation::tests::run_sh(
            dir.path(),
            r#"if command -v cygpath >/dev/null 2>&1; then FAKE_BIN=$(cygpath -u "$FAKE_BIN"); PROC_ROOT=$(cygpath -u "$PROC_ROOT"); TMUX_TMPDIR=$(cygpath -u "$TMUX_TMPDIR"); fi
PATH="$FAKE_BIN:$PATH"; export PATH TMUX_TMPDIR; sh -c "$SCAN" sh "$PROC_ROOT""#,
            &[
                ("FAKE_BIN", bin.to_str().unwrap()),
                ("PROC_ROOT", root.to_str().unwrap()),
                ("SCAN", SCAN_SCRIPT),
                ("TMUX_TMPDIR", socket_root.to_str().unwrap()),
            ],
        );
        let elapsed = started.elapsed();
        assert!(
            output.status.success(),
            "local script failed: {}",
            output.status
        );
        (
            String::from_utf8_lossy(&output.stdout).into_owned(),
            elapsed,
            dir,
        )
    }

    fn fake_proc(
        root: &std::path::Path,
        pid: &str,
        stat: &str,
        cmdline: &[u8],
    ) -> std::path::PathBuf {
        let path = root.join(pid);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("stat"), stat).unwrap();
        std::fs::write(path.join("cmdline"), cmdline).unwrap();
        path
    }

    fn fake_bins<'a>(
        root: &std::path::Path,
        commands: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> std::path::PathBuf {
        let bin = root.join("bin");
        std::fs::create_dir(&bin).unwrap();
        for (name, body) in commands {
            let path = bin.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        bin
    }
    fn proc(pid: u32, ppid: u32) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            uid: 1000,
            start_ticks: 42,
            rss_mb: 1,
            cpu_pct: 0.0,
            elapsed_s: 200,
            comm: "demo".into(),
            args: String::new(),
            fingerprint: None,
        }
    }
    fn scan(procs: Vec<ProcInfo>) -> Scan {
        Scan {
            clock_ticks: Some(100),
            missing_timeout: false,
            cpu_ticks: procs
                .iter()
                .map(|p| ((p.pid, p.start_ticks), p.cpu_pct as u64))
                .collect(),
            procs,
            servers: vec![(10, SESSION.into())],
            hashes: BTreeMap::new(),
            skipped: 0,
        }
    }

    fn sampler() -> (Sampler, Arc<std::sync::atomic::AtomicUsize>) {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1)").unwrap();
        let mut sampler = Sampler::new(db);
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        sampler.read = Arc::new(move |_, allowed| {
            assert!(allowed());
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            parse_scan(FIXTURE)
        });
        (sampler, calls)
    }
    fn pass(sampler: &mut Sampler, ms: u64, watched: bool) {
        sampler.tick(
            sampler.epoch + Duration::from_millis(ms),
            Arc::new(move |_| watched),
        );
        for job in std::mem::take(&mut sampler.jobs).into_values() {
            job.join().unwrap();
        }
    }

    // S-UB-9
    #[test]
    fn parse_ps_fixture() {
        for text in [
            FIXTURE,
            include_str!("../../../../fixtures/protocol/ubuntu/ps-2404.txt"),
        ] {
            let parsed = parse_scan(text).expect("complete synthetic ps scan");
            assert_eq!(parsed.procs.len(), 3);
            assert_eq!(parsed.procs[1].start_ticks, 420);
            assert_eq!(parsed.procs[1].rss_mb, 7000);
            assert_eq!(parsed.servers, [(10, SESSION.into())]);
        }
        // Parenthesized comm can contain spaces and closing parentheses.
        let odd = FIXTURE.replace("demo-worker", "demo ) worker");
        assert_eq!(parse_scan(&odd).unwrap().procs[1].start_ticks, 420);
        // Linux comm may start with whitespace or be empty. Column padding must
        // not prevent a complete read-only scan of those processes.
        for comm in [" demo ) worker", "", "   "] {
            let text = FIXTURE.replace("demo-worker", comm);
            let parsed = parse_scan(&text).expect("valid comm must not invalidate the scan");
            assert_eq!(parsed.procs[1].comm, comm);
            assert_eq!(parsed.procs[1].start_ticks, 420);
            assert!(parsed.hashes[&11] == parse_scan(FIXTURE).unwrap().hashes[&11]);
        }
        for text in [
            "",
            "@@ps\n@@stat\n@@servers\n",
            "@@ps\nbad\n@@stat\n@@servers\n@@end\n",
        ] {
            assert!(parse_scan(text).is_none());
        }
        let no_hash = FIXTURE
            .lines()
            .filter(|line| {
                !line.contains("90bf56cdb5a96d1695f576d800f10a07bf9be5c2462196509ec852ef94f0eab8")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let parsed = parse_scan(&no_hash).expect("fingerprints are optional");
        assert_eq!(parsed.procs.len(), 3);
        assert_eq!(parsed.skipped, 0);
        assert!(parsed.hashes.is_empty());
        assert_eq!(parsed.servers, [(10, SESSION.into())]);
        for clock in ["", "0", "bad", "-1", "+100"] {
            let text = FIXTURE.replacen("@@clock\n100\n", &format!("@@clock\n{clock}\n"), 1);
            let mut history = History::default();
            for now in [0, 1000] {
                assert!(history.report("demo", parse_scan(&text), &[], now).ok);
                assert!(
                    history.measured.is_empty(),
                    "invalid CLK_TCK must leave CPU unknown"
                );
            }
        }
        assert!(parse_scan(include_str!(
            "../../../../fixtures/protocol/ubuntu/ps-2204.txt"
        ))
        .unwrap()
        .clock_ticks
        .is_none());
    }
    // S-UB-9
    #[test]
    fn scan_script_constant_read_only() {
        assert!(SCAN_SCRIPT.contains("ps -eo pid=,ppid=,uid=,rss=,etimes=,args="));
        assert!(SCAN_SCRIPT.contains("${1:-/proc}") && SCAN_SCRIPT.contains("@@end"));
        assert!(SCAN_SCRIPT.contains("##*) }") && SCAN_SCRIPT.contains("exit"));
        // Races with disappearing proc entries or sockets can discard stderr.
        let script = SCAN_SCRIPT.replace(" 2>/dev/null", "");
        for token in ["\\", "sudo", "kill ", "pkill", "rm ", "tee ", "eval", ">"] {
            assert!(!script.contains(token), "unsafe scan token");
        }
    }
    // S-UB-9
    #[test]
    fn rule_ram_6gb() {
        let mut p = proc(11, 10);
        let mut h = History::default();
        for (mb, count) in [(6143, 0), (6144, 1), (6145, 1), (1, 0)] {
            p.rss_mb = mb;
            let r = h.report("demo", Some(scan(vec![p.clone()])), &default_rules(), 0);
            assert_eq!(r.findings.len(), count);
            if count == 1 {
                assert_eq!(r.findings[0].session_id.as_deref(), Some(SESSION));
            }
        }
    }
    // S-UB-9
    #[test]
    fn rule_cpu_350_for_120s() {
        let mut p = proc(11, 10);
        let mut h = History::default();
        for t in (0..=120_000).step_by(20_000) {
            p.cpu_pct = (t * 350 / 1000) as f32;
            let r = h.report("demo", Some(scan(vec![p.clone()])), &default_rules(), t);
            assert_eq!(r.findings.len(), usize::from(t == 120_000));
            if t == 120_000 {
                assert_eq!(r.findings[0].first_seen_ms, 0);
            }
        }
        p.cpu_pct += 6980.0;
        assert!(h
            .report(
                "demo",
                Some(scan(vec![p.clone()])),
                &default_rules(),
                140_000
            )
            .findings
            .is_empty());
        p.cpu_pct += 7000.0;
        assert!(h
            .report(
                "demo",
                Some(scan(vec![p.clone()])),
                &default_rules(),
                160_000
            )
            .findings
            .is_empty());
        // A missing scan, gap, or reused PID breaks continuity.
        h.report("demo", None, &default_rules(), 180_000);
        assert!(h
            .report(
                "demo",
                Some(scan(vec![p.clone()])),
                &default_rules(),
                300_000
            )
            .findings
            .is_empty());
        p.start_ticks += 1;
        assert!(h
            .report(
                "demo",
                Some(scan(vec![p.clone()])),
                &default_rules(),
                320_000
            )
            .findings
            .is_empty());
        assert!(h
            .report("demo", Some(scan(vec![p])), &default_rules(), 500_000)
            .findings
            .is_empty());
    }
    // S-UB-9
    #[test]
    fn rule_compiler_count() {
        let mut h = History::default();
        for n in [6, 7] {
            let procs = (0..n)
                .map(|i| {
                    let mut p = proc(20 + i, 10);
                    p.comm = "rustc".into();
                    p
                })
                .collect();
            let r = h.report("demo", Some(scan(procs)), &default_rules(), 0);
            assert_eq!(r.findings.len(), usize::from(n > 6));
        }
    }
    // S-UB-9
    #[test]
    fn compiler_counts_are_per_name() {
        let procs = (0..12)
            .map(|i| {
                let mut p = proc(20 + i, 10);
                p.comm = if i < 6 { "rustc" } else { "clang" }.into();
                p
            })
            .collect();
        assert!(History::default()
            .report("demo", Some(scan(procs)), &default_rules(), 0)
            .findings
            .is_empty());
    }
    // S-UB-9
    #[test]
    fn process_maps_to_session_by_tmux_socket() {
        assert_eq!(
            owner_of(
                &[proc(12, 11), proc(10, 1), proc(11, 10)],
                &[(10, SESSION.into())]
            ),
            [(12, SESSION.into()), (11, SESSION.into())]
        );
    }
    // S-UB-9
    #[test]
    fn outside_app_when_no_session() {
        assert!(owner_of(
            &[proc(1, 1), proc(4, 5), proc(5, 4), proc(8, 99)],
            &[(10, SESSION.into())]
        )
        .is_empty());
    }
    // S-UB-9
    #[test]
    fn watchdog_never_acts_by_itself() {
        assert!(
            scan_commands_allowed(SCAN_SCRIPT),
            "scan command outside read-only allowlist"
        );
        for command in [
            "kill 11",
            "tmux kill-server",
            "tmux -S x send-keys x",
            "rm x",
            "cat /proc/1/stat; kill 1",
        ] {
            assert!(!scan_commands_allowed(&format!("{SCAN_SCRIPT}\n{command}")));
        }
        let source = include_str!("watchdog.rs");
        let scan = source
            .split_once("fn read_scan(")
            .unwrap()
            .1
            .split_once("fn settings(")
            .unwrap()
            .0;
        let sampler = source
            .split_once("impl Sampler {")
            .unwrap()
            .1
            .split_once("impl crate::Core {")
            .unwrap()
            .0;
        for path in [scan, sampler] {
            let tokens = super::super::gate::tests::rust_tokens(path);
            for banned in [
                "kill",
                "signal",
                "stop",
                "watchdog_act",
                "ActionDispatch",
                "SIGNAL_SCRIPT",
                "run_capture",
                "run_capture_with_code",
                "run_capture_guarded",
            ] {
                assert!(!tokens.contains(&banned));
            }
        }
        let compact: String = scan.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("HostGate::global().run_if"));
    }
    // Deliberately exact command forms: shell arguments and substitutions are
    // executable syntax too. An unreviewed form must fail closed.
    fn scan_commands_allowed(script: &str) -> bool {
        let allowed = [
            "export LC_ALL=C",
            "proc_root=\"${1:-/proc}\"",
            "clock_ticks=$(getconf CLK_TCK) || clock_ticks=",
            "read_uptime() {",
            "read -r uptime rest < \"$proc_root/uptime\" || return 1",
            "seconds=${uptime%%.*}",
            "fraction=${uptime#*.}",
            "case \"$seconds\" in ''|*[!0-9]*) return 1 ;; esac",
            "case \"$fraction\" in [0-9][0-9]) ;; *) return 1 ;; esac",
            "uptime=$((seconds * 100 + 1$fraction - 100))",
            "newline='",
            "# Snapshot field 22 with shell builtins before ps can observe a reused PID.",
            "start_snapshot=' '",
            "for stat_path in \"$proc_root\"/[0-9]*/stat; do",
            "[ -r \"$stat_path\" ] && read_stat \"$stat_path\" 2>/dev/null || continue",
            "pid_path=${stat_path%/stat}",
            "pid=${pid_path##*/}",
            "case \"$pid:$1\" in *[!0-9:]*|*:) continue ;; esac",
            "start_snapshot=\"$start_snapshot$pid:$1 \"",
            "rows=$({ ps -eo pid=,ppid=,uid=,rss=,etimes=,args= || { echo; echo @@ps_failed; }; } | cut -c1-1024) || exit 1",
            "case \"$newline$rows\" in *\"$newline@@ps_failed\") exit 1 ;; esac",
            "uid=$(id -u) || exit 1",
            "timeout_bin=$(command -v timeout) || timeout_bin=",
            "probe_start=",
            "hex='[0-9a-fA-F]'",
            "hex4=$hex$hex$hex$hex",
            "servers=",
            "server_pids=' '",
            "candidates=",
            "set --",
            "for socket in \"${TMUX_TMPDIR:-/tmp}/tmux-$uid\"/ac-*; do",
            "[ -S \"$socket\" ] || continue",
            "[ -L \"$socket\" ] && continue",
            "name=${socket##*/}",
            "case \"$name\" in ac-$hex4$hex4-$hex4-$hex4-$hex4-$hex4$hex4$hex4) ;; *) continue ;; esac",
            "read_uptime || break",
            "probe_start=${probe_start:-$uptime}",
            "[ \"$((uptime - probe_start))\" -lt 400 ] || break",
            "if [ -n \"$timeout_bin\" ]; then",
            "out=$(\"$timeout_bin\" 1 tmux -S \"$socket\" display-message -p '#{pid} #{socket_path}' && printf .) || continue",
            "else",
            "out=$(tmux -S \"$socket\" display-message -p '#{pid} #{socket_path}' && printf .) || continue",
            "out=${out%\"$newline\".}",
            "server_pid=${out%% *}",
            "reported_socket=${out#* }",
            "case \"$server_pid\" in ''|0|*[!0-9]*) continue ;; esac",
            "[ \"$reported_socket\" != \"$out\" ] && [ -S \"$reported_socket\" ] || continue",
            "set -- \"$@\" \"$socket\" \"$reported_socket\"",
            "candidates=\"$candidates",
            "# A failed batch may omit rows, so discard the mappings rather than misalign the pairs.",
            "if [ \"$#\" -gt 0 ] && socket_ids=$(stat -c %d:%i -- \"$@\" 2>/dev/null); then",
            "set -- $socket_ids",
            "while read -r server_pid name; do",
            "[ -n \"$server_pid\" ] || continue",
            "[ \"$#\" -ge 2 ] || break",
            "if [ \"$1\" = \"$2\" ]; then",
            "servers=\"$servers",
            "$server_pid $name\"",
            "server_pids=\"$server_pids$server_pid \"",
            "shift 2",
            "done <<AC_WATCHDOG_CANDIDATES",
            "$candidates",
            "AC_WATCHDOG_CANDIDATES",
            "done",
            "owned=$server_pids",
            "changed=1",
            "passes=0",
            "# ponytail: cap reversed trees at 64 passes; deeper descendants may lack fingerprints.",
            "while [ \"$changed\" = 1 ] && [ \"$passes\" -lt 64 ]; do",
            "passes=$((passes + 1))",
            "changed=0",
            "while read -r pid ppid rest; do",
            "case \"$pid:$ppid\" in *[!0-9:]*|:*|*:) continue ;; esac",
            "case \"$owned\" in *\" $pid \"*) continue ;; esac",
            "case \"$owned\" in *\" $ppid \"*) owned=\"$owned$pid \"; changed=1 ;; esac",
            "done <<AC_WATCHDOG_TREE",
            "$rows",
            "AC_WATCHDOG_TREE",
            "read_stat() {",
            "stat=",
            "separator=",
            "while IFS= read -r line || [ -n \"$line\" ]; do",
            "stat=\"$stat$separator$line\"",
            "separator='",
            "'",
            "done < \"$1\"",
            "[ -n \"$stat\" ]",
            "}",
            "tab='\t'",
            "records=$(printf '%s",
            "' \"$rows\" | while read -r pid ppid uid rss elapsed args; do",
            "[ -n \"$pid\" ] || exit 1",
            "case \"$pid\" in *[!0-9]*) continue ;; esac",
            "printf 'P %s\t%s\t%s\t%s\t%s\t' \"$pid\" \"$ppid\" \"$uid\" \"$rss\" \"$elapsed\"",
            "if [ ! -r \"$proc_root/$pid/stat\" ] || ! read_stat \"$proc_root/$pid/stat\"; then",
            "echo",
            "continue",
            "fi",
            "fields=${stat##*) }",
            "if [ \"$fields\" = \"$stat\" ]; then echo; continue; fi",
            "comm=${stat%)*}",
            "comm=${comm#*(}",
            "while :; do",
            "case \"$comm\" in",
            "*\"$newline\"*) comm=\"${comm%%\"$newline\"*}?${comm#*\"$newline\"}\" ;;",
            "*\"$tab\"*) comm=\"${comm%%\"$tab\"*}?${comm#*\"$tab\"}\" ;;",
            "*) break ;;",
            "esac",
            "done",
            "printf '%s\t%s",
            "' \"$comm\" \"$args\"",
            "set -- $fields",
            "[ \"$#\" -ge 20 ] || continue",
            "stat_ppid=$2",
            "shift 11",
            "utime=$1",
            "stime=$2",
            "shift 8",
            "start=$1",
            "[ \"$stat_ppid\" = \"$ppid\" ] || continue",
            "case \"$stat_ppid:$start:$utime:$stime\" in *[!0-9:]*) continue ;; esac",
            "case \"$elapsed\" in ''|*[!0-9]*) continue ;; esac",
            "case \"$start_snapshot\" in *\" $pid:$start \"*) ;; *) continue ;; esac",
            "fingerprint=",
            "case \"$server_pids\" in *\" $pid \"*) ;; *)",
            "case \"$owned\" in *\" $pid \"*)",
            "fingerprint=$(sha256sum \"$proc_root/$pid/cmdline\") || continue",
            "fingerprint=${fingerprint%% *}",
            ";; esac",
            ";; esac",
            "read_stat \"$proc_root/$pid/stat\" || continue",
            "[ \"$fields\" != \"$stat\" ] || continue",
            "shift 19",
            "end_start=$1",
            "[ \"$start\" = \"$end_start\" ] || continue",
            "printf '%s",
            "' \"S $pid $stat_ppid $start $utime $stime $end_start\"",
            "if [ -n \"$fingerprint\" ]; then printf '%s",
            "' \"C $pid $fingerprint\"; fi",
            "done) || exit 1",
            "echo @@clock",
            "printf '%s",
            "' \"$clock_ticks\"",
            "echo @@ps",
            "' \"$records\" | sed -n 's/^P //p' || exit 1",
            "echo @@stat",
            "' \"$records\" | sed -n 's/^S //p' || exit 1",
            "echo @@cmdline",
            "' \"$records\" | sed -n 's/^C //p' || exit 1",
            "echo @@servers",
            "while IFS= read -r server; do",
            "[ -n \"$server\" ] || continue",
            "case \"$records\" in *\"",
            "S ${server%% *} \"*) printf '%s",
            "' \"$server\" ;; esac",
            "done <<AC_WATCHDOG_SERVERS",
            "$servers",
            "AC_WATCHDOG_SERVERS",
            "[ -n \"$timeout_bin\" ] || echo '@@warn no_timeout'",
            "echo @@end",
        ];
        script.lines().all(|line| allowed.contains(&line.trim()))
    }
    // S-UB-9
    #[test]
    fn missing_timeout_bin_warns_once() {
        let (sampler, _) = sampler();
        let hosts = super::super::HostService::new(sampler.db.clone());
        let first = hosts.get("ssh:demo").unwrap();
        hosts.add_ssh("other").unwrap();
        let second = hosts.get("ssh:other").unwrap();
        let stdout = FIXTURE.replace("@@end", "@@warn no_timeout\n@@end");
        let read: ReadScan = Arc::new(move |_, _| parse_scan(&stdout));
        let logs = super::super::gate::log_capture::capture(|| {
            for (now, host) in [(0, &first), (1, &first), (2, &second), (3, &first)] {
                sampler.reports.lock().unwrap().invalidate(&host.id);
                collect(
                    &sampler.db,
                    host,
                    &read,
                    &sampler.reports,
                    &|_| true,
                    || now,
                );
                let report = sampler.report(&host.id);
                assert!(report.ok);
                assert_eq!(report.skipped, 0, "the warning is not a skipped server");
            }
        });
        let warned_hosts: Vec<_> = logs
            .iter()
            .map(|log| log.fields["host_id"].as_str())
            .collect();
        assert_eq!(warned_hosts, ["ssh:demo", "ssh:other"]);
    }
    // S-UB-9
    #[test]
    fn cmdline_never_logged_or_stored() {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1)").unwrap();
        let host = super::super::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let changes = || {
            db.conn()
                .query_row("SELECT total_changes()", [], |r| r.get::<_, u64>(0))
                .unwrap()
        };
        let before = changes();
        let marker = "private-demo-token".repeat(30);
        let text = FIXTURE.replace("demo-task", &marker).replace(
            "90bf56cdb5a96d1695f576d800f10a07bf9be5c2462196509ec852ef94f0eab8",
            &"ab".repeat(32),
        );
        assert!(parse_scan(&text).is_some(), "sensitive fixture must parse");
        let read: ReadScan = Arc::new(move |host, allowed| {
            read_scan_via(
                host,
                allowed,
                || panic!("SSH must not read WSL"),
                |_, ready| {
                    assert!(ready());
                    Some(crate::proc::Captured {
                        success: true,
                        stdout: text.clone(),
                        stderr: String::new(),
                    })
                },
            )
        });
        let reports = Mutex::new(Reports::default());
        let logs = super::super::gate::log_capture::capture(|| {
            collect(&db, &host, &read, &reports, &|_| true, || 0)
        });
        assert!(logs.is_empty());
        assert!(before == changes(), "the scan must not write database rows");
        let entries = reports.lock().unwrap();
        let (history, report) = &entries["ssh:demo"];
        assert!(report.ok);
        assert_eq!(report.procs[1].args.chars().count(), 200);
        assert_ne!(
            history.hashes[&11],
            parse_scan(FIXTURE).unwrap().hashes[&11]
        );
        let prefix = "é".repeat(200);
        let a = parse_scan(&FIXTURE.replace("demo-task", &format!("{prefix}a"))).unwrap();
        let b = parse_scan(
            &FIXTURE.replace("demo-task", &format!("{prefix}b")).replace(
                "90bf56cdb5a96d1695f576d800f10a07bf9be5c2462196509ec852ef94f0eab8",
                &"cd".repeat(32),
            ),
        )
        .unwrap();
        assert!(a.procs[1].args == b.procs[1].args);
        assert_eq!(a.procs[1].args.chars().count(), 200);
        assert_ne!(a.hashes[&11], b.hashes[&11]);
    }
    // S-UB-9
    #[test]
    fn failed_scan_is_unknown_not_clean() {
        assert!(
            !History::default()
                .report("demo", None, &default_rules(), 0)
                .ok
        );
        let host = crate::model::Host {
            id: "wsl:demo".into(),
            kind: crate::model::HostKind::Wsl,
            name: "Demo".into(),
            distro: Some("ac-test-demo".into()),
            target: None,
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: None,
            enabled: true,
        };
        assert!(read_scan_via(
            &host,
            &|| true,
            || Some(vec![]),
            |_, ready| {
                assert!(!ready());
                None
            }
        )
        .is_none());
        assert!(read_scan_via(
            &host,
            &|| false,
            || Some(vec!["ac-test-demo".into()]),
            |_, ready| {
                assert!(!ready());
                None
            }
        )
        .is_none());
        for (success, stdout) in [(false, FIXTURE), (true, "@@ps")] {
            assert!(read_scan_via(
                &host,
                &|| true,
                || Some(vec!["ac-test-demo".into()]),
                |_, ready| {
                    assert!(ready());
                    Some(crate::proc::Captured {
                        success,
                        stdout: stdout.into(),
                        stderr: String::new(),
                    })
                }
            )
            .is_none());
        }
    }
    // S-UB-9
    #[test]
    fn scan_cadence_watched_or_running() {
        let mut cadence = Cadence::default();
        let mut calls = 0;
        for (t, watched, running) in [
            (0, false, false),
            (1, true, false),
            (19_999, true, false),
            (20_001, false, true),
            (40_001, false, true),
            (60_001, false, false),
        ] {
            cadence.run("demo", t, watched, running, false, || calls += 1);
        }
        assert_eq!(calls, 3);
        let (mut sampler, calls) = sampler();
        pass(&mut sampler, 0, false);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        pass(&mut sampler, 1, true);
        pass(&mut sampler, 19_999, true);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        sampler.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('demo','Demo','/demo','folder','blue','0'); INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES ('demo-session','demo','ssh:demo','Demo','demo','blank','terminal','working','0','0')").unwrap();
        pass(&mut sampler, 20_001, false);
        pass(&mut sampler, 40_001, false);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        sampler
            .db
            .conn()
            .execute("UPDATE sessions SET state='exited'", [])
            .unwrap();
        pass(&mut sampler, 60_001, false);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert!(!sampler.report("ssh:demo").ok);
    }
    // S-UB-9
    #[test]
    fn host_switched_off_not_scanned() {
        let mut cadence = Cadence::default();
        cadence.run("demo", 0, true, true, true, || {
            panic!("disabled host scanned")
        });
        let mut called = false;
        cadence.run("demo", 1, true, false, false, || called = true);
        assert!(called);
        let (mut sampler, calls) = sampler();
        let mut block = crate::settings_blocks::HostsOpsSettings::default();
        block.watchdog.off_hosts.push("ssh:demo".into());
        sampler
            .db
            .conn()
            .execute(
                "INSERT INTO settings(key,value_json) VALUES ('hosts_ops',?1)",
                [serde_json::to_string(&block).unwrap()],
            )
            .unwrap();
        pass(&mut sampler, 0, true);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(!sampler.report("ssh:demo").ok);
        block.watchdog.off_hosts.clear();
        sampler
            .db
            .conn()
            .execute(
                "UPDATE settings SET value_json=?1 WHERE key='hosts_ops'",
                [serde_json::to_string(&block).unwrap()],
            )
            .unwrap();
        pass(&mut sampler, 1, true);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(sampler.report("ssh:demo").ok);
    }
}
