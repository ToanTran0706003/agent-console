//! `open_in_editor` and `open_remote_in_editor` against stand-ins for the `code` launcher: a `code.cmd` in a temp folder that
//! is the only thing on the PATH besides `cmd`. Tests serialize their changes to the process PATH.
#![cfg(windows)]

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ac_core::error::ErrorCode;
use ac_core::model::{Host, HostKind};
use ac_core::open::{
    open_in_editor, open_remote_in_editor, open_remote_in_editor_at, remote_editor_command,
};

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn path_to(dirs: &[&Path]) {
    let system32 = Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
        .join("System32");
    let mut all: Vec<_> = dirs.iter().map(|d| d.to_path_buf()).collect();
    all.push(system32);
    std::env::set_var("PATH", std::env::join_paths(all).unwrap());
}

fn stub(dir: &Path, body: &str) {
    fs::write(dir.join("code.cmd"), format!("@echo off\r\n{body}\r\n")).unwrap();
}

#[test]
fn open_in_editor_runs_code_through_cmd() {
    let _env = ENV.lock().unwrap();
    let temp = ac_core::testing::temp_dir();
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    // a folder with spaces, Vietnamese letters and an ampersand must reach `code` as one argument
    let folder = temp.path().join("thư mục & dự án");
    fs::create_dir(&folder).unwrap();
    let seen = temp.path().join("seen.txt");
    std::env::set_var("CODE_STUB_OUT", &seen);

    // 1. `code` starts: the folder arrives intact, and the call returns at once
    stub(
        &bin,
        concat!(
            "if not exist \"%~1\" (echo missing> \"%CODE_STUB_OUT%\" & exit /b 3)\r\n",
            "if not \"%~2\"==\"\" (echo extra> \"%CODE_STUB_OUT%\" & exit /b 4)\r\n",
            "echo ok> \"%CODE_STUB_OUT%\"\r\n",
            "exit /b 0",
        ),
    );
    path_to(&[&bin]);
    let started = Instant::now();
    open_in_editor(&folder).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    // the stub checks that its first argument names the folder (it exists) and that there is no second one
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), "ok");

    // 1b. an ampersand without spaces is not quoted by a plain command line: it must not run a second command
    let sneaky = temp.path().join("x&md,injected");
    fs::create_dir(&sneaky).unwrap();
    fs::remove_file(&seen).unwrap();
    let cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(temp.path()).unwrap();
    let opened = open_in_editor(&sneaky);
    std::env::set_current_dir(cwd).unwrap();
    opened.unwrap();
    assert!(
        !temp.path().join("injected").exists(),
        "cmd ran the folder name"
    );
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), "ok");

    // 2. `code` fails: its exit code and what it said come back
    stub(&bin, "echo cannot open the folder 1>&2\r\nexit /b 7");
    let error = open_in_editor(&folder).unwrap_err().to_string();
    assert!(
        error.contains("exit code 7") && error.contains("cannot open the folder"),
        "{error}"
    );

    // 3. no `code` on the PATH: the message that says how to put it there, not "file not found"
    fs::remove_file(bin.join("code.cmd")).unwrap();
    let error = open_in_editor(&folder).unwrap_err().to_string();
    assert!(error.contains("Install 'code' command in PATH"), "{error}");
    assert!(!error.contains("file not found"), "{error}");

    // 4. a launcher that is slow to answer is not waited for beyond five seconds
    stub(&bin, "ping -n 9 127.0.0.1 > nul");
    let started = Instant::now();
    open_in_editor(&folder).unwrap();
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(4) && waited < Duration::from_secs(7),
        "{waited:?}"
    );

    // 5. M11-T20 (S-VM-13): `open_remote_in_editor` starts `code --folder-uri <uri>`; the stand-in sees two arguments and no
    //    more, the URI whole, though the folder name holds `&`, `,`, spaces and `%` (cmd read none of it). The names are made
    //    up and the stand-in is the only `code` on the PATH, so no real host or distro is named and VS Code never starts.
    let host = Host {
        id: "ssh:fake-box".into(),
        kind: HostKind::Ssh,
        name: "fake-box".into(),
        distro: None,
        enabled: true,
        target: Some("fake-box".into()),
        ssh_endpoint: None,
        ssh_config_route: false,
        ssh_checked: Some(false),
        work_root: Some("/srv/w".into()),
    };
    let direct = Host {
        target: None,
        ssh_checked: Some(true),
        ..host.clone()
    };
    assert!(ac_core::open::vscode_remote_uri(&direct, "/srv/w").is_err());
    let remote = "/srv/w/x&md,injected %PATH% 100% a b";
    let uri =
        "vscode-remote://ssh-remote+fake-box/srv/w/x%26md%2Cinjected%20%25PATH%25%20100%25%20a%20b";
    stub(
        &bin,
        concat!(
            "echo %~1> \"%CODE_STUB_OUT%\"\r\n",
            "echo %~2 >> \"%CODE_STUB_OUT%\"\r\n",
            "echo [%~3] >> \"%CODE_STUB_OUT%\"\r\n",
            "exit /b 0",
        ),
    );
    let (program, args) = remote_editor_command(&host, remote).unwrap();
    assert!(
        program.starts_with(&bin),
        "{program:?}: the stand-in, not a real `code`"
    );
    assert_eq!(args, [OsString::from("--folder-uri"), OsString::from(uri)]);
    let _ = fs::remove_file(&seen);
    open_remote_in_editor(&host, remote).unwrap();
    let lines: Vec<String> = fs::read_to_string(&seen)
        .unwrap()
        .lines()
        .map(|line| line.trim_end().to_owned())
        .collect();
    assert_eq!(lines, ["--folder-uri", uri, "[]"]);

    // A comfortably fitting accented URI arrives complete, including every encoded UTF-8 byte.
    let accented = format!("/srv/w/{}", "\u{1ef1}".repeat(80));
    let accented_uri = format!(
        "vscode-remote://ssh-remote+fake-box/srv/w/{}",
        "%E1%BB%B1".repeat(80)
    );
    fs::remove_file(&seen).unwrap();
    open_remote_in_editor(&host, &accented).unwrap();
    let recorded = fs::read_to_string(&seen).unwrap();
    let lines: Vec<_> = recorded.lines().map(str::trim_end).collect();
    assert_eq!(lines, ["--folder-uri", accented_uri.as_str(), "[]"]);

    // 5a. 800 three-byte accented characters fit path validation, but percent encoding plus
    //     std's batch escaping exceeds cmd's length limit before the stand-in can run.
    //     Keep each component below 255 UTF-8 bytes, too: this is a valid remote path.
    fs::remove_file(&seen).unwrap();
    let long_remote = format!("/srv/w/{}", vec!["\u{1ef1}".repeat(80); 10].join("/"));
    let (program, args) = remote_editor_command(&host, &long_remote).unwrap();
    assert!(program.starts_with(&bin));
    assert_eq!(args[1].to_string_lossy().matches("%E1%BB%B1").count(), 800);
    let error = open_remote_in_editor(&host, &long_remote).unwrap_err();
    assert_eq!(error.code(), ErrorCode::VsCodeRemoteOpenFailed);
    assert_eq!(
        error.to_string(),
        "not opened in VS Code Remote: the URI exceeds the VS Code Windows batch launcher length limit"
    );
    assert!(
        !seen.exists(),
        "the stand-in ran for an oversized batch argument"
    );

    // 5b. a refused folder, and a host that is switched off, never start `code`
    assert!(open_remote_in_editor(&host, "/etc").is_err());
    let off = Host {
        enabled: false,
        ..host.clone()
    };
    assert!(open_remote_in_editor(&off, remote).is_err());
    assert!(!seen.exists(), "the stand-in ran for a refused row");

    // 5c. `code` fails, or is not there: the same messages as for a local folder
    stub(&bin, "echo cannot open the folder 1>&2\r\nexit /b 7");
    let error = open_remote_in_editor(&host, remote)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("exit code 7") && error.contains("cannot open the folder"),
        "{error}"
    );
    fs::remove_file(bin.join("code.cmd")).unwrap();
    let error = open_remote_in_editor(&host, remote)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Install 'code' command in PATH"), "{error}");
}

// S-VI-7, S-TM-4, S-VM-13
#[test]
fn open_remote_in_editor_at_runs_code_with_goto_file_uri() {
    let _env = ENV.lock().unwrap();
    let temp = ac_core::testing::temp_dir();
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let seen = temp.path().join("seen.txt");
    std::env::set_var("CODE_STUB_OUT", &seen);
    path_to(&[&bin]);
    stub(
        &bin,
        concat!(
            "echo %~1> \"%CODE_STUB_OUT%\"\r\n",
            "echo %~2 >> \"%CODE_STUB_OUT%\"\r\n",
            "echo %~3 >> \"%CODE_STUB_OUT%\"\r\n",
            "echo [%~4] >> \"%CODE_STUB_OUT%\"\r\n",
            "exit /b 0",
        ),
    );
    let host = Host {
        id: "wsl:fake-distro".into(),
        kind: HostKind::Wsl,
        name: "fake-distro".into(),
        distro: Some("fake-distro".into()),
        enabled: true,
        target: None,
        ssh_endpoint: None,
        ssh_config_route: false,
        ssh_checked: None,
        work_root: Some("/home/u/w".into()),
    };
    let path = "/home/u/w/x&md,injected %PATH% thư.ts";
    open_remote_in_editor_at(&host, path, 42, Some(7)).unwrap();
    let recorded = fs::read_to_string(&seen).unwrap();
    assert_eq!(recorded.lines().map(str::trim_end).collect::<Vec<_>>(), [
        "--goto", "--file-uri",
        "vscode-remote://wsl+fake-distro/home/u/w/x%26md%2Cinjected%20%25PATH%25%20th%C6%B0.ts:42:7", "[]",
    ]);
    fs::remove_file(&seen).unwrap();
    assert!(open_remote_in_editor_at(&host, "/etc/a.ts", 42, None).is_err());
    assert!(!seen.exists(), "a refused path started the stand-in");
    let long = format!("/home/u/w/{}", vec!["ự".repeat(80); 10].join("/"));
    assert_eq!(
        open_remote_in_editor_at(&host, &long, 42, None)
            .unwrap_err()
            .code(),
        ErrorCode::VsCodeRemoteOpenFailed
    );
    assert!(
        !seen.exists(),
        "an oversized batch argument started the stand-in"
    );
}
