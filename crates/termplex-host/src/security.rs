use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostManifest {
    pub protocol: u32,
    pub pid: u32,
    pub creation_time: u64,
    pub pipe: String,
    pub sid: String,
    pub data_root: PathBuf,
    pub logon_session_id: u32,
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b)
        .fold(0, |diff, (a, b)| std::hint::black_box(diff | (a ^ b)))
        == 0
}

#[cfg(windows)]
pub(crate) use windows::Ownership;
#[cfg(windows)]
pub use windows::{create_private_root, open_directories, pipe_name, Identity};

#[cfg(windows)]
mod windows {
    use super::HostManifest;
    use crate::protocol::{ErrorKind, HostError, HostResult, PROTOCOL};
    use std::ffi::{c_void, OsStr};
    use std::fmt::Write as _;
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read, Write as _};
    use std::mem::{size_of, zeroed};
    use std::os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use std::path::{Component, Path, PathBuf, Prefix};
    use std::ptr::{addr_of, null, null_mut};
    use windows_sys::Win32::{
        Foundation::{
            GetLastError, LocalFree, SetLastError, ERROR_ALREADY_EXISTS, ERROR_INSUFFICIENT_BUFFER,
            ERROR_SUCCESS, FILETIME, GENERIC_WRITE, INVALID_HANDLE_VALUE,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            Cryptography::{
                BCryptGenRandom, BCryptHash, BCRYPT_SHA256_ALG_HANDLE,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            },
            EqualSid, GetAce, GetSecurityDescriptorControl, GetTokenInformation, TokenSessionId,
            TokenUser, ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, SE_DACL_PROTECTED, TOKEN_QUERY,
            TOKEN_USER,
        },
        Storage::FileSystem::{
            CreateDirectoryW, CreateFileW, GetDriveTypeW, MoveFileExW, CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, READ_CONTROL,
        },
        System::{
            Console::SetConsoleCtrlHandler,
            Threading::{CreateMutexW, GetCurrentProcess, GetProcessTimes, OpenProcessToken},
        },
    };

    const DIRECTORY_FLAGS: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;

    struct LocalAllocation(*mut c_void);

    impl Drop for LocalAllocation {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0) };
        }
    }

    pub struct Identity {
        user: Vec<usize>,
        pub sid: String,
        pub session: u32,
    }

    impl Identity {
        pub fn current() -> HostResult<Self> {
            let mut token = null_mut();
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
                return Err(security_error("cannot open host identity"));
            }
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let mut size = 0;
            unsafe {
                GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut size)
            };
            if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER
                || size < size_of::<TOKEN_USER>() as u32
            {
                return Err(security_error("cannot size host identity"));
            }
            let mut user = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
            if unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    user.as_mut_ptr().cast(),
                    size,
                    &mut size,
                )
            } == 0
            {
                return Err(security_error("cannot read host identity"));
            }
            let mut identity = Self {
                user,
                sid: String::new(),
                session: 0,
            };
            let mut sid = null_mut();
            if unsafe { ConvertSidToStringSidW(identity.user_sid(), &mut sid) } == 0 {
                return Err(security_error("cannot format host SID"));
            }
            let _sid = LocalAllocation(sid.cast());
            // Windows SID strings are NUL-terminated ASCII.
            let len = (0..).take_while(|i| unsafe { *sid.add(*i) != 0 }).count();
            identity.sid =
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid, len) });
            if unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenSessionId,
                    (&mut identity.session as *mut u32).cast(),
                    size_of::<u32>() as u32,
                    &mut size,
                )
            } == 0
            {
                return Err(security_error("cannot read host session"));
            }
            Ok(identity)
        }

        fn user_sid(&self) -> PSID {
            unsafe { (*self.user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        }

        fn descriptor(&self, inheritable: bool) -> HostResult<LocalAllocation> {
            let inherit = if inheritable { "OICI" } else { "" };
            let sddl = wide(OsStr::new(&format!(
                "O:{sid}D:P(A;{inherit};GA;;;{sid})",
                sid = self.sid
            )))?;
            let mut descriptor = LocalAllocation(null_mut());
            if unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor.0,
                    null_mut(),
                )
            } == 0
            {
                return Err(security_error("cannot build private host ACL"));
            }
            Ok(descriptor)
        }

        pub fn verify_private(&self, file: &File) -> HostResult<()> {
            let mut owner = null_mut();
            let mut dacl: *mut ACL = null_mut();
            let mut descriptor = LocalAllocation(null_mut());
            let status = unsafe {
                GetSecurityInfo(
                    file.as_raw_handle(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &mut owner,
                    null_mut(),
                    &mut dacl,
                    null_mut(),
                    &mut descriptor.0,
                )
            };
            let mut control = 0;
            let mut revision = 0;
            let mut ace = null_mut();
            if status != ERROR_SUCCESS
                || owner.is_null()
                || dacl.is_null()
                || unsafe {
                    GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision)
                } == 0
                || control & SE_DACL_PROTECTED == 0
                || unsafe { EqualSid(owner, self.user_sid()) } == 0
                || unsafe { (*dacl).AceCount } != 1
                || unsafe { GetAce(dacl, 0, &mut ace) } == 0
            {
                return Err(security_error("host path ACL is not private"));
            }
            let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
            // An ordinary allow ACE has type 0. Check before reading its SID.
            if unsafe { (*ace).Header.AceType } != 0
                || unsafe { EqualSid(addr_of!((*ace).SidStart).cast_mut().cast(), self.user_sid()) }
                    == 0
            {
                return Err(security_error("host path ACL is not private"));
            }
            Ok(())
        }
    }

    impl LocalAllocation {
        fn attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.0,
                bInheritHandle: 0,
            }
        }
    }

    pub(crate) struct Ownership {
        _directories: Vec<File>,
        _mutex: OwnedHandle,
        root: PathBuf,
        pipe_descriptor: LocalAllocation,
        identity: Identity,
        manifest: HostManifest,
    }

    impl Ownership {
        pub(crate) fn acquire(root: &Path, pipe: String) -> HostResult<Self> {
            let directories = open_directories(root)?;
            let identity = Identity::current()?;
            identity.verify_private(directories.last().unwrap())?;
            let root = fs::canonicalize(root).map_err(HostError::io)?;
            let data_root = data_root(&root)?.to_path_buf();
            if pipe != derive_name(&identity.sid, &data_root)? {
                return Err(HostError::new(
                    ErrorKind::Invalid,
                    "host pipe name does not match the data root",
                ));
            }

            let pipe_descriptor = identity.descriptor(false)?;
            let name = wide(OsStr::new(&format!(r"Global\{pipe}")))?;
            unsafe { SetLastError(ERROR_SUCCESS) };
            let mutex = unsafe { CreateMutexW(&pipe_descriptor.attributes(), 0, name.as_ptr()) };
            let status = unsafe { GetLastError() };
            if mutex.is_null() {
                return Err(security_error("cannot open host mutex"));
            }
            let mutex = unsafe { OwnedHandle::from_raw_handle(mutex) };
            if status == ERROR_ALREADY_EXISTS {
                return Err(HostError::new(
                    ErrorKind::Conflict,
                    "host already owns the data root",
                ));
            }
            if unsafe { SetConsoleCtrlHandler(None, 0) } == 0 {
                return Err(security_error("cannot reset host Ctrl+C handling"));
            }
            let manifest = HostManifest {
                protocol: PROTOCOL,
                pid: std::process::id(),
                creation_time: creation_time()?,
                pipe,
                sid: identity.sid.clone(),
                data_root,
                logon_session_id: identity.session,
            };
            Ok(Self {
                _directories: directories,
                _mutex: mutex,
                root,
                pipe_descriptor,
                identity,
                manifest,
            })
        }

        pub(crate) fn pipe(&self) -> &str {
            &self.manifest.pipe
        }

        pub(crate) fn pipe_attributes(&self) -> SECURITY_ATTRIBUTES {
            self.pipe_descriptor.attributes()
        }

        pub(crate) fn token(&self) -> HostResult<String> {
            let path = self.root.join("token");
            let mut token = String::new();
            match OpenOptions::new()
                .read(true)
                .access_mode(READ_CONTROL | windows_sys::Win32::Foundation::GENERIC_READ)
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)
            {
                Ok(file) => {
                    let metadata = file.metadata().map_err(HostError::io)?;
                    if !metadata.is_file()
                        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
                    {
                        return Err(security_error("unsafe host token file"));
                    }
                    self.identity.verify_private(&file)?;
                    file.take(65)
                        .read_to_string(&mut token)
                        .map_err(|_| security_error("invalid host token"))?;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    token = random_hex()?;
                    self.write_private(&path, token.as_bytes(), 0)?;
                }
                Err(_) => return Err(security_error("cannot open host token")),
            }
            if token.len() != 64 || !token.bytes().all(|ch| ch.is_ascii_hexdigit()) {
                return Err(security_error("invalid host token"));
            }
            Ok(token)
        }

        pub(crate) fn publish(&self) -> HostResult<()> {
            let bytes = serde_json::to_vec(&self.manifest)
                .map_err(|_| HostError::new(ErrorKind::Io, "cannot encode host manifest"))?;
            self.write_private(
                &self.root.join("host.json"),
                &bytes,
                MOVEFILE_REPLACE_EXISTING,
            )
        }

        fn write_private(
            &self,
            destination: &Path,
            data: &[u8],
            move_flags: u32,
        ) -> HostResult<()> {
            let temp = self.root.join(format!(".{}-tmp", random_hex()?));
            let source = wide(temp.as_os_str())?;
            let destination = wide(destination.as_os_str())?;
            let raw = unsafe {
                CreateFileW(
                    source.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    &self.pipe_attributes(),
                    CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
                    null_mut(),
                )
            };
            if raw == INVALID_HANDLE_VALUE {
                return Err(security_error("cannot create private host file"));
            }
            let mut file = unsafe { File::from_raw_handle(raw) };
            let result = file.write_all(data).and_then(|()| file.sync_all());
            drop(file);
            if let Err(error) = result {
                let _ = fs::remove_file(&temp);
                return Err(HostError::io(error));
            }
            if unsafe {
                MoveFileExW(
                    source.as_ptr(),
                    destination.as_ptr(),
                    move_flags | MOVEFILE_WRITE_THROUGH,
                )
            } == 0
            {
                let _ = fs::remove_file(&temp);
                return Err(security_error("cannot publish private host file"));
            }
            Ok(())
        }
    }

    /// Create the version directory with an explicit current-user ACL before copying the host binary.
    pub fn create_private_root(root: &Path) -> HostResult<()> {
        data_root(root)?;
        validate_local_path(root)?;
        let _parents = open_directories(root.parent().unwrap())?;
        let identity = Identity::current()?;
        let name = wide(root.as_os_str())?;
        let descriptor = identity.descriptor(true)?;
        if unsafe { CreateDirectoryW(name.as_ptr(), &descriptor.attributes()) } == 0
            && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
        {
            return Err(security_error("cannot create private host root"));
        }
        identity.verify_private(&open_directory(root)?)
    }

    pub fn pipe_name(root: &Path) -> HostResult<String> {
        let _directories = open_directories(root)?;
        let root = fs::canonicalize(root).map_err(HostError::io)?;
        derive_name(&Identity::current()?.sid, data_root(&root)?)
    }

    fn data_root(root: &Path) -> HostResult<&Path> {
        let host = root.parent().filter(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("host"))
        });
        host.and_then(Path::parent).ok_or_else(|| {
            HostError::new(ErrorKind::Invalid, "host root must be under host/<version>")
        })
    }

    fn validate_local_path(root: &Path) -> HostResult<()> {
        let mut components = root.components();
        if !matches!(components.next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
            || components.next() != Some(Component::RootDir)
            || !components.all(|part| matches!(part, Component::Normal(name) if !name.encode_wide().any(|ch| ch == b':' as u16 || ch == 0)))
        {
            return Err(security_error("host root must be an absolute local path"));
        }
        Ok(())
    }

    pub fn open_directories(root: &Path) -> HostResult<Vec<File>> {
        validate_local_path(root)?;
        let mut ancestors = root.ancestors().collect::<Vec<_>>();
        ancestors.reverse();
        let drive = wide(ancestors[0].as_os_str())?;
        // DRIVE_FIXED is 3. Remote and removable roots need different trust checks.
        if unsafe { GetDriveTypeW(drive.as_ptr()) } != 3 {
            return Err(security_error("host root must be on a fixed drive"));
        }
        ancestors.into_iter().map(open_directory).collect()
    }

    fn open_directory(path: &Path) -> HostResult<File> {
        let directory = OpenOptions::new()
            .read(true)
            .access_mode(FILE_READ_ATTRIBUTES | READ_CONTROL)
            // These handles prevent directory replacement while opening descendants by path.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(DIRECTORY_FLAGS)
            .open(path)
            .map_err(HostError::io)?;
        let metadata = directory.metadata().map_err(HostError::io)?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(security_error("unsafe host root directory"));
        }
        Ok(directory)
    }

    fn derive_name(sid: &str, root: &Path) -> HostResult<String> {
        let mut input = sid.as_bytes().to_vec();
        input.push(0);
        input.extend(root.as_os_str().encode_wide().flat_map(u16::to_le_bytes));
        let mut hash = [0; 32];
        let status = unsafe {
            BCryptHash(
                BCRYPT_SHA256_ALG_HANDLE,
                null(),
                0,
                input.as_ptr(),
                input.len() as u32,
                hash.as_mut_ptr(),
                32,
            )
        };
        if status < 0 {
            return Err(security_error("cannot hash host identity"));
        }
        Ok(format!("termplex-host-{}", hex(&hash)))
    }

    fn creation_time() -> HostResult<u64> {
        let [mut creation, mut exit, mut kernel, mut user]: [FILETIME; 4] = unsafe { zeroed() };
        if unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            return Err(security_error("cannot read host creation time"));
        }
        Ok(u64::from(creation.dwHighDateTime) << 32 | u64::from(creation.dwLowDateTime))
    }

    fn random_hex() -> HostResult<String> {
        let mut bytes = [0; 32];
        let status = unsafe {
            BCryptGenRandom(
                null_mut(),
                bytes.as_mut_ptr(),
                32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status < 0 {
            return Err(security_error("cannot generate host randomness"));
        }
        Ok(hex(&bytes))
    }

    fn hex(bytes: &[u8]) -> String {
        let mut output = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            write!(output, "{byte:02x}").unwrap();
        }
        output
    }

    fn wide(value: &OsStr) -> HostResult<Vec<u16>> {
        let mut wide = value.encode_wide().collect::<Vec<_>>();
        if wide.contains(&0) {
            return Err(security_error("invalid Windows path or object name"));
        }
        wide.push(0);
        Ok(wide)
    }

    fn security_error(message: &str) -> HostError {
        HostError::new(ErrorKind::Io, message)
    }
}
