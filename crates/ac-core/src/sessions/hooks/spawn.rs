use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::agents::{
    claude::ClaudeHandle, codex::CodexHandle, AgentHandle, InboundFn, SpawnOptions,
};
use crate::model::{Account, AgentKind, SessionMode, Settings};
use crate::pty::PtySpec;
use crate::settings_blocks::{
    agents_launch::LaunchExtras,
    terminal::{AvailableShells, ShellChoice},
};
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

fn lookup_shell(
    program: &str,
    find: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    program_files: Option<&Path>,
) -> Option<PathBuf> {
    find(program).or_else(|| {
        (program == "bash.exe")
            .then(|| program_files.map(|base| base.join("Git").join("bin").join(program)))
            .flatten()
            .filter(|path| exists(path))
    })
}

fn available_shells(path: Option<&OsStr>, program_files: Option<&Path>) -> AvailableShells {
    let available = |program| {
        lookup_shell(
            program,
            |name| find_shell(name, path, Path::is_file),
            Path::is_file,
            program_files,
        )
        .is_some()
    };
    AvailableShells {
        windows_powershell: available("powershell.exe"),
        powershell7: available("pwsh.exe"),
        git_bash: available("bash.exe"),
        cmd: available("cmd.exe"),
    }
}

/// Read-only file lookup; never starts a shell or changes the environment.
pub fn terminal_available_shells() -> AvailableShells {
    let path = std::env::var_os("PATH");
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    available_shells(path.as_deref(), program_files.as_deref())
}

pub(crate) fn resolve_shell(
    choice: &ShellChoice,
    find: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    program_files: Option<&Path>,
) -> Result<String> {
    let lookup = |name: &str| lookup_shell(name, &find, &exists, program_files);
    Ok(match choice {
        ShellChoice::Auto => shell(|name| lookup(name).is_some()),
        ShellChoice::WindowsPowerShell | ShellChoice::PowerShell7 | ShellChoice::Cmd => {
            let (name, label) = match choice {
                ShellChoice::WindowsPowerShell => ("powershell.exe", "Windows PowerShell"),
                ShellChoice::PowerShell7 => ("pwsh.exe", "PowerShell 7"),
                _ => ("cmd.exe", "Command Prompt"),
            };
            lookup(name)
                .ok_or_else(|| {
                    CoreError::Invalid(format!("{label} ({name}) was not found on PATH"))
                })?
                .to_string_lossy()
                .into_owned()
        }
        ShellChoice::Custom(path) => path.clone(),
        ShellChoice::GitBash => {
            let path = lookup("bash.exe").ok_or_else(|| {
                CoreError::Invalid(
                    "Git Bash was not found on PATH or in Program Files\\Git\\bin\\bash.exe".into(),
                )
            })?;
            path.to_string_lossy().into_owned()
        }
    })
}

/// The shells a terminal tab can name (M27-T01). The id is what its row keeps (none there: the default shell of Settings ›
/// Terminal), so the database never holds a program path.
pub const TAB_SHELLS: [&str; 5] = ["pwsh", "powershell", "cmd", "git-bash", "wsl"];

fn unknown_tab_shell(id: &str) -> CoreError {
    CoreError::Invalid(format!(
        "unknown shell \"{id}\": a terminal tab runs one of {}",
        TAB_SHELLS.join(", ")
    ))
}

/// Refuses an id that is not one of `TAB_SHELLS`.
pub(crate) fn known_tab_shell(id: &str) -> Result<()> {
    if TAB_SHELLS.contains(&id) {
        Ok(())
    } else {
        Err(unknown_tab_shell(id))
    }
}

/// The program of the tab shell `id` as `find` finds it: an unknown id, or a shell that is not there, is refused with a
/// message that names it.
fn resolve_tab_shell(
    id: &str,
    find: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    program_files: Option<&Path>,
) -> Result<String> {
    let choice = match id {
        "pwsh" => ShellChoice::PowerShell7,
        "powershell" => ShellChoice::WindowsPowerShell,
        "cmd" => ShellChoice::Cmd,
        "git-bash" => ShellChoice::GitBash,
        "wsl" => {
            return lookup_shell("wsl.exe", &find, &exists, program_files)
                .map(|path| path.to_string_lossy().into_owned())
                .ok_or_else(|| CoreError::Invalid("WSL (wsl.exe) was not found on PATH".into()));
        }
        other => return Err(unknown_tab_shell(other)),
    };
    resolve_shell(&choice, find, exists, program_files)
}

/// The tab shell `id` as this computer has it (PATH, and Git's folder in Program Files for Git Bash).
pub(crate) fn installed_tab_shell(id: &str) -> Result<String> {
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let path = std::env::var_os("PATH");
    resolve_tab_shell(
        id,
        |program| find_shell(program, path.as_deref(), Path::is_file),
        Path::is_file,
        program_files.as_deref(),
    )
}

/// The PTY of a shell on this computer: a terminal tab's (M27-T01), with the tab's own shell when it names one, or a chat
/// session's (`None`: `command_spec` of a blank terminal, the shell of Settings › Terminal). Its environment is the launch
/// settings', then `shell_env` (S-AC-2: the `claude` / `codex` wrappers first on PATH, and the account choice).
pub(crate) fn tab_command_spec(
    settings: &Settings,
    shell: Option<&str>,
    shell_env: Vec<(String, String)>,
    spec: &mut PtySpec,
) -> Result<()> {
    match shell {
        None => command_spec(settings, AgentKind::Blank, spec)?,
        Some(id) => {
            spec.program = installed_tab_shell(id)?;
            merge_env(&mut spec.env, launch_env(settings, AgentKind::Blank));
        }
    }
    merge_env(&mut spec.env, shell_env);
    Ok(())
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

pub(crate) fn launch_args(settings: &Settings, agent: AgentKind, mode: SessionMode) -> Vec<String> {
    if mode != SessionMode::Terminal {
        return Vec::new();
    }
    extras(settings, agent)
        .map(|e| split_windows_args(&e.args))
        .unwrap_or_default()
}

/// `extras` over `env`: a name already there (in any letter case, as Windows has it) takes the new value.
pub(crate) fn merge_env(
    env: &mut Vec<(String, String)>,
    extras: impl IntoIterator<Item = (String, String)>,
) {
    for (key, value) in extras {
        env.retain(|(name, _)| !name.eq_ignore_ascii_case(&key));
        env.push((key, value));
    }
}

/// A team lead's environment (the token a Codex lead reads) joins the child's own environment and goes nowhere else:
/// not this process' environment, not the command line.
pub(crate) fn with_team_env(
    mut opts: SpawnOptions,
    team_env: Vec<(String, String)>,
) -> SpawnOptions {
    merge_env(&mut opts.env, team_env);
    opts
}

/// Inherited process env < agent extras < configured proxy env. `accounts::agent_env` puts the account's login folder
/// after all of these (S-AC-2).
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
        let bypass = bypass
            .split([';', ',', '\r', '\n'])
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        if !bypass.is_empty() {
            merge_env(&mut env, [("NO_PROXY".into(), bypass)]);
        }
    }
    env
}

/// A PTY on System default (a shell, or an agent started without an account).
pub(crate) fn command_spec(
    settings: &Settings,
    agent: AgentKind,
    spec: &mut PtySpec,
) -> Result<()> {
    worker_command_spec(settings, agent, None, spec, false)
}

/// The program of a blank terminal, the launch arguments, and the environment of `accounts::agent_env`: the launch
/// settings, then the account's login folder last (S-AC-2).
pub(crate) fn worker_command_spec(
    settings: &Settings,
    agent: AgentKind,
    account: Option<&Account>,
    spec: &mut PtySpec,
    worker: bool,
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
    if !worker {
        spec.args
            .extend(launch_args(settings, agent, SessionMode::Terminal));
    }
    merge_env(
        &mut spec.env,
        crate::accounts::agent_env(settings, agent, account)?,
    );
    Ok(())
}

/// Chat protocol arguments are controlled by the adapters, never by terminal launch settings.
/// `team_args` are the endpoint arguments of a team lead (empty for every other session, whose command line is then
/// exactly what it was before teams); `team_worker` keeps a team worker from ever being put in bypass.
pub(crate) fn chat_agent(
    settings: &Settings,
    agent: AgentKind,
    opts: SpawnOptions,
    on_inbound: InboundFn,
    team_args: Vec<String>,
    team_worker: bool,
) -> Result<Box<dyn AgentHandle>> {
    let mut args = launch_args(settings, agent, SessionMode::Chat);
    args.extend(team_args);
    match agent {
        AgentKind::Claude => Ok(Box::new(ClaudeHandle::spawn_with_args(
            opts,
            on_inbound,
            args,
            team_worker,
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

    // S-TEAM-6
    #[test]
    fn worker_terminal_ignores_extra_args() {
        let mut settings = Settings::default();
        settings.agents_launch.claude.args = "--dangerously-skip-permissions".into();
        settings.agents_launch.codex.args = "--dangerously-bypass-approvals-and-sandbox".into();
        settings.agents_launch.claude.env = vec![("KEPT".into(), "claude".into())];
        settings.agents_launch.codex.env = vec![("KEPT".into(), "codex".into())];
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            let mut spec = PtySpec {
                program: "agent".into(),
                args: vec!["controlled".into()],
                cwd: PathBuf::new(),
                env: vec![],
                env_remove: Vec::new(),
                cols: 80,
                rows: 24,
            };
            worker_command_spec(&settings, agent, None, &mut spec, true).unwrap();
            assert_eq!(spec.env.len(), 1);
            assert_eq!(spec.env[0].0, "KEPT");
            assert_eq!(
                spec.args,
                ["controlled"],
                "worker must ignore launch extras"
            );
        }
    }

    // S-SE-3
    #[test]
    fn user_args_apply_only_to_terminal_launches() {
        let mut settings = Settings::default();
        settings.agents_launch.claude.args = "--output-format text".into();
        settings.agents_launch.codex.args = "--user-flag".into();
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            assert!(!launch_args(&settings, agent, SessionMode::Terminal).is_empty());
            assert!(launch_args(&settings, agent, SessionMode::Chat).is_empty());
        }
        settings.agents_launch.claude.env = vec![("CHAT_ENV".into(), "kept".into())];
        assert!(
            launch_env(&settings, AgentKind::Claude).contains(&("CHAT_ENV".into(), "kept".into()))
        );
    }

    // S-SE-3
    #[test]
    fn proxy_bypass_normalizes_delimiters() {
        let mut settings = Settings::default();
        settings.network.proxy_bypass = Some("a; b\nc,,\r\n d ".into());
        assert_eq!(
            launch_env(&settings, AgentKind::Claude),
            [("NO_PROXY".into(), "a,b,c,d".into())]
        );
        for bypass in ["", "; ,\r\n "] {
            settings.network.proxy_bypass = Some(bypass.into());
            assert!(launch_env(&settings, AgentKind::Claude).is_empty());
        }
    }

    // S-SE-3
    #[test]
    fn shell_probe_matches_resolution_for_all_installations() {
        for mask in 0..32 {
            let temp = tempfile::tempdir().unwrap();
            let bin = temp.path().join("bin");
            let wsl = temp.path().join("System32");
            let program_files = temp.path().join("Program Files");
            let git = program_files.join("Git").join("bin");
            for dir in [&bin, &wsl, &git] {
                std::fs::create_dir_all(dir).unwrap();
            }
            std::fs::write(wsl.join("bash.exe"), []).unwrap();
            let names = ["powershell.exe", "pwsh.exe", "bash.exe", "cmd.exe"];
            for (bit, name) in names.iter().enumerate() {
                if mask & (1 << bit) != 0 {
                    std::fs::write(bin.join(name), []).unwrap();
                }
            }
            if mask & 16 != 0 {
                std::fs::write(git.join("bash.exe"), []).unwrap();
            }
            let path = std::env::join_paths([&wsl, &bin]).unwrap();
            let available = available_shells(Some(&path), Some(&program_files));
            let flags = [
                available.windows_powershell,
                available.powershell7,
                available.git_bash,
                available.cmd,
            ];
            for (bit, choice) in [
                ShellChoice::WindowsPowerShell,
                ShellChoice::PowerShell7,
                ShellChoice::GitBash,
                ShellChoice::Cmd,
            ]
            .iter()
            .enumerate()
            {
                let expected = mask & (1 << bit) != 0 || (bit == 2 && mask & 16 != 0);
                assert_eq!(flags[bit], expected, "mask {mask}, {choice:?}");
                let resolved = resolve_shell(
                    choice,
                    |name| find_shell(name, Some(&path), Path::is_file),
                    Path::is_file,
                    Some(&program_files),
                );
                assert_eq!(resolved.is_ok(), expected, "mask {mask}, {choice:?}");
                if expected {
                    let expected_path = if bit == 2 && mask & 4 == 0 {
                        git.join(names[bit])
                    } else {
                        bin.join(names[bit])
                    };
                    assert_eq!(resolved.unwrap(), expected_path.to_string_lossy());
                }
            }
            let auto = resolve_shell(
                &ShellChoice::Auto,
                |name| find_shell(name, Some(&path), Path::is_file),
                Path::is_file,
                Some(&program_files),
            )
            .unwrap();
            assert_eq!(
                auto,
                if mask & 2 != 0 {
                    "pwsh.exe"
                } else {
                    "powershell.exe"
                }
            );
        }
        let missing = available_shells(None, None);
        assert!(
            !missing.windows_powershell
                && !missing.powershell7
                && !missing.git_bash
                && !missing.cmd
        );
    }

    // S-SE-3
    #[test]
    fn missing_powershell7_has_clear_error() {
        let error = resolve_shell(&ShellChoice::PowerShell7, |_| None, |_| false, None)
            .expect_err("missing pwsh must fail before spawning");
        assert!(matches!(error, CoreError::Invalid(ref message)
            if message.contains("PowerShell 7") && message.contains("pwsh.exe")));
    }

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

    // S-SH-4 (M27-T01): a terminal tab names one of a few shells; an unknown one, or one that is not installed, is refused
    // with a message that names it
    #[test]
    fn a_tab_shell_is_known_and_installed() {
        let found = |name: &str| Some(PathBuf::from(name));
        let missing = |_: &str| None;
        let absent = |_: &Path| false;
        for (id, program) in [
            ("pwsh", "pwsh.exe"),
            ("powershell", "powershell.exe"),
            ("cmd", "cmd.exe"),
            ("git-bash", "bash.exe"),
            ("wsl", "wsl.exe"),
        ] {
            assert!(known_tab_shell(id).is_ok(), "{id}");
            assert_eq!(resolve_tab_shell(id, found, absent, None).unwrap(), program);
            let refused = resolve_tab_shell(id, missing, absent, None).unwrap_err();
            assert!(
                matches!(&refused, CoreError::Invalid(message) if message.contains(program)),
                "{id}: {refused}"
            );
        }
        for unknown in ["fish", "", "C:\\Windows\\System32\\cmd.exe", "PWSH"] {
            assert!(known_tab_shell(unknown).is_err(), "{unknown:?}");
            let refused = resolve_tab_shell(unknown, found, absent, None).unwrap_err();
            assert!(
                matches!(&refused, CoreError::Invalid(message) if message.contains("unknown shell")),
                "{refused}"
            );
        }
        // the tab's own shell replaces the default one; the rest of the spec is a blank terminal's
        let mut settings = Settings::default();
        settings.terminal.shell = ShellChoice::Custom("default.exe".into());
        settings.network.proxy_url = Some("http://proxy:8080".into());
        let spec = || PtySpec {
            program: String::new(),
            args: vec![],
            cwd: PathBuf::from("C:/work"),
            env: vec![],
            env_remove: Vec::new(),
            cols: 80,
            rows: 24,
        };
        let mut default = spec();
        tab_command_spec(&settings, None, vec![], &mut default).unwrap();
        assert_eq!(default.program, "default.exe");
        assert!(default
            .env
            .contains(&("HTTPS_PROXY".into(), "http://proxy:8080".into())));
        let mut unknown = spec();
        assert!(tab_command_spec(&settings, Some("fish"), vec![], &mut unknown).is_err());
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
            launch_args(&settings, AgentKind::Claude, SessionMode::Terminal),
            ["--model", "two words"]
        );
        assert_eq!(
            launch_args(&settings, AgentKind::Codex, SessionMode::Terminal),
            ["--flag"]
        );
        assert!(launch_args(&settings, AgentKind::Blank, SessionMode::Terminal).is_empty());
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
            env_remove: Vec::new(),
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

    // S-TEAM-6
    #[test]
    fn a_team_leads_token_joins_only_the_childs_own_environment() {
        let opts = || SpawnOptions {
            session_id: "lead".into(),
            cwd: PathBuf::from("C:/work"),
            resume_ref: Some("ref".into()),
            model: None,
            effort: None,
            fast: None,
            program: Some(PathBuf::from("codex.exe")),
            env: vec![
                ("HTTP_PROXY".into(), "http://proxy:8080".into()),
                // the same variable in another case (Windows names are not case-sensitive): the lead's value wins
                ("ac_team_token".into(), "left-over".into()),
            ],
            env_remove: Vec::new(),
            permission_mode: crate::model::PermissionMode::Ask,
        };
        let env = crate::team::launch::codex_lead_env("lead-token");
        let merged = with_team_env(opts(), env);
        assert_eq!(
            merged.env,
            [
                ("HTTP_PROXY".to_owned(), "http://proxy:8080".to_owned()),
                ("AC_TEAM_TOKEN".to_owned(), "lead-token".to_owned()),
            ]
        );
        // nothing else of the launch changes
        assert_eq!(merged.session_id, "lead");
        assert_eq!(merged.cwd, PathBuf::from("C:/work"));
        assert_eq!(merged.program, Some(PathBuf::from("codex.exe")));
        assert_eq!(merged.resume_ref.as_deref(), Some("ref"));
        // the command line the lead gets names the endpoint, never the token, and this process never holds it
        let args = crate::team::launch::codex_lead_args(4321);
        assert!(
            !args.iter().any(|arg| arg.contains("lead-token")),
            "{args:?}"
        );
        assert!(std::env::var_os("AC_TEAM_TOKEN").is_none());
        // a session that is not a team lead adds nothing
        assert_eq!(with_team_env(opts(), Vec::new()).env, opts().env);
    }
}
