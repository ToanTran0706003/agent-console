use ac_core::db::meeting::{MeetingPatch, NewMeeting};
use ac_core::db::Db;
use ac_core::meeting::evidence::{evidence_dir, staged_dir};
use ac_core::meeting::messages::{deliver_due, mark_unanswered, post};
use ac_core::meeting::model::{MeetingPeer, MeetingState, MeetingTarget, MessageState};
use ac_core::model::AgentKind::{Blank, Claude, Codex};
use std::{fs, path::Path};
use tempfile::{tempdir, TempDir};

struct Fixture {
    root: TempDir,
    db: Db,
    id: String,
}

impl Fixture {
    fn new(state: MeetingState, round: u32) -> Self {
        let root = tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        db.conn().execute(
            "INSERT INTO projects (id, name, root_path, kind, color, created_at) VALUES ('p', 'Fixture', 'C:/fixture', 'folder', 'red', 'now')",
            [],
        ).unwrap();
        let meeting = db
            .meeting_insert(&NewMeeting {
                project_id: "p".into(),
                repo_path: "C:/fixture".into(),
                problem: "Compare proposals".into(),
                peers: [Claude, Codex]
                    .into_iter()
                    .map(|agent| MeetingPeer {
                        agent,
                        role: String::new(),
                        model: None,
                    })
                    .collect(),
                round_limit: 3,
                token_budget: 0,
            })
            .unwrap();
        let fixture = Self {
            root,
            db,
            id: meeting.id,
        };
        fixture.change(state, round);
        fixture
    }

    fn change(&self, state: MeetingState, round: u32) {
        self.db
            .meeting_patch(
                &self.id,
                &MeetingPatch {
                    state: Some(state),
                    round: Some(round),
                    ..MeetingPatch::default()
                },
            )
            .unwrap();
    }

    fn root(&self) -> &Path {
        self.root.path()
    }
}

// S-MEET-5
#[test]
fn broadcast_is_delivered_to_both_once() {
    let f = Fixture::new(MeetingState::Running, 2);
    let sent = post(&f.db, f.root(), &f.id, MeetingTarget::All, "Question", &[]).unwrap();
    let delivered = deliver_due(&f.db, f.root(), &f.id, 2).unwrap();
    assert_eq!(delivered.len(), 1);
    let received = &delivered[0];
    assert_eq!(received.id, sent.id);
    assert_eq!(received.target, MeetingTarget::All);
    assert_eq!(received.state, MessageState::Delivered);
    assert_eq!(received.delivered_round, Some(2));
    assert!(deliver_due(&f.db, f.root(), &f.id, 2).unwrap().is_empty());
    assert_eq!(f.db.messages_of(&f.id).unwrap(), delivered);
}

// S-MEET-5
#[test]
fn mention_reaches_only_its_target() {
    let f = Fixture::new(MeetingState::Running, 2);
    let target = MeetingTarget::Peer { agent: Codex };
    post(&f.db, f.root(), &f.id, target, "@Claude in an example", &[]).unwrap();
    assert_eq!(
        deliver_due(&f.db, f.root(), &f.id, 2).unwrap()[0].target,
        target
    );
}

// S-MEET-5
#[test]
fn text_with_a_mention_and_target_all_goes_to_both() {
    let f = Fixture::new(MeetingState::Running, 2);
    let content = "Example: \x60@Claude\x60";
    post(&f.db, f.root(), &f.id, MeetingTarget::All, content, &[]).unwrap();
    let messages = deliver_due(&f.db, f.root(), &f.id, 2).unwrap();
    assert_eq!(messages[0].target, MeetingTarget::All);
    assert_eq!(messages[0].text, content);
}

// S-MEET-5
#[test]
fn round_one_messages_wait_for_the_boundary() {
    let f = Fixture::new(MeetingState::Running, 1);
    let sent = post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Correction",
        &[],
    )
    .unwrap();
    assert_eq!(sent.state, MessageState::Queued);
    assert_eq!(sent.delivered_round, None);
    assert_eq!(
        deliver_due(&f.db, f.root(), &f.id, 1).unwrap()[0].delivered_round,
        Some(1)
    );
}

// S-MEET-5
#[test]
fn message_during_a_round_waits_for_the_boundary() {
    let f = Fixture::new(MeetingState::Running, 2);
    assert!(deliver_due(&f.db, f.root(), &f.id, 1).unwrap().is_empty());
    let sent = post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "New information",
        &[],
    )
    .unwrap();
    assert_eq!(f.db.messages_of(&f.id).unwrap(), vec![sent.clone()]);
    assert_eq!(sent.state, MessageState::Queued);
    assert_eq!(
        deliver_due(&f.db, f.root(), &f.id, 2).unwrap()[0].delivered_round,
        Some(2)
    );
}

// S-MEET-5
#[test]
fn message_after_the_last_round_stays_queued_until_one_more_round() {
    let f = Fixture::new(MeetingState::AwaitingUser, 3);
    post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Another example",
        &[],
    )
    .unwrap();
    assert!(deliver_due(&f.db, f.root(), &f.id, 3).unwrap().is_empty());
    assert_eq!(
        f.db.messages_of(&f.id).unwrap()[0].state,
        MessageState::Queued
    );
    f.change(MeetingState::Running, 3);
    assert_eq!(
        deliver_due(&f.db, f.root(), &f.id, 3).unwrap()[0].delivered_round,
        Some(3)
    );
}

// S-MEET-5
#[test]
fn finish_marks_queued_as_unanswered_not_lost() {
    let f = Fixture::new(MeetingState::Running, 1);
    post(&f.db, f.root(), &f.id, MeetingTarget::All, "Delivered", &[]).unwrap();
    deliver_due(&f.db, f.root(), &f.id, 1).unwrap();
    post(&f.db, f.root(), &f.id, MeetingTarget::All, "Keep this", &[]).unwrap();
    assert_eq!(mark_unanswered(&f.db, &f.id).unwrap(), 1);
    assert_eq!(mark_unanswered(&f.db, &f.id).unwrap(), 0);
    let saved = f.db.messages_of(&f.id).unwrap();
    assert_eq!(saved[0].state, MessageState::Delivered);
    assert_eq!(saved[1].state, MessageState::Unanswered);
    assert_eq!(saved[1].text, "Keep this");
}

// S-MEET-5
#[test]
fn finished_meeting_refuses_a_message() {
    let f = Fixture::new(MeetingState::Finished, 3);
    assert!(post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Keep my draft",
        &[]
    )
    .is_err());
    f.change(MeetingState::WritingMinutes, 3);
    assert!(post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Keep my draft",
        &[]
    )
    .is_err());
    assert!(f.db.messages_of(&f.id).unwrap().is_empty());
}

// S-MEET-5
#[test]
fn paused_and_stopped_keep_the_queue() {
    let f = Fixture::new(MeetingState::Paused, 2);
    for state in [MeetingState::Paused, MeetingState::Stopped] {
        f.change(state, 2);
        assert_eq!(
            post(
                &f.db,
                f.root(),
                &f.id,
                MeetingTarget::All,
                "Still waiting",
                &[]
            )
            .unwrap()
            .state,
            MessageState::Queued,
        );
        assert!(deliver_due(&f.db, f.root(), &f.id, 2).unwrap().is_empty());
    }
    assert_eq!(f.db.messages_of(&f.id).unwrap().len(), 2);
}

// S-MEET-9
#[test]
fn attachment_error_means_nothing_is_stored() {
    let f = Fixture::new(MeetingState::Running, 1);
    let found = f.root().join("actual.txt");
    let missing = f.root().join("absent.txt");
    fs::write(&found, "canary").unwrap();
    let sources = [found, missing].map(|p| p.to_str().unwrap().into());
    assert!(post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Evidence",
        &sources
    )
    .is_err());
    assert!(f.db.messages_of(&f.id).unwrap().is_empty());
    assert!(!staged_dir(f.root(), &f.id).exists());
}

// S-MEET-9
#[test]
fn delivery_moves_staged_files_into_evidence() {
    let f = Fixture::new(MeetingState::Running, 1);
    let source = f.root().join("ticket.log");
    fs::write(&source, "sample").unwrap();
    let sources = [source.to_str().unwrap().into()];
    let sent = post(&f.db, f.root(), &f.id, MeetingTarget::All, "", &sources).unwrap();
    let name = &sent.attachments[0].name;
    let staged = staged_dir(f.root(), &f.id).join(name);
    let evidence = evidence_dir(f.root(), &f.id).join(name);
    assert!(staged.exists());
    assert!(!evidence.exists());
    let delivered = deliver_due(&f.db, f.root(), &f.id, 1).unwrap();
    assert!(delivered[0].attachments[0].delivered);
    assert_eq!(delivered, f.db.messages_of(&f.id).unwrap());
    assert!(!staged.exists());
    assert_eq!(fs::read_to_string(evidence).unwrap(), "sample");
}

// S-MEET-9
#[test]
fn rejected_message_insert_discards_only_its_own_staged_copy() {
    let f = Fixture::new(MeetingState::Running, 1);
    let source = f.root().join("ticket.log");
    fs::write(&source, "sample").unwrap();
    let sources = [source.to_str().unwrap().into()];
    let accepted = post(&f.db, f.root(), &f.id, MeetingTarget::All, "Keep", &sources).unwrap();
    f.db.conn()
        .execute_batch(
            "CREATE TRIGGER reject_message BEFORE INSERT ON meeting_messages
         BEGIN SELECT RAISE(ABORT, 'fixture'); END;",
        )
        .unwrap();
    assert!(post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Rejected",
        &sources
    )
    .is_err());
    assert_eq!(f.db.messages_of(&f.id).unwrap(), vec![accepted.clone()]);
    let staged = staged_dir(f.root(), &f.id);
    assert_eq!(staged.read_dir().unwrap().count(), 1);
    assert!(staged.join(&accepted.attachments[0].name).is_file());
}

// S-MEET-5
#[test]
fn a_failed_boundary_keeps_the_queue_and_can_retry_previous_copies() {
    let f = Fixture::new(MeetingState::Running, 1);
    let source = f.root().join("ticket.log");
    fs::write(&source, "sample").unwrap();
    let sources = [source.to_str().unwrap().into()];
    let first = post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "First",
        &sources,
    )
    .unwrap();
    let second = post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Second",
        &sources,
    )
    .unwrap();
    let evidence = evidence_dir(f.root(), &f.id);
    let conflict = evidence.join(&second.attachments[0].name);
    fs::write(&conflict, "collision").unwrap();
    assert!(deliver_due(&f.db, f.root(), &f.id, 1).is_err());
    assert_eq!(
        f.db.messages_of(&f.id).unwrap(),
        vec![first.clone(), second]
    );
    assert!(!evidence.join(&first.attachments[0].name).exists());
    assert!(staged_dir(f.root(), &f.id)
        .join(&first.attachments[0].name)
        .is_file());
    assert_eq!(fs::read_to_string(&conflict).unwrap(), "collision");
    fs::remove_file(conflict).unwrap();
    assert_eq!(deliver_due(&f.db, f.root(), &f.id, 1).unwrap().len(), 2);
    assert!(deliver_due(&f.db, f.root(), &f.id, 1).unwrap().is_empty());
}

// S-MEET-9
#[test]
fn database_delivery_failure_restores_staged_files() {
    let f = Fixture::new(MeetingState::Running, 1);
    let source = f.root().join("ticket.log");
    fs::write(&source, "sample").unwrap();
    let sent = post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::All,
        "Evidence",
        &[source.to_str().unwrap().into()],
    )
    .unwrap();
    let name = &sent.attachments[0].name;
    let staged = staged_dir(f.root(), &f.id).join(name);
    let evidence = evidence_dir(f.root(), &f.id).join(name);
    f.db.conn()
        .execute_batch(
            "CREATE TRIGGER reject_delivery BEFORE UPDATE OF state ON meeting_messages
         WHEN NEW.state = 'delivered' BEGIN SELECT RAISE(ABORT, 'fixture'); END;",
        )
        .unwrap();
    assert!(deliver_due(&f.db, f.root(), &f.id, 1).is_err());
    assert_eq!(f.db.messages_of(&f.id).unwrap(), vec![sent.clone()]);
    assert_eq!(fs::read_to_string(&staged).unwrap(), "sample");
    assert!(!evidence.exists());
    f.db.conn()
        .execute_batch("DROP TRIGGER reject_delivery;")
        .unwrap();
    assert_eq!(deliver_due(&f.db, f.root(), &f.id, 1).unwrap().len(), 1);
    assert!(!staged.exists());
    assert_eq!(fs::read_to_string(evidence).unwrap(), "sample");
}

// S-MEET-18
#[test]
fn oversize_text_is_refused_before_storing() {
    let f = Fixture::new(MeetingState::Running, 1);
    let at_limit = "é".repeat(32 * 1024);
    let too_large = format!("{at_limit}é");
    assert!(post(&f.db, f.root(), &f.id, MeetingTarget::All, &too_large, &[]).is_err());
    assert!(f.db.messages_of(&f.id).unwrap().is_empty());
    assert_eq!(
        post(&f.db, f.root(), &f.id, MeetingTarget::All, &at_limit, &[])
            .unwrap()
            .text,
        at_limit
    );
}

// S-MEET-5
#[test]
fn ready_invalid_target_and_blank_message_are_refused() {
    let f = Fixture::new(MeetingState::Ready, 0);
    assert!(post(&f.db, f.root(), &f.id, MeetingTarget::All, "Too soon", &[]).is_err());
    f.change(MeetingState::Running, 1);
    assert!(post(
        &f.db,
        f.root(),
        &f.id,
        MeetingTarget::Peer { agent: Blank },
        "Invalid",
        &[]
    )
    .is_err());
    assert!(post(&f.db, f.root(), &f.id, MeetingTarget::All, " \n", &[]).is_err());
    assert!(f.db.messages_of(&f.id).unwrap().is_empty());
}
