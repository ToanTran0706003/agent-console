use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(any(test, feature = "testing"))]
use std::sync::{Mutex, PoisonError};

use crate::agents::{
    claude::ClaudeHandle, codex::CodexHandle, AgentHandle, InboundFn, SpawnOptions,
};
use crate::model::{AgentKind, Session, Settings};
use crate::pgclient::{
    bridge::{self, BridgeServer},
    PgClient,
};
use crate::projects::ProjectService;
use crate::pty::PtySpec;
use crate::settings_blocks::{agents_launch::LaunchExtras, terminal::ShellChoice};
use crate::{CoreError, Result};

pub(crate) fn shell(which: impl Fn(&str) -> bool) -> String {
    if which("pwsh.exe") {
        "pwsh.exe"
    } else {
        "powershell.exe"
    }
    .into()
}

fn find_shell(
    program: &str,
    path: Option<&OsStr>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .map(|dir| dir.join(program))
        .find(|candidate| {
            // WSL's launcher can precede Git for Windows; continue searching PATH.
            !(program == "bash.exe"
                && candidate
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case("System32")))
                && exists(candidate)
        })
}

pub(crate) fn resolve_shell(
    choice: &ShellChoice,
    find: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    program_files: Option<&Path>,
) -> Result<String> {
    Ok(match choice {
        ShellChoice::Auto => shell(|name| find(name).is_some()),
        ShellChoice::WindowsPowerShell => "powershell.exe".into(),
        ShellChoice::PowerShell7 => "pwsh.exe".into(),
        ShellChoice::Cmd => "cmd.exe".into(),
        ShellChoice::Custom(path) => path.clone(),
        ShellChoice::GitBash => {
            let from_path = find("bash.exe");
            let path = from_path
                .or_else(|| {
                    program_files
                        .map(|base| base.join("Git").join("bin").join("bash.exe"))
                        .filter(|path| exists(path))
                })
                .ok_or_else(|| {
                    CoreError::Invalid(
                        "Git Bash was not found on PATH or in Program Files\\Git\\bin\\bash.exe"
                            .into(),
                    )
                })?;
            path.to_string_lossy().into_owned()
        }
    })
}

/// Windows CRT argument rules (no shell expansion): quotes group, and N backslashes
/// before a quote give N/2 backslashes plus either an escaped quote or a delimiter.
pub(crate) fn split_windows_args(input: &str) -> Vec<String> {
    let mut chars = input.chars().peekable();
    let mut args = Vec::new();
    while chars.peek().is_some() {
        while chars.peek().is_some_and(|c| matches!(c, ' ' | '\t')) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while let Some(&c) = chars.peek() {
            if !quoted && matches!(c, ' ' | '\t') {
                break;
            }
            let mut slashes = 0;
            while chars.peek() == Some(&'\\') {
                chars.next();
                slashes += 1;
            }
            if chars.peek() == Some(&'"') {
                arg.extend(std::iter::repeat_n('\\', slashes / 2));
                chars.next();
                if slashes % 2 == 1 {
                    arg.push('"');
                } else if quoted && chars.peek() == Some(&'"') {
                    chars.next();
                    arg.push('"');
                } else {
                    quoted = !quoted;
                }
            } else {
                arg.extend(std::iter::repeat_n('\\', slashes));
                if !quoted && chars.peek().is_some_and(|c| matches!(c, ' ' | '\t')) {
                    break;
                }
                if let Some(c) = chars.next() {
                    arg.push(c);
                }
            }
        }
        args.push(arg);
    }
    args
}

fn extras(settings: &Settings, agent: AgentKind) -> Option<&LaunchExtras> {
    match agent {
        AgentKind::Claude => Some(&settings.agents_launch.claude),
        AgentKind::Codex => Some(&settings.agents_launch.codex),
        AgentKind::Blank => None,
    }
}

pub(crate) fn launch_args(settings: &Settings, agent: AgentKind) -> Vec<String> {
    extras(settings, agent)
        .map(|e| split_windows_args(&e.args))
        .unwrap_or_default()
}

fn merge_env(env: &mut Vec<(String, String)>, extras: impl IntoIterator<Item = (String, String)>) {
    for (key, value) in extras {
        env.retain(|(name, _)| !name.eq_ignore_ascii_case(&key));
        env.push((key, value));
    }
}

/// Inherited process env < account env < agent extras < configured proxy env.
pub(crate) fn launch_env(settings: &Settings, agent: AgentKind) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if let Some(extras) = extras(settings, agent) {
        merge_env(&mut env, extras.env.clone());
    }
    if let Some(url) = &settings.network.proxy_url {
        merge_env(
            &mut env,
            ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"].map(|name| (name.into(), url.clone())),
        );
    }
    if let Some(bypass) = &settings.network.proxy_bypass {
        merge_env(&mut env, [("NO_PROXY".into(), bypass.clone())]);
    }
    env
}

pub(crate) fn command_spec(
    settings: &Settings,
    agent: AgentKind,
    spec: &mut PtySpec,
) -> Result<()> {
    if agent == AgentKind::Blank {
        let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let path = std::env::var_os("PATH");
        spec.program = resolve_shell(
            &settings.terminal.shell,
            |program| find_shell(program, path.as_deref(), Path::is_file),
            Path::is_file,
            program_files.as_deref(),
        )?;
    }
    spec.args.extend(launch_args(settings, agent));
    merge_env(&mut spec.env, launch_env(settings, agent));
    Ok(())
}

pub(crate) struct SessionBridge {
    pub server: Arc<BridgeServer>,
    projects: Arc<ProjectService>,
    pg: Arc<PgClient>,
    rt: tokio::runtime::Handle,
    #[cfg(any(test, feature = "testing"))]
    test_exe: Mutex<Option<PathBuf>>,
}

impl SessionBridge {
    pub fn new(
        server: Arc<BridgeServer>,
        projects: Arc<ProjectService>,
        pg: Arc<PgClient>,
        rt: tokio::runtime::Handle,
    ) -> Self {
        Self {
            server,
            projects,
            pg,
            rt,
            #[cfg(any(test, feature = "testing"))]
            test_exe: Mutex::default(),
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_test_exe(&self, exe: PathBuf) {
        *self.test_exe.lock().unwrap_or_else(PoisonError::into_inner) = Some(exe);
    }

    pub fn configure(
        &self,
        session: &Session,
        args: &mut Vec<String>,
        env: &mut Vec<(String, String)>,
    ) -> Result<()> {
        if !cfg!(windows) || session.agent == AgentKind::Blank {
            return Ok(());
        }
        let project = self.projects.get(&session.project_id)?;
        let Some(id) = project.config.workflow.db_connection_id else {
            return Ok(());
        };
        if !self.pg.agent_access_enabled(&id)? {
            return Ok(());
        }
        let exe = self.exe()?;
        let _runtime = self.rt.enter();
        let registration = self.server.register(&session.id)?;
        let (bridge_args, bridge_env) = bridge::launch(session.agent, &exe, &registration);
        args.extend(bridge_args);
        merge_env(env, bridge_env);
        Ok(())
    }

    fn exe(&self) -> std::io::Result<PathBuf> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(exe) = self
            .test_exe
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Ok(exe);
        }
        std::env::current_exe()
    }
}

pub(crate) fn chat_agent(
    agent: AgentKind,
    opts: SpawnOptions,
    args: Vec<String>,
    on_inbound: InboundFn,
) -> Result<Box<dyn AgentHandle>> {
    match agent {
        AgentKind::Claude => Ok(Box::new(ClaudeHandle::spawn_with_args(
            opts, on_inbound, args,
        )?)),
        AgentKind::Codex => Ok(Box::new(CodexHandle::spawn_with_args(
            opts, on_inbound, args,
        )?)),
        AgentKind::Blank => Err(CoreError::Invalid(
            "a blank terminal is not a chat agent".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AgentKind, Settings};
    use crate::pty::PtySpec;
    use crate::settings_blocks::terminal::ShellChoice;
    use serde_json::json;
    use std::path::{Path, PathBuf};

    // S-SE-3
    #[test]
    fn shell_resolution_matrix() {
        let missing = |_: &str| None;
        let absent = |_: &Path| false;
        let found = |name: &str| Some(PathBuf::from(name));
        for (choice, expected) in [
            (ShellChoice::Auto, "pwsh.exe"),
            (ShellChoice::WindowsPowerShell, "powershell.exe"),
            (ShellChoice::PowerShell7, "pwsh.exe"),
            (ShellChoice::Cmd, "cmd.exe"),
            (
                ShellChoice::Custom("D:\\Tools\\my shell.exe".into()),
                "D:\\Tools\\my shell.exe",
            ),
        ] {
            assert_eq!(
                resolve_shell(&choice, found, absent, None).unwrap(),
                expected
            );
        }
        assert_eq!(
            resolve_shell(&ShellChoice::Auto, missing, absent, None).unwrap(),
            "powershell.exe"
        );
        let git = PathBuf::from("D:\\Git\\bin\\bash.exe");
        assert_eq!(
            resolve_shell(&ShellChoice::GitBash, |_| Some(git.clone()), absent, None).unwrap(),
            git.to_string_lossy()
        );
        let base = Path::new("C:\\Program Files");
        let fallback = base.join("Git").join("bin").join("bash.exe");
        assert_eq!(
            resolve_shell(
                &ShellChoice::GitBash,
                missing,
                |p| p == fallback,
                Some(base)
            )
            .unwrap(),
            fallback.to_string_lossy()
        );
        assert!(resolve_shell(&ShellChoice::GitBash, missing, absent, Some(base)).is_err());
        let wsl = PathBuf::from("C:\\Windows\\System32");
        let git_bin = PathBuf::from("D:\\Tools\\Git\\bin");
        let path = std::env::join_paths([&wsl, &git_bin]).unwrap();
        assert_eq!(
            find_shell("bash.exe", Some(&path), |_| true),
            Some(git_bin.join("bash.exe"))
        );
        assert_eq!(
            find_shell("pwsh.exe", Some(&path), |_| true),
            Some(wsl.join("pwsh.exe"))
        );
        assert_eq!(find_shell("bash.exe", Some(&path), |_| false), None);
    }

    // S-SE-3
    #[test]
    fn windows_args_splitter() {
        for (input, expected) in [
            ("", vec![]),
            (" \t ", vec![]),
            (
                r#"--model "a b" --empty "" tail"#,
                vec!["--model", "a b", "--empty", "", "tail"],
            ),
            (r#"a" b "c"#, vec!["a b c"]),
            (r#""a"b"#, vec!["ab"]),
            (r#""a""b"""#, vec!["a\"b\""]),
            (r#"a\\\"b c d"#, vec![r#"a\"b"#, "c", "d"]),
            (r#"a\\\\"b c" d e"#, vec![r#"a\\b c"#, "d", "e"]),
            (
                r#""C:\some path\\" plain\path"#,
                vec!["C:\\some path\\", "plain\\path"],
            ),
            (r#"trailing\ next"#, vec!["trailing\\", "next"]),
            ("\"unterminated value", vec!["unterminated value"]),
            ("'single quotes'", vec!["'single", "quotes'"]),
            ("ế\t🙂", vec!["ế", "🙂"]),
        ] {
            assert_eq!(split_windows_args(input), expected, "input {input:?}");
        }
    }

    // S-SE-3
    #[test]
    fn launch_env_args_merge_and_proxy() {
        let settings: Settings = serde_json::from_value({
            let mut settings = serde_json::to_value(Settings::default()).unwrap();
            settings["agents_launch"] = json!({
                "claude":{"args":"--model \"two words\"","env":[["A","first"],["a","last"],["HTTP_PROXY","ignored"]]},
                "codex":{"args":"--flag","env":[["B","codex"]]}
            });
            settings["network"] = json!({"proxy_url":"http://localhost:8080","proxy_bypass":"localhost"});
            settings
        }).unwrap();
        assert_eq!(
            launch_args(&settings, AgentKind::Claude),
            ["--model", "two words"]
        );
        assert_eq!(launch_args(&settings, AgentKind::Codex), ["--flag"]);
        assert!(launch_args(&settings, AgentKind::Blank).is_empty());
        let env = launch_env(&settings, AgentKind::Claude);
        assert_eq!(
            env.iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("a"))
                .count(),
            1
        );
        assert!(env.contains(&("a".into(), "last".into())));
        assert!(!env.iter().any(|(k, _)| k == "B"));
        for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Blank] {
            let env = launch_env(&settings, kind);
            for key in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
                assert!(env.contains(&(key.into(), "http://localhost:8080".into())));
            }
            assert!(env.contains(&("NO_PROXY".into(), "localhost".into())));
        }
        let mut spec = PtySpec {
            program: "claude".into(),
            args: vec!["--resume".into(), "ref".into()],
            cwd: PathBuf::new(),
            env: vec![
                ("A".into(), "account".into()),
                ("CLAUDE_CONFIG_DIR".into(), "account-dir".into()),
            ],
            cols: 80,
            rows: 24,
        };
        command_spec(&settings, AgentKind::Claude, &mut spec).unwrap();
        assert_eq!(spec.args, ["--resume", "ref", "--model", "two words"]);
        assert!(spec
            .env
            .contains(&("CLAUDE_CONFIG_DIR".into(), "account-dir".into())));
        assert_eq!(
            spec.env
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("a"))
                .count(),
            1
        );
        assert!(spec.env.contains(&("a".into(), "last".into())));
        let mut settings = settings;
        settings.terminal.shell = ShellChoice::Custom("custom.exe".into());
        command_spec(&settings, AgentKind::Blank, &mut spec).unwrap();
        assert_eq!(spec.program, "custom.exe");
        assert!(launch_env(&Settings::default(), AgentKind::Claude).is_empty());
    }
}
