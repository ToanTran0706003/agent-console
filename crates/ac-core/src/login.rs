//! Managed sign-in (S-AC-7): a hidden vendor CLI with an isolated login folder, cancellation and a deadline.
//! Only a captured Codex sign-in URL reaches the UI. An account is registered after `auth::check` resolves its email.
//! The sign-in runs only in a folder Termplex made (`AccountService::ensure_owned`, S-AC-14).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    accounts::config_env, ids::new_id, model::Provider, settings::SettingsService, CoreError,
    Result,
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

/// The launch settings without CLAUDE_CONFIG_DIR / CODEX_HOME, then the account's variable, then NO_CWD_SEARCH. Names
/// are compared without case, as Windows does, so no spelling in the launch settings takes the folder or the variable
/// back. Termplex's own environment is overridden by the account's variable too (S-AC-7, S-AC-14).
fn sign_in_env(
    settings: &crate::model::Settings,
    provider: Provider,
    dir: &Path,
) -> Vec<(String, String)> {
    let agent = match provider {
        Provider::Claude => crate::model::AgentKind::Claude,
        Provider::Codex => crate::model::AgentKind::Codex,
    };
    let mut env: Vec<_> = crate::sessions::hooks::spawn::launch_env(settings, agent)
        .into_iter()
        .filter(|(name, _)| {
            ![
                "CLAUDE_CONFIG_DIR",
                "CODEX_HOME",
                crate::proc::NO_CWD_SEARCH,
            ]
            .iter()
            .any(|taken| name.trim().eq_ignore_ascii_case(taken))
        })
        .collect();
    env.extend(config_env(provider, Some(&dir.to_string_lossy())));
    env.push((crate::proc::NO_CWD_SEARCH.into(), "1".into()));
    env
}

fn hidden_login_command(
    settings: &crate::model::Settings,
    provider: Provider,
    dir: &Path,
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
        .envs(sign_in_env(settings, provider, dir));
    Ok(command)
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

    fn envs(command: &std::process::Command) -> Vec<(String, String)> {
        command
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect()
    }

    // S-AC-7 S-AC-14: a CLAUDE_CONFIG_DIR / CODEX_HOME in the launch settings (any spelling) never sends a sign-in to
    // another folder: the sign-in names the account's folder and nothing else.
    #[test]
    fn a_launch_env_login_folder_never_redirects_a_sign_in() {
        let dir = crate::testing::temp_dir();
        let account = dir.path().join("accounts").join("claude-account");
        let executable = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for provider in [Provider::Claude, Provider::Codex] {
            let mut settings = crate::model::Settings {
                claude_path: Some(executable.clone()),
                codex_path: Some(executable.clone()),
                ..Default::default()
            };
            for extras in [
                &mut settings.agents_launch.claude,
                &mut settings.agents_launch.codex,
            ] {
                extras.env = vec![
                    ("CLAUDE_CONFIG_DIR".into(), "user-dir".into()),
                    ("codex_home".into(), "user-dir".into()),
                ];
            }
            let command = hidden_login_command(&settings, provider, &account, dir.path()).unwrap();
            let folders: Vec<_> = envs(&command)
                .into_iter()
                .filter(|(name, _)| {
                    name.eq_ignore_ascii_case("CLAUDE_CONFIG_DIR")
                        || name.eq_ignore_ascii_case("CODEX_HOME")
                })
                .collect();
            let variable = match provider {
                Provider::Claude => "CLAUDE_CONFIG_DIR",
                Provider::Codex => "CODEX_HOME",
            };
            assert_eq!(
                folders,
                [(variable.to_owned(), account.to_string_lossy().into_owned())],
                "{provider:?}"
            );
        }
    }

    // S-SE-3: inspect the sign-in's spawn spec without running a vendor CLI. The launch settings reach it, except a login
    // folder of their own, which the account's folder replaces (S-AC-14).
    #[test]
    fn hidden_sign_in_spec_receives_launch_env() {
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
                let env = envs(
                    &hidden_login_command(&settings, provider, dir.path(), dir.path()).unwrap(),
                );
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
                assert!(
                    env.contains(&(config_key.into(), dir.path().to_string_lossy().into_owned())),
                    "{provider:?}"
                );
                assert!(
                    !env.contains(&(config_key.into(), "user-dir".into())),
                    "{provider:?}"
                );
            }
        }
    }

    // S-AC-7 (SEC): the CLI is often npm's `.cmd` shim, which runs `node` through cmd.exe, and cmd.exe looks in the current
    // folder first. The variable stops that in the sign-in; the user's launch settings do not take it back (Windows names
    // are not case-sensitive).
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
                    let hidden =
                        hidden_login_command(&settings, provider, dir.path(), dir.path()).unwrap();
                    let hidden: Vec<_> = hidden
                        .get_envs()
                        .filter(|(name, _)| name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH))
                        .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
                        .collect();
                    let case = format!(
                        "{provider:?}, a .{} program, user value {user_value:?}",
                        program.extension().unwrap_or_default().to_string_lossy()
                    );
                    assert_eq!(hidden, [Some("1".to_owned())], "hidden, {case}");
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
    settings: Arc<SettingsService>,
    cwd: PathBuf,
}

impl LoginService {
    pub fn new(settings: Arc<SettingsService>, cwd: PathBuf) -> Self {
        Self {
            pending: Default::default(),
            running: Default::default(),
            finished: Default::default(),
            shutting_down: Default::default(),
            settings,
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
            // Before anything is made or started: only a folder Termplex made is signed in. An imported account's folder
            // is the reference app's, wherever it is (S-AC-14).
            if saved
                .as_ref()
                .is_some_and(|a| a.source.as_deref() == Some("orca"))
            {
                return Err(crate::accounts::not_owned());
            }
            accounts.ensure_owned(&dir, &root)?;
            std::fs::create_dir_all(&dir)?;
            let result = (|| {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(CoreError::Invalid("cancelled".into()));
                }
                let command = hidden_login_command(&settings, provider, &dir, &self.cwd)?;
                let timeout = std::time::Duration::from_secs(match provider {
                    Provider::Claude => 600,
                    Provider::Codex => 180,
                });
                run_hidden(command, provider, timeout, &cancelled, on_url)?;
                // never `None`, which would ask System default
                let identity = crate::auth::check(provider, Some(&dir.to_string_lossy()), program);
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
}
