use std::sync::Arc;

use ac_core::{
    events::RecordingSink,
    model::*,
    sessions::runtime::NoopRuntime,
    testing::{temp_dir, TestRepo},
    Core,
};

// S-SE-1
#[test]
fn new_project_uses_default_branch_prefix() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert_eq!(
        core.settings.get().unwrap().default_branch_prefix,
        BranchPrefix::GitUsername
    );
    for prefix in [
        BranchPrefix::Custom("tv".into()),
        BranchPrefix::None,
        BranchPrefix::GitUsername,
    ] {
        core.settings
            .set(SettingsPatch {
                default_branch_prefix: Some(prefix.clone()),
                ..Default::default()
            })
            .unwrap();
        let repo = TestRepo::new();
        let added = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into(),
                mode: AddMode::Repo,
            })
            .unwrap();
        assert_eq!(added[0].config.branch_prefix, prefix);
        core.projects.remove(&added[0].id).unwrap();
    }
}

// S-SE-1
#[test]
fn custom_prefix_requires_text_and_keeps_old_value() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    for text in ["", "   "] {
        assert!(core
            .settings
            .set(SettingsPatch {
                default_branch_prefix: Some(BranchPrefix::Custom(text.into())),
                ..Default::default()
            })
            .is_err());
        assert_eq!(
            core.settings.get().unwrap().default_branch_prefix,
            BranchPrefix::GitUsername
        );
    }
}

// S-SE-5
#[test]
fn g2_invalid_prefix_is_rejected_when_set_on_project_or_global_default() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    for text in [
        "bad prefix",
        "x~",
        "x^",
        "x:",
        "x?",
        "x*",
        "x[",
        "x\\",
        "x\u{7f}",
        "x\n",
        "x\0",
    ] {
        let mut config = project.config.clone();
        config.branch_prefix = BranchPrefix::Custom(text.into());
        assert!(
            core.projects
                .update(
                    &project.id,
                    ProjectPatch {
                        config: Some(config),
                        ..Default::default()
                    }
                )
                .is_err(),
            "{text:?}"
        );
        assert!(
            core.settings
                .set(SettingsPatch {
                    default_branch_prefix: Some(BranchPrefix::Custom(text.into())),
                    ..Default::default()
                })
                .is_err(),
            "{text:?}"
        );
    }
}

// S-SE-5
#[test]
fn g2_prefix_validation_table_and_branch_preview() {
    use ac_core::projects::branch_prefix_check;
    for prefix in [
        "feature/",
        "/feature",
        "team//feature",
        "a..b",
        ".x",
        "team/.hidden",
        "x.lock",
        "team/x.lock",
        "a@{b}",
        "@",
        "trailing.",
    ] {
        assert!(branch_prefix_check(prefix).is_some(), "accepted {prefix:?}");
    }
    for c in (0..=0x20)
        .chain([0x7f])
        .filter_map(char::from_u32)
        .chain("~^:?*[\\".chars())
    {
        assert!(
            branch_prefix_check(&format!("prefix{c}")).is_some(),
            "{c:?}"
        );
    }
    for text in ["feature", "team/feature", "TV-42", "đơn-hàng"] {
        assert_eq!(branch_prefix_check(text), None);
    }
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.settings
        .set(SettingsPatch {
            default_branch_prefix: Some(BranchPrefix::Custom("global".into())),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        core.projects.branch_name_preview(None).unwrap(),
        "global/triton"
    );
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let mut config = project.config.clone();
    config.branch_prefix = BranchPrefix::GitUsername;
    core.projects
        .update(
            &project.id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        core.projects
            .branch_name_preview(Some(&project.id))
            .unwrap(),
        "test-user/triton"
    );
}

// S-SE-5: Settings › Git's prefix is "for branches created in new worktrees", so a project that never chose its own
// prefix follows a change of it; a project with its own prefix keeps it (found by the real-app run, E2E_SETTINGS.md).
#[test]
fn g2_changing_the_default_prefix_moves_projects_that_follow_it_and_keeps_overrides() {
    let dir = temp_dir();
    let sink = RecordingSink::new();
    // NoopRuntime: creating a chat session on the real runtime would start the claude CLI from PATH.
    let core = Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    let (repo, folder) = (TestRepo::new(), temp_dir());
    let add = |path: &std::path::Path, mode| {
        core.projects
            .add(AddProjectInput {
                path: path.to_string_lossy().into(),
                mode,
            })
            .unwrap()
            .remove(0)
    };
    let follows = add(&repo.path, AddMode::Repo);
    let own = add(folder.path(), AddMode::Folder);
    let mut config = own.config.clone();
    config.branch_prefix = BranchPrefix::Custom("mine".into());
    core.projects
        .update(
            &own.id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
    core.settings
        .set(SettingsPatch {
            default_branch_prefix: Some(BranchPrefix::Custom("e2e".into())),
            ..Default::default()
        })
        .unwrap();
    let prefix = |id: &str| core.projects.get(id).unwrap().config.branch_prefix;
    assert_eq!(prefix(&follows.id), BranchPrefix::Custom("e2e".into()));
    assert_eq!(prefix(&own.id), BranchPrefix::Custom("mine".into()));
    assert!(sink.events().iter().rev().any(|event| matches!(event,
        ac_core::events::CoreEvent::ProjectsChanged(projects)
            if projects.iter().any(|p| p.id == follows.id && p.config.branch_prefix == BranchPrefix::Custom("e2e".into())))));
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: follows.id.clone(),
            name: Some("follow".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(session.worktree.unwrap().branch, "e2e/follow");
}
