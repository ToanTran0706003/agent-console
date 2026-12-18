//! Remote exec (S-VM-7, S-VM-8; ARCHITECTURE §13.4; PROTOCOLS "Remote hosts" and its "Consequences for M11 tasks"): the
//! ONE place that turns "run this on that host" into a command line. [`host_argv`] only builds the program and its
//! arguments; the caller starts them through `proc::cmd`. Nothing in this module starts a process.
//!
//! No text of a user, an agent or a database row is ever spliced into a script:
//! - WSL: `wsl.exe -d D --exec <words>`. `--exec` puts no shell between us and the program (PROTOCOLS answer 1: 0 of 28
//!   awkward arguments changed).
//! - Docker: `docker exec [-w C] NAME <words>`. No shell either.
//! - SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3
//!   -o ControlMaster=no -o ControlPath=none -- ALIAS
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

// Shared by the preflight and the tmux/agent guard: continue past a Windows interop hit.
macro_rules! native_tool_lookup {
    () => {
        r#"native_tool() {
    interop=0
    f=$HOME/.local/bin/$1
    if [ -f "$f" ] && [ -x "$f" ]; then
        case "$f" in /mnt/*) interop=windows-interop;; *) return;; esac
    fi
    f=
    rest=$PATH
    while :; do
        dir=${rest%%:*}
        hit=$(PATH="${dir:-.}" command -v "$1" 2>/dev/null)
        case "$hit" in '') ;; /mnt/*) interop=windows-interop;; *) f=$hit; return;; esac
        [ "$rest" != "${rest#*:}" ] || break
        rest=${rest#*:}
    done
}
"#
    };
}
pub(crate) use native_tool_lookup;

/// A refusal. The text is fixed: it never repeats what was refused, which may hold a control character.
fn refuse(why: &str) -> CoreError {
    CoreError::Invalid(format!("not run on this host: {why}"))
}

/// A distro, SSH alias or container name, checked again: [`valid_target`], and no `@-` anywhere (after the `@` of
/// `user@host` ssh reads the host, and `a@-oProxyCommand=x` would make it an option). A stored row is not trusted
/// (`host_from_row` checks nothing), and a name is never taken from the id.
pub(super) fn plain_name(name: Option<&str>) -> Result<&str> {
    name.filter(|n| valid_target(n) && !n.contains("@-"))
        .ok_or_else(|| refuse("the host has no valid name"))
}

fn pinned_algorithms(ep: &crate::model::SshEndpoint) -> Result<&'static str> {
    use super::endpoint::invalid;
    use std::io::Read;
    let mut data = String::new();
    let file = super::sshkey::open_checked(&ep.known_hosts, false).map_err(|_| invalid())?;
    file.take(65537)
        .read_to_string(&mut data)
        .map_err(|_| invalid())?;
    if data.len() > 65536 {
        return Err(invalid());
    }
    let key = if ep.port == 22 {
        ep.address.clone()
    } else {
        format!("[{}]:{}", ep.address, ep.port)
    };
    let mut matched = None;
    for line in data.lines() {
        let mut parts = line.split_ascii_whitespace();
        let (Some(name), Some(kind), Some(blob), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        if blob.len() < 32
            || !blob
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
        {
            return Err(invalid());
        }
        let algorithms = match kind {
            "ssh-ed25519" => "ssh-ed25519",
            "ecdsa-sha2-nistp256" => "ecdsa-sha2-nistp256",
            "ecdsa-sha2-nistp384" => "ecdsa-sha2-nistp384",
            "ecdsa-sha2-nistp521" => "ecdsa-sha2-nistp521",
            "ssh-rsa" => "rsa-sha2-512,rsa-sha2-256",
            _ => return Err(invalid()),
        };
        if name == key && matched.replace(algorithms).is_some() {
            return Err(invalid());
        }
    }
    matched.ok_or_else(invalid)
}

fn ssh_transport(host: &Host, forward_stdin: bool) -> Result<Vec<OsString>> {
    use super::endpoint::{ssh_path, validate};
    validate(host)?;
    let mut args = Vec::new();
    if forward_stdin {
        args.extend(
            [
                "-T",
                "-o",
                "IgnoreUnknown=StdinNull,ForkAfterAuthentication",
                "-o",
                "StdinNull=no",
                "-o",
                "ForkAfterAuthentication=no",
                "-o",
                "PermitLocalCommand=no",
            ]
            .map(OsString::from),
        );
    }
    args.extend(
        [
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=8",
            "-o",
            "ServerAliveInterval=10",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "ControlMaster=no",
            "-o",
            "ControlPath=none",
        ]
        .map(OsString::from),
    );
    if host.ssh_config_route || host.ssh_endpoint.is_some() {
        args.extend(
            ["-o", "StrictHostKeyChecking=yes", "-o", "UpdateHostKeys=no"].map(OsString::from),
        );
    }
    let destination = if let Some(ep) = &host.ssh_endpoint {
        let algorithms = pinned_algorithms(ep)?;
        let trust = ssh_path(&ep.known_hosts)?;
        if let Some(path) = &ep.key_path {
            args.extend(["-F", "none", "-o", "IdentitiesOnly=yes", "-i"].map(OsString::from));
            args.push(ssh_path(path)?.into());
        } else {
            // Keep alias identity selection, but never let config redirect the saved endpoint.
            args.extend(
                [
                    "-o",
                    "ProxyCommand=none",
                    "-o",
                    "ProxyJump=none",
                    "-o",
                    "CanonicalizeHostname=no",
                    "-o",
                    "KnownHostsCommand=none",
                    "-o",
                    "PermitLocalCommand=no",
                    "-o",
                ]
                .map(OsString::from),
            );
            args.push(format!("HostName={}", ep.address).into());
            args.push("-o".into());
            args.push(
                format!(
                    "HostKeyAlias={}",
                    if ep.port == 22 {
                        ep.address.clone()
                    } else {
                        format!("[{}]:{}", ep.address, ep.port)
                    }
                )
                .into(),
            );
        }
        args.extend(
            [
                "-p",
                &ep.port.to_string(),
                "-l",
                &ep.user,
                "-o",
                "PreferredAuthentications=publickey",
                "-o",
                "PubkeyAuthentication=yes",
                "-o",
                "GlobalKnownHostsFile=none",
                "-o",
                "VerifyHostKeyDNS=no",
                "-o",
            ]
            .map(OsString::from),
        );
        args.push(format!("UserKnownHostsFile=\"{trust}\"").into());
        args.push("-o".into());
        args.push(format!("HostKeyAlgorithms={algorithms}").into());
        host.target.as_deref().unwrap_or(&ep.address)
    } else {
        plain_name(host.target.as_deref())?
    };
    args.extend(["--", destination].map(OsString::from));
    Ok(args)
}

/// A Docker container name, checked again: [`plain_name`], and no `@` at all (the one rule of a container that a distro and
/// an alias do not have: `user@host` is an alias, a container has no user).
fn container_name(name: Option<&str>) -> Result<&str> {
    let name = plain_name(name)?;
    if name.contains('@') {
        return Err(refuse("a container name has no '@'"));
    }
    Ok(name)
}

/// What a remote host is called to the tool that reaches it: the distro of a WSL host, the alias of an SSH host, the name of
/// a Docker container, checked again like [`host_argv`] checks them (a stored row is not trusted, and the name is never taken
/// from the id). This computer has none. For callers that build a name into something other than an argument list (M11-T20:
/// the authority of a VS Code Remote URI); the argument lists of this module have their own arms.
pub(crate) fn remote_name(host: &Host) -> Result<&str> {
    match host.kind {
        HostKind::Local => Err(refuse("this computer is not a remote host")),
        HostKind::Wsl => plain_name(host.distro.as_deref()),
        HostKind::Ssh => plain_name(host.target.as_deref()),
        HostKind::Docker => container_name(host.target.as_deref()),
    }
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
/// - SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3
///   -o ControlMaster=no -o ControlPath=none -- ALIAS
///   <every word through sh_quote, joined by spaces>`: `--` stands right before the alias, so nothing after it is an
///   option, BatchMode means ssh never prompts, and a link that is silent for 30 s ends ssh with exit code 255.
///   The two control options keep the connection owned by the subprocess the app supervises.
///
/// `<words>` are `program args...`; with a `cwd` (WSL and SSH) they are `sh -c <CWD_GUARD> sh <cwd> program args...`,
/// where the guard is a constant and `cwd` is only its `$1`: a missing folder ends with exit code 97 and nothing runs.
pub fn host_argv(
    host: &Host,
    cwd: Option<&str>,
    program: &str,
    args: &[&str],
) -> Result<(PathBuf, Vec<OsString>)> {
    host_argv_inner(host, cwd, program, args, false)
}

/// Attaches raw stdin for the guarded commit; the caller still owns the pipe and admission.
pub(crate) fn host_argv_with_stdin(
    host: &Host,
    program: &str,
    args: &[&str],
) -> Result<(PathBuf, Vec<OsString>)> {
    host_argv_inner(host, None, program, args, true)
}

fn host_argv_inner(
    host: &Host,
    cwd: Option<&str>,
    program: &str,
    args: &[&str],
    forward_stdin: bool,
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
            let name = container_name(host.target.as_deref())?;
            let folder = cwd.into_iter().flat_map(|cwd| ["-w", cwd]);
            let argv = ["exec"]
                .into_iter()
                .chain(forward_stdin.then_some("-i"))
                .chain(folder)
                .chain([name])
                .chain(words);
            ("docker", argv.map(OsString::from).collect())
        }
        HostKind::Ssh => {
            let mut argv = ssh_transport(host, forward_stdin)?;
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
            argv.push(command.join(" ").into());
            ("ssh.exe", argv)
        }
    };
    Ok((PathBuf::from(exe), argv))
}

/// The login shell of a WSL terminal tab (M27-T08b), as the reference app starts one (reference:
/// `shared/shell/wsl/wsl-login-shell-command.ts:56-64,110`): the shell of the user's passwd entry, else `$SHELL`, else bash,
/// else sh, as a login shell. A constant: the folder is the guard's `$1`, never part of this text.
/// ponytail: no history file, shell-ready wrappers or `PATH` addition of the reference's setup (`shell-args.ts:113-116`).
pub(crate) const LOGIN_SHELL: &str = r#"s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7); if [ -z "$s" ] || [ ! -x "$s" ]; then s="${SHELL:-/bin/bash}"; fi; if [ -z "$s" ] || [ ! -x "$s" ]; then s=/bin/sh; fi; exec "$s" -l"#;

/// The program and arguments of a terminal tab's shell in the WSL folder `cwd` (M27-T08b, S-SH-4): `wsl.exe -d D --exec sh -c
/// <CWD_GUARD> sh <cwd> sh -c <LOGIN_SHELL>`, the user's login shell in that folder; a folder that is not there ends it with
/// exit code 97. Built and checked by [`host_argv`] like every other command; a host that is not WSL is refused. Nothing is
/// started here, and `wsl.exe -d` BOOTS a stopped distro: the caller asks first.
pub fn wsl_terminal_argv(host: &Host, cwd: &str) -> Result<(PathBuf, Vec<OsString>)> {
    if host.kind != HostKind::Wsl {
        return Err(refuse("only a WSL distro runs a terminal tab"));
    }
    host_argv(host, Some(cwd), "sh", &["-c", LOGIN_SHELL])
}

/// The program and arguments of the ssh process that carries port `remote` of an SSH host to port `local` of this
/// computer (S-VM-12): `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3
/// -o ExitOnForwardFailure=yes -o ControlMaster=no -o ControlPath=none -N -L 127.0.0.1:<local>:127.0.0.1:<remote> --
/// ALIAS`. Nothing is started here (like [`host_argv`]); the caller starts it through `proc::cmd`, inside a job.
///
/// The forward is for this computer ONLY:
/// - both ends are the literal `127.0.0.1`: an explicit bind address wins over the user's `GatewayPorts` (ssh(1), `-L`), so
///   no other machine can reach the port. Never `-g`, never `GatewayPorts`, never `0.0.0.0`, `*` or `localhost` (a name that
///   a hosts file or a resolver can send elsewhere);
/// - a port is 1 to 65535: `0` asks ssh to pick one and prints it, which nobody here reads;
/// - the first four options are those of [`host_argv`] (BatchMode: never a prompt; a link silent for 30 s ends ssh), then
///   `ExitOnForwardFailure=yes` (ssh ends when the local port is taken instead of running with no forward) and `-N` (no
///   remote command);
/// - `ControlMaster=no` and `ControlPath=none` make this ssh a connection of its own. With a `ControlMaster` or
///   `ControlPersist` in the user's config it would be a client of a master, the forward would live in that master, and
///   ending this process (the job, the end of the app) would not end the forward. Never `ClearAllForwardings`: it clears
///   the `-L` of the command line too;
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
    let mut argv = ssh_transport(host, false)?;
    let spec = format!("127.0.0.1:{local}:127.0.0.1:{remote}");
    // Preserve the established option order for configured aliases.
    argv.splice(8..8, ["-o", "ExitOnForwardFailure=yes"].map(OsString::from));
    let end = argv.len() - 2;
    argv.splice(end..end, ["-N", "-L", &spec].map(OsString::from));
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
    let name = container_name(host.target.as_deref())?;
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
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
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
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: Some(false),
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
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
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

    #[test]
    fn native_tool_lookup_walks_past_windows_interop() {
        let home = tempfile::tempdir().unwrap();
        let output = crate::hosts::conversation::tests::run_sh(
            home.path(),
            r#"
eval "$T_LOOKUP"
command() {
    case "$PATH" in
        /mnt/c/fixture) printf '/mnt/c/fixture/%s' "$2";;
        '/fixture/native bin') printf '/fixture/native bin/%s' "$2";;
    esac
}
PATH='/mnt/c/fixture:/fixture/native bin'
native_tool claude
printf '%s|%s\n' "$f" "$interop"
PATH=/mnt/c/fixture
native_tool claude
printf '%s|%s\n' "$f" "$interop"
"#,
            &[("T_LOOKUP", native_tool_lookup!())],
        );
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "/fixture/native bin/claude|windows-interop\n|windows-interop\n"
        );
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

    #[test]
    fn commit_transports_forward_stdin_without_a_terminal() {
        let args = ["commit", "-F", "-"];
        let (program, argv) = host_argv_with_stdin(&docker("box"), "git", &args).unwrap();
        assert_eq!(program, Path::new("docker"));
        assert_eq!(argv, os(&["exec", "-i", "box", "git", "commit", "-F", "-"]));

        let host = wsl("Distro");
        assert_eq!(
            host_argv_with_stdin(&host, "git", &args).unwrap(),
            host_argv(&host, None, "git", &args).unwrap()
        );

        let host = ssh("example");
        let (program, argv) = host_argv_with_stdin(&host, "git", &args).unwrap();
        assert_eq!(program, Path::new("ssh.exe"));
        assert_eq!(
            argv[..9],
            os(&[
                "-T",
                "-o",
                "IgnoreUnknown=StdinNull,ForkAfterAuthentication",
                "-o",
                "StdinNull=no",
                "-o",
                "ForkAfterAuthentication=no",
                "-o",
                "PermitLocalCommand=no"
            ])
        );
        assert_eq!(argv[9..], host_argv(&host, None, "git", &args).unwrap().1);
    }

    // S-VM-7
    // `--` stands right before the alias and no `-o` follows it; BatchMode means no prompt, ever; a link that says
    // nothing for 30 s (3 keepalives, 10 s apart) ends ssh with exit code 255.
    #[test]
    fn ssh_checked_transport_never_downgrades_or_follows_an_alternate_route() {
        let mut host = ssh("fixture");
        host.id = "ssh:direct:38b41b84-90ce-4dd9-82c5-3008f08e4531".into();
        assert!(
            host_argv(&host, None, "true", &[]).is_err(),
            "direct id cannot fall back to an alias"
        );
        assert!(ssh_forward_argv(&host, 1, 2).is_err());
        host.target = None;
        assert!(host_argv(&host, None, "true", &[]).is_err());
    }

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
                        "ServerAliveCountMax=3",
                        "-o",
                        "ControlMaster=no",
                        "-o",
                        "ControlPath=none"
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
                let dashes = argv.iter().position(|arg| arg == "--").unwrap();
                let [alias, remote] = &argv[dashes + 1..] else {
                    panic!("{name}: expected the alias and one remote command argument");
                };
                assert_eq!(alias, "box");
                let remote = remote.to_str().unwrap();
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

    /// The login-shell script of a WSL terminal tab, as the plan documents it: a second copy, so that an edit of the constant
    /// breaks a test. The shell of the user's passwd entry, else `$SHELL`, else bash, else sh, started as a login shell.
    const DOCUMENTED_LOGIN_SHELL: &str = r#"s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7); if [ -z "$s" ] || [ ! -x "$s" ]; then s="${SHELL:-/bin/bash}"; fi; if [ -z "$s" ] || [ ! -x "$s" ]; then s=/bin/sh; fi; exec "$s" -l"#;

    // S-SH-4 (M27-T08b): a WSL terminal tab is `wsl.exe -d <distro> --exec`, the constant guard with the folder as its `$1`,
    // then the constant login-shell script; no user text in either script
    #[test]
    fn wsl_terminal_argv_runs_the_login_shell_in_the_folder() {
        let folder = "/home/demo/work/ac-wt-0190a2b4";
        let (program, argv) = wsl_terminal_argv(&wsl("Ubuntu-24.04"), folder).unwrap();
        assert_eq!(program, Path::new("wsl.exe"));
        assert_eq!(
            argv,
            os(&[
                "-d",
                "Ubuntu-24.04",
                "--exec",
                "sh",
                "-c",
                DOCUMENTED_GUARD,
                "sh",
                folder,
                "sh",
                "-c",
                DOCUMENTED_LOGIN_SHELL,
            ])
        );
        assert_eq!(
            through_cmd(&program, &argv),
            (program.clone(), argv.clone())
        );
        // the distro, never the id
        let mut host = wsl("Ubuntu");
        host.id = "wsl:Other".into();
        let (_, argv) = wsl_terminal_argv(&host, folder).unwrap();
        assert_eq!(argv[1], "Ubuntu");
    }

    // S-SH-4 (M27-T08b): whatever the folder holds, it is one argv word, the guard's `$1`, and never part of a script
    #[test]
    fn wsl_terminal_argv_keeps_odd_folders_as_one_word() {
        for folder in [
            "/srv/a b",
            "/srv/it's",
            "/srv/$HOME",
            "/srv/a;id",
            "/srv/`id`",
            "/srv/it's $HOME;id `x` \"q\"",
        ] {
            let (_, argv) = wsl_terminal_argv(&wsl("Ubuntu"), folder).unwrap();
            assert_eq!(argv.len(), 11, "{folder}");
            assert_eq!(argv[5], DOCUMENTED_GUARD, "{folder}");
            assert_eq!(argv[7], folder, "{folder}");
            assert_eq!(argv[10], DOCUMENTED_LOGIN_SHELL, "{folder}");
            assert_eq!(
                argv.iter()
                    .filter(|a| a.as_os_str() == OsStr::new(folder))
                    .count(),
                1,
                "{folder}"
            );
        }
    }

    // S-SH-4 (M27-T08b): a folder that is not an absolute POSIX path (a relative one, one that a program would read as an
    // option, a Windows one, `..`), a distro that is no name, and any host but WSL are refused with a fixed text
    #[test]
    fn wsl_terminal_argv_refuses_a_relative_folder_a_dash_and_other_hosts() {
        for bad in [
            "", "work", "./w", "-l", "--exec", "~", "C:\\w", "/", "/a/../b", "/a\nb", "/a\0b",
        ] {
            assert_refused(wsl_terminal_argv(&wsl("Ubuntu"), bad), "bad folder", "");
        }
        for bad in ["-d", "--exec", "a b", "a;b", ""] {
            let mut host = wsl("Ubuntu");
            host.distro = Some(bad.into());
            assert_refused(wsl_terminal_argv(&host, "/srv/w"), "bad distro", bad);
        }
        let mut no_distro = wsl("Ubuntu");
        no_distro.distro = None;
        assert_refused(wsl_terminal_argv(&no_distro, "/srv/w"), "no distro", "");
        let mut local = wsl("Ubuntu");
        local.kind = HostKind::Local;
        for other in [ssh("box"), docker("ctr"), local] {
            assert_refused(wsl_terminal_argv(&other, "/srv/w"), "not wsl", "");
        }
    }

    // S-VM-12
    // The forward of an SSH host binds the loopback of both ends and nothing else: no `-g`, no wildcard, no `GatewayPorts`,
    // no `localhost` (a name that a hosts file or a resolver can point elsewhere), and one `-L` only. The options before
    // it are those of `host_argv`, so that BatchMode and the keepalives cannot drift apart. `ControlMaster=no` and
    // `ControlPath=none` keep a user's ControlMaster from making this ssh a client of a master that outlives the job. No
    // process is started.
    #[test]
    fn forward_binds_loopback_only() {
        let (_, plain) = host_argv(&ssh("box"), None, "true", &[]).unwrap();
        let dashes = plain.iter().position(|arg| arg == "--").unwrap();
        let (common, own_connection) = plain[..dashes].split_at(8);
        assert_eq!(common[1], "BatchMode=yes");

        // an alias and a `user@host`; the ends of the range, and a usual pair
        for alias in ["box", "user@build-box.lan"] {
            for (local, remote) in [(1, 65535), (8080, 80), (65535, 1)] {
                let what = format!("{alias} {local}:{remote}");
                let (program, argv) = ssh_forward_argv(&ssh(alias), local, remote).unwrap();
                assert_eq!(program, Path::new("ssh.exe"), "{what}");
                let spec = format!("127.0.0.1:{local}:127.0.0.1:{remote}");
                let mut want = common.to_vec();
                want.extend(os(&["-o", "ExitOnForwardFailure=yes"]));
                want.extend_from_slice(own_connection);
                want.extend(os(&["-N", "-L", &spec, "--", alias]));
                assert_eq!(argv, want, "{what}");
                assert_eq!(
                    through_cmd(&program, &argv),
                    (program.clone(), argv.clone()),
                    "{what}"
                );

                // the exact list says it all; these are the words that must never get in, and the one that must be there
                assert!(argv.iter().any(|a| a == "ControlPath=none"), "{what}");
                for word in &argv {
                    let word = word.to_str().unwrap().to_ascii_lowercase();
                    for banned in ["0.0.0.0", "*", "localhost", "gatewayports"] {
                        assert!(!word.contains(banned), "{what}: {banned} in {word}");
                    }
                    assert_ne!(word, "-g", "{what}");
                }
            }
        }

        // a port is 1 to 65535: 0 is no port, on either end
        for (local, remote) in [(0, 80), (80, 0), (0, 0)] {
            assert_refused(ssh_forward_argv(&ssh("box"), local, remote), "port 0", "");
        }
        // an alias that ssh would read as an option never gets near a command line (the rows of `host_argv`, and more)
        for bad in ["-oProxyCommand=x", "a@-x", ""] {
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
        // a container name that starts with a dash (a docker option), holds an `@` or is no name at all
        for bad in ["-oProxyCommand=x", "a@-x", ""] {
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
