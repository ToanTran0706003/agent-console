//! The team service (S-TEAM-5..8, -10, -13): one loopback MCP endpoint per app, one token per team lead, the user's
//! confirmation of every worker the lead asks for, and the queue that holds workers back while a limit is reached.
//!
//! Security rules this file keeps (M10-T14 review focus):
//! - the lead id of a call comes ONLY from its token (`Handler` gets it from `Tokens::resolve`), never from a request;
//! - a worker is never in Bypass, and a lead's tokens are revoked BEFORE its team directory is removed;
//! - the token reaches the agent through its owner-only files and the child's own environment, never `std::env`;
//! - a request that times out, is denied, or whose lead ended is DENIED, never allowed;
//! - what one lead can make the app hold is capped: calls waiting, workers queued, calls remembered; after the user
//!   denies a request the lead is not asked about again for a while;
//! - the title and task the user reads are the ones the worker gets, without control or bidi-override characters;
//! - a lead sees and addresses only its own workers, and what it reads of a worker (its words, its error) loses the same
//!   characters before it reaches the lead (`wait`), as what it sends does before it reaches the worker (S-TEAM-5);
//! - a team whose token budget is used up starts nothing and keeps its workers asleep until the budget is raised
//!   (S-TEAM-11);
//! - tokens, task text and request bodies are never logged.
//!
//! Lock order: `ChatRuntime` holds an agent's `state` lock while it reports that agent's exit (`lead_exited`), so no
//! method here may call into the runtimes (`is_running`, `send`, `sleep`, ...) while holding `State`.
//! Hook lifecycle calls also run without `State`: `hook_state` precedes each request's answer mutex;
//! a held HTTP handler waits only on that request's condvar, with neither service nor hook-state lock held.
pub mod hooks;
pub mod http;
pub mod launch;
pub mod mcp;
pub mod wait;

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::task::JoinHandle;
use ts_rs::TS;

use crate::admit::{self, Admission, Load, QueueReason};
use crate::agents::event::AgentEvent;
use crate::error::ErrorCode;
use crate::events::{CoreEvent, EventSink};
use crate::git::worktree;
use crate::ids::new_id;
use crate::model::{
    AgentKind, CreateSessionInput, Project, Provider, Repo, SendOutcome, Session, SessionMode,
    SessionState, Settings, SettingsPatch, TeamRole,
};
use crate::projects::ProjectService;
use crate::sessions::hooks::lifecycle::{is_user_stopped, mark_user_stopped};
use crate::sessions::runtime::SessionRuntime;
use crate::sessions::runtime_chat::{ChatRuntime, Delivery};
use crate::sessions::state::StateInput;
use crate::sessions::SessionService;
use crate::settings::SettingsService;
use crate::{CoreError, Result};

use http::{Handler, HttpReply, LoopbackServer, Route, Tokens};
use launch::TeamEndpoint;
use mcp::{CreateWorkerArgs, TeamOps};

/// How long a spawn request waits for the user (S-TEAM-7), then it is denied.
const CONFIRM_WAIT: Duration = Duration::from_secs(10 * 60);
/// A call repeated for the same worker within this time gets the first call's answer, not a second worker.
const RETRY_WINDOW: Duration = Duration::from_secs(10 * 60);
/// How often the queue is looked at while the app runs.
const TICK_EVERY: Duration = Duration::from_secs(5);
/// What a retried call waits beyond the first call's own wait before it gives up.
const ATTACH_GRACE: Duration = Duration::from_secs(60);
/// The tool error of every refusal to start a worker the lead asked for.
const DENIED: &str = "denied by the user";
/// After the user denies a request, the lead's new requests are denied for this long without asking again.
const DENY_COOLDOWN: Duration = Duration::from_secs(30);
/// Calls of one lead that may wait at the same time, for the user or for the call they repeat.
const MAX_WAITING: u32 = 8;
/// Workers of one lead that may wait in the queue.
const MAX_QUEUED: usize = 32;
/// Calls of one lead kept to recognise a repeated call.
const MAX_ATTEMPTS: usize = 64;
/// The notice key (UI text) a lead's start is refused with when its project already defines a server whose tools would
/// start like the team's (`mcp__ac_team`).
const MCP_NAME_TAKEN: &str = "notice.team_mcp_name_taken";
/// The notice key (UI text) a lead's start is refused with when its project's `.mcp.json` is there but cannot be
/// checked: it is not a regular file, cannot be opened or read, is too big, or is not JSON.
const MCP_UNREADABLE: &str = "notice.team_mcp_unreadable";
/// The tool error of a request for a worker that could not even wait: the lead's queue is full.
const QUEUE_FULL: &str = "team queue is full";
/// The notice key (UI text) a lead is told that a queued worker could not start; the handle follows after a `|`.
const WORKER_START_FAILED: &str = "notice.team_worker_start_failed";
/// The largest `.mcp.json` that is read. A bigger one cannot be checked.
const MCP_JSON_MAX: u64 = 1 << 20;
/// A worker that finished its turn and has nothing waiting ends its process after this long idle (S-TEAM-9).
const IDLE_SLEEP: Duration = Duration::from_secs(60);
/// The tool error of a request for a worker while the team's token budget is used up (S-TEAM-11).
const PAUSED: &str = "team paused: budget reached";
/// What a worker is told when its user lets it go on where it stopped (S-TEAM-11).
const CONTINUE: &str = "Continue the task where you stopped.";
/// The tool error of a worker that was admitted before the team was stopped (or its lead's agent ended): it never starts.
const STOPPED: &str = "the team was stopped";
const RUNTIME_GONE: &str = "worker_runtime_vanished";
pub(crate) const USER_STOPPED: &str = "worker_stopped_by_user";
/// `team_wait` calls of one lead that may block at the same time. A call holds a thread of the app until its wait ends,
/// whether its client is still there or not.
const MAX_WAIT_CALLS: u32 = 4;
/// The tool error of a `team_wait` call past that number.
const TOO_MANY_WAITS: &str = "too many team_wait calls at once";
const ROSTER_NOT_CURRENT: &str = "team roster is not current";
/// Messages that may wait for one worker's next turn: a lead cannot make the app hold more.
const MAX_MESSAGES: usize = 20;
/// The notice key (UI text) the lead is told once its team used 80% of the token budget (S-TEAM-11).
const BUDGET_80: &str = "notice.team_budget_80";
/// The notice key (UI text) the lead is told once its team used the whole token budget and was paused (S-TEAM-11).
const BUDGET_PAUSED: &str = "notice.team_budget_paused";
/// The most transcript rows read at once while the tokens of a session are counted.
const COUNT_PAGE: u32 = 500;

/// How long the team service waits for things; what the tests shorten.
#[derive(Clone, Copy)]
struct Timing {
    /// The most one `team_wait` blocks, whatever the lead asks for.
    wait_cap: Duration,
    idle_sleep: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            wait_cap: wait::WAIT_CAP,
            idle_sleep: IDLE_SLEEP,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QueuedWorker {
    pub queue_id: String,
    pub lead_id: String,
    pub handle: String,
    pub title: String,
    pub agent: AgentKind,
    pub edit: bool,
    pub position: u32,
    pub reason: QueueReason,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SpawnRequest {
    pub request_id: String,
    pub lead_id: String,
    pub title: String,
    pub agent: AgentKind,
    pub edit: bool,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum RosterState {
    Current,
    Incomplete,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TeamView {
    pub lead_id: String,
    pub roster_state: RosterState,
    pub queued: Vec<QueuedWorker>,
    pub spawn_requests: Vec<SpawnRequest>,
    pub running: u32,
    pub per_session_limit: u32,
    #[ts(type = "number")]
    pub tokens_used: u64,
    #[ts(type = "number")]
    pub token_budget: u64,
    pub budget_custom: bool,
    pub paused: bool,
}

/// A worker that was admitted to the queue: everything needed to start it later, task included.
#[derive(Clone, Serialize, Deserialize)]
struct Queued {
    /// Recovery resumes this existing session instead of creating another worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restore_session: Option<String>,
    #[serde(default)]
    resume_only: bool,
    queue_id: String,
    lead_id: String,
    n: u32,
    title: String,
    agent: AgentKind,
    edit: bool,
    task: String,
    reason: QueueReason,
    /// Picked by a tick and being started: no other tick may pick it again.
    starting: bool,
    /// The lead's generation when the call that asked for this worker began: a team stopped since does not start it.
    generation: u64,
    /// The user asked for it (a retry), not the lead: the lead's agent need not run, and the worker is never queued.
    user: bool,
}

impl Queued {
    fn handle(&self) -> String {
        format!("w{}", self.n)
    }

    fn view(&self, position: usize) -> QueuedWorker {
        QueuedWorker {
            queue_id: self.queue_id.clone(),
            lead_id: self.lead_id.clone(),
            handle: self.handle(),
            title: self.title.clone(),
            agent: self.agent,
            edit: self.edit,
            position: position as u32,
            reason: self.reason,
        }
    }
}

/// One `create_worker` call, kept so that a call repeated by the client (its tool timed out, the model asked again)
/// is answered with the first call's worker instead of starting a second one.
struct Attempt {
    id: u64,
    lead_id: String,
    title: String,
    agent: AgentKind,
    edit: bool,
    task: String,
    /// `None` while the call is in flight; then the handle it ended with, or the text of its error.
    outcome: Option<std::result::Result<String, String>>,
    ended: Option<Instant>,
}

#[derive(Default)]
struct Team {
    /// `w<n>` to the worker's session, for this run. After a restart the title `<creature>-w<n>` names it.
    workers: HashMap<String, String>,
    /// `w<n>` to the title the lead gave the worker, for this run. After a restart the session's title stands for it.
    titles: HashMap<String, String>,
    /// Numbers handed out in this run, started or still queued: never given twice.
    numbers: HashSet<u32>,
}

/// What `team_wait` last told a lead about one worker.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Told {
    /// The word it used: `done`, `error`, `needs_you` or `stopped`.
    word: &'static str,
    /// The newest turn or error in the worker's transcript then: a newer one is news.
    news: i64,
    /// The displayed open request and whether it is a permission.
    request: Option<(String, bool)>,
    /// The newest row of the worker's transcript then: while it is the same, nothing changed, and nothing is read.
    seq: i64,
}

enum WorkerReport {
    Gone,
    Pending,
    Ready(Value),
}

struct WaitSettle {
    deadline: Instant,
    next: Option<Instant>,
    completions: HashMap<String, (i64, Instant)>,
}

impl WaitSettle {
    fn pending(&mut self, id: &str, seq: i64) -> bool {
        let now = Instant::now();
        if now >= self.deadline {
            return false;
        }
        let completion = self
            .completions
            .entry(id.into())
            .or_insert((seq, now + wait::SETTLE));
        if completion.0 != seq {
            *completion = (seq, now + wait::SETTLE);
        }
        if now >= completion.1 {
            return false;
        }
        let until = self.deadline.min(completion.1);
        self.next = Some(self.next.map_or(until, |next| next.min(until)));
        true
    }
}

/// What the service remembers about one lead's team across the runs of its agents.
#[derive(Default)]
struct Ledger {
    /// Taken from `State::epoch` whenever the team is stopped or its lead's agent ends or is replaced: a worker that was
    /// admitted under an earlier one does not start.
    generation: u64,
    /// What `team_wait` told this lead about each of its workers, by session.
    reported: HashMap<String, Told>,
}

/// What a lead was told about its team's token budget, and what the UI was last shown.
#[derive(Default)]
struct Budget {
    /// The `budget_level` the lead last heard of: it hears each step once, and again after the budget was raised.
    told: u8,
    /// The effective budget and usage the UI was last shown.
    shown: (u64, u64),
}

/// How far a team is into its token budget (S-TEAM-11): 0 below 80%, 1 from 80%, 2 from 100% (the team is paused).
/// A budget of 0 is off.
fn budget_level(used: u64, budget: u64) -> u8 {
    if budget == 0 {
        0
    } else if used >= budget {
        2
    } else if u128::from(used) * 5 >= u128::from(budget) * 4 {
        1
    } else {
        0
    }
}

/// One worker of a lead as the lead sees it, started or still waiting in the queue.
struct Member {
    /// The number in `handle`: workers are listed by it.
    n: u32,
    handle: String,
    title: String,
    agent: AgentKind,
    place: Place,
}

enum Place {
    /// Waiting in the app-wide queue: its place there, counted from 1.
    Queued(usize),
    Started(Box<Session>),
}

impl Member {
    /// The word `team_wait` and `team_status` use for the worker's state.
    fn word(&self) -> &'static str {
        match &self.place {
            Place::Queued(_) => "queued",
            Place::Started(session) => wait::lead_state(session.state),
        }
    }
}

struct Roster {
    state: RosterState,
    members: Vec<Member>,
    worker_ids: Vec<String>,
}
impl Roster {
    fn require_current(&self) -> Result<()> {
        match self.state {
            RosterState::Current => Ok(()),
            _ => Err(CoreError::Conflict(ROSTER_NOT_CURRENT.into())),
        }
    }
}

#[derive(Default)]
struct State {
    /// Leads whose agent runs with a token.
    live: HashSet<String>,
    teams: HashMap<String, Team>,
    /// Spawn requests waiting for the user, oldest first. A request that leaves this list without an answer is denied.
    requests: Vec<SpawnRequest>,
    answers: HashMap<String, bool>,
    /// Workers held back by a limit, oldest first, across all leads.
    queue: Vec<Queued>,
    /// Workers admitted and being created, per lead: they count against the limits before they run.
    starting: HashMap<String, u32>,
    /// Calls waiting for the user or for the call they repeat, per lead: a lead has only so many places.
    waiting: HashMap<String, u32>,
    /// `team_wait` calls that block right now, per lead.
    calls: HashMap<String, u32>,
    /// Until when the user's last "no" to a lead holds: its new requests are denied without a question.
    cooldown: HashMap<String, Instant>,
    attempts: Vec<Attempt>,
    next_attempt: u64,
    /// Tokens counted so far, for each session of a lead or of its workers.
    counted: HashMap<String, crate::db::sessions::TokenCount>,
    /// What each lead heard of its budget.
    budgets: HashMap<String, Budget>,
    /// Workers that have a session and were not handed their task yet: they are not done, whatever their state says.
    delivering: HashSet<String>,
    /// Workers that finished their turn and wait for the idle time to pass: the `updated_at` of their session when they
    /// were first seen so, and when. A change of the session starts the time again.
    idle: HashMap<String, (String, Instant)>,
    /// What each lead's team remembers across the runs of its agents.
    ledgers: HashMap<String, Ledger>,
    /// Counts the generations handed out, so that none is given twice.
    epoch: u64,
    /// Workers a retry is working on right now: a tile clicked twice does not make two replacements.
    retrying: HashSet<String>,
    last_roster_running: HashMap<String, u32>,
}

impl State {
    fn ledger(&mut self, lead_id: &str) -> &mut Ledger {
        self.ledgers.entry(lead_id.to_owned()).or_default()
    }

    /// The lead's current generation: what began under another one is not wanted any more.
    fn generation(&self, lead_id: &str) -> u64 {
        self.ledgers.get(lead_id).map_or(0, |l| l.generation)
    }

    /// Starts a new generation for the lead's team.
    fn bump(&mut self, lead_id: &str) {
        self.epoch += 1;
        let epoch = self.epoch;
        self.ledger(lead_id).generation = epoch;
    }

    /// Lets go of what is remembered about sessions that are gone: their token counts, their idle time, what the lead
    /// was told of them, and the team, budget and ledger of a lead that is deleted. A lead whose agent runs is never
    /// let go of.
    fn forget_gone(&mut self, existing: &HashSet<String>) {
        self.counted.retain(|id, _| existing.contains(id));
        self.idle.retain(|id, _| existing.contains(id));
        let live = &self.live;
        let wanted = |lead_id: &String| existing.contains(lead_id) || live.contains(lead_id);
        self.ledgers.retain(|lead_id, _| wanted(lead_id));
        self.budgets.retain(|lead_id, _| wanted(lead_id));
        self.teams.retain(|lead_id, _| wanted(lead_id));
        self.last_roster_running
            .retain(|lead_id, _| wanted(lead_id));
        for ledger in self.ledgers.values_mut() {
            ledger.reported.retain(|id, _| existing.contains(id));
        }
    }

    /// What a call answers for a worker it already started or queued, as of now.
    fn reply_for(&self, lead_id: &str, handle: &str) -> Value {
        match self
            .queue
            .iter()
            .position(|q| q.lead_id == lead_id && q.handle() == handle)
        {
            Some(at) => json!({"worker": handle, "status": "queued", "position": at + 1}),
            None => json!({"worker": handle, "status": "started"}),
        }
    }

    /// Whether the lead has this worker: queued, or started in this run.
    fn knows(&self, lead_id: &str, handle: &str) -> bool {
        self.queue
            .iter()
            .any(|q| q.lead_id == lead_id && q.handle() == handle)
            || self
                .teams
                .get(lead_id)
                .is_some_and(|team| team.workers.contains_key(handle))
    }

    /// The worker was stopped on purpose: asking for the same job again is a new job.
    fn forget_attempts(&mut self, lead_id: &str, handle: &str) {
        self.attempts.retain(|t| {
            !(t.lead_id == lead_id && matches!(&t.outcome, Some(Ok(h)) if h == handle))
        });
    }

    /// The lead's agent is gone, or another agent took its place: what it waits for leaves the list without an answer,
    /// which denies it, and what it had queued is dropped. The user's last "no" was to that agent, and so was what
    /// `team_wait` told: the next agent is told again. A worker admitted for that agent does not start. What the lead
    /// heard of its budget stays: the pause is still on, and a worker its user woke is not put to sleep again.
    fn clear_lead(&mut self, lead_id: &str) {
        self.requests.retain(|r| r.lead_id != lead_id);
        self.queue.retain(|q| q.lead_id != lead_id);
        self.cooldown.remove(lead_id);
        self.bump(lead_id);
        self.ledger(lead_id).reported.clear();
    }

    /// How many workers of the lead wait in the queue.
    fn queued_of(&self, lead_id: &str) -> usize {
        self.queue.iter().filter(|q| q.lead_id == lead_id).count()
    }

    fn counts(&mut self, count: Count) -> &mut HashMap<String, u32> {
        match count {
            Count::Starting => &mut self.starting,
            Count::Waiting => &mut self.waiting,
            Count::Calls => &mut self.calls,
        }
    }
}

#[derive(Clone, Copy)]
enum Count {
    Starting,
    Waiting,
    Calls,
}

enum Begin {
    /// The same call finished a moment ago: its worker.
    Reuse(Value),
    /// The same call is in flight: wait for it.
    Attach(u64),
    Own(u64),
}

enum Verdict<'a> {
    Start(Held<'a>),
    Queued(usize),
}

/// One of a lead's places, taken for something that goes on (a worker being created, a call waiting) and given back
/// when dropped, whatever happens. Never create or drop one while `State` is locked.
struct Held<'a> {
    team: &'a TeamService,
    lead_id: String,
    count: Count,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut state = self.team.lock();
        let counts = state.counts(self.count);
        if let Some(held) = counts.get_mut(&self.lead_id) {
            *held -= 1;
            if *held == 0 {
                counts.remove(&self.lead_id);
            }
        }
    }
}

/// A worker a retry is working on, until dropped. Never create or drop one while `State` is locked.
struct Retrying<'a> {
    team: &'a TeamService,
    id: &'a str,
}

impl Drop for Retrying<'_> {
    fn drop(&mut self) {
        self.team.lock().retrying.remove(self.id);
    }
}

/// What came of linking a claimed task to the worker created for it.
enum Link {
    Linked,
    /// The worker was stopped by its user in the meantime (the stop mark): the task is cancelled.
    UserStopped,
    /// The claim is gone (a discard or another cancel took the row back): nobody stopped the worker.
    Revoked,
}

type Picked<'a> = (
    Queued,
    Held<'a>,
    Claim<'a>,
    Vec<crate::hosts::maintenance::OperationPermit>,
);
type PendingRow = (String, String, Option<String>, String, Option<String>);

struct Claim<'a> {
    team: &'a TeamService,
    id: String,
    owner: String,
    done: bool,
    handoff_only: bool,
}

impl Claim<'_> {
    fn owns(&self) -> bool {
        self.team
            .sessions
            .db
            .conn()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM team_pending WHERE id=?1 AND owner=?2)",
                rusqlite::params![self.id, self.owner],
                |r| r.get(0),
            )
            .unwrap_or(false)
    }
    fn link(&self, worker_id: &str) -> Result<Link> {
        let mut conn = self.team.sessions.db.conn();
        let tx = conn.transaction()?;
        let linked = if is_user_stopped(&tx, worker_id)? {
            tx.execute(
                "DELETE FROM team_pending WHERE id=?1 AND owner=?2",
                rusqlite::params![self.id, self.owner],
            )?;
            Link::UserStopped
        } else if tx.execute(
            "UPDATE team_pending SET worker_id=?3 WHERE id=?1 AND owner=?2",
            rusqlite::params![self.id, self.owner, worker_id],
        )? != 0
        {
            Link::Linked
        } else {
            Link::Revoked
        };
        tx.commit()?;
        Ok(linked)
    }

    /// Takes the hand-off mark back: the agent took no byte of the task, so the next claim may hand it off again. A task
    /// the user discarded while it was going out (`pending_discard`) is deleted now instead.
    fn unmark_handoff(&self) {
        let result = (|| -> rusqlite::Result<()> {
            let conn = self.team.sessions.db.conn();
            // By id and mark, not owner: the claim may have been released meanwhile (the tracker went), and a marked row
            // is never claimed again, so only this hand-off can have marked it.
            conn.execute("DELETE FROM team_pending WHERE id=?1 AND COALESCE(json_extract(payload,'$.handoff_started'),0)<>0 AND json_extract(payload,'$.discarded') IS NOT NULL", [&self.id])?;
            conn.execute("UPDATE team_pending SET payload=json_remove(payload,'$.handoff_started') WHERE id=?1 AND COALESCE(json_extract(payload,'$.handoff_started'),0)<>0", [&self.id])?;
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(code = ?error.sqlite_error_code(), "cannot take back the hand-off mark");
        }
    }

    fn mark_handoff(&self, worker_id: &str) -> Result<bool> {
        Ok(self.team.sessions.db.conn().execute("UPDATE team_pending SET worker_id=?3,payload=json_set(payload,'$.handoff_started',json('true')) WHERE id=?1 AND owner=?2 AND COALESCE(json_extract(payload,'$.handoff_started'),0)=0", rusqlite::params![self.id,self.owner,worker_id])? != 0)
    }

    fn finish(mut self) {
        let result = (|| -> rusqlite::Result<()> {
            let conn = self.team.sessions.db.conn();
            conn.execute("UPDATE team_pending SET payload=json_set(payload,'$.delivery_completed',json('true')) WHERE id=?1 AND owner=?2", rusqlite::params![self.id,self.owner])?;
            conn.execute(
                "DELETE FROM team_pending WHERE id=?1 AND owner=?2",
                rusqlite::params![self.id, self.owner],
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(code = ?error.sqlite_error_code(), "cannot acknowledge team worker");
        }
        self.done = true;
    }

    fn cancel(mut self) -> Result<()> {
        self.team.sessions.db.conn().execute(
            "DELETE FROM team_pending WHERE id=?1 AND owner=?2",
            rusqlite::params![self.id, self.owner],
        )?;
        self.done = true;
        Ok(())
    }

    fn keep(mut self) {
        self.done = true;
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if !self.done {
            if let Err(error) = self.team.sessions.db.conn().execute(
                "UPDATE team_pending SET owner=NULL,claimed_at=NULL WHERE id=?1 AND owner=?2",
                rusqlite::params![self.id, self.owner],
            ) {
                tracing::warn!(code = ?error.sqlite_error_code(), "cannot release team worker claim");
            }
        }
    }
}

enum MemberFail {
    Start(CoreError),
    Notice(CoreError),
}
impl From<MemberFail> for CoreError {
    fn from(fail: MemberFail) -> Self {
        match fail {
            MemberFail::Start(e) | MemberFail::Notice(e) => e,
        }
    }
}

/// What a team lead is started with besides what every chat agent gets: command-line arguments, and environment
/// pairs for the child process only.
pub type LeadLaunch = (Vec<String>, Vec<(String, String)>);

pub struct TeamService {
    run_id: String,
    restore_gate: Mutex<()>,
    // Orders the periodic budget check and edits, including the transition that sleeps workers.
    budget_gate: Mutex<()>,
    // Orders budget writes with runtime starts. Budget edits release this before sleeping workers.
    budget_start_gate: Mutex<()>,
    terminal: OnceLock<Weak<crate::sessions::terminal::TerminalRuntime>>,
    /// The latest reading of this computer, set when the monitor starts (S-OPS-10).
    local_snapshot: OnceLock<LocalSnapshot>,
    terminal_sessions: Mutex<HashSet<String>>,
    data_dir: PathBuf,
    sessions: Arc<SessionService>,
    chat: Arc<ChatRuntime>,
    projects: Arc<ProjectService>,
    settings: Arc<SettingsService>,
    sink: Arc<dyn EventSink>,
    rt: tokio::runtime::Handle,
    tokens: Arc<Tokens>,
    hook_state: hooks::HookState,
    /// Started by the first team lead or local Claude terminal.
    server: Mutex<Option<LoopbackServer>>,
    ticker: Mutex<Option<JoinHandle<()>>>,
    state: Mutex<State>,
    /// Signalled when a spawn request is answered or withdrawn, or a call ends.
    changed: Condvar,
    // One signal for roster changes and shutdown. Rechecks fetch only the lead's workers.
    worker_changed: Arc<wait::TeamSignal>,
    /// Held while the limits are checked and the slot is taken, so that two callers cannot both take the last one.
    admit_gate: Mutex<()>,
    confirm_wait: Mutex<Duration>,
    tick_every: Mutex<Duration>,
    deny_cooldown: Mutex<Duration>,
    timing: Mutex<Timing>,
    stopped: AtomicBool,
    weak_self: Weak<TeamService>,
    /// Testing seam: runs right before a worker's agent would be started.
    #[cfg(any(test, feature = "testing"))]
    before_spawn: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    #[cfg(any(test, feature = "testing"))]
    #[allow(clippy::type_complexity)]
    test_point: Mutex<Option<Arc<dyn Fn(&str, &str) + Send + Sync>>>,
    #[cfg(test)]
    before_pending_write: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    #[cfg(test)]
    release_retries: Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl TeamService {
    /// Includes persisted pending workers, even before their lead is listening again.
    pub(crate) fn queued_leads(&self) -> Result<Vec<String>> {
        let mut leads = {
            let db = self.sessions.db.conn();
            let mut statement =
                db.prepare("SELECT DISTINCT lead_id FROM team_pending WHERE kind='worker'")?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };
        leads.extend(
            self.state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .queue
                .iter()
                .map(|q| q.lead_id.clone()),
        );
        leads.sort();
        leads.dedup();
        Ok(leads)
    }
    fn claim(&self, queue_id: &str) -> Result<Option<Claim<'_>>> {
        use rusqlite::OptionalExtension;
        let owner = format!("{}/{}", self.run_id, new_id());
        let row = self.sessions.db.conn().query_row("UPDATE team_pending SET owner=?2,claimed_at=?3 WHERE id=?1 AND kind='worker' AND owner IS NULL AND COALESCE(json_extract(payload,'$.handoff_started'),0)=0 AND (worker_id IS NULL OR NOT EXISTS(SELECT 1 FROM settings WHERE key='team.stopped:'||team_pending.worker_id)) RETURNING worker_id,payload", rusqlite::params![queue_id,owner,crate::ids::now_rfc3339()], |r| Ok((r.get::<_,Option<String>>(0)?,r.get::<_,String>(1)?))).optional()?;
        Ok(row.map(|_| Claim {
            team: self,
            id: queue_id.into(),
            owner,
            done: false,
            handoff_only: false,
        }))
    }

    fn claim_new(&self, job: &Queued) -> Result<Claim<'_>> {
        let owner = format!("{}/{}", self.run_id, new_id());
        self.sessions.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at,owner,claimed_at) VALUES (?1,?2,'worker',(SELECT COALESCE(MAX(ord),-1)+1 FROM team_pending WHERE kind='worker'),?3,?4,?5,?4)", rusqlite::params![job.queue_id,job.lead_id,serde_json::to_string(job).expect("job serializes"),crate::ids::now_rfc3339(),owner])?;
        Ok(Claim {
            team: self,
            id: job.queue_id.clone(),
            owner,
            done: false,
            handoff_only: false,
        })
    }

    fn reclaim_stale(&self, lead_id: &str) -> Result<usize> {
        Ok(self.sessions.db.conn().execute("UPDATE team_pending SET owner=NULL,claimed_at=NULL WHERE lead_id=?1 AND owner IS NOT NULL AND substr(owner,1,length(?2))<>?2", rusqlite::params![lead_id,format!("{}/",self.run_id)])?)
    }
    fn point(&self, phase: &str, id: &str) {
        #[cfg(any(test, feature = "testing"))]
        {
            let hook = self.test_point.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook(phase, id);
            }
        }
        let _ = (phase, id);
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_test_point(&self, hook: impl Fn(&str, &str) + Send + Sync + 'static) {
        *self.test_point.lock().unwrap() = Some(Arc::new(hook));
    }

    pub(crate) fn stop_session(&self, lead_id: &str, id: &str) -> Result<()> {
        self.emit_lost_changed(self.stop_session_rows(lead_id, id)?);
        Ok(())
    }

    fn stop_session_rows(&self, lead_id: &str, id: &str) -> Result<bool> {
        if self.chat.clear_idle_sleep(id) {
            self.worker_changed.bump();
        }
        self.chat.sleep_then(id, || {
            let mut state = self.lock();
            let mut conn = self.sessions.db.conn();
            let tx = conn.transaction()?;
            let ids: Vec<String> = {
                let mut stmt = tx.prepare("SELECT id FROM team_pending WHERE lead_id=?1 AND kind='worker' AND (worker_id=?2 OR json_extract(payload,'$.restore_session')=?2)")?;
                let ids = stmt.query_map(rusqlite::params![lead_id,id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                ids
            };
            for queue_id in &ids {
                tx.execute("DELETE FROM team_pending WHERE id=?1", [queue_id])?;
            }
            let changed = clear_worker_lost(&tx, id)?;
            tx.execute("DELETE FROM settings WHERE key='team.cut:' || ?1", [id])?;
            mark_user_stopped(&tx, id)?;
            tx.commit()?;
            let before = state.queue.len();
            state.queue.retain(|q| !ids.contains(&q.queue_id));
            if state.queue.len() != before {
                self.worker_changed.bump();
            }
            Ok(changed)
        })
    }

    pub(crate) fn restore(&self, lead_id: &str) -> Result<crate::recovery::TeamRestoreReport> {
        self.restore_with_lost(
            lead_id,
            &|session, lost_changed| self.restore_start(session, lost_changed),
            &|worker, id| self.chat.restore_queue_send_now(worker, id).map(|_| ()),
        )
    }

    fn restore_start(&self, session: &Session, lost_changed: &mut bool) -> Result<()> {
        if session.host_id != "local" {
            return Err(CoreError::Invalid("remote_team_not_supported".into()));
        }
        match session.mode {
            SessionMode::Chat => self
                .chat
                .wake_for_team(&session.id, lost_changed)
                .map(|_| ()),
            SessionMode::Terminal => {
                if is_user_stopped(&self.sessions.db.conn(), &session.id)? {
                    return Err(CoreError::Conflict(USER_STOPPED.into()));
                }
                self.terminal()?
                    .start_for_team_restore(session, lost_changed)
            }
        }
    }

    fn restore_running(&self, session: &Session) -> bool {
        match session.mode {
            SessionMode::Chat => self.chat.is_running(&session.id),
            SessionMode::Terminal => self
                .terminal()
                .is_ok_and(|terminal| terminal.is_running(&session.id)),
        }
    }

    fn lost_identity(&self, id: &str) -> Result<Option<(String, Option<String>)>> {
        use rusqlite::OptionalExtension;
        Ok(self.sessions.db.conn().query_row(
            "SELECT lost_reason,lost_boot_id FROM sessions WHERE id=?1 AND lost_reason IS NOT NULL",
            [id], |r| Ok((r.get(0)?,r.get(1)?)),
        ).optional()?)
    }

    fn restored_member(
        &self,
        session: &Session,
        lost: &Option<(String, Option<String>)>,
    ) -> Result<bool> {
        // Resolve the handle before taking SQLite: other team paths take State before the database.
        let news = match &session.team {
            Some(TeamRole::Worker { lead_id }) => Some((
                lead_id.clone(),
                self.handle_of(&self.sessions.get(lead_id)?, session),
            )),
            Some(TeamRole::Lead) => Some((session.id.clone(), Some("lead".into()))),
            None => None,
        };
        let mut conn = self.sessions.db.conn();
        let tx = conn.transaction()?;
        let changed = if let Some((reason, boot)) = lost {
            // The launch hooks also clear Lost. Never clear a newer loss registered during launch.
            tx.execute(
                "UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id=?1 AND lost_reason IS ?2 AND lost_boot_id IS ?3",
                rusqlite::params![session.id,reason,boot],
            )?
        } else {
            0
        };
        use rusqlite::OptionalExtension;
        let cut: Option<String> = tx
            .query_row(
                "SELECT json_extract(value_json,'$') FROM settings WHERE key='team.cut:' || ?1",
                [&session.id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(cut) = cut else {
            tx.commit()?;
            return Ok(changed != 0);
        };
        let current = crate::db::sessions::get(&tx, &session.id)?;
        let last_seq: i64 = tx.query_row(
            "SELECT last_seq FROM sessions WHERE id=?1",
            [&session.id],
            |r| r.get(0),
        )?;
        let item = crate::model::TranscriptItem {
            seq: last_seq + 1,
            at: crate::ids::now_rfc3339(),
            event: AgentEvent::Notice {
                text: "notice.team_restored_cut".into(),
            },
        };
        crate::db::sessions::append(&tx, &current, &item, false)?;
        if let Some((lead_id, handle)) = news {
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value_json) VALUES (?1,?2)",
                rusqlite::params![
                    format!("team.restore.news:{lead_id}:{}:{cut}", session.id),
                    serde_json::to_string(&handle).expect("handle serializes")
                ],
            )?;
        }
        tx.execute(
            "DELETE FROM settings WHERE key='team.cut:' || ?1",
            [&session.id],
        )?;
        tx.commit()?;
        drop(conn);
        if matches!(current.team, Some(TeamRole::Worker { .. })) {
            self.worker_changed.bump();
        }
        self.sink.emit(CoreEvent::TranscriptAppended {
            session_id: session.id.clone(),
            item,
        });
        Ok(changed != 0)
    }

    fn restore_member(
        &self,
        session: &Session,
        run: &impl Fn(&Session, &mut bool) -> Result<()>,
        lost_changed: &mut bool,
    ) -> std::result::Result<(), MemberFail> {
        let lost = self.lost_identity(&session.id).map_err(MemberFail::Start)?;
        if !self.restore_running(session) {
            if let Err(error) = run(session, lost_changed) {
                if let Some((reason, boot)) = lost {
                    let changed = self.sessions.db.conn().execute("UPDATE sessions SET lost_reason=?2,lost_boot_id=?3 WHERE id=?1 AND lost_reason IS NULL", rusqlite::params![session.id,reason,boot]).map_err(CoreError::from).map_err(MemberFail::Start)?;
                    *lost_changed |= changed != 0;
                }
                return Err(MemberFail::Start(error));
            }
        }
        *lost_changed |= self
            .restored_member(session, &lost)
            .map_err(MemberFail::Notice)?;
        Ok(())
    }

    #[cfg(test)]
    fn restore_with(
        &self,
        lead_id: &str,
        run: &impl Fn(&Session) -> Result<()>,
        send: &impl Fn(&str, &str) -> Result<()>,
    ) -> Result<crate::recovery::TeamRestoreReport> {
        self.restore_with_lost(lead_id, &|session, _| run(session), send)
    }

    fn restore_with_lost(
        &self,
        lead_id: &str,
        run: &impl Fn(&Session, &mut bool) -> Result<()>,
        send: &impl Fn(&str, &str) -> Result<()>,
    ) -> Result<crate::recovery::TeamRestoreReport> {
        let mut lost_changed = false;
        // A panic in an event callback after the SQLite write skips this emit; that is a bug in the callback, not a
        // case to design around (CEO ruling 25/11, plan NOTE).
        let result = self.restore_rows(lead_id, run, send, &mut lost_changed);
        self.emit_lost_changed(lost_changed);
        result
    }

    fn restore_rows(
        &self,
        lead_id: &str,
        run: &impl Fn(&Session, &mut bool) -> Result<()>,
        send: &impl Fn(&str, &str) -> Result<()>,
        lost_changed: &mut bool,
    ) -> Result<crate::recovery::TeamRestoreReport> {
        use crate::recovery::{MemberOutcome, TeamRestoreReport};
        let _restore = self
            .restore_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_stopped() {
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        let lead = self.lead_session(lead_id)?;
        let mut workers = self.workers_of(lead_id)?;
        workers.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        let mut rows: Vec<PendingRow> = {
            let conn = self.sessions.db.conn();
            let mut stmt = conn.prepare("SELECT id,kind,worker_id,payload,owner FROM team_pending WHERE lead_id=?1 ORDER BY ord,id")?;
            let rows = stmt
                .query_map([lead_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            rows
        };
        let mut report = TeamRestoreReport {
            lead_id: lead_id.into(),
            members: Vec::new(),
            queue_restored: 0,
            queue_total: rows.iter().filter(|r| r.1 == "worker").count() as u32,
            messages_delivered: 0,
            messages_total: rows.iter().filter(|r| r.1 == "message").count() as u32,
        };
        let refusal = if lead.host_id != "local" {
            Some("remote_team_not_supported")
        } else if self.is_paused(lead_id, self.budget_for(lead_id)?)? {
            Some("team_paused")
        } else {
            None
        };
        let lost = self.lost_identity(lead_id)?;
        let lead_ok = if let Some(reason) = refusal {
            report.members.push((
                lead_id.into(),
                MemberOutcome::NotRestored {
                    reason: reason.into(),
                },
            ));
            false
        } else if self.restore_running(&lead) {
            let done = self
                .restored_member(&lead, &lost)
                .map(|changed| {
                    *lost_changed |= changed;
                })
                .is_ok();
            report.members.push((
                lead_id.into(),
                if done {
                    MemberOutcome::Restored
                } else {
                    MemberOutcome::NotRestored {
                        reason: "lead_restore_failed".into(),
                    }
                },
            ));
            done
        } else {
            // Remove obsolete credentials before the normal launch issues a new token. No durable work is discarded.
            self.tokens.revoke(lead_id);
            self.lock().live.remove(lead_id);
            match self.restore_member(&lead, run, lost_changed) {
                Ok(()) => {
                    report
                        .members
                        .push((lead_id.into(), MemberOutcome::Restored));
                    true
                }
                Err(error) => {
                    if matches!(error, MemberFail::Start(_)) {
                        self.tokens.revoke(lead_id);
                        self.lock().live.remove(lead_id);
                    }
                    report.members.push((
                        lead_id.into(),
                        MemberOutcome::NotRestored {
                            reason: "lead_restore_failed".into(),
                        },
                    ));
                    false
                }
            }
        };
        if !lead_ok {
            for worker in workers {
                let outcome = if self.lost_identity(&worker.id)?.is_none() {
                    MemberOutcome::LeftStopped
                } else {
                    MemberOutcome::NotRestored {
                        reason: refusal.unwrap_or("lead_not_restored").into(),
                    }
                };
                report.members.push((worker.id, outcome));
            }
            crate::hosts::gate::ops_log(
                &lead.host_id,
                Some(&lead.id),
                "team_restore",
                refusal.unwrap_or("failed"),
            );
            return Ok(report);
        }
        // Load saved jobs once, in ledger order, before admitting any linked Lost worker.
        {
            let mut state = self.lock();
            let queue_ids = |state: &State| {
                state
                    .queue
                    .iter()
                    .filter(|job| job.lead_id == lead_id)
                    .map(|job| job.queue_id.clone())
                    .collect::<Vec<_>>()
            };
            let before = queue_ids(&state);
            self.reclaim_stale(lead_id)?;
            // Read again while holding the queue mutation lock: the lead launch may
            // have overlapped a cancellation, a new task, or a generation change.
            rows = {
                let conn = self.sessions.db.conn();
                let mut stmt = conn.prepare("SELECT id,kind,worker_id,payload,owner FROM team_pending WHERE lead_id=?1 ORDER BY ord,id")?;
                let rows = stmt
                    .query_map([lead_id], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                rows
            };
            report.queue_total = rows.iter().filter(|r| r.1 == "worker").count() as u32;
            report.messages_total = rows.iter().filter(|r| r.1 == "message").count() as u32;
            state
                .queue
                .retain(|job| job.lead_id != lead_id || rows.iter().any(|r| r.0 == job.queue_id));
            for (id, kind, worker_id, payload, owner) in &rows {
                if kind != "worker" || owner.is_some() {
                    continue;
                }
                if serde_json::from_str::<Value>(payload)
                    .ok()
                    .and_then(|v| v.get("delivery_completed").and_then(Value::as_bool))
                    == Some(true)
                {
                    state.queue.retain(|q| q.queue_id != *id);
                    report.queue_restored += 1;
                    continue;
                }
                if serde_json::from_str::<Value>(payload)
                    .ok()
                    .and_then(|v| v.get("handoff_started").and_then(Value::as_bool))
                    == Some(true)
                {
                    state.queue.retain(|q| q.queue_id != *id || q.starting);
                    continue;
                }
                if state.queue.iter().any(|q| q.queue_id == *id && q.starting) {
                    continue;
                }
                let mut job: Queued = match serde_json::from_str(payload) {
                    Ok(job) => job,
                    Err(_) => continue,
                };
                if job.queue_id != *id || job.lead_id != lead_id {
                    continue;
                }
                job.generation = state.generation(lead_id);
                job.starting = false;
                job.user = false;
                if (job.resume_only || job.task.trim().is_empty())
                    && (worker_id.is_none()
                        || worker_id
                            .as_ref()
                            .is_some_and(|id| self.sessions.get(id).is_err()))
                {
                    report.members.push((
                        job.restore_session.clone().unwrap_or_else(|| id.clone()),
                        MemberOutcome::NotRestored {
                            reason: "session_deleted".into(),
                        },
                    ));
                    state.queue.retain(|q| q.queue_id != *id);
                    continue;
                }
                if job.restore_session.is_none() {
                    job.restore_session = worker_id.clone().or_else(|| {
                        workers
                            .iter()
                            .find(|w| title_number(&w.title, &lead.creature) == Some(job.n))
                            .map(|w| w.id.clone())
                    });
                }
                if job
                    .restore_session
                    .as_ref()
                    .is_some_and(|id| self.sessions.get(id).is_err())
                {
                    job.restore_session = None;
                }
                if !state.queue.iter().any(|q| q.queue_id == *id) {
                    if state.queued_of(lead_id) >= MAX_QUEUED {
                        continue;
                    }
                    state
                        .teams
                        .entry(lead_id.into())
                        .or_default()
                        .numbers
                        .insert(job.n);
                    state.queue.push(job.clone());
                } else if let Some(current) = state.queue.iter_mut().find(|q| q.queue_id == *id) {
                    *current = job;
                }
                // Loading the queue is explicit, durable and idempotent; drain still applies admission.
            }
            if queue_ids(&state) != before {
                self.worker_changed.bump();
            }
        }
        // Existing members retain their session/worktree and go through normal admission.
        for worker in &workers {
            let queued = self
                .lock()
                .queue
                .iter()
                .any(|q| q.restore_session.as_deref() == Some(&worker.id));
            let outcome = if queued {
                MemberOutcome::Queued
            } else if self.restore_running(worker) {
                match self.restored_member(worker, &self.lost_identity(&worker.id)?) {
                    Ok(changed) => {
                        *lost_changed |= changed;
                        MemberOutcome::Restored
                    }
                    Err(_) => MemberOutcome::NotRestored {
                        reason: "worker_restore_failed".into(),
                    },
                }
            } else if is_user_stopped(&self.sessions.db.conn(), &worker.id)?
                || (self.lost_identity(&worker.id)?.is_none()
                    && !rows.iter().any(|(_, kind, id, _, _)| {
                        kind == "message" && id.as_ref() == Some(&worker.id)
                    }))
            {
                MemberOutcome::LeftStopped
            } else {
                self.restore_worker(&lead, worker, run, lost_changed)
                    .unwrap_or(MemberOutcome::NotRestored {
                        reason: "worker_restore_failed".into(),
                    })
            };
            report.members.push((worker.id.clone(), outcome));
        }
        let drained = self.drain_rows(Some(lead_id), lost_changed)?;
        for (id, kind, worker_id, _, _) in &mut rows {
            if kind == "worker" && drained.get(id) == Some(&false) {
                use rusqlite::OptionalExtension;
                if let Some(linked) = self
                    .sessions
                    .db
                    .conn()
                    .query_row(
                        "SELECT worker_id FROM team_pending WHERE id=?1",
                        [id.as_str()],
                        |r| r.get::<_, Option<String>>(0),
                    )
                    .optional()?
                    .flatten()
                {
                    *worker_id = Some(linked);
                }
            }
        }
        for (member, outcome) in &mut report.members {
            let failed = rows.iter().any(|(id, kind, worker, _, _)| {
                kind == "worker"
                    && worker.as_ref() == Some(member)
                    && drained.get(id) == Some(&false)
            });
            if failed {
                *outcome = MemberOutcome::NotRestored {
                    reason: "worker_restore_failed".into(),
                };
            }
        }
        for (id, kind, _, _, _) in &rows {
            if kind != "worker" {
                continue;
            }
            if drained.get(id) == Some(&true) || self.lock().queue.iter().any(|q| q.queue_id == *id)
            {
                report.queue_restored += 1;
            }
        }
        for member in self.workers_of(lead_id)? {
            if !report.members.iter().any(|(id, _)| *id == member.id) {
                let failed = rows.iter().any(|(id, _, worker, _, _)| {
                    worker.as_ref() == Some(&member.id) && drained.get(id) == Some(&false)
                });
                let outcome = if !failed && self.restore_running(&member) {
                    MemberOutcome::Restored
                } else {
                    MemberOutcome::NotRestored {
                        reason: "worker_restore_failed".into(),
                    }
                };
                report.members.push((member.id, outcome));
            }
        }
        for (id, outcome) in &mut report.members {
            if *outcome == MemberOutcome::Queued {
                let waiting = self
                    .lock()
                    .queue
                    .iter()
                    .any(|q| q.restore_session.as_deref() == Some(id));
                if !waiting {
                    *outcome = if self.lost_identity(id)?.is_none()
                        && self.restore_running(&self.sessions.get(id)?)
                    {
                        MemberOutcome::Restored
                    } else {
                        MemberOutcome::NotRestored {
                            reason: "worker_restore_failed".into(),
                        }
                    };
                }
            }
        }
        for (_, kind, worker, payload, owner) in &rows {
            if kind == "worker" && owner.is_none() {
                let payload: Value = serde_json::from_str(payload).unwrap_or(Value::Null);
                if payload.get("handoff_started").and_then(Value::as_bool) == Some(true)
                    && payload.get("delivery_completed").and_then(Value::as_bool) != Some(true)
                {
                    if let Some((_, outcome)) = report
                        .members
                        .iter_mut()
                        .find(|(id, _)| Some(id) == worker.as_ref())
                    {
                        *outcome = MemberOutcome::NotRestored {
                            reason: "delivery_uncertain".into(),
                        };
                    }
                }
            }
        }
        for (id, kind, worker_id, _, _) in &rows {
            if kind != "message" {
                continue;
            }
            let queue = crate::sessions::queue::QueueStore::new(self.sessions.db.clone());
            if queue.is_sending(id)? {
                if let Some(worker) = worker_id.as_ref() {
                    if let Some((_, outcome)) = report
                        .members
                        .iter_mut()
                        .find(|(member, _)| member == worker)
                    {
                        *outcome = MemberOutcome::NotRestored {
                            reason: "delivery_uncertain".into(),
                        };
                    }
                }
                continue;
            }
            let Some(worker) = worker_id
                .as_ref()
                .and_then(|id| workers.iter().find(|w| w.id == *id))
            else {
                continue;
            };
            let restored = report
                .members
                .iter()
                .any(|(id, o)| id == &worker.id && *o == MemberOutcome::Restored);
            if !restored
                || worker.mode != SessionMode::Chat
                || self.check_not_paused(lead_id).is_err()
            {
                continue;
            }
            // The runtime checks running under its operation lock and never wakes from this path.
            if send(&worker.id, id).is_ok() && queue.delivered(&worker.id, id).is_ok() {
                report.messages_delivered += 1;
                continue;
            }
            if let Some((_, outcome)) = report
                .members
                .iter_mut()
                .find(|(member, _)| member == &worker.id)
            {
                *outcome = MemberOutcome::NotRestored {
                    reason: if queue.is_sending(id)? {
                        "delivery_uncertain"
                    } else {
                        "worker_not_running"
                    }
                    .into(),
                };
            }
        }
        self.emit_changed(lead_id);
        crate::hosts::gate::ops_log(&lead.host_id, Some(&lead.id), "team_restore", "completed");
        Ok(report)
    }

    fn restore_worker(
        &self,
        lead: &Session,
        worker: &Session,
        run: &impl Fn(&Session, &mut bool) -> Result<()>,
        lost_changed: &mut bool,
    ) -> Result<crate::recovery::MemberOutcome> {
        use crate::recovery::MemberOutcome;
        if self.restore_running(worker) {
            *lost_changed |= self.restored_member(worker, &self.lost_identity(&worker.id)?)?;
            return Ok(MemberOutcome::Restored);
        }
        self.check_not_paused(&lead.id)?;
        if worker.host_id != "local" {
            return Ok(MemberOutcome::NotRestored {
                reason: "remote_team_not_supported".into(),
            });
        }
        self.tokens.revoke(&worker.id);
        let settings = self.settings.get()?;
        let project = self.projects.get(&lead.project_id)?;
        let reservation = {
            let _gate = self.gate();
            if self
                .lock()
                .queue
                .iter()
                .any(|q| q.restore_session.as_deref() == Some(&worker.id))
            {
                return Ok(MemberOutcome::Queued);
            }
            match admit::admit(
                &self.load(&lead.id, &probe_path(&settings, &project, lead)?)?,
                &settings.team,
                settings.terminal.max_terminals,
                false,
            ) {
                Admission::Start => self.reserve(&lead.id),
                Admission::Queue(reason) => {
                    let mut state = self.lock();
                    if state.queued_of(&lead.id) >= MAX_QUEUED {
                        return Err(CoreError::Invalid(QUEUE_FULL.into()));
                    }
                    let n = title_number(&worker.title, &lead.creature)
                        .ok_or_else(|| CoreError::Invalid("worker handle missing".into()))?;
                    let mut job = Queued {
                        restore_session: Some(worker.id.clone()),
                        resume_only: true,
                        queue_id: new_id(),
                        lead_id: lead.id.clone(),
                        n,
                        title: worker.title.clone(),
                        agent: worker.agent,
                        edit: was_editing(lead, worker),
                        task: CONTINUE.into(),
                        reason,
                        starting: false,
                        generation: state.generation(&lead.id),
                        user: false,
                    };
                    use rusqlite::OptionalExtension;
                    let saved: Option<String> = self.sessions.db.conn().query_row("SELECT payload FROM team_pending WHERE lead_id=?1 AND kind='worker' AND worker_id=?2 AND owner IS NULL AND COALESCE(json_extract(payload,'$.handoff_started'),0)=0 ORDER BY ord LIMIT 1", rusqlite::params![lead.id,worker.id], |r| r.get(0)).optional()?;
                    if let Some(payload) = saved {
                        job = serde_json::from_str(&payload)
                            .map_err(|_| CoreError::Invalid("invalid saved worker".into()))?;
                        job.restore_session = Some(worker.id.clone());
                        job.starting = false;
                        job.generation = state.generation(&lead.id);
                        self.save_pending_job(&job)?;
                        state.queue.push(job);
                        self.worker_changed.bump();
                        return Ok(MemberOutcome::Queued);
                    }
                    self.sessions.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at) VALUES (?1,?2,'worker',?3,(SELECT COALESCE(MAX(ord),-1)+1 FROM team_pending WHERE kind='worker'),?4,?5)", rusqlite::params![job.queue_id, lead.id,worker.id,serde_json::to_string(&job).expect("job serializes"),crate::ids::now_rfc3339()])?;
                    state.queue.push(job);
                    self.worker_changed.bump();
                    return Ok(MemberOutcome::Queued);
                }
            }
        };
        self.restore_member(worker, run, lost_changed)?;
        drop(reservation);
        Ok(MemberOutcome::Restored)
    }

    pub(crate) fn pending_count(&self, lead_id: &str) -> Result<crate::recovery::PendingCount> {
        self.lead_session(lead_id)?;
        pending_count(
            &self.sessions.db.conn(),
            lead_id,
            &format!("{}/", self.run_id),
        )
    }

    /// `expected` is what the user confirmed (production always passes it); `None` only in tests.
    pub(crate) fn pending_discard(
        &self,
        lead_id: &str,
        expected: Option<crate::recovery::PendingCount>,
    ) -> Result<()> {
        let _restore = self
            .restore_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let lead = self.lead_session(lead_id)?;
        let mut state = self.lock();
        let mut conn = self.sessions.db.conn();
        let tx = conn.transaction()?;
        // What the user confirmed must still be what goes; otherwise nothing goes (the transaction rolls back).
        let run = format!("{}/", self.run_id);
        if expected.is_some_and(|expected| pending_count(&tx, lead_id, &run).ok() != Some(expected))
        {
            return Err(CoreError::Invalid("pending_changed".into()));
        }
        // Remove only messages represented by this lead's durable pending rows.
        tx.execute("DELETE FROM settings WHERE key IN (SELECT 'team.sending:' || id FROM team_pending WHERE lead_id=?1 AND kind='message')", [lead_id])?;
        tx.execute("DELETE FROM queued_messages WHERE id IN (SELECT id FROM team_pending WHERE lead_id=?1 AND kind='message')", [lead_id])?;
        // At most once: a task this run is handing off right now may already be with its worker. It stays, marked; its
        // delivery then deletes it (sent), deletes it for the discard (no byte went out), or leaves it uncertain. The
        // database mutex orders this against the hand-off's mark, acknowledgement and take-back: no lock is held across
        // a write to an agent.
        let in_flight = IN_FLIGHT;
        tx.execute(&format!("UPDATE team_pending SET payload=json_set(payload,'$.discarded',json('true')) WHERE lead_id=?1 AND {in_flight}"), rusqlite::params![lead_id, run])?;
        tx.execute(
            &format!("DELETE FROM team_pending WHERE lead_id=?1 AND NOT ({in_flight})"),
            rusqlite::params![lead_id, run],
        )?;
        tx.commit()?;
        let before = state.queue.len();
        state.queue.retain(|q| q.lead_id != lead_id);
        if state.queue.len() != before {
            self.worker_changed.bump();
        }
        drop(conn);
        drop(state);
        self.emit_changed(lead_id);
        crate::hosts::gate::ops_log(
            &lead.host_id,
            Some(&lead.id),
            "team_pending_discard",
            "completed",
        );
        Ok(())
    }

    pub(crate) fn set_terminal(&self, terminal: Weak<crate::sessions::terminal::TerminalRuntime>) {
        let _ = self.terminal.set(terminal);
    }

    pub(crate) fn set_local_snapshot(&self, read: LocalSnapshot) {
        let _ = self.local_snapshot.set(read);
    }

    /// S-OPS-10 (Q7): the lead's computer has been CPU-bound for a minute (the S-VM-6 alert). Only this computer here; a
    /// lead on another host, or no reading yet, is unknown and never holds a worker.
    fn high_cpu_of(&self, lead: &Session) -> Option<bool> {
        if lead.host_id != "local" {
            return None;
        }
        let snapshot = (self.local_snapshot.get()?)()?;
        Some(snapshot.alerts.contains(&crate::monitor::Alert::HighCpu))
    }

    fn terminal(&self) -> Result<Arc<crate::sessions::terminal::TerminalRuntime>> {
        self.terminal
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| CoreError::Process("terminal runtime unavailable".into()))
    }

    pub(crate) fn terminal_launch(
        &self,
        session: &Session,
    ) -> Result<Option<launch::TerminalTeamArgs>> {
        let worker = match &session.team {
            None => return Ok(None),
            Some(TeamRole::Lead) => false,
            Some(TeamRole::Worker { .. }) => true,
        };
        self.terminal_exited(&session.id);
        let dir = launch::session_dir(&self.data_dir, &session.id)?;
        // Register before any fallible setup, so a failed spawn revokes tokens and removes files too.
        self.terminal_sessions
            .lock()
            .unwrap()
            .insert(session.id.clone());
        let result = (|| {
            let (port, files, env) = if worker {
                let port = self.ensure_server()?;
                let token = self.tokens.issue(&session.id, false);
                hooks::forget(self, &session.id);
                let files = launch::write_files(&TeamEndpoint {
                    port,
                    token,
                    dir: dir.clone(),
                })?;
                (port, files, vec![])
            } else {
                let (_, env) = self.lead_launch(session)?;
                let port = self.ensure_server()?;
                (
                    port,
                    launch::TeamFiles {
                        mcp_config: dir.join("mcp.json"),
                        auth_header: dir.join("auth.txt"),
                    },
                    env,
                )
            };
            let root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            let curl = launch::curl_path(&root);
            let settings = if session.agent == AgentKind::Claude {
                Some(hooks::write_settings(
                    &dir,
                    port,
                    &session.id,
                    &files.auth_header,
                    &curl,
                    worker,
                )?)
            } else {
                None
            };
            let mode = if worker {
                let Some(TeamRole::Worker { lead_id }) = &session.team else {
                    unreachable!()
                };
                let lead = self.sessions.get(lead_id)?;
                let cap =
                    launch::worker_mode(lead.permission_mode, lead.agent, session.agent, true);
                Some(terminal_worker_mode(session.permission_mode, cap))
            } else {
                None
            };
            let mut args = launch::terminal_args(
                session.agent,
                mode,
                &files,
                settings.as_deref(),
                port,
                &session.id,
                &curl,
            );
            if !worker {
                args.env = env;
            }
            Ok(Some(args))
        })();
        if result.is_err() {
            self.terminal_exited(&session.id);
        }
        result
    }

    pub(crate) fn terminal_status_launch(
        &self,
        session: &Session,
        status: Arc<dyn Fn(hooks::StatusHook) + Send + Sync>,
    ) -> Result<PathBuf> {
        if !cfg!(windows)
            || session.host_id != "local"
            || session.mode != SessionMode::Terminal
            || session.agent != AgentKind::Claude
            || session.team.is_some()
        {
            return Err(CoreError::Invalid(
                "status hooks require a local Claude terminal".into(),
            ));
        }
        let port = self.ensure_hook_server()?;
        // Never let a preceding process read its replacement's authorization header from the old path.
        let dir = launch::session_dir(&self.data_dir, &crate::ids::new_id())?;
        let token = Tokens::fresh_token();
        let result = (|| {
            let files = launch::write_files(&TeamEndpoint {
                port,
                token: token.clone(),
                dir: dir.clone(),
            })?;
            std::fs::remove_file(files.mcp_config)?;
            let root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            hooks::write_status_settings(
                &dir,
                port,
                &session.id,
                &files.auth_header,
                &launch::curl_path(&root),
            )
        })();
        let profile = match result {
            Ok(profile) => profile,
            Err(error) => {
                launch::remove_dir(&dir);
                return Err(error);
            }
        };
        if let Some(old) = self
            .tokens
            .register_status(&session.id, token, profile.clone(), status)
        {
            launch::remove_dir(old.parent().expect("status profile directory"));
        }
        if self.is_stopped() {
            self.terminal_status_exited(&session.id, &profile);
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        Ok(profile)
    }

    pub(crate) fn terminal_team_status(
        &self,
        session_id: &str,
        status: Arc<dyn Fn(hooks::StatusHook) + Send + Sync>,
    ) -> Result<()> {
        if self.tokens.attach_team_status(session_id, status) {
            Ok(())
        } else {
            Err(CoreError::Invalid(
                "terminal hook grant not registered".into(),
            ))
        }
    }

    pub(crate) fn terminal_status_exited(&self, session_id: &str, profile: &Path) {
        if let Some(profile) = self.tokens.revoke_status(session_id, Some(profile)) {
            launch::remove_dir(profile.parent().expect("status profile directory"));
        }
    }

    pub(crate) fn terminal_exited(&self, session_id: &str) {
        if let Some(profile) = self.tokens.revoke_status(session_id, None) {
            launch::remove_dir(profile.parent().expect("status profile directory"));
            return;
        }
        // A worker has its own hook-only token: never revoke its lead's token here.
        self.tokens.revoke(session_id);
        hooks::forget(self, session_id);
        self.terminal_sessions.lock().unwrap().remove(session_id);
        self.terminal_delivered(session_id);
        self.lead_exited(session_id);
        if let Ok(dir) = launch::session_dir(&self.data_dir, session_id) {
            launch::remove_dir(&dir);
        }
    }

    pub(crate) fn terminal_registered(&self, id: &str) -> bool {
        self.tokens.has_status(id) || self.terminal_sessions.lock().unwrap().contains(id)
    }

    pub(crate) fn terminal_trust_wait(&self, id: &str) {
        let _ = self.sessions.append_event(
            id,
            AgentEvent::Notice {
                text: "notice.team_trust".into(),
            },
        );
    }

    /// A Codex terminal that has not said idle by now shows something that needs the user (its trust prompt, an update, a
    /// panel): nothing is typed at it, the session says so and the task waits for Codex's own idle.
    pub(crate) fn terminal_open_terminal(&self, id: &str) {
        let _ = self.sessions.append_event(
            id,
            AgentEvent::Notice {
                text: "notice.team_open_terminal".into(),
            },
        );
    }

    pub(crate) fn terminal_delivered(&self, id: &str) {
        if self.lock().delivering.remove(id) {
            self.worker_changed.bump();
        }
    }

    pub(crate) fn new(
        data_dir: PathBuf,
        sessions: Arc<SessionService>,
        chat: Arc<ChatRuntime>,
        projects: Arc<ProjectService>,
        settings: Arc<SettingsService>,
        sink: Arc<dyn EventSink>,
        rt: tokio::runtime::Handle,
    ) -> Arc<TeamService> {
        let worker_changed = Arc::new(wait::TeamSignal::default());
        sessions.set_team_signal(worker_changed.clone());
        Arc::new_cyclic(|weak| TeamService {
            run_id: new_id(),
            restore_gate: Mutex::new(()),
            budget_gate: Mutex::new(()),
            budget_start_gate: Mutex::new(()),
            terminal: OnceLock::new(),
            local_snapshot: OnceLock::new(),
            terminal_sessions: Mutex::new(HashSet::new()),
            data_dir,
            sessions,
            chat,
            projects,
            settings,
            sink,
            rt,
            tokens: Arc::new(Tokens::default()),
            hook_state: hooks::HookState::default(),
            server: Mutex::new(None),
            ticker: Mutex::new(None),
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            worker_changed,
            admit_gate: Mutex::new(()),
            confirm_wait: Mutex::new(CONFIRM_WAIT),
            tick_every: Mutex::new(TICK_EVERY),
            deny_cooldown: Mutex::new(DENY_COOLDOWN),
            timing: Mutex::new(Timing::default()),
            stopped: AtomicBool::new(false),
            weak_self: weak.clone(),
            #[cfg(any(test, feature = "testing"))]
            before_spawn: Mutex::new(None),
            #[cfg(any(test, feature = "testing"))]
            test_point: Mutex::new(None),
            #[cfg(test)]
            before_pending_write: Mutex::new(None),
            #[cfg(test)]
            release_retries: Mutex::new(Vec::new()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn gate(&self) -> MutexGuard<'_, ()> {
        self.admit_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Whether the endpoint exists for a team or an ordinary terminal's status hooks.
    pub fn is_listening(&self) -> bool {
        self.server
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    fn ensure_server(&self) -> Result<u16> {
        let port = self.ensure_hook_server()?;
        self.start_ticker();
        Ok(port)
    }

    /// The shared loopback endpoint, with queue polling only for teams.
    fn ensure_hook_server(&self) -> Result<u16> {
        if self.is_stopped() {
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        let mut server = self.server.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(server) = server.as_ref() {
            return Ok(server.port);
        }
        let weak = self.weak_self.clone();
        let handler: Handler = Arc::new(move |route: Route, lead_id: &str, body: Vec<u8>| {
            let Some(team) = weak.upgrade() else {
                return empty_reply(503);
            };
            match route {
                // `lead_id` is the owner of the token the request came with; only a lead's token reaches this route.
                Route::Mcp => match mcp::handle(&*team, lead_id, &body) {
                    Some(body) => HttpReply { status: 200, body },
                    None => empty_reply(202),
                },
                Route::Hook => hooks::on_hook(&team, lead_id, &body),
                Route::LaunchHook(grant) => team.on_launch_hook(lead_id, &grant, &body),
                Route::Notify => team.on_notify(lead_id, &body),
            }
        });
        let started = LoopbackServer::start(&self.rt, self.tokens.clone(), handler)?;
        let port = started.port;
        *server = Some(started);
        Ok(port)
    }

    fn on_launch_hook(
        &self,
        session_id: &str,
        grant: &Arc<http::StatusGrant>,
        body: &[u8],
    ) -> HttpReply {
        if body.len() > hooks::BODY_LIMIT {
            return empty_reply(413);
        }
        let Ok(payload @ Value::Object(_)) = serde_json::from_slice::<Value>(body) else {
            return empty_reply(400);
        };
        if self.is_stopped() {
            return empty_reply(503);
        }
        if !self
            .tokens
            .publish_status(session_id, grant, hooks::map_status_hook(&payload))
        {
            return empty_reply(401);
        }
        if grant.status_only() {
            empty_reply(200)
        } else {
            hooks::on_hook(self, session_id, body)
        }
    }

    /// Codex's turn-end `notify` (the `-c notify=[curl ...]` of a terminal team session, T24): its JSON, which Codex
    /// appends as the last argument, is the body, and the turn's last message becomes the session's last words. The
    /// transport has authenticated this exact session; the message text is never logged.
    fn on_notify(&self, session_id: &str, body: &[u8]) -> HttpReply {
        if body.len() > hooks::BODY_LIMIT {
            return empty_reply(413);
        }
        let Ok(payload @ Value::Object(_)) = serde_json::from_slice::<Value>(body) else {
            return empty_reply(400);
        };
        if self.is_stopped() {
            return empty_reply(503);
        }
        if self.sessions.get(session_id).is_err() {
            return empty_reply(404);
        }
        // Codex tells the app twice per task, once for the task's turn and once for its own title thread (PROTOCOLS.md,
        // "Terminal team" item 6). Lead ruling: a POST with no `last-assistant-message` string (or an empty or blank
        // one), or a `type` other than `agent-turn-complete`, is ignored; of two that qualify the later one is the last
        // words, as every consumer (`SessionService::peek`) reads the newest `AssistantText`.
        // T27 (codex-cli 0.171.0, live): the title thread's POST has the task's own `type` and keys and arrives before
        // or after it (the order changed between runs), so its message is told apart by its shape: `{"title": "..."}`.
        // ponytail: a worker that answers with exactly such an object is ignored too; tell them apart by `thread-id` if
        // that ever matters.
        let turn_ends = payload
            .get("type")
            .is_none_or(|kind| kind == "agent-turn-complete");
        let Some(text) = payload["last-assistant-message"]
            .as_str()
            .filter(|text| turn_ends && !text.trim().is_empty() && !is_title_reply(text))
        else {
            return empty_reply(200);
        };
        match self.sessions.append_event(
            session_id,
            AgentEvent::AssistantText {
                id: new_id(),
                text: text.into(),
            },
        ) {
            Ok(_) => {
                // The words first and the state after, as Claude's Stop hook does: a Codex worker whose `done` came
                // before this is held until now (`TerminalRuntime::notified`).
                if let Ok(terminal) = self.terminal() {
                    terminal.notified(session_id);
                }
                empty_reply(200)
            }
            Err(_) => empty_reply(500),
        }
    }

    fn start_ticker(&self) {
        let mut ticker = self.ticker.lock().unwrap_or_else(PoisonError::into_inner);
        if ticker.is_some() {
            return;
        }
        let weak = self.weak_self.clone();
        *ticker = Some(self.rt.spawn(async move {
            loop {
                let Some(every) = weak.upgrade().map(|team| team.tick_every()) else {
                    return;
                };
                tokio::time::sleep(every).await;
                let Some(team) = weak.upgrade() else { return };
                if team.is_stopped() {
                    return;
                }
                let _ = tokio::task::spawn_blocking(move || {
                    if let Err(error) = team.tick() {
                        tracing::warn!(%error, "team queue tick failed");
                    }
                })
                .await;
            }
        }));
    }

    fn tick_every(&self) -> Duration {
        *self
            .tick_every
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn confirm_wait(&self) -> Duration {
        *self
            .confirm_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn deny_cooldown(&self) -> Duration {
        *self
            .deny_cooldown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Testing seam: how long a spawn request waits for the user.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_confirm_wait(&self, wait: Duration) {
        *self
            .confirm_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = wait;
    }

    /// Testing seam: how often the queue is looked at (read when the loop sleeps, so set it before the first lead).
    #[cfg(any(test, feature = "testing"))]
    pub fn set_tick_every(&self, every: Duration) {
        *self
            .tick_every
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = every;
    }

    /// Testing seam: how long a lead's new requests are denied after the user denied one.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_deny_cooldown(&self, wait: Duration) {
        *self
            .deny_cooldown
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = wait;
    }

    fn timing(&self) -> Timing {
        *self.timing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Testing seam: the most one `team_wait` blocks.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_wait(&self, cap: Duration, _former_poll_interval: Duration) {
        let mut timing = self.timing.lock().unwrap_or_else(PoisonError::into_inner);
        timing.wait_cap = cap;
    }

    /// Testing seam: how long a finished worker is idle before its process ends (the product's is 60 s).
    #[cfg(any(test, feature = "testing"))]
    pub fn set_idle_sleep(&self, idle: Duration) {
        self.timing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .idle_sleep = idle;
    }

    /// Testing seam: something that runs right before a worker's agent is started, after everything that could stop it
    /// was checked, to put an event in that gap.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_before_spawn(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self
            .before_spawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(hook));
    }

    /// The chat runtime calls this before it starts a team lead: starts the endpoint when it is the first lead, issues
    /// the lead's token and writes its owner-only files. Returns the lead's extra command-line arguments and the
    /// environment pairs for its child process only (Codex reads its token from the environment).
    pub fn lead_launch(&self, lead: &Session) -> Result<LeadLaunch> {
        if lead.team != Some(TeamRole::Lead) {
            return Err(CoreError::Invalid(
                "only a team lead gets the team endpoint".into(),
            ));
        }
        if lead.agent == AgentKind::Blank {
            return Err(CoreError::Invalid(
                "a blank terminal cannot lead a team".into(),
            ));
        }
        if lead.agent == AgentKind::Claude {
            check_mcp_name(Path::new(&lead.cwd))?;
        }
        let port = self.ensure_server()?;
        // A lead that is still live is started again before its old agent's end was reported (a wake that overtook the
        // end of a sleep): what the old agent waits for and queued is not the new agent's. Its token goes below.
        let replaced = {
            let mut state = self.lock();
            let replaced = state.live.contains(&lead.id);
            if replaced {
                // Agent replacement is intentional: its queued worker work is cancelled.
                self.discard_worker_rows(&lead.id)?;
                state.clear_lead(&lead.id);
                self.changed.notify_all();
            }
            replaced
        };
        if replaced {
            self.worker_changed.bump();
            self.emit_changed(&lead.id);
        }
        let dir = launch::session_dir(&self.data_dir, &lead.id)?;
        let token = self.tokens.issue(&lead.id, true);
        hooks::forget_team(self, &lead.id);
        let files = match launch::write_files(&TeamEndpoint {
            port,
            token: token.clone(),
            dir: dir.clone(),
        }) {
            Ok(files) => files,
            Err(error) => {
                self.tokens.revoke(&lead.id);
                launch::remove_dir(&dir);
                return Err(error);
            }
        };
        self.lock().live.insert(lead.id.clone());
        // At most once per session: a lead that starts again (a wake, a restart) was told already.
        if lead.agent == AgentKind::Codex
            && codex_config_names_ac_team(Path::new(&lead.cwd), self.codex_user_dir().as_deref())
            && !self
                .sessions
                .has_notice(&lead.id, CODEX_OWN_SERVER)
                .unwrap_or(false)
        {
            let _ = self.sessions.append_event(
                &lead.id,
                AgentEvent::Notice {
                    text: CODEX_OWN_SERVER.into(),
                },
            );
        }
        Ok(match lead.agent {
            AgentKind::Codex => (
                launch::codex_lead_args(port),
                launch::codex_lead_env(&token),
            ),
            _ => (
                launch::claude_lead_args(&files),
                launch::team_agent_env(lead.agent),
            ),
        })
    }

    /// The folder of the user's own Codex config for the next launch, as `accounts::agent_env` builds its environment
    /// (S-AC-2): the selected account's login folder (it goes last), else the launch settings' `CODEX_HOME` (System
    /// default), else this process' `CODEX_HOME`, else `~/.codex`.
    fn codex_user_dir(&self) -> Option<PathBuf> {
        let set = |dir: &String| !dir.is_empty();
        self.chat
            .default_config_dir(Provider::Codex)
            .filter(set)
            .or_else(|| {
                self.settings.get().ok().and_then(|settings| {
                    settings
                        .agents_launch
                        .codex
                        .env
                        .into_iter()
                        .rev()
                        .find(|(name, _)| name.eq_ignore_ascii_case("CODEX_HOME"))
                        .map(|(_, dir)| dir)
                        .filter(set)
                })
            })
            .map(PathBuf::from)
            .or_else(|| self.chat.primary_dir(Provider::Codex).ok())
    }

    /// The chat runtime calls this when the lead's agent ends (also when its start failed). The token goes first, so
    /// that nothing the agent left behind opens the endpoint while the rest is cleaned up.
    pub fn lead_exited(&self, lead_id: &str) {
        let known = self.lock().live.contains(lead_id);
        if !known {
            return;
        }
        self.tokens.revoke(lead_id);
        hooks::forget_team(self, lead_id);
        {
            let mut state = self.lock();
            state.live.remove(lead_id);
            // A request that leaves the list without an answer is denied: its waiting call wakes up and says so.
            // Exit also covers failed starts and app shutdown: keep durable work.
            state.clear_lead(lead_id);
            self.changed.notify_all();
        }
        self.worker_changed.bump();
        if let Ok(dir) = launch::session_dir(&self.data_dir, lead_id) {
            launch::remove_dir(&dir);
        }
        self.emit_changed(lead_id);
    }

    fn resolve_budget(&self, lead_id: &str, default: u64) -> Result<(u64, bool)> {
        use rusqlite::OptionalExtension;

        let raw: Option<Vec<u8>> = self
            .sessions
            .db
            .conn()
            .query_row(
                "SELECT CAST(value_json AS BLOB) FROM settings WHERE key='team.budget:' || ?1",
                [lead_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(raw) = raw {
            match serde_json::from_slice(&raw) {
                Ok(budget) => return Ok((budget, true)),
                Err(_) => {
                    tracing::warn!(%lead_id, "invalid team budget override; using the global budget")
                }
            }
        }
        Ok((default, false))
    }

    /// The team's override, including zero for unlimited, or the current Settings › Team budget.
    pub fn budget_for(&self, lead_id: &str) -> Result<u64> {
        Ok(self
            .resolve_budget(lead_id, self.settings.get()?.team.token_budget)?
            .0)
    }

    /// Applies a user edit to the global budget, including teams with no active runtime to tick.
    pub fn set_global_settings(&self, patch: SettingsPatch) -> Result<Settings> {
        if patch.team.is_none() {
            return self.settings.set(patch);
        }
        let _budget = self
            .budget_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let previous = self.settings.get()?.team.token_budget;
        let saved = {
            let _start = self
                .budget_start_gate
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.settings.set(patch)?
        };
        let default = saved.team.token_budget;
        if previous != default {
            for lead in self
                .sessions
                .list()?
                .into_iter()
                .filter(|s| s.team == Some(TeamRole::Lead))
            {
                let update = (|| -> Result<()> {
                    let (budget, custom) = self.resolve_budget(&lead.id, default)?;
                    if !custom {
                        let checked = self.watch_budget(&lead.id, budget, false);
                        self.emit_changed(&lead.id);
                        checked?;
                    }
                    Ok(())
                })();
                if let Err(error) = update {
                    tracing::warn!(%error, "the budget change could not be applied to a team");
                }
            }
        }
        Ok(saved)
    }

    /// Changes the lead's budget and applies the same pause transition used by the periodic check.
    pub fn set_budget(&self, lead_id: &str, budget: Option<u64>) -> Result<TeamView> {
        let _budget = self
            .budget_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let _start = self
                .budget_start_gate
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let conn = self.sessions.db.conn();
            if crate::db::sessions::get(&conn, lead_id)?.team != Some(TeamRole::Lead) {
                return Err(CoreError::Invalid("not a team lead".into()));
            }
            if let Some(budget) = budget {
                conn.execute(
                    "INSERT OR REPLACE INTO settings(key,value_json) VALUES ('team.budget:' || ?1, ?2)",
                    rusqlite::params![lead_id, budget.to_string()],
                )?;
            } else {
                conn.execute(
                    "DELETE FROM settings WHERE key='team.budget:' || ?1",
                    [lead_id],
                )?;
            }
        }
        let checked = self.watch_budget(lead_id, self.budget_for(lead_id)?, false);
        let view = self.view(lead_id)?;
        self.sink.emit(CoreEvent::TeamChanged(view.clone()));
        checked?;
        Ok(view)
    }

    /// What the lead's team looks like now: the whole of it, for the UI to replace what it shows.
    pub fn view(&self, lead_id: &str) -> Result<TeamView> {
        let lead = self.sessions.get(lead_id)?;
        if lead.team != Some(TeamRole::Lead) {
            return Err(CoreError::NotFound(format!("team lead {lead_id}")));
        }
        let settings = self.settings.get()?;
        let (token_budget, budget_custom) =
            self.resolve_budget(lead_id, settings.team.token_budget)?;
        let roster = self.roster(&lead);
        // Counting running workers can wait on a message gate; only the view needs this count.
        let roster_running = roster
            .worker_ids
            .iter()
            .filter(|id| self.sessions.is_running(id))
            .count() as u32;
        let tokens_used = self.tokens_used(lead_id)?;
        let mut state = self.lock();
        let running = if matches!(roster.state, RosterState::Current) {
            state
                .last_roster_running
                .insert(lead_id.into(), roster_running);
            roster_running
        } else {
            state
                .last_roster_running
                .get(lead_id)
                .copied()
                .unwrap_or(roster_running)
        };
        Ok(TeamView {
            lead_id: lead_id.into(),
            roster_state: roster.state,
            queued: state
                .queue
                .iter()
                .enumerate()
                .filter(|(_, q)| q.lead_id == lead_id)
                .map(|(at, q)| q.view(at + 1))
                .collect(),
            spawn_requests: state
                .requests
                .iter()
                .filter(|r| r.lead_id == lead_id)
                .cloned()
                .collect(),
            running,
            per_session_limit: u32::from(settings.team.max_workers_per_session),
            tokens_used,
            token_budget,
            budget_custom,
            paused: budget_level(tokens_used, token_budget) == 2,
        })
    }

    /// Every spawn request waiting for the user, oldest first.
    pub fn requests(&self) -> Vec<SpawnRequest> {
        self.lock().requests.clone()
    }

    /// The user's answer to a spawn request. A request nobody waits for any more (answered, timed out, its lead ended)
    /// is not found.
    pub fn answer_spawn(&self, request_id: &str, allow: bool) -> Result<()> {
        let cooldown = self.deny_cooldown();
        let lead_id = {
            let mut state = self.lock();
            let at = state
                .requests
                .iter()
                .position(|r| r.request_id == request_id)
                .ok_or_else(|| CoreError::NotFound("spawn request".into()))?;
            let request = state.requests.remove(at);
            if !allow {
                // The user said no (a timeout does not count): the same lead is not asked again for a while.
                state
                    .cooldown
                    .insert(request.lead_id.clone(), Instant::now() + cooldown);
            }
            state.answers.insert(request.request_id, allow);
            self.changed.notify_all();
            request.lead_id
        };
        self.emit_changed(&lead_id);
        Ok(())
    }

    /// "Stop the whole team" (S-TEAM-9): stops the lead's running workers, drops its queue and denies the spawn requests
    /// that wait for the user; how many workers were running. Stop means stop: nothing the lead asked for before starts
    /// afterwards.
    pub fn stop_all(&self, lead_id: &str) -> Result<u32> {
        // The queue goes first: a slot freed below must not start one of its entries.
        {
            let mut state = self.lock();
            // This entry point is the user's Stop team; shutdown uses shutdown().
            self.discard_worker_rows(lead_id)?;
            // A worker that was admitted and is not running yet (its call is between the user's "allow" and the start of
            // its agent, or a tick picked it) was admitted under the generation that ends here: it never starts.
            state.bump(lead_id);
            let before = state.queue.len();
            state.queue.retain(|q| q.lead_id != lead_id);
            if state.queue.len() != before {
                self.worker_changed.bump();
            }
            // A request that leaves the list without an answer is denied: its waiting call wakes up and says so.
            state.requests.retain(|r| r.lead_id != lead_id);
            self.changed.notify_all();
            // Stopping the team on purpose: asking for the same job again is a new job. A call in flight stays.
            state
                .attempts
                .retain(|t| t.lead_id != lead_id || t.ended.is_none());
        }
        // What the app put to sleep for lack of work is stopped now too: a message does not start it again. This comes
        // first: putting the running workers to sleep takes seconds, and a message in that time must not start one.
        self.forget_idle_sleeps(lead_id);
        let mut lost_changed = false;
        let stopped = self.sleep_workers(lead_id, true, &mut lost_changed);
        self.emit_lost_changed(lost_changed);
        self.emit_changed(lead_id);
        stopped
    }

    /// What the user's "Chạy lại" and "Đổi sang Claude/Codex" do to a worker (S-TEAM-11): the tile asks, not the lead.
    /// - Without an agent the worker goes on where it stopped. It wakes as its user's own wake does, with no limit and no
    ///   budget in the way (a worker its user wakes keeps running while the team is paused), and is told to continue; a
    ///   worker at work gets that line after its turn, as every message does.
    /// - With an agent the worker is put to sleep and stays a sleeping worker of its lead, and a new worker takes its
    ///   place with its task and title, created as the lead's would be: its number, branch and permission mode, the
    ///   limits and the budget. The task is read from the stored transcript, so a worker of an earlier run can be
    ///   switched. The user is answered now: a worker that cannot start at once is refused with the limit that stops
    ///   it, never queued.
    ///
    /// The session that goes on: the worker that was woken, or the new one.
    pub fn retry(&self, worker_id: &str, agent: Option<AgentKind>) -> Result<Session> {
        // Closing: the agents end and keep the state restart recovery needs; nothing may start or change it now.
        if self.is_stopped() {
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        let worker = self.sessions.get(worker_id)?;
        let Some(TeamRole::Worker { lead_id }) = worker.team.clone() else {
            return Err(CoreError::Invalid("not a team worker".into()));
        };
        let lead = self.lead_session(&lead_id)?;
        if worker.mode != SessionMode::Chat {
            return Err(CoreError::Invalid(
                "terminal worker: not supported yet".into(),
            ));
        }
        self.roster(&lead).require_current()?;
        // A second click on the tile, while the first call still works on it, is told so.
        if !self.lock().retrying.insert(worker.id.clone()) {
            return Err(CoreError::Conflict(
                "this worker is already being retried".into(),
            ));
        }
        let _busy = Retrying {
            team: self,
            id: &worker.id,
        };
        let session = match agent {
            None => self
                .chat
                .send(&worker.id, CONTINUE, Vec::new(), false)
                .and_then(|_| self.sessions.get(&worker.id)),
            Some(agent) => self.replace(&lead, &worker, agent),
        };
        // Told whatever came of it: the old worker may sleep although its replacement was refused.
        self.emit_changed(&lead.id);
        session
    }

    /// `retry` with an agent: the worker sleeps and another one does its task.
    fn replace(&self, lead: &Session, old: &Session, agent: AgentKind) -> Result<Session> {
        if agent == AgentKind::Blank {
            return Err(CoreError::Invalid("a worker needs an agent".into()));
        }
        // Everything that can say no does so before the old worker is touched.
        self.check_not_paused(&lead.id)?;
        let project = self.projects.get(&lead.project_id)?;
        let handle = self.handle_of(lead, old);
        let args = CreateWorkerArgs {
            title: clean(&self.title_of(lead, old, handle.as_deref()), false),
            agent,
            task: clean(&self.task_of(&old.id)?, true),
            edit: was_editing(lead, old),
        };
        let generation = self.lock().generation(&lead.id);
        // The old worker stays, asleep and stopped on purpose (a message of the lead does not wake it); its place is free
        // for the new one.
        self.stop_session(&lead.id, &old.id)?;
        if let Some(handle) = &handle {
            // The lead asking for the same job again is a new job.
            self.lock().forget_attempts(&lead.id, handle);
        }
        let reply = self.spawn(lead, &project, args, generation, true)?;
        self.resolve(&lead.id, reply["worker"].as_str().unwrap_or_default())
    }

    /// The task a worker was handed: the first message of the user in its stored transcript, but for the line `retry`
    /// gives a worker that goes on (a worker that never got its task has that line first, and it is no task). The rows
    /// are read from the newest, a page at a time, so the last first message found is the oldest.
    // ponytail: a long transcript is read whole, once, when the user switches a worker; an ascending query would stop at
    // the first message.
    fn task_of(&self, worker_id: &str) -> Result<String> {
        let mut first = None;
        let mut before = None;
        loop {
            let page = self
                .sessions
                .transcript_page(worker_id, before, COUNT_PAGE)?;
            if let Some(text) = page.items.iter().find_map(|item| match &item.event {
                AgentEvent::UserMessage { text, .. } if text != CONTINUE => Some(text.clone()),
                _ => None,
            }) {
                first = Some(text);
            }
            match page.items.first() {
                Some(oldest) if page.has_more => before = Some(oldest.seq),
                _ => break,
            }
        }
        first.ok_or_else(|| CoreError::Invalid("this worker was never given a task".into()))
    }

    /// The handle the lead knows a worker by: this run's, else the number the app put in the worker's name.
    fn handle_of(&self, lead: &Session, worker: &Session) -> Option<String> {
        let known = self.lock().teams.get(&lead.id).and_then(|team| {
            team.workers
                .iter()
                .find(|(_, id)| **id == worker.id)
                .map(|(handle, _)| handle.clone())
        });
        known.or_else(|| title_number(&worker.title, &lead.creature).map(|n| format!("w{n}")))
    }

    /// The title the lead gave a worker: this run remembers it; after a restart what is left of it is the slug in the
    /// worker's branch; a worker with neither keeps its name.
    fn title_of(&self, lead: &Session, worker: &Session, handle: Option<&str>) -> String {
        handle
            .and_then(|handle| self.lock().teams.get(&lead.id)?.titles.get(handle).cloned())
            .or_else(|| branch_title(&worker.worktree.as_ref()?.branch, &lead.creature))
            .unwrap_or_else(|| worker.title.clone())
    }

    /// The workers of the lead that the app ended for lack of work count as stopped on purpose from now on.
    fn forget_idle_sleeps(&self, lead_id: &str) {
        match self.workers_of(lead_id) {
            Ok(workers) => {
                for worker in workers {
                    if self.chat.clear_idle_sleep(&worker.id) {
                        self.worker_changed.bump();
                    }
                }
            }
            Err(error) => {
                tracing::warn!(%error, "the workers of a stopped team could not be listed")
            }
        }
    }

    /// Puts every running worker of the lead to sleep; its history stays. How many were running. A worker that cannot be
    /// put to sleep does not keep the others running: the first failure is returned after every one was tried. With
    /// `on_purpose` (the user stops the team) each worker is looked at and put to sleep under its own lock, and one the
    /// app had put to sleep for lack of work is stopped too: a message does not start it. The pause of the budget leaves
    /// those alone, so that they start again when the budget is raised.
    fn sleep_workers(
        &self,
        lead_id: &str,
        on_purpose: bool,
        lost_changed: &mut bool,
    ) -> Result<u32> {
        let mut slept = 0;
        let mut failure = None;
        for worker in self.workers_of(lead_id)? {
            let was_running = if worker.mode == SessionMode::Terminal {
                let terminal = self.terminal()?;
                let running = terminal.is_running(&worker.id);
                if running || on_purpose {
                    if on_purpose {
                        terminal
                            .sleep_for_team_stop(&worker.id, lost_changed)
                            .map(|_| running)
                    } else {
                        terminal.sleep_automatically(&worker.id).map(|_| running)
                    }
                } else {
                    Ok(false)
                }
            } else if on_purpose {
                let running = self.chat.is_running(&worker.id);
                self.stop_session_rows(lead_id, &worker.id).map(|changed| {
                    *lost_changed |= changed;
                    running
                })
            } else if self.sessions.is_running(&worker.id) {
                self.chat.sleep(&worker.id).map(|_| true)
            } else {
                Ok(false)
            };
            match was_running {
                Ok(running) => {
                    slept += u32::from(running);
                }
                Err(error) => failure = failure.or(Some(error)),
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(slept),
        }
    }

    /// What the team service does every few seconds: counts the tokens against the budgets, ends the process of the
    /// workers that stayed idle after their turn, and starts the queued workers the limits now allow.
    pub fn tick(&self) -> Result<()> {
        // Closing: the agents end and keep the state restart recovery needs; nothing may change it now.
        if self.is_stopped() {
            return Ok(());
        }
        // A part that fails does not keep the others from running.
        if let Err(error) = self.watch_budgets() {
            tracing::warn!(%error, "team budgets could not be checked");
        }
        if let Err(error) = self.sleep_idle_workers() {
            tracing::warn!(%error, "idle team workers could not be put to sleep");
        }
        self.drain()
    }

    /// Looks at the token budget of every team that is at work (S-TEAM-11). The lead hears once that its team used 80%,
    /// and once that it used all of it; at the step to all of it every running worker sleeps, once. The pause keeps the
    /// app from starting or waking workers, it does not take back a worker whose user woke it. Raising the budget
    /// unpauses the team at once: what is remembered is only what was said, never whether it is paused.
    fn watch_budgets(&self) -> Result<()> {
        let mut leads = self.running_workers()?;
        leads.extend(self.lock().live.iter().cloned());
        leads.sort();
        leads.dedup();
        // A team that cannot be looked at does not keep the others from it.
        for lead_id in leads {
            let _budget = self
                .budget_gate
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let result = self
                .budget_for(&lead_id)
                .and_then(|budget| self.watch_budget(&lead_id, budget, true));
            if let Err(error) = result {
                tracing::warn!(%error, "the budget of a team could not be checked");
            }
        }
        Ok(())
    }

    fn watch_budget(&self, lead_id: &str, budget: u64, publish: bool) -> Result<()> {
        // When disabled, only changes to the budget itself require a refresh.
        let used = if budget == 0 {
            0
        } else {
            self.tokens_used(lead_id)?
        };
        let level = budget_level(used, budget);
        let (rising, shown, pause_changed) = {
            let mut state = self.lock();
            let heard = state.budgets.entry(lead_id.to_owned()).or_default();
            let rising = (level > heard.told).then_some(level);
            if level < heard.told {
                // The budget was raised: each step is told again when it is reached again.
                heard.told = level;
            }
            let previous = std::mem::replace(&mut heard.shown, (budget, used));
            let pause_changed = (budget_level(previous.1, previous.0) == 2) != (level == 2);
            (rising, previous != (budget, used), pause_changed)
        };
        if pause_changed {
            self.worker_changed.bump();
        }
        // The step to the whole budget is only said, and remembered, once every worker sleeps: a failure is tried again.
        let slept = match rising {
            Some(2) => self.sleep_workers(lead_id, false, &mut false),
            _ => Ok(0),
        };
        let told = rising.filter(|_| slept.is_ok());
        if let Some(level) = told {
            self.lock()
                .budgets
                .entry(lead_id.to_owned())
                .or_default()
                .told = level;
            let text = if level == 1 { BUDGET_80 } else { BUDGET_PAUSED };
            if let Err(error) = self
                .sessions
                .append_event(lead_id, AgentEvent::Notice { text: text.into() })
            {
                tracing::debug!(%error, "cannot tell the lead's session");
            }
        }
        if publish && (told.is_some() || shown || matches!(slept, Ok(n) if n > 0)) {
            self.emit_changed(lead_id);
        }
        slept.map(|_| ())
    }

    /// S-TEAM-9: a worker that finished its turn or failed, with no message waiting for it, ends its process after the
    /// idle time; its history stays, and so does its error. The time is counted from the first look that finds the
    /// worker so, and starts again whenever its session changes.
    fn sleep_idle_workers(&self) -> Result<()> {
        let idle_for = self.timing().idle_sleep;
        let sessions = self.sessions.list()?;
        let existing: HashSet<String> = sessions.iter().map(|s| s.id.clone()).collect();
        // Check against the database so a lead created during this sweep keeps its override.
        crate::db::sessions::forget_deleted_team_budgets(&self.sessions.db.conn())?;
        let mut finished = Vec::new();
        for worker in sessions {
            let idle = matches!(worker.team, Some(TeamRole::Worker { .. }))
                && matches!(
                    worker.state,
                    SessionState::WaitingInput | SessionState::Done | SessionState::Error
                )
                && self.sessions.is_running(&worker.id);
            if !idle {
                continue;
            }
            match self.chat.queued(&worker.id) {
                Ok(queued) if queued.is_empty() => finished.push(worker),
                Ok(_) => {}
                Err(error) => tracing::debug!(%error, "cannot read what waits for a worker"),
            }
        }
        let due: Vec<Session> = {
            let now = Instant::now();
            let mut state = self.lock();
            // The sweep for what is remembered about sessions that were deleted: it has just read them all.
            state.forget_gone(&existing);
            state
                .idle
                .retain(|id, _| finished.iter().any(|worker| &worker.id == id));
            finished
                .into_iter()
                .filter(|worker| {
                    let since = state
                        .idle
                        .entry(worker.id.clone())
                        .or_insert_with(|| (worker.updated_at.clone(), now));
                    if since.0 != worker.updated_at {
                        *since = (worker.updated_at.clone(), now);
                    }
                    now.duration_since(since.1) >= idle_for
                })
                .collect()
        };
        let mut leads = Vec::new();
        for worker in due {
            // One worker that cannot be put to sleep does not keep the others awake.
            match self.sleep_if_idle(&worker.id, &worker.updated_at) {
                Ok(true) => {
                    self.lock().idle.remove(&worker.id);
                    if let Some(TeamRole::Worker { lead_id }) = worker.team {
                        leads.push(lead_id);
                    }
                }
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, "an idle team worker could not be put to sleep")
                }
            }
        }
        leads.sort();
        leads.dedup();
        for lead_id in leads {
            self.emit_changed(&lead_id);
        }
        Ok(())
    }

    /// Ends the process of a worker that is still idle, as it was when its idle time was measured (`seen` is the session's
    /// `updated_at` then): looked at once more where nothing else can send to the worker or end it, so that a message
    /// that arrives now, or a turn that began and ended in between, is not lost to the sleep. A worker in error keeps its
    /// state and its error: only its process ends.
    fn sleep_if_idle(&self, id: &str, seen: &str) -> Result<bool> {
        let mut slept = false;
        let terminal = self.sessions.get(id)?.mode == SessionMode::Terminal;
        let mut prepare = || {
            let worker = self.sessions.get(id)?;
            slept = worker.updated_at == seen
                && matches!(
                    worker.state,
                    SessionState::WaitingInput | SessionState::Done | SessionState::Error
                )
                && (terminal || self.chat.queued(id)?.is_empty())
                && !self.lock().delivering.contains(id);
            if slept && worker.state != SessionState::Error {
                self.sessions.set_state_input(id, StateInput::Slept)?;
            }
            Ok(slept)
        };
        if terminal {
            self.terminal()?.sleep_if(id, &mut prepare)?;
        } else {
            self.chat.sleep_if(id, &mut prepare)?;
        }
        Ok(slept)
    }

    /// Starts what the limits now allow of the queued workers, oldest first.
    fn drain(&self) -> Result<()> {
        // Explicit restore/discard owns the saved work until all its stages finish.
        let Ok(_restore) = self.restore_gate.try_lock() else {
            return Ok(());
        };
        self.drain_for(None).map(|_| ())
    }

    fn drain_for(&self, lead_id: Option<&str>) -> Result<HashMap<String, bool>> {
        let mut lost_changed = false;
        let result = self.drain_rows(lead_id, &mut lost_changed);
        self.emit_lost_changed(lost_changed);
        result
    }

    fn drain_rows(
        &self,
        lead_id: Option<&str>,
        lost_changed: &mut bool,
    ) -> Result<HashMap<String, bool>> {
        let mut results = HashMap::new();
        while let Some((job, reservation, claim, permits)) = self.pick_for(lead_id)? {
            self.point("picked", &job.queue_id);
            let lead_id = job.lead_id.clone();
            let result = self.start_job_rows(&job, reservation, &claim, &permits, lost_changed);
            // S-UB-8: a hold that began after the pick keeps the job, in its place, for the release.
            let held =
                matches!(&result, Err(CoreError::Conflict(key)) if key == "host_maintenance");
            let paused = matches!(&result, Err(CoreError::Invalid(text)) if text == PAUSED);
            let roster_blocked =
                matches!(&result, Err(CoreError::Conflict(text)) if text == ROSTER_NOT_CURRENT);
            // The slot-free path only hands off to the runtime it observed. A new
            // pick must pass admission if that runtime disappeared meanwhile.
            if held
                || paused
                || roster_blocked
                || claim.handoff_only
                    && matches!(&result, Err(CoreError::Conflict(text)) if text == RUNTIME_GONE)
                    && claim.owns()
                    && self.still_wanted(&job)
            {
                if let Some(queued) = self
                    .lock()
                    .queue
                    .iter_mut()
                    .find(|q| q.queue_id == job.queue_id)
                {
                    queued.starting = false;
                }
                drop(claim);
                if paused || roster_blocked {
                    continue;
                }
                if held {
                    if let Ok(lead) = self.sessions.get(&lead_id) {
                        self.retry_after_release(&lead.host_id);
                    }
                }
                break;
            }
            if matches!(result, Ok(true)) {
                self.point("handed_off", &job.queue_id);
            }
            results.insert(job.queue_id.clone(), result.is_ok());
            {
                let mut state = self.lock();
                let before = state.queue.len();
                state.queue.retain(|q| q.queue_id != job.queue_id);
                if state.queue.len() != before {
                    self.worker_changed.bump();
                }
            }
            match result {
                Ok(true) => claim.finish(),
                Ok(false) => claim.keep(),
                Err(CoreError::Conflict(ref text)) if text == USER_STOPPED => claim.cancel()?,
                Err(error) => {
                    if !matches!(&error, CoreError::Conflict(text) if text == STOPPED) {
                        self.start_failed(&job, &error);
                    }
                }
            }
            self.emit_changed(&lead_id);
        }
        Ok(results)
    }

    /// A terminal task whose Enter went out. By id and mark, not owner, as [`Claim::unmark_handoff`]: the tracker (and so
    /// its claim) may be gone by now.
    pub(crate) fn acknowledge_worker(&self, queue_id: &str) {
        self.point("acknowledging", queue_id);
        let result = (|| -> rusqlite::Result<()> {
            let conn = self.sessions.db.conn();
            let marked = "id=?1 AND COALESCE(json_extract(payload,'$.handoff_started'),0)<>0";
            conn.execute(&format!("UPDATE team_pending SET payload=json_set(payload,'$.delivery_completed',json('true')) WHERE {marked}"), [queue_id])?;
            conn.execute(
                &format!("DELETE FROM team_pending WHERE {marked}"),
                [queue_id],
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(code = ?error.sqlite_error_code(), "cannot acknowledge team worker");
        }
    }

    pub(crate) fn release_worker(&self, queue_id: &str, owner: &str) {
        drop(Claim {
            team: self,
            id: queue_id.into(),
            owner: owner.into(),
            done: false,
            handoff_only: false,
        });
    }

    /// The gate of a task's paste: the first byte of the task may reach the agent from here on, so it is marked (at most
    /// once), in one conditional update.
    pub(crate) fn terminal_handoff(
        &self,
        queue_id: &str,
        owner: &str,
        worker_id: &str,
    ) -> Result<()> {
        let claim = Claim {
            team: self,
            id: queue_id.into(),
            owner: owner.into(),
            done: true,
            handoff_only: false,
        };
        if !claim.mark_handoff(worker_id)? {
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        Ok(())
    }

    /// Drains again when the host's maintenance hold ends (S-UB-8).
    fn retry_after_release(&self, host_id: &str) {
        let weak = self.weak_self.clone();
        crate::hosts::maintenance::on_release(host_id, move || {
            if let Some(team) = weak.upgrade() {
                let retry = team.clone();
                let task = team.rt.spawn_blocking(move || {
                    let _ = retry.drain();
                });
                #[cfg(test)]
                team.release_retries.lock().unwrap().push(task);
                #[cfg(not(test))]
                drop(task);
            }
        });
    }

    /// A paste that put no byte in the terminal: the task was not handed off (`Claim::unmark_handoff`).
    pub(crate) fn terminal_unsent(&self, queue_id: &str) {
        Claim {
            team: self,
            id: queue_id.into(),
            owner: String::new(),
            done: true,
            handoff_only: false,
        }
        .unmark_handoff();
    }

    /// The gate of a task's Enter: the task (pasted, so marked) is still this tracker's.
    pub(crate) fn terminal_enter(&self, queue_id: &str, owner: &str) -> Result<()> {
        let claim = Claim {
            team: self,
            id: queue_id.into(),
            owner: owner.into(),
            done: true,
            handoff_only: false,
        };
        if !claim.owns() {
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        Ok(())
    }

    pub(crate) fn stop_terminal_worker(&self, id: &str) -> Result<bool> {
        let mut state = self.lock();
        let mut conn = self.sessions.db.conn();
        let tx = conn.transaction()?;
        mark_user_stopped(&tx, id)?;
        tx.execute("DELETE FROM team_pending WHERE kind='worker' AND (worker_id=?1 OR json_extract(payload,'$.restore_session')=?1)", [id])?;
        let changed = clear_worker_lost(&tx, id)?;
        tx.commit()?;
        let before = state.queue.len();
        state
            .queue
            .retain(|q| q.restore_session.as_deref() != Some(id));
        if state.queue.len() != before {
            self.worker_changed.bump();
        }
        Ok(changed)
    }

    fn discard_worker_rows(&self, lead_id: &str) -> Result<()> {
        self.sessions.db.conn().execute(
            "DELETE FROM team_pending WHERE kind='worker' AND lead_id=?1",
            [lead_id],
        )?;
        Ok(())
    }

    /// Explicit stop/replace of a lead cancels its queued work. Shutdown and
    /// unexpected exit retain it and never enter this path.
    pub(crate) fn user_stopped_lead(&self, lead_id: &str) -> Result<()> {
        if !self.is_stopped() && self.sessions.get(lead_id)?.team == Some(TeamRole::Lead) {
            let mut state = self.lock();
            self.discard_worker_rows(lead_id)?;
            state.clear_lead(lead_id);
            self.changed.notify_all();
            self.worker_changed.bump();
        }
        Ok(())
    }

    /// The app is closing: nothing new starts, every waiting call is released as denied, the endpoint goes.
    pub fn shutdown(&self) {
        self.stopped.store(true, Ordering::Release);
        for profile in self.tokens.drain_status_profiles() {
            launch::remove_dir(profile.parent().expect("status profile directory"));
        }
        self.worker_changed.bump();
        hooks::cancel_all(self);
        {
            let mut state = self.lock();
            state.requests.clear();
            state.answers.clear();
            // App shutdown is not cancellation: keep team_pending for restore.
            state.queue.clear();
            self.changed.notify_all();
        }
        if let Some(ticker) = self
            .ticker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            ticker.abort();
        }
        // A handler that is running ends on its own: it was woken above.
        if let Some(server) = self
            .server
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            server.shutdown();
        }
    }

    /// Tells the UI the lead's team changed. Never called with `State` held: it reads the team again.
    fn emit_changed(&self, lead_id: &str) {
        match self.view(lead_id) {
            Ok(view) => self.sink.emit(CoreEvent::TeamChanged(view)),
            Err(error) => tracing::debug!(%error, "no team view to report"),
        }
    }

    pub(crate) fn emit_lost_changed(&self, changed: bool) {
        if changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
    }

    /// A team lead, whether its agent runs or not.
    fn lead_session(&self, lead_id: &str) -> Result<Session> {
        let lead = self.sessions.get(lead_id)?;
        if lead.team != Some(TeamRole::Lead) {
            return Err(CoreError::Invalid("not a team lead".into()));
        }
        Ok(lead)
    }

    /// The lead of a call: a team lead whose agent runs with a token.
    fn live_lead(&self, lead_id: &str) -> Result<Session> {
        let lead = self.lead_session(lead_id)?;
        if !self.lock().live.contains(lead_id) {
            return Err(CoreError::Invalid("the team lead is not running".into()));
        }
        Ok(lead)
    }

    /// The lead of every running team worker.
    fn running_workers(&self) -> Result<Vec<String>> {
        Ok(self
            .sessions
            .list()?
            .into_iter()
            .filter_map(|s| match s.team {
                Some(TeamRole::Worker { lead_id }) if self.sessions.is_running(&s.id) => {
                    Some(lead_id)
                }
                _ => None,
            })
            .collect())
    }

    /// The sessions of the lead's workers: those of this run and of the runs before.
    fn workers_of(&self, lead_id: &str) -> Result<Vec<Session>> {
        Ok(self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| matches!(&s.team, Some(TeamRole::Worker { lead_id: l }) if l == lead_id))
            .collect())
    }

    /// The tokens the team of this lead used (S-TEAM-11): what every finished turn of the lead and of its workers
    /// reported, input and output. Each session is read from where the last look ended, so a look at a session with
    /// nothing new costs one row.
    fn tokens_used(&self, lead_id: &str) -> Result<u64> {
        use crate::db::sessions::{count_tokens, removed_worker_tokens};

        let mut state = self.lock();
        // Read active and removed workers under one connection guard so a deletion cannot move
        // spending between the two reads.
        let conn = self.sessions.db.conn();
        let mut ids = conn
            .prepare("SELECT id FROM sessions WHERE team_lead_id=?1 AND team_role='worker'")?
            .query_map([lead_id], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.push(lead_id.to_owned());
        let mut total = removed_worker_tokens(&conn, lead_id)?;
        for id in ids {
            let seen = state.counted.get(&id).copied().unwrap_or_default();
            let counted = count_tokens(&conn, &id, seen)?;
            if counted.seq > seen.seq {
                state.counted.insert(id, counted);
            }
            total = total.saturating_add(counted.tokens);
        }
        Ok(total)
    }

    /// Whether the team's token budget is used up (S-TEAM-11). A budget of 0 is off.
    fn is_paused(&self, lead_id: &str, budget: u64) -> Result<bool> {
        Ok(budget > 0 && self.tokens_used(lead_id)? >= budget)
    }

    /// A team whose budget is used up starts no worker until the user raises the budget.
    fn check_not_paused(&self, lead_id: &str) -> Result<()> {
        let budget = self.budget_for(lead_id)?;
        if self.is_paused(lead_id, budget)? {
            return Err(CoreError::Invalid(PAUSED.into()));
        }
        Ok(())
    }

    fn lock_start_budget(&self, lead_id: &str) -> Result<MutexGuard<'_, ()>> {
        let start = self
            .budget_start_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.check_not_paused(lead_id)?;
        Ok(start)
    }

    /// What `team_wait` tells of a worker that is not at work, `None` while there is nothing to tell. With `only_news` a
    /// worker the lead was told of already, and that did nothing since, is not told again: it is news when its word
    /// changed or when it has a newer turn, error or question than the last one the lead was told of. What a look found
    /// is remembered, so that the next look at an unchanged worker reads one row of its transcript and no more.
    fn report(
        &self,
        lead_id: &str,
        generation: u64,
        member: &mut Member,
        only_news: bool,
        settle: &mut WaitSettle,
    ) -> Result<WorkerReport> {
        use crate::db::sessions as queries;

        let Place::Started(session) = &mut member.place else {
            return Ok(WorkerReport::Pending);
        };
        let (before, delivering) = {
            let state = self.lock();
            let before = state
                .ledgers
                .get(lead_id)
                .and_then(|ledger| ledger.reported.get(&session.id))
                .cloned();
            (before, state.delivering.contains(&session.id))
        };
        let idle_slept = !delivering && self.chat.idle_slept(&session.id);
        let (word, items, open_request, seq) = {
            let mut conn = self.sessions.db.conn();
            let tx = conn.transaction()?;
            let current = match queries::get(&tx, &session.id) {
                Ok(current) => current,
                Err(CoreError::NotFound(_)) => return Ok(WorkerReport::Gone),
                Err(error) => return Err(error),
            };
            if !matches!(current.team, Some(TeamRole::Worker { lead_id: owner }) if owner == lead_id)
            {
                return Ok(WorkerReport::Gone);
            }
            session.state = Self::worker_state(current.state, delivering, || idle_slept);
            let word = wait::lead_state(session.state);
            if word == "running" {
                return Ok(WorkerReport::Pending);
            }
            let seq = queries::transcript_end(&tx, &session.id)?.unwrap_or(0);
            if only_news
                && before
                    .as_ref()
                    .is_some_and(|told| told.word == word && told.seq == seq)
            {
                return Ok(WorkerReport::Pending);
            }
            let items = queries::transcript_page(&tx, &session.id, None, 200)?.items;
            let open_request = if session.state == SessionState::NeedsPermission {
                queries::latest_open_request(&tx, &session.id)?
            } else {
                None
            };
            (word, items, open_request, seq)
        };
        let found = Self::news_of(&items);
        let request = open_request
            .as_ref()
            .map(|open| (open.request_id.clone(), open.tool.is_some()));
        let fresh = before
            .as_ref()
            .is_none_or(|told| told.word != word || found > told.news || request != told.request);
        let news = found.max(before.as_ref().map_or(0, |told| told.news));
        let told = Told {
            word,
            news,
            seq,
            request,
        };
        if only_news && !fresh {
            self.remember(lead_id, generation, &session.id, Some(before), told);
            return Ok(WorkerReport::Pending);
        }
        if items.last().is_some_and(|item| {
            item.seq == seq && matches!(item.event, AgentEvent::TurnCompleted { .. })
        }) && settle.pending(&session.id, seq)
        {
            return Ok(WorkerReport::Pending);
        }
        let result =
            wait::wait_report(&member.handle, session.state, &items, open_request.as_ref());
        // Another call of this lead may have told it since `before` was read: of two calls only one tells each news.
        if !self.remember(
            lead_id,
            generation,
            &session.id,
            only_news.then_some(before),
            told,
        ) {
            return Ok(WorkerReport::Pending);
        }
        Ok(WorkerReport::Ready(result))
    }

    /// The newest turn or error in the report window (0 if it has none).
    fn news_of(items: &[crate::model::TranscriptItem]) -> i64 {
        items
            .iter()
            .rev()
            .find(|item| {
                matches!(
                    item.event,
                    AgentEvent::TurnCompleted { .. } | AgentEvent::Error { .. }
                )
            })
            .map_or(0, |item| item.seq)
    }

    /// Keeps what the lead was told of a worker, unless the lead's agent was replaced (or its team stopped) since the call
    /// began: then the next agent is told again, which is better than never. With `expected` (what the ledger held when
    /// the call looked at the worker) nothing is kept, and `false` is returned, if another call of the lead wrote it since.
    fn remember(
        &self,
        lead_id: &str,
        generation: u64,
        worker_id: &str,
        expected: Option<Option<Told>>,
        told: Told,
    ) -> bool {
        let mut state = self.lock();
        let ledger = state.ledger(lead_id);
        if ledger.generation != generation {
            return true;
        }
        if expected.is_some_and(|expected| ledger.reported.get(worker_id) != expected.as_ref()) {
            return false;
        }
        ledger.reported.insert(worker_id.to_owned(), told);
        true
    }

    /// The workers of the lead, queued and started, by number: what the lead may address, and no one else's (S-TEAM-5).
    fn roster(&self, lead: &Session) -> Roster {
        let sessions = crate::db::sessions::team_workers(&self.sessions.db.conn(), &lead.id);
        let sessions = match sessions {
            Ok(sessions) => sessions,
            Err(error) => {
                tracing::debug!(code = ?error.code(), "team roster read failed");
                return Roster {
                    state: RosterState::Unavailable,
                    members: Vec::new(),
                    worker_ids: Vec::new(),
                };
            }
        };
        let (handles, titles, delivering, queued) = {
            let state = self.lock();
            let team = state.teams.get(&lead.id);
            (
                team.map(|t| t.workers.clone()).unwrap_or_default(),
                team.map(|t| t.titles.clone()).unwrap_or_default(),
                state.delivering.clone(),
                state
                    .queue
                    .iter()
                    .enumerate()
                    .filter(|(_, q)| q.lead_id == lead.id)
                    .map(|(at, q)| (q.n, q.title.clone(), q.agent, at + 1))
                    .collect::<Vec<_>>(),
            )
        };
        let worker_ids = sessions.iter().map(|session| session.id.clone()).collect();
        let mut state = RosterState::Current;
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        for mut session in sessions {
            // This run's handle, else the number the app put in the worker's name.
            let n = handles
                .iter()
                .find(|(_, id)| **id == session.id)
                .and_then(|(handle, _)| handle.strip_prefix('w')?.parse().ok())
                .or_else(|| title_number(&session.title, &lead.creature));
            // A renamed worker still counts toward capacity even without an addressable handle.
            let Some(n) = n else {
                continue;
            };
            if !seen.insert(n) {
                state = RosterState::Incomplete;
                continue;
            }
            let handle = format!("w{n}");
            // A worker that has not been handed its task is still starting to the lead, whatever its terminal says
            // meanwhile: except that it needs the user (a Codex that never says idle shows its prompt, T27), which the
            // lead must hear of too.
            session.state =
                Self::worker_state(session.state, delivering.contains(&session.id), || {
                    self.chat.idle_slept(&session.id)
                });
            members.push(Member {
                n,
                title: titles
                    .get(&handle)
                    .cloned()
                    .unwrap_or_else(|| session.title.clone()),
                agent: session.agent,
                handle,
                place: Place::Started(Box::new(session)),
            });
        }
        for (n, title, agent, position) in queued {
            // An entry being started already has its session: it is one worker.
            if seen.insert(n) {
                members.push(Member {
                    n,
                    handle: format!("w{n}"),
                    title,
                    agent,
                    place: Place::Queued(position),
                });
            }
        }
        members.sort_by_key(|m| m.n);
        Roster {
            state,
            members,
            worker_ids,
        }
    }

    fn worker_state(
        state: SessionState,
        delivering: bool,
        idle_slept: impl FnOnce() -> bool,
    ) -> SessionState {
        if delivering && state != SessionState::NeedsPermission {
            SessionState::Starting
        } else if !delivering && state == SessionState::Sleeping && idle_slept() {
            // The app ended its process for lack of work. A message starts it again.
            SessionState::Done
        } else {
            state
        }
    }

    /// The worker `w<n>` of this lead and of no other lead (S-TEAM-5).
    fn resolve(&self, lead_id: &str, handle: &str) -> Result<Session> {
        let unknown = || CoreError::Invalid(format!("no such worker: {handle}"));
        let number: u32 = handle
            .strip_prefix('w')
            .and_then(|n| n.parse().ok())
            .ok_or_else(unknown)?;
        let known = self
            .lock()
            .teams
            .get(lead_id)
            .and_then(|team| team.workers.get(handle).cloned());
        let lead = self.sessions.get(lead_id)?;
        let owned =
            |s: &Session| matches!(&s.team, Some(TeamRole::Worker { lead_id: l }) if l == lead_id);
        let found = known
            .and_then(|id| self.sessions.get(&id).ok())
            .filter(owned);
        // After a restart the registry is empty: the app named the worker `<creature>-w<n>`.
        let name = launch::worker_name(&lead.creature, number);
        found
            .or_else(|| {
                self.sessions
                    .list()
                    .ok()?
                    .into_iter()
                    .find(|s| owned(s) && s.title == name)
            })
            .ok_or_else(unknown)
    }

    fn begin(&self, lead_id: &str, a: &CreateWorkerArgs) -> Begin {
        let mut state = self.lock();
        let now = Instant::now();
        state.attempts.retain(|t| match t.ended {
            Some(ended) => now.duration_since(ended) < RETRY_WINDOW,
            None => true,
        });
        let same = |t: &Attempt| {
            t.lead_id == lead_id
                && t.title == a.title
                && t.agent == a.agent
                && t.edit == a.edit
                && t.task == a.task
        };
        // A call that failed does not count: asking again after a refusal asks again.
        if let Some(at) = state
            .attempts
            .iter()
            .position(|t| same(t) && !matches!(t.outcome, Some(Err(_))))
        {
            match state.attempts[at].outcome.clone() {
                None => return Begin::Attach(state.attempts[at].id),
                Some(Ok(handle)) if state.knows(lead_id, &handle) => {
                    return Begin::Reuse(state.reply_for(lead_id, &handle));
                }
                // Its worker is gone (the lead ended while it was queued): this is a new job.
                _ => {
                    state.attempts.remove(at);
                }
            }
        }
        let id = state.next_attempt;
        state.next_attempt += 1;
        state.attempts.push(Attempt {
            id,
            lead_id: lead_id.into(),
            title: a.title.clone(),
            agent: a.agent,
            edit: a.edit,
            task: a.task.clone(),
            outcome: None,
            ended: None,
        });
        // A lead keeps only so many calls. A call still in flight is needed. Of the others a failed one goes first (a
        // repeat of it is never matched), then the one that ended earliest.
        if state
            .attempts
            .iter()
            .filter(|t| t.lead_id == lead_id)
            .count()
            > MAX_ATTEMPTS
        {
            let evicted = state
                .attempts
                .iter()
                .enumerate()
                .filter(|(_, t)| t.lead_id == lead_id && t.ended.is_some())
                .min_by_key(|(_, t)| (!matches!(t.outcome, Some(Err(_))), t.ended))
                .map(|(at, _)| at);
            if let Some(at) = evicted {
                state.attempts.remove(at);
            }
        }
        Begin::Own(id)
    }

    fn end(&self, id: u64, result: &Result<Value>) {
        let outcome = match result {
            Ok(reply) => Ok(reply["worker"].as_str().unwrap_or_default().to_owned()),
            Err(error) => Err(error.to_string()),
        };
        let mut state = self.lock();
        if let Some(t) = state.attempts.iter_mut().find(|t| t.id == id) {
            if outcome.is_err() {
                // Only what a repeated call needs to find is kept: a failed call is never repeated for.
                t.title.clear();
                t.task.clear();
            }
            t.outcome = Some(outcome);
            t.ended = Some(Instant::now());
        }
        self.changed.notify_all();
    }

    /// A repeated call waits for the call in flight and answers what it answered.
    fn attached(&self, lead_id: &str, id: u64) -> Result<Value> {
        let _place = self.wait_place(lead_id)?;
        let deadline = Instant::now() + self.confirm_wait() + ATTACH_GRACE;
        let mut state = self.lock();
        loop {
            match state.attempts.iter().find(|t| t.id == id) {
                None => return Err(CoreError::Invalid(DENIED.into())),
                Some(t) => match &t.outcome {
                    Some(Ok(handle)) => return Ok(state.reply_for(lead_id, handle)),
                    Some(Err(text)) => return Err(CoreError::Invalid(text.clone())),
                    None => {}
                },
            }
            let now = Instant::now();
            if self.is_stopped() || now >= deadline {
                return Err(CoreError::Invalid(DENIED.into()));
            }
            state = self
                .changed
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// S-TEAM-7: asks the user and blocks until the answer, the timeout, or the end of the lead. Only an answer of
    /// allow, to a lead that still runs, returns `Ok`.
    fn confirm(&self, lead_id: &str, a: &CreateWorkerArgs) -> Result<()> {
        // The user just said no to this lead: it is not asked about again for a while.
        let cooling = self
            .lock()
            .cooldown
            .get(lead_id)
            .is_some_and(|until| Instant::now() < *until);
        if cooling {
            return Err(CoreError::Invalid(DENIED.into()));
        }
        let _place = self.wait_place(lead_id)?;
        let request_id = new_id();
        {
            let mut state = self.lock();
            // The lead may have ended since the call began: nobody is left to ask for.
            if !state.live.contains(lead_id) {
                return Err(CoreError::Invalid(DENIED.into()));
            }
            state.requests.push(SpawnRequest {
                request_id: request_id.clone(),
                lead_id: lead_id.into(),
                title: a.title.clone(),
                agent: a.agent,
                edit: a.edit,
                task: a.task.clone(),
            });
        }
        self.emit_changed(lead_id);
        let deadline = Instant::now() + self.confirm_wait();
        let (allowed, withdrew) = {
            let mut state = self.lock();
            loop {
                if let Some(allow) = state.answers.remove(&request_id) {
                    break (allow, false);
                }
                if !state.requests.iter().any(|r| r.request_id == request_id) {
                    break (false, false);
                }
                let now = Instant::now();
                if self.is_stopped() || now >= deadline {
                    state.requests.retain(|r| r.request_id != request_id);
                    break (false, true);
                }
                state = self
                    .changed
                    .wait_timeout(state, deadline - now)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        };
        if withdrew {
            self.emit_changed(lead_id);
        }
        // An answer can arrive just as the lead ends: the wait resumes, but the lead is gone.
        if allowed && !self.is_stopped() && self.lock().live.contains(lead_id) {
            Ok(())
        } else {
            Err(CoreError::Invalid(DENIED.into()))
        }
    }

    /// The first number `n` for which neither the branch `team/<creature>/<n>-...` nor the worker name
    /// `<creature>-w<n>` exists: creature names come back after a lead is deleted, and its workers keep their branches.
    fn pick_number(&self, lead: &Session, repo: Option<&Repo>) -> Result<u32> {
        let mut used = HashSet::new();
        if let Some(repo) = repo {
            for branch in worktree::list_branches(repo.local_path()?)? {
                used.extend(branch_number(&branch, &lead.creature));
            }
        }
        for session in self.sessions.list()? {
            if session.project_id == lead.project_id {
                used.extend(title_number(&session.title, &lead.creature));
            }
        }
        let mut state = self.lock();
        let team = state.teams.entry(lead.id.clone()).or_default();
        let n = (1u32..)
            .find(|n| !used.contains(n) && !team.numbers.contains(n))
            .expect("fewer than u32::MAX numbers are taken");
        team.numbers.insert(n);
        Ok(n)
    }

    /// The limits for one more worker of this lead, as of now. The reservations are read before the running workers:
    /// a worker that starts in between is counted twice, never not at all.
    fn load(&self, lead_id: &str, probe: &Path) -> Result<Load> {
        let (free_ram_mb, free_disk_gb) = (admit::free_ram_mb(), admit::free_disk_gb(probe));
        let high_cpu = self
            .sessions
            .get(lead_id)
            .ok()
            .and_then(|lead| self.high_cpu_of(&lead));
        let reserved = self.lock().starting.clone();
        let running = self.running_workers()?;
        Ok(Load {
            running_global: running.len() as u32 + reserved.values().sum::<u32>(),
            running_for_lead: running.iter().filter(|l| l.as_str() == lead_id).count() as u32
                + reserved.get(lead_id).copied().unwrap_or(0),
            terminals_open: 0,
            free_ram_mb,
            free_disk_gb,
            high_cpu,
        })
    }

    fn reserve(&self, lead_id: &str) -> Held<'_> {
        *self.lock().starting.entry(lead_id.into()).or_default() += 1;
        Held {
            team: self,
            lead_id: lead_id.into(),
            count: Count::Starting,
        }
    }

    /// The leave to start a worker the app put to sleep for lack of work, for the message that wakes it (S-TEAM-9). The
    /// worker takes a place among the limits as a new one would (its team's, the app's, memory and disk), and the budget
    /// must allow it. What was stopped on purpose is not started. The place is taken before the gate is let go, so that
    /// two messages cannot both take the last one; the caller keeps it until the agent runs. Called by the runtime with
    /// the session's operation lock held, so it takes no lock of that session.
    fn admit_wake(&self, lead: &Session, worker: &str, session: &Session) -> Result<Held<'_>> {
        if self.is_stopped() {
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        if is_user_stopped(&self.sessions.db.conn(), &session.id)?
            || !self.chat.idle_slept(&session.id)
        {
            return Err(CoreError::Invalid(format!("worker {worker} is stopped")));
        }
        self.check_not_paused(&lead.id)?;
        let settings = self.settings.get()?;
        let project = self.projects.get(&lead.project_id)?;
        let probe = probe_path(&settings, &project, lead)?;
        let _gate = self.gate();
        let load = self.load(&lead.id, &probe)?;
        match admit::admit(
            &load,
            &settings.team,
            settings.terminal.max_terminals,
            false,
        ) {
            Admission::Start => Ok(self.reserve(&lead.id)),
            Admission::Queue(reason) => Err(CoreError::Invalid(format!(
                "worker {worker} is stopped and cannot start now: {}",
                limit_text(reason)
            ))),
        }
    }

    /// A place among the calls of this lead that wait (for the user, or for the call they repeat). A lead that has
    /// used them all is refused, so that it cannot fill the screen with questions or hold the app's threads.
    fn wait_place(&self, lead_id: &str) -> Result<Held<'_>> {
        self.place(
            lead_id,
            Count::Waiting,
            MAX_WAITING,
            "too many requests waiting",
        )
    }

    /// A place among the `team_wait` calls of this lead that block at once. The call holds it until it returns: the
    /// thread that serves a call goes on after its client gave up, so only so many may be held by one lead.
    fn call_place(&self, lead_id: &str) -> Result<Held<'_>> {
        self.place(lead_id, Count::Calls, MAX_WAIT_CALLS, TOO_MANY_WAITS)
    }

    fn place(&self, lead_id: &str, count: Count, most: u32, refusal: &str) -> Result<Held<'_>> {
        let mut state = self.lock();
        let held = state.counts(count).entry(lead_id.into()).or_default();
        if *held >= most {
            return Err(CoreError::Invalid(refusal.into()));
        }
        *held += 1;
        drop(state);
        Ok(Held {
            team: self,
            lead_id: lead_id.into(),
            count,
        })
    }

    /// The next queued worker that may start now, marked as being started, with its slot taken. Every entry the limits
    /// still refuse stays queued, with the reason it is refused for now.
    fn pick_for(&self, lead_id: Option<&str>) -> Result<Option<Picked<'_>>> {
        if self.is_stopped() {
            return Ok(None);
        }
        let settings = self.settings.get()?;
        let _gate = self.gate();
        let (waiting, reserved) = {
            let state = self.lock();
            (
                state
                    .queue
                    .iter()
                    .filter(|q| !q.starting && lead_id.is_none_or(|id| q.lead_id == id))
                    .cloned()
                    .collect::<Vec<_>>(),
                state.starting.clone(),
            )
        };
        let running = self.running_workers()?;
        let global = running.len() as u32 + reserved.values().sum::<u32>();
        let mut of_lead = reserved;
        for id in &running {
            *of_lead.entry(id.clone()).or_default() += 1;
        }
        let free_ram_mb = admit::free_ram_mb();
        let mut disks = HashMap::new();
        let mut changed = HashSet::new();
        let mut picked = None;
        for candidate in waiting {
            // S-UB-8: a held host's work keeps its place; the release drains again.
            let lead = self.sessions.get(&candidate.lead_id)?;
            if self.roster(&lead).require_current().is_err() {
                continue;
            }
            let host_id = lead.host_id;
            let permits = match crate::hosts::maintenance::permits_for_hosts(
                [host_id.as_str(), "local"],
                &[],
            ) {
                Ok(permits) => permits,
                Err(_) => {
                    self.retry_after_release(&host_id);
                    continue;
                }
            };
            let (budget, _) =
                self.resolve_budget(&candidate.lead_id, settings.team.token_budget)?;
            if self.is_paused(&candidate.lead_id, budget)? {
                continue;
            }
            let running = candidate
                .restore_session
                .as_ref()
                .and_then(|id| self.sessions.get(id).ok())
                .is_some_and(|s| self.restore_running(&s));
            let admission = if running {
                Admission::Start
            } else {
                let load = Load {
                    running_global: global,
                    running_for_lead: of_lead.get(&candidate.lead_id).copied().unwrap_or(0),
                    terminals_open: 0,
                    free_ram_mb,
                    free_disk_gb: *disks
                        .entry(candidate.lead_id.clone())
                        .or_insert_with(|| self.free_disk_of(&candidate.lead_id, &settings)),
                    high_cpu: self
                        .sessions
                        .get(&candidate.lead_id)
                        .ok()
                        .and_then(|lead| self.high_cpu_of(&lead)),
                };
                admit::admit(
                    &load,
                    &settings.team,
                    settings.terminal.max_terminals,
                    false,
                )
            };
            let mut state = self.lock();
            let Some(job) = state
                .queue
                .iter_mut()
                .find(|q| q.queue_id == candidate.queue_id && !q.starting)
            else {
                continue;
            };
            match admission {
                Admission::Queue(reason) => {
                    if job.reason != reason {
                        let mut saved = job.clone();
                        saved.reason = reason;
                        if self.save_pending_job(&saved)? {
                            job.reason = reason;
                            changed.insert(job.lead_id.clone());
                        }
                    }
                }
                Admission::Start => {
                    if let Some(mut claim) = self.claim(&job.queue_id)? {
                        claim.handoff_only = running;
                        job.starting = true;
                        picked = Some((job.clone(), claim, permits));
                        break;
                    }
                    let exists: bool = self.sessions.db.conn().query_row(
                        "SELECT EXISTS(SELECT 1 FROM team_pending WHERE id=?1)",
                        [&job.queue_id],
                        |r| r.get(0),
                    )?;
                    if !exists {
                        state.queue.retain(|q| q.queue_id != candidate.queue_id);
                        self.worker_changed.bump();
                    }
                }
            }
        }
        for id in changed {
            self.emit_changed(&id);
        }
        Ok(picked.map(|(job, claim, permits)| {
            let reservation = self.reserve(&job.lead_id);
            (job, reservation, claim, permits)
        }))
    }

    fn save_pending_job(&self, job: &Queued) -> Result<bool> {
        #[cfg(test)]
        if let Some(hook) = self.before_pending_write.lock().unwrap().clone() {
            hook();
        }
        Ok(self.sessions.db.conn().execute(
            "UPDATE team_pending SET payload=?2 WHERE kind='worker' AND id=?1 AND owner IS NULL AND COALESCE(json_extract(payload,'$.handoff_started'),0)=0",
            rusqlite::params![
                job.queue_id,
                serde_json::to_string(job).expect("queued worker serializes")
            ],
        )? != 0)
    }

    /// Free GiB where the lead's workers get their local worktrees, when available.
    fn free_disk_of(&self, lead_id: &str, settings: &Settings) -> Option<u64> {
        let lead = self.sessions.get(lead_id).ok()?;
        let project = self.projects.get(&lead.project_id).ok()?;
        admit::free_disk_gb(&probe_path(settings, &project, &lead).ok()?)
    }

    /// Creates the worker's session in a worktree of the lead's branch and hands it its task. The reservation ends as
    /// soon as the worker's agent runs and is counted as running.
    /// True acknowledges chat delivery; terminal delivery is acknowledged by its PTY tracker later.
    fn start_job(
        &self,
        job: &Queued,
        reservation: Held<'_>,
        claim: &Claim<'_>,
        inherited: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<bool> {
        let mut lost_changed = false;
        let result = self.start_job_rows(job, reservation, claim, inherited, &mut lost_changed);
        self.emit_lost_changed(lost_changed);
        result
    }

    fn start_job_rows(
        &self,
        job: &Queued,
        reservation: Held<'_>,
        claim: &Claim<'_>,
        inherited: &[crate::hosts::maintenance::OperationPermit],
        lost_changed: &mut bool,
    ) -> Result<bool> {
        if self.is_stopped() {
            return Err(CoreError::Invalid("the app is closing".into()));
        }
        // The lead of a worker its user asked for need not be running (it may sleep after a restart).
        let lead = if job.user {
            self.lead_session(&job.lead_id)?
        } else {
            self.live_lead(&job.lead_id)?
        };
        self.roster(&lead).require_current()?;
        let permits = crate::hosts::maintenance::permits_for_hosts(
            [lead.host_id.as_str(), "local"],
            inherited,
        )?;
        // The team was stopped, or its lead's agent was replaced, after the call that asked for this worker began.
        if !self.still_wanted(job) {
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        self.check_not_paused(&job.lead_id)?;
        let restore = job
            .restore_session
            .as_deref()
            .map(|id| self.sessions.get(id).map(|worker| (id, worker)))
            .transpose();
        let restore = match restore {
            Err(CoreError::NotFound(_)) if !job.resume_only && !job.task.trim().is_empty() => {
                if let Some(queued) = self
                    .lock()
                    .queue
                    .iter_mut()
                    .find(|q| q.queue_id == job.queue_id)
                {
                    queued.restore_session = None;
                }
                // A slot-free handoff must go back through admission to start a fresh worker.
                if claim.handoff_only {
                    return Err(CoreError::Conflict(RUNTIME_GONE.into()));
                }
                None
            }
            result => result?,
        };
        if let Some((id, worker)) = restore {
            if is_user_stopped(&self.sessions.db.conn(), id)? {
                return Err(CoreError::Conflict(USER_STOPPED.into()));
            }
            if worker.team
                != Some(TeamRole::Worker {
                    lead_id: lead.id.clone(),
                })
            {
                return Err(CoreError::Invalid(
                    "worker does not belong to this lead".into(),
                ));
            }
            let lost = self.lost_identity(id)?;
            let start_budget = std::cell::RefCell::new(None);
            if !self.restore_running(&worker) {
                if !claim.owns() {
                    return Err(CoreError::Conflict(STOPPED.into()));
                }
                if claim.handoff_only {
                    return Err(CoreError::Conflict(RUNTIME_GONE.into()));
                }
                self.tokens.revoke(id);
                self.restore_member(
                    &worker,
                    &|session, lost_changed| {
                        if session.mode == SessionMode::Chat {
                            self.chat
                                .wake_for_team_if(&session.id, lost_changed, || {
                                    start_budget
                                        .replace(Some(self.lock_start_budget(&job.lead_id)?));
                                    let state = self.lock();
                                    if state.generation(&job.lead_id) != job.generation
                                        || !claim.owns()
                                    {
                                        return Err(CoreError::Conflict(STOPPED.into()));
                                    }
                                    // ponytail: a sleeping worker deleted between the lookup above and this wake fails the start
                                    // like any start error: the job leaves the in-memory queue but its row stays and recovery
                                    // re-admits it; retry admission here if that race is ever seen.
                                    self.sessions
                                        .set_restore_state(&session.id, StateInput::Woke)
                                })
                                .map(|_| ())
                        } else {
                            let _state = self.lock();
                            if !claim.owns() {
                                return Err(CoreError::Conflict(STOPPED.into()));
                            }
                            drop(_state);
                            self.point("terminal_start", &session.id);
                            self.terminal()?
                                .start_for_team_restore_if(
                                    session,
                                    &mut || {
                                        start_budget
                                            .replace(Some(self.lock_start_budget(&job.lead_id)?));
                                        let state = self.lock();
                                        if state.generation(&job.lead_id) != job.generation
                                            || !claim.owns()
                                        {
                                            return Err(CoreError::Conflict(STOPPED.into()));
                                        }
                                        if is_user_stopped(&self.sessions.db.conn(), &session.id)? {
                                            return Err(CoreError::Conflict(USER_STOPPED.into()));
                                        }
                                        Ok(true)
                                    },
                                    &permits,
                                    lost_changed,
                                )
                                .map(|_| ())
                        }
                    },
                    lost_changed,
                )?;
            } else {
                start_budget.replace(Some(self.lock_start_budget(&job.lead_id)?));
                *lost_changed |= self.restored_member(&worker, &lost)?;
            }
            drop(reservation);
            if !job.resume_only {
                self.deliver(id, job, claim, &permits)?;
                return Ok(worker.mode == SessionMode::Chat);
            }
            return Ok(true);
        }
        if job.resume_only || job.task.trim().is_empty() {
            return Err(CoreError::Invalid("session_deleted".into()));
        }
        let repo_id = lead.worktree.as_ref().map(|w| w.repo_id.clone());
        let input = CreateSessionInput {
            project_id: lead.project_id.clone(),
            repo_id,
            name: Some(launch::worker_name(&lead.creature, job.n)),
            base_ref: lead.worktree.as_ref().map(|w| w.branch.clone()),
            branch: Some(launch::worker_branch(&lead.creature, job.n, &job.title)),
            agent: job.agent,
            mode: lead.mode,
            ..Default::default()
        };
        let mode = launch::worker_mode(lead.permission_mode, lead.agent, job.agent, job.edit);
        // The last look is the session service's, right before the agent would start: the user may stop the team any
        // time until then.
        let first_check = std::cell::Cell::new(true);
        let budget_error = std::cell::RefCell::new(None);
        let start_budget = std::cell::RefCell::new(None);
        let created = self.sessions.create_worker_if_admitted(
            input,
            &lead.id,
            mode,
            &|s| {
                if first_check.replace(false) {
                    self.before_start();
                }
                if !self.may_start(job, s) || !claim.owns() {
                    return false;
                }
                let checked = if start_budget.borrow().is_some() {
                    self.check_not_paused(&job.lead_id)
                } else {
                    self.lock_start_budget(&job.lead_id).map(|guard| {
                        start_budget.replace(Some(guard));
                    })
                };
                if let Err(error) = checked {
                    budget_error.replace(Some(error));
                    return false;
                }
                true
            },
            &permits,
        );
        drop(reservation);
        let worker = created?;
        self.point("created", &worker.id);
        if !self.still_wanted(job) {
            self.stop_unwanted_worker(&worker);
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        match claim.link(&worker.id)? {
            Link::Linked => {}
            Link::Revoked => {
                // A discard took the claim back: the work is cancelled, which is not a stop of the worker by its user.
                self.stop_unwanted_worker(&worker);
                return Err(CoreError::Conflict(STOPPED.into()));
            }
            Link::UserStopped => {
                if !self.still_wanted(job) {
                    self.stop_unwanted_worker(&worker);
                    return Err(CoreError::Conflict(STOPPED.into()));
                }
                if worker.mode == SessionMode::Chat {
                    self.chat.sleep(&worker.id)?;
                } else {
                    self.terminal()?.sleep(&worker.id)?;
                }
                return Err(CoreError::Conflict(USER_STOPPED.into()));
            }
        }
        if let Some(error) = budget_error.into_inner() {
            // A session created before the final check is asleep. Reuse it when the same job resumes.
            if let Some(queued) = self
                .lock()
                .queue
                .iter_mut()
                .find(|q| q.queue_id == job.queue_id)
            {
                queued.restore_session = Some(worker.id);
            }
            return Err(error);
        }
        self.point("linked", &worker.id);
        if !self.still_wanted(job) {
            // The agent did not start, or the team was stopped in the very moment it did: nothing of it may run.
            self.stop_unwanted_worker(&worker);
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        {
            let mut state = self.lock();
            let team = state.teams.entry(lead.id.clone()).or_default();
            team.workers.insert(job.handle(), worker.id.clone());
            team.titles.insert(job.handle(), job.title.clone());
            // Until it has its task a worker that waits for input is not done.
            state.delivering.insert(worker.id.clone());
        }
        self.worker_changed.bump();
        let delivered = self.deliver(&worker.id, job, claim, &permits);
        if worker.mode == SessionMode::Chat || delivered.is_err() {
            self.terminal_delivered(&worker.id);
        }
        if delivered.is_err() && !self.still_wanted(job) {
            // It was the stop that took the worker from its task, not a failure of the worker.
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        delivered.map(|()| worker.mode == SessionMode::Chat)
    }

    fn stop_unwanted_worker(&self, worker: &Session) {
        if self.sessions.is_running(&worker.id) {
            if worker.mode == SessionMode::Terminal {
                if let Ok(terminal) = self.terminal() {
                    let _ = terminal.sleep_automatically(&worker.id);
                }
            } else {
                let _ = self.chat.sleep(&worker.id);
            }
        }
    }

    /// Whether the worker of this job is still wanted: the app runs, the lead's agent is the one that asked for it (a
    /// worker the user asked for has no such agent to wait for), and the team was not stopped since.
    fn still_wanted(&self, job: &Queued) -> bool {
        if self.is_stopped() {
            return false;
        }
        let state = self.lock();
        (job.user || state.live.contains(&job.lead_id))
            && state.generation(&job.lead_id) == job.generation
    }

    /// The session service asks this in the last moment before it starts the agent of a new worker.
    fn may_start(&self, job: &Queued, session: &Session) -> bool {
        self.still_wanted(job)
            && is_user_stopped(&self.sessions.db.conn(), &session.id).is_ok_and(|stopped| !stopped)
    }

    fn before_start(&self) {
        #[cfg(any(test, feature = "testing"))]
        {
            let hook = self
                .before_spawn
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(hook) = hook {
                hook();
            }
        }
    }

    /// Hands a new worker its task. The task never starts an agent: a worker that does not run is not delivered to.
    fn deliver(
        &self,
        worker_id: &str,
        job: &Queued,
        claim: &Claim<'_>,
        permits: &[crate::hosts::maintenance::OperationPermit],
    ) -> Result<()> {
        if self.sessions.get(worker_id)?.mode == SessionMode::Terminal {
            let state = self.lock();
            if state.generation(&job.lead_id) != job.generation || !claim.owns() {
                return Err(CoreError::Conflict(STOPPED.into()));
            }
            drop(state);
            if self.lock().delivering.insert(worker_id.into()) {
                self.worker_changed.bump();
            }
            self.point("terminal_deliver", worker_id);
            return self
                .terminal()?
                .queue_team_task(worker_id, &job.task, Some((&claim.id, &claim.owner)))
                .map_err(|error| match error {
                    // The terminal became unavailable after the hand-off was decided without admission:
                    // its task keeps its place for the next pick (`drain_for`).
                    CoreError::Process(_)
                    | CoreError::Coded {
                        code: ErrorCode::TerminalWorkerNotRunning | ErrorCode::SessionBusy,
                        ..
                    } if claim.handoff_only => CoreError::Conflict(RUNTIME_GONE.into()),
                    error => error,
                });
        }
        let mut not_running = false;
        let mut handed_off = false;
        let sent = self.chat.send_claimed(
            worker_id,
            &job.task,
            (&claim.id, &claim.owner),
            permits,
            &mut |delivery| match delivery {
                Delivery::Wake => {
                    not_running = true;
                    Err(CoreError::Conflict(RUNTIME_GONE.into()))
                }
                Delivery::Queue(_) | Delivery::Send => {
                    let state = self.lock();
                    if state.generation(&job.lead_id) != job.generation {
                        return Err(CoreError::Conflict(STOPPED.into()));
                    }
                    if !claim.owns()
                        || (delivery == Delivery::Send && !claim.mark_handoff(worker_id)?)
                    {
                        return Err(CoreError::Conflict(STOPPED.into()));
                    }
                    handed_off = delivery == Delivery::Send;
                    Ok(())
                }
            },
        );
        match sent {
            Ok(_) => Ok(()),
            Err(_)
                if not_running
                    || (claim.handoff_only && !handed_off && !self.chat.is_running(worker_id)) =>
            {
                Err(CoreError::Conflict(RUNTIME_GONE.into()))
            }
            Err(error) => {
                // The pipe took no byte of the task: it was not handed off, and the next claim may do it.
                if handed_off && crate::agents::is_unsent(&error) {
                    claim.unmark_handoff();
                }
                // A worker that never got its task would hold a slot for nothing.
                let _ = self.chat.sleep(worker_id);
                Err(error)
            }
        }
    }

    /// A worker the lead was told is queued could not be started: the lead's call is long over, so the user is told,
    /// in the lead's transcript, with a notice key the UI translates. The cause stays in the log.
    fn start_failed(&self, job: &Queued, error: &CoreError) {
        tracing::warn!(%error, handle = %job.handle(), "queued team worker did not start");
        let text = format!("{WORKER_START_FAILED}|{}", job.handle());
        if let Err(error) = self
            .sessions
            .append_event(&job.lead_id, AgentEvent::Notice { text })
        {
            tracing::debug!(%error, "cannot tell the lead's session");
        }
    }

    fn create(&self, lead: &Session, a: CreateWorkerArgs) -> Result<Value> {
        if a.agent == AgentKind::Blank {
            return Err(CoreError::Invalid("a worker needs an agent".into()));
        }
        // What the team is now: stopping it, or the end of the lead's agent, before the worker starts, cancels the call.
        let generation = self.lock().generation(&lead.id);
        // A lead whose queue is full is refused at once, before the user is asked about a worker that could not wait
        // anywhere. The check under the lock below is the one that holds when two requests are answered together.
        if self.lock().queued_of(&lead.id) >= MAX_QUEUED {
            return Err(CoreError::Invalid(QUEUE_FULL.into()));
        }
        // A team whose budget is used up is refused before the user is asked about a worker that could not start.
        self.check_not_paused(&lead.id)?;
        let project = self.projects.get(&lead.project_id)?;
        if !project.config.workflow.team_skip_spawn_confirm {
            self.confirm(&lead.id, &a)?;
        } else if self.is_stopped() || !self.lock().live.contains(&lead.id) {
            return Err(CoreError::Invalid(DENIED.into()));
        }
        // The user may have taken a while to answer: the budget may be used up by now, or the team stopped.
        self.check_not_paused(&lead.id)?;
        if self.lock().generation(&lead.id) != generation {
            return Err(CoreError::Conflict(STOPPED.into()));
        }
        self.spawn(lead, &project, a, generation, false)
    }

    /// Gives the worker its number and admits it: it starts at once, or (the lead's call) waits in the queue. A worker the
    /// user asked for (`user`: a retry) is answered now, so one that cannot start is refused with the limit that stops
    /// it, never queued. `generation` is the lead's when the call began.
    fn spawn(
        &self,
        lead: &Session,
        project: &Project,
        a: CreateWorkerArgs,
        generation: u64,
        user: bool,
    ) -> Result<Value> {
        self.roster(lead).require_current()?;
        let permits =
            crate::hosts::maintenance::permits_for_hosts([lead.host_id.as_str(), "local"], &[])?;
        let settings = self.settings.get()?;
        let n = self.pick_number(lead, repo_of(project, lead))?;
        let job = Queued {
            restore_session: None,
            resume_only: false,
            queue_id: new_id(),
            lead_id: lead.id.clone(),
            n,
            title: a.title,
            agent: a.agent,
            edit: a.edit,
            task: a.task,
            reason: QueueReason::SessionLimit,
            starting: false,
            generation,
            user,
        };
        let handle = job.handle();
        // First come, first served: workers already waiting that can start now go before this one.
        if !self.lock().queue.is_empty() {
            if let Err(error) = self.drain() {
                tracing::warn!(%error, "team queue could not be drained");
            }
        }
        let probe = probe_path(&settings, project, lead)?;
        let verdict = {
            let _gate = self.gate();
            let load = self.load(&lead.id, &probe)?;
            match admit::admit(
                &load,
                &settings.team,
                settings.terminal.max_terminals,
                false,
            ) {
                Admission::Start => Verdict::Start(self.reserve(&lead.id)),
                Admission::Queue(reason) if user => {
                    // Refused: the number it took was never given to anyone.
                    if let Some(team) = self.lock().teams.get_mut(&lead.id) {
                        team.numbers.remove(&n);
                    }
                    return Err(CoreError::Invalid(format!(
                        "the new worker cannot start now: {}",
                        limit_text(reason)
                    )));
                }
                Admission::Queue(reason) => {
                    let mut state = self.lock();
                    if !state.live.contains(&lead.id) {
                        return Err(CoreError::Invalid("the team lead is not running".into()));
                    }
                    // Stopped since: nothing is queued for a team the user stopped.
                    if state.generation(&lead.id) != generation {
                        if let Some(team) = state.teams.get_mut(&lead.id) {
                            team.numbers.remove(&n);
                        }
                        return Err(CoreError::Conflict(STOPPED.into()));
                    }
                    if state.queued_of(&lead.id) >= MAX_QUEUED {
                        // Refused: the number it took was never given to the lead.
                        if let Some(team) = state.teams.get_mut(&lead.id) {
                            team.numbers.remove(&n);
                        }
                        return Err(CoreError::Invalid(QUEUE_FULL.into()));
                    }
                    let queued = Queued {
                        reason,
                        ..job.clone()
                    };
                    // The state lock serializes insertion/order with every other
                    // queue mutation. On a DB error nothing is added to RAM.
                    self.sessions.db.conn().execute(
                        "INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at)
                         VALUES (?1,?2,'worker',(SELECT COALESCE(MAX(ord),-1)+1 FROM team_pending WHERE kind='worker'),?3,?4)",
                        rusqlite::params![queued.queue_id, queued.lead_id, serde_json::to_string(&queued).expect("queued data serializes"), crate::ids::now_rfc3339()],
                    )?;
                    state.queue.push(queued);
                    Verdict::Queued(state.queue.len())
                }
            }
        };
        match verdict {
            Verdict::Queued(position) => {
                self.worker_changed.bump();
                self.emit_changed(&lead.id);
                Ok(json!({"worker": handle, "status": "queued", "position": position}))
            }
            Verdict::Start(reservation) => {
                let claim = {
                    let state = self.lock();
                    if state.generation(&lead.id) != generation {
                        return Err(CoreError::Conflict(STOPPED.into()));
                    }
                    self.claim_new(&job)?
                };
                match self.start_job(&job, reservation, &claim, &permits) {
                    Ok(true) => claim.finish(),
                    Ok(false) => claim.keep(),
                    Err(CoreError::Conflict(ref text)) if text == USER_STOPPED => {
                        claim.cancel()?;
                        return Err(CoreError::Conflict(USER_STOPPED.into()));
                    }
                    Err(CoreError::Invalid(ref text)) if text == PAUSED => {
                        claim.cancel()?;
                        return Err(CoreError::Invalid(PAUSED.into()));
                    }
                    Err(error) => return Err(error),
                }
                self.emit_changed(&lead.id);
                Ok(json!({"worker": handle, "status": "started"}))
            }
        }
    }
}

impl TeamOps for TeamService {
    fn create_worker(&self, lead_id: &str, a: CreateWorkerArgs) -> Result<Value> {
        // What the user reads is what the worker gets: the agent's text is cleaned once, here.
        let a = CreateWorkerArgs {
            title: clean(&a.title, false),
            task: clean(&a.task, true),
            ..a
        };
        let lead = self.live_lead(lead_id)?;
        match self.begin(lead_id, &a) {
            Begin::Reuse(reply) => Ok(reply),
            Begin::Attach(id) => self.attached(lead_id, id),
            Begin::Own(id) => {
                let result = self.create(&lead, a);
                self.end(id, &result);
                result
            }
        }
    }

    /// A message to one worker of this lead: it goes in at once, or waits for the end of the worker's turn. A worker the
    /// app put to sleep for lack of work (S-TEAM-9) is started again by it, if the limits and the budget allow; a worker
    /// that was stopped on purpose, by its user, by the lead, or with the whole team, is not.
    fn send(&self, lead_id: &str, worker: &str, text: &str) -> Result<Value> {
        let lead = self.live_lead(lead_id)?;
        let roster = self.roster(&lead);
        roster.require_current()?;
        let session = match roster
            .members
            .into_iter()
            .find(|member| member.handle == worker)
        {
            None => return Err(CoreError::Invalid(format!("no such worker: {worker}"))),
            Some(Member {
                place: Place::Queued(_),
                ..
            }) => {
                return Err(CoreError::Invalid(format!(
                    "worker {worker} has not started yet"
                )))
            }
            Some(Member {
                place: Place::Started(session),
                ..
            }) => session,
        };
        if session.mode == SessionMode::Terminal {
            return Err(CoreError::Invalid(
                "terminal worker: not supported yet".into(),
            ));
        }
        // A team whose budget is used up sends nothing, to a worker that runs as to one that sleeps.
        self.check_not_paused(lead_id)?;
        // What the user reads in the worker's transcript is what the worker gets, as for a task.
        let text = clean(text, true);
        // The decision to queue the message or to start the agent for it is the runtime's, taken under the session's own
        // lock: nothing can start, stop or send to the agent between the check and the effect.
        let mut place = None;
        let sent = self
            .chat
            .send_gated(&session.id, &text, &mut |delivery| match delivery {
                Delivery::Queue(waiting) if waiting >= MAX_MESSAGES => Err(CoreError::Invalid(
                    format!("worker {worker} already has {MAX_MESSAGES} messages waiting"),
                )),
                Delivery::Queue(_) | Delivery::Send => Ok(()),
                Delivery::Wake => {
                    place = Some(self.admit_wake(&lead, worker, &session)?);
                    Ok(())
                }
            });
        // The agent runs by now (or does not): the place it was given is not needed any more.
        drop(place);
        Ok(match sent? {
            SendOutcome::Attempted { .. } => {
                return Err(CoreError::Conflict("delivery_uncertain".into()))
            }
            SendOutcome::Sent => json!({"status": "sent"}),
            SendOutcome::Queued { .. } => json!({"status": "queued"}),
        })
    }

    /// Waits for one worker of this lead, or for the first of them (`any`) that has news, at most `timeout_s` seconds and
    /// never more than the cap. A worker that is no longer at work answers with its state and last words; one asked for
    /// by name answers every time, but for `any` each piece of news is told once (S-TEAM-11). When nothing is new the
    /// answer is `running` with the workers that were looked at.
    fn wait_cap_s(&self) -> u64 {
        self.timing().wait_cap.as_secs().max(1)
    }

    fn wait(&self, lead_id: &str, worker: &str, timeout_s: u64) -> Result<Value> {
        self.live_lead(lead_id)?;
        {
            let mut conn = self.sessions.db.conn();
            let tx = conn.transaction()?;
            let news: Vec<(String, String)> = {
                let mut stmt = tx.prepare("SELECT key,value_json FROM settings WHERE substr(key,1,length(?1))=?1 ORDER BY key")?;
                let news = stmt
                    .query_map([format!("team.restore.news:{lead_id}:")], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                news
            };
            let mut handles = Vec::new();
            let mut answer =
                json!({"state":"restored", "workers":[], "notice":"notice.team_restored_cut"});
            let mut remaining = wait::ANSWER_MAX - wait::json_chars(&answer);
            for (key, value) in news {
                let handle: Option<String> = serde_json::from_str(&value)
                    .map_err(|_| CoreError::Invalid("invalid restore news".into()))?;
                if worker == "any"
                    || handle.as_deref() == Some(worker)
                    || handle.as_deref() == Some("lead")
                {
                    if !wait::push_answer_entry(&mut handles, &mut remaining, handle) {
                        break;
                    }
                    tx.execute("DELETE FROM settings WHERE key=?1", [&key])?;
                }
            }
            tx.commit()?;
            if !handles.is_empty() {
                answer["workers"] = json!(handles);
                return Ok(answer);
            }
        }
        let timing = self.timing();
        let deadline = Instant::now() + wait::wait_budget(timeout_s, timing.wait_cap);
        // A lead has only so many calls that block at once. The place lasts as long as this thread does: it goes on after
        // its client gave up.
        let _place = self.call_place(lead_id)?;
        self.point("team_wait_call", lead_id);
        // What this call tells is remembered for the lead's agent that asked, not for one that took its place meanwhile.
        let generation = self.lock().generation(lead_id);
        let mut settle = WaitSettle {
            deadline,
            next: None,
            completions: HashMap::new(),
        };
        let selected = |member: &Member| worker == "any" || member.handle == worker;
        loop {
            settle.next = None;
            // Take the revision before looking at persistent state, so a change during the look cannot be missed.
            let revision = self.worker_changed.revision();
            // Every look checks the lead again: one whose agent ended (its token is revoked) has no one to answer, and
            // neither has one that waits while the app closes.
            if self.is_stopped() {
                return Err(CoreError::Invalid("the app is closing".into()));
            }
            let lead = self.live_lead(lead_id)?;
            let roster = self.roster(&lead);
            if roster.require_current().is_err() {
                return Ok(json!({"state": "roster_not_current", "roster_state": roster.state}));
            }
            self.point("team_wait_roster", lead_id);
            let roster = roster.members;
            let queued = roster
                .iter()
                .any(|member| selected(member) && member.word() == "queued");
            let paused_queue = queued
                && !roster.iter().any(|member| member.word() == "running")
                && self.is_paused(lead_id, self.budget_for(lead_id)?)?;
            let mut asked = Vec::new();
            for mut member in roster.into_iter().filter(selected) {
                if !paused_queue && !matches!(member.word(), "queued" | "running") {
                    match self.report(
                        lead_id,
                        generation,
                        &mut member,
                        worker == "any",
                        &mut settle,
                    )? {
                        WorkerReport::Gone => continue,
                        WorkerReport::Pending => {}
                        WorkerReport::Ready(result) => return Ok(result),
                    }
                }
                asked.push(member);
            }
            if asked.is_empty() {
                return Err(CoreError::Invalid(if worker == "any" {
                    "no workers".into()
                } else {
                    format!("no such worker: {worker}")
                }));
            }
            let active =
                !paused_queue && (queued || asked.iter().any(|member| member.word() == "running"));
            if settle.next.is_none() && (!active || Instant::now() >= deadline) {
                let mut answer =
                    json!({"state": if active { "running" } else { "done" }, "workers": []});
                let mut budget = wait::ANSWER_MAX - wait::json_chars(&answer);
                let mut workers = Vec::new();
                for member in asked {
                    if !wait::push_answer_entry(
                        &mut workers,
                        &mut budget,
                        json!({"worker": member.handle, "state": member.word()}),
                    ) {
                        break;
                    }
                }
                answer["workers"] = json!(workers);
                return Ok(answer);
            }
            // No lock is held while the call sleeps.
            self.point("team_wait_block", lead_id);
            let until = settle.next.unwrap_or(deadline);
            self.worker_changed
                .wait_for_change(revision, until.saturating_duration_since(Instant::now()));
        }
    }

    /// Every worker of this lead: its handle, title, agent, state and last line; the queued ones with their place.
    fn status(&self, lead_id: &str) -> Result<Value> {
        let lead = self.live_lead(lead_id)?;
        let budget = self.budget_for(lead_id)?;
        let paused = self.is_paused(lead_id, budget)?;
        let roster = self.roster(&lead);
        let mut workers = Vec::new();
        for member in roster.members {
            let (position, last_line) = match &member.place {
                Place::Queued(position) => (Some(*position), None),
                Place::Started(session) => {
                    (None, wait::last_line(&self.sessions.peek(&session.id)?))
                }
            };
            let mut row = json!({
                "worker": member.handle,
                // after a restart the title is the session's, which the user may have renamed
                "title": clean(&member.title, false),
                "agent": member.agent,
                "state": member.word(),
                "last_line": last_line,
            });
            if let Some(position) = position {
                row["position"] = json!(position);
            }
            workers.push(row);
        }
        let mut status = json!({"paused": paused, "workers": workers});
        if !matches!(roster.state, RosterState::Current) {
            status["roster_state"] = json!(roster.state);
        }
        Ok(status)
    }

    /// Stops one worker of this lead: a queued one is dropped, a running one is put to sleep (its history stays).
    fn stop(&self, lead_id: &str, worker: &str) -> Result<Value> {
        let mut lost_changed = false;
        let result = self.stop_worker_rows(lead_id, worker, &mut lost_changed);
        self.emit_lost_changed(lost_changed);
        result?;
        self.emit_changed(lead_id);
        Ok(json!({"worker": worker, "status": "stopped"}))
    }
}

impl TeamService {
    fn stop_worker_rows(&self, lead_id: &str, worker: &str, lost_changed: &mut bool) -> Result<()> {
        let lead = self.live_lead(lead_id)?;
        self.roster(&lead).require_current()?;
        let (dropped, linked) = {
            let mut state = self.lock();
            let before = state.queue.len();
            let mut linked = Vec::new();
            let mut conn = self.sessions.db.conn();
            let tx = conn.transaction()?;
            let mut changed = 0;
            for job in state
                .queue
                .iter()
                .filter(|q| q.lead_id == lead_id && q.handle() == worker)
            {
                if let Some(id) = &job.restore_session {
                    changed += tx.execute("UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id=?1 AND team_lead_id=?2 AND lost_reason IS NOT NULL", rusqlite::params![id,lead_id])?;
                    mark_user_stopped(&tx, id)?;
                    linked.push(id.clone());
                }
                tx.execute(
                    "DELETE FROM team_pending WHERE kind='worker' AND id=?1",
                    [&job.queue_id],
                )?;
            }
            tx.commit()?;
            drop(conn);
            *lost_changed |= changed != 0;
            state
                .queue
                .retain(|q| !(q.lead_id == lead_id && q.handle() == worker));
            let dropped = state.queue.len() != before;
            if dropped {
                state.forget_attempts(lead_id, worker);
                self.worker_changed.bump();
            }
            (dropped, linked)
        };
        for id in linked {
            let session = self.sessions.get(&id)?;
            if session.mode == SessionMode::Chat {
                *lost_changed |= self.stop_session_rows(lead_id, &id)?;
            } else {
                self.terminal()?.sleep_for_team_stop(&id, lost_changed)?;
            }
        }
        if !dropped {
            let session = self.resolve(lead_id, worker)?;
            // Running, or put to sleep for lack of work, it is stopped on purpose now: a message does not start it. The
            // look and the stop are one step under the worker's lock: a message that is starting it just now ends first.
            if session.mode == SessionMode::Terminal {
                self.terminal()?
                    .sleep_for_team_stop(&session.id, lost_changed)?;
            } else {
                *lost_changed |= self.stop_session_rows(lead_id, &session.id)?;
            }
            self.lock().forget_attempts(lead_id, worker);
        }
        Ok(())
    }
}

fn clear_worker_lost(conn: &rusqlite::Connection, id: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id=?1 AND lost_reason IS NOT NULL",
        [id],
    )? != 0)
}

/// Keep the stricter of the worker's stored mode and its lead's current cap.
fn terminal_worker_mode(
    stored: crate::model::PermissionMode,
    cap: crate::model::PermissionMode,
) -> crate::model::PermissionMode {
    use crate::model::PermissionMode::*;
    match stored {
        Plan => Plan,
        Ask if cap != Plan => Ask,
        _ => cap,
    }
}

/// Text of the agent as the user reads it and the worker is given it. Control characters are gone, and so are the
/// characters that are not drawn but change what the text means or hide it: zero-width and joining marks, direction
/// marks, bidi overrides and isolates, invisible operators, the byte-order mark, the soft hyphen, the combining grapheme
/// joiner, the Hangul and Khmer fillers, the braille blank, Mongolian and other variation selectors, interlinear
/// annotation marks and the whole tag block. A task keeps its line breaks and tabs. A title is one line: a break or a
/// tab is a space, and the Unicode line and paragraph separators are gone.
fn clean(text: &str, multiline: bool) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\t' => Some(if multiline { c } else { ' ' }),
            '\u{2028}' | '\u{2029}' => multiline.then_some(c),
            c if c.is_control() => None,
            '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E0FFF}' => None,
            c => Some(c),
        })
        .collect()
}

fn empty_reply(status: u16) -> HttpReply {
    HttpReply {
        status,
        body: Vec::new(),
    }
}

/// Codex's title thread answers with a JSON object whose only key is a text `title` (T27, live).
fn is_title_reply(text: &str) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|reply| {
        reply
            .as_object()
            .is_some_and(|keys| keys.len() == 1 && keys.get("title").is_some_and(Value::is_string))
    })
}

/// What the lead reads of the limit that keeps a worker from starting now.
fn limit_text(reason: QueueReason) -> &'static str {
    match reason {
        QueueReason::SessionLimit => "this team already runs as many workers as it may",
        QueueReason::GlobalLimit => "the app already runs as many workers as it may",
        QueueReason::TerminalLimit => "the app already has as many terminals as it may",
        QueueReason::LowMemory => "the computer is short of free memory",
        QueueReason::LowDisk => "the disk is short of free space",
        QueueReason::HighCpu => "the computer's processor has been fully busy for a minute",
    }
}

/// Reads the latest snapshot of this computer, when the monitor has one.
pub(crate) type LocalSnapshot = Arc<dyn Fn() -> Option<crate::monitor::HostSnapshot> + Send + Sync>;

fn repo_of<'a>(project: &'a Project, lead: &Session) -> Option<&'a Repo> {
    let id = &lead.worktree.as_ref()?.repo_id;
    project.repos.iter().find(|r| &r.id == id)
}

/// Where the lead's workers get their worktrees (the nearest folder of it that exists), for the free-disk probe.
fn probe_path(settings: &Settings, project: &Project, lead: &Session) -> Result<PathBuf> {
    let root = match repo_of(project, lead) {
        Some(repo) => {
            let repo_path = repo.local_path()?;
            crate::sessions::hooks::worktree::root(settings, project, repo_path)
                .unwrap_or_else(|_| project.local_root().unwrap_or(repo_path).to_path_buf())
        }
        None => project.local_root()?.to_path_buf(),
    };
    let mut path = root.as_path();
    while !path.exists() {
        match path.parent() {
            Some(parent) => path = parent,
            None => break,
        }
    }
    Ok(path.to_path_buf())
}

/// The number of a worker branch `team/<creature>/<n>-<title>` of this lead.
fn branch_number(branch: &str, lead_creature: &str) -> Option<u32> {
    let prefix = format!("team/{}/", crate::names::slugify(lead_creature));
    branch
        .strip_prefix(&prefix)?
        .split('-')
        .next()?
        .parse()
        .ok()
}

/// The title in a worker branch `team/<creature>/<n>-<title>`: what is left of the title the lead gave (its slug).
fn branch_title(branch: &str, lead_creature: &str) -> Option<String> {
    let prefix = format!("team/{}/", crate::names::slugify(lead_creature));
    let (n, title) = branch.strip_prefix(&prefix)?.split_once('-')?;
    n.parse::<u32>().ok()?;
    (!title.is_empty()).then(|| title.to_owned())
}

/// Whether the worker was started to edit: its mode is not the one a read-only worker of its agent has under its lead.
/// A Codex worker under a lead that asks reads the same either way: it counts as read-only, the least it may do.
fn was_editing(lead: &Session, worker: &Session) -> bool {
    worker.permission_mode
        != launch::worker_mode(lead.permission_mode, lead.agent, worker.agent, false)
}

/// The number of a worker session named `<creature>-w<n>`.
fn title_number(title: &str, lead_creature: &str) -> Option<u32> {
    title
        .strip_prefix(&format!("{lead_creature}-w"))?
        .parse()
        .ok()
}

/// A project's own `.mcp.json` that already names a server `ac_team`, or one whose tools start like ours, would
/// inherit the allow rule the lead is started with (`mcp__ac_team`): the lead does not start. Neither does it when the
/// file is there but cannot be shown to be free of such a server: it is not a regular file (a folder, a pipe, a
/// device), cannot be opened or read, is too big, or is not JSON.
// ponytail: only this one file is read. Servers of the user's own scope live in ~/.claude.json, which also holds
// credentials and is never opened here; `claude mcp list` before the first launch would see them.
fn check_mcp_name(cwd: &Path) -> Result<()> {
    let unreadable = || CoreError::Invalid(MCP_UNREADABLE.into());
    let path = cwd.join(".mcp.json");
    // before it is opened: opening a pipe can block, and a folder or a device is not a file to read as a whole
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        _ => return Err(unreadable()),
    }
    let file = std::fs::File::open(&path).map_err(|_| unreadable())?;
    let mut bytes = Vec::new();
    let read = file.take(MCP_JSON_MAX + 1).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > MCP_JSON_MAX {
        return Err(unreadable());
    }
    let config: Value = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
    let own = format!("{}_", mcp::SERVER_NAME);
    let taken = config["mcpServers"].as_object().is_some_and(|servers| {
        servers.keys().any(|name| {
            let name = claude_name(name).to_ascii_lowercase();
            name == mcp::SERVER_NAME || name.starts_with(&own)
        })
    });
    if taken {
        return Err(CoreError::Invalid(MCP_NAME_TAKEN.into()));
    }
    Ok(())
}

/// The notice key (UI text) a Codex lead's transcript gets when a Codex config has a server named `ac_team` of its own.
/// The app forces that server's connection and `enabled` over it (`launch::codex_lead_args`), but what else it sets (a
/// `command`, `disabled_tools`, `required`) is merged in key by key and may still get in the way.
const CODEX_OWN_SERVER: &str = "notice.team_codex_own_server";

/// One line of a TOML file as the scan below reads it: no comment, no whitespace and no quotes outside of what the
/// quotes hold, so that `[ mcp_servers . "ac_team" ]` and `[mcp_servers.ac_team]` are the same text.
fn toml_line(line: &str) -> String {
    let (mut out, mut quote) = (String::new(), None);
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => out.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => break,
            (None, c) if c.is_whitespace() => {}
            (None, c) => out.push(c),
        }
    }
    out
}

/// Whether a Codex `config.toml` has a server named `ac_team`: a table `[mcp_servers.ac_team]` (or one below it), a dotted
/// key `mcp_servers.ac_team...` in the root table, a key `ac_team` in `[mcp_servers]`, or an inline `mcp_servers = { ac_team
/// = ... }`.
// ponytail: a text scan, as ac-core has no TOML parser and takes no new dependency. It reads a line at a time, so a
// multi-line string that holds such a line fools it; it only decides whether a notice is shown.
fn toml_names_ac_team(text: &str) -> bool {
    let own = |rest: &str| {
        rest.strip_prefix(mcp::SERVER_NAME)
            .is_some_and(|after| after.is_empty() || after.starts_with(['.', '=']))
    };
    let mut table = String::new();
    for line in text.lines().map(toml_line) {
        if let Some(header) = line.strip_prefix('[') {
            // `[[x]]` leaves `[x` behind, which is never one of the tables below
            table = header.trim_end_matches(']').to_owned();
            if table.strip_prefix("mcp_servers.").is_some_and(own) {
                return true;
            }
        } else if table.is_empty() {
            let dotted = line.strip_prefix("mcp_servers.").is_some_and(own);
            let inline = line
                .strip_prefix("mcp_servers=")
                .is_some_and(|rest| rest.split(['{', ',']).any(own));
            if dotted || inline {
                return true;
            }
        } else if table == "mcp_servers" && own(&line) {
            return true;
        }
    }
    false
}

/// Whether a file or a folder is a reparse point on Windows (a symlink, a junction, a cloud placeholder: it may lead anywhere).
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// A folder that is read from: a real one, not a symlink or any other reparse point (a junction needs no right to be made).
fn is_plain_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|meta| meta.file_type().is_dir() && !is_reparse_point(&meta))
}

/// A file that is read whole, as text, or not at all: a regular file, not a folder, a pipe or a device (opening a pipe can
/// block), not a symlink or any other reparse point (it may lead anywhere: to a pipe, or to a file of another folder), and
/// not bigger than [`MCP_JSON_MAX`].
fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || is_reparse_point(&meta) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MCP_JSON_MAX + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MCP_JSON_MAX).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether the Codex config of the project (`.codex/config.toml` of the lead's folder, and of every folder up to the root of
/// its checkout; a folder that is no checkout has its own only; a `.codex` that is a link is not looked into) or of the user
/// (`config.toml` in `user_dir`, the Codex home) has a server named `ac_team`. A file that cannot be read says nothing: this
/// is a hint, not a gate.
fn codex_config_names_ac_team(cwd: &Path, user_dir: Option<&Path>) -> bool {
    let mut dirs: Vec<&Path> = cwd.ancestors().collect();
    match dirs.iter().position(|dir| dir.join(".git").exists()) {
        Some(root) => dirs.truncate(root + 1),
        None => dirs.truncate(1),
    }
    dirs.iter()
        .map(|dir| dir.join(".codex"))
        .filter(|codex| is_plain_dir(codex))
        .map(|codex| codex.join("config.toml"))
        .chain(user_dir.map(|dir| dir.join("config.toml")))
        .any(|file| read_small(&file).is_some_and(|text| toml_names_ac_team(&text)))
}

/// How Claude writes a server's name into the names of its tools: every character outside `[A-Za-z0-9_-]` is `_`.
fn claude_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A saved task this run (`?2` = its owner prefix) is handing off right now. `pending_discard` marks it instead of
/// deleting it; every other row of the lead it deletes. `pending_count` counts with this same predicate.
const IN_FLIGHT: &str = "kind='worker' AND owner IS NOT NULL AND substr(owner,1,length(?2))=?2 AND COALESCE(json_extract(payload,'$.handoff_started'),0)<>0";

/// What `pending_discard` takes for one lead (S-UB-5): every message, every task it deletes (not in flight for this
/// run, whatever an earlier run marked), and every in-flight task it newly marks discarded.
fn pending_count(
    conn: &rusqlite::Connection,
    lead_id: &str,
    run: &str,
) -> Result<crate::recovery::PendingCount> {
    Ok(conn.query_row(
        &format!("SELECT COALESCE(SUM(kind='worker' AND (NOT ({IN_FLIGHT}) OR json_extract(payload,'$.discarded') IS NULL)),0),COALESCE(SUM(kind='message'),0) FROM team_pending WHERE lead_id=?1"),
        rusqlite::params![lead_id, run],
        |r| {
            Ok(crate::recovery::PendingCount {
                tasks: r.get(0)?,
                messages: r.get(1)?,
            })
        },
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::model::{AddMode, AddProjectInput, PermissionMode};
    use crate::sessions::runtime::NoopRuntime;
    use crate::testing::TestRepo;
    use crate::Core;
    use rusqlite::OptionalExtension;

    // S-OPS-10
    #[test]
    fn local_lead_gets_high_cpu_from_snapshot() {
        use crate::monitor::{Alert, HostSnapshot, HostState};
        let data = crate::testing::temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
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
        assert_eq!(lead.host_id, "local");
        // No monitor reading yet: unknown.
        assert_eq!(core.team.high_cpu_of(&lead), None);
        let alerts: Arc<Mutex<Option<Vec<Alert>>>> =
            Arc::new(Mutex::new(Some(vec![Alert::HighCpu])));
        let shown = alerts.clone();
        core.team.set_local_snapshot(Arc::new(move || {
            shown.lock().unwrap().clone().map(|alerts| HostSnapshot {
                health: None,
                host_id: "local".into(),
                state: HostState::Running,
                sample: None,
                per_core: vec![],
                disks: vec![],
                net_rx_bps: None,
                net_tx_bps: None,
                uptime_s: None,
                alerts,
            })
        }));
        assert_eq!(core.team.high_cpu_of(&lead), Some(true));
        assert_eq!(
            core.team.load(&lead.id, data.path()).unwrap().high_cpu,
            Some(true)
        );
        *alerts.lock().unwrap() = Some(vec![Alert::LowRam]);
        assert_eq!(core.team.high_cpu_of(&lead), Some(false));
        *alerts.lock().unwrap() = None;
        assert_eq!(core.team.high_cpu_of(&lead), None);
        // A lead on another host is not read from this computer (M14-T09).
        *alerts.lock().unwrap() = Some(vec![Alert::HighCpu]);
        let remote = Session {
            host_id: "ssh:box".into(),
            ..lead
        };
        assert_eq!(core.team.high_cpu_of(&remote), None);
    }

    #[test]
    fn worker_numbers_come_from_this_leads_branches_and_names_only() {
        assert_eq!(branch_number("team/otter/3-fix-login", "otter"), Some(3));
        assert_eq!(branch_number("team/otter/12-x", "otter"), Some(12));
        assert_eq!(branch_number("team/otter-2/1-x", "otter"), None);
        assert_eq!(branch_number("team/manta/1-x", "otter"), None);
        assert_eq!(branch_number("team/otter/x-1", "otter"), None);
        assert_eq!(branch_number("feature/otter/1-x", "otter"), None);
        assert_eq!(title_number("otter-w2", "otter"), Some(2));
        assert_eq!(title_number("otter-w2-more", "otter"), None);
        assert_eq!(title_number("manta-w2", "otter"), None);
        assert_eq!(title_number("otter", "otter"), None);
    }

    // S-TEAM-11
    #[test]
    fn a_worker_branch_keeps_the_slug_of_the_title_the_lead_gave() {
        let title = |branch| branch_title(branch, "otter");
        assert_eq!(
            title("team/otter/3-fix-login").as_deref(),
            Some("fix-login")
        );
        assert_eq!(title("team/otter/12-worker").as_deref(), Some("worker"));
        // not a worker branch of this lead, or one without a title
        for branch in [
            "team/manta/3-fix",
            "team/otter-2/3-fix",
            "feature/otter/3-fix",
            "team/otter/x-fix",
            "team/otter/3",
            "team/otter/3-",
        ] {
            assert_eq!(title(branch), None, "{branch}");
        }
    }

    // S-TEAM-11
    #[test]
    fn the_budget_steps_are_80_and_100_percent_and_zero_is_off() {
        assert_eq!(budget_level(0, 0), 0);
        assert_eq!(budget_level(u64::MAX, 0), 0, "no budget, nothing to reach");
        assert_eq!(budget_level(0, 1000), 0);
        assert_eq!(budget_level(799, 1000), 0);
        assert_eq!(budget_level(800, 1000), 1);
        assert_eq!(budget_level(999, 1000), 1);
        assert_eq!(budget_level(1000, 1000), 2);
        assert_eq!(budget_level(5000, 1000), 2);
        // the biggest numbers do not overflow
        assert_eq!(budget_level(u64::MAX - 1, u64::MAX), 1);
        assert_eq!(budget_level(u64::MAX, u64::MAX), 2);
    }

    #[test]
    fn a_project_server_named_ac_team_is_refused_and_others_are_not() {
        let dir = crate::testing::temp_dir();
        assert!(check_mcp_name(dir.path()).is_ok(), "no file");
        let write = |text: &str| std::fs::write(dir.path().join(".mcp.json"), text).unwrap();
        // a file that does not parse is not known to be free of the name: the lead does not start
        write("not json");
        let error = check_mcp_name(dir.path()).unwrap_err().to_string();
        assert_eq!(error, "notice.team_mcp_unreadable");
        write(r#"{"mcpServers":{"docs":{"command":"docs"}}}"#);
        assert!(check_mcp_name(dir.path()).is_ok());
        write(r#"{"mcpServers":{"docs":{},"ac_team":{"command":"x"}}}"#);
        // the UI's notice key: the lead's transcript shows it translated
        let error = check_mcp_name(dir.path()).unwrap_err().to_string();
        assert_eq!(error, "notice.team_mcp_name_taken");
    }

    // S-TEAM-6
    #[test]
    fn a_server_name_that_claude_turns_into_ac_team_is_refused_too() {
        let dir = crate::testing::temp_dir();
        let named = |name: &str| {
            let text = json!({"mcpServers": {"docs": {}, name: {"command": "x"}}}).to_string();
            std::fs::write(dir.path().join(".mcp.json"), text).unwrap();
            check_mcp_name(dir.path())
                .err()
                .map(|error| error.to_string())
        };
        // Claude names the tools of a server after it, every character outside [A-Za-z0-9_-] turned into `_`; a
        // server whose name goes on after `ac_team_` has tools that start like ours (`mcp__ac_team__...`)
        for name in [
            "ac_team",
            "ac.team",
            "ac team",
            "ac:team",
            "ac/team",
            "AC_TEAM",
            "ac_team_x",
            "ac_team__x",
            "ac.team.x",
            "AC_TEAM_X",
        ] {
            assert_eq!(
                named(name).as_deref(),
                Some("notice.team_mcp_name_taken"),
                "{name} is mcp__ac_team to Claude"
            );
        }
        for name in [
            "ac-team", "ac_teams", "ac__team", "team_ac", "ac", "acteam", "ac_tea",
        ] {
            assert_eq!(named(name), None, "{name} is another server");
        }
    }

    // S-TEAM-6
    #[test]
    fn a_file_that_cannot_be_read_as_a_whole_is_not_known_to_be_free() {
        let dir = crate::testing::temp_dir();
        let path = dir.path().join(".mcp.json");
        let checked = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            check_mcp_name(dir.path()).map_err(|error| error.to_string())
        };
        let unreadable = Err("notice.team_mcp_unreadable".to_owned());
        // not JSON: whatever it says, nothing shows that it is free of the name, and the UI says it could not be checked
        assert_eq!(
            checked(br#"{"mcpServers":{"ac_team":{"command":"#),
            unreadable
        );
        assert_eq!(checked(br#"{"mcpServers":{"docs":{"command":"#), unreadable);
        assert_eq!(checked(b"not json"), unreadable);
        assert_eq!(checked(b""), unreadable);
        assert_eq!(checked(b"\xff\xfe {\"docs\": "), unreadable, "not UTF-8");
        // too big to be read as a whole
        let mut big = br#"{"mcpServers":{"docs":{}}}"#.to_vec();
        big.resize((1 << 20) + 1, b' ');
        assert_eq!(checked(&big), unreadable);
        // JSON that defines no server is free
        assert_eq!(checked(b"{}"), Ok(()));
        assert_eq!(checked(b"[]"), Ok(()));
        // a folder where the file should be cannot be read either
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(
            check_mcp_name(dir.path()).unwrap_err().to_string(),
            "notice.team_mcp_unreadable"
        );
        std::fs::remove_dir(&path).unwrap();
        assert!(check_mcp_name(dir.path()).is_ok(), "no file: free");
    }

    // S-TEAM-6
    #[test]
    fn a_folder_named_mcp_json_is_refused_as_unreadable() {
        let dir = crate::testing::temp_dir();
        std::fs::create_dir(dir.path().join(".mcp.json")).unwrap();
        assert_eq!(
            check_mcp_name(dir.path()).unwrap_err().to_string(),
            "notice.team_mcp_unreadable"
        );
    }

    // S-TEAM-7
    #[test]
    fn text_from_the_agent_loses_control_characters_and_bidi_overrides() {
        // a title is one line of plain text: a break or a tab is a space, any other control character is gone
        assert_eq!(
            clean("Fix\u{202E}gnp.exe\u{1b}[31m\0", false),
            "Fixgnp.exe[31m"
        );
        assert_eq!(clean("a\nb\rc\td", false), "a b c d");
        // a task keeps its line breaks and tabs
        assert_eq!(
            clean("a\r\nb\tc\u{7}d\u{2066}e\u{2069}f\u{202A}g\u{85}h", true),
            "a\r\nb\tcdefgh"
        );
        for c in ('\u{202A}'..='\u{202E}').chain('\u{2066}'..='\u{2069}') {
            assert_eq!(clean(&format!("x{c}y"), true), "xy", "{c:?}");
        }
        assert_eq!(
            clean("Sửa lỗi đăng nhập 😀 — ok", false),
            "Sửa lỗi đăng nhập 😀 — ok"
        );
    }

    // S-TEAM-7
    #[test]
    fn invisible_format_characters_are_dropped_from_titles_and_tasks() {
        let invisible = ('\u{200B}'..='\u{200F}') // zero-width space and joiners, direction marks
            .chain('\u{2060}'..='\u{206F}') // word joiner, invisible operators, deprecated format characters
            .chain(['\u{FEFF}', '\u{061C}']) // byte-order mark, Arabic letter mark
            .chain('\u{FE00}'..='\u{FE0F}') // variation selectors
            .chain('\u{E0000}'..='\u{E0FFF}') // tags, variation selectors supplement, the rest of the block
            .chain(['\u{00AD}', '\u{034F}']) // soft hyphen, combining grapheme joiner
            .chain(['\u{115F}', '\u{1160}', '\u{3164}', '\u{FFA0}']) // Hangul fillers
            .chain(['\u{17B4}', '\u{17B5}']) // Khmer inherent vowels
            .chain('\u{180B}'..='\u{180F}') // Mongolian variation selectors, vowel separator
            .chain('\u{FFF9}'..='\u{FFFB}') // interlinear annotation anchor, separator, terminator
            .chain(['\u{2800}']); // braille blank
        for c in invisible {
            for multiline in [false, true] {
                assert_eq!(clean(&format!("a{c}b"), multiline), "ab", "{c:?}");
            }
        }
        // the Unicode line and paragraph separators end a title's one line; a task keeps them
        for c in ['\u{2028}', '\u{2029}'] {
            assert_eq!(clean(&format!("a{c}b"), false), "ab", "{c:?} in a title");
            assert_eq!(
                clean(&format!("a{c}b"), true),
                format!("a{c}b"),
                "{c:?} in a task"
            );
        }
        // what is shown stays: letters of any script, digits, punctuation, a space, an emoji
        assert_eq!(
            clean("Fix #12: ñ é ư ợ 漢字 👍", false),
            "Fix #12: ñ é ư ợ 漢字 👍"
        );
    }

    // S-TEAM-6
    #[test]
    fn a_codex_config_table_for_ac_team_is_seen_in_every_toml_spelling() {
        for text in [
            "[mcp_servers.ac_team]\nenabled = false\n",
            "  [mcp_servers.ac_team]  # mine\r\nenabled = false\r\n",
            "[mcp_servers.ac_team.env]\nX = \"1\"\n",
            "[mcp_servers.\"ac_team\"]\nurl = \"http://x\"\n",
            "[ mcp_servers . 'ac_team' ]\n",
            "model = \"gpt-6\"\nmcp_servers.ac_team.enabled = false\n",
            "mcp_servers.\"ac_team\" = { url = \"http://x\" }\n",
            "[mcp_servers]\ndocs = { command = \"d\" }\nac_team = { enabled = false }\n",
            "[mcp_servers]\n\"ac_team\".url = \"http://x\"\n",
            "mcp_servers = { docs = { command = \"d\" }, ac_team = { enabled = false } }\n",
            "mcp_servers = {ac_team.enabled = false}\n",
        ] {
            assert!(toml_names_ac_team(text), "not seen: {text:?}");
        }
        for text in [
            "",
            "model = \"gpt-6\"\n[projects.'c:\\work']\ntrust_level = \"trusted\"\n",
            "[mcp_servers.ac_team_x]\nenabled = false\n",
            "[mcp_servers.my_ac_team]\nenabled = false\n",
            "[mcp_servers.docs]\ncommand = \"ac_team\"\nac_team = 1\n",
            "[other]\nac_team = 1\n",
            "[other.mcp_servers.ac_team]\n",
            "# [mcp_servers.ac_team]\n# mcp_servers.ac_team.enabled = false\n",
            "[mcp_servers]\ndocs = {}\n",
            "[mcp_servers]\nac_team_x = {}\n",
            "note = \"mcp_servers.ac_team\"\n",
        ] {
            assert!(!toml_names_ac_team(text), "seen by mistake: {text:?}");
        }
    }

    // S-TEAM-6
    #[test]
    fn a_codex_config_of_the_project_or_the_user_is_looked_at_up_to_the_checkouts_root() {
        let write = |dir: &Path, text: &str| {
            std::fs::create_dir_all(dir.join(".codex")).unwrap();
            std::fs::write(dir.join(".codex").join("config.toml"), text).unwrap();
        };
        let own = "[mcp_servers.ac_team]\nenabled = false\n";
        let tmp = crate::testing::temp_dir();
        let (repo, sub) = (tmp.path().join("repo"), tmp.path().join("repo").join("sub"));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let user = tmp.path().join("home");
        std::fs::create_dir_all(&user).unwrap();
        assert!(
            !codex_config_names_ac_team(&sub, Some(&user)),
            "nothing yet"
        );
        // the project's file, in the lead's folder or at the checkout's root
        write(&repo, own);
        assert!(codex_config_names_ac_team(&repo, None));
        assert!(codex_config_names_ac_team(&sub, None));
        // not above the checkout's root (a Codex does not read that as the project's)
        std::fs::remove_dir_all(repo.join(".codex")).unwrap();
        write(tmp.path(), own);
        assert!(!codex_config_names_ac_team(&sub, None));
        // a folder that is no checkout: its own file only. The temp folder may itself sit in a checkout (`npm run check`
        // keeps TMP under target/), so the file above the repo goes first.
        std::fs::remove_dir_all(tmp.path().join(".codex")).unwrap();
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(!codex_config_names_ac_team(&plain, None));
        write(&plain, own);
        assert!(codex_config_names_ac_team(&plain, None));
        // the user's `config.toml` is directly in the Codex home
        std::fs::write(user.join("config.toml"), own).unwrap();
        assert!(codex_config_names_ac_team(&sub, Some(&user)));
        // what is not a file or is too big to read is not looked into, and nothing hangs or fails on it
        std::fs::remove_file(user.join("config.toml")).unwrap();
        std::fs::create_dir(user.join("config.toml")).unwrap();
        assert!(!codex_config_names_ac_team(&sub, Some(&user)));
        std::fs::remove_dir(user.join("config.toml")).unwrap();
        let big = format!("{}{own}", "#".repeat(MCP_JSON_MAX as usize));
        std::fs::write(user.join("config.toml"), big).unwrap();
        assert!(!codex_config_names_ac_team(&sub, Some(&user)));
    }

    // S-TEAM-6
    #[test]
    fn a_codex_lead_is_told_when_the_project_config_has_an_ac_team_of_its_own() {
        let data = crate::testing::temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        // The Codex home of this test is a folder of its own, through the launch settings (the first place `codex_user_dir`
        // looks at): never this machine's CODEX_HOME or ~/.codex.
        let home = data.path().join("codex-home");
        std::fs::create_dir_all(&home).unwrap();
        let mut launch = core.settings.get().unwrap().agents_launch;
        launch.codex.env = vec![("CODEX_HOME".into(), home.to_string_lossy().into_owned())];
        core.settings
            .set(crate::model::SettingsPatch {
                agents_launch: Some(launch),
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
        let lead = |agent| {
            core.sessions
                .create(CreateSessionInput {
                    project_id: project.id.clone(),
                    team: Some(true),
                    agent,
                    ..Default::default()
                })
                .unwrap()
        };
        let told = |lead: &Session| {
            core.sessions
                .transcript_tail(&lead.id, 100)
                .unwrap()
                .iter()
                .filter(|row| matches!(&row.event, AgentEvent::Notice { text } if text == CODEX_OWN_SERVER))
                .count()
        };
        std::fs::create_dir_all(data.path().join(".codex")).unwrap();
        std::fs::write(
            data.path().join(".codex").join("config.toml"),
            "[mcp_servers.ac_team]\nenabled = false\n",
        )
        .unwrap();
        // a Codex lead starts, and its transcript says what is in the way (the connection is the app's: see launch.rs)
        let codex = lead(AgentKind::Codex);
        let (args, _) = core.team.lead_launch(&codex).unwrap();
        assert!(args
            .iter()
            .any(|arg| arg == "mcp_servers.ac_team.enabled=true"));
        assert_eq!(told(&codex), 1);
        // a Claude lead reads no Codex config
        let claude = lead(AgentKind::Claude);
        core.team.lead_launch(&claude).unwrap();
        assert_eq!(told(&claude), 0);
        // once per session: the same lead started again (a wake, a restart) is not told again
        core.team.lead_launch(&codex).unwrap();
        core.team.lead_exited(&codex.id);
        core.team.lead_launch(&codex).unwrap();
        assert_eq!(told(&codex), 1, "one notice for two more launches");
        // another session is told for itself
        let second = lead(AgentKind::Codex);
        core.team.lead_launch(&second).unwrap();
        assert_eq!(told(&second), 1);
        // the user's own config, in the Codex home of the settings, is looked at too: in a folder with none of its own
        std::fs::remove_dir_all(data.path().join(".codex")).unwrap();
        let third = lead(AgentKind::Codex);
        core.team.lead_launch(&third).unwrap();
        assert_eq!(
            told(&third),
            0,
            "nothing in the project, nothing in the home"
        );
        std::fs::write(
            home.join("config.toml"),
            "[mcp_servers.ac_team]
enabled = false
",
        )
        .unwrap();
        let fourth = lead(AgentKind::Codex);
        core.team.lead_launch(&fourth).unwrap();
        assert_eq!(told(&fourth), 1);
    }

    // S-TEAM-6 (M10-T27 review, S6): a config that is a link is not read: it may lead anywhere, to a pipe that blocks or to a
    // file of another folder
    #[test]
    fn a_codex_config_that_is_a_link_is_not_read() {
        let tmp = crate::testing::temp_dir();
        let own = "[mcp_servers.ac_team]
enabled = false
";
        let real = tmp.path().join("real.toml");
        std::fs::write(&real, own).unwrap();
        assert_eq!(
            read_small(&real).as_deref(),
            Some(own),
            "a regular file is read"
        );
        let project = tmp.path().join("project");
        std::fs::create_dir_all(project.join(".codex")).unwrap();
        let link = project.join(".codex").join("config.toml");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&real, &link);
        #[cfg(not(windows))]
        let made = std::os::unix::fs::symlink(&real, &link);
        match made {
            Ok(()) => {
                assert!(read_small(&link).is_none(), "a symlink is not read");
                assert!(!codex_config_names_ac_team(&project, None));
            }
            // creating a link needs a right this account may not have: the regular file above is what is proved then
            Err(error) => eprintln!("S6 link case skipped, no link could be made: {error}"),
        }
        std::fs::write(project.join(".codex").join("config2.toml"), own).unwrap();
        assert!(read_small(&project.join(".codex").join("config2.toml")).is_some());
    }

    // S-TEAM-6 (M10-T27 review round 2, S6): the folder `.codex` that is a link leads anywhere too, and a junction (unlike a
    // symlink) is made by any account: what is in it is not read
    #[cfg(windows)]
    #[test]
    fn a_codex_folder_that_is_a_link_is_not_read() {
        let tmp = crate::testing::temp_dir();
        let own = "[mcp_servers.ac_team]\nenabled = false\n";
        let elsewhere = tmp.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("config.toml"), own).unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        let link = project.join(".codex");
        let made = crate::proc::cmd("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "no junction: {made:?}");
        assert!(
            read_small(&link.join("config.toml")).is_some(),
            "the file is there, behind the link"
        );
        assert!(
            !codex_config_names_ac_team(&project, None),
            "a link as the folder"
        );
        // the same file in a real folder is read
        std::fs::remove_dir(&link).unwrap();
        std::fs::create_dir_all(&link).unwrap();
        std::fs::write(link.join("config.toml"), own).unwrap();
        assert!(codex_config_names_ac_team(&project, None));
    }

    /// A core in which nothing runs, and a team lead with the endpoint the chat runtime would give it.
    struct Rig {
        core: Core,
        lead: Session,
        _repo: TestRepo,
        _data: crate::testing::TestDir,
    }

    fn rig() -> Rig {
        rig_with_endpoint(true)
    }

    fn rig_with_endpoint(endpoint: bool) -> Rig {
        rig_with_sink(endpoint, RecordingSink::new())
    }

    fn rig_with_sink(endpoint: bool, sink: Arc<RecordingSink>) -> Rig {
        let repo = TestRepo::new();
        let data = crate::testing::temp_dir();
        let core = Core::open_with_runtime(data.path(), sink, Arc::new(NoopRuntime)).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into_owned(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        if endpoint {
            core.team.lead_launch(&lead).unwrap();
        } else {
            core.team.lock().live.insert(lead.id.clone());
        }
        Rig {
            core,
            lead,
            _repo: repo,
            _data: data,
        }
    }

    fn terminal_worker_rig() -> (crate::testing::TestDir, Core, Session, Session) {
        let data = crate::testing::temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        // A routing regression must never invoke an installed, authenticated CLI.
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            core.chat.set_test_program(agent, "cmd.exe".into(), vec![]);
        }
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
        core.team.lock().live.insert(lead.id.clone());
        let worker = core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: project.id,
                    mode: SessionMode::Terminal,
                    name: Some(launch::worker_name(&lead.creature, 1)),
                    ..Default::default()
                },
                &lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        (data, core, lead, worker)
    }

    #[test]
    fn round1_terminal_send_is_unsupported() {
        let (_data, core, lead, worker) = terminal_worker_rig();
        let result = core.team.send(&lead.id, "w1", "work");
        core.chat.stop(&worker.id).unwrap();
        assert!(
            matches!(result, Err(CoreError::Invalid(ref message)) if message == "terminal worker: not supported yet"),
            "terminal send must be explicitly unsupported"
        );
        assert!(core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn round1_terminal_retry_and_replace_are_unsupported() {
        let (_data, core, _lead, worker) = terminal_worker_rig();
        for agent in [None, Some(AgentKind::Claude), Some(AgentKind::Codex)] {
            let result = core.team.retry(&worker.id, agent);
            assert!(
                matches!(result, Err(CoreError::Invalid(ref message)) if message == "terminal worker: not supported yet"),
                "terminal retry/replace must be explicitly unsupported"
            );
        }
        assert_eq!(core.sessions.list().unwrap().len(), 2);
    }
    #[test]
    fn m38_terminal_worker_retry_does_not_consume_or_replace() {
        let (_data, core, lead, worker) = terminal_worker_rig();
        core.db
            .conn()
            .execute(
                "INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at)
             VALUES ('task',?1,'worker',?2,1,'{}','now')",
                rusqlite::params![lead.id, worker.id],
            )
            .unwrap();
        let work = pending(&core, &lead.id, "worker");
        let before = serde_json::to_value(core.sessions.list().unwrap()).unwrap();
        let transcript = core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .len();
        core.team.lock().retrying.insert(worker.id.clone());

        for agent in [None, Some(AgentKind::Claude), Some(AgentKind::Codex)] {
            let result = core.team.retry(&worker.id, agent);
            assert!(
                matches!(result, Err(CoreError::Invalid(ref message)) if message == "terminal worker: not supported yet"),
                "terminal retry must refuse before the in-flight check: {result:?}"
            );
        }

        assert!(core.team.lock().retrying.remove(&worker.id));
        assert_eq!(pending(&core, &lead.id, "worker"), work);
        assert_eq!(
            serde_json::to_value(core.sessions.list().unwrap()).unwrap(),
            before
        );
        assert_eq!(
            core.sessions
                .transcript_tail(&worker.id, 100)
                .unwrap()
                .len(),
            transcript
        );
    }
    #[cfg(windows)]
    #[test]
    fn m38_grid_send_refuses_at_the_shared_terminal_boundary() {
        struct Writer(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Writer {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (data, core, lead, worker) = terminal_worker_rig();
        let id = &worker.id;
        core.pty
            .open(
                id,
                crate::pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: data.path().into(),
                    env: vec![],
                    env_remove: vec![],
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        let writes = Arc::new(Mutex::new(Vec::new()));
        core.pty
            .writer_for_test(id, Box::new(Writer(writes.clone())));

        for (agent, output) in [
            (AgentKind::Claude, &b"Trust this workspace?"[..]),
            (AgentKind::Codex, &b"\x1b]7501;state=blocked\x07"[..]),
            (
                AgentKind::Codex,
                &b"\x1b]7501;state=idle\x07Answer this question"[..],
            ),
        ] {
            core.terminal.test_starting_worker(id, agent);
            core.terminal.test_output(id, output);
            // The Grid's earlier ready state is no longer authoritative at the send boundary.
            core.db
                .conn()
                .execute(
                    "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                    [id],
                )
                .unwrap();
            assert_eq!(
                core.terminal_send_text(id, "yes").unwrap_err().code(),
                crate::error::ErrorCode::InputRefusedPrompt
            );
        }
        assert!(core.team.send(&lead.id, "w1", "yes").is_err());
        assert!(writes.lock().unwrap().is_empty());
        core.pty.kill(id).unwrap();
    }
    #[test]
    fn m38_unnumbered_member_does_not_block_team_writes() {
        let (r, _) = counted_rig();
        let team = &r.core.team;
        let lead = &r.lead.id;
        let mut settings = r.core.settings.get().unwrap().team;
        settings.max_workers_per_session = 2;
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();

        let worker = message_worker(&r);
        let renamed = message_worker_n(&r, 2);
        r.core.chat.test_successful_handle(&worker.id);
        r.core.chat.test_successful_handle(&renamed.id);
        let queued = queue_job(&r, "work after a slot frees").unwrap();
        assert_eq!(queued["worker"], "w3");
        assert_eq!(queued["status"], "queued");

        r.core
            .sessions
            .update(
                &renamed.id,
                crate::model::SessionPatch {
                    title: Some("Renamed worker".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        // Simulate handle lookup after restart, when only the stored titles remain.
        team.lock().teams.get_mut(lead).unwrap().workers.clear();

        team.send(lead, "w1", "keep working")
            .expect("a renamed sibling must not block sending to w1");
        assert_eq!(team.wait(lead, "w1", 0).unwrap()["state"], "running");
        assert!(matches!(
            team.wait(lead, "w2", 0),
            Err(CoreError::Invalid(text)) if text == "no such worker: w2"
        ));
        assert_eq!(team.view(lead).unwrap().running, 2);
        assert!(
            team.pick_for(None).unwrap().is_none(),
            "both slots are occupied"
        );
        assert_eq!(team.stop(lead, "w1").unwrap()["status"], "stopped");
        assert_eq!(team.view(lead).unwrap().running, 1);
        let (job, _held, _claim, _permits) = team.pick_for(None).unwrap().unwrap();
        assert_eq!(job.handle(), "w3");
    }

    #[test]
    fn m38_roster_read_failure_is_not_empty_success() {
        let r = pending_rig();
        let team = &r.core.team;
        let lead = &r.lead.id;
        let snapshot = || serde_json::to_value(team.view(lead).unwrap()).unwrap();

        assert_eq!(
            snapshot()["roster_state"],
            "current",
            "an empty roster is authoritative"
        );
        assert_eq!(team.status(lead).unwrap()["workers"], json!([]));
        assert!(
            matches!(team.wait(lead, "any", 0), Err(CoreError::Invalid(text)) if text == "no workers")
        );

        let worker = message_worker(&r);
        team.lock().teams.get_mut(lead).unwrap().workers.clear();
        assert_eq!(snapshot()["roster_state"], "current");
        assert_eq!(team.status(lead).unwrap()["workers"][0]["worker"], "w1");
        let job = queue_job(&r, "keep this queued").unwrap();
        let handle = job["worker"].as_str().unwrap();
        let queued = pending(&r.core, lead, "worker");
        assert_eq!(queued.len(), 1);

        // A BLOB in a TEXT column makes SQLite fail to decode this worker, while the lead still reads.
        r.core
            .db
            .conn()
            .execute("UPDATE sessions SET title=X'80' WHERE id=?1", [&worker.id])
            .unwrap();
        assert_eq!(snapshot()["roster_state"], "unavailable");
        assert_eq!(
            team.wait(lead, "any", 0).unwrap()["roster_state"],
            "unavailable"
        );
        assert_eq!(team.status(lead).unwrap()["roster_state"], "unavailable");
        assert!(team
            .send(lead, "w1", "do not act on old roster data")
            .is_err());
        assert!(team.stop(lead, handle).is_err());
        assert_eq!(pending(&r.core, lead, "worker"), queued);

        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET title=?2 WHERE id=?1",
                [&worker.id, &worker.title],
            )
            .unwrap();
        assert_eq!(snapshot()["roster_state"], "current");
        team.stop(lead, handle).unwrap();
        assert!(pending(&r.core, lead, "worker").is_empty());
    }

    #[cfg(windows)]
    fn stop_terminal_worker(all: bool) {
        let (data, core, lead, worker) = terminal_worker_rig();
        core.pty
            .open(
                &worker.id,
                crate::pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: data.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        let count = if all {
            core.team.stop_all(&lead.id).unwrap()
        } else {
            core.team.stop(&lead.id, "w1").unwrap();
            1
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while core.terminal.is_running(&worker.id) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let alive = core.terminal.is_running(&worker.id);
        let state = core.sessions.get(&worker.id).unwrap().state;
        core.pty.kill_all_and_wait();
        assert_eq!(count, 1, "stop_all must count a terminal worker");
        assert!(!alive, "stop must end the terminal worker PTY");
        assert_eq!(state, SessionState::Sleeping);
        assert!(!core.chat.is_running(&worker.id));
    }

    #[test]
    #[cfg(windows)]
    fn round1_stop_terminal_worker_ends_pty() {
        stop_terminal_worker(false);
    }

    #[test]
    #[cfg(windows)]
    fn round1_stop_all_terminal_workers_ends_pty() {
        stop_terminal_worker(true);
    }

    #[test]
    fn round1_terminal_mode_obeys_current_lead_cap() {
        use crate::model::PermissionMode::*;
        assert_eq!(
            terminal_worker_mode(Ask, Plan),
            Plan,
            "current lead Plan must cap stored Ask"
        );
        assert_eq!(terminal_worker_mode(AcceptEdits, Ask), Ask);
        assert_eq!(terminal_worker_mode(Plan, Ask), Plan);
        assert_eq!(terminal_worker_mode(Ask, AcceptEdits), Ask);
        assert_eq!(terminal_worker_mode(Bypass, AcceptEdits), AcceptEdits);
    }

    fn job_of(lead_id: &str, n: u32) -> Queued {
        Queued {
            restore_session: None,
            resume_only: false,
            queue_id: new_id(),
            lead_id: lead_id.into(),
            n,
            title: "Job".into(),
            agent: AgentKind::Claude,
            edit: false,
            task: "Work.".into(),
            reason: QueueReason::SessionLimit,
            starting: false,
            generation: 0,
            user: false,
        }
    }

    fn restore_rig() -> (Rig, Session) {
        let r = pending_rig();
        let worker = message_worker(&r);
        r.core.db.conn().execute("UPDATE sessions SET lost_reason='app_stopped',lost_boot_id='boot',state='sleeping' WHERE id IN (?1,?2)", rusqlite::params![r.lead.id,worker.id]).unwrap();
        r.core.team.lock().live.remove(&r.lead.id);
        (r, worker)
    }

    fn restore_ok(r: &Rig) -> crate::recovery::TeamRestoreReport {
        r.core
            .team
            .restore_with(
                &r.lead.id,
                &|session| {
                    if session.id == r.lead.id {
                        r.core.team.tokens.issue(&session.id, true);
                        r.core.team.lock().live.insert(session.id.clone());
                    }
                    r.core.chat.test_successful_handle(&session.id);
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap()
    }

    fn lost_event_count(sink: &RecordingSink) -> usize {
        sink.events()
            .iter()
            .filter(|event| matches!(event, CoreEvent::LostChanged))
            .count()
    }

    // S-UB-2
    #[test]
    fn team_restore_emits_for_running_lost_lead() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        r.core.chat.test_successful_handle(&r.lead.id);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET lost_reason='app_stopped' WHERE id=?1",
                [&r.lead.id],
            )
            .unwrap();
        let report = r.core.team.restore(&r.lead.id).unwrap();
        assert!(matches!(
            report.members[0].1,
            crate::recovery::MemberOutcome::Restored
        ));
        assert!(r.core.team.lost_identity(&r.lead.id).unwrap().is_none());
        assert_eq!(
            lost_event_count(&sink),
            1,
            "clearing Lost on a running lead emits once"
        );
    }

    // S-UB-2
    #[test]
    fn team_restore_batches_chat_wakes() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        let workers = [message_worker_n(&r, 1), message_worker_n(&r, 2)];
        r.core.chat.test_successful_handle(&r.lead.id);
        let mut settings = r.core.settings.get().unwrap().team;
        settings.min_free_ram_mb = 0;
        settings.min_free_disk_gb = 0;
        settings.max_workers_per_session = 2;
        settings.max_workers_global = 2;
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();
        for worker in &workers {
            r.core
                .db
                .conn()
                .execute(
                    "UPDATE sessions SET state='sleeping',lost_reason='app_stopped' WHERE id=?1",
                    [&worker.id],
                )
                .unwrap();
        }
        let report = r
            .core
            .team
            .restore_with_lost(
                &r.lead.id,
                &|session, lost_changed| {
                    let (_, changed) = r
                        .core
                        .sessions
                        .set_restore_state(&session.id, StateInput::Woke)?;
                    *lost_changed |= changed;
                    r.core.chat.test_successful_handle(&session.id);
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert!(
            report
                .members
                .iter()
                .all(|(_, outcome)| matches!(outcome, crate::recovery::MemberOutcome::Restored)),
            "{report:?}"
        );
        assert_eq!(
            lost_event_count(&sink),
            1,
            "two chat wakes emit one LostChanged"
        );
    }

    // S-UB-2
    #[test]
    fn team_restore_emits_after_failed_start_restores_lost_row() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        r.core.db.conn().execute("UPDATE sessions SET state='sleeping',lost_reason='app_stopped',lost_boot_id='boot' WHERE id=?1", [&r.lead.id]).unwrap();
        let report = r
            .core
            .team
            .restore_with_lost(
                &r.lead.id,
                &|session, lost_changed| {
                    let (_, changed) = r
                        .core
                        .sessions
                        .set_restore_state(&session.id, StateInput::Woke)?;
                    *lost_changed |= changed;
                    assert_eq!(
                        lost_event_count(&sink),
                        0,
                        "a failed launch must not emit before Lost is written back"
                    );
                    Err(CoreError::Process("fixture launch failure".into()))
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert!(matches!(
            report.members[0].1,
            crate::recovery::MemberOutcome::NotRestored { .. }
        ));
        assert_eq!(
            r.core.team.lost_identity(&r.lead.id).unwrap(),
            Some(("app_stopped".into(), Some("boot".into())))
        );
        assert_eq!(
            lost_event_count(&sink),
            1,
            "a failed start that re-marks Lost emits once"
        );
    }

    // S-UB-2
    #[test]
    fn unrelated_session_changed_during_restore_is_delivered() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        r.core.db.conn().execute(
            "INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at,team_role,lost_reason)
             VALUES ('unrelated',?1,'local','Other lead','otter','claude','chat','sleeping','now','now','lead','app_stopped')",
            [&r.lead.project_id],
        ).unwrap();
        r.core
            .team
            .restore_with(
                &r.lead.id,
                &|_| {
                    r.core
                        .sessions
                        .set_state_input("unrelated", StateInput::Woke)?;
                    assert!(sink.events().iter().any(|event| matches!(event,
                        CoreEvent::SessionChanged(session) if session.id == "unrelated"
                    )));
                    assert_eq!(
                        lost_event_count(&sink),
                        1,
                        "the unrelated wake emits before the restore returns"
                    );
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert_eq!(lost_event_count(&sink), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_refused_message_has_no_marker() {
        let r = pending_rig();
        let worker = message_worker(&r);
        r.core.chat.test_successful_handle(&worker.id);
        let message = r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        let report = r
            .core
            .team
            .restore_with(&r.lead.id, &|_| Ok(()), &|id, queued| {
                r.core.chat.stop_for_team(id)?;
                r.core.chat.restore_queue_send_now(id, queued).map(|_| ())
            })
            .unwrap();
        assert_eq!(report.messages_delivered, 0);
        assert!(!r.core.queue.is_sending(&message.id).unwrap());
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_snapshot_preserves_concurrent_spawn() {
        let r = pending_rig();
        queue_job(&r, "old").unwrap();
        r.core.team.lock().live.remove(&r.lead.id);
        r.core
            .team
            .restore_with(
                &r.lead.id,
                &|_| {
                    r.core.team.lock().live.insert(r.lead.id.clone());
                    queue_job(&r, "new")?;
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert_eq!(r.core.team.lock().queue.len(), 2);
    }

    // S-UB-5
    #[test]
    fn team_restore_snapshot_drops_concurrent_cancel() {
        let r = pending_rig();
        queue_job(&r, "old").unwrap();
        r.core.team.lock().live.remove(&r.lead.id);
        r.core
            .team
            .restore_with(
                &r.lead.id,
                &|_| {
                    r.core.team.lock().live.insert(r.lead.id.clone());
                    r.core.team.stop_all(&r.lead.id)?;
                    Ok(())
                },
                &|_, _| panic!("cancelled work must not send"),
            )
            .unwrap();
        assert!(r.core.team.lock().queue.is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_immediate_failed_start_keeps_task() {
        let r = pending_rig();
        r.core.team.lock().starting.clear();
        r.core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        assert!(queue_job(&r, "saved").is_err());
        let saved = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(saved.len(), 1);
        let workers = r.core.team.workers_of(&r.lead.id).unwrap();
        assert_eq!(workers.len(), 1);
        r.core.chat.test_successful_handle(&workers[0].id);
        assert_eq!(restore_ok(&r).queue_restored, 1);
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_session_sleep_cancels_linked_task() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?1 WHERE lead_id=?2",
                rusqlite::params![worker.id, r.lead.id],
            )
            .unwrap();
        r.core.chat.test_successful_handle(&worker.id);
        r.core.sleep_session(&worker.id).unwrap();
        let report = restore_ok(&r);
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert!(report
            .members
            .contains(&(worker.id, crate::recovery::MemberOutcome::LeftStopped)));
    }

    // S-UB-5
    #[test]
    fn team_restore_two_cut_turns_keep_both_news() {
        let r = pending_rig();
        for _ in 0..2 {
            r.core
                .db
                .conn()
                .execute(
                    "UPDATE sessions SET state='working' WHERE id=?1",
                    [&r.lead.id],
                )
                .unwrap();
            r.core.sessions.record_team_stop(&r.lead.id).unwrap();
            r.core.team.lock().live.remove(&r.lead.id);
            r.core.chat.stop_for_team(&r.lead.id).unwrap();
            restore_ok(&r);
        }
        let news = r.core.team.wait(&r.lead.id, "any", 0).unwrap();
        assert_eq!(news["workers"].as_array().unwrap().len(), 2);
    }

    // S-UB-5
    #[test]
    fn team_restore_deleted_resume_only_never_creates_worker() {
        let r = pending_rig();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET lost_reason='app_stopped' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        restore_ok(&r);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        r.core.sessions.delete(&worker.id, false).unwrap();
        r.core.team.lock().starting.clear();
        let report = restore_ok(&r);
        assert!(r.core.team.workers_of(&r.lead.id).unwrap().is_empty());
        assert!(report.members.contains(&(
            worker.id,
            crate::recovery::MemberOutcome::NotRestored {
                reason: "session_deleted".into()
            }
        )));
    }

    // S-UB-5
    #[test]
    fn team_restore_lead_first_or_nothing() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core.queue.push(&worker.id, "saved message", &[]).unwrap();
        r.core.db.conn().execute("UPDATE sessions SET lost_reason='app_stopped',state='sleeping' WHERE id IN (?1,?2)", rusqlite::params![r.lead.id,worker.id]).unwrap();
        r.core.team.lock().live.remove(&r.lead.id);
        let calls = Mutex::new(Vec::new());
        let report = r
            .core
            .team
            .restore_with(
                &r.lead.id,
                &|s| {
                    calls.lock().unwrap().push(s.id.clone());
                    Err(CoreError::Invalid("launch failed".into()))
                },
                &|_, _| panic!("lead failure must not deliver"),
            )
            .unwrap();
        assert_eq!(
            calls.lock().unwrap().as_slice(),
            std::slice::from_ref(&r.lead.id)
        );
        assert!(report
            .members
            .iter()
            .all(|(_, o)| matches!(o, crate::recovery::MemberOutcome::NotRestored { .. })));
        assert_eq!(r.core.recovery().lost_list().unwrap().len(), 2);
        assert_eq!((report.queue_restored, report.messages_delivered), (0, 0));
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
    }

    // S-UB-5
    #[test]
    fn stopped_on_purpose_stay_stopped() {
        let (r, worker) = restore_rig();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.chat.test_successful_handle(&worker.id);
        r.core.team.stop_all(&r.lead.id).unwrap();
        assert!(restore_ok(&r)
            .members
            .contains(&(worker.id, crate::recovery::MemberOutcome::LeftStopped)));
    }

    // S-UB-5
    #[test]
    fn workers_through_admission_may_queue() {
        let (r, worker) = restore_rig();
        let report = restore_ok(&r);
        assert!(report
            .members
            .contains(&(worker.id.clone(), crate::recovery::MemberOutcome::Queued)));
        assert_eq!(r.core.team.view(&r.lead.id).unwrap().queued.len(), 1);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        assert!(r
            .core
            .recovery()
            .lost_list()
            .unwrap()
            .iter()
            .any(|e| e.session_id == worker.id));
        let saved = pending(&r.core, &r.lead.id, "worker");
        r.core.team.lock().queue.clear();
        restore_ok(&r);
        assert_eq!(
            pending(&r.core, &r.lead.id, "worker")
                .iter()
                .map(|row| &row.0)
                .collect::<Vec<_>>(),
            saved.iter().map(|row| &row.0).collect::<Vec<_>>()
        );
        assert_eq!(r.core.team.view(&r.lead.id).unwrap().queued.len(), 1);
    }

    // S-UB-5
    #[test]
    fn queue_order_kept() {
        let r = pending_rig();
        queue_job(&r, "first").unwrap();
        queue_job(&r, "second").unwrap();
        let before = pending(&r.core, &r.lead.id, "worker");
        let worker = message_worker_n(&r, 2);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?2 WHERE id=?1",
                rusqlite::params![before[1].0, worker.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET lost_reason='app_stopped' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.team.lock().queue.clear();
        restore_ok(&r);
        assert_eq!(
            r.core
                .team
                .lock()
                .queue
                .iter()
                .map(|q| q.queue_id.clone())
                .collect::<Vec<_>>(),
            before.iter().map(|r| r.0.clone()).collect::<Vec<_>>()
        );
        assert_eq!(
            pending(&r.core, &r.lead.id, "worker")
                .iter()
                .map(|r| &r.0)
                .collect::<Vec<_>>(),
            before.iter().map(|r| &r.0).collect::<Vec<_>>()
        );
    }
    // S-TEAM-8
    #[test]
    fn m38_admission_picks_the_oldest_eligible_worker() {
        let r = pending_rig();
        let first = queue_job(&r, "first").unwrap();
        let second = queue_job(&r, "second").unwrap();
        assert_eq!(first["position"], 1);
        assert_eq!(second["position"], 2);
        assert!(r.core.team.pick_for(None).unwrap().is_none());

        r.core.team.lock().starting.clear();
        let (job, _held, _claim, _permits) = r.core.team.pick_for(None).unwrap().unwrap();
        assert_eq!(job.handle(), first["worker"].as_str().unwrap());
    }

    #[test]
    fn m38_queue_keeps_claimed_job_when_roster_becomes_incomplete() {
        let r = pending_rig();
        let team = &r.core.team;
        let lead = &r.lead.id;
        let worker = message_worker(&r);
        let duplicate = message_worker_n(&r, 2);
        team.lock().teams.get_mut(lead).unwrap().workers.clear();
        queue_job(&r, "preserve this task").unwrap();
        let queued = pending(&r.core, lead, "worker");

        let db = r.core.db.clone();
        team.set_test_point(move |phase, _| {
            if phase == "picked" {
                db.conn()
                    .execute(
                        "UPDATE sessions SET title=?2 WHERE id=?1",
                        [&duplicate.id, &worker.title],
                    )
                    .unwrap();
            }
        });
        team.lock().starting.clear();
        assert!(team.drain_for(None).unwrap().is_empty());
        assert_eq!(pending(&r.core, lead, "worker"), queued);
        assert_eq!(r.core.sessions.list().unwrap().len(), 3);
        assert_eq!(team.view(lead).unwrap().queued.len(), 1);
        assert_eq!(team.status(lead).unwrap()["roster_state"], "incomplete");
        assert_eq!(
            team.wait(lead, "w1", 0).unwrap()["roster_state"],
            "incomplete"
        );
        assert!(matches!(
            team.send(lead, "w1", "ambiguous target"),
            Err(CoreError::Conflict(text)) if text == ROSTER_NOT_CURRENT
        ));
        assert!(matches!(
            team.stop(lead, "w1"),
            Err(CoreError::Conflict(text)) if text == ROSTER_NOT_CURRENT
        ));
    }

    // S-UB-5
    #[test]
    fn team_restore_message_crash_before_delete_is_uncertain() {
        let (r, worker) = restore_rig();
        r.core.team.lock().starting.clear();
        restore_ok(&r);
        r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_message_ack BEFORE DELETE ON team_pending WHEN OLD.kind='message' BEGIN SELECT RAISE(ABORT,'crash before delete'); END;").unwrap();
        let sends = std::sync::atomic::AtomicUsize::new(0);
        let send = |_: &str, id: &str| {
            r.core.queue.mark_sending(id)?;
            sends.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        let _ = r.core.team.restore_with(&r.lead.id, &|_| Ok(()), &send);
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_message_ack;")
            .unwrap();
        let report = r
            .core
            .team
            .restore_with(&r.lead.id, &|_| Ok(()), &send)
            .unwrap();
        assert_eq!(sends.load(Ordering::SeqCst), 1);
        assert_eq!((report.messages_delivered, report.messages_total), (0, 1));
        assert!(report.members.contains(&(
            worker.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "delivery_uncertain".into()
            }
        )));
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_message_never_wakes_stopped_runtime() {
        let r = pending_rig();
        let worker = message_worker(&r);
        let message = r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        r.core
            .chat
            .set_test_program(worker.agent, "cmd.exe".into(), vec![]);
        let before = r.core.sessions.get(&worker.id).unwrap();
        assert!(r
            .core
            .chat
            .restore_queue_send_now(&worker.id, &message.id)
            .is_err());
        assert_eq!(r.core.sessions.get(&worker.id).unwrap().state, before.state);
        assert!(!r.core.chat.is_running(&worker.id));
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_codex_pipe_write_is_not_an_ack() {
        let r = pending_rig();
        r.core.chat.test_successful_handle(&r.lead.id);
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET agent='codex' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let writes = r.core.chat.test_successful_handle(&worker.id);
        let message = r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        let report = r.core.team.restore(&r.lead.id).unwrap();
        assert_eq!(report.messages_delivered, 0);
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert!(report.members.contains(&(
            worker.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "delivery_uncertain".into()
            }
        )));
        assert!(r.core.queue.is_sending(&message.id).unwrap());
        assert!(r.core.chat.queue_send_now(&worker.id, &message.id).is_err());
        r.core.team.restore(&r.lead.id).unwrap();
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_cancelled_row_is_not_handed_off() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        r.core
            .db
            .conn()
            .execute("DELETE FROM team_pending WHERE lead_id=?1", [&r.lead.id])
            .unwrap();
        r.core.team.lock().starting.clear();
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        assert!(r.core.team.workers_of(&r.lead.id).unwrap().is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_failed_handoff_stops_runtime_and_reports_failure() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?1 WHERE lead_id=?2",
                rusqlite::params![worker.id, r.lead.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let writes = r.core.chat.test_successful_handle(&worker.id);
        r.core.team.lock().starting.clear();
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_task_write BEFORE INSERT ON transcript WHEN json_extract(NEW.event_json,'$.type')='user_message' BEGIN SELECT RAISE(ABORT,'handoff write failed'); END;").unwrap();
        let report = restore_ok(&r);
        assert!(!r.core.chat.is_running(&worker.id));
        assert!(writes.lock().unwrap().is_empty());
        assert!(report.members.contains(&(
            worker.id,
            crate::recovery::MemberOutcome::NotRestored {
                reason: "worker_restore_failed".into()
            }
        )));
        assert_eq!(report.queue_restored, 0);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_member_reports_its_failed_drain() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?1 WHERE lead_id=?2",
                rusqlite::params![worker.id, r.lead.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.sessions.record_team_stop(&worker.id).unwrap();
        r.core.chat.test_successful_handle(&worker.id);
        r.core.team.lock().starting.clear();
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_drain_news BEFORE INSERT ON settings WHEN NEW.key LIKE 'team.restore.news:%' BEGIN SELECT RAISE(ABORT,'news failed'); END;").unwrap();
        let report = restore_ok(&r);
        assert!(r.core.chat.is_running(&worker.id));
        assert!(report.members.contains(&(
            worker.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "worker_restore_failed".into()
            }
        )));
        assert_eq!(report.queue_restored, 0);
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_drain_news;")
            .unwrap();
        assert_eq!(restore_ok(&r).queue_restored, 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_deleted_worker_keeps_task() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?1 WHERE lead_id=?2 AND kind='worker'",
                rusqlite::params![worker.id, r.lead.id],
            )
            .unwrap();
        r.core.sessions.delete(&worker.id, false).unwrap();
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        r.core.team.lock().starting.clear();
        r.core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        restore_ok(&r);
        let replacements = r.core.team.workers_of(&r.lead.id).unwrap();
        assert_eq!(replacements.len(), 1);
        assert_ne!(replacements[0].id, worker.id);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_failed_first_start_retries_and_reports_truth() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        let row = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?2 WHERE id=?1",
                rusqlite::params![row, worker.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='sleeping',lost_reason=NULL WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.team.lock().starting.clear();
        r.core.team.lock().queue.clear();
        r.core
            .chat
            .set_test_program(worker.agent, "missing-team-test-program.exe".into(), vec![]);
        let report = restore_ok(&r);
        assert_eq!(report.queue_restored, 0);
        assert!(report.members.contains(&(
            worker.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "worker_restore_failed".into()
            }
        )));
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        r.core.chat.test_successful_handle(&worker.id);
        let report = restore_ok(&r);
        assert_eq!(report.queue_restored, 1);
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_failed_first_start_can_be_stopped_on_purpose() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE team_pending SET worker_id=?1 WHERE lead_id=?2 AND kind='worker'",
                rusqlite::params![worker.id, r.lead.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='sleeping',lost_reason=NULL WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.team.lock().starting.clear();
        r.core.team.lock().queue.clear();
        r.core
            .chat
            .set_test_program(worker.agent, "missing-team-test-program.exe".into(), vec![]);
        restore_ok(&r);
        r.core.team.stop(&r.lead.id, "w1").unwrap();
        let report = restore_ok(&r);
        assert!(report
            .members
            .contains(&(worker.id, crate::recovery::MemberOutcome::LeftStopped)));
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_idle_loss_has_no_cut_notice() {
        let (r, worker) = restore_rig();
        r.core.team.lock().starting.clear();
        restore_ok(&r);
        let items = r
            .core
            .sessions
            .transcript_page(&worker.id, None, 100)
            .unwrap()
            .items;
        assert!(!items.iter().any(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.team_restored_cut")));
    }

    // S-UB-5
    #[test]
    fn team_restore_live_lead_keeps_recorded_cut_news() {
        let r = pending_rig();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&r.lead.id],
            )
            .unwrap();
        r.core.sessions.record_team_stop(&r.lead.id).unwrap();
        // The existing auto-resume of a lead may already have cleared Lost.
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET lost_reason=NULL WHERE id=?1",
                [&r.lead.id],
            )
            .unwrap();
        restore_ok(&r);
        assert!(r
            .core
            .team
            .wait(&r.lead.id, "any", 0)
            .unwrap()
            .to_string()
            .contains("notice.team_restored_cut"));
    }

    // S-UB-5
    #[test]
    fn team_restore_cut_notice_and_news_retry_atomically() {
        let (r, worker) = restore_rig();
        r.core.team.lock().starting.clear();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.sessions.record_team_stop(&worker.id).unwrap();
        r.core.db.conn().execute_batch(&format!("CREATE TRIGGER reject_restore_news BEFORE INSERT ON settings WHEN NEW.key LIKE 'team.restore.news:{}:{}:%' BEGIN SELECT RAISE(ABORT,'news write failed'); END;", r.lead.id, worker.id)).unwrap();
        restore_ok(&r);
        assert!(!r.core.sessions.transcript_page(&worker.id, None, 100).unwrap().items.iter().any(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.team_restored_cut")));
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_restore_news;")
            .unwrap();
        r.core
            .team
            .restore_with(
                &r.lead.id,
                &|_| panic!("a running runtime must not be restarted to retry news"),
                &|_, _| Ok(()),
            )
            .unwrap();
        let items = r
            .core
            .sessions
            .transcript_page(&worker.id, None, 100)
            .unwrap()
            .items;
        assert_eq!(items.iter().filter(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.team_restored_cut")).count(), 1);
        assert!(r
            .core
            .team
            .wait(&r.lead.id, "any", 0)
            .unwrap()
            .to_string()
            .contains("notice.team_restored_cut"));
    }

    // S-UB-5
    #[test]
    fn message_delivered_once() {
        let (r, worker) = restore_rig();
        r.core.team.lock().starting.clear();
        r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        let sent = Mutex::new(Vec::new());
        let run = |s: &Session| {
            if s.id == r.lead.id {
                r.core.team.tokens.issue(&s.id, true);
                r.core.team.lock().live.insert(s.id.clone());
            }
            r.core.chat.test_successful_handle(&s.id);
            Ok(())
        };
        let send = |_: &str, id: &str| {
            sent.lock().unwrap().push(id.to_owned());
            Ok(())
        };
        let failed = r
            .core
            .team
            .restore_with(&r.lead.id, &run, &|_, id| {
                r.core.queue.mark_sending(id)?;
                Err(CoreError::Process("write failed".into()))
            })
            .unwrap();
        assert_eq!(failed.messages_delivered, 0);
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
        let uncertain = r.core.team.restore_with(&r.lead.id, &run, &send).unwrap();
        assert_eq!(uncertain.messages_delivered, 0);
        assert!(sent.lock().unwrap().is_empty());
        let old = r.core.queue.list(&worker.id).unwrap().remove(0);
        r.core.queue.remove(&worker.id, &old.id).unwrap();
        r.core
            .queue
            .push(&worker.id, "user retries saved", &[])
            .unwrap();
        let first = r.core.team.restore_with(&r.lead.id, &run, &send).unwrap();
        let second = r.core.team.restore_with(&r.lead.id, &run, &send).unwrap();
        assert_eq!((first.messages_delivered, first.messages_total), (1, 1));
        assert_eq!((second.messages_delivered, second.messages_total), (0, 0));
        assert_eq!(sent.lock().unwrap().len(), 1);
        assert!(r.core.queue.list(&worker.id).unwrap().is_empty());
    }

    // S-TEAM-11
    #[test]
    fn old_rows_keep_their_count() {
        let r = rig_with_endpoint(false);
        r.core
            .sessions
            .append_event(
                &r.lead.id,
                AgentEvent::TurnCompleted {
                    input_tokens: Some(100),
                    output_tokens: Some(5),
                    cost_usd: None,
                    duration_ms: None,
                },
            )
            .unwrap();
        assert_eq!(r.core.team.tokens_used(&r.lead.id).unwrap(), 105);
    }

    fn set_default_budget(core: &Core, token_budget: u64) {
        let mut team = core.settings.get().unwrap().team;
        team.token_budget = token_budget;
        core.settings
            .set(crate::model::SettingsPatch {
                team: Some(team),
                ..Default::default()
            })
            .unwrap();
    }

    fn record_budget_usage(core: &Core, lead_id: &str, tokens: u64) {
        core.sessions
            .append_event(
                lead_id,
                AgentEvent::TurnCompleted {
                    input_tokens: Some(tokens),
                    output_tokens: None,
                    cost_usd: None,
                    duration_ms: None,
                },
            )
            .unwrap();
    }

    // S-TEAM-15
    #[test]
    fn budget_stays_paused_after_worker_removal_and_reopen() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        record_budget_usage(&r.core, &r.lead.id, 60);
        record_budget_usage(&r.core, &worker.id, 40);
        assert!(
            r.core
                .team
                .set_budget(&r.lead.id, Some(100))
                .unwrap()
                .paused
        );
        r.core.sessions.delete(&worker.id, false).unwrap();
        drop(r.core);

        let core =
            Core::open_with_runtime(r._data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        let view = core.team.view(&r.lead.id).unwrap();
        assert_eq!(
            (view.tokens_used, view.paused),
            (100, true),
            "deleted worker spend must survive reopen"
        );
        assert!(!core.team.set_budget(&r.lead.id, Some(101)).unwrap().paused);
        core.sessions.delete(&r.lead.id, false).unwrap();
        let saved: bool = core
            .db
            .conn()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.spent:' || ?1)",
                [&r.lead.id],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!saved, "the spent row is deleted with the lead");
    }

    // S-TEAM-15
    #[test]
    fn budget_malformed_override_uses_global_and_keeps_queue_moving() {
        let r = pending_rig();
        let team = &r.core.team;
        let other = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        set_default_budget(&r.core, 100);
        queue_job(&r, "first team").unwrap();
        {
            let mut state = team.lock();
            state.live.insert(other.id.clone());
            state.starting.insert(other.id.clone(), 1);
        }
        let project = r.core.projects.get(&other.project_id).unwrap();
        let generation = team.lock().generation(&other.id);
        team.spawn(&other, &project, args_of("second team"), generation, false)
            .unwrap();
        team.lock().starting.clear();

        record_budget_usage(&r.core, &r.lead.id, 100);
        r.core
            .db
            .conn()
            .execute(
                "INSERT INTO settings(key,value_json) VALUES ('team.budget:' || ?1, 'broken')",
                [&r.lead.id],
            )
            .unwrap();
        let picked = team
            .pick_for(None)
            .map(|job| job.map(|(job, _, _, _)| job.lead_id));
        let view = team
            .view(&r.lead.id)
            .map(|view| (view.token_budget, view.budget_custom, view.paused));
        assert_eq!(
            (
                team.budget_for(&r.lead.id).ok(),
                view.ok(),
                picked.ok().flatten()
            ),
            (Some(100), Some((100, false, true)), Some(other.id)),
            "the global budget must pause the first team and allow the next job",
        );
        r.core
            .db
            .conn()
            .execute(
                "UPDATE settings SET value_json=x'FF' WHERE key='team.budget:' || ?1",
                [&r.lead.id],
            )
            .unwrap();
        assert_eq!(team.budget_for(&r.lead.id).unwrap(), 100);
    }

    // S-TEAM-15
    #[test]
    fn budget_lowered_after_pick_keeps_job_queued() {
        let (r, runtime) = counted_rig();
        let team = &r.core.team;
        set_default_budget(&r.core, 200);
        record_budget_usage(&r.core, &r.lead.id, 100);
        team.lock().starting.insert(r.lead.id.clone(), 1);
        queue_job(&r, "queued before the budget change").unwrap();
        team.lock().starting.clear();
        let started_before = runtime.1.lock().unwrap().len();
        let (picked, release) = pause_at(team, "picked");
        let thread_team = team.clone();
        let lead = r.lead.id.clone();
        let drain = std::thread::spawn(move || thread_team.drain_for(Some(&lead)));
        picked.recv_timeout(Duration::from_secs(10)).unwrap();
        let paused = team.set_budget(&r.lead.id, Some(100));
        release.wait();
        drain.join().unwrap().unwrap();
        assert!(paused.unwrap().paused);
        assert_eq!(
            (
                runtime.1.lock().unwrap().len() - started_before,
                team.view(&r.lead.id).unwrap().queued.len(),
                pending(&r.core, &r.lead.id, "worker").len()
            ),
            (0, 1, 1),
            "a job picked before the pause must stay queued without starting",
        );
    }

    // S-TEAM-15
    #[test]
    fn budget_resumes_queued_task_after_sleeping_worker_is_deleted() {
        let (r, runtime) = counted_rig();
        let team = &r.core.team;
        set_default_budget(&r.core, 200);
        record_budget_usage(&r.core, &r.lead.id, 100);
        team.lock().starting.insert(r.lead.id.clone(), 1);
        queue_job(&r, "keep this task").unwrap();
        team.lock().starting.clear();
        runtime.1.lock().unwrap().clear();

        let start_team = Arc::downgrade(team);
        let lead_id = r.lead.id.clone();
        team.set_before_spawn(move || {
            assert!(
                start_team
                    .upgrade()
                    .unwrap()
                    .set_budget(&lead_id, Some(100))
                    .unwrap()
                    .paused
            );
        });
        team.drain_for(Some(&r.lead.id)).unwrap();
        *team.before_spawn.lock().unwrap() = None;
        let sleeping_id = team.lock().queue[0].restore_session.clone().unwrap();
        assert_eq!(
            r.core.sessions.get(&sleeping_id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(runtime.1.lock().unwrap().is_empty());
        r.core.sessions.delete(&sleeping_id, false).unwrap();

        assert!(!team.set_budget(&r.lead.id, Some(200)).unwrap().paused);
        team.lock().starting.insert(r.lead.id.clone(), 1);
        team.drain_for(Some(&r.lead.id)).unwrap();
        assert_eq!(team.view(&r.lead.id).unwrap().queued.len(), 1);
        assert!(runtime.1.lock().unwrap().is_empty());

        team.lock().starting.clear();
        team.drain_for(Some(&r.lead.id)).unwrap();
        let started = runtime.1.lock().unwrap();
        assert_eq!(
            started.len(),
            1,
            "resuming after deletion must start a replacement worker for the queued task"
        );
        assert_ne!(started[0], sleeping_id);
        assert!(team.view(&r.lead.id).unwrap().queued.is_empty());
    }

    // S-TEAM-15
    #[test]
    fn budget_global_changes_publish_team_view_with_unchanged_usage() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        record_budget_usage(&r.core, &r.lead.id, 100);
        let mut observed = Vec::new();
        for budget in [100, 200, 100, 0, 250] {
            let before = sink.events().len();
            set_default_budget(&r.core, budget);
            r.core.team.watch_budgets().unwrap();
            observed.push(
                sink.events()[before..]
                    .iter()
                    .find_map(|event| match event {
                        CoreEvent::TeamChanged(view) if view.lead_id == r.lead.id => {
                            Some((view.token_budget, view.tokens_used, view.paused))
                        }
                        _ => None,
                    }),
            );
        }
        assert_eq!(
            observed,
            [
                Some((100, 100, true)),
                Some((200, 100, false)),
                Some((100, 100, true)),
                Some((0, 100, false)),
                Some((250, 100, false))
            ],
            "every effective budget change must publish even when usage is unchanged"
        );

        // An idle follower may have no ticker. The user-facing settings path still publishes.
        r.core.team.lock().live.clear();
        let before = sink.events().len();
        let mut team = r.core.settings.get().unwrap().team;
        team.token_budget = 100;
        r.core
            .team
            .set_global_settings(SettingsPatch {
                team: Some(team),
                ..Default::default()
            })
            .unwrap();
        assert!(sink.events()[before..].iter().any(|event| matches!(
            event, CoreEvent::TeamChanged(view) if view.lead_id == r.lead.id && view.paused
        )));
    }

    // S-TEAM-15
    #[test]
    fn budget_follows_setting_until_set() {
        let r = rig_with_endpoint(false);
        let team = &r.core.team;
        let id = &r.lead.id;
        set_default_budget(&r.core, 200);
        assert_eq!(team.budget_for(id).unwrap(), 200);
        assert!(!team.view(id).unwrap().budget_custom);
        let custom = team.set_budget(id, Some(u64::MAX)).unwrap();
        assert_eq!(
            custom.token_budget,
            u64::MAX,
            "explicit budget overrides the setting"
        );
        assert!(custom.budget_custom);
        set_default_budget(&r.core, 300);
        assert_eq!(team.budget_for(id).unwrap(), u64::MAX);
        let inherited = team.set_budget(id, None).unwrap();
        assert_eq!(inherited.token_budget, 300);
        assert!(!inherited.budget_custom);
    }

    // S-TEAM-15
    #[test]
    fn budget_per_team_pauses_only_that_team() {
        let (r, _) = counted_rig();
        let team = &r.core.team;
        let other = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let worker = message_worker(&r);
        let other_worker = r
            .core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: other.project_id.clone(),
                    ..Default::default()
                },
                &other.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        r.core.chat.test_successful_handle(&worker.id);
        r.core.chat.test_successful_handle(&other_worker.id);
        assert_eq!(team.view(&r.lead.id).unwrap().running, 1);
        assert_eq!(team.view(&other.id).unwrap().running, 1);
        set_default_budget(&r.core, 0);
        record_budget_usage(&r.core, &r.lead.id, 100);
        record_budget_usage(&r.core, &other.id, 100);
        assert!(
            team.set_budget(&r.lead.id, Some(100)).unwrap().paused,
            "lowering to usage pauses immediately"
        );
        assert_eq!(team.status(&r.lead.id).unwrap()["paused"], true);
        assert_eq!(
            r.core.sessions.get(&worker.id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(team.check_not_paused(&r.lead.id).is_err());
        assert_eq!(team.lock().budgets[&r.lead.id].told, 2);
        assert!(!team.view(&other.id).unwrap().paused);
        assert_eq!(team.view(&other.id).unwrap().running, 1);
        assert!(team.check_not_paused(&other.id).is_ok());
    }

    // S-TEAM-15
    #[test]
    fn raising_budget_lifts_pause() {
        let r = rig_with_endpoint(false);
        let team = &r.core.team;
        let id = &r.lead.id;
        set_default_budget(&r.core, 100);
        record_budget_usage(&r.core, id, 100);
        team.watch_budgets().unwrap();
        assert!(team.view(id).unwrap().paused);
        assert!(
            !team.set_budget(id, Some(101)).unwrap().paused,
            "raising above usage lifts the pause"
        );
        assert!(team.check_not_paused(id).is_ok());
        assert!(team.set_budget(id, None).unwrap().paused);
        assert!(team.set_budget(id, Some(100)).unwrap().paused);
        set_default_budget(&r.core, 200);
        assert!(team.view(id).unwrap().paused);
        assert!(!team.set_budget(id, None).unwrap().paused);
        let unlimited = team.set_budget(id, Some(0)).unwrap();
        assert!(unlimited.budget_custom);
        assert!(!unlimited.paused);
    }

    // S-TEAM-15
    #[test]
    fn budget_row_removed_with_lead() {
        let r = rig_with_endpoint(false);
        let id = &r.lead.id;
        let saved_budget = || {
            r.core
                .db
                .conn()
                .query_row(
                    "SELECT value_json FROM settings WHERE key='team.budget:' || ?1",
                    [id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .unwrap()
        };
        r.core.team.set_budget(id, Some(42)).unwrap();
        assert_eq!(
            saved_budget().as_deref(),
            Some("42"),
            "the override is stored as a JSON u64"
        );
        r.core.team.lead_exited(id);
        r.core.sessions.delete(id, false).unwrap();
        assert_eq!(saved_budget(), None);

        let other = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        r.core.team.set_budget(&other.id, Some(42)).unwrap();
        r.core.projects.remove(&r.lead.project_id).unwrap();
        assert_eq!(
            r.core.team.resolve_budget(&other.id, 7).unwrap(),
            (7, false)
        );
    }

    // S-UB-5
    #[test]
    fn paused_budget_stays_paused() {
        let (r, _) = restore_rig();
        let mut team = r.core.settings.get().unwrap().team;
        team.token_budget = 1;
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                team: Some(team),
                ..Default::default()
            })
            .unwrap();
        r.core
            .sessions
            .append_event(
                &r.lead.id,
                AgentEvent::TurnCompleted {
                    input_tokens: Some(1),
                    output_tokens: Some(0),
                    cost_usd: None,
                    duration_ms: None,
                },
            )
            .unwrap();
        let report = r
            .core
            .team
            .restore_with(
                &r.lead.id,
                &|_| panic!("paused team must start nothing"),
                &|_, _| panic!("paused team must deliver nothing"),
            )
            .unwrap();
        assert!(report.members.iter().all(|(_, o)| matches!(o, crate::recovery::MemberOutcome::NotRestored { reason } if reason == "team_paused")));
        assert!(r.core.team.view(&r.lead.id).unwrap().paused);
    }

    // S-UB-5
    #[test]
    fn interrupted_turn_notice_not_resent() {
        let (r, worker) = restore_rig();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.sessions.record_team_stop(&worker.id).unwrap();
        r.core.team.lock().starting.clear();
        restore_ok(&r);
        restore_ok(&r);
        let items = r
            .core
            .sessions
            .transcript_page(&worker.id, None, 100)
            .unwrap()
            .items;
        assert_eq!(items.iter().filter(|i| matches!(&i.event, AgentEvent::Notice { text } if text == "notice.team_restored_cut")).count(), 1);
        let news = r.core.team.wait(&r.lead.id, "any", 0).unwrap();
        assert!(news.to_string().contains("notice.team_restored_cut"));
        assert!(!r
            .core
            .team
            .wait(&r.lead.id, "any", 0)
            .unwrap()
            .to_string()
            .contains("notice.team_restored_cut"));
    }

    // S-UB-5
    #[test]
    fn report_lists_every_member_and_item() {
        let (r, worker) = restore_rig();
        r.core.queue.push(&worker.id, "saved", &[]).unwrap();
        let report = restore_ok(&r);
        assert_eq!(
            report
                .members
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>(),
            [r.lead.id.clone(), worker.id]
        );
        assert_eq!(
            (
                report.queue_restored,
                report.queue_total,
                report.messages_delivered,
                report.messages_total
            ),
            (0, 0, 0, 1)
        );
    }

    // S-UB-5
    #[test]
    fn fresh_team_tokens() {
        let (_data, core, lead, worker) = terminal_worker_rig();
        core.team.lead_launch(&lead).unwrap();
        core.team.terminal_launch(&worker).unwrap();
        let auth = |id: &str| {
            std::fs::read_to_string(
                launch::session_dir(&core.team.data_dir, id)
                    .unwrap()
                    .join("auth.txt"),
            )
            .unwrap()
            .strip_prefix("Authorization: ")
            .unwrap()
            .to_owned()
        };
        let before = [auth(&lead.id), auth(&worker.id)];
        for header in &before {
            assert!(core.team.tokens.resolve(Some(header.trim())).is_some());
        }
        core.team.lock().live.remove(&lead.id);
        core.db.conn().execute("UPDATE sessions SET lost_reason='app_stopped',state='sleeping' WHERE id IN (?1,?2)", rusqlite::params![lead.id,worker.id]).unwrap();
        let mut settings = core.settings.get().unwrap().team;
        settings.min_free_ram_mb = 0;
        settings.min_free_disk_gb = 0;
        core.settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();
        // Fake only the spawn: both paths really issue tokens and write owner-only files.
        let report = core
            .team
            .restore_with(
                &lead.id,
                &|session| {
                    if session.mode == SessionMode::Terminal {
                        core.team.terminal_launch(session)?;
                    } else {
                        core.team.lead_launch(session)?;
                    }
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert!(report
            .members
            .iter()
            .all(|(_, o)| *o == crate::recovery::MemberOutcome::Restored));
        let after = [auth(&lead.id), auth(&worker.id)];
        for (old, new) in before.iter().zip(&after) {
            assert_ne!(old, new);
            assert!(core.team.tokens.resolve(Some(old.trim())).is_none());
            assert!(core.team.tokens.resolve(Some(new.trim())).is_some());
        }
    }

    // S-UB-5
    #[test]
    fn discard_deletes_only_that_lead() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core.queue.push(&worker.id, "saved message", &[]).unwrap();
        r.core.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at) SELECT 'other',?1,'worker',99,'{}','now'", [&worker.id]).unwrap();
        let count = r
            .core
            .recovery()
            .team_pending_count(r.lead.id.clone())
            .unwrap();
        r.core
            .recovery()
            .team_pending_discard(r.lead.id.clone(), count)
            .unwrap();
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert!(pending(&r.core, &r.lead.id, "message").is_empty());
        assert_eq!(pending(&r.core, &worker.id, "worker").len(), 1);
        assert!(r.core.team.view(&r.lead.id).unwrap().queued.is_empty());
    }

    // S-UB-5
    #[test]
    fn pending_count_is_what_discard_deletes_and_paused_restore_does_not_double_count() {
        use crate::recovery::PendingCount;
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let worker = message_worker(&r);
        r.core.queue.push(&worker.id, "saved message", &[]).unwrap();
        // A task this run is handing off right now: discard marks it instead of deleting it.
        let owner = format!("{}/flight", r.core.team.run_id);
        r.core.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at,owner) VALUES ('flight',?1,'worker',50,'{\"handoff_started\":true}','now',?2)", rusqlite::params![r.lead.id, owner]).unwrap();
        r.core.db.conn().execute("UPDATE sessions SET lost_reason='app_stopped',lost_boot_id='boot',state='sleeping' WHERE id IN (?1,?2)", rusqlite::params![r.lead.id, worker.id]).unwrap();
        r.core.team.lock().live.remove(&r.lead.id);
        let mut team = r.core.settings.get().unwrap().team;
        team.token_budget = 1;
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                team: Some(team),
                ..Default::default()
            })
            .unwrap();
        r.core
            .sessions
            .append_event(
                &r.lead.id,
                AgentEvent::TurnCompleted {
                    input_tokens: Some(1),
                    output_tokens: Some(0),
                    cost_usd: None,
                    duration_ms: None,
                },
            )
            .unwrap();
        let rows = |kind: &str| pending(&r.core, &r.lead.id, kind).len() as u32;
        let expected = PendingCount {
            tasks: 2,
            messages: 1,
        };
        assert_eq!((rows("worker"), rows("message")), (2, 1));
        assert_eq!(
            r.core
                .recovery()
                .team_pending_count(r.lead.id.clone())
                .unwrap(),
            expected
        );
        // Khôi phục nhóm twice, both refused with team_paused: the count stays the rows, never added up.
        for _ in 0..2 {
            let report = r
                .core
                .team
                .restore_with(&r.lead.id, &|_| panic!("paused"), &|_, _| panic!("paused"))
                .unwrap();
            assert!(report.members.iter().any(|(_, o)| matches!(o, crate::recovery::MemberOutcome::NotRestored { reason } if reason == "team_paused")));
            assert_eq!(
                r.core
                    .recovery()
                    .team_pending_count(r.lead.id.clone())
                    .unwrap(),
                expected
            );
        }
        // A stale confirmation deletes nothing.
        for stale in [
            PendingCount {
                tasks: 1,
                messages: 1,
            },
            PendingCount {
                tasks: 2,
                messages: 0,
            },
        ] {
            let error = r
                .core
                .recovery()
                .team_pending_discard(r.lead.id.clone(), stale)
                .unwrap_err();
            assert_eq!(error.to_string(), "pending_changed");
            assert_eq!((rows("worker"), rows("message")), (2, 1));
        }
        // The count is exactly what goes: deleted rows plus the in-flight one marked discarded.
        r.core
            .recovery()
            .team_pending_discard(r.lead.id.clone(), expected)
            .unwrap();
        let left = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].2["discarded"], Value::Bool(true));
        assert_eq!(rows("message"), 0);
        assert_eq!(
            r.core
                .recovery()
                .team_pending_count(r.lead.id.clone())
                .unwrap(),
            PendingCount::default()
        );
    }

    // S-UB-5
    #[test]
    fn pending_count_includes_discarded_rows_another_run_left() {
        use crate::recovery::PendingCount;
        let r = pending_rig();
        // Marked discarded mid-handoff by an earlier run: no longer in flight now (owner released, or an old run's).
        // Discard deletes them, so the count names them. The current run's marked hand-off stays, uncounted.
        let current = format!("{}/x", r.core.team.run_id);
        for (id, owner) in [
            ("released", None),
            ("old-run", Some("old-run/x")),
            ("current", Some(current.as_str())),
        ] {
            r.core.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,ord,payload,created_at,owner) VALUES (?1,?2,'worker',1,'{\"handoff_started\":true,\"discarded\":true}','now',?3)", rusqlite::params![id, r.lead.id, owner]).unwrap();
        }
        let count = r
            .core
            .recovery()
            .team_pending_count(r.lead.id.clone())
            .unwrap();
        assert_eq!(
            count,
            PendingCount {
                tasks: 2,
                messages: 0
            }
        );
        let before = pending(&r.core, &r.lead.id, "worker").len() as u32;
        r.core
            .recovery()
            .team_pending_discard(r.lead.id.clone(), count)
            .unwrap();
        let left = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(
            left.iter().map(|row| row.0.as_str()).collect::<Vec<_>>(),
            ["current"]
        );
        assert_eq!(before - left.len() as u32, count.tasks);
    }

    fn pending(core: &Core, lead: &str, kind: &str) -> Vec<(String, i64, Value)> {
        let conn = core.db.conn();
        let mut stmt = conn.prepare("SELECT id, ord, payload FROM team_pending WHERE lead_id=?1 AND kind=?2 ORDER BY ord").unwrap();
        stmt.query_map([lead, kind], |r| {
            let payload: String = r.get(2)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                serde_json::from_str(&payload).unwrap(),
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn pending_rig() -> Rig {
        let r = rig_with_endpoint(false);
        let mut settings = r.core.settings.get().unwrap().team;
        settings.max_workers_per_session = 1;
        settings.min_free_ram_mb = 0;
        settings.min_free_disk_gb = 0;
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();
        // An admitted worker occupies the lead's only place; no process is needed.
        r.core.team.lock().starting.insert(r.lead.id.clone(), 1);
        r
    }

    fn join_release_retries(team: &TeamService) {
        let tasks = std::mem::take(&mut *team.release_retries.lock().unwrap());
        assert!(!tasks.is_empty(), "release must retry held workers");
        team.rt.block_on(async {
            // A hang is what this catches, and a generous bound still catches it. The retries run `drain` on a blocking thread, and
            // under the parallel lib suite on this machine that took longer than 5 s (the CEO's gate g13, in the run whose log is kept; W3's
            // final checks of M20-T27; W2 on 02/12 01:15); the test alone takes about 6 s. It passed alone every time.
            tokio::time::timeout(Duration::from_secs(30), async {
                for task in tasks {
                    task.await.unwrap();
                }
            })
            .await
            .expect("release retries did not finish");
        });
    }

    struct Counted(OnceLock<Weak<ChatRuntime>>, Mutex<Vec<String>>);
    impl SessionRuntime for Counted {
        fn start(&self, s: &Session) -> Result<()> {
            self.1.lock().unwrap().push(s.id.clone());
            Ok(())
        }
        fn stop(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn is_running(&self, id: &str) -> bool {
            self.0
                .get()
                .and_then(Weak::upgrade)
                .is_some_and(|chat| SessionRuntime::is_running(chat.as_ref(), id))
        }
    }

    fn counted_rig() -> (Rig, Arc<Counted>) {
        let repo = TestRepo::new();
        let data = crate::testing::temp_dir();
        let counted = Arc::new(Counted(OnceLock::new(), Mutex::new(Vec::new())));
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), counted.clone()).unwrap();
        counted.0.set(Arc::downgrade(&core.chat)).unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into_owned(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        core.team.lock().live.insert(lead.id.clone());
        let mut settings = core.settings.get().unwrap().team;
        settings.max_workers_per_session = 1;
        settings.min_free_ram_mb = 0;
        settings.min_free_disk_gb = 0;
        core.settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();
        (
            Rig {
                core,
                lead,
                _repo: repo,
                _data: data,
            },
            counted,
        )
    }

    fn linked_job(r: &Rig, worker: &Session, resume_only: bool) {
        queue_job(r, "saved task").unwrap();
        r.core.db.conn().execute("UPDATE team_pending SET worker_id=?1,payload=json_set(payload,'$.restore_session',?1,'$.resume_only',json(?3)) WHERE lead_id=?2 AND kind='worker'", rusqlite::params![worker.id,r.lead.id,if resume_only {"true"} else {"false"}]).unwrap();
        let mut state = r.core.team.lock();
        for job in &mut state.queue {
            job.restore_session = Some(worker.id.clone());
            job.resume_only = resume_only;
        }
        state.starting.clear();
    }

    fn pause_at(
        team: &TeamService,
        phase: &'static str,
    ) -> (std::sync::mpsc::Receiver<()>, Arc<std::sync::Barrier>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let release = Arc::new(std::sync::Barrier::new(2));
        let barrier = release.clone();
        let once = AtomicBool::new(false);
        team.set_test_point(move |point, _| {
            if point == phase && !once.swap(true, Ordering::SeqCst) {
                tx.send(()).unwrap();
                barrier.wait();
            }
        });
        (rx, release)
    }

    // S-UB-5
    #[test]
    fn team_restore_never_hands_off_a_claimed_task_twice() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let writes = r.core.chat.test_successful_handle(&worker.id);
        let (picked, release) = pause_at(&r.core.team, "handed_off");
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let a = std::thread::spawn(move || team.drain_for(Some(&lead)));
        picked.recv_timeout(Duration::from_secs(10)).unwrap();
        let report = restore_ok(&r);
        release.wait();
        a.join().unwrap().unwrap();
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert!(
            r.core.queue.list(&worker.id).unwrap().is_empty(),
            "duplicate task was queued: {report:?}"
        );
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_user_cancel_deletes_owned_row() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, true);
        let handle = r.core.team.lock().queue[0].handle();
        let (picked, release) = pause_at(&r.core.team, "picked");
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let a = std::thread::spawn(move || team.drain_for(Some(&lead)));
        picked.recv_timeout(Duration::from_secs(10)).unwrap();
        let cancelled = r.core.team.stop(&r.lead.id, &handle);
        release.wait();
        a.join().unwrap().unwrap();
        assert!(cancelled.is_ok(), "{cancelled:?}");
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert!(is_user_stopped(&r.core.db.conn(), &worker.id).unwrap());
    }

    // S-UB-5
    #[test]
    fn team_restore_session_sleep_during_drain_never_wakes() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, true);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='sleeping',lost_reason='app_stopped' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        let (picked, release) = pause_at(&r.core.team, "picked");
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let a = std::thread::spawn(move || team.drain_for(Some(&lead)));
        picked.recv_timeout(Duration::from_secs(10)).unwrap();
        r.core.sleep_session(&worker.id).unwrap();
        release.wait();
        a.join().unwrap().unwrap();
        assert_eq!(
            r.core.sessions.get(&worker.id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(!r
            .core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::Error { .. })));
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert!(r
            .core
            .db
            .conn()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM settings WHERE key='team.stopped:'||?1)",
                [&worker.id],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
    }

    // S-UB-5
    #[test]
    fn team_restore_sleep_before_task_link_never_starts() {
        let data = crate::testing::temp_dir();
        let core = Core::open(data.path(), RecordingSink::new()).unwrap();
        core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        let project = core
            .projects
            .add(AddProjectInput {
                path: data.path().to_string_lossy().into_owned(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let lead = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        core.team.lock().live.insert(lead.id.clone());
        let mut settings = core.settings.get().unwrap().team;
        settings.min_free_ram_mb = 0;
        settings.min_free_disk_gb = 0;
        core.settings
            .set(crate::model::SettingsPatch {
                team: Some(settings),
                ..Default::default()
            })
            .unwrap();
        let r = Rig {
            core,
            lead,
            _data: data,
            _repo: TestRepo::new(),
        };
        let weak = Arc::downgrade(&r.core.team);
        let lead = r.lead.id.clone();
        r.core.team.set_before_spawn(move || {
            let team = weak.upgrade().unwrap();
            let worker = team.workers_of(&lead).unwrap().remove(0);
            team.stop_session(&lead, &worker.id).unwrap();
        });
        let _ = queue_job(&r, "saved");
        let worker = r.core.team.workers_of(&r.lead.id).unwrap().remove(0);
        assert!(!r.core.chat.is_running(&worker.id));
        assert_eq!(
            r.core.sessions.get(&worker.id).unwrap().state,
            SessionState::Sleeping
        );
        assert!(!r
            .core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::Error { .. })));
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert!(restore_ok(&r)
            .members
            .contains(&(worker.id, crate::recovery::MemberOutcome::LeftStopped)));
    }

    // S-UB-5
    #[test]
    fn team_restore_self_exited_worker_gets_saved_message() {
        let r = pending_rig();
        r.core.team.lock().starting.clear();
        let worker = message_worker(&r);
        r.core.chat.test_successful_handle(&worker.id);
        r.core.queue.push(&worker.id, "saved message", &[]).unwrap();
        r.core.chat.test_exit(&worker.id);
        let writes = Mutex::new(None);
        let report = r
            .core
            .team
            .restore_with(
                &r.lead.id,
                &|s| {
                    let handle = r.core.chat.test_successful_handle(&s.id);
                    if s.id == worker.id {
                        *writes.lock().unwrap() = Some(handle);
                    }
                    Ok(())
                },
                &|id, msg| r.core.chat.restore_queue_send_now(id, msg).map(|_| ()),
            )
            .unwrap();
        assert_eq!(
            *writes.lock().unwrap().as_ref().unwrap().lock().unwrap(),
            ["saved message"]
        );
        assert!(report
            .members
            .contains(&(worker.id, crate::recovery::MemberOutcome::Restored)));
        assert_eq!(report.messages_delivered, 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_running_worker_gets_linked_task_without_a_slot() {
        let (r, _) = counted_rig();
        r.core.chat.test_successful_handle(&r.lead.id);
        let worker = message_worker(&r);
        r.core.sessions.record_team_stop(&worker.id).unwrap();
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_news BEFORE INSERT ON settings WHEN NEW.key LIKE 'team.restore.news:%' BEGIN SELECT RAISE(ABORT,'news failed'); END;").unwrap();
        let writes = Mutex::new(None);
        let first = r
            .core
            .team
            .restore_with(
                &r.lead.id,
                &|s| {
                    *writes.lock().unwrap() = Some(r.core.chat.test_successful_handle(&s.id));
                    r.core.db.conn().execute(
                        "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                        [&s.id],
                    )?;
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        assert!(first.members.contains(&(
            worker.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "worker_restore_failed".into()
            }
        )));
        assert!(r.core.chat.is_running(&worker.id));
        r.core.team.lock().queue.clear();
        r.core.team.lock().starting.insert(r.lead.id.clone(), 1);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_news;")
            .unwrap();
        let report = r
            .core
            .team
            .restore_with(&r.lead.id, &|_| panic!("already running"), &|_, _| Ok(()))
            .unwrap();
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .len(),
            1
        );
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert_eq!(report.queue_restored, 1);
        assert_eq!(r.core.sessions.transcript_tail(&worker.id,100).unwrap().iter().filter(|i| matches!(&i.event, AgentEvent::Notice {text} if text == "notice.team_restored_cut")).count(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_lead_notice_failure_keeps_token_and_live() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        let writes = r.core.chat.test_successful_handle(&worker.id);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&r.lead.id],
            )
            .unwrap();
        r.core.sessions.record_team_stop(&r.lead.id).unwrap();
        r.core.db.conn().execute_batch(&format!("CREATE TRIGGER reject_news BEFORE INSERT ON settings WHEN NEW.key LIKE 'team.restore.news:{0}:{0}:%' BEGIN SELECT RAISE(ABORT,'news failed'); END;",r.lead.id)).unwrap();
        let issued = Mutex::new(None);
        let first = r
            .core
            .team
            .restore_with(
                &r.lead.id,
                &|s| {
                    if s.id == r.lead.id {
                        *issued.lock().unwrap() =
                            Some(format!("Bearer {}", r.core.team.tokens.issue(&s.id, true)));
                        r.core.team.lock().live.insert(s.id.clone());
                    }
                    r.core.chat.test_successful_handle(&s.id);
                    Ok(())
                },
                &|_, _| Ok(()),
            )
            .unwrap();
        let header = issued.lock().unwrap().clone().unwrap();
        assert_eq!(
            r.core.team.tokens.resolve(Some(&header)),
            Some((r.lead.id.clone(), true))
        );
        assert!(first.members.contains(&(
            r.lead.id.clone(),
            crate::recovery::MemberOutcome::NotRestored {
                reason: "lead_restore_failed".into()
            }
        )));
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_news;")
            .unwrap();
        let report = r
            .core
            .team
            .restore_with(&r.lead.id, &|_| panic!("already running"), &|_, _| Ok(()))
            .unwrap();
        assert!(report
            .members
            .contains(&(r.lead.id.clone(), crate::recovery::MemberOutcome::Restored)));
        assert!(r
            .core
            .team
            .wait(&r.lead.id, "any", 0)
            .unwrap()
            .to_string()
            .contains("notice.team_restored_cut"));
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert_eq!(report.queue_restored, 1);
        assert_eq!(
            r.core.team.tokens.resolve(Some(&header)),
            Some((r.lead.id.clone(), true))
        );
    }

    // S-UB-5
    #[test]
    fn team_restore_replace_deliberately_stops_old_worker() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core.chat.test_successful_handle(&worker.id);
        r.core
            .sessions
            .append_event(
                &worker.id,
                AgentEvent::UserMessage {
                    text: "old task".into(),
                    attachments: vec![],
                    steered: false,
                },
            )
            .unwrap();
        let _ = r.core.team.replace(&r.lead, &worker, AgentKind::Codex);
        assert!(is_user_stopped(&r.core.db.conn(), &worker.id).unwrap());
        assert!(!r.core.chat.is_running(&worker.id));
        assert!(!r
            .core
            .db
            .conn()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM team_pending WHERE kind='worker' AND worker_id=?1)",
                [&worker.id],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_user_sleep_cancels_saved_row() {
        let (_data, core, lead, worker) = terminal_worker_rig();
        core.db.conn().execute("INSERT INTO team_pending(id,lead_id,kind,worker_id,ord,payload,created_at) VALUES ('saved',?1,'worker',?2,0,'{}','now')", rusqlite::params![lead.id,worker.id]).unwrap();
        core.sleep_session(&worker.id).unwrap();
        assert!(is_user_stopped(&core.db.conn(), &worker.id).unwrap());
        assert!(pending(&core, &lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_refusals_before_send_remain_claimable() {
        for refusal in ["transcript", "state", "queue", "handle", "tracker"] {
            let r = pending_rig();
            let worker = message_worker(&r);
            linked_job(&r, &worker, false);
            let writes = r.core.chat.test_successful_handle(&worker.id);
            r.core
                .db
                .conn()
                .execute(
                    "UPDATE sessions SET state=?2 WHERE id=?1",
                    rusqlite::params![
                        worker.id,
                        if refusal == "queue" {
                            "working"
                        } else {
                            "waiting_input"
                        }
                    ],
                )
                .unwrap();
            let (job, reservation, claim, permits) =
                r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
            match refusal {
                "transcript" => r.core.db.conn().execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON transcript BEGIN SELECT RAISE(ABORT,'refused transcript'); END;").unwrap(),
                "state" => r.core.db.conn().execute_batch("CREATE TRIGGER refuse BEFORE UPDATE OF state ON sessions BEGIN SELECT RAISE(ABORT,'refused state'); END;").unwrap(),
                "queue" => r.core.db.conn().execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON queued_messages BEGIN SELECT RAISE(ABORT,'refused queue'); END;").unwrap(),
                "handle" => r.core.chat.test_remove_handle(&worker.id),
                _ => { r.core.db.conn().execute("UPDATE sessions SET mode='terminal' WHERE id=?1", [&worker.id]).unwrap(); },
            }
            assert!(r
                .core
                .team
                .start_job(&job, reservation, &claim, &permits)
                .is_err());
            drop(claim);
            assert!(writes.lock().unwrap().is_empty(), "{refusal}");
            assert!(
                r.core.team.claim(&job.queue_id).unwrap().is_some(),
                "{refusal} left an uncertain marker"
            );
        }
    }

    // S-UB-5
    #[test]
    fn team_restore_queue_commit_is_restart_safe() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core.chat.test_successful_handle(&worker.id);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let (job, reservation, claim, permits) =
            r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
        assert!(r
            .core
            .team
            .start_job(&job, reservation, &claim, &permits)
            .unwrap());
        // Crash boundary: the hand-off committed, but drain has not ACKed.
        drop(claim);
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
        r.core.shutdown();
        let reopened =
            Core::open_with_runtime(r._data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        let writes = reopened.chat.test_successful_handle(&worker.id);
        reopened
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        for _ in 0..2 {
            let report = reopened
                .team
                .restore_with(
                    &r.lead.id,
                    &|s| {
                        reopened.chat.test_successful_handle(&s.id);
                        Ok(())
                    },
                    &|id, msg| reopened.chat.restore_queue_send_now(id, msg).map(|_| ()),
                )
                .unwrap();
            assert!(!report.members.iter().any(|(_, outcome)| matches!(outcome, crate::recovery::MemberOutcome::NotRestored { reason } if reason == "delivery_uncertain")));
        }
        assert_eq!(*writes.lock().unwrap(), [job.task]);
        assert!(pending(&reopened, &r.lead.id, "message").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_exit_after_pick_does_not_bypass_admission() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core.chat.test_successful_handle(&worker.id);
        let (job, reservation, claim, permits) =
            r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
        r.core.chat.test_exit(&worker.id);
        r.core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        let result = r.core.team.start_job(&job, reservation, &claim, &permits);
        assert!(matches!(result, Err(CoreError::Conflict(_))), "{result:?}");
        assert!(!r
            .core
            .sessions
            .transcript_tail(&worker.id, 100)
            .unwrap()
            .iter()
            .any(|i| matches!(i.event, AgentEvent::Error { .. })));
    }

    // S-UB-5
    #[test]
    fn team_restore_discard_during_resume_drain_never_wakes() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, true);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='sleeping',lost_reason='app_stopped' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.chat.set_test_program(
            AgentKind::Claude,
            "missing-team-test-program.exe".into(),
            vec![],
        );
        let (picked, release) = pause_at(&r.core.team, "picked");
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let drain = std::thread::spawn(move || team.drain_for(Some(&lead)));
        picked.recv_timeout(Duration::from_secs(10)).unwrap();
        r.core.team.pending_discard(&r.lead.id, None).unwrap();
        release.wait();
        drain.join().unwrap().unwrap();
        assert_eq!(
            r.core.sessions.get(&worker.id).unwrap().state,
            SessionState::Sleeping
        );
    }

    fn queue_job(r: &Rig, task: &str) -> Result<Value> {
        let project = r.core.projects.get(&r.lead.project_id).unwrap();
        let generation = r.core.team.lock().generation(&r.lead.id);
        r.core
            .team
            .spawn(&r.lead, &project, args_of(task), generation, false)
    }

    // S-UB-8
    #[test]
    fn team_drain_admitted_before_first_queue_write() {
        let r = pending_rig();
        queue_job(&r, "admitted task").unwrap();
        let host = r.core.hosts.add_ssh("drain-before-write").unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &r.lead.id],
            )
            .unwrap();
        *r.core.team.before_pending_write.lock().unwrap() = Some(Arc::new(move || {
            assert_eq!(
                crate::hosts::maintenance::active_permits(&host.id),
                1,
                "queue mutation must already own one host admission"
            );
        }));
        r.core.team.lock().starting.clear();
        r.core.team.drain().unwrap();
    }

    fn message_worker(r: &Rig) -> Session {
        message_worker_n(r, 1)
    }

    fn message_worker_n(r: &Rig, n: u32) -> Session {
        let worker = r
            .core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: r.lead.project_id.clone(),
                    name: Some(launch::worker_name(&r.lead.creature, n)),
                    ..Default::default()
                },
                &r.lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core
            .team
            .lock()
            .teams
            .entry(r.lead.id.clone())
            .or_default()
            .workers
            .insert(format!("w{n}"), worker.id.clone());
        worker
    }

    // S-UB-5
    #[test]
    fn pending_terminal_waits_for_pty_and_failed_ack_does_not_stick() {
        pending_terminal_scenario(SessionMode::Terminal, "paste_error");
        pending_terminal_scenario(SessionMode::Chat, "ack_error");
    }

    // S-UB-5
    #[test]
    fn pending_terminal_exit_before_paste_keeps_row() {
        pending_terminal_scenario(SessionMode::Terminal, "exit_before_paste");
    }

    // S-UB-5
    #[test]
    fn pending_terminal_exit_after_paste_keeps_row() {
        pending_terminal_scenario(SessionMode::Terminal, "exit_after_paste");
    }

    // S-UB-5
    #[test]
    fn pending_terminal_enter_error_keeps_row() {
        pending_terminal_scenario(SessionMode::Terminal, "enter_error");
    }

    // S-UB-5
    #[test]
    fn pending_terminal_enter_success_removes_row() {
        pending_terminal_scenario(SessionMode::Terminal, "success");
    }

    // S-UB-8
    #[test]
    fn terminal_task_delivery_pauses_on_both_hosts() {
        pending_terminal_scenario(SessionMode::Terminal, "hold");
    }

    // S-UB-8
    #[test]
    fn cancel_preserves_fifo_after_turn_completes() {
        let r = pending_rig();
        let worker = message_worker(&r);
        let host = r.core.hosts.add_ssh("maintenance-fifo").unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &r.lead.id],
            )
            .unwrap();
        let received = r.core.chat.test_successful_handle(&worker.id);
        let drains = r.core.chat.test_watch_drains();
        let hold = crate::hosts::maintenance::hold_for_op(&host.id);
        r.core.chat.send(&worker.id, "old", vec![], false).unwrap();
        r.core.chat.test_turn_completed(&worker.id);
        // The turn's retry must finish while the hold still refuses admission.
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(hold);
        // Release alone must deliver the backlog, without a new-send retry.
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        // Both the initial held send and the refused turn drain registered a
        // release callback. Consume both completions before starting new work.
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*received.lock().unwrap(), ["old"]);
        r.core.chat.send(&worker.id, "new", vec![], false).unwrap();
        assert_eq!(*received.lock().unwrap(), ["old"]);
        assert_eq!(r.core.queue.list(&worker.id).unwrap()[0].text, "new");
        r.core.chat.test_turn_completed(&worker.id);
        drains.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(*received.lock().unwrap(), ["old", "new"]);
    }

    // S-UB-8
    #[test]
    fn cancel_releases_everything_as_before() {
        use crate::hosts::maintenance::{
            hold_for_op, step, MaintEffect, MaintInput, Maintenance, WaitMode,
        };
        let r = pending_rig();
        queue_job(&r, "first task").unwrap();
        queue_job(&r, "second task").unwrap();
        let a = message_worker_n(&r, 1);
        let b = message_worker_n(&r, 2);
        let mut received = Vec::new();
        for worker in [&a, &b] {
            received.push(r.core.chat.test_successful_handle(&worker.id));
            r.core
                .db
                .conn()
                .execute(
                    "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                    [&worker.id],
                )
                .unwrap();
        }
        for (worker, text) in [
            (&a, "a first"),
            (&b, "b first"),
            (&a, "a second"),
            (&b, "b second"),
        ] {
            r.core.queue.push(&worker.id, text, &[]).unwrap();
        }
        let host = r.core.hosts.add_ssh("maintenance-cancel-snapshot").unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &r.lead.id],
            )
            .unwrap();
        let snapshot = || {
            let rows = {
                let conn = r.core.db.conn();
                let mut stmt = conn.prepare("SELECT id,lead_id,kind,worker_id,ord,payload,created_at,owner FROM team_pending ORDER BY ord,id").unwrap();
                stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
            };
            (
                serde_json::to_value(&r.core.team.lock().queue).unwrap(),
                rows,
                r.core.sessions.list().unwrap(),
                r.core.queue.list(&a.id).unwrap(),
                r.core.queue.list(&b.id).unwrap(),
            )
        };
        let drains = r.core.chat.test_watch_drains();
        let before = snapshot();
        let hold = hold_for_op(&host.id);
        // Held: the real pick and the real message drains run, and nothing is started, sent or deleted.
        r.core.team.lock().starting.clear();
        r.core.team.drain().unwrap();
        for worker in [&a, &b] {
            r.core.chat.test_retry_held(&worker.id);
            drains.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert!(received.iter().all(|got| got.lock().unwrap().is_empty()));
        assert_eq!(snapshot(), before, "a held pick or drain changed something");
        let t = Instant::now();
        let m = Maintenance::new(host.id, WaitMode::default(), vec![], t);
        let (_, effects) = step(&m, MaintInput::Cancel, t);
        assert_eq!(effects, [MaintEffect::Release]);
        assert_eq!(snapshot(), before, "Cancel itself changes nothing");
        // The Release effect: the hold ends, and what was refused goes out now, in order, once.
        drop(hold);
        join_release_retries(&r.core.team);
        for _ in 0..2 {
            drains.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert_eq!(*received[0].lock().unwrap(), ["a first"]);
        assert_eq!(*received[1].lock().unwrap(), ["b first"]);
        for (worker, got, next) in [
            (&a, &received[0], "a second"),
            (&b, &received[1], "b second"),
        ] {
            assert_eq!(r.core.queue.list(&worker.id).unwrap()[0].text, next);
            r.core.chat.test_turn_completed(&worker.id);
            drains.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(got.lock().unwrap().last().map(String::as_str), Some(next));
            assert!(r.core.queue.list(&worker.id).unwrap().is_empty());
        }
    }

    // S-UB-5
    #[test]
    fn pending_terminal_user_stop_before_first_write_removes_row() {
        pending_terminal_scenario(SessionMode::Terminal, "user_stop");
    }

    // S-UB-5
    #[test]
    fn pending_terminal_app_close_before_first_write_keeps_row() {
        pending_terminal_scenario(SessionMode::Terminal, "app_close");
    }

    // S-UB-5
    #[test]
    fn team_restore_automatic_terminal_sleep_preserves_unsent_task() {
        pending_terminal_scenario(SessionMode::Terminal, "automatic_sleep");
    }

    // S-UB-5
    #[test]
    fn team_restore_missing_terminal_writer_leaves_task_claimable() {
        pending_terminal_scenario(SessionMode::Terminal, "missing_writer");
    }

    // S-UB-5
    #[test]
    fn team_restore_stale_terminal_callbacks_cannot_ack_or_release_new_owner() {
        let r = pending_rig();
        queue_job(&r, "saved").unwrap();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        let old = r.core.team.claim(&id).unwrap().unwrap();
        let old_owner = old.owner.clone();
        drop(old);
        let current = r.core.team.claim(&id).unwrap().unwrap();
        r.core.team.release_worker(&id, &old_owner);
        r.core.team.acknowledge_worker(&id);
        assert!(current.owns());
    }

    // S-UB-5
    #[test]
    fn team_restore_lead_exit_before_terminal_delivery_keeps_claim() {
        pending_terminal_scenario(SessionMode::Terminal, "lead_exit");
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_discard_between_paste_and_enter_keeps_the_hand_off() {
        pending_terminal_scenario(SessionMode::Terminal, "discard_before_enter");
    }

    // S-UB-5
    #[test]
    fn team_restore_exit_at_handoff_keeps_ram_for_readmission() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.chat.test_successful_handle(&worker.id);
        let weak = Arc::downgrade(&r.core.chat);
        r.core
            .chat
            .set_before_handoff(move |id| weak.upgrade().unwrap().test_exit(id));
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert!(
            r.core
                .team
                .lock()
                .queue
                .iter()
                .any(|q| q.queue_id == id && !q.starting),
            "runtime vanished: RAM task must remain"
        );
        assert!(r.core.team.claim(&id).unwrap().is_some());
        r.core.team.lock().starting.insert(r.lead.id.clone(), 1);
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        assert!(r.core.team.lock().queue.iter().any(|q| q.queue_id == id));
        r.core.team.lock().starting.clear();
        let (_, _, claim, _) = r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
        assert!(!claim.handoff_only);
    }

    // S-UB-5
    #[test]
    fn team_restore_codex_thread_wait_failure_keeps_task_claimable() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core.chat.test_codex_without_thread(&worker.id);
        let (job, reservation, claim, permits) =
            r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
        let result = r.core.team.start_job(&job, reservation, &claim, &permits);
        assert!(
            matches!(result, Err(CoreError::Invalid(ref text)) if text == "Codex did not start a thread"),
            "{result:?}"
        );
        drop(claim);
        assert!(
            r.core.team.claim(&job.queue_id).unwrap().is_some(),
            "no task write occurred: row must remain claimable"
        );
    }

    // S-UB-5
    #[test]
    fn team_restore_stop_all_before_link_reports_team_stopped() {
        let (r, _) = counted_rig();
        let team = Arc::downgrade(&r.core.team);
        let lead = r.lead.id.clone();
        r.core.team.set_before_spawn(move || {
            team.upgrade().unwrap().stop_all(&lead).unwrap();
        });
        let result = queue_job(&r, "cancelled");
        assert!(
            matches!(result, Err(CoreError::Conflict(ref text)) if text == STOPPED),
            "{result:?}"
        );
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_discard_after_precheck_never_starts() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, true);
        r.core.db.conn().execute("UPDATE sessions SET mode='terminal',state='sleeping',lost_reason='app_stopped' WHERE id=?1", [&worker.id]).unwrap();
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                claude_path: Some(Some("missing-team-test-program.exe".into())),
                ..Default::default()
            })
            .unwrap();
        let team = Arc::downgrade(&r.core.team);
        let lead = r.lead.id.clone();
        r.core.team.set_test_point(move |phase, _| {
            if phase == "terminal_start" {
                team.upgrade()
                    .unwrap()
                    .pending_discard(&lead, None)
                    .unwrap();
            }
        });
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        assert_eq!(
            r.core.sessions.get(&worker.id).unwrap().state,
            SessionState::Sleeping,
            "discard must prevent the start transition"
        );
        assert!(!is_user_stopped(&r.core.db.conn(), &worker.id).unwrap());
    }

    /// A linked task of a terminal worker whose tracker (a running terminal that waits for its task) is told the task, as
    /// the hand-off does it; the claim stays with the tracker. The queue id and the owner.
    fn terminal_task_handed_to_tracker(r: &Rig, worker: &Session) -> (String, String) {
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        r.core
            .terminal
            .test_terminal_worker(&worker.id, worker.agent, false);
        let claim = r.core.team.claim(&id).unwrap().unwrap();
        let owner = claim.owner.clone();
        claim.keep();
        r.core
            .terminal
            .queue_team_task(&worker.id, "saved task", Some((&id, &owner)))
            .unwrap();
        (id, owner)
    }

    fn terminal_linked_job(r: &Rig) -> Session {
        let worker = message_worker(r);
        linked_job(r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET mode='terminal' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        worker
    }

    // S-UB-5 (CEO ruling 22/11, at most once): the paste is the hand-off. The PTY ends before the Enter: the task may
    // be in the agent's input, so it is uncertain and never handed off again by itself.
    #[test]
    fn team_restore_terminal_exit_between_paste_and_enter_is_uncertain() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        r.core.terminal.test_worker_exit(&worker.id);
        let rows = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].2.get("handoff_started"),
            Some(&Value::Bool(true)),
            "the paste is the hand-off"
        );
        assert!(
            r.core.team.claim(&id).unwrap().is_none(),
            "the pasted task may be in the agent's input: never hand it off again"
        );
    }

    // S-UB-5: a paste that put no byte in the terminal (refused before the gate, or the write failed before its first
    // byte) hands nothing off: the task stays claimable.
    #[test]
    fn team_restore_terminal_paste_that_wrote_nothing_stays_claimable() {
        for gated in [false, true] {
            let r = pending_rig();
            let worker = terminal_linked_job(&r);
            let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
            r.core.terminal.test_advance_worker(&worker.id, |_, gate| {
                if gated {
                    gate()?;
                }
                Err(CoreError::Process(format!(
                    "{}: pretend PTY closed",
                    crate::agents::UNSENT
                )))
            });
            r.core.terminal.test_worker_exit(&worker.id);
            let rows = pending(&r.core, &r.lead.id, "worker");
            assert_eq!(rows.len(), 1, "gated {gated}");
            assert_ne!(
                rows[0].2.get("handoff_started"),
                Some(&Value::Bool(true)),
                "gated {gated}"
            );
            assert!(
                r.core.team.claim(&id).unwrap().is_some(),
                "no byte went out: the task must be claimable again (gated {gated})"
            );
        }
    }

    // S-UB-5: a discard after the paste started does not delete the handed-off task; the Enter still goes out and
    // acknowledges it.
    #[test]
    fn team_restore_discard_after_paste_keeps_the_handed_off_task() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        r.core.team.pending_discard(&r.lead.id, None).unwrap();
        let rows = pending(&r.core, &r.lead.id, "worker");
        assert!(
            rows.iter()
                .any(|row| row.0 == id && row.2.get("handoff_started") == Some(&Value::Bool(true))),
            "the discard deleted a task whose delivery had started"
        );
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true), ["\r"]);
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5: a discard that comes while a chat write is under way keeps the row; when the write turns out to have put
    // no byte in the pipe, the discard is honoured then (the row does not go back to the queue).
    #[test]
    fn team_restore_discard_during_an_unsent_write_deletes_the_task() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        let claim = r.core.team.claim(&id).unwrap().unwrap();
        assert!(claim.mark_handoff(&worker.id).unwrap());
        r.core.team.pending_discard(&r.lead.id, None).unwrap();
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
        claim.unmark_handoff();
        drop(claim);
        assert!(
            pending(&r.core, &r.lead.id, "worker").is_empty(),
            "a discarded task that was not sent must not go back to the queue"
        );
    }

    // S-UB-5: a discard between the Enter and its acknowledgement does not wait for it and does not delete the task
    // (the hand-off is under way); the acknowledgement then removes it.
    #[test]
    fn team_restore_discard_at_the_terminal_acknowledgement_keeps_the_task_until_acked() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        let seen = Arc::new(Mutex::new(None));
        {
            let team = Arc::downgrade(&r.core.team);
            let lead = r.lead.id.clone();
            let seen = seen.clone();
            r.core.team.set_test_point(move |phase, _| {
                if phase == "acknowledging" {
                    let (team, lead) = (team.upgrade().unwrap(), lead.clone());
                    let (done, wait) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        team.pending_discard(&lead, None).unwrap();
                        let kept = team.sessions.db.conn().query_row("SELECT COUNT(*) FROM team_pending WHERE lead_id=?1 AND json_extract(payload,'$.handoff_started')=1", [&lead], |r| r.get::<_, i64>(0)).unwrap();
                        let _ = done.send(kept);
                    });
                    *seen.lock().unwrap() = Some(wait.recv_timeout(Duration::from_secs(5)));
                }
            });
        }
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true), ["\r"]);
        let kept = seen.lock().unwrap().take().expect("no acknowledgement");
        assert_eq!(
            kept,
            Ok(1),
            "the discard must finish at once and keep the task whose hand-off is under way"
        );
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5: a PTY write that blocks (ConPTY back-pressure, up to 20k characters) holds no team lock and no tracker
    // lock: a discard returns at once and the team state and the trackers stay usable.
    #[test]
    fn team_restore_blocked_terminal_write_leaves_discard_and_state_free() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        terminal_task_handed_to_tracker(&r, &worker);
        let mut free = None;
        r.core.terminal.test_advance_worker(&worker.id, |_, gate| {
            gate()?;
            let (team, terminal) = (r.core.team.clone(), r.core.terminal.clone());
            let (lead, id) = (r.lead.id.clone(), worker.id.clone());
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                team.pending_discard(&lead, None).unwrap();
                drop(team.lock());
                terminal.notified(&id);
                let _ = done.send(());
            });
            free = Some(wait.recv_timeout(Duration::from_secs(5)).is_ok());
            Ok(())
        });
        assert_eq!(
            free,
            Some(true),
            "a blocked PTY write froze the discard, the team state or the trackers"
        );
    }

    // S-UB-5: a terminal worker between the paste and the Enter of a task takes no second task.
    #[test]
    fn team_restore_terminal_worker_takes_no_second_task_mid_handoff() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        assert!(
            r.core
                .terminal
                .queue_team_task(&worker.id, "another task", Some(("other", "someone")))
                .is_err(),
            "a second task was taken while the first one's hand-off was under way"
        );
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true), ["\r"]);
        assert!(pending(&r.core, &r.lead.id, "worker")
            .iter()
            .all(|row| row.0 != id));
    }

    // S-UB-5: Codex's `working` read while the Enter is going out: one before the Enter is not the task taken up, and one
    // after it (before the tick settles) does not cost the task its acknowledgement.
    #[test]
    fn team_restore_codex_working_around_the_enter_neither_runs_early_nor_skips_the_ack() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        r.core
            .terminal
            .test_terminal_worker(&worker.id, AgentKind::Codex, false);
        let claim = r.core.team.claim(&id).unwrap().unwrap();
        let owner = claim.owner.clone();
        claim.keep();
        r.core
            .terminal
            .queue_team_task(&worker.id, "saved task", Some((&id, &owner)))
            .unwrap();
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        r.core.team.lock().delivering.insert(worker.id.clone());
        let working = b"\x1b]7501;state=working:app=codex\x1b\\";
        let mut early = None;
        r.core
            .terminal
            .test_advance_worker(&worker.id, |text, gate| {
                assert_eq!(text, "\r");
                r.core.terminal.test_output(&worker.id, working);
                early = Some(!r.core.team.lock().delivering.contains(&worker.id));
                gate()?;
                // The Enter is out; the reader sees Codex take the task up before the tick settles.
                r.core.terminal.test_output(&worker.id, working);
                Ok(())
            });
        assert_eq!(
            early,
            Some(false),
            "a `working` before the Enter went out counted as the task taken up"
        );
        assert!(
            pending(&r.core, &r.lead.id, "worker")
                .iter()
                .all(|row| row.0 != id),
            "the Enter went out: the task must be acknowledged"
        );
    }

    // S-UB-5: the tracker goes (exit, replace, stop: its claim is released) between a paste that wrote no byte and the
    // take-back of its mark: the task is still claimable.
    #[test]
    fn team_restore_unsent_paste_after_the_tracker_went_stays_claimable() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
        r.core.terminal.test_advance_worker(&worker.id, |_, gate| {
            gate()?;
            r.core.terminal.test_worker_exit(&worker.id);
            Err(CoreError::Process(format!(
                "{}: pretend PTY closed",
                crate::agents::UNSENT
            )))
        });
        let rows = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(rows.len(), 1);
        assert_ne!(rows[0].2.get("handoff_started"), Some(&Value::Bool(true)));
        assert!(
            r.core.team.claim(&id).unwrap().is_some(),
            "no byte went out: the task must be claimable again"
        );
    }

    // S-UB-5: a running terminal worker whose own task is still being handed off refuses a second one: that one stays in
    // the queue (RAM and claimable), with no start-failed notice.
    #[test]
    fn team_restore_busy_terminal_worker_keeps_the_next_task_queued() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core
            .pty
            .open(
                &worker.id,
                crate::pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: r._data.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        r.core
            .terminal
            .test_terminal_worker(&worker.id, worker.agent, false);
        r.core
            .terminal
            .queue_team_task(&worker.id, "the task under way", None)
            .unwrap();
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        r.core.pty.kill_all_and_wait();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert!(
            r.core
                .team
                .lock()
                .queue
                .iter()
                .any(|q| q.queue_id == id && !q.starting),
            "the busy worker's next task must stay queued"
        );
        assert!(r.core.team.claim(&id).unwrap().is_some());
        assert!(!r
            .core
            .sessions
            .transcript_tail(&r.lead.id, 100)
            .unwrap()
            .iter()
            .any(|row| matches!(&row.event, AgentEvent::Notice { text } if text.starts_with(WORKER_START_FAILED))));
    }

    // S-UB-5: the PTY has ended but its exit callback has not removed the tracker yet: the hand-off is refused, so the
    // task keeps its RAM place for the next admission and its claim is released.
    #[test]
    fn team_restore_dead_pty_with_tracker_keeps_ram_for_readmission() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core
            .pty
            .open(
                &worker.id,
                crate::pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: r._data.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        r.core
            .terminal
            .test_terminal_worker(&worker.id, worker.agent, false);
        let pty = r.core.pty.clone();
        let key = worker.id.clone();
        r.core.team.set_test_point(move |phase, _| {
            if phase == "terminal_deliver" {
                pty.kill(&key).unwrap();
                let deadline = Instant::now() + Duration::from_secs(10);
                while pty.is_alive(&key) {
                    assert!(Instant::now() < deadline, "PTY did not end");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        });
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert!(
            r.core
                .team
                .lock()
                .queue
                .iter()
                .any(|q| q.queue_id == id && !q.starting),
            "the terminal had ended: the RAM task must remain for the next admission"
        );
        assert!(r.core.team.claim(&id).unwrap().is_some());
        r.core.pty.kill_all_and_wait();
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_exit_after_enter_gate_stays_uncertain() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        let (id, _) = terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        // The Enter passes its gate and the PTY refuses it: it may or may not have gone out.
        assert!(r
            .core
            .terminal
            .test_write_worker(&worker.id, false)
            .is_empty());
        r.core.terminal.test_worker_exit(&worker.id);
        assert!(
            r.core.team.claim(&id).unwrap().is_none(),
            "the Enter may have gone out: never hand the task off again"
        );
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 1);
    }

    // S-UB-5
    #[test]
    fn team_restore_discard_and_terminal_enter_never_both_win() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        terminal_task_handed_to_tracker(&r, &worker);
        assert_eq!(r.core.terminal.test_write_worker(&worker.id, true).len(), 1);
        let mut discard = None;
        let mut enters = 0;
        let mut cancelled_while_entering = false;
        r.core
            .terminal
            .test_advance_worker(&worker.id, |text, gate| {
                gate()?;
                // The user discards now: after the owner check, before the Enter is written.
                let (team, lead) = (r.core.team.clone(), r.lead.id.clone());
                discard = Some(std::thread::spawn(move || {
                    team.pending_discard(&lead, None).unwrap()
                }));
                let deadline = Instant::now() + Duration::from_millis(500);
                while Instant::now() < deadline
                    && !pending(&r.core, &r.lead.id, "worker").is_empty()
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                cancelled_while_entering = pending(&r.core, &r.lead.id, "worker").is_empty();
                enters += usize::from(text == "\r");
                Ok(())
            });
        discard.unwrap().join().unwrap();
        assert_eq!(enters, 1);
        assert!(
            !cancelled_while_entering,
            "the discard finished while the Enter was going out: the task was cancelled and submitted"
        );
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
    }

    // S-UB-5
    #[test]
    fn team_restore_terminal_exit_at_handoff_keeps_ram_for_readmission() {
        let r = pending_rig();
        let worker = terminal_linked_job(&r);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        r.core
            .pty
            .open(
                &worker.id,
                crate::pty::PtySpec {
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: r._data.path().to_path_buf(),
                    env: vec![],
                    env_remove: Vec::new(),
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        r.core
            .terminal
            .test_terminal_worker(&worker.id, worker.agent, false);
        // The terminal ends in the moment between the check that it runs and the hand-off of the task.
        let terminal = Arc::downgrade(&r.core.terminal);
        let id = worker.id.clone();
        r.core.team.set_test_point(move |phase, _| {
            if phase == "terminal_deliver" {
                terminal.upgrade().unwrap().test_worker_exit(&id);
            }
        });
        r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        r.core.pty.kill_all_and_wait();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert!(
            r.core
                .team
                .lock()
                .queue
                .iter()
                .any(|q| q.queue_id == id && !q.starting),
            "the terminal vanished: the RAM task must remain for the next admission"
        );
        assert!(r.core.team.claim(&id).unwrap().is_some());
    }

    // S-UB-5
    #[test]
    fn team_restore_discard_before_link_is_cancelled_not_a_user_stop() {
        let r = pending_rig();
        queue_job(&r, "saved task").unwrap();
        r.core.team.lock().starting.clear();
        let team = Arc::downgrade(&r.core.team);
        let lead = r.lead.id.clone();
        r.core.team.set_test_point(move |phase, _| {
            if phase == "created" {
                team.upgrade()
                    .unwrap()
                    .pending_discard(&lead, None)
                    .unwrap();
            }
        });
        let (job, reservation, claim, permits) =
            r.core.team.pick_for(Some(&r.lead.id)).unwrap().unwrap();
        let result = r.core.team.start_job(&job, reservation, &claim, &permits);
        assert!(
            matches!(result, Err(CoreError::Conflict(ref text)) if text == STOPPED),
            "the discard took the claim back: that is not a stop by the user: {result:?}"
        );
        let worker = r
            .core
            .sessions
            .list()
            .unwrap()
            .into_iter()
            .find(|s| matches!(s.team, Some(TeamRole::Worker { .. })))
            .unwrap();
        assert!(!is_user_stopped(&r.core.db.conn(), &worker.id).unwrap());
    }

    // S-UB-5
    #[test]
    fn team_restore_unsent_write_keeps_task_claimable() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let writes = r.core.chat.test_unsent_handle(&worker.id);
        let done = r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert_eq!(done.get(&id), Some(&false));
        assert!(writes.lock().unwrap().is_empty());
        assert!(
            r.core.team.claim(&id).unwrap().is_some(),
            "the pipe took no byte of the task: it must be claimable again"
        );
    }

    // S-UB-5
    #[test]
    fn team_restore_partial_write_keeps_task_uncertain() {
        let r = pending_rig();
        let worker = message_worker(&r);
        linked_job(&r, &worker, false);
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                [&worker.id],
            )
            .unwrap();
        let writes = r.core.chat.test_partial_handle(&worker.id);
        let done = r.core.team.drain_for(Some(&r.lead.id)).unwrap();
        let id = pending(&r.core, &r.lead.id, "worker")[0].0.clone();
        assert_eq!(done.get(&id), Some(&false));
        assert_eq!(writes.lock().unwrap().len(), 1);
        assert!(
            r.core.team.claim(&id).unwrap().is_none(),
            "a write that may have partly gone out is never handed off again"
        );
    }

    fn pending_terminal_scenario(mode: SessionMode, delivery: &str) {
        use crate::sessions::{
            runtime::SessionRuntime, runtime_chat::ChatRuntime, terminal::TerminalRuntime,
        };
        #[derive(Default)]
        struct PretendRuntime {
            terminal: OnceLock<std::sync::Weak<TerminalRuntime>>,
            chat: OnceLock<std::sync::Weak<ChatRuntime>>,
            running: Mutex<HashSet<String>>,
        }
        impl SessionRuntime for PretendRuntime {
            fn start(&self, session: &Session) -> Result<()> {
                if matches!(session.team, Some(TeamRole::Worker { .. })) {
                    self.running.lock().unwrap().insert(session.id.clone());
                    if session.mode == SessionMode::Terminal {
                        self.terminal
                            .get()
                            .unwrap()
                            .upgrade()
                            .unwrap()
                            .test_starting_worker(&session.id, session.agent);
                    } else {
                        self.chat
                            .get()
                            .unwrap()
                            .upgrade()
                            .unwrap()
                            .test_successful_handle(&session.id);
                    }
                }
                Ok(())
            }
            fn stop(&self, id: &str) -> Result<()> {
                self.running.lock().unwrap().remove(id);
                Ok(())
            }
            fn is_running(&self, id: &str) -> bool {
                self.running.lock().unwrap().contains(id)
            }
        }
        {
            let data = crate::testing::temp_dir();
            let runtime = Arc::new(PretendRuntime::default());
            let core = Core::open_with_runtime(data.path(), RecordingSink::new(), runtime.clone())
                .unwrap();
            runtime
                .terminal
                .set(Arc::downgrade(&core.terminal))
                .ok()
                .unwrap();
            runtime.chat.set(Arc::downgrade(&core.chat)).ok().unwrap();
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
                    mode,
                    ..Default::default()
                })
                .unwrap();
            core.team.lock().live.insert(lead.id.clone());
            let mut settings = core.settings.get().unwrap().team;
            settings.max_workers_per_session = 1;
            settings.min_free_ram_mb = 0;
            settings.min_free_disk_gb = 0;
            core.settings
                .set(crate::model::SettingsPatch {
                    team: Some(settings),
                    ..Default::default()
                })
                .unwrap();
            core.team.lock().starting.insert(lead.id.clone(), 1);
            core.team
                .spawn(&lead, &project, args_of("Do this work."), 0, false)
                .unwrap();
            if delivery == "lead_exit" {
                let team = Arc::downgrade(&core.team);
                let lead_id = lead.id.clone();
                core.team.set_test_point(move |phase, _| {
                    if phase == "linked" {
                        team.upgrade().unwrap().lead_exited(&lead_id);
                    }
                });
            }
            if mode == SessionMode::Chat {
                core.db.conn().execute_batch("CREATE TRIGGER reject_worker_ack BEFORE DELETE ON team_pending WHEN OLD.kind='worker' BEGIN SELECT RAISE(ABORT,'reject ack'); END;").unwrap();
            }
            core.team.lock().starting.clear();
            core.team.drain().unwrap();
            if delivery == "lead_exit" {
                let rows = pending(&core, &lead.id, "worker");
                assert_eq!(rows.len(), 1, "unsent task must survive lead exit");
                let worker = core
                    .sessions
                    .list()
                    .unwrap()
                    .into_iter()
                    .find(|s| matches!(s.team, Some(TeamRole::Worker { .. })))
                    .unwrap();
                assert!(!is_user_stopped(&core.db.conn(), &worker.id).unwrap());
                assert!(core.team.claim(&rows[0].0).unwrap().is_some());
                return;
            }
            assert!(
                core.team.view(&lead.id).unwrap().queued.is_empty(),
                "successful admission must leave the live queue even if ack fails"
            );
            assert_eq!(
                pending(&core, &lead.id, "worker").len(),
                1,
                "PTY not written yet, or acknowledgement failed"
            );
            let worker = core
                .sessions
                .list()
                .unwrap()
                .into_iter()
                .find(|s| matches!(s.team, Some(TeamRole::Worker { .. })))
                .unwrap();
            if mode == SessionMode::Terminal {
                if delivery == "hold" {
                    // S-UB-8: a hold of either host keeps the task (no byte written, the row and its claim kept); the
                    // release lets it go out, once.
                    let mut hosts = Vec::new();
                    for id in [&lead.id, &worker.id] {
                        let host = core.hosts.add_ssh(&format!("held-{id}")).unwrap();
                        core.db
                            .conn()
                            .execute("UPDATE sessions SET host_id=?1 WHERE id=?2", [&host.id, id])
                            .unwrap();
                        hosts.push(host.id);
                    }
                    core.terminal
                        .test_set_worker_hosts(&worker.id, hosts.clone());
                    for host in &hosts {
                        let hold = crate::hosts::maintenance::hold_for_op(host);
                        assert!(core.terminal.test_write_worker(&worker.id, true).is_empty());
                        assert_eq!(pending(&core, &lead.id, "worker").len(), 1);
                        drop(hold);
                    }
                    assert_eq!(core.terminal.test_write_worker(&worker.id, true).len(), 1);
                    assert_eq!(core.terminal.test_write_worker(&worker.id, true), ["\r"]);
                    assert!(pending(&core, &lead.id, "worker").is_empty());
                    core.shutdown();
                    return;
                }
                if delivery == "automatic_sleep" || delivery == "missing_writer" {
                    let id = pending(&core, &lead.id, "worker")[0].0.clone();
                    if delivery == "automatic_sleep" {
                        core.pty
                            .open(
                                &worker.id,
                                crate::pty::PtySpec {
                                    program: "cmd.exe".into(),
                                    args: vec!["/D".into(), "/Q".into()],
                                    cwd: data.path().to_path_buf(),
                                    env: vec![],
                                    env_remove: Vec::new(),
                                    cols: 80,
                                    rows: 24,
                                },
                                crate::pty::PtyHooks::none(),
                            )
                            .unwrap();
                        assert_eq!(
                            core.team
                                .sleep_workers(&lead.id, false, &mut false)
                                .unwrap(),
                            1
                        );
                    } else {
                        // A ready tracker whose actual PTY writer has disappeared.
                        core.terminal
                            .test_terminal_worker(&worker.id, worker.agent, false);
                        let claim = core.team.claim(&id).unwrap().unwrap();
                        let owner = claim.owner.clone();
                        claim.keep();
                        core.terminal
                            .queue_team_task(&worker.id, "Do this work.", Some((&id, &owner)))
                            .unwrap();
                        core.terminal.test_tick(&worker.id);
                        core.terminal.test_worker_exit(&worker.id);
                    }
                    assert_eq!(pending(&core, &lead.id, "worker").len(), 1);
                    assert!(!is_user_stopped(&core.db.conn(), &worker.id).unwrap());
                    assert!(core.team.claim(&id).unwrap().is_some());
                } else if delivery == "user_stop" {
                    core.team.stop(&lead.id, "w1").unwrap();
                    assert!(pending(&core, &lead.id, "worker").is_empty());
                } else if delivery == "app_close" {
                    core.shutdown();
                    assert_eq!(pending(&core, &lead.id, "worker").len(), 1);
                } else {
                    if delivery == "paste_error" {
                        assert!(core
                            .terminal
                            .test_write_worker(&worker.id, false)
                            .is_empty());
                    } else if delivery != "exit_before_paste" {
                        assert_eq!(core.terminal.test_write_worker(&worker.id, true).len(), 1);
                        assert_eq!(
                            pending(&core, &lead.id, "worker").len(),
                            1,
                            "paste must not acknowledge a task before Enter"
                        );
                    }
                    if delivery == "discard_before_enter" {
                        // The paste was the hand-off: the discard leaves the task, and the Enter completes it.
                        core.team.pending_discard(&lead.id, None).unwrap();
                        assert_eq!(core.terminal.test_write_worker(&worker.id, true), ["\r"]);
                        assert!(pending(&core, &lead.id, "worker").is_empty());
                        return;
                    }
                    if delivery == "enter_error" || delivery == "success" {
                        let succeeds = delivery == "success";
                        let writes = core.terminal.test_write_worker(&worker.id, succeeds);
                        assert_eq!(
                            writes,
                            if succeeds {
                                vec![String::from("\r")]
                            } else {
                                vec![]
                            }
                        );
                    }
                    core.terminal.test_worker_exit(&worker.id);
                    assert_eq!(
                        pending(&core, &lead.id, "worker").len(),
                        usize::from(delivery != "success"),
                        "{delivery}"
                    );
                    if delivery == "exit_after_paste" {
                        // The paste was the hand-off: uncertain, never handed off again by itself.
                        let id = pending(&core, &lead.id, "worker")[0].0.clone();
                        assert!(core.team.claim(&id).unwrap().is_none(), "{delivery}");
                    }
                }
            }
            core.shutdown();
        }
    }

    // S-UB-5
    #[test]
    fn pending_user_removal_and_message_order() {
        let r = pending_rig();
        queue_job(&r, "Removed task.").unwrap();
        r.core.team.stop(&r.lead.id, "w1").unwrap();
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        queue_job(&r, "Stop all.").unwrap();
        r.core.team.stop_all(&r.lead.id).unwrap();
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        queue_job(&r, "Lead stopped by user.").unwrap();
        r.core.chat.sleep(&r.lead.id).unwrap();
        assert!(pending(&r.core, &r.lead.id, "worker").is_empty());
        let worker = message_worker(&r);
        let other = message_worker_n(&r, 2);
        r.core.queue.push(&worker.id, "First", &[]).unwrap();
        r.core.queue.push(&other.id, "Second", &[]).unwrap();
        let rows = pending(&r.core, &r.lead.id, "message");
        assert!(rows[0].1 < rows[1].1);
        r.core.chat.queue_clear(&worker.id).unwrap();
        let message = r.core.queue.push(&worker.id, "Third", &[]).unwrap();
        let rows = pending(&r.core, &r.lead.id, "message");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].0, message.id);
        r.core.chat.queue_remove(&worker.id, &message.id).unwrap();
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
        // Ledger failure rolls back Delete/Edit and Clear with their live queue mutation.
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_message_removal BEFORE DELETE ON team_pending WHEN OLD.kind='message' BEGIN SELECT RAISE(ABORT,'reject removal'); END;").unwrap();
        let message = r.core.queue.list(&other.id).unwrap().remove(0);
        assert!(r.core.chat.queue_remove(&other.id, &message.id).is_err());
        assert!(r.core.chat.queue_clear(&other.id).is_err());
        assert_eq!(r.core.queue.list(&other.id).unwrap(), [message]);
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
    }

    // S-UB-5
    #[test]
    fn pending_message_backfill_at_open_is_idempotent() {
        let r = pending_rig();
        let worker = message_worker(&r);
        let first = r.core.queue.push(&worker.id, "First", &[]).unwrap();
        let second = r.core.queue.push(&worker.id, "Second", &[]).unwrap();
        r.core
            .db
            .conn()
            .execute("DELETE FROM team_pending WHERE kind='message'", [])
            .unwrap();
        r.core.shutdown();
        for _ in 0..2 {
            let reopened = Core::open_with_runtime(
                r._data.path(),
                RecordingSink::new(),
                Arc::new(NoopRuntime),
            )
            .unwrap();
            let rows = pending(&reopened, &r.lead.id, "message");
            assert_eq!(
                rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
                [first.id.as_str(), second.id.as_str()]
            );
            assert!(rows[0].1 < rows[1].1);
            assert!(!reopened.chat.is_running(&worker.id));
            reopened.shutdown();
        }
    }

    // S-UB-5
    #[test]
    fn pending_backfill_interleaved_workers_preserves_existing_ord() {
        let r = pending_rig();
        let one = message_worker(&r);
        let two = message_worker_n(&r, 2);
        let first = r.core.queue.push(&one.id, "First", &[]).unwrap();
        let second = r.core.queue.push(&two.id, "Second", &[]).unwrap();
        let third = r.core.queue.push(&one.id, "Third", &[]).unwrap();
        r.core
            .db
            .conn()
            .execute("DELETE FROM team_pending WHERE kind='message'", [])
            .unwrap();
        let existing = r.core.queue.push(&two.id, "Existing", &[]).unwrap();
        let ord = pending(&r.core, &r.lead.id, "message")[0].1;
        for _ in 0..2 {
            crate::sessions::queue::QueueStore::backfill(&r.core.db).unwrap();
            let rows = pending(&r.core, &r.lead.id, "message");
            assert_eq!(
                rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
                [&existing.id, &first.id, &second.id, &third.id]
            );
            assert_eq!(rows[0].1, ord);
        }
    }

    // S-UB-5
    #[test]
    fn pending_former_worker_can_queue_after_lead_deleted() {
        let r = pending_rig();
        let worker = message_worker(&r);
        let old = r.core.queue.push(&worker.id, "Legacy", &[]).unwrap();
        r.core
            .db
            .conn()
            .execute("DELETE FROM sessions WHERE id=?1", [&r.lead.id])
            .unwrap();
        // Even INSERT OR IGNORE must not attempt to write an orphan to the ledger.
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_orphan_pending BEFORE INSERT ON team_pending WHEN NEW.lead_id IS NULL BEGIN SELECT RAISE(ABORT,'orphan ledger insert'); END;").unwrap();
        crate::sessions::queue::QueueStore::backfill(&r.core.db).unwrap();
        let new = r
            .core
            .queue
            .push(&worker.id, "After lead deletion", &[])
            .unwrap();
        crate::sessions::queue::QueueStore::backfill(&r.core.db).unwrap();
        assert_eq!(r.core.queue.list(&worker.id).unwrap(), [old, new]);
        assert!(pending(&r.core, &r.lead.id, "message").is_empty());
    }

    // S-UB-5
    #[test]
    fn queue_written_through() {
        let r = pending_rig();
        queue_job(&r, "First task.").unwrap();
        queue_job(&r, "Second task.").unwrap();
        let rows = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(rows.len(), 2, "queued workers must be durable immediately");
        assert_eq!(rows[0].2["task"], "First task.");
        assert_eq!(rows[1].2["task"], "Second task.");
        assert!(rows[0].1 < rows[1].1);
        assert_eq!(
            rows[0].0,
            r.core.team.view(&r.lead.id).unwrap().queued[0].queue_id
        );
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_pending_worker BEFORE INSERT ON team_pending WHEN NEW.kind='worker' BEGIN SELECT RAISE(ABORT,'reject pending'); END;").unwrap();
        assert!(queue_job(&r, "Cannot persist.").is_err());
        assert_eq!(r.core.team.view(&r.lead.id).unwrap().queued.len(), 2);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 2);
        r.core
            .db
            .conn()
            .execute_batch("DROP TRIGGER reject_pending_worker;")
            .unwrap();
        // Admission now succeeds, but NoopRuntime supplies no handle to receive
        // either task. Both failed starts must retain their complete payloads.
        r.core.team.lock().starting.clear();
        r.core.team.tick().unwrap();
        let saved = pending(&r.core, &r.lead.id, "worker");
        assert_eq!(saved.len(), rows.len());
        for (saved, before) in saved.iter().zip(&rows) {
            assert_eq!(
                (&saved.0, saved.1, &saved.2["task"]),
                (&before.0, before.1, &before.2["task"])
            );
        }
    }

    // S-UB-5
    #[test]
    fn messages_written_through_and_cleared_on_delivery() {
        let r = pending_rig();
        let worker = message_worker(&r);
        r.core.team.send(&r.lead.id, "w1", "Next task.").unwrap();
        let message = r.core.queue.list(&worker.id).unwrap().remove(0);
        let rows = pending(&r.core, &r.lead.id, "message");
        assert_eq!(
            rows.len(),
            1,
            "waiting messages must be durable immediately"
        );
        assert_eq!(rows[0].0, message.id);
        assert_eq!(rows[0].2["text"], message.text);
        // Sending without an active handle fails and must retain both records.
        r.core.chat.set_test_program(
            AgentKind::Claude,
            r._data.path().join("missing-agent"),
            vec![],
        );
        assert!(r.core.chat.queue_send_now(&worker.id, &message.id).is_err());
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 1);
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 1);
        // The runtime must really write once before acknowledging both records.
        let received = r.core.chat.test_successful_handle(&worker.id);
        r.core.chat.queue_send_now(&worker.id, &message.id).unwrap();
        assert_eq!(*received.lock().unwrap(), ["Next task."]);
        assert!(r.core.queue.list(&worker.id).unwrap().is_empty());
        assert!(pending(&r.core, &r.lead.id, "message").is_empty());
        r.core.db.conn().execute_batch("CREATE TRIGGER reject_pending_message BEFORE INSERT ON team_pending WHEN NEW.kind='message' BEGIN SELECT RAISE(ABORT,'reject pending'); END;").unwrap();
        assert!(r
            .core
            .queue
            .push(&worker.id, "Cannot persist.", &[])
            .is_err());
        assert!(r.core.queue.list(&worker.id).unwrap().is_empty());
    }

    // S-UB-8
    #[test]
    fn team_queue_paused_messages_kept() {
        let r = pending_rig();
        queue_job(&r, "queued task").unwrap();
        let worker = message_worker(&r);
        r.core
            .team
            .send(&r.lead.id, "w1", "existing message")
            .unwrap();
        let host = r.core.hosts.add_ssh("maintenance-team").unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET host_id=?1 WHERE id=?2",
                [&host.id, &r.lead.id],
            )
            .unwrap();
        let before_workers = pending(&r.core, &r.lead.id, "worker");
        let before_messages = pending(&r.core, &r.lead.id, "message");
        let hold = crate::hosts::maintenance::hold_for_op(&host.id);
        r.core.team.lock().starting.clear();
        assert!(r.core.team.pick_for(None).unwrap().is_none());
        let received = r.core.chat.test_successful_handle(&worker.id);
        let message = r.core.queue.list(&worker.id).unwrap().remove(0);
        assert!(
            matches!(r.core.chat.queue_send_now(&worker.id, &message.id), Err(CoreError::Conflict(ref key)) if key == "host_maintenance")
        );
        assert!(received.lock().unwrap().is_empty());
        assert_eq!(pending(&r.core, &r.lead.id, "worker"), before_workers);
        assert_eq!(pending(&r.core, &r.lead.id, "message"), before_messages);
        assert_eq!(
            r.core
                .team
                .send(&r.lead.id, "w1", "new held message")
                .unwrap()["status"],
            "queued"
        );
        assert!(received.lock().unwrap().is_empty());
        let messages = pending(&r.core, &r.lead.id, "message");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0], before_messages[0]);
        assert_eq!(messages[1].2["text"], "new held message");
        drop(hold);
        join_release_retries(&r.core.team);
        assert!(
            r.core.team.lock().queue.iter().all(|job| job.starting),
            "release retries held workers without a manual pick"
        );
        r.core.chat.queue_send_now(&worker.id, &message.id).unwrap();
        assert_eq!(*received.lock().unwrap(), ["existing message"]);
    }

    // S-UB-5
    #[test]
    fn restart_keeps_pending_and_starts_nothing() {
        let r = pending_rig();
        queue_job(&r, "Keep this task.").unwrap();
        let worker = message_worker(&r);
        r.core
            .team
            .send(&r.lead.id, "w1", "After restart.")
            .unwrap();
        r.core
            .settings
            .set(crate::model::SettingsPatch {
                worktree: Some(crate::settings_blocks::WorktreeSettings {
                    auto_resume_on_restart: true,
                    ..r.core.settings.get().unwrap().worktree
                }),
                ..Default::default()
            })
            .unwrap();
        r.core.shutdown();
        let reopened =
            Core::open_with_runtime(r._data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        assert_eq!(pending(&reopened, &r.lead.id, "worker").len(), 1);
        assert_eq!(pending(&reopened, &r.lead.id, "message").len(), 1);
        reopened.team.tick().unwrap();
        assert!(reopened.team.view(&r.lead.id).unwrap().queued.is_empty());
        assert!(!reopened.chat.is_running(&worker.id));
        assert!(!reopened.chat.is_running(&r.lead.id));
        assert_eq!(
            reopened.sessions.get(&r.lead.id).unwrap().state,
            SessionState::Sleeping
        );
        assert_eq!(reopened.queue.list(&worker.id).unwrap().len(), 1);
    }

    // S-UB-5
    #[test]
    fn pending_caps_unchanged() {
        let r = pending_rig();
        let worker = message_worker(&r);
        for n in 0..32 {
            queue_job(&r, &format!("Task {n}")).unwrap();
        }
        assert!(
            matches!(queue_job(&r, "Overflow"), Err(CoreError::Invalid(text)) if text == QUEUE_FULL)
        );
        for n in 0..20 {
            r.core
                .team
                .send(&r.lead.id, "w1", &format!("Message {n}"))
                .unwrap();
        }
        assert!(r.core.team.send(&r.lead.id, "w1", "Overflow").is_err());
        assert_eq!(r.core.queue.list(&worker.id).unwrap().len(), 20);
        assert_eq!(pending(&r.core, &r.lead.id, "worker").len(), 32);
        assert_eq!(pending(&r.core, &r.lead.id, "message").len(), 20);
    }

    fn args_of(task: &str) -> CreateWorkerArgs {
        CreateWorkerArgs {
            title: "Job".into(),
            agent: AgentKind::Claude,
            task: task.into(),
            edit: false,
        }
    }

    // S-TEAM-7
    #[test]
    fn an_allowed_request_whose_lead_ended_before_the_waiter_woke_is_denied() {
        let r = rig();
        let team = r.core.team.clone();
        let lead_id = r.lead.id.clone();
        let waiter = {
            let (team, lead_id) = (team.clone(), lead_id.clone());
            std::thread::spawn(move || team.confirm(&lead_id, &args_of("Work.")))
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while team.requests().is_empty() {
            assert!(Instant::now() < deadline, "no spawn request");
            std::thread::sleep(Duration::from_millis(10));
        }
        {
            // The user allows and the lead's agent ends before the waiting call runs again: both happen under one
            // hold of the lock, so the waiter finds the answer and a lead that is gone.
            let mut state = team.lock();
            let request = state.requests.remove(0);
            state.answers.insert(request.request_id, true);
            state.live.remove(&lead_id);
            team.changed.notify_all();
        }
        let result = waiter.join().unwrap();
        assert!(
            matches!(&result, Err(CoreError::Invalid(text)) if text == DENIED),
            "{result:?}"
        );
    }

    // S-TEAM-5
    #[test]
    fn a_job_for_a_lead_that_ended_starts_nothing_and_gives_its_slot_back() {
        let r = rig();
        let team = &r.core.team;
        let job = job_of(&r.lead.id, 1);
        let reservation = team.reserve(&r.lead.id);
        assert_eq!(team.lock().starting.get(&r.lead.id), Some(&1));
        // the lead ends after the job was picked and before it was started
        team.lead_exited(&r.lead.id);
        let claim = team.claim_new(&job).unwrap();
        let result = team.start_job(&job, reservation, &claim, &[]);
        assert!(
            matches!(&result, Err(CoreError::Invalid(text)) if text == "the team lead is not running"),
            "{result:?}"
        );
        assert!(team.lock().starting.is_empty(), "the slot is given back");
        assert!(
            r.core
                .sessions
                .list()
                .unwrap()
                .iter()
                .all(|s| !matches!(s.team, Some(TeamRole::Worker { .. }))),
            "no worker was made for a lead that is gone"
        );
    }

    // S-TEAM-8
    #[test]
    fn a_worker_that_could_not_start_is_reported_by_notice_key() {
        let r = rig();
        let job = job_of(&r.lead.id, 3);
        r.core
            .team
            .start_failed(&job, &CoreError::Process("git: boom".into()));
        let notices: Vec<String> = r
            .core
            .sessions
            .open(&r.lead.id, 0)
            .unwrap()
            .items
            .into_iter()
            .filter_map(|item| match item.event {
                AgentEvent::Notice { text } => Some(text),
                AgentEvent::Error { message } => Some(message),
                _ => None,
            })
            .collect();
        // the UI translates the key before `|`; what follows is its {handle}. The cause stays in the log.
        assert_eq!(notices, ["notice.team_worker_start_failed|w3"]);
    }

    // S-TEAM-7
    #[test]
    fn the_attempts_of_one_lead_are_capped_oldest_ended_first() {
        let r = rig();
        let team = &r.core.team;
        let lead_id = r.lead.id.as_str();
        // three calls still in flight, the oldest of all
        for n in 0..3 {
            assert!(matches!(
                team.begin(lead_id, &args_of(&format!("in flight {n}"))),
                Begin::Own(_)
            ));
        }
        for n in 0..70 {
            let Begin::Own(id) = team.begin(lead_id, &args_of(&format!("task {n}"))) else {
                panic!("task {n} is a new call");
            };
            team.end(id, &Ok(json!({"worker": format!("w{}", n + 1)})));
            // another lead's calls are its own
            let Begin::Own(id) = team.begin("someone-else", &args_of(&format!("task {n}"))) else {
                panic!("task {n} of the other lead is a new call");
            };
            team.end(id, &Ok(json!({"worker": "w1"})));
        }
        let state = team.lock();
        let mine: Vec<&Attempt> = state
            .attempts
            .iter()
            .filter(|t| t.lead_id == lead_id)
            .collect();
        assert_eq!(mine.len(), 64);
        assert_eq!(
            mine.iter().filter(|t| t.outcome.is_none()).count(),
            3,
            "a call still in flight is never forgotten"
        );
        assert_eq!(mine.last().unwrap().task, "task 69");
        assert!(
            !mine.iter().any(|t| t.task == "task 0"),
            "the oldest ended call went first"
        );
        assert_eq!(
            state
                .attempts
                .iter()
                .filter(|t| t.lead_id == "someone-else")
                .count(),
            64,
            "each lead has its own 64"
        );
    }

    // S-TEAM-7
    #[test]
    fn a_failed_call_is_forgotten_first_then_the_one_that_ended_earliest() {
        let r = rig();
        let team = &r.core.team;
        let lead_id = r.lead.id.as_str();
        let own = |task: &str| match team.begin(lead_id, &args_of(task)) {
            Begin::Own(id) => id,
            _ => panic!("{task} is a new call"),
        };
        let kept = |task: &str| {
            team.lock()
                .attempts
                .iter()
                .any(|t| t.lead_id == lead_id && t.task == task)
        };
        let failed = || {
            team.lock()
                .attempts
                .iter()
                .filter(|t| t.lead_id == lead_id && matches!(t.outcome, Some(Err(_))))
                .count()
        };
        let all = || {
            team.lock()
                .attempts
                .iter()
                .filter(|t| t.lead_id == lead_id)
                .count()
        };
        for n in 0..3 {
            own(&format!("in flight {n}"));
        }
        // "late" was begun first and ended last, "early" the other way round
        let late = own("late");
        let early = own("early");
        team.end(early, &Ok(json!({"worker": "w1"})));
        std::thread::sleep(Duration::from_millis(5));
        team.end(late, &Ok(json!({"worker": "w2"})));
        // a call that failed after both, then calls up to the cap
        std::thread::sleep(Duration::from_millis(5));
        let refused = own("refused");
        team.end(refused, &Err(CoreError::Invalid(DENIED.into())));
        for n in 0..58 {
            let id = own(&format!("task {n}"));
            team.end(id, &Ok(json!({"worker": format!("w{}", n + 3)})));
        }
        assert_eq!(
            (all(), failed()),
            (64, 1),
            "at the cap, nothing is forgotten yet"
        );
        // one more: the failed one goes, though it is newer than the good ones
        let id = own("one more");
        team.end(id, &Ok(json!({"worker": "w61"})));
        assert_eq!((all(), failed()), (64, 0));
        assert!(kept("early") && kept("late"));
        // again: nothing failed is left, so the call that ended earliest goes, though "late" was begun before it
        let id = own("and another");
        team.end(id, &Ok(json!({"worker": "w62"})));
        assert_eq!(all(), 64);
        assert!(!kept("early"), "it ended before every other call");
        assert!(kept("late"));
        assert_eq!(
            team.lock()
                .attempts
                .iter()
                .filter(|t| t.lead_id == lead_id && t.outcome.is_none())
                .count(),
            3,
            "a call in flight is never forgotten"
        );
    }

    // S-TEAM-9
    #[test]
    fn a_job_that_began_before_the_team_was_stopped_starts_nothing() {
        let r = rig();
        let team = &r.core.team;
        let mut job = job_of(&r.lead.id, 1);
        // admitted under the generation the team has now
        job.generation = team.lock().generation(&r.lead.id);
        // the user stops the whole team before the worker starts
        team.stop_all(&r.lead.id).unwrap();
        let reservation = team.reserve(&r.lead.id);
        let claim = team.claim_new(&job).unwrap();
        let result = team.start_job(&job, reservation, &claim, &[]);
        assert!(
            matches!(&result, Err(CoreError::Conflict(text)) if text == STOPPED),
            "{result:?}"
        );
        assert!(team.lock().starting.is_empty(), "the slot is given back");
        assert!(
            r.core
                .sessions
                .list()
                .unwrap()
                .iter()
                .all(|s| !matches!(s.team, Some(TeamRole::Worker { .. }))),
            "no worker was made for a team that was stopped"
        );
    }

    // S-TEAM-9
    #[test]
    fn a_worker_that_changed_after_its_idle_time_was_measured_is_not_put_to_sleep() {
        let r = rig();
        let team = &r.core.team;
        let worker = r
            .core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: r.lead.project_id.clone(),
                    ..Default::default()
                },
                &r.lead.id,
                PermissionMode::AcceptEdits,
            )
            .unwrap();
        r.core
            .sessions
            .set_state_input(&worker.id, StateInput::MarkedDone)
            .unwrap();
        let state = || r.core.sessions.get(&worker.id).unwrap();
        let measured = state().updated_at;
        // it did something after the idle time was measured: the time starts again, nothing is put to sleep
        assert!(!team.sleep_if_idle(&worker.id, "an earlier update").unwrap());
        assert_eq!(state().state, SessionState::Done);
        // the session as it was measured is still idle
        assert!(team.sleep_if_idle(&worker.id, &measured).unwrap());
        assert_eq!(state().state, SessionState::Sleeping);
    }

    // S-TEAM-9
    #[test]
    fn clearing_a_lead_and_deleting_sessions_release_what_the_service_remembered() {
        let told = Told {
            word: "done",
            news: 4,
            seq: 9,
            request: None,
        };
        let mut state = State::default();
        state
            .ledger("lead")
            .reported
            .insert("worker-1".into(), told.clone());
        state
            .ledger("gone-lead")
            .reported
            .insert("worker-9".into(), told);
        for (id, seq) in [("worker-1", 9), ("worker-9", 2)] {
            state.counted.insert(
                id.into(),
                crate::db::sessions::TokenCount { seq, tokens: 5 },
            );
        }
        state
            .idle
            .insert("worker-9".into(), ("t".into(), Instant::now()));
        for lead in ["lead", "gone-lead"] {
            state.budgets.insert(
                lead.into(),
                Budget {
                    told: 2,
                    shown: (7, 7),
                },
            );
        }
        // the lead's agent ends: what it was told is not what the next agent knows, and what began before may not start
        let before = state.generation("lead");
        state.clear_lead("lead");
        assert!(state.ledger("lead").reported.is_empty());
        assert_ne!(state.generation("lead"), before);
        assert_eq!(state.ledger("gone-lead").reported.len(), 1);
        assert_eq!(
            state.generation("gone-lead"),
            0,
            "another lead's is its own"
        );
        // sessions that are gone leave nothing behind; a lead that still runs keeps what it has
        state.live.insert("running-lead".into());
        state.ledger("running-lead");
        let existing: HashSet<String> = ["lead", "worker-1"].map(String::from).into();
        state.forget_gone(&existing);
        assert!(state.counted.contains_key("worker-1"));
        assert!(!state.counted.contains_key("worker-9"));
        assert!(!state.idle.contains_key("worker-9"));
        assert!(!state.ledgers.contains_key("gone-lead"));
        assert!(!state.budgets.contains_key("gone-lead"));
        assert!(state.ledgers.contains_key("running-lead"));
        // a lead's budget memory survives the end of its agent: a worker its user woke is not put to sleep again
        assert!(state.budgets.contains_key("lead"));
    }

    // S-TEAM-11
    #[test]
    fn of_two_waits_of_one_lead_only_one_tells_each_piece_of_news() {
        let r = rig();
        let team = &r.core.team;
        let lead_id = r.lead.id.as_str();
        let generation = team.lock().generation(lead_id);
        let told = Told {
            word: "done",
            news: 3,
            seq: 3,
            request: None,
        };
        let kept = || team.lock().ledger(lead_id).reported.get("worker").cloned();
        // two calls looked at the worker before either wrote what it told: the first one tells, the second does not
        assert!(team.remember(lead_id, generation, "worker", Some(None), told.clone()));
        assert!(!team.remember(
            lead_id,
            generation,
            "worker",
            Some(None),
            Told {
                seq: 4,
                ..told.clone()
            }
        ));
        assert_eq!(kept(), Some(told.clone()));
        // a call for the worker by name answers whatever was told before, and keeps what it told
        let by_name = Told {
            seq: 5,
            ..told.clone()
        };
        assert!(team.remember(lead_id, generation, "worker", None, by_name.clone()));
        assert_eq!(kept(), Some(by_name));
        // a call of an agent that was replaced since may still answer (its client is gone), but keeps nothing: the
        // agent that took its place is told again
        team.lock().bump(lead_id);
        assert!(team.remember(lead_id, generation, "other", Some(None), told));
        assert!(!team.lock().ledger(lead_id).reported.contains_key("other"));
    }

    // S-TEAM-5
    #[test]
    fn wait_wakes_on_worker_finish_without_polling() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        let (ready, reached) = std::sync::mpsc::sync_channel(1);
        r.core.team.set_test_point(move |phase, _| {
            if phase == "team_wait_block" {
                let _ = ready.try_send(());
            }
        });
        let (answer, received) = std::sync::mpsc::channel();
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let waiting = std::thread::spawn(move || {
            answer.send(team.wait(&lead, "w1", 1)).ok();
        });
        reached.recv_timeout(Duration::from_secs(1)).unwrap();
        r.core
            .sessions
            .set_state_input(&worker.id, StateInput::MarkedDone)
            .unwrap();
        let result = received.recv_timeout(Duration::from_millis(50));
        waiting.join().unwrap();
        assert_eq!(
            result
                .expect("wait must wake within 50 ms of worker finish")
                .unwrap()["state"],
            "done"
        );
    }

    // S-TEAM-5
    #[test]
    fn wait_returns_at_once_when_nothing_runs() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        r.core
            .sessions
            .set_state_input(&worker.id, StateInput::MarkedDone)
            .unwrap();
        assert_eq!(
            r.core.team.wait(&r.lead.id, "any", 0).unwrap()["state"],
            "done"
        );
        let start = Instant::now();
        let result = r.core.team.wait(&r.lead.id, "any", 1).unwrap();
        assert!(
            start.elapsed() < Duration::from_millis(100),
            "wait must return at once when no worker runs"
        );
        assert_eq!(result["state"], "done");
    }

    // S-TEAM-5
    #[test]
    fn quiet_worker_waits_until_its_deadline() {
        let r = rig_with_endpoint(false);
        let _worker = message_worker(&r);
        let start = Instant::now();
        let result = r.core.team.wait(&r.lead.id, "w1", 1).unwrap();
        assert!(
            start.elapsed() >= Duration::from_millis(950),
            "the waiter returned before its deadline"
        );
        assert_eq!(result["state"], "running");
    }

    // S-TEAM-5: rows of another lead's worker may wake the waiter to re-check (CPU only, plan NOTE), but the
    // call never returns early: the lead is not called more often.
    #[test]
    fn rows_of_another_leads_worker_do_not_end_the_wait_early() {
        let r = rig_with_endpoint(false);
        let _watched = message_worker_n(&r, 1);
        // a worker of ANOTHER lead in the same app
        let other_lead = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                team: Some(true),
                ..Default::default()
            })
            .unwrap();
        let other = r
            .core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: r.lead.project_id.clone(),
                    name: Some(launch::worker_name(&other_lead.creature, 1)),
                    ..Default::default()
                },
                &other_lead.id,
                crate::model::PermissionMode::Ask,
            )
            .unwrap();
        r.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='working' WHERE id=?1",
                [&other.id],
            )
            .unwrap();
        let start = Instant::now();
        let writer = {
            let sessions = r.core.sessions.clone();
            let id = other.id.clone();
            std::thread::spawn(move || {
                for i in 0..8 {
                    std::thread::sleep(Duration::from_millis(100));
                    sessions
                        .append_event(
                            &id,
                            AgentEvent::AssistantText {
                                id: format!("t{i}"),
                                text: format!("other worker line {i}"),
                            },
                        )
                        .unwrap();
                }
            })
        };
        let result = r.core.team.wait(&r.lead.id, "w1", 1).unwrap();
        writer.join().unwrap();
        assert!(
            start.elapsed() >= Duration::from_millis(950),
            "another worker's rows ended the wait early"
        );
        assert_eq!(result["state"], "running");
    }

    fn completion() -> AgentEvent {
        AgentEvent::TurnCompleted {
            duration_ms: None,
            input_tokens: Some(3),
            output_tokens: Some(4),
            cost_usd: None,
        }
    }

    fn blocked_wait(
        r: &Rig,
    ) -> (
        std::thread::JoinHandle<()>,
        std::sync::mpsc::Receiver<Result<Value>>,
    ) {
        let (ready, reached) = std::sync::mpsc::sync_channel(1);
        r.core.team.set_test_point(move |phase, _| {
            if phase == "team_wait_block" {
                let _ = ready.try_send(());
            }
        });
        let (answer, received) = std::sync::mpsc::channel();
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let waiting = std::thread::spawn(move || {
            answer.send(team.wait(&lead, "any", 2)).unwrap();
        });
        reached.recv_timeout(Duration::from_secs(1)).unwrap();
        (waiting, received)
    }

    // S-TEAM-5
    #[test]
    fn wait_reports_a_success_after_the_settle() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        let (waiting, received) = blocked_wait(&r);
        let start = Instant::now();
        r.core
            .sessions
            .append_event(&worker.id, completion())
            .unwrap();
        let report = received
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap();
        waiting.join().unwrap();
        assert!(
            start.elapsed() >= Duration::from_millis(300),
            "wait reported success before the 300 ms settle"
        );
        assert_eq!(report["state"], "done");
        assert_eq!(report["turn_ok"], true);
    }

    fn failed_adapter_wait(frame: Vec<crate::agents::Inbound>) {
        use crate::agents::Inbound;
        // S-CH-20: the adapter says the turn failed right before it ends
        assert!(matches!(
            frame.as_slice(),
            [
                Inbound::TurnFailed,
                Inbound::Event(AgentEvent::TurnCompleted { .. }),
                Inbound::Event(AgentEvent::Error { .. })
            ]
        ));
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        r.core
            .sessions
            .append_event(
                &worker.id,
                AgentEvent::FileChanged {
                    id: "edit".into(),
                    path: "fixed.txt".into(),
                    kind: "modify".into(),
                    diff: None,
                },
            )
            .unwrap();
        let (waiting, received) = blocked_wait(&r);
        let mut early = None;
        for (index, event) in frame.into_iter().enumerate() {
            r.core.chat.test_inbound(&worker.id, event);
            if index == 1 {
                let start = Instant::now();
                early = received.recv_timeout(Duration::from_millis(50)).ok();
                std::thread::sleep(Duration::from_millis(50).saturating_sub(start.elapsed()));
            }
        }
        let first = early.or_else(|| received.recv_timeout(Duration::from_secs(1)).ok());
        waiting.join().unwrap();
        let result = first.expect("wait did not report the turn").unwrap();
        assert_eq!(
            result["state"], "error",
            "wait exposed completion before the error"
        );
        assert_eq!(result["turn_ok"], false);
        assert_eq!(result["tokens"], 7);
        assert_eq!(result["files_changed"], json!(["fixed.txt"]));
    }

    // S-TEAM-5
    #[test]
    fn wait_reports_claude_failed_turn_after_trailing_error() {
        failed_adapter_wait(crate::agents::claude::parse_line(
            r#"{"type":"result","is_error":true,"result":"failure","usage":{"input_tokens":3,"output_tokens":4}}"#,
            &mut Default::default(),
        ));
    }

    // S-TEAM-5
    #[test]
    fn wait_reports_codex_failed_turn_after_trailing_error() {
        use crate::agents::codex::parse_line;
        let mut parser = Default::default();
        parse_line(
            r#"{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"last":{"inputTokens":3,"outputTokens":4}}}}"#,
            &mut parser,
        );
        failed_adapter_wait(parse_line(
            r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"failure"}}}}"#,
            &mut parser,
        ));
    }

    // S-CH-6
    // S-HD-4
    #[test]
    fn chat_stores_a_capped_tool_input() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        let session = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        let big = "z".repeat(crate::agents::cap::MAX_STORED_VALUE + 5);
        let line = serde_json::json!({"type": "assistant", "message": {"id": "m", "content": [
            {"type": "tool_use", "id": "tool-1", "name": "Write", "input": {"file_path": "big.txt", "content": big}}
        ]}})
        .to_string();
        for event in crate::agents::claude::parse_line(&line, &mut Default::default()) {
            r.core.chat.test_inbound(&session.id, event);
        }
        let stored = r.core.sessions.transcript_tail(&session.id, 10).unwrap();
        let input = stored
            .iter()
            .find_map(|item| match &item.event {
                AgentEvent::ToolStarted { input, .. } => Some(input.clone()),
                _ => None,
            })
            .expect("the tool row is stored");
        assert!(
            input["content"].as_str().unwrap().ends_with("… [+5]"),
            "stored whole"
        );
        let shown = sink.events().into_iter().find_map(|event| match event {
            CoreEvent::TranscriptAppended { item, .. } => match item.event {
                AgentEvent::ToolStarted { input, .. } => Some(input),
                _ => None,
            },
            _ => None,
        });
        // S-RS-2: the window gets a head of the stored row
        assert_eq!(
            shown.unwrap()["content"],
            crate::agents::cap::cap_text(
                input["content"].as_str().unwrap(),
                crate::agents::cap::IPC_VALUE_HEAD
            ),
            "emitted as the head of the stored row"
        );
    }

    #[test]
    fn plain_chat_failed_turn_keeps_live_event_order() {
        let sink = RecordingSink::new();
        let r = rig_with_sink(false, sink.clone());
        let session = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        r.core
            .sessions
            .set_state_input(&session.id, StateInput::UserSent)
            .unwrap();
        let before = sink.events().len();
        let frame = crate::agents::claude::parse_line(
            r#"{"type":"result","is_error":true,"result":"failure","usage":{"input_tokens":3,"output_tokens":4}}"#,
            &mut Default::default(),
        );
        for event in frame {
            r.core.chat.test_inbound(&session.id, event);
        }
        let events = sink.events();
        let order: Vec<_> = events[before..]
            .iter()
            .filter_map(|event| match event {
                CoreEvent::TranscriptAppended { session_id, item } if session_id == &session.id => {
                    match &item.event {
                        AgentEvent::TurnCompleted { .. } => Some("turn_completed"),
                        AgentEvent::Error { .. } => Some("error"),
                        _ => None,
                    }
                }
                CoreEvent::SessionChanged(card) if card.id == session.id => match card.state {
                    SessionState::WaitingInput => Some("waiting_input"),
                    SessionState::Error => Some("session_error"),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            ["turn_completed", "waiting_input", "error", "session_error"]
        );
    }

    fn wait_permission(r: &Rig, worker: &Session, request: &str, tool: String) {
        r.core
            .sessions
            .append_event(
                &worker.id,
                AgentEvent::PermissionRequested {
                    request_id: request.into(),
                    tool,
                    input: json!({"secret":"private input"}),
                    reason: Some("private reason".into()),
                    deadline: String::new(),
                    choices: None,
                },
            )
            .unwrap();
    }

    // S-TEAM-5
    #[test]
    fn wait_rechecks_a_worker_whose_last_request_was_resolved_after_roster() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        wait_permission(&r, &worker, "last", "Read".into());
        assert_eq!(
            r.core.team.wait(&r.lead.id, "any", 0).unwrap()["needs"],
            "permission: Read"
        );
        let sessions = r.core.sessions.clone();
        let once = std::sync::Mutex::new(Some(worker.id));
        r.core.team.set_test_point(move |phase, _| {
            if phase == "team_wait_roster" {
                if let Some(id) = once.lock().unwrap().take() {
                    sessions
                        .append_event(
                            &id,
                            AgentEvent::PermissionResolved {
                                request_id: "last".into(),
                                decision: crate::agents::event::PermissionDecision::Deny {
                                    reason: None,
                                },
                                auto: false,
                                app_closed: false,
                            },
                        )
                        .unwrap();
                }
            }
        });
        let report = r.core.team.wait(&r.lead.id, "any", 1).unwrap();
        assert_eq!(
            report,
            json!({"state":"running","workers":[{"worker":"w1","state":"running"}]}),
            "a resolved request must not return a needs_you report"
        );
    }

    // S-TEAM-5
    #[test]
    fn wait_finds_an_open_request_beyond_the_report_window() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        wait_permission(
            &r,
            &worker,
            "old",
            format!("Read\u{202e}{}", "x".repeat(100)),
        );
        for _ in 0..200 {
            r.core
                .sessions
                .append_event(
                    &worker.id,
                    AgentEvent::Notice {
                        text: "notice".into(),
                    },
                )
                .unwrap();
        }
        let report = r.core.team.wait(&r.lead.id, "any", 0).unwrap();
        assert_eq!(
            report["needs"],
            format!("permission: Read{}", "x".repeat(76)),
            "old open permission must be found and its tool cleaned and capped"
        );
        assert!(!report.to_string().contains("private"));
    }

    // S-TEAM-5
    #[test]
    fn wait_any_reports_a_different_open_request_with_the_same_tool() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        wait_permission(&r, &worker, "old", "Read".into());
        wait_permission(&r, &worker, "new", "Read".into());
        let wait = || r.core.team.wait(&r.lead.id, "any", 0).unwrap();
        assert_eq!(wait()["worker"], "w1");
        r.core
            .sessions
            .append_event_with_state(
                &worker.id,
                AgentEvent::PermissionResolved {
                    request_id: "new".into(),
                    decision: crate::agents::event::PermissionDecision::Deny { reason: None },
                    auto: false,
                    app_closed: false,
                },
                Some(StateInput::InteractiveWait),
            )
            .unwrap();
        let report = wait();
        assert_eq!(
            report["worker"], "w1",
            "resolving the newest request must expose the older one"
        );
        assert_eq!(report["needs"], "permission: Read");
        assert!(wait().get("worker").is_none());
    }

    // S-TEAM-5
    #[test]
    fn wait_needs_does_not_expose_question_text() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        let secret = "sk-private-question-test";
        r.core
            .sessions
            .append_event(
                &worker.id,
                AgentEvent::QuestionAsked {
                    request_id: "question".into(),
                    questions: vec![crate::agents::event::AskQuestion {
                        header: "Private".into(),
                        question: secret.into(),
                        options: vec![],
                        multi_select: false,
                        allow_other: true,
                        secret: true,
                    }],
                    deadline: String::new(),
                },
            )
            .unwrap();
        let report = r.core.team.wait(&r.lead.id, "w1", 0).unwrap();
        assert!(
            !report.to_string().contains(secret),
            "question text leaked into the wait report"
        );
        assert_eq!(report["needs"], "question");
    }

    // S-TEAM-5
    #[test]
    fn wait_returns_a_roster_when_budget_blocks_the_only_queued_worker() {
        let (r, _) = counted_rig();
        let team = &r.core.team;
        set_default_budget(&r.core, 200);
        record_budget_usage(&r.core, &r.lead.id, 100);
        team.lock().starting.insert(r.lead.id.clone(), 1);
        queue_job(&r, "queued before the budget change").unwrap();
        let (blocked, reached) = std::sync::mpsc::sync_channel(1);
        team.set_test_point(move |phase, _| {
            if phase == "team_wait_block" {
                let _ = blocked.try_send(());
            }
        });
        let (out, answer) = std::sync::mpsc::channel();
        let waiting_team = team.clone();
        let lead = r.lead.id.clone();
        let waiting = std::thread::spawn(move || out.send(waiting_team.wait(&lead, "any", 2)));
        reached.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(team.set_budget(&r.lead.id, Some(100)).unwrap().paused);
        team.lock().starting.clear();
        let woke = answer.recv_timeout(Duration::from_secs(1));
        waiting.join().unwrap().unwrap();
        let roster = json!({"state":"done","workers":[{"worker":"w1","state":"queued"}]});
        assert_eq!(
            woke.expect("the pause must wake the existing waiter")
                .unwrap(),
            roster
        );
        team.set_test_point(|phase, _| {
            assert_ne!(
                phase, "team_wait_block",
                "paused queue must return without blocking"
            )
        });
        assert_eq!(team.wait(&r.lead.id, "any", 1).unwrap(), roster);
    }

    // S-TEAM-5
    #[test]
    fn wait_does_not_wake_when_a_worker_transcript_opens() {
        let r = rig_with_endpoint(false);
        let worker = message_worker(&r);
        let (blocked, reached) = std::sync::mpsc::channel();
        r.core.team.set_test_point(move |phase, _| {
            if phase == "team_wait_block" {
                let _ = blocked.send(());
            }
        });
        let team = r.core.team.clone();
        let lead = r.lead.id.clone();
        let waiting = std::thread::spawn(move || team.wait(&lead, "any", 10));
        reached.recv_timeout(Duration::from_secs(1)).unwrap();
        let before = r.core.team.worker_changed.revision();
        r.core.sessions.open(&worker.id, 200).unwrap();
        let after = r.core.team.worker_changed.revision();
        let other = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.lead.project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        assert!(other.team.is_none());
        r.core
            .sessions
            .set_state_input(&other.id, StateInput::MarkedDone)
            .unwrap();
        r.core
            .sessions
            .append_event(
                &other.id,
                AgentEvent::Notice {
                    text: "notice".into(),
                },
            )
            .unwrap();
        r.core.sessions.delete(&other.id, false).unwrap();
        assert_eq!(
            after,
            r.core.team.worker_changed.revision(),
            "non-team session signaled a worker change"
        );
        r.core
            .sessions
            .set_state_input(&worker.id, StateInput::MarkedDone)
            .unwrap();
        assert_eq!(waiting.join().unwrap().unwrap()["state"], "done");
        assert_eq!(
            before, after,
            "opening a transcript signaled a worker change"
        );
    }

    // S-TEAM-9
    #[test]
    fn the_tick_lets_go_of_what_it_remembered_about_a_deleted_session() {
        let r = rig();
        let team = &r.core.team;
        let worker = r
            .core
            .sessions
            .create_worker(
                CreateSessionInput {
                    project_id: r.lead.project_id.clone(),
                    ..Default::default()
                },
                &r.lead.id,
                PermissionMode::AcceptEdits,
            )
            .unwrap();
        r.core
            .sessions
            .append_event(
                &worker.id,
                AgentEvent::TurnCompleted {
                    duration_ms: Some(1),
                    input_tokens: Some(3),
                    output_tokens: Some(4),
                    cost_usd: None,
                },
            )
            .unwrap();
        assert_eq!(team.tokens_used(&r.lead.id).unwrap(), 7);
        let told = Told {
            word: "done",
            news: 2,
            seq: 2,
            request: None,
        };
        team.lock()
            .ledger(&r.lead.id)
            .reported
            .insert(worker.id.clone(), told);
        assert!(team.lock().counted.contains_key(&worker.id));
        // the user deletes the worker: the next tick forgets what was counted and told of it
        r.core.sessions.delete(&worker.id, false).unwrap();
        team.tick().unwrap();
        let mut state = team.lock();
        assert!(!state.counted.contains_key(&worker.id));
        assert!(!state.ledger(&r.lead.id).reported.contains_key(&worker.id));
    }

    #[test]
    fn a_repeated_reply_reports_the_queue_as_it_is_now() {
        let mut state = State::default();
        assert_eq!(
            state.reply_for("lead", "w1"),
            json!({"worker":"w1","status":"started"})
        );
        for n in [1, 2] {
            state.queue.push(Queued {
                restore_session: None,
                resume_only: false,
                queue_id: format!("q{n}"),
                lead_id: "lead".into(),
                n,
                title: "t".into(),
                agent: AgentKind::Claude,
                edit: false,
                task: "task".into(),
                reason: QueueReason::SessionLimit,
                starting: false,
                generation: 0,
                user: false,
            });
        }
        assert_eq!(
            state.reply_for("lead", "w2"),
            json!({"worker":"w2","status":"queued","position":2})
        );
        assert_eq!(
            state.reply_for("other", "w2"),
            json!({"worker":"w2","status":"started"}),
            "another lead's queue is not this lead's"
        );
    }
}
