use crate::{
    backend::{TerminalBackend, TerminalProcess},
    end::EndAction,
    jobs::{Job, Process, Scope},
    protocol::{EndMode, ErrorKind, ExitInfo, ExitReason, HostError, HostResult, SignalKind, Spec},
    terminals::TerminalOutput,
};
use std::{
    cmp::Ordering,
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::Win32::{
    Globalization::CompareStringOrdinal,
    System::{
        Console::{ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON},
        Pipes::CreatePipe,
        Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
            ResumeThread, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
            CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
            LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            STARTF_USESTDHANDLES, STARTUPINFOEXW,
        },
    },
};

fn last_error() -> HostError {
    HostError::io(io::Error::last_os_error())
}

fn dimensions(cols: u16, rows: u16) -> HostResult<COORD> {
    let supported = 1..=i16::MAX as u16;
    if !supported.contains(&cols) || !supported.contains(&rows) {
        return Err(HostError::new(ErrorKind::Invalid, "invalid terminal size"));
    }
    Ok(COORD {
        X: cols as i16,
        Y: rows as i16,
    })
}

fn pipe() -> HostResult<(File, File)> {
    let mut read = null_mut();
    let mut write = null_mut();
    if unsafe { CreatePipe(&mut read, &mut write, null(), 0) } == 0 {
        return Err(last_error());
    }
    Ok(unsafe { (File::from_raw_handle(read), File::from_raw_handle(write)) })
}

struct Console(HPCON);

impl Console {
    fn new(size: COORD, input: File, output: File) -> HostResult<Self> {
        let mut console = 0;
        let status = unsafe {
            CreatePseudoConsole(
                size,
                input.as_raw_handle(),
                output.as_raw_handle(),
                0,
                &mut console,
            )
        };
        check_console(status)?;
        Ok(Self(console))
    }
}

fn check_console(status: i32) -> HostResult<()> {
    if status < 0 {
        return Err(HostError::new(
            ErrorKind::Io,
            &format!("ConPTY operation failed ({status:#010x})"),
        ));
    }
    Ok(())
}

impl Drop for Console {
    fn drop(&mut self) {
        unsafe { ClosePseudoConsole(self.0) };
    }
}

struct Attributes(Vec<usize>);

impl Attributes {
    fn new(console: &Console) -> HostResult<Self> {
        let mut length = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut length) };
        let mut memory = vec![0usize; length.div_ceil(size_of::<usize>())];
        if unsafe {
            InitializeProcThreadAttributeList(memory.as_mut_ptr().cast(), 1, 0, &mut length)
        } == 0
        {
            return Err(last_error());
        }
        let mut attrs = Self(memory);
        if unsafe {
            UpdateProcThreadAttribute(
                attrs.as_ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                console.0 as *const _,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            )
        } == 0
        {
            return Err(last_error());
        }
        Ok(attrs)
    }

    fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.0.as_mut_ptr().cast()
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

fn wide(value: &OsStr) -> HostResult<Vec<u16>> {
    let value: Vec<_> = value.encode_wide().collect();
    if value.contains(&0) {
        return Err(HostError::new(
            ErrorKind::Invalid,
            "NUL in terminal launch specification",
        ));
    }
    Ok(value)
}

fn quote(command: &mut Vec<u16>, argument: &[u16]) {
    const SLASH: u16 = b'\\' as u16;
    const QUOTE: u16 = b'"' as u16;
    command.push(QUOTE);
    let mut slashes = 0;
    for &character in argument {
        if character == SLASH {
            slashes += 1;
            continue;
        }
        let extra = if character == QUOTE { slashes + 1 } else { 0 };
        command.extend(std::iter::repeat_n(SLASH, slashes + extra));
        command.push(character);
        slashes = 0;
    }
    command.extend(std::iter::repeat_n(SLASH, slashes * 2));
    command.push(QUOTE);
}

fn env_name(left: &[u16], right: &[u16]) -> Ordering {
    match unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len() as i32,
            right.as_ptr(),
            right.len() as i32,
            1,
        )
    } {
        1 => Ordering::Less,
        2 => Ordering::Equal,
        3 => Ordering::Greater,
        _ => left.cmp(right),
    }
}

fn environment(spec: &Spec) -> HostResult<Vec<u16>> {
    let mut variables: Vec<(Vec<u16>, Vec<u16>)> = std::env::vars_os()
        .map(|(name, value)| (name.encode_wide().collect(), value.encode_wide().collect()))
        .collect();
    let name = |key: &str| {
        let key = wide(OsStr::new(key))?;
        if key.is_empty() || key.contains(&(b'=' as u16)) {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "invalid terminal environment name",
            ));
        }
        Ok(key)
    };
    for key in &spec.env_remove {
        let key = name(key)?;
        variables.retain(|(old, _)| env_name(old, &key) != Ordering::Equal);
    }
    for (key, value) in &spec.env {
        let key = name(key)?;
        variables.retain(|(old, _)| env_name(old, &key) != Ordering::Equal);
        variables.push((key, wide(OsStr::new(value))?));
    }
    variables.sort_unstable_by(|(left, _), (right, _)| env_name(left, right));
    let mut block = Vec::new();
    for (name, value) in variables {
        block.extend(name);
        block.push(b'=' as u16);
        block.extend(value);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

struct Suspended {
    process: OwnedHandle,
    thread: OwnedHandle,
    armed: bool,
}

impl Suspended {
    fn create(spec: &Spec, console: &Console) -> HostResult<Self> {
        let mut program = wide(spec.program.as_os_str())?;
        let mut cwd = wide(spec.cwd.as_os_str())?;
        let mut command = Vec::new();
        quote(&mut command, &program);
        for argument in &spec.args {
            command.push(b' ' as u16);
            quote(&mut command, &wide(OsStr::new(argument))?);
        }
        command.push(0);
        program.push(0);
        cwd.push(0);
        let env = environment(spec)?;
        let mut attrs = Attributes::new(console)?;
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Null standard handles tell Windows to use ConPTY even if the host has redirected stdio.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.lpAttributeList = attrs.as_ptr();
        let mut info = PROCESS_INFORMATION::default();
        // ConPTY is windowless. CREATE_NO_WINDOW would detach the child from its console.
        let ok = unsafe {
            CreateProcessW(
                program.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                env.as_ptr().cast(),
                cwd.as_ptr(),
                &startup.StartupInfo,
                &mut info,
            )
        };
        if ok == 0 {
            return Err(last_error());
        }
        Ok(Self {
            process: unsafe { OwnedHandle::from_raw_handle(info.hProcess) },
            thread: unsafe { OwnedHandle::from_raw_handle(info.hThread) },
            armed: true,
        })
    }

    fn resume(&self) -> HostResult<()> {
        match unsafe { ResumeThread(self.thread.as_raw_handle()) } {
            1 => Ok(()),
            u32::MAX => Err(last_error()),
            _ => Err(HostError::new(
                ErrorKind::Io,
                "unexpected terminal suspend count",
            )),
        }
    }
}

impl Drop for Suspended {
    fn drop(&mut self) {
        if self.armed {
            let handle = self.process.as_raw_handle();
            unsafe {
                if TerminateProcess(handle, 1) != 0 {
                    WaitForSingleObject(handle, INFINITE);
                }
            }
        }
    }
}

struct State {
    scope: Scope,
    console: Mutex<Option<Console>>,
    input: Mutex<Option<File>>,
    live_descendants: AtomicBool,
    ending: AtomicBool,
}

impl State {
    fn observe(&self, output: &TerminalOutput, reader: JoinHandle<()>) {
        let mut exit = loop {
            let code = self.scope.root.exit_code(100);
            let descendants = self.scope.refresh();
            self.live_descendants
                .store(descendants.unwrap_or(true), Relaxed);
            if let Ok(Some(code)) = code {
                let reason = if self.ending.load(Relaxed) {
                    ExitReason::Ended
                } else {
                    ExitReason::Natural
                };
                let exit = output.note_root_exit(ExitInfo {
                    code: Some(code),
                    reason,
                });
                if !self.live_descendants.load(Relaxed) {
                    break exit;
                }
                thread::sleep(Duration::from_millis(50));
            } else if code.is_err() {
                thread::sleep(Duration::from_millis(100));
            }
        };
        output.drain();
        let console = self.console.lock().unwrap().take();
        drop(console);
        self.input.lock().unwrap().take();
        let _ = reader.join();
        if self.ending.load(Relaxed) {
            exit.reason = ExitReason::Ended;
        }
        output.finish(exit);
    }
}

pub struct NativeTerminal(Arc<State>);

impl NativeTerminal {
    pub fn spawn(spec: &Spec) -> HostResult<Self> {
        Self::start(spec, Arc::default(), false, |_| {})
    }

    #[doc(hidden)]
    pub fn spawn_observed(
        spec: &Spec,
        deny_assignment: bool,
        trace: impl FnMut(&'static str),
    ) -> HostResult<Self> {
        Self::start(spec, Arc::default(), deny_assignment, trace)
    }

    fn start(
        spec: &Spec,
        output: Arc<TerminalOutput>,
        deny_assignment: bool,
        mut trace: impl FnMut(&'static str),
    ) -> HostResult<Self> {
        let size = dimensions(spec.cols, spec.rows)?;
        let (console_input, input) = pipe()?;
        let (mut read, console_output) = pipe()?;
        let sink = output.clone();
        let reader = thread::Builder::new()
            .name("host-console-reader".into())
            .spawn(move || {
                let mut bytes = [0; 8192];
                loop {
                    match read.read(&mut bytes) {
                        Ok(0) => break,
                        Ok(count) => {
                            sink.record(&bytes[..count]);
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(HostError::io)?;
        let console = Console::new(size, console_input, console_output)?;
        let suspended = Suspended::create(spec, &console)?;
        trace("create_suspended");
        let root = Process::new(suspended.process.try_clone().map_err(HostError::io)?)?;
        let job = Job::assign(&root, deny_assignment).ok();
        trace("assign_job");
        let state = Arc::new(State {
            scope: Scope::new(root, job),
            console: Mutex::new(Some(console)),
            input: Mutex::new(Some(input)),
            live_descendants: AtomicBool::new(false),
            ending: AtomicBool::new(false),
        });
        // Reap a failed suspended launch before dropping its console.
        let mut suspended = suspended;
        let observer = state.clone();
        let (ready, start) = mpsc::channel();
        thread::Builder::new()
            .name("host-console-lifecycle".into())
            .spawn(move || {
                if start.recv().is_ok() {
                    observer.observe(&output, reader);
                }
            })
            .map_err(HostError::io)?;
        suspended.resume()?;
        ready
            .send(())
            .map_err(|_| HostError::new(ErrorKind::Io, "terminal lifecycle unavailable"))?;
        suspended.armed = false;
        trace("resume");
        Ok(Self(state))
    }

    pub fn identity(&self) -> (u32, u64) {
        self.0.scope.root.identity()
    }

    pub fn resize(&self, cols: u16, rows: u16) -> HostResult<()> {
        let size = dimensions(cols, rows)?;
        let console = self.0.console.lock().unwrap();
        let console = console
            .as_ref()
            .ok_or_else(|| HostError::new(ErrorKind::Invalid, "terminal closed"))?;
        check_console(unsafe { ResizePseudoConsole(console.0, size) })
    }

    pub fn interrupt(&self) -> HostResult<()> {
        self.0.scope.snapshot_before_signal()?;
        match self.write(&[3])? {
            1 => Ok(()),
            _ => Err(HostError::new(
                ErrorKind::Io,
                "terminal interrupt was incomplete",
            )),
        }
    }
    pub fn close_input(&self) -> HostResult<()> {
        self.0.input.lock().unwrap().take();
        Ok(())
    }

    pub fn terminate(&self) -> HostResult<()> {
        self.0.ending.store(true, Relaxed);
        self.0.scope.terminate()
    }

    pub fn unjobbed(&self) -> bool {
        self.0.scope.unjobbed()
    }

    #[doc(hidden)]
    pub fn job_pids(&self) -> HostResult<Vec<u32>> {
        self.0.scope.job_pids()
    }
}

#[doc(hidden)]
pub struct NativeBackend;

impl TerminalBackend for NativeBackend {
    fn spawn(
        &self,
        spec: &Spec,
        output: Arc<TerminalOutput>,
    ) -> HostResult<Arc<dyn TerminalProcess>> {
        Ok(Arc::new(NativeTerminal::start(
            spec,
            output,
            false,
            |_| {},
        )?))
    }
}

impl TerminalProcess for NativeTerminal {
    fn identity(&self) -> (u32, u64) {
        self.identity()
    }

    fn write(&self, bytes: &[u8]) -> HostResult<u32> {
        let mut input = self.0.input.lock().unwrap();
        let input = input
            .as_mut()
            .ok_or_else(|| HostError::new(ErrorKind::Invalid, "terminal closed"))?;
        input
            .write(bytes)
            .map(|count| count as u32)
            .map_err(HostError::io)
    }

    fn resize(&self, cols: u16, rows: u16) -> HostResult<()> {
        self.resize(cols, rows)
    }

    fn signal(&self, kind: SignalKind, _: EndMode) -> HostResult<()> {
        match kind {
            SignalKind::Interrupt => self.interrupt(),
            SignalKind::End => self.terminate(),
        }
    }
    fn end_action(&self, action: EndAction, _: EndMode) -> HostResult<()> {
        match action {
            EndAction::TerminateJob => return self.terminate(),
            EndAction::Wait | EndAction::Finished => return Ok(()),
            EndAction::Interrupt => self.0.ending.store(true, Relaxed),
            _ => {}
        }
        // ConPTY input may block. Keep the job deadline independent of pipe writes.
        let terminal = Self(self.0.clone());
        thread::Builder::new()
            .name("host-graceful-end".into())
            .spawn(move || {
                let _ = match action {
                    EndAction::Interrupt => terminal.interrupt(),
                    EndAction::ShellExit => terminal.write(b"exit\r").map(|_| ()),
                    EndAction::CloseInput => terminal.close_input(),
                    _ => unreachable!(),
                };
            })
            .map_err(HostError::io)?;
        Ok(())
    }

    fn unjobbed(&self) -> bool {
        self.unjobbed()
    }

    fn live_descendants(&self) -> bool {
        self.0.live_descendants.load(Relaxed)
    }
}
