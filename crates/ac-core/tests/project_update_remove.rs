use ac_core::{
    events::RecordingSink,
    model::*,
    testing::{temp_dir, TestRepo},
    Core,
};

// S-SE-5: normalize the picker input at the persisted project boundary.
#[test]
fn g2b_linked_paths_normalize_and_keep_first() {
    let d = temp_dir();
    let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let (project, _) = two_projects(&core, d.path());
    let mut config = project.config;
    config.workflow.linked_paths = vec![
        " /shared ".into(),
        "shared".into(),
        "\\cache".into(),
        " .env ".into(),
    ];
    let updated = core
        .projects
        .update(
            &project.id,
            ProjectPatch {
                config: Some(config),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        updated.config.workflow.linked_paths,
        ["shared", "cache", ".env"]
    );
    for path in [
        " /../secret ",
        "\\..\\secret",
        "//host/share",
        "\\\\host\\share",
        "C:/absolute",
        "/C:/absolute",
        "/.git",
        "/a/../b",
        " ",
    ] {
        let mut config = updated.config.clone();
        config.workflow.linked_paths = vec![path.into()];
        assert!(
            core.projects
                .update(
                    &updated.id,
                    ProjectPatch {
                        config: Some(config),
                        ..Default::default()
                    }
                )
                .is_err(),
            "accepted {path:?}"
        );
        assert_eq!(core.projects.get(&updated.id).unwrap(), updated);
    }
}

// S-SE-5: project-scoped listing keeps the same traversal guard as session files.
#[test]
fn g2b_project_dir_list_subfolder_and_guards() {
    let d = temp_dir();
    let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let repo = TestRepo::new();
    std::fs::create_dir_all(repo.path.join("shared/nested")).unwrap();
    std::fs::write(repo.path.join("shared/value.txt"), "value").unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let entries = core.projects.dir_list(&project.id, "shared").unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry.kind))
            .collect::<Vec<_>>(),
        [
            ("shared/nested", FileKind::Dir),
            ("shared/value.txt", FileKind::File)
        ]
    );
    assert!(core
        .projects
        .dir_list(&project.id, "")
        .unwrap()
        .iter()
        .all(|entry| entry.name != ".git"));
    for path in ["..", "shared/../../", "C:/outside", "\\\\host\\share"] {
        assert!(
            core.projects.dir_list(&project.id, path).is_err(),
            "accepted {path}"
        );
    }
    assert!(matches!(
        core.projects.dir_list("unknown", ""),
        Err(ac_core::CoreError::NotFound(_))
    ));
}

// S-SB-8
#[test]
fn update_hide_colour_rename() {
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
    let p2 = core
        .projects
        .update(
            &p.id,
            ProjectPatch {
                hidden: Some(true),
                color: Some(PROJECT_COLORS[3].into()),
                name: Some("Renamed".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(p2.hidden);
    assert_eq!(p2.color, PROJECT_COLORS[3]);
    assert_eq!(p2.name, "Renamed");
    // S-SE-5: black is a valid custom project colour.
    assert_eq!(
        core.projects
            .update(
                &p.id,
                ProjectPatch {
                    color: Some("#000000".into()),
                    ..Default::default()
                }
            )
            .unwrap()
            .color,
        "#000000"
    );
}

// S-SE-5
#[test]
fn g2_custom_colours_normalize_and_invalid_colours_change_nothing() {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(d.path(), sink.clone()).unwrap();
    let (project, _) = two_projects(&core, d.path());
    for (input, expected) in [
        ("#ABC", "#aabbcc"),
        ("def", "#ddeeff"),
        ("A1b2C3", "#a1b2c3"),
        ("#012345", "#012345"),
    ] {
        assert_eq!(
            core.projects
                .update(
                    &project.id,
                    ProjectPatch {
                        color: Some(input.into()),
                        ..Default::default()
                    }
                )
                .unwrap()
                .color,
            expected
        );
    }
    let before = core.projects.get(&project.id).unwrap();
    let events = sink.events().len();
    // M20-T18: "" is no longer here; it is the explicit "no colour" (next test).
    for input in [
        "#12", "#1234", "1234567", "#ggg", "blue", " ", " #abc", "##abc",
    ] {
        assert!(
            core.projects
                .update(
                    &project.id,
                    ProjectPatch {
                        name: Some("changed".into()),
                        color: Some(input.into()),
                        ..Default::default()
                    }
                )
                .is_err(),
            "accepted {input:?}"
        );
        assert_eq!(core.projects.get(&project.id).unwrap(), before);
        assert_eq!(sink.events().len(), events);
    }
}

// S-SB-8, M20-T18: "" is the explicit "no colour". It is stored as it is, alone or with other fields, and a refused
// patch still changes nothing.
#[test]
fn update_accepts_an_empty_colour_as_no_colour() {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(d.path(), sink.clone()).unwrap();
    let (project, _) = two_projects(&core, d.path());
    let set = |patch: ProjectPatch| core.projects.update(&project.id, patch);
    let chosen = set(ProjectPatch {
        color: Some(PROJECT_COLORS[3].into()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(chosen.color, PROJECT_COLORS[3]);
    let cleared = set(ProjectPatch {
        color: Some(String::new()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(cleared.color, "");
    assert_eq!(core.projects.get(&project.id).unwrap().color, "");
    let both = set(ProjectPatch {
        name: Some("Quiet".into()),
        color: Some(String::new()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!((both.name.as_str(), both.color.as_str()), ("Quiet", ""));
    // Only the empty string is "no colour": a blank, a lone '#' and a word are still refused, and change nothing.
    let before = core.projects.get(&project.id).unwrap();
    let events = sink.events().len();
    for input in [" ", "#", "none", "transparent"] {
        assert!(
            set(ProjectPatch {
                name: Some("changed".into()),
                color: Some(input.into()),
                ..Default::default()
            })
            .is_err(),
            "accepted {input:?}"
        );
        assert_eq!(core.projects.get(&project.id).unwrap(), before);
        assert_eq!(sink.events().len(), events);
    }
    // A colour can be chosen again afterwards.
    let again = set(ProjectPatch {
        color: Some("#9c4f80".into()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(again.color, "#9c4f80");
}

// S-SE-5: workflow validation rolls back preceding fields and emits no change.
#[test]
fn g2_invalid_workflow_changes_nothing() {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(d.path(), sink.clone()).unwrap();
    let (project, _) = two_projects(&core, d.path());
    let events = sink.events().len();
    let mut config = project.config.clone();
    config.workflow.base_ref = Some("-x".into());
    assert!(core
        .projects
        .update(
            &project.id,
            ProjectPatch {
                name: Some("changed".into()),
                hidden: Some(true),
                config: Some(config),
                ..Default::default()
            }
        )
        .is_err());
    assert_eq!(core.projects.get(&project.id).unwrap(), project);
    assert_eq!(sink.events().len(), events);
}

// S-SE-5
#[cfg(windows)]
#[test]
fn g2_update_refuses_drive_dependent_worktree_roots() {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(d.path(), sink.clone()).unwrap();
    let (project, _) = two_projects(&core, d.path());
    let events = sink.events().len();
    for root in ["C:wt", "\\wt", "/wt"] {
        let mut config = project.config.clone();
        config.workflow.worktree_root = Some(root.into());
        let error = core
            .projects
            .update(
                &project.id,
                ProjectPatch {
                    name: Some("changed".into()),
                    config: Some(config),
                    ..Default::default()
                },
            )
            .expect_err("drive-dependent worktree root must be refused");
        assert!(error.to_string().contains("worktree_root"));
        assert_eq!(core.projects.get(&project.id).unwrap(), project);
        assert_eq!(sink.events().len(), events);
    }
}

// S-SB-8
#[test]
fn remove_project_removes_its_sessions_from_lists() {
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
    core.db
        .conn()
        .execute(
            "INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local','local','x')",
            [],
        )
        .unwrap();
    core.db
        .conn()
        .execute(
            "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
             VALUES ('s1', ?1, 'local', 't', 'triton', 'claude', 'chat', 'waiting_input', 'x', 'x')",
            [&p.id],
        )
        .unwrap();
    core.projects.remove(&p.id).unwrap();
    let n: i64 = core
        .db
        .conn()
        .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    assert!(r.path.join(".git").exists(), "disk untouched");
    assert!(core.projects.remove("nope").is_err());
}

// Extras beyond the plan.
fn two_projects(core: &Core, root: &std::path::Path) -> (Project, Project) {
    let (fa, fb) = (root.join("alpha"), root.join("beta"));
    std::fs::create_dir(&fa).unwrap();
    std::fs::create_dir(&fb).unwrap();
    let add = |p: &std::path::Path| {
        core.projects
            .add(AddProjectInput {
                path: p.to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0)
    };
    (add(&fa), add(&fb))
}

#[test]
fn rename_checks_names_and_a_failed_patch_changes_nothing() {
    let d = temp_dir();
    let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let (alpha, beta) = two_projects(&core, d.path());
    // same name in other letters is this project's own name: allowed
    let p = core
        .projects
        .update(
            &alpha.id,
            ProjectPatch {
                name: Some("  ALPHA ".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(p.name, "ALPHA", "trimmed");
    // another project's name, whatever the case: refused
    let err = core
        .projects
        .update(
            &beta.id,
            ProjectPatch {
                name: Some("alpha".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "A project named \"alpha\" already exists");
    // empty name, unknown id
    assert!(core
        .projects
        .update(
            &beta.id,
            ProjectPatch {
                name: Some("   ".into()),
                ..Default::default()
            }
        )
        .is_err());
    assert!(core
        .projects
        .update("nope", ProjectPatch::default())
        .is_err());
    // a patch with one good and one bad field applies neither
    let err = core.projects.update(
        &beta.id,
        ProjectPatch {
            hidden: Some(true),
            color: Some("red".into()),
            ..Default::default()
        },
    );
    assert!(err.is_err());
    assert!(!core.projects.get(&beta.id).unwrap().hidden);
}

#[test]
fn config_and_sort_persist_and_every_change_announces_the_list() {
    let d = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(d.path(), sink.clone()).unwrap();
    let (alpha, beta) = two_projects(&core, d.path());
    let before = sink.events().len();
    let config = ProjectConfig {
        branch_prefix: BranchPrefix::Custom("feature".into()),
        ticket_pattern: Some("STT-\\d+".into()),
        ledger: None,
        ..Default::default()
    };
    core.projects
        .update(
            &alpha.id,
            ProjectPatch {
                config: Some(config.clone()),
                sort: Some(10),
                ..Default::default()
            },
        )
        .unwrap();
    let listed = core.projects.list().unwrap();
    assert_eq!(
        listed.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["beta", "alpha"],
        "sort 10 puts alpha last"
    );
    assert_eq!(listed[1].config, config);
    core.projects.remove(&beta.id).unwrap();
    assert_eq!(core.projects.list().unwrap().len(), 1);
    let names: Vec<_> = sink.events()[before..].iter().map(|e| e.name()).collect();
    assert_eq!(names, ["projects-changed", "projects-changed"]);
}
