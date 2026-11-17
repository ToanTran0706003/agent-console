use std::path::PathBuf;

use tempfile::TempDir;

use crate::git::run_git;

pub struct TestRepo {
    pub dir: TempDir,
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

pub fn temp_dir() -> TempDir {
    tempfile::tempdir().unwrap()
}
