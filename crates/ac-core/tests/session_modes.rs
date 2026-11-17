//! S-PM-1 and S-PM-3: how freely the agent of a session may act without asking, kept per session.
use std::sync::Arc;

use ac_core::db::Db;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::hosts::HostService;
use ac_core::model::*;
use ac_core::projects::ProjectService;
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::sessions::SessionService;
use ac_core::settings::SettingsService;
use ac_core::CoreError;

struct World {
    svc: Arc<SessionService>,
    settings: Arc<SettingsService>,
    sink: Arc<RecordingSink>,
    project: Project,
    _dir: tempfile::TempDir,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let svc = SessionService::new(
        db,
        sink.clone(),
        Arc::new(NoopRuntime),
        settings.clone(),
        Arc::clone(&projects),
    );
    let project = projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    World {
        svc,
        settings,
        sink,
        project,
        _dir: dir,
    }
}

fn create(w: &World, agent: AgentKind, mode: SessionMode) -> Session {
    w.svc
        .create(CreateSessionInput {
            project_id: w.project.id.clone(),
            agent,
            mode,
            ..Default::default()
        })
        .unwrap()
}

// S-PM-1, S-PM-3
#[test]
fn a_new_chat_session_starts_in_the_mode_its_agent_defaults_to() {
    let w = world();
    assert_eq!(
        create(&w, AgentKind::Claude, SessionMode::Chat).permission_mode,
        PermissionMode::Ask,
        "nothing is changed until the user changes it"
    );
    w.settings
        .set(SettingsPatch {
            claude_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::AcceptEdits,
            }),
            codex_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::Bypass,
            }),
            ..Default::default()
        })
        .unwrap();
    let claude = create(&w, AgentKind::Claude, SessionMode::Chat);
    let codex = create(&w, AgentKind::Codex, SessionMode::Chat);
    assert_eq!(claude.permission_mode, PermissionMode::AcceptEdits);
    assert_eq!(codex.permission_mode, PermissionMode::Bypass);
    // a terminal has no agent to ask less of, whatever the defaults say
    assert_eq!(
        create(&w, AgentKind::Claude, SessionMode::Terminal).permission_mode,
        PermissionMode::Ask
    );
    // the defaults only apply to sessions created afterwards
    assert_eq!(
        w.svc.get(&claude.id).unwrap().permission_mode,
        PermissionMode::AcceptEdits
    );
}

// S-PM-1
#[test]
fn the_mode_is_stored_announced_and_read_back() {
    let w = world();
    let s = create(&w, AgentKind::Claude, SessionMode::Chat);
    let before = w.sink.events().len();
    let changed = w
        .svc
        .set_permission_mode(&s.id, PermissionMode::Plan)
        .unwrap();
    assert_eq!(changed.permission_mode, PermissionMode::Plan);
    assert_eq!(
        w.svc.get(&s.id).unwrap().permission_mode,
        PermissionMode::Plan
    );
    assert_eq!(
        w.svc
            .list()
            .unwrap()
            .iter()
            .find(|x| x.id == s.id)
            .unwrap()
            .permission_mode,
        PermissionMode::Plan
    );
    let announced: Vec<_> = w.sink.events()[before..]
        .iter()
        .filter_map(|e| match e {
            CoreEvent::SessionChanged(x) if x.id == s.id => Some(x.permission_mode),
            _ => None,
        })
        .collect();
    assert_eq!(announced, [PermissionMode::Plan]);
}

// S-PM-1
#[test]
fn a_mode_the_agent_cannot_have_is_refused_and_changes_nothing() {
    let w = world();
    let codex = create(&w, AgentKind::Codex, SessionMode::Chat);
    let terminal = create(&w, AgentKind::Claude, SessionMode::Terminal);
    let blank = create(&w, AgentKind::Blank, SessionMode::Terminal);
    let before = w.sink.events().len();
    for (id, mode) in [
        (&codex.id, PermissionMode::Plan),
        (&terminal.id, PermissionMode::Bypass),
        (&blank.id, PermissionMode::AcceptEdits),
    ] {
        let error = w.svc.set_permission_mode(id, mode).unwrap_err();
        assert!(matches!(error, CoreError::Invalid(_)), "{mode:?}: {error}");
        assert_eq!(w.svc.get(id).unwrap().permission_mode, PermissionMode::Ask);
    }
    assert!(matches!(
        w.svc
            .set_permission_mode("nope", PermissionMode::Ask)
            .unwrap_err(),
        CoreError::NotFound(_)
    ));
    assert_eq!(w.sink.events().len(), before, "a refusal announces nothing");
}

// S-PM-1
#[test]
fn setting_the_mode_it_already_has_announces_nothing() {
    let w = world();
    let s = create(&w, AgentKind::Claude, SessionMode::Chat);
    let before = w.sink.events().len();
    w.svc
        .set_permission_mode(&s.id, PermissionMode::Ask)
        .unwrap();
    assert_eq!(w.sink.events().len(), before);
}

// S-PM-3
#[test]
fn the_defaults_of_each_agent_are_kept_as_a_block_and_come_back() {
    let w = world();
    let saved = w
        .settings
        .set(SettingsPatch {
            codex_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::AcceptEdits,
            }),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        saved.codex_defaults.permission_mode,
        PermissionMode::AcceptEdits
    );
    assert_eq!(
        saved.claude_defaults.permission_mode,
        PermissionMode::Ask,
        "the other agent is left alone"
    );
    assert_eq!(
        w.settings.get().unwrap().codex_defaults,
        saved.codex_defaults
    );
}

// S-PM-3
#[test]
fn a_default_the_agent_cannot_have_is_refused() {
    let w = world();
    let error = w
        .settings
        .set(SettingsPatch {
            codex_defaults: Some(AgentDefaults {
                permission_mode: PermissionMode::Plan,
            }),
            ..Default::default()
        })
        .unwrap_err();
    assert!(matches!(error, CoreError::Invalid(_)), "{error}");
    assert_eq!(
        w.settings.get().unwrap().codex_defaults.permission_mode,
        PermissionMode::Ask
    );
}
