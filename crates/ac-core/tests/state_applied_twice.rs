//! S-SW-3: reproduce the real compact/callback interleave without injecting UserSent from a test.
#![cfg(windows)]
use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, EventSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode, SessionState,
    SettingsPatch,
};
use ac_core::sessions::runtime::SessionRuntime;
use ac_core::testing::{temp_dir, TestRepo};
use ac_core::Core;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::{Duration, Instant};

struct PauseCompletion {
    armed: AtomicBool,
    entered: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl EventSink for PauseCompletion {
    fn emit(&self, event: CoreEvent) {
        if matches!(event, CoreEvent::TranscriptAppended { item, .. } if matches!(item.event, AgentEvent::TurnCompleted { .. }))
            && self.armed.swap(false, Ordering::SeqCst)
        {
            self.entered.send(()).unwrap();
            self.release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(30))
                .unwrap();
        }
    }
}
fn wait_for(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(
            Instant::now() < deadline,
            "fake-agent synchronization timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

// S-SW-3 S-CX-2
#[test]
fn compact_stays_working_when_a_completed_callback_finishes_after_user_sent() {
    let data = temp_dir();
    let repo = TestRepo::new();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let sink = Arc::new(PauseCompletion {
        armed: AtomicBool::new(false),
        entered: entered_tx,
        release: Mutex::new(release_rx),
    });
    let core = Core::open(data.path(), sink.clone()).unwrap();
    let cli = data.path().join("claude.cmd");
    std::fs::write(&cli, "@echo off\r\nif \"%1\"==\"--version\" (echo 9.9.9& exit /b 0)\r\nif \"%1 %2\"==\"auth status\" (echo {\"loggedIn\":true,\"authMethod\":\"claude.ai\"}& exit /b 0)\r\nexit /b 2\r\n").unwrap();
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(cli.to_string_lossy().into_owned())),
            ..Default::default()
        })
        .unwrap();
    let fixture = data.path().join("replay.jsonl");
    let row = |direction, msg| json!({"_dir":direction,"msg":msg}).to_string();
    let result = json!({"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":"fake-1"});
    std::fs::write(&fixture, [
        row("host->cli", json!({"type":"control_request","request":{"subtype":"initialize"}})),
        row("cli->host", json!({"type":"control_response","response":{"subtype":"success","request_id":"init-1","response":{"commands":[],"models":[]}}})),
        row("host->cli", json!({"type":"user"})),
        row("cli->host", json!({"type":"system","subtype":"init","session_id":"fake-1","model":"fake"})),
        row("host->cli", json!({"type":"control_request","request":{"subtype":"interrupt"}})),
    ].join("\n")).unwrap();
    let gate = data.path().join("extra.release");
    let stage_ready = data.path().join("stage.ready");
    let compact_log = data.path().join("compact.json");
    let result_file = data.path().join("extra.json");
    std::fs::write(&result_file, result.to_string()).unwrap();
    // The fake agent waits for the real Stop. Its wrapper gates the delayed completion of that turn.
    let stage = data.path().join("extra.ps1");
    std::fs::write(&stage, r#"
[IO.File]::WriteAllText($env:AC_FAKE_STAGE_READY, "ready")
while (!(Test-Path -LiteralPath $env:AC_FAKE_EXTRA_GATE)) { Start-Sleep -Milliseconds 10 }
[Console]::WriteLine([IO.File]::ReadAllText($env:AC_FAKE_EXTRA_RESULT))
[Console]::Out.Flush()
while ($null -ne ($line = [Console]::ReadLine())) {
    if ($line.Contains('/compact')) { [IO.File]::WriteAllText($env:AC_FAKE_COMPACT_LOG, $line); break }
}
while ($true) { Start-Sleep -Milliseconds 100 }
"#).unwrap();
    let wrapper = data.path().join("fake-wrapper.cmd");
    std::fs::write(&wrapper, format!("@echo off\r\n\"{}\"\r\npowershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"\r\n", env!("CARGO_BIN_EXE_fake-agent"), stage.display())).unwrap();
    core.chat.set_test_program(
        AgentKind::Claude,
        wrapper,
        vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_STAGE_READY".into(),
                stage_ready.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_EXTRA_GATE".into(),
                gate.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_EXTRA_RESULT".into(),
                result_file.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_COMPACT_LOG".into(),
                compact_log.to_string_lossy().into_owned(),
            ),
        ],
    );
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    core.chat
        .send(&session.id, "First turn", vec![], false)
        .unwrap();
    wait_for(|| {
        ac_core::testing::transcript_items(&core.sessions, &session.id)
            .iter()
            .any(|item| matches!(item.event, AgentEvent::SessionStarted { .. }))
    });
    core.chat.interrupt(&session.id).unwrap();
    wait_for(|| stage_ready.exists());
    assert_eq!(
        core.sessions.get(&session.id).unwrap().state,
        SessionState::WaitingInput
    );
    sink.armed.store(true, Ordering::SeqCst);
    let entered_rx = Mutex::new(entered_rx);
    core.chat.set_before_compact_input(move |_| {
        std::fs::write(&gate, b"go").unwrap();
        entered_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(20))
            .unwrap();
    });
    // compact passes its real idle/running guard; its hook waits for append_event's first application.
    let compact_result = core.chat.compact(&session.id);
    let while_callback_paused = core.sessions.get(&session.id).unwrap().state;
    release_tx.send(()).unwrap();
    core.chat.is_running(&session.id); // wait for callback's repeated application, no timing assertion
    let final_state = core.sessions.get(&session.id).unwrap().state;
    wait_for(|| compact_log.exists());
    let delivered = std::fs::read_to_string(compact_log).unwrap();
    core.shutdown();
    compact_result.unwrap();
    assert!(delivered.contains("/compact"));
    assert_eq!(
        while_callback_paused,
        SessionState::Working,
        "the real compact operation published UserSent"
    );
    assert_eq!(
        final_state,
        SessionState::Working,
        "the completed callback overwrote the newer compact UserSent"
    );
}
