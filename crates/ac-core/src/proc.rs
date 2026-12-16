use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Windows `CREATE_NO_WINDOW`: a console program started by a GUI app gets no console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Writes all of `buf`, adding to `sent` every byte the sink took, so that a failure tells whether anything went out
/// (`write_all` does not say).
pub(crate) fn write_counted(
    sink: &mut impl std::io::Write,
    mut buf: &[u8],
    sent: &mut usize,
) -> std::io::Result<()> {
    while !buf.is_empty() {
        match sink.write(buf) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(n) => {
                *sent += n;
                buf = &buf[n..];
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Owns a Windows job, ending all assigned descendants when it closes, even after the root exits.
/// Assignment is best effort: restricted hosts can refuse jobs without preventing a CLI from starting.
#[derive(Default)]
pub(crate) struct JobGuard {
    #[cfg(windows)]
    handle: Option<std::os::windows::io::OwnedHandle>,
}

impl JobGuard {
    pub(crate) fn new(_child: &Child) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            Self::from_handle(_child.as_raw_handle())
        }
        #[cfg(not(windows))]
        Self::default()
    }

    #[cfg(windows)]
    pub(crate) fn from_handle(child: std::os::windows::io::RawHandle) -> Self {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // SAFETY: null security/name create an unnamed, non-inheritable job. OwnedHandle closes it once.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            tracing::debug!(error = %std::io::Error::last_os_error(), "could not create process job");
            return Self::default();
        }
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the information pointer and size match the selected information class; both handles are live.
        let configured = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of_val(&limits) as u32,
            ) != 0
                && AssignProcessToJobObject(job.as_raw_handle(), child) != 0
        };
        if !configured {
            tracing::debug!(error = %std::io::Error::last_os_error(), "could not assign process job");
            return Self::default();
        }
        Self { handle: Some(job) }
    }

    /// Returns whether the job was available; callers retain their platform fallback otherwise.
    pub(crate) fn close(&mut self) -> bool {
        #[cfg(windows)]
        {
            self.handle.take().is_some()
        }
        #[cfg(not(windows))]
        false
    }

    fn terminate_capture(&mut self, child: &mut Child) {
        #[cfg(windows)]
        if let Some(job) = &self.handle {
            use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
            use std::time::{Duration, Instant};
            use windows_sys::Win32::System::{
                JobObjects::TerminateJobObject,
                Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
            };

            let handle = job.as_raw_handle();
            // Keep handles to the descendants so their termination can be awaited even after they leave the job list.
            let processes: Vec<_> = job_query::ids(handle)
                .into_iter()
                .filter_map(|pid| {
                    // SAFETY: a non-null return is a newly owned process handle.
                    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
                    (!process.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(process) })
                })
                .collect();
            // SAFETY: the handle belongs to this capture's job and is live throughout cleanup.
            if unsafe { TerminateJobObject(handle, 1) } != 0 {
                let deadline = Instant::now() + Duration::from_secs(2);
                // The root and its descendants share one 2 s budget; nothing here waits longer.
                let root = child.as_raw_handle();
                for process in processes.iter().map(|p| p.as_raw_handle()).chain([root]) {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    // SAFETY: each handle is live (owned above, or the child's own) and has SYNCHRONIZE access.
                    unsafe { WaitForSingleObject(process, remaining.as_millis() as u32) };
                }
                self.close();
                // Never block past the budget: TerminateProcess the root if it still runs, then reap without waiting.
                if !matches!(child.try_wait(), Ok(Some(_))) {
                    let _ = child.kill();
                    let _ = child.try_wait();
                }
                return;
            }
        }
        // ponytail: this fallback (no job handle, or TerminateJobObject failed) is main's old path and can still wait
        // on the child without a cap; bound it too if that is ever seen hanging.
        if self.close() {
            let _ = child.wait();
        } else {
            kill_tree(child);
        }
    }

    #[cfg(windows)]
    pub(crate) fn is_assigned(&self) -> bool {
        self.handle.is_some()
    }

    /// What the job's processes use now (S-VM-4). `None` when no job is assigned, when nothing in it runs any more, when
    /// Windows refuses the query, and off Windows. Read-only: nothing is started or stopped.
    pub(crate) fn usage(&self) -> Option<JobUsage> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            job_query::usage(self.handle.as_ref()?.as_raw_handle())
        }
        #[cfg(not(windows))]
        None
    }

    /// The ids of the processes the job holds now (M27-T02). `None`: the program is in no job, or the job cannot be read.
    pub(crate) fn ids(&self) -> Option<Vec<u32>> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            let ids = job_query::ids(self.handle.as_ref()?.as_raw_handle());
            (!ids.is_empty()).then_some(ids)
        }
        #[cfg(not(windows))]
        None
    }

    #[cfg(all(windows, test))]
    pub(crate) fn usage_with_ram(
        &self,
        ids: impl FnOnce(windows_sys::Win32::Foundation::HANDLE) -> Vec<u32>,
        working_set: impl FnMut(windows_sys::Win32::Foundation::HANDLE, u32) -> Option<u64>,
    ) -> Option<JobUsage> {
        use std::os::windows::io::AsRawHandle;
        job_query::usage_with_ram(self.handle.as_ref()?.as_raw_handle(), ids, working_set)
    }
}

/// What the processes of one job use now (S-VM-4): the whole tree, the root and everything it started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobUsage {
    /// CPU time of the job since it was made, in 100 ns ticks: user + kernel, ended processes included.
    pub cpu_100ns: u64,
    /// Working set of the processes that run now, in bytes.
    pub ram_bytes: u64,
    /// How many processes run now.
    pub processes: u32,
    /// The ids of the processes that run now (S-OPS-11: which session owns a listening port).
    pub pids: Vec<u32>,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        self.close();
    }
}

/// The job queries of [`JobGuard::usage`]. windows-sys 0.61 has no `JOBOBJECT_MEMORY_USAGE_INFORMATION`, so the RAM is
/// the sum of the working sets of the processes the job lists (`K32GetProcessMemoryInfo`, feature
/// `Win32_System_ProcessStatus`, ARCHITECTURE §1).
#[cfg(windows)]
mod job_query {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

    use windows_sys::Win32::Foundation::{
        GetLastError, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::JobObjects::{
        IsProcessInJob, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
        QueryInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_BASIC_PROCESS_ID_LIST,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };

    use super::JobUsage;

    /// Ids the first query makes room for: more than most trees hold.
    const FIRST_IDS: usize = 64;
    /// The most any query may ask room for, so a wrong answer cannot make an endless allocation.
    const MOST_IDS: usize = 16 * 1024;

    /// The accounting of `job` and the working set of each process it holds; `None` when the query fails or nothing in
    /// the job runs.
    pub(super) fn usage(job: RawHandle) -> Option<JobUsage> {
        usage_with_ram(job, ids, working_set)
    }

    pub(super) fn ids(job: RawHandle) -> Vec<u32> {
        process_ids(job, FIRST_IDS)
    }

    pub(super) fn usage_with_ram(
        job: RawHandle,
        ids: impl FnOnce(RawHandle) -> Vec<u32>,
        mut working_set: impl FnMut(RawHandle, u32) -> Option<u64>,
    ) -> Option<JobUsage> {
        let mut basic = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: `job` is the live handle of a job its caller owns; the buffer is a writable
        // JOBOBJECT_BASIC_ACCOUNTING_INFORMATION and the length passed is its size, as this information class needs.
        let ok = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectBasicAccountingInformation,
                std::ptr::from_mut(&mut basic).cast(),
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        // SAFETY: field reads only, no union: plain integers of a struct that the call above filled in.
        let (user, kernel, processes) = (
            basic.TotalUserTime,
            basic.TotalKernelTime,
            basic.ActiveProcesses,
        );
        if ok == 0 || processes == 0 {
            return None;
        }
        let ticks = |time: i64| u64::try_from(time).unwrap_or(0);
        let ids = ids(job);
        if ids.is_empty() {
            return None;
        }
        let ram_bytes = ids.iter().try_fold(0u64, |total, pid| {
            Some(total.saturating_add(working_set(job, *pid)?))
        })?;
        Some(JobUsage {
            cpu_100ns: ticks(user).saturating_add(ticks(kernel)),
            ram_bytes,
            processes,
            pids: ids,
        })
    }

    /// The ids of the processes in `job` now. A job that holds more than the room made says how many (the answer
    /// `ERROR_MORE_DATA`): the query is made again with room for them. Empty when the query fails.
    pub(super) fn process_ids(job: RawHandle, first_room: usize) -> Vec<u32> {
        let mut room = first_room;
        for _ in 0..3 {
            let Some((listed, held)) = ids_in(job, room) else {
                return Vec::new();
            };
            if held <= room && listed.len() == held {
                return listed;
            }
            if room >= MOST_IDS {
                return Vec::new();
            }
            room = held.saturating_add(16).min(MOST_IDS);
        }
        Vec::new()
    }

    /// One try at the list of `job` with room for `room` ids: the ids that fit and how many processes the job holds.
    /// `None` when the query fails; `ERROR_MORE_DATA` is no failure, it is how a room too small answers.
    pub(super) fn ids_in(job: RawHandle, room: usize) -> Option<(Vec<u32>, usize)> {
        const FIRST_ID_AT: usize =
            std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
        // u64 words: the list is two u32 counts and then pointer-sized ids, so 8-byte alignment suits all of it.
        let mut buffer =
            vec![0u64; (FIRST_ID_AT + room * std::mem::size_of::<usize>()).div_ceil(8)];
        let list = buffer
            .as_mut_ptr()
            .cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
        // SAFETY: `job` is a live job handle; `list` points to `buffer.len() * 8` writable, 8-aligned bytes, and that
        // is the length passed.
        let ok = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectBasicProcessIdList,
                list.cast(),
                (buffer.len() * 8) as u32,
                std::ptr::null_mut(),
            )
        };
        // SAFETY: a plain call, made before anything else can change the last error of this thread.
        let too_small = ok == 0 && unsafe { GetLastError() } == ERROR_MORE_DATA;
        if ok == 0 && !too_small {
            return None;
        }
        // SAFETY: the call wrote both counts at the start of the buffer (also when it answered ERROR_MORE_DATA); plain
        // u32 fields, no union.
        let (held, listed) = unsafe {
            (
                (*list).NumberOfAssignedProcesses as usize,
                (*list).NumberOfProcessIdsInList as usize,
            )
        };
        // SAFETY: the ids start at the field's offset inside the buffer; the call wrote `listed` of them there, and
        // the room made for `room` bounds that, so no read leaves the buffer.
        let ids = unsafe {
            std::slice::from_raw_parts(
                std::ptr::addr_of!((*list).ProcessIdList).cast::<usize>(),
                listed.min(room),
            )
        };
        Some((
            ids.iter()
                .filter_map(|&id| u32::try_from(id).ok())
                .collect(),
            held,
        ))
    }

    /// The working set of process `pid` in bytes. A process that ended between the list and this read is gone and
    /// counts 0, and so does a pid a process outside `job` has taken since. `None` only when a living process of `job`
    /// cannot be read (access denied, a failed query): the job's RAM is then unknown.
    // ponytail: a page shared by two processes counts in both. Count exactly if it ever shows.
    pub(super) fn working_set(job: RawHandle, pid: u32) -> Option<u64> {
        // SAFETY: a plain call; a null result is handled, and any other handle is owned below.
        let mut process = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        // ponytail: a process whose DACL refuses SYNCHRONIZE is read without it (a failed wait then means "not ended",
        // so a failed read stays unknown, as before); no test builds such a DACL.
        // SAFETY: plain calls, right after the failed open.
        if process.is_null() && unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
            process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        }
        if process.is_null() {
            // SAFETY: a plain call, right after the failed open.
            return (unsafe { GetLastError() } == ERROR_INVALID_PARAMETER).then_some(0);
        }
        // SAFETY: `process` is a live handle that nothing else owns; OwnedHandle closes it once.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        // The signaled state, not the exit code (an exit code may be 259 = STILL_ACTIVE), says it ended. Asked again
        // after a failed read: a process that ended in between is gone, a living one that cannot be read is unknown.
        // SAFETY: the handle is live; a zero timeout never blocks (without SYNCHRONIZE the call fails: not ended).
        let ended = || unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } == WAIT_OBJECT_0;
        let gone_or_unknown = || ended().then_some(0);
        if ended() {
            return Some(0);
        }
        let mut inside = 0;
        // SAFETY: both handles are live (`job` is its caller's) and `inside` is a writable BOOL.
        let asked = unsafe { IsProcessInJob(process.as_raw_handle(), job, &mut inside) };
        if asked == 0 {
            return gone_or_unknown();
        }
        if inside == 0 {
            return Some(0);
        }
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        // SAFETY: the handle is live; `counters` is a writable PROCESS_MEMORY_COUNTERS and `cb` is its size.
        let ok =
            unsafe { K32GetProcessMemoryInfo(process.as_raw_handle(), &mut counters, counters.cb) };
        if ok == 0 {
            return gone_or_unknown();
        }
        // SAFETY: field read only, no union: a usize that the successful call filled in.
        Some(counters.WorkingSetSize as u64)
    }
}

/// The only way the core starts a process (git, version probes, agents, editors):
/// no console window on Windows, stdin closed.
pub fn cmd(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Set to `1` in the environment of every agent CLI the core starts (a chat or terminal agent, the commit message, ledger
/// draft and branch name recipes, the sign-in, the status and version probes): cmd.exe and the program search of Windows then
/// leave the current folder (a worker's checkout) out of the search for a bare program name. The npm shim of an agent is a
/// `.cmd` that runs `node` through cmd.exe, which looks in the current folder first. It is set after the user's own
/// environment, which does not take it back, and the agent's child processes inherit it.
pub(crate) const NO_CWD_SEARCH: &str = "NoDefaultCurrentDirectoryInExePath";

/// Finds a file on PATH, including npm's `.cmd` shims on Windows. An explicit path is never searched on PATH, and only a full
/// path is one: a relative path finds nothing.
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    resolve_in(
        program,
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("PATHEXT").as_deref(),
    )
}

/// Checks only the first command-line word against files and the supplied search path; never runs it.
pub fn app_command_check(command: &str, path: Option<&OsStr>, pathext: Option<&OsStr>) -> bool {
    let command = command.trim_start();
    let program = if let Some(quote) = command.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let rest = &command[quote.len_utf8()..];
        let Some(end) = rest.find(quote) else {
            return false;
        };
        if rest[end + quote.len_utf8()..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace())
        {
            return false;
        }
        &rest[..end]
    } else {
        command.split_whitespace().next().unwrap_or_default()
    };
    let program_path = Path::new(program);
    if program_path.is_absolute() {
        return program_path.is_file();
    }
    if program.contains(['\\', '/'])
        || program_path.components().count() != 1
        || program_path.file_name().is_none()
    {
        return false;
    }
    let path = path.and_then(|path| {
        std::env::join_paths(std::env::split_paths(path).filter(|dir| dir.is_absolute())).ok()
    });
    resolve_in(
        program,
        path.as_deref().filter(|path| !path.is_empty()),
        pathext,
    )
    .is_some()
}

/// [`resolve_program`] in the PATH given: `shell_wrappers` looks past Termplex's own wrapper folders with it.
pub(crate) fn resolve_in(
    program: &str,
    path: Option<&OsStr>,
    _pathext: Option<&OsStr>,
) -> Option<PathBuf> {
    if program.contains(['\\', '/']) {
        // A relative path is read against the folder of the process (a checkout, for a worker), as an empty or relative
        // entry of PATH is: it names no program (the same rule as `app_command_check`).
        let program = Path::new(program);
        return (program.is_absolute() && program.is_file()).then(|| program.to_path_buf());
    }
    if program.is_empty() {
        return None;
    }
    #[cfg(windows)]
    let extensions = _pathext
        .unwrap_or_else(|| OsStr::new(".COM;.EXE;.BAT;.CMD"))
        .to_string_lossy();
    // An empty or relative entry of PATH is the current folder of the process (a checkout, for a worker), not a place a CLI
    // is installed (the same rule as `app_command_check`).
    for dir in std::env::split_paths(path?).filter(|dir| dir.is_absolute()) {
        let candidate = dir.join(program);
        if (!cfg!(windows) || Path::new(program).extension().is_some()) && candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        for extension in extensions.split(';').filter(|ext| !ext.is_empty()) {
            let mut name = std::ffi::OsString::from(program);
            name.push(extension);
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// [`resolve_program`] for a configured path or a default name, or the "not found" error the chat shows as
/// `notice.cli_missing` (its kind is `NotFound`).
pub(crate) fn find_cli(program: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let name = program.as_ref().to_string_lossy();
    // A test that forgot claude_path/codex_path would start the user's real CLI with the user's login.
    // Opt in: AC_LIVE=1 (live agent tests) or AC_ALLOW_PATH_CLI=1 (the PATH lookup test's child process).
    #[cfg(any(test, feature = "testing"))]
    if !name.contains(['\\', '/'])
        && !["AC_LIVE", "AC_ALLOW_PATH_CLI"]
            .iter()
            .any(|var| std::env::var_os(var).is_some_and(|value| value == "1"))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "testing build: the {name} CLI is never taken from PATH; set its path in the test"
            ),
        ));
    }
    resolve_program(&name).ok_or_else(|| cli_not_found(&name))
}

pub(crate) fn cli_not_found(program: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("{program} CLI not found on PATH. Install it or set its path in Settings."),
    )
}

/// portable-pty does not use std's batch-file handling. Only PTY login, with fixed literal arguments, needs a shell: the
/// system's `cmd.exe` by its full path, as the diagnostics start it, because portable-pty looks a bare name up in every entry
/// of PATH, an empty or relative one too (a folder read against the folder of the app).
pub fn pty_cli_argv(program: &Path, args: &[&str]) -> (String, Vec<String>) {
    let program = program.to_string_lossy().into_owned();
    let batch = cfg!(windows)
        && Path::new(&program)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    if batch {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        (
            root.join("System32")
                .join("cmd.exe")
                .to_string_lossy()
                .into_owned(),
            ["/D", "/C", &program]
                .into_iter()
                .chain(args.iter().copied())
                .map(String::from)
                .collect(),
        )
    } else {
        (program, args.iter().map(|arg| (*arg).into()).collect())
    }
}

/// Ends a child together with what it started (on Windows `taskkill /T`, including node children of CLI shims).
pub fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    let _ = cmd("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

/// Route redacted child-process failure output to the application log file only.
pub const PRIVATE_PROCESS_OUTPUT_TARGET: &str = "ac_core::private_process_output";

pub(crate) fn warn_process_output(operation: &str, output: &str) {
    // Mask before taking the tail so a truncated credential cannot lose its identifying prefix.
    let output = crate::redact::redact(output);
    let start = output.ceil_char_boundary(output.len().saturating_sub(2 * 1024));
    tracing::warn!(
        target: PRIVATE_PROCESS_OUTPUT_TARGET,
        operation,
        output = ?&output[start..],
        "child process reported a failure"
    );
}

pub(crate) fn process_exit_error(
    code: crate::error::ErrorCode,
    operation: &str,
    exit_code: Option<i32>,
    stderr: &str,
) -> crate::CoreError {
    warn_process_output(operation, stderr);
    let detail = match exit_code {
        Some(exit_code) => format!("{operation} failed (exit code {exit_code})."),
        None => format!("{operation} failed (no exit code)."),
    };
    crate::CoreError::coded(code, detail)
}

/// What a command printed and whether it succeeded.
pub struct Captured {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

const CAPTURE_LIMIT: usize = 16 * 1024 * 1024;

pub(crate) enum StdinCaptureError {
    NotStarted,
    Interrupted,
}

/// Captures output while delivering bytes to stdin under the same deadline. A successful exit requires all bytes sent.
pub(crate) fn run_capture_with_stdin(
    command: Command,
    timeout: std::time::Duration,
    input: &[u8],
) -> std::result::Result<(Captured, Option<i32>), StdinCaptureError> {
    if input.len() > CAPTURE_LIMIT {
        return Err(StdinCaptureError::NotStarted);
    }
    let mut started = false;
    let captured = run_capture_inner(
        command,
        timeout,
        Some(input),
        || Ok(Some(())),
        |_| started = true,
        |mut command| command.spawn(),
    );
    captured.ok().flatten().ok_or(if started {
        StdinCaptureError::Interrupted
    } else {
        StdinCaptureError::NotStarted
    })
}

/// Runs a command for at most `timeout` and captures up to 16 MiB per stream.
/// Startup failure, timeout, pipe errors and oversized output return `None`.
pub fn run_capture(command: Command, timeout: std::time::Duration) -> Option<Captured> {
    run_capture_with_code(command, timeout).map(|(captured, _)| captured)
}

pub(crate) fn run_capture_with_code(
    command: Command,
    timeout: std::time::Duration,
) -> Option<(Captured, Option<i32>)> {
    run_capture_guarded(
        command,
        timeout,
        || Ok(Some(())),
        |_| {},
        |mut command| command.spawn(),
    )
    .ok()
    .flatten()
}

/// Decide at the spawn boundary and release the caller's guard before collecting output.
pub(crate) fn run_capture_guarded<G>(
    command: Command,
    timeout: std::time::Duration,
    ready: impl FnOnce() -> crate::Result<Option<G>>,
    spawned: impl FnOnce(&mut G),
    spawn: impl FnOnce(Command) -> std::io::Result<Child>,
) -> crate::Result<Option<(Captured, Option<i32>)>> {
    run_capture_inner(command, timeout, None, ready, spawned, spawn)
}

fn run_capture_inner<G>(
    mut command: Command,
    timeout: std::time::Duration,
    input: Option<&[u8]>,
    ready: impl FnOnce() -> crate::Result<Option<G>>,
    spawned: impl FnOnce(&mut G),
    spawn: impl FnOnce(Command) -> std::io::Result<Child>,
) -> crate::Result<Option<(Captured, Option<i32>)>> {
    let deadline = std::time::Instant::now() + timeout;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let input = input
        .map(|bytes| capture_stdin(&mut command).map(|writer| (writer, bytes)))
        .transpose()
        .map_err(|_| crate::CoreError::Process("remote command stdin unavailable".into()))?;
    let Some(mut guard) = ready()? else {
        return Ok(None);
    };
    if input.is_some() && std::time::Instant::now() >= deadline {
        return Err(crate::CoreError::DeadlineExceeded);
    }
    let child = spawn(command);
    if child.is_ok() {
        spawned(&mut guard);
    }
    drop(guard);
    let child = child
        .map_err(|_| crate::CoreError::Process("remote command failed or timed out".into()))?;
    capture_child(child, deadline, input)
        .map(Some)
        .ok_or_else(|| crate::CoreError::Process("remote command failed or timed out".into()))
}

#[cfg(windows)]
fn capture_stdin(command: &mut Command) -> std::io::Result<impl std::io::Write> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;

    // This API also accepts anonymous pipe handles. Only the app's write end changes mode.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        #[link_name = "SetNamedPipeHandleState"]
        fn set_named_pipe_handle_state(
            pipe: HANDLE,
            mode: *const u32,
            max_count: *const u32,
            timeout: *const u32,
        ) -> i32;
    }
    const PIPE_NOWAIT: u32 = 1;
    let (reader, writer) = std::io::pipe()?;
    // SAFETY: writer owns a live, writable pipe handle. The mode is read only during the call.
    if unsafe {
        set_named_pipe_handle_state(
            writer.as_raw_handle(),
            &PIPE_NOWAIT,
            std::ptr::null(),
            std::ptr::null(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    command.stdin(reader);
    Ok(writer)
}

#[cfg(unix)]
fn capture_stdin(command: &mut Command) -> std::io::Result<impl std::io::Write> {
    let (reader, writer) = std::os::unix::net::UnixStream::pair()?;
    writer.set_nonblocking(true)?;
    command.stdin(std::os::fd::OwnedFd::from(reader));
    Ok(writer)
}

fn capture_child(
    mut child: Child,
    deadline: std::time::Instant,
    mut input: Option<(impl std::io::Write, &[u8])>,
) -> Option<(Captured, Option<i32>)> {
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    fn drain(
        pipe: impl Read + Send + 'static,
        failed: &Arc<AtomicBool>,
    ) -> mpsc::Receiver<Option<String>> {
        let (tx, rx) = mpsc::channel();
        let failed = Arc::clone(failed);
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = pipe.take(CAPTURE_LIMIT as u64 + 1).read_to_end(&mut bytes);
            let captured = (read.is_ok() && bytes.len() <= CAPTURE_LIMIT)
                .then(|| String::from_utf8_lossy(&bytes).into_owned());
            if captured.is_none() {
                failed.store(true, Ordering::Relaxed);
            }
            let _ = tx.send(captured);
        });
        rx
    }
    let mut job = JobGuard::new(&child);
    let captured = (|| {
        let failed = Arc::new(AtomicBool::new(false));
        let stdout = drain(child.stdout.take()?, &failed);
        let stderr = drain(child.stderr.take()?, &failed);
        if input.as_ref().is_some_and(|(_, bytes)| bytes.is_empty()) {
            input = None;
        }
        let mut delivered = input.is_none();
        let mut write_failed = false;
        let status = loop {
            if let Some(status) = child.try_wait().ok()? {
                break status;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || failed.load(Ordering::Relaxed) {
                return None;
            }
            if let Some((writer, bytes)) = input.as_mut().filter(|_| !write_failed) {
                // A Windows pipe can report zero for a write larger than its available buffer.
                let chunk = &bytes[..bytes.len().min(4096)];
                match writer.write(chunk) {
                    Ok(0) => {}
                    Ok(sent) => {
                        *bytes = &bytes[sent..];
                        if bytes.is_empty() {
                            delivered = true;
                            input = None;
                        }
                        continue;
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                        ) => {}
                    Err(_) => write_failed = true,
                }
            }
            let poll_ms = if input.is_some() && !write_failed {
                2
            } else {
                10
            };
            std::thread::sleep(remaining.min(Duration::from_millis(poll_ms)));
        };
        let collect = |reader: mpsc::Receiver<Option<String>>| {
            reader
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .ok()
                .flatten()
        };
        Some((
            Captured {
                success: status.success() && delivered,
                stdout: collect(stdout)?,
                stderr: collect(stderr)?,
            },
            status.code().filter(|&code| code != 0 || delivered),
        ))
    })();
    if captured.is_none() {
        // Stop the transport before closing an incomplete message with EOF.
        job.terminate_capture(&mut child);
    }
    captured
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn warn_process_output_redacts() {
        let token = "x".repeat(3 * 1024);
        let output = format!("token={token}\nfatal: not a git repository (exit 128)");
        let events = crate::hosts::gate::log_capture::capture(|| {
            warn_process_output("Git status", &output);
        });

        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event.target, PRIVATE_PROCESS_OUTPUT_TARGET);
        assert_eq!(event.fields["operation"], "Git status");
        let expected = format!(
            "{:?}",
            "token=[redacted]\nfatal: not a git repository (exit 128)"
        );
        assert!(
            event.fields["output"] == expected,
            "mask a secret that crosses the original 2 KiB boundary and retain the git error",
        );
    }

    #[test]
    fn capture_rejects_oversized_output_on_either_pipe() {
        for (stream, overflow) in [("stdout", true), ("stderr", true), ("stderr", false)] {
            let mut command = cmd(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "proc::tests::capture_output_fixture",
                    "--nocapture",
                ])
                .env("AC_CAPTURE_TEST_STREAM", stream)
                .env("AC_CAPTURE_TEST_OVERFLOW", if overflow { "1" } else { "0" });
            let result = run_capture(command, std::time::Duration::from_secs(15));
            if overflow {
                assert!(result.is_none(), "{stream} overflow must fail capture");
            } else {
                let captured = result.expect("output at the limit must be preserved");
                assert!(captured.success);
                assert_eq!(captured.stderr.len(), 16 * 1024 * 1024);
            }
        }
    }

    #[test]
    fn capture_output_fixture() {
        use std::io;
        let mut stream: Box<dyn io::Write> =
            match std::env::var("AC_CAPTURE_TEST_STREAM").as_deref() {
                Ok("stdout") => Box::new(io::stdout().lock()),
                Ok("stderr") => Box::new(io::stderr().lock()),
                _ => return,
            };
        let chunk = [b'x'; 4096];
        for _ in 0..4096 {
            if stream.write_all(&chunk).is_err() {
                return;
            }
        }
        if std::env::var("AC_CAPTURE_TEST_OVERFLOW").as_deref() == Ok("1") {
            let _ = stream.write_all(b"x");
        }
    }

    // S-SE-10: neither explicit relative paths nor relative PATH entries use the CWD.
    #[test]
    fn se_app_command_check_ignores_cwd() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        std::fs::write(dir.path().join("only.cmd"), "").unwrap();
        let relative = dir.path().strip_prefix(&cwd).unwrap();
        let program = relative.join("only.cmd");
        assert!(!app_command_check(program.to_str().unwrap(), None, None));
        let path = std::env::join_paths([relative]).unwrap();
        assert!(!app_command_check(
            "only",
            Some(&path),
            Some(OsStr::new(".CMD"))
        ));
        let file = tempfile::Builder::new()
            .suffix(".exe")
            .tempfile_in(&cwd)
            .unwrap();
        let name = file.path().file_name().unwrap().to_str().unwrap();
        assert!(!app_command_check(name, None, None));
    }

    // S-SE-10: the bare name must find the extension-only file via PATHEXT.
    #[cfg(windows)]
    #[test]
    fn se_app_command_check_extension_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("only.cmd"), "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert!(app_command_check(
            "only",
            Some(&path),
            Some(OsStr::new(".CMD"))
        ));
    }

    // S-SE-10: checking a command never executes the file or consults ambient PATH.
    #[test]
    fn se_app_command_check_paths_and_arguments() {
        let dir = tempfile::Builder::new()
            .prefix("tools with spaces")
            .tempdir()
            .unwrap();
        for name in ["tool.exe", "tool2.cmd", "tool", "tool2"] {
            std::fs::write(dir.path().join(name), "not executable content").unwrap();
        }
        let path = std::env::join_paths([dir.path()]).unwrap();
        let extensions = Some(OsStr::new(".EXE;.CMD"));
        for command in [
            "tool".to_owned(),
            "tool2 --x".to_owned(),
            format!("\"{}\" a", dir.path().join("tool.exe").display()),
        ] {
            assert!(
                app_command_check(&command, Some(&path), extensions),
                "{command}"
            );
        }
        for command in ["missing", "", "  ", "\"\" a", "\"unclosed"] {
            assert!(
                !app_command_check(command, Some(&path), extensions),
                "{command}"
            );
        }
        assert!(!app_command_check("tool", None, extensions));
        assert!(app_command_check(
            &format!("\"{}\" a", dir.path().join("tool.exe").display()),
            None,
            None
        ));
        assert!(!app_command_check(
            &format!("\"{}\"", dir.path().display()),
            None,
            None
        ));
    }

    // S-SE-15: a stuck probe and its child must end well before the child finishes naturally.
    #[cfg(windows)]
    #[test]
    fn capture_times_out_with_a_running_child() {
        let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut command = cmd(root.join("System32").join("cmd.exe"));
        command.args(["/d", "/c", "ping -n 30 127.0.0.1 >nul"]);
        let timeout = std::time::Duration::from_millis(300);
        let start = std::time::Instant::now();
        let result = run_capture(command, timeout);
        let elapsed = start.elapsed();
        eprintln!("run_capture timeout elapsed: {elapsed:?}");
        assert!(result.is_none(), "a running child must time out");
        assert!(
            elapsed < timeout + std::time::Duration::from_secs(10),
            "capture waited for the running child: {elapsed:?}"
        );
    }

    // S-CH-1, S-AC-7: a CLI whose descendant retains its inherited output pipes.
    #[cfg(windows)]
    pub(crate) fn tree_command(dir: &Path) -> Command {
        let mut command = cmd(std::env::current_exe().unwrap());
        command.args(["--exact", "proc::tests::tree_fixture", "--nocapture"]);
        command.env("AC_TREE_ROOT", dir);
        command
    }

    #[cfg(windows)]
    #[test]
    // The fixture must exit without waiting, reproducing the orphaned-descendant bug.
    #[allow(clippy::zombie_processes)]
    fn tree_fixture() {
        if let Some(dir) = std::env::var_os("AC_TREE_CHILD") {
            std::fs::write(Path::new(&dir).join("pid"), std::process::id().to_string()).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(20));
        } else if let Some(dir) = std::env::var_os("AC_TREE_ROOT") {
            let dir = Path::new(&dir);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !dir.join("go").exists() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "tree fixture: no `go` file after 30 s"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let mut child = cmd(std::env::current_exe().unwrap());
            child.args(["--exact", "proc::tests::tree_fixture", "--nocapture"]);
            child.env_remove("AC_TREE_ROOT").env("AC_TREE_CHILD", dir);
            child.spawn().unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !dir.join("pid").exists() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "tree fixture: no `pid` file after 30 s"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // S-VM-4: with AC_TREE_HOLD the root stays beside its child until `stop` (30 s at most), so a test can read
            // the whole tree while both live.
            if std::env::var_os("AC_TREE_HOLD").is_some() {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !dir.join("stop").exists() && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        }
    }

    #[cfg(windows)]
    pub(crate) fn release_tree(dir: &Path) {
        std::fs::write(dir.join("go"), "").unwrap();
    }

    /// A root and its child in one job, both alive until the job closes (`AC_TREE_HOLD`): the folder of the fixture, the
    /// root, the job and the pid of the child.
    #[cfg(windows)]
    pub(crate) fn held_tree() -> (crate::testing::TestDir, std::process::Child, JobGuard, u32) {
        use std::time::{Duration, Instant};
        let dir = crate::testing::temp_dir();
        let mut root = tree_command(dir.path());
        root.env("AC_TREE_HOLD", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let root = root.spawn().unwrap();
        let job = JobGuard::new(&root);
        assert!(
            job.is_assigned(),
            "no job could be made, so nothing can be measured"
        );
        // The root waits for `go`: its child is born inside the job.
        release_tree(dir.path());
        let deadline = Instant::now() + Duration::from_secs(15);
        let child = loop {
            let text = std::fs::read_to_string(dir.path().join("pid")).unwrap_or_default();
            if let Ok(pid) = text.trim().parse() {
                break pid;
            }
            assert!(
                Instant::now() < deadline,
                "the root did not start its child"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        (dir, root, job, child)
    }

    // S-VM-4: a job reads the usage of its whole tree: the root and what the root started after the job was made.
    #[cfg(windows)]
    #[test]
    fn job_usage_counts_descendants() {
        use std::os::windows::io::AsRawHandle;
        use std::time::{Duration, Instant};
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::IsProcessInJob;
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        let (_dir, mut root, mut job, child) = held_tree();
        // SAFETY: plain call; the handle is checked and closed below.
        let child_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, child) };
        assert!(!child_handle.is_null(), "the child is not running");
        let mut in_job = 0;
        // SAFETY: both handles are live and `in_job` is a writable BOOL.
        let asked = unsafe {
            IsProcessInJob(
                child_handle,
                job.handle.as_ref().unwrap().as_raw_handle(),
                &mut in_job,
            )
        };
        assert!(asked != 0 && in_job != 0, "the child is not in the job");
        // The job also holds a console host for each of the two: at least the root and the child. The CPU time is part
        // of what is waited for: a process that has just started may not have used any yet.
        let deadline = Instant::now() + Duration::from_secs(15);
        let usage = loop {
            let usage = job.usage();
            if let Some(usage) = usage
                .clone()
                .filter(|u| u.processes >= 2 && u.cpu_100ns > 0)
            {
                break usage;
            }
            assert!(
                Instant::now() < deadline,
                "the job never counted the root and its child with CPU time; last reading: {usage:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(usage.ram_bytes > 0, "{usage:?}");

        // Closing the job ends the whole tree and leaves nothing to read.
        assert!(job.close());
        assert!(job.usage().is_none());
        let ended = Instant::now() + Duration::from_secs(5);
        let child_alive = || {
            let mut code = 0;
            // SAFETY: the handle is live and `code` is a writable u32.
            assert_ne!(unsafe { GetExitCodeProcess(child_handle, &mut code) }, 0);
            code == 259
        };
        while (child_alive() || root.try_wait().unwrap().is_none()) && Instant::now() < ended {
            std::thread::sleep(Duration::from_millis(10));
        }
        let (child_left, root_left) = (child_alive(), root.try_wait().unwrap().is_none());
        // SAFETY: the handle is live and not used again.
        unsafe { CloseHandle(child_handle) };
        if root_left {
            let _ = root.kill();
        }
        assert!(!child_left, "the child {child} survived the job");
        assert!(!root_left, "the root survived the job");
    }

    // S-VM-4, S-UB-11 (CEO ruling): a process that exited between the id list and its read is gone, not unknown: the job's
    // RAM is the total of the rest. Only a living process whose numbers cannot be read makes the job unknown.
    #[cfg(windows)]
    #[test]
    fn exited_process_in_list_counts_as_gone() {
        let (_dir, mut root, mut job, child) = held_tree();
        let mut short = cmd("cmd");
        short.args(["/c", "exit"]);
        let mut short = short.spawn().unwrap();
        let gone = short.id();
        short.wait().unwrap();
        drop(short);
        let reading = job.usage_with_ram(
            |_| vec![root.id(), child, gone],
            super::job_query::working_set,
        );
        let ram = reading.map(|u| u.ram_bytes);
        assert!(job.close());
        let _ = root.kill();
        let _ = root.wait();
        assert!(
            ram.is_some_and(|b| b > 0),
            "an exited pid made the job unknown: {ram:?}"
        );
    }

    // S-VM-4, S-UB-11 (CEO ruling): a job member that exited is gone even when its exit code is 259 (STILL_ACTIVE) and a
    // handle still holds it: the signaled state decides, not the exit code.
    #[cfg(windows)]
    #[test]
    fn exited_member_with_code_259_is_gone() {
        use std::os::windows::io::AsRawHandle;
        let mut short = cmd("cmd");
        short.args(["/c", "ping -n 2 127.0.0.1 >nul & exit 259"]);
        let mut short = short.spawn().unwrap();
        let job = JobGuard::new(&short);
        assert_eq!(short.wait().unwrap().code(), Some(259));
        let raw = job.handle.as_ref().unwrap().as_raw_handle();
        let read = job_query::working_set(raw, short.id());
        assert_eq!(read, Some(0), "an exited member counts 0 bytes");
    }

    // S-VM-4: a job that holds more processes than the room made for their ids still lists all of them.
    #[cfg(windows)]
    #[test]
    fn job_process_list_grows_when_the_room_is_too_small() {
        use std::os::windows::io::AsRawHandle;
        let (_dir, mut root, job, _child) = held_tree();
        let raw = job.handle.as_ref().unwrap().as_raw_handle();
        // Room for one id: the answer is "more data", with the ids that fit and how many the job holds.
        let (first, held) = job_query::ids_in(raw, 1).expect("a room too small is an answer");
        assert_eq!(first.len(), 1);
        assert!(held >= 2, "the job holds the root and its child: {held}");
        // The same room, and the query asks again with the room the job named.
        let all = job_query::process_ids(raw, 1);
        assert!(all.len() >= 2, "{all:?}");
        assert!(all.contains(&root.id()), "the root is in the list: {all:?}");
        drop(job);
        let _ = root.wait();
    }

    // S-VM-4: a pid the job lists is read only if that process is still in the job: a pid that ended and was taken by a
    // new process between the list and the open is not ours: it counts 0 (gone), not unknown (CEO ruling, M13-T17).
    #[cfg(windows)]
    #[test]
    fn working_set_skips_a_process_that_is_not_in_the_job() {
        use std::os::windows::io::AsRawHandle;
        let (_dir, mut root, job, child) = held_tree();
        let raw = job.handle.as_ref().unwrap().as_raw_handle();
        let member = job_query::working_set(raw, child);
        assert!(
            member.is_some_and(|bytes| bytes > 0),
            "a member: {member:?}"
        );
        let stranger = job_query::working_set(raw, std::process::id());
        assert!(
            stranger == Some(0),
            "this process is in no such job: {stranger:?}"
        );
        drop(job);
        let _ = root.wait();
    }

    // S-VM-4: a process that sits in no job has no usage to show.
    #[test]
    fn usage_none_when_unassigned() {
        assert!(JobGuard::default().usage().is_none());
    }

    // S-AC-6: the deadline includes EOF on inherited pipes after the CLI exits.
    #[cfg(windows)]
    #[test]
    fn capture_deadline_includes_descendant_pipes() {
        let dir = crate::testing::temp_dir();
        release_tree(dir.path());
        let mut command = tree_command(dir.path());
        command.current_dir(dir.path());
        let start = std::time::Instant::now();
        let result = run_capture(command, std::time::Duration::from_millis(500));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "pipe readers exceeded deadline: {:?}",
            start.elapsed()
        );
        assert!(result.is_none(), "open descendant pipes must time out");
    }

    // S-AC-6
    #[test]
    fn resolve_in_respects_path_order_and_missing_programs() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) {
            "fakecli.EXE"
        } else {
            "fakecli"
        };
        for dir in [&first, &second] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let path = std::env::join_paths([first.path(), second.path()]).unwrap();
        assert_eq!(
            resolve_in("fakecli", Some(&path), None),
            Some(first.path().join(name))
        );
        let reversed = std::env::join_paths([second.path(), first.path()]).unwrap();
        assert_eq!(
            resolve_in("fakecli", Some(&reversed), None),
            Some(second.path().join(name))
        );
        assert_eq!(resolve_in("missing", Some(&path), None), None);
        assert_eq!(resolve_in("fakecli", None, None), None);
        #[cfg(windows)]
        {
            std::fs::remove_file(first.path().join(name)).unwrap();
            std::fs::write(first.path().join("fakecli.CMD"), "").unwrap();
            assert_eq!(
                resolve_in("fakecli", Some(&path), None),
                Some(first.path().join("fakecli.CMD"))
            );
        }
    }

    // S-AC-6 (M10-T27 review, S5): an empty or relative entry of PATH is the folder of the process, a checkout's, not a
    // place a CLI is installed: skipped, as `app_command_check` always did
    #[test]
    fn resolve_in_skips_empty_and_relative_path_entries() {
        // `cargo test` runs in the package's folder: this file is there, and `.`, `""` and `src/..` would "find" it
        let file = "Cargo.toml";
        assert!(
            Path::new(file).is_file(),
            "the test runs in the package folder"
        );
        let elsewhere = tempfile::tempdir().unwrap();
        let relative = std::env::join_paths([
            PathBuf::from(""),
            PathBuf::from("."),
            PathBuf::from("src").join(".."),
        ])
        .unwrap();
        assert_eq!(resolve_in(file, Some(&relative), None), None);
        // the absolute entries after them still count, in their order
        std::fs::write(elsewhere.path().join(file), "").unwrap();
        let mixed = std::env::join_paths([
            PathBuf::from(""),
            PathBuf::from("."),
            elsewhere.path().to_path_buf(),
        ])
        .unwrap();
        assert_eq!(
            resolve_in(file, Some(&mixed), None),
            Some(elsewhere.path().join(file))
        );
    }

    // S-AC-6
    #[test]
    fn resolve_in_uses_explicit_paths_only_when_they_are_files() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("fakecli.cmd");
        std::fs::write(&program, "").unwrap();
        assert_eq!(
            resolve_in(program.to_str().unwrap(), None, None),
            Some(program.clone())
        );
        assert_eq!(resolve_in(dir.path().to_str().unwrap(), None, None), None);
        std::fs::remove_file(&program).unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            resolve_in(program.to_str().unwrap(), Some(&path), None),
            None
        );
    }

    // S-AC-6 (SEC, review of the spawns): an explicit path is a full path. A relative one is read against the folder of the
    // process, a checkout's for a worker, as an empty or relative entry of PATH is: it names no program (`app_command_check`
    // holds to the same rule).
    #[test]
    fn resolve_in_refuses_an_explicit_relative_path() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        let file = dir.path().join("agent.exe");
        std::fs::write(&file, "").unwrap();
        let relative = file.strip_prefix(&cwd).unwrap();
        for explicit in [
            relative.display().to_string(),
            format!(".{}{}", std::path::MAIN_SEPARATOR, relative.display()),
        ] {
            assert!(Path::new(&explicit).is_file(), "{explicit} is a file");
            assert_eq!(resolve_in(&explicit, None, None), None, "{explicit}");
        }
        assert_eq!(
            resolve_in(file.to_str().unwrap(), None, None),
            Some(file.clone()),
            "the same file by its full path is found"
        );
    }

    // S-AC-6
    #[cfg(windows)]
    #[test]
    fn resolve_in_uses_pathext_order_defaults_and_existing_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        for name in ["fakecli.cmd", "fakecli.exe", "fakecli.cmd.exe", "fakecli"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        assert_eq!(
            resolve_in("fakecli", Some(&path), Some(OsStr::new(".CMD;.EXE"))),
            Some(dir.path().join("fakecli.CMD"))
        );
        assert_eq!(
            resolve_in("fakecli", Some(&path), None),
            Some(dir.path().join("fakecli.EXE"))
        );
        assert_eq!(
            resolve_in("fakecli.cmd", Some(&path), Some(OsStr::new(".EXE"))),
            Some(dir.path().join("fakecli.cmd"))
        );
    }

    // S-AC-6
    #[test]
    fn missing_cli_error_is_actionable_and_keeps_the_not_found_kind() {
        let error = cli_not_found("claude");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            error.to_string(),
            "claude CLI not found on PATH. Install it or set its path in Settings."
        );
    }

    // S-AC-6: a testing build never starts the user's real CLI from PATH (500 test sessions did, 18/11).
    #[test]
    fn a_testing_build_never_takes_a_bare_cli_name_from_path() {
        for name in ["claude", "codex", "codex.cmd"] {
            let error = find_cli(name).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
            assert!(
                error.to_string().starts_with("testing build:"),
                "{name}: {error}"
            );
        }
        assert!(find_cli(std::env::current_exe().unwrap()).is_ok());
    }

    // S-AC-6: the npm-installed Codex is `codex.cmd`; a bare `codex` must still start.
    #[cfg(windows)]
    #[test]
    fn a_cmd_shim_on_path_is_found_by_its_bare_name() {
        let dir = crate::testing::temp_dir();
        std::fs::write(dir.path().join("fakecli.cmd"), "@echo fakecli 1.2.3\n").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        let resolved = resolve_in("fakecli", Some(&path), Some(OsStr::new(".CMD"))).unwrap();
        let out = cmd(resolved).output().expect("fakecli starts");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "fakecli 1.2.3");
    }

    // S-AC-6
    #[test]
    fn a_resolved_path_is_direct_and_only_pty_batch_login_uses_cmd() {
        for name in ["codex.exe", "codex.cmd", "codex.BAT"] {
            let path = std::env::temp_dir().join("tools with spaces").join(name);
            assert_eq!(cmd(&path).get_program(), path.as_os_str());
            let (program, args) = pty_cli_argv(&path, &["login"]);
            if cfg!(windows) && name != "codex.exe" {
                // SEC: by its full path (as the diagnostics start it): portable-pty looks a bare name up in every entry of
                // PATH, an empty or relative one too, which is the folder of the app
                let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join("System32")
                    .join("cmd.exe");
                assert_eq!(Path::new(&program), system);
                assert!(system.is_file(), "the system's cmd.exe is a file");
                assert_eq!(args, vec!["/D", "/C", path.to_str().unwrap(), "login"]);
            } else {
                assert_eq!(program, path.to_string_lossy());
                assert_eq!(args, vec!["login"]);
            }
        }
    }
}
