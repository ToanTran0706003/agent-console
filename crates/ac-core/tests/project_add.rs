use ac_core::{
    events::RecordingSink,
    model::*,
    testing::{temp_dir, TestDir, TestRepo},
    Core,
};

fn core() -> (TestDir, Core, std::sync::Arc<RecordingSink>) {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let c = Core::open(d.path(), sink.clone()).unwrap();
    (d, c, sink)
}

// S-AP-5, M20-T18: a new project has no colour ("" is stored); the user picks one later.
#[test]
fn add_repo_starts_without_a_colour_and_emits() {
    let (_d, core, sink) = core();
    let r = TestRepo::new();
    let added = core
        .projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].kind, ProjectKind::Repo);
    assert_eq!(added[0].color, "");
    assert_eq!(added[0].repos[0].default_branch, "main");
    assert_eq!(added[0].config.branch_prefix, BranchPrefix::GitUsername);
    assert!(sink.events().iter().any(|e| e.name() == "projects-changed"));
}

#[test]
fn add_group_and_separate() {
    // Declared before the Core: dropped after it.
    let root = temp_dir();
    let (_d, core, _) = core();
    for n in ["api", "web"] {
        let (_parent, path) = TestRepo::new().into_parts();
        std::fs::rename(path, root.path().join(n)).unwrap();
    }
    let p = root.path().to_string_lossy().to_string();
    let g = core
        .projects
        .add(AddProjectInput {
            path: p.clone(),
            mode: AddMode::Group,
        })
        .unwrap();
    assert_eq!(g[0].kind, ProjectKind::Group);
    assert_eq!(g[0].repos.len(), 2);
    let err = core
        .projects
        .add(AddProjectInput {
            path: p,
            mode: AddMode::Separate,
        })
        .unwrap_err();
    assert!(
        err.to_string().contains("already"),
        "repo paths are unique: {err}"
    );
    assert_eq!(
        core.projects.list().unwrap().len(),
        1,
        "failed add inserts nothing"
    );
}

#[test]
fn duplicate_name_is_refused() {
    let (_d, core, _) = core();
    let a = TestRepo::new();
    core.projects
        .add(AddProjectInput {
            path: a.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap();
    let other = temp_dir();
    let same_name = other.path().join(a.path.file_name().unwrap());
    std::fs::create_dir(&same_name).unwrap();
    let err = core
        .projects
        .add(AddProjectInput {
            path: same_name.to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap_err();
    assert!(err.to_string().starts_with("A project named"), "{err}");
}

#[test]
fn folder_mode_has_no_repos_and_mismatch_is_invalid() {
    let (_d, core, _) = core();
    let f = temp_dir();
    assert!(core
        .projects
        .add(AddProjectInput {
            path: f.path().to_string_lossy().into(),
            mode: AddMode::Repo
        })
        .is_err());
    let p = core
        .projects
        .add(AddProjectInput {
            path: f.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap();
    assert_eq!(p[0].kind, ProjectKind::Folder);
    assert!(p[0].repos.is_empty());
}

// Extras beyond the plan: the rules the plan states in prose.
#[test]
fn duplicate_name_ignores_case_and_adding_a_repo_twice_names_the_repo() {
    let (_d, core, _) = core();
    let a = TestRepo::new();
    let path: String = a.path.to_string_lossy().into();
    core.projects
        .add(AddProjectInput {
            path: path.clone(),
            mode: AddMode::Repo,
        })
        .unwrap();
    // same repo again (on Windows even with other letter case): the message names the repository
    let again = if cfg!(windows) {
        path.to_uppercase()
    } else {
        path.clone()
    };
    let err = core
        .projects
        .add(AddProjectInput {
            path: again,
            mode: AddMode::Repo,
        })
        .unwrap_err();
    assert!(
        err.to_string().starts_with("Repository already added"),
        "{err}"
    );
    // another folder whose name differs only by case
    let other = temp_dir();
    let folder = other.path().join("REPO");
    std::fs::create_dir(&folder).unwrap();
    let err = core
        .projects
        .add(AddProjectInput {
            path: folder.to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "A project named \"REPO\" already exists");
}

// S-AP-5, M20-T18: the count no longer picks a colour; every new project starts without one.
#[test]
fn separate_makes_one_project_per_repo_and_none_has_a_colour() {
    // Declared before the Core: dropped after it.
    let root = temp_dir();
    let first = temp_dir();
    let (_d, core, _) = core();
    core.projects
        .add(AddProjectInput {
            path: first.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap();
    for n in ["api", "web"] {
        let (_parent, path) = TestRepo::new().into_parts();
        std::fs::rename(path, root.path().join(n)).unwrap();
    }
    let added = core
        .projects
        .add(AddProjectInput {
            path: root.path().to_string_lossy().into(),
            mode: AddMode::Separate,
        })
        .unwrap();
    let names: Vec<_> = added.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["api", "web"]);
    assert!(added.iter().all(|p| p.kind == ProjectKind::Repo));
    assert!(
        added.iter().all(|p| p.color.is_empty()),
        "new projects have no colour: {:?}",
        added.iter().map(|p| p.color.as_str()).collect::<Vec<_>>()
    );
    assert!(core
        .projects
        .list()
        .unwrap()
        .iter()
        .all(|p| p.color.is_empty()));
    let listed: Vec<_> = core
        .projects
        .list()
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(listed.len(), 3);
    assert_eq!(
        &listed[1..],
        ["api", "web"],
        "list keeps the order of adding"
    );
}
