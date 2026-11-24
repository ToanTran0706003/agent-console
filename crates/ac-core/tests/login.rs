// S-AC-7: signing in runs the CLI's own login command in a terminal of its own, tells when it ends, and can be cancelled.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_core::{
    events::{CoreEvent, RecordingSink},
    model::Provider,
    testing::temp_dir,
    Core,
};

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

type OnData = Box<dyn Fn(String) + Send>;

fn collector() -> (Arc<Mutex<String>>, OnData) {
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = seen.clone();
    (
        seen,
        Box::new(move |data| sink.lock().unwrap().push_str(&data)),
    )
}

fn ended(sink: &RecordingSink, id: &str) -> Option<Option<i32>> {
    sink.events().into_iter().find_map(|e| match e {
        CoreEvent::LoginEnded { login_id, code } if login_id == id => Some(code),
        _ => None,
    })
}

#[test]
fn the_login_shows_its_output_and_reports_how_it_ended() {
    let dir = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let (seen, on_data) = collector();
    let id = core
        .login
        .open_command(
            "cmd.exe",
            &["/c", "echo signed-in-ok & exit 3"],
            vec![],
            80,
            24,
            on_data,
        )
        .unwrap();
    wait_until("the end of the login", || ended(&sink, &id).is_some());
    assert_eq!(ended(&sink, &id), Some(Some(3)));
    assert!(seen.lock().unwrap().contains("signed-in-ok"));
    core.login.close(&id).unwrap(); // already over: nothing to do, no error
    let error = core.login.write(&id, "late").unwrap_err();
    assert_eq!(error.code(), ac_core::error::ErrorCode::PtyNotFound);
}

#[test]
fn what_is_typed_reaches_the_login_and_closing_ends_it_with_what_it_started() {
    let dir = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let (seen, on_data) = collector();
    let id = core
        .login
        .open_command("cmd.exe", &[], vec![], 80, 24, on_data)
        .unwrap();
    core.login.resize(&id, 100, 30).unwrap();
    core.login.write(&id, "echo typed-by-me\r").unwrap();
    wait_until("the typed line to be echoed", || {
        seen.lock().unwrap().matches("typed-by-me").count() >= 2
    });
    assert_eq!(ended(&sink, &id), None);
    core.login.close(&id).unwrap();
    let error = core.login.write(&id, "late").unwrap_err();
    assert_eq!(error.code(), ac_core::error::ErrorCode::PtyNotFound);
    wait_until("the end of the closed login", || {
        ended(&sink, &id).is_some()
    });
}

#[test]
fn the_login_command_is_the_clis_own_sign_in() {
    use ac_core::login::login_command;
    let dir = temp_dir();
    for name in ["agent.exe", "agent.cmd"] {
        let path = dir.path().join(name);
        std::fs::write(&path, "").unwrap();
        let (program, args) = login_command(Provider::Claude, path.to_str()).unwrap();
        assert_eq!(program, path);
        assert_eq!(args, ["auth", "login", "--claudeai"]);
        let (program, args) = login_command(Provider::Codex, path.to_str()).unwrap();
        assert_eq!(program, path);
        assert_eq!(args, ["login"]);
    }
    let error =
        login_command(Provider::Codex, dir.path().join("missing.exe").to_str()).unwrap_err();
    assert!(
        matches!(error, ac_core::CoreError::Io(ref io) if io.kind() == std::io::ErrorKind::NotFound)
    );
}

// S-AC-6 S-AC-7: portable-pty needs the wrapper for a resolved batch file, even with spaces in its path.
#[test]
fn pty_login_starts_a_resolved_batch_file_with_fixed_arguments() {
    let dir = temp_dir();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let program = dir.path().join("claude shim.CMD");
    std::fs::write(&program, "@echo off\r\necho fixed-args:%*\r\nexit /b 0\r\n").unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            claude_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let (seen, on_data) = collector();
    let id = core
        .login
        .open(Provider::Claude, None, 80, 24, on_data)
        .unwrap();
    wait_until("batch login exit", || ended(&sink, &id).is_some());
    assert_eq!(ended(&sink, &id), Some(Some(0)));
    assert!(seen
        .lock()
        .unwrap()
        .contains("fixed-args:auth login --claudeai"));
}

#[test]
fn a_login_folder_that_does_not_exist_is_refused_in_words() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let missing = dir.path().join("nowhere");
    let refused = core
        .login
        .open(Provider::Codex, missing.to_str(), 80, 24, Box::new(|_| {}))
        .unwrap_err();
    assert!(
        matches!(refused, ac_core::CoreError::Invalid(_)),
        "{refused}"
    );
}

// S-AC-7
#[test]
fn orca_parse_codex_login_url_preserves_queries_and_rejects_untrusted_links() {
    use ac_core::login::parse_login_url;
    let link = "https://auth.openai.com/oauth/authorize?client_id=abc&state=x%2By&redirect_uri=http%3A%2F%2Flocalhost";
    assert_eq!(
        parse_login_url(&format!("Open this URL:\r\n{link}\r\n")),
        Some(link.into())
    );
    for bad in [
        "",
        "http://auth.openai.com/oauth/authorize",
        "https://evil.example/oauth/authorize",
        "https://auth.openai.com@evil.example/oauth/authorize",
        "https://auth.openai.com.evil.example/oauth/authorize",
    ] {
        assert_eq!(parse_login_url(bad), None);
    }
}

// S-AC-7
#[test]
fn orca_failed_hidden_add_removes_its_folder_without_registering_an_account() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let program = dir.path().join("failed.cmd");
    std::fs::write(
        &program,
        "@echo off\r\necho partial>\"%CLAUDE_CONFIG_DIR%\\partial\"\r\nexit /b 1\r\n",
    )
    .unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            claude_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    assert!(core
        .login
        .account_login(&core.accounts, Provider::Claude, None, "fail", |_| {})
        .is_err());
    assert!(core.accounts.list().unwrap().is_empty());
    assert_eq!(
        std::fs::read_dir(dir.path().join("accounts"))
            .unwrap()
            .count(),
        0
    );
}

// S-AC-7
#[test]
fn orca_hidden_claude_login_passes_isolated_env_and_saves_email_after_success() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let program = dir.path().join("success.cmd");
    std::fs::write(&program, "@echo off\r\nif \"%1 %2\"==\"auth status\" (echo {\"loggedIn\":true,\"email\":\"login@example.com\",\"orgName\":\"Work\"}& exit /b 0)\r\nif not \"%3\"==\"--claudeai\" exit /b 2\r\nif not exist \"%CLAUDE_CONFIG_DIR%\" exit /b 3\r\necho ok>\"%CLAUDE_CONFIG_DIR%\\signed-in\"\r\nexit /b 0\r\n").unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            claude_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let list = core
        .login
        .account_login(&core.accounts, Provider::Claude, None, "ok", |_| {})
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].label, "login@example.com");
    assert_eq!(list[0].organization.as_deref(), Some("Work"));
    assert!(!list[0].is_default);
    assert!(list[0].last_authenticated_at.is_some());
    assert!(std::path::Path::new(list[0].config_dir.as_deref().unwrap())
        .join("signed-in")
        .exists());
}

// S-AC-7
#[test]
fn orca_cancel_before_spawn_removes_the_unfinished_folder() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.login.cancel_account_login("early-cancel");
    let error = core
        .login
        .account_login(
            &core.accounts,
            Provider::Claude,
            None,
            "early-cancel",
            |_| {},
        )
        .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    assert!(core.accounts.list().unwrap().is_empty());
    assert_eq!(
        std::fs::read_dir(dir.path().join("accounts"))
            .unwrap()
            .count(),
        0
    );
}

// S-AC-7
#[test]
fn shutdown_cancels_hidden_login_and_waits_for_its_process() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let program = dir.path().join("waiting.cmd");
    let marker = dir.path().join("running");
    // A fake CLI waits indefinitely with a file handle, so exclusive access proves exit.
    std::fs::write(&program, "@echo off\r\ncall :wait >held\r\nexit /b\r\n:wait\r\necho running>running\r\n:loop\r\ngoto loop\r\n").unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            codex_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let login = core.login.clone();
    let accounts = core.accounts.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let result = login.account_login(&accounts, Provider::Codex, None, "shutdown", |_| {});
        tx.send((result, Instant::now())).unwrap();
    });
    wait_until("hidden login startup", || marker.exists());
    let marker_seen = Instant::now();
    let held = dir.path().join("held");
    let probe = std::thread::spawn(move || {
        use std::os::windows::fs::OpenOptionsExt;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&held)
                .is_ok()
            {
                return Some(Instant::now());
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let start = Instant::now();
    core.shutdown();
    let shutdown_duration = start.elapsed();
    let returned = rx.recv_timeout(Duration::from_millis(100));
    let held_at = probe.join().unwrap();
    use std::os::windows::fs::OpenOptionsExt;
    let process_gone = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(dir.path().join("held"))
        .is_ok();
    let elapsed = start.elapsed();
    // Clean up even on the red path.
    core.login.cancel_account_login("shutdown");
    thread.join().unwrap();
    let login_return = returned
        .as_ref()
        .ok()
        .map(|(_, at)| *at)
        .or_else(|| rx.try_recv().ok().map(|(_, at)| at));
    eprintln!(
        "login shutdown timing: marker_to_shutdown={:?}, shutdown={shutdown_duration:?}, held_exclusive={:?}, login_return={:?}",
        start.duration_since(marker_seen),
        held_at.map(|at| at.saturating_duration_since(start)),
        login_return.map(|at| at.saturating_duration_since(start)),
    );
    assert!(elapsed < Duration::from_secs(3));
    assert!(returned
        .expect("shutdown left account_login running")
        .0
        .unwrap_err()
        .to_string()
        .contains("cancelled"));
    assert!(process_gone, "shutdown left the login process alive");
}

// S-AC-3 S-AC-4 S-AC-7
#[test]
fn orca_hidden_codex_login_captures_url_selects_add_and_keeps_selection_on_reauth() {
    let dir = temp_dir();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let program = dir.path().join("codex-login.cmd");
    let fixture = dir.path().join("account-read.jsonl");
    let rows = [
        serde_json::json!({"_dir":"host->cli","msg":{"id":1,"method":"initialize"}}),
        serde_json::json!({"_dir":"cli->host","msg":{"id":1,"result":{}}}),
        serde_json::json!({"_dir":"host->cli","msg":{"method":"initialized"}}),
        serde_json::json!({"_dir":"host->cli","msg":{"id":2,"method":"account/read"}}),
        serde_json::json!({"_dir":"cli->host","msg":{"id":2,"result":{"account":{"type":"chatgpt","email":"codex@example.com","workspaceName":"Work"}}}}),
    ];
    std::fs::write(
        &fixture,
        rows.iter()
            .map(|row| format!("{row}\n"))
            .collect::<String>(),
    )
    .unwrap();
    std::fs::write(&program, format!("@echo off\r\nif \"%1\"==\"app-server\" goto server\r\nif not exist \"%CODEX_HOME%\" exit /b 3\r\necho https://auth.openai.com/oauth/authorize?state=test 1>&2\r\nexit /b 0\r\n:server\r\nset \"AC_FAKE_FIXTURE={}\"\r\n\"{}\"\r\nexit /b 0\r\n", fixture.display(), env!("CARGO_BIN_EXE_fake-agent"))).unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            codex_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let urls = Arc::new(Mutex::new(Vec::new()));
    let captured = urls.clone();
    let first = core
        .login
        .account_login(&core.accounts, Provider::Codex, None, "first", move |url| {
            captured.lock().unwrap().push(url)
        })
        .unwrap()
        .remove(0);
    assert!(first.is_default);
    assert_eq!(first.label, "codex@example.com");
    assert_eq!(first.organization.as_deref(), Some("Work"));
    assert_eq!(
        *urls.lock().unwrap(),
        ["https://auth.openai.com/oauth/authorize?state=test"]
    );
    let list = core
        .login
        .account_login(&core.accounts, Provider::Codex, None, "second", |_| {})
        .unwrap();
    assert_eq!(
        list.len(),
        2,
        "the same Codex email can have multiple local contexts"
    );
    let selected = list.iter().find(|a| a.is_default).unwrap().id.clone();
    assert_ne!(selected, first.id);
    let list = core
        .login
        .account_login(
            &core.accounts,
            Provider::Codex,
            Some(&first.id),
            "reauth",
            |_| {},
        )
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().find(|a| a.is_default).unwrap().id, selected);
    assert_eq!(
        list.iter().find(|a| a.id == first.id).unwrap().config_dir,
        first.config_dir
    );
}
