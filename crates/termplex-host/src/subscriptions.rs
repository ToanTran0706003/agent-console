use crate::{
    output::{Output, Replay},
    protocol::{ErrorKind, HostError, HostResult, Message},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const HIGH: u64 = 512 * 1024;
const LOW: u64 = 128 * 1024;
const DEADLINE: Duration = Duration::from_secs(60);
pub(crate) const CHUNK: usize = 64 * 1024;
pub(crate) type Event = (Message, Vec<u8>);

struct Snapshot {
    replay: Arc<Replay>,
    announced: bool,
    missing: Option<(u64, u64)>,
}

pub(crate) struct Subscriber {
    pub(crate) connection: u64,
    next: u64,
    acked: u64,
    sent: u64,
    pub(crate) paused_at: Option<Instant>,
    expired: bool,
    exit_sent: bool,
    snapshot: Option<Snapshot>,
}

impl Subscriber {
    pub(crate) fn new(connection: u64, next: u64) -> Self {
        Self {
            connection,
            next,
            acked: next - 1,
            sent: next - 1,
            paused_at: None,
            expired: false,
            exit_sent: false,
            snapshot: None,
        }
    }

    pub(crate) fn resync(&mut self, replay: Arc<Replay>, missing: bool) {
        let gap = missing.then(|| (self.next, replay.from_seq - 1));
        self.next = replay.from_seq;
        self.sent = self.next - 1;
        self.acked = self.sent;
        self.snapshot = Some(Snapshot {
            replay,
            announced: false,
            missing: gap,
        });
    }

    pub(crate) fn ack(&mut self, seq: u64) -> HostResult<()> {
        if self.expired {
            return Err(missing());
        }
        if seq > self.sent {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "acknowledgment is ahead of sent output",
            ));
        }
        self.acked = self.acked.max(seq);
        if self.sent - self.acked < LOW {
            self.paused_at = None;
        }
        Ok(())
    }

    pub(crate) fn tick(&mut self, now: Instant) {
        if self
            .paused_at
            .is_some_and(|since| now.saturating_duration_since(since) >= DEADLINE)
        {
            self.expired = true;
            self.paused_at = None;
            self.snapshot = None;
        }
    }

    pub(crate) fn expired(&self) -> bool {
        self.expired
    }

    pub(crate) fn event(
        &mut self,
        id: u64,
        output: &mut Output,
        pause_since: Instant,
    ) -> Option<Event> {
        if self.expired {
            return Some((
                Message::DataGap {
                    subscription: id,
                    from_seq: self.acked + 1,
                    to_seq: output.seq(),
                },
                Vec::new(),
            ));
        }
        if self.snapshot.is_none() && self.next < output.first_seq() {
            // Previous bytes still in flight count until the viewer acknowledges them.
            if self.acked != self.sent {
                return None;
            }
            self.resync(output.shared_snapshot(), true);
        }
        let allowance = if self.paused_at.is_some() {
            0
        } else {
            CHUNK.min((HIGH - (self.sent - self.acked)) as usize)
        };
        if let Some(snapshot) = &mut self.snapshot {
            if let Some((from_seq, to_seq)) = snapshot.missing.take() {
                return Some((
                    Message::DataGap {
                        subscription: id,
                        from_seq,
                        to_seq,
                    },
                    Vec::new(),
                ));
            }
            let replay = &snapshot.replay;
            if !snapshot.announced {
                snapshot.announced = true;
                return Some((
                    Message::SnapshotBegin {
                        subscription: id,
                        from_seq: replay.from_seq,
                        to_seq: replay.seq,
                        bytes: replay.bytes.len() as u32,
                    },
                    Vec::new(),
                ));
            }
            if self.next > replay.seq {
                let to_seq = replay.seq;
                self.snapshot = None;
                return Some((
                    Message::SnapshotEnd {
                        subscription: id,
                        to_seq,
                    },
                    Vec::new(),
                ));
            }
            if allowance == 0 {
                return None;
            }
            let offset = (self.next - replay.from_seq) as usize;
            let end = (offset + allowance).min(replay.bytes.len());
            let body = replay.bytes[offset..end].to_vec();
            let seq = self.sent(body.len(), pause_since);
            return Some((
                Message::SnapshotChunk {
                    subscription: id,
                    seq,
                },
                body,
            ));
        }
        if self.next <= output.seq() {
            if allowance == 0 {
                return None;
            }
            let body = output.range(self.next, allowance);
            let seq = self.sent(body.len(), pause_since);
            return Some((
                Message::Output {
                    subscription: id,
                    seq,
                },
                body,
            ));
        }
        if !self.exit_sent {
            if let Some(exit) = output.exit() {
                self.exit_sent = true;
                return Some((
                    Message::Exit {
                        subscription: id,
                        exit,
                    },
                    Vec::new(),
                ));
            }
        }
        None
    }

    fn sent(&mut self, count: usize, now: Instant) -> u64 {
        self.sent = self.next + count as u64 - 1;
        self.next = self.sent + 1;
        if self.sent - self.acked == HIGH {
            self.paused_at = Some(now);
        }
        self.sent
    }
}

pub(crate) fn missing() -> HostError {
    HostError::new(ErrorKind::Missing, "subscription does not exist")
}
