# M28 — The UI on par with the reference app, wave 1

> **Status:** approved by the user on 08/12/2026. The user said the UI "is very bad" and asked for its code to be
> compared with the reference app's UI code. Release 0.3.0 waits for this wave (user, 08/12/2026).

**Source:** the user's test of the app on 08/12/2026. They sent four screenshots: the model menu, the team strip, the
tab bar, and Split view. Then came a code comparison of five UI areas with the reference app: the composer, the shell
and tabs, the transcript and team, the split view and screens, and the visual system. Its findings are summarised in
each task below.

## Goal

Termplex looks and behaves at least as well as the reference app where users see it most:
- the model menu;
- the chat transcript;
- the team;
- Split view;
- tabs;
- menus and dialogs.

Termplex keeps its own palette and type, and colour still marks state only. It takes the reference app's behaviour,
layout, sizes, states and motion, and writes all of its own code.

## User decisions (08/12/2026)

1. Release 0.3.0 waits for this wave.
2. Tabs follow the reference app. Each worktree is a **workspace** that holds its session plus the files and diffs
   opened in it. Switching worktree swaps the tab strip, puts nothing to sleep, and restores the workspace on return.
3. The team strip goes, as in the reference app. A worker pill at the end of the transcript opens the worker list.
4. Finished turns fold as in the reference app. Each tool call becomes one quiet row, and a finished turn becomes one
   line, "Đã làm 1 phút 3 giây ›".

## Global constraints

- Every task follows AGENTS.md:
  - test first;
  - every string through `t()` in vi and en;
  - generated bindings only;
  - no `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`;
  - every new command has a FakeApi.
- No new dependency. Code colouring for code blocks and diffs needs one, so it waits for the user (wave 2).
- When a task changes a SPEC requirement, the new wording lands in the same commit and `scripts/traceability.mjs
  --check` passes.
- Each task is checked by eye on fake data (`npm --prefix ui run dev`) at the laptop size **1536×816 CSS px, DPR
  1.25**, plus 960×816 when the task changes layout. The screenshots go in the PR.
- Tasks run in parallel only when their file lists do not overlap. `SPEC.md`, `TRACEABILITY.md`, `ROADMAP.md`, this
  plan and the i18n files are shared: merge `main` in before review.

## Review focus

- What the user sees at 1536×816, compared with the reference app's behaviour.
- Nothing that worked before is lost: keyboard access, screen-reader names, the "Cần bạn" flow, and the risky-command
  guard.
- Migration 0029 (T06) has the database risk flag: test the upgrade from 0028 data, never lose open tabs, and keep a
  rollback path.

### Task M28-T01 (U): Split view cards of equal height

**Size:** S. **Files:** `ui/src/features/grid/{grid.css,GridPane.tsx,SplitView.tsx,*.test.ts*}`,
`ui/src/spec.test.tsx`, `docs/product/SPEC.md` (S-SV-1), this plan, ROADMAP.

- [x] Every row is as tall as the tallest card in the whole grid, not in its own row (`grid-auto-rows: 1fr`). Card
  text is clamped, so the grid does not grow without limit.
- [x] The card header gives the title the free width; state and time take only what they need.
- [x] A pending permission shows its command full width with a `$` prefix, clamped at 2 lines.
- [x] S-SV-1 now says that rows are of equal height. The layout guard tests pin the new rule.

**Verify:** RED layout tests first, then the grid and spec Vitest files, typecheck, and screenshots of six sessions
that mix needs-you and sleeping states.

### Task M28-T02 (U): Menus, dialogs, popovers, toasts and tooltips have edges, depth and motion

**Size:** M. **Files:** `ui/src/ui/{Menu,Modal,Tooltip}.tsx` and their CSS, the token CSS,
`docs/design/DESIGN_SYSTEM.md`, the tests of those primitives, this plan, ROADMAP.

- [x] Floating surfaces get a see-through edge that stands out from their own background in dark: about 1.28:1 for
  menus and 1.5:1 for dialogs. Each role gets its own shadow, plus a thin top highlight in dark. Corner radii: menu
  12, dialog 10, toast 10.
- [x] Menu:
  - a see-through highlight with no cyan ring;
  - full-width separators;
  - bold section labels;
  - shortcuts as plain text instead of boxed keys.
- [x] Dialog: a compact size for confirm and form dialogs: padding 20, title 15 px, description 13 px, footer buttons
  32 px.
- [x] Menus, popovers, dialogs and tooltips animate in and out with the existing duration and easing tokens. Each
  closing state is kept until its animation ends. Reduced motion turns this off.
- [x] Input fields use the field border colour and no darker fill inside dialogs.

**Verify:** RED tests for the closing state and the tokens, the Vitest files of the primitives, typecheck, and
screenshots of a menu, a dialog and a toast in dark and light.

### Task M28-T03 (U): A quiet transcript — tool rows and folded turns

**Size:** M–L. **Files:** the transcript components under `ui/src/features/chat/` (not the composer), their CSS and
tests, `docs/product/SPEC.md` (S-CH-2 and any requirement whose wording changes), i18n, this plan, ROADMAP.

- [x] A tool call is one plain row with no box: icon, verb, target, and duration when done. It uses the sans text
  size of the transcript.
- [x] Clicking a row opens its output (what the core keeps) and its duration. A failed call stays open and shows its
  error.
- [x] A finished turn folds behind one line under the prompt, "Đã làm <thời gian> ›". It opens on click. The running
  turn shows every step live.
- [x] The live clock of a running step shows elapsed time correctly (a screenshot showed "Bash · 31172:09").
- [x] An empty "Đã suy nghĩ" line is not shown. Edit rows translate their change words through `t()`.

**Verify:** RED tests for folding, the open row, the clock and the empty thinking line, then the chat Vitest files,
typecheck, and screenshots of a long finished turn and a running one.

### Task M28-T04 (U): The worker dock replaces the team strip

**Size:** M. **Files:** `ui/src/features/team/**`, `ui/src/app/App.tsx` (only the team mount), the team CSS, the
background surface list, `docs/product/SPEC.md` (S-TEAM-3, -4, -9, -11, -12, -13, S-UB-11, S-UX-10, S-RS-18),
TRACEABILITY, i18n, this plan, ROADMAP.

- [x] The strip of small tiles under a lead's or worker's chat is removed, along with its keys 1–9 and its
  short-window chips.
- [x] A pill floats at the end of the transcript: "n worker · m cần bạn". Hover or press opens a list with one row per
  worker: state, title, last line, and its needs-you actions. A row opens that worker. "‹ Về phiên chính" and Esc go
  back. The list footer holds the team budget, the limits and "Dừng cả nhóm" (two presses).
- [x] In the lead's chat, each team call (start a worker, message, wait) is one readable line with **Mở**, not raw
  JSON.
- [x] Workers stay reachable from the sidebar, the "Cần bạn" queue and Split view, as today. A risky permission is
  still never allowed from the list (S-TEAM-4).

**Verify:** RED tests for the pill, the list, the team-call line and the risky-permission rule. Replace the strip's
tests. Then the team and chat Vitest files, typecheck, and screenshots of a lead with two workers, one of them needing
the user.

### Task M28-T05 (R+U): The model menu shows real models, effort, Fast and Ultracode

**Size:** M–L. **Files:**
- `crates/ac-core/src/agents/{claude.rs,codex.rs}`, `crates/ac-core/src/model.rs` (and the event types);
- `fixtures/protocol/` (new recordings);
- the generated bindings;
- `ui/src/ipc/{api,fake,tauri}.ts`;
- `ui/src/features/chat/{AgentControls.tsx,ComposerToolbar.tsx}` and their CSS and tests;
- `docs/product/SPEC.md` (S-MD-1), `docs/design/DESIGN_SYSTEM.md` (model chip), `docs/architecture/PROTOCOLS.md`;
- this plan, ROADMAP.

- [x] First, record the protocol with the installed CLI under `AC_LIVE=1`: `list_models`, `get_settings`,
  `supportsFastMode` and the `fastMode` / `ultracode` flag settings. The recordings go in `fixtures/protocol/`. The
  recorded fixtures are the only source of truth for the later steps.
- [x] The rows come from the CLI's real model list, one row per model. Each row is named by version ("Opus 5.5") and
  keyed by the full id. Aliases are hidden when a versioned row covers them, and older versions sit under "Thêm model
  (N)". The default model carries a "mặc định" tag; there is no separate Default row.
- [x] The chip shows what runs, for example "Opus 5.5 · Cao". When the effort is unknown, the chip leaves it out.
- [x] The effort row has its label on the left in a fixed column. Its stops are only the model's own levels, weakest
  first.
- [x] **Fast** is a toggle when the model supports it: `fastMode` at launch, and a flag setting while running.
  **Ultracode** is a toggle when the model offers `xhigh`, in Chat only: effort `xhigh` plus `ultracode`. Turning it
  off restores the last effort chosen.
- [x] Codex uses the same menu, and its speed tier is the Fast toggle when offered.
- [x] The menu stays open after a pick and shows "Đang tải model…" while the list loads.

**Verify:** RED core tests on the recorded fixtures, then `cargo test -p ac-core --all-features` for the agents, RED
UI tests for the rows, chip and toggles, regenerated bindings, typecheck, and screenshots of Claude and Codex.

### Task M28-T06 (R): Workspaces and their tabs in the core

**Size:** M. **Risk:** database migration. **Files:** `crates/ac-core/src/{tabs.rs,model.rs}`,
`crates/ac-core/src/db/migrations/0029_*.sql`, `crates/ac-core/src/db/mod.rs`, the core tests, the generated bindings,
`ui/src/ipc/{api,fake,tauri}.ts`, `src-tauri` commands, `docs/architecture/ARCHITECTURE.md` (tabs), this plan,
ROADMAP.

- [x] Each session has a **workspace key**, computed by the core:
  - `wt:<worktree>` for a session in a worktree;
  - `dir:<project>@<host>` for sessions of a folder project, which share one workspace;
  - `s:<session>` when the worktree row is gone.
- [x] Migration 0029 adds two tables:
  - `workspace_tabs`: kind session, file or diff; position; pinned. A row is deleted with its session.
  - `open_workspaces`: the active tab, the last visit, and which workspace is current.
- [x] The upgrade moves today's `open_tabs` rows into their workspaces in their order, keeping pinned and focused.
  Upgrade tests cover data from 0027 and 0028.
- [x] The commands read and write one workspace at a time, with no whole-table rewrite. FakeApi mirrors them.

**Verify:** RED core tests for the key, the migration and upgrade, and the commands. Then
`cargo test -p ac-core --all-features`, clippy and fmt, and `export_bindings`.

### Task M28-T07 (U): The tab strip shows the open workspace

**Depends:** T06. **Size:** M. **Files:** `ui/src/state/{tabs,ui}.ts`, `ui/src/features/tabs/**`,
`ui/src/app/{App,TitleBar}.tsx`, the nav and wire helpers, tests, SPEC S-SH-4…7 and S-GL-4, this plan, ROADMAP.

- [x] The strip shows only the current workspace's tabs. Choosing a session in the sidebar, the palette or Split view
  opens its workspace.
- [x] Switching workspace puts nothing to sleep. Each workspace remembers its active tab, its recent order and its
  scroll position.
- [x] At start-up, the app reopens the workspace that was open. It wakes nothing, and it drops workspaces that no
  longer exist.
- [x] Closing a session tab still puts that session to sleep (S-SH-5). Closing the last tab shows the home screen.

### Task M28-T08 (U): Files and diffs open as tabs of their workspace

**Depends:** T07. **Size:** M. **Files:** the file reader and diff view mounts, `ui/src/features/tabs/**`, tests, SPEC
S-DT-3, -7, -9, this plan, ROADMAP.

- [x] Opening a file or a diff from a session adds a tab to that session's workspace. The tab survives switching away
  and back, and Ctrl+W closes it.

### Task M28-T09 (U): Palette, keys and the strip's own look

**Depends:** T07. **Size:** S–M. **Files:** `ui/src/features/palette/**`, the shortcut tables,
`ui/src/features/tabs/**` (look only), tests, SPEC S-PA-1, S-UX-7 and the shortcut list, this plan, ROADMAP.

- [x] The palette gets an "Tab đang mở" group across all workspaces, with a "đang mở" chip and the last-active age.
- [x] Keys:
  - Alt+1–9 picks tab n.
  - Ctrl+1–9 picks workspace n.
  - Ctrl+Tab shows a list overlay.
  - Ctrl+Shift+T reopens a closed tab.
- [x] Tab width follows the title (88–220 px), with 6 px gaps and no separator lines. An overflowing strip gets scroll
  buttons and a fade.
- [x] (from T08) "Đóng các tab khác / bên phải / tất cả" cover file and diff tabs; the strip is named "Tab của không gian làm
  việc". Ctrl+1–9 counts the sidebar's sessions (each once), so two sessions of one folder project lead to one workspace.

### Task M28-T10 (R+U): Strip polish and rebindable tab keys

**Depends:** T09. **Size:** S. **Files:** `ui/src/features/tabs/**`, the palette's open-tab rows, the diff page's status
letter, `crates/ac-core/src/settings_blocks/shortcuts.rs`, the keybindings test, tests, the i18n files, SPEC S-SH-4 and
S-UX-7, DESIGN_SYSTEM (the strip), this plan, ROADMAP.

Found in T09's screenshots:

- [x] The strip's scroll buttons no longer pass for back and forward. The strip starts 12 px after the history pair; its
  ‹ › are a muted 12 px chevron that takes the text colour and a fill only under the pointer; they are named "Cuộn dải tab
  sang trái / phải". The T09 look stays: 20×26, only on overflow, disabled at the ends, 8 px fade. The buttons coming in no
  longer hide the end of the selected tab: it is put in view again.
- [x] A diff tab reads as a diff beside the same file's own tab: its file's status letter from the Changes list (M, A, D,
  ?…) in its status colour after the name, in the strip, the Ctrl+Tab list and the palette's "Tab đang mở" rows. The
  tooltip says "Thay đổi · <path>" or "Tệp · <path>", and a palette row tells a screen reader which kind it is.
- [x] Every row of Settings › Phím tắt can be rebound. The core's shortcut allowlist gains the tab actions (tab-cycle,
  tab-recent, tab-number, close-tab, close-file-tab, reopen-tab, nav-back, nav-forward, pin-tab, move-tab-left,
  move-tab-right, new-tab), and a core test keeps it equal to the UI's shortcut table.

**Verify:** RED jsdom tests for the scroll buttons' names and look, and for the diff letter in the strip, the Ctrl+Tab list
and the palette; RED core tests for a keybindings file that binds the tab actions and for the allowlist matching the UI's
table. Then typecheck, the whole Vitest suite, `cargo test -p ac-core --all-features`, clippy, fmt, `traceability --check`,
and screenshots at 1536×816.

### Task M28-T11 (U): The tab strip looks like the reference app's

**Depends:** T10. **Size:** S–M. **Files:** `ui/src/features/tabs/{SessionTab,FileTab,SessionTabs}.tsx`, `tabs.css`,
`SessionTabs.test.tsx`, the new `SessionTabs.look.test.tsx`, `ui/src/app/P3Shell.test.tsx`,
`ui/src/styles/{tokens.css,tokens.test.ts}`, `docs/reviews/M28-T11-tab-strip.md`, SPEC S-SH-4, S-SH-7 and S-CH-1,
DESIGN_SYSTEM (the tokens and the strip), DESIGN.md (one line), TRACEABILITY, this plan, ROADMAP.

The owner looked at wave 1 and said the strip does not show tabs as the reference app does. This time the comparison comes
from the reference's code, line by line: `docs/reviews/M28-T11-tab-strip.md`. Its look wins over SPEC and DESIGN; the colours
map onto our tokens.

- [x] The selected tab is a flat fill with no shadow: `--tab-on` is `--foreground` at 14 % (light) or 19 % (dark) over the
  strip's `--chrome`. Dark uses 19 % rather than the reference's 20 % so the fail glyph keeps 3:1. Tabs have no pressed state and
  no colour transition, and a 1 px transparent border.
- [x] One agent icon, 12 px, dimmed when the tab is not selected. The state glyph shows before it only while the session works,
  needs the user or failed. An unseen finished turn shows a filled bell and a faint wash, with no bold. A live state wins.
- [x] A 1 px line (`--tab-divider`) stands between two tabs that are neither selected nor under the pointer.
- [x] Tabs shrink evenly toward 88 px before the strip scrolls. The strip has a 6 px inset and no edge fade. A pill has 4 px
  between its parts, and the × turns `--muted` under the pointer.
- [x] A pinned tab keeps its title and has no ×.
- [x] File and diff icons are 12 px, and a diff's letter is 10 px. A dragged tab floats on the popover surface.

Left as they are, with the reason in the comparison:
- the title bar's surface;
- back and forward over the sidebar;
- "+" (with the tab model, in M28-T12 and after);
- the scroll thumb;
- docking the selected tab;
- file-type icons;
- the drag's insertion bar;
- the hover card.

**Verify:** RED jsdom tests for the one leading icon, the glyph only while live or failed, the bell, the flat selected tab, the
line only between two unselected tabs out of the pointer, the pinned tab's title, the shrink and the inset, the 12 px icons and
the dragged tab. Then typecheck, the whole Vitest suite, `traceability --check`, and screenshots at 1536×816 and 960×816 in
dark vi and light en, before and after.

## Later (wave 2, not planned yet)

- Sidebar polish.
- The status bar.
- Settings inside the shell.
- Toasts above the status bar.
- Diff page navigation.
- Changes panel group actions.
- Terminal find and right-click menu.
- One custom Select to replace the native lists.
- Grey levels and text contrast.
- Icons.
- Code colouring, which needs a dependency and waits for the user.
