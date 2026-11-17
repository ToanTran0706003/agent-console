use std::sync::Arc;

use ac_core::db::Db;
use ac_core::events::RecordingSink;
use ac_core::model::{Settings, SettingsPatch};
use ac_core::settings::SettingsService;
use serde_json::json;

// S-SE-1
#[test]
fn default_scale_is_100() {
    assert_eq!(
        serde_json::to_value(Settings::default()).unwrap()["ui_scale"],
        100
    );
}

// S-SE-1
#[test]
fn old_settings_json_loads_with_scale_100() {
    let mut old = serde_json::to_value(Settings::default()).unwrap();
    old.as_object_mut().unwrap().remove("ui_scale");
    let loaded: Settings = serde_json::from_value(old).unwrap();
    assert_eq!(serde_json::to_value(loaded).unwrap()["ui_scale"], 100);
}

// S-SE-1
#[test]
fn rejects_unsupported_scale_without_saving_or_emitting() {
    let sink = RecordingSink::new();
    let service = SettingsService::new(Arc::new(Db::open_in_memory().unwrap()), sink.clone());
    let patch: SettingsPatch = serde_json::from_value(json!({ "ui_scale": 95 })).unwrap();
    let error = service.set(patch).unwrap_err().to_string();
    assert!(error.contains("ui_scale"), "{error}");
    assert!(error.contains("80, 90, 100, 110, 125, 150"), "{error}");
    assert_eq!(
        serde_json::to_value(service.get().unwrap()).unwrap()["ui_scale"],
        100
    );
    assert!(sink.events().is_empty());
}

// S-SE-1
#[test]
fn allowed_scales_are_saved() {
    let service = SettingsService::new(
        Arc::new(Db::open_in_memory().unwrap()),
        RecordingSink::new(),
    );
    for scale in [80, 90, 100, 110, 125, 150] {
        let patch = serde_json::from_value(json!({ "ui_scale": scale })).unwrap();
        service.set(patch).unwrap();
        assert_eq!(
            serde_json::to_value(service.get().unwrap()).unwrap()["ui_scale"],
            scale
        );
    }
}
