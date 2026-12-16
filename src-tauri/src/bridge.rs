use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ac_core::events::{CoreEvent, EventSink, WindowEvent};
use tauri::{AppHandle, Emitter};

use crate::notify::{Notifier, NotifyingSink};

/// The window as the bridge sees it (S-RS-1).
trait WindowSink: Send + Sync {
    /// Posts one ordered batch to the window; false when the window refused it.
    fn send(&self, batch: &[Pending]) -> bool;
    /// Posts `window-resync` (payload null); false when the window refused it.
    fn resync(&self) -> bool;
}

/// Forwards core events to the window as Tauri events (names and payloads: ARCHITECTURE §6.2).
pub struct TauriSink(pub AppHandle);

impl WindowSink for TauriSink {
    fn send(&self, batch: &[Pending]) -> bool {
        let events: Vec<_> = batch
            .iter()
            .map(|pending| WindowEvent {
                name: pending.ev.name().into(),
                payload: pending.ev.payload(),
            })
            .collect();
        self.0.emit("window-events", events).is_ok()
    }
    fn resync(&self) -> bool {
        self.0.emit("window-resync", ()).is_ok()
    }
}

/// Every event on its way to the window, paced (S-RS-1), with one window message per flush (S-RS-11).
/// Windows queues at most 10 000 messages. Ten sessions streaming unpaced posted 180 000 in two seconds (PERF.md soak);
/// the events past the limit were dropped, and so were IPC answers, after which no invoke ever answered again.
/// - Text deltas merge per message and go `FLUSH` after the first of them.
/// - Another event goes at once when nothing went out in the last `EVENT_GAP`, after the pending deltas. Inside a burst
///   it waits for the gap, and a newer snapshot replaces the pending one of the same thing (`merge_key`).
/// - A refused send, or more than `MAX_PENDING` waiting, drops everything pending. Nothing is sent until the window
///   takes a `window-resync` (retried on `RESYNC_RETRY_MS`); it then reads again what it shows.
/// - The core's threads never wait for the window: sends happen outside the lock, one sender at a time.
pub struct Coalescing {
    shared: Arc<Shared>,
    gap: Duration,
}

struct Shared {
    window: Arc<dyn WindowSink>,
    queue: Mutex<Queue>,
    woken: Condvar,
}

/// An event waiting for the window, with what a newer one replaces (`merge_key`).
struct Pending {
    key: Option<(&'static str, String)>,
    ev: CoreEvent,
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Pending>,
    /// When the oldest pending delta came: the deltas go `FLUSH` after it.
    deltas_since: Option<Instant>,
    /// When the last send ended: an event within the gap of it waits.
    last_send: Option<Instant>,
    /// A send is on its way outside the lock: nothing else is sent until it ends, so the order holds.
    busy: bool,
    broken: Option<Broken>,
}

/// Events were dropped: nothing is sent until the window takes a resync.
struct Broken {
    dropped: usize,
    attempts: usize,
    next: Instant,
}

/// How long a delta may wait for the ones after it: one frame (CEO ruling, BOARD 26/11 22:29: 30 ms before M21).
const FLUSH: Duration = Duration::from_millis(16);
/// A non-delta event within this of the last send waits for the next flush.
const EVENT_GAP: Duration = Duration::from_millis(16);
/// Above it the queue is dropped and one `window-resync` goes instead.
const MAX_PENDING: usize = 1_000;
/// The resync's retries after a drop, then one every second.
const RESYNC_RETRY_MS: [u64; 5] = [50, 100, 200, 500, 1_000];

/// What a newer event replaces: a snapshot of the same thing. Rows, removals, exits and the ledger never merge.
fn merge_key(ev: &CoreEvent) -> Option<(&'static str, String)> {
    let key = match ev {
        CoreEvent::SessionChanged(session) => session.id.clone(),
        CoreEvent::DeliveryChanged { session_id }
        | CoreEvent::QueueChanged { session_id, .. }
        | CoreEvent::CommandsChanged { session_id, .. }
        | CoreEvent::ModelsChanged { session_id, .. } => session_id.clone(),
        CoreEvent::TeamChanged(view) => view.lead_id.clone(),
        CoreEvent::SettingsChanged(_)
        | CoreEvent::UsageChanged(_)
        | CoreEvent::ProjectsChanged(_)
        | CoreEvent::LostChanged => String::new(),
        CoreEvent::LedgerChanged(_)
        | CoreEvent::TerminalBell(_)
        | CoreEvent::ResourceLimit { .. }
        | CoreEvent::SessionRemoved { .. }
        | CoreEvent::TranscriptAppended { .. }
        | CoreEvent::AssistantDelta { .. }
        | CoreEvent::TermEnded { .. }
        // each question is answered by its own id (S-AC-16)
        | CoreEvent::AccountSwitchReview(_)
        | CoreEvent::AccountSwitchAsk(_) => return None,
    };
    Some((ev.name(), key))
}

fn retry(attempt: usize) -> Duration {
    Duration::from_millis(RESYNC_RETRY_MS.get(attempt).copied().unwrap_or(1_000))
}

impl Queue {
    fn has_events(&self) -> bool {
        self.items
            .iter()
            .any(|pending| !matches!(pending.ev, CoreEvent::AssistantDelta { .. }))
    }

    /// Nothing went out in the last gap and only deltas wait: an event goes at once, after them.
    fn leading_edge(&self, now: Instant, gap: Duration) -> bool {
        !self.busy
            && self.broken.is_none()
            && self.last_send.is_none_or(|at| now >= at + gap)
            && !self.has_events()
    }

    /// When the flusher acts next; `None` when nothing waits, or a send is on its way.
    fn due(&self, flush: Duration, gap: Duration) -> Option<Instant> {
        if self.busy {
            return None;
        }
        if let Some(broken) = &self.broken {
            return Some(broken.next);
        }
        let deltas = self.deltas_since.map(|since| since + flush);
        let events = self
            .has_events()
            .then(|| self.last_send.map_or_else(Instant::now, |at| at + gap));
        deltas.into_iter().chain(events).min()
    }

    /// A delta joins the session's latest one when it is the same message and no event came after it, so newer text
    /// never overtakes an event.
    fn push_delta(&mut self, session_id: String, id: String, delta: String, now: Instant) {
        for pending in self.items.iter_mut().rev() {
            let CoreEvent::AssistantDelta {
                session_id: other,
                id: message,
                delta: so_far,
            } = &mut pending.ev
            else {
                break;
            };
            if *other == session_id {
                if *message == id {
                    so_far.push_str(&delta);
                    return;
                }
                break;
            }
        }
        self.items.push_back(Pending {
            key: None,
            ev: CoreEvent::AssistantDelta {
                session_id,
                id,
                delta,
            },
        });
        self.deltas_since.get_or_insert(now);
        self.bound(now);
    }

    /// A snapshot replaces the pending one of the same thing and moves to the end: it never overtakes what came
    /// between them (a card never arrives before its row).
    fn push_event(&mut self, ev: CoreEvent, now: Instant) {
        let key = merge_key(&ev);
        if let Some(key) = &key {
            let older = self
                .items
                .iter()
                .position(|pending| pending.key.as_ref() == Some(key));
            if let Some(at) = older {
                self.items.remove(at);
            }
        }
        self.items.push_back(Pending { key, ev });
        self.bound(now);
    }

    fn bound(&mut self, now: Instant) {
        if self.items.len() > MAX_PENDING {
            self.drop_all(0, "the window fell behind", now);
        }
    }

    /// Everything pending, in order.
    fn take(&mut self) -> Vec<Pending> {
        self.deltas_since = None;
        self.items.drain(..).collect()
    }

    /// Drops `lost` events of a batch and everything pending; a resync follows. One warning per streak, counts only;
    /// "could not emit" is what the freeze soak counts (PERF.md, M21 freeze soak, item 8).
    fn drop_all(&mut self, lost: usize, why: &str, now: Instant) {
        let lost = lost + self.items.len();
        self.items.clear();
        self.deltas_since = None;
        match &mut self.broken {
            Some(broken) => broken.dropped += lost,
            None => {
                tracing::warn!(
                    "could not emit: {why}; {lost} events dropped, the window reads again once it takes a resync"
                );
                self.broken = Some(Broken {
                    dropped: lost,
                    attempts: 0,
                    next: now + retry(0),
                });
            }
        }
    }

    /// A batch ended; `lost` of it never reached the window.
    fn sent(&mut self, lost: usize, now: Instant) {
        self.busy = false;
        self.last_send = Some(now);
        if lost > 0 {
            self.drop_all(lost, "the window refused an event", now);
        }
    }

    fn resynced(&mut self, ok: bool, now: Instant) {
        self.busy = false;
        self.last_send = Some(now);
        if ok {
            if let Some(broken) = self.broken.take() {
                tracing::info!(
                    "the window took a resync after {} attempts; {} events were dropped",
                    broken.attempts + 1,
                    broken.dropped
                );
            }
        } else if let Some(broken) = &mut self.broken {
            broken.attempts += 1;
            broken.next = now + retry(broken.attempts);
        }
    }
}

/// A refused window message loses every logical event in that flush.
fn send_all(window: &dyn WindowSink, batch: &[Pending]) -> usize {
    if batch.is_empty() || window.send(batch) {
        0
    } else {
        batch.len()
    }
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The flusher: what is due goes out, or the resync while events are dropped.
    fn run(&self, flush: Duration, gap: Duration) {
        let mut queue = self.lock();
        loop {
            let now = Instant::now();
            queue = match queue.due(flush, gap) {
                None => self
                    .woken
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(at) if at > now => {
                    self.woken
                        .wait_timeout(queue, at - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                Some(_) if queue.broken.is_some() => {
                    queue.busy = true;
                    drop(queue);
                    let ok = self.window.resync();
                    let mut queue = self.lock();
                    queue.resynced(ok, Instant::now());
                    queue
                }
                Some(_) => {
                    let batch = queue.take();
                    queue.busy = true;
                    drop(queue);
                    let lost = send_all(&*self.window, &batch);
                    let mut queue = self.lock();
                    queue.sent(lost, Instant::now());
                    queue
                }
            };
        }
    }
}

impl Coalescing {
    fn new(window: Arc<dyn WindowSink>) -> Coalescing {
        Coalescing::with_timing(window, FLUSH, EVENT_GAP)
    }

    fn with_timing(window: Arc<dyn WindowSink>, flush: Duration, gap: Duration) -> Coalescing {
        let shared = Arc::new(Shared {
            window,
            queue: Mutex::default(),
            woken: Condvar::new(),
        });
        let flusher = shared.clone();
        // ponytail: one flusher thread for the app's life; it never exits, which only matters for tests
        std::thread::Builder::new()
            .name("window-flush".into())
            .spawn(move || flusher.run(flush, gap))
            .expect("start the window flusher");
        Coalescing { shared, gap }
    }

    #[cfg(test)]
    fn pending_len(&self) -> usize {
        self.shared.lock().items.len()
    }
}

impl EventSink for Coalescing {
    fn emit(&self, ev: CoreEvent) {
        let now = Instant::now();
        let mut queue = self.shared.lock();
        match ev {
            CoreEvent::AssistantDelta {
                session_id,
                id,
                delta,
            } => queue.push_delta(session_id, id, delta, now),
            // The text streamed so far goes first: the transcript item that ends a draft must not arrive before it.
            ev if queue.leading_edge(now, self.gap) => {
                let mut batch = queue.take();
                batch.push(Pending { key: None, ev });
                queue.busy = true;
                drop(queue);
                let lost = send_all(&*self.shared.window, &batch);
                self.shared.lock().sent(lost, Instant::now());
            }
            ev => queue.push_event(ev, now),
        }
        self.shared.woken.notify_one();
    }
}

/// The sink the core is opened with: events go to the window, and a session that now needs the user also gets a toast.
pub fn event_sink(app: &AppHandle, notifier: Arc<Notifier>) -> Arc<dyn EventSink> {
    let window = Arc::new(Coalescing::new(Arc::new(TauriSink(app.clone()))));
    Arc::new(NotifyingSink::new(window, notifier, app.clone()))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use ac_core::agents::event::AgentEvent;
    use ac_core::model::{
        AgentKind, Session, SessionMode, SessionState, TranscriptItem, WorkStatus,
    };

    use super::*;

    fn delta(session_id: &str, id: &str, text: &str) -> CoreEvent {
        CoreEvent::AssistantDelta {
            session_id: session_id.into(),
            id: id.into(),
            delta: text.into(),
        }
    }

    fn deltas(events: &[CoreEvent]) -> Vec<(String, String, String)> {
        events
            .iter()
            .filter_map(|ev| match ev {
                CoreEvent::AssistantDelta {
                    session_id,
                    id,
                    delta,
                } => Some((session_id.clone(), id.clone(), delta.clone())),
                _ => None,
            })
            .collect()
    }

    fn session(id: &str, title: &str) -> CoreEvent {
        CoreEvent::SessionChanged(Session {
            limits: Default::default(),
            team_limits: Default::default(),
            reconnect: None,
            watchdog_frozen: None,
            stalled_since: None,
            queue_hold: None,
            fast: None,
            switch: Default::default(),
            team: None,
            id: id.into(),
            project_id: "p".into(),
            worktree: None,
            cwd: "C:\\w".into(),
            host_id: "local".into(),
            account_id: None,
            parent_id: None,
            title: title.into(),
            creature: "triton".into(),
            auto_named: false,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            state: SessionState::WaitingInput,
            work_status: WorkStatus::InProgress,
            note: String::new(),
            pinned: false,
            ticket: None,
            unread: false,
            last_seen_seq: None,
            created_at: "2026-11-26T09:00:00Z".into(),
            updated_at: "2026-11-26T09:00:00Z".into(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
        })
    }

    fn row(session_id: &str, seq: i64) -> CoreEvent {
        CoreEvent::TranscriptAppended {
            session_id: session_id.into(),
            item: TranscriptItem {
                seq,
                at: "2026-11-26T09:00:00Z".into(),
                event: AgentEvent::Notice {
                    text: format!("row {seq}"),
                },
            },
        }
    }

    /// What the test window keeps of an event: enough to tell the order and the snapshots apart.
    fn label(ev: &CoreEvent) -> String {
        match ev {
            CoreEvent::SessionChanged(s) => format!("session {} {}", s.id, s.title),
            CoreEvent::TranscriptAppended { session_id, item } => {
                format!("row {session_id}#{}", item.seq)
            }
            CoreEvent::AssistantDelta { session_id, id, .. } => format!("delta {session_id} {id}"),
            other => other.name().into(),
        }
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Send(String, bool),
        Resync(bool),
    }

    /// A window that records what reaches it, refuses its first `refuse` calls (sends or resyncs) and takes `delay`
    /// over each send.
    #[derive(Default)]
    struct TestWindow {
        calls: Mutex<Vec<(Call, Instant)>>,
        messages: AtomicUsize,
        accepted: Mutex<Vec<CoreEvent>>,
        refuse: AtomicUsize,
        delay: Duration,
    }

    impl TestWindow {
        fn new() -> Arc<TestWindow> {
            Arc::default()
        }

        fn refusing(calls: usize) -> Arc<TestWindow> {
            Arc::new(TestWindow {
                refuse: AtomicUsize::new(calls),
                ..TestWindow::default()
            })
        }

        fn slow(delay: Duration) -> Arc<TestWindow> {
            Arc::new(TestWindow {
                delay,
                ..TestWindow::default()
            })
        }

        fn accepts(&self) -> bool {
            self.refuse
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_err()
        }

        fn record(&self, call: Call) {
            self.calls.lock().unwrap().push((call, Instant::now()));
        }

        fn calls(&self) -> Vec<Call> {
            let calls = self.calls.lock().unwrap();
            calls.iter().map(|(call, _)| call.clone()).collect()
        }

        /// The labels of the sends the window took, in order.
        fn sends(&self) -> Vec<String> {
            let calls = self.calls.lock().unwrap();
            calls
                .iter()
                .filter_map(|(call, _)| match call {
                    Call::Send(label, true) => Some(label.clone()),
                    _ => None,
                })
                .collect()
        }

        fn sent_at(&self, label: &str) -> Option<Instant> {
            let calls = self.calls.lock().unwrap();
            calls.iter().find_map(|(call, at)| match call {
                Call::Send(sent, true) if sent == label => Some(*at),
                _ => None,
            })
        }

        fn events(&self) -> Vec<CoreEvent> {
            self.accepted.lock().unwrap().clone()
        }

        fn wait_for(&self, what: &str, done: impl Fn(&TestWindow) -> bool) {
            let start = Instant::now();
            while !done(self) {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "{what}: {:?}",
                    self.calls()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    impl WindowSink for TestWindow {
        fn send(&self, batch: &[Pending]) -> bool {
            self.messages.fetch_add(1, Ordering::SeqCst);
            if !self.delay.is_zero() {
                // Keep the slow-window fixture's per-event processing cost when transport batches it.
                std::thread::sleep(self.delay * batch.len() as u32);
            }
            let ok = self.accepts();
            for pending in batch {
                if ok {
                    self.accepted.lock().unwrap().push(pending.ev.clone());
                }
                self.record(Call::Send(label(&pending.ev), ok));
            }
            ok
        }
        fn resync(&self) -> bool {
            let ok = self.accepts();
            self.record(Call::Resync(ok));
            ok
        }
    }

    // PERF.md soak: each event is a message posted to the window's thread, which queues at most 10 000.
    #[test]
    fn a_message_streamed_token_by_token_reaches_the_window_merged_and_before_what_ends_it() {
        let window = TestWindow::new();
        // no timed flush during the loop, however slow the machine: only the other event sends the deltas
        let sink = Coalescing::with_timing(window.clone(), Duration::from_secs(60), EVENT_GAP);
        for _ in 0..1000 {
            sink.emit(delta("a", "m1", "x"));
            sink.emit(delta("b", "m1", "y"));
        }
        sink.emit(CoreEvent::SessionRemoved { id: "a".into() });
        let events = window.events();
        assert_eq!(
            events.len(),
            3,
            "{} events for 2 000 deltas and one other event",
            events.len()
        );
        assert_eq!(
            deltas(&events),
            vec![
                ("a".into(), "m1".into(), "x".repeat(1000)),
                ("b".into(), "m1".into(), "y".repeat(1000)),
            ]
        );
        assert!(matches!(events[2], CoreEvent::SessionRemoved { .. }));
        assert!(!window
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Resync(_))));
    }

    #[test]
    fn a_new_message_starts_a_new_delta_and_a_lone_delta_is_not_held_back() {
        let window = TestWindow::new();
        let sink = Coalescing::new(window.clone());
        sink.emit(delta("a", "m1", "x"));
        sink.emit(delta("a", "m2", "y"));
        sink.emit(delta("a", "m2", "z"));
        window.wait_for("both deltas", |w| deltas(&w.events()).len() == 2);
        assert_eq!(
            deltas(&window.events()),
            vec![
                ("a".into(), "m1".into(), "x".into()),
                ("a".into(), "m2".into(), "yz".into()),
            ]
        );
    }

    // S-RS-1
    #[test]
    fn a_burst_of_session_changes_reaches_the_window_merged() {
        let window = TestWindow::new();
        // the whole burst falls inside one gap, however slow the machine
        let sink = Coalescing::with_timing(window.clone(), FLUSH, Duration::from_millis(500));
        for n in 0..1000 {
            sink.emit(session(&format!("s{}", n % 10), &format!("v{n}")));
        }
        let last = |id: usize| format!("session s{id} v{}", 990 + id);
        window.wait_for("each session's last snapshot", |w| {
            let sends = w.sends();
            (0..10).all(|id| sends.contains(&last(id)))
        });
        let sends = window.sends();
        assert!(
            sends.len() <= 11,
            "{} sends for 1 000 changes of 10 sessions",
            sends.len()
        );
        for id in 0..10 {
            let prefix = format!("session s{id} ");
            assert_eq!(
                sends.iter().rfind(|label| label.starts_with(&prefix)),
                Some(&last(id))
            );
        }
    }

    // S-RS-1
    #[test]
    fn failed_send_stops_then_one_resync_then_flow() {
        let window = TestWindow::refusing(3);
        let sink = Coalescing::new(window.clone());
        sink.emit(session("a", "v1"));
        window.wait_for("the refused send", |w| !w.calls().is_empty());
        sink.emit(session("b", "v1"));
        window.wait_for("b, after the resync", |w| {
            w.sends().contains(&"session b v1".to_string())
        });
        sink.emit(session("c", "v1"));
        window.wait_for("c", |w| w.sends().len() == 2);
        assert_eq!(
            window.calls(),
            vec![
                Call::Send("session a v1".into(), false),
                Call::Resync(false),
                Call::Resync(false),
                Call::Resync(true),
                Call::Send("session b v1".into(), true),
                Call::Send("session c v1".into(), true),
            ]
        );
    }

    #[test]
    fn consecutive_overflows_can_resync_without_an_intervening_send() {
        let window = TestWindow::new();
        // Hold ordinary sends until each burst overflows. Resyncs use their own retry schedule.
        let sink = Coalescing::with_timing(window.clone(), FLUSH, Duration::from_secs(60));
        sink.emit(row("a", 0));
        for burst in 0..2 {
            for seq in 1..=MAX_PENDING + 1 {
                sink.emit(row("a", (burst * (MAX_PENDING + 1) + seq) as i64));
            }
            window.wait_for("overflow recovery", |w| {
                sink.shared.lock().broken.is_none() && w.calls().len() == burst + 2
            });
        }
        // Drops are invisible to the window. Each separate overflow needs its own resync.
        assert_eq!(
            &window.calls()[1..],
            &[Call::Resync(true), Call::Resync(true)]
        );
    }

    // S-RS-1
    #[test]
    fn slow_window_never_holds_more_than_max_pending() {
        let window = TestWindow::slow(Duration::from_millis(1));
        let sink = Coalescing::new(window.clone());
        let start = Instant::now();
        let mut most = 0;
        for seq in 0..50_000 {
            sink.emit(row("a", seq));
            most = most.max(sink.pending_len());
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "the emitting thread waited for the window: {seq} rows in {:?}",
                start.elapsed()
            );
        }
        assert!(most <= MAX_PENDING, "{most} events waited for the window");
        window.wait_for("overflow recovery", |w| {
            let queue = sink.shared.lock();
            queue.broken.is_none()
                && !queue.busy
                && queue.items.is_empty()
                && w.calls().contains(&Call::Resync(true))
        });
        sink.emit(row("b", 1));
        sink.emit(row("b", 2));
        window.wait_for("ordered delivery after recovery", |w| {
            w.sends().ends_with(&["row b#1".into(), "row b#2".into()])
        });
    }

    // S-RS-1: an isolated event is not held back.
    #[test]
    fn a_lone_event_after_quiet_goes_at_once() {
        let window = TestWindow::new();
        let sink = Coalescing::new(window.clone());
        sink.emit(session("x", "v1"));
        window.wait_for("the first event", |w| w.sends().len() == 1);
        std::thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        sink.emit(session("y", "v1"));
        window.wait_for("the lone event", |w| w.sent_at("session y v1").is_some());
        let waited = window.sent_at("session y v1").unwrap() - start;
        assert!(
            waited <= Duration::from_millis(5),
            "a lone event waited {waited:?}"
        );
    }

    // S-RS-1: a card never arrives before its row.
    #[test]
    fn merged_session_change_never_overtakes_its_row() {
        let window = TestWindow::new();
        let sink = Coalescing::with_timing(window.clone(), FLUSH, Duration::from_millis(200));
        sink.emit(session("x", "v1"));
        sink.emit(session("a", "v1"));
        sink.emit(row("a", 1));
        sink.emit(session("a", "v2"));
        window.wait_for("the last snapshot", |w| {
            w.sends().contains(&"session a v2".to_string())
        });
        let sends = window.sends();
        let at = |label: &str| sends.iter().position(|sent| sent == label);
        let row_at = at("row a#1").expect("the row reached the window");
        assert!(row_at < at("session a v2").unwrap(), "{sends:?}");
        assert_eq!(
            sends[row_at..]
                .iter()
                .filter(|sent| sent.starts_with("session a "))
                .collect::<Vec<_>>(),
            ["session a v2"],
            "{sends:?}"
        );
    }

    #[test]
    fn bridge_never_merges_term_ended() {
        let now = Instant::now();
        let mut queue = Queue::default();
        for code in [Some(0), None] {
            queue.push_event(
                CoreEvent::TermEnded {
                    tab_id: "tab-1".into(),
                    code,
                },
                now,
            );
        }
        let window = TestWindow::new();
        assert_eq!(send_all(&*window, &queue.take()), 0);
        assert_eq!(window.sends(), ["term-ended", "term-ended"]);
        assert_eq!(
            window
                .events()
                .iter()
                .map(CoreEvent::payload)
                .collect::<Vec<_>>(),
            [
                serde_json::json!({ "tab_id": "tab-1", "code": 0 }),
                serde_json::json!({ "tab_id": "tab-1", "code": null }),
            ]
        );
    }

    // S-RS-11
    #[test]
    fn one_window_message_per_flush_preserves_event_order() {
        let now = Instant::now();
        let mut queue = Queue::default();
        queue.push_event(session("a", "old"), now);
        queue.push_delta("a".into(), "m".into(), "x".into(), now);
        queue.push_delta("a".into(), "m".into(), "y".into(), now);
        queue.push_event(row("a", 1), now);
        queue.push_event(session("a", "new"), now);
        let window = TestWindow::new();
        assert_eq!(send_all(&*window, &queue.take()), 0);
        assert_eq!(window.sends(), ["delta a m", "row a#1", "session a new"]);
        assert_eq!(
            deltas(&window.events()),
            [("a".into(), "m".into(), "xy".into())]
        );
        assert_eq!(window.messages.load(Ordering::SeqCst), 1);
    }

    // S-RS-11 S-RS-1
    #[test]
    fn refused_batch_counts_every_event_and_resyncs() {
        let now = Instant::now();
        let mut queue = Queue::default();
        queue.push_event(row("a", 1), now);
        queue.push_event(row("a", 2), now);
        let batch = queue.take();
        queue.busy = true;
        queue.push_event(row("a", 3), now);
        let window = TestWindow::refusing(1);
        let lost = send_all(&*window, &batch);
        queue.sent(lost, now);
        assert_eq!(queue.broken.as_ref().unwrap().dropped, 3);
        assert!(queue.take().is_empty());
        assert!(window.events().is_empty());
        assert_eq!(queue.due(FLUSH, EVENT_GAP), Some(now + retry(0)));
        queue.resynced(false, now);
        assert_eq!(queue.due(FLUSH, EVENT_GAP), Some(now + retry(1)));
        queue.resynced(window.resync(), now);
        assert!(queue.broken.is_none());
        queue.push_event(row("a", 4), now);
        assert_eq!(send_all(&*window, &queue.take()), 0);
        assert_eq!(window.sends(), ["row a#4"]);
        assert_eq!(window.messages.load(Ordering::SeqCst), 2);
    }

    // S-RS-11 S-RS-1
    #[test]
    fn quiet_flush_sends_one_message_without_waiting() {
        let window = TestWindow::new();
        let sink = Coalescing::with_timing(
            window.clone(),
            Duration::from_secs(60),
            Duration::from_secs(60),
        );
        sink.emit(delta("a", "m", "x"));
        sink.emit(row("a", 1));
        // emit returned: the leading edge already delivered both entries, without a timed flush.
        assert_eq!(window.sends(), ["delta a m", "row a#1"]);
        assert_eq!(send_all(&*window, &[]), 0);
        assert_eq!(window.messages.load(Ordering::SeqCst), 1);
    }
}
