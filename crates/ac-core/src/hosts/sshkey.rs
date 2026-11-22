use crate::{proc, Core, CoreError, Result};
use std::ffi::OsString;
use std::path::Path;

fn refused() -> CoreError {
    CoreError::Invalid("SSH key operation refused".into())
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
        work_root: None,
    };
    // Reuse the reviewed transport's script validation and remote quoting. Only this password terminal drops
    // BatchMode; the transport's connection/keepalive options and no-multiplexing policy remain intact.
    let (_, transport) =
        super::exec::host_argv(&host, None, "sh", &["-c", INSTALL_SCRIPT, "sh", key])?;
    let transport: Vec<String> = transport
        .into_iter()
        .map(|s| s.into_string().map_err(|_| refused()))
        .collect::<Result<_>>()?;
    let mut args: Vec<String> = [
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
fn create_with(
    root: &Path,
    name: &str,
    generate: impl FnOnce(&Path) -> Result<()>,
    acl: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    if !valid_name(name) {
        return Err(refused());
    }
    std::fs::create_dir_all(root)?;
    let private = root.join(name);
    let public = private.with_extension("pub");
    if private.symlink_metadata().is_ok() || public.symlink_metadata().is_ok() {
        return Err(CoreError::Conflict("SSH key already exists".into()));
    }
    let staging = root.join(format!(".create-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&staging)?;
    let staged = staging.join("key");
    let result: Result<()> = (|| {
        generate(&staged)?;
        acl(&staged)?;
        read_public(&staged.with_extension("pub"))?;
        std::fs::hard_link(staged.with_extension("pub"), &public)?;
        if let Err(error) = std::fs::hard_link(&staged, &private) {
            let _ = std::fs::remove_file(&public);
            return Err(error.into());
        }
        Ok(())
    })();
    let cleanup = std::fs::remove_dir_all(&staging);
    result?;
    cleanup?;
    Ok(())
}

fn read_public(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?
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
) -> Result<SshKey> {
    let path = root.join(name);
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
        let root = self.data_dir.join("ssh");
        target_parts(&format!("{user}@{host_name}"))?;
        config_snippet_value(&alias, &host_name, &user, &root.join(&name))?;
        create_with(
            &root,
            &name,
            |path| run_keygen(&keygen_argv(path)).map(|_| ()),
            check_acl,
        )?;
        let config = super::home_dir().map(|home| super::ssh_config_path(&home));
        describe(&root, &name, &alias, &host_name, &user, config.as_deref())
    }
    pub fn ssh_key_list(&self) -> Result<Vec<SshKey>> {
        let root = self.data_dir.join("ssh");
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        let config = super::home_dir().map(|home| super::ssh_config_path(&home));
        let mut keys = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if valid_name(&name) && entry.file_type()?.is_file() {
                keys.push(describe(
                    &root,
                    &name,
                    &name,
                    "host",
                    "user",
                    config.as_deref(),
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
        let result = (|| {
            for path in [
                self.data_dir.join("ssh").join(&name),
                self.data_dir.join("ssh").join(&name).with_extension("pub"),
            ] {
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
        read_public(&self.data_dir.join("ssh").join(name).with_extension("pub"))
    }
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
        let args = install_argv("user@host:2222", KEY).unwrap();
        assert!(args.windows(2).any(|w| w == ["-p", "2222"]));
        assert!(args.contains(&"PubkeyAuthentication=no".into()));
        assert!(args.contains(&"PreferredAuthentications=password,keyboard-interactive".into()));
        assert!(!args.iter().any(|a| a.contains("BatchMode")));
        assert!(args.last().unwrap().contains(KEY));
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
        let dir = tempfile::tempdir().unwrap();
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
