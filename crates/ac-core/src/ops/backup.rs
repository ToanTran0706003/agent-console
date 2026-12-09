//! Work backups and the backup-before rule.
use super::{JobControl, OpJob, OpKind, OpsRunner, OpsService};
use crate::{
    db::Db,
    hosts::{
        gate::{ops_log, Priority},
        HostService,
    },
    model::{Host, HostKind},
    CoreError, Result,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackupKind {
    Work,
    Distro,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackupReason {
    Manual,
    BeforeStop,
    BeforeReboot,
    BeforeCleanup,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackupNeed {
    None,
    Offered,
    Required,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorktreeBackup {
    pub path: String,
    pub session_id: Option<String>,
    #[ts(type = "number")]
    pub patch_bytes: u64,
    pub untracked_files: u32,
    pub skipped_files: Vec<String>,
    pub bundle_commits: u32,
    #[serde(default)]
    pub status_skipped: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Backup {
    pub id: String,
    pub host_id: Option<String>,
    pub host_name: String,
    pub kind: BackupKind,
    pub reason: BackupReason,
    pub path: String,
    #[ts(type = "number")]
    pub bytes: u64,
    pub complete: bool,
    pub created_at: String,
    pub worktrees: Vec<WorktreeBackup>,
}

// No backslashes: host_argv deliberately refuses them for SSH's POSIX login shell.
// assumption until M14-T01: GNU tar and Git bundle's stdout support on the Ubuntu host.
pub const WORK_BACKUP_SCRIPT: &str = r#"export LC_ALL=C
export GIT_OPTIONAL_LOCKS=0
case "$1" in
status)
    config=$(git -C "$2" config --show-scope --get-regexp '^(filter[.].*|core[.]fsmonitor)$'); code=$?
    case "$code" in
        0)
            unsafe=$(printf '%s' "$config" | awk '$1 != "global" && $1 != "system" { print "unsafe"; exit }') || exit 97
            if [ -n "$unsafe" ]; then echo @@skipped; echo @@end; exit 0; fi
            ;;
        1) ;;
        *) exit 97 ;;
    esac
    status=$(git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null status --porcelain) || exit 97
    if [ -z "$status" ]; then count=0; else count=$(printf '%s' "$status" | awk 'END { print NR }'); fi
    if git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --verify -q HEAD > /dev/null; then
        ahead=$(git -C "$2" -c core.fsmonitor=false rev-list --count HEAD --not --remotes) || exit 97
    else
        ahead=0
    fi
    echo "@@uncommitted $count"; echo "@@ahead $ahead"; echo @@end
    ;;
patch)
    if git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --verify -q HEAD > /dev/null; then
        git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null diff --binary --no-ext-diff --no-textconv HEAD
    else
        git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null diff --binary --no-ext-diff --no-textconv --cached
    fi
    ;;
skipped|untracked)
    cd -- "$2" || exit 97
    git -c core.fsmonitor=false ls-files -o --exclude-standard -z > /dev/null || exit 97
    if [ "$1" = skipped ]; then
        { git -c core.fsmonitor=false ls-files -o --exclude-standard -z || printf '%s' /dev/null/ac-backup-error; } | xargs -0 -r sh -c '
            limit=$1; shift
            for f do
                if [ -d "$f" ]; then find "./$f" -maxdepth 0 -print0 || exit 97; continue; fi
                bytes=$(stat -c %s -- "$f") || exit 97
                if [ "$bytes" -gt "$limit" ]; then find "./$f" -maxdepth 0 -print0 || exit 97; fi
            done' sh "$3"
    else
        { git -c core.fsmonitor=false ls-files -o --exclude-standard -z || printf '%s' /dev/null/ac-backup-error; } | xargs -0 -r sh -c '
            limit=$1; shift
            for f do
                [ -d "$f" ] && continue
                bytes=$(stat -c %s -- "$f") || { printf "%s" /dev/null/ac-backup-error; exit 97; }
                if [ "$bytes" -le "$limit" ]; then find "./$f" -maxdepth 0 -print0 || { printf "%s" /dev/null/ac-backup-error; exit 97; }; fi
            done' sh "$3" | tar --no-recursion --null -T - -cf -
    fi
    ;;
bundle)
    if git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --verify -q HEAD > /dev/null; then
        ahead=$(git -C "$2" -c core.fsmonitor=false rev-list --count HEAD --not --remotes) || exit 97
        if [ "$ahead" -ne 0 ]; then
            branch=$(git -C "$2" symbolic-ref -q HEAD); code=$?
            case "$code" in
                0) git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null bundle create - HEAD "$branch" --not --remotes ;;
                1) git -C "$2" -c core.fsmonitor=false -c core.hooksPath=/dev/null bundle create - HEAD --not --remotes ;;
                *) exit 97 ;;
            esac
        fi
    fi
    ;;
*) exit 2 ;;
esac
"#;
const CAP: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILE: &str = "104857600";
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(super) struct BackupContext {
    cap: u64,
    #[cfg(test)]
    after_commit: Option<super::JobHandle>,
}
impl Default for BackupContext {
    fn default() -> Self {
        Self {
            cap: CAP,
            #[cfg(test)]
            after_commit: None,
        }
    }
}

#[cfg(test)]
type SweepRemover = fn(&Path) -> std::io::Result<()>;
#[cfg(test)]
thread_local! {
    static SWEEP_REMOVER: std::cell::Cell<Option<SweepRemover>> = const { std::cell::Cell::new(None) };
}

pub fn backup_need(action: OpKind, host: &Host, dirty_worktrees: usize) -> BackupNeed {
    if dirty_worktrees > 0
        && matches!(host.kind, HostKind::Wsl | HostKind::Ssh)
        && matches!(
            action,
            OpKind::DistroStop | OpKind::Cleanup | OpKind::Reboot
        )
    {
        BackupNeed::Offered
    } else {
        BackupNeed::None
    }
}

// Used by the stop/cleanup tasks that follow this one.
#[allow(dead_code)]
pub(crate) fn require_backup(
    db: &Db,
    host_id: &str,
    need: BackupNeed,
    backup_id: Option<&str>,
    now: SystemTime,
) -> Result<()> {
    let Some(id) = backup_id else {
        return if need == BackupNeed::Required {
            Err(CoreError::Conflict("backup_required".into()))
        } else {
            Ok(())
        };
    };
    let row = db
        .conn()
        .query_row(
            "SELECT host_id, complete, created_at, manifest FROM backups WHERE id=?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?;
    if let Some((_, _, _, manifest)) = &row {
        let worktrees: Vec<WorktreeBackup> = serde_json::from_str(manifest)
            .map_err(|_| CoreError::Conflict("backup_not_usable".into()))?;
        if worktrees.iter().any(|w| w.status_skipped.is_some()) {
            return Err(CoreError::Conflict("backup_has_skipped".into()));
        }
    }
    let usable = row.is_some_and(|(host, complete, created, _)| {
        host.as_deref() == Some(host_id)
            && complete
            // ponytail: created_at is the start time; a backup taking over ten minutes is not fresh.
            && chrono::DateTime::parse_from_rfc3339(&created)
                .ok()
                .and_then(|t| now.duration_since(SystemTime::from(t)).ok())
                .is_some_and(|age| age <= Duration::from_secs(600))
    });
    if usable {
        Ok(())
    } else {
        Err(CoreError::Conflict("backup_not_usable".into()))
    }
}

fn refused() -> CoreError {
    CoreError::Conflict("backup_path_refused".into())
}

fn inside(root: &Path, path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(refused());
    }
    let root = root.canonicalize().map_err(|_| refused())?;
    let path = path.canonicalize().map_err(|_| refused())?;
    if path == root || !path.starts_with(&root) {
        return Err(refused());
    }
    Ok(path)
}

// Resolve existing ancestors even when the user already removed the recorded folder.
fn canonical_or_missing(path: &Path) -> Result<PathBuf> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => path.canonicalize().map_err(|_| refused()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = path.parent().ok_or_else(refused)?;
            Ok(canonical_or_missing(parent)?.join(path.file_name().ok_or_else(refused)?))
        }
        Err(_) => Err(refused()),
    }
}

fn work_path(root: &Path, path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(refused());
    }
    let root = std::path::absolute(root)?;
    let two_levels = |root: &Path, path: &Path| {
        path.strip_prefix(root).is_ok_and(|relative| {
            relative.components().count() == 2
                && relative
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
        })
    };
    if !two_levels(&root, path) {
        return Err(refused());
    }
    let root = canonical_or_missing(&root)?;
    let path = canonical_or_missing(path)?;
    if !two_levels(&root, &path) {
        return Err(refused());
    }
    Ok(path)
}

pub(crate) fn sweep_incomplete(db: &Db, data_dir: &Path) -> Result<()> {
    sweep_incomplete_with(db, data_dir, |path| {
        #[cfg(test)]
        if let Some(remove) = SWEEP_REMOVER.get() {
            return remove(path);
        }
        if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    })
}

fn sweep_incomplete_with(
    db: &Db,
    data_dir: &Path,
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> Result<()> {
    let clone_root = data_dir.join("backups").join("wsl");
    if std::fs::symlink_metadata(&clone_root).is_ok_and(|m| m.is_dir() && !distro_reparse(&m)) {
        // An unreadable folder skips this sweep, never the row sweep below.
        for entry in std::fs::read_dir(&clone_root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|n| n.starts_with(".clone-") && n.ends_with(".tar"))
                && std::fs::symlink_metadata(entry.path())
                    .is_ok_and(|m| m.is_file() && !distro_reparse(&m))
            {
                let _ = remove(&entry.path());
            }
        }
    }
    let rows = {
        let conn = db.conn();
        let mut stmt = conn.prepare("SELECT id,path,kind FROM backups WHERE complete=0")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };
    for (id, path, kind) in rows {
        let path = Path::new(&path);
        if kind == "distro" {
            // A picked export folder may be outside app data. Remove only the recorded tar,
            // never a folder or a reparse point, and keep the row when removal fails.
            if !path.is_absolute()
                || path.components().any(|c| c == Component::ParentDir)
                || !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("tar"))
            {
                continue;
            }
            match std::fs::symlink_metadata(path) {
                Ok(meta) if !meta.is_file() || distro_reparse(&meta) => continue,
                Ok(_) if remove(path).is_err() => continue,
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => continue,
                _ => {}
            }
        } else if let Ok(path) = work_path(&data_dir.join("backups"), path) {
            if !matches!(super::contains_local_worktree(db, &path), Ok(false)) {
                continue;
            }
            match std::fs::symlink_metadata(&path) {
                Ok(_) if remove(&path).is_err() => continue,
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => continue,
                _ => {}
            }
        }
        db.conn()
            .execute("DELETE FROM backups WHERE id=?1 AND complete=0", [id])?;
    }
    Ok(())
}

fn distro_reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn slug(text: &str, prefix: &str) -> String {
    let safe: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(100)
        .collect();
    format!("{prefix}-{safe}")
}
fn available(parent: &Path, name: &str) -> PathBuf {
    let mut path = parent.join(name);
    let mut suffix = 2;
    while path.exists() {
        path = parent.join(format!("{name}-{suffix}"));
        suffix += 1;
    }
    path
}
#[derive(Default)]
struct Status {
    uncommitted: u32,
    ahead: u32,
    skipped: bool,
}
fn read_status(runner: &dyn OpsRunner, host: &Host, path: &str) -> Result<Status> {
    let out = runner.remote(
        host,
        Priority::User,
        WORK_BACKUP_SCRIPT,
        &["status", path, MAX_FILE],
        TIMEOUT,
    )?;
    if !out.success {
        return Err(CoreError::Process("op_backup_status_failed".into()));
    }
    let lines: Vec<_> = out.stdout.lines().collect();
    if lines == ["@@skipped", "@@end"] {
        return Ok(Status {
            skipped: true,
            ..Default::default()
        });
    }
    let parsed = (|| {
        if lines.len() != 3 || lines[2] != "@@end" {
            return None;
        }
        Some(Status {
            uncommitted: lines[0].strip_prefix("@@uncommitted ")?.parse().ok()?,
            ahead: lines[1].strip_prefix("@@ahead ")?.parse().ok()?,
            skipped: false,
        })
    })();
    parsed.ok_or_else(|| CoreError::Process("op_backup_status_failed".into()))
}

// Count archive members without loading file contents into memory. GNU long-name/PAX headers
// describe the following member and do not count as an additional untracked file.
fn tar_members(path: &Path) -> Result<u32> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut count = 0u32;
    loop {
        let mut header = [0u8; 512];
        file.read_exact(&mut header)?;
        if header.iter().all(|b| *b == 0) {
            return Ok(count);
        }
        let size = std::str::from_utf8(&header[124..136])
            .ok()
            .and_then(|n| u64::from_str_radix(n.trim_matches(['\0', ' ']), 8).ok())
            .ok_or_else(|| CoreError::Process("op_backup_archive_invalid".into()))?;
        if !matches!(header[156], b'x' | b'g' | b'L' | b'K') {
            count = count
                .checked_add(1)
                .ok_or_else(|| CoreError::Process("op_backup_archive_invalid".into()))?;
        }
        let skip = size.div_ceil(512) * 512;
        if skip > len.saturating_sub(file.stream_position()?) {
            return Err(CoreError::Process("op_backup_archive_invalid".into()));
        }
        file.seek(SeekFrom::Current(skip as i64))?;
    }
}

fn write_worktrees(
    runner: &dyn OpsRunner,
    host: &Host,
    folder: &Path,
    worktrees: Vec<(String, String)>,
    control: &JobControl,
    context: &BackupContext,
) -> Result<(u64, Vec<WorktreeBackup>)> {
    let mut bytes = 0u64;
    let mut streamed = 0u64;
    let mut manifest = Vec::new();
    for (path, session_id) in worktrees {
        if control.cancelled() {
            return Err(CoreError::Process("op_cancelled".into()));
        }
        let status = read_status(runner, host, &path)?;
        let mut entry = WorktreeBackup {
            path: path.clone(),
            session_id: Some(session_id),
            patch_bytes: 0,
            untracked_files: 0,
            skipped_files: vec![],
            bundle_commits: status.ahead,
            status_skipped: status.skipped.then(|| "git_config_unsafe".into()),
        };
        if !status.skipped {
            let dir = available(
                folder,
                &slug(path.rsplit('/').next().unwrap_or("worktree"), "worktree"),
            );
            std::fs::create_dir(&dir)?;
            for (part, name) in [
                ("patch", "changes.patch"),
                ("skipped", "skipped.nul"),
                ("untracked", "untracked.tar"),
                ("bundle", "repo.bundle"),
            ] {
                if control.cancelled() {
                    return Err(CoreError::Process("op_cancelled".into()));
                }
                let (program, args) = crate::hosts::exec::host_argv(
                    host,
                    None,
                    "sh",
                    &["-c", WORK_BACKUP_SCRIPT, "sh", part, &path, MAX_FILE],
                )?;
                let out = dir.join(name);
                // ponytail: streaming parts have no wall-clock timeout. Cancel ends them;
                // a stuck host keeps its operation slot until then.
                let handle = runner.spawn_to_file(&program, &args, &out, context.cap - streamed)?;
                control.set_handle(handle.clone());
                let success = handle.wait().map_err(|err| {
                    if err.to_string() == "op_output_limit" {
                        CoreError::Process("op_backup_too_big".into())
                    } else {
                        CoreError::Process("op_backup_failed".into())
                    }
                })?;
                if !success {
                    return Err(CoreError::Process("op_backup_failed".into()));
                }
                let size = std::fs::metadata(&out)?.len();
                if size > context.cap - streamed {
                    return Err(CoreError::Process("op_backup_too_big".into()));
                }
                streamed += size;
                if part != "skipped" {
                    bytes += size;
                }
                match part {
                    "patch" => entry.patch_bytes = size,
                    "skipped" => {
                        entry.skipped_files = std::fs::read(&out)?
                            .split(|b| *b == 0)
                            .filter(|s| !s.is_empty())
                            .map(|s| {
                                let name = String::from_utf8_lossy(s);
                                name.strip_prefix("./").unwrap_or(&name).to_string()
                            })
                            .collect();
                        std::fs::remove_file(&out)?;
                    }
                    "untracked" => entry.untracked_files = tar_members(&out)?,
                    _ => {}
                }
            }
        }
        manifest.push(entry);
    }
    Ok((bytes, manifest))
}

impl OpsService {
    fn backup_host(&self, id: &str) -> Result<Host> {
        let host = HostService::new(self.sessions.db.clone()).get(id)?;
        if !host.enabled || !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
            return Err(CoreError::Invalid("backup_host_unsupported".into()));
        }
        Ok(host)
    }
    fn backup_worktrees(&self, host: &str) -> Result<Vec<(String, String)>> {
        let mut seen = HashSet::new();
        Ok(self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| s.host_id == host)
            .filter_map(|s| s.worktree.map(|w| (w.path, s.id)))
            .filter(|(p, _)| seen.insert(p.clone()))
            .collect())
    }
    pub fn backup_need(&self, host_id: &str, action: OpKind) -> Result<BackupNeed> {
        let host = HostService::new(self.sessions.db.clone()).get(host_id)?;
        if !host.enabled || !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
            return Ok(BackupNeed::None);
        }
        let mut dirty = 0;
        for (path, _) in self.backup_worktrees(host_id)? {
            if read_status(self.runner.as_ref(), &host, &path)
                .map_or(true, |s| s.skipped || s.ahead > 0 || s.uncommitted > 0)
            {
                dirty += 1;
            }
        }
        Ok(backup_need(action, &host, dirty))
    }
    pub fn backup_create(&self, host_id: &str, reason: BackupReason) -> Result<OpJob> {
        let host = self.backup_host(host_id)?;
        let slot = self.guard(host_id, None, OpKind::Backup)?;
        let worktrees = self.backup_worktrees(host_id)?;
        if worktrees.is_empty() {
            return Err(CoreError::Conflict("backup_nothing_to_save".into()));
        }
        let root = self.data_dir.join("backups");
        std::fs::create_dir_all(&root)?;
        let root = std::path::absolute(root)?;
        let previous: Option<String> = self.sessions.db.conn().query_row(
            "SELECT path FROM backups WHERE host_id=?1 AND kind='work' ORDER BY created_at DESC LIMIT 1",
            [&host.id], |row| row.get(0),
        ).optional()?;
        let parent = previous
            .and_then(|path| Path::new(&path).parent().map(Path::to_path_buf))
            .filter(|parent| parent.parent() == Some(root.as_path()))
            .unwrap_or_else(|| available(&root, &slug(&host.id, "host")));
        std::fs::create_dir_all(&parent)?;
        inside(&root, &parent)?;
        let folder = available(
            &parent,
            &chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string(),
        );
        // Reserve a new folder before owning it; an existing backup must never be cleaned up.
        std::fs::create_dir(&folder)?;
        let id = crate::ids::new_id();
        let reason_json = serde_json::to_value(reason).expect("backup reason serializes");
        let db = self.sessions.db.clone();
        if let Err(error) = db.conn().execute("INSERT INTO backups(id,host_id,host_name,kind,reason,path,created_at) VALUES (?1,?2,?3,'work',?4,?5,?6)",params![id,host.id,host.name,reason_json.as_str().expect("enum string"),folder.to_string_lossy(),chrono::Utc::now().to_rfc3339()]) {
            let _ = std::fs::remove_dir(&folder);
            return Err(error.into());
        }
        let runner = self.runner.clone();
        let context = self.backup_context.clone();
        let cleanup_db = db.clone();
        let cleanup_sessions = self.sessions.clone();
        let cleanup_id = id.clone();
        let cleanup_folder = folder.clone();
        let job_id = id.clone();
        let mut job = self.start_job(
            OpKind::Backup,
            Some(host.id.clone()),
            None,
            slot,
            move |control| {
                let (bytes, manifest) = write_worktrees(
                    runner.as_ref(),
                    &host,
                    &folder,
                    worktrees,
                    &control,
                    &context,
                )?;
                let mut state = control
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if state.cancelled {
                    return Err(CoreError::Process("op_cancelled".into()));
                }
                let updated = db.conn().execute(
                    "UPDATE backups SET bytes=?1,manifest=?2,complete=1 WHERE id=?3 AND complete=0",
                    params![
                        bytes,
                        serde_json::to_string(&manifest).expect("manifest serializes"),
                        job_id
                    ],
                )?;
                if updated != 1 {
                    return Err(CoreError::Process("op_backup_failed".into()));
                }
                // Atomically choose success against cancellation; later presses cannot undo a completed backup.
                state.committed = true;
                state.handle = None;
                drop(state);
                #[cfg(test)]
                if let Some(hook) = &context.after_commit {
                    hook.wait()?;
                }
                Ok(())
            },
            move || {
                let _reservation = cleanup_sessions
                    .worktrees
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if !cleanup_folder.exists()
                    || work_path(&root, &cleanup_folder).is_ok_and(|path| {
                        matches!(
                            super::contains_local_worktree(&cleanup_db, &path),
                            Ok(false)
                        ) && std::fs::remove_dir_all(path).is_ok()
                    })
                {
                    let _ = cleanup_db
                        .conn()
                        .execute("DELETE FROM backups WHERE id=?1", [cleanup_id]);
                }
            },
        );
        job.backup_id = Some(id);
        if let Some(entry) = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(&job.id)
        {
            entry.job.backup_id.clone_from(&job.backup_id);
        }
        Ok(job)
    }
    pub fn backup_list(&self) -> Result<Vec<Backup>> {
        let conn = self.sessions.db.conn();
        let mut stmt = conn.prepare("SELECT id,host_id,host_name,kind,reason,path,bytes,complete,created_at,manifest FROM backups ORDER BY created_at DESC,id DESC")?;
        let mut rows = stmt.query([])?;
        let mut backups = vec![];
        while let Some(r) = rows.next()? {
            let kind: String = r.get(3)?;
            let reason: String = r.get(4)?;
            let manifest: String = r.get(9)?;
            backups.push(Backup {
                id: r.get(0)?,
                host_id: r.get(1)?,
                host_name: r.get(2)?,
                kind: serde_json::from_value(serde_json::Value::String(kind))
                    .map_err(|_| CoreError::Invalid("backup_manifest_invalid".into()))?,
                reason: serde_json::from_value(serde_json::Value::String(reason))
                    .map_err(|_| CoreError::Invalid("backup_manifest_invalid".into()))?,
                path: r.get(5)?,
                bytes: r.get(6)?,
                complete: r.get(7)?,
                created_at: r.get(8)?,
                worktrees: serde_json::from_str(&manifest)
                    .map_err(|_| CoreError::Invalid("backup_manifest_invalid".into()))?,
            });
        }
        Ok(backups)
    }
    pub fn backup_delete(&self, id: &str) -> Result<()> {
        let backup = self
            .backup_list()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or_else(|| CoreError::NotFound("backup_not_found".into()))?;
        let result = (|| {
            if !backup.complete {
                return Err(refused());
            }
            let path = Path::new(&backup.path);
            match backup.kind {
                BackupKind::Work => {
                    let _reservation = self
                        .sessions
                        .worktrees
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let path = work_path(&self.data_dir.join("backups"), path)?;
                    if super::contains_local_worktree(&self.sessions.db, &path)? {
                        return Err(refused());
                    }
                    match std::fs::symlink_metadata(&path) {
                        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(path)?,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        _ => return Err(refused()),
                    }
                }
                BackupKind::Distro => {
                    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
                        return Err(refused());
                    }
                    let metadata = std::fs::symlink_metadata(path).map_err(|_| refused())?;
                    if !metadata.is_file()
                        || distro_reparse(&metadata)
                        || metadata.len() != backup.bytes
                    {
                        return Err(refused());
                    }
                    std::fs::remove_file(path)?;
                }
            }
            self.sessions
                .db
                .conn()
                .execute("DELETE FROM backups WHERE id=?1", [id])?;
            Ok(())
        })();
        ops_log(
            backup.host_id.as_deref().unwrap_or("local"),
            None,
            "backup_delete",
            if result.is_ok() { "done" } else { "refused" },
        );
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        events::NullSink,
        model::HostKind,
        ops::{JobHandle, JobPhase, RecordedCall, RecordingRunner},
    };
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };

    fn setup() -> (
        crate::testing::TestDir,
        crate::Core,
        Arc<RecordingRunner>,
        OpsService,
        Host,
    ) {
        let dir = crate::testing::temp_dir();
        let core = crate::Core::open(dir.path(), Arc::new(NullSink)).unwrap();
        let host = core.hosts.add_ssh("demo").unwrap();
        let runner = Arc::new(RecordingRunner::default());
        let ops = OpsService::new(
            runner.clone(),
            core.sessions.clone(),
            core.team.clone(),
            dir.path().into(),
        );
        (dir, core, runner, ops, host)
    }
    fn worktree(core: &crate::Core, id: &str, path: &str) {
        core.db.conn().execute_batch("INSERT OR IGNORE INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/work','folder','red','now'); INSERT OR IGNORE INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','/repo','main');").unwrap();
        core.db.conn().execute("INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at) VALUES (?1,'r',?2,?1,'main','now')", rusqlite::params![id,path]).unwrap();
        core.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'p',?1,'ssh:demo','Demo','otter','claude','terminal','sleeping','now','now')",[id]).unwrap();
    }
    fn status(runner: &RecordingRunner, text: &str) {
        runner
            .results
            .lock()
            .unwrap()
            .push_back(Ok(crate::proc::Captured {
                success: true,
                stdout: text.into(),
                stderr: String::new(),
            }));
    }
    fn output(runner: &Arc<RecordingRunner>, data: Vec<u8>, fail: bool) {
        let weak = Arc::downgrade(runner);
        runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    let runner = weak.upgrade().unwrap();
                    let calls = runner.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, _, out, cap)) = calls.last() else {
                        panic!("expected stream");
                    };
                    std::fs::write(out, &data)?;
                    if data.len() as u64 > *cap {
                        return Err(CoreError::Process("op_output_limit".into()));
                    }
                    Ok(!fail)
                },
            )));
    }
    fn parts(runner: &Arc<RecordingRunner>) {
        output(runner, b"patch".to_vec(), false);
        output(runner, b"large.bin\0".to_vec(), false);
        output(runner, vec![0; 1024], false);
        output(runner, b"bundle".to_vec(), false);
    }
    fn finished(ops: &OpsService, id: &str) -> OpJob {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let job = ops.ops_jobs().into_iter().find(|j| j.id == id).unwrap();
            if job.phase != JobPhase::Running {
                return job;
            }
            assert!(Instant::now() < end, "job did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn insert(core: &crate::Core, id: &str, path: &Path, complete: bool, created: SystemTime) {
        let created: chrono::DateTime<chrono::Utc> = created.into();
        core.db.conn().execute("INSERT INTO backups(id,host_id,host_name,kind,reason,path,complete,created_at) VALUES (?1,'ssh:demo','demo','work','manual',?2,?3,?4)",rusqlite::params![id,path.to_str().unwrap(),complete,created.to_rfc3339()]).unwrap();
    }
    fn count(core: &crate::Core) -> u32 {
        core.db
            .conn()
            .query_row("SELECT count(*) FROM backups", [], |r| r.get(0))
            .unwrap()
    }

    // S-OPS-6
    #[test]
    fn backup_refused_without_worktrees() {
        let (dir, core, runner, ops, host) = setup();
        assert_eq!(
            ops.backup_create(&host.id, BackupReason::Manual)
                .unwrap_err()
                .to_string(),
            "backup_nothing_to_save"
        );
        assert_eq!(count(&core), 0);
        assert!(ops.ops_jobs().is_empty());
        assert!(runner.calls.lock().unwrap().is_empty());
        assert!(!dir.path().join("backups").exists());
    }

    // S-OPS-6
    #[test]
    fn startup_backup_sweep_keeps_a_shared_worktree_inside_a_backup_folder() {
        let repo = crate::testing::TestRepo::new();
        let (dir, core, _runner, _ops, _host) = setup();
        let backup = dir.path().join("backups/host/incomplete");
        std::fs::create_dir_all(&backup).unwrap();
        let path = super::super::shared_local_worktree_in(&core, &repo, &backup);
        insert(&core, "incomplete", &backup, false, SystemTime::now());
        sweep_incomplete(&core.db, dir.path()).unwrap();
        assert!(path.join(".git").is_file());
        assert_eq!(count(&core), 1);
    }

    #[test]
    fn backup_delete_keeps_a_shared_worktree_inside_a_backup_folder() {
        let repo = crate::testing::TestRepo::new();
        let (dir, core, _runner, ops, _host) = setup();
        let backup = dir.path().join("backups/host/complete");
        std::fs::create_dir_all(&backup).unwrap();
        let path = super::super::shared_local_worktree_in(&core, &repo, &backup);
        insert(&core, "complete", &backup, true, SystemTime::now());
        assert!(ops.backup_delete("complete").is_err());
        assert!(path.join(".git").is_file());
        assert_eq!(count(&core), 1);
    }

    #[test]
    fn startup_sweep_removal_failure_keeps_row_and_opens() {
        let (dir, core, _runner, _ops, _host) = setup();
        let locked = dir.path().join("backups/host/locked");
        let removable = dir.path().join("backups/host/removable");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::create_dir_all(&removable).unwrap();
        insert(&core, "a-locked", &locked, false, SystemTime::now());
        insert(&core, "z-removable", &removable, false, SystemTime::now());
        SWEEP_REMOVER.set(Some(|path| {
            if path.ends_with("locked") {
                Err(std::io::ErrorKind::PermissionDenied.into())
            } else {
                std::fs::remove_dir_all(path)
            }
        }));
        let opened = crate::Core::open(dir.path(), Arc::new(NullSink));
        SWEEP_REMOVER.set(None);
        let opened = opened.expect("removal failure must never block open");
        assert!(locked.exists());
        assert!(!removable.exists());
        assert_eq!(count(&opened), 1);
        assert_eq!(
            opened
                .db
                .conn()
                .query_row("SELECT id FROM backups", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "a-locked"
        );
    }

    // S-OPS-6
    #[test]
    fn nested_repositories_are_skipped() {
        assert!(
            WORK_BACKUP_SCRIPT.contains("[ -d \"$f\" ] && continue"),
            "untracked directories must be excluded"
        );
        let (_dir, core, runner, ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@uncommitted 1\n@@ahead 0\n@@end\n");
        output(&runner, vec![], false);
        output(&runner, b"./nested/\0".to_vec(), false);
        output(&runner, vec![0; 1024], false);
        output(&runner, vec![], false);
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let backup = ops.backup_list().unwrap().remove(0);
        assert_eq!(backup.worktrees[0].skipped_files, ["nested/"]);
        assert_eq!(backup.worktrees[0].untracked_files, 0);
    }

    // S-OPS-6
    #[test]
    fn cancel_before_commit_leaves_nothing() {
        cancel_backup_before_commit(false);
    }

    #[test]
    fn cancelled_backup_keeps_a_shared_worktree_inside_its_folder() {
        cancel_backup_before_commit(true);
    }

    fn cancel_backup_before_commit(with_worktree: bool) {
        let repo = with_worktree.then(crate::testing::TestRepo::new);
        let (_dir, core, runner, ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@uncommitted 1\n@@ahead 1\n@@end\n");
        output(&runner, b"patch".to_vec(), false);
        output(&runner, vec![], false);
        output(&runner, vec![0; 1024], false);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = std::sync::Mutex::new(release_rx);
        let weak = Arc::downgrade(&runner);
        runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    let runner = weak.upgrade().unwrap();
                    let out = {
                        let calls = runner.calls.lock().unwrap();
                        let Some(RecordedCall::Spawn(_, _, out, _)) = calls.last() else {
                            panic!("stream");
                        };
                        out.clone()
                    };
                    std::fs::write(&out, b"bundle")?;
                    ready_tx
                        .send(out.parent().unwrap().parent().unwrap().to_path_buf())
                        .unwrap();
                    release_rx
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    Ok(true)
                },
            )));
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        let folder = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(folder.exists());
        assert!(!ops.backup_list().unwrap()[0].complete);
        let worktree = repo
            .as_ref()
            .map(|repo| super::super::shared_local_worktree_in(&core, repo, &folder));
        ops.ops_job_cancel(&job.id);
        release_tx.send(()).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Cancelled);
        if let Some(path) = worktree {
            assert!(path.join(".git").is_file());
            assert_eq!(count(&core), 1);
        } else {
            assert_eq!(count(&core), 0);
            assert!(!folder.exists());
        }
    }

    // S-OPS-6
    #[test]
    fn cancel_after_commit_keeps_backup() {
        let (_dir, core, runner, mut ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@uncommitted 1\n@@ahead 1\n@@end\n");
        parts(&runner);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = std::sync::Mutex::new(release_rx);
        ops.backup_context.after_commit = Some(JobHandle::from_fns(
            || {},
            move || {
                ready_tx.send(()).unwrap();
                release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                Ok(true)
            },
        ));
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let backup = ops.backup_list().unwrap().remove(0);
        assert!(backup.complete);
        assert_eq!(ops.ops_jobs()[0].phase, JobPhase::Running);
        ops.ops_job_cancel(&job.id);
        release_tx.send(()).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        assert_eq!(count(&core), 1);
        assert!(ops.backup_list().unwrap()[0].complete);
        assert!(Path::new(&backup.path).is_dir());
    }

    // S-OPS-6
    #[test]
    fn backup_parts_per_worktree() {
        let (dir, core, runner, ops, host) = setup();
        for (id, path) in [
            ("a", "/work/a b ' ; $(false)"),
            ("b", "/other/a b ' ; $(false)"),
        ] {
            worktree(&core, id, path);
            status(&runner, "@@uncommitted 2\n@@ahead 3\n@@end\n");
            parts(&runner);
        }
        core.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) SELECT 'duplicate',project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at FROM sessions WHERE id='a'",[]).unwrap();
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let backups = ops.backup_list().unwrap();
        assert_eq!(backups.len(), 1);
        let backup = &backups[0];
        assert_eq!(job.backup_id.as_deref(), Some(backup.id.as_str()));
        assert!(backup.complete);
        assert_eq!(backup.worktrees.len(), 2);
        assert_eq!(backup.bytes, 2 * (5 + 1024 + 6));
        assert!(Path::new(&backup.path)
            .canonicalize()
            .unwrap()
            .starts_with(dir.path().join("backups").canonicalize().unwrap()));
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 10);
        let mut paths = std::collections::HashSet::new();
        for (i, wt) in backup.worktrees.iter().enumerate() {
            let base = i * 5;
            let RecordedCall::Remote(id, priority, script, args, timeout) = &calls[base] else {
                panic!("status must use remote");
            };
            assert_eq!(id, &host.id);
            assert_eq!(*priority, crate::hosts::gate::Priority::User);
            assert!(*timeout <= Duration::from_secs(120));
            assert_eq!(*script, WORK_BACKUP_SCRIPT);
            assert_eq!(
                args,
                &[
                    "status".to_string(),
                    wt.path.clone(),
                    "104857600".to_string()
                ]
            );
            assert!(!WORK_BACKUP_SCRIPT.contains(&wt.path));
            for (j, part) in ["patch", "skipped", "untracked", "bundle"]
                .iter()
                .enumerate()
            {
                let RecordedCall::Spawn(program, args, out, cap) = &calls[base + j + 1] else {
                    panic!("expected stream");
                };
                let expected = crate::hosts::exec::host_argv(
                    &host,
                    None,
                    "sh",
                    &["-c", WORK_BACKUP_SCRIPT, "sh", part, &wt.path, "104857600"],
                )
                .unwrap();
                assert!(
                    program == &expected.0 && args == &expected.1,
                    "stream argv mismatch"
                );
                assert_eq!(out.is_file(), *part != "skipped");
                assert!(out.starts_with(&backup.path));
                assert!(*cap <= 2 * 1024 * 1024 * 1024);
                paths.insert(out.parent().unwrap().to_path_buf());
            }
            assert_eq!(wt.patch_bytes, 5);
            assert_eq!(wt.bundle_commits, 3);
        }
        assert_eq!(paths.len(), 2);
    }
    // S-OPS-6
    #[test]
    fn work_backup_script_constant_read_only() {
        assert_eq!(
            WORK_BACKUP_SCRIPT
                .matches("rev-list --count HEAD --not --remotes")
                .count(),
            2
        );
        assert!(!WORK_BACKUP_SCRIPT.contains("--branches"));
        assert!(WORK_BACKUP_SCRIPT.contains("symbolic-ref -q HEAD"));
        assert!(WORK_BACKUP_SCRIPT.contains("rev-parse --verify -q HEAD"));
        assert!(WORK_BACKUP_SCRIPT.contains("diff --binary --no-ext-diff --no-textconv --cached"));
        let skipped = WORK_BACKUP_SCRIPT
            .split("if [ \"$1\" = skipped ]; then")
            .nth(1)
            .unwrap()
            .split("    else")
            .next()
            .unwrap();
        let untracked = WORK_BACKUP_SCRIPT
            .split("    else\n        { git")
            .nth(1)
            .unwrap();
        assert!(skipped.contains("[ -d \"$f\" ]"));
        assert!(untracked.contains("[ -d \"$f\" ] && continue"));
        assert!(!WORK_BACKUP_SCRIPT.is_empty(), "backup script missing");
        let words: Vec<_> = WORK_BACKUP_SCRIPT
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .collect();
        for forbidden in ["rm", "sudo", "curl", "wget", "ssh", "fetch", "push", "pull"] {
            assert!(!words.contains(&forbidden));
        }
        assert!(
            !WORK_BACKUP_SCRIPT.contains('\\'),
            "SSH refuses backslashes"
        );
        assert!(WORK_BACKUP_SCRIPT.contains("*) exit 2"));
        assert!(WORK_BACKUP_SCRIPT.contains("--null -T - -cf -"));
        assert!(WORK_BACKUP_SCRIPT.contains("--no-ext-diff --no-textconv"));
        assert!(WORK_BACKUP_SCRIPT.contains("^(filter[.].*|core[.]fsmonitor)$"));
        for redirect in WORK_BACKUP_SCRIPT.split('>').skip(1) {
            assert!(redirect.trim_start().starts_with("/dev/null"));
        }
        let shell = std::env::var_os("PATH").and_then(|p| {
            std::env::split_paths(&p)
                .map(|dir| dir.join(if cfg!(windows) { "sh.exe" } else { "sh" }))
                .find(|p| p.is_file())
        });
        if let Some(shell) = shell {
            // A shell on PATH may still be unavailable inside the Windows sandbox
            // (MSYS CreateFileMapping is denied). Keep the textual check in that case.
            let available = super::super::ProcRunner
                .local(
                    &shell,
                    &["-c".into(), "exit 0".into()],
                    Duration::from_secs(5),
                )
                .is_ok_and(|out| out.success);
            if !available {
                return;
            }
            // Explicit local-only exception in the task: the unknown part must exit 2.
            // No host, Git repository or user folder is read by this branch.
            let out = super::super::ProcRunner
                .local(
                    &shell,
                    &[
                        "-c".into(),
                        format!("(\n{WORK_BACKUP_SCRIPT}\n)\ncode=$?; [ \"$code\" = 2 ]").into(),
                        "sh".into(),
                        "unknown".into(),
                        "/unused".into(),
                        "1".into(),
                    ],
                    Duration::from_secs(5),
                )
                .unwrap();
            assert!(out.success, "unknown backup part must exit 2");
        }
    }
    // S-OPS-6
    #[test]
    fn cap_and_big_file_skipped() {
        let (_dir, core, runner, mut ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@uncommitted 1\n@@ahead 0\n@@end\n");
        parts(&runner);
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let backup = ops.backup_list().unwrap().remove(0);
        assert_eq!(backup.worktrees[0].skipped_files, ["large.bin"]);
        ops.backup_context.cap = 32;
        status(&runner, "@@uncommitted 1\n@@ahead 0\n@@end\n");
        let weak = Arc::downgrade(&runner);
        runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    let runner = weak.upgrade().unwrap();
                    let calls = runner.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, _, out, cap)) = calls.last() else {
                        panic!("stream");
                    };
                    assert_eq!(*cap, 32, "backup context cap must reach the runner");
                    std::fs::write(out, vec![0; *cap as usize - 1])?;
                    Ok(true)
                },
            )));
        output(&runner, b"too large\0".to_vec(), false);
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        let failed = finished(&ops, &job.id);
        assert_eq!(failed.phase, JobPhase::Failed);
        assert_eq!(failed.error.as_deref(), Some("op_backup_too_big"));
        assert_eq!(count(&core), 1);
        assert_eq!(ops.backup_list().unwrap()[0].id, backup.id);
        assert_eq!(
            std::fs::read_dir(Path::new(&backup.path).parent().unwrap())
                .unwrap()
                .count(),
            1
        );
    }
    // S-OPS-6
    #[test]
    fn backup_cut_short_never_complete() {
        let (_dir, core, runner, ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@uncommitted 1\n@@ahead 0\n@@end\n");
        output(&runner, b"partial".to_vec(), true);
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Failed);
        assert_eq!(count(&core), 0);
        let partial = match &runner.calls.lock().unwrap()[1] {
            RecordedCall::Spawn(_, _, out, _) => out.clone(),
            _ => panic!("stream"),
        };
        assert!(!partial.parent().unwrap().exists());
        status(&runner, "@@uncommitted 1\n@@ahead 0\n@@end\n");
        let entered = Arc::new(AtomicBool::new(false));
        let killed = Arc::new(AtomicBool::new(false));
        let k = killed.clone();
        let e = entered.clone();
        let wait_k = killed.clone();
        runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    k.store(true, Ordering::SeqCst);
                },
                move || {
                    e.store(true, Ordering::SeqCst);
                    let end = Instant::now() + Duration::from_secs(5);
                    while !wait_k.load(Ordering::SeqCst) {
                        assert!(Instant::now() < end);
                        std::thread::yield_now();
                    }
                    Ok(false)
                },
            )));
        let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < end);
            std::thread::yield_now();
        }
        assert!(!core
            .db
            .conn()
            .query_row("SELECT complete FROM backups", [], |r| r.get::<_, bool>(0))
            .unwrap());
        ops.ops_job_cancel(&job.id);
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Cancelled);
        assert_eq!(count(&core), 0);
        let calls = runner.calls.lock().unwrap();
        let Some(RecordedCall::Spawn(_, _, out, _)) = calls.last() else {
            panic!("stream");
        };
        assert!(!out.parent().unwrap().parent().unwrap().exists());
    }
    // S-OPS-6
    #[test]
    fn startup_sweeps_incomplete() {
        let (dir, core, _runner, _ops, _host) = setup();
        let root = dir.path().join("backups");
        let partial = root.join("host/partial");
        let complete = root.join("host/complete");
        let outside = dir.path().join("outside");
        let evil = dir.path().join("backups-evil/host/partial");
        let shallow = root.join("shallow");
        for p in [&partial, &complete, &outside, &evil, &shallow] {
            std::fs::create_dir_all(p).unwrap();
        }
        insert(&core, "partial", &partial, false, SystemTime::now());
        insert(&core, "complete", &complete, true, SystemTime::now());
        insert(&core, "outside", &outside, false, SystemTime::now());
        insert(&core, "evil", &evil, false, SystemTime::now());
        insert(
            &core,
            "parent",
            &root.join("..").join("outside"),
            false,
            SystemTime::now(),
        );
        insert(&core, "shallow", &shallow, false, SystemTime::now());
        let reopened = crate::Core::open(dir.path(), Arc::new(NullSink)).unwrap();
        assert!(!partial.exists());
        assert!(complete.exists() && outside.exists() && evil.exists() && shallow.exists());
        assert_eq!(count(&reopened), 1);
    }
    // S-OPS-7
    #[test]
    fn backup_need_table() {
        let (_dir, _core, _runner, _ops, mut host) = setup();
        for kind in [
            HostKind::Wsl,
            HostKind::Ssh,
            HostKind::Local,
            HostKind::Docker,
        ] {
            host.kind = kind;
            for action in [
                OpKind::DistroStop,
                OpKind::Cleanup,
                OpKind::Reboot,
                OpKind::Backup,
                OpKind::DistroExport,
            ] {
                for dirty in [0, 2] {
                    let expected = if dirty > 0
                        && matches!(kind, HostKind::Wsl | HostKind::Ssh)
                        && matches!(
                            action,
                            OpKind::DistroStop | OpKind::Cleanup | OpKind::Reboot
                        ) {
                        BackupNeed::Offered
                    } else {
                        BackupNeed::None
                    };
                    assert_eq!(backup_need(action, &host, dirty), expected);
                }
            }
        }
    }
    // S-OPS-6
    // S-OPS-7
    #[test]
    fn skipped_and_unreadable_status_are_dirty() {
        let (_dir, core, runner, ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@skipped\n@@end\n");
        assert_eq!(
            ops.backup_need(&host.id, OpKind::Cleanup).unwrap(),
            BackupNeed::Offered
        );
        // The recording transport has no response: unreadable is not clean.
        assert_eq!(
            ops.backup_need(&host.id, OpKind::Reboot).unwrap(),
            BackupNeed::Offered
        );
        status(&runner, "@@uncommitted 0\n@@ahead 0\n@@end\n");
        assert_eq!(
            ops.backup_need(&host.id, OpKind::DistroStop).unwrap(),
            BackupNeed::None
        );
        status(&runner, "@@skipped\n@@end\n");
        let job = ops
            .backup_create(&host.id, BackupReason::BeforeCleanup)
            .unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let backup = ops.backup_list().unwrap().remove(0);
        assert_eq!(
            backup.worktrees[0].status_skipped.as_deref(),
            Some("git_config_unsafe")
        );
        assert_eq!(backup.bytes, 0);
        assert!(runner
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|c| matches!(c, RecordedCall::Remote(..))));
    }
    // S-OPS-6
    #[test]
    fn backup_refuses_unsupported_hosts_before_running() {
        let (_dir, core, runner, ops, host) = setup();
        let docker = core.hosts.add_docker("container").unwrap();
        core.hosts
            .update(
                &host.id,
                crate::model::HostPatch {
                    enabled: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        for id in ["local", docker.id.as_str(), host.id.as_str()] {
            assert_eq!(
                ops.backup_create(id, BackupReason::Manual)
                    .unwrap_err()
                    .to_string(),
                "backup_host_unsupported"
            );
        }
        assert!(runner.calls.lock().unwrap().is_empty());
        assert_eq!(count(&core), 0);
    }
    // S-OPS-6
    #[test]
    fn backup_host_slug_collisions_stay_separate() {
        let (_dir, core, runner, ops, _host) = setup();
        let a = core.hosts.add_ssh("a@b").unwrap();
        let b = core.hosts.add_ssh("a_b").unwrap();
        for (id, host) in [("a", &a), ("b", &b)] {
            worktree(&core, id, &format!("/work/{id}"));
            core.db
                .conn()
                .execute(
                    "UPDATE sessions SET host_id=?1 WHERE id=?2",
                    params![host.id, id],
                )
                .unwrap();
        }
        for host in [&a, &b, &a] {
            status(&runner, "@@skipped\n@@end\n");
            let job = ops.backup_create(&host.id, BackupReason::Manual).unwrap();
            assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        }
        let backups = ops.backup_list().unwrap();
        let folder = |backup: &Backup| Path::new(&backup.path).parent().unwrap().to_path_buf();
        let same: Vec<_> = backups
            .iter()
            .filter(|backup| backup.host_id.as_deref() == Some(&a.id))
            .map(folder)
            .collect();
        let other = folder(
            backups
                .iter()
                .find(|backup| backup.host_id.as_deref() == Some(&b.id))
                .unwrap(),
        );
        assert_eq!(same[0], same[1]);
        assert_ne!(same[0], other);
        assert!(other.file_name().unwrap().to_string_lossy().ends_with("-2"));
    }
    // S-OPS-7
    #[test]
    fn required_needs_fresh_complete_backup() {
        let (dir, core, _runner, _ops, host) = setup();
        let now = SystemTime::now();
        let p = dir.path().join("backups/b");
        assert_eq!(
            require_backup(&core.db, &host.id, BackupNeed::Required, None, now)
                .unwrap_err()
                .to_string(),
            "backup_required"
        );
        for need in [BackupNeed::None, BackupNeed::Offered] {
            assert!(require_backup(&core.db, &host.id, need, None, now).is_ok());
        }
        insert(&core, "incomplete", &p, false, now);
        insert(&core, "old", &p, true, now - Duration::from_secs(660));
        insert(&core, "fresh", &p, true, now);
        for (id, h) in [
            ("incomplete", host.id.as_str()),
            ("old", host.id.as_str()),
            ("fresh", "other"),
            ("missing", host.id.as_str()),
        ] {
            for need in [BackupNeed::None, BackupNeed::Offered, BackupNeed::Required] {
                assert_eq!(
                    require_backup(&core.db, h, need, Some(id), now)
                        .unwrap_err()
                        .to_string(),
                    "backup_not_usable"
                );
            }
        }
        assert!(
            require_backup(&core.db, &host.id, BackupNeed::Required, Some("fresh"), now).is_ok()
        );
        core.db.conn().execute("UPDATE backups SET manifest=?1 WHERE id='fresh'", [r#"[{"path":"/work/a","sessionId":null,"patchBytes":0,"untrackedFiles":0,"skippedFiles":[],"bundleCommits":0,"statusSkipped":"git_config_unsafe"}]"#]).unwrap();
        assert_eq!(
            require_backup(&core.db, &host.id, BackupNeed::Required, Some("fresh"), now)
                .unwrap_err()
                .to_string(),
            "backup_has_skipped"
        );
    }
    // S-OPS-7
    #[test]
    fn offered_backup_with_skipped_worktree_not_usable() {
        let (_dir, core, runner, ops, host) = setup();
        worktree(&core, "a", "/work/a");
        status(&runner, "@@skipped\n@@end\n");
        let job = ops
            .backup_create(&host.id, BackupReason::BeforeCleanup)
            .unwrap();
        assert_eq!(finished(&ops, &job.id).phase, JobPhase::Done);
        let backup = ops.backup_list().unwrap().remove(0);
        assert!(backup.complete);
        assert_eq!(backup.worktrees[0].path, "/work/a");
        assert_eq!(
            backup.worktrees[0].status_skipped.as_deref(),
            Some("git_config_unsafe")
        );
        for need in [BackupNeed::Offered, BackupNeed::None, BackupNeed::Required] {
            assert!(
                matches!(require_backup(&core.db, &host.id, need, Some(&backup.id), SystemTime::now()),
                Err(CoreError::Conflict(key)) if key == "backup_has_skipped")
            );
        }
    }
    // S-OPS-7
    #[test]
    fn failed_backup_stops_action() {
        let (dir, core, _runner, _ops, host) = setup();
        insert(
            &core,
            "failed",
            &dir.path().join("backups/partial"),
            false,
            SystemTime::now(),
        );
        assert_eq!(
            require_backup(
                &core.db,
                &host.id,
                BackupNeed::Offered,
                Some("failed"),
                SystemTime::now()
            )
            .unwrap_err()
            .to_string(),
            "backup_not_usable"
        );
    }
    // S-OPS-6
    #[test]
    fn delete_only_inside_backups_root() {
        let (dir, core, _runner, ops, _host) = setup();
        let root = dir.path().join("backups");
        std::fs::create_dir(&root).unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        let evil = dir.path().join("backups-evil/host/time");
        let shallow = root.join("host");
        for path in [&evil, &shallow] {
            std::fs::create_dir_all(path).unwrap();
        }
        for (id, path) in [
            ("outside", outside.clone()),
            ("parent", root.join("..").join("outside")),
            ("root", root.clone()),
            ("evil", evil.clone()),
            ("shallow", shallow.clone()),
        ] {
            insert(&core, id, &path, true, SystemTime::now());
            assert_eq!(
                ops.backup_delete(id).unwrap_err().to_string(),
                "backup_path_refused"
            );
            assert!(outside.exists());
            assert!(evil.exists() && shallow.exists());
        }
        let link = root.join("link");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&outside, &link).is_ok();
        if linked {
            insert(&core, "link", &link, true, SystemTime::now());
            assert!(ops.backup_delete("link").is_err());
            assert!(outside.exists());
        }
        let file = root.join("export.tar");
        std::fs::write(&file, "changed").unwrap();
        insert(&core, "distro", &file, true, SystemTime::now());
        core.db
            .conn()
            .execute(
                "UPDATE backups SET kind='distro', bytes=1 WHERE id='distro'",
                [],
            )
            .unwrap();
        assert_eq!(
            ops.backup_delete("distro").unwrap_err().to_string(),
            "backup_path_refused"
        );
        assert!(file.exists());
        let missing = root.join("host/missing");
        insert(&core, "missing", &missing, true, SystemTime::now());
        ops.backup_delete("missing").unwrap();
        assert!(!ops.backup_list().unwrap().iter().any(|b| b.id == "missing"));
        assert!(shallow.exists() && outside.exists() && evil.exists());
        let good = root.join("host/good");
        std::fs::create_dir(&good).unwrap();
        insert(&core, "good", &good, true, SystemTime::now());
        ops.backup_delete("good").unwrap();
        assert!(!good.exists());
    }
}
