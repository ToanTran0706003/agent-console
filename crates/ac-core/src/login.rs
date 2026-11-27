//! Managed sign-in (S-AC-7): a hidden vendor CLI with an isolated login folder, cancellation and a deadline.
//! Only a captured Codex sign-in URL reaches the UI. An account is registered after `auth::check` resolves its email.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    accounts::config_env,
    events::{CoreEvent, EventSink},
    ids::new_id,
    model::Provider,
    pty::{PtyHooks, PtyManager, PtySpec},
    settings::SettingsService,
    CoreError, Result,
};

/// The program and arguments of the CLI's own sign-in: `claude auth login`, `codex login`.
pub fn login_command(provider: Provider, program: Option<&str>) -> Result<(PathBuf, Vec<String>)> {
    let (default, args): (_, &[&str]) = match provider {
        Provider::Claude => ("claude", &["auth", "login", "--claudeai"]),
        Provider::Codex => ("codex", &["login"]),
    };
    let name = program.unwrap_or(default);
    let program = crate::proc::find_cli(name)?;
    Ok((program, args.iter().map(|arg| (*arg).into()).collect()))
}

fn key(id: &str) -> String {
    format!("login:{id}")
}

fn hidden_login_command(
    settings: &crate::model::Settings,
    provider: Provider,
    config_dir: Option<&str>,
    cwd: &Path,
) -> Result<std::process::Command> {
    let configured = match provider {
        Provider::Claude => settings.claude_path.as_deref(),
        Provider::Codex => settings.codex_path.as_deref(),
    };
    let (program, args) = login_command(provider, configured)?;
    let mut command = crate::proc::cmd(program);
    command
        .args(args)
        .current_dir(cwd)
        .envs(config_env(provider, config_dir))
        .envs(crate::sessions::hooks::spawn::launch_env(
            settings,
            match provider {
                Provider::Claude => crate::model::AgentKind::Claude,
                Provider::Codex => crate::model::AgentKind::Codex,
            },
        ))
        // after the login folder and the user's environment: neither takes this back (names are not case-sensitive on
        // Windows); the terminal sign-in takes its environment from this command too (`pty_login_spec`)
        .env(crate::proc::NO_CWD_SEARCH, "1");
    Ok(command)
}

fn pty_login_spec(
    settings: &crate::model::Settings,
    provider: Provider,
    config_dir: Option<&str>,
    cwd: &Path,
    cols: u16,
    rows: u16,
) -> Result<PtySpec> {
    let command = hidden_login_command(settings, provider, config_dir, cwd)?;
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_str().unwrap())
        .collect();
    let (program, args) = crate::proc::pty_cli_argv(Path::new(command.get_program()), &args);
    Ok(PtySpec {
        program,
        args,
        cwd: cwd.into(),
        env: command
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect(),
        cols,
        rows,
    })
}

/// Only expose an HTTPS sign-in URL, never the rest of the CLI output (which may contain secrets).
pub fn parse_login_url(output: &str) -> Option<String> {
    output
        .split(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        .find_map(|part| {
            let start = part.find("https://")?;
            let url = part[start..].trim_end_matches([')', ']', ',', '.', ';']);
            let host = url.strip_prefix("https://")?.split('/').next()?;
            let auth_path =
                url.contains("/oauth/") || url.contains("/authorize") || url.contains("/device");
            (matches!(host, "auth.openai.com" | "chatgpt.com" | "login.openai.com") && auth_path)
                .then(|| url.to_owned())
        })
}

/// `on_url` must not block on the caller or take a lock the caller holds, because `run_hidden` waits for an in-flight callback before returning.
fn run_hidden(
    mut command: std::process::Command,
    provider: Provider,
    timeout: std::time::Duration,
    cancelled: &std::sync::atomic::AtomicBool,
    on_url: impl Fn(String) + Send + Sync + 'static,
) -> Result<()> {
    use std::{io::Read, process::Stdio, sync::atomic::Ordering, time::Instant};
    struct CloseUrlGate(Arc<std::sync::Mutex<bool>>);

    impl Drop for CloseUrlGate {
        fn drop(&mut self) {
            *self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
        }
    }

    fn terminate(child: &mut std::process::Child, job: &mut crate::proc::JobGuard) {
        // Closing an assigned job already kills the whole tree. Only reap the root;
        // taskkill would enumerate the tree again after it has been terminated.
        if job.close() {
            let _ = child.wait();
        } else {
            crate::proc::kill_tree(child);
        }
    }

    let deadline = Instant::now() + timeout;
    let timeout_error = || {
        CoreError::Invalid(
            match provider {
                Provider::Claude => "Claude sign-in took too long to finish. Please try again.",
                Provider::Codex => "Codex sign-in took too long to finish. Please try again.",
            }
            .into(),
        )
    };
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut job = crate::proc::JobGuard::new(&child);
    let open = Arc::new(std::sync::Mutex::new(true));
    let _close_urls = CloseUrlGate(open.clone());
    let callback = Arc::new(move |url| {
        let open = open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *open {
            on_url(url);
        }
    });
    let gateway = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    for mut pipe in [
        Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ] {
        let callback = callback.clone();
        let gateway = gateway.clone();
        let done_tx = done_tx.clone();
        std::thread::spawn(move || {
            let mut pending = String::new();
            let mut bytes = [0; 1024];
            while let Ok(count) = pipe.read(&mut bytes) {
                if count == 0 {
                    break;
                }
                pending.push_str(&String::from_utf8_lossy(&bytes[..count]));
                if pending.contains("502") || pending.to_lowercase().contains("bad gateway") {
                    gateway.store(true, Ordering::SeqCst);
                }
                // A link can arrive across reads; wait for its line delimiter or EOF.
                while let Some(end) = pending.find(['\r', '\n']) {
                    if provider == Provider::Codex {
                        if let Some(url) = parse_login_url(&pending[..end]) {
                            callback(url);
                        }
                    }
                    pending.drain(..=end);
                }
                if pending.len() > 65536 {
                    pending.clear();
                }
            }
            if provider == Provider::Codex {
                if let Some(url) = parse_login_url(&pending) {
                    callback(url);
                }
            }
            let _ = done_tx.send(());
        });
    }
    drop(done_tx);
    let result = loop {
        if cancelled.load(Ordering::SeqCst) {
            terminate(&mut child, &mut job);
            return Err(CoreError::Invalid("cancelled".into()));
        }
        if Instant::now() >= deadline {
            terminate(&mut child, &mut job);
            return Err(timeout_error());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                break if status.success() {
                    Ok(())
                } else {
                    Err(CoreError::Invalid(
                        match provider {
                            Provider::Claude => "Claude sign-in failed. Please try again.",
                            Provider::Codex => "Codex sign-in failed. Please try again.",
                        }
                        .into(),
                    ))
                }
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(error) => {
                terminate(&mut child, &mut job);
                return Err(error.into());
            }
        }
    };
    for _ in 0..2 {
        loop {
            if cancelled.load(Ordering::SeqCst) {
                terminate(&mut child, &mut job);
                return Err(CoreError::Invalid("cancelled".into()));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            match done_rx.recv_timeout(remaining.min(std::time::Duration::from_millis(20))) {
                Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {
                    continue
                }
                Err(_) => {
                    terminate(&mut child, &mut job);
                    return Err(timeout_error());
                }
            }
        }
    }
    if provider == Provider::Codex
        && gateway.load(Ordering::SeqCst)
        && matches!(&result, Err(CoreError::Invalid(message)) if message == "Codex sign-in failed. Please try again.")
    {
        return Err(CoreError::Invalid(
            "Codex sign-in is temporarily unavailable. Please try again in a minute.".into(),
        ));
    }
    result
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{sync::atomic::AtomicBool, time::Duration};

    // S-SE-3: inspect sign-in spawn specs without running a vendor CLI.
    #[test]
    fn hidden_sign_in_spec_receives_launch_env() {
        assert_sign_in_env(false);
    }

    // S-SE-3
    #[test]
    fn pty_sign_in_spec_receives_launch_env() {
        assert_sign_in_env(true);
    }

    fn assert_sign_in_env(use_pty: bool) {
        let dir = crate::testing::temp_dir();
        for provider in [Provider::Claude, Provider::Codex] {
            for configured in [false, true] {
                let mut settings = crate::model::Settings::default();
                let executable = std::env::current_exe()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                settings.claude_path = Some(executable.clone());
                settings.codex_path = Some(executable);
                let config_key = match provider {
                    Provider::Claude => "CLAUDE_CONFIG_DIR",
                    Provider::Codex => "CODEX_HOME",
                };
                if configured {
                    settings.network.proxy_url = Some("http://localhost:8080".into());
                    let extras = match provider {
                        Provider::Claude => &mut settings.agents_launch.claude,
                        Provider::Codex => &mut settings.agents_launch.codex,
                    };
                    extras.env = vec![
                        ("USER_LAUNCH".into(), "set".into()),
                        (config_key.into(), "user-dir".into()),
                    ];
                }
                let command =
                    hidden_login_command(&settings, provider, dir.path().to_str(), dir.path())
                        .unwrap();
                let hidden: Vec<_> = command
                    .get_envs()
                    .filter_map(|(key, value)| {
                        value.map(|value| {
                            (
                                key.to_string_lossy().into_owned(),
                                value.to_string_lossy().into_owned(),
                            )
                        })
                    })
                    .collect();
                let pty =
                    pty_login_spec(&settings, provider, dir.path().to_str(), dir.path(), 80, 24)
                        .unwrap();
                let env = if use_pty { pty.env } else { hidden };
                {
                    for (key, value) in [
                        ("HTTPS_PROXY", "http://localhost:8080"),
                        ("USER_LAUNCH", "set"),
                    ] {
                        assert_eq!(
                            env.contains(&(key.into(), value.into())),
                            configured,
                            "{provider:?} {key}"
                        );
                    }
                    assert!(env.contains(&(
                        config_key.into(),
                        if configured {
                            "user-dir".into()
                        } else {
                            dir.path().to_string_lossy().into_owned()
                        }
                    )));
                }
            }
        }
    }

    // S-AC-7 (SEC): the CLI is often npm's `.cmd` shim, which runs `node` through cmd.exe, and cmd.exe looks in the current
    // folder first. The variable stops that, in the hidden sign-in and in the terminal one (also behind the cmd.exe that
    // starts a shim); the user's launch settings do not take it back (Windows names are not case-sensitive).
    #[test]
    fn login_spawn_has_no_cwd_search() {
        let dir = crate::testing::temp_dir();
        let shim = dir.path().join("agent.cmd");
        std::fs::write(&shim, "").unwrap();
        let exe = std::env::current_exe().unwrap();
        for program in [exe, shim] {
            for provider in [Provider::Claude, Provider::Codex] {
                for user_value in [None, Some("0")] {
                    let path = program.to_string_lossy().into_owned();
                    let mut settings = crate::model::Settings {
                        claude_path: Some(path.clone()),
                        codex_path: Some(path),
                        ..Default::default()
                    };
                    if let Some(value) = user_value {
                        let extras = match provider {
                            Provider::Claude => &mut settings.agents_launch.claude,
                            Provider::Codex => &mut settings.agents_launch.codex,
                        };
                        extras.env =
                            vec![("nodefaultcurrentdirectoryinexepath".into(), value.into())];
                    }
                    let config_dir = dir.path().to_str();
                    let hidden =
                        hidden_login_command(&settings, provider, config_dir, dir.path()).unwrap();
                    let hidden: Vec<_> = hidden
                        .get_envs()
                        .filter(|(name, _)| name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH))
                        .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
                        .collect();
                    let pty = pty_login_spec(&settings, provider, config_dir, dir.path(), 80, 24)
                        .unwrap();
                    let pty: Vec<_> = pty
                        .env
                        .into_iter()
                        .filter(|(name, _)| name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH))
                        .map(|(_, value)| Some(value))
                        .collect();
                    let case = format!(
                        "{provider:?}, a .{} program, user value {user_value:?}",
                        program.extension().unwrap_or_default().to_string_lossy()
                    );
                    assert_eq!(hidden, [Some("1".to_owned())], "hidden, {case}");
                    assert_eq!(pty, [Some("1".to_owned())], "terminal, {case}");
                }
            }
        }
    }

    // S-AC-7
    #[test]
    fn hidden_login_cancel_closes_unterminated_url_callbacks() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let dir = crate::testing::temp_dir();
        let script = dir.path().join("waiting.cmd");
        std::fs::write(
            &script,
            "@echo off\r\n<nul set /p =https://auth.openai.com/oauth/authorize?state=test\r\necho ready>ready\r\n:wait\r\ngoto wait\r\n",
        )
        .unwrap();
        let mut command = crate::proc::cmd(&script);
        command.current_dir(dir.path());
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        let marker = dir.path().join("ready");
        let cancel_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(15);
            while !marker.exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            cancel.store(true, Ordering::SeqCst);
        });
        let calls = Arc::new(AtomicUsize::new(0));
        let captured = calls.clone();
        let result = run_hidden(
            command,
            Provider::Codex,
            Duration::from_secs(20),
            &cancelled,
            move |url| {
                assert_eq!(url, "https://auth.openai.com/oauth/authorize?state=test");
                // Keep an EOF callback in flight long enough to expose an early return.
                std::thread::sleep(Duration::from_millis(200));
                captured.fetch_add(1, Ordering::SeqCst);
            },
        );
        cancel_thread.join().unwrap();
        let error = result.unwrap_err().to_string();
        assert!(error.contains("cancelled"), "{error}");
        assert!(
            dir.path().join("ready").exists(),
            "fake CLI never emitted its URL"
        );
        let at_return = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            at_return,
            "URL callback completed after run_hidden returned"
        );
    }

    // S-AC-7
    #[test]
    fn hidden_login_deadline_includes_descendant_pipes() {
        let dir = crate::testing::temp_dir();
        crate::proc::tests::release_tree(dir.path());
        let start = std::time::Instant::now();
        let result = run_hidden(
            crate::proc::tests::tree_command(dir.path()),
            Provider::Codex,
            Duration::from_millis(500),
            &AtomicBool::new(false),
            |_| {},
        );
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "pipe readers exceeded deadline: {:?}",
            start.elapsed()
        );
        assert!(result.unwrap_err().to_string().contains("took too long"));
    }

    // S-AC-7
    #[test]
    fn hidden_login_reports_timeout_cancel_and_gateway_without_exposing_output() {
        let command = || {
            let mut command = crate::proc::cmd("cmd.exe");
            command.args(["/D", "/C", "exit /b 0"]);
            command
        };
        let error = run_hidden(
            command(),
            Provider::Codex,
            Duration::ZERO,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("Codex sign-in took too long to finish. Please try again."));
        let error = run_hidden(
            command(),
            Provider::Claude,
            Duration::from_secs(2),
            &AtomicBool::new(true),
            |_| {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        let mut gateway = crate::proc::cmd("cmd.exe");
        gateway.args(["/D", "/C", "echo 502 Bad Gateway 1>&2 & exit /b 1"]);
        let error = run_hidden(
            gateway,
            Provider::Codex,
            Duration::from_secs(2),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("Codex sign-in is temporarily unavailable. Please try again in a minute."));
    }
}

pub struct LoginService {
    pending:
        std::sync::Mutex<std::collections::HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
    running: std::sync::Mutex<usize>,
    finished: std::sync::Condvar,
    shutting_down: std::sync::atomic::AtomicBool,
    pty: Arc<PtyManager>,
    settings: Arc<SettingsService>,
    sink: Arc<dyn EventSink>,
    cwd: PathBuf,
}

impl LoginService {
    pub fn new(
        pty: Arc<PtyManager>,
        settings: Arc<SettingsService>,
        sink: Arc<dyn EventSink>,
        cwd: PathBuf,
    ) -> Self {
        Self {
            pending: Default::default(),
            running: Default::default(),
            finished: Default::default(),
            shutting_down: Default::default(),
            pty,
            settings,
            sink,
            cwd,
        }
    }

    /// A hidden, cancellable login. New folders are only registered after the CLI returns a real identity.
    pub fn account_login(
        &self,
        accounts: &crate::accounts::AccountService,
        provider: Provider,
        account_id: Option<&str>,
        request_id: &str,
        on_url: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Vec<crate::model::Account>> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err(CoreError::Invalid("cancelled".into()));
        }
        let cancelled = self
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(request_id.into())
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone();
        *running += 1;
        drop(running);
        let result = (|| {
            let settings = self.settings.get()?;
            let program = match provider {
                Provider::Claude => settings.claude_path.as_deref(),
                Provider::Codex => settings.codex_path.as_deref(),
            };
            let saved = account_id.map(|id| accounts.get(id)).transpose()?;
            if saved
                .as_ref()
                .is_some_and(|a| a.provider != provider || a.config_dir.is_none())
            {
                return Err(CoreError::Invalid(
                    "the account belongs to another provider".into(),
                ));
            }
            let root = self.cwd.join("accounts");
            let dir = saved
                .as_ref()
                .and_then(|a| a.config_dir.as_ref())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    root.join(format!("{:?}-{}", provider, new_id()).to_lowercase())
                });
            if saved
                .as_ref()
                .is_some_and(|a| a.source.as_deref() == Some("orca"))
            {
                if !dir.is_dir() {
                    return Err(CoreError::Invalid("the login folder does not exist".into()));
                }
            } else {
                std::fs::create_dir_all(&dir)?;
            }
            let result = (|| {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(CoreError::Invalid("cancelled".into()));
                }
                let command = hidden_login_command(&settings, provider, dir.to_str(), &self.cwd)?;
                let timeout = std::time::Duration::from_secs(match provider {
                    Provider::Claude => 600,
                    Provider::Codex => 180,
                });
                run_hidden(command, provider, timeout, &cancelled, on_url)?;
                let identity = crate::auth::check(provider, dir.to_str(), program);
                if cancelled.load(Ordering::SeqCst) {
                    return Err(CoreError::Invalid("cancelled".into()));
                }
                let email = identity
                    .email
                    .as_deref()
                    .filter(|email| !email.trim().is_empty());
                let email = email.filter(|_| identity.state == crate::auth::AuthState::LoggedIn).ok_or_else(|| CoreError::Invalid(match provider {
                    Provider::Claude => "Claude sign-in failed. Please try again.",
                    Provider::Codex => "Codex login completed, but the account email could not be resolved.",
                }.into()))?;
                match saved.as_ref() {
                    Some(account) => accounts.authenticated(
                        &account.id,
                        email,
                        identity.organization.as_deref(),
                    )?,
                    None => {
                        accounts.add_authenticated(
                            provider,
                            email,
                            &dir,
                            identity.organization.as_deref(),
                        )?;
                    }
                }
                accounts.list()
            })();
            if result.is_err() && saved.is_none() {
                // Only our freshly created direct child; keep the same path safety checks as Remove.
                crate::accounts::forget_folder(
                    &crate::model::Account {
                        id: String::new(),
                        provider,
                        label: String::new(),
                        config_dir: Some(dir.to_string_lossy().into()),
                        is_default: false,
                        organization: None,
                        last_authenticated_at: None,
                        source: None,
                        external_id: None,
                    },
                    &root,
                );
            }
            result
        })();
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(request_id);
        *self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) -= 1;
        self.finished.notify_all();
        result
    }

    /// Cancel hidden CLIs and give their owning calls at most three seconds to reap them.
    pub fn shutdown(&self) {
        use std::sync::{atomic::Ordering, PoisonError};
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        self.shutting_down.store(true, Ordering::SeqCst);
        for flag in self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
        {
            flag.store(true, Ordering::SeqCst);
        }
        let _ = self
            .finished
            .wait_timeout_while(running, std::time::Duration::from_secs(3), |running| {
                *running != 0
            })
            .unwrap_or_else(PoisonError::into_inner);
    }

    pub fn cancel_account_login(&self, request_id: &str) {
        use std::sync::atomic::{AtomicBool, Ordering};
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(request_id.into())
            .or_insert_with(|| Arc::new(AtomicBool::new(true)))
            .store(true, Ordering::SeqCst);
    }

    /// Starts the sign-in of `provider` on `config_dir` (`None`: the CLI's own default folder). `on_data` gets the
    /// terminal output, the backlog first. The answer is the login's id; its end arrives as `login-ended`.
    pub fn open(
        &self,
        provider: Provider,
        config_dir: Option<&str>,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        // Codex refuses a CODEX_HOME that does not exist, and Claude would quietly make one: say it here, in words.
        if config_dir.is_some_and(|dir| !Path::new(dir).is_dir()) {
            return Err(CoreError::Invalid("the login folder does not exist".into()));
        }
        let settings = self.settings.get()?;
        let spec = pty_login_spec(&settings, provider, config_dir, &self.cwd, cols, rows)?;
        let args: Vec<&str> = spec.args.iter().map(String::as_str).collect();
        self.open_command(&spec.program, &args, spec.env, cols, rows, on_data)
    }

    pub fn open_command(
        &self,
        program: &str,
        args: &[&str],
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        let id = new_id();
        let (sink, ended) = (self.sink.clone(), id.clone());
        let pty = Arc::downgrade(&self.pty);
        // Preserve a fast login's backlog until its first watcher has received it.
        let attached = Arc::new(std::sync::Mutex::new(()));
        let attaching = attached
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let exit_attached = attached.clone();
        self.pty.open(
            &key(&id),
            PtySpec {
                program: program.into(),
                args: args.iter().map(|a| (*a).to_owned()).collect(),
                cwd: self.cwd.clone(),
                env,
                cols,
                rows,
            },
            PtyHooks {
                on_bytes: Box::new(|_| {}),
                on_exit: Box::new(move |code| {
                    let _attached = exit_attached
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(pty) = pty.upgrade() {
                        if let Err(error) = pty.forget(&key(&ended)) {
                            tracing::warn!(%error, "cannot forget ended login PTY");
                        }
                    }
                    sink.emit(CoreEvent::LoginEnded {
                        login_id: ended,
                        code,
                    })
                }),
            },
        )?;
        self.pty
            .watch(&key(&id), crate::pty::steady(on_data), Box::new(|| {}))?;
        drop(attaching);
        Ok(id)
    }

    pub fn write(&self, id: &str, data: &str) -> Result<()> {
        self.pty.write(&key(id), data)
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        self.pty.resize(&key(id), cols, rows)
    }

    /// Cancels a login that still runs (the whole tree: `cmd.exe` is not the CLI); one that is over is left alone.
    pub fn close(&self, id: &str) -> Result<()> {
        self.pty.forget(&key(id))
    }
}
