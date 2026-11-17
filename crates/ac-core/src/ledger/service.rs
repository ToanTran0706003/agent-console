use std::{path::Path, sync::Arc};

use crate::{
    accounts::AccountService,
    db::Db,
    git::run_git,
    ids::{new_id, now_rfc3339},
    model::{
        DraftFields, DraftResult, DraftSource, DraftStatus, LedgerDraft, LedgerSection,
        PriorAttempts, Provider, Session,
    },
    projects::ProjectService,
    sessions::SessionService,
    settings::SettingsService,
    CoreError, Result,
};

use super::{
    draft::{build_draft_prompt, normalize_draft, run_draft},
    file::{parse_ledger, render_template},
    ticket::{detect_ticket, validate_ledger_path},
};

pub fn prior_context(p: &PriorAttempts) -> String {
    let mut text = format!(
        "Prior work on {} (from the project ledger):\nLast retest: {}\n",
        p.ticket,
        p.section.last_retest.as_deref().unwrap_or("none recorded")
    );
    if p.section.rejected.is_empty() {
        text.push_str("Tried, rejected: none recorded");
    } else {
        text.push_str("Tried, rejected — do not retry these without new evidence:");
        for rejected in &p.section.rejected {
            text.push_str(&format!(
                "\n- {} (evidence: {})",
                rejected.approach,
                rejected.evidence.as_deref().unwrap_or("not recorded")
            ));
        }
    }
    text
}

pub struct LedgerService {
    db: Arc<Db>,
    projects: Arc<ProjectService>,
    sessions: Arc<SessionService>,
    accounts: Arc<AccountService>,
    settings: Arc<SettingsService>,
}

impl LedgerService {
    pub fn prior(&self, project_id: &str, ticket: &str) -> Result<Option<LedgerSection>> {
        let project = self.projects.get(project_id)?;
        let Some(config) = project.config.ledger else {
            return Ok(None);
        };
        let path = validate_ledger_path(Path::new(&project.root_path), &config.path)?;
        let md = match std::fs::read_to_string(path) {
            Ok(md) => md,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(parse_ledger(&md).into_iter().find(|s| s.ticket == ticket))
    }

    pub fn prior_for_text(&self, project_id: &str, text: &str) -> Result<Option<PriorAttempts>> {
        let project = self.projects.get(project_id)?;
        let Some(ticket) = project
            .config
            .ticket_pattern
            .as_deref()
            .and_then(|pattern| detect_ticket(pattern, text, "", None))
        else {
            return Ok(None);
        };
        Ok(self
            .prior(project_id, &ticket)?
            .map(|section| PriorAttempts { ticket, section }))
    }

    pub fn on_session_created(&self, s: &Session) -> Result<()> {
        if let Some(ticket) = &s.ticket {
            if let Some(section) = self.prior(&s.project_id, ticket)? {
                let text = prior_context(&PriorAttempts {
                    ticket: ticket.clone(),
                    section,
                });
                self.sessions.append_event(
                    &s.id,
                    crate::agents::event::AgentEvent::Notice { text: text.clone() },
                )?;
                self.sessions.set_first_message_prefix(&s.id, text);
            }
        }
        Ok(())
    }

    pub fn new(
        db: Arc<Db>,
        projects: Arc<ProjectService>,
        sessions: Arc<SessionService>,
        accounts: Arc<AccountService>,
        settings: Arc<SettingsService>,
    ) -> Self {
        Self {
            db,
            projects,
            sessions,
            accounts,
            settings,
        }
    }

    pub async fn draft(&self, session_id: &str) -> Result<DraftResult> {
        let session = self.sessions.get(session_id)?;
        let ticket = session
            .ticket
            .as_deref()
            .ok_or_else(|| CoreError::Invalid("Session has no ticket".into()))?;
        let project = self.projects.get(&session.project_id)?;
        let config = project.config.ledger.as_ref().ok_or_else(|| {
            CoreError::Invalid("Ledger is not configured for this project".into())
        })?;
        let cwd = Path::new(&session.cwd);
        let diff = session
            .worktree
            .as_ref()
            .and_then(|w| run_git(cwd, &["diff", &w.base_ref]).ok())
            .unwrap_or_default();
        let mut commit =
            run_git(cwd, &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|_| "n/a".into());
        if run_git(cwd, &["status", "--porcelain"]).is_ok_and(|s| !s.trim().is_empty()) {
            commit.push_str(" + uncommitted changes");
        }
        let now = now_rfc3339();
        let fields = DraftFields {
            ticket: ticket.into(),
            title: session.title.clone(),
            date: now[..10].into(),
            commit,
            ..Default::default()
        };
        // Only these four known facts are substituted before the agent sees the template.
        let pattern = regex::Regex::new(r"\{(ticket|title|date|commit)\}")
            .map_err(|e| CoreError::Invalid(e.to_string()))?;
        let template =
            pattern.replace_all(&config.template, |c: &regex::Captures<'_>| match &c[1] {
                "ticket" => fields.ticket.clone(),
                "title" => fields.title.clone(),
                "date" => fields.date.clone(),
                _ => fields.commit.clone(),
            });
        let transcript = self.sessions.transcript_tail(session_id, 200)?;
        let prompt = build_draft_prompt(&transcript, &diff, &template);
        let account = self.accounts.default_for(Provider::Claude)?;
        let settings = self.settings.get()?;
        let (body, source, note) = match run_draft(
            &prompt,
            account.as_ref(),
            settings.claude_path.as_deref(),
            cwd,
        )
        .await
        {
            Ok(body) => (body, DraftSource::Agent, None),
            Err(error) => (
                render_template(&config.template, &fields),
                DraftSource::Template,
                Some(format!("Drafted from the template only: {error}")),
            ),
        };
        let draft = LedgerDraft {
            id: new_id(),
            session_id: session.id,
            project_id: project.id,
            ticket: ticket.into(),
            body_md: normalize_draft(&body, ticket, &session.title),
            status: DraftStatus::Draft,
            created_at: now_rfc3339(),
            written_at: None,
        };
        self.db.conn().execute(
            "INSERT INTO ledger_drafts(id, session_id, project_id, ticket, body_md, status, created_at, written_at) VALUES (?1, ?2, ?3, ?4, ?5, 'draft', ?6, NULL)",
            rusqlite::params![draft.id, draft.session_id, draft.project_id, draft.ticket, draft.body_md, draft.created_at],
        )?;
        Ok(DraftResult {
            draft,
            source,
            note,
        })
    }
}
