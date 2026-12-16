use crate::{
    db::Db,
    events::{CoreEvent, EventSink, NullSink},
    hosts::boot::{verdict, BootId, BootVerdict},
    model::{Host, HostKind},
    Result,
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LostReason {
    HostRebooted,
    WslRestarted,
    WslStopped,
    AppStopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LostEntry {
    pub session_id: String,
    pub host_id: String,
    pub team_lead_id: Option<String>,
    pub reason: LostReason,
    pub found_at: String,
    pub conversation: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum RestoreOutcome {
    Restored,
    StartedNotRecorded { reason: String },
    AlreadyRunning,
    NoConversation,
    Waiting,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RestoreResult {
    pub session_id: String,
    pub outcome: RestoreOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum MemberOutcome {
    Restored,
    Queued,
    NotRestored { reason: String },
    LeftStopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TeamRestoreReport {
    pub lead_id: String,
    pub members: Vec<(String, MemberOutcome)>,
    pub queue_restored: u32,
    pub queue_total: u32,
    pub messages_delivered: u32,
    pub messages_total: u32,
}

/// What `team_pending_discard` deletes for one lead (S-UB-5): saved tasks and saved messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PendingCount {
    pub tasks: u32,
    pub messages: u32,
}

/// The conversation finder of a new lost entry (S-UB-4): host, agent, worktree path.
pub(crate) type Finder =
    dyn Fn(&Host, crate::model::AgentKind, &str) -> Result<Option<String>> + Send + Sync;

#[derive(Default)]
struct Restores {
    active: HashSet<String>,
    hosts: HashMap<String, usize>,
}

pub fn is_lost(
    tmux_present: Option<bool>,
    verdict: BootVerdict,
    distro_stopped: bool,
) -> Option<LostReason> {
    if tmux_present != Some(false) || verdict == BootVerdict::Unknown {
        return None;
    }
    if distro_stopped {
        Some(LostReason::WslStopped)
    } else if verdict == BootVerdict::Changed {
        Some(LostReason::HostRebooted)
    } else {
        None
    }
}

pub struct RecoveryService {
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
    team: Option<Arc<crate::team::TeamService>>,
    terminal: Option<(
        Arc<crate::sessions::SessionService>,
        Arc<crate::sessions::terminal::TerminalRuntime>,
    )>,
    restores: Mutex<Restores>,
    changed: Condvar,
    finder: Option<Box<Finder>>,
}
impl RecoveryService {
    pub fn new(db: Arc<Db>) -> Self {
        Self {
            db,
            sink: Arc::new(NullSink),
            team: None,
            terminal: None,
            restores: Mutex::default(),
            changed: Condvar::new(),
            // Tests never reach a real host: they inject a finder with `with_finder`.
            finder: if cfg!(test) {
                None
            } else {
                Some(Box::new(
                    crate::hosts::conversation::find_conversation_background,
                ))
            },
        }
    }

    pub(crate) fn with_sink(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.sink = sink;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_finder(
        mut self,
        finder: impl Fn(&Host, crate::model::AgentKind, &str) -> Result<Option<String>>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.finder = Some(Box::new(finder));
        self
    }

    pub(crate) fn with_team(mut self, team: Arc<crate::team::TeamService>) -> Self {
        self.team = Some(team);
        self
    }

    pub fn team_restore(&self, lead_id: String) -> Result<TeamRestoreReport> {
        self.team
            .as_ref()
            .ok_or_else(|| crate::CoreError::Invalid("restore_unavailable".into()))?
            .restore(&lead_id)
    }

    pub fn team_pending_count(&self, lead_id: String) -> Result<PendingCount> {
        self.team
            .as_ref()
            .ok_or_else(|| crate::CoreError::Invalid("restore_unavailable".into()))?
            .pending_count(&lead_id)
    }

    /// Deletes nothing and fails with `pending_changed` when the rows no longer match `expected`.
    pub fn team_pending_discard(&self, lead_id: String, expected: PendingCount) -> Result<()> {
        self.team
            .as_ref()
            .ok_or_else(|| crate::CoreError::Invalid("restore_unavailable".into()))?
            .pending_discard(&lead_id, Some(expected))
    }

    pub(crate) fn with_terminal(
        mut self,
        sessions: Arc<crate::sessions::SessionService>,
        terminal: Arc<crate::sessions::terminal::TerminalRuntime>,
    ) -> Self {
        self.terminal = Some((sessions, terminal));
        self
    }

    pub fn restore(&self, session_ids: Vec<String>, fresh_agent: bool) -> Vec<RestoreResult> {
        self.restore_with_admitted(&session_ids, fresh_agent, &|id, fresh, permits| {
            let Some((sessions, terminal)) = &self.terminal else {
                return RestoreOutcome::Failed {
                    reason: "restore_unavailable".into(),
                };
            };
            let _deadline = crate::hosts::gate::CommandDeadline::new(Duration::from_secs(60));
            restore_outcome(terminal.restore_remote(sessions, id, fresh, permits))
        })
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn restore_with(
        &self,
        ids: &[String],
        fresh: bool,
        run: &impl Fn(&str, bool) -> RestoreOutcome,
    ) -> Vec<RestoreResult> {
        self.restore_with_admitted(ids, fresh, &|id, fresh, _| run(id, fresh))
    }

    fn restore_with_admitted(
        &self,
        ids: &[String],
        fresh: bool,
        run: &impl Fn(&str, bool, &[crate::hosts::maintenance::OperationPermit]) -> RestoreOutcome,
    ) -> Vec<RestoreResult> {
        let mut lost_changed = false;
        let results = ids.iter().map(|id| {
            let mut host = String::new();
            let outcome = (|| -> Result<RestoreOutcome> {
                let mut state = self.restores.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let row: Option<(String, Option<String>, bool, Option<String>)> = self.db.conn().query_row(
                    "SELECT host_id,lost_reason,EXISTS(SELECT 1 FROM settings WHERE key='recovery.restored:' || sessions.id AND (sessions.lost_reason IS NULL OR json_extract(value_json,'$')=COALESCE(sessions.lost_boot_id,(SELECT boot_id FROM host_boots WHERE host_id=sessions.host_id),'unknown'))),lost_boot_id FROM sessions WHERE id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
                ).optional()?;
                let Some((host_id, lost, restored, lost_boot)) = row else { return Ok(RestoreOutcome::Failed { reason: "session_not_found".into() }); };
                host = host_id;
                let lead_host: Option<String> = self.db.conn().query_row(
                    "SELECT lead.host_id FROM sessions s JOIN sessions lead ON lead.id=s.team_lead_id WHERE s.id=?1", [id], |r| r.get(0)
                ).optional()?;
                let permits = (|| -> Result<_> {
                    let mut permits = vec![crate::hosts::maintenance::permit(&host)?];
                    if let Some(lead_host) = lead_host.filter(|lead_host| lead_host != &host) {
                        permits.push(crate::hosts::maintenance::permit(&lead_host)?);
                    }
                    Ok(permits)
                })();
                let Ok(_permits) = permits else { return Ok(RestoreOutcome::Failed { reason: "host_maintenance".into() }); };
                if restored || state.active.contains(id) {
                    return Ok(RestoreOutcome::AlreadyRunning);
                }
                if lost.is_none() { return Ok(RestoreOutcome::Failed { reason: "session_not_lost".into() }); }
                state.active.insert(id.clone());
                while state.hosts.get(&host).copied().unwrap_or(0) >= 2 {
                    state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
                }
                *state.hosts.entry(host.clone()).or_default() += 1;
                drop(state);
                // Keep admission until the result is durable: another item must not race the ledger write.
                let mut outcome = run(id, fresh, &_permits);
                if matches!(outcome, RestoreOutcome::Restored | RestoreOutcome::AlreadyRunning) {
                    let save = (|| -> Result<bool> {
                        let mut conn = self.db.conn();
                        let tx = conn.transaction()?;
                        tx.execute("INSERT OR REPLACE INTO settings(key,value_json) SELECT 'recovery.restored:' || id,json_quote(COALESCE(lost_boot_id,(SELECT boot_id FROM host_boots WHERE host_id=sessions.host_id),'unknown')) FROM sessions WHERE id=?1 AND lost_boot_id IS ?2 AND lost_reason IS ?3", rusqlite::params![id,lost_boot,lost])?;
                        let changed = tx.execute("UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id=?1 AND lost_boot_id IS ?2 AND lost_reason IS ?3", rusqlite::params![id,lost_boot,lost])?;
                        tx.commit()?;
                        Ok(changed != 0)
                    })();
                    match save {
                        Ok(changed) => lost_changed |= changed,
                        Err(_) if outcome == RestoreOutcome::Restored => {
                            outcome = RestoreOutcome::StartedNotRecorded { reason: "ledger_write_failed".into() };
                        }
                        Err(_) => {}
                    }
                }
                let mut state = self.restores.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                state.active.remove(id);
                *state.hosts.get_mut(&host).expect("admitted host") -= 1;
                self.changed.notify_all();
                Ok(outcome)
            })().unwrap_or(RestoreOutcome::Failed { reason: "ledger_read_failed".into() });
            let key = match &outcome {
                RestoreOutcome::Restored => "restored",
                RestoreOutcome::StartedNotRecorded { .. } => "started_not_recorded",
                RestoreOutcome::AlreadyRunning => "already_running",
                RestoreOutcome::NoConversation => "no_conversation", RestoreOutcome::Waiting => "waiting", RestoreOutcome::Failed { .. } => "failed",
            };
            // Unknown request strings are not trusted session metadata and may contain command text.
            let log_id = uuid::Uuid::parse_str(id).ok().filter(|uuid| uuid.hyphenated().to_string() == *id).map(|_| id.as_str());
            crate::hosts::gate::ops_log(&host, log_id, "restore", key);
            RestoreResult { session_id: id.clone(), outcome }
        }).collect();
        if lost_changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        results
    }

    pub fn lost_list(&self) -> Result<Vec<LostEntry>> {
        self.lost_entries(false)
    }

    /// `include_dismissed`: also the entries Bỏ qua hid, for the session card's Khôi phục (S-UB-2).
    pub fn lost_entries(&self, include_dismissed: bool) -> Result<Vec<LostEntry>> {
        let conn = self.db.conn();
        let mut statement = conn.prepare("SELECT s.id,s.host_id,CASE WHEN s.team_role='lead' THEN s.id ELSE s.team_lead_id END,s.lost_reason,COALESCE(json_extract(f.value_json,'$'),s.updated_at),json_extract(c.value_json,'$') FROM sessions s LEFT JOIN settings f ON f.key='recovery.found:' || s.id LEFT JOIN settings c ON c.key='recovery.conversation:' || s.id WHERE s.lost_reason IS NOT NULL AND (?1 OR s.lost_dismissed=0) ORDER BY s.host_id,5,s.id")?;
        let rows = statement.query_map([include_dismissed], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<bool>>(5)?,
            ))
        })?;
        rows.map(|row| {
            let (session_id, host_id, team_lead_id, reason, found_at, conversation) = row?;
            Ok(LostEntry {
                session_id,
                host_id,
                team_lead_id,
                reason: serde_json::from_value(serde_json::Value::String(reason))
                    .map_err(|_| crate::CoreError::Invalid("invalid lost reason".into()))?,
                found_at,
                conversation,
            })
        })
        .collect()
    }

    pub fn lost_dismiss(&self, session_ids: &[String]) -> Result<()> {
        let changed = {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let mut changed = false;
            for id in session_ids {
                changed |= tx.execute(
                    "UPDATE sessions SET lost_dismissed=1 WHERE id=?1 AND lost_reason IS NOT NULL AND lost_dismissed=0",
                    [id],
                )? != 0;
            }
            tx.commit()?;
            changed
        };
        if changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        Ok(())
    }

    pub(crate) fn detect_host_with(
        &self,
        host: &Host,
        now: &BootId,
        running: Option<bool>,
        has: &mut dyn FnMut(&Host, &str) -> Option<bool>,
    ) -> Result<()> {
        let mut changed = false;
        let result = self.detect_host_rows(host, now, running, has, &mut changed);
        if changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        result
    }

    fn detect_host_rows(
        &self,
        host: &Host,
        now: &BootId,
        running: Option<bool>,
        has: &mut dyn FnMut(&Host, &str) -> Option<bool>,
        changed: &mut bool,
    ) -> Result<()> {
        if host.kind == HostKind::Local || running.is_none() {
            return Ok(());
        }
        let stopped = host.kind == HostKind::Wsl && running == Some(false);
        if running != Some(true) && !stopped {
            return Ok(());
        }
        // Release SQLite before any remote read (which can itself save a health reading).
        let sessions = {
            let conn = self.db.conn();
            let mut stmt = conn.prepare("SELECT s.id,s.boot_id FROM sessions s JOIN worktrees w ON w.id=s.worktree_id WHERE s.host_id=?1 AND s.mode='terminal' AND w.remote_repo_path IS NOT NULL AND s.state NOT IN ('exited','error')")?;
            let rows = stmt
                .query_map([&host.id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        // Every new entry is recorded (and listed) first; the conversation reads come after, one per new entry.
        let mut fresh = Vec::new();
        for (id, recorded) in sessions {
            let recorded = recorded
                .as_deref()
                .map(BootId::parse_stored)
                .unwrap_or_default();
            let tmux = if stopped { Some(false) } else { has(host, &id) };
            // A stopped distro proves its tmux is gone without an unavailable boot read.
            let judgement = if stopped {
                BootVerdict::Same
            } else {
                verdict(host.kind, &recorded, now)
            };
            let Some(mut reason) = is_lost(tmux, judgement, stopped) else {
                continue;
            };
            if !stopped && host.kind == HostKind::Wsl && recorded.windows == now.windows {
                reason = LostReason::WslRestarted;
            }
            if self.record(&id, &now.to_string(), reason)? {
                *changed = true;
                if reason != LostReason::WslStopped {
                    fresh.push(id);
                }
            }
        }
        for id in fresh {
            self.note_conversation(host, &id, &now.to_string());
        }
        Ok(())
    }

    /// Whether this made a new entry. A new entry's conversation is read afterwards (`note_conversation`); a stopped
    /// distro is never started for that, so a WslStopped entry is not read.
    fn record(&self, id: &str, boot: &str, reason: LostReason) -> Result<bool> {
        let text = serde_json::to_value(reason)
            .map_err(|_| crate::CoreError::Invalid("invalid lost reason".into()))?;
        let changed = {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            let changed = tx.execute("UPDATE sessions SET lost_boot_id=?2,lost_reason=?3,lost_dismissed=0 WHERE id=?1 AND (lost_boot_id IS NULL OR lost_boot_id<>?2)", rusqlite::params![id,boot,text.as_str()])?;
            if changed != 0 {
                tx.execute("INSERT OR REPLACE INTO settings(key,value_json) VALUES ('recovery.found:' || ?1,json_quote(?2))", rusqlite::params![id,crate::ids::now_rfc3339()])?;
                // The answer of an older entry goes with it: unknown until this entry's own read.
                tx.execute(
                    "DELETE FROM settings WHERE key='recovery.conversation:' || ?1",
                    [id],
                )?;
            }
            tx.commit()?;
            changed != 0
        };
        Ok(changed)
    }

    /// One Background read of the S-UB-4 finder per new entry; a failed read leaves the answer unknown.
    fn note_conversation(&self, host: &Host, id: &str, boot: &str) {
        let Some(find) = &self.finder else { return };
        let row = self.db.conn().query_row("SELECT s.agent,NULLIF(COALESCE(w.path,p.root_path),'') FROM sessions s JOIN projects p ON p.id=s.project_id LEFT JOIN worktrees w ON w.id=s.worktree_id WHERE s.id=?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        let Ok((agent, path)) = row else { return };
        let Ok(agent) = serde_json::from_value(serde_json::Value::String(agent)) else {
            return;
        };
        // SQLite is released here: the read may wait at the gate.
        let Ok(found) = find(host, agent, &path) else {
            return;
        };
        // Only for the entry it was read for: a newer boot's entry waits for its own read.
        if let Err(error) = self.db.conn().execute("INSERT OR REPLACE INTO settings(key,value_json) SELECT 'recovery.conversation:' || id,json(?2) FROM sessions WHERE id=?1 AND lost_boot_id=?3", rusqlite::params![id, if found.is_some() { "true" } else { "false" }, boot]) {
            tracing::warn!(code = ?error.sqlite_error_code(), "cannot save the conversation answer");
        }
    }

    pub(crate) fn detect_host(&self, host: &Host, now: &BootId) -> Result<()> {
        let running = running(host);
        self.detect_host_with(host, now, running, &mut has_session)
    }

    /// A successful User boot read has already established SSH reachability.
    pub(crate) fn detect_rebooted_host(
        &self,
        host: &Host,
        now: &BootId,
        has: &mut dyn FnMut(&Host, &str) -> Option<bool>,
    ) -> Result<()> {
        self.detect_host_with(host, now, Some(true), has)
    }

    pub(crate) fn reconnect(&self, host: &Host) -> Result<()> {
        let ready = running(host);
        let now = self.read_boot(host, ready, true)?;
        self.detect_host_with(host, &now, ready, &mut has_session)?;
        // Reconnect is not Restore: do not let the existing attach path boot a distro.
        if host.kind == HostKind::Wsl && ready != Some(true) {
            return Err(crate::CoreError::Invalid(
                "WSL distro is not running".into(),
            ));
        }
        Ok(())
    }

    /// Record the verdict for the one target whose has-session returned not found.
    pub(crate) fn record_missing(
        &self,
        id: &str,
        host: &Host,
        now: &BootId,
        stopped: bool,
    ) -> Result<()> {
        let stored: Option<String> = self.db.conn().query_row(
            "SELECT boot_id FROM sessions WHERE id=?1 AND host_id=?2",
            rusqlite::params![id, host.id],
            |r| r.get(0),
        )?;
        let recorded = stored
            .as_deref()
            .map(BootId::parse_stored)
            .unwrap_or_default();
        let stopped = host.kind == HostKind::Wsl && stopped;
        let judgement = if stopped {
            BootVerdict::Same
        } else {
            verdict(host.kind, &recorded, now)
        };
        if let Some(mut reason) = is_lost(Some(false), judgement, stopped) {
            if !stopped && host.kind == HostKind::Wsl && recorded.windows == now.windows {
                reason = LostReason::WslRestarted;
            }
            if self.record(id, &now.to_string(), reason)? {
                if reason != LostReason::WslStopped {
                    self.note_conversation(host, id, &now.to_string());
                }
                self.sink.emit(CoreEvent::LostChanged);
            }
        }
        Ok(())
    }

    fn read_boot(&self, host: &Host, running: Option<bool>, user: bool) -> Result<BootId> {
        if running == Some(true) {
            let health = if user {
                crate::hosts::health::read_now(host)
            } else {
                crate::hosts::health::read_background(host, &|| true)
            }
            .ok()
            .flatten();
            if let Some(ref health) = health {
                crate::hosts::boot::save_host_read(&self.db, host, health)?;
            }
            Ok(BootId::from_health(host.kind, health.as_ref()))
        } else {
            let stored: Option<String> = self
                .db
                .conn()
                .query_row(
                    "SELECT boot_id FROM host_boots WHERE host_id=?1",
                    [&host.id],
                    |r| r.get(0),
                )
                .optional()?;
            let mut boot = stored
                .as_deref()
                .map(BootId::parse_stored)
                .unwrap_or_default();
            if host.kind == HostKind::Wsl {
                boot.windows = crate::hosts::boot::windows_boot_part();
            }
            Ok(boot)
        }
    }

    pub(crate) fn startup(&self) -> (Result<()>, bool) {
        self.startup_with(
            &mut running,
            &mut |host, ready| self.read_boot(host, ready, false),
            &mut has_session,
        )
    }

    fn startup_with(
        &self,
        running: &mut dyn FnMut(&Host) -> Option<bool>,
        read_boot: &mut dyn FnMut(&Host, Option<bool>) -> Result<BootId>,
        has: &mut dyn FnMut(&Host, &str) -> Option<bool>,
    ) -> (Result<()>, bool) {
        let mut changed = false;
        let result = (|| {
            for host in crate::hosts::HostService::new(self.db.clone()).list()? {
                let owned: bool = self.db.conn().query_row("SELECT EXISTS(SELECT 1 FROM sessions s JOIN worktrees w ON w.id=s.worktree_id WHERE s.host_id=?1 AND s.mode='terminal' AND w.remote_repo_path IS NOT NULL AND s.state NOT IN ('exited','error'))", [&host.id], |r| r.get(0))?;
                if host.kind == HostKind::Local || !owned {
                    continue;
                }
                let running = running(&host);
                let now = read_boot(&host, running)?;
                self.detect_host_rows(&host, &now, running, has, &mut changed)?;
            }
            Ok(())
        })();
        (result, changed)
    }
    pub(crate) fn detect_stopped(&self, host: &Host) -> Result<()> {
        let now = self.read_boot(host, Some(false), false)?;
        self.detect_host_with(host, &now, Some(false), &mut |_, _| None)
    }

    #[cfg(feature = "testing")]
    pub fn startup_stopped_for_test(&self) -> Result<()> {
        let (result, changed) = self.startup_with(
            &mut |_| Some(false),
            &mut |_, _| Ok(BootId::default()),
            &mut |_, _| panic!("detection must not probe a stopped host"),
        );
        if changed {
            self.sink.emit(CoreEvent::LostChanged);
        }
        result
    }
}

/// What a restore that ended with `result` reports. A spent budget is a timeout whichever step spent it: the gate's own
/// per-command budget (a sub-step) ends before the 60 s of the whole restore, and only the whole one is seen by
/// `gate::remaining`.
pub(crate) fn restore_outcome(result: Result<RestoreOutcome>) -> RestoreOutcome {
    result.unwrap_or_else(|error| match error {
        crate::CoreError::DeadlineExceeded => RestoreOutcome::Failed {
            reason: "restore_timed_out".into(),
        },
        _ if crate::hosts::gate::remaining(Duration::from_secs(60)).is_zero() => {
            RestoreOutcome::Failed {
                reason: "restore_timed_out".into(),
            }
        }
        crate::CoreError::Coded {
            code: crate::error::ErrorCode::TerminalLimit,
            ..
        } => RestoreOutcome::Waiting,
        crate::CoreError::Invalid(ref text)
            if text.starts_with("Too many terminals open (limit ") =>
        {
            RestoreOutcome::Waiting
        }
        _ => RestoreOutcome::Failed {
            reason: "restore_failed".into(),
        },
    })
}

pub(crate) fn running(host: &Host) -> Option<bool> {
    if host.kind == HostKind::Wsl {
        let names = crate::monitor::remote::read_wsl_running()?;
        Some(crate::monitor::remote::may_probe(
            host.distro.as_deref()?,
            &names,
        ))
    } else {
        Some(true)
    }
}

pub(crate) fn wsl_running(host: &Host) -> bool {
    wsl_ready(host, crate::monitor::remote::read_wsl_running)
}

/// A stopped WSL distro is never started by `wsl.exe -d`: only a distro of the latest `--running` read may run a command;
/// a host that is not WSL needs no read, and a WSL host without a distro name is not asked. Every probe builds its
/// `ready` from this, with the reader passed in, so that a test can put a pretend reader behind the production code.
pub(crate) fn wsl_ready(host: &Host, read_running: impl FnOnce() -> Option<Vec<String>>) -> bool {
    host.kind != HostKind::Wsl
        || host.distro.as_deref().is_some_and(|distro| {
            read_running()
                .is_some_and(|running| crate::monitor::remote::may_probe(distro, &running))
        })
}

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const HAS_SESSION_TIMEOUT: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const HAS_SESSION_SCRIPT: &str =
    "export LC_ALL=C\ntmux -L \"$1\" has-session -t \"$2\"; code=$?; echo; echo @@ac-has:$code";
pub(crate) fn has_session(host: &Host, id: &str) -> Option<bool> {
    use crate::hosts::{
        exec::host_argv,
        gate::{HostGate, Priority},
    };
    let uuid = uuid::Uuid::parse_str(id).ok()?;
    if uuid.hyphenated().to_string() != id {
        return None;
    }
    let socket = format!("ac-{id}");
    let target = format!("=ac-{}", &uuid.simple().to_string()[24..]);
    let (program, args) = host_argv(
        host,
        None,
        "sh",
        &["-c", HAS_SESSION_SCRIPT, "sh", &socket, &target],
    )
    .ok()?;
    let mut command = crate::proc::cmd(program);
    command.args(args);
    let output = HostGate::global()
        .run_if(
            &host.id,
            Priority::Background,
            Some(HAS_SESSION_TIMEOUT),
            || running(host) == Some(true),
            command,
            HAS_SESSION_TIMEOUT,
        )
        .ok()??;
    if !output.success {
        return None;
    }
    match output.stdout.lines().last() {
        Some("@@ac-has:0") => Some(true),
        Some("@@ac-has:1")
            if output.stderr.starts_with("can't find session:")
                || output.stderr.starts_with("no server running on ")
                || output.stderr.starts_with("error connecting to ")
                    && output.stderr.contains("No such file or directory") =>
        {
            Some(false)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::boot::{BootId, BootVerdict};
    use crate::model::Host;
    use std::sync::Arc;

    // S-UB-7: follow delegates to the existing conservative lost detector.
    #[test]
    fn reboot_back_marks_lost_only_when_tmux_is_missing() {
        for present in [Some(true), None, Some(false)] {
            let (service, host) = fixture();
            service
                .detect_host_with(
                    &host,
                    &BootId {
                        windows: None,
                        linux: Some("new".into()),
                    },
                    Some(true),
                    &mut |_, _| present,
                )
                .unwrap();
            let lost = service.lost_list().unwrap();
            assert_eq!(lost.len(), usize::from(present == Some(false)));
            if let Some(entry) = lost.first() {
                assert_eq!(entry.reason, LostReason::HostRebooted);
            }
        }
    }

    // S-UB-3
    #[test]
    fn stopped_distro_started_only_by_restore() {
        crate::sessions::terminal::assert_stopped_distro_started_only_by_restore();
        // Production probes must recheck after admission, not just before queuing.
        // (The behaviour is proved per entry point by hosts::gate::stopped_while_queued_probe_paths_run_nothing.)
        for source in [
            include_str!("../hosts/preflight.rs"),
            include_str!("../hosts/ports.rs"),
            include_str!("../hosts/health.rs"),
            include_str!("../hosts/conversation.rs"),
            include_str!("../git/mod.rs"),
        ] {
            let production = source.split("#[cfg(test)]").next().unwrap();
            assert!(
                production.contains(".run_if"),
                "probe can start a stopped distro"
            );
            assert!(production.contains("wsl_ready(host"));
        }
        let mut callers = Vec::new();
        fn scan(
            root: &std::path::Path,
            path: &std::path::Path,
            callers: &mut Vec<(String, String)>,
        ) {
            let test_module =
                regex::Regex::new(r"(?m)^#\[cfg\(test\)\]\r?\n(?:pub\(crate\) )?mod ").unwrap();
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(root, &path, callers);
                    continue;
                }
                if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                let production = test_module
                    .find(&source)
                    .map_or(source.as_str(), |m| &source[..m.start()]);
                let tokens = crate::hosts::gate::tests::rust_tokens(production);
                let mut function = "";
                for (i, token) in tokens.iter().enumerate() {
                    if *token == "fn" {
                        function = tokens[i + 1];
                    }
                    if *token == "start_stopped_distro_for_restore"
                        && i > 0
                        && tokens[i - 1] != "fn"
                        && tokens.get(i + 1) == Some(&"(")
                    {
                        callers.push((
                            path.strip_prefix(root)
                                .unwrap()
                                .to_string_lossy()
                                .replace('\\', "/"),
                            function.to_owned(),
                        ));
                    }
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        scan(&root, &root, &mut callers);
        assert_eq!(
            callers,
            [(
                "sessions/terminal.rs".into(),
                "restore_remote_with_admitted".into()
            )],
            "only restore entry may start a distro"
        );
    }

    fn fixture() -> (RecoveryService, Host) {
        let db = Arc::new(crate::db::Db::open_in_memory().unwrap());
        db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','.','folder','blue','now');
            INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','.','main');
            INSERT INTO hosts(id,kind,name,target,enabled) VALUES ('ssh:demo','ssh','Demo','demo',1);
            INSERT INTO worktrees(id,repo_id,path,branch,base_ref,created_at,remote_repo_path) VALUES ('wt','r','/srv/work','b','main','now','/srv/repo');
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id) VALUES
            ('019a9c20-1234-7000-8000-000000000001','p','wt','ssh:demo','demo','otter','claude','terminal','disconnected','now','now','-/old');").unwrap();
        let host = crate::hosts::HostService::new(db.clone())
            .get("ssh:demo")
            .unwrap();
        (RecoveryService::new(db), host)
    }

    fn lost_fixture() -> (RecoveryService, String) {
        let (service, host) = fixture();
        detect(&service, &host, "new");
        let id = service.lost_list().unwrap()[0].session_id.clone();
        (service, id)
    }

    // S-UB-3
    #[test]
    fn restore_finalize_keeps_newer_lost_entry() {
        for reason in [LostReason::HostRebooted, LostReason::AppStopped] {
            let (service, id) = lost_fixture();
            let before = service
                .db
                .conn()
                .query_row(
                    "SELECT lost_boot_id FROM sessions WHERE id=?1",
                    [&id],
                    |r| r.get::<_, String>(0),
                )
                .unwrap();
            service.restore_with(std::slice::from_ref(&id), true, &|_, _| {
                // Exercise both a newer boot and a changed reason on the same boot.
                let boot = if reason == LostReason::AppStopped {
                    before.as_str()
                } else {
                    "-/newer"
                };
                let reason = serde_json::to_value(reason).unwrap();
                service
                    .db
                    .conn()
                    .execute(
                        "UPDATE sessions SET lost_boot_id=?2,lost_reason=?3 WHERE id=?1",
                        rusqlite::params![id, boot, reason.as_str()],
                    )
                    .unwrap();
                RestoreOutcome::Restored
            });
            assert_eq!(
                service.lost_list().unwrap().len(),
                1,
                "newer Lost must survive finalize"
            );
            let marker: bool = service
                .db
                .conn()
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM settings WHERE key='recovery.restored:' || ?1)",
                    [&id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(!marker, "must not mark a newer Lost as restored");
        }
    }

    // S-UB-8
    #[test]
    fn restore_forwards_admission_until_recorded() {
        let (service, id) = lost_fixture();
        let host = "ssh:restore-admitted-record";
        service.db.conn().execute("INSERT INTO hosts(id,kind,name,target,enabled) VALUES (?1,'ssh','Restore','restore-admitted-record',1)", [host]).unwrap();
        service
            .db
            .conn()
            .execute("UPDATE sessions SET host_id=?1 WHERE id=?2", [host, &id])
            .unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (continue_tx, continue_rx) = std::sync::mpsc::channel();
        let continue_rx = std::sync::Mutex::new(continue_rx);
        std::thread::scope(|scope| {
            let restoring = scope.spawn(|| {
                service.restore_with_admitted(std::slice::from_ref(&id), true, &|_, _, permits| {
                    entered_tx.send(()).unwrap();
                    continue_rx.lock().unwrap().recv().unwrap();
                    assert_eq!(permits.len(), 1, "restore must forward its admission");
                    assert!(
                        crate::hosts::maintenance::permits_for_hosts([host], permits).is_ok(),
                        "admitted restore must survive a new hold"
                    );
                    RestoreOutcome::Restored
                })
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let holding = scope.spawn(|| {
                let guard = crate::hosts::maintenance::hold_for_op(host);
                assert!(
                    service.lost_list().unwrap().is_empty(),
                    "hold returned before restore outcome was durable"
                );
                guard
            });
            crate::hosts::maintenance::wait_until_held(host);
            continue_tx.send(()).unwrap();
            let result = restoring.join().unwrap();
            assert_eq!(result[0].outcome, RestoreOutcome::Restored);
            drop(holding.join().unwrap());
        });
    }

    // S-UB-3
    #[test]
    fn restore_checks_preflight_and_ownership() {
        crate::sessions::terminal::assert_restore_checks_preflight_and_ownership();
    }

    // S-UB-3
    #[test]
    fn restore_reattaches_when_tmux_still_there() {
        crate::sessions::terminal::assert_restore_reattaches_when_tmux_still_there();
        let (service, id) = lost_fixture();
        let result = service.restore_with(std::slice::from_ref(&id), false, &|_, _| {
            RestoreOutcome::AlreadyRunning
        });
        assert_eq!(result[0].outcome, RestoreOutcome::AlreadyRunning);
        assert!(service.lost_list().unwrap().is_empty());
    }

    // S-UB-3
    #[test]
    fn restore_all_two_per_host() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (service, id) = lost_fixture();
        let second = "019a9c20-1234-7000-8000-000000000002";
        let third = "019a9c20-1234-7000-8000-000000000003";
        for next in [second, third] {
            service.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,lost_reason,lost_boot_id) VALUES (?1,'p','wt','ssh:demo','demo','otter','claude','terminal','disconnected','now','now','host_rebooted','-/new')", [next]).unwrap();
        }
        let active = AtomicUsize::new(0);
        let maximum = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for id in [id.as_str(), second, third] {
                let (service, active, maximum) = (&service, &active, &maximum);
                scope.spawn(move || {
                    service.restore_with(&[id.into()], false, &|_, _| {
                        let count = active.fetch_add(1, Ordering::SeqCst) + 1;
                        maximum.fetch_max(count, Ordering::SeqCst);
                        assert!(count <= 2);
                        std::thread::sleep(Duration::from_millis(30));
                        active.fetch_sub(1, Ordering::SeqCst);
                        RestoreOutcome::Restored
                    });
                });
            }
        });
        assert!(maximum.load(Ordering::SeqCst) <= 2);
        assert!(service.lost_list().unwrap().is_empty());
    }

    // S-UB-3
    #[test]
    fn restore_respects_max_terminals() {
        crate::sessions::terminal::assert_restore_respects_max_terminals();
        let (service, id) = lost_fixture();
        assert_eq!(
            service.restore_with(&[id], false, &|_, _| RestoreOutcome::Waiting)[0].outcome,
            RestoreOutcome::Waiting
        );
        assert_eq!(service.lost_list().unwrap().len(), 1);
        let source = include_str!("../sessions/terminal.rs");
        assert!(source.contains("reserve_restore"));
    }

    // S-UB-3
    #[test]
    fn double_restore_is_one() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (service, id) = lost_fixture();
        let calls = AtomicUsize::new(0);
        let restore = |_: &str, _: bool| {
            calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            RestoreOutcome::Restored
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| service.restore_with(std::slice::from_ref(&id), false, &restore));
            }
        });
        service.restore_with(&[id], false, &restore);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    // S-UB-3
    #[test]
    fn failed_item_stays_in_ledger() {
        let (service, id) = lost_fixture();
        let fail = RestoreOutcome::Failed {
            reason: "preflight_failed".into(),
        };
        assert_eq!(
            service.restore_with(&[id], false, &|_, _| fail.clone())[0].outcome,
            fail
        );
        assert_eq!(service.lost_list().unwrap().len(), 1);
    }

    // S-UB-3
    #[test]
    fn no_conversation_needs_explicit_fresh_agent() {
        crate::sessions::terminal::assert_no_conversation_needs_explicit_fresh_agent();
        let (service, id) = lost_fixture();
        let restore = |_: &str, fresh| {
            if fresh {
                RestoreOutcome::Restored
            } else {
                RestoreOutcome::NoConversation
            }
        };
        assert_eq!(
            service.restore_with(std::slice::from_ref(&id), false, &restore)[0].outcome,
            RestoreOutcome::NoConversation
        );
        assert_eq!(service.lost_list().unwrap().len(), 1);
        assert_eq!(
            service.restore_with(&[id], true, &restore)[0].outcome,
            RestoreOutcome::Restored
        );
    }

    // S-UB-3
    #[test]
    fn restore_logs_without_command_lines() {
        let (service, id) = lost_fixture();
        let events = crate::hosts::gate::log_capture::capture(|| {
            service.restore_with(std::slice::from_ref(&id), false, &|_, _| {
                RestoreOutcome::Failed {
                    reason: "secret command output".into(),
                }
            });
        });
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].target, "ac::ops");
        assert_eq!(events[0].fields["action"], "restore");
        assert_eq!(events[0].fields["outcome"], "failed");
        assert_eq!(events[0].fields["session"], id);
        assert!(!format!("{events:?}").contains("secret"));
    }

    // S-UB-3
    #[test]
    fn restore_sub_step_deadline_is_restore_timed_out() {
        use crate::CoreError;
        // A step's own budget ends before the restore's 60 s: the steps report it, and it is a timeout.
        crate::sessions::terminal::assert_sub_step_deadline_is_restore_timed_out();
        let timed_out = RestoreOutcome::Failed {
            reason: "restore_timed_out".into(),
        };
        assert_eq!(restore_outcome(Err(CoreError::DeadlineExceeded)), timed_out);
        assert_eq!(
            restore_outcome(Err(CoreError::Invalid("x".into()))),
            RestoreOutcome::Failed {
                reason: "restore_failed".into()
            }
        );
        assert_eq!(
            restore_outcome(Err(CoreError::Invalid(
                "Too many terminals open (limit 2)".into()
            ))),
            RestoreOutcome::Waiting
        );
        assert_eq!(
            restore_outcome(Ok(RestoreOutcome::Restored)),
            RestoreOutcome::Restored
        );
        // The whole budget spent: any error is a timeout.
        let _spent = crate::hosts::gate::CommandDeadline::new(Duration::ZERO);
        assert_eq!(
            restore_outcome(Err(CoreError::Invalid("x".into()))),
            timed_out
        );
    }

    // S-GL-13
    #[test]
    fn restore_coded_terminal_limit_waits() {
        let terminal_limit = || {
            Err(crate::CoreError::coded(
                crate::error::ErrorCode::TerminalLimit,
                "Too many terminals open (limit 2)",
            ))
        };
        assert_eq!(restore_outcome(terminal_limit()), RestoreOutcome::Waiting);

        let _spent = crate::hosts::gate::CommandDeadline::new(Duration::ZERO);
        assert_eq!(
            restore_outcome(terminal_limit()),
            RestoreOutcome::Failed {
                reason: "restore_timed_out".into(),
            }
        );
    }

    fn boot(linux: &str) -> BootId {
        BootId {
            windows: None,
            linux: Some(linux.into()),
        }
    }
    fn detect(service: &RecoveryService, host: &Host, linux: &str) {
        service
            .detect_host_with(host, &boot(linux), Some(true), &mut |_, _| Some(false))
            .unwrap();
    }

    // S-UB-2
    #[test]
    fn lost_needs_missing_tmux_and_changed_boot() {
        for tmux in [None, Some(true), Some(false)] {
            assert_eq!(
                is_lost(tmux, BootVerdict::Changed, false),
                (tmux == Some(false)).then_some(LostReason::HostRebooted)
            );
        }
    }
    // S-UB-2
    #[test]
    fn same_boot_missing_tmux_is_ended_not_lost() {
        assert_eq!(is_lost(Some(false), BootVerdict::Same, false), None);
    }
    // S-UB-2
    #[test]
    fn unknown_boot_never_lost() {
        for stopped in [false, true] {
            assert_eq!(is_lost(Some(false), BootVerdict::Unknown, stopped), None);
        }
    }
    // S-UB-2
    #[test]
    fn stopped_distro_lost_without_starting_it() {
        let (service, mut host) = fixture();
        host.kind = crate::model::HostKind::Wsl;
        host.distro = Some("ac-test-demo".into());
        service
            .detect_host_with(&host, &boot("new"), Some(false), &mut |_, _| {
                panic!("must not enter stopped distro")
            })
            .unwrap();
        assert_eq!(
            service.lost_list().unwrap()[0].reason,
            LostReason::WslStopped
        );
    }
    // S-UB-2
    #[test]
    fn entry_once_per_boot() {
        let (service, host) = fixture();
        detect(&service, &host, "new");
        let first = service.lost_list().unwrap();
        assert_eq!(first.len(), 1);
        detect(&service, &host, "new");
        assert_eq!(service.lost_list().unwrap(), first);
    }
    // S-UB-2
    #[test]
    fn dismissed_stays_dismissed_for_that_boot() {
        let (service, host) = fixture();
        detect(&service, &host, "new");
        let entries = service.lost_list().unwrap();
        service
            .lost_dismiss(&[entries[0].session_id.clone()])
            .unwrap();
        detect(&service, &host, "new");
        assert!(service.lost_list().unwrap().is_empty());
        detect(&service, &host, "next");
        assert_eq!(service.lost_list().unwrap().len(), 1);
    }
    // S-UB-2
    #[test]
    fn startup_detection_runs_has_session_only_on_running_hosts() {
        let (service, _) = fixture();
        service.db.conn().execute_batch("INSERT INTO hosts(id,kind,name,distro,enabled) VALUES ('wsl:demo','wsl','WSL','ac-test-demo',1), ('wsl:unknown','wsl','Unknown','ac-test-unknown',1), ('local','local','Local',1,1);
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
            SELECT 'stopped',project_id,worktree_id,'wsl:demo',title,creature,agent,mode,state,created_at,updated_at,boot_id FROM sessions LIMIT 1;
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
            SELECT 'unknown',project_id,worktree_id,'wsl:unknown',title,creature,agent,mode,state,created_at,updated_at,boot_id FROM sessions LIMIT 1;
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
            SELECT 'unowned',project_id,NULL,'ssh:demo',title,creature,agent,mode,state,created_at,updated_at,boot_id FROM sessions LIMIT 1;
            INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id)
            SELECT 'local',project_id,worktree_id,'local',title,creature,agent,mode,state,created_at,updated_at,boot_id FROM sessions LIMIT 1;").unwrap();
        let mut calls = Vec::new();
        let (result, changed) = service.startup_with(
            &mut |host| match host.id.as_str() {
                "ssh:demo" => Some(true),
                "wsl:demo" => Some(false),
                "wsl:unknown" => None,
                _ => panic!("local must be skipped"),
            },
            &mut |_, _| Ok(boot("new")),
            &mut |host, id| {
                calls.push((host.id.clone(), id.to_owned()));
                Some(true)
            },
        );
        result.unwrap();
        assert!(changed);
        assert_eq!(
            calls,
            [(
                "ssh:demo".to_owned(),
                "019a9c20-1234-7000-8000-000000000001".to_owned()
            )]
        );
        let lost = service.lost_list().unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].session_id, "stopped");
        assert_eq!(lost[0].reason, LostReason::WslStopped);
    }

    // S-UB-2
    #[test]
    fn wsl_reason_distinguishes_windows_and_linux_restart() {
        for (windows, linux, expected) in [
            (Some("1"), Some("new"), Some(LostReason::WslRestarted)),
            (Some("2"), Some("old"), Some(LostReason::HostRebooted)),
            (Some("2"), None, Some(LostReason::HostRebooted)),
            (None, Some("new"), None),
            (Some("1"), None, None),
        ] {
            let (service, mut host) = fixture();
            service
                .db
                .conn()
                .execute("UPDATE sessions SET boot_id='1/old'", [])
                .unwrap();
            host.kind = HostKind::Wsl;
            let now = BootId {
                windows: windows.map(str::to_owned),
                linux: linux.map(str::to_owned),
            };
            service
                .detect_host_with(&host, &now, Some(true), &mut |_, _| Some(false))
                .unwrap();
            assert_eq!(
                service.lost_list().unwrap().first().map(|e| e.reason),
                expected
            );
        }
    }

    // S-UB-4
    #[test]
    fn conversation_read_once_per_new_entry() {
        use std::sync::Mutex;
        const ID: &str = "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
        for (answer, expected) in [(0, Some(true)), (1, Some(false)), (2, None)] {
            let (service, host) = fixture();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let seen = calls.clone();
            let service = service.with_finder(move |host, agent, path| {
                seen.lock()
                    .unwrap()
                    .push((host.id.clone(), agent, path.to_owned()));
                match answer {
                    0 => Ok(Some(ID.into())),
                    1 => Ok(None),
                    _ => Err(crate::CoreError::Process("read failed".into())),
                }
            });
            detect(&service, &host, "new");
            detect(&service, &host, "new");
            for _ in 0..3 {
                assert_eq!(service.lost_list().unwrap()[0].conversation, expected);
            }
            assert_eq!(
                *calls.lock().unwrap(),
                [(
                    "ssh:demo".to_owned(),
                    crate::model::AgentKind::Claude,
                    "/srv/work".to_owned()
                )],
                "one read per new entry"
            );
            // A new boot is a new entry: the old answer goes with the old entry and the finder runs again.
            detect(&service, &host, "next");
            assert_eq!(calls.lock().unwrap().len(), 2);
            assert_eq!(service.lost_list().unwrap()[0].conversation, expected);
        }
        // A stopped distro is never started for this: no read, the answer stays unknown.
        let (service, mut host) = fixture();
        host.kind = HostKind::Wsl;
        host.distro = Some("ac-test-demo".into());
        let service = service.with_finder(|_, _, _| panic!("must not read a stopped distro"));
        service
            .detect_host_with(&host, &boot("new"), Some(false), &mut |_, _| {
                panic!("stopped")
            })
            .unwrap();
        assert_eq!(service.lost_list().unwrap()[0].conversation, None);
    }

    // S-UB-2
    #[test]
    fn detection_lists_every_new_entry_before_any_finder_read() {
        use std::sync::Mutex;
        let (service, host) = fixture();
        service.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id) SELECT '019a9c20-1234-7000-8000-000000000002',project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at,boot_id FROM sessions LIMIT 1", []).unwrap();
        let db = service.db.clone();
        let listed = Arc::new(Mutex::new(Vec::new()));
        let seen = listed.clone();
        let service = service.with_finder(move |_, _, _| {
            let n: i64 = db
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE lost_reason IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            seen.lock().unwrap().push(n);
            Ok(None)
        });
        detect(&service, &host, "new");
        // Two new entries, one read each, and both were visible before the first read.
        assert_eq!(*listed.lock().unwrap(), [2, 2]);
    }

    // S-UB-2
    #[test]
    fn dismissed_lost_session_keeps_restore() {
        let (service, id) = lost_fixture();
        service.lost_dismiss(std::slice::from_ref(&id)).unwrap();
        assert!(service.lost_list().unwrap().is_empty());
        // The session card still finds it, and restore takes it.
        let card: Vec<_> = service
            .lost_entries(true)
            .unwrap()
            .into_iter()
            .map(|e| e.session_id)
            .collect();
        assert_eq!(card, std::slice::from_ref(&id));
        let result = service.restore_with(std::slice::from_ref(&id), false, &|_, _| {
            RestoreOutcome::Restored
        });
        assert_eq!(result[0].outcome, RestoreOutcome::Restored);
        assert!(service.lost_entries(true).unwrap().is_empty());
    }

    // S-UB-2
    #[test]
    fn lost_ledger_survives_service_recreation_and_preserves_found_at() {
        let (service, host) = fixture();
        detect(&service, &host, "new");
        let entries = service.lost_list().unwrap();
        let reopened = RecoveryService::new(service.db.clone());
        assert_eq!(reopened.lost_list().unwrap(), entries);
        reopened
            .db
            .conn()
            .execute("UPDATE sessions SET updated_at='later'", [])
            .unwrap();
        assert_eq!(reopened.lost_list().unwrap(), entries);
        reopened
            .lost_dismiss(&[entries[0].session_id.clone(), "missing".into()])
            .unwrap();
        reopened
            .lost_dismiss(&[entries[0].session_id.clone()])
            .unwrap();
        assert!(service.lost_list().unwrap().is_empty());
    }
}
