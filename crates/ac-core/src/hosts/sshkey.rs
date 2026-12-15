use crate::error::ErrorCode;
use crate::{proc, Core, CoreError, Result};
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

static KEY_OPERATIONS: Mutex<()> = Mutex::new(());

fn key_operation() -> MutexGuard<'static, ()> {
    KEY_OPERATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn reject_reparse(metadata: &std::fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(refused());
        }
    }
    if metadata.file_type().is_symlink() {
        return Err(refused());
    }
    Ok(())
}

// OPEN_REPARSE_POINT inspects the link itself; withholding delete sharing pins the opened path.
pub(super) fn open_checked(path: &Path, directory: bool) -> Result<std::fs::File> {
    reject_reparse(&std::fs::symlink_metadata(path)?)?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        options.custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT
                | if directory {
                    FILE_FLAG_BACKUP_SEMANTICS
                } else {
                    0
                },
        );
        options.share_mode(FILE_SHARE_READ | if directory { FILE_SHARE_WRITE } else { 0 });
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    reject_reparse(&metadata)?;
    if metadata.is_dir() != directory || (!directory && !metadata.is_file()) {
        return Err(refused());
    }
    Ok(file)
}

fn check_member(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            reject_reparse(&metadata)?;
            if !metadata.is_file() {
                return Err(refused());
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct KeyTarget {
    alias: String,
    host_name: String,
    user: String,
}

fn refused() -> CoreError {
    CoreError::coded(ErrorCode::SshKeyRefused, "SSH key operation refused")
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SshKey {
    pub name: String,
    pub path: String,
    pub public_key: String,
    pub fingerprint: String,
    pub install_command: String,
    pub config_snippet: String,
    pub used_by: Vec<String>,
}

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
pub const INSTALL_SCRIPT: &str = r#"set -eu; mkdir -p ~/.ssh; chmod 700 ~/.ssh; touch ~/.ssh/authorized_keys; if grep -qxF -- "$1" ~/.ssh/authorized_keys; then :; else result=$?; [ "$result" -eq 1 ] || exit "$result"; echo >> ~/.ssh/authorized_keys; echo "$1" >> ~/.ssh/authorized_keys; fi; chmod 600 ~/.ssh/authorized_keys; echo OK"#;

pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn component(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Require the actual OpenSSH ed25519 wire encoding, not just a base64-shaped word.
pub fn validate_public_key(key: &str) -> Result<()> {
    let parts: Vec<_> = key.split(' ').collect();
    if parts.len() != 3 || parts[0] != "ssh-ed25519" || parts[1].len() != 68 || !component(parts[2])
    {
        return Err(refused());
    }
    let mut decoded = Vec::new();
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in parts[1].bytes() {
        let n = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(refused()),
        };
        bits = (bits << 6) | u32::from(n);
        count += 6;
        if count >= 8 {
            count -= 8;
            decoded.push((bits >> count) as u8);
        }
    }
    if parts[1].len() != 68
        || count != 0
        || decoded.len() != 51
        || decoded[..19] != *b"\0\0\0\x0bssh-ed25519\0\0\0\x20"
    {
        return Err(refused());
    }
    Ok(())
}

pub fn keygen_argv(path: &Path) -> Vec<OsString> {
    ["-t", "ed25519", "-N", "", "-C", "agent-console", "-f"]
        .into_iter()
        .map(OsString::from)
        .chain([path.as_os_str().to_owned()])
        .collect()
}

fn target_parts(target: &str) -> Result<(&str, Option<u16>)> {
    let (destination, port) = match target.rsplit_once(':') {
        Some((destination, port)) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(refused());
            }
            let port = port.parse::<u16>().map_err(|_| refused())?;
            if port == 0 {
                return Err(refused());
            }
            (destination, Some(port))
        }
        None => (target, None),
    };
    let (user, host) = destination.split_once('@').ok_or_else(refused)?;
    if !component(user) || !component(host) || !super::valid_target(destination) {
        return Err(refused());
    }
    Ok((destination, port))
}

fn remote_install(key: &str) -> Result<String> {
    validate_public_key(key)?;
    Ok(["sh", "-c", INSTALL_SCRIPT, "sh", key]
        .map(super::exec::sh_quote)
        .join(" "))
}

/// OpenSSH joins its remaining arguments for the remote login shell: quote every remote word once.
pub fn install_argv(target: &str, key: &str) -> Result<Vec<String>> {
    let (destination, port) = target_parts(target)?;
    validate_public_key(key)?;
    let host = crate::model::Host {
        id: "ssh-key-install".into(),
        kind: crate::model::HostKind::Ssh,
        name: destination.into(),
        distro: None,
        enabled: true,
        target: Some(destination.into()),
        ssh_endpoint: None,
        ssh_config_route: false,
        ssh_checked: Some(false),
        work_root: None,
    };
    // Reuse the reviewed transport's script validation and remote quoting. Only this password terminal drops
    // BatchMode=yes, then explicitly overrides ssh_config with BatchMode=no. Keep transport keepalives and no multiplexing.
    let (_, transport) =
        super::exec::host_argv(&host, None, "sh", &["-c", INSTALL_SCRIPT, "sh", key])?;
    let transport: Vec<String> = transport
        .into_iter()
        .map(|s| s.into_string().map_err(|_| refused()))
        .collect::<Result<_>>()?;
    let mut args: Vec<String> = [
        "-o",
        "BatchMode=no",
        "-o",
        "PubkeyAuthentication=no",
        "-o",
        "PreferredAuthentications=password,keyboard-interactive",
    ]
    .map(String::from)
    .into();
    if let Some(port) = port {
        args.extend(["-p".into(), port.to_string()]);
    }
    let mut index = 0;
    while index < transport.len() {
        if transport[index] == "-o"
            && transport
                .get(index + 1)
                .is_some_and(|option| option == "BatchMode=yes")
        {
            index += 2;
        } else {
            args.push(transport[index].clone());
            index += 1;
        }
    }
    Ok(args)
}

fn install_command_text_value(target: &str, key: &str) -> Result<String> {
    let (destination, port) = target_parts(target)?;
    let port = port.map(|p| format!(" -p {p}")).unwrap_or_default();
    Ok(format!(
        "ssh{port} -- {} {}",
        super::exec::sh_quote(destination),
        super::exec::sh_quote(&remote_install(key)?)
    ))
}

fn config_snippet_value(alias: &str, host: &str, user: &str, path: &Path) -> Result<String> {
    let path = path.to_str().ok_or_else(refused)?.replace('\\', "/");
    if ![alias, host, user].into_iter().all(component)
        || path.contains(['"', '%'])
        || path.chars().any(char::is_control)
    {
        return Err(refused());
    }
    Ok(format!("Host {alias}\n    HostName {host}\n    User {user}\n    IdentityFile \"{path}\"\n    IdentitiesOnly yes\n"))
}

/// Generate in a private staging name, then publish with no-clobber hard links. Even a competing creator cannot
/// cause keygen to overwrite a destination or cause cleanup to delete somebody else's files.
/// Return the operation guard so the caller can describe the published key under the same lock.
fn create_with(
    root: &Path,
    name: &str,
    generate: impl FnOnce(&Path) -> Result<()>,
    acl: impl Fn(&Path) -> Result<()>,
) -> Result<MutexGuard<'static, ()>> {
    create_with_cleanup(
        root,
        name,
        generate,
        acl,
        |path| std::fs::remove_dir_all(path),
        || {},
    )
}

fn create_with_cleanup(
    root: &Path,
    name: &str,
    generate: impl FnOnce(&Path) -> Result<()>,
    acl: impl Fn(&Path) -> Result<()>,
    remove: impl FnOnce(&Path) -> std::io::Result<()>,
    after_public: impl FnOnce(),
) -> Result<MutexGuard<'static, ()>> {
    if !valid_name(name) {
        return Err(refused());
    }
    let _operation = key_operation();
    let _root = match open_checked(root, true) {
        Ok(root) => root,
        Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(root)?;
            open_checked(root, true)?
        }
        Err(error) => return Err(error),
    };
    let private = root.join(name);
    let public = private.with_extension("pub");
    if check_member(&private)?
        || check_member(&public)?
        || check_member(&private.with_extension("target"))?
    {
        return Err(CoreError::coded(
            ErrorCode::SshKeyExists,
            "SSH key already exists",
        ));
    }
    let staging = root.join(format!(".create-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&staging)?;
    let staging_guard = open_checked(&staging, true)?;
    let staged = staging.join("key");
    let mut published = Vec::new();
    let result: Result<()> = (|| {
        acl(&staging)?;
        generate(&staged)?;
        let _private = open_checked(&staged, false)?;
        let _public = open_checked(&staged.with_extension("pub"), false)?;
        acl(&staged)?;
        acl(&staged.with_extension("pub"))?;
        read_public(&staged.with_extension("pub"))?;
        if check_member(&staged.with_extension("target"))? {
            let _target = open_checked(&staged.with_extension("target"), false)?;
            acl(&staged.with_extension("target"))?;
            std::fs::hard_link(
                staged.with_extension("target"),
                private.with_extension("target"),
            )?;
            published.push(private.with_extension("target"));
        }
        std::fs::hard_link(staged.with_extension("pub"), &public)?;
        published.push(public);
        after_public();
        std::fs::hard_link(&staged, &private)?;
        published.push(private);
        Ok(())
    })();
    let mut cleanup_failed = false;
    let mut discard = vec![
        staged.clone(),
        staged.with_extension("pub"),
        staged.with_extension("target"),
    ];
    if result.is_err() {
        discard.extend(published);
    }
    // Attempt every removal even if an earlier removal fails. Staging stays pinned until its children are gone.
    for path in discard {
        if let Err(error) = std::fs::remove_file(path) {
            cleanup_failed |= error.kind() != std::io::ErrorKind::NotFound;
        }
    }
    drop(staging_guard);
    let cleanup = remove(&staging);
    if cleanup_failed || cleanup.is_err() {
        return Err(if result.is_err() {
            CoreError::coded(
                ErrorCode::SshKeyRefusalCleanupFailed,
                "SSH key operation refused; cleanup failed",
            )
        } else {
            CoreError::coded(ErrorCode::SshKeyCleanupFailed, "SSH key cleanup failed")
        });
    }
    result?;
    Ok(_operation)
}

fn read_public(path: &Path) -> Result<String> {
    let mut text = String::new();
    open_checked(path, false)?
        .take(4096)
        .read_to_string(&mut text)?;
    // OpenSSH writes one line with a final platform newline; internal newlines are always refused.
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text);
    validate_public_key(text)?;
    Ok(text.into())
}

fn run_keygen(args: &[OsString]) -> Result<String> {
    let program = proc::resolve_program("ssh-keygen.exe").ok_or_else(refused)?;
    let output = proc::cmd(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(refused());
    }
    String::from_utf8(output.stdout).map_err(|_| refused())
}

fn fingerprint(path: &Path) -> Result<String> {
    let output = run_keygen(&[
        "-l".into(),
        "-E".into(),
        "sha256".into(),
        "-f".into(),
        path.as_os_str().to_owned(),
    ])?;
    output
        .split_whitespace()
        .nth(1)
        .filter(|s| s.starts_with("SHA256:") && s.len() > 7)
        .map(String::from)
        .ok_or_else(refused)
}

fn describe(
    root: &Path,
    name: &str,
    alias: &str,
    host: &str,
    user: &str,
    config: Option<&Path>,
    fingerprint: fn(&Path) -> Result<String>,
) -> Result<SshKey> {
    if !valid_name(name) {
        return Err(refused());
    }
    let path = root.join(name);
    let _private = open_checked(&path, false)?;
    let _public = open_checked(&path.with_extension("pub"), false)?;
    let public_key = read_public(&path.with_extension("pub"))?;
    Ok(SshKey {
        name: name.into(),
        path: path.to_string_lossy().into_owned(),
        fingerprint: fingerprint(&path.with_extension("pub"))?,
        install_command: install_command_text_value(&format!("{user}@{host}"), &public_key)?,
        config_snippet: config_snippet_value(alias, host, user, &path)?,
        used_by: config
            .map(|config| super::ssh_aliases_using_key(config, &path))
            .unwrap_or_default(),
        public_key,
    })
}

impl Core {
    pub fn ssh_key_create(
        &self,
        name: String,
        alias: String,
        host_name: String,
        user: String,
    ) -> Result<SshKey> {
        if !valid_name(&name) {
            return Err(refused());
        }
        self.ssh_key_create_with(
            name,
            KeyTarget {
                alias,
                host_name,
                user,
            },
            |path| run_keygen(&keygen_argv(path)).map(|_| ()),
            |path| {
                if path.is_dir() {
                    restrict_acl(path)
                } else {
                    check_acl(path)
                }
            },
            fingerprint,
            || {},
        )
    }

    fn ssh_key_create_with(
        &self,
        name: String,
        target: KeyTarget,
        generate: impl FnOnce(&Path) -> Result<()>,
        acl: impl Fn(&Path) -> Result<()>,
        fingerprint: fn(&Path) -> Result<String>,
        after_publish: impl FnOnce(),
    ) -> Result<SshKey> {
        if !valid_name(&name) {
            return Err(refused());
        }
        let KeyTarget {
            alias,
            host_name,
            user,
        } = target;
        let root = self.data_dir.join("ssh");
        target_parts(&format!("{user}@{host_name}"))?;
        config_snippet_value(&alias, &host_name, &user, &root.join(&name))?;
        let _operation = create_with(
            &root,
            &name,
            |path| {
                generate(path)?;
                let target = KeyTarget {
                    alias: alias.clone(),
                    host_name: host_name.clone(),
                    user: user.clone(),
                };
                let sidecar = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path.with_extension("target"))?;
                serde_json::to_writer(sidecar, &target).map_err(|_| refused())?;
                Ok(())
            },
            acl,
        )?;
        after_publish();
        let _root = open_checked(&root, true)?;
        let config = key_config_path();
        describe(
            &root,
            &name,
            &alias,
            &host_name,
            &user,
            config.as_deref(),
            fingerprint,
        )
    }
    pub fn ssh_key_list(&self) -> Result<Vec<SshKey>> {
        self.ssh_key_list_with(fingerprint)
    }

    fn ssh_key_list_with(&self, fingerprint: fn(&Path) -> Result<String>) -> Result<Vec<SshKey>> {
        let _operation = key_operation();
        let root = self.data_dir.join("ssh");
        let _root = match open_checked(&root, true) {
            Ok(root) => root,
            Err(CoreError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e),
        };
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        let config = key_config_path();
        let mut keys = Vec::new();
        for entry in entries {
            let entry = entry?;
            reject_reparse(&std::fs::symlink_metadata(entry.path())?)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if valid_name(&name) {
                let path = root.join(&name);
                check_member(&path)?;
                if !check_member(&path.with_extension("pub"))?
                    || !check_member(&path.with_extension("target"))?
                {
                    continue;
                }
                let target: KeyTarget = serde_json::from_reader(
                    open_checked(&path.with_extension("target"), false)?.take(4096),
                )
                .map_err(|_| refused())?;
                keys.push(describe(
                    &root,
                    &name,
                    &target.alias,
                    &target.host_name,
                    &target.user,
                    config.as_deref(),
                    fingerprint,
                )?);
            }
        }
        keys.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(keys)
    }
    pub fn ssh_key_delete(&self, name: String) -> Result<()> {
        if !valid_name(&name) {
            return Err(refused());
        }
        let _operation = key_operation();
        let result = (|| {
            let root = self.data_dir.join("ssh");
            let _root = match open_checked(&root, true) {
                Ok(root) => root,
                Err(CoreError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e),
            };
            let private = root.join(&name);
            let paths = [
                private.clone(),
                private.with_extension("pub"),
                private.with_extension("target"),
            ];
            for path in &paths {
                check_member(path)?;
            }
            for path in paths {
                match std::fs::remove_file(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
            Ok(())
        })();
        super::gate::ops_log(
            "local",
            None,
            "ssh_key_delete",
            if result.is_ok() { "deleted" } else { "failed" },
        );
        result
    }
    pub fn ssh_key_public(&self, name: &str) -> Result<String> {
        if !valid_name(name) {
            return Err(refused());
        }
        let _operation = key_operation();
        let root = self.data_dir.join("ssh");
        let _root = open_checked(&root, true)?;
        let private = root.join(name);
        let _private = open_checked(&private, false)?;
        check_member(&private.with_extension("target"))?;
        read_public(&private.with_extension("pub"))
    }
}

fn key_config_path() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    {
        None
    }
    #[cfg(not(test))]
    {
        super::home_dir().map(|home| super::ssh_config_path(&home))
    }
}

#[cfg(not(windows))]
fn restrict_acl(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(windows)]
fn restrict_acl(path: &Path) -> Result<()> {
    use std::os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Security::*,
        Storage::FileSystem::FILE_ALL_ACCESS,
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: token ownership and aligned buffers outlive all SID/ACL/descriptor pointers; all API results are checked.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(refused());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut needed = 0;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed == 0 {
            return Err(refused());
        }
        let mut user = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(refused());
        }
        let sid = (*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid;
        let size = std::mem::size_of::<ACL>()
            + std::mem::size_of::<ACCESS_ALLOWED_ACE>()
            + GetLengthSid(sid) as usize;
        let mut acl = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let acl = acl.as_mut_ptr().cast();
        let mut descriptor: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let descriptor = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
        if InitializeAcl(acl, size as u32, ACL_REVISION) == 0
            || AddAccessAllowedAceEx(
                acl,
                ACL_REVISION,
                OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
                FILE_ALL_ACCESS,
                sid,
            ) == 0
            || InitializeSecurityDescriptor(descriptor, 1) == 0
            || SetSecurityDescriptorDacl(descriptor, 1, acl, 0) == 0
            || SetFileSecurityW(
                wide.as_ptr(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                descriptor,
            ) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    check_acl(path)
}

#[cfg(not(windows))]
fn check_acl(_: &Path) -> Result<()> {
    Err(refused())
}

#[cfg(windows)]
fn check_acl(path: &Path) -> Result<()> {
    use std::os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Security::*,
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Windows fills owned, aligned buffers; every result is checked before dereferencing it. The token is
    // closed by OwnedHandle. SIDs and ACL entries remain inside their live OS-provided buffers throughout.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(refused());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut needed = 0;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed == 0 {
            return Err(refused());
        }
        let mut user = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(refused());
        }
        let user_sid = (*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid;
        let mut system = [0u32; 17];
        let mut admins = [0u32; 17];
        let mut length = 68;
        if CreateWellKnownSid(
            WinLocalSystemSid,
            std::ptr::null_mut(),
            system.as_mut_ptr().cast(),
            &mut length,
        ) == 0
        {
            return Err(refused());
        }
        length = 68;
        if CreateWellKnownSid(
            WinBuiltinAdministratorsSid,
            std::ptr::null_mut(),
            admins.as_mut_ptr().cast(),
            &mut length,
        ) == 0
        {
            return Err(refused());
        }
        needed = 0;
        GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed == 0 {
            return Err(refused());
        }
        let mut descriptor = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
        let descriptor = descriptor.as_mut_ptr().cast();
        if GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
            descriptor,
            needed,
            &mut needed,
        ) == 0
        {
            return Err(refused());
        }
        let allowed = |sid| {
            EqualSid(sid, user_sid) != 0
                || EqualSid(sid, system.as_ptr().cast_mut().cast()) != 0
                || EqualSid(sid, admins.as_ptr().cast_mut().cast()) != 0
        };
        let (mut owner, mut defaulted) = (std::ptr::null_mut(), 0);
        if GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) == 0
            || owner.is_null()
            || !allowed(owner)
        {
            return Err(refused());
        }
        let (mut present, mut acl) = (0, std::ptr::null_mut());
        if GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) == 0
            || present == 0
            || acl.is_null()
        {
            return Err(refused());
        }
        let mut user_read = false;
        for index in 0..u32::from((*acl).AceCount) {
            let mut entry = std::ptr::null_mut();
            if GetAce(acl, index, &mut entry) == 0 {
                return Err(refused());
            }
            let header = &*entry.cast::<ACE_HEADER>();
            if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                continue;
            }
            match header.AceType {
                0 => {
                    let ace = &*entry.cast::<ACCESS_ALLOWED_ACE>();
                    let sid = (&ace.SidStart as *const u32).cast_mut().cast();
                    if !allowed(sid) {
                        return Err(refused());
                    }
                    if EqualSid(sid, user_sid) != 0 && ace.Mask & (1 | 0x80000000 | 0x10000000) != 0
                    {
                        user_read = true;
                    }
                }
                1 => {}                     // A deny grants nothing.
                _ => return Err(refused()), // Unknown/object/callback grants are not safe to assume.
            }
        }
        if !user_read {
            return Err(refused());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA agent-console";

    fn generate_fixture(path: &Path) -> Result<()> {
        std::fs::write(path, "private")?;
        std::fs::write(path.with_extension("pub"), KEY)?;
        Ok(())
    }

    // S-UB-14
    #[test]
    fn acl_failure_reports_cleanup_failure() {
        let dir = tempfile::tempdir().unwrap();
        let error = create_with_cleanup(
            dir.path(),
            "key",
            generate_fixture,
            |path| {
                if path.is_dir() {
                    Ok(())
                } else {
                    Err(refused())
                }
            },
            |path| {
                assert!(!path.join("key").exists());
                assert!(!path.join("key.pub").exists());
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "injected remover failure",
                ))
            },
            || {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("cleanup failed"), "{error}");
    }

    // S-UB-14
    #[test]
    fn staging_acl_is_restricted_before_keygen() {
        let dir = tempfile::tempdir().unwrap();
        let protected = std::cell::Cell::new(false);
        create_with(
            dir.path(),
            "key",
            |path| {
                assert!(
                    protected.get(),
                    "keygen must follow staging ACL restriction"
                );
                generate_fixture(path)
            },
            |path| {
                if path.is_dir() {
                    protected.set(true);
                }
                Ok(())
            },
        )
        .map(drop)
        .unwrap();
    }

    // S-UB-14
    #[test]
    fn create_delete_serialized_until_publication() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = crate::testing::temp_dir();
        let core = std::sync::Arc::new(
            Core::open(dir.path(), crate::events::RecordingSink::new()).unwrap(),
        );
        let root = dir.path().join("ssh");
        let (ready_tx, ready_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let creator = std::thread::spawn(move || {
            create_with_cleanup(
                &root,
                "key",
                generate_fixture,
                |_| Ok(()),
                |path| std::fs::remove_dir_all(path),
                || {
                    ready_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                },
            )
            .map(drop)
        });
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        let deleting = core.clone();
        let delete = std::thread::spawn(move || {
            let result = deleting.ssh_key_delete("key".into());
            done_tx.send(()).unwrap();
            result
        });
        let premature = done_rx.recv_timeout(Duration::from_millis(150)).is_ok();
        release_tx.send(()).unwrap();
        creator.join().unwrap().unwrap();
        delete.join().unwrap().unwrap();
        assert!(!premature, "delete completed while create was publishing");
        assert!(!dir.path().join("ssh/key").exists());
        assert!(!dir.path().join("ssh/key.pub").exists());
    }

    // S-UB-14
    #[test]
    fn create_delete_serialized_until_described() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = crate::testing::temp_dir();
        let core = std::sync::Arc::new(
            Core::open(dir.path(), crate::events::RecordingSink::new()).unwrap(),
        );
        let (ready_tx, ready_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let creating = core.clone();
        let creator = std::thread::spawn(move || {
            creating.ssh_key_create_with(
                "key".into(),
                KeyTarget {
                    alias: "work".into(),
                    host_name: "host".into(),
                    user: "user".into(),
                },
                generate_fixture,
                |_| Ok(()),
                |_| Ok("SHA256:fixture".into()),
                || {
                    ready_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                },
            )
        });
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        let competing = core.clone();
        let competitor = std::thread::spawn(move || {
            competing.ssh_key_delete("key".into()).unwrap();
            competing
                .ssh_key_create_with(
                    "key".into(),
                    KeyTarget {
                        alias: "other".into(),
                        host_name: "other".into(),
                        user: "other".into(),
                    },
                    generate_fixture,
                    |_| Ok(()),
                    |_| Ok("SHA256:other".into()),
                    || {},
                )
                .unwrap();
            done_tx.send(()).unwrap();
        });
        let premature = done_rx.recv_timeout(Duration::from_millis(300)).is_ok();
        release_tx.send(()).unwrap();
        let created = creator.join().unwrap().unwrap();
        competitor.join().unwrap();
        assert!(
            !premature,
            "delete/create completed between publication and describe"
        );
        assert!(created.config_snippet.contains("Host work"));
        assert!(created.config_snippet.contains("HostName host"));
    }

    // S-UB-14
    #[test]
    fn public_lookup_refuses_half_pair() {
        let dir = crate::testing::temp_dir();
        let core = Core::open(dir.path(), crate::events::RecordingSink::new()).unwrap();
        std::fs::create_dir(dir.path().join("ssh")).unwrap();
        std::fs::write(dir.path().join("ssh/key.pub"), KEY).unwrap();
        assert!(core.ssh_key_public("key").is_err());
    }

    // S-UB-14
    #[test]
    fn ssh_aliases_bom_keys_stay_in_their_own_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        std::fs::write(&first, "never read").unwrap();
        std::fs::write(&second, "never read").unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, format!("\u{feff}Host first-alias\n IdentityFile \"{}\"\nHost second-alias\n IdentityFile \"{}\"\n", first.display(), second.display())).unwrap();
        assert_eq!(
            super::super::ssh_aliases_using_key(&config, &first),
            ["first-alias"]
        );
        assert_eq!(
            super::super::ssh_aliases_using_key(&config, &second),
            ["second-alias"]
        );
    }

    // S-UB-14
    #[test]
    fn name_validation_precedes_path_construction() {
        let source = include_str!("sshkey.rs");
        for method in ["ssh_key_create", "ssh_key_delete", "ssh_key_public"] {
            let body = source.split(&format!("pub fn {method}(")).nth(1).unwrap();
            let body = body.split("-> Result<").nth(1).unwrap();
            let body = body.split_once('{').unwrap().1.trim_start();
            assert!(body.starts_with("if !valid_name("), "{method}");
        }
    }

    // S-UB-14
    #[cfg(windows)]
    #[test]
    fn junction_ssh_root_refused_without_reading_or_changing_target() {
        let data = crate::testing::temp_dir();
        let outside = crate::testing::temp_dir();
        std::fs::write(outside.path().join("key"), "private sentinel").unwrap();
        std::fs::write(outside.path().join("key.pub"), KEY).unwrap();
        let root = data.path().join("ssh");
        assert!(crate::proc::cmd("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&root)
            .arg(outside.path())
            .output()
            .unwrap()
            .status
            .success());
        let core = Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let create = create_with(
            &root,
            "new",
            |_| panic!("outside target must not be accessed"),
            |_| Ok(()),
        );
        let listed = core.ssh_key_list();
        let public = core.ssh_key_public("key");
        let deleted = core.ssh_key_delete("key".into());
        std::fs::remove_dir(&root).unwrap();
        assert!(create.is_err());
        assert!(listed.is_err());
        assert!(public.is_err());
        assert!(deleted.is_err());
        assert_eq!(
            std::fs::read_to_string(outside.path().join("key")).unwrap(),
            "private sentinel"
        );
        assert_eq!(
            std::fs::read_to_string(outside.path().join("key.pub")).unwrap(),
            KEY
        );
    }

    // S-UB-14
    #[cfg(windows)]
    #[test]
    fn key_files_and_staging_refuse_reparse_points() {
        let dir = crate::testing::temp_dir();
        let outside = crate::testing::temp_dir();
        let core = Core::open(dir.path(), crate::events::RecordingSink::new()).unwrap();
        let root = dir.path().join("ssh");
        std::fs::create_dir(&root).unwrap();
        for name in ["key", "key.pub", "key.target", ".create-fixture"] {
            let junction = root.join(name);
            assert!(crate::proc::cmd("cmd.exe")
                .args(["/c", "mklink", "/J"])
                .arg(&junction)
                .arg(outside.path())
                .output()
                .unwrap()
                .status
                .success());
            assert!(matches!(
                open_checked(&junction, true),
                Err(CoreError::Coded {
                    code: ErrorCode::SshKeyRefused,
                    ..
                })
            ));
            assert!(matches!(
                read_public(&junction),
                Err(CoreError::Coded {
                    code: ErrorCode::SshKeyRefused,
                    ..
                })
            ));
            assert!(matches!(
                core.ssh_key_list(),
                Err(CoreError::Coded {
                    code: ErrorCode::SshKeyRefused,
                    ..
                })
            ));
            if name != ".create-fixture" {
                assert!(matches!(
                    core.ssh_key_delete("key".into()),
                    Err(CoreError::Coded {
                        code: ErrorCode::SshKeyRefused,
                        ..
                    })
                ));
            }
            std::fs::remove_dir(&junction).unwrap();
        }
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    // S-UB-14
    #[cfg(windows)]
    #[test]
    fn create_then_list_preserves_target() {
        let dir = crate::testing::temp_dir();
        let core = Core::open(dir.path(), crate::events::RecordingSink::new()).unwrap();
        // No real home config is read: the test-only config path is disabled below.
        let created = core
            .ssh_key_create_with(
                "work".into(),
                KeyTarget {
                    alias: "production".into(),
                    host_name: "build.example".into(),
                    user: "alice".into(),
                },
                generate_fixture,
                |_| Ok(()),
                |_| Ok("SHA256:fixture".into()),
                || {},
            )
            .unwrap();
        let listed = core
            .ssh_key_list_with(|_| Ok("SHA256:fixture".into()))
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert!(
            listed[0].install_command == created.install_command,
            "install command target changed"
        );
        assert_eq!(listed[0].config_snippet, created.config_snippet);
        assert!(dir.path().join("ssh/work.target").is_file());
        core.ssh_key_delete("work".into()).unwrap();
        assert!(!dir.path().join("ssh/work.target").exists());
    }
    // S-UB-14
    #[test]
    fn keygen_argv_no_shell_ed25519() {
        let path = Path::new("a folder/key");
        assert_eq!(
            keygen_argv(path),
            [
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "agent-console",
                "-f",
                "a folder/key"
            ]
            .map(OsString::from)
        );
    }
    // S-UB-14
    #[test]
    fn name_regex() {
        for name in ["a", "work-key-2", &"a".repeat(32)] {
            assert!(valid_name(name));
        }
        for name in ["", "A", "../a", "a.pub", "a b", "a\n", &"a".repeat(33)] {
            assert!(!valid_name(name));
        }
    }
    // S-UB-14
    #[test]
    fn public_key_line_validated() {
        assert!(validate_public_key(KEY).is_ok());
        for key in [
            "ssh-rsa AAAA comment",
            "ssh-ed25519 AAAA comment",
            &format!("{KEY}\n"),
            &KEY.replace("agent-console", "$(id)"),
            &KEY.replace("agent-console", "a'b"),
        ] {
            assert!(validate_public_key(key).is_err());
        }
    }
    // S-UB-14
    #[test]
    fn target_validated_user_at_host() {
        for target in ["user@host", "u@host.example:2222", "root@127.0.0.1"] {
            assert!(install_argv(target, KEY).is_ok());
        }
        for target in [
            "host",
            "-u@host",
            "u@-host",
            "u@h:0",
            "u@h:65536",
            "u@h:abc",
            "u@h;id",
            "u@h\n",
            "u@@host",
            "u@h:",
        ] {
            assert!(install_argv(target, KEY).is_err());
        }
    }
    // S-UB-14
    #[test]
    fn install_terminal_argv_password_auth_key_as_argument() {
        // Independent expectation: neither host_argv nor sh_quote constructs this command.
        let remote = format!("'sh' '-c' '{INSTALL_SCRIPT}' 'sh' '{KEY}'");
        for (target, port) in [("user@host", None), ("user@host:2222", Some("2222"))] {
            let mut expected = vec![
                "-o",
                "BatchMode=no",
                "-o",
                "PubkeyAuthentication=no",
                "-o",
                "PreferredAuthentications=password,keyboard-interactive",
            ];
            if let Some(port) = port {
                expected.extend(["-p", port]);
            }
            expected.extend([
                "-o",
                "ConnectTimeout=8",
                "-o",
                "ServerAliveInterval=10",
                "-o",
                "ServerAliveCountMax=3",
                "-o",
                "ControlMaster=no",
                "-o",
                "ControlPath=none",
                "--",
                "user@host",
                &remote,
            ]);
            // Do not print process arguments even when the assertion fails.
            assert!(
                install_argv(target, KEY).unwrap() == expected,
                "install argv differs"
            );
        }
    }
    // S-UB-14
    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        create_with(
            dir.path(),
            "key",
            |path| {
                std::fs::write(path, "private")?;
                std::fs::write(path.with_extension("pub"), KEY)?;
                Ok(())
            },
            |_| Ok(()),
        )
        .map(drop)
        .unwrap();
        for file in ["key", "key.pub"] {
            let other = tempfile::tempdir().unwrap();
            std::fs::write(other.path().join(file), "original").unwrap();
            assert!(create_with(
                other.path(),
                "key",
                |_| panic!("must not run"),
                |_| panic!("must not check")
            )
            .is_err());
            assert_eq!(
                std::fs::read_to_string(other.path().join(file)).unwrap(),
                "original"
            );
        }
        let other = tempfile::tempdir().unwrap();
        assert!(create_with(
            other.path(),
            "key",
            |path| {
                std::fs::write(path, "private")?;
                std::fs::write(path.with_extension("pub"), KEY)?;
                Ok(())
            },
            |_| Err(refused())
        )
        .is_err());
        assert!(!other.path().join("key").exists());
        assert!(!other.path().join("key.pub").exists());
        assert_eq!(std::fs::read_dir(other.path()).unwrap().count(), 0);
    }
    // S-UB-14
    #[test]
    fn used_by_identityfile_resolves_without_reading_other_files() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let config_dir = home.path().join(".ssh");
        std::fs::create_dir(&config_dir).unwrap();
        let key = data.path().join("key");
        std::fs::write(&key, "private never read by config parser").unwrap();
        let config = config_dir.join("config");
        std::fs::write(&config, format!("Host box other\n IdentityFile \"{}\"\nHost separate\n IdentityFile missing\nInclude missing-config\n", key.display())).unwrap();
        assert_eq!(
            super::super::ssh_aliases_using_key(&config, &key),
            ["box", "other"]
        );
    }
    // S-UB-14
    #[test]
    fn install_command_text() {
        assert_eq!(
            INSTALL_SCRIPT,
            r#"set -eu; mkdir -p ~/.ssh; chmod 700 ~/.ssh; touch ~/.ssh/authorized_keys; if grep -qxF -- "$1" ~/.ssh/authorized_keys; then :; else result=$?; [ "$result" -eq 1 ] || exit "$result"; echo >> ~/.ssh/authorized_keys; echo "$1" >> ~/.ssh/authorized_keys; fi; chmod 600 ~/.ssh/authorized_keys; echo OK"#
        );
        let command = install_command_text_value("u@host", KEY).unwrap();
        assert!(command.contains(INSTALL_SCRIPT));
        assert!(command.contains(KEY));
        // The entire remote command is ONE local shell argument, including the remote shell's own quoting.
        assert!(command.starts_with("ssh -- 'u@host' ''\\''sh'\\''"));
        assert!(!INSTALL_SCRIPT.contains('\\'));
        for part in [
            "mkdir -p",
            "chmod 700",
            "grep -qxF",
            "chmod 600",
            "OK",
            "\"$1\"",
        ] {
            assert!(INSTALL_SCRIPT.contains(part));
        }
    }
    // S-UB-14
    #[test]
    fn config_snippet_text() {
        assert_eq!(config_snippet_value("box", "example.org", "alice", Path::new("C:/app data/ssh/work")).unwrap(), "Host box\n    HostName example.org\n    User alice\n    IdentityFile \"C:/app data/ssh/work\"\n    IdentitiesOnly yes\n");
        assert!(config_snippet_value("box\nHost *", "host", "u", Path::new("key")).is_err());
    }
    // S-UB-14
    #[cfg(windows)]
    #[test]
    fn acl_checked_user_only() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join("key");
        std::fs::write(&path, "private").unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let result = crate::proc::cmd("icacls.exe")
            .arg(&path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "icacls could not restrict the TempDir key ACL"
        );
        check_acl(&path).expect("current user only must be accepted");
        let result = crate::proc::cmd("icacls.exe")
            .arg(&path)
            .args(["/grant", "*S-1-1-0:R"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "icacls could not add Everyone to the TempDir key ACL"
        );
        assert!(check_acl(&path).is_err());
    }
}
