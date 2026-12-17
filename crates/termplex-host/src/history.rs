use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const HEADER: usize = 12;
const CAP: usize = 32 * 1024 * 1024;
const BATCH: usize = 256 * 1024;
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default, Clone, Copy)]
struct Written {
    len: usize,
    seq: u64,
}

pub(crate) struct History {
    path: PathBuf,
    written: Option<Written>,
    pending: Vec<u8>,
    observed: u64,
    lost_to: u64,
    deadline: Instant,
    pub(crate) error: bool,
}

impl History {
    pub(crate) fn open(path: PathBuf) -> (Self, u64) {
        let written = recover(&path).ok();
        let history = Self {
            path,
            written,
            pending: Vec::new(),
            observed: written.unwrap_or_default().seq,
            lost_to: 0,
            deadline: Instant::now() + INTERVAL,
            error: written.is_none(),
        };
        (history, written.unwrap_or_default().seq)
    }

    pub(crate) fn push(&mut self, seq: u64, bytes: &[u8], now: Instant) {
        self.observed = seq;
        if self.written.is_none() {
            self.lost_to = seq;
        } else {
            record(&mut self.pending, seq, bytes);
        }
        self.flush(now, false);
    }

    pub(crate) fn flush(&mut self, now: Instant, force: bool) {
        if self.pending.is_empty() && self.lost_to == 0 {
            return;
        }
        if !force && now < self.deadline && self.pending.len() < BATCH {
            return;
        }
        self.deadline = now + INTERVAL;
        match self.persist() {
            Ok(written) => {
                self.written = Some(written);
                self.lost_to = 0;
            }
            Err(_) => {
                self.error = true;
                self.written = None;
                self.lost_to = self.observed;
            }
        }
        self.pending.clear();
    }

    fn persist(&mut self) -> io::Result<Written> {
        let written = match self.written {
            Some(written) => written,
            None => recover(&self.path)?,
        };
        if self.lost_to > written.seq {
            record(&mut self.pending, self.lost_to, &[]);
        }
        if self.pending.is_empty() {
            return Ok(written);
        }
        let parent = self.path.parent().expect("history file has a directory");
        fs::create_dir_all(parent)?;
        let latest = scan(&self.pending, written.seq).seq;
        if written.len + self.pending.len() <= CAP {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?;
            file.write_all(&self.pending)?;
            return Ok(Written {
                len: written.len + self.pending.len(),
                seq: latest,
            });
        }
        let old = read(&self.path)?;
        let mut retained = 0;
        while old.len() - retained > CAP / 2 {
            retained += header(&old[retained..])
                .ok_or(io::ErrorKind::InvalidData)?
                .1
                + HEADER;
            if retained > old.len() {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        replace(&self.path, &[&old[retained..], &self.pending])?;
        Ok(Written {
            len: old.len() - retained + self.pending.len(),
            seq: latest,
        })
    }
}

fn record(buffer: &mut Vec<u8>, seq: u64, bytes: &[u8]) {
    buffer.extend_from_slice(&seq.to_le_bytes());
    buffer.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    buffer.extend_from_slice(bytes);
}

fn header(record: &[u8]) -> Option<(u64, usize)> {
    Some((
        u64::from_le_bytes(record.get(..8)?.try_into().ok()?),
        u32::from_le_bytes(record.get(8..HEADER)?.try_into().ok()?) as usize,
    ))
}

fn scan(bytes: &[u8], previous: u64) -> Written {
    let mut written = Written {
        seq: previous,
        ..Written::default()
    };
    while let Some((end, size)) = header(&bytes[written.len..]) {
        if bytes.len() - written.len - HEADER < size
            || end == u64::MAX
            || end <= written.seq
            || (size != 0 && end - written.seq < size as u64)
            || (size != 0 && written.seq != 0 && end - written.seq != size as u64)
        {
            break;
        }
        written = Written {
            len: written.len + HEADER + size,
            seq: end,
        };
    }
    written
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take((CAP + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn recover(path: &Path) -> io::Result<Written> {
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Written::default()),
        Err(error) => return Err(error),
    };
    let valid = scan(&bytes[..bytes.len().min(CAP)], 0);
    if valid.len != bytes.len() {
        // Keep the original bytes available if repair or replacement fails.
        let aside = sidecar(path, "damaged");
        let mut original = fs::File::open(path)?;
        let mut saved = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(aside)?;
        io::copy(&mut original, &mut saved)?;
        saved.sync_all()?;
        drop(original);
        replace(path, &[&bytes[..valid.len]])?;
    }
    Ok(valid)
}

fn sidecar(path: &Path, kind: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("{}.{}.{nonce}", std::process::id(), kind))
}

fn replace(path: &Path, chunks: &[&[u8]]) -> io::Result<()> {
    let temp = sidecar(path, "tmp");
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        for chunk in chunks {
            file.write_all(chunk)?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
