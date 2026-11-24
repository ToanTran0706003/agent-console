//! S-PM-1 and S-PM-3: how freely the agent of a session may act without asking, kept per session.

use ac_core::error::ErrorCode;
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
    db: Arc<Db>,
    svc: Arc<SessionService>,
    settings: Arc<SettingsService>,
    sink: Arc<RecordingSink>,
    project: Project,
    _dir: ac_core::testing::TestDir,
}

fn world() -> World {
    let dir = ac_core::testing::temp_dir();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    HostService::new(db.clone()).ensure_local().unwrap();
    let svc = SessionService::new(
        db.clone(),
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
        db,
        svc,
        settings,
        sink,
        project,
        _dir: dir,
    }
}

// S-TEAM-6
#[test]
fn worker_refuses_bypass() {
    let w = world();
    let lead = create(&w, AgentKind::Claude, SessionMode::Chat);
    for agent in [AgentKind::Claude, AgentKind::Codex] {
        let worker = create(&w, agent, SessionMode::Chat);
        w.db.conn()
            .execute(
                "UPDATE sessions SET team_role='worker', team_lead_id=?2 WHERE id=?1",
                rusqlite::params![worker.id, lead.id],
            )
            .unwrap();
        let before = w.sink.events().len();
        assert!(
            matches!(w.svc.set_permission_mode(&worker.id, PermissionMode::Bypass), Err(CoreError::Coded { code: ErrorCode::WorkerBypassRefused, detail } ) if detail == "a team worker never runs in bypass")
        );
        assert_eq!(
            w.svc.get(&worker.id).unwrap().permission_mode,
            PermissionMode::Ask
        );
        assert_eq!(w.sink.events().len(), before);
        assert_eq!(
            w.svc
                .set_permission_mode(&worker.id, PermissionMode::AcceptEdits)
                .unwrap()
                .permission_mode,
            PermissionMode::AcceptEdits
        );
    }
    assert_eq!(
        w.svc
            .set_permission_mode(&lead.id, PermissionMode::Bypass)
            .unwrap()
            .permission_mode,
        PermissionMode::Bypass
    );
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
        assert!(
            error.code() == ErrorCode::SessionModeUnavailable,
            "{mode:?}: {error}"
        );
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

// S-CX-1: Claude results carry a cumulative cost, including results of local commands.
#[test]
fn cumulative_cost_is_not_counted_twice_and_context_is_saved() {
    use ac_core::agents::event::AgentEvent;
    let w = world();
    let s = create(&w, AgentKind::Claude, SessionMode::Chat);
    for cost in [0.25, 0.25, 0.5] {
        w.svc
            .append_event(
                &s.id,
                AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: Some(cost),
                },
            )
            .unwrap();
    }
    assert_eq!(w.svc.get(&s.id).unwrap().cost_usd, Some(0.5));
    w.svc
        .append_event(
            &s.id,
            AgentEvent::ContextUsage {
                used_tokens: 84000,
                max_tokens: 200000,
                percent: 42.0,
            },
        )
        .unwrap();
    assert_eq!(
        w.svc.get(&s.id).unwrap().context_usage.unwrap().used_tokens,
        84000
    );
}
