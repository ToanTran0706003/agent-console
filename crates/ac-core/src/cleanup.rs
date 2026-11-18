//! Worktree cleanup (S-SE-13). All removals go through SessionService, never force Git.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use std::path::Path;
use std::sync::{atomic::Ordering, mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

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
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CleanupPreview {
    pub remove: Vec<Candidate>,
    pub kept: Vec<Kept>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Trigger {
    Manual,
    Startup,
    Hourly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Removed {
    pub session_id: String,
    pub branch: String,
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
    core.cleanup.service.confirm()
}

/// Unix seconds; a backward clock adjustment never makes a run due early.
pub fn due(now: i64, last_run: Option<i64>) -> bool {
    last_run.is_none_or(|last| now.saturating_sub(last) >= 3600)
}

struct PreviewConfirmation {
    revision: u64,
    hash: String,
    ids: Vec<String>,
}

struct Service {
    settings: Arc<SettingsService>,
    projects: Arc<ProjectService>,
    sessions: Arc<SessionService>,
    pty: Arc<PtyManager>,
    preview: Mutex<Option<PreviewConfirmation>>,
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
            let ignored = git(&[
                "status",
                "--ignored",
                "--porcelain",
                "-z",
                "--untracked-files=all",
            ])?;
            if ignored.split('\0').any(|entry| entry.starts_with("!! ")) {
                return Err(Cause::IgnoredFiles);
            }
        }
        let mut reasons = Vec::new();
        if rules.merged && self.merged(session)? {
            reasons.push(Reason::Merged);
        }
        if rules.unchanged && count(&repo.default_branch)? == 0 {
            reasons.push(Reason::Unchanged);
        }
        if rules.inactive {
            let activity = chrono::DateTime::parse_from_rfc3339(&session.updated_at)
                .map_err(|_| Cause::GitError)?
                .timestamp();
            if now.saturating_sub(activity) > i64::from(rules.inactive_days) * 86400 {
                reasons.push(Reason::Inactive);
            }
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
        let preview = self.scan(&rules)?;
        *self.preview.lock().unwrap_or_else(PoisonError::into_inner) = Some(PreviewConfirmation {
            revision: self.settings.cleanup_revision.load(Ordering::SeqCst),
            hash: rules.rules_hash(),
            ids: preview
                .remove
                .iter()
                .map(|c| c.session_id.clone())
                .collect(),
        });
        Ok(preview)
    }

    fn confirm(&self) -> Result<()> {
        let _rules = self
            .settings
            .cleanup_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut rules = self.settings.get()?.cleanup;
        let preview = self.preview.lock().unwrap_or_else(PoisonError::into_inner);
        let preview = preview
            .as_ref()
            .filter(|p| {
                p.revision == self.settings.cleanup_revision.load(Ordering::SeqCst)
                    && p.hash == rules.rules_hash()
            })
            .ok_or_else(|| {
                CoreError::Invalid("preview cleanup rules again before confirming".into())
            })?;
        // Confirmation never adds newly eligible IDs to the reviewed list.
        let current = self.scan(&rules)?;
        rules.confirmed_session_ids = preview
            .ids
            .iter()
            .filter(|id| current.remove.iter().any(|c| &c.session_id == *id))
            .cloned()
            .collect();
        rules.confirmed_rules_hash = Some(preview.hash.clone());
        self.settings.save_cleanup(rules)
    }

    fn run(&self, trigger: Trigger, confirmed_ids: Option<Vec<String>>) -> Result<CleanupRun> {
        let _rules = self
            .settings
            .cleanup_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut rules = self.settings.get()?.cleanup;
        let preview = self.scan(&rules)?;
        let mut receipt = CleanupRun {
            at: crate::ids::now_rfc3339(),
            trigger,
            removed: vec![],
            kept_count: preview.kept.len() + preview.remove.len(),
            errors: vec![],
        };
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
                self.sessions
                    .delete_checked(&candidate.session_id, merged, &|session| {
                        self.classify(session, &rules, chrono::Utc::now().timestamp())
                            .map(|_| ())
                            .map_err(|cause| {
                                CoreError::Invalid(format!("cleanup protection: {cause:?}"))
                            })
                    })
            })();
            match result {
                Ok(_) => {
                    receipt.kept_count -= 1;
                    receipt.removed.push(Removed {
                        session_id: candidate.session_id.clone(),
                        branch: candidate.branch.clone(),
                    });
                }
                Err(error) => receipt.errors.push(CleanupError {
                    session_id: candidate.session_id.clone(),
                    error: error.to_string(),
                }),
            }
        }
        rules.runs.insert(0, receipt.clone());
        rules.runs.truncate(20);
        self.settings.save_cleanup(rules)?;
        Ok(receipt)
    }
}

pub(crate) struct Scheduler {
    service: Arc<Service>,
    thread: Mutex<Option<(mpsc::Sender<()>, JoinHandle<()>)>>,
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
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_secs(60))
            {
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
            let _ = stop.send(());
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

    struct Fixture {
        core: Core,
        repo: TestRepo,
        _data: tempfile::TempDir,
        project: String,
    }
    impl Fixture {
        fn new() -> Self {
            Self::with_runtime(Arc::new(crate::sessions::runtime::NoopRuntime))
        }
        fn with_runtime(runtime: Arc<dyn crate::sessions::runtime::SessionRuntime>) -> Self {
            let repo = TestRepo::new();
            repo.commit_file(".gitignore", ".env\n");
            let data = tempfile::tempdir().unwrap();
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
        assert_eq!(
            r.removed,
            vec![Removed {
                session_id: second.id.clone(),
                branch: second.worktree.unwrap().branch
            }]
        );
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
        confirm_rules(&f.core).unwrap();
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
        confirm_rules(&f.core).unwrap();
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
        assert_eq!(candidates(&f.core).unwrap(), CleanupPreview::default());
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
    fn cleanup_confirmation_persists_and_startup_removes_only_reviewed_worktrees() {
        let f = Fixture::new();
        let reviewed = f.session();
        f.rules(CleanupSettings {
            merged: true,
            ..Default::default()
        });
        candidates(&f.core).unwrap();
        confirm_rules(&f.core).unwrap();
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
}
