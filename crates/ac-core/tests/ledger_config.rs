use ac_core::{events::RecordingSink, model::*, testing::TestRepo, Core};

fn setup() -> (Core, tempfile::TempDir, TestRepo, Project) {
    let data = tempfile::tempdir().unwrap();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    (core, data, repo, project)
}

// S-LG-1
#[test]
fn invalid_ticket_pattern_rejected() {
    let (core, _data, _repo, p) = setup();
    let err = core
        .projects
        .update(
            &p.id,
            ProjectPatch {
                config: Some(ProjectConfig {
                    ticket_pattern: Some(r"TICKET-(\d+".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("Invalid ticket pattern:"), "{err}");
}

// S-LG-1
#[test]
fn ledger_path_outside_root_is_rejected() {
    let (core, _data, _repo, p) = setup();
    for bad in ["../LEDGER.md", "C:\\LEDGER.md", "docs/../../x.md"] {
        let err = core
            .projects
            .update(&p.id, patch_ledger(bad))
            .unwrap_err()
            .to_string();
        assert_eq!(err, "Ledger path must stay inside the project folder");
    }
    assert!(core
        .projects
        .update(&p.id, patch_ledger("docs/LEDGER.md"))
        .is_ok());
}

fn patch_ledger(path: &str) -> ProjectPatch {
    ProjectPatch {
        config: Some(ProjectConfig {
            ledger: Some(LedgerConfig {
                path: path.into(),
                template: String::new(),
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn old_project_config_without_ledger_still_loads() {
    let cfg: ProjectConfig = serde_json::from_str(r#"{"branch_prefix":"git_username"}"#).unwrap();
    assert!(cfg.ledger.is_none());
}

#[test]
fn session_ticket_set_on_create_and_on_first_message() {
    let (core, _data, _repo, p) = setup();
    core.projects
        .update(
            &p.id,
            ProjectPatch {
                config: Some(ProjectConfig {
                    ticket_pattern: Some(r"TICKET-\d+".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![],
    );
    let input = |name| CreateSessionInput {
        project_id: p.id.clone(),
        name,
        ..Default::default()
    };
    let s = core
        .sessions
        .create(input(Some("TICKET-12 rounding".into())))
        .unwrap();
    assert_eq!(s.ticket.as_deref(), Some("TICKET-12"));
    let s2 = core.sessions.create(input(None)).unwrap();
    assert_eq!(s2.ticket, None);
    core.chat
        .send(&s2.id, "fix TICKET-40 please", vec![], false)
        .unwrap();
    assert_eq!(
        core.sessions.get(&s2.id).unwrap().ticket.as_deref(),
        Some("TICKET-40")
    );
}
