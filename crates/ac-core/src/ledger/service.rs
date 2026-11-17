use std::{path::Path, sync::Arc};

use crate::{
    accounts::AccountService,
    db::Db,
    git::run_git,
    ids::{new_id, now_rfc3339},
    model::{DraftFields, DraftResult, DraftSource, DraftStatus, LedgerDraft, Provider},
    projects::ProjectService,
    sessions::SessionService,
    settings::SettingsService,
    CoreError, Result,
};

use super::{
    draft::{build_draft_prompt, normalize_draft, run_draft},
    file::render_template,
};

pub struct LedgerService {
    db: Arc<Db>,
    projects: Arc<ProjectService>,
    sessions: Arc<SessionService>,
    accounts: Arc<AccountService>,
    settings: Arc<SettingsService>,
}

impl LedgerService {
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
