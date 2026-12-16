use crate::error::ErrorCode;
use std::{
    collections::HashMap,
    io::Write,
    path::Path,
    sync::{Arc, Mutex, PoisonError, Weak},
};

use rusqlite::{OptionalExtension, Row};

use crate::{
    accounts::AccountService,
    db::{sessions as session_queries, Db},
    events::{CoreEvent, EventSink},
    git::run_git,
    ids::{new_id, now_rfc3339},
    model::{
        DraftFields, DraftResult, DraftSource, DraftStatus, LedgerBadge, LedgerDraft,
        LedgerSection, PriorAttempts, Provider, Session, SessionState, WorkStatus,
    },
    projects::ProjectService,
    sessions::SessionService,
    settings::SettingsService,
    CoreError, Result,
};

use super::{
    draft::{normalize_draft, run_draft, DraftTranscript},
    file::{parse_ledger, render_template, upsert_section},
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
    sink: Arc<dyn EventSink>,
    writes: Mutex<()>,
    drafting: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
}

fn draft_row(row: &Row<'_>) -> rusqlite::Result<LedgerDraft> {
    let status: String = row.get(5)?;
    Ok(LedgerDraft {
        id: row.get(0)?,
        session_id: row.get(1)?,
        project_id: row.get(2)?,
        ticket: row.get(3)?,
        body_md: row.get(4)?,
        status: match status.as_str() {
            "written" => DraftStatus::Written,
            "discarded" => DraftStatus::Discarded,
            _ => DraftStatus::Draft,
        },
        created_at: row.get(6)?,
        written_at: row.get(7)?,
    })
}

impl LedgerService {
    pub fn prior(&self, project_id: &str, ticket: &str) -> Result<Option<LedgerSection>> {
        let project = self.projects.get(project_id)?;
        let (Ok(root), Some(config)) = (project.local_root(), &project.config.ledger) else {
            return Ok(None);
        };
        let path = validate_ledger_path(root, &config.path)?;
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
        sink: Arc<dyn EventSink>,
    ) -> Self {
        Self {
            db,
            projects,
            sessions,
            accounts,
            settings,
            sink,
            writes: Mutex::new(()),
            drafting: Mutex::new(HashMap::new()),
        }
    }

    fn saved_draft(&self, id: &str) -> Result<LedgerDraft> {
        self.db.conn().query_row(
            "SELECT id,session_id,project_id,ticket,body_md,status,created_at,written_at FROM ledger_drafts WHERE id=?1",
            [id], draft_row,
        ).optional()?.ok_or_else(|| CoreError::NotFound(format!("ledger draft {id}")))
    }

    pub fn write(&self, draft_id: &str, body_md: &str) -> Result<LedgerDraft> {
        // Serialize the read/upsert/rename sequence, including writes from other sessions.
        let _guard = self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        let mut draft = self.saved_draft(draft_id)?;
        let project = self.projects.get(&draft.project_id)?;
        let config = project.config.ledger.as_ref().ok_or_else(|| {
            CoreError::coded(
                ErrorCode::LedgerNotConfigured,
                "Ledger is not configured for this project",
            )
        })?;
        let path = validate_ledger_path(project.local_root()?, &config.path)?;
        let md = match std::fs::read_to_string(&path) {
            Ok(md) => md,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let text = upsert_section(&md, &draft.ticket, body_md);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut tmp_name = path.as_os_str().to_os_string();
        tmp_name.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp_name);
        // create_new also refuses a pre-existing temporary symlink/file rather than following it.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let write_result = (|| -> std::io::Result<()> {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })();
        drop(file); // Windows requires the temporary handle closed before rename.
        if let Err(error) = write_result.and_then(|()| std::fs::rename(&tmp, &path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(error.into());
        }
        draft.status = DraftStatus::Written;
        draft.written_at = Some(now_rfc3339());
        draft.body_md = body_md.into();
        self.db.conn().execute(
            "UPDATE ledger_drafts SET status='written', written_at=?1, body_md=?2 WHERE id=?3",
            rusqlite::params![draft.written_at, draft.body_md, draft_id],
        )?;
        self.emit_badges()?;
        Ok(draft)
    }

    pub fn discard(&self, draft_id: &str) -> Result<()> {
        let _guard = self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        self.saved_draft(draft_id)?;
        self.db.conn().execute(
            "UPDATE ledger_drafts SET status='discarded' WHERE id=?1",
            [draft_id],
        )?;
        self.emit_badges()
    }

    pub fn badges(&self) -> Result<Vec<LedgerBadge>> {
        let mut sections = HashMap::new();
        let mut projects = HashMap::new();
        for project in self.projects.list()? {
            if let (Ok(root), Some(config)) = (project.local_root(), &project.config.ledger) {
                let path = validate_ledger_path(root, &config.path)?;
                if !sections.contains_key(&path) {
                    let md = match std::fs::read_to_string(&path) {
                        Ok(md) => md,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                        Err(e) => return Err(e.into()),
                    };
                    sections.insert(path.clone(), parse_ledger(&md));
                }
                projects.insert(project.id, path);
            }
        }
        let written: std::collections::HashSet<String> = {
            let conn = self.db.conn();
            let mut statement = conn
                .prepare("SELECT DISTINCT session_id FROM ledger_drafts WHERE status='written'")?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        Ok(self
            .sessions
            .list()?
            .into_iter()
            .map(|s| {
                let logged = written.contains(&s.id);
                let configured = projects.get(&s.project_id);
                let tried = configured
                    .and_then(|path| sections.get(path))
                    .and_then(|list| {
                        list.iter()
                            .find(|section| Some(&section.ticket) == s.ticket.as_ref())
                    })
                    .map_or(0, |section| section.rejected.len() as u32);
                LedgerBadge {
                    session_id: s.id,
                    logged,
                    not_logged: s.ticket.is_some()
                        && configured.is_some()
                        && (s.state == SessionState::Done || s.work_status == WorkStatus::Done)
                        && !logged,
                    tried,
                }
            })
            .collect())
    }

    fn emit_badges(&self) -> Result<()> {
        for badge in self.badges()? {
            self.sink.emit(CoreEvent::LedgerChanged(badge));
        }
        Ok(())
    }

    pub async fn draft(&self, session_id: &str, fresh: bool) -> Result<DraftResult> {
        let gate = {
            let mut drafting = self.drafting.lock().unwrap_or_else(PoisonError::into_inner);
            drafting.retain(|_, gate| gate.strong_count() > 0);
            drafting
                .get(session_id)
                .and_then(Weak::upgrade)
                .unwrap_or_else(|| {
                    let gate = Arc::new(tokio::sync::Mutex::new(()));
                    drafting.insert(session_id.into(), Arc::downgrade(&gate));
                    gate
                })
        };
        // Concurrent opens of the same session must see the row from the first call.
        let guard = gate.lock_owned().await;
        if !fresh {
            let db = self.db.clone();
            let session_id = session_id.to_owned();
            let pending = tokio::task::spawn_blocking(move || {
                db.conn().query_row(
                    "SELECT id,session_id,project_id,ticket,body_md,status,created_at,written_at FROM ledger_drafts WHERE session_id=?1 AND status='draft' ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [&session_id], draft_row,
                ).optional()
            }).await.map_err(|e| CoreError::Process(e.to_string()))??;
            if let Some(draft) = pending {
                return Ok(DraftResult {
                    draft,
                    source: DraftSource::Saved,
                    note: None,
                });
            }
        }
        let sessions = self.sessions.clone();
        let db = self.db.clone();
        let projects = Arc::clone(&self.projects);
        let accounts = self.accounts.clone();
        let settings = self.settings.clone();
        let session_id = session_id.to_owned();
        let (session, project, config, fields, prompt, account, settings) =
            tokio::task::spawn_blocking(move || -> Result<_> {
                let session = sessions.get(&session_id)?;
                let ticket = session.ticket.as_deref().ok_or_else(|| {
                    CoreError::coded(ErrorCode::TicketMissing, "Session has no ticket")
                })?;
                let project = projects.get(&session.project_id)?;
                let config = project.config.ledger.as_ref().ok_or_else(|| {
                    CoreError::coded(
                        ErrorCode::LedgerNotConfigured,
                        "Ledger is not configured for this project",
                    )
                })?;
                project.local_root()?;
                let cwd = Path::new(&session.cwd);
                if let Some(w) = &session.worktree {
                    crate::git::validate_ref_argument(&w.base_ref)
                        .map_err(|error| CoreError::coded(error.code(), error.to_string()))?;
                }
                let diff = session
                    .worktree
                    .as_ref()
                    .and_then(|w| run_git(cwd, &["diff", &w.base_ref]).ok())
                    .unwrap_or_default();
                let mut commit = run_git(cwd, &["rev-parse", "--short", "HEAD"])
                    .map(|hash| hash.trim().to_string())
                    .unwrap_or_else(|_| "n/a".into());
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
                let mut transcript = DraftTranscript::default();
                let end = session_queries::transcript_end(&db.conn(), &session_id)?;
                if let Some(end) = end {
                    let mut after = None;
                    loop {
                        let page = session_queries::transcript_page_forward(
                            &db.conn(),
                            &session_id,
                            after,
                            end,
                        )?;
                        let Some(last) = page.last() else {
                            break;
                        };
                        transcript.push_page(&page);
                        if last.seq == end {
                            break;
                        }
                        after = Some(last.seq);
                    }
                }
                let prompt = transcript.prompt(&diff, &template);
                // the Claude choice, read now (S-AC-2)
                let account = accounts.current(Provider::Claude)?;
                let settings = settings.get()?;
                let config = config.clone();
                Ok((session, project, config, fields, prompt, account, settings))
            })
            .await
            .map_err(|e| CoreError::Process(e.to_string()))??;
        let ticket = fields.ticket.as_str();
        let (body, source, note) = match run_draft(
            &prompt,
            account.as_ref(),
            &settings,
            Path::new(&session.cwd),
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
        let db = self.db.clone();
        let draft = tokio::task::spawn_blocking(move || -> Result<_> {
            let _guard = guard;
            let mut conn = db.conn();
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE ledger_drafts SET status='discarded' WHERE session_id=?1 AND status='draft'",
                [&draft.session_id],
            )?;
            tx.execute(
                "INSERT INTO ledger_drafts(id, session_id, project_id, ticket, body_md, status, created_at, written_at) VALUES (?1, ?2, ?3, ?4, ?5, 'draft', ?6, NULL)",
                rusqlite::params![draft.id, draft.session_id, draft.project_id, draft.ticket, draft.body_md, draft.created_at],
            )?;
            tx.commit()?;
            Ok(draft)
        }).await.map_err(|e| CoreError::Process(e.to_string()))??;
        Ok(DraftResult {
            draft,
            source,
            note,
        })
    }
}
