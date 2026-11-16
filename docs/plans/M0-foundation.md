# M0 — Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri 2 desktop window with a Rust core (SQLite, settings, typed IPC) and a React shell (title bar, sidebar, status bar, i18n, theme, menus, modals, hotkeys) that every later milestone builds on.

**Architecture:** Cargo workspace with `crates/ac-core` (all logic, no tauri) and `src-tauri` (thin commands + event bridge). React app in `ui/` talks only to an `Api` interface; a `FakeApi` makes the UI run in a plain browser and in Vitest. Rust types cross IPC through ts-rs generated bindings.

**Tech Stack:** Rust 1.96, Tauri 2, rusqlite (bundled) + rusqlite_migration, ts-rs, thiserror, uuid v7, chrono, tracing; React 19, TypeScript 5 strict, Vite, zustand, Vitest + Testing Library + jsdom.

**Spec:** `docs/product/SPEC.md` (S-GL-1..7, S-SH-1..3), `docs/architecture/ARCHITECTURE.md` (§1–4, §6, §7), `docs/design/DESIGN.md`, visual reference `docs/design/mockup.html`.

## Global Constraints

- `crates/ac-core` has no tauri dependency. `src-tauri/src/commands/*` only convert args and call `Core`.
- IPC field names stay snake_case exactly as the Rust struct fields (no `rename_all` on structs). Every enum uses `#[serde(rename_all = "snake_case")]`. Tauri command **argument** keys are camelCase on the JS side (`invoke("settings_set", { patch })`, `{ sessionId }`); that conversion lives only in `ui/src/ipc/tauri.ts`.
- Commands are `async fn … -> Result<T, String>`; the `String` is user-facing (`CoreError::to_string()`).
- ts-rs exports into `ui/src/bindings/` through `.cargo/config.toml` `[env] TS_RS_EXPORT_DIR = { value = "ui/src/bindings", relative = true }`. Generated files are committed and never hand-edited.
- No dependency outside ARCHITECTURE.md §1, plus the test-only UI packages `@testing-library/user-event` and `@testing-library/jest-dom` (approved in this plan; add them to §1 in M0-T02's commit).
- UI never imports `@tauri-apps/*` outside `ui/src/ipc/tauri.ts`.
- Every user-visible string goes through `t()`; Vietnamese is the default language.
- App name constant: `APP_NAME = "Agent Console"` in `ui/src/app/constants.ts` and `productName` in `tauri.conf.json`.
- Tauri: crate `agent-console`, identifier `com.agentconsole.app`, window `decorations: false`, 1280×800, min 960×600.
- npm only (no pnpm/yarn). UI dev server port 1420, `strictPort: true`.
- Database file: `<app data dir>/agent-console.db`.

## Review Focus

1. **Corrupt or locked DB at startup** → `Core::open` returns an error that the window shows as a readable message, never a panic. Test: `core_open_reports_unwritable_dir` (M0-T04).
2. **Unknown/old settings keys in the DB** (a newer build wrote a key, an older build reads it) → ignored, defaults used, no crash. Test: `settings_ignore_unknown_keys` (M0-T04).
3. **OS theme changes while the app runs with Theme = System** → the UI follows live. Test: `system_theme_follows_media_query` (M0-T06).
4. **Shortcut pressed while a dialog or menu is open, or while typing in an input** → nothing fires except Esc closing the overlay. Test: `hotkeys_blocked_while_overlay_open`, `hotkeys_ignored_in_inputs` (M0-T08).
5. **Menu near the window edge** → stays fully inside the viewport. Test: `menu_clamps_to_viewport` (M0-T08).

---

### Task M0-T01: Cargo workspace + `ac-core` crate + root scripts

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `package.json`
- Create: `crates/ac-core/Cargo.toml`, `crates/ac-core/src/lib.rs`, `crates/ac-core/src/error.rs`, `crates/ac-core/src/ids.rs`

**Interfaces:**
- Produces:
  - `pub enum CoreError { Io(#[from] std::io::Error), Db(#[from] rusqlite::Error), Git(String), NotFound(String), Conflict(String), Invalid(String), Process(String) }` with `#[derive(thiserror::Error, Debug)]`. Display texts: `NotFound` → `"not found: {0}"`, `Conflict` → `"{0}"`, `Invalid` → `"{0}"`, `Git` → `"git: {0}"`, `Process` → `"{0}"`.
  - `pub type Result<T> = std::result::Result<T, CoreError>;`
  - `pub fn new_id() -> String` (uuid v7, hyphenated lowercase).
  - `pub fn now_rfc3339() -> String` (in `ids.rs`; UTC, seconds precision, `Z` suffix).
  - Root `package.json` scripts: `"tauri": "tauri"`, `"check": "cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace --all-features && npm --prefix ui run typecheck && npm --prefix ui test"`. devDependency `@tauri-apps/cli@^2`.

- [x] **Step 1: Create the workspace files.** `Cargo.toml`: `[workspace] resolver = "2"`, `members = ["crates/ac-core"]` (src-tauri joins in T02), `[workspace.package] edition = "2021"`, `version = "0.1.0"`. `rust-toolchain.toml`: `channel = "1.96"`. `.cargo/config.toml` with the `TS_RS_EXPORT_DIR` env from Global Constraints. `crates/ac-core/Cargo.toml` deps: `thiserror`, `uuid = { version = "1", features = ["v7"] }`, `chrono`, `serde = { version = "1", features = ["derive"] }`, `serde_json`, `rusqlite = { version = "0.32", features = ["bundled"] }`, `tracing`; dev-deps: `tempfile = "3"`.

- [x] **Step 2: Write the failing tests** in `crates/ac-core/src/ids.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_unique_and_time_ordered() {
        let a = new_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = new_id();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert!(a < b, "uuid v7 must sort by creation time");
    }
    #[test]
    fn now_is_rfc3339_utc() {
        let t = now_rfc3339();
        assert!(t.ends_with('Z'), "{t}");
        assert!(chrono::DateTime::parse_from_rfc3339(&t).is_ok());
    }
}
```

- [x] **Step 3: Run and see it fail.** `cargo test -p ac-core --all-features` → FAIL: `cannot find function new_id`.
- [x] **Step 4: Implement** `new_id()`, `now_rfc3339()` in `ids.rs`, `CoreError`/`Result` in `error.rs`, `pub mod error; pub mod ids; pub use error::{CoreError, Result};` in `lib.rs`.
- [x] **Step 5: Run.** `cargo test -p ac-core --all-features` → 2 passed. `cargo clippy --workspace --all-targets -- -D warnings` → clean. `cargo fmt --all -- --check` → clean.
- [x] **Step 6: Commit.** `git add Cargo.toml rust-toolchain.toml .cargo package.json crates && git commit -m "feat(M0-T01): cargo workspace and ac-core crate"`

---

### Task M0-T02: Tauri 2 app + React/Vite UI, frameless window

**Files:**
- Create: `ui/` via `npm create vite@latest ui -- --template react-ts`, then edit `ui/package.json`, `ui/vite.config.ts`, `ui/tsconfig.json`, `ui/index.html`, `ui/src/main.tsx`, `ui/src/app/App.tsx`, `ui/src/app/constants.ts`, `ui/src/test/setup.ts`, `ui/src/app/App.test.tsx`; delete the template's demo files (`App.css`, `assets/react.svg`, `public/vite.svg`, template `App.tsx` content).
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/icons/app-icon.svg`, generated `src-tauri/icons/*`
- Modify: `Cargo.toml` (add `src-tauri` to members), `docs/architecture/ARCHITECTURE.md` §1 (add the two test-only UI packages)

**Interfaces:**
- Consumes: M0-T01 workspace.
- Produces: `npm run tauri dev` opens a 1280×800 frameless window showing `App`; `npm --prefix ui test` runs Vitest with jsdom and jest-dom matchers; `export const APP_NAME = "Agent Console"`.

- [x] **Step 1: UI package.** `ui/package.json` scripts: `"dev": "vite"`, `"build": "tsc --noEmit && vite build"`, `"typecheck": "tsc --noEmit"`, `"test": "vitest run"`. Dependencies: `react@^19`, `react-dom@^19`, `@tauri-apps/api@^2`, `zustand@^5`. devDependencies: `vite`, `@vitejs/plugin-react`, `typescript@^5`, `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event`, `@types/react`, `@types/react-dom`. `vite.config.ts`: react plugin, `server: { port: 1420, strictPort: true }`, `clearScreen: false`, `test: { environment: "jsdom", setupFiles: ["src/test/setup.ts"], globals: false }`. `tsconfig.json`: `"strict": true`, `"noUncheckedIndexedAccess": true`, `"jsx": "react-jsx"`, `"types": ["vitest/globals"]` not used (import from vitest explicitly). `src/test/setup.ts`: `import "@testing-library/jest-dom/vitest";`.

- [x] **Step 2: Write the failing UI test** `ui/src/app/App.test.tsx`:

```tsx
import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "./App";
import { APP_NAME } from "./constants";

test("renders the product name", () => {
  render(<App />);
  expect(screen.getByText(APP_NAME)).toBeInTheDocument();
});
```

- [x] **Step 3: Run and see it fail.** `npm --prefix ui ci && npm --prefix ui test` → FAIL: `Failed to resolve import "./constants"`.
- [x] **Step 4: Implement** `constants.ts` and a minimal `App` rendering `<div className="app">{APP_NAME}</div>`; `main.tsx` mounts it into `#root`.
- [x] **Step 5: Tauri crate.** `src-tauri/Cargo.toml`: `name = "agent-console"`, `[build-dependencies] tauri-build = "2"`, deps `tauri = { version = "2", features = [] }`, `serde`, `serde_json`, `ac-core = { path = "../crates/ac-core" }`, `tracing`, `tracing-subscriber`. `build.rs`: `fn main() { tauri_build::build() }`. `main.rs`: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` and a `tauri::Builder::default().run(tauri::generate_context!())`. `tauri.conf.json` (schema v2): `productName "Agent Console"`, `identifier "com.agentconsole.app"`, `build.beforeDevCommand "npm --prefix ui run dev"`, `build.devUrl "http://localhost:1420"`, `build.beforeBuildCommand "npm --prefix ui run build"`, `build.frontendDist "../ui/dist"`, `app.windows[0] = { label: "main", title: "Agent Console", width: 1280, height: 800, minWidth: 960, minHeight: 600, decorations: false }`, `bundle.targets ["nsis"]`, `bundle.icon` the generated list. `capabilities/default.json`: `identifier "default"`, `windows ["main"]`, `permissions ["core:default"]`.
- [x] **Step 6: Icon.** Write `src-tauri/icons/app-icon.svg`: 1024×1024, rounded square (radius 220) filled `#1f5eff`, centred white "layers" glyph scaled from the mockup's `layers` icon path (`grep -n "layers:" docs/design/mockup.html`). Run `npx tauri icon src-tauri/icons/app-icon.svg` → generates `icon.ico`, `icon.png`, `32x32.png`, `128x128.png`, `128x128@2x.png`.
- [x] **Step 7: Run.** `npm --prefix ui test` → 1 passed. `cargo build -p agent-console` → success. `npm run tauri dev` → a frameless window opens showing "Agent Console" (manual check; close it).
- [x] **Step 8: Docs.** In ARCHITECTURE.md §1 change the "Frontend tests" row to `Vitest + @testing-library/react + @testing-library/user-event + @testing-library/jest-dom + jsdom`.
- [x] **Step 9: Commit.** `git add -A ui src-tauri Cargo.toml Cargo.lock docs/architecture/ARCHITECTURE.md && git commit -m "feat(M0-T02): tauri app and react ui scaffold"`

> DEVIATION: `ui/src/test/setup.ts` also registers `afterEach(() => cleanup())`. With `globals: false` Testing Library's automatic cleanup is off, so later multi-test files (Shell.test.tsx, hotkeys.test.tsx) would otherwise see the DOM left behind by earlier tests.
> DEVIATION: Step 1 scaffold. The current `create-vite` (9.3.4) emits split `tsconfig.app.json` / `tsconfig.node.json` (a bare `tsc --noEmit` on that solution file checks nothing), Oxlint, `typescript ~7` and `verbatimModuleSyntax`. Kept the plan's single `ui/tsconfig.json` (strict, `noUncheckedIndexedAccess`, `jsx: react-jsx`; no `noUnused*`, no `verbatimModuleSyntax`) and `typescript@^5` (5.9.3), and removed Oxlint and the template README, `.gitignore`, `public/` and `assets/`. `@testing-library/dom` is installed by npm as a peer of `@testing-library/react`; it is not in `package.json`.
> DEVIATION: Step 8 was already satisfied: the ARCHITECTURE.md §1 "Frontend tests" row already lists `@testing-library/user-event` and `@testing-library/jest-dom`. No change made.

---

### Task M0-T03: ts-rs bindings pipeline (`AppInfo`, `Settings`, `SettingsPatch`)

**Files:**
- Create: `crates/ac-core/src/model.rs`
- Modify: `crates/ac-core/Cargo.toml` (add `ts-rs = { version = "10", features = ["serde-compat"] }`), `crates/ac-core/src/lib.rs`
- Generated: `ui/src/bindings/*.ts`
- Create: `ui/src/bindings.test.ts`

**Interfaces:**
- Produces (all `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)] #[ts(export)]`):
  - `AppInfo { version: String, data_dir: String, git_version: Option<String>, claude_version: Option<String>, codex_version: Option<String> }`
  - `enum Language { Vi, En }` (default `Vi`), `enum Theme { System, Light, Dark }` (default `System`), `enum KeepAwake { Auto, On, Off }` (default `Auto`)
  - `enum AgentKind { Claude, Codex, Blank }`, `enum SessionMode { Chat, Terminal }`
  - `enum GroupBy { Project, Status, None }`, `enum SortBy { Activity, Recent, Name }`, `enum CardLayout { Detailed, Compact }`
  - `SidebarPrefs { group_by: GroupBy, sort_by: SortBy, layout: CardLayout, show_done: bool, collapsed: bool }` (defaults Project, Activity, Detailed, false, false)
  - `Settings { language, theme, keep_awake, permission_timeout_secs: u64, default_agent: AgentKind, default_mode: SessionMode, notify_permission: bool, notify_turn_done: bool, claude_path: Option<String>, codex_path: Option<String>, worktree_root: Option<String>, sidebar: SidebarPrefs }` with `impl Default` = (Vi, System, Auto, 600, Claude, Chat, true, true, None, None, None, SidebarPrefs::default()).
  - `SettingsPatch` = same fields each wrapped in `Option<…>` (the three `Option<String>` paths become `Option<Option<String>>` so a patch can clear them), `#[derive(Default)]`.
  - `impl Settings { pub fn apply(&mut self, p: SettingsPatch) }`.
  - Note: `u64` exports as `bigint` in ts-rs; annotate `permission_timeout_secs` with `#[ts(type = "number")]`.

- [x] **Step 1: Write the failing Rust tests** in `model.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_default_values() {
        let s = Settings::default();
        assert_eq!(s.language, Language::Vi);
        assert_eq!(s.theme, Theme::System);
        assert_eq!(s.permission_timeout_secs, 600);
        assert_eq!(s.default_agent, AgentKind::Claude);
        assert_eq!(s.sidebar.layout, CardLayout::Detailed);
    }
    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(serde_json::to_string(&Theme::System).unwrap(), "\"system\"");
        assert_eq!(serde_json::to_string(&KeepAwake::Auto).unwrap(), "\"auto\"");
    }
    #[test]
    fn patch_applies_only_given_fields() {
        let mut s = Settings::default();
        s.apply(SettingsPatch { theme: Some(Theme::Dark), claude_path: Some(Some("C:\\x\\claude.exe".into())), ..Default::default() });
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.language, Language::Vi);
        assert_eq!(s.claude_path.as_deref(), Some("C:\\x\\claude.exe"));
        s.apply(SettingsPatch { claude_path: Some(None), ..Default::default() });
        assert_eq!(s.claude_path, None);
    }
}
```

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features model` → FAIL: `cannot find type Settings`.
- [x] **Step 3: Implement** the types and `Settings::apply` in `model.rs`; `pub mod model;` in lib.rs.
- [x] **Step 4: Generate bindings.** `cargo test -p ac-core --all-features` → passes and writes `ui/src/bindings/Settings.ts`, `AppInfo.ts`, … (ts-rs generates one `export_bindings_*` test per type).
- [x] **Step 5: Write the TS compile check** `ui/src/bindings.test.ts`:

```ts
import { expect, test } from "vitest";
import type { Settings } from "./bindings/Settings";

test("generated Settings binding matches the Rust shape", () => {
  const s: Settings = {
    language: "vi", theme: "system", keep_awake: "auto", permission_timeout_secs: 600,
    default_agent: "claude", default_mode: "chat", notify_permission: true, notify_turn_done: true,
    claude_path: null, codex_path: null, worktree_root: null,
    sidebar: { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false },
  };
  expect(s.sidebar.layout).toBe("detailed");
});
```

- [x] **Step 6: Run.** `npm --prefix ui run typecheck && npm --prefix ui test` → pass.
- [x] **Step 7:** `npm run check` → pass.
- [x] **Step 8: Commit.** `git add crates ui/src/bindings ui/src/bindings.test.ts && git commit -m "feat(M0-T03): ts-rs bindings for settings and app info"`

> DEVIATION: `SettingsPatch` is not the bare all-`Option<…>` struct. With plain serde a JSON `null` for `Option<Option<String>>` becomes the outer `None`, so a patch could never clear a path over IPC (RED: `patch_json_absent_keeps_and_null_clears` failed with `null must clear the path; left: None, right: Some(None)`). It now has `#[serde(default)]`, a `nullable` deserializer on the three path fields (absent = keep, `null` = clear), `skip_serializing_if = "Option::is_none"` on every field (a round trip keeps absent keys absent) and `#[ts(optional)]` on every field, so the generated TS type is a partial object (`{ theme: "dark" }` type-checks without a cast). There, `permission_timeout_secs` is `#[ts(optional, type = "number")]`: the bare `#[ts(type = "number")]` from the plan would generate a required `number` and lose the optional/null.
> DEVIATION: `ts-rs` is declared with features `["serde-compat", "no-serde-warnings"]`. ts-rs 10.1.0 ignores `deserialize_with` and `skip_serializing_if` (correct for the TS output) but prints a "failed to parse serde attribute" warning for each of them on every build.
> Extras beyond the plan: the field-less enums also derive `Copy` and `Eq`; new tests `patch_json_absent_keeps_and_null_clears` (Rust) and "generated SettingsPatch is a partial update and null clears a path" (`ui/src/bindings.test.ts`). `cargo fmt` reflowed the plan's test lines (whitespace only).

---

### Task M0-T04: SQLite + migration 0001 + settings service + first commands

**Files:**
- Create: `crates/ac-core/src/db/mod.rs`, `crates/ac-core/src/db/migrations/0001_init.sql`, `crates/ac-core/src/settings.rs`, `crates/ac-core/src/events.rs`, `crates/ac-core/src/proc.rs`
- Modify: `crates/ac-core/src/lib.rs` (Core), `crates/ac-core/Cargo.toml` (`rusqlite_migration = "1"`)
- Create: `src-tauri/src/state.rs`, `src-tauri/src/bridge.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/commands/app.rs`
- Modify: `src-tauri/src/main.rs`
- Test: `crates/ac-core/tests/core_open.rs`

**Interfaces:**
- Consumes: `Settings`, `SettingsPatch`, `AppInfo` (M0-T03), `CoreError` (M0-T01).
- Produces:
  - `#[derive(Clone)] pub struct Db(Arc<Mutex<rusqlite::Connection>>)`; `Db::open(path: &Path) -> Result<Db>` (creates the file, `PRAGMA foreign_keys = ON`, `journal_mode = WAL`, runs migrations); `Db::open_in_memory() -> Result<Db>`; `Db::conn(&self) -> MutexGuard<'_, Connection>`.
  - `0001_init.sql` = the full schema of ARCHITECTURE.md §3, verbatim.
  - `events.rs`: `#[derive(Debug, Clone)] pub enum CoreEvent`. The full set is ARCHITECTURE §6.2, but its payload types arrive in later milestones, so each milestone adds its own variants: M0 `SettingsChanged(Settings)`; M1 `ProjectsChanged(Vec<Project>)`; M2 `SessionChanged(Session)`, `SessionRemoved { id: String }`, `TranscriptAppended { session_id, item: TranscriptItem }`; M4 `AssistantDelta { session_id, id, delta }`, `QueueChanged { session_id, items: Vec<QueuedMessage> }`; M7 `UsageChanged(UsageSnapshot)`. `pub fn name(&self) -> &'static str` returns the kebab-case event name (`"settings-changed"`, `"projects-changed"`, `"session-changed"`, `"session-removed"`, `"transcript-appended"`, `"assistant-delta"`, `"queue-changed"`, `"usage-changed"`); `pub fn payload(&self) -> serde_json::Value` returns the JSON the UI receives (the inner value for tuple variants, the object for struct variants). `settings-changed` is an addition to ARCHITECTURE §6.2 (proposed in this plan).
  - `pub trait EventSink: Send + Sync { fn emit(&self, ev: CoreEvent); }`, `pub struct NullSink;`, `pub struct RecordingSink { events: Mutex<Vec<CoreEvent>> }` with `RecordingSink::new() -> Arc<RecordingSink>` and `events(&self) -> Vec<CoreEvent>` (`CoreEvent: Clone`).
  - `pub struct SettingsService { db: Arc<Db>, sink: Arc<dyn EventSink> }`: `get(&self) -> Result<Settings>`, `set(&self, patch: SettingsPatch) -> Result<Settings>` (emits `SettingsChanged`). Storage: one row per top-level field name in `settings` (`key` = field name, `value_json` = serde_json of the value); `get` starts from `Settings::default()` and overrides each known key; unknown keys and undecodable values are skipped with a `tracing::warn!`.
  - `crates/ac-core/src/proc.rs`: `pub fn cmd(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command` — a `Command` with `CREATE_NO_WINDOW` (`0x0800_0000` via `std::os::windows::process::CommandExt::creation_flags`, `#[cfg(windows)]`) and stdin set to null. **Every process the core spawns goes through `proc::cmd`** (git, version probes, agents, editors). `pub fn first_line_of(program: &str, args: &[&str]) -> Option<String>` runs it and returns trimmed first stdout line on success.
  - `pub struct Core { pub db: Arc<Db>, pub settings: Arc<SettingsService>, pub data_dir: PathBuf }` (every service field of `Core` is an `Arc<…>` so runtimes and other services can hold clones); `Core::open(data_dir: &Path, sink: Arc<dyn EventSink>) -> Result<Core>` (creates `data_dir`, opens `agent-console.db`); `Core::app_info(&self) -> AppInfo` (version = `env!("CARGO_PKG_VERSION")`, versions from `git --version`, `claude --version`, `codex --version`, each `None` on failure; first line, trimmed).
  - Tauri: `pub struct AppState { pub core: Arc<Core> }`; `struct TauriSink(AppHandle)` implementing `EventSink` by `app.emit(ev.name(), payload)` where payload is the variant's inner value; commands `app_info`, `settings_get`, `settings_set(patch: SettingsPatch)`. `main.rs` builds `Core` in `setup` from `app.path().app_data_dir()`; on error shows the message via `tracing::error!` and a native error dialog is **not** used — instead the window loads and `app_info` returns `Err(message)` so the UI shows it (keep a `OnceCell<Result<Arc<Core>, String>>`).

- [x] **Step 1: Write the failing tests** `crates/ac-core/tests/core_open.rs`:

```rust
use ac_core::{events::RecordingSink, model::*, Core};

#[test]
fn settings_roundtrip_and_event() {
    let dir = tempfile::tempdir().unwrap();
    let sink = RecordingSink::new();
    let core = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(core.settings.get().unwrap(), Settings::default());
    let s = core.settings.set(SettingsPatch { language: Some(Language::En), ..Default::default() }).unwrap();
    assert_eq!(s.language, Language::En);
    let reopened = Core::open(dir.path(), sink.clone()).unwrap();
    assert_eq!(reopened.settings.get().unwrap().language, Language::En);
    assert_eq!(sink.events().iter().filter(|e| e.name() == "settings-changed").count(), 1);
}

#[test]
fn settings_ignore_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(dir.path(), RecordingSink::new()).unwrap();
    core.db.conn().execute("INSERT INTO settings(key, value_json) VALUES ('from_the_future', '42'), ('theme', '\"purple\"')", []).unwrap();
    let s = core.settings.get().unwrap();
    assert_eq!(s.theme, Theme::System);
}

#[test]
fn core_open_reports_unwritable_dir() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, "x").unwrap();
    let err = Core::open(&file, RecordingSink::new()).err().expect("must fail");
    assert!(!err.to_string().is_empty());
}

#[test]
fn schema_has_all_tables() {
    let db = ac_core::db::Db::open_in_memory().unwrap();
    let n: i64 = db.conn().query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN \
         ('projects','repos','hosts','accounts','worktrees','sessions','transcript','queued_messages','settings','usage_snapshots')",
        [], |r| r.get(0)).unwrap();
    assert_eq!(n, 10);
}
```

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test core_open` → FAIL: `unresolved import ac_core::events`.
- [x] **Step 3: Implement** `db`, `events`, `settings`, `Core` per Interfaces. Migrations via `rusqlite_migration::Migrations::new(vec![M::up(include_str!("migrations/0001_init.sql"))])`.
- [x] **Step 4: Run.** `cargo test -p ac-core --all-features` → all pass.
- [x] **Step 5: Wire Tauri.** Add `state.rs`, `bridge.rs`, `commands/app.rs` and register `tauri::generate_handler![commands::app::app_info, commands::app::settings_get, commands::app::settings_set]`. `cargo build -p agent-console` → success.
- [x] **Step 6:** `npm run check` → pass.
- [x] **Step 7: Commit.** `git commit -am "feat(M0-T04): sqlite, settings service and first commands"` (add new files first).

> DEVIATION: the startup result is not kept in a static `OnceCell<Result<Arc<Core>, String>>`. `main.rs` manages `AppState { core }` when `Core::open` succeeds and `StartupError(String)` when it fails (logged with `tracing::error!`); `state::core(&AppHandle) -> Result<Arc<Core>, String>` turns either into the `Ok`/`Err(message)` the three commands return, so the window still loads and `app_info` returns the message. Same behaviour, one mechanism for later commands (`State<'_, AppState>`), and `AppState.core` is read (a static would have left it dead code, which `clippy -D warnings` rejects). Commands therefore take `app: AppHandle`.
> DEVIATION: `rusqlite_migration::Error` has no conversion into `CoreError`; `Db::open` maps its `RusqliteError` to `CoreError::Db` and every other migration error (for example a database newer than this build) to `CoreError::Invalid("database migration failed: …")`.
> Extras beyond the plan: `app_info` runs `Core::app_info` in `spawn_blocking` (it starts three processes); `main` installs a plain `tracing_subscriber::fmt()` (M9 replaces it with file logging); extra tests `core_open_reports_corrupt_db` (error text: `database: file is not a database`), `settings::tests::{set_stores_only_the_keys_the_patch_names, set_with_null_clears_a_stored_path, get_skips_a_bad_value_but_keeps_the_good_ones}` and `proc::tests::{first_line_of_reads_the_version_line, first_line_of_is_none_for_a_missing_program, first_line_of_is_none_when_the_program_fails}`.
> Verified end to end with `npm run tauri dev` (WebView2 remote-debugging port, commands called through `__TAURI_INTERNALS__`): `app_info` returns the version, data dir and `git version 2.54.0.windows.1`; `settings_set({ claude_path: null })` clears the path and keeps `theme: "dark"`; `settings_set({ theme: "purple" })` is rejected with `unknown variant`; three `settings-changed` events arrive. The test app data and WebView2 profile folders were deleted afterwards.

---

### Task M0-T05: UI IPC layer (`Api`, `TauriApi`, `FakeApi`, context)

**Files:**
- Create: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts`, `ui/src/ipc/index.ts`, `ui/src/ipc/context.tsx`, `ui/src/state/registry.ts`, `ui/src/test/render.tsx`, `ui/src/ipc/fake.test.ts`
- Modify: `ui/package.json` (devDependencies `@testing-library/user-event@^14`, `@testing-library/jest-dom@^6` if T02 did not add them)
- Modify: `ui/package.json` (add `@tauri-apps/plugin-dialog@^2`), `src-tauri/Cargo.toml` (`tauri-plugin-dialog = "2"`), `src-tauri/src/main.rs` (`.plugin(tauri_plugin_dialog::init())`), `src-tauri/capabilities/default.json` (add `"dialog:default"`)

**Interfaces:**
- Consumes: bindings `AppInfo`, `Settings`, `SettingsPatch`.
- Produces:
  - `api.ts`:
    ```ts
    export type EventPayload = { "settings-changed": Settings };   // later milestones add keys
    export type EventName = keyof EventPayload;
    export interface Api {
      appInfo(): Promise<AppInfo>;
      settingsGet(): Promise<Settings>;
      settingsSet(patch: SettingsPatch): Promise<Settings>;
      pickFolder(): Promise<string | null>;
      on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void;
    }
    ```
  - `tauri.ts`: `export class TauriApi implements Api` using `invoke` from `@tauri-apps/api/core`, `listen` from `@tauri-apps/api/event` (returns a sync unsubscribe that calls the awaited unlisten), `open({ directory: true })` from `@tauri-apps/plugin-dialog`.
  - `seed.ts`: `export type Seed = { settings: Settings; appInfo: AppInfo }` (later milestones add `projects`, `hosts`, `sessions`, …); `export function defaultSeed(): Seed`.
  - `fake.ts`: `export class FakeApi implements Api` — `constructor(seed: Seed = defaultSeed())` storing it as `readonly seed: Seed` (tests read it); `calls: { name: string; args: unknown[] }[]`; `emit<E extends EventName>(event: E, payload: EventPayload[E]): void`; `nextFolder: string | null` (what `pickFolder` returns, default `null`); `settingsSet` merges the patch, emits `settings-changed`, resolves the new settings. Every method pushes to `calls`.
  - `index.ts`: `export const api: Api = "__TAURI_INTERNALS__" in window ? new TauriApi() : new FakeApi();`
  - `context.tsx`: `ApiProvider({ api, children })`, `useApi(): Api` (defaults to `index.ts`'s `api` when no provider), plus module-level `setCurrentApi(api: Api): void` and `currentApi(): Api` (defaults to `index.ts`'s `api`). `ApiProvider` calls `setCurrentApi(api)` on render. **Stores never take an api parameter for side effects; they call `currentApi()`.**
  - `test/render.tsx`: `export function renderWithApi(ui: ReactElement, api = new FakeApi()): RenderResult & { api: FakeApi; user: ReturnType<typeof userEvent.setup> }` — calls every store's `reset()`, then `setCurrentApi(api)`, wraps in `ApiProvider`, and returns `user = userEvent.setup()`. It does **not** change the language: the default is Vietnamese (`vi`); tests that assert English text call `setLanguage("en")` in `beforeEach` (stores register themselves in `ui/src/state/registry.ts`: `export const resetters: (() => void)[] = []`).

- [x] **Step 1: Write the failing tests** `ui/src/ipc/fake.test.ts`:

```ts
import { expect, test, vi } from "vitest";
import { FakeApi } from "./fake";

test("settingsSet merges, logs the call and emits settings-changed", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  const off = api.on("settings-changed", seen);
  const s = await api.settingsSet({ theme: "dark" } as never);
  expect(s.theme).toBe("dark");
  expect(s.language).toBe("vi");
  expect(seen).toHaveBeenCalledWith(expect.objectContaining({ theme: "dark" }));
  expect(api.calls.map(c => c.name)).toContain("settingsSet");
  off();
  await api.settingsSet({ theme: "light" } as never);
  expect(seen).toHaveBeenCalledTimes(1);
});

test("pickFolder returns the configured folder", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code\\demo";
  expect(await api.pickFolder()).toBe("C:\\code\\demo");
});
```

(Cast `as never` is used because `SettingsPatch` fields are all optional but typed `T | null | undefined`; if the binding already allows partial objects, drop the cast.)

- [x] **Step 2: Run and see it fail.** `npm --prefix ui test -- src/ipc/fake.test.ts` → FAIL: `Failed to resolve import "./fake"`.
- [x] **Step 3: Implement** the files in Interfaces.
- [x] **Step 4: Run.** → 2 passed. `npm --prefix ui run typecheck` → clean.
- [x] **Step 5:** `cargo build -p agent-console` (plugin registered) and `npm run check` → pass.
- [x] **Step 6: Commit.** `git add -A ui/src src-tauri ui/package.json ui/package-lock.json && git commit -m "feat(M0-T05): ui ipc layer with fake api"`

> DEVIATION: `FakeApi.on` (and the `emit` test helper) are not appended to `calls`; every other method is. Later plans assert `api.calls.at(-1)` is the last command (M2-T08, M3, M4, M6), and an effect that re-subscribes after a click would make those flaky. `fake.test.ts` drops the `as never` casts because `SettingsPatch` is a partial type since M0-T03.
> Extras beyond the plan: `FakeApi.settingsSet` follows the Rust patch contract (an absent or `undefined` key keeps the value, `null` clears a path) with test `settingsSet keeps absent keys and clears a path with null, like the Rust side` in `fake.test.ts`; `ui/src/test/render.test.tsx` (3 tests: components and stores get the same api, registered resets run before the render, `rerender` keeps the api) — `renderWithApi` hands the provider to Testing Library as `wrapper` so `rerender` keeps it; `TauriApi.on` ignores events that arrive after the synchronous unsubscribe and unlistens once `listen` resolves.
> Dependencies added: `@tauri-apps/plugin-dialog` 2.8.4 (npm, `ui/package.json`) and `tauri-plugin-dialog` 2.8.4 (cargo; it pulls `tauri-plugin-fs` 2.7.1 and `rfd` 0.17.2 into `Cargo.lock`). `Cargo.lock` is committed with this task.

---

### Task M0-T06: i18n (VI/EN) + design tokens + theme

**Files:**
- Create: `ui/src/i18n/index.ts`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`, `ui/src/i18n/i18n.test.ts`
- Create: `ui/src/styles/tokens.css`, `ui/src/styles/base.css`, `ui/src/app/theme.ts`, `ui/src/app/theme.test.ts`
- Create: `ui/src/state/ui.ts` (registers its `reset` in `state/registry.ts` from M0-T05)
- Modify: `ui/src/main.tsx` (import the CSS)

**Interfaces:**
- Consumes: `Settings`, `Theme`, `Language` bindings; `useApi`.
- Produces:
  - `en.ts`: `export const en = { "app.name": "Agent Console", … } as const;` — `vi.ts`: `export const vi: Record<keyof typeof en, string>`.
  - `index.ts`: `export type Key = keyof typeof en; export function t(key: Key, vars?: Record<string, string | number>): string` (replaces `{name}`; falls back to `en`, then to the key); `export function setLanguage(lang: Language): void`; `export function useT(): typeof t` (re-renders on language change via `useUi`).
  - `theme.ts`: `export function resolveTheme(theme: Theme, prefersDark: boolean): "light" | "dark"`; `export function applyTheme(theme: Theme): () => void` — sets `document.documentElement.dataset.theme`, and for `system` subscribes to `matchMedia("(prefers-color-scheme: dark)")` change events; returns the unsubscribe.
  - `state/ui.ts`: `export const useUi = create<UiState>()` with `view: "chat" | "grid" | "settings"`, `currentSessionId: string | null`, `sidebarCollapsed: boolean`, `hostFilter: string | null`, `theme: Theme`, `language: Language`, `paletteOpen: boolean`, `detailsOpen: boolean`, `dialog: null | { kind: "addProject"; returnTo?: "createWorktree" }` (later milestones may add dialog kinds), `createDialog: { open: boolean; name?: string; projectId?: string; parentId?: string }` (default `{ open: false }`), `settingsSection: string | null`, and setters `setView`, `openSession(id)`, `setSidebarCollapsed`, `setHostFilter`, `setTheme`, `setLanguage`, `setPaletteOpen`, `setDetailsOpen`, `openDialog(d)`, `closeDialog()`, `openCreate(prefill?: { name?: string; projectId?: string; parentId?: string })` (sets `createDialog = { open: true, ...prefill }`), `closeCreate()`, `openSettings(section?)` (sets `view = "settings"` and `settingsSection`), `reset()`. Registers `reset` in `state/registry.ts`.
  - `tokens.css`: CSS variables for `:root, [data-theme="light"]` and `[data-theme="dark"]`, exact values:

| var | light | dark |
|---|---|---|
| `--canvas` | `#f2f2f7` | `#000000` |
| `--surface` (mockup `--solid`/`--bg`) | `#ffffff` | `#1c1c1e` |
| `--bg2` | `#f2f2f7` | `#0e0e10` |
| `--bg3` | `#e9e9eb` | `#2c2c2e` |
| `--line` | `#e5e5ea` | `#2c2c2e` |
| `--line-strong` | `#d1d1d6` | `#3a3a3c` |
| `--text` / `--sub` / `--faint` | `#111113` / `#636366` / `#6e6e73` | `#f2f2f7` / `#aeaeb2` / `#98989d` |
| `--blue` (primary fill) | `#1f5eff` | `#1f5eff` |
| `--blue-soft` | `#e8efff` | `rgba(76,141,255,.18)` |
| `--acc` / `--acc-hover` / `--on-acc` | `#1650f0` / `#1243c8` / `#ffffff` | `#4c8dff` / `#6ea2ff` / `#ffffff` |
| `--bub` (others' bubble) | `#e9e9eb` | `#2c2c2e` |
| `--ok` / `--ok-soft` | `#1a7f37` / `#e7f4ea` | `#3fb950` / `rgba(63,185,80,.14)` |
| `--warn` / `--warn-soft` | `#8a5a00` / `#fff5dd` | `#d6a243` / `rgba(214,162,67,.13)` |
| `--bad` / `--bad-soft` | `#c42b1c` / `#fdeceb` | `#f47067` / `rgba(244,112,103,.13)` |
| `--org` / `--org-soft` | `#b54708` / `#fff1e6` | `#e8935a` / `rgba(232,147,90,.13)` |
| `--branch` | `#1f5eff` | `#7fb0ff` |
| `--term` / `--termtext` | `#0f1720` / `#d8dee9` | `#0a0e14` / `#d4dae3` |
| `--shadow` | `0 1px 2px rgba(17,17,19,.06)` | `0 1px 2px rgba(0,0,0,.5)` |
| `--r` | `12px` | `12px` |

  - `base.css`: `font: 14px/1.4 "Segoe UI Variable","Segoe UI",system-ui,sans-serif`; monospace `"Cascadia Mono","Cascadia Code",Consolas,monospace` as `--mono`; `:focus-visible { outline: 2px solid var(--acc); outline-offset: 2px }`; `@media (prefers-reduced-motion: reduce) { *{animation:none!important;transition:none!important} }`; `color-scheme` per theme.

- [x] **Step 1: Write the failing tests.** `ui/src/i18n/i18n.test.ts`:

```ts
import { expect, test } from "vitest";
import { en } from "./en";
import { vi as viDict } from "./vi";
import { t, setLanguage } from "./index";

test("vi and en have identical key sets", () => {
  expect(Object.keys(viDict).sort()).toEqual(Object.keys(en).sort());
});
test("t interpolates and switches language", () => {
  setLanguage("en");
  expect(t("app.name")).toBe("Agent Console");
  setLanguage("vi");
  expect(t("sidebar.hiddenProjects", { n: 2 })).toBe("Hiện 2 dự án đã ẩn");
});
```

`ui/src/app/theme.test.ts`:

```ts
import { expect, test, vi } from "vitest";
import { applyTheme, resolveTheme } from "./theme";

test("resolveTheme", () => {
  expect(resolveTheme("light", true)).toBe("light");
  expect(resolveTheme("system", true)).toBe("dark");
  expect(resolveTheme("system", false)).toBe("light");
});
test("system_theme_follows_media_query", () => {
  let listener: ((e: { matches: boolean }) => void) | undefined;
  const mql = { matches: false, addEventListener: (_: string, l: typeof listener) => { listener = l; }, removeEventListener: vi.fn() };
  vi.stubGlobal("matchMedia", () => mql);
  const off = applyTheme("system");
  expect(document.documentElement.dataset.theme).toBe("light");
  listener!({ matches: true });
  expect(document.documentElement.dataset.theme).toBe("dark");
  off();
  expect(mql.removeEventListener).toHaveBeenCalled();
});
```

- [x] **Step 2: Run and see them fail.** `npm --prefix ui test -- src/i18n src/app/theme.test.ts` → FAIL: `Failed to resolve import "./en"`.
- [x] **Step 3: Implement.** Start the dictionaries with the keys M0 needs (`app.name`, `titlebar.search` = "Tìm phiên, dự án, cài đặt…" / "Search sessions, projects, settings…", `titlebar.minimize`, `titlebar.maximize`, `titlebar.close`, `titlebar.theme`, `sidebar.splitView` = "Xem song song" / "Split view", `sidebar.hosts` = "Máy chủ" / "Hosts", `sidebar.workspaces` = "Workspaces" / "Workspaces", `sidebar.settings` = "Cài đặt" / "Settings", `sidebar.collapse` = "Thu gọn" / "Collapse", `sidebar.expand` = "Mở rộng" / "Expand", `sidebar.hiddenProjects` = "Hiện {n} dự án đã ẩn" / "Show {n} hidden projects", `main.empty` = "Chọn một phiên bên trái hoặc nhấn Ctrl N để tạo mới" / "Pick a session on the left or press Ctrl N to create one", `common.cancel`, `common.save`, `common.close`). Later tasks add keys to both files in the same commit. Wording rules: address the user as "bạn"; keep commit/push/merge/branch/worktree/test/build in English (S-GL-1).
- [x] **Step 4: Run.** → pass.
- [x] **Step 5:** `npm run check` → pass.
- [x] **Step 6: Commit.** `git add ui/src && git commit -m "feat(M0-T06): i18n, tokens and theme"`

> DEVIATION: `useUi.reset()` keeps `theme` and `language` (the user's saved preferences, not session state). With a full reset `renderWithApi` would undo a `beforeEach(() => setLanguage("en"))`, which the M8/M9 tests rely on. To still start every test in Vietnamese, `ui/src/test/setup.ts` (not in the task's file list) calls `setLanguage("vi")` after each test, and gives jsdom a `matchMedia` stub (jsdom has none and `applyTheme("system")` needs one; a test can still replace it with `vi.stubGlobal`).
> DEVIATION: `tokens.css` has one token more than the table: `--shell` (light `#ffffff`, dark `#0e0e10`), the title bar and sidebar background in `mockup.html`'s final CSS layer (`--shell`). The plan's "sidebar on `--canvas`" (`#f2f2f7` / `#000000`) would not match the mockup, so M0-T07 uses `--shell` for both.
> Extras beyond the plan: `useUi.setTheme`, `setLanguage` and `setSidebarCollapsed` also save through `currentApi().settingsSet` (stores call `currentApi()` for side effects; `setSidebarCollapsed` reads `settingsGet` first because `settings.sidebar` is saved whole), while `i18n.setLanguage` only switches the display; `"app.name"` is `APP_NAME` in both dictionaries (S-GL-3: one constant); `base.css` also carries the mockup's scrollbar and `::selection` and starts the font stack with `"Segoe UI Variable Text"` like the mockup; `ui/src/state/ui.test.ts` (6 tests, the `useUi` contract M1/M2 build on).

---

### Task M0-T07: App shell — title bar, sidebar skeleton, main area, status bar

**Files:**
- Create: `ui/src/app/TitleBar.tsx`, `ui/src/app/titlebar.css`, `ui/src/features/sidebar/Sidebar.tsx`, `ui/src/features/sidebar/sidebar.css`, `ui/src/app/StatusBar.tsx`, `ui/src/app/statusbar.css`, `ui/src/app/layout.css`, `ui/src/ui/Icon.tsx`, `ui/src/app/Shell.test.tsx`
- Modify: `ui/src/app/App.tsx`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: `useUi`, `t`/`useT`, `applyTheme`, `useApi`, `Settings`.
- Produces:
  - `Api` additions: `windowMinimize(): Promise<void>`, `windowToggleMaximize(): Promise<void>`, `windowClose(): Promise<void>` (Tauri: `getCurrentWindow()` from `@tauri-apps/api/window`; capability permissions `core:window:allow-minimize`, `core:window:allow-toggle-maximize`, `core:window:allow-close`, `core:window:allow-start-dragging`). Fake: record calls.
  - `<Icon name: IconName; size?: 12|14|16|20; title?: string />` — inline SVG (24×24 viewBox, stroke `currentColor`, width 1.8, round caps/joins, `aria-hidden` unless `title`). `IconName` union and path strings copied from the mockup's `const ICONS` map (`grep -n "^const ICONS" docs/design/mockup.html`), at least: `grid, gear, chevl, chevr, chevd, plus, dots, sliders, folder, eye, eyeoff, trash, search, moon, sun, monitor, terminal, server, x, min, check, alert, link, branch, pin, file, clip, play, pause, stop, zap, clock, users, activity, chat, diff, info, layers`.
  - `App` loads settings once (`settingsGet`) into `useUi` (theme, language, sidebarCollapsed from `settings.sidebar.collapsed`), applies the theme, then renders `<TitleBar/>`, a grid `<Sidebar/> <main/>` and `<StatusBar/>`. If `appInfo()` rejects, it renders a full-window error panel with the message and nothing else.
  - `TitleBar`: `data-tauri-drag-region` on the bar; logo + `APP_NAME`; centred search button (`role="button"`, text `t("titlebar.search")`, kbd "Ctrl K"; click → `useUi.setPaletteOpen(true)`); VI | EN segmented pill (`aria-pressed`); theme button cycling System → Light → Dark (title shows the current theme); three window buttons with `aria-label`s.
  - Language and theme changes call `api.settingsSet({ language })` / `({ theme })`.
  - `Sidebar` skeleton (filled by M1/M2): Split view item, "Máy chủ" section slot, "Workspaces" header slot, scrolling middle, bottom pinned Settings item and Collapse button. Collapse toggles `useUi.sidebarCollapsed` and persists `settingsSet({ sidebar: { …current, collapsed } })`. Collapsed width 60 px shows icons only with `title` tooltips; expanded 272 px.
  - `StatusBar`: 24 px bar with two empty slots `data-slot="left"` / `data-slot="right"` (filled in M7).
  - Layout CSS: grid `var(--railw) minmax(0,1fr) [details 340px when open]`, title bar 42 px, status bar 24 px, sidebar on `--canvas`, main on `--surface`. Match `docs/design/mockup.html` visually (open it side by side).

- [x] **Step 1: Write the failing tests** `ui/src/app/Shell.test.tsx`:

```tsx
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import App from "./App";
import { renderWithApi } from "../test/render";

test("language pill switches strings and persists", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await userEvent.click(screen.getByRole("button", { name: "EN" }));
  expect(await screen.findByText("Split view")).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "en" }] });
});

test("window buttons call the api", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Thu nhỏ" }));
  await userEvent.click(screen.getByRole("button", { name: "Đóng" }));
  expect(api.calls.map(c => c.name)).toEqual(expect.arrayContaining(["windowMinimize", "windowClose"]));
});

test("collapse persists sidebar.collapsed", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Thu gọn" }));
  await waitFor(() => expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed"));
  const set = api.calls.filter(c => c.name === "settingsSet").at(-1);
  expect((set!.args[0] as { sidebar: { collapsed: boolean } }).sidebar.collapsed).toBe(true);
});

test("app info failure shows the error panel", async () => {
  const { FakeApi } = await import("../ipc/fake");
  const api = new FakeApi();
  api.appInfo = () => Promise.reject("database is locked");
  renderWithApi(<App />, api);
  expect(await screen.findByText(/database is locked/)).toBeInTheDocument();
});
```

(i18n keys used: `titlebar.minimize` = "Thu nhỏ"/"Minimize", `titlebar.close` = "Đóng"/"Close".)

- [x] **Step 2: Run and see it fail.** `npm --prefix ui test -- src/app/Shell.test.tsx` → FAIL: unable to find text "Xem song song".
- [x] **Step 3: Implement** the components and Api additions per Interfaces. Ctrl B is wired in M0-T08 with the hotkey system.
- [x] **Step 4: Run.** → 4 passed.
- [x] **Step 5: Visual check.** `npm --prefix ui run dev`, open http://localhost:1420 next to `docs/design/mockup.html`; compare title bar height, sidebar width, fonts, colours in light and dark. `npm run tauri dev`: drag the window by the title bar; window buttons work.
- [x] **Step 6:** `npm run check` → pass.
- [x] **Step 7: Commit.** `git add -A ui/src src-tauri/capabilities && git commit -m "feat(M0-T07): app shell with title bar, sidebar and status bar"`

> DEVIATION: `App` renders nothing until `settingsGet` resolves, so the M0-T02 test `App.test.tsx` is now async (`renderWithApi` + `findByText`). `appInfo()` runs at the same time but the shell does not wait for it (`app_info` starts three version probes and would delay the first paint by their slowest); if it rejects the shell is replaced by the error panel. A rejected `settingsGet` shows the same panel (when the core cannot open, all three commands return that message).
> DEVIATION: the error panel is the message plus a heading and a Close button (`windowClose`): the window has no frame, so without the button Alt+F4 would be the only way out. Its background is a drag region.
> DEVIATION: the title bar is a three-column grid (`1fr minmax(0,520px) 1fr`) so the search pill is exactly centred on the window (the mockup's flex row leaves it 29 px left of centre), and minimize / maximize / close are 46 × 42 px buttons (the mockup draws bare 14 px icons that are not controls). The bar uses `data-tauri-drag-region="deep"`: Tauri 2.12's drag script then treats everything in the bar as a handle except buttons. Sidebar and title bar use `--shell`, hovered rows `--hover` (two tokens beyond the M0-T06 table, both from the mockup's final CSS layer).
> Extras beyond the plan: `Icon` draws 39 icons (the plan's list plus `max`) with its path strings generated from the mockup's `ICONS` map; i18n keys `app.startupError`, `titlebar.language`, `theme.system|light|dark`, `sidebar.label`, `statusbar.label`; `Shell.test.tsx` has 4 more tests (saved settings apply on start; theme button cycles and saves; search pill, Split view and Settings items; a rejected `settings_get` shows the panel and Close calls `windowClose`).
> Visual check, done twice. (1) `npm --prefix ui run dev` with headless Edge over the DevTools protocol: screenshots in light, dark, collapsed and English, and every computed style of the title bar, brand, search pill, language pill, theme button, sidebar, nav items, section label and status bar (heights, paddings, radii, fonts, colours) compared with `mockup.html` in both themes: all equal except the deliberate differences above. `system` followed the emulated OS scheme live (light, dark, light). (2) `npm run tauri dev` with the WebView2 debugging port: the shell renders from the real `settings_get` (`app_info` returns git and Claude versions); the EN pill, theme button and collapse button reach `settings_get` (the other sidebar options are kept); maximize toggles (false, true, false), minimize works, the Close button ends the app; no script error. Tauri's own `isDragRegion` (copied from `tauri-2.12.6/src/window/scripts/drag.js`) applied to the live DOM: the bar, brand, gaps and the language pill background are handles, every button is not. Not exercised: a real mouse drag of the window (no OS-level input from here). The test app data and WebView2 profile folders were deleted afterwards.

---

### Task M0-T08: Interaction infrastructure — hotkeys with overlay guard, Menu, Modal, Flash

**Files:**
- Create: `ui/src/ui/hotkeys.ts`, `ui/src/ui/overlay.ts`, `ui/src/ui/Menu.tsx`, `ui/src/ui/menu.css`, `ui/src/ui/Modal.tsx`, `ui/src/ui/modal.css`, `ui/src/ui/flash.ts`, `ui/src/ui/Flash.tsx`
- Test: `ui/src/ui/hotkeys.test.tsx`, `ui/src/ui/Menu.test.tsx`, `ui/src/ui/Modal.test.tsx`
- Modify: `ui/src/app/App.tsx` (mount `<Flash/>`, bind Ctrl B)

**Interfaces:**
- Produces:
  - `overlay.ts`: `export const useOverlayStore = create<{ open: Set<string>; openOverlay(id: string): void; closeOverlay(id: string): void; anyOpen(): boolean; reset(): void }>()`. Exported helper aliases `open(id)`, `close(id)`, `anyOpen()` for non-React callers.
  - `hotkeys.ts`: `export function useHotkey(combo: string, handler: (e: KeyboardEvent) => void, opts?: { allowInInput?: boolean; allowWithOverlay?: boolean; enabled?: boolean }): void`. Combo grammar: lowercase, `+`-joined, modifiers `mod` (Ctrl or Meta), `shift`, `alt`, then a key name compared to `e.key.toLowerCase()` (`"mod+k"`, `"mod+n"`, `"mod+b"`, `"mod+enter"`, `"escape"`, `"a"`, `"j"`, `"shift+f10"`). One `window` keydown listener (capture phase) dispatches to registered handlers, last registered first; a matching handler calls `e.preventDefault()`. Guards: skip when `useOverlayStore.anyOpen()` and not `allowWithOverlay`; skip when the event target is `input`, `textarea`, `select` or `[contenteditable]` and not `allowInInput`. Letter keys match regardless of Shift/CapsLock case.
  - `Menu.tsx`:
    ```ts
    export type MenuItem =
      | { kind: "item"; label: string; icon?: IconName; onSelect: () => void; danger?: boolean; confirmLabel?: string; kbd?: string; checked?: boolean; keepOpen?: boolean }
      | { kind: "sep" } | { kind: "head"; label: string } | { kind: "custom"; node: ReactNode };
    export function Menu(props: { items: MenuItem[]; onClose: () => void; anchor?: HTMLElement; point?: { x: number; y: number }; label: string }): JSX.Element
    ```
    Renders in a portal, `role="menu"`, `aria-label={label}`; items `role="menuitem"` (or `menuitemradio` with `aria-checked` when `checked !== undefined`). Positions below the anchor (or at the point) and clamps inside the viewport with an 8 px margin. Focus moves to the first item; ↑/↓ cycle; Enter/Space activate; Esc closes and returns focus to `anchor`; pointerdown outside closes; registers itself in the overlay store while mounted. `confirmLabel`: first activation swaps the label to `confirmLabel` and adds `.confirm`; the second calls `onSelect`. After `onSelect`, closes unless `keepOpen`.
  - `Modal.tsx`: `export function Modal(props: { title: string; onClose: () => void; width?: number; children: ReactNode; footer?: ReactNode }): JSX.Element` — portal, backdrop (click closes), `role="dialog"` `aria-modal="true"` `aria-labelledby`, focuses the first focusable element, Tab/Shift Tab trapped, Esc closes (handled inside the modal, not via `useHotkey`), registers in the overlay store, 22 px radius, default width 512.
  - `flash.ts`: `export function flash(text: string): void` → `useFlash` store; `Flash.tsx` renders the latest message in a `role="status" aria-live="polite"` pill, bottom centre, auto-hides after 2600 ms.
  - App binds `useHotkey("mod+b", toggleSidebar)` (same persistence as the Collapse button).

- [x] **Step 1: Write the failing tests.** `ui/src/ui/hotkeys.test.tsx`:

```tsx
import { fireEvent, render } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useHotkey } from "./hotkeys";
import { useOverlayStore } from "./overlay";

function Probe({ fn, opts }: { fn: () => void; opts?: Parameters<typeof useHotkey>[2] }) {
  useHotkey("mod+n", fn, opts);
  useHotkey("j", fn, opts);
  return <input aria-label="field" />;
}

test("fires on ctrl and on any letter case", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  fireEvent.keyDown(window, { key: "J", shiftKey: true });
  expect(fn).toHaveBeenCalledTimes(2);
});
test("hotkeys_blocked_while_overlay_open", () => {
  const fn = vi.fn();
  render(<Probe fn={fn} />);
  useOverlayStore.getState().openOverlay("dlg");
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).not.toHaveBeenCalled();
  useOverlayStore.getState().closeOverlay("dlg");
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  expect(fn).toHaveBeenCalledTimes(1);
});
test("hotkeys_ignored_in_inputs", () => {
  const fn = vi.fn();
  const { getByLabelText } = render(<Probe fn={fn} />);
  fireEvent.keyDown(getByLabelText("field"), { key: "j" });
  expect(fn).not.toHaveBeenCalled();
});
```

`ui/src/ui/Menu.test.tsx`:

```tsx
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Menu } from "./Menu";

test("keyboard navigation, two-step confirm, escape closes", async () => {
  const del = vi.fn(); const pin = vi.fn(); const close = vi.fn();
  render(<Menu label="Session" point={{ x: 10, y: 10 }} onClose={close} items={[
    { kind: "item", label: "Pin", onSelect: pin },
    { kind: "sep" },
    { kind: "item", label: "Delete…", danger: true, confirmLabel: "Click again to delete", onSelect: del },
  ]} />);
  expect(screen.getByRole("menuitem", { name: "Pin" })).toHaveFocus();
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(del).not.toHaveBeenCalled();
  expect(screen.getByRole("menuitem", { name: "Click again to delete" })).toBeInTheDocument();
  await userEvent.keyboard("{Enter}");
  expect(del).toHaveBeenCalledTimes(1);
  expect(close).toHaveBeenCalled();
});
test("menu_clamps_to_viewport", () => {
  Object.defineProperty(window, "innerWidth", { value: 800, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: 600, configurable: true });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { get: () => 200, configurable: true });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { get: () => 100, configurable: true });
  render(<Menu label="m" point={{ x: 790, y: 590 }} onClose={() => {}} items={[{ kind: "item", label: "A", onSelect: () => {} }]} />);
  const el = screen.getByRole("menu");
  expect(el.style.left).toBe("592px");   // min(790, 800 - 200 - 8)
  expect(el.style.top).toBe("492px");    // min(590, 600 - 100 - 8)
});
```

The Menu computes `left = max(8, min(x, innerWidth - offsetWidth - 8))` and the same for `top`, measured after the first render (layout effect).

`ui/src/ui/Modal.test.tsx`:

```tsx
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Modal } from "./Modal";
import { useOverlayStore } from "./overlay";

test("focus trap, escape closes, overlay registered", async () => {
  const close = vi.fn();
  render(<Modal title="Create worktree" onClose={close}><input aria-label="Name" /><button>Create</button></Modal>);
  expect(screen.getByRole("dialog", { name: "Create worktree" })).toBeInTheDocument();
  expect(screen.getByLabelText("Name")).toHaveFocus();
  expect(useOverlayStore.getState().anyOpen()).toBe(true);
  await userEvent.tab(); await userEvent.tab();
  expect(screen.getByLabelText("Name")).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  expect(close).toHaveBeenCalled();
});
```

- [x] **Step 2: Run and see them fail.** `npm --prefix ui test -- src/ui` → FAIL: `Failed to resolve import "./hotkeys"`.
- [x] **Step 3: Implement** per Interfaces. Menu/Modal styling: surface background, 1 px `--line-strong` border, `--shadow` plus `0 16px 48px rgba(0,0,0,.18)`, item height 32 px, danger items `--bad`, `.confirm` item background `--bad-soft`.
- [x] **Step 4: Run.** → all pass. Add one Shell test: `fireEvent.keyDown(window, { key: "b", ctrlKey: true })` toggles `.sidebar-collapsed`.
- [x] **Step 5:** `npm run check` → pass.
- [x] **Step 6: Commit.** `git add ui/src && git commit -m "feat(M0-T08): hotkeys with overlay guard, menu, modal, flash"`

> DEVIATION: `flash.ts` and `Flash.tsx` (names that differ only in case) cannot both exist: on Windows the resolver reads `ui/Flash` and `ui/flash` as one path and picks `flash.ts`, so `<Flash />` was `undefined` (RED: "Element type is invalid … got: undefined"), and TypeScript refuses it too (TS1261 "differs … only in casing"). They are one file, `ui/src/ui/flash.tsx`, exporting `flash`, `useFlash` and `Flash`. **Always import it as `"../ui/flash"`** (never `"../ui/Flash"`), for the function and for the component. The styles are in `ui/src/ui/flash.css` (a file the task does not list).
> DEVIATION: `useHotkey` hands a key to one handler: the one registered last that matches the combo and passes the guards. The plan only says "last registered first"; stopping at the first match means nested components cannot both act on Esc. `Modal` and `Menu` handle Esc themselves (a document capture listener) and act only when they are the newest overlay (`isTopOverlay(id)`, an export beyond the plan in `overlay.ts`), so a menu opened from a dialog takes the first Esc.
> Extras beyond the plan: `useHotkey` ignores keys that belong to an IME composition (`isComposing`; Vietnamese typing) and matches a plain letter in either case but `mod+n` and `mod+shift+n` are different combos; `Menu` closes when focus leaves it (Tab out) and leaves a press on its anchor to the anchor's own click handler, so the same button opens and closes it; `Modal` gives focus back to where it was and ignores a press that starts inside the dialog and ends on the backdrop (it closes on `mousedown` on the backdrop); the `.menu`, `.modal` and `.flash` CSS ports the mockup's `.pmenu`/`.pmi`, `.modal` and `.flash` rules onto tokens. Tests: 15 more across `hotkeys.test.tsx`, `Menu.test.tsx`, `Modal.test.tsx` and a new `flash.test.tsx`, plus the Ctrl B test in `Shell.test.tsx`.
> Verified in the running desktop app (`npm run tauri dev`, WebView2 debugging port, real key events through `Input.dispatchKeyEvent`): Ctrl B collapses and expands the sidebar and each change reaches `settings_get`. `Menu`, `Modal` and `Flash` have no screen yet, so their look was checked on a throw-away page (deleted, not committed) in light and dark, including the confirm state of a danger item.
