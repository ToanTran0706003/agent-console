use std::sync::Arc;

use rusqlite::params;
use serde_json::{Map, Value};

use crate::db::Db;
use crate::events::{CoreEvent, EventSink};
use crate::model::{AgentKind, Settings, SettingsPatch};
use crate::{CoreError, Result};

/// Reads and writes [`Settings`]. Storage is one row per top-level field of `Settings` in the
/// `settings` table: `key` is the field name, `value_json` the JSON of its value.
pub struct SettingsService {
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
}

impl SettingsService {
    pub fn new(db: Arc<Db>, sink: Arc<dyn EventSink>) -> SettingsService {
        SettingsService { db, sink }
    }

    /// The defaults with every stored value laid over them. A key this build does not know
    /// (written by a newer build) or a value it cannot decode is skipped with a warning.
    pub fn get(&self) -> Result<Settings> {
        let defaults = to_map(&Settings::default())?;
        let mut map = defaults.clone();
        for (key, raw) in self.stored()? {
            if !defaults.contains_key(&key) {
                tracing::warn!("ignoring unknown setting {key:?}");
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(&raw) else {
                tracing::warn!("ignoring setting {key:?}: stored value is not JSON: {raw}");
                continue;
            };
            let mut candidate = map.clone();
            candidate.insert(key.clone(), value);
            if serde_json::from_value::<Settings>(Value::Object(candidate.clone())).is_ok() {
                map = candidate;
            } else {
                tracing::warn!("ignoring setting {key:?}: cannot decode {raw}");
            }
        }
        serde_json::from_value(Value::Object(map)).map_err(invalid)
    }

    /// Applies the patch, stores the settings it names (and only those), emits `SettingsChanged`.
    pub fn set(&self, patch: SettingsPatch) -> Result<Settings> {
        if let Some(scale) = patch.ui_scale {
            if ![80, 90, 100, 110, 125, 150].contains(&scale) {
                return Err(CoreError::Invalid(
                    "ui_scale must be one of 80, 90, 100, 110, 125, 150".into(),
                ));
            }
        }
        if let Some(crate::model::BranchPrefix::Custom(text)) = &patch.default_branch_prefix {
            if text.trim().is_empty() {
                return Err(CoreError::Invalid(
                    "Enter a prefix or choose another option".into(),
                ));
            }
        }
        for (agent, defaults) in [
            (AgentKind::Claude, &patch.claude_defaults),
            (AgentKind::Codex, &patch.codex_defaults),
        ] {
            if let Some(defaults) = defaults {
                if !defaults.permission_mode.supported_by(agent) {
                    return Err(CoreError::Invalid(format!(
                        "{agent:?} sessions cannot start in {} mode",
                        defaults.permission_mode.name()
                    )));
                }
            }
        }
        // A serialized patch holds exactly the keys it names (`None` fields are skipped).
        let touched = to_map(&patch)?;
        let mut next = self.get()?;
        next.apply(patch);
        let next = to_map(&next)?;
        {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            for key in touched.keys() {
                if let Some(value) = next.get(key) {
                    tx.execute(
                        "INSERT INTO settings(key, value_json) VALUES (?1, ?2) \
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                        params![key, value.to_string()],
                    )?;
                }
            }
            tx.commit()?;
        }
        let saved = self.get()?;
        self.sink.emit(CoreEvent::SettingsChanged(saved.clone()));
        Ok(saved)
    }

    fn stored(&self) -> Result<Vec<(String, String)>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare("SELECT key, value_json FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

fn to_map<T: serde::Serialize>(v: &T) -> Result<Map<String, Value>> {
    match serde_json::to_value(v).map_err(invalid)? {
        Value::Object(m) => Ok(m),
        other => Err(CoreError::Invalid(format!(
            "settings are not a JSON object: {other}"
        ))),
    }
}

fn invalid(e: serde_json::Error) -> CoreError {
    CoreError::Invalid(format!("settings: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use crate::model::{Language, Theme};

    fn service() -> (SettingsService, Arc<Db>, Arc<RecordingSink>) {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let sink = RecordingSink::new();
        (SettingsService::new(db.clone(), sink.clone()), db, sink)
    }

    fn keys(db: &Db) -> Vec<String> {
        let conn = db.conn();
        let mut stmt = conn
            .prepare("SELECT key FROM settings ORDER BY key")
            .unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn set_stores_only_the_keys_the_patch_names() {
        let (svc, db, _) = service();
        svc.set(SettingsPatch {
            language: Some(Language::En),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(keys(&db), vec!["language"]);
        svc.set(SettingsPatch {
            theme: Some(Theme::Dark),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(keys(&db), vec!["language", "theme"]);
    }

    #[test]
    fn set_with_null_clears_a_stored_path() {
        let (svc, _, _) = service();
        let path = Some(Some("C:\\tools\\claude.exe".to_string()));
        let s = svc
            .set(SettingsPatch {
                claude_path: path,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(s.claude_path.as_deref(), Some("C:\\tools\\claude.exe"));
        let s = svc
            .set(SettingsPatch {
                claude_path: Some(None),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(s.claude_path, None);
        assert_eq!(svc.get().unwrap().claude_path, None);
    }

    #[test]
    fn get_skips_a_bad_value_but_keeps_the_good_ones() {
        let (svc, db, _) = service();
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('theme', '\"purple\"'), ('language', '\"en\"'), ('keep_awake', 'not json')",
                [],
            )
            .unwrap();
        let s = svc.get().unwrap();
        assert_eq!(s.theme, Theme::System);
        assert_eq!(s.language, Language::En);
        assert_eq!(s.keep_awake, Settings::default().keep_awake);
    }
}
