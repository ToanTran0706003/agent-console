use ac_core::{git, testing::TestRepo};

// S-CG-2
#[test]
fn safety_git_output_preserves_whitespace() {
    let r = TestRepo::new();
    r.commit_file("spaced.txt", " leading\n\n");
    assert_eq!(
        git::run_git(&r.path, &["show", "HEAD:spaced.txt"]).unwrap(),
        " leading\n\n"
    );
}

#[test]
fn run_git_ok_and_error() {
    let r = TestRepo::new();
    assert_eq!(
        git::run_git(&r.path, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim(),
        "main"
    );
    let err = git::run_git(&r.path, &["checkout", "no-such-branch"]).unwrap_err();
    assert!(err.to_string().contains("no-such-branch"), "{err}");
}

#[test]
fn repo_detection_and_defaults() {
    let r = TestRepo::new();
    assert!(git::is_repo(&r.path));
    assert!(!git::is_repo(r.path.parent().unwrap()));
    assert_eq!(git::default_branch(&r.path).unwrap(), "main");
    assert_eq!(git::user_name(&r.path).as_deref(), Some("Test User"));
    assert!(git::git_version().unwrap().starts_with('2'));
}

#[test]
fn default_branch_prefers_origin_head() {
    let upstream = TestRepo::new();
    upstream.branch("trunk");
    git::run_git(
        &upstream.path,
        &["symbolic-ref", "HEAD", "refs/heads/trunk"],
    )
    .unwrap();
    let dir = ac_core::testing::temp_dir();
    let dest = dir.path().join("clone");
    git::run_git(
        dir.path(),
        &[
            "clone",
            upstream.path.to_str().unwrap(),
            dest.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert_eq!(git::default_branch(&dest).unwrap(), "trunk");
}

#[test]
fn default_branch_falls_back_to_master_then_head() {
    let r = TestRepo::new();
    git::run_git(&r.path, &["branch", "-m", "main", "master"]).unwrap();
    git::run_git(&r.path, &["checkout", "develop"]).unwrap();
    assert_eq!(git::default_branch(&r.path).unwrap(), "master");
    git::run_git(&r.path, &["branch", "-D", "master"]).unwrap();
    assert_eq!(git::default_branch(&r.path).unwrap(), "develop");
}

#[test]
fn git_errors_and_empty_user_name() {
    let r = TestRepo::new();
    git::run_git(&r.path, &["config", "user.name", ""]).unwrap();
    assert_eq!(git::user_name(&r.path), None);
    let err = git::run_git(&r.path, &["checkout", "no-such-branch"]).unwrap_err();
    match &err {
        git::GitError::Failed { args, stderr } => {
            assert_eq!(args, "checkout no-such-branch");
            assert_eq!(stderr, stderr.trim());
            assert!(stderr.contains("no-such-branch"));
        }
        other => panic!("expected git failure, got {other:?}"),
    }
    let message = err.to_string();
    assert!(
        matches!(ac_core::CoreError::from(err), ac_core::CoreError::Git(msg) if msg == message)
    );
    let err = git::GitError::Invalid("empty commit message".into());
    assert_eq!(err.to_string(), "empty commit message");
}

#[test]
fn repo_detection_accepts_git_file() {
    let dir = ac_core::testing::temp_dir();
    std::fs::write(dir.path().join(".git"), "gitdir: elsewhere\n").unwrap();
    assert!(git::is_repo(dir.path()));
}

#[test]
fn test_repo_helpers_commit_files_and_switch_branches() {
    let r = TestRepo::new();
    assert_eq!(r.path, r.dir.path().join("repo"));
    assert_eq!(r.current_branch(), "main");
    r.commit_file("nested/file.txt", "hello");
    assert_eq!(
        git::run_git(&r.path, &["show", "HEAD:nested/file.txt"]).unwrap(),
        "hello"
    );
    assert_eq!(
        git::run_git(&r.path, &["log", "-1", "--format=%s"])
            .unwrap()
            .trim(),
        "edit nested/file.txt"
    );
    r.branch("topic");
    git::run_git(&r.path, &["checkout", "topic"]).unwrap();
    assert_eq!(r.current_branch(), "topic");
}
