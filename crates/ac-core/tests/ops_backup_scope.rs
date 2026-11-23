use ac_core::ops::backup::WORK_BACKUP_SCRIPT;
use std::{path::Path, process::Output};

struct Repo(tempfile::TempDir);
impl Repo {
    fn new() -> Self {
        let repo = Self(
            tempfile::Builder::new()
                .prefix("ac-m14-fixb-")
                .tempdir()
                .unwrap(),
        );
        std::fs::write(repo.0.path().join("global"), "").unwrap();
        repo.git(&["init", "--initial-branch=main"]);
        repo
    }
    fn command(&self, program: &str) -> std::process::Command {
        let mut cmd = ac_core::proc::cmd(program);
        cmd.current_dir(self.0.path())
            .env_remove("GIT_CONFIG_COUNT")
            .env_remove("GIT_CONFIG_PARAMETERS")
            .env("GIT_CONFIG_GLOBAL", self.0.path().join("global"))
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    }
    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = self
            .command("git")
            .args(args)
            .output()
            .expect("local Git unavailable");
        assert!(out.status.success(), "local Git failed");
        out.stdout
    }
    fn script(&self, part: &str) -> Output {
        let out = self
            .command("sh")
            .args(["-c", WORK_BACKUP_SCRIPT, "sh", part])
            .arg(self.0.path())
            .output()
            .expect("sh from PATH required");
        assert!(out.status.success(), "backup script failed");
        out
    }
    fn commit(&self, text: &str) {
        std::fs::write(self.0.path().join("tracked"), text).unwrap();
        self.git(&["add", "tracked"]);
        self.git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-m",
            "test",
        ]);
    }
}

// S-OPS-6
#[test]
fn global_filter_does_not_skip_worktree() {
    let repo = Repo::new();
    std::fs::write(
        repo.0.path().join("global"),
        "[filter \"lfs\"]\n clean = cat\n",
    )
    .unwrap();
    let out = repo.script("status");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        !text.contains("@@skipped"),
        "global filter must not skip worktree"
    );
    assert!(text.contains("@@ahead 0"));
    assert!(
        repo.script("bundle").stdout.is_empty(),
        "unborn HEAD has no bundle"
    );
}

// S-OPS-6
#[test]
fn local_filter_still_skips_worktree() {
    let repo = Repo::new();
    repo.git(&["config", "filter.lfs.clean", "cat"]);
    assert_eq!(repo.script("status").stdout, b"@@skipped\n@@end\n");
}

// S-OPS-6
#[test]
fn included_local_filter_skips() {
    let repo = Repo::new();
    std::fs::write(
        repo.0.path().join("extra.cfg"),
        "[filter \"lfs\"]\n clean = cat\n",
    )
    .unwrap();
    repo.git(&["config", "include.path", "../extra.cfg"]);
    assert_eq!(repo.script("status").stdout, b"@@skipped\n@@end\n");
}

// S-OPS-6
#[test]
fn other_unpushed_branch_not_counted_or_bundled() {
    let repo = Repo::new();
    let remote = repo.0.path().join("remote.git");
    repo.git(&["init", "--bare", remote.to_str().unwrap()]);
    repo.commit("base");
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    repo.git(&["push", "origin", "main"]);
    repo.git(&["checkout", "-b", "other"]);
    repo.commit("other one");
    repo.commit("other two");
    repo.git(&["checkout", "main"]);
    repo.commit("main one");
    let status = String::from_utf8(repo.script("status").stdout).unwrap();
    let bundle = repo.0.path().join("backup.bundle");
    std::fs::write(&bundle, repo.script("bundle").stdout).unwrap();
    let heads =
        String::from_utf8(repo.git(&["bundle", "list-heads", bundle.to_str().unwrap()])).unwrap();
    let mut refs: Vec<_> = heads
        .lines()
        .map(|line| line.split_once(' ').unwrap().1)
        .collect();
    refs.sort_unstable();
    assert_eq!(
        refs,
        ["HEAD", "refs/heads/main"],
        "bundle includes another branch"
    );
    assert!(status.contains("@@ahead 1\n"), "ahead must count only HEAD");
    repo.git(&["checkout", "--detach"]);
    std::fs::write(&bundle, repo.script("bundle").stdout).unwrap();
    let heads = repo.git(&["bundle", "list-heads", Path::new(&bundle).to_str().unwrap()]);
    assert_eq!(String::from_utf8(heads).unwrap().lines().count(), 1);
}
