use std::collections::HashMap;
use std::process::Command;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::proc::{self, Captured};
use crate::{CoreError, Result};

thread_local! {
    static DEADLINE: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) mod scripted {
    use super::*;
    use std::cell::RefCell;

    type Capture = dyn Fn(&str, &Command) -> Option<(Captured, i32)>;

    thread_local! {
        static CAPTURE: RefCell<Option<Box<Capture>>> = RefCell::new(None);
    }

    pub(crate) fn with_transport<T>(
        capture: impl Fn(&str, &Command) -> Option<(Captured, i32)> + 'static,
        test: impl FnOnce() -> T,
    ) -> T {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                CAPTURE.with(|slot| *slot.borrow_mut() = None);
            }
        }
        CAPTURE.with(|slot| {
            assert!(slot.borrow().is_none());
            *slot.borrow_mut() = Some(Box::new(capture));
        });
        let _reset = Reset;
        test()
    }

    pub(super) fn capture(host: &str, command: &Command) -> Option<Option<(Captured, i32)>> {
        CAPTURE.with(|slot| slot.borrow().as_ref().map(|capture| capture(host, command)))
    }
}

/// A restore's commands share one monotonic budget, including gate admission.
pub(crate) struct CommandDeadline(Option<Instant>);
impl CommandDeadline {
    pub(crate) fn new(budget: Duration) -> Self {
        Self(DEADLINE.with(|value| {
            let end = Instant::now() + budget;
            value.replace(Some(value.get().map_or(end, |outer| outer.min(end))))
        }))
    }
}
impl Drop for CommandDeadline {
    fn drop(&mut self) {
        DEADLINE.with(|value| value.set(self.0));
    }
}
pub(crate) fn remaining(timeout: Duration) -> Duration {
    DEADLINE.with(|value| {
        value.get().map_or(timeout, |end| {
            timeout.min(end.saturating_duration_since(Instant::now()))
        })
    })
}

fn check_budget() -> Result<()> {
    if remaining(Duration::MAX).is_zero() {
        Err(CoreError::DeadlineExceeded)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    User,
    Background,
}

#[derive(Default)]
struct Slot {
    running: usize,
    users: usize,
    backgrounds: usize,
}

/// Process-wide admission of bounded remote commands; PTYs and streaming probes never enter it.
#[derive(Default)]
pub struct HostGate {
    slots: Mutex<HashMap<String, Slot>>,
    changed: Condvar,
}

impl HostGate {
    pub fn global() -> &'static Self {
        static GATE: OnceLock<HostGate> = OnceLock::new();
        GATE.get_or_init(Self::default)
    }

    /// Test seam: user-priority requests waiting for admission on `host_id`.
    #[cfg(test)]
    pub(crate) fn users(&self, host_id: &str) -> usize {
        self.slots
            .lock()
            .unwrap()
            .get(host_id)
            .map_or(0, |slot| slot.users)
    }

    pub fn run(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<Captured>> {
        let _deadline = CommandDeadline::new(timeout);
        let result = self
            .run_with(host_id, priority, period, || {
                check_budget()?;
                proc::run_capture(command, remaining(timeout))
                    .ok_or_else(|| CoreError::Process("remote command failed or timed out".into()))
            })
            .transpose();
        check_budget()?;
        result
    }

    #[allow(dead_code)] // T03 interface retained for callers that need no post-admission predicate.
    pub(crate) fn run_with_code(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<(Captured, Option<i32>)>> {
        self.run_if_with_code(host_id, priority, period, || true, command, timeout)
    }

    /// [`HostGate::run_with_code`] with the check of [`HostGate::run_if`]: `ready()` false after admission runs nothing
    /// and returns `Ok(None)`.
    pub(crate) fn run_if_with_code(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        ready: impl FnOnce() -> bool,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<(Captured, Option<i32>)>> {
        #[cfg(test)]
        if let Some(captured) = scripted::capture(host_id, &command) {
            return Ok(captured.map(|(output, code)| (output, Some(code))));
        }
        let _deadline = CommandDeadline::new(timeout);
        let result = self
            .run_with(host_id, priority, period, || {
                check_budget()?;
                let ready = ready();
                check_budget()?;
                if !ready {
                    return Ok(None);
                }
                proc::run_capture_with_code(command, remaining(timeout))
                    .map(Some)
                    .ok_or_else(|| CoreError::Process("remote command failed or timed out".into()))
            })
            .transpose()
            .map(Option::flatten);
        check_budget()?;
        result
    }

    /// Final caller decision is held across spawn; output waiting never holds its guard.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_if_guarded_with_code<G>(
        &self,
        host_id: &str,
        admitted: impl FnOnce(),
        ready: impl FnOnce() -> Option<G>,
        spawned: impl FnOnce(&mut G),
        command: Command,
        timeout: Duration,
        spawn: impl FnOnce(Command) -> std::io::Result<std::process::Child>,
    ) -> Result<Option<(Captured, Option<i32>)>> {
        let _deadline = CommandDeadline::new(timeout);
        let result = self
            .run_with(host_id, Priority::User, None, || {
                admitted();
                proc::run_capture_guarded(
                    command,
                    remaining(timeout),
                    || {
                        check_budget()?;
                        let guard = ready();
                        check_budget()?;
                        Ok(guard)
                    },
                    spawned,
                    spawn,
                )
            })
            .transpose()
            .map(Option::flatten);
        check_budget()?;
        result
    }

    /// [`HostGate::run`] with a check made after admission, just before the command starts (a background read that
    /// waited may no longer be wanted): `ready()` false runs nothing and returns `Ok(None)`.
    pub(crate) fn run_if(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        ready: impl FnOnce() -> bool,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<Captured>> {
        #[cfg(test)]
        if let Some(captured) = scripted::capture(host_id, &command) {
            return Ok(captured.map(|(output, _)| output));
        }
        let _deadline = CommandDeadline::new(timeout);
        let result = self
            .run_with(host_id, priority, period, || {
                check_budget()?;
                let ready = ready();
                check_budget()?;
                if !ready {
                    return Ok(None);
                }
                proc::run_capture(command, remaining(timeout))
                    .map(Some)
                    .ok_or_else(|| CoreError::Process("remote command failed or timed out".into()))
            })
            .transpose()
            .map(Option::flatten);
        check_budget()?;
        result
    }

    pub(crate) fn run_with<T>(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        f: impl FnOnce() -> T,
    ) -> Option<T> {
        let started = Instant::now();
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot = slots.entry(host_id.into()).or_default();
        match priority {
            Priority::User => slot.users += 1,
            Priority::Background => slot.backgrounds += 1,
        }
        loop {
            let slot = slots.get_mut(host_id).expect("queued host");
            let mut remaining = if priority == Priority::Background {
                period.map(|period| period.saturating_sub(started.elapsed()))
            } else {
                None
            };
            if let Some(end) = DEADLINE.with(|value| value.get()) {
                let budget = end.saturating_duration_since(Instant::now());
                remaining = Some(remaining.map_or(budget, |wait| wait.min(budget)));
            }
            // Check staleness before admission, including after a notification frees a slot.
            let stale = remaining.is_some_and(|remaining| remaining.is_zero());
            if stale || (slot.running < 4 && (priority == Priority::User || slot.users == 0)) {
                match priority {
                    Priority::User => slot.users -= 1,
                    Priority::Background => slot.backgrounds -= 1,
                }
                if stale {
                    if slot.running == 0 && slot.users == 0 && slot.backgrounds == 0 {
                        slots.remove(host_id);
                    }
                    self.changed.notify_all();
                    return None;
                }
                slot.running += 1;
                break;
            }
            slots = if let Some(remaining) = remaining {
                self.changed
                    .wait_timeout(slots, remaining)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            } else {
                self.changed
                    .wait(slots)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
            };
        }
        self.changed.notify_all();
        drop(slots);
        let _permit = Permit {
            gate: self,
            host_id,
        };
        Some(f())
    }
}

/// Return the slot on success, error or unwind; command execution never holds the mutex.
struct Permit<'a> {
    gate: &'a HostGate,
    host_id: &'a str,
}
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut slots = self
            .gate
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot = slots.get_mut(self.host_id).expect("running host");
        slot.running -= 1;
        if slot.running == 0 && slot.users == 0 && slot.backgrounds == 0 {
            slots.remove(self.host_id);
        }
        self.gate.changed.notify_all();
    }
}

/// Callers supply fixed action/outcome keys, never command lines or user text.
pub(crate) fn ops_log(host_id: &str, session_id: Option<&str>, action: &str, outcome: &str) {
    tracing::info!(target: "ac::ops", host = host_id, session = session_id.unwrap_or_default(), action, outcome);
}

/// Small dependency-free event collector, reusable by security tests in later M13 tasks.
#[cfg(any(test, feature = "testing"))]
pub mod log_capture {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use tracing::{span, Event, Metadata, Subscriber};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CapturedEvent {
        pub target: String,
        pub fields: BTreeMap<String, String>,
    }
    struct Collector(Arc<Mutex<Vec<CapturedEvent>>>);
    struct Fields(BTreeMap<String, String>);
    impl tracing::field::Visit for Fields {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            self.0.insert(field.name().into(), format!("{value:?}"));
        }
        fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
            self.0.insert(field.name().into(), value.into());
        }
    }
    impl Subscriber for Collector {
        fn max_level_hint(&self) -> Option<tracing::metadata::LevelFilter> {
            Some(tracing::metadata::LevelFilter::TRACE)
        }
        fn register_callsite(
            &self,
            _: &'static Metadata<'static>,
        ) -> tracing::subscriber::Interest {
            // Other tests emit through the same callsites without a subscriber. Recheck the
            // current thread's subscriber rather than caching an unconditional decision.
            tracing::subscriber::Interest::sometimes()
        }
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
            span::Id::from_u64(1)
        }
        fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
        fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
        fn enter(&self, _: &span::Id) {}
        fn exit(&self, _: &span::Id) {}
        fn event(&self, event: &Event<'_>) {
            let mut fields = Fields(BTreeMap::new());
            event.record(&mut fields);
            self.0.lock().unwrap().push(CapturedEvent {
                target: event.metadata().target().into(),
                fields: fields.0,
            });
        }
    }
    pub fn capture(f: impl FnOnce()) -> Vec<CapturedEvent> {
        let events = Arc::new(Mutex::new(Vec::new()));
        tracing::subscriber::with_default(Collector(events.clone()), || {
            tracing::callsite::rebuild_interest_cache();
            f();
        });
        let captured = events.lock().unwrap().clone();
        captured
    }

    /// The install test must also see events from the PTY reader and waiter threads.
    pub fn capture_global(f: impl FnOnce()) -> Vec<CapturedEvent> {
        static EVENTS: std::sync::OnceLock<Arc<Mutex<Vec<CapturedEvent>>>> =
            std::sync::OnceLock::new();
        static CAPTURE: Mutex<()> = Mutex::new(());
        let _capture = CAPTURE.lock().unwrap();
        let events = EVENTS.get_or_init(|| {
            let events = Arc::new(Mutex::new(Vec::new()));
            tracing::subscriber::set_global_default(Collector(events.clone())).unwrap();
            events
        });
        events.lock().unwrap().clear();
        f();
        let captured = events.lock().unwrap().clone();
        captured
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::thread;

    // S-UB-7: final decision remains locked through spawn, not through output collection.
    #[test]
    fn guarded_decision_is_held_until_spawn_returns() {
        let gate = HostGate::default();
        let lock = Mutex::new(false);
        let mut command = proc::cmd("cmd.exe");
        command.args(["/D", "/C", "exit", "0"]);
        let result = gate.run_if_guarded_with_code(
            "host",
            || {},
            || Some(lock.lock().unwrap()),
            |guard| **guard = true,
            command,
            Duration::from_secs(5),
            |mut command| {
                assert!(
                    lock.try_lock().is_err(),
                    "decision guard dropped before spawn"
                );
                command.spawn()
            },
        );
        assert!(result.unwrap().is_some());
        assert!(*lock.try_lock().unwrap());
    }

    // S-UB-7: expiry after the decision is still not a sent command.
    #[test]
    fn guarded_decision_expiry_never_spawns_or_marks_sent() {
        let gate = HostGate::default();
        let lock = Mutex::new(false);
        let _deadline = CommandDeadline::new(Duration::from_secs(5));
        let result = gate.run_if_guarded_with_code(
            "host",
            || {},
            || {
                let guard = lock.lock().unwrap();
                DEADLINE.with(|value| value.set(Some(Instant::now())));
                Some(guard)
            },
            |_| panic!("not sent"),
            proc::cmd("must-not-run"),
            Duration::from_secs(5),
            |_| panic!("expired decision must never spawn"),
        );
        assert!(matches!(result, Err(CoreError::DeadlineExceeded)));
        assert!(!*lock.try_lock().unwrap());
    }

    // S-UB-3
    #[test]
    fn ready_budget_overrun_is_an_error() {
        for (with_code, predicate_result) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let gate = HostGate::default();
            let _deadline = CommandDeadline::new(Duration::from_millis(10));
            let ready = || {
                std::thread::sleep(Duration::from_millis(25));
                predicate_result
            };
            let command = crate::proc::cmd("must-not-run");
            let result = if with_code {
                gate.run_if_with_code(
                    "h",
                    Priority::User,
                    None,
                    ready,
                    command,
                    Duration::from_secs(30),
                )
                .map(|_| ())
            } else {
                gate.run_if(
                    "h",
                    Priority::User,
                    None,
                    ready,
                    command,
                    Duration::from_secs(30),
                )
                .map(|_| ())
            };
            assert!(
                matches!(result, Err(CoreError::DeadlineExceeded)),
                "predicate overrun must be a distinct timeout, not refusal"
            );
        }
    }

    // S-UB-3
    #[test]
    fn expired_budget_skips_predicate_and_nested_deadline_cannot_extend_it() {
        let gate = HostGate::default();
        let _deadline = CommandDeadline::new(Duration::ZERO);
        for with_code in [false, true] {
            let ready = || panic!("expired budget must not run the running read");
            let command = crate::proc::cmd("must-not-run");
            let result = if with_code {
                gate.run_if_with_code(
                    "host",
                    Priority::User,
                    None,
                    ready,
                    command,
                    Duration::from_secs(30),
                )
                .map(|_| ())
            } else {
                gate.run_if(
                    "host",
                    Priority::User,
                    None,
                    ready,
                    command,
                    Duration::from_secs(30),
                )
                .map(|_| ())
            };
            assert!(matches!(result, Err(CoreError::DeadlineExceeded)));
        }
    }

    // All four closures remain alive until the test releases them, including on assertion failure.
    fn occupied(f: impl FnOnce(Arc<HostGate>, &mut Vec<mpsc::Sender<()>>)) {
        let gate = Arc::new(HostGate::default());
        thread::scope(|scope| {
            let (started, ready) = mpsc::channel();
            let mut releases = Vec::new();
            for _ in 0..4 {
                let (release, wait) = mpsc::channel();
                releases.push(release);
                let gate = gate.clone();
                let started = started.clone();
                scope.spawn(move || {
                    gate.run_with("host", Priority::User, None, || {
                        started.send(()).unwrap();
                        let _ = wait.recv();
                    })
                });
            }
            for _ in 0..4 {
                ready.recv_timeout(Duration::from_secs(3)).unwrap();
            }
            f(gate, &mut releases);
            drop(releases);
        });
    }

    fn queued(gate: &HostGate, users: usize, backgrounds: usize) {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let slots = gate.slots.lock().unwrap();
            let slot = slots.get("host").unwrap();
            if slot.users == users && slot.backgrounds == backgrounds {
                return;
            }
            drop(slots);
            assert!(Instant::now() < deadline, "requests did not queue");
            thread::yield_now();
        }
    }

    // S-UB-3: every probe of a host goes through its production entry point (`*_with`, `tmux_capture_on`,
    // `finder_transport`), which builds the check of the running distros itself from the reader it is given. A
    // pretend reader and a pretend command (`cmd.exe` writing a marker) sit behind them, so the test fails for an
    // entry point that reads only before queuing, never reads, or reads somewhere the gate does not hold.
    #[test]
    fn stopped_while_queued_probe_paths_run_nothing() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for path in [
            "preflight",
            "ports",
            "git",
            "tmux has-session",
            "conversation",
            "health",
        ] {
            let dir = crate::testing::temp_dir();
            let marker = dir.path().join("ran.txt");
            let host = crate::model::Host {
                id: "host".into(),
                kind: crate::model::HostKind::Wsl,
                name: "pretend".into(),
                distro: Some("ac-test-pretend".into()),
                target: None,
                ssh_endpoint: None,
                ssh_config_route: false,
                ssh_checked: None,
                work_root: None,
                enabled: true,
            };
            let running = Arc::new(AtomicBool::new(true));
            let checked = Arc::new(AtomicBool::new(false));
            let mut pending = None;
            occupied(|gate, _| {
                let running_read = running.clone();
                let checked_read = checked.clone();
                let marker = marker.clone();
                let queued_gate = gate.clone();
                pending = Some(thread::spawn(move || {
                    let gate = queued_gate;
                    // The reader of `wsl.exe -l -q --running`: it must be asked after admission, never before.
                    let reader = || {
                        checked_read.store(true, Ordering::SeqCst);
                        Some(if running_read.load(Ordering::SeqCst) {
                            vec!["ac-test-pretend".to_string()]
                        } else {
                            Vec::new()
                        })
                    };
                    let program = std::path::Path::new("cmd.exe");
                    let args: Vec<std::ffi::OsString> = vec![
                        "/D".into(),
                        "/C".into(),
                        "echo".into(),
                        "ran".into(),
                        ">".into(),
                        marker.into(),
                    ];
                    let fake_command = || {
                        let mut command = crate::proc::cmd(program);
                        command.args(&args);
                        command
                    };
                    match path {
                        "preflight" => assert!(crate::hosts::preflight::run_host_with(
                            &gate, &host, program, &args, reader
                        )
                        .unwrap()
                        .is_none()),
                        "ports" => assert!(crate::hosts::ports::run_listing_with(
                            &gate, &host, program, &args, reader
                        )
                        .is_none()),
                        "git" => assert!(crate::git::Runner::Host(host.clone())
                            .capture_allow_codes_with(&gate, program, &args, &[0], reader)
                            .is_err()),
                        "tmux has-session" => assert!(crate::sessions::terminal::tmux_capture_on(
                            &gate, &host, program, &args, reader
                        )
                        .is_err()),
                        "conversation" => assert!(crate::hosts::conversation::finder_transport(
                            &gate,
                            &host,
                            Priority::User,
                            reader
                        )(fake_command())
                        .unwrap()
                        .is_none()),
                        "health" => assert!(crate::hosts::health::read_via(
                            &host,
                            &|| true,
                            reader,
                            |_, ready| gate.run_if(
                                &host.id,
                                Priority::User,
                                None,
                                ready,
                                fake_command(),
                                Duration::from_secs(30)
                            )
                        )
                        .unwrap()
                        .is_none()),
                        _ => unreachable!(),
                    }
                }));
                queued(&gate, 1, 0);
                assert!(
                    !checked.load(Ordering::SeqCst),
                    "read must wait for admission: {path}"
                );
                running.store(false, Ordering::SeqCst);
            });
            pending.unwrap().join().unwrap();
            assert!(
                checked.load(Ordering::SeqCst),
                "{path} never read after admission"
            );
            assert!(!marker.exists(), "stopped distro ran probe: {path}");
        }
    }

    // S-UB-13
    #[test]
    fn gate_caps_four_per_host() {
        let (sent, got) = mpsc::channel();
        let mut pending = None;
        occupied(|gate, _| {
            pending = Some({
                let gate = gate.clone();
                thread::spawn(move || {
                    gate.run_with("host", Priority::User, None, || sent.send(()).unwrap())
                })
            });
            queued(&gate, 1, 0);
            assert!(got.try_recv().is_err());
        });
        pending.unwrap().join().unwrap();
        got.recv_timeout(Duration::from_secs(3)).unwrap();
    }

    // S-UB-13
    #[test]
    fn user_action_jumps_background() {
        let (sent, got) = mpsc::channel();
        let mut pending = Vec::new();
        let (release_user, wait_user) = mpsc::channel::<()>();
        let mut wait_user = Some(wait_user);
        occupied(|gate, releases| {
            for priority in [Priority::Background, Priority::User] {
                let gate_copy = gate.clone();
                let sent = sent.clone();
                let wait = if priority == Priority::User {
                    wait_user.take()
                } else {
                    None
                };
                pending.push(thread::spawn(move || {
                    gate_copy.run_with("host", priority, None, || {
                        sent.send(priority).unwrap();
                        if let Some(wait) = wait {
                            let _ = wait.recv();
                        }
                    })
                }));
                queued(&gate, usize::from(priority == Priority::User), 1);
            }
            drop(releases.pop());
            assert_eq!(
                got.recv_timeout(Duration::from_secs(3)).unwrap(),
                Priority::User
            );
            assert!(got.try_recv().is_err());
            drop(release_user);
        });
        for pending in pending {
            pending.join().unwrap();
        }
        assert_eq!(
            got.recv_timeout(Duration::from_secs(3)).unwrap(),
            Priority::Background
        );
    }

    // S-UB-13
    #[test]
    fn stale_background_is_skipped() {
        occupied(|gate, releases| {
            let (sent, got) = mpsc::channel();
            let request_gate = gate.clone();
            thread::spawn(move || {
                let result = request_gate.run_with(
                    "host",
                    Priority::Background,
                    Some(Duration::from_millis(10)),
                    || panic!("stale closure ran"),
                );
                let _ = sent.send(result);
            });
            let result = got.recv_timeout(Duration::from_secs(3));
            releases.clear();
            assert_eq!(
                result.expect("stale request did not finish within 3 seconds"),
                None::<()>
            );
            assert_eq!(
                gate.slots
                    .lock()
                    .unwrap()
                    .get("host")
                    .map_or(0, |slot| slot.backgrounds),
                0
            );
        });
    }

    // S-UB-13
    #[test]
    fn ready_is_rechecked_after_admission_and_a_refused_command_never_starts() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = crate::testing::temp_dir();
        let marker = dir.path().join("ran.txt");
        let command = || {
            let mut command = proc::cmd("cmd.exe");
            command.args(["/D", "/C", "echo", "ran", ">"]).arg(&marker);
            command
        };
        let distro_up = Arc::new(AtomicBool::new(true));
        occupied(|gate, releases| {
            let (sent, got) = mpsc::channel();
            let (request_gate, up, command) = (gate.clone(), distro_up.clone(), command());
            thread::spawn(move || {
                let result = request_gate.run_if_with_code(
                    "host",
                    Priority::User,
                    None,
                    || up.load(Ordering::SeqCst),
                    command,
                    Duration::from_secs(10),
                );
                let _ = sent.send(result);
            });
            queued(&gate, 1, 0);
            // The distro stopped while the request waited for a slot.
            distro_up.store(false, Ordering::SeqCst);
            releases.clear();
            let result = got
                .recv_timeout(Duration::from_secs(5))
                .expect("queued request did not finish within 5 seconds");
            assert!(matches!(result, Ok(None)), "nothing ran");
            assert!(!marker.exists(), "the command was never started");
        });
        let gate = HostGate::default();
        let (_, code) = gate
            .run_if_with_code(
                "host",
                Priority::User,
                None,
                || true,
                command(),
                Duration::from_secs(10),
            )
            .unwrap()
            .unwrap();
        assert_eq!(code, Some(0));
        assert!(marker.exists(), "a ready request runs");
    }

    // S-UB-13
    #[test]
    fn hosts_are_independent() {
        occupied(|gate, releases| {
            let (sent, got) = mpsc::channel();
            thread::spawn(move || {
                let result = gate.run_with("other", Priority::User, None, || 42);
                let _ = sent.send(result);
            });
            let result = got.recv_timeout(Duration::from_secs(3));
            releases.clear();
            assert_eq!(
                result.expect("independent host did not finish within 3 seconds"),
                Some(42)
            )
        });
    }

    // S-UB-13
    #[test]
    fn attach_not_counted() {
        let source = include_str!("../sessions/terminal.rs");
        // Only the attach path, after the bounded has-session/preflight calls, is exempt.
        let attach = source.split("let (program, args) = guarded_remote_argv(context, session, RemoteTerminalAction::Attach)?;")
            .nth(1).unwrap().split("pub fn host_quick_terminal").next().unwrap();
        let compact: String = attach.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(compact.contains("io.open(&self.pty,"));
        assert!(!compact.contains("HostGate") && !compact.contains("remote_capture("));
        // Rustfmt may put the arguments on separate lines; inspect the IO trait
        // independently of the attach call site as well.
        let io = source
            .split("trait RetryIo")
            .nth(1)
            .unwrap()
            .split("struct SystemRetryIo")
            .next()
            .unwrap();
        let io: String = io.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(io.contains("pty.open_checked(id,spec,hooks,reservation,valid)"));
        let probe = include_str!("../monitor/remote.rs");
        let production = probe.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("HostGate"));
    }

    // Lex only code: braces and call-like text in comments or literals are not Rust syntax.
    pub(crate) fn rust_tokens(source: &str) -> Vec<&str> {
        let bytes = source.as_bytes();
        let character = regex::Regex::new(r"^'(?:[^'\\\n]|\\(?:.|u\{[0-9a-fA-F_]+\}))'").unwrap();
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"//") {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i..].starts_with(b"/*") {
                i += 2;
                let mut depth = 1;
                while i < bytes.len() && depth > 0 {
                    if bytes[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            if bytes[i] == b'r' {
                let mut quote = i + 1;
                while bytes.get(quote) == Some(&b'#') {
                    quote += 1;
                }
                if bytes.get(quote) == Some(&b'"') {
                    let hashes = quote - i - 1;
                    i = quote + 1;
                    while i < bytes.len() {
                        if bytes[i] == b'"'
                            && bytes
                                .get(i + 1..i + 1 + hashes)
                                .is_some_and(|end| end.iter().all(|b| *b == b'#'))
                        {
                            i += 1 + hashes;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
            }
            if bytes[i] == b'"' {
                i += 1;
                while i < bytes.len() {
                    match bytes[i] {
                        b'\\' => i = (i + 2).min(bytes.len()),
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                continue;
            }
            if bytes[i] == b'\'' {
                if let Some(literal) = character.find(&source[i..]) {
                    i += literal.end();
                    continue;
                }
            }
            let start = i;
            let ch = source[i..].chars().next().unwrap();
            i += ch.len_utf8();
            if ch.is_alphabetic() || ch == '_' {
                while i < bytes.len() {
                    let ch = source[i..].chars().next().unwrap();
                    if !ch.is_alphanumeric() && ch != '_' {
                        break;
                    }
                    i += ch.len_utf8();
                }
            }
            if !ch.is_whitespace() {
                tokens.push(&source[start..i]);
            }
        }
        tokens
    }

    /// Every production run_capture/run_capture_with_code/run_capture_guarded mention outside proc.rs and
    /// hosts/gate.rs must fit a reviewed LOCAL (file, enclosing fn, count) allowance.
    /// No host_argv text is required to trigger this rule. Test modules are stripped;
    /// closures count toward their enclosing fn. Any new/extra call needs review.
    fn capture_violations(file: &str, source: &str) -> Vec<String> {
        const LOCAL: &[(&str, &str, usize)] = &[
            ("ops/mod.rs", "local", 1), // OpsRunner local-only process seam; remote uses HostGate.
            ("auth.rs", "check", 2),    // Local Claude/Codex auth status_command.
            ("diagnostics.rs", "windows_version_with", 1), // Local cmd.exe ver.
            ("git/worktree.rs", "refresh_local_base_with_timeout", 1), // Local git fetch.
            ("monitor/info.rs", "capture", 1), // Local registry/WSL version/Docker info.
            ("monitor/remote.rs", "read_wsl_running", 1), // WSL --running listing, never exec.
            ("sessions/hooks/worktree.rs", "run_script", 1), // Local PowerShell hook.
            ("sessions/hooks/worktree.rs", "capture_archive", 1), // Local PowerShell archive hook.
            ("sessions/hooks/worktree.rs", "directory_junction", 1), // Local cmd.exe mklink.
        ];
        let tokens = rust_tokens(source);
        let mut stack = Vec::new();
        let mut pending_fn = None;
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        let mut i = 0;
        while i < tokens.len() {
            if tokens[i..].starts_with(&["#", "[", "cfg", "(", "test", ")", "]", "mod"]) {
                i += 8;
                while i < tokens.len() && !["{", ";"].contains(&tokens[i]) {
                    i += 1;
                }
                if tokens.get(i) == Some(&"{") {
                    let mut depth = 1;
                    i += 1;
                    while i < tokens.len() && depth > 0 {
                        match tokens[i] {
                            "{" => depth += 1,
                            "}" => depth -= 1,
                            _ => {}
                        }
                        i += 1;
                    }
                } else {
                    i += 1;
                }
                continue;
            }
            match tokens[i] {
                "fn" => pending_fn = tokens.get(i + 1).copied(),
                "{" => stack.push(pending_fn.take()),
                "}" => {
                    stack.pop();
                }
                ";" => pending_fn = None,
                // Any mention (call, turbofish, fn pointer, `use` alias) counts; comments are already stripped.
                "run_capture" | "run_capture_with_code" | "run_capture_guarded" => {
                    let name = stack
                        .iter()
                        .rev()
                        .find_map(|name| *name)
                        .unwrap_or("<outside fn>");
                    *counts.entry(name).or_default() += 1;
                }
                _ => {}
            }
            i += 1;
        }
        counts
            .into_iter()
            .filter_map(|(name, count)| {
                let allowed = LOCAL
                    .iter()
                    .find(|(path, function, _)| *path == file && *function == name)
                    .map_or(0, |(_, _, count)| *count);
                (count > allowed)
                    .then(|| format!("{file}::{name} ({count} calls, allowed {allowed})"))
            })
            .collect()
    }

    // S-UB-13
    #[test]
    fn gate_scanner_catches_a_file_without_host_argv() {
        let violations = capture_violations(
            "new.rs",
            "fn bypass() { proc::run_capture(command, timeout); }",
        );
        assert_eq!(violations, ["new.rs::bypass (1 calls, allowed 0)"]);
    }

    // S-UB-13
    #[test]
    fn gate_scanner_catches_guarded_turbofish_and_fn_pointer() {
        let violations = capture_violations(
            "hosts/new.rs",
            "fn a() { proc::run_capture_guarded(c, t, r, s, p); } fn b() { proc::run_capture_guarded::<()>(c, t, r, s, p); } fn c() { x.map(proc::run_capture); }",
        );
        assert_eq!(
            violations,
            [
                "hosts/new.rs::a (1 calls, allowed 0)",
                "hosts/new.rs::b (1 calls, allowed 0)",
                "hosts/new.rs::c (1 calls, allowed 0)",
            ]
        );
    }

    // S-UB-13
    #[test]
    fn gate_scanner_catches_extra_calls_in_an_allowed_function() {
        let violations = capture_violations(
            "monitor/remote.rs",
            "fn read_wsl_running() { proc::run_capture(command, Duration::from_secs(3)); proc::run_capture(command, Duration::from_secs(3)); }",
        );
        assert_eq!(
            violations,
            ["monitor/remote.rs::read_wsl_running (2 calls, allowed 1)"]
        );
    }

    /// Scan every core Rust source file using the local-call rule above.
    // S-UB-13
    #[test]
    fn every_remote_one_shot_goes_through_the_gate() {
        fn walk(root: &std::path::Path, path: &std::path::Path, violations: &mut Vec<String>) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, violations);
                    continue;
                }
                let file = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if path.extension().and_then(|s| s.to_str()) != Some("rs")
                    || file == "proc.rs"
                    || file == "hosts/gate.rs"
                {
                    continue;
                }
                violations.extend(capture_violations(
                    &file,
                    &std::fs::read_to_string(&path).unwrap(),
                ));
            }
        }
        let mut violations = Vec::new();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        walk(&root, &root, &mut violations);
        assert!(
            violations.is_empty(),
            "remote one-shots bypass gate: {violations:?}"
        );
    }

    // S-UB-15
    #[test]
    fn ops_log_has_no_free_text() {
        let log: fn(&str, Option<&str>, &str, &str) = ops_log;
        let events =
            log_capture::capture(|| log("pretend-host", Some("pretend-session"), "stop", "sent"));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].target, "ac::ops");
        assert_eq!(
            events[0].fields,
            std::collections::BTreeMap::from([
                ("host".into(), "pretend-host".into()),
                ("session".into(), "pretend-session".into()),
                ("action".into(), "stop".into()),
                ("outcome".into(), "sent".into()),
            ])
        );
    }

    #[test]
    fn slot_released_on_error_and_panic() {
        let gate = HostGate::default();
        assert_eq!(
            gate.run_with(
                "host",
                Priority::User,
                Some(Duration::ZERO),
                || Err::<(), _>("refused")
            ),
            Some(Err("refused"))
        );
        let panic = std::panic::catch_unwind(|| {
            gate.run_with("host", Priority::User, None, || panic!("pretend failure"))
        });
        assert!(panic.is_err());
        assert!(gate.slots.lock().unwrap().is_empty());
        assert_eq!(
            gate.run_with(
                "host",
                Priority::Background,
                Some(Duration::from_secs(1)),
                || 42
            ),
            Some(42)
        );
        assert!(gate.slots.lock().unwrap().is_empty());
    }
}
