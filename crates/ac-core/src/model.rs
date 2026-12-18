use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunningWork {
    pub sessions: u32,
    pub terminals: u32,
    #[serde(default)]
    pub kept_local_terminals: u32,
    #[serde(default)]
    pub kept_remote_terminals: u32,
    pub uncounted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Provider {
    Claude,
    Codex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Account {
    pub id: String,
    pub provider: Provider,
    pub label: String,
    pub config_dir: Option<String>,
    pub is_default: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub organization: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_authenticated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrcaImportStatus {
    pub detected: bool,
    pub claude: u32,
    pub codex: u32,
    pub accounts: Vec<Account>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageSnapshot {
    pub account_id: String,
    pub provider: Provider,
    pub window: String,
    pub used_percent: f64,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BranchPrefix {
    None,
    #[default]
    GitUsername,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanKind {
    Repo,
    MultiRepo,
    NoGit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScannedRepo {
    pub name: String,
    pub path: String,
    pub default_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScanResult {
    pub kind: ScanKind,
    pub path: String,
    pub name: String,
    pub repos: Vec<ScannedRepo>,
}

/// The colours a project can take, in the order new projects get them (`project_count % 6`).
/// The UI offers only these; `ui/src/features/sidebar/colors.ts` mirrors the list.
pub const PROJECT_COLORS: [&str; 6] = [
    "#b45309", "#2563eb", "#4d7c5f", "#7c3aed", "#be185d", "#475569",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProjectKind {
    Repo,
    Group,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Repo {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub path: Option<String>,
    pub default_branch: String,
}

impl Repo {
    pub fn local_path(&self) -> crate::Result<&std::path::Path> {
        self.path
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(std::path::Path::new)
            .ok_or_else(|| {
                crate::CoreError::coded(
                    crate::error::ErrorCode::LocalRepositoryMissing,
                    "This repository has no local copy",
                )
            })
    }
}

/// Per-project settings, stored as JSON in `projects.config_json`. M8 adds `ledger`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ProjectConfig {
    #[serde(default)]
    pub workflow: crate::settings_blocks::ProjectWorkflow,
    pub branch_prefix: BranchPrefix,
    pub ticket_pattern: Option<String>,
    #[serde(default)]
    pub ledger: Option<LedgerConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LedgerConfig {
    pub path: String,
    pub template: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LedgerSection {
    pub ticket: String,
    pub heading: String,
    pub body: String,
    pub rejected: Vec<Rejected>,
    pub last_retest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PriorAttempts {
    pub ticket: String,
    pub section: LedgerSection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Rejected {
    pub approach: String,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftFields {
    pub ticket: String,
    pub title: String,
    pub date: String,
    pub commit: String,
    pub symptom: String,
    pub root_cause: String,
    pub fix: String,
    pub tests: String,
    pub rejected: Vec<Rejected>,
    pub risks: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DraftStatus {
    Draft,
    Written,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LedgerDraft {
    pub id: String,
    pub session_id: String,
    pub project_id: String,
    pub ticket: String,
    pub body_md: String,
    pub status: DraftStatus,
    pub created_at: String,
    pub written_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DraftSource {
    Agent,
    Template,
    Saved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftResult {
    pub draft: LedgerDraft,
    pub source: DraftSource,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LedgerBadge {
    pub session_id: String,
    pub logged: bool,
    pub not_logged: bool,
    pub tried: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: Option<String>,
    pub kind: ProjectKind,
    pub color: String,
    pub hidden: bool,
    #[ts(type = "number")]
    pub sort: i64,
    pub repos: Vec<Repo>,
    pub config: ProjectConfig,
}
impl Project {
    /// Returns the local folder anchor for project files and the ledger.
    pub fn local_root(&self) -> crate::Result<&std::path::Path> {
        self.root_path
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(std::path::Path::new)
            .ok_or_else(|| {
                crate::CoreError::coded(
                    crate::error::ErrorCode::LocalProjectRootMissing,
                    "This project has no local folder",
                )
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectRemovalPreview {
    pub token: String,
    pub session_ids: Vec<String>,
    pub queued_messages: u32,
    pub transcript_items: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectRemovalResult {
    pub cleanup_pending: bool,
}

/// How a scanned folder becomes projects: one repo, one group of repos, one project per repo,
/// or a plain folder without Git.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AddMode {
    Repo,
    Group,
    Separate,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AddProjectInput {
    pub path: String,
    pub mode: AddMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AddRemoteProjectInput {
    pub name: String,
    pub host_id: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachRepoInput {
    pub project_id: String,
    pub host_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HostKind {
    Local,
    Wsl,
    Ssh,
    Docker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SshProblem {
    Invalid,
    NameTaken,
    Ppk,
    Archive,
    KeyInvalid,
    AliasUnresolved,
    Unavailable,
    Unreachable,
    Timeout,
    Changed,
    TrustFailed,
    Login,
    Permissions,
    AgentDisabled,
    AgentStopped,
    AgentAddFailed,
    AgentCleanupFailed,
    ProbeFailed,
    Stale,
    SaveFailed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SshEndpoint {
    pub address: String,
    pub port: u16,
    pub user: String,
    pub key_path: Option<std::path::PathBuf>,
    pub known_hosts: std::path::PathBuf,
}

impl std::fmt::Debug for SshEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SshEndpoint { .. }")
    }
}

/// A local, WSL, SSH or Docker machine. Direct SSH machines have no alias target.
/// `target` is the SSH alias or the container name (it always passes `hosts::valid_target`) and is `None` for this
/// computer and for WSL hosts (they use `distro`); `work_root` is the absolute folder on the host that holds the
/// worktrees of its sessions, `None` until one is chosen (and always `None` for this computer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Host {
    pub id: String,
    pub kind: HostKind,
    pub name: String,
    pub distro: Option<String>,
    pub enabled: bool,
    pub target: Option<String>,
    pub work_root: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub ssh_endpoint: Option<SshEndpoint>,
    #[serde(skip)]
    #[ts(skip)]
    pub ssh_config_route: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ssh_checked: Option<bool>,
}

/// A partial update of a [`Host`]: a key that is absent leaves the field alone, and `work_root: null` clears the
/// folder (`Some(None)`, like the path settings of [`SettingsPatch`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HostPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enabled: Option<bool>,
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | null")]
    pub work_root: Option<Option<String>>,
}

/// A partial update of a [`Project`]: a key that is absent leaves the field alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ProjectPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub sort: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub config: Option<ProjectConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub git_version: Option<String>,
    pub claude_version: Option<String>,
    pub codex_version: Option<String>,
    pub default_ledger_template: String,
    /// S-RS-27: the run before this one did not close normally (its run mark was still there at this start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unclean_exit: Option<crate::crash::UncleanExit>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Language {
    #[default]
    Vi,
    En,
    System,
}

impl Language {
    /// Resolves a Windows LANGID by primary language, including Vietnamese sublanguages.
    pub fn from_langid(langid: u16) -> Self {
        if langid & 0x03ff == 0x2a {
            Self::Vi
        } else {
            Self::En
        }
    }

    pub fn resolved(self) -> Self {
        if self != Self::System {
            return self;
        }
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: this Windows API takes no arguments and returns the user's UI LANGID.
            Self::from_langid(unsafe { GetUserDefaultUILanguage() })
        }
        #[cfg(not(windows))]
        Self::En
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NotifyKind {
    Permission,
    TurnDone,
    Error,
    Exited,
    Bell,
    /// S-SW-11: the turn ended on a usage limit (instead of `TurnDone`).
    Limit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum KeepAwake {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AgentKind {
    Claude,
    Codex,
    Blank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SessionMode {
    Chat,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SessionState {
    Starting,
    Working,
    NeedsPermission,
    WaitingInput,
    Error,
    Done,
    Sleeping,
    Exited,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkStatus {
    Todo,
    InProgress,
    InReview,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GitFileStatus {
    pub path: String,
    pub index: char,
    pub worktree: char,
    pub renamed_from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GitStatus {
    pub branch: String,
    pub upstream: Option<String>,
    #[ts(type = "number")]
    pub ahead: i64,
    #[ts(type = "number")]
    pub behind: i64,
    pub files: Vec<GitFileStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub review: Option<CommitReview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CommitReview {
    pub head: Option<String>,
    pub branch_ref: Option<String>,
    pub tree: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CommitResult {
    pub commit: String,
    pub matches_review: bool,
    pub differing_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Worktree {
    pub id: String,
    pub repo_id: String,
    pub path: String,
    pub branch: String,
    pub base_ref: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Session {
    #[serde(default)]
    #[ts(optional)]
    pub limits: Option<SessionLimits>,
    #[serde(default)]
    #[ts(optional)]
    pub team_limits: Option<SessionLimits>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub reconnect: Option<ReconnectPlan>,
    pub id: String,
    pub project_id: String,
    pub worktree: Option<Worktree>,
    pub cwd: String,
    pub host_id: String,
    pub account_id: Option<String>,
    pub parent_id: Option<String>,
    pub title: String,
    pub creature: String,
    pub auto_named: bool,
    pub agent: AgentKind,
    pub mode: SessionMode,
    pub state: SessionState,
    pub work_status: WorkStatus,
    pub note: String,
    pub pinned: bool,
    pub ticket: Option<String>,
    pub unread: bool,
    #[ts(type = "number | null")]
    pub last_seen_seq: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    /// How freely the agent may act without asking (S-PM-1); `Ask` for a terminal or blank session, which has no such control.
    pub permission_mode: PermissionMode,
    // NULL follows the CLI default (S-MD-1); retained across Sleep/Wake.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// S-MD-1: Fast as the user last set it, `None` while it follows the CLI. Memory only: kept across Sleep/Wake, gone
    /// when the app restarts (ponytail: a `fast` column, with the next migration, if it must outlive the app).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fast: Option<bool>,
    pub context_usage: Option<ContextUsage>,
    // Session total, when the provider reports a cost (S-CX-1).
    pub cost_usd: Option<f64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub team: Option<TeamRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub watchdog_frozen: Option<bool>,
    /// S-RS-7: a working chat session whose agent has said nothing for `STALL_AFTER`: since when (RFC 3339). Memory
    /// only; its next output, a stop, a sleep or an exit clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stalled_since: Option<String>,
    /// S-CH-20: why queued messages wait instead of going at the turn's end. Memory only: the app's next start holds
    /// nothing, and a message the user sends, Steer now, Resume or Clear all lifts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub queue_hold: Option<QueueHold>,
    /// S-SW-*: the session's switch, limit and scheduled send (ARCHITECTURE §17.3); empty for a session that never
    /// switched.
    #[serde(default)]
    pub switch: crate::agent_switch::model::SwitchState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ReconnectPlan {
    pub attempt: u32,
    pub next_in_s: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionLimits {
    pub ram_mb: Option<u32>,
    pub cpu_pct: Option<u32>,
}

impl SessionLimits {
    pub fn normalized(self) -> Self {
        Self {
            ram_mb: self.ram_mb.filter(|v| *v > 0),
            cpu_pct: self.cpu_pct.filter(|v| *v > 0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "role", rename_all = "snake_case")]
#[ts(export)]
pub enum TeamRole {
    Lead,
    Worker { lead_id: String },
}

/// The agent's catalog, never a hard-coded list (S-MD-1): one row per model the CLI runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AgentModel {
    pub value: String,
    pub display_name: String,
    pub supported_efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub is_default: bool,
    /// Claude: the concrete model an alias (e.g. "default") points at, so the UI can name the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resolved_model: Option<String>,
    /// The other values the CLI takes for this model (Claude's `default`, `opus`): a saved alias is this row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub aliases: Vec<String>,
    /// Listed under "More models": the rows Claude marks `overflow`, a Codex model whose family has a newer version.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub older: bool,
    /// Fast: Claude `supportsFastMode`; Codex lists a service tier named Fast.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub supports_fast: bool,
    /// Ultracode (Claude): effort xhigh plus `ultracode`, offered with xhigh. Saved as the effort `ultracode`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub supports_ultracode: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ContextUsage {
    #[ts(type = "number")]
    pub used_tokens: u64,
    #[ts(type = "number")]
    pub max_tokens: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreateSessionInput {
    #[serde(default)]
    #[ts(optional)]
    pub team: Option<bool>,
    pub project_id: String,
    pub repo_id: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub worktree_id: Option<String>,
    pub host_id: Option<String>,
    pub name: Option<String>,
    pub base_ref: Option<String>,
    pub branch: Option<String>,
    pub agent: AgentKind,
    pub mode: SessionMode,
    pub account_id: Option<String>,
    pub parent_id: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub run_setup: Option<bool>,
    /// The model and effort the "+" menu's card chose (M27-T06c); with neither, the Settings defaults.
    #[serde(default)]
    #[ts(optional)]
    pub model: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub effort: Option<String>,
}

impl Default for CreateSessionInput {
    fn default() -> Self {
        Self {
            team: None,
            project_id: String::new(),
            repo_id: None,
            worktree_id: None,
            host_id: None,
            name: None,
            base_ref: None,
            branch: None,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            account_id: None,
            parent_id: None,
            note: None,
            run_setup: None,
            model: None,
            effort: None,
        }
    }
}

/// What creating a session from an input does about its branch (S-CW-10). The Create dialog asks while the user types, to
/// offer "New branch" or "Existing branch" when the branch is taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BranchPlan {
    /// The branch the session would work on: the one asked for, or `<prefix>/<slug>` of the name.
    pub branch: String,
    /// It already exists (a local branch, or a remote-only name as `repo_branches` lists them).
    pub exists: bool,
    /// The worktree that has it checked out, as an OS path: git does not add a second worktree on it.
    pub checked_out_at: Option<String>,
    /// The first of `branch`, `branch-2`, `branch-3`… that does not exist: what "New branch" takes when no name is typed.
    pub free_name: String,
    /// For a remote-only branch (`origin/x`): the local branch Create works on (`x`). None for a local or a new branch.
    pub local_branch: Option<String>,
}

/// Files Git ignores that deleting the worktree would lose (S-SB-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocalOnlyFiles {
    /// Relative to the worktree, `/`-separated; a folder ends in `/`. Names that start with `.env` first, then fewer
    /// `/`, then byte order. At most 50.
    pub paths: Vec<String>,
    /// How many were found (more than `paths.len()` when the list was cut).
    pub total: u32,
    /// False when Git listed more than 5,000 ignored entries and the rest was not looked at.
    pub complete: bool,
}

/// The default is a complete look that found nothing: a delete loses no local-only file.
impl Default for LocalOnlyFiles {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            total: 0,
            complete: true,
        }
    }
}

/// A deletion is paused at this failed archive attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArchiveFailure {
    pub job_id: String,
    pub attempt: u32,
    pub error: crate::error::ArchiveError,
    pub delete_branch: bool,
}
/// What the delete dialog shows before the user confirms (S-SB-7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeletePreview {
    pub local_files: LocalOnlyFiles,
    /// Git can no longer read the worktree: Delete removes the session and leaves the folder on disk.
    pub broken: bool,
    /// The worktree's uncommitted changes (every `git status` row: staged, changed, untracked): the first 20 paths.
    pub uncommitted: Vec<String>,
    /// How many uncommitted changes there are (more than `uncommitted.len()` when the list was cut).
    pub uncommitted_total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archive_failure: Option<ArchiveFailure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch_proof: Option<BranchMergeProof>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BranchMergeProof {
    pub target: String,
    pub base: String,
    pub result: String,
    pub branch_tip: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum BranchKeptReason {
    BranchChanged,
    MergeUnproved,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionDeleteResult {
    pub branch_deleted: bool,
    pub branch_kept: Option<BranchKeptReason>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SessionPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pinned: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub work_status: Option<WorkStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TranscriptItem {
    #[ts(type = "number")]
    pub seq: i64,
    pub at: String,
    pub event: crate::agents::event::AgentEvent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TranscriptPage {
    pub items: Vec<TranscriptItem>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QueuedMessage {
    pub id: String,
    pub session_id: String,
    #[ts(type = "number")]
    pub position: i64,
    pub text: String,
    pub attachments: Vec<String>,
}

/// Why the queue is not sending (S-CH-20): the last turn hit a usage limit, failed (an error or a crash), or the user
/// pressed Stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QueueHold {
    Limit,
    Failed,
    Stopped,
}

/// A slash command an agent offers (S-CH-10): an entry of the `commands` in the reply of Claude Code to its `initialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AgentCommand {
    /// Without the leading slash: `compact`, `team:ping`.
    pub name: String,
    pub description: String,
    /// What the arguments look like (`<name>`); `null` when the agent gave none.
    pub argument_hint: Option<String>,
    /// Other names that run the same command (`cost` for `usage`).
    pub aliases: Vec<String>,
}

/// A piece of PTY output (UTF-8). It travels through the `Channel` of `pty_open`, not through an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PtyChunk {
    pub data: String,
}

/// Raw hosted terminal output. Each sequence and subscription is a decimal u64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum HostViewEvent {
    SnapshotBegin {
        terminal: String,
        subscription: String,
        from_seq: String,
        to_seq: String,
        bytes: u32,
    },
    SnapshotChunk {
        terminal: String,
        subscription: String,
        seq: String,
        bytes: Vec<u8>,
    },
    SnapshotEnd {
        terminal: String,
        subscription: String,
        to_seq: String,
    },
    Output {
        terminal: String,
        subscription: String,
        seq: String,
        bytes: Vec<u8>,
    },
    DataGap {
        terminal: String,
        subscription: String,
        from_seq: String,
        to_seq: String,
    },
    Exit {
        terminal: String,
        subscription: String,
        code: Option<i32>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostViewAttach {
    pub terminal: String,
    pub subscription: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum SendOutcome {
    Sent,
    Attempted { id: String },
    Queued { queued: QueuedMessage },
}

/// A permission request nobody has answered, as the split view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PendingPermission {
    #[serde(default)]
    pub risky: bool,
    pub request_id: String,
    pub tool: String,
    /// What the tool was asked to do on one line: the command, else the file, else the input as JSON (at most 200 characters).
    pub input_summary: String,
    /// When the core refuses on its own (RFC 3339).
    pub deadline: String,
}

/// What a split view pane needs to know about a session without opening it: no read mark is touched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionPeek {
    pub session_id: String,
    pub pending_permission: Option<PendingPermission>,
    pub last_agent_text: Option<String>,
    /// The newest error, unless the user has written since.
    pub last_error: Option<String>,
    /// The text of the newest notice of the transcript (a notice key such as `notice.team_app_closed`), if any.
    pub last_notice: Option<String>,
    /// The newest completed turn, unless a user message is newer.
    pub last_turn_completed: Option<TranscriptItem>,
    /// At most three nonblank lines of a shell terminal (terminal mode, blank agent).
    pub terminal_tail: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GroupBy {
    #[default]
    Project,
    Status,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SortBy {
    #[default]
    Activity,
    Recent,
    Name,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CardLayout {
    #[default]
    Detailed,
    Compact,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SidebarPrefs {
    pub group_by: GroupBy,
    pub sort_by: SortBy,
    pub layout: CardLayout,
    pub show_done: bool,
    pub collapsed: bool,
    #[serde(default)]
    pub hosts_collapsed: bool,
}

impl Default for SidebarPrefs {
    fn default() -> Self {
        SidebarPrefs {
            group_by: GroupBy::Project,
            sort_by: SortBy::Activity,
            layout: CardLayout::Detailed,
            show_done: false,
            collapsed: false,
            hosts_collapsed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Settings {
    #[serde(default)]
    pub hosts_ops: crate::settings_blocks::HostsOpsSettings,
    #[serde(default)]
    pub team: crate::settings_blocks::TeamSettings,
    #[serde(default)]
    pub background: crate::settings_blocks::BackgroundSettings,
    #[serde(default)]
    pub terminal: crate::settings_blocks::TerminalSettings,
    #[serde(default)]
    pub network: crate::settings_blocks::NetworkSettings,
    #[serde(default)]
    pub agents_launch: crate::settings_blocks::AgentsLaunchSettings,
    #[serde(default)]
    pub chat: crate::settings_blocks::ChatSettings,
    #[serde(default)]
    pub appearance: crate::settings_blocks::AppearanceSettings,
    #[serde(default)]
    pub statusbar: crate::settings_blocks::StatusbarSettings,
    #[serde(default)]
    pub notifications: crate::settings_blocks::NotificationsSettings,
    #[serde(default)]
    pub general: crate::settings_blocks::GeneralSettings,
    #[serde(default)]
    pub quick_commands: crate::settings_blocks::QuickCommandsSettings,
    #[serde(default)]
    pub source_control: crate::settings_blocks::SourceControlSettings,
    #[serde(default)]
    pub worktree: crate::settings_blocks::WorktreeSettings,
    #[serde(default)]
    pub cleanup: crate::settings_blocks::CleanupSettings,
    #[serde(default)]
    pub usage: crate::settings_blocks::UsageSettings,
    #[serde(default)]
    pub shortcuts: crate::settings_blocks::ShortcutsSettings,
    /// Settings › Accounts (S-AC-16).
    #[serde(default)]
    pub accounts: crate::settings_blocks::AccountsSettings,
    pub default_branch_prefix: BranchPrefix,
    pub language: Language,
    pub theme: Theme,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: u16,
    pub keep_awake: KeepAwake,
    #[ts(type = "number")]
    pub permission_timeout_secs: u64,
    pub default_agent: AgentKind,
    pub default_mode: SessionMode,
    pub notify_permission: bool,
    pub notify_turn_done: bool,
    pub claude_path: Option<String>,
    pub codex_path: Option<String>,
    pub worktree_root: Option<String>,
    pub sidebar: SidebarPrefs,
    /// The welcome flow (sign in to the agents) has been finished or skipped (S-OB-1).
    pub onboarding_done: bool,
    /// What a new Claude / Codex session starts with (S-PM-3).
    #[serde(default)]
    pub claude_defaults: AgentDefaults,
    #[serde(default)]
    pub codex_defaults: AgentDefaults,
    #[serde(default = "default_orca_import_enabled")]
    pub orca_import_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hosts_ops: Default::default(),
            team: Default::default(),
            background: Default::default(),
            terminal: Default::default(),
            network: Default::default(),
            agents_launch: Default::default(),
            chat: Default::default(),
            appearance: Default::default(),
            statusbar: Default::default(),
            notifications: Default::default(),
            general: Default::default(),
            quick_commands: Default::default(),
            source_control: Default::default(),
            worktree: Default::default(),
            cleanup: Default::default(),
            usage: Default::default(),
            shortcuts: Default::default(),
            accounts: Default::default(),
            orca_import_enabled: true,
            default_branch_prefix: BranchPrefix::GitUsername,
            language: Language::Vi,
            theme: Theme::System,
            ui_scale: default_ui_scale(),
            keep_awake: KeepAwake::Auto,
            permission_timeout_secs: 600,
            default_agent: AgentKind::Claude,
            default_mode: SessionMode::Chat,
            notify_permission: true,
            notify_turn_done: true,
            claude_path: None,
            codex_path: None,
            worktree_root: None,
            sidebar: SidebarPrefs::default(),
            onboarding_done: false,
            claude_defaults: AgentDefaults::default(),
            codex_defaults: AgentDefaults::default(),
        }
    }
}

fn default_ui_scale() -> u16 {
    100
}

fn default_orca_import_enabled() -> bool {
    true
}

/// A partial update of [`Settings`]. A key that is absent leaves the setting alone.
/// The three path settings are `Option<Option<String>>`: `Some(None)` (JSON `null`) clears the path.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hosts_ops: Option<crate::settings_blocks::HostsOpsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub team: Option<crate::settings_blocks::TeamSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub background: Option<crate::settings_blocks::BackgroundSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub terminal: Option<crate::settings_blocks::TerminalSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub network: Option<crate::settings_blocks::NetworkSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agents_launch: Option<crate::settings_blocks::AgentsLaunchSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chat: Option<crate::settings_blocks::ChatSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub appearance: Option<crate::settings_blocks::AppearanceSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub statusbar: Option<crate::settings_blocks::StatusbarSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notifications: Option<crate::settings_blocks::NotificationsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub general: Option<crate::settings_blocks::GeneralSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quick_commands: Option<crate::settings_blocks::QuickCommandsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_control: Option<crate::settings_blocks::SourceControlSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub worktree: Option<crate::settings_blocks::WorktreeSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cleanup: Option<crate::settings_blocks::CleanupSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub usage: Option<crate::settings_blocks::UsageSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shortcuts: Option<crate::settings_blocks::ShortcutsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub accounts: Option<crate::settings_blocks::AccountsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_branch_prefix: Option<BranchPrefix>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub language: Option<Language>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub theme: Option<Theme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ui_scale: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep_awake: Option<KeepAwake>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub permission_timeout_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_agent: Option<AgentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_mode: Option<SessionMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notify_permission: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notify_turn_done: Option<bool>,
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | null")]
    pub claude_path: Option<Option<String>>,
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | null")]
    pub codex_path: Option<Option<String>>,
    #[serde(deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | null")]
    pub worktree_root: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sidebar: Option<SidebarPrefs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub onboarding_done: Option<bool>,
    /// Replaces the whole block of that agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_defaults: Option<AgentDefaults>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub codex_defaults: Option<AgentDefaults>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub orca_import_enabled: Option<bool>,
}

/// serde's default turns both an absent key and `null` into `None`. With `#[serde(default)]` on the
/// struct, this makes only an explicit `null` become `Some(None)`.
fn nullable<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

impl Settings {
    /// Overwrites every setting the patch names; leaves the others alone.
    pub fn apply(&mut self, p: SettingsPatch) {
        if let Some(v) = p.hosts_ops {
            self.hosts_ops = v;
        }
        if let Some(v) = p.team {
            self.team = v;
        }
        if let Some(v) = p.background {
            self.background = v;
        }
        if let Some(v) = p.terminal {
            self.terminal = v;
        }
        if let Some(v) = p.network {
            self.network = v;
        }
        if let Some(v) = p.agents_launch {
            self.agents_launch = v;
        }
        if let Some(v) = p.chat {
            self.chat = v;
        }
        if let Some(v) = p.appearance {
            self.appearance = v;
        }
        if let Some(v) = p.statusbar {
            self.statusbar = v;
        }
        if let Some(v) = p.notifications {
            self.notifications = v;
        }
        if let Some(v) = p.general {
            self.general = v;
        }
        if let Some(v) = p.quick_commands {
            self.quick_commands = v;
        }
        if let Some(v) = p.source_control {
            self.source_control = v;
        }
        if let Some(v) = p.worktree {
            self.worktree = v;
        }
        if let Some(v) = p.cleanup {
            self.cleanup = v;
        }
        if let Some(v) = p.usage {
            self.usage = v;
        }
        if let Some(v) = p.shortcuts {
            self.shortcuts = v;
        }
        if let Some(v) = p.accounts {
            self.accounts = v;
        }
        if let Some(v) = p.orca_import_enabled {
            self.orca_import_enabled = v;
        }
        if let Some(v) = p.default_branch_prefix {
            self.default_branch_prefix = v;
        }
        if let Some(v) = p.language {
            self.language = v;
        }
        if let Some(v) = p.theme {
            self.theme = v;
        }
        if let Some(v) = p.ui_scale {
            self.ui_scale = v;
        }
        if let Some(v) = p.keep_awake {
            self.keep_awake = v;
        }
        if let Some(v) = p.permission_timeout_secs {
            self.permission_timeout_secs = v;
        }
        if let Some(v) = p.default_agent {
            self.default_agent = v;
        }
        if let Some(v) = p.default_mode {
            self.default_mode = v;
        }
        if let Some(v) = p.notify_permission {
            self.notify_permission = v;
        }
        if let Some(v) = p.notify_turn_done {
            self.notify_turn_done = v;
        }
        if let Some(v) = p.claude_path {
            self.claude_path = v;
        }
        if let Some(v) = p.codex_path {
            self.codex_path = v;
        }
        if let Some(v) = p.worktree_root {
            self.worktree_root = v;
        }
        if let Some(v) = p.sidebar {
            self.sidebar = v;
        }
        if let Some(v) = p.onboarding_done {
            self.onboarding_done = v;
        }
        if let Some(v) = p.claude_defaults {
            self.claude_defaults = v;
        }
        if let Some(v) = p.codex_defaults {
            self.codex_defaults = v;
        }
    }

    /// What a new session of `agent` starts with.
    pub fn defaults_for(&self, agent: AgentKind) -> AgentDefaults {
        match agent {
            AgentKind::Claude => self.claude_defaults.clone(),
            AgentKind::Codex => self.codex_defaults.clone(),
            AgentKind::Blank => AgentDefaults::default(),
        }
    }
}

/// How freely an agent may act without asking the user (S-PM-1). Each agent adapter turns it into what its CLI
/// understands: Claude `--permission-mode` / `set_permission_mode`, Codex `approvalPolicy` + sandbox.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PermissionMode {
    /// Asks before edits and commands (the default).
    #[default]
    Ask,
    /// Edits (Claude) or edits and commands inside the project sandbox (Codex) go through without asking.
    AcceptEdits,
    /// The agent plans first and asks for approval of the plan (Claude only).
    Plan,
    /// Never asks: every permission check is off. The only mode that is dangerous, so the UI confirms it twice.
    Bypass,
}

impl PermissionMode {
    /// The modes an agent can be put in: all four for Claude; Codex has no plan mode in the protocol the app uses;
    /// a blank terminal has none.
    pub fn supported_by(self, agent: AgentKind) -> bool {
        match agent {
            AgentKind::Claude => true,
            AgentKind::Codex => self != PermissionMode::Plan,
            AgentKind::Blank => false,
        }
    }

    /// The snake_case name the UI and the transcript notice keys use.
    pub fn name(self) -> &'static str {
        match self {
            PermissionMode::Ask => "ask",
            PermissionMode::AcceptEdits => "accept_edits",
            PermissionMode::Plan => "plan",
            PermissionMode::Bypass => "bypass",
        }
    }
}

/// What a new session of one agent starts with (S-PM-3), set in Settings > Agents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AgentDefaults {
    pub permission_mode: PermissionMode,
}

/// Folder or file, in the Files tab (S-DT-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FileKind {
    Dir,
    File,
}

/// One entry of a folder in the Files tab: `path` is relative to the session's folder and always uses `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub kind: FileKind,
    #[serde(default)]
    pub ignored: bool,
}

/// What the file viewer can show of a file: its text, or why it shows none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum FileBody {
    Text {
        text: String,
    },
    /// It has NUL bytes: git's own test for "not text".
    Binary,
    /// More than 1 MB (an image: more than 20 MB): not read at all.
    TooLarge,
    /// A picture the viewer draws: png, jpeg, gif, webp, bmp, ico or svg, told by its first bytes (an svg also by its
    /// name), at most 20 MB. `data` is the file's own bytes in base64 and `mime` one of a fixed set; the UI shows it as an
    /// `<img>` only, so nothing in an svg can run.
    Image {
        mime: String,
        data: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileRead {
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
    pub body: FileBody,
}

/// Files whose path contains what the Files tab's filter box holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileMatches {
    pub paths: Vec<String>,
    /// There were more than the limit: only the first ones are here.
    pub truncated: bool,
}

/// What a tab shows (S-SH-4, M28-T06): a session's chat or terminal, a file, a diff, or (M27-T01) a plain shell of the
/// workspace, "Terminal n", that runs in the session's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TabKind {
    Session,
    File,
    Diff,
    Terminal,
}

/// One tab of a workspace (S-SH-4, M28-T06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TabRef {
    pub id: String,
    pub kind: TabKind,
    /// The session the tab belongs to: a file or a diff is read through it, a terminal runs in its folder, and every tab
    /// goes with its session.
    pub session_id: String,
    /// The file's path or the diff's target, as the UI wrote it; a terminal tab's number ("1", "2", …), which the core
    /// gives; none for a session tab.
    pub target: Option<String>,
    pub pinned: bool,
    /// A terminal tab's shell (`TAB_SHELLS`: `pwsh`, `powershell`, `cmd`, `git-bash`, `wsl`); none: the default shell of
    /// Settings › Terminal. Never set on another kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shell: Option<String>,
}

/// What `tabs_open` opens: a session's own tab (`target` none), a file or a diff (`target` set) read through it, or a new
/// terminal tab (`target` none: the core numbers it) running in the session's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TabTarget {
    pub session_id: String,
    pub kind: TabKind,
    pub target: Option<String>,
    /// A terminal tab only: the shell it runs (see `TabRef::shell`); none for the default shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shell: Option<String>,
}

/// A workspace and its tabs (M28-T06): a worktree, a folder project on one host, or a session whose worktree row is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceTabs {
    /// `wt:<worktree id>`, `dir:<project id>@<host id>` or `s:<session id>`: the core computes it from the tabs' session.
    pub key: String,
    /// In the order of the strip, pinned tabs first.
    pub tabs: Vec<TabRef>,
    /// The id of the tab last opened in this workspace, when it is still one of `tabs`.
    pub active: Option<String>,
    /// When the workspace was last opened (RFC 3339).
    pub last_visit: Option<String>,
}

/// Every workspace that has tabs, and the one that is open. The core keeps them for the next launch; the UI changes them one
/// tab at a time (`tabs_open`, `tabs_activate`, `tabs_close`, `tabs_pin`, `tabs_move`). A terminal tab's shell is not kept
/// across a restart: it starts again in the same folder when its view first asks (`term_open`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TabsState {
    pub workspaces: Vec<WorkspaceTabs>,
    /// The key of the open workspace, one of `workspaces`, or none (the home screen).
    pub current: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    // S-SB-2: old settings expand hosts by default; an explicit choice round-trips.
    #[test]
    fn sidebar_prefs_default_hosts_expanded() {
        let old = serde_json::json!({
            "group_by": "project", "sort_by": "activity", "layout": "detailed",
            "show_done": false, "collapsed": false
        });
        let prefs: SidebarPrefs = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(prefs).unwrap().get("hosts_collapsed"),
            Some(&serde_json::Value::Bool(false))
        );
        assert_eq!(
            serde_json::to_value(SidebarPrefs::default()).unwrap()["hosts_collapsed"],
            false
        );
        let mut saved = old;
        saved["hosts_collapsed"] = true.into();
        let prefs: SidebarPrefs = serde_json::from_value(saved).unwrap();
        assert_eq!(
            serde_json::to_value(prefs).unwrap()["hosts_collapsed"],
            true
        );
    }
    // S-SE-8
    #[test]
    fn se_system_language_resolves_primary_langid_and_preserves_explicit_language() {
        assert_eq!(Language::from_langid(0x042a), Language::Vi);
        assert_eq!(Language::from_langid(0x082a), Language::Vi);
        assert_eq!(Language::from_langid(0x0409), Language::En);
        assert_eq!(Language::from_langid(0), Language::En);
        assert!(matches!(
            Language::System.resolved(),
            Language::Vi | Language::En
        ));
        assert_eq!(Language::Vi.resolved(), Language::Vi);
        assert_eq!(Language::En.resolved(), Language::En);
        assert_eq!(Language::default(), Language::Vi);
        assert_eq!(
            serde_json::to_string(&Language::System).unwrap(),
            "\"system\""
        );
    }
    // S-GL-1, S-GL-2, S-SE-1
    #[test]
    fn settings_default_values() {
        let s = Settings::default();
        assert_eq!(s.language, Language::Vi);
        assert_eq!(s.theme, Theme::System);
        assert_eq!(s.permission_timeout_secs, 600);
        assert_eq!(s.default_agent, AgentKind::Claude);
        assert_eq!(s.sidebar.layout, CardLayout::Detailed);
    }
    // S-PM-1
    #[test]
    fn permission_mode_is_named_in_snake_case_and_ask_is_the_default() {
        for (mode, name) in [
            (PermissionMode::Ask, "ask"),
            (PermissionMode::AcceptEdits, "accept_edits"),
            (PermissionMode::Plan, "plan"),
            (PermissionMode::Bypass, "bypass"),
        ] {
            assert_eq!(serde_json::to_string(&mode).unwrap(), format!("\"{name}\""));
            assert_eq!(mode.name(), name);
        }
        assert_eq!(PermissionMode::default(), PermissionMode::Ask);
        let s = Settings::default();
        assert_eq!(s.claude_defaults.permission_mode, PermissionMode::Ask);
        assert_eq!(s.codex_defaults.permission_mode, PermissionMode::Ask);
    }
    // S-PM-1
    #[test]
    fn codex_has_no_plan_mode_and_a_blank_session_has_no_mode_at_all() {
        for mode in [
            PermissionMode::Ask,
            PermissionMode::AcceptEdits,
            PermissionMode::Plan,
            PermissionMode::Bypass,
        ] {
            assert!(mode.supported_by(AgentKind::Claude), "{mode:?}");
            assert_eq!(
                mode.supported_by(AgentKind::Codex),
                mode != PermissionMode::Plan,
                "{mode:?}"
            );
            assert!(!mode.supported_by(AgentKind::Blank), "{mode:?}");
        }
    }
    // S-PM-3
    #[test]
    fn settings_saved_before_the_defaults_existed_load_with_ask() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json.as_object_mut().unwrap().remove("claude_defaults");
        json.as_object_mut().unwrap().remove("codex_defaults");
        let s: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(s.codex_defaults.permission_mode, PermissionMode::Ask);
    }
    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(serde_json::to_string(&Theme::System).unwrap(), "\"system\"");
        assert_eq!(serde_json::to_string(&KeepAwake::Auto).unwrap(), "\"auto\"");
    }
    #[test]
    fn patch_applies_only_given_fields() {
        let mut s = Settings::default();
        s.apply(SettingsPatch {
            theme: Some(Theme::Dark),
            claude_path: Some(Some("C:\\x\\claude.exe".into())),
            ..Default::default()
        });
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.language, Language::Vi);
        assert_eq!(s.claude_path.as_deref(), Some("C:\\x\\claude.exe"));
        s.apply(SettingsPatch {
            claude_path: Some(None),
            ..Default::default()
        });
        assert_eq!(s.claude_path, None);
    }
    #[test]
    fn patch_json_absent_keeps_and_null_clears() {
        let p: SettingsPatch = serde_json::from_str(
            r#"{"theme":"dark","claude_path":null,"codex_path":"D:\\bin\\codex.exe"}"#,
        )
        .unwrap();
        assert_eq!(p.theme, Some(Theme::Dark));
        assert_eq!(p.claude_path, Some(None), "null must clear the path");
        assert_eq!(p.codex_path, Some(Some("D:\\bin\\codex.exe".into())));
        assert_eq!(
            p.worktree_root, None,
            "an absent key must leave the setting alone"
        );
        assert_eq!(p.language, None);
        let back: SettingsPatch =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p, "a patch must survive a JSON round trip");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageDeliveryState {
    Attempted,
    Delivered,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeliveryItem {
    pub id: String,
    pub session_id: String,
    pub request_id: Option<String>,
    pub state: MessageDeliveryState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DeliveryRetry {
    Retry,
    Reenter,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeliveryRow {
    pub item: DeliveryItem,
    #[ts(type = "number")]
    pub seq: i64,
    pub retry: DeliveryRetry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DraftKind {
    Session,
    Db,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ComposerDraft {
    pub kind: DraftKind,
    pub session_id: String,
    pub text: String,
    pub attachments: Vec<String>,
    pub revision: u32,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub enum SshDraft {
    Direct {
        address: String,
        port: u16,
        user: String,
        key_path: String,
        name: String,
    },
    Alias {
        alias: String,
    },
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SshStep {
    Port,
    Fingerprint,
    Login,
    System,
    Tools,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SshFacts {
    pub os: String,
    pub cpu: u32,
    pub ram_mib: u32,
    pub disk_free_mib: u32,
    pub tmux: bool,
    pub claude: bool,
    pub codex: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SshCheck {
    Next {
        id: String,
        step: SshStep,
    },
    Trust {
        id: String,
        address: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
    },
    NeedsAgent {
        id: String,
    },
    ConfiguredRoute {
        id: String,
        alias: String,
    },
    Failed {
        id: Option<String>,
        step: SshStep,
        problem: SshProblem,
    },
    Existing {
        host: Host,
    },
    Ready {
        id: String,
        facts: SshFacts,
    },
    Saved {
        host: Host,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SshAction {
    Advance,
    Confirm,
    LoadKey,
    SaveRoute,
    Save,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanSource {
    SystemDefault,
    Orca,
    Environment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanProblem {
    MissingCli,
    Timeout,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScannedSignIn {
    pub provider: Provider,
    pub source: ScanSource,
    pub reference: Option<String>,
    pub folder: Option<String>,
    pub status: crate::auth::AuthStatus,
    pub problem: Option<ScanProblem>,
    pub added: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostSignIn {
    pub provider: Provider,
    pub status: crate::auth::AuthStatus,
    pub problem: Option<ScanProblem>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SshConfigRoute {
    Direct,
    Configured,
    IncludedProxy,
    Exec,
    Unresolved,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SshConfigHost {
    pub alias: String,
    pub address: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub key_path: Option<String>,
    pub added: bool,
    pub route: SshConfigRoute,
}
