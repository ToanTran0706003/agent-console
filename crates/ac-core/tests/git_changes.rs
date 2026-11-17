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
    assert!(matches!(
        commit(&r.path, "   \n"),
        Err(GitError::Invalid(message)) if message == "Commit message is empty"
    ));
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

#[test]
fn discard_removes_untracked_directory_and_restores_head_not_index() {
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
        "head\n"
    );
    assert!(diff_file(&r.path, "a.txt", true)
        .unwrap()
        .contains("+index"));
    assert!(!r.path.join("junk").exists());
}

#[test]
fn git_failures_are_not_treated_as_untracked_files() {
    let dir = tempfile::tempdir().unwrap();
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
