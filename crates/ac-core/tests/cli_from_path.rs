//! S-AC-14: a testing build never starts a CLI it found on PATH unless the test asks for one (`AC_LIVE=1` or
//! `AC_ALLOW_PATH_CLI=1`). A test that forgets `claude_path` would otherwise start the user's real CLI on the real login.
//! Each test runs again in a child process whose PATH holds only a `claude.cmd` that leaves a marker next to itself.
#![cfg(windows)]

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use ac_core::{
    events::RecordingSink,
    model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, Provider, SessionMode},
    Core,
};

const CHILD: &str = "AC_TEST_CLI_FROM_PATH";

/// In the test process: runs the test `name` again in a child without the opt-ins, with a `claude.cmd` alone on PATH,
/// and asserts that the child passed and the `claude.cmd` never ran. Answers `true` there, and `false` in the child,
/// where the test goes on.
fn ran_in_child(name: &str) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let dir = ac_core::testing::temp_dir();
    std::fs::write(dir.path().join("claude.cmd"), "@echo ran>\"%~dp0ran\"\r\n").unwrap();
    let out = ac_core::proc::cmd(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD, "1")
        .env_remove("AC_LIVE")
        .env_remove("AC_ALLOW_PATH_CLI")
        .env("PATH", dir.path())
        .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        .output()
        .unwrap();
    let report = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    eprintln!("{report}");
    assert!(out.status.success(), "{report}");
    assert!(
        report.contains("1 passed"),
        "the child ran no test: {report}"
    );
    assert!(
        !dir.path().join("ran").exists(),
        "the claude.cmd found on PATH was started: {report}"
    );
    true
}

/// The marker the `claude.cmd` on the child's PATH leaves when it runs.
fn marker() -> PathBuf {
    PathBuf::from(std::env::var_os("PATH").unwrap()).join("ran")
}

// S-AC-14
#[test]
fn a_terminal_start_never_takes_the_cli_from_path_in_tests() {
    if ran_in_child("a_terminal_start_never_takes_the_cli_from_path_in_tests") {
        return;
    }
    let data = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: data.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    // no claude_path in the settings: the terminal would look `claude` up on PATH
    let created = core.sessions.create(CreateSessionInput {
        project_id: project.id,
        agent: AgentKind::Claude,
        mode: SessionMode::Terminal,
        ..Default::default()
    });
    let start = Instant::now();
    while !marker().exists() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("session create: {:?}", created.map(|s| s.state));
    core.shutdown();
    drop(core);
}

// S-AC-14
#[test]
fn the_status_check_never_takes_the_cli_from_path_in_tests() {
    if ran_in_child("the_status_check_never_takes_the_cli_from_path_in_tests") {
        return;
    }
    let status = ac_core::auth::check(Provider::Claude, None, None);
    eprintln!("status: {status:?}");
}
