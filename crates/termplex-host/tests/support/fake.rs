// The integration suites use different parts of this fixture.
#![allow(dead_code)]

use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
use termplex_host::{
    backend::{TerminalBackend, TerminalProcess},
    protocol::{EndMode, ErrorKind, Frame, HostError, HostResult, Message, SignalKind, Spec},
    terminals::TerminalOutput,
};

#[derive(Default)]
pub struct RecordingBackend(AtomicUsize);

impl RecordingBackend {
    pub fn effects(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
pub struct FakeBackend {
    processes: Mutex<Vec<Arc<FakeProcess>>>,
    fail: AtomicBool,
}

impl FakeBackend {
    pub fn spawns(&self) -> usize {
        self.processes.lock().unwrap().len()
    }
    pub fn last(&self) -> Arc<FakeProcess> {
        self.processes.lock().unwrap().last().unwrap().clone()
    }
    pub fn fail_next_spawn(&self) {
        self.fail.store(true, Ordering::Relaxed);
    }
}

impl TerminalBackend for FakeBackend {
    fn spawn(
        &self,
        spec: &Spec,
        output: Arc<TerminalOutput>,
    ) -> HostResult<Arc<dyn TerminalProcess>> {
        if self.fail.swap(false, Ordering::Relaxed) {
            return Err(HostError {
                code: ErrorKind::Io,
                message: "fixture spawn failed".into(),
                written: None,
            });
        }
        let mut processes = self.processes.lock().unwrap();
        let process = Arc::new(FakeProcess {
            pid: 100 + processes.len() as u32,
            output,
            input: Mutex::default(),
            blocked: Mutex::default(),
            size: Mutex::new((spec.cols, spec.rows)),
            interrupts: AtomicUsize::default(),
            partial: AtomicBool::default(),
        });
        processes.push(process.clone());
        Ok(process)
    }
}

pub struct FakeProcess {
    pid: u32,
    pub output: Arc<TerminalOutput>,
    input: Mutex<Vec<u8>>,
    blocked: Mutex<Option<Arc<WriteLatch>>>,
    size: Mutex<(u16, u16)>,
    interrupts: AtomicUsize,
    partial: AtomicBool,
}

impl FakeProcess {
    pub fn take_input(&self) -> Vec<u8> {
        std::mem::take(&mut *self.input.lock().unwrap())
    }
    pub fn last_size(&self) -> (u16, u16) {
        *self.size.lock().unwrap()
    }
    pub fn interrupts(&self) -> usize {
        self.interrupts.load(Ordering::Relaxed)
    }
    pub fn partial_next_write(&self) {
        self.partial.store(true, Ordering::Relaxed);
    }
    pub fn block_next_write(&self) -> Arc<WriteLatch> {
        let latch = Arc::<WriteLatch>::default();
        *self.blocked.lock().unwrap() = Some(latch.clone());
        latch
    }
}

impl TerminalProcess for FakeProcess {
    fn identity(&self) -> (u32, u64) {
        (self.pid, 10000 + u64::from(self.pid))
    }
    fn write(&self, bytes: &[u8]) -> HostResult<u32> {
        let latch = self.blocked.lock().unwrap().take();
        if let Some(latch) = &latch {
            latch.block_writer();
        }
        let bytes = if self.partial.swap(false, Ordering::Relaxed) {
            &bytes[..1]
        } else {
            bytes
        };
        self.input.lock().unwrap().extend_from_slice(bytes);
        if latch.is_none() {
            self.output.record(bytes);
        }
        Ok(bytes.len() as u32)
    }
    fn resize(&self, cols: u16, rows: u16) -> HostResult<()> {
        *self.size.lock().unwrap() = (cols, rows);
        Ok(())
    }
    fn signal(&self, _kind: SignalKind, _end_mode: EndMode) -> HostResult<()> {
        self.interrupts.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Default)]
pub struct WriteLatch {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}
impl WriteLatch {
    pub fn wait_for_writer(&self) {
        let (_state, timeout) = self
            .changed
            .wait_timeout_while(
                self.state.lock().unwrap(),
                Duration::from_secs(5),
                |state| !state.0,
            )
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "fixture writer did not reach the barrier"
        );
    }
    pub fn release(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }
    fn block_writer(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        let (_state, timeout) = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(5), |state| !state.1)
            .unwrap();
        assert!(!timeout.timed_out(), "fixture writer release timed out");
    }
}

impl TerminalBackend for RecordingBackend {
    fn apply(&self, _request: Frame) -> HostResult<Message> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Message::Ok)
    }
}
