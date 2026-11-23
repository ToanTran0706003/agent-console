use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::git::run_git;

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
        if dir.close().is_err() && !std::thread::panicking() {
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

#[cfg(all(test, windows))]
pub(crate) fn running_process(pid: u32) -> std::os::windows::io::OwnedHandle {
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

#[cfg(all(test, windows))]
pub(crate) fn wait_for_process_exit(process: &std::os::windows::io::OwnedHandle) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};
    // SAFETY: the caller owns a live process handle with SYNCHRONIZE access.
    let result = unsafe { WaitForSingleObject(process.as_raw_handle(), 2_000) };
    assert_eq!(result, WAIT_OBJECT_0, "descendant did not finish cleanup");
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
}
