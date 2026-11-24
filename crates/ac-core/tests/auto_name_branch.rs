// S-CW-7: a deleted session leaves its branch behind; auto-naming must not pick a name whose branch exists.
use ac_core::events::RecordingSink;
use ac_core::model::*;
use ac_core::names::CREATURES;
use ac_core::testing::{temp_dir, TestRepo};
use ac_core::Core;

#[test]
fn auto_name_skips_creatures_whose_branch_already_exists() {
    let d = temp_dir();
    let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let r = TestRepo::new();
    let p = core
        .projects
        .add(AddProjectInput {
            path: r.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    // Every plain creature name already has a left-over branch, as after deleted sessions.
    for c in CREATURES {
        r.branch(&format!("test-user/{c}"));
    }
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id.clone(),
            agent: AgentKind::Blank,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .expect("auto-named create must not collide with an existing branch");
    let branch = s.worktree.unwrap().branch;
    assert!(branch.ends_with("-2"), "got {branch}");
    assert_eq!(branch, format!("test-user/{}", s.creature));
    // The Core goes before the repo and data folders it still uses (locals drop in reverse order: `r` would go first).
    drop(core);
}
