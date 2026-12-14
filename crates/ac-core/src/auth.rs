//! Who is logged in to an agent CLI under one login folder, found without calling a model (S-AC-5, PROTOCOLS "Account login").
//!
//! Claude answers `claude auth status` with JSON. Codex has `codex login status`, which prints one line to stderr and
//! no name, so the first choice is the `account/read` request of `codex app-server`, which also gives the e-mail and
//! the plan. Nothing here keeps or returns a key or a token: a status carries the state, how the login was made, the
//! e-mail and the plan, and the printed key of an API-key login is dropped with the rest of the text.

use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::{
    accounts::config_env,
    agents::{
        codex::{encode_notification, encode_request},
        process::LineProcess,
    },
    model::Provider,
    proc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuthState {
    LoggedIn,
    LoggedOut,
    /// The CLI did not answer, answered something this build does not read, or is not installed.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuthMethod {
    /// A person's own account (Claude.ai, ChatGPT).
    Account,
    /// A key: the CLI works, but there is no person to show.
    ApiKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AuthStatus {
    pub state: AuthState,
    pub method: Option<AuthMethod>,
    pub email: Option<String>,
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub organization: Option<String>,
}

impl AuthStatus {
    fn of(state: AuthState) -> Self {
        Self {
            state,
            method: None,
            email: None,
            plan: None,
            organization: None,
        }
    }

    fn logged_in(method: AuthMethod, email: Option<String>, plan: Option<String>) -> Self {
        Self {
            state: AuthState::LoggedIn,
            method: Some(method),
            email,
            plan,
            organization: None,
        }
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// The JSON `claude auth status` prints (to stdout, with exit code 1 when nobody is logged in).
pub fn parse_claude(stdout: &str) -> AuthStatus {
    let Ok(v) = serde_json::from_str::<Value>(stdout) else {
        return AuthStatus::of(AuthState::Unknown);
    };
    match v["loggedIn"].as_bool() {
        Some(true) => {
            let method = if v["authMethod"] == "api_key" {
                AuthMethod::ApiKey
            } else {
                AuthMethod::Account
            };
            let mut status =
                AuthStatus::logged_in(method, text(&v["email"]), text(&v["subscriptionType"]));
            status.organization = text(&v["orgName"]);
            status
        }
        Some(false) => AuthStatus::of(AuthState::LoggedOut),
        None => AuthStatus::of(AuthState::Unknown),
    }
}

/// The `result` of the `account/read` request of `codex app-server`: `account` is `null` when nobody is logged in.
pub fn parse_codex_account(result: &Value) -> AuthStatus {
    match result.get("account") {
        Some(Value::Null) => AuthStatus::of(AuthState::LoggedOut),
        Some(account @ Value::Object(_)) => {
            let method = if account["type"] == "apiKey" {
                AuthMethod::ApiKey
            } else {
                AuthMethod::Account
            };
            let mut status =
                AuthStatus::logged_in(method, text(&account["email"]), text(&account["planType"]));
            status.organization = text(&account["workspaceName"]);
            status
        }
        _ => AuthStatus::of(AuthState::Unknown),
    }
}

/// What `codex login status` prints: "Logged in using ChatGPT", "Not logged in", or a line naming an API key (and
/// showing it, masked: the line is read here and not kept).
pub fn parse_codex_login_status(output: &str) -> AuthStatus {
    let line = output.trim().to_lowercase();
    if line.starts_with("not logged in") {
        AuthStatus::of(AuthState::LoggedOut)
    } else if line.contains("api key") {
        AuthStatus::logged_in(AuthMethod::ApiKey, None, None)
    } else if line.starts_with("logged in") {
        AuthStatus::logged_in(AuthMethod::Account, None, None)
    } else {
        AuthStatus::of(AuthState::Unknown)
    }
}

const CLI_TIMEOUT: Duration = Duration::from_secs(15);

/// Asks the CLI under `config_dir` (`None`: its own default folder) who is logged in. `program` is the configured
/// path of the CLI, when there is one. Never calls a model, never changes a login.
pub fn check(provider: Provider, config_dir: Option<&str>, program: Option<&str>) -> AuthStatus {
    let env = config_env(provider, config_dir);
    let name = program.unwrap_or(match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    });
    // `find_cli`: a testing build takes no CLI from PATH unless the test asks for it (S-AC-14)
    let Ok(program) = proc::find_cli(name) else {
        return AuthStatus::of(AuthState::Unknown);
    };
    match provider {
        Provider::Claude => {
            let mut command = status_command(&program, ["auth", "status"], &env);
            // a named folder's own login, as a managed launch sees it: an inherited key is not that login (S-AC-17)
            if config_dir.is_some() {
                for name in crate::accounts::CLAUDE_AUTH_VARS {
                    command.env_remove(name);
                }
            }
            // the JSON is on stdout whatever the exit code
            proc::run_capture(command, CLI_TIMEOUT)
                .map_or(AuthStatus::of(AuthState::Unknown), |out| {
                    parse_claude(&out.stdout)
                })
        }
        Provider::Codex => codex_account(&program, &env).unwrap_or_else(|| {
            // this one prints to stderr
            proc::run_capture(
                status_command(&program, ["login", "status"], &env),
                CLI_TIMEOUT,
            )
            .map_or(AuthStatus::of(AuthState::Unknown), |out| {
                parse_codex_login_status(&format!("{}{}", out.stderr, out.stdout))
            })
        }),
    }
}

/// The question `args` to the CLI at `program` under `env`. Nothing starts here. A CLI shim runs `node` through cmd.exe,
/// which looks in the current folder first: the variable (set after `env`, which does not take it back) stops that.
fn status_command(
    program: &Path,
    args: [&str; 2],
    env: &[(String, String)],
) -> std::process::Command {
    let mut command = proc::cmd(program);
    command
        .args(args)
        .envs(env.iter().cloned())
        .env(proc::NO_CWD_SEARCH, "1");
    command
}

/// The reply with this id, skipping the notifications the server sends on its own; `None` at the deadline or when the
/// server is gone.
fn reply(rx: &mpsc::Receiver<Value>, id: u64, deadline: Instant) -> Option<Value> {
    loop {
        let message = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?;
        if message["id"] == id {
            return Some(message);
        }
    }
}

/// `initialize`, `initialized`, `account/read` on a short-lived `codex app-server` (0.3 to 2 seconds). `None` when
/// the server does not start or does not answer in time.
fn codex_account(program: &Path, env: &[(String, String)]) -> Option<AuthStatus> {
    let (tx, rx) = mpsc::channel();
    let process = LineProcess::spawn(
        program,
        &["app-server".into()],
        &std::env::temp_dir(),
        env,
        Box::new(move |line| {
            if let Ok(message) = serde_json::from_str::<Value>(&line) {
                let _ = tx.send(message);
            }
        }),
        Box::new(|_| {}),
    )
    .ok()?;
    let status = (|| {
        let deadline = Instant::now() + CLI_TIMEOUT;
        let hello = json!({"clientInfo": {"name": "agent-console", "title": null, "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": false}});
        process
            .write_line(&encode_request(1, "initialize", hello))
            .ok()?;
        reply(&rx, 1, deadline)?;
        process
            .write_line(&encode_notification("initialized"))
            .ok()?;
        process
            .write_line(&encode_request(
                2,
                "account/read",
                json!({"refreshToken": false}),
            ))
            .ok()?;
        reply(&rx, 2, deadline)?
            .get("result")
            .map(parse_codex_account)
    })();
    // S-AC-14: the answer is ready even if the process is still saving its login.
    process.close_in_background(Duration::from_secs(5));
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE_IN: &str = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","analyticsDisabled":false,"projectsDirectory":"C:\\Users\\me\\.claude\\projects","configDirectory":"C:\\Users\\me\\.claude","loginExpiresAt":"2026-12-01T00:00:00.000Z","consoleProfileSignInOffered":true,"email":"user@example.com","orgId":"org-0","orgName":"user@example.com's Organization","subscriptionType":"max","storedClaudeAiLogin":true,"planTier":"max_20x"}"#;
    const CLAUDE_OUT: &str = r#"{"loggedIn":false,"authMethod":"none","apiProvider":"firstParty","analyticsDisabled":false,"projectsDirectory":"C:\\x\\projects","configDirectory":"C:\\x","loginExpiresAt":null,"consoleProfileSignInOffered":true}"#;
    const CLAUDE_KEY: &str = r#"{"loggedIn":true,"authMethod":"api_key","apiProvider":"firstParty","analyticsDisabled":false,"configDirectory":"C:\\x","loginExpiresAt":null,"apiKeySource":"ANTHROPIC_API_KEY"}"#;

    // S-AC-5
    #[test]
    fn claude_status_names_the_person_and_the_plan() {
        let s = parse_claude(CLAUDE_IN);
        assert_eq!(s.state, AuthState::LoggedIn);
        assert_eq!(s.method, Some(AuthMethod::Account));
        assert_eq!(s.email.as_deref(), Some("user@example.com"));
        assert_eq!(s.plan.as_deref(), Some("max"));
    }

    // S-AC-5
    #[test]
    fn claude_status_tells_nobody_from_a_key_from_something_unreadable() {
        assert_eq!(
            parse_claude(CLAUDE_OUT),
            AuthStatus::of(AuthState::LoggedOut)
        );
        let key = parse_claude(CLAUDE_KEY);
        assert_eq!(
            (key.state, key.method, key.email),
            (AuthState::LoggedIn, Some(AuthMethod::ApiKey), None)
        );
        for bad in ["", "not json", "{}", r#"{"loggedIn":"yes"}"#] {
            assert_eq!(
                parse_claude(bad),
                AuthStatus::of(AuthState::Unknown),
                "{bad:?}"
            );
        }
    }

    // S-AC-5
    #[test]
    fn codex_account_read_gives_the_person_the_plan_or_nobody() {
        let chatgpt = json!({"account": {"type": "chatgpt", "email": "user@example.com", "planType": "pro", "workspaceName": null}, "requiresOpenaiAuth": true});
        let s = parse_codex_account(&chatgpt);
        assert_eq!(
            (s.state, s.method),
            (AuthState::LoggedIn, Some(AuthMethod::Account))
        );
        assert_eq!(
            (s.email.as_deref(), s.plan.as_deref()),
            (Some("user@example.com"), Some("pro"))
        );
        let key = parse_codex_account(&json!({"account": {"type": "apiKey"}}));
        assert_eq!(
            (key.state, key.method, key.email),
            (AuthState::LoggedIn, Some(AuthMethod::ApiKey), None)
        );
        assert_eq!(
            parse_codex_account(&json!({"account": null})),
            AuthStatus::of(AuthState::LoggedOut)
        );
        assert_eq!(
            parse_codex_account(&json!({})),
            AuthStatus::of(AuthState::Unknown)
        );
    }

    // S-AC-5
    #[test]
    fn codex_login_status_text_is_read_and_a_printed_key_is_not_kept() {
        let s = parse_codex_login_status("Logged in using ChatGPT\n");
        assert_eq!(
            (s.state, s.method),
            (AuthState::LoggedIn, Some(AuthMethod::Account))
        );
        assert_eq!(
            parse_codex_login_status("Not logged in\n").state,
            AuthState::LoggedOut
        );
        let key = parse_codex_login_status("API key configured - sk-proj-***abcd\n");
        assert_eq!(
            (key.state, key.method),
            (AuthState::LoggedIn, Some(AuthMethod::ApiKey))
        );
        assert!(!format!("{key:?}").contains("sk-"));
        assert_eq!(parse_codex_login_status("").state, AuthState::Unknown);
        assert_eq!(
            parse_codex_login_status("error: something else").state,
            AuthState::Unknown
        );
    }

    // S-AC-5 (SEC, review of the spawns): the CLI is often npm's `.cmd` shim, which runs `node` through cmd.exe, and cmd.exe
    // looks in the current folder first. Both status questions ask it not to, after the login folder's own variables (and
    // any other of the caller's, whatever its case: Windows names are not case-sensitive).
    #[test]
    fn auth_status_spawn_has_no_cwd_search() {
        for (provider, args) in [
            (Provider::Claude, ["auth", "status"]),
            (Provider::Codex, ["login", "status"]),
        ] {
            for user_value in [None, Some("0")] {
                let mut env = config_env(provider, Some(r"D:\login"));
                if let Some(value) = user_value {
                    env.push(("nodefaultcurrentdirectoryinexepath".into(), value.into()));
                }
                let command = status_command(Path::new("agent.exe"), args, &env);
                let set: Vec<_> = command
                    .get_envs()
                    .filter(|(name, _)| name.eq_ignore_ascii_case(proc::NO_CWD_SEARCH))
                    .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
                    .collect();
                assert_eq!(
                    set,
                    [Some("1".to_owned())],
                    "{provider:?}, user value {user_value:?}"
                );
                assert!(
                    command
                        .get_envs()
                        .any(|(name, _)| name == "CLAUDE_CONFIG_DIR" || name == "CODEX_HOME"),
                    "{provider:?}: the login folder is still handed on"
                );
            }
        }
    }

    /// A stand-in for the CLI on the machine: a batch file that answers the way the real ones do.
    #[cfg(windows)]
    fn fake_cli(dir: &Path, body: &str) -> String {
        let path = dir.join("fakecli.cmd");
        std::fs::write(&path, format!("@echo off\r\n{body}\r\n")).unwrap();
        path.to_string_lossy().into_owned()
    }

    // S-AC-5: the JSON counts whatever the exit code is, and the answer comes from the program that was asked.
    #[cfg(windows)]
    #[test]
    fn the_claude_check_reads_stdout_whatever_the_exit_code() {
        let dir = crate::testing::temp_dir();
        let out = fake_cli(
            dir.path(),
            &format!("if \"%1 %2\"==\"auth status\" (echo {CLAUDE_OUT}& exit /b 1)\r\nexit /b 2"),
        );
        assert_eq!(
            check(Provider::Claude, None, Some(&out)).state,
            AuthState::LoggedOut
        );
        let in_ = fake_cli(
            dir.path(),
            &format!("if \"%1 %2\"==\"auth status\" (echo {CLAUDE_KEY}& exit /b 0)\r\nexit /b 2"),
        );
        assert_eq!(
            check(Provider::Claude, None, Some(&in_)).method,
            Some(AuthMethod::ApiKey)
        );
        let none = fake_cli(dir.path(), "exit /b 3");
        assert_eq!(
            check(Provider::Claude, None, Some(&none)).state,
            AuthState::Unknown
        );
    }

    // S-AC-5: a Codex whose app server does not start is still asked with `login status`.
    #[cfg(windows)]
    #[test]
    fn the_codex_check_falls_back_to_login_status() {
        let dir = crate::testing::temp_dir();
        let cli = fake_cli(
            dir.path(),
            "if \"%1\"==\"app-server\" exit /b 1\r\nif \"%1 %2\"==\"login status\" (echo Logged in using ChatGPT 1>&2& exit /b 0)\r\nexit /b 2",
        );
        let s = check(Provider::Codex, None, Some(&cli));
        assert_eq!(
            (s.state, s.method),
            (AuthState::LoggedIn, Some(AuthMethod::Account))
        );
    }
}
