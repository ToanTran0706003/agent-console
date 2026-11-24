use ac_core::{
    events::{CoreEvent, RecordingSink},
    git::run_git,
    ledger::DEFAULT_LEDGER_TEMPLATE,
    model::*,
    sessions::runtime::NoopRuntime,
    testing::TestRepo,
    Core,
};
use std::sync::Arc;

fn setup() -> (
    ac_core::testing::TestDir,
    TestRepo,
    Core,
    Session,
    Arc<RecordingSink>,
) {
    let data = ac_core::testing::temp_dir();
    let sink = RecordingSink::new();
    let repo = TestRepo::new();
    let core = Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
    let p = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    core.projects
        .update(
            &p.id,
            ProjectPatch {
                config: Some(ProjectConfig {
                    ticket_pattern: Some(r"TICKET-\d+".into()),
                    ledger: Some(LedgerConfig {
                        path: "docs/LEDGER.md".into(),
                        template: DEFAULT_LEDGER_TEMPLATE.into(),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some("missing-ledger-test-agent.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id,
            name: Some("TICKET-12 gift".into()),
            agent: AgentKind::Blank,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    (data, repo, core, s, sink)
}

fn badge(core: &Core, sid: &str) -> LedgerBadge {
    core.ledger
        .badges()
        .unwrap()
        .into_iter()
        .find(|b| b.session_id == sid)
        .unwrap()
}

#[tokio::test]
async fn write_creates_file_and_marks_logged() {
    let (_data, repo, core, s, sink) = setup();
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    let body = "## TICKET-12 — Gift\n\n- **Tried, rejected**:\n  - A — evidence: B";
    let d = core.ledger.write(&r.draft.id, body).unwrap();
    assert_eq!(d.status, DraftStatus::Written);
    assert_eq!(d.body_md, body);
    assert!(d.written_at.is_some());
    assert_eq!(
        std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap(),
        format!("{body}\n")
    );
    assert!(!repo.path.join("docs/LEDGER.md.tmp").exists());
    let b = badge(&core, &s.id);
    assert!(b.logged && !b.not_logged);
    assert_eq!(b.tried, 1);
    assert!(sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::LedgerChanged(b) if b.session_id == s.id && b.logged)));
    assert_eq!(
        run_git(&repo.path, &["status", "--porcelain"])
            .unwrap()
            .trim(),
        "?? docs/"
    );
}

#[tokio::test]
async fn write_rereads_file_at_write_time() {
    let (_data, repo, core, s, _) = setup();
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    std::fs::create_dir_all(repo.path.join("docs")).unwrap();
    std::fs::write(
        repo.path.join("docs/LEDGER.md"),
        "# Ledger\r\n\r\n## TICKET-3 — hand edit\r\n",
    )
    .unwrap();
    core.ledger
        .write(&r.draft.id, "## TICKET-12 — Gift")
        .unwrap();
    let text = std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap();
    assert!(text.contains("## TICKET-3 — hand edit") && text.contains("## TICKET-12 — Gift"));
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(text.ends_with("\r\n") && !text.ends_with("\r\n\r\n"));
    // Rename must also replace an existing file, on Windows as well as Unix.
    core.ledger
        .write(&r.draft.id, "## TICKET-12 — edited")
        .unwrap();
    let text = std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap();
    assert!(text.contains("## TICKET-12 — edited") && !text.contains("## TICKET-12 — Gift"));
}

#[tokio::test]
async fn write_refuses_path_outside_root() {
    let (_data, _repo, core, s, _) = setup();
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    let mut config = core.projects.get(&s.project_id).unwrap().config;
    config.ledger.as_mut().unwrap().path = "../escape.md".into();
    core.db
        .conn()
        .execute(
            "UPDATE projects SET config_json=?1 WHERE id=?2",
            rusqlite::params![serde_json::to_string(&config).unwrap(), s.project_id],
        )
        .unwrap();
    assert_eq!(
        core.ledger
            .write(&r.draft.id, "## TICKET-12 — x")
            .unwrap_err()
            .to_string(),
        "Ledger path must stay inside the project folder"
    );
    let status: String = core
        .db
        .conn()
        .query_row(
            "SELECT status FROM ledger_drafts WHERE id=?1",
            [&r.draft.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "draft");
}

#[test]
fn done_unlogged_session_is_not_logged() {
    let (_data, _repo, core, s, _) = setup();
    assert!(!badge(&core, &s.id).not_logged);
    core.sessions
        .update(
            &s.id,
            SessionPatch {
                work_status: Some(WorkStatus::Done),
                ..Default::default()
            },
        )
        .unwrap();
    let b = badge(&core, &s.id);
    assert!(b.not_logged && !b.logged);
    core.db
        .conn()
        .execute(
            "UPDATE sessions SET state='done', work_status='in_progress' WHERE id=?1",
            [&s.id],
        )
        .unwrap();
    assert!(badge(&core, &s.id).not_logged);
    core.db
        .conn()
        .execute("UPDATE sessions SET ticket=NULL WHERE id=?1", [&s.id])
        .unwrap();
    assert!(!badge(&core, &s.id).not_logged);
}

#[tokio::test]
async fn discard_keeps_file_and_written_history() {
    let (_data, repo, core, s, _) = setup();
    core.sessions
        .update(
            &s.id,
            SessionPatch {
                work_status: Some(WorkStatus::Done),
                ..Default::default()
            },
        )
        .unwrap();
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    core.ledger.discard(&r.draft.id).unwrap();
    let status: String = core
        .db
        .conn()
        .query_row(
            "SELECT status FROM ledger_drafts WHERE id=?1",
            [&r.draft.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "discarded");
    assert!(!repo.path.join("docs/LEDGER.md").exists());
    assert!(badge(&core, &s.id).not_logged);
    let written = core.ledger.draft(&s.id, false).await.unwrap();
    core.ledger
        .write(&written.draft.id, "## TICKET-12 — Gift")
        .unwrap();
    let later = core.ledger.draft(&s.id, false).await.unwrap();
    core.ledger.discard(&later.draft.id).unwrap();
    assert!(badge(&core, &s.id).logged);
}

#[tokio::test]
async fn failed_atomic_write_keeps_original_and_draft() {
    let (_data, repo, core, s, _) = setup();
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    std::fs::create_dir_all(repo.path.join("docs/LEDGER.md.tmp")).unwrap();
    std::fs::write(repo.path.join("docs/LEDGER.md"), "# Original\n").unwrap();
    assert!(core
        .ledger
        .write(&r.draft.id, "## TICKET-12 — Gift")
        .is_err());
    assert_eq!(
        std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap(),
        "# Original\n"
    );
    assert!(!badge(&core, &s.id).logged);
}

// S-LG-6
#[test]
fn badges_use_exact_ticket_and_require_config() {
    let (_data, repo, core, s, _) = setup();
    std::fs::create_dir_all(repo.path.join("docs")).unwrap();
    std::fs::write(repo.path.join("docs/LEDGER.md"), "## TICKET-123\n- **Tried, rejected**: A\n\n## TICKET-12\n- **Tried, rejected**:\n  - A\n  - B\n").unwrap();
    assert_eq!(badge(&core, &s.id).tried, 2);
    core.projects
        .update(
            &s.project_id,
            ProjectPatch {
                config: Some(ProjectConfig::default()),
                ..Default::default()
            },
        )
        .unwrap();
    let b = badge(&core, &s.id);
    assert_eq!(b.tried, 0);
    assert!(!b.not_logged);
}
