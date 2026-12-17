use crate::error::{ArchiveError, ErrorCode};
use std::path::{Path, PathBuf};

use std::time::Duration;

use crate::agents::event::AgentEvent;
use crate::git::{run_git, worktree};
use crate::model::{Project, Repo, Session, Settings};
use crate::sessions::SessionService;
use crate::settings_blocks::ProjectWorkflow;
use crate::{CoreError, Result};

/// Resolve the persisted pair, never substitute a local checkout for an absent remote mapping.
pub(crate) fn remote_context(
    service: &SessionService,
    repo: Option<&Repo>,
    host_id: &str,
) -> Result<Option<(crate::git::Runner, String)>> {
    let hosts = crate::hosts::HostService::new(service.db.clone());
    let host = hosts.get(host_id)?;
    if host.kind == crate::model::HostKind::Local {
        return Ok(None);
    }
    let repo = repo.ok_or_else(|| {
        CoreError::coded(
            ErrorCode::RemoteRepositoryRequired,
            "Remote sessions require a repository",
        )
    })?;
    let repo = hosts.repo_path(&repo.id, host_id)?.ok_or_else(|| {
        CoreError::coded(
            ErrorCode::RemoteRepositoryPathMissing,
            "Remote repository path is missing",
        )
    })?;
    let runner = crate::git::Runner::Host(host);
    runner.host_context(&repo)?;
    Ok(Some((runner, repo)))
}

pub(crate) fn root(settings: &Settings, project: &Project, repo_path: &Path) -> Result<PathBuf> {
    let root = project
        .config
        .workflow
        .worktree_root
        .as_ref()
        .or(settings.worktree_root.as_ref())
        .map(|root| repo_path.join(root.trim()))
        .unwrap_or_else(|| repo_path.parent().unwrap_or(repo_path).join(".worktrees"));
    let root = if settings.worktree.nest_by_project {
        // Group projects historically nest by their selected repository, not the enclosing group.
        let project_path = if project.kind == crate::model::ProjectKind::Group {
            repo_path
        } else {
            project.local_root().unwrap_or(repo_path)
        };
        root.join(project_path.file_name().unwrap_or(project_path.as_os_str()))
    } else {
        root
    };
    if !root.is_absolute() {
        return Err(CoreError::coded(
            ErrorCode::WorktreeRootNotAbsolute,
            "Resolved worktree_root must be an absolute path",
        ));
    }
    Ok(root)
}

pub(crate) fn before_create(
    settings: &Settings,
    repo: &Path,
    base: &str,
) -> Result<(String, Option<String>)> {
    crate::git::validate_ref_argument(base)?;
    let mut warning = None;
    if settings.worktree.refresh_local_base {
        match worktree::refreshed_base_commit(repo, base) {
            Ok(commit) => return Ok((commit, None)),
            Err(error) => {
                tracing::warn!(%base, %error, "cannot refresh local base; creating from current ref");
                warning = Some("notice.base_refresh_failed".into());
            }
        }
    }
    let commit = run_git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{base}^{{commit}}"),
        ],
    )
    .map_err(|_| {
        CoreError::coded(
            ErrorCode::BaseRefMissing,
            format!("Base ref does not exist: {base}"),
        )
    })?;
    Ok((commit.trim().to_owned(), warning))
}

fn script_command(script: &str, repo: &Path, session: &Session) -> std::process::Command {
    let mut command = crate::proc::cmd("powershell");
    command
        .args(["-NoProfile", "-Command", script])
        .current_dir(&session.cwd)
        .env(crate::proc::NO_CWD_SEARCH, "1")
        .env("AC_ROOT_PATH", repo)
        .env("AC_WORKTREE_PATH", &session.cwd)
        .env("AC_WORKSPACE_NAME", &session.title);
    command
}

fn run_script(
    script: &str,
    repo: &Path,
    session: &Session,
    timeout: Duration,
    kind: &str,
) -> Result<()> {
    let (output, exit_code) =
        crate::proc::run_capture_with_code(script_command(script, repo, session), timeout)
            .ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::WorktreeScriptUnavailable,
                    format!("{kind} script could not start or exceeded its timeout"),
                )
            })?;
    if !output.success {
        return Err(crate::proc::process_exit_error(
            ErrorCode::WorktreeScriptFailed,
            &format!("{kind} script"),
            exit_code,
            &output.stderr,
        ));
    }
    Ok(())
}

fn link_paths(workflow: &ProjectWorkflow, repo: &Path, destination: &Path) -> Result<()> {
    let repo = repo.canonicalize()?;
    let destination = destination.canonicalize()?;
    for relative in &workflow.linked_paths {
        let path: PathBuf = relative.split(['/', '\\']).collect();
        let result = (|| -> Result<()> {
            let source = match repo.join(&path).canonicalize() {
                Ok(path) if path.starts_with(&repo) => path,
                Ok(_) => {
                    return Err(CoreError::coded(
                        ErrorCode::LinkedSourceOutsideRepo,
                        format!("Linked source escapes repo: {relative}"),
                    ))
                }
                Err(error) => return Err(error.into()),
            };
            let target = destination.join(&path);
            if source.starts_with(&destination) || destination.starts_with(&source) {
                return Err(CoreError::coded(
                    ErrorCode::LinkedPathContainsWorktree,
                    format!("Linked path would contain the worktree: {relative}"),
                ));
            }
            let parent = target
                .parent()
                .ok_or_else(|| CoreError::Invalid(relative.clone()))?;
            let mut ancestor = parent;
            while !ancestor.exists() {
                ancestor = ancestor
                    .parent()
                    .ok_or_else(|| CoreError::Invalid(relative.clone()))?;
            }
            if !ancestor.canonicalize()?.starts_with(&destination) {
                return Err(CoreError::coded(
                    ErrorCode::LinkedDestinationOutsideWorktree,
                    format!("Linked destination escapes worktree: {relative}"),
                ));
            }
            std::fs::create_dir_all(parent)?;
            if let Ok(existing) = target.symlink_metadata() {
                let resolved = target.canonicalize()?;
                if resolved == source {
                    return Ok(());
                }
                if !resolved.starts_with(&destination) {
                    return Err(CoreError::coded(
                        ErrorCode::LinkedDestinationOutsideWorktree,
                        format!("Linked destination escapes worktree: {relative}"),
                    ));
                }
                // Only pristine checkout copies under this newly created worktree are replaced.
                if existing.is_dir() {
                    std::fs::remove_dir_all(&target)?;
                } else {
                    std::fs::remove_file(&target)?;
                }
            }
            if source.is_dir() {
                directory_junction(&source, &target)?;
            } else if source.is_file() {
                std::fs::copy(source, target)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            tracing::warn!(%relative, %error, "cannot link missing or inaccessible path; skipping");
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn directory_junction(source: &Path, target: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let mut command = crate::proc::cmd("cmd.exe");
    command.args(["/D", "/C"]).raw_arg(format!(
        "mklink /J \"{}\" \"{}\"",
        target.display(),
        source.display()
    ));
    let output = crate::proc::run_capture(command, Duration::from_secs(30)).ok_or_else(|| {
        CoreError::coded(
            ErrorCode::DirectoryJunctionFailed,
            "Cannot create directory junction",
        )
    })?;
    if !output.success {
        return Err(CoreError::Process(output.stderr));
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn directory_junction(_: &Path, _: &Path) -> Result<()> {
    Err(CoreError::coded(
        ErrorCode::DirectoryJunctionRequiresWindows,
        "Directory junctions require Windows",
    ))
}

pub(crate) fn after_create(
    service: &SessionService,
    project: &Project,
    repo: &Path,
    session: &Session,
    run_setup: Option<bool>,
) -> Result<()> {
    let workflow = &project.config.workflow;
    link_paths(workflow, repo, Path::new(&session.cwd))?;
    if workflow.setup_script.trim().is_empty() || !workflow.setup_policy.should_run(run_setup) {
        return Ok(());
    }
    let script = workflow.setup_script.clone();
    if workflow.wait_for_setup {
        run_script(&script, repo, session, Duration::from_secs(600), "setup")
    } else {
        let service = service.weak_self.clone();
        let repo = repo.to_path_buf();
        let session = session.clone();
        std::thread::spawn(move || {
            let result = run_script(&script, &repo, &session, Duration::from_secs(600), "setup");
            if let Err(error) = &result {
                tracing::warn!(id = %session.id, %error, "background setup failed");
            }
            if let Some(service) = service.upgrade() {
                let text = if result.is_ok() {
                    "notice.setup_done"
                } else {
                    "notice.setup_failed"
                };
                if let Err(error) =
                    service.append_event(&session.id, AgentEvent::Notice { text: text.into() })
                {
                    tracing::warn!(id = %session.id, %error, "cannot append setup notice");
                }
            }
        });
        Ok(())
    }
}

pub(crate) fn archive(
    script: &str,
    repo: &Path,
    session: &Session,
) -> std::result::Result<(), ArchiveError> {
    capture_archive(
        script_command(script, repo, session),
        Duration::from_secs(120),
    )
}

fn capture_archive(
    command: std::process::Command,
    timeout: Duration,
) -> std::result::Result<(), ArchiveError> {
    let start = std::time::Instant::now();
    let mut started = false;
    // The script can put secrets in its output. Only expose its exit status or a fixed reason.
    let (output, code) = crate::proc::run_capture_guarded(
        command,
        timeout,
        || Ok(Some(())),
        |_| started = true,
        |mut command| command.spawn(),
    )
    .ok()
    .flatten()
    .ok_or_else(|| {
        if !started {
            ArchiveError::Unavailable
        } else if start.elapsed() >= timeout {
            ArchiveError::TimedOut
        } else {
            ArchiveError::Unreadable
        }
    })?;
    if output.success {
        Ok(())
    } else if let Some(code) = code {
        Err(ArchiveError::ExitCode { code })
    } else {
        Err(ArchiveError::NoExitCode)
    }
}
pub(crate) fn before_remove(project: &Project, session: &Session) -> Result<()> {
    let destination = match Path::new(&session.cwd).canonicalize() {
        Ok(destination) => destination,
        // Folder already gone (deleted by hand): no links left to unlink.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for relative in &project.config.workflow.linked_paths {
        let path: PathBuf = relative.split(['/', '\\']).collect();
        let target = destination.join(path);
        let metadata = match target.symlink_metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        #[cfg(windows)]
        let directory_link = {
            use std::os::windows::fs::FileTypeExt;
            metadata.file_type().is_symlink_dir()
        };
        #[cfg(not(windows))]
        let directory_link = metadata.file_type().is_symlink() && target.is_dir();
        if directory_link {
            // Never traverse a junction in a parent and unlink something outside this worktree.
            if !target
                .parent()
                .ok_or_else(|| CoreError::Invalid(relative.clone()))?
                .canonicalize()?
                .starts_with(&destination)
            {
                return Err(CoreError::coded(
                    ErrorCode::LinkedDestinationOutsideWorktree,
                    format!("Linked destination escapes worktree: {relative}"),
                ));
            }
            // On Windows RemoveDirectory removes only the junction, even if its source is nonempty.
            #[cfg(windows)]
            std::fs::remove_dir(&target)?;
            #[cfg(not(windows))]
            std::fs::remove_file(&target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProjectConfig, ProjectKind};

    #[cfg(windows)]
    #[test]
    fn archive_reports_timeout_and_missing_executable() {
        let mut command = crate::proc::cmd("powershell");
        command.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 5"]);
        let timeout = capture_archive(command, Duration::from_millis(200)).unwrap_err();
        assert_eq!(timeout, ArchiveError::TimedOut);

        let dir = crate::testing::temp_dir();
        let missing = crate::proc::cmd(dir.path().join("missing-archive.exe"));
        let unavailable = capture_archive(missing, Duration::from_secs(2)).unwrap_err();
        assert_eq!(unavailable, ArchiveError::Unavailable);
    }

    // S-SE-5: unlink the junction itself before Git walks an ignored directory.
    #[cfg(windows)]
    #[test]
    fn r8_before_remove_unlinks_without_archive_or_recursion() {
        let repo = crate::testing::TestRepo::new();
        repo.commit_file(".gitignore", "node_modules/\n");
        let data = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let mut project = core
            .projects
            .add(crate::model::AddProjectInput {
                path: repo.path.to_string_lossy().into(),
                mode: crate::model::AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let source = repo.path.join("node_modules/shared");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("value"), "keep").unwrap();
        project.config.workflow.linked_paths = vec!["node_modules/shared".into()];
        core.projects
            .update(
                &project.id,
                crate::model::ProjectPatch {
                    config: Some(project.config.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
        let session = core
            .sessions
            .create(crate::model::CreateSessionInput {
                project_id: project.id.clone(),
                ..Default::default()
            })
            .unwrap();
        let link = Path::new(&session.cwd).join("node_modules/shared");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        before_remove(&project, &session).unwrap();
        assert!(
            link.symlink_metadata().is_err(),
            "junction must be removed before Git"
        );
        assert_eq!(
            std::fs::read_to_string(source.join("value")).unwrap(),
            "keep"
        );
    }

    // S-SE-5: preserve the pre-settings layout for repositories inside a group (R8).
    #[test]
    fn g2_root_preserves_group_repo_layout() {
        let project = Project {
            id: "p".into(),
            name: "Group".into(),
            root_path: Some("C:/code/group".into()),
            kind: ProjectKind::Group,
            color: "blue".into(),
            hidden: false,
            sort: 0,
            repos: vec![],
            config: ProjectConfig::default(),
        };
        assert_eq!(
            root(
                &Settings::default(),
                &project,
                Path::new("C:/code/group/api")
            )
            .unwrap(),
            PathBuf::from("C:/code/group/.worktrees/api")
        );
        // S-SE-5: the resolver also guards callers with unvalidated stored roots.
        #[cfg(windows)]
        {
            let mut project = project;
            for value in ["C:wt", "Z:wt"] {
                project.config.workflow.worktree_root = Some(value.into());
                for nest in [true, false] {
                    let mut settings = Settings::default();
                    settings.worktree.nest_by_project = nest;
                    assert!(root(&settings, &project, Path::new("C:/code/group/api")).is_err());
                }
            }
        }
    }

    // S-SE-5: links also replace the pristine copies Git checked out for tracked paths.
    #[cfg(windows)]
    #[test]
    fn g2_linked_directory_replaces_checkout_copy() {
        let dir = crate::testing::temp_dir();
        let repo = dir.path().join("repo");
        let destination = dir.path().join("worktree");
        for path in [&repo, &destination] {
            std::fs::create_dir_all(path.join("shared")).unwrap();
            std::fs::write(path.join("shared/value"), "old").unwrap();
        }
        let workflow = ProjectWorkflow {
            linked_paths: vec!["shared".into()],
            ..Default::default()
        };
        link_paths(&workflow, &repo, &destination).unwrap();
        std::fs::write(repo.join("shared/value"), "changed").unwrap();
        assert_eq!(
            std::fs::read_to_string(destination.join("shared/value")).unwrap(),
            "changed"
        );
    }
}
