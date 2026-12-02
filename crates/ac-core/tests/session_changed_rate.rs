use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::{CoreEvent, RecordingSink};
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, Session, SessionState};
use ac_core::sessions::runtime::{NoopRuntime, RuntimeReporter};
use ac_core::Core;

struct Fixture {
    core: Core,
    sink: Arc<RecordingSink>,
    session: Session,
    ticks: Arc<AtomicU64>,
    _dir: ac_core::testing::TestDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = ac_core::testing::temp_dir();
        let sink = RecordingSink::new();
        let core =
            Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let ticks = Arc::new(AtomicU64::new(0));
        let clock_ticks = ticks.clone();
        let start = Instant::now();
        core.sessions.set_activity_clock(Arc::new(move || {
            start + Duration::from_secs(clock_ticks.load(Ordering::Relaxed))
        }));
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                ..Default::default()
            })
            .unwrap();
        Self {
            core,
            sink,
            session,
            ticks,
            _dir: dir,
        }
    }

    fn append(&self, event: AgentEvent) {
        self.core
            .sessions
            .append_event(&self.session.id, event)
            .unwrap();
    }

    fn tool(&self, row: u64) {
        self.append(AgentEvent::ToolStarted {
            id: row.to_string(),
            name: "Read".into(),
            input: serde_json::json!({}),
        });
    }

    fn changes_since(&self, offset: usize) -> Vec<Session> {
        self.sink
            .events()
            .into_iter()
            .skip(offset)
            .filter_map(|event| match event {
                CoreEvent::SessionChanged(session) if session.id == self.session.id => {
                    Some(session)
                }
                _ => None,
            })
            .collect()
    }

    fn activity_at(&self, second: u64) {
        self.ticks.store(second, Ordering::Relaxed);
        // Production timestamps have second precision. Force an older persisted
        // timestamp so each append changes it even when the wall clock stands still.
        self.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET updated_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
                [&self.session.id],
            )
            .unwrap();
        self.tool(second);
    }
}

/// Sleeps into the wall clock's next second (at most a second). `ticks` moves the activity window, not the clock
/// that stamps `updated_at` (`ids::now_rfc3339`, second precision), so without this every card of a test carries the
/// same `updated_at`, and a card equal to the last one announced is not sent (M24 rank 1b). In real use a card
/// announced 10 or 30 s earlier has an older `updated_at` than the rows after it.
fn next_wall_second() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    std::thread::sleep(Duration::from_nanos(
        1_000_000_000 - u64::from(now.subsec_nanos()) + 5_000_000,
    ));
}

// S-GL-14
#[test]
fn append_without_card_change_emits_no_session_changed() {
    let t = Fixture::new();
    let offset = t.sink.events().len();
    for row in 0..100 {
        t.tool(row);
    }
    assert_eq!(
        t.sink.events()[offset..]
            .iter()
            .filter(|event| matches!(event, CoreEvent::TranscriptAppended { session_id, .. } if session_id == &t.session.id))
            .count(),
        100
    );
    assert_eq!(
        t.changes_since(offset).len(),
        1,
        "only the first tool row makes the session unread"
    );
}

// S-GL-14
#[test]
fn state_change_always_emits() {
    let t = Fixture::new();
    t.tool(0);
    let offset = t.sink.events().len();
    t.append(AgentEvent::Error {
        message: "test error".into(),
    });
    t.tool(1);
    let changes = t.changes_since(offset);
    assert_eq!(
        changes.len(),
        1,
        "the state change emits within the throttle window"
    );
    assert_eq!(changes[0].state, SessionState::Error);
}

// S-GL-14
#[test]
fn unread_change_always_emits() {
    let t = Fixture::new();
    let offset = t.sink.events().len();
    t.tool(0);
    t.tool(1);
    let changes = t.changes_since(offset);
    assert_eq!(
        changes.len(),
        1,
        "the unread change emits within the throttle window"
    );
    assert!(changes[0].unread);
    assert_eq!(changes[0].state, t.session.state);
}

// S-GL-14
#[test]
fn activity_only_change_throttled_30s() {
    let t = Fixture::new();
    t.tool(0); // Establish unread, leaving subsequent appends as activity only.
    next_wall_second();
    let offset = t.sink.events().len();
    for second in 0..30 {
        t.activity_at(second);
    }
    assert_eq!(
        t.changes_since(offset).len(),
        0,
        "activity alone is quiet through 29 seconds"
    );
    t.activity_at(30);
    assert_eq!(
        t.changes_since(offset).len(),
        1,
        "activity emits at 30 seconds"
    );
    t.ticks.store(45, Ordering::Relaxed);
    t.core.sessions.mark_unread(&t.session.id).unwrap();
    next_wall_second();
    let offset = t.sink.events().len();
    t.activity_at(60);
    assert_eq!(
        t.changes_since(offset).len(),
        0,
        "a direct session event resets the activity window"
    );
    t.activity_at(75);
    assert_eq!(t.changes_since(offset).len(), 1);
}

// S-GL-14
#[test]
fn skipped_activity_surfaces_with_first_append_after_window() {
    let t = Fixture::new();
    t.tool(0);
    next_wall_second();
    let offset = t.sink.events().len();
    t.activity_at(10); // within the window: skipped
    assert_eq!(t.changes_since(offset).len(), 0);
    // Same wall-clock second as the skipped row, past the window: the stored updated_at does not move, but the
    // announced one is 10 s old, so this append must announce it.
    t.ticks.store(31, Ordering::Relaxed);
    t.tool(1);
    assert_eq!(
        t.changes_since(offset).len(),
        1,
        "the first append after the window announces the skipped activity"
    );
}

// S-RS-11, S-GL-14 (M24 rank 1b): a card the window holds already is not sent again.
#[test]
fn an_unchanged_session_is_announced_once() {
    let t = Fixture::new();
    t.tool(0); // the row is unread now
    let offset = t.sink.events().len();
    for _ in 0..3 {
        t.core.sessions.mark_read(&t.session.id).unwrap();
    }
    let changes = t.changes_since(offset);
    assert_eq!(
        changes.len(),
        1,
        "the first read changes the card, the next two repeat it"
    );
    assert!(!changes[0].unread);
}

// S-RS-11, S-NT-1 (M24 rank 1b): a ConPTY title ends with a BEL, so a busy terminal sends one with almost every chunk.
#[test]
fn a_bell_on_an_unread_session_writes_and_announces_nothing() {
    let t = Fixture::new();
    t.core.sessions.mark_read(&t.session.id).unwrap();
    let offset = t.sink.events().len();
    t.core.sessions.bell(&t.session.id);
    let written = t.core.db.conn().total_changes();
    t.core.sessions.bell(&t.session.id);
    t.core.sessions.bell(&t.session.id);
    assert_eq!(
        t.core.db.conn().total_changes(),
        written,
        "an unread row is not written again"
    );
    let changes = t.changes_since(offset);
    assert_eq!(changes.len(), 1);
    assert!(changes[0].unread);
}

// S-RS-11, S-GL-14 (M24 rank 1b)
#[test]
fn a_changed_field_is_still_announced() {
    let t = Fixture::new();
    t.core.sessions.mark_read(&t.session.id).unwrap();
    let offset = t.sink.events().len();
    t.core.sessions.bell(&t.session.id); // unread: announced
    t.core.sessions.bell(&t.session.id); // the same card: not
    t.core.sessions.mark_read(&t.session.id).unwrap(); // read: announced
    t.core.sessions.bell(&t.session.id); // unread again: announced
    let unread: Vec<bool> = t
        .changes_since(offset)
        .iter()
        .map(|session| session.unread)
        .collect();
    assert_eq!(unread, [true, false, true]);
}
