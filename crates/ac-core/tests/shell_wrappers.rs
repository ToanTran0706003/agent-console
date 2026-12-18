//! S-AC-2 (M30-T03b): `claude` / `codex` typed in a Termplex terminal follow the account chosen in Termplex. The wrappers
//! Termplex writes under its data folder read the pointer file at each run. Every folder here is a temp folder the test
//! made; the CLI is the fake agent (or a tiny batch file the test writes), never a real one.
#![cfg(windows)]

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ac_core::{
    events::RecordingSink,
    model::*,
    settings_blocks::terminal::ShellChoice,
    shell_wrappers,
    testing::{temp_dir, TestDir},
    Core,
};
use serde_json::Value;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-agent");

/// A data folder with the wrappers installed, and two account folders of each provider under `<data>/accounts`.
struct Wrappers {
    data: TestDir,
    root: PathBuf,
}

impl Wrappers {
    fn new() -> Wrappers {
        let data = temp_dir();
        let root = shell_wrappers::shell_root(data.path());
        shell_wrappers::install(&root).unwrap();
        for name in ["claude-a", "claude-b", "codex-a", "codex-b"] {
            std::fs::create_dir_all(data.path().join("accounts").join(name)).unwrap();
        }
        Wrappers { data, root }
    }

    fn folder(&self, name: &str) -> String {
        self.data
            .path()
            .join("accounts")
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    /// An account row on `<data>/accounts/<name>`, as the pointer sees it.
    fn account(&self, provider: Provider, name: &str) -> Account {
        account_on(provider, &self.folder(name))
    }

    fn select(&self, provider: Provider, account: Option<&Account>) {
        shell_wrappers::publish_pointer(&self.root, provider, account).unwrap();
    }

    fn env_json(&self) -> PathBuf {
        self.data.path().join("env.json")
    }

    /// The environment a Termplex terminal started on `start` (the folder of the choice then, or None) has for `provider`.
    fn shell(&self, provider: Provider, start: Option<&str>) -> Vec<(String, String)> {
        let up = upper(provider);
        let mut env = vec![
            ("TERMPLEX_SHELL".into(), path(&self.root)),
            (
                "TERMPLEX_ACCOUNTS".into(),
                path(&self.data.path().join("accounts")),
            ),
            (format!("TERMPLEX_{up}_EXE"), FAKE.into()),
            (format!("TERMPLEX_{up}_SYSTEM"), String::new()),
            (
                format!("TERMPLEX_{up}_INJECTED"),
                start.unwrap_or("").into(),
            ),
            ("AC_FAKE_ENV_JSON".into(), path(&self.env_json())),
        ];
        if let Some(start) = start {
            env.push((variable(provider).into(), start.into()));
        }
        env
    }

    /// Runs `bin/<cli>.cmd <args>` through `cmd.exe /D /S /C` with `env` and nothing else of the kind this test sets: the
    /// exit code, what it printed on stderr, and the fake agent's report (None: no CLI started).
    fn run(&self, provider: Provider, env: &[(String, String)], args: &str) -> Run {
        let _ = std::fs::remove_file(self.env_json());
        let wrapper = self.root.join("bin").join(format!("{}.cmd", cli(provider)));
        let mut command = ac_core::proc::cmd(cmd_exe());
        clean(&mut command);
        command.envs(env.iter().map(|(name, value)| (name, value)));
        command.raw_arg(format!("/D /S /C \"\"{}\" {args}\"", wrapper.display()));
        finish(command, &self.env_json())
    }
}

struct Run {
    code: Option<i32>,
    stderr: String,
    launch: Option<Value>,
}

fn finish(mut command: std::process::Command, env_json: &Path) -> Run {
    let output = command.output().unwrap();
    Run {
        code: output.status.code(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        launch: std::fs::read_to_string(env_json)
            .ok()
            .map(|text| serde_json::from_str(&text).unwrap()),
    }
}

/// Leaves out every variable of the kind the tests set, so the test process' own (a developer's CLAUDE_CONFIG_DIR, a
/// Termplex terminal the tests run in) changes nothing.
fn clean(command: &mut std::process::Command) {
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("TERMPLEX_")
            || name.starts_with("AC_FAKE_")
            || name == "CLAUDE_CONFIG_DIR"
            || name == "CODEX_HOME"
        {
            command.env_remove(&name);
        }
    }
}

fn cmd_exe() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join("cmd.exe")
}

fn path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn account_on(provider: Provider, folder: &str) -> Account {
    Account {
        id: format!("id-{}", folder.len()),
        provider,
        label: "someone@example.test".into(),
        config_dir: Some(folder.into()),
        is_default: true,
        organization: None,
        last_authenticated_at: None,
        source: None,
        external_id: None,
    }
}

fn cli(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

fn upper(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "CLAUDE",
        Provider::Codex => "CODEX",
    }
}

fn variable(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "CLAUDE_CONFIG_DIR",
        Provider::Codex => "CODEX_HOME",
    }
}

/// The login folder the fake agent was started on (None: none, or no agent started).
fn folder_of(run: &Run, provider: Provider) -> Option<String> {
    run.launch
        .as_ref()
        .and_then(|launch| launch[cli(provider)].as_str().map(str::to_owned))
}

const PROVIDERS: [Provider; 2] = [Provider::Claude, Provider::Codex];

// S-AC-2: a terminal started on A follows the choice to B at its next run, in the same shell.
#[test]
fn wrapper_reads_the_pointer_at_each_run() {
    let w = Wrappers::new();
    for provider in PROVIDERS {
        let (a, b) = (
            w.account(provider, &format!("{}-a", cli(provider))),
            w.account(provider, &format!("{}-b", cli(provider))),
        );
        let start = a.config_dir.clone();
        let env = w.shell(provider, start.as_deref());
        w.select(provider, Some(&a));
        let first = w.run(provider, &env, "");
        assert_eq!(
            folder_of(&first, provider),
            a.config_dir,
            "{provider:?} on A: {}",
            first.stderr
        );
        w.select(provider, Some(&b));
        let second = w.run(provider, &env, "");
        assert_eq!(
            folder_of(&second, provider),
            b.config_dir,
            "{provider:?} after the switch to B: {}",
            second.stderr
        );
    }
}

// S-AC-2: a login folder the user set in the shell wins over the choice, as in the reference app.
#[test]
fn wrapper_keeps_a_folder_the_user_set() {
    let w = Wrappers::new();
    let mine = w.data.path().join("mine");
    std::fs::create_dir_all(&mine).unwrap();
    for provider in PROVIDERS {
        let a = w.account(provider, &format!("{}-a", cli(provider)));
        let b = w.account(provider, &format!("{}-b", cli(provider)));
        let mut env = w.shell(provider, a.config_dir.as_deref());
        env.retain(|(name, _)| name != variable(provider));
        env.push((variable(provider).into(), path(&mine)));
        w.select(provider, Some(&b));
        let run = w.run(provider, &env, "");
        assert_eq!(
            folder_of(&run, provider),
            Some(path(&mine)),
            "{provider:?}: {}",
            run.stderr
        );
    }
}

// S-AC-2: System default runs on Termplex's own folder when it named one, and otherwise with no folder at all, so the CLI
// uses its own default (never a folder Termplex spelled for it).
#[test]
fn wrapper_restores_system_default() {
    let w = Wrappers::new();
    let system = w.data.path().join("system");
    std::fs::create_dir_all(&system).unwrap();
    for provider in PROVIDERS {
        let a = w.account(provider, &format!("{}-a", cli(provider)));
        let env = w.shell(provider, a.config_dir.as_deref());
        w.select(provider, None);
        let unset = w.run(provider, &env, "");
        assert!(unset.launch.is_some(), "{provider:?}: {}", unset.stderr);
        assert_eq!(folder_of(&unset, provider), None, "{provider:?}");
        let mut named = env.clone();
        named.retain(|(name, _)| name != &format!("TERMPLEX_{}_SYSTEM", upper(provider)));
        named.push((
            format!("TERMPLEX_{}_SYSTEM", upper(provider)),
            path(&system),
        ));
        let run = w.run(provider, &named, "");
        assert_eq!(
            folder_of(&run, provider),
            Some(path(&system)),
            "{provider:?}: {}",
            run.stderr
        );
    }
}

// S-AC-2: a pointer that is not a folder name, an account outside `<data>/accounts`, or no pointer at all starts no CLI:
// exit code 1 and one line saying why. Nothing in the pointer is run as a command.
#[test]
fn wrapper_refuses_a_bad_pointer() {
    let w = Wrappers::new();
    let marker = w.data.path().join("pwned");
    let elsewhere = w.data.path().join("elsewhere").join("claude-x");
    std::fs::create_dir_all(&elsewhere).unwrap();
    for provider in PROVIDERS {
        let a = w.account(provider, &format!("{}-a", cli(provider)));
        let env = w.shell(provider, a.config_dir.as_deref());
        let pointer = w.root.join(format!("current-{}", cli(provider)));
        let bad: Vec<Vec<u8>> = vec![
            br"..\elsewhere".to_vec(),
            b"claude-a b".to_vec(),
            format!("{}-a&echo x>\"{}\"", cli(provider), marker.display()).into_bytes(),
            format!("{}-a\"&echo x>\"{}\"", cli(provider), marker.display()).into_bytes(),
            format!(";&echo x>\"{}\"", marker.display()).into_bytes(),
            "claude-\u{e9}".as_bytes().to_vec(),
            b"C:\\Windows".to_vec(),
        ];
        for contents in &bad {
            std::fs::write(&pointer, contents).unwrap();
            let run = w.run(provider, &env, "");
            let shown = String::from_utf8_lossy(contents);
            assert_eq!(run.code, Some(1), "{provider:?} {shown}: {}", run.stderr);
            assert!(run.launch.is_none(), "{provider:?} {shown}: a CLI started");
            assert_eq!(
                run.stderr.trim().lines().count(),
                1,
                "{provider:?} {shown}: {}",
                run.stderr
            );
            assert!(!marker.exists(), "{provider:?} {shown}: the pointer ran");
        }
        // an account whose folder Termplex did not make: its folder cannot be named in `<data>/accounts`
        w.select(provider, Some(&account_on(provider, &path(&elsewhere))));
        let outside = w.run(provider, &env, "");
        assert_eq!(outside.code, Some(1), "{provider:?}: {}", outside.stderr);
        assert!(
            outside.launch.is_none(),
            "{provider:?} outside: a CLI started"
        );
        std::fs::remove_file(&pointer).unwrap();
        let missing = w.run(provider, &env, "");
        assert_eq!(missing.code, Some(1), "{provider:?}: {}", missing.stderr);
        assert!(
            missing.launch.is_none(),
            "{provider:?} no pointer: a CLI started"
        );
    }
}

// Spaces, quotes, `!` and `%` reach the CLI unchanged, and its exit code comes back; a batch-file CLI (an npm shim) too,
// and the shell's own variables are as before the run.
#[test]
fn wrapper_passes_every_argument_and_the_exit_code() {
    let w = Wrappers::new();
    let a = w.account(Provider::Claude, "claude-a");
    w.select(Provider::Claude, Some(&a));
    let mut env = w.shell(Provider::Claude, a.config_dir.as_deref());
    let args_log = w.data.path().join("args.json");
    env.push(("AC_FAKE_ARGS_LOG".into(), path(&args_log)));
    // no fixture: the fake agent reports, then ends with 1
    let run = w.run(
        Provider::Claude,
        &env,
        r#"-p "hello world" "say \"hi\"" x!y 100% --flag="#,
    );
    assert_eq!(run.code, Some(1), "{}", run.stderr);
    let args: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(&args_log).unwrap()).unwrap();
    assert_eq!(
        args,
        ["-p", "hello world", "say \"hi\"", "x!y", "100%", "--flag="]
    );
    // a batch file as the CLI: its exit code, and the variables of the shell that ran it are kept
    let shim = w.data.path().join("shim dir").join("claude.cmd");
    std::fs::create_dir_all(shim.parent().unwrap()).unwrap();
    std::fs::write(
        &shim,
        "@echo off\r\nset CLAUDE_CONFIG_DIR> \"%~dp0seen.txt\"\r\nexit /b 7\r\n",
    )
    .unwrap();
    env.retain(|(name, _)| name != "TERMPLEX_CLAUDE_EXE");
    env.push(("TERMPLEX_CLAUDE_EXE".into(), path(&shim)));
    let b = w.account(Provider::Claude, "claude-b");
    w.select(Provider::Claude, Some(&b));
    let after = w.data.path().join("after.txt");
    let wrapper = w.root.join("bin").join("claude.cmd");
    let mut command = ac_core::proc::cmd(cmd_exe());
    clean(&mut command);
    command.envs(env.iter().map(|(name, value)| (name, value)));
    // read after the run (`/V:ON`, `!…!`), not when the line is parsed
    command.raw_arg(format!(
        "/V:ON /D /S /C \"call \"{}\" & echo !errorlevel! !CLAUDE_CONFIG_DIR! > \"{}\"\"",
        wrapper.display(),
        after.display()
    ));
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let seen = std::fs::read_to_string(shim.with_file_name("seen.txt")).unwrap();
    assert_eq!(
        seen.trim(),
        format!("CLAUDE_CONFIG_DIR={}", b.config_dir.as_deref().unwrap())
    );
    assert_eq!(
        std::fs::read_to_string(&after).unwrap().trim(),
        format!("7 {}", a.config_dir.as_deref().unwrap()),
        "the exit code, and the shell's folder as it was"
    );
}

// With no CLI found when the terminal started, the wrapper says so and ends as cmd does for a missing command.
#[test]
fn wrapper_says_when_the_cli_is_not_installed() {
    let w = Wrappers::new();
    for provider in PROVIDERS {
        let mut env = w.shell(provider, None);
        env.retain(|(name, _)| name != &format!("TERMPLEX_{}_EXE", upper(provider)));
        w.select(provider, None);
        let run = w.run(provider, &env, "");
        assert_eq!(run.code, Some(9009), "{provider:?}: {}", run.stderr);
        assert_eq!(run.stderr.trim().lines().count(), 1, "{}", run.stderr);
        assert!(run.launch.is_none());
    }
}

/// Git Bash's `bash.exe`: on PATH (never WSL's launcher in System32), else where Git for Windows installs it.
fn git_bash() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| {
            !dir.components()
                .any(|part| part.as_os_str().eq_ignore_ascii_case("System32"))
        })
        .map(|dir| dir.join("bash.exe"))
        .find(|candidate| candidate.is_file())
        .or_else(|| {
            std::env::var_os("ProgramFiles")
                .map(|base| PathBuf::from(base).join("Git").join("bin").join("bash.exe"))
                .filter(|candidate| candidate.is_file())
        })
}

// S-AC-2: the sh wrapper Git Bash runs reads the pointer at each run as the batch one does.
#[test]
fn wrapper_sh_reads_the_pointer_at_each_run() {
    let Some(bash) = git_bash() else {
        eprintln!("skipped: Git Bash (bash.exe) is not installed");
        return;
    };
    let w = Wrappers::new();
    for provider in PROVIDERS {
        let a = w.account(provider, &format!("{}-a", cli(provider)));
        let b = w.account(provider, &format!("{}-b", cli(provider)));
        let env = w.shell(provider, a.config_dir.as_deref());
        let run = |label: &str| {
            let _ = std::fs::remove_file(w.env_json());
            let mut command = ac_core::proc::cmd(&bash);
            clean(&mut command);
            command
                .envs(env.iter().map(|(name, value)| (name, value)))
                .args(["--noprofile", "--norc", "-c", "\"$0\" \"$@\""])
                .arg(w.root.join("bin").join(cli(provider)))
                .arg(label);
            finish(command, &w.env_json())
        };
        w.select(provider, Some(&a));
        let first = run("first");
        assert_eq!(
            folder_of(&first, provider),
            a.config_dir,
            "{provider:?}: {}",
            first.stderr
        );
        w.select(provider, Some(&b));
        let second = run("second");
        assert_eq!(
            folder_of(&second, provider),
            b.config_dir,
            "{provider:?}: {}",
            second.stderr
        );
        std::fs::write(w.root.join(format!("current-{}", cli(provider))), "a b").unwrap();
        let bad = run("bad");
        assert_eq!(bad.code, Some(1), "{provider:?}: {}", bad.stderr);
        assert!(bad.launch.is_none());
    }
}

fn wait_for_file(file: &Path, what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text;
        }
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

// S-AC-2: a Blank terminal session's shell gets the shell environment: the wrappers first on PATH, and the choice's
// folder.
#[test]
fn a_blank_terminal_session_gets_the_shell_env() {
    let data = temp_dir();
    let work = temp_dir();
    let core = Core::open(data.path(), RecordingSink::new()).unwrap();
    let mut terminal = core.settings.get().unwrap().terminal;
    terminal.shell = ShellChoice::Cmd;
    core.settings
        .set(SettingsPatch {
            terminal: Some(terminal),
            ..Default::default()
        })
        .unwrap();
    let folder = data.path().join("accounts").join("claude-a");
    std::fs::create_dir_all(&folder).unwrap();
    // signed in: a selection needs the login file there (S-AC-17), which nothing reads
    std::fs::write(folder.join(".credentials.json"), "").unwrap();
    let account = core
        .accounts
        .add(Provider::Claude, "a@example.test", Some(&path(&folder)))
        .unwrap();
    core.select_account(Provider::Claude, Some(&account.id))
        .unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: path(work.path()),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Blank,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !core.pty.is_alive(&session.id) {
        assert!(
            Instant::now() < deadline,
            "the session's shell never started"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = work.path().join("env.txt");
    core.pty
        .write(
            &session.id,
            &format!(
                "(set TERMPLEX_ & set CLAUDE_CONFIG_DIR & set PATH) > \"{0}.partial\" 2>&1 & move /y \"{0}.partial\" \"{0}\" >nul\r",
                out.display()
            ),
        )
        .unwrap();
    let text = wait_for_file(&out, "the shell's environment");
    core.pty.kill_all_and_wait();
    let value = |name: &str| {
        text.lines()
            .find_map(|line| {
                line.split_once('=')
                    .filter(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map(|(_, value)| value.to_owned())
            })
            .unwrap_or_else(|| panic!("{name} is not in the shell's environment:\n{text}"))
    };
    let root = shell_wrappers::shell_root(data.path());
    assert_eq!(value("TERMPLEX_SHELL"), path(&root));
    assert_eq!(
        value("TERMPLEX_ACCOUNTS"),
        path(&data.path().join("accounts"))
    );
    assert_eq!(value("CLAUDE_CONFIG_DIR"), path(&folder));
    assert_eq!(value("TERMPLEX_CLAUDE_INJECTED"), path(&folder));
    let first = value("PATH").split(';').next().unwrap().to_owned();
    assert_eq!(first, path(&root.join("bin")), "the wrappers come first");
    assert!(root.join("bin").join("claude.cmd").is_file());
    assert_eq!(
        std::fs::read_to_string(root.join("current-claude")).unwrap(),
        "claude-a"
    );
}

/// The Claude auth variables the fake agent says it was started with (names only).
fn auth_vars(run: &Run) -> Vec<String> {
    run.launch.as_ref().map_or_else(Vec::new, |launch| {
        launch["auth_vars"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    })
}

// S-AC-17: `claude` typed while a managed Claude account is selected runs without the four Claude auth variables, for that
// one run: the shell still has them afterwards. System default keeps them (the user's own set-up), and so does `codex`.
// The values are dummies and are never printed; only names are compared.
#[test]
fn wrapper_drops_the_api_key_for_a_managed_account() {
    const AUTH: [&str; 4] = [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "AWS_BEARER_TOKEN_BEDROCK",
    ];
    let w = Wrappers::new();
    let with_keys = |provider: Provider, start: Option<&str>| {
        let mut env = w.shell(provider, start);
        env.extend(AUTH.iter().map(|name| (name.to_string(), "x".to_owned())));
        env
    };
    let all: Vec<String> = AUTH.iter().map(|name| name.to_string()).collect();
    let a = w.account(Provider::Claude, "claude-a");
    let env = with_keys(Provider::Claude, a.config_dir.as_deref());
    w.select(Provider::Claude, Some(&a));
    // after the wrapper, in the same cmd: are the variables still the shell's?
    let managed = w.run(
        Provider::Claude,
        &env,
        "& if defined ANTHROPIC_API_KEY if defined AWS_BEARER_TOKEN_BEDROCK echo still-set 1>&2",
    );
    assert_eq!(folder_of(&managed, Provider::Claude), a.config_dir);
    assert_eq!(auth_vars(&managed), Vec::<String>::new(), "managed claude");
    assert!(
        managed.stderr.contains("still-set"),
        "the shell lost its variables: {}",
        managed.stderr
    );
    w.select(Provider::Claude, None);
    let system = w.run(Provider::Claude, &env, "");
    assert!(system.launch.is_some(), "{}", system.stderr);
    assert_eq!(auth_vars(&system), all, "System default");
    let codex = w.account(Provider::Codex, "codex-a");
    w.select(Provider::Codex, Some(&codex));
    let run = w.run(
        Provider::Codex,
        &with_keys(Provider::Codex, codex.config_dir.as_deref()),
        "",
    );
    assert_eq!(auth_vars(&run), all, "codex");
    // the sh wrapper (Git Bash), when it is installed
    let Some(bash) = git_bash() else {
        eprintln!("sh part skipped: Git Bash (bash.exe) is not installed");
        return;
    };
    for (account, want) in [(Some(&a), Vec::new()), (None, all.clone())] {
        w.select(Provider::Claude, account);
        let _ = std::fs::remove_file(w.env_json());
        let mut command = ac_core::proc::cmd(&bash);
        clean(&mut command);
        command
            .envs(env.iter().map(|(name, value)| (name, value)))
            .args(["--noprofile", "--norc", "-c", "\"$0\" \"$@\""])
            .arg(w.root.join("bin").join("claude"));
        let run = finish(command, &w.env_json());
        assert!(run.launch.is_some(), "sh: {}", run.stderr);
        assert_eq!(auth_vars(&run), want, "sh on {:?}", account.map(|a| &a.id));
    }
}
