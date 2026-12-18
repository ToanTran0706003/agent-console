use crate::error::ErrorCode;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::accounts::AccountService;
use crate::agents::event::AgentEvent;
use crate::events::{CoreEvent, EventSink};
use crate::model::{
    Account, AgentKind, Host, HostKind, Provider, Session, SessionMode, SessionState, TeamRole,
};
use crate::pty::{OnLost, PtyAttach, PtyHooks, PtyManager, PtySpec, Subscriber};
use crate::recovery::wsl_ready;
use crate::settings::SettingsService;
use crate::team::{launch::TerminalTeamArgs, TeamService};
use crate::{CoreError, Result};

use super::input_guard::{refused, Delivery, GuardState, Trackers};
use super::runtime::{RemoteTerminalContext, RuntimeReporter, SessionRuntime};
use super::state::StateInput;

pub const IDLE_AFTER: Duration = Duration::from_secs(2);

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
struct RetryToken {
    /// Set when the episode leaves `retries` (Stop, auto-reconnect off, expiry, shutdown): see `Drop for Retry`.
    cancelled: std::sync::atomic::AtomicBool,
    deadline: Instant,
}

impl RetryToken {
    fn live(&self, now: Instant) -> bool {
        !self.cancelled.load(std::sync::atomic::Ordering::Acquire) && now < self.deadline
    }
}

struct Retry {
    dropped: Instant,
    due: Instant,
    attempt: u32,
    busy: bool,
    token: Arc<RetryToken>,
    confirmed: Arc<std::sync::atomic::AtomicBool>,
    shown: Option<crate::model::ReconnectPlan>,
    opened: Option<Instant>,
}

impl Retry {
    fn new(now: Instant) -> Self {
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

    fn plan(&self, now: Instant) -> crate::model::ReconnectPlan {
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

trait RetryTransport {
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

trait RetryIo {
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
struct SystemRetryIo;
impl RetryIo for SystemRetryIo {}

struct SystemRetryTransport<I = SystemRetryIo>(I);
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
trait RestoreTransport {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScrollOp {
    Up,
    Down,
    Top,
    Bottom,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ScrollState {
    pub in_copy_mode: bool,
    pub alternate: bool,
}

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// tmux 3.2a command queue: set global defaults before creating the first pane.
const TMUX_NEW_OPTIONS: &[&str] = &[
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
const SCROLL_SCRIPT: &str = r#"native=$1; socket=$2; target=$3; op=$4; lines=$5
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

fn parse_scroll_state(output: &str) -> Result<ScrollState> {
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

fn scroll_words(host: &Host, session: &Session, op: ScrollOp, lines: u32) -> Result<Vec<String>> {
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
enum RemoteTerminalAction {
    New,
    Has,
    Attach,
    Kill,
    List,
    ClearHistory,
}

fn remote_refused() -> CoreError {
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

fn remote_pty_error(error: CoreError) -> CoreError {
    if error.code() == ErrorCode::TerminalLimit {
        error
    } else {
        remote_refused()
    }
}

// Only Blank panes load a login shell; other tools keep the fixed native executable guard.
const NATIVE_EXEC: &str = concat!(
    crate::hosts::exec::native_tool_lookup!(),
    r#"unset TMUX TMUX_PANE; tool=$1; shift; case "$tool" in shell) s=$(getent passwd "$(id -u)" 2>/dev/null | cut -d: -f7); [ -x "$s" ] || s=$SHELL; case "${s##*/}" in ''|nologin|false) s=/bin/sh;; esac; [ -x "$s" ] || s=/bin/sh; exec "$s" -l;; tmux|claude|codex) ;; *) exit 97;; esac; native_tool "$tool"; [ -n "$f" ] || exit 97; exec "$f" "$@""#,
);

fn remote_words(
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

fn interactive_transport(host: &Host, action: RemoteTerminalAction, args: &mut Vec<OsString>) {
    if action == RemoteTerminalAction::Attach {
        match host.kind {
            HostKind::Ssh => args.insert(0, "-tt".into()),
            HostKind::Docker => args.insert(1, "-it".into()),
            _ => {}
        }
    }
}

fn remote_terminal_argv(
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

fn quick_terminal_argv(host: &Host, id: uuid::Uuid) -> Result<(PathBuf, Vec<OsString>)> {
    let cwd = host.work_root.as_deref().ok_or_else(remote_refused)?;
    if crate::git::posix_path(cwd)? != cwd {
        return Err(remote_refused());
    }
    let script = format!(
        "{}\ntrusted_work_root \"$1\" || exit 97\ncd -- \"$1\" || exit 97\nshift\nexec sh -c \"$@\"",
        crate::git::TRUSTED_WORK_ROOT
    );
    let socket = format!("ac-{id}");
    let name = format!("ac-{}", &id.simple().to_string()[24..]);
    let mut argv = vec![
        "-c",
        &script,
        "sh",
        cwd,
        NATIVE_EXEC,
        "sh",
        "tmux",
        "-L",
        &socket,
        "-f",
        "/dev/null",
    ];
    argv.extend(TMUX_NEW_OPTIONS);
    // The quick panel owns the attached client. Closing it also removes this private tmux session.
    argv.extend([
        "set-option",
        "-g",
        "destroy-unattached",
        "on",
        ";",
        "new-session",
        "-s",
        &name,
        "sh",
        "-c",
        NATIVE_EXEC,
        "sh",
        "shell",
    ]);
    let (program, mut args) = crate::hosts::exec::host_argv(host, None, "sh", &argv)?;
    interactive_transport(host, RemoteTerminalAction::Attach, &mut args);
    Ok((program, args))
}

fn remote_terminal_exit_state(host: HostKind, code: Option<i32>) -> SessionState {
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

fn transport_dropped(host: HostKind, code: Option<i32>) -> bool {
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
fn remote_capture_on(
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

fn remote_capture_result(
    result: Result<Option<(crate::proc::Captured, Option<i32>)>>,
) -> Result<(crate::proc::Captured, Option<i32>)> {
    result
        .map_err(|error| match error {
            CoreError::DeadlineExceeded => error,
            _ => remote_refused(),
        })?
        .ok_or_else(remote_refused)
}

fn guarded_remote_argv(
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

fn remote_has_result(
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

fn record_remote_seen(
    reporter: &dyn RuntimeReporter,
    session: &Session,
    host: &Host,
    read: impl FnOnce(&Host) -> Result<Option<crate::hosts::health::HostHealth>>,
) -> Result<()> {
    let health = read(host).ok().flatten();
    reporter.record_remote_boot(&session.id, host, health.as_ref())
}

fn remote_server_empty(context: &RemoteTerminalContext, session: &Session) -> Result<bool> {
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

fn validate_team_task(task: &str) -> Result<()> {
    // Same Unicode-character limit as team_create_worker's MCP task schema.
    if task.chars().count() > 20_000
        || task
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(CoreError::coded(
            ErrorCode::InvalidTerminalWorkerTask,
            "invalid terminal worker task",
        ));
    }
    Ok(())
}

/// What is pasted into a worker's terminal for a task, as if the user had typed it. A first character `!` makes the TUI of
/// Claude and of Codex run the rest as a shell command, outside the worker's approval mode, and `/` makes it a slash
/// command; which other leading characters a TUI skips or reads as an operator (a byte order mark, a zero-width space,
/// `&`, `#`, `@`) is not ours to guess. So every task, for both agents, is pasted behind this label; none is refused.
const TASK_LABEL: &str = "Task: ";

#[derive(Clone, Copy)]
pub struct TeamTerminalTiming {
    pub paste_gap: Duration,
    pub codex_quiet: Duration,
    /// How long a Codex worker may go without its own idle before the session says it needs the user (nothing is typed).
    pub codex_notice_after: Duration,
    pub trust_wait: Duration,
    pub submit_cap: Duration,
    /// How long after the task's CR a Codex worker may go without its `working` before one more CR is sent (once per task).
    pub submit_retry: Duration,
    /// How long a Codex worker's `done`/`idle` waits for the `notify` that brings its last words, before the worker
    /// counts as done without them.
    pub notify_wait: Duration,
}

impl Default for TeamTerminalTiming {
    fn default() -> Self {
        Self {
            paste_gap: Duration::from_millis(300),
            codex_quiet: Duration::from_millis(1500),
            codex_notice_after: Duration::from_secs(20),
            trust_wait: Duration::from_secs(8),
            submit_cap: Duration::from_secs(30),
            submit_retry: Duration::from_secs(3),
            notify_wait: Duration::from_secs(3),
        }
    }
}

struct WorkerStartup {
    agent: AgentKind,
    started: Instant,
    last_output: Instant,
    /// The last state a Codex terminal said in its `OSC 7501` strings, as the tracker parsed it (`codex_state`): Codex is
    /// ready for its task while this is `idle` (and quiet), so a later `working` or `blocked` takes the readiness back.
    state: Option<CodexOsc>,
    ready: bool,
    warned: bool,
    task: Option<String>,
    queue_id: Option<(String, String)>,
    claim_team: Weak<TeamService>,
    /// The hosts whose maintenance permits a task's hand-off needs (its own and its lead's, S-UB-8).
    hosts: Vec<String>,
    /// Taken right before the task's first byte and kept until the agent took it up (or the cap): waiting for the trust
    /// dialog or for idle holds none (S-UB-8).
    delivery_permits: Vec<crate::hosts::maintenance::OperationPermit>,
    pasted: Option<Instant>,
    /// When the task's CR went out and nothing has said yet that the agent took it up.
    submitted: Option<Instant>,
    /// No more CR for this task: the one more CR of a Codex task that was not taken up has gone out (once per task,
    /// `advance`), or Codex said something since the CR that an Enter could answer (`codex_state`). Reset by the CR.
    retried: bool,
    /// The agent took the task up: Codex's first `working` after the CR (or, failing that, the cap). Its next `done` or
    /// `idle` ends the turn.
    taken: bool,
    /// A Codex turn that has ended (`done` or `idle`, and since when) and waits for its last words, which come with
    /// `notify`, before it is reported.
    ended: Option<(Instant, CodexOsc)>,
    timing: TeamTerminalTiming,
}

/// What one look at a worker's startup writes (`TerminalRuntime::plan_worker`).
struct WorkerStep {
    previous_task: Option<String>,
    previous_paste: Option<Instant>,
    previous_retry: bool,
    claim: Option<(String, String)>,
    writes: Vec<String>,
    advanced: Result<bool>,
    /// When the task's Enter was planned: put in the tracker once it went out.
    enter_at: Option<Instant>,
    /// The delivery permits, alive through the writes even if the tracker goes meanwhile (S-UB-8).
    _permits: Vec<crate::hosts::maintenance::OperationPermit>,
}

impl Drop for WorkerStartup {
    fn drop(&mut self) {
        if let (Some((id, owner)), Some(team)) = (&self.queue_id, self.claim_team.upgrade()) {
            team.release_worker(id, owner);
        }
    }
}

impl WorkerStartup {
    fn new(agent: AgentKind, now: Instant, timing: TeamTerminalTiming) -> Self {
        Self {
            agent,
            started: now,
            last_output: now,
            state: None,
            ready: false,
            warned: false,
            task: None,
            queue_id: None,
            claim_team: Weak::new(),
            hosts: Vec::new(),
            delivery_permits: Vec::new(),
            pasted: None,
            submitted: None,
            retried: false,
            taken: false,
            ended: None,
            timing,
        }
    }

    /// What the `OSC 7501` states of one read of a Codex terminal said, as the tracker parsed them (`process_codex`):
    /// `state` is the last of them (the one that counts for readiness: a `working` or `blocked` after an `idle` takes it
    /// back), `worked` and `blocked` whether a `working` or a `blocked` came among them.
    ///
    /// An Enter that was not asked for answers whatever Codex asks, so once Codex has said anything but `idle` since the
    /// task's CR (`blocked`, `done`, ...) the one more CR of `advance` is not sent for that task.
    fn codex_state(&mut self, state: CodexOsc, worked: bool, blocked: bool) {
        self.state = Some(state);
        if self.submitted.is_some() && (worked || blocked || state != CodexOsc::Idle) {
            self.retried = true;
        }
    }

    /// Bytes of the terminal's output: whatever it prints counts as Codex still drawing.
    fn output(&mut self, now: Instant, bytes: &[u8]) {
        if !bytes.is_empty() && !self.ready {
            self.last_output = now;
        }
    }

    fn advance(
        &mut self,
        now: Instant,
        ready: bool,
        mut write: impl FnMut(&str) -> Result<()>,
    ) -> Result<bool> {
        // Codex is ready when its latest state is idle and it has been quiet for a while (T27 measured it: 10.4 to 11.9 s
        // after the start). There is no deadline that types anyway: Codex's trust prompt, its update prompt and its hooks
        // panel take whatever is typed (T27, live), so a terminal that never says idle is left to the user (the notice below).
        self.ready |= match self.agent {
            AgentKind::Claude => ready,
            AgentKind::Codex => {
                self.state == Some(CodexOsc::Idle)
                    && now.saturating_duration_since(self.last_output) >= self.timing.codex_quiet
            }
            AgentKind::Blank => false,
        };
        // One notice per start: Claude's trust dialog after 8 s, a Codex that has not said idle after 20 s.
        let notice_after = match self.agent {
            AgentKind::Claude => Some(self.timing.trust_wait),
            AgentKind::Codex => Some(self.timing.codex_notice_after),
            AgentKind::Blank => None,
        };
        let warn = !self.ready
            && !self.warned
            && notice_after
                .is_some_and(|after| now.saturating_duration_since(self.started) >= after);
        self.warned |= warn;
        if let Some(pasted) = self.pasted {
            if now.saturating_duration_since(pasted) >= self.timing.paste_gap {
                write("\r")?;
                self.pasted = None;
                self.submitted = Some(now);
                self.retried = false;
            }
        } else if self.ready {
            if let Some(task) = self.task.as_ref() {
                validate_team_task(task)?;
                write(&format!("\x1b[200~{TASK_LABEL}{task}\x1b[201~"))?;
                self.task = None;
                self.pasted = Some(now);
            }
        }
        // Codex 0.171.0 left a task of 461 characters in its composer after that CR (T27, live: 2 of 2 runs; an Enter a few
        // seconds later submitted it). A Codex that has not said `working` (`process_codex` clears `submitted`) by
        // `submit_retry` after the CR gets one more CR, once per task, while its latest state is still idle (an Enter on an
        // empty composer does nothing; an Enter on a question of Codex answers it: `codex_state`).
        if self.agent == AgentKind::Codex
            && !self.retried
            && self.pasted.is_none()
            && self.state == Some(CodexOsc::Idle)
        {
            if let Some(submitted) = self.submitted {
                if now.saturating_duration_since(submitted) >= self.timing.submit_retry {
                    write("\r")?;
                    self.retried = true;
                }
            }
        }
        Ok(warn)
    }
}

/// What a Codex terminal says about itself in its `OSC 7501` strings (PROTOCOLS.md, "Terminal team").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexOsc {
    Working,
    Blocked,
    Done,
    Idle,
}

/// Reads the payload of an `OSC 7501` string, what follows `7501;`: `state=<name>`, then `:`-separated fields
/// (`state=working:app=codex`, `state=blocked:app=codex:kind=permission`). Only the part before the first `:` is read.
/// The bare `state=clear` Codex sends at its exit, and any other name, say nothing.
pub fn parse_osc7501(payload: &str) -> Option<CodexOsc> {
    match payload.split(':').next() {
        Some("state=working") => Some(CodexOsc::Working),
        Some("state=blocked") => Some(CodexOsc::Blocked),
        Some("state=done") => Some(CodexOsc::Done),
        Some("state=idle") => Some(CodexOsc::Idle),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Activity {
    Busy,
    Idle,
    /// Any BEL byte, the one that ends a window title included: the session turns unread.
    Bell,
    /// A BEL that rings (see `tracker_the_bel_that_ends_a_title_does_not_ring`): what a toast is for.
    Ring,
    /// An `OSC 7501` state, whatever program printed it: only a Codex terminal's counts (`process_codex`).
    Codex(CodexOsc),
}

/// What a read or a tick decided under `trackers`, sent once it is let go (`send_after`, S-RS-10).
#[derive(Debug, Default)]
struct Reports {
    activities: Vec<Activity>,
    /// A worker took its task up: `team.terminal_delivered`, after its state.
    delivered: bool,
}

/// Where the output is, as far as a bell goes. ConPTY ends the window title it sends (`ESC ] 0 ; title BEL`) with a BEL
/// that rings nothing, and so do the OSC strings a shell writes (prompt marks, the working folder); a BEL inside a DCS,
/// SOS, PM or APC string is payload. The terminal on screen reads them the same way. Fixed state: no payload is kept
/// (the tracker keeps the one of `OSC 7501` itself).
#[derive(Clone, Copy)]
enum Escape {
    Text,
    /// Right after an ESC.
    Esc,
    /// Inside `ESC ]`, up to its BEL, its ST or the ESC that cuts it short.
    Osc,
    /// Inside `ESC P`, `ESC X`, `ESC ^` or `ESC _`, up to its ST or the ESC that cuts it short.
    Str,
}

impl Escape {
    /// Moves over one byte; true when that byte is a bell that rings.
    fn step(&mut self, byte: u8) -> bool {
        let (next, rings) = match (*self, byte) {
            (_, 0x18 | 0x1a) => (Self::Text, false),
            (_, 0x1b) => (Self::Esc, false),
            (Self::Osc, 0x07) => (Self::Text, false),
            (Self::Osc, _) => (Self::Osc, false),
            (Self::Str, _) => (Self::Str, false),
            (Self::Esc, b']') => (Self::Osc, false),
            (Self::Esc, b'P' | b'X' | b'^' | b'_') => (Self::Str, false),
            (state, 0x07) => (state, true),
            _ => (Self::Text, false),
        };
        *self = next;
        rings
    }
}

/// The opening of the OSC strings the tracker keeps, and the most it keeps of one (a real one is under 50 bytes).
const OSC_7501: &[u8] = b"7501;";
const OSC_7501_LIMIT: usize = 256;

pub struct ActivityTracker {
    pub(crate) guard: GuardState,
    hosted_run: bool,
    hosted_stopping: bool,
    #[cfg(test)]
    pub(crate) hosted: Option<bool>,
    run: Arc<()>,
    status_profile: Option<PathBuf>,
    /// Keeps this session's reports in the order they were decided (S-RS-10): taken before `trackers` is let go and
    /// held while they are sent. Lock order: `trackers`, then `report`; nothing takes `trackers` inside a report.
    report: Arc<Mutex<()>>,
    retry_episode: Option<(Arc<RetryToken>, Arc<std::sync::atomic::AtomicBool>)>,
    idle_after: Duration,
    last_bytes: Option<Instant>,
    busy: bool,
    escape: Escape,
    /// The last byte was C2, the first of a C1 control in UTF-8.
    c2: bool,
    /// The OSC string being read, while it can still be `7501;...`: any other string is dropped at its first byte, so
    /// the window titles around Codex's states cost nothing.
    osc: Option<Vec<u8>>,
    /// This is a Codex terminal: its OSC 7501 states count.
    codex: bool,
    /// An OSC 7501 state has come.
    codex_signalled: bool,
    worker: Option<WorkerStartup>,
}

impl ActivityTracker {
    pub(crate) fn is_hosted(&self) -> bool {
        #[cfg(test)]
        if let Some(hosted) = self.hosted {
            return hosted;
        }
        self.hosted_run
    }

    pub fn new(idle_after: Duration) -> Self {
        Self {
            guard: GuardState::new(),
            hosted_run: false,
            hosted_stopping: false,
            #[cfg(test)]
            hosted: None,
            run: Arc::new(()),
            status_profile: None,
            report: Arc::new(Mutex::new(())),
            retry_episode: None,
            idle_after,
            last_bytes: None,
            busy: false,
            escape: Escape::Text,
            c2: false,
            osc: None,
            codex: false,
            codex_signalled: false,
            worker: None,
        }
    }

    /// The tracker of the terminal session of an `agent`, with its start-up when it is a team worker: what `start` makes
    /// and what the tests' seam makes, so that both follow one rule (only a Codex terminal reads `OSC 7501`).
    fn for_session(agent: AgentKind, worker: Option<WorkerStartup>) -> Self {
        Self {
            codex: agent == AgentKind::Codex,
            worker,
            ..Self::new(IDLE_AFTER)
        }
    }

    pub fn on_bytes(&mut self, now: Instant, bytes: &[u8]) -> Vec<Activity> {
        if bytes.is_empty() {
            return Vec::new();
        }
        self.guard.invalidate();
        self.guard.output_seq += bytes.len() as u64;
        let mut activities = Vec::new();
        // A team worker's state is hook-driven (Claude) or OSC-driven (Codex), not guessed from its output.
        if !self.busy && self.worker.is_none() && !self.osc_leads() {
            activities.push(Activity::Busy);
            self.busy = true;
        }
        self.last_bytes = Some(now);
        let mut rang = false;
        for (index, &byte) in bytes.iter().enumerate() {
            let before = activities.len();
            if self.c2 && (0x80..0xa0).contains(&byte) {
                // A C1 control is U+0080..U+009F, `C2 80..C2 9F` in UTF-8, and means the ESC sequence of the same
                // letter: U+009D is ESC ], U+009C is ESC \. A lone 0x9D or 0x9C ends some other character (ờ is
                // E1 BB 9D).
                if let Some(osc) = &mut self.osc {
                    // The C2 was read as a byte of the string; it is the start of its ST.
                    if osc.last() == Some(&0xc2) {
                        osc.pop();
                    }
                }
                self.scan(0x1b, &mut activities);
                self.scan(byte - 0x40, &mut activities);
            } else {
                rang |= self.scan(byte, &mut activities);
            }
            if let Some(Activity::Codex(state)) = activities.get(before) {
                self.guard.pending_permission = *state == CodexOsc::Blocked;
                if *state == CodexOsc::Idle && index + 1 == bytes.len() {
                    self.guard.classify_idle();
                }
            }
            self.c2 = byte == 0xc2;
        }
        if bytes.contains(&0x07) {
            activities.push(Activity::Bell);
        }
        if rang {
            activities.push(Activity::Ring);
        }
        activities
    }

    /// A Codex terminal that has sent an OSC 7501 state: those states say what it does, and the quiet of its output
    /// (`Busy`, then `Idle` two seconds later) no longer does.
    fn osc_leads(&self) -> bool {
        self.codex && self.codex_signalled
    }

    /// Moves the escape state over one byte (true: a bell that rings) and reads the `OSC 7501` strings on the way.
    /// Nothing says who printed them: any program that runs in the PTY can. A Codex terminal's state is therefore only
    /// as true as what runs in it, and a faked `done` or `idle` can make `team_wait` report that worker done, after
    /// which `sleep_if_idle` ends its process (`IDLE_SLEEP`). That reaches the one session whose PTY printed it and
    /// the team that session belongs to; no other session, token or file.
    fn scan(&mut self, byte: u8, activities: &mut Vec<Activity>) -> bool {
        let before = self.escape;
        let rings = self.escape.step(byte);
        match (before, byte) {
            // ESC ] opens a string, and a new one when it cuts another short.
            (Escape::Esc, b']') => self.osc = Some(Vec::new()),
            // BEL or ST (ESC \) closes it.
            (Escape::Osc, 0x07) | (Escape::Esc, b'\\') => {
                if let Some(string) = self.osc.take() {
                    self.codex_state(&string, activities);
                }
            }
            // An ESC inside the string: its ST follows, or the string is cut short.
            (Escape::Osc, 0x1b) => {}
            (Escape::Osc, 0x18 | 0x1a) => self.osc = None,
            (Escape::Osc, _) => self.keep(byte),
            // Anything after an ESC but those cuts the string short; outside a string none is open.
            _ => self.osc = None,
        }
        rings
    }

    fn keep(&mut self, byte: u8) {
        let Some(string) = self.osc.as_mut() else {
            return;
        };
        let at = string.len();
        if at < OSC_7501_LIMIT && (at >= OSC_7501.len() || OSC_7501[at] == byte) {
            string.push(byte);
        } else {
            self.osc = None;
        }
    }

    fn codex_state(&mut self, string: &[u8], activities: &mut Vec<Activity>) {
        let Some(payload) = string
            .strip_prefix(OSC_7501)
            .and_then(|payload| std::str::from_utf8(payload).ok())
        else {
            return;
        };
        let Some(state) = parse_osc7501(payload) else {
            return;
        };
        self.codex_signalled = true;
        activities.push(Activity::Codex(state));
    }

    pub fn tick(&mut self, now: Instant) -> Option<Activity> {
        if !self.osc_leads()
            && self.busy
            && self
                .last_bytes
                .is_some_and(|last| now.saturating_duration_since(last) >= self.idle_after)
        {
            self.busy = false;
            Some(Activity::Idle)
        } else {
            None
        }
    }
}

/// M27-T06c: the session's model and effort, spelled as each CLI takes them, for a local and a remote terminal alike.
/// Ultracode runs as xhigh (as the chat does, agents/claude.rs), and an effort without a model is left out (the reference
/// app's launch rule). The words become CLI options, and shell words on a remote host, so a model that could read as an
/// option or holds anything but `A-Za-z0-9._:/[]@+-` is dropped with its effort, and an effort that is not all a-z is
/// dropped.
fn model_words(agent: AgentKind, model: Option<&str>, effort: Option<&str>) -> Vec<String> {
    let Some(model) = model.filter(|m| {
        !m.is_empty()
            && !m.starts_with('-')
            && m.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._:/[]@+-".contains(c))
    }) else {
        return vec![];
    };
    let effort = effort
        .map(|e| {
            if e == crate::agents::ULTRACODE {
                "xhigh"
            } else {
                e
            }
        })
        .filter(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_lowercase()));
    match agent {
        AgentKind::Claude => [
            vec!["--model".into(), model.into()],
            effort.map_or(vec![], |e| vec!["--effort".into(), e.into()]),
        ]
        .concat(),
        AgentKind::Codex => [
            vec!["-m".into(), model.into()],
            effort.map_or(vec![], |e| {
                vec!["-c".into(), format!("model_reasoning_effort={e}")]
            }),
        ]
        .concat(),
        AgentKind::Blank => vec![],
    }
}

/// The conversation a local Claude terminal starts with (S-AC-16): its own, resumed, or a new one under the id Termplex
/// chose, so that a later start can resume it. A Codex terminal takes only `Resume`, with the thread its restart on the
/// choice recorded (`codex resume <thread>`): Codex chooses its own ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeConversation<'a> {
    Resume(&'a str),
    New(&'a str),
}

pub fn terminal_command(
    agent: AgentKind,
    conversation: Option<ClaudeConversation<'_>>,
    model: Option<&str>,
    effort: Option<&str>,
    team: Option<&TerminalTeamArgs>,
    which: impl Fn(&str) -> bool,
) -> (String, Vec<String>) {
    // the model's words first, then the resume words (as on a remote host)
    let mut args = model_words(agent, model, effort);
    let program = match agent {
        AgentKind::Claude => {
            args.extend(conversation.into_iter().flat_map(|c| match c {
                ClaudeConversation::Resume(id) => ["--resume".to_owned(), id.to_owned()],
                ClaudeConversation::New(id) => ["--session-id".to_owned(), id.to_owned()],
            }));
            "claude".into()
        }
        AgentKind::Codex => {
            // its options before the `resume` subcommand, as on a remote host
            if let Some(ClaudeConversation::Resume(id)) = conversation {
                args.extend(["resume".to_owned(), id.to_owned()]);
            }
            "codex".into()
        }
        AgentKind::Blank => super::hooks::spawn::shell(which),
    };
    if let Some(team) = team {
        args.extend(team.args.clone());
    }
    (program, args)
}

/// The PTY key of a terminal tab's shell (M27-T01). No session id starts with it.
pub fn tab_key(tab_id: &str) -> String {
    format!("tab:{tab_id}")
}

pub fn terminal_key(session: &Session) -> String {
    match session.mode {
        SessionMode::Terminal => session.id.clone(),
        SessionMode::Chat => format!("{}:shell", session.id),
    }
}

/// Where a view's keys go (S-RS-3): learnt when the view attaches, so a key reads no database.
struct InputRoute {
    key: String,
    /// The hosts its writes need permits of: the session's own and, for a worker, its lead's (S-UB-8).
    hosts: Vec<String>,
}

pub struct TerminalRuntime {
    identities: OnceLock<Arc<crate::hosts::ssh_identity::AgentLeases>>,
    retries: Mutex<HashMap<String, Retry>>,
    pty: Arc<PtyManager>,
    settings: Arc<SettingsService>,
    accounts: OnceLock<Arc<AccountService>>,
    team: OnceLock<Weak<TeamService>>,
    team_timing: Mutex<TeamTerminalTiming>,
    // SessionService owns the router and this runtime. A weak back-reference
    // avoids keeping that entire cycle (and its PTYs) alive after Core is dropped.
    reporter: OnceLock<Weak<dyn RuntimeReporter>>,
    trackers: Trackers,
    operations: Mutex<HashMap<String, Weak<Mutex<()>>>>,
    local_stop: Mutex<()>,
    exited: Condvar,
    weak_self: Weak<TerminalRuntime>,
    remote_runs: Mutex<HashMap<String, (HostKind, Session)>>,
    quick: Mutex<HashMap<String, String>>,
    /// By session id: set by `attach`, removed by `forget`; by `tab_key` for a terminal tab's view: set by `attach_tab`.
    routes: Mutex<HashMap<String, InputRoute>>,
    /// The terminal tabs' shells this run started (M27-T01), by `tab_key`: the session whose folder each runs in, so that
    /// the session's deletion ends them. Set by `attach_tab`, removed when the shell is ended.
    tab_shells: Mutex<HashMap<String, String>>,
    shutting_down: std::sync::atomic::AtomicBool,
    /// Test seam: runs when a `remote_context` lookup returns (the wait a SQLite lock can add).
    #[cfg(test)]
    lookup_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Test seam: runs in the attach-exit callback right after it read `auto_reconnect`.
    #[cfg(test)]
    after_reconnect_read: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Test seam: seconds added to the clock the retry episode checks read.
    #[cfg(test)]
    clock_skew_s: std::sync::atomic::AtomicU64,
}

impl TerminalRuntime {
    fn session_hooks(&self, id: &str, run: Arc<()>, team_session: bool) -> PtyHooks {
        let bytes_runtime = self.weak_self.clone();
        let exit_runtime = self.weak_self.clone();
        let bytes_id = id.to_owned();
        let exit_id = id.to_owned();
        let bytes_run = run.clone();
        PtyHooks {
            on_bytes: Box::new(move |bytes| {
                if let Some(runtime) = bytes_runtime.upgrade() {
                    runtime.output(&bytes_id, &bytes_run, bytes);
                }
            }),
            on_exit: Box::new(move |code| {
                if let Some(runtime) = exit_runtime.upgrade() {
                    runtime.process_exited(&exit_id, &run, team_session, code);
                }
            }),
        }
    }

    pub fn reattach_hosted(
        &self,
        key: &str,
        session: &Session,
    ) -> Result<crate::host_client::HostedRecovery> {
        use crate::host_client::HostedRecovery;
        if session.host_id != "local" || key != terminal_key(session) {
            return Ok(HostedRecovery::Unavailable);
        }
        let operation = self.operation(key);
        let _held = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = if self.pty.is_alive(key) {
            return Ok(if self.pty.is_hosted(key) {
                HostedRecovery::Attached
            } else {
                HostedRecovery::Unavailable
            });
        } else if session.mode == SessionMode::Terminal {
            let tracker = ActivityTracker::for_session(session.agent, None);
            let run = tracker.run.clone();
            self.trackers
                .lock()
                .unwrap()
                .insert(key.to_owned(), tracker);
            let outcome = self.pty.adopt_hosted(
                key,
                self.session_hooks(key, run.clone(), session.team.is_some()),
            );
            if !matches!(&outcome, Ok(HostedRecovery::Attached)) {
                let mut trackers = self.trackers.lock().unwrap();
                if trackers
                    .get(key)
                    .is_some_and(|tracker| Arc::ptr_eq(&tracker.run, &run))
                {
                    trackers.remove(key);
                }
            }
            outcome?
        } else {
            self.pty.adopt_hosted(key, PtyHooks::none())?
        };
        if outcome == HostedRecovery::Attached {
            self.route_hosted_session(key, session);
        }
        Ok(outcome)
    }

    pub(crate) fn route_hosted_session(&self, key: &str, session: &Session) {
        self.routes.lock().unwrap().insert(
            session.id.clone(),
            InputRoute {
                key: key.to_owned(),
                hosts: vec![session.host_id.clone()],
            },
        );
    }

    fn tab_hooks(tab_id: &str, sink: std::sync::Weak<dyn EventSink>) -> PtyHooks {
        let tab_id = tab_id.to_owned();
        PtyHooks {
            on_exit: Box::new(move |code| {
                if let Some(sink) = sink.upgrade() {
                    sink.emit(CoreEvent::TermEnded { tab_id, code });
                }
            }),
            ..PtyHooks::none()
        }
    }

    pub(crate) fn reattach_hosted_tab(
        &self,
        tab_id: &str,
        session: &Session,
        sink: std::sync::Weak<dyn EventSink>,
    ) -> Result<crate::host_client::HostedRecovery> {
        if session.host_id != "local" {
            return Ok(crate::host_client::HostedRecovery::Unavailable);
        }
        let key = tab_key(tab_id);
        self.route_tab(&key, session);
        let outcome = self.pty.adopt_hosted(&key, Self::tab_hooks(tab_id, sink))?;
        Ok(outcome)
    }

    fn route_tab(&self, key: &str, session: &Session) {
        self.tab_shells
            .lock()
            .unwrap()
            .insert(key.to_owned(), session.id.clone());
        self.routes.lock().unwrap().insert(
            key.to_owned(),
            InputRoute {
                key: key.to_owned(),
                hosts: vec![session.host_id.clone()],
            },
        );
    }

    pub(crate) fn set_identities(&self, identities: Arc<crate::hosts::ssh_identity::AgentLeases>) {
        let _ = self.identities.set(identities);
    }

    pub fn new(pty: Arc<PtyManager>, settings: Arc<SettingsService>) -> Arc<TerminalRuntime> {
        let runtime = Arc::new_cyclic(|weak| Self {
            identities: OnceLock::new(),
            retries: Mutex::new(HashMap::new()),
            pty,
            settings,
            accounts: OnceLock::new(),
            team: OnceLock::new(),
            team_timing: Mutex::new(TeamTerminalTiming::default()),
            reporter: OnceLock::new(),
            remote_runs: Mutex::new(HashMap::new()),
            quick: Mutex::new(HashMap::new()),
            routes: Mutex::new(HashMap::new()),
            tab_shells: Mutex::new(HashMap::new()),
            shutting_down: std::sync::atomic::AtomicBool::new(false),
            #[cfg(test)]
            lookup_hook: Mutex::new(None),
            #[cfg(test)]
            after_reconnect_read: Mutex::new(None),
            #[cfg(test)]
            clock_skew_s: std::sync::atomic::AtomicU64::new(0),
            trackers: Trackers::default(),
            operations: Mutex::new(HashMap::new()),
            local_stop: Mutex::new(()),
            exited: Condvar::new(),
            weak_self: weak.clone(),
        });
        let weak = Arc::downgrade(&runtime);
        runtime.settings.register_reconnect(weak.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(runtime) = weak.upgrade() else { break };
            runtime.retry_tick(Instant::now());
            let ids: Vec<String> = runtime.trackers.lock().unwrap().keys().cloned().collect();
            for id in ids {
                if !runtime.pty.is_alive(&id) {
                    continue;
                }
                let ready = runtime
                    .team()
                    .is_some_and(|team| crate::team::hooks::is_ready(&team, &id));
                runtime.tick_worker(&id, ready, |guard, text, gate| {
                    runtime.pty.write_gated(guard, text, gate)
                });
                let mut trackers = runtime.trackers.lock().unwrap();
                let activities = trackers
                    .get_mut(&id)
                    .and_then(|tracker| {
                        tracker
                            .tick(Instant::now())
                            .filter(|_| tracker.worker.is_none())
                    })
                    .into_iter()
                    .collect();
                runtime.send_after(
                    trackers,
                    &id,
                    Reports {
                        activities,
                        delivered: false,
                    },
                );
            }
        });
        runtime
    }

    /// The clock of the retry episode checks: an atomic read, never a wait.
    fn now(&self) -> Instant {
        #[cfg(test)]
        let skew =
            Duration::from_secs(self.clock_skew_s.load(std::sync::atomic::Ordering::Acquire));
        #[cfg(not(test))]
        let skew = Duration::ZERO;
        Instant::now() + skew
    }

    pub fn set_reporter(&self, r: Arc<dyn RuntimeReporter>) {
        let _ = self.reporter.set(Arc::downgrade(&r));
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

    fn retry_tick(&self, now: Instant) {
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

    fn retry_one_with(&self, id: &str, token: &Arc<RetryToken>, transport: &impl RetryTransport) {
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

    pub fn set_accounts(&self, a: Arc<AccountService>) {
        let _ = self.accounts.set(a);
    }

    /// The environment of a shell this computer runs: a terminal tab's, a chat session's, a Blank terminal session's
    /// (S-AC-2, `shell_wrappers::shell_env`). Nothing for a runtime made without the accounts and their shell folder.
    fn shell_env(&self, settings: &crate::model::Settings) -> Result<Vec<(String, String)>> {
        match self.accounts.get() {
            Some(accounts) => match accounts.shell_root() {
                Some(root) => crate::shell_wrappers::shell_env(settings, accounts, root),
                None => Ok(Vec::new()),
            },
            None => Ok(Vec::new()),
        }
    }

    pub(crate) fn set_team(&self, team: Weak<TeamService>) {
        let _ = self.team.set(team);
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_team_timing(&self, timing: TeamTerminalTiming) {
        *self.team_timing.lock().unwrap() = timing;
    }

    fn team(&self) -> Option<Arc<TeamService>> {
        self.team.get().and_then(Weak::upgrade)
    }

    fn pty_alive(&self, id: &str) -> bool {
        // Test seams make worker trackers with no PTY at all: those count as running.
        #[cfg(test)]
        if !self.pty.has(id) {
            return true;
        }
        self.pty.is_alive(id)
    }

    pub(crate) fn queue_team_task(
        &self,
        id: &str,
        task: &str,
        queue_id: Option<(&str, &str)>,
    ) -> Result<()> {
        validate_team_task(task)?;
        let mut trackers = self.trackers.lock().unwrap();
        // A PTY that ended keeps its tracker until its exit callback runs: it takes no task either.
        let startup = trackers
            .get_mut(id)
            .filter(|_| self.pty_alive(id))
            .and_then(|t| t.worker.as_mut())
            .ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::TerminalWorkerNotRunning,
                    "terminal worker is not running",
                )
            })?;
        // A task whose hand-off is under way (waiting, pasted, or not yet acknowledged) keeps the worker.
        if startup.task.is_some() || startup.pasted.is_some() || startup.queue_id.is_some() {
            return Err(CoreError::coded(
                ErrorCode::SessionBusy,
                "terminal worker is busy with a task",
            ));
        }
        startup.task = Some(task.into());
        startup.queue_id = queue_id.map(|(id, owner)| (id.into(), owner.into()));
        startup.claim_team = self.team.get().cloned().unwrap_or_default();
        startup.submitted = None;
        startup.taken = false;
        startup.ended = None;
        Ok(())
    }

    /// The team service wrote the last words Codex's `notify` brought: a worker whose turn ended before them waits for
    /// them no more, and is reported (done) now. Nothing happens to any other session.
    pub(crate) fn notified(&self, id: &str) {
        let mut trackers = self.trackers.lock().unwrap();
        if let Some(tracker) = trackers.get_mut(id) {
            // After this session's reports on their way (S-RS-10).
            let report = tracker.report.clone();
            let _in_order = report.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(worker) = tracker.worker.as_mut() {
                self.release_end(id, worker);
            }
        }
    }

    /// Reports the end of a Codex worker's turn that was held back for its last words (`process_codex`).
    fn release_end(&self, id: &str, worker: &mut WorkerStartup) {
        if let Some((_, state)) = worker.ended.take() {
            worker.taken = false;
            self.report_activity(id, Activity::Codex(state));
        }
    }

    /// One look of the tick thread at a worker's tracker. The tracker lock is let go while the PTY is written: its reader
    /// needs the lock for every read, and a reader that waits lets ConPTY stop taking input (a write that never ends).
    fn tick_worker(
        &self,
        id: &str,
        ready: bool,
        mut write: impl FnMut(Delivery, &str, &mut dyn FnMut() -> Result<()>) -> Result<()>,
    ) {
        let (run, team, mut step, guard) = {
            let mut trackers = self.trackers.lock().unwrap();
            let Some(tracker) = trackers.get_mut(id) else {
                return;
            };
            let Some((team, step)) = self.plan_worker(id, tracker, ready) else {
                return;
            };
            (
                tracker.run.clone(),
                team,
                step,
                Delivery::capture(&self.trackers, id, &tracker.guard),
            )
        };
        let written = self.write_worker(&team, id, &mut step, |text, gate| {
            write(guard.clone(), text, gate)
        });
        let mut trackers = self.trackers.lock().unwrap();
        // A tracker that ended (or a new run) meanwhile: its claim was released when it was dropped (an Enter that went
        // out was acknowledged in `write_worker` all the same).
        if let Some(tracker) = trackers
            .get_mut(id)
            .filter(|tracker| Arc::ptr_eq(&tracker.run, &run))
        {
            // What it reports goes after this session's reports on their way (S-RS-10).
            let report = tracker.report.clone();
            let _in_order = report.lock().unwrap_or_else(PoisonError::into_inner);
            self.settle_worker(&team, id, tracker, &step, written);
        }
    }

    #[cfg(test)]
    fn advance_worker(&self, id: &str, tracker: &mut ActivityTracker) {
        let ready = self
            .team()
            .is_some_and(|team| crate::team::hooks::is_ready(&team, id));
        self.advance_worker_with(id, tracker, ready, |guard, text, gate| {
            self.pty.write_gated(guard, text, gate)
        });
    }

    /// [`Self::tick_worker`] on a tracker the caller holds (tests with a tracker of their own).
    #[cfg(test)]
    fn advance_worker_with(
        &self,
        id: &str,
        tracker: &mut ActivityTracker,
        ready: bool,
        mut write: impl FnMut(Delivery, &str, &mut dyn FnMut() -> Result<()>) -> Result<()>,
    ) {
        if let Some((team, mut step)) = self.plan_worker(id, tracker, ready) {
            let guard = Delivery::capture(&self.trackers, id, &tracker.guard);
            let written = self.write_worker(&team, id, &mut step, |text, gate| {
                write(guard.clone(), text, gate)
            });
            self.settle_worker(&team, id, tracker, &step, written);
        }
    }

    /// Under the tracker lock: what the worker's startup writes now. Its state moves on as if the writes succeed;
    /// [`Self::settle_worker`] takes that back for a write that fails. The time of a task's Enter is kept out of the
    /// tracker until the Enter went out: a `working` read meanwhile is not the task taken up (`process_codex`).
    fn plan_worker(
        &self,
        id: &str,
        tracker: &mut ActivityTracker,
        ready: bool,
    ) -> Option<(Arc<TeamService>, WorkerStep)> {
        let startup = tracker.worker.as_mut()?;
        let team = self.team()?;
        let hosts = startup.hosts.clone();
        if ready && !startup.ready && startup.warned {
            if let Some(reporter) = self.reporter() {
                reporter.report(id, StateInput::UserStopped);
            }
        }
        let mut writes = Vec::new();
        let previous_task = startup.task.clone();
        let previous_paste = startup.pasted;
        let previous_retry = startup.retried;
        let before = startup.submitted;
        let warned = startup.warned;
        let mut permits = std::mem::take(&mut startup.delivery_permits);
        let mut refused = false;
        let advanced = startup.advance(Instant::now(), ready, |text| {
            // S-UB-8: the permit is taken right before the task's first byte, never while the worker waits to be ready.
            if text.starts_with("\x1b[200~") && permits.is_empty() {
                match crate::hosts::maintenance::permits_for_hosts(
                    hosts.iter().map(String::as_str),
                    &[],
                ) {
                    Ok(admitted) => permits = admitted,
                    Err(error) => {
                        refused = true;
                        return Err(error);
                    }
                }
            }
            writes.push(text.to_owned());
            Ok(())
        });
        startup.delivery_permits = permits;
        if refused {
            // Held: nothing is written, the task waits for the release, and this look said nothing.
            startup.warned = warned;
            return None;
        }
        let enter_at = if startup.submitted == before {
            None
        } else {
            startup.submitted.take()
        };
        let claim = startup.queue_id.clone();
        Some((
            team,
            WorkerStep {
                previous_task,
                previous_paste,
                previous_retry,
                claim,
                writes,
                advanced,
                enter_at,
                _permits: startup.delivery_permits.clone(),
            },
        ))
    }

    /// With no lock held: the writes, each behind its gate. At most once (CEO ruling 22/11): the paste's gate marks the
    /// hand-off (one conditional update), since the first byte of the task may reach the agent from there on; a paste
    /// that put no byte in the terminal takes the mark back; a task's Enter that went out acknowledges it at once.
    /// Also says whether the task's Enter went out.
    fn write_worker(
        &self,
        team: &TeamService,
        id: &str,
        step: &mut WorkerStep,
        mut write: impl FnMut(&str, &mut dyn FnMut() -> Result<()>) -> Result<()>,
    ) -> (Result<bool>, bool) {
        let mut entered = false;
        let advanced = std::mem::replace(&mut step.advanced, Ok(false));
        let result = advanced.and_then(|warn| {
            self.write_steps(team, id, step, &mut write, &mut entered)
                .map(|()| warn)
        });
        (result, entered)
    }

    fn write_steps(
        &self,
        team: &TeamService,
        id: &str,
        step: &WorkerStep,
        write: &mut impl FnMut(&str, &mut dyn FnMut() -> Result<()>) -> Result<()>,
        entered: &mut bool,
    ) -> Result<()> {
        for text in &step.writes {
            let enter = text == "\r" && step.enter_at.is_some();
            let Some((queue_id, owner)) = &step.claim else {
                write(text, &mut || Ok(()))?;
                *entered |= enter;
                continue;
            };
            let mut marked = false;
            let result = write(text, &mut || {
                if text.starts_with("\x1b[200~") {
                    team.terminal_handoff(queue_id, owner, id)?;
                    marked = true;
                } else if text == "\r" {
                    team.terminal_enter(queue_id, owner)?;
                }
                Ok(())
            });
            if marked
                && result.as_ref().is_err_and(|e| {
                    crate::agents::is_unsent(e) || e.code() == ErrorCode::InputRefusedPrompt
                })
            {
                team.terminal_unsent(queue_id);
            }
            result?;
            if enter {
                *entered = true;
                team.acknowledge_worker(queue_id);
            }
        }
        Ok(())
    }

    /// Under the tracker lock again: what the writes came to.
    fn settle_worker(
        &self,
        team: &TeamService,
        id: &str,
        tracker: &mut ActivityTracker,
        step: &WorkerStep,
        (result, entered): (Result<bool>, bool),
    ) {
        let Some(startup) = tracker.worker.as_mut() else {
            return;
        };
        // The task's Enter went out (and was acknowledged): from now on the agent's `working` takes the task up.
        if entered {
            startup.submitted = step.enter_at;
            if startup.queue_id == step.claim {
                startup.queue_id = None;
            }
        }
        match result {
            // Claude's dialog is the folder's trust; whatever Codex shows (its trust prompt, an update, a panel) is the user's
            Ok(true) if startup.agent == AgentKind::Codex => team.terminal_open_terminal(id),
            Ok(true) => team.terminal_trust_wait(id),
            Ok(false) => {}
            Err(error) if error.code() == ErrorCode::InputRefusedPrompt => {
                // Planning moved the task forward, but the writer proved no bytes went out.
                if step.previous_task.is_some() {
                    startup.task.clone_from(&step.previous_task);
                    startup.delivery_permits.clear();
                }
                startup.pasted = step.previous_paste;
                startup.retried = step.previous_retry;
            }
            Err(_) => {
                startup.task = None;
                startup.pasted = None;
                startup.submitted = None;
                if let Some(reporter) = self.reporter() {
                    reporter.report(
                        id,
                        StateInput::Agent(&AgentEvent::Error {
                            message: "terminal task delivery failed".into(),
                        }),
                    );
                }
                let _ = self.pty.kill(id);
                team.terminal_delivered(id);
                startup.delivery_permits.clear();
            }
        }
        // The task counts as taken up when Claude's UserPromptSubmit hook arrives or, for Codex, at its first `working`
        // state after the CR (`process_codex`); a CLI that sends neither is let go at the cap, and what it says after
        // that is its turn.
        if startup
            .submitted
            .is_some_and(|submitted| submitted.elapsed() >= startup.timing.submit_cap)
        {
            // No proof of anything at the cap, so nothing is acknowledged here (the Enter's write was, CEO ruling
            // 22/11); the permit goes.
            startup.submitted = None;
            startup.taken = true;
            startup.delivery_permits.clear();
            team.terminal_delivered(id);
        }
        // ponytail: Codex's `done`/`idle` and its `notify` reach the app on two paths and their order was not measured
        // (T27 does): a turn that ended waits for its last words this long, then the worker counts as done without them.
        if startup
            .ended
            .is_some_and(|(since, _)| since.elapsed() >= startup.timing.notify_wait)
        {
            self.release_end(id, startup);
        }
        if startup.task.is_none() && startup.pasted.is_none() && startup.submitted.is_none() {
            startup.delivery_permits.clear();
        }
    }

    pub(crate) fn acknowledge_team_task(&self, id: &str) {
        {
            let mut trackers = self.trackers.lock().unwrap();
            let Some(worker) = trackers.get_mut(id).and_then(|t| t.worker.as_mut()) else {
                return;
            };
            if worker.submitted.take().is_none() {
                return;
            }
            worker.taken = true;
            worker.delivery_permits.clear();
        }
        if let Some(team) = self.team() {
            team.terminal_delivered(id);
        }
    }

    #[cfg(test)]
    pub(crate) fn test_submit_worker(&self, id: &str) {
        // Exercise the real post-write path without a live CLI or Windows ACL setup.
        let now = Instant::now();
        let mut startup = WorkerStartup::new(
            AgentKind::Claude,
            now,
            TeamTerminalTiming {
                paste_gap: Duration::ZERO,
                ..*self.team_timing.lock().unwrap()
            },
        );
        startup.task = Some("work".into());
        let mut writes = Vec::new();
        for _ in 0..2 {
            startup
                .advance(now, true, |text| {
                    writes.push(text.to_owned());
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(writes, ["\x1b[200~Task: work\x1b[201~", "\r"]);
        let mut tracker = ActivityTracker::new(IDLE_AFTER);
        tracker.worker = Some(startup);
        self.advance_worker(id, &mut tracker);
    }

    fn reporter(&self) -> Option<Arc<dyn RuntimeReporter>> {
        self.reporter.get().and_then(Weak::upgrade)
    }

    /// The reader thread's read of a session's PTY (`run`, the PTY's run): decided under `trackers`, reported once it is
    /// let go (S-RS-10). The on_bytes hooks and the test seam come here.
    fn output(&self, id: &str, run: &Arc<()>, bytes: &[u8]) {
        let mut trackers = self.trackers.lock().unwrap();
        let Some(tracker) = trackers
            .get_mut(id)
            .filter(|tracker| Arc::ptr_eq(&tracker.run, run))
        else {
            return;
        };
        if let Some(seq) = self.pty.output_seq(id) {
            tracker.hosted_run = true;
            tracker.guard.output_seq = seq.saturating_sub(bytes.len() as u64);
            if bytes.is_empty() {
                tracker.guard.invalidate();
                tracker.escape = Escape::Text;
                tracker.c2 = false;
                tracker.osc = None;
                tracker.last_bytes = None;
                return;
            }
        }
        let reports = self.on_output(tracker, bytes);
        self.send_after(trackers, id, reports);
    }

    /// Sends `reports` of `id` once `trackers` is let go, in the order they were decided (S-RS-10): the tracker's `report`
    /// is taken before `trackers` goes and held while they are sent, so a report that waits for the database holds up
    /// this session's next reports only.
    // ponytail: a second report decided while this session's last one still waits for the database waits for it holding
    // `trackers` (the tick's Idle 2 s into such a wait); T02b bounds the long waits, a per-session outbox if they remain.
    fn send_after(
        &self,
        trackers: MutexGuard<'_, HashMap<String, ActivityTracker>>,
        id: &str,
        reports: Reports,
    ) {
        if reports.activities.is_empty() && !reports.delivered {
            return;
        }
        let Some(report) = trackers.get(id).map(|tracker| tracker.report.clone()) else {
            return;
        };
        let _in_order = report.lock().unwrap_or_else(PoisonError::into_inner);
        drop(trackers);
        self.send_reports(id, reports);
    }

    /// What a read or a tick decided (`send_after`). The state goes first: a worker that stops being guarded must already
    /// read as working.
    fn send_reports(&self, id: &str, reports: Reports) {
        for activity in reports.activities {
            self.report_activity(id, activity);
        }
        if reports.delivered {
            if let Some(team) = self.team() {
                team.terminal_delivered(id);
            }
        }
    }

    /// What the output of a session's PTY does, as the reader thread sees it: decided only, sent by `send_after`.
    fn on_output(&self, tracker: &mut ActivityTracker, bytes: &[u8]) -> Reports {
        if let Some(startup) = tracker.worker.as_mut() {
            startup.output(Instant::now(), bytes);
        }
        let activities = tracker.on_bytes(Instant::now(), bytes);
        // A read can hold hundreds of `OSC 7501` states (8 KB of them is about 420), and each report is a database read
        // and write: of the states of a read the last is what the terminal says now, and that one is reported
        // (`process_codex`), with whether a `working` and whether a `blocked` came among them.
        let last = activities
            .iter()
            .rposition(|activity| matches!(activity, Activity::Codex(_)));
        let among = |wanted: CodexOsc| {
            activities
                .iter()
                .any(|activity| matches!(activity, Activity::Codex(state) if *state == wanted))
        };
        let (worked, blocked) = (among(CodexOsc::Working), among(CodexOsc::Blocked));
        let mut reports = Reports::default();
        for (at, activity) in activities.into_iter().enumerate() {
            match activity {
                Activity::Codex(state) if Some(at) == last => {
                    Self::process_codex(tracker, state, worked, blocked, &mut reports)
                }
                Activity::Codex(_) => {}
                activity => reports.activities.push(activity),
            }
        }
        reports
    }

    /// What the `OSC 7501` states of one read did: `state` is the last of them, `worked` and `blocked` whether one of them
    /// was `working` or `blocked`. They count for a Codex terminal only: a shell or Claude may print those bytes, and they
    /// say nothing there.
    fn process_codex(
        tracker: &mut ActivityTracker,
        state: CodexOsc,
        worked: bool,
        blocked: bool,
        reports: &mut Reports,
    ) {
        if !tracker.codex {
            return;
        }
        let mut report = Some(state);
        let mut took_up = false;
        if let Some(worker) = tracker.worker.as_mut() {
            worker.codex_state(state, worked, blocked);
            // Codex's first `working` after the task's CR is it taking the task up, as UserPromptSubmit is for Claude.
            // An earlier `working` (its start-up) or any `idle` is not: T24's cap stays the fallback.
            took_up = worked && worker.submitted.take().is_some();
            worker.taken |= took_up;
            if worker.taken && matches!(state, CodexOsc::Done | CodexOsc::Idle) {
                // The turn ended, but its last words come with `notify`, which may be behind: the worker is not done
                // before they are in (`notified`) or before the fallback (`advance_worker`), as Claude's Stop hook writes
                // the words first and the state after. A `working` that came with the end is still reported.
                worker.ended.get_or_insert((Instant::now(), state));
                report = worked.then_some(CodexOsc::Working);
            } else {
                worker.ended = None;
            }
        }
        // The state goes first: a worker that stops being guarded must already read as working (`send_reports`).
        if let Some(state) = report {
            reports.activities.push(Activity::Codex(state));
        }
        if took_up {
            // Taken up: the delivery permit goes (the Enter's write was the acknowledgement).
            if let Some(worker) = tracker.worker.as_mut() {
                worker.delivery_permits.clear();
            }
            reports.delivered = true;
        }
    }

    /// Test seam: the tracker of a terminal worker of `agent`, made the way `start` makes it, ready for its task, whose CR
    /// went out (`cr_sent`) or not.
    #[cfg(test)]
    pub(crate) fn test_terminal_worker(&self, id: &str, agent: AgentKind, cr_sent: bool) {
        let now = Instant::now();
        let mut worker = WorkerStartup::new(agent, now, *self.team_timing.lock().unwrap());
        worker.ready = true;
        worker.submitted = cr_sent.then_some(now);
        let tracker = ActivityTracker::for_session(agent, Some(worker));
        self.trackers.lock().unwrap().insert(id.into(), tracker);
    }

    /// Test seam: the hosts a worker's hand-off needs permits of (`start` reads them once).
    #[cfg(test)]
    pub(crate) fn test_set_worker_hosts(&self, id: &str, hosts: Vec<String>) {
        if let Some(worker) = self
            .trackers
            .lock()
            .unwrap()
            .get_mut(id)
            .and_then(|tracker| tracker.worker.as_mut())
        {
            worker.hosts = hosts;
        }
    }

    /// Test seam: the tracker of a terminal worker of `agent` the way `start` makes it, a moment after the start: not ready,
    /// no task, nothing said yet.
    #[cfg(test)]
    pub(crate) fn test_starting_worker(&self, id: &str, agent: AgentKind) {
        let worker = WorkerStartup::new(agent, Instant::now(), *self.team_timing.lock().unwrap());
        let tracker = ActivityTracker::for_session(agent, Some(worker));
        self.trackers.lock().unwrap().insert(id.into(), tracker);
    }

    /// Test seam: one look of the tick thread at a tracker `test_terminal_worker` made (it skips the live-PTY check).
    #[cfg(test)]
    pub(crate) fn test_tick(&self, id: &str) {
        let ready = self
            .team()
            .is_some_and(|team| crate::team::hooks::is_ready(&team, id));
        self.tick_worker(id, ready, |guard, text, gate| {
            self.pty.write_gated(guard, text, gate)
        });
    }

    #[cfg(test)]
    pub(crate) fn test_write_worker(&self, id: &str, succeeds: bool) -> Vec<String> {
        let mut writes = Vec::new();
        self.test_advance_worker(id, |text, gate| {
            gate()?;
            if !succeeds {
                return Err(CoreError::Process("pretend PTY closed".into()));
            }
            writes.push(text.to_owned());
            Ok(())
        });
        writes
    }

    /// Test seam: one look of the tick thread at a ready tracker (no gap between the paste and the Enter), whose PTY writer
    /// is `write`: it runs the gate it is given, then writes, as the PTY's writer does.
    #[cfg(test)]
    pub(crate) fn test_advance_worker(
        &self,
        id: &str,
        write: impl FnMut(&str, &mut dyn FnMut() -> Result<()>) -> Result<()>,
    ) {
        self.trackers
            .lock()
            .unwrap()
            .get_mut(id)
            .unwrap()
            .worker
            .as_mut()
            .unwrap()
            .timing
            .paste_gap = Duration::ZERO;
        let mut write = write;
        self.tick_worker(id, true, |_, text, gate| write(text, gate));
    }

    #[cfg(test)]
    pub(crate) fn test_worker_exit(&self, id: &str) {
        let run = self.trackers.lock().unwrap()[id].run.clone();
        self.process_exited(id, &run, true, Some(0));
        assert!(!self.trackers.lock().unwrap().contains_key(id));
    }

    /// Test seam: PTY output for a tracker `test_terminal_worker` made, by the path of the reader thread.
    #[cfg(test)]
    pub(crate) fn test_output(&self, id: &str, bytes: &[u8]) {
        let run = self.trackers.lock().unwrap()[id].run.clone();
        self.output(id, &run, bytes);
    }

    fn process_exited(&self, id: &str, run: &Arc<()>, team_session: bool, code: Option<i32>) {
        if !self
            .trackers
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|t| Arc::ptr_eq(&t.run, run))
        {
            return;
        }
        let remote = self.remote_runs.lock().unwrap().get(id).cloned();
        let hosted_lost = self.pty.is_hosted(id) && !self.pty.exit_verified(id);
        let remote_state = remote
            .as_ref()
            .map(|(kind, session)| {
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
            .or(hosted_lost.then_some(SessionState::Disconnected));
        let mut trackers = self.trackers.lock().unwrap();
        if !trackers
            .get(id)
            .is_some_and(|tracker| Arc::ptr_eq(&tracker.run, run))
        {
            return;
        }
        let Some(tracker) = trackers.remove(id) else {
            return;
        };
        let report = tracker.report.clone();
        let episode = tracker.retry_episode.clone();
        let hosted_stopping = tracker.hosted_stopping;
        let status_profile = tracker.status_profile.clone();
        drop(tracker);
        // The exit is reported after this run's reports on their way (S-RS-10).
        let in_order = report.lock().unwrap_or_else(PoisonError::into_inner);
        self.remote_runs.lock().unwrap().remove(id);
        if let Some(profile) = status_profile {
            if let Some(team) = self.team() {
                team.terminal_status_exited(id, &profile);
            }
        }
        if team_session && !hosted_lost {
            if let Some(team) = self.team() {
                team.terminal_exited(id);
            }
        }
        // S-NT-2: a local process that a normal quit killed is no failure. It reports nothing (no exit row, no state), and
        // restart recovery makes the session Exited at the next start, as after a crash.
        if let Some(r) = self.reporter() {
            if let Some(state) = remote_state {
                r.remote_ended(id, state);
            } else if !self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                if hosted_stopping {
                    r.report(id, StateInput::Slept);
                }
                r.exited(id, code);
            }
        }
        self.exited.notify_all();
        drop(in_order);
        drop(trackers);
        if remote_state == Some(SessionState::Exited) {
            if let Some(leases) = self.identities.get() {
                leases.end(id);
            }
        }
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
            remote
                .as_ref()
                .is_some_and(|(kind, _)| transport_dropped(*kind, code))
                && remote_state == Some(SessionState::Disconnected),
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

    fn operation(&self, id: &str) -> Arc<Mutex<()>> {
        let mut operations = self
            .operations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        operations.retain(|_, operation| operation.strong_count() > 0);
        if let Some(operation) = operations.get(id).and_then(Weak::upgrade) {
            return operation;
        }
        let operation = Arc::new(Mutex::new(()));
        operations.insert(id.into(), Arc::downgrade(&operation));
        operation
    }

    fn report_activity(&self, id: &str, activity: Activity) {
        let Some(reporter) = self.reporter() else {
            return;
        };
        match activity {
            Activity::Busy => reporter.report(id, StateInput::UserSent),
            Activity::Idle => reporter.report(
                id,
                StateInput::Agent(&AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                }),
            ),
            Activity::Bell => reporter.bell(id),
            Activity::Ring => reporter.ring(id),
            Activity::Codex(state) => reporter.report(id, StateInput::Codex(state)),
        }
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

    fn remote_context(&self, session: &Session) -> Result<Option<RemoteTerminalContext>> {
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

    pub fn begin_shutdown(&self) {
        let _quick = self.quick.lock().unwrap();
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::Release);
        self.retries.lock().unwrap().clear();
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
    fn restore_remote_with(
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
    fn start_remote_locked(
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

    /// T22 opens this returned PTY key in its host panel and closes it with pty_kill.
    /// Run the Blank login shell in a private tmux session, without creating a durable app session.
    /// Core's PTY shutdown kills the transport and its local job.
    pub fn host_quick_terminal(
        &self,
        host: &Host,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        let _host_permit = crate::hosts::maintenance::permit(&host.id)?;
        let host_operation = self
            .reporter()
            .ok_or_else(remote_refused)?
            .terminal_host_operation(&host.id)?;
        let _host_operation = host_operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let validate = || -> Result<()> {
            let fresh = self
                .reporter()
                .ok_or_else(remote_refused)?
                .terminal_host(&host.id)?;
            if fresh != *host
                || !fresh.enabled
                || !wsl_ready(host, crate::monitor::remote::read_wsl_running)
                || self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            Ok(())
        };
        validate()?;
        if !host.enabled
            || self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(remote_refused());
        }
        let uuid = uuid::Uuid::new_v4();
        let (program, args) = quick_terminal_argv(host, uuid)?;
        let program = program
            .to_str()
            .and_then(crate::proc::resolve_program)
            .ok_or_else(remote_refused)?;
        let id = format!("host-quick:{uuid}");
        let spec = PtySpec {
            program: program.to_string_lossy().into_owned(),
            args: args
                .into_iter()
                .map(|a| a.into_string().map_err(|_| remote_refused()))
                .collect::<Result<Vec<_>>>()?,
            cwd: std::env::temp_dir(),
            env: vec![],
            env_remove: Vec::new(),
            cols,
            rows,
        };
        {
            let mut quick = self.quick.lock().unwrap();
            if self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            validate()?;
            let runtime = self.weak_self.clone();
            let exit_id = id.clone();
            self.pty
                .open(
                    &id,
                    spec,
                    PtyHooks {
                        on_bytes: Box::new(|_| {}),
                        on_exit: Box::new(move |_| {
                            if let Some(runtime) = runtime.upgrade() {
                                runtime.quick.lock().unwrap().remove(&exit_id);
                                let _ = runtime.pty.forget(&exit_id);
                            }
                        }),
                    },
                )
                .map_err(remote_pty_error)?;
            quick.insert(id.clone(), host.id.clone());
        }
        if let Err(error) = self
            .pty
            .watch(&id, crate::pty::steady(on_data), Box::new(|| {}))
        {
            self.quick.lock().unwrap().remove(&id);
            let _ = self.pty.forget(&id);
            return Err(error);
        }
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn host_provision_terminal(
        &self,
        host: &Host,
        keys: &[&str],
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
        keep: Box<dyn Send>,
        #[cfg(test)] pretend: Option<PtySpec>,
    ) -> Result<String> {
        use crate::hosts::gate::ops_log;
        if keys.is_empty()
            || keys
                .iter()
                .any(|key| !["git", "tmux", "work_root"].contains(key))
        {
            return Err(CoreError::Invalid("provision_key".into()));
        }
        let host_operation = self
            .reporter()
            .ok_or_else(remote_refused)?
            .terminal_host_operation(&host.id)?;
        let _host_operation = host_operation
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let validate = || -> Result<()> {
            let fresh = self
                .reporter()
                .ok_or_else(remote_refused)?
                .terminal_host(&host.id)?;
            if fresh != *host
                || !host.enabled
                || !matches!(host.kind, HostKind::Wsl | HostKind::Ssh)
                || crate::ops::provision::terminal_ready(
                    host,
                    crate::monitor::remote::read_wsl_running,
                )
                .is_err()
                || self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            Ok(())
        };
        validate()?;
        let build_spec = || -> Result<PtySpec> {
            let (program, args) = crate::ops::provision::terminal_argv(host, keys)?;
            let program = program
                .to_str()
                .and_then(crate::proc::resolve_program)
                .ok_or_else(remote_refused)?;
            Ok(PtySpec {
                program: program.to_string_lossy().into_owned(),
                args: args
                    .into_iter()
                    .map(|a| a.into_string().map_err(|_| remote_refused()))
                    .collect::<Result<Vec<_>>>()?,
                cwd: std::env::temp_dir(),
                env: vec![],
                env_remove: Vec::new(),
                cols,
                rows,
            })
        };
        #[cfg(test)]
        let spec = match pretend {
            Some(spec) => spec,
            None => build_spec()?,
        };
        #[cfg(not(test))]
        let spec = build_spec()?;
        let id = format!("host-provision:{}", uuid::Uuid::new_v4());
        let keep = Arc::new(Mutex::new(Some(keep)));
        ops_log(&host.id, None, "provision_install", "started");
        {
            let mut quick = self.quick.lock().unwrap();
            validate()?;
            let runtime = self.weak_self.clone();
            let exit_id = id.clone();
            let exit_host = host.id.clone();
            let exit_keep = keep.clone();
            if self
                .pty
                .open(
                    &id,
                    spec,
                    PtyHooks {
                        on_bytes: Box::new(|_| {}),
                        on_exit: Box::new(move |code| {
                            if let Some(runtime) = runtime.upgrade() {
                                runtime.quick.lock().unwrap().remove(&exit_id);
                                let _ = runtime.pty.forget(&exit_id);
                            }
                            ops_log(
                                &exit_host,
                                None,
                                "provision_install",
                                if code == Some(0) { "done" } else { "failed" },
                            );
                            drop(
                                exit_keep
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .take(),
                            );
                        }),
                    },
                )
                .is_err()
            {
                ops_log(&host.id, None, "provision_install", "failed");
                return Err(remote_refused());
            }
            // The host hold belongs to this PTY. Input takes a permit keyed by the ephemeral id, like key install.
            quick.insert(id.clone(), id.clone());
        }
        if self
            .pty
            .watch(&id, crate::pty::steady(on_data), Box::new(|| {}))
            .is_err()
        {
            self.quick.lock().unwrap().remove(&id);
            let _ = self.pty.forget(&id);
            drop(keep.lock().unwrap_or_else(PoisonError::into_inner).take());
            ops_log(&host.id, None, "provision_install", "failed");
            return Err(remote_refused());
        }
        Ok(id)
    }

    /// Password-only key installation is an ephemeral PTY, so typed bytes use quick_write directly and never
    /// enter session tracking or operation logs. PtyManager owns the transport's Windows JobGuard.
    pub fn ssh_key_install_terminal(
        &self,
        target: String,
        public_key: String,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        let args = crate::hosts::sshkey::install_argv(&target, &public_key)?;
        let program = crate::proc::resolve_program("ssh.exe").ok_or_else(remote_refused)?;
        self.open_key_install_pty(
            PtySpec {
                program: program.to_string_lossy().into_owned(),
                args,
                cwd: std::env::temp_dir(),
                env: vec![],
                env_remove: Vec::new(),
                cols,
                rows,
            },
            on_data,
        )
    }

    fn open_key_install_pty(
        &self,
        spec: PtySpec,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        let id = format!("ssh-key-install:{}", uuid::Uuid::new_v4());
        {
            let mut quick = self.quick.lock().unwrap();
            if self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            let runtime = self.weak_self.clone();
            let exit_id = id.clone();
            self.pty
                .open(
                    &id,
                    spec,
                    PtyHooks {
                        on_bytes: Box::new(|_| {}),
                        on_exit: Box::new(move |_| {
                            if let Some(runtime) = runtime.upgrade() {
                                runtime.quick.lock().unwrap().remove(&exit_id);
                                let _ = runtime.pty.forget(&exit_id);
                            }
                        }),
                    },
                )
                .map_err(|_| remote_refused())?;
            // The install target is not a managed host, so no maintenance hold applies: key the permit by this id.
            quick.insert(id.clone(), id.clone());
        }
        if self
            .pty
            .watch(&id, crate::pty::steady(on_data), Box::new(|| {}))
            .is_err()
        {
            self.quick.lock().unwrap().remove(&id);
            let _ = self.pty.forget(&id);
            return Err(remote_refused());
        }
        Ok(id)
    }

    #[cfg(test)]
    fn pretend_key_install(
        &self,
        cols: u16,
        rows: u16,
        receipt: &Path,
        release: &Path,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        self.open_key_install_pty(
            PtySpec {
                program: std::env::current_exe()?.to_string_lossy().into_owned(),
                args: vec![
                    "--exact".into(),
                    "sessions::terminal::sshkey_install_tests::password_fixture".into(),
                    "--nocapture".into(),
                ],
                cwd: std::env::temp_dir(),
                env: vec![
                    (
                        "AC_SSHKEY_INPUT_FIXTURE".into(),
                        receipt.to_string_lossy().into_owned(),
                    ),
                    (
                        "AC_SSHKEY_RELEASE_FIXTURE".into(),
                        release.to_string_lossy().into_owned(),
                    ),
                ],
                env_remove: Vec::new(),
                cols,
                rows,
            },
            on_data,
        )
    }

    pub fn owns_quick(&self, key: &str) -> bool {
        self.quick.lock().unwrap().contains_key(key)
    }
    pub fn quick_write(&self, key: &str, data: &str) -> Result<()> {
        let host = self
            .quick
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or_else(remote_refused)?;
        let host_permit = crate::hosts::maintenance::permit(&host)?;
        self.pty.write_keys(key, data, vec![host_permit])
    }
    pub fn quick_resize(&self, key: &str, cols: u16, rows: u16) -> Result<()> {
        if !self.owns_quick(key) {
            return Err(remote_refused());
        }
        self.pty.resize(key, cols, rows)
    }

    pub fn open_shell(&self, session: &Session, cols: u16, rows: u16) -> Result<()> {
        let operation = self.operation(&session.id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        let settings = self.settings.get()?;
        let (program, args) = terminal_command(AgentKind::Blank, None, None, None, None, on_path);
        let mut spec = PtySpec {
            program,
            args,
            cwd: PathBuf::from(&session.cwd),
            env: vec![],
            env_remove: Vec::new(),
            cols,
            rows,
        };
        // S-AC-2: `claude` / `codex` typed here follow the account choice
        super::hooks::spawn::tab_command_spec(
            &settings,
            None,
            self.shell_env(&settings)?,
            &mut spec,
        )?;
        self.pty
            .open(&terminal_key(session), spec, PtyHooks::none())
    }

    /// What `pty_open` does: fit the session's running PTY to the view, then give `on_data` the backlog followed by the
    /// live output, in that order. The view's subscription comes back; `on_lost` runs once if the view misses a chunk
    /// (S-RS-4). A chat session's shell starts on its first view (S-TM-2). A terminal session whose PTY is not running
    /// starts nothing (S-TM-3): the ended PTY's last screen is replayed as it was, unresized, and with none (after the app
    /// restarted) there is nothing to attach to. Only Restart, Wake and the session menu start it (`Core::wake_session`).
    /// An owned remote session that is not running starts nothing either.
    pub fn attach(
        &self,
        session: &Session,
        cols: u16,
        rows: u16,
        on_data: Subscriber,
        on_lost: OnLost,
    ) -> Result<PtyAttach> {
        let key = terminal_key(session);
        let hosts = self.maintenance_hosts(session)?;
        self.routes.lock().unwrap().insert(
            session.id.clone(),
            InputRoute {
                key: key.clone(),
                hosts,
            },
        );
        if !self.pty.is_alive(&key) && self.pty.has_host_binding(&key)? {
            match self.reattach_hosted(&key, session)? {
                crate::host_client::HostedRecovery::Attached => {}
                crate::host_client::HostedRecovery::Exited => {
                    return Ok(PtyAttach { subscription: None })
                }
                crate::host_client::HostedRecovery::Unavailable => {
                    return Err(crate::host_client::unavailable())
                }
            }
        }
        if !self.pty.is_alive(&key) {
            // Viewing any owned remote session is offline. Only explicit create/wake/reconnect may spawn.
            if self.remote_context(session)?.is_some() {
                // S-RS-4: nothing to attach to, and the view says so (before, the screen stayed blank)
                return Ok(PtyAttach { subscription: None });
            }
            if session.mode == SessionMode::Terminal {
                // S-TM-3: a start under way (Wake, Restart) holds the session's operation; the view waits for it and
                // attaches to the PTY it started.
                let operation = self.operation(&session.id);
                let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
                if !self.pty.is_alive(&key) {
                    if !self.pty.has(&key) {
                        return Ok(PtyAttach { subscription: None });
                    }
                    return Ok(PtyAttach {
                        subscription: Some(self.pty.watch_paced(&key, on_data, on_lost)?),
                    });
                }
            } else {
                // A view mounted twice in a row (React dev mode) asks twice: the loser only finds it running.
                match self.open_shell(session, cols, rows) {
                    // As before T08a: any conflict (also a coded one, e.g. the account being removed) is the loser's case.
                    Err(error) if error.code().is_conflict() => {}
                    other => other?,
                }
            }
        }
        self.pty.resize(&key, cols, rows)?;
        Ok(PtyAttach {
            // S-RS-5: the view acknowledges what xterm parsed (`ack`), so a program faster than the window waits
            subscription: Some(self.pty.watch_paced(&key, on_data, on_lost)?),
        })
    }

    /// The view parsed `units` more of its subscription's output (S-RS-5), through the route `attach` recorded: no
    /// database. A session with no route has nothing to acknowledge.
    pub fn ack(&self, session_id: &str, subscription: u32, units: u32) -> Result<()> {
        let key = self
            .routes
            .lock()
            .unwrap()
            .get(session_id)
            .map(|route| route.key.clone());
        match key {
            Some(key) => self.pty.ack(&key, subscription, units),
            None => Ok(()),
        }
    }

    /// Ends one view's subscription to the session's terminal (S-RS-4), through the route `attach` recorded: no
    /// database. A newer view's subscription stays; a session with no route has nothing to end.
    pub fn detach(&self, session_id: &str, subscription: u32) -> Result<()> {
        let key = self
            .routes
            .lock()
            .unwrap()
            .get(session_id)
            .map(|route| route.key.clone());
        match key {
            Some(key) => self.pty.detach(&key, subscription),
            None => Ok(()),
        }
    }

    /// What `term_open` does (M27-T01): starts the terminal tab's shell in the session's folder when none runs (its first
    /// view since the launch, or after the shell exited), as `open_shell` starts a chat session's shell but with the tab's
    /// own shell when it names one, fits it to the view, then gives `on_data` the backlog followed by the live output, as
    /// `attach` does. A session on a WSL host (M27-T08b) runs the user's login shell in its folder on the distro
    /// (`wsl_terminal_argv`; the tab's own shell does not apply, as in the reference app), and only while the distro runs:
    /// the app never boots a stopped one unasked, so then nothing starts and the refusal is `RemoteTerminalRefused`, which
    /// the view answers with its start panel. A session on an SSH host or in a container is refused.
    #[allow(clippy::too_many_arguments)]
    pub fn attach_tab(
        &self,
        tab_id: &str,
        session: &Session,
        shell: Option<&str>,
        cols: u16,
        rows: u16,
        on_data: Subscriber,
        on_lost: OnLost,
        sink: Weak<dyn EventSink>,
    ) -> Result<PtyAttach> {
        self.attach_tab_on(
            tab_id,
            session,
            shell,
            cols,
            rows,
            on_data,
            on_lost,
            sink,
            crate::monitor::remote::read_wsl_running,
        )
    }

    /// `attach_tab` with the reader of the running distros passed in, so that a test never asks the real `wsl.exe`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn attach_tab_on(
        &self,
        tab_id: &str,
        session: &Session,
        shell: Option<&str>,
        cols: u16,
        rows: u16,
        on_data: Subscriber,
        on_lost: OnLost,
        sink: Weak<dyn EventSink>,
        read_running: impl FnOnce() -> Option<Vec<String>>,
    ) -> Result<PtyAttach> {
        let wsl = match session.host_id.as_str() {
            "local" if self.remote_context(session)?.is_none() => None,
            "local" => return Err(crate::tabs::not_on_this_computer()),
            id => {
                let reporter = self
                    .reporter()
                    .ok_or_else(crate::tabs::not_on_this_computer)?;
                let host = reporter.terminal_host(id)?;
                if host.kind != HostKind::Wsl || !host.enabled {
                    return Err(crate::tabs::not_on_this_computer());
                }
                Some(host)
            }
        };
        let key = tab_key(tab_id);
        {
            let operation = self.operation(&key);
            let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
            if !self.pty.is_alive(&key)
                && wsl.is_none()
                && self.pty.has_host_binding(&key)?
                && self.reattach_hosted_tab(tab_id, session, sink.clone())?
                    != crate::host_client::HostedRecovery::Attached
            {
                return Err(crate::host_client::unavailable());
            }
            if !self.pty.is_alive(&key) {
                // S-UB-8: no shell starts in a distro under maintenance (a stop or a reboot holds it)
                let _permit = wsl
                    .as_ref()
                    .map(|host| crate::hosts::maintenance::permit(&host.id))
                    .transpose()?;
                let mut spec = PtySpec {
                    program: String::new(),
                    args: vec![],
                    cwd: PathBuf::from(&session.cwd),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols,
                    rows,
                };
                match &wsl {
                    None => {
                        let settings = self.settings.get()?;
                        // S-AC-2: `claude` / `codex` typed here follow the account choice (a WSL tab has no wrapper)
                        super::hooks::spawn::tab_command_spec(
                            &settings,
                            shell,
                            self.shell_env(&settings)?,
                            &mut spec,
                        )?;
                    }
                    Some(host) => {
                        let (program, args) =
                            crate::hosts::exec::wsl_terminal_argv(host, &session.cwd)?;
                        if !wsl_ready(host, read_running) {
                            return Err(remote_refused());
                        }
                        spec.program = program
                            .to_str()
                            .and_then(crate::proc::resolve_program)
                            .ok_or_else(|| {
                                CoreError::Invalid("WSL (wsl.exe) was not found on PATH".into())
                            })?
                            .to_string_lossy()
                            .into_owned();
                        spec.args = args
                            .iter()
                            .map(|arg| arg.to_string_lossy().into_owned())
                            .collect();
                        // the folder is the distro's (the guard's `$1`); the PTY's own is a Windows one, as a session's
                        spec.cwd = std::env::temp_dir();
                    }
                }
                let hooks = Self::tab_hooks(tab_id, sink);
                if wsl.is_some() {
                    self.pty.open(&key, spec, hooks)?;
                } else {
                    self.pty.open_local(
                        &key,
                        spec,
                        hooks,
                        termplex_host::protocol::EndMode::ShellExit,
                    )?;
                }
            }
            self.route_tab(&key, session);
        }
        self.pty.resize(&key, cols, rows)?;
        Ok(PtyAttach {
            subscription: Some(self.pty.watch_paced(&key, on_data, on_lost)?),
        })
    }

    /// A terminal tab view's keys, acknowledged by the shell writer through the route `attach_tab` left.
    pub fn write_tab(&self, tab_id: &str, data: &str) -> Result<()> {
        let key = tab_key(tab_id);
        let hosts = self
            .routes
            .lock()
            .unwrap()
            .get(&key)
            .map(|route| route.hosts.clone())
            .ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::PtyNotAttached,
                    format!("PTY not attached: {key}"),
                )
            })?;
        let permits =
            crate::hosts::maintenance::permits_for_hosts(hosts.iter().map(String::as_str), &[])?;
        self.manual_input(&key);
        self.pty.write_confirmed(&key, data, permits)
    }

    pub fn resize_tab(&self, tab_id: &str, cols: u16, rows: u16) -> Result<()> {
        self.pty.resize(&tab_key(tab_id), cols, rows)
    }

    /// Ends the shells of these terminal tabs (M27-T01: the tabs were closed). A tab whose shell never started this run is
    /// skipped; every shell is tried, and the first failure is returned.
    pub fn end_tabs(&self, tab_ids: &[String]) -> Result<()> {
        self.end_tab_shells(tab_ids.iter().map(String::as_str).map(tab_key).collect())
    }
    pub(crate) fn end_tabs_then(
        &self,
        tab_ids: &[String],
        close_rows: impl FnOnce(&[String]) -> Result<()>,
    ) -> Result<()> {
        let mut ids = tab_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let keys: Vec<_> = ids.iter().map(|id| tab_key(id)).collect();
        // An attach shares the per-tab lock. Hold it until the DB closes the row so it cannot replace a stopped shell
        // between stopping and deleting. Sorting also gives overlapping closes the same lock order.
        let operations: Vec<_> = keys.iter().map(|key| self.operation(key)).collect();
        let _guards: Vec<_> = operations
            .iter()
            .map(|op| op.lock().unwrap_or_else(PoisonError::into_inner))
            .collect();
        let mut stopped = Vec::new();
        let mut failed = Vec::new();
        let mut first_error = None;
        for (id, key) in ids.into_iter().zip(keys) {
            match self.end_tab_shell(&key) {
                Ok(()) => stopped.push(id),
                Err(error) => {
                    failed.push(id);
                    first_error.get_or_insert(error);
                }
            }
        }
        close_rows(&stopped)?;
        if let Some(error) = first_error {
            // Tauri still returns the existing "[code] detail" string. The detail names only the tabs to restore.
            return Err(CoreError::coded(
                error.code(),
                format!("m33.closeFailed {}", serde_json::json!(failed)),
            ));
        }
        Ok(())
    }

    /// Ends the shells of the session's terminal tabs (M27-T01): before its folder is removed, and when it is forgotten.
    fn end_session_tabs(&self, session_id: &str) -> Result<()> {
        let keys: Vec<String> = self
            .tab_shells
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, session)| session.as_str() == session_id)
            .map(|(key, _)| key.clone())
            .collect();
        self.end_tab_shells(keys)
    }

    pub(crate) fn with_project_removal_locks<T>(
        &self,
        keys: &[String],
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let operations: Vec<_> = keys.iter().map(|key| self.operation(key)).collect();
        let _guards = operations
            .iter()
            .map(|operation| operation.try_lock())
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| CoreError::Conflict("Project terminal operation pending".into()))?;
        commit()
    }

    pub(crate) fn stop_removed_project_terminal(
        &self,
        key: &str,
        captured: Option<&crate::pty::PtyInfo>,
    ) -> Result<()> {
        let operation = self.operation(key);
        let _guard = operation.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(current) = self.pty.list().into_iter().find(|pty| pty.id == key) {
            if !captured
                .is_some_and(|pty| pty.pid == current.pid && pty.started_at == current.started_at)
            {
                return Err(CoreError::Conflict(
                    "Project terminal instance changed".into(),
                ));
            }
        }
        self.end_tab_shell(key)
    }

    fn end_tab_shells(&self, keys: Vec<String>) -> Result<()> {
        let mut error = None;
        for key in keys {
            let operation = self.operation(&key);
            let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(failure) = self.end_tab_shell(&key) {
                error.get_or_insert(failure);
            }
        }
        error.map_or(Ok(()), Err)
    }
    fn end_tab_shell(&self, key: &str) -> Result<()> {
        self.pty.forget(key)?;
        self.routes.lock().unwrap().remove(key);
        self.tab_shells.lock().unwrap().remove(key);
        Ok(())
    }

    /// Sleep for a terminal session, whose process is its PTY. A hosted session reports Sleeping after exit proof.
    /// An in-process PTY reports Sleeping before requesting termination. Its wake is `start`.
    pub fn sleep(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.sleep_locked(session_id)
    }

    pub(crate) fn sleep_automatically(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.sleep_inner(session_id, false, None)
    }

    pub(crate) fn switch_generation(&self, id: &str) -> Option<Arc<()>> {
        self.trackers.lock().unwrap().get(id).map(|t| t.run.clone())
    }

    pub(crate) fn stop_for_switch(&self, id: &str, run: &Arc<()>) -> Result<()> {
        let operation = self.operation(id);
        let _operation = operation
            .try_lock()
            .map_err(|_| CoreError::Conflict("terminal operation pending".into()))?;
        if !self
            .switch_generation(id)
            .is_some_and(|current| Arc::ptr_eq(run, &current))
        {
            return Err(CoreError::Conflict("terminal changed after review".into()));
        }
        self.sleep_inner(id, false, None)?;
        let trackers = self.trackers.lock().unwrap();
        let (trackers, _) = self
            .exited
            .wait_timeout_while(trackers, Duration::from_secs(10), |trackers| {
                trackers.contains_key(id)
            })
            .unwrap();
        if trackers.contains_key(id) || self.pty.is_alive(id) || !self.pty.exit_verified(id) {
            return Err(CoreError::Conflict("terminal exit unverified".into()));
        }
        Ok(())
    }

    pub(crate) fn sleep_for_team_stop(
        &self,
        session_id: &str,
        lost_changed: &mut bool,
    ) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.sleep_inner(session_id, true, Some(lost_changed))
    }

    /// "Dừng" in Settings › Terminal: a PTY that runs a terminal session is put to sleep (a user stop, so no error
    /// state and no toast, S-NT-2); any other PTY (a chat session's shell, a sign-in) is just killed.
    pub fn kill(&self, key: &str) -> Result<()> {
        if self.owns_quick(key) {
            self.pty.forget(key)?;
            self.quick.lock().unwrap().remove(key);
            return Ok(());
        }
        if let Some(session) = self
            .reporter()
            .map(|r| r.terminal_session(key))
            .transpose()?
            .flatten()
        {
            if self.remote_context(&session)?.is_some() {
                return self.sleep(key);
            }
        }
        let session_pty = self.trackers.lock().unwrap().contains_key(key);
        if session_pty {
            self.sleep(key)
        } else {
            self.pty.kill(key)
        }
    }

    /// Stop every live PTY using the same session state transitions as a single kill.
    pub fn kill_all(&self) -> Result<u32> {
        self.kill_all_entries(self.pty.list())
    }

    pub(crate) fn host_stop_all_local(&self, keys: &[String]) -> Result<u32> {
        let _batch = self
            .local_stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entries: Vec<_> = self
            .pty
            .list_checked()?
            .into_iter()
            .filter(|entry| keys.contains(&entry.id))
            .collect();
        for entry in &entries {
            self.check_local_stop(entry)?;
        }
        let sent =
            std::sync::Barrier::new(entries.iter().filter(|entry| entry.hosted).count().max(1));
        Ok(std::thread::scope(|scope| {
            let stops: Vec<_> = entries
                .into_iter()
                .map(|entry| {
                    let sent = &sent;
                    scope.spawn(move || {
                        let hosted = entry.hosted;
                        let mut arrived = false;
                        let result = self.kill_entries([entry], true, &mut || {
                            if hosted {
                                arrived = true;
                                sent.wait();
                            }
                        });
                        // Refusals must release the other terminals to check their exit proof.
                        if hosted && !arrived {
                            sent.wait();
                        }
                        result
                    })
                })
                .collect();
            stops
                .into_iter()
                .map(|stop| match stop.join().unwrap() {
                    Ok(count) => count,
                    Err(error) => {
                        tracing::warn!(%error, "local terminal stop was not confirmed");
                        0
                    }
                })
                .sum()
        }))
    }

    fn check_local_stop(&self, entry: &crate::pty::PtyInfo) -> Result<()> {
        let remote_program = entry
            .title
            .as_deref()
            .and_then(|title| Path::new(title).file_stem())
            .is_some_and(|name| {
                ["wsl", "ssh", "tmux"]
                    .iter()
                    .any(|program| name.eq_ignore_ascii_case(program))
            });
        let tab_owner = self.tab_shells.lock().unwrap().get(&entry.id).cloned();
        let owner = tab_owner
            .as_deref()
            .unwrap_or_else(|| entry.id.strip_suffix(":shell").unwrap_or(&entry.id));
        let session = self
            .reporter()
            .map(|reporter| reporter.terminal_session(owner))
            .transpose()?
            .flatten();
        if remote_program
            || self.owns_quick(&entry.id)
            || self.remote_runs.lock().unwrap().contains_key(&entry.id)
            || self.routes.lock().unwrap().values().any(|route| {
                route.key == entry.id && route.hosts.iter().any(|host| host != "local")
            })
        {
            return Err(remote_refused());
        }
        if let Some(session) = session {
            if session.host_id != "local" || self.remote_context(&session)?.is_some() {
                return Err(remote_refused());
            }
        }
        Ok(())
    }

    fn kill_all_entries(
        &self,
        entries: impl IntoIterator<Item = crate::pty::PtyInfo>,
    ) -> Result<u32> {
        self.kill_entries(entries, false, &mut || {})
    }

    fn kill_entries(
        &self,
        entries: impl IntoIterator<Item = crate::pty::PtyInfo>,
        local_only: bool,
        before_wait: &mut dyn FnMut(),
    ) -> Result<u32> {
        let mut ended = 0;
        let mut error = None;
        for entry in entries {
            let operation = self.operation(&entry.id);
            let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
            if local_only {
                self.check_local_stop(&entry)?;
                if !self.pty.matches_entry(&entry) {
                    continue;
                }
            }
            let quick = if entry.hosted {
                self.quick.lock().unwrap().contains_key(&entry.id)
            } else {
                self.quick.lock().unwrap().remove(&entry.id).is_some()
            };
            if quick {
                match self.pty.forget(&entry.id) {
                    Ok(()) => {
                        if entry.hosted {
                            self.quick.lock().unwrap().remove(&entry.id);
                        }
                        ended += 1;
                    }
                    Err(failure) => {
                        error.get_or_insert(failure);
                    }
                }
                continue;
            }
            if !self.pty.is_alive(&entry.id) {
                continue;
            }
            if self.remote_runs.lock().unwrap().contains_key(&entry.id) {
                match self.sleep_locked(&entry.id) {
                    Ok(()) => ended += 1,
                    Err(failure) => {
                        error.get_or_insert(failure);
                    }
                }
                continue;
            }
            let tracked = if let Some(tracker) = self.trackers.lock().unwrap().get_mut(&entry.id) {
                tracker.worker = None;
                tracker.hosted_stopping = entry.hosted;
                true
            } else {
                false
            };
            let report_slept = || {
                if let Some(team) = self.team() {
                    if team.terminal_registered(&entry.id) {
                        team.terminal_exited(&entry.id);
                    }
                }
                if let Some(reporter) = self.reporter() {
                    reporter.report(&entry.id, StateInput::Slept);
                }
            };
            if tracked && !entry.hosted {
                report_slept();
            }
            match self.pty.kill_if_alive_after(&entry.id, &mut *before_wait) {
                Ok(true) => {
                    if local_only && !entry.hosted {
                        self.pty.confirm_local_exit(&entry.id)?;
                    }
                    if tracked && entry.hosted {
                        report_slept();
                    }
                    ended += 1;
                }
                Ok(false)
                | Err(CoreError::Coded {
                    code: ErrorCode::PtyNotFound,
                    ..
                }) => {}
                Err(failure) => {
                    error.get_or_insert(failure);
                }
            }
        }
        error.map_or(Ok(ended), Err)
    }

    fn sleep_locked(&self, session_id: &str) -> Result<()> {
        self.sleep_inner(session_id, true, None)
    }

    fn sleep_inner(
        &self,
        session_id: &str,
        deliberate: bool,
        lost_changed: Option<&mut bool>,
    ) -> Result<()> {
        if let Some(team) = self.team() {
            if deliberate
                && !self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
            {
                team.user_stopped_lead(session_id)?;
                if self
                    .reporter()
                    .map(|r| r.terminal_session(session_id))
                    .transpose()?
                    .flatten()
                    .is_some_and(|s| matches!(s.team, Some(TeamRole::Worker { .. })))
                {
                    let changed = team.stop_terminal_worker(session_id)?;
                    if let Some(lost_changed) = lost_changed {
                        *lost_changed |= changed;
                    } else {
                        team.emit_lost_changed(changed);
                    }
                }
            }
        }
        let remote = self
            .reporter()
            .map(|r| r.terminal_session(session_id))
            .transpose()?
            .flatten()
            .map(|s| self.remote_context(&s))
            .transpose()?
            .flatten()
            .is_some();
        if remote {
            if self
                .shutting_down
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(remote_refused());
            }
            self.stop_locked(session_id)?;
        }
        if !remote && self.pty.is_hosted(session_id) {
            if let Some(tracker) = self.trackers.lock().unwrap().get_mut(session_id) {
                tracker.hosted_stopping = true;
            }
            self.stop_locked(session_id)?;
            if let Some(reporter) = self.reporter() {
                reporter.report(session_id, StateInput::Slept);
            }
            return Ok(());
        }
        if let Some(reporter) = self.reporter() {
            reporter.report(session_id, StateInput::Slept);
        }
        if remote {
            Ok(())
        } else {
            self.stop_locked(session_id)
        }
    }

    fn stop_locked(&self, session_id: &str) -> Result<()> {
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
        if let Some(tracker) = self.trackers.lock().unwrap().get_mut(session_id) {
            tracker.worker = None;
        }
        let hosted = self.pty.is_hosted(session_id);
        if hosted {
            self.pty.kill(session_id)?;
        }
        if let Some(team) = self.team() {
            if team.terminal_registered(session_id) {
                team.terminal_exited(session_id);
            }
        }
        if !hosted && self.pty.is_alive(session_id) {
            self.pty.kill(session_id)
        } else {
            Ok(())
        }
    }

    pub(crate) fn delivery_token(&self, id: &str) -> String {
        self.trackers
            .lock()
            .unwrap()
            .get(id)
            .map(|tracker| tracker.guard.run_token.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn send_text(&self, session: &Session, text: &str) -> Result<()> {
        self.send_text_for_run(session, text, &self.delivery_token(&session.id))
    }

    pub(crate) fn send_text_for_run(&self, session: &Session, text: &str, run: &str) -> Result<()> {
        if session.host_id != "local"
            || session.mode != SessionMode::Terminal
            || session.agent == AgentKind::Blank
            || session.state != SessionState::WaitingInput
        {
            return Err(refused());
        }
        let id = &session.id;
        let guard = {
            let map = self.trackers.lock().unwrap();
            let tracker = map
                .get(id)
                .filter(|t| t.guard.run_token == run)
                .ok_or_else(refused)?;
            Delivery::capture(&self.trackers, id, &tracker.guard)
        };
        guard.check(false)?;
        validate_team_task(text)?;
        let _permits = self.maintenance_permits(session)?;
        self.pty.write_gated(
            guard,
            &format!("\x1b[200~{text}\x1b[201~\r"),
            &mut || Ok(()),
        )
    }

    fn manual_input(&self, key: &str) {
        if let Some(tracker) = self.trackers.lock().unwrap().get_mut(key) {
            tracker.guard.invalidate();
        }
    }

    /// Keystrokes and pastes from the Terminal tab: to the session's own PTY (`terminal_key`).
    pub fn write(&self, session: &Session, data: &str) -> Result<()> {
        let permits = self.maintenance_permits(session)?;
        self.manual_input(&terminal_key(session));
        self.pty.write_keys(&terminal_key(session), data, permits)
    }

    /// A view's keys (S-RS-3): through the route its attach left, with the permits of its hosts. No database read.
    fn write_attached(&self, session_id: &str, data: &str) -> Result<()> {
        let route = self
            .routes
            .lock()
            .unwrap()
            .get(session_id)
            .map(|route| (route.key.clone(), route.hosts.clone()));
        let (key, hosts) = route.ok_or_else(|| {
            CoreError::coded(
                ErrorCode::PtyNotAttached,
                format!("PTY not attached: {session_id}"),
            )
        })?;
        let permits =
            crate::hosts::maintenance::permits_for_hosts(hosts.iter().map(String::as_str), &[])?;
        self.manual_input(&key);
        self.pty.write_keys(&key, data, permits)
    }

    fn maintenance_permits(
        &self,
        session: &Session,
    ) -> Result<Vec<crate::hosts::maintenance::OperationPermit>> {
        crate::hosts::maintenance::permits_for_hosts(
            self.maintenance_hosts(session)?.iter().map(String::as_str),
            &[],
        )
    }

    /// The hosts an operation on `session` needs permits of: its own and, for a worker, its lead's (S-UB-8).
    fn maintenance_hosts(&self, session: &Session) -> Result<Vec<String>> {
        let lead = match &session.team {
            Some(TeamRole::Worker { lead_id }) => self
                .reporter()
                .map(|reporter| reporter.terminal_session(lead_id))
                .transpose()?
                .flatten(),
            _ => None,
        };
        Ok(std::iter::once(session.host_id.clone())
            .chain(lead.map(|s| s.host_id))
            .collect())
    }

    fn start_locked(
        &self,
        session: &Session,
        _permits: &[crate::hosts::maintenance::OperationPermit],
        lost_changed: Option<&mut bool>,
    ) -> Result<()> {
        if let Some(context) = self.remote_context(session)? {
            if session.state == SessionState::Disconnected {
                return Err(remote_refused());
            }
            let result = self.start_remote_locked(session, &context, true, None, None, _permits);
            if result.is_err() && !self.pty.is_alive(&session.id) {
                if let Some(r) = self.reporter() {
                    r.report(
                        &session.id,
                        StateInput::RemoteEnded(SessionState::Disconnected),
                    );
                }
            }
            return result;
        }
        // The per-session operation serializes starts/stops. Wait for the preceding
        // exit before preparing launch files, without holding the global tracker lock.
        let mut trackers = self.trackers.lock().unwrap();
        if self.pty.is_alive(&session.id) {
            return Err(CoreError::coded(
                ErrorCode::PtyAlreadyAlive,
                format!("PTY already alive: {}", session.id),
            ));
        }
        // PtyManager clears alive just before invoking on_exit. Finish reporting
        // that exit before starting a replacement under the same key.
        while trackers.contains_key(&session.id) {
            trackers = self.exited.wait(trackers).unwrap();
            if self.pty.is_alive(&session.id) {
                return Err(CoreError::coded(
                    ErrorCode::PtyAlreadyAlive,
                    format!("PTY already alive: {}", session.id),
                ));
            }
        }
        drop(trackers);
        let reporter = self.reporter();
        if let Some(r) = &reporter {
            if let Some(lost_changed) = lost_changed {
                *lost_changed |= r.report_restore_start(&session.id);
            } else {
                r.report(&session.id, StateInput::Spawned);
            }
        }
        // The run of the tracker this start registered, if it got that far.
        let mut started: Option<Arc<()>> = None;
        let mut status_profile = None;
        let result = (|| {
            let settings = self.settings.get()?;
            let account = match (session.agent, self.accounts.get()) {
                (AgentKind::Blank, _) | (_, None) => None,
                // the provider's choice, read at each launch (S-AC-2)
                (agent, Some(accounts)) => accounts.current(match agent {
                    AgentKind::Claude => Provider::Claude,
                    AgentKind::Codex => Provider::Codex,
                    AgentKind::Blank => unreachable!(),
                })?,
            };
            // Before the launch is recorded: a refused one keeps the session's account and conversation.
            let env = crate::accounts::agent_env(&settings, session.agent, account.as_ref())?;
            if let Some(reporter) = reporter.as_ref() {
                reporter.bind_account(&session.id, account.as_ref())?;
            }
            // S-AC-16: a local Claude terminal names its conversation, so that its next start resumes it. `--resume` only
            // when the folder it runs in (its CLAUDE_CONFIG_DIR, else System default's) holds that conversation's
            // transcript; otherwise a new conversation under a new id, recorded before the start.
            let new_id;
            let conversation = match (session.agent, reporter.as_ref()) {
                (AgentKind::Claude, Some(reporter)) => {
                    let folder = env
                        .iter()
                        .rev()
                        .find(|(name, _)| name.eq_ignore_ascii_case("CLAUDE_CONFIG_DIR"))
                        .map(|(_, dir)| PathBuf::from(dir))
                        .or_else(|| self.accounts.get()?.primary_dir(Provider::Claude).ok());
                    match reporter.agent_ref(&session.id)? {
                        Some(id)
                            if folder.as_deref().is_some_and(|folder| {
                                crate::account_history::claude_transcript_exists(folder, &id)
                            }) =>
                        {
                            new_id = id;
                            Some(ClaudeConversation::Resume(&new_id))
                        }
                        _ => {
                            new_id = crate::ids::new_id();
                            reporter.set_agent_ref(&session.id, &new_id)?;
                            Some(ClaudeConversation::New(&new_id))
                        }
                    }
                }
                // S-AC-16: the thread `Core::restart_on_choice` recorded, which `bind_account` kept for this launch
                (AgentKind::Codex, Some(reporter)) => match reporter.agent_ref(&session.id)? {
                    Some(id) => {
                        new_id = id;
                        Some(ClaudeConversation::Resume(&new_id))
                    }
                    None => None,
                },
                _ => None,
            };
            let mut team = if session.team.is_some() {
                self.team()
                    .ok_or_else(|| {
                        CoreError::coded(
                            ErrorCode::TeamServiceUnavailable,
                            "team service is unavailable",
                        )
                    })?
                    .terminal_launch(session)?
            } else {
                None
            };
            if cfg!(windows)
                && session.agent == AgentKind::Claude
                && session.mode == SessionMode::Terminal
            {
                use crate::team::hooks::StatusHook;
                let service = self.team();
                let id = session.id.clone();
                let status_reporter = self.reporter.get().cloned();
                let callback = Arc::new(move |status| {
                    let input = match status {
                        StatusHook::Started => StateInput::TerminalReady,
                        StatusHook::PromptSubmitted => StateInput::UserSent,
                        // A later status resolver needs the request identity and authoritative turn outcome.
                        _ => return,
                    };
                    if let Some(reporter) = status_reporter.as_ref().and_then(Weak::upgrade) {
                        reporter.report(&id, input);
                    }
                });
                if session.team.is_some() {
                    service
                        .ok_or_else(|| {
                            CoreError::coded(
                                ErrorCode::TeamServiceUnavailable,
                                "team service is unavailable",
                            )
                        })?
                        .terminal_team_status(&session.id, callback)?;
                } else if let Some(profile) = service
                    .and_then(|service| service.terminal_status_launch(session, callback).ok())
                {
                    team = Some(TerminalTeamArgs {
                        args: vec!["--settings".into(), profile.to_string_lossy().into_owned()],
                        env: Vec::new(),
                    });
                    status_profile = Some(profile);
                } else {
                    tracing::warn!(session_id = %session.id, "Claude status hook setup failed, starting terminal without status hooks");
                }
            }
            // a Blank session is a shell: `claude` / `codex` typed in it follow the account choice (S-AC-2)
            let shell = if session.agent == AgentKind::Blank {
                self.shell_env(&settings)?
            } else {
                Vec::new()
            };
            let spec = pty_spec(
                session,
                &settings,
                account.as_ref(),
                conversation,
                team.as_ref(),
                // a testing build takes no CLI from PATH unless the test asks for it (S-AC-14)
                |program: &str| crate::proc::find_cli(program).ok(),
                shell,
            )?;
            let worker = match session.team {
                Some(TeamRole::Worker { .. }) => {
                    let mut worker = WorkerStartup::new(
                        session.agent,
                        Instant::now(),
                        *self.team_timing.lock().unwrap(),
                    );
                    worker.hosts = self.maintenance_hosts(session)?;
                    Some(worker)
                }
                _ => None,
            };
            let mut tracker = ActivityTracker::for_session(session.agent, worker);
            tracker.status_profile = status_profile.clone();
            let run = tracker.run.clone();
            started = Some(run.clone());
            // Registered before the spawn, which runs without the lock: every other terminal's reader and the tick need
            // it, and a spawn (ConPTY, CreateProcess) takes a moment (S-RS-10). A failed spawn removes its own tracker only.
            self.trackers
                .lock()
                .unwrap()
                .insert(session.id.clone(), tracker);
            let end_mode = match session.agent {
                AgentKind::Blank => termplex_host::protocol::EndMode::ShellExit,
                _ => termplex_host::protocol::EndMode::CloseInput,
            };
            self.pty.open_local(
                &session.id,
                spec,
                self.session_hooks(&session.id, run, session.team.is_some()),
                end_mode,
            )
        })();
        if result.is_err() {
            if let Some(profile) = status_profile {
                if let Some(team) = self.team() {
                    team.terminal_status_exited(&session.id, &profile);
                }
            }
            if session.team.is_some() {
                if let Some(team) = self.team() {
                    team.terminal_exited(&session.id);
                }
            }
            let mut trackers = self.trackers.lock().unwrap();
            if trackers.get(&session.id).is_some_and(|tracker| {
                started
                    .as_ref()
                    .is_some_and(|run| Arc::ptr_eq(&tracker.run, run))
            }) {
                trackers.remove(&session.id);
            }
            drop(trackers);
            if let Some(r) = reporter {
                r.exited(&session.id, None);
            }
            self.exited.notify_all();
            // SessionService::create appends Error with the returned spawn error.
        }
        result
    }

    pub fn resize(&self, session: &Session, cols: u16, rows: u16) -> Result<()> {
        self.pty.resize(&terminal_key(session), cols, rows)
    }
}

impl TerminalRuntime {
    pub(crate) fn start_for_team_restore(
        &self,
        session: &Session,
        lost_changed: &mut bool,
    ) -> Result<()> {
        let permits = self.maintenance_permits(session)?;
        self.start_for_team_restore_if(session, &mut || Ok(true), &permits, lost_changed)
            .map(|_| ())
    }

    pub(crate) fn start_for_team_restore_if(
        &self,
        session: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        permits: &[crate::hosts::maintenance::OperationPermit],
        lost_changed: &mut bool,
    ) -> Result<bool> {
        self.start_with(session, allow, permits, Some(lost_changed))
    }

    fn start_with(
        &self,
        session: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        permits: &[crate::hosts::maintenance::OperationPermit],
        lost_changed: Option<&mut bool>,
    ) -> Result<bool> {
        let operation = self.operation(&session.id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        if !allow()? {
            return Ok(false);
        }
        self.start_locked(session, permits, lost_changed)
            .map(|_| true)
    }
}

impl SessionRuntime for TerminalRuntime {
    fn reconnect_plan(&self, id: &str) -> Option<crate::model::ReconnectPlan> {
        self.retries
            .lock()
            .unwrap()
            .get(id)
            .map(|r| r.plan(Instant::now()))
    }
    fn supports_remote_terminal(&self) -> bool {
        true
    }
    fn sleep_if(&self, id: &str, prepare: &mut dyn FnMut() -> Result<bool>) -> Result<()> {
        let operation = self.operation(id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        if prepare()? {
            self.stop_locked(id)?;
        }
        Ok(())
    }

    fn forget(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(team) = self.team() {
            if team.terminal_registered(session_id) {
                team.terminal_exited(session_id);
            }
        }
        self.routes.lock().unwrap().remove(session_id);
        self.pty.forget(session_id)?;
        self.pty.forget(&format!("{session_id}:shell"))?;
        self.end_session_tabs(session_id)
    }

    fn start(&self, session: &Session) -> Result<()> {
        let permits = self.maintenance_permits(session)?;
        self.start_if(session, &mut || Ok(true), &permits)
            .map(|_| ())
    }

    fn start_if(
        &self,
        session: &Session,
        allow: &mut dyn FnMut() -> Result<bool>,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<bool> {
        self.start_with(session, allow, permits, None)
    }

    fn stop(&self, session_id: &str) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        self.stop_locked(session_id)
    }

    fn with_delete_lock(
        &self,
        session_id: &str,
        change: &mut crate::sessions::runtime::DeleteOperation<'_>,
    ) -> Result<()> {
        let operation = self.operation(session_id);
        let _operation = operation.lock().unwrap_or_else(PoisonError::into_inner);
        // An exit callback can run while deletion is still removing the worktree.
        let remote = self
            .reporter()
            .map(|r| r.terminal_session(session_id))
            .transpose()?
            .flatten()
            .map(|s| self.remote_context(&s))
            .transpose()?
            .flatten()
            .is_some();
        // Serialize durable deletion with begin_shutdown; shutdown itself still only detaches.
        let _shutdown_fence = remote.then(|| self.quick.lock().unwrap());
        change(&mut |stopped| {
            if stopped {
                if remote {
                    let session = self
                        .reporter()
                        .ok_or_else(remote_refused)?
                        .terminal_session(session_id)?
                        .ok_or_else(remote_refused)?;
                    let context = self.remote_context(&session)?.ok_or_else(remote_refused)?;
                    if !remote_server_empty(&context, &session)? {
                        return Err(remote_refused());
                    }
                }
                return Ok(());
            }
            if remote {
                if self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    return Err(remote_refused());
                }
                self.stop_locked(session_id)?;
                if self
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    return Err(remote_refused());
                }
            } else if self.is_running(session_id) {
                self.sleep_locked(session_id)?;
                // The PTY clears its live flag after draining output, possibly after kill returns.
                let trackers = self.trackers.lock().unwrap();
                let (_trackers, _) = self
                    .exited
                    .wait_timeout_while(trackers, crate::agents::process::KILL_WAIT, |_| {
                        self.is_running(session_id)
                    })
                    .unwrap();
                if self.is_running(session_id) {
                    return Err(CoreError::DeadlineExceeded);
                }
            }
            // M27-T01: a shell of the session's terminal tabs runs in its folder, which the deletion may remove
            self.end_session_tabs(session_id)?;
            Ok(())
        })
    }

    fn is_running(&self, session_id: &str) -> bool {
        self.pty.is_alive(session_id)
    }

    fn survives_app_exit(&self, id: &str) -> bool {
        self.pty.is_hosted(id)
    }
}

fn on_path(program: &str) -> bool {
    crate::proc::resolve_program(program).is_some()
}

/// The program a PTY starts for an agent: the file the core's own lookup finds, as a full path, or the error of a missing CLI.
/// portable-pty looks a name up by itself: by the exact name, so on Windows `codex` finds npm's extensionless shell shim (a
/// text file that CreateProcess cannot start: os error 193) before `codex.cmd`, which the core's lookup knows by PATHEXT
/// (found by the live team check, M10-T27); then with each extension of PATHEXT, in every entry of PATH, a relative one too
/// (the folder of the app), and a relative path in the folders of PATH. A program found that way is one the checks of
/// [`refuse_batch_args`] never saw, so the PTY is never given a bare name, an extensionless one or a relative path (M10-T27
/// review round 2, S3). A shell is the PTY's to look up. `start_locked` resolves with `proc::find_cli`, so a testing build
/// never starts an agent CLI found on PATH unless the test asks for it (S-AC-14).
fn pty_program(
    agent: AgentKind,
    program: String,
    resolve: impl Fn(&str) -> Option<PathBuf>,
) -> Result<String> {
    if agent == AgentKind::Blank {
        return Ok(program);
    }
    resolve(&program)
        .and_then(|found| std::path::absolute(found).ok())
        .map(|found| found.to_string_lossy().into_owned())
        .ok_or_else(|| CoreError::coded(ErrorCode::CliMissing, CLI_MISSING))
}

/// What `start` gives the PTY of a session (a seam: the spec is built without starting anything). `shell_env` is what a
/// Blank session's shell gets last (`shell_wrappers::shell_env`, S-AC-2); an agent's session takes none.
fn pty_spec(
    session: &Session,
    settings: &crate::model::Settings,
    account: Option<&Account>,
    conversation: Option<ClaudeConversation<'_>>,
    team: Option<&TerminalTeamArgs>,
    resolve: impl Fn(&str) -> Option<PathBuf>,
    shell_env: Vec<(String, String)>,
) -> Result<PtySpec> {
    let (program, args) = terminal_command(
        session.agent,
        conversation,
        session.model.as_deref(),
        session.effort.as_deref(),
        team,
        on_path,
    );
    let override_path = match session.agent {
        AgentKind::Claude => settings.claude_path.clone(),
        AgentKind::Codex => settings.codex_path.clone(),
        AgentKind::Blank => None,
    };
    // A path of the settings is not searched for; a bare name there is, like the default name (M10-T27 review, S5).
    let mut spec = PtySpec {
        program: pty_program(session.agent, override_path.unwrap_or(program), resolve)?,
        args,
        cwd: PathBuf::from(&session.cwd),
        env: Vec::new(),
        // a managed Claude launch has no API key (S-AC-17)
        env_remove: crate::accounts::agent_env_remove(session.agent, account),
        cols: 80,
        rows: 24,
    };
    // the launch settings, then the account's login folder last (S-AC-2)
    super::hooks::spawn::worker_command_spec(
        settings,
        session.agent,
        account,
        &mut spec,
        matches!(session.team, Some(TeamRole::Worker { .. })),
    )?;
    if session.agent != AgentKind::Blank {
        // The npm shim of an agent is a `.cmd` that runs `node` through cmd.exe, which looks in the current folder first:
        // for a worker, its checkout. The user's launch settings do not take this back.
        spec.env
            .retain(|(name, _)| !name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH));
        spec.env
            .push((crate::proc::NO_CWD_SEARCH.into(), "1".into()));
        refuse_batch_args(&spec)?;
    } else {
        super::hooks::spawn::merge_env(&mut spec.env, shell_env);
    }
    if let Some(team) = team {
        spec.env.extend(team.env.iter().cloned());
    }
    Ok(spec)
}

/// The error text (a notice key) of a start that was refused for its arguments: see [`refuse_batch_args`].
const LAUNCH_ARG_REFUSED: &str = "notice.launch_arg_refused";

/// The error text (a notice key) of an agent that is not found as a file: the one the chat shows too.
const CLI_MISSING: &str = "notice.cli_missing";

/// cmd.exe reads the command line of a `.cmd` or `.bat` again (BatBadBut), so a program path or an argument with one of its
/// operators (or a line break, which ends a command) could start a command of its own. Such a program is not started with
/// such a path or argument: the user changes the folder or the option that holds it, or points the agent's path at an
/// executable. Windows drops the dots and the spaces that end a name, so `codex.cmd.` is the batch file `codex.cmd`.
fn refuse_batch_args(spec: &PtySpec) -> Result<()> {
    let batch = Path::new(spec.program.trim_end_matches(['.', ' ']))
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    let operators = |text: &String| text.contains(['&', '|', '<', '>', '^', '%', '!', '\n', '\r']);
    if batch && (operators(&spec.program) || spec.args.iter().any(operators)) {
        return Err(CoreError::coded(
            ErrorCode::LaunchArgRefused,
            LAUNCH_ARG_REFUSED,
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) use tests::{
    assert_no_conversation_needs_explicit_fresh_agent,
    assert_restore_checks_preflight_and_ownership, assert_restore_reattaches_when_tmux_still_there,
    assert_restore_respects_max_terminals, assert_stopped_distro_started_only_by_restore,
    assert_sub_step_deadline_is_restore_timed_out, enrollment_requests,
};

#[cfg(test)]
mod tests {
    pub(crate) fn enrollment_requests(host: &Host, id: &str) -> Vec<Vec<OsString>> {
        let mut session = mk_session(id, SessionMode::Terminal);
        session.host_id = host.id.clone();
        session.cwd = format!("/srv/work/ac-wt-{id}");
        session.worktree = Some(crate::model::Worktree {
            id: id.into(),
            repo_id: "repo".into(),
            path: session.cwd.clone(),
            branch: "fixture".into(),
            base_ref: "main".into(),
        });
        let context = RemoteTerminalContext {
            host: host.clone(),
            repo: "/srv/repo".into(),
        };
        [
            RemoteTerminalAction::New,
            RemoteTerminalAction::Has,
            RemoteTerminalAction::Attach,
        ]
        .map(|action| {
            let (_, args) = guarded_remote_argv(&context, &session, action).unwrap();
            assert!(args.iter().any(|arg| arg.to_string_lossy().contains(id)));
            args
        })
        .into()
    }

    #[derive(Default)]
    struct CommandRetryIo {
        commands: Mutex<Vec<Vec<String>>>,
        stopped: Arc<std::sync::atomic::AtomicBool>,
        stop_on_capture: bool,
        /// The health read goes through the real `read_via` + `HostGate::run_if` on this gate; only its command is
        /// replaced: one that writes `marker` (when set), so a health read that ran is a file that exists; without a
        /// marker it prints the recorded Ubuntu 24.04 health reply.
        gate: crate::hosts::gate::HostGate,
        marker: Option<PathBuf>,
    }
    impl RetryIo for CommandRetryIo {
        fn running(&self, host: &Host) -> Option<bool> {
            Some(wsl_ready(host, || self.wsl_list()))
        }
        fn wsl_list(&self) -> Option<Vec<String>> {
            Some(if self.stopped.load(std::sync::atomic::Ordering::Acquire) {
                vec![]
            } else {
                vec!["ac-test-retry".into()]
            })
        }
        fn gate(&self) -> &crate::hosts::gate::HostGate {
            &self.gate
        }
        fn health_command(&self, _: std::process::Command) -> std::process::Command {
            let (program, args) = match &self.marker {
                Some(marker) => marker_command(marker),
                None => (
                    PathBuf::from("cmd.exe"),
                    vec![
                        "/D".into(),
                        "/C".into(),
                        "type".into(),
                        // `type` reads a `/` as a switch: join by components.
                        [
                            "..",
                            "..",
                            "fixtures",
                            "protocol",
                            "ubuntu",
                            "health-2404.txt",
                        ]
                        .iter()
                        .fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")), |p, c| p.join(c))
                        .into(),
                    ],
                ),
            };
            let mut command = crate::proc::cmd(program);
            command.args(args);
            command
        }
        fn capture(
            &self,
            _: &Host,
            _: &Path,
            args: &[OsString],
            valid: &dyn Fn() -> Result<()>,
        ) -> Result<(crate::proc::Captured, Option<i32>)> {
            valid()?;
            if self.stop_on_capture {
                self.stopped
                    .store(true, std::sync::atomic::Ordering::Release);
                return Err(remote_refused());
            }
            self.commands.lock().unwrap().push(
                args.iter()
                    .map(|a| a.to_str().unwrap().to_owned())
                    .collect(),
            );
            Ok((
                crate::proc::Captured {
                    success: true,
                    stdout: String::new(),
                    stderr: String::new(),
                },
                Some(0),
            ))
        }
        fn open(
            &self,
            pty: &PtyManager,
            id: &str,
            mut spec: PtySpec,
            hooks: PtyHooks,
            reservation: Option<crate::pty::Reservation<'_>>,
            valid: &dyn Fn() -> Result<()>,
        ) -> Result<()> {
            self.commands.lock().unwrap().push(spec.args.clone());
            spec.program =
                crate::proc::resolve_program(if cfg!(windows) { "cmd.exe" } else { "sh" })
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
            spec.args = if cfg!(windows) {
                vec!["/d".into(), "/q".into()]
            } else {
                vec![]
            };
            SystemRetryIo.open(pty, id, spec, hooks, reservation, valid)
        }
    }

    // S-UB-13
    #[test]
    fn retry_checks_stop_at_spawn_dispatch() {
        check_retry_spawn_dispatch(false);
    }
    // S-UB-13
    #[test]
    fn retry_checks_wsl_at_spawn_dispatch() {
        check_retry_spawn_dispatch(true);
    }
    // S-UB-13
    #[test]
    fn retry_wsl_stopped_at_has_gate_ends_episode() {
        let f = restore_fixture();
        f.db.conn().execute_batch("UPDATE hosts SET kind='wsl', distro='ac-test-retry', target=NULL WHERE id='ssh:demo'; UPDATE sessions SET lost_reason=NULL;").unwrap();
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let transport = SystemRetryTransport(CommandRetryIo {
            stop_on_capture: true,
            ..Default::default()
        });
        f.runtime.retry_one_with(&f.id, &token, &transport);
        let plan = f.runtime.reconnect_plan(&f.id);
        let reason: Option<String> =
            f.db.conn()
                .query_row(
                    "SELECT lost_reason FROM sessions WHERE id=?1",
                    [&f.id],
                    |r| r.get(0),
                )
                .unwrap();
        f.runtime.begin_shutdown();
        assert!(transport.0.commands.lock().unwrap().is_empty());
        assert_eq!(reason.as_deref(), Some("wsl_stopped"));
        assert!(plan.is_none());
    }
    fn check_retry_spawn_dispatch(stop_wsl: bool) {
        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        if stop_wsl {
            f.db.conn().execute_batch("UPDATE hosts SET kind='wsl', distro='ac-test-retry', target=NULL WHERE id='ssh:demo'").unwrap();
        }
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let io = CommandRetryIo::default();
        let stopped = io.stopped.clone();
        let runtime = f.runtime.clone();
        let id = f.id.clone();
        *f.runtime.pty.before_spawn.lock().unwrap() = Some(Box::new(move |_| {
            if stop_wsl {
                stopped.store(true, std::sync::atomic::Ordering::Release);
            } else {
                runtime.session_reconnect_stop(id).unwrap();
            }
        }));
        f.runtime
            .retry_one_with(&f.id, &token, &SystemRetryTransport(io));
        let spawned = f.runtime.pty.is_alive(&f.id);
        f.runtime.begin_shutdown();
        if spawned {
            f.runtime.pty.kill(&f.id).unwrap();
        }
        assert!(
            !spawned,
            "PTY spawned after Stop or a stopped WSL running-list read"
        );
    }

    /// What lands in the retry at the chosen moment.
    #[derive(Clone, Copy, Debug)]
    enum Land {
        Stop,
        /// The clock of the episode checks passes the 30-minute deadline while the token stays in place.
        Expire,
        /// Another callback holds `retries`, and the distro stops while it holds it.
        DistroStopsUnderRetries,
    }
    struct RetryRun {
        spawned: bool,
        health_ran: bool,
        /// `remote_context` lookups the retry made.
        lookups: usize,
    }

    /// One retry of a dropped attach through the real command path (`start_remote_with_io`, the PTY manager, the health
    /// read through `read_via` + `HostGate::run_if`), with `land` landing when the `at`-th `remote_context` lookup returns
    /// (1-based; 0 never): the sync point of the wait a lookup can add.
    fn retry_run(wsl: bool, land: Land, at: usize) -> RetryRun {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        if wsl {
            f.db.conn().execute_batch("UPDATE hosts SET kind='wsl', distro='ac-test-retry', target=NULL WHERE id='ssh:demo'").unwrap();
        }
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let marker_dir = crate::testing::temp_dir();
        let marker = marker_dir.path().join("health-ran");
        let io = CommandRetryIo {
            marker: Some(marker.clone()),
            ..Default::default()
        };
        let stopped = io.stopped.clone();
        let lookups = Arc::new(AtomicUsize::new(0));
        // A weak handle: a hook that kept the runtime alive would keep its tick thread running after the test.
        let runtime = f.runtime.weak_self.clone();
        let id = f.id.clone();
        let counted = lookups.clone();
        *f.runtime.lookup_hook.lock().unwrap() = Some(Arc::new(move || {
            if counted.fetch_add(1, Ordering::SeqCst) + 1 != at {
                return;
            }
            let runtime = runtime.upgrade().unwrap();
            match land {
                Land::Stop => runtime.session_reconnect_stop(id.clone()).unwrap(),
                Land::Expire => runtime.clock_skew_s.store(1801, Ordering::Release),
                Land::DistroStopsUnderRetries => {
                    let (held, wait_held) = std::sync::mpsc::channel();
                    let stopped = stopped.clone();
                    std::thread::spawn(move || {
                        let retries = runtime.retries.lock().unwrap();
                        held.send(()).unwrap();
                        // Long enough for a retry that reads the list before it waits for `retries` to read it first.
                        std::thread::sleep(Duration::from_millis(300));
                        stopped.store(true, Ordering::Release);
                        drop(retries);
                    });
                    wait_held
                        .recv_timeout(Duration::from_secs(10))
                        .expect("the other callback never took `retries`");
                }
            }
        }));
        let transport = SystemRetryTransport(io);
        f.runtime.retry_one_with(&f.id, &token, &transport);
        let spawned = f.runtime.pty.is_alive(&f.id);
        let run = RetryRun {
            spawned,
            health_ran: marker.exists(),
            lookups: lookups.load(Ordering::SeqCst),
        };
        f.runtime.begin_shutdown();
        if spawned {
            f.runtime.pty.kill(&f.id).unwrap();
        }
        run
    }

    /// The lookups an undisturbed retry makes: the last one is the wait right before the spawn.
    fn lookups_before_open(wsl: bool) -> usize {
        let run = retry_run(wsl, Land::Stop, 0);
        assert!(
            run.spawned && run.health_ran,
            "an undisturbed retry attaches and reads the health"
        );
        run.lookups
    }

    // S-UB-13
    #[test]
    fn retry_stop_or_expiry_in_last_lookup_never_spawns() {
        let last = lookups_before_open(false);
        for land in [Land::Stop, Land::Expire] {
            let run = retry_run(false, land, last);
            assert!(
                !run.spawned,
                "PTY spawned although {land:?} landed while the last lookup before it waited"
            );
            assert!(!run.health_ran, "health read after {land:?}");
        }
    }

    // S-UB-13
    #[test]
    fn retry_distro_stopped_while_another_callback_holds_retries_never_spawns() {
        let last = lookups_before_open(true);
        let run = retry_run(true, Land::DistroStopsUnderRetries, last);
        assert!(
            !run.spawned,
            "PTY spawned on a WSL read taken before the wait for `retries`, after the distro was reported stopped"
        );
        assert!(!run.health_ran);
    }

    // S-UB-13
    #[test]
    fn retry_health_read_rechecks_episode_when_the_gate_admits_it() {
        use crate::hosts::gate::Priority;
        use std::sync::mpsc;
        for land in [Land::Stop, Land::Expire] {
            let f = restore_fixture();
            f.db.conn()
                .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
                .unwrap();
            drop_attach(&f);
            let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
            let marker_dir = crate::testing::temp_dir();
            let marker = marker_dir.path().join("health-ran");
            let transport = SystemRetryTransport(CommandRetryIo {
                marker: Some(marker.clone()),
                ..Default::default()
            });
            let gate = &transport.0.gate;
            std::thread::scope(|scope| {
                // Four running commands fill the host: the health read waits for admission. The releases are dropped
                // on any panic, so the scope never hangs.
                let (started, all_started) = mpsc::channel();
                let mut releases = Vec::new();
                for _ in 0..4 {
                    let (release, wait) = mpsc::channel::<()>();
                    releases.push(release);
                    let started = started.clone();
                    scope.spawn(move || {
                        gate.run_with("ssh:demo", Priority::User, None, || {
                            started.send(()).unwrap();
                            let _ = wait.recv();
                        })
                    });
                }
                for _ in 0..4 {
                    all_started.recv_timeout(Duration::from_secs(10)).unwrap();
                }
                let retry = scope.spawn(|| f.runtime.retry_one_with(&f.id, &token, &transport));
                let deadline = Instant::now() + Duration::from_secs(10);
                while gate.users("ssh:demo") == 0 {
                    assert!(
                        Instant::now() < deadline,
                        "the health read never queued at the gate"
                    );
                    std::thread::sleep(Duration::from_millis(1));
                }
                match land {
                    Land::Stop => f.runtime.session_reconnect_stop(f.id.clone()).unwrap(),
                    Land::Expire => f
                        .runtime
                        .clock_skew_s
                        .store(1801, std::sync::atomic::Ordering::Release),
                    Land::DistroStopsUnderRetries => unreachable!(),
                }
                // The four finish: the gate admits the waiting health read.
                drop(releases);
                retry.join().unwrap();
            });
            let spawned = f.runtime.pty.is_alive(&f.id);
            let ran = marker.exists();
            f.runtime.begin_shutdown();
            if spawned {
                f.runtime.pty.kill(&f.id).unwrap();
            }
            assert!(spawned, "the PTY was open before {land:?} landed");
            assert!(
                !ran,
                "health command ran although {land:?} landed before the gate admitted it"
            );
        }
    }

    // S-UB-13
    #[test]
    fn exit_callback_after_setting_off_makes_no_episode() {
        let f = restore_fixture();
        let session = f.sessions.get(&f.id).unwrap();
        let tracker = ActivityTracker::for_session(session.agent, None);
        let run = tracker.run.clone();
        f.runtime
            .trackers
            .lock()
            .unwrap()
            .insert(f.id.clone(), tracker);
        f.runtime
            .remote_runs
            .lock()
            .unwrap()
            .insert(f.id.clone(), (HostKind::Ssh, session));
        let (read, callback_read) = std::sync::mpsc::channel();
        let failure = Arc::new(Mutex::new(None::<&str>));
        let seen = failure.clone();
        let runtime = f.runtime.weak_self.clone();
        // The callback stops right after it read `true` and goes on only once the saved setting is off.
        *f.runtime.after_reconnect_read.lock().unwrap() = Some(Box::new(move || {
            read.send(()).unwrap();
            let runtime = runtime.upgrade().unwrap();
            // Read under the lock "setting off" takes to clear the episodes, or a stale `true` outlives the clear.
            if !matches!(
                runtime.retries.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ) {
                *seen.lock().unwrap() = Some("auto_reconnect was read without holding `retries`");
                return;
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            while runtime.settings.get().unwrap().hosts_ops.auto_reconnect {
                if Instant::now() >= deadline {
                    *seen.lock().unwrap() =
                        Some("the saved auto_reconnect=false was never observed within 10 s");
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }));
        let (runtime, id) = (f.runtime.clone(), f.id.clone());
        let callback =
            std::thread::spawn(move || runtime.process_exited(&id, &run, false, Some(255)));
        callback_read.recv_timeout(Duration::from_secs(10)).unwrap();
        let settings = f.runtime.settings.clone();
        let save = std::thread::spawn(move || {
            settings
                .set(crate::model::SettingsPatch {
                    hosts_ops: Some(crate::settings_blocks::HostsOpsSettings {
                        auto_reconnect: false,
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .unwrap();
        });
        callback.join().unwrap();
        save.join().unwrap();
        let plan = f.runtime.reconnect_plan(&f.id);
        f.runtime.begin_shutdown();
        if let Some(failure) = *failure.lock().unwrap() {
            panic!("{failure}");
        }
        assert!(
            plan.is_none(),
            "the exit callback made an episode from a stale auto_reconnect=true"
        );
    }

    // S-UB-13
    #[test]
    fn retry_stopped_wsl_is_lost_and_unreadable_list_is_transient() {
        for list in [Some(vec!["other".into()]), None] {
            let f = restore_fixture();
            f.db.conn().execute_batch("UPDATE hosts SET kind='wsl', distro='ac-test-retry', target=NULL WHERE id='ssh:demo'; UPDATE sessions SET lost_reason=NULL;").unwrap();
            drop_attach(&f);
            let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
            let transport = PretendRetry {
                running_list: Some(list.clone()),
                ..Default::default()
            };
            f.runtime.retry_one_with(&f.id, &token, &transport);
            let plan = f.runtime.reconnect_plan(&f.id);
            let reason: Option<String> =
                f.db.conn()
                    .query_row(
                        "SELECT lost_reason FROM sessions WHERE id=?1",
                        [&f.id],
                        |r| r.get(0),
                    )
                    .unwrap();
            f.runtime.begin_shutdown();
            assert!(
                transport.calls.lock().unwrap().is_empty(),
                "stopped or unreadable WSL list must run no command"
            );
            assert_eq!(reason.as_deref(), list.as_ref().map(|_| "wsl_stopped"));
            assert_eq!(plan.is_some(), list.is_none());
        }
    }

    // S-UB-13
    #[test]
    fn retry_records_only_its_session_boot() {
        let f = restore_fixture();
        let health = crate::hosts::health::parse_health(include_str!(
            "../../../../fixtures/protocol/ubuntu/health-2404.txt"
        ))
        .unwrap();
        let expected = format!("-/{}", health.boot_id.unwrap());
        // The same previously observed host boot avoids real loss-detection I/O
        // even when the old, host-wide save path is used in the regression run.
        f.db.conn()
            .execute(
                "INSERT INTO host_boots(host_id, boot_id, read_at) VALUES('ssh:demo', ?1, '42')",
                [&expected],
            )
            .unwrap();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        f.runtime.retry_one_with(
            &f.id,
            &token,
            &SystemRetryTransport(CommandRetryIo::default()),
        );
        let host_read_at: String =
            f.db.conn()
                .query_row(
                    "SELECT read_at FROM host_boots WHERE host_id='ssh:demo'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
        let boot: Option<String> =
            f.db.conn()
                .query_row("SELECT boot_id FROM sessions WHERE id=?1", [&f.id], |r| {
                    r.get(0)
                })
                .unwrap();
        f.runtime.begin_shutdown();
        f.runtime.pty.kill(&f.id).unwrap();
        assert_eq!(boot, Some(expected));
        assert_eq!(
            host_read_at, "42",
            "an attach must not publish a host-wide health read"
        );
    }

    // S-UB-13
    #[test]
    fn retry_exit_after_stop_does_not_start_episode() {
        unconfirmed_exit_after_episode_ends(false);
    }

    // S-UB-13
    #[test]
    fn retry_exit_after_expiry_does_not_restart_deadline() {
        unconfirmed_exit_after_episode_ends(true);
    }

    fn unconfirmed_exit_after_episode_ends(expire: bool) {
        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        f.runtime.retry_one_with(
            &f.id,
            &token,
            &PretendRetry {
                keep_open: true,
                ..Default::default()
            },
        );
        let run = f.runtime.trackers.lock().unwrap()[&f.id].run.clone();
        if expire {
            let dropped = f.runtime.retries.lock().unwrap()[&f.id].dropped;
            f.runtime.retry_tick(dropped + Duration::from_secs(1800));
        } else {
            f.runtime.session_reconnect_stop(f.id.clone()).unwrap();
        }
        f.runtime.process_exited(&f.id, &run, false, Some(255));
        let restarted = f.runtime.reconnect_plan(&f.id).is_some();
        f.runtime.begin_shutdown();
        f.runtime.pty.kill(&f.id).unwrap();
        assert!(!restarted, "dead retry callback created another episode");
    }

    // S-UB-13
    #[test]
    fn auto_reconnect_transport_drop_table() {
        for kind in [HostKind::Ssh, HostKind::Wsl, HostKind::Docker] {
            for code in [None, Some(0), Some(1), Some(255)] {
                let f = restore_fixture();
                let session = f.sessions.get(&f.id).unwrap();
                let tracker = ActivityTracker::for_session(session.agent, None);
                let run = tracker.run.clone();
                f.runtime
                    .trackers
                    .lock()
                    .unwrap()
                    .insert(f.id.clone(), tracker);
                f.runtime
                    .remote_runs
                    .lock()
                    .unwrap()
                    .insert(f.id.clone(), (kind, session));
                f.db.conn()
                    .execute("UPDATE hosts SET enabled=0 WHERE id='ssh:demo'", [])
                    .unwrap();
                f.runtime.process_exited(&f.id, &run, false, code);
                let actual = f.runtime.reconnect_plan(&f.id).is_some();
                f.runtime.begin_shutdown();
                let expected = (kind == HostKind::Ssh && code == Some(255))
                    || (kind == HostKind::Wsl && code.is_some_and(|c| c != 0));
                assert_eq!(actual, expected, "kind={kind:?}, code={code:?}");
            }
        }
    }

    #[derive(Default)]
    struct PretendRetry {
        calls: Mutex<Vec<&'static str>>,
        targets: Mutex<Vec<String>>,
        missing: bool,
        instant_exit: bool,
        keep_open: bool,
        boot: crate::hosts::boot::BootId,
        running_list: Option<Option<Vec<String>>>,
    }
    impl RetryTransport for PretendRetry {
        fn running(&self, host: &Host) -> Option<bool> {
            match &self.running_list {
                Some(names) => names.as_ref().map(|names| {
                    crate::monitor::remote::may_probe(host.distro.as_deref().unwrap(), names)
                }),
                None => Some(true),
            }
        }
        fn missing_boot(&self, _: &Host) -> (crate::hosts::boot::BootId, bool) {
            (self.boot.clone(), false)
        }
        fn has(
            &self,
            context: &RemoteTerminalContext,
            session: &Session,
            valid: &dyn Fn() -> Result<()>,
        ) -> Result<bool> {
            valid()?;
            let words = remote_words(&context.host, session, RemoteTerminalAction::Has, None)?;
            self.targets
                .lock()
                .unwrap()
                .push(words.last().unwrap().clone());
            self.calls.lock().unwrap().push("has-session");
            remote_has_result(
                crate::proc::Captured {
                    success: !self.missing,
                    stdout: String::new(),
                    stderr: if self.missing {
                        "can't find session: ac-00000001".into()
                    } else {
                        String::new()
                    },
                },
                Some(if self.missing { 1 } else { 0 }),
                &|| Ok(()),
            )
        }
        fn attach(
            &self,
            runtime: &TerminalRuntime,
            context: &RemoteTerminalContext,
            session: &Session,
            valid: &dyn Fn() -> Result<()>,
        ) -> Result<()> {
            valid()?;
            let words = remote_words(&context.host, session, RemoteTerminalAction::Attach, None)?;
            self.targets
                .lock()
                .unwrap()
                .push(words.last().unwrap().clone());
            self.calls.lock().unwrap().push("attach-session");
            if self.instant_exit || self.keep_open {
                let mut tracker = ActivityTracker::for_session(session.agent, None);
                tracker.retry_episode = runtime
                    .retries
                    .lock()
                    .unwrap()
                    .get(&session.id)
                    .map(|retry| (retry.token.clone(), retry.confirmed.clone()));
                let run = tracker.run.clone();
                runtime
                    .trackers
                    .lock()
                    .unwrap()
                    .insert(session.id.clone(), tracker);
                runtime
                    .remote_runs
                    .lock()
                    .unwrap()
                    .insert(session.id.clone(), (HostKind::Ssh, session.clone()));
                let (done, exited) = std::sync::mpsc::channel();
                let weak = runtime.weak_self.clone();
                let id = session.id.clone();
                let (program, args) = if cfg!(windows) {
                    (
                        "cmd.exe",
                        if self.instant_exit {
                            vec!["/d".into(), "/c".into(), "exit 255".into()]
                        } else {
                            vec!["/d".into(), "/q".into()]
                        },
                    )
                } else {
                    (
                        "sh",
                        if self.instant_exit {
                            vec!["-c".into(), "exit 255".into()]
                        } else {
                            vec![]
                        },
                    )
                };
                runtime.pty.open(
                    &session.id,
                    PtySpec {
                        program: crate::proc::resolve_program(program)
                            .unwrap()
                            .to_string_lossy()
                            .into_owned(),
                        args,
                        cwd: std::env::temp_dir(),
                        env: vec![],
                        env_remove: Vec::new(),
                        cols: 80,
                        rows: 24,
                    },
                    PtyHooks {
                        on_bytes: Box::new(|_| {}),
                        on_exit: Box::new(move |code| {
                            if let Some(runtime) = weak.upgrade() {
                                runtime.process_exited(&id, &run, false, code);
                            }
                            let _ = done.send(code);
                        }),
                    },
                )?;
                if self.instant_exit {
                    assert_eq!(
                        exited.recv_timeout(Duration::from_secs(5)).unwrap(),
                        Some(255)
                    );
                }
            }
            Ok(())
        }
    }
    // S-UB-13
    #[test]
    fn backoff_5_15_30_60_then_60_until_30min() {
        for (attempt, seconds) in [5, 15, 30, 60, 60, 60].into_iter().enumerate() {
            assert_eq!(
                next_delay(attempt as u32, Duration::ZERO),
                Some(Duration::from_secs(seconds))
            );
        }
        assert_eq!(
            next_delay(u32::MAX, Duration::from_secs(1799)),
            Some(Duration::from_secs(60))
        );
        assert_eq!(next_delay(0, Duration::from_secs(1800)), None);
        let f = restore_fixture();
        drop_attach(&f);
        let dropped = f.runtime.retries.lock().unwrap()[&f.id].dropped;
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let transport = PretendRetry {
            instant_exit: true,
            ..Default::default()
        };
        for attempt in 1..6 {
            // A locally successful open whose exit callback immediately reports 255.
            f.runtime.retry_one_with(&f.id, &token, &transport);
            let retries = f.runtime.retries.lock().unwrap();
            assert_eq!(retries[&f.id].attempt, attempt);
            assert_eq!(retries[&f.id].dropped, dropped);
            let remaining = retries[&f.id].due.saturating_duration_since(Instant::now());
            let expected = next_delay(attempt, Duration::ZERO).unwrap();
            assert!(remaining <= expected && remaining > expected - Duration::from_secs(1));
        }
        f.runtime.retry_tick(dropped + Duration::from_secs(1800));
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        f.runtime.begin_shutdown();
    }

    // S-UB-13
    #[test]
    fn reconnect_stop_does_not_wait_for_session_lock() {
        let f = restore_fixture();
        drop_attach(&f);
        let operation = f.runtime.operation(&f.id);
        let held = operation.lock().unwrap();
        let runtime = f.runtime.clone();
        let id = f.id.clone();
        let (done, received) = std::sync::mpsc::channel();
        let stop =
            std::thread::spawn(move || done.send(runtime.session_reconnect_stop(id)).unwrap());
        let result = received.recv_timeout(Duration::from_millis(200));
        drop(held);
        stop.join().unwrap();
        assert!(result.is_ok(), "stop waited for the retry's session lock");
        f.runtime.begin_shutdown();
    }

    // S-UB-13
    #[test]
    fn clean_detach_does_not_start_retry() {
        let f = restore_fixture();
        // Make the post-detach completion probe unavailable without invoking a real host.
        f.db.conn()
            .execute("UPDATE hosts SET enabled=0 WHERE id='ssh:demo'", [])
            .unwrap();
        drop_attach_with_code(&f, 0);
        assert_eq!(
            f.sessions.get(&f.id).unwrap().state,
            SessionState::Disconnected
        );
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        f.runtime.begin_shutdown();
    }

    // S-UB-13
    #[test]
    fn retry_cancelled_while_waiting_for_gate_never_attaches() {
        use crate::hosts::gate::{HostGate, Priority};
        struct GatedRetry {
            gate: Arc<HostGate>,
            entered: std::sync::mpsc::Sender<()>,
            transport: Arc<PretendRetry>,
        }
        impl RetryTransport for GatedRetry {
            fn has(
                &self,
                c: &RemoteTerminalContext,
                s: &Session,
                valid: &dyn Fn() -> Result<()>,
            ) -> Result<bool> {
                self.entered.send(()).unwrap();
                self.gate
                    .run_with(&c.host.id, Priority::User, None, || {
                        self.transport.has(c, s, valid)
                    })
                    .unwrap()
            }
            fn attach(
                &self,
                r: &TerminalRuntime,
                c: &RemoteTerminalContext,
                s: &Session,
                valid: &dyn Fn() -> Result<()>,
            ) -> Result<()> {
                self.transport.attach(r, c, s, valid)
            }
        }
        for cancel in [0, 1, 2] {
            let f = restore_fixture();
            f.db.conn()
                .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
                .unwrap();
            drop_attach(&f);
            let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
            let gate = Arc::new(HostGate::default());
            let (entered, waiting) = std::sync::mpsc::channel();
            let transport = Arc::new(PretendRetry::default());
            let gated = GatedRetry {
                gate: gate.clone(),
                entered,
                transport: transport.clone(),
            };
            let mut releases: Vec<std::sync::mpsc::Sender<()>> = Vec::new();
            let mut occupants = Vec::new();
            for _ in 0..4 {
                let (release, wait) = std::sync::mpsc::channel();
                let (started, ready) = std::sync::mpsc::channel();
                releases.push(release);
                let gate = gate.clone();
                occupants.push(std::thread::spawn(move || {
                    gate.run_with("ssh:demo", Priority::User, None, || {
                        started.send(()).unwrap();
                        let _ = wait.recv();
                    });
                }));
                ready.recv().unwrap();
            }
            let runtime = f.runtime.clone();
            let id = f.id.clone();
            let retry = std::thread::spawn(move || runtime.retry_one_with(&id, &token, &gated));
            waiting.recv().unwrap();
            match cancel {
                0 => f.runtime.session_reconnect_stop(f.id.clone()).unwrap(),
                1 => {
                    f.runtime
                        .settings
                        .set(crate::model::SettingsPatch {
                            hosts_ops: Some(crate::settings_blocks::HostsOpsSettings {
                                auto_reconnect: false,
                                ..Default::default()
                            }),
                            ..Default::default()
                        })
                        .unwrap();
                }
                _ => f.runtime.begin_shutdown(),
            }
            assert!(f.runtime.reconnect_plan(&f.id).is_none());
            drop(releases);
            for occupant in occupants {
                occupant.join().unwrap();
            }
            retry.join().unwrap();
            assert!(transport.calls.lock().unwrap().is_empty());
            f.runtime.begin_shutdown();
        }
    }

    #[cfg(windows)]
    #[test]
    fn three_sessions_on_one_ssh_host() {
        let f = restore_fixture();
        let rt = &f.runtime;
        let mut terminal = rt.settings.get().unwrap().terminal;
        terminal.max_terminals = 3;
        rt.settings
            .set(crate::model::SettingsPatch {
                terminal: Some(terminal),
                ..Default::default()
            })
            .unwrap();
        f.db.conn().execute_batch(
            "UPDATE sessions SET lost_reason=NULL;
             INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
             SELECT '019a9c20-1234-7000-8000-000000000002',project_id,worktree_id,host_id,'two',creature,'codex',mode,state,created_at,updated_at FROM sessions
             UNION ALL
             SELECT '019a9c20-1234-7000-8000-000000000003',project_id,worktree_id,host_id,'three',creature,'blank',mode,state,created_at,updated_at FROM sessions;",
        ).unwrap();
        let transport = SystemRetryTransport(CommandRetryIo::default());
        let ids = [
            f.id.as_str(),
            "019a9c20-1234-7000-8000-000000000002",
            "019a9c20-1234-7000-8000-000000000003",
        ];
        // Fake the detached create at the guarded command boundary. The attach uses
        // the real PTY and exit callback with a local stand-in for each SSH client.
        for (id, tool) in ids.into_iter().zip(["claude", "codex", "shell"]) {
            let session = f.sessions.get(id).unwrap();
            let context = rt.remote_context(&session).unwrap().unwrap();
            assert_eq!(context.host.id, "ssh:demo");
            let (program, args) =
                guarded_remote_argv(&context, &session, RemoteTerminalAction::New).unwrap();
            transport
                .0
                .capture(&context.host, &program, &args, &|| Ok(()))
                .unwrap();
            // The fake attach adapter requires a live episode even for the initial client.
            let mut initial = Retry::new(Instant::now());
            initial.busy = true;
            let token = initial.token.clone();
            rt.retries.lock().unwrap().insert(id.into(), initial);
            rt.retry_one_with(id, &token, &transport);
            assert!(rt.pty.is_alive(id));
            let commands = transport.0.commands.lock().unwrap();
            let create = commands[commands.len() - 3].last().unwrap();
            let name = format!("ac-{}", &id[28..]);
            assert!(create.contains(&format!("'new-session' '-d' '-s' '{name}'")));
            assert!(create.contains(&format!("'sh' '{tool}'")));
            let attach = commands.last().unwrap().last().unwrap();
            assert!(attach.contains(&format!("'attach-session' '-t' '={name}'")));
            assert!([create, attach]
                .iter()
                .all(|cmd| cmd.contains(&format!("'ac-{id}'"))));
        }
        assert_eq!(rt.pty.list().len(), 3);
        rt.retry_tick(Instant::now() + Duration::from_secs(3));
        assert!(rt.retries.lock().unwrap().is_empty());
        let progress = |phase: &str| {
            for (index, id) in ids.iter().enumerate() {
                // The caret disappears only when the shell executes the input.
                rt.pty
                    .write(id, &format!("echo {phase}^done{index}\r"))
                    .unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(5);
            for (index, id) in ids.iter().enumerate() {
                let marker = format!("{phase}done{index}");
                loop {
                    let output = rt.pty.backlog_tail(id, 4096).unwrap();
                    if output.contains(&marker) {
                        if phase == "after" {
                            assert!(!output.contains("beforedone"));
                            assert!(!output.contains("unsent"));
                        }
                        break;
                    }
                    assert!(Instant::now() < deadline, "no output from client {index}");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        progress("before");
        let drop_clients = |clients: &[&str]| {
            for id in clients {
                rt.pty.write(id, "exit 255\r").unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(4);
            for &id in clients {
                loop {
                    if let Some(retry) = rt.retries.lock().unwrap().get_mut(id) {
                        // Drive the retry ourselves so the timer never dispatches real SSH.
                        retry.busy = true;
                        break;
                    }
                    assert!(Instant::now() < deadline, "no retry after transport drop");
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert_eq!(
                    f.sessions.get(id).unwrap().state,
                    SessionState::Disconnected
                );
            }
        };
        drop_clients(&ids);
        assert!(rt.pty.list().is_empty());
        for id in ids {
            assert!(rt.pty.write(id, "echo unsent\r").is_err());
            let token = rt.retries.lock().unwrap()[id].token.clone();
            rt.retry_one_with(id, &token, &transport);
        }
        assert_eq!(rt.pty.list().len(), 3);
        progress("after");
        {
            let commands = transport.0.commands.lock().unwrap();
            assert_eq!(commands.len(), 15);
            for (i, pair) in commands[9..].chunks_exact(2).enumerate() {
                let initial = commands[3 * i + 2].last().unwrap();
                let check = pair[0].last().unwrap();
                assert!(check.contains("'has-session'"));
                assert!(check.contains(&format!("'ac-{}'", ids[i])));
                assert!(check.contains(&format!("'=ac-{}'", &ids[i][28..])));
                assert!(pair[1].last().unwrap() == initial);
                assert!(pair
                    .iter()
                    .flatten()
                    .all(|arg| !arg.contains("new-session")));
            }
        }
        rt.retry_tick(Instant::now() + Duration::from_secs(3));
        drop_clients(&ids[..1]);
        let missing = PretendRetry {
            missing: true,
            ..Default::default()
        };
        let token = rt.retries.lock().unwrap()[&f.id].token.clone();
        rt.retry_one_with(&f.id, &token, &missing);
        assert_eq!(*missing.calls.lock().unwrap(), ["has-session"]);
        assert_eq!(f.sessions.get(&f.id).unwrap().state, SessionState::Exited);
        assert!(rt.reconnect_plan(&f.id).is_none());
        assert!(!rt.pty.is_alive(&f.id));
        rt.begin_shutdown();
        for id in &ids[1..] {
            assert!(rt.pty.is_alive(id));
            rt.pty.kill(id).unwrap();
        }
    }

    // S-UB-13
    #[test]
    fn auto_reconnect_attach_only() {
        let f = restore_fixture();
        // A durable disconnected row (or an uncertain create) never starts a retry.
        f.runtime.retry_tick(Instant::now());
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        drop_attach(&f);
        assert_eq!(f.runtime.reconnect_plan(&f.id).unwrap().attempt, 0);
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let transport = SystemRetryTransport(CommandRetryIo::default());
        f.runtime.retry_one_with(&f.id, &token, &transport);
        let commands = transport.0.commands.lock().unwrap();
        assert_eq!(commands.len(), 2, "exactly has-session then attach-session");
        for (args, verb) in commands.iter().zip(["has-session", "attach-session"]) {
            let text = args.last().unwrap();
            let prefix = if verb == "attach-session" {
                "'set-option' '-g' 'prefix' 'None' ';' "
            } else {
                ""
            };
            let expected = format!(
                "'tmux' '-L' 'ac-{}' {prefix}'{verb}' '-t' '=ac-00000001'",
                f.id
            );
            assert!(
                text.contains(&expected),
                "isolated socket, exact target and retry verb"
            );
            assert!(
                !text.contains("new-session"),
                "retry must never create a session"
            );
        }
        drop(commands);
        f.runtime.begin_shutdown();
        f.runtime.pty.kill(&f.id).unwrap();

        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        let transport = PretendRetry {
            keep_open: true,
            ..Default::default()
        };
        f.runtime.retry_one_with(&f.id, &token, &transport);
        let opened = f.runtime.retries.lock().unwrap()[&f.id].opened.unwrap();
        f.runtime.retry_tick(opened + Duration::from_secs(1));
        assert!(f.runtime.reconnect_plan(&f.id).is_some());
        f.runtime.retry_tick(opened + Duration::from_secs(2));
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        f.runtime.begin_shutdown();
        f.runtime.pty.kill(&f.id).unwrap();
    }

    // S-UB-13
    #[test]
    fn stops_when_tmux_gone_or_user_stops() {
        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
            .unwrap();
        let transport = PretendRetry {
            missing: true,
            ..Default::default()
        };
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        f.runtime.session_reconnect_stop(f.id.clone()).unwrap();
        f.runtime.retry_one_with(&f.id, &token, &transport);
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        assert!(!f.runtime.pty.is_alive(&f.id));
        drop_attach(&f);
        let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
        // A not-found reply must end this previously non-lost session.
        f.runtime.retry_one_with(&f.id, &token, &transport);
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        assert!(!f.runtime.pty.is_alive(&f.id));
        assert_eq!(*transport.calls.lock().unwrap(), ["has-session"]);
        assert_eq!(f.sessions.get(&f.id).unwrap().state, SessionState::Exited);
        f.runtime.begin_shutdown();
        for rebooted in [false, true] {
            let f = restore_fixture();
            f.db.conn()
                .execute("UPDATE sessions SET lost_reason=NULL WHERE id=?1", [&f.id])
                .unwrap();
            let old = crate::hosts::boot::BootId {
                windows: None,
                linux: Some("old-boot".into()),
            };
            crate::db::sessions::set_boot_id(&f.db.conn(), &f.id, &old).unwrap();
            let transport = PretendRetry {
                missing: true,
                boot: if rebooted {
                    crate::hosts::boot::BootId {
                        windows: None,
                        linux: Some("new-boot".into()),
                    }
                } else {
                    old
                },
                ..Default::default()
            };
            drop_attach(&f);
            assert!(!f.sessions.remote_is_lost(&f.id).unwrap());
            let token = f.runtime.retries.lock().unwrap()[&f.id].token.clone();
            f.runtime.retry_one_with(&f.id, &token, &transport);
            assert!(f.runtime.reconnect_plan(&f.id).is_none());
            assert_eq!(f.sessions.remote_is_lost(&f.id).unwrap(), rebooted);
            assert_eq!(*transport.calls.lock().unwrap(), ["has-session"]);
            if !rebooted {
                assert_eq!(f.sessions.get(&f.id).unwrap().state, SessionState::Exited);
            }
            f.runtime.begin_shutdown();
        }
    }

    // S-UB-13
    #[test]
    fn never_after_restart() {
        let f = restore_fixture();
        drop_attach(&f);
        assert!(f.runtime.reconnect_plan(&f.id).is_some());
        let stored = crate::db::sessions::get(&f.db.conn(), &f.id).unwrap();
        assert!(stored.reconnect.is_none());
        f.runtime.begin_shutdown();
        let restarted = TerminalRuntime::new(f.runtime.pty.clone(), f.runtime.settings.clone());
        restarted.set_reporter(f.sessions.clone());
        restarted.retry_tick(Instant::now());
        assert!(restarted.reconnect_plan(&f.id).is_none());
        assert_eq!(
            f.sessions.get(&f.id).unwrap().state,
            SessionState::Disconnected
        );
        restarted.begin_shutdown();
    }

    // S-UB-13
    #[test]
    fn setting_off_no_retry() {
        let f = restore_fixture();
        let defaults = f.runtime.settings.get().unwrap();
        assert!(defaults.hosts_ops.auto_reconnect && defaults.terminal.select_without_shift);
        f.runtime
            .settings
            .set(crate::model::SettingsPatch {
                hosts_ops: Some(crate::settings_blocks::HostsOpsSettings {
                    auto_reconnect: false,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        drop_attach(&f);
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        // Disabling the block also cancels a retry already waiting.
        f.runtime
            .retries
            .lock()
            .unwrap()
            .insert(f.id.clone(), Retry::new(Instant::now()));
        f.runtime.retry_tick(Instant::now());
        assert!(f.runtime.reconnect_plan(&f.id).is_none());
        assert!(
            !SettingsService::new(f.db.clone(), crate::events::RecordingSink::new())
                .get()
                .unwrap()
                .hosts_ops
                .auto_reconnect
        );
        f.runtime.begin_shutdown();
    }

    fn drop_attach(f: &RestoreFixture) {
        drop_attach_with_code(f, 255);
    }

    fn drop_attach_with_code(f: &RestoreFixture, code: i32) {
        let session = f.sessions.get(&f.id).unwrap();
        let tracker = ActivityTracker::for_session(session.agent, None);
        let run = tracker.run.clone();
        f.runtime
            .trackers
            .lock()
            .unwrap()
            .insert(f.id.clone(), tracker);
        f.runtime
            .remote_runs
            .lock()
            .unwrap()
            .insert(f.id.clone(), (HostKind::Ssh, session));
        f.runtime.process_exited(&f.id, &run, false, Some(code));
    }

    use super::*;
    use crate::model::{SessionState, WorkStatus};

    #[cfg(windows)]
    #[test]
    fn a_terminal_tab_shell_exit_emits_term_ended_with_its_code() {
        use crate::events::{CoreEvent, RecordingSink};
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput, TabKind, TabTarget};
        use crate::sessions::runtime::NoopRuntime;

        let data = tempfile::tempdir().unwrap();
        let sink = RecordingSink::new();
        let core = crate::Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime))
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                ..Default::default()
            })
            .unwrap();
        let tab = core
            .tabs_open(TabTarget {
                session_id: session.id,
                kind: TabKind::Terminal,
                target: None,
                shell: Some("cmd".into()),
            })
            .unwrap()
            .tabs
            .pop()
            .unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..2 {
            let tx = tx.clone();
            core.term_open(
                &tab.id,
                120,
                30,
                Box::new(move |output| tx.send(output).is_ok()),
                Box::new(|| {}),
            )
            .unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut output = String::new();
        while !output.contains('>') {
            output.push_str(
                &rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .expect("the shell shows its prompt"),
            );
        }
        core.term_write(&tab.id, "exit 37\r").unwrap();

        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let ended: Vec<_> = sink
                .events()
                .into_iter()
                .filter(|event| matches!(event, CoreEvent::TermEnded { .. }))
                .collect();
            if let [event] = ended.as_slice() {
                assert_eq!(event.name(), "term-ended");
                assert_eq!(
                    event.payload(),
                    serde_json::json!({ "tab_id": tab.id, "code": 37 })
                );
                break;
            }
            assert!(ended.is_empty(), "multiple events for one shell: {ended:?}");
            assert!(
                Instant::now() < deadline,
                "the shell's exit was not reported"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A lead and its terminal worker (Claude), on a runtime that starts nothing.
    fn hold_worker_rig() -> (crate::testing::TestDir, crate::Core, Session) {
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput, PermissionMode};
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    mode: SessionMode::Terminal,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        (data, core, worker)
    }

    #[cfg(windows)]
    #[test]
    fn m33_unhosted_blocks_automated_input() {
        use std::sync::mpsc;
        struct Sink(mpsc::Sender<Vec<u8>>);
        impl std::io::Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.send(bytes.to_vec()).unwrap();
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (_data, core, mut worker) = hold_worker_rig();
        let id = &worker.id;
        worker.state = SessionState::WaitingInput;
        core.pty
            .open(
                id,
                PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: _data.path().into(),
                    env: vec![],
                    env_remove: vec![],
                    cols: 80,
                    rows: 24,
                },
                PtyHooks::none(),
            )
            .unwrap();
        let (tx, rx) = mpsc::channel();
        core.pty.writer_for_test(id, Box::new(Sink(tx)));
        let runtime = &core.terminal;
        runtime.test_terminal_worker(id, AgentKind::Claude, false);
        runtime.queue_team_task(id, "queued", None).unwrap();
        let before = core.sessions.transcript_tail(id, 100).unwrap().len();
        for (hosted, state) in [
            (None, SessionState::WaitingInput),
            (Some(false), SessionState::WaitingInput),
            (Some(true), SessionState::Working),
            (Some(true), SessionState::NeedsPermission),
        ] {
            {
                let mut map = runtime.trackers.lock().unwrap();
                let tracker = map.get_mut(id).unwrap();
                tracker.hosted = hosted;
                tracker.guard.output_seq += 1;
                tracker.guard.classify_idle();
                tracker.guard.state = state;
            }
            assert_eq!(
                runtime.send_text(&worker, "yes").unwrap_err().code(),
                ErrorCode::InputRefusedPrompt
            );
            runtime.test_tick(id);
            let map = runtime.trackers.lock().unwrap();
            let startup = map[id].worker.as_ref().unwrap();
            assert_eq!(startup.task.as_deref(), Some("queued"));
            assert!(startup.submitted.is_none() && !startup.taken);
        }
        assert_eq!(
            core.sessions.transcript_tail(id, 100).unwrap().len(),
            before
        );
        runtime.write(&worker, "focused").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), b"focused");
        assert!(runtime.send_text(&worker, "yes").is_err());
        let classify = || {
            let mut map = runtime.trackers.lock().unwrap();
            let tracker = map.get_mut(id).unwrap();
            tracker.guard.output_seq += 1;
            tracker.guard.classify_idle();
            tracker.worker.as_mut().unwrap().timing.paste_gap = Duration::ZERO;
        };
        classify();
        runtime.test_tick(id);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            b"\x1b[200~Task: queued\x1b[201~"
        );
        runtime.test_tick(id);
        assert!(rx.try_recv().is_err());
        classify();
        runtime.test_tick(id);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), b"\r");
        classify();
        runtime.send_text(&worker, "yes").unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            b"\x1b[200~yes\x1b[201~\r"
        );
        core.pty.kill(id).unwrap();
    }

    /// One look of the tick thread at the worker, with a writer that runs the gate and records what it writes.
    fn tick_recorded(core: &crate::Core, id: &str, ready: bool) -> Vec<String> {
        let mut writes = Vec::new();
        core.terminal.tick_worker(id, ready, |_, text, gate| {
            gate()?;
            writes.push(text.to_owned());
            Ok(())
        });
        writes
    }

    // S-UB-8
    #[test]
    fn hook_and_tracker_lock_orders_never_deadlock() {
        let (_data, core, worker) = hold_worker_rig();
        core.terminal
            .test_terminal_worker(&worker.id, AgentKind::Claude, true);
        let core = Arc::new(core);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let racer = core.clone();
        let id = worker.id.clone();
        std::thread::spawn(move || {
            // The other order: the trackers first (the tick, a PTY's exit), then the hook state.
            let trackers = racer.terminal.trackers.lock().unwrap();
            let hook = {
                let core = racer.clone();
                let id = id.clone();
                std::thread::spawn(move || {
                    crate::team::hooks::on_hook(
                        &core.team,
                        &id,
                        br#"{"hook_event_name":"UserPromptSubmit","prompt":"work"}"#,
                    )
                })
            };
            std::thread::sleep(Duration::from_millis(300));
            let _ = crate::team::hooks::is_ready(&racer.team, &id);
            drop(trackers);
            hook.join().unwrap();
            done_tx.send(()).unwrap();
        });
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("UserPromptSubmit and the tracker lock deadlocked");
    }

    // S-UB-8
    #[test]
    fn worker_waiting_for_trust_holds_no_permit() {
        let (_data, core, worker) = hold_worker_rig();
        let host = "ssh:maintenance-trust-wait";
        core.terminal
            .test_starting_worker(&worker.id, AgentKind::Claude);
        core.terminal
            .test_set_worker_hosts(&worker.id, vec![host.into()]);
        core.terminal
            .queue_team_task(&worker.id, "work", None)
            .unwrap();
        // The worker waits for its trust dialog, as long as it takes.
        for _ in 0..3 {
            assert!(tick_recorded(&core, &worker.id, false).is_empty());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tx.send(crate::hosts::maintenance::hold_for_op(host))
                .unwrap();
        });
        let hold = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("a worker that waits for trust kept the hold waiting");
        // Ready now, but held: not a byte, and the task waits.
        assert!(tick_recorded(&core, &worker.id, true).is_empty());
        drop(hold);
        assert_eq!(
            tick_recorded(&core, &worker.id, true),
            ["\x1b[200~Task: work\x1b[201~"]
        );
    }

    // S-UB-8
    #[test]
    fn submit_cap_releases_the_delivery_permit() {
        let (_data, core, worker) = hold_worker_rig();
        let host = "ssh:maintenance-submit-cap";
        core.terminal.set_team_timing(TeamTerminalTiming {
            paste_gap: Duration::ZERO,
            submit_cap: Duration::from_millis(50),
            ..Default::default()
        });
        core.terminal
            .test_terminal_worker(&worker.id, AgentKind::Claude, false);
        core.terminal
            .test_set_worker_hosts(&worker.id, vec![host.into()]);
        core.terminal
            .queue_team_task(&worker.id, "work", None)
            .unwrap();
        assert_eq!(tick_recorded(&core, &worker.id, true).len(), 1);
        assert_eq!(tick_recorded(&core, &worker.id, true), ["\r"]);
        // Pasted and entered, not taken up yet: the permit is held through the Enter.
        assert_eq!(crate::hosts::maintenance::active_permits(host), 1);
        std::thread::sleep(Duration::from_millis(80));
        tick_recorded(&core, &worker.id, true);
        assert_eq!(
            crate::hosts::maintenance::active_permits(host),
            0,
            "the cap must let the permit go"
        );
        // The UserPromptSubmit of a later task lets its permit go as well.
        core.terminal
            .queue_team_task(&worker.id, "more", None)
            .unwrap();
        tick_recorded(&core, &worker.id, true);
        tick_recorded(&core, &worker.id, true);
        assert_eq!(crate::hosts::maintenance::active_permits(host), 1);
        core.terminal.acknowledge_team_task(&worker.id);
        assert_eq!(crate::hosts::maintenance::active_permits(host), 0);
    }

    // S-UB-8
    #[test]
    fn quick_input_refused_for_held_host() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        let host = "ssh:maintenance-quick-input";
        let key = "host-quick:synthetic-input";
        core.terminal
            .quick
            .lock()
            .unwrap()
            .insert(key.into(), host.into());
        let hold = crate::hosts::maintenance::hold_for_op(host);
        assert!(
            matches!(core.terminal.quick_write(key, "private input"), Err(CoreError::Conflict(ref key)) if key == "host_maintenance")
        );
        drop(hold);
        assert!(core.terminal.owns_quick(key));
    }

    // S-UB-12
    #[test]
    fn new_session_sets_window_size_status_history() {
        let (host, session) = resume_fixture();
        let words = remote_words(&host, &session, RemoteTerminalAction::New, None).unwrap();
        for option in [
            ["set-option", "-g", "history-limit", "50000", ";"],
            ["set-option", "-g", "status", "off", ";"],
            ["set-window-option", "-g", "window-size", "latest", ";"],
            ["set-option", "-g", "prefix", "None", ";"],
        ] {
            assert!(words.windows(5).any(|w| w == option), "missing tmux option");
        }
        let history = words.iter().position(|w| w == "history-limit").unwrap();
        let create = words.iter().position(|w| w == "new-session").unwrap();
        assert!(history < create, "history limit must precede pane creation");
    }

    // S-RS-25
    #[test]
    fn app_tmux_takes_no_prefix_key() {
        let (host, session) = resume_fixture();
        let words = remote_words(&host, &session, RemoteTerminalAction::New, None).unwrap();
        let prefix = words
            .windows(5)
            .position(|w| w == ["set-option", "-g", "prefix", "None", ";"]);
        let create = words.iter().position(|w| w == "new-session").unwrap();
        assert!(
            prefix.is_some_and(|index| index < create),
            "the app must disable its prefix before creating a pane"
        );
        assert_eq!(
            remote_words(&host, &session, RemoteTerminalAction::Attach, None).unwrap(),
            [
                "-L",
                "ac-019a9c20-1234-7000-8000-12345678abcd",
                "set-option",
                "-g",
                "prefix",
                "None",
                ";",
                "attach-session",
                "-t",
                "=ac-5678abcd",
            ]
        );
    }

    // S-RS-25
    #[test]
    fn pane_shell_drops_the_app_tmux_variables() {
        let home = crate::testing::temp_dir();
        let bin = home.path().join("fake-bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(
            bin.join("getent"),
            "#!/bin/sh\nprintf 'fixture:x:1:1:fixture:/:/bin/sh\\n'\n",
        )
        .unwrap();
        let bin_text = bin.to_string_lossy();
        let output = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"bin="$(cygpath -u "$T_BIN" 2>/dev/null || printf '%s' "$T_BIN")"
PATH="$bin:$PATH"
unset SHELL
printf '%s\n' "$T_CHECK" | sh -c "$T_NATIVE" sh shell"#,
            &[
                ("T_BIN", &bin_text),
                ("T_NATIVE", NATIVE_EXEC),
                (
                    "T_CHECK",
                    r#"printf '%s\n' "${TMUX+set}" "${TMUX_PANE+set}""#,
                ),
                ("TMUX", "/tmp/ac-test/default,123,0"),
                ("TMUX_PANE", "%42"),
            ],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "\n\n");
    }

    // S-RS-26
    #[test]
    fn blank_pane_starts_the_users_login_shell() {
        let home = crate::testing::temp_dir();
        let bin = home.path().join("fake-bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(
            bin.join("getent"),
            "#!/bin/sh\nprintf 'fixture:x:1:1:fixture:/:%s\\n' \"$T_LOGIN\"\n",
        )
        .unwrap();
        for (file, source) in [("login shell", "database"), ("fallback shell", "fallback")] {
            std::fs::write(
                bin.join(file),
                format!("#!/bin/sh\nprintf '{source}'\nprintf ':%s' \"$@\"\nprintf '\\n'\n"),
            )
            .unwrap();
        }
        let bin_text = bin.to_string_lossy();
        for (source, expected) in [("database", "database:-l\n"), ("missing", "fallback:-l\n")] {
            let output = crate::hosts::conversation::tests::run_sh(
                home.path(),
                r#"bin="$(cygpath -u "$T_BIN" 2>/dev/null || printf '%s' "$T_BIN")"
PATH="$bin:$PATH"
export SHELL="$bin/fallback shell"
if [ "$T_SOURCE" = database ]; then T_LOGIN="$bin/login shell"; else T_LOGIN="$bin/missing shell"; fi
export T_LOGIN
sh -c "$T_NATIVE" sh shell"#,
                &[
                    ("T_BIN", &bin_text),
                    ("T_NATIVE", NATIVE_EXEC),
                    ("T_SOURCE", source),
                ],
            );
            assert!(
                output.status.success(),
                "{source}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                expected,
                "{source}"
            );
        }
        let old_tool = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"sh -c "$T_NATIVE" sh sh"#,
            &[("T_NATIVE", NATIVE_EXEC)],
        );
        assert_eq!(old_tool.status.code(), Some(97), "sh is no longer a tool");
    }

    // S-RS-26
    #[test]
    fn blank_pane_falls_back_to_sh_without_a_usable_login_shell() {
        let home = crate::testing::temp_dir();
        let bin = home.path().join("fake-bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(
            bin.join("getent"),
            "#!/bin/sh\nprintf 'fixture:x:1:1:fixture:/:%s\\n' \"$T_LOGIN\"\n",
        )
        .unwrap();
        let bin_text = bin.to_string_lossy();
        for login in [
            "/usr/sbin/nologin",
            "/bin/false",
            "",
            "/missing/login shell",
        ] {
            let output = crate::hosts::conversation::tests::run_sh(
                home.path(),
                r#"bin="$(cygpath -u "$T_BIN" 2>/dev/null || printf '%s' "$T_BIN")"
PATH="$bin:$PATH"
unset SHELL
printf '%s\n' 'printf "fallback\n"' | sh -c "$T_NATIVE" sh shell"#,
                &[
                    ("T_BIN", &bin_text),
                    ("T_NATIVE", NATIVE_EXEC),
                    ("T_LOGIN", login),
                ],
            );
            assert!(
                output.status.success(),
                "{login:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "fallback\n",
                "{login:?}"
            );
        }
    }

    fn resume_fixture() -> (Host, Session) {
        let id = "019a9c20-1234-7000-8000-12345678abcd";
        let host = Host {
            id: "wsl:demo".into(),
            kind: HostKind::Wsl,
            name: "Demo".into(),
            distro: Some("ac-test-demo".into()),
            target: None,
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: None,
            enabled: true,
        };
        let mut session = mk_session(id, SessionMode::Terminal);
        session.host_id = host.id.clone();
        session.cwd = format!("/home/demo/ac-wt-{id}");
        session.worktree = Some(crate::model::Worktree {
            id: id.into(),
            repo_id: "demo".into(),
            path: session.cwd.clone(),
            branch: "demo".into(),
            base_ref: "main".into(),
        });
        (host, session)
    }

    // S-UB-3
    #[test]
    fn restore_requires_complete_boot_before_workload() {
        for wsl in [false, true] {
            for boot_state in ["missing", "invalid", "error", "partial"] {
                if !wsl && boot_state == "partial" {
                    continue;
                }
                let f = restore_fixture();
                if wsl {
                    f.db.conn()
                        .execute(
                            "UPDATE hosts SET kind='wsl',distro='ac-test-demo',target=NULL",
                            [],
                        )
                        .unwrap();
                }
                let transport = PretendRestore {
                    boot_state,
                    ..Default::default()
                };
                if wsl {
                    transport.up.set(Some(false));
                }
                assert!(
                    f.runtime
                        .restore_remote_with(&f.sessions, &f.id, true, &transport)
                        .is_err(),
                    "unreadable boot must refuse restore"
                );
                assert!(!transport.calls.borrow().contains(&"create"));
                let lost: bool =
                    f.db.conn()
                        .query_row(
                            "SELECT lost_reason IS NOT NULL FROM sessions WHERE id=?1",
                            [&f.id],
                            |r| r.get(0),
                        )
                        .unwrap();
                assert!(lost);
            }
        }
    }

    // S-UB-3
    #[test]
    fn restore_failed_lookup_never_starts_fresh_agent() {
        for fresh in [false, true] {
            for lookup in ["refused", "exit", "timeout", "script_read_failure"] {
                let f = restore_fixture();
                let transport = PretendRestore {
                    lookup,
                    ..Default::default()
                };
                assert!(f
                    .runtime
                    .restore_remote_with(&f.sessions, &f.id, fresh, &transport)
                    .is_err());
                assert!(!transport.calls.borrow().contains(&"create"));
                let lost: bool =
                    f.db.conn()
                        .query_row(
                            "SELECT lost_reason IS NOT NULL FROM sessions WHERE id=?1",
                            [&f.id],
                            |r| r.get(0),
                        )
                        .unwrap();
                assert!(lost);
            }
        }
    }

    struct RestoreFixture {
        db: Arc<crate::db::Db>,
        sessions: Arc<crate::sessions::SessionService>,
        runtime: Arc<TerminalRuntime>,
        id: String,
    }
    fn restore_fixture() -> RestoreFixture {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id,kind,name,target,work_root,enabled) VALUES ('ssh:demo','ssh','Demo','demo','/srv/work',1);
            INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','Demo','.','folder','red','now');
            INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','Demo','.','main');
            INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path) VALUES ('019a9c20-1234-7000-8000-12345678abcd','r','/srv/work/ac-wt-019a9c20-1234-7000-8000-12345678abcd','demo','main','now','/srv/repo');
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,lost_reason) VALUES ('019a9c20-1234-7000-8000-000000000001','p','019a9c20-1234-7000-8000-12345678abcd','ssh:demo','demo','otter','claude','terminal','disconnected','now','now','host_rebooted');").unwrap();
        let sink = crate::events::RecordingSink::new();
        let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
        settings
            .set(crate::model::SettingsPatch {
                terminal: Some(crate::settings_blocks::TerminalSettings {
                    max_terminals: 2,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        let runtime = TerminalRuntime::new(
            PtyManager::with_settings(settings.clone()),
            settings.clone(),
        );
        let sessions = crate::sessions::SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
            settings,
            Arc::new(crate::projects::ProjectService::new(db.clone(), sink)),
        );
        runtime.set_reporter(sessions.clone());
        RestoreFixture {
            db,
            sessions,
            runtime,
            id: "019a9c20-1234-7000-8000-000000000001".into(),
        }
    }

    struct PretendRestore {
        boot_state: &'static str,
        lookup: &'static str,
        /// The step whose gate budget has run out ("preflight" or "boot"), the restore's own budget still whole.
        expire: &'static str,
        up: std::cell::Cell<Option<bool>>,
        preflight_ok: bool,
        preflight_stdout: Option<&'static str>,
        present: bool,
        found: Option<String>,
        calls: std::cell::RefCell<Vec<&'static str>>,
        resumed: std::cell::RefCell<Vec<Option<String>>>,
    }
    impl Default for PretendRestore {
        fn default() -> Self {
            Self {
                boot_state: "ok",
                lookup: "found",
                expire: "",
                up: std::cell::Cell::new(Some(true)),
                preflight_ok: true,
                preflight_stdout: None,
                present: false,
                found: None,
                calls: Default::default(),
                resumed: Default::default(),
            }
        }
    }
    impl RestoreTransport for PretendRestore {
        fn read_boot(&self, host: &Host) -> Result<crate::hosts::boot::BootId> {
            if self.expire == "boot" {
                let health = crate::hosts::health::read_via(
                    host,
                    &|| true,
                    || None,
                    |_, _| Err(CoreError::DeadlineExceeded),
                )?;
                return Ok(crate::hosts::boot::BootId::from_health(
                    host.kind,
                    health.as_ref(),
                ));
            }
            if self.boot_state == "error" {
                return Err(CoreError::Process("pretend read failure".into()));
            }
            if self.boot_state == "missing" {
                return Ok(crate::hosts::boot::BootId::default());
            }
            Ok(crate::hosts::boot::BootId {
                windows: (self.boot_state != "partial").then(|| "pretend-windows".into()),
                linux: Some(
                    if self.boot_state == "invalid" {
                        "invalid"
                    } else {
                        "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"
                    }
                    .into(),
                ),
            })
        }
        fn running(&self, _: &Host) -> Option<bool> {
            self.up.get()
        }
        fn boot(&self, _: impl FnOnce() -> Result<()>) -> Result<()> {
            self.calls.borrow_mut().push("boot");
            self.up.set(Some(true));
            Ok(())
        }
        fn preflight(&self, host: &Host) -> Result<crate::monitor::Preflight> {
            self.calls.borrow_mut().push("preflight");
            if self.expire == "preflight" {
                return crate::hosts::preflight::preflight_via(host, true, |_, _| {
                    Err(CoreError::DeadlineExceeded)
                });
            }
            if let Some(stdout) = self.preflight_stdout {
                return Ok(crate::hosts::preflight::parse_preflight_output(stdout));
            }
            Ok(crate::monitor::Preflight {
                ok: self.preflight_ok,
                claude: Some("demo".into()),
                signed_in: crate::monitor::SignedIn {
                    claude: Some(true),
                    codex: None,
                },
                ..Default::default()
            })
        }
        fn has(&self, _: &RemoteTerminalContext, _: &Session) -> Result<bool> {
            self.calls.borrow_mut().push("has");
            Ok(self.present)
        }
        fn find(&self, host: &Host, agent: AgentKind, cwd: &str) -> Result<Option<String>> {
            self.calls.borrow_mut().push("find");
            if self.lookup == "found" {
                return Ok(self.found.clone());
            }
            crate::hosts::conversation::find_conversation_with(host, agent, cwd, |_| {
                match self.lookup {
                    "refused" => Ok(None),
                    "exit" => Ok(Some(crate::proc::Captured {
                        success: false,
                        stdout: String::new(),
                        stderr: String::new(),
                    })),
                    // The real finder script on a HOME that holds this worktree's transcript, with a failing ls: it
                    // must end with a failure code, which is a failed lookup and never "no conversation".
                    "script_read_failure" => {
                        use crate::hosts::conversation::tests::{finder_result, put};
                        let home = crate::testing::temp_dir();
                        let folder = cwd.replace(['/', '.'], "-");
                        let transcript = "019a9c20-1234-7000-8000-12345678abcd";
                        put(
                            home.path(),
                            &format!(".claude/projects/{folder}/{transcript}.jsonl"),
                            &[serde_json::json!({"type": "user", "cwd": cwd})],
                            0,
                        );
                        let (code, stdout) =
                            finder_result(home.path(), "claude", cwd, Some(("ls", "exit 2")));
                        Ok(Some(crate::proc::Captured {
                            success: code == Some(0),
                            stdout,
                            stderr: String::new(),
                        }))
                    }
                    _ => Err(CoreError::Process("pretend timeout".into())),
                }
            })
        }
        fn start(
            &self,
            _: &TerminalRuntime,
            _: &Session,
            _: &RemoteTerminalContext,
            resume: Option<&str>,
            _: crate::pty::Reservation<'_>,
            create: bool,
            _: &[crate::hosts::maintenance::OperationPermit],
        ) -> Result<()> {
            self.calls
                .borrow_mut()
                .push(if create { "create" } else { "attach" });
            self.resumed.borrow_mut().push(resume.map(str::to_owned));
            Ok(())
        }
    }

    /// A step's own gate budget runs out while the restore's 60 s are not spent: the restore is told so by
    /// `DeadlineExceeded` (never swallowed into a refusal), starts nothing, keeps the entry, and is a timeout.
    pub(crate) fn assert_sub_step_deadline_is_restore_timed_out() {
        use crate::recovery::{restore_outcome, RestoreOutcome};
        for expire in ["preflight", "boot"] {
            let f = restore_fixture();
            let transport = PretendRestore {
                expire,
                ..Default::default()
            };
            assert!(!crate::hosts::gate::remaining(Duration::from_secs(60)).is_zero());
            let result = f
                .runtime
                .restore_remote_with(&f.sessions, &f.id, true, &transport);
            assert!(
                matches!(result, Err(CoreError::DeadlineExceeded)),
                "{expire}: {result:?}"
            );
            assert!(!transport.calls.borrow().contains(&"create"), "{expire}");
            assert_eq!(
                restore_outcome(result),
                RestoreOutcome::Failed {
                    reason: "restore_timed_out".into()
                },
                "{expire}"
            );
            let lost: bool =
                f.db.conn()
                    .query_row(
                        "SELECT lost_reason IS NOT NULL FROM sessions WHERE id=?1",
                        [&f.id],
                        |r| r.get(0),
                    )
                    .unwrap();
            assert!(lost, "{expire}");
        }
    }

    pub(crate) fn assert_restore_checks_preflight_and_ownership() {
        let f = restore_fixture();
        let transport = PretendRestore {
            preflight_ok: false,
            ..Default::default()
        };
        assert!(f
            .runtime
            .restore_remote_with(&f.sessions, &f.id, true, &transport)
            .is_err());
        assert_eq!(*transport.calls.borrow(), ["preflight"]);
        transport.calls.borrow_mut().clear();
        f.db.conn()
            .execute("UPDATE worktrees SET path='/srv/foreign'", [])
            .unwrap();
        assert!(f
            .runtime
            .restore_remote_with(&f.sessions, &f.id, true, &transport)
            .is_err());
        assert!(
            transport.calls.borrow().is_empty(),
            "foreign worktree rejected before transport"
        );
    }

    #[test]
    fn restore_blank_when_codex_is_signed_out() {
        let f = restore_fixture();
        f.db.conn()
            .execute("UPDATE sessions SET agent='blank' WHERE id=?1", [&f.id])
            .unwrap();
        let transport = PretendRestore {
            preflight_stdout: Some(concat!(
                "preflight=1\nwork.exists=1\n",
                "git.found=1\ngit.version=git 2.34\ntmux.found=1\ntmux.version=tmux 3.2\n",
                "codex.found=1\ncodex.version=1.0\ncodex.auth_exit=1\n",
            )),
            ..Default::default()
        };
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, true, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::Restored
        );
        assert_eq!(*transport.calls.borrow(), ["preflight", "has", "create"]);
    }

    pub(crate) fn assert_restore_reattaches_when_tmux_still_there() {
        let f = restore_fixture();
        let transport = PretendRestore {
            present: true,
            ..Default::default()
        };
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, false, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::AlreadyRunning
        );
        assert_eq!(*transport.calls.borrow(), ["preflight", "has", "attach"]);
        assert_eq!(*transport.resumed.borrow(), [None]);
    }

    pub(crate) fn assert_restore_respects_max_terminals() {
        let f = restore_fixture();
        let first = f.runtime.pty.reserve_restore("first").unwrap();
        let second = f.runtime.pty.reserve_restore("second").unwrap();
        let transport = PretendRestore::default();
        assert!(
            matches!(f.runtime.restore_remote_with(&f.sessions, &f.id, true, &transport), Err(CoreError::Coded { code: ErrorCode::TerminalLimit, detail } ) if detail.starts_with("Too many terminals open (limit 2)"))
        );
        assert_eq!(*transport.calls.borrow(), ["preflight", "has"]);
        drop((first, second));
        transport.calls.borrow_mut().clear();
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, true, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::Restored
        );
    }

    pub(crate) fn assert_no_conversation_needs_explicit_fresh_agent() {
        let f = restore_fixture();
        let transport = PretendRestore::default();
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, false, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::NoConversation
        );
        assert_eq!(*transport.calls.borrow(), ["preflight", "has", "find"]);
        transport.calls.borrow_mut().clear();
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, true, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::Restored
        );
        assert_eq!(
            *transport.calls.borrow(),
            ["preflight", "has", "find", "create"]
        );
        assert_eq!(*transport.resumed.borrow(), [None]);
        let stored = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        f.sessions.set_agent_ref(&f.id, stored).unwrap();
        transport.calls.borrow_mut().clear();
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, false, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::Restored
        );
        assert_eq!(*transport.calls.borrow(), ["preflight", "has", "create"]);
        assert_eq!(
            transport.resumed.borrow().last().unwrap().as_deref(),
            Some(stored)
        );
        f.sessions
            .set_agent_ref(&f.id, "invalid;reference")
            .unwrap();
        transport.calls.borrow_mut().clear();
        assert!(f
            .runtime
            .restore_remote_with(&f.sessions, &f.id, true, &transport)
            .is_err());
        assert_eq!(*transport.calls.borrow(), ["preflight", "has"]);
        f.sessions.set_agent_ref(&f.id, stored).unwrap();
        f.db.conn().execute_batch("INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path) VALUES ('019a9c20-1234-7000-8000-12345678abce','r','/srv/work/ac-wt-019a9c20-1234-7000-8000-12345678abce','other','main','now','/srv/repo');
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,agent_ref,mode,state,created_at,updated_at) VALUES ('019a9c20-1234-7000-8000-000000000002','p','019a9c20-1234-7000-8000-12345678abce','ssh:demo','other','otter','claude','aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee','terminal','working','now','now');").unwrap();
        transport.calls.borrow_mut().clear();
        assert!(f
            .runtime
            .restore_remote_with(&f.sessions, &f.id, true, &transport)
            .is_err());
        assert_eq!(
            *transport.calls.borrow(),
            ["preflight", "has"],
            "conversation of another worktree refused"
        );
    }

    pub(crate) fn assert_stopped_distro_started_only_by_restore() {
        let f = restore_fixture();
        f.db.conn()
            .execute(
                "UPDATE hosts SET kind='wsl',distro='ac-test-demo',target=NULL WHERE id='ssh:demo'",
                [],
            )
            .unwrap();
        let transport = PretendRestore::default();
        transport.up.set(Some(false));
        assert_eq!(
            f.runtime
                .restore_remote_with(&f.sessions, &f.id, true, &transport)
                .unwrap(),
            crate::recovery::RestoreOutcome::Restored
        );
        assert_eq!(
            *transport.calls.borrow(),
            ["boot", "preflight", "has", "find", "create"]
        );
        transport.calls.borrow_mut().clear();
        transport.up.set(None);
        assert!(f
            .runtime
            .restore_remote_with(&f.sessions, &f.id, true, &transport)
            .is_err());
        assert!(
            transport.calls.borrow().is_empty(),
            "unknown WSL state starts nothing"
        );
    }

    // S-UB-12
    #[test]
    fn scroll_ops_argv_table() {
        let (mut host, mut session) = resume_fixture();
        for (op, command) in [
            (ScrollOp::Up, "scroll-up"),
            (ScrollOp::Down, "scroll-down"),
            (ScrollOp::Top, "history-top"),
            (ScrollOp::Bottom, "history-bottom"),
            (ScrollOp::Exit, "cancel"),
        ] {
            let words = scroll_words(&host, &session, op, 42).unwrap();
            assert!(words[1] == SCROLL_SCRIPT, "constant script");
            assert!(words[3] == NATIVE_EXEC, "native executable guard");
            assert!(words[4] == format!("ac-{}", session.id), "isolated socket");
            assert!(words[5] == "=ac-5678abcd", "exact target");
            assert!(
                words[6] == command && words[7] == "42",
                "operation and count"
            );
            for kind in [HostKind::Wsl, HostKind::Ssh, HostKind::Docker] {
                host.kind = kind;
                host.target = Some("demo".into());
                let refs = words.iter().map(String::as_str).collect::<Vec<_>>();
                assert!(crate::hosts::exec::host_argv(&host, None, "sh", &refs).is_ok());
            }
        }
        host.kind = HostKind::Local;
        assert!(scroll_words(&host, &session, ScrollOp::Up, 1).is_err());
        host.kind = HostKind::Ssh;
        session.id = "not-a-uuid; anything".into();
        assert!(scroll_words(&host, &session, ScrollOp::Up, 1).is_err());
    }

    // S-UB-12
    #[test]
    fn scroll_state_reply_is_strict() {
        for (output, copy, alternate) in [
            ("0 0\n", false, false),
            ("0 1\n", true, false),
            ("1 0\n", false, true),
            ("1 1\n", true, true),
        ] {
            let state = parse_scroll_state(output).unwrap();
            assert_eq!(
                state,
                ScrollState {
                    in_copy_mode: copy,
                    alternate
                }
            );
        }
        for output in ["", "0", "2 0", "0 2", "0 0\n1 0", "0 0 extra"] {
            assert!(parse_scroll_state(output).is_err());
        }
        assert!(
            !SCROLL_SCRIPT.contains('\\'),
            "the ssh transport refuses a backslash"
        );
    }

    /// Stands in for the host's native-exec word: `sh -c <this> sh tmux -L <socket> ...`. It logs every call, knows the
    /// two conditions the script may send, and runs the nested command only when `if-shell -F` would (copy-mode and
    /// cancel move the scripted pane state, which `display-message` then reports).
    const FAKE_TMUX: &str = r#"[ "$1" = tmux ] || exit 97
shift
printf 'CALL' >> scroll.log; for a in "$@"; do printf ' [%s]' "$a" >> scroll.log; done; echo >> scroll.log
[ "$T_FAIL" = 1 ] && exit 1
[ "$1" = -L ] && [ "$3" = if-shell ] && [ "$4" = -F ] && [ "$5" = -t ] && [ "$9" = ';' ] && [ "${10}" = display-message ] || { echo "unexpected tmux call shape" >&2; exit 2; }
case "$7" in
    '#{?alternate_on,0,1}') [ "$T_ALT" = 1 ] && run= || run=1 ;;
    '#{pane_in_mode}') [ "$T_MODE" = 1 ] && run=1 || run= ;;
    *) echo "unknown condition" >&2; exit 2 ;;
esac
if [ -n "$run" ]; then
    echo "RAN $8" >> scroll.log
    case "$8" in *cancel*) T_MODE=0 ;; *copy-mode*) T_MODE=1 ;; esac
fi
[ "${14}" = '#{alternate_on} #{pane_in_mode}' ] || { echo "unexpected format" >&2; exit 2; }
echo "$T_ALT $T_MODE"
"#;

    const TARGET: &str = "=ac-5678abcd";

    struct ScrollRun {
        code: Option<i32>,
        stdout: String,
        calls: Vec<String>,
        ran: Vec<String>,
    }

    /// The real `SCROLL_SCRIPT` under Git for Windows' sh (fails with a clear message when it is missing) with
    /// [`FAKE_TMUX`]; `state` is the pane's `(alternate_on, pane_in_mode)` before the call.
    fn run_scroll(
        op: &str,
        lines: &str,
        target: &str,
        state: (&str, &str),
        fail: bool,
    ) -> ScrollRun {
        let home = crate::testing::temp_dir();
        let output = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"sh -c "$T_SCRIPT" sh "$T_NATIVE" ac-sock "$T_TARGET" "$T_OP" "$T_LINES""#,
            &[
                ("T_SCRIPT", SCROLL_SCRIPT),
                ("T_NATIVE", FAKE_TMUX),
                ("T_TARGET", target),
                ("T_OP", op),
                ("T_LINES", lines),
                ("T_ALT", state.0),
                ("T_MODE", state.1),
                ("T_FAIL", if fail { "1" } else { "0" }),
            ],
        );
        let log = std::fs::read_to_string(home.path().join("scroll.log")).unwrap_or_default();
        ScrollRun {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            calls: log
                .lines()
                .filter(|line| line.starts_with("CALL "))
                .map(String::from)
                .collect(),
            ran: log
                .lines()
                .filter_map(|line| line.strip_prefix("RAN "))
                .map(String::from)
                .collect(),
        }
    }

    // S-UB-12
    #[test]
    fn scroll_not_entered_on_alternate_screen() {
        let enter = |tail: &str| {
            vec![format!(
                "copy-mode -t {TARGET} ; send-keys -t {TARGET} -X {tail}"
            )]
        };
        for (op, tail) in [
            ("scroll-up", "-N 7 scroll-up"),
            ("scroll-down", "-N 7 scroll-down"),
            ("history-top", "history-top"),
            ("history-bottom", "history-bottom"),
        ] {
            // Normal screen: copy-mode and the key are issued, whether or not the pane was in a mode already.
            for state in [("0", "0"), ("0", "1")] {
                let run = run_scroll(op, "7", TARGET, state, false);
                assert_eq!(run.code, Some(0), "{op} {state:?}");
                assert_eq!(run.ran, enter(tail), "{op} {state:?}");
                assert_eq!(run.stdout, "0 1\n", "{op} {state:?}");
                assert_eq!(run.calls.len(), 1, "check and action are one tmux call");
            }
            // Alternate screen: nothing is issued, the state is reported.
            for state in [("1", "0"), ("1", "1")] {
                let run = run_scroll(op, "7", TARGET, state, false);
                assert_eq!(run.code, Some(0), "{op} {state:?}");
                assert!(run.ran.is_empty(), "{op} {state:?}: {:?}", run.ran);
                assert_eq!(run.stdout, format!("{} {}\n", state.0, state.1));
                assert_eq!(run.calls.len(), 1);
            }
        }
        let run = run_scroll("scroll-up", "7", TARGET, ("0", "0"), false);
        assert_eq!(
            run.calls,
            [format!(
                "CALL [-L] [ac-sock] [if-shell] [-F] [-t] [{TARGET}] [#{{?alternate_on,0,1}}] \
                 [copy-mode -t {TARGET} ; send-keys -t {TARGET} -X -N 7 scroll-up] [;] [display-message] [-p] [-t] \
                 [{TARGET}] [#{{alternate_on}} #{{pane_in_mode}}]"
            )]
        );
    }

    // S-UB-12
    #[test]
    fn exit_cancels_copy_mode_even_on_alternate() {
        let cancel = vec![format!("send-keys -t {TARGET} -X cancel")];
        for (state, ran, stdout) in [
            (("0", "0"), vec![], "0 0\n"),
            (("0", "1"), cancel.clone(), "0 0\n"),
            (("1", "0"), vec![], "1 0\n"),
            (("1", "1"), cancel, "1 0\n"),
        ] {
            let run = run_scroll("cancel", "1", TARGET, state, false);
            assert_eq!(run.code, Some(0), "{state:?}");
            assert_eq!(run.ran, ran, "{state:?}");
            assert_eq!(run.stdout, stdout, "{state:?}");
            assert_eq!(run.calls.len(), 1, "check and action are one tmux call");
        }
    }

    // S-UB-12
    #[test]
    fn script_refuses_unknown_op_on_both_screens() {
        for op in [
            "",
            "kill-server",
            "Scroll-Up",
            "scroll-up ; kill-server",
            "cancel;x",
            "exit",
            "-X",
        ] {
            for state in [("0", "0"), ("0", "1"), ("1", "0"), ("1", "1")] {
                let run = run_scroll(op, "7", TARGET, state, false);
                assert_eq!(run.code, Some(97), "{op:?} {state:?}");
                assert!(
                    run.calls.is_empty() && run.stdout.is_empty(),
                    "{op:?} {state:?}"
                );
            }
        }
    }

    // S-UB-12
    #[test]
    fn script_refuses_bad_target_count_and_tmux_failure() {
        for target in ["", "=ac-1 ; kill-server", "=ac-1'", "$(x)", "ac 1"] {
            let run = run_scroll("scroll-up", "7", target, ("0", "0"), false);
            assert_eq!(run.code, Some(97), "target {target:?}");
            assert!(run.calls.is_empty(), "target {target:?}");
        }
        for lines in ["", "7 ; kill-server", "-1", "1000", "x"] {
            let run = run_scroll("scroll-up", lines, TARGET, ("0", "0"), false);
            assert_eq!(run.code, Some(97), "lines {lines:?}");
            assert!(run.calls.is_empty(), "lines {lines:?}");
        }
        let run = run_scroll("scroll-up", "7", TARGET, ("0", "0"), true);
        assert_eq!(run.code, Some(97));
        assert!(run.stdout.is_empty());
    }

    // S-UB-12
    #[test]
    fn lines_clamped_1_500() {
        let (host, session) = resume_fixture();
        for (lines, expected) in [
            (0, "1"),
            (1, "1"),
            (499, "499"),
            (500, "500"),
            (501, "500"),
            (u32::MAX, "500"),
        ] {
            assert!(
                scroll_words(&host, &session, ScrollOp::Up, lines).unwrap()[7] == expected,
                "clamped count"
            );
        }
    }

    // S-UB-12
    #[test]
    fn clear_history_exact_target() {
        let (mut host, session) = resume_fixture();
        let words =
            remote_words(&host, &session, RemoteTerminalAction::ClearHistory, None).unwrap();
        assert!(
            words
                == [
                    "-L",
                    &format!("ac-{}", session.id),
                    "clear-history",
                    "-t",
                    "=ac-5678abcd"
                ],
            "isolated exact clear target"
        );
        host.kind = HostKind::Local;
        assert!(remote_words(&host, &session, RemoteTerminalAction::ClearHistory, None).is_err());
    }

    /// `cmd.exe` writing `ran` to `marker`: proves whether a command was started.
    fn marker_command(marker: &Path) -> (PathBuf, Vec<OsString>) {
        (
            PathBuf::from("cmd.exe"),
            vec![
                "/D".into(),
                "/C".into(),
                "echo".into(),
                "ran".into(),
                ">".into(),
                marker.into(),
            ],
        )
    }

    // S-UB-13
    #[test]
    fn wsl_must_be_running_to_run_a_tmux_command() {
        let (mut host, _) = resume_fixture();
        let running = |names: &[&str]| Some(names.iter().map(|n| n.to_string()).collect());
        assert!(wsl_ready(&host, || running(&["Ac-Test-Demo"])));
        assert!(!wsl_ready(&host, || running(&["other"])), "stopped");
        assert!(!wsl_ready(&host, || running(&[])), "stopped");
        assert!(!wsl_ready(&host, || None), "unknown is not running");
        host.distro = None;
        assert!(!wsl_ready(&host, || panic!(
            "no distro, nothing to look up"
        )));
        host.kind = HostKind::Ssh;
        assert!(wsl_ready(&host, || panic!("only WSL asks")));
    }

    // S-UB-13
    #[test]
    fn tmux_command_not_started_when_not_ready_after_admission() {
        let dir = crate::testing::temp_dir();
        let marker = dir.path().join("ran.txt");
        let (program, args) = marker_command(&marker);
        let gate = crate::hosts::gate::HostGate::default();
        assert!(remote_capture_on(&gate, "host", &program, &args, || false).is_err());
        assert!(!marker.exists(), "a refused request runs nothing");
        let (_, code) = remote_capture_on(&gate, "host", &program, &args, || true).unwrap();
        assert_eq!(code, Some(0));
        assert!(marker.exists());
    }

    // S-UB-13
    #[test]
    fn scroll_and_clear_history_recheck_wsl_after_admission() {
        let source = include_str!("terminal.rs");
        for name in ["pub fn session_scroll", "pub fn session_clear_history"] {
            let body = source
                .split(name)
                .nth(1)
                .unwrap()
                .split("\n    pub fn ")
                .next()
                .unwrap();
            assert!(body.contains("tmux_capture(") && !body.contains("remote_capture("));
        }
    }

    // S-UB-13: the tmux path itself asks the distro list after admission (a stopped distro runs nothing)
    #[test]
    fn tmux_capture_refuses_a_stopped_distro() {
        let dir = crate::testing::temp_dir();
        let marker = dir.path().join("ran.txt");
        let (program, args) = marker_command(&marker);
        let (host, _) = resume_fixture();
        let gate = crate::hosts::gate::HostGate::default();
        let stopped = || Some(vec!["other".to_string()]);
        assert!(tmux_capture_on(&gate, &host, &program, &args, stopped).is_err());
        assert!(!marker.exists(), "a stopped distro runs nothing");
        let running = || Some(vec!["Ac-Test-Demo".to_string()]);
        let (_, code) = tmux_capture_on(&gate, &host, &program, &args, running).unwrap();
        assert_eq!(code, Some(0));
        assert!(marker.exists());
    }

    // S-UB-4
    #[test]
    fn remote_new_with_resume_argv() {
        let (host, mut session) = resume_fixture();
        let id = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        for (agent, tool, flag) in [
            (AgentKind::Claude, "claude", "--resume"),
            (AgentKind::Codex, "codex", "resume"),
        ] {
            session.agent = agent;
            let words = remote_words(&host, &session, RemoteTerminalAction::New, Some(id)).unwrap();
            assert!(
                words[words.len() - 3..] == [tool, flag, id],
                "resume argv suffix must contain the selected CLI, resume flag and UUID"
            );
            for bad in ["", " ", "--x", ";", &format!("{id}\n")] {
                assert!(
                    remote_words(&host, &session, RemoteTerminalAction::New, Some(bad)).is_err()
                );
            }
            assert!(remote_words(&host, &session, RemoteTerminalAction::Attach, Some(id)).is_err());
        }
        session.agent = AgentKind::Blank;
        assert!(remote_words(&host, &session, RemoteTerminalAction::New, Some(id)).is_err());
    }

    // S-UB-4
    #[test]
    fn no_id_no_resume_flag() {
        let (host, mut session) = resume_fixture();
        for agent in [AgentKind::Claude, AgentKind::Codex, AgentKind::Blank] {
            session.agent = agent;
            let words = remote_words(&host, &session, RemoteTerminalAction::New, None).unwrap();
            assert!(!words
                .iter()
                .any(|word| word == "--resume" || word == "resume"));
        }
    }

    // S-UB-1
    #[test]
    fn session_boot_recorded_on_attach() {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO hosts(id, kind, name, target, enabled) VALUES ('ssh:demo', 'ssh', 'Demo', 'demo', 1);
            INSERT INTO projects(id, name, root_path, kind, color, created_at) VALUES ('p', 'Demo', 'C:/demo', 'folder', 'red', 'now');").unwrap();
        let sink = crate::events::RecordingSink::new();
        let reporter = crate::sessions::SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
            Arc::new(SettingsService::new(db.clone(), sink.clone())),
            Arc::new(crate::projects::ProjectService::new(db.clone(), sink)),
        );
        let host = crate::hosts::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        let mut session = mk_session("demo", SessionMode::Terminal);
        session.project_id = "p".into();
        session.host_id = host.id.clone();
        crate::db::sessions::insert(&mut db.conn(), &session, None, None, false).unwrap();
        let mut health = crate::hosts::health::parse_health(include_str!(
            "../../../../fixtures/protocol/ubuntu/health-2404.txt"
        ))
        .unwrap();
        let seen = std::cell::Cell::new(0);
        let record = || {
            record_remote_seen(reporter.as_ref(), &session, &host, |_| {
                seen.set(seen.get() + 1);
                Ok(Some(health.clone()))
            })
        };
        record().unwrap(); // successful remote create
        let saved = || {
            db.conn()
                .query_row::<Option<String>, _, _>(
                    "SELECT boot_id FROM sessions WHERE id = 'demo'",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let expected = format!("-/{}", health.boot_id.as_deref().unwrap());
        assert_eq!(saved().as_deref(), Some(expected.as_str()));
        db.conn()
            .execute("UPDATE sessions SET boot_id = NULL WHERE id = 'demo'", [])
            .unwrap();
        record().unwrap(); // successful interactive attach
        assert_eq!(saved().as_deref(), Some(expected.as_str()));
        // An unreadable boot never overwrites the recording (Unknown would hide a later reboot).
        record_remote_seen(reporter.as_ref(), &session, &host, |_| Ok(None)).unwrap();
        assert_eq!(saved().as_deref(), Some(expected.as_str()));
        let output = |stderr: &str| crate::proc::Captured {
            stdout: String::new(),
            stderr: stderr.into(),
            success: stderr.is_empty(),
        };
        db.conn()
            .execute("UPDATE sessions SET boot_id = NULL WHERE id = 'demo'", [])
            .unwrap();
        assert!(remote_has_result(output(""), Some(0), &record).unwrap());
        assert_eq!(seen.get(), 3, "has-session 0 must record the boot");
        assert_eq!(saved().as_deref(), Some(expected.as_str()));
        assert!(!remote_has_result(output("can't find session: demo"), Some(1), &record).unwrap());
        assert_eq!(seen.get(), 3, "has-session 1 must not record a boot");
        assert_eq!(saved().as_deref(), Some(expected.as_str()));
        health.boot_id = Some("fedcba98-7654-3210-fedc-ba9876543210".into());
        record_remote_seen(reporter.as_ref(), &session, &host, |_| {
            Ok(Some(health.clone()))
        })
        .unwrap();
        assert_eq!(
            saved().as_deref(),
            Some("-/fedcba98-7654-3210-fedc-ba9876543210")
        );
    }

    // S-UB-13
    #[test]
    fn remote_capture_gate_error_is_refused() {
        let error = remote_capture_result(Err(CoreError::Process("pretend timeout".into())))
            .err()
            .unwrap();
        assert!(
            matches!(error, CoreError::Coded { code: ErrorCode::RemoteTerminalRefused, ref detail } if detail == "Remote terminal operation refused")
        );
    }

    #[test]
    fn quick_terminal_argv_uses_blank_login_shell() {
        use crate::hosts::exec::rows::{ssh, wsl};
        use crate::model::HostKind;

        let id = uuid::Uuid::parse_str("019a9c20-1234-7000-8000-12345678abcd").unwrap();
        let root = "/srv/work folder";
        let hosts = [wsl("FixtureDistro"), ssh("fixture")].map(|mut host| {
            host.work_root = Some(root.into());
            let (program, args) = quick_terminal_argv(&host, id).unwrap();
            (host.kind, program, args)
        });
        assert_eq!(
            hosts.each_ref().map(|(_, _, args)| args
                .iter()
                .any(|arg| arg.to_string_lossy().contains("new-session"))),
            [true, true],
            "WSL and SSH quick terminals must start attached tmux sessions"
        );
        for (kind, program, args) in hosts {
            let command = args
                .iter()
                .map(|arg| arg.to_str().unwrap())
                .collect::<Vec<_>>();
            let command_line = command.join(" ");
            assert!(command_line.contains("ac-019a9c20-1234-7000-8000-12345678abcd"));
            assert!(command_line.contains("destroy-unattached"));
            assert!(command_line.contains("getent passwd"));
            assert!(command_line.contains("exec \"$s\" -l"));
            assert!(command_line.contains("trusted_work_root"));
            assert!(command_line.contains(root));
            if kind == HostKind::Wsl {
                assert_eq!(program, Path::new("wsl.exe"));
                assert_eq!(command[0..3], ["-d", "FixtureDistro", "--exec"]);
                assert_eq!(command.last(), Some(&"shell"));
                assert!(command.contains(&root));
            } else {
                assert_eq!(program, Path::new("ssh.exe"));
                assert_eq!(command.first(), Some(&"-tt"));
                assert!(command.last().unwrap().ends_with("'shell'"));
            }
        }
    }

    // S-VM-11. Pure builder only: no transport, shell, PTY or real host is started.
    #[test]
    fn remote_agent_launch_uses_resolved_path() {
        for kind in [HostKind::Wsl, HostKind::Ssh] {
            let id = "019a9c20-1234-7000-8000-12345678abcd";
            let host = Host {
                id: format!("remote-path-{kind:?}"),
                kind,
                name: "Fixture".into(),
                distro: Some("FixtureDistro".into()),
                enabled: true,
                target: Some("fixture".into()),
                ssh_endpoint: None,
                ssh_config_route: false,
                ssh_checked: None,
                work_root: Some("/srv/work".into()),
            };
            let path = "/opt/rc bin/it's $(false):/usr/bin:/bin";
            crate::hosts::preflight::preflight_via(&host, false, |_, _| {
                Ok(Some(crate::proc::Captured {
                    success: true,
                    stdout: format!(
                        "preflight=1\npath.source=shell\npath.value={path}\nwork.exists=1\n"
                    ),
                    stderr: String::new(),
                }))
            })
            .unwrap();
            let mut session = mk_session(id, SessionMode::Terminal);
            session.agent = AgentKind::Claude;
            session.host_id = host.id.clone();
            session.cwd = format!("/srv/work/ac-wt-{id}");
            session.worktree = Some(crate::model::Worktree {
                id: id.into(),
                repo_id: "repo".into(),
                path: session.cwd.clone(),
                branch: "fixture".into(),
                base_ref: "main".into(),
            });
            let context = RemoteTerminalContext {
                host,
                repo: "/srv/repo".into(),
            };
            let (_, args) =
                guarded_remote_argv(&context, &session, RemoteTerminalAction::New).unwrap();
            let path_arg = format!("PATH={path}");
            if kind == HostKind::Wsl {
                assert!(
                    args.windows(3).any(|args| args[0] == "env"
                        && args[1] == path_arg.as_str()
                        && args[2] == "sh"),
                    "tmux inherits the resolved PATH"
                );
            } else {
                let env = format!("'env' {} 'sh'", crate::hosts::exec::sh_quote(&path_arg));
                assert!(
                    args.last().unwrap().to_string_lossy().contains(&env),
                    "SSH quotes the resolved PATH as a word"
                );
            }
        }
    }

    // Proposed production seam: remote_terminal_argv(&Host, &Session, RemoteTerminalAction)
    // -> Result<(PathBuf, Vec<OsString>)>; New / Has / Attach are separate operations.
    #[test]
    fn remote_terminal_argv_tmux() {
        use crate::model::{Host, HostKind, Worktree};
        use std::ffi::OsString;
        let id = "019a9c20-1234-7000-8000-12345678abcd";
        let socket = format!("ac-{id}");
        let target = "=ac-5678abcd";
        let mut host = Host {
            id: "fixture".into(),
            kind: HostKind::Wsl,
            name: "Fixture".into(),
            distro: Some("FixtureDistro".into()),
            enabled: true,
            target: Some("fixture".into()),
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: Some("/srv/work".into()),
        };
        let mut session = mk_session(id, SessionMode::Terminal);
        session.host_id = host.id.clone();
        session.cwd = format!("/srv/work/ac-wt-{id}");
        session.worktree = Some(Worktree {
            id: id.into(),
            repo_id: "repo".into(),
            path: session.cwd.clone(),
            branch: "fixture".into(),
            base_ref: "main".into(),
        });
        let os = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        for kind in [HostKind::Wsl, HostKind::Ssh, HostKind::Docker] {
            let mut guarded_host = host.clone();
            guarded_host.kind = kind;
            let context = RemoteTerminalContext {
                host: guarded_host,
                repo: "/srv/repo".into(),
            };
            for action in [
                RemoteTerminalAction::New,
                RemoteTerminalAction::Attach,
                RemoteTerminalAction::List,
            ] {
                let (_, argv) = guarded_remote_argv(&context, &session, action).unwrap();
                assert!(
                    argv.iter()
                        .any(|word| word.to_string_lossy().contains("verify_worktree")),
                    "production ownership guard retained"
                );
                assert!(
                    argv.iter()
                        .any(|word| word.to_string_lossy().contains(&socket)),
                    "exact UUID socket retained"
                );
                if action == RemoteTerminalAction::List {
                    assert!(
                        argv.iter()
                            .any(|word| word.to_string_lossy().contains("ls -A")),
                        "absent checkout requires readable guarded root"
                    );
                }
            }
        }
        for (action, verb) in [
            (RemoteTerminalAction::Has, "has-session"),
            (RemoteTerminalAction::Attach, "attach-session"),
        ] {
            let (program, args) = remote_terminal_argv(&host, &session, action).unwrap();
            assert!(program == Path::new("wsl.exe"), "WSL transport");
            let mut expected = os(&["-d", "FixtureDistro", "--exec", "tmux", "-L", &socket]);
            if action == RemoteTerminalAction::Attach {
                expected.extend(os(&["set-option", "-g", "prefix", "None", ";"]));
            }
            expected.extend(os(&[verb, "-t", target]));
            assert!(args == expected, "exact WSL operation and isolated target");
        }
        // New has a guarded cwd, a detached session and only the allowlisted native CLI.
        // Inputs remain positional words; a cwd containing tmux-format/shell syntax
        // must never be interpolated into an inline script or used as a tmux format.
        for agent in [AgentKind::Blank, AgentKind::Claude, AgentKind::Codex] {
            session.agent = agent;
            session.cwd = format!("/srv/work/space #{{pane_id}} $(false) ' /ac-wt-{id}");
            session.worktree.as_mut().unwrap().path = session.cwd.clone();
            let (_, args) =
                remote_terminal_argv(&host, &session, RemoteTerminalAction::New).unwrap();
            assert!(
                args.iter()
                    .any(|a| a.as_os_str() == std::ffi::OsStr::new(&session.cwd)),
                "cwd is one positional word"
            );
            assert!(
                args.windows(2).any(|w| w == os(&["-L", &socket])),
                "isolated server"
            );
            assert!(
                args.windows(2).any(|w| w == os(&["-f", "/dev/null"])),
                "no tmux user config"
            );
            assert!(args.iter().any(|a| a == "new-session"), "creation only");
            assert!(args.iter().any(|a| a == "-d"), "detached creation");
            assert!(
                args.windows(2).any(|w| w == os(&["-s", "ac-5678abcd"])),
                "exact session name"
            );
            assert!(
                args.iter()
                    .position(|a| a == "new-session")
                    .is_some_and(|at| {
                        // The transport's sh -c is legitimate; inspect only tmux's options before its command.
                        let command =
                            args[at + 1..].iter().position(|a| a == "sh").unwrap() + at + 1;
                        !args[at + 1..command].iter().any(|a| a == "-c")
                    })
                    && args
                        .iter()
                        .any(|a| a == r#"cd -- "$1" || exit 97; shift; exec "$@""#),
                "tmux inherits the guarded cwd without format expansion"
            );
            let executable = match agent {
                AgentKind::Blank => "shell",
                AgentKind::Claude => "claude",
                AgentKind::Codex => "codex",
            };
            assert!(
                args.last().is_some_and(|a| a == executable),
                "fixed native executable"
            );
            assert!(
                !args
                    .iter()
                    .any(|a| a == "-A" || a == "attach-session" || a == "has-session"),
                "creation is separate"
            );
        }
        host.kind = HostKind::Ssh;
        // SSH differs only for the interactive attach; has-session is non-interactive.
        for (action, verb, interactive) in [
            (RemoteTerminalAction::Has, "has-session", false),
            (RemoteTerminalAction::Attach, "attach-session", true),
        ] {
            let (program, args) = remote_terminal_argv(&host, &session, action).unwrap();
            assert!(program == Path::new("ssh.exe"), "SSH transport");
            assert!(
                args.iter().any(|a| a == "-tt") == interactive,
                "only attach allocates a tty"
            );
            let delimiter = args.iter().position(|a| a == "--").unwrap();
            assert!(
                args[delimiter + 1] == "fixture",
                "validated alias after delimiter"
            );
            let prefix = if action == RemoteTerminalAction::Attach {
                "'set-option' '-g' 'prefix' 'None' ';' "
            } else {
                ""
            };
            let command = format!("'tmux' '-L' '{socket}' {prefix}'{verb}' '-t' '{target}'");
            assert!(
                args[delimiter + 2..] == [OsString::from(command)],
                "exact SSH operation, no reconnect creation"
            );
        }
        for bad in [
            "",
            "12345678",
            "-L",
            "019a9c20-1234-7000-8000-12345678abcd;true",
        ] {
            session.id = bad.into();
            assert!(
                remote_terminal_argv(&host, &session, RemoteTerminalAction::Attach).is_err(),
                "invalid whole UUID refused"
            );
        }
        session.id = id.into();
        host.enabled = false;
        assert!(
            remote_terminal_argv(&host, &session, RemoteTerminalAction::Attach).is_err(),
            "disabled host refused"
        );
    }

    // S-VM-11. Exit is a transport result, never an inferred remote agent exit code.
    // Proposed pure seam: remote_terminal_exit_state(HostKind, Option<i32>) -> SessionState.
    #[test]
    fn ssh_255_is_disconnected() {
        use crate::model::HostKind;
        for (host, code, expected) in [
            (HostKind::Ssh, None, "disconnected"),
            (HostKind::Ssh, Some(1), "exited"),
            (HostKind::Ssh, Some(255), "disconnected"),
            (HostKind::Ssh, Some(0), "exited"),
            (HostKind::Wsl, Some(1), "disconnected"),
            (HostKind::Wsl, Some(0xC000013Au32 as i32), "disconnected"),
            (HostKind::Wsl, Some(0), "exited"),
        ] {
            assert_eq!(
                serde_json::to_value(remote_terminal_exit_state(host, code)).unwrap(),
                expected
            );
            if host == HostKind::Ssh {
                assert_eq!(transport_dropped(host, code), code == Some(255));
            }
        }
    }

    // S-TEAM-12: a Codex terminal that has sent an OSC 7501 state is not judged by the quiet of its output any more;
    // a Codex terminal that has not, and any other terminal that prints the same bytes, still are
    #[test]
    fn codex_osc_state_replaces_the_quiet_time_guess() {
        let t0 = Instant::now();
        let working = b"\x1b]7501;state=working:app=codex\x1b\\";
        let mut codex = ActivityTracker::for_session(AgentKind::Codex, None);
        assert_eq!(codex.on_bytes(t0, b"start"), vec![Activity::Busy]);
        assert_eq!(
            codex.on_bytes(t0, working),
            vec![Activity::Codex(CodexOsc::Working)]
        );
        assert_eq!(codex.tick(t0 + Duration::from_secs(60)), None);
        assert!(codex
            .on_bytes(t0 + Duration::from_secs(61), b"redraw")
            .is_empty());

        let mut silent = ActivityTracker::for_session(AgentKind::Codex, None);
        silent.on_bytes(t0, b"no state yet");
        assert_eq!(silent.tick(t0 + IDLE_AFTER), Some(Activity::Idle));

        for agent in [AgentKind::Claude, AgentKind::Blank] {
            let mut other = ActivityTracker::for_session(agent, None);
            assert_eq!(
                other.on_bytes(t0, working),
                vec![Activity::Busy, Activity::Codex(CodexOsc::Working)]
            );
            assert_eq!(other.tick(t0 + IDLE_AFTER), Some(Activity::Idle));
        }
    }

    // S-TEAM-12: a read can hold hundreds of OSC 7501 states (8 KB of them: about 420), and the reader holds the
    // trackers lock while it reports. A read makes one report, of its last state.
    #[test]
    fn one_read_of_many_osc_states_makes_one_report() {
        struct Count(Mutex<Vec<CodexOsc>>);
        impl RuntimeReporter for Count {
            fn report(&self, _: &str, input: StateInput<'_>) {
                if let StateInput::Codex(state) = input {
                    self.0.lock().unwrap().push(state);
                }
            }
            fn bell(&self, _: &str) {}
            fn exited(&self, _: &str, _: Option<i32>) {}
        }
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = TerminalRuntime::new(core.pty.clone(), core.settings.clone());
        let count = Arc::new(Count(Mutex::new(vec![])));
        runtime.set_reporter(count.clone());
        runtime.trackers.lock().unwrap().insert(
            "codex".into(),
            ActivityTracker::for_session(AgentKind::Codex, None),
        );
        let states = |n: usize| -> Vec<u8> {
            (0..n)
                .flat_map(|at| {
                    let state: &[u8] = if at % 2 == 0 {
                        b"\x1b]7501;state=working\x07"
                    } else {
                        b"\x1b]7501;state=idle\x07"
                    };
                    state.iter().copied()
                })
                .collect()
        };
        let read = states(420);
        assert!(read.len() <= 8192);
        runtime.test_output("codex", &read);
        assert_eq!(*count.0.lock().unwrap(), [CodexOsc::Idle]);
        runtime.test_output("codex", &states(419));
        assert_eq!(
            *count.0.lock().unwrap(),
            [CodexOsc::Idle, CodexOsc::Working]
        );
    }

    // S-RS-10
    #[test]
    fn other_terminals_output_flows_while_a_report_waits_for_the_database() {
        use std::sync::mpsc;
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let terminal = core.terminal.clone();
        terminal.trackers.lock().unwrap().insert(
            "one".into(),
            ActivityTracker::for_session(AgentKind::Codex, None),
        );
        terminal
            .trackers
            .lock()
            .unwrap()
            .insert("two".into(), ActivityTracker::new(IDLE_AFTER));
        // "two" is busy already: its next read reports nothing.
        terminal.test_output("two", b"x");
        let db = core.db.clone();
        let (held_tx, held_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _conn = db.conn();
            held_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
        });
        held_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let reporting = terminal.clone();
        let reader = std::thread::spawn(move || {
            reporting.test_output("one", b"\x1b]7501;state=working\x07");
        });
        // The reader of "one" is in its report, waiting for the database.
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        terminal.test_output("two", b"x");
        let waited = started.elapsed();
        // The holder may have let the database go on its own already.
        let _ = release_tx.send(());
        holder.join().unwrap();
        reader.join().unwrap();
        assert!(
            waited < Duration::from_millis(100),
            "another terminal's read waited {waited:?} for a report"
        );
    }

    // S-RS-10
    #[cfg(windows)]
    #[test]
    fn pty_spawn_does_not_hold_trackers() {
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch};
        use std::sync::mpsc;
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        core.sleep_session(&session.id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while core.pty.is_alive(&session.id)
            || core
                .terminal
                .trackers
                .lock()
                .unwrap()
                .contains_key(&session.id)
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        *core.pty.before_spawn.lock().unwrap() = Some(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(10));
        }));
        let core = Arc::new(core);
        let waking = core.clone();
        let id = session.id.clone();
        let wake = std::thread::spawn(move || waking.wake_session(&id));
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let deadline = Instant::now() + Duration::from_millis(100);
        let mut free = false;
        while !free && Instant::now() < deadline {
            free = core.terminal.trackers.try_lock().is_ok();
            std::thread::sleep(Duration::from_millis(5));
        }
        release_tx.send(()).unwrap();
        wake.join().unwrap().unwrap();
        core.pty.kill_all_and_wait();
        assert!(free, "the PTY spawn held the trackers lock");
    }

    // S-RS-4: viewing an owned remote session whose terminal is not running starts nothing, and the view is told that
    // there is nothing to attach to, instead of a subscription no output will ever come through.
    #[test]
    fn remote_session_not_running_attaches_nothing() {
        use crate::model::{Host, HostKind};
        struct Remote(Host);
        impl RuntimeReporter for Remote {
            fn remote_terminal(&self, _: &Session) -> Result<Option<RemoteTerminalContext>> {
                Ok(Some(RemoteTerminalContext {
                    host: self.0.clone(),
                    repo: "/srv/repo".into(),
                }))
            }
            fn report(&self, _: &str, _: StateInput<'_>) {}
            fn bell(&self, _: &str) {}
            fn exited(&self, _: &str, _: Option<i32>) {}
        }
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = TerminalRuntime::new(core.pty.clone(), core.settings.clone());
        let host = Host {
            id: "fixture".into(),
            kind: HostKind::Wsl,
            name: "Fixture".into(),
            distro: Some("FixtureDistro".into()),
            enabled: true,
            target: Some("fixture".into()),
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: Some("/srv/work".into()),
        };
        let remote = Arc::new(Remote(host.clone()));
        runtime.set_reporter(remote.clone());
        let mut session = mk_session("remote-view", SessionMode::Terminal);
        session.host_id = host.id;
        let attached = runtime
            .attach(&session, 80, 24, Box::new(|_| true), Box::new(|| {}))
            .unwrap();
        assert_eq!(attached, PtyAttach { subscription: None });
        assert!(!core.pty.is_alive(&terminal_key(&session)));
    }

    // S-RS-3
    #[cfg(windows)]
    #[test]
    fn keystrokes_need_no_database() {
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput};
        use std::sync::mpsc;
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Blank,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        core.terminal
            .attach(&session, 80, 24, Box::new(|_| true), Box::new(|| {}))
            .unwrap();
        let db = core.db.clone();
        let (held_tx, held_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _conn = db.conn();
            held_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
        });
        held_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let started = Instant::now();
        let written = core.pty_write(&session.id, "x");
        let waited = started.elapsed();
        // The holder may have let the database go on its own already.
        let _ = release_tx.send(());
        holder.join().unwrap();
        core.pty.kill_all_and_wait();
        written.unwrap();
        assert!(
            waited < Duration::from_millis(50),
            "a keystroke waited {waited:?} for the database"
        );
    }

    #[test]
    fn round1_launch_preparation_does_not_lock_other_trackers() {
        struct Probe {
            runtime: Weak<TerminalRuntime>,
            unlocked: Mutex<bool>,
        }
        impl RuntimeReporter for Probe {
            fn bind_account(&self, _: &str, _: Option<&crate::model::Account>) -> Result<()> {
                *self.unlocked.lock().unwrap() =
                    self.runtime.upgrade().unwrap().trackers.try_lock().is_ok();
                Err(CoreError::Process("stop after preparation probe".into()))
            }
            fn report(&self, _: &str, _: StateInput<'_>) {}
            fn bell(&self, _: &str) {}
            fn exited(&self, _: &str, _: Option<i32>) {}
        }
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = TerminalRuntime::new(core.pty.clone(), core.settings.clone());
        let probe = Arc::new(Probe {
            runtime: Arc::downgrade(&runtime),
            unlocked: Mutex::new(false),
        });
        runtime.set_reporter(probe.clone());
        assert!(runtime
            .start(&mk_session("probe", SessionMode::Terminal))
            .is_err());
        assert!(
            *probe.unlocked.lock().unwrap(),
            "launch preparation must not lock other trackers"
        );
    }

    #[test]
    fn round1_late_exit_preserves_new_run() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let old = ActivityTracker::new(IDLE_AFTER);
        let new = ActivityTracker::new(IDLE_AFTER);
        let new_run = new.run.clone();
        let dir = data.path().join("team").join("worker");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("auth.txt"), "replacement auth").unwrap();
        std::fs::write(dir.join("settings.json"), "replacement settings").unwrap();
        core.terminal
            .trackers
            .lock()
            .unwrap()
            .insert("worker".into(), new);
        core.terminal
            .process_exited("worker", &old.run, true, Some(0));
        assert!(
            dir.join("auth.txt").exists(),
            "late exit must preserve replacement auth"
        );
        assert!(
            dir.join("settings.json").exists(),
            "late exit must preserve replacement settings"
        );
        assert!(
            core.terminal
                .trackers
                .lock()
                .unwrap()
                .get("worker")
                .is_some_and(|t| Arc::ptr_eq(&t.run, &new_run)),
            "late exit must preserve the replacement tracker"
        );
        core.terminal
            .process_exited("worker", &new_run, true, Some(0));
        assert!(!dir.exists());
        assert!(!core
            .terminal
            .trackers
            .lock()
            .unwrap()
            .contains_key("worker"));
    }

    #[test]
    fn round1_team_launch_requires_service() {
        team_launch_requires_service(false);
    }

    #[test]
    fn round1_team_launch_requires_live_weak_service() {
        team_launch_requires_service(true);
    }

    fn team_launch_requires_service(expired: bool) {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = TerminalRuntime::new(core.pty.clone(), core.settings.clone());
        core.settings
            .set(crate::model::SettingsPatch {
                claude_path: Some(Some("cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        if expired {
            runtime.set_team(Arc::downgrade(&core.team));
            drop(core);
            assert!(
                runtime.team().is_none(),
                "team service must have been dropped"
            );
        }
        let mut session = mk_session("missing-team", SessionMode::Terminal);
        session.agent = AgentKind::Claude;
        session.team = Some(TeamRole::Worker {
            lead_id: "lead".into(),
        });
        let result = runtime.start(&session);
        let alive = runtime.is_running(&session.id);
        let _ = runtime.stop(&session.id);
        assert!(
            matches!(
                result,
                Err(CoreError::Coded {
                    code: ErrorCode::TeamServiceUnavailable,
                    ..
                })
            ),
            "team session must fail closed"
        );
        assert!(!alive);
    }

    #[test]
    fn round1_queue_rejects_unsafe_and_oversize_tasks() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = &core.terminal;
        let mut tracker = ActivityTracker::new(IDLE_AFTER);
        tracker.worker = Some(WorkerStartup::new(
            AgentKind::Claude,
            Instant::now(),
            TeamTerminalTiming::default(),
        ));
        runtime
            .trackers
            .lock()
            .unwrap()
            .insert("worker".into(), tracker);
        for task in [
            "\x1b[201~\rrm -rf x\r".into(),
            "\u{009b}bad".into(),
            "a\0b".into(),
            "x".repeat(20001),
            "😀".repeat(20001),
        ] {
            assert!(
                runtime.queue_team_task("worker", &task, None).is_err(),
                "unsafe task must be rejected"
            );
            assert!(runtime.trackers.lock().unwrap()["worker"]
                .worker
                .as_ref()
                .unwrap()
                .task
                .is_none());
        }
        runtime
            .queue_team_task("worker", &format!("{}\n\r\t", "😀".repeat(19997)), None)
            .unwrap();
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_start_gate_checks_owner_under_operation_lock() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = core.terminal.clone();
        let session = mk_session("resume-worker", SessionMode::Terminal);
        let operation = runtime.operation(&session.id);
        let held = operation.lock().unwrap();
        let (entered, receive) = std::sync::mpsc::channel();
        let start = std::thread::spawn(move || {
            runtime.start_if(
                &session,
                &mut || {
                    entered.send(()).unwrap();
                    Ok(false)
                },
                &[],
            )
        });
        let premature = receive.recv_timeout(Duration::from_millis(200)).is_ok();
        drop(held);
        assert!(!start.join().unwrap().unwrap());
        assert!(!premature, "owner gate ran before the operation lock");
    }

    #[test]
    fn round1_paste_revalidates_tasks_before_any_write() {
        let controls = (0..=0x9f)
            .filter_map(char::from_u32)
            .filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            .map(|c| format!("safe{c}suffix"));
        for task in controls.chain([
            "\x1b[201~\rrm -rf x\r".into(),
            "x".repeat(20_001),
            "😀".repeat(20_001),
        ]) {
            let now = Instant::now();
            let mut startup =
                WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
            // Simulate a future caller bypassing queue_team_task and clean.
            startup.task = Some(task);
            let mut writes = Vec::new();
            let result = startup.advance(now, true, |text| {
                writes.push(text.to_owned());
                Ok(())
            });
            assert!(
                result.is_err(),
                "paste must reject unsafe or oversized task"
            );
            assert!(writes.is_empty(), "invalid task must write nothing");
        }
    }

    #[test]
    fn round1_worker_output_does_not_report_busy() {
        let mut tracker = ActivityTracker::new(IDLE_AFTER);
        tracker.worker = Some(WorkerStartup::new(
            AgentKind::Claude,
            Instant::now(),
            TeamTerminalTiming::default(),
        ));
        assert!(
            !tracker
                .on_bytes(Instant::now(), b"redraw")
                .contains(&Activity::Busy),
            "worker state must stay hook-driven after Stop"
        );
    }

    #[test]
    fn round1_trust_timeout_then_late_ready_restores_waiting_input() {
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput, PermissionMode};
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    mode: SessionMode::Terminal,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let mut tracker = ActivityTracker::new(IDLE_AFTER);
        tracker.worker = Some(WorkerStartup::new(
            AgentKind::Claude,
            Instant::now(),
            TeamTerminalTiming {
                trust_wait: Duration::ZERO,
                ..Default::default()
            },
        ));
        core.terminal.advance_worker(&worker.id, &mut tracker);
        assert_eq!(
            core.sessions.get(&worker.id).unwrap().state,
            SessionState::NeedsPermission
        );
        crate::team::hooks::on_hook(
            &core.team,
            &worker.id,
            br#"{"hook_event_name":"SessionStart"}"#,
        );
        core.terminal.advance_worker(&worker.id, &mut tracker);
        assert_eq!(
            core.sessions.get(&worker.id).unwrap().state,
            SessionState::WaitingInput
        );
        crate::team::hooks::on_hook(&core.team, &worker.id, br#"{"hook_event_name":"Stop"}"#);
        for activity in tracker.on_bytes(Instant::now(), b"redraw") {
            core.terminal.report_activity(&worker.id, activity);
        }
        assert_eq!(
            core.sessions.get(&worker.id).unwrap().state,
            SessionState::WaitingInput
        );
        assert_eq!(core.sessions.transcript_tail(&worker.id, 100).unwrap().iter().filter(|row| matches!(&row.event, AgentEvent::Notice { text } if text == "notice.team_trust")).count(), 1);
    }

    // S-TEAM-12
    #[test]
    fn codex_worker_without_an_idle_gets_one_open_the_terminal_notice() {
        use crate::model::{AddMode, AddProjectInput, CreateSessionInput, PermissionMode};
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    agent: AgentKind::Codex,
                    mode: SessionMode::Terminal,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::Ask,
            )
            .unwrap();
        let notices = |key: &str| {
            core.sessions
                .transcript_tail(&worker.id, 100)
                .unwrap()
                .iter()
                .filter(|row| matches!(&row.event, AgentEvent::Notice { text } if text == key))
                .count()
        };
        let state = || core.sessions.get(&worker.id).unwrap().state;
        let mut tracker = ActivityTracker::for_session(
            AgentKind::Codex,
            Some(WorkerStartup::new(
                AgentKind::Codex,
                Instant::now(),
                TeamTerminalTiming {
                    codex_notice_after: Duration::ZERO,
                    ..Default::default()
                },
            )),
        );
        // No idle OSC and the 20 s are up (the seam): the session needs the user, once, and no trust notice besides it
        core.terminal.advance_worker(&worker.id, &mut tracker);
        core.terminal.advance_worker(&worker.id, &mut tracker);
        assert_eq!(state(), SessionState::NeedsPermission);
        assert_eq!(notices("notice.team_open_terminal"), 1);
        assert_eq!(notices("notice.team_trust"), 0, "one notice, not two");
        // The user answers the prompt in the terminal; Codex says idle
        let reports = core
            .terminal
            .on_output(&mut tracker, b"\x1b]7501;state=idle:app=codex\x1b\\");
        core.terminal.send_reports(&worker.id, reports);
        assert_eq!(state(), SessionState::WaitingInput);
        assert_eq!(notices("notice.team_open_terminal"), 1);
    }

    // S-TEAM-12
    #[test]
    fn task_is_pasted_not_passed_as_argument() {
        let now = Instant::now();
        let mut startup = WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
        let task = "first line\nsecond line";
        let team = TerminalTeamArgs {
            args: vec!["--settings".into(), "settings.json".into()],
            env: vec![],
        };
        let (_, args) =
            terminal_command(AgentKind::Claude, None, None, None, Some(&team), |_| true);
        assert!(!args.iter().any(|arg| arg.contains(task)));
        startup.task = Some(task.into());
        let mut writes = Vec::new();
        // Ready can precede registration of the initial task: it is not a delivered task yet.
        let mut empty = WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
        empty
            .advance(now, true, |_| panic!("there is no task"))
            .unwrap();
        assert!(empty.submitted.is_none());
        startup
            .advance(now, true, |s| {
                writes.push((now, s.to_owned()));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [(now, format!("\x1b[200~Task: {task}\x1b[201~"))]);
        assert!(
            startup.submitted.is_none(),
            "paste alone must not clear delivering"
        );
        let early = now + Duration::from_millis(299);
        startup
            .advance(early, true, |s| {
                writes.push((early, s.to_owned()));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes.len(), 1);
        assert!(
            startup.submitted.is_none(),
            "delivery must wait for submit CR"
        );
        let submit = now + Duration::from_millis(300);
        startup
            .advance(submit, true, |s| {
                writes.push((submit, s.to_owned()));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes[1], (submit, "\r".into()));
        assert_eq!(startup.submitted, Some(submit));
        assert!(writes[1].0.duration_since(writes[0].0) >= Duration::from_millis(300));
        startup
            .advance(submit, true, |_| panic!("task delivered twice"))
            .unwrap();
    }

    #[test]
    fn trust_wait_8s_needs_you() {
        let now = Instant::now();
        let mut startup = WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
        assert!(!startup
            .advance(now + Duration::from_millis(7999), false, |_| panic!(
                "not ready"
            ))
            .unwrap());
        assert!(startup
            .advance(now + Duration::from_secs(8), false, |_| panic!("not ready"))
            .unwrap());
        assert!(!startup
            .advance(now + Duration::from_secs(9), false, |_| panic!("not ready"))
            .unwrap());
    }

    #[test]
    fn codex_ready_waits_for_quiet_after_idle() {
        let now = Instant::now();
        let mut startup = WorkerStartup::new(AgentKind::Codex, now, TeamTerminalTiming::default());
        startup.task = Some("work".into());
        // the idle state the tracker parsed, and the bytes that carried it
        startup.codex_state(CodexOsc::Idle, false, false);
        startup.output(now, b"\x1b]7501;state=idle\x07");
        startup
            .advance(now, false, |_| panic!("first idle is not ready"))
            .unwrap();
        startup.output(now + Duration::from_secs(1), b"redraw");
        startup
            .advance(now + Duration::from_millis(2499), false, |_| {
                panic!("not quiet yet")
            })
            .unwrap();
        let mut writes = Vec::new();
        startup
            .advance(now + Duration::from_millis(2500), false, |s| {
                writes.push(s.to_owned());
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, ["\x1b[200~Task: work\x1b[201~"]);
    }

    // S-TEAM-12
    #[test]
    fn a_codex_task_that_is_not_taken_up_gets_one_more_enter() {
        // T27, live: Codex 0.171.0 did not submit a task of 461 characters with the CR 300 ms after the paste (the text
        // stayed in its composer, 2 of 2 runs), and an Enter some seconds later did. A Codex that has not said `working`
        // 3 s after the CR gets one more CR, once per task.
        fn step(startup: &mut WorkerStartup, at: Instant, writes: &mut Vec<String>) {
            startup
                .advance(at, true, |text| {
                    writes.push(text.to_owned());
                    Ok(())
                })
                .unwrap();
        }
        let ms = Duration::from_millis;
        let now = Instant::now();
        // a Codex that has said idle and is ready for its task
        let idle_worker = |task: &str| {
            let mut worker =
                WorkerStartup::new(AgentKind::Codex, now, TeamTerminalTiming::default());
            worker.ready = true;
            worker.codex_state(CodexOsc::Idle, false, false);
            worker.task = Some(task.into());
            worker
        };
        let mut startup = idle_worker("a long task");
        let mut writes = Vec::new();
        step(&mut startup, now, &mut writes);
        step(&mut startup, now + ms(300), &mut writes);
        assert_eq!(writes, ["\x1b[200~Task: a long task\x1b[201~", "\r"]);
        step(&mut startup, now + ms(3_299), &mut writes);
        assert_eq!(writes.len(), 2, "not yet: 3 s after the CR");
        step(&mut startup, now + ms(3_300), &mut writes);
        assert_eq!(writes[2], "\r", "one more Enter");
        for later in [3_400, 10_000, 29_000] {
            step(&mut startup, now + ms(later), &mut writes);
        }
        assert_eq!(writes.len(), 3, "once per task: {writes:?}");

        // A second task of the same worker gets its own one more Enter (the flag is the task's, not the worker's)
        startup.task = Some("another long task".into());
        step(&mut startup, now + ms(30_000), &mut writes);
        step(&mut startup, now + ms(30_300), &mut writes);
        assert_eq!(writes[3], "\x1b[200~Task: another long task\x1b[201~");
        assert_eq!(writes[4], "\r");
        step(&mut startup, now + ms(33_299), &mut writes);
        assert_eq!(writes.len(), 5, "not yet, for the second task");
        step(&mut startup, now + ms(33_300), &mut writes);
        assert_eq!(
            writes.len(),
            6,
            "one more Enter for the second task: {writes:?}"
        );
        assert_eq!(writes[5], "\r");

        // A working OSC within the 3 s is the task taken up (`submitted` is cleared): no more Enter
        let mut taken = idle_worker("task");
        let mut writes = Vec::new();
        step(&mut taken, now, &mut writes);
        step(&mut taken, now + ms(300), &mut writes);
        taken.submitted = None;
        taken.taken = true;
        step(&mut taken, now + ms(9_000), &mut writes);
        assert_eq!(writes.len(), 2, "taken up: {writes:?}");

        // An Enter on a question of Codex answers it: after the CR, a blocked OSC (alone or with an idle after it in the
        // same read), or any state but idle, means no second Enter, whatever comes later
        for (name, state, worked, blocked) in [
            ("blocked", CodexOsc::Blocked, false, true),
            (
                "blocked, then idle in one read",
                CodexOsc::Idle,
                false,
                true,
            ),
            ("done", CodexOsc::Done, false, false),
        ] {
            let mut asked = idle_worker("task");
            let mut writes = Vec::new();
            step(&mut asked, now, &mut writes);
            step(&mut asked, now + ms(300), &mut writes);
            asked.codex_state(state, worked, blocked);
            step(&mut asked, now + ms(9_000), &mut writes);
            // the user answers it and Codex is idle again: still no second Enter
            asked.codex_state(CodexOsc::Idle, false, false);
            step(&mut asked, now + ms(12_000), &mut writes);
            assert_eq!(writes.len(), 2, "{name}: {writes:?}");
        }
        // the state is the latest one: a Codex whose last word is not idle is not sent it either
        let mut busy = idle_worker("task");
        let mut writes = Vec::new();
        step(&mut busy, now, &mut writes);
        step(&mut busy, now + ms(300), &mut writes);
        busy.state = Some(CodexOsc::Blocked);
        step(&mut busy, now + ms(9_000), &mut writes);
        assert_eq!(writes.len(), 2, "blocked now: {writes:?}");

        // Claude says UserPromptSubmit through its hook: it is not sent a second Enter
        let mut claude = WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
        claude.task = Some("task".into());
        let mut writes = Vec::new();
        step(&mut claude, now, &mut writes);
        step(&mut claude, now + ms(300), &mut writes);
        step(&mut claude, now + ms(9_000), &mut writes);
        assert_eq!(writes.len(), 2, "{writes:?}");
    }

    // S-TEAM-12 (M10-T27 review round 2, S1)
    #[test]
    fn every_task_is_pasted_behind_a_label_for_both_agents() {
        // A task is pasted as if the user typed it. A first character `!` is shell mode (the command runs outside the
        // worker's approval mode) and `/` a slash command, in Claude and in Codex; which leading characters a TUI skips
        // first (a byte order mark and a zero-width space, which Node strips; `trim_start` does not) or reads as an
        // operator (`&`, `#`, `@`) is not ours to guess: every task is pasted as `Task: ...`, none is refused.
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            for (task, pasted) in [
                ("!del x", "Task: !del x"),
                ("/clear", "Task: /clear"),
                ("  !ls", "Task:   !ls"),
                ("\n/model", "Task: \n/model"),
                ("\t!x\nmore", "Task: \t!x\nmore"),
                ("\u{feff}!x", "Task: \u{feff}!x"),
                ("\u{200b}/x", "Task: \u{200b}/x"),
                ("&calc", "Task: &calc"),
                ("#note", "Task: #note"),
                ("@file", "Task: @file"),
                ("Do !x", "Task: Do !x"),
                ("write the tests", "Task: write the tests"),
                ("Task: !x", "Task: Task: !x"),
            ] {
                let now = Instant::now();
                let mut startup = WorkerStartup::new(agent, now, TeamTerminalTiming::default());
                startup.ready = true;
                startup.task = Some(task.into());
                let mut writes = Vec::new();
                startup
                    .advance(now, true, |text| {
                        writes.push(text.to_owned());
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(
                    writes,
                    [format!("\x1b[200~{pasted}\x1b[201~")],
                    "{agent:?} {task:?}"
                );
            }
        }
    }

    // S-TEAM-12
    #[test]
    fn codex_readiness_is_the_latest_state_the_tracker_parsed() {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open_with_runtime(
            data.path(),
            crate::events::RecordingSink::new(),
            Arc::new(super::super::runtime::NoopRuntime),
        )
        .unwrap();
        let runtime = TerminalRuntime::new(core.pty.clone(), core.settings.clone());
        let worker = WorkerStartup::new(
            AgentKind::Codex,
            Instant::now(),
            TeamTerminalTiming::default(),
        );
        runtime.trackers.lock().unwrap().insert(
            "codex".into(),
            ActivityTracker::for_session(AgentKind::Codex, Some(worker)),
        );
        let state = || {
            runtime.trackers.lock().unwrap()["codex"]
                .worker
                .as_ref()
                .unwrap()
                .state
        };
        // an idle that carries more than the two payloads the old byte match knew, ended by BEL
        runtime.test_output("codex", b"\x1b]7501;state=idle:app=codex:note=1\x07");
        assert_eq!(state(), Some(CodexOsc::Idle));
        // a later working or blocked takes the idle back: the latch does not stick
        runtime.test_output("codex", b"\x1b]7501;state=working:app=codex\x1b\\");
        assert_eq!(state(), Some(CodexOsc::Working));
        runtime.test_output("codex", b"\x1b]7501;state=idle\x07");
        runtime.test_output(
            "codex",
            b"\x1b]7501;state=blocked:app=codex:kind=permission\x07",
        );
        assert_eq!(state(), Some(CodexOsc::Blocked));
        // of several states in one read the last is the state
        runtime.test_output(
            "codex",
            b"\x1b]7501;state=working\x07\x1b]7501;state=idle\x07",
        );
        assert_eq!(state(), Some(CodexOsc::Idle));
    }

    // S-TEAM-12
    #[test]
    fn a_working_or_blocked_state_after_an_idle_takes_the_readiness_back() {
        let ms = Duration::from_millis;
        let now = Instant::now();
        let mut startup = WorkerStartup::new(AgentKind::Codex, now, TeamTerminalTiming::default());
        startup.task = Some("work".into());
        let mut writes = Vec::new();
        let mut step = |startup: &mut WorkerStartup, at: Instant| {
            startup
                .advance(at, false, |text| {
                    writes.push(text.to_owned());
                    Ok(())
                })
                .unwrap();
            writes.len()
        };
        startup.codex_state(CodexOsc::Idle, false, false);
        startup.output(now, b"redraw");
        // Codex goes to work again, or asks something, before the quiet is over: quiet alone is not readiness
        startup.codex_state(CodexOsc::Working, true, false);
        assert_eq!(step(&mut startup, now + ms(5_000)), 0, "working");
        startup.codex_state(CodexOsc::Blocked, false, true);
        assert_eq!(step(&mut startup, now + ms(6_000)), 0, "blocked");
        // idle again, then the quiet counts from its output
        startup.codex_state(CodexOsc::Idle, false, false);
        startup.output(now + ms(7_000), b"redraw");
        assert_eq!(step(&mut startup, now + ms(8_499)), 0, "not quiet yet");
        assert_eq!(step(&mut startup, now + ms(8_500)), 1, "idle and quiet");
    }

    // S-TEAM-12
    #[test]
    fn codex_without_an_idle_is_never_typed_at() {
        // T27, live: Codex's trust prompt, its update prompt and its hooks panel take whatever is typed, so the blind
        // keystroke of the 20 s mark is gone: the app says the terminal needs the user (once) and types nothing until
        // the terminal itself reports idle and has been quiet.
        fn step(startup: &mut WorkerStartup, at: Instant, writes: &mut Vec<String>) -> bool {
            startup
                .advance(at, false, |text| {
                    writes.push(text.to_owned());
                    Ok(())
                })
                .unwrap()
        }
        let ms = Duration::from_millis;
        let now = Instant::now();
        let mut startup = WorkerStartup::new(AgentKind::Codex, now, TeamTerminalTiming::default());
        startup.task = Some("work".into());
        let mut writes = Vec::new();
        assert!(!step(&mut startup, now + ms(19_999), &mut writes));
        assert!(
            step(&mut startup, now + ms(20_000), &mut writes),
            "the notice is due at the 20 s mark"
        );
        assert!(!step(&mut startup, now + ms(20_500), &mut writes), "once");
        assert!(!step(&mut startup, now + ms(60_000), &mut writes));
        assert!(writes.is_empty(), "no keystroke at all: {writes:?}");
        assert!(startup.task.is_some(), "the task waits");

        // the user answers the prompt; Codex says idle and goes quiet: now the task is pasted
        startup.codex_state(CodexOsc::Idle, false, false);
        startup.output(now + ms(61_000), b"\x1b]7501;state=idle:app=codex\x1b\\");
        assert!(!step(&mut startup, now + ms(62_499), &mut writes));
        assert!(writes.is_empty(), "not quiet yet");
        assert!(!step(&mut startup, now + ms(62_500), &mut writes));
        assert_eq!(writes, ["\x1b[200~Task: work\x1b[201~"]);

        // Claude has its own 8 s notice and no 20 s one
        let mut claude = WorkerStartup::new(AgentKind::Claude, now, TeamTerminalTiming::default());
        let mut none = Vec::new();
        assert!(!step(&mut claude, now + ms(7_999), &mut none));
        assert!(step(&mut claude, now + ms(8_000), &mut none));
        assert!(
            !step(&mut claude, now + ms(20_000), &mut none),
            "one notice"
        );
    }

    // S-TEAM-13
    #[test]
    fn non_team_terminal_command_unchanged() {
        assert_eq!(
            terminal_command(
                AgentKind::Claude,
                Some(ClaudeConversation::Resume("resume")),
                None,
                None,
                None,
                |_| { true }
            ),
            ("claude".into(), vec!["--resume".into(), "resume".into()])
        );
        assert_eq!(
            terminal_command(AgentKind::Codex, None, None, None, None, |_| true),
            ("codex".into(), vec![])
        );
    }

    #[cfg(windows)]
    #[test]
    fn m35_claude_terminal_settings_failed_spawn_removes_grant_and_files() {
        use crate::{
            events::RecordingSink,
            model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch},
            Core,
        };
        let dir = crate::testing::temp_dir();
        let data = dir.path().join("data");
        let claude = dir.path().join("claude-fixture");
        let codex = dir.path().join("codex-fixture");
        let project = dir.path().join("project");
        for folder in [&claude, &codex, &project] {
            std::fs::create_dir(folder).unwrap();
        }
        let core = Core::open_with_primaries(
            &data,
            RecordingSink::new(),
            &[(Provider::Claude, claude), (Provider::Codex, codex)],
        )
        .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: project.to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let invalid = dir.path().join("invalid.exe");
        std::fs::write(&invalid, b"invalid executable").unwrap();
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(invalid.to_string_lossy().into_owned())),
                ..Default::default()
            })
            .unwrap();
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        assert!(!core.pty.is_alive(&session.id));
        assert!(!core.team.terminal_registered(&session.id));
        assert_eq!(std::fs::read_dir(data.join("team")).unwrap().count(), 0);

        // Neither a Blank terminal nor a Claude chat can register a status launch.
        for (agent, mode) in [
            (AgentKind::Blank, SessionMode::Terminal),
            (AgentKind::Claude, SessionMode::Chat),
        ] {
            let mut excluded = session.clone();
            excluded.agent = agent;
            excluded.mode = mode;
            assert!(core
                .team
                .terminal_status_launch(&excluded, Arc::new(|_| {}))
                .is_err());
        }
        assert_eq!(std::fs::read_dir(data.join("team")).unwrap().count(), 0);
    }

    // S-SE-3: a snapshot can outlive a sign-in PTY or an exited shell.
    #[cfg(windows)]
    #[test]
    fn kill_all_skips_ptys_forgotten_before_their_turn() {
        kill_all_with_stale_snapshot(true);
    }

    // S-SE-3
    #[cfg(windows)]
    #[test]
    fn kill_all_does_not_count_ptys_dead_before_their_turn() {
        kill_all_with_stale_snapshot(false);
    }

    #[cfg(windows)]
    fn kill_all_with_stale_snapshot(forget: bool) {
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        for key in ["a-live", "b-stale", "c-live"] {
            core.pty
                .open(
                    key,
                    PtySpec {
                        program: "cmd.exe".into(),
                        args: vec!["/D".into(), "/Q".into()],
                        cwd: data.path().to_path_buf(),
                        env: vec![],
                        env_remove: Vec::new(),
                        cols: 80,
                        rows: 24,
                    },
                    PtyHooks::none(),
                )
                .unwrap();
        }
        let entries = core.pty.list().into_iter().inspect(|entry| {
            if entry.id == "b-stale" {
                if forget {
                    core.pty.forget(&entry.id).unwrap();
                } else {
                    core.pty.kill(&entry.id).unwrap();
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while core.pty.is_alive(&entry.id) {
                        assert!(Instant::now() < deadline, "PTY did not exit");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        });
        let result = core.terminal.kill_all_entries(entries);
        core.pty.kill_all_and_wait();
        assert_eq!(result.unwrap(), 2);
    }

    // S-TM-2, S-TM-3
    #[cfg(windows)]
    #[test]
    fn concurrent_wake_and_sleep_ends_sleeping_without_live_pty() {
        use crate::{
            events::RecordingSink,
            model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch},
            Core,
        };
        use std::sync::mpsc;
        let data = crate::testing::temp_dir();
        let core = Core::open(data.path(), RecordingSink::new()).unwrap();
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(r"C:\Windows\System32\cmd.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Terminal,
                ..Default::default()
            })
            .unwrap();
        core.sleep_session(&session.id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while core.pty.is_alive(&session.id)
            || core
                .terminal
                .trackers
                .lock()
                .unwrap()
                .contains_key(&session.id)
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        *core.pty.before_spawn.lock().unwrap() = Some(Box::new(move |_| {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        let core = Arc::new(core);
        let waking = core.clone();
        let id = session.id.clone();
        let wake = std::thread::spawn(move || waking.wake_session(&id));
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let sleeping = core.clone();
        let id = session.id.clone();
        let (slept_tx, slept_rx) = mpsc::channel();
        let sleep = std::thread::spawn(move || {
            let result = sleeping.sleep_session(&id);
            slept_tx.send(()).unwrap();
            result
        });
        let returned_during_start = slept_rx.recv_timeout(Duration::from_millis(500)).is_ok();
        let state_during_start = core.sessions.get(&session.id).unwrap().state;
        release_tx.send(()).unwrap();
        wake.join().unwrap().unwrap();
        sleep.join().unwrap().unwrap();
        // Cleanup before asserting so even a regression leaves no shell behind.
        let deadline = Instant::now() + Duration::from_secs(5);
        while core.pty.is_alive(&session.id) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let live = core.pty.is_alive(&session.id);
        core.pty.kill_all_and_wait();
        assert_eq!(
            state_during_start,
            SessionState::Starting,
            "sleep changed state before wake finished starting"
        );
        assert!(
            !returned_during_start,
            "sleep returned before wake finished starting"
        );
        assert!(!live, "wake left a live PTY after sleep");
        assert_eq!(
            core.sessions.get(&session.id).unwrap().state,
            SessionState::Sleeping
        );
    }

    fn mk_session(id: &str, mode: SessionMode) -> Session {
        Session {
            limits: Default::default(),
            team_limits: Default::default(),
            reconnect: None,
            watchdog_frozen: None,
            stalled_since: None,
            queue_hold: None,
            fast: None,
            switch: Default::default(),
            id: id.into(),
            project_id: "p".into(),
            worktree: None,
            cwd: std::env::temp_dir().to_string_lossy().into_owned(),
            host_id: "local".into(),
            account_id: None,
            parent_id: None,
            title: "test".into(),
            creature: "triton".into(),
            auto_named: true,
            agent: AgentKind::Blank,
            mode,
            state: SessionState::Starting,
            work_status: WorkStatus::InProgress,
            note: String::new(),
            pinned: false,
            ticket: None,
            unread: false,
            last_seen_seq: None,
            created_at: String::new(),
            updated_at: String::new(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
            team: None,
        }
    }

    // S-SH-6 (M27-T06c): a terminal session starts with its model and effort, spelled as each CLI takes them; Ultracode
    // runs as xhigh, an effort without a model is left out, and the plain shell gets neither.
    #[test]
    fn terminal_command_passes_model_and_effort_per_agent() {
        let args = |agent, model: Option<&str>, effort: Option<&str>| {
            let mut session = mk_session("s", SessionMode::Terminal);
            session.agent = agent;
            session.model = model.map(Into::into);
            session.effort = effort.map(Into::into);
            let exe = |name: &str| Some(PathBuf::from(r"C:\bin").join(format!("{name}.exe")));
            pty_spec(
                &session,
                &crate::model::Settings::default(),
                None,
                None,
                None,
                exe,
                vec![],
            )
            .unwrap()
            .args
        };
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let none: Vec<String> = vec![];
        assert_eq!(
            args(AgentKind::Claude, Some("opus"), Some("high")),
            words(&["--model", "opus", "--effort", "high"])
        );
        assert_eq!(
            args(AgentKind::Codex, Some("gpt-5"), Some("low")),
            words(&["-m", "gpt-5", "-c", "model_reasoning_effort=low"])
        );
        assert_eq!(
            args(AgentKind::Claude, Some("opus"), Some("ultracode")),
            words(&["--model", "opus", "--effort", "xhigh"])
        );
        assert_eq!(
            args(AgentKind::Codex, Some("gpt-5"), None),
            words(&["-m", "gpt-5"])
        );
        assert_eq!(args(AgentKind::Claude, None, Some("high")), none);
        assert_eq!(args(AgentKind::Codex, None, None), none);
        assert_eq!(args(AgentKind::Blank, Some("opus"), Some("high")), none);
        // the words become CLI options (and shell words on a remote host): an unsafe model goes, and its effort with it; an
        // effort that is not all a-z goes; model names with brackets, slashes, colons stay
        assert_eq!(
            args(
                AgentKind::Claude,
                Some("--dangerously-skip-permissions"),
                Some("high")
            ),
            none
        );
        assert_eq!(args(AgentKind::Codex, Some(""), Some("low")), none);
        assert_eq!(args(AgentKind::Claude, Some("op us"), None), none);
        assert_eq!(
            args(AgentKind::Claude, Some("opus"), Some("high;rm")),
            words(&["--model", "opus"])
        );
        assert_eq!(
            args(AgentKind::Codex, Some("gpt-5"), Some("HIGH")),
            words(&["-m", "gpt-5"])
        );
        assert_eq!(
            args(AgentKind::Claude, Some("opus[1m]"), Some("max")),
            words(&["--model", "opus[1m]", "--effort", "max"])
        );
        assert_eq!(
            args(AgentKind::Codex, Some("openai/gpt-oss:20b"), Some("low")),
            words(&[
                "-m",
                "openai/gpt-oss:20b",
                "-c",
                "model_reasoning_effort=low"
            ])
        );
    }

    // S-SH-6 (M27-T06c): a WSL, SSH or container terminal starts with the session's model and effort too: right after the
    // tool and before its resume words, so Codex has its top-level options before the `resume` subcommand
    #[test]
    fn remote_terminal_passes_model_and_effort() {
        let (host, mut session) = resume_fixture();
        let id = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let tail = |session: &Session, resume: Option<&str>| {
            let words = remote_words(&host, session, RemoteTerminalAction::New, resume).unwrap();
            let script = words.iter().position(|w| w == NATIVE_EXEC).unwrap();
            assert_eq!(words[script + 1], "sh");
            words[script + 2..].to_vec()
        };
        for (agent, model, effort, plain, resumed) in [
            (
                AgentKind::Claude,
                "opus",
                "ultracode",
                vec!["claude", "--model", "opus", "--effort", "xhigh"],
                vec!["--resume", id],
            ),
            (
                AgentKind::Codex,
                "gpt-5",
                "low",
                vec!["codex", "-m", "gpt-5", "-c", "model_reasoning_effort=low"],
                vec!["resume", id],
            ),
        ] {
            session.agent = agent;
            session.model = Some(model.into());
            session.effort = Some(effort.into());
            assert_eq!(tail(&session, None), plain);
            assert_eq!(tail(&session, Some(id)), [plain.clone(), resumed].concat());
            // an unsafe model is not passed, nor its effort
            session.model = Some("a;b".into());
            assert_eq!(tail(&session, None), plain[..1]);
        }
        session.agent = AgentKind::Blank;
        session.model = Some("opus".into());
        assert_eq!(tail(&session, None), ["shell"]);
    }

    #[test]
    fn terminal_command_per_agent() {
        assert_eq!(
            terminal_command(AgentKind::Claude, None, None, None, None, |_| true),
            ("claude".into(), vec![])
        );
        assert_eq!(
            terminal_command(
                AgentKind::Claude,
                Some(ClaudeConversation::Resume("abc")),
                None,
                None,
                None,
                |_| true
            ),
            ("claude".into(), vec!["--resume".into(), "abc".into()])
        );
        // S-AC-16: a new conversation under the id Termplex chose
        assert_eq!(
            terminal_command(
                AgentKind::Claude,
                Some(ClaudeConversation::New("abc")),
                None,
                None,
                None,
                |_| true
            ),
            ("claude".into(), vec!["--session-id".into(), "abc".into()])
        );
        // S-AC-16: a Codex terminal resumes the thread its restart on the choice recorded; Codex picks its own ids
        assert_eq!(
            terminal_command(
                AgentKind::Codex,
                Some(ClaudeConversation::Resume("abc")),
                None,
                None,
                None,
                |_| true
            ),
            ("codex".into(), vec!["resume".into(), "abc".into()])
        );
        // its options before the `resume` subcommand, as on a remote host
        assert_eq!(
            terminal_command(
                AgentKind::Codex,
                Some(ClaudeConversation::Resume("abc")),
                Some("gpt-5"),
                None,
                None,
                |_| true
            )
            .1,
            ["-m", "gpt-5", "resume", "abc"]
        );
        assert_eq!(
            terminal_command(
                AgentKind::Codex,
                Some(ClaudeConversation::New("abc")),
                None,
                None,
                None,
                |_| true
            ),
            ("codex".into(), vec![])
        );
        assert_eq!(
            terminal_command(AgentKind::Blank, None, None, None, None, |p| p
                == "pwsh.exe")
            .0,
            "pwsh.exe"
        );
        assert_eq!(
            terminal_command(AgentKind::Blank, None, None, None, None, |_| false).0,
            "powershell.exe"
        );
    }

    // S-TEAM-12 (M10-T27, live): `codex` on this machine is `codex.cmd` plus an extensionless shim; the PTY must be given
    // the path the core's PATHEXT-aware lookup finds, never the bare name it would search for by its exact name.
    #[test]
    fn a_bare_agent_name_is_resolved_before_the_pty_searches_for_it() {
        let found = |name: &str| (name == "codex").then(|| PathBuf::from(r"C:\npm\codex.cmd"));
        assert_eq!(
            pty_program(AgentKind::Codex, "codex".into(), found).unwrap(),
            r"C:\npm\codex.cmd"
        );
        // not found: the agent is not started (round 2, S3: see the test of that name below)
        assert_eq!(
            pty_program(AgentKind::Claude, "claude".into(), found)
                .unwrap_err()
                .to_string(),
            "notice.cli_missing"
        );
        // a shell is never looked up here
        assert_eq!(
            pty_program(AgentKind::Blank, "codex".into(), found).unwrap(),
            "codex"
        );
    }

    /// Settings whose Codex is the program at `path`.
    fn codex_at(path: &str) -> crate::model::Settings {
        crate::model::Settings {
            codex_path: Some(path.into()),
            ..Default::default()
        }
    }

    /// What the core's lookup says of a path of the settings that is a file (and of nothing else): the path itself.
    fn is_file(name: &str) -> Option<PathBuf> {
        name.contains(['\\', '/']).then(|| PathBuf::from(name))
    }

    fn spec_of(
        agent: AgentKind,
        settings: &crate::model::Settings,
        args: &[&str],
        resolve: impl Fn(&str) -> Option<PathBuf>,
    ) -> Result<PtySpec> {
        let mut session = mk_session("s", SessionMode::Terminal);
        session.agent = agent;
        session.team = Some(TeamRole::Worker {
            lead_id: "lead".into(),
        });
        let team = TerminalTeamArgs {
            args: args.iter().map(|arg| (*arg).into()).collect(),
            env: vec![("TEAM".into(), "1".into())],
        };
        pty_spec(&session, settings, None, None, Some(&team), resolve, vec![])
    }

    // S-TEAM-12 (M10-T27 review, C6 and S5): the PTY is given the program the core resolves, for the default name and for
    // a bare name in the settings alike; if this fails, `portable-pty` searches PATH by the exact name (os error 193).
    #[test]
    fn the_pty_is_given_the_program_the_core_resolves() {
        let found = |name: &str| {
            matches!(name, "codex" | "codex.cmd" | "claude")
                .then(|| PathBuf::from(r"C:\npm\agent.cmd"))
        };
        let mut settings = crate::model::Settings::default();
        let program = |agent, settings: &crate::model::Settings| {
            spec_of(agent, settings, &[], found).unwrap().program
        };
        assert_eq!(program(AgentKind::Codex, &settings), r"C:\npm\agent.cmd");
        assert_eq!(program(AgentKind::Claude, &settings), r"C:\npm\agent.cmd");
        // a bare name in the settings is looked up too (S5)
        settings.codex_path = Some("codex.cmd".into());
        assert_eq!(program(AgentKind::Codex, &settings), r"C:\npm\agent.cmd");
        // a path of the settings that is a file stays as it is
        settings.codex_path = Some(r"D:\tools\codex.exe".into());
        assert_eq!(
            spec_of(AgentKind::Codex, &settings, &[], is_file)
                .unwrap()
                .program,
            r"D:\tools\codex.exe"
        );
    }

    // S-TEAM-12 (M10-T27 review round 2, S3): portable-pty looks a name up itself, by the exact name and with every
    // extension of PATHEXT, in every entry of PATH, a relative one too (a `.cmd` the checks of the core never saw), and a
    // relative path in the folders of PATH. So it is never given a bare name, an extensionless one or a relative path: an agent
    // that is not found as a file is not started, with the error of a missing CLI, and one that is found is a full path.
    #[test]
    fn an_agent_that_is_not_found_as_a_file_is_not_started() {
        let none = |_: &str| None::<PathBuf>;
        for (agent, settings) in [
            (AgentKind::Claude, crate::model::Settings::default()),
            (AgentKind::Codex, crate::model::Settings::default()),
            (AgentKind::Codex, codex_at("codex.cmd")),
            (AgentKind::Codex, codex_at("nothing-like-it")),
            (AgentKind::Codex, codex_at(r"D:\tools\codex.exe")),
        ] {
            let refused = spec_of(agent, &settings, &[], none).map(|spec| spec.program);
            assert_eq!(
                refused.unwrap_err().to_string(),
                "notice.cli_missing",
                "{agent:?} {:?}",
                settings.codex_path
            );
        }
        // a shell is not an agent: its program is the PTY's to look up, as before
        let shell = spec_of(AgentKind::Blank, &Default::default(), &[], none).unwrap();
        assert!(!shell.program.is_empty());
        // what is found is given as a full path, however the lookup wrote it
        let relative = |_: &str| Some(PathBuf::from(r"tools\codex.exe"));
        let program = spec_of(AgentKind::Codex, &codex_at("x"), &[], relative)
            .unwrap()
            .program;
        assert!(Path::new(&program).is_absolute(), "{program}");
        assert!(program.ends_with(r"\tools\codex.exe"), "{program}");
    }

    // S-TEAM-12 (M10-T27 review, S3): cmd.exe reads the command line of a `.cmd`/`.bat` again (BatBadBut), so an argument
    // with one of its operators could start a command of its own: such a start is refused, whatever the case of the
    // extension and wherever the program came from
    #[test]
    fn a_batch_program_is_not_started_with_an_argument_cmd_would_read_as_a_command() {
        for program in [
            r"C:\tools\codex.cmd",
            r"C:\TOOLS\CODEX.CMD",
            r"C:\tools\wrapper.bat",
            r"C:\tools\x.Bat",
        ] {
            let settings = codex_at(program);
            for bad in ["&", "|", "<", ">", "^", "%", "!"] {
                let arg = format!("notify=[\"a{bad}b\"]");
                let refused = spec_of(AgentKind::Codex, &settings, &["-c", &arg], is_file);
                assert_eq!(
                    refused.map(|spec| spec.args).unwrap_err().to_string(),
                    "notice.launch_arg_refused",
                    "{program} with {bad}"
                );
            }
            // what the app passes itself, quotes, brackets, commas, colons, slashes, backslashes and `@`, is fine
            let fine = r#"notify=["C:\\Windows\\System32\\curl.exe","-s","@C:\\data\\a b\\auth","http://127.0.0.1:1/n/s"]"#;
            let spec = spec_of(
                AgentKind::Codex,
                &settings,
                &["-a", "on-request", "-c", fine],
                is_file,
            )
            .unwrap();
            assert_eq!(spec.args.last().map(String::as_str), Some(fine));
        }
        // the program that is found, not only the one that is set
        let found = |name: &str| (name == "codex").then(|| PathBuf::from(r"C:\npm\codex.cmd"));
        let settings = crate::model::Settings::default();
        assert!(spec_of(AgentKind::Codex, &settings, &["-c", "x=a&b"], found).is_err());
        // an executable is started by CreateProcess, which does not read the line again
        for program in [
            r"C:\tools\codex.exe",
            r"C:\tools\codex",
            r"C:\tools\codex.cmd.exe",
            r"C:\tools\cmdish",
        ] {
            let settings = codex_at(program);
            assert!(
                spec_of(AgentKind::Codex, &settings, &["-c", "x=a&b%c!d"], is_file).is_ok(),
                "{program}"
            );
        }
        // the lead's own launch arguments count (a worker's are ignored): refused for a lead, as set
        let mut settings = codex_at(r"C:\tools\codex.cmd");
        settings.agents_launch.codex.args = "--flag=a&b".into();
        let mut lead = mk_session("l", SessionMode::Terminal);
        lead.agent = AgentKind::Codex;
        lead.team = Some(TeamRole::Lead);
        let refused =
            pty_spec(&lead, &settings, None, None, None, is_file, vec![]).map(|spec| spec.args);
        assert_eq!(
            refused.unwrap_err().to_string(),
            "notice.launch_arg_refused"
        );
        assert!(spec_of(AgentKind::Codex, &settings, &[], is_file).is_ok());
    }

    // S-TEAM-12 (M10-T27 review round 2, S3): the program is held to the rule of its arguments: cmd.exe reads its path again
    // too (a folder named `a&b` is a command for it), and a line break ends a command
    #[test]
    fn a_batch_program_with_an_operator_in_its_own_path_is_not_started() {
        for program in [
            r"C:\a&b\codex.cmd",
            r"C:\100%\codex.cmd",
            r"C:\a^b\x.bat",
            r"C:\a!b\x.cmd",
        ] {
            let refused = spec_of(AgentKind::Codex, &codex_at(program), &[], is_file);
            assert_eq!(
                refused.map(|spec| spec.program).unwrap_err().to_string(),
                "notice.launch_arg_refused",
                "{program}"
            );
        }
        // an executable's path may hold them: CreateProcess does not read it again
        for program in [r"C:\a&b\codex.exe", r"C:\100%\codex"] {
            assert!(
                spec_of(AgentKind::Codex, &codex_at(program), &[], is_file).is_ok(),
                "{program}"
            );
        }
    }

    // S-TEAM-12 (M10-T27 review round 2, S3): Windows drops the dots and the spaces that end a name, so `codex.cmd.` is the
    // batch file `codex.cmd` for CreateProcess; the check reads the extension the same way
    #[test]
    fn a_dot_or_a_space_after_the_extension_does_not_hide_a_batch_file() {
        let spec = |program: &str| PtySpec {
            program: program.into(),
            args: vec!["-c".into(), "x=a&b".into()],
            cwd: PathBuf::from("."),
            env: vec![],
            env_remove: Vec::new(),
            cols: 80,
            rows: 24,
        };
        for program in [
            r"C:\npm\codex.cmd.",
            r"C:\npm\codex.cmd ",
            r"C:\npm\codex.bat. .",
            r"C:\npm\CODEX.CMD..",
        ] {
            assert_eq!(
                refuse_batch_args(&spec(program)).unwrap_err().to_string(),
                "notice.launch_arg_refused",
                "{program:?}"
            );
        }
        // an executable whose name only holds the letters, with or without those characters at its end, is not one
        for program in [
            r"C:\npm\codex.cmd.exe",
            r"C:\npm\codex.cmd.exe.",
            r"C:\npm\mycmd ",
        ] {
            assert!(refuse_batch_args(&spec(program)).is_ok(), "{program:?}");
        }
    }

    // S-TEAM-12 (M10-T27 review round 2, S3)
    #[test]
    fn a_line_break_in_an_argument_of_a_batch_program_is_refused() {
        let settings = codex_at(r"C:\tools\codex.cmd");
        for bad in ["\n", "\r", "\r\n"] {
            let arg = format!("x=a{bad}b");
            let refused = spec_of(AgentKind::Codex, &settings, &["-c", &arg], is_file);
            assert_eq!(
                refused.map(|spec| spec.args).unwrap_err().to_string(),
                "notice.launch_arg_refused",
                "{bad:?}"
            );
        }
    }

    // S-TEAM-12 (M10-T27 review, S3): the npm shim of an agent runs `node` through cmd.exe, which looks in the current
    // folder first, the worker's checkout; this variable stops that. A shell is not an agent: it keeps its own rules.
    #[test]
    fn an_agent_terminal_never_looks_in_its_own_folder_for_programs() {
        const NAME: &str = "NoDefaultCurrentDirectoryInExePath";
        let found = |_: &str| Some(PathBuf::from(r"C:\npm\agent.exe"));
        let mut settings = crate::model::Settings::default();
        // the user's own launch settings do not take it back
        settings.agents_launch.claude.env =
            vec![("nodefaultcurrentdirectoryinexepath".into(), "0".into())];
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            let spec = spec_of(agent, &settings, &[], found).unwrap();
            let values: Vec<_> = spec
                .env
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case(NAME))
                .collect();
            assert_eq!(values, [&(NAME.to_owned(), "1".to_owned())], "{agent:?}");
            assert!(
                spec.env.contains(&("TEAM".into(), "1".into())),
                "the team's own is kept"
            );
        }
        let shell = spec_of(AgentKind::Blank, &settings, &[], found).unwrap();
        assert!(
            shell
                .env
                .iter()
                .all(|(name, _)| !name.eq_ignore_ascii_case(NAME)),
            "{:?}",
            shell.env
        );
    }

    #[test]
    fn tracker_reports_transitions_once() {
        let t0 = Instant::now();
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(a.on_bytes(t0, b"x"), vec![Activity::Busy]);
        for i in 1..20 {
            assert!(a
                .on_bytes(t0 + Duration::from_millis(500 * i), b"y")
                .is_empty());
            assert_eq!(a.tick(t0 + Duration::from_millis(500 * i)), None);
        }
    }

    #[test]
    fn tracker_idle_after_two_seconds() {
        let t0 = Instant::now();
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(a.tick(t0 + Duration::from_secs(2)), None);
        a.on_bytes(t0, b"x");
        assert_eq!(a.tick(t0 + Duration::from_millis(1999)), None);
        assert_eq!(a.tick(t0 + Duration::from_secs(2)), Some(Activity::Idle));
        assert_eq!(a.tick(t0 + Duration::from_secs(5)), None);
        assert_eq!(
            a.on_bytes(t0 + Duration::from_secs(6), b"z"),
            vec![Activity::Busy]
        );
    }

    #[test]
    fn bughunt_cancelled_title_loses_bell() {
        let mut tracker = ActivityTracker::new(IDLE_AFTER);
        let now = Instant::now();
        tracker.on_bytes(now, b"\x1b]0;unfinished\x18");
        assert!(tracker.osc.is_none());
        assert!(
            tracker.on_bytes(now, b"\x07").contains(&Activity::Ring),
            "bell after cancelled title should ring"
        );
        assert_rings(b"\x1b]7501;idle\x1a\x07", 1);
        assert_rings(b"\x1bPpayload\x18\x07", 1);
    }

    #[test]
    fn tracker_bell() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        assert_eq!(
            a.on_bytes(Instant::now(), b"a\x07"),
            vec![Activity::Busy, Activity::Bell, Activity::Ring]
        );
        assert_eq!(
            a.on_bytes(Instant::now(), b"\x07\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
    }

    // S-NT-1: ConPTY sends a shell's window title as `ESC ] 0 ; title BEL`, when the shell starts and whenever its
    // title changes: that BEL still turns the session unread (`Bell`), but it is no bell to toast about (`Ring`)
    #[test]
    fn tracker_the_bel_that_ends_a_title_does_not_ring() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        let now = Instant::now();
        assert_eq!(
            a.on_bytes(
                now,
                b"\x1b[m\x1b]0;C:\\windows\\system32\\cmd.exe\x07\x1b[?25h"
            ),
            vec![Activity::Busy, Activity::Bell]
        );
        // a title that arrives in two reads, and one that ends with ESC \ instead of BEL
        assert!(a.on_bytes(now, b"\x1b]0;C:\\win").is_empty());
        assert_eq!(
            a.on_bytes(now, b"dows\\cmd.exe - exit\x07"),
            vec![Activity::Bell]
        );
        assert!(a.on_bytes(now, b"\x1b]2;title\x1b\\").is_empty());
    }

    // S-NT-1
    #[test]
    fn tracker_a_bel_after_a_title_or_inside_another_sequence_rings() {
        let mut a = ActivityTracker::new(IDLE_AFTER);
        let now = Instant::now();
        assert_eq!(
            a.on_bytes(now, b"\x1b]0;t\x07\x07"),
            vec![Activity::Busy, Activity::Bell, Activity::Ring]
        );
        assert_eq!(
            a.on_bytes(now, b"\x1b[31m\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
        // a title cut short by the next escape sequence ends there
        assert_eq!(
            a.on_bytes(now, b"\x1b]0;t\x1b[0m\x07"),
            vec![Activity::Bell, Activity::Ring]
        );
    }

    /// The characters ờ (E1 BB 9D), Ờ (E1 BB 9C), ĝ (C4 9D) and Ŝ (C5 9C): the output is UTF-8, so the 0x9C and 0x9D in
    /// them end those characters and are no C1 controls.
    const BYTES_9C_AND_9D: &str = "th\u{1edd} \u{1edc} \u{11d}\u{15c}";

    /// `stream` rings `expected` times however its reads are cut: in one, in two at every offset, byte by byte. (The
    /// tracker says `Ring` once per read, so `stream` holds one bell that rings at most.)
    fn assert_rings(stream: &[u8], expected: usize) {
        let count = |reads: &[&[u8]]| {
            let mut tracker = ActivityTracker::new(IDLE_AFTER);
            let now = Instant::now();
            reads
                .iter()
                .flat_map(|read| tracker.on_bytes(now, read))
                .filter(|activity| *activity == Activity::Ring)
                .count()
        };
        assert_eq!(count(&[stream]), expected, "{stream:?} in one read");
        for at in 1..stream.len() {
            let cut = count(&[&stream[..at], &stream[at..]]);
            assert_eq!(cut, expected, "{stream:?} cut at {at}");
        }
        let bytes: Vec<&[u8]> = stream.chunks(1).collect();
        assert_eq!(count(&bytes), expected, "{stream:?} a byte at a time");
    }

    // S-NT-1: whatever the reads are, ESC ] .. BEL rings nothing and a bell after ESC ] .. ESC \ rings once
    #[test]
    fn tracker_reads_cut_anywhere_ring_as_the_whole_does() {
        assert_rings(b"\x1b[m\x1b]0;C:\\windows\\cmd.exe\x07\x1b[?25h", 0);
        assert_rings(b"\x1b]0;title\x1b\\", 0);
        assert_rings(b"\x1b]0;title\x1b\\\x07", 1);
        assert_rings(b"\x1b]0;title\x07\x07", 1);
    }

    // S-NT-1: a title that holds the bytes 0x9C and 0x9D still ends at its BEL or its ESC \
    #[test]
    fn tracker_the_bytes_9c_and_9d_inside_a_title_do_not_end_it() {
        let title = BYTES_9C_AND_9D;
        assert!(title.as_bytes().contains(&0x9c) && title.as_bytes().contains(&0x9d));
        assert_rings(format!("\x1b]0;{title}\x07").as_bytes(), 0);
        assert_rings(format!("\x1b]0;{title}\x07\x07").as_bytes(), 1);
        assert_rings(format!("\x1b]0;{title}\x1b\\\x07").as_bytes(), 1);
    }

    // S-NT-1: a C1 control is U+0080..U+009F, so `C2 9D` is OSC and `C2 9C` is ST, the same as ESC ] and ESC \;
    // a lone 0x9D or 0x9C is the middle of some other character
    #[test]
    fn tracker_c1_osc_and_st_are_the_utf8_code_points_u009d_and_u009c() {
        assert_rings(b"\xc2\x9d0;t\x07", 0);
        assert_rings(b"\xc2\x9d0;t\x07\x07", 1);
        assert_rings(b"\xc2\x9d0;t\xc2\x9c\x07", 1);
        assert_rings(b"\xc2\x9d0;t\x1b\\\x07", 1);
        assert_rings(b"\x1b]0;t\xc2\x9c\x07", 1);
        assert_rings(b"\x9d0;t\x07", 1);
        assert_rings(b"\x1b]0;t\x9c\x07", 0);
    }

    // S-NT-1: a BEL inside a DCS, SOS, PM or APC string is its payload, whether it was opened as ESC P, ESC X, ESC ^ or
    // ESC _ or as its C1 control; the string ends at ST, and a bell right after that rings once
    #[test]
    fn tracker_a_bel_inside_a_dcs_sos_pm_or_apc_string_does_not_ring() {
        let starts = ["\x1bP", "\x1bX", "\x1b^", "\x1b_"];
        for start in starts
            .into_iter()
            .chain(["\u{90}", "\u{98}", "\u{9e}", "\u{9f}"])
        {
            let assert_after =
                |rest: &str, expected| assert_rings(format!("{start}{rest}").as_bytes(), expected);
            assert_after("q\x07\x07\x1b\\", 0);
            assert_after("q\x07\x1b\\\x07", 1);
            assert_after("q\x07\u{9c}\x07", 1);
            assert_after(&format!("{BYTES_9C_AND_9D}\x07\x1b\\\x07"), 1);
        }
    }

    #[test]
    fn terminal_key_by_mode() {
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Terminal)), "s");
        assert_eq!(terminal_key(&mk_session("s", SessionMode::Chat)), "s:shell");
    }
}

impl crate::Core {
    /// Input routing shared by the IPC command and its regression test. No path reads the database (S-RS-3).
    pub fn pty_write(&self, session_id: &str, data: &str) -> Result<()> {
        if self.terminal.owns_quick(session_id) {
            return self.terminal.quick_write(session_id, data);
        }
        self.terminal.write_attached(session_id, data)
    }
}

#[cfg(test)]
mod sshkey_install_tests {
    // S-UB-14
    #[test]
    fn password_never_logged_ipc_pass_through() {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../src-tauri/src/commands/pty.rs"),
        )
        .unwrap();
        // M27-T01: a terminal tab's keys too
        for (head, call) in [
            (
                "pub async fn pty_write(",
                "core.pty_write(&session_id,&data).map_err(|error|ipc_error(&error))",
            ),
            (
                "pub async fn term_write(",
                "blocking(move||core.term_write(&tab_id,&data)).await",
            ),
        ] {
            let handler = source.split_once(head).unwrap().1;
            let body = handler
                .split_once('{')
                .unwrap()
                .1
                .split_once("\n}")
                .unwrap()
                .0;
            let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
            // Exact allowlist also excludes log/trace/print macros and any extra calls.
            assert_eq!(
                compact,
                format!("letcore=state::core(&app)?;{call}"),
                "{head} IPC handler must only pass through to core without logging"
            );
        }
    }

    // S-UB-14
    #[test]
    fn password_never_logged() {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let receipt = data.path().join("received");
        let release = data.path().join("release");
        let (tx, rx) = mpsc::channel();
        let events = crate::hosts::gate::log_capture::capture_global(|| {
            crate::hosts::gate::ops_log("local", None, "pretend_key_install", "started");
            let id = core
                .terminal
                .pretend_key_install(
                    80,
                    24,
                    &receipt,
                    &release,
                    Box::new(move |text| {
                        tx.send(text).unwrap();
                    }),
                )
                .unwrap();
            core.pty_write(&id, "test-secret-password\r").unwrap();
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut output = String::new();
            while !output.contains("FIXTURE_RECEIVED") {
                output.push_str(
                    &rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .expect("fixture must acknowledge receiving input"),
                );
            }
            assert_eq!(
                std::fs::read_to_string(&receipt).unwrap().trim_end(),
                "test-secret-password"
            );
            assert!(
                core.terminal.owns_quick(&id),
                "fixture must stay alive until checked"
            );
            core.terminal.quick_resize(&id, 100, 30).unwrap();
            // Force the write error after routing through the ephemeral-key IPC branch.
            core.pty.close_writer_for_test(&id).unwrap();
            assert!(core.pty_write(&id, "test-secret-password\r").is_err());
            std::fs::write(&release, "release").unwrap();
            while core.terminal.owns_quick(&id) {
                assert!(Instant::now() < deadline, "fixture must exit");
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        assert!(!events.is_empty());
        for event in &events {
            let logged = format!("{event:?}");
            assert!(!logged.contains("test-secret-password"));
            assert!(!logged.contains("ssh-ed25519"));
            let compact: String = logged.chars().filter(|c| !c.is_whitespace()).collect();
            for typed in ["test-secret-password", "test-secret-password\r"] {
                let decimal = typed
                    .as_bytes()
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                assert!(
                    !compact.contains(&decimal),
                    "typed bytes appeared in captured log"
                );
            }
        }
        core.pty.kill_all_and_wait();
    }

    #[test]
    fn password_fixture() {
        if let Some(receipt) = std::env::var_os("AC_SSHKEY_INPUT_FIXTURE") {
            use std::io::Write;
            use std::time::{Duration, Instant};
            let mut typed = String::new();
            std::io::stdin().read_line(&mut typed).unwrap();
            std::fs::write(receipt, typed).unwrap();
            println!("FIXTURE_RECEIVED");
            std::io::stdout().flush().unwrap();
            let release =
                std::path::PathBuf::from(std::env::var_os("AC_SSHKEY_RELEASE_FIXTURE").unwrap());
            let deadline = Instant::now() + Duration::from_secs(15);
            while !release.exists() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
