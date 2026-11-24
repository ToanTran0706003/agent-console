//! PERF.md soak: chat turns must not leave handles behind. Alone in its file, so no other test opens handles meanwhile.
#![cfg(windows)]

use std::path::Path;
use std::time::{Duration, Instant};

use ac_core::events::RecordingSink;
use ac_core::model::{AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionState};
use ac_core::Core;
use serde_json::Value;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

fn handles() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo handle of this process and a valid out pointer.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) };
    count
}

/// The recorded streaming turn, its initialize answer moved before the user line, as tools/e2e-soak.mjs plays it.
fn soak_fixture(dir: &Path) -> String {
    let recorded = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/protocol/claude-partial.jsonl"),
    )
    .unwrap();
    let rows: Vec<Value> = recorded
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let answer = rows
        .iter()
        .position(|r| r["msg"]["type"] == "control_response")
        .unwrap();
    let mut ordered = vec![rows[0].clone(), rows[answer].clone()];
    ordered.extend(
        rows.iter()
            .enumerate()
            .filter(|(i, _)| *i != 0 && *i != answer)
            .map(|(_, r)| r.clone()),
    );
    let path = dir.join("soak-turn.jsonl");
    std::fs::write(
        &path,
        ordered
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn a_hundred_turns_leave_no_handles_behind() {
    let data = ac_core::testing::temp_dir();
    let folder = ac_core::testing::temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: folder.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            ("AC_FAKE_FIXTURE".into(), soak_fixture(data.path())),
            ("AC_FAKE_LOOP".into(), "1".into()),
        ],
    );
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            name: Some("soak".into()),
            ..Default::default()
        })
        .unwrap();
    let turn = || {
        core.chat
            .send(&session.id, "Go on.", vec![], false)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while core.sessions.get(&session.id).unwrap().state != SessionState::WaitingInput {
            assert!(Instant::now() < deadline, "the turn did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    // the agent's start, the first turn's caches
    for _ in 0..5 {
        turn();
    }
    let before = handles();
    for _ in 0..100 {
        turn();
    }
    let after = handles();
    let answers = core
        .sessions
        .open(&session.id)
        .unwrap()
        .into_iter()
        .filter(|item| {
            matches!(
                item.event,
                ac_core::agents::event::AgentEvent::AssistantText { .. }
            )
        })
        .count();
    eprintln!("{before} -> {after} handles after 100 turns, {answers} answers");
    assert_eq!(answers, 105);
    assert!(
        after < before + 20,
        "{before} -> {after} handles after 100 turns"
    );
}
