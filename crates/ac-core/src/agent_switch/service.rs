//! S-SW-*: `SwitchService` (preview, switch, delivery, scheduled sends, the switch-back offer, the timer: M15-T05..T10).
use super::brief::build_brief;
use super::facts::{current_account, destination, input_for, provider, Destination};
use super::mode::map_mode;
use super::model::{
    HandoffLabels, HandoffPreview, SwitchAgentInput, SwitchBlock, SwitchResult, SwitchTarget,
};
use crate::auth::{self, AuthState};
use crate::model::{AgentKind, Provider, Session, SessionMode, SessionState};
use crate::sessions::runtime::SessionRuntime;
use crate::sessions::runtime_chat::SwitchPlan;
use crate::{Core, CoreError, Result};

#[derive(Debug, Default)]
pub struct SwitchService;

/// What a switch of session `id` to `target` would do (S-SW-4): the brief, the mode line, whether the target resumes
/// its own conversation, or why it cannot happen now. Writes nothing and starts no agent: it only asks the target
/// agent's CLI who is logged in (S-AC-5, no model call).
pub fn handoff_preview(
    core: &Core,
    id: &str,
    target: &SwitchTarget,
    labels: &HandoffLabels,
) -> Result<HandoffPreview> {
    let session = core.sessions.get(id)?;
    let to = destination(core, &session, target)?;
    let blocked = blocked(core, &session, target, &to)?;
    let brief = build_brief(
        &input_for(core, &session, target.agent, to.resume_since())?,
        labels,
    );
    // An account switch goes on from the current mode; another agent gets the mode it last had here.
    let last = if target.agent == session.agent {
        None
    } else {
        to.last.as_ref().and_then(|row| row.permission_mode)
    };
    let (mode_to, mode_changed) = map_mode(session.permission_mode, target.agent, last);
    Ok(HandoffPreview {
        target: target.clone(),
        account_label: to.account.as_ref().map(|account| account.label.clone()),
        resume: to.resume_since().is_some(),
        brief: brief.text,
        est_tokens: brief.est_tokens,
        truncated: brief.truncated,
        mode_from: session.permission_mode,
        mode_to,
        mode_changed,
        blocked,
        old_agent_limited: session.switch.limit.is_some(),
    })
}

/// Switches session `id` as the user confirmed (S-SW-1, S-SW-4): the same checks as the preview, then the runtime
/// switches at a turn boundary (`ChatRuntime::switch_to`). The target goes on with the model and effort it last had in
/// this session (S-SW-9) and the mode of `map_mode`; an account switch keeps the session's own.
pub fn switch_agent(core: &Core, id: &str, input: &SwitchAgentInput) -> Result<SwitchResult> {
    if input.brief.len() > 64 * 1024 {
        return Err(CoreError::Invalid("the brief is longer than 64 KiB".into()));
    }
    let session = core.sessions.get(id)?;
    let target = &input.target;
    let to = destination(core, &session, target)?;
    if let Some(block) = blocked(core, &session, target, &to)? {
        return Ok(SwitchResult::Refused { block });
    }
    let (model, effort, last) = if target.agent == session.agent {
        (session.model.clone(), session.effort.clone(), None)
    } else {
        let row = to.parked.as_ref().or(to.last.as_ref());
        (
            row.and_then(|row| row.model.clone()),
            row.and_then(|row| row.effort.clone()),
            to.last.as_ref().and_then(|row| row.permission_mode),
        )
    };
    let brief = (!input.brief.trim().is_empty()).then(|| input.brief.clone());
    core.chat.switch_to(
        id,
        SwitchPlan {
            to: target.agent,
            account_id: to.account.map(|account| account.id),
            resume_ref: to.parked.and_then(|row| row.agent_ref),
            model,
            effort,
            mode: map_mode(session.permission_mode, target.agent, last).0,
            handoff_id: brief.as_ref().map(|_| crate::ids::new_id()),
            brief,
            from: session.agent,
            from_key: current_account(core, &session)?.unwrap_or_default(),
            remind_on_reset: input.remind_on_reset,
        },
    )
}

/// The first reason, in `SwitchBlock` order, why the switch cannot happen now (S-SW-3, ARCHITECTURE §17.5). The CLI
/// checks come last: they start the target's CLI.
fn blocked(
    core: &Core,
    session: &Session,
    target: &SwitchTarget,
    to: &Destination,
) -> Result<Option<SwitchBlock>> {
    Ok(Some(match session.state {
        SessionState::Working => SwitchBlock::Working,
        SessionState::NeedsPermission => SwitchBlock::AskOpen,
        _ if core.chat.has_pending(&session.id) => SwitchBlock::AskOpen,
        SessionState::Starting => SwitchBlock::Starting,
        _ if session.mode == SessionMode::Terminal => SwitchBlock::TerminalSession,
        _ if session.team.is_some() => SwitchBlock::TeamMember,
        _ if target.agent == session.agent
            && to.key == current_account(core, session)?.unwrap_or_default() =>
        {
            SwitchBlock::SameConversation
        }
        _ if !installed(core, target.agent)? => SwitchBlock::NotInstalled,
        _ if !signed_in(core, target.agent, to)? => SwitchBlock::NotSignedIn,
        _ => return Ok(None),
    }))
}

/// The app's health check finds the agent's CLI (`Core::health`); its last probe is reused.
fn installed(core: &Core, agent: AgentKind) -> Result<bool> {
    let health = core.health(false)?;
    Ok(match provider(agent)? {
        Provider::Claude => health.claude.is_some(),
        Provider::Codex => health.codex.is_some(),
    })
}

/// The target's CLI, under the target account's login folder, does not say that nobody is logged in. A CLI that cannot
/// tell (`Unknown`) does not refuse: the agent's own start then says what is wrong.
fn signed_in(core: &Core, agent: AgentKind, to: &Destination) -> Result<bool> {
    let settings = core.settings.get()?;
    let provider = provider(agent)?;
    let program = match provider {
        Provider::Claude => settings.claude_path,
        Provider::Codex => settings.codex_path,
    };
    let folder = to
        .account
        .as_ref()
        .and_then(|account| account.config_dir.as_deref());
    Ok(auth::check(provider, folder, program.as_deref()).state != AuthState::LoggedOut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_switch::facts::tests::{fake_cli, labels, rig, set_clis, to, Login, Rig};
    use crate::agents::event::AgentEvent;
    use crate::model::{CreateSessionInput, PermissionMode};
    use crate::sessions::state::StateInput;
    use crate::testing::transcript_items;

    /// Appends to the rig's session; the seq of the last one.
    fn say(rig: &Rig, events: impl IntoIterator<Item = AgentEvent>) -> i64 {
        events
            .into_iter()
            .map(|event| {
                rig.core
                    .sessions
                    .append_event(&rig.session.id, event)
                    .unwrap()
                    .seq
            })
            .last()
            .unwrap()
    }

    fn user(text: &str) -> AgentEvent {
        AgentEvent::UserMessage {
            text: text.into(),
            attachments: vec![],
            steered: false,
        }
    }

    fn reply(text: &str) -> AgentEvent {
        AgentEvent::AssistantText {
            id: "a".into(),
            text: text.into(),
        }
    }

    fn edit(path: &str) -> AgentEvent {
        AgentEvent::FileChanged {
            id: "f".into(),
            path: path.into(),
            kind: "modified".into(),
            diff: None,
        }
    }

    fn bash() -> AgentEvent {
        AgentEvent::ToolStarted {
            id: "t".into(),
            name: "Bash".into(),
            input: serde_json::json!({"command": "cargo test"}),
        }
    }

    fn preview(rig: &Rig, target: &SwitchTarget) -> HandoffPreview {
        handoff_preview(&rig.core, &rig.session.id, target, &labels()).unwrap()
    }

    /// A conversation `session` left at `left_seq`.
    fn park(
        core: &Core,
        session: &str,
        agent: &str,
        agent_ref: Option<&str>,
        mode: &str,
        left_seq: i64,
    ) {
        core.db
            .conn()
            .execute(
                "INSERT INTO session_conversations(session_id, agent, account_key, agent_ref, permission_mode, left_seq, left_at)
                 VALUES (?1, ?2, '', ?3, ?4, ?5, 'then')",
                rusqlite::params![session, agent, agent_ref, mode, left_seq],
            )
            .unwrap();
    }

    fn rows(core: &Core) -> [i64; 3] {
        ["session_conversations", "handoffs", "scheduled_sends"].map(|table| {
            core.db
                .conn()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        })
    }

    // S-SW-4
    #[test]
    fn preview_has_no_side_effects() {
        let rig = rig();
        let id = rig.session.id.as_str();
        say(
            &rig,
            [
                user("Thêm nút xuất CSV"),
                bash(),
                edit("src/a.rs"),
                reply("Đã thêm nút."),
            ],
        );
        let before = (
            rig.core.sessions.get(id).unwrap(),
            transcript_items(&rig.core.sessions, id),
            rig.core.accounts.list().unwrap(),
            rig.sink.events().len(),
        );
        for target in [to(AgentKind::Codex), to(AgentKind::Claude)] {
            assert!(preview(&rig, &target).brief.contains("Thêm nút xuất CSV"));
        }
        assert_eq!(
            rows(&rig.core),
            [0, 0, 0],
            "no parked conversation, handoff or scheduled send"
        );
        assert_eq!(
            (
                rig.core.sessions.get(id).unwrap(),
                transcript_items(&rig.core.sessions, id),
                rig.core.accounts.list().unwrap(),
                rig.sink.events().len(),
            ),
            before,
            "the session, its transcript and the accounts are unchanged, and nothing was announced"
        );
        assert!(!rig.core.chat.is_running(id), "no agent was started");
    }

    // S-SW-3
    #[test]
    fn preview_refuses_terminal_and_team_sessions() {
        let rig = rig();
        let id = rig.session.id.as_str();
        let blocked = || preview(&rig, &to(AgentKind::Codex)).blocked;
        let conn = || rig.core.db.conn();
        assert_eq!(blocked(), None, "a chat session on its own may switch");
        conn()
            .execute("UPDATE sessions SET team_role = 'lead' WHERE id = ?1", [id])
            .unwrap();
        assert_eq!(blocked(), Some(SwitchBlock::TeamMember), "a team lead");
        let lead = rig
            .core
            .create_session(CreateSessionInput {
                project_id: rig.session.project_id.clone(),
                agent: AgentKind::Claude,
                ..Default::default()
            })
            .unwrap();
        conn()
            .execute(
                "UPDATE sessions SET team_role = 'worker', team_lead_id = ?2 WHERE id = ?1",
                [id, lead.id.as_str()],
            )
            .unwrap();
        assert_eq!(blocked(), Some(SwitchBlock::TeamMember), "a team worker");
        conn()
            .execute(
                "UPDATE sessions SET team_role = NULL, team_lead_id = NULL, mode = 'terminal' WHERE id = ?1",
                [id],
            )
            .unwrap();
        assert_eq!(blocked(), Some(SwitchBlock::TerminalSession));
    }

    // S-SW-3: the reasons, in `SwitchBlock` order.
    #[test]
    fn preview_blocks_in_order() {
        let rig = rig();
        let id = rig.session.id.as_str();
        let state = |input: StateInput<'_>| {
            rig.core.sessions.set_state_input(id, input).unwrap();
        };
        let blocked = |agent| preview(&rig, &to(agent)).blocked;
        state(StateInput::UserSent);
        assert_eq!(blocked(AgentKind::Codex), Some(SwitchBlock::Working));
        state(StateInput::Agent(&AgentEvent::PermissionRequested {
            request_id: "permission".into(),
            tool: "Bash".into(),
            input: serde_json::json!({}),
            reason: None,
            choices: None,
            deadline: "later".into(),
        }));
        assert_eq!(blocked(AgentKind::Codex), Some(SwitchBlock::AskOpen));
        state(StateInput::UserStopped);
        assert_eq!(blocked(AgentKind::Codex), None);
        // The same agent under the same account is the conversation the session has.
        assert_eq!(
            blocked(AgentKind::Claude),
            Some(SwitchBlock::SameConversation)
        );
        // A CLI the app does not find comes before who is logged in.
        let missing = rig.cli.path().join("missing.cmd");
        set_clis(
            &rig.core,
            fake_cli(rig.cli.path(), "claude", Login::In),
            missing.to_string_lossy().into_owned(),
        );
        assert_eq!(blocked(AgentKind::Codex), Some(SwitchBlock::NotInstalled));
    }

    // S-SW-3, S-AC-5
    #[test]
    fn preview_reports_target_not_signed_in() {
        let rig = rig();
        let dir = rig.cli.path();
        let codex = |rig: &Rig| preview(rig, &to(AgentKind::Codex));
        set_clis(
            &rig.core,
            fake_cli(dir, "claude-out", Login::Out),
            fake_cli(dir, "codex-out", Login::Out),
        );
        assert_eq!(codex(&rig).blocked, Some(SwitchBlock::NotSignedIn));
        // Only the target agent is asked: a signed-out Claude does not stop a switch to Codex.
        set_clis(
            &rig.core,
            fake_cli(dir, "claude-out", Login::Out),
            fake_cli(dir, "codex", Login::In),
        );
        assert_eq!(codex(&rig).blocked, None);
        // The target account's own login folder is asked: Codex is signed in there only.
        let folder = dir.join("codex-account");
        std::fs::create_dir(&folder).unwrap();
        let folder = folder.to_string_lossy().into_owned();
        let account = rig
            .core
            .accounts
            .add(Provider::Codex, "b@example.com", Some(&folder))
            .unwrap();
        set_clis(
            &rig.core,
            fake_cli(dir, "claude", Login::In),
            fake_cli(dir, "codex-folder", Login::InFolder(&folder)),
        );
        let named = preview(
            &rig,
            &SwitchTarget {
                agent: AgentKind::Codex,
                account_id: Some(account.id.clone()),
            },
        );
        assert_eq!(
            (named.blocked, named.account_label.as_deref()),
            (None, Some("b@example.com"))
        );
        // No account given: the provider's selected one (a new Codex account is selected).
        assert_eq!(codex(&rig).account_label.as_deref(), Some("b@example.com"));
        // System default asks the CLI's own folder, where nobody is logged in.
        rig.core.accounts.select(Provider::Codex, None).unwrap();
        let system = codex(&rig);
        assert_eq!(
            (system.blocked, system.account_label),
            (Some(SwitchBlock::NotSignedIn), None)
        );
    }

    // S-SW-7, S-SW-10
    #[test]
    fn preview_resume_uses_since_section() {
        let rig = rig();
        let left = say(
            &rig,
            [user("Sửa lỗi đăng nhập"), reply("Codex đã sửa phần đầu.")],
        );
        // Codex left its own conversation there; Claude then worked.
        park(
            &rig.core,
            &rig.session.id,
            "codex",
            Some("thread-1"),
            "accept_edits",
            left,
        );
        say(
            &rig,
            [bash(), edit("src/login.rs"), reply("Claude đã thêm test.")],
        );
        let back = preview(&rig, &to(AgentKind::Codex));
        assert!(back.resume);
        assert_eq!(
            back.brief,
            "## Trong lúc đó Claude đã làm\nĐã chạy 1 lệnh, sửa 1 file\nsrc/login.rs\nClaude đã thêm test."
        );
        // Codex gets back the mode it last had here.
        assert_eq!(
            (back.mode_from, back.mode_to, back.mode_changed),
            (PermissionMode::Ask, PermissionMode::AcceptEdits, true)
        );
        // Nothing happened since and nothing is unanswered: the box is empty.
        let idle = rig
            .core
            .create_session(CreateSessionInput {
                project_id: rig.session.project_id.clone(),
                agent: AgentKind::Claude,
                ..Default::default()
            })
            .unwrap();
        let done = rig
            .core
            .sessions
            .append_event(&idle.id, reply("Xong."))
            .unwrap();
        park(
            &rig.core,
            &idle.id,
            "codex",
            Some("thread-2"),
            "ask",
            done.seq,
        );
        let empty = handoff_preview(&rig.core, &idle.id, &to(AgentKind::Codex), &labels()).unwrap();
        assert_eq!(
            (empty.resume, empty.brief.as_str(), empty.est_tokens),
            (true, "", 0)
        );
        // A reference dropped by a failed resume: a new conversation, with the whole brief.
        rig.core
            .db
            .conn()
            .execute(
                "UPDATE session_conversations SET agent_ref = NULL WHERE session_id = ?1",
                [&rig.session.id],
            )
            .unwrap();
        let fresh = preview(&rig, &to(AgentKind::Codex));
        assert!(!fresh.resume);
        assert!(
            fresh
                .brief
                .starts_with("## Yêu cầu gốc\nSửa lỗi đăng nhập\n\n## Đã làm (Claude)"),
            "{}",
            fresh.brief
        );
    }
}
