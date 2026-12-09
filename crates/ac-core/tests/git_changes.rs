use ac_core::git::diff::{
    commit, commit_command_text, diff_file, discard, ensure_inside, stage, unstage,
};
use ac_core::git::{run_git, status::status, GitError};
use ac_core::testing::TestRepo;

#[test]
fn commit_command_text_escapes_for_powershell() {
    assert_eq!(
        commit_command_text("fix: it's $HOME `x`"),
        "git commit -m 'fix: it''s $HOME `x`'"
    );
    assert_eq!(commit_command_text("a\n\nb"), "git commit -m 'a\n\nb'");
}

#[test]
fn ensure_inside_rejects_escape() {
    let r = TestRepo::new();
    assert!(ensure_inside(&r.path, "../x.txt").is_err());
    assert!(ensure_inside(&r.path, "C:\\Windows\\win.ini").is_err());
    assert!(ensure_inside(&r.path, "sub/../../x").is_err());
    assert!(ensure_inside(&r.path, "sub/ok.txt").is_ok());
}

// S-CG-2
#[test]
fn diff_untracked_file_shows_all_lines_added() {
    let r = TestRepo::new();
    std::fs::write(r.path.join("n.txt"), "a\nb\n").unwrap();
    let d = diff_file(&r.path, "n.txt", false).unwrap();
    assert!(d.contains("+a") && d.contains("+b"), "{d}");
}

#[test]
fn stage_unstage_roundtrip_and_staged_diff() {
    let r = TestRepo::new();
    r.commit_file("a.txt", "1\n");
    std::fs::write(r.path.join("a.txt"), "2\n").unwrap();
    stage(&r.path, &["a.txt".into()]).unwrap();
    assert!(diff_file(&r.path, "a.txt", true).unwrap().contains("+2"));
    assert_eq!(diff_file(&r.path, "a.txt", false).unwrap(), "");
    unstage(&r.path, &["a.txt".into()]).unwrap();
    let s = status(&r.path).unwrap();
    assert_eq!(s.files[0].index, '.');
}

#[test]
fn discard_restores_tracked_and_deletes_untracked() {
    let r = TestRepo::new();
    r.commit_file("a.txt", "1\n");
    std::fs::write(r.path.join("a.txt"), "changed\n").unwrap();
    std::fs::write(r.path.join("junk.txt"), "x").unwrap();
    discard(&r.path, &["a.txt".into(), "junk.txt".into()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "1\n"
    );
    assert!(!r.path.join("junk.txt").exists());
}

#[test]
fn discard_rejects_paths_outside_worktree() {
    let r = TestRepo::new();
    let outside = r.dir.path().join("keep-me.txt");
    std::fs::write(&outside, "x").unwrap();
    assert!(discard(&r.path, &["../keep-me.txt".into()]).is_err());
    assert!(outside.exists());
    std::fs::remove_file(outside).unwrap();
}

// S-CG-3
#[test]
fn commit_keeps_multiline_message() {
    let r = TestRepo::new();
    std::fs::write(r.path.join("b.txt"), "x").unwrap();
    stage(&r.path, &["b.txt".into()]).unwrap();
    commit(&r.path, "feat: \"quoted\" it's\n\nbody $line").unwrap();
    let msg = run_git(&r.path, &["log", "-1", "--format=%B"]).unwrap();
    assert_eq!(msg.trim_end(), "feat: \"quoted\" it's\n\nbody $line");
}

// S-CG-3
#[test]
fn commit_refuses_empty_message() {
    let r = TestRepo::new();
    let error = commit(&r.path, "   \n").unwrap_err();
    assert!(matches!(error, GitError::CommitMessageEmpty), "{error:?}");
    assert_eq!(error.to_string(), "Commit message is empty");
}

#[test]
fn diff_and_mutations_handle_unicode_spaces_and_leading_dash() {
    let r = TestRepo::new();
    let path = "-ghi chú.txt";
    r.commit_file(path, "old\n");
    std::fs::write(r.path.join(path), "new\n").unwrap();
    assert!(diff_file(&r.path, path, false).unwrap().contains("+new"));
    stage(&r.path, &[path.into()]).unwrap();
    unstage(&r.path, &[path.into()]).unwrap();
    discard(&r.path, &[path.into()]).unwrap();
    assert!(status(&r.path).unwrap().files.is_empty());
}

// S-CG-1: discard drops only what is not staged: the staged version stays in the file and in the index.
#[test]
fn discard_removes_untracked_directory_and_restores_the_index_not_head() {
    let r = TestRepo::new();
    r.commit_file("a.txt", "head\n");
    std::fs::write(r.path.join("a.txt"), "index\n").unwrap();
    stage(&r.path, &["a.txt".into()]).unwrap();
    std::fs::write(r.path.join("a.txt"), "worktree\n").unwrap();
    std::fs::create_dir_all(r.path.join("junk/sub")).unwrap();
    std::fs::write(r.path.join("junk/sub/n.txt"), "x").unwrap();
    discard(&r.path, &["a.txt".into(), "junk".into()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "index\n"
    );
    assert!(diff_file(&r.path, "a.txt", true)
        .unwrap()
        .contains("+index"));
    assert!(!r.path.join("junk").exists());
}

#[test]
fn git_failures_are_not_treated_as_untracked_files() {
    let dir = ac_core::testing::temp_dir();
    std::fs::write(dir.path().join("keep.txt"), "keep").unwrap();
    assert!(diff_file(dir.path(), "keep.txt", false).is_err());
    assert!(discard(dir.path(), &["keep.txt".into()]).is_err());
    assert!(dir.path().join("keep.txt").exists());
}

#[test]
fn discard_validates_all_paths_before_mutating() {
    let r = TestRepo::new();
    std::fs::write(r.path.join("keep.txt"), "keep").unwrap();
    assert!(discard(&r.path, &["keep.txt".into(), "../outside.txt".into()]).is_err());
    assert!(r.path.join("keep.txt").exists());
}

fn modified_pathspec_pair() -> TestRepo {
    let r = TestRepo::new();
    // Add the whole directory so setup does not itself interpret the bracketed name.
    for path in ["a1.txt", "a[1].txt"] {
        std::fs::write(r.path.join(path), "old\n").unwrap();
    }
    run_git(&r.path, &["add", "--", "."]).unwrap();
    commit(&r.path, "pathspec pair").unwrap();
    for path in ["a1.txt", "a[1].txt"] {
        std::fs::write(r.path.join(path), "edited\n").unwrap();
    }
    r
}

// S-CG-2
#[test]
fn safety_discard_treats_picked_path_as_literal() {
    let r = modified_pathspec_pair();
    discard(&r.path, &["a[1].txt".into()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(r.path.join("a1.txt")).unwrap(),
        "edited\n"
    );
    assert_eq!(
        std::fs::read_to_string(r.path.join("a[1].txt"))
            .unwrap()
            .trim(),
        "old"
    );
}

// S-CG-2
#[test]
fn safety_stage_treats_picked_path_as_literal() {
    let r = modified_pathspec_pair();
    stage(&r.path, &["a[1].txt".into()]).unwrap();
    let s = status(&r.path).unwrap();
    assert_eq!(
        s.files.iter().find(|f| f.path == "a1.txt").unwrap().index,
        '.'
    );
    assert_eq!(
        s.files.iter().find(|f| f.path == "a[1].txt").unwrap().index,
        'M'
    );
}

// S-CG-2
#[test]
fn safety_unstage_treats_picked_path_as_literal() {
    let r = modified_pathspec_pair();
    stage(&r.path, &[".".into()]).unwrap();
    unstage(&r.path, &["a[1].txt".into()]).unwrap();
    let s = status(&r.path).unwrap();
    assert_eq!(
        s.files.iter().find(|f| f.path == "a1.txt").unwrap().index,
        'M'
    );
    assert_eq!(
        s.files.iter().find(|f| f.path == "a[1].txt").unwrap().index,
        '.'
    );
}

#[cfg(any(windows, unix))]
fn link_outside(r: &TestRepo, outside: &std::path::Path) -> bool {
    let link = r.path.join("link");
    #[cfg(windows)]
    let made = ac_core::proc::cmd("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(outside)
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(outside, link).is_ok();
    if !made {
        eprintln!("skipping: cannot create directory link");
    }
    made
}

// S-CG-2
#[cfg(any(windows, unix))]
#[test]
fn safety_discard_refuses_untracked_path_through_outside_parent() {
    let r = TestRepo::new();
    let outside = ac_core::testing::temp_dir();
    let keep = outside.path().join("keep.txt");
    std::fs::write(&keep, "keep").unwrap();
    if !link_outside(&r, outside.path()) {
        return;
    }
    let result = discard(&r.path, &["link/keep.txt".into()]);
    assert!(keep.exists(), "discard deleted the outside file");
    let error = result.unwrap_err();
    assert!(matches!(error, GitError::PathOutsideWorktree), "{error:?}");
    assert!(error.to_string().contains("inside"), "{error}");
}

// S-CG-2
#[cfg(any(windows, unix))]
#[test]
fn safety_discard_removes_directory_link_without_touching_target() {
    let r = TestRepo::new();
    let outside = ac_core::testing::temp_dir();
    let keep = outside.path().join("keep.txt");
    std::fs::write(&keep, "keep").unwrap();
    if !link_outside(&r, outside.path()) {
        return;
    }
    discard(&r.path, &["link".into()]).unwrap();
    assert!(std::fs::symlink_metadata(r.path.join("link")).is_err());
    assert_eq!(std::fs::read_to_string(keep).unwrap(), "keep");
}
