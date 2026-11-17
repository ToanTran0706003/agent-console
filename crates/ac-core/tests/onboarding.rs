// S-OB-1, S-OB-2: the welcome flow is for the first run only, and finishing it is remembered.
use ac_core::{
    events::RecordingSink,
    model::*,
    testing::{temp_dir, TestRepo},
    Core,
};

fn done(core: &Core) -> bool {
    core.settings.get().unwrap().onboarding_done
}

// S-OB-1
#[test]
fn a_new_install_has_not_done_the_welcome_flow_and_finishing_is_remembered() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert!(!done(&core));
    core.settings
        .set(SettingsPatch {
            onboarding_done: Some(true),
            ..Default::default()
        })
        .unwrap();
    drop(core);
    assert!(done(&Core::open(dir.path(), RecordingSink::new()).unwrap()));
}

// S-OB-2
#[test]
fn an_install_that_already_has_a_project_or_an_account_is_not_a_first_run() {
    let with_project = temp_dir();
    let core = Core::open(with_project.path(), RecordingSink::new()).unwrap();
    let repo = TestRepo::new();
    core.projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap();
    assert!(!done(&core), "nothing marks it while the app runs");
    drop(core);
    assert!(done(
        &Core::open(with_project.path(), RecordingSink::new()).unwrap()
    ));

    let with_account = temp_dir();
    let core = Core::open(with_account.path(), RecordingSink::new()).unwrap();
    core.accounts.add(Provider::Codex, "work", None).unwrap();
    drop(core);
    assert!(done(
        &Core::open(with_account.path(), RecordingSink::new()).unwrap()
    ));
}
