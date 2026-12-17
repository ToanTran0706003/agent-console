#[path = "support/fake.rs"]
mod fake;
#[cfg(windows)]
mod support;

use std::sync::{Barrier, Mutex};
use termplex_host::{
    backend::dispatch_mutation,
    controller::Controller,
    protocol::{ErrorKind, Frame, Guard, Header, Message, SignalKind},
};

const TERMINAL: &str = "12345678-9abc-def0-1234-56789abcdef0";

fn mutation(id: u64, epoch: u64, message: Message) -> Frame {
    Frame {
        header: Header {
            id,
            terminal: Some(TERMINAL.into()),
            epoch: Some(epoch),
            message,
        },
        body: Vec::new(),
    }
}

#[test]
fn m34_epoch_fences_queued_mutations() {
    let controller = Mutex::new(Controller::new());
    let backend = fake::RecordingBackend::default();
    let ready = Barrier::new(2);
    let release = Barrier::new(2);
    {
        let mut owner = controller.lock().unwrap();
        assert_eq!(owner.claim(1, 8).unwrap(), 8);
        assert!(owner.authorize(1, 8).is_ok());
    }

    std::thread::scope(|scope| {
        let queued = scope.spawn(|| {
            let requests = [
                Message::CreateOrAttach {
                    spec: None,
                    attach_only: false,
                },
                Message::Write {
                    guard: Guard::None,
                    expect_seq: None,
                },
                Message::Resize { cols: 80, rows: 24 },
                Message::Signal {
                    kind: SignalKind::End,
                },
                Message::Forget,
            ]
            .into_iter()
            .enumerate()
            .map(|(index, message)| mutation(index as u64 + 1, 8, message))
            .collect::<Vec<_>>();
            ready.wait();
            release.wait();
            requests
                .into_iter()
                .map(|request| dispatch_mutation(&controller, &backend, 1, request))
                .collect::<Vec<_>>()
        });
        ready.wait();
        let claim = controller.lock().unwrap().claim(2, 9);
        release.wait();
        let refusals = queued.join().unwrap();
        assert_eq!(claim.unwrap(), 9);
        assert_eq!(backend.effects(), 0, "replaced controller reached backend");
        assert!(refusals.into_iter().all(|reply| matches!(
            reply,
            Message::Refused {
                reason: ErrorKind::Replaced
            }
        )));
    });

    assert!(matches!(
        dispatch_mutation(&controller, &backend, 3, mutation(6, 9, Message::Forget)),
        Message::Refused {
            reason: ErrorKind::Replaced
        }
    ));
    assert_eq!(backend.effects(), 0);
    assert!(matches!(
        dispatch_mutation(&controller, &backend, 2, mutation(7, 9, Message::Forget)),
        Message::Ok
    ));
    assert_eq!(backend.effects(), 1);

    let mut owner = controller.lock().unwrap();
    for claim in [0, 8, 9, u64::MAX] {
        assert!(owner.claim(3, claim).is_err());
    }
    assert!(owner.authorize(2, 9).is_ok());
}

#[cfg(windows)]
#[test]
fn m34_pipe_auth_and_single_owner() {
    use std::fs;
    use std::io::Write;
    use std::time::{Duration, Instant};
    use support::{prepare, read_reply, send, HostProcess};
    use termplex_host::protocol::write_frame;
    use termplex_host::security::{constant_time_eq, HostManifest};

    assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
    assert!(!constant_time_eq(b"abc", b"abcdef"));

    let mut host = HostProcess::start();
    let mut pre_hello = host.connect();
    send(&mut pre_hello, 1, Message::List);
    assert!(read_reply(&pre_hello).unwrap().is_none());

    for token in ["0".repeat(64), "short".to_owned()] {
        let mut bad = host.connect();
        send(
            &mut bad,
            1,
            Message::Hello {
                token,
                protocol: 1,
                claim: None,
            },
        );
        assert!(read_reply(&bad).unwrap().is_none());
    }

    let mut newer = host.connect();
    host.send_hello(&mut newer, 2, None);
    let reply = read_reply(&newer).unwrap().expect("newer protocol reply");
    assert_eq!(reply.header.id, 1);
    assert!(
        matches!(reply.header.message, Message::Failure { error } if error.code == ErrorKind::UnsupportedProtocol)
    );
    assert!(read_reply(&newer).unwrap().is_none());

    let connected_at = Instant::now();
    let mut late = host.connect();
    // A partial Hello must consume the same five-second deadline as no frame.
    late.write_all(&[8]).unwrap();
    std::thread::sleep(Duration::from_millis(5250));
    assert!(read_reply(&late).unwrap().is_none());
    assert!(
        connected_at.elapsed() < Duration::from_secs(7),
        "partial Hello stayed open past the authentication deadline"
    );

    let mut a = host.connect();
    host.hello(&mut a, Some(8), 8);
    let mut b = host.connect();
    host.hello(&mut b, Some(9), 9);
    let replaced = read_reply(&a).unwrap().expect("replaced event");
    assert_eq!(replaced.header.id, 0);
    assert!(matches!(
        replaced.header.message,
        Message::Replaced { epoch: 9 }
    ));
    write_frame(&mut a, &mutation(2, 8, Message::Forget)).unwrap();
    assert!(matches!(
        read_reply(&a).unwrap().unwrap().header.message,
        Message::Refused {
            reason: ErrorKind::Replaced
        }
    ));
    let mut read_only = host.connect();
    host.hello(&mut read_only, None, 9);
    write_frame(&mut read_only, &mutation(2, 9, Message::Forget)).unwrap();
    assert!(matches!(
        read_reply(&read_only).unwrap().unwrap().header.message,
        Message::Refused {
            reason: ErrorKind::Replaced
        }
    ));
    write_frame(&mut b, &mutation(2, 9, Message::Forget)).unwrap();
    assert!(
        matches!(read_reply(&b).unwrap().unwrap().header.message, Message::Failure { error } if error.code == ErrorKind::Invalid)
    );

    let original = fs::read(host.root.join("host.json")).unwrap();
    let token = fs::read(host.root.join("token")).unwrap();
    let manifest: HostManifest = serde_json::from_slice(&original).unwrap();
    assert_eq!(manifest.protocol, 1);
    assert!(manifest.creation_time > 0);
    assert_eq!(token.len(), 64);
    assert!(token.iter().all(u8::is_ascii_hexdigit));
    assert!(!original.windows(token.len()).any(|slice| slice == token));
    let (next_root, next_pipe) = prepare(&manifest.data_root, "next");
    assert_eq!(next_pipe, host.pipe);
    windows::assert_start_refused(&next_root, &next_pipe);
    assert!(!next_root.join("host.json").exists());
    windows::assert_start_refused(&host.root, &host.pipe);
    assert_eq!(fs::read(host.root.join("host.json")).unwrap(), original);
    assert!(fs::read(host.root.join("token")).unwrap() == token);
    drop(b);
    host.hello(&mut host.connect(), None, 9);
    host.stop();
    assert!(fs::read(host.root.join("token")).unwrap() == token);
    fs::write(host.root.join("token"), b"invalid").unwrap();
    windows::assert_start_refused(&host.root, &host.pipe);
    assert_eq!(fs::read(host.root.join("host.json")).unwrap(), original);
}

#[cfg(windows)]
#[test]
fn m34_pipe_acl_and_first_instance() {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use std::{fs, fs::OpenOptions};
    use support::{prepare, HostProcess};
    use termplex_host::security::HostManifest;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, READ_CONTROL};

    let host = HostProcess::start();
    let manifest: HostManifest =
        serde_json::from_slice(&fs::read(host.root.join("host.json")).unwrap()).unwrap();
    let directory = OpenOptions::new()
        .read(true)
        .access_mode(READ_CONTROL)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(&host.root)
        .unwrap();
    let token = OpenOptions::new()
        .read(true)
        .access_mode(READ_CONTROL)
        .open(host.root.join("token"))
        .unwrap();
    let pipe = host.connect();
    let manifest_file = OpenOptions::new()
        .read(true)
        .access_mode(READ_CONTROL)
        .open(host.root.join("host.json"))
        .unwrap();
    for handle in [
        directory.as_raw_handle(),
        token.as_raw_handle(),
        manifest_file.as_raw_handle(),
        pipe.as_raw_handle(),
    ] {
        windows::Descriptor::from(handle).assert_private(&manifest.sid);
    }

    let other = tempfile::tempdir().unwrap();
    let (root, name) = prepare(other.path(), "test");
    let descriptor = windows::Descriptor::from(pipe.as_raw_handle());
    let occupied = windows::create_control_pipe(&name, &descriptor, true, false);
    // The name allows sibling instances. The host must insist on being first.
    drop(windows::create_control_pipe(
        &name,
        &descriptor,
        false,
        true,
    ));
    windows::assert_start_refused(&root, &name);
    assert!(!root.join("host.json").exists());
    assert!(!root.join("token").exists());

    // Require a positive control before attributing loopback denial to the pipe flag.
    let remote = |name: &str| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\127.0.0.1\pipe\{name}"))
    };
    match remote(&name) {
        Ok(_allowed) => {
            let denied = remote(&host.pipe).expect_err("host accepted a remote pipe client");
            assert_eq!(denied.kind(), std::io::ErrorKind::PermissionDenied);
            eprintln!("SMB loopback control accepted, host rejected the remote client");
        }
        Err(error) => {
            eprintln!("SMB loopback control unavailable ({error}); remote behavior check skipped")
        }
    }
    drop(occupied);
    let mutex = windows::occupy_global_mutex(&name, &descriptor);
    windows::assert_start_refused(&root, &name);
    assert!(!root.join("host.json").exists());
    drop(mutex);

    windows::assert_start_refused(&root, &host.pipe);
    let unsafe_root = other.path().join("host").join("unsafe");
    fs::create_dir(&unsafe_root).unwrap();
    fs::copy(
        root.join("termplex-host.exe"),
        unsafe_root.join("termplex-host.exe"),
    )
    .unwrap();
    windows::assert_start_refused(&unsafe_root, &name);
    assert!(!unsafe_root.join("host.json").exists());
    let reparse = other.path().join("host").join("alias");
    windows::create_junction(&reparse, &root);
    windows::assert_start_refused(&reparse, &name);
    assert!(!root.join("host.json").exists());
    fs::remove_dir(&reparse).unwrap();
}

#[cfg(windows)]
mod windows {
    use crate::support::spawn;
    use std::os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    };
    use std::{
        ffi::c_void,
        fs::{self, OpenOptions},
        io,
        mem::size_of,
        path::Path,
        ptr::null_mut,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{
            GetLastError, LocalFree, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, INVALID_HANDLE_VALUE,
        },
        Security::{
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW,
                ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
                SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_FIRST_PIPE_INSTANCE,
            FILE_FLAG_OPEN_REPARSE_POINT, PIPE_ACCESS_DUPLEX,
        },
        System::{
            Ioctl::FSCTL_SET_REPARSE_POINT,
            Pipes::{
                CreateNamedPipeW, PIPE_ACCEPT_REMOTE_CLIENTS, PIPE_READMODE_BYTE,
                PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
            },
            Threading::CreateMutexW,
            IO::DeviceIoControl,
        },
    };

    pub fn create_junction(alias: &Path, target: &Path) {
        const MOUNT_POINT_TAG: u32 = 0xa0000003;
        fs::create_dir(alias).unwrap();
        let dir = OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(alias)
            .unwrap();
        let canonical = target.canonicalize().unwrap();
        let verbatim = canonical.as_os_str().encode_wide().collect::<Vec<_>>();
        let prefix = r"\\?\".encode_utf16().collect::<Vec<_>>();
        let dos = verbatim.strip_prefix(prefix.as_slice()).unwrap();
        let native = r"\??\"
            .encode_utf16()
            .chain(dos.iter().copied())
            .collect::<Vec<_>>();
        let native_len = u16::try_from(native.len() * 2).unwrap();
        let dos_len = u16::try_from(dos.len() * 2).unwrap();
        // The mount-point buffer stores byte offsets into two NUL-terminated UTF-16 names.
        let fields = [
            8 + native_len + 2 + dos_len + 2,
            0,
            0,
            native_len,
            native_len + 2,
            dos_len,
        ];
        let mut buffer = MOUNT_POINT_TAG.to_le_bytes().to_vec();
        buffer.extend(
            fields
                .into_iter()
                .chain(native)
                .chain([0])
                .chain(dos.iter().copied())
                .chain([0])
                .flat_map(u16::to_le_bytes),
        );
        let mut returned = 0;
        let ok = unsafe {
            DeviceIoControl(
                dir.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr().cast(),
                buffer.len() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        assert_ne!(
            ok,
            0,
            "could not create test junction: {}",
            io::Error::last_os_error()
        );
        assert_eq!(alias.canonicalize().unwrap(), canonical);
    }

    pub fn assert_start_refused(root: &Path, pipe: &str) {
        let mut child = spawn(&root.join("termplex-host.exe"), root, pipe);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait() {
                assert!(!status.success(), "host unexpectedly accepted startup");
                return;
            }
            assert!(
                Instant::now() < deadline,
                "host unexpectedly stayed running"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub struct Descriptor(*mut c_void);

    impl Descriptor {
        fn attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.0,
                bInheritHandle: 0,
            }
        }

        pub fn from(handle: RawHandle) -> Self {
            let mut descriptor = Self(null_mut());
            let status = unsafe {
                GetSecurityInfo(
                    handle,
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    &mut descriptor.0,
                )
            };
            assert_eq!(status, ERROR_SUCCESS, "could not inspect object ACL");
            descriptor
        }

        fn sddl(&self) -> String {
            let mut string = null_mut();
            let mut len = 0;
            let result = unsafe {
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    self.0,
                    SDDL_REVISION_1,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &mut string,
                    &mut len,
                )
            };
            assert_ne!(result, 0, "could not format object ACL");
            let _allocation = Self(string.cast());
            String::from_utf16(unsafe { std::slice::from_raw_parts(string, len as usize - 1) })
                .unwrap()
        }

        pub fn assert_private(&self, sid: &str) {
            // Windows can render an account SID as an SDDL alias on this machine.
            let expected = format!("O:{sid}D:P(A;;GA;;;{sid})")
                .encode_utf16()
                .chain([0])
                .collect::<Vec<_>>();
            let mut descriptor = Self(null_mut());
            let result = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    expected.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor.0,
                    null_mut(),
                )
            };
            assert_ne!(result, 0, "could not normalize the expected SDDL");
            let expected = descriptor.sddl();
            let (expected_owner, expected_dacl) = expected.split_once("D:").unwrap();
            let trustee = expected_dacl.rsplit_once(';').unwrap().1;
            let sddl = self.sddl();
            let (owner, dacl) = sddl.split_once("D:").unwrap();
            assert_eq!(owner, expected_owner);
            assert!(dacl.starts_with('P'), "DACL must be protected");
            assert_eq!(
                dacl.matches('(').count(),
                1,
                "DACL must grant a single principal"
            );
            assert!(dacl.contains("(A;"));
            assert_eq!(dacl.rsplit_once(';').unwrap().1, trustee);
        }
    }

    impl Drop for Descriptor {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0) };
        }
    }

    pub fn create_control_pipe(
        name: &str,
        descriptor: &Descriptor,
        first: bool,
        reject_remote: bool,
    ) -> OwnedHandle {
        let path = format!(r"\\.\pipe\{name}")
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        let open_mode = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        let remote = if reject_remote {
            PIPE_REJECT_REMOTE_CLIENTS
        } else {
            PIPE_ACCEPT_REMOTE_CLIENTS
        };
        let handle = unsafe {
            CreateNamedPipeW(
                path.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | remote,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                0,
                &descriptor.attributes(),
            )
        };
        assert_ne!(
            handle, INVALID_HANDLE_VALUE,
            "could not create test-owned control pipe"
        );
        unsafe { OwnedHandle::from_raw_handle(handle) }
    }

    pub fn occupy_global_mutex(name: &str, descriptor: &Descriptor) -> OwnedHandle {
        let path = format!(r"Global\{name}")
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        let mutex = unsafe { CreateMutexW(&descriptor.attributes(), 0, path.as_ptr()) };
        let status = unsafe { GetLastError() };
        assert!(!mutex.is_null());
        let mutex = unsafe { OwnedHandle::from_raw_handle(mutex) };
        assert_ne!(status, ERROR_ALREADY_EXISTS);
        mutex
    }
}
