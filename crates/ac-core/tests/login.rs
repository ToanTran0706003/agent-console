// S-AC-7: signing in runs the CLI's own login command hidden, only in a folder Termplex made, and can be cancelled.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_core::{events::RecordingSink, model::Provider, testing::temp_dir, Core};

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

/// A fake CLI of `provider` that adds its arguments to `log` and, asked to sign in, leaves `signed-in` in the login folder it
/// was given. Asked who is signed in, it answers `x@example.com`.
fn logging_cli(dir: &std::path::Path, provider: Provider, log: &std::path::Path) -> String {
    let (name, folder) = match provider {
        Provider::Claude => ("claude-logging.cmd", "CLAUDE_CONFIG_DIR"),
        Provider::Codex => ("codex-logging.cmd", "CODEX_HOME"),
    };
    let program = dir.join(name);
    std::fs::write(
        &program,
        format!(
            "@echo off\r\necho %*>>\"{}\"\r\nif \"%1 %2\"==\"auth status\" (echo {{\"loggedIn\":true,\"email\":\"x@example.com\"}}& exit /b 0)\r\nif \"%1 %2\"==\"login status\" (echo Logged in using ChatGPT 1>&2& exit /b 0)\r\nif \"%1\"==\"app-server\" exit /b 1\r\necho signed-in>\"%{folder}%\\signed-in\"\r\nexit /b 0\r\n",
            log.display()
        ),
    )
    .unwrap();
    program.to_string_lossy().into_owned()
}

fn use_cli(core: &Core, provider: Provider, program: String) {
    core.settings
        .set(ac_core::model::SettingsPatch {
            claude_path: (provider == Provider::Claude).then(|| Some(program.clone())),
            codex_path: (provider == Provider::Codex).then_some(Some(program)),
            ..Default::default()
        })
        .unwrap();
}

/// Every file and folder under `dir` (itself included) with its modification time.
fn stamps(dir: &std::path::Path) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
    let mut out = vec![(
        dir.to_path_buf(),
        std::fs::metadata(dir).unwrap().modified().unwrap(),
    )];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(stamps(&path));
        } else {
            out.push((
                path.clone(),
                std::fs::metadata(&path).unwrap().modified().unwrap(),
            ));
        }
    }
    out.sort();
    out
}

// S-AC-14: "Sign in again" on a folder outside `<data_dir>/accounts` starts nothing and leaves the folder as it was.
#[test]
fn sign_in_again_refuses_a_folder_termplex_did_not_make() {
    let dir = temp_dir();
    let core = Core::open(&dir.path().join("data"), RecordingSink::new()).unwrap();
    for provider in [Provider::Claude, Provider::Codex] {
        let log = dir.path().join(format!("{provider:?}.log"));
        use_cli(&core, provider, logging_cli(dir.path(), provider, &log));
        let theirs = dir.path().join(format!("their-{provider:?}"));
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::write(theirs.join("login"), "a login stand-in").unwrap();
        let account = core
            .accounts
            .add(provider, "theirs@example.com", theirs.to_str())
            .unwrap();
        let before = stamps(&theirs);
        let result =
            core.login
                .account_login(&core.accounts, provider, Some(&account.id), "again", |_| {});
        assert!(
            !log.exists(),
            "{provider:?}: the CLI was started: {}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
        assert_eq!(stamps(&theirs), before, "{provider:?}");
        let error = result.unwrap_err();
        assert!(
            ac_core::error::ipc_error(&error).starts_with("[account_folder_not_owned] "),
            "{provider:?}: {error}"
        );
        assert_eq!(core.accounts.get(&account.id).unwrap(), account);
    }
}

// S-AC-13 S-AC-14: an imported account's folder belongs to the reference app; "Sign in again" never runs there.
#[test]
fn an_imported_account_is_not_signed_in_inside_the_other_apps_folder() {
    let dir = temp_dir();
    let other = dir.path().join("other-app");
    let folder = other.join("claude");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("login"), "a login stand-in").unwrap();
    let profile = other.join("profiles").join("local-default");
    std::fs::create_dir_all(&profile).unwrap();
    {
        let db = rusqlite::Connection::open(profile.join("profile-state.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE profile_state_documents(domain TEXT PRIMARY KEY, payload TEXT);",
        )
        .unwrap();
        let settings = serde_json::json!({
            "claudeManagedAccounts": [{"id": "c", "email": "c@example.com", "managedAuthPath": folder, "managedAuthRuntime": "host"}],
            "codexManagedAccounts": [],
        });
        db.execute(
            "INSERT INTO profile_state_documents(domain, payload) VALUES ('settings', ?1)",
            [settings.to_string()],
        )
        .unwrap();
    }
    let core =
        Core::open_with_orca_root(&dir.path().join("data"), RecordingSink::new(), Some(other))
            .unwrap();
    let account = core
        .accounts
        .list()
        .unwrap()
        .into_iter()
        .find(|a| a.provider == Provider::Claude)
        .expect("the import adds the account");
    let log = dir.path().join("claude.log");
    use_cli(
        &core,
        Provider::Claude,
        logging_cli(dir.path(), Provider::Claude, &log),
    );
    let before = stamps(&folder);
    let result = core.login.account_login(
        &core.accounts,
        Provider::Claude,
        Some(&account.id),
        "imported",
        |_| {},
    );
    assert!(
        !log.exists(),
        "the CLI was started: {}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    assert_eq!(stamps(&folder), before);
    let error = result.unwrap_err();
    assert!(
        ac_core::error::ipc_error(&error).starts_with("[account_folder_not_owned] "),
        "{error}"
    );
    assert_eq!(core.accounts.get(&account.id).unwrap(), account);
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
