//! M15-T06: the switch of agent in a session (S-SW-1, S-SW-3, S-SW-4, S-SW-9, S-SW-10). Batch files answer the health and
//! sign-in checks; the fake agent plays Claude and Codex from the short replays below. No real CLI starts.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ac_core::agent_switch::model::{
    HandoffLabels, SwitchAgentInput, SwitchBlock, SwitchResult, SwitchTarget,
};
use ac_core::agents::event::AgentEvent;
use ac_core::events::RecordingSink;
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, PermissionMode, Provider, Session,
    SessionMode, SessionPatch, SessionState, SettingsPatch,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::sessions::state::StateInput;
use ac_core::testing::{temp_dir, transcript_items, TestDir, TestRepo};
use ac_core::{Core, CoreError};
use serde_json::{json, Value};

/// One fake agent: the replay it plays, what it read on stdin, its arguments and the login folder it was given.
struct Fake {
    replay: PathBuf,
    stdin: PathBuf,
    args: PathBuf,
    folder: PathBuf,
}

impl Fake {
    fn new(dir: &Path, name: &str) -> Fake {
        Fake {
            replay: dir.join(format!("{name}-replay.jsonl")),
            stdin: dir.join(format!("{name}-stdin.jsonl")),
            args: dir.join(format!("{name}-args.json")),
            folder: dir.join(format!("{name}-folder.txt")),
        }
    }

    fn env(&self) -> Vec<(String, String)> {
        [
            ("AC_FAKE_FIXTURE", &self.replay),
            ("AC_FAKE_LOG", &self.stdin),
            ("AC_FAKE_ARGS_LOG", &self.args),
            ("AC_FAKE_ENV_LOG", &self.folder),
        ]
        .into_iter()
        .map(|(key, path)| (key.into(), path.to_string_lossy().into_owned()))
        .collect()
    }

    /// What the next start of this agent plays.
    fn play(&self, replay: &str) {
        std::fs::write(&self.replay, replay).unwrap();
    }

    fn stdin(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.stdin)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// The arguments of the last start.
    fn args(&self) -> Vec<String> {
        serde_json::from_slice(&std::fs::read(&self.args).unwrap()).unwrap()
    }

    /// The last start's arguments hold `pair`, one after the other. False while the file is not there yet.
    fn has_args(&self, pair: [&str; 2]) -> bool {
        std::fs::read(&self.args)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
            .is_some_and(|args| args.windows(2).any(|w| w == pair))
    }
}

fn row(direction: &str, msg: Value) -> String {
    json!({ "_dir": direction, "msg": msg }).to_string()
}

/// Claude: answers `initialize` with its models (ready), plays one turn that names conversation `conversation` when a
/// user line comes, then waits for an `interrupt` that never comes.
fn claude_replay(conversation: &str) -> String {
    [
        row(
            "host->cli",
            json!({"type":"control_request","request":{"subtype":"initialize"}}),
        ),
        row(
            "cli->host",
            json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1",
                "response":{"commands":[],"models":[{"value":"default","displayName":"Default"}]}}}),
        ),
        row("host->cli", json!({"type":"user"})),
        row(
            "cli->host",
            json!({"type":"system","subtype":"init","session_id":conversation,"model":"claude-fake"}),
        ),
        row(
            "cli->host",
            json!({"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":conversation}),
        ),
        row(
            "host->cli",
            json!({"type":"control_request","request":{"subtype":"interrupt"}}),
        ),
    ]
    .join("\n")
}

/// Claude as above, but its turn never ends: no `result` comes.
fn claude_replay_unfinished(conversation: &str) -> String {
    claude_replay(conversation)
        .lines()
        .filter(|line| !line.contains(r#""type":"result""#))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Codex: answers `initialize` and the thread (started or resumed) as `thread` (ready), then plays one turn per
/// `turn/start`, `turns` times, then waits for a `turn/interrupt` that never comes.
fn codex_replay(thread: &str, turns: usize) -> String {
    let mut rows = vec![
        row("host->cli", json!({"method":"initialize"})),
        row("cli->host", json!({"id":1,"result":{"userAgent":"fake"}})),
        row(
            "cli->host",
            json!({"id":2,"result":{"thread":{"id":thread}}}),
        ),
    ];
    for turn in 0..turns {
        let id = format!("turn-{turn}");
        rows.push(row("host->cli", json!({"method":"turn/start"})));
        rows.push(row(
            "cli->host",
            json!({"id":100 + turn,"result":{"turn":{"id":id}}}),
        ));
        rows.push(row(
            "cli->host",
            json!({"method":"turn/completed","params":{"turn":{"id":id,"status":"completed"}}}),
        ));
    }
    rows.push(row("host->cli", json!({"method":"turn/interrupt"})));
    rows.join("\n")
}

/// A batch file that answers like the CLI `name`: its version, and that someone is logged in. Never a real CLI.
fn fake_cli(dir: &Path, name: &str) -> String {
    let answer = if name == "claude" {
        r#"if "%1 %2"=="auth status" (echo {"loggedIn":true,"authMethod":"claude.ai","email":"a@example.com"}& exit /b 0)"#
    } else {
        r#"if "%1 %2"=="login status" (echo Logged in using ChatGPT 1>&2& exit /b 0)"#
    };
    let path = dir.join(format!("{name}.cmd"));
    std::fs::write(
        &path,
        format!(
            "@echo off\r\nif \"%1\"==\"--version\" (echo 9.9.9& exit /b 0)\r\nif \"%1\"==\"app-server\" exit /b 1\r\n\
             {answer}\r\nexit /b 2\r\n"
        ),
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

/// A chat session of `agent` on a temp repo whose first turn is done (WaitingInput, conversation "claude-1" or
/// "codex-1"). Both CLIs are signed in. The core is shut down before the folders go.
struct Rig {
    core: Core,
    session: Session,
    claude: Fake,
    codex: Fake,
    data: TestDir,
    _cli: TestDir,
    _repo: TestRepo,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

fn rig(agent: AgentKind) -> Rig {
    let rig = rig_playing(agent, &claude_replay("claude-1"));
    rig.wait_turns("the first turn", 1);
    rig
}

/// `rig` before its first turn is over: the Claude agent plays `claude_plays` (the first turn of a Codex session is the Codex
/// replay's).
fn rig_playing(agent: AgentKind, claude_plays: &str) -> Rig {
    let data = temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let cli = temp_dir();
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(fake_cli(cli.path(), "claude"))),
            codex_path: Some(Some(fake_cli(cli.path(), "codex"))),
            ..Default::default()
        })
        .unwrap();
    let claude = Fake::new(data.path(), "claude");
    let codex = Fake::new(data.path(), "codex");
    claude.play(claude_plays);
    codex.play(&codex_replay("codex-1", 1));
    let program: PathBuf = env!("CARGO_BIN_EXE_fake-agent").into();
    core.chat
        .set_test_program(AgentKind::Claude, program.clone(), claude.env());
    core.chat
        .set_test_program(AgentKind::Codex, program, codex.env());
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    core.chat
        .send(&session.id, "Sửa lỗi đăng nhập", vec![], false)
        .unwrap();
    Rig {
        core,
        session,
        claude,
        codex,
        data,
        _cli: cli,
        _repo: repo,
    }
}

impl Rig {
    fn id(&self) -> &str {
        &self.session.id
    }

    fn get(&self) -> Session {
        self.core.sessions.get(self.id()).unwrap()
    }

    fn wait(&self, what: &str, done: impl Fn(&Session) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !done(&self.get()) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// How many turns of the session's agents have ended: `TurnCompleted` rows in the transcript.
    fn turns(&self) -> usize {
        self.events()
            .iter()
            .filter(|event| matches!(event, AgentEvent::TurnCompleted { .. }))
            .count()
    }

    /// Waits until turn number `turns` of the session has ended and its agent's callback is done with it.
    /// `WaitingInput` alone is not the end of a turn: a starting agent is ready (`WaitingInput`) before it is sent
    /// anything. Writing the `TurnCompleted` row moves the state at once, but the callback then applies the same event to
    /// the state a second time, still under the agent's state lock: a test that acts in between has its `Working`
    /// put back to `WaitingInput`. `is_running` takes that lock, so it returns when the callback is done.
    fn wait_turns(&self, what: &str, turns: usize) {
        self.wait(what, |s| {
            s.state == SessionState::WaitingInput && self.turns() >= turns
        });
        self.core.chat.is_running(self.id());
    }

    fn wait_for(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn switch(&self, agent: AgentKind, brief: &str) -> SwitchResult {
        self.switch_to(
            SwitchTarget {
                agent,
                account_id: None,
            },
            brief,
        )
    }

    fn switch_to(&self, target: SwitchTarget, brief: &str) -> SwitchResult {
        self.core
            .switch_agent(
                self.id(),
                SwitchAgentInput {
                    target,
                    brief: brief.into(),
                    remind_on_reset: false,
                },
            )
            .unwrap()
    }

    fn events(&self) -> Vec<AgentEvent> {
        transcript_items(&self.core.sessions, self.id())
            .into_iter()
            .map(|item| item.event)
            .collect()
    }

    fn notices(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::Notice { text } if text.starts_with("notice.sw_") => Some(text),
                _ => None,
            })
            .collect()
    }

    fn dividers(&self) -> Vec<AgentEvent> {
        self.events()
            .into_iter()
            .filter(|event| matches!(event, AgentEvent::AgentSwitched { .. }))
            .collect()
    }

    /// The parked conversations: (agent, account key, agent_ref, model, effort, permission mode).
    #[allow(clippy::type_complexity)]
    fn parked(
        &self,
    ) -> Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> {
        let conn = self.core.db.conn();
        let mut statement = conn
            .prepare(
                "SELECT agent, account_key, agent_ref, model, effort, permission_mode FROM session_conversations
                 WHERE session_id = ?1 ORDER BY agent, account_key",
            )
            .unwrap();
        let rows = statement
            .query_map([self.id()], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    /// The handoff rows: (to agent, resumed, text, state).
    fn handoffs(&self) -> Vec<(String, bool, String, String)> {
        let conn = self.core.db.conn();
        let mut statement = conn
            .prepare(
                "SELECT to_agent, resumed, text, state FROM handoffs WHERE session_id = ?1 ORDER BY created_at, rowid",
            )
            .unwrap();
        let rows = statement
            .query_map([self.id()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    fn agent_ref(&self) -> Option<String> {
        self.core.sessions.agent_ref(self.id()).unwrap()
    }

    /// Codex `turn/start` lines, by their first text input.
    fn codex_turns(&self) -> Vec<String> {
        self.codex
            .stdin()
            .into_iter()
            .filter(|line| line["method"] == "turn/start")
            .map(|line| {
                line["params"]["input"][0]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }
}

fn labels() -> HandoffLabels {
    HandoffLabels {
        original_request: "Yêu cầu gốc".into(),
        done_by: "Đã làm ({agent})".into(),
        changes: "Thay đổi".into(),
        next_step: "Việc tiếp theo".into(),
        since_other: "Trong lúc đó {agent} đã làm".into(),
        ran: "Đã chạy {n} lệnh, sửa {m} file".into(),
        uncommitted: "Chưa commit: {staged} đã stage, {changed} đã sửa, {untracked} chưa theo dõi"
            .into(),
    }
}

/// Every file under `dir`, with its bytes.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(snapshot(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap();
            files.push((path, bytes));
        }
    }
    files.sort();
    files
}

fn assert_unchanged(r: &Rig, before: &Session, events: usize) {
    let after = r.get();
    assert_eq!(after.agent, before.agent);
    assert_eq!(after.state, before.state);
    assert!(r.parked().is_empty());
    assert!(r.handoffs().is_empty());
    assert_eq!(r.events().len(), events);
}

// S-SW-3
#[test]
fn switch_refused_while_working() {
    let r = rig(AgentKind::Claude);
    let before = r
        .core
        .sessions
        .set_state_input(r.id(), StateInput::UserSent)
        .unwrap();
    let events = r.events().len();
    assert_eq!(
        r.switch(AgentKind::Codex, "Phiếu"),
        SwitchResult::Refused {
            block: SwitchBlock::Working
        }
    );
    assert_unchanged(&r, &before, events);
}

// S-SW-3
#[test]
fn switch_refused_with_open_ask() {
    let r = rig(AgentKind::Claude);
    r.core
        .sessions
        .set_state_input(r.id(), StateInput::UserSent)
        .unwrap();
    let before = r
        .core
        .sessions
        .set_state_input(r.id(), StateInput::InteractiveWait)
        .unwrap();
    assert_eq!(before.state, SessionState::NeedsPermission);
    let events = r.events().len();
    assert_eq!(
        r.switch(AgentKind::Codex, "Phiếu"),
        SwitchResult::Refused {
            block: SwitchBlock::AskOpen
        }
    );
    assert_unchanged(&r, &before, events);
}

// S-SW-3
#[test]
fn switch_refused_while_starting() {
    let r = rig(AgentKind::Claude);
    let before = r
        .core
        .sessions
        .set_state_input(r.id(), StateInput::Spawned)
        .unwrap();
    assert_eq!(before.state, SessionState::Starting);
    let events = r.events().len();
    assert_eq!(
        r.switch(AgentKind::Codex, "Phiếu"),
        SwitchResult::Refused {
            block: SwitchBlock::Starting
        }
    );
    assert_unchanged(&r, &before, events);
}

// S-SW-4: an edited brief is at most 64 KiB (UTF-8 bytes); a longer one changes nothing.
#[test]
fn switch_refuses_a_brief_over_64_kib() {
    let r = rig(AgentKind::Claude);
    let before = r.get();
    let events = r.events().len();
    let error = r
        .core
        .switch_agent(
            r.id(),
            SwitchAgentInput {
                target: SwitchTarget {
                    agent: AgentKind::Codex,
                    account_id: None,
                },
                brief: "đ".repeat(32 * 1024 + 1),
                remind_on_reset: false,
            },
        )
        .unwrap_err();
    assert!(
        matches!(&error, CoreError::Invalid(m) if m.contains("64 KiB")),
        "{error:?}"
    );
    assert_unchanged(&r, &before, events);
}

// S-SW-1, S-SW-3: a sleeping session wakes with the new agent; the session row, its worktree and its transcript stay,
// and the switch itself adds one row.
#[test]
fn switch_keeps_id_worktree_branch_transcript() {
    let r = rig(AgentKind::Codex);
    r.core
        .sessions
        .update(
            r.id(),
            SessionPatch {
                note: Some("Ghi chú của phiên".into()),
                ..Default::default()
            },
        )
        .unwrap();
    r.core
        .db
        .conn()
        .execute(
            "UPDATE sessions SET ticket = 'AC-42' WHERE id = ?1",
            [r.id()],
        )
        .unwrap();
    r.core.sleep_session(r.id()).unwrap();
    r.wait_for("the exit of the slept agent", || {
        r.events()
            .iter()
            .any(|event| matches!(event, AgentEvent::Exited { .. }))
    });
    let before = r.get();
    let transcript = transcript_items(&r.core.sessions, r.id());
    let switched = r.switch(AgentKind::Claude, "");
    let SwitchResult::Switched {
        session,
        handoff_id,
    } = switched
    else {
        panic!("{switched:?}");
    };
    assert_eq!(handoff_id, None);
    assert_eq!(session.id, before.id);
    assert_eq!(session.agent, AgentKind::Claude);
    assert_eq!(session.cwd, before.cwd);
    assert_eq!(
        session.worktree.as_ref().map(|w| &w.branch),
        before.worktree.as_ref().map(|w| &w.branch)
    );
    assert!(before.worktree.is_some());
    assert_eq!(session.ticket.as_deref(), Some("AC-42"));
    assert_eq!(session.note, before.note);
    assert_eq!(session.title, before.title);
    let after = transcript_items(&r.core.sessions, r.id());
    assert_eq!(after.len(), transcript.len() + 1);
    assert_eq!(after[..transcript.len()], transcript[..]);
    assert!(matches!(
        after.last().unwrap().event,
        AgentEvent::AgentSwitched { .. }
    ));
    assert!(r.core.chat.is_running(r.id()));
}

// S-SW-1, S-SW-7: Claude → Codex → Claude. The first conversation is parked with its reference and resumed by the third
// start; the Codex one is parked in turn.
#[test]
fn switch_parks_and_resumes_conversation() {
    let r = rig(AgentKind::Claude);
    assert_eq!(r.agent_ref().as_deref(), Some("claude-1"));
    assert!(matches!(
        r.switch(AgentKind::Codex, "Phiếu cho Codex"),
        SwitchResult::Switched { .. }
    ));
    assert_eq!(
        r.parked(),
        [(
            "claude".to_owned(),
            String::new(),
            Some("claude-1".to_owned()),
            None,
            None,
            Some("ask".to_owned())
        )]
    );
    r.wait_turns("the brief's turn", 2);
    assert_eq!(r.agent_ref().as_deref(), Some("codex-1"));
    let codex_lines = r.codex.stdin();
    assert!(codex_lines
        .iter()
        .any(|line| line["method"] == "thread/start"));
    let back = r.switch(AgentKind::Claude, "Trong lúc đó Codex đã làm");
    assert!(matches!(back, SwitchResult::Switched { .. }), "{back:?}");
    // `args()` holds the last start's: the first start of Claude wrote it before, so wait for the one that resumes.
    r.wait_for("the arguments of the resumed start", || {
        r.claude.has_args(["--resume", "claude-1"])
    });
    let args = r.claude.args();
    assert!(
        args.windows(2).any(|pair| pair == ["--resume", "claude-1"]),
        "{args:?}"
    );
    assert_eq!(r.get().agent, AgentKind::Claude);
    assert_eq!(
        r.parked(),
        [(
            "codex".to_owned(),
            String::new(),
            Some("codex-1".to_owned()),
            None,
            None,
            Some("ask".to_owned())
        )]
    );
    r.wait_turns("the resumed turn", 3);
    assert_eq!(r.agent_ref().as_deref(), Some("claude-1"));
    // Codex again: its thread is resumed, not started.
    r.codex.play(&codex_replay("codex-1", 0));
    assert!(matches!(
        r.switch(AgentKind::Codex, ""),
        SwitchResult::Switched { .. }
    ));
    // The new process logs what it reads, so the line comes after the switch returned.
    r.wait_for("the thread/resume line", || {
        r.codex.stdin().iter().any(|line| {
            line["method"] == "thread/resume" && line["params"]["threadId"] == "codex-1"
        })
    });
    assert!(r.get().switch.switched);
}

// S-SW-1, S-SW-6: a new conversation gets the brief as its first user line; the brief is no user bubble.
#[test]
fn switch_new_conversation_sends_brief() {
    let r = rig(AgentKind::Claude);
    let brief = "## Yêu cầu gốc\nSửa lỗi đăng nhập\n\n## Việc tiếp theo\nChạy lại test";
    let SwitchResult::Switched {
        session,
        handoff_id: Some(handoff_id),
    } = r.switch(AgentKind::Codex, brief)
    else {
        panic!("no handoff");
    };
    assert_eq!(session.agent, AgentKind::Codex);
    r.wait_turns("the brief's turn", 2);
    assert_eq!(r.codex_turns(), [brief]);
    assert!(!r
        .events()
        .iter()
        .any(|event| matches!(event, AgentEvent::UserMessage { text, .. } if text == brief)));
    assert_eq!(
        r.handoffs(),
        [(
            "codex".to_owned(),
            false,
            brief.to_owned(),
            "pending".to_owned()
        )]
    );
    let AgentEvent::AgentSwitched {
        handoff_id: divider_handoff,
        est_tokens,
        ..
    } = r.dividers().remove(0)
    else {
        unreachable!()
    };
    assert_eq!(divider_handoff.as_deref(), Some(handoff_id.as_str()));
    assert_eq!(
        est_tokens,
        Some(u32::try_from(brief.chars().count().div_ceil(4)).unwrap())
    );
}

// S-SW-5: one divider per switch, and nothing is sent when the brief is empty.
#[test]
fn switch_appends_one_divider() {
    let r = rig(AgentKind::Claude);
    r.switch(AgentKind::Codex, "");
    assert_eq!(
        r.dividers(),
        [AgentEvent::AgentSwitched {
            from: AgentKind::Claude,
            to: AgentKind::Codex,
            account_changed: false,
            handoff_id: None,
            est_tokens: None,
        }]
    );
    assert!(r.handoffs().is_empty());
    std::thread::sleep(Duration::from_millis(300));
    assert!(r.codex_turns().is_empty());
}

// S-SW-9, S-SW-10: each agent keeps its own model, effort and permission mode with its conversation.
#[test]
fn switch_restores_model_effort_and_mode_per_agent() {
    let r = rig(AgentKind::Claude);
    r.core
        .sessions
        .set_model_settings(r.id(), Some("opus".into()), Some("high".into()))
        .unwrap();
    r.core
        .sessions
        .set_permission_mode(r.id(), PermissionMode::Plan)
        .unwrap();
    r.codex.play(&codex_replay("codex-1", 1));
    r.switch(AgentKind::Codex, "Phiếu 1");
    let codex = r.get();
    assert_eq!(
        (codex.model, codex.effort, codex.permission_mode),
        (None, None, PermissionMode::Ask)
    );
    assert_eq!(r.notices(), ["notice.sw_mode_mapped|plan|ask"]);
    r.wait_turns("the brief's turn", 2);
    r.core
        .sessions
        .set_model_settings(r.id(), Some("gpt-fake".into()), Some("low".into()))
        .unwrap();
    r.core
        .sessions
        .set_permission_mode(r.id(), PermissionMode::AcceptEdits)
        .unwrap();
    r.switch(AgentKind::Claude, "Phiếu 2");
    let claude = r.get();
    assert_eq!(
        (claude.model, claude.effort, claude.permission_mode),
        (
            Some("opus".into()),
            Some("high".into()),
            PermissionMode::Plan
        )
    );
    assert_eq!(
        r.notices(),
        [
            "notice.sw_mode_mapped|plan|ask",
            "notice.sw_mode_mapped|accept_edits|plan"
        ]
    );
    // The args of the start before this switch have no `--model`: wait for the new start's.
    r.wait_for("the arguments of the new start", || {
        r.claude.has_args(["--model", "opus"])
    });
    let args = r.claude.args();
    assert!(
        args.windows(2).any(|pair| pair == ["--model", "opus"]),
        "{args:?}"
    );
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--permission-mode", "plan"]),
        "{args:?}"
    );
    r.wait_turns("the resumed turn", 3);
    r.codex.play(&codex_replay("codex-1", 0));
    r.switch(AgentKind::Codex, "");
    let codex = r.get();
    assert_eq!(
        (codex.model, codex.effort, codex.permission_mode),
        (
            Some("gpt-fake".into()),
            Some("low".into()),
            PermissionMode::AcceptEdits
        )
    );
}

// S-SW-4: the stored reference cannot be resumed: nothing is sent, the reference is dropped, the session stays where it
// was, and the next confirm starts a new conversation with the brief.
#[test]
fn switch_resume_failure_falls_back_to_brief() {
    let r = rig(AgentKind::Claude);
    r.switch(AgentKind::Codex, "Phiếu 1");
    r.wait_turns("the brief's turn", 2);
    let failing = Fake::new(r.data.path(), "claude-failing");
    failing.play(&claude_replay("claude-1"));
    let mut env = failing.env();
    env.push(("AC_FAKE_CRASH_AFTER".into(), "0".into()));
    let program: PathBuf = env!("CARGO_BIN_EXE_fake-agent").into();
    r.core
        .chat
        .set_test_program(AgentKind::Claude, program.clone(), env);
    let result = r.switch(AgentKind::Claude, "Trong lúc đó Codex đã làm");
    let SwitchResult::ResumeFailed { session } = result else {
        panic!("{result:?}");
    };
    assert_eq!(session.agent, AgentKind::Codex);
    assert_eq!(r.agent_ref().as_deref(), Some("codex-1"));
    assert!(!failing.stdin().iter().any(|line| line["type"] == "user"));
    assert_eq!(
        r.parked(),
        [(
            "claude".to_owned(),
            String::new(),
            None,
            None,
            None,
            Some("ask".to_owned())
        )]
    );
    assert_eq!(r.notices(), ["notice.sw_resume_failed"]);
    assert_eq!(
        r.handoffs()
            .into_iter()
            .map(|(to, resumed, _, state)| (to, resumed, state))
            .collect::<Vec<_>>(),
        [
            ("codex".to_owned(), false, "pending".to_owned()),
            ("claude".to_owned(), true, "pending".to_owned())
        ]
    );
    let preview = ac_core::agent_switch::service::handoff_preview(
        &r.core,
        r.id(),
        &SwitchTarget {
            agent: AgentKind::Claude,
            account_id: None,
        },
        &labels(),
    )
    .unwrap();
    assert_eq!(preview.blocked, None);
    assert!(!preview.resume);
    assert!(
        preview
            .brief
            .starts_with("## Yêu cầu gốc\nSửa lỗi đăng nhập"),
        "{}",
        preview.brief
    );
    // The user confirms again: a new Claude conversation, with the brief.
    r.core
        .chat
        .set_test_program(AgentKind::Claude, program, r.claude.env());
    r.claude.play(&claude_replay("claude-2"));
    let again = r.switch(AgentKind::Claude, &preview.brief);
    assert!(matches!(again, SwitchResult::Switched { .. }), "{again:?}");
    // The conversation is named by the new process's own output, so its arguments are written by then.
    r.wait_for("the new conversation", || {
        r.agent_ref().as_deref() == Some("claude-2")
    });
    assert!(!r.claude.args().iter().any(|arg| arg == "--resume"));
    r.wait_turns("the new conversation's turn", 3);
    assert_eq!(r.agent_ref().as_deref(), Some("claude-2"));
}

// S-SW-3, S-CH-6: queued messages stay queued and go to the new agent, one per finished turn, after the brief's turn.
#[test]
fn queued_messages_survive_switch() {
    // When a turn ends the queue is looked at once, on its own thread, and that can be after the test's next line: a
    // message pushed too soon goes to the agent that is still there. So the first turn ends by the user's stop here, and
    // there is no such look.
    let r = rig_playing(AgentKind::Claude, &claude_replay_unfinished("claude-1"));
    r.wait_for("the conversation to start", || {
        r.agent_ref().as_deref() == Some("claude-1")
    });
    // `is_running`: the callback that named the conversation is done with the state, as in `Rig::wait_turns`.
    r.core.chat.is_running(r.id());
    r.core
        .sessions
        .set_state_input(r.id(), StateInput::UserStopped)
        .unwrap();
    assert_eq!(r.get().state, SessionState::WaitingInput);
    let queued = r.core.queue.push(r.id(), "Tin đang chờ", &[]).unwrap();
    r.codex.play(&codex_replay("codex-1", 2));
    // The brief's turn ends on its own and the queue then sends the next message, so on a slow machine the queue could be
    // empty again before it is read. The queue's send waits here, before it takes the message, until it is released.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = std::sync::Mutex::new(held);
    r.core.chat.set_before_handoff(move |_| {
        let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(15));
    });
    r.switch(AgentKind::Codex, "Phiếu");
    assert_eq!(
        r.core
            .queue
            .list(r.id())
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        [queued.id]
    );
    release.send(()).unwrap();
    r.wait_for("the queued message", || r.codex_turns().len() == 2);
    assert_eq!(r.codex_turns(), ["Phiếu", "Tin đang chờ"]);
    r.wait_for("the queue to empty", || {
        r.core.queue.list(r.id()).unwrap().is_empty()
    });
    assert!(r.events().iter().any(
        |event| matches!(event, AgentEvent::UserMessage { text, .. } if text == "Tin đang chờ")
    ));
}

// S-SW-1, ARCHITECTURE §17.5: a switch never writes into a CLI's login folder and never changes the global selection;
// the new agent runs under its provider's selected account, and a switch that names another account is refused (S-AC-8:
// there is no per-session account). (Claude accounts: the fake agent reports `CLAUDE_CONFIG_DIR` first, and a Claude
// account always sets it, whatever the test's own environment holds.)
#[test]
fn switch_never_writes_cli_folders() {
    let r = rig(AgentKind::Codex);
    let folders = temp_dir();
    let selected_folder = folders.path().join("claude-a");
    let chosen_folder = folders.path().join("claude-b");
    for folder in [&selected_folder, &chosen_folder] {
        std::fs::create_dir_all(folder.join("projects")).unwrap();
        std::fs::write(folder.join(".credentials.json"), "{\"token\":\"x\"}").unwrap();
        std::fs::write(folder.join("projects").join("old.jsonl"), "{}\n").unwrap();
    }
    let selected = r
        .core
        .accounts
        .add(
            Provider::Claude,
            "claude-a",
            Some(&selected_folder.to_string_lossy()),
        )
        .unwrap();
    let chosen = r
        .core
        .accounts
        .add(
            Provider::Claude,
            "claude-b",
            Some(&chosen_folder.to_string_lossy()),
        )
        .unwrap();
    r.core
        .accounts
        .select(Provider::Claude, Some(&chosen.id))
        .unwrap();
    let before = snapshot(folders.path());
    assert!(r
        .core
        .switch_agent(
            r.id(),
            SwitchAgentInput {
                target: SwitchTarget {
                    agent: AgentKind::Claude,
                    account_id: Some(selected.id.clone()),
                },
                brief: "Phiếu".into(),
                remind_on_reset: false,
            },
        )
        .is_err());
    let result = r.switch_to(
        SwitchTarget {
            agent: AgentKind::Claude,
            account_id: Some(chosen.id.clone()),
        },
        "Phiếu",
    );
    assert!(
        matches!(result, SwitchResult::Switched { .. }),
        "{result:?}"
    );
    r.wait_turns("the brief's turn", 2);
    assert_eq!(
        std::fs::read_to_string(&r.claude.folder).unwrap(),
        chosen_folder.to_string_lossy()
    );
    assert_eq!(r.get().account_id.as_deref(), Some(chosen.id.as_str()));
    assert_eq!(
        r.core
            .accounts
            .default_for(Provider::Claude)
            .unwrap()
            .map(|account| account.id),
        Some(chosen.id)
    );
    assert_eq!(snapshot(folders.path()), before);
}
