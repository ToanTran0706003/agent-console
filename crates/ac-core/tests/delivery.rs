use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{
    AddMode, AddProjectInput, AgentKind, CreateSessionInput, DeliveryRetry, MessageDeliveryState,
    SessionMode,
};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::Core;
use std::sync::Arc;

#[test]
fn m33_delivery_restart_never_replays() {
    let data = ac_core::testing::temp_dir();
    let open = |sink| Core::open_with_runtime(data.path(), sink, Arc::new(NoopRuntime)).unwrap();
    let core = open(RecordingSink::new());
    let project = core
        .projects
        .add(AddProjectInput {
            path: data.path().to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Claude,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    let id = &session.id;
    assert!(core.terminal_send_text(id, "keep me").is_err());
    let row = core.delivery_list(id).unwrap().remove(0);
    assert_eq!(row.item.state, MessageDeliveryState::Failed);
    assert_eq!(
        core.sessions
            .open(id, 0)
            .unwrap()
            .items
            .iter()
            .find(|i| i.seq == row.seq)
            .unwrap()
            .event,
        ac_core::agents::event::AgentEvent::UserMessage {
            text: "keep me".into(),
            attachments: vec![],
            steered: false
        }
    );
    core.db.conn().execute("INSERT INTO delivery(id,session_id,seq,run_token,request_id,ask_token,state,response) VALUES ('answer',?1,2,'old','ask-1','old-token','attempted','{}')",[id]).unwrap();
    drop(core);

    let sink = RecordingSink::new();
    let core = open(sink.clone());
    let rows = core.delivery_list(id).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], row);
    assert_eq!(rows[1].retry, DeliveryRetry::Ended);
    assert!(core.delivery_retry("answer").is_err());
    assert!(!sink
        .events()
        .iter()
        .any(|e| matches!(e, CoreEvent::DeliveryChanged { .. })));
    let replays: i64 = core
        .db
        .conn()
        .query_row(
            "SELECT count(*) FROM delivery WHERE parent_id IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(replays, 0);
    let child = core.delivery_retry(&row.item.id).unwrap();
    assert_eq!(child.state, MessageDeliveryState::Failed);
    assert_ne!(child.id, row.item.id);
    assert!(core.delivery_retry(&row.item.id).is_err());
    core.delivery_discard(&child.id).unwrap();
    assert_eq!(core.delivery_list(id).unwrap().len(), 1);
}
