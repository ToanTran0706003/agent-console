use super::*;
use crate::model::SessionState;
use std::path::{Component, PathBuf};

pub(crate) const LXSS_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
const LOG_CAP: u64 = 1024 * 1024;
#[cfg(test)]
thread_local! {
    static TEST_FREE_BYTES: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    static TEST_VHDX_BYTES: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn conflict(key: &str) -> CoreError {
    CoreError::Conflict(key.into())
}
fn absolute_path(path: PathBuf) -> Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(conflict("wsl_path_refused"));
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::VerbatimDisk(drive) => {
                    let mut plain = PathBuf::from(format!("{}:\\", char::from(drive)));
                    plain.extend(path.components().skip(2));
                    return Ok(plain);
                }
                Prefix::Disk(_) => {}
                _ => return Err(conflict("wsl_path_refused")),
            },
            _ => return Err(conflict("wsl_path_refused")),
        }
    }
    Ok(path)
}
fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
fn folder_path(path: PathBuf) -> Result<PathBuf> {
    let path = absolute_path(path)?;
    let meta = std::fs::symlink_metadata(&path)?;
    if !meta.is_dir() || is_link(&meta) {
        return Err(conflict("wsl_path_refused"));
    }
    // Resolve ancestor junctions before passing paths to a process or cleaning up.
    absolute_path(path.canonicalize()?)
}
fn export_path(root: &Path, name: &str, stamp: &str) -> Result<PathBuf> {
    for suffix in 1u64.. {
        let suffix = if suffix == 1 {
            String::new()
        } else {
            format!("-{suffix}")
        };
        let path = root.join(format!("{name}-{stamp}{suffix}.tar"));
        // Reserve our own file atomically; an existing archive is never opened for writing.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(conflict("file_exists"))
}
fn free_bytes(path: &Path) -> Result<u64> {
    let path = absolute_path(path.to_owned())?;
    #[cfg(test)]
    if let Some(bytes) = TEST_FREE_BYTES.get() {
        return Ok(bytes);
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        if wide.contains(&0) {
            return Err(conflict("wsl_path_refused"));
        }
        wide.push(0);
        let mut bytes = 0;
        // SAFETY: wide is NUL terminated and bytes is writable for the duration of the call.
        if unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut bytes,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != 0
        {
            return Ok(bytes);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    Err(conflict("free_space_unknown"))
}
fn needs_space(path: &Path, need: u64) -> Result<()> {
    let free = free_bytes(path)?;
    if free < need {
        return Err(conflict(&format!(
            "not_enough_space:{:.1}:{:.1}",
            need as f64 / (1u64 << 30) as f64,
            free as f64 / (1u64 << 30) as f64
        )));
    }
    Ok(())
}
pub(crate) fn distro_base(text: &str, name: &str) -> Option<PathBuf> {
    let mut distribution = None;
    let mut base = None;
    for line in text.lines().chain(std::iter::once("HKEY_")) {
        let line = line.trim();
        if line.starts_with("HKEY_") {
            if distribution.is_some_and(|n: &str| n.eq_ignore_ascii_case(name)) {
                return base.and_then(|p: &str| absolute_path(PathBuf::from(p)).ok());
            }
            distribution = None;
            base = None;
        } else if let Some((key, rest)) = line.split_once(char::is_whitespace) {
            let rest = rest.trim_start();
            if let Some((kind, value)) = rest.split_once(char::is_whitespace) {
                if kind == "REG_SZ" || kind == "REG_EXPAND_SZ" {
                    if key.eq_ignore_ascii_case("DistributionName") {
                        distribution = Some(value.trim());
                    }
                    if key.eq_ignore_ascii_case("BasePath") {
                        base = Some(value.trim());
                    }
                }
            }
        }
    }
    None
}
// The UI parser omits Docker Desktop's distros; name ownership checks must include them.
fn all_distro_rows(bytes: &[u8]) -> Vec<(String, Option<u8>)> {
    let text = crate::hosts::decode_wsl_output(bytes);
    let mut rows = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .peekable();
    rows.next_if(|line| {
        line.split_whitespace()
            .next_back()
            .is_none_or(|w| w.parse::<u8>().is_err())
    });
    rows.filter_map(|row| {
        let mut words = row.trim_start_matches('*').split_whitespace();
        let name = words.next()?;
        let version = words.next_back()?.parse().ok();
        Some((name.to_owned(), version))
    })
    .collect()
}
struct JobTemp(PathBuf);
impl JobTemp {
    fn new(root: &Path) -> Result<Arc<Self>> {
        let parent = std::path::absolute(root.join("ops"))?;
        std::fs::create_dir_all(&parent)?;
        let path = parent.join(crate::ids::new_id());
        std::fs::create_dir(&path)?;
        Ok(Arc::new(Self(path)))
    }
}
impl Drop for JobTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
struct ImportFolder {
    path: PathBuf,
    created: bool,
    registered: Arc<AtomicBool>,
}
fn import_folders() -> &'static Mutex<std::collections::HashSet<PathBuf>> {
    static FOLDERS: std::sync::OnceLock<Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    FOLDERS.get_or_init(Default::default)
}
fn folder_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.as_os_str().to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_owned()
    }
}
impl Drop for ImportFolder {
    fn drop(&mut self) {
        import_folders()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&folder_key(&self.path));
    }
}
struct CloneTar(PathBuf);
impl Drop for CloneTar {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
impl ImportFolder {
    fn prepare(path: PathBuf) -> Result<Self> {
        let path = absolute_path(path)?;
        let parent = path.parent().ok_or_else(|| conflict("wsl_path_refused"))?;
        std::fs::create_dir_all(parent)?;
        let created = match std::fs::create_dir(&path) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
            Err(e) => return Err(e.into()),
        };
        let path = folder_path(path)?;
        let mut folders = import_folders()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if folders.contains(&folder_key(&path)) {
            return Err(conflict("folder_in_use"));
        }
        if std::fs::read_dir(&path)?.next().is_some() {
            return Err(conflict("import_folder_not_empty"));
        }
        folders.insert(folder_key(&path));
        Ok(Self {
            path,
            created,
            registered: Arc::new(AtomicBool::new(false)),
        })
    }
    fn cleanup(&self, sessions: &crate::sessions::SessionService) {
        if self.registered.load(Ordering::SeqCst) {
            return;
        }
        let _reservation = sessions
            .worktrees
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !matches!(
            super::contains_local_worktree(&sessions.db, &self.path),
            Ok(false)
        ) {
            return;
        }
        if std::fs::symlink_metadata(&self.path).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
            if self.created {
                let _ = std::fs::remove_dir_all(&self.path);
            } else if let Ok(entries) = std::fs::read_dir(&self.path) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if entry.file_type().is_ok_and(|t| t.is_dir()) {
                        let _ = std::fs::remove_dir_all(path);
                    } else {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        }
    }
}
fn run_transfer(
    runner: &dyn OpsRunner,
    control: &JobControl,
    args: &[OsString],
    log: &Path,
) -> Result<()> {
    if control.cancelled() {
        return Err(conflict("op_cancelled"));
    }
    let handle = runner.spawn_to_file(Path::new("wsl.exe"), args, log, LOG_CAP)?;
    control.set_handle(handle.clone());
    if !handle.wait()? {
        return Err(CoreError::Process("wsl_transfer_failed".into()));
    }
    if control.cancelled() {
        return Err(conflict("op_cancelled"));
    }
    Ok(())
}
/// assumption until M14-T01: a failed import leaves no registered distro; re-check anyway.
fn import_transfer(
    runner: &dyn OpsRunner,
    control: &JobControl,
    name: &str,
    folder: &Path,
    tar: &Path,
    log: &Path,
    registered: &AtomicBool,
) -> Result<()> {
    let args = vec![
        "--import".into(),
        name.into(),
        folder.as_os_str().into(),
        tar.as_os_str().into(),
        "--version".into(),
        "2".into(),
    ];
    if control.cancelled() {
        return Err(conflict("op_cancelled"));
    }
    let handle = runner.spawn_to_file(Path::new("wsl.exe"), &args, log, LOG_CAP)?;
    // Once started, registration may have happened even if waiting unwinds.
    registered.store(true, Ordering::SeqCst);
    control.set_handle(handle.clone());
    let result = match handle.wait() {
        Ok(true) => {
            registered.store(true, Ordering::SeqCst);
            // A successful import is irreversible: cancellation during wait cannot undo it.
            let mut state = control
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.committed = true;
            state.handle = None;
            Ok(())
        }
        Ok(false) => Err(CoreError::Process("wsl_transfer_failed".into())),
        Err(error) => Err(error),
    };
    if result.is_err() {
        // Never undo registration: report it to the user for manual recovery.
        let listed = runner.local(
            Path::new("wsl.exe"),
            &["-l".into(), "-v".into()],
            Duration::from_secs(3),
        );
        let may_be_registered = listed.map_or(true, |out| {
            !out.success
                || all_distro_rows(out.stdout.as_bytes())
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case(name))
        });
        registered.store(may_be_registered, Ordering::SeqCst);
        if may_be_registered {
            control.set_error_key("import_left_registered");
            return Err(conflict("import_left_registered"));
        }
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DistroState {
    Running,
    Stopped,
    Installing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Distro {
    pub name: String,
    pub state: DistroState,
    pub version: Option<u8>,
    pub is_default: bool,
    pub host_id: Option<String>,
    /// All terminal and chat sessions except Exited and Error, including Done
    /// (its tmux is still alive). Lost detection then records the terminal ones;
    /// chat sessions are cut too and shown as disconnected.
    pub sessions: u32,
    pub working: u32,
}

pub fn valid_distro_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
        && !s.contains("..")
}

fn cut_sessions(host: &str, sessions: &[Session]) -> u32 {
    sessions
        .iter()
        .filter(|s| {
            s.host_id == host && !matches!(s.state, SessionState::Exited | SessionState::Error)
        })
        .count() as u32
}

fn log_result(host: &str, action: &'static str, result: &Result<()>) {
    // The shared guard already logs a busy refusal.
    let outcome = match result {
        Ok(()) => "done",
        Err(error) if error.code() == crate::error::ErrorCode::HostBusy => return,
        Err(CoreError::Conflict(key)) if key == "count_changed" => "count_changed",
        Err(_) => "failed",
    };
    gate::ops_log(host, None, action, outcome);
}
fn log_refusal(action: &'static str, result: &Result<OpJob>) {
    if let Err(error) = result {
        if error.code() != crate::error::ErrorCode::HostBusy {
            gate::ops_log("local", None, action, "refused");
        }
    }
}
impl OpsService {
    fn distro_size(&self, name: &str) -> Result<u64> {
        let out = self
            .runner
            .local(
                Path::new("reg.exe"),
                &["query".into(), LXSS_KEY.into(), "/s".into()],
                Duration::from_secs(3),
            )
            .map_err(|_| conflict("distro_size_unknown"))?;
        if out.success {
            if let Some(path) = distro_base(&out.stdout, name).filter(|p| p.is_absolute()) {
                if let Ok(meta) = std::fs::metadata(path.join("ext4.vhdx")) {
                    if meta.is_file() {
                        #[cfg(test)]
                        if let Some(bytes) = TEST_VHDX_BYTES.get() {
                            return Ok(bytes);
                        }
                        return Ok(meta.len());
                    }
                }
            }
        }
        Err(conflict("distro_size_unknown"))
    }
    fn new_distro(&self, name: &str, listed: &[Distro]) -> Result<()> {
        if !valid_distro_name(name) {
            return Err(CoreError::Invalid("distro_name".into()));
        }
        if listed.iter().any(|d| d.name.eq_ignore_ascii_case(name)) {
            return Err(conflict("distro_exists"));
        }
        Ok(())
    }
    /// assumption until M14-T01: export works on a running distro and writes its argv file.
    pub fn wsl_export(&self, name: &str, folder: Option<String>) -> Result<OpJob> {
        let result = (|| {
            let distro = self.listed_distro(name)?;
            let slot = self.guard(
                distro
                    .host_id
                    .as_deref()
                    .unwrap_or(&format!("wsl:{}", distro.name)),
                Some(&distro.name),
                OpKind::DistroExport,
            )?;
            let size = self.distro_size(&distro.name)?;
            let root = match folder {
                Some(path) => folder_path(PathBuf::from(path))?,
                None => {
                    let path = self.data_dir.join("backups/wsl");
                    std::fs::create_dir_all(&path)?;
                    folder_path(std::path::absolute(path)?)?
                }
            };
            needs_space(&root, size)?;
            let temp = JobTemp::new(&self.data_dir)?;
            let tar = export_path(
                &root,
                &distro.name,
                &chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string(),
            )?;
            let id = crate::ids::new_id();
            let db = self.sessions.db.clone();
            if let Err(error) = db.conn().execute("INSERT INTO backups(id,host_id,host_name,kind,reason,path,created_at) VALUES (?1,?2,?3,'distro','manual',?4,?5)",rusqlite::params![id,distro.host_id,distro.name,tar.to_string_lossy(),chrono::Utc::now().to_rfc3339()]) {
                let _ = std::fs::remove_file(&tar); return Err(error.into());
            }
            let cleanup_db = db.clone();
            let cleanup_id = id.clone();
            let cleanup_tar = tar.clone();
            let cleanup_temp = temp.clone();
            let runner = self.runner.clone();
            let backup_id = id.clone();
            let mut job = self.start_job(
                OpKind::DistroExport,
                None,
                Some(distro.name.clone()),
                slot,
                move |control| {
                    run_transfer(
                        runner.as_ref(),
                        &control,
                        &[
                            "--export".into(),
                            distro.name.into(),
                            tar.as_os_str().into(),
                        ],
                        &temp.0.join("export.log"),
                    )?;
                    let bytes = std::fs::metadata(&tar)?.len();
                    if bytes == 0 {
                        return Err(conflict("wsl_export_failed"));
                    }
                    let mut state = control
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if state.cancelled {
                        return Err(conflict("op_cancelled"));
                    }
                    if db.conn().execute(
                        "UPDATE backups SET bytes=?1,complete=1 WHERE id=?2 AND complete=0",
                        rusqlite::params![bytes, id],
                    )? != 1
                    {
                        return Err(conflict("wsl_export_failed"));
                    }
                    state.committed = true;
                    state.handle = None;
                    Ok(())
                },
                move || {
                    let _temp = cleanup_temp;
                    if std::fs::remove_file(&cleanup_tar).is_ok() || !cleanup_tar.exists() {
                        let _ = cleanup_db
                            .conn()
                            .execute("DELETE FROM backups WHERE id=?1", [cleanup_id]);
                    }
                },
            );
            job.backup_id = Some(backup_id);
            if let Some(entry) = self
                .jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_mut(&job.id)
            {
                entry.job.backup_id.clone_from(&job.backup_id);
            }
            Ok(job)
        })();
        log_refusal("wsl_export", &result);
        result
    }
    pub fn wsl_import(&self, name: &str, tar_path: &str, folder: Option<String>) -> Result<OpJob> {
        let result = (|| {
            if !valid_distro_name(name) {
                return Err(CoreError::Invalid("distro_name".into()));
            }
            self.new_distro(name, &self.read_distros(true)?)?;
            let tar = absolute_path(PathBuf::from(tar_path))?;
            let meta =
                std::fs::symlink_metadata(&tar).map_err(|_| conflict("import_tar_refused"))?;
            if !meta.is_file()
                || is_link(&meta)
                || !tar
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("tar"))
            {
                return Err(conflict("import_tar_refused"));
            }
            let slot = self.guard(&format!("wsl:{name}"), Some(name), OpKind::DistroImport)?;
            let temp = JobTemp::new(&self.data_dir)?;
            let cleanup_temp = temp.clone();
            let target = ImportFolder::prepare(
                folder
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.data_dir.join("wsl").join(name)),
            )?;
            let target_path = target.path.clone();
            let registered = target.registered.clone();
            let cleanup_sessions = self.sessions.clone();
            let runner = self.runner.clone();
            let name = name.to_owned();
            Ok(self.start_job(
                OpKind::DistroImport,
                None,
                Some(name.clone()),
                slot,
                move |control| {
                    import_transfer(
                        runner.as_ref(),
                        &control,
                        &name,
                        &target_path,
                        &tar,
                        &temp.0.join("import.log"),
                        &registered,
                    )
                },
                move || {
                    let _temp = cleanup_temp;
                    target.cleanup(&cleanup_sessions);
                },
            ))
        })();
        log_refusal("wsl_import", &result);
        result
    }
    pub fn wsl_clone(&self, source: &str, name: &str) -> Result<OpJob> {
        let result = (|| {
            if !valid_distro_name(source) || !valid_distro_name(name) {
                return Err(CoreError::Invalid("distro_name".into()));
            }
            let listed = self.read_distros(true)?;
            let source = listed
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case(source))
                .ok_or_else(|| CoreError::NotFound("distro".into()))?
                .clone();
            self.new_distro(name, &listed)?;
            let mut slot = self.guard(
                source
                    .host_id
                    .as_deref()
                    .unwrap_or(&format!("wsl:{}", source.name)),
                Some(&source.name),
                OpKind::DistroClone,
            )?;
            let mut target_slot =
                self.guard(&format!("wsl:{name}"), Some(name), OpKind::DistroClone)?;
            slot.keys.append(&mut target_slot.keys);
            let size = self.distro_size(&source.name)?;
            needs_space(
                &self.data_dir,
                size.checked_mul(2)
                    .ok_or_else(|| conflict("distro_size_unknown"))?,
            )?;
            let root = self.data_dir.join("backups/wsl");
            std::fs::create_dir_all(&root)?;
            let root = folder_path(std::path::absolute(root)?)?;
            let temp = JobTemp::new(&self.data_dir)?;
            let cleanup_temp = temp.clone();
            let tar = export_path(
                &root,
                &format!(".clone-{name}"),
                &chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string(),
            )?;
            let target = match ImportFolder::prepare(self.data_dir.join("wsl").join(name)) {
                Ok(target) => target,
                Err(error) => {
                    let _ = std::fs::remove_file(&tar);
                    return Err(error);
                }
            };
            let target_path = target.path.clone();
            let registered = target.registered.clone();
            let cleanup_sessions = self.sessions.clone();
            let cleanup_tar = CloneTar(tar.clone());
            let runner = self.runner.clone();
            let name = name.to_owned();
            Ok(self.start_job(
                OpKind::DistroClone,
                None,
                Some(name.clone()),
                slot,
                move |control| {
                    run_transfer(
                        runner.as_ref(),
                        &control,
                        &[
                            "--export".into(),
                            source.name.into(),
                            tar.as_os_str().into(),
                        ],
                        &temp.0.join("export.log"),
                    )?;
                    if control.cancelled() {
                        return Err(conflict("op_cancelled"));
                    }
                    if std::fs::metadata(&tar)?.len() == 0 {
                        return Err(conflict("wsl_export_failed"));
                    }
                    import_transfer(
                        runner.as_ref(),
                        &control,
                        &name,
                        &target_path,
                        &tar,
                        &temp.0.join("import.log"),
                        &registered,
                    )?;
                    let _ = std::fs::remove_file(&tar);
                    Ok(())
                },
                move || {
                    let _temp = cleanup_temp;
                    let _tar = cleanup_tar;
                    target.cleanup(&cleanup_sessions);
                },
            ))
        })();
        log_refusal("wsl_clone", &result);
        result
    }
    pub fn wsl_distros(&self) -> Result<Vec<Distro>> {
        self.read_distros(false)
    }
    fn read_distros(&self, include_hidden: bool) -> Result<Vec<Distro>> {
        let listed = self.runner.local(
            &std::path::PathBuf::from("wsl.exe"),
            &vec!["-l", "-v"]
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            Duration::from_secs(3),
        )?;
        if !listed.success {
            return Err(CoreError::Process("distro_list_failed".into()));
        }
        let running = self.runner.local(
            &std::path::PathBuf::from("wsl.exe"),
            &vec!["-l", "-q", "--running"]
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            Duration::from_secs(3),
        )?;
        let running = crate::monitor::remote::running_from(running.success, &running.stdout);
        let text = crate::hosts::decode_wsl_output(listed.stdout.as_bytes());
        let hosts = crate::hosts::HostService::new(self.sessions.db.clone()).list()?;
        let sessions = self.sessions.list()?;
        let queued = self.team.queued_leads()?;
        let rows = if include_hidden {
            all_distro_rows(listed.stdout.as_bytes())
        } else {
            crate::monitor::remote::parse_wsl_lv(listed.stdout.as_bytes())
        };
        Ok(rows
            .into_iter()
            .map(|(name, version)| {
                let row = text.lines().find(|line| {
                    line.trim()
                        .trim_start_matches('*')
                        .split_whitespace()
                        .next()
                        .is_some_and(|n| n == name)
                });
                let host_id = hosts
                    .iter()
                    .find(|h| {
                        h.kind == crate::model::HostKind::Wsl
                            && h.distro
                                .as_deref()
                                .is_some_and(|d| d.eq_ignore_ascii_case(&name))
                    })
                    .map(|h| h.id.clone());
                let host = host_id.as_deref();
                let state = if crate::monitor::remote::is_running(&running, &name) {
                    DistroState::Running
                } else if version.is_none()
                    || row.is_some_and(|r| {
                        r.split_whitespace()
                            .any(|w| w.eq_ignore_ascii_case("Installing"))
                    })
                {
                    // Localised STATE text is not a reliable stopped/running signal.
                    DistroState::Installing
                } else {
                    DistroState::Stopped
                };
                Distro {
                    is_default: row.is_some_and(|r| r.trim_start().starts_with('*')),
                    sessions: host.map_or(0, |id| cut_sessions(id, &sessions)),
                    working: host.map_or(0, |id| {
                        maintenance::working_on(id, &sessions, &queued).len() as u32
                    }),
                    name,
                    version,
                    state,
                    host_id,
                }
            })
            .collect())
    }
    fn listed_distro(&self, name: &str) -> Result<Distro> {
        if !valid_distro_name(name) {
            return Err(CoreError::Invalid("distro_name".into()));
        }
        self.wsl_distros()?
            .into_iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| CoreError::NotFound("distro".into()))
    }
    pub fn wsl_start(&self, name: &str) -> Result<()> {
        let mut host = "local".to_owned();
        let result = (|| {
            let distro = self.listed_distro(name)?;
            host = distro
                .host_id
                .clone()
                .unwrap_or_else(|| format!("wsl:{}", distro.name));
            if distro.state != DistroState::Stopped {
                return Err(CoreError::Conflict("distro_not_stopped".into()));
            }
            let _slot = self.guard(&host, Some(&distro.name), OpKind::DistroStart)?;
            let out = self.runner.local(
                &std::path::PathBuf::from("wsl.exe"),
                &["-d", &distro.name, "--exec", "true"].map(OsString::from),
                Duration::from_secs(60),
            )?;
            if !out.success {
                return Err(CoreError::Process("distro_start_failed".into()));
            }
            Ok(())
        })();
        log_result(&host, "wsl_start", &result);
        result
    }
    pub fn wsl_stop(
        &self,
        name: &str,
        confirmed_sessions: u32,
        backup_id: Option<&str>,
    ) -> Result<()> {
        let mut host = "local".to_owned();
        let result = (|| {
            let distro = self.listed_distro(name)?;
            host = distro
                .host_id
                .clone()
                .unwrap_or_else(|| format!("wsl:{}", distro.name));
            if distro.state != DistroState::Running {
                return Err(CoreError::Conflict("distro_not_running".into()));
            }
            let _slot = self.guard(&host, Some(&distro.name), OpKind::DistroStop)?;
            if confirmed_sessions != cut_sessions(&host, &self.sessions.list()?) {
                return Err(CoreError::Conflict("count_changed".into()));
            }
            // An unregistered host has no app worktrees to back up.
            // ponytail: if the distro stops between the list and the backup status
            // read, entering it for that read can start it again.
            let need = if distro.host_id.is_some() {
                self.backup_need(&host, OpKind::DistroStop)?
            } else {
                backup::BackupNeed::None
            };
            backup::require_backup(
                &self.sessions.db,
                &host,
                need,
                backup_id,
                std::time::SystemTime::now(),
            )?;
            let _hold = maintenance::hold_for_op(&host);
            let sessions = self.sessions.list()?;
            let queued = self.team.queued_leads()?;
            let working = maintenance::working_on(&host, &sessions, &queued);
            if !working.is_empty() {
                return Err(Busy {
                    working,
                    op_running: None,
                    held: false,
                }
                .conflict(&host, OpKind::DistroStop));
            }
            if confirmed_sessions != cut_sessions(&host, &sessions) {
                return Err(CoreError::Conflict("count_changed".into()));
            }
            // ponytail: a timeout or failure returns without lost detection;
            // the monitor records the stopped distro on its next read.
            let out = self.runner.local(
                &std::path::PathBuf::from("wsl.exe"),
                &["--terminate", &distro.name].map(OsString::from),
                Duration::from_secs(60),
            )?;
            if !out.success {
                return Err(CoreError::Process("distro_stop_failed".into()));
            }
            if let Some(id) = distro.host_id {
                let row = crate::hosts::HostService::new(self.sessions.db.clone()).get(&id)?;
                self.sessions.recovery_service().detect_stopped(&row)?;
            }
            Ok(())
        })();
        log_result(&host, "wsl_stop", &result);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::NullSink, proc::Captured};
    use std::sync::MutexGuard;
    static SERIAL: Mutex<()> = Mutex::new(());
    struct Setup {
        core: crate::Core,
        runner: Arc<RecordingRunner>,
        ops: OpsService,
        _dir: CheckedTemp,
        _serial: MutexGuard<'static, ()>,
    }
    struct CheckedTemp(Option<tempfile::TempDir>);
    impl CheckedTemp {
        fn path(&self) -> &Path {
            self.0.as_ref().unwrap().path()
        }
    }
    impl Drop for CheckedTemp {
        fn drop(&mut self) {
            let dir = self.0.take().unwrap();
            let path = dir.path().to_owned();
            dir.close()
                .expect("T06 temp directory must close after DB handles");
            assert!(!path.exists());
        }
    }
    impl Drop for Setup {
        fn drop(&mut self) {
            let end = Instant::now() + Duration::from_secs(10);
            while self
                .ops
                .ops_jobs()
                .iter()
                .any(|j| j.phase == JobPhase::Running)
            {
                assert!(Instant::now() < end, "T06 job must finish before teardown");
                std::thread::sleep(Duration::from_millis(1));
            }
            TEST_VHDX_BYTES.set(None);
            TEST_FREE_BYTES.set(None);
        }
    }
    fn setup() -> Setup {
        let serial = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::Builder::new()
            .prefix("ac-m14-t06-")
            .tempdir()
            .unwrap();
        let core = crate::Core::open(dir.path(), Arc::new(NullSink)).unwrap();
        core.hosts
            .detect_with(Some(b"ac-demo-running\n".to_vec()))
            .unwrap();
        let runner = Arc::new(RecordingRunner::default());
        let ops = OpsService::new(
            runner.clone(),
            core.sessions.clone(),
            core.team.clone(),
            dir.path().into(),
        );
        Setup {
            _serial: serial,
            _dir: CheckedTemp(Some(dir)),
            core,
            runner,
            ops,
        }
    }
    fn output(s: &Setup, text: String) {
        s.runner.results.lock().unwrap().push_back(Ok(Captured {
            success: true,
            stdout: text,
            stderr: String::new(),
        }));
    }
    fn lists(s: &Setup) {
        // ASCII demo names in a synthetic UTF-16LE capture, without a BOM.
        output(
            s,
            String::from_utf8(
                include_bytes!("../../../../fixtures/protocol/ops/wsl-lv-utf16le.bin").to_vec(),
            )
            .unwrap(),
        );
        output(
            s,
            "ac-demo-running\r\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .map(char::from)
                .collect(),
        );
    }
    fn session(s: &Setup, id: &str, state: &str) {
        s.core.db.conn().execute_batch("INSERT OR IGNORE INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/demo','folder','red','now'); INSERT OR IGNORE INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','/demo/repo','main');").unwrap();
        s.core.db.conn().execute("INSERT INTO worktrees(id,repo_id,path,branch,base_ref,remote_repo_path,created_at) VALUES (?1,'r',?2,?1,'main','/demo/repo','now')", rusqlite::params![id,format!("/demo/{id}")]).unwrap();
        s.core.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'p',?1,'wsl:ac-demo-running','Demo','otter','claude','terminal',?2,'now','now')", rusqlite::params![id,state]).unwrap();
    }
    fn local_count(s: &Setup) -> usize {
        s.runner.calls.lock().unwrap().len()
    }
    fn finished(s: &Setup, job: &OpJob) -> OpJob {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let result = s
                .ops
                .ops_jobs()
                .into_iter()
                .find(|j| j.id == job.id)
                .unwrap();
            if result.phase != JobPhase::Running {
                return result;
            }
            assert!(Instant::now() < end, "job did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn disk(s: &Setup, bytes: u64) {
        let base = s._dir.path().join("demo disk");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("ext4.vhdx"), b"tiny disk").unwrap();
        TEST_VHDX_BYTES.set(Some(bytes));
        output(
            s,
            include_str!("../../../../fixtures/protocol/ops/lxss-reg.txt")
                .replace("@BASE@", base.to_str().unwrap()),
        );
        TEST_FREE_BYTES.set(Some(u64::MAX));
    }
    fn transfer(s: &Setup, success: bool) {
        let runner = Arc::downgrade(&s.runner);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    let runner = runner.upgrade().unwrap();
                    let calls = runner.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, args, _, cap)) = calls.last() else {
                        panic!("expected transfer")
                    };
                    assert_eq!(*cap, 1024 * 1024);
                    if args[0] == "--export" {
                        std::fs::write(std::path::PathBuf::from(&args[2]), b"demo tar")?;
                    } else {
                        std::fs::write(
                            std::path::PathBuf::from(&args[2]).join("ext4.vhdx"),
                            b"demo disk",
                        )?;
                    }
                    Ok(success)
                },
            )));
    }
    fn tar(s: &Setup) -> std::path::PathBuf {
        let path = s._dir.path().join("demo ; archive.tar");
        std::fs::write(&path, b"demo tar").unwrap();
        path
    }
    // S-OPS-5
    #[test]
    fn cancel_after_import_keeps_registered_disk() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        let folder = s._dir.path().join("wsl/new-demo");
        let disk = folder.join("ext4.vhdx");
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    let _ = tx.send(());
                },
                move || {
                    std::fs::write(&disk, b"registered disk")?;
                    ready_tx.send(()).unwrap();
                    rx.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    Ok(true)
                },
            )));
        output(&s, "NAME STATE VERSION\nnew-demo Stopped 2\n".into());
        let job = s
            .ops
            .wsl_import("new-demo", tar.to_str().unwrap(), None)
            .unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        s.ops.ops_job_cancel(&job.id);
        assert_eq!(finished(&s, &job).phase, JobPhase::Done);
        assert_eq!(
            std::fs::read(folder.join("ext4.vhdx")).unwrap(),
            b"registered disk"
        );
    }
    // S-OPS-5
    #[test]
    fn cancelled_import_reports_registered_and_keeps_disk() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        let folder = s._dir.path().join("wsl/new-demo");
        let disk = folder.join("ext4.vhdx");
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    let _ = tx.send(());
                },
                move || {
                    std::fs::write(&disk, b"registered disk")?;
                    ready_tx.send(()).unwrap();
                    rx.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    Ok(false)
                },
            )));
        output(&s, "NAME STATE VERSION\nnew-demo Stopped 2\n".into());
        let job = s
            .ops
            .wsl_import("new-demo", tar.to_str().unwrap(), None)
            .unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        s.ops.ops_job_cancel(&job.id);
        let job = finished(&s, &job);
        assert_eq!(job.phase, JobPhase::Cancelled);
        assert_eq!(job.error.as_deref(), Some("import_left_registered"));
        assert!(folder.join("ext4.vhdx").exists());
    }
    // S-OPS-5
    #[test]
    fn failed_import_with_unknown_registration_keeps_disk() {
        let s = setup();
        lists(&s);
        transfer(&s, false);
        s.runner
            .results
            .lock()
            .unwrap()
            .push_back(Err(conflict("list_failed")));
        let job = s
            .ops
            .wsl_import("new-demo", tar(&s).to_str().unwrap(), None)
            .unwrap();
        assert_eq!(
            finished(&s, &job).error.as_deref(),
            Some("import_left_registered")
        );
        assert!(s._dir.path().join("wsl/new-demo/ext4.vhdx").exists());
    }
    // S-OPS-5
    #[cfg(windows)]
    #[test]
    fn wsl_paths_refuse_unc_and_strip_drive_prefix() {
        assert_eq!(
            absolute_path(PathBuf::from(r"\\?\C:\demo dir\file.tar")).unwrap(),
            PathBuf::from(r"C:\demo dir\file.tar")
        );
        for path in [r"\\server\share\file.tar", r"\\?\UNC\server\share\file.tar"] {
            assert!(absolute_path(PathBuf::from(path)).is_err());
        }
    }
    // S-OPS-5
    #[test]
    fn clone_temp_delete_failure_keeps_new_distro() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        transfer(&s, true);
        let runner = Arc::downgrade(&s.runner);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    let runner = runner.upgrade().unwrap();
                    let calls = runner.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, args, _, _)) = calls.last() else {
                        panic!("expected import")
                    };
                    std::fs::write(PathBuf::from(&args[2]).join("ext4.vhdx"), b"keep")?;
                    // A directory at the temporary file path makes remove_file fail on every platform.
                    let tar = PathBuf::from(&args[3]);
                    std::fs::remove_file(&tar)?;
                    std::fs::create_dir(&tar)?;
                    Ok(true)
                },
            )));
        let job = s.ops.wsl_clone("ac-demo-running", "new-demo").unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Done);
        assert_eq!(
            std::fs::read(s._dir.path().join("wsl/new-demo/ext4.vhdx")).unwrap(),
            b"keep"
        );
    }
    // S-OPS-4
    #[test]
    fn empty_export_is_failed_and_removed() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(|| {}, || Ok(true))));
        let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Failed);
        assert!(s.ops.backup_list().unwrap().is_empty());
    }
    // S-OPS-4
    #[test]
    fn export_cancel_kills_before_removing_tar_and_row() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        let runner = Arc::downgrade(&s.runner);
        let killing = runner.clone();
        let killed = Arc::new(AtomicBool::new(false));
        let k = killed.clone();
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    let r = killing.upgrade().unwrap();
                    let calls = r.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, args, _, _)) = calls.last() else {
                        panic!("expected export")
                    };
                    assert!(PathBuf::from(&args[2]).exists(), "kill precedes cleanup");
                    k.store(true, Ordering::SeqCst);
                    let _ = tx.send(());
                },
                move || {
                    let r = runner.upgrade().unwrap();
                    {
                        let calls = r.calls.lock().unwrap();
                        let Some(RecordedCall::Spawn(_, args, _, _)) = calls.last() else {
                            panic!("expected export")
                        };
                        std::fs::write(PathBuf::from(&args[2]), b"partial")?;
                    }
                    ready_tx.send(()).unwrap();
                    rx.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    Ok(false)
                },
            )));
        let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        s.ops.ops_job_cancel(&job.id);
        assert_eq!(finished(&s, &job).phase, JobPhase::Cancelled);
        assert!(killed.load(Ordering::SeqCst));
        assert!(s.ops.backup_list().unwrap().is_empty());
        assert_eq!(
            std::fs::read_dir(s._dir.path().join("backups/wsl"))
                .unwrap()
                .count(),
            0
        );
    }
    // S-OPS-5
    #[test]
    fn imports_refuse_folder_in_use() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        let folder = s._dir.path().join("shared");
        std::fs::create_dir(&folder).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    let _ = tx.send(());
                },
                move || {
                    let _ = rx.lock().unwrap().recv_timeout(Duration::from_secs(5));
                    Ok(false)
                },
            )));
        let job = s
            .ops
            .wsl_import(
                "new-demo",
                tar.to_str().unwrap(),
                Some(folder.to_str().unwrap().into()),
            )
            .unwrap();
        lists(&s);
        let error = s
            .ops
            .wsl_import(
                "other-demo",
                tar.to_str().unwrap(),
                Some(folder.canonicalize().unwrap().to_str().unwrap().into()),
            )
            .unwrap_err();
        assert_eq!(error.to_string(), "folder_in_use");
        lists(&s);
        s.ops.ops_job_cancel(&job.id);
        assert_eq!(finished(&s, &job).phase, JobPhase::Cancelled);
        assert!(folder.exists());
    }
    // S-OPS-4
    #[test]
    fn export_clone_guard_by_host_row() {
        for clone in [false, true] {
            let s = setup();
            session(&s, "working", "working");
            s.core.db.conn().execute_batch("BEGIN; PRAGMA defer_foreign_keys=ON; UPDATE hosts SET id='custom-host' WHERE id='wsl:ac-demo-running'; UPDATE sessions SET host_id='custom-host' WHERE id='working'; COMMIT;").unwrap();
            lists(&s);
            let result = if clone {
                s.ops.wsl_clone("ac-demo-running", "new-demo")
            } else {
                s.ops.wsl_export("ac-demo-running", None)
            };
            let error = result.unwrap_err().to_string();
            assert!(Busy::from_error(&error).is_some_and(|b| b.working == ["working"]));
            assert_eq!(local_count(&s), 2);
        }
    }
    // S-OPS-5
    #[test]
    fn startup_sweeps_only_direct_clone_tars() {
        let s = setup();
        let root = s._dir.path().join("backups/wsl");
        std::fs::create_dir_all(root.join("nested")).unwrap();
        for name in [
            ".clone-demo.tar",
            "keep.tar",
            ".clone-demo.tar.bak",
            "nested/.clone-demo.tar",
        ] {
            std::fs::write(root.join(name), b"tiny").unwrap();
        }
        std::fs::create_dir(root.join(".clone-directory.tar")).unwrap();
        backup::sweep_incomplete(&s.core.db, s._dir.path()).unwrap();
        assert!(!root.join(".clone-demo.tar").exists());
        for name in [
            "keep.tar",
            ".clone-demo.tar.bak",
            "nested/.clone-demo.tar",
            ".clone-directory.tar",
        ] {
            assert!(root.join(name).exists());
        }
    }
    // S-OPS-5
    #[test]
    fn t06_tests_leave_no_temp_dirs() {
        let path;
        {
            let s = setup();
            path = s._dir.path().to_owned();
            lists(&s);
            disk(&s, 8);
            transfer(&s, true);
            let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
            assert_eq!(finished(&s, &job).phase, JobPhase::Done);
            lists(&s);
            transfer(&s, true);
            let job = s
                .ops
                .wsl_import("new-demo", tar(&s).to_str().unwrap(), None)
                .unwrap();
            assert_eq!(finished(&s, &job).phase, JobPhase::Done);
            lists(&s);
            disk(&s, 8);
            transfer(&s, true);
            transfer(&s, true);
            let job = s.ops.wsl_clone("ac-demo-running", "clone-demo").unwrap();
            assert_eq!(finished(&s, &job).phase, JobPhase::Done);
            lists(&s);
            let (tx, rx) = std::sync::mpsc::channel();
            let rx = Mutex::new(rx);
            s.runner
                .handles
                .lock()
                .unwrap()
                .push_back(Ok(JobHandle::from_fns(
                    move || {
                        let _ = tx.send(());
                    },
                    move || {
                        let _ = rx.lock().unwrap().recv_timeout(Duration::from_secs(5));
                        Ok(false)
                    },
                )));
            lists(&s);
            let job = s
                .ops
                .wsl_import("cancel-demo", tar(&s).to_str().unwrap(), None)
                .unwrap();
            s.ops.ops_job_cancel(&job.id);
            assert_eq!(finished(&s, &job).phase, JobPhase::Cancelled);
        }
        assert!(!path.exists());
    }
    // S-OPS-4
    #[test]
    fn export_argv_and_default_path() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        transfer(&s, true);
        let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Done);
        let rows = s.ops.backup_list().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, backup::BackupKind::Distro);
        let path = std::path::Path::new(&rows[0].path);
        assert_eq!(
            path.parent().unwrap().canonicalize().unwrap(),
            s._dir.path().join("backups/wsl").canonicalize().unwrap()
        );
        assert!(path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("ac-demo-running-"));
        assert_eq!(path.extension().unwrap(), "tar");
        let calls = s.runner.calls.lock().unwrap();
        assert!(
            matches!(calls.last(), Some(RecordedCall::Spawn(_,args,log,_)) if args == &vec![OsString::from("--export"),OsString::from("ac-demo-running"),path.as_os_str().into()] && log.is_absolute())
        );
    }
    // S-OPS-4
    #[test]
    fn export_needs_free_space() {
        let s = setup();
        lists(&s);
        disk(&s, 3 << 30);
        TEST_FREE_BYTES.set(Some(1 << 30));
        assert_eq!(
            s.ops
                .wsl_export("ac-demo-running", None)
                .unwrap_err()
                .to_string(),
            "not_enough_space:3.0:1.0"
        );
        assert_eq!(local_count(&s), 3);
    }
    // S-OPS-4
    #[test]
    fn export_never_overwrites() {
        let s = setup();
        let root = s._dir.path();
        let first = export_path(root, "demo", "stamp").unwrap();
        std::fs::write(&first, b"keep").unwrap();
        let second = export_path(root, "demo", "stamp").unwrap();
        assert_eq!(second.file_name().unwrap(), "demo-stamp-2.tar");
        assert_eq!(std::fs::read(first).unwrap(), b"keep");
    }
    // S-OPS-4
    #[test]
    fn export_failure_deletes_partial() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        transfer(&s, false);
        let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Failed);
        assert!(s.ops.backup_list().unwrap().is_empty());
        assert_eq!(
            std::fs::read_dir(s._dir.path().join("backups/wsl"))
                .unwrap()
                .count(),
            0
        );
    }
    // S-OPS-4
    #[test]
    fn export_row_complete_only_on_success() {
        let s = setup();
        lists(&s);
        disk(&s, 8);
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        let runner = Arc::downgrade(&s.runner);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                || {},
                move || {
                    rx.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    let r = runner.upgrade().unwrap();
                    let calls = r.calls.lock().unwrap();
                    let Some(RecordedCall::Spawn(_, args, _, _)) = calls.last() else {
                        panic!("expected transfer")
                    };
                    std::fs::write(std::path::PathBuf::from(&args[2]), b"demo tar")?;
                    Ok(true)
                },
            )));
        let job = s.ops.wsl_export("ac-demo-running", None).unwrap();
        assert!(!s.ops.backup_list().unwrap()[0].complete);
        tx.send(()).unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Done);
        let row = &s.ops.backup_list().unwrap()[0];
        assert!(row.complete);
        assert_eq!(row.bytes, 8);
    }
    // S-OPS-5
    #[test]
    fn failed_wsl_import_cleanup_keeps_a_shared_local_worktree() {
        let repo = crate::testing::TestRepo::new();
        let s = setup();
        for (name, preexisting) in [("new", false), ("empty", true)] {
            let folder = s._dir.path().join(name);
            if preexisting {
                std::fs::create_dir(&folder).unwrap();
            }
            let target = ImportFolder::prepare(folder).unwrap();
            let path = super::super::shared_local_worktree_in(&s.core, &repo, &target.path);
            target.cleanup(&s.core.sessions);
            assert!(path.join(".git").is_file());
            s.core.sessions.delete("one", false).unwrap();
            s.core.sessions.delete("two", true).unwrap();
            let project = s.core.projects.list().unwrap().remove(0);
            s.core.projects.remove(&project.id).unwrap();
        }
    }

    #[test]
    fn import_refuses_existing_name_before_running() {
        let s = setup();
        lists(&s);
        assert_eq!(
            s.ops
                .wsl_import("AC-DEMO-RUNNING", "missing.tar", None)
                .unwrap_err()
                .to_string(),
            "distro_exists"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-5
    #[test]
    fn import_refuses_hidden_existing_name() {
        let s = setup();
        lists(&s);
        assert_eq!(
            s.ops
                .wsl_import("DOCKER-DESKTOP", "missing.tar", None)
                .unwrap_err()
                .to_string(),
            "distro_exists"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-5
    #[test]
    fn import_argv_paths_are_arguments() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        transfer(&s, true);
        let folder = s._dir.path().join("new ; distro");
        let job = s
            .ops
            .wsl_import(
                "new-demo",
                tar.canonicalize().unwrap().to_str().unwrap(),
                Some(folder.to_str().unwrap().into()),
            )
            .unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Done);
        // wsl.exe gets resolved paths: a temp folder with 8.3 short names (as on CI runners) arrives expanded.
        let resolved = |path: &std::path::Path| {
            absolute_path(path.canonicalize().unwrap())
                .unwrap()
                .into_os_string()
        };
        let calls = s.runner.calls.lock().unwrap();
        let Some(RecordedCall::Spawn(_, args, _, _)) = calls.last() else {
            panic!("no spawn recorded: {calls:?}");
        };
        assert_eq!(
            args,
            &vec![
                OsString::from("--import"),
                OsString::from("new-demo"),
                resolved(&folder),
                resolved(&tar),
                OsString::from("--version"),
                OsString::from("2")
            ]
        );
    }
    // S-OPS-5
    #[test]
    fn import_folder_must_be_empty() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        let folder = s._dir.path().join("occupied");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("keep"), b"keep").unwrap();
        assert_eq!(
            s.ops
                .wsl_import(
                    "new-demo",
                    tar.to_str().unwrap(),
                    Some(folder.to_str().unwrap().into())
                )
                .unwrap_err()
                .to_string(),
            "import_folder_not_empty"
        );
        assert_eq!(std::fs::read(folder.join("keep")).unwrap(), b"keep");
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-5
    #[test]
    fn cancel_leaves_no_folder() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        let (tx, rx) = std::sync::mpsc::channel();
        let rx = Mutex::new(rx);
        s.runner
            .handles
            .lock()
            .unwrap()
            .push_back(Ok(JobHandle::from_fns(
                move || {
                    let _ = tx.send(());
                },
                move || {
                    let _ = rx.lock().unwrap().recv_timeout(Duration::from_secs(5));
                    Ok(false)
                },
            )));
        lists(&s);
        let job = s
            .ops
            .wsl_import("new-demo", tar.to_str().unwrap(), None)
            .unwrap();
        s.ops.ops_job_cancel(&job.id);
        assert_eq!(finished(&s, &job).phase, JobPhase::Cancelled);
        assert!(!s._dir.path().join("wsl/new-demo").exists());
        assert!(tar.exists());
    }
    // S-OPS-5
    #[test]
    fn clone_is_export_then_import_then_temp_deleted() {
        for success in [true, false] {
            let s = setup();
            lists(&s);
            disk(&s, 8);
            transfer(&s, true);
            transfer(&s, success);
            if !success {
                lists(&s);
            }
            let job = s.ops.wsl_clone("ac-demo-running", "new-demo").unwrap();
            assert_eq!(
                finished(&s, &job).phase,
                if success {
                    JobPhase::Done
                } else {
                    JobPhase::Failed
                }
            );
            assert!(s.ops.backup_list().unwrap().is_empty());
            let calls = s.runner.calls.lock().unwrap();
            let args: Vec<_> = calls
                .iter()
                .filter_map(|c| {
                    if let RecordedCall::Spawn(_, a, _, _) = c {
                        Some(a)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(args.len(), 2);
            assert_eq!(args[0][0], "--export");
            assert_eq!(args[1][0], "--import");
            assert_eq!(args[0][2], args[1][3]);
            assert!(!std::path::PathBuf::from(&args[0][2]).exists());
            assert_eq!(s._dir.path().join("wsl/new-demo").exists(), success);
        }
    }
    // S-OPS-4
    #[test]
    fn incomplete_export_swept_including_picked_folder() {
        let s = setup();
        let folder = s._dir.path().join("picked");
        std::fs::create_dir(&folder).unwrap();
        let tar = folder.join("demo.tar");
        std::fs::write(&tar, b"partial").unwrap();
        s.core.db.conn().execute("INSERT INTO backups(id,host_name,kind,reason,path,created_at) VALUES ('export','demo','distro','manual',?1,'now')",[tar.to_str().unwrap()]).unwrap();
        backup::sweep_incomplete(&s.core.db, s._dir.path()).unwrap();
        assert!(
            !tar.exists(),
            "startup must delete the incomplete export file"
        );
        assert!(folder.exists());
        assert!(s.ops.backup_list().unwrap().is_empty());
    }
    // S-OPS-5
    #[test]
    fn import_failure_reports_registered_without_unregistering() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        transfer(&s, false);
        output(&s, "NAME STATE VERSION\nnew-demo Stopped 2\n".into());
        let job = s
            .ops
            .wsl_import("new-demo", tar.to_str().unwrap(), None)
            .unwrap();
        let job = finished(&s, &job);
        assert_eq!(job.error.as_deref(), Some("import_left_registered"));
        assert!(s._dir.path().join("wsl/new-demo/ext4.vhdx").exists());
        assert_eq!(local_count(&s), 4);
    }
    // S-OPS-5
    #[test]
    fn failed_import_preserves_existing_empty_folder() {
        let s = setup();
        lists(&s);
        let tar = tar(&s);
        transfer(&s, false);
        lists(&s);
        let folder = s._dir.path().join("existing");
        std::fs::create_dir(&folder).unwrap();
        let job = s
            .ops
            .wsl_import(
                "new-demo",
                tar.to_str().unwrap(),
                Some(folder.to_str().unwrap().into()),
            )
            .unwrap();
        assert_eq!(finished(&s, &job).phase, JobPhase::Failed);
        assert!(folder.is_dir());
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    }
    // S-OPS-4
    #[test]
    fn export_unknown_size_and_relative_folder_refused() {
        let s = setup();
        lists(&s);
        output(&s, String::new());
        assert_eq!(
            s.ops
                .wsl_export("ac-demo-running", None)
                .unwrap_err()
                .to_string(),
            "distro_size_unknown"
        );
        lists(&s);
        disk(&s, 8);
        assert_eq!(
            s.ops
                .wsl_export("ac-demo-running", Some("relative".into()))
                .unwrap_err()
                .to_string(),
            "wsl_path_refused"
        );
        assert!(s.ops.ops_jobs().is_empty());
    }
    // S-OPS-5
    #[test]
    fn clone_checks_double_space_and_new_name() {
        let s = setup();
        lists(&s);
        disk(&s, 3 << 30);
        TEST_FREE_BYTES.set(Some(4 << 30));
        assert_eq!(
            s.ops
                .wsl_clone("ac-demo-running", "new-demo")
                .unwrap_err()
                .to_string(),
            "not_enough_space:6.0:4.0"
        );
        lists(&s);
        assert_eq!(
            s.ops
                .wsl_clone("ac-demo-running", "AC-DEMO-RUNNING")
                .unwrap_err()
                .to_string(),
            "distro_exists"
        );
        assert_eq!(local_count(&s), 5);
    }
    // S-OPS-3
    #[test]
    fn distro_name_table() {
        for name in [
            "-x",
            "a b",
            "a;",
            "..",
            "a..b",
            "a/b",
            &"a".repeat(65),
            "",
            "é",
        ] {
            assert!(!valid_distro_name(name));
        }
        for name in ["Ubuntu-22.04", "ac-test-1", "d.e_f", &"a".repeat(64)] {
            assert!(valid_distro_name(name), "valid demo name refused");
        }
    }
    // S-OPS-3
    #[test]
    fn list_joins_hosts_and_sessions() {
        let s = setup();
        for (id, state) in [
            ("a", "sleeping"),
            ("b", "working"),
            ("c", "exited"),
            ("d", "done"),
            ("e", "error"),
            ("f", "waiting_input"),
            ("g", "disconnected"),
            ("h", "starting"),
            ("i", "needs_permission"),
        ] {
            session(&s, id, state);
        }
        lists(&s);
        let rows = s.ops.wsl_distros().unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].host_id.as_deref(), Some("wsl:ac-demo-running"));
        assert_eq!((rows[0].sessions, rows[0].working), (7, 3));
        assert!(rows[0].is_default);
        assert_eq!(rows[0].state, DistroState::Running);
        assert_eq!(rows[1].state, DistroState::Stopped);
        assert_eq!(rows[1].host_id, None);
        assert_eq!(rows[2].state, DistroState::Installing);
        assert_eq!(rows[3].state, DistroState::Stopped);
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn start_only_listed_stopped() {
        let s = setup();
        assert_eq!(
            s.ops.wsl_start("-x").unwrap_err().to_string(),
            "distro_name"
        );
        assert_eq!(local_count(&s), 0);
        for (name, err) in [
            ("missing", "not found: distro"),
            ("ac-demo-running", "distro_not_stopped"),
            ("ac-demo-installing", "distro_not_stopped"),
        ] {
            lists(&s);
            assert_eq!(s.ops.wsl_start(name).unwrap_err().to_string(), err);
        }
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_start("ac-demo-stopped").unwrap();
        let calls = s.runner.calls.lock().unwrap();
        assert!(
            matches!(calls.last(),Some(RecordedCall::Local(_,args,timeout)) if args == &vec!["-d","ac-demo-stopped","--exec","true"].into_iter().map(OsString::from).collect::<Vec<_>>() && *timeout==Duration::from_secs(60)),
            "start arguments or timeout differ"
        );
    }
    // S-OPS-3
    #[test]
    fn stop_needs_listed_distro() {
        let s = setup();
        assert_eq!(
            s.ops.wsl_stop("-x", 0, None).unwrap_err().to_string(),
            "distro_name"
        );
        assert_eq!(local_count(&s), 0);
        lists(&s);
        assert_eq!(
            s.ops.wsl_stop("missing", 0, None).unwrap_err().to_string(),
            "not found: distro"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_refused_while_working() {
        let s = setup();
        session(&s, "a", "working");
        lists(&s);
        let error = s
            .ops
            .wsl_stop("ac-demo-running", 1, None)
            .unwrap_err()
            .to_string();
        assert_eq!(
            Busy::from_error(&error).expect("busy payload").working,
            vec!["a"]
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_refused_on_changed_count() {
        let s = setup();
        session(&s, "a", "sleeping");
        lists(&s);
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 0, None)
                .unwrap_err()
                .to_string(),
            "count_changed"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_runs_terminate_argv_only() {
        let s = setup();
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 0, None).unwrap();
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        for (call, expected, secs) in [
            (&calls[0], vec!["-l", "-v"], 3),
            (&calls[1], vec!["-l", "-q", "--running"], 3),
            (&calls[2], vec!["--terminate", "ac-demo-running"], 60),
        ] {
            assert!(
                matches!(call,RecordedCall::Local(_,args,timeout) if args==&expected.into_iter().map(OsString::from).collect::<Vec<_>>() && *timeout==Duration::from_secs(secs)),
                "unexpected local call"
            );
        }
    }
    // S-OPS-3
    #[test]
    fn stop_rechecks_after_hold() {
        for new_session in [false, true] {
            let s = setup();
            session(&s, "a", "sleeping");
            lists(&s);
            output(&s, String::new());
            let permit = maintenance::permit("wsl:ac-demo-running").unwrap();
            let ops = &s.ops;
            let result = std::thread::scope(|scope| {
                let stopping =
                    std::thread::Scope::spawn(scope, || ops.wsl_stop("ac-demo-running", 1, None));
                maintenance::wait_until_held("wsl:ac-demo-running");
                if new_session {
                    session(&s, "new", "done");
                } else {
                    s.core
                        .db
                        .conn()
                        .execute("UPDATE sessions SET state='working' WHERE id='a'", [])
                        .unwrap();
                }
                drop(permit);
                stopping.join().unwrap()
            });
            assert_eq!(
                local_count(&s),
                2,
                "must refuse before terminate after hold"
            );
            let error = result.unwrap_err().to_string();
            if new_session {
                assert_eq!(error, "count_changed");
            } else {
                assert_eq!(Busy::from_error(&error).unwrap().working, vec!["a"]);
            }
            assert!(!maintenance::held("wsl:ac-demo-running"));
        }
    }
    // S-OPS-3
    #[test]
    fn stop_restore_stop_stays_restorable() {
        let s = setup();
        session(&s, "a", "sleeping");
        let recovery = crate::recovery::RecoveryService::new(s.core.db.clone());
        for linux in ["first-boot", "restored-boot"] {
            s.core.db.conn().execute("INSERT OR REPLACE INTO host_boots(host_id,boot_id,read_at) VALUES ('wsl:ac-demo-running',?1,'now')", [format!("-/{linux}")]).unwrap();
            lists(&s);
            output(&s, String::new());
            s.ops.wsl_stop("ac-demo-running", 1, None).unwrap();
            let lost = recovery.lost_list().unwrap();
            assert_eq!(lost.len(), 1);
            assert_eq!(lost[0].reason, crate::recovery::LostReason::WslStopped);
            let outcome = recovery.restore(vec!["a".into()], false)[0].outcome.clone();
            assert!(
                matches!(outcome, crate::recovery::RestoreOutcome::Failed { ref reason } if reason == "restore_unavailable"),
                "lost session must reach restore, got {outcome:?}"
            );
            // Simulate successful recovery finalization, including its per-boot ledger.
            s.core.db.conn().execute_batch("INSERT OR REPLACE INTO settings(key,value_json) SELECT 'recovery.restored:' || id,json_quote(lost_boot_id) FROM sessions WHERE id='a'; UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id='a';").unwrap();
        }
    }
    // S-OPS-3
    #[test]
    fn stop_counts_done_and_chat_sessions() {
        let s = setup();
        session(&s, "done", "done");
        session(&s, "chat", "sleeping");
        s.core
            .db
            .conn()
            .execute("UPDATE sessions SET mode='chat' WHERE id='chat'", [])
            .unwrap();
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 2, None).unwrap();
        let lost = crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].session_id, "done");
    }
    // S-OPS-3
    #[test]
    fn stop_only_running_distro() {
        for name in ["ac-demo-stopped", "ac-demo-installing", "ac-demo-running"] {
            let s = setup();
            // A single empty running-list read must fail closed, even for the default distro.
            lists(&s);
            s.runner
                .results
                .lock()
                .unwrap()
                .back_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .stdout
                .clear();
            output(&s, String::new());
            let result = s.ops.wsl_stop(name, 0, None);
            assert_eq!(local_count(&s), 2, "must refuse before terminate");
            assert_eq!(result.unwrap_err().to_string(), "distro_not_running");
        }
    }
    // S-OPS-3
    #[test]
    fn stop_marks_sessions_lost_wsl_stopped() {
        let s = setup();
        session(&s, "a", "sleeping");
        session(&s, "b", "waiting_input");
        session(&s, "c", "exited");
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 2, None).unwrap();
        let lost = crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap();
        assert_eq!(lost.len(), 2);
        assert!(lost
            .iter()
            .all(|e| e.reason == crate::recovery::LostReason::WslStopped));
        assert_eq!(local_count(&s), 3);
    }
    // S-OPS-3
    #[test]
    fn backup_status_only_for_running_distro() {
        let s = setup();
        session(&s, "a", "sleeping");
        s.core
            .db
            .conn()
            .execute(
                "UPDATE hosts SET enabled=1, work_root='/demo' WHERE id='wsl:ac-demo-running'",
                [],
            )
            .unwrap();
        lists(&s);
        output(&s, "@@uncommitted 1\n@@ahead 0\n@@end\n".into());
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 1, Some("missing"))
                .unwrap_err()
                .to_string(),
            "backup_not_usable"
        );
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(
            matches!(&calls[2], RecordedCall::Remote(id, Priority::User, _, _, _) if id == "wsl:ac-demo-running")
        );
        drop(calls);
        // Even with an enabled host and app worktrees, a stopped distro is
        // never awakened for the backup status read.
        output(&s, "NAME STATE VERSION\nac-demo-running Stopped 2\n".into());
        output(&s, String::new());
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 1, None)
                .unwrap_err()
                .to_string(),
            "distro_not_running"
        );
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 5);
        assert!(calls[3..]
            .iter()
            .all(|call| matches!(call, RecordedCall::Local(..))));
    }
    // S-OPS-3
    #[test]
    fn failed_stop_releases_hold_and_never_marks_lost() {
        let s = setup();
        session(&s, "a", "sleeping");
        lists(&s);
        s.runner.results.lock().unwrap().push_back(Ok(Captured {
            success: false,
            stdout: "private output".into(),
            stderr: "private error".into(),
        }));
        let events = gate::log_capture::capture(|| {
            assert_eq!(
                s.ops
                    .wsl_stop("ac-demo-running", 1, None)
                    .unwrap_err()
                    .to_string(),
                "distro_stop_failed"
            );
        });
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].fields["action"], "wsl_stop");
        assert_eq!(events[0].fields["outcome"], "failed");
        assert!(!format!("{events:?}").contains("private"));
        assert!(!maintenance::held("wsl:ac-demo-running"));
        assert!(s
            .ops
            .guard(
                "wsl:ac-demo-running",
                Some("ac-demo-running"),
                OpKind::DistroStop
            )
            .is_ok());
        assert!(crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap()
            .is_empty());
    }
    // S-OPS-3
    #[test]
    fn never_shutdown_or_unregister() {
        fn scan(path: &std::path::Path) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(&path);
                } else {
                    let text = std::fs::read_to_string(path).unwrap().to_lowercase();
                    for flag in [concat!("--", "shutdown"), concat!("--", "unregister")] {
                        assert!(!text.contains(flag), "forbidden operation found");
                    }
                }
            }
        }
        scan(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ops"));
    }
}
