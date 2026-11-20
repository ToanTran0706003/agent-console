//! Shared launcher and profile metadata checks for live Codex integration tests.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ac_core::team::launch;

/// The tests start here: without `AC_LIVE=1` they say so and pass.
pub fn live() -> bool {
    let on = std::env::var("AC_LIVE").as_deref() == Ok("1");
    if !on {
        println!("skipped: set AC_LIVE=1");
    }
    on
}

/// One live case at a time: three leads at once would cost the machine its memory.
pub static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// What could tie a CLI of this test to the agent or terminal that started the test goes (names only, never values).
/// The login and config folders (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, as the environment has them) stay.
pub fn scrub_env() {
    let names: Vec<String> = std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .collect();
    for name in names {
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("CLAUDE_CODE_")
            || upper.starts_with("ORCA_")
            || matches!(
                upper.as_str(),
                "CLAUDECODE" | "CLAUDE_PID" | "CLAUDE_AGENT_SDK_VERSION"
            )
        {
            std::env::remove_var(&name);
        }
    }
}

// ---- the Codex wrapper ------------------------------------------------------------------------------------------

/// The environment variable that makes the wrapper also trust a project (suspicion (b) only): the project's folder.
pub const TRUST_VAR: &str = "AC_LIVE_TRUST";

/// The `-c` settings, besides the unelevated sandbox, that the wrapper passes so that no start-up modal takes the app's
/// paste for its answer: Codex does not offer to update itself (run B3: the fallback's Enter was "Update now", which ran
/// `npm install -g @openai/codex` on the machine, 0.166.0 -> 0.171.0), and its hooks review panel (0.171.0, run B4: one of
/// the user's plugin hooks is not trusted yet, the panel opens before any state OSC and swallowed the task) stays shut.
pub const QUIET_FLAGS: &[&str] = &[
    "check_for_update_on_startup=false",
    "features.in_app_updates=false",
    "features.hooks=false",
];

pub const MEETING_QUIET_FLAGS: &[&str] = &[
    "check_for_update_on_startup=false",
    "features.in_app_updates=false",
];

#[test]
fn meeting_wrapper_keeps_hooks_available_to_measure() {
    let dir = tempfile::tempdir().unwrap();
    let (_, log) = prove_wrapper(dir.path(), None, MEETING_QUIET_FLAGS).unwrap();
    let arguments = std::fs::read_to_string(log).unwrap();
    assert!(!arguments.contains("features.hooks"));
}

/// A batch file the chat runtime starts in place of `codex` (the test program of the runtime): it appends the arguments
/// it was given to `log`, and runs the real Codex with them and `-c windows.sandbox="unelevated"` after them. `""` is a
/// quote inside a quoted batch argument, so Codex reads the value as the TOML string the app's own `-c` values are.
/// When `AC_LIVE_TRUST` is set it adds one more `-c`, `projects={ "<that folder>" = { trust_level = "trusted" }, "<the
/// working folder>" = ... }`: a command-line override, so that Codex loads the `.codex/config.toml` of a project of the
/// test without any file of the user's being edited.
pub fn codex_wrapper(
    dir: &Path,
    real: &Path,
    log: &Path,
    model: Option<&str>,
    quiet_flags: &[&str],
) -> PathBuf {
    let path = dir.join("codex-unelevated.cmd");
    // M10-T27: a terminal Codex has no way to be given a model by the app, so the wrapper may also pin one (`-c model=...`).
    let (log_model, run_model) = match model {
        Some(m) => (
            format!(" -c model=\"{m}\""),
            format!(" -c \"model=\"\"{m}\"\"\""),
        ),
        None => (String::new(), String::new()),
    };
    // M10-T27: a test must never update the user's CLI or answer a modal of the user's: see QUIET_FLAGS.
    let update: String = quiet_flags
        .iter()
        .map(|flag| format!(" -c {flag}"))
        .collect();
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         set \"CWD=%CD:\\=\\\\%\"\r\n\
         echo %* -c windows.sandbox=\"unelevated\"{update}{log_model} >>\"{log}\"\r\n\
         if defined {TRUST_VAR} (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\"{update}{run_model} -c \"projects={{ \"\"%{TRUST_VAR}%\"\" = {{ trust_level = \"\"trusted\"\" }}, \"\"%CWD%\"\" = {{ trust_level = \"\"trusted\"\" }} }}\"\r\n\
         ) else (\r\n\
         \"{real}\" %* -c \"windows.sandbox=\"\"unelevated\"\"\"{update}{run_model}\r\n\
         )\r\n",
        log = log.display(),
        real = real.display(),
    );
    std::fs::write(&path, script).unwrap();
    path
}

/// A folder as a TOML basic-string key: the backslashes doubled.
pub fn toml_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

/// The arguments a program received, as Node sees them (the real `codex.cmd` is `node codex.js %*`).
fn node_argv_target(dir: &Path, node: &Path, out: &Path) -> PathBuf {
    let path = dir.join("fake-codex.cmd");
    let script = format!(
        "@echo off\r\n\
         \"{node}\" -e \"require('fs').writeFileSync(process.argv[1],JSON.stringify(process.argv.slice(2)))\" \"{out}\" %*\r\n",
        node = node.display(),
        out = out.display(),
    );
    std::fs::write(&path, script).unwrap();
    path
}

/// Runs the wrapper in front of a stand-in for Codex that only reports its arguments, started the way the app starts a
/// CLI (`proc::cmd`: no window, the same argument quoting), with the arguments of a Codex worker, of a Codex lead, and
/// of a Codex lead in a project to trust. `Ok` only when every run ended with `-c windows.sandbox="unelevated"` (and,
/// for the last, the `projects` override) after the arguments it was given, and every other argument arrived unchanged.
/// No Codex process is started.
pub fn prove_wrapper(
    dir: &Path,
    model: Option<&str>,
    quiet_flags: &[&str],
) -> Result<(PathBuf, PathBuf), String> {
    let node = ac_core::proc::resolve_program("node").ok_or("node is not on PATH")?;
    let out = dir.join("argv.json");
    let log = dir.join("proof-args.log");
    let fake = node_argv_target(dir, &node, &out);
    let wrapper = codex_wrapper(dir, &fake, &log, model, quiet_flags);
    let worker: Vec<String> = vec!["app-server".into()];
    let mut lead = worker.clone();
    lead.extend(launch::codex_lead_args(41234));
    let project = dir.join("project");
    for (args, trust) in [(worker, false), (lead.clone(), false), (lead, true)] {
        let _ = std::fs::remove_file(&out);
        let mut command = ac_core::proc::cmd(&wrapper);
        command.args(&args).current_dir(dir);
        if trust {
            command.env(TRUST_VAR, toml_path(&project));
        }
        let ran = command
            .output()
            .map_err(|e| format!("the wrapper did not start: {e}"))?;
        if !ran.status.success() {
            return Err(format!("the wrapper failed: {}", ran.status));
        }
        let seen: Vec<String> = std::fs::read_to_string(&out)
            .map_err(|e| format!("the stand-in wrote nothing: {e}"))
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))?;
        let mut expected = args.clone();
        expected.extend(["-c".into(), r#"windows.sandbox="unelevated""#.into()]);
        for &flag in quiet_flags {
            expected.extend(["-c".into(), flag.into()]);
        }
        if let Some(model) = model {
            expected.extend(["-c".into(), format!(r#"model="{model}""#)]);
        }
        if trust {
            let (project, here) = (toml_path(&project), toml_path(dir));
            expected.extend([
                "-c".into(),
                format!(
                    r#"projects={{ "{project}" = {{ trust_level = "trusted" }}, "{here}" = {{ trust_level = "trusted" }} }}"#
                ),
            ]);
        }
        // the working folder is read back from the system, which may write a folder name in another case
        let lower = |args: &[String]| args.join("\u{1}").to_lowercase();
        if lower(&seen) != lower(&expected) {
            return Err(format!("the arguments changed on the way: {seen:?}"));
        }
    }
    let lines = std::fs::read_to_string(&log).unwrap_or_default();
    if lines.lines().count() != 3 || !lines.lines().all(|l| l.contains("windows.sandbox")) {
        return Err(format!("the wrapper's log is wrong: {lines:?}"));
    }
    Ok((wrapper, log))
}

/// The wrapper in front of the real Codex, or why Codex must not run.
pub fn codex_wrapper_for_live(
    dir: &Path,
    quiet_flags: &[&str],
) -> Result<(PathBuf, PathBuf), String> {
    let real = ac_core::proc::resolve_program("codex").ok_or("codex is not on PATH")?;
    let proof = dir.join("proof");
    std::fs::create_dir_all(&proof).unwrap();
    prove_wrapper(&proof, None, quiet_flags)?;
    let log = dir.join("codex-args.log");
    Ok((codex_wrapper(dir, &real, &log, None, quiet_flags), log))
}

/// When the user's Codex `config.toml` files were last modified, as the file system records it (the files are never opened):
/// `~/.codex` and, when the variable is set, `$CODEX_HOME`. `None`: no such file.
pub fn codex_config_mtimes() -> Vec<(&'static str, Option<String>)> {
    let stamp = |home: Option<PathBuf>| {
        let modified = std::fs::metadata(home?.join("config.toml"))
            .ok()?
            .modified()
            .ok()?;
        Some(
            chrono::DateTime::<chrono::Utc>::from(modified)
                .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
        )
    };
    vec![
        (
            "~/.codex/config.toml",
            stamp(std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".codex"))),
        ),
        (
            "$CODEX_HOME/config.toml",
            stamp(std::env::var_os("CODEX_HOME").map(PathBuf::from)),
        ),
    ]
}
