use ac_core::{
    events::{CoreEvent, RecordingSink},
    model::SettingsPatch,
    Core,
};
use serde_json::{json, Value};

// S-SE-6
#[test]
fn keybindings_file_created_at_open_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let _core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let path = dir.path().join("keybindings.json");
    assert!(path.is_file(), "Core::open must create keybindings.json");
    let value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(value, json!({"bindings":{}, "terminal_policy":"app_first"}));
}

// S-SE-6
#[test]
fn keybindings_ui_write_replaces_file_without_leaving_temps() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let patch: SettingsPatch = serde_json::from_value(json!({
        "shortcuts":{"bindings":{"palette":["Alt+P"]},"terminal_policy":"terminal_first"}
    }))
    .unwrap();
    core.settings.set(patch).unwrap();
    let value: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("keybindings.json")).unwrap())
            .unwrap();
    assert_eq!(
        value,
        json!({"bindings":{"palette":["Alt+P"]},"terminal_policy":"terminal_first"})
    );
    assert!(!std::fs::read_dir(dir.path()).unwrap().any(|entry| entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".tmp")));
}

// S-SE-6
#[test]
fn keybindings_reload_applies_valid_entries_in_one_settings_write() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(
        core.keybindings_path(),
        dir.path().join("keybindings.json").to_string_lossy()
    );
    std::fs::write(
        core.keybindings_path(),
        serde_json::to_vec(&json!({
            "bindings":{"palette":["Alt+P"],"create":[],"unknown":["Ctrl+K"],"sidebar":["Hyper+K"]}
        }))
        .unwrap(),
    )
    .unwrap();
    let before = sink.events().len();
    let result = core.keybindings_reload().unwrap();
    assert_eq!(result.applied, 2);
    assert_eq!(result.invalid.len(), 2);
    assert!(result
        .invalid
        .iter()
        .any(|issue| issue.action.as_deref() == Some("unknown")));
    assert!(result
        .invalid
        .iter()
        .any(|issue| issue.action.as_deref() == Some("sidebar")
            && issue.binding.as_deref() == Some("Hyper+K")));
    let saved = core.settings.get().unwrap().shortcuts;
    assert_eq!(saved.bindings["palette"], vec!["Alt+P"]);
    assert!(saved.bindings["create"].is_empty());
    assert!(!saved.bindings.contains_key("sidebar"));
    assert_eq!(
        sink.events()[before..]
            .iter()
            .filter(|e| matches!(e, CoreEvent::SettingsChanged(_)))
            .count(),
        1
    );
    let file: Value =
        serde_json::from_slice(&std::fs::read(core.keybindings_path()).unwrap()).unwrap();
    assert_eq!(
        file,
        json!({"bindings":{"palette":["Alt+P"],"create":[]},"terminal_policy":"app_first"})
    );
}

// S-SE-6, S-SH-4 (M28-T10): the tab rows of Settings › Shortcuts can be rebound, from the file and from the pane
#[test]
fn keybindings_reload_accepts_the_tab_actions() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    let bindings = json!({
        "tab-cycle": ["Ctrl+Alt+]", "Ctrl+Alt+["],
        "tab-recent": ["Alt+Tab", "Alt+Shift+Tab"],
        "tab-number": ["Ctrl+Alt+1", "Ctrl+Alt+2", "Ctrl+Alt+3", "Ctrl+Alt+4", "Ctrl+Alt+5", "Ctrl+Alt+6", "Ctrl+Alt+7", "Ctrl+Alt+8", "Ctrl+Alt+9"],
        "close-tab": ["Ctrl+Alt+W"],
        "close-file-tab": ["Ctrl+Shift+W"],
        "reopen-tab": ["Ctrl+Alt+T"],
        "nav-back": ["Alt+ArrowLeft"],
        "nav-forward": ["Alt+ArrowRight"],
        "pin-tab": ["Ctrl+Alt+P"],
        "move-tab-left": ["Ctrl+Alt+ArrowLeft"],
        "move-tab-right": ["Ctrl+Alt+ArrowRight"],
        "new-tab": ["Ctrl+T"]
    });
    std::fs::write(
        core.keybindings_path(),
        serde_json::to_vec(&json!({ "bindings": bindings })).unwrap(),
    )
    .unwrap();
    let result = core.keybindings_reload().unwrap();
    assert!(result.invalid.is_empty(), "{:?}", result.invalid);
    assert_eq!(result.applied, 12);
    assert_eq!(
        serde_json::to_value(core.settings.get().unwrap().shortcuts.bindings).unwrap(),
        bindings
    );
    // the pane saves through the settings block, with the same check
    let patch: SettingsPatch = serde_json::from_value(json!({
        "shortcuts":{"bindings":{"reopen-tab":["Ctrl+Shift+Y"]},"terminal_policy":"app_first"}
    }))
    .unwrap();
    core.settings.set(patch).unwrap();
    assert_eq!(
        core.settings.get().unwrap().shortcuts.bindings["reopen-tab"],
        vec!["Ctrl+Shift+Y"]
    );
}

// S-SE-6
#[test]
fn keybindings_reload_broken_json_preserves_block_and_file() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let before = core.settings.get().unwrap();
    let events = sink.events().len();
    let bytes = b"{broken JSON";
    std::fs::write(core.keybindings_path(), bytes).unwrap();
    let error = core.keybindings_reload().unwrap_err().to_string();
    assert!(
        error.starts_with("could not parse keybindings file: "),
        "{error}"
    );
    assert_eq!(core.settings.get().unwrap(), before);
    assert_eq!(std::fs::read(core.keybindings_path()).unwrap(), bytes);
    assert_eq!(sink.events().len(), events);
}

// S-SE-6
#[test]
fn keybindings_reload_rejects_oversized_file_before_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let before = core.settings.get().unwrap();
    let events = sink.events().len();
    for extra in [0, 1, 100_000] {
        let mut bytes = vec![b' '; 256 * 1024 + extra];
        bytes[..2].copy_from_slice(b"{}");
        std::fs::write(core.keybindings_path(), &bytes).unwrap();
        if extra == 0 {
            assert_eq!(core.keybindings_reload().unwrap().applied, 0);
        } else {
            let events = sink.events().len();
            assert_eq!(
                core.keybindings_reload().unwrap_err().to_string(),
                "keybindings file is larger than 256 KiB"
            );
            assert_eq!(sink.events().len(), events);
        }
        assert_eq!(core.settings.get().unwrap(), before);
        if extra != 0 {
            assert_eq!(std::fs::read(core.keybindings_path()).unwrap(), bytes);
        }
    }
    assert_eq!(sink.events().len(), events + 1);
    // Oversized malformed input must fail the size check, not JSON parsing.
    let bytes = vec![b'['; 256 * 1024 + 1];
    std::fs::write(core.keybindings_path(), &bytes).unwrap();
    let events = sink.events().len();
    assert_eq!(
        core.keybindings_reload().unwrap_err().to_string(),
        "keybindings file is larger than 256 KiB"
    );
    assert_eq!(core.settings.get().unwrap(), before);
    assert_eq!(std::fs::read(core.keybindings_path()).unwrap(), bytes);
    assert_eq!(sink.events().len(), events);
}

// S-SE-6
#[test]
fn keybindings_reload_deep_json_preserves_block_file_and_events() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let before = core.settings.get().unwrap();
    let events = sink.events().len();
    let bytes = format!("{}0{}", "[".repeat(10_000), "]".repeat(10_000));
    std::fs::write(core.keybindings_path(), bytes.as_bytes()).unwrap();
    let error = core.keybindings_reload().unwrap_err().to_string();
    assert!(
        error.starts_with("could not parse keybindings file: "),
        "{error}"
    );
    assert!(error.contains("recursion limit exceeded"), "{error}");
    assert_eq!(core.settings.get().unwrap(), before);
    assert_eq!(
        std::fs::read(core.keybindings_path()).unwrap(),
        bytes.as_bytes()
    );
    assert_eq!(sink.events().len(), events);
}

// S-SE-6
#[test]
fn keybindings_reload_policy_and_malformed_entries_keep_previous_values() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.settings.set(serde_json::from_value(json!({"shortcuts":{
        "bindings":{"session-cycle":["Alt+ArrowUp","Alt+ArrowDown"]},"terminal_policy":"app_first"
    }})).unwrap()).unwrap();
    std::fs::write(core.keybindings_path(), r#"{"bindings":{"session-cycle":["Alt+P","bad key"],"create":"Ctrl+K"},"terminal_policy":"terminal_first"}"#).unwrap();
    let report = core.keybindings_reload().unwrap();
    assert_eq!(report.applied, 1);
    assert_eq!(report.invalid.len(), 2);
    let before = core.settings.get().unwrap().shortcuts;
    assert_eq!(
        before.bindings["session-cycle"],
        vec!["Alt+ArrowUp", "Alt+ArrowDown"]
    );
    assert_eq!(
        serde_json::to_value(&before).unwrap()["terminal_policy"],
        "terminal_first"
    );
    std::fs::write(
        core.keybindings_path(),
        r#"{"bindings":null,"terminal_policy":"invalid"}"#,
    )
    .unwrap();
    let report = core.keybindings_reload().unwrap();
    assert_eq!(report.applied, 0);
    assert_eq!(report.invalid.len(), 2);
    assert!(report
        .invalid
        .iter()
        .any(|issue| issue.reason.contains("terminal_policy")));
    assert_eq!(core.settings.get().unwrap().shortcuts, before);
}

// S-SE-6
#[test]
fn keybindings_reload_missing_unreadable_and_nonobject_do_not_write_settings() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    let before = core.settings.get().unwrap();
    let events = sink.events().len();
    std::fs::remove_file(core.keybindings_path()).unwrap();
    assert!(core
        .keybindings_reload()
        .unwrap_err()
        .to_string()
        .starts_with("could not read keybindings file: "));
    assert!(!std::path::Path::new(&core.keybindings_path()).exists());
    std::fs::create_dir(core.keybindings_path()).unwrap();
    assert!(core
        .keybindings_reload()
        .unwrap_err()
        .to_string()
        .starts_with("could not read keybindings file: "));
    std::fs::remove_dir(core.keybindings_path()).unwrap();
    std::fs::write(core.keybindings_path(), b"[]").unwrap();
    assert_eq!(
        core.keybindings_reload().unwrap_err().to_string(),
        "keybindings file must contain a JSON object"
    );
    assert_eq!(std::fs::read(core.keybindings_path()).unwrap(), b"[]");
    assert_eq!(core.settings.get().unwrap(), before);
    assert_eq!(sink.events().len(), events);
}

// S-SE-6
#[test]
fn keybindings_file_write_failure_does_not_fail_settings_and_existing_file_is_not_imported_at_open()
{
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keybindings.json");
    std::fs::write(&path, b"manual edits").unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"manual edits");
    assert!(core.settings.get().unwrap().shortcuts.bindings.is_empty());
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let before = sink.events().len();
    let saved = core
        .settings
        .set(
            serde_json::from_value(json!({"shortcuts":{"bindings":{"palette":["Alt+P"]}}}))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(saved.shortcuts.bindings["palette"], vec!["Alt+P"]);
    assert_eq!(core.settings.get().unwrap().shortcuts, saved.shortcuts);
    assert_eq!(
        sink.events()[before..]
            .iter()
            .filter(|e| matches!(e, CoreEvent::SettingsChanged(_)))
            .count(),
        1
    );
    assert!(!std::fs::read_dir(dir.path()).unwrap().any(|entry| entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".tmp")));
}
