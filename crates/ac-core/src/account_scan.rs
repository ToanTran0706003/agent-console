use crate::{
    accounts::{folder_variable, CLAUDE_AUTH_VARS},
    auth::{self, AuthMethod, AuthState, AuthStatus},
    hosts::{
        exec::{host_argv, LOGIN_SHELL},
        gate::{HostGate, Priority},
        ports::require_enabled,
    },
    model::{HostKind, HostSignIn, Provider, ScanProblem, ScanSource, ScannedSignIn},
    proc, Core, CoreError, Result,
};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(15);
const PROVIDERS: [Provider; 2] = [Provider::Claude, Provider::Codex];
type Check = std::result::Result<AuthStatus, ScanProblem>;

fn cli(provider: Provider) -> (&'static str, [&'static str; 2]) {
    match provider {
        Provider::Claude => ("claude", ["auth", "status"]),
        Provider::Codex => ("codex", ["login", "status"]),
    }
}

fn remote_probe() -> String {
    format!(r#"{LOGIN_SHELL} -c 'command -v "$1" >/dev/null || exit 127; exec "$@"' sh "$@""#)
}

fn check(provider: Provider, host: &str, cmd: Command, timeout: Duration) -> Check {
    let start = Instant::now();
    let (out, code) = HostGate::global()
        .run_with_code(host, Priority::User, None, cmd, timeout)
        .ok()
        .flatten()
        .ok_or_else(|| {
            if start.elapsed() >= timeout {
                ScanProblem::Timeout
            } else {
                ScanProblem::Failed
            }
        })?;
    if code == Some(127) {
        return Err(ScanProblem::MissingCli);
    }
    let status = match provider {
        Provider::Claude => auth::parse_claude(&out.stdout),
        Provider::Codex => auth::parse_codex_login_status(&format!("{}{}", out.stderr, out.stdout)),
    };
    if status.state == AuthState::Unknown {
        Err(ScanProblem::Failed)
    } else {
        Ok(status)
    }
}

fn local(provider: Provider, program: Option<&str>, folder: &Path, timeout: Duration) -> Check {
    let (name, args) = cli(provider);
    let path = proc::find_cli(program.unwrap_or(name)).map_err(|_| ScanProblem::MissingCli)?;
    if !folder.is_dir() {
        return Ok(AuthStatus::of(AuthState::LoggedOut));
    }
    let mut cmd = auth::status_command(&path, args, &[]);
    cmd.env(folder_variable(provider), folder);
    for name in CLAUDE_AUTH_VARS
        .into_iter()
        .chain(["OPENAI_API_KEY", "CODEX_API_KEY"])
    {
        cmd.env_remove(name);
    }
    check(provider, "local", cmd, timeout)
}

fn parts(result: Check) -> (AuthStatus, Option<ScanProblem>) {
    match result {
        Ok(status) => (status, None),
        Err(problem) => (AuthStatus::of(AuthState::Unknown), Some(problem)),
    }
}

impl Core {
    pub fn accounts_scan(
        &self,
        mut on_row: impl FnMut(ScannedSignIn),
    ) -> Result<Vec<ScannedSignIn>> {
        let present = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        let settings = self.settings.get()?;
        let accounts = self.accounts.list()?;
        let mut rows = Vec::new();
        let mut send = |row: ScannedSignIn| {
            on_row(row.clone());
            rows.push(row);
        };
        for name in CLAUDE_AUTH_VARS
            .into_iter()
            .chain(["OPENAI_API_KEY", "CODEX_API_KEY"])
            .filter(|n| present(n))
        {
            send(ScannedSignIn {
                provider: if CLAUDE_AUTH_VARS.contains(&name) {
                    Provider::Claude
                } else {
                    Provider::Codex
                },
                source: ScanSource::Environment,
                reference: Some(name.into()),
                folder: None,
                status: AuthStatus::of(AuthState::Unknown),
                problem: None,
                added: false,
            });
        }
        for profile in self.scanned_profiles()? {
            let mut status = AuthStatus::of(AuthState::LoggedIn);
            status.method = Some(AuthMethod::Account);
            status.email = Some(profile.label);
            status.organization = profile.organization;
            send(ScannedSignIn {
                provider: profile.provider,
                source: ScanSource::Orca,
                reference: profile.external_id,
                folder: None,
                status,
                problem: None,
                added: !profile.id.is_empty(),
            });
        }
        for provider in PROVIDERS {
            let folder = self.accounts.primary_dir(provider).ok();
            let program = match provider {
                Provider::Claude => &settings.claude_path,
                Provider::Codex => &settings.codex_path,
            };
            let (status, problem) = parts(
                folder
                    .as_deref()
                    .ok_or(ScanProblem::Failed)
                    .and_then(|dir| local(provider, program.as_deref(), dir, TIMEOUT)),
            );
            let var = folder_variable(provider);
            send(ScannedSignIn {
                provider,
                source: ScanSource::SystemDefault,
                reference: present(var).then(|| var.into()),
                folder: folder.map(|dir| dir.to_string_lossy().into_owned()),
                added: status.state == AuthState::LoggedIn
                    && !accounts
                        .iter()
                        .any(|a| a.provider == provider && a.is_default),
                status,
                problem,
            });
        }
        Ok(rows)
    }

    pub fn host_sign_ins(&self, host_id: &str) -> Result<Vec<HostSignIn>> {
        let host = self.hosts.get(host_id)?;
        require_enabled(&host)?;
        if !matches!(host.kind, HostKind::Wsl | HostKind::Ssh) {
            return Err(CoreError::Invalid("unsupported machine".into()));
        }
        PROVIDERS
            .into_iter()
            .map(|provider| {
                let (name, args) = cli(provider);
                let (exe, argv) = host_argv(
                    &host,
                    None,
                    "sh",
                    &["-c", &remote_probe(), "sh", name, args[0], args[1]],
                )?;
                let mut cmd = proc::cmd(exe);
                cmd.args(argv);
                let (status, problem) = parts(check(provider, &host.id, cmd, TIMEOUT));
                Ok(HostSignIn {
                    provider,
                    status,
                    problem,
                    checked_at: chrono::Utc::now().to_rfc3339(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::NullSink, hosts::gate::log_capture, testing::temp_dir};
    use std::{fs, sync::Arc};

    #[test]
    fn account_scan_finds_cli_only_on_login_path() {
        let home = temp_dir();
        let bin = home.path().join("bin");
        let login = home.path().join("login");
        fs::create_dir(&bin).unwrap();
        fs::create_dir(&login).unwrap();
        fs::write(
            bin.join("getent"),
            "#!/bin/sh\nprintf 'fixture:x:1:1:fixture:/:%s\\n' \"$PWD/bin/login-shell\"\n",
        )
        .unwrap();
        fs::write(
            bin.join("login-shell"),
            r#"#!/bin/sh
[ "$1" = -l ] || exit 91
shift
export PATH="$PWD/login:$PATH"
exec sh "$@"
"#,
        )
        .unwrap();
        fs::write(
            login.join("fixture-cli"),
            "#!/bin/sh\nprintf '%s %s' \"$1\" \"$2\"\n",
        )
        .unwrap();
        let output = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"
export PATH="$PWD/bin:/usr/bin:/bin"
chmod +x bin/* login/*
command -v fixture-cli >/dev/null && exit 92
sh -c "$T_PROBE" sh fixture-cli auth status"#,
            &[("T_PROBE", &remote_probe())],
        );
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, b"auth status");
    }

    #[test]
    fn account_scan_distinguishes_missing_cli_from_failed_check() {
        assert_eq!(
            local(
                Provider::Claude,
                Some("missing-scan-tool"),
                Path::new("."),
                TIMEOUT
            )
            .unwrap_err(),
            ScanProblem::MissingCli
        );
    }

    #[cfg(windows)]
    #[test]
    fn account_scan_fake_status_override_logout_timeout_and_secrets() {
        let dir = temp_dir();
        let script = dir.path().join("fake.cmd");
        let run = |body: &str, provider, timeout| {
            fs::write(&script, format!("@echo off\r\n{body}\r\n")).unwrap();
            local(provider, script.to_str(), dir.path(), timeout)
        };
        let signed=run(r#"if "%CLAUDE_CONFIG_DIR%\"=="%~dp0" echo {"loggedIn":true,"orgName":"Test","token":"never-expose"}"#,Provider::Claude,TIMEOUT).unwrap();
        assert_eq!(signed.organization.as_deref(), Some("Test"));
        assert!(!format!("{signed:?}").contains("never-expose"));
        assert_eq!(
            run("echo Not logged in 1>&2", Provider::Codex, TIMEOUT)
                .unwrap()
                .state,
            AuthState::LoggedOut
        );
        assert_eq!(
            run("echo unreadable", Provider::Claude, TIMEOUT).unwrap_err(),
            ScanProblem::Failed
        );
        assert_eq!(
            run(
                ":loop\r\ngoto loop",
                Provider::Claude,
                Duration::from_millis(250)
            )
            .unwrap_err(),
            ScanProblem::Timeout
        );
    }

    #[test]
    fn account_scan_never_exports_keys() {
        let dir = temp_dir();
        let core = Core::open(dir.path(), Arc::new(NullSink)).unwrap();
        let mut channel = Vec::new();
        let mut result = Vec::new();
        let vars = [
            ("ANTHROPIC_API_KEY", "fixture-private-one"),
            ("OPENAI_API_KEY", "fixture-private-two"),
        ];
        if std::env::var_os("AC_SCAN_FIXTURE").is_none() {
            let output = proc::cmd(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "account_scan::tests::account_scan_never_exports_keys",
                ])
                .env("AC_SCAN_FIXTURE", "1")
                .envs(vars)
                .env("CLAUDE_CONFIG_DIR", dir.path())
                .output()
                .unwrap();
            assert!(output.status.success());
            assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
            for (_, value) in vars {
                assert!(!String::from_utf8_lossy(&output.stdout).contains(value));
                assert!(!String::from_utf8_lossy(&output.stderr).contains(value));
            }
            return;
        }
        let folder = std::path::PathBuf::from(std::env::var_os("CLAUDE_CONFIG_DIR").unwrap());
        core.accounts
            .set_primary_for_test(Provider::Claude, folder.clone());
        let logs = log_capture::capture(|| {
            result = core.accounts_scan(|row| channel.push(row)).unwrap();
        });
        assert!(result
            .iter()
            .any(|r| r.reference.as_deref() == Some("CLAUDE_CONFIG_DIR")
                && r.folder.as_deref() == folder.to_str()));
        assert_eq!(result, channel);
        for (key, value) in vars {
            assert!(result
                .iter()
                .any(|row| row.reference.as_deref() == Some(key)));
            assert!(!format!("{result:?}{channel:?}{logs:?}").contains(value));
        }
    }
}
