use crate::{
    history::History,
    protocol::{is_terminal_id, ErrorKind, ExitInfo, HostError, HostResult},
    subscriptions::{missing, Event, Subscriber, CHUNK},
};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Weak},
    time::Instant,
};

const MAX_RING: usize = 4 * 1024 * 1024;
pub(crate) const MIN_RING: usize = 512 * 1024;
const RING_BUDGET: usize = 256 * 1024 * 1024;

pub struct Replay {
    pub from_seq: u64,
    pub seq: u64,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
struct Marker {
    bytes: [u8; 32],
    len: usize,
    start: u64,
    latest: Option<u64>,
}

impl Marker {
    fn push(&mut self, first: u64, bytes: &[u8]) {
        for (offset, byte) in bytes.iter().copied().enumerate() {
            if byte == 0x1b {
                self.start = first + offset as u64;
                self.len = 1;
            } else if self.len == 1 && byte == b'[' {
                self.len = 2;
            } else if self.len >= 2 && (b'0'..=b'?').contains(&byte) && self.len < self.bytes.len()
            {
                self.bytes[self.len] = byte;
                self.len += 1;
            } else if self.len != 0 {
                if self.len >= 2 {
                    let params = &self.bytes[2..self.len];
                    let clear = byte == b'J' && matches!(params, b"2" | b"3");
                    let alternate = matches!(byte, b'h' | b'l')
                        && params.strip_prefix(b"?").is_some_and(|modes| {
                            modes
                                .split(|&part| part == b';')
                                .any(|mode| matches!(mode, b"47" | b"1047" | b"1049"))
                        });
                    if clear || alternate {
                        self.latest = Some(self.start);
                    }
                }
                self.len = 0;
            }
        }
    }
}

pub struct Output {
    seq: u64,
    ring: VecDeque<u8>,
    limit: usize,
    marker: Marker,
    history: Option<History>,
    viewers: HashMap<u64, Subscriber>,
    next_id: u64,
    snapshot: Weak<Replay>,
    exit: Option<ExitInfo>,
    draining: bool,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            seq: 0,
            ring: VecDeque::new(),
            limit: MAX_RING,
            marker: Marker::default(),
            history: None,
            viewers: HashMap::new(),
            next_id: 0,
            snapshot: Weak::new(),
            exit: None,
            draining: false,
        }
    }
}

impl Output {
    pub fn new(terminal: String, root: PathBuf) -> HostResult<Self> {
        if !is_terminal_id(&terminal) || !root.is_absolute() || !root.is_dir() {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "invalid terminal history location",
            ));
        }
        let path = root
            .join("host")
            .join("history")
            .join(format!("{}.log", terminal.to_ascii_lowercase()));
        let (history, seq) = History::open(path);
        Ok(Self {
            history: Some(history),
            seq,
            ..Self::default()
        })
    }

    pub fn push(&mut self, bytes: &[u8]) -> HostResult<u64> {
        if self.exit.is_some() {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "terminal output is closed",
            ));
        }
        let next = self
            .seq
            .checked_add(bytes.len() as u64)
            .filter(|&seq| seq != u64::MAX)
            .ok_or_else(|| HostError::new(ErrorKind::Io, "terminal output sequence exhausted"))?;
        self.marker.push(self.seq + 1, bytes);
        let keep = bytes.len().min(self.limit);
        let evict = (self.ring.len() + keep).saturating_sub(self.limit);
        self.ring.drain(..evict);
        let needed = self.ring.len() + keep;
        if self.ring.capacity() < needed {
            let capacity = needed.max(self.ring.capacity() * 2).min(self.limit);
            self.ring.reserve_exact(capacity - self.ring.len());
        }
        self.ring.extend(&bytes[bytes.len() - keep..]);
        if let Some(history) = &mut self.history {
            let mut emitted = self.seq;
            let now = Instant::now();
            for chunk in bytes.chunks(CHUNK) {
                emitted += chunk.len() as u64;
                history.push(emitted, chunk, now);
            }
        }
        self.seq = next;
        Ok(next)
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn ring_limit(live: usize) -> usize {
        (RING_BUDGET / live.max(1)).clamp(MIN_RING, MAX_RING)
    }

    pub fn set_ring_limit(&mut self, limit: usize) {
        self.limit = limit.clamp(MIN_RING, MAX_RING);
        self.ring
            .drain(..self.ring.len().saturating_sub(self.limit));
        self.ring.shrink_to(self.limit);
    }

    pub fn ring_capacity(&self) -> usize {
        self.ring.capacity()
    }

    pub(crate) fn first_seq(&self) -> u64 {
        self.seq - self.ring.len() as u64 + 1
    }

    pub(crate) fn range(&self, from: u64, allowance: usize) -> Vec<u8> {
        let offset = (from - self.first_seq()) as usize;
        let end = (offset + allowance).min(self.ring.len());
        self.ring.range(offset..end).copied().collect()
    }

    fn snapshot_start(&self) -> u64 {
        self.marker.latest.unwrap_or(0).max(self.first_seq())
    }

    pub fn snapshot(&self) -> Replay {
        let from_seq = self.snapshot_start();
        Replay {
            from_seq,
            seq: self.seq,
            bytes: self.range(from_seq, self.ring.len()),
        }
    }

    pub(crate) fn shared_snapshot(&mut self) -> Arc<Replay> {
        if let Some(replay) = self.snapshot.upgrade() {
            if replay.seq == self.seq && replay.from_seq == self.snapshot_start() {
                return replay;
            }
        }
        let replay = Arc::new(self.snapshot());
        self.snapshot = Arc::downgrade(&replay);
        replay
    }

    pub fn replay_from(&self, from_seq: u64) -> HostResult<Replay> {
        if from_seq > self.seq + 1 {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "requested output is ahead of the host",
            ));
        }
        if from_seq < self.first_seq() {
            return Ok(self.snapshot());
        }
        Ok(Replay {
            from_seq,
            seq: self.seq,
            bytes: self.range(from_seq, self.ring.len()),
        })
    }

    pub fn subscribe(&mut self, connection: u64, from_seq: u64) -> HostResult<u64> {
        let id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| HostError::new(ErrorKind::Io, "subscription ids exhausted"))?;
        self.subscribe_as(connection, id, from_seq)?;
        self.next_id = id;
        Ok(id)
    }

    pub(crate) fn subscribe_as(
        &mut self,
        connection: u64,
        id: u64,
        from_seq: u64,
    ) -> HostResult<()> {
        if from_seq > self.seq + 1 {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "requested output is ahead of the host",
            ));
        }
        let mut viewer = Subscriber::new(connection, from_seq.max(1));
        if from_seq < self.first_seq() {
            viewer.resync(self.shared_snapshot(), from_seq != 0);
        }
        self.viewers.insert(id, viewer);
        Ok(())
    }

    pub fn ack(&mut self, subscription: u64, seq: u64) -> HostResult<()> {
        self.viewers
            .get_mut(&subscription)
            .ok_or_else(missing)?
            .ack(seq)
    }

    pub fn unsubscribe(&mut self, subscription: u64) -> HostResult<()> {
        self.viewers.remove(&subscription).ok_or_else(missing)?;
        Ok(())
    }

    pub fn disconnect(&mut self, connection: u64) {
        self.viewers
            .retain(|_, viewer| viewer.connection != connection);
    }

    pub fn tick(&mut self, now: Instant) {
        self.tick_viewers(now);
        if let Some(history) = &mut self.history {
            history.flush(now, false);
        }
    }

    pub(crate) fn tick_viewers(&mut self, now: Instant) {
        for viewer in self.viewers.values_mut() {
            viewer.tick(now);
        }
    }

    pub fn next_event(&mut self, subscription: u64, now: Instant) -> Option<Event> {
        let mut viewer = self.viewers.remove(&subscription)?;
        viewer.tick(now);
        let since = self
            .viewers
            .values()
            .filter_map(|viewer| viewer.paused_at)
            .min()
            .unwrap_or(now);
        let event = viewer.event(subscription, self, since);
        if !viewer.expired() {
            self.viewers.insert(subscription, viewer);
        }
        event
    }

    pub(crate) fn contains(&self, subscription: u64) -> bool {
        self.viewers.contains_key(&subscription)
    }

    pub(crate) fn take_history(&mut self) -> Option<History> {
        self.history.take()
    }

    pub fn paused(&self) -> bool {
        !self.draining
            && self
                .viewers
                .values()
                .any(|viewer| viewer.paused_at.is_some())
    }

    pub(crate) fn drain(&mut self) {
        self.draining = true;
    }

    pub fn history_error(&self) -> bool {
        self.history.as_ref().is_some_and(|history| history.error)
    }

    pub(crate) fn exit(&self) -> Option<ExitInfo> {
        self.exit.clone()
    }

    pub fn finish(&mut self, exit: ExitInfo) {
        if self.exit.is_none() {
            if let Some(history) = &mut self.history {
                history.flush(Instant::now(), true);
            }
            self.drain();
            self.exit = Some(exit);
        }
    }
}
