//! Remote exec (S-VM-7, S-VM-8; ARCHITECTURE §13.4; PROTOCOLS "Remote hosts" and its "Consequences for M11 tasks"): the
//! ONE place that turns "run this on that host" into a command line. [`host_argv`] only builds the program and its
//! arguments; the caller starts them through `proc::cmd`. Nothing in this module starts a process.
//!
//! No text of a user, an agent or a database row is ever spliced into a script:
//! - WSL: `wsl.exe -d D --exec <words>`. `--exec` puts no shell between us and the program (PROTOCOLS answer 1: 0 of 28
//!   awkward arguments changed).
//! - Docker: `docker exec [-w C] NAME <words>`. No shell either.
//! - SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -- ALIAS
//!   <command>`. ssh hands what follows the alias to the remote shell as one string, so `<command>` is every word
//!   through [`sh_quote`], joined by spaces. The login shell of the host must be a POSIX one (sh, bash, dash, zsh): a
//!   word with a backslash is refused.
//!
//! Two more builders serve the ports of a host (M11-T19, S-VM-12) and check a row the same way: [`ssh_forward_argv`] (an
//! `ssh -L` that binds 127.0.0.1 only) and [`docker_port_argv`] (`docker port NAME`). Neither has a shell word.

use std::ffi::OsString;
use std::path::PathBuf;

use super::{valid_target, valid_work_root};
use crate::model::{Host, HostKind};
use crate::{CoreError, Result};

/// The shell text that makes a work folder a requirement, for the hosts that have no working-directory option that
/// fails: WSL (`--cd` to a missing folder is no error, the program runs in `/` and wsl.exe exits 0; PROTOCOLS answer 1,
/// trap 1) and SSH (it has none). It is the text PROTOCOLS "Consequences for M11 tasks" (T15) tested, and a constant:
/// the folder is `$1` of the script, the program and its arguments follow it, so no user text is part of the script. A
/// folder that is not there ends the command with exit code 97 and nothing runs.
const CWD_GUARD: &str = r#"cd -- "$1" || exit 97; shift; exec "$@""#;

/// `s` as one word for a POSIX shell: `'`, then `s` with every `'` replaced by `'\''`, then `'`. Inside single quotes a
/// shell reads nothing but the closing quote, so `$`, backticks, `;`, `\`, a newline and the rest stay text (the 33 rows
/// of `fixtures/protocol/remote/exec-arg-table.tsv` round-trip through `sh -c` in dash and bash). A NUL byte cannot be
/// quoted: [`host_argv`] refuses one before it quotes anything. The reading above is that of a POSIX shell; fish and csh
/// read a backslash inside single quotes as an escape, which is why [`host_argv`] refuses a backslash for ssh.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// A refusal. The text is fixed: it never repeats what was refused, which may hold a control character.
fn refuse(why: &str) -> CoreError {
    CoreError::Invalid(format!("not run on this host: {why}"))
}

/// A distro, SSH alias or container name, checked again: [`valid_target`], and no `@-` anywhere (after the `@` of
/// `user@host` ssh reads the host, and `a@-oProxyCommand=x` would make it an option). A stored row is not trusted
/// (`host_from_row` checks nothing), and a name is never taken from the id.
fn plain_name(name: Option<&str>) -> Result<&str> {
    name.filter(|n| valid_target(n) && !n.contains("@-"))
        .ok_or_else(|| refuse("the host has no valid name"))
}

/// The program and arguments that run `program args...` on `host`, in `cwd` when one is given; start them through
/// `proc::cmd`. Nothing is started here, and `wsl.exe -d` BOOTS a stopped distro: the caller decides when it may ask.
///
/// Everything is checked again on EVERY call, because a database row is not trusted and a caller may pass anything:
/// - this computer is not a remote host;
/// - the name (WSL: `distro`; SSH and Docker: `target`, which must be there) passes [`valid_target`] and holds no `@-`;
///   a Docker name holds no `@` at all;
/// - `cwd` is an absolute POSIX path without `..` or a control character (`valid_work_root`);
/// - `program` is not empty and does not start with `-` (the `exec` of a POSIX shell would read it as its own option);
/// - no word holds a NUL byte;
/// - SSH only: no word holds a backslash. The remote shell is the login shell of the host and must be a POSIX one;
///   fish and csh read a backslash inside single quotes as an escape, so the quoting would mean something else there.
///
/// A refusal is `CoreError::Invalid` with a fixed text. Otherwise:
/// - WSL: `wsl.exe -d D --exec <words>`;
/// - Docker: `docker exec [-w C] NAME <words>` (`docker exec -w` fails on a missing folder by itself);
/// - SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -- ALIAS
///   <every word through sh_quote, joined by spaces>`: `--` stands right before the alias, so nothing after it is an
///   option, BatchMode means ssh never prompts, and a link that is silent for 30 s ends ssh with exit code 255.
///
/// `<words>` are `program args...`; with a `cwd` (WSL and SSH) they are `sh -c <CWD_GUARD> sh <cwd> program args...`,
/// where the guard is a constant and `cwd` is only its `$1`: a missing folder ends with exit code 97 and nothing runs.
pub fn host_argv(
    host: &Host,
    cwd: Option<&str>,
    program: &str,
    args: &[&str],
) -> Result<(PathBuf, Vec<OsString>)> {
    if cwd.is_some_and(|cwd| !valid_work_root(cwd)) {
        return Err(refuse("the work folder is not an absolute path"));
    }
    if program.is_empty() || program.starts_with('-') {
        return Err(refuse("the program is empty or starts with a dash"));
    }
    if std::iter::once(program)
        .chain(args.iter().copied())
        .any(|word| word.contains('\0'))
    {
        return Err(refuse("a word of the command holds a NUL byte"));
    }
    let mut words: Vec<&str> = Vec::with_capacity(args.len() + 6);
    if let Some(cwd) = cwd.filter(|_| host.kind != HostKind::Docker) {
        words.extend(["sh", "-c", CWD_GUARD, "sh", cwd]);
    }
    words.push(program);
    words.extend_from_slice(args);

    let (exe, argv): (&str, Vec<OsString>) = match host.kind {
        HostKind::Local => return Err(refuse("this computer is not a remote host")),
        HostKind::Wsl => {
            let distro = plain_name(host.distro.as_deref())?;
            let argv = ["-d", distro, "--exec"].into_iter().chain(words);
            ("wsl.exe", argv.map(OsString::from).collect())
        }
        HostKind::Docker => {
            let name = plain_name(host.target.as_deref())?;
            if name.contains('@') {
                return Err(refuse("a container name has no '@'"));
            }
            let folder = cwd.into_iter().flat_map(|cwd| ["-w", cwd]);
            let argv = ["exec"]
                .into_iter()
                .chain(folder)
                .chain([name])
                .chain(words);
            ("docker", argv.map(OsString::from).collect())
        }
        HostKind::Ssh => {
            let alias = plain_name(host.target.as_deref())?;
            // ponytail: the remote login shell must be POSIX (sh, bash, dash, zsh), the only ones that were tried
            // (PROTOCOLS "Remote hosts" answer 1). fish and csh read a backslash inside single quotes as an escape,
            // so a word with a backslash is refused (fail closed) rather than quoted; csh has other rules (`!`, a
            // newline inside quotes) that are not handled. Add a per-host shell setting only if someone's login shell
            // is one of them.
            if words.iter().any(|word| word.contains('\\')) {
                return Err(refuse(
                    "an ssh command holds no backslash (the login shell must be POSIX)",
                ));
            }
            let command = words.iter().map(|word| sh_quote(word)).collect::<Vec<_>>();
            let argv = [
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=8",
                "-o",
                "ServerAliveInterval=10",
                "-o",
                "ServerAliveCountMax=3",
                "--",
                alias,
            ];
            let argv = argv.into_iter().map(OsString::from);
            (
                "ssh.exe",
                argv.chain([OsString::from(command.join(" "))]).collect(),
            )
        }
    };
    Ok((PathBuf::from(exe), argv))
}

/// The program and arguments of the ssh process that carries port `remote` of an SSH host to port `local` of this
/// computer (S-VM-12): `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3
/// -o ExitOnForwardFailure=yes -N -L 127.0.0.1:<local>:127.0.0.1:<remote> -- ALIAS`. Nothing is started here (like
/// [`host_argv`]); the caller starts it through `proc::cmd`, inside a job.
///
/// The forward is for this computer ONLY:
/// - both ends are the literal `127.0.0.1`: an explicit bind address wins over the user's `GatewayPorts` (ssh(1), `-L`), so
///   no other machine can reach the port. Never `-g`, never `GatewayPorts`, never `0.0.0.0`, `*` or `localhost` (a name that
///   a hosts file or a resolver can send elsewhere);
/// - a port is 1 to 65535: `0` asks ssh to pick one and prints it, which nobody here reads;
/// - the first four options are those of [`host_argv`] (BatchMode: never a prompt; a link silent for 30 s ends ssh), then
///   `ExitOnForwardFailure=yes` (ssh ends when the local port is taken instead of running with no forward) and `-N` (no
///   remote command);
/// - the row is checked again like in [`host_argv`]: only an SSH host, its `target` (never the id) through [`plain_name`],
///   and `--` stands right before the alias.
///
/// ponytail: the remote end is `127.0.0.1`, so a service that listens on `[::1]` only is not reached; add a `[::1]` remote
/// end only if someone has such a service. NOT PROVED: no `ssh -L` was run (PROTOCOLS "Remote hosts" answer 7).
pub fn ssh_forward_argv(host: &Host, local: u16, remote: u16) -> Result<(PathBuf, Vec<OsString>)> {
    if host.kind != HostKind::Ssh {
        return Err(refuse("only an ssh host is forwarded"));
    }
    if local == 0 || remote == 0 {
        return Err(refuse("a port is 1 to 65535"));
    }
    let alias = plain_name(host.target.as_deref())?;
    let spec = format!("127.0.0.1:{local}:127.0.0.1:{remote}");
    let argv = [
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=8",
        "-o",
        "ServerAliveInterval=10",
        "-o",
        "ServerAliveCountMax=3",
        "-o",
        "ExitOnForwardFailure=yes",
        "-N",
        "-L",
        &spec,
        "--",
        alias,
    ];
    let argv = argv.into_iter().map(OsString::from).collect();
    Ok((PathBuf::from("ssh.exe"), argv))
}

/// The program and arguments that list the published ports of a Docker container (S-VM-12): `docker port NAME`. The name
/// is checked again like the one of `docker exec` in [`host_argv`] (only a Docker host, its `target`, [`plain_name`] and no
/// `@`), so it cannot be a docker option. NOT PROVED: Docker is not installed on the machine of the spike (PROTOCOLS "Remote
/// hosts" answer 6); the form is the documented one.
pub fn docker_port_argv(host: &Host) -> Result<(PathBuf, Vec<OsString>)> {
    if host.kind != HostKind::Docker {
        return Err(refuse("only a container has published ports"));
    }
    let name = plain_name(host.target.as_deref())?;
    if name.contains('@') {
        return Err(refuse("a container name has no '@'"));
    }
    Ok((
        PathBuf::from("docker"),
        ["port", name].into_iter().map(OsString::from).collect(),
    ))
}

/// Host rows of every remote kind, in the shape `HostService` stores them, and the table of awkward arguments (for
/// the tests of this module, `monitor::remote` and `monitor::service`).
#[cfg(test)]
pub(crate) mod rows {
    use std::path::Path;

    use crate::model::{Host, HostKind};

    /// `(name, argument, sh_quote(argument))` for every row of the table that was measured through `sh -c` in dash and
    /// bash (PROTOCOLS "Remote hosts" answer 1 and "Consequences for M11 tasks", T15). The table writes the 3000
    /// character row as `x*3000`.
    pub(crate) fn table() -> Vec<(String, String, String)> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote/exec-arg-table.tsv");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let rows: Vec<_> = text
            .lines()
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let cols: Vec<&str> = line.split('\t').collect();
                assert_eq!(cols.len(), 3, "{line}");
                let json = |col: &str| -> String {
                    let text: String =
                        serde_json::from_str(col).unwrap_or_else(|e| panic!("{col}: {e}"));
                    text.replace("x*3000", &"x".repeat(3000))
                };
                (cols[0].to_string(), json(cols[1]), json(cols[2]))
            })
            .collect();
        assert_eq!(rows.len(), 33, "the table has 33 rows");
        rows
    }

    pub(crate) fn wsl(distro: &str) -> Host {
        Host {
            id: format!("wsl:{distro}"),
            kind: HostKind::Wsl,
            name: distro.into(),
            distro: Some(distro.into()),
            enabled: true,
            target: None,
            work_root: None,
        }
    }

    pub(crate) fn ssh(alias: &str) -> Host {
        Host {
            id: format!("ssh:{alias}"),
            kind: HostKind::Ssh,
            name: alias.into(),
            distro: None,
            enabled: true,
            target: Some(alias.into()),
            work_root: None,
        }
    }

    pub(crate) fn docker(name: &str) -> Host {
        Host {
            id: format!("docker:{name}"),
            kind: HostKind::Docker,
            name: name.into(),
            distro: None,
            enabled: true,
            target: Some(name.into()),
            work_root: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use super::rows::{docker, ssh, table, wsl};
    use super::*;
    use crate::proc;

    /// The guard as PROTOCOLS documents it: a second copy, so that an edit of the constant breaks a test.
    const DOCUMENTED_GUARD: &str = r#"cd -- "$1" || exit 97; shift; exec "$@""#;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    /// The words a POSIX shell makes of `line`, for a line that only [`sh_quote`] writes: words made of `'...'` pieces
    /// and `\'`, separated by spaces. Anything else outside the quotes is something a shell would act on: it panics.
    fn sh_words(line: &str) -> Vec<String> {
        let (mut words, mut word, mut started, mut quoted) =
            (Vec::new(), String::new(), false, false);
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match (quoted, c) {
                (true, '\'') => quoted = false,
                (true, c) => word.push(c),
                (false, '\'') => (quoted, started) = (true, true),
                (false, '\\') => {
                    assert_eq!(chars.next(), Some('\''), "only a quote is ever escaped");
                    word.push('\'');
                    started = true;
                }
                (false, ' ') => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                (false, c) => panic!("{c:?} outside quotes: a shell would act on it in {line:?}"),
            }
        }
        assert!(!quoted, "a quote is left open in {line:?}");
        if started {
            words.push(word);
        }
        words
    }

    /// What `proc::cmd` makes of a program and its arguments, read back without starting anything.
    fn through_cmd(program: &Path, args: &[OsString]) -> (PathBuf, Vec<OsString>) {
        let mut command = proc::cmd(program);
        command.args(args);
        (
            PathBuf::from(command.get_program()),
            command.get_args().map(OsString::from).collect(),
        )
    }

    /// The refusal `result` must be: an `Invalid` error that says nothing about what was refused (it may hold a control
    /// character) and is not the red stub.
    fn assert_refused(result: Result<(PathBuf, Vec<OsString>)>, what: &str, input: &str) -> String {
        let Err(CoreError::Invalid(text)) = result else {
            panic!("{what}: expected an Invalid error");
        };
        assert!(!text.contains("not implemented"), "{what}: {text}");
        assert!(
            !text.chars().any(char::is_control) && (input.is_empty() || !text.contains(input)),
            "{what}: the error repeats the input: {text:?}"
        );
        text
    }

    // S-VM-8
    // The documented transform, row by row, and through an independent reader of the quoting: whatever the argument
    // holds, a shell sees one word that is exactly the argument.
    #[test]
    fn sh_quote_injection_table() {
        for (name, arg, quoted) in table() {
            assert_eq!(sh_quote(&arg), quoted, "{name}");
            assert_eq!(
                sh_words(&sh_quote(&arg)),
                std::slice::from_ref(&arg),
                "{name}"
            );
            let line = format!("{} {} {}", sh_quote("a"), sh_quote(&arg), sh_quote("b"));
            assert_eq!(sh_words(&line), ["a", arg.as_str(), "b"], "{name}");
        }
        assert_eq!(sh_quote("'"), r"''\'''");
        assert_eq!(sh_quote(""), "''");
        // what a shell would otherwise run stays inside the quotes
        assert_eq!(sh_quote("'; id #"), r"''\''; id #'");
    }

    // S-VM-8
    // WSL: `--exec` and no shell of ours. The one shell text is the constant guard; every user word is an argv item of
    // its own (PROTOCOLS answer 1: 0 of 28 changed, here the whole table through `proc::cmd`, no process started).
    #[test]
    fn wsl_uses_exec_no_shell() {
        assert_eq!(CWD_GUARD, DOCUMENTED_GUARD);
        let host = wsl("Ubuntu-22.04");
        for (name, arg, _) in table() {
            let (program, argv) =
                host_argv(&host, Some("/srv/w"), "printf", &["[%s]", &arg]).unwrap();
            assert_eq!(program, Path::new("wsl.exe"), "{name}");
            let want = os(&[
                "-d",
                "Ubuntu-22.04",
                "--exec",
                "sh",
                "-c",
                DOCUMENTED_GUARD,
                "sh",
                "/srv/w",
                "printf",
                "[%s]",
                &arg,
            ]);
            assert_eq!(
                argv, want,
                "{name}: the folder is an argument of the guard, never part of it"
            );
            assert_eq!(
                through_cmd(&program, &argv),
                (program.clone(), argv.clone()),
                "{name}"
            );

            // without a folder there is no shell at all
            let (program, argv) = host_argv(&host, None, "printf", &["[%s]", &arg]).unwrap();
            let want = os(&["-d", "Ubuntu-22.04", "--exec", "printf", "[%s]", &arg]);
            assert_eq!(argv, want, "{name}");
            assert_eq!(
                through_cmd(&program, &argv),
                (program.clone(), argv.clone()),
                "{name}"
            );
        }
        // a folder with a quote, a dollar and a space in it is still only `$1`
        let (_, argv) = host_argv(&host, Some("/srv/it's $HOME;id"), "true", &[]).unwrap();
        assert_eq!(argv[5], DOCUMENTED_GUARD);
        assert_eq!(argv[7], "/srv/it's $HOME;id");
        assert_eq!(argv.len(), 9);
        // the probe's shape: the program is `sh` and the script is one argument
        let (_, argv) =
            host_argv(&host, None, "sh", &["-c", "echo \"$1\"\nls", "sh", "10"]).unwrap();
        assert_eq!(
            argv,
            os(&[
                "-d",
                "Ubuntu-22.04",
                "--exec",
                "sh",
                "-c",
                "echo \"$1\"\nls",
                "sh",
                "10"
            ])
        );
    }

    // S-VM-7
    // `--` stands right before the alias and no `-o` follows it; BatchMode means no prompt, ever; a link that says
    // nothing for 30 s (3 keepalives, 10 s apart) ends ssh with exit code 255.
    #[test]
    fn ssh_batchmode_and_double_dash() {
        for alias in ["build-box", "user@build-box.lan", "0", "a@b"] {
            for cwd in [None, Some("/srv/w x")] {
                let (program, argv) =
                    host_argv(&ssh(alias), cwd, "git", &["status", "--porcelain=v2"]).unwrap();
                assert_eq!(program, Path::new("ssh.exe"));
                let argv: Vec<&str> = argv.iter().map(|a| a.to_str().unwrap()).collect();
                let dashes = argv.iter().position(|a| *a == "--").expect("a `--`");
                assert_eq!(
                    argv[..dashes],
                    [
                        "-o",
                        "BatchMode=yes",
                        "-o",
                        "ConnectTimeout=8",
                        "-o",
                        "ServerAliveInterval=10",
                        "-o",
                        "ServerAliveCountMax=3"
                    ]
                );
                assert_eq!(argv[dashes + 1], alias, "`--` immediately before the alias");
                assert_eq!(
                    argv.len(),
                    dashes + 3,
                    "after the alias: one remote command, nothing else"
                );
                assert!(!argv[dashes..].contains(&"-o"), "no option after `--`");
                assert_eq!(argv.iter().filter(|a| **a == "--").count(), 1);
                assert_eq!(argv.iter().filter(|a| **a == alias).count(), 1);
                let remote = argv[dashes + 2];
                match cwd {
                    None => assert_eq!(remote, "'git' 'status' '--porcelain=v2'"),
                    Some(_) => assert_eq!(
                        sh_words(remote),
                        [
                            "sh",
                            "-c",
                            DOCUMENTED_GUARD,
                            "sh",
                            "/srv/w x",
                            "git",
                            "status",
                            "--porcelain=v2"
                        ]
                    ),
                }
            }
        }
        // an alias that ssh would read as an option never gets near a command line
        for bad in [
            "-oProxyCommand=x",
            "-o",
            "--",
            "a@-oProxyCommand=x",
            "a@-",
            "x@-y@z",
        ] {
            let mut host = ssh("box");
            host.target = Some(bad.into());
            assert_refused(host_argv(&host, None, "true", &[]), "ssh target", bad);
        }
    }

    // S-VM-8
    // The remote command of the table: a POSIX shell splits it into exactly the words that were given. The four rows
    // with a backslash are not here, they are refused (`ssh_refuses_a_backslash`).
    #[test]
    fn ssh_command_words_roundtrip_the_table() {
        let host = ssh("box");
        let mut checked = 0;
        for (name, arg, _) in table() {
            if arg.contains('\\') {
                continue;
            }
            for cwd in [None, Some("/srv/w")] {
                let (program, argv) = host_argv(&host, cwd, "printf", &["[%s]", &arg]).unwrap();
                assert_eq!(
                    through_cmd(&program, &argv),
                    (program.clone(), argv.clone()),
                    "{name}"
                );
                assert_eq!(
                    argv.len(),
                    11,
                    "{name}: the remote command is ONE argument, after the alias"
                );
                let remote = argv[10].to_str().unwrap();
                let mut want: Vec<&str> = Vec::new();
                if let Some(folder) = cwd {
                    want.extend(["sh", "-c", DOCUMENTED_GUARD, "sh", folder]);
                }
                want.extend(["printf", "[%s]", &arg]);
                assert_eq!(sh_words(remote), want, "{name}");
                checked += 1;
            }
        }
        assert_eq!(
            checked,
            2 * 29,
            "29 rows without a backslash, two ways each"
        );
    }

    // S-VM-8
    // ssh hands the remote command to the LOGIN SHELL of the host. Inside single quotes sh, bash, dash and zsh read a
    // backslash as itself; fish and csh read it as an escape. An SSH host must have a POSIX login shell, and a word
    // with a backslash is refused (fail closed) instead of being quoted in a way that another shell would read
    // differently. WSL and Docker have no shell of ours: for them a backslash is an ordinary character.
    #[test]
    fn ssh_refuses_a_backslash() {
        let host = ssh("box");
        let slashed: Vec<_> = table()
            .into_iter()
            .filter(|(_, arg, _)| arg.contains('\\'))
            .collect();
        assert_eq!(slashed.len(), 4, "four rows of the table hold a backslash");
        let mut texts = Vec::new();
        for (name, arg, _) in &slashed {
            for cwd in [None, Some("/srv/w")] {
                let result = host_argv(&host, cwd, "printf", &["[%s]", arg]);
                texts.push(assert_refused(result, name, arg));
            }
        }
        // any word of the command: the program, an argument at the end, the work folder
        for (what, result, input) in [
            ("program", host_argv(&host, None, "a\\b", &[]), "a\\b"),
            (
                "last argument",
                host_argv(&host, None, "true", &["ok", "x\\"]),
                "x\\",
            ),
            (
                "folder",
                host_argv(&host, Some("/srv/a\\b"), "true", &[]),
                "a\\b",
            ),
        ] {
            texts.push(assert_refused(result, what, input));
        }
        assert!(
            texts.windows(2).all(|pair| pair[0] == pair[1]),
            "one fixed text, whatever was refused: {texts:?}"
        );
        // no shell of ours on WSL and Docker: the word arrives as it is
        for other in [wsl("Ubuntu"), docker("ctr")] {
            for (name, arg, _) in &slashed {
                let (_, argv) =
                    host_argv(&other, Some("/srv/a\\b"), "printf", &["[%s]", arg]).unwrap();
                assert!(
                    argv.iter().any(|a| a.as_os_str() == OsStr::new(arg)),
                    "{name}"
                );
                assert!(
                    argv.iter()
                        .any(|a| a.as_os_str() == OsStr::new("/srv/a\\b")),
                    "{name}"
                );
            }
        }
        // the same command without a backslash is fine for ssh
        host_argv(&host, Some("/srv/a/b"), "printf", &["[%s]", "a/b"]).unwrap();
    }

    // S-VM-8
    // Docker: `exec`, the native `-w`, the container, the words. No `sh`, no `-c`, no guard.
    #[test]
    fn docker_exec_no_shell() {
        let host = docker("web.1");
        for (name, arg, _) in table() {
            let (program, argv) = host_argv(&host, Some("/srv/w"), "git", &["-C", &arg]).unwrap();
            assert_eq!(program, Path::new("docker"), "{name}");
            assert_eq!(
                argv,
                os(&["exec", "-w", "/srv/w", "web.1", "git", "-C", &arg]),
                "{name}"
            );
            assert_eq!(
                through_cmd(&program, &argv),
                (program.clone(), argv.clone()),
                "{name}"
            );
            let (_, argv) = host_argv(&host, None, "git", &["-C", &arg]).unwrap();
            assert_eq!(
                argv,
                os(&["exec", "web.1", "git", "-C", &arg]),
                "{name}: no `-w` without a folder"
            );
            for shell in ["sh", "bash", "/bin/sh", "-c"] {
                assert!(
                    !argv.iter().any(|a| a.as_os_str() == OsStr::new(shell)),
                    "{name}: {shell}"
                );
            }
        }
        // a container name that is a docker option, or holds an `@`, is no container
        for bad in ["-it", "--privileged", "a@b", "a@-b", ""] {
            let mut host = docker("ctr");
            host.target = Some(bad.into());
            assert_refused(host_argv(&host, None, "true", &[]), "docker target", bad);
        }
    }

    // S-VM-8
    // Every call checks everything again: a stored row is not trusted, a caller may pass anything.
    #[test]
    fn host_argv_revalidates_every_call() {
        let hosts = [wsl("Ubuntu"), ssh("box"), docker("ctr")];
        for host in &hosts {
            host_argv(host, Some("/srv/w"), "true", &["a"]).unwrap();
        }

        // this computer is not a remote host
        let mut local = ssh("box");
        local.kind = HostKind::Local;
        assert_refused(host_argv(&local, None, "true", &[]), "local", "");

        // the target is the target: never derived from the id, and it must be there
        for kind in [HostKind::Ssh, HostKind::Docker] {
            let mut host = if kind == HostKind::Ssh {
                ssh("box")
            } else {
                docker("ctr")
            };
            host.target = None;
            assert_refused(host_argv(&host, None, "true", &[]), "no target", "");
            host.id = "ssh:evil".into();
            host.target = Some("good".into());
            let (_, argv) = host_argv(&host, None, "true", &[]).unwrap();
            assert!(
                !argv.iter().any(|a| a.to_string_lossy().contains("evil")),
                "the id is never used"
            );
            assert!(argv.iter().any(|a| a.to_string_lossy().contains("good")));
        }
        let mut distro = wsl("Ubuntu");
        distro.distro = None;
        assert_refused(host_argv(&distro, None, "true", &[]), "no distro", "Ubuntu");
        distro.distro = Some("Ubuntu".into());
        distro.id = "wsl:Other".into();
        let (_, argv) = host_argv(&distro, None, "true", &[]).unwrap();
        assert_eq!(argv[1], "Ubuntu", "the distro, not the id");

        // a name that fails the target rule, for every kind
        for bad in [
            "",
            "-d",
            "a b",
            "a;b",
            "a|b",
            "a&b",
            "$(id)",
            "`id`",
            "a'b",
            "a\"b",
            "a\nb",
            "a\0b",
            "a/b",
            "a\\b",
            "caf\u{e9}",
            ".a",
            "@a",
        ] {
            for mut host in hosts.clone() {
                match host.kind {
                    HostKind::Wsl => host.distro = Some(bad.into()),
                    _ => host.target = Some(bad.into()),
                }
                assert_refused(host_argv(&host, None, "true", &[]), "bad target", bad);
            }
        }
        assert_refused(
            host_argv(
                &{
                    let mut h = ssh("box");
                    h.target = Some("a".repeat(65));
                    h
                },
                None,
                "true",
                &[],
            ),
            "65 characters",
            &"a".repeat(65),
        );

        // the work folder: the rule of `work_root`
        let long = format!("/{}", "a".repeat(4096));
        for bad in [
            "", "work", "./w", "~", "~/w", "C:\\w", "/", "//", "/.", "/a/../b", "/..", "/a\nb",
            "/a\0b", "/a\tb", &long,
        ] {
            for host in &hosts {
                assert_refused(host_argv(host, Some(bad), "true", &[]), "bad folder", "");
            }
        }

        // the program and its words
        for host in &hosts {
            for bad in ["", "-x", "--exec", "-c"] {
                assert_refused(host_argv(host, None, bad, &[]), "bad program", "");
            }
            assert_refused(
                host_argv(host, None, "zzprog\0x", &[]),
                "NUL in the program",
                "zzprog",
            );
            assert_refused(
                host_argv(host, None, "true", &["ok", "zzarg\0b"]),
                "NUL in an argument",
                "zzarg",
            );
            // a leading dash is fine for an argument, an empty one too
            host_argv(host, None, "true", &["-x", "", "--"]).unwrap();
        }
    }

    // S-VM-12
    // The forward of an SSH host binds the loopback of both ends and nothing else: no `-g`, no wildcard, no `GatewayPorts`,
    // no `localhost` (a name that a hosts file or a resolver can point elsewhere), and one `-L` only. The options before
    // it are those of `host_argv`, so that BatchMode and the keepalives cannot drift apart. No process is started.
    #[test]
    fn forward_binds_loopback_only() {
        let (_, plain) = host_argv(&ssh("box"), None, "true", &[]).unwrap();
        let common = &plain[..8];
        assert_eq!(common[1], "BatchMode=yes");
        assert_eq!(plain[8], "--");

        // (local port, remote port): the ends of the range, and the usual ones
        let ports = [
            (1, 1),
            (8080, 80),
            (49152, 3000),
            (20000, 65535),
            (65535, 22),
        ];
        for alias in [
            "box",
            "user@build-box.lan",
            "0",
            "a@b",
            "a".repeat(64).as_str(),
        ] {
            for (local, remote) in ports {
                let what = format!("{alias} {local}:{remote}");
                let (program, argv) = ssh_forward_argv(&ssh(alias), local, remote).unwrap();
                assert_eq!(program, Path::new("ssh.exe"), "{what}");
                let spec = format!("127.0.0.1:{local}:127.0.0.1:{remote}");
                let mut want = common.to_vec();
                want.extend(os(&[
                    "-o",
                    "ExitOnForwardFailure=yes",
                    "-N",
                    "-L",
                    &spec,
                    "--",
                    alias,
                ]));
                assert_eq!(argv, want, "{what}");
                assert_eq!(
                    through_cmd(&program, &argv),
                    (program.clone(), argv.clone()),
                    "{what}"
                );

                let words: Vec<&str> = argv.iter().map(|a| a.to_str().unwrap()).collect();
                let (head, tail) = words.split_at(words.len() - 2);
                assert_eq!(tail, ["--", alias], "`--` right before the alias: {what}");
                assert_eq!(words.iter().filter(|w| **w == "-L").count(), 1, "{what}");
                assert_eq!(words.iter().filter(|w| **w == "-N").count(), 1, "{what}");
                assert!(head.contains(&"ExitOnForwardFailure=yes"), "{what}");
                assert!(head.contains(&"BatchMode=yes"), "{what}");
                // only the -L spec names an address, and it names the loopback twice
                let spec_at = head.iter().position(|w| *w == spec).unwrap();
                assert_eq!(head[spec_at - 1], "-L", "{what}");
                assert_eq!(spec.matches("127.0.0.1").count(), 2);
                for (at, word) in head.iter().enumerate() {
                    let lower = word.to_ascii_lowercase();
                    for banned in ["0.0.0.0", "*", "localhost", "gatewayports", "::", "["] {
                        assert!(!lower.contains(banned), "{what}: {banned} in {word}");
                    }
                    if at != spec_at {
                        assert!(!word.contains("127.0.0.1"), "{what}: {word}");
                    }
                    // no other forward, no gateway flag, no other option than the five of the line
                    assert!(
                        !["-g", "-R", "-D", "-J", "-W", "-w", "-F", "-A", "-X", "-Y"]
                            .contains(word),
                        "{what}: {word}"
                    );
                }
                let options: Vec<&str> = head
                    .windows(2)
                    .filter(|pair| pair[0] == "-o")
                    .map(|pair| pair[1])
                    .collect();
                assert_eq!(
                    options,
                    [
                        "BatchMode=yes",
                        "ConnectTimeout=8",
                        "ServerAliveInterval=10",
                        "ServerAliveCountMax=3",
                        "ExitOnForwardFailure=yes"
                    ],
                    "{what}"
                );
            }
        }

        // a port is 1 to 65535: 0 is no port, on either end
        for (local, remote) in [(0, 80), (80, 0), (0, 0)] {
            assert_refused(ssh_forward_argv(&ssh("box"), local, remote), "port 0", "");
        }
        // an alias that ssh would read as an option never gets near a command line (the rows of `host_argv`, and more)
        for bad in [
            "-oProxyCommand=x",
            "-o",
            "--",
            "a@-oProxyCommand=x",
            "a@-",
            "x@-y@z",
            "",
            "a b",
            "a;b",
            "a\nb",
            "a\0b",
            "a/b",
            "caf\u{e9}",
            ".a",
            "@a",
        ] {
            let mut host = ssh("box");
            host.target = Some(bad.into());
            assert_refused(ssh_forward_argv(&host, 8080, 80), "forward target", bad);
        }
        let mut host = ssh("box");
        host.target = Some("a".repeat(65));
        assert_refused(ssh_forward_argv(&host, 8080, 80), "65 characters", "aaaa");
        // the alias is the target, never the id, and it must be there
        let mut host = ssh("box");
        host.target = None;
        assert_refused(ssh_forward_argv(&host, 8080, 80), "no target", "");
        host.id = "ssh:evil".into();
        host.target = Some("good".into());
        let (_, argv) = ssh_forward_argv(&host, 8080, 80).unwrap();
        assert_eq!(argv.last().unwrap(), "good");
        assert!(!argv.iter().any(|a| a.to_string_lossy().contains("evil")));
        // only an SSH host is forwarded: a distro, a container and this computer are not
        let mut local = ssh("box");
        local.kind = HostKind::Local;
        for other in [wsl("Ubuntu"), docker("ctr"), local] {
            assert_refused(ssh_forward_argv(&other, 8080, 80), "not ssh", "");
        }
    }

    // S-VM-12
    // `docker port NAME`: the container is the only word of ours. NOT PROVED against a real Docker (none on this machine,
    // PROTOCOLS "Remote hosts" answer 6): the form is the documented one.
    #[test]
    fn docker_port_argv() {
        for name in ["web.1", "a", "my_ctr-2", "0", "a".repeat(64).as_str()] {
            let (program, argv) = super::docker_port_argv(&docker(name)).unwrap();
            assert_eq!(program, Path::new("docker"), "{name}");
            assert_eq!(argv, os(&["port", name]), "{name}");
            assert_eq!(
                through_cmd(&program, &argv),
                (program.clone(), argv.clone()),
                "{name}"
            );
        }
        // a container name that is a docker option, holds an `@` or is no name at all
        for bad in [
            "-it",
            "--privileged",
            "a@b",
            "a@-b",
            "",
            "a b",
            "a;b",
            "a\nb",
            "a\0b",
            ".a",
        ] {
            let mut host = docker("ctr");
            host.target = Some(bad.into());
            assert_refused(super::docker_port_argv(&host), "docker target", bad);
        }
        // the same rule as `docker exec`: what `host_argv` refuses for a container, this refuses too
        let mut host = docker("ctr");
        host.target = Some("a".repeat(65));
        assert_refused(super::docker_port_argv(&host), "65 characters", "aaaa");
        host.target = None;
        assert_refused(super::docker_port_argv(&host), "no target", "");
        host.id = "docker:evil".into();
        host.target = Some("good".into());
        let (_, argv) = super::docker_port_argv(&host).unwrap();
        assert_eq!(argv, os(&["port", "good"]), "the id is never used");
        // only a container is asked
        let mut local = docker("ctr");
        local.kind = HostKind::Local;
        for other in [wsl("Ubuntu"), ssh("box"), local] {
            assert_refused(super::docker_port_argv(&other), "not docker", "");
        }
    }
}
