//! Worktree cleanup (S-SE-13). All removals go through SessionService, never force Git.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex, PoisonError,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::git::run_git;
use crate::model::{Session, SessionState};
use crate::projects::ProjectService;
use crate::pty::PtyManager;
use crate::sessions::SessionService;
use crate::settings::SettingsService;
use crate::settings_blocks::{cleanup::KeepWhen, CleanupSettings};
use crate::{Core, CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Reason {
    Merged,
    Unchanged,
    Inactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Cause {
    Running,
    SharedWorktree,
    UncommittedChanges,
    UnpushedCommits,
    IgnoredFiles,
    Pinned,
    NoRuleMatched,
    GitError,
    MainCheckout,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Candidate {
    pub session_id: String,
    pub worktree_path: String,
    pub branch: String,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Kept {
    pub session_id: String,
    pub cause: Cause,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupPreview {
    pub remove: Vec<Candidate>,
    pub kept: Vec<Kept>,
    // RFC 3339 UTC, aligned with the scheduler's next automatic tick. None when all rules are off.
    #[serde(default)]
    pub next_run_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Trigger {
    Manual,
    Startup,
    Hourly,
    RuleChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Removed {
    pub session_id: String,
    pub branch: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub reasons: Vec<Reason>,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub freed_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupError {
    pub session_id: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupRun {
    pub at: String,
    pub trigger: Trigger,
    pub removed: Vec<Removed>,
    pub kept_count: usize,
    pub errors: Vec<CleanupError>,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub freed_bytes: Option<u64>,
    #[serde(default)]
    pub kept: Vec<Kept>,
    #[serde(default)]
    pub error: Option<String>,
}

pub fn candidates(core: &Core) -> Result<CleanupPreview> {
    core.cleanup.service.preview()
}
pub fn run(
    core: &Core,
    trigger: Trigger,
    confirmed_ids: Option<Vec<String>>,
) -> Result<CleanupRun> {
    core.cleanup.service.run(trigger, confirmed_ids)
}
pub fn confirm_rules(core: &Core) -> Result<()> {
    if !core.cleanup.service.confirm()? {
        return Ok(());
    }
    if let Some((sender, _)) = core
        .cleanup
        .thread
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        if !core
            .cleanup
            .service
            .rule_change_pending
            .swap(true, Ordering::SeqCst)
        {
            sender
                .send(SchedulerMessage::RuleChange)
                .map_err(|_| CoreError::Invalid("cleanup scheduler stopped".into()))?;
        }
        Ok(())
    } else {
        Err(CoreError::Invalid("cleanup scheduler stopped".into()))
    }
}

/// Unix seconds; a backward clock adjustment never makes a run due early.
pub fn due(now: i64, last_run: Option<i64>) -> bool {
    last_run.is_none_or(|last| now.saturating_sub(last) >= 3600)
}

// ponytail: one fixed list for every project; a per-project list (ProjectConfig) when a repo keeps real data in one of these.
/// Folders a build or an install recreates: an ignored entry inside one never keeps a worktree
/// ("node_modules and build output don't count", workspace-cleanup.11).
const REGENERABLE_DIRS: [&str; 15] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".gradle",
    "coverage",
];

/// The ignored files and folders of a worktree as `!! path` entries: a folder that matches an ignore pattern is one
/// entry (`node_modules/`) instead of every file inside it. The explicit mode keeps a user's own
/// `status.showUntrackedFiles=no` from making git refuse the command.
const IGNORED_STATUS: [&str; 5] = [
    "status",
    "--ignored=matching",
    "--porcelain",
    "-z",
    "--untracked-files=normal",
];

// ponytail: a constant, not a setting; a field of CleanupSettings if the pane ever gets a control for it.
/// The spec's hidden `unchanged.afterDays` (1): a worktree nobody touched for this long (workspace-cleanup.6).
const UNCHANGED_AFTER_SECS: i64 = 86_400;

/// Whether a path of `git status --ignored=matching` is, or lies inside, a regenerable folder.
fn is_regenerable(path: &str) -> bool {
    let mut parts = path.split('/');
    // The last part is a file name, or empty after the `/` of a folder entry: never a folder to look up.
    parts.next_back();
    parts.any(|part| REGENERABLE_DIRS.contains(&part))
}

/// What one worktree check may read while it looks for repositories inside its regenerable folders.
#[derive(Clone, Copy)]
struct WalkLimits {
    entries: usize,
    time: Duration,
}

// ponytail: ceiling = 20 000 entries or 2 s for ALL regenerable folders of one worktree check; a folder bigger than that
// (a large node_modules or target) keeps its worktree instead of losing it. Raise it, or remember the answer per folder,
// if that keeps too many worktrees. Only a `.git` entry is recognised: a bare repository in there is not.
const NESTED_REPO_WALK: WalkLimits = WalkLimits {
    entries: 20_000,
    time: Duration::from_secs(2),
};

/// Best-effort logical file bytes, bounded independently of the protection walk. Links/reparse points contribute
/// no target bytes. Failure, overflow or an exhausted allowance means unknown, never a reason to keep/delete.
fn worktree_bytes(root: &Path, limits: WalkLimits) -> Option<u64> {
    let mut walk = Walk::new(limits);
    let meta = root.symlink_metadata().ok()?;
    if is_link(&meta) || !meta.is_dir() {
        return None;
    }
    let mut bytes = 0u64;
    let mut pending = VecDeque::from([root.to_path_buf()]);
    while let Some(dir) = pending.pop_front() {
        if walk.spent() {
            return None;
        }
        // Recheck queued directories before opening: never intentionally traverse a link/reparse point.
        let meta = dir.symlink_metadata().ok()?;
        if is_link(&meta) {
            continue;
        }
        for entry in std::fs::read_dir(&dir).ok()? {
            if walk.spent() {
                return None;
            }
            walk.entries_left -= 1;
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            if is_link(&meta) {
                continue;
            }
            if meta.is_dir() {
                pending.push_back(entry.path());
            } else if meta.is_file() {
                bytes = bytes.checked_add(meta.len())?;
            } else {
                return None;
            }
        }
    }
    (!walk.out_of_time()).then_some(bytes)
}

/// A link of any kind is never walked: on Windows every reparse point (a junction or symlink, and the tags std does not
/// call a symlink either), elsewhere a symlink. Its target is not part of the worktree, and removal only unlinks it.
#[cfg(windows)]
fn is_link(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_REPARSE_POINT
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// The allowance one worktree check has left for [`Walk::may_hold_repository`].
struct Walk {
    entries_left: usize,
    deadline: Instant,
}

impl Walk {
    fn new(limits: WalkLimits) -> Self {
        Self {
            entries_left: limits.entries,
            deadline: Instant::now() + limits.time,
        }
    }

    fn out_of_time(&self) -> bool {
        Instant::now() >= self.deadline
    }

    /// No time left, or no entries left to look at.
    fn spent(&self) -> bool {
        self.entries_left == 0 || self.out_of_time()
    }

    /// Whether a repository may live inside `folder`: a `.git` entry (a folder, or the file of a worktree or submodule)
    /// at any depth, or the allowance ran out, or something could not be read. `git status` cannot see into an ignored
    /// folder, and removing the worktree deletes whatever is in there. A link ([`is_link`]) is never followed and never
    /// counts, whether it is the folder itself or sits inside it. Breadth first, so a repository near the top is found
    /// before the allowance goes on build output below it.
    fn may_hold_repository(&mut self, folder: &Path) -> bool {
        match folder.symlink_metadata() {
            Ok(meta) if is_link(&meta) => return false,
            Ok(_) => {}
            Err(_) => return true,
        }
        let mut pending = VecDeque::from([folder.to_path_buf()]);
        while let Some(dir) = pending.pop_front() {
            // Before every read, also of a folder that turns out empty: no allowance left is a maybe.
            if self.spent() {
                return true;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return true;
            };
            for entry in entries {
                if self.spent() {
                    return true;
                }
                self.entries_left -= 1;
                let Ok(entry) = entry else {
                    return true;
                };
                // The name comes first: a link called `.git` still counts.
                if entry.file_name().eq_ignore_ascii_case(".git") {
                    return true;
                }
                // `DirEntry::metadata` does not follow links.
                match entry.metadata() {
                    Ok(meta) if is_link(&meta) => {}
                    Ok(meta) if meta.is_dir() => pending.push_back(entry.path()),
                    Ok(_) => {}
                    Err(_) => return true,
                }
            }
        }
        // "No repository" is only the answer of a walk that still had time.
        self.out_of_time()
    }
}

/// Whether one `!! path` entry of [`IGNORED_STATUS`] keeps the worktree: anything outside the regenerable folders does,
/// and so does a regenerable folder a repository may live in.
fn keeps_worktree(root: &Path, entry: &str, walk: &mut Walk) -> bool {
    if !is_regenerable(entry) {
        return true;
    }
    // A regenerable file (`src/__pycache__/a.pyc`) never counts; only a folder can hide a repository.
    if !entry.ends_with('/') {
        return false;
    }
    let folder: PathBuf = entry.split('/').filter(|part| !part.is_empty()).collect();
    walk.may_hold_repository(&root.join(folder))
}

struct PreviewConfirmation {
    revision: u64,
    hash: String,
    ids: Vec<String>,
    confirmed: bool,
}

struct Service {
    settings: Arc<SettingsService>,
    projects: Arc<ProjectService>,
    sessions: Arc<SessionService>,
    pty: Arc<PtyManager>,
    preview: Mutex<Option<PreviewConfirmation>>,
    rule_change_pending: AtomicBool,
    /// A field, not the constant, so a test can shrink it.
    nested_repo_walk: WalkLimits,
    size_walk: WalkLimits,
    next_run: Mutex<i64>,
}

impl Service {
    fn merged(&self, session: &Session) -> std::result::Result<bool, Cause> {
        let w = session.worktree.as_ref().ok_or(Cause::MainCheckout)?;
        let project = self
            .projects
            .get(&session.project_id)
            .map_err(|_| Cause::GitError)?;
        let repo = project
            .repos
            .iter()
            .find(|r| r.id == w.repo_id)
            .ok_or(Cause::GitError)?;
        crate::git::validate_ref_argument(&repo.default_branch).map_err(|_| Cause::GitError)?;
        let merged = run_git(
            Path::new(&w.path),
            &[
                "branch",
                "--merged",
                &repo.default_branch,
                "--format=%(refname:short)",
            ],
        )
        .map_err(|_| Cause::GitError)?;
        Ok(merged.lines().any(|b| b.trim() == w.branch))
    }

    fn classify(
        &self,
        session: &Session,
        rules: &CleanupSettings,
        now: i64,
    ) -> std::result::Result<Vec<Reason>, Cause> {
        let w = session.worktree.as_ref().ok_or(Cause::MainCheckout)?;
        if self
            .sessions
            .worktree_is_shared(session, w)
            .map_err(|_| Cause::GitError)?
        {
            return Err(Cause::SharedWorktree);
        }
        if self
            .sessions
            .remote_worktree_repo(session)
            .map_err(|_| Cause::GitError)?
            .is_some()
        {
            return Err(Cause::GitError);
        }
        if session.pinned || rules.pinned.contains(&session.id) {
            return Err(Cause::Pinned);
        }
        if self.sessions.is_running(&session.id)
            || self
                .pty
                .is_alive(&crate::sessions::terminal::terminal_key(session))
            || matches!(
                session.state,
                SessionState::Starting
                    | SessionState::Working
                    | SessionState::NeedsPermission
                    | SessionState::WaitingInput
            )
        {
            return Err(Cause::Running);
        }
        let path = Path::new(&w.path);
        let project = self
            .projects
            .get(&session.project_id)
            .map_err(|_| Cause::GitError)?;
        let repo = project
            .repos
            .iter()
            .find(|r| r.id == w.repo_id)
            .ok_or(Cause::GitError)?;
        let git = |args: &[&str]| run_git(path, args).map_err(|_| Cause::GitError);
        // Verify it is a linked worktree of this repository, never a main checkout or a subfolder.
        let common = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
        let git_dir = git(&["rev-parse", "--absolute-git-dir"])?;
        let canonical = |p: &str| std::fs::canonicalize(p.trim()).map_err(|_| Cause::GitError);
        if canonical(&common)? == canonical(&git_dir)? {
            return Err(Cause::MainCheckout);
        }
        let repo_common = run_git(
            Path::new(&repo.path),
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|_| Cause::GitError)?;
        let top = git(&["rev-parse", "--show-toplevel"])?;
        if canonical(&common)? != canonical(&repo_common)?
            || canonical(&top)? != std::fs::canonicalize(path).map_err(|_| Cause::GitError)?
        {
            return Err(Cause::GitError);
        }
        let branch = git(&["symbolic-ref", "--short", "HEAD"])?;
        if branch.trim() != w.branch {
            return Err(Cause::GitError);
        }
        let status = git(&[
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ])?;
        if !status.is_empty() {
            return Err(Cause::UncommittedChanges);
        }
        let count = |base: &str| -> std::result::Result<u64, Cause> {
            crate::git::validate_ref_argument(base).map_err(|_| Cause::GitError)?;
            git(&["rev-list", "--count", &format!("{base}..HEAD"), "--"])?
                .trim()
                .parse()
                .map_err(|_| Cause::GitError)
        };
        let upstream = git(&[
            "for-each-ref",
            "--format=%(upstream)",
            &format!("refs/heads/{}", w.branch),
        ])?;
        let unpushed = if upstream.trim().is_empty() {
            let base = match self
                .sessions
                .base_commit(&w.id)
                .map_err(|_| Cause::GitError)?
            {
                Some(commit) => commit,
                None => {
                    // Legacy sessions have no creation snapshot. Resolve their base in the main
                    // repository, never here where HEAD..HEAD would hide local commits.
                    crate::git::validate_ref_argument(&w.base_ref).map_err(|_| Cause::GitError)?;
                    run_git(
                        Path::new(&repo.path),
                        &[
                            "rev-parse",
                            "--verify",
                            "--end-of-options",
                            &format!("{}^{{commit}}", w.base_ref),
                        ],
                    )
                    .map_err(|_| Cause::GitError)?
                }
            };
            count(base.trim())?
        } else {
            count(upstream.trim())?
        };
        if unpushed > 0 {
            return Err(Cause::UnpushedCommits);
        }
        if rules.keep_when == KeepWhen::AnyLocalFiles {
            let ignored = git(&IGNORED_STATUS)?;
            let mut walk = Walk::new(self.nested_repo_walk);
            if ignored
                .split('\0')
                .filter_map(|entry| entry.strip_prefix("!! "))
                .any(|entry| keeps_worktree(path, entry, &mut walk))
            {
                return Err(Cause::IgnoredFiles);
            }
        }
        // Seconds since the last activity of the session; only read when a rule needs it.
        let idle = || {
            chrono::DateTime::parse_from_rfc3339(&session.updated_at)
                .map(|at| now.saturating_sub(at.timestamp()))
                .map_err(|_| Cause::GitError)
        };
        let mut reasons = Vec::new();
        if rules.merged && self.merged(session)? {
            reasons.push(Reason::Merged);
        }
        if rules.unchanged && idle()? >= UNCHANGED_AFTER_SECS && count(&repo.default_branch)? == 0 {
            reasons.push(Reason::Unchanged);
        }
        if rules.inactive && idle()? > i64::from(rules.inactive_days) * 86400 {
            reasons.push(Reason::Inactive);
        }
        if reasons.is_empty() {
            Err(Cause::NoRuleMatched)
        } else {
            Ok(reasons)
        }
    }

    fn scan(&self, rules: &CleanupSettings) -> Result<CleanupPreview> {
        rules.validate()?;
        let mut preview = CleanupPreview::default();
        let now = chrono::Utc::now().timestamp();
        for session in self
            .sessions
            .list()?
            .into_iter()
            .filter(|s| s.worktree.is_some())
        {
            match self.classify(&session, rules, now) {
                Ok(reasons) => {
                    let w = session.worktree.as_ref().expect("worktree filtered");
                    preview.remove.push(Candidate {
                        session_id: session.id,
                        worktree_path: w.path.clone(),
                        branch: w.branch.clone(),
                        reasons,
                    });
                }
                Err(cause) => preview.kept.push(Kept {
                    session_id: session.id,
                    cause,
                    title: session.title,
                }),
            }
        }
        Ok(preview)
    }

    fn preview(&self) -> Result<CleanupPreview> {
        let _rules = self
            .settings
            .cleanup_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let rules = self.settings.get()?.cleanup;
        let mut preview = self.scan(&rules)?;
        if rules.enabled() {
            let at = *self.next_run.lock().unwrap_or_else(PoisonError::into_inner);
            preview.next_run_at = chrono::DateTime::from_timestamp(at, 0)
                .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        }
        let mut previous = self.preview.lock().unwrap_or_else(PoisonError::into_inner);
        let mut snapshot = PreviewConfirmation {
            revision: self.settings.cleanup_revision.load(Ordering::SeqCst),
            hash: rules.rules_hash(),
            ids: preview
                .remove
                .iter()
                .map(|c| c.session_id.clone())
                .collect(),
            confirmed: false,
        };
        snapshot.confirmed = previous.as_ref().is_some_and(|p| {
            p.confirmed
                && p.revision == snapshot.revision
                && p.hash == snapshot.hash
                && p.ids == snapshot.ids
        });
        *previous = Some(snapshot);
        Ok(preview)
    }

    fn confirm(&self) -> Result<bool> {
        let _rules = self
            .settings
            .cleanup_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut rules = self.settings.get()?.cleanup;
        let mut preview = self.preview.lock().unwrap_or_else(PoisonError::into_inner);
        let preview = preview
            .as_mut()
            .filter(|p| {
                p.revision == self.settings.cleanup_revision.load(Ordering::SeqCst)
                    && p.hash == rules.rules_hash()
            })
            .ok_or_else(|| {
                CoreError::Invalid("preview cleanup rules again before confirming".into())
            })?;
        if preview.confirmed {
            return Ok(false);
        }
        // Confirmation never adds newly eligible IDs to the reviewed list.
        let current = self.scan(&rules)?;
        rules.confirmed_session_ids = preview
            .ids
            .iter()
            .filter(|id| current.remove.iter().any(|c| &c.session_id == *id))
            .cloned()
            .collect();
        rules.confirmed_rules_hash = Some(preview.hash.clone());
        self.save(rules)?;
        preview.confirmed = true;
        Ok(true)
    }

    /// Every write of the block by the service (receipts, confirmation). Pins of sessions that no longer exist are
    /// dropped here so they cannot fill the 500 cap; they match no session, so a review of these rules still holds.
    fn save(&self, mut rules: CleanupSettings) -> Result<()> {
        if !rules.pinned.is_empty() {
            match self.sessions.list() {
                Ok(sessions) => {
                    let reviewed =
                        rules.confirmed_rules_hash.as_deref() == Some(rules.rules_hash().as_str());
                    let live: HashSet<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
                    rules.pinned.retain(|id| live.contains(id.as_str()));
                    if reviewed {
                        rules.confirmed_rules_hash = Some(rules.rules_hash());
                    }
                }
                // A failed read never unpins anything.
                Err(error) => tracing::warn!(%error, "cannot drop pins of deleted sessions"),
            }
        }
        self.settings.save_cleanup(rules)
    }

    fn run(&self, trigger: Trigger, confirmed_ids: Option<Vec<String>>) -> Result<CleanupRun> {
        let lock = self.settings.cleanup_lock.lock();
        let poisoned = lock.is_err();
        let _rules = lock.unwrap_or_else(PoisonError::into_inner);
        let rules = self.settings.get()?.cleanup;
        let mut receipt = CleanupRun {
            at: crate::ids::now_rfc3339(),
            trigger,
            removed: vec![],
            kept_count: 0,
            errors: vec![],
            freed_bytes: Some(0),
            kept: vec![],
            error: None,
        };
        // Record failures before any removal. Recovering a poisoned guard is only for saving the failure receipt.
        let preview = (|| {
            if poisoned {
                return Err(CoreError::Invalid("cleanup lock poisoned".into()));
            }
            let cwd = std::env::current_dir()?;
            run_git(&cwd, &["--version"])?;
            self.scan(&rules)
        })();
        let preview = match preview {
            Ok(preview) => preview,
            Err(error) => {
                receipt.error = Some(error.to_string());
                return self.record(rules, receipt);
            }
        };
        receipt.kept_count = preview.kept.len() + preview.remove.len();
        receipt.kept = preview.kept.into_iter().take(50).collect();
        let automatic = trigger != Trigger::Manual;
        if automatic && !rules.enabled() {
            return Ok(receipt);
        }
        let ids = if automatic {
            if rules.enabled()
                && rules.confirmed_rules_hash.as_deref() == Some(rules.rules_hash().as_str())
            {
                rules.confirmed_session_ids.clone()
            } else {
                vec![]
            }
        } else {
            confirmed_ids.unwrap_or_default()
        };
        for candidate in preview
            .remove
            .iter()
            .filter(|c| ids.contains(&c.session_id))
        {
            let result = (|| {
                let session = self.sessions.get(&candidate.session_id)?;
                let merged = self.merged(&session).map_err(|cause| {
                    CoreError::Invalid(format!("cleanup protection: {cause:?}"))
                })?;
                let removed = Removed {
                    session_id: candidate.session_id.clone(),
                    branch: candidate.branch.clone(),
                    title: session.title.clone(),
                    reasons: candidate.reasons.clone(),
                    project: self
                        .projects
                        .get(&session.project_id)
                        .map(|p| p.name)
                        .unwrap_or_default(),
                    freed_bytes: worktree_bytes(
                        Path::new(&candidate.worktree_path),
                        self.size_walk,
                    ),
                };
                self.sessions
                    .delete_checked(&candidate.session_id, merged, &|session| {
                        self.classify(session, &rules, chrono::Utc::now().timestamp())
                            .map(|_| ())
                            .map_err(|cause| {
                                CoreError::Invalid(format!("cleanup protection: {cause:?}"))
                            })
                    })?;
                Ok::<_, CoreError>(removed)
            })();
            match result {
                Ok(removed) => {
                    receipt.kept_count -= 1;
                    receipt.freed_bytes = receipt
                        .freed_bytes
                        .zip(removed.freed_bytes)
                        .and_then(|(total, bytes)| total.checked_add(bytes));
                    receipt.removed.push(removed);
                }
                Err(error) => receipt.errors.push(CleanupError {
                    session_id: candidate.session_id.clone(),
                    error: error.to_string(),
                }),
            }
        }
        self.record(rules, receipt)
    }

    fn record(&self, mut rules: CleanupSettings, receipt: CleanupRun) -> Result<CleanupRun> {
        rules.runs.insert(0, receipt.clone());
        rules.runs.truncate(20);
        self.save(rules)?;
        Ok(receipt)
    }
}

enum SchedulerMessage {
    Stop,
    RuleChange,
}

pub(crate) struct Scheduler {
    service: Arc<Service>,
    thread: Mutex<Option<(mpsc::Sender<SchedulerMessage>, JoinHandle<()>)>>,
}

impl Scheduler {
    pub(crate) fn start(
        settings: Arc<SettingsService>,
        projects: Arc<ProjectService>,
        sessions: Arc<SessionService>,
        pty: Arc<PtyManager>,
    ) -> Self {
        let service = Arc::new(Service {
            settings,
            projects,
            sessions,
            pty,
            preview: Mutex::new(None),
            rule_change_pending: AtomicBool::new(false),
            nested_repo_walk: NESTED_REPO_WALK,
            size_walk: NESTED_REPO_WALK,
            next_run: Mutex::new(chrono::Utc::now().timestamp() + 3600),
        });
        let runner = service.clone();
        let (stop, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _ = ready.send(());
            if runner.settings.get().is_ok_and(|s| s.cleanup.enabled()) {
                if let Err(error) = runner.run(Trigger::Startup, None) {
                    tracing::warn!(%error, "startup cleanup failed");
                }
            }
            let mut last_run = Some(chrono::Utc::now().timestamp());
            *runner
                .next_run
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = last_run.unwrap() + 3600;
            let mut poll = Instant::now() + Duration::from_secs(60);
            loop {
                match rx.recv_timeout(poll.saturating_duration_since(Instant::now())) {
                    Ok(SchedulerMessage::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(SchedulerMessage::RuleChange) => {
                        // One queued request may accumulate while this run is executing.
                        runner.rule_change_pending.store(false, Ordering::SeqCst);
                        if let Err(error) = runner.run(Trigger::RuleChange, None) {
                            tracing::warn!(%error, "rule-change cleanup failed");
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                let now = chrono::Utc::now().timestamp();
                if due(now, last_run) {
                    match runner.settings.get() {
                        Ok(settings) if settings.cleanup.enabled() => {
                            if let Err(error) = runner.run(Trigger::Hourly, None) {
                                tracing::warn!(%error, "cleanup failed");
                            }
                            last_run = Some(now);
                        }
                        Err(error) => tracing::warn!(%error, "cannot read cleanup rules"),
                        _ => (),
                    }
                }
                poll = Instant::now() + Duration::from_secs(60);
                let next_poll = chrono::Utc::now().timestamp() + 60;
                let due_at = last_run.unwrap_or(now) + 3600;
                let ticks = (due_at - next_poll).max(0).div_euclid(60)
                    + i64::from((due_at - next_poll).max(0) % 60 != 0);
                *runner
                    .next_run
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = next_poll + ticks * 60;
            }
        });
        let _ = started.recv();
        Self {
            service,
            thread: Mutex::new(Some((stop, handle))),
        }
    }

    pub(crate) fn stop(&self) {
        if let Some((stop, handle)) = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = stop.send(SchedulerMessage::Stop);
            let _ = handle.join();
        }
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::git::run_git;
    use crate::model::{AddProjectInput, CreateSessionInput, Session, SettingsPatch};
    use crate::settings_blocks::{cleanup::KeepWhen, CleanupSettings};
    use crate::testing::TestRepo;

    // S-SE-13: receipts survive deletion of the session and retain the reasons and measured bytes.
    #[test]
    fn wc2_receipt_keeps_removed_metadata_and_bytes() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        assert!(f.core.sessions.get(&s.id).is_err());
        let value = serde_json::to_value(&receipt).unwrap();
        let removed = &value["removed"][0];
        assert_eq!(removed["title"], s.title);
        assert_eq!(
            removed["project"],
            f.core.projects.get(&f.project).unwrap().name
        );
        assert_eq!(removed["reasons"], serde_json::json!(["unchanged"]));
        assert!(
            removed["freed_bytes"]
                .as_u64()
                .is_some_and(|bytes| bytes > 0),
            "{value}"
        );
        assert_eq!(value["freed_bytes"], removed["freed_bytes"]);
        assert_eq!(value["kept"], serde_json::json!([]));
        assert_eq!(value["error"], serde_json::Value::Null);
    }

    // S-SE-13: old on-disk receipts have none of the new fields.
    #[test]
    fn wc2_old_receipt_decodes_with_defaults() {
        let receipt: CleanupRun = serde_json::from_str(
            r#"{
            "at":"2026-11-18T01:00:00Z","trigger":"manual",
            "removed":[{"session_id":"old","branch":"feature/old"}],
            "kept_count":3,"errors":[]
        }"#,
        )
        .unwrap();
        assert_eq!(receipt.removed[0].title, "");
        assert_eq!(receipt.removed[0].project, "");
        assert!(receipt.removed[0].reasons.is_empty());
        assert_eq!(receipt.removed[0].freed_bytes, None);
        assert_eq!(receipt.freed_bytes, None);
        assert!(receipt.kept.is_empty());
        assert_eq!(receipt.error, None);
    }

    // S-SE-13: byte accounting returns unknown on unreadable paths or exhausted budgets.
    #[test]
    fn wc2_bytes_are_bounded_and_exact_for_small_trees() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("nested")).unwrap();
        std::fs::write(dir.path().join("a"), b"abc").unwrap();
        std::fs::write(dir.path().join("nested/b"), b"12345").unwrap();
        let measure = |entries, time| worktree_bytes(dir.path(), WalkLimits { entries, time });
        assert_eq!(measure(10, Duration::from_secs(60)), Some(8));
        assert_eq!(measure(1, Duration::from_secs(60)), None);
        assert_eq!(measure(10, Duration::ZERO), None);
        assert_eq!(
            worktree_bytes(&dir.path().join("missing"), NESTED_REPO_WALK),
            None
        );
    }

    // S-SE-13: junction targets are never counted, including a root that is itself a reparse point.
    #[cfg(windows)]
    #[test]
    fn wc2_bytes_do_not_follow_junctions() {
        let root = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        std::fs::write(source.path().join("external"), b"never count these bytes").unwrap();
        std::fs::write(root.path().join("own"), b"abc").unwrap();
        let link = root.path().join("linked");
        junction(&link, source.path());
        assert_eq!(worktree_bytes(root.path(), NESTED_REPO_WALK), Some(3));
        assert_eq!(worktree_bytes(&link, NESTED_REPO_WALK), None);
        assert!(source.path().join("external").exists());
    }

    // S-SE-13: byte measurement is optional data and may never veto a checked removal.
    #[test]
    fn wc2_unknown_bytes_do_not_block_deletion() {
        let f = Fixture::new();
        let s = f.session();
        let rules = CleanupSettings {
            unchanged: true,
            ..Default::default()
        };
        f.rules(rules);
        let service = Service {
            settings: Arc::clone(&f.core.settings),
            projects: Arc::clone(&f.core.projects),
            sessions: Arc::clone(&f.core.sessions),
            pty: Arc::clone(&f.core.pty),
            preview: Mutex::new(None),
            rule_change_pending: AtomicBool::new(false),
            nested_repo_walk: NESTED_REPO_WALK,
            size_walk: WalkLimits {
                entries: 0,
                time: Duration::ZERO,
            },
            next_run: Mutex::new(0),
        };
        let receipt = service
            .run(Trigger::Manual, Some(vec![s.id.clone()]))
            .unwrap();
        assert_eq!(receipt.removed[0].session_id, s.id);
        assert_eq!(receipt.removed[0].freed_bytes, None);
        assert_eq!(receipt.freed_bytes, None);
        assert!(f.core.sessions.get(&s.id).is_err());
    }

    // S-SE-13: keep a useful, bounded explanation of protected worktrees, not just the number.
    #[test]
    fn wc2_kept_receipt_has_title_and_cause() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            pinned: vec![s.id.clone()],
            ..Default::default()
        });
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        let value = serde_json::to_value(receipt).unwrap();
        assert_eq!(value["kept"][0]["session_id"], s.id);
        assert_eq!(value["kept"][0]["cause"], "pinned");
        assert_eq!(value["kept"][0]["title"], s.title);
    }

    // S-SE-13: receipts list at most 50 kept rows while preserving the full count.
    #[test]
    fn wc2_kept_receipt_is_capped_at_fifty() {
        let f = Fixture::new();
        let s = f.session();
        for n in 0..51 {
            f.core.db.conn().execute(
                "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,pinned) \
                 SELECT ?1,project_id,worktree_id,host_id,?2,creature,agent,mode,state,created_at,updated_at,1 FROM sessions WHERE id=?3",
                rusqlite::params![format!("kept-{n}"), format!("Title {n}"), s.id],
            ).unwrap();
        }
        f.rules(CleanupSettings {
            unchanged: true,
            pinned: vec![s.id],
            ..Default::default()
        });
        let receipt = run(&f.core, Trigger::Manual, Some(vec![])).unwrap();
        assert_eq!(receipt.kept_count, 52);
        assert_eq!(receipt.kept.len(), 50);
        // These fixture sessions share one checkout, so sharing takes precedence over pinning.
        assert!(receipt
            .kept
            .iter()
            .all(|row| row.cause == Cause::SharedWorktree && !row.title.is_empty()));
    }

    // S-SE-13: an aborted scan is a run failure, not a per-session deletion failure.
    #[test]
    fn wc2_scan_failure_is_a_persisted_run_error() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        f.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET state='not-a-state' WHERE id=?1",
                [&s.id],
            )
            .unwrap();
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id])).unwrap();
        assert!(receipt.error.is_some(), "{receipt:?}");
        assert!(receipt.errors.is_empty());
        assert!(receipt.removed.is_empty());
        assert!(Path::new(&s.cwd).exists());
        assert_eq!(f.core.settings.get().unwrap().cleanup.runs[0], receipt);
    }

    // S-SE-13: a poisoned cleanup lock must produce a failed receipt and never continue deleting.
    #[test]
    fn wc2_poisoned_lock_is_a_persisted_run_error() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = f.core.settings.cleanup_lock.lock().unwrap();
            panic!("poison cleanup lock for test");
        }));
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id])).unwrap();
        assert!(
            receipt
                .error
                .as_deref()
                .is_some_and(|error| error.contains("poison")),
            "{receipt:?}"
        );
        assert!(receipt.removed.is_empty());
        assert!(Path::new(&s.cwd).exists());
        assert_eq!(f.core.settings.get().unwrap().cleanup.runs[0], receipt);
    }

    // S-SE-13: the preview exposes the scheduler's due time, only while some automatic rule is on.
    #[test]
    fn wc2_preview_exposes_next_automatic_tick() {
        let f = Fixture::new();
        let off = serde_json::to_value(candidates(&f.core).unwrap()).unwrap();
        assert_eq!(off.get("next_run_at"), Some(&serde_json::Value::Null));
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let before = chrono::Utc::now();
        let on = serde_json::to_value(candidates(&f.core).unwrap()).unwrap();
        let next =
            chrono::DateTime::parse_from_rfc3339(on["next_run_at"].as_str().expect("next tick"))
                .unwrap();
        assert!(next > before);
        assert!(next <= before + chrono::Duration::hours(1));
        assert_eq!(
            serde_json::to_value(candidates(&f.core).unwrap()).unwrap()["next_run_at"],
            on["next_run_at"]
        );
    }

    // S-SE-13: confirming reviewed rules queues an immediate background run with its own trigger.
    #[test]
    fn wc2_confirm_runs_immediately_after_rule_change() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        confirm_rules(&f.core).unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let runs = f.core.settings.get().unwrap().cleanup.runs;
            if let Some(receipt) = runs.first() {
                assert_eq!(
                    serde_json::to_value(receipt).unwrap()["trigger"],
                    "rule_change"
                );
                assert_eq!(receipt.removed[0].session_id, s.id);
                break;
            }
            assert!(Instant::now() < deadline, "no rule-change receipt");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    // S-SE-13: repeated confirmation of the same reviewed snapshot must not evict useful receipts.
    #[test]
    fn wc2_repeated_confirms_record_one_rule_change() {
        let f = Fixture::new();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        for _ in 0..30 {
            confirm_rules(&f.core).unwrap();
        }
        // Refreshing an identical preview must not make the snapshot new again.
        candidates(&f.core).unwrap();
        confirm_rules(&f.core).unwrap();
        // Stop drains the messages already queued; assertions need no timing guesses.
        f.core.cleanup.stop();
        let runs = f.core.settings.get().unwrap().cleanup.runs;
        assert_eq!(runs.len(), 1, "repeated confirms created extra receipts");
        assert_eq!(runs[0].trigger, Trigger::RuleChange);
    }

    // S-SE-13: confirmation returns even if the subsequent removal blocks in the runtime.
    #[test]
    fn wc2_rule_change_removal_is_off_the_callers_thread() {
        struct BlockingStop {
            entered: mpsc::Sender<()>,
            release: Mutex<Option<mpsc::Receiver<()>>>,
        }
        impl crate::sessions::runtime::SessionRuntime for BlockingStop {
            fn start(&self, _: &Session) -> Result<()> {
                Ok(())
            }
            fn is_running(&self, _: &str) -> bool {
                false
            }
            fn stop(&self, _: &str) -> Result<()> {
                if let Some(release) = self.release.lock().unwrap().take() {
                    self.entered.send(()).unwrap();
                    release
                        .recv_timeout(Duration::from_secs(60))
                        .map_err(|_| CoreError::Invalid("test runtime was not released".into()))?;
                }
                Ok(())
            }
        }
        let (entered, entering) = mpsc::channel();
        let (release, releasing) = mpsc::channel();
        let f = Fixture::with_runtime(Arc::new(BlockingStop {
            entered,
            release: Mutex::new(Some(releasing)),
        }));
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        confirm_rules(&f.core).unwrap();
        let blocked = entering.recv_timeout(Duration::from_secs(60)).is_ok();
        let returned_before_removal = f.core.settings.get().unwrap().cleanup.runs.is_empty();
        release.send(()).unwrap();
        f.core.cleanup.stop();
        assert!(blocked && returned_before_removal);
        let receipt = &f.core.settings.get().unwrap().cleanup.runs[0];
        assert_eq!(receipt.trigger, Trigger::RuleChange);
        assert_eq!(receipt.removed[0].session_id, s.id);
    }

    struct Fixture {
        core: Core,
        repo: TestRepo,
        _data: crate::testing::TestDir,
        project: String,
    }
    impl Fixture {
        fn new() -> Self {
            Self::with_runtime(Arc::new(crate::sessions::runtime::NoopRuntime))
        }
        fn with_runtime(runtime: Arc<dyn crate::sessions::runtime::SessionRuntime>) -> Self {
            let repo = TestRepo::new();
            repo.commit_file(".gitignore", ".env\n");
            let data = crate::testing::temp_dir();
            let core = Core::open_with_runtime(data.path(), RecordingSink::new(), runtime).unwrap();
            let project = core
                .projects
                .add(AddProjectInput {
                    path: repo.path.to_string_lossy().into_owned(),
                    mode: crate::model::AddMode::Repo,
                })
                .unwrap()[0]
                .id
                .clone();
            Self {
                core,
                repo,
                _data: data,
                project,
            }
        }
        fn session(&self) -> Session {
            let s = self
                .core
                .sessions
                .create(CreateSessionInput {
                    project_id: self.project.clone(),
                    ..Default::default()
                })
                .unwrap();
            self.core.db.conn().execute(
                "UPDATE sessions SET state='sleeping', updated_at='2000-01-01T00:00:00Z' WHERE id=?1", [&s.id]
            ).unwrap();
            self.core.sessions.get(&s.id).unwrap()
        }
        fn rules(&self, rules: CleanupSettings) {
            self.core
                .settings
                .set(SettingsPatch {
                    cleanup: Some(rules),
                    ..Default::default()
                })
                .unwrap();
        }
    }

    // S-SE-13: HEAD in old/per-session settings must be resolved in the main repo, not the worktree.
    #[test]
    fn r8_cleanup_keeps_unpushed_with_head_base() {
        let f = Fixture::new();
        let s = f
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: f.project.clone(),
                base_ref: Some("HEAD".into()),
                ..Default::default()
            })
            .unwrap();
        f.core
            .db
            .conn()
            .execute("UPDATE sessions SET state='sleeping' WHERE id=?1", [&s.id])
            .unwrap();
        f.core
            .db
            .conn()
            .execute(
                "UPDATE worktrees SET base_commit=NULL WHERE id=?1",
                [&s.worktree.as_ref().unwrap().id],
            )
            .unwrap();
        run_git(
            Path::new(&s.cwd),
            &["commit", "--allow-empty", "-m", "unpushed"],
        )
        .unwrap();
        f.rules(CleanupSettings {
            inactive: true,
            inactive_days: 1,
            ..Default::default()
        });
        f.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET updated_at='2000-01-01T00:00:00Z' WHERE id=?1",
                [&s.id],
            )
            .unwrap();
        let preview = candidates(&f.core).unwrap();
        assert!(
            preview.remove.is_empty(),
            "unpushed work must be kept even though HEAD is the branch tip"
        );
        assert_eq!(preview.kept[0].cause, Cause::UnpushedCommits);
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        assert!(receipt.removed.is_empty());
        assert!(Path::new(&s.cwd).exists());
    }

    // S-SE-13: a moving base branch cannot hide local commits made after session creation.
    #[test]
    fn r8_cleanup_keeps_unpushed_when_base_moves_to_branch_tip() {
        let f = Fixture::new();
        let s = f.session();
        run_git(
            Path::new(&s.cwd),
            &["commit", "--allow-empty", "-m", "unpushed"],
        )
        .unwrap();
        run_git(
            &f.repo.path,
            &["merge", "--ff-only", &s.worktree.as_ref().unwrap().branch],
        )
        .unwrap();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let preview = candidates(&f.core).unwrap();
        assert!(
            preview.remove.is_empty(),
            "moving the base must not hide unpushed commits"
        );
        assert_eq!(preview.kept[0].cause, Cause::UnpushedCommits);
    }

    // S-SE-13: existing runtime seam blocks startup classification without depending on a shell script.
    #[test]
    fn r8_core_open_returns_while_startup_cleanup_is_blocked() {
        struct Blocked {
            entered: mpsc::Sender<()>,
            release: Mutex<Option<mpsc::Receiver<()>>>,
        }
        impl crate::sessions::runtime::SessionRuntime for Blocked {
            fn start(&self, _: &Session) -> Result<()> {
                Ok(())
            }
            fn stop(&self, _: &str) -> Result<()> {
                Ok(())
            }
            fn is_running(&self, _: &str) -> bool {
                if let Some(rx) = self.release.lock().unwrap().take() {
                    self.entered.send(()).unwrap();
                    rx.recv_timeout(Duration::from_secs(15)).unwrap();
                }
                false
            }
        }
        let f = Fixture::new();
        f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        f.core.shutdown();
        let data = f._data.path().to_owned();
        let (entered, entering) = mpsc::channel();
        let (release, releasing) = mpsc::channel();
        let (opened, opening) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let core = Core::open_with_runtime(
                &data,
                RecordingSink::new(),
                Arc::new(Blocked {
                    entered,
                    release: Mutex::new(Some(releasing)),
                }),
            )
            .unwrap();
            opened
                .send(core)
                .unwrap_or_else(|_| panic!("receiver dropped"));
        });
        entering.recv_timeout(Duration::from_secs(10)).unwrap();
        let result = opening.recv_timeout(Duration::from_secs(2));
        release.send(()).unwrap();
        let returned_while_blocked = result.is_ok();
        let core =
            result.unwrap_or_else(|_| opening.recv_timeout(Duration::from_secs(10)).unwrap());
        handle.join().unwrap();
        core.shutdown();
        assert!(
            returned_while_blocked,
            "Core::open waited for startup cleanup"
        );
    }

    // S-SE-13
    #[test]
    fn cleanup_classification_table() {
        let f = Fixture::new();
        let s = f.session();
        let w = s.worktree.as_ref().unwrap();
        for (rules, reason) in [
            (
                CleanupSettings {
                    merged: true,
                    ..Default::default()
                },
                Reason::Merged,
            ),
            (
                CleanupSettings {
                    unchanged: true,
                    ..Default::default()
                },
                Reason::Unchanged,
            ),
            (
                CleanupSettings {
                    inactive: true,
                    ..Default::default()
                },
                Reason::Inactive,
            ),
        ] {
            f.rules(rules);
            let preview = candidates(&f.core).unwrap();
            assert!(!preview.remove.is_empty(), "{preview:?}; worktree={w:?}");
            assert_eq!(preview.remove[0].reasons, vec![reason]);
        }
        f.rules(CleanupSettings {
            inactive: true,
            ..Default::default()
        });
        for (case, cause) in [
            ("pinned", Cause::Pinned),
            ("running", Cause::Running),
            ("dirty", Cause::UncommittedChanges),
            ("ignored", Cause::IgnoredFiles),
            ("unpushed", Cause::UnpushedCommits),
        ] {
            match case {
                "pinned" => {
                    let mut b = f.core.settings.get().unwrap().cleanup;
                    b.pinned.push(s.id.clone());
                    f.rules(b);
                }
                "running" => {
                    f.core
                        .db
                        .conn()
                        .execute(
                            "UPDATE sessions SET state='waiting_input' WHERE id=?1",
                            [&s.id],
                        )
                        .unwrap();
                }
                "dirty" => {
                    std::fs::write(std::path::Path::new(&w.path).join("local.txt"), "keep").unwrap()
                }
                "ignored" => {
                    std::fs::write(std::path::Path::new(&w.path).join(".env"), "secret").unwrap()
                }
                "unpushed" => {
                    run_git(
                        std::path::Path::new(&w.path),
                        &["commit", "--allow-empty", "-m", "local"],
                    )
                    .unwrap();
                }
                _ => unreachable!(),
            }
            let preview = candidates(&f.core).unwrap();
            assert!(preview.remove.is_empty(), "{case}");
            assert_eq!(preview.kept[0].cause, cause, "{case}");
            let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
            assert!(receipt.removed.is_empty(), "{case}");
            assert!(std::path::Path::new(&w.path).exists());
            match case {
                "pinned" => {
                    let mut b = f.core.settings.get().unwrap().cleanup;
                    b.pinned.clear();
                    f.rules(b);
                }
                "running" => {
                    f.core
                        .db
                        .conn()
                        .execute("UPDATE sessions SET state='sleeping' WHERE id=?1", [&s.id])
                        .unwrap();
                }
                "dirty" => {
                    std::fs::remove_file(std::path::Path::new(&w.path).join("local.txt")).unwrap()
                }
                "ignored" => {
                    std::fs::remove_file(std::path::Path::new(&w.path).join(".env")).unwrap()
                }
                _ => (),
            }
        }
        run_git(
            std::path::Path::new(&w.path),
            &["branch", "--set-upstream-to=main"],
        )
        .unwrap();
        assert_eq!(
            candidates(&f.core).unwrap().kept[0].cause,
            Cause::UnpushedCommits
        );
        run_git(&f.repo.path, &["merge", "--ff-only", &w.branch]).unwrap();
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 1);
    }

    // S-SE-13
    #[test]
    fn cleanup_rechecks_confirmed_ids_and_caps_receipts() {
        let f = Fixture::new();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let first = f.session();
        let second = f.session();
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 2);
        std::fs::write(std::path::Path::new(&first.cwd).join("local.txt"), "keep").unwrap();
        let r = run(
            &f.core,
            Trigger::Manual,
            Some(vec![
                first.id.clone(),
                second.id.clone(),
                second.id.clone(),
                "unknown".into(),
            ]),
        )
        .unwrap();
        assert_eq!(r.removed.len(), 1);
        assert_eq!(r.removed[0].session_id, second.id);
        assert_eq!(r.removed[0].branch, second.worktree.unwrap().branch);
        assert_eq!(r.kept_count, 1);
        assert!(f.core.sessions.get(&first.id).is_ok());
        assert!(f.core.sessions.get(&second.id).is_err());
        assert!(
            run_git(&f.repo.path, &["branch", "--list", &r.removed[0].branch])
                .unwrap()
                .trim()
                .is_empty()
        );
        for _ in 0..22 {
            run(&f.core, Trigger::Manual, Some(vec![])).unwrap();
        }
        let runs = f.core.settings.get().unwrap().cleanup.runs;
        assert_eq!(runs.len(), 20);
        assert!(runs.windows(2).all(|w| w[0].at >= w[1].at));
        assert!(runs[0].removed.is_empty());
    }

    // S-SE-13
    #[test]
    fn cleanup_automatic_requires_preview_confirm_and_only_confirmed_ids() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        assert!(run(&f.core, Trigger::Startup, None)
            .unwrap()
            .removed
            .is_empty());
        assert!(confirm_rules(&f.core).is_err());
        candidates(&f.core).unwrap();
        // This test isolates hourly scope; background rule-change execution is covered by wc2_confirm_runs_immediately.
        f.core.cleanup.service.confirm().unwrap();
        let unseen = f.session();
        assert_eq!(
            run(&f.core, Trigger::Hourly, None).unwrap().removed.len(),
            1
        );
        assert!(f.core.sessions.get(&s.id).is_err());
        assert!(f.core.sessions.get(&unseen.id).is_ok());
        let mut b = f.core.settings.get().unwrap().cleanup;
        b.keep_when = KeepWhen::Uncommitted;
        f.rules(b.clone());
        assert!(
            run(&f.core, Trigger::Startup, Some(vec![unseen.id.clone()]))
                .unwrap()
                .removed
                .is_empty()
        );
        assert!(confirm_rules(&f.core).is_err());
        candidates(&f.core).unwrap();
        b.inactive_days += 1;
        f.rules(b.clone());
        b.inactive_days -= 1;
        f.rules(b);
        assert!(
            confirm_rules(&f.core).is_err(),
            "a preview from before a rule change must expire"
        );
        candidates(&f.core).unwrap();
        f.core.cleanup.service.confirm().unwrap();
        assert_eq!(
            run(&f.core, Trigger::Hourly, None).unwrap().removed.len(),
            1
        );
    }

    // S-SE-13
    #[test]
    fn cleanup_due_is_hourly_and_tolerates_clock_rollback() {
        assert!(due(100, None));
        assert!(!due(3699, Some(100)));
        assert!(due(3700, Some(100)));
        assert!(!due(50, Some(100)));
    }

    // S-SE-13
    #[test]
    fn cleanup_excludes_main_and_keeps_unknown_git_and_recent_activity() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            merged: true,
            unchanged: true,
            inactive: true,
            ..Default::default()
        });
        assert_eq!(
            candidates(&f.core).unwrap().remove[0].reasons,
            vec![Reason::Merged, Reason::Unchanged, Reason::Inactive]
        );
        f.core
            .db
            .conn()
            .execute("UPDATE sessions SET pinned=1 WHERE id=?1", [&s.id])
            .unwrap();
        assert_eq!(candidates(&f.core).unwrap().kept[0].cause, Cause::Pinned);
        f.core
            .db
            .conn()
            .execute(
                "UPDATE sessions SET pinned=0, updated_at=?2 WHERE id=?1",
                rusqlite::params![s.id, crate::ids::now_rfc3339()],
            )
            .unwrap();
        f.rules(CleanupSettings {
            inactive: true,
            ..Default::default()
        });
        assert_eq!(
            candidates(&f.core).unwrap().kept[0].cause,
            Cause::NoRuleMatched
        );
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        f.core
            .db
            .conn()
            .execute(
                "UPDATE worktrees SET path=?2 WHERE id=?1",
                rusqlite::params![
                    s.worktree.as_ref().unwrap().id,
                    f.repo.path.to_string_lossy()
                ],
            )
            .unwrap();
        assert_eq!(
            candidates(&f.core).unwrap().kept[0].cause,
            Cause::MainCheckout
        );
        assert!(run(&f.core, Trigger::Manual, Some(vec![s.id.clone()]))
            .unwrap()
            .removed
            .is_empty());
        assert!(f.repo.path.join("README.md").exists());
        f.core
            .db
            .conn()
            .execute(
                "UPDATE worktrees SET path=?2 WHERE id=?1",
                rusqlite::params![
                    s.worktree.as_ref().unwrap().id,
                    f.repo.path.join("missing").to_string_lossy()
                ],
            )
            .unwrap();
        assert_eq!(candidates(&f.core).unwrap().kept[0].cause, Cause::GitError);
        f.core
            .db
            .conn()
            .execute("UPDATE sessions SET worktree_id=NULL WHERE id=?1", [&s.id])
            .unwrap();
        let preview = candidates(&f.core).unwrap();
        assert!(preview.remove.is_empty());
        assert!(preview.kept.is_empty());
        assert!(
            preview.next_run_at.is_some(),
            "the enabled scheduler still has a next tick"
        );
    }

    struct RacingRuntime {
        awake: std::sync::atomic::AtomicBool,
        dirty_on_stop: Mutex<Option<std::path::PathBuf>>,
    }
    impl crate::sessions::runtime::SessionRuntime for RacingRuntime {
        fn start(&self, _: &Session) -> Result<()> {
            Ok(())
        }
        fn stop(&self, _: &str) -> Result<()> {
            if let Some(path) = self.dirty_on_stop.lock().unwrap().take() {
                std::fs::write(path, "keep")?;
            }
            Ok(())
        }
        fn is_running(&self, _: &str) -> bool {
            self.awake.load(Ordering::SeqCst)
        }
    }

    // S-SE-13
    #[test]
    fn cleanup_rechecks_inside_delete_and_records_errors_without_force() {
        let runtime = Arc::new(RacingRuntime {
            awake: false.into(),
            dirty_on_stop: Mutex::new(None),
        });
        let f = Fixture::with_runtime(runtime.clone());
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        runtime.awake.store(true, Ordering::SeqCst);
        assert_eq!(candidates(&f.core).unwrap().kept[0].cause, Cause::Running);
        assert!(run(&f.core, Trigger::Manual, Some(vec![s.id.clone()]))
            .unwrap()
            .removed
            .is_empty());
        runtime.awake.store(false, Ordering::SeqCst);
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 1);
        let local = Path::new(&s.cwd).join("local.txt");
        *runtime.dirty_on_stop.lock().unwrap() = Some(local.clone());
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        assert!(receipt.removed.is_empty());
        assert_eq!(receipt.errors.len(), 1);
        assert_eq!(receipt.errors[0].session_id, s.id);
        assert_eq!(std::fs::read_to_string(local).unwrap(), "keep");
        assert!(f.core.sessions.get(&s.id).is_ok());
        assert_eq!(f.core.settings.get().unwrap().cleanup.runs[0], receipt);
    }

    // S-SE-13
    #[test]
    fn the_cleanup_sweep_keeps_a_shared_worktree() {
        let f = Fixture::new();
        let s = f.session();
        let w = s.worktree.as_ref().unwrap();
        f.rules(CleanupSettings {
            merged: true,
            ..Default::default()
        });
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 1);
        f.core.db.conn().execute(
            "INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
             SELECT 'other',project_id,worktree_id,host_id,'Second','otter','codex','chat','sleeping',created_at,updated_at
             FROM sessions WHERE id=?1",
            [&s.id],
        ).unwrap();
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        assert!(receipt.removed.is_empty());
        assert_eq!(receipt.kept_count, 2);
        assert_eq!(receipt.freed_bytes, Some(0));
        assert!(Path::new(&w.path).is_dir());
        for id in [&s.id, "other"] {
            assert_eq!(f.core.sessions.get(id).unwrap().worktree.as_ref(), Some(w));
        }
    }

    #[test]
    fn the_cleanup_preview_skips_a_shared_worktree_under_the_inactive_rule() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            merged: false,
            unchanged: false,
            inactive: true,
            inactive_days: 1,
            ..Default::default()
        });
        let preview = candidates(&f.core).unwrap();
        assert_eq!(preview.remove[0].reasons, [Reason::Inactive]);

        let joining = f
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: f.project.clone(),
                worktree_id: Some(s.worktree.unwrap().id),
                ..Default::default()
            })
            .unwrap();
        f.core.db.conn().execute(
            "UPDATE sessions SET state='sleeping', updated_at='2000-01-01T00:00:00Z' WHERE id=?1",
            [&joining.id],
        ).unwrap();

        let preview = candidates(&f.core).unwrap();
        assert!(preview.remove.is_empty(), "{:?}", preview.remove);
        assert_eq!(preview.kept.len(), 2);
        assert!(preview
            .kept
            .iter()
            .all(|kept| kept.cause == Cause::SharedWorktree));
    }

    #[test]
    fn cleanup_confirmation_persists_and_startup_removes_only_reviewed_worktrees() {
        let f = Fixture::new();
        let reviewed = f.session();
        f.rules(CleanupSettings {
            merged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        // Persist only: reopening below must be what starts this test's Startup run.
        f.core.cleanup.service.confirm().unwrap();
        let unseen = f.session();
        // Replaying an old settings payload cannot erase confirmation or inject IDs.
        let mut payload = f.core.settings.get().unwrap().cleanup;
        payload.confirmed_session_ids.push(unseen.id.clone());
        f.rules(payload);
        let Fixture {
            core,
            repo,
            _data: data,
            ..
        } = f;
        drop(core);
        let core = Core::open_with_runtime(
            data.path(),
            RecordingSink::new(),
            Arc::new(crate::sessions::runtime::NoopRuntime),
        )
        .unwrap();
        // S-SE-13: opening only waits for the scheduler, not the startup cleanup run.
        // For these two sessions that run is 43 `git` processes one after the other (20 for the scan, 1 merged check,
        // 20 for the two re-checks under the delete lock, 2 for the removal) and nothing else. It took 2.4 s on a quiet
        // machine and up to 39.4 s on a busy one (10 runs on 2026-11-19), because one `git` start costs 55 ms on the
        // first and up to 2.4 s on the second. The limit is 3x the worst run; it is there for a run that never ends.
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        while core.settings.get().unwrap().cleanup.runs.is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "startup cleanup did not finish"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(core.sessions.get(&reviewed.id).is_err());
        assert!(core.sessions.get(&unseen.id).is_ok());
        assert_eq!(
            core.settings.get().unwrap().cleanup.runs[0].trigger,
            Trigger::Startup
        );
        let branches = run_git(
            &repo.path,
            &["branch", "--list", &reviewed.worktree.unwrap().branch],
        )
        .unwrap();
        assert!(
            branches.trim().is_empty(),
            "merged branch should be deleted"
        );
        core.shutdown();
        core.shutdown();
    }

    // S-SE-13
    #[cfg(windows)]
    #[test]
    fn cleanup_keeps_a_sleeping_chat_with_a_live_terminal_tab() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let key = crate::sessions::terminal::terminal_key(&s);
        f.core
            .pty
            .open(
                &key,
                crate::pty::PtySpec {
                    program: "C:\\Windows\\System32\\cmd.exe".into(),
                    args: vec!["/D".into(), "/Q".into()],
                    cwd: s.cwd.clone().into(),
                    env: vec![],
                    cols: 80,
                    rows: 24,
                },
                crate::pty::PtyHooks::none(),
            )
            .unwrap();
        let preview = candidates(&f.core).unwrap();
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        let still_alive = f.core.pty.is_alive(&key);
        f.core.pty.kill_all();
        assert!(
            preview.remove.is_empty(),
            "live terminal tab must protect its worktree"
        );
        assert_eq!(preview.kept[0].cause, Cause::Running);
        assert!(receipt.removed.is_empty());
        assert!(still_alive);
        assert!(f.core.sessions.get(&s.id).is_ok());
    }

    // S-SE-13: "node_modules and build output don't count" (workspace-cleanup.11).
    #[test]
    fn cleanup_regenerable_ignored_folders_do_not_keep_a_worktree_but_a_local_file_does() {
        let f = Fixture::new();
        // A user's own `status.showUntrackedFiles=no` makes git refuse `--ignored=matching` unless the flag is explicit.
        run_git(&f.repo.path, &["config", "status.showUntrackedFiles", "no"]).unwrap();
        f.repo
            .commit_file(".gitignore", ".env\nnode_modules/\ntarget/\n*.pyc\n");
        let s = f.session();
        let root = Path::new(&s.cwd);
        for file in [
            "node_modules/x",
            "target/debug/y",
            "packages/web/node_modules/z",
            "src/__pycache__/a.pyc",
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "regenerable").unwrap();
        }
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        // Git's own answer: an ignored folder is one entry, not one entry per file inside it.
        let raw = run_git(root, &IGNORED_STATUS).unwrap();
        assert_eq!(
            raw.split('\0')
                .filter(|e| !e.is_empty())
                .collect::<Vec<_>>(),
            [
                "!! node_modules/",
                "!! packages/web/node_modules/",
                "!! src/__pycache__/a.pyc",
                "!! target/"
            ]
        );
        let preview = candidates(&f.core).unwrap();
        assert_eq!(
            preview.remove.len(),
            1,
            "build output must not keep the worktree: {preview:?}"
        );
        std::fs::write(root.join(".env"), "secret").unwrap();
        let preview = candidates(&f.core).unwrap();
        assert!(preview.remove.is_empty(), "{preview:?}");
        assert_eq!(preview.kept[0].cause, Cause::IgnoredFiles);
    }

    // S-SE-13
    #[test]
    fn cleanup_regenerable_means_a_folder_at_any_depth_never_a_file_with_that_name() {
        for path in [
            "node_modules/",
            "target/debug/y",
            "packages/web/node_modules/",
            "src/__pycache__/a.pyc",
            ".venv/lib/x",
            "a/b/coverage/lcov.info",
            ".next/",
        ] {
            assert!(is_regenerable(path), "{path}");
        }
        for path in [
            ".env",
            "config/.env",
            "build",
            "src/out",
            "secrets/",
            "docs/build.md",
            "node_modules.bak",
            "my-target/x",
        ] {
            assert!(!is_regenerable(path), "{path}");
        }
    }

    /// Creates `file` (and the folders above it) under `root`.
    fn put(root: &Path, file: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    /// Git's own list of the ignored entries (`!! path`) of a worktree.
    fn ignored_entries(root: &Path) -> Vec<String> {
        run_git(root, &IGNORED_STATUS)
            .unwrap()
            .split('\0')
            .filter(|entry| !entry.is_empty())
            .map(String::from)
            .collect()
    }

    /// A project of the user's own: a commit nobody pushed, a changed file and an untracked one.
    fn own_repository(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        for args in [
            ["init", "-b", "main"],
            ["config", "user.name", "Test User"],
            ["config", "user.email", "test@example.com"],
            ["config", "commit.gpgsign", "false"],
        ] {
            run_git(dir, &args).unwrap();
        }
        std::fs::write(dir.join("work.rs"), "fn main() {}\n").unwrap();
        run_git(dir, &["add", "work.rs"]).unwrap();
        run_git(dir, &["commit", "-m", "work nobody pushed"]).unwrap();
        std::fs::write(dir.join("work.rs"), "fn main() { todo!() }\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "scratch\n").unwrap();
    }

    /// A directory junction, the kind of link `linked_paths` makes inside a worktree.
    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) {
        use std::os::windows::process::CommandExt;
        let backslashes = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let mut command = crate::proc::cmd("cmd.exe");
        command.args(["/D", "/C"]).raw_arg(format!(
            "mklink /J \"{}\" \"{}\"",
            backslashes(link),
            backslashes(target)
        ));
        let made = crate::proc::run_capture(command, Duration::from_secs(30)).unwrap();
        assert!(made.success, "{}", made.stderr);
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    }

    // S-SE-13: an ignored folder hides a repository inside it from `git status`; removing the worktree would delete it.
    #[test]
    fn cleanup_a_repository_inside_a_regenerable_folder_keeps_the_worktree() {
        let f = Fixture::new();
        f.repo
            .commit_file(".gitignore", ".env\nnode_modules/\ntarget/\n");
        let s = f.session();
        let root = Path::new(&s.cwd);
        put(root, "target/debug/out.o");
        f.rules(CleanupSettings {
            unchanged: true,
            keep_when: KeepWhen::AnyLocalFiles,
            ..Default::default()
        });
        let preview = candidates(&f.core).unwrap();
        assert_eq!(
            preview.remove.len(),
            1,
            "build output alone is no reason to keep: {preview:?}"
        );
        own_repository(&root.join("target").join("local-project"));
        // Git itself sees nothing: no change, and the whole folder is one ignored entry.
        assert_eq!(
            run_git(
                root,
                &["status", "--porcelain", "-z", "--untracked-files=all"]
            )
            .unwrap(),
            ""
        );
        assert_eq!(ignored_entries(root), ["!! target/"]);
        let preview = candidates(&f.core).unwrap();
        assert!(preview.remove.is_empty(), "{preview:?}");
        assert_eq!(preview.kept[0].cause, Cause::IgnoredFiles);
    }

    // S-SE-13: a repository is a `.git` folder or `.git` file at any depth; `.gitignore` and friends are not one.
    #[test]
    fn cleanup_repository_search_finds_a_git_entry_at_any_depth_and_nothing_else() {
        let temp = crate::testing::temp_dir();
        let search = |folder: &Path| Walk::new(NESTED_REPO_WALK).may_hold_repository(folder);
        let plain = temp.path().join("plain");
        for file in [
            ".gitignore",
            ".github/workflows/ci.yml",
            ".gitattributes",
            "pkg/.gitmodules",
            "deps/deeper/.gitkeep",
            "git",
            "build/debug/out.o",
        ] {
            put(&plain, file);
        }
        assert!(!search(&plain), "names that only start like a repository");
        let empty = temp.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(!search(&empty));
        let folder = temp.path().join("folder");
        std::fs::create_dir_all(folder.join("a/b/c/.git")).unwrap();
        assert!(search(&folder), "a .git folder three levels down");
        let file = temp.path().join("file");
        put(&file.join("a/b"), ".git");
        assert!(search(&file), "a worktree or submodule link is a .git file");
        let upper = temp.path().join("upper");
        std::fs::create_dir_all(upper.join("x/.GIT")).unwrap();
        assert!(search(&upper), "NTFS ignores the case of the name");
        assert!(
            search(&temp.path().join("missing")),
            "a folder it cannot read is a maybe"
        );
    }

    // S-SE-13: out of entries or out of time the search does not know, and not knowing keeps the worktree.
    #[test]
    fn cleanup_repository_search_out_of_allowance_answers_maybe() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path();
        // Five entries: a, b, sub, sub/c, sub/d.
        for file in ["a", "b", "sub/c", "sub/d"] {
            put(folder, file);
        }
        let search =
            |entries, time| Walk::new(WalkLimits { entries, time }).may_hold_repository(folder);
        let plenty = Duration::from_secs(60);
        assert!(
            !search(5, plenty),
            "as many entries as allowed is an answer"
        );
        assert!(search(4, plenty), "one more than allowed is a maybe");
        assert!(search(5, Duration::ZERO), "no time is a maybe");
        // One worktree check shares one allowance between all its folders.
        let mut walk = Walk::new(WalkLimits {
            entries: 7,
            time: plenty,
        });
        assert!(!walk.may_hold_repository(folder), "5 of 7 entries");
        assert!(
            walk.may_hold_repository(folder),
            "the second folder runs out"
        );
    }

    // S-SE-13: the allowance is checked before every folder is read, so an empty folder, or a queue of empty folders,
    // is not answered "no repository" once time or entries are gone.
    #[test]
    fn cleanup_repository_search_checks_the_allowance_before_reading_a_folder() {
        let temp = tempfile::tempdir().unwrap();
        let search = |folder: &Path, entries, time| {
            Walk::new(WalkLimits { entries, time }).may_hold_repository(folder)
        };
        let plenty = Duration::from_secs(60);
        let empty = temp.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        // Three empty folders: seeing them uses up an allowance of three, and reading them still has to be paid for.
        let queue = temp.path().join("queue");
        for name in ["a", "b", "c"] {
            std::fs::create_dir_all(queue.join(name)).unwrap();
        }
        let cases = [
            ("empty, allowance left", search(&empty, 10, plenty), false),
            ("empty, no time", search(&empty, 10, Duration::ZERO), true),
            ("empty, no entries", search(&empty, 0, plenty), true),
            ("queue, allowance gone", search(&queue, 3, plenty), true),
            (
                "queue, one entry to spare",
                search(&queue, 4, plenty),
                false,
            ),
        ];
        let wrong: Vec<_> = cases
            .iter()
            .filter(|(_, got, want)| got != want)
            .map(|(name, ..)| *name)
            .collect();
        assert!(wrong.is_empty(), "wrong answers: {wrong:?}");
    }

    // S-SE-13: classify uses the allowance: a regenerable folder it cannot finish reading keeps the worktree.
    #[test]
    fn cleanup_regenerable_folder_bigger_than_the_search_allowance_keeps_the_worktree() {
        let f = Fixture::new();
        f.repo.commit_file(".gitignore", ".env\ntarget/\n");
        let s = f.session();
        // Three entries: a.o, debug, debug/b.o.
        for file in ["target/a.o", "target/debug/b.o"] {
            put(Path::new(&s.cwd), file);
        }
        let rules = CleanupSettings {
            unchanged: true,
            keep_when: KeepWhen::AnyLocalFiles,
            ..Default::default()
        };
        f.rules(rules.clone());
        let service = |entries| Service {
            settings: Arc::clone(&f.core.settings),
            // Not `.clone()`: ProjectService has a method of that name.
            projects: Arc::clone(&f.core.projects),
            sessions: Arc::clone(&f.core.sessions),
            pty: Arc::clone(&f.core.pty),
            preview: Mutex::new(None),
            rule_change_pending: AtomicBool::new(false),
            nested_repo_walk: WalkLimits {
                entries,
                time: Duration::from_secs(60),
            },
            size_walk: NESTED_REPO_WALK,
            next_run: Mutex::new(chrono::Utc::now().timestamp() + 3600),
        };
        let roomy = service(3).scan(&rules).unwrap();
        assert_eq!(roomy.remove.len(), 1, "{roomy:?}");
        let tight = service(2).scan(&rules).unwrap();
        assert!(tight.remove.is_empty(), "{tight:?}");
        assert_eq!(tight.kept[0].cause, Cause::IgnoredFiles);
    }

    /// The source repo's dependencies, one package with a repository of its own: what a `linked_paths` junction of a
    /// worktree points at.
    #[cfg(windows)]
    fn source_dependencies() -> crate::testing::TestDir {
        let source = crate::testing::temp_dir();
        std::fs::create_dir_all(source.path().join("pkg/.git")).unwrap();
        put(source.path(), "pkg/index.js");
        source
    }

    // S-SE-13: a link inside a regenerable folder is never followed: its target is not part of the worktree, and
    // removal only unlinks it.
    #[cfg(windows)]
    #[test]
    fn cleanup_does_not_follow_a_link_inside_a_regenerable_folder() {
        let source = source_dependencies();
        let f = Fixture::new();
        f.repo.commit_file(".gitignore", ".env\nnode_modules/\n");
        let s = f.session();
        let root = Path::new(&s.cwd);
        f.rules(CleanupSettings {
            unchanged: true,
            keep_when: KeepWhen::AnyLocalFiles,
            ..Default::default()
        });
        put(root, "node_modules/own.js");
        junction(&root.join("node_modules").join("linked"), source.path());
        assert_eq!(ignored_entries(root), ["!! node_modules/"]);
        let preview = candidates(&f.core).unwrap();
        assert_eq!(preview.remove.len(), 1, "followed the link: {preview:?}");
    }

    // S-SE-13: the same when the regenerable folder itself is the link (`linked_paths: ["node_modules"]`).
    #[cfg(windows)]
    #[test]
    fn cleanup_does_not_follow_a_regenerable_folder_that_is_a_link() {
        let source = source_dependencies();
        let f = Fixture::new();
        f.repo.commit_file(".gitignore", ".env\nnode_modules/\n");
        let s = f.session();
        let root = Path::new(&s.cwd);
        f.rules(CleanupSettings {
            unchanged: true,
            keep_when: KeepWhen::AnyLocalFiles,
            ..Default::default()
        });
        junction(&root.join("node_modules"), source.path());
        assert_eq!(ignored_entries(root), ["!! node_modules/"]);
        let preview = candidates(&f.core).unwrap();
        assert_eq!(preview.remove.len(), 1, "followed the link: {preview:?}");
    }

    // S-SE-13: the spec's hidden `unchanged.afterDays` is 1 (workspace-cleanup.6).
    #[test]
    fn cleanup_unchanged_needs_a_day_without_activity() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        let idle_for = |hours: i64| {
            let at = chrono::Utc::now() - chrono::Duration::hours(hours);
            f.core
                .db
                .conn()
                .execute(
                    "UPDATE sessions SET updated_at=?2 WHERE id=?1",
                    rusqlite::params![s.id, at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)],
                )
                .unwrap();
        };
        idle_for(23);
        let preview = candidates(&f.core).unwrap();
        assert!(preview.remove.is_empty(), "23 h is too young: {preview:?}");
        assert_eq!(preview.kept[0].cause, Cause::NoRuleMatched);
        idle_for(24);
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 1, "24 h counts");
        idle_for(25);
        assert_eq!(
            candidates(&f.core).unwrap().remove[0].reasons,
            vec![Reason::Unchanged]
        );
    }

    /// A worktree the user reviewed and confirmed under merged + inactive (`session()` ages it to 2000).
    fn confirmed_session(f: &Fixture) -> Session {
        let s = f.session();
        f.rules(CleanupSettings {
            merged: true,
            inactive: true,
            ..Default::default()
        });
        assert_eq!(
            candidates(&f.core).unwrap().remove[0].reasons,
            vec![Reason::Merged, Reason::Inactive]
        );
        // Rule narrowing is tested independently of the background run after public confirmation.
        f.core.cleanup.service.confirm().unwrap();
        s
    }

    // S-SE-13: turning a rule off never asks again (workspace-cleanup.14).
    #[test]
    fn cleanup_turning_a_rule_off_keeps_the_review() {
        let f = Fixture::new();
        let s = confirmed_session(&f);
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.merged = false;
        f.rules(rules);
        let receipt = run(&f.core, Trigger::Hourly, None).unwrap();
        assert_eq!(
            receipt.removed.len(),
            1,
            "the reviewed inactive worktree must go without a second review: {receipt:?}"
        );
        assert!(f.core.sessions.get(&s.id).is_err());
        let stored = f.core.settings.get().unwrap().cleanup;
        assert_eq!(stored.confirmed_rules_hash, Some(stored.rules_hash()));
    }

    // S-SE-13: a rule that can match more worktrees needs a new review.
    #[test]
    fn cleanup_turning_a_rule_on_clears_the_review() {
        let f = Fixture::new();
        let s = confirmed_session(&f);
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.unchanged = true;
        f.rules(rules);
        let stored = f.core.settings.get().unwrap().cleanup;
        assert_eq!(stored.confirmed_rules_hash, None);
        assert!(stored.confirmed_session_ids.is_empty());
        let receipt = run(&f.core, Trigger::Hourly, None).unwrap();
        assert!(receipt.removed.is_empty(), "{receipt:?}");
        assert!(f.core.sessions.get(&s.id).is_ok());
    }

    // S-SE-13 (M20-T18): the master switch gates every automatic run and keeps the saved rules and the review.
    #[test]
    fn automatic_run_is_inert_while_the_master_switch_is_off() {
        let f = Fixture::new();
        let s = confirmed_session(&f);
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.enabled = Some(false);
        f.rules(rules.clone());
        let stored = f.core.settings.get().unwrap().cleanup;
        assert!(stored.merged && stored.inactive, "the saved rules stay");
        assert_eq!(
            stored.confirmed_rules_hash,
            Some(stored.rules_hash()),
            "the switch is not a rule: the review stays valid"
        );
        for trigger in [Trigger::Startup, Trigger::Hourly, Trigger::RuleChange] {
            let label = format!("{trigger:?}");
            let receipt = run(&f.core, trigger, None).unwrap();
            assert!(receipt.removed.is_empty(), "{label}: {receipt:?}");
        }
        assert!(
            f.core.sessions.get(&s.id).is_ok(),
            "a paused cleanup removes nothing"
        );
        let paused = serde_json::to_value(candidates(&f.core).unwrap()).unwrap();
        assert_eq!(
            paused["next_run_at"],
            serde_json::Value::Null,
            "no schedule while paused"
        );
        // On again: the review is still valid, so the reviewed worktree goes on the next hourly run.
        rules.enabled = Some(true);
        f.rules(rules);
        let on = serde_json::to_value(candidates(&f.core).unwrap()).unwrap();
        assert!(on["next_run_at"].is_string(), "{on}");
        assert_eq!(
            run(&f.core, Trigger::Hourly, None).unwrap().removed.len(),
            1
        );
        assert!(f.core.sessions.get(&s.id).is_err());
    }

    // S-SE-13 (M20-T18): the user can still review and clean up by hand while the switch is off.
    #[test]
    fn manual_cleanup_still_works_while_the_master_switch_is_off() {
        let f = Fixture::new();
        let s = confirmed_session(&f);
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.enabled = Some(false);
        f.rules(rules);
        assert_eq!(candidates(&f.core).unwrap().remove.len(), 1);
        let receipt = run(&f.core, Trigger::Manual, Some(vec![s.id.clone()])).unwrap();
        assert_eq!(receipt.removed.len(), 1, "{receipt:?}");
        assert!(f.core.sessions.get(&s.id).is_err());
    }

    // S-SE-13: pins of deleted sessions must not fill the 500 cap (workspace-cleanup.14 nit W9).
    #[test]
    fn cleanup_receipt_save_drops_pins_of_deleted_sessions_so_the_cap_never_blocks_a_write() {
        let f = Fixture::new();
        let pinned = f.session();
        let other = f.session();
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.pinned = (0..499).map(|n| format!("deleted-{n}")).collect();
        rules.pinned.push(pinned.id.clone());
        f.rules(rules);
        let mut more = f.core.settings.get().unwrap().cleanup;
        more.pinned.push(other.id.clone());
        assert!(
            f.core
                .settings
                .set(SettingsPatch {
                    cleanup: Some(more),
                    ..Default::default()
                })
                .is_err(),
            "501 pins are over the cap"
        );
        // A receipt is a write by the service: it drops the pins of sessions that no longer exist.
        run(&f.core, Trigger::Manual, Some(vec![])).unwrap();
        let left = f.core.settings.get().unwrap().cleanup.pinned;
        assert!(
            left == [pinned.id.clone()],
            "{} pins left after the receipt save",
            left.len()
        );
        let mut next = f.core.settings.get().unwrap().cleanup;
        next.merged = true;
        next.pinned.push(other.id.clone());
        f.rules(next);
        assert_eq!(
            f.core.settings.get().unwrap().cleanup.pinned,
            [pinned.id.clone(), other.id.clone()]
        );
    }

    // S-SE-13: confirming prunes too, and dropping ids that match no session is not a rule change.
    #[test]
    fn cleanup_confirm_drops_dead_pins_and_keeps_the_review_valid() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            pinned: vec!["deleted".into()],
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        f.core.cleanup.service.confirm().unwrap();
        let stored = f.core.settings.get().unwrap().cleanup;
        assert!(stored.pinned.is_empty(), "{:?}", stored.pinned);
        assert_eq!(stored.confirmed_rules_hash, Some(stored.rules_hash()));
        assert_eq!(stored.confirmed_session_ids, vec![s.id.clone()]);
        assert_eq!(
            run(&f.core, Trigger::Hourly, None).unwrap().removed.len(),
            1
        );
    }

    // S-SE-13: an hourly run that prunes keeps the review it runs under.
    #[test]
    fn cleanup_run_drops_dead_pins_without_expiring_the_review() {
        let f = Fixture::new();
        let s = f.session();
        f.rules(CleanupSettings {
            unchanged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        f.core.cleanup.service.confirm().unwrap();
        let mut rules = f.core.settings.get().unwrap().cleanup;
        rules.pinned.push("deleted".into());
        f.rules(rules);
        let receipt = run(&f.core, Trigger::Hourly, None).unwrap();
        assert_eq!(receipt.removed.len(), 1, "{receipt:?}");
        assert!(f.core.sessions.get(&s.id).is_err());
        let stored = f.core.settings.get().unwrap().cleanup;
        assert!(stored.pinned.is_empty(), "{:?}", stored.pinned);
        assert_eq!(stored.confirmed_rules_hash, Some(stored.rules_hash()));
    }
}
