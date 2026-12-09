//! S-SW-6, 7: `brief_input`, the transcript and git facts of a brief (M15-T05).
use std::path::Path;

use super::brief::{BriefInput, GitFacts};
use super::model::SwitchTarget;
use crate::db::agent_switch::{parked, Parked};
use crate::model::{Account, AgentKind, GitFileStatus, Provider, Session};
use crate::{Core, CoreError, Result};

/// Where a switch to a target goes on (S-SW-1).
pub(crate) struct Destination {
    /// `None`: System default.
    pub account: Option<Account>,
    /// The account's key in `session_conversations`: its id, or "" for System default.
    pub key: String,
    /// The target's own parked conversation under that account.
    pub parked: Option<Parked>,
    /// The target agent's last parked conversation under any account: its mode is the one restored (S-SW-10).
    pub last: Option<Parked>,
}

impl Destination {
    /// The seq the target left its own conversation at, when it resumes it (S-SW-7).
    pub fn resume_since(&self) -> Option<i64> {
        self.parked
            .as_ref()
            .filter(|row| row.agent_ref.is_some())
            .map(|row| row.left_seq)
    }
}

pub(crate) fn provider(agent: AgentKind) -> Result<Provider> {
    match agent {
        AgentKind::Claude => Ok(Provider::Claude),
        AgentKind::Codex => Ok(Provider::Codex),
        AgentKind::Blank => Err(CoreError::Invalid(
            "a session switches to Claude or Codex".into(),
        )),
    }
}

/// The account the session's agent runs on: its provider's selection, the one choice every launch reads (S-AC-2). There
/// is no per-session account; `sessions.account_id` only records the last launch (S-AC-8).
pub(crate) fn current_account(core: &Core, session: &Session) -> Result<Option<String>> {
    Ok(core
        .accounts
        .current(provider(session.agent)?)?
        .map(|account| account.id))
}

/// The account a switch of `session` to `target` goes on under: `target.account_id`, refused unless it is its provider's
/// selection (S-AC-8); else, for the same agent, the selection; else the one the agent's parked conversation was made
/// under; else its provider's selected one.
pub(crate) fn destination(
    core: &Core,
    session: &Session,
    target: &SwitchTarget,
) -> Result<Destination> {
    let provider = provider(target.agent)?;
    let rows = parked(&core.db.conn(), &session.id)?;
    let last = rows.iter().find(|row| row.agent == target.agent).cloned();
    let account = match &target.account_id {
        // one choice per provider: a switch never puts one session on another account (S-AC-8)
        Some(id) => {
            let account = core.accounts.get(id)?;
            if account.provider == provider
                && core.accounts.current(provider)?.map(|a| a.id).as_deref() != Some(id.as_str())
            {
                return Err(CoreError::Invalid(
                    "a session runs on its provider's selected account".into(),
                ));
            }
            Some(account)
        }
        None if target.agent == session.agent => current_account(core, session)?
            .map(|id| core.accounts.get(&id))
            .transpose()?,
        None => match last.as_ref().map(|row| row.account_key.as_str()) {
            Some("") => None,
            // An account removed since took its login folder along: the selected one starts a new conversation.
            Some(key) => match core.accounts.get(key) {
                Err(CoreError::NotFound(_)) => core.accounts.default_for(provider)?,
                other => Some(other?),
            },
            None => core.accounts.default_for(provider)?,
        },
    };
    if account
        .as_ref()
        .is_some_and(|account| account.provider != provider)
    {
        return Err(CoreError::Invalid(
            "the account belongs to another agent".into(),
        ));
    }
    let key = account.as_ref().map(|a| a.id.clone()).unwrap_or_default();
    let parked = rows
        .into_iter()
        .find(|row| row.agent == target.agent && row.account_key == key);
    Ok(Destination {
        account,
        key,
        parked,
        last,
    })
}

/// The transcript and git facts of the brief for a switch of `session_id` to `target` (S-SW-6, S-SW-7).
pub fn brief_input(core: &Core, session_id: &str, target: &SwitchTarget) -> Result<BriefInput> {
    let session = core.sessions.get(session_id)?;
    let to = destination(core, &session, target)?;
    input_for(core, &session, target.agent, to.resume_since())
}

pub(crate) fn input_for(
    core: &Core,
    session: &Session,
    to: AgentKind,
    resume_since_seq: Option<i64>,
) -> Result<BriefInput> {
    // Its own statement: the database lock is let go before git runs.
    let items = crate::db::sessions::transcript(&core.db.conn(), &session.id)?;
    Ok(BriefInput {
        items,
        from: session.agent,
        to,
        resume_since_seq,
        git: git_facts(core, session),
    })
}

/// `git diff --stat <base>...HEAD` and the uncommitted counts of the session's worktree, read now (S-SW-6). `None` for a
/// session without a worktree, or when git cannot answer (a host that is down): the brief then leaves them out.
fn git_facts(core: &Core, session: &Session) -> Option<GitFacts> {
    let base = &session.worktree.as_ref()?.base_ref;
    let read = || -> Result<GitFacts> {
        let (runner, path) = core.sessions.git_context(&session.id)?;
        let cwd = Path::new(&path);
        crate::git::validate_ref_argument(base)?;
        let range = format!("{base}...HEAD");
        let stat = runner.run_git(
            cwd,
            &[
                "-c",
                "core.quotePath=false",
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--stat",
                &range,
                "--",
            ],
        )?;
        let files = crate::git::status::status_with_runner(&runner, cwd)?.files;
        let count = |pick: fn(&GitFileStatus) -> bool| {
            u32::try_from(files.iter().filter(|file| pick(file)).count()).unwrap_or(u32::MAX)
        };
        Ok(GitFacts {
            diff_stat: stat.trim_end().to_owned(),
            staged: count(|file| !matches!(file.index, '.' | '?' | '!')),
            changed: count(|file| !matches!(file.worktree, '.' | '?' | '!')),
            untracked: count(|file| file.index == '?'),
        })
    };
    read()
        .inspect_err(
            |error| tracing::warn!(session = %session.id, %error, "no git facts for the brief"),
        )
        .ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::agent_switch::model::HandoffLabels;
    use crate::agent_switch::service::handoff_preview;
    use crate::events::RecordingSink;
    use crate::model::{AddMode, AddProjectInput, CreateSessionInput, SessionMode, SettingsPatch};
    use crate::sessions::runtime::NoopRuntime;
    use crate::sessions::state::StateInput;
    use crate::testing::{temp_dir, TestDir, TestRepo};

    /// Who a stand-in CLI says is logged in.
    pub(crate) enum Login<'a> {
        In,
        Out,
        /// Only under this login folder (`CLAUDE_CONFIG_DIR` / `CODEX_HOME`).
        InFolder(&'a str),
    }

    /// A batch file that answers like the CLI `name` ("claude…" or "codex…"): its version, and who is logged in (`auth
    /// status`; `login status`, the Codex app server does not start). Tests never start a real CLI (S-SW-16).
    pub(crate) fn fake_cli(dir: &Path, name: &str, login: Login<'_>) -> String {
        let (question, var, yes, no) = if name.starts_with("claude") {
            (
                "auth status",
                "CLAUDE_CONFIG_DIR",
                r#"echo {"loggedIn":true,"authMethod":"claude.ai","email":"a@example.com"}"#,
                r#"echo {"loggedIn":false,"authMethod":"none"}"#,
            )
        } else {
            (
                "login status",
                "CODEX_HOME",
                "echo Logged in using ChatGPT 1>&2",
                "echo Not logged in 1>&2",
            )
        };
        let answer = match login {
            Login::In => format!("if \"%1 %2\"==\"{question}\" ({yes}& exit /b 0)"),
            Login::Out => format!("if \"%1 %2\"==\"{question}\" ({no}& exit /b 0)"),
            Login::InFolder(folder) => format!(
                "if \"%1 %2\"==\"{question}\" if \"%{var}%\"==\"{folder}\" ({yes}& exit /b 0)\r\n\
                 if \"%1 %2\"==\"{question}\" ({no}& exit /b 0)"
            ),
        };
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(
            &path,
            format!(
                "@echo off\r\nif \"%1\"==\"--version\" (echo 9.9.9& exit /b 0)\r\nif \"%1\"==\"app-server\" exit /b 1\r\n\
                 {answer}\r\nexit /b 2\r\n"
            ),
        )
        .unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Points the app at these CLIs: never `None`, which would find the real ones on PATH.
    pub(crate) fn set_clis(core: &Core, claude: String, codex: String) {
        core.settings
            .set(SettingsPatch {
                claude_path: Some(Some(claude)),
                codex_path: Some(Some(codex)),
                ..Default::default()
            })
            .unwrap();
    }

    /// The headings the UI sends in Vietnamese.
    pub(crate) fn labels() -> HandoffLabels {
        HandoffLabels {
            original_request: "Yêu cầu gốc".into(),
            done_by: "Đã làm ({agent})".into(),
            changes: "Thay đổi".into(),
            next_step: "Việc tiếp theo".into(),
            since_other: "Trong lúc đó {agent} đã làm".into(),
            ran: "Đã chạy {n} lệnh, sửa {m} file".into(),
            uncommitted:
                "Chưa commit: {staged} đã stage, {changed} đã sửa, {untracked} chưa theo dõi".into(),
        }
    }

    /// A Claude chat session made through the core on a temp repo, both CLIs signed in. Fields drop in order: the core
    /// before its folders.
    pub(crate) struct Rig {
        pub core: Core,
        pub sink: Arc<RecordingSink>,
        pub session: Session,
        pub cli: TestDir,
        _repo: TestRepo,
        _dir: TestDir,
    }

    pub(crate) fn rig() -> Rig {
        let dir = temp_dir();
        let sink = RecordingSink::new();
        let core =
            Core::open_with_runtime(dir.path(), sink.clone(), Arc::new(NoopRuntime)).unwrap();
        let cli = temp_dir();
        set_clis(
            &core,
            fake_cli(cli.path(), "claude", Login::In),
            fake_cli(cli.path(), "codex", Login::In),
        );
        let repo = TestRepo::new();
        let project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let session = core
            .create_session(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Chat,
                ..Default::default()
            })
            .unwrap();
        // Between turns: a new session is Starting, and nothing starts it here.
        core.sessions
            .set_state_input(&session.id, StateInput::UserStopped)
            .unwrap();
        let session = core.sessions.get(&session.id).unwrap();
        Rig {
            core,
            sink,
            session,
            cli,
            _repo: repo,
            _dir: dir,
        }
    }

    pub(crate) fn to(agent: AgentKind) -> SwitchTarget {
        SwitchTarget {
            agent,
            account_id: None,
        }
    }

    // S-SW-6
    #[test]
    fn preview_collects_git_diff_stat_and_status() {
        let rig = rig();
        let worktree = Path::new(&rig.session.worktree.as_ref().unwrap().path).to_path_buf();
        let git = |args: &[&str]| crate::git::run_git(&worktree, args).unwrap();
        std::fs::write(worktree.join("committed.txt"), "one\n").unwrap();
        git(&["add", "committed.txt"]);
        git(&["commit", "-m", "work"]);
        std::fs::write(worktree.join("README.md"), "# Changed\n").unwrap();
        std::fs::write(worktree.join("staged.txt"), "two\n").unwrap();
        git(&["add", "staged.txt"]);
        std::fs::write(worktree.join("new.txt"), "three\n").unwrap();
        let stat = " committed.txt | 1 +\n 1 file changed, 1 insertion(+)";
        let input = brief_input(&rig.core, &rig.session.id, &to(AgentKind::Codex)).unwrap();
        assert_eq!(
            input.git,
            Some(GitFacts {
                diff_stat: stat.into(),
                staged: 1,
                changed: 1,
                untracked: 1,
            })
        );
        assert_eq!(
            (input.from, input.to, input.resume_since_seq),
            (AgentKind::Claude, AgentKind::Codex, None)
        );
        let preview =
            handoff_preview(&rig.core, &rig.session.id, &to(AgentKind::Codex), &labels()).unwrap();
        assert_eq!(
            preview.brief,
            format!("## Thay đổi\n{stat}\nChưa commit: 1 đã stage, 1 đã sửa, 1 chưa theo dõi")
        );
        // A session of a folder project has no worktree and no base: no git facts.
        let project = rig
            .core
            .projects
            .add(AddProjectInput {
                path: rig.cli.path().to_string_lossy().into(),
                mode: AddMode::Folder,
            })
            .unwrap()
            .remove(0);
        let folder = rig
            .core
            .create_session(CreateSessionInput {
                project_id: project.id,
                agent: AgentKind::Claude,
                mode: SessionMode::Chat,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            brief_input(&rig.core, &folder.id, &to(AgentKind::Codex))
                .unwrap()
                .git,
            None
        );
    }
}
