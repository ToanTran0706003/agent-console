use std::{path::PathBuf, time::Duration};

use ac_core::{
    agents::event::AgentEvent,
    events::RecordingSink,
    ledger::{service::prior_context, DEFAULT_LEDGER_TEMPLATE},
    model::*,
    sessions::runtime::SessionRuntime,
    Core,
};
use serde_json::Value;

const LEDGER: &str = "# Ledger\n\n## TICKET-12 — Gift\n- **Retest** 2026-11-10. Commit `abc123`.\n- **Tried, rejected**:\n  - merge by product code — same bug\n  - round in view\n\n## TICKET-123 — Other\n";

fn setup() -> (ac_core::testing::TestDir, Core, String) {
    let dir = ac_core::testing::temp_dir();
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    let pid = core
        .projects
        .add(AddProjectInput {
            path: dir.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0)
        .id;
    core.projects
        .update(
            &pid,
            ProjectPatch {
                config: Some(ProjectConfig {
                    ticket_pattern: Some(r"TICKET-\d+".into()),
                    ledger: Some(LedgerConfig {
                        path: "LEDGER.md".into(),
                        template: DEFAULT_LEDGER_TEMPLATE.into(),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    std::fs::write(dir.path().join("LEDGER.md"), LEDGER).unwrap();
    (dir, core, pid)
}

// S-LG-5
#[test]
fn prior_for_text_finds_section() {
    let (_dir, core, pid) = setup();
    let p = core
        .ledger
        .prior_for_text(&pid, "TICKET-12 again")
        .unwrap()
        .unwrap();
    assert_eq!(p.ticket, "TICKET-12");
    assert_eq!(p.section.rejected.len(), 2);
    for text in ["TICKET-99", "TICKET-1", "no ticket"] {
        assert!(core.ledger.prior_for_text(&pid, text).unwrap().is_none());
    }
}

#[test]
fn prior_context_format() {
    let (_dir, core, pid) = setup();
    let mut p = core
        .ledger
        .prior_for_text(&pid, "TICKET-12")
        .unwrap()
        .unwrap();
    assert_eq!(prior_context(&p), "Prior work on TICKET-12 (from the project ledger):\nLast retest: 2026-11-10. Commit `abc123`.\nTried, rejected — do not retry these without new evidence:\n- merge by product code (evidence: same bug)\n- round in view (evidence: not recorded)");
    p.section.last_retest = None;
    p.section.rejected.clear();
    assert_eq!(prior_context(&p), "Prior work on TICKET-12 (from the project ledger):\nLast retest: none recorded\nTried, rejected: none recorded");
}

#[test]
fn prior_handles_missing_file_and_disabled_config() {
    let (dir, core, pid) = setup();
    std::fs::remove_file(dir.path().join("LEDGER.md")).unwrap();
    assert!(core.ledger.prior(&pid, "TICKET-12").unwrap().is_none());
    core.projects
        .update(
            &pid,
            ProjectPatch {
                config: Some(ProjectConfig::default()),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(core.ledger.prior(&pid, "TICKET-12").unwrap().is_none());
    assert!(core
        .ledger
        .prior_for_text(&pid, "TICKET-12")
        .unwrap()
        .is_none());
}

async fn wait_until(condition: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("fake input was not received");
}

#[tokio::test]
async fn new_session_gets_notice_and_first_message_prefix() {
    let (dir, core, pid) = setup();
    let log = dir.path().join("stdin.jsonl");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/protocol/claude-stream-json-permission.jsonl");
    core.chat.set_test_program(
        AgentKind::Claude,
        env!("CARGO_BIN_EXE_fake-agent").into(),
        vec![
            ("AC_FAKE_FIXTURE".into(), fixture.to_string_lossy().into()),
            ("AC_FAKE_LOG".into(), log.to_string_lossy().into()),
        ],
    );
    let s = core
        .create_session(CreateSessionInput {
            project_id: pid,
            name: Some("TICKET-12 again".into()),
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    let items = core.sessions.transcript_tail(&s.id, 10).unwrap();
    assert!(
        matches!(&items[0].event, AgentEvent::Notice { text } if text.starts_with("Prior work on TICKET-12"))
    );
    assert!(core.chat.send(&s.id, "", vec![], false).is_err());
    core.chat.send(&s.id, "go", vec![], false).unwrap();
    wait_until(|| std::fs::read_to_string(&log).is_ok_and(|s| s.contains("---"))).await;
    let messages = || -> Vec<Value> {
        std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|v| v["type"] == "user")
            .collect()
    };
    let sent = messages()[0]["message"]["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(sent.starts_with("Prior work on TICKET-12") && sent.ends_with("\n\n---\n\ngo"));
    // Steer sends immediately even while the fake is waiting for permission.
    core.chat.send(&s.id, "second", vec![], true).unwrap();
    wait_until(|| messages().len() == 2).await;
    assert_eq!(messages()[1]["message"]["content"], "second");
    let users: Vec<_> = core
        .sessions
        .transcript_tail(&s.id, 100)
        .unwrap()
        .into_iter()
        .filter_map(|i| match i.event {
            AgentEvent::UserMessage { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(users, ["go", "second"]);
    core.chat.stop(&s.id).unwrap();
}
