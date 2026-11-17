use ac_core::{
    events::RecordingSink,
    model::*,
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
