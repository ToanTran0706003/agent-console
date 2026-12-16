use crate::{model::SshProblem, proc};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use SshProblem::{AgentAddFailed, AgentCleanupFailed, KeyInvalid, Unavailable};

#[derive(Debug, PartialEq, Copy, Clone)]
pub(crate) enum AgentStatus {
    Running,
    Disabled,
    Stopped,
}

pub(crate) struct CheckedKey {
    path: PathBuf,
    _parents: Vec<File>,
    file: File,
    id: (u64, u64),
    pub(crate) fingerprint: String,
    pub(crate) encrypted: bool,
    pub(crate) cancelled: Arc<AtomicBool>,
}

#[cfg(windows)]
fn file_id(file: &File) -> Result<(u64, u64), SshProblem> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the open file outlives this call and info is writable.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
    {
        return Err(KeyInvalid);
    }
    Ok((
        u64::from(info.dwVolumeSerialNumber),
        u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
    ))
}
#[cfg(not(windows))]
fn file_id(file: &File) -> Result<(u64, u64), SshProblem> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata().map_err(|_| KeyInvalid)?;
    if m.nlink() != 1 {
        return Err(KeyInvalid);
    }
    Ok((m.dev(), m.ino()))
}

impl CheckedKey {
    pub(crate) fn revalidate(&self) -> Result<(), SshProblem> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(SshProblem::Stale);
        }
        let current =
            super::sshkey::open_checked(&self.path, false).map_err(|_| SshProblem::Stale)?;
        if file_id(&current)? != self.id || file_id(&self.file)? != self.id {
            return Err(SshProblem::Stale);
        }
        Ok(())
    }
}

pub(super) fn open_key(path: &Path) -> Result<CheckedKey, SshProblem> {
    super::endpoint::ssh_path(path).map_err(|_| KeyInvalid)?;
    match path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "ppk" => return Err(SshProblem::Ppk),
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => {
            return Err(SshProblem::Archive)
        }
        _ => {}
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let Some(Component::Prefix(p)) = path.components().next() else {
            return Err(KeyInvalid);
        };
        let Prefix::Disk(letter) = p.kind() else {
            return Err(KeyInvalid);
        };
        let drive = [u16::from(letter), 58, 92, 0];
        // SAFETY: NUL-terminated drive root.
        if unsafe { GetDriveTypeW(drive.as_ptr()) } != 3 {
            return Err(KeyInvalid);
        }
        for part in path.components() {
            if let Component::Normal(n) = part {
                let name = n.to_str().ok_or(KeyInvalid)?;
                let stem = name
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_ascii_uppercase();
                if name.ends_with(['.', ' '])
                    || matches!(
                        stem.as_str(),
                        "NUL" | "CON" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
                    )
                    || (stem.starts_with("COM") || stem.starts_with("LPT"))
                        && stem.len() == 4
                        && stem.as_bytes()[3].is_ascii_digit()
                {
                    return Err(KeyInvalid);
                }
            }
        }
    }
    let mut parents = Vec::new();
    for parent in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if parent.parent().is_some() {
            parents.push(super::sshkey::open_checked(parent, true).map_err(|_| KeyInvalid)?);
        }
    }
    let file = super::sshkey::open_checked(path, false).map_err(|_| KeyInvalid)?;
    let id = file_id(&file)?;
    Ok(CheckedKey {
        path: path.into(),
        _parents: parents,
        file,
        id,
        fingerprint: String::new(),
        encrypted: false,
        cancelled: Arc::default(),
    })
}

#[cfg(windows)]
fn system_dir() -> Result<PathBuf, SshProblem> {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 512];
    // SAFETY: buf is writable for its reported capacity.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(Unavailable);
    }
    Ok(PathBuf::from(
        String::from_utf16(&buf[..n]).map_err(|_| Unavailable)?,
    ))
}
#[cfg(not(windows))]
fn system_dir() -> Result<PathBuf, SshProblem> {
    Err(Unavailable)
}

pub(super) fn tool(exe: &str) -> Result<std::process::Command, SshProblem> {
    let system = system_dir()?;
    let program = if exe == "sc.exe" {
        system.join(exe)
    } else {
        system.join("OpenSSH").join(exe)
    };
    let mut cmd = proc::cmd(program);
    cmd.stdin(std::process::Stdio::null())
        .env_remove("SSH_AUTH_SOCK")
        .env_remove("SSH_ASKPASS")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env_remove("DISPLAY");
    Ok(cmd)
}
fn capture(cmd: std::process::Command) -> Result<proc::Captured, SshProblem> {
    use super::gate::{HostGate, Priority};
    let output = HostGate::global()
        .run("local", Priority::User, None, cmd, Duration::from_secs(5))
        .map_err(|_| Unavailable)?
        .ok_or(Unavailable)?;
    if output.stdout.len() > 65536 || output.stderr.len() > 65536 {
        return Err(Unavailable);
    }
    Ok(output)
}
fn fingerprint(path: &Path) -> Result<String, SshProblem> {
    let mut cmd = tool("ssh-keygen.exe")?;
    cmd.args(["-l", "-E", "sha256", "-f"]).arg(path);
    let out = capture(cmd)?;
    if !out.success || out.stdout.lines().count() != 1 {
        return Err(KeyInvalid);
    }
    out.stdout
        .split_whitespace()
        .nth(1)
        .filter(|s| s.starts_with("SHA256:") && s.len() == 50)
        .map(String::from)
        .ok_or(KeyInvalid)
}

pub(crate) fn check_key_file(path: &Path) -> Result<CheckedKey, SshProblem> {
    let mut key = open_key(path)?;
    let mut cmd = tool("ssh-keygen.exe")?;
    cmd.args(["-y", "-P", "", "-f"]).arg(path);
    let out = capture(cmd)?;
    if !out.success {
        let text = out.stderr.to_ascii_lowercase();
        if text.contains("bad permissions") || text.contains("unprotected private key file") {
            return Err(SshProblem::Permissions);
        }
        if !text.contains("incorrect passphrase supplied to decrypt private key") {
            return Err(KeyInvalid);
        }
        key.encrypted = true;
    }
    key.fingerprint = fingerprint(path)?;
    key.revalidate()?;
    Ok(key)
}

pub(crate) trait SshAgent: Send + Sync {
    fn status(&self) -> Result<AgentStatus, SshProblem>;
    fn contains(&self, key: &CheckedKey) -> Result<bool, SshProblem>;
    fn add_visible(&self, key: &CheckedKey) -> Result<(), SshProblem>;
    fn remove_identity(&self, fingerprint: &str) -> Result<(), SshProblem>;
}
pub(crate) struct WindowsSshAgent;

#[cfg(windows)]
fn visible(key: &CheckedKey) -> Result<(), SshProblem> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null;
    use windows_sys::Win32::System::Threading::*;
    let system = system_dir()?;
    let exe = system.join("OpenSSH").join("ssh-add.exe");
    let app: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let mut args: Vec<_> = format!("\"{}\" \"{}\"", exe.display(), key.path.display())
        .encode_utf16()
        .chain([0])
        .collect();
    let env: Vec<_> = format!(
        "SSH_ASKPASS_REQUIRE=never\0SystemRoot={}\0\0",
        system.parent().ok_or(Unavailable)?.display()
    )
    .encode_utf16()
    .collect();
    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    key.revalidate()?;
    // SAFETY: buffers are terminated, command line is writable, no handles or standard streams are inherited.
    if unsafe {
        CreateProcessW(
            app.as_ptr(),
            args.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NEW_CONSOLE | CREATE_UNICODE_ENVIRONMENT,
            env.as_ptr().cast(),
            null(),
            &si,
            &mut pi,
        )
    } == 0
    {
        return Err(AgentAddFailed);
    }
    // SAFETY: successful CreateProcessW transfers both valid handles to us exactly once.
    let (process, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(pi.hProcess),
            OwnedHandle::from_raw_handle(pi.hThread),
        )
    };
    let handle = process.as_raw_handle();
    loop {
        // SAFETY: process owns handle for this loop. Only this request's console can be terminated.
        match unsafe { WaitForSingleObject(handle, 100) } {
            0 => break,
            258 if !key.cancelled.load(Ordering::Acquire) => continue,
            _ => {
                unsafe {
                    TerminateProcess(handle, 1);
                    WaitForSingleObject(handle, 5000);
                }
                return Err(AgentAddFailed);
            }
        }
    }
    let mut code = 1;
    // SAFETY: the process handle is live and code is writable.
    if unsafe { GetExitCodeProcess(handle, &mut code) } == 0 || code != 0 {
        return Err(AgentAddFailed);
    }
    Ok(())
}
#[cfg(not(windows))]
fn visible(_: &CheckedKey) -> Result<(), SshProblem> {
    Err(Unavailable)
}

fn member(fp: &str) -> Result<bool, SshProblem> {
    let mut list = tool("ssh-add.exe")?;
    list.args(["-l", "-E", "sha256"]);
    let result = capture(list)?;
    if !result.success {
        if result.stdout.trim() == "The agent has no identities." {
            return Ok(false);
        }
        return Err(Unavailable);
    }
    Ok(result
        .stdout
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(fp)))
}

impl SshAgent for WindowsSshAgent {
    fn status(&self) -> Result<AgentStatus, SshProblem> {
        let query = |operation: &str, field: &str| -> Result<u32, SshProblem> {
            let mut cmd = tool("sc.exe")?;
            cmd.args([operation, "ssh-agent"]);
            let output = capture(cmd)?;
            if !output.success {
                return Err(Unavailable);
            }
            output
                .stdout
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(k, _)| k.trim() == field)
                .and_then(|(_, v)| v.split_whitespace().next()?.parse().ok())
                .ok_or(Unavailable)
        };
        if query("qc", "START_TYPE")? == 4 {
            Ok(AgentStatus::Disabled)
        } else if query("query", "STATE")? == 4 {
            Ok(AgentStatus::Running)
        } else {
            Ok(AgentStatus::Stopped)
        }
    }
    fn contains(&self, key: &CheckedKey) -> Result<bool, SshProblem> {
        member(&key.fingerprint)
    }
    fn add_visible(&self, key: &CheckedKey) -> Result<(), SshProblem> {
        visible(key)
    }
    fn remove_identity(&self, fp: &str) -> Result<(), SshProblem> {
        use std::io::Write;
        if !member(fp)? {
            return Ok(());
        }
        let mut cmd = tool("ssh-add.exe")?;
        cmd.arg("-L");
        let list = capture(cmd)?;
        if !list.success {
            return Err(AgentCleanupFailed);
        }
        // Pass only an independently fingerprinted public identity to -d. Never infer it from list order.
        for line in list.stdout.lines().take(128) {
            let mut words = line.split_whitespace();
            let (Some(kind), Some(blob)) = (words.next(), words.next()) else {
                return Err(AgentCleanupFailed);
            };
            let path = std::env::temp_dir().join(format!("{}.pub", uuid::Uuid::new_v4()));
            let mut output = File::create_new(&path).map_err(|_| AgentCleanupFailed)?;
            let result = (|| {
                writeln!(output, "{kind} {blob}").map_err(|_| AgentCleanupFailed)?;
                drop(output);
                let _held =
                    super::sshkey::open_checked(&path, false).map_err(|_| AgentCleanupFailed)?;
                if fingerprint(&path)? != fp {
                    return Ok(false);
                }
                let mut remove = tool("ssh-add.exe")?;
                remove.arg("-d").arg(&path);
                if !capture(remove)?.success || member(fp)? {
                    return Err(AgentCleanupFailed);
                }
                Ok(true)
            })();
            std::fs::remove_file(path).map_err(|_| AgentCleanupFailed)?;
            if result? {
                return Ok(());
            }
        }
        Err(AgentCleanupFailed)
    }
}

#[derive(Default)]
struct Lease {
    owners: HashSet<String>,
    sessions: HashMap<String, String>,
    remember: bool,
    loaded_here: bool,
}

#[derive(Default)]
struct State {
    stopping: bool,
    by_owner: HashMap<String, String>,
    leases: HashMap<String, Arc<Mutex<Lease>>>,
    pending: HashMap<String, Arc<AtomicBool>>,
}
pub(crate) struct AgentLeases {
    agent: Arc<dyn SshAgent>,
    state: Mutex<State>,
}

impl AgentLeases {
    pub(crate) fn new(agent: Arc<dyn SshAgent>) -> Self {
        Self {
            agent,
            state: Mutex::default(),
        }
    }
    fn entries(&self) -> Vec<(String, Arc<Mutex<Lease>>)> {
        self.state
            .lock()
            .unwrap()
            .leases
            .iter()
            .map(|(fp, l)| (fp.clone(), l.clone()))
            .collect()
    }
    // Never wait for another fingerprint's visible console while closing a session.
    fn owned(&self, owner: &str) -> Option<(String, Arc<Mutex<Lease>>)> {
        let state = self.state.lock().unwrap();
        let fp = state.by_owner.get(owner)?;
        Some((fp.clone(), state.leases.get(fp)?.clone()))
    }
    pub(crate) fn loaded(&self, key: &CheckedKey) -> Result<bool, SshProblem> {
        if !key.encrypted {
            return Ok(true);
        }
        match self.agent.status()? {
            AgentStatus::Running => self.agent.contains(key),
            AgentStatus::Disabled => Err(SshProblem::AgentDisabled),
            AgentStatus::Stopped => Err(SshProblem::AgentStopped),
        }
    }
    pub(crate) fn acquire(
        &self,
        owner: &str,
        key: &CheckedKey,
        remember: bool,
    ) -> Result<(), SshProblem> {
        self.acquire_inner(owner, key, remember, true)
    }
    pub(super) fn acquire_loaded(&self, owner: &str, key: &CheckedKey) -> Result<(), SshProblem> {
        self.acquire_inner(owner, key, false, false)
    }
    fn acquire_inner(
        &self,
        owner: &str,
        key: &CheckedKey,
        remember: bool,
        allow_console: bool,
    ) -> Result<(), SshProblem> {
        key.revalidate()?;
        if !key.encrypted {
            return Ok(());
        }
        let entry = {
            let mut state = self.state.lock().unwrap();
            if state.stopping || state.pending.contains_key(owner) {
                return Err(SshProblem::Stale);
            }
            if state
                .by_owner
                .get(owner)
                .is_some_and(|fp| fp != &key.fingerprint)
            {
                return Err(SshProblem::Stale);
            }
            state.by_owner.insert(owner.into(), key.fingerprint.clone());
            state.pending.insert(owner.into(), key.cancelled.clone());
            state
                .leases
                .entry(key.fingerprint.clone())
                .or_default()
                .clone()
        };
        let mut lease = entry.lock().unwrap();
        let result = (|| {
            key.revalidate()?;
            if !self.loaded(key)? {
                lease.loaded_here = false;
                if !allow_console {
                    return Err(AgentAddFailed);
                }
                let added = self.agent.add_visible(key);
                let present = self.agent.contains(key).map_err(|_| AgentCleanupFailed)?;
                if added.is_err() && present {
                    return Err(AgentCleanupFailed);
                }
                added?;
                if !present {
                    return Err(AgentAddFailed);
                }
                lease.loaded_here = true;
            }
            key.revalidate()?;
            lease.remember |= remember;
            lease.owners.insert(owner.into());
            self.state
                .lock()
                .unwrap()
                .by_owner
                .insert(owner.into(), key.fingerprint.clone());
            Ok(())
        })();
        let mut state = self.state.lock().unwrap();
        state.pending.remove(owner);
        if result.is_err() && !lease.owners.contains(owner) {
            state.by_owner.remove(owner);
        }
        drop(state);
        if result.is_err() {
            self.cleanup(&key.fingerprint, &mut lease)?
        }
        result
    }
    fn cleanup(&self, fp: &str, lease: &mut Lease) -> Result<(), SshProblem> {
        if lease.owners.is_empty() {
            if lease.loaded_here && !lease.remember {
                self.agent
                    .remove_identity(fp)
                    .map_err(|_| AgentCleanupFailed)?;
            }
            *lease = Lease::default();
        }
        Ok(())
    }
    pub(crate) fn transfer(&self, from: &str, to: &str) -> Result<(), SshProblem> {
        if let Some((fp, entry)) = self.owned(from) {
            let mut lease = entry.lock().unwrap();
            let mut state = self.state.lock().unwrap();
            if state.stopping || state.by_owner.get(to).is_some_and(|other| other != &fp) {
                return Err(SshProblem::Stale);
            }
            if lease.owners.remove(from) {
                lease.owners.insert(to.into());
                state.by_owner.remove(from);
                state.by_owner.insert(to.into(), fp);
            }
        }
        Ok(())
    }
    pub(crate) fn session_started(&self, host: &str, id: &str) {
        if let Some((fp, entry)) = self.owned(host) {
            let mut lease = entry.lock().unwrap();
            if lease.owners.remove(host) || lease.sessions.values().any(|h| h == host) {
                lease.owners.insert(id.into());
                lease.sessions.insert(id.into(), host.into());
                self.state.lock().unwrap().by_owner.insert(id.into(), fp);
            }
        }
    }
    pub(crate) fn release(&self, owner: &str) -> Result<(), SshProblem> {
        if let Some(cancel) = self.state.lock().unwrap().pending.get(owner) {
            cancel.store(true, Ordering::Release)
        }
        if let Some((fp, entry)) = self.owned(owner) {
            let mut lease = entry.lock().unwrap();
            if let Some(host) = lease.sessions.remove(owner) {
                if !lease.sessions.values().any(|h| h == &host) && !lease.owners.contains(&host) {
                    self.state.lock().unwrap().by_owner.remove(&host);
                }
            }
            if lease.owners.remove(owner) {
                self.state.lock().unwrap().by_owner.remove(owner);
                self.cleanup(&fp, &mut lease)?;
            }
        }
        Ok(())
    }
    pub(crate) fn end(&self, owner: &str) {
        if self.release(owner).is_err() {
            tracing::warn!("SSH agent cleanup failed");
        }
    }
    pub(crate) fn shutdown(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.stopping = true;
            for cancel in state.pending.values() {
                cancel.store(true, Ordering::Release)
            }
        }
        for (fp, entry) in self.entries() {
            let mut lease = entry.lock().unwrap();
            lease.owners.clear();
            if self.cleanup(&fp, &mut lease).is_err() {
                tracing::warn!("SSH agent cleanup failed");
            }
        }
    }
}
#[cfg(test)]
fn fixture(dir: &Path, encrypted: bool) -> CheckedKey {
    let path = dir.join(uuid::Uuid::new_v4().to_string());
    File::create_new(&path).unwrap();
    let mut key = open_key(&path).unwrap();
    key.encrypted = encrypted;
    key.fingerprint = "SHA256:fixture".into();
    key
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

    struct FakeSshAgent {
        status: AgentStatus,
        loaded: AtomicBool,
        consoles: AtomicUsize,
        removes: AtomicUsize,
        fail_remove: AtomicBool,
        cancel: AtomicBool,
    }
    impl FakeSshAgent {
        fn new(status: AgentStatus, loaded: bool) -> Arc<Self> {
            Arc::new(Self {
                status,
                loaded: AtomicBool::new(loaded),
                consoles: AtomicUsize::new(0),
                removes: AtomicUsize::new(0),
                fail_remove: AtomicBool::new(false),
                cancel: AtomicBool::new(false),
            })
        }
    }
    impl SshAgent for FakeSshAgent {
        fn status(&self) -> Result<AgentStatus, SshProblem> {
            Ok(self.status)
        }
        fn contains(&self, _: &CheckedKey) -> Result<bool, SshProblem> {
            Ok(self.loaded.load(SeqCst))
        }
        fn add_visible(&self, _: &CheckedKey) -> Result<(), SshProblem> {
            self.consoles.fetch_add(1, SeqCst);
            if self.cancel.load(SeqCst) {
                return Err(SshProblem::AgentAddFailed);
            }
            self.loaded.store(true, SeqCst);
            Ok(())
        }
        fn remove_identity(&self, fingerprint: &str) -> Result<(), SshProblem> {
            assert_eq!(fingerprint, "SHA256:fixture");
            self.removes.fetch_add(1, SeqCst);
            if self.fail_remove.load(SeqCst) {
                return Err(SshProblem::AgentCleanupFailed);
            }
            self.loaded.store(false, SeqCst);
            Ok(())
        }
    }
    #[test]
    fn bughunt_removing_host_releases_unused_temporary_identity() {
        let dir = crate::testing::temp_dir();
        let agent = FakeSshAgent::new(AgentStatus::Running, false);
        let db = crate::db::Db::open(&dir.path().join("fixture.db")).unwrap();
        let mut hosts = crate::hosts::HostService::new(Arc::new(db));
        hosts.identities = Arc::new(AgentLeases::new(agent.clone()));
        let key = fixture(dir.path(), true);
        let mut host = crate::hosts::exec::rows::ssh("box");
        host.id = format!("ssh:direct:{}", uuid::Uuid::new_v4());
        host.target = None;
        host.ssh_checked = Some(true);
        host.ssh_endpoint = Some(crate::model::SshEndpoint {
            address: "box.test".into(),
            port: 22,
            user: "dev".into(),
            key_path: Some(key.path.clone()),
            known_hosts: dir.path().join("ssh").join("known_hosts"),
        });
        hosts.insert_checked(&host).unwrap();
        hosts.identities.acquire("check", &key, false).unwrap();
        hosts.identities.transfer("check", &host.id).unwrap();

        hosts.remove(&host.id).unwrap();
        assert!(
            !agent.loaded.load(SeqCst),
            "temporary identity still loaded"
        );

        hosts.insert_checked(&host).unwrap();
        hosts.identities.acquire("retry", &key, false).unwrap();
        hosts.identities.transfer("retry", &host.id).unwrap();
        agent.fail_remove.store(true, SeqCst);
        assert!(hosts.remove(&host.id).is_err());
        assert!(hosts.get(&host.id).is_err());
        assert!(agent.loaded.load(SeqCst));
    }

    #[test]
    fn vanished_identity_never_opens_console_on_advance() {
        let agent = FakeSshAgent::new(AgentStatus::Running, true);
        let leases = AgentLeases::new(agent.clone());
        let dir = crate::testing::temp_dir();
        let key = fixture(dir.path(), true);
        assert!(leases.loaded(&key).unwrap());
        agent.loaded.store(false, SeqCst);
        assert_eq!(
            leases.acquire_loaded("check", &key),
            Err(SshProblem::AgentAddFailed)
        );
        assert_eq!(agent.consoles.load(SeqCst), 0);
    }
    #[test]
    fn temporary_identity_survives_reconnect_and_last_session_releases_it() {
        let agent = FakeSshAgent::new(AgentStatus::Running, false);
        let leases = AgentLeases::new(agent.clone());
        let dir = crate::testing::temp_dir();
        let key = fixture(dir.path(), true);
        leases.acquire("check", &key, false).unwrap();
        assert_eq!(
            agent.consoles.load(SeqCst),
            1,
            "one visible OpenSSH console for an unloaded encrypted identity"
        );
        leases.transfer("check", "host").unwrap();
        leases.session_started("host", "first");
        leases.session_started("host", "first");
        leases.session_started("host", "second");
        leases.release("first").unwrap();
        assert!(agent.loaded.load(SeqCst));
        leases.release("second").unwrap();
        assert!(!agent.loaded.load(SeqCst));
        assert_eq!(agent.removes.load(SeqCst), 1);
    }
    #[test]
    fn no_console_or_removal_for_plain_preloaded_or_unavailable() {
        let dir = crate::testing::temp_dir();
        for (status, plain, preloaded, result) in [
            (AgentStatus::Running, true, false, Ok(())),
            (AgentStatus::Running, false, true, Ok(())),
            (
                AgentStatus::Disabled,
                false,
                false,
                Err(SshProblem::AgentDisabled),
            ),
            (
                AgentStatus::Stopped,
                false,
                false,
                Err(SshProblem::AgentStopped),
            ),
        ] {
            let agent = FakeSshAgent::new(status, preloaded);
            let leases = AgentLeases::new(agent.clone());
            assert_eq!(
                leases.acquire("check", &fixture(dir.path(), !plain), false),
                result
            );
            leases.release("check").unwrap();
            assert_eq!(agent.consoles.load(SeqCst) + agent.removes.load(SeqCst), 0);
        }
    }
    #[test]
    fn lease_join_remember_and_cleanup_failure() {
        let dir = crate::testing::temp_dir();
        let key = fixture(dir.path(), true);
        for remember in [false, true] {
            let agent = FakeSshAgent::new(AgentStatus::Running, false);
            let leases = AgentLeases::new(agent.clone());
            std::thread::scope(|scope| {
                scope.spawn(|| leases.acquire("a", &key, false).unwrap());
                scope.spawn(|| leases.acquire("b", &key, remember).unwrap());
            });
            leases.release("a").unwrap();
            assert!(agent.loaded.load(SeqCst));
            assert_eq!(agent.consoles.load(SeqCst), 1);
            agent.fail_remove.store(true, SeqCst);
            assert_eq!(
                leases.release("b"),
                if remember {
                    Ok(())
                } else {
                    Err(SshProblem::AgentCleanupFailed)
                }
            );
            agent.fail_remove.store(false, SeqCst);
            leases.shutdown();
            assert_eq!(agent.loaded.load(SeqCst), remember);
        }
        let agent = FakeSshAgent::new(AgentStatus::Running, false);
        agent.cancel.store(true, SeqCst);
        let leases = AgentLeases::new(agent.clone());
        assert_eq!(
            leases.acquire("a", &key, false),
            Err(SshProblem::AgentAddFailed)
        );
        leases.shutdown();
        assert_eq!(agent.removes.load(SeqCst), 0);
    }

    #[test]
    fn reject_unsafe_paths_before_opening_or_selecting_an_agent() {
        let dir = crate::testing::temp_dir();
        for suffix in ["Zip", "RAR", "7z", "tar", "GZ", "tgz", "bz2", "xz"] {
            assert!(matches!(
                open_key(&dir.path().join(format!("key.{suffix}"))),
                Err(SshProblem::Archive)
            ));
        }
        assert!(matches!(
            open_key(&dir.path().join("key.PpK")),
            Err(SshProblem::Ppk)
        ));
        for path in [
            Path::new("relative"),
            Path::new(r"\\server.invalid\share\key"),
            Path::new(r"\\?\C:\key"),
            Path::new("C:/key:stream"),
        ] {
            assert!(matches!(open_key(path), Err(KeyInvalid)));
        }
        assert!(open_key(dir.path()).is_err());
        let a = dir.path().join("one");
        let b = dir.path().join("two");
        File::create_new(&a).unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        assert!(open_key(&a).is_err());
        std::fs::remove_file(&b).unwrap();
        let mut checked = open_key(&a).unwrap();
        checked.id.1 ^= 1;
        assert_eq!(checked.revalidate(), Err(SshProblem::Stale));
    }

    #[test]
    fn shutdown_releases_unused_saved_identity_and_cancellation_never_adds() {
        let dir = crate::testing::temp_dir();
        let key = fixture(dir.path(), true);
        let agent = FakeSshAgent::new(AgentStatus::Running, false);
        let leases = AgentLeases::new(agent.clone());
        leases.acquire("check", &key, false).unwrap();
        leases.transfer("check", "saved").unwrap();
        leases.shutdown();
        leases.shutdown();
        assert_eq!(agent.removes.load(SeqCst), 1);
        assert_eq!(leases.acquire("late", &key, false), Err(SshProblem::Stale));
        let leases = AgentLeases::new(agent.clone());
        key.cancelled.store(true, SeqCst);
        assert_eq!(
            leases.acquire("cancelled", &key, false),
            Err(SshProblem::Stale)
        );
        assert_eq!(agent.consoles.load(SeqCst), 1);
    }

    #[test]
    fn unrelated_session_end_does_not_wait_for_another_owners_console() {
        let dir = crate::testing::temp_dir();
        let key = fixture(dir.path(), true);
        let agent = FakeSshAgent::new(AgentStatus::Running, false);
        let leases = AgentLeases::new(agent);
        leases.acquire("check", &key, false).unwrap();
        let entry = leases.entries().pop().unwrap().1;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let busy = entry.lock().unwrap();
            scope.spawn(|| {
                leases.end("unrelated");
                tx.send(()).unwrap();
            });
            let released = rx.recv_timeout(Duration::from_secs(2)).is_ok();
            drop(busy);
            assert!(
                released,
                "an unrelated terminal must not block behind a console"
            );
        });
    }
}
