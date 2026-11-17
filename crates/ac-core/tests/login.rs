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
    wait_until("the end of the closed login", || {
        ended(&sink, &id).is_some()
    });
}

#[test]
fn the_login_command_is_the_clis_own_sign_in() {
    use ac_core::login::login_command;
    let (program, args) = login_command(Provider::Claude, None);
    assert_eq!(
        (program.as_str(), args),
        (
            "cmd.exe",
            ["/D", "/C", "claude", "auth", "login"]
                .map(String::from)
                .to_vec()
        )
    );
    let (program, args) = login_command(Provider::Codex, None);
    assert_eq!(
        (program.as_str(), args),
        (
            "cmd.exe",
            ["/D", "/C", "codex", "login"].map(String::from).to_vec()
        )
    );
    let (program, args) = login_command(Provider::Codex, Some(r"D:\tools\codex.exe"));
    assert_eq!(
        (program.as_str(), args),
        (r"D:\tools\codex.exe", vec!["login".to_string()])
    );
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
