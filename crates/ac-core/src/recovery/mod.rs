use crate::{
    db::Db,
    hosts::boot::{verdict, BootId, BootVerdict},
    model::{Host, HostKind},
    Result,
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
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
}
impl RecoveryService {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    pub fn lost_list(&self) -> Result<Vec<LostEntry>> {
        let conn = self.db.conn();
        let mut statement = conn.prepare("SELECT s.id,s.host_id,CASE WHEN s.team_role='lead' THEN s.id ELSE s.team_lead_id END,s.lost_reason,COALESCE(json_extract(f.value_json,'$'),s.updated_at) FROM sessions s LEFT JOIN settings f ON f.key='recovery.found:' || s.id WHERE s.lost_reason IS NOT NULL AND s.lost_dismissed=0 ORDER BY s.host_id,5,s.id")?;
        let rows = statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        rows.map(|row| {
            let (session_id, host_id, team_lead_id, reason, found_at) = row?;
            Ok(LostEntry {
                session_id,
                host_id,
                team_lead_id,
                reason: serde_json::from_value(serde_json::Value::String(reason))
                    .map_err(|_| crate::CoreError::Invalid("invalid lost reason".into()))?,
                found_at,
                conversation: None,
            })
        })
        .collect()
    }

    pub fn lost_dismiss(&self, session_ids: &[String]) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        for id in session_ids {
            tx.execute(
                "UPDATE sessions SET lost_dismissed=1 WHERE id=?1 AND lost_reason IS NOT NULL",
                [id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn detect_host_with(
        &self,
        host: &Host,
        now: &BootId,
        running: Option<bool>,
        has: &mut dyn FnMut(&Host, &str) -> Option<bool>,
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
            self.record(&id, &now.to_string(), reason)?;
        }
        Ok(())
    }

    fn record(&self, id: &str, boot: &str, reason: LostReason) -> Result<()> {
        let reason = serde_json::to_value(reason)
            .map_err(|_| crate::CoreError::Invalid("invalid lost reason".into()))?;
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let changed = tx.execute("UPDATE sessions SET lost_boot_id=?2,lost_reason=?3,lost_dismissed=0 WHERE id=?1 AND (lost_boot_id IS NULL OR lost_boot_id<>?2)", rusqlite::params![id,boot,reason.as_str()])?;
        if changed != 0 {
            tx.execute("INSERT OR REPLACE INTO settings(key,value_json) VALUES ('recovery.found:' || ?1,json_quote(?2))", rusqlite::params![id,crate::ids::now_rfc3339()])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn detect_host(&self, host: &Host, now: &BootId) -> Result<()> {
        let running = running(host);
        self.detect_host_with(host, now, running, &mut has_session)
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

    pub(crate) fn startup(&self) -> Result<()> {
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
    ) -> Result<()> {
        for host in crate::hosts::HostService::new(self.db.clone()).list()? {
            let owned: bool = self.db.conn().query_row("SELECT EXISTS(SELECT 1 FROM sessions s JOIN worktrees w ON w.id=s.worktree_id WHERE s.host_id=?1 AND s.mode='terminal' AND w.remote_repo_path IS NOT NULL AND s.state NOT IN ('exited','error'))", [&host.id], |r| r.get(0))?;
            if host.kind == HostKind::Local || !owned {
                continue;
            }
            let running = running(&host);
            let now = read_boot(&host, running)?;
            self.detect_host_with(&host, &now, running, has)?;
        }
        Ok(())
    }
}

fn running(host: &Host) -> Option<bool> {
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

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const HAS_SESSION_TIMEOUT: Duration = Duration::from_secs(20);
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
const HAS_SESSION_SCRIPT: &str =
    "export LC_ALL=C\ntmux -L \"$1\" has-session -t \"$2\"; code=$?; echo; echo @@ac-has:$code";
fn has_session(host: &Host, id: &str) -> Option<bool> {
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
        service
            .startup_with(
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
            )
            .unwrap();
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
