use ac_core::{events::RecordingSink, model::*, testing::TestRepo, Core};

fn core_with(r: &TestRepo) -> (ac_core::testing::TestDir, Core, Project) {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    (dir, core, project)
}

#[test]
fn repo_branches_lists_default_first_for_a_known_repo() {
    let r = TestRepo::new();
    r.branch("alpha");
    let (_dir, core, project) = core_with(&r);
    let branches = core.projects.repo_branches(&project.repos[0].id).unwrap();
    assert_eq!(branches[0], "main");
    assert!(branches.contains(&"develop".to_string()) && branches.contains(&"alpha".to_string()));
}

#[test]
fn repo_branches_rejects_an_unknown_repo() {
    let r = TestRepo::new();
    let (_dir, core, _project) = core_with(&r);
    let error = core.projects.repo_branches("no-such-repo").unwrap_err();
    assert!(error.to_string().contains("no-such-repo"), "{error}");
}
