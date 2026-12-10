//! S-TM-7 (M31-T04): a local Claude terminal session keeps its conversation on every way it starts again. The mechanism
//! is M30-T04a's: the first start names the conversation (`--session-id`, recorded as `agent_ref`), and a later start
//! resumes it when the store holds its transcript. Each test takes one path to a new start and reads the fake agent's
//! arguments.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::{events::RecordingSink, model::*, Core};

/// A replay that keeps the fake agent running: it waits for an interrupt nobody sends.
const STAYS: &str =
    r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#;
/// An empty replay: the fake agent writes its arguments and exits with code 0.
const EXITS: &str = "";

/// A local Claude terminal session on the fake agent whose first start named its conversation, and that conversation's
/// transcript in the store, as the CLI writes it.
struct Terminal {
    core: Option<Core>,
    store: PathBuf,
    args: PathBuf,
    session: String,
    /// The conversation the first start named.
    conversation: String,
    dir: ac_core::testing::TestDir,
}

impl Terminal {
    fn start(replay: &str) -> Terminal {
        let dir = ac_core::testing::temp_dir();
        let store = dir.path().join("primary-claude");
        let project_dir = dir.path().join("project");
        for folder in [&store, &dir.path().join("primary-codex"), &project_dir] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let fixture = dir.path().join("replay.jsonl");
        std::fs::write(&fixture, replay).unwrap();
        let args = dir.path().join("args.json");
        let core = open(dir.path(), &store);
        let project = core
            .projects
            .add(AddProjectInput {
                path: project_dir.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let mut launch = core.settings.get().unwrap().agents_launch;
        launch.claude.env = vec![
            (
                "AC_FAKE_FIXTURE".into(),
                fixture.to_string_lossy().into_owned(),
            ),
            (
                "AC_FAKE_ARGS_LOG".into(),
                args.to_string_lossy().into_owned(),
            ),
            // the folder Claude runs in, named here: the machine's own CLAUDE_CONFIG_DIR never reaches the fake agent
            (
                "CLAUDE_CONFIG_DIR".into(),
                store.to_string_lossy().into_owned(),
            ),
        ];
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
                agents_launch: Some(launch),
                ..Default::default()
            })
            .unwrap();
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id,
                name: Some("terminal".into()),
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap()
            .id;
        let first = take_args(&args);
        let conversation = value_of(&first, "--session-id")
            .unwrap_or_else(|| panic!("the first start must name its conversation: {first:?}"));
        assert_eq!(
            core.sessions.agent_ref(&session).unwrap().as_deref(),
            Some(conversation.as_str())
        );
        // the CLI wrote the conversation's transcript into the store
        let transcript = store
            .join("projects")
            .join("x")
            .join(format!("{conversation}.jsonl"));
        std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        std::fs::write(&transcript, "{}\n").unwrap();
        Terminal {
            core: Some(core),
            store,
            args,
            session,
            conversation,
            dir,
        }
    }

    fn core(&self) -> &Core {
        self.core.as_ref().unwrap()
    }

    /// Sleeps the session and waits for its PTY to end, which a sleep does not wait for.
    fn sleep(&self) {
        self.core().sleep_session(&self.session).unwrap();
        self.wait_ended();
    }

    fn wait_ended(&self) {
        wait_until("the terminal's PTY ended", || {
            !self.core().pty.is_alive(&self.session)
        });
    }

    /// The app quits normally and opens again on the same data folder.
    fn restart_app(&mut self) {
        self.core().shutdown();
        self.wait_ended();
        drop(self.core.take());
        self.core = Some(open(self.dir.path(), &self.store));
    }

    fn wake(&self) {
        self.core().wake_session(&self.session).unwrap();
    }

    /// The start that just ran resumed the first start's conversation.
    fn assert_resumed(&self) {
        let args = take_args(&self.args);
        assert!(
            has_pair(&args, "--resume", &self.conversation),
            "the start must resume {}: {args:?}",
            self.conversation
        );
        assert!(!args.iter().any(|arg| arg == "--session-id"), "{args:?}");
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(core) = self.core.take() {
            core.shutdown();
            let ended = std::time::Instant::now() + Duration::from_secs(15);
            while core.pty.is_alive(&self.session) && std::time::Instant::now() < ended {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// A Core on `<root>/data` whose System default folders are temp folders (`set_primary_for_test`).
fn open(root: &Path, store: &Path) -> Core {
    Core::open_with_primaries(
        &root.join("data"),
        RecordingSink::new(),
        &[
            (Provider::Claude, store.to_path_buf()),
            (Provider::Codex, root.join("primary-codex")),
        ],
    )
    .unwrap()
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The arguments the fake agent was started with (`AC_FAKE_ARGS_LOG`); the file is taken away.
fn take_args(file: &Path) -> Vec<String> {
    wait_until("the fake agent wrote its arguments", || file.exists());
    let args = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    std::fs::remove_file(file).unwrap();
    args
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == flag && pair[1] == value)
}

fn value_of(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
}

// S-TM-7: Wake after Sleep resumes the conversation.
#[test]
fn a_claude_terminal_resumes_after_sleep_and_wake() {
    let t = Terminal::start(STAYS);
    t.sleep();
    t.wake();
    t.assert_resumed();
}

// S-TM-7: closing the session's tab sleeps it (the window's `requestCloseTab`: `session_sleep`, then `tabs_close`);
// opening it again and waking it resumes the conversation.
#[test]
fn a_claude_terminal_resumes_after_its_tab_was_closed() {
    let t = Terminal::start(STAYS);
    let tab = TabTarget {
        session_id: t.session.clone(),
        kind: TabKind::Session,
        target: None,
        shell: None,
    };
    let opened = t.core().tabs_open(tab.clone()).unwrap();
    t.sleep();
    t.core()
        .tabs_close(&[opened.active.expect("the session's tab is open")])
        .unwrap();
    t.core().tabs_open(tab).unwrap();
    t.wake();
    t.assert_resumed();
}

// S-TM-7: Khởi động lại after the agent exited (code 0) resumes the conversation.
#[test]
fn a_claude_terminal_resumes_on_restart_after_an_exit() {
    let t = Terminal::start(EXITS);
    wait_until("the session is Exited", || {
        t.core().sessions.get(&t.session).unwrap().state == SessionState::Exited
    });
    t.wait_ended();
    t.wake();
    t.assert_resumed();
}

// S-TM-7: after the app quits and opens again, the session is Exited and its next start resumes the conversation.
#[test]
fn a_claude_terminal_resumes_after_the_app_restarts() {
    let mut t = Terminal::start(STAYS);
    t.restart_app();
    assert_eq!(
        t.core().sessions.get(&t.session).unwrap().state,
        SessionState::Exited
    );
    t.wake();
    t.assert_resumed();
}
