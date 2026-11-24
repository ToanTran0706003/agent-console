use ac_core::{
    agents::event::AgentEvent, events::RecordingSink, ledger::DEFAULT_LEDGER_TEMPLATE, model::*,
    testing::TestRepo, Core,
};

fn setup(configured: bool, ticket: bool) -> (ac_core::testing::TestDir, TestRepo, Core, Session) {
    let data = ac_core::testing::temp_dir();
    let repo = TestRepo::new();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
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
                    ledger: configured.then(|| LedgerConfig {
                        path: "docs/LEDGER.md".into(),
                        template: DEFAULT_LEDGER_TEMPLATE.into(),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: p.id,
            name: Some(if ticket { "TICKET-12 gift" } else { "gift" }.into()),
            agent: AgentKind::Blank,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    (data, repo, core, s)
}

// S-LG-3
#[tokio::test]
async fn draft_falls_back_to_template_when_agent_fails() {
    let (_data, repo, core, s) = setup(true, true);
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some("does-not-exist-claude.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let r = core.ledger.draft(&s.id).await.unwrap();
    assert_eq!(r.source, DraftSource::Template);
    assert!(r
        .note
        .unwrap()
        .starts_with("Drafted from the template only:"));
    assert!(r.draft.body_md.starts_with("## TICKET-12 — "));
    assert_eq!(r.draft.status, DraftStatus::Draft);
    let saved: String = core
        .db
        .conn()
        .query_row(
            "SELECT body_md FROM ledger_drafts WHERE id = ?1",
            [&r.draft.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(saved, r.draft.body_md);
    assert!(!repo.path.join("docs/LEDGER.md").exists());
}

// S-LG-3
#[tokio::test]
async fn draft_requires_ticket_and_config() {
    let (_data, _repo, core, s) = setup(true, false);
    assert_eq!(
        core.ledger.draft(&s.id).await.unwrap_err().to_string(),
        "Session has no ticket"
    );
    let (_data2, _repo2, core2, s2) = setup(false, true);
    assert_eq!(
        core2.ledger.draft(&s2.id).await.unwrap_err().to_string(),
        "Ledger is not configured for this project"
    );
}

// S-SE-5: legacy/corrupt settings cannot turn a positional base into a diff option.
#[tokio::test]
async fn r8_ledger_rejects_option_base_before_drafting() {
    let (_data, _repo, core, session) = setup(true, true);
    core.db
        .conn()
        .execute(
            "UPDATE worktrees SET base_ref='-R' WHERE id=?1",
            [&session.worktree.as_ref().unwrap().id],
        )
        .unwrap();
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some("missing-r8-cli.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let error = core.ledger.draft(&session.id).await.unwrap_err();
    assert_eq!(
        error.code(),
        ac_core::error::ErrorCode::GitRefStartsWithDash
    );
}

// S-LG-3: a busy DB must not stop the async runtime from polling timers.
#[tokio::test(flavor = "current_thread")]
async fn draft_database_collection_does_not_block_async_worker() {
    let (_data, _repo, core, s) = setup(true, true);
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some("missing-draft-cli.exe".into())),
            ..Default::default()
        })
        .unwrap();
    let db = core.db.clone();
    let (locked_tx, locked_rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let _lock = db.conn();
        locked_tx.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
    });
    locked_rx.recv().unwrap();
    let start = std::time::Instant::now();
    let draft = core.ledger.draft(&s.id);
    let timer = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        start.elapsed()
    };
    let (result, elapsed) = tokio::join!(draft, timer);
    holder.join().unwrap();
    result.unwrap();
    assert!(
        elapsed < std::time::Duration::from_millis(400),
        "DB collection blocked the async worker for {elapsed:?}"
    );
}

#[test]
fn transcript_tail_is_bounded_and_does_not_mark_seen() {
    let (_data, _repo, core, s) = setup(true, true);
    for i in 0..5 {
        core.sessions
            .append_event(
                &s.id,
                AgentEvent::Notice {
                    text: i.to_string(),
                },
            )
            .unwrap();
    }
    let items = core.sessions.transcript_tail(&s.id, 2).unwrap();
    // The last seq depends on what session creation already wrote; the tail is the last two, in order.
    let last = items.last().unwrap().seq;
    assert_eq!(
        items.iter().map(|i| i.seq).collect::<Vec<_>>(),
        [last - 1, last]
    );
    assert!(core.sessions.get(&s.id).unwrap().unread);
    assert!(core.sessions.transcript_tail(&s.id, 0).unwrap().is_empty());
}

// A tiny standalone fake, compiled into the test's temporary directory. Never invokes Claude.
fn fake_program(dir: &std::path::Path) -> std::path::PathBuf {
    let src = dir.join("fake_draft.rs");
    let exe = dir.join(if cfg!(windows) {
        "fake_draft.exe"
    } else {
        "fake_draft"
    });
    std::fs::write(
        &src,
        r#"
use std::{fs, io::{self, Read}};
fn main() {
    if std::env::args().any(|arg| arg == "--descendant") {
        fs::write("descendant.pid", std::process::id().to_string()).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        return;
    }
    let mut prompt = String::new();
    io::stdin().read_to_string(&mut prompt).unwrap();
    if std::path::Path::new("fail-with-stderr").exists() {
        eprintln!("sk-test-SECRET-123");
        std::process::exit(1);
    }
    if std::path::Path::new("spawn-descendant").exists() {
        fs::write("root.pid", std::process::id().to_string()).unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.arg("--descendant");
        #[cfg(windows)] {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        child.spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !std::path::Path::new("allow-root-exit").exists() {
            assert!(std::time::Instant::now() < deadline, "test did not release the root");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    fs::write("prompt.txt", prompt).unwrap();
    fs::write("args.txt", std::env::args().skip(1).collect::<Vec<_>>().join("\n")).unwrap();
    fs::write("account.txt", std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default()).unwrap();
    print!("{}", fs::read_to_string("response.json").unwrap());
}

"#,
    )
    .unwrap();
    let output = ac_core::proc::cmd("rustc")
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    exe
}

async fn assert_private_draft_failure(response: Option<&str>, expected: &str) {
    assert_private_draft_failure_coded(
        response,
        expected,
        ac_core::error::ErrorCode::DraftAgentFailed,
    )
    .await;
}

async fn assert_private_draft_failure_coded(
    response: Option<&str>,
    expected: &str,
    code: ac_core::error::ErrorCode,
) {
    let (data, _repo, core, session) = setup(true, true);
    let exe = fake_program(data.path());
    let settings = core
        .settings
        .set(SettingsPatch {
            claude_path: Some(Some(exe.to_string_lossy().into_owned())),
            ..Default::default()
        })
        .unwrap();
    let cwd = std::path::Path::new(&session.cwd);
    if let Some(response) = response {
        std::fs::write(cwd.join("response.json"), response).unwrap();
    } else {
        std::fs::write(cwd.join("fail-with-stderr"), "").unwrap();
    }
    let error = ac_core::ledger::draft::run_draft("draft", None, &settings, cwd)
        .await
        .unwrap_err();
    let detail = error.to_string();
    let ipc = ac_core::error::ipc_error(&error);
    let draft = core.ledger.draft(&session.id).await.unwrap();
    assert_eq!(draft.source, DraftSource::Template);
    let note = draft.note.unwrap();
    for (surface, value) in [("detail", &detail), ("IPC", &ipc), ("note", &note)] {
        assert!(
            !value.contains("sk-test-SECRET-123"),
            "draft {surface} leaked process output"
        );
    }
    assert_eq!(error.code(), code);
    assert_eq!(detail, expected);
    assert_eq!(
        ipc,
        ac_core::error::ipc_error(&ac_core::CoreError::coded(code, expected))
    );
    assert_eq!(note, format!("Drafted from the template only: {expected}"));
}

// S-LG-3 / S-GL-13
#[tokio::test]
async fn stderr_is_private_on_draft_exit() {
    assert_private_draft_failure(None, "Draft agent failed (exit code 1).").await;
}

// S-LG-3 / S-GL-13
#[tokio::test]
async fn stderr_is_private_on_draft_error_result() {
    assert_private_draft_failure(
        Some(r#"{"is_error":true,"result":"sk-test-SECRET-123"}"#),
        "Draft agent reported an error.",
    )
    .await;
}

// S-LG-3 / S-GL-13: a parse error of the agent's stdout never quotes what it printed.
#[tokio::test]
async fn stdout_is_private_on_draft_invalid_json() {
    assert_private_draft_failure_coded(
        Some("sk-test-SECRET-123 {"),
        "Draft agent returned invalid JSON.",
        ac_core::error::ErrorCode::InvalidDraftAgentJson,
    )
    .await;
}

// S-LG-3: cancellation owns the entire draft CLI tree, even when output pipes survive the root.
#[cfg(windows)]
#[tokio::test]
async fn cancelling_draft_ends_descendants() {
    use ac_core::testing::{running_process, wait_for_process_exit, wait_for_process_exit_within};
    use std::time::{Duration, Instant};
    let dir = ac_core::testing::temp_dir();
    let exe = fake_program(dir.path());
    std::fs::write(dir.path().join("spawn-descendant"), "").unwrap();
    std::fs::write(dir.path().join("response.json"), r#"{"result":"draft"}"#).unwrap();
    let cwd = dir.path().to_owned();
    let task = tokio::spawn(async move {
        let settings = Settings {
            claude_path: Some(exe.to_string_lossy().into_owned()),
            ..Default::default()
        };
        ac_core::ledger::draft::run_draft("draft", None, &settings, &cwd).await
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    // the file appears before its content: wait for a whole pid, not for the file
    let pid: u32 = loop {
        let text = std::fs::read_to_string(dir.path().join("descendant.pid")).unwrap_or_default();
        if let Ok(pid) = text.trim().parse() {
            break pid;
        }
        assert!(
            Instant::now() < deadline && !task.is_finished(),
            "draft fixture did not start"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let descendant = running_process(pid);
    let root_pid = std::fs::read_to_string(dir.path().join("root.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let root = running_process(root_pid);
    std::fs::write(dir.path().join("allow-root-exit"), "").unwrap();
    wait_for_process_exit(&root);
    assert!(
        !task.is_finished(),
        "the descendant still holds the output pipes"
    );
    task.abort();
    let _ = task.await;
    // S-LG: the descendant ends within 1 s of the cancel.
    wait_for_process_exit_within(&descendant, 1_000);
}

// S-LG-3
#[tokio::test]
async fn agent_draft_uses_json_stdin_worktree_and_default_account() {
    let (data, _repo, core, s) = setup(true, true);
    let exe = fake_program(data.path());
    let account = core
        .accounts
        .add(
            Provider::Claude,
            "default",
            Some(data.path().to_str().unwrap()),
        )
        .unwrap();
    core.accounts.set_default(&account.id).unwrap();
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(exe.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let cwd = std::path::Path::new(&s.cwd);
    std::fs::write(
        cwd.join("response.json"),
        serde_json::json!({"is_error":false,"result":"- **Fix**: confirmed"}).to_string(),
    )
    .unwrap();
    core.sessions
        .append_event(
            &s.id,
            AgentEvent::UserMessage {
                text: "fix gift".into(),
                attachments: vec![],
                steered: false,
            },
        )
        .unwrap();
    let r = core.ledger.draft(&s.id).await.unwrap();
    assert_eq!(r.source, DraftSource::Agent);
    assert_eq!(r.note, None);
    assert_eq!(
        r.draft.body_md,
        "## TICKET-12 — TICKET-12 gift\n\n- **Fix**: confirmed"
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("args.txt")).unwrap(),
        "-p\n--output-format\njson"
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("account.txt")).unwrap(),
        data.path().to_str().unwrap()
    );
    let prompt = std::fs::read_to_string(cwd.join("prompt.txt")).unwrap();
    assert!(prompt.contains("[user] fix gift"));
    assert!(prompt.contains("## TICKET-12 — TICKET-12 gift"));
    assert!(prompt.contains(" + uncommitted changes"));
    std::fs::write(
        cwd.join("response.json"),
        r#"{"is_error":true,"result":"draft denied"}"#,
    )
    .unwrap();
    let failed = core.ledger.draft(&s.id).await.unwrap();
    assert_eq!(failed.source, DraftSource::Template);
    assert_eq!(
        failed.note.as_deref(),
        Some("Drafted from the template only: Draft agent reported an error.")
    );
    std::fs::write(cwd.join("response.json"), "not json").unwrap();
    assert_eq!(
        core.ledger.draft(&s.id).await.unwrap().source,
        DraftSource::Template
    );
}
