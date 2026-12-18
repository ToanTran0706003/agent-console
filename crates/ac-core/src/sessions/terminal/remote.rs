use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::error::ErrorCode;
use crate::model::{AgentKind, Host, HostKind, Session, SessionMode, SessionState};
use crate::pty::{PtyHooks, PtyManager, PtySpec};
use crate::recovery::wsl_ready;
use crate::sessions::runtime::{RemoteTerminalContext, RuntimeReporter, SessionRuntime};
use crate::sessions::state::StateInput;
use crate::{CoreError, Result};

use super::{model_words, refused, ActivityTracker, ScrollOp, ScrollState, TerminalRuntime};

pub fn next_delay(attempt: u32, since_drop: Duration) -> Option<Duration> {
    (since_drop < Duration::from_secs(30 * 60)).then(|| {
        Duration::from_secs(match attempt {
            0 => 5,
            1 => 15,
            2 => 30,
            _ => 60,
        })
    })
}

fn retry_allowed(attached: bool, enabled: bool, shutting_down: bool) -> bool {
    attached && enabled && !shutting_down
}

/// The identity of one auto-reconnect episode. The check right before the PTY spawn reads only this: an atomic flag and
/// a deadline fixed at creation — no lock, no lookup, no wait.
pub(super) struct RetryToken {
    /// Set when the episode leaves `retries` (Stop, auto-reconnect off, expiry, shutdown): see `Drop for Retry`.
    cancelled: std::sync::atomic::AtomicBool,
    deadline: Instant,
}

impl RetryToken {
    fn live(&self, now: Instant) -> bool {
        !self.cancelled.load(std::sync::atomic::Ordering::Acquire) && now < self.deadline
    }
}

pub(super) struct Retry {
    pub(super) dropped: Instant,
    pub(super) due: Instant,
    pub(super) attempt: u32,
    pub(super) busy: bool,
    pub(super) token: Arc<RetryToken>,
    pub(super) confirmed: Arc<std::sync::atomic::AtomicBool>,
    shown: Option<crate::model::ReconnectPlan>,
    pub(super) opened: Option<Instant>,
}

impl Retry {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            dropped: now,
            due: now + Duration::from_secs(5),
            attempt: 0,
            busy: false,
            token: Arc::new(RetryToken {
                cancelled: std::sync::atomic::AtomicBool::new(false),
                deadline: now + Duration::from_secs(30 * 60),
            }),
            confirmed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            shown: None,
            opened: None,
        }
    }

    pub(super) fn plan(&self, now: Instant) -> crate::model::ReconnectPlan {
        crate::model::ReconnectPlan {
            attempt: self.attempt,
            next_in_s: self.due.saturating_duration_since(now).as_secs_f64().ceil() as u32,
        }
    }
}

/// Every way an episode leaves `retries` (remove, retain, drain, clear) cancels its token.
impl Drop for Retry {
    fn drop(&mut self) {
        self.token
            .cancelled
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

pub(super) trait RetryTransport {
    fn running(&self, host: &Host) -> Option<bool> {
        crate::recovery::running(host)
    }
    fn missing_boot(&self, host: &Host) -> (crate::hosts::boot::BootId, bool) {
        let stopped = host.kind == HostKind::Wsl && crate::recovery::running(host) == Some(false);
        let health = if stopped {
            None
        } else {
            crate::hosts::health::read_now(host).ok().flatten()
        };
        (
            crate::hosts::boot::BootId::from_health(host.kind, health.as_ref()),
            stopped,
        )
    }
    fn has(
        &self,
        context: &RemoteTerminalContext,
        session: &Session,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<bool>;
    fn attach(
        &self,
        runtime: &TerminalRuntime,
        context: &RemoteTerminalContext,
        session: &Session,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()>;
}

pub(super) trait RetryIo {
    fn running(&self, host: &Host) -> Option<bool> {
        crate::recovery::running(host)
    }
    /// A user-priority health read. `allowed` is asked once the gate admits the read, right before it runs: false runs nothing.
    fn health(
        &self,
        host: &Host,
        allowed: &dyn Fn() -> bool,
    ) -> Result<Option<crate::hosts::health::HostHealth>> {
        // `read_now` with a check after admission; the 20 s is HEALTH_TIMEOUT of hosts::health (private there).
        crate::hosts::health::read_via(
            host,
            allowed,
            || self.wsl_list(),
            |command, ready| {
                self.gate().run_if(
                    &host.id,
                    crate::hosts::gate::Priority::User,
                    None,
                    ready,
                    self.health_command(command),
                    Duration::from_secs(20),
                )
            },
        )
    }
    fn gate(&self) -> &crate::hosts::gate::HostGate {
        crate::hosts::gate::HostGate::global()
    }
    /// The running WSL distros, as the health read checks them after admission.
    fn wsl_list(&self) -> Option<Vec<String>> {
        crate::monitor::remote::read_wsl_running()
    }
    /// The command a health read runs (tests swap it for a harmless one).
    fn health_command(&self, command: std::process::Command) -> std::process::Command {
        command
    }
    fn capture(
        &self,
        host: &Host,
        program: &Path,
        args: &[OsString],
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<(crate::proc::Captured, Option<i32>)> {
        tmux_capture_checked_on(
            crate::hosts::gate::HostGate::global(),
            host,
            program,
            args,
            crate::monitor::remote::read_wsl_running,
            valid,
        )
    }
    fn open(
        &self,
        pty: &PtyManager,
        id: &str,
        spec: PtySpec,
        hooks: PtyHooks,
        reservation: Option<crate::pty::Reservation<'_>>,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        pty.open_checked(id, spec, hooks, reservation, valid)
    }
}
pub(super) struct SystemRetryIo;
impl RetryIo for SystemRetryIo {}

pub(super) struct SystemRetryTransport<I = SystemRetryIo>(pub(super) I);
impl<I: RetryIo> RetryTransport for SystemRetryTransport<I> {
    fn running(&self, host: &Host) -> Option<bool> {
        self.0.running(host)
    }
    fn has(
        &self,
        context: &RemoteTerminalContext,
        session: &Session,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<bool> {
        let (program, args) = guarded_remote_argv(context, session, RemoteTerminalAction::Has)?;
        let (output, code) = self.0.capture(&context.host, &program, &args, valid)?;
        valid()?;
        remote_has_result(output, code, &|| Ok(()))
    }
    fn attach(
        &self,
        runtime: &TerminalRuntime,
        context: &RemoteTerminalContext,
        session: &Session,
        valid: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        runtime.start_remote_with_io(session, context, false, None, None, Some(valid), &self.0)
    }
}

/// Only I/O is replaceable; ownership, conversation validation and slot admission stay in the restore path.
pub(super) trait RestoreTransport {
    fn read_boot(&self, host: &Host) -> Result<crate::hosts::boot::BootId> {
        let health = crate::hosts::health::read_now(host)?;
        Ok(crate::hosts::boot::BootId::from_health(
            host.kind,
            health.as_ref(),
        ))
    }
    fn running(&self, host: &Host) -> Option<bool> {
        crate::recovery::running(host)
    }
    fn boot(&self, start: impl FnOnce() -> Result<()>) -> Result<()> {
        start()
    }
    fn preflight(&self, host: &Host) -> Result<crate::monitor::Preflight> {
        crate::hosts::preflight::preflight_for_restore(host)
    }
    fn has(&self, context: &RemoteTerminalContext, session: &Session) -> Result<bool> {
        remote_has(context, session, &|| Ok(()))
    }
    fn find(&self, host: &Host, agent: AgentKind, cwd: &str) -> Result<Option<String>> {
        crate::hosts::conversation::find_conversation(host, agent, cwd)
    }
    #[allow(clippy::too_many_arguments)]
    fn start(
        &self,
        runtime: &TerminalRuntime,
        session: &Session,
        context: &RemoteTerminalContext,
        resume: Option<&str>,
        reservation: crate::pty::Reservation<'_>,
        create: bool,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<()> {
        runtime.start_remote_locked(session, context, create, resume, Some(reservation), permits)
    }
}
struct SystemRestoreTransport;
impl RestoreTransport for SystemRestoreTransport {}

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// tmux 3.2a command queue: set global defaults before creating the first pane.
pub(super) const TMUX_NEW_OPTIONS: &[&str] = &[
    "set-option",
    "-g",
    "history-limit",
    "50000",
    ";",
    "set-option",
    "-g",
    "status",
    "off",
    ";",
    "set-window-option",
    "-g",
    "window-size",
    "latest",
    ";",
    "set-option",
    "-g",
    "prefix",
    "None",
    ";",
];

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// One transport invocation, no user text in the script (data only as quoted $n; no backslash: ssh refuses it). The
// op is validated first. "Is it the alternate screen" and the action are ONE tmux command list (`if-shell -F` on
// the exact target, then the state read), so the screen cannot change between check and action; Exit cancels
// whenever the pane is in a mode, alternate or not.
pub(super) const SCROLL_SCRIPT: &str = r#"native=$1; socket=$2; target=$3; op=$4; lines=$5
case "$op" in
    scroll-up|scroll-down) cond='#{?alternate_on,0,1}'; act="copy-mode -t $target ; send-keys -t $target -X -N $lines $op" ;;
    history-top|history-bottom) cond='#{?alternate_on,0,1}'; act="copy-mode -t $target ; send-keys -t $target -X $op" ;;
    cancel) cond='#{pane_in_mode}'; act="send-keys -t $target -X cancel" ;;
    *) exit 97 ;;
esac
case "$target" in ''|*[!A-Za-z0-9=_-]*) exit 97 ;; esac
case "$lines" in ''|*[!0-9]*|????*) exit 97 ;; esac
sh -c "$native" sh tmux -L "$socket" if-shell -F -t "$target" "$cond" "$act" ';' display-message -p -t "$target" '#{alternate_on} #{pane_in_mode}' || exit 97
"#;

pub(super) fn parse_scroll_state(output: &str) -> Result<ScrollState> {
    let (alternate, in_copy_mode) = match output.trim() {
        "0 0" => (false, false),
        "0 1" => (false, true),
        "1 0" => (true, false),
        "1 1" => (true, true),
        _ => return Err(remote_refused()),
    };
    Ok(ScrollState {
        in_copy_mode,
        alternate,
    })
}

pub(super) fn scroll_words(
    host: &Host,
    session: &Session,
    op: ScrollOp,
    lines: u32,
) -> Result<Vec<String>> {
    let target = remote_words(host, session, RemoteTerminalAction::Has, None)?;
    Ok(vec![
        "-c".into(),
        SCROLL_SCRIPT.into(),
        "sh".into(),
        NATIVE_EXEC.into(),
        target[1].clone(),
        target[4].clone(),
        match op {
            ScrollOp::Up => "scroll-up",
            ScrollOp::Down => "scroll-down",
            ScrollOp::Top => "history-top",
            ScrollOp::Bottom => "history-bottom",
            ScrollOp::Exit => "cancel",
        }
        .into(),
        lines.clamp(1, 500).to_string(),
    ])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RemoteTerminalAction {
    New,
    Has,
    Attach,
    Kill,
    List,
    ClearHistory,
}

pub(super) fn remote_refused() -> CoreError {
    CoreError::coded(
        ErrorCode::RemoteTerminalRefused,
        "Remote terminal operation refused",
    )
}

fn restore_lock<T>(mutex: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>> {
    // assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
    const LOCK_POLL: Duration = Duration::from_millis(10);
    loop {
        if crate::hosts::gate::remaining(LOCK_POLL).is_zero() {
            return Err(remote_refused());
        }
        match mutex.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(error)) => return Ok(error.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::park_timeout(crate::hosts::gate::remaining(LOCK_POLL))
            }
        }
    }
}

pub(super) fn remote_pty_error(error: CoreError) -> CoreError {
    if error.code() == ErrorCode::TerminalLimit {
        error
    } else {
        remote_refused()
    }
}

// Only Blank panes load a login shell; other tools keep the fixed native executable guard.
pub(super) const NATIVE_EXEC: &str = concat!(
    crate::hosts::exec::native_tool_lookup!(),
    r#"unset TMUX TMUX_PANE; tool=$1; shift; case "$tool" in shell) s=$(getent passwd "$(id -u)" 2>/dev/null | cut -d: -f7); [ -x "$s" ] || s=$SHELL; case "${s##*/}" in ''|nologin|false) s=/bin/sh;; esac; [ -x "$s" ] || s=/bin/sh; exec "$s" -l;; tmux|claude|codex) ;; *) exit 97;; esac; native_tool "$tool"; [ -n "$f" ] || exit 97; exec "$f" "$@""#,
);

pub(super) fn remote_words(
    host: &Host,
    session: &Session,
    action: RemoteTerminalAction,
    resume: Option<&str>,
) -> Result<Vec<String>> {
    if resume.is_some_and(|id| {
        action != RemoteTerminalAction::New
            || session.agent == AgentKind::Blank
            || !crate::hosts::conversation::valid_conversation_id(id)
    }) {
        return Err(remote_refused());
    }
    let uuid = uuid::Uuid::parse_str(&session.id).map_err(|_| remote_refused())?;
    let worktree = session.worktree.as_ref().ok_or_else(remote_refused)?;
    if uuid.hyphenated().to_string() != session.id
        || !host.enabled
        || host.kind == HostKind::Local
        || session.mode != SessionMode::Terminal
        || session.host_id != host.id
        || session.cwd != worktree.path
        || crate::git::posix_path(&session.cwd)? != session.cwd
        || uuid::Uuid::parse_str(&worktree.id).is_err()
        || session.team.is_some()
    {
        return Err(remote_refused());
    }
    let socket = format!("ac-{}", session.id);
    let name = format!("ac-{}", &uuid.simple().to_string()[24..]);
    let mut words = vec!["-L".into(), socket];
    match action {
        RemoteTerminalAction::New => {
            words.extend(["-f", "/dev/null"].map(String::from));
            words.extend(TMUX_NEW_OPTIONS.iter().copied().map(String::from));
            words.extend(["new-session", "-d", "-s"].map(String::from));
            words.push(name);
            words.extend(
                [
                    "sh",
                    "-c",
                    NATIVE_EXEC,
                    "sh",
                    match session.agent {
                        AgentKind::Blank => "shell",
                        AgentKind::Claude => "claude",
                        AgentKind::Codex => "codex",
                    },
                ]
                .map(String::from),
            );
            // M27-T06c: the model's words right after the tool, before the resume words (Codex's options before its
            // `resume` subcommand)
            words.extend(model_words(
                session.agent,
                session.model.as_deref(),
                session.effort.as_deref(),
            ));
            if let Some(id) = resume {
                words.extend([
                    if session.agent == AgentKind::Claude {
                        "--resume"
                    } else {
                        "resume"
                    }
                    .into(),
                    id.into(),
                ]);
            }
        }
        _ => {
            if action == RemoteTerminalAction::Attach {
                words.extend(["set-option", "-g", "prefix", "None", ";"].map(String::from));
            }
            words.push(
                match action {
                    RemoteTerminalAction::Has => "has-session",
                    RemoteTerminalAction::Attach => "attach-session",
                    RemoteTerminalAction::Kill => "kill-session",
                    RemoteTerminalAction::List => "list-sessions",
                    RemoteTerminalAction::ClearHistory => "clear-history",
                    RemoteTerminalAction::New => unreachable!(),
                }
                .into(),
            );
            if action != RemoteTerminalAction::List {
                words.extend(["-t".into(), format!("={name}")]);
            }
        }
    }
    Ok(words)
}

pub(super) fn interactive_transport(
    host: &Host,
    action: RemoteTerminalAction,
    args: &mut Vec<OsString>,
) {
    if action == RemoteTerminalAction::Attach {
        match host.kind {
            HostKind::Ssh => args.insert(0, "-tt".into()),
            HostKind::Docker => args.insert(1, "-it".into()),
            _ => {}
        }
    }
}

pub(super) fn remote_terminal_argv(
    host: &Host,
    session: &Session,
    action: RemoteTerminalAction,
) -> Result<(PathBuf, Vec<OsString>)> {
    let words = remote_words(host, session, action, None)?;
    let refs = words.iter().map(String::as_str).collect::<Vec<_>>();
    // tmux 3.2a inherits this guarded cwd. Never pass a configured path through tmux's -c format expansion.
    let cwd = (action == RemoteTerminalAction::New).then_some(session.cwd.as_str());
    let (program, mut args) = crate::hosts::exec::host_argv(host, cwd, "tmux", &refs)?;
    interactive_transport(host, action, &mut args);
    Ok((program, args))
}

pub(super) fn remote_terminal_exit_state(host: HostKind, code: Option<i32>) -> SessionState {
    if code.is_none()
        || (host == HostKind::Ssh && code == Some(255))
        || (host == HostKind::Wsl && code != Some(0))
        || (host == HostKind::Docker && code != Some(0))
    {
        SessionState::Disconnected
    } else {
        SessionState::Exited
    }
}

pub(super) fn transport_dropped(host: HostKind, code: Option<i32>) -> bool {
    (host == HostKind::Ssh && code == Some(255))
        || (host == HostKind::Wsl && code.is_some_and(|code| code != 0))
}

/// [`remote_capture`] for a command on the tmux of `context`'s host. The WSL distro is checked again right after the
/// gate admits the request, because the request may have waited while the distro stopped.
fn tmux_capture(
    context: &RemoteTerminalContext,
    program: &Path,
    args: &[OsString],
) -> Result<(crate::proc::Captured, Option<i32>)> {
    tmux_capture_on(
        crate::hosts::gate::HostGate::global(),
        &context.host,
        program,
        args,
        crate::monitor::remote::read_wsl_running,
    )
}

pub(crate) fn tmux_capture_on(
    gate: &crate::hosts::gate::HostGate,
    host: &Host,
    program: &Path,
    args: &[OsString],
    read_running: impl FnOnce() -> Option<Vec<String>>,
) -> Result<(crate::proc::Captured, Option<i32>)> {
    tmux_capture_checked_on(gate, host, program, args, read_running, &|| Ok(()))
}

fn tmux_capture_checked_on(
    gate: &crate::hosts::gate::HostGate,
    host: &Host,
    program: &Path,
    args: &[OsString],
    read_running: impl FnOnce() -> Option<Vec<String>>,
    valid: &dyn Fn() -> Result<()>,
) -> Result<(crate::proc::Captured, Option<i32>)> {
    remote_capture_on(gate, &host.id, program, args, || {
        valid().is_ok() && wsl_ready(host, read_running)
    })
}

/// `ready()` is asked after admission, just before the process starts; false runs nothing and is refused.
pub(super) fn remote_capture_on(
    gate: &crate::hosts::gate::HostGate,
    host_id: &str,
    program: &Path,
    args: &[OsString],
    ready: impl FnOnce() -> bool,
) -> Result<(crate::proc::Captured, Option<i32>)> {
    let program = program
        .to_str()
        .and_then(crate::proc::resolve_program)
        .ok_or_else(remote_refused)?;
    let mut command = crate::proc::cmd(program);
    command
        .args(args)
        .current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::null());
    remote_capture_result(gate.run_if_with_code(
        host_id,
        crate::hosts::gate::Priority::User,
        None,
        ready,
        command,
        Duration::from_secs(30),
    ))
}

pub(super) fn remote_capture_result(
    result: Result<Option<(crate::proc::Captured, Option<i32>)>>,
) -> Result<(crate::proc::Captured, Option<i32>)> {
    result
        .map_err(|error| match error {
            CoreError::DeadlineExceeded => error,
            _ => remote_refused(),
        })?
        .ok_or_else(remote_refused)
}

pub(super) fn guarded_remote_argv(
    context: &RemoteTerminalContext,
    session: &Session,
    action: RemoteTerminalAction,
) -> Result<(PathBuf, Vec<OsString>)> {
    guarded_remote_resume_argv(context, session, action, None)
}

fn guarded_remote_resume_argv(
    context: &RemoteTerminalContext,
    session: &Session,
    action: RemoteTerminalAction,
    resume: Option<&str>,
) -> Result<(PathBuf, Vec<OsString>)> {
    // Pure builder is also the common row/UUID validation for all operations.
    let _ = remote_terminal_argv(&context.host, session, action)?;
    let words = remote_words(&context.host, session, action, resume)?;
    let path = crate::hosts::preflight::path_env(&context.host);
    let mut native = Vec::new();
    // Apply the checked PATH only after the worktree ownership guard, including when a new tmux server starts.
    if let Some(path) = &path {
        native.extend(["env", path.as_str()]);
    }
    native.extend(["sh", "-c", NATIVE_EXEC, "sh", "tmux"]);
    native.extend(words.iter().map(String::as_str));
    if matches!(
        action,
        RemoteTerminalAction::Has | RemoteTerminalAction::Kill | RemoteTerminalAction::List
    ) {
        let (_, repo, root) =
            crate::git::Runner::Host(context.host.clone()).host_context(&context.repo)?;
        let worktree = session.worktree.as_ref().ok_or_else(remote_refused)?;
        if session.cwd != format!("{root}/ac-wt-{}", worktree.id) {
            return Err(remote_refused());
        }
        let script = format!(
            r#"{}{}
trusted_work_root "$1" || exit 97
if [ ! -e "$2" ] && [ ! -L "$2" ]; then
    ls -A -- "$root" >/dev/null || exit 97
    cd -- "$root" || exit 97
else
    verify_worktree "$1" "$2" "$3" || exit 97
    cd -- "$2" || exit 97
fi
shift 3
exec "$@"
"#,
            crate::git::TRUSTED_WORK_ROOT,
            crate::git::WORKTREE_GUARD
        );
        let argv = [
            ["-c", &script, "sh", &root, &session.cwd, &repo].as_slice(),
            native.as_slice(),
        ]
        .concat();
        return crate::hosts::exec::host_argv(&context.host, None, "sh", &argv)
            .map_err(|_| remote_refused());
    }
    let runner = crate::git::Runner::HostWorktree {
        host: context.host.clone(),
        repo: context.repo.clone(),
        path: session.cwd.clone(),
    };
    let (program, mut args) = runner.host_argv(&session.cwd, native[0], &native[1..])?;
    interactive_transport(&context.host, action, &mut args);
    Ok((program, args))
}

fn remote_has(
    context: &RemoteTerminalContext,
    session: &Session,
    seen: &dyn Fn() -> Result<()>,
) -> Result<bool> {
    let (has_program, has_args) = guarded_remote_argv(context, session, RemoteTerminalAction::Has)?;
    // The guarded invocation fails closed (97) before tmux for invalid or inaccessible paths.
    let (output, code) = tmux_capture(context, &has_program, &has_args)?;
    remote_has_result(output, code, seen)
}

pub(super) fn remote_has_result(
    output: crate::proc::Captured,
    code: Option<i32>,
    seen: &dyn Fn() -> Result<()>,
) -> Result<bool> {
    match code {
        Some(0) => {
            seen()?;
            Ok(true)
        }
        Some(1)
            if output.stderr.starts_with("can't find session:")
                || output.stderr.starts_with("no server running on ")
                || (output.stderr.starts_with("error connecting to ")
                    && output
                        .stderr
                        .trim_end()
                        .ends_with("(No such file or directory)")) =>
        {
            Ok(false)
        }
        _ => Err(remote_refused()),
    }
}

pub(super) fn record_remote_seen(
    reporter: &dyn RuntimeReporter,
    session: &Session,
    host: &Host,
    read: impl FnOnce(&Host) -> Result<Option<crate::hosts::health::HostHealth>>,
) -> Result<()> {
    let health = read(host).ok().flatten();
    reporter.record_remote_boot(&session.id, host, health.as_ref())
}

pub(super) fn remote_server_empty(
    context: &RemoteTerminalContext,
    session: &Session,
) -> Result<bool> {
    let (program, args) = guarded_remote_argv(context, session, RemoteTerminalAction::List)?;
    let (output, code) = tmux_capture(context, &program, &args)?;
    match code {
        Some(0) => Ok(false),
        Some(1)
            if output.stderr.starts_with("no server running on ")
                || (output.stderr.starts_with("error connecting to ")
                    && output
                        .stderr
                        .trim_end()
                        .ends_with("(No such file or directory)")) =>
        {
            Ok(true)
        }
        _ => Err(remote_refused()),
    }
}

impl TerminalRuntime {
    /// The clock of the retry episode checks: an atomic read, never a wait.
    fn now(&self) -> Instant {
        #[cfg(test)]
        let skew =
            Duration::from_secs(self.clock_skew_s.load(std::sync::atomic::Ordering::Acquire));
        #[cfg(not(test))]
        let skew = Duration::ZERO;
        Instant::now() + skew
    }

    /// Invalidate the token before waiting for any operation or remote I/O.
    pub fn session_reconnect_stop(&self, id: String) -> Result<()> {
        self.clear_retry(&id);
        self.reporter()
            .ok_or_else(remote_refused)?
            .terminal_session(&id)?
            .ok_or_else(remote_refused)?;
        Ok(())
    }

    fn clear_retry(&self, id: &str) {
        let removed = self.retries.lock().unwrap().remove(id).is_some();
        if removed {
            if let Some(r) = self.reporter() {
                r.reconnect_changed(id);
            }
        }
    }

    pub(crate) fn cancel_retries(&self) {
        let ids: Vec<_> = self
            .retries
            .lock()
            .unwrap()
            .drain()
            .map(|(id, _)| id)
            .collect();
        if let Some(reporter) = self.reporter() {
            for id in ids {
                reporter.reconnect_changed(&id);
            }
        }
    }

    pub(super) fn retry_tick(&self, now: Instant) {
        let enabled = self
            .settings
            .get()
            .is_ok_and(|s| s.hosts_ops.auto_reconnect)
            && !self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire);
        let (mut changed, mut jobs) = (Vec::new(), Vec::new());
        {
            let mut retries = self.retries.lock().unwrap();
            retries.retain(|id, retry| {
                if !enabled
                    || next_delay(retry.attempt, now.saturating_duration_since(retry.dropped))
                        .is_none()
                {
                    changed.push(id.clone());
                    return false;
                }
                // A local open is only confirmed once its transport survives the settle window.
                if let Some(opened) = retry.opened {
                    if self.pty.is_alive(id)
                        && now.saturating_duration_since(opened) >= Duration::from_secs(2)
                    {
                        retry
                            .confirmed
                            .store(true, std::sync::atomic::Ordering::Release);
                        changed.push(id.clone());
                        return false;
                    }
                    return true;
                }
                let plan = retry.plan(now);
                if retry.shown.as_ref() != Some(&plan) {
                    retry.shown = Some(plan);
                    changed.push(id.clone());
                }
                if !retry.busy && now >= retry.due {
                    retry.busy = true;
                    jobs.push((id.clone(), retry.token.clone()));
                }
                true
            });
        }
        if let Some(r) = self.reporter() {
            for id in changed {
                r.reconnect_changed(&id);
            }
        }
        for (id, token) in jobs {
            let weak = self.weak_self.clone();
            std::thread::spawn(move || {
                if let Some(runtime) = weak.upgrade() {
                    runtime.retry_one(&id, &token);
                }
            });
        }
    }

    fn retry_one(&self, id: &str, token: &Arc<RetryToken>) {
        self.retry_one_with(id, token, &SystemRetryTransport(SystemRetryIo));
    }

    fn retry_valid(&self, id: &str, token: &Arc<RetryToken>) -> Result<()> {
        if !self.settings.get()?.hosts_ops.auto_reconnect
            || self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
        {
            self.clear_retry(id);
            return Err(remote_refused());
        }
        if !self.episode_live(id, token) {
            return Err(remote_refused());
        }
        Ok(())
    }

    /// The episode `token` is still the one of `id` and before its deadline. Takes `retries` (it waits while another
    /// callback holds it): a lookup, so it runs before the WSL read; the check after that read is `RetryToken::live`.
    fn episode_live(&self, id: &str, token: &Arc<RetryToken>) -> bool {
        self.retries
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|r| Arc::ptr_eq(&r.token, token))
            && token.live(self.now())
    }

    pub(super) fn retry_one_with(
        &self,
        id: &str,
        token: &Arc<RetryToken>,
        transport: &impl RetryTransport,
    ) {
        let operation = self.operation(id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let remaining = self
            .retries
            .lock()
            .unwrap()
            .get(id)
            .filter(|r| Arc::ptr_eq(&r.token, token))
            .map(|r| r.token.deadline.saturating_duration_since(self.now()));
        let Some(remaining) = remaining else {
            return;
        };
        if remaining.is_zero() {
            self.clear_retry(id);
            return;
        }
        let _deadline = crate::hosts::gate::CommandDeadline::new(remaining);
        let result = (|| {
            let session = self
                .reporter()
                .ok_or_else(remote_refused)?
                .terminal_session(id)?
                .ok_or_else(remote_refused)?;
            if !self.settings.get()?.hosts_ops.auto_reconnect
                || self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
                || session.state != SessionState::Disconnected
            {
                self.clear_retry(id);
                return Ok(());
            }
            self.retry_valid(id, token)?;
            let reporter = self.reporter().ok_or_else(remote_refused)?;
            if reporter.remote_is_lost(id)? {
                self.clear_retry(id);
                return Ok(());
            }
            let context = self.remote_context(&session)?.ok_or_else(remote_refused)?;
            let valid = || self.retry_valid(id, token);
            let running = transport.running(&context.host);
            valid()?;
            match running {
                Some(true) => {}
                Some(false) => {
                    reporter.remote_missing(id, &context.host, &Default::default(), true)?;
                    self.clear_retry(id);
                    return Ok(());
                }
                None => return Err(remote_refused()),
            }
            let has = transport.has(&context, &session, &valid);
            if has.is_err() {
                // Admission may have waited while WSL stopped. A failed running
                // list remains transient; only a definite stopped result is lost.
                valid()?;
                let running = transport.running(&context.host);
                valid()?;
                if running == Some(false) {
                    reporter.remote_missing(id, &context.host, &Default::default(), true)?;
                    self.clear_retry(id);
                    return Ok(());
                }
            }
            let has = has?;
            valid()?;
            if !has {
                let (boot, stopped) = transport.missing_boot(&context.host);
                valid()?;
                reporter.remote_missing(id, &context.host, &boot, stopped)?;
                self.clear_retry(id);
                return Ok(());
            }
            transport.attach(self, &context, &session, &valid)
        })();
        let now = Instant::now();
        {
            let mut retries = self.retries.lock().unwrap();
            if let Some(retry) = retries.get_mut(id).filter(|r| Arc::ptr_eq(&r.token, token)) {
                retry.attempt = retry.attempt.saturating_add(1);
                retry.busy = false;
                retry.due = now
                    + next_delay(retry.attempt, now.saturating_duration_since(retry.dropped))
                        .unwrap_or_default();
                if result.is_ok() && self.pty.is_alive(id) {
                    retry.opened = Some(now);
                }
            }
        }
        if let Some(r) = self.reporter() {
            r.reconnect_changed(id);
        }
    }

    pub(super) fn remote_exit_state(
        &self,
        remote: Option<&(HostKind, Session)>,
        code: Option<i32>,
    ) -> Option<SessionState> {
        remote.map(|(kind, session)| {
            if self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return SessionState::Disconnected;
            }
            let state = remote_terminal_exit_state(*kind, code);
            if state == SessionState::Exited {
                // A clean attach exit can be a detach. Missing is the only evidence of completion.
                match self
                    .remote_context(session)
                    .and_then(|c| c.ok_or_else(remote_refused))
                    .and_then(|c| remote_server_empty(&c, session))
                {
                    Ok(true)
                        if !self
                            .shutting_down
                            .load(std::sync::atomic::Ordering::Acquire) =>
                    {
                        SessionState::Exited
                    }
                    _ => SessionState::Disconnected,
                }
            } else {
                state
            }
        })
    }
    pub(super) fn remote_exit_retry(
        &self,
        id: &str,
        remote: Option<&(HostKind, Session)>,
        state: Option<SessionState>,
        code: Option<i32>,
        episode: Option<(Arc<RetryToken>, Arc<AtomicBool>)>,
    ) {
        let mut retries = self.retries.lock().unwrap();
        if let Some((token, confirmed)) = &episode {
            let current = retries
                .get(id)
                .is_some_and(|retry| Arc::ptr_eq(&retry.token, token))
                && token.live(self.now());
            if !confirmed.load(std::sync::atomic::Ordering::Acquire) && !current {
                return;
            }
        }
        // The setting and the shutdown flag are read under the lock that "setting off" and begin_shutdown take to clear
        // the episodes: a value read before that clear can never make an episode after it.
        let retry_drop = retry_allowed(
            remote.is_some_and(|(kind, _)| transport_dropped(*kind, code))
                && state == Some(SessionState::Disconnected),
            self.settings
                .get()
                .is_ok_and(|s| s.hosts_ops.auto_reconnect),
            self.shutting_down
                .load(std::sync::atomic::Ordering::Acquire),
        );
        #[cfg(test)]
        {
            let hook = self.after_reconnect_read.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
        }
        if retry_drop {
            retries
                .entry(id.into())
                .and_modify(|retry| retry.opened = None)
                .or_insert_with(|| Retry::new(Instant::now()));
        } else {
            retries.remove(id);
        }
        drop(retries);
        if let Some(r) = self.reporter() {
            r.reconnect_changed(id);
        }
    }
    pub(super) fn send_remote_text_for_run(
        &self,
        _session: &Session,
        _text: &str,
        _run: &str,
    ) -> Result<()> {
        Err(refused())
    }
    pub(super) fn stop_remote_locked(&self, session_id: &str) -> Result<()> {
        self.clear_retry(session_id);
        if let Some(reporter) = self.reporter() {
            if let Some(session) = reporter.terminal_session(session_id)? {
                if let Some(context) = self.remote_context(&session)? {
                    if self
                        .shutting_down
                        .load(std::sync::atomic::Ordering::Acquire)
                    {
                        reporter.report(
                            session_id,
                            StateInput::RemoteEnded(SessionState::Disconnected),
                        );
                    } else {
                        if remote_has(&context, &session, &|| {
                            self.record_remote_boot(&session, &context)
                        })? {
                            if self
                                .shutting_down
                                .load(std::sync::atomic::Ordering::Acquire)
                            {
                                return Err(remote_refused());
                            }
                            let (program, args) = guarded_remote_argv(
                                &context,
                                &session,
                                RemoteTerminalAction::Kill,
                            )?;
                            let (_, code) = tmux_capture(&context, &program, &args)?;
                            if code != Some(0)
                                || remote_has(&context, &session, &|| {
                                    self.record_remote_boot(&session, &context)
                                })?
                            {
                                return Err(remote_refused());
                            }
                        }
                        // A renamed session or extra panes/sessions in this UUID's server must not outlive deletion.
                        // Refuse rather than killing a different target or claiming the task was stopped.
                        if !remote_server_empty(&context, &session)? {
                            return Err(remote_refused());
                        }
                        if self
                            .shutting_down
                            .load(std::sync::atomic::Ordering::Acquire)
                        {
                            return Err(remote_refused());
                        }
                        reporter.report(session_id, StateInput::Slept);
                        if let Some(leases) = self.identities.get() {
                            leases.end(session_id);
                        }
                    }
                    // Fence the attach callback before closing its local client or deleting the worktree.
                    self.trackers.lock().unwrap().remove(session_id);
                    self.remote_runs.lock().unwrap().remove(session_id);
                    self.exited.notify_all();
                }
            }
        }
        Ok(())
    }
    fn record_remote_boot(&self, session: &Session, context: &RemoteTerminalContext) -> Result<()> {
        let reporter = self.reporter().ok_or_else(remote_refused)?;
        record_remote_seen(
            reporter.as_ref(),
            session,
            &context.host,
            crate::hosts::health::read_now,
        )
    }

    pub(super) fn remote_context(
        &self,
        session: &Session,
    ) -> Result<Option<RemoteTerminalContext>> {
        let context = self
            .reporter()
            .map(|r| r.remote_terminal(session))
            .transpose()
            .map(Option::flatten);
        #[cfg(test)]
        {
            let hook = self.lookup_hook.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook();
            }
        }
        context
    }

    fn tmux_context(&self, session: &Session) -> Result<RemoteTerminalContext> {
        if session.host_id == "local" || session.mode != SessionMode::Terminal {
            return Err(CoreError::coded(
                ErrorCode::RemoteTmuxTerminalMissing,
                "This session has no remote tmux terminal",
            ));
        }
        let context = self.remote_context(session)?.ok_or_else(remote_refused)?;
        // Early refusal; `tmux_capture` asks again after the gate admits the request.
        if !wsl_ready(&context.host, crate::monitor::remote::read_wsl_running) {
            return Err(remote_refused());
        }
        Ok(context)
    }

    pub fn session_scroll(&self, id: String, op: ScrollOp, lines: u32) -> Result<ScrollState> {
        let operation = self.operation(&id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let session = self
            .reporter()
            .ok_or_else(remote_refused)?
            .terminal_session(&id)?
            .ok_or_else(remote_refused)?;
        let result = (|| {
            let context = self.tmux_context(&session)?;
            let words = scroll_words(&context.host, &session, op, lines)?;
            let path = crate::hosts::preflight::path_env(&context.host);
            let mut argv = Vec::new();
            if let Some(path) = &path {
                argv.extend(["env", path.as_str()]);
            }
            argv.push("sh");
            argv.extend(words.iter().map(String::as_str));
            let runner = crate::git::Runner::HostWorktree {
                host: context.host.clone(),
                repo: context.repo.clone(),
                path: session.cwd.clone(),
            };
            let (program, args) = runner.host_argv(&session.cwd, argv[0], &argv[1..])?;
            let (output, code) = tmux_capture(&context, &program, &args)?;
            if code != Some(0) {
                return Err(remote_refused());
            }
            parse_scroll_state(&output.stdout)
        })();
        crate::hosts::gate::ops_log(
            &session.host_id,
            Some(&id),
            "session_scroll",
            if result.is_ok() { "ok" } else { "failed" },
        );
        result
    }

    pub fn session_clear_history(&self, id: String) -> Result<()> {
        let operation = self.operation(&id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let session = self
            .reporter()
            .ok_or_else(remote_refused)?
            .terminal_session(&id)?
            .ok_or_else(remote_refused)?;
        let result = (|| {
            let context = self.tmux_context(&session)?;
            let (program, args) =
                guarded_remote_argv(&context, &session, RemoteTerminalAction::ClearHistory)?;
            let (_, code) = tmux_capture(&context, &program, &args)?;
            if code == Some(0) {
                Ok(())
            } else {
                Err(remote_refused())
            }
        })();
        crate::hosts::gate::ops_log(
            &session.host_id,
            Some(&id),
            "session_clear_history",
            if result.is_ok() { "ok" } else { "failed" },
        );
        result
    }

    pub(crate) fn restore_remote(
        &self,
        sessions: &crate::sessions::SessionService,
        id: &str,
        fresh_agent: bool,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<crate::recovery::RestoreOutcome> {
        self.restore_remote_with_admitted(
            sessions,
            id,
            fresh_agent,
            &SystemRestoreTransport,
            permits,
        )
    }

    #[cfg(test)]
    pub(super) fn restore_remote_with(
        &self,
        sessions: &crate::sessions::SessionService,
        id: &str,
        fresh_agent: bool,
        transport: &impl RestoreTransport,
    ) -> Result<crate::recovery::RestoreOutcome> {
        let session = sessions.get(id)?;
        let permits = self.maintenance_permits(&session)?;
        self.restore_remote_with_admitted(sessions, id, fresh_agent, transport, &permits)
    }

    fn restore_remote_with_admitted(
        &self,
        sessions: &crate::sessions::SessionService,
        id: &str,
        fresh_agent: bool,
        transport: &impl RestoreTransport,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<crate::recovery::RestoreOutcome> {
        use crate::hosts::conversation::ensure_conversation_available;
        use crate::recovery::RestoreOutcome;
        let operation = self.operation(id);
        let _operation = restore_lock(&operation)?;
        let session = sessions.get(id)?;
        let context = self.remote_context(&session)?.ok_or_else(remote_refused)?;
        if !context.host.enabled {
            return Err(remote_refused());
        }
        // Validate the persisted M11 ownership before granting the only permission to boot WSL.
        guarded_remote_argv(&context, &session, RemoteTerminalAction::Has)?;
        match transport.running(&context.host) {
            Some(true) => {}
            Some(false) if context.host.kind == HostKind::Wsl => {
                transport.boot(|| self.start_stopped_distro_for_restore(&context.host))?
            }
            _ => return Err(remote_refused()),
        }
        let preflight = transport.preflight(&context.host)?;
        if !preflight.ok || crate::hosts::preflight::agent_ready(&preflight, session.agent).is_err()
        {
            return Err(remote_refused());
        }
        let present = transport.has(&context, &session)?;
        if present && self.pty.is_alive(id) {
            return Ok(RestoreOutcome::AlreadyRunning);
        }
        // Reserve the actual PTY slot before creating a remote workload, not a racy count of live PTYs.
        let reservation = self.pty.reserve_restore(id)?;
        if present {
            transport.start(self, &session, &context, None, reservation, false, permits)?;
            return Ok(RestoreOutcome::AlreadyRunning);
        }
        // A shared lock fences competing conversation claims across different sessions.
        static CONVERSATIONS: Mutex<()> = Mutex::new(());
        let _conversations = restore_lock(&CONVERSATIONS)?;
        let conversation = match sessions.agent_ref(id)? {
            Some(id) => Some(id),
            None if session.agent != AgentKind::Blank => {
                transport.find(&context.host, session.agent, &session.cwd)?
            }
            None => None,
        };
        if let Some(reference) = &conversation {
            let live = sessions
                .list()?
                .into_iter()
                .filter(|other| !matches!(other.state, SessionState::Exited | SessionState::Error))
                .map(|other| {
                    sessions
                        .agent_ref(&other.id)
                        .map(|reference| reference.map(|reference| (other.id, reference)))
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten();
            ensure_conversation_available(reference, id, live)?;
            sessions.set_agent_ref(id, reference)?;
        } else if !fresh_agent {
            return Ok(RestoreOutcome::NoConversation);
        }
        // Reachability/preflight is not a boot reading. Unknown must never authorize a workload.
        let boot = transport.read_boot(&context.host)?;
        if boot
            .linux
            .as_deref()
            .and_then(crate::hosts::boot::parse_linux_boot_id)
            .is_none()
            || crate::hosts::boot::verdict(context.host.kind, &boot, &boot)
                != crate::hosts::boot::BootVerdict::Same
        {
            return Err(remote_refused());
        }
        transport.start(
            self,
            &session,
            &context,
            conversation.as_deref(),
            reservation,
            true,
            permits,
        )?;
        Ok(RestoreOutcome::Restored)
    }

    /// The sole production operation allowed to boot a stopped distro, reached only by explicit restore.
    fn start_stopped_distro_for_restore(&self, host: &Host) -> Result<()> {
        let reporter = self.reporter().ok_or_else(remote_refused)?;
        let operation = reporter.terminal_host_operation(&host.id)?;
        let _operation = restore_lock(&operation)?;
        if reporter.terminal_host(&host.id)? != *host
            || !host.enabled
            || self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(remote_refused());
        }
        let (program, args) = crate::hosts::exec::host_argv(host, None, "/bin/true", &[])?;
        let mut command = crate::proc::cmd(program);
        command.args(args);
        let output = crate::hosts::gate::HostGate::global()
            .run(
                &host.id,
                crate::hosts::gate::Priority::User,
                None,
                command,
                Duration::from_secs(60),
            )?
            .ok_or_else(remote_refused)?;
        if !output.success || !crate::recovery::wsl_running(host) {
            return Err(remote_refused());
        }
        Ok(())
    }

    pub fn reconnect(&self, session: &Session) -> Result<()> {
        let _permits = self.maintenance_permits(session)?;
        let operation = self.operation(&session.id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.clear_retry(&session.id);
        self.reconnect_locked(session, &_permits)
    }

    fn reconnect_locked(
        &self,
        session: &Session,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<()> {
        let reporter = self.reporter().ok_or_else(remote_refused)?;
        let session = reporter
            .terminal_session(&session.id)?
            .ok_or_else(remote_refused)?;
        if session.state != SessionState::Disconnected {
            return Err(remote_refused());
        }
        let context = self.remote_context(&session)?.ok_or_else(remote_refused)?;
        if reporter.remote_is_lost(&session.id)? {
            return Ok(());
        }
        let detected = reporter.detect_remote_loss(&context.host);
        if reporter.remote_is_lost(&session.id)? {
            return Ok(());
        }
        detected?;
        let session = reporter
            .terminal_session(&session.id)?
            .ok_or_else(remote_refused)?;
        if session.state != SessionState::Disconnected {
            return Ok(());
        }
        self.start_remote_locked(&session, &context, false, None, None, permits)
    }

    pub fn restart_remote(&self, session: &Session) -> Result<()> {
        let _permits = self.maintenance_permits(session)?;
        if self.remote_context(session)?.is_some() {
            if !matches!(session.state, SessionState::Exited | SessionState::Error) {
                return Err(remote_refused());
            }
            self.start_if(session, &mut || Ok(true), &_permits)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_remote_locked(
        &self,
        session: &Session,
        context: &RemoteTerminalContext,
        create: bool,
        resume: Option<&str>,
        reservation: Option<crate::pty::Reservation<'_>>,
        _permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<()> {
        self.start_remote_checked(session, context, create, resume, reservation, None)
    }

    fn start_remote_checked(
        &self,
        session: &Session,
        context: &RemoteTerminalContext,
        create: bool,
        resume: Option<&str>,
        reservation: Option<crate::pty::Reservation<'_>>,
        retry_valid: Option<&dyn Fn() -> Result<()>>,
    ) -> Result<()> {
        self.start_remote_with_io(
            session,
            context,
            create,
            resume,
            reservation,
            retry_valid,
            &SystemRetryIo,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_remote_with_io(
        &self,
        session: &Session,
        context: &RemoteTerminalContext,
        create: bool,
        resume: Option<&str>,
        reservation: Option<crate::pty::Reservation<'_>>,
        retry_valid: Option<&dyn Fn() -> Result<()>>,
        io: &impl RetryIo,
    ) -> Result<()> {
        let restoring = reservation.is_some();
        let _ = guarded_remote_argv(
            context,
            session,
            if create {
                RemoteTerminalAction::New
            } else {
                RemoteTerminalAction::Has
            },
        )?;
        if self
            .shutting_down
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(remote_refused());
        }
        let mut trackers = self.trackers.lock().unwrap();
        if self.pty.is_alive(&session.id) {
            return Err(CoreError::coded(
                ErrorCode::TerminalAlreadyAttached,
                "Terminal is already attached",
            ));
        }
        while trackers.contains_key(&session.id) {
            let budget = crate::hosts::gate::remaining(Duration::from_secs(60));
            if budget.is_zero() {
                return Err(remote_refused());
            }
            trackers = self.exited.wait_timeout(trackers, budget).unwrap().0;
        }
        drop(trackers);
        // Every wait first: the host row (SQLite), then the retry's setting (SQLite) and `retries` lock.
        let validate = || -> Result<()> {
            let fresh = self.remote_context(session)?.ok_or_else(remote_refused)?;
            if let Some(valid) = retry_valid {
                valid()?;
            }
            if crate::hosts::gate::remaining(Duration::from_secs(60)).is_zero() {
                return Err(remote_refused());
            }
            if fresh.host != context.host
                || fresh.repo != context.repo
                || self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            Ok(())
        };
        if create {
            // A restore has a budget of its own: a preflight that spent it is a timeout, not a failed preflight.
            let preflight = if restoring {
                crate::hosts::preflight::preflight_for_restore(&context.host)?
            } else {
                crate::hosts::preflight::preflight(&context.host)?
            };
            if !preflight.ok
                || crate::hosts::preflight::agent_ready(&preflight, session.agent).is_err()
            {
                return Err(remote_refused());
            }
        }
        // Preflight can be slow. Fence updates only after it, then reload the host
        // and keep the fence through create/attach registration, without holding SQLite.
        let host_operation = self
            .reporter()
            .ok_or_else(remote_refused)?
            .terminal_host_operation(&context.host.id)?;
        let _host_operation = restore_lock(&host_operation)?;
        validate()?;
        if create {
            if !remote_server_empty(context, session)? {
                return Err(remote_refused());
            }
            validate()?;
            let (program, args) =
                guarded_remote_resume_argv(context, session, RemoteTerminalAction::New, resume)?;
            // Session -> host -> shutdown, after preflight. Keep the check and
            // dispatch atomic with begin_shutdown; release before PTY callbacks.
            let _shutdown_fence = self.quick.lock().unwrap();
            if self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            // An uncertain create may already own a workload. Keep explicit reconnect available,
            // including a wake from Sleeping, without weakening the stop callback fence.
            if let Some(r) = self.reporter() {
                r.report(&session.id, StateInput::RemoteLaunchUncertain);
            }
            let (_, code) = tmux_capture(context, &program, &args)?;
            if code != Some(0) {
                return Err(remote_refused());
            }
            self.record_remote_boot(session, context)?;
        } else if retry_valid.is_none()
            && !remote_has(context, session, &|| {
                self.record_remote_boot(session, context)
            })?
        {
            // It disappeared between restore's probe and attach. Keep the lost entry for a retry.
            if restoring {
                return Err(remote_refused());
            }
            validate()?;
            if let Some(r) = self.reporter() {
                r.remote_ended(&session.id, SessionState::Exited);
            }
            return Ok(());
        }
        if self
            .shutting_down
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(remote_refused());
        }
        validate()?;
        let (program, args) = guarded_remote_argv(context, session, RemoteTerminalAction::Attach)?;
        let program = program
            .to_str()
            .and_then(crate::proc::resolve_program)
            .ok_or_else(remote_refused)?;
        let spec = PtySpec {
            program: program.to_string_lossy().into_owned(),
            args: args
                .into_iter()
                .map(|a| a.into_string().map_err(|_| remote_refused()))
                .collect::<Result<Vec<_>>>()?,
            cwd: std::env::temp_dir(),
            env: vec![],
            env_remove: Vec::new(),
            cols: 80,
            rows: 24,
        };
        let mut tracker = ActivityTracker::for_session(session.agent, None);
        if retry_valid.is_some() {
            tracker.retry_episode = self
                .retries
                .lock()
                .unwrap()
                .get(&session.id)
                .map(|retry| (retry.token.clone(), retry.confirmed.clone()));
        }
        let run = tracker.run.clone();
        let bytes_run = run.clone();
        let bytes_runtime = self.weak_self.clone();
        let exit_runtime = self.weak_self.clone();
        let bytes_id = session.id.clone();
        let exit_id = session.id.clone();
        let episode = tracker
            .retry_episode
            .as_ref()
            .map(|(token, _)| token.clone());
        // Asked last, cannot wait: no lock, no lookup. A retry reads only its token (Stop, auto-reconnect off, removal and
        // shutdown cancel it; the deadline is fixed); other attaches read shutdown and the command budget.
        let still_wanted = || match (retry_valid, &episode) {
            (Some(_), Some(token)) => token.live(self.now()),
            (Some(_), None) => false,
            (None, _) => {
                !self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
                    && !crate::hosts::gate::remaining(Duration::from_secs(60)).is_zero()
            }
        };
        let mut trackers = self.trackers.lock().unwrap();
        validate()?;
        let spawn_valid = || {
            // Order: every wait first (host row, setting, `retries`), then the WSL list, then only `still_wanted`
            // before the spawn: nothing that can wait sits between the list read and the spawn.
            validate()?;
            let running = io.running(&context.host);
            // ponytail: the instant between this read and the spawn stays open — no design can close it (a distro may
            // stop right after any read); accepted by CEO ruling 22/11.
            if !still_wanted() {
                return Err(remote_refused());
            }
            match running {
                Some(true) => Ok(()),
                Some(false) => {
                    if retry_valid.is_some() {
                        if let Some(reporter) = self.reporter() {
                            reporter.remote_missing(
                                &session.id,
                                &context.host,
                                &Default::default(),
                                true,
                            )?;
                        }
                        self.clear_retry(&session.id);
                    }
                    Err(remote_refused())
                }
                None => Err(remote_refused()),
            }
        };
        spawn_valid()?;
        trackers.insert(session.id.clone(), tracker);
        self.remote_runs
            .lock()
            .unwrap()
            .insert(session.id.clone(), (context.host.kind, session.clone()));
        let hooks = PtyHooks {
            on_bytes: Box::new(move |bytes| {
                if let Some(runtime) = bytes_runtime.upgrade() {
                    runtime.output(&bytes_id, &bytes_run, bytes);
                }
            }),
            on_exit: Box::new(move |code| {
                if let Some(runtime) = exit_runtime.upgrade() {
                    runtime.process_exited(&exit_id, &run, false, code);
                }
            }),
        };
        let result = io
            .open(
                &self.pty,
                &session.id,
                spec,
                hooks,
                reservation,
                &spawn_valid,
            )
            .map_err(remote_pty_error);
        if result.is_err() {
            trackers.remove(&session.id);
            self.remote_runs.lock().unwrap().remove(&session.id);
            self.exited.notify_all();
            if let Some(r) = self.reporter() {
                r.report(
                    &session.id,
                    StateInput::RemoteEnded(SessionState::Disconnected),
                );
            }
        } else if self
            .shutting_down
            .load(std::sync::atomic::Ordering::Acquire)
        {
            self.pty.kill(&session.id)?;
            if let Some(r) = self.reporter() {
                r.report(
                    &session.id,
                    StateInput::RemoteEnded(SessionState::Disconnected),
                );
            }
        } else if let Some(r) = self.reporter() {
            if context.host.kind == HostKind::Ssh {
                if let Some(leases) = self.identities.get() {
                    leases.session_started(&session.host_id, &session.id);
                }
            }
            if retry_valid.is_some() {
                // The gate asks again when it admits the read: a Stop or expiry that came meanwhile reads nothing.
                let health = io.health(&context.host, &still_wanted).ok().flatten();
                r.record_retry_boot(&session.id, &context.host, health.as_ref())?;
            } else {
                // ponytail: when the host's boot id changed, this read runs host detection, which emits its own
                // LostChanged; a recovery restore around it then emits a second one. Payload is null and the UI only
                // re-reads the list, so the duplicate costs one read. Upgrade path: detection returns `changed` to the
                // restore instead of emitting.
                record_remote_seen(r.as_ref(), session, &context.host, |host| {
                    io.health(host, &|| true)
                })?;
            }
            r.report(&session.id, StateInput::Spawned);
        }
        result
    }
}
