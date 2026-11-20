//! Preflight per host (S-VM-9; PROTOCOLS "Remote hosts" answer 3 and "Consequences for M11 tasks", T16): what a session
//! needs from a host, asked by one constant `sh` script that prints `key=value` lines.
//!
//! It runs on the USER'S ACTION only (enable a host, create a session). `wsl.exe -d` BOOTS a stopped distro (2.2 s), so
//! the monitor never calls it; the monitor reads `wsl -l -v` instead.
//!
//! The command is built by [`host_argv`], the only builder of a remote command line (ARCHITECTURE §13.4). The script is a
//! constant: the work folder is its `$1`, never a part of its text, and no user, agent or database text is spliced in.
//! What the host prints is data ([`parse_preflight_output`]); a command that fails, or does not answer in time, fails the
//! preflight (`ok` is false) with a stable reason code (see [`Preflight::reason`]).

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use super::exec::host_argv;
use super::{valid_work_root, HostService};
use crate::model::{Host, HostKind};
use crate::monitor::{local, DiskUsage, Preflight, SignedIn};
use crate::proc::{self, Captured};
use crate::Result;

/// How long the preflight command may run before it fails closed (`timeout`). It must outlast a cold start of a stopped
/// WSL distro (2.2 s, PROTOCOLS answer 1) and ssh's own `ConnectTimeout=8`, with room to spare for `claude --version`
/// and `codex --version` (a Node start each).
pub const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(20);

/// The preflight script, run as `sh -c <this> sh <work folder>`. It prints the lines of the spike's recorded outputs
/// (`fixtures/protocol/remote/wsl-ubuntu-*/preflight-work-*.txt`); the spike's own script text was not kept in the repo,
/// so this script is new.
///
/// - It is a constant. The work folder is `$1` (`w`), always inside double quotes; no host, user or agent text is part of
///   the script.
/// - It prints `key=value` lines, `preflight=1` first. For each of `git`, `tmux`, `claude` and `codex`: `<tool>.found` is
///   `1` (a native program: `.path` and `.version`, the first line of `--version`, or `-V` for tmux, follow), `0` or
///   `windows-interop` (the only hit is under `/mnt/`: a Windows install seen through WSL interop, not a Linux program,
///   so it counts as missing). `$HOME/.local/bin` is looked at first because the PATH of `wsl.exe --exec` has no
///   `.local/bin` (the folder of the native `claude` installer, PROTOCOLS answer 3). Then `work.exists` (`1` or `0`),
///   `work.free_kb` (a folder that is there) and `home.free_kb`, both from `df -Pk`.
/// - It creates no file. `--version` of `claude` and `codex` starts those programs (a Node start each), on the user's
///   action.
/// - Its text has no backslash: ssh refuses a word with one (the login shell may not be POSIX, `hosts::exec`), so `put`
///   prints a newline kept in a variable and not a `\n` escape. It is built from lines written with `\n` escapes, so the
///   line endings of this source file cannot reach `sh`.
///
/// ponytail: three known ceilings.
/// 1. A Linux program under `/mnt/` (a tool on an NFS mount) reads as a Windows one: the script does not know the kind of
///    the host. Add a host kind argument if that happens.
/// 2. Only the first hit on the PATH is looked at, so a native program that stands behind a Windows folder on the PATH
///    reads as missing (WSL puts the Windows folders last). Walk the PATH if that happens.
/// 3. A filesystem name with a space in the `df` line shifts its columns, and the free room is then wrong or absent. Read
///    the `Available` column from the end of the line if that happens.
pub const PREFLIGHT_SCRIPT: &str = concat!(
    "w=$1\n",
    "nl='\n'\n",
    "put() { printf '%s=%s%s' \"$1\" \"$2\" \"$nl\"; }\n",
    "kb() { df -Pk -- \"$1\" 2>/dev/null | { read -r h; read -r f t u a r; put \"$2\" \"$a\"; }; }\n",
    "tool() {\n",
    "f=$HOME/.local/bin/$1\n",
    "[ -x \"$f\" ] || f=$(command -v \"$1\" 2>/dev/null)\n",
    "case $f in\n",
    "'') put \"$1.found\" 0; return;;\n",
    "/mnt/*) put \"$1.found\" windows-interop; return;;\n",
    "esac\n",
    "put \"$1.found\" 1\n",
    "put \"$1.path\" \"$f\"\n",
    "put \"$1.version\" \"$(\"$f\" \"$2\" 2>/dev/null | head -n 1)\"\n",
    "}\n",
    "put preflight 1\n",
    "put user \"$(id -un 2>/dev/null)\"\n",
    "put os \"$(sed -n 's/^PRETTY_NAME=//p' /etc/os-release 2>/dev/null | head -n 1 | tr -d '\"')\"\n",
    "tool git --version\n",
    "tool tmux -V\n",
    "tool claude --version\n",
    "tool codex --version\n",
    "if [ -d \"$w\" ]; then put work.exists 1; kb \"$w\" work.free_kb; else put work.exists 0; fi\n",
    "kb \"$HOME\" home.free_kb\n",
);

/// What a host prints is data: at most this many lines are read, and a version is at most this many characters.
const MAX_LINES: usize = 64;
const MAX_VERSION_CHARS: usize = 100;

/// A preflight that did not pass before it could look at the host: `reachable` only when the script ran.
fn failed(reachable: bool, reason: &str) -> Preflight {
    Preflight {
        reachable,
        reason: Some(reason.into()),
        ..Preflight::default()
    }
}

/// The answer of the preflight script, read as data (it comes from the host; PROTOCOLS "Remote hosts" answer 3):
/// `key=value` lines, unknown keys and lines without `=` ignored, a key printed twice read from its last line, at most
/// [`MAX_LINES`] lines.
///
/// - No `preflight=1` line: not the script's answer, `bad_output` (and not `reachable`). The same when `work.exists` is
///   not `0` or `1`: the answer stopped short.
/// - `ok` is `git` and `tmux` found natively and the work folder there. A missing `claude` or `codex` does not fail it:
///   the agent of a session is checked when the session is created. `reason` is the first of `work_missing`, `no_git`,
///   `no_tmux` that applies.
/// - A tool counts when its `found` is `1` and its `version` is not empty; `windows-interop` and any other word are
///   missing. A version is cut to [`MAX_VERSION_CHARS`] and has no control character.
/// - `free_disk_gb` is `work.free_kb` (KiB) in GiB, of a folder that is there. The WSL correction is
///   [`wsl_free_gb`], applied by [`preflight_with`], which knows the kind of the host.
///
/// ponytail: `signed_in` is always `{ claude: None, codex: None }`. Sign-in was not measured (PROTOCOLS answer 3: no
/// `claude` or `codex` ran inside a distro); run `claude auth status` and `codex login status` here once a distro has
/// the CLIs and their output on Linux is recorded.
pub fn parse_preflight_output(stdout: &str) -> Preflight {
    let lines: HashMap<&str, &str> = stdout
        .lines()
        .take(MAX_LINES)
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key, value.trim()))
        .collect();
    if lines.get("preflight") != Some(&"1") {
        return failed(false, "bad_output");
    }
    let work_exists = match lines.get("work.exists") {
        Some(&"1") => true,
        Some(&"0") => false,
        _ => return failed(true, "bad_output"),
    };
    let tool = |name: &str| -> Option<String> {
        if lines.get(format!("{name}.found").as_str()) != Some(&"1") {
            return None;
        }
        let version: String = lines
            .get(format!("{name}.version").as_str())?
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_VERSION_CHARS)
            .collect();
        let version = version.trim();
        (!version.is_empty()).then(|| version.to_owned())
    };
    let (git, tmux) = (tool("git"), tool("tmux"));
    let reason = if !work_exists {
        Some("work_missing")
    } else if git.is_none() {
        Some("no_git")
    } else if tmux.is_none() {
        Some("no_tmux")
    } else {
        None
    };
    let free_disk_gb = lines
        .get("work.free_kb")
        .filter(|_| work_exists)
        .and_then(|kb| kb.parse::<u64>().ok())
        .map(|kb| (kb as f64 / (1024.0 * 1024.0)) as f32);
    Preflight {
        ok: reason.is_none(),
        reachable: true,
        git,
        claude: tool("claude"),
        codex: tool("codex"),
        signed_in: SignedIn::default(),
        tmux,
        free_disk_gb,
        reason: reason.map(String::from),
    }
}

/// WSL: the work folder is a folder inside a virtual disk, a file on a Windows drive. `df` inside the distro reports the
/// disk it sees (977 GB free here, against 25 GiB left on `C:`: PROTOCOLS "Consequences for M11 tasks", T16), so the room
/// is the smaller of that and what the Windows drive has left. A drive that could not be read gives no figure: the `df`
/// number is known to overstate, so it is never shown alone.
fn wsl_free_gb(df_gb: f32, drive_gb: Option<f32>) -> Option<f32> {
    drive_gb.map(|drive| drive.min(df_gb))
}

/// The free GiB of the drive that `path` (a Windows path like `C:\Users\x`) is on, among the disks of this computer
/// (`mount` is `"C:"`). A path without a drive letter (a UNC path, a relative one) names no disk.
fn drive_free_gb(path: &str, disks: &[DiskUsage]) -> Option<f32> {
    let bytes = path.as_bytes();
    let (letter, colon) = (*bytes.first()?, *bytes.get(1)?);
    if !letter.is_ascii_alphabetic() || colon != b':' {
        return None;
    }
    let mount = format!("{}:", char::from(letter));
    disks
        .iter()
        .find(|disk| disk.mount.eq_ignore_ascii_case(&mount))
        .map(|disk| disk.free_gb)
}

/// The room left on the Windows drive that holds the disk of a WSL distro.
///
/// ponytail: the drive of `%LOCALAPPDATA%`, where the disk of a distro from the Store lives (believed, not measured). An
/// imported distro (`wsl --import` to another drive) is measured on the wrong drive. Upgrade: read `Lxss\<guid>\BasePath`
/// (believed to sit under `HKCU\Software\Microsoft\Windows\CurrentVersion`, not read here); this crate has no registry
/// feature of windows-sys, and `reg.exe query` is what `monitor::info` uses.
fn windows_drive_free_gb() -> Option<f32> {
    let appdata = std::env::var_os("LOCALAPPDATA")?;
    drive_free_gb(&appdata.to_string_lossy(), &local::disks())
}

/// Starts `program args` and waits for it for at most [`PREFLIGHT_TIMEOUT`]; `None` when it does not start or does not
/// end in time (it is then ended, with what it started).
fn run_host(program: &Path, args: &[OsString]) -> Option<Captured> {
    let mut command = proc::cmd(program);
    command.args(args);
    proc::run_capture(command, PREFLIGHT_TIMEOUT)
}

/// [`preflight`] with the way to run the command and to read the Windows drive passed in, so that the tests need no
/// process. `run` gets the program and arguments of [`host_argv`]; `windows_free_gb` is called only for a WSL host with a
/// figure to correct.
///
/// In order, each step ending the preflight with its reason:
/// 1. This computer: `local_host`.
/// 2. No work folder, or one that `valid_work_root` refuses (a database row is not trusted): `no_work_root`. No process.
/// 3. `host_argv` refuses the row (a bad name, a backslash for ssh): an error, no process.
/// 4. `run` gives nothing (no start, no answer in time): `timeout`. It fails closed.
/// 5. The command did not end well (ssh 255 when it cannot connect, `wsl.exe` for a distro that is not there, `docker exec`
///    for a container that does not run): `unreachable`, whatever it printed. A warning on stderr is not a failure: a cold
///    start of a distro writes one and exits 0.
/// 6. [`parse_preflight_output`].
fn preflight_with(
    host: &Host,
    run: impl FnOnce(&Path, &[OsString]) -> Option<Captured>,
    windows_free_gb: impl FnOnce() -> Option<f32>,
) -> Result<Preflight> {
    if host.kind == HostKind::Local {
        return Ok(failed(false, "local_host"));
    }
    let Some(work_root) = host.work_root.as_deref().filter(|w| valid_work_root(w)) else {
        return Ok(failed(false, "no_work_root"));
    };
    let (program, args) = host_argv(host, None, "sh", &["-c", PREFLIGHT_SCRIPT, "sh", work_root])?;
    let Some(captured) = run(program.as_path(), args.as_slice()) else {
        return Ok(failed(false, "timeout"));
    };
    if !captured.success {
        return Ok(failed(false, "unreachable"));
    }
    let mut preflight = parse_preflight_output(&captured.stdout);
    if host.kind == HostKind::Wsl {
        preflight.free_disk_gb = preflight
            .free_disk_gb
            .and_then(|df_gb| wsl_free_gb(df_gb, windows_free_gb()));
    }
    Ok(preflight)
}

/// Asks `host` what it has to offer a session (S-VM-9): runs [`PREFLIGHT_SCRIPT`] on it.
///
/// Blocking, for up to [`PREFLIGHT_TIMEOUT`]: call it off the UI thread. It starts a process (`wsl.exe`, `docker`,
/// `ssh.exe`), and `wsl.exe -d` BOOTS a stopped distro, so it runs on the user's action only (enable a host, create a
/// session), never from the monitor. A failed preflight is an answer (`ok: false` and a reason code), not an error; an
/// error is a row that `host_argv` refuses.
pub fn preflight(host: &Host) -> Result<Preflight> {
    preflight_with(host, run_host, windows_drive_free_gb)
}

impl HostService {
    /// [`preflight`] of the host `id`; `NotFound` when there is no such host.
    pub fn preflight(&self, id: &str) -> Result<Preflight> {
        preflight(&self.get(id)?)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use super::*;
    use crate::db::Db;
    use crate::hosts::exec::rows::{docker, ssh, wsl};
    use crate::CoreError;

    /// The recorded output of the constant preflight on a real distro (PROTOCOLS "Remote hosts" answer 3).
    fn fixture(distro: &str, work_exists: bool) -> String {
        let name = if work_exists { "exists" } else { "missing" };
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../fixtures/protocol/remote/wsl-ubuntu-{distro}/preflight-work-{name}.txt"
        ));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// A command that ended well and printed `stdout`.
    fn answer(stdout: &str) -> Captured {
        Captured {
            success: true,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    fn with_work(host: Host, work_root: &str) -> Host {
        Host {
            work_root: Some(work_root.into()),
            ..host
        }
    }

    /// One host of every remote kind, with the same work folder (or none).
    fn remote_hosts(work_root: Option<&str>) -> [Host; 3] {
        [wsl("Ubuntu-22.04"), ssh("build-box"), docker("web.1")].map(|host| Host {
            work_root: work_root.map(String::from),
            ..host
        })
    }

    fn this_computer() -> Host {
        Host {
            id: "local".into(),
            kind: HostKind::Local,
            name: "DESKTOP-DEMO".into(),
            distro: None,
            enabled: true,
            target: None,
            work_root: None,
        }
    }

    /// What the script prints for a host without `claude` and `codex`, with git, tmux and the work folder switched on or
    /// off.
    fn output(git: bool, tmux: bool, work: bool) -> String {
        let git = if git {
            "git.found=1\ngit.path=/usr/bin/git\ngit.version=git version 2.34.1\n"
        } else {
            "git.found=0\n"
        };
        let tmux = if tmux {
            "tmux.found=1\ntmux.path=/usr/bin/tmux\ntmux.version=tmux 3.2a\n"
        } else {
            "tmux.found=0\n"
        };
        let work = if work {
            "work.exists=1\nwork.free_kb=1048576\n"
        } else {
            "work.exists=0\n"
        };
        format!(
            "preflight=1\nuser=root\nos=Ubuntu 22.04.5 LTS\n{git}{tmux}claude.found=0\ncodex.found=0\n{work}home.free_kb=5\n"
        )
    }

    // S-VM-9
    // The recorded output of the constant preflight on both distros, with the work folder there and not there.
    #[test]
    fn parse_preflight_output() {
        // (distro, work folder there, git, tmux, free KiB of the work folder)
        let table = [
            (
                "22.04",
                true,
                "git version 2.34.1",
                "tmux 3.2a",
                Some(1_000_538_364_u64),
            ),
            ("22.04", false, "git version 2.34.1", "tmux 3.2a", None),
            (
                "26.04",
                true,
                "git version 2.53.0",
                "tmux 3.6",
                Some(8_002_884),
            ),
            ("26.04", false, "git version 2.53.0", "tmux 3.6", None),
        ];
        for (distro, exists, git, tmux, free_kb) in table {
            let what = format!(
                "Ubuntu {distro}, work folder {}",
                if exists { "there" } else { "missing" }
            );
            let got = super::parse_preflight_output(&fixture(distro, exists));
            // KiB in the output, GiB in the answer; only a folder that is there has a free room
            assert_eq!(got.free_disk_gb.is_some(), free_kb.is_some(), "{what}");
            if let (Some(gb), Some(kb)) = (got.free_disk_gb, free_kb) {
                assert!(
                    (f64::from(gb) - kb as f64 / 1_048_576.0).abs() < 1e-3,
                    "{what}: {gb}"
                );
            }
            let want = Preflight {
                ok: exists,
                reachable: true,
                git: Some(git.into()),
                // claude.found=0; codex.found=windows-interop, a Windows install seen through WSL interop: not a Linux one
                claude: None,
                codex: None,
                signed_in: SignedIn {
                    claude: None,
                    codex: None,
                },
                tmux: Some(tmux.into()),
                free_disk_gb: got.free_disk_gb,
                reason: (!exists).then(|| "work_missing".to_string()),
            };
            assert_eq!(got, want, "{what}");
        }
    }

    // S-VM-9
    // ok needs the work folder, git and tmux; the reason is the first one that fails, in that order.
    #[test]
    fn parse_preflight_output_reason_is_the_first_failing_item() {
        // (git, tmux, work folder there) -> reason
        let table = [
            (true, true, true, None),
            (false, true, true, Some("no_git")),
            (true, false, true, Some("no_tmux")),
            (false, false, true, Some("no_git")),
            (true, true, false, Some("work_missing")),
            (false, true, false, Some("work_missing")),
            (true, false, false, Some("work_missing")),
            (false, false, false, Some("work_missing")),
        ];
        for (git, tmux, work, reason) in table {
            let what = format!("git {git}, tmux {tmux}, work folder {work}");
            let got = super::parse_preflight_output(&output(git, tmux, work));
            assert_eq!(got.reason.as_deref(), reason, "{what}");
            assert_eq!(got.ok, reason.is_none(), "{what}");
            assert!(got.reachable, "{what}");
            assert_eq!(got.git.is_some(), git, "{what}");
            assert_eq!(got.tmux.is_some(), tmux, "{what}");
            // no claude and no codex is no reason to fail: the agent of a session is checked when it is created
            assert_eq!((got.claude, got.codex), (None, None), "{what}");
        }
    }

    // S-VM-9
    // `claude` and `codex` count when they run natively on the host: found (1) and a version. Sign-in is not checked.
    #[test]
    fn parse_preflight_output_reads_native_agents_only() {
        let head = "preflight=1\ngit.found=1\ngit.version=git version 2.34.1\ntmux.found=1\ntmux.version=tmux 3.2a\nwork.exists=1\n";
        let with = |lines: &str| super::parse_preflight_output(&format!("{head}{lines}"));

        let got = with(
            "claude.found=1\nclaude.path=/root/.local/bin/claude\nclaude.version=2.1.326 (Claude Code)\n\
             codex.found=1\ncodex.version=codex-cli 0.166.0\n",
        );
        assert_eq!(got.claude.as_deref(), Some("2.1.326 (Claude Code)"));
        assert_eq!(got.codex.as_deref(), Some("codex-cli 0.166.0"));
        assert!(got.ok, "{got:?}");
        // never signed in or out: nothing measured it
        assert_eq!(
            got.signed_in,
            SignedIn {
                claude: None,
                codex: None
            }
        );

        // a Windows program seen through WSL interop is missing, with or without a version line
        let got = with(
            "claude.found=windows-interop\nclaude.version=2.1.0\ncodex.found=windows-interop\n",
        );
        assert_eq!((got.claude, got.codex), (None, None));
        assert!(got.ok);

        // found but no readable version, or a line that says anything but 1: missing
        let got = with("claude.found=1\ncodex.found=1\ncodex.version=\n");
        assert_eq!((got.claude, got.codex), (None, None));
        for found in ["0", "", "yes", "true", "2", " "] {
            let got = with(&format!("claude.found={found}\nclaude.version=2.1.0\n"));
            assert_eq!(got.claude, None, "found={found:?}");
        }
        // no line at all
        assert_eq!(with("").claude, None);

        // the same rules hold for git and tmux: a Windows git is no git, and a git that prints no version is unusable
        let windows_git = "preflight=1\ngit.found=windows-interop\ngit.version=git version 2.54.0.windows.1\ntmux.found=1\ntmux.version=tmux 3.2a\nwork.exists=1\n";
        let got = super::parse_preflight_output(windows_git);
        assert_eq!((got.ok, got.reason.as_deref()), (false, Some("no_git")));
        let no_version = "preflight=1\ngit.found=1\ngit.version=\ntmux.found=1\ntmux.version=tmux 3.2a\nwork.exists=1\n";
        let got = super::parse_preflight_output(no_version);
        assert_eq!((got.ok, got.reason.as_deref()), (false, Some("no_git")));
    }

    // S-VM-9
    // Anything that is not the answer of the preflight script is `bad_output`.
    #[test]
    fn parse_preflight_output_bad_output() {
        // no `preflight=1` line: not the script, whatever else it prints
        for text in [
            "",
            "\n",
            "garbage",
            "sh: 1: git: not found\n",
            "preflight=0\nwork.exists=1\n",
            "preflight=2\ngit.found=1\ngit.version=x\ntmux.found=1\ntmux.version=y\nwork.exists=1\n",
            "preflight=1x\nwork.exists=1\n",
            "Preflight=1\nwork.exists=1\n",
            " preflight=1\nwork.exists=1\n",
            "preflight = 1\nwork.exists=1\n",
        ] {
            let got = super::parse_preflight_output(text);
            let want = Preflight {
                reason: Some("bad_output".into()),
                ..Preflight::default()
            };
            assert_eq!(got, want, "{text:?}");
        }
        // the script ran (`preflight=1`) but its answer stops before `work.exists` or does not say 0 or 1
        let head = "preflight=1\ngit.found=1\ngit.version=git version 2.34.1\ntmux.found=1\ntmux.version=tmux 3.2a\n";
        for tail in [
            "",
            "work.exists=\n",
            "work.exists=2\n",
            "work.exists=maybe\n",
            "work.exists=yes\n",
        ] {
            let got = super::parse_preflight_output(&format!("{head}{tail}"));
            assert!(!got.ok, "{tail:?}");
            assert!(got.reachable, "{tail:?}");
            assert_eq!(got.reason.as_deref(), Some("bad_output"), "{tail:?}");
        }
    }

    // S-VM-9
    // What a host prints is data: line ends, unknown keys, noise, a repeated key, odd or huge values.
    #[test]
    fn parse_preflight_output_is_data_not_trusted() {
        let text = fixture("22.04", true);
        let want = super::parse_preflight_output(&text);
        assert!(want.ok, "{want:?}");

        // CRLF, keys of a newer script, noise lines and blank lines change nothing
        assert_eq!(
            super::parse_preflight_output(&text.replace('\n', "\r\n")),
            want
        );
        let noisy = format!("Welcome to the box\nsome=thing\n=\n\n{text}new.key=1\nmore noise");
        assert_eq!(super::parse_preflight_output(&noisy), want);

        // a key printed twice: the later line wins (the script prints work.* after everything a host could forge)
        let twice = format!("{text}work.exists=0\n");
        let got = super::parse_preflight_output(&twice);
        assert_eq!(got.reason.as_deref(), Some("work_missing"));

        // a version is one short line of printable text
        let long = "x".repeat(10_000);
        let odd = format!(
            "preflight=1\ngit.found=1\ngit.version={long}\ntmux.found=1\ntmux.version=  tmux\t3.2a\u{1b}[31m  \nwork.exists=1\n"
        );
        let got = super::parse_preflight_output(&odd);
        assert_eq!(got.git, Some("x".repeat(MAX_VERSION_CHARS)));
        assert_eq!(got.tmux.as_deref(), Some("tmux3.2a[31m"));

        // lines past the cap are not read: a flood cannot move the answer
        let flood = format!(
            "preflight=1\n{}work.exists=1\n",
            "noise\n".repeat(MAX_LINES)
        );
        let got = super::parse_preflight_output(&flood);
        assert_eq!(got.reason.as_deref(), Some("bad_output"));

        // free room: only a whole number of KiB of a folder that is there
        let free = |free_kb: &str| {
            let text = format!("preflight=1\nwork.exists=1\nwork.free_kb={free_kb}\n");
            super::parse_preflight_output(&text).free_disk_gb
        };
        assert_eq!(free("0"), Some(0.0));
        assert_eq!(free("1048576"), Some(1.0));
        assert_eq!(free("524288"), Some(0.5));
        for bad in [
            "",
            "abc",
            "-5",
            "1.5",
            "1e9",
            "18446744073709551616",
            "5 GB",
        ] {
            assert_eq!(free(bad), None, "{bad:?}");
        }
        let gone = "preflight=1\nwork.exists=0\nwork.free_kb=1048576\n";
        assert_eq!(super::parse_preflight_output(gone).free_disk_gb, None);
    }

    // S-VM-9
    // A host that does not answer fails the preflight, with a code, and is never `ok`.
    #[test]
    fn fails_closed_on_timeout() {
        // a stopped distro takes 2.2 s to start (PROTOCOLS answer 1) and a silent ssh host 8 s (ConnectTimeout=8)
        assert!(PREFLIGHT_TIMEOUT > Duration::from_millis(2_200 + 8_000));
        for host in remote_hosts(Some("/srv/w")) {
            let asked = Cell::new(false);
            let got = preflight_with(
                &host,
                |_, _| {
                    asked.set(true);
                    None
                },
                || Some(25.0),
            )
            .unwrap();
            assert!(asked.get(), "{:?}: the command was never run", host.kind);
            let want = Preflight {
                ok: false,
                reachable: false,
                reason: Some("timeout".into()),
                ..Preflight::default()
            };
            assert_eq!(got, want, "{:?}", host.kind);
        }
    }

    // S-VM-9
    // `ssh` ends with 255 when it cannot connect, `wsl.exe` with 0xFFFFFFFF for a distro that is not there, `docker exec`
    // with an error for a container that does not run: a command that did not end well is never believed, whatever it
    // printed.
    #[test]
    fn preflight_unreachable_when_the_command_fails() {
        for host in remote_hosts(Some("/srv/w")) {
            for stdout in [String::new(), fixture("22.04", true)] {
                let failed = Captured {
                    success: false,
                    stdout,
                    stderr: "ssh: connect to host build-box port 22: Connection timed out".into(),
                };
                let got = preflight_with(&host, |_, _| Some(failed), || Some(25.0)).unwrap();
                let want = Preflight {
                    reason: Some("unreachable".into()),
                    ..Preflight::default()
                };
                assert_eq!(got, want, "{:?}", host.kind);
            }
        }
    }

    // S-VM-9
    // A cold start of a distro writes a systemd warning on stderr and still exits 0 (PROTOCOLS answer 1): not a failure.
    #[test]
    fn preflight_cold_start_warning_is_not_a_failure() {
        let host = with_work(wsl("Ubuntu-22.04"), "/home/dev/work");
        let cold = Captured {
            success: true,
            stdout: fixture("22.04", true),
            stderr: "wsl: Failed to start the systemd user session for 'root'. See journalctl for more details.\n".into(),
        };
        let got = preflight_with(&host, |_, _| Some(cold), || Some(25.0)).unwrap();
        assert!(got.ok && got.reachable && got.reason.is_none(), "{got:?}");
        assert_eq!(got.git.as_deref(), Some("git version 2.34.1"));
    }

    // S-VM-9
    // The command ended well but printed something else than the script's answer: reached or not, it is `bad_output`.
    #[test]
    fn preflight_bad_output_through_the_runner() {
        let host = with_work(ssh("build-box"), "/srv/w");
        let got =
            preflight_with(&host, |_, _| Some(answer("Last login: today\n")), || None).unwrap();
        let want = Preflight {
            reason: Some("bad_output".into()),
            ..Preflight::default()
        };
        assert_eq!(got, want);
    }

    // S-VM-9
    // The command is what `host_argv` builds, the only builder of a remote command line: the script is the constant and
    // the work folder is one argument of it (`$1`), never a part of its text.
    #[test]
    fn preflight_runs_the_host_argv() {
        for work in [
            "/srv/w",
            "/home/dev/it's here",
            "/srv/$(id) `id`; echo x",
            "/srv/\"q\" && *",
        ] {
            for host in remote_hosts(Some(work)) {
                let seen = RefCell::new(None);
                let got = preflight_with(
                    &host,
                    |program, args| {
                        *seen.borrow_mut() = Some((program.to_path_buf(), args.to_vec()));
                        Some(answer(&fixture("22.04", true)))
                    },
                    || Some(25.0),
                )
                .unwrap();
                let want =
                    host_argv(&host, None, "sh", &["-c", PREFLIGHT_SCRIPT, "sh", work]).unwrap();
                assert_eq!(seen.into_inner(), Some(want), "{:?} {work}", host.kind);
                assert!(got.ok, "{got:?}");
            }
        }

        // the shape, spelled out for WSL and Docker: `--exec` / `exec`, no shell of ours, the folder its own argument
        let script = OsString::from(PREFLIGHT_SCRIPT);
        let seen = RefCell::new(None);
        let host = with_work(wsl("Ubuntu"), "/srv/w");
        preflight_with(
            &host,
            |program, args| {
                *seen.borrow_mut() = Some((program.to_path_buf(), args.to_vec()));
                None
            },
            || None,
        )
        .unwrap();
        let want_args: Vec<OsString> = ["-d", "Ubuntu", "--exec", "sh", "-c"]
            .into_iter()
            .map(OsString::from)
            .chain([script.clone()])
            .chain(["sh", "/srv/w"].into_iter().map(OsString::from))
            .collect();
        assert_eq!(
            seen.take(),
            Some((Path::new("wsl.exe").to_path_buf(), want_args))
        );
        let host = with_work(docker("web.1"), "/srv/w");
        preflight_with(
            &host,
            |program, args| {
                *seen.borrow_mut() = Some((program.to_path_buf(), args.to_vec()));
                None
            },
            || None,
        )
        .unwrap();
        let want_args: Vec<OsString> = ["exec", "web.1", "sh", "-c"]
            .into_iter()
            .map(OsString::from)
            .chain([script])
            .chain(["sh", "/srv/w"].into_iter().map(OsString::from))
            .collect();
        assert_eq!(
            seen.take(),
            Some((Path::new("docker").to_path_buf(), want_args))
        );
    }

    // S-VM-9
    // A stored row is not trusted (`host_from_row` checks nothing): what `host_argv` refuses is an error, and nothing runs.
    #[test]
    fn preflight_refuses_what_host_argv_refuses() {
        let bad_rows = [
            Host {
                target: Some("-oProxyCommand=x".into()),
                ..with_work(ssh("a"), "/srv/w")
            },
            Host {
                target: None,
                ..with_work(docker("a"), "/srv/w")
            },
            Host {
                distro: Some("a b".into()),
                ..with_work(wsl("a"), "/srv/w")
            },
            // ssh hands the command to a login shell that may not be POSIX: a backslash is refused
            with_work(ssh("box"), "/srv/a\\b"),
        ];
        for (n, host) in bad_rows.into_iter().enumerate() {
            let started = Cell::new(false);
            let err = preflight_with(
                &host,
                |_, _| {
                    started.set(true);
                    None
                },
                || None,
            )
            .unwrap_err();
            assert!(matches!(err, CoreError::Invalid(_)), "row {n}: {err:?}");
            assert!(!started.get(), "row {n}: a process was started");
        }
    }

    // S-VM-9
    // No valid work folder, no command: the preflight cannot say whether the folder is there.
    #[test]
    fn preflight_without_work_folder_starts_no_process() {
        let bad = [
            None,
            Some(""),
            Some("work"),
            Some("./work"),
            Some("~/work"),
            Some("/"),
            Some("//"),
            Some("/a/../b"),
            Some("/a\nb"),
            Some("/a\0b"),
            Some("C:\\work"),
        ];
        for work in bad {
            for host in remote_hosts(work) {
                let started = Cell::new(false);
                let got = preflight_with(
                    &host,
                    |_, _| {
                        started.set(true);
                        None
                    },
                    || Some(25.0),
                )
                .unwrap();
                assert!(
                    !started.get(),
                    "{:?} {work:?}: a process was started",
                    host.kind
                );
                let want = Preflight {
                    reason: Some("no_work_root".into()),
                    ..Preflight::default()
                };
                assert_eq!(got, want, "{:?} {work:?}", host.kind);
                // the public entry point returns before it would start anything
                assert_eq!(preflight(&host).unwrap(), want, "{:?} {work:?}", host.kind);
            }
        }
    }

    // S-VM-9
    // This computer has no preflight.
    #[test]
    fn preflight_local_host_starts_no_process() {
        for work in [None, Some("/srv/w")] {
            let host = Host {
                work_root: work.map(String::from),
                ..this_computer()
            };
            let started = Cell::new(false);
            let got = preflight_with(
                &host,
                |_, _| {
                    started.set(true);
                    None
                },
                || Some(25.0),
            )
            .unwrap();
            assert!(!started.get());
            let want = Preflight {
                reason: Some("local_host".into()),
                ..Preflight::default()
            };
            assert_eq!(got, want);
            assert_eq!(preflight(&host).unwrap(), want);
        }
    }

    // S-VM-9
    // `df` of a WSL distro is the virtual disk (977 GB free here against 25 GiB left on C:): the room is the smaller of it
    // and the Windows drive. SSH and Docker hosts have the plain `df` of the work folder and never ask Windows.
    #[test]
    fn preflight_wsl_free_disk_is_the_smaller_one() {
        let df_gb = |text: &str| super::parse_preflight_output(text).free_disk_gb;
        let df = df_gb(&fixture("22.04", true)).unwrap();
        assert!(df > 900.0, "{df}");
        let got = |host: &Host, drive: Option<f32>| {
            let drive_asked = Cell::new(false);
            let p = preflight_with(
                host,
                |_, _| Some(answer(&fixture("22.04", true))),
                || {
                    drive_asked.set(true);
                    drive
                },
            )
            .unwrap();
            (p.free_disk_gb, drive_asked.get())
        };

        let host = with_work(wsl("Ubuntu-22.04"), "/home/dev/work");
        assert_eq!(
            got(&host, Some(25.2)),
            (Some(25.2), true),
            "the drive holds less"
        );
        assert_eq!(got(&host, Some(2000.0)), (Some(df), true), "df holds less");
        assert_eq!(
            got(&host, None),
            (None, true),
            "an unknown drive is an unknown room, never the df figure that overstates"
        );
        for host in [
            with_work(ssh("build-box"), "/srv/w"),
            with_work(docker("web.1"), "/srv/w"),
        ] {
            assert_eq!(got(&host, Some(25.2)), (Some(df), false), "{:?}", host.kind);
        }

        // a folder that is not there has no room to report, and the drive is not read for nothing
        let drive_asked = Cell::new(false);
        let missing = preflight_with(
            &host,
            |_, _| Some(answer(&fixture("22.04", false))),
            || {
                drive_asked.set(true);
                Some(25.2)
            },
        )
        .unwrap();
        assert_eq!(missing.free_disk_gb, None);
        assert!(!drive_asked.get());
    }

    // S-VM-9
    #[test]
    fn wsl_free_gb_is_the_smaller_figure() {
        assert_eq!(wsl_free_gb(977.0, Some(25.2)), Some(25.2));
        assert_eq!(wsl_free_gb(10.0, Some(25.2)), Some(10.0));
        assert_eq!(wsl_free_gb(25.2, Some(25.2)), Some(25.2));
        assert_eq!(wsl_free_gb(0.0, Some(25.2)), Some(0.0));
        assert_eq!(wsl_free_gb(977.0, Some(0.0)), Some(0.0));
        assert_eq!(wsl_free_gb(977.0, None), None);
    }

    // S-VM-9
    // The drive that holds a Store distro's disk is the drive of `%LOCALAPPDATA%`.
    #[test]
    fn windows_drive_of_a_path() {
        let disk = |mount: &str, free_gb| DiskUsage {
            mount: mount.into(),
            free_gb,
            total_gb: 500.0,
        };
        let disks = [disk("C:", 25.2), disk("D:", 49.0)];
        let table = [
            (r"C:\Users\demo\AppData\Local", Some(25.2)),
            (r"c:\users\demo\appdata\local", Some(25.2)),
            (r"D:\wsl", Some(49.0)),
            ("C:", Some(25.2)),
            (r"E:\x", None),
            (r"\\server\share\x", None),
            ("//server/share", None),
            ("C", None),
            ("", None),
            (r"1:\x", None),
            (r"\C:\x", None),
            ("é:\\x", None),
        ];
        for (path, want) in table {
            assert_eq!(drive_free_gb(path, &disks), want, "{path:?}");
        }
        assert_eq!(drive_free_gb(r"C:\x", &[]), None);
    }

    // S-VM-9
    // The script is a constant that every remote kind accepts: ssh refuses a word with a backslash and a line end that is
    // not a plain LF would reach `sh`.
    #[test]
    fn preflight_script_is_a_constant_every_host_accepts() {
        assert!(!PREFLIGHT_SCRIPT.is_empty());
        assert!(PREFLIGHT_SCRIPT.is_ascii());
        assert!(!PREFLIGHT_SCRIPT.contains(['\\', '\r', '\0']));
        assert!(PREFLIGHT_SCRIPT.ends_with('\n'));
        for host in remote_hosts(Some("/srv/w")) {
            let args = ["-c", PREFLIGHT_SCRIPT, "sh", "/srv/w"];
            assert!(
                host_argv(&host, None, "sh", &args).is_ok(),
                "{:?}",
                host.kind
            );
        }
        // it asks for everything the parser reads, and tells a Windows program from a Linux one
        for word in [
            "preflight",
            "work.exists",
            "work.free_kb",
            "home.free_kb",
            ".found",
            ".version",
            ".path",
            "windows-interop",
            "/mnt/",
            "$HOME/.local/bin",
            "git",
            "tmux",
            "-V",
            "claude",
            "codex",
            "--version",
            "df -Pk",
        ] {
            assert!(
                PREFLIGHT_SCRIPT.contains(word),
                "the script never mentions {word:?}"
            );
        }
    }

    // S-VM-9
    // The host is looked up by id in the database; a host that is not there is an error and this computer has no preflight.
    // A host without a work folder is not asked, so nothing is started here.
    #[test]
    fn host_service_preflight_looks_the_host_up() {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        let err = svc.preflight("ssh:nope").unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");

        let local = svc.preflight("local").unwrap();
        assert_eq!(local.reason.as_deref(), Some("local_host"));

        svc.add_ssh("box").unwrap();
        svc.add_docker("ctr").unwrap();
        let utf16: Vec<u8> = "Ubuntu\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        svc.detect_with(Some(utf16)).unwrap();
        for id in ["ssh:box", "docker:ctr", "wsl:Ubuntu"] {
            let got = svc.preflight(id).unwrap();
            assert_eq!(got.reason.as_deref(), Some("no_work_root"), "{id}");
            assert!(!got.ok && !got.reachable, "{id}");
        }
    }
}
