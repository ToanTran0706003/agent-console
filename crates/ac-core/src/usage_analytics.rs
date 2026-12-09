use crate::{
    db::Db,
    model::Provider,
    settings::SettingsService,
    settings_blocks::usage::{UsageRange, UsageScope, UsageSettings},
    CoreError, Result,
};
use chrono::{Days, NaiveDate, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageStats {
    pub days: Vec<UsageDay>,
    #[serde(default)]
    pub providers: Vec<UsageProvider>,
    #[serde(default)]
    pub scanned_at: String,
    #[serde(default)]
    #[ts(type = "number")]
    pub sessions_created: u64,
    #[serde(default)]
    pub tracking_since: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageProvider {
    pub provider: Provider,
    #[serde(default)]
    #[ts(type = "number")]
    pub sessions: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub turns: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub zero_cache_turns: u64,
    #[serde(default)]
    pub projects: Vec<UsageProject>,
    #[serde(default)]
    pub errors: Vec<UsageScanError>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageProject {
    /// Exact transcript cwd; null is the sum of projects beyond the first 50.
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    #[ts(type = "number")]
    pub input: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub output: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub cache_read: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub cache_write: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub reasoning: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageScanError {
    pub file: String,
    pub reason: String,
}

/// Codex reasoning may already be included in output_tokens (UNCONFIRMED).
/// It is reported separately and never added to output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UsageDay {
    /// UTC calendar day; ranges include today and the preceding N - 1 days.
    pub date: String,
    pub provider: Provider,
    pub model: String,
    #[ts(type = "number")]
    pub input: u64,
    #[ts(type = "number")]
    pub output: u64,
    #[ts(type = "number")]
    pub cache_read: u64,
    #[ts(type = "number")]
    pub cache_write: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub reasoning: u64,
}

/// All analytics transcript opens go through this boundary, including in privacy tests.
pub trait TranscriptReader: Send + Sync {
    fn read(&self, path: &Path, provider: Provider) -> std::io::Result<Option<String>>;
}

struct FileReader {
    db: Arc<Db>,
}
impl TranscriptReader for FileReader {
    fn read(&self, path: &Path, provider: Provider) -> std::io::Result<Option<String>> {
        let mut file = {
            // Serialize only the opt-in check and open with settings writes, not the file read.
            // A refresh started earlier must not open more files after opt-out is saved.
            let conn = self.db.conn();
            let key = match provider {
                Provider::Claude => "$.claude_enabled",
                Provider::Codex => "$.codex_enabled",
            };
            let enabled = conn.query_row("SELECT coalesce(json_extract(value_json, ?1), 0) FROM settings WHERE key='usage'", [key], |r| r.get::<_, bool>(0))
                .optional().map_err(std::io::Error::other)?.unwrap_or(false);
            if !enabled {
                return Ok(None);
            }
            fs::File::open(path)?
        };
        let mut raw = String::new();
        file.read_to_string(&mut raw)?;
        Ok(Some(raw))
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    cwd: String,
    day: UsageDay,
    #[serde(default)]
    turns: u64,
    #[serde(default)]
    zero_cache_turns: u64,
}

// An envelope deliberately rejects legacy arrays: reparse once to obtain turn counts.
#[derive(Serialize, Deserialize)]
struct CachedUsage {
    #[serde(default)]
    entries: Vec<Entry>,
    #[serde(default)]
    invalid_records: bool,
}

pub struct UsageAnalytics {
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    reader: Arc<dyn TranscriptReader>,
}

impl UsageAnalytics {
    pub(crate) fn purge_disabled(
        conn: &rusqlite::Connection,
        settings: &UsageSettings,
    ) -> Result<()> {
        for (provider, enabled) in [
            ("claude", settings.claude_enabled),
            ("codex", settings.codex_enabled),
        ] {
            if !enabled {
                conn.execute("DELETE FROM usage_file_cache WHERE provider=?1", [provider])?;
            }
        }
        Ok(())
    }

    pub fn new(db: Arc<Db>, settings: Arc<SettingsService>) -> Self {
        Self {
            reader: Arc::new(FileReader { db: db.clone() }),
            db,
            settings,
        }
    }

    pub fn stats(&self, range: Option<UsageRange>) -> Result<UsageStats> {
        let settings = self.settings.get()?.usage;
        // Privacy boundary: do not even discover folders when neither provider opted in.
        if !settings.claude_enabled && !settings.codex_enabled {
            return self.with_lifetime(UsageStats::default());
        }
        let mut stats = self.collect(
            &settings,
            &self.roots(&settings)?,
            range.unwrap_or(settings.range),
            Utc::now().date_naive(),
        )?;
        let current = self.settings.get()?.usage;
        stats.days.retain(|day| match day.provider {
            Provider::Claude => current.claude_enabled,
            Provider::Codex => current.codex_enabled,
        });
        stats.providers.retain(|card| match card.provider {
            Provider::Claude => current.claude_enabled,
            Provider::Codex => current.codex_enabled,
        });
        self.with_lifetime(stats)
    }

    fn with_lifetime(&self, mut stats: UsageStats) -> Result<UsageStats> {
        (stats.sessions_created, stats.tracking_since) = self.db.conn().query_row(
            "SELECT sessions_created, tracking_since FROM lifetime_counters WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(stats)
    }

    fn roots(&self, settings: &UsageSettings) -> Result<Vec<(Provider, PathBuf)>> {
        let mut roots = Vec::new();
        for (provider, enabled, var, fallback) in [
            (
                Provider::Claude,
                settings.claude_enabled,
                "CLAUDE_CONFIG_DIR",
                ".claude",
            ),
            (
                Provider::Codex,
                settings.codex_enabled,
                "CODEX_HOME",
                ".codex",
            ),
        ] {
            if !enabled {
                continue;
            }
            let system = std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("USERPROFILE")
                        .or_else(|| std::env::var_os("HOME"))
                        .map(|home| PathBuf::from(home).join(fallback))
                });
            if let Some(root) = system {
                roots.push((provider, root));
            }
            let conn = self.db.conn();
            let mut stmt = conn.prepare(
                "SELECT config_dir FROM accounts WHERE provider = ?1 AND config_dir IS NOT NULL",
            )?;
            let dirs = stmt.query_map([provider_name(provider)], |r| r.get::<_, String>(0))?;
            for dir in dirs {
                roots.push((provider, PathBuf::from(dir?)));
            }
        }
        Ok(roots)
    }

    fn collect(
        &self,
        settings: &UsageSettings,
        roots: &[(Provider, PathBuf)],
        range: UsageRange,
        today: NaiveDate,
    ) -> Result<UsageStats> {
        if !settings.claude_enabled && !settings.codex_enabled {
            return Ok(UsageStats::default());
        }
        let owned = if settings.scope == UsageScope::ThisApp {
            self.owned_paths()?
        } else {
            HashSet::new()
        };
        let start = match range {
            UsageRange::D7 => Some(6),
            UsageRange::D30 => Some(29),
            UsageRange::D90 => Some(89),
            UsageRange::All => None,
        }
        .and_then(|days| today.checked_sub_days(Days::new(days)));
        let mut totals: BTreeMap<(String, String, String), UsageDay> = BTreeMap::new();
        let mut seen = HashSet::new();
        let mut cwd_matches = HashMap::new();
        let mut providers = BTreeMap::new();
        for (provider, enabled) in [
            (Provider::Claude, settings.claude_enabled),
            (Provider::Codex, settings.codex_enabled),
        ] {
            if enabled {
                providers.insert(
                    provider_name(provider),
                    UsageProvider {
                        provider,
                        sessions: 0,
                        turns: 0,
                        zero_cache_turns: 0,
                        projects: Vec::new(),
                        errors: Vec::new(),
                    },
                );
            }
        }
        let mut projects = BTreeMap::<(&str, String), UsageProject>::new();
        for (provider, root) in roots {
            if !match provider {
                Provider::Claude => settings.claude_enabled,
                Provider::Codex => settings.codex_enabled,
            } {
                continue;
            }
            let mut files = Vec::new();
            let card = providers.get_mut(provider_name(*provider)).unwrap();
            find_jsonl(
                &root.join(match provider {
                    Provider::Claude => "projects",
                    Provider::Codex => "sessions",
                }),
                &mut files,
                &mut card.errors,
            )?;
            files.sort();
            for path in files {
                let path = match path.canonicalize() {
                    Ok(path) => path,
                    Err(error) => {
                        scan_error(&mut card.errors, &path, io_reason(&error));
                        continue;
                    }
                };
                if !seen.insert((provider_name(*provider), normalized_path(&path))) {
                    continue;
                }
                let cached = match self.cached(&path, *provider) {
                    Ok(cached) => cached,
                    Err(CoreError::Io(error)) => {
                        scan_error(&mut card.errors, &path, io_reason(&error));
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                if cached.invalid_records {
                    scan_error(&mut card.errors, &path, "invalid JSON record");
                }
                let mut counted_session = false;
                for entry in cached.entries {
                    if settings.scope == UsageScope::ThisApp
                        && !*cwd_matches.entry(entry.cwd.clone()).or_insert_with(|| {
                            if entry.cwd.is_empty() {
                                return false;
                            }
                            let cwd = normalized_path(Path::new(&entry.cwd));
                            owned
                                .iter()
                                .any(|root| Path::new(&cwd).starts_with(Path::new(root)))
                        })
                    {
                        continue;
                    }
                    let Ok(date) = NaiveDate::parse_from_str(&entry.day.date, "%Y-%m-%d") else {
                        continue;
                    };
                    if date > today || start.is_some_and(|start| date < start) {
                        continue;
                    }
                    counted_session = true;
                    card.turns = card.turns.saturating_add(entry.turns);
                    card.zero_cache_turns =
                        card.zero_cache_turns.saturating_add(entry.zero_cache_turns);
                    let project = projects
                        .entry((provider_name(*provider), entry.cwd.clone()))
                        .or_insert_with(|| UsageProject {
                            cwd: Some(entry.cwd.clone()),
                            ..Default::default()
                        });
                    add_project(project, &entry.day);
                    let key = (
                        entry.day.date.clone(),
                        provider_name(*provider).into(),
                        entry.day.model.clone(),
                    );
                    if let Some(day) = totals.get_mut(&key) {
                        add(day, &entry.day);
                    } else {
                        totals.insert(key, entry.day);
                    }
                }
                if counted_session {
                    card.sessions += 1;
                }
            }
        }
        for ((provider, _), project) in projects {
            let card = providers.get_mut(provider).unwrap();
            if card.projects.len() < 50 {
                card.projects.push(project);
            } else if let Some(other) = card.projects.get_mut(50) {
                merge_project(other, &project);
            } else {
                card.projects.push(UsageProject {
                    cwd: None,
                    ..project
                });
            }
        }
        Ok(UsageStats {
            days: totals.into_values().collect(),
            providers: providers.into_values().collect(),
            scanned_at: Utc::now().to_rfc3339(),
            ..Default::default()
        })
    }

    fn owned_paths(&self) -> Result<HashSet<String>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(
            "SELECT p.root_path FROM sessions s JOIN projects p ON p.id=s.project_id
            UNION SELECT w.path FROM sessions s JOIN worktrees w ON w.id=s.worktree_id
            UNION SELECT r.path FROM sessions s JOIN repos r ON r.project_id=s.project_id",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(normalized_path(Path::new(&r?)))).collect()
    }

    fn cached(&self, path: &Path, provider: Provider) -> Result<CachedUsage> {
        let metadata = fs::metadata(path)?;
        let size = metadata.len();
        let mtime = modified(&metadata)?;
        let path_key = normalized_path(path);
        let cached: Option<String> = self.db.conn().query_row(
            "SELECT totals_json FROM usage_file_cache WHERE path=?1 AND provider=?2 AND size=?3 AND mtime=?4",
            params![path_key, provider_name(provider), size, mtime], |r| r.get(0)).optional()?;
        if let Some(entries) = cached.and_then(|raw| serde_json::from_str(&raw).ok()) {
            return Ok(entries);
        }
        let Some(raw) = self.reader.read(path, provider)? else {
            return Ok(CachedUsage {
                entries: vec![],
                invalid_records: false,
            });
        };
        let entries = parse(&raw, provider);
        // A CLI may append while being read. Never mark a moving file as fully cached.
        let after = fs::metadata(path)?;
        if after.len() == size && modified(&after)? == mtime {
            let json =
                serde_json::to_string(&entries).map_err(|e| CoreError::Invalid(e.to_string()))?;
            // Check and write under the same DB lock as opt-out/cache deletion.
            let conn = self.db.conn();
            let enabled: bool = conn.query_row(
                "SELECT coalesce((SELECT json_extract(value_json, ?1) FROM settings WHERE key='usage'), 0)",
                [match provider { Provider::Claude => "$.claude_enabled", Provider::Codex => "$.codex_enabled" }],
                |r| r.get(0),
            )?;
            if !enabled {
                return Ok(entries);
            }
            conn.execute("INSERT INTO usage_file_cache(path,provider,size,mtime,totals_json) VALUES (?1,?2,?3,?4,?5)
                ON CONFLICT(path,provider) DO UPDATE SET size=excluded.size,mtime=excluded.mtime,totals_json=excluded.totals_json",
                params![path_key, provider_name(provider), size, mtime, json])?;
        }
        Ok(entries)
    }
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

fn normalized_path(path: &Path) -> String {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.into());
    let value = canonical.to_string_lossy();
    #[cfg(windows)]
    let value = value
        .strip_prefix(r"\\?\")
        .unwrap_or(&value)
        .replace('\\', "/")
        .to_lowercase();
    value.trim_end_matches('/').to_string()
}

fn modified(metadata: &fs::Metadata) -> std::io::Result<String> {
    Ok(format!(
        "{:?}",
        metadata.modified()?.duration_since(UNIX_EPOCH)
    ))
}

fn io_reason(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => "file vanished",
        std::io::ErrorKind::PermissionDenied => "permission denied",
        std::io::ErrorKind::InvalidData => "invalid UTF-8",
        _ => "read failed",
    }
}

fn scan_error(errors: &mut Vec<UsageScanError>, path: &Path, reason: &str) {
    if errors.len() < 20 {
        errors.push(UsageScanError {
            file: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            reason: reason.into(),
        });
    }
}

fn find_jsonl(
    root: &Path,
    files: &mut Vec<PathBuf>,
    errors: &mut Vec<UsageScanError>,
) -> std::io::Result<()> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            scan_error(errors, root, io_reason(&error));
            return Ok(());
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                scan_error(errors, root, io_reason(&error));
                continue;
            }
        };
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                scan_error(errors, &entry.path(), io_reason(&error));
                continue;
            }
        };
        if kind.is_dir() {
            find_jsonl(&entry.path(), files, errors)?;
        } else if kind.is_file() && entry.path().extension().is_some_and(|ext| ext == "jsonl") {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn add(day: &mut UsageDay, other: &UsageDay) {
    day.input = day.input.saturating_add(other.input);
    day.output = day.output.saturating_add(other.output);
    day.cache_read = day.cache_read.saturating_add(other.cache_read);
    day.cache_write = day.cache_write.saturating_add(other.cache_write);
    day.reasoning = day.reasoning.saturating_add(other.reasoning);
}

fn add_project(project: &mut UsageProject, day: &UsageDay) {
    merge_project(
        project,
        &UsageProject {
            cwd: None,
            input: day.input,
            output: day.output,
            cache_read: day.cache_read,
            cache_write: day.cache_write,
            reasoning: day.reasoning,
        },
    );
}

fn merge_project(project: &mut UsageProject, other: &UsageProject) {
    project.input = project.input.saturating_add(other.input);
    project.output = project.output.saturating_add(other.output);
    project.cache_read = project.cache_read.saturating_add(other.cache_read);
    project.cache_write = project.cache_write.saturating_add(other.cache_write);
    project.reasoning = project.reasoning.saturating_add(other.reasoning);
}

fn count(value: &serde_json::Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}

/// Parses only usage metadata; conversation text is never retained by analytics.
fn parse(raw: &str, provider: Provider) -> CachedUsage {
    let mut entries = Vec::new();
    let mut invalid_records = false;
    let mut claude_ids = HashMap::new();
    let mut cwd = String::new();
    let mut model = "unknown".to_string();
    let mut previous = [0u64; 5];
    for line in raw.lines() {
        // Ignore malformed/truncated records; a growing file is parsed again next refresh.
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            invalid_records |= !line.trim().is_empty();
            continue;
        };
        let kind = value["type"].as_str().unwrap_or("");
        let payload = &value["payload"];
        if provider == Provider::Codex {
            if matches!(kind, "session_meta" | "turn_context") {
                if let Some(path) = payload["cwd"].as_str() {
                    cwd = path.into();
                }
                if let Some(name) = payload["model"].as_str() {
                    model = name.into();
                }
            }
            if kind != "event_msg" || payload["type"] != "token_count" {
                continue;
            }
        } else if kind != "assistant" {
            continue;
        }
        let Some(timestamp) = value["timestamp"]
            .as_str()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
        else {
            continue;
        };
        let (entry_cwd, entry_model, counts) = match provider {
            Provider::Claude => {
                let usage = &value["message"]["usage"];
                if !usage.is_object() {
                    continue;
                }
                (
                    value["cwd"].as_str().unwrap_or("").to_string(),
                    value["message"]["model"]
                        .as_str()
                        .unwrap_or("unknown")
                        .to_string(),
                    [
                        count(usage, "input_tokens"),
                        count(usage, "output_tokens"),
                        count(usage, "cache_read_input_tokens"),
                        count(usage, "cache_creation_input_tokens"),
                        0,
                    ],
                )
            }
            Provider::Codex => {
                let info = &payload["info"];
                let total = &info["total_token_usage"];
                let usage = if total.is_object() {
                    total
                } else {
                    &info["last_token_usage"]
                };
                if !usage.is_object() {
                    continue;
                }
                let current = [
                    count(usage, "input_tokens"),
                    count(usage, "output_tokens"),
                    count(usage, "cached_input_tokens"),
                    count(usage, "cache_write_input_tokens"),
                    count(usage, "reasoning_output_tokens"),
                ];
                let mut delta = current;
                if total.is_object() {
                    for i in 0..5 {
                        delta[i] = current[i].saturating_sub(previous[i]);
                    }
                    previous = current;
                }
                // Codex includes cached input in input_tokens; Claude reports it separately.
                delta[0] = delta[0].saturating_sub(delta[2]);
                (cwd.clone(), model.clone(), delta)
            }
        };
        if provider == Provider::Codex && counts.iter().all(|v| *v == 0) {
            continue;
        }
        let entry = Entry {
            cwd: entry_cwd,
            turns: 1,
            zero_cache_turns: u64::from(counts[2] == 0),
            day: UsageDay {
                date: timestamp.with_timezone(&Utc).date_naive().to_string(),
                provider,
                model: entry_model,
                input: counts[0],
                output: counts[1],
                cache_read: counts[2],
                cache_write: counts[3],
                reasoning: counts[4],
            },
        };
        // Claude can repeat the same assistant message while writing content blocks.
        if provider == Provider::Claude {
            if let Some(id) = value["message"]["id"].as_str() {
                if let Some(index) = claude_ids.get(id) {
                    entries[*index] = entry;
                    continue;
                }
                claude_ids.insert(id.to_string(), entries.len());
            }
        }
        entries.push(entry);
    }
    // Persist small daily totals, rather than one cache row per message.
    let mut totals = BTreeMap::<(String, String, String), Entry>::new();
    for entry in entries {
        let key = (
            entry.cwd.clone(),
            entry.day.date.clone(),
            entry.day.model.clone(),
        );
        if let Some(total) = totals.get_mut(&key) {
            add(&mut total.day, &entry.day);
            total.turns = total.turns.saturating_add(entry.turns);
            total.zero_cache_turns = total
                .zero_cache_turns
                .saturating_add(entry.zero_cache_turns);
        } else {
            totals.insert(key, entry);
        }
    }
    CachedUsage {
        entries: totals.into_values().collect(),
        invalid_records,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use serde_json::json;
    use std::{fs, sync::Mutex};

    // S-SE-14: cards count distinct files and deduplicated assistant records in range.
    #[test]
    fn se_usage_cards_survive_cache_and_report_invalid_files() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        let mut repeated = claude("2026-11-18", "/one", "sonnet", 10);
        repeated["message"]["id"] = json!("same");
        repeated["message"]["usage"]["cache_read_input_tokens"] = json!(0);
        fixture(
            dir.path(),
            Provider::Claude,
            "one.jsonl",
            &[
                repeated.clone(),
                repeated,
                claude("2026-11-18", "/two", "sonnet", 20),
                claude("2026-01-01", "/old", "sonnet", 1000),
            ],
        );
        fixture(
            dir.path(),
            Provider::Claude,
            "two.jsonl",
            &[claude("2026-11-18", "/one", "sonnet", 30)],
        );
        fs::write(dir.path().join("projects/broken.jsonl"), "invalid json\n").unwrap();
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(settings.clone()),
                ..Default::default()
            })
            .unwrap();
        for _ in 0..2 {
            let stats = svc
                .collect(
                    &settings,
                    &[(Provider::Claude, dir.path().into())],
                    UsageRange::D7,
                    today(),
                )
                .unwrap();
            let value = serde_json::to_value(&stats).unwrap();
            let card = &value["providers"][0];
            assert_eq!(card["sessions"], 2);
            assert_eq!(card["turns"], 3);
            assert_eq!(card["zero_cache_turns"], 1);
            assert_eq!(card["projects"].as_array().unwrap().len(), 2);
            assert_eq!(card["projects"][0]["input"], 40);
            assert_eq!(card["errors"][0]["file"], "broken.jsonl");
            assert!(!card["errors"][0]["reason"].as_str().unwrap().is_empty());
            assert!(
                chrono::DateTime::parse_from_rfc3339(value["scanned_at"].as_str().unwrap()).is_ok()
            );
            assert_eq!(stats.days.iter().map(|d| d.input).sum::<u64>(), 60);
        }
    }

    // S-SE-14: zero-token assistant records are still turns; response collections are bounded.
    #[test]
    fn se_usage_zero_token_turns_and_bounded_projects_errors() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        let mut zero = claude("2026-11-18", "/zero", "sonnet", 0);
        zero["message"]["usage"] = json!({"input_tokens":0,"output_tokens":0});
        fixture(dir.path(), Provider::Claude, "zero.jsonl", &[zero]);
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        let roots = [(Provider::Claude, dir.path().into())];
        let stats = svc
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        assert_eq!(stats.providers[0].turns, 1);
        assert_eq!(stats.providers[0].sessions, 1);
        assert_eq!(stats.providers[0].zero_cache_turns, 1);
        for n in 0..52 {
            fixture(
                dir.path(),
                Provider::Claude,
                &format!("{n}.jsonl"),
                &[claude(
                    "2026-11-18",
                    &format!("/project{n:02}"),
                    "sonnet",
                    1,
                )],
            );
        }
        for n in 0..25 {
            fs::write(dir.path().join(format!("projects/bad{n}.jsonl")), [0xff]).unwrap();
        }
        let stats = svc
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        let card = &stats.providers[0];
        assert_eq!(card.sessions, 53);
        assert_eq!(card.turns, 53);
        assert_eq!(card.projects.len(), 51);
        assert!(card.projects[50].cwd.is_none());
        assert_eq!(card.projects[50].input, 2);
        assert_eq!(card.errors.len(), 20);
        assert_eq!(card.projects.iter().map(|p| p.input).sum::<u64>(), 52);
    }

    // S-SE-14: upgrade old daily-only caches once; old IPC payloads retain safe defaults.
    #[test]
    fn se_usage_legacy_cache_reparsed_and_new_fields_default() {
        let old: UsageStats = serde_json::from_value(json!({"days":[{
            "date":"2026-11-18","provider":"codex","model":"gpt-6",
            "input":1,"output":2,"cache_read":0,"cache_write":0
        }]}))
        .unwrap();
        assert_eq!(old.days[0].reasoning, 0);
        assert!(old.providers.is_empty());
        assert_eq!(old.sessions_created, 0);
        assert!(old.tracking_since.is_empty());
        let (svc, spy) = service();
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "old.jsonl",
            &[
                claude("2026-11-18", "/ours", "sonnet", 1),
                claude("2026-11-18", "/ours", "sonnet", 2),
            ],
        );
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(settings.clone()),
                ..Default::default()
            })
            .unwrap();
        let roots = [(Provider::Claude, dir.path().into())];
        svc.collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        svc.db
            .conn()
            .execute(
                "UPDATE usage_file_cache SET totals_json=?1",
                [json!([{
                    "cwd":"/ours", "day":{"date":"2026-11-18","provider":"claude","model":"sonnet",
                    "input":3,"output":4,"cache_read":6,"cache_write":8}
                }])
                .to_string()],
            )
            .unwrap();
        for _ in 0..2 {
            let stats = svc
                .collect(&settings, &roots, UsageRange::All, today())
                .unwrap();
            assert_eq!(stats.providers[0].turns, 2);
            assert_eq!(stats.days[0].input, 3);
        }
        assert_eq!(spy.0.lock().unwrap().len(), 2);
    }

    // S-SE-14: a vanished or permission-denied file cannot hide healthy usage.
    #[test]
    fn se_usage_reports_io_failures_without_aborting_scan() {
        struct FailingReader(std::io::ErrorKind);
        impl TranscriptReader for FailingReader {
            fn read(&self, path: &Path, _: Provider) -> std::io::Result<Option<String>> {
                if path.file_name().unwrap() == "bad.jsonl" {
                    return Err(std::io::Error::from(self.0));
                }
                fs::read_to_string(path).map(Some)
            }
        }
        for (kind, reason) in [
            (std::io::ErrorKind::NotFound, "file vanished"),
            (std::io::ErrorKind::PermissionDenied, "permission denied"),
        ] {
            let (mut svc, _) = service();
            svc.reader = Arc::new(FailingReader(kind));
            let dir = tempfile::tempdir().unwrap();
            fixture(dir.path(), Provider::Claude, "bad.jsonl", &[]);
            fixture(
                dir.path(),
                Provider::Claude,
                "good.jsonl",
                &[claude("2026-11-18", "/ours", "sonnet", 7)],
            );
            let stats = svc
                .collect(
                    &options(json!({"claude_enabled":true,"scope":"all"})),
                    &[(Provider::Claude, dir.path().into())],
                    UsageRange::All,
                    today(),
                )
                .unwrap();
            assert_eq!(stats.days[0].input, 7);
            assert_eq!(stats.providers[0].sessions, 1);
            assert_eq!(
                stats.providers[0].errors,
                vec![UsageScanError {
                    file: "bad.jsonl".into(),
                    reason: reason.into()
                }]
            );
        }
    }

    #[derive(Default)]
    struct Spy(Mutex<Vec<PathBuf>>);
    impl TranscriptReader for Spy {
        fn read(&self, path: &Path, _provider: Provider) -> std::io::Result<Option<String>> {
            self.0.lock().unwrap().push(path.into());
            fs::read_to_string(path).map(Some)
        }
    }

    fn service() -> (UsageAnalytics, Arc<Spy>) {
        service_with_db(Arc::new(Db::open_in_memory().unwrap()))
    }

    fn service_with_db(db: Arc<Db>) -> (UsageAnalytics, Arc<Spy>) {
        let spy = Arc::new(Spy::default());
        let settings = Arc::new(SettingsService::new(db.clone(), RecordingSink::new()));
        (
            UsageAnalytics {
                db,
                settings,
                reader: spy.clone(),
            },
            spy,
        )
    }
    fn options(value: serde_json::Value) -> UsageSettings {
        serde_json::from_value(value).unwrap()
    }
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 18).unwrap()
    }

    // S-SE-14: opt-out erases cached paths and cwd, while retaining the opted-in provider.
    #[test]
    fn r8_usage_opt_out_purges_only_disabled_provider() {
        let (svc, _) = service();
        let save = |claude, codex| {
            svc.settings
                .set(crate::model::SettingsPatch {
                    usage: Some(options(
                        json!({"claude_enabled":claude,"codex_enabled":codex}),
                    )),
                    ..Default::default()
                })
                .unwrap()
        };
        save(true, true);
        for provider in ["claude", "codex"] {
            svc.db.conn().execute("INSERT INTO usage_file_cache(path,provider,size,mtime,totals_json) VALUES ('private',?1,0,'0','[{\"cwd\":\"private\"}]')", [provider]).unwrap();
        }
        save(false, true);
        let providers = || {
            let conn = svc.db.conn();
            let mut stmt = conn
                .prepare("SELECT provider FROM usage_file_cache ORDER BY provider")
                .unwrap();
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(providers(), ["codex"]);
        save(false, false);
        assert!(providers().is_empty());
    }

    // S-SE-14: a refresh that began before opt-out cannot restore private cache rows.
    #[test]
    fn r8_usage_inflight_refresh_cannot_repopulate_after_opt_out() {
        struct OptOut(Arc<SettingsService>);
        impl TranscriptReader for OptOut {
            fn read(&self, path: &Path, _: Provider) -> std::io::Result<Option<String>> {
                self.0
                    .set(crate::model::SettingsPatch {
                        usage: Some(UsageSettings::default()),
                        ..Default::default()
                    })
                    .unwrap();
                fs::read_to_string(path).map(Some)
            }
        }
        let (mut svc, _) = service();
        let usage = options(json!({"claude_enabled":true,"scope":"all"}));
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(usage.clone()),
                ..Default::default()
            })
            .unwrap();
        svc.reader = Arc::new(OptOut(svc.settings.clone()));
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "private.jsonl",
            &[claude("2026-11-18", "/private", "sonnet", 1)],
        );
        svc.collect(
            &usage,
            &[(Provider::Claude, dir.path().into())],
            UsageRange::All,
            today(),
        )
        .unwrap();
        let count: i64 = svc
            .db
            .conn()
            .query_row("SELECT count(*) FROM usage_file_cache", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
    fn fixture(
        root: &Path,
        provider: Provider,
        name: &str,
        records: &[serde_json::Value],
    ) -> PathBuf {
        let path = root
            .join(match provider {
                Provider::Claude => "projects/nested",
                Provider::Codex => "sessions/2026/11",
            })
            .join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            records.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
        path
    }
    fn claude(date: &str, cwd: &str, model: &str, n: u64) -> serde_json::Value {
        json!({"type":"assistant","cwd":cwd,"timestamp":format!("{date}T12:00:00Z"),"message":{"model":model,"usage":{"input_tokens":n,"output_tokens":2,"cache_read_input_tokens":3,"cache_creation_input_tokens":4}}})
    }

    // S-SE-14
    #[test]
    fn se_usage_aggregates_fixture_files_by_day_model_and_provider() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "a.jsonl",
            &[
                claude("2026-11-17", "/ours", "sonnet", 10),
                claude("2026-11-17", "/ours", "sonnet", 20),
                claude("2026-11-18", "/ours", "opus", 5),
                json!({"type":"user","message":{"usage":{"input_tokens":999}}}),
            ],
        );
        fixture(
            dir.path(),
            Provider::Claude,
            "b.jsonl",
            &[claude("2026-11-17", "/ours", "sonnet", 30)],
        );
        let stats = svc
            .collect(
                &options(json!({"claude_enabled":true,"scope":"all"})),
                &[(Provider::Claude, dir.path().into())],
                UsageRange::All,
                today(),
            )
            .unwrap();
        assert_eq!(
            serde_json::to_value(stats.days).unwrap(),
            json!([
                {"date":"2026-11-17","provider":"claude","model":"sonnet","input":60,"output":6,"cache_read":9,"cache_write":12,"reasoning":0},
                {"date":"2026-11-18","provider":"claude","model":"opus","input":5,"output":2,"cache_read":3,"cache_write":4,"reasoning":0}
            ])
        );
    }

    // S-SE-14
    #[test]
    fn se_usage_skips_invalid_utf8_file_and_counts_good_file() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "good.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 17)],
        );
        let bad = fixture(dir.path(), Provider::Claude, "bad.jsonl", &[]);
        fs::write(bad, [0xff, 0xfe]).unwrap();
        let stats = svc
            .collect(
                &options(json!({"claude_enabled":true,"scope":"all"})),
                &[(Provider::Claude, dir.path().into())],
                UsageRange::All,
                today(),
            )
            .unwrap();
        assert_eq!(stats.days[0].input, 17);
    }

    // S-SE-14
    #[test]
    fn se_usage_scope_and_range_filter_cached_totals_without_reopening() {
        let (svc, spy) = service();
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(options(json!({"claude_enabled":true}))),
                ..Default::default()
            })
            .unwrap();
        svc.db.conn().execute_batch("INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','/ours','folder','red','t'); INSERT INTO hosts(id,kind,name) VALUES ('local','local','local'); INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at) VALUES ('s','p','local','title','triton','claude','chat','sleeping','t','t');").unwrap();
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "scope.jsonl",
            &[
                claude("2026-11-11", "/ours", "sonnet", 100),
                claude("2026-11-12", "/ours", "sonnet", 10),
                claude("2026-11-18", "/ours/src", "sonnet", 7),
                claude("2026-11-18", "/ours-neighbor", "sonnet", 20),
                claude("2026-11-19", "/ours", "sonnet", 1000),
            ],
        );
        let roots = [(Provider::Claude, dir.path().into())];
        let settings = options(json!({"claude_enabled":true}));
        let stats = svc
            .collect(&settings, &roots, UsageRange::D7, today())
            .unwrap();
        assert_eq!(stats.days.iter().map(|d| d.input).sum::<u64>(), 17);
        let stats = svc
            .collect(
                &options(json!({"claude_enabled":true,"scope":"all"})),
                &roots,
                UsageRange::All,
                today(),
            )
            .unwrap();
        assert_eq!(stats.days.iter().map(|d| d.input).sum::<u64>(), 137);
        assert_eq!(spy.0.lock().unwrap().len(), 1);
    }

    // S-SE-14
    #[test]
    fn se_usage_opt_out_never_opens_transcripts_even_with_a_warm_cache() {
        let (svc, spy) = service();
        assert!(svc.stats(None).unwrap().days.is_empty());
        let dir = tempfile::tempdir().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "private.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 1)],
        );
        fixture(
            dir.path(),
            Provider::Codex,
            "private.jsonl",
            &[json!({"type":"session_meta","payload":{"cwd":"/ours"}})],
        );
        let roots = [
            (Provider::Claude, dir.path().into()),
            (Provider::Codex, dir.path().into()),
        ];
        assert!(svc
            .collect(&UsageSettings::default(), &roots, UsageRange::All, today())
            .unwrap()
            .days
            .is_empty());
        assert!(spy.0.lock().unwrap().is_empty());
        svc.collect(
            &options(json!({"claude_enabled":true,"scope":"all"})),
            &roots,
            UsageRange::All,
            today(),
        )
        .unwrap();
        assert_eq!(spy.0.lock().unwrap().len(), 1, "Codex remains private");
        assert!(svc
            .collect(&UsageSettings::default(), &roots, UsageRange::All, today())
            .unwrap()
            .days
            .is_empty());
        assert_eq!(spy.0.lock().unwrap().len(), 1);
    }

    // S-SE-14
    #[test]
    fn se_usage_incremental_cache_survives_restart_and_rereads_only_changed_files() {
        let dir = crate::testing::temp_dir();
        let db_path = dir.path().join("cache.sqlite");
        let (svc, spy) = service_with_db(Arc::new(Db::open(&db_path).unwrap()));
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(options(json!({"claude_enabled":true}))),
                ..Default::default()
            })
            .unwrap();
        let a = fixture(
            dir.path(),
            Provider::Claude,
            "a.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 1)],
        );
        fixture(
            dir.path(),
            Provider::Claude,
            "b.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 2)],
        );
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        let roots = [(Provider::Claude, dir.path().into())];
        svc.collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        assert_eq!(spy.0.lock().unwrap().len(), 2);
        let db = Arc::new(Db::open(&db_path).unwrap());
        let reopened = UsageAnalytics {
            settings: Arc::new(SettingsService::new(db.clone(), RecordingSink::new())),
            db,
            reader: spy.clone(),
        };
        reopened
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        assert_eq!(spy.0.lock().unwrap().len(), 2);
        // Same-size edit with a new mtime must invalidate the cache too.
        let mtime = fs::metadata(&a).unwrap().modified().unwrap();
        fixture(
            dir.path(),
            Provider::Claude,
            "a.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 5)],
        );
        fs::File::options()
            .write(true)
            .open(&a)
            .unwrap()
            .set_modified(mtime + std::time::Duration::from_secs(2))
            .unwrap();
        let stats = reopened
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        assert_eq!(spy.0.lock().unwrap().len(), 3);
        assert_eq!(stats.days[0].input, 7);
        fixture(
            dir.path(),
            Provider::Claude,
            "a.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 10)],
        );
        let stats = reopened
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        assert_eq!(spy.0.lock().unwrap().len(), 4);
        assert_eq!(stats.days[0].input, 12, "replace, never add old totals");
        fs::remove_file(a).unwrap();
        assert_eq!(
            reopened
                .collect(&settings, &roots, UsageRange::All, today())
                .unwrap()
                .days[0]
                .input,
            2
        );
    }

    // S-SE-14
    #[test]
    fn se_usage_codex_cumulative_usage_avoids_duplicate_snapshots_and_splits_cache() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        let count = |input, cached, output| json!({"timestamp":"2026-11-18T12:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":input,"cached_input_tokens":cached,"cache_write_input_tokens":2,"output_tokens":output,"reasoning_output_tokens":1},"last_token_usage":{"input_tokens":input,"output_tokens":output}}}});
        fixture(
            dir.path(),
            Provider::Codex,
            "codex.jsonl",
            &[
                json!({"type":"session_meta","payload":{"cwd":"/ours"}}),
                json!({"type":"turn_context","payload":{"model":"gpt-6","cwd":"/ours"}}),
                count(100, 40, 10),
                count(100, 40, 10),
                json!({"type":"turn_context","payload":{"model":"gpt-6-mini","cwd":"/ours"}}),
                count(150, 60, 15),
            ],
        );
        let stats = svc
            .collect(
                &options(json!({"codex_enabled":true,"scope":"all"})),
                &[(Provider::Codex, dir.path().into())],
                UsageRange::All,
                today(),
            )
            .unwrap();
        assert_eq!(stats.providers[0].sessions, 1);
        assert_eq!(stats.providers[0].turns, 2);
        assert_eq!(
            serde_json::to_value(stats.days).unwrap(),
            json!([
                {"date":"2026-11-18","provider":"codex","model":"gpt-6","input":60,"output":10,"cache_read":40,"cache_write":2,"reasoning":1},
                {"date":"2026-11-18","provider":"codex","model":"gpt-6-mini","input":30,"output":5,"cache_read":20,"cache_write":0,"reasoning":0}
            ])
        );
    }

    // S-SE-14
    #[test]
    fn se_usage_discovers_every_linked_account_and_deduplicates_overlapping_roots() {
        let (svc, spy) = service();
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        let codex = dir.path().join("codex");
        for (id, provider, root) in [
            ("a", "claude", &first),
            ("b", "claude", &second),
            ("c", "codex", &codex),
        ] {
            svc.db
                .conn()
                .execute(
                    "INSERT INTO accounts(id,provider,label,config_dir) VALUES (?1,?2,?1,?3)",
                    params![id, provider, root.to_string_lossy()],
                )
                .unwrap();
        }
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        let roots = svc.roots(&settings).unwrap();
        assert!(roots.contains(&(Provider::Claude, first.clone())));
        assert!(roots.contains(&(Provider::Claude, second.clone())));
        assert!(!roots.iter().any(|(p, _)| *p == Provider::Codex));
        assert!(svc
            .roots(&options(json!({"codex_enabled":true})))
            .unwrap()
            .contains(&(Provider::Codex, codex)));
        fixture(
            &first,
            Provider::Claude,
            "a.jsonl",
            &[claude("2026-11-18", "/ours", "same-model", 5)],
        );
        fixture(
            &second,
            Provider::Claude,
            "b.jsonl",
            &[claude("2026-11-18", "/ours", "same-model", 7)],
        );
        // Restrict I/O to the fixtures, never the developer's own logs.
        let stats = svc
            .collect(
                &settings,
                &[
                    (Provider::Claude, first.clone()),
                    (Provider::Claude, first),
                    (Provider::Claude, second),
                ],
                UsageRange::All,
                today(),
            )
            .unwrap();
        assert_eq!(stats.days[0].input, 12);
        assert_eq!(spy.0.lock().unwrap().len(), 2);
    }

    // S-SE-14 S-AC-15: an account whose history folders are junctions into System default's folder reads the same files;
    // the canonical-path dedup counts each of them once.
    #[cfg(windows)]
    #[test]
    fn shared_history_is_counted_once() {
        let (svc, spy) = service();
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("primary");
        fixture(
            &store,
            Provider::Claude,
            "a.jsonl",
            &[claude("2026-11-18", "/ours", "same-model", 5)],
        );
        fixture(
            &store,
            Provider::Codex,
            "b.jsonl",
            &[
                json!({"type":"session_meta","payload":{"cwd":"/ours"}}),
                json!({"type":"turn_context","payload":{"model":"gpt-6","cwd":"/ours"}}),
                json!({"timestamp":"2026-11-18T12:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":3,"output_tokens":1}}}}),
            ],
        );
        for provider in [Provider::Claude, Provider::Codex] {
            let account = dir
                .path()
                .join("accounts")
                .join(format!("{}-0193ab", provider_name(provider)));
            fs::create_dir_all(&account).unwrap();
            let report = crate::account_history::share(provider, &account, &store).unwrap();
            assert!(report.kept_private.is_empty(), "{report:?}");
        }
        let settings = options(json!({"claude_enabled":true,"codex_enabled":true,"scope":"all"}));
        let roots: Vec<_> = [Provider::Claude, Provider::Codex]
            .into_iter()
            .flat_map(|provider| {
                [
                    (provider, store.clone()),
                    (
                        provider,
                        dir.path()
                            .join("accounts")
                            .join(format!("{}-0193ab", provider_name(provider))),
                    ),
                ]
            })
            .collect();
        let stats = svc
            .collect(&settings, &roots, UsageRange::All, today())
            .unwrap();
        let input = |provider| {
            stats
                .days
                .iter()
                .filter(|day| day.provider == provider)
                .map(|day| day.input)
                .sum::<u64>()
        };
        assert_eq!(input(Provider::Claude), 5);
        assert_eq!(input(Provider::Codex), 7);
        assert_eq!(
            spy.0.lock().unwrap().len(),
            2,
            "a shared file was read twice"
        );
    }

    // S-SE-14
    #[test]
    fn se_usage_range_boundaries_and_repeated_claude_blocks_are_counted_once() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        let mut repeated = claude("2026-11-18", "/ours", "sonnet", 1);
        repeated["message"]["id"] = json!("same-message");
        let path = fixture(
            dir.path(),
            Provider::Claude,
            "ranges.jsonl",
            &[
                claude("2026-08-20", "/ours", "sonnet", 1000),
                claude("2026-08-21", "/ours", "sonnet", 100),
                claude("2026-10-19", "/ours", "sonnet", 10),
                claude("2026-10-20", "/ours", "sonnet", 2),
                repeated.clone(),
                repeated,
            ],
        );
        use std::io::Write;
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"{unfinished")
            .unwrap();
        let settings = options(json!({"claude_enabled":true,"scope":"all"}));
        let roots = [(Provider::Claude, dir.path().into())];
        for (range, expected) in [
            (UsageRange::D7, 1),
            (UsageRange::D30, 3),
            (UsageRange::D90, 113),
            (UsageRange::All, 1113),
        ] {
            assert_eq!(
                svc.collect(&settings, &roots, range, today())
                    .unwrap()
                    .days
                    .iter()
                    .map(|d| d.input)
                    .sum::<u64>(),
                expected,
                "{range:?}"
            );
        }
    }

    // S-SE-14
    #[test]
    fn se_usage_file_reader_rechecks_opt_in_before_each_file_open() {
        let (svc, _) = service();
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("must-not-open.jsonl");
        let reader = FileReader { db: svc.db.clone() };
        assert!(reader.read(&missing, Provider::Claude).unwrap().is_none());
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(options(json!({"claude_enabled":true}))),
                ..Default::default()
            })
            .unwrap();
        assert!(reader.read(&missing, Provider::Codex).unwrap().is_none());
        let path = fixture(
            dir.path(),
            Provider::Claude,
            "allowed.jsonl",
            &[claude("2026-11-18", "/ours", "sonnet", 1)],
        );
        assert!(reader.read(&path, Provider::Claude).unwrap().is_some());
        svc.settings
            .set(crate::model::SettingsPatch {
                usage: Some(UsageSettings::default()),
                ..Default::default()
            })
            .unwrap();
        fs::remove_file(&path).unwrap();
        assert!(
            reader.read(&path, Provider::Claude).unwrap().is_none(),
            "off must return without attempting File::open, even after an earlier read"
        );
    }
}
