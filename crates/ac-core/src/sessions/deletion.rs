use super::*;
use rusqlite::{params, OptionalExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeleteStage {
    Checked,
    Stopped,
    FilesRemoved,
    RowsRemoved,
}

enum DeleteMode<'a> {
    Request,
    Replay,
    WaiveArchive { job_id: &'a str, attempt: u32 },
}

struct DeletionJob {
    id: String,
    session_id: String,
    delete_branch: bool,
    stage: DeleteStage,
    worktree_path: PathBuf,
    error: Option<String>,
    archive_attempt: u32,
    archive_error: Option<String>,
    waived_attempt: Option<u32>,
    cleanup_attempt: Option<worktree::CleanupAttempt>,
}

impl DeletionJob {
    fn archive_block(&self) -> Option<ArchiveError> {
        self.archive_error
            .as_deref()
            .filter(|_| self.waived_attempt != Some(self.archive_attempt))
            .map(|error| serde_json::from_str(error).unwrap_or(ArchiveError::Interrupted))
    }
}

struct Target {
    identity: String,
    // None keeps the folder (shared, broken or absent from the session). Empty means already gone.
    registration: Option<String>,
}

fn changed() -> CoreError {
    CoreError::coded(
        ErrorCode::SessionChangedDuringDeletion,
        "session changed during deletion; preview again",
    )
}

fn cleanup_pending(path: &Path) -> CoreError {
    CoreError::coded(
        ErrorCode::WorktreeCleanupPending,
        path.display().to_string(),
    )
}

impl SessionService {
    pub(super) fn deletion_pending(&self, id: &str) -> Result<bool> {
        Ok(self.db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM deletion_journal WHERE session_id=?1 AND stage!='RowsRemoved')",
            [id],
            |r| r.get(0),
        )?)
    }

    fn load_deletion(&self, id: &str) -> Result<Option<(DeletionJob, Target)>> {
        Ok(self
            .db
            .conn()
            .query_row(
                "SELECT id,delete_branch,stage,worktree_path,error,identity,registration, \
                        archive_attempt,archive_error,waived_attempt \
             FROM deletion_journal WHERE session_id=?1 AND stage!='RowsRemoved'",
                [id],
                |r| {
                    let stage = match r.get::<_, String>(2)?.as_str() {
                        "Checked" => DeleteStage::Checked,
                        "Stopped" => DeleteStage::Stopped,
                        "FilesRemoved" => DeleteStage::FilesRemoved,
                        "RowsRemoved" => DeleteStage::RowsRemoved,
                        _ => return Err(rusqlite::Error::InvalidQuery),
                    };
                    let registration: Option<String> = r.get(6)?;
                    let cleanup_attempt: Option<worktree::CleanupAttempt> = registration
                        .as_deref()
                        .and_then(|value| serde_json::from_str(value).ok());
                    let registration = cleanup_attempt
                        .as_ref()
                        .map(|attempt| attempt.registration.clone())
                        .or(registration);
                    Ok((
                        DeletionJob {
                            id: r.get(0)?,
                            session_id: id.into(),
                            delete_branch: r.get(1)?,
                            stage,
                            worktree_path: PathBuf::from(r.get::<_, String>(3)?),
                            error: r.get(4)?,
                            archive_attempt: r.get(7)?,
                            archive_error: r.get(8)?,
                            waived_attempt: r.get(9)?,
                            cleanup_attempt,
                        },
                        Target {
                            identity: r.get(5)?,
                            registration,
                        },
                    ))
                },
            )
            .optional()?)
    }

    pub(super) fn archive_failure(&self, id: &str) -> Result<Option<ArchiveFailure>> {
        Ok(self.load_deletion(id)?.and_then(|(job, _)| {
            Some(ArchiveFailure {
                error: job.archive_block()?,
                job_id: job.id,
                attempt: job.archive_attempt,
                delete_branch: job.delete_branch,
            })
        }))
    }

    pub(super) fn check_cleanup_preview(&self, id: &str) -> Result<()> {
        if let Some((job, _)) = self.load_deletion(id)? {
            if let Some(attempt) = job.cleanup_attempt {
                if job.stage != DeleteStage::FilesRemoved && attempt.pending(&job.worktree_path)? {
                    return Err(cleanup_pending(&job.worktree_path));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn waive_archive(&self, job_id: &str, attempt: u32) -> Result<()> {
        let session_id: String = self
            .db
            .conn()
            .query_row(
                "SELECT session_id FROM deletion_journal WHERE id=?1 AND stage='Stopped'",
                [job_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(changed)?;
        self.run_delete(
            &session_id,
            false,
            None,
            LocalFilesRule::Refuse,
            DeleteMode::WaiveArchive { job_id, attempt },
        )?;
        Ok(())
    }

    fn record_archive_waiver(
        &self,
        id: &str,
        job_id: &str,
        attempt: u32,
    ) -> Result<(bool, Option<LocalOnlyFiles>)> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        if tx.execute(
            "UPDATE deletion_journal SET waived_attempt=?3
             WHERE id=?1 AND session_id=?2 AND stage='Stopped' AND archive_attempt=?3
               AND archive_attempt>0 AND archive_error IS NOT NULL AND waived_attempt IS NOT ?3",
            params![job_id, id, attempt],
        )? == 0
        {
            return Err(changed());
        }
        let (delete_branch, choice): (bool, String) = tx.query_row(
            "SELECT delete_branch, local_files FROM deletion_journal WHERE id=?1",
            [job_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        // An automatic cleanup rule cannot stand in for the user's local-file acknowledgement.
        let shown = match choice.as_str() {
            "Refuse" | "Cleanup" => None,
            _ => Some(serde_json::from_str(&choice).map_err(|_| changed())?),
        };
        tx.commit()?;
        Ok((delete_branch, shown))
    }

    pub(crate) fn resume_deletions(&self) -> Result<()> {
        let ids = self
            .db
            .conn()
            .prepare("SELECT session_id FROM deletion_journal WHERE stage!='RowsRemoved'")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            if let Err(error) =
                self.run_delete(&id, false, None, LocalFilesRule::Refuse, DeleteMode::Replay)
            {
                tracing::warn!(%id,%error,"deletion pending retry");
            }
        }
        Ok(())
    }

    pub fn preflight_delete(&self, id: &str, delete_branch: bool) -> Result<()> {
        let _reservation = self
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.runtime.with_delete_lock(id, &mut |_| {
            self.inspect_delete(&self.get(id)?, delete_branch, LocalFilesRule::Refuse, false)
                .map(|_| ())
        })
    }

    fn inspect_delete(
        &self,
        session: &Session,
        delete_branch: bool,
        local_files: LocalFilesRule<'_>,
        cleanup_pending: bool,
    ) -> Result<Target> {
        let remote = self.remote_worktree_repo(session)?;
        let repo = session
            .worktree
            .as_ref()
            .map(|w| self.worktree_repo(session, w))
            .transpose()?;
        let shared = match &session.worktree {
            Some(w) => self.worktree_is_shared(session, w)?,
            None => false,
        };
        let identity = serde_json::json!([
            session.project_id,
            session.created_at,
            session.host_id,
            session.cwd,
            session.worktree,
            repo.as_ref().map(|r| &r.path),
            remote,
            shared
        ])
        .to_string();
        let mut target = Target {
            identity,
            registration: None,
        };
        let (Some(w), Some(repo)) = (&session.worktree, repo) else {
            return Ok(target);
        };
        if shared {
            return Ok(target);
        }
        if delete_branch {
            git::validate_ref_argument(&w.branch)?;
        }
        if cleanup_pending {
            return Ok(target);
        }
        if let Some(remote_repo) = remote {
            let host = crate::hosts::HostService::new(self.db.clone()).get(&session.host_id)?;
            let runner = git::Runner::Host(host);
            let (_, _, root) = runner.host_context(&remote_repo)?;
            if w.path != format!("{root}/ac-wt-{}", w.id) {
                return Err(git::remote_refusal().into());
            }
            git::validate_ref_argument(&w.branch)?;
            target.registration = Some(runner.worktree_operation(
                &remote_repo,
                &w.path,
                Some(""),
                &mut |program, argv| runner.capture(program, argv),
            )?);
            return Ok(target);
        }
        let repo_path = repo.local_path()?;
        let path = Path::new(&w.path);
        if worktree::is_broken(repo_path, path)? {
            return Ok(target);
        }
        target.registration = Some(worktree::registration(repo_path, path)?);
        if path.try_exists()? {
            let status = crate::git::status::status(path)?;
            if !status.files.is_empty() {
                return Err(dirty_refusal(&status.files));
            }
            // S-SB-7: a detached HEAD may hold commits that no branch, remote branch or tag reaches;
            // removing the worktree would lose them (a session from before S-CW-10, or `git switch --detach`).
            if status.branch == "(detached)" {
                let count = git::run_git(
                    path,
                    &[
                        "rev-list",
                        "--count",
                        "HEAD",
                        "--not",
                        "--branches",
                        "--remotes",
                        "--tags",
                    ],
                )?;
                let count: u64 = count.trim().parse().map_err(|_| {
                    CoreError::Git(format!("unexpected rev-list count: {}", count.trim()))
                })?;
                if count > 0 {
                    return Err(CoreError::coded(
                        ErrorCode::WorktreeCommitsOnNoBranch,
                        format!("{count} commits on no branch"),
                    ));
                }
            }
            // S-SB-7: files Git ignores that exist only here go only with the user's tick on the list
            // they saw, read again now that the agent has stopped. Cleanup applies its own rule.
            let refused = |shown: Option<&LocalOnlyFiles>| -> Result<bool> {
                let fresh = git::local_files::local_only_files(path, repo_path)?;
                Ok(fresh != LocalOnlyFiles::default() && shown != Some(&fresh))
            };
            let refuse = match local_files {
                LocalFilesRule::Refuse => refused(None)?,
                LocalFilesRule::Shown(shown) => refused(Some(shown))?,
                LocalFilesRule::Cleanup => false,
            };
            if refuse {
                return Err(CoreError::coded(
                    ErrorCode::WorktreeHasLocalFiles,
                    "worktree has local-only files that are not in git",
                ));
            }
        }
        Ok(target)
    }

    fn archive_before_remove(
        &self,
        job: &DeletionJob,
        script: &str,
        repo: &Path,
        session: &Session,
    ) -> Result<()> {
        if job.waived_attempt == Some(job.archive_attempt) {
            return Ok(());
        }
        if script.trim().is_empty() {
            return match job.archive_block() {
                Some(error) => Err(CoreError::coded(
                    ErrorCode::ArchiveFailed,
                    error.to_string(),
                )),
                None => Ok(()),
            };
        }
        let attempt = job.archive_attempt.checked_add(1).ok_or_else(changed)?;
        // An interrupted script has an unknown outcome. Journal that before starting it.
        let interrupted = serde_json::json!(ArchiveError::Interrupted).to_string();
        self.db.conn().execute(
            "UPDATE deletion_journal SET archive_attempt=?1,waived_attempt=NULL,archive_error=?2 WHERE id=?3",
            params![attempt, interrupted, job.id],
        )?;
        let error = hooks::worktree::archive(script, repo, session).err();
        let recorded = error.map(|reason| serde_json::json!(reason).to_string());
        self.db.conn().execute(
            "UPDATE deletion_journal SET archive_error=?1 WHERE id=?2",
            params![recorded, job.id],
        )?;
        match error {
            Some(error) => Err(CoreError::coded(
                ErrorCode::ArchiveFailed,
                error.to_string(),
            )),
            None => Ok(()),
        }
    }

    fn remove_files(
        &self,
        job: &DeletionJob,
        session: &Session,
        delete_branch: bool,
        registration: &str,
        cleanup: Option<&worktree::CleanupAttempt>,
    ) -> Result<bool> {
        let w = session.worktree.as_ref().ok_or_else(changed)?;
        let project = self.projects.get(&session.project_id)?;
        let repo = project
            .repos
            .iter()
            .find(|r| r.id == w.repo_id)
            .ok_or_else(changed)?;
        if let Some(remote_repo) = self.remote_worktree_repo(session)? {
            if registration.is_empty() {
                return Ok(false);
            }
            let host = crate::hosts::HostService::new(self.db.clone()).get(&session.host_id)?;
            let runner = git::Runner::Host(host);
            let removed = runner.worktree_operation(
                &remote_repo,
                &w.path,
                Some(registration),
                &mut |program, argv| runner.capture(program, argv),
            )?;
            return Ok(delete_branch
                && removed == "removed"
                && runner
                    .run_git(Path::new(&remote_repo), &["branch", "-d", &w.branch])
                    .is_ok());
        }
        let repo_path = repo.local_path()?;
        let path = Path::new(&w.path);
        if let Some(attempt) = cleanup {
            attempt.remove(path)?;
        } else {
            if !registration.is_empty() {
                self.archive_before_remove(
                    job,
                    &project.config.workflow.archive_script,
                    repo_path,
                    session,
                )?;
                hooks::worktree::before_remove(&project, session)?;
            }
            if worktree::registration(repo_path, path)? != registration {
                return Err(changed());
            }
            let attempt = if registration.is_empty() {
                None
            } else {
                let attempt = worktree::CleanupAttempt::new(registration, path)?;
                if let Some(prior) = &job.cleanup_attempt {
                    if prior.pending(path)? {
                        return Err(cleanup_pending(path));
                    }
                }
                let recorded = serde_json::to_string(&attempt).map_err(|_| changed())?;
                self.db.conn().execute(
                    "UPDATE deletion_journal SET registration=?1 WHERE id=?2",
                    params![recorded, job.id],
                )?;
                Some(attempt)
            };
            if let Err(error) = worktree::remove_worktree(repo_path, path, false) {
                if !matches!(error, git::GitError::LeftoverCleanup { .. })
                    && attempt
                        .as_ref()
                        .is_some_and(|attempt| attempt.pending(path).unwrap_or(false))
                {
                    return Err(cleanup_pending(path));
                }
                return Err(error.into());
            }
        }
        let mut branch_deleted = false;
        if delete_branch {
            // A branch that does not exist locally (a row from before S-CW-10 names `origin/x`) is not kept:
            // there is nothing to keep, so the window does not say "Branch kept".
            let deleted = worktree::local_branch_exists(repo_path, &w.branch).and_then(|exists| {
                if exists {
                    worktree::delete_branch(repo_path, &w.branch)
                } else {
                    Ok(true)
                }
            });
            branch_deleted = match deleted {
                Ok(deleted) => deleted,
                Err(error) => {
                    tracing::warn!(id = %session.id, branch = %w.branch, %error, "worktree removed; branch deletion failed");
                    false
                }
            };
        }
        Ok(branch_deleted)
    }

    pub(super) fn delete_inner(
        &self,
        id: &str,
        delete_branch: bool,
        check: Option<&DeleteCheck<'_>>,
        local_files: LocalFilesRule<'_>,
    ) -> Result<bool> {
        self.run_delete(id, delete_branch, check, local_files, DeleteMode::Request)
    }

    fn delete_checkout(
        &self,
        session: &Session,
        delete_branch: bool,
        check: Option<&DeleteCheck<'_>>,
        local_files: LocalFilesRule<'_>,
        replay: bool,
        stop: &mut dyn FnMut(bool) -> Result<()>,
    ) -> Result<bool> {
        let id = session.id.as_str();
        let mut branch_deleted = false;
        let fresh = self.get(id)?;
        if fresh.worktree != session.worktree
            || fresh.host_id != session.host_id
            || fresh.project_id != session.project_id
        {
            return Err(changed());
        }
        if let Some(check) = check {
            check(&fresh)?;
        }
        let prior = self.load_deletion(id)?;
        let pending_cleanup = match &prior {
            Some((job, _)) if job.stage != DeleteStage::FilesRemoved => job
                .cleanup_attempt
                .as_ref()
                .map(|attempt| attempt.pending(&job.worktree_path))
                .transpose()?
                .unwrap_or(false),
            _ => false,
        };
        let target = self.inspect_delete(&fresh, delete_branch, local_files, pending_cleanup)?;
        let path = session.worktree.as_ref().map_or("", |w| w.path.as_str());
        let choice = match local_files {
            LocalFilesRule::Refuse => "Refuse".into(),
            LocalFilesRule::Cleanup => "Cleanup".into(),
            LocalFilesRule::Shown(list) => serde_json::json!(list).to_string(),
        };
        let mut job = if let Some((mut job, original)) = prior {
            if let Some(error) = job.archive_block() {
                if replay || target.registration.as_deref().is_none_or(str::is_empty) {
                    return Err(CoreError::coded(
                        ErrorCode::ArchiveFailed,
                        error.to_string(),
                    ));
                }
            }
            // Startup may finish a missing checkout, never authorize a new removal.
            if job.worktree_path != Path::new(path)
                || original.identity != target.identity
                || (!pending_cleanup
                    && original.registration != target.registration
                    && !(original.registration.is_some()
                        && target.registration.as_deref() == Some("")))
            {
                return Err(changed());
            }
            if target.registration.as_deref() == Some("")
                && self.remote_worktree_repo(session)?.is_none()
            {
                if let Some(old) = original.registration.as_deref().filter(|s| !s.is_empty()) {
                    worktree::verify_missing_registration(old)?;
                }
            }
            if replay
                && !pending_cleanup
                && job.stage != DeleteStage::FilesRemoved
                && target.registration.as_deref() != Some("")
            {
                return Err(CoreError::Conflict(
                    job.error.unwrap_or_else(|| "deletion pending retry".into()),
                ));
            }
            if job.stage == DeleteStage::FilesRemoved
                && target
                    .registration
                    .as_deref()
                    .is_some_and(|s| !s.is_empty())
            {
                return Err(changed());
            }
            if !replay {
                job.delete_branch &= delete_branch;
                // A previous stop only proves that the previous run ended.
                let update = if matches!(job.stage, DeleteStage::Checked | DeleteStage::Stopped)
                    && self.runtime.is_running(id)
                {
                    job.stage = DeleteStage::Checked;
                    "UPDATE deletion_journal SET local_files=?1,delete_branch=?2,stage='Checked',error=NULL WHERE id=?3"
                } else {
                    "UPDATE deletion_journal SET local_files=?1,delete_branch=?2 WHERE id=?3"
                };
                self.db
                    .conn()
                    .execute(update, params![choice, job.delete_branch, job.id])?;
            }
            job
        } else {
            if replay {
                return Err(changed());
            }
            let job = DeletionJob {
                id: new_id(),
                session_id: id.into(),
                delete_branch,
                stage: DeleteStage::Checked,
                worktree_path: path.into(),
                error: None,
                archive_attempt: 0,
                archive_error: None,
                waived_attempt: None,
                cleanup_attempt: None,
            };
            self.db.conn().execute(
                    "INSERT INTO deletion_journal(id,session_id,delete_branch,stage,worktree_path,\
                     identity,registration,local_files,error) VALUES(?1,?2,?3,'Checked',?4,?5,?6,?7,?8)",
                    params![job.id, job.session_id, job.delete_branch, path, target.identity,
                            target.registration, choice, job.error],
                )?;
            job
        };
        let stopped = job.stage != DeleteStage::Checked;
        if stopped && self.runtime.is_running(id) {
            return Err(changed());
        }
        stop(stopped)?;
        if self.runtime.is_running(id) {
            return Err(CoreError::DeadlineExceeded);
        }
        if !stopped {
            self.db.conn().execute(
                "UPDATE deletion_journal SET stage='Stopped',error=NULL WHERE id=?1",
                [&job.id],
            )?;
            job.stage = DeleteStage::Stopped;
        }
        if job.stage == DeleteStage::Stopped {
            let fresh = self.get(id)?;
            if let Some(check) = check {
                if &fresh != session {
                    return Err(changed());
                }
                check(&fresh)?;
            }
            let now = self.inspect_delete(&fresh, delete_branch, local_files, pending_cleanup)?;
            if now.identity != target.identity || now.registration != target.registration {
                return Err(changed());
            }
            if pending_cleanup {
                let cleanup = job.cleanup_attempt.as_ref().ok_or_else(changed)?;
                branch_deleted = self.remove_files(
                    &job,
                    &fresh,
                    !replay && job.delete_branch,
                    "",
                    Some(cleanup),
                )?;
            } else if let Some(registration) = &now.registration {
                if !(replay || stopped && registration.is_empty()) {
                    branch_deleted =
                        self.remove_files(&job, &fresh, job.delete_branch, registration, None)?;
                }
            }
            self.db.conn().execute(
                "UPDATE deletion_journal SET stage='FilesRemoved',error=NULL WHERE id=?1",
                [&job.id],
            )?;
        }
        Ok(branch_deleted)
    }

    fn run_delete(
        &self,
        id: &str,
        delete_branch: bool,
        check: Option<&DeleteCheck<'_>>,
        local_files: LocalFilesRule<'_>,
        mode: DeleteMode<'_>,
    ) -> Result<bool> {
        let reservation = self
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session = self.get(id)?;
        let shown;
        let (delete_branch, local_files) = match mode {
            DeleteMode::WaiveArchive { job_id, attempt } => {
                let (branch, files) = self.record_archive_waiver(id, job_id, attempt)?;
                shown = files;
                (
                    branch,
                    shown
                        .as_ref()
                        .map_or(LocalFilesRule::Refuse, LocalFilesRule::Shown),
                )
            }
            _ => (delete_branch, local_files),
        };
        let replay = matches!(mode, DeleteMode::Replay);
        let mut branch_deleted = false;
        let mut orphaned_workers = Vec::new();
        let mut lost_changed = false;
        let result = self.runtime.with_delete_lock(id, &mut |stop| {
            branch_deleted = self.delete_checkout(
                &session, delete_branch, check, local_files, replay, stop,
            )?;
            queries::delete_transcript_in_batches(&self.db, id)?;
            {
                let mut focused = self.focused.lock().unwrap_or_else(PoisonError::into_inner);
                let mut conn = self.db.conn();
                let worker_ids = conn
                    .prepare("SELECT id FROM sessions WHERE team_lead_id = ?1")?
                    .query_map([id], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                lost_changed = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sessions WHERE lost_reason IS NOT NULL AND (id=?1 OR team_lead_id=?1))",
                    [id],
                    |row| row.get(0),
                )?;
                queries::delete(&mut conn, &session)?;
                for worker_id in worker_ids {
                    orphaned_workers.push(queries::get(&conn, &worker_id)?);
                }
                if focused.as_deref() == Some(id) {
                    *focused = None;
                }
            }
            Ok(())
        });
        if let Err(error) = result {
            self.db.conn().execute(
                "UPDATE deletion_journal SET error=?1 WHERE session_id=?2 AND stage!='RowsRemoved'",
                params![error.to_string(), id],
            )?;
            return Err(error);
        }
        drop(reservation);
        for worker in orphaned_workers {
            self.sink.emit(CoreEvent::SessionChanged(worker));
        }
        if lost_changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        self.forget_removed(&session)?;
        Ok(branch_deleted)
    }
}
