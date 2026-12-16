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

/// The login file a CLI keeps in its folder (what Termplex moves by name, never reads).
fn login_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => ".credentials.json",
        Provider::Codex => "auth.json",
    }
}

/// A fake CLI of `provider` for "Sign in again". Asked to sign in, it first does what `codex login` does: it deletes the
/// login file already in the folder it was given, and leaves a half-made file there. Then, as `dir` asks: `wait-<p>`
/// waits until it is cancelled, `fail-<p>` fails, and otherwise it copies `as-<p>` (who signed in in the browser) into the
/// folder as its login file. Asked who is signed in, it answers from that folder's login file, and says nobody when there
/// is none or the folder holds a `broken` file. Each sign-in adds its folder to `folders-<p>.log`.
fn reauth_cli(dir: &std::path::Path, provider: Provider) -> String {
    let p = format!("{provider:?}").to_lowercase();
    let (var, login) = match provider {
        Provider::Claude => ("CLAUDE_CONFIG_DIR", ".credentials.json"),
        Provider::Codex => ("CODEX_HOME", "auth.json"),
    };
    let status = match provider {
        Provider::Claude => "if \"%1 %2\"==\"auth status\" goto status\r\n",
        Provider::Codex => {
            "if \"%1\"==\"app-server\" goto server\r\nif \"%1 %2\"==\"login status\" goto status\r\n"
        }
    };
    let answers = match provider {
        Provider::Claude => {
            ":status\r\nif exist \"%F%\\broken\" goto out\r\nif not exist \"%F%\\@LOGIN@\" goto out\r\ntype \"%F%\\@LOGIN@\"\r\nexit /b 0\r\n:out\r\necho {\"loggedIn\":false}\r\nexit /b 1\r\n".to_owned()
        }
        Provider::Codex => format!(
            ":server\r\nif exist \"%F%\\broken\" exit /b 1\r\nif not exist \"%F%\\@LOGIN@\" exit /b 1\r\nset \"AC_FAKE_FIXTURE=%F%\\@LOGIN@\"\r\n\"{}\"\r\nexit /b 0\r\n:status\r\necho Not logged in 1>&2\r\nexit /b 1\r\n",
            env!("CARGO_BIN_EXE_fake-agent")
        ),
    };
    let script = format!(
        "@echo off\r\nset \"F=%@VAR@%\"\r\n{status}(echo %F%)>>\"@DIR@\\folders-@P@.log\"\r\nif exist \"%F%\\@LOGIN@\" del /q \"%F%\\@LOGIN@\"\r\necho half>\"%F%\\half-made\"\r\nif exist \"@DIR@\\wait-@P@\" goto wait\r\nif exist \"@DIR@\\fail-@P@\" exit /b 1\r\ncopy /y \"@DIR@\\as-@P@\" \"%F%\\@LOGIN@\" >nul\r\nexit /b 0\r\n:wait\r\necho waiting>\"@DIR@\\waiting-@P@\"\r\n:loop\r\nping -n 2 127.0.0.1 >nul\r\ngoto loop\r\n{answers}"
    )
    .replace("@VAR@", var)
    .replace("@LOGIN@", login)
    .replace("@DIR@", &dir.display().to_string())
    .replace("@P@", &p);
    let program = dir.join(format!("{p}-reauth.cmd"));
    std::fs::write(&program, script).unwrap();
    program.to_string_lossy().into_owned()
}

/// Who the next sign-in of the fake CLI is: the login file it will leave. `tag` only makes two logins of one person differ.
fn sign_in_as(
    dir: &std::path::Path,
    provider: Provider,
    email: &str,
    organization: Option<&str>,
    tag: &str,
) {
    let p = format!("{provider:?}").to_lowercase();
    let text = match provider {
        Provider::Claude => {
            let mut status = serde_json::json!({"loggedIn": true, "email": email, "subscriptionType": tag});
            if let Some(organization) = organization {
                status["orgName"] = organization.into();
            }
            format!("{status}\r\n")
        }
        Provider::Codex => [
            serde_json::json!({"_dir":"host->cli","msg":{"id":1,"method":"initialize"}}),
            serde_json::json!({"_dir":"cli->host","msg":{"id":1,"result":{}}}),
            serde_json::json!({"_dir":"host->cli","msg":{"method":"initialized"}}),
            serde_json::json!({"_dir":"host->cli","msg":{"id":2,"method":"account/read"}}),
            serde_json::json!({"_dir":"cli->host","msg":{"id":2,"result":{"account":{"type":"chatgpt","email":email,"workspaceName":organization,"planType":tag}}}}),
        ]
        .iter()
        .map(|row| format!("{row}\n"))
        .collect(),
    };
    std::fs::write(dir.join(format!("as-{p}")), text).unwrap();
}

/// The folder the fake CLI's last sign-in ran in.
fn last_sign_in(dir: &std::path::Path, provider: Provider) -> std::path::PathBuf {
    let p = format!("{provider:?}").to_lowercase();
    let log = std::fs::read_to_string(dir.join(format!("folders-{p}.log"))).unwrap();
    std::path::PathBuf::from(log.lines().last().unwrap().trim())
}

/// A file's path, size, modification time and bytes.
type FileStamp = (std::path::PathBuf, u64, std::time::SystemTime, Vec<u8>);

/// Every file under `dir`, stamped (the fake's login files are test data, read here only to prove they did not change).
fn files(dir: &std::path::Path) -> Vec<FileStamp> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            let meta = std::fs::metadata(&path).unwrap();
            out.push((
                path.clone(),
                meta.len(),
                meta.modified().unwrap(),
                std::fs::read(&path).unwrap(),
            ));
        }
    }
    out.sort();
    out
}

fn entries(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// A Core whose System default folders are temp folders of the test, holding a stand-in login each.
fn core_with_primaries(
    dir: &std::path::Path,
    data: &std::path::Path,
    other_app: Option<std::path::PathBuf>,
) -> Core {
    let core = Core::open_with_orca_root(data, RecordingSink::new(), other_app).unwrap();
    for provider in [Provider::Claude, Provider::Codex] {
        let primary = dir.join(format!("primary-{provider:?}"));
        std::fs::create_dir_all(&primary).unwrap();
        std::fs::write(primary.join(login_name(provider)), "System default's login").unwrap();
        core.accounts.set_primary_for_test(provider, primary);
    }
    core
}

fn primaries(dir: &std::path::Path) -> Vec<FileStamp> {
    [Provider::Claude, Provider::Codex]
        .into_iter()
        .flat_map(|provider| files(&dir.join(format!("primary-{provider:?}"))))
        .collect()
}

/// An account Termplex made, signed in as a@example.com (Work) through the fake CLI, with a few files of its own.
struct SignedIn {
    core: Core,
    account: ac_core::model::Account,
    folder: std::path::PathBuf,
    root: std::path::PathBuf,
    dir: ac_core::testing::TestDir,
}

fn signed_in(provider: Provider) -> SignedIn {
    let dir = temp_dir();
    let data = dir.path().join("data");
    let core = core_with_primaries(dir.path(), &data, None);
    use_cli(&core, provider, reauth_cli(dir.path(), provider));
    sign_in_as(dir.path(), provider, "a@example.com", Some("Work"), "first");
    let account = core
        .account_login(provider, None, "add", |_| {})
        .unwrap()
        .remove(0);
    let folder = std::path::PathBuf::from(account.config_dir.clone().unwrap());
    std::fs::write(folder.join("settings.json"), "{\"theme\":\"dark\"}").unwrap();
    std::fs::create_dir_all(folder.join("projects")).unwrap();
    std::fs::write(folder.join("projects").join("chat.jsonl"), "a conversation").unwrap();
    SignedIn {
        core,
        account,
        root: data.join("accounts"),
        folder,
        dir,
    }
}

impl SignedIn {
    fn again(
        &self,
        provider: Provider,
        request: &str,
    ) -> ac_core::Result<Vec<ac_core::model::Account>> {
        self.core.login.account_login(
            &self.core.accounts,
            provider,
            Some(&self.account.id),
            request,
            |_| {},
        )
    }

    /// The account's folder, its row and System default's folders are as they were, and no other folder is left under
    /// `accounts/`.
    fn unchanged(
        &self,
        before: &[FileStamp],
        folder_time: std::time::SystemTime,
        primary: &[FileStamp],
        case: &str,
    ) {
        assert_eq!(
            files(&self.folder),
            before,
            "{case}: the account's folder changed"
        );
        assert_eq!(
            std::fs::metadata(&self.folder).unwrap().modified().unwrap(),
            folder_time,
            "{case}: the account's folder was written"
        );
        assert_eq!(
            entries(&self.root),
            std::slice::from_ref(&self.folder),
            "{case}: a folder was left under accounts/"
        );
        assert_eq!(
            self.core.accounts.get(&self.account.id).unwrap(),
            self.account,
            "{case}"
        );
        assert_eq!(
            primaries(self.dir.path()),
            primary,
            "{case}: System default's folder changed"
        );
    }
}

// S-AC-4: "Sign in again" signs in inside a new folder under `accounts/`. Only the login file moves into the account's
// folder; its other files keep their bytes and times, the old login file is gone, and so is the temporary folder.
#[test]
fn reauth_signs_in_a_staging_folder_and_moves_only_the_login_file() {
    for provider in [Provider::Claude, Provider::Codex] {
        let s = signed_in(provider);
        let login = s.folder.join(login_name(provider));
        let others: Vec<_> = files(&s.folder)
            .into_iter()
            .filter(|(path, ..)| *path != login)
            .collect();
        let primary = primaries(s.dir.path());
        // the same person, an e-mail spelled with capitals, a login of their own
        sign_in_as(
            s.dir.path(),
            provider,
            "A@Example.com",
            Some("Work"),
            "second",
        );
        let list = s.again(provider, "again").unwrap();
        let staging = last_sign_in(s.dir.path(), provider);
        assert_ne!(
            staging, s.folder,
            "{provider:?}: signed in inside the account's folder"
        );
        assert_eq!(staging.parent(), Some(s.root.as_path()), "{provider:?}");
        assert!(
            !staging.exists(),
            "{provider:?}: the temporary folder is left"
        );
        let p = format!("{provider:?}").to_lowercase();
        assert_eq!(
            std::fs::read(&login).unwrap(),
            std::fs::read(s.dir.path().join(format!("as-{p}"))).unwrap(),
            "{provider:?}: the new login is not in the account's folder"
        );
        assert!(
            !s.folder
                .join(format!("{}.termplex-old", login_name(provider)))
                .exists(),
            "{provider:?}: the old login file is left"
        );
        let after: Vec<_> = files(&s.folder)
            .into_iter()
            .filter(|(path, ..)| *path != login)
            .collect();
        assert_eq!(after, others, "{provider:?}: only the login file moves");
        assert_eq!(
            entries(&s.root),
            std::slice::from_ref(&s.folder),
            "{provider:?}"
        );
        let account = list.iter().find(|a| a.id == s.account.id).unwrap();
        assert_eq!(account.config_dir, s.account.config_dir, "{provider:?}");
        assert_eq!(account.label, "A@Example.com", "{provider:?}");
        assert_eq!(
            account.organization.as_deref(),
            Some("Work"),
            "{provider:?}"
        );
        assert!(account.last_authenticated_at.is_some(), "{provider:?}");
        assert_eq!(primaries(s.dir.path()), primary, "{provider:?}");
    }
}

// S-AC-4: a sign-in as another person, or the same e-mail in another organization or workspace, is refused with who
// signed in. The temporary folder goes, and the account's working login and row stay as they were.
#[test]
fn reauth_as_another_person_is_refused_and_keeps_the_working_login() {
    for provider in [Provider::Claude, Provider::Codex] {
        let s = signed_in(provider);
        for (email, organization, said) in [
            (
                "b@example.com",
                "Work",
                "You signed in as b@example.com. Sign in again as a@example.com.",
            ),
            (
                "a@example.com",
                "Personal",
                "You signed in as a@example.com (Personal). Sign in again as a@example.com (Work).",
            ),
        ] {
            let case = format!("{provider:?} as {email} ({organization})");
            let before = files(&s.folder);
            let folder_time = std::fs::metadata(&s.folder).unwrap().modified().unwrap();
            let primary = primaries(s.dir.path());
            sign_in_as(s.dir.path(), provider, email, Some(organization), "other");
            let error = s.again(provider, "other").unwrap_err();
            assert_eq!(
                ac_core::error::ipc_error(&error),
                format!("[reauth_other_account] {said}"),
                "{case}"
            );
            assert_ne!(last_sign_in(s.dir.path(), provider), s.folder, "{case}");
            s.unchanged(&before, folder_time, &primary, &case);
        }
    }
}

// S-AC-4: a cancelled "Sign in again" leaves no temporary folder, and the account's folder as it was.
#[test]
fn a_cancelled_reauth_leaves_no_staging_folder() {
    for provider in [Provider::Claude, Provider::Codex] {
        let s = signed_in(provider);
        let before = files(&s.folder);
        let folder_time = std::fs::metadata(&s.folder).unwrap().modified().unwrap();
        let primary = primaries(s.dir.path());
        let p = format!("{provider:?}").to_lowercase();
        std::fs::write(s.dir.path().join(format!("wait-{p}")), "").unwrap();
        let (login, accounts, id) = (
            s.core.login.clone(),
            s.core.accounts.clone(),
            s.account.id.clone(),
        );
        let thread = std::thread::spawn(move || {
            login.account_login(&accounts, provider, Some(&id), "cancel", |_| {})
        });
        let waiting = s.dir.path().join(format!("waiting-{p}"));
        wait_until("the sign-in to wait", || waiting.exists());
        s.core.login.cancel_account_login("cancel");
        let error = thread.join().unwrap().unwrap_err();
        assert!(
            error.to_string().contains("cancelled"),
            "{provider:?}: {error}"
        );
        s.unchanged(&before, folder_time, &primary, &format!("{provider:?}"));
    }
}

// S-AC-4: a failed "Sign in again" leaves no temporary folder, and the account's folder as it was.
#[test]
fn a_failed_reauth_keeps_the_working_login() {
    for provider in [Provider::Claude, Provider::Codex] {
        let s = signed_in(provider);
        let before = files(&s.folder);
        let folder_time = std::fs::metadata(&s.folder).unwrap().modified().unwrap();
        let primary = primaries(s.dir.path());
        let p = format!("{provider:?}").to_lowercase();
        std::fs::write(s.dir.path().join(format!("fail-{p}")), "").unwrap();
        let error = s.again(provider, "fail").unwrap_err().to_string();
        assert!(error.contains("sign-in failed"), "{provider:?}: {error}");
        s.unchanged(&before, folder_time, &primary, &format!("{provider:?}"));
    }
}

// S-AC-4: when the moved login does not work in the account's folder, both renames are undone: the account keeps its
// own login file, byte for byte, and the temporary folder goes.
#[test]
fn a_login_that_does_not_work_in_the_account_folder_is_put_back() {
    for provider in [Provider::Claude, Provider::Codex] {
        let s = signed_in(provider);
        // something in the account's folder that the new login cannot get past
        std::fs::write(s.folder.join("broken"), "").unwrap();
        let before = files(&s.folder);
        let primary = primaries(s.dir.path());
        sign_in_as(
            s.dir.path(),
            provider,
            "a@example.com",
            Some("Work"),
            "second",
        );
        let error = s.again(provider, "broken").unwrap_err().to_string();
        assert!(
            error.contains("The new login did not work in the account's folder."),
            "{provider:?}: {error}"
        );
        assert_eq!(
            files(&s.folder),
            before,
            "{provider:?}: the account's login changed"
        );
        assert_eq!(
            entries(&s.root),
            std::slice::from_ref(&s.folder),
            "{provider:?}"
        );
        assert_eq!(
            s.core.accounts.get(&s.account.id).unwrap(),
            s.account,
            "{provider:?}"
        );
        assert_eq!(primaries(s.dir.path()), primary, "{provider:?}");
    }
}

// S-AC-13 S-AC-14: "Sign in again" on an imported account signs in inside a new folder of Termplex's own and, for the
// same person, moves the account there: the row stops being the import's, the next sync does not import the profile
// again, and the reference app's folders keep their file list and times. Another person changes nothing.
#[test]
fn an_imported_account_moves_to_a_termplex_folder_on_reauth() {
    let dir = temp_dir();
    let other = dir.path().join("other-app");
    let profile = other.join("profiles").join("local-default");
    std::fs::create_dir_all(&profile).unwrap();
    for provider in [Provider::Claude, Provider::Codex] {
        let folder = other.join(format!("{provider:?}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(login_name(provider)), "the other app's login").unwrap();
    }
    {
        let db = rusqlite::Connection::open(profile.join("profile-state.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE profile_state_documents(domain TEXT PRIMARY KEY, payload TEXT);",
        )
        .unwrap();
        let settings = serde_json::json!({
            "claudeManagedAccounts": [{"id": "c", "email": "c@example.com", "managedAuthPath": other.join("Claude"), "managedAuthRuntime": "host"}],
            "codexManagedAccounts": [{"id": "x", "email": "x@example.com", "managedHomePath": other.join("Codex"), "managedHomeRuntime": "host", "workspaceLabel": "Work"}],
        });
        db.execute(
            "INSERT INTO profile_state_documents(domain, payload) VALUES ('settings', ?1)",
            [settings.to_string()],
        )
        .unwrap();
    }
    let data = dir.path().join("data");
    let core = core_with_primaries(dir.path(), &data, Some(other.clone()));
    let root = data.join("accounts");
    let theirs = stamps(&other);
    let primary = primaries(dir.path());
    for (provider, email, organization) in [
        (Provider::Claude, "c@example.com", None),
        (Provider::Codex, "x@example.com", Some("Work")),
    ] {
        let account = core
            .accounts
            .list()
            .unwrap()
            .into_iter()
            .find(|a| a.provider == provider)
            .expect("the import adds the account");
        assert_eq!(account.source.as_deref(), Some("orca"));
        use_cli(&core, provider, reauth_cli(dir.path(), provider));
        let again = |request: &str| {
            core.login
                .account_login(&core.accounts, provider, Some(&account.id), request, |_| {})
        };
        // another person: refused, and nothing changes
        sign_in_as(
            dir.path(),
            provider,
            "someone@example.com",
            organization,
            "other",
        );
        let error = again("other").unwrap_err();
        assert!(
            ac_core::error::ipc_error(&error).starts_with("[reauth_other_account] "),
            "{provider:?}: {error}"
        );
        assert_eq!(
            core.accounts.get(&account.id).unwrap(),
            account,
            "{provider:?}"
        );
        let staging = last_sign_in(dir.path(), provider);
        assert_eq!(staging.parent(), Some(root.as_path()), "{provider:?}");
        assert!(
            !staging.exists(),
            "{provider:?}: the temporary folder is left"
        );
        // the same person: the account moves into the folder the sign-in ran in
        sign_in_as(dir.path(), provider, email, organization, "new");
        let list = again("same").unwrap();
        let moved = list.iter().find(|a| a.id == account.id).unwrap();
        let folder = std::path::PathBuf::from(moved.config_dir.clone().unwrap());
        assert_eq!(folder, last_sign_in(dir.path(), provider), "{provider:?}");
        assert_eq!(folder.parent(), Some(root.as_path()), "{provider:?}");
        let p = format!("{provider:?}").to_lowercase();
        assert!(
            folder
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{p}-")),
            "{provider:?}: {}",
            folder.display()
        );
        assert_eq!(
            std::fs::read(folder.join(login_name(provider))).unwrap(),
            std::fs::read(dir.path().join(format!("as-{p}"))).unwrap(),
            "{provider:?}"
        );
        assert_eq!(
            (moved.source.as_deref(), moved.external_id.as_deref()),
            (None, None),
            "{provider:?}"
        );
        assert_eq!(moved.label, email, "{provider:?}");
        assert_eq!(moved.organization.as_deref(), organization, "{provider:?}");
    }
    assert_eq!(stamps(&other), theirs, "the other app's folders changed");
    // the next sync does not import the profiles again
    let moved = core.accounts.list().unwrap();
    let synced = core.sync_orca_accounts().unwrap();
    assert_eq!(synced.accounts, moved);
    assert_eq!(stamps(&other), theirs, "the other app's folders changed");
    // the new folders are Termplex's: "Sign in again" now moves the login file into them
    for (provider, email, organization) in [
        (Provider::Claude, "c@example.com", None),
        (Provider::Codex, "x@example.com", Some("Work")),
    ] {
        let account = moved.iter().find(|a| a.provider == provider).unwrap();
        use_cli(&core, provider, reauth_cli(dir.path(), provider));
        sign_in_as(dir.path(), provider, email, organization, "third");
        let list = core
            .login
            .account_login(&core.accounts, provider, Some(&account.id), "third", |_| {})
            .unwrap();
        let after = list.iter().find(|a| a.id == account.id).unwrap();
        assert_eq!(after.config_dir, account.config_dir, "{provider:?}");
        assert_ne!(
            last_sign_in(dir.path(), provider).to_string_lossy(),
            account.config_dir.as_deref().unwrap(),
            "{provider:?}"
        );
    }
    assert_eq!(entries(&root).len(), 2);
    assert_eq!(primaries(dir.path()), primary);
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
    // who the next sign-in is: codex@example.com in `workspace`
    let sign_in_to = |workspace: &str| {
        let mut rows = rows.clone();
        rows[4]["msg"]["result"]["account"]["workspaceName"] = workspace.into();
        std::fs::write(
            &fixture,
            rows.iter()
                .map(|row| format!("{row}\n"))
                .collect::<String>(),
        )
        .unwrap();
    };
    sign_in_to("Work");
    std::fs::write(&program, format!("@echo off\r\nif \"%1\"==\"app-server\" goto server\r\nif not exist \"%CODEX_HOME%\" exit /b 3\r\necho https://auth.openai.com/oauth/authorize?state=test 1>&2\r\necho login>\"%CODEX_HOME%\\auth.json\"\r\nexit /b 0\r\n:server\r\nset \"AC_FAKE_FIXTURE={}\"\r\n\"{}\"\r\nexit /b 0\r\n", fixture.display(), env!("CARGO_BIN_EXE_fake-agent"))).unwrap();
    core.settings
        .set(ac_core::model::SettingsPatch {
            codex_path: Some(Some(program.to_string_lossy().into())),
            ..Default::default()
        })
        .unwrap();
    let urls = Arc::new(Mutex::new(Vec::new()));
    let captured = urls.clone();
    let first = core
        .account_login(Provider::Codex, None, "first", move |url| {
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
    sign_in_to("Personal");
    let list = core
        .account_login(Provider::Codex, None, "second", |_| {})
        .unwrap();
    assert_eq!(
        list.len(),
        2,
        "the same Codex email in another workspace is another account"
    );
    let selected = list.iter().find(|a| a.is_default).unwrap().id.clone();
    assert_ne!(selected, first.id);
    sign_in_to("Work");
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

/// A fake `claude` whose sign-in prints its link as the real CLI does when the browser cannot come back, then waits for a
/// line on its input and writes what it read to `got-code`. It signs in only after that line came. Asked who is signed in,
/// it answers paste@example.com once its login file is there.
fn paste_code_cli(dir: &std::path::Path) -> String {
    let program = dir.join("claude-paste.cmd");
    std::fs::write(
        &program,
        format!(
            "@echo off\r\nif \"%1 %2\"==\"auth status\" goto status\r\necho Opening browser to sign in\r\necho If the browser did not open, visit: https://claude.ai/oauth/authorize?code=true^&client_id=abc^&state=xyz\r\n<nul set /p =Paste code here if prompted ^> \r\nset \"CODE=\"\r\nset /p CODE=\r\n>\"{got}\" echo(%CODE%\r\nif not defined CODE exit /b 1\r\necho pasted>\"%CLAUDE_CONFIG_DIR%\\.credentials.json\"\r\nexit /b 0\r\n:status\r\nif not exist \"%CLAUDE_CONFIG_DIR%\\.credentials.json\" (echo {{\"loggedIn\":false}}& exit /b 1)\r\necho {{\"loggedIn\":true,\"email\":\"paste@example.com\"}}\r\nexit /b 0\r\n",
            got = dir.join("got-code").display()
        ),
    )
    .unwrap();
    program.to_string_lossy().into_owned()
}

// S-AC-7: the Claude sign-in's link reaches the window as soon as the CLI prints it, and a code pasted in the window is
// the CLI's next input line. A code is at most 512 characters with no control character; a refused one never reaches
// the CLI, and there is nothing to write to once the sign-in ended.
#[test]
fn claude_sign_in_shows_its_link_and_takes_a_pasted_code() {
    use ac_core::login::parse_login_url;
    let dir = temp_dir();
    let data = dir.path().join("data");
    let core = core_with_primaries(dir.path(), &data, None);
    let primary = primaries(dir.path());
    use_cli(&core, Provider::Claude, paste_code_cli(dir.path()));
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = Mutex::new(tx);
    let (login, accounts) = (core.login.clone(), core.accounts.clone());
    let thread = std::thread::spawn(move || {
        login.account_login(&accounts, Provider::Claude, None, "paste", move |url| {
            let _ = tx.lock().unwrap().send(url);
        })
    });
    let mut wrong = Vec::new();
    let link = "https://claude.ai/oauth/authorize?code=true&client_id=abc&state=xyz";
    match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(url) if url == link => {}
        other => wrong.push(format!("the link did not reach on_url: {other:?}")),
    }
    for (bad, case) in [
        ("two\nlines", "a newline"),
        ("bell\u{7}", "a control character"),
        (&*"x".repeat(513), "513 characters"),
    ] {
        if core.login.account_login_code("paste", bad).is_ok() {
            wrong.push(format!("a code with {case} was taken"));
        }
    }
    match core.login.account_login_code("nobody", "abc") {
        Err(error) if error.code() == ac_core::error::ErrorCode::NotFound => {}
        other => wrong.push(format!("a code for no sign-in: {other:?}")),
    }
    if let Err(error) = core.login.account_login_code("paste", " the-pasted-code ") {
        wrong.push(format!("the code was refused: {error:?}"));
    }
    let result = thread.join().unwrap();
    let got = std::fs::read_to_string(dir.path().join("got-code")).unwrap_or_default();
    if got.trim() != "the-pasted-code" {
        wrong.push(format!("the CLI read {got:?} instead of the code"));
    }
    match &result {
        Ok(list) if list.len() == 1 && list[0].label == "paste@example.com" => {}
        other => wrong.push(format!("the sign-in: {other:?}")),
    }
    match core.login.account_login_code("paste", "late") {
        Err(error) if error.code() == ac_core::error::ErrorCode::NotFound => {}
        other => wrong.push(format!("a code after the sign-in ended: {other:?}")),
    }
    // the parser takes Claude's own sign-in pages, and still no other host
    for (text, parsed) in [
        (link, Some(link)),
        (
            "https://claude.com/cai/oauth/authorize?state=x",
            Some("https://claude.com/cai/oauth/authorize?state=x"),
        ),
        ("https://claude.ai.evil.example/oauth/authorize", None),
        ("https://claude.ai@evil.example/oauth/authorize", None),
        ("http://claude.ai/oauth/authorize", None),
        ("https://claude.ai/settings", None),
    ] {
        if parse_login_url(text).as_deref() != parsed {
            wrong.push(format!("parse_login_url({text:?}) is not {parsed:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(primaries(dir.path()), primary);
}

// S-AC-3: a Codex sign-in as an account already added (the same e-mail in any case, and the same workspace) is refused.
// Its new folder goes; the existing account's folder, its row and the selection stay as they were.
#[test]
fn a_second_codex_account_with_the_same_workspace_is_refused() {
    let s = signed_in(Provider::Codex);
    assert!(s.account.is_default, "a Codex add selects");
    let before = files(&s.folder);
    let folder_time = std::fs::metadata(&s.folder).unwrap().modified().unwrap();
    let primary = primaries(s.dir.path());
    sign_in_as(
        s.dir.path(),
        Provider::Codex,
        "A@Example.com",
        Some("Work"),
        "second",
    );
    let result =
        s.core
            .login
            .account_login(&s.core.accounts, Provider::Codex, None, "second", |_| {});
    assert_eq!(
        s.core.accounts.list().unwrap(),
        std::slice::from_ref(&s.account),
        "the second Codex account was added"
    );
    let error = result.expect_err("a duplicate Codex account was added");
    assert_eq!(
        ac_core::error::ipc_error(&error),
        "[codex_account_exists] This Codex account is already added."
    );
    s.unchanged(&before, folder_time, &primary, "a second Codex account");
}

// S-AC-3: the same Codex e-mail in another workspace is another account, and the Codex add selects it.
#[test]
fn the_same_codex_email_in_another_workspace_is_added() {
    let s = signed_in(Provider::Codex);
    let before = files(&s.folder);
    sign_in_as(
        s.dir.path(),
        Provider::Codex,
        "a@example.com",
        Some("Personal"),
        "second",
    );
    let list = s
        .core
        .account_login(Provider::Codex, None, "second", |_| {})
        .unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let added = list.iter().find(|a| a.id != s.account.id).unwrap();
    assert_eq!(
        (
            added.label.as_str(),
            added.organization.as_deref(),
            added.is_default
        ),
        ("a@example.com", Some("Personal"), true)
    );
    assert_ne!(added.config_dir, s.account.config_dir);
    assert_eq!(
        files(&s.folder),
        before,
        "the first account's folder changed"
    );
}

// S-AC-4: the login process already succeeded, but its identity reply arrives after cancellation.
#[test]
fn cancelled_login_discards_a_late_successful_identity_reply() {
    let s = signed_in(Provider::Claude);
    let before = files(&s.folder);
    let folder_time = std::fs::metadata(&s.folder).unwrap().modified().unwrap();
    let primary = primaries(s.dir.path());
    let program = s.dir.path().join("claude-reauth.cmd");
    let script = std::fs::read_to_string(&program).unwrap().replace(
        ":status\r\n",
        ":status\r\necho ready>\"%~dp0checking\"\r\n:check\r\nif not exist \"%~dp0release\" goto check\r\n",
    );
    std::fs::write(program, script).unwrap();
    std::thread::scope(|scope| {
        let login = scope.spawn(|| s.again(Provider::Claude, "late"));
        wait_until("identity check", || s.dir.path().join("checking").exists());
        s.core.login.cancel_account_login("late");
        std::fs::write(s.dir.path().join("release"), "").unwrap();
        assert!(login
            .join()
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("cancelled"));
    });
    s.unchanged(&before, folder_time, &primary, "late identity");
}

// DC-68: even a successful Codex add must wait for permission to stop existing work.
#[test]
fn codex_login_reviews_an_active_system_default_session_before_selecting() {
    use ac_core::model::{
        AddMode, AddProjectInput, AgentKind, CreateSessionInput, SessionMode, SettingsPatch,
    };
    let dir = temp_dir();
    let data = dir.path().join("data");
    let sink = RecordingSink::new();
    let primary = dir.path().join("default-codex");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&primary).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    let core =
        Core::open_with_primaries(&data, sink.clone(), &[(Provider::Codex, primary)]).unwrap();
    let project = core
        .projects
        .add(AddProjectInput {
            path: project.to_string_lossy().into_owned(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    let gate = dir.path().join("gate.jsonl");
    std::fs::write(&gate,r#"{"_dir":"host->cli","msg":{"type":"control_request","request":{"subtype":"interrupt"}}}"#).unwrap();
    let mut launch = core.settings.get().unwrap().agents_launch;
    launch.codex.env = vec![(
        "AC_FAKE_FIXTURE".into(),
        gate.to_string_lossy().into_owned(),
    )];
    core.settings
        .set(SettingsPatch {
            agents_launch: Some(launch),
            codex_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            ..Default::default()
        })
        .unwrap();
    let session = core
        .create_session(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Codex,
            mode: SessionMode::Terminal,
            ..Default::default()
        })
        .unwrap();
    assert!(core.pty.is_alive(&session.id));
    use_cli(
        &core,
        Provider::Codex,
        reauth_cli(dir.path(), Provider::Codex),
    );
    sign_in_as(
        dir.path(),
        Provider::Codex,
        "new@example.com",
        Some("Work"),
        "new",
    );
    let added = core
        .account_login(Provider::Codex, None, "auto", |_| {})
        .unwrap()
        .remove(0);
    assert!(!added.is_default && core.pty.is_alive(&session.id));
    let review = sink
        .events()
        .into_iter()
        .find_map(|e| match e {
            ac_core::events::CoreEvent::AccountSwitchReview(r) => Some(r),
            _ => None,
        })
        .unwrap();
    assert_eq!(review.target_id.as_deref(), Some(added.id.as_str()));
    let offer = core
        .account_switch_confirm(&review.review.id, true)
        .unwrap()
        .unwrap();
    assert!(!offer.sessions[0].resumes);
    assert!(!core.pty.is_alive(&session.id));
    assert_eq!(
        core.accounts.current(Provider::Codex).unwrap().unwrap().id,
        added.id
    );
    core.shutdown();
}
