use std::process::Command;

use crate::model::{Host, ScannedRepo};
use crate::proc::Captured;
use crate::{CoreError, Result};

fn probe_via(
    _host: &Host,
    _path: &str,
    _read_running: impl FnOnce() -> Option<Vec<String>>,
    _run: impl FnOnce(
        Command,
        Box<dyn FnOnce() -> bool + '_>,
    ) -> Result<Option<(Captured, Option<i32>)>>,
) -> Result<ScannedRepo> {
    Err(CoreError::Invalid(
        "remote repository probe unavailable".into(),
    ))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::error::ErrorCode;
    use crate::hosts::exec::rows::{ssh, wsl};
    use crate::hosts::gate::{HostGate, Priority};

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
