use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::git::run_git;
use crate::model::TranscriptItem;
use crate::sessions::SessionService;

pub struct TestDir(Option<TempDir>);

impl TestDir {
    pub fn path(&self) -> &Path {
        self.0.as_ref().unwrap().path()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let dir = self.0.take().unwrap();
        let path = dir.path().to_path_buf();
        if dir.close().is_ok() {
            return;
        }
        // ponytail: a thread or child that is letting go (a PTY exit callback, a racer's Arc<Core> clone) gets 2 s;
        // a folder still held after that is a real leak. Tests that join their threads first never reach this wait.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let gone = |p: &Path| matches!(std::fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        while !gone(&path) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let _ = std::fs::remove_dir_all(&path);
        }
        if !gone(&path) && !std::thread::panicking() {
            panic!("temp folder still in use: {}", path.display());
        }
    }
}

pub struct TestRepo {
    pub dir: TestDir,
    pub path: PathBuf,
}

impl TestRepo {
    pub fn new() -> TestRepo {
        let dir = temp_dir();
        let path = dir.path().join("repo");
        std::fs::create_dir(&path).unwrap();
        run_git(&path, &["init", "-b", "main"]).unwrap();
        run_git(&path, &["config", "user.name", "Test User"]).unwrap();
        run_git(&path, &["config", "user.email", "test@example.com"]).unwrap();
        run_git(&path, &["config", "commit.gpgsign", "false"]).unwrap();
        std::fs::write(path.join("README.md"), "# Test repository\n").unwrap();
        run_git(&path, &["add", "README.md"]).unwrap();
        run_git(&path, &["commit", "-m", "init"]).unwrap();
        run_git(&path, &["branch", "develop"]).unwrap();
        TestRepo { dir, path }
    }

    pub fn into_parts(self) -> (TestDir, PathBuf) {
        (self.dir, self.path)
    }

    pub fn commit_file(&self, rel: &str, content: &str) {
        let path = self.path.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
        run_git(&self.path, &["add", "--", rel]).unwrap();
        run_git(&self.path, &["commit", "-m", &format!("edit {rel}")]).unwrap();
    }

    pub fn branch(&self, name: &str) {
        run_git(&self.path, &["branch", name]).unwrap();
    }

    pub fn current_branch(&self) -> String {
        run_git(&self.path, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim()
            .to_string()
    }
}

impl Default for TestRepo {
    fn default() -> Self {
        Self::new()
    }
}

pub fn temp_dir() -> TestDir {
    TestDir(Some(tempfile::tempdir().unwrap()))
}

/// Transcript rows a long-session delete removes per step (S-RS-9), for the test that counts the steps.
pub const DELETE_BATCH: usize = crate::db::sessions::DELETE_BATCH;

/// Read the full transcript in sequence order without changing focus or unread state.
pub fn transcript_items(sessions: &SessionService, id: &str) -> Vec<TranscriptItem> {
    let mut pages = Vec::new();
    let mut before = None;
    loop {
        let page = sessions.transcript_page(id, before, 0).unwrap();
        if page.has_more {
            before = Some(page.items[0].seq);
        }
        pages.push(page.items);
        if !page.has_more {
            return pages.into_iter().rev().flatten().collect();
        }
    }
}

#[cfg(windows)]
pub fn running_process(pid: u32) -> std::os::windows::io::OwnedHandle {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::{
        Foundation::WAIT_TIMEOUT,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    // SAFETY: OpenProcess returns a new handle owned by this test when it succeeds.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    assert!(!handle.is_null(), "could not open descendant {pid}");
    let process = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) };
    // SAFETY: the handle is live and the zero timeout only checks whether the process has ended.
    assert_eq!(unsafe { WaitForSingleObject(handle, 0) }, WAIT_TIMEOUT);
    process
}

#[cfg(windows)]
pub fn wait_for_process_exit(process: &std::os::windows::io::OwnedHandle) {
    wait_for_process_exit_within(process, 2_000);
}

/// Like `wait_for_process_exit`, for a test whose spec gives its own limit.
#[cfg(windows)]
pub fn wait_for_process_exit_within(process: &std::os::windows::io::OwnedHandle, ms: u32) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};
    // SAFETY: the caller owns a live process handle with SYNCHRONIZE access.
    let result = unsafe { WaitForSingleObject(process.as_raw_handle(), ms) };
    assert_eq!(result, WAIT_OBJECT_0, "process did not finish cleanup");
}

/// `link` becomes a link to the folder `target`: a junction on Windows (no privilege needed; msys sees it as a symbolic
/// link), a symbolic link elsewhere. Here rather than in `ops/`, whose files may not start processes (M14-T03 guard).
pub fn dir_link(target: &Path, link: &Path) {
    // Native separators: cmd reads a `/` inside a path as a switch.
    let (target, link): (PathBuf, PathBuf) =
        (target.components().collect(), link.components().collect());
    #[cfg(windows)]
    {
        let out = crate::proc::cmd("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "mklink /J: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
}

/// Extend a fixture with zeros. The file lives in a `TestDir`, so it goes away with the test.
// ponytail: plain set_len (no sparse-file ioctl: that needs windows-sys features ARCHITECTURE §1 does not list); the
// few large fixtures are deleted with their TestDir.
pub fn extend_sparse(file: &std::fs::File, len: u64) -> std::io::Result<()> {
    file.set_len(len)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{fs, os::windows::fs::OpenOptionsExt, panic::catch_unwind};

    #[test]
    fn checked_temp_dir_panics_when_not_removed() {
        let dir = temp_dir();
        let path = dir.path().to_path_buf();
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(path.join("locked"))
            .unwrap();

        let result = catch_unwind(|| drop(dir));
        drop(file);
        fs::remove_dir_all(&path).unwrap();

        let message = result.expect_err("dropping an in-use temp folder must panic");
        let expected = format!("temp folder still in use: {}", path.display());
        assert_eq!(message.downcast_ref::<String>(), Some(&expected));
    }

    #[cfg(windows)]
    #[test]
    fn checked_temp_dir_waits_for_a_late_release() {
        let dir = temp_dir();
        let path = dir.path().to_path_buf();
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(path.join("late"))
            .unwrap();
        // Another thread lets go of the folder shortly after the test ends, as a PTY exit callback does.
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(file);
        });

        let result = catch_unwind(|| drop(dir));
        release.join().unwrap();
        let removed = !path.exists();
        let _ = fs::remove_dir_all(&path);

        assert!(
            result.is_ok(),
            "a folder released within the grace period must not panic"
        );
        assert!(removed, "the folder must be gone once it is released");
    }
}
