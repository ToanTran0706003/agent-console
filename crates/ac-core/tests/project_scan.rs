use ac_core::{
    model::ScanKind,
    projects::scan_folder,
    testing::{temp_dir, TestRepo},
};

// S-AP-2
#[test]
fn scan_single_repo() {
    let r = TestRepo::new();
    let s = scan_folder(&r.path).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.repos.len(), 1);
    assert_eq!(s.repos[0].default_branch, "main");
}

// S-AP-2
#[test]
fn scan_multi_repo_parent() {
    let root = temp_dir();
    for n in ["api", "web"] {
        let r = TestRepo::new();
        std::fs::rename(&r.path, root.path().join(n)).unwrap();
        std::mem::forget(r); // the TempDir now points at a moved folder; root owns the content
    }
    std::fs::create_dir(root.path().join("node_modules")).unwrap();
    let s = scan_folder(root.path()).unwrap();
    assert_eq!(s.kind, ScanKind::MultiRepo);
    assert_eq!(
        s.repos.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["api", "web"]
    );
}

// S-AP-2: a folder just made with `git init` has a `.git` but no commit yet; it is added like any other repository
// (was "fatal: ambiguous argument 'HEAD'", also for a parent folder holding such a repo next to others)
#[test]
fn scan_repo_without_commits() {
    let root = temp_dir();
    for (name, branch) in [("api", "trunk"), ("web", "main")] {
        let path = root.path().join(name);
        std::fs::create_dir(&path).unwrap();
        ac_core::git::run_git(&path, &["init", "-q", "-b", branch]).unwrap();
        let s = scan_folder(&path).unwrap();
        assert_eq!(
            (s.kind, s.repos[0].default_branch.as_str()),
            (ScanKind::Repo, branch)
        );
    }
    assert_eq!(scan_folder(root.path()).unwrap().kind, ScanKind::MultiRepo);
}

#[test]
fn scan_no_git_and_missing() {
    let root = temp_dir();
    assert_eq!(scan_folder(root.path()).unwrap().kind, ScanKind::NoGit);
    assert!(scan_folder(&root.path().join("nope")).is_err());
}

#[test]
fn scan_handles_unicode_and_spaces() {
    let root = temp_dir();
    let r = TestRepo::new();
    let target = root.path().join("Dự án").join("app one");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::rename(&r.path, &target).unwrap();
    std::mem::forget(r);
    let s = scan_folder(&target).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.name, "app one");
}

#[test]
fn scan_one_child_keeps_parent_metadata_and_skips_hidden_and_deep_repos() {
    let root = temp_dir();
    for name in ["web", "node_modules", ".hidden", "nested/deep"] {
        let r = TestRepo::new();
        let target = root.path().join(name);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::rename(&r.path, target).unwrap();
    }
    let s = scan_folder(root.path()).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.path, root.path().to_string_lossy());
    assert_eq!(s.name, root.path().file_name().unwrap().to_string_lossy());
    assert_eq!(s.repos.len(), 1);
    assert_eq!(s.repos[0].name, "web");
    assert_eq!(s.repos[0].path, root.path().join("web").to_string_lossy());
}

#[test]
fn scan_rejects_file_and_reports_invalid_path() {
    let root = temp_dir();
    let file = root.path().join("file.txt");
    std::fs::write(&file, "not a folder").unwrap();
    for path in [file, root.path().join("missing")] {
        let err = scan_folder(&path).unwrap_err();
        assert!(
            matches!(err, ac_core::CoreError::Invalid(ref msg) if msg == &format!("Folder does not exist: {}", path.display()))
        );
    }
}

#[test]
fn scan_repo_takes_priority_over_children_and_serializes_snake_case() {
    let r = TestRepo::new();
    let child = TestRepo::new();
    std::fs::rename(&child.path, r.path.join("child")).unwrap();
    let s = scan_folder(&r.path).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.repos.len(), 1);
    assert_eq!(s.repos[0].path, r.path.to_string_lossy());
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["kind"], "repo");
    assert_eq!(json["repos"][0]["default_branch"], "main");
    assert_eq!(
        serde_json::to_string(&ScanKind::MultiRepo).unwrap(),
        "\"multi_repo\""
    );
    assert_eq!(
        serde_json::to_string(&ScanKind::NoGit).unwrap(),
        "\"no_git\""
    );
}
