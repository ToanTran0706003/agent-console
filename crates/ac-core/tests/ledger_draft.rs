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
    let r = core.ledger.draft(&s.id, false).await.unwrap();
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
        core.ledger
            .draft(&s.id, false)
            .await
            .unwrap_err()
            .to_string(),
        "Session has no ticket"
    );
    let (_data2, _repo2, core2, s2) = setup(false, true);
    assert_eq!(
        core2
            .ledger
            .draft(&s2.id, false)
            .await
            .unwrap_err()
            .to_string(),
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
    let error = core.ledger.draft(&session.id, false).await.unwrap_err();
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
    let draft = core.ledger.draft(&s.id, false);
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
    if let Ok(model) = fs::read_to_string("expected-model") {
        let mut expected = vec!["-p", "--output-format", "json", "--max-turns", "1", "--tools", "", "--strict-mcp-config"];
        if !model.is_empty() {
            expected.extend(["--model", model.as_str()]);
        }
        let matches = std::env::args().skip(1).eq(expected);
        fs::write("flags-match", if matches { "yes" } else { "no" }).unwrap();
    }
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
    let draft = core.ledger.draft(&session.id, false).await.unwrap();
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
    // signed in: the launch guard finds the login file by name (S-AC-17); nothing reads it
    std::fs::write(data.path().join(".credentials.json"), "").unwrap();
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
    let r = core.ledger.draft(&s.id, false).await.unwrap();
    assert_eq!(r.source, DraftSource::Agent);
    assert_eq!(r.note, None);
    assert_eq!(
        r.draft.body_md,
        "## TICKET-12 — TICKET-12 gift\n\n- **Fix**: confirmed"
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
    let failed = core.ledger.draft(&s.id, true).await.unwrap();
    assert_eq!(failed.source, DraftSource::Template);
    assert_eq!(
        failed.note.as_deref(),
        Some("Drafted from the template only: Draft agent reported an error.")
    );
    std::fs::write(cwd.join("response.json"), "not json").unwrap();
    assert_eq!(
        core.ledger.draft(&s.id, true).await.unwrap().source,
        DraftSource::Template
    );
}

fn draft_fixture<'a>(
    core: &Core,
    data: &std::path::Path,
    session: &'a Session,
) -> &'a std::path::Path {
    let exe = fake_program(data);
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(exe.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let cwd = std::path::Path::new(&session.cwd);
    std::fs::write(cwd.join("response.json"), r#"{"result":"first draft"}"#).unwrap();
    cwd
}

// S-LG-3
#[tokio::test]
async fn draft_command_has_no_tools_one_turn_and_model() {
    let (data, _repo, core, s) = setup(true, true);
    let cwd = draft_fixture(&core, data.path(), &s);
    let mut settings = core.settings.get().unwrap();
    settings.agents_launch.claude.args = "--max-turns 8 --tools Bash".into();
    for (configured, expected) in [(None, "haiku"), (Some("sonnet"), "sonnet"), (Some(""), "")] {
        if let Some(model) = configured {
            settings.source_control.ledger_model = model.into();
        }
        std::fs::write(cwd.join("expected-model"), expected).unwrap();
        ac_core::ledger::draft::run_draft("draft", None, &settings, cwd)
            .await
            .unwrap();
        assert!(
            std::fs::read_to_string(cwd.join("flags-match")).unwrap() == "yes",
            "expected fixed tool-free flags, one turn and the configured model"
        );
    }
    let legacy: ac_core::settings_blocks::SourceControlSettings =
        serde_json::from_value(serde_json::json!({"ai_enabled": false})).unwrap();
    assert_eq!(legacy.ledger_model, "haiku");
    assert!(!legacy.ai_enabled);
}

fn items(events: Vec<AgentEvent>) -> Vec<TranscriptItem> {
    events
        .into_iter()
        .enumerate()
        .map(|(i, event)| TranscriptItem {
            seq: i as i64 + 1,
            at: String::new(),
            event,
        })
        .collect()
}

fn tool_run(id: &str, ok: bool, input: &str, preview: &str) -> [AgentEvent; 2] {
    [
        AgentEvent::ToolStarted {
            id: id.into(),
            name: "Test".into(),
            input: serde_json::json!(input),
        },
        AgentEvent::ToolFinished {
            id: id.into(),
            ok,
            output_preview: preview.into(),
        },
    ]
}

// S-LG-3
#[test]
fn useful_lines_skip_noise() {
    use ac_core::ledger::draft::useful_lines;
    let mut events = vec![
        AgentEvent::UserMessage {
            text: "request".into(),
            attachments: vec![],
            steered: false,
        },
        AgentEvent::AssistantText {
            id: "a".into(),
            text: "answer".into(),
        },
        AgentEvent::Thinking {
            id: "a".into(),
            summary: Some("thinking noise".into()),
        },
        AgentEvent::AssistantDelta {
            id: "a".into(),
            delta: "delta noise".into(),
        },
        AgentEvent::TaskStep {
            task_id: "task".into(),
            id: "step".into(),
            tool: None,
            text: "step noise".into(),
            ok: Some(false),
            model: None,
        },
        AgentEvent::Notice {
            text: "notice".into(),
        },
        AgentEvent::Error {
            message: "error".into(),
        },
        AgentEvent::FileChanged {
            id: "file".into(),
            path: "file.txt".into(),
            kind: "modify".into(),
            diff: None,
        },
    ];
    events.extend(tool_run("success", true, "success input", "success output"));
    events.extend(tool_run(
        "failure",
        false,
        &"ế".repeat(500),
        "failure preview",
    ));
    let lines = useful_lines(&items(events));
    assert_eq!(
        lines.len(),
        6,
        "keep only user, agent, notice, error, file change and failed tool"
    );
    assert_eq!(
        &lines[..5],
        [
            "[user] request",
            "[agent] answer",
            "[notice] notice",
            "[error] error",
            "[file modify] file.txt"
        ]
    );
    let (input, preview) = lines[5]
        .strip_prefix("[tool Test] ")
        .unwrap()
        .split_once(" → failed: ")
        .unwrap();
    assert!(input.starts_with("\"ế"));
    assert!(input.chars().count() <= 300);
    assert_eq!(preview, "failure preview");
}

// S-LG-3
#[tokio::test]
async fn rejected_attempt_early_in_long_transcript_kept() {
    use ac_core::ledger::draft::useful_lines;
    use ac_core::testing::transcript_items;

    let (data, _repo, core, s) = setup(true, true);
    let cwd = draft_fixture(&core, data.path(), &s);
    {
        let failure = tool_run("early", false, "early attempt", "rejected at row ten");
        let mut conn = core.db.conn();
        let tx = conn.transaction().unwrap();
        let seq: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM transcript WHERE session_id=?1",
                [&s.id],
                |row| row.get(0),
            )
            .unwrap();
        let mut insert = tx
            .prepare("INSERT INTO transcript (session_id,seq,at,event_json) VALUES (?1,?2,'',?3)")
            .unwrap();
        for row in 1..=5_000 {
            let event = match row {
                9 => failure[0].clone(),
                10 => failure[1].clone(),
                4_000 => AgentEvent::ToolStarted {
                    id: "boundary".into(),
                    name: "PageBoundary".into(),
                    input: serde_json::json!("paired across pages"),
                },
                4_001 => AgentEvent::ToolFinished {
                    id: "boundary".into(),
                    ok: false,
                    output_preview: "attempt failed".into(),
                },
                _ => AgentEvent::AssistantDelta {
                    id: "delta".into(),
                    delta: "noise".into(),
                },
            };
            insert
                .execute(rusqlite::params![
                    s.id,
                    seq + row,
                    serde_json::to_string(&event).unwrap()
                ])
                .unwrap();
        }
        drop(insert);
        tx.commit().unwrap();
    }
    let draft = core.ledger.draft(&s.id, false).await.unwrap();
    assert_eq!(draft.source, DraftSource::Agent);
    let prompt = std::fs::read_to_string(cwd.join("prompt.txt")).unwrap();
    let actual: Vec<_> = prompt
        .split_once("<transcript>\n")
        .unwrap()
        .1
        .split_once("</transcript>")
        .unwrap()
        .0
        .lines()
        .collect();
    assert_eq!(
        actual,
        useful_lines(&transcript_items(&core.sessions, &s.id))
    );
    assert!(
        prompt.contains("rejected at row ten"),
        "early failure must reach the draft agent"
    );
    assert!(
        prompt.contains(r#"[tool PageBoundary] "paired across pages" → failed: attempt failed"#)
    );
}

// S-LG-3
#[test]
fn input_capped_at_40000_chars() {
    use ac_core::ledger::draft::{build_draft_prompt, DRAFT_INPUT_CHARS};
    let mut events = vec![AgentEvent::AssistantText {
        id: "failed".into(),
        text: "analysis of failed turn".into(),
    }];
    events.extend(tool_run(
        "failure",
        false,
        "attempt",
        "early failure evidence",
    ));
    for turn in 0..30 {
        events.push(AgentEvent::UserMessage {
            text: format!("request {turn}"),
            attachments: vec![],
            steered: false,
        });
        events.push(AgentEvent::AssistantText {
            id: turn.to_string(),
            text: format!("success {turn}: {}", "ế".repeat(1500)),
        });
        events.push(AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: None,
            output_tokens: None,
            cost_usd: None,
        });
    }
    let transcript = items(events);
    let prompt = build_draft_prompt(&transcript, "small diff", DEFAULT_LEDGER_TEMPLATE);
    assert!(
        prompt.chars().count() <= DRAFT_INPUT_CHARS,
        "complete input exceeds the 40,000-character cap"
    );
    assert!(prompt.contains("early failure evidence"));
    assert!(prompt.contains("analysis of failed turn"));
    assert!(!prompt.contains("success 0:"));
    assert!(prompt.contains("success 29:"));
    assert!(prompt.contains("small diff"));
    let prompt = build_draft_prompt(&transcript, &"ế".repeat(50_000), DEFAULT_LEDGER_TEMPLATE);
    assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
    assert!(prompt.contains("early failure evidence"));

    let failures = items(
        (0..50)
            .map(|i| AgentEvent::Error {
                message: format!("failure {i}: {}", "ế".repeat(2_000)),
            })
            .collect(),
    );
    let prompt = build_draft_prompt(&failures, "", DEFAULT_LEDGER_TEMPLATE);
    assert!(prompt.chars().count() <= DRAFT_INPUT_CHARS);
    assert!(prompt.contains(DEFAULT_LEDGER_TEMPLATE));
    for i in 0..50 {
        assert!(prompt.contains(&format!("[error] failure {i}:")));
    }
}

// S-LG-3
#[tokio::test]
async fn reopen_returns_pending_draft_without_call() {
    let (data, _repo, core, s) = setup(true, true);
    let cwd = draft_fixture(&core, data.path(), &s);
    let (first, concurrent) = tokio::join!(
        core.ledger.draft(&s.id, false),
        core.ledger.draft(&s.id, false),
    );
    let first = first.unwrap().draft;
    assert_eq!(concurrent.unwrap().draft.id, first.id);
    core.db
        .conn()
        .execute(
            "UPDATE ledger_drafts SET body_md='my edited draft' WHERE id=?1",
            [&first.id],
        )
        .unwrap();
    std::fs::remove_file(cwd.join("prompt.txt")).unwrap();
    let reopened = core.ledger.draft(&s.id, false).await.unwrap();
    assert_eq!(reopened.source, DraftSource::Saved);
    let reopened = reopened.draft;
    assert_eq!(reopened.id, first.id, "opening must reuse the pending row");
    assert_eq!(reopened.body_md, "my edited draft");
    assert!(
        !cwd.join("prompt.txt").exists(),
        "opening a pending draft must not invoke the agent"
    );
}

// S-LG-3
#[tokio::test]
async fn fresh_calls_again() {
    let (data, _repo, core, s) = setup(true, true);
    let cwd = draft_fixture(&core, data.path(), &s);
    let first = core.ledger.draft(&s.id, false).await.unwrap().draft;
    std::fs::remove_file(cwd.join("prompt.txt")).unwrap();
    std::fs::write(cwd.join("response.json"), r#"{"result":"second draft"}"#).unwrap();
    let fresh = core.ledger.draft(&s.id, true).await.unwrap().draft;
    assert_ne!(fresh.id, first.id);
    assert!(fresh.body_md.contains("second draft"));
    assert!(
        cwd.join("prompt.txt").exists(),
        "fresh must invoke the agent"
    );
    std::fs::remove_file(cwd.join("prompt.txt")).unwrap();
    let reopened = core.ledger.draft(&s.id, false).await.unwrap().draft;
    assert_eq!(
        reopened.id, fresh.id,
        "only fresh should replace the current pending draft"
    );
    assert!(!cwd.join("prompt.txt").exists());
}
