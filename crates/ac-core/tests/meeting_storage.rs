use ac_core::admit::QueueReason;
use ac_core::db::meeting::{MeetingPatch, NewMeeting};
use ac_core::db::Db;
use ac_core::meeting::model::*;
use ac_core::model::AgentKind::{Blank, Claude, Codex};
use ac_core::CoreError;

fn peers() -> Vec<MeetingPeer> {
    vec![
        MeetingPeer {
            agent: Claude,
            role: "Reviewer".into(),
            model: None,
        },
        MeetingPeer {
            agent: Codex,
            role: "Engineer".into(),
            model: Some("test-model".into()),
        },
    ]
}

fn input() -> CreateMeetingInput {
    CreateMeetingInput {
        project_id: "project".into(),
        repo_id: None,
        problem: "Compare two implementations".into(),
        peers: peers(),
        attachments: Vec::new(),
        round_limit: None,
        token_budget: None,
    }
}

fn meeting() -> (Db, Meeting) {
    let db = Db::open_in_memory().unwrap();
    db.conn()
        .execute(
            "INSERT INTO projects (id, name, root_path, kind, color, created_at)
             VALUES ('project', 'Test', 'C:/test', 'folder', 'red', 'now')",
            [],
        )
        .unwrap();
    let input = input();
    let round_limit = input.effective_round_limit();
    let record = db
        .meeting_insert(&NewMeeting {
            project_id: input.project_id,
            repo_path: "C:/test".into(),
            problem: input.problem,
            peers: input.peers,
            round_limit,
            token_budget: 100,
        })
        .unwrap();
    (db, record)
}

fn attachment() -> MeetingAttachment {
    MeetingAttachment {
        id: "file".into(),
        name: "notes.txt".into(),
        kind: AttachmentKind::Text,
        bytes: 20,
        delivered: false,
    }
}

// S-MEET-1
#[test]
fn meeting_creates_no_session_worktree_or_team_role() {
    let (db, _) = meeting();
    for table in ["sessions", "worktrees"] {
        let count: u32 = db
            .conn()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
}

// S-MEET-2
#[test]
fn create_input_validation_covers_peers_problem_role_and_limits() {
    for invalid in [
        CreateMeetingInput {
            problem: " \t".into(),
            ..input()
        },
        CreateMeetingInput {
            peers: vec![peers().remove(0)],
            ..input()
        },
        CreateMeetingInput {
            peers: vec![peers().remove(0); 2],
            ..input()
        },
        CreateMeetingInput {
            round_limit: Some(0),
            ..input()
        },
        CreateMeetingInput {
            round_limit: Some(11),
            ..input()
        },
    ] {
        assert!(invalid.validate().is_err());
    }
    let mut invalid = input();
    invalid.peers[0].agent = Blank;
    assert!(invalid.validate().is_err());
    let mut valid = input();
    valid.round_limit = Some(10);
    valid.validate().unwrap();
}

// S-MEET-2
#[test]
fn round_limit_defaults_to_3() {
    input().validate().unwrap();
    assert_eq!(input().effective_round_limit(), 3);
    let (_, record) = meeting();
    assert_eq!(record.round_limit, 3);
    assert_eq!(record.state, MeetingState::Ready);
}

// S-MEET-18
#[test]
fn size_limits_count_utf8_bytes_and_never_split_a_character() {
    let mut value = input();
    value.problem = "é".repeat(32 * 1024);
    value.peers[1].role = "đ".repeat(2 * 1024);
    value.validate().unwrap();
    value.peers[1].role.push('đ');
    assert!(value.validate().is_err());
    value.peers[1].role.pop();
    value.problem.push('é');
    assert!(value.validate().is_err());
}

// S-MEET-12
#[test]
fn meeting_round_trips_with_turns_and_messages() {
    let (db, record) = meeting();
    let turn = db
        .turn_insert(&record.id, Codex, 1, TurnKind::Analysis, 1)
        .unwrap();
    assert_eq!(turn.model.as_deref(), Some("test-model"));
    let queued = db
        .turn_set_wait(&turn.id, Some(QueueReason::GlobalLimit))
        .unwrap();
    assert_eq!(queued.wait, Some(QueueReason::GlobalLimit));
    assert_eq!(queued.status, TurnStatus::Queued);
    let target = MeetingTarget::Peer { agent: Claude };
    let message = db
        .message_insert(&record.id, &target, "Consider the cache", &[attachment()])
        .unwrap();
    let saved = db
        .turn_finish(
            &turn.id,
            TurnStatus::Complete,
            "Use SQLite",
            Some(6),
            None,
            &[MeetingDenial {
                tool: "Write".into(),
                summary: "Denied".into(),
            }],
        )
        .unwrap();
    assert_eq!(saved.wait, None);
    assert_eq!(db.turns_of(&record.id).unwrap(), [saved]);
    assert_eq!(
        db.messages_of(&record.id).unwrap(),
        std::slice::from_ref(&message)
    );
    assert_eq!(db.meeting_get(&record.id).unwrap().tokens_used, Some(6));
    assert!(db.meeting_get(&record.id).unwrap().attachments.is_empty());
    let last = db.page(&record.id, None, 1).unwrap();
    assert_eq!(last.messages, std::slice::from_ref(&message));
    assert_eq!(last.next_before_seq, Some(message.seq));
    let first = db.page(&record.id, last.next_before_seq, 1).unwrap();
    assert_eq!(first.turns[0].seq, turn.seq);
    assert_eq!(first.next_before_seq, None);
}

// S-MEET-12
#[test]
fn duplicate_complete_answer_is_rejected() {
    let (db, record) = meeting();
    let first = db
        .turn_insert(&record.id, Claude, 1, TurnKind::Analysis, 1)
        .unwrap();
    let second = db
        .turn_insert(&record.id, Claude, 1, TurnKind::Analysis, 2)
        .unwrap();
    db.turn_finish(&first.id, TurnStatus::Complete, "a", Some(2), None, &[])
        .unwrap();
    assert!(matches!(
        db.turn_finish(&second.id, TurnStatus::Complete, "b", Some(3), None, &[]),
        Err(CoreError::Conflict(_))
    ));
    assert_eq!(db.meeting_get(&record.id).unwrap().tokens_used, Some(2));
}

// S-MEET-12
#[test]
fn retry_attempt_is_a_new_row() {
    let (db, record) = meeting();
    let first = db
        .turn_insert(&record.id, Claude, 1, TurnKind::Analysis, 1)
        .unwrap();
    db.turn_finish(
        &first.id,
        TurnStatus::Interrupted,
        "partial",
        None,
        None,
        &[],
    )
    .unwrap();
    let second = db
        .turn_insert(&record.id, Claude, 1, TurnKind::Analysis, 2)
        .unwrap();
    assert_ne!(first.id, second.id);
    assert!(first.seq < second.seq);
    assert_eq!(second.attempt, 2);
    assert_eq!(db.turns_of(&record.id).unwrap()[0].text, "partial");
}

// S-MEET-12
#[test]
fn rev_rises_on_every_write() {
    let (db, record) = meeting();
    let mut previous = record.rev;
    let mut raised = || {
        let next = db.meeting_get(&record.id).unwrap().rev;
        assert!(next > previous);
        previous = next;
    };
    db.meeting_patch(
        &record.id,
        &MeetingPatch {
            state: Some(MeetingState::Running),
            ..Default::default()
        },
    )
    .unwrap();
    raised();
    let turn = db
        .turn_insert(&record.id, Codex, 1, TurnKind::Analysis, 1)
        .unwrap();
    raised();
    let before_text = db.meeting_get(&record.id).unwrap().rev;
    db.turn_set_text(&turn.id, "partial").unwrap();
    assert_eq!(db.meeting_get(&record.id).unwrap().rev, before_text);
    db.turn_set_wait(&turn.id, Some(QueueReason::GlobalLimit))
        .unwrap();
    raised();
    db.turn_finish(&turn.id, TurnStatus::Complete, "final", Some(1), None, &[])
        .unwrap();
    raised();
    let file = attachment();
    db.attachment_insert(&record.id, None, std::slice::from_ref(&file))
        .unwrap();
    raised();
    db.attachments_mark_delivered(&[file.id]).unwrap();
    raised();
    let msg = db
        .message_insert(&record.id, &MeetingTarget::All, "note", &[])
        .unwrap();
    raised();
    db.message_set_state(&[msg.id], MessageState::Delivered, Some(2))
        .unwrap();
    raised();
    db.peer_set_ref(&record.id, Codex, Some("private")).unwrap();
    raised();
    assert_eq!(
        db.peer_ref(&record.id, Codex).unwrap().as_deref(),
        Some("private")
    );
    assert!(!serde_json::to_string(&db.meeting_get(&record.id).unwrap())
        .unwrap()
        .contains("private"));
}

// S-MEET-12
#[test]
fn deleting_project_keeps_its_meetings() {
    let (db, record) = meeting();
    db.attachment_insert(&record.id, None, &[attachment()])
        .unwrap();
    let message = db
        .message_insert(&record.id, &MeetingTarget::All, "remember", &[])
        .unwrap();
    let attached_rev = db.meeting_get(&record.id).unwrap().rev;
    db.conn()
        .execute("DELETE FROM projects WHERE id = 'project'", [])
        .unwrap();
    let saved = db.meeting_get(&record.id).unwrap();
    assert_eq!(saved.project_id, None);
    assert!(saved.rev > attached_rev);
    assert_eq!(saved.attachments, [attachment()]);
    assert_eq!(db.messages_of(&record.id).unwrap(), [message]);
    assert_eq!(db.meeting_list().unwrap(), [saved]);
    db.meeting_delete(&record.id).unwrap();
    assert!(matches!(
        db.meeting_get(&record.id),
        Err(CoreError::NotFound(_))
    ));
}

// S-MEET-12
#[test]
fn unknown_usage_stays_none() {
    let (db, record) = meeting();
    let turn = db
        .turn_insert(&record.id, Claude, 1, TurnKind::Analysis, 1)
        .unwrap();
    db.turn_finish(
        &turn.id,
        TurnStatus::Complete,
        "missing usage",
        None,
        None,
        &[],
    )
    .unwrap();
    let saved = db.meeting_get(&record.id).unwrap();
    assert_eq!(saved.tokens_used, None);
    assert_eq!(saved.peer_usage.len(), 2);
    assert!(saved.peer_usage.iter().all(|usage| usage.tokens.is_none()));
}

// S-MEET-12
#[test]
fn message_and_files_commit_together() {
    let (db, record) = meeting();
    let mut file = attachment();
    db.attachment_insert(&record.id, None, std::slice::from_ref(&file))
        .unwrap();
    let before = db.meeting_get(&record.id).unwrap();
    let duplicate = file.clone();
    file.id = "new-file".into();
    assert!(db
        .message_insert(&record.id, &MeetingTarget::All, "note", &[file, duplicate])
        .is_err());
    assert_eq!(db.meeting_get(&record.id).unwrap(), before);
    assert!(db.messages_of(&record.id).unwrap().is_empty());
    assert_eq!(
        db.message_insert(&record.id, &MeetingTarget::All, "note", &[])
            .unwrap()
            .seq,
        1
    );
}

// S-MEET-12
#[test]
fn minutes_and_usage_are_derived_from_turns() {
    let (db, record) = meeting();
    let turn = db
        .turn_insert(&record.id, Claude, 2, TurnKind::Minutes, 1)
        .unwrap();
    db.turn_finish(
        &turn.id,
        TurnStatus::Complete,
        "minutes",
        Some(u64::MAX),
        None,
        &[],
    )
    .unwrap();
    let saved = db
        .meeting_patch(
            &record.id,
            &MeetingPatch {
                token_budget: Some(u64::MAX),
                minutes_turn_id: Some(Some(turn.id.clone())),
                minutes_status: Some(MinutesStatus::Final),
                incomplete_discussion: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(saved.tokens_used, Some(u64::MAX));
    assert_eq!(saved.token_budget, u64::MAX);
    assert_eq!(
        saved.minutes,
        Some(MeetingMinutes {
            turn_id: turn.id,
            author: Claude,
            status: MinutesStatus::Final,
            source_round: 2,
            incomplete_discussion: true,
        })
    );
}
