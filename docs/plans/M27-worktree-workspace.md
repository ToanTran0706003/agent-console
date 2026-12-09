# M27 — A worktree is a workspace, like the reference app

> **Status:** rewritten on 08/12/2026 from the owner's decisions of that day. It replaces "M27 — Sidebar grouped by
> worktree" (approved 03/12/2026). What that plan kept, changed and dropped is listed near the end of this file.
>
> **Release:** 0.3.0 waits for T01–T06c and T08b; the rest after 0.3.0. (The owner decided on the evening of 08/12/2026 to wait
> for the new tabs before releasing. T01b, the shell-exit signal that T02 needs, is inside T01–T06.)
>
> **Mock gate:** only the sidebar card tasks (T13–T17: one card per worktree with agent rows, and the home card) wait
> for the owner's OK of the mock in T09. Terminal tabs, the "+" menu and shared worktrees follow the reference app's
> code directly and do not wait.

**Source:** the owner's decisions of 08/12/2026, after the comparison of Termplex's tabs model and "+" button with the
reference app's code.

## Goal

In the reference app a worktree is a workspace. Its tab strip holds every agent and terminal that runs in that folder,
and "+" adds one more without making a branch. After this plan Termplex works the same way:

1. **Terminal tabs.** Ctrl+T, or "+" → New terminal, opens "Terminal 1", "Terminal 2"… in the open workspace's folder.
   The tabs are still there after a restart; each shell starts fresh in the same folder when its tab is first shown.
2. **"+" is the reference app's new-tab menu.** It is a dropdown with a search over this workspace, a row of create
   buttons, then the agents.
3. **Several agents share one worktree.** "+" → Claude / Codex / Claude (CLI) / Codex (CLI) starts that agent in the
   open worktree, as one more tab, on the same branch.
4. **The sidebar follows.** A card opens its workspace where you left it. The sessions of one worktree are shown
   together, and later each worktree gets one card with a row per agent (behind the mock).
5. **After 0.3.0:** the repo's main checkout becomes a workspace too, terminals can pick their shell, and the old
   sidebar work lands (one card per worktree, the home card, discovered worktrees, palette jump).

## The owner decided (08/12/2026)

1. Several agents and terminals are tabs of **one** worktree. "+" adds Claude, Codex or a terminal in the open
   worktree, with no new branch.
2. The repo's main checkout is a workspace too.
3. The sidebar has one card per worktree, with a row per agent and a rolled-up status. Clicking a row opens that
   agent's tab.
4. Closing an agent's tab keeps today's Sleep, and asks first if the agent is busy.
5. Terminal tabs are kept across a restart. A fresh shell starts in the same folder when the tab is first shown.
6. Ctrl+T opens a new terminal tab in the open workspace. The key can be rebound.
7. On Windows a new terminal can pick its shell: PowerShell, Command Prompt, Git Bash or WSL, only those installed, the
   default first. A default-shell setting chooses the default. The tab's shell is stored from the first migration on
   (a nullable `shell` column in 0030).
8. The "+" menu's search covers this workspace only. Ctrl+K stays the global search.

## What the code is today (read on `main` 1ff6542d, 08/12/2026)

**Workspaces and tabs (M28-T06…T11).**
- A session's workspace key is computed by the core: `wt:<worktree>`, `dir:<project>@<host>` for a folder project, or
  `s:<session>` when the worktree row is gone (`crates/ac-core/src/tabs.rs:15-20`).
- `TabKind` is `Session | File | Diff` (`crates/ac-core/src/model.rs:1290`). `TabRef { id, kind, session_id, target,
  pinned }` (`model.rs:1299`), `TabTarget { session_id, kind, target }` (`model.rs:1312`).
- `tabs::open` (`tabs.rs:148-209`): a session tab has no target and every other kind needs a non-empty one
  (`tabs.rs:154-158`). An existing tab is found again by `(session_id, kind, target)` (`tabs.rs:179-185`); a new one goes
  last (`tabs.rs:196-201`). `tabs::close` deletes the rows and then the workspaces left with no tab (`tabs.rs:234-252`).
- Migration 0029 made `workspace_tabs` with `CHECK (kind IN ('session','file','diff'))`, the rule "a session tab and only
  a session tab has no target", and the unique index `workspace_tabs_once (session_id, kind, ifnull(target,''))`.
  `open_workspaces.active_tab` references `workspace_tabs(id)` `ON DELETE SET NULL`
  (`crates/ac-core/src/db/migrations/0029_workspace_tabs.sql`). Migrations run with foreign keys off
  (`crates/ac-core/src/db/mod.rs:120`). The schema pin expects 27 migrations (`crates/ac-core/tests/core_open.rs:164`).
- The window keeps the workspaces in `useTabs` (`ui/src/state/tabs.ts`); a non-session tab is a `TabItem` of kind file
  or diff (`tabs.ts:22`), and the main area shows a `Viewer` of kind diff or file (`ui/src/state/ui.ts:33`,
  `ui/src/features/chat/ChatView.tsx:110-124`).
- Closing a session tab puts the session to sleep, asking first when it is busy and `confirm_close_running` is on
  (`ui/src/features/tabs/closing.ts:26-44`; default on, `crates/ac-core/src/settings_blocks/general.rs:30`).

**Shells.**
- The only shells are a Blank terminal session, which makes its own worktree, and the hidden `<id>:shell` of a chat
  session (`crates/ac-core/src/sessions/terminal.rs:1270-1275`), which has had no UI since 17/11/2026
  (`ui/src/features/terminal/TerminalView.tsx:117-122`).
- `open_shell` starts that shell with the session's `cwd` and `command_spec(&settings, AgentKind::Blank, …)`
  (`sessions/terminal.rs:3340-3356`). The program comes from the default-shell setting
  (`crates/ac-core/src/sessions/hooks/spawn.rs:237-246`, `resolve_shell` at `:80-112`).
- The default-shell setting already exists: `ShellChoice { Auto, WindowsPowerShell, PowerShell7, Cmd, GitBash,
  Custom(path) }` (`crates/ac-core/src/settings_blocks/terminal.rs:30-41`), `AvailableShells` without WSL (`:43-50`),
  Settings › Terminal › Shell (`ui/src/features/settings/panes/terminal/index.tsx:196-213`).
- A remote session's view only attaches and never spawns (`sessions/terminal.rs:3380-3384`).
- Nothing tells the window that a PTY ended except a session's state. `pty-lost` is about missed output, not an exit
  (`src-tauri/src/commands/pty.rs:99-109`).
- The view is keyed by session: `TerminalStack({ sessionId })` keeps the last `KEEP_TERMINALS = 3`
  (`ui/src/features/terminal/TerminalStack.tsx:9-37`).

**Sessions and worktrees.**
- A repo session always runs `git worktree add` (`crates/ac-core/src/sessions/mod.rs:746-780`); its `cwd` starts as the
  project root (`:706`). `CreateSessionInput` has no worktree field (`model.rs:609-627`).
- Deleting a session removes its worktree folder (`sessions/mod.rs:1583-1620`) and its worktree row
  (`crates/ac-core/src/db/sessions.rs:287-289`). `insert` writes a worktree row whenever the session has one
  (`db/sessions.rs:147-161`).
- `sessions.worktree_id` has no UNIQUE (`crates/ac-core/src/db/migrations/0001_init.sql:20`), so the schema already lets
  sessions share a worktree.
- The main checkout is not a workspace: a repo session with no worktree row is keyed `s:<session>` (`tabs.rs:19`).

**The "+" button and the palette.**
- "+" opens the palette in `"tab"` mode, a centred modal (`ui/src/app/TitleBar.tsx:33-35`,
  `ui/src/app/newSession.ts:10-12`, `ui/src/state/ui.ts:24`, `ui/src/features/palette/Palette.tsx:95, 166-176`).
- Ctrl+T is unbound. The "new-tab" action has no default key (`ui/src/features/settings/shortcuts.ts:38`,
  `crates/ac-core/src/settings_blocks/shortcuts.rs:12-45`).

**Sidebar.**
- One card per session (`ui/src/features/sidebar/SessionCard.tsx`). A click opens that session's own tab
  (`ui/src/features/sidebar/Sidebar.tsx:254-258`). Ctrl+1–9 already opens the workspace at its active tab
  (`ui/src/app/sessionKeys.ts:46-53`).

**The reference app (read at its tag v1.4.295).**
- "+" is a 14 px plus that opens a non-modal dropdown (reference:
  `src/renderer/src/components/tab-bar/strip/tab-bar-surface.tsx:219-253`). The menu is 288 px wide, aligned to the start
  of "+", 6 px below it (reference: `src/renderer/src/components/tab-bar/create-menu/TabBarNewTabMenuContent.tsx:249-252`).
- Top to bottom (reference: `TabBarNewTabMenuContent.tsx:163-233`): a search field, a separator, a row of create icons,
  a separator, the agent rows.
  - The search placeholder is "Search open tabs, history, files, URLs, agents…" (reference:
    `src/renderer/src/components/tab-bar/create-entry/tab-create-entry-copy.ts:4-9`). Enter on an empty query opens the
    default terminal (reference: `create-entry/TabBarCreateEntry.tsx:202-207`). Open tabs are searched in this worktree
    only, at most 4 (reference: `create-entry/open-tab-search.ts:38`, `create-entry/open-tab-search-entries.ts:173-184`).
    Result rows read "Switch to tab", "Open file", "Launch agent" (reference: `create-entry/TabBarCreateEntryRow.tsx:314-394`).
  - While a query is typed, the create row and the agent rows hide (reference:
    `create-menu/use-tab-bar-create-menu-controller.ts:231`).
  - The create row, left to right: New Terminal, New Browser Tab, New Markdown, Open Markdown…, Mobile Emulator
    (reference: `create-menu/tab-bar-static-create-menu.tsx:75-196`). It scrolls sideways, ends with a "Customize" gear,
    and ←/→ walk it (reference: `create-menu/TabBarCreateRow.tsx:41-45, 130`). On Windows the terminal item becomes one
    "New Terminal: <shell>" per shell, the first one holding the New Terminal key (reference:
    `tab-bar-static-create-menu.tsx:75-101`). The shells are PowerShell, CMD Prompt, Git Bash if found, WSL if found, with
    the default moved first (reference: `src/shared/shell/launch/windows-terminal-shell-choices.ts:4-29`,
    `create-menu/tab-bar-windows-shell-options.ts:47-58`).
  - The agent rows: chat rows first, then a separator and the "(CLI)" rows, which run the agent in a terminal tab, then
    "Agent settings…". With no agent found there is one disabled row, "No agents detected" (reference:
    `src/renderer/src/components/agent/launch-menu/AgentMenuItems.tsx:99-197`,
    `launch-menu/agent-menu-row-presentation.ts:78-83`, `launch-menu/OpenAgentSettingsMenuItem.tsx:4-19`).
- Mod+T is `tab.newTerminal` (reference: `src/shared/keybindings/definitions-core-2.ts:69-75`).
- A new terminal is "Terminal N" with the lowest free N (reference:
  `src/renderer/src/store/terminals/tabs/creation/terminal-tab-draft.ts:69-70, 86`). It starts in the worktree's folder
  (reference: `src/renderer/src/components/terminal-pane/mounting/TerminalOverlaySlot.tsx:64`).
- When a tab's only shell ends, the tab closes. The exception is a shell the view itself started and nobody typed into:
  it stays, with "Terminal exited", Close and Restart (reference:
  `src/renderer/src/components/terminal-pane/pty-connection/lifecycle/pane-pty-exit.ts:58-61, 194-199`,
  `terminal-pane/process-exit/TerminalProcessExitOverlay.tsx`).
- An agent launched from "+" becomes one more tab of the given worktree (reference:
  `src/renderer/src/lib/agent-session/launch/new-tab/launch-agent-in-new-tab.ts:251-259`).
- A worktree's status rolls up its agents with "needs permission" ranked first, then failed, then working (reference:
  `src/shared/worktree/row-display/worktree-status-rollup.ts:71-92`). The card lists agent rows under a status header
  (reference: `src/renderer/src/components/sidebar/workspace-card/details/worktree-card-line-activity.tsx:52-80`).
  Clicking a row opens the worktree, then that agent's tab (reference:
  `sidebar/workspace-card/activity/use-worktree-agent-activation.ts:97-106`).

## Global constraints

- Every task follows AGENTS.md:
  - test first: write the RED test, run it, and see it fail for the stated reason;
  - the core has no tauri; `src-tauri` commands only convert arguments and call the core;
  - IPC types are defined once in Rust with `#[derive(TS)]`; `ui/src/bindings/` is generated
    (`cargo test -p ac-core --all-features export_bindings`) and never edited;
  - no `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`, and every new command gets a FakeApi in the same task;
  - no new dependency.
- **Strings.** Every string goes through `t()` in vi and en. Each task adds its own fragment
  `ui/src/i18n/settings/<name>.{en,vi}.ts`, which `ui/src/i18n/index.ts:8-9` picks up by itself, so no two tasks share
  an i18n file. Words follow `docs/design/GLOSSARY.md` ("worktree", "agent", "tab" and "terminal" stay English).
- **Migrations.** A table rebuild follows SQLite's order: create the new table, copy the rows, drop the old table,
  rename the new one, recreate its indexes. Never rename the old table first: a rename rewrites the other tables'
  references to it (`open_workspaces.active_tab`). Each migration has an upgrade test that starts from real rows of the
  version before it (`Db::open_at_version`, `db/mod.rs:37`), checks `PRAGMA foreign_key_check` is empty, and moves the
  schema pin in `crates/ac-core/tests/core_open.rs` in the same commit. A migration number is taken at merge time.
- **Data safety.** No path deletes a worktree folder or row that another session still uses (T05), and nothing ever
  deletes the repo folder or its branch for a main-checkout session (T07). Core tests use temp repos only.
- **Processes.** Every shell is spawned with `CREATE_NO_WINDOW`; paths are `PathBuf`, never joined strings.
- **State by shape plus text** (S-GL-7): a rolled-up status uses `StateGlyph`, and the state is in the tooltip and the
  accessible name.
- **Look.** Tokens and the scale only (`scale.test.ts`); no raw colour. The strip, menus and dialogs keep M28's look.
- **Screens.** Each UI task is checked on fake data (`npm --prefix ui run dev`) at **1536×816 CSS px, DPR 1.25**, light
  and dark, plus 960×816 when the layout changes. The screenshots go in the PR.
- **Shared files.** `SPEC.md`, `TRACEABILITY.md`, `ROADMAP.md`, `ARCHITECTURE.md` and this plan are shared: merge `main`
  in before review. When a task changes a SPEC requirement, the new wording lands in the same commit and
  `node scripts/traceability.mjs --check` passes.
- **Names.** The reference app is never named in code, strings, docs or commits.

## Review focus

- Migration 0030 (T01) keeps every tab id, position, pin and active tab; T07's migration keeps every session.
- No path removes a shared worktree: delete, the cleanup sweep, disk, backup and recovery (T05).
- Closing an agent tab still sleeps it, asking when busy; closing a terminal tab never sleeps its session. It asks first
  when its shell runs a command or the core cannot tell, unless the Settings › Chung switch (the agent tabs' one) is off;
  Ctrl W closes it from inside its terminal too.
- The "+" menu's rows, order and keys match the reference app wherever Termplex has the feature. Each difference is
  named in the task with its reason.
- Ctrl+K is unchanged. Ctrl+T can be rebound like every other action key.

## Order

| Task | Lane | Size | Depends | Release |
|---|---|---|---|---|
| T01 Terminal tabs in the core | R | M | — (being coded on `m27/t01-terminal-tabs-core`) | 0.3.0 |
| T01b A terminal tab tells the window when its shell ends | R | S | T01 | 0.3.0 |
| T02 A terminal tab in the strip and the main area | U | M | T01, T01b | 0.3.0 |
| T03 "+" opens the new-tab menu | U | M | T02 | 0.3.0 |
| T04 A card opens its workspace where you left it | U | S | part 1: —; part 2 (the terminal count): T01 (being coded on `m27/t04-card-last-tab`) | 0.3.0 |
| T05 Sessions share a worktree | R | L | nothing in code; merges after T01 and T01b (being coded on `m27/t05-shared-worktree`) | 0.3.0 |
| T06a "Claude here": the "+" agent rows start in this worktree | U | M | T03, T05 | 0.3.0 |
| T06c The "+" agent rows are the reference app's picker (owner 09/12/2026) | R+U | M | T06a | 0.3.0 |
| T06b One sidebar card per worktree with an agents pill (owner 09/12/2026: as the reference app) | U | M–L | T06c | 0.3.0 |
| T08b A terminal tab in a WSL worktree (before T03, owner 09/12/2026) | R+U | M | T02 | 0.3.0 |
| T07 The main checkout is a workspace (core) | R | M | T01, T05 | after |
| T07b "Open main checkout" | U | S | T06, T07 | after |
| T08 Shell choice | R+U | S–M | T07b | after |
| T09 Sidebar mock and spec, for the owner's OK | L+U | — | T06, T07b | after |
| T10 The worktree catalog | R | M | T08 | after |
| T11 Visibility, dismiss, one path key, adoption | R | M | T10 | after |
| T12 Window store and one clock | U | S | T11 | after |
| T13 The grouping function | U | M | T12; the owner's OK in T09 | after |
| T14 Worktree card, agent rows, home card | U | M | T13 | after |
| T15 "Hiding N discovered worktrees" | U | S | T13 (beside T14, own files) | after |
| T16 Menus, selection, keyboard | U | M | T14 | after |
| T17 The sidebar uses it; old pins rewritten | U | M | T14, T15, T16 | after |
| T18 Jump to a worktree in Ctrl+K (optional) | U | S | T17 | after |

No two tasks share a product file unless one depends on the other. T05 is the one exception the CEO set: it depends on
nothing in code, but it shares `model.rs` and `ui/src/ipc/fake.ts` with T01 and T01b, so it merges after them. T01, T04
and T05 are being coded now, on their own branches.

---

## Tasks — release 0.3.0

### Task M27-T01 (R): Terminal tabs in the core

**Size:** M. **Risk:** database migration (a table rebuild), data loss, public API. **Depends:** —.
**Branch:** `m27/t01-terminal-tabs-core` (being coded). The names on the merged branch win; this section is updated at
merge if they differ.
**Files:** `crates/ac-core/src/{model.rs,tabs.rs,lib.rs,sessions/terminal.rs}`,
`crates/ac-core/src/db/migrations/0030_terminal_tabs.sql`, `crates/ac-core/src/db/mod.rs`,
`crates/ac-core/tests/core_open.rs` (the schema pin, 27 → 28), `src-tauri/src/commands/{tabs.rs,pty.rs}`,
`src-tauri/src/main.rs`, generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/ipc/fake.tabs.test.ts`,
`docs/architecture/ARCHITECTURE.md` (§23 and the IPC table at `:398-402`), this plan, ROADMAP.

**Interfaces.**

```rust
// model.rs
pub enum TabKind { Session, File, Diff, Terminal }   // TS: "session" | "file" | "diff" | "terminal"

pub struct TabTarget {
    pub session_id: String,
    pub kind: TabKind,
    pub target: Option<String>,
    #[serde(default)] #[ts(optional)]
    pub shell: Option<ShellChoice>,   // Terminal only; None = the default-shell setting when the shell starts
}

pub struct TabRef {
    pub id: String, pub kind: TabKind, pub session_id: String, pub target: Option<String>, pub pinned: bool,
    #[serde(default)] #[ts(optional)]
    pub shell: Option<ShellChoice>,   // optional in TS so that existing TabRef literals in tests stay valid
}

// lib.rs (Core). Each mirrors the session PTY call of the same shape (`TerminalRuntime::attach` at
// sessions/terminal.rs:3362-3401, `ack` :3405, `detach` :3420, `Core::pty_write` :8606).
pub fn term_open(&self, tab_id: &str, cols: u16, rows: u16, on_data: /* as pty_open */) -> Result<PtyAttach>;
pub fn term_write(&self, tab_id: &str, data: &str) -> Result<()>;
pub fn term_resize(&self, tab_id: &str, cols: u16, rows: u16) -> Result<()>;
pub fn term_ack(&self, tab_id: &str, subscription: u32, units: u32) -> Result<()>;
pub fn term_detach(&self, tab_id: &str, subscription: u32) -> Result<()>;
```

```rust
// src-tauri/src/commands/pty.rs, registered in main.rs next to the pty_* commands (:260-267)
term_open(app, tab_id: String, cols: u16, rows: u16, on_data: Channel<PtyChunk>) -> Result<PtyAttach, String>
term_write(app, tab_id: String, data: String) -> Result<(), String>
term_resize(app, tab_id: String, cols: u16, rows: u16) -> Result<(), String>
term_ack(app, tab_id: String, subscription: u32, units: u32) -> Result<(), String>
term_detach(app, tab_id: String, subscription: u32) -> Result<(), String>
```

```ts
// ui/src/ipc/api.ts, next to ptyOpen…ptyResize (:321-338); FakeApi and TauriApi implement each
termOpen(tabId: string, cols: number, rows: number, onData: (data: string) => void): Promise<PtyAttach>;
termWrite(tabId: string, data: string): Promise<void>;
termResize(tabId: string, cols: number, rows: number): Promise<void>;
termAck(tabId: string, subscription: number, units: number): Promise<void>;
termDetach(tabId: string, subscription: number): Promise<void>;
```

**Rules.**
- `tabs_open` with `kind: Terminal` takes no `target` (refused when one is given) and always makes a **new** tab. Its
  `target` becomes the lowest free number, as text ("1", "2"…), among the terminal tabs of the whole workspace (every
  session with the same key), as the reference app's "Terminal N" does. The fit rule at `tabs.rs:154-158` changes for
  this kind only; a session tab still refuses a target.
- A terminal tab belongs to a session of the workspace (the session of the active tab when it is opened), so its
  workspace still follows from `KEYS` and the row goes with its session (the cascade of 0029).
- `term_open` starts the shell when none runs, with PTY key `tab:<tab id>`, in the session's `cwd`, with the same
  `PtySpec` and `command_spec(&settings, AgentKind::Blank, …)` as `open_shell` (`sessions/terminal.rs:3340-3356`).
  Calling it again after the shell ended starts a fresh one, as `pty_open` does. A missed chunk raises the existing
  `pty-lost` with the subscription's number.
- A terminal tab of a session on another host (WSL, SSH, Docker) is refused before any row is written.
- `tabs_close` kills the PTY of every terminal tab it removes. Deleting a session kills the PTYs of its terminal tabs
  (next to `forget`, `sessions/terminal.rs:3952-3963`; the tab ids are read before the cascade).
- After a restart the rows are still there and no shell runs; `term_open` starts one when the tab is shown.
- `shell` is stored as the `ShellChoice` JSON, or NULL. T01 stores and returns it; T08 makes the spawn use it.
- Migration `0030_terminal_tabs.sql` rebuilds `workspace_tabs` in the order the Global constraints give:
  `kind CHECK IN ('session','file','diff','terminal')`, the new nullable `shell TEXT` with
  `CHECK (shell IS NULL OR kind = 'terminal')`, the same `(kind = 'session') = (target IS NULL)` rule, every row copied
  with its id, so `open_workspaces.active_tab` still points at the same tabs, then `workspace_tabs_once` recreated.

- [x] **Failing tests** (core tests in `tabs.rs`, fake test in `ui/src/ipc/fake.tabs.test.ts`):
  - `terminal_tab_takes_the_lowest_free_number_of_its_workspace`: open 1, 2, 3; close 2; the next is "2". RED: no
    `Terminal` kind.
  - `terminal_numbers_count_across_the_sessions_of_a_folder_workspace`
  - `a_terminal_tab_needs_no_target_and_a_session_tab_still_refuses_one`
  - `upgrade_from_0029_keeps_every_tab_place_pin_and_active_tab`: from 0029 rows (`THROUGH_0029 = 27`), every id,
    position, pin and active tab is the same after the upgrade, and `PRAGMA foreign_key_check` is empty.
  - `closing_a_terminal_tab_ends_its_shell`
  - `deleting_a_session_ends_its_terminal_tabs_shells`
  - `a_terminal_tab_of_a_remote_session_is_refused`
  - `a_terminal_tab_shell_starts_in_the_session_folder`
  - `a_terminal_tab_remembers_its_shell`: the shell given at open comes back from `tabs_get` after the core is opened
    again (the test drops the Core before its TempDir).
  - Fake: `fake_terminal_tab_numbers_like_the_core`.
  - The schema pin `opens_a_version_six_database_without_reapplying_migrations` (27 → 28), seen RED when the migration
    lands.
- [x] **Step:** see each fail for its reason, then implement; `export_bindings`; the commands; FakeApi (`termOpen` gives
  a fake shell like the fake `ptyOpen` of a Blank session, `ui/src/ipc/fake.ts:2248`).
- [x] **Verify:** the named tests with `cargo test -p ac-core --all-features <name>`, `export_bindings`,
  `npm --prefix ui test -- src/ipc/fake.tabs.test.ts`, typecheck; clippy, fmt and the full check in CI.

### Task M27-T01b (R): A terminal tab tells the window when its shell ends

**Why this task exists:** T01 has no exit signal. A session's shell ends visibly through the session's state, but a
terminal tab has no state of its own, and `pty-lost` reports missed output, not an exit. Without it T02 cannot close the
tab when you type `exit`, as the reference app does.
**Size:** S. **Depends:** T01.
**Files:** `crates/ac-core/src/events.rs`, `crates/ac-core/src/sessions/terminal.rs` (the `on_exit` hook of a `tab:`
PTY), `src-tauri/src/bridge.rs` (the `merge_key` arm), `ui/src/ipc/api.ts` (the events map), `ui/src/ipc/fake.ts` and
`ui/src/ipc/fake.tabs.test.ts`, `docs/architecture/ARCHITECTURE.md` (the events list), this plan, ROADMAP.

**Interfaces.**

```rust
CoreEvent::TermEnded { tab_id: String, code: Option<i32> }   // window event "term-ended", payload { tab_id, code }
```

```ts
// api.ts events map, next to "login-ended" (:116)
"term-ended": { tab_id: string; code: number | null };
```

- The event is sent from the `on_exit` of the tab's PTY (`PtyHooks`, `crates/ac-core/src/pty.rs:204-216`; called at
  `:861`), once per shell. Like `LoginEnded` (`events.rs:57, 86`), it never merges in the bridge.
- The window ignores it for a tab it no longer has, so a kill on close or delete needs no special case.
- FakeApi: the fake shell of a terminal tab ends on `exit\r` and sends `term-ended` with code 0.

- [x] **Failing tests:**
  - `a_terminal_tab_shell_exit_emits_term_ended_with_its_code` (core). RED: no such event.
  - `bridge_never_merges_term_ended`.
  - Fake: `fake_exit_in_a_terminal_tab_emits_term_ended`.
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/ipc/fake.tabs.test.ts`, typecheck; full check in CI.

### Task M27-T02 (U): A terminal tab in the strip and the main area

**Size:** M. **Depends:** T01, T01b.
**Files:** `ui/src/state/{tabs,ui}.ts`, `ui/src/features/tabs/**` (new `TerminalTab.tsx`; `SessionTabs.tsx`,
`TabMenu.tsx`, `tabKeys.ts`, `closing.ts`, tests), `ui/src/features/terminal/{TerminalView,TerminalStack}.tsx` and their
tests, `ui/src/features/chat/ChatView.tsx` (the main-area switch, `:110-124`), `ui/src/app/App.tsx` (only if the stack's
scope moves), `ui/src/features/settings/shortcuts.ts`, `ui/src/features/settings/panes/shortcuts/actions.ts`,
`ui/src/features/settings/panes/terminal/index.tsx` (the PTY list names `tab:` keys, `:61`),
`crates/ac-core/src/settings_blocks/shortcuts.rs` (the `new-terminal` action), new
`ui/src/i18n/settings/term27.{en,vi}.ts`, SPEC S-SH-4, S-SH-7, S-GL-4 and S-TM-2 (a chat session's workspace can now hold
terminals), this plan, ROADMAP.

**Interfaces.**

```ts
// state/tabs.ts: opens a terminal tab in the open workspace, for the session of its active tab, and shows it
openTerminal(sessionId: string, shell?: ShellChoice): Promise<TabRef | null>;
// state/ui.ts
export type Viewer = /* today's diff | file */ | { kind: "terminal"; sessionId: string; tabId: string };
// TerminalView gains an optional tab: with it, every api.pty* call becomes the matching api.term* with tab.id
export function TerminalView(props: { session: Session; tab?: TabRef; hidden?: boolean }): JSX.Element;
// TerminalStack / TerminalSlot are keyed by "session:<id>" or "tab:<id>"; KEEP_TERMINALS (3) counts both kinds
// asked before a terminal tab closes: true while the tab's shell job holds a process beside the shell, or cannot be read;
// false when no shell runs. Core `Core::term_running_work(tab_id: &str) -> bool`, command `term_running_work(tab_id) -> bool`
termRunningWork(tabId: string): Promise<boolean>;
```

> As built: T01's binding has `TabRef.shell?: string`, so `openTerminal` takes `shell?: string`.

Shortcut action `new-terminal`, default **Ctrl T**, rebindable; added to `SHORTCUT_ACTIONS`, the `SHORTCUTS` table and
the action keywords. It follows the terminal key policy like every app key (`TerminalPolicy`, `shortcuts.rs:52-71`).

Strings (`term27`), en / vi:
- `tab.terminal` "Terminal {n}" / "Terminal {n}";
- `settings.shortcut.new-terminal` "New terminal" / "Terminal mới";
- `term.exited` "Terminal exited" / "Terminal đã thoát";
- `term.exited.body` "The shell ended with exit code {code}. Its output is kept." /
  "Shell đã kết thúc với mã {code}. Nội dung vẫn được giữ.";
- `term.close` "Close" / "Đóng", `term.restart` "Restart" / "Khởi động lại";
- `term.stopTitle` "Stop the running command?" / "Dừng lệnh đang chạy?", `term.dontAsk` "Don't ask again" / "Không hỏi
  lại", `term.stopAndClose` "Stop and close" / "Dừng và đóng" (Cancel is `common.cancel`).

- [x] A terminal tab shows the terminal glyph and "Terminal n". The main area shows its terminal view, which stays
  mounted across workspace switches within the stack's three views (a view that leaves the stack keeps its shell
  running and gets the backlog when it comes back).
- [x] ×, the menus, the bulk closes and Ctrl W (also from inside the terminal, the reference app's Mod+W) close a terminal
  tab with no Sleep, and its shell ends (T01). When the shell runs a command or the core cannot tell, it asks first
  ("Stop the running command?", "Don't ask again", Cancel, "Stop and close"; the reference app's running-terminal close
  guard), unless the Settings › Chung switch `confirm_close_running` is off; "Don't ask again" turns it off and closes the
  queued ones. A shell with nothing running closes at once. Closing an agent tab is unchanged (owner decision 4).
- [x] When the shell ends (`term-ended`), the tab closes. A shell this view started and nobody typed into stays, with
  "Terminal exited", the code, Close and Restart, as the reference app keeps a failed fresh shell for diagnosis.
- [x] Ctrl+Shift+T brings a closed terminal tab back as a fresh shell in its workspace.
- [x] At launch the terminal tabs are back; a shell starts only when its tab is shown.
- [x] Not in this task: renaming a terminal tab (it needs a core column to survive a restart; see "Later").
- [x] **Failing tests:**
  - `ctrl_t_opens_terminal_2_in_the_open_workspace_and_focuses_it`. RED: Ctrl+T is unbound.
  - `a_terminal_tab_shows_its_glyph_and_terminal_n`
  - `closing_a_terminal_tab_never_sleeps_its_session`: no `sessionSleep` in the fake log.
  - `switching_workspace_and_back_keeps_the_terminal_attached`: no second `termOpen`.
  - `ctrl_shift_t_reopens_a_closed_terminal_as_a_new_shell_in_its_workspace`
  - `at_launch_a_terminal_tab_is_back_and_its_shell_starts_when_shown`
  - `a_terminal_tab_goes_when_its_session_is_deleted`
  - `typing_exit_closes_the_terminal_tab`
  - `a_shell_that_dies_before_any_key_stays_with_terminal_exited_close_and_restart`
  - `ctrl_w_inside_a_terminal_closes_its_tab`, `a_busy_terminal_asks_before_closing_and_cancel_keeps_it`,
    `stop_and_close_closes_a_busy_terminal`, `dont_ask_again_turns_the_switch_off_and_the_next_busy_close_does_not_ask`,
    `with_the_switch_off_a_busy_terminal_closes_at_once`, `a_bulk_close_asks_for_each_busy_terminal_in_turn`; core
    `a_terminal_tab_runs_work_only_while_its_shell_runs_a_command` (a real shell).
  - The core allowlist equals the UI table (`se_shortcut_actions_match_every_ui_shortcut_row`,
    `shortcuts.rs:184`), RED until both tables have `new-terminal`.
- [x] **Verify:** the tabs, terminal and chat Vitest files, `cargo test -p ac-core --all-features
  se_shortcut_actions_match_every_ui_shortcut_row`, typecheck, traceability; screenshots of a workspace with an agent
  tab and two terminal tabs, and of "Terminal exited".

### Task M27-T03 (U): "+" opens the reference app's new-tab menu

**Size:** M. **Depends:** T02.
**Files:** `ui/src/app/{TitleBar.tsx,newSession.ts,titlebar.css}`, `ui/src/app/TitleBar.test.tsx`, `ui/src/ui/Menu.tsx`
(one optional `gap` prop), new `ui/src/features/tabs/{NewTabMenu.tsx,NewTabMenu.test.tsx,newTabMenu.css}`,
`ui/src/features/palette/{Palette.tsx,search.ts}` and `Palette.tab.test.tsx`, `ui/src/state/ui.ts` (`PaletteMode` loses
`"tab"`), new `ui/src/i18n/settings/newtab27.{en,vi}.ts`, SPEC S-SH-6 and S-SH-1, this plan, ROADMAP.

**Interfaces.**

```ts
// ui/src/features/tabs/NewTabMenu.tsx
export function NewTabMenu(props: { anchor: HTMLElement; onClose: () => void }): JSX.Element;
// ui/src/app/newSession.ts: openNewTab() now opens NewTabMenu under "+" (the "new-tab" action keeps calling it)
// ui/src/ui/Menu.tsx: new optional prop `gap?: number` (px between anchor and menu), default 4 as today (Menu.tsx:86-92)
```

Citations: **R** = the reference app's `src/renderer/src/components`, **T** = `ui/src`. Every line below was read in the
reference source on 09/12/2026. Before writing a test, open each cited R line again; if one does not say what is written
here, stop and write a `> BLOCKED:` line instead of guessing.

**Surface.** A non-modal dropdown under "+" (R `tab-bar/strip/tab-bar-surface.tsx:219-224`, `modal={false}`; today T
`app/newSession.ts:10-12` opens the modal palette). 288 px wide, at most the window width minus 16 px; aligned to the
start of "+"; 6 px below it (R `tab-bar/create-menu/TabBarNewTabMenuContent.tsx:250-252`: `align="start"`,
`sideOffset={6}`, `w-72 max-w-[calc(100vw-1rem)]`). T `ui/Menu.tsx:86-92` hard-codes 4 px: the new `gap` prop gives 6.
Padding 4 px, radius 11 px, shadow `0 16px 36px rgb(0 0 0 / 0.24)` for this menu only (same R line 252; the shared
menu's 6 px / 12 px stay, T `ui/primitives.css:222`). Built on T `ui/Menu.tsx` (overlay store, Esc, outside press,
edge flip, the enter motion of `ui/menu.css`). It also closes when the window loses focus (R
`tab-bar/create-menu/use-tab-bar-create-menu-shell.ts:111-118`). "+" gets `aria-haspopup="menu"` and `aria-expanded`
(today `aria-haspopup="dialog"`, T `app/TitleBar.tsx:33`); its tooltip stays as it is.

Top to bottom (R `TabBarNewTabMenuContent.tsx:163-232`):

1. **Search field**, focused when the menu opens (R `tab-bar/create-entry/use-tab-entry-menu-return-focus.ts:40-46`;
   T `ui/Menu.tsx:120-123` would focus the first item, so NewTabMenu focuses the field). 36 px high, 12 px text, 12 px
   at each side, reaching the menu's edges (R `tab-bar/create-entry/TabBarCreateEntry.tsx:323,354`); a combobox whose
   results are a listbox of options with `aria-activedescendant` (R `TabBarCreateEntry.tsx:341-349,374`). Placeholder
   and accessible name "Search open tabs, files, agents…" / "Tìm tab đang mở, tệp, agent…" (R
   `tab-bar/create-entry/tab-create-entry-copy.ts:6-7` also says history and URLs; Termplex has neither, so those words
   go). While the query is not empty, the rows below the field are hidden (R `TabBarNewTabMenuContent.tsx:188,201,218`
   with `use-tab-bar-create-menu-controller.ts:231`) and results show instead, in this order (R
   `TabBarCreateEntry.tsx:164-178`):
   - "Switch to tab" / "Chuyển tab": open tabs of **this workspace only** (owner decision 8; R
     `tab-bar/create-entry/open-tab-search-entries.ts:173-184`), the active tab left out (R `TabBarCreateEntry.tsx:92`),
     at most 4 (R `tab-bar/create-entry/open-tab-search.ts:38`; T `features/palette/search.ts:56` uses 8 today);
   - create actions whose name matches, e.g. "term" → "New terminal" (R `TabBarCreateEntry.tsx:119-123`,
     `tab-bar/create-menu/tab-create-menu-options.ts:215-237`);
   - "Launch agent" / "Chạy agent": Claude and Codex, installed only (R `TabBarCreateEntryRow.tsx:351`);
   - "Open file" / "Mở tệp": files of the open session through the existing file search (T
     `features/palette/Palette.tsx:150-165`), **at most 4** (R `tab-create-entry-classifier.ts:146`, called with 4 at
     `TabBarCreateEntry.tsx:126`; T uses 50, `Palette.tsx:28`), a file already open as a tab of this workspace left out
     (R `TabBarCreateEntry.tsx:125-133`); its tooltip is the full path (R `TabBarCreateEntryRow.tsx:233-237`).
   Result rows: 24 px high, 11 px text, 6 px between icon and text, 4 px at each side, radius 7 px, 14 px icons (R
   `TabBarCreateEntryRow.tsx:136,254`). The first result is highlighted, so Enter runs it (R
   `tab-bar/create-entry/tab-create-entry-network-selection.ts:69-73`); ↑/↓ move the highlight and wrap (R
   `TabBarCreateEntry.tsx:290-304`); the highlight uses `--active-fill` (R `TabBarCreateEntryRow.tsx:148` black/8 and
   white/14, already T `styles/tokens.css:30,128`); the pointer only hovers (R `:147-151`). A query with no result
   shows one muted 24 px row with the placeholder text (R `TabBarCreateEntry.tsx:191-195,370-403`). **Enter on an empty
   query opens a new terminal here** (R `TabBarCreateEntry.tsx:202-207`). With no results, ↓ goes to the first row
   below and ↑ to the last (R `TabBarCreateEntry.tsx:306-315`); ↑ on the first row returns to the field (R
   `use-tab-entry-menu-return-focus.ts:17-29`). Other sessions are not searched: that is Ctrl+K, unchanged.
2. **Separator** (R `TabBarNewTabMenuContent.tsx:188`, `my-0 mb-1.5`: none above, 6 px below), **then the create row**
   of icon buttons (R `tab-bar/create-menu/tab-bar-static-create-menu.tsx:190-196`): "New terminal" / "Terminal mới"
   (Ctrl+T, R `:93` and `src/shared/keybindings/definitions-core-2.ts:69-75`), then "Open file…" / "Mở tệp…" (Ctrl+P,
   opens Go to file). **Termplex's own:** the reference's second slot is "Open Markdown..." with Ctrl+Shift+O (R
   `tab-bar-static-create-menu.tsx:147`, `definitions-core-2.ts:132-138`); Termplex has no markdown, browser or emulator
   tab, and Ctrl+P is its Go to file key. Buttons 28 × 36 px, radius 7 px, 2 px apart, 16 px icons (R
   `tab-bar/create-menu/TabBarCreateRowIcons.tsx:57,75`; `tab-bar-static-create-menu.tsx:22`). Each has a tooltip with
   its name and key, below, 6 px away, after 600 ms (300 ms once one was shown) (R `TabBarCreateRowIcons.tsx:63-65,
   87-94`; `use-create-row-hover-tooltip.ts:4-5`); the keyboard cursor shows it at once (R `TabBarCreateRow.tsx:186`).
   ←/→ walk the icons and stop at the ends; Enter or Space runs one (R `TabBarCreateRow.tsx:168-179`); Tab skips them
   (R `TabBarCreateRowIcons.tsx:71`). With two icons there is nothing to customise, so no gear (R
   `TabBarCreateRow.tsx:201-218` has one).
3. **Separator, then the agent rows** (R `TabBarNewTabMenuContent.tsx:218-232`): "Claude", "Codex", each only when
   installed (`AppInfo.claude_version`, `codex_version`). Rows at least 36 px high, 13 px medium text, 8 px at each
   side, radius 7 px, 14 px agent icon (R `ui/menu-item.ts:58` `variant=launch`; `agent/launch-menu/AgentMenuItems.tsx:
   149,180`). With none, one disabled row of the same size in muted normal text, "No agents detected" / "Không tìm thấy
   agent nào" (R `AgentMenuItems.tsx:99-117`). **Until T06** a row opens the Create dialog with that agent chosen and, in
   a repo project, a muted "new worktree" / "worktree mới" at its end: the reference starts the agent in this worktree
   (R `agent/launch-menu/use-tab-agent-menu-launch.ts:85-105`, with the open worktree's id), which T06 brings. The "(CLI)" rows (R
   `agent/launch-menu/agent-menu-row-presentation.ts:78-83`) come in T06 too.
4. "New worktree…" / "Worktree mới…" (Ctrl+N) opens Create. **Termplex's own:** the reference makes worktrees from its
   sidebar, Termplex from the Create dialog.
5. "Agent settings…" / "Cài đặt agent…" with a 16 px settings icon, last, opens Settings › Agents (R
   `agent/AgentSettingsMenuItem.tsx:17-20`; `agent/launch-menu/OpenAgentSettingsMenuItem.tsx:15-16`).

**Focus.** After a row runs, focus goes to what it opened, e.g. the new terminal (R `TabBarNewTabMenuContent.tsx:
253-258` with `use-tab-bar-create-menu-shell.ts:43-96`). **Termplex's own:** Esc returns focus to "+" (T
`ui/Menu.tsx:131-142` already does; the WAI-ARIA menu button pattern). The reference leaves focus nowhere on a plain Esc:
it blocks the return only so that an action's new terminal keeps focus (R `:254`), which Termplex keeps.

The palette's `"tab"` mode and its create rows (T `features/palette/Palette.tsx:95,100,129,141,166-176,179`,
`search.ts:60-84`, `state/ui.ts:24,300`) go.

Not in this task: the per-agent model/effort submenu and the default-agent key (R `agent/AgentLaunchPickerMenuRow.tsx:
190-236`, `AgentMenuItems.tsx:144-160`); the 12-row agent cap (R `tab-bar/menu-fit/new-tab-menu-fit-plan.ts:10-11`),
needless with two agents; the shared menus' 8 px enter slide (R `ui/dropdown-menu.tsx:109`, T `ui/menu.css:10,16` uses
4 px), which changes every menu (see "Later").

- [x] **Failing tests:**
  - `plus_opens_a_menu_with_search_create_row_agents_in_this_order`. RED: "+" opens the palette.
  - `the_menu_is_288_wide_6_below_plus_and_focuses_the_search_field`
  - `enter_on_an_empty_search_opens_a_new_terminal_here`
  - `typing_hides_the_create_row_and_the_agent_rows`
  - `results_come_as_tabs_then_create_actions_then_agents_then_files`
  - `an_open_tab_match_switches_to_it_and_other_workspaces_are_not_listed` (also: the active tab is not listed, at
    most 4)
  - `typing_a_file_name_opens_a_file_tab_of_this_workspace` (also: at most 4 files)
  - `the_first_result_is_highlighted_and_enter_runs_it`
  - `a_query_with_no_match_shows_one_muted_row`
  - `the_claude_row_opens_create_with_claude_preselected`
  - `an_agent_that_is_not_installed_has_no_row` (also: none installed → the disabled row)
  - `rows_show_their_keys`
  - `left_and_right_walk_the_create_icons_and_stop_at_the_ends`
  - `escape_returns_focus_to_plus`
  - `a_new_terminal_from_the_menu_gets_the_keyboard`
  - `the_menu_closes_when_the_window_loses_focus`
  - `the_new_tab_key_opens_the_menu_and_ctrl_k_still_opens_the_palette`
- [x] **Verify:** the NewTabMenu, TitleBar, Menu and palette Vitest files, typecheck, traceability; screenshots at
  1536×816 DPR 1.25 of the menu open, with a query, with no result, and with no agent, light and dark, vi and en.

> As built (m27/t03-new-tab-menu): the menu runs its action after it has closed (`useNewTabMenu.after` in
> `app/newSession.ts`, run by TitleBar), because the palette does not open over another overlay. The off-scale radii
> (11, 7 px) and the shadow are tokens in `styles/tokens.css` (`--radius-new-tab-menu`, `--radius-new-tab-row`,
> `--shadow-new-tab-menu`). `newTerminalHere` is exported from `features/tabs/tabKeys.ts` for the menu. The search
> field keeps the palette field's focus underline (S-GL-6); the create row is no Tab stop and joins the S-GL-6 list in
> `spec.test.tsx`. The omnibox's 5,000-session speed test in `search.test.ts` went with `buildTabResults`.

### Task M27-T04 (U): A sidebar card opens its workspace where you left it

**Size:** S. **Depends:** part 1 on nothing; part 2 on T01 (it needs terminal tabs on `main`). No file is shared with
T02 or T03.
**Branch:** `m27/t04-card-last-tab` (being coded). The names on the merged branch win; this section is updated at merge
if they differ.
**Files:** `ui/src/features/sidebar/{Sidebar.tsx,SessionCard.tsx,cards.css}` and their tests, SPEC S-SB-6 and S-SH-4's
sentence on opening a session, this plan, ROADMAP. Part 2 adds a new `ui/src/i18n/settings/card27.{en,vi}.ts` for the
count. If reusing the Ctrl+1–9 path needs `ui/src/app/sessionKeys.ts` to export it, the commit says so.

**Interfaces.** The card click reuses the path of `openNumberedWorkspace` (`ui/src/app/sessionKeys.ts:46-53`): the
workspace's active tab, else its first tab, else the session's own tab. Later tasks (T06, T14) call the same path; this
plan calls it `openWorkspaceOf(sessionId)`, and the merged name wins.

**Part 1 (now).**
- [x] A card click opens its workspace at its last active tab instead of the session's own tab
  (`Sidebar.tsx:254-258`), as Ctrl+1–9 already does. A session without tabs opens its own tab.
- [x] **Failing tests:**
  - `card_click_opens_the_workspace_at_its_last_active_tab`: a file tab was active, so the file tab shows. RED: the
    session tab shows.
  - `card_click_on_a_session_without_tabs_opens_its_own_tab`

**Part 2 (after T01 is on `main`).**
- [x] A card whose workspace has terminal tabs shows "· 1 terminal" / "· 2 terminals" (vi "· 2 terminal") after its
  time. This is Termplex's own: the reference app shows no tab count. The count is a prop computed in `Sidebar.tsx`, so
  the card's memo (`SessionCard.tsx:211`) holds.
- [x] **Failing test:** `card_counts_the_terminal_tabs_of_its_workspace`.

- [x] **Verify:** the sidebar Vitest files including `Sidebar.perf.test.tsx`, typecheck, traceability; a screenshot of a
  card with two terminals.

### Task M27-T05 (R): Sessions share a worktree

**Size:** L. **Risk:** data loss (delete and the cleanup sweep must never remove a shared worktree), public API.
**Depends:** nothing in code. It shares `model.rs` and `ui/src/ipc/fake.ts` with T01 and T01b, so it merges after them.
**Branch:** `m27/t05-shared-worktree` (being coded). The names on the merged branch win; this section is updated at merge
if they differ.
**Files:** `crates/ac-core/src/{model.rs,sessions/mod.rs,db/sessions.rs}`; after the audit
`crates/ac-core/src/{cleanup.rs,ops/disk.rs,ops/backup.rs,recovery/mod.rs}`; the core tests; generated bindings;
`ui/src/ipc/fake.ts` and `ui/src/ipc/fake.sessions.test.ts`; ARCHITECTURE; SPEC S-CW-7 and S-CW-9; this plan; ROADMAP.

**Interfaces.**

```rust
pub struct CreateSessionInput {
    // … today's fields (model.rs:609-627)
    #[serde(default)] #[ts(optional)]
    pub worktree_id: Option<String>,   // join this worktree instead of making one
}
```

**Rules.**
- With `worktree_id`, `create_inner` loads the worktree row and refuses it unless it belongs to the input's project
  (through its repo) and the same host. Then it runs no `git worktree add` and no branch naming, sets `cwd` to the
  worktree's path, and `db::sessions::insert` writes no second worktree row (today it writes one whenever the session has
  a worktree, `db/sessions.rs:147-161`).
- A joining session can still be auto-named. Joining clears `auto_branch` for every session on the worktree, so first
  messages keep the shared branch name (S-CW-9).
- Both sessions have the key `wt:<id>` (`tabs.rs:17`), so the strip shows both.
- Delete removes the worktree folder (and deletes its branch when asked) only when no other session has the same
  `worktree_id` (`sessions/mod.rs:1583-1620`); `db::sessions::delete` removes the worktree row only then
  (`db/sessions.rs:287-289`).
- The cleanup sweep (`cleanup.rs:753`, through `delete_checked`, `sessions/mod.rs:1547`) keeps a worktree another session
  still uses. Audit `ops/disk.rs:425-437`, `ops/backup.rs:578-586` and `recovery/mod.rs:382, 449, 580`, and write the
  finding for each as a NOTE under this task.
- Team workers keep one worktree each. Session creation refuses to join a checkout used by a team worker.
- FakeApi: `sessionCreate` with `worktree_id` reuses that worktree object, and `sessionDelete` keeps it while another
  fake session uses it.
- The deleted session's own file, diff and terminal tabs go with it (the 0029 cascade; T01 ends the shells). Handing
  them to another session of the worktree is not in this plan (see "Later").

> NOTE (audit):
>
> | Path | How it handles shared worktrees |
> | --- | --- |
> | Session delete, remote or local; DB delete | Recheck references under the same reservation used by create. Only the last delete can remove the folder, checkout registration, row, or optionally the branch. |
> | Failed session create | Roll back only worktrees allocated by that create. A failed join leaves the checkout alone. |
> | Git removal of a missing folder | Remove only the selected registration. A sibling registration also missing on disk remains intact. |
> | Automatic and manual worktree cleanup | Skip shared checkouts when selecting candidates and recheck during deletion. |
> | Remote disk scan and cleanup | Protect worktree directories and their ancestors. Keep shared worktree contents and recheck after acquiring the maintenance hold. |
> | Work backups and startup backup sweep | Guard manual deletion, cancellation, and incomplete backup cleanup against overlapping local worktrees. Backup collection already deduplicates worktrees. Distro backup deletion removes archive files. |
> | WSL restore and clone | Failed import cleanup preserves overlapping local worktrees. Registered import folders and the private export artifacts retain their existing lifetimes. |
> | Session recovery and project removal | Recovery updates state and reattaches sessions. Project removal cascades all of that project's references and leaves the checkout on disk. |
> | FakeApi | Join and deletion mirror core sharing. Its cleanup skips shared worktrees. |

- [x] **Failing tests:**
  - `create_in_an_existing_worktree_runs_no_git_worktree_add`. RED: no `worktree_id`.
  - `deleting_one_of_two_sessions_keeps_the_worktree_folder_and_row`
  - `deleting_the_last_session_of_a_worktree_removes_it`
  - `a_joining_session_never_renames_the_branch`
  - `joining_a_worktree_stops_the_first_session_renaming_the_shared_branch`
  - `joining_during_first_prompt_branch_checks_cancels_the_pending_rename`
  - `create_here_refuses_a_worktree_of_another_project_or_host`
  - `team_workers_still_get_their_own_worktree`
  - `create_here_refuses_a_team_worker_worktree`
  - `both_sessions_have_the_same_workspace_key`
  - `the_cleanup_sweep_keeps_a_shared_worktree`
  - `the_cleanup_preview_skips_a_shared_worktree_under_the_inactive_rule`
  - `removes_only_the_stale_registration_when_the_worktree_parent_is_missing`
  - Fake: `fake_create_in_an_existing_worktree_shares_it`.
- [x] **Verify:** the named tests, `export_bindings`, `npm --prefix ui test -- src/ipc/fake.sessions.test.ts`,
  typecheck, traceability; clippy, fmt and the full check in CI.

### Task M27-T06a (U): "Claude here": the "+" agent rows start an agent in the open worktree

**Size:** M. **Depends:** T03, T05. Rewritten 09/12/2026 after a citation pass on the reference app (the old T06 is split:
this task is its "+" half, T06b its sidebar half).
**Files:** `ui/src/features/tabs/{NewTabMenu.tsx,NewTabMenu.test.tsx,newTabMenu.css}`, new
`ui/src/i18n/settings/here27.{en,vi}.ts`, SPEC S-SH-6, this plan, ROADMAP.

Citations: **R** = the reference app's `src/renderer/src`, **S** = its `src/shared`, **U** = `ui/src`, **C** =
`crates/ac-core/src`. Open each R/S line again before the first test; if one does not say what is written here, stop and
write `> BLOCKED:` under this task.

- **Where the agent runs.** The reference starts the agent in the open worktree and never makes a worktree (R
  `components/agent/launch-menu/use-tab-agent-menu-launch.ts:85,105`; R
  `lib/agent-session/launch/new-tab/launch-agent-in-new-tab.ts:251-259`). In a `wt:` workspace the rows call
  `api.sessionCreate({ project_id, repo_id, host_id, agent, mode, worktree_id, … })` (U `ipc/api.ts:271`, C `model.rs:615-617`,
  M27-T05) with the open worktree; the muted "new worktree" tag goes (T03's, U `features/tabs/NewTabMenu.tsx`). In a
  `dir:` workspace (a folder project) a plain create already lands here, so no `worktree_id`. In an `s:` workspace (its
  worktree row is gone) and in a team worker's workspace (the core refuses to join a worker's worktree, C
  `db/sessions.rs:205-208,219-220`) the rows keep T03's Create dialog. **Termplex's own**, as the reference has neither.
- **Rows.** Chat rows "Claude", "Codex" (installed ones), then a separator, then "Claude (CLI)", "Codex (CLI)" (R
  `components/agent/launch-menu/agent-menu-row-presentation.ts:78-83`; separator only before the first CLI row and only
  with a row above it, R `components/agent/launch-menu/AgentMenuItems.tsx:131-132,166`). A chat row creates
  `mode: "chat"`, a CLI row `mode: "terminal"` (R `use-tab-agent-menu-launch.ts:88-93`). The reference shows chat rows
  only when its chat surface is on, and defaults to the terminal (S
  `agent-launch/choices/structured-native-chat-launch-route.ts:58-64`, S `native-chat/settings/native-chat-providers.ts:
  16-18`); **Termplex's own:** chat is Termplex's default session form, so its chat rows always show.
- **Tooltips** (R `agent-menu-row-presentation.ts:66-76`, `AgentMenuItems.tsx:188`): "Bắt đầu chat với {agent}" /
  "Start a chat with {agent}" and "Chạy {agent} trong terminal mới" / "Launch {agent} in a new terminal".
- **Remote hosts.** A remote repo session must be a terminal session (C `sessions/mod.rs:581-587`). As the reference
  (R `agent-menu-row-presentation.ts:21-24,30-31`, `AgentMenuItems.tsx:133-142`), the chat rows stay, disabled, with the
  reason as their detail: "Không chat được trong WSL" / "No chat in WSL", "Không chat được qua SSH" / "No chat over SSH",
  "Không chat được trên máy này" / "No chat on this host" (a container). The CLI rows run.
- **After the click.** The menu closes; the new session's tab is added at the end of this workspace's strip and opens (R
  `launch-agent-in-new-tab.ts:302-307`), and the keyboard goes to its composer (chat) or its terminal (R
  `use-tab-agent-menu-launch.ts:138-144`). A refused create (for example `host_unreachable`) shows the core's message as a
  flash and opens nothing.

- [x] **Failing tests:**
  - `claude_here_adds_a_session_tab_to_the_open_strip`. RED: the row opens Create.
  - `the_new_session_runs_in_the_same_folder`: the fake `sessionCreate` gets `worktree_id` and `mode: "chat"`.
  - `the_cli_rows_start_terminal_sessions_in_this_worktree`
  - `the_cli_group_has_one_separator_only_with_rows_above_it`
  - `a_remote_worktree_shows_the_chat_rows_disabled_with_the_reason`
  - `a_folder_project_creates_without_a_worktree_id`
  - `a_workspace_without_a_worktree_or_of_a_worker_keeps_the_create_dialog`
  - `the_keyboard_goes_to_the_new_composer_or_terminal`
  - `the_rows_name_what_they_do_in_their_tooltips`
- [x] **Verify:** the NewTabMenu Vitest file, full Vitest, typecheck, traceability; screenshots of the "+" menu in a
  local worktree and in a WSL one, light and dark, vi and en, 1536×816.

> As built (m27/t06a-agents-here): the workspace is told apart by its key (`wt:`, `dir:`, else Create); a worktree is a
> worker's when any loaded session on it is one. The "Chạy agent" search result does what the agent's first row that runs
> does: the chat here, on another host its "(CLI)" row (R `components/agent/AgentLaunchPickerMenuRow.tsx:179-188` runs an
> entry's default surface; R `components/tab-bar/create-entry/tab-agent-launch-options.ts:103-119` builds results from the
> rows), else Create. A disabled chat row keeps its name in medium text and has no tooltip, its reason muted and normal (R
> `AgentMenuItems.tsx:133-142`); T03's muted style moved to the "no agents" row's own class `ntm-none`. The T03 test
> `the_claude_row_opens_create_with_claude_preselected` went into `a_workspace_without_a_worktree_or_of_a_worker_keeps_the_create_dialog`.
> Noted for the CEO: in the reference app an agent whose chat row shows gets no "(CLI)" row of its own (S
> `agent-launch/picker/agent-launch-picker-rows.ts:164-171`; its CLI is a button at the chat row's end, R
> `components/agent/launch-menu/TabAgentSurfaceChoiceRow.tsx:11`), and its "+" menu draws the agents through the picker,
> one row per agent (R `components/tab-bar/create-menu/TabBarNewTabMenuContent.tsx:224-229` passes `pickerInventory`, so
> R `AgentMenuItems.tsx:118-126` takes the picker branch). This task follows the plan's two groups.

### Task M27-T06c (R+U): The "+" agent rows are the reference app's agent picker

**Size:** M. **Depends:** T06a. **Owner decision 09/12/2026:** the "+" agent rows follow the reference app's picker in
0.3.0, one row per agent with a "Configure" card, instead of T06a's chat rows plus "(CLI)" rows.
**Files:** `crates/ac-core/src/{model.rs,sessions/mod.rs,sessions/terminal.rs}`, `ui/src/bindings/` (regenerated),
`ui/src/ipc/fake.ts` if its `sessionCreate` must keep the new fields, `ui/src/features/chat/AgentControls.tsx` (export
`ModelPicker` and `EffortRow` only, no behaviour change), `ui/src/features/tabs/{NewTabMenu.tsx,NewTabMenu.test.tsx,
newTabMenu.css}`, `ui/src/i18n/settings/here27.{en,vi}.ts`, SPEC S-SH-6, this plan, ROADMAP.

Citations: **R** = the reference app's `src/renderer/src`, **S** = its `src/shared`, **U** = `ui/src`, **C** =
`crates/ac-core/src`. The CEO re-read the R/S lines marked ✓ on 09/12/2026; open the others again before the first
test, and if one does not say what is written here, stop and write `> BLOCKED:` under this task.

- **Which branch the reference "+" takes.** `TabBarNewTabMenuContent.tsx:224-230` always passes `pickerInventory`, so
  R `components/agent/launch-menu/AgentMenuItems.tsx:118-126` draws `AgentLaunchPickerMenu`, not the "(CLI)" rows of
  `AgentMenuItems.tsx:127-196` that T06a copied. The picker draws one `AgentPickerMenuRow` per agent
  (R `components/agent/AgentLaunchPickerMenu.tsx:243-266`). Its search is hidden in "+" because the menu has its own
  field (`TabBarNewTabMenuContent.tsx:228`); "Blank Terminal" is not passed there (`AgentMenuItems.tsx:119-126`).
- **Rows.** One row per installed agent, with the default agent first (S `agent-launch/picker/agent-launch-picker-rows.ts:
  33-43`; ours is `settings.default_agent`, C `model.rs:871`). The row has a 14 px icon, the plain name "Claude" /
  "Codex" with no "(CLI)", and at its right end a chevron button ✓
  (R `components/agent/AgentLaunchPickerMenuRow.tsx:204-229`, R `components/agent/AgentLaunchSetupSubmenu.tsx:134-175`).
  The chevron's label is "Cấu hình {agent}" / "Configure {agent}" (R `components/agent/AgentLaunchSetupButton.tsx:107`).
  There is no heading, mark or shortcut. Our "Worktree mới…" and "Cài đặt agent…" rows stay as they are.
- **A click on a row** ✓ (R `AgentLaunchPickerMenuRow.tsx:174-192`) starts the agent in the open worktree, as T06a does.
  - The surface is the one remembered for this agent and workspace, if any, else the agent's default surface.
  - The default surface is chat when the chat can run and the "Open as" setting says chat (C `model.rs:872`, default
    Chat at `:918`), else terminal (S `agent-launch/picker/agent-launch-picker.ts:203-214`).
  - **Termplex's own:** the reference's default is the terminal (S `native-chat/settings/native-chat-providers.ts:16-18`);
    chat is Termplex's default session form, so we keep our own setting and default.
- **Remote hosts.** On WSL, SSH or a container the chat cannot run (C `sessions/mod.rs:581-587`). The agent has only the
  terminal surface, so a click starts the terminal and the row is enabled. When "Open as" says chat, the row also shows
  T06a's muted reason ("Không chat được trong WSL" / "No chat in WSL" and the others) ✓
  (R `AgentLaunchPickerMenuRow.tsx:222-225`). In the card, "Chạy chat" is disabled with the reason as its description.
- **Workspaces where the agent does not start here** (`s:`, a team worker's): the row opens Create as in T06a and has no
  chevron. **Termplex's own**, as in T06a.
- **The card** (the reference's setup submenu) ✓ (R `AgentLaunchSetupSubmenu.tsx`).
  - **How it opens:**
    - The pointer moving over the chevron opens it without taking the keyboard (`:146-151`). Hovering the name does
      not open it.
    - A click on the chevron opens it and puts the keyboard in its search (`:153-157`).
    - ArrowRight on the row or on the chevron does the same (`:126-131,160-162`).
  - **How it closes:**
    - ArrowLeft goes back to the row (`:227-244`), except inside a text field.
    - Esc closes only the card and gives the keyboard to the chevron (`:245-250`).
    - An open card closes when another row's card opens.
  - **Size and place.** 416 px wide, at most the window less 16 px, as tall as the room allows (`:185`). It sits beside
    the row on the side with room, flipped when needed, 8 px from the window edge (`:34-55,178-184`).
  - **It is drawn inside the menu's root**, because a press outside the root closes the whole menu
    (U `ui/Menu.tsx:148-152`). Esc must close the card before it closes the menu (the menu's Esc is a capture handler on
    the document, U `ui/Menu.tsx:141-146`).
  - **Contents, top to bottom** (R `components/agent/AgentLaunchSetupPanel.tsx:248-409`):
    - our composer model menu, reused: `ModelPicker` with its search, model list, "more models" fold and `EffortRow`
      (U `features/chat/AgentControls.tsx:29-184`);
    - the list from `api.agentModels(agent)` (U `ipc/api.ts:508`);
    - the current model checked; picking a model keeps the effort only when the model supports it (the same rule as
      `ModelChips.pickModel`, `AgentControls.tsx:230-234`);
    - Fast and Ultracode are hidden (`EffortRow` gets `null` for both). **Termplex's own:** Fast lives with a running
      session (C `sessions/mod.rs:68`) and Ultracode is a chat flag (C `agents/claude.rs:733-736`); both stay in the
      composer;
    - then a row of two buttons ✓ (R `components/agent/AgentLaunchSetupFooter.tsx:51-90,160-172`;
      S `agent-launch/picker/agent-launch-picker.ts:179-184`):
      - "Chạy chat" / "Launch chat" and "Chạy terminal" / "Launch terminal";
      - the non-default one first, outline, with a Ctrl ↵ hint;
      - the default one last, filled, with a ↵ hint.
  - **Keys inside** ✓ (R `AgentLaunchSetupPanel.tsx:224-275`):
    - Enter in the search starts the default surface. So does Enter on the highlighted model when it is already the
      current one.
    - Enter on another model only picks it.
    - Ctrl+Enter starts the other surface.
  - **Memory.** What the card chose (model, effort, the surface last launched) is remembered per workspace and agent for
    the life of the window, in a module-level map, not in Settings (R `components/native-chat/drafts/
    native-chat-launch-draft-source.ts:18-23,56-59`). A row click then uses it (R `AgentLaunchPickerMenuRow.tsx:179-188`).
- **The search result "Chạy agent"** does what the row does.
- **Model and effort reach the session (core).**
  - Add optional `model` and `effort` to `CreateSessionInput` (C `model.rs:609-630`, `#[serde(default)]`,
    `#[ts(optional)]`), and use them before the Settings defaults (C `sessions/mod.rs:876-877`).
  - A chat session already starts with its model and effort.
  - A terminal session does not today. `terminal_command` (C `sessions/terminal.rs:1249-1268`, called at `:4249`) gains
    the session's model and effort, spelled as the reference spells them (S `agent-session/options/catalog-providers/
    agent-session-option-catalog-claude-codex.ts`):
    - Claude: `--model <m>` (`:131-139`) and `--effort <e>` (`:42-50`);
    - Codex: `-m <m>` (`:238-247`) and `-c model_reasoning_effort=<e>` (`:185-190`);
    - nothing for the plain shell;
    - effort `ultracode` becomes `xhigh` (C `agents/claude.rs:733-736`);
    - no effort without a model (S `agent-launch/choices/agent-launch-model-preferences.ts:48-50`).
  - So a model chosen in Settings now reaches terminal sessions too, as it does chat sessions.

- [x] **Failing tests (Rust):**
  - `create_input_model_and_effort_win_over_settings`
  - `terminal_command_passes_model_and_effort_per_agent` (Claude, Codex, plain shell, none set, effort without a
    model, ultracode; CEO review: unsafe words dropped, `opus[1m]` and `openai/gpt-oss:20b` kept)
  - `remote_terminal_passes_model_and_effort` (CEO review: WSL host, Claude and Codex, with and without resume)
- [x] **Failing tests (Vitest, `NewTabMenu.test.tsx`):**
  - `one_row_per_agent_without_cli_rows`
  - `the_default_agent_comes_first`
  - `a_row_click_starts_the_open_as_surface_here`
  - `a_remote_worktree_row_starts_the_terminal_and_shows_why_no_chat`
  - `the_chevron_opens_the_card_on_hover_click_and_arrow_right`
  - `arrow_left_and_esc_close_only_the_card`
  - `enter_launches_the_default_surface_and_ctrl_enter_the_other`
  - `the_card_sends_model_and_effort_to_session_create`
  - `the_card_choice_is_remembered_for_the_next_row_click`
  - `a_workspace_without_a_worktree_keeps_the_create_dialog_and_no_chevron`
- [x] **Verify:**
  - the two Rust tests;
  - `cargo test -p ac-core --all-features` (lib), clippy and fmt, `export_bindings`;
  - the NewTabMenu Vitest file, the full Vitest run, typecheck and traceability;
  - screenshots of the "+" menu with the card open in a local worktree and in a WSL one, light and dark, vi and en,
    1536×816.

> As built (m27/t06c-agent-picker):
> - Core: when the input names a model or an effort, the effort is the input's (none: the model's own), so a model the
>   card picked never runs with the Settings effort of another model; with neither, both Settings defaults stay.
> - Terminal: one helper, `model_words` (C `sessions/terminal.rs`), spells the model and effort for `terminal_command`
>   and for `remote_words`, so WSL, SSH and container terminals get them too (CEO review, round 1). They come right
>   after the program and before the resume words (`codex -m <m> -c model_reasoning_effort=<e> resume <id>`,
>   `claude --model <m> --effort <e> --resume <id>`). The words become CLI options and, on a remote host, shell words:
>   a model that is empty, starts with `-` or holds anything but `A-Za-z0-9._:/[]@+-` is dropped with its effort, and
>   an effort that is not all `a-z` (after Ultracode becomes xhigh) is dropped. Test:
>   `remote_terminal_passes_model_and_effort`.
> - The card starts from the remembered choice, else from Settings' default model and effort of the agent. It shows
>   "Đang tải model…" until `agentModels` answers; a failure flashes. The reference footer's first-prompt box
>   (R `AgentLaunchSetupFooter.tsx:141-161`) is not in this plan and was not copied.
> - On a remote host the card keeps "Chạy chat", disabled with the reason, first; "Chạy terminal" is last and filled
>   (the reference drops the chat button there: its surfaces have no chat, S `agent-launch-picker.ts:205-213`).
> - A row and its chevron are two buttons side by side in `.ntm-agent` (a button cannot hold one), and the card is drawn
>   in that wrapper, inside the menu's root. The card is `role="dialog"` because it holds form fields (U `ui/Menu.tsx:50`),
>   so the chevron says `aria-haspopup="dialog"`. T06a's row tooltips stay and name the surface a click starts.
> - NewTabMenu imports `features/chat/toolbar.css` for the picker's styles; `here27.cli` is gone. The T06a tests for
>   the "(CLI)" rows were replaced by this task's; `a_workspace_without_a_worktree_or_of_a_worker_keeps_the_create_dialog`
>   became `a_workspace_without_a_worktree_keeps_the_create_dialog_and_no_chevron`.

### Task M27-T06b (U): A worktree with several agents is one sidebar card, as the reference app

**Size:** M–L. **Depends:** T06a. **Owner decision 09/12/2026:** as the reference app (one card per worktree with an agents pill),
in 0.3.0.
**Files:** new `ui/src/features/sidebar/{worktreeGroups.ts,worktreeGroups.test.ts,WorktreeCard.tsx,WorktreeCard.test.tsx}`,
`ui/src/features/sidebar/{Sidebar.tsx,SessionCard.tsx,cards.css,DeleteSessionDialog.tsx,status.ts}` and their tests,
`ui/src/app/sessionKeys.ts` if the card keys need it, new `ui/src/i18n/settings/wtcard27.{en,vi}.ts`, SPEC S-SB-5, S-SB-6,
S-SB-7, this plan, ROADMAP.

**Interfaces.**

```ts
// ui/src/features/sidebar/worktreeGroups.ts (pure; T13 grows it into buildWorktreeGroups)
export type SidebarEntry =
  | { kind: "session"; session: Session }
  | { kind: "worktree"; worktreeId: string; sessions: Session[]; mark: StatusVisual };
/** Sessions that share a worktree become one entry, oldest session first; a worktree with one session stays a session entry. */
export function groupSessionsByWorktree(sessions: Session[]): SidebarEntry[];
```

- **One card per worktree.** The reference lists one card per worktree in every grouping (S `sidebar-list/row-types.ts:
  10,55-61`). Here a worktree used by two or more loaded sessions is one card, in every grouping (project, status,
  none); a worktree with one session keeps today's session card. Before coding, open the reference card's identity and
  title rendering (start at R `components/sidebar/workspace-card/identity/worktree-branch-display.ts:6-8`) and write in
  this task, with file:line, what the card's title, second line and right side show; then match it with our card's
  sizes. Pinning stays per session: a pinned session of a shared worktree shows alone under "Đã ghim", as today.
  - **Read on 09/12/2026 (T06b).** The classic card is drawn from R `components/sidebar/workspace-card/template/
    default-workspace-card.json`. Left: the status lane (`:276-280`). **Title** (first line): the workspace's name, a name
    the user set first, else a linked issue or review title, else the stored name (R `.../identity/
    worktree-card-title-display.ts:41-75`), 13 px on a 20 px line (R `.../template/card-identity-parts.tsx:83`), bold while
    anything the card speaks for is unread (`card-identity-parts.tsx:74-75`). **Second line**: the branch with `refs/heads/`
    dropped (R `.../identity/worktree-branch-display.ts:6-8`, `.../review/worktree-card-pr-derivation.ts:29`), on the classic
    card only (`default-workspace-card.json:19,218-222`), 11 px muted, one line with an ellipsis (R
    `components/ui/truncated-sidebar-label.tsx:28`). **Right side**: no time; the classic card puts its linked-item and port
    icons at the right end of the second line (`default-workspace-card.json:33,231-254`); the first line's right end holds
    only the compact layout's star and the delete quick action (`:164-179`). The agents pill comes after both lines
    (`:304-308`).
  - **Ours** is the card of the worktree's first session (U `features/sidebar/SessionCard.tsx:180-208`): a worktree has no
    name here, so the title is that session's, 13 px on 18 px (U `features/sidebar/cards.css:35`); the second line is the
    branch's last part, 11 px muted monospace (`cards.css:37-38`), hidden while it repeats the title (Termplex's own,
    `SessionCard.tsx:115`); the right side keeps our time (S-UX-14), the newest of the agents, 11 px (`cards.css:25`). The
    card is 28 px, 44 px with a second line (`cards.css:9,30`). (CEO re-read 09/12/2026). The reference has three card styles, classic, v1 and v2 (R
  `store/appearance/worktree-card-style.ts:4-48`). The pill below belongs to its classic and v1 cards: only v2 passes
  `newCardStyle` (R `components/sidebar/workspace-card/template/card-activity-parts.tsx:63-70`), and the pill needs it off
  (R `components/sidebar/workspace-card/activity/WorktreeCardAgents.tsx:169`). A new profile starts on v2 "Minimal"
  (S `settings/default-experimental-settings.ts:11-12`), which folds the agents behind a row of agent icons on its second
  line instead (R `.../activity/WorktreeCardAgentMarkStack.tsx:346-408`). Termplex's card has the classic shape, a state
  glyph at the left (U `features/sidebar/SessionCard.tsx:169-187`), so this task copies the classic pill; the v2 card is
  under "Later".
- **The agents pill** (R `.../activity/worktree-card-compact-agents.tsx`, `CompactAgentSummaryButton`; through
  `.../activity/worktree-card-agent-keyed-summary.tsx:53-65`). It shows with two or more agents
  (`WorktreeCardAgents.tsx:169`), in the default compact display (S `agent-status/presentation/agent-activity-display-mode.ts:3`).
  - One button under the card's title row: 24 px high, 4 px side padding, 4 px gaps, 11 px muted text, a small radius.
    Collapsed, it has a 1 px border and a faint fill and sits 2 px lower (`translate-y-0.5`).
  - **Collapsed**, it shows up to 3 groups, one per state. Each group is the state's mark, the group's agent icons and
    "+N" for icons over the cap. The icons are 13 px and overlap by 2 px (R `components/IconStack.tsx`). Then comes "+N"
    for the agents in groups past 3, then a chevron pointing right.
  - **Expanded**, it shows "{count} agent" (vi) / "{count} agents" (en, "1 agent" singular)
    (`worktree-card-agent-keyed-summary.tsx:58-61`), and the chevron points down.
  - Its label is "Mở rộng …" / "Expand …" followed by the agents and their states, or "Thu gọn …" / "Collapse …".
  - A click, Enter or Space toggles it and never opens the card (it stops the event).
  - The rows open with a 180 ms height grid and a fade (R `assets/main.css:3362-3370,3487-3505`), with no motion under
    reduced motion (`:3591-3599`). Use our motion tokens.
  - The open state is window memory, kept per worktree and reset on reload
    (`.../activity/worktree-card-agents-expansion-state.ts:23-25,53-67`).
  - **Termplex's own:** a group's mark is our `StateGlyph` (a shape, never colour alone, S-GL-7), not a coloured dot.
  - Our card is one `<button>` today (U `SessionCard.tsx:111`). The pill must not sit inside it, so the worktree card is a
    container holding the card button and the pill side by side in the tree.
- **Agent rows.** 24 px high, 4 px at each side, 11 px text, 4 px between icon and text, 2 px between rows (R
  `.../activity/worktree-card-compact-agent-row.tsx:319-331`, `WorktreeCardAgents.tsx:173`); a 10 px state dot (R
  `components/agent/status/AgentStateDot.tsx:104-106`) and a 13 px agent icon (R `worktree-card-compact-agent-row.tsx:
  289`); oldest first (R `.../activity/worktree-agent-row-order.ts:17-23`). A needs-you row is bold and bright until it
  is seen (R `worktree-card-compact-agent-row.tsx:205-207`). A row shows the session's title, then a muted " - " and its
  state word, and the time at its right end (R `worktree-card-compact-agent-row.tsx:193-235`).
- **Clicks.** The card opens the worktree's workspace at its last tab (`openSessionWorkspace`, U `app/sessionKeys.ts:56-62`;
  R `.../controller/use-worktree-card-activation-actions.ts:87-100`). An agent row opens that session's own tab and does
  not also run the card's click (R `worktree-card-compact-agent-row.tsx:183-191`,
  `.../activity/use-worktree-agent-activation.ts:55-67,97-108`). Not in this task: the reference's pane flash.
- **The card's state** rolls up its agents: needs you > failed > working > done > idle (S
  `worktree/row-display/worktree-status-rollup.ts:71-105`, which ranks permission, waiting and blocked first). Termplex's "needs you" also covers an unseen finished turn and a lost
  host (U `features/sidebar/status.ts:20-23`): **Termplex's own**, kept. Group by Status files the card under its rolled-up
  state.
- **Keys and counts.** Ctrl 1–9 and the card arrows keep counting sessions once (U `app/sessionKeys.ts:12,64-68,86-108`):
  a worktree card is one stop for the arrows, its agent rows are reached with Tab; Ctrl n opens the worktree card's
  workspace. The project's "show 10" limit (U `features/sidebar/Sidebar.tsx:40,416-418`) counts a worktree card once.
- **Delete.** The reference deletes whole workspaces only (R
  `components/sidebar/workspace-actions/deletion/delete-worktree-dialog-copy.ts:103-104,177`). **Termplex's own:** a
  session of a shared worktree is deleted from its agent row's menu; the dialog says "Worktree vẫn được giữ lại" / "The
  worktree stays" and has no branch checkbox, also in the bulk dialog (U `features/sidebar/DeleteSessionDialog.tsx:69-121`).
  The window decides from the sessions it has loaded; the core keeps a worktree any other session uses
  (C `db/sessions.rs:224-235`), so a wrong guess can only say less than happens, never lose a folder.

- [x] **Failing tests:**
  - `two_sessions_of_one_worktree_are_one_card` (and in Group by Status and None)
  - `a_worktree_with_one_session_keeps_its_session_card`
  - `the_card_shows_an_agents_pill_collapsed_with_one_dot_each`
  - `the_pill_shows_and_hides_the_agent_rows_oldest_first`
  - `the_card_opens_the_workspace_at_its_last_tab`
  - `an_agent_row_opens_its_own_tab_only`
  - `the_card_state_rolls_up_needs_you_first`
  - `ctrl_digits_and_the_arrows_count_a_worktree_card_once`
  - `deleting_an_agent_of_a_shared_worktree_says_the_worktree_stays` (single and bulk)
  - `a_pinned_session_of_a_shared_worktree_shows_alone_under_pinned`
- [x] **Verify:** the sidebar Vitest files including `Sidebar.perf.test.tsx`, full Vitest, typecheck, traceability;
  screenshots of a sidebar with Claude and Codex in one worktree, pill closed and open, light and dark, vi and en,
  1536×816 and 960×816.

> **As built (09/12/2026).** The tests are in `worktreeGroups.test.ts` (the pure grouping and rollup) and
> `WorktreeCard.test.tsx` (the sidebar). The worktree card is `WorktreeCard.tsx`: the first session's `SessionCard` with a
> `rollup` prop (`SessionCard.tsx:38,82`), then the pill and the rows; the open state is a small store,
> `useAgentLists` (`WorktreeCard.tsx:18-30`). Differences from the text above, each with its reason:
> - **Group by Status** groups by the work status, which is per session and set by the user, not by the agent state, so
>   "its rolled-up state" has no heading to go under. The card goes under its first session's work status, the session
>   whose title and menu it shows (`Sidebar.tsx:346-353`).
> - **The card's button is its first session's**: its right-click menu, Ctrl-click selection, F2 and Delete act on that
>   session; the other agents are reached from their rows. Worktree menus are T16's.
> - **Agent icons are 12 px**, not 13: `Icon` has no 13 px size (U `ui/Icon.tsx:76`). The open pill's "N agents" is regular
>   weight, not 500: the chrome never uses 500 (U `app/P3Shell.test.tsx:84-87`).
> - **Motion**: `--dur-enter` (200 ms) and `--ease-out`, not 180 ms on the reference's curve; reduced motion is the global
>   rule (U `styles/base.css:110-115`). The group chip and icon circle fills are `--sidebar` at 70 %, which keeps them off
>   the wallpaper's surface list (U `features/background/background.surfaces.test.ts:17-27`).
> - **Added:** Ctrl Shift ↑/↓ from an agent drawn only as a row goes on from its card (`app/sessionKeys.ts:41-45`), and
>   "Show in sidebar" on such an agent opens the card's rows and focuses its row (`Sidebar.tsx:255-283`, as the
>   reference's `expandWorktreeAgentList`, R `.../activity/worktree-card-agents-expansion-state.ts:71-80`).
> - **Tests outside the list** whose fixtures cloned one session into several, all in one worktree, now give each clone a
>   worktree of its own, as the core does (`Sidebar.team.test.tsx`, `team/StopLeadDialog.test.tsx`); the tabs tests that put
>   every session in one worktree find the session's row (`tabs/TabMenu.test.tsx`, `app/App.tabs.test.tsx`).
> - **Preview:** `?scenario=worktree-card` adds a Codex session to the worktree of "Tối ưu truy vấn" (`ipc/preview.ts`).

---

### Task M27-T08b (R+U): A terminal tab in a WSL worktree

**Size:** M. **Depends:** T02. **Release:** 0.3.0 (owner decision 09/12/2026: WSL first; it goes before T03).
**Files:** `crates/ac-core/src/hosts/exec.rs`, `crates/ac-core/src/sessions/terminal.rs` (`attach_tab`),
`crates/ac-core/src/tabs.rs` (`open` refusal), `crates/ac-core/src/pty.rs` (`runs_work`), `crates/ac-core/src/lib.rs`
(only if `term_running_work` needs the program), `ui/src/features/terminal/TerminalView.tsx` or the terminal tab view
(the stopped-distro panel), `ui/src/ipc/fake.ts`, new `ui/src/i18n/settings/wsl27.{en,vi}.ts`, the tests beside them,
SPEC S-SH-4 and S-TM-2, this plan, ROADMAP.

**Interfaces.**

```rust
// crates/ac-core/src/hosts/exec.rs: the argv of an interactive login shell in a WSL folder, built like host_argv
// (no user text in any script; `cwd` is only `$1` of the constant CWD_GUARD, exec.rs:30). Refuses a host that is not WSL.
pub fn wsl_terminal_argv(host: &Host, cwd: &str) -> Result<(PathBuf, Vec<OsString>)>;
```

No new IPC command: `term_open`, `term_write`, `term_resize`, `term_running_work` and the existing `wslStart`
(`ui/src/ipc/api.ts:133`, core `ops/wsl.rs:794`) are enough.

Citations: **R** = the reference app's `src`, **C** = `crates/ac-core/src`, **U** = `ui/src`. Open each R line again before
the first test; if one does not say what is written here, stop and write `> BLOCKED:` under this task.

- **What changes.** Today a terminal tab of a session on any other host is refused, before a row is written (C
  `tabs.rs:222-226`) and at attach (C `sessions/terminal.rs:3459-3461`), with "Chỉ thực hiện được thao tác này trên máy
  hiện tại" (`error.code.local_host_required`). After: a session on a **WSL** host (`host_id` `wsl:<distro>`, C
  `model.rs:262-280`) gets terminal tabs like a local one. SSH and Docker stay refused with the same text.
- **The shell, as the reference app.** A worktree in WSL runs its terminal through `wsl.exe` (R
  `main/providers/local-pty/local-pty-launch-plan.ts:116,228`) with `-d <distro> --exec sh -c <setup>` (R
  `shared/shell/wsl/wsl-login-shell-command.ts:8-19`; `--exec` keeps the guest argv as it is). The setup changes to the
  worktree folder and then runs the user's **login shell**: the shell from `getent passwd`, else `$SHELL`, else `/bin/sh`,
  started with `-l` (R `wsl-login-shell-command.ts:55-64,110`; R `main/providers/shell-launch/windows/shell-args.ts:
  110-121`). Termplex builds it with its own guard instead of the reference's quoted `cd`: `wsl.exe -d <distro> --exec sh -c
  <CWD_GUARD> sh <cwd> sh -c <LOGIN_SHELL>`, both scripts constants (C `hosts/exec.rs:25-30,100-131`). The session's
  `cwd` is already a Linux path, `<work_root>/ac-wt-<id>` (C `sessions/terminal.rs:680`). The PTY's own folder is the
  Windows temp folder, as the session terminals do (C `sessions/terminal.rs:2846-2858`). A missing folder ends with exit
  code 97 and the tab shows the existing "Terminal exited" state with that code. Not in this task: the reference's
  history file, shell-ready wrappers and `PATH` addition (R `shell-args.ts:113-116`), and tmux: the reference runs a plain
  login shell, and so does this.
- **A stopped distro.** Termplex never starts a stopped distro by itself (C `recovery/mod.rs:655-664`, `wsl_ready`).
  So when the distro is not running, `term_open` refuses before spawning (`ErrorCode::RemoteTerminalRefused`) and the
  tab's view shows a panel instead of a terminal: "Distro <name> đang tắt, nên Termplex chưa mở terminal này." /
  "The WSL distro <name> is stopped, so Termplex didn't start this terminal." with a button "Khởi động distro" / "Start
  distro" that calls `wslStart(<name>)` and then attaches again. The reference words the same hold (R
  `shared/remote-runtime/wsl-hosts/wsl-distro-stopped-hold.ts:7-45`) for restores only and boots the distro when the user
  opens a terminal; **Termplex's own:** it asks for one click in both cases, because the app never boots a distro
  unasked (C `recovery/mod.rs:655`).
- **Closing.** The Windows job cannot see work inside the distro, so the reference never calls a WSL terminal idle:
  it skips the job census for WSL (R `main/daemon/terminal-host/terminal-host-process-inspection.ts:163-178`) and asks
  unless the shell has exited (R `renderer/src/components/terminal-pane/layout/close/use-terminal-pane-close-actions.ts:
  181-220`). Same here: `runs_work` is true for a live PTY whose program is `wsl.exe`, so closing a live WSL terminal
  tab always asks "Dừng lệnh đang chạy?" unless the Settings › Chung switch is off (T02).
- **Look.** The tab is "Terminal n" with the terminal glyph, like a local one; the reference has no distro badge (R
  `renderer/src/store/terminals/tabs/creation/terminal-tab-draft.ts:70`). The tab's tooltip adds the host: "Terminal n ·
  Ubuntu" (the host's name, as the sidebar card shows it). Ctrl+T in a WSL workspace opens one, in the session's
  folder.
- **FakeApi.** `wsl:*` sessions get terminal tabs; `ssh:*` and `docker:*` are still refused (U `ipc/fake.ts:1820,1862`).
  A fake distro can be marked stopped so the panel and its button can be tested and shot.
- **Never** run `wsl.exe` against a real distro in a test: the machine's distros belong to its owner. Spawn tests use
  a stub program in place of `wsl.exe` (as `tmux_capture_refuses_a_stopped_distro` does with `cmd.exe /C echo`, C
  `sessions/terminal.rs:6575,6638-6651`) or check the argv only.

- [x] **Failing tests:**
  - `wsl_terminal_argv_runs_the_login_shell_in_the_folder` (exact argv; `-d`, `--exec`, the two constant scripts,
    `$1` = the folder)
  - `wsl_terminal_argv_keeps_odd_folders_as_one_word` (a space, a `'`, a `$`, a `;` in the folder: still one argv word,
    never inside a script)
  - `wsl_terminal_argv_refuses_a_relative_folder_a_dash_and_other_hosts`
  - `a_terminal_tab_of_a_wsl_session_opens` (replaces the WSL case of `a_terminal_tab_of_a_remote_session_is_refused`,
    C `tabs.rs:857-865`, whose SSH and Docker cases stay)
  - `a_stopped_distro_starts_no_shell` (a pretend `read_running`; nothing spawns)
  - `a_wsl_terminal_always_runs_work_while_alive` (`runs_work` with a stub program named `wsl.exe`)
  - UI: `ctrl_t_in_a_wsl_workspace_opens_a_terminal_tab`, `a_stopped_distro_shows_the_start_panel_and_start_attaches`,
    `closing_a_live_wsl_terminal_asks`, `a_terminal_tab_of_an_ssh_session_is_still_refused`,
    `the_tooltip_names_the_host`
- [x] **Verify:** the named tests, `cargo test -p ac-core --all-features` (the hosts, tabs and terminal tests), clippy,
  fmt, typecheck, full Vitest, traceability; screenshots at 1536×816 DPR 1.25 on the fake API: a WSL terminal tab, the
  stopped-distro panel, light and dark, vi and en. The owner checks a real Ubuntu terminal tab in the smoke test (M22-T04).

> As built (m27/t08b-wsl-terminal-tabs):
> - The login shell falls back as the reference app's does (R `wsl-login-shell-command.ts:59-64`): the passwd entry's
>   shell, else `${SHELL:-/bin/bash}`, else `/bin/sh`, so bash stands between `$SHELL` and sh. One line, `;`-joined, in
>   `LOGIN_SHELL` (`hosts/exec.rs`). The argv for the folder `/home/demo/work/ac-wt-0190a2b4` on Ubuntu is
>   `wsl.exe -d Ubuntu --exec sh -c <CWD_GUARD> sh /home/demo/work/ac-wt-0190a2b4 sh -c <LOGIN_SHELL>`; the PTY starts
>   `wsl.exe` by its full path (`proc::resolve_program`), in the Windows temp folder, with no extra environment.
> - A WSL session's tab ignores the tab's own `shell`, as the reference app does for a WSL worktree (R
>   `local-pty-launch-plan.ts:116`). A WSL host that is turned off in Settings › Máy is refused at attach like SSH
>   (`local_host_required`), as a session terminal refuses a disabled host.
> - The distro check (`wsl_ready`, the `wsl.exe -l -q --running` read) runs only when a shell has to start, after the argv
>   is built; an attach to a running shell reads nothing. `TerminalRuntime::attach_tab_on` takes the reader, for the test. The start
>   holds the host's maintenance permit (S-UB-8), so no shell starts in a distro that a stop or a reboot holds.
> - The stopped-distro panel is the "Terminal exited" card (`term-exit`, no new CSS) with `role="status"`, shown instead of
>   the open-failed line and with no toast; Start calls `wslStart`, then attaches again, whatever the start answered (a
>   failed start is a toast, and a distro still stopped brings the panel back).
> - The tooltip names the host by `Host.name` (the sidebar card adds the id only when two hosts share a name).
> - `a_terminal_tab_of_an_ssh_session_is_still_refused` is a guard of behaviour that does not change: it passes before and
>   after. `a_terminal_tab_of_a_remote_session_is_refused` (core) had only the WSL case; it now holds an SSH and a Docker one.
> - Outside the file list: `ui/src/i18n/i18n.test.ts` (the vi rule for "khởi động" allows `wsl27.start`: a distro boots, as
>   the other distro-start strings), `ui/src/ipc/fake.tabs.test.ts` (it asserted the WSL refusal),
>   `docs/product/TRACEABILITY.md` (regenerated) and `docs/architecture/ARCHITECTURE.md` (§23 said every other host was
>   refused).

## Tasks — after 0.3.0

### Task M27-T07 (R): The repo's main checkout is a workspace (core)

**Size:** M. **Risk:** database migration, public API, safety (an agent there works on the default branch).
**Depends:** T01, T05 (it shares `tabs.rs` and the schema pin with T01, and the create path with T05).
**Files:** `crates/ac-core/src/{model.rs,tabs.rs,sessions/mod.rs,db/sessions.rs}`, new
`crates/ac-core/src/db/migrations/00NN_main_checkout.sql` (NN taken at merge; 0031 if nothing lands first),
`crates/ac-core/src/db/mod.rs`, `crates/ac-core/tests/core_open.rs`, generated bindings, `ui/src/ipc/fake.ts` and
`ui/src/ipc/fake.sessions.test.ts`, ARCHITECTURE, SPEC S-CW-11 (new) and S-SH-4, this plan, ROADMAP.

**Interfaces.**

```rust
pub struct CreateSessionInput {
    // … with T05's worktree_id
    #[serde(default)] #[ts(optional)]
    pub main_checkout: Option<bool>,   // run in the repo's own folder; needs repo_id; refused with worktree_id
}
pub struct Session {
    // … today's fields
    #[serde(default)] #[ts(optional)]
    pub main_repo_id: Option<String>,  // set for a main-checkout session
}
```

```sql
ALTER TABLE sessions ADD COLUMN main_repo_id TEXT REFERENCES repos(id) ON DELETE SET NULL;
```

- `KEYS` gains `WHEN s.main_repo_id IS NOT NULL THEN 'main:' || s.main_repo_id || '@' || s.host_id`, after the `wt:` case.
  A repo session with no worktree and no main repo stays `s:<session>`.
- The session's `cwd` becomes `COALESCE(w.path, r.path, p.root_path)` with `r` the main repo (`db/sessions.rs:17`).
- Create with `main_checkout`: this computer only; no `git worktree add`, no branch naming, no setup script;
  `auto_branch` stays NULL.
- Delete never removes the repo folder and never deletes its branch. The cleanup sweep never picks it.

- [ ] **Failing tests:**
  - `create_in_the_main_checkout_has_no_worktree_and_cwd_is_the_repo`. RED: no `main_checkout`.
  - `main_checkout_sessions_of_one_repo_share_the_workspace_key_main`
  - `deleting_a_main_checkout_session_never_touches_the_repo_folder_or_branch`
  - `main_checkout_needs_a_repo_and_this_computer`
  - `a_main_checkout_session_never_renames_the_branch`
  - `upgrade_keeps_every_session_and_none_is_a_main_checkout`
  - Fake: `fake_main_checkout_session_runs_in_the_repo_folder`.
- [ ] **Verify:** the named tests, `export_bindings`, the fake test, typecheck; full check in CI.

### Task M27-T07b (U): "Open main checkout"

**Size:** S. **Depends:** T06, T07.
**Files:** `ui/src/features/sidebar/ProjectMenu.tsx` and its test, `ui/src/features/tabs/{NewTabMenu.tsx,NewTabMenu.test.tsx}`,
new `ui/src/i18n/settings/main27.{en,vi}.ts`, SPEC S-SB-7, this plan, ROADMAP.

- [ ] The project menu gets "Open main checkout" / "Mở thư mục chính", one item per repo (named with the repo when the
  project has several). It opens the workspace of the repo's main-checkout session on this computer, or, when there is
  none, creates a Blank terminal session there (`agent: "blank"`, `mode: "terminal"`, `main_checkout: true`) and opens it.
- [ ] In a `main:` workspace the "+" agent rows create with `main_checkout: true` and the same repo.
- [ ] **Failing tests:**
  - `open_main_checkout_creates_a_shell_session_in_the_repo_folder_once`. RED: no item.
  - `open_main_checkout_again_opens_the_same_workspace`
  - `a_project_with_two_repos_offers_one_item_per_repo`
  - `claude_here_in_the_main_checkout_creates_with_main_checkout_true`
- [ ] **Verify:** the ProjectMenu and NewTabMenu Vitest files, typecheck, traceability; screenshots.

### Task M27-T08 (R+U): Shell choice

**Size:** S–M. **Depends:** T07b (shares `NewTabMenu.tsx` and `ui/src/ipc/fake.ts`).
**Files:** `crates/ac-core/src/settings_blocks/terminal.rs`, `crates/ac-core/src/sessions/hooks/spawn.rs`,
`crates/ac-core/src/sessions/terminal.rs` (the tab's spawn reads `tab.shell`), generated bindings, `ui/src/ipc/fake.ts`,
`ui/src/features/tabs/{NewTabMenu.tsx,NewTabMenu.test.tsx}`, `ui/src/features/settings/panes/terminal/index.tsx` and its
test, new `ui/src/i18n/settings/shell27.{en,vi}.ts`, SPEC S-SE-3 and S-SH-6, this plan, ROADMAP.

**Interfaces.**

```rust
pub enum ShellChoice { Auto, WindowsPowerShell, PowerShell7, Cmd, GitBash, Wsl, Custom(String) }   // TS kind "wsl"
pub struct AvailableShells { pub windows_powershell: bool, pub powershell7: bool, pub git_bash: bool, pub cmd: bool,
                             pub wsl: bool }   // wsl: wsl.exe is found
```

- [ ] `resolve_shell` handles `Wsl` (`wsl.exe`, started in the session folder). The spawn of a terminal tab uses
  `tab.shell` when set, else the setting.
- [ ] The create row of "+" shows one "New terminal: <shell>" / "Terminal mới: <shell>" per installed shell: PowerShell,
  Command Prompt, Git Bash, WSL, with the default-shell setting's shell moved first, and that first one holds Ctrl+T. This
  is the reference app's order. Labels reuse `settings.t.powerShell` and `settings.t.shell.*`.
- [ ] Settings › Terminal › Shell offers WSL, disabled with the existing "missing" hint when not found.
- [ ] **Failing tests:**
  - `new_terminal_rows_list_installed_shells_default_first`. RED: one "New terminal" icon.
  - `a_terminal_tab_starts_the_shell_it_was_opened_with` (core)
  - `the_shell_is_kept_across_a_restart` (core)
  - `wsl_is_offered_only_when_found`
  - `settings_terminal_offers_wsl`
- [ ] **Verify:** the named tests, `export_bindings`, the Vitest files, typecheck, traceability; a screenshot of the
  create row with four shells.

### Task M27-T09 (L+U): Sidebar mock and spec, for the owner's OK (the old T00)

**Depends:** T06, T07b. **Gate:** T13–T17 start only after the owner's OK, recorded under this task.
**Files:** `docs/product/SPEC.md` (Appendix A, as amended below), `docs/design/identity/mac/worktree-sidebar.html` and its
PNGs, `docs/design/GLOSSARY.md`, this plan, ROADMAP.

- [ ] **Step 1:** redraw the 03/12/2026 draft (seven pictures, Appendix A) for the new model:
  - an agent row opens that agent's tab (owner decision 3);
  - the card's "+" is the "+" menu of T06, so there is no "Stage B";
  - the home card is the main-checkout workspace of T07;
  - the rolled-up mark ranks needs-you first;
  - a card shows its terminal count (T04).
- [ ] **Step 2:** show the owner the pictures at 1536×816 (dark and light, vi and en, the discovered line closed and
  open, the 960 px rail). Record the answer under this task.
- [ ] **Gate:** no failing test of T13–T17 is written before Step 2 has an answer.

### Task M27-T10 (R): The worktree catalog (the old T01: C1–C4, C6, C7)

**Size:** M. **Depends:** T08.
**Files:** `crates/ac-core/src/git/worktree.rs` (`list_all_with_runner`), one shared `path_key` in a small new module
(`projects.rs` callers move to it), new `crates/ac-core/src/worktrees.rs`, `model.rs` (`WorktreeKind`, `WorktreeEntry`,
`WorktreeCatalog`), `crates/ac-core/src/sessions/mod.rs` (the in-flight set inside the `worktrees` mutex scope only),
new `src-tauri/src/commands/worktrees.rs`, `src-tauri/src/main.rs`, `src-tauri/src/bridge.rs` (`merge_key` arm),
`ui/src/ipc/{api,fake,tauri}.ts` and a fake test, generated bindings, ARCHITECTURE, this plan, ROADMAP.

Interfaces C1–C4, C6 and C7 below. The tests are the old T01's, unchanged: `list_all_parses_main_linked_detached_locked_and_prunable`,
`list_all_failure_is_an_error_not_an_empty_list`, `path_key_makes_slashes_case_prefix_and_trailing_slash_one_key_and_never_touches_the_disk`,
`projects_duplicate_check_uses_the_shared_path_key_and_stored_paths_are_unchanged`, `catalog_kinds_app_created_external_unknown`,
`a_slow_listing_does_not_block_session_create`, `catalog_skips_a_path_that_is_being_created`,
`catalog_is_cached_five_seconds_and_dropped_by_add_and_remove`,
`worktrees_changed_is_emitted_after_the_cores_own_changes_and_never_by_a_timer`, `bridge_merges_worktrees_changed_by_project_id`,
`a_failed_listing_keeps_the_last_good_entries_with_authoritative_false`; plus fake `fake_worktrees_list_has_a_main_and_an_external`.

- [ ] **Failing tests** as listed, each seen RED for its reason.
- [ ] **Verify:** the named tests, `export_bindings`, the fake test, typecheck; full check in CI.

### Task M27-T11 (R): Visibility, dismiss, one path key, adoption (the old T02, plus adoption)

**Size:** M. **Risk:** database migration. **Depends:** T10.
**Files:** new `crates/ac-core/src/db/migrations/00NN_worktree_visibility.sql` (NN at merge; adds
`worktrees.path_key TEXT`, backfilled, then a UNIQUE index on it, because SQLite cannot add a column with a UNIQUE
constraint; `worktrees.adopted INTEGER NOT NULL DEFAULT 0`; and the visibility data),
`crates/ac-core/src/worktrees.rs`, `crates/ac-core/src/sessions/mod.rs` (delete never removes an adopted folder),
`src-tauri/src/commands/worktrees.rs`, `src-tauri/src/main.rs`, `crates/ac-core/tests/core_open.rs`,
`ui/src/ipc/{api,fake,tauri}.ts` and the fake test, generated bindings, ARCHITECTURE, this plan, ROADMAP.

Interfaces C5, C8 and C9 below.

- [ ] **Failing tests:** the old T02's, unchanged (`external_worktrees_are_hidden_and_counted_until_shown`,
  `a_prunable_worktree_is_hidden_and_not_counted`, `show_persists_across_a_reopen_of_the_core`,
  `dismiss_hides_the_hint_until_a_new_worktree_appears_and_not_when_one_goes`, `a_worktree_with_a_session_is_never_hidden`,
  `two_spellings_of_one_folder_cannot_become_two_worktree_rows`, the schema pin), plus:
  - `adopting_an_external_worktree_makes_a_row_that_delete_never_removes`
  - `a_detached_worktree_is_refused_with_the_code_worktree_detached_and_nothing_changes`
  - `a_pruned_worktree_cannot_be_adopted`
- [ ] **Verify:** the named tests, `export_bindings`, typecheck; full check in CI.

### Task M27-T12 (U): Window store and one clock (the old T03, without the Api part)

**Size:** S. **Depends:** T11.
**Files:** new `ui/src/state/worktrees.ts` and its test, `ui/src/state/wire.ts` (the event), `ui/src/ipc/seed.ts`, new
`ui/src/features/sidebar/useMinuteClock.ts` and its test, new `ui/src/i18n/settings/wt27.{en,vi}.ts`.
The Api methods and FakeApi came with T10 and T11 (every command gets its FakeApi in its own task).

- [ ] **Failing tests:** `worktrees_store_loads_per_project_and_follows_worktrees_changed`,
  `a_failed_refresh_keeps_the_last_catalog`, `show_and_dismiss_replace_the_catalog_from_the_reply`,
  `fake_api_seed_has_a_home_card_a_worktree_with_two_agents_and_three_discovered`,
  `minute_clock_has_one_timer_for_any_number_of_subscribers_and_stops_with_the_last`.
- [ ] **Verify:** `npm --prefix ui test -- src/state src/features/sidebar/useMinuteClock.test.ts`, typecheck.

### Task M27-T13 (U): The grouping function (the old T04, grown from T06)

**Size:** M. **Depends:** T12 and the owner's OK in T09.
**Files:** `ui/src/features/sidebar/{worktreeGroups.ts,worktreeGroups.test.ts}`.

`groupSessionsByWorktree` (T06) becomes the first step of `buildWorktreeGroups`. The home card is the main-checkout
workspace (T07), and the mark ranks attention > fail > work > done > idle.

```ts
export type AgentRowModel = { session: Session; current: boolean };
export type WorktreeCardModel = {
  key: string;                    // path_key, or `session:<id>` for a session with no catalog entry (fallback, Q9)
  repoId: string | null;
  home: boolean;                  // the repo's main checkout (T07)
  label: string;                  // branch short name, else folder name
  branch: string | null;
  worktreeId: string | null;
  agents: AgentRowModel[];        // pinned out (Q6), then by the Sort option
  pending: boolean;               // being created (S-UX-2)
  mark: StatusVisual;             // the most urgent agent's state; "idle" with no agents
  updatedAt: string | null;       // the newest agent's activity
  parentKey: string | null;       // child worktree nesting (Q10)
  children: WorktreeCardModel[];
};
export type DiscoveredModel = { repoId: string; hidden: WorktreeEntry[]; shown: boolean; dismissed: boolean };
export function buildWorktreeGroups(input: {
  sessions: Session[]; catalogs: WorktreeCatalog[]; currentId: string | null; sort: SortBy; showDone: boolean;
}): { cards: WorktreeCardModel[]; discovered: DiscoveredModel | null };
```

- [ ] **Failing tests** (pure, no DOM):
  - `sessions_of_one_worktree_become_one_card_joined_by_worktree_id_then_path_key` (S-SB-13)
  - `the_home_card_comes_first_and_holds_folder_project_sessions` (S-SB-14)
  - `main_checkout_sessions_fill_the_home_card` (S-SB-14, T07)
  - `a_project_with_two_repos_has_two_home_cards_named_by_repo` (S-SB-14)
  - `card_mark_is_the_most_urgent_agent_state` (S-SB-15): needs-you first
  - `a_catalog_that_is_not_authoritative_never_removes_a_card_that_has_a_session` (S-SB-18)
  - `a_creating_session_is_one_pending_card_and_not_also_discovered` (S-SB-18)
  - `pinned_sessions_leave_the_group` (Q6, S-SB-6)
  - `a_child_worktree_nests_under_its_parent_card_unless_they_share_one` (Q10, S-SB-6)
  - `show_done_off_hides_finished_agents_but_not_the_card` (S-SB-4)
  - `no_catalog_yet_falls_back_to_one_card_per_session` (the first paint, and Q9)
  - `sort_by_needs_you_puts_a_card_with_an_attention_agent_first` (S-SB-4)
  - `t06_groups_are_unchanged_for_the_same_sessions`
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar/worktreeGroups.test.ts`, typecheck.

### Task M27-T14 (U): Worktree card, agent rows, home card (the old T05)

**Size:** M. **Depends:** T13.
**Files:** new `ui/src/features/sidebar/{WorktreeCard.tsx,AgentRow.tsx,worktrees.css,WorktreeCard.test.tsx,AgentRow.test.tsx}`;
`SessionCard.tsx` (export the glyph and title pieces `AgentRow` reuses, no behaviour change); `WorktreeHeader.tsx` (T06)
and its test, which the card replaces; `ui/src/state/ui.ts` (`closedWorktreeGroups`, memory only like `openProjects`);
the a11y pair table; the `wt27` fragment.

Strings (`wt27`, keys under `sb.wt.*`), en / vi: `home` "Main checkout" / "Thư mục chính"; `agents_one` / `agents_other`
"{n} agent" / "{n} agents", vi "{n} agent"; `noAgents` "No agents" / "Chưa có agent"; `pending` "Creating…" / "Đang tạo…";
`cardLabel` "{name}, {state}, {n} agents" / "{name}, {state}, {n} agent"; `collapse` / `expand`; `current` for the
accessible name of the open row.

- [ ] The card's own line opens the workspace at its last tab (`openWorkspaceOf`); an agent row opens that agent's tab
  (owner decision 3). The card shows its terminal count (T04). The rest is Appendix A, S-SB-14…16.
- [ ] **Failing tests:**
  - `a_card_with_two_agents_has_a_group_with_a_count_and_rows` (S-SB-15)
  - `a_card_with_one_agent_shows_the_row_without_a_group_line` (Q3)
  - `a_detailed_row_has_two_lines_title_and_age_then_icon_and_model_and_a_compact_row_has_one_with_the_model_in_the_tooltip`
    (S-SB-15); the model id and the age use `var(--font-data)`
  - `the_card_line_shows_the_most_urgent_glyph_and_the_newest_age_only_while_its_group_is_collapsed` (S-SB-15)
  - `the_current_row_is_selected_bold_and_aria_current_and_no_other_row_is_bold` (S-SB-16)
  - `state_is_a_shape_with_a_word_never_colour_alone` (S-GL-7)
  - `the_home_card_has_the_home_icon_the_branch_and_no_agents_at_the_end_of_the_branch_line` (S-SB-14)
  - `the_group_collapses_with_enter_and_space_and_aria_expanded_follows` (S-SB-10)
  - `age_comes_from_the_shared_clock_not_a_timer_per_row` (S-RS-11): 50 rows, one `setInterval`
  - `light_and_dark_text_on_the_selection_fill_passes_the_a11y_pairs` (S-GL-9)
  - `scale_test_accepts_every_new_value`
  - `an_agent_row_opens_that_agents_tab` (S-SB-15)
  - `the_card_line_opens_the_workspace_at_its_last_tab` (S-SB-15)
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar src/a11y.test.tsx src/scale`, typecheck.

### Task M27-T15 (U): "Hiding N discovered worktrees" (the old T06)

**Size:** S. **Depends:** T13. Runs beside T14: its own files.
**Files:** new `ui/src/features/sidebar/{DiscoveredLine.tsx,DiscoveredLine.test.tsx,discovered.css}`, new
`ui/src/i18n/settings/disc27.{en,vi}.ts`.

Strings (`disc27`, keys under `sb.wt.*`), en / vi: `hiding_one` / `hiding_other` "Hiding {n} discovered worktree(s)" /
"Đang ẩn {n} worktree tìm thấy"; `show` "Show" / "Hiện"; `keepHidden` "Keep hidden" / "Giữ ẩn"; `dismiss` "Dismiss" /
"Bỏ qua"; `kind.external` "External" / "Bên ngoài"; `kind.unknown` "Unknown" / "Không rõ"; `detached` "Switch it to a
branch first" / "Chuyển worktree này sang một nhánh trước".

- [ ] "Show" on an external worktree adopts it (T11's `worktreeAdopt`) and it becomes a card.
- [ ] **Failing tests:**
  - `the_line_names_how_many_are_hidden_and_is_absent_at_zero` (S-SB-17)
  - `expanding_lists_branch_folder_and_kind_per_row` (S-SB-17)
  - `show_calls_worktree_show_and_adopt_and_the_row_becomes_a_card` (S-SB-17)
  - `keep_hidden_calls_worktree_show_false` (S-SB-17)
  - `dismiss_hides_the_line_and_a_new_discovered_worktree_brings_it_back` (S-SB-17, R5)
  - `the_line_is_a_button_with_aria_expanded_and_the_dismiss_has_its_own_name` (S-SB-10)
  - `a_detached_worktree_shows_switch_it_to_a_branch_first` (C9)
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar`, typecheck.

### Task M27-T16 (U): Menus, selection, keyboard (the old T07)

**Size:** M. **Depends:** T14.
**Files:** `ui/src/features/sidebar/{SessionMenu.tsx,SessionMenu.test.tsx}` (split into agent items and worktree items;
existing items unchanged), new `ui/src/features/sidebar/{WorktreeMenu.tsx,WorktreeMenu.test.tsx}`, `Sidebar.tsx` (the
flattened row order for S-SB-11 only).

- [ ] The worktree menu: New agent here (the "+" agent rows of T06 as a submenu), Open in VS Code, Copy path, Copy branch
  name, New child worktree…. The agent menu keeps every session item.
- [ ] **Failing tests:**
  - `the_worktree_menu_has_new_agent_here_open_in_vs_code_copy_path_copy_branch_and_new_child_worktree` (S-SB-7)
  - `new_agent_here_in_the_worktree_menu_runs_like_the_plus_rows` (S-SB-7)
  - `the_agent_menu_keeps_every_existing_session_item` (S-SB-7): the existing menu tests stay green, not rewritten
  - `ctrl_click_and_shift_click_select_agent_rows_in_screen_order_skipping_collapsed_groups` (S-SB-11)
  - `up_and_down_move_through_card_headers_and_rows_in_screen_order` (S-SB-10)
  - `escape_clears_the_selection_and_the_menu_returns_focus_to_its_trigger` (S-SB-10, S-SB-11)
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar`, typecheck.

### Task M27-T17 (U): The sidebar uses it; old pins rewritten (the old T08)

**Size:** M. **Depends:** T14, T15, T16.
**Files:** `ui/src/features/sidebar/Sidebar.tsx` (Group by Project only), `ProjectRow.tsx` (none expected),
`sidebar.css` / `cards.css` (only if a rule collides), new `Sidebar.worktrees.test.tsx`, and the old pins that now
describe cards (`Sidebar.test.tsx`, `Sidebar.sessions.test.tsx`, `Sidebar.team.test.tsx`, `Sidebar.a2b.test.tsx`,
`Sidebar.look06.test.tsx`, `Sidebar.select.test.tsx`, `Sidebar.perf.test.tsx`, `SessionCard.*.test.tsx`),
`docs/product/SPEC.md` (planned → done), `docs/product/TRACEABILITY.md` (regenerated), this plan, ROADMAP.

- [ ] **Failing tests:**
  - `group_by_project_draws_worktree_cards_and_status_and_none_keep_session_cards` (S-SB-5, Q5)
  - `a_catalog_refresh_with_no_change_does_not_rerender_the_cards` (S-RS-11)
  - `the_project_limit_counts_cards_not_agents_and_show_all_still_works` (S-SB-5)
  - `rail_mode_shows_one_mark_per_project_with_the_needs_you_count` (S-SB-9, 960 px)
  - Old pins: a test that pins one card per session under a project is rewritten first, to the new rule, and seen RED
    for the right reason; a test is never deleted to make room. Each rewritten test names the S id it now proves.
- [ ] **Verify:** the full check in CI; screenshots at 1536×816 and 960×816, dark and light, vi and en, next to the T09
  mock; the real-core pass on a temp repo with an external worktree.

### Task M27-T18 (U, optional): Jump to a worktree in Ctrl+K (the old T11)

Only after the owner has seen the cards. A palette group "Worktrees" lists the visible cards by branch and folder; Enter
opens the workspace at its last tab. Failing tests `palette_lists_worktrees_by_branch_and_folder` and
`enter_opens_the_workspace_at_its_last_tab` (S-GL-4). Files: `Palette.tsx`, `search.ts` and their tests.

---

## Interfaces C1–C9 (C1–C8 kept from the old plan, C9 new), lines read again on 1ff6542d

**C1. `worktrees_list(project_id) -> Vec<WorktreeCatalog>`**, one catalog per repo of the project, types in `model.rs`:

```rust
pub enum WorktreeKind { AppCreated, External, Unknown }   // TS: "app_created" | "external" | "unknown"

pub struct WorktreeEntry {
    pub path: String,                 // as git prints it, forward slashes
    pub path_key: String,             // the join key (C3)
    pub branch: Option<String>,       // short name; None when detached or bare
    pub head: Option<String>,         // 7-character commit id
    pub is_main: bool,                // the repo's own checkout
    pub kind: WorktreeKind,
    pub worktree_id: Option<String>,  // the `worktrees` row when there is one
    pub locked: bool, pub prunable: bool, pub detached: bool,
    pub visible: bool,                // resolved by the core (C5)
}

pub struct WorktreeCatalog {
    pub project_id: String, pub repo_id: String,
    pub entries: Vec<WorktreeEntry>,  // main first, then the rest by path_key
    pub authoritative: bool,          // false when git failed, timed out or the repo is remote
    pub hidden_count: u32,            // entries with visible = false, not prunable
    pub hint_dismissed: bool,         // C5's R5
    pub read_at: String,              // RFC 3339
}
```

**C2.** `git/worktree.rs::list_all_with_runner(&Runner, repo_path) -> Result<Vec<RawWorktree>>` reuses the block parser
of `checked_out_at_with_runner` (`git/worktree.rs:440-466`, `worktree list --porcelain` at `:445`) and parses main,
linked, detached, bare, locked and prunable. Its 3 s limit uses `crate::proc::run_capture` (`proc.rs:603`) as
`refresh_local_base_with_timeout` does (`git/worktree.rs:131`). A failure is `Err`, which the catalog turns into
`authoritative: false` plus the last good entries.

**C3. `path_key`.** One `pub fn path_key(&str) -> String` in a shared module, replacing the spellings in `projects.rs:598`
(callers `:422`, `:437`), `usage_analytics.rs:475` and `ops/wsl.rs:196` (those two keep theirs until their owners move
them). It strips `\\?\`, turns `\` into `/`, trims a trailing `/`, lower-cases on Windows, and never touches the disk. A
`worktrees.path_key` column with a UNIQUE index (T11's migration) stops one folder becoming two rows. Accepted gap: 8.3 short
names and junctions are not folded.

**C4. Kinds:** `AppCreated` (the `path_key` equals a `worktrees` row of that repo), `External` (any other linked
worktree), `Unknown` (the folder is missing, or git marks it prunable). No scratch kind without proof.

**C5. Visibility, resolved in the core:** R1 the main checkout is always visible; R2 `AppCreated` is visible; R3 any
other entry is hidden unless it has a session or an explicit "shown" row; R4 a prunable entry is hidden and not counted;
R5 the hint is dismissed while `hidden_count <= dismissed_count`, and dismissing stores the current `hidden_count`.

**C6. In-flight creation.** `SessionService.worktrees: Mutex<()>` (`sessions/mod.rs:174`) is held across
`git worktree add` and the insert (`:653`), and removal takes it too (`:1563`). The in-memory set of target paths is
filled and cleared inside that scope; the catalog skips those paths, never caches a list read while the set is not
empty, and never takes the mutex.

**C7. Cache and events.** The catalog is cached for 5 s per repo; the cache drops on every worktree add or remove,
session create or delete, show and dismiss. The window pulls on project expand, on `window-visible` true
(`src-tauri/src/window_visible.rs:49-50`) and on focus. The core emits `worktrees-changed { project_id }` only after its
own changes; the bridge merges it by `project_id`.

**C8. Persistence.** `worktree_show(repo_id, path_key, shown: bool) -> WorktreeCatalog` and
`worktrees_hint_dismiss(repo_id) -> WorktreeCatalog`. Data: a small table (repo, path_key, shown), one integer per repo
(`dismissed_count`) and C3's column, in T11's migration.

**C9. Adoption (T11), replacing the old `WorktreeTarget::Existing`.** `worktree_adopt(repo_id, path_key) -> Worktree`
makes a `worktrees` row with `adopted = 1` for an `External` entry of a fresh catalog, so T05's `worktree_id` can join
it; delete never removes an adopted folder. A detached worktree is refused with the stable code `worktree_detached`
(the window says "Switch it to a branch first" / "Chuyển worktree này sang một nhánh trước"); a prunable one is refused.

**Window side:** `worktreesList(projectId)`, `worktreeShow(repoId, pathKey, shown)`, `worktreesHintDismiss(repoId)`,
`worktreeAdopt(repoId, pathKey)`, event `"worktrees-changed": { project_id: string }`. Each comes with its FakeApi in the
task that adds the command.

## What the old plan had, and what happened to it

**Dropped:**
- **Stage B and its gate (old Q1, T09, T10).** The owner decided that agents are tabs of one worktree and that "+" adds
  them. That is now T05 (join a worktree, being coded), T06 ("+" rows), T07 and T07b (the main checkout) and T11
  (adopting an external worktree). Nothing waits for a word at the mock except the card tasks.
- **`WorktreeTarget { Existing { path_key }, MainCheckout { repo_id } }` (old C9).** Replaced by T05's `worktree_id`
  (a row the core can check) and T07's `main_checkout`. Joining by `path_key` becomes adoption first (C9).
- **`SessionDeleteOutcome` and "every caller of `sessionDelete` changes" (old C10).** Dropped: the window knows a worktree
  is shared before it asks, so the dialog says "The worktree stays" with today's `Promise<boolean>`. The delete rule
  itself lives in T05.
- **"Not in this plan: tabs per worktree".** Tabs per worktree are now the core of this plan.
- **Renaming a terminal tab (proposed with the first split of this work: rename by double-click, kept in the window for
  one run).** Dropped for now: owner decision 5 keeps terminal tabs across a restart, and a name that is lost at restart would surprise.
  It needs a nullable `label` column; see "Later".

**Changed:**
- The card's mark ranks attention (needs you) first, then fail, work, done, idle, as the reference app ranks permission
  first. The old order was fail > attention.
- The old T00 becomes T09 and is redrawn for the new model. Its 03/12/2026 draft is the starting point.
- The old T03's Api and FakeApi parts move into T10 and T11, so every command gets its FakeApi in its own task.
- Strings go in one fragment per task instead of one shared `wt01` fragment.
- Line numbers in C2, C3, C6 and C7 are refreshed (`sessions/mod.rs:153` is now `:174`; delete is `:1530-1654`).

**Kept:** the old Q2–Q10 (bold open agent; no group line for one agent; discovered worktrees hidden; Group by Status and
None keep session cards; pinned sessions stay their own section; visibility in a core table; palette jump optional;
remote catalogs not authoritative; crews under their lead's row), C1–C8, and Appendix A with the amendments below.

## Later (not planned)

- Handing a deleted session's file, diff and terminal tabs to another session of the same worktree, so its shells keep
  running.
- Renaming a terminal tab, with a `label` column.
- Shells that survive an app restart (the reference app keeps them in a background process; that needs a new
  architecture element).
- Split panes inside a tab.
- Every menu's enter slide: 8 px in the reference app (`renderer/src/components/ui/dropdown-menu.tsx:109`,
  `slide-in-from-top-2`), 4 px here (`ui/src/ui/menu.css:10,16`); one change for all menus, with a look check.
- The reference app's v2 "Minimal" worktree card (its default for new profiles): agent icons on the second line in place of
  the pill, and the state as a pill in the title row (`components/sidebar/workspace-card/activity/WorktreeCardAgentMarkStack.tsx`,
  `.../slots/WorktreeCardSlot.tsx:79-105`).
- The "+" agent card's optional first prompt (the reference app's `components/agent/AgentLaunchPromptComposer.tsx:105-107`),
  its Fast and Ultracode choices, and shortcut labels on the agent rows once Termplex has per-agent "new agent" actions.
- A WSL terminal tab's history file and shell-ready setup (the reference app's `shell-args.ts:113-116`); terminal tabs
  on SSH hosts and in containers.

## Risks

1. **Migration 0030 rebuilds a table.** Every tab must survive. The upgrade test starts from real 0029 rows and checks
   ids, positions, pins and active tabs.
2. **Two agents on one checkout** can edit the same files. The UI does not stop it; a warning on a worktree with two
   working agents is a follow-up if the owner wants one.
3. **Deleting a shared worktree.** Every path that removes worktrees is audited in T05 and written down under it.
4. **The main checkout** puts an agent on the default branch (T07). Create there is explicit (the project menu or "+" in
   that workspace), never a default.
5. **Density** of worktree cards with agent rows; T09's mock proves it at 960 px before code.

## Appendix A — Spec and glossary wording (approved 03/12/2026, amended 08/12/2026)

**Amendments of 08/12/2026** (T09 writes them into SPEC with the rest):
- S-SB-15: the most urgent agent is ranked attention > fail > work > done > idle.
- S-SB-15: an agent row is a button that opens that agent's tab; the card's own line opens the workspace at its last
  tab.
- S-SB-14: the home card is the repo's main-checkout workspace (T07). With no agent it says "No agents" and its "+"
  opens the main checkout.
- S-SB-7: "New agent here" is in the worktree menu now, not "in Stage B".
- S-CW-11 is now the main checkout (T07 writes it): "Create can run in a repo's main checkout. It runs no `git worktree
  add` and no setup script, never renames the branch, and deleting the session never removes the repo folder or its
  branch." Joining an existing worktree is in S-CW-7 and S-CW-9 (T05).
- The glossary row "New agent here" loses "Stage B"; "Open main checkout" / "Mở thư mục chính" is added.

### §3 Sidebar — new ids after S-SB-12

- **S-SB-13** Group by Project draws one **worktree card** for each worktree of the project, under the project row (amends S-SB-5). A card's name is its
  branch (else its folder name). Cards follow the Sort option (S-SB-4), by the newest activity of their agents. Group by Status and Group by None keep one
  session card per session (S-SB-6), unchanged.
- **S-SB-14** **Home card.** A git project's first card is its main checkout: the home icon, the name "Main checkout" (vi "Thư mục chính"), and the checked-out
  branch on the second line. A project with several repos has one home card per repo, each named with the repo's name. In a folder project the home card holds
  the project's sessions, since they run in the project folder. A home card with no agent says "No agents" at the end of its second line.
- **S-SB-15** **Agents group.** A card with two or more agents has a group "N agents" (vi "N agent"), collapsible; with one agent the row sits straight under the
  card and there is no group line. In the Detailed layout an agent row has two lines: the state glyph, the title and the age on the first, the agent's icon and
  the model id on the second. In the Compact layout it has one line (glyph, title, age) and the model is in the tooltip. The state glyph is a shape, and the
  state is also in the tooltip and the accessible name (S-GL-7). While a group is collapsed, the card's own line shows the glyph of its most urgent agent
  (attention > fail > work > done > idle, amended 08/12/2026) and the newest age; while it is open the rows carry them. Ages come from one shared 30-second clock.
- **S-SB-16** **The open agent.** The row of the open session has the selection fill and `aria-current="true"`, and its title is bold (600). No other part of a
  card is bold, except the title of an unread agent (S-SB-6).
- **S-SB-17** **Discovered worktrees.** A worktree that git lists in a project's repo and that Termplex did not create is hidden. A project with N ≥ 1 hidden
  ones shows a line "Hiding N discovered worktrees" (vi "Đang ẩn N worktree tìm thấy") under its cards, with an expand control and a dismiss control. Expanded, each
  row shows the branch, the folder name and the kind (External, Unknown), with "Show" and "Keep hidden". "Show" makes it a card and is remembered. Dismiss hides the
  line until a new discovered worktree appears. A worktree that has an agent is never hidden.
- **S-SB-18** **An honest list.** When git's answer is not authoritative (the command failed or timed out, or the repo is remote), the sidebar keeps the cards it
  has and removes none because of it. A worktree being created is one pending row (S-UX-2) and is never also listed as discovered.

### §3 Sidebar — amended ids

- **S-SB-5 (amended)** "Group by Project: one expandable row per project …, then its worktree cards (S-SB-13)". The rest of the line stands.
- **S-SB-6 (amended)** "Session card (Detailed)" now names the card used by Group by Status and None, and the agent row of a worktree card has the content of
  S-SB-15. "Child sessions indent under their parent with a connector line" becomes: a child worktree's card indents under its parent's worktree card with the
  connector; parent and child in one worktree do not nest.
- **S-SB-7 (amended)** The right-click menu splits. **Worktree menu** (on a card's own line): New agent here · Open in VS Code · Copy path · Copy branch name ·
  New child worktree…. **Agent menu** (on an agent row): Mark read/unread · Edit details… · Pin/Unpin · Move to status · Sleep / Wake · Delete… and the agent
  switch of S-SW-2. Every other word of S-SB-7 stands.
- **S-SB-11 (amended)** Ctrl+click or Space selects agent rows; Shift+click selects the range in the order the rows are on screen; the rows of a collapsed group
  are not in the range.
- **Pinned sessions** (S-SB-6) stay a section at the top, listed as agent rows; a pinned agent is not repeated in its card's group.

### §26 Identity — S-VI-19 type line, amended

"600 only for titles, section labels, counts, badges and the needs-you block" gains **", and the title of the open agent's row in a worktree card"**.
Everything else in S-VI-19 stands (selection fill, no inset bar, data in `var(--font-data)`, mono only for code, commands and typed paths).

### GLOSSARY words (vi / en), for `docs/design/GLOSSARY.md`

| en | vi | note |
|---|---|---|
| worktree | worktree | stays English, as the file's first rule says |
| agent / N agents | agent / N agent | stays English; no plural in vi |
| Main checkout | Thư mục chính | the repo's own folder, shown by the home card |
| Open main checkout | Mở thư mục chính | the project menu (T07b) |
| discovered worktree | worktree tìm thấy | one git lists but Termplex did not create |
| Hiding N discovered worktrees | Đang ẩn N worktree tìm thấy | the per-project line |
| Show / Keep hidden | Hiện / Giữ ẩn | per discovered row |
| Dismiss | Bỏ qua | the line's × |
| External / Unknown | Bên ngoài / Không rõ | the kinds the window shows |
| New agent here | Agent mới tại đây | the worktree menu |
| The worktree stays | Worktree vẫn được giữ lại | delete confirm (T06) |
| Terminal n / New terminal | Terminal n / Terminal mới | terminal tabs (T02) |

### Mock findings of 03/12/2026 (kept for T09 and T14)

1. **One line cannot hold title, model and age at 272 px.** The Detailed row is two lines (title + age, then icon +
   model); Compact keeps one line and moves the model to the tooltip.
2. **The card's own line repeats the rows.** With the group open, the glyph and age show only on the rows.
3. **"No agents" is not a row.** It sits at the end of the home card's branch line.
4. **Footer pinned, middle scrolls** (S-SB-9).
5. **Bold current row** reads well on both fills; the model and age on the selected row use the normal ink (S-GL-9).
6. **The mock uses the look's own values** (tokens and the bundled fonts), no raw colour beyond what `tokens.css` holds.
