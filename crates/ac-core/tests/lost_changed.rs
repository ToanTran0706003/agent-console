use std::sync::Arc;

use ac_core::{
    events::{CoreEvent, RecordingSink},
    model::SessionPatch,
    recovery::RestoreOutcome,
    sessions::{runtime::NoopRuntime, state::StateInput},
    Core,
};

fn lost_changes(sink: &RecordingSink) -> usize {
    sink.events()
        .iter()
        .filter(|event| matches!(event, CoreEvent::LostChanged))
        .count()
}

// S-UB-2
#[test]
fn lost_changed_on_detect_dismiss_restore() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
         INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','.','main');
         INSERT INTO hosts(id,kind,name,distro,enabled) VALUES ('wsl:fixture','wsl','Fixture','Fixture',1);
         INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path)
           VALUES ('w1','r','/srv/w1','b1','main','now','/srv/repo'), ('w2','r','/srv/w2','b2','main','now','/srv/repo');
         INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES
           ('s1','p','w1','wsl:fixture','s1','otter','claude','terminal','disconnected','now','now'),
           ('s2','p','w2','wsl:fixture','s2','otter','claude','terminal','disconnected','now','now');",
    ).unwrap();
    let recovery = core.recovery();
    let ids = [String::from("s1"), String::from("s2")];
    recovery.startup_stopped_for_test().unwrap();
    assert_eq!(recovery.lost_list().unwrap().len(), 2);
    assert_eq!(lost_changes(&sink), 1, "detecting two lost rows emits once");
    let event = sink
        .events()
        .into_iter()
        .find(|event| matches!(event, CoreEvent::LostChanged))
        .unwrap();
    assert_eq!(event.name(), "lost-changed");
    assert!(event.payload().is_null());
    recovery.startup_stopped_for_test().unwrap();
    assert_eq!(lost_changes(&sink), 1, "repeat detection emits nothing");

    recovery.lost_dismiss(&ids[..1]).unwrap();
    assert_eq!(recovery.lost_list().unwrap().len(), 1);
    assert_eq!(lost_changes(&sink), 2, "dismissing a lost row emits once");
    recovery.lost_dismiss(&ids[..1]).unwrap();
    assert_eq!(lost_changes(&sink), 2, "repeat dismissal emits nothing");

    let restored = recovery.restore_with(&ids, true, &|_, _| {
        assert_eq!(
            lost_changes(&sink),
            2,
            "restore must finish before emitting"
        );
        RestoreOutcome::Restored
    });
    assert!(restored
        .iter()
        .all(|r| r.outcome == RestoreOutcome::Restored));
    assert!(recovery.lost_entries(true).unwrap().is_empty());
    assert_eq!(lost_changes(&sink), 3, "restoring two lost rows emits once");
}

// S-UB-2
#[test]
fn no_lost_changed_on_plain_session_change() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
           VALUES ('s','p','local','Original','otter','claude','chat','sleeping','now','now');",
    ).unwrap();
    core.sessions
        .update(
            "s",
            SessionPatch {
                title: Some("Renamed".into()),
                note: Some("Updated note".into()),
                ..Default::default()
            },
        )
        .unwrap();
    core.sessions
        .set_state_input("s", StateInput::Woke)
        .unwrap();
    assert_eq!(
        sink.events()
            .iter()
            .filter(|event| matches!(event, CoreEvent::SessionChanged(_)))
            .count(),
        2
    );
    assert_eq!(lost_changes(&sink), 0);
}

// S-UB-2
#[test]
fn lifecycle_emits_when_it_records_and_clears_lost_rows() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    core.settings
        .set(
            serde_json::from_value(serde_json::json!({
                "worktree": { "auto_resume_on_restart": false }
            }))
            .unwrap(),
        )
        .unwrap();
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role)
           VALUES ('lead','p','local','Lead','otter','claude','chat','working','now','now','lead');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role,team_lead_id)
           VALUES ('worker','p','local','Worker','otter','claude','chat','working','now','now','worker','lead');",
    ).unwrap();
    core.sessions.recover_after_restart().unwrap();
    assert_eq!(core.recovery().lost_list().unwrap().len(), 2);
    assert_eq!(lost_changes(&sink), 1);
    core.sessions.recover_after_restart().unwrap();
    assert_eq!(lost_changes(&sink), 1);

    core.sessions
        .set_state_input("lead", StateInput::Woke)
        .unwrap();
    assert_eq!(core.recovery().lost_list().unwrap().len(), 1);
    assert_eq!(lost_changes(&sink), 2);
    core.sessions
        .set_state_input("lead", StateInput::Spawned)
        .unwrap();
    assert_eq!(lost_changes(&sink), 2);
}

fn team_fixture(core: &Core) {
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role)
           VALUES ('lead','p','local','Lead','otter','claude','chat','sleeping','now','now','lead');
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role,team_lead_id)
           VALUES ('worker','p','local','Worker','otter','claude','chat','sleeping','now','now','worker','lead');",
    ).unwrap();
}

// S-UB-2
#[test]
fn team_stop_emits_once_only_when_lost_members_exist() {
    let dir = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    team_fixture(&core);
    core.team.stop_all("lead").unwrap();
    assert_eq!(lost_changes(&sink), 0, "no lost members to clear");
    core.db.conn().execute_batch(
        "UPDATE sessions SET lost_reason='app_stopped' WHERE id='worker';
         INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role,team_lead_id,lost_reason)
           VALUES ('worker2','p','local','Worker2','otter','claude','terminal','sleeping','now','now','worker','lead','app_stopped');",
    ).unwrap();
    core.team.stop_all("lead").unwrap();
    assert!(core.recovery().lost_list().unwrap().is_empty());
    assert_eq!(
        lost_changes(&sink),
        1,
        "stop clears two lost rows in one event"
    );
    core.team.stop_all("lead").unwrap();
    assert_eq!(lost_changes(&sink), 1, "repeated stop emits nothing");
}
