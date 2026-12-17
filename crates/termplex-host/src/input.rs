use crate::backend::TerminalProcess;
use crate::controller::Controller;
use crate::protocol::{ErrorKind, Guard, HostError, HostResult};
use crate::terminals::TerminalOutput;
use std::sync::{mpsc, Arc, Mutex, OnceLock};

const MAX_FRAME: usize = 65_536;
const QUEUE_CAPACITY: usize = 16;

pub struct PendingWrite(mpsc::Receiver<HostResult<u32>>);

impl PendingWrite {
    pub fn wait(self) -> HostResult<u32> {
        self.0.recv().map_err(|_| uncertain(0))?
    }
}

pub(crate) struct Writer(mpsc::SyncSender<Write>);

struct Write {
    connection: u64,
    epoch: u64,
    bytes: Vec<u8>,
    guard: Guard,
    expect_seq: Option<u64>,
    reply: mpsc::Sender<HostResult<u32>>,
}

impl Writer {
    pub(crate) fn start(
        controller: Arc<Mutex<Controller>>,
        output: Arc<TerminalOutput>,
        launch: impl FnOnce() -> HostResult<Arc<dyn TerminalProcess>>,
    ) -> HostResult<(Self, Arc<dyn TerminalProcess>)> {
        let (send, recv) = mpsc::sync_channel::<Write>(QUEUE_CAPACITY);
        let process = Arc::<OnceLock<Arc<dyn TerminalProcess>>>::default();
        let child = process.clone();
        std::thread::Builder::new()
            .spawn(move || {
                for request in recv {
                    let child = child
                        .get()
                        .expect("writer started before terminal was registered");
                    let result = admit(&controller, &output, &request)
                        .and_then(|()| complete(child.as_ref(), &request.bytes));
                    let _ = request.reply.send(result);
                }
            })
            .map_err(|_| HostError::new(ErrorKind::Io, "cannot start terminal writer"))?;
        let child = launch()?;
        process.get_or_init(|| child.clone());
        Ok((Self(send), child))
    }

    pub(crate) fn enqueue(
        &self,
        connection: u64,
        epoch: u64,
        bytes: Vec<u8>,
        guard: Guard,
        expect_seq: Option<u64>,
    ) -> HostResult<PendingWrite> {
        // shortcut: a guard covers one 64 KiB frame, add transactional multi-frame admission only if required.
        if (guard == Guard::NoPrompt && bytes.len() > MAX_FRAME)
            || u32::try_from(bytes.len()).is_err()
        {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "terminal input exceeds the write limit",
            ));
        }
        let (reply, result) = mpsc::channel();
        self.0
            .try_send(Write {
                connection,
                epoch,
                bytes,
                guard,
                expect_seq,
                reply,
            })
            .map_err(|_| HostError::new(ErrorKind::Io, "terminal writer queue unavailable"))?;
        Ok(PendingWrite(result))
    }
}

fn admit(
    controller: &Mutex<Controller>,
    output: &TerminalOutput,
    request: &Write,
) -> HostResult<()> {
    let owner = controller.lock().unwrap();
    owner.authorize(request.connection, request.epoch)?;
    // Keep epoch and observed output ordered at admission. The write can block after admission.
    output.admit_input(request.guard, request.expect_seq)
}

fn complete(process: &dyn TerminalProcess, bytes: &[u8]) -> HostResult<u32> {
    let mut total = 0;
    for chunk in bytes.chunks(MAX_FRAME) {
        let length = chunk.len() as u32;
        match process.write(chunk) {
            Ok(written) if written == length => total += written,
            Ok(written) => return Err(uncertain(total + written.min(length))),
            Err(error) => return Err(uncertain(total + error.written.unwrap_or(0).min(length))),
        }
    }
    Ok(total)
}

fn uncertain(written: u32) -> HostError {
    HostError {
        code: ErrorKind::Uncertain,
        message: "terminal write completion uncertain".into(),
        written: Some(written),
    }
}
