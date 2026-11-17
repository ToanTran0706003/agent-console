# M9 — Settings, Release & Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship v1 as a Windows installer whose settings page contains only settings that really work, and which survives restarts and exits cleanly. Every SPEC requirement must trace to a test.

**Architecture:**
- **Settings page:** a React feature folder built from a row registry, so one diacritic-insensitive filter searches every row. Sections read and write through the existing `settingsGet` / `settingsSet`, accounts, projects and hosts commands.
- **Core additions:** `health.rs` (tool version detection), `SessionService::recover_after_restart`, and `Core::shutdown`.
- **Shell additions (`src-tauri`):** file logging, the window-state plugin, exit hooks, and NSIS bundling.

**Tech Stack:** React + zustand + Vitest; Rust `ac-core`; Tauri 2 with `tauri-plugin-window-state` and `tauri-plugin-notification`; `tracing` + `tracing-appender` (new, see Global Constraints); NSIS via `tauri build`.

**Spec:** `docs/product/SPEC.md` §1, §2 (S-SH-3), §3 (S-SB-9), §13 (S-NT-1 test button), §14 (S-SE-1); AUDIT.md "Settings" and bug #5; ARCHITECTURE §1, §8 rules 4–5.

## Global Constraints

- Settings shows only rows that change real behaviour. No placeholders, no "coming soon".
- Sections, in order: General · Agents · Accounts · Notifications · Git · Projects · Hosts · Shortcuts · About (S-SE-1).
- The search matches the translated label plus keywords, case- and diacritic-insensitive (`đ` = `d`). It reuses `fold` from `ui/src/features/palette/search.ts` (M7-T02).
- Settings changes save immediately on change (no Save button). The exceptions are free-text fields, which save on blur or Enter: paths, ticket pattern, ledger path, template. A backend error shows inline under its field.
- Removed projects never appear anywhere in Settings (AUDIT bug #5).
- New dependency: `tracing-appender = "0.2"` (daily rotation, 7 files kept). Add it to the ARCHITECTURE §1 table in M9-T03.
- New settings key: `default_branch_prefix: BranchPrefix` (default `GitUsername`). It is used for projects added after the change. Add it to the ARCHITECTURE §4 `Settings` struct in M9-T01.
- Installer: NSIS, per-user install (`installMode: "currentUser"`), product name `Agent Console`, version `0.1.0`, identifier `com.agentconsole.app`.
- Versions in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` must be equal; `npm run check` enforces this (M9-T05).

## Review Focus

1. **Searching Settings without diacritics**: "thong bao" finds "Thông báo". Test `filter_matches_without_diacritics` (M9-T01).
2. **Removed projects** must not appear in the Projects section. Test `removed_project_not_in_settings` (M9-T02).
3. **The app restarts while sessions are Working, NeedsPermission or Starting.** Chat sessions must come back Sleeping, never "Working" forever. Test `recover_marks_running_chat_sessions_sleeping` (M9-T04).
4. **The app exits while agents and terminals run.** Every runtime must be stopped and no orphan `claude.exe` / `codex.exe` left behind. Test `shutdown_stops_every_running_session` (M9-T04).
5. **Bad input in a settings field** (missing account folder, invalid ticket regex, empty custom branch prefix) shows an inline error and keeps the old value. Tests `shows_backend_error_inline` (M9-T02) and `custom_prefix_requires_text` (M9-T01).

---

### Task M9-T01: Settings page shell + search + General / Agents / Notifications / Git / Shortcuts / About

> NOTE (17/11): Api.notifyTest (M7-T05) and Api.openFolder (M7-T06) were absent at M9-T01 implementation time; no commands were added by M9-T01. M9-T03 now wires About's folder buttons to Api.openFolder; the missing native M7-T06 command is tracked below. The notification control remained unwired until M9-T06, which wired it (see the M9-T06 notes).
> NOTE (17/11): M9-T01/T02 validation: 18 settings UI tests and 2 branch-prefix tests pass; full UI 314 tests pass; typecheck, cargo check (agent-console), workspace clippy (all targets/features) and fmt pass offline. The full core run has only the 3 known sandbox git-clone failures (Win32 error 5). Full-check boxes below stay open because manual desktop verification and an unrestricted core run are pending; commits/ROADMAP changes are excluded by this work order.

**Files:**
- Create: `ui/src/features/settings/SettingsPage.tsx`, `SettingsNav.tsx`, `rows.ts`, `filter.ts`, `shortcuts.ts`, `settings.css`
- Create: `ui/src/features/settings/sections/{GeneralSection,AgentsSection,NotificationsSection,GitSection,ShortcutsSection,AboutSection}.tsx`
- Create: `ui/src/features/settings/Field.tsx` (label + control + inline error + description)
- Modify: `ui/src/app/App.tsx` (view `settings` renders `SettingsPage`)
- Modify: `crates/ac-core/src/model.rs` (`Settings.default_branch_prefix`, `SettingsPatch.default_branch_prefix`)
- Modify: `crates/ac-core/src/projects.rs` (new projects take `settings.default_branch_prefix`)
- Modify: `ui/src/i18n/vi.ts`, `en.ts`
- Modify: `docs/architecture/ARCHITECTURE.md` (§4 Settings field `default_branch_prefix`)
- Test: `ui/src/features/settings/filter.test.ts`, `ui/src/features/settings/SettingsPage.test.tsx`, `crates/ac-core/tests/settings_branch_prefix.rs`

**Interfaces:**
- Consumes:
  - `Api.settingsGet/settingsSet`, `Api.appInfo` (M0)
  - `fold(s: string): string` (M7-T02)
  - `useUi` (M0)
  - `Modal`, `t()` (M0)
  - `Settings`, `SettingsPatch` (M0)
- Produces:
  - `type SectionId = "general" | "agents" | "accounts" | "notifications" | "git" | "projects" | "hosts" | "shortcuts" | "about"`
  - `interface SettingRow { id: string; section: SectionId; labelKey: Key; keywords?: string[] }`
  - `export const SETTING_ROWS: SettingRow[]`: one row per field rendered by any section; M9-T02 appends its rows
  - `export function filterSettings(query: string, rows: SettingRow[], tr: (k: Key) => string): SettingRow[]`: an empty query returns all rows; otherwise `fold(tr(labelKey) + " " + keywords.join(" ")).includes(fold(query))`
  - `export const SHORTCUTS: { combo: string; labelKey: Key }[]`: Ctrl K, Ctrl N, Ctrl B, Esc, Enter, Ctrl Enter, A / D, J / K, R / Enter, O
  - `<SettingsPage initialSection?: SectionId />`: left nav, search box (`aria-label` = `t("settings.search")`, Ctrl F focuses it). A query shows only matching rows across all sections, with section headers; "No settings match" when there are none.
  - `<Field label error? description?>{control}</Field>`
  - Reuses `Api.notifyTest()` (created in M7-T05) and `Api.openFolder(path)` (created in M7-T06); this task adds no commands.

Section contents (each control is one `SettingRow`):

| Section | Rows |
|---|---|
| General | Language (Tiếng Việt / English) · Theme (System / Light / Dark) · Keep awake (Auto / On / Off) · Permission timeout (minutes, 1–120, stored as `permission_timeout_secs`) |
| Agents | Default agent (Claude Code / Codex / Blank Terminal) · Default form (Messages / Terminal) · Claude executable (path + Detect, shows the version from `appInfo().claude_version`) · Codex executable (same) |
| Notifications | Needs permission (toggle) · Turn finished (toggle) · "Send test notification" button |
| Git | Default branch prefix (None / Git username / Custom + text, validated non-empty) · Worktree root folder (path + Browse; empty = default `<repo parent>/.worktrees`) |
| Shortcuts | read-only table from `SHORTCUTS` |
| About | App name + version · Data folder (path + "Open folder") |

- [x] **Step 1: Write the failing tests**

```ts
// filter.test.ts
const rows: SettingRow[] = [
  { id: "notify.permission", section: "notifications", labelKey: "settings.notify.permission" },
  { id: "git.prefix", section: "git", labelKey: "settings.git.prefix", keywords: ["branch"] },
];
const viText = (k: string) => ({ "settings.notify.permission": "Thông báo khi cần quyền", "settings.git.prefix": "Tiền tố nhánh" } as any)[k];
it("filter_matches_without_diacritics", () => {
  expect(filterSettings("thong bao", rows, viText).map(r => r.id)).toEqual(["notify.permission"]);
  expect(filterSettings("TIEN TO", rows, viText).map(r => r.id)).toEqual(["git.prefix"]);
  expect(filterSettings("branch", rows, viText).map(r => r.id)).toEqual(["git.prefix"]);
  expect(filterSettings("", rows, viText)).toHaveLength(2);
});
```

```tsx
// SettingsPage.test.tsx
beforeEach(() => setLanguage("en"));
it("changing theme saves immediately", async () => {
  const { api, user } = renderWithApi(<SettingsPage />);
  await user.selectOptions(await screen.findByLabelText("Theme"), "Dark");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ theme: "dark" }] });
});
it("search shows matching rows across sections", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "notif");
  expect(screen.getByText("Send test notification")).toBeInTheDocument();
  expect(screen.queryByLabelText("Theme")).toBeNull();
});
it("custom_prefix_requires_text", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await user.selectOptions(screen.getByLabelText("Default branch prefix"), "Custom");
  await user.click(screen.getByLabelText("Custom prefix")); await user.tab();
  expect(screen.getByText("Enter a prefix or choose another option")).toBeInTheDocument();
  expect(api.calls.some(c => c.name === "settingsSet" && "default_branch_prefix" in (c.args[0] as object))).toBe(false);
});
it("test notification button calls notifyTest", async () => { /* section notifications → click → api.calls has notifyTest */ });
it("shortcuts section lists every shortcut", () => { /* rows count === SHORTCUTS.length */ });
it("no placeholder rows", () => { /* every SETTING_ROWS id is rendered by some section: render each section, collect data-row ids, compare sets */ });
```

```rust
// tests/settings_branch_prefix.rs
#[test] fn new_project_uses_default_branch_prefix() {
    core.settings.set(SettingsPatch { default_branch_prefix: Some(BranchPrefix::Custom("tv".into())), ..Default::default() }).unwrap();
    let p = add_test_repo_project(&core);
    assert_eq!(p.config.branch_prefix, BranchPrefix::Custom("tv".into()));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `npm --prefix ui test -- src/features/settings`, `cargo test -p ac-core --all-features --test settings_branch_prefix`
Expected: FAIL: `Cannot find module './filter'`; `no field 'default_branch_prefix'`.

- [x] **Step 3: Implement** the components, registry, filter, the two commands, the settings field and the project default.
  - Nav items carry `aria-current="page"`.
  - Every field has a visible `<label>`.

- [x] **Step 4: Run the tests to verify they pass** (same commands). Expected: PASS.

- [ ] **Step 5: Full check**: `npm run check` (green). Manual: `npm --prefix ui run dev`, then Settings → switch the language → labels change; type "giao dien" → Theme appears.

- [ ] **Step 6: Commit**

```bash
git add ui/src crates/ac-core src-tauri docs/architecture/ARCHITECTURE.md
git commit -m "feat(M9-T01): settings page with search, general/agents/notifications/git/shortcuts/about"
```

---

### Task M9-T02: Settings — Accounts / Projects / Hosts

**Files:**
- Create: `ui/src/features/settings/sections/{AccountsSection,ProjectsSection,HostsSection}.tsx`
- Modify: `ui/src/features/settings/rows.ts` (append rows), `ui/src/i18n/vi.ts`, `en.ts`
- Test: `ui/src/features/settings/AccountsSection.test.tsx`, `ProjectsSection.test.tsx`, `HostsSection.test.tsx`

**Interfaces:**
- Consumes:
  - `Api.accountsList/accountAdd/accountRemove/accountSetDefault` (M4-T02)
  - `Api.projectsList/projectUpdate` (M1)
  - `Api.hostsList/hostsDetect` (M1-T06)
  - `Api.pickFolder` (M0)
  - `useProjects` (M1)
  - `appInfo().default_ledger_template` (M8-T01).
  - `Field`, `SETTING_ROWS` (M9-T01)
  - `Menu`/two-step confirm (M0-T08)
- Produces: three section components and these behaviours:
  - **Accounts**: a list grouped by provider (label, folder or "Default sign-in", a "Default" badge, Set default, Remove with a two-step confirm). "Add account" form: Provider select, Label (required), Config folder (Browse; optional = default sign-in). Errors from `accountAdd` show inline.
  - **Projects**: a tab per project from `useProjects` (removed projects are already gone from that list; hidden projects are listed with "(hidden)"). Fields:
    - Name
    - Colour (6 swatches)
    - Branch prefix (None / Git username / Custom)
    - Ticket pattern (placeholder `TICKET-\d+`; saving goes through `projectUpdate`, and the backend message, e.g. `Invalid ticket pattern: …`, shows inline)
    - Ledger: enabled toggle → path (placeholder `docs/LEDGER.md`) + template textarea + "Reset to default template"
  - **Hosts**: rows with icon, name and kind. The local host shows "Enabled". WSL rows are greyed with `t("settings.hosts.unsupported")` ("Detected — not supported yet"). A "Detect" button calls `hostsDetect`.

- [x] **Step 1: Write the failing tests**

```tsx
// ProjectsSection.test.tsx
beforeEach(() => setLanguage("en"));
it("removed_project_not_in_settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="projects" />);
  expect(await screen.findByRole("tab", { name: "Project B" })).toBeInTheDocument();
  await act(() => api.projectRemove("b"));      // FakeApi emits projects-changed
  expect(screen.queryByRole("tab", { name: "Project B" })).toBeNull();
});
it("shows_backend_error_inline", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="projects" />);
  api.failNext("projectUpdate", "Invalid ticket pattern: unclosed group");
  const box = await screen.findByLabelText("Ticket pattern");
  await user.clear(box); await user.type(box, "TICKET-(\\d+{Enter}");
  expect(screen.getByText("Invalid ticket pattern: unclosed group")).toBeInTheDocument();
});
it("enabling ledger saves path and default template", async () => { /* toggle → path typed → blur → projectUpdate called with config.ledger { path: "docs/LEDGER.md", template: <default> } */ });
```

```tsx
// AccountsSection.test.tsx
beforeEach(() => setLanguage("en"));
it("adds a codex account with a picked folder", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  api.nextFolder = "C:\\Users\\me\\.codex-work";
  await user.click(screen.getByRole("button", { name: "Add account" }));
  await user.selectOptions(screen.getByLabelText("Provider"), "Codex");
  await user.type(screen.getByLabelText("Label"), "Work");
  await user.click(screen.getByRole("button", { name: "Browse" }));
  await user.click(screen.getByRole("button", { name: "Save account" }));
  expect(api.calls).toContainEqual({ name: "accountAdd", args: ["codex", "Work", "C:\\Users\\me\\.codex-work"] });
});
it("remove needs two clicks", async () => { /* first click shows confirm label, accountRemove not called; second click calls it */ });
```

```tsx
// HostsSection.test.tsx
beforeEach(() => setLanguage("en"));
it("wsl hosts are listed as not supported", async () => { /* seed with a disabled WSL host "Ubuntu" → text "Detected — not supported yet" next to it */ });
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `npm --prefix ui test -- src/features/settings/AccountsSection.test.tsx src/features/settings/ProjectsSection.test.tsx src/features/settings/HostsSection.test.tsx`
Expected: FAIL: `Unable to find role "tab"` / missing modules.

- [x] **Step 3: Implement** the sections. FakeApi already has `failNext(name, message)` (M2-T05) and `nextFolder` (M0-T05); do not add new helpers. They are test-only helpers.

- [x] **Step 4: Run the tests to verify they pass** (same command). Expected: PASS.

- [ ] **Step 5: Full check**: `npm run check` (green).

- [ ] **Step 6: Commit**

```bash
git add ui/src
git commit -m "feat(M9-T02): settings sections for accounts, projects (incl. ledger) and hosts"
```

---

### Task M9-T03: Window state, file logs, health check

> NOTE (17/11): Health core, logging, window state, health IPC/About rows and sidebar dot done. The logs-folder button is wired to `Api.openFolder`; native opening is blocked below.
> NOTE (17/11): done: open_folder from M7-T06 is wired.
> DEVIATION (17/11): Added `logs_dir() -> String` / `Api.logsDir()` so the shell supplies the path from `logging::logs_dir` rather than joining paths in the UI (ARCHITECTURE §8.6). Logging tests use an isolated standard-library temp directory because this package has no `tempfile` dev dependency; no dependency manifests were changed.
> NOTE (17/11): RED: logging failed to compile with missing `logs_dir` / `init_logging`; About/SettingsDot had 7 failing UI tests before implementation. GREEN: logging 2/2, full UI 321/321, typecheck and workspace all-targets/all-features offline clippy pass. Full offline core run has only the 3 known git-clone sandbox failures (Win32 error 5); recovery 9/9 passes. Manual desktop/log-folder/window-restore checks and commits are excluded by this work order. Step 3 remains open for the M7 native-folder dependency above.
> NOTE (17/11): Health tests inject tool paths / a temporary fake executable; no real Claude/Codex CLI is started. Version probes use `proc::cmd`, concurrently drain stdout, and kill/reap a timed-out child (5 s production limit). Health bindings are generated by ts-rs.

- [x] Core step 1: write health unit tests for configured paths/issues and version-probe success, missing program, failure, empty output, timeout.
- [x] Core step 2: observe missing health types/functions compilation failures before implementation.
- [x] Core step 3: implement `HealthReport`, `HealthIssue`, `detect`, `detect_system` in `health.rs`; expose the module.
- [x] Core step 4: run `cargo test -p ac-core --all-features --offline --lib health` (4 passed, including 2 binding exports).

**Files:**
- Create: `crates/ac-core/src/health.rs`; Modify: `crates/ac-core/src/lib.rs` (`pub mod health;`)
- Create: `src-tauri/src/logging.rs`; Modify: `src-tauri/src/main.rs` (init logging first; register `tauri-plugin-window-state`; `health_check` command)
- Modify: `src-tauri/Cargo.toml` (`tracing-appender`, `tauri-plugin-window-state`), `docs/architecture/ARCHITECTURE.md` §1 (`tracing-appender`) and §6.1 (`health_check`)
- Modify: `src-tauri/src/commands/app.rs` (`app_info` versions come from `health::detect_system`)
- Modify: `ui/src/ipc/api.ts`, `tauri.ts`, `fake.ts` (`healthCheck`); `ui/src/features/settings/sections/AboutSection.tsx` (health rows + "Open logs folder"); the sidebar Settings item from M0-T07 (`ui/src/features/sidebar/Sidebar.tsx`), which shows a dot when there are issues
- Test: `crates/ac-core/src/health.rs` (unit), `src-tauri/src/logging.rs` (unit), `ui/src/features/settings/AboutSection.test.tsx`, `ui/src/features/sidebar/SettingsDot.test.tsx`

**Interfaces:**
- Consumes: `Settings.claude_path`, `codex_path` (M0); `AppInfo.data_dir` (M0); `Api.openFolder` (M7-T06)
- Produces:
  - `pub struct HealthReport { pub git: Option<String>, pub claude: Option<String>, pub codex: Option<String>, pub webview: Option<String> }` (serde, TS)
  - `pub enum HealthIssue { GitMissing, NoAgentCli }` (TS)
  - `impl HealthReport { pub fn issues(&self) -> Vec<HealthIssue> }`: `git == None` → `GitMissing`; `claude == None && codex == None` → `NoAgentCli`
  - `pub fn detect(version_of: impl Fn(&str) -> Option<String>, claude_path: Option<&str>, codex_path: Option<&str>) -> HealthReport`: calls `version_of("git")`, `version_of(claude_path.unwrap_or("claude"))`, `version_of(codex_path.unwrap_or("codex"))`; `webview` stays `None` (the shell fills it)
  - `pub fn detect_system(claude_path: Option<&str>, codex_path: Option<&str>) -> HealthReport`: `version_of` runs `<exe> --version` with `CREATE_NO_WINDOW` and a 5 s timeout, then takes the first line of stdout, trimmed
  - command `health_check() -> HealthReport` (fills `webview` from `tauri::webview_version()`); Api `healthCheck()`
  - `pub fn init_logging(data_dir: &Path) -> tracing_appender::non_blocking::WorkerGuard`: writes to `<data_dir>/logs/agent-console.log.YYYY-MM-DD`, rotates daily and keeps 7 files; level `info` (overridable with `AC_LOG=debug`)
  - `pub fn logs_dir(data_dir: &Path) -> PathBuf`

- [x] **Step 1: Write the failing tests**

```rust
// health.rs
#[test] fn detect_uses_configured_paths_and_reports_issues() {
    let seen = std::cell::RefCell::new(vec![]);
    let r = detect(|exe| { seen.borrow_mut().push(exe.to_string()); if exe == "git" { Some("git version 2.54.0".into()) } else { None } },
                   Some("D:\\tools\\claude.exe"), None);
    assert_eq!(*seen.borrow(), vec!["git", "D:\\tools\\claude.exe", "codex"]);
    assert_eq!(r.issues(), vec![HealthIssue::NoAgentCli]);
    let ok = HealthReport { git: Some("g".into()), claude: None, codex: Some("c".into()), webview: None };
    assert!(ok.issues().is_empty());
}
// logging.rs
#[test] fn logs_go_to_data_dir_logs() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(logs_dir(d.path()), d.path().join("logs"));
}
```

```tsx
// AboutSection.test.tsx
it("shows tool versions and a missing-tool warning", async () => {
  const api = new FakeApi(defaultSeed()); api.health = { git: "git version 2.54.0", claude: null, codex: null, webview: "157.0" };
  renderWithApi(<SettingsPage initialSection="about" />, api);
  expect(await screen.findByText("git version 2.54.0")).toBeInTheDocument();
  expect(screen.getByText("No agent CLI found: install Claude Code or Codex")).toBeInTheDocument();
});
// SettingsDot.test.tsx
it("settings item shows a dot when health has issues", async () => { /* api.health with git null → sidebar Settings button has accessible description "1 health issue" */ });
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features health`, `cargo test -p agent-console --all-features logging`, `npm --prefix ui test -- src/features/settings/AboutSection.test.tsx src/features/sidebar/SettingsDot.test.tsx`
Expected: FAIL: `cannot find function 'detect'`; `cannot find function 'logs_dir'`; missing UI text.

- [ ] **Step 3: Implement.**
  - `main.rs`: `let _guard = logging::init_logging(&data_dir);` before `Core::open`. Register `tauri_plugin_window_state::Builder::default().build()`, which saves size, position and maximized state on close and restores them on start (S-SH-3).
  - About adds rows Git / Claude Code / Codex / WebView2 (version or a red "Not found"), plus "Open logs folder" (`openFolder(logsDir)`).

- [x] **Step 4: Run the tests to verify they pass** (same commands). Expected: PASS.

- [ ] **Step 5: Full check + manual**:
  - `npm run check` is green.
  - `npm run tauri dev`: move and resize the window, quit, start again → the same size and position.
  - `<data_dir>/logs/` contains today's file.

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core src-tauri ui/src docs/architecture/ARCHITECTURE.md
git commit -m "feat(M9-T03): window state, daily file logs, tool health check with sidebar dot"
```

---

### Task M9-T04: Clean exit + recovery after restart

> NOTE (17/11): done
> NOTE (M4 real run, 17/11): `main.rs` has no exit hook yet (nothing calls `Core::shutdown`). In the one real run (M4-T10's note) closing the window with the title-bar button still ended the app's `claude` child, checked by PID, so no orphan was seen; a `claude` that is in the middle of a tool when the app dies was not tried.
> DEVIATION (17/11): The worker's allowed-file list excludes `src/testing.rs`, so the recording `FakeRuntime` is local to `tests/recovery.rs`. No real-CLI live test is added/run under the worker's explicit prohibition on spawning real Claude/Codex; shutdown is verified with the existing fake-agent executable and real cmd PTYs instead.
> NOTE (17/11): `recovery` passes 9 tests: recovery table/open path, transactional rollback, idempotent shutdown, stop-error continuation, poisoned power lock/release, fake chat process shutdown without a wire permission answer, terminal plus `:shell` PTY shutdown, and clean chat shutdown followed by restart into Sleeping. The latter first failed with `state after shutdown: Error`; deliberate Core shutdown now avoids the chat crash-state transition while preserving the exit transcript. Shell hooks now call the existing idempotent `Core::shutdown` on main-window CloseRequested, ExitRequested and Exit; no Once guard or core changes are needed. Desktop/manual real-agent verification is excluded by this work order.

- [x] Core step 1: write `recovery.rs` regression tests.
- [x] Core step 2: observe missing recovery/shutdown/open-with-runtime compilation failures before implementation.
- [x] Core step 3: implement transactional recovery on open, shared `open_with_runtime`, shutdown of running sessions and all chat handles, PTY kill-all logging/poison tolerance, keep-awake release.
- [x] Core step 4: run `cargo test -p ac-core --all-features --offline --test recovery` (9 passed).

**Files:**
- Modify: `crates/ac-core/src/sessions/mod.rs` (`recover_after_restart`)
- Modify: `crates/ac-core/src/lib.rs` (`Core::open` calls recovery; `Core::shutdown`; `#[cfg(any(test, feature = "testing"))] pub fn open_with_runtime(data_dir: &Path, sink: Arc<dyn EventSink>, runtime: Arc<dyn SessionRuntime>) -> Result<Core>`, which `Core::open` and the tests' `core_with_runtime` share)
- Modify: `crates/ac-core/src/pty.rs` (`PtyManager::kill_all(&self)`: kills every PTY, including chat sessions' `id:shell` tabs)
- Modify: `src-tauri/src/main.rs` (`RunEvent::ExitRequested` / `RunEvent::Exit` → `core.shutdown()`; also on the main window's `CloseRequested`)
- Test: `crates/ac-core/tests/recovery.rs`

**Interfaces:**
- Consumes:
  - `SessionService`, `SessionRuntime { start, stop, is_running }` (M2-T04)
  - `RuntimeRouter` (`crates/ac-core/src/sessions/router.rs`, M3-T02; chat runtime wired in M4-T05)
  - `RecordingSink` (M0)
- Produces:
  - `SessionService::recover_after_restart(&self) -> Result<Vec<Session>>`: for every session, apply the table below in one DB transaction; emit `SessionChanged` for each changed session; return the changed sessions.

    | Mode | State before | State after |
    |---|---|---|
    | Chat | Working, NeedsPermission, Starting | Sleeping |
    | Terminal | Working, NeedsPermission, Starting, WaitingInput | Exited |
    | Any | Error, Done, Sleeping, Exited | unchanged |
    | Chat | WaitingInput | unchanged (it is resumed on the next send) |

  - `Core::shutdown(&self)`: calls `runtime.stop(id)` for every session where `runtime.is_running(id)`, then `pty.kill_all()`, then `power.lock().release()` (M7-T04). It logs and keeps going on error, never panics, and is idempotent.
  - Pending permission requests at shutdown are not answered; the process is killed (the agent CLI treats that as an interrupted turn).

- [x] **Step 1: Write the failing tests**

```rust
// tests/recovery.rs
#[test] fn recover_marks_running_chat_sessions_sleeping() {
    // insert sessions: chat Working, chat NeedsPermission, chat WaitingInput, terminal Working, chat Done
    let changed = core.sessions.recover_after_restart().unwrap();
    assert_eq!(state(&core, chat_working), SessionState::Sleeping);
    assert_eq!(state(&core, chat_perm), SessionState::Sleeping);
    assert_eq!(state(&core, chat_waiting), SessionState::WaitingInput);
    assert_eq!(state(&core, term_working), SessionState::Exited);
    assert_eq!(state(&core, chat_done), SessionState::Done);
    assert_eq!(changed.len(), 3);
    assert_eq!(sink.events().iter().filter(|e| matches!(e, CoreEvent::SessionChanged(_))).count(), 3);
}
#[test] fn shutdown_stops_every_running_session() {
    let rt = FakeRuntime::running(&["s1", "s2"]);      // records stop() calls; is_running true for s1, s2
    let core = core_with_runtime(rt.clone());
    core.shutdown(); core.shutdown();                   // idempotent
    assert_eq!(rt.stopped(), vec!["s1", "s2"]);
}
#[test] fn shutdown_continues_after_a_stop_error() {
    let rt = FakeRuntime::running(&["s1", "s2"]).failing_on("s1");
    core_with_runtime(rt.clone()).shutdown();
    assert!(rt.stopped().contains(&"s2".to_string()));
}
#[test] #[ignore] fn live_exit_leaves_no_agent_processes() { /* AC_LIVE=1: start a claude chat session, shutdown, then tasklist shows no child claude.exe of this pid */ }
```

`FakeRuntime` lives in `crates/ac-core/src/testing.rs` (append it there): `FakeRuntime::running(ids) -> Arc<FakeRuntime>`, `failing_on(id) -> Arc<FakeRuntime>`, `stopped() -> Vec<String>`; it implements `SessionRuntime`.

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features --test recovery`
Expected: FAIL: `no method named 'recover_after_restart'` / `no method named 'shutdown'`.

- [x] **Step 3: Implement** as specified. In `main.rs`, `.build(...)` then `.run(|app, ev| if matches!(ev, RunEvent::ExitRequested { .. } | RunEvent::Exit) { app.state::<AppState>().core.shutdown(); })`.

- [x] **Step 4: Run the tests to verify they pass** (same command). Expected: PASS (3; the live test is ignored).

- [ ] **Step 5: Full check + manual**:
  - `npm run check` is green.
  - `npm run tauri dev`: start a Claude chat session, send a long task, close the window; Task Manager shows no `claude.exe` left.
  - Reopen: the session shows Sleeping; sending a message resumes it.

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core src-tauri
git commit -m "feat(M9-T04): stop all runtimes on exit and recover session states after restart"
```

---

### Task M9-T05: NSIS installer, icons, build procedure

> NOTE (M9-T05, 17/11): Step 5 done on `m9/polish` at `032bc8d` (split view and M9-T06 included): `npm run tauri build` exit 0, `Agent Console_0.1.0_x64-setup.exe` 4.16 MiB (4,365,181 bytes). Installed per user with `/S` into `%LOCALAPPDATA%Agent Console` (`agent-console.exe` 17.2 MB, `uninstall.exe`, a Start menu entry and a Desktop shortcut). Smoke test on the INSTALLED app, throwaway repo under `%TEMP%`, driven through WebView2's debugging port (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`) and real pointer and key events:
> 1. Start menu entry opens the app: pass (window titled "Agent Console", Edg/157).
> 2. Add a project with Browse: pass. The native "Select Folder" dialog opened; a path typed into its Folder box and OK added `demo-repo` at once (single repo).
> 3. Ctrl N, empty name, Create: pass. Session `nautilus`, branch `smoke/nautilus` (git user.name prefix), worktree `.worktrees/demo-repo/nautilus`, mode chat, Claude, state Starting.
> 4. Message to Claude: pass, ONE turn on haiku (`ANTHROPIC_MODEL=haiku` in the app's environment): "Use the Write tool to create smoke.txt containing hi. Then reply with just: done". Reply "done"; the first message renamed the branch to `smoke/use-the-write-tool` with the notice (S-CW-9). (Superseded 17/11/2026, user decision "Không tự đổi tên nhánh": the first message now renames only the title; the branch stays `smoke/nautilus` and no notice is written. `docs/RELEASE.md` step 4 says so.)
> 5. Permission prompt: pass. The card "Claude Code cần quyền chạy Write" showed the file path; a real click on Allow resolved it ("Bạn đã cho phép · Write"), the turn finished, state Waiting for you.
> 6. Changes tab: pass. `smoke.txt` under "Chưa theo dõi", the same as `git status --short` (`?? smoke.txt`), content `hi`.
> 7. Quit, reopen: pass, with a correction to the checklist. After the close button the process exited and its `claude.exe` child was gone. A session created and left in Starting came back Sleeping; the session that had finished its turn came back Waiting for you, because M9-T04's table leaves WaitingInput alone (`recover_marks_running_chat_sessions_sleeping` asserts it). RELEASE.md step 7 now says so. S-SH-3: the window moved to 140,90 and 1100x720, quit, reopened: the same rectangle, in all 5 later starts that had it saved (exe, Start menu, Explorer). Two earlier starts (the very first one and one reopen) came up maximized; not reproduced, cause unknown. A start with no saved state is a normal 1296x809 window.
> 8. Uninstall: pass. The registry's `UninstallString` (what Settings > Apps runs) with `/S`: exit 0; the install folder, Start menu entry, Desktop shortcut and Uninstall key are gone. Data (`%APPDATA%com.agentconsole.app`, `%LOCALAPPDATA%com.agentconsole.app`), the throwaway repo with its worktree and the toast history were deleted by hand afterwards; none of them existed before the test.
> NOTE (M9-T05, 17/11): Also checked in the installed app: `scrollIntoView()` returns a Promise in its WebView2 (so the palette crash fixed in M9-T06 was real there); Ctrl K, arrows, typing and Esc leave the window intact; VI/EN switches `<html lang>`; Settings > Notifications > "Gửi thông báo thử" shows "Đã gửi thông báo thử" and Windows delivered the toast under `com.agentconsole.app`.
> NOTE (M9-T05, 17/11): For whoever repeats the smoke test: the folder dialog opens in the last folder used, and pressing OK at once adds that folder; type the path instead. Do not drive it with UI Automation's first Edit control: that is the dialog's inline rename box (Windows rejected the name, nothing was renamed); Win32 messages to the Folder box (control id 1152) and OK (id 1) work.

> NOTE (17/11): Node 26 rejects `node --test scripts/` (a directory is not a test file); the command is `node --test "scripts/*.test.mjs"`. Steps 1–4 done (Codex); Step 5 is run by the CEO.

**Files:**
- Create: `assets/app-icon.svg` (source for icons)
- Generated: `src-tauri/icons/*` (by `npm run tauri icon assets/app-icon.svg`)
- Modify: `src-tauri/tauri.conf.json` (`productName`, `version`, `bundle`)
- Modify: `package.json` (version `0.1.0`; `check` runs `node scripts/check-version.mjs` first)
- Create: `scripts/check-version.mjs`, `docs/RELEASE.md`
- Test: `scripts/check-version.test.mjs` (run with `node --test "scripts/*.test.mjs"`)

**Interfaces:**
- Consumes: the M0 Tauri config and root scripts
- Produces:
  - `assets/app-icon.svg` (exact copy; the mockup's logo glyph on the brand blue):
    ```svg
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect width="1024" height="1024" rx="224" fill="#1f5eff"/><g fill="none" stroke="#fff" stroke-width="64" stroke-linejoin="round" transform="translate(192 192) scale(26.67)"><path d="m12 2 10 5-10 5L2 7Z"/><path d="m2 17 10 5 10-5"/><path d="m2 12 10 5 10-5"/></g></svg>
    ```
  - `tauri.conf.json`: `"productName": "Agent Console"`, `"version": "0.1.0"`, `"bundle": { "active": true, "targets": ["nsis"], "icon": [the generated paths], "windows": { "nsis": { "installMode": "currentUser" } } }`; `build.beforeBuildCommand = "npm --prefix ui run build"`
  - `scripts/check-version.mjs`: exports `readVersions(root): { pkg, cargo, tauri }` and exits 1 with `Version mismatch: package.json 0.1.0, src-tauri/Cargo.toml 0.1.1, tauri.conf.json 0.1.0` when they differ
  - `docs/RELEASE.md`: build command, artefact path `target/release/bundle/nsis/Agent Console_0.1.0_x64-setup.exe`, and the manual smoke checklist below

- [x] **Step 1: Write the failing test**

```js
// scripts/check-version.test.mjs
import { test } from "node:test"; import assert from "node:assert/strict";
import { readVersions, mismatchMessage } from "./check-version.mjs";
test("reads the three versions", () => {
  const v = readVersions(process.cwd());
  assert.deepEqual(Object.keys(v).sort(), ["cargo", "pkg", "tauri"]);
});
test("mismatch message lists all three", () => {
  assert.equal(mismatchMessage({ pkg: "0.1.0", cargo: "0.1.1", tauri: "0.1.0" }),
    "Version mismatch: package.json 0.1.0, src-tauri/Cargo.toml 0.1.1, tauri.conf.json 0.1.0");
  assert.equal(mismatchMessage({ pkg: "0.1.0", cargo: "0.1.0", tauri: "0.1.0" }), null);
});
```

- [x] **Step 2: Run the test to verify it fails**

Run: `node --test "scripts/*.test.mjs"`
Expected: FAIL: `Cannot find module './check-version.mjs'`.

- [x] **Step 3: Implement** the script (parses `version = "…"` from the `[package]` section of `src-tauri/Cargo.toml` with a regex; JSON for the other two), set all versions to `0.1.0`, add the SVG, run `npm run tauri icon assets/app-icon.svg`, update `tauri.conf.json`, and write `docs/RELEASE.md`.

- [x] **Step 4: Run the tests to verify they pass**

Run: `node --test "scripts/*.test.mjs"` → PASS; `npm run check` → green (starts with the version check).

- [x] **Step 5: Build the installer**

Run: `npm run tauri build`
Expected: exit 0 and the file `target/release/bundle/nsis/Agent Console_0.1.0_x64-setup.exe` exists.

Manual smoke test (also listed in `docs/RELEASE.md`), on the installed app:
1. Install the per-user build; the Start menu entry opens the app.
2. Add a project with Browse.
3. Ctrl N, then create with an empty name → a creature-named session opens.
4. Send a message to Claude → a reply arrives.
5. A permission prompt → Allow works.
6. Ctrl Shift G opens the Details pane on its Changes tab, which lists the agent's file; clicking it opens the diff in the main area, and ← Back returns to the chat. Its Files tab shows the session's folder without what `.gitignore` hides; clicking a file opens it read-only in the main area (a binary or over-1-MB file says so), and ← Back returns to the chat.
7. Quit with a session that is mid-turn or just created → reopen → that session is Sleeping (the window is back where you left it). A session that had finished its turn comes back as it was, waiting for you.
8. Uninstall from Settings › Apps.

- [x] **Step 6: Commit**

```bash
git add assets src-tauri/icons src-tauri/tauri.conf.json package.json scripts docs/RELEASE.md
git commit -m "feat(M9-T05): NSIS per-user installer, app icons, version check and release procedure"
```

---

### Task M9-T06: Accessibility + polish pass + SPEC traceability

> NOTE (M9-T06, 17/11): Done on `m9/polish`. DEVIATION: `npm run check` starts with `node scripts/check-version.mjs`, `node --test "scripts/*.test.mjs"` and `node scripts/traceability.mjs --check`; the plan names only the last. The script tests take under a second and keep both scripts honest.
> NOTE (M9-T06, 17/11): Audit result: 68 requirements, 67 covered by tests and 1 accepted gap (S-SH-3, window restore: looked at in the M9-T05 smoke test). 227 existing tests got a `// S-XX-n` comment above them (no behaviour change); new tests: `ui/src/spec.test.tsx` (S-GL-3, S-GL-5, S-GL-6, S-SH-1, S-SH-2, S-SV-1, S-SV-3: sources, stylesheets, measurements), the split view in `a11y.test.tsx`, S-AP-1, S-CW-1, S-PA-3, S-SE-1 (Agents section, test notification), S-NT-1 (toggles), S-GL-1 (language in General). The new guards were mutation-checked: each break in the sources turns exactly its test red. `docs/product/TRACEABILITY.md` holds the table, the accepted gap, "Checked by hand" and "Visual deltas".
> NOTE (M9-T06, 17/11): Defects found and fixed. (1) `<html lang>` stayed `vi` when the interface switched to English (S-GL-1): an effect in `App.tsx` now follows the language. (2) The palette's scroll effect returned the Promise that Chromium 157 gives back from `scrollIntoView()`; React took it for a clean-up function and threw "destroy is not a function", so the first arrow key, keystroke or Esc in the palette blanked the whole window. Only a real Chromium shows it (jsdom has no `scrollIntoView`); the test stubs `scrollIntoView` to return a Promise and was RED with that TypeError. (3) Settings > Notifications > "Send test notification" did nothing (S-SE-1): `Api.notifyTest` has existed since M7-T05 and a test locked the unwired button in; it now calls it and says "Test notification sent" or shows the refusal.
> NOTE (M9-T06, 17/11): GAP S-GL-1, not changed (a product decision): the SPEC says developer terms stay English (commit, push, merge, branch, worktree, test, build), but 17 lines of `ui/src/i18n/vi.ts` say "nhánh" for branch (`create.branchFrom`, `create.tabBranch`, `create.branchName`, `details.branch`, `details.base`, `session.copyBranch`, `session.deleteBranch`, `settings.git.prefix`, `settings.projects.prefix`, `palette.placeholder`, ...), as `docs/design/mockup.html` and `DESIGN.md` do. Changing it is about 17 copy lines plus the tests that quote them.
> NOTE (M9-T06, 17/11): GAP S-GL-3, not changed (packaging): the UI has its one constant (`APP_NAME`, guarded by `spec.test.tsx`), but the product name is also written in `src-tauri/tauri.conf.json` (`productName` and the window `title`), `ui/index.html` (`<title>`), `src-tauri/src/notify.rs` (`APP_NAME`, the toast title) and the `expect` message in `src-tauri/src/main.rs`. Renaming the product means editing those five places.
> NOTE (M9-T06, 17/11): Not a SPEC item, for the CEO: the window has no React error boundary, so any error thrown while rendering or cleaning up an effect blanks it (the palette bug did). One `ErrorBoundary` around `<App />` that shows the startup-failure panel would turn a blank window into a message.
> NOTE (M9-T06, 17/11): Real-engine checks (headless Edge 157 on the dev server, scripts not committed): a console sweep of every screen, tab, dialog and menu shows no error after the palette fix; Tab through six screens leaves a visible focus indicator on every stop (the Create dialog's "Branch from" select shows it on its chip through `:focus-within`).

**Files:**
- Create: `scripts/traceability.mjs`, `scripts/traceability.test.mjs`
- Create: `docs/product/TRACEABILITY.md` (generated by the script, then checked in)
- Create: `ui/src/a11y.test.tsx`
- Modify: `ui/src/styles/base.css` (only if a test below fails: focus ring, reduced motion)
- Modify: test names or `describe` titles across `ui/src` and `crates/` **only** to add the `S-…` id they cover (no behaviour change)
- Modify: `package.json` (`check` also runs `node scripts/traceability.mjs --check`)

**Interfaces:**
- Consumes: every test written in M0–M8; `docs/product/SPEC.md`
- Produces:
  - Convention: a test covers a requirement when its name, `describe` title, or a comment on the line above it contains the id, e.g. `describe("S-CH-7 permission card", …)` or `// S-CH-7` above `#[test]`.
  - `scripts/traceability.mjs`:
    - `collectSpecIds(specMd: string): string[]` (all `**S-XX-n**` ids in order);
    - `collectCoverage(files: {path: string; text: string}[]): Map<string, string[]>` (id → `path::test name`);
    - `renderTable(ids, coverage): string` (Markdown table `| Requirement | Tests |`, with `**MISSING**` for gaps);
    - CLI: without flags it writes `docs/product/TRACEABILITY.md`; `--check` exits 1 listing the missing ids, unless an id is listed in the file's "Accepted gaps" section with a reason.
  - `ui/src/a11y.test.tsx`: renders `<App />` on `FakeApi` with the default seed in each view (chat, grid, settings) and with the create dialog, the palette, and a context menu open.

- [x] **Step 1: Write the failing tests**

```js
// scripts/traceability.test.mjs
test("collects ids and coverage", () => {
  const ids = collectSpecIds("- **S-GL-1** Lang\n- **S-CH-7** Perm\n");
  assert.deepEqual(ids, ["S-GL-1", "S-CH-7"]);
  const cov = collectCoverage([{ path: "a.test.tsx", text: 'describe("S-CH-7 permission card", () => { it("x", () => {}) })' },
                               { path: "b.rs", text: "// S-GL-1\n#[test] fn lang_default_vi() {}" }]);
  assert.deepEqual(cov.get("S-CH-7"), ["a.test.tsx::S-CH-7 permission card"]);
  assert.deepEqual(cov.get("S-GL-1"), ["b.rs::lang_default_vi"]);
  assert.match(renderTable(["S-GL-1", "S-XX-9"], cov), /\| S-XX-9 \| \*\*MISSING\*\* \|/);
});
```

```tsx
// a11y.test.tsx
describe.each(["chat", "grid", "settings"] as const)("view %s", (view) => {
  it("every_button_has_accessible_name", async () => {
    renderWithApi(<App />); act(() => useUi.setState({ view }));
    for (const b of await screen.findAllByRole("button")) expect(accessibleName(b)).not.toBe("");
  });
  it("no_positive_tabindex", () => {
    renderWithApi(<App />); act(() => useUi.setState({ view }));
    expect(document.querySelectorAll("[tabindex]:not([tabindex='0']):not([tabindex='-1'])")).toHaveLength(0);
  });
});
it("every form control has a label", () => { /* settings view: every input/select/textarea has an accessible name */ });
it("reduced motion disables the working spinner animation", async () => {
  const css = (await import("./styles/base.css?raw")).default;
  expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)[\s\S]*animation:\s*none/);
});
it("focus ring is visible", async () => {
  const css = (await import("./styles/base.css?raw")).default;
  expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*2px/);
});
```

`accessibleName` comes from `dom-accessibility-api`, which `@testing-library/dom` already depends on. Import `computeAccessibleName`; it is not a new dependency.

- [x] **Step 2: Run the tests to verify they fail**

Run: `node --test "scripts/*.test.mjs"`, `npm --prefix ui test -- src/a11y.test.tsx`
Expected: FAIL: `Cannot find module './traceability.mjs'`. The a11y tests may already pass. If they do, step 1 still stands as a regression guard. Record which ones failed before the fixes.

- [x] **Step 3: Implement the script, then do the audit:**
  1. Run `node scripts/traceability.mjs` and open the generated table.
  2. For each `**MISSING**` id, either:
     - (a) find the existing test that covers it and add the id to its name or `describe`; or
     - (b) write the missing test in the owning feature's folder. It must fail first if the behaviour is missing; fix the code, then it passes; or
     - (c) add it under "Accepted gaps" with a one-line reason. Allowed only for manual-only items: S-SH-3 window restore, S-NT-1 OS toast, S-ST-2 keep-awake OS effect, packaging.
  3. Fix every a11y failure in the component that caused it (missing `aria-label`, missing `<label>`, positive tabindex).
  4. Run the mockup comparison: open `docs/design/mockup.html` and the dev app side by side (light and dark). List the visual deviations in `docs/product/TRACEABILITY.md` under "Visual deltas", and fix the ones that are wrong token values.

- [x] **Step 4: Run the tests to verify they pass**

Run: `node scripts/traceability.mjs --check` → exit 0; `npm --prefix ui test -- src/a11y.test.tsx` → PASS.

- [x] **Step 5: Full check**

Run: `npm run check` (now includes the traceability check). Expected: green.

- [x] **Step 6: Commit**

```bash
git add scripts docs/product/TRACEABILITY.md ui/src crates package.json
git commit -m "test(M9-T06): a11y checks, SPEC traceability table and gap fixes"
```

Then tick M9 in `docs/plans/ROADMAP.md`. v1 is complete when `npm run check` is green, `TRACEABILITY.md` has no MISSING rows, and the M9-T05 smoke checklist passes on the installed build.
