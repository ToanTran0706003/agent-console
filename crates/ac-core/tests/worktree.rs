use ac_core::{
    git::{
        run_git,
        worktree::{add_worktree, delete_branch, list_branches, remove_worktree, rename_branch},
    },
    testing::TestRepo,
};

// S-SE-5: public Git entry points also defend against option-shaped persisted refs.
#[test]
fn r8_add_rejects_option_refs() {
    let repo = TestRepo::new();
    for (branch, base, new) in [
        ("safe", "--detach", true),
        ("-bad", "main", true),
        ("--detach", "main", false),
    ] {
        let error =
            add_worktree(&repo.path, &repo.dir.path().join("wt"), branch, base, new).unwrap_err();
        assert!(
            matches!(error, ac_core::git::GitError::RefStartsWithDash),
            "{error:?}"
        );
    }
}

#[test]
fn add_new_branch_from_develop() {
    let r = TestRepo::new();
    let wt = r.dir.path().join("wt1");
    add_worktree(&r.path, &wt, "me/triton", "develop", true).unwrap();
    assert!(wt.join("README.md").exists());
    assert_eq!(
        run_git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim(),
        "me/triton"
    );
}

// S-CW-3
#[test]
fn add_existing_branch_checks_it_out() {
    let r = TestRepo::new();
    r.branch("feat/x");
    let wt = r.dir.path().join("wt2");
    add_worktree(&r.path, &wt, "feat/x", "ignored", false).unwrap();
    assert_eq!(
        run_git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim(),
        "feat/x"
    );
}

// S-CW-10: what a branch name given to Create stands for comes from refs: a local branch, a remote-only branch, or a new one
#[test]
fn pick_branch_tells_local_remote_and_new_apart() {
    use ac_core::error::ErrorCode;
    use ac_core::git::worktree::{pick_branch, PickedBranch};
    use ac_core::CoreError;

    let r = TestRepo::new();
    let remote = r.dir.path().join("remote.git");
    run_git(r.dir.path(), &["init", "--bare", remote.to_str().unwrap()]).unwrap();
    run_git(
        &r.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    for name in ["feature", "feat/deep"] {
        run_git(
            &r.path,
            &["update-ref", &format!("refs/remotes/origin/{name}"), "main"],
        )
        .unwrap();
    }
    r.branch("only-local");
    let main = run_git(&r.path, &["rev-parse", "main"])
        .unwrap()
        .trim()
        .to_owned();

    assert_eq!(
        pick_branch(&r.path, "only-local").unwrap(),
        PickedBranch::Local
    );
    assert_eq!(
        pick_branch(&r.path, "origin/feature").unwrap(),
        PickedBranch::Track {
            local: "feature".into(),
            remote_ref: "refs/remotes/origin/feature".into(),
            commit: main.clone(),
        }
    );
    assert_eq!(
        pick_branch(&r.path, "origin/feat/deep").unwrap(),
        PickedBranch::Track {
            local: "feat/deep".into(),
            remote_ref: "refs/remotes/origin/feat/deep".into(),
            commit: main.clone(),
        }
    );
    assert_eq!(
        pick_branch(&r.path, "brand-new").unwrap(),
        PickedBranch::New
    );

    // a local branch of the same name at the remote branch's commit is checked out as it is
    run_git(&r.path, &["branch", "feature", "main"]).unwrap();
    assert_eq!(
        pick_branch(&r.path, "origin/feature").unwrap(),
        PickedBranch::LocalAtRemote {
            local: "feature".into()
        }
    );

    // at another commit it is not the user's remote branch: refused
    let tree = format!("{main}^{{tree}}");
    let moved = run_git(
        &r.path,
        &["commit-tree", &tree, "-p", &main, "-m", "local work"],
    )
    .unwrap()
    .trim()
    .to_owned();
    run_git(&r.path, &["update-ref", "refs/heads/feature", &moved]).unwrap();
    let error = CoreError::from(pick_branch(&r.path, "origin/feature").unwrap_err());
    assert_eq!(error.code(), ErrorCode::LocalBranchDiffers, "{error}");
}

#[test]
fn add_existing_name_as_new_branch_errors() {
    let r = TestRepo::new();
    let wt = r.dir.path().join("wt3");
    let e = add_worktree(&r.path, &wt, "develop", "main", true).unwrap_err();
    assert!(e.to_string().contains("already exists"));
}

#[test]
fn remove_dirty_without_force_fails_and_keeps_files() {
    let r = TestRepo::new();
    let wt = r.dir.path().join("wt4");
    add_worktree(&r.path, &wt, "b4", "main", true).unwrap();
    std::fs::write(wt.join("README.md"), "changed").unwrap();
    assert!(remove_worktree(&r.path, &wt, false).is_err());
    assert!(wt.join("README.md").exists());
}

#[test]
fn rename_and_delete_branch() {
    let r = TestRepo::new();
    let wt = r.dir.path().join("wt5");
    add_worktree(&r.path, &wt, "triton", "main", true).unwrap();
    rename_branch(&wt, "triton", "fix-total").unwrap();
    assert!(list_branches(&r.path)
        .unwrap()
        .contains(&"fix-total".to_string()));
    std::fs::write(wt.join("new.txt"), "x").unwrap();
    run_git(&wt, &["add", "."]).unwrap();
    run_git(&wt, &["commit", "-m", "x"]).unwrap();
    remove_worktree(&r.path, &wt, false).unwrap();
    assert!(!delete_branch(&r.path, "fix-total").unwrap());
}

// S-CW-3
#[test]
fn list_branches_default_first() {
    let r = TestRepo::new();
    r.branch("alpha");
    let b = list_branches(&r.path).unwrap();
    assert_eq!(b[0], "main");
    assert!(b.contains(&"develop".into()) && b.contains(&"alpha".into()));
}

#[test]
fn list_branches_dedupes_remotes_and_orders_local_branches() {
    let r = TestRepo::new();
    r.branch("alpha");
    r.branch("feature/nested");
    for name in ["main", "develop", "feature/nested", "beta", "zeta"] {
        run_git(
            &r.path,
            &["update-ref", &format!("refs/remotes/origin/{name}"), "HEAD"],
        )
        .unwrap();
    }
    run_git(
        &r.path,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    )
    .unwrap();
    assert_eq!(
        list_branches(&r.path).unwrap(),
        [
            "main",
            "alpha",
            "develop",
            "feature/nested",
            "origin/beta",
            "origin/zeta"
        ]
    );
}

#[test]
fn delete_merged_branch_and_report_other_errors() {
    let r = TestRepo::new();
    r.branch("merged");
    assert!(delete_branch(&r.path, "merged").unwrap());
    assert!(delete_branch(&r.path, "does-not-exist").is_err());
    assert!(delete_branch(&r.path, "main").is_err());
}

#[test]
fn worktree_path_with_spaces_and_explicit_force() {
    let r = TestRepo::new();
    let wt = r.dir.path().join("worktree with spaces");
    add_worktree(&r.path, &wt, "spaces", "main", true).unwrap();
    std::fs::write(wt.join("untracked.txt"), "keep unless forced").unwrap();
    assert!(remove_worktree(&r.path, &wt, false).is_err());
    assert!(wt.join("untracked.txt").exists());
    remove_worktree(&r.path, &wt, true).unwrap();
    assert!(!wt.exists());
}

// S-SE-5: all remotes and pushes in this fixture stay inside its TempDir.
#[test]
fn g2_refresh_local_base_ff_non_ff_and_checked_out() {
    g2_refresh_fixture(false);
}

// S-SE-5: bundle transport exercises the same real git fetch without MSYS sh (sandbox-safe).
#[test]
fn g2_refresh_bundle_remote_ff_non_ff_and_checked_out() {
    g2_refresh_fixture(true);
}

fn g2_refresh_fixture(bundle: bool) {
    use ac_core::git::worktree::{checked_out_at, refresh_local_base};
    let source = TestRepo::new();
    let remote = source.dir.path().join(if bundle {
        "remote.bundle"
    } else {
        "remote.git"
    });
    if !bundle {
        run_git(
            source.dir.path(),
            &["init", "--bare", remote.to_str().unwrap()],
        )
        .unwrap();
    }
    run_git(
        &source.path,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    )
    .unwrap();
    let publish = || {
        let args = if bundle {
            vec!["bundle", "create", remote.to_str().unwrap(), "main"]
        } else {
            vec!["push", "origin", "main"]
        };
        run_git(&source.path, &args).unwrap();
    };
    publish();
    let local = source.dir.path().join("local");
    std::fs::create_dir(&local).unwrap();
    run_git(&local, &["init", "-b", "scratch"]).unwrap();
    run_git(&local, &["config", "user.name", "Test User"]).unwrap();
    run_git(&local, &["config", "user.email", "test@example.com"]).unwrap();
    run_git(&local, &["config", "commit.gpgsign", "false"]).unwrap();
    run_git(
        &local,
        &["remote", "add", "upstream", remote.to_str().unwrap()],
    )
    .unwrap();
    run_git(&local, &["fetch", "upstream", "main:main"]).unwrap();
    run_git(&local, &["config", "branch.main.remote", "upstream"]).unwrap();
    run_git(&local, &["config", "branch.main.merge", "refs/heads/main"]).unwrap();
    run_git(&local, &["checkout", "--detach", "main"]).unwrap();
    let hash =
        |repo: &std::path::Path, reference: &str| run_git(repo, &["rev-parse", reference]).unwrap();
    source.commit_file("remote.txt", "new remote content");
    publish();
    refresh_local_base(&local, "main").unwrap();
    assert_eq!(hash(&local, "main"), hash(&source.path, "main"));

    // Diverge locally, leaving main unoccupied: a plain fetch refspec must refuse the update.
    std::fs::write(local.join("local.txt"), "local").unwrap();
    run_git(&local, &["add", "local.txt"]).unwrap();
    run_git(&local, &["commit", "-m", "local-only fixture"]).unwrap();
    run_git(&local, &["update-ref", "refs/heads/main", "HEAD"]).unwrap();
    let diverged = hash(&local, "main");
    assert!(refresh_local_base(&local, "main").is_err());
    assert_eq!(hash(&local, "main"), diverged);

    // A branch checked out in another worktree must never move, even when FF is possible.
    run_git(
        &local,
        &[
            "update-ref",
            "refs/heads/main",
            "refs/remotes/upstream/main",
        ],
    )
    .unwrap();
    let other = source.dir.path().join("occupied");
    add_worktree(&local, &other, "main", "main", false).unwrap();
    assert!(checked_out_at(&local, "main").unwrap().is_some());
    let occupied = hash(&local, "main");
    source.commit_file("remote.txt", "another remote update");
    publish();
    refresh_local_base(&local, "main").unwrap();
    assert_eq!(hash(&local, "main"), occupied);
    assert_ne!(hash(&local, "main"), hash(&source.path, "main"));
}
