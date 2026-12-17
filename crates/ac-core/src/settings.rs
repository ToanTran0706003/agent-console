use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex, PoisonError,
};

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{Map, Value};

use crate::db::Db;
use crate::events::{CoreEvent, EventSink};
use crate::model::{AgentKind, Settings, SettingsPatch};
use crate::{CoreError, Result};

pub(crate) fn permission_deadline(
    seconds: u64,
) -> Result<(chrono::DateTime<Utc>, tokio::time::Instant)> {
    let invalid_timeout = || CoreError::Invalid("permission timeout is out of range".into());
    let duration = i64::try_from(seconds)
        .ok()
        .and_then(chrono::Duration::try_seconds)
        .ok_or_else(invalid_timeout)?;
    let deadline = Utc::now()
        .checked_add_signed(duration)
        .ok_or_else(invalid_timeout)?;
    let timer = tokio::time::Instant::now()
        .checked_add((deadline - Utc::now()).to_std().unwrap_or_default())
        .ok_or_else(invalid_timeout)?;
    Ok((deadline, timer))
}

/// Reads and writes [`Settings`]. Storage is one row per top-level field of `Settings` in the
/// `settings` table: `key` is the field name, `value_json` the JSON of its value.
pub struct SettingsService {
    reconnect_runtimes: Mutex<Vec<std::sync::Weak<crate::sessions::terminal::TerminalRuntime>>>,
    db: Arc<Db>,
    sink: Arc<dyn EventSink>,
    keybindings_path: Option<std::path::PathBuf>,
    pub(crate) shortcuts_lock: Mutex<()>,
    pub(crate) cleanup_lock: Mutex<()>,
    pub(crate) cleanup_revision: AtomicU64,
    pub(crate) background_lock: Mutex<()>,
    pub(crate) background_import_lock: Mutex<()>,
    #[cfg(test)]
    pub(crate) block_validation_hook: Option<fn(&str) -> Result<()>>,
    #[cfg(test)]
    pub(crate) search_backfill_hook: Option<Box<dyn Fn(usize) + Send + Sync>>,
    #[cfg(test)]
    pub(crate) before_write_hook: Option<Box<dyn Fn() + Send + Sync>>,
}

impl SettingsService {
    pub fn new(db: Arc<Db>, sink: Arc<dyn EventSink>) -> SettingsService {
        SettingsService {
            reconnect_runtimes: Mutex::new(Vec::new()),
            db,
            sink,
            keybindings_path: None,
            shortcuts_lock: Mutex::new(()),
            cleanup_lock: Mutex::new(()),
            cleanup_revision: AtomicU64::new(0),
            background_lock: Mutex::new(()),
            background_import_lock: Mutex::new(()),
            #[cfg(test)]
            block_validation_hook: None,
            #[cfg(test)]
            search_backfill_hook: None,
            #[cfg(test)]
            before_write_hook: None,
        }
    }

    pub(crate) fn register_reconnect(
        &self,
        runtime: std::sync::Weak<crate::sessions::terminal::TerminalRuntime>,
    ) {
        self.reconnect_runtimes.lock().unwrap().push(runtime);
    }

    pub(crate) fn with_keybindings_file(mut self, path: std::path::PathBuf) -> Self {
        self.keybindings_path = Some(path);
        self
    }

    /// The defaults with every stored value laid over them. A key this build does not know
    /// (written by a newer build) or a value it cannot decode is skipped with a warning.
    pub fn get(&self) -> Result<Settings> {
        self.read(false)
    }

    /// Read settings for editing. An unreadable block leaves the whole editor's save gate closed.
    pub fn get_for_editing(&self) -> Result<Settings> {
        self.read(true)
    }

    fn read(&self, strict: bool) -> Result<Settings> {
        let defaults = to_map(&Settings::default())?;
        let mut map = defaults.clone();
        for (key, raw) in self.stored()? {
            if !defaults.contains_key(&key) {
                tracing::warn!("ignoring unknown setting {key:?}");
                continue;
            }
            match decode_stored(&map, &key, &raw) {
                Ok(value) => {
                    map.insert(key, value);
                }
                Err(error) if strict => return Err(error),
                Err(_) => {
                    tracing::warn!(key = ?key, "ignoring setting: cannot decode stored value")
                }
            }
        }
        let mut settings: Settings = serde_json::from_value(Value::Object(map)).map_err(invalid)?;
        settings.terminal.upgrade_defaults();
        // S-RS-5: a scrollback stored before the cap reads as the cap, so the block stays valid to write back
        settings.terminal.scrollback = settings
            .terminal
            .scrollback
            .min(crate::settings_blocks::terminal::SCROLLBACK_MAX);
        Ok(settings)
    }

    /// Applies the patch, stores the settings it names (and only those), emits `SettingsChanged`.
    pub fn set(&self, patch: SettingsPatch) -> Result<Settings> {
        let _shortcuts = patch.shortcuts.as_ref().map(|_| {
            self.shortcuts_lock
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        });
        let _cleanup = patch.cleanup.as_ref().map(|_| {
            self.cleanup_lock
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        });
        let _background = patch.background.as_ref().map(|_| {
            self.background_lock
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        });
        self.set_inner(patch, false, false)
    }

    /// Caller holds cleanup_lock: receipts/confirmation cannot race a rule update.
    pub(crate) fn save_cleanup(
        &self,
        block: crate::settings_blocks::CleanupSettings,
    ) -> Result<()> {
        self.set_inner(
            SettingsPatch {
                cleanup: Some(block),
                ..Default::default()
            },
            true,
            false,
        )?;
        Ok(())
    }

    /// Caller holds background_lock, serializing file lifetime with settings updates.
    pub(crate) fn save_background(
        &self,
        block: crate::settings_blocks::BackgroundSettings,
    ) -> Result<Settings> {
        self.set_inner(
            SettingsPatch {
                background: Some(block),
                ..Default::default()
            },
            false,
            true,
        )
    }

    pub(crate) fn set_inner(
        &self,
        mut patch: SettingsPatch,
        trusted_cleanup: bool,
        trusted_background: bool,
    ) -> Result<Settings> {
        if let Some(seconds) = patch.permission_timeout_secs {
            permission_deadline(seconds)?;
        }
        if let Some(Some(value)) = &patch.worktree_root {
            let trimmed = value.trim();
            if trimmed.contains('\0')
                || (!trimmed.is_empty() && !std::path::Path::new(trimmed).is_absolute())
            {
                return Err(CoreError::Invalid(
                    "worktree_root must be an absolute path without NUL".into(),
                ));
            }
            patch.worktree_root = Some((!trimmed.is_empty()).then(|| trimmed.to_owned()));
        }
        if let Some(block) = &patch.team {
            self.validate_block("team", block.validate())?;
        }
        if let Some(block) = &patch.background {
            self.validate_block("background", block.validate())?;
        }
        if let Some(block) = &patch.terminal {
            self.validate_block("terminal", block.validate())?;
        }
        if let Some(block) = &patch.hosts_ops {
            self.validate_block("hosts_ops", block.validate())?;
        }
        if let Some(block) = &patch.network {
            self.validate_block("network", block.validate())?;
        }
        if let Some(block) = &patch.agents_launch {
            self.validate_block("agents_launch", block.validate())?;
        }
        if let Some(block) = &patch.chat {
            self.validate_block("chat", block.validate())?;
        }
        if let Some(block) = &patch.appearance {
            self.validate_block("appearance", block.validate())?;
        }
        if let Some(block) = &patch.statusbar {
            self.validate_block("statusbar", block.validate())?;
        }
        if let Some(block) = &patch.notifications {
            self.validate_block("notifications", block.validate())?;
        }
        if let Some(block) = &patch.general {
            self.validate_block("general", block.validate())?;
        }
        if let Some(block) = &patch.quick_commands {
            self.validate_block("quick_commands", block.validate())?;
        }
        if let Some(block) = &patch.source_control {
            self.validate_block("source_control", block.validate())?;
        }
        if let Some(block) = &patch.worktree {
            self.validate_block("worktree", block.validate())?;
        }
        if let Some(block) = &patch.cleanup {
            self.validate_block("cleanup", block.validate())?;
        }
        if let Some(block) = &patch.usage {
            self.validate_block("usage", block.validate())?;
        }
        if let Some(block) = &patch.shortcuts {
            self.validate_block("shortcuts", block.validate())?;
        }
        if let Some(scale) = patch.ui_scale {
            if ![80, 90, 100, 110, 125, 150].contains(&scale) {
                return Err(CoreError::Invalid(
                    "ui_scale must be one of 80, 90, 100, 110, 125, 150".into(),
                ));
            }
        }
        if let Some(prefix) = &patch.default_branch_prefix {
            crate::projects::validate_branch_prefix(prefix)?;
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
        let mut cleanup_rules_changed = false;
        if let Some(block) = &mut patch.cleanup {
            let old = self.get()?.cleanup;
            if !trusted_cleanup {
                // A settings payload must never forge confirmation or erase receipts.
                block.runs = old.runs.clone();
                block.confirmed_rules_hash = old.confirmed_rules_hash.clone();
                block.confirmed_session_ids = old.confirmed_session_ids.clone();
            }
            if block.rules_hash() != old.rules_hash() {
                cleanup_rules_changed = true;
                // The cleanup service owns the confirmation it writes (it re-hashes after dropping dead pins).
                if !trusted_cleanup {
                    let reviewed =
                        old.confirmed_rules_hash.as_deref() == Some(old.rules_hash().as_str());
                    if reviewed && block.only_narrows(&old) {
                        // A rule off, more days or more pins can only shrink what the reviewed run removes: the
                        // review still holds (turning a rule off never asks, workspace-cleanup.14).
                        block
                            .confirmed_session_ids
                            .retain(|id| !block.pinned.contains(id));
                        block.confirmed_rules_hash = Some(block.rules_hash());
                    } else {
                        block.confirmed_rules_hash = None;
                        block.confirmed_session_ids.clear();
                    }
                }
            }
            block.runs.truncate(20);
        }
        if let Some(block) = &mut patch.background {
            if !trusted_background {
                let old = self.get()?.background;
                // Only import/clear may change the stored file reference and its metadata.
                block.file = old.file;
                block.source_name = old.source_name;
                block.animated = old.animated;
                block.width = old.width;
                block.height = old.height;
                block.bytes = old.bytes;
            }
        }
        // A serialized patch holds exactly the keys it names (`None` fields are skipped).
        let touched = to_map(&patch)?;
        let mut next = self.get()?;
        let previous_prefix = next.default_branch_prefix.clone();
        next.apply(patch);
        // The prefix is "for branches created in new worktrees": projects still on the old default follow the new one,
        // a project that chose its own keeps it. ponytail: a project set by hand to exactly the old default follows too;
        // store an explicit "inherit" in ProjectConfig if that ever matters.
        let prefix_moved = if next.default_branch_prefix != previous_prefix {
            Some((
                to_json(&next.default_branch_prefix)?,
                to_json(&previous_prefix)?,
            ))
        } else {
            None
        };
        let search_enabled = next.usage.session_search;
        let usage = next.usage.clone();
        let next = to_map(&next)?;
        let defaults = to_map(&Settings::default())?;
        let mut moved_projects = 0;
        let mut backfill_search = false;
        #[cfg(test)]
        if let Some(hook) = &self.before_write_hook {
            hook();
        }
        {
            let mut conn = self.db.conn();
            let tx = conn.transaction()?;
            for key in touched.keys() {
                let raw: Option<String> = tx
                    .query_row(
                        "SELECT value_json FROM settings WHERE key = ?1",
                        [key],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(raw) = raw {
                    decode_stored(&defaults, key, &raw)?;
                }
            }
            if touched.contains_key("usage") {
                // Decide from the flag protected by this write transaction, not the earlier snapshot.
                let stored: Option<String> = tx
                    .query_row(
                        "SELECT value_json FROM settings WHERE key='usage'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                let previous_search = stored
                    .and_then(|raw| {
                        serde_json::from_str::<crate::settings_blocks::UsageSettings>(&raw).ok()
                    })
                    .unwrap_or_default()
                    .session_search;
                backfill_search = !previous_search && search_enabled;
                if previous_search != search_enabled || !search_enabled {
                    crate::session_index::reset_index(&tx)?;
                }
            }
            for key in touched.keys() {
                if let Some(value) = next.get(key) {
                    tx.execute(
                        "INSERT INTO settings(key, value_json) VALUES (?1, ?2) \
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                        params![key, value.to_string()],
                    )?;
                }
            }
            if touched.contains_key("usage") {
                crate::usage_analytics::UsageAnalytics::purge_disabled(&tx, &usage)?;
            }
            if let Some((new, old)) = &prefix_moved {
                moved_projects = tx.execute(
                    "UPDATE projects SET config_json = json_set(config_json, '$.branch_prefix', json(?1)) \
                     WHERE config_json -> '$.branch_prefix' = ?2",
                    params![new, old],
                )?;
            }
            tx.commit()?;
        }
        if cleanup_rules_changed {
            self.cleanup_revision.fetch_add(1, Ordering::SeqCst);
        }
        if backfill_search {
            if let Err(error) = crate::session_index::backfill(&self.db, |_rows| {
                #[cfg(test)]
                if let Some(hook) = &self.search_backfill_hook {
                    hook(_rows);
                }
            }) {
                tracing::warn!("could not backfill session search index: {error}");
            }
        }
        let saved = self.get()?;
        if !saved.hosts_ops.auto_reconnect {
            let runtimes: Vec<_> = self
                .reconnect_runtimes
                .lock()
                .unwrap()
                .iter()
                .filter_map(std::sync::Weak::upgrade)
                .collect();
            for runtime in runtimes {
                runtime.cancel_retries();
            }
        }
        if touched.contains_key("shortcuts") {
            if let Some(path) = &self.keybindings_path {
                crate::keybindings_file::write_or_warn(path, &saved.shortcuts);
            }
        }
        self.sink.emit(CoreEvent::SettingsChanged(saved.clone()));
        if moved_projects > 0 {
            let projects =
                crate::projects::ProjectService::new(self.db.clone(), self.sink.clone()).list()?;
            self.sink.emit(CoreEvent::ProjectsChanged(projects));
        }
        Ok(saved)
    }

    fn validate_block(&self, _name: &str, result: Result<()>) -> Result<()> {
        result?;
        #[cfg(test)]
        if let Some(validate) = self.block_validation_hook {
            validate(_name)?;
        }
        Ok(())
    }

    fn stored(&self) -> Result<Vec<(String, String)>> {
        let conn = self.db.conn();
        // Internal rows have their own readers and must not affect user settings.
        let mut stmt = conn.prepare(
            "SELECT key, value_json FROM settings WHERE key NOT GLOB 'team.*' AND key NOT GLOB 'recovery.*'",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

fn decode_stored(map: &Map<String, Value>, key: &str, raw: &str) -> Result<Value> {
    let unreadable = |_| CoreError::Invalid(format!("could not read stored setting {key}"));
    let value: Value = serde_json::from_str(raw).map_err(unreadable)?;
    let mut candidate = map.clone();
    candidate.insert(key.to_owned(), value.clone());
    serde_json::from_value::<Settings>(Value::Object(candidate)).map_err(unreadable)?;
    Ok(value)
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| CoreError::Invalid(format!("settings: {e}")))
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

    // S-TEAM-8
    #[test]
    fn team_settings_defaults_and_bounds() {
        let defaults = serde_json::json!({"max_workers_per_session":4,"max_workers_global":8,"min_free_ram_mb":1536,"min_free_disk_gb":5,"token_budget":0});
        assert_eq!(
            serde_json::to_value(Settings::default()).unwrap()["team"],
            defaults
        );
        let (svc, _, _) = service();
        for block in [
            serde_json::json!({"max_workers_per_session":0}),
            serde_json::json!({"max_workers_per_session":9}),
            serde_json::json!({"max_workers_global":0}),
            serde_json::json!({"max_workers_global":33}),
            serde_json::json!({"min_free_ram_mb":65537}),
            serde_json::json!({"min_free_disk_gb":1025}),
        ] {
            let patch = serde_json::from_value(serde_json::json!({"team":block})).unwrap();
            assert!(svc.set(patch).is_err(), "accepted {block}");
        }
        for block in [
            serde_json::json!({}),
            serde_json::json!({"max_workers_per_session":1,"max_workers_global":1,"min_free_ram_mb":0,"min_free_disk_gb":0}),
            serde_json::json!({"max_workers_per_session":8,"max_workers_global":32,"min_free_ram_mb":65536,"min_free_disk_gb":1024,"token_budget":u64::MAX}),
        ] {
            let patch = serde_json::from_value(serde_json::json!({"team":block})).unwrap();
            let saved = svc.set(patch).unwrap();
            let actual = serde_json::to_value(saved).unwrap()["team"].clone();
            for (key, value) in block.as_object().unwrap() {
                assert_eq!(&actual[key], value);
            }
            assert_eq!(
                serde_json::to_value(svc.get().unwrap()).unwrap()["team"],
                actual
            );
        }
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("team");
        let decoded: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap()["team"], defaults);
    }

    // S-BG-1, S-BG-3, S-BG-5
    #[test]
    fn se_background_defaults_round_trip_and_missing_keys() {
        use crate::settings_blocks::BackgroundSettings;
        let expected = serde_json::json!({"file":"","source_name":"","animated":false,"width":0,"height":0,"bytes":0,"fit":"cover","dim":40,"blur":false,"paused":false,"pause_inactive":true,"panel_transparency":0});
        let defaults = BackgroundSettings::default();
        assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
        defaults.validate().unwrap();
        for key in expected.as_object().unwrap().keys() {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert_eq!(
                serde_json::from_value::<BackgroundSettings>(missing).unwrap(),
                defaults,
                "missing {key}"
            );
        }
        assert_eq!(
            serde_json::from_str::<BackgroundSettings>("{}").unwrap(),
            defaults
        );
    }

    // S-BG-1, S-BG-2, S-BG-5
    #[test]
    fn se_background_validation_bounds() {
        use crate::background::is_background_name;
        use crate::settings_blocks::BackgroundSettings;
        let name = "bg-01234567-89ab-cdef-0123-456789abcdef.png";
        let valid = serde_json::json!({"file":name,"source_name":"ảnh.png","width":3840,"height":2160,"bytes":41943040});
        for ext in ["png", "jpg", "gif", "webp", "avif"] {
            assert!(is_background_name(&name.replace("png", ext)));
        }
        for bad in [
            "../x.png".to_string(),
            name.to_uppercase(),
            name.replace("abcdef", "abcde"),
            name.replace("png", "svg"),
            format!("{name}."),
            format!("dir/{name}"),
            format!("dir\\{name}"),
            format!("{name}:x"),
            format!("{name} "),
            name.replace("01234567", "0123456g"),
        ] {
            assert!(!is_background_name(&bad), "accepted {bad}");
            let mut value = valid.clone();
            value["file"] = bad.into();
            let block: BackgroundSettings = serde_json::from_value(value).unwrap();
            assert!(
                matches!(block.validate(), Err(CoreError::Invalid(s)) if s == "background.file is not a stored background name")
            );
        }
        for patch in [
            serde_json::json!({}),
            serde_json::json!({"dim":0,"panel_transparency":30}),
            serde_json::json!({"dim":80}),
            serde_json::json!({"width":7680,"height":1}),
            serde_json::json!({"animated":true,"width":1920,"height":1080}),
            serde_json::json!({"source_name":"x".repeat(120)}),
        ] {
            let mut value = valid.clone();
            value
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            let block: BackgroundSettings = serde_json::from_value(value.clone()).unwrap();
            block.validate().unwrap();
            assert_eq!(
                serde_json::from_value::<BackgroundSettings>(serde_json::to_value(&block).unwrap())
                    .unwrap(),
                block
            );
        }
        for (patch, message) in [
            (serde_json::json!({"dim":81}), "background.dim must be 0-80"),
            (
                serde_json::json!({"panel_transparency":31}),
                "background.panel_transparency must be 0-30",
            ),
            (
                serde_json::json!({"width":7681}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"width":0}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"height":0}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"height":7681}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"width":3841}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"animated":true,"width":1921,"height":1080}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"bytes":41943041}),
                "background: size out of range",
            ),
            (
                serde_json::json!({"source_name":"x".repeat(121)}),
                "background.source_name is invalid",
            ),
            (
                serde_json::json!({"source_name":"x\n.png"}),
                "background.source_name is invalid",
            ),
        ] {
            let mut value = valid.clone();
            value
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            let block: BackgroundSettings = serde_json::from_value(value).unwrap();
            assert!(
                matches!(block.validate(), Err(CoreError::Invalid(s)) if s == message),
                "{patch}"
            );
        }
        for (key, value) in [
            ("source_name", serde_json::json!("x")),
            ("animated", serde_json::json!(true)),
            ("width", serde_json::json!(1)),
            ("height", serde_json::json!(1)),
            ("bytes", serde_json::json!(1)),
        ] {
            let mut value_json = serde_json::to_value(BackgroundSettings::default()).unwrap();
            value_json[key] = value;
            let block: BackgroundSettings = serde_json::from_value(value_json).unwrap();
            assert!(
                matches!(block.validate(), Err(CoreError::Invalid(s)) if s == "background: fields set without a file")
            );
        }
    }

    // S-BG-1, S-BG-3, S-BG-5
    #[test]
    fn background_server_owned_fields_survive_settings_set() {
        use crate::settings_blocks::background::{BackgroundFit, BackgroundSettings};
        let (svc, db, sink) = service();
        let original: BackgroundSettings = serde_json::from_value(serde_json::json!({"file":"bg-01234567-89ab-cdef-0123-456789abcdef.png","source_name":"ảnh.png","animated":true,"width":1280,"height":720,"bytes":1024})).unwrap();
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('background', ?1)",
                [serde_json::to_string(&original).unwrap()],
            )
            .unwrap();
        for file in ["bg-fedcba98-7654-3210-fedc-ba9876543210.jpg", ""] {
            let mut forged = BackgroundSettings {
                file: file.into(),
                fit: BackgroundFit::Contain,
                dim: 80,
                blur: true,
                paused: true,
                pause_inactive: false,
                panel_transparency: 30,
                ..Default::default()
            };
            if !file.is_empty() {
                forged.source_name = "other.jpg".into();
                forged.width = 1;
                forged.height = 1;
                forged.bytes = 1;
            }
            let saved = svc
                .set(SettingsPatch {
                    background: Some(forged),
                    ..Default::default()
                })
                .unwrap();
            let expected = BackgroundSettings {
                fit: BackgroundFit::Contain,
                dim: 80,
                blur: true,
                paused: true,
                pause_inactive: false,
                panel_transparency: 30,
                ..original.clone()
            };
            assert_eq!(saved.background, expected);
            assert_eq!(
                SettingsService::new(db.clone(), sink.clone())
                    .get()
                    .unwrap()
                    .background,
                expected
            );
            assert!(
                matches!(sink.events().last(), Some(CoreEvent::SettingsChanged(s)) if s.background == expected)
            );
        }
        let (empty, _, _) = service();
        assert_eq!(
            empty
                .set(SettingsPatch {
                    background: Some(original),
                    ..Default::default()
                })
                .unwrap()
                .background,
            BackgroundSettings::default()
        );
    }

    // S-BG-1
    #[test]
    fn background_error_serializes_kind_and_numbers() {
        use crate::background::{BackgroundError, BackgroundErrorKind};
        for (kind, name) in [
            (BackgroundErrorKind::Invalid, "invalid"),
            (BackgroundErrorKind::NotFound, "not_found"),
            (BackgroundErrorKind::Unsupported, "unsupported"),
            (BackgroundErrorKind::Corrupt, "corrupt"),
            (BackgroundErrorKind::TooBig, "too_big"),
            (BackgroundErrorKind::TooManyPixels, "too_many_pixels"),
            (BackgroundErrorKind::Io, "io"),
            (BackgroundErrorKind::Save, "save"),
        ] {
            let error = BackgroundError {
                kind,
                message: "detail".into(),
                limit: Some(8294400),
                actual: Some(u32::MAX),
                width: Some(6000),
                height: Some(4000),
            };
            let value = serde_json::json!({"kind":name,"message":"detail","limit":8294400,"actual":4294967295u32,"width":6000,"height":4000});
            assert_eq!(serde_json::to_value(&error).unwrap(), value);
            assert_eq!(
                serde_json::from_value::<BackgroundError>(value).unwrap(),
                error
            );
            assert_eq!(error.to_string(), "detail");
        }
        let error = BackgroundError {
            kind: BackgroundErrorKind::Io,
            message: "detail".into(),
            limit: None,
            actual: None,
            width: None,
            height: None,
        };
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            serde_json::json!({"kind":"io","message":"detail","limit":null,"actual":null,"width":null,"height":null})
        );
    }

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

    // S-SE-5: invalid global roots reject the entire patch without writes or events.
    #[test]
    fn g2_global_root_validation_and_trimming() {
        let (svc, db, sink) = service();
        let before = svc.get().unwrap();
        for root in ["relative", "../wt", "C:wt", "\\wt", "C:\\wt\0bad"] {
            assert!(
                svc.set(SettingsPatch {
                    worktree_root: Some(Some(root.into())),
                    language: Some(Language::En),
                    ..Default::default()
                })
                .is_err(),
                "accepted {root:?}"
            );
            assert_eq!(svc.get().unwrap(), before);
            assert!(keys(&db).is_empty());
            assert!(sink.events().is_empty());
        }
        for (input, expected) in [
            ("  C:\\wt  ", Some("C:\\wt")),
            (" \\\\server\\share\\wt ", Some("\\\\server\\share\\wt")),
            (" \t ", None),
            ("", None),
        ] {
            let saved = svc
                .set(SettingsPatch {
                    worktree_root: Some(Some(input.into())),
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(saved.worktree_root.as_deref(), expected);
        }
    }

    const BLOCKS: [&str; 17] = [
        "hosts_ops",
        "team",
        "background",
        "terminal",
        "network",
        "agents_launch",
        "chat",
        "appearance",
        "statusbar",
        "notifications",
        "general",
        "quick_commands",
        "source_control",
        "worktree",
        "cleanup",
        "usage",
        "shortcuts",
    ];

    fn assert_default_blocks(settings: &Settings) {
        // each package fills its block: compare with the defaults, not a literal
        let value = serde_json::to_value(settings).unwrap();
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        for key in BLOCKS {
            assert_eq!(value.get(key), defaults.get(key), "{key}");
        }
    }

    // S-SE-2
    #[test]
    fn settings_blocks_default_to_their_package_defaults() {
        let settings = Settings::default();
        assert_eq!(settings.background, Default::default());
        settings.background.validate().unwrap();
        assert_eq!(settings.terminal, Default::default());
        settings.terminal.validate().unwrap();
        assert_eq!(settings.network, Default::default());
        settings.network.validate().unwrap();
        assert_eq!(settings.agents_launch, Default::default());
        settings.agents_launch.validate().unwrap();
        assert_eq!(settings.chat, Default::default());
        settings.chat.validate().unwrap();
        assert_eq!(settings.appearance, Default::default());
        settings.appearance.validate().unwrap();
        assert_eq!(settings.statusbar, Default::default());
        settings.statusbar.validate().unwrap();
        assert_eq!(settings.notifications, Default::default());
        settings.notifications.validate().unwrap();
        assert_eq!(settings.general, Default::default());
        settings.general.validate().unwrap();
        assert_eq!(settings.quick_commands, Default::default());
        settings.quick_commands.validate().unwrap();
        assert_eq!(settings.source_control, Default::default());
        settings.source_control.validate().unwrap();
        assert_eq!(settings.worktree, Default::default());
        settings.worktree.validate().unwrap();
        assert_eq!(settings.cleanup, Default::default());
        settings.cleanup.validate().unwrap();
        assert_eq!(settings.usage, Default::default());
        settings.usage.validate().unwrap();
        assert_eq!(settings.shortcuts, Default::default());
        settings.shortcuts.validate().unwrap();
        assert_default_blocks(&settings);
        let mut legacy = serde_json::to_value(&settings).unwrap();
        for key in BLOCKS {
            legacy.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(
            serde_json::from_value::<Settings>(legacy).unwrap(),
            settings
        );
        let decoded: Settings =
            serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
        assert_eq!(decoded, settings);
    }

    // S-SE-2
    #[test]
    fn settings_blocks_old_database_uses_defaults() {
        let (svc, db, _) = service();
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('language', '\"en\"')",
                [],
            )
            .unwrap();
        let settings = svc.get().unwrap();
        assert_eq!(settings.language, Language::En);
        assert_default_blocks(&settings);
        assert_eq!(keys(&db), vec!["language"]);
    }

    // S-SE-2: a persisted system language loads through the normal settings read path.
    #[test]
    fn se_settings_get_loads_system_language() {
        let (svc, db, _) = service();
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('language', '\"system\"')",
                [],
            )
            .unwrap();
        assert_eq!(svc.get().unwrap().language, Language::System);
    }

    // S-VI-18: reading upgrades untouched defaults, but never writes to the database.
    #[test]
    fn stored_pre_t23_terminal_block_reads_with_new_defaults() {
        let (svc, db, _) = service();
        let raw = r#"{"font_family":"Cascadia Mono, Consolas, monospace","line_height":1.0,"font_size":15}"#;
        db.conn()
            .execute(
                "INSERT INTO settings(key,value_json) VALUES ('terminal',?1)",
                [raw],
            )
            .unwrap();
        let mut terminal = svc.get().unwrap().terminal;
        assert_eq!(terminal.font_family, "JetBrains Mono");
        assert_eq!(terminal.line_height, 1.2_f32);
        assert_eq!(terminal.font_size, 15);
        let untouched: String = db
            .conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key='terminal'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(untouched, raw);
        terminal.line_height = 1.0;
        svc.set(SettingsPatch {
            terminal: Some(terminal),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(svc.get().unwrap().terminal.line_height, 1.0);
    }

    // S-VI-18
    #[test]
    fn terminal_upgrade_replaces_only_untouched_old_defaults() {
        for (font, line, expected_font, expected_line) in [
            (
                "Cascadia Mono, Consolas, monospace",
                1.0,
                "JetBrains Mono",
                1.2_f32,
            ),
            ("Fira Code", 1.0, "Fira Code", 1.2),
            (
                "Cascadia Mono, Consolas, monospace",
                1.4,
                "JetBrains Mono",
                1.4,
            ),
            ("Fira Code", 1.4, "Fira Code", 1.4),
            (
                " Cascadia Mono, Consolas, monospace",
                1.4,
                " Cascadia Mono, Consolas, monospace",
                1.4,
            ),
        ] {
            let (svc, db, _) = service();
            let raw = serde_json::json!({"font_family":font,"line_height":line}).to_string();
            db.conn()
                .execute(
                    "INSERT INTO settings(key,value_json) VALUES ('terminal',?1)",
                    [raw],
                )
                .unwrap();
            let actual = svc.get().unwrap().terminal;
            assert_eq!(actual.font_family, expected_font);
            assert_eq!(actual.line_height, expected_line);
            assert_eq!(serde_json::to_value(actual).unwrap()["defaults_version"], 1);
        }
    }

    // S-VI-18
    #[test]
    fn terminal_upgrade_runs_once() {
        for version in [1, 2] {
            let (svc, db, _) = service();
            let raw = serde_json::json!({"font_family":"Cascadia Mono, Consolas, monospace","line_height":1.0,"defaults_version":version}).to_string();
            db.conn()
                .execute(
                    "INSERT INTO settings(key,value_json) VALUES ('terminal',?1)",
                    [raw],
                )
                .unwrap();
            let actual = svc.get().unwrap().terminal;
            assert_eq!(actual.font_family, "Cascadia Mono, Consolas, monospace");
            assert_eq!(actual.line_height, 1.0);
            assert_eq!(
                serde_json::to_value(actual).unwrap()["defaults_version"],
                version
            );
        }
    }
    // S-SE-2
    #[test]
    fn settings_blocks_terminal_patch_stores_only_terminal_and_round_trips() {
        let (svc, db, sink) = service();
        let patch = SettingsPatch {
            terminal: Some(Default::default()),
            ..Default::default()
        };
        let saved = svc.set(patch).unwrap();
        assert_eq!(keys(&db), vec!["terminal"]);
        let stored: String = db
            .conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'terminal'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
            serde_json::to_value(crate::settings_blocks::TerminalSettings::default()).unwrap()
        );
        let reopened = SettingsService::new(db, sink);
        assert_eq!(reopened.get().unwrap(), saved);
        assert_default_blocks(&saved);
    }

    #[test]
    fn m33_settings_failed_load_cannot_save() {
        let (svc, db, sink) = service();
        db.conn()
            .execute("INSERT INTO settings VALUES ('terminal', '{broken')", [])
            .unwrap();
        let raw = || -> String {
            db.conn()
                .query_row(
                    "SELECT value_json FROM settings WHERE key = 'terminal'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let result = svc.set(SettingsPatch {
            terminal: Some(Default::default()),
            language: Some(Language::En),
            ..Default::default()
        });
        assert!(
            result.is_err(),
            "replacement of an unreadable block succeeded"
        );
        assert_eq!(raw(), "{broken");
        assert_eq!(keys(&db), ["terminal"]);
        assert!(sink.events().is_empty());

        let saved = svc
            .set(SettingsPatch {
                language: Some(Language::En),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(saved.language, Language::En);
        assert_eq!(raw(), "{broken");

        db.conn()
            .execute(
                "UPDATE settings SET value_json = x'0102' WHERE key = 'terminal'",
                [],
            )
            .unwrap();
        assert!(svc.get().is_err());
        assert!(svc
            .set(SettingsPatch {
                language: Some(Language::Vi),
                ..Default::default()
            })
            .is_err());
        assert_eq!(
            db.conn()
                .query_row(
                    "SELECT value_json FROM settings WHERE key = 'language'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "\"en\""
        );
    }

    #[test]
    fn m33_settings_editing_read_reports_corruption_without_exposing_bytes() {
        let (svc, db, _) = service();
        assert_eq!(svc.get_for_editing().unwrap(), Settings::default());
        db.conn()
            .execute(
                "INSERT INTO settings VALUES ('future_setting', '{unknown')",
                [],
            )
            .unwrap();
        assert_eq!(svc.get_for_editing().unwrap(), Settings::default());
        db.conn()
            .execute("INSERT INTO settings VALUES ('terminal', '{broken')", [])
            .unwrap();
        let error = svc.get_for_editing().unwrap_err().to_string();
        assert!(error.contains("terminal"));
        assert!(!error.contains("{broken"));
        assert_eq!(svc.get().unwrap(), Settings::default());
    }

    #[test]
    fn m33_settings_rechecks_the_replaced_key_in_the_write_transaction() {
        let (mut svc, db, _) = service();
        let before_write_db = db.clone();
        svc.before_write_hook = Some(Box::new(move || {
            before_write_db
                .conn()
                .execute("INSERT INTO settings VALUES ('terminal', '{}{}')", [])
                .unwrap();
        }));
        assert!(svc
            .set(SettingsPatch {
                terminal: Some(Default::default()),
                ..Default::default()
            })
            .is_err());
        let stored = svc.stored().unwrap();
        assert_eq!(stored, vec![("terminal".into(), "{}{}".into())]);
    }

    // S-SE-9
    #[test]
    fn settings_blocks_notifications_patch_round_trips_a_non_default_block() {
        let (svc, db, sink) = service();
        let block = crate::settings_blocks::NotificationsSettings {
            enabled: false,
            suppress_when_focused: false,
            session_error: false,
            session_exited: false,
        };
        // every field differs from its default, so a field that is dropped on the way shows
        let defaults =
            serde_json::to_value(crate::settings_blocks::NotificationsSettings::default()).unwrap();
        let sent = serde_json::to_value(&block).unwrap();
        for (key, value) in sent.as_object().unwrap() {
            assert_ne!(value, &defaults[key], "{key}");
        }
        let saved = svc
            .set(SettingsPatch {
                notifications: Some(block.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(saved.notifications, block);
        assert_eq!(keys(&db), vec!["notifications"]);
        let stored: String = db
            .conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'notifications'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
            sent
        );
        let reopened = SettingsService::new(db, sink);
        assert_eq!(reopened.get().unwrap().notifications, block);
        assert_eq!(reopened.get().unwrap(), saved);
    }

    // S-SE-2
    #[test]
    fn settings_blocks_project_without_workflow_decodes() {
        let config: crate::model::ProjectConfig = serde_json::from_value(serde_json::json!({"branch_prefix": "git_username", "ticket_pattern": null, "ledger": null})).unwrap();
        assert_eq!(config.workflow, Default::default());
        config.workflow.validate().unwrap();
        assert_eq!(
            serde_json::to_value(config).unwrap().get("workflow"),
            Some(
                &serde_json::to_value(crate::settings_blocks::ProjectWorkflow::default()).unwrap()
            )
        );
    }

    // S-SE-2
    #[test]
    fn settings_blocks_invalid_validation_stops_all_writes_and_events() {
        for key in BLOCKS {
            let (mut svc, db, sink) = service();
            let before = svc
                .set(SettingsPatch {
                    language: Some(Language::En),
                    ..Default::default()
                })
                .unwrap();
            let events = sink.events().len();
            // All stubs currently validate successfully; inject an error at the block validation gate.
            svc.block_validation_hook =
                Some(|name| Err(CoreError::Invalid(format!("invalid {name}"))));
            let patch =
                serde_json::from_value(serde_json::json!({key: {}, "language": "vi"})).unwrap();
            let error = svc.set(patch).unwrap_err();
            assert!(
                matches!(error, CoreError::Invalid(message) if message == format!("invalid {key}"))
            );
            assert_eq!(keys(&db), vec!["language"]);
            assert_eq!(svc.get().unwrap(), before);
            assert_eq!(sink.events().len(), events);
        }
    }

    // S-SE-3
    #[test]
    fn invalid_terminal_patch_preserves_stored_settings_and_events() {
        let (svc, db, sink) = service();
        let before = svc
            .set(SettingsPatch {
                language: Some(Language::En),
                terminal: Some(Default::default()),
                ..Default::default()
            })
            .unwrap();
        let stored = svc.stored().unwrap();
        let events = sink.events().len();
        let mut terminal = before.terminal.clone();
        terminal.font_size = 9;
        let error = svc
            .set(SettingsPatch {
                language: Some(Language::Vi),
                terminal: Some(terminal),
                ..Default::default()
            })
            .unwrap_err();
        assert!(
            matches!(error, CoreError::Invalid(message) if message == "terminal.font_size must be 10..=24")
        );
        assert_eq!(svc.get().unwrap(), before);
        assert_eq!(svc.stored().unwrap(), stored);
        assert_eq!(keys(&db), vec!["language", "terminal"]);
        assert_eq!(sink.events().len(), events);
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

    // S-RS-5: a scrollback stored before the cap reads as the cap, and the rest of the block stays as stored, so the
    // block can be written back.
    #[test]
    fn stored_scrollback_over_cap_reads_as_100000() {
        let (svc, db, _) = service();
        db.conn()
            .execute(
                "INSERT INTO settings(key, value_json) VALUES ('terminal', '{\"scrollback\":500000,\"font_size\":15}')",
                [],
            )
            .unwrap();
        let terminal = svc.get().unwrap().terminal;
        assert_eq!(terminal.scrollback, 100_000);
        assert_eq!(terminal.font_size, 15);
        terminal.validate().unwrap();
    }

    // S-SE-13: a cleanup rule write keeps a valid review only when it cannot make more worktrees match.
    #[test]
    fn cleanup_write_keeps_the_review_only_when_it_cannot_widen() {
        use crate::settings_blocks::{cleanup::KeepWhen, CleanupSettings};
        let strict = CleanupSettings {
            merged: true,
            inactive: true,
            inactive_days: 30,
            keep_when: KeepWhen::AnyLocalFiles,
            pinned: vec!["a".into()],
            ..Default::default()
        };
        let loose = CleanupSettings {
            keep_when: KeepWhen::Uncommitted,
            ..strict.clone()
        };
        // `from` is stored, reviewed (when `reviewed`), then `to` is written the way the pane writes it.
        let after = |from: &CleanupSettings, to: &CleanupSettings, reviewed: bool| {
            let (svc, _, _) = service();
            let patch = |block: &CleanupSettings| SettingsPatch {
                cleanup: Some(block.clone()),
                ..Default::default()
            };
            svc.set(patch(from)).unwrap();
            if reviewed {
                svc.save_cleanup(CleanupSettings {
                    confirmed_rules_hash: Some(from.rules_hash()),
                    confirmed_session_ids: vec!["s1".into(), "s2".into()],
                    ..from.clone()
                })
                .unwrap();
            }
            svc.set(patch(to)).unwrap();
            svc.get().unwrap().cleanup
        };
        type Edit = fn(&mut CleanupSettings);
        let no_merged = CleanupSettings {
            merged: false,
            ..strict.clone()
        };
        // (what is written, the stored rules it starts from, the edit, whether the review survives)
        let cases: [(&str, &CleanupSettings, Edit, bool); 15] = [
            ("merged off", &strict, |b| b.merged = false, true),
            ("inactive off", &strict, |b| b.inactive = false, true),
            ("more days", &strict, |b| b.inactive_days = 31, true),
            (
                "keep_when to any_local_files",
                &loose,
                |b| b.keep_when = KeepWhen::AnyLocalFiles,
                true,
            ),
            ("id pinned", &strict, |b| b.pinned.push("b".into()), true),
            (
                "off, more days and pinned together",
                &strict,
                |b| {
                    b.merged = false;
                    b.inactive_days = 60;
                    b.pinned.push("b".into());
                },
                true,
            ),
            ("same rules", &strict, |_| (), true),
            ("unchanged on", &strict, |b| b.unchanged = true, false),
            ("merged on", &no_merged, |b| b.merged = true, false),
            ("fewer days", &strict, |b| b.inactive_days = 29, false),
            (
                "keep_when to uncommitted",
                &strict,
                |b| b.keep_when = KeepWhen::Uncommitted,
                false,
            ),
            ("id unpinned", &strict, |b| b.pinned.clear(), false),
            (
                "id swapped",
                &strict,
                |b| b.pinned = vec!["b".into()],
                false,
            ),
            (
                "off but fewer days",
                &strict,
                |b| {
                    b.merged = false;
                    b.inactive_days = 29;
                },
                false,
            ),
            (
                "off but unchanged on",
                &strict,
                |b| {
                    b.merged = false;
                    b.unchanged = true;
                },
                false,
            ),
        ];
        for (name, from, edit, keeps) in cases {
            let mut to = from.clone();
            edit(&mut to);
            let stored = after(from, &to, true);
            assert_eq!(stored.confirmed_rules_hash.is_some(), keeps, "{name}");
            if keeps {
                assert_eq!(stored.confirmed_rules_hash, Some(to.rules_hash()), "{name}");
            } else {
                assert!(stored.confirmed_session_ids.is_empty(), "{name}");
            }
        }
        // Nothing was reviewed, so narrowing never invents a review.
        let stored = after(&strict, &no_merged, false);
        assert_eq!(stored.confirmed_rules_hash, None);
        // A worktree that is now pinned leaves the reviewed list.
        let mut pinned = strict.clone();
        pinned.pinned.push("s1".into());
        let stored = after(&strict, &pinned, true);
        assert_eq!(stored.confirmed_session_ids, vec!["s2".to_string()]);
    }
}
