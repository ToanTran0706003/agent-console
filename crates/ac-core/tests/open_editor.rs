//! `open_in_editor` against stand-ins for the `code` launcher: a `code.cmd` in a temp folder that is the only thing on the
//! PATH besides `cmd`. One test function, because it changes the PATH of the whole process.
#![cfg(windows)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ac_core::open::open_in_editor;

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
    let temp = tempfile::tempdir().unwrap();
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
}
