//! Managed sign-in (S-AC-7): a hidden vendor CLI with an isolated login folder, cancellation and a deadline.
//! Only a captured sign-in URL reaches the UI, and the Claude sign-in takes a pasted code on its input
//! (`account_login_code`). An account is registered after `auth::check` resolves its email.
//! The sign-in runs only in a new folder Termplex made (`staging_dir`, `AccountService::ensure_owned`, S-AC-14). "Sign
//! in again" replaces an account's login only after the CLI says the new one is the same person (S-AC-4).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    accounts::{config_env, AccountService},
    error::ErrorCode,
    ids::new_id,
    model::{Account, Provider},
    settings::SettingsService,
    CoreError, Result,
};

/// The folder a re-auth signs in to, made by Termplex: <data_dir>/accounts/<provider>-<new id>. A new account signs in
/// to one too, and keeps it.
fn staging_dir(root: &Path, provider: Provider) -> PathBuf {
    root.join(format!("{:?}-{}", provider, new_id()).to_lowercase())
}

fn same_email(account: &Account, email: &str) -> bool {
    account.label.trim().to_lowercase() == email.trim().to_lowercase()
}

fn organization_of(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|o| !o.is_empty())
}

/// The account's own person: the same e-mail, in any case, and the same organization or workspace (S-AC-4).
pub(crate) fn same_person(account: &Account, email: &str, organization: Option<&str>) -> bool {
    same_email(account, email)
        && organization_of(account.organization.as_deref()) == organization_of(organization)
}

/// "You signed in as <email>. Sign in again as <account>." When the e-mails are the same, the organizations tell the two
/// apart.
fn other_person(account: &Account, email: &str, organization: Option<&str>) -> CoreError {
    let same = same_email(account, email);
    let who = |email: &str, organization: Option<&str>| match organization_of(organization) {
        Some(organization) if same => format!("{} ({organization})", email.trim()),
        _ => email.trim().to_owned(),
    };
    CoreError::coded(
        ErrorCode::ReauthOtherAccount,
        format!(
            "You signed in as {}. Sign in again as {}.",
            who(email, organization),
            who(&account.label, account.organization.as_deref())
        ),
    )
}

/// What sits at a login file's place. A link is never a file here: it is never followed, moved or deleted.
#[derive(PartialEq)]
enum Entry {
    Missing,
    File,
    Other,
}

fn entry(path: &Path) -> Entry {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => Entry::File,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Entry::Missing,
        _ => Entry::Other,
    }
}

/// "Sign in again" on an account whose folder Termplex made (S-AC-4): the staging folder's login file replaces the
/// account's, by rename only; no login file is read or copied. The account's own file waits aside as
/// `<file>.termplex-old` until `signed_in` says the account's folder is logged in as the same person, and is deleted
/// then. Otherwise both renames are undone, and the account keeps its own file.
fn move_login(
    provider: Provider,
    staging: &Path,
    folder: &Path,
    signed_in: impl Fn(&Path) -> bool,
) -> Result<()> {
    let name = crate::accounts::login_file(provider);
    let staged = staging.join(name);
    let current = folder.join(name);
    let aside = folder.join(format!("{name}.termplex-old"));
    let unchanged = |why: &str| {
        CoreError::Invalid(format!(
            "{why} The account was left as it was. Please try again."
        ))
    };
    if entry(&staged) != Entry::File {
        return Err(unchanged("The sign-in left no login file to use."));
    }
    // A file already aside is from a re-auth that did not finish; something other than a file at the login file's place
    // is not Termplex's to move. Both are left as they are.
    let had_old = match (entry(&current), entry(&aside)) {
        (Entry::File, Entry::Missing) => {
            std::fs::rename(&current, &aside)?;
            true
        }
        (Entry::Missing, Entry::Missing) => false,
        _ => {
            return Err(unchanged(
                "The account's folder holds an unexpected login file.",
            ))
        }
    };
    // The new file goes back to the staging folder (deleted with it), and the account's own file returns.
    let put_back = || -> Result<()> {
        if std::fs::rename(&current, &staged).is_err() && !had_old {
            let _ = std::fs::remove_file(&current);
        }
        if had_old {
            std::fs::rename(&aside, &current)?;
        }
        Ok(())
    };
    if let Err(error) = std::fs::rename(&staged, &current) {
        put_back()?;
        return Err(error.into());
    }
    if !signed_in(folder) {
        put_back()?;
        return Err(unchanged(
            "The new login did not work in the account's folder.",
        ));
    }
    if had_old {
        if let Err(error) = std::fs::remove_file(&aside) {
            tracing::warn!("could not delete the replaced login file: {error}");
        }
    }
    Ok(())
}

/// Deletes a folder a sign-in made, once `ensure_owned` still accepts it: a direct child of `accounts/`, not a link, not
/// System default's. A CLI that just ended can hold a file for a moment, so it is tried for a second.
fn discard(accounts: &AccountService, dir: &Path, root: &Path) {
    if accounts.ensure_owned(dir, root).is_err() {
        tracing::warn!(
            "left a sign-in folder that is not Termplex's: {}",
            dir.display()
        );
        return;
    }
    for _ in 0..20 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    tracing::warn!("could not delete the sign-in folder {}", dir.display());
}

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

/// Only expose an HTTPS sign-in URL, never the rest of the CLI output (which may contain secrets): a Codex sign-in page,
/// or Claude's own (`claude.ai` / `claude.com`, `/oauth/authorize` or `/cai/oauth/authorize`, S-AC-7). Any other host is
/// refused.
pub fn parse_login_url(output: &str) -> Option<String> {
    output
        .split(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        .find_map(|part| {
            let start = part.find("https://")?;
            let url = part[start..].trim_end_matches([')', ']', ',', '.', ';']);
            let rest = url.strip_prefix("https://")?;
            let host = rest.split('/').next()?;
            let path = rest[host.len()..].split(['?', '#']).next()?;
            let codex = matches!(host, "auth.openai.com" | "chatgpt.com" | "login.openai.com")
                && (path.contains("/oauth/")
                    || path.contains("/authorize")
                    || path.contains("/device"));
            let claude = matches!(host, "claude.ai" | "claude.com")
                && matches!(path, "/oauth/authorize" | "/cai/oauth/authorize");
            (codex || claude).then(|| url.to_owned())
        })
}

fn gateway_error(line: &str) -> bool {
    static GATEWAY: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\b(bad gateway|(?:http(?:/[0-9.]+)?|status(?: code)?)[: ]+\s*502)\b",
        )
        .unwrap()
    });
    GATEWAY.is_match(line)
}

/// The Claude sign-in's input while its CLI runs, where a pasted code goes (S-AC-7). A writer clones the `Arc` out, so
/// the sign-in's end never waits for a write.
type Input = std::sync::Mutex<Option<Arc<std::process::ChildStdin>>>;

/// `on_url` must not block on the caller or take a lock the caller holds, because `run_hidden` waits for an in-flight callback before returning.
/// A Claude sign-in's input is a pipe in `input` until it returns, whatever the outcome; other CLIs get none.
fn run_hidden(
    mut command: std::process::Command,
    provider: Provider,
    timeout: std::time::Duration,
    cancelled: &std::sync::atomic::AtomicBool,
    input: &Input,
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

    struct CloseInput<'a>(&'a Input);

    impl Drop for CloseInput<'_> {
        fn drop(&mut self) {
            *self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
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
    // Claude reads a pasted code on its input ("Paste code here if prompted"); it stays open until the CLI ends.
    if provider == Provider::Claude {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut job = crate::proc::JobGuard::new(&child);
    *input
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = child.stdin.take().map(Arc::new);
    // closed on every return: an end, a cancel or a deadline (a cancel and a deadline end the CLI first)
    let _close_input = CloseInput(input);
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
                // A link can arrive across reads; wait for its line delimiter or EOF.
                while let Some(end) = pending.find(['\r', '\n']) {
                    if gateway_error(&pending[..end]) {
                        gateway.store(true, Ordering::SeqCst);
                    }
                    if let Some(url) = parse_login_url(&pending[..end]) {
                        callback(url);
                    }
                    pending.drain(..=end);
                }
                if pending.len() > 65536 {
                    pending.clear();
                }
            }
            if gateway_error(&pending) {
                gateway.store(true, Ordering::SeqCst);
            }
            if let Some(url) = parse_login_url(&pending) {
                callback(url);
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

    #[test]
    fn bughunt_login_query_is_not_path() {
        let output =
            "https://chatgpt.com/help?next=/device https://auth.openai.com/oauth/authorize";
        assert_eq!(
            parse_login_url(output).as_deref(),
            Some("https://auth.openai.com/oauth/authorize")
        );
    }

    #[test]
    fn bughunt_login_unrelated_number() {
        assert!(super::gateway_error("HTTP/1.1 502"));
        assert!(super::gateway_error("status code: 502"));
        assert!(!super::gateway_error("HTTP 5020"));
        assert!(!super::gateway_error("port 502"));
        let mut command = crate::proc::cmd("cmd.exe");
        command.args(["/D", "/C", "echo invalid input on port 15020 & exit /b 1"]);
        let error = run_hidden(
            command,
            Provider::Codex,
            Duration::from_secs(10),
            &AtomicBool::new(false),
            &Default::default(),
            |_| {},
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("Codex sign-in failed."),
            "{error}"
        );
    }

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
        use std::sync::{atomic::Ordering, mpsc};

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
        let (completed, callbacks) = mpsc::channel();
        let result = run_hidden(
            command,
            Provider::Codex,
            Duration::from_secs(20),
            &cancelled,
            &Default::default(),
            move |url| completed.send((url, std::time::Instant::now())).unwrap(),
        );
        let returned = std::time::Instant::now();
        cancel_thread.join().unwrap();
        let error = result.unwrap_err().to_string();
        assert!(error.contains("cancelled"), "{error}");
        assert!(
            dir.path().join("ready").exists(),
            "fake CLI never emitted its URL"
        );
        // Only disconnecting both pipe readers rules out a later callback.
        loop {
            match callbacks.recv_timeout(Duration::from_secs(10)) {
                Ok((url, finished)) => {
                    assert_eq!(url, "https://auth.openai.com/oauth/authorize?state=test");
                    assert!(
                        finished <= returned,
                        "URL callback completed after run_hidden returned"
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("login pipe readers did not finish"),
            }
        }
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
            &Default::default(),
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
            &Default::default(),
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
            &Default::default(),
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
            &Default::default(),
            |_| {},
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("Codex sign-in is temporarily unavailable. Please try again in a minute."));
    }
}

/// A sign-in under way: its cancel flag, and the Claude sign-in's input while its CLI runs (S-AC-7).
#[derive(Default)]
struct Pending {
    cancelled: std::sync::atomic::AtomicBool,
    input: Input,
}

pub struct LoginService {
    pending: std::sync::Mutex<std::collections::HashMap<String, Arc<Pending>>>,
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

    #[cfg(any(test, feature = "testing"))]
    pub fn account_login(
        &self,
        accounts: &AccountService,
        provider: Provider,
        account_id: Option<&str>,
        request_id: &str,
        on_url: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Vec<crate::model::Account>> {
        self.login_staged(accounts, provider, account_id, request_id, on_url)
            .map(|(accounts, _)| accounts)
    }

    /// A hidden, cancellable login, always inside a new folder Termplex makes. A new account is registered on it only
    /// after the CLI returns a real identity. "Sign in again" commits only when the CLI reports the account's own person
    /// (S-AC-4): an account on a folder Termplex made gets the new login file by rename, and an imported account moves
    /// into the new folder (S-AC-13). Anything else deletes the new folder and leaves the account as it was.
    pub(crate) fn login_staged(
        &self,
        accounts: &AccountService,
        provider: Provider,
        account_id: Option<&str>,
        request_id: &str,
        on_url: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<(Vec<crate::model::Account>, Option<String>)> {
        use std::sync::atomic::Ordering;
        let mut added = None;
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err(CoreError::Invalid("cancelled".into()));
        }
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(request_id.into())
            .or_default()
            .clone();
        let cancelled = &pending.cancelled;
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
            // Before anything is made or started: "Sign in again" goes on only for an account on a folder Termplex made,
            // or an imported one, whose folder is the reference app's and is never written (S-AC-13, S-AC-14).
            let imported = saved
                .as_ref()
                .is_some_and(|a| a.source.as_deref() == Some("orca"));
            let folder = saved
                .as_ref()
                .and_then(|a| a.config_dir.as_deref())
                .map(PathBuf::from);
            if let Some(folder) = folder.as_deref().filter(|_| !imported) {
                accounts.ensure_owned(folder, &root)?;
            }
            // Every sign-in runs inside a new folder: a new account's, or the temporary one of a re-auth (S-AC-4).
            let dir = staging_dir(&root, provider);
            accounts.ensure_owned(&dir, &root)?;
            std::fs::create_dir_all(&root)?;
            std::fs::create_dir(&dir)?;
            let result = (|| {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(CoreError::Invalid("cancelled".into()));
                }
                let command = hidden_login_command(&settings, provider, &dir, &self.cwd)?;
                let timeout = std::time::Duration::from_secs(match provider {
                    Provider::Claude => 600,
                    Provider::Codex => 180,
                });
                run_hidden(
                    command,
                    provider,
                    timeout,
                    cancelled,
                    &pending.input,
                    on_url,
                )?;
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
                let organization = identity.organization.as_deref();
                // a saved account always has its folder (checked above)
                match saved.as_ref().zip(folder.as_deref()) {
                    None => {
                        added = Some(
                            accounts
                                .add_authenticated(provider, email, &dir, organization)?
                                .id,
                        );
                    }
                    Some((account, _)) if !same_person(account, email, organization) => {
                        return Err(other_person(account, email, organization));
                    }
                    Some((account, _)) if imported => {
                        accounts.adopt_folder(&account.id, &dir, &root, email, organization)?;
                    }
                    Some((account, folder)) => {
                        // checked again right before the account's folder is written
                        accounts.ensure_owned(folder, &root)?;
                        move_login(provider, &dir, folder, |folder| {
                            let status = crate::auth::check(
                                provider,
                                Some(&folder.to_string_lossy()),
                                program,
                            );
                            status.state == crate::auth::AuthState::LoggedIn
                                && status.email.as_deref().is_some_and(|email| {
                                    same_person(account, email, status.organization.as_deref())
                                })
                        })?;
                        accounts.authenticated(&account.id, email, organization)?;
                    }
                }
                accounts.list()
            })();
            // The new folder stays only as a new account's folder, or as an imported account's new one. Otherwise it goes:
            // a failed, cancelled or refused sign-in, and a re-auth whose login file moved into the account's folder.
            if result.is_err() || (saved.is_some() && !imported) {
                discard(accounts, &dir, &root);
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
        result.map(|list| (list, added))
    }

    /// Cancel hidden CLIs and give their owning calls at most three seconds to reap them.
    pub fn shutdown(&self) {
        use std::sync::{atomic::Ordering, PoisonError};
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        self.shutting_down.store(true, Ordering::SeqCst);
        for pending in self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
        {
            pending.cancelled.store(true, Ordering::SeqCst);
        }
        let _ = self
            .finished
            .wait_timeout_while(running, std::time::Duration::from_secs(3), |running| {
                *running != 0
            })
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Writes `code` and a newline to the running Claude sign-in's input (S-AC-7): the code Claude's page shows when the
    /// browser cannot come back. It is trimmed, at most 512 characters, with no control character, and never logged or
    /// kept. NotFound when no Claude sign-in of `request_id` runs.
    pub fn account_login_code(&self, request_id: &str, code: &str) -> Result<()> {
        use std::{io::Write, sync::PoisonError};
        let code = code.trim();
        if code.is_empty() || code.chars().count() > 512 || code.chars().any(char::is_control) {
            return Err(CoreError::Invalid(
                "A sign-in code is one line of at most 512 characters.".into(),
            ));
        }
        let input = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request_id)
            .and_then(|pending| {
                pending
                    .input
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            })
            .ok_or_else(|| CoreError::NotFound("no Claude sign-in is waiting for a code".into()))?;
        // one write of the whole line, outside the locks: a sign-in that ends meanwhile closes its input regardless
        (&*input).write_all(format!("{code}\n").as_bytes())?;
        Ok(())
    }

    pub fn cancel_account_login(&self, request_id: &str) {
        use std::sync::atomic::Ordering;
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(request_id.into())
            .or_default()
            .cancelled
            .store(true, Ordering::SeqCst);
    }
}
