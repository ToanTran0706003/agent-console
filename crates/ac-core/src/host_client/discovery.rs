#[cfg(any(windows, test))]
use crate::{error::ErrorCode, CoreError, Result};
#[cfg(any(windows, test))]
use std::path::Path;
#[cfg(any(windows, test))]
use termplex_host::{protocol::PROTOCOL, security::HostManifest};

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Presence {
    Missing,
    Present,
    Unknown,
}

#[cfg(any(windows, test))]
pub(super) fn check_identity(
    manifest: &HostManifest,
    root: &Path,
    sid: &str,
    session: u32,
) -> Result<()> {
    if manifest.sid != sid || manifest.data_root != root {
        return Err(super::unavailable());
    }
    if manifest.logon_session_id != session {
        return Err(CoreError::coded(
            ErrorCode::HostUnavailable,
            super::FOREIGN_LOGON,
        ));
    }
    Ok(())
}

#[cfg(any(windows, test))]
pub(super) fn may_start(protocol: u32, pipe: Presence, process: Presence) -> Result<bool> {
    if protocol > PROTOCOL {
        return Err(super::protocol_newer());
    }
    Ok(pipe == Presence::Missing && process == Presence::Missing)
}

#[cfg(windows)]
mod windows {
    use super::{check_identity, may_start, Presence};
    use crate::{host_client::HostPaths, Result};
    use std::{
        fs::{self, OpenOptions},
        io::{self, Read},
        os::windows::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::CommandExt,
        },
        path::{Path, PathBuf},
        process::{Child, Stdio},
        ptr::null,
        time::{Duration, Instant},
    };
    use termplex_host::{
        protocol::PROTOCOL,
        security::{create_private_root, open_directories, pipe_name, HostManifest, Identity},
    };
    use windows_sys::Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, ERROR_PATH_NOT_FOUND, ERROR_PIPE_BUSY,
            ERROR_SEM_TIMEOUT, FILETIME, GENERIC_READ, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        Storage::FileSystem::{
            MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_READ, MOVEFILE_WRITE_THROUGH, READ_CONTROL,
        },
        System::{
            Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW},
            Threading::{
                CreateMutexW, GetProcessTimes, OpenMutexW, OpenProcess, ReleaseMutex,
                WaitForSingleObject, CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            },
        },
    };

    const WAIT: Duration = Duration::from_secs(5);
    const POLL: Duration = Duration::from_millis(25);

    #[derive(Clone)]
    pub(in crate::host_client) struct Endpoint {
        pub path: String,
        pub token: String,
        manifest: HostManifest,
    }

    impl Endpoint {
        pub fn verify_peer(&self, pipe: &impl AsRawHandle) -> Result<()> {
            let mut pid = 0;
            if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0
                || pid != self.manifest.pid
                || incarnation(&self.manifest) != Presence::Present
            {
                return Err(super::super::unavailable());
            }
            Ok(())
        }
    }

    pub(in crate::host_client) fn check_logon(paths: &HostPaths) -> Result<()> {
        let root = fs::canonicalize(&paths.root)?;
        manifests(
            &root,
            &Identity::current().map_err(|_| super::super::unavailable())?,
        )?;
        Ok(())
    }

    pub(in crate::host_client) fn discover(
        paths: &HostPaths,
        start: bool,
    ) -> Result<Option<Endpoint>> {
        let root = fs::canonicalize(&paths.root)?;
        let identity = Identity::current().map_err(|_| super::super::unavailable())?;
        manifests(&root, &identity)?;
        let base = root.join("host");
        fs::create_dir_all(&base)?;
        let version = base.join(env!("CARGO_PKG_VERSION"));
        create_private_root(&version).map_err(|_| super::super::unavailable())?;
        let name = pipe_name(&version).map_err(|_| super::super::unavailable())?;
        let pipe = format!(r"\\.\pipe\{name}");
        let _lock = lock(&format!(r"Global\{name}-start"))?;
        let owner = format!(r"Global\{name}");

        let deadline = Instant::now() + WAIT;
        let mut started = None::<Child>;
        loop {
            let observed = manifests(&root, &identity)?;
            let pipe_state = pipe_presence(&pipe);
            let mut live = observed
                .iter()
                .filter(|candidate| candidate.presence != Presence::Missing);
            if let Some(candidate) = live.next() {
                if live.next().is_some() || candidate.manifest.pipe != name {
                    return Err(super::super::unavailable());
                }
                may_start(candidate.manifest.protocol, pipe_state, candidate.presence)?;
                if candidate.presence == Presence::Present && pipe_state == Presence::Present {
                    if candidate.manifest.protocol != PROTOCOL {
                        return Err(super::super::unavailable());
                    }
                    let _dirs = open_directories(&candidate.directory)
                        .map_err(|_| super::super::unavailable())?;
                    let token = read_private(&candidate.directory.join("token"), &identity, 64)?
                        .filter(|bytes| {
                            bytes.len() == 64 && bytes.iter().all(u8::is_ascii_hexdigit)
                        })
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .ok_or_else(super::super::unavailable)?;
                    return Ok(Some(Endpoint {
                        path: pipe,
                        token,
                        manifest: candidate.manifest.clone(),
                    }));
                }
            } else if started.is_none() && may_start(PROTOCOL, pipe_state, owner_presence(&owner))?
            {
                if !start {
                    // Absence of the manifest alone cannot prove how an earlier host ended.
                    return if observed
                        .iter()
                        .any(|candidate| candidate.manifest.pipe == name)
                    {
                        Ok(None)
                    } else {
                        Err(super::super::unavailable())
                    };
                }
                started = Some(start_owner(paths, &version, &name)?);
            }
            if !start
                || Instant::now() >= deadline
                || started
                    .as_mut()
                    .is_some_and(|child| !matches!(child.try_wait(), Ok(None)))
            {
                return Err(super::super::unavailable());
            }
            std::thread::sleep(POLL);
        }
    }

    struct Candidate {
        manifest: HostManifest,
        directory: PathBuf,
        presence: Presence,
    }

    fn manifests(root: &Path, identity: &Identity) -> Result<Vec<Candidate>> {
        let base = root.join("host");
        if !base.try_exists()? {
            return Ok(Vec::new());
        }
        let _base = open_directories(&base).map_err(|_| super::super::unavailable())?;
        let mut found = Vec::new();
        for entry in fs::read_dir(&base)? {
            let entry = entry?;
            if entry.file_name() == "history" || !entry.file_type()?.is_dir() {
                continue;
            }
            let directory = entry.path();
            let dirs = open_directories(&directory).map_err(|_| super::super::unavailable())?;
            let Some(data) = read_private(&directory.join("host.json"), identity, 64 * 1024)?
            else {
                continue;
            };
            identity
                .verify_private(dirs.last().unwrap())
                .map_err(|_| super::super::unavailable())?;
            let manifest: HostManifest =
                serde_json::from_slice(&data).map_err(|_| super::super::unavailable())?;
            check_identity(&manifest, root, &identity.sid, manifest.logon_session_id)?;
            let presence = incarnation(&manifest);
            if presence == Presence::Missing {
                continue;
            }
            check_identity(&manifest, root, &identity.sid, identity.session)?;
            found.push(Candidate {
                manifest,
                directory,
                presence,
            });
        }
        Ok(found)
    }

    fn read_private(path: &Path, identity: &Identity, limit: u64) -> Result<Option<Vec<u8>>> {
        let file = match OpenOptions::new()
            .access_mode(GENERIC_READ | READ_CONTROL)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(super::super::unavailable()),
        };
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(super::super::unavailable());
        }
        identity
            .verify_private(&file)
            .map_err(|_| super::super::unavailable())?;
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(super::super::unavailable());
        }
        Ok(Some(bytes))
    }

    fn incarnation(manifest: &HostManifest) -> Presence {
        if manifest.pid == 0 || manifest.creation_time == 0 {
            return Presence::Unknown;
        }
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                manifest.pid,
            )
        };
        if handle.is_null() {
            return match io::Error::last_os_error().raw_os_error() {
                Some(error) if error == ERROR_INVALID_PARAMETER as i32 => Presence::Missing,
                _ => Presence::Unknown,
            };
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let [mut born, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        if unsafe {
            GetProcessTimes(
                handle.as_raw_handle(),
                &mut born,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            return Presence::Unknown;
        }
        let born = (u64::from(born.dwHighDateTime) << 32) | u64::from(born.dwLowDateTime);
        if born != manifest.creation_time {
            return Presence::Missing;
        }
        match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
            WAIT_TIMEOUT => Presence::Present,
            WAIT_OBJECT_0 => Presence::Missing,
            _ => Presence::Unknown,
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn pipe_presence(path: &str) -> Presence {
        if unsafe { WaitNamedPipeW(wide(path).as_ptr(), 1) } != 0 {
            return Presence::Present;
        }
        match io::Error::last_os_error()
            .raw_os_error()
            .map(|error| error as u32)
        {
            Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => Presence::Missing,
            Some(ERROR_PIPE_BUSY | ERROR_SEM_TIMEOUT) => Presence::Present,
            _ => Presence::Unknown,
        }
    }

    fn owner_presence(name: &str) -> Presence {
        let handle = unsafe { OpenMutexW(PROCESS_SYNCHRONIZE, 0, wide(name).as_ptr()) };
        if !handle.is_null() {
            drop(unsafe { OwnedHandle::from_raw_handle(handle) });
            return Presence::Present;
        }
        match io::Error::last_os_error()
            .raw_os_error()
            .map(|error| error as u32)
        {
            Some(ERROR_FILE_NOT_FOUND) => Presence::Missing,
            _ => Presence::Unknown,
        }
    }

    struct LaunchLock(OwnedHandle);

    impl Drop for LaunchLock {
        fn drop(&mut self) {
            unsafe { ReleaseMutex(self.0.as_raw_handle()) };
        }
    }

    fn lock(name: &str) -> Result<LaunchLock> {
        let handle = unsafe { CreateMutexW(null(), 0, wide(name).as_ptr()) };
        if handle.is_null() {
            return Err(super::super::unavailable());
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        match unsafe { WaitForSingleObject(handle.as_raw_handle(), WAIT.as_millis() as u32) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(LaunchLock(handle)),
            _ => Err(super::super::unavailable()),
        }
    }

    fn start_owner(paths: &HostPaths, version: &Path, pipe: &str) -> Result<Child> {
        let binary = version.join("termplex-host.exe");
        if !binary.try_exists()? {
            let mut source =
                fs::File::open(&paths.binary).map_err(|_| super::super::unavailable())?;
            let temp = version.join(format!(".host-{}.tmp", uuid::Uuid::new_v4()));
            let copy = (|| -> Result<()> {
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)?;
                io::copy(&mut source, &mut file)?;
                file.sync_all()?;
                drop(file);
                let src: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
                let dest: Vec<u16> = binary.as_os_str().encode_wide().chain(Some(0)).collect();
                if unsafe { MoveFileExW(src.as_ptr(), dest.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0
                {
                    return Err(super::super::unavailable());
                }
                Ok(())
            })();
            if copy.is_err() {
                let _ = fs::remove_file(&temp);
            }
            copy?;
        }
        let metadata = fs::symlink_metadata(&binary)?;
        if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(super::super::unavailable());
        }
        crate::proc::cmd(binary)
            .arg("--root")
            .arg(version)
            .arg("--pipe")
            .arg(pipe)
            .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| super::super::unavailable())
    }
}

#[cfg(windows)]
pub(super) use windows::{check_logon, discover, Endpoint};
