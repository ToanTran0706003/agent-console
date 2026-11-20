use ac_core::db::meeting::NewMeeting;
use ac_core::db::Db;
use ac_core::meeting::budget::{crossing, level, usage, Crossing, Level};
use ac_core::meeting::model::{Meeting, MeetingPeer, MeetingTurn, TurnKind, TurnStatus};
use ac_core::model::AgentKind::{self, Claude, Codex};

fn fixture() -> (Db, Meeting) {
    let db = Db::open_in_memory().unwrap();
    db.conn().execute(
        "INSERT INTO projects (id, name, root_path, kind, color, created_at) VALUES ('p', 'Fixture', 'C:/fixture', 'folder', 'red', 'now')",
        [],
    ).unwrap();
    let m = db
        .meeting_insert(&NewMeeting {
            project_id: "p".into(),
            repo_path: "C:/fixture".into(),
            problem: "Compare plans".into(),
            peers: [Claude, Codex]
                .into_iter()
                .map(|agent| MeetingPeer {
                    agent,
                    role: String::new(),
                    model: None,
                })
                .collect(),
            round_limit: 3,
            token_budget: 100,
        })
        .unwrap();
    (db, m)
}

fn report(
    db: &Db,
    m: &Meeting,
    agent: AgentKind,
    kind: TurnKind,
    attempt: u32,
    status: TurnStatus,
    tokens: Option<u64>,
) -> MeetingTurn {
    let turn = db.turn_insert(&m.id, agent, 1, kind, attempt).unwrap();
    db.turn_finish(&turn.id, status, "report", tokens, None, &[])
        .unwrap()
}

// S-MEET-10
#[test]
fn warns_once_at_80() {
    assert_eq!(level(79, 100), Level::Ok);
    assert_eq!(level(80, 100), Level::Warn);
    assert_eq!(crossing(Level::Ok, Level::Warn, false), Crossing::Warn80);
    assert_eq!(crossing(Level::Ok, Level::Warn, true), Crossing::None);
    assert_eq!(crossing(Level::Warn, Level::Warn, true), Crossing::None);
}

// S-MEET-10
#[test]
fn pauses_at_100_even_for_the_first_report() {
    assert_eq!(level(99, 100), Level::Warn);
    assert_eq!(level(100, 100), Level::Pause);
    assert_eq!(crossing(Level::Ok, Level::Pause, false), Crossing::Pause100);
    assert_eq!(
        crossing(Level::Warn, Level::Pause, true),
        Crossing::Pause100
    );
    assert_eq!(crossing(Level::Pause, Level::Pause, true), Crossing::None);
}

// S-MEET-10
#[test]
fn unlimited_never_warns_or_pauses() {
    assert_eq!(level(0, 0), Level::Ok);
    assert_eq!(level(u64::MAX, 0), Level::Ok);
}

// S-MEET-10
#[test]
fn u64_max_does_not_overflow() {
    assert_eq!(level(u64::MAX, u64::MAX), Level::Pause);
    assert_eq!(level(u64::MAX - 1, u64::MAX), Level::Warn);
    assert_eq!(level(u64::MAX / 2, u64::MAX), Level::Ok);
    let (db, m) = fixture();
    let first = report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        Some(u64::MAX),
    );
    let second = report(
        &db,
        &m,
        Codex,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        Some(1),
    );
    assert_eq!(usage(&[first, second]).total, Some(u64::MAX));
}

// S-MEET-10
#[test]
fn unknown_usage_is_none_not_zero() {
    let (db, m) = fixture();
    assert_eq!(usage(&[]).total, None);
    let turn = report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        None,
    );
    let totals = usage(&[turn]);
    assert_eq!(totals.total, None);
    assert_eq!(totals.per_agent.len(), 2);
    assert!(totals.per_agent.iter().all(|peer| peer.tokens.is_none()));
    let zero = report(
        &db,
        &m,
        Codex,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        Some(0),
    );
    assert_eq!(usage(&[zero]).total, Some(0));
}

// S-MEET-10
#[test]
fn each_attempt_counts_once() {
    let (db, m) = fixture();
    let first = report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        1,
        TurnStatus::Interrupted,
        Some(8),
    );
    let second = report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        2,
        TurnStatus::Complete,
        Some(17),
    );
    let totals = usage(&[first, second]);
    assert_eq!(totals.total, Some(25));
    assert_eq!(
        totals
            .per_agent
            .iter()
            .find(|p| p.agent == Claude)
            .unwrap()
            .tokens,
        Some(25)
    );
}

// S-MEET-10
#[test]
fn raising_the_limit_changes_the_level_but_resumes_nothing() {
    let (db, m) = fixture();
    let before = level(110, m.token_budget);
    let after = level(110, 200);
    assert_eq!((before, after), (Level::Pause, Level::Ok));
    assert_eq!(crossing(before, after, true), Crossing::None);
    assert_eq!(db.meeting_get(&m.id).unwrap(), m);
    assert!(db.turns_of(&m.id).unwrap().is_empty());
}

// S-MEET-10
#[test]
fn minutes_turns_count() {
    let (db, m) = fixture();
    let turns = [
        report(
            &db,
            &m,
            Claude,
            TurnKind::Analysis,
            1,
            TurnStatus::Complete,
            Some(32),
        ),
        report(
            &db,
            &m,
            Codex,
            TurnKind::Minutes,
            1,
            TurnStatus::Complete,
            Some(63),
        ),
    ];
    assert_eq!(usage(&turns).total, Some(95));
}

// S-MEET-10
#[test]
fn overshoot_is_kept() {
    let (db, m) = fixture();
    let turn = report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        Some(130),
    );
    let total = usage(&[turn]).total.unwrap();
    assert_eq!(total, 130);
    assert_eq!(level(total, m.token_budget), Level::Pause);
}

// S-MEET-10
#[test]
fn usage_equals_meeting_tokens_used() {
    let (db, m) = fixture();
    report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        1,
        TurnStatus::Interrupted,
        Some(32),
    );
    report(
        &db,
        &m,
        Claude,
        TurnKind::Analysis,
        2,
        TurnStatus::Complete,
        None,
    );
    report(
        &db,
        &m,
        Codex,
        TurnKind::Analysis,
        1,
        TurnStatus::Complete,
        Some(63),
    );
    let record = db.meeting_get(&m.id).unwrap();
    let totals = usage(&db.turns_of(&m.id).unwrap());
    assert_eq!(totals.total, record.tokens_used);
    assert_eq!(totals.per_agent, record.peer_usage);
}
