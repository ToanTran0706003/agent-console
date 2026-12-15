use super::*;
use rusqlite::{params, OptionalExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeleteStage {
    Checked,
    Stopped,
    FilesRemoved,
    RowsRemoved,
}

struct DeletionJob {
    id: String,
    session_id: String,
    delete_branch: bool,
    stage: DeleteStage,
    worktree_path: PathBuf,
    error: Option<String>,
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
                "SELECT id,delete_branch,stage,worktree_path,error,identity,registration \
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
                    Ok((
                        DeletionJob {
                            id: r.get(0)?,
                            session_id: id.into(),
                            delete_branch: r.get(1)?,
                            stage,
                            worktree_path: PathBuf::from(r.get::<_, String>(3)?),
                            error: r.get(4)?,
                        },
                        Target {
                            identity: r.get(5)?,
                            registration: r.get(6)?,
                        },
                    ))
                },
            )
            .optional()?)
    }

    pub(crate) fn resume_deletions(&self) -> Result<()> {
        let ids = self
            .db
            .conn()
            .prepare("SELECT session_id FROM deletion_journal WHERE stage!='RowsRemoved'")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            if let Err(error) = self.run_delete(&id, false, None, LocalFilesRule::Refuse, true) {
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
            self.inspect_delete(&self.get(id)?, delete_branch, LocalFilesRule::Refuse)
                .map(|_| ())
        })
    }

    fn inspect_delete(
        &self,
        session: &Session,
        delete_branch: bool,
        local_files: LocalFilesRule<'_>,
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
        let path = Path::new(&w.path);
        if worktree::is_broken(Path::new(&repo.path), path)? {
            return Ok(target);
        }
        target.registration = Some(worktree::registration(Path::new(&repo.path), path)?);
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
                let fresh = git::local_files::local_only_files(path, Path::new(&repo.path))?;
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

    fn remove_files(
        &self,
        session: &Session,
        delete_branch: bool,
        registration: &str,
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
        let path = Path::new(&w.path);
        if !registration.is_empty() {
            hooks::worktree::before_remove(&project, Path::new(&repo.path), session)?;
        }
        if worktree::registration(Path::new(&repo.path), path)? != registration {
            return Err(changed());
        }
        worktree::remove_worktree(Path::new(&repo.path), path, false)?;
        let mut branch_deleted = false;
        if delete_branch {
            // A branch that does not exist locally (a row from before S-CW-10 names `origin/x`) is not kept:
            // there is nothing to keep, so the window does not say "Branch kept".
            branch_deleted = match worktree::local_branch_exists(Path::new(&repo.path), &w.branch)
                .and_then(|exists| {
                    if exists {
                        worktree::delete_branch(Path::new(&repo.path), &w.branch)
                    } else {
                        Ok(true)
                    }
                }) {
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
        self.run_delete(id, delete_branch, check, local_files, false)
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
        let target = self.inspect_delete(&fresh, delete_branch, local_files)?;
        let path = session.worktree.as_ref().map_or("", |w| w.path.as_str());
        let choice = match local_files {
            LocalFilesRule::Refuse => "Refuse".into(),
            LocalFilesRule::Cleanup => "Cleanup".into(),
            LocalFilesRule::Shown(list) => serde_json::json!(list).to_string(),
        };
        let mut job = if let Some((mut job, original)) = prior {
            // Startup may finish a missing checkout, never authorize a new removal.
            if job.worktree_path != Path::new(path)
                || original.identity != target.identity
                || (original.registration != target.registration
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
                // A previous stop only proves that the previous run ended.
                let update = if matches!(job.stage, DeleteStage::Checked | DeleteStage::Stopped)
                    && self.runtime.is_running(id)
                {
                    job.stage = DeleteStage::Checked;
                    "UPDATE deletion_journal SET local_files=?1,stage='Checked',error=NULL WHERE id=?2"
                } else {
                    "UPDATE deletion_journal SET local_files=?1 WHERE id=?2"
                };
                self.db.conn().execute(update, params![choice, job.id])?;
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
            let now = self.inspect_delete(&fresh, delete_branch, local_files)?;
            if now.identity != target.identity || now.registration != target.registration {
                return Err(changed());
            }
            if let Some(registration) = &now.registration {
                if !(replay || stopped && registration.is_empty()) {
                    branch_deleted = self.remove_files(
                        &fresh,
                        job.delete_branch && delete_branch,
                        registration,
                    )?;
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
        replay: bool,
    ) -> Result<bool> {
        let reservation = self
            .worktrees
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session = self.get(id)?;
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
