//! Explicit host operations, with injected process execution.
pub mod backup;
pub mod devservers;
pub mod disk;
pub mod placement;
pub mod provision;
pub mod wsl;
use crate::{
    hosts::{
        gate::{self, HostGate, Priority},
        maintenance,
    },
    model::Session,
    proc::Captured,
    CoreError, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use std::{
    ffi::OsString,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use ts_rs::TS;

pub trait OpsRunner: Send + Sync {
    fn local(&self, program: &Path, args: &[OsString], timeout: Duration) -> Result<Captured>;
    fn remote(
        &self,
        host: &crate::model::Host,
        priority: Priority,
        script: &'static str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<Captured>;
    fn spawn_to_file(
        &self,
        program: &Path,
        args: &[OsString],
        out: &Path,
        cap_bytes: u64,
    ) -> Result<JobHandle>;
}

#[derive(Clone)]
pub struct JobHandle {
    inner: Arc<HandleFns>,
}
struct HandleFns {
    killed: AtomicBool,
    kill: Box<dyn Fn() + Send + Sync>,
    wait: Box<dyn Fn() -> Result<bool> + Send + Sync>,
}
impl JobHandle {
    pub fn from_fns(
        kill: impl Fn() + Send + Sync + 'static,
        wait: impl Fn() -> Result<bool> + Send + Sync + 'static,
    ) -> Self {
        Self {
            inner: Arc::new(HandleFns {
                killed: AtomicBool::new(false),
                kill: Box::new(kill),
                wait: Box::new(wait),
            }),
        }
    }
    pub fn kill(&self) {
        if !self.inner.killed.swap(true, Ordering::SeqCst) {
            (self.inner.kill)();
        }
    }
    pub fn wait(&self) -> Result<bool> {
        (self.inner.wait)()
    }
}

pub struct ProcRunner;
// BEGIN PRODUCTION PROC RUNNER
impl OpsRunner for ProcRunner {
    fn local(&self, program: &Path, args: &[OsString], timeout: Duration) -> Result<Captured> {
        let mut command = crate::proc::cmd(program);
        command.args(args);
        // Captured is text; request UTF-8 from local WSL listings before decoding.
        command.env("WSL_UTF8", "1");
        crate::proc::run_capture(command, timeout)
            .ok_or_else(|| CoreError::Process("op_process_failed".into()))
    }
    fn remote(
        &self,
        host: &crate::model::Host,
        priority: Priority,
        script: &'static str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<Captured> {
        let words: Vec<_> = ["-c", script, "sh"]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let (program, args) = crate::hosts::exec::host_argv(host, None, "sh", &words)?;
        let mut command = crate::proc::cmd(program);
        command.args(args);
        HostGate::global()
            .run(&host.id, priority, None, command, timeout)?
            .ok_or_else(|| CoreError::Process("op_process_failed".into()))
    }
    fn spawn_to_file(
        &self,
        program: &Path,
        args: &[OsString],
        out: &Path,
        cap_bytes: u64,
    ) -> Result<JobHandle> {
        use std::{
            io::{Read, Write},
            process::Stdio,
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(out)?;
        let spawned = crate::proc::cmd(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                drop(file);
                let _ = std::fs::remove_file(out);
                return Err(error.into());
            }
        };
        let guard = Mutex::new(crate::proc::JobGuard::new(&child));
        let mut pipe = child.stdout.take().expect("piped stdout");
        let child = Arc::new(Mutex::new(child));
        let kill_child = child.clone();
        let stopped = AtomicBool::new(false);
        let kill = Arc::new(move || {
            if stopped.swap(true, Ordering::SeqCst) {
                return;
            }
            if !guard
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .close()
            {
                crate::proc::kill_tree(
                    &mut kill_child
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                );
            }
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let read_kill = kill.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<bool> {
                let mut total = 0u64;
                let mut buffer = [0u8; 8192];
                loop {
                    let n = pipe.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    total = total.saturating_add(n as u64);
                    if total > cap_bytes {
                        return Err(CoreError::Process("op_output_limit".into()));
                    }
                    file.write_all(&buffer[..n])?;
                }
                file.flush()?;
                Ok(true)
            })();
            if result.is_err() {
                read_kill();
            }
            let _ = tx.send(result);
        });
        let rx = Mutex::new(rx);
        Ok(JobHandle::from_fns(
            move || kill(),
            move || {
                let output = rx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .recv()
                    .map_err(|_| CoreError::Process("op_process_failed".into()))?;
                loop {
                    if let Some(status) = child
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .try_wait()?
                    {
                        return output.map(|_| status.success());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            },
        ))
    }
}
// END PRODUCTION PROC RUNNER

#[cfg(any(test, feature = "testing"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedCall {
    Local(std::path::PathBuf, Vec<OsString>, Duration),
    Remote(String, Priority, &'static str, Vec<String>, Duration),
    Spawn(std::path::PathBuf, Vec<OsString>, std::path::PathBuf, u64),
}
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
pub struct RecordingRunner {
    pub calls: Mutex<Vec<RecordedCall>>,
    pub results: Mutex<std::collections::VecDeque<Result<Captured>>>,
    pub handles: Mutex<std::collections::VecDeque<Result<JobHandle>>>,
}
#[cfg(any(test, feature = "testing"))]
impl OpsRunner for RecordingRunner {
    fn local(&self, program: &Path, args: &[OsString], timeout: Duration) -> Result<Captured> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(RecordedCall::Local(program.into(), args.into(), timeout));
        self.results
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Err(CoreError::Process("recording_empty".into())))
    }
    fn remote(
        &self,
        host: &crate::model::Host,
        priority: Priority,
        script: &'static str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<Captured> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(RecordedCall::Remote(
                host.id.clone(),
                priority,
                script,
                args.iter().map(|s| s.to_string()).collect(),
                timeout,
            ));
        self.results
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Err(CoreError::Process("recording_empty".into())))
    }
    fn spawn_to_file(
        &self,
        program: &Path,
        args: &[OsString],
        out: &Path,
        cap: u64,
    ) -> Result<JobHandle> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(RecordedCall::Spawn(
                program.into(),
                args.into(),
                out.into(),
                cap,
            ));
        self.handles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Err(CoreError::Process("recording_empty".into())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OpKind {
    Reboot,
    DistroStart,
    DistroStop,
    DistroExport,
    DistroImport,
    DistroClone,
    Backup,
    DiskScan,
    Cleanup,
    Provision,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JobPhase {
    Running,
    Done,
    Failed,
    Cancelled,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OpJob {
    pub id: String,
    pub kind: OpKind,
    pub host_id: Option<String>,
    pub distro: Option<String>,
    pub phase: JobPhase,
    #[ts(type = "number | null")]
    pub bytes_done: Option<u64>,
    pub elapsed_s: u32,
    pub error: Option<String>,
    pub backup_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Busy {
    pub working: Vec<String>,
    pub op_running: Option<OpKind>,
    pub held: bool,
}
impl Busy {
    fn conflict(&self, host: &str, kind: OpKind) -> CoreError {
        gate::ops_log(host, None, kind.action(), "busy");
        self.error()
    }

    fn error(&self) -> CoreError {
        CoreError::coded(
            crate::error::ErrorCode::HostBusy,
            format!(
                "ops_busy:{}",
                serde_json::to_string(self).expect("busy serializes")
            ),
        )
    }
    pub fn from_error(error: &str) -> Option<Self> {
        serde_json::from_str(error.strip_prefix("ops_busy:")?).ok()
    }
}
pub struct OpsService {
    backup_context: backup::BackupContext,
    data_dir: std::path::PathBuf,
    pub runner: Arc<dyn OpsRunner>,
    sessions: Arc<crate::sessions::SessionService>,
    team: Arc<crate::team::TeamService>,
    slots: Arc<Mutex<HashMap<String, OpKind>>>,
    jobs: Arc<Mutex<HashMap<String, JobEntry>>>,
    pub(crate) dev_servers: devservers::DevServerCache,
    pub(crate) disk_reports: disk::DiskReports,
}
struct JobEntry {
    job: OpJob,
    started: Instant,
    finished: Option<Instant>,
    control: JobControl,
}
#[derive(Clone, Default)]
pub struct JobControl {
    state: Arc<Mutex<ControlState>>,
}
#[derive(Default)]
struct ControlState {
    cancelled: bool,
    committed: bool,
    body_finished: bool,
    handle: Option<JobHandle>,
    error_key: Option<&'static str>,
}
impl JobControl {
    pub fn set_error_key(&self, key: &'static str) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .error_key = Some(key);
    }
    pub fn cancelled(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cancelled
    }
    pub fn set_handle(&self, handle: JobHandle) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.cancelled {
            drop(state);
            handle.kill();
        } else {
            state.handle = Some(handle);
        }
    }
}
pub struct OpSlot {
    slots: Arc<Mutex<HashMap<String, OpKind>>>,
    keys: Vec<String>,
}
impl Drop for OpSlot {
    fn drop(&mut self) {
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for key in &self.keys {
            slots.remove(key);
        }
    }
}
// Records a final result even if unwinding starts after the operation body.
struct JobFinalizer {
    jobs: Arc<Mutex<HashMap<String, JobEntry>>>,
    id: String,
    slot: Option<OpSlot>,
    phase: JobPhase,
    error: &'static str,
}
impl Drop for JobFinalizer {
    fn drop(&mut self) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(self.slot.take())))
            .is_err()
        {
            self.phase = JobPhase::Failed;
        }
        let mut jobs = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(entry) = jobs.get_mut(&self.id) {
            entry.job.phase = self.phase;
            let body_error = entry
                .control
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .error_key;
            entry.job.error = body_error
                .map(str::to_owned)
                .or_else(|| (self.phase == JobPhase::Failed).then(|| self.error.into()));
            entry.job.elapsed_s = entry.started.elapsed().as_secs().min(u32::MAX as u64) as u32;
            entry.finished = Some(Instant::now());
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                gate::ops_log(
                    entry.job.host_id.as_deref().unwrap_or("local"),
                    None,
                    entry.job.kind.action(),
                    match self.phase {
                        JobPhase::Done => "done",
                        JobPhase::Cancelled => "cancelled",
                        _ => "failed",
                    },
                )
            }));
        }
    }
}
fn prune_jobs(jobs: &mut HashMap<String, JobEntry>) {
    jobs.retain(|_, e| {
        e.finished
            .is_none_or(|t| t.elapsed() < Duration::from_secs(600))
    });
}
impl OpsService {
    pub fn new(
        runner: Arc<dyn OpsRunner>,
        sessions: Arc<crate::sessions::SessionService>,
        team: Arc<crate::team::TeamService>,
        data_dir: std::path::PathBuf,
    ) -> Self {
        Self {
            backup_context: Default::default(),
            data_dir,
            runner,
            sessions,
            team,
            slots: Default::default(),
            jobs: Default::default(),
            dev_servers: Default::default(),
            disk_reports: Default::default(),
        }
    }
    pub fn guard(&self, host: &str, distro: Option<&str>, kind: OpKind) -> Result<OpSlot> {
        self.guard_snapshot(
            host,
            distro,
            kind,
            &self.sessions.list()?,
            &self.team.queued_leads()?,
        )
    }
    fn guard_snapshot(
        &self,
        host: &str,
        distro: Option<&str>,
        kind: OpKind,
        sessions: &[Session],
        queued: &[String],
    ) -> Result<OpSlot> {
        let working = maintenance::working_on(host, sessions, queued);
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut keys = vec![format!("host:{host}")];
        if let Some(distro) = distro {
            keys.push(format!("wsl-distro:{}", distro.to_lowercase()));
        }
        let running = keys.iter().find_map(|key| slots.get(key).copied());
        let busy = if !working.is_empty() {
            Some(Busy {
                working,
                op_running: None,
                held: false,
            })
        } else if running.is_some() {
            Some(Busy {
                working,
                op_running: running,
                held: false,
            })
        } else if maintenance::held(host) {
            Some(Busy {
                working,
                op_running: None,
                held: true,
            })
        } else {
            None
        };
        if let Some(busy) = busy {
            return Err(busy.conflict(host, kind));
        }
        for key in &keys {
            slots.insert(key.clone(), kind);
        }
        Ok(OpSlot {
            slots: self.slots.clone(),
            keys,
        })
    }
    pub fn start_job(
        &self,
        kind: OpKind,
        host_id: Option<String>,
        distro: Option<String>,
        slot: OpSlot,
        body: impl FnOnce(JobControl) -> Result<()> + Send + 'static,
        cleanup: impl FnOnce() + Send + 'static,
    ) -> OpJob {
        let job = OpJob {
            id: crate::ids::new_id(),
            kind,
            host_id,
            distro,
            phase: JobPhase::Running,
            bytes_done: None,
            elapsed_s: 0,
            error: None,
            backup_id: None,
        };
        let control = JobControl::default();
        let mut entries = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        prune_jobs(&mut entries);
        entries.insert(
            job.id.clone(),
            JobEntry {
                job: job.clone(),
                started: Instant::now(),
                finished: None,
                control: control.clone(),
            },
        );
        drop(entries);
        gate::ops_log(
            job.host_id.as_deref().unwrap_or("local"),
            None,
            kind.action(),
            "started",
        );
        let jobs = self.jobs.clone();
        let id = job.id.clone();
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        std::thread::spawn(move || {
            tracing::dispatcher::with_default(&dispatch, || {
                let mut finalizer = JobFinalizer {
                    jobs,
                    id,
                    slot: Some(slot),
                    phase: JobPhase::Failed,
                    error: "op_failed",
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    body(control.clone())
                }));
                if matches!(&result, Ok(Err(error)) if error.to_string() == "op_backup_too_big") {
                    finalizer.error = "op_backup_too_big";
                }
                if matches!(&result, Ok(Err(error)) if error.to_string() == "import_left_registered")
                {
                    finalizer.error = "import_left_registered";
                }
                let (cancelled, handle) = {
                    let mut state = control
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    state.body_finished = true;
                    (state.cancelled && !state.committed, state.handle.take())
                };
                let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if let Some(handle) = handle {
                        handle.kill();
                    }
                }));
                // The clean-up undoes a failed or cancelled job; a finished job keeps what it made.
                let succeeded = !cancelled && matches!(result, Ok(Ok(()))) && stopped.is_ok();
                let cleaned = if succeeded {
                    drop(cleanup);
                    Ok(())
                } else {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(cleanup))
                };
                finalizer.phase = if cancelled {
                    JobPhase::Cancelled
                } else if matches!(result, Ok(Ok(()))) && stopped.is_ok() && cleaned.is_ok() {
                    JobPhase::Done
                } else {
                    JobPhase::Failed
                };
            })
        });
        job
    }
    pub fn ops_jobs(&self) -> Vec<OpJob> {
        let mut jobs = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        prune_jobs(&mut jobs);
        let mut rows: Vec<_> = jobs
            .values()
            .map(|e| {
                let mut job = e.job.clone();
                if e.finished.is_none() {
                    job.elapsed_s = e.started.elapsed().as_secs().min(u32::MAX as u64) as u32;
                }
                job
            })
            .collect();
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        rows
    }
    pub fn ops_job_cancel(&self, id: &str) {
        let handle = {
            let mut jobs = self
                .jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(entry) = jobs.get_mut(id).filter(|e| e.finished.is_none()) else {
                return;
            };
            let mut state = entry
                .control
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.cancelled || state.committed {
                return;
            }
            state.cancelled = true;
            if state.body_finished {
                None
            } else {
                state.handle.clone()
            }
        };
        if let Some(handle) = handle {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle.kill()));
        }
    }
}
impl OpKind {
    fn action(self) -> &'static str {
        match self {
            Self::Reboot => "op_reboot",
            Self::DistroStart => "wsl_start",
            Self::DistroStop => "wsl_stop",
            Self::DistroExport => "wsl_export",
            Self::DistroImport => "wsl_import",
            Self::DistroClone => "wsl_clone",
            Self::Backup => "backup_create",
            Self::DiskScan => "op_disk_scan",
            Self::Cleanup => "op_cleanup",
            Self::Provision => "provision_install",
        }
    }
}

/// Call with the worktree reservation held, or before session services start.
/// The backup or import destination can overlap a user's configured worktree root.
fn contains_local_worktree(db: &crate::db::Db, folder: &Path) -> Result<bool> {
    let folder = match folder.canonicalize() {
        Ok(folder) => folder,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let paths = {
        let conn = db.conn();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT w.path FROM worktrees w JOIN sessions s ON s.worktree_id=w.id
             WHERE s.host_id='local' AND w.remote_repo_path IS NULL",
        )?;
        let paths = stmt.query_map([], |row| row.get::<_, String>(0))?;
        paths.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for path in paths {
        match Path::new(&path).canonicalize() {
            Ok(path) if path.starts_with(&folder) => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(false)
}

#[cfg(test)]
fn shared_local_worktree_in(
    core: &crate::Core,
    repo: &crate::testing::TestRepo,
    folder: &std::path::Path,
) -> std::path::PathBuf {
    let project = core
        .projects
        .add(crate::model::AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: crate::model::AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let path = folder.join("checkout");
    crate::git::worktree::add_worktree(&repo.path, &path, "shared", "main", true).unwrap();
    let conn = core.db.conn();
    conn.execute(
        "INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at) VALUES ('shared',?1,?2,'shared','main','now')",
        rusqlite::params![project.repos[0].id, path.to_str().unwrap()],
    ).unwrap();
    conn.execute(
        "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
         VALUES ('one',?1,'shared','local','One','otter','claude','chat','done','now','now'),
                ('two',?1,'shared','local','Two','stoat','codex','chat','sleeping','now','now')",
        [&project.id],
    ).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::maintenance;
    use crate::model::{SessionState, TeamRole};
    fn service() -> (crate::testing::TestDir, crate::Core, OpsService) {
        let dir = crate::testing::temp_dir();
        let core = crate::Core::open(dir.path(), Arc::new(crate::events::NullSink)).unwrap();
        let ops = OpsService::new(
            Arc::new(RecordingRunner::default()),
            core.sessions.clone(),
            core.team.clone(),
            dir.path().to_path_buf(),
        );
        (dir, core, ops)
    }
    fn session(id: &str, host: &str, state: SessionState, team: Option<TeamRole>) -> Session {
        serde_json::from_value(serde_json::json!({
            "id":id,"project_id":"p","worktree":null,"cwd":"/work","host_id":host,"account_id":null,"parent_id":null,
            "title":"Demo","creature":"cat","auto_named":false,"agent":"claude","mode":"terminal","state":state,
            "work_status":"todo","note":"","pinned":false,"ticket":null,"unread":false,"last_seen_seq":null,
            "created_at":"","updated_at":"","permission_mode":"ask","model":null,"effort":null,"context_usage":null,"cost_usd":null,"team":team
        })).unwrap()
    }
    fn busy(result: Result<OpSlot>) -> Busy {
        Busy::from_error(&result.err().expect("operation must be refused").to_string()).unwrap()
    }
    // S-OPS-8
    #[test]
    fn guard_refuses_while_working() {
        let (_dir, _core, ops) = service();
        let s = session("worker", "host", SessionState::Working, None);
        assert_eq!(
            busy(ops.guard_snapshot("host", None, OpKind::Cleanup, std::slice::from_ref(&s), &[]))
                .working,
            ["worker"]
        );
        assert!(ops
            .guard_snapshot("other", None, OpKind::Cleanup, &[s], &[])
            .is_ok());
        let lead = session(
            "lead",
            "other",
            SessionState::Sleeping,
            Some(TeamRole::Lead),
        );
        let worker = session(
            "worker",
            "host",
            SessionState::Sleeping,
            Some(TeamRole::Worker {
                lead_id: "lead".into(),
            }),
        );
        assert_eq!(
            busy(ops.guard_snapshot(
                "host",
                None,
                OpKind::Cleanup,
                &[lead, worker],
                &["lead".into()]
            ))
            .working,
            ["lead"]
        );
    }
    // S-OPS-8
    #[test]
    fn pending_workers_are_read_from_team_service() {
        let (_dir, core, ops) = service();
        core.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES('p','p','/work','folder','blue','');
            INSERT INTO hosts(id,name,kind,target,enabled) VALUES('other','other','ssh','other',1);").unwrap();
        let lead = session(
            "pending-lead",
            "local",
            SessionState::Sleeping,
            Some(TeamRole::Lead),
        );
        crate::db::sessions::insert(&mut core.db.conn(), &lead, None, None, false).unwrap();
        let worker = session(
            "pending-worker",
            "other",
            SessionState::Sleeping,
            Some(TeamRole::Worker {
                lead_id: lead.id.clone(),
            }),
        );
        crate::db::sessions::insert(&mut core.db.conn(), &worker, None, None, false).unwrap();
        core.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at) VALUES('queued',?1,'worker',0,'{}','')",[&lead.id]).unwrap();
        assert_eq!(
            busy(ops.guard("other", None, OpKind::Cleanup)).working,
            ["pending-lead"]
        );
        assert_eq!(
            busy(ops.guard("local", None, OpKind::Cleanup)).working,
            ["pending-lead"]
        );
        for state in [
            SessionState::Starting,
            SessionState::Working,
            SessionState::NeedsPermission,
        ] {
            let s = session("active", "host", state, None);
            assert_eq!(
                maintenance::working_on("host", &[s.clone(), s], &[]),
                ["active"]
            );
        }
    }
    // S-OPS-8
    #[test]
    fn second_op_on_host_refused() {
        let (_dir, _core, ops) = service();
        let slot = ops
            .guard_snapshot("host", Some("Ubuntu-X"), OpKind::Backup, &[], &[])
            .unwrap();
        assert_eq!(
            busy(ops.guard_snapshot("host", None, OpKind::Cleanup, &[], &[])).op_running,
            Some(OpKind::Backup)
        );
        assert_eq!(
            busy(ops.guard_snapshot("other", Some("ubuntu-x"), OpKind::Cleanup, &[], &[]))
                .op_running,
            Some(OpKind::Backup)
        );
        drop(slot);
        assert!(ops
            .guard_snapshot("host", Some("D"), OpKind::Cleanup, &[], &[])
            .is_ok());
    }
    // S-OPS-8
    #[test]
    fn hold_released_on_error_and_panic() {
        let (_dir, _core, ops) = service();
        for panic in [false, true] {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
                let _slot = ops.guard_snapshot("panic-host", None, OpKind::Backup, &[], &[])?;
                let _hold = maintenance::hold_for_op("panic-host");
                if panic {
                    panic!("pretend failure");
                }
                Err(CoreError::Process("pretend failure".into()))
            }));
            assert!(!maintenance::held("panic-host"));
            assert!(ops
                .guard_snapshot("panic-host", None, OpKind::Backup, &[], &[])
                .is_ok());
        }
    }
    // S-OPS-8
    #[test]
    fn holds_block_create_while_op_runs() {
        let (_dir, core, _ops) = service();
        let hold = maintenance::hold_for_op("create-host");
        let input = crate::model::CreateSessionInput {
            host_id: Some("create-host".into()),
            ..Default::default()
        };
        assert_eq!(
            core.sessions.create(input).unwrap_err().to_string(),
            "host_maintenance"
        );
        assert_eq!(
            maintenance::permits_for_hosts(["create-host"], &[])
                .err()
                .unwrap()
                .to_string(),
            "host_maintenance"
        );
        assert_eq!(
            maintenance::check("create-host").unwrap_err().to_string(),
            "host_maintenance"
        );
        drop(hold);
        assert!(maintenance::permit("create-host").is_ok());
    }
    // S-OPS-8
    #[test]
    fn busy_error_round_trip() {
        let (_dir, _core, ops) = service();
        let _hold = maintenance::hold_for_op("busy-host");
        let slot = ops
            .guard_snapshot("running-host", None, OpKind::Cleanup, &[], &[])
            .unwrap();
        let working = [
            session("a", "working-host", SessionState::Working, None),
            session("b", "working-host", SessionState::Starting, None),
        ];
        for (result, expected) in [
            (
                ops.guard_snapshot("busy-host", None, OpKind::Backup, &[], &[]),
                Busy {
                    held: true,
                    working: vec![],
                    op_running: None,
                },
            ),
            (
                ops.guard_snapshot("working-host", None, OpKind::Backup, &working, &[]),
                Busy {
                    held: false,
                    working: vec!["a".into(), "b".into()],
                    op_running: None,
                },
            ),
            (
                ops.guard_snapshot("running-host", None, OpKind::Backup, &[], &[]),
                Busy {
                    held: false,
                    working: vec![],
                    op_running: Some(OpKind::Cleanup),
                },
            ),
        ] {
            let err = result.err().unwrap().to_string();
            assert!(err.starts_with("ops_busy:"));
            assert_eq!(Busy::from_error(&err), Some(expected));
        }
        drop(slot);
        assert_eq!(Busy::from_error("unrelated"), None);
        assert_eq!(Busy::from_error("ops_busy:bad"), None);
    }
    fn wait_finished(ops: &OpsService, id: &str) -> OpJob {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if ops
                .jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(id)
                .unwrap()
                .finished
                .is_some()
            {
                return ops.ops_jobs().into_iter().find(|j| j.id == id).unwrap();
            }
            assert!(Instant::now() < deadline, "job did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    // S-OPS-8
    #[test]
    fn cancel_kills_job_and_runs_cleanup() {
        use std::sync::atomic::AtomicUsize;
        let (_dir, _core, ops) = service();
        let killed = Arc::new(AtomicUsize::new(0));
        let cleaned = Arc::new(AtomicUsize::new(0));
        let runner = Arc::new(RecordingRunner::default());
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = Mutex::new(release_rx);
        let kill_count = killed.clone();
        runner
            .handles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    kill_count.fetch_add(1, Ordering::SeqCst);
                    let _ = release_tx.send(());
                },
                move || {
                    release_rx
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .recv()
                        .unwrap();
                    Ok(true)
                },
            )));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let clean_count = cleaned.clone();
        let (cleanup_tx, cleanup_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel();
        let slot = ops.guard("job-host", None, OpKind::Backup).unwrap();
        let job = ops.start_job(
            OpKind::Backup,
            Some("job-host".into()),
            None,
            slot,
            move |control| {
                let handle = runner.spawn_to_file(
                    Path::new("fixture"),
                    &[],
                    Path::new("fixture-out"),
                    42,
                )?;
                control.set_handle(handle.clone());
                ready_tx.send(()).unwrap();
                handle.wait()?;
                Ok(())
            },
            move || {
                clean_count.fetch_add(1, Ordering::SeqCst);
                cleanup_tx.send(()).unwrap();
                let _ = finish_rx.recv_timeout(Duration::from_secs(5));
            },
        );
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        ops.ops_job_cancel(&job.id);
        ops.ops_job_cancel(&job.id);
        cleanup_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let phase = ops
            .ops_jobs()
            .into_iter()
            .find(|j| j.id == job.id)
            .unwrap()
            .phase;
        let busy = ops.guard("job-host", None, OpKind::Cleanup).is_err();
        finish_tx.send(()).unwrap();
        assert_eq!(phase, JobPhase::Running);
        assert!(busy, "slot must remain held throughout cleanup");
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Cancelled);
        ops.ops_job_cancel(&job.id);
        assert_eq!(killed.load(Ordering::SeqCst), 1);
        assert_eq!(cleaned.load(Ordering::SeqCst), 1);
        assert!(ops.guard("job-host", None, OpKind::Cleanup).is_ok());
        // A handle arriving after cancellation is killed too.
        let control = JobControl::default();
        control
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cancelled = true;
        let k = killed.clone();
        control.set_handle(JobHandle::from_fns(
            move || {
                k.fetch_add(1, Ordering::SeqCst);
            },
            || Ok(true),
        ));
        assert_eq!(killed.load(Ordering::SeqCst), 2);
    }
    // S-OPS-8
    #[test]
    fn ops_log_keys_fixed() {
        let (_dir, _core, ops) = service();
        let events = gate::log_capture::capture(|| {
            let slot = ops.guard("log-host", None, OpKind::Backup).unwrap();
            assert!(ops.guard("log-host", None, OpKind::Cleanup).is_err());
            let job = ops.start_job(
                OpKind::Backup,
                Some("log-host".into()),
                None,
                slot,
                |_| Ok(()),
                || {},
            );
            assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Done);
            let slot = ops.guard("log-host", None, OpKind::Backup).unwrap();
            let job = ops.start_job(
                OpKind::Backup,
                Some("log-host".into()),
                None,
                slot,
                |_| Err(CoreError::Process("/home/u/secret".into())),
                || {},
            );
            let failed = wait_finished(&ops, &job.id);
            assert_eq!(failed.phase, JobPhase::Failed);
            assert_eq!(failed.error.as_deref(), Some("op_failed"));
            let slot = ops.guard("log-host", None, OpKind::Backup).unwrap();
            let job = ops.start_job(
                OpKind::Backup,
                Some("log-host".into()),
                None,
                slot,
                |control| {
                    control.set_handle(JobHandle::from_fns(|| panic!("kill failed"), || Ok(true)));
                    Ok(())
                },
                || panic!("cleanup failed"),
            );
            assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Failed);
        });
        let events: Vec<_> = events.iter().filter(|e| e.target == "ac::ops").collect();
        assert_eq!(events.len(), 7);
        assert_eq!(
            events
                .iter()
                .filter(|e| e.fields["outcome"] == "failed")
                .count(),
            2
        );
        for event in events {
            assert_eq!(
                event.fields.keys().map(String::as_str).collect::<Vec<_>>(),
                ["action", "host", "outcome", "session"]
            );
            assert!(["backup_create", "op_cleanup"].contains(&event.fields["action"].as_str()));
            assert!(
                ["busy", "started", "done", "failed"].contains(&event.fields["outcome"].as_str())
            );
            assert!(!format!("{event:?}").contains("/home/u/secret"));
        }
    }
    // S-OPS-8
    #[test]
    fn failed_job_stops_handle_before_cleanup() {
        let (_dir, _core, ops) = service();
        let killed = Arc::new(AtomicBool::new(false));
        let before_cleanup = Arc::new(AtomicBool::new(false));
        let k = killed.clone();
        let checked = before_cleanup.clone();
        let slot = ops.guard("failure-host", None, OpKind::Backup).unwrap();
        let job = ops.start_job(
            OpKind::Backup,
            Some("failure-host".into()),
            None,
            slot,
            move |control| {
                control.set_handle(JobHandle::from_fns(
                    move || {
                        k.store(true, Ordering::SeqCst);
                    },
                    || Ok(true),
                ));
                Err(CoreError::Process("private failure".into()))
            },
            move || {
                checked.store(killed.load(Ordering::SeqCst), Ordering::SeqCst);
            },
        );
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Failed);
        assert!(
            before_cleanup.load(Ordering::SeqCst),
            "process must stop before cleanup"
        );
    }
    // S-OPS-8: the clean-up undoes a failed or cancelled job; a finished job keeps its result.
    #[test]
    fn cleanup_skipped_on_success() {
        use std::sync::atomic::AtomicUsize;
        let (_dir, _core, ops) = service();
        let count = Arc::new(AtomicUsize::new(0));
        let cleaned = count.clone();
        let slot = ops.guard("ok-job", None, OpKind::Backup).unwrap();
        let job = ops.start_job(
            OpKind::Backup,
            Some("ok-job".into()),
            None,
            slot,
            |_| Ok(()),
            move || {
                cleaned.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Done);
        ops.ops_job_cancel(&job.id);
        assert_eq!(count.load(Ordering::SeqCst), 0);
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Done);
    }
    // S-OPS-8
    #[test]
    fn jobs_keep_recent_results_and_release_after_panic() {
        use std::sync::atomic::AtomicUsize;
        let (_dir, _core, ops) = service();
        let count = Arc::new(AtomicUsize::new(0));
        let cleaned = count.clone();
        let slot = ops.guard("panic-job", None, OpKind::Backup).unwrap();
        let job = ops.start_job(
            OpKind::Backup,
            Some("panic-job".into()),
            None,
            slot,
            |_| panic!("pretend failure"),
            move || {
                cleaned.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Failed);
        ops.ops_job_cancel(&job.id);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(ops.guard("panic-job", None, OpKind::Cleanup).is_ok());
        assert_eq!(ops.ops_jobs().len(), 1);
        // Windows counts `Instant` from boot: in the first ten minutes a result that old does not exist yet.
        let Some(old) = Instant::now().checked_sub(Duration::from_secs(601)) else {
            return;
        };
        ops.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(&job.id)
            .unwrap()
            .finished = Some(old);
        let slot = ops.guard("new-job", None, OpKind::Backup).unwrap();
        let new = ops.start_job(
            OpKind::Backup,
            Some("new-job".into()),
            None,
            slot,
            |_| Ok(()),
            || {},
        );
        assert!(
            !ops.jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains_key(&job.id),
            "start_job must prune old results"
        );
        assert_eq!(wait_finished(&ops, &new.id).phase, JobPhase::Done);
        ops.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(&new.id)
            .unwrap()
            .finished = Some(old);
        assert!(ops.ops_jobs().is_empty());
        ops.ops_job_cancel("missing");
    }
    // S-OPS-8
    #[test]
    fn spawn_to_file_caps_and_never_overwrites() {
        let dir = crate::testing::temp_dir();
        let out = dir.path().join("output");
        let exe = std::env::current_exe().unwrap();
        let args: Vec<OsString> = [
            "--exact",
            "ops::tests::spawn_output_fixture",
            "--ignored",
            "--nocapture",
        ]
        .map(Into::into)
        .into();
        let runner = ProcRunner;
        let handle = runner.spawn_to_file(&exe, &args, &out, 65536).unwrap();
        assert!(handle.wait().unwrap());
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.windows(4096).any(|w| w == [b'x'; 4096]));
        let existing = runner.spawn_to_file(&exe, &args, &out, 65536);
        assert!(existing.is_err(), "existing output must be refused");
        assert_eq!(std::fs::read(&out).unwrap(), bytes);
        let partial = dir.path().join("missing-program-output");
        assert!(runner
            .spawn_to_file(&dir.path().join("missing-program"), &[], &partial, 10)
            .is_err());
        assert!(
            !partial.exists(),
            "failed spawn must remove the new empty file"
        );
        let limited = dir.path().join("limited");
        let mut holding_args = args.clone();
        holding_args.push("--test-threads=1".into());
        let handle = runner
            .spawn_to_file(&exe, &holding_args, &limited, 128)
            .unwrap();
        let start = Instant::now();
        assert_eq!(handle.wait().unwrap_err().to_string(), "op_output_limit");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(std::fs::metadata(limited).unwrap().len() <= 128);
    }
    // S-OPS-8: invoked only by the real runner test, with no host access.
    #[test]
    #[ignore]
    fn spawn_output_fixture() {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        out.write_all(&[b'x'; 4096]).unwrap();
        out.flush().unwrap();
        if std::env::args().any(|arg| arg == "--test-threads=1") {
            // wait() must reap the stopped process rather than waiting for this sleep.
            std::thread::sleep(Duration::from_secs(30));
        }
    }
    // S-OPS-8
    #[test]
    fn job_finalizes_after_kill_and_cleanup_panics() {
        let (_dir, _core, ops) = service();
        let cleaned = Arc::new(AtomicBool::new(false));
        let c = cleaned.clone();
        let slots = ops.slots.clone();
        {
            let slot = ops.guard("kill-panic", None, OpKind::Backup).unwrap();
            let job = ops.start_job(
                OpKind::Backup,
                Some("kill-panic".into()),
                None,
                slot,
                move |control| {
                    control.set_handle(JobHandle::from_fns(|| panic!("kill failed"), || Ok(true)));
                    let _ = std::panic::catch_unwind(|| {
                        let _slots = slots
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        panic!("poison slots");
                    });
                    let _ = std::panic::catch_unwind(|| {
                        let _state = control
                            .state
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        panic!("poison control");
                    });
                    Ok(())
                },
                move || {
                    c.store(true, Ordering::SeqCst);
                    panic!("cleanup failed");
                },
            );
            assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Failed);
        }
        assert!(cleaned.load(Ordering::SeqCst));
        assert!(ops.guard("kill-panic", None, OpKind::Cleanup).is_ok());
    }
    // S-OPS-8
    #[test]
    fn cancel_after_body_finishes_preserves_done() {
        let (_dir, _core, ops) = service();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let slot = ops.guard("late-cancel", None, OpKind::Backup).unwrap();
        let job = ops.start_job(
            OpKind::Backup,
            Some("late-cancel".into()),
            None,
            slot,
            move |control| {
                // The handle is stopped after the body returned: hold the job there.
                let release_rx = Mutex::new(release_rx);
                control.set_handle(JobHandle::from_fns(
                    move || {
                        let _ = ready_tx.send(());
                        let _ = release_rx
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .recv_timeout(Duration::from_secs(5));
                    },
                    || Ok(true),
                ));
                Ok(())
            },
            || panic!("a finished job is not cleaned up"),
        );
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        ops.ops_job_cancel(&job.id);
        release_tx.send(()).unwrap();
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Done);
        ops.ops_job_cancel(&job.id);
        assert_eq!(wait_finished(&ops, &job.id).phase, JobPhase::Done);
    }
    // S-OPS-8
    #[test]
    fn no_wsl_exe_outside_runner() {
        fn check(relative: &Path, source: &str) -> bool {
            let source = source.to_ascii_lowercase();
            for (name, token) in [
                ("wsl.rs", ["wsl", ".exe"].concat()),
                ("devservers.rs", ["netstat", ".exe"].concat()),
            ] {
                if relative != Path::new(name) && source.contains(&token) {
                    return false;
                }
            }
            let begin = ["// begin production ", "proc runner"].concat();
            let end = ["// end production ", "proc runner"].concat();
            let outside = if relative == Path::new("mod.rs") {
                if source.matches(&begin).count() != 1 || source.matches(&end).count() != 1 {
                    return false;
                }
                let (before, rest) = source.split_once(&begin).unwrap();
                let Some((_, after)) = rest.split_once(&end) else {
                    return false;
                };
                format!("{before}{after}")
            } else {
                source
            };
            ![
                ["command", "::new"].concat(),
                ["proc::", "cmd("].concat(),
                ["run_", "capture"].concat(),
                [".spa", "wn("].concat(),
                ["portable", "_pty"].concat(),
                ["std::", "process"].concat(),
            ]
            .iter()
            .any(|token| outside.contains(token))
        }
        // Check whole-file scanning, case folding, exact relative paths and marker counts.
        for token in [
            ["Command", "::new"].concat(),
            ["proc::", "cmd("].concat(),
            ["run_", "capture"].concat(),
            [".spa", "wn("].concat(),
            ["portable", "_pty"].concat(),
            ["std::", "process"].concat(),
        ] {
            assert!(!check(
                Path::new("nested/test.rs"),
                &format!(
                    "#[cfg(test)]\nmod tests {{ {} }}",
                    token.to_ascii_uppercase()
                )
            ));
        }
        for (file, needle) in [
            ("wsl.rs", ["wsl", ".exe"].concat()),
            ("devservers.rs", ["netstat", ".exe"].concat()),
        ] {
            assert!(check(Path::new(file), &needle));
            assert!(!check(&Path::new("nested").join(file), &needle));
        }
        let begin = ["// BEGIN PRODUCTION ", "PROC RUNNER"].concat();
        let end = ["// END PRODUCTION ", "PROC RUNNER"].concat();
        assert!(check(Path::new("mod.rs"), &format!("{begin}\n{end}")));
        for source in [
            String::new(),
            format!("{begin}\n{begin}\n{end}"),
            format!("{begin}\n{end}\n{end}"),
            format!("{end}\n{begin}"),
        ] {
            assert!(!check(Path::new("mod.rs"), &source));
        }
        fn scan(root: &Path, path: &Path) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(root, &path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                assert!(
                    check(path.strip_prefix(root).unwrap(), &source),
                    "process outside runner: {}",
                    path.display()
                );
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ops");
        scan(&root, &root);
    }
}
