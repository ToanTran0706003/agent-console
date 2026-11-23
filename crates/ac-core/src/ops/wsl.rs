use super::*;
use crate::model::SessionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DistroState {
    Running,
    Stopped,
    Installing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Distro {
    pub name: String,
    pub state: DistroState,
    pub version: Option<u8>,
    pub is_default: bool,
    pub host_id: Option<String>,
    /// All terminal and chat sessions except Exited and Error, including Done
    /// (its tmux is still alive). Lost detection then records the terminal ones;
    /// chat sessions are cut too and shown as disconnected.
    pub sessions: u32,
    pub working: u32,
}

pub fn valid_distro_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
        && !s.contains("..")
}

fn cut_sessions(host: &str, sessions: &[Session]) -> u32 {
    sessions
        .iter()
        .filter(|s| {
            s.host_id == host && !matches!(s.state, SessionState::Exited | SessionState::Error)
        })
        .count() as u32
}

fn log_result(host: &str, action: &'static str, result: &Result<()>) {
    // The shared guard already logs a busy refusal.
    let outcome = match result {
        Ok(()) => "done",
        Err(CoreError::Conflict(key)) if key.starts_with("ops_busy:") => return,
        Err(CoreError::Conflict(key)) if key == "count_changed" => "count_changed",
        Err(_) => "failed",
    };
    gate::ops_log(host, None, action, outcome);
}
impl OpsService {
    pub fn wsl_distros(&self) -> Result<Vec<Distro>> {
        let listed = self.runner.local(
            &std::path::PathBuf::from("wsl.exe"),
            &vec!["-l", "-v"]
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            Duration::from_secs(3),
        )?;
        if !listed.success {
            return Err(CoreError::Process("distro_list_failed".into()));
        }
        let running = self.runner.local(
            &std::path::PathBuf::from("wsl.exe"),
            &vec!["-l", "-q", "--running"]
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>(),
            Duration::from_secs(3),
        )?;
        let running = crate::monitor::remote::running_from(running.success, &running.stdout);
        let text = crate::hosts::decode_wsl_output(listed.stdout.as_bytes());
        let hosts = crate::hosts::HostService::new(self.sessions.db.clone()).list()?;
        let sessions = self.sessions.list()?;
        let queued = self.team.queued_leads()?;
        Ok(
            crate::monitor::remote::parse_wsl_lv(listed.stdout.as_bytes())
                .into_iter()
                .map(|(name, version)| {
                    let row = text.lines().find(|line| {
                        line.trim()
                            .trim_start_matches('*')
                            .split_whitespace()
                            .next()
                            .is_some_and(|n| n == name)
                    });
                    let host_id = hosts
                        .iter()
                        .find(|h| {
                            h.kind == crate::model::HostKind::Wsl
                                && h.distro
                                    .as_deref()
                                    .is_some_and(|d| d.eq_ignore_ascii_case(&name))
                        })
                        .map(|h| h.id.clone());
                    let host = host_id.as_deref();
                    let state = if crate::monitor::remote::is_running(&running, &name) {
                        DistroState::Running
                    } else if version.is_none()
                        || row.is_some_and(|r| {
                            r.split_whitespace()
                                .any(|w| w.eq_ignore_ascii_case("Installing"))
                        })
                    {
                        // Localised STATE text is not a reliable stopped/running signal.
                        DistroState::Installing
                    } else {
                        DistroState::Stopped
                    };
                    Distro {
                        is_default: row.is_some_and(|r| r.trim_start().starts_with('*')),
                        sessions: host.map_or(0, |id| cut_sessions(id, &sessions)),
                        working: host.map_or(0, |id| {
                            maintenance::working_on(id, &sessions, &queued).len() as u32
                        }),
                        name,
                        version,
                        state,
                        host_id,
                    }
                })
                .collect(),
        )
    }
    fn listed_distro(&self, name: &str) -> Result<Distro> {
        if !valid_distro_name(name) {
            return Err(CoreError::Invalid("distro_name".into()));
        }
        self.wsl_distros()?
            .into_iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| CoreError::NotFound("distro".into()))
    }
    pub fn wsl_start(&self, name: &str) -> Result<()> {
        let mut host = "local".to_owned();
        let result = (|| {
            let distro = self.listed_distro(name)?;
            host = distro
                .host_id
                .clone()
                .unwrap_or_else(|| format!("wsl:{}", distro.name));
            if distro.state != DistroState::Stopped {
                return Err(CoreError::Conflict("distro_not_stopped".into()));
            }
            let _slot = self.guard(&host, Some(&distro.name), OpKind::DistroStart)?;
            let out = self.runner.local(
                &std::path::PathBuf::from("wsl.exe"),
                &["-d", &distro.name, "--exec", "true"].map(OsString::from),
                Duration::from_secs(60),
            )?;
            if !out.success {
                return Err(CoreError::Process("distro_start_failed".into()));
            }
            Ok(())
        })();
        log_result(&host, "wsl_start", &result);
        result
    }
    pub fn wsl_stop(
        &self,
        name: &str,
        confirmed_sessions: u32,
        backup_id: Option<&str>,
    ) -> Result<()> {
        let mut host = "local".to_owned();
        let result = (|| {
            let distro = self.listed_distro(name)?;
            host = distro
                .host_id
                .clone()
                .unwrap_or_else(|| format!("wsl:{}", distro.name));
            if distro.state != DistroState::Running {
                return Err(CoreError::Conflict("distro_not_running".into()));
            }
            let _slot = self.guard(&host, Some(&distro.name), OpKind::DistroStop)?;
            if confirmed_sessions != cut_sessions(&host, &self.sessions.list()?) {
                return Err(CoreError::Conflict("count_changed".into()));
            }
            // An unregistered host has no app worktrees to back up.
            // ponytail: if the distro stops between the list and the backup status
            // read, entering it for that read can start it again.
            let need = if distro.host_id.is_some() {
                self.backup_need(&host, OpKind::DistroStop)?
            } else {
                backup::BackupNeed::None
            };
            backup::require_backup(
                &self.sessions.db,
                &host,
                need,
                backup_id,
                std::time::SystemTime::now(),
            )?;
            let _hold = maintenance::hold_for_op(&host);
            let sessions = self.sessions.list()?;
            let queued = self.team.queued_leads()?;
            let working = maintenance::working_on(&host, &sessions, &queued);
            if !working.is_empty() {
                return Err(Busy {
                    working,
                    op_running: None,
                    held: false,
                }
                .conflict(&host, OpKind::DistroStop));
            }
            if confirmed_sessions != cut_sessions(&host, &sessions) {
                return Err(CoreError::Conflict("count_changed".into()));
            }
            // ponytail: a timeout or failure returns without lost detection;
            // the monitor records the stopped distro on its next read.
            let out = self.runner.local(
                &std::path::PathBuf::from("wsl.exe"),
                &["--terminate", &distro.name].map(OsString::from),
                Duration::from_secs(60),
            )?;
            if !out.success {
                return Err(CoreError::Process("distro_stop_failed".into()));
            }
            if let Some(id) = distro.host_id {
                let row = crate::hosts::HostService::new(self.sessions.db.clone()).get(&id)?;
                crate::recovery::RecoveryService::new(self.sessions.db.clone())
                    .detect_stopped(&row)?;
            }
            Ok(())
        })();
        log_result(&host, "wsl_stop", &result);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::NullSink, proc::Captured};
    use std::sync::MutexGuard;
    static SERIAL: Mutex<()> = Mutex::new(());
    struct Setup {
        _serial: MutexGuard<'static, ()>,
        _dir: tempfile::TempDir,
        core: crate::Core,
        runner: Arc<RecordingRunner>,
        ops: OpsService,
    }
    fn setup() -> Setup {
        let serial = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = crate::testing::temp_dir();
        let core = crate::Core::open(dir.path(), Arc::new(NullSink)).unwrap();
        core.hosts
            .detect_with(Some(b"ac-demo-running\n".to_vec()))
            .unwrap();
        let runner = Arc::new(RecordingRunner::default());
        let ops = OpsService::new(
            runner.clone(),
            core.sessions.clone(),
            core.team.clone(),
            dir.path().into(),
        );
        Setup {
            _serial: serial,
            _dir: dir,
            core,
            runner,
            ops,
        }
    }
    fn output(s: &Setup, text: String) {
        s.runner.results.lock().unwrap().push_back(Ok(Captured {
            success: true,
            stdout: text,
            stderr: String::new(),
        }));
    }
    fn lists(s: &Setup) {
        // ASCII demo names in a synthetic UTF-16LE capture, without a BOM.
        output(
            s,
            String::from_utf8(
                include_bytes!("../../../../fixtures/protocol/ops/wsl-lv-utf16le.bin").to_vec(),
            )
            .unwrap(),
        );
        output(
            s,
            "ac-demo-running\r\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .map(char::from)
                .collect(),
        );
    }
    fn session(s: &Setup, id: &str, state: &str) {
        s.core.db.conn().execute_batch("INSERT OR IGNORE INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/demo','folder','red','now'); INSERT OR IGNORE INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','/demo/repo','main');").unwrap();
        s.core.db.conn().execute("INSERT INTO worktrees(id,repo_id,path,branch,base_ref,remote_repo_path,created_at) VALUES (?1,'r',?2,?1,'main','/demo/repo','now')", rusqlite::params![id,format!("/demo/{id}")]).unwrap();
        s.core.db.conn().execute("INSERT INTO sessions(id,project_id,worktree_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES (?1,'p',?1,'wsl:ac-demo-running','Demo','otter','claude','terminal',?2,'now','now')", rusqlite::params![id,state]).unwrap();
    }
    fn local_count(s: &Setup) -> usize {
        s.runner.calls.lock().unwrap().len()
    }
    // S-OPS-3
    #[test]
    fn distro_name_table() {
        for name in [
            "-x",
            "a b",
            "a;",
            "..",
            "a..b",
            "a/b",
            &"a".repeat(65),
            "",
            "é",
        ] {
            assert!(!valid_distro_name(name));
        }
        for name in ["Ubuntu-22.04", "ac-test-1", "d.e_f", &"a".repeat(64)] {
            assert!(valid_distro_name(name), "valid demo name refused");
        }
    }
    // S-OPS-3
    #[test]
    fn list_joins_hosts_and_sessions() {
        let s = setup();
        for (id, state) in [
            ("a", "sleeping"),
            ("b", "working"),
            ("c", "exited"),
            ("d", "done"),
            ("e", "error"),
            ("f", "waiting_input"),
            ("g", "disconnected"),
            ("h", "starting"),
            ("i", "needs_permission"),
        ] {
            session(&s, id, state);
        }
        lists(&s);
        let rows = s.ops.wsl_distros().unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].host_id.as_deref(), Some("wsl:ac-demo-running"));
        assert_eq!((rows[0].sessions, rows[0].working), (7, 3));
        assert!(rows[0].is_default);
        assert_eq!(rows[0].state, DistroState::Running);
        assert_eq!(rows[1].state, DistroState::Stopped);
        assert_eq!(rows[1].host_id, None);
        assert_eq!(rows[2].state, DistroState::Installing);
        assert_eq!(rows[3].state, DistroState::Stopped);
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn start_only_listed_stopped() {
        let s = setup();
        assert_eq!(
            s.ops.wsl_start("-x").unwrap_err().to_string(),
            "distro_name"
        );
        assert_eq!(local_count(&s), 0);
        for (name, err) in [
            ("missing", "not found: distro"),
            ("ac-demo-running", "distro_not_stopped"),
            ("ac-demo-installing", "distro_not_stopped"),
        ] {
            lists(&s);
            assert_eq!(s.ops.wsl_start(name).unwrap_err().to_string(), err);
        }
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_start("ac-demo-stopped").unwrap();
        let calls = s.runner.calls.lock().unwrap();
        assert!(
            matches!(calls.last(),Some(RecordedCall::Local(_,args,timeout)) if args == &vec!["-d","ac-demo-stopped","--exec","true"].into_iter().map(OsString::from).collect::<Vec<_>>() && *timeout==Duration::from_secs(60)),
            "start arguments or timeout differ"
        );
    }
    // S-OPS-3
    #[test]
    fn stop_needs_listed_distro() {
        let s = setup();
        assert_eq!(
            s.ops.wsl_stop("-x", 0, None).unwrap_err().to_string(),
            "distro_name"
        );
        assert_eq!(local_count(&s), 0);
        lists(&s);
        assert_eq!(
            s.ops.wsl_stop("missing", 0, None).unwrap_err().to_string(),
            "not found: distro"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_refused_while_working() {
        let s = setup();
        session(&s, "a", "working");
        lists(&s);
        let error = s
            .ops
            .wsl_stop("ac-demo-running", 1, None)
            .unwrap_err()
            .to_string();
        assert_eq!(
            Busy::from_error(&error).expect("busy payload").working,
            vec!["a"]
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_refused_on_changed_count() {
        let s = setup();
        session(&s, "a", "sleeping");
        lists(&s);
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 0, None)
                .unwrap_err()
                .to_string(),
            "count_changed"
        );
        assert_eq!(local_count(&s), 2);
    }
    // S-OPS-3
    #[test]
    fn stop_runs_terminate_argv_only() {
        let s = setup();
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 0, None).unwrap();
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        for (call, expected, secs) in [
            (&calls[0], vec!["-l", "-v"], 3),
            (&calls[1], vec!["-l", "-q", "--running"], 3),
            (&calls[2], vec!["--terminate", "ac-demo-running"], 60),
        ] {
            assert!(
                matches!(call,RecordedCall::Local(_,args,timeout) if args==&expected.into_iter().map(OsString::from).collect::<Vec<_>>() && *timeout==Duration::from_secs(secs)),
                "unexpected local call"
            );
        }
    }
    // S-OPS-3
    #[test]
    fn stop_rechecks_after_hold() {
        for new_session in [false, true] {
            let s = setup();
            session(&s, "a", "sleeping");
            lists(&s);
            output(&s, String::new());
            let permit = maintenance::permit("wsl:ac-demo-running").unwrap();
            let ops = &s.ops;
            let result = std::thread::scope(|scope| {
                let stopping =
                    std::thread::Scope::spawn(scope, || ops.wsl_stop("ac-demo-running", 1, None));
                maintenance::wait_until_held("wsl:ac-demo-running");
                if new_session {
                    session(&s, "new", "done");
                } else {
                    s.core
                        .db
                        .conn()
                        .execute("UPDATE sessions SET state='working' WHERE id='a'", [])
                        .unwrap();
                }
                drop(permit);
                stopping.join().unwrap()
            });
            assert_eq!(
                local_count(&s),
                2,
                "must refuse before terminate after hold"
            );
            let error = result.unwrap_err().to_string();
            if new_session {
                assert_eq!(error, "count_changed");
            } else {
                assert_eq!(Busy::from_error(&error).unwrap().working, vec!["a"]);
            }
            assert!(!maintenance::held("wsl:ac-demo-running"));
        }
    }
    // S-OPS-3
    #[test]
    fn stop_restore_stop_stays_restorable() {
        let s = setup();
        session(&s, "a", "sleeping");
        let recovery = crate::recovery::RecoveryService::new(s.core.db.clone());
        for linux in ["first-boot", "restored-boot"] {
            s.core.db.conn().execute("INSERT OR REPLACE INTO host_boots(host_id,boot_id,read_at) VALUES ('wsl:ac-demo-running',?1,'now')", [format!("-/{linux}")]).unwrap();
            lists(&s);
            output(&s, String::new());
            s.ops.wsl_stop("ac-demo-running", 1, None).unwrap();
            let lost = recovery.lost_list().unwrap();
            assert_eq!(lost.len(), 1);
            assert_eq!(lost[0].reason, crate::recovery::LostReason::WslStopped);
            let outcome = recovery.restore(vec!["a".into()], false)[0].outcome.clone();
            assert!(
                matches!(outcome, crate::recovery::RestoreOutcome::Failed { ref reason } if reason == "restore_unavailable"),
                "lost session must reach restore, got {outcome:?}"
            );
            // Simulate successful recovery finalization, including its per-boot ledger.
            s.core.db.conn().execute_batch("INSERT OR REPLACE INTO settings(key,value_json) SELECT 'recovery.restored:' || id,json_quote(lost_boot_id) FROM sessions WHERE id='a'; UPDATE sessions SET lost_reason=NULL,lost_boot_id=NULL,lost_dismissed=0 WHERE id='a';").unwrap();
        }
    }
    // S-OPS-3
    #[test]
    fn stop_counts_done_and_chat_sessions() {
        let s = setup();
        session(&s, "done", "done");
        session(&s, "chat", "sleeping");
        s.core
            .db
            .conn()
            .execute("UPDATE sessions SET mode='chat' WHERE id='chat'", [])
            .unwrap();
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 2, None).unwrap();
        let lost = crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].session_id, "done");
    }
    // S-OPS-3
    #[test]
    fn stop_only_running_distro() {
        for name in ["ac-demo-stopped", "ac-demo-installing", "ac-demo-running"] {
            let s = setup();
            // A single empty running-list read must fail closed, even for the default distro.
            lists(&s);
            s.runner
                .results
                .lock()
                .unwrap()
                .back_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .stdout
                .clear();
            output(&s, String::new());
            let result = s.ops.wsl_stop(name, 0, None);
            assert_eq!(local_count(&s), 2, "must refuse before terminate");
            assert_eq!(result.unwrap_err().to_string(), "distro_not_running");
        }
    }
    // S-OPS-3
    #[test]
    fn stop_marks_sessions_lost_wsl_stopped() {
        let s = setup();
        session(&s, "a", "sleeping");
        session(&s, "b", "waiting_input");
        session(&s, "c", "exited");
        lists(&s);
        output(&s, String::new());
        s.ops.wsl_stop("ac-demo-running", 2, None).unwrap();
        let lost = crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap();
        assert_eq!(lost.len(), 2);
        assert!(lost
            .iter()
            .all(|e| e.reason == crate::recovery::LostReason::WslStopped));
        assert_eq!(local_count(&s), 3);
    }
    // S-OPS-3
    #[test]
    fn backup_status_only_for_running_distro() {
        let s = setup();
        session(&s, "a", "sleeping");
        s.core
            .db
            .conn()
            .execute(
                "UPDATE hosts SET enabled=1, work_root='/demo' WHERE id='wsl:ac-demo-running'",
                [],
            )
            .unwrap();
        lists(&s);
        output(&s, "@@uncommitted 1\n@@ahead 0\n@@end\n".into());
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 1, Some("missing"))
                .unwrap_err()
                .to_string(),
            "backup_not_usable"
        );
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(
            matches!(&calls[2], RecordedCall::Remote(id, Priority::User, _, _, _) if id == "wsl:ac-demo-running")
        );
        drop(calls);
        // Even with an enabled host and app worktrees, a stopped distro is
        // never awakened for the backup status read.
        output(&s, "NAME STATE VERSION\nac-demo-running Stopped 2\n".into());
        output(&s, String::new());
        assert_eq!(
            s.ops
                .wsl_stop("ac-demo-running", 1, None)
                .unwrap_err()
                .to_string(),
            "distro_not_running"
        );
        let calls = s.runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 5);
        assert!(calls[3..]
            .iter()
            .all(|call| matches!(call, RecordedCall::Local(..))));
    }
    // S-OPS-3
    #[test]
    fn failed_stop_releases_hold_and_never_marks_lost() {
        let s = setup();
        session(&s, "a", "sleeping");
        lists(&s);
        s.runner.results.lock().unwrap().push_back(Ok(Captured {
            success: false,
            stdout: "private output".into(),
            stderr: "private error".into(),
        }));
        let events = gate::log_capture::capture(|| {
            assert_eq!(
                s.ops
                    .wsl_stop("ac-demo-running", 1, None)
                    .unwrap_err()
                    .to_string(),
                "distro_stop_failed"
            );
        });
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].fields["action"], "wsl_stop");
        assert_eq!(events[0].fields["outcome"], "failed");
        assert!(!format!("{events:?}").contains("private"));
        assert!(!maintenance::held("wsl:ac-demo-running"));
        assert!(s
            .ops
            .guard(
                "wsl:ac-demo-running",
                Some("ac-demo-running"),
                OpKind::DistroStop
            )
            .is_ok());
        assert!(crate::recovery::RecoveryService::new(s.core.db.clone())
            .lost_list()
            .unwrap()
            .is_empty());
    }
    // S-OPS-3
    #[test]
    fn never_shutdown_or_unregister() {
        fn scan(path: &std::path::Path) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(&path);
                } else {
                    let text = std::fs::read_to_string(path).unwrap().to_lowercase();
                    for flag in [concat!("--", "shutdown"), concat!("--", "unregister")] {
                        assert!(!text.contains(flag), "forbidden operation found");
                    }
                }
            }
        }
        scan(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ops"));
    }
}
