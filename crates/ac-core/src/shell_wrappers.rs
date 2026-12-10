//! S-AC-2 (M30-T03b): `claude` / `codex` typed in a Termplex terminal (a terminal tab, a Blank terminal session, a chat
//! session's shell) run on the account chosen in Termplex, read again at each run.
//!
//! Under `<data_dir>/shell` Termplex keeps:
//!  - `current-claude` / `current-codex`: the selected account's folder name under `<data_dir>/accounts`, empty for System
//!    default, or [`OUTSIDE`] for an account on a folder Termplex did not make there;
//!  - `bin/`: the wrappers `claude.cmd` / `codex.cmd` (cmd, and PowerShell, which finds them first on PATH) and `claude` /
//!    `codex` (sh, for Git Bash).
//!
//! A shell gets `bin/` first on PATH and the `TERMPLEX_*` variables ([`shell_env`]). The wrappers take every path from
//! the environment, so their text is ASCII whatever the user's folder is called. Nothing here writes outside
//! `<data_dir>/shell`, reads a login file, or starts a CLI: the wrapper does, when the user types its name.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    accounts::{folder_variable, AccountService, CLAUDE_AUTH_VARS},
    error::ErrorCode,
    model::{Account, Provider, Settings},
    CoreError, Result,
};

/// The pointer of an account whose folder is not one Termplex made under `<data_dir>/accounts` (an imported account, an
/// older row): a wrapper can only name a folder there, so it refuses rather than run on another login.
pub const OUTSIDE: &str = ":outside";

const PROVIDERS: [Provider; 2] = [Provider::Claude, Provider::Codex];

/// <data_dir>/shell: the pointer files `current-claude` and `current-codex`, and `bin/` with the wrappers.
pub fn shell_root(data_dir: &Path) -> PathBuf {
    data_dir.join("shell")
}

/// `<data_dir>/accounts`, where Termplex makes account folders: what `TERMPLEX_ACCOUNTS` names.
fn accounts_root(root: &Path) -> PathBuf {
    root.parent().unwrap_or(root).join("accounts")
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

fn title(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude",
        Provider::Codex => "Codex",
    }
}

/// A folder name a wrapper takes: ASCII letters, digits and `-`.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The same folder, spelled with other separators or letter case (Windows names are not case-sensitive).
fn same_dir(a: &Path, b: &Path) -> bool {
    let spelled = |path: &Path| path.components().collect::<PathBuf>();
    let (a, b) = (spelled(a), spelled(b));
    a == b
        || (cfg!(windows)
            && a.to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy()))
}

/// What `current-<provider>` holds for the choice `account`.
fn pointer_text(root: &Path, account: Option<&Account>) -> String {
    let Some(dir) = account.and_then(|a| a.config_dir.as_deref()).map(Path::new) else {
        // System default, or an account with no folder: a launch names no folder either
        return String::new();
    };
    let accounts = accounts_root(root);
    match dir.file_name().and_then(OsStr::to_str) {
        Some(name)
            if plain_name(name)
                && dir
                    .parent()
                    .is_some_and(|parent| same_dir(parent, &accounts)) =>
        {
            name.to_owned()
        }
        _ => OUTSIDE.to_owned(),
    }
}

/// Writes `current-<provider>`: the selected folder's name (`claude-…` / `codex-…`, ASCII), or empty for System default,
/// or [`OUTSIDE`]. Temp file, then rename; a file that already says so is left as it is.
pub fn publish_pointer(root: &Path, provider: Provider, account: Option<&Account>) -> Result<()> {
    if account.is_some_and(|account| account.provider != provider) {
        return Err(CoreError::coded(
            ErrorCode::AccountProviderMismatch,
            "This account belongs to the other provider.",
        ));
    }
    write_if_changed(
        &root.join(format!("current-{}", cli(provider))),
        pointer_text(root, account).as_bytes(),
    )
}

/// Writes `file` through a temp file beside it and a rename, unless it already holds `contents`. A reader (a wrapper
/// reading its pointer, cmd reading a batch file) can hold the file for a moment, so the rename is tried again.
fn write_if_changed(file: &Path, contents: &[u8]) -> Result<()> {
    if std::fs::read(file).is_ok_and(|now| now == contents) {
        return Ok(());
    }
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(CoreError::Invalid(format!(
            "not a file path: {}",
            file.display()
        )));
    };
    std::fs::create_dir_all(dir)?;
    let mut temp = OsString::from(".");
    temp.push(name);
    temp.push(format!(".{}.tmp", crate::ids::new_id()));
    let temp = dir.join(temp);
    std::fs::write(&temp, contents)?;
    let mut tries = 0;
    loop {
        match std::fs::rename(&temp, file) {
            Ok(()) => return Ok(()),
            Err(_) if tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                return Err(error.into());
            }
        }
    }
}

/// `claude.cmd` / `codex.cmd`, for cmd and PowerShell. The rules (the same in [`SH`]):
///  1. `@VAR@` still equal to `TERMPLEX_@UP@_INJECTED` means the user did not change it in this shell, so the pointer is
///     read at each run: a name → `%TERMPLEX_ACCOUNTS%\<name>`; empty → `TERMPLEX_@UP@_SYSTEM`, or no folder when that is
///     empty; anything else, or no pointer → refused with exit code 1 and one line saying why.
///  2. A folder the user set in the shell wins.
///  3. Then `TERMPLEX_@UP@_EXE` runs with every argument, and its exit code comes back; with no CLI, 9009 as cmd's.
///  4. `claude` on an account the pointer names runs without the four Claude auth variables (`@DROP@`, S-AC-17), for that
///     run only: this file's `setlocal` gives the shell its own back.
///
/// Delayed expansion is on only while the pointer is read, so a `!` in an argument or a path is kept. `TP_REST` starts with
/// `#` because cmd turns `!X:a=!` of an empty `X` into `a=`. A batch-file CLI (an npm shim) is run without `call`, so its
/// arguments are not expanded twice; it then ends this file's `setlocal`, which keeps the shell's own variables.
const BATCH: &str = r##"@echo off
rem Termplex: "@CLI@" typed in a Termplex terminal runs on the @NAME@ account chosen in Termplex (S-AC-2).
rem Termplex writes this file. It is ASCII: every path it uses comes from the environment.
setlocal EnableExtensions DisableDelayedExpansion
if not defined TERMPLEX_@UP@_EXE goto missing
setlocal EnableDelayedExpansion
set "TP_MODE=keep"
set "TP_NAME="
if not "!@VAR@!"=="!TERMPLEX_@UP@_INJECTED!" goto chosen
if not exist "!TERMPLEX_SHELL!\current-@CLI@" goto unread
set /p TP_NAME=<"!TERMPLEX_SHELL!\current-@CLI@"
if not defined TP_NAME goto system
if "!TP_NAME!"=="@OUTSIDE@" goto outside
set "TP_REST=#!TP_NAME!"
for %%c in (a b c d e f g h i j k l m n o p q r s t u v w x y z 0 1 2 3 4 5 6 7 8 9 -) do set "TP_REST=!TP_REST:%%c=!"
if not "!TP_REST!"=="#" goto bad
set "TP_MODE=account"
goto chosen
:system
set "TP_MODE=unset"
if defined TERMPLEX_@UP@_SYSTEM set "TP_MODE=system"
:chosen
endlocal & set "TP_MODE=%TP_MODE%" & set "TP_NAME=%TP_NAME%"
if "%TP_MODE%"=="account" set "@VAR@=%TERMPLEX_ACCOUNTS%\%TP_NAME%"
if "%TP_MODE%"=="system" set "@VAR@=%TERMPLEX_@UP@_SYSTEM%"
if "%TP_MODE%"=="unset" set "@VAR@="
if not "%TP_MODE%"=="keep" set "TERMPLEX_@UP@_INJECTED=%@VAR@%"
@DROP@
set "TP_MODE="
set "TP_NAME="
"%TERMPLEX_@UP@_EXE%" %*
exit /b %errorlevel%
:missing
echo @CLI@ is not installed, or it was installed after this terminal opened. Install it, or set its path in Termplex, then open a new terminal. 1>&2
exit /b 9009
:unread
echo Termplex: the @NAME@ account chosen in Termplex cannot be read, so @CLI@ does not start. Open a new terminal. 1>&2
exit /b 1
:outside
echo Termplex: the @NAME@ account chosen in Termplex is in a folder Termplex did not make. Sign in to it again in Termplex, then run @CLI@ again. 1>&2
exit /b 1
:bad
echo Termplex: the @NAME@ account choice is not a folder name, so @CLI@ does not start. Choose the account again in Termplex. 1>&2
exit /b 1
"##;

/// `claude` / `codex` for Git Bash, with the rules of [`BATCH`]. A missing CLI ends with 127, the shell's own code (an exit
/// code above 255 does not reach a POSIX shell).
const SH: &str = r##"#!/bin/sh
# Termplex: "@CLI@" typed in a Termplex terminal runs on the @NAME@ account chosen in Termplex (S-AC-2).
# Termplex writes this file. It is ASCII: every path it uses comes from the environment.
if [ -z "${TERMPLEX_@UP@_EXE:-}" ]; then
  echo "@CLI@ is not installed, or it was installed after this terminal opened. Install it, or set its path in Termplex, then open a new terminal." >&2
  exit 127
fi
if [ "${@VAR@:-}" = "${TERMPLEX_@UP@_INJECTED:-}" ]; then
  if [ ! -f "${TERMPLEX_SHELL:-}/current-@CLI@" ]; then
    echo "Termplex: the @NAME@ account chosen in Termplex cannot be read, so @CLI@ does not start. Open a new terminal." >&2
    exit 1
  fi
  name=$(cat "${TERMPLEX_SHELL}/current-@CLI@")
  case $name in
    '')
      if [ -n "${TERMPLEX_@UP@_SYSTEM:-}" ]; then
        export @VAR@="$TERMPLEX_@UP@_SYSTEM" TERMPLEX_@UP@_INJECTED="$TERMPLEX_@UP@_SYSTEM"
      else
        unset @VAR@ TERMPLEX_@UP@_INJECTED
      fi
      ;;
    @OUTSIDE@)
      echo "Termplex: the @NAME@ account chosen in Termplex is in a folder Termplex did not make. Sign in to it again in Termplex, then run @CLI@ again." >&2
      exit 1
      ;;
    *[!abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-]*)
      echo "Termplex: the @NAME@ account choice is not a folder name, so @CLI@ does not start. Choose the account again in Termplex." >&2
      exit 1
      ;;
    *)
      export @VAR@="${TERMPLEX_ACCOUNTS:-}\\${name}" TERMPLEX_@UP@_INJECTED="${TERMPLEX_ACCOUNTS:-}\\${name}"
      @DROP@
      ;;
  esac
fi
exec "$TERMPLEX_@UP@_EXE" "$@"
"##;

fn wrapper(template: &str, provider: Provider) -> String {
    template
        .replace("@CLI@", cli(provider))
        .replace("@NAME@", title(provider))
        .replace("@UP@", upper(provider))
        .replace("@VAR@", folder_variable(provider))
        .replace("@OUTSIDE@", OUTSIDE)
}

/// The batch wrapper of `provider`, with cmd's CRLF line ends (its `goto` misreads a file of bare LF).
fn batch(provider: Provider) -> String {
    let drop = match provider {
        Provider::Claude => format!(
            "if \"%TP_MODE%\"==\"account\" ({})",
            CLAUDE_AUTH_VARS
                .map(|name| format!("set \"{name}=\""))
                .join(" & ")
        ),
        Provider::Codex => "rem Codex keeps the Claude auth variables.".to_owned(),
    };
    wrapper(BATCH, provider)
        .replace("@DROP@", &drop)
        .replace('\n', "\r\n")
}

fn sh(provider: Provider) -> String {
    let drop = match provider {
        Provider::Claude => format!("unset {}", CLAUDE_AUTH_VARS.join(" ")),
        Provider::Codex => ":".to_owned(),
    };
    wrapper(SH, provider).replace("@DROP@", &drop)
}

/// Writes bin/claude.cmd, bin/codex.cmd (cmd and PowerShell) and bin/claude, bin/codex (sh, for Git Bash), all ASCII.
/// Every path they use comes from the environment, so a non-ASCII user folder is no problem for cmd. A file that is
/// already right is not written again: cmd reads a running batch file line by line.
pub fn install(root: &Path) -> Result<()> {
    let bin = root.join("bin");
    for provider in PROVIDERS {
        write_if_changed(
            &bin.join(format!("{}.cmd", cli(provider))),
            batch(provider).as_bytes(),
        )?;
        write_if_changed(&bin.join(cli(provider)), sh(provider).as_bytes())?;
    }
    Ok(())
}

/// A `bin` folder with a pointer file beside it: Termplex's wrappers (this install's, or another's whose terminal started
/// this Termplex).
fn is_wrapper_dir(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
        && dir.parent().is_some_and(|parent| {
            PROVIDERS
                .iter()
                .any(|provider| parent.join(format!("current-{}", cli(*provider))).is_file())
        })
}

fn in_wrapper_dir(file: &Path) -> bool {
    file.parent().is_some_and(is_wrapper_dir)
}

/// The CLI a wrapper runs: what `program` (the settings' path, or the default name) finds as an agent's launch finds it
/// (`proc::find_cli`, so a testing build never takes one from PATH), and never a Termplex wrapper, which would run itself.
fn cli_program(program: &str) -> Option<PathBuf> {
    let found = crate::proc::find_cli(program).ok()?;
    if !in_wrapper_dir(&found) {
        return std::path::absolute(found).ok();
    }
    // a PATH that starts with Termplex's wrappers (a Termplex started from a Termplex terminal): look past them
    let path = std::env::var_os("PATH")?;
    let past =
        std::env::join_paths(std::env::split_paths(&path).filter(|dir| !is_wrapper_dir(dir)))
            .ok()?;
    crate::proc::resolve_in(program, Some(&past), std::env::var_os("PATHEXT").as_deref())
        .filter(|found| !in_wrapper_dir(found))
        .and_then(|found| std::path::absolute(found).ok())
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The environment of a shell: PATH with bin/ first, TERMPLEX_SHELL, TERMPLEX_ACCOUNTS, TERMPLEX_CLAUDE_EXE /
/// TERMPLEX_CODEX_EXE (the CLI the settings or PATH give, never the wrapper), TERMPLEX_CLAUDE_SYSTEM /
/// TERMPLEX_CODEX_SYSTEM (Termplex's own CLAUDE_CONFIG_DIR / CODEX_HOME, maybe empty), and for each provider the folder
/// of the current choice as CLAUDE_CONFIG_DIR / CODEX_HOME plus the same value in TERMPLEX_CLAUDE_INJECTED /
/// TERMPLEX_CODEX_INJECTED. Every TERMPLEX_ variable is set, empty when there is nothing, so a value inherited from
/// another Termplex's terminal never stays.
pub(crate) fn shell_env(
    settings: &Settings,
    accounts: &AccountService,
    root: &Path,
) -> Result<Vec<(String, String)>> {
    let mut path = OsString::from(root.join("bin"));
    if let Some(rest) = crate::pty::base_path().filter(|rest| !rest.is_empty()) {
        path.push(";");
        path.push(rest);
    }
    let mut env = vec![
        ("PATH".to_owned(), path.to_string_lossy().into_owned()),
        ("TERMPLEX_SHELL".to_owned(), lossy(root)),
        ("TERMPLEX_ACCOUNTS".to_owned(), lossy(&accounts_root(root))),
    ];
    for provider in PROVIDERS {
        let up = upper(provider);
        let configured = match provider {
            Provider::Claude => settings.claude_path.as_deref(),
            Provider::Codex => settings.codex_path.as_deref(),
        };
        let exe = cli_program(configured.unwrap_or(cli(provider)));
        env.push((
            format!("TERMPLEX_{up}_EXE"),
            exe.as_deref().map(lossy).unwrap_or_default(),
        ));
        let variable = folder_variable(provider);
        let system = std::env::var_os(variable)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string_lossy().into_owned());
        env.push((
            format!("TERMPLEX_{up}_SYSTEM"),
            system.clone().unwrap_or_default(),
        ));
        // the choice now, which the wrapper reads again at each run
        let start = accounts
            .current(provider)?
            .and_then(|account| account.config_dir)
            .or(system);
        if let Some(start) = &start {
            env.push((variable.to_owned(), start.clone()));
        }
        env.push((format!("TERMPLEX_{up}_INJECTED"), start.unwrap_or_default()));
    }
    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(provider: Provider, dir: &Path) -> Account {
        Account {
            id: "a".into(),
            provider,
            label: "someone@example.test".into(),
            config_dir: Some(dir.to_string_lossy().into_owned()),
            is_default: true,
            organization: None,
            last_authenticated_at: None,
            source: None,
            external_id: None,
        }
    }

    // S-AC-2: the pointer names a folder only under `<data_dir>/accounts`, by a name a wrapper takes.
    #[test]
    fn the_pointer_names_only_a_folder_termplex_made() {
        let data = Path::new(r"C:\data");
        let root = shell_root(data);
        let text =
            |dir: &str| pointer_text(&root, Some(&account(Provider::Claude, Path::new(dir))));
        assert_eq!(pointer_text(&root, None), "");
        assert_eq!(text(r"C:\data\accounts\claude-01ab"), "claude-01ab");
        if cfg!(windows) {
            assert_eq!(text(r"c:\DATA\accounts\claude-01ab"), "claude-01ab");
        }
        for outside in [
            r"C:\data\accounts\claude 01",
            r"C:\data\accounts\x\claude-01",
            r"C:\other\accounts\claude-01",
            r"C:\data\accounts\..",
            r"C:\data\accounts\cl&aude",
            r"C:\Users\me\AppData\Roaming\other\profiles\p1",
        ] {
            assert_eq!(text(outside), OUTSIDE, "{outside}");
        }
    }

    // The wrappers are ASCII, the batch ones end their lines with CRLF only, and the sh ones with LF only.
    #[test]
    fn the_wrappers_are_ascii_with_their_line_ends() {
        for provider in PROVIDERS {
            let batch = batch(provider);
            let sh = sh(provider);
            assert!(batch.is_ascii() && sh.is_ascii());
            assert!(batch.starts_with("@echo off\r\n") && sh.starts_with("#!/bin/sh\n"));
            assert!(!batch.replace("\r\n", "").contains(['\r', '\n']));
            assert!(!sh.contains('\r'));
            for text in [&batch, &sh] {
                assert!(
                    !text.contains("@CLI@")
                        && !text.contains("@UP@")
                        && !text.contains("@VAR@")
                        && !text.contains("@DROP@")
                );
                assert!(text.contains(OUTSIDE));
                assert!(text.contains(folder_variable(provider)));
            }
        }
    }

    // A wrapper never runs itself: a CLI found in a Termplex `bin` folder is passed over.
    #[test]
    fn a_wrapper_folder_is_known_by_its_pointer() {
        let data = crate::testing::temp_dir();
        let root = shell_root(data.path());
        install(&root).unwrap();
        let bin = root.join("bin");
        assert!(!is_wrapper_dir(&bin), "no pointer yet");
        publish_pointer(&root, Provider::Codex, None).unwrap();
        assert!(is_wrapper_dir(&bin));
        assert!(in_wrapper_dir(&bin.join("claude.cmd")));
        assert!(!in_wrapper_dir(&data.path().join("claude.cmd")));
        assert_eq!(cli_program(&bin.join("claude.cmd").to_string_lossy()), None);
    }
}
