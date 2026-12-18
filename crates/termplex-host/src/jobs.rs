use crate::protocol::{ErrorKind, HostError, HostResult};
use std::{
    collections::HashMap,
    io,
    mem::{offset_of, size_of},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::{
        DuplicateHandle, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, ERROR_NO_MORE_FILES, FILETIME,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
            JobObjectBasicProcessIdList, QueryInformationJobObject, TerminateJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST,
        },
        SystemInformation::GetSystemTimePreciseAsFileTime,
        Threading::{
            GetCurrentProcess, GetCurrentProcessId, GetExitCodeProcess, GetProcessId,
            GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        },
    },
};

fn last_error() -> HostError {
    HostError::io(io::Error::last_os_error())
}

pub(crate) struct Job(OwnedHandle);

impl Job {
    pub(crate) fn assign(root: &Process, deny_assignment: bool) -> HostResult<Self> {
        // Default limits leave kill-on-close and breakaway disabled.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(last_error());
        }
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let restricted = if deny_assignment {
            let current = unsafe { GetCurrentProcess() };
            let mut restricted = null_mut();
            if unsafe { DuplicateHandle(current, handle, current, &mut restricted, 0, 0, 0) } == 0 {
                return Err(last_error());
            }
            Some(unsafe { OwnedHandle::from_raw_handle(restricted) })
        } else {
            None
        };
        let assignment = restricted.as_ref().unwrap_or(&job.0);
        if unsafe {
            AssignProcessToJobObject(assignment.as_raw_handle(), root.handle.as_raw_handle())
        } == 0
        {
            return Err(last_error());
        }
        Ok(job)
    }

    pub fn terminate(&self) -> HostResult<()> {
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    fn active(&self) -> HostResult<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        if unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            )
        } == 0
        {
            return Err(last_error());
        }
        Ok(info.ActiveProcesses)
    }

    fn pids(&self) -> HostResult<Vec<u32>> {
        type Pids = JOBOBJECT_BASIC_PROCESS_ID_LIST;
        let mut buffer = vec![0usize; 16];
        loop {
            let info = buffer.as_mut_ptr().cast::<Pids>();
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    info.cast(),
                    (buffer.len() * size_of::<usize>()) as u32,
                    null_mut(),
                )
            };
            if ok != 0 {
                let count = unsafe { (*info).NumberOfProcessIdsInList } as usize;
                let start = offset_of!(Pids, ProcessIdList) / size_of::<usize>();
                return Ok(buffer[start..start + count]
                    .iter()
                    .map(|pid| *pid as u32)
                    .collect());
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return Err(HostError::io(error));
            }
            buffer.resize(buffer.len() * 2, 0);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Identity {
    pid: u32,
    born: u64,
}

#[derive(Clone, Copy)]
struct Lifetime {
    id: Identity,
    died: Option<u64>,
}

impl Lifetime {
    fn owns_child(self, parent_pid: u32, child: Identity, snapshot_time: u64) -> bool {
        parent_pid == self.id.pid
            && child.pid != self.id.pid
            && (self.id.born..=self.died.unwrap_or(snapshot_time)).contains(&child.born)
            && child.born <= snapshot_time
    }
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn lifetime(handle: RawHandle) -> HostResult<Lifetime> {
    let pid = unsafe { GetProcessId(handle) };
    if pid == 0 {
        return Err(last_error());
    }
    let mut born = FILETIME::default();
    let mut died = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let finished = match unsafe { WaitForSingleObject(handle, 0) } {
        WAIT_OBJECT_0 => true,
        WAIT_TIMEOUT => false,
        _ => return Err(last_error()),
    };
    if unsafe { GetProcessTimes(handle, &mut born, &mut died, &mut kernel, &mut user) } == 0 {
        return Err(last_error());
    }
    Ok(Lifetime {
        id: Identity {
            pid,
            born: ticks(born),
        },
        died: finished.then(|| ticks(died)),
    })
}

pub(crate) struct Process {
    handle: OwnedHandle,
    id: Identity,
}

impl Process {
    pub(crate) fn new(handle: OwnedHandle) -> HostResult<Self> {
        let id = lifetime(handle.as_raw_handle())?.id;
        Ok(Self { handle, id })
    }

    pub(crate) fn identity(&self) -> (u32, u64) {
        (self.id.pid, self.id.born)
    }

    pub(crate) fn exit_code(&self, timeout_ms: u32) -> HostResult<Option<i32>> {
        match unsafe { WaitForSingleObject(self.handle.as_raw_handle(), timeout_ms) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0;
                if unsafe { GetExitCodeProcess(self.handle.as_raw_handle(), &mut code) } == 0 {
                    return Err(last_error());
                }
                Ok(Some(code as i32))
            }
            _ => Err(last_error()),
        }
    }

    fn open(pid: u32, access: u32) -> HostResult<Option<Self>> {
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | access,
                0,
                pid,
            )
        };
        if handle.is_null() {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                Ok(None)
            } else {
                Err(HostError::io(error))
            };
        }
        Self::new(unsafe { OwnedHandle::from_raw_handle(handle) }).map(Some)
    }

    fn stop(&self) -> HostResult<()> {
        if self.exit_code(0)?.is_some() {
            return Ok(());
        }
        let Some(target) = Self::open(self.id.pid, PROCESS_TERMINATE)? else {
            return Ok(());
        };
        if target.id == self.id
            && unsafe { TerminateProcess(target.handle.as_raw_handle(), 1) } == 0
        {
            let error = last_error();
            if target.exit_code(0)?.is_none() {
                return Err(error);
            }
        }
        Ok(())
    }
}

fn snapshot() -> HostResult<(u64, Vec<(u32, u32)>)> {
    let mut time = FILETIME::default();
    unsafe { GetSystemTimePreciseAsFileTime(&mut time) };
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut available = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    let mut entries = Vec::new();
    while available != 0 {
        entries.push((entry.th32ProcessID, entry.th32ParentProcessID));
        available = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
        return Err(HostError::io(error));
    }
    Ok((ticks(time), entries))
}

#[derive(Default)]
struct Descendants(HashMap<u32, Process>);

impl Descendants {
    fn refresh(&mut self, root: &Process) -> HostResult<()> {
        let (snapshot_time, entries) = snapshot()?;
        let mut parents = HashMap::new();
        for process in std::iter::once(root).chain(self.0.values()) {
            parents.insert(process.id.pid, lifetime(process.handle.as_raw_handle())?);
        }
        let host = unsafe { GetCurrentProcessId() };
        loop {
            let mut discovered = false;
            for &(pid, parent_pid) in &entries {
                let Some(parent) = parents.get(&parent_pid) else {
                    continue;
                };
                if pid == host || parents.contains_key(&pid) {
                    continue;
                }
                let Some(process) = Process::open(pid, 0)? else {
                    continue;
                };
                let child = lifetime(process.handle.as_raw_handle())?;
                if parent.owns_child(parent_pid, child.id, snapshot_time) {
                    parents.insert(pid, child);
                    self.0.insert(pid, process);
                    discovered = true;
                }
            }
            if !discovered {
                return Ok(());
            }
        }
    }

    fn active(&self) -> HostResult<bool> {
        for process in self.0.values() {
            if process.exit_code(0)?.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(crate) struct Scope {
    pub(crate) root: Process,
    job: Option<Job>,
    descendants: Mutex<Descendants>,
}

impl Scope {
    pub(crate) fn new(root: Process, job: Option<Job>) -> Self {
        Self {
            root,
            job,
            descendants: Mutex::default(),
        }
    }

    pub(crate) fn unjobbed(&self) -> bool {
        self.job.is_none()
    }

    pub(crate) fn job_pids(&self) -> HostResult<Vec<u32>> {
        self.job.as_ref().map_or_else(|| Ok(Vec::new()), Job::pids)
    }
    pub(crate) fn snapshot_before_signal(&self) -> HostResult<()> {
        if let Some(job) = &self.job {
            job.pids().map(|_| ())
        } else {
            self.descendants.lock().unwrap().refresh(&self.root)
        }
    }

    pub(crate) fn refresh(&self) -> HostResult<bool> {
        if let Some(job) = &self.job {
            let root_alive = self.root.exit_code(0)?.is_none();
            return Ok(job.active()? > u32::from(root_alive));
        }
        let mut descendants = self.descendants.lock().unwrap();
        descendants.refresh(&self.root)?;
        descendants.active()
    }

    pub(crate) fn terminate(&self) -> HostResult<()> {
        if let Some(job) = &self.job {
            return job.terminate();
        }
        let mut descendants = self.descendants.lock().unwrap();
        descendants.refresh(&self.root)?;
        for _ in 0..3 {
            self.root.stop()?;
            descendants.refresh(&self.root)?;
            for child in descendants.0.values() {
                child.stop()?;
            }
            if self.root.exit_code(0)?.is_some() && !descendants.active()? {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Err(HostError::new(
            ErrorKind::StillRunning,
            "terminal descendants are still exiting",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Identity, Lifetime};

    #[test]
    fn m34_reused_pid_is_never_a_termination_target() {
        let original = Lifetime {
            id: Identity { pid: 22, born: 100 },
            died: Some(200),
        };
        let mut unrelated_kills = 0;
        for replacement in [
            Identity { pid: 22, born: 300 },
            Identity { pid: 44, born: 350 },
        ] {
            if original.owns_child(22, replacement, 400) {
                unrelated_kills += 1;
            }
        }
        assert_eq!(unrelated_kills, 0);
        assert!(original.owns_child(22, Identity { pid: 44, born: 190 }, 400));
    }
}
