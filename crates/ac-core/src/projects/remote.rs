use std::process::Command;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::ErrorCode;
use crate::git::{self, Runner};
use crate::hosts::gate::{HostGate, Priority};
use crate::model::{Host, HostKind, ScannedRepo};
use crate::proc::{self, Captured};
use crate::{CoreError, Result};

const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

// Compare physical paths with a sentinel so command substitution cannot hide trailing newlines.
const PROBE_SCRIPT: &str = r#"
    root_physical=$(pwd -P && printf .) || exit 97
    [ "$root_physical" = "$1
." ] && trusted_work_root "$1" || exit 97
    cd -- "$2" || exit 98
    physical=$(pwd -P && printf .) || exit 98
    [ "$physical" = "$2
." ] && [ -e .git ] && [ ! -L .git ] || exit 98

    unset GIT_DIR GIT_WORK_TREE GIT_COMMON_DIR GIT_NAMESPACE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_INDEX_FILE
    export GIT_OPTIONAL_LOCKS=0 GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=
    repo_git() { git -c core.fsmonitor=false -c core.warnAmbiguousRefs=true "$@"; }
    top=$(repo_git rev-parse --show-toplevel && printf .) || exit 98
    [ "$top" = "$physical" ] || exit 98
    repo_git rev-parse --verify --end-of-options 'HEAD^{commit}' >/dev/null || exit 98

    origin=$(repo_git symbolic-ref -q refs/remotes/origin/HEAD) || origin=
    case "$origin" in
        refs/remotes/origin/*) branch=${origin#refs/remotes/origin/} ;;
        *)
            if repo_git show-ref --verify --quiet refs/heads/main; then
                branch=main
            elif repo_git show-ref --verify --quiet refs/heads/master; then
                branch=master
            else
                head=$(repo_git symbolic-ref -q HEAD) || exit 98
                case "$head" in
                    refs/heads/*) branch=${head#refs/heads/} ;;
                    *) exit 98 ;;
                esac
            fi
            ;;
    esac
    case "$branch" in ''|-*|HEAD) exit 98 ;; esac
    repo_git check-ref-format "refs/heads/$branch" || exit 98
    ref=$(repo_git rev-parse --symbolic-full-name --verify --end-of-options "$branch") || exit 98
    [ "$ref" = "refs/heads/$branch" ] || exit 98
    commit=$(repo_git rev-parse --verify --end-of-options "$ref^{commit}") || exit 98
    printf '%s
' "$2" "$branch" "$commit"
"#;

/// Inspect an existing Git checkout through its enabled SSH or WSL host.
pub(crate) fn probe_remote_repo(host: &Host, path: &str) -> Result<ScannedRepo> {
    probe_via(
        host,
        path,
        crate::monitor::remote::read_wsl_running,
        |command, ready| {
            HostGate::global().run_if_with_code(
                &host.id,
                Priority::User,
                None,
                ready,
                command,
                PROBE_TIMEOUT,
            )
        },
    )
}

pub(super) fn ensure_host_unchanged(conn: &Connection, host: &Host) -> Result<()> {
    let kind = match host.kind {
        HostKind::Local => "local",
        HostKind::Ssh => "ssh",
        HostKind::Wsl => "wsl",
        _ => return Err(unreachable_host()),
    };
    let endpoint = host.ssh_endpoint.as_ref();
    let unchanged = conn
        .query_row(
            "SELECT h.kind IS ?2 AND h.enabled = 1 AND h.distro IS ?3
                AND h.target IS ?4 AND h.work_root IS ?5 AND h.ssh_config_route IS ?6
                AND h.ssh_requires_endpoint IS ?7 AND e.address IS ?8 AND e.port IS ?9
                AND e.user IS ?10 AND e.key_path IS ?11
             FROM hosts h LEFT JOIN ssh_endpoints e ON h.id = e.host_id
             WHERE h.id = ?1",
            params![
                host.id,
                kind,
                host.distro,
                host.target,
                host.work_root,
                host.ssh_config_route,
                endpoint.is_some(),
                endpoint.map(|ep| ep.address.as_str()),
                endpoint.map(|ep| ep.port),
                endpoint.map(|ep| ep.user.as_str()),
                endpoint.and_then(|ep| ep.key_path.as_ref()?.to_str()),
            ],
            |row| row.get::<_, bool>(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("host {:?}", host.id)))?;
    if !unchanged {
        return Err(CoreError::coded(
            ErrorCode::HostUnreachable,
            "The host changed during validation. Check the host settings and retry",
        ));
    }
    Ok(())
}

pub(crate) fn ensure_location_free(
    conn: &Connection,
    host_id: &str,
    path: &str,
    except_repo_id: Option<&str>,
) -> Result<()> {
    let mut stmt =
        conn.prepare("SELECT repo_path FROM repo_hosts WHERE host_id = ?1 AND repo_id IS NOT ?2")?;
    let paths = stmt.query_map(params![host_id, except_repo_id], |row| {
        row.get::<_, String>(0)
    })?;
    for saved_path in paths {
        // Older mappings may predate POSIX normalization.
        if git::posix_path(&saved_path?).is_ok_and(|saved| saved == path) {
            return Err(location_taken());
        }
    }
    Ok(())
}

pub(super) fn location_taken() -> CoreError {
    CoreError::coded(
        ErrorCode::RepositoryLocationTaken,
        "A repository is already registered at this location",
    )
}

/// Exclude the remote host being unlinked, or exclude the Windows copy when host_id is absent.
pub(crate) fn ensure_other_location(
    conn: &Connection,
    repo_id: &str,
    host_id: Option<&str>,
) -> Result<()> {
    let remains: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM repo_hosts
           WHERE repo_id = ?1 AND host_id IS NOT ?2 AND host_id != 'local')
         OR (?2 IS NOT NULL AND EXISTS (SELECT 1 FROM repos
           WHERE id = ?1 AND path != ''))",
        params![repo_id, host_id],
        |row| row.get(0),
    )?;
    if !remains {
        return Err(CoreError::coded(
            ErrorCode::LastLocation,
            "A repository must keep at least one location",
        ));
    }
    Ok(())
}

fn probe_via(
    host: &Host,
    path: &str,
    read_running: impl FnOnce() -> Option<Vec<String>>,
    run: impl FnOnce(Command, Box<dyn FnOnce() -> bool + '_>) -> Result<Option<(Captured, Option<i32>)>>,
) -> Result<ScannedRepo> {
    if !host.enabled || !matches!(host.kind, HostKind::Ssh | HostKind::Wsl) {
        return Err(CoreError::coded(
            ErrorCode::HostUnreachable,
            "Choose an enabled SSH or WSL host and retry",
        ));
    }
    let path = git::posix_path(path).map_err(|_| invalid_repository())?;
    let work_root = host.work_root.as_deref().ok_or_else(invalid_work_root)?;
    let work_root = git::posix_path(work_root).map_err(|_| invalid_work_root())?;
    if host.kind == HostKind::Ssh {
        if path.contains('\\') {
            return Err(invalid_repository());
        }
        if work_root.contains('\\') {
            return Err(invalid_work_root());
        }
    }

    let runner = Runner::Host(host.clone());
    let script = format!("{}{PROBE_SCRIPT}", git::TRUSTED_WORK_ROOT);
    let (program, args) = runner
        .host_argv(&work_root, "sh", &["-c", &script, "sh", &work_root, &path])
        .map_err(|_| {
            CoreError::coded(
                ErrorCode::InvalidHostTarget,
                "Check the SSH or WSL host settings and retry",
            )
        })?;
    let mut command = proc::cmd(program);
    command.args(args);
    let ready = || crate::recovery::wsl_ready(host, read_running);
    let (captured, status) = run(command, Box::new(ready))
        .map_err(|error| match error {
            CoreError::DeadlineExceeded => error,
            _ => unreachable_host(),
        })?
        .ok_or_else(|| {
            CoreError::coded(
                ErrorCode::HostUnreachable,
                "Start the WSL distribution and retry",
            )
        })?;
    match status {
        Some(0) if captured.success => {}
        Some(97) => return Err(invalid_work_root()),
        Some(98) => return Err(invalid_repository()),
        _ => return Err(unreachable_host()),
    }

    let mut lines = captured.stdout.split_terminator('\n');
    let (Some(top), Some(branch), Some(commit), None) =
        (lines.next(), lines.next(), lines.next(), lines.next())
    else {
        return Err(invalid_repository());
    };
    if top != path
        || branch.is_empty()
        || branch.starts_with('-')
        // Capture decodes text lossily, so a replacement character cannot establish an exact branch name.
        || branch
            .chars()
            .any(|ch| matches!(ch, ' ' | '\u{fffd}') || ch.is_control())
        || !matches!(commit.len(), 40 | 64)
        || !commit.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(invalid_repository());
    }
    let (_, name) = path.rsplit_once('/').ok_or_else(invalid_repository)?;
    Ok(ScannedRepo {
        name: name.to_owned(),
        path,
        default_branch: branch.to_owned(),
    })
}

fn invalid_repository() -> CoreError {
    CoreError::coded(
        ErrorCode::RemoteRepositoryInvalid,
        "Choose the root of a Git repo with commits and a usable default branch",
    )
}

fn invalid_work_root() -> CoreError {
    CoreError::coded(
        ErrorCode::InvalidHostWorkFolder,
        "Check that the host's working folder exists and is trusted",
    )
}

fn unreachable_host() -> CoreError {
    CoreError::coded(
        ErrorCode::HostUnreachable,
        "Check that the host is reachable and retry",
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::hosts::exec::rows::{ssh, wsl};

    const WORK_ROOT: &str = "/fixture/work";
    const CHECKOUT: &str = "/fixture/Mã nguồn";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn offline_probe_is_bounded() {
        let mut host = ssh("probe-fixture");
        host.work_root = Some(WORK_ROOT.into());
        let started = Instant::now();
        let error = probe_via(
            &host,
            CHECKOUT,
            || panic!("SSH checked WSL"),
            |command, ready| {
                assert_eq!(command.get_program(), "ssh.exe");
                let mut silent = if cfg!(windows) {
                    let mut command = crate::proc::cmd("powershell.exe");
                    command.args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "Start-Sleep -Seconds 30",
                    ]);
                    command
                } else {
                    let mut command = crate::proc::cmd("sleep");
                    command.arg("30");
                    command
                };
                silent.stdin(std::process::Stdio::null());
                HostGate::default().run_if_with_code(
                    &host.id,
                    Priority::User,
                    None,
                    ready,
                    silent,
                    Duration::from_millis(250),
                )
            },
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Timeout);
        assert!(started.elapsed() < Duration::from_secs(10));

        let mut host = wsl("probe-fixture");
        host.work_root = Some(WORK_ROOT.into());
        let error = probe_via(
            &host,
            CHECKOUT,
            || Some(vec![]),
            |command, ready| {
                assert_eq!(command.get_program(), "wsl.exe");
                assert!(!ready(), "the stopped distro must never be entered");
                Ok(None)
            },
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::HostUnreachable);

        host.enabled = false;
        let error = probe_via(
            &host,
            CHECKOUT,
            || panic!("disabled host checked WSL"),
            |_, _| panic!("disabled host attempted transport"),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::HostUnreachable);

        host.enabled = true;
        host.work_root = Some("relative/work".into());
        let error = probe_via(
            &host,
            CHECKOUT,
            || panic!("invalid root checked WSL"),
            |_, _| panic!("invalid root attempted transport"),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidHostWorkFolder);
    }

    #[test]
    fn renamed_path_is_not_a_parent_repo() {
        let mut host = ssh("probe-fixture");
        host.work_root = Some(WORK_ROOT.into());
        for (path, code, stdout) in [
            ("/fixture/missing", 98, String::new()),
            ("/fixture/bare.git", 98, String::new()),
            ("/fixture/unborn", 98, String::new()),
            ("/fixture/alias", 98, String::new()),
            (
                "/fixture/subdirectory",
                0,
                format!("/fixture\nmain\n{COMMIT}\n"),
            ),
            (CHECKOUT, 0, format!("{CHECKOUT}\nmain\nnot-a-commit\n")),
            (CHECKOUT, 0, format!("{CHECKOUT}\n\n{COMMIT}\n")),
            (CHECKOUT, 0, format!("{CHECKOUT}\nmain\u{fffd}\n{COMMIT}\n")),
            (CHECKOUT, 0, format!("banner\n{CHECKOUT}\nmain\n{COMMIT}\n")),
        ] {
            let error = probe_via(
                &host,
                path,
                || panic!("SSH checked WSL"),
                |_, ready| {
                    assert!(ready());
                    Ok(Some((captured(stdout, code), Some(code))))
                },
            )
            .unwrap_err();
            assert!(
                crate::error::ipc_error(&error).starts_with("[remote_repository_invalid] "),
                "{path}: {error:?}"
            );
        }
    }

    #[test]
    fn accepts_posix_checkout_on_ssh_and_wsl() {
        for mut host in [ssh("probe-fixture"), wsl("probe-fixture")] {
            host.work_root = Some(WORK_ROOT.into());
            let repo = probe_via(
                &host,
                "/fixture//./Mã nguồn/",
                || Some(vec!["probe-fixture".into()]),
                |command, ready| {
                    assert!(ready());
                    let args: Vec<_> = command.get_args().collect();
                    if host.distro.is_some() {
                        assert_eq!(command.get_program(), "wsl.exe");
                        assert_eq!(&args[args.len() - 2..], [WORK_ROOT, CHECKOUT]);
                    } else {
                        assert_eq!(command.get_program(), "ssh.exe");
                        assert!(args
                            .last()
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .ends_with(" '/fixture/work' '/fixture/Mã nguồn'"));
                    }
                    Ok(Some((
                        captured(format!("{CHECKOUT}\nmain\n{COMMIT}\n"), 0),
                        Some(0),
                    )))
                },
            )
            .unwrap();
            assert_eq!(
                repo,
                ScannedRepo {
                    path: CHECKOUT.into(),
                    name: "Mã nguồn".into(),
                    default_branch: "main".into()
                }
            );
        }
    }

    fn captured(stdout: String, code: i32) -> Captured {
        Captured {
            stdout,
            stderr: String::new(),
            success: code == 0,
        }
    }
}
