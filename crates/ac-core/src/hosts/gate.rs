use std::collections::HashMap;
use std::process::Command;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::proc::{self, Captured};
use crate::{CoreError, Result};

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

    pub fn run(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<Captured>> {
        self.run_with(host_id, priority, period, || {
            proc::run_capture(command, timeout)
                .ok_or_else(|| CoreError::Process("remote command failed or timed out".into()))
        })
        .transpose()
    }

    pub(crate) fn run_with_code(
        &self,
        host_id: &str,
        priority: Priority,
        period: Option<Duration>,
        command: Command,
        timeout: Duration,
    ) -> Result<Option<(Captured, Option<i32>)>> {
        self.run_with(host_id, priority, period, || {
            proc::run_capture_with_code(command, timeout)
                .ok_or_else(|| CoreError::Process("remote command failed or timed out".into()))
        })
        .transpose()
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
            let remaining = if priority == Priority::Background {
                period.map(|period| period.saturating_sub(started.elapsed()))
            } else {
                None
            };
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
// Used by subsequent M13 security tasks.
#[allow(dead_code)]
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
        tracing::subscriber::with_default(Collector(events.clone()), f);
        let captured = events.lock().unwrap().clone();
        captured
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::thread;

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
        occupied(|gate, _| {
            assert_eq!(
                gate.run_with(
                    "host",
                    Priority::Background,
                    Some(Duration::from_millis(10)),
                    || panic!("stale closure ran")
                ),
                None::<()>
            );
            assert_eq!(
                gate.slots.lock().unwrap().get("host").unwrap().backgrounds,
                0
            );
        });
    }

    // S-UB-13
    #[test]
    fn hosts_are_independent() {
        occupied(|gate, _| {
            assert_eq!(
                gate.run_with("other", Priority::User, None, || 42),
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
        assert!(compact.contains("self.pty.open("));
        assert!(!compact.contains("HostGate") && !compact.contains("remote_capture("));
        let probe = include_str!("../monitor/remote.rs");
        let production = probe.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("HostGate"));
    }

    /// Conservative file-level rule: a production file mentioning host_argv cannot call
    /// proc::run_capture[_with_code]. Two exact local calls are exempt: local Git fetch
    /// and WSL's running-distro listing (not exec). Test modules are excluded. No aliases
    /// of run_capture may be imported by those files. Any new mixed local/remote file
    /// must add a reviewed, exact local-call exemption rather than bypass the gate.
    // S-UB-13
    #[test]
    fn every_remote_one_shot_goes_through_the_gate() {
        fn walk(path: &std::path::Path, violations: &mut Vec<String>) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, violations);
                    continue;
                }
                if path.extension().and_then(|s| s.to_str()) != Some("rs")
                    || path.file_name().unwrap() == "gate.rs"
                {
                    continue;
                }
                let source = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("\r\n", "\n");
                let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
                if !source.contains("host_argv") {
                    continue;
                }
                let source = if path.ends_with("git/worktree.rs") {
                    source.replace(
                        "crate::proc::run_capture(super::command(repo, args), timeout)",
                        "LOCAL_FETCH",
                    )
                } else if path.ends_with("monitor/remote.rs") {
                    assert!(source.contains("command.args([\"-l\", \"-q\", \"--running\"]);"));
                    source.replace(
                        "proc::run_capture(command, Duration::from_secs(3))",
                        "LOCAL_WSL_LIST",
                    )
                } else {
                    source.to_owned()
                };
                if source.contains("run_capture")
                    && source.lines().any(|line| {
                        !line.trim_start().starts_with("//") && line.contains("run_capture")
                    })
                {
                    violations.push(
                        path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                            .unwrap()
                            .display()
                            .to_string(),
                    );
                }
            }
        }
        let mut violations = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut violations,
        );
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
