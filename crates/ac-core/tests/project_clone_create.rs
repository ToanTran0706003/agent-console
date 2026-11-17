use ac_core::{
    events::NullSink,
    projects::repo_name_from_url,
    testing::{temp_dir, TestRepo},
    Core,
};
use std::sync::Arc;

#[test]
fn repo_name_from_url_forms() {
    assert_eq!(
        repo_name_from_url("https://github.com/org/repo.git").as_deref(),
        Some("repo")
    );
    assert_eq!(
        repo_name_from_url("https://github.com/org/repo/").as_deref(),
        Some("repo")
    );
    assert_eq!(
        repo_name_from_url("git@github.com:org/repo.git").as_deref(),
        Some("repo")
    );
    assert_eq!(
        repo_name_from_url("C:\\code\\repo").as_deref(),
        Some("repo")
    );
    assert_eq!(repo_name_from_url("  "), None);
}

// S-AP-3
#[test]
fn clone_local_repo() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let up = TestRepo::new();
    let dest = temp_dir();
    let p = core
        .projects
        .clone(up.path.to_str().unwrap(), dest.path())
        .unwrap();
    let name = up.path.file_name().unwrap().to_string_lossy().to_string();
    assert_eq!(p.name, name);
    assert!(dest.path().join(&name).join(".git").exists());
}

#[test]
fn clone_refuses_existing_destination() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let up = TestRepo::new();
    let dest = temp_dir();
    let name = up.path.file_name().unwrap();
    std::fs::create_dir(dest.path().join(name)).unwrap();
    std::fs::write(dest.path().join(name).join("keep.txt"), "mine").unwrap();
    let err = core
        .projects
        .clone(up.path.to_str().unwrap(), dest.path())
        .unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dest.path().join(name).join("keep.txt")).unwrap(),
        "mine"
    );
}

// S-AP-3
#[test]
fn clone_failure_leaves_no_folder() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let dest = temp_dir();
    assert!(core
        .projects
        .clone("C:\\definitely\\missing-repo", dest.path())
        .is_err());
    assert!(!dest.path().join("missing-repo").exists());
}

// S-AP-4
#[test]
fn create_new_project() {
    std::env::set_var("GIT_AUTHOR_NAME", "Test User");
    std::env::set_var("GIT_AUTHOR_EMAIL", "test@example.com");
    std::env::set_var("GIT_COMMITTER_NAME", "Test User");
    std::env::set_var("GIT_COMMITTER_EMAIL", "test@example.com");
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let parent = temp_dir();
    let p = core.projects.create("my-project", parent.path()).unwrap();
    assert_eq!(p.repos[0].default_branch, "main");
    assert!(core.projects.create("bad/name", parent.path()).is_err());
    assert!(core.projects.create("my-project", parent.path()).is_err());
}

// Extras beyond the plan.
#[test]
fn repo_name_from_url_edges() {
    assert_eq!(
        repo_name_from_url("C:\\code\\repo\\").as_deref(),
        Some("repo")
    );
    assert_eq!(
        repo_name_from_url("ssh://git@host/org/my.repo.git").as_deref(),
        Some("my.repo")
    );
    assert_eq!(repo_name_from_url("https://host/org/.git"), None);
    assert_eq!(repo_name_from_url(""), None);
}

// S-AP-4
#[test]
fn create_refuses_bad_names_and_taken_names_without_touching_disk() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let parent = temp_dir();
    for bad in [
        "",
        "  ",
        "a/b",
        "a\\b",
        "a:b",
        "a|b",
        "a?b",
        "a*b",
        "a\"b",
        "a<b",
        "ends.",
        "tab\there",
    ] {
        let err = core.projects.create(bad, parent.path()).unwrap_err();
        assert_eq!(err.to_string(), "Invalid project name", "{bad:?}");
    }
    assert!(
        core.projects
            .create("x", &parent.path().join("no-such-parent"))
            .is_err(),
        "the parent must exist"
    );
    // a project already has the name: refused before any folder or git work
    let taken_root = temp_dir();
    let taken = taken_root.path().join("Taken");
    std::fs::create_dir(&taken).unwrap();
    core.projects
        .add(ac_core::model::AddProjectInput {
            path: taken.to_string_lossy().into(),
            mode: ac_core::model::AddMode::Folder,
        })
        .unwrap();
    let err = core.projects.create("taken", parent.path()).unwrap_err();
    assert!(err.to_string().starts_with("A project named"), "{err}");
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn clone_refuses_a_taken_project_name_before_cloning() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let first = TestRepo::new();
    core.projects
        .clone(first.path.to_str().unwrap(), temp_dir().path())
        .unwrap();
    // both repos are folders called "repo": the second clone would make a second project of that name
    let second = TestRepo::new();
    let dest = temp_dir();
    let err = core
        .projects
        .clone(second.path.to_str().unwrap(), dest.path())
        .unwrap_err();
    assert!(err.to_string().starts_with("A project named"), "{err}");
    assert_eq!(
        std::fs::read_dir(dest.path()).unwrap().count(),
        0,
        "nothing was cloned"
    );
}
