use crate::error::{ArchiveError, ErrorCode};
pub mod codex_thread;
mod deletion;
pub(crate) mod delivery;
pub(crate) mod hooks;
pub(crate) mod input_guard;
pub mod peek;
pub mod queue;
pub mod router;
pub mod runtime;
pub mod runtime_chat;
pub mod state;
pub mod terminal;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::agents::cap::ipc_item;
use crate::agents::event::AgentEvent;
use crate::db::{sessions as queries, Db};
use crate::events::{CoreEvent, EventSink};
use crate::git::{self, worktree, worktree::PickedBranch};
use crate::ids::{new_id, now_rfc3339};
use crate::model::{
    AgentKind, ArchiveFailure, BranchKeptReason, BranchMergeProof, BranchPlan, CreateSessionInput,
    DeletePreview, GitFileStatus, LocalOnlyFiles, PermissionMode, Project, ProjectKind, Repo,
    Session, SessionDeleteResult, SessionMode, SessionPatch, SessionPeek, SessionState, TeamRole,
    TranscriptItem, TranscriptPage, WorkStatus, Worktree,
};
use crate::names::{branch_name, pick_creature, slugify, unique_worktree_path};
use crate::projects::ProjectService;
use crate::settings::SettingsService;
use crate::{CoreError, Result};

use runtime::{RuntimeReporter, SessionRuntime};
use state::{next_state, StateInput};

/// A page as the window gets it (S-RS-2): heads of large tool inputs and diffs; `transcript_item` reads a stored row.
fn heads(mut page: TranscriptPage) -> TranscriptPage {
    for item in &mut page.items {
        *item = ipc_item(item);
    }
    page
}

type DeleteCheck<'a> = dyn Fn(&Session) -> Result<()> + 'a;

/// What a delete does about the local-only files of the worktree it removes (S-SB-7).
#[derive(Clone, Copy)]
enum LocalFilesRule<'a> {
    /// `delete`: any local-only file refuses.
    Refuse,
    /// `delete_with_local_files`: the user saw this list and ticked "Delete these files too"; any other list refuses.
    Shown(&'a LocalOnlyFiles),
    /// `delete_checked`: cleanup's own "Keep worktrees with" rule decided, re-checked in its closure (S-SE-13).
    Cleanup,
}

/// How many uncommitted changes the delete dialog lists (S-SB-7).
const UNCOMMITTED_LISTED: usize = 20;
/// How many of them the `WorktreeDirty` refusal names (S-SB-7).
const UNCOMMITTED_NAMED: usize = 5;

/// S-SB-7: the refusal of a delete while the worktree has uncommitted changes names the first files, in Git's order:
/// `git: Worktree has modified or untracked files: a.ts, b.ts, c.ts, d.ts, e.ts (+21)`.
fn dirty_refusal(files: &[GitFileStatus]) -> CoreError {
    let named: Vec<&str> = files
        .iter()
        .take(UNCOMMITTED_NAMED)
        .map(|f| f.path.as_str())
        .collect();
    let mut detail = format!(
        "git: Worktree has modified or untracked files: {}",
        named.join(", ")
    );
    if files.len() > UNCOMMITTED_NAMED {
        detail.push_str(&format!(" (+{})", files.len() - UNCOMMITTED_NAMED));
    }
    CoreError::coded(ErrorCode::WorktreeDirty, detail)
}

type ActivityClock = Arc<dyn Fn() -> Instant + Send + Sync>;

const ACTIVITY_EMIT_EVERY: Duration = Duration::from_secs(30);

/// When a session was last announced, and the card announced.
type Announced = (Instant, Session);

struct ActivityEmissions {
    clock: ActivityClock,
    /// Per session: when it was last announced and the card announced (its `updated_at` aside).
    last: HashMap<String, Arc<Mutex<Option<Announced>>>>,
}

/// Tracks all session announcements, including those emitted by lifecycle and naming hooks.
struct SessionEvents {
    inner: Arc<dyn EventSink>,
    activity: Mutex<ActivityEmissions>,
    team_signal: OnceLock<Arc<crate::team::wait::TeamSignal>>,
    // ponytail: the frozen flag is kept in memory and resets when the app restarts.
    watchdog_frozen: Mutex<HashMap<String, (String, HashSet<u32>)>>,
    /// S-RS-7: since when the agent of each stalled working chat has said nothing (RFC 3339). Memory only, like the
    /// frozen flag: the app's next start starts every agent again.
    stalled: Mutex<HashMap<String, String>>,
    /// S-CH-20: why each held queue waits. Memory only, like the stall mark: after the app's next start nothing is
    /// sent until the user sends.
    queue_hold: Mutex<HashMap<String, crate::model::QueueHold>>,
    /// S-MD-1: Fast as each session's user last set it (`Session::fast`). Memory only.
    fast: Mutex<HashMap<String, bool>>,
}

impl SessionEvents {
    fn bump_team_signal(&self) {
        if let Some(signal) = self.team_signal.get() {
            signal.bump();
        }
    }

    /// `force`: announce even when only `updated_at` moved within the 30 s window. An append is compared with the
    /// card last ANNOUNCED (not the row before it), so an activity skipped by the window surfaces with the first
    /// append after it, and a stale snapshot announced out of order is corrected by the next append.
    fn emit_session_changed(&self, mut session: Session, force: bool) {
        let (clock, slot) = {
            let mut activity = self.activity.lock().unwrap_or_else(PoisonError::into_inner);
            let slot = activity.last.entry(session.id.clone()).or_default().clone();
            (activity.clock.clone(), slot)
        };
        // One announcement of a session at a time, held across the emit, so the card recorded is always the one the
        // UI got last (two appends racing cannot record one order and announce the other). Other sessions never wait.
        // ponytail: an entry re-created by an announcement racing a delete stays; prune by age if that ever matters.
        let mut last = slot.lock().unwrap_or_else(PoisonError::into_inner);
        self.set_watchdog_flag(&mut session);
        let now = clock();
        // M24 rank 1b: a card equal in every field to the last one announced tells the window nothing, so it is not
        // sent. A forced one keeps its time: a direct event still restarts the window of activity-only changes.
        if last.as_ref().is_some_and(|(_, card)| *card == session) {
            if force {
                *last = Some((now, session));
            }
            return;
        }
        let quiet = last.as_ref().is_some_and(|(at, card)| {
            now.duration_since(*at) < ACTIVITY_EMIT_EVERY
                && Session {
                    updated_at: card.updated_at.clone(),
                    ..session.clone()
                } == *card
        });
        if quiet && !force {
            return;
        }
        *last = Some((now, session.clone()));
        self.inner.emit(CoreEvent::SessionChanged(session));
    }

    fn forget(&self, id: &str) {
        self.activity
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last
            .remove(id);
        self.watchdog_frozen.lock().unwrap().remove(id);
        self.fast
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.stalled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        self.queue_hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }

    fn set_watchdog_flag(&self, session: &mut Session) {
        let mut frozen = self.watchdog_frozen.lock().unwrap();
        if matches!(session.state, SessionState::Sleeping | SessionState::Exited) {
            frozen.remove(&session.id);
        }
        session.watchdog_frozen = frozen.contains_key(&session.id).then_some(true);
        drop(frozen);
        // The stall mark, in memory too, belongs to a working session only (S-RS-7): a stop, a sleep, an exit, a
        // question or the end of the turn clears it with the announcement of that change.
        let mut stalled = self.stalled.lock().unwrap_or_else(PoisonError::into_inner);
        if session.state != SessionState::Working {
            stalled.remove(&session.id);
        }
        session.stalled_since = stalled.get(&session.id).cloned();
        drop(stalled);
        session.queue_hold = self
            .queue_hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session.id)
            .copied();
        session.fast = self
            .fast
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session.id)
            .copied();
    }
}

impl EventSink for SessionEvents {
    fn emit(&self, event: CoreEvent) {
        match event {
            CoreEvent::SessionChanged(session) => self.emit_session_changed(session, true),
            event => self.inner.emit(event),
        }
    }
}

/// What a launch did to the session's conversation (S-AC-16), told by `bind_launch_account`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchBind {
    /// The launch is on the account of the session's last one.
    Same,
    /// It is on another account and the conversation, if there is one, goes on there.
    Resumes,
    /// It is on another account that cannot see the conversation: a new one starts.
    Fresh,
}

pub struct SessionService {
    pub(crate) db: Arc<Db>,
    sink: SessionEvents,
    runtime: Arc<dyn SessionRuntime>,
    settings: Arc<SettingsService>,
    projects: Arc<ProjectService>,
    focused: Mutex<Option<String>>,
    /// Whether the main window has the focus (S-NT-1); see `set_window_focused`.
    window_focused: AtomicBool,
    // Reserve creature names and paths until the new row exists, including concurrent creates.
    pub(crate) worktrees: Mutex<()>,
    // Serialize joins with first-prompt branch changes without taking the deletion lock from a running turn.
    branch_names: Mutex<()>,
    first_message_prefixes: Mutex<HashMap<String, String>>,
    weak_self: Weak<SessionService>,
    lifecycle_stopped: AtomicBool,
    /// The core's accounts, for the helpers a session starts (S-AC-2: they run on the provider's choice).
    accounts: OnceLock<Arc<crate::accounts::AccountService>>,
}

/// The repo a session is made in: the one asked for, else the project's first. A folder project has none.
fn pick_repo<'a>(project: &'a Project, repo_id: Option<&str>) -> Result<Option<&'a Repo>> {
    if project.kind == ProjectKind::Folder {
        return Ok(None);
    }
    match repo_id {
        Some(id) => project.repos.iter().find(|r| r.id == id),
        None => project.repos.first(),
    }
    .map(Some)
    .ok_or_else(|| CoreError::NotFound("repository in project".into()))
}

fn validate_remote_checkout(runner: &git::Runner, path: &str) -> Result<()> {
    let (host, path, work_root) = runner.host_context(path)?;
    if host.kind != crate::model::HostKind::Docker {
        crate::projects::remote::probe_remote_repo(host, &path)?;
        return Ok(());
    }

    // Docker already supports terminal sessions. Remote project registration uses the SSH/WSL probe.
    let script = format!(
        "{}{}",
        git::TRUSTED_WORK_ROOT,
        r#"
        root=$(pwd -P && printf .) || exit 97
        [ "$root" = "$1
." ] && trusted_work_root "$1" || exit 97
        cd -- "$2" || exit 98
        physical=$(pwd -P && printf .) || exit 98
        [ "$physical" = "$2
." ] && [ -e .git ] && [ ! -L .git ] || exit 98
        unset GIT_DIR GIT_WORK_TREE GIT_COMMON_DIR GIT_NAMESPACE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_INDEX_FILE
        export GIT_OPTIONAL_LOCKS=0 GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=
        top=$(git -c core.fsmonitor=false rev-parse --show-toplevel && printf .) || exit 98
        [ "$top" = "$physical" ] || exit 98
        git -c core.fsmonitor=false rev-parse --verify --end-of-options 'HEAD^{commit}' >/dev/null || exit 98
        "#
    );
    let (program, args) =
        runner.host_argv(&work_root, "sh", &["-c", &script, "sh", &work_root, &path])?;
    let mut command = crate::proc::cmd(program);
    command.args(args);
    use crate::hosts::gate::{HostGate, Priority};
    let result = HostGate::global().run_with_code(
        &host.id,
        Priority::User,
        None,
        command,
        std::time::Duration::from_secs(30),
    );
    let error = match result {
        Ok(Some((captured, Some(0)))) if captured.success => return Ok(()),
        Ok(Some((_, Some(97)))) => CoreError::coded(
            ErrorCode::InvalidHostWorkFolder,
            "Check that the host's working folder exists and is trusted",
        ),
        Ok(Some((_, Some(98)))) => CoreError::coded(
            ErrorCode::RemoteRepositoryInvalid,
            "Choose the root of a Git repo with commits",
        ),
        Err(CoreError::DeadlineExceeded) => CoreError::DeadlineExceeded,
        _ => CoreError::coded(
            ErrorCode::HostUnreachable,
            "Check that the host is reachable and retry",
        ),
    };
    Err(error)
}

fn check_remote_pair(
    conn: &rusqlite::Connection,
    remote: &Option<(git::Runner, String)>,
    repo: Option<&Repo>,
) -> Result<()> {
    if let Some((git::Runner::Host(host), path)) = remote {
        let current: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM hosts h JOIN repo_hosts r ON r.host_id = h.id
             WHERE h.id = ?1 AND h.enabled AND h.work_root IS ?2
               AND r.repo_id = ?3 AND r.repo_path IS ?4)",
            rusqlite::params![
                host.id,
                host.work_root,
                repo.expect("remote repository").id,
                path
            ],
            |row| row.get(0),
        )?;
        if !current {
            return Err(git::remote_refusal().into());
        }
    }
    Ok(())
}

impl RuntimeReporter for SessionService {
    fn remote_is_lost(&self, id: &str) -> Result<bool> {
        Ok(self.db.conn().query_row(
            "SELECT lost_reason IS NOT NULL FROM sessions WHERE id=?1",
            [id],
            |r| r.get(0),
        )?)
    }
    fn reconnect_changed(&self, id: &str) {
        if let Ok(session) = self.get(id) {
            self.sink.emit(CoreEvent::SessionChanged(session));
        }
    }
    fn record_remote_boot(
        &self,
        id: &str,
        host: &crate::model::Host,
        health: Option<&crate::hosts::health::HostHealth>,
    ) -> Result<()> {
        if let Some(health) = health {
            crate::hosts::health::save_read(&self.db, self.event_sink(), host, health)?;
        }
        self.record_retry_boot(id, host, health)
    }
    fn record_retry_boot(
        &self,
        id: &str,
        host: &crate::model::Host,
        health: Option<&crate::hosts::health::HostHealth>,
    ) -> Result<()> {
        // A successful attach proves only this session exists. Host-wide loss
        // detection belongs to the monitor's health read, not a session retry.
        let boot = crate::hosts::boot::BootId::from_health(host.kind, health);
        // An unreadable part never overwrites a good recording: Unknown would hide a later reboot.
        let complete = boot.linux.is_some()
            && (host.kind != crate::model::HostKind::Wsl || boot.windows.is_some());
        if !complete {
            return Ok(());
        }
        queries::set_boot_id(&self.db.conn(), id, &boot)
    }
    fn detect_remote_loss(&self, host: &crate::model::Host) -> Result<()> {
        self.recovery_service().reconnect(host)
    }
    fn remote_missing(
        &self,
        id: &str,
        host: &crate::model::Host,
        boot: &crate::hosts::boot::BootId,
        stopped: bool,
    ) -> Result<()> {
        self.recovery_service()
            .record_missing(id, host, boot, stopped)?;
        if !self.remote_is_lost(id)? {
            self.remote_ended(id, SessionState::Exited);
        }
        Ok(())
    }
    fn terminal_host_operation(&self, id: &str) -> Result<Arc<std::sync::Mutex<()>>> {
        Ok(self.db.host_operation(id))
    }
    fn terminal_host(&self, id: &str) -> Result<crate::model::Host> {
        crate::hosts::HostService::new(self.db.clone()).get(id)
    }
    fn remote_ended(&self, id: &str, state: SessionState) {
        if state == SessionState::Exited {
            if let Err(error) = self.append_event(
                id,
                AgentEvent::Exited {
                    code: None,
                    run_id: None,
                    stderr_tail: None,
                },
            ) {
                tracing::warn!(session_id = %id, %error, "cannot append remote terminal exit");
            }
        }
        self.report(id, StateInput::RemoteEnded(state));
    }
    fn terminal_session(&self, id: &str) -> Result<Option<Session>> {
        match self.get(id) {
            Ok(session) => Ok(Some(session)),
            Err(CoreError::NotFound(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn remote_terminal(&self, session: &Session) -> Result<Option<runtime::RemoteTerminalContext>> {
        let Some(repo) = self.remote_worktree_repo(session)? else {
            return Ok(None);
        };
        let persisted = self.get(&session.id)?;
        if persisted.cwd != session.cwd
            || persisted.host_id != session.host_id
            || persisted.worktree != session.worktree
            || persisted.mode != session.mode
        {
            return Err(git::remote_refusal().into());
        }
        let host = crate::hosts::HostService::new(self.db.clone()).get(&session.host_id)?;
        let (_, _, root) = git::Runner::Host(host.clone()).host_context(&repo)?;
        let worktree = session.worktree.as_ref().ok_or_else(git::remote_refusal)?;
        if session.cwd != worktree.path || worktree.path != format!("{root}/ac-wt-{}", worktree.id)
        {
            return Err(git::remote_refusal().into());
        }
        Ok(Some(runtime::RemoteTerminalContext { host, repo }))
    }
    fn bind_account(
        &self,
        session_id: &str,
        account: Option<&crate::model::Account>,
    ) -> Result<()> {
        self.bind_launch(session_id, account).map(drop)
    }
    fn set_agent_ref(&self, session_id: &str, agent_ref: &str) -> Result<()> {
        SessionService::set_agent_ref(self, session_id, agent_ref)
    }
    fn agent_ref(&self, session_id: &str) -> Result<Option<String>> {
        SessionService::agent_ref(self, session_id)
    }

    fn report(&self, session_id: &str, input: StateInput<'_>) {
        if let Err(error) = self.set_state_input(session_id, input) {
            tracing::warn!(%session_id, %error, "cannot report runtime state");
        }
    }

    fn report_restore_start(&self, session_id: &str) -> bool {
        match self.set_restore_state(session_id, StateInput::Spawned) {
            Ok((_, lost_changed)) => lost_changed,
            Err(error) => {
                tracing::warn!(%session_id, %error, "cannot report runtime state");
                false
            }
        }
    }

    fn bell(&self, session_id: &str) {
        // Use the same focus/DB lock order as open and append_event. Keep the
        // focus check atomic with marking unread, but emit after releasing locks.
        let result = (|| -> Result<Option<Session>> {
            let focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
            if self.on_screen(focused.as_deref(), session_id) {
                return Ok(None);
            }
            let conn = self.db.conn();
            // M24 rank 1b: a ConPTY title ends with a BEL, so a busy terminal sends one with almost every chunk. A
            // row that is unread already gets no write and no announcement.
            if queries::get(&conn, session_id)?.unread {
                return Ok(None);
            }
            queries::mark_read(&conn, session_id, true)?;
            Ok(Some(queries::get(&conn, session_id)?))
        })();
        match result {
            Ok(Some(session)) => self.sink.emit(CoreEvent::SessionChanged(session)),
            Ok(None) => {}
            Err(error) => tracing::warn!(%session_id, %error, "cannot report terminal bell"),
        }
    }

    fn ring(&self, session_id: &str) {
        // Not through `bell`: that one turns the session unread and says nothing while its chat is open. The
        // notifier is told of every ring, the open session's too: it alone knows whether the window has the focus.
        // The lock is gone before the sink runs (it reads the settings from the same database).
        let found = queries::get(&self.db.conn(), session_id);
        match found {
            Ok(session) => self.sink.emit(CoreEvent::TerminalBell(session)),
            Err(error) => tracing::warn!(%session_id, %error, "cannot report terminal ring"),
        }
    }

    fn exited(&self, session_id: &str, code: Option<i32>) {
        if let Err(error) = self.append_event(
            session_id,
            AgentEvent::Exited {
                code,
                run_id: None,
                stderr_tail: None,
            },
        ) {
            tracing::warn!(%session_id, %error, "cannot append terminal exit");
        }
        self.report(
            session_id,
            StateInput::ProcessExited {
                code,
                terminal: true,
            },
        );
    }
}

/// A chat session can be put in the modes its agent has; a terminal has no such control (S-PM-1).
pub(crate) fn check_permission_mode(session: &Session, mode: PermissionMode) -> Result<()> {
    if matches!(session.team, Some(TeamRole::Worker { .. })) && mode == PermissionMode::Bypass {
        return Err(CoreError::coded(
            ErrorCode::WorkerBypassRefused,
            "a team worker never runs in bypass",
        ));
    }
    if session.mode == SessionMode::Chat && mode.supported_by(session.agent) {
        Ok(())
    } else {
        Err(CoreError::coded(
            ErrorCode::SessionModeUnavailable,
            format!("This session cannot be put in {} mode", mode.name()),
        ))
    }
}

impl SessionService {
    pub fn new(
        db: Arc<Db>,
        sink: Arc<dyn EventSink>,
        runtime: Arc<dyn SessionRuntime>,
        settings: Arc<SettingsService>,
        projects: Arc<ProjectService>,
    ) -> Arc<SessionService> {
        let service = Arc::new_cyclic(|weak| Self {
            sink: SessionEvents {
                inner: sink,
                team_signal: OnceLock::new(),
                watchdog_frozen: Mutex::default(),
                stalled: Mutex::default(),
                queue_hold: Mutex::default(),
                fast: Mutex::default(),
                activity: Mutex::new(ActivityEmissions {
                    clock: Arc::new(Instant::now),
                    last: HashMap::new(),
                }),
            },
            db,
            runtime,
            settings,
            projects,
            focused: Mutex::new(None),
            window_focused: AtomicBool::new(true),
            worktrees: Mutex::new(()),
            branch_names: Mutex::new(()),
            first_message_prefixes: Mutex::new(HashMap::new()),
            weak_self: weak.clone(),
            lifecycle_stopped: AtomicBool::new(false),
            accounts: OnceLock::new(),
        });
        service
            .db
            .2
            .lock()
            .unwrap()
            .track_frozen_sessions(Arc::downgrade(&service));
        hooks::lifecycle::start(&service);
        service
    }

    pub(crate) fn set_team_signal(&self, signal: Arc<crate::team::wait::TeamSignal>) {
        let _ = self.sink.team_signal.set(signal);
    }

    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn set_activity_clock(&self, clock: ActivityClock) {
        self.sink
            .activity
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clock = clock;
    }

    pub fn create(&self, input: CreateSessionInput) -> Result<Session> {
        let team = if input.team == Some(true) {
            if input.agent == AgentKind::Blank {
                return Err(CoreError::coded(
                    ErrorCode::BlankTerminalCannotLead,
                    "a blank terminal cannot lead a team",
                ));
            }
            Some(TeamRole::Lead)
        } else {
            None
        };
        self.create_inner(input, team, None, &|_| true, &[])
    }

    // Consumed by TeamService in M10-T14; deliberately unavailable over IPC.
    #[allow(dead_code)]
    pub(crate) fn create_worker(
        &self,
        input: CreateSessionInput,
        lead_id: &str,
        mode: PermissionMode,
    ) -> Result<Session> {
        self.create_worker_if(input, lead_id, mode, &|_| true)
    }

    /// `create_worker`, except that its agent starts only if `may_start` still says so in the last moment before the
    /// spawn (M10-T15 review round 1: the user's "stop the whole team" may come after the app decided to start the
    /// worker). When it says no, the session is created and left asleep, and nothing runs.
    pub(crate) fn create_worker_if(
        &self,
        input: CreateSessionInput,
        lead_id: &str,
        mode: PermissionMode,
        may_start: &dyn Fn(&Session) -> bool,
    ) -> Result<Session> {
        self.create_worker_if_admitted(input, lead_id, mode, may_start, &[])
    }

    pub(crate) fn create_worker_if_admitted(
        &self,
        input: CreateSessionInput,
        lead_id: &str,
        mode: PermissionMode,
        may_start: &dyn Fn(&Session) -> bool,
        inherited: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<Session> {
        let lead = self.get(lead_id).ok();
        let permits = crate::hosts::maintenance::permits_for_hosts(
            lead.as_ref().map(|s| s.host_id.as_str()),
            inherited,
        )?;
        if mode == PermissionMode::Bypass {
            return Err(CoreError::coded(
                ErrorCode::WorkerBypassRefused,
                "a team worker never runs in bypass",
            ));
        }
        self.create_inner(
            input,
            Some(TeamRole::Worker {
                lead_id: lead_id.into(),
            }),
            Some(mode),
            may_start,
            &permits,
        )
    }

    fn create_inner(
        &self,
        input: CreateSessionInput,
        team: Option<TeamRole>,
        worker_mode: Option<PermissionMode>,
        may_start: &dyn Fn(&Session) -> bool,
        inherited: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<Session> {
        struct LocalUndo {
            repo: PathBuf,
            path: PathBuf,
            new_branch: Option<(String, String)>,
        }

        fn undo_local_create(undo: &LocalUndo) {
            let removed = worktree::remove_worktree(&undo.repo, &undo.path, true).and_then(|()| {
                if let Some((branch, commit)) = &undo.new_branch {
                    worktree::delete_branch_if_at(&undo.repo, branch, commit)
                } else {
                    Ok(())
                }
            });
            if let Err(error) = removed {
                tracing::warn!(path = %undo.path.display(), %error,
                    "could not remove unrecorded local worktree; reconciliation required");
            }
        }

        let host_id = input.host_id.clone().unwrap_or_else(|| "local".into());
        let permits = crate::hosts::maintenance::permits_for_hosts([host_id.as_str()], inherited)?;
        let join = || {
            input
                .worktree_id
                .as_deref()
                .map(|id| {
                    queries::worktree_for_join(
                        &self.db.conn(),
                        id,
                        &input.project_id,
                        input.repo_id.as_deref(),
                        &host_id,
                    )
                })
                .transpose()
        };
        let joining_worktree = input.worktree_id.is_some();
        if joining_worktree && matches!(team, Some(TeamRole::Worker { .. })) {
            return Err(CoreError::Invalid(
                "a team worker requires its own worktree".into(),
            ));
        }
        let existing = join()?;
        let mut project = self.projects.get(&input.project_id)?;
        project.config.workflow = project.config.workflow.normalized()?;
        let settings = self.settings.get()?;
        settings.worktree.validate()?;
        let repo = pick_repo(
            &project,
            existing
                .as_ref()
                .map(|w| w.repo_id.as_str())
                .or(input.repo_id.as_deref()),
        )?;
        let remote = hooks::worktree::remote_context(self, repo, &host_id)?;
        let local_repo_path = if remote.is_none() {
            repo.map(Repo::local_path).transpose()?
        } else {
            None
        };
        if let Some((runner @ git::Runner::Host(host), path)) = &remote {
            if input.mode != SessionMode::Terminal || team.is_some() {
                return Err(CoreError::coded(
                    ErrorCode::LocalHostRequired,
                    "This session requires a local host",
                ));
            }
            if !self.runtime.supports_remote_terminal() {
                return Err(CoreError::coded(
                    ErrorCode::RemoteTerminalStartupUnavailable,
                    "Remote terminal startup is unavailable",
                ));
            }
            validate_remote_checkout(runner, path)?;
            let preflight = crate::hosts::preflight::preflight(host)?;
            if !preflight.ok
                || crate::hosts::preflight::agent_ready(&preflight, input.agent).is_err()
            {
                let code = if preflight.reason.as_deref() == Some("unreachable") {
                    ErrorCode::HostUnreachable
                } else {
                    ErrorCode::RemoteHostPreflightFailed
                };
                return Err(CoreError::coded(code, "Remote host preflight failed"));
            }
        }
        // Reject missing foreign keys before creating anything on disk.
        {
            let conn = self.db.conn();
            for (table, id) in [
                ("hosts", Some(host_id.as_str())),
                ("accounts", input.account_id.as_deref()),
                ("sessions", input.parent_id.as_deref()),
            ] {
                if let Some(id) = id {
                    let exists: bool = conn.query_row(
                        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)"),
                        [id],
                        |r| r.get(0),
                    )?;
                    if !exists {
                        return Err(CoreError::NotFound(format!("{table} {id}")));
                    }
                }
            }
            if let Some(TeamRole::Worker { lead_id }) = &team {
                let exists: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1 AND team_role = 'lead')",
                    [lead_id],
                    |r| r.get(0),
                )?;
                if !exists {
                    return Err(CoreError::coded(
                        ErrorCode::TeamLeadMissing,
                        "team lead not found",
                    ));
                }
            }
        }
        // Fetch and pin the base before reserving paths: a slow remote must not block create/delete.
        let mut refresh_warning = None;
        let prepared_base = if joining_worktree {
            None
        } else if let Some((runner, path)) = &remote {
            let path = Path::new(path);
            let base = match input
                .base_ref
                .as_ref()
                .or(project.config.workflow.base_ref.as_ref())
            {
                Some(base) => base.clone(),
                None => git::default_branch_with_runner(runner, path)?,
            };
            git::validate_ref_argument(&base)?;
            let object = format!("{base}^{{commit}}");
            let commit = runner.run_git(
                path,
                &["rev-parse", "--verify", "--end-of-options", &object],
            )?;
            let commit = commit.trim();
            if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(git::remote_refusal().into());
            }
            Some((base, commit.to_owned()))
        } else if let Some(repo_path) = local_repo_path {
            let base_ref = match input.base_ref.as_ref().or(project
                .config
                .workflow
                .base_ref
                .as_ref())
            {
                Some(base) => base.clone(),
                None => git::default_branch(repo_path)?,
            };
            let (commit, warning) =
                hooks::worktree::before_create(&settings, repo_path, &base_ref)?;
            refresh_warning = warning;
            Some((base_ref, commit))
        } else {
            None
        };
        let reservation = self
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Removal shares this reservation. Re-read after waiting, before any
        // filesystem mutation, while retaining legitimate project edits.
        let mut current_project = self.projects.get(&input.project_id)?;
        current_project.config.workflow = current_project.config.workflow.normalized()?;
        let current_repo = pick_repo(&current_project, repo.map(|repo| repo.id.as_str()))?;
        if project.kind != current_project.kind
            || repo.map(|repo| (&repo.id, &repo.path))
                != current_repo.map(|repo| (&repo.id, &repo.path))
        {
            return Err(CoreError::coded(
                ErrorCode::ProjectRepositoryChanged,
                "Project repository changed while creating session",
            ));
        }
        let repo_id = current_repo.map(|repo| repo.id.clone());
        let project = current_project;
        let repo = pick_repo(&project, repo_id.as_deref())?;
        let branch_name_reservation = joining_worktree.then(|| {
            self.branch_names
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        });
        let existing = join()?;
        check_remote_pair(&self.db.conn(), &remote, repo)?;
        if let Some(w) = &existing {
            let stored_remote = queries::worktree_remote_repo(&self.db.conn(), &w.id)?;
            if stored_remote.as_deref() != remote.as_ref().map(|(_, path)| path.as_str()) {
                return Err(git::remote_refusal().into());
            }
        }
        let mut taken: HashSet<String> = self
            .list()?
            .into_iter()
            .filter(|s| s.project_id == project.id)
            .map(|s| s.creature)
            .collect();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let mut creature = pick_creature(&taken, seed);
        // A deleted session leaves its branch behind: an auto name must not reuse a branch that exists.
        if let (false, Some(repo_path), None, None) = (
            joining_worktree,
            local_repo_path,
            &input.name,
            &input.branch,
        ) {
            let branches = worktree::list_branches(repo_path)?;
            let user = git::user_name(repo_path);
            while branches.contains(&branch_name(
                &project.config.branch_prefix,
                user.as_deref(),
                &creature,
            )) {
                taken.insert(creature);
                creature = pick_creature(&taken, seed);
            }
        }
        // S-CW-10: what the asked branch stands for, read from refs (on the host for a remote one) before the folder is
        // named after it. A remote-only `origin/x` works on the local branch `x`.
        let picked = match (&existing, &remote, local_repo_path, &input.branch) {
            (None, Some((runner, path)), _, Some(branch)) => Some(
                worktree::pick_branch_with_runner(runner, Path::new(path), branch)?,
            ),
            (None, None, Some(path), Some(branch)) => Some(worktree::pick_branch(path, branch)?),
            _ => None,
        };
        let picked_local = match &picked {
            Some(PickedBranch::Track { local, .. } | PickedBranch::LocalAtRemote { local }) => {
                Some(local.clone())
            }
            _ => None,
        };
        // The folder is named after the name; without one, after the branch (the local one of a remote pick); without
        // either, after the creature.
        let slug = input
            .name
            .as_deref()
            .map(slugify)
            .filter(|s| !s.is_empty())
            .or_else(|| picked_local.clone())
            .or_else(|| input.branch.clone())
            .unwrap_or_else(|| creature.clone());
        let mut base_commit = None;
        let mut local_undo: Option<LocalUndo> = None;
        let worktree = if let Some(w) = existing {
            Some(w)
        } else if let (Some((runner, remote_repo)), Some(repo)) = (&remote, repo) {
            let (base_ref, commit) =
                prepared_base.expect("repository base was resolved before locking");
            let user = runner
                .run_git(Path::new(remote_repo), &["config", "user.name"])
                .ok();
            let asked = input.branch.clone().unwrap_or_else(|| {
                branch_name(
                    &project.config.branch_prefix,
                    user.as_deref().map(str::trim),
                    &slug,
                )
            });
            // A generated name is read from refs too: one that exists is checked out, as before.
            let picked = match picked {
                Some(picked) => picked,
                None => worktree::pick_branch_with_runner(runner, Path::new(remote_repo), &asked)?,
            };
            let (branch, base, new_branch, track) = match picked {
                PickedBranch::Local => (asked, commit.clone(), false, false),
                PickedBranch::Track {
                    local, remote_ref, ..
                } => (local, remote_ref, true, true),
                PickedBranch::LocalAtRemote { local } => (local, commit.clone(), false, false),
                PickedBranch::New => (asked, commit.clone(), true, false),
            };
            let id = new_id();
            let path = runner
                .add_worktree_with(
                    remote_repo,
                    &format!("ac-wt-{id}"),
                    &branch,
                    &base,
                    new_branch,
                    track,
                    &mut |program, argv| runner.capture(program, argv),
                )
                .inspect_err(|_| {
                    tracing::warn!(host_id = %host_id.escape_default(), worktree_id = %id,
                    "remote worktree add result uncertain; reconciliation required");
                })?;
            base_commit = Some(commit);
            Some(Worktree {
                id,
                repo_id: repo.id.clone(),
                path,
                branch,
                base_ref,
            })
        } else if let (Some(repo), Some(repo_path)) = (repo, local_repo_path) {
            let (base_ref, commit) =
                prepared_base.expect("repository base was resolved before locking");
            let picked = picked.unwrap_or(PickedBranch::New);
            let branch = match &picked {
                PickedBranch::Track { local, .. } | PickedBranch::LocalAtRemote { local } => {
                    local.clone()
                }
                PickedBranch::Local | PickedBranch::New => {
                    input.branch.clone().unwrap_or_else(|| {
                        branch_name(
                            &project.config.branch_prefix,
                            git::user_name(repo_path).as_deref(),
                            &slug,
                        )
                    })
                }
            };
            let root = hooks::worktree::root(&settings, &project, repo_path)?;
            let path = unique_worktree_path(&root, "", &slug);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // The branch this create made, for a failed insert to remove while it is still where it was made.
            let new_branch = match &picked {
                PickedBranch::Track {
                    local,
                    remote_ref,
                    commit: at,
                } => {
                    worktree::add_tracking_worktree(repo_path, &path, local, remote_ref)?;
                    Some((local.clone(), at.clone()))
                }
                PickedBranch::New => {
                    worktree::add_worktree(repo_path, &path, &branch, &commit, true)?;
                    Some((branch.clone(), commit.clone()))
                }
                PickedBranch::Local | PickedBranch::LocalAtRemote { .. } => {
                    worktree::add_worktree(repo_path, &path, &branch, &commit, false)?;
                    None
                }
            };
            local_undo = Some(LocalUndo {
                repo: repo_path.to_path_buf(),
                path: path.clone(),
                new_branch,
            });
            base_commit = Some(commit);
            Some(Worktree {
                id: new_id(),
                repo_id: repo.id.clone(),
                path: path.to_string_lossy().into_owned(),
                branch,
                base_ref,
            })
        } else {
            None
        };
        let cwd = match &worktree {
            Some(w) if w.path.is_empty() => {
                return Err(CoreError::Invalid("Worktree path is empty".into()));
            }
            Some(w) => w.path.clone(),
            None => project.local_root()?.to_string_lossy().into_owned(),
        };
        let auto_named = input.name.is_none() && input.branch.is_none();
        let title = input.name.unwrap_or_else(|| creature.clone());
        let ticket = project
            .config
            .ticket_pattern
            .as_deref()
            .and_then(|pattern| {
                crate::ledger::ticket::detect_ticket(
                    pattern,
                    &title,
                    worktree.as_ref().map_or("", |w| &w.branch),
                    None,
                )
            });
        // M27-T06c: the card's choice wins over the Settings defaults; a chosen model comes with the card's effort (none:
        // the model's own), never the Settings one
        let effort = match (&input.model, &input.effort) {
            (None, None) => settings.worktree.default_effort.for_agent(input.agent),
            _ => input.effort.clone(),
        };
        let model = input
            .model
            .clone()
            .or_else(|| settings.worktree.default_model.for_agent(input.agent));
        let now = now_rfc3339();
        let session = Session {
            limits: Some(Default::default()),
            team_limits: Some(Default::default()),
            reconnect: None,
            watchdog_frozen: None,
            stalled_since: None,
            queue_hold: None,
            fast: None,
            switch: Default::default(),
            team,
            id: new_id(),
            project_id: project.id.clone(),
            worktree,
            cwd,
            host_id,
            account_id: input.account_id,
            parent_id: input.parent_id,
            title,
            creature,
            auto_named,
            agent: input.agent,
            mode: input.mode,
            state: SessionState::Starting,
            work_status: WorkStatus::InProgress,
            note: input.note.unwrap_or_default(),
            pinned: false,
            ticket,
            unread: false,
            last_seen_seq: None,
            created_at: now.clone(),
            updated_at: now,
            model,
            effort,
            context_usage: None,
            cost_usd: None,
            // only a chat session has an agent to ask less of
            permission_mode: worker_mode.unwrap_or_else(|| match input.mode {
                SessionMode::Chat => settings.defaults_for(input.agent).permission_mode,
                SessionMode::Terminal => PermissionMode::Ask,
            }),
        };
        let remote_repo = remote.as_ref().map(|(_, path)| path.as_str());
        // No database mutex spans a remote process, including compensating removal.
        let inserted = (|| -> Result<()> {
            let mut conn = self.db.conn();
            check_remote_pair(&conn, &remote, repo)?;
            queries::insert(
                &mut conn,
                &session,
                base_commit.as_deref(),
                remote_repo,
                joining_worktree,
            )
        })();
        if let Err(error) = inserted {
            if let (false, Some((runner, repo))) = (joining_worktree, &remote) {
                if runner
                    .remove_worktree_with(repo, &session.cwd, false, &mut |program, argv| {
                        runner.capture(program, argv)
                    })
                    .is_err()
                {
                    tracing::warn!(host_id = %session.host_id.escape_default(),
                        worktree_id = %session.worktree.as_ref().expect("remote worktree").id,
                        "could not remove unrecorded remote worktree; reconciliation required");
                }
            }
            if let Some(undo) = &local_undo {
                undo_local_create(undo);
            }
            return Err(error);
        }
        drop(branch_name_reservation);
        drop(reservation);
        self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        if let Some(text) = refresh_warning {
            self.append_event(&session.id, AgentEvent::Notice { text })?;
        }
        if let (false, Some(repo_path)) = (joining_worktree, local_repo_path) {
            if let Err(error) =
                hooks::worktree::after_create(self, &project, repo_path, &session, input.run_setup)
            {
                self.append_event(
                    &session.id,
                    AgentEvent::Error {
                        message: error.to_string(),
                    },
                )?;
                return Err(error);
            }
        }
        // The last look before a process exists: nothing that takes time is left between it and the spawn.
        let started = self.runtime.start_if(
            &session,
            &mut || {
                if !may_start(&session) {
                    return Ok(false);
                }
                let lost_changed =
                    hooks::lifecycle::record_team_boot(&self.db.conn(), &session.id)?;
                if lost_changed {
                    self.sink.emit(CoreEvent::LostChanged);
                }
                Ok(true)
            },
            &permits,
        );
        if matches!(started, Ok(false)) {
            return self.set_state_input(&session.id, StateInput::Slept);
        }
        if let Err(error) = started {
            hooks::lifecycle::clear_team_live(&self.db.conn(), &session.id)?;
            // ChatRuntime reports its own translated spawn error. Terminal and
            // other runtimes may only report Exited or return an error.
            let already_reported = queries::transcript(&self.db.conn(), &session.id)?
                .last()
                .is_some_and(|item| matches!(item.event, AgentEvent::Error { .. }));
            if !already_reported {
                self.append_event(
                    &session.id,
                    AgentEvent::Error {
                        message: error.to_string(),
                    },
                )?;
            }
        }
        self.get(&session.id)
    }

    /// What `create` would do about the branch of this input (S-CW-10), for the Create dialog to ask while the user types.
    /// `None` while there is nothing to decide: a folder project has no branch, and with neither a name nor a branch the
    /// creature name `create` picks is free by construction.
    pub fn branch_plan(&self, input: &CreateSessionInput) -> Result<Option<BranchPlan>> {
        let project = self.projects.get(&input.project_id)?;
        let repo = pick_repo(&project, input.repo_id.as_deref())?;
        let remote = hooks::worktree::remote_context(
            self,
            repo,
            input.host_id.as_deref().unwrap_or("local"),
        )?;
        let Some(repo) = repo else {
            return Ok(None);
        };
        let (runner, repo_path) = match &remote {
            Some((runner, path)) => {
                validate_remote_checkout(runner, path)?;
                (runner, Path::new(path))
            }
            None => (&git::Runner::Local, repo.local_path()?),
        };
        let branch = match (&input.branch, input.name.as_deref().map(slugify)) {
            (Some(branch), _) => branch.clone(),
            (None, Some(slug)) if !slug.is_empty() => branch_name(
                &project.config.branch_prefix,
                runner
                    .run_git(repo_path, &["config", "user.name"])
                    .ok()
                    .as_deref()
                    .map(str::trim),
                &slug,
            ),
            _ => return Ok(None),
        };
        // A remote-only branch: Create works on its local branch, and New branch takes a name that is neither local nor
        // on a remote. LocalBranchDiffers comes back as the error.
        if let PickedBranch::Track { local, .. } | PickedBranch::LocalAtRemote { local } =
            worktree::pick_branch_with_runner(runner, repo_path, &branch)?
        {
            let refs = runner.run_git(
                repo_path,
                &[
                    "for-each-ref",
                    "--format=%(refname)",
                    "refs/heads",
                    "refs/remotes",
                ],
            )?;
            let taken = |name: &str| {
                refs.lines().any(|reference| {
                    reference.strip_prefix("refs/heads/") == Some(name)
                        || reference
                            .strip_prefix("refs/remotes/")
                            .and_then(|rest| rest.split_once('/'))
                            .is_some_and(|(_, rest)| rest == name)
                })
            };
            let free_name = (2u64..)
                .map(|n| format!("{local}-{n}"))
                .find(|name| !taken(name))
                .expect("an unbounded range has a free name");
            return Ok(Some(BranchPlan {
                exists: true,
                checked_out_at: worktree::checked_out_at_with_runner(runner, repo_path, &local)?,
                branch,
                free_name,
                local_branch: Some(local),
            }));
        }
        let branches = worktree::list_branches_with_runner(runner, repo_path)?;
        let mut free_name = branch.clone();
        for n in 2u64.. {
            if !branches.contains(&free_name) {
                break;
            }
            free_name = format!("{branch}-{n}");
        }
        Ok(Some(BranchPlan {
            exists: branches.contains(&branch),
            checked_out_at: worktree::checked_out_at_with_runner(runner, repo_path, &branch)?,
            branch,
            free_name,
            local_branch: None,
        }))
    }

    pub fn list(&self) -> Result<Vec<Session>> {
        let mut sessions = queries::list(&self.db.conn())?;
        for session in &mut sessions {
            session.reconnect = self.runtime.reconnect_plan(&session.id);
            self.sink.set_watchdog_flag(session);
        }
        Ok(sessions)
    }

    pub fn recover_after_restart(&self) -> Result<Vec<Session>> {
        self.recover_with_hosted(&std::collections::HashMap::new())
    }

    pub fn recover_with_hosted(
        &self,
        hosted: &std::collections::HashMap<String, crate::host_client::HostedRecovery>,
    ) -> Result<Vec<Session>> {
        let remote = self
            .runtime
            .supports_remote_terminal()
            .then(|| self.recovery_service());
        let (mut changed, resume) =
            hooks::lifecycle::recover_after_restart(&self.db, &self.sink, remote.as_ref(), hosted)?;
        if self.settings.get()?.worktree.auto_resume_on_restart {
            for id in resume {
                if self.deletion_pending(&id)? {
                    continue;
                }
                let session = self.set_state_input(&id, StateInput::Woke)?;
                if let Err(error) = self.runtime.start(&session) {
                    self.append_event(
                        &id,
                        AgentEvent::Error {
                            message: error.to_string(),
                        },
                    )?;
                    tracing::warn!(%id, %error, "cannot resume session after restart");
                }
                if let Some(session) = changed.iter_mut().find(|s| s.id == id) {
                    *session = self.get(&id)?;
                }
            }
        }
        Ok(changed)
    }

    /// S-SE-5: explicit clock for deterministic idle-sleep checks.
    pub fn tick(&self, now: chrono::DateTime<chrono::Utc>) -> Result<Vec<String>> {
        hooks::lifecycle::tick(self, now)
    }

    pub(crate) fn stop_running(&self) {
        self.lifecycle_stopped.store(true, Ordering::Release);
        match self.list() {
            Ok(sessions) => {
                for session in sessions {
                    if self.runtime.is_running(&session.id)
                        && !self.runtime.survives_app_exit(&session.id)
                    {
                        if let Err(error) = self.record_team_stop(&session.id) {
                            tracing::warn!(id = %session.id, %error, "cannot record team app stop");
                        }
                        if let Err(error) = self.runtime.stop(&session.id) {
                            tracing::warn!(id = %session.id, %error, "cannot stop session during shutdown");
                        }
                    }
                }
            }
            Err(error) => tracing::warn!(%error, "cannot list sessions during shutdown"),
        }
    }

    pub fn set_first_message_prefix(&self, id: &str, prefix: String) {
        self.first_message_prefixes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.into(), prefix);
    }

    pub(crate) fn take_first_message_prefix(&self, id: &str) -> Option<String> {
        self.first_message_prefixes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
    }

    pub fn get(&self, id: &str) -> Result<Session> {
        let mut session = queries::get(&self.db.conn(), id)?;
        session.reconnect = self.runtime.reconnect_plan(id);
        self.sink.set_watchdog_flag(&mut session);
        Ok(session)
    }

    /// S-RS-7: marks the working chat session `id` stalled, its agent silent since `since` (RFC 3339), or clears the
    /// mark (`None`); the window hears of a change. A mark already there keeps its time.
    pub(crate) fn set_stalled(&self, id: &str, since: Option<String>) {
        let changed = {
            let mut stalled = self
                .sink
                .stalled
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            match since {
                Some(_) if stalled.contains_key(id) => false,
                Some(since) => stalled.insert(id.to_owned(), since).is_none(),
                None => stalled.remove(id).is_some(),
            }
        };
        if changed {
            if let Ok(session) = self.get(id) {
                self.sink.emit(CoreEvent::SessionChanged(session));
            }
        }
    }

    /// S-CH-20: holds the session's queue for `hold`'s reason, or lifts the hold (`None`); the window hears of a change.
    pub(crate) fn set_queue_hold(&self, id: &str, hold: Option<crate::model::QueueHold>) {
        let changed = {
            let mut holds = self
                .sink
                .queue_hold
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            match hold {
                Some(hold) => holds.insert(id.to_owned(), hold) != Some(hold),
                None => holds.remove(id).is_some(),
            }
        };
        if changed {
            if let Ok(session) = self.get(id) {
                self.sink.emit(CoreEvent::SessionChanged(session));
            }
        }
    }

    /// S-CH-20: why the session's queue waits, if it does.
    pub(crate) fn queue_hold(&self, id: &str) -> Option<crate::model::QueueHold> {
        self.sink
            .queue_hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .copied()
    }

    pub(crate) fn watchdog_frozen_changed(&self, host: &str, id: &str, pids: &[u32], frozen: bool) {
        let changed = {
            let mut sessions = self.sink.watchdog_frozen.lock().unwrap();
            let was_frozen = sessions.contains_key(id);
            if frozen {
                sessions
                    .entry(id.into())
                    .or_insert_with(|| (host.into(), HashSet::new()))
                    .1
                    .extend(pids);
            } else if let Some((_, current)) = sessions.get_mut(id) {
                current.retain(|pid| !pids.contains(pid));
                if current.is_empty() {
                    sessions.remove(id);
                }
            }
            was_frozen != sessions.contains_key(id)
        };
        if !changed {
            return;
        }
        if let Ok(session) = self.get(id) {
            self.sink.emit(CoreEvent::SessionChanged(session));
        }
    }

    pub(crate) fn watchdog_prune_frozen(&self, host: &str) {
        let cleared = {
            let reports = self.db.2.lock().unwrap();
            let Some((_, report)) = reports.get(host).filter(|(_, report)| report.ok) else {
                return;
            };
            let mut frozen = self.sink.watchdog_frozen.lock().unwrap();
            let mut cleared = Vec::new();
            frozen.retain(|id, (session_host, pids)| {
                if session_host != host {
                    return true;
                }
                pids.retain(|pid| report.procs.iter().any(|proc| proc.pid == *pid));
                if pids.is_empty() {
                    cleared.push(id.clone());
                }
                !pids.is_empty()
            });
            cleared
        };
        for id in cleared {
            if let Ok(session) = self.get(&id) {
                self.sink.emit(CoreEvent::SessionChanged(session));
            }
        }
    }

    /// Whether the transcript holds the notice `text` already: for a notice that is raised once per session.
    pub fn has_notice(&self, id: &str, text: &str) -> Result<bool> {
        let conn = self.db.conn();
        // the LIKE only narrows the rows (`_` in a key matches any one character); each one is read to be sure
        let mut stmt = conn.prepare(
            "SELECT CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 AND event_json LIKE '%' || ?2 || '%'",
        )?;
        let rows = stmt.query_map(rusqlite::params![id, text], |row| row.get::<_, Vec<u8>>(0))?;
        for json in rows {
            if let AgentEvent::Notice { text: found } = AgentEvent::decode_stored(&json?) {
                if found == text {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Read only the newest items in chronological order, without marking the session read.
    pub fn transcript_tail(&self, id: &str, limit: usize) -> Result<Vec<TranscriptItem>> {
        let conn = self.db.conn();
        queries::get(&conn, id)?;
        let mut stmt = conn.prepare("SELECT seq, at, CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 ORDER BY seq DESC LIMIT ?2")?;
        let mut items = stmt
            .query_map(
                rusqlite::params![id, i64::try_from(limit).unwrap_or(i64::MAX)],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                    ))
                },
            )?
            .map(|row| {
                let (seq, at, json) = row?;
                Ok(TranscriptItem {
                    seq,
                    at,
                    event: AgentEvent::decode_stored(&json),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        items.reverse();
        Ok(items)
    }

    /// What the split view shows of a session: its pending permission, last text, last error and last notice, from the
    /// newest 200 transcript rows. Does not mark anything read.
    pub fn peek(&self, id: &str) -> Result<SessionPeek> {
        let session = self.get(id)?;
        Ok(peek::peek_from_items(
            id,
            Path::new(&session.cwd),
            &self.transcript_tail(id, 200)?,
        ))
    }

    pub fn worktree_path(&self, id: &str) -> Result<PathBuf> {
        let session = self.get(id)?;
        if self.remote_worktree_repo(&session)?.is_some() {
            return Err(CoreError::coded(
                ErrorCode::LocalWorktreeRequired,
                "This operation requires a local worktree",
            ));
        }
        session
            .worktree
            .map(|worktree| PathBuf::from(worktree.path))
            .ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::SessionWorktreeMissing,
                    "This session has no worktree",
                )
            })
    }

    pub(crate) fn remote_worktree_repo(&self, session: &Session) -> Result<Option<String>> {
        match &session.worktree {
            Some(worktree) => queries::worktree_remote_repo(&self.db.conn(), &worktree.id),
            None => Ok(None),
        }
    }

    pub fn files_path(&self, id: &str) -> Result<PathBuf> {
        let session = self.get(id)?;
        let host = crate::hosts::HostService::new(self.db.clone()).get(&session.host_id)?;
        if host.kind == crate::model::HostKind::Ssh {
            return Err(CoreError::coded(
                ErrorCode::SshFilesUnsupported,
                "File browsing on SSH machines is not available yet",
            ));
        }
        if self.remote_worktree_repo(&session)?.is_none() {
            return Ok(PathBuf::from(session.cwd));
        }
        let distro = host
            .distro
            .as_deref()
            .filter(|d| crate::hosts::valid_target(d));
        if let (crate::model::HostKind::Wsl, true, Some(distro)) = (host.kind, host.enabled, distro)
        {
            let path = git::posix_path(&session.cwd)?;
            if path.contains(['\\', ':']) {
                return Err(git::remote_refusal().into());
            }
            if !crate::monitor::remote::read_wsl_running()
                .is_some_and(|running| crate::monitor::remote::is_running(&running, distro))
            {
                return Err(CoreError::coded(
                    ErrorCode::WslFilesHostNotRunning,
                    "Files require a running WSL host",
                ));
            }
            let (runner, verified_path) = self.git_context(id)?;
            if verified_path != path
                || session.worktree.as_ref().map(|w| w.path.as_str()) != Some(path.as_str())
            {
                return Err(git::remote_refusal().into());
            }
            runner.run_git(Path::new(&path), &["rev-parse", "--show-toplevel"])?;
            let mut root = PathBuf::from(format!(r"\\wsl.localhost\{distro}"));
            root.extend(path.trim_start_matches('/').split('/'));
            return Ok(root);
        }
        Err(git::remote_refusal().into())
    }

    /// Resolve Git operations against the saved worktree and repository pair.
    pub fn git_context(&self, id: &str) -> Result<(git::Runner, String)> {
        let session = self.get(id)?;
        let path = session
            .worktree
            .as_ref()
            .ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::SessionWorktreeMissing,
                    "This session has no worktree",
                )
            })?
            .path
            .clone();
        if let Some(remote_repo) = self.remote_worktree_repo(&session)? {
            let host = crate::hosts::HostService::new(self.db.clone()).get(&session.host_id)?;
            if host.kind == crate::model::HostKind::Wsl
                && !git::changes_wsl_running().is_some_and(|running| {
                    host.distro
                        .as_deref()
                        .is_some_and(|distro| crate::monitor::remote::is_running(&running, distro))
                })
            {
                return Err(CoreError::coded(
                    ErrorCode::WslChangesHostNotRunning,
                    "Changes require a running WSL host",
                ));
            }
            let (_, _, root) = git::Runner::Host(host.clone()).host_context(&remote_repo)?;
            if git::posix_path(&path)? != path {
                return Err(git::remote_refusal().into());
            }
            let id = &session
                .worktree
                .as_ref()
                .expect("worktree resolved above")
                .id;
            if path != format!("{root}/ac-wt-{id}") {
                return Err(git::remote_refusal().into());
            }
            let runner = git::Runner::HostWorktree {
                host,
                repo: remote_repo,
                path: path.clone(),
            };
            Ok((runner, path))
        } else {
            Ok((git::Runner::Local, path))
        }
    }

    pub fn change_git_worktree<T>(
        &self,
        id: &str,
        write: impl FnOnce(&git::Runner, &str) -> std::result::Result<T, git::GitError>,
    ) -> Result<T> {
        let (runner, worktree) = self.git_context(id)?;
        Ok(write(&runner, &worktree)?)
    }

    pub fn set_agent_ref(&self, id: &str, agent_ref: &str) -> Result<()> {
        let changed = self.db.conn().execute(
            "UPDATE sessions SET agent_cost_usd = CASE WHEN agent_ref = ?2 THEN agent_cost_usd ELSE 0 END, agent_ref = ?2 WHERE id = ?1",
            rusqlite::params![id, agent_ref],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(id.into()));
        }
        Ok(())
    }

    /// S-SW-11: keeps the limit that stopped the current agent's turn in `sessions.limit_json` (`None`: the next turn
    /// started), and announces the session when that changed.
    pub(crate) fn set_limit(
        &self,
        id: &str,
        limit: Option<&crate::agent_switch::model::LimitHit>,
    ) -> Result<()> {
        let json = limit
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| CoreError::Invalid(format!("limit: {e}")))?;
        let session = {
            let conn = self.db.conn();
            if !crate::db::agent_switch::set_limit(&conn, id, json.as_deref())? {
                return Ok(());
            }
            queries::get(&conn, id)?
        };
        self.sink.emit(CoreEvent::SessionChanged(session));
        Ok(())
    }

    pub fn agent_ref(&self, id: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        self.db
            .conn()
            .query_row(
                "SELECT agent_ref FROM sessions WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(id.into()))
    }

    /// Records a launch on `account` (the provider's choice, S-AC-2): `bind_launch_account`, with `shared` told by the
    /// core's accounts. A service made without a Core (a unit test) knows no shared history.
    pub(crate) fn bind_launch(
        &self,
        id: &str,
        account: Option<&crate::model::Account>,
    ) -> Result<LaunchBind> {
        let before = self.get(id)?.account_id;
        let shared = self.accounts.get().is_some_and(|accounts| {
            crate::account_history::launch_shares(accounts, before.as_deref(), account)
        });
        self.bind_launch_account(id, account, shared)
    }

    /// Records the launch account. Keeps agent_ref when the old and the new account both use the shared history (System
    /// default counts as shared); otherwise clears it and says so. Writes the notices below when the account changed
    /// (S-AC-16): "Now on <account>", or that the agent starts fresh. A session with no conversation yet (a first launch)
    /// gets no notice: nothing goes on, and nothing is lost.
    pub fn bind_launch_account(
        &self,
        id: &str,
        account: Option<&crate::model::Account>,
        shared: bool,
    ) -> Result<LaunchBind> {
        use rusqlite::OptionalExtension;
        let account_id = account.map(|a| a.id.as_str());
        let (bind, conversation, session) = {
            let conn = self.db.conn();
            let (before, conversation): (Option<String>, Option<String>) = conn
                .query_row(
                    "SELECT account_id, agent_ref FROM sessions WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| CoreError::NotFound(id.into()))?;
            if before.as_deref() == account_id {
                return Ok(LaunchBind::Same);
            }
            conn.execute(
                "UPDATE sessions SET account_id = ?2, agent_ref = CASE WHEN ?3 THEN agent_ref END, updated_at = ?4 WHERE id = ?1",
                rusqlite::params![id, account_id, shared, now_rfc3339()],
            )?;
            let bind = if shared {
                LaunchBind::Resumes
            } else {
                LaunchBind::Fresh
            };
            (bind, conversation, queries::get(&conn, id)?)
        };
        self.sink.emit(CoreEvent::SessionChanged(session));
        if conversation.is_some() {
            let text = match (bind, account) {
                (LaunchBind::Fresh, Some(account)) => {
                    format!("notice.account_fresh|{}", account.label)
                }
                (LaunchBind::Fresh, None) => "notice.account_fresh_system".into(),
                (_, Some(account)) => format!("notice.account_now|{}", account.label),
                (_, None) => "notice.account_now_system".into(),
            };
            self.append_event(id, AgentEvent::Notice { text })?;
        }
        Ok(bind)
    }

    pub fn session_set_limits(
        &self,
        id: String,
        limits: crate::model::SessionLimits,
    ) -> Result<Session> {
        self.set_limits(&id, limits, false)
    }

    pub fn team_set_limits(
        &self,
        lead_id: String,
        limits: crate::model::SessionLimits,
    ) -> Result<Session> {
        self.set_limits(&lead_id, limits, true)
    }

    fn set_limits(
        &self,
        id: &str,
        limits: crate::model::SessionLimits,
        team: bool,
    ) -> Result<Session> {
        let limits = limits.normalized();
        let session = {
            let conn = self.db.conn();
            let session = queries::get(&conn, id)?;
            if team && session.team != Some(TeamRole::Lead) {
                return Err(CoreError::coded(
                    ErrorCode::SessionIsNotTeamLead,
                    "session is not a team lead",
                ));
            }
            let sql = if team {
                "UPDATE sessions SET team_ram_limit_mb=?2,team_cpu_limit_pct=?3,updated_at=?4 WHERE id=?1"
            } else {
                "UPDATE sessions SET ram_limit_mb=?2,cpu_limit_pct=?3,updated_at=?4 WHERE id=?1"
            };
            conn.execute(
                sql,
                rusqlite::params![id, limits.ram_mb, limits.cpu_pct, now_rfc3339()],
            )?;
            queries::get(&conn, id)?
        };
        self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        Ok(session)
    }

    pub(crate) fn notify_limit(&self, finding: &crate::hosts::watchdog::Finding) {
        if let Some(session) = finding
            .session_id
            .as_deref()
            .and_then(|id| self.get(id).ok())
        {
            self.sink.emit(CoreEvent::ResourceLimit {
                session,
                rule: finding.rule.clone(),
            });
        }
    }

    pub fn update(&self, id: &str, patch: SessionPatch) -> Result<Session> {
        let session = {
            let conn = self.db.conn();
            let mut s = queries::get(&conn, id)?;
            if let Some(title) = patch.title {
                s.title = title;
                s.auto_named = false;
            }
            if let Some(note) = patch.note {
                s.note = note;
            }
            if let Some(pinned) = patch.pinned {
                s.pinned = pinned;
            }
            if let Some(status) = patch.work_status {
                s.work_status = status;
            }
            s.updated_at = now_rfc3339();
            queries::save(&conn, &s)?;
            s
        };
        self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        Ok(session)
    }

    /// Keeps the permission mode of a chat session (S-PM-1) and announces it. It does not reach the agent: that is
    /// `ChatRuntime::set_permission_mode`, which calls this once the agent has the mode.
    pub fn set_permission_mode(&self, id: &str, mode: PermissionMode) -> Result<Session> {
        let session = {
            let conn = self.db.conn();
            let session = queries::get(&conn, id)?;
            check_permission_mode(&session, mode)?;
            if session.permission_mode == mode {
                return Ok(session);
            }
            queries::set_permission_mode(&conn, id, mode)?;
            Session {
                permission_mode: mode,
                ..session
            }
        };
        self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        Ok(session)
    }

    /// Kept separately from title/note updates so only the runtime can confirm a live change (S-MD-1).
    pub fn set_model_settings(
        &self,
        id: &str,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<Session> {
        let session = {
            let conn = self.db.conn();
            let mut session = queries::get(&conn, id)?;
            if session.mode != SessionMode::Chat || session.agent == crate::model::AgentKind::Blank
            {
                return Err(CoreError::coded(
                    ErrorCode::SessionModelControlsUnavailable,
                    "This session has no model controls",
                ));
            }
            session.model = model;
            session.effort = effort;
            queries::save(&conn, &session)?;
            session
        };
        self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        Ok(session)
    }

    /// S-MD-1: Fast as the user last set it for the session; `None` follows the CLI.
    pub(crate) fn fast(&self, id: &str) -> Option<bool> {
        self.sink
            .fast
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .copied()
    }

    /// S-MD-1: Fast as the agent took it (`None`: follows the CLI again); the window hears of a change.
    pub(crate) fn set_fast(&self, id: &str, fast: Option<bool>) -> Result<Session> {
        let changed = {
            let mut map = self
                .sink
                .fast
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            match fast {
                Some(fast) => map.insert(id.to_owned(), fast) != Some(fast),
                None => map.remove(id).is_some(),
            }
        };
        let session = self.get(id)?;
        if changed {
            self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        }
        Ok(session)
    }

    /// S-SB-7: refused with WorktreeHasLocalFiles when the worktree has local-only files.
    pub fn delete(&self, id: &str, delete_branch: bool) -> Result<bool> {
        self.delete_inner(id, delete_branch, None, LocalFilesRule::Refuse)
    }

    /// S-SB-7: the user saw `shown` and ticked "Delete these files too". The list is read again after the agent stops,
    /// and the delete goes on only when it is empty or equal to `shown`; otherwise WorktreeHasLocalFiles.
    pub fn delete_with_local_files(
        &self,
        id: &str,
        delete_branch: bool,
        shown: &LocalOnlyFiles,
    ) -> Result<bool> {
        self.delete_inner(id, delete_branch, None, LocalFilesRule::Shown(shown))
    }

    /// S-SB-7: what the delete dialog shows. Empty for a folder project, a worktree another session uses, a remote
    /// worktree (its delete refuses any ignored entry by itself) and a worktree folder that is gone. A worktree Git can
    /// no longer read is `broken`, with an empty list: its delete leaves the folder on disk. A healthy one also lists its
    /// uncommitted changes (the first 20, with the total), from the same `git status` the delete's dirty check reads.
    pub fn delete_preview(&self, id: &str) -> Result<DeletePreview> {
        // Wait for any in-flight archive before showing a failure the user can confirm.
        let _reservation = self
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session = self.get(id)?;
        self.check_cleanup_preview(id)?;
        let preview = DeletePreview {
            archive_failure: self.archive_failure(id)?,
            ..DeletePreview::default()
        };
        let Some(w) = &session.worktree else {
            return Ok(preview);
        };
        if self.worktree_is_shared(&session, w)? || self.remote_worktree_repo(&session)?.is_some() {
            return Ok(preview);
        }
        let path = Path::new(&w.path);
        let repo = self.worktree_repo(&session, w)?;
        let repo_path = repo.local_path()?;
        if worktree::is_broken(repo_path, path)? {
            return Ok(DeletePreview {
                broken: true,
                ..preview
            });
        }
        if !path.exists() {
            return Ok(preview);
        }
        // the same `git status` the delete's dirty check reads, in Git's order
        let files = crate::git::status::status(path)?.files;
        Ok(DeletePreview {
            local_files: git::local_files::local_only_files(path, repo_path)?,
            branch_proof: worktree::branch_merge_proof(repo_path, &w.branch, &repo.default_branch),
            broken: false,
            uncommitted: files
                .iter()
                .take(UNCOMMITTED_LISTED)
                .map(|f| f.path.clone())
                .collect(),
            uncommitted_total: u32::try_from(files.len()).unwrap_or(u32::MAX),
            ..preview
        })
    }

    /// The project repository a worktree belongs to.
    fn worktree_repo(&self, session: &Session, w: &Worktree) -> Result<Repo> {
        self.projects
            .get(&session.project_id)?
            .repos
            .into_iter()
            .find(|r| r.id == w.repo_id)
            .ok_or_else(|| CoreError::NotFound(format!("repository {}", w.repo_id)))
    }

    pub(crate) fn is_running(&self, id: &str) -> bool {
        self.runtime.is_running(id)
    }

    pub(crate) fn base_commit(&self, worktree_id: &str) -> Result<Option<String>> {
        Ok(self.db.conn().query_row(
            "SELECT base_commit FROM worktrees WHERE id=?1",
            [worktree_id],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn worktree_is_shared(&self, session: &Session, w: &Worktree) -> Result<bool> {
        queries::worktree_has_other_session(&self.db.conn(), &w.id, &session.id)
    }

    /// Cleanup revalidates under the same worktree/runtime locks as normal deletion.
    pub(crate) fn delete_checked(
        &self,
        id: &str,
        delete_branch: bool,
        check: &dyn Fn(&Session) -> Result<()>,
    ) -> Result<bool> {
        self.delete_inner(id, delete_branch, Some(check), LocalFilesRule::Cleanup)
    }

    pub(crate) fn forget_removed(&self, session: &Session) -> Result<()> {
        let id = session.id.as_str();
        if matches!(session.team, Some(TeamRole::Worker { .. })) {
            self.sink.bump_team_signal();
        }
        self.sink.forget(id);
        self.runtime.forget(id)?;
        self.first_message_prefixes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        {
            let mut focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
            if focused.as_deref() == Some(id) {
                *focused = None;
            }
        }
        self.sink.emit(CoreEvent::SessionRemoved { id: id.into() });
        Ok(())
    }

    /// Newest rows before an exclusive cursor, in ascending sequence order.
    /// Reading a page does not change focus or unread state.
    pub fn transcript_page(
        &self,
        id: &str,
        before_seq: Option<i64>,
        limit: u32,
    ) -> Result<TranscriptPage> {
        let conn = self.db.conn();
        queries::get(&conn, id)?;
        queries::transcript_page(&conn, id, before_seq, limit).map(heads)
    }

    /// Read task history for the team without changing focus or unread state.
    pub fn task_transcript(&self, id: &str) -> Result<Vec<TranscriptItem>> {
        let conn = self.db.conn();
        queries::get(&conn, id)?;
        Ok(queries::task_transcript(&conn, id)?
            .iter()
            .map(ipc_item)
            .collect())
    }

    /// One row as stored (S-RS-2): what "Hiện đầy đủ" shows of a row the window got as a head.
    pub fn transcript_item(&self, id: &str, seq: i64) -> Result<TranscriptItem> {
        let conn = self.db.conn();
        queries::get(&conn, id)?;
        queries::transcript_item(&conn, id, seq)
    }

    pub fn open(&self, id: &str, limit: u32) -> Result<TranscriptPage> {
        let (page, session) = {
            let mut focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
            let conn = self.db.conn();
            let page =
                queries::open_transcript_page(&conn, id, limit, self.runtime.has_pending(id))?;
            queries::mark_read(&conn, id, false)?;
            *focused = Some(id.into());
            (page, queries::get(&conn, id)?)
        };
        self.sink.emit(CoreEvent::SessionChanged(session));
        Ok(heads(page))
    }

    pub fn set_focused(&self, id: Option<String>) {
        *self.focused.lock().unwrap_or_else(PoisonError::into_inner) = id;
    }

    /// S-NT-1: whether the main window has the focus (true at start). The session on screen counts as seen only while
    /// it does: in the background, minimised or in the tray, its new rows and bells turn it unread, so it toasts.
    /// Turning it true marks that session read (as `open` does) and announces it, if it was unread. Takes `focused`
    /// and then the database, the order `open`, `append_event` and `bell` use; it is not for the window's thread.
    pub fn set_window_focused(&self, window_focused: bool) {
        let result = (|| -> Result<Option<Session>> {
            let focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
            self.window_focused.store(window_focused, Ordering::SeqCst);
            let Some(id) = focused.as_deref().filter(|_| window_focused) else {
                return Ok(None);
            };
            let conn = self.db.conn();
            if !queries::get(&conn, id)?.unread {
                return Ok(None);
            }
            queries::mark_read(&conn, id, false)?;
            Ok(Some(queries::get(&conn, id)?))
        })();
        match result {
            Ok(Some(session)) => self.sink.emit(CoreEvent::SessionChanged(session)),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "cannot mark the open session read"),
        }
    }

    /// The session `id` is on screen in a focused window: what is appended to it, or rung in it, is seen. `focused` is
    /// the guard the caller holds, so the answer cannot change before its write.
    pub(crate) fn on_screen(&self, focused: Option<&str>, id: &str) -> bool {
        focused == Some(id) && self.window_focused.load(Ordering::SeqCst)
    }

    pub fn mark_read(&self, id: &str) -> Result<()> {
        self.set_unread(id, false)
    }

    pub fn mark_unread(&self, id: &str) -> Result<()> {
        self.set_unread(id, true)
    }

    fn set_unread(&self, id: &str, unread: bool) -> Result<()> {
        let session = {
            let conn = self.db.conn();
            queries::mark_read(&conn, id, unread)?;
            queries::get(&conn, id)?
        };
        self.sink.emit(CoreEvent::SessionChanged(session));
        Ok(())
    }

    pub fn append_event(&self, id: &str, ev: AgentEvent) -> Result<TranscriptItem> {
        self.append_event_with_state(id, ev, None)
    }

    /// Apply the remaining wait's state in the same transaction as its resolution.
    pub(crate) fn append_event_with_state(
        &self,
        id: &str,
        ev: AgentEvent,
        remaining: Option<StateInput<'_>>,
    ) -> Result<TranscriptItem> {
        self.append_event_after_commit(id, ev, remaining, |_, _| Ok(()), |_| {})
    }

    /// Updates in-memory state after persistence, while transcript opens are still excluded.
    fn append_event_after_commit(
        &self,
        id: &str,
        ev: AgentEvent,
        remaining: Option<StateInput<'_>>,
        before_commit: impl FnOnce(&rusqlite::Transaction<'_>, i64) -> Result<()>,
        after_commit: impl FnOnce(i64),
    ) -> Result<TranscriptItem> {
        if matches!(ev, AgentEvent::Unknown { .. }) {
            return Err(CoreError::coded(
                ErrorCode::UnknownTranscriptReadOnly,
                "unknown transcript events are read-only",
            ));
        }
        // S-HD-4: the one place a transcript row is written, so every source (chat, team hooks, ledger) is capped once.
        let ev = crate::agents::cap::cap_event(ev);
        let ticket_pattern = if matches!(ev, AgentEvent::UserMessage { .. }) {
            let session = self.get(id)?;
            self.projects
                .get(&session.project_id)?
                .config
                .ticket_pattern
        } else {
            None
        };
        let (item, session) = {
            let focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let mut session = queries::get(&tx, id)?;
            match &ev {
                AgentEvent::ContextUsage {
                    used_tokens,
                    max_tokens,
                    percent,
                } => {
                    session.context_usage = Some(crate::model::ContextUsage {
                        used_tokens: *used_tokens,
                        max_tokens: *max_tokens,
                        percent: *percent,
                    });
                }
                AgentEvent::TurnCompleted {
                    cost_usd: Some(cost),
                    ..
                } if cost.is_finite() && *cost >= 0.0 => {
                    let previous: f64 = tx.query_row(
                        "SELECT agent_cost_usd FROM sessions WHERE id = ?1",
                        [id],
                        |r| r.get(0),
                    )?;
                    // A restarted CLI may reset its counter; otherwise only its increase is new cost.
                    let added = if *cost >= previous {
                        cost - previous
                    } else {
                        *cost
                    };
                    session.cost_usd = Some(session.cost_usd.unwrap_or(0.0) + added);
                    tx.execute(
                        "UPDATE sessions SET agent_cost_usd = ?2 WHERE id = ?1",
                        rusqlite::params![id, cost],
                    )?;
                }
                _ => {}
            }
            if let (None, Some(pattern), AgentEvent::UserMessage { text, .. }) =
                (&session.ticket, ticket_pattern.as_deref(), &ev)
            {
                let has_user: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM transcript WHERE session_id = ?1
                     AND CASE WHEN json_valid(event_json) THEN json_extract(event_json, '$.type') END = 'user_message')",
                    [id],
                    |r| r.get(0),
                )?;
                if !has_user {
                    session.ticket = crate::ledger::ticket::detect_ticket(
                        pattern,
                        &session.title,
                        session.worktree.as_ref().map_or("", |w| &w.branch),
                        Some(text),
                    );
                    tx.execute(
                        "UPDATE sessions SET ticket = ?2 WHERE id = ?1",
                        rusqlite::params![id, session.ticket],
                    )?;
                }
            }
            let last_seq: i64 =
                tx.query_row("SELECT last_seq FROM sessions WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
            session.state = next_state(session.state, &StateInput::Agent(&ev));
            if let Some(input) = remaining {
                session.state = next_state(session.state, &input);
            }
            session.updated_at = now_rfc3339();
            let item = TranscriptItem {
                seq: last_seq + 1,
                at: session.updated_at.clone(),
                event: ev,
            };
            queries::append(&tx, &session, &item, self.on_screen(focused.as_deref(), id))?;
            let session = queries::get(&tx, id)?;
            before_commit(&tx, item.seq)?;
            tx.commit()?;
            after_commit(item.seq);

            (item, session)
        };
        if matches!(session.team, Some(TeamRole::Worker { .. })) {
            self.sink.bump_team_signal();
        }
        self.sink.emit(CoreEvent::TranscriptAppended {
            session_id: id.into(),
            item: ipc_item(&item),
        });
        self.sink.emit_session_changed(session, false);
        Ok(item)
    }

    pub fn set_state_input(&self, id: &str, input: StateInput<'_>) -> Result<Session> {
        self.apply_state_input(id, input, |changed| {
            if changed {
                self.sink.emit(CoreEvent::LostChanged);
            }
        })
    }

    pub(crate) fn set_restore_state(
        &self,
        id: &str,
        input: StateInput<'_>,
    ) -> Result<(Session, bool)> {
        let mut lost_changed = false;
        let session = self.apply_state_input(id, input, |changed| lost_changed = changed)?;
        Ok((session, lost_changed))
    }

    fn apply_state_input(
        &self,
        id: &str,
        input: StateInput<'_>,
        lost_written: impl FnOnce(bool),
    ) -> Result<Session> {
        let (session, changed, lost_changed) = {
            let conn = self.db.conn();
            let mut session = queries::get(&conn, id)?;
            if matches!(
                input,
                StateInput::Slept
                    | StateInput::ProcessExited { .. }
                    | StateInput::Agent(AgentEvent::Exited { .. })
            ) {
                hooks::lifecycle::clear_team_live(&conn, id)?;
            }
            let state = next_state(session.state, &input);
            let changed = state != session.state;
            if changed {
                session.state = state;
                session.updated_at = now_rfc3339();
                queries::save(&conn, &session)?;
            }
            let lost_changed = matches!(input, StateInput::Woke | StateInput::Spawned)
                && hooks::lifecycle::record_team_boot(&conn, id)?;
            (session, changed, lost_changed)
        };
        lost_written(lost_changed);
        if changed {
            if matches!(session.team, Some(TeamRole::Worker { .. })) {
                self.sink.bump_team_signal();
            }
            self.sink.emit(CoreEvent::SessionChanged(session.clone()));
        }
        Ok(session)
    }

    pub(crate) fn record_team_stop(&self, id: &str) -> Result<()> {
        let changed = {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let changed =
                hooks::lifecycle::record_team_stop(&tx, id, hooks::lifecycle::windows_boot_marker)?;
            tx.commit()?;
            changed
        };
        if changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        Ok(())
    }

    pub(crate) fn event_sink(&self) -> Arc<dyn EventSink> {
        self.sink.inner.clone()
    }

    pub(crate) fn recovery_service(&self) -> crate::recovery::RecoveryService {
        crate::recovery::RecoveryService::new(self.db.clone()).with_sink(self.event_sink())
    }

    /// The core's accounts (`Core::open`): the branch-name helper starts on their choice.
    pub(crate) fn set_accounts(&self, accounts: Arc<crate::accounts::AccountService>) {
        let _ = self.accounts.set(accounts);
    }

    /// First-prompt naming (S-CW-9, S-SE-12): independent title/branch switches;
    /// manual names win and the live worktree directory stays in place.
    pub fn rename_from_first_message(&self, id: &str, text: &str) -> Result<()> {
        if self.remote_worktree_repo(&self.get(id)?)?.is_some() {
            return Ok(());
        }
        // A service made without a Core (a unit test) reads the same rows through accounts of its own.
        let own;
        let accounts = match self.accounts.get() {
            Some(accounts) => accounts.as_ref(),
            None => {
                own = crate::accounts::AccountService::new(self.db.clone());
                &own
            }
        };
        hooks::first_prompt::rename_from_first_message(
            &self.db,
            accounts,
            &self.branch_names,
            &self.sink,
            &self.settings.get()?,
            id,
            text,
        )
    }
}

#[cfg(test)]
mod team_tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::hosts::HostService;
    use crate::model::{AddMode, AddProjectInput, AgentDefaults, SettingsPatch, TeamRole};
    use crate::sessions::runtime::NoopRuntime;

    fn team_service() -> (
        Arc<SessionService>,
        Arc<Db>,
        Arc<RecordingSink>,
        tempfile::TempDir,
        String,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        HostService::new(db.clone()).ensure_local().unwrap();
        let sink = RecordingSink::new();
        let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
        let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
        let project = projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let service = SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(NoopRuntime),
            settings,
            projects,
        );
        (service, db, sink, dir, project.id)
    }

    #[test]
    fn worker_requires_a_team_lead() {
        let (svc, _db, sink, _dir, project_id) = team_service();
        let input = || CreateSessionInput {
            project_id: project_id.clone(),
            ..Default::default()
        };
        let ordinary = svc.create(input()).unwrap();
        let lead = svc
            .create(CreateSessionInput {
                team: Some(true),
                ..input()
            })
            .unwrap();
        let worker = svc
            .create_worker(input(), &lead.id, PermissionMode::AcceptEdits)
            .unwrap();
        let count = svc.list().unwrap().len();
        let events = sink.events().len();
        for id in [&ordinary.id, &worker.id, &"missing".to_string()] {
            assert!(
                matches!(svc.create_worker(input(), id, PermissionMode::AcceptEdits), Err(CoreError::Coded { code: ErrorCode::TeamLeadMissing, detail } ) if detail == "team lead not found")
            );
        }
        assert_eq!(svc.list().unwrap().len(), count);
        assert_eq!(sink.events().len(), events);
    }

    #[test]
    fn stale_worker_append_and_save_after_lead_deleted() {
        let (svc, db, _sink, _dir, project_id) = team_service();
        let lead = svc
            .create(CreateSessionInput {
                project_id: project_id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let mut worker = svc
            .create_worker(
                CreateSessionInput {
                    project_id,
                    ..Default::default()
                },
                &lead.id,
                PermissionMode::AcceptEdits,
            )
            .unwrap();
        svc.delete(&lead.id, false).unwrap();
        let item = TranscriptItem {
            seq: 1,
            at: worker.updated_at.clone(),
            event: AgentEvent::Notice {
                text: "after deletion".into(),
            },
        };
        let mut conn = db.conn();
        let tx = conn.transaction().unwrap();
        queries::append(&tx, &worker, &item, false).unwrap();
        worker.note = "saved stale object".into();
        queries::save(&tx, &worker).unwrap();
        tx.commit().unwrap();
        assert_eq!(queries::get(&conn, &worker.id).unwrap().team, None);
        assert_eq!(queries::get(&conn, &worker.id).unwrap().note, worker.note);
        assert_eq!(queries::transcript(&conn, &worker.id).unwrap(), [item]);
    }

    #[test]
    fn deleting_lead_emits_orphaned_worker_changes() {
        let (svc, _db, sink, _dir, project_id) = team_service();
        let input = || CreateSessionInput {
            project_id: project_id.clone(),
            ..Default::default()
        };
        let lead = svc
            .create(CreateSessionInput {
                team: Some(true),
                ..input()
            })
            .unwrap();
        let workers = (0..2)
            .map(|_| {
                svc.create_worker(input(), &lead.id, PermissionMode::AcceptEdits)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let before = sink.events().len();
        svc.delete(&lead.id, false).unwrap();
        let events = sink.events();
        for worker in workers {
            assert_eq!(svc.get(&worker.id).unwrap().team, None);
            assert_eq!(events[before..].iter().filter(|event| matches!(event, CoreEvent::SessionChanged(s) if s.id == worker.id && s.team.is_none())).count(), 1);
        }
    }

    // S-TEAM-6
    #[test]
    fn create_worker_stores_role_and_explicit_mode_before_start() {
        struct WorkerRuntime(Mutex<Vec<Session>>);
        impl SessionRuntime for WorkerRuntime {
            fn start(&self, session: &Session) -> Result<()> {
                assert!(matches!(&session.team, Some(TeamRole::Worker { .. })));
                assert_eq!(session.permission_mode, PermissionMode::AcceptEdits);
                self.0.lock().unwrap().push(session.clone());
                Ok(())
            }
            fn stop(&self, _: &str) -> Result<()> {
                Ok(())
            }
            fn is_running(&self, _: &str) -> bool {
                false
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        HostService::new(db.clone()).ensure_local().unwrap();
        let sink = RecordingSink::new();
        let projects = Arc::new(ProjectService::new(db.clone(), sink.clone()));
        let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
        settings
            .set(SettingsPatch {
                claude_defaults: Some(AgentDefaults {
                    permission_mode: PermissionMode::Bypass,
                }),
                ..Default::default()
            })
            .unwrap();
        let project = projects
            .add(AddProjectInput {
                path: dir.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead_svc = SessionService::new(
            db.clone(),
            sink.clone(),
            Arc::new(NoopRuntime),
            settings.clone(),
            Arc::clone(&projects),
        );
        let input = || CreateSessionInput {
            project_id: project.id.clone(),
            team: Some(true),
            ..Default::default()
        };
        let lead = lead_svc.create(input()).unwrap();
        let runtime = Arc::new(WorkerRuntime(Mutex::new(vec![])));
        let svc = SessionService::new(
            db.clone(),
            sink.clone(),
            runtime.clone(),
            settings,
            projects,
        );
        for form in [SessionMode::Chat, SessionMode::Terminal] {
            let worker = svc
                .create_worker(
                    CreateSessionInput {
                        mode: form,
                        ..input()
                    },
                    &lead.id,
                    PermissionMode::AcceptEdits,
                )
                .unwrap();
            assert_eq!(
                worker.team,
                Some(TeamRole::Worker {
                    lead_id: lead.id.clone()
                })
            );
            assert_eq!(worker.permission_mode, PermissionMode::AcceptEdits);
            assert_eq!(svc.get(&worker.id).unwrap(), worker);
            assert!(runtime.0.lock().unwrap().contains(&worker));
            assert!(sink
                .events()
                .iter()
                .any(|event| matches!(event, CoreEvent::SessionChanged(s) if s == &worker)));
        }
        let count = svc.list().unwrap().len();
        let events = sink.events().len();
        assert!(
            matches!(svc.create_worker(input(), &lead.id, PermissionMode::Bypass), Err(CoreError::Coded { code: ErrorCode::WorkerBypassRefused, detail } ) if detail == "a team worker never runs in bypass")
        );
        assert!(svc
            .create_worker(input(), "missing-lead", PermissionMode::AcceptEdits)
            .is_err());
        assert_eq!(svc.list().unwrap().len(), count);
        assert_eq!(sink.events().len(), events);
        assert_eq!(runtime.0.lock().unwrap().len(), 2);
        db.conn().execute_batch("CREATE TRIGGER reject_worker BEFORE INSERT ON sessions WHEN NEW.team_role='worker' BEGIN SELECT RAISE(ABORT,'reject worker'); END;").unwrap();
        assert!(svc
            .create_worker(input(), &lead.id, PermissionMode::AcceptEdits)
            .is_err());
        assert_eq!(svc.list().unwrap().len(), count);
        assert_eq!(runtime.0.lock().unwrap().len(), 2);
        assert_eq!(sink.events().len(), events);
    }
}

#[cfg(test)]
mod shared_worktree_tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::model::{AddMode, AddProjectInput, TabKind, TabTarget};
    use crate::sessions::runtime::NoopRuntime;
    use crate::testing::{temp_dir, TestDir, TestRepo};
    use crate::Core;

    struct Fixture {
        core: Core,
        repo: TestRepo,
        _data: TestDir,
        project: Project,
    }

    impl Fixture {
        fn new() -> Self {
            let repo = TestRepo::new();
            let data = temp_dir();
            let core =
                Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                    .unwrap();
            let project = Self::add_project(&core, &repo);
            Self {
                core,
                repo,
                _data: data,
                project,
            }
        }

        fn add_project(core: &Core, repo: &TestRepo) -> Project {
            core.projects
                .add(AddProjectInput {
                    path: repo.path.to_string_lossy().into_owned(),
                    mode: AddMode::Repo,
                })
                .unwrap()
                .remove(0)
        }

        fn input(&self) -> CreateSessionInput {
            CreateSessionInput {
                project_id: self.project.id.clone(),
                ..Default::default()
            }
        }

        fn create(&self) -> Session {
            self.core.sessions.create(self.input()).unwrap()
        }

        fn join_input(input: CreateSessionInput, w: &Worktree) -> CreateSessionInput {
            let mut wire = serde_json::to_value(input).unwrap();
            wire["worktree_id"] = serde_json::json!(w.id);
            serde_json::from_value(wire).unwrap()
        }

        fn join(&self, w: &Worktree) -> Session {
            self.core
                .sessions
                .create(Self::join_input(self.input(), w))
                .unwrap()
        }

        fn worktree_exists(&self, w: &Worktree) -> bool {
            self.core
                .db
                .conn()
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM worktrees WHERE id=?1)",
                    [&w.id],
                    |row| row.get(0),
                )
                .unwrap()
        }

        fn git_worktrees(&self) -> String {
            git::run_git(&self.repo.path, &["worktree", "list", "--porcelain"]).unwrap()
        }

        fn share_in_db(&self, original: &Session, state: &str) {
            self.core.db.conn().execute(
                "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
                 SELECT 'other',project_id,worktree_id,host_id,'Second','otter','codex','chat',?2,created_at,updated_at
                 FROM sessions WHERE id=?1",
                rusqlite::params![original.id, state],
            ).unwrap();
        }
    }

    const REMOTE_REPO: &str = "/fixture/repo";
    const REMOTE_OID: &str = "0123456789abcdef0123456789abcdef01234567";

    struct RemoteTestRuntime;

    impl SessionRuntime for RemoteTestRuntime {
        fn supports_remote_terminal(&self) -> bool {
            true
        }

        fn start(&self, session: &Session) -> Result<()> {
            assert!(session.cwd.starts_with("/fixture/work/ac-wt-"));
            assert_ne!(session.host_id, "local");
            Ok(())
        }

        fn stop(&self, _: &str) -> Result<()> {
            Ok(())
        }

        fn is_running(&self, _: &str) -> bool {
            false
        }
    }

    fn remote_fixture(kind: &str) -> (TestDir, Core, CreateSessionInput) {
        let data = temp_dir();
        let core = Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(RemoteTestRuntime),
        )
        .unwrap();
        let host_id = format!("{kind}:session-fixture");
        {
            let conn = core.db.conn();
            conn.execute(
                "INSERT INTO hosts(id,kind,name,distro,target,work_root,enabled)
                 VALUES (?1,?2,'Session fixture',?3,?4,'/fixture/work',1)",
                rusqlite::params![
                    host_id,
                    kind,
                    (kind == "wsl").then_some("session-fixture"),
                    (kind != "wsl").then_some("session-fixture")
                ],
            )
            .unwrap();
            conn.execute_batch(
                "INSERT INTO projects(id,name,kind,color,created_at) VALUES ('remote-p','Fixture','repo','blue','now');
                 INSERT INTO repos(id,project_id,name,default_branch) VALUES ('remote-r','remote-p','Fixture','main');",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO repo_hosts(repo_id,host_id,repo_path) VALUES ('remote-r',?1,?2)",
                rusqlite::params![host_id, REMOTE_REPO],
            )
            .unwrap();
        }
        let input = CreateSessionInput {
            project_id: "remote-p".into(),
            repo_id: Some("remote-r".into()),
            host_id: Some(host_id),
            mode: SessionMode::Terminal,
            ..Default::default()
        };
        (data, core, input)
    }

    fn capture(stdout: impl Into<String>, code: i32) -> (crate::proc::Captured, i32) {
        (
            crate::proc::Captured {
                stdout: stdout.into(),
                stderr: String::new(),
                success: code == 0,
            },
            code,
        )
    }

    fn preflight_answer() -> (crate::proc::Captured, i32) {
        capture(
            "preflight=1\ngit.found=1\ngit.version=git 2.34\ntmux.found=1\ntmux.version=tmux 3.2\nwork.exists=1\n\
             claude.found=1\nclaude.version=2.1 (Claude Code)\nclaude.auth_exit=0\n\
             codex.found=1\ncodex.version=codex-cli 0.166.0\ncodex.auth_exit=0\n",
            0,
        )
    }

    fn start_answer(
        command: &std::process::Command,
        probe: &str,
        exact_root: bool,
    ) -> (crate::proc::Captured, i32) {
        let contains = |word: &str| {
            command
                .get_args()
                .any(|arg| arg.to_string_lossy().contains(word))
        };
        if contains("work.exists") {
            preflight_answer()
        } else if contains("--show-toplevel") {
            assert_eq!(command.get_args().last().unwrap(), REMOTE_REPO);
            if exact_root {
                capture(probe, 0)
            } else {
                capture("", 98)
            }
        } else if contains("--quiet") {
            capture("", 1)
        } else if contains("--end-of-options") {
            capture(REMOTE_OID, 0)
        } else {
            assert!(["remote", "user.name", "worktree"]
                .into_iter()
                .any(|word| command.get_args().any(|arg| arg == word)));
            capture("", 0)
        }
    }

    #[test]
    fn remote_only_never_defaults_local() {
        use crate::hosts::gate::scripted::with_transport;

        let (data, core, input) = remote_fixture("wsl");
        let reloaded_ids = with_transport(
            |host, command| {
                assert_eq!(host, "wsl:session-fixture");
                assert_eq!(command.get_program(), "wsl.exe");
                let args: Vec<_> = command.get_args().collect();
                assert!(args.starts_with(&[
                    std::ffi::OsStr::new("-d"),
                    std::ffi::OsStr::new("session-fixture")
                ]));
                Some(start_answer(
                    command,
                    &format!("{REMOTE_REPO}\nmain\n{REMOTE_OID}\n"),
                    true,
                ))
            },
            || {
                let mut ids = Vec::new();
                for agent in [AgentKind::Claude, AgentKind::Codex, AgentKind::Blank] {
                    let mut start = CreateSessionInput {
                        agent,
                        host_id: None,
                        base_ref: Some("main".into()),
                        branch: Some(format!("start-{}", ids.len())),
                        ..input.clone()
                    };
                    assert_eq!(
                        core.create_session(start.clone()).unwrap_err().code(),
                        ErrorCode::LocalRepositoryMissing
                    );
                    start.host_id.clone_from(&input.host_id);
                    let session = core.create_session(start.clone()).unwrap();
                    assert_eq!(session.agent, agent);
                    assert_eq!(session.cwd, session.worktree.as_ref().unwrap().path);
                    assert!(session.cwd.starts_with("/fixture/work/ac-wt-"));
                    assert_eq!(Some(&session.host_id), input.host_id.as_ref());
                    start.host_id = Some("local".into());
                    let wrong_host = Fixture::join_input(start, session.worktree.as_ref().unwrap());
                    assert!(core
                        .create_session(wrong_host)
                        .unwrap_err()
                        .to_string()
                        .contains("worktree of another project/repo/host"));
                    ids.push((session.id, session.cwd));
                }
                ids
            },
        );
        core.hosts
            .set_repo_path("remote-r", "wsl:session-fixture", Some("/fixture/moved"))
            .unwrap();
        drop(core);
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        for (id, cwd) in reloaded_ids {
            let session = core.sessions.get(&id).unwrap();
            assert_eq!(session.cwd, cwd);
            let target = core.sessions.remote_terminal(&session).unwrap().unwrap();
            assert_eq!(target.host.id, "wsl:session-fixture");
            assert_eq!(target.repo, REMOTE_REPO);
        }
        with_transport(
            |host, _| {
                assert_eq!(host, "wsl:session-fixture");
                Some(capture("", 255))
            },
            || {
                assert_eq!(
                    core.sessions.branch_plan(&input).unwrap_err().code(),
                    ErrorCode::HostUnreachable
                );
            },
        );
    }

    #[test]
    fn ssh_session_files_reports_ssh_not_wsl() {
        let f = Fixture::new();
        let session = f.create();
        let host = f.core.hosts.add_ssh("session-fixture").unwrap();
        let conn = f.core.db.conn();
        conn.execute(
            "UPDATE sessions SET host_id=?2 WHERE id=?1",
            rusqlite::params![session.id, host.id],
        )
        .unwrap();
        conn.execute(
            "UPDATE worktrees SET remote_repo_path='/fixture/repo' WHERE id=?1",
            [&session.worktree.unwrap().id],
        )
        .unwrap();
        drop(conn);
        assert_eq!(
            f.core.sessions.files_path(&session.id).unwrap_err().code(),
            ErrorCode::SshFilesUnsupported
        );
    }
    #[cfg(windows)]
    #[test]
    fn running_work_counts_remote_terminals_as_kept() {
        let f = Fixture::new();
        let original = f.create();
        let conn = f.core.db.conn();
        conn.execute_batch(
            "INSERT INTO hosts(id,kind,name,distro,target,work_root,enabled) VALUES
            ('wsl:fixture','wsl','WSL fixture','fixture',NULL,'/fixture/work',1),
            ('ssh:fixture','ssh','SSH fixture',NULL,'fixture','/fixture/work',1);",
        )
        .unwrap();
        for (id, host) in [
            ("wsl-terminal", "wsl:fixture"),
            ("ssh-terminal", "ssh:fixture"),
            ("local-terminal", "local"),
        ] {
            conn.execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
                SELECT ?2,project_id,worktree_id,?3,title,creature,agent,'terminal','waiting_input',created_at,updated_at,boot_id FROM sessions WHERE id=?1", rusqlite::params![original.id,id,host]).unwrap();
        }
        drop(conn);
        for id in ["wsl-terminal", "ssh-terminal", "local-terminal"] {
            f.core
                .pty
                .open(
                    id,
                    crate::pty::PtySpec {
                        program: "cmd.exe".into(),
                        args: vec!["/D".into(), "/Q".into()],
                        cwd: f._data.path().to_path_buf(),
                        env: vec![],
                        env_remove: vec![],
                        cols: 80,
                        rows: 24,
                    },
                    crate::pty::PtyHooks::none(),
                )
                .unwrap();
        }
        for keep in [false, true] {
            let mut terminal = f.core.settings.get().unwrap().terminal;
            terminal.keep_terminals_running = keep;
            f.core
                .settings
                .set(crate::model::SettingsPatch {
                    terminal: Some(terminal),
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(f.core.running_work().terminals, 1);
            assert_eq!(f.core.running_work().kept_remote_terminals, 2);
        }
    }
    #[test]
    fn renamed_checkout_blocks_start() {
        use crate::hosts::gate::scripted::with_transport;

        let (_data, core, input) = remote_fixture("ssh");
        with_transport(
            |host, command| {
                assert_eq!(host, "ssh:session-fixture");
                assert_eq!(command.get_program(), "ssh.exe");
                let args = command.get_args().last().unwrap().to_string_lossy();
                Some(if args.contains("work.exists") {
                    preflight_answer()
                } else if args.contains("--show-toplevel") {
                    assert!(args.ends_with("'/fixture/work' '/fixture/repo'"));
                    capture("", 98)
                } else {
                    capture("", 1)
                })
            },
            || {
                for agent in [AgentKind::Claude, AgentKind::Blank] {
                    let start = CreateSessionInput {
                        agent,
                        ..input.clone()
                    };
                    assert_eq!(
                        core.sessions
                            .branch_plan(&start)
                            .expect_err("preview must reject the renamed checkout")
                            .code(),
                        ErrorCode::RemoteRepositoryInvalid
                    );
                    assert_eq!(
                        core.create_session(start).unwrap_err().code(),
                        ErrorCode::RemoteRepositoryInvalid
                    );
                }
                assert!(core.sessions.list().unwrap().is_empty());
            },
        );
        drop(core);
    }

    #[test]
    fn docker_start_requires_the_exact_checkout_root() {
        use crate::hosts::gate::scripted::with_transport;

        for exact_root in [true, false] {
            let (_data, core, input) = remote_fixture("docker");
            let result = with_transport(
                move |host, command| {
                    assert_eq!(host, "docker:session-fixture");
                    assert_eq!(command.get_program(), "docker");
                    Some(start_answer(command, REMOTE_REPO, exact_root))
                },
                || {
                    core.create_session(CreateSessionInput {
                        agent: AgentKind::Blank,
                        base_ref: Some("main".into()),
                        branch: Some("docker-start".into()),
                        ..input
                    })
                },
            );
            if exact_root {
                let session = result.unwrap();
                assert_eq!(session.host_id, "docker:session-fixture");
                assert!(session.cwd.starts_with("/fixture/work/ac-wt-"));
            } else {
                assert_eq!(
                    result.unwrap_err().code(),
                    ErrorCode::RemoteRepositoryInvalid
                );
                assert!(core.sessions.list().unwrap().is_empty());
            }
        }
    }

    #[test]
    fn changed_remote_mapping_rolls_back_worktree_creation() {
        use crate::hosts::gate::scripted::with_transport;

        let (_data, core, input) = remote_fixture("docker");
        let db = core.db.clone();
        let added = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
        let removed = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
        let attempted = added.clone();
        let rolled_back = removed.clone();
        let result = with_transport(
            move |host, command| {
                assert_eq!(host, "docker:session-fixture");
                let worktree = || {
                    command
                        .get_args()
                        .find_map(|arg| {
                            let path = arg.to_str()?;
                            path.starts_with("/fixture/work/ac-wt-")
                                .then(|| path.to_owned())
                        })
                        .unwrap()
                };
                if command.get_args().any(|arg| arg == "add") {
                    *attempted.borrow_mut() = Some(worktree());
                    db.conn().execute("UPDATE repo_hosts SET repo_path='/fixture/moved' WHERE repo_id='remote-r'", []).unwrap();
                } else if command
                    .get_args()
                    .any(|arg| arg.to_string_lossy().contains("printf removed"))
                {
                    assert_eq!(command.get_args().last().unwrap(), REMOTE_REPO);
                    *rolled_back.borrow_mut() = Some(worktree());
                    return Some(capture("removed", 0));
                }
                Some(start_answer(command, REMOTE_REPO, true))
            },
            || {
                core.create_session(CreateSessionInput {
                    agent: AgentKind::Blank,
                    base_ref: Some("main".into()),
                    branch: Some("mapping-race".into()),
                    ..input
                })
            },
        );
        assert_eq!(
            result.unwrap_err().code(),
            ErrorCode::RemoteGitOperationRefused
        );
        assert!(added.borrow().is_some());
        assert_eq!(*added.borrow(), *removed.borrow());
        assert!(core.sessions.list().unwrap().is_empty());
    }

    #[test]
    fn reconnect_refuses_legacy_ssh_label_on_local_worktree() {
        use crate::hosts::gate::scripted::with_transport;

        let f = Fixture::new();
        let original = f.create();
        let host = f.core.hosts.add_ssh("session-fixture").unwrap();
        f.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?2, mode='terminal', state='disconnected' WHERE id=?1",
                rusqlite::params![original.id, host.id],
            )
            .unwrap();
        let session = f.core.sessions.get(&original.id).unwrap();
        assert_eq!(session.cwd, original.cwd);
        with_transport(
            |_, _| panic!("legacy worktree reached the host"),
            || {
                assert!(f.core.terminal.reconnect(&session).is_err());
            },
        );
        assert!(f.core.sessions.remote_terminal(&session).unwrap().is_none());
    }

    #[test]
    fn rootless_worktree_round_trip() {
        let f = Fixture::new();
        let original = f.create();
        let worktree = original.worktree.as_ref().unwrap();
        let folder = f
            .core
            .projects
            .add(AddProjectInput {
                path: f._data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let host = f.core.hosts.add_docker("rootless-fixture").unwrap();
        let remote_cwd = "/srv/worktrees/rootless";
        let config = crate::model::ProjectConfig {
            ledger: Some(crate::model::LedgerConfig {
                path: "attempts.md".into(),
                template: String::new(),
            }),
            ticket_pattern: Some("DEMO-[0-9]+".into()),
            ..Default::default()
        };
        {
            let conn = f.core.db.conn();
            conn.execute(
                "UPDATE projects SET config_json=?2 WHERE id=?1",
                rusqlite::params![f.project.id, serde_json::to_string(&config).unwrap()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path)
                 SELECT 'remote-wt',repo_id,?2,'remote-fixture',base_ref,created_at,'/srv/repo'
                 FROM worktrees WHERE id=?1",
                rusqlite::params![worktree.id, remote_cwd],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
                 SELECT 'rootless-remote',project_id,'remote-wt',?2,title,creature,agent,'terminal','disconnected',created_at,updated_at,'-/old'
                 FROM sessions WHERE id=?1",
                rusqlite::params![original.id, host.id],
            )
            .unwrap();
            conn.execute(
                "UPDATE projects SET root_path=NULL WHERE id IN (?1,?2)",
                rusqlite::params![f.project.id, folder.id],
            )
            .unwrap();
        }
        let project = f.core.projects.get(&f.project.id);
        assert!(project.is_ok(), "rootless project must load: {project:?}");
        assert!(serde_json::to_value(project.unwrap()).unwrap()["root_path"].is_null());
        let joined = f
            .core
            .create_session(Fixture::join_input(
                CreateSessionInput {
                    name: Some("DEMO-42".into()),
                    ..f.input()
                },
                worktree,
            ))
            .unwrap();
        assert_eq!(joined.cwd, original.cwd);
        assert_eq!(joined.ticket.as_deref(), Some("DEMO-42"));
        assert_eq!(f.core.sessions.get(&joined.id).unwrap().cwd, original.cwd);
        let fresh = f.core.create_session(f.input()).unwrap();
        assert_eq!(fresh.cwd, fresh.worktree.unwrap().path);
        assert_ne!(fresh.cwd, original.cwd);
        assert_eq!(
            f.core.sessions.get("rootless-remote").unwrap().cwd,
            remote_cwd
        );
        let recovery = crate::recovery::RecoveryService::new(f.core.db.clone()).with_finder(
            move |_, _, path| {
                assert_eq!(path, remote_cwd);
                Ok(None)
            },
        );
        recovery
            .detect_host_with(
                &host,
                &crate::hosts::boot::BootId::parse_stored("-/new"),
                Some(true),
                &mut |_, _| Some(false),
            )
            .unwrap();
        assert_eq!(recovery.lost_list().unwrap()[0].conversation, Some(false));
        assert_eq!(f.core.ledger.prior(&f.project.id, "DEMO-42").unwrap(), None);
        assert!(f.core.ledger.badges().is_ok());
        let check_missing = |error: CoreError| {
            assert_eq!(
                serde_json::to_value(error.code()).unwrap(),
                "local_project_root_missing"
            );
        };
        check_missing(f.core.projects.dir_list(&f.project.id, "").unwrap_err());
        check_missing(
            f.core
                .create_session(CreateSessionInput {
                    project_id: folder.id,
                    ..Default::default()
                })
                .unwrap_err(),
        );
        f.core
            .settings
            .set(crate::model::SettingsPatch {
                usage: Some(crate::settings_blocks::usage::UsageSettings {
                    claude_enabled: true,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        let usage = f._data.path().join("usage-fixture");
        let transcripts = usage.join("projects").join("fixture");
        std::fs::create_dir_all(&transcripts).unwrap();
        let record = |cwd: &str, input| {
            serde_json::json!({
                "type": "assistant",
                "cwd": cwd,
                "timestamp": crate::ids::now_rfc3339(),
                "message": {"model": "sonnet", "usage": {"input_tokens": input}},
            })
        };
        std::fs::write(
            transcripts.join("usage.jsonl"),
            format!("{}\n{}\n", record(&original.cwd, 7), record(remote_cwd, 90)),
        )
        .unwrap();
        f.core
            .accounts
            .set_primary_for_test(crate::model::Provider::Claude, usage);
        let stats = f.core.usage_stats(None).unwrap();
        assert_eq!(stats.days.iter().map(|day| day.input).sum::<u64>(), 7);

        f.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET worktree_id=NULL WHERE id=?1",
                [&joined.id],
            )
            .unwrap();
        assert!(f.core.sessions.get(&joined.id).is_err());
    }

    #[test]
    fn remote_repo_never_probes_local() {
        let f = Fixture::new();
        let session = f.create();
        let registered_worktrees = f.git_worktrees();
        let repo_id = &f.project.repos[0].id;
        f.core
            .sessions
            .set_state_input(&session.id, StateInput::Slept)
            .unwrap();
        let mut config = f.project.config.clone();
        config.branch_prefix = crate::model::BranchPrefix::GitUsername;
        f.core
            .projects
            .update(
                &f.project.id,
                crate::model::ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();

        f.core
            .db
            .conn()
            .execute("UPDATE repos SET path=NULL WHERE id=?1", [repo_id])
            .unwrap();
        let project = f.core.projects.get(&f.project.id);
        assert!(
            project.is_ok(),
            "remote-only repository must load: {project:?}"
        );
        assert!(serde_json::to_value(&project.unwrap().repos[0]).unwrap()["path"].is_null());

        assert_eq!(
            f.core
                .projects
                .branch_name_preview(Some(&f.project.id))
                .unwrap(),
            "triton",
        );

        let check_missing = |error: CoreError| {
            assert_eq!(
                serde_json::to_value(error.code()).unwrap(),
                "local_repository_missing"
            );
        };
        let explicit_local = CreateSessionInput {
            host_id: Some("local".into()),
            name: Some("remote only".into()),
            ..f.input()
        };
        check_missing(f.core.projects.repo_branches(repo_id).unwrap_err());
        check_missing(f.core.sessions.branch_plan(&explicit_local).unwrap_err());
        let join = Fixture::join_input(explicit_local.clone(), session.worktree.as_ref().unwrap());
        check_missing(f.core.create_session(explicit_local).unwrap_err());
        check_missing(f.core.create_session(join).unwrap_err());
        check_missing(f.core.sessions.delete_preview(&session.id).unwrap_err());
        check_missing(
            f.core
                .sessions
                .preflight_delete(&session.id, true)
                .unwrap_err(),
        );

        let host = f.core.hosts.add_docker("repo-fixture").unwrap();
        f.core
            .hosts
            .update(
                &host.id,
                crate::model::HostPatch {
                    enabled: None,
                    work_root: Some(Some("/work/worktrees".into())),
                },
            )
            .unwrap();
        let remote_preview = CreateSessionInput {
            host_id: Some(host.id.clone()),
            ..f.input()
        };
        assert_eq!(
            f.core
                .sessions
                .branch_plan(&remote_preview)
                .unwrap_err()
                .code(),
            ErrorCode::RemoteRepositoryPathMissing,
        );
        f.core
            .hosts
            .set_repo_path(repo_id, &host.id, Some("/work/repos/example"))
            .unwrap();
        // Even an empty preview validates the mapped checkout on its own host.
        crate::hosts::gate::scripted::with_transport(
            |host, command| {
                assert_eq!(host, "docker:repo-fixture");
                assert!(command
                    .get_args()
                    .any(|arg| arg.to_string_lossy().contains("--show-toplevel")));
                Some(capture("", 0))
            },
            || assert_eq!(f.core.sessions.branch_plan(&remote_preview).unwrap(), None),
        );
        assert_eq!(
            f.core
                .hosts
                .set_repo_path(repo_id, &host.id, None)
                .unwrap_err()
                .code(),
            ErrorCode::LastLocation
        );
        assert_eq!(
            f.core.hosts.remove(&host.id).unwrap_err().code(),
            ErrorCode::HostInUse
        );

        let choices = f.core.placement_suggest(AgentKind::Codex, repo_id).unwrap();
        let local = choices
            .iter()
            .find(|choice| choice.host_id == "local")
            .unwrap();
        assert!(local.blocked.is_some());
        assert!(!local.suggested);
        assert_eq!(local.free_disk_gb, None);

        let cleanup = crate::cleanup::candidates(&f.core).unwrap();
        assert!(cleanup.remove.is_empty());
        assert!(cleanup.kept.iter().any(|kept| {
            kept.session_id == session.id && kept.cause == crate::cleanup::Cause::GitError
        }));
        assert_eq!(f.core.sessions.list().unwrap().len(), 1);
        assert_eq!(f.git_worktrees(), registered_worktrees);
        assert!(Path::new(&session.cwd).is_dir());
    }

    // S-SH-6 (M27-T06c): the model and effort the "+" card chose win over the Settings defaults; with none, the defaults
    // stay. A chosen model brings its own effort (none: the model's default), never the Settings one.
    #[test]
    fn create_input_model_and_effort_win_over_settings() {
        let f = Fixture::new();
        f.core
            .settings
            .set(
                serde_json::from_value(serde_json::json!({"worktree":{
                    "default_model":{"claude":"settings-model"},"default_effort":{"claude":"low"}}}))
                .unwrap(),
            )
            .unwrap();
        let create = |model: Option<&str>, effort: Option<&str>| {
            let mut wire = serde_json::to_value(f.input()).unwrap();
            wire["model"] = serde_json::json!(model);
            wire["effort"] = serde_json::json!(effort);
            f.core
                .sessions
                .create(serde_json::from_value(wire).unwrap())
                .unwrap()
        };
        let choice = |s: &Session| (s.model.clone(), s.effort.clone());
        let chosen = create(Some("card-model"), Some("high"));
        assert_eq!(
            choice(&chosen),
            (Some("card-model".into()), Some("high".into()))
        );
        assert_eq!(
            choice(&f.core.sessions.get(&chosen.id).unwrap()),
            choice(&chosen)
        );
        assert_eq!(
            choice(&create(Some("card-model"), None)),
            (Some("card-model".into()), None)
        );
        assert_eq!(
            choice(&create(None, None)),
            (Some("settings-model".into()), Some("low".into()))
        );
    }

    #[test]
    fn create_in_an_existing_worktree_runs_no_git_worktree_add() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.unwrap();
        let before = f.git_worktrees();
        let joining = f
            .core
            .sessions
            .create(Fixture::join_input(
                CreateSessionInput {
                    agent: AgentKind::Codex,
                    branch: Some(w.branch.clone()),
                    base_ref: Some("ref-that-does-not-exist".into()),
                    ..f.input()
                },
                &w,
            ))
            .expect("joining skips branch and base resolution");
        assert_ne!(joining.id, original.id);
        assert_eq!(joining.cwd, original.cwd);
        assert_eq!(joining.worktree, Some(w));
        assert_eq!(f.git_worktrees(), before);
        let rows: i64 = f
            .core
            .db
            .conn()
            .query_row("SELECT COUNT(*) FROM worktrees", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[test]
    fn deleting_one_of_two_sessions_keeps_the_worktree_folder_and_row() {
        let f = Fixture::new();
        for state in ["working", "sleeping", "done"] {
            let original = f.create();
            let w = original.worktree.as_ref().unwrap();
            f.share_in_db(&original, state);
            let local = Path::new(&w.path).join("keep.txt");
            std::fs::write(&local, state).unwrap();
            assert!(!f
                .core
                .sessions
                .delete(&original.id, true)
                .expect("dirty check is for the last reference"));
            assert_eq!(std::fs::read_to_string(&local).unwrap(), state);
            assert!(f.worktree_exists(w), "lost the {state} worktree row");
            assert_eq!(
                f.core.sessions.get("other").unwrap().worktree.as_ref(),
                Some(w)
            );
            std::fs::remove_file(local).unwrap();
            f.core.sessions.delete("other", true).unwrap();
        }
    }

    #[test]
    fn deleting_the_last_session_of_a_worktree_removes_it() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        f.share_in_db(&original, "sleeping");
        assert!(
            !f.core.sessions.delete(&original.id, true).unwrap(),
            "branch must survive the first delete"
        );
        assert!(Path::new(&w.path).is_dir());
        assert!(f.core.sessions.delete("other", true).unwrap());
        assert!(!Path::new(&w.path).exists());
        assert!(!f.worktree_exists(w));
    }

    #[test]
    fn a_joining_session_never_renames_the_branch() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        let joining = f.join(w);
        f.core
            .sessions
            .rename_from_first_message(&joining.id, "Keep the original branch")
            .unwrap();
        let joining = f.core.sessions.get(&joining.id).unwrap();
        assert_eq!(joining.title, "Keep the original branch");
        assert_eq!(joining.worktree.as_ref(), Some(w));
        assert_eq!(
            git::run_git(Path::new(&w.path), &["branch", "--show-current"])
                .unwrap()
                .trim(),
            w.branch
        );
        let auto_branch: Option<String> = f
            .core
            .db
            .conn()
            .query_row(
                "SELECT auto_branch FROM sessions WHERE id=?1",
                [&joining.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(auto_branch, None);
    }

    #[test]
    fn joining_a_worktree_stops_the_first_session_renaming_the_shared_branch() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        f.join(w);

        f.core
            .sessions
            .rename_from_first_message(&original.id, "Keep the shared branch")
            .unwrap();

        assert_eq!(
            f.core.sessions.get(&original.id).unwrap().title,
            "Keep the shared branch"
        );
        assert_eq!(
            git::run_git(Path::new(&w.path), &["branch", "--show-current"])
                .unwrap()
                .trim(),
            w.branch
        );
    }

    #[test]
    fn joining_during_first_prompt_branch_checks_cancels_the_pending_rename() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        let cwd = Path::new(&w.path);
        let hook = f.repo.dir.path().join("pause-branch-check");
        std::fs::write(
            &hook,
            "#!/bin/sh\n: > rename-check-started\ni=0\nwhile [ \"$i\" -lt 600 ] && [ ! -f rename-check-released ]; do\n  sleep 0.1\n  i=$((i+1))\ndone\nexit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        git::run_git(
            cwd,
            &[
                "config",
                "core.fsmonitor",
                &hook.to_str().unwrap().replace('\\', "/"),
            ],
        )
        .unwrap();

        std::thread::scope(|scope| {
            let prompt = scope.spawn(|| {
                f.core
                    .sessions
                    .rename_from_first_message(&original.id, "Keep the shared branch")
            });
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !cwd.join("rename-check-started").exists() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "branch check did not start"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let joining = f.join(w);
            std::fs::write(cwd.join("rename-check-released"), "").unwrap();
            prompt.join().unwrap().unwrap();

            assert_eq!(
                f.core.sessions.get(&joining.id).unwrap().worktree.as_ref(),
                Some(w)
            );
            assert_eq!(
                git::run_git(cwd, &["branch", "--show-current"])
                    .unwrap()
                    .trim(),
                w.branch
            );
        });
    }

    #[test]
    fn create_here_refuses_a_worktree_of_another_project_or_host() {
        let repo = TestRepo::new();
        let f = Fixture::new();
        let sibling_path = repo.path.with_file_name("sibling");
        std::fs::rename(&repo.path, &sibling_path).unwrap();
        let sibling = f
            .core
            .projects
            .add(AddProjectInput {
                path: sibling_path.to_string_lossy().into_owned(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        for input in [
            CreateSessionInput {
                host_id: Some("other-host".into()),
                ..f.input()
            },
            CreateSessionInput {
                project_id: sibling.id,
                ..f.input()
            },
            CreateSessionInput {
                repo_id: Some(sibling.repos[0].id.clone()),
                ..f.input()
            },
        ] {
            let error = f
                .core
                .sessions
                .create(Fixture::join_input(input, w))
                .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("worktree of another project/repo/host"),
                "{error}"
            );
        }
        assert_eq!(f.core.sessions.list().unwrap().len(), 1);
    }

    #[test]
    fn team_workers_still_get_their_own_worktree() {
        let f = Fixture::new();
        let lead = f
            .core
            .sessions
            .create(CreateSessionInput {
                team: Some(true),
                ..f.input()
            })
            .unwrap();
        let w = lead.worktree.as_ref().unwrap();
        let worker = f
            .core
            .sessions
            .create_worker(f.input(), &lead.id, PermissionMode::Ask)
            .unwrap();
        assert_ne!(worker.worktree.as_ref().unwrap().id, w.id);
        assert_ne!(worker.cwd, lead.cwd);
        assert!(
            f.core
                .sessions
                .create_worker(
                    Fixture::join_input(f.input(), w),
                    &lead.id,
                    PermissionMode::Ask
                )
                .is_err(),
            "a team worker must never join an existing worktree"
        );
    }

    #[test]
    fn create_here_refuses_a_team_worker_worktree() {
        let f = Fixture::new();
        let lead = f
            .core
            .sessions
            .create(CreateSessionInput {
                team: Some(true),
                ..f.input()
            })
            .unwrap();
        let worker = f
            .core
            .sessions
            .create_worker(f.input(), &lead.id, PermissionMode::Ask)
            .unwrap();
        let w = worker.worktree.as_ref().unwrap();

        let error = f
            .core
            .sessions
            .create(Fixture::join_input(f.input(), w))
            .expect_err("a worker's worktree is exclusive");
        assert!(error.to_string().contains("team worker"), "{error}");
        assert_eq!(f.core.sessions.list().unwrap().len(), 2);
    }

    #[test]
    fn both_sessions_have_the_same_workspace_key() {
        let f = Fixture::new();
        let original = f.create();
        let w = original.worktree.as_ref().unwrap();
        let joining = f.join(w);
        let open = |id: &str| {
            crate::tabs::open(
                &f.core.db,
                TabTarget {
                    session_id: id.into(),
                    kind: TabKind::Session,
                    target: None,
                    shell: None,
                },
            )
            .unwrap()
        };
        let first = open(&original.id);
        let second = open(&joining.id);
        assert_eq!(first.key, format!("wt:{}", w.id));
        assert_eq!(first.key, second.key);
        assert_eq!(
            second
                .tabs
                .iter()
                .map(|tab| tab.session_id.as_str())
                .collect::<Vec<_>>(),
            [original.id.as_str(), joining.id.as_str()]
        );
    }

    #[test]
    fn deleting_a_missing_worktree_does_not_prune_another_registration() {
        let f = Fixture::new();
        let missing = f.create();
        let shared = f.create();
        let w = shared.worktree.as_ref().unwrap();
        f.share_in_db(&shared, "sleeping");
        std::fs::rename(&missing.cwd, f.repo.dir.path().join("missing-one")).unwrap();
        std::fs::rename(&shared.cwd, f.repo.dir.path().join("missing-two")).unwrap();
        git::run_git(&f.repo.path, &["config", "gc.worktreePruneExpire", "now"]).unwrap();
        f.core.sessions.delete(&missing.id, false).unwrap();
        assert!(f
            .git_worktrees()
            .contains(&format!("branch refs/heads/{}", w.branch)));
        assert!(f.worktree_exists(w));
    }
}
