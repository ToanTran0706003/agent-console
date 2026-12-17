use crate::error::ErrorCode;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use crate::db::Db;
use crate::events::{CoreEvent, EventSink};
use crate::git;
use crate::hosts::HostService;
use crate::ids::{new_id, now_rfc3339};
use crate::model::{
    AddMode, AddProjectInput, AddRemoteProjectInput, AttachRepoInput, Host, HostKind, Project,
    ProjectConfig, ProjectKind, ProjectPatch, Repo, ScanKind, ScanResult, ScannedRepo,
};
use crate::{CoreError, Result};

pub(crate) mod remote;

/// S-SE-5: same feedback for stored prefixes and the live settings preview.
pub fn branch_prefix_check(prefix: &str) -> Option<String> {
    branch_prefix_error(prefix).map(|error| error.to_string())
}

fn branch_prefix_error(prefix: &str) -> Option<CoreError> {
    if prefix.is_empty() {
        Some(CoreError::coded(
            ErrorCode::BranchPrefixRequired,
            "Enter a prefix or choose another option",
        ))
    } else if prefix
        .chars()
        .any(|c| c <= '\u{20}' || c == '\u{7f}' || "~^:?*[\\".contains(c))
    {
        Some(CoreError::coded(
            ErrorCode::BranchPrefixUnsafeCharacters,
            "Branch prefix cannot contain whitespace, control characters or ~ ^ : ? * [ \\",
        ))
    } else if prefix.starts_with(['/', '-'])
        || prefix.ends_with(['/', '.'])
        || prefix.contains("//")
        || prefix.contains("..")
        || prefix.contains("@{")
        || prefix == "@"
        || prefix
            .split('/')
            .any(|part| part.starts_with('.') || part.ends_with(".lock"))
    {
        Some(CoreError::coded(
            ErrorCode::BranchPrefixInvalid,
            "Branch prefix is not a valid Git ref prefix",
        ))
    } else {
        None
    }
}

pub(crate) fn validate_branch_prefix(prefix: &crate::model::BranchPrefix) -> Result<()> {
    if let crate::model::BranchPrefix::Custom(prefix) = prefix {
        if let Some(error) = branch_prefix_error(prefix) {
            return Err(error);
        }
    }
    Ok(())
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn scanned_repo(path: &Path) -> Result<ScannedRepo> {
    Ok(ScannedRepo {
        name: folder_name(path),
        path: path.to_string_lossy().into_owned(),
        default_branch: git::default_branch(path)?,
    })
}

pub fn scan_folder(path: &Path) -> Result<ScanResult> {
    if !path.is_dir() {
        return Err(CoreError::coded(
            ErrorCode::FolderMissing,
            format!("Folder does not exist: {}", path.display()),
        ));
    }
    let path = std::path::absolute(path)?;
    let mut repos = Vec::new();
    if git::is_repo(&path) {
        repos.push(scanned_repo(&path)?);
    } else {
        for entry in std::fs::read_dir(&path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let child = entry.path();
            if child.is_dir() && git::is_repo(&child) {
                repos.push(scanned_repo(&child)?);
            }
        }
        repos.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(ScanResult {
        kind: match repos.len() {
            0 => ScanKind::NoGit,
            1 => ScanKind::Repo,
            _ => ScanKind::MultiRepo,
        },
        name: folder_name(&path),
        path: path.to_string_lossy().into_owned(),
        repos,
    })
}

/// Adds, lists, changes and removes projects. Every change ends with one
/// `ProjectsChanged(list())` event. Project names are unique ignoring case; a repo folder
/// belongs to at most one project.
pub struct ProjectService {
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
}

impl ProjectService {
    pub fn new(db: Arc<Db>, sink: Arc<dyn EventSink>) -> ProjectService {
        ProjectService { db, sink }
    }

    /// Visible and hidden projects, ordered by `sort`, then by creation.
    pub fn list(&self) -> Result<Vec<Project>> {
        load_all(&self.db.conn())
    }

    pub fn get(&self, id: &str) -> Result<Project> {
        load_project(&self.db.conn(), id)
    }

    pub fn branch_name_preview(&self, project_id: Option<&str>) -> Result<String> {
        let project = project_id.map(|id| self.get(id)).transpose()?;
        let prefix = match &project {
            Some(project) => project.config.branch_prefix.clone(),
            None => {
                crate::settings::SettingsService::new(self.db.clone(), self.sink.clone())
                    .get()?
                    .default_branch_prefix
            }
        };
        let user = project
            .as_ref()
            .and_then(|p| p.repos.first())
            .and_then(|repo| repo.local_path().ok())
            .and_then(git::user_name);
        Ok(crate::names::branch_name(
            &prefix,
            user.as_deref(),
            "triton",
        ))
    }

    /// The branches of one repo for the Create dialog: the default branch first, then the other local
    /// branches, then remote-only ones.
    pub fn repo_branches(&self, repo_id: &str) -> Result<Vec<String>> {
        let repo = self
            .list()?
            .into_iter()
            .flat_map(|p| p.repos)
            .find(|r| r.id == repo_id)
            .ok_or_else(|| CoreError::NotFound(format!("repository {repo_id}")))?;
        Ok(git::worktree::list_branches(repo.local_path()?)?)
    }

    pub fn scan_folder(&self, path: &Path) -> Result<ScanResult> {
        scan_folder(path)
    }

    /// Lists the project's root without requiring a session; files enforces the traversal guard.
    pub fn dir_list(
        &self,
        project_id: &str,
        rel_dir: &str,
    ) -> Result<Vec<crate::model::FileEntry>> {
        let project = self.get(project_id)?;
        crate::files::list_dir(project.local_root()?, rel_dir)
    }

    /// Scans the folder and creates the projects `mode` asks for (see [`AddMode`]); returns them.
    /// Either all of them are added or none (one transaction).
    pub fn add(&self, input: AddProjectInput) -> Result<Vec<Project>> {
        let scan = scan_folder(Path::new(&input.path))?;
        let ids = self.insert(drafts(scan, input.mode)?)?;
        let all = self.announce()?;
        Ok(all.into_iter().filter(|p| ids.contains(&p.id)).collect())
    }
    pub(crate) fn add_remote(
        &self,
        hosts: &HostService,
        input: AddRemoteProjectInput,
    ) -> Result<Project> {
        self.add_remote_with_probe(
            hosts,
            &input.name,
            &input.host_id,
            &input.path,
            remote::probe_remote_repo,
        )
    }

    fn add_remote_with_probe(
        &self,
        hosts: &HostService,
        name: &str,
        host_id: &str,
        path: &str,
        probe: impl FnOnce(&Host, &str) -> Result<ScannedRepo>,
    ) -> Result<Project> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::coded(
                ErrorCode::ProjectNameRequired,
                "Project name is required",
            ));
        }
        if !valid_project_name(name) {
            return Err(CoreError::coded(
                ErrorCode::InvalidProjectName,
                "Invalid project name",
            ));
        }
        let host = hosts.get(host_id)?;
        let repo = probe(&host, path)?;
        let config = self.initial_config()?;

        let (project, all) = {
            let mut conn = self.db.conn();
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            remote::ensure_host_unchanged(&tx, &host)?;
            remote::ensure_location_free(&tx, host_id, &repo.path, None)?;
            ensure_name_free(&tx, name)?;
            let project_id =
                insert_project(&tx, name, None, ProjectKind::Repo, next_sort(&tx)?, &config)?;
            let repo_id = insert_repo(&tx, &project_id, &repo, None)?;
            tx.execute(
                "INSERT INTO repo_hosts(repo_id, host_id, repo_path) VALUES (?1, ?2, ?3)",
                params![repo_id, host_id, repo.path],
            )?;
            let all = load_all(&tx)?;
            let project = all
                .iter()
                .find(|p| p.id == project_id)
                .cloned()
                .ok_or_else(|| CoreError::NotFound(format!("project {project_id}")))?;
            tx.commit()?;
            (project, all)
        };
        self.sink.emit(CoreEvent::ProjectsChanged(all));
        Ok(project)
    }

    pub(crate) fn attach_repo(
        &self,
        hosts: &HostService,
        worktrees: &Mutex<()>,
        input: AttachRepoInput,
    ) -> Result<Project> {
        self.attach_repo_with_probe(hosts, worktrees, input, remote::probe_remote_repo)
    }

    fn attach_repo_with_probe(
        &self,
        hosts: &HostService,
        worktrees: &Mutex<()>,
        input: AttachRepoInput,
        probe: impl FnOnce(&Host, &str) -> Result<ScannedRepo>,
    ) -> Result<Project> {
        let AttachRepoInput {
            project_id,
            host_id,
            path,
        } = input;
        require_repo_project(&self.get(&project_id)?)?;
        let host = hosts.get(&host_id)?;
        let local = host.kind == HostKind::Local;
        let repo = if local {
            probe_local_repo(&path)?
        } else {
            probe(&host, &path)?
        };
        self.edit_repositories(worktrees, &project_id, |tx, project| {
            require_repo_project(project)?;
            remote::ensure_host_unchanged(tx, &host)?;
            if local {
                ensure_local_location_free(tx, &repo.path, None)?;
            } else {
                remote::ensure_location_free(tx, &host_id, &repo.path, None)?;
            }
            if project.kind == ProjectKind::Repo {
                ensure_anchor_change_allowed(project)?;
                tx.execute(
                    "UPDATE projects SET kind = 'group', root_path = NULL WHERE id = ?1",
                    [&project_id],
                )?;
            }
            let id = insert_repo(tx, &project_id, &repo, local.then_some(repo.path.as_str()))?;
            if !local {
                tx.execute(
                    "INSERT INTO repo_hosts(repo_id, host_id, repo_path) VALUES (?1, ?2, ?3)",
                    params![id, host_id, repo.path],
                )?;
            }
            Ok(())
        })
    }

    pub(crate) fn detach_repo(
        &self,
        worktrees: &Mutex<()>,
        project_id: &str,
        repo_id: &str,
    ) -> Result<Project> {
        self.edit_repositories(worktrees, project_id, |tx, project| {
            repo_in_project(project, repo_id)?;
            if project.repos.len() == 1 {
                return Err(CoreError::coded(
                    ErrorCode::LastRepository,
                    "Remove the project to detach its last repository",
                ));
            }
            ensure_repo_unused(tx, repo_id, false)?;
            tx.execute("DELETE FROM repos WHERE id = ?1", [repo_id])?;
            Ok(())
        })
    }

    pub(crate) fn set_local_repo_path(
        &self,
        worktrees: &Mutex<()>,
        project_id: &str,
        repo_id: &str,
        path: Option<&str>,
    ) -> Result<Project> {
        repo_in_project(&self.get(project_id)?, repo_id)?;
        let path = path
            .map(probe_local_repo)
            .transpose()?
            .map(|repo| repo.path);
        self.edit_repositories(worktrees, project_id, |tx, project| {
            let current = repo_in_project(project, repo_id)?;
            if current.path.as_deref().map(path_key) == path.as_deref().map(path_key) {
                return Ok(());
            }
            if let Some(path) = &path {
                ensure_local_location_free(tx, path, Some(repo_id))?;
            } else {
                remote::ensure_other_location(tx, repo_id, None)?;
            }
            ensure_repo_unused(tx, repo_id, true)?;
            if project.kind == ProjectKind::Repo {
                ensure_anchor_change_allowed(project)?;
                tx.execute(
                    "UPDATE projects SET root_path = ?1 WHERE id = ?2",
                    params![path, project_id],
                )?;
            }
            tx.execute(
                "UPDATE repos SET path = ?1 WHERE id = ?2",
                params![path, repo_id],
            )?;
            Ok(())
        })
    }

    fn edit_repositories(
        &self,
        worktrees: &Mutex<()>,
        project_id: &str,
        edit: impl FnOnce(&Connection, &Project) -> Result<()>,
    ) -> Result<Project> {
        let (project, all) = {
            // Session creation rechecks the repository while holding this same reservation.
            let _reservation = worktrees
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut conn = self.db.conn();
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            edit(&tx, &load_project(&tx, project_id)?)?;
            let all = load_all(&tx)?;
            let project = all
                .iter()
                .find(|project| project.id == project_id)
                .cloned()
                .ok_or_else(|| CoreError::NotFound(format!("project {project_id}")))?;
            tx.commit()?;
            (project, all)
        };
        self.sink.emit(CoreEvent::ProjectsChanged(all));
        Ok(project)
    }

    /// Applies the patch (all of it or none) and returns the project. A rename keeps names unique ignoring
    /// case; the colour is a preset or a hex RGB value, stored as lower-case `#rrggbb`.
    pub fn update(&self, id: &str, patch: ProjectPatch) -> Result<Project> {
        {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let exists = tx.query_row("SELECT 1 FROM projects WHERE id = ?1", [id], |_| Ok(()));
            if exists.optional()?.is_none() {
                return Err(CoreError::NotFound(format!("project {id}")));
            }
            if let Some(name) = &patch.name {
                let name = name.trim();
                if name.is_empty() {
                    return Err(CoreError::coded(
                        ErrorCode::ProjectNameRequired,
                        "Project name is required",
                    ));
                }
                let mut stmt = tx.prepare("SELECT name FROM projects WHERE id != ?1")?;
                let others = stmt.query_map([id], |r| r.get::<_, String>(0))?;
                for other in others {
                    if other?.to_lowercase() == name.to_lowercase() {
                        return Err(name_taken(name));
                    }
                }
                drop(stmt);
                tx.execute(
                    "UPDATE projects SET name = ?1 WHERE id = ?2",
                    params![name, id],
                )?;
            }
            if let Some(color) = &patch.color {
                // "" is the explicit "no colour" (M20-T18); anything else is a 3- or 6-digit hex.
                let color = if color.is_empty() {
                    String::new()
                } else {
                    let hex = color.strip_prefix('#').unwrap_or(color);
                    if !matches!(hex.len(), 3 | 6) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                        return Err(CoreError::coded(
                            ErrorCode::UnknownProjectColor,
                            format!("Unknown project colour: {color}"),
                        ));
                    }
                    if hex.len() == 3 {
                        let expanded: String = hex.chars().flat_map(|c| [c, c]).collect();
                        format!("#{expanded}").to_ascii_lowercase()
                    } else {
                        format!("#{hex}").to_ascii_lowercase()
                    }
                };
                tx.execute(
                    "UPDATE projects SET color = ?1 WHERE id = ?2",
                    params![color, id],
                )?;
            }
            if let Some(hidden) = patch.hidden {
                tx.execute(
                    "UPDATE projects SET hidden = ?1 WHERE id = ?2",
                    params![hidden, id],
                )?;
            }
            if let Some(sort) = patch.sort {
                tx.execute(
                    "UPDATE projects SET sort = ?1 WHERE id = ?2",
                    params![sort, id],
                )?;
            }
            if let Some(config) = &patch.config {
                let mut config = config.clone();
                config.workflow = config.workflow.normalized()?;
                validate_branch_prefix(&config.branch_prefix)?;
                if let Some(pattern) = &config.ticket_pattern {
                    crate::ledger::ticket::validate_ticket_pattern(pattern)?;
                }
                if let Some(ledger) = &config.ledger {
                    let project = load_project(&tx, id)?;
                    crate::ledger::ticket::validate_ledger_path(
                        project.local_root()?,
                        &ledger.path,
                    )?;
                }
                let json = serde_json::to_string(&config).map_err(|e| {
                    CoreError::coded(
                        ErrorCode::ProjectConfigInvalid,
                        format!("project config: {e}"),
                    )
                })?;
                tx.execute(
                    "UPDATE projects SET config_json = ?1 WHERE id = ?2",
                    params![json, id],
                )?;
            }
            tx.commit()?;
        }
        self.announce()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| CoreError::NotFound(format!("project {id}")))
    }

    /// Removes the project from the app: the row goes and the foreign keys take its repos, worktrees,
    /// sessions, transcripts and queues with it. Nothing on disk is touched.
    pub fn remove(&self, id: &str) -> Result<()> {
        let lost_changed = self.remove_with(id, |_| Ok(()))?;
        self.announce_removal(lost_changed)
    }

    pub(crate) fn remove_with(
        &self,
        id: &str,
        prepare: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<()>,
    ) -> Result<bool> {
        let lost_changed = {
            let mut conn = self.db.conn();
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            prepare(&tx)?;
            let lost_changed = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE lost_reason IS NOT NULL
                   AND (project_id=?1 OR team_lead_id IN (SELECT id FROM sessions WHERE project_id=?1)))",
                [id],
                |row| row.get(0),
            )?;
            if tx.execute("DELETE FROM projects WHERE id = ?1", [id])? == 0 {
                return Err(CoreError::NotFound(format!("project {id}")));
            }
            crate::db::sessions::forget_deleted_team_budgets(&tx)?;
            tx.commit()?;
            lost_changed
        };
        Ok(lost_changed)
    }

    pub(crate) fn announce_removal(&self, lost_changed: bool) -> Result<()> {
        if lost_changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        self.announce()?;
        Ok(())
    }

    /// `git clone`s `url` into `dest_dir/<repo name>` and adds the clone as a Repo project. Nothing is
    /// cloned over an existing folder; a failed clone leaves no folder behind.
    ///
    /// The receiver is `&Arc<Self>` on purpose. `Core::projects` is an `Arc<ProjectService>`, and for a plain
    /// `&self` method `core.projects.clone(url, dir)` resolves to `Arc::clone` first and then fails on the
    /// argument count. The price: `.clone()` with no arguments on an `Arc<ProjectService>` names this method,
    /// so clone the `Arc` as `Arc::clone(&projects)`.
    pub fn clone(self: &Arc<Self>, url: &str, dest_dir: &Path) -> Result<Project> {
        let url = url.trim();
        let name = repo_name_from_url(url)
            .ok_or_else(|| CoreError::coded(ErrorCode::InvalidGitUrl, "Invalid Git URL"))?;
        ensure_name_free(&self.db.conn(), &name)?; // before the slow part
        let target = free_target(dest_dir, &name)?;
        git::run_git(dest_dir, &["clone", "--", url, &target.to_string_lossy()])
            .inspect_err(|_| discard(&target))?;
        self.add_created(&target)
    }

    /// Makes `parent_dir/<name>` a new Git repository (`git init -b main` plus an empty first commit)
    /// and adds it as a Repo project. A failure leaves no folder behind.
    pub fn create(&self, name: &str, parent_dir: &Path) -> Result<Project> {
        let name = name.trim();
        if !valid_project_name(name) {
            return Err(CoreError::coded(
                ErrorCode::InvalidProjectName,
                "Invalid project name",
            ));
        }
        ensure_name_free(&self.db.conn(), name)?;
        let target = free_target(parent_dir, name)?;
        git::run_git(&target, &["init", "-b", "main"])
            .and_then(|_| {
                // `-c`: a signing key the user configured for real work must not block this bootstrap commit
                git::run_git(
                    &target,
                    &[
                        "-c",
                        "commit.gpgsign=false",
                        "commit",
                        "--allow-empty",
                        "-m",
                        "Initial commit",
                    ],
                )
            })
            .inspect_err(|_| discard(&target))?;
        self.add_created(&target)
    }

    /// Adds a repo this call has just made; if that fails, the folder goes again.
    fn add_created(&self, target: &Path) -> Result<Project> {
        let added = self.add(AddProjectInput {
            path: target.to_string_lossy().into_owned(),
            mode: AddMode::Repo,
        });
        match added {
            Ok(mut projects) if !projects.is_empty() => Ok(projects.remove(0)),
            Ok(_) => Err(CoreError::coded(
                ErrorCode::ProjectAddEmpty,
                "No project was added",
            )),
            Err(e) => {
                discard(target);
                Err(e)
            }
        }
    }

    fn initial_config(&self) -> Result<String> {
        let settings =
            crate::settings::SettingsService::new(self.db.clone(), self.sink.clone()).get()?;
        validate_branch_prefix(&settings.default_branch_prefix)?;
        serde_json::to_string(&ProjectConfig {
            branch_prefix: settings.default_branch_prefix,
            ..ProjectConfig::default()
        })
        .map_err(|e| {
            CoreError::coded(
                ErrorCode::ProjectConfigInvalid,
                format!("project config: {e}"),
            )
        })
    }

    fn insert(&self, drafts: Vec<Draft>) -> Result<Vec<String>> {
        let config = self.initial_config()?;
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let sort = next_sort(&tx)?;
        let mut names: HashSet<String> = column(&tx, "SELECT name FROM projects")?
            .iter()
            .map(|n| n.to_lowercase())
            .collect();
        let mut paths: HashSet<String> =
            column(&tx, "SELECT path FROM repos WHERE path IS NOT NULL")?
                .iter()
                .map(|p| path_key(p))
                .collect();
        let mut ids = Vec::new();
        for (i, d) in drafts.into_iter().enumerate() {
            // The repo check comes first: adding the same folder twice should say so, not complain about the name.
            if let Some(r) = d.repos.iter().find(|r| !paths.insert(path_key(&r.path))) {
                return Err(CoreError::coded(
                    ErrorCode::RepositoryAlreadyAdded,
                    format!("Repository already added: {}", r.path),
                ));
            }
            if !names.insert(d.name.to_lowercase()) {
                return Err(name_taken(&d.name));
            }
            let id = insert_project(
                &tx,
                &d.name,
                Some(&d.root_path),
                d.kind,
                sort + i as i64,
                &config,
            )?;
            for r in &d.repos {
                insert_repo(&tx, &id, r, Some(&r.path))?;
            }
            ids.push(id);
        }
        tx.commit()?;
        Ok(ids)
    }

    /// Tells the UI the list changed; returns the new list.
    pub(crate) fn announce(&self) -> Result<Vec<Project>> {
        let all = self.list()?;
        self.sink.emit(CoreEvent::ProjectsChanged(all.clone()));
        Ok(all)
    }
}

fn require_repo_project(project: &Project) -> Result<()> {
    if project.kind == ProjectKind::Folder {
        return Err(CoreError::coded(
            ErrorCode::ProjectFolderOnly,
            "Folder projects cannot contain repositories",
        ));
    }
    Ok(())
}

fn repo_in_project<'a>(project: &'a Project, repo_id: &str) -> Result<&'a Repo> {
    require_repo_project(project)?;
    project
        .repos
        .iter()
        .find(|repo| repo.id == repo_id)
        .ok_or_else(|| CoreError::NotFound("repository in project".into()))
}

fn ensure_anchor_change_allowed(project: &Project) -> Result<()> {
    if project.config.ledger.is_some() {
        return Err(CoreError::Conflict(
            "Disable the project ledger before changing its local folder".into(),
        ));
    }
    Ok(())
}

fn ensure_repo_unused(conn: &Connection, repo_id: &str, local_only: bool) -> Result<()> {
    // A pending deletion's persisted identity includes the local repo path, even for a remote worktree.
    let in_use: bool = conn.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM worktrees WHERE repo_id = ?1 AND (NOT ?2 OR remote_repo_path IS NULL)
         ) OR EXISTS (
            SELECT 1 FROM deletion_journal WHERE stage != 'RowsRemoved'
              AND CASE WHEN json_valid(identity) THEN json_extract(identity, '$[4].repo_id') END = ?1
         )",
        params![repo_id, local_only],
        |row| row.get(0),
    )?;
    if in_use {
        return Err(CoreError::coded(
            ErrorCode::RepositoryInUse,
            "This repository is used by a worktree or a pending deletion",
        ));
    }
    Ok(())
}

fn probe_local_repo(path: &str) -> Result<ScannedRepo> {
    let path = Path::new(path);
    let invalid = || {
        CoreError::coded(
            ErrorCode::NotGitRepository,
            "Choose the root of a Git repository",
        )
    };
    if !path.is_absolute() || !git::is_repo(path) {
        return Err(invalid());
    }
    let location = git::run_git(
        path,
        &["rev-parse", "--is-inside-work-tree", "--show-prefix"],
    )
    .map_err(|error| match error {
        git::GitError::Missing => error.into(),
        _ => invalid(),
    })?;
    // At the checkout root Git reports true and an empty prefix, regardless of how the path was spelled.
    if location.trim_end_matches(['\r', '\n']) != "true" {
        return Err(invalid());
    }
    scanned_repo(&std::path::absolute(path)?)
}

fn ensure_local_location_free(
    conn: &Connection,
    path: &str,
    except_repo_id: Option<&str>,
) -> Result<()> {
    let mut stmt =
        conn.prepare("SELECT path FROM repos WHERE path IS NOT NULL AND id IS NOT ?1")?;
    let paths = stmt.query_map([except_repo_id], |row| row.get::<_, String>(0))?;
    let key = path_key(path);
    for saved in paths {
        if path_key(&saved?) == key {
            return Err(remote::location_taken());
        }
    }
    Ok(())
}

/// What one `add` creates, worked out from the scan and the mode before the database is touched.
struct Draft {
    name: String,
    root_path: String,
    kind: ProjectKind,
    repos: Vec<ScannedRepo>,
}

fn drafts(scan: ScanResult, mode: AddMode) -> Result<Vec<Draft>> {
    let path = scan.path.clone();
    match (mode, scan.kind) {
        (AddMode::Repo, ScanKind::Repo) => {
            let repo = scan.repos.into_iter().next().ok_or_else(|| {
                CoreError::coded(
                    ErrorCode::NotGitRepository,
                    format!("Not a Git repository: {path}"),
                )
            })?;
            Ok(vec![Draft {
                name: repo.name.clone(),
                root_path: repo.path.clone(),
                kind: ProjectKind::Repo,
                repos: vec![repo],
            }])
        }
        (AddMode::Repo, _) => Err(CoreError::coded(
            ErrorCode::NotSingleGitRepository,
            format!("Not a single Git repository: {path}"),
        )),
        (AddMode::Group, ScanKind::MultiRepo) => Ok(vec![Draft {
            name: scan.name,
            root_path: scan.path,
            kind: ProjectKind::Group,
            repos: scan.repos,
        }]),
        (AddMode::Separate, ScanKind::MultiRepo) => Ok(scan
            .repos
            .into_iter()
            .map(|r| Draft {
                name: r.name.clone(),
                root_path: r.path.clone(),
                kind: ProjectKind::Repo,
                repos: vec![r],
            })
            .collect()),
        (AddMode::Group | AddMode::Separate, _) => Err(CoreError::coded(
            ErrorCode::NotMultiGitRepository,
            format!("Not a folder with several Git repositories: {path}"),
        )),
        (AddMode::Folder, _) => Ok(vec![Draft {
            name: scan.name,
            root_path: scan.path,
            kind: ProjectKind::Folder,
            repos: Vec::new(),
        }]),
    }
}

/// The repository name a Git URL or local path ends in: `https://h/org/repo.git`, `https://h/org/repo/`,
/// `git@h:org/repo.git` and `C:\code\repo` all give `repo`. `None` when nothing is left.
pub fn repo_name_from_url(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches(['/', '\\']);
    let last = url.rsplit(['/', ':', '\\']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty()).then(|| name.to_string())
}

/// A folder name Windows accepts and a project can be called: not empty, none of `<>:"/\|?*`
/// or control characters, not ending in a dot.
fn valid_project_name(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
}

/// Exclusively claims `parent/name` for this call: `parent` must exist, the folder must not.
fn free_target(parent: &Path, name: &str) -> Result<PathBuf> {
    if !parent.is_dir() {
        return Err(CoreError::coded(
            ErrorCode::FolderMissing,
            format!("Folder does not exist: {}", parent.display()),
        ));
    }
    let target = parent.join(name);
    std::fs::create_dir(&target).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            CoreError::coded(
                ErrorCode::FolderExists,
                format!("Folder already exists: {}", target.display()),
            )
        } else {
            error.into()
        }
    })?;
    Ok(target)
}

/// Removes a folder this call created (best effort); never used on anything the user had.
fn discard(created: &Path) {
    if created.exists() {
        if let Err(e) = std::fs::remove_dir_all(created) {
            tracing::warn!("could not remove {}: {e}", created.display());
        }
    }
}

fn name_taken(name: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::ProjectNameTaken,
        format!("A project named \"{name}\" already exists"),
    )
}

fn ensure_name_free(conn: &Connection, name: &str) -> Result<()> {
    let key = name.to_lowercase();
    let taken = column(conn, "SELECT name FROM projects")?;
    if taken.iter().any(|n| n.to_lowercase() == key) {
        return Err(name_taken(name));
    }
    Ok(())
}

fn next_sort(conn: &Connection) -> Result<i64> {
    let max_sort: i64 =
        conn.query_row("SELECT COALESCE(MAX(sort), -1) FROM projects", [], |row| {
            row.get(0)
        })?;
    Ok(max_sort + 1)
}

fn insert_project(
    conn: &Connection,
    name: &str,
    root_path: Option<&str>,
    kind: ProjectKind,
    sort: i64,
    config: &str,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO projects(id, name, root_path, kind, color, hidden, sort, config_json, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8)",
        params![
            id,
            name,
            root_path,
            kind_to_db(kind),
            // A new project has no colour; the user picks one later (M20-T18).
            "",
            sort,
            config,
            now_rfc3339(),
        ],
    )?;
    Ok(id)
}

fn insert_repo(
    conn: &Connection,
    project_id: &str,
    repo: &ScannedRepo,
    local_path: Option<&str>,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO repos(id, project_id, name, path, default_branch) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, project_id, repo.name, local_path, repo.default_branch],
    )?;
    Ok(id)
}

/// A path as a comparison key: separators and trailing slash normalised, case folded on Windows.
fn path_key(path: &str) -> String {
    let normalized: PathBuf = Path::new(path).components().collect();
    let key = normalized.to_string_lossy().into_owned();
    if cfg!(windows) {
        key.to_lowercase()
    } else {
        key
    }
}

fn column(conn: &Connection, sql: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn kind_to_db(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Repo => "repo",
        ProjectKind::Group => "group",
        ProjectKind::Folder => "folder",
    }
}

fn kind_from_db(kind: &str) -> Result<ProjectKind> {
    match kind {
        "repo" => Ok(ProjectKind::Repo),
        "group" => Ok(ProjectKind::Group),
        "folder" => Ok(ProjectKind::Folder),
        other => Err(CoreError::coded(
            ErrorCode::UnknownProjectKind,
            format!("unknown project kind {other:?}"),
        )),
    }
}

fn load_project(conn: &Connection, id: &str) -> Result<Project> {
    load_all(conn)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| CoreError::NotFound(format!("project {id}")))
}
fn load_all(conn: &Connection) -> Result<Vec<Project>> {
    let mut repos: HashMap<String, Vec<Repo>> = HashMap::new();
    let mut stmt = conn
        .prepare("SELECT id, project_id, name, path, default_branch FROM repos ORDER BY rowid")?;
    let rows = stmt.query_map([], |r| {
        Ok(Repo {
            id: r.get(0)?,
            project_id: r.get(1)?,
            name: r.get(2)?,
            path: r.get(3)?,
            default_branch: r.get(4)?,
        })
    })?;
    for repo in rows {
        let repo = repo?;
        repos.entry(repo.project_id.clone()).or_default().push(repo);
    }
    let mut stmt = conn.prepare(
        "SELECT id, name, root_path, kind, color, hidden, sort, config_json \
         FROM projects ORDER BY sort, created_at, rowid",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, bool>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, String>(7)?,
        ))
    })?;
    let mut projects = Vec::new();
    for row in rows {
        let (id, name, root_path, kind, color, hidden, sort, config_json) = row?;
        // A config this build cannot read (written by a newer one) must not hide the project.
        let config = serde_json::from_str(&config_json).unwrap_or_else(|e| {
            tracing::warn!("project {name:?}: unreadable config, using defaults: {e}");
            ProjectConfig::default()
        });
        projects.push(Project {
            repos: repos.remove(&id).unwrap_or_default(),
            id,
            name,
            root_path,
            kind: kind_from_db(&kind)?,
            color,
            hidden,
            sort,
            config,
        });
    }
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{NullSink, RecordingSink};
    use crate::model::{BranchPrefix, CreateSessionInput, HostPatch, LedgerConfig, SettingsPatch};
    use crate::sessions::{hooks::worktree::remote_context, runtime::NoopRuntime};
    use crate::settings::SettingsService;
    use crate::testing::{temp_dir, TestRepo};
    use crate::Core;
    use std::cell::Cell;
    use std::sync::Barrier;

    fn remote_host(hosts: &HostService, alias: &str) -> Host {
        let host = hosts.add_ssh(alias).unwrap();
        hosts
            .update(
                &host.id,
                HostPatch {
                    work_root: Some(Some("/fixture/work".into())),
                    ..HostPatch::default()
                },
            )
            .unwrap()
    }

    fn scripted_probe(_host: &Host, path: &str) -> Result<ScannedRepo> {
        let path = git::posix_path(path)?;
        Ok(ScannedRepo {
            name: path.rsplit('/').next().unwrap().into(),
            path,
            default_branch: "trunk".into(),
        })
    }

    fn attach_remote(core: &Core, project_id: &str, host_id: &str, path: &str) -> Result<Project> {
        core.projects.attach_repo_with_probe(
            &core.hosts,
            &core.sessions.worktrees,
            AttachRepoInput {
                project_id: project_id.into(),
                host_id: host_id.into(),
                path: path.into(),
            },
            scripted_probe,
        )
    }

    fn local_project(core: &Core, repo: &TestRepo) -> Project {
        core.projects
            .add(AddProjectInput {
                path: repo.path.to_str().unwrap().into(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0)
    }

    fn second_checkout() -> TestRepo {
        let mut repo = TestRepo::new();
        let renamed = repo.dir.path().join("other");
        std::fs::rename(&repo.path, &renamed).unwrap();
        repo.path = renamed;
        repo
    }

    fn remote_project(core: &Core, host: &Host) -> Project {
        core.projects
            .add_remote_with_probe(
                &core.hosts,
                "Remote",
                &host.id,
                "/fixture/one",
                scripted_probe,
            )
            .unwrap()
    }

    fn error_name<T: std::fmt::Debug>(result: Result<T>) -> serde_json::Value {
        serde_json::to_value(result.unwrap_err().code()).unwrap()
    }

    #[test]
    fn detach_one_keeps_siblings() {
        let first = TestRepo::new();
        let second = second_checkout();
        let data = temp_dir();
        let sink = RecordingSink::new();
        let core =
            Core::open_with_runtime(data.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
        let original = local_project(&core, &first);
        let original_repo = &original.repos[0];
        assert_eq!(
            error_name(core.project_detach_repo(&original.id, &original_repo.id)),
            "last_repository"
        );
        assert_eq!(core.projects.get(&original.id).unwrap(), original);

        let host = remote_host(&core.hosts, "membership");
        let mut config = original.config.clone();
        config.ledger = Some(LedgerConfig {
            path: "ledger.md".into(),
            template: "Ledger".into(),
        });
        let with_ledger = core
            .projects
            .update(
                &original.id,
                ProjectPatch {
                    config: Some(config),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            error_name(attach_remote(&core, &original.id, &host.id, "/fixture/one")),
            "conflict"
        );
        assert_eq!(core.projects.get(&original.id).unwrap(), with_ledger);
        core.projects
            .update(
                &original.id,
                ProjectPatch {
                    config: Some(original.config.clone()),
                    ..Default::default()
                },
            )
            .unwrap();

        let project = attach_remote(&core, &original.id, &host.id, "/fixture/one").unwrap();
        assert_eq!(project.kind, ProjectKind::Group);
        assert_eq!(project.root_path, None);
        assert_eq!(project.repos[0], *original_repo);
        let remote = &project.repos[1];
        let other = local_project(&core, &second);
        let count = sink.events().len();
        assert_eq!(
            error_name(core.project_detach_repo(&project.id, &other.repos[0].id)),
            "not_found"
        );
        assert_eq!(
            error_name(attach_remote(&core, &other.id, &host.id, "/fixture//one/")),
            "repository_location_taken"
        );
        assert_eq!(core.projects.get(&other.id).unwrap(), other);
        assert_eq!(sink.events().len(), count);
        let after = core
            .project_detach_repo(&project.id, &original_repo.id)
            .unwrap();
        assert_eq!(after.kind, ProjectKind::Group);
        assert_eq!(after.repos.as_slice(), std::slice::from_ref(remote));
        assert_eq!(after.config, original.config);
        assert_eq!(after.sort, original.sort);
        assert_eq!(
            core.hosts
                .repo_path(&remote.id, &host.id)
                .unwrap()
                .as_deref(),
            Some("/fixture/one")
        );
        assert!(first.path.join(".git").exists());
        assert!(second.path.join(".git").exists());
        assert_eq!(sink.events().len(), count + 1);
        assert!(
            matches!(sink.events().last(), Some(CoreEvent::ProjectsChanged(projects)) if projects.contains(&after))
        );

        let reattached = core
            .project_attach_repo(AttachRepoInput {
                project_id: after.id.clone(),
                host_id: "local".into(),
                path: first.path.to_str().unwrap().into(),
            })
            .unwrap();
        assert_eq!(reattached.root_path, None);
        assert_eq!(reattached.repos[0], *remote);
        let local = &reattached.repos[1];
        assert_ne!(local.id, original_repo.id);
        assert_eq!(local.local_path().unwrap(), first.path);
        assert_eq!(
            error_name(core.project_set_local_repo_path(&reattached.id, &local.id, None)),
            "last_location"
        );
        assert_eq!(core.projects.get(&reattached.id).unwrap(), reattached);
    }

    #[test]
    fn detach_keeps_pending_deletion_ownership() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let projects = ProjectService::new(db.clone(), RecordingSink::new());
        let hosts = HostService::new(db.clone());
        let primary = remote_host(&hosts, "primary");
        let secondary = remote_host(&hosts, "secondary");
        let path = "/fixture/shared";
        let project = projects
            .add_remote_with_probe(&hosts, "Remote", &primary.id, path, scripted_probe)
            .unwrap();
        let reservation = Mutex::new(());
        let group = projects
            .attach_repo_with_probe(
                &hosts,
                &reservation,
                AttachRepoInput {
                    project_id: project.id.clone(),
                    host_id: secondary.id.clone(),
                    path: path.into(),
                },
                scripted_probe,
            )
            .unwrap();
        let repo = &group.repos[1];
        let identity = serde_json::json!([
            group.id, "created", secondary.id, "/fixture/work/ac-wt-secondary",
            { "repo_id": repo.id }, null, path, false
        ]);
        db.conn().execute(
            "INSERT INTO deletion_journal(id, session_id, delete_branch, stage, worktree_path, identity, local_files)
             VALUES ('journal', 'session', 1, 'FilesRemoved', '/fixture/work/ac-wt-secondary', ?1, '[]')",
            [identity.to_string()],
        ).unwrap();
        assert_eq!(
            error_name(projects.detach_repo(&reservation, &group.id, &repo.id)),
            "repository_in_use"
        );
        assert_eq!(projects.get(&group.id).unwrap(), group);
        db.conn()
            .execute("UPDATE deletion_journal SET stage = 'RowsRemoved'", [])
            .unwrap();
        let updated = projects
            .detach_repo(&reservation, &group.id, &repo.id)
            .unwrap();
        assert_eq!(updated.repos, project.repos);
        assert_eq!(hosts.repo_path(&repo.id, &secondary.id).unwrap(), None);
        assert_eq!(
            hosts
                .repo_path(&updated.repos[0].id, &primary.id)
                .unwrap()
                .as_deref(),
            Some(path)
        );
    }

    #[test]
    fn last_location_is_guarded() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let projects = ProjectService::new(db.clone(), RecordingSink::new());
        let hosts = HostService::new(db);
        let host = remote_host(&hosts, "last-location");
        let saved = projects
            .add_remote_with_probe(&hosts, "Remote", &host.id, "/fixture/one", scripted_probe)
            .unwrap();
        let repo = &saved.repos[0];
        hosts
            .update(
                &host.id,
                HostPatch {
                    enabled: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        let result = hosts.set_repo_path(&repo.id, &host.id, None);
        assert!(result.is_err(), "unlinking the only location must fail");
        assert_eq!(error_name(result), "last_location");
        assert_eq!(
            hosts.repo_path(&repo.id, &host.id).unwrap().as_deref(),
            Some("/fixture/one")
        );
        assert_eq!(projects.get(&saved.id).unwrap(), saved);
    }

    #[test]
    fn mixed_repo_routes_by_host() {
        let local = TestRepo::new();
        let other_local = second_checkout();
        let data = temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        let project = local_project(&core, &local);
        let other = local_project(&core, &other_local);
        let repo = &project.repos[0];
        // Docker mappings can be configured without opening a remote connection.
        let mapping_host = core.hosts.add_docker("mixed-copy").unwrap();
        core.hosts
            .update(
                &mapping_host.id,
                HostPatch {
                    work_root: Some(Some("/fixture/work".into())),
                    ..Default::default()
                },
            )
            .unwrap();
        let path = "/fixture/shared";
        core.hosts
            .set_repo_path(&repo.id, &mapping_host.id, Some(path))
            .unwrap();
        assert!(remote_context(&core.sessions, Some(repo), "local")
            .unwrap()
            .is_none());
        assert_eq!(repo.local_path().unwrap(), local.path);
        let (_, actual) = remote_context(&core.sessions, Some(repo), &mapping_host.id)
            .unwrap()
            .unwrap();
        assert_eq!(actual, path);
        let duplicate = core.hosts.set_repo_path(
            &other.repos[0].id,
            &mapping_host.id,
            Some("/fixture//shared/"),
        );
        assert!(
            duplicate.is_err(),
            "a new host pair must not steal a used location"
        );
        assert_eq!(error_name(duplicate), "repository_location_taken");
        assert_eq!(
            core.hosts
                .repo_path(&other.repos[0].id, &mapping_host.id)
                .unwrap(),
            None
        );
        core.hosts
            .update(
                &mapping_host.id,
                HostPatch {
                    enabled: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        core.hosts
            .set_repo_path(&repo.id, &mapping_host.id, None)
            .unwrap();
        assert_eq!(core.projects.get(&project.id).unwrap(), project);
    }

    #[test]
    fn local_repo_probe_accepts_an_alias_of_the_root() {
        let repo = TestRepo::new();
        let alias = repo.dir.path().join("checkout-alias");
        crate::testing::dir_link(&repo.path, &alias);
        std::fs::create_dir_all(alias.join("subdir").join(".git")).unwrap();

        let scanned = probe_local_repo(alias.to_str().unwrap()).unwrap();
        assert_eq!(Path::new(&scanned.path), alias);
        assert_eq!(
            probe_local_repo(alias.join("subdir").to_str().unwrap())
                .unwrap_err()
                .code(),
            ErrorCode::NotGitRepository
        );
    }

    #[test]
    fn local_copy_joins_remote_first_repo() {
        let local = TestRepo::new();
        let data = temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        let host = remote_host(&core.hosts, "local-copy");
        let original = remote_project(&core, &host);
        let repo_id = &original.repos[0].id;
        let subdir = local.path.join("subdir");
        std::fs::create_dir(&subdir).unwrap();
        assert_eq!(
            error_name(core.project_set_local_repo_path(&original.id, repo_id, subdir.to_str())),
            "not_git_repository"
        );
        assert_eq!(core.projects.get(&original.id).unwrap(), original);

        let result = core.project_set_local_repo_path(&original.id, repo_id, local.path.to_str());
        assert!(
            result.is_ok(),
            "the local copy must join the existing repo id: {result:?}"
        );
        let mapped = result.unwrap();
        assert_eq!(mapped.repos.len(), 1);
        let repo = &mapped.repos[0];
        assert_eq!(&repo.id, repo_id);
        assert_eq!(repo.local_path().unwrap(), local.path);
        assert_eq!(
            remote_context(&core.sessions, Some(repo), &host.id)
                .unwrap()
                .unwrap()
                .1,
            "/fixture/one"
        );
        let session = core
            .create_session(CreateSessionInput {
                project_id: original.id.clone(),
                repo_id: Some(repo.id.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            error_name(core.project_set_local_repo_path(&original.id, repo_id, None)),
            "repository_in_use"
        );
        assert_eq!(core.projects.get(&original.id).unwrap(), mapped);
        assert!(Path::new(&session.cwd).is_dir());
    }

    #[test]
    fn detach_races_create() {
        let local = TestRepo::new();
        let sibling = TestRepo::new();
        std::fs::rename(&sibling.path, local.dir.path().join("sibling")).unwrap();
        let data = temp_dir();
        let core =
            Core::open_with_runtime(data.path(), RecordingSink::new(), Arc::new(NoopRuntime))
                .unwrap();
        let project = core
            .projects
            .add(AddProjectInput {
                path: local.dir.path().to_str().unwrap().into(),
                mode: AddMode::Group,
            })
            .unwrap()
            .remove(0);
        let repo = &project.repos[0];
        let barrier = Barrier::new(2);
        let (created, detached) = std::thread::scope(|scope| {
            let create = scope.spawn(|| {
                barrier.wait();
                core.create_session(CreateSessionInput {
                    project_id: project.id.clone(),
                    repo_id: Some(repo.id.clone()),
                    ..Default::default()
                })
            });
            barrier.wait();
            let detach = core.project_detach_repo(&project.id, &repo.id);
            (create.join().unwrap(), detach)
        });
        if let Ok(session) = created {
            assert_eq!(error_name(detached), "repository_in_use");
            assert_eq!(core.projects.get(&project.id).unwrap(), project);
            assert!(Path::new(&session.cwd).is_dir());
            assert_eq!(
                error_name(core.project_detach_repo(&project.id, &repo.id)),
                "repository_in_use"
            );
        } else {
            assert_eq!(error_name(created), "not_found");
            let detached = detached.unwrap();
            assert_eq!(detached.repos, &project.repos[1..]);
            assert_eq!(detached.root_path, project.root_path);
            assert!(core.sessions.list().unwrap().is_empty());
            assert_eq!(
                git::run_git(&local.path, &["worktree", "list", "--porcelain"])
                    .unwrap()
                    .matches("worktree ")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn first_remote_project() {
        let dir = crate::testing::temp_dir();
        let db_path = dir.path().join("projects.db");
        let sink = RecordingSink::new();
        let probes = Cell::new(0);
        let (project, host) = {
            let db = Arc::new(Db::open(&db_path).unwrap());
            let prefix = BranchPrefix::Custom("team".into());
            SettingsService::new(db.clone(), Arc::new(NullSink))
                .set(SettingsPatch {
                    default_branch_prefix: Some(prefix.clone()),
                    ..SettingsPatch::default()
                })
                .unwrap();
            let projects = ProjectService::new(db.clone(), sink.clone());
            let hosts = HostService::new(db);
            let host = remote_host(&hosts, "fixture");
            assert!(projects.list().unwrap().is_empty());
            let project = projects
                .add_remote_with_probe(
                    &hosts,
                    "  Remote project  ",
                    &host.id,
                    "/fixture//./Mã nguồn/",
                    |candidate, path| {
                        assert_eq!(candidate, &host);
                        probes.set(probes.get() + 1);
                        scripted_probe(candidate, path)
                    },
                )
                .expect("registration should create the first remote project");
            assert_eq!(project.name, "Remote project");
            assert_eq!(project.root_path, None);
            assert_eq!(project.kind, ProjectKind::Repo);
            assert_eq!(project.sort, 0);
            assert_eq!(project.color, "");
            assert!(!project.hidden);
            assert_eq!(project.config.branch_prefix, prefix);
            let [repo] = project.repos.as_slice() else {
                panic!("expected one repo");
            };
            assert_eq!(repo.project_id, project.id);
            assert_eq!(repo.path, None);
            assert_eq!(repo.name, "Mã nguồn");
            assert_eq!(repo.default_branch, "trunk");
            assert!(
                matches!(sink.events().as_slice(), [CoreEvent::ProjectsChanged(all)] if all == std::slice::from_ref(&project))
            );
            assert_eq!(
                hosts.remove(&host.id).unwrap_err().code(),
                ErrorCode::HostInUse
            );
            hosts
                .update(
                    &host.id,
                    HostPatch {
                        enabled: Some(false),
                        ..HostPatch::default()
                    },
                )
                .unwrap();
            (project, host)
        };

        let db = Arc::new(Db::open(&db_path).unwrap());
        let projects = ProjectService::new(db.clone(), sink.clone());
        let hosts = HostService::new(db);
        assert_eq!(
            projects.list().unwrap().as_slice(),
            std::slice::from_ref(&project)
        );
        assert_eq!(
            hosts
                .repo_path(&project.repos[0].id, &host.id)
                .unwrap()
                .as_deref(),
            Some("/fixture/Mã nguồn")
        );
        assert_eq!(probes.get(), 1, "reopening and listing must not probe");
        assert_eq!(sink.events().len(), 1);
    }

    #[test]
    fn host_removed_after_probe() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let sink = RecordingSink::new();
        let projects = ProjectService::new(db.clone(), sink.clone());
        let hosts = HostService::new(db.clone());
        let host = remote_host(&hosts, "fixture");
        let error = projects
            .add_remote_with_probe(&hosts, "Remote", &host.id, "/fixture/repo", |host, path| {
                let result = scripted_probe(host, path)?;
                hosts.remove(&host.id).unwrap();
                Ok(result)
            })
            .unwrap_err();
        assert_eq!(
            error.code(),
            ErrorCode::NotFound,
            "a removed host must abort registration"
        );
        assert_eq!(hosts.get(&host.id).unwrap_err().code(), ErrorCode::NotFound);
        assert_remote_rows(&db, 0);
        assert!(sink.events().is_empty());
    }

    #[test]
    fn host_settings_changed_after_probe() {
        for update in [
            "UPDATE hosts SET enabled = 0 WHERE id = ?1",
            "UPDATE hosts SET work_root = '/fixture/other' WHERE id = ?1",
            "UPDATE hosts SET target = 'other-fixture' WHERE id = ?1",
        ] {
            let db = Arc::new(Db::open_in_memory().unwrap());
            let sink = RecordingSink::new();
            let projects = ProjectService::new(db.clone(), sink.clone());
            let hosts = HostService::new(db.clone());
            let host = remote_host(&hosts, "fixture");
            let error = projects
                .add_remote_with_probe(&hosts, "Remote", &host.id, "/fixture/repo", |host, path| {
                    let result = scripted_probe(host, path)?;
                    db.conn().execute(update, [&host.id])?;
                    Ok(result)
                })
                .unwrap_err();
            assert_eq!(error.code(), ErrorCode::HostUnreachable, "{update}");
            assert_remote_rows(&db, 0);
            assert!(sink.events().is_empty());
        }
    }

    #[test]
    fn concurrent_remote_location_has_one_project() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let sink = RecordingSink::new();
        let projects = ProjectService::new(db.clone(), sink.clone());
        let hosts = HostService::new(db.clone());
        let host = remote_host(&hosts, "fixture");
        let barrier = Barrier::new(2);
        let results = std::thread::scope(|scope| {
            let add = |name, path| {
                projects.add_remote_with_probe(&hosts, name, &host.id, path, |host, path| {
                    let result = scripted_probe(host, path);
                    barrier.wait();
                    result
                })
            };
            let a = scope.spawn(move || add("One", "/fixture/Repo"));
            let b = scope.spawn(move || add("Two", "/fixture//./Repo/"));
            [a.join().unwrap(), b.join().unwrap()]
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        let error = results.iter().find_map(|r| r.as_ref().err()).unwrap();
        assert!(crate::error::ipc_error(error).starts_with("[repository_location_taken] "));
        assert_remote_rows(&db, 1);
        assert_eq!(sink.events().len(), 1);

        db.conn()
            .execute("UPDATE repo_hosts SET repo_path = '/fixture//./Repo/'", [])
            .unwrap();
        let error = projects
            .add_remote_with_probe(&hosts, "Legacy", &host.id, "/fixture/Repo", scripted_probe)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::RepositoryLocationTaken);

        projects
            .add_remote_with_probe(&hosts, "Three", &host.id, "/fixture/repo", scripted_probe)
            .unwrap();
        let other_host = remote_host(&hosts, "other-fixture");
        projects
            .add_remote_with_probe(
                &hosts,
                "Four",
                &other_host.id,
                "/fixture/Repo",
                scripted_probe,
            )
            .unwrap();
        assert_remote_rows(&db, 3);
    }

    #[test]
    fn remote_mapping_insert_failure_rolls_back_project_and_repo() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let sink = RecordingSink::new();
        let projects = ProjectService::new(db.clone(), sink.clone());
        let hosts = HostService::new(db.clone());
        let host = remote_host(&hosts, "fixture");
        db.conn()
            .execute_batch(
                "CREATE TRIGGER fail_mapping BEFORE INSERT ON repo_hosts
                 BEGIN SELECT RAISE(ABORT, 'fixture rejected third insert'); END;",
            )
            .unwrap();
        let error = projects
            .add_remote_with_probe(&hosts, "Remote", &host.id, "/fixture/repo", scripted_probe)
            .unwrap_err();
        assert!(
            error.to_string().contains("fixture rejected third insert"),
            "{error}"
        );
        assert_remote_rows(&db, 0);
        assert!(sink.events().is_empty());
        hosts.remove(&host.id).unwrap();
    }

    fn assert_remote_rows(db: &Db, expected: i64) {
        let conn = db.conn();
        for table in ["projects", "repos", "repo_hosts"] {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, expected, "{table}");
        }
    }

    // S-GL-13
    #[test]
    fn duplicate_name_is_project_name_taken() {
        let error = name_taken("Example");
        assert_eq!(error.code(), crate::error::ErrorCode::ProjectNameTaken);
        assert_eq!(
            error.to_string(),
            "A project named \"Example\" already exists"
        );
    }

    // S-AP-3
    #[test]
    fn safety_free_target_claims_directory_before_returning() {
        let parent = crate::testing::temp_dir();
        let target = free_target(parent.path(), "repo").unwrap();
        assert!(
            target.is_dir(),
            "the clone target must already be owned by this call"
        );
        std::fs::write(target.join("keep.txt"), "winner").unwrap();
        assert!(matches!(
            free_target(parent.path(), "repo"),
            Err(CoreError::Coded {
                code: ErrorCode::FolderExists,
                ..
            })
        ));
        assert_eq!(
            std::fs::read_to_string(target.join("keep.txt")).unwrap(),
            "winner"
        );
    }

    // S-AP-3
    #[test]
    fn safety_concurrent_target_claims_have_only_one_owner() {
        let parent = crate::testing::temp_dir();
        let barrier = std::sync::Barrier::new(2);
        let results = std::thread::scope(|scope| {
            let claim = || {
                barrier.wait();
                free_target(parent.path(), "repo")
            };
            let first = scope.spawn(claim);
            let second = scope.spawn(claim);
            [first.join().unwrap(), second.join().unwrap()]
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter(|r| matches!(
                    r,
                    Err(CoreError::Coded {
                        code: ErrorCode::FolderExists,
                        ..
                    })
                ))
                .count(),
            1
        );
    }
}
