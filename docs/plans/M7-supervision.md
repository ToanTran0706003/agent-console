# M7 — Supervision Implementation Plan

Split view, Ctrl K, status bar, notifications, keep awake, details pane.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One developer can watch every running session and answer it without hunting:
- a split view of all sessions with in-place answers;
- a Ctrl K palette that jumps anywhere;
- a status bar with real usage numbers and keep-awake;
- Windows notifications;
- a details pane per session.

**Architecture:**
- **Decisions live in pure functions**, each tested without a window, a timer, or Win32:
  - `gridColumns`, `fold`, `buildResults`, `providerChip` (TS);
  - `should_hold`, `should_notify` (Rust).
- **Rust services** do the side effects behind small seams:
  - `UsageTracker` writes `usage_snapshots`;
  - `KeepAwakeGuard` drives a `PowerBackend` trait;
  - `Notifier` (src-tauri) wraps the event sink.
- **The UI** reads everything through `Api` and the existing zustand stores.

**Tech Stack:** Rust (ac-core, `windows-sys`), Tauri 2 (`tauri-plugin-notification`), React 19 + TypeScript, Vitest + Testing Library.

**Spec:** `docs/product/SPEC.md`:
- §6 S-CH-6/7 (reply and permission behaviour reused in the grid)
- §9 S-DT-1
- §10 S-SV-1..4
- §11 S-PA-1..3
- §12 S-ST-1..2
- §13 S-NT-1

Supporting documents:
- `docs/architecture/ARCHITECTURE.md` §3 (`usage_snapshots`), §5.1 (`RateLimit`), §6
- `docs/architecture/PROTOCOLS.md` (RateLimit mapping for Claude and Codex)
- `docs/design/DESIGN.md` "Split view"
- `docs/product/AUDIT.md` bug #3 (`jk_any_case`)

Visual references in `docs/design/mockup.html`: functions `grid(`, `gTile(`, `openKP`, `kpDraw`, `drawSbar`, `drawInfo`; classes `.gridv`, `.mini`, `.kp*`, `.sbar`, `.sbi`, `.usg`.

## Global Constraints

- `ac-core` has no tauri dependency. `Notifier` and the window-focus wiring live in `src-tauri`; their decision rules live in ac-core (`notify_rules.rs`).
- New IPC types (`SessionPeek`, `PendingPermission`, `NotifyKind`) are defined in Rust with `#[derive(TS)]`, never by hand in TS.
- Every new command gets a `FakeApi` implementation in the same task. Components use `useApi()` only.
- Every visible string goes through `t()`, with keys in both `vi.ts` and `en.ts`. Vietnamese is the default.
- No shortcut fires while an overlay (dialog, menu, palette) is open, except Esc closing it (S-GL-4). Use `useHotkey` from M0-T08; never add raw `keydown` listeners on `document`.
- No browser dialogs. Destructive actions are not part of this milestone.
- No new dependency. `windows-sys` and `tauri-plugin-notification` are already listed in ARCHITECTURE §1.
- Processes spawned from Rust use `CREATE_NO_WINDOW`.
- Status colours use the S-GL-7 vocabulary through M2's `statusVisual`. No new colour meanings.

## Consumed from earlier milestones

| Name | From | Used for |
|---|---|---|
| `useSessions` (map + selectors), `Session` (state is the snake_case `SessionState`: `starting`, `working`, `needs_permission`, `waiting_input`, `error`, `done`, `sleeping`, `exited`) | M2-T05 | grid, palette, counts |
| `statusVisual(s: Session): 'work' \| 'attention' \| 'fail' \| 'done' \| 'idle'` in `ui/src/features/sidebar/status.ts`, and `needsYouCount(list)` | M2-T05 | chips, filters, counts. M7-T01 adds `export const needsYou = (s: Session) => ['attention', 'fail'].includes(statusVisual(s))` to the same file |
| `useUi` (`view`, `currentSessionId`, `hostFilter`, `detailsOpen`, `paletteOpen`, `settingsSection`, `openSettings`), `openSession(id)` | M0-T06 / M2-T09 | navigation |
| `useUi.getState().openCreate(prefill?: { name?: string; projectId?: string; parentId?: string })` | M0-T06 (dialog in M2-T06) | palette "Create worktree" row |
| `useUi.getState().openDialog({ kind: 'addProject' })` | M0-T06 (dialog in M1-T08) | palette action |
| `useProjects`, hosts list | M1 | palette, details |
| `api.sessionSend(id, text, attachments, steer): Promise<SendOutcome>`, `api.sessionPermission(id, requestId, decision)`, `api.accountsList()` | M4 | grid answers, details, usage labels |
| `AgentEvent::RateLimit { window, used_percent, resets_at }` and the `ChatRuntime` event dispatch | M4-T05 / M5-T02 | usage recording |
| `transcript` table, `TranscriptItem`, `transcript-appended` event | M2-T04 (event), M2-T09 (`useTranscript`) | `SessionPeek` |
| `Settings.keep_awake`, `notify_permission`, `notify_turn_done`, `language` | M0-T04 | keep awake, notifications |
| `useHotkey`, `useOverlayStore`, `Modal`, `Menu`, `flash`, `Icon`, `renderWithApi`, `FakeApi.emit`, `FakeApi.calls` | M0-T05..T08 | everywhere |

These names are final; if the code differs, stop and write a `> BLOCKED:` line (AGENTS.md rule 5). Seed ids used below: `s-perm` (pending `req-1`), `s-run`, `s-wait`, `s-sleep` (M2-T05).

## Review Focus

1. **Keep awake from a thread pool.** `SetThreadExecutionState` is per thread: if a tokio worker sets it, the hold silently ends when that worker parks or changes. All calls must go through one dedicated thread that lives as long as the app.
   Test: M7-T04 `win32_backend_calls_from_one_dedicated_thread`.
2. **`code` is `code.cmd` on Windows.** `Command::new("code")` fails even when VS Code is installed. A missing VS Code must show a clear message, not "file not found". `explorer.exe` returns exit code 1 even on success.
   Tests: M7-T06 `editor_command_uses_cmd_wrapper` and `open_folder_ignores_explorer_exit_code`.
3. **Typing inside a split-view reply box.** Pressing `a`, `d`, `j`, `k`, `o` or `r` there must type letters, not allow, deny or move.
   Tests: M7-T01 `letters_in_reply_box_do_not_trigger_shortcuts` and `jk_any_case`.
4. **Vietnamese search input.** The same word may be typed composed or decomposed (`Đơn hàng` / `Đơn hàng`), with or without accents. Matches must be identical.
   Test: M7-T02 `fold_matches_composed_decomposed_and_d_bar`.
5. **Notification spam and wrong targets.** No toast for the session already open in a focused window. No repeat toast for a state the session was already in.
   Tests: M7-T05 `no_toast_for_open_focused_session` and `no_toast_without_state_change`.
6. **Odd usage numbers.** `used_percent > 100`, a missing `resets_at`, a reset time in the past, or no snapshot at all must not break the bar.
   Test: M7-T03 `provider_chip_levels_and_missing_data`.

---

### Task M7-T01: Split view + keys

> NOTE (M4-T09/T10, 17/11): the chat view's keys are `ChatView`'s: `A` / `D` answer the newest unanswered request (`pendingRequestId` in `features/chat/group.ts`) and are idle while typing, with an overlay open, and off the Chat tab; Esc stops the agent from `Composer` while its box is empty (it ignores Esc typed in another field). In the chat view the real run showed a trap, fixed in M4-T10's last DEVIATION: after Enter the box keeps the cursor, so a request that arrives takes it (from the empty box only) and gives it back when answered. A pane's reply box has the way out the spec gives it, Esc (S-SV-4), and does not lend the cursor: `r` or Enter go in, Esc comes out, A / D answer.

> DEVIATION (17/11): the ring sits on a **session**, not an index (the plan keeps an index). The panes are ordered by what needs the user, so a session that asks for a permission jumps to the front; an index would then hand the ring to another session and A would answer the wrong one. `SplitView` keeps `{ id, index }`: the ring follows the session, and when it leaves (done, filtered out) it stays at the same place or at the last pane. The filter resets it to the first pane, as the plan says. The order is the sidebar's activity order (needs-you, failed, working, the quiet, the newest first), so `state/sessions.ts` exports `activityRank`, and `needsYou` (the plan's one-liner, in `sidebar/status.ts`) now also backs `needsYouCount`.
> DEVIATION (17/11): the peeks are read by one hook in `SplitView.tsx` (`usePeeks`) and handed to the panes as a prop, not read by each pane: the keys A / D need the selected pane's pending request. Behaviour is the plan's: a read when a pane comes into view, one more 300 ms after the last `transcript-appended` or `session-changed` of that session (a burst is one read), nothing for a session without a pane, a late answer to an older read dropped, a failed read leaves the pane with its title and its box. A request is answered once even if the key is pressed twice before the pane has heard.
> DEVIATION (17/11): `useHotkey` calls `preventDefault` on every key it takes, so the `Enter` of the plan's key table would stop Enter from pressing a focused button (a pane's Allow, any card of the sidebar). The handler presses a focused `<button>` itself and focuses the reply box only when nothing else holds the cursor (test `Enter on a focused button still presses it`; it fails without that line). The grid filter has no `role` and the pills sit in a plain `div`, so `findAllByRole('group')` is the panes and nothing else, as the plan's tests count on.
> DEVIATION (17/11): panes of a terminal session and of a blank one keep the reply box (the plan's test wants one in every pane) but it is switched off with its own placeholder: `ChatRuntime::send` would start a chat agent next to the terminal's. Ctrl or Meta+Enter in a pane's box steers, as S-CH-6 says (the plan lists Enter only). A queued message flashes `grid.queued` and clears the box like a sent one; a failed send puts the text back and says why. The ⌨ button also flashes the keys when pressed, since a `title` is out of reach of the keyboard. The agent's last words are shown with their code fences, backticks and `**` removed. New keys beyond `grid.title` / `grid.queued`: `grid.all|need|running|sleeping`, `shortcuts`, `keys`, `reply`, `replyTo`, `noReply`, `empty`.
> DEVIATION (17/11): `session_peek` takes `session_id` (JS argument `sessionId`), as the plan says. The seed is untouched: `FakeApi.sessionPeek` works out the peek from the seed's transcripts with the core's rules (`fake.peek.test.ts`, 5 cases), so `s-perm` answers `req-1` as the plan's tests expect. The plan's sketches render `<SplitView />` without loading the sessions; the tests here load `useSessions` first, as `App` does (see the M2-T09 note). Tests: `peek.rs` 9 + `session_peek.rs` 2 (a peek that marked the session read, and one that read all rows instead of 200, were each made to fail on purpose), `layout.test.ts` 6, `SplitView.test.tsx` 35, `fake.peek.test.ts` 5.

**Files:**
- Create: `ui/src/features/grid/SplitView.tsx`, `ui/src/features/grid/GridPane.tsx`, `ui/src/features/grid/layout.ts`, `ui/src/features/grid/grid.css`
- Create (core): `crates/ac-core/src/sessions/peek.rs`
- Modify: `crates/ac-core/src/sessions/mod.rs` (`pub mod peek;` plus the `SessionService::peek` method)
- Modify: `crates/ac-core/src/model.rs` (`SessionPeek`, `PendingPermission`)
- Modify: `src-tauri/src/commands/sessions.rs` and `src-tauri/src/main.rs` (register `session_peek`)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts`
- Modify: `ui/src/app/App.tsx` (render `<SplitView/>` when `view === 'grid'`)
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts` (keys under `grid.*`)
- Test: unit tests in `peek.rs`, `ui/src/features/grid/layout.test.ts`, `ui/src/features/grid/SplitView.test.tsx`

**Interfaces:**
- Consumes: the table above.
- Produces:
  - `pub struct PendingPermission { request_id: String, tool: String, input_summary: String, deadline: String }`
  - `pub struct SessionPeek { session_id: String, pending_permission: Option<PendingPermission>, last_agent_text: Option<String>, last_error: Option<String> }`
  - `pub fn peek_from_items(session_id: &str, items: &[TranscriptItem]) -> SessionPeek`. Pure. Rules:
    - The pending permission is the last `PermissionRequested` whose `request_id` has no later `PermissionResolved`.
    - `input_summary` is `input.command`, else `input.file_path`, else the compact JSON of `input`. In every case it is truncated to 200 chars.
    - `last_agent_text` is the last `AssistantText`.
    - `last_error` is the last `Error`, but only if no `UserMessage` comes after it.
  - `impl SessionService { pub fn peek(&self, id: &str) -> Result<SessionPeek> }`. Reads the last 200 transcript rows and calls `peek_from_items`. It does **not** change `seen_seq`.
  - Tauri `session_peek(session_id) -> SessionPeek`; TS `Api.sessionPeek(id): Promise<SessionPeek>`.
  - `export function gridColumns(n: number): number`
  - `export type GridFilter = 'all' | 'need' | 'running' | 'sleeping'`
  - `export function filterGrid(sessions: Session[], f: GridFilter, hostId: string | null): Session[]`. Excludes `state === 'done'`. Filters:
    - `need` = `needsYou`
    - `running` = `working`
    - `sleeping` = `sleeping`
  - `export function SplitView(): JSX.Element`

**Behaviour:**

Top bar:
- `t('grid.title', { n })`.
- Four filter pills with counts. They are buttons with `aria-pressed`.
- A ⌨ button whose tooltip lists the keys.

Grid:
- CSS `grid-template-columns: repeat(gridColumns(n), minmax(0,1fr))` and `grid-auto-rows: minmax(150px, 1fr)`.
- Each pane loads `sessionPeek` on mount. It reloads 300 ms (debounced) after a `transcript-appended` event or a `session-changed` event for that session.

Pane (`GridPane`, `role="group"`, `aria-label` = session title, `data-session-id`, `data-selected`):
- Line 1: title and state chip.
- One block: the pending permission (tool + `input_summary` in monospace), else `last_error` in red, else `last_agent_text` clamped to 3 lines with CSS `line-clamp`.
- Allow / Deny buttons when a permission is pending. They call `sessionPermission(id, request_id, {type:'allow'})` or `{type:'deny', reason:null}`. Use the serde shape of `PermissionDecision` exported by ts-rs.
- An always-visible reply input. Enter calls `sessionSend(id, text, [], false)`. A `Queued` outcome flashes `t('grid.queued')`; a `Sent` outcome clears the box.

Selection is held in a local index (`selected`), shown as a 2px accent ring, and resets to 0 when the filter changes.

Keys, all registered with `useHotkey` and active only while `view === 'grid'`:

| Key | Action |
|---|---|
| ArrowLeft / ArrowRight | ∓1 |
| ArrowUp / ArrowDown | ∓columns |
| `j` / `J` | +1 |
| `k` / `K` | −1 |
| `a` / `A` | allow the selected pane |
| `d` / `D` | deny the selected pane |
| `r`, `R` or Enter | focus the pane's reply input |
| `o` / `O` | `openSession(id)` |
| Esc inside a reply input | blur it |

The selection is clamped to the range. The hotkeys use the default `allowInInput: false`, so letters typed in an input are never captured.

- [x] **Step 1: Write the failing tests**

```rust
// peek.rs
#[test] fn peek_finds_unresolved_permission_and_last_text() {
    let items = vec![
        item(1, AgentEvent::AssistantText { id: "m1".into(), text: "hello".into() }),
        item(2, AgentEvent::PermissionRequested { request_id: "req-1".into(), tool: "Bash".into(), input: json!({"command":"git push"}), reason: None, deadline: "2026-11-16T10:00:00Z".into() }),
        item(3, AgentEvent::PermissionResolved { request_id: "req-1".into(), decision: PermissionDecision::Allow, auto: false }),
        item(4, AgentEvent::PermissionRequested { request_id: "r2".into(), tool: "Write".into(), input: json!({"file_path":"C:\\w\\a.txt"}), reason: None, deadline: "2026-11-16T10:05:00Z".into() }),
    ];
    let p = peek_from_items("s1", &items);
    let pp = p.pending_permission.unwrap();
    assert_eq!((pp.request_id.as_str(), pp.input_summary.as_str()), ("r2", "C:\\w\\a.txt"));
    assert_eq!(p.last_agent_text.as_deref(), Some("hello"));
}
#[test] fn peek_clears_error_after_user_message() {
    let p = peek_from_items("s", &[item(1, AgentEvent::Error { message: "boom".into() }),
        item(2, AgentEvent::UserMessage { text: "retry".into(), attachments: vec![], steered: false })]);
    assert_eq!(p.last_error, None);
}
```
(`item(seq, ev)` is a local test helper that builds a `TranscriptItem`.)

```ts
// layout.test.ts
test('grid_columns_by_count', () => {
  expect([1,4,5,9,10,16,17,40].map(gridColumns)).toEqual([2,2,3,3,4,4,5,5]);
});
test('filter_grid_excludes_done_and_applies_host', () => { /* sessions in every state, two hosts → 'all' excludes done; 'need' = needs_permission, error, unread waiting_input; host filter keeps only that host */ });
```

```tsx
// SplitView.test.tsx — the seed (M2-T05) has ≥3 non-done sessions; FakeApi.sessionPeek('s-perm') returns the pending `req-1`
test('jk_any_case', async () => {
  renderWithApi(<SplitView />);
  const panes = await screen.findAllByRole('group');
  await userEvent.keyboard('J');  expect(panes[1]).toHaveAttribute('data-selected', 'true');
  await userEvent.keyboard('j');  expect(panes[2]).toHaveAttribute('data-selected', 'true');
  await userEvent.keyboard('K');  expect(panes[1]).toHaveAttribute('data-selected', 'true');
});
test('a_allows_selected_pane', async () => {
  const { api, user } = renderWithApi(<SplitView />);
  const panes = await screen.findAllByRole('group');
  const i = panes.findIndex(p => p.dataset.sessionId === 's-perm');
  for (let k = 0; k < i; k++) await user.keyboard('j');
  expect(panes[i]).toHaveAttribute('data-selected', 'true');
  await user.keyboard('a');
  expect(api.calls.find(c => c.name === 'sessionPermission')?.args).toEqual(['s-perm', 'req-1', { type: 'allow' }]);
});
test('letters_in_reply_box_do_not_trigger_shortcuts', async () => {
  const { api } = renderWithApi(<SplitView />);
  const box = (await screen.findAllByRole('textbox'))[0];
  await userEvent.type(box, 'adjkor');
  expect(box).toHaveValue('adjkor');
  expect(api.calls.some(c => c.name === 'sessionPermission')).toBe(false);
});
test('reply_box_always_visible_and_enter_sends', async () => {
  const { api } = renderWithApi(<SplitView />);
  const panes = await screen.findAllByRole('group');
  panes.forEach(p => expect(within(p).getByRole('textbox')).toBeVisible());
  await userEvent.type(within(panes[0]).getByRole('textbox'), 'go on{Enter}');
  expect(api.calls.find(c => c.name === 'sessionSend')?.args).toEqual([PANE0_SID, 'go on', [], false]);
});
test('shortcuts_blocked_while_overlay_open', async () => { /* useOverlayStore.getState().openOverlay('x'); press 'a' → no sessionPermission call */ });
test('o_opens_selected_session', async () => { /* press 'o' → useUi.getState().currentSessionId === PANE0_SID and view === 'chat' */ });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features peek`, then `npm --prefix ui test -- src/features/grid`.

Expected: unresolved `peek_from_items`; `Cannot find module './layout'` and `'./SplitView'`.

- [x] **Step 3: Implement the core side**

`peek_from_items`, `SessionService::peek`, `session_peek`, `Api.sessionPeek`, and the FakeApi peek. The seed holds a peek per session with one pending permission `r1`.

- [x] **Step 4: Implement the UI side**

`gridColumns`, `filterGrid`, `SplitView`, `GridPane`, `grid.css` (mockup `.gridv` / `.mini` look), the i18n keys, and the App mount.

- [x] **Step 5: Run them and confirm they pass**

Run: `cargo test -p ac-core --all-features peek` and `npm --prefix ui test -- src/features/grid`
Expected: every test passes.

- [x] **Step 6: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 7: Commit**

```bash
git add crates/ac-core/src src-tauri/src ui/src/features/grid ui/src/ipc ui/src/app/App.tsx ui/src/i18n ui/src/bindings
git commit -m "feat(M7-T01): split view with in-place answers and grid shortcuts"
```

---

### Task M7-T02: Command palette (Ctrl K)

**Files:**
- Create: `ui/src/features/palette/Palette.tsx`, `ui/src/features/palette/search.ts`, `ui/src/features/palette/palette.css`
- Modify: `ui/src/state/ui.ts` (`settingsSection` and `openSettings` already exist from M0-T06 as `string`; narrow both to `SettingsSection`. `SettingsSection` is `'general' | 'agents' | 'accounts' | 'notifications' | 'git' | 'projects' | 'hosts' | 'shortcuts' | 'about'` per S-SE-1; M9 reads it.)
- Modify: `ui/src/app/App.tsx` (mount `<Palette/>`; register `Ctrl+K` with `allowInInput: true`). The title-bar search pill from M0-T07 calls `useUi.setPaletteOpen(true)`.
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts` (keys under `palette.*`, plus `settings.section.*` names if missing)
- Test: `ui/src/features/palette/search.test.ts`, `ui/src/features/palette/Palette.test.tsx`

**Interfaces:**
- Produces:
  - `export function fold(text: string): string`: `text.normalize('NFD').replace(/\p{M}/gu, '').replace(/đ/gi, 'd').toLowerCase()`
  - `export type PaletteItem = { id: string; title: string; sub?: string; badge: string; kbd?: string; icon?: IconName; status?: Session['state']; run: () => void }`
  - `export type Group = { id: 'recent' | 'sessions' | 'projects' | 'actions' | 'create'; label: string; items: PaletteItem[] }`
  - `export type PaletteData = { sessions: Session[]; projects: Project[]; actions: PaletteItem[]; onCreate: (name: string) => void }`
  - `export function buildResults(query: string, data: PaletteData, t: TFn): Group[]`
  - `export function Palette(): JSX.Element | null`

**`buildResults` rules (S-PA-1/2):**
- Empty query. Groups in this order:
  - `recent`: up to 6 sessions; needs-you first, then `updated_at` descending.
  - `projects`: up to 6, visible projects only.
  - `actions`: up to 6.
- Non-empty query `q`. Match `fold(q)` as a substring of `fold` over:
  - sessions: title, branch, ticket, project name;
  - projects: name;
  - actions: title.

  Groups in this order:
  - `sessions`: up to 8.
  - `projects`.
  - `actions`: up to 8.
  - `create`: **always last**, one item `t('palette.create', { name: q.trim() })` whose `run` calls `onCreate(q.trim())`.
- Groups with no items are dropped. The create group is never dropped while `q.trim() !== ''`.

**Actions list** (built in `Palette.tsx`):
- Split view
- Create worktree (`Ctrl+N`)
- Add project
- Toggle theme
- Switch language
- Toggle sidebar (`Ctrl+B`)
- One "Settings › <section>" item per `SettingsSection`, which calls `openSettings(section)`.

**Palette UI:**
- It is not the generic `Modal`. It is a `role="dialog"` with `aria-modal` placed at 12vh from the top, 640px wide.
- It registers itself in `useOverlayStore` while open.
- The input is a combobox with `aria-controls` pointing at the listbox, and each row is `role="option"` with `aria-selected`.
- Keys:
  - ↑ / ↓ move with wrap-around.
  - Enter runs the selected item and closes.
  - Esc closes.
  - Mouse hover selects.
  - The selection resets to 0 when the query changes.
- Footer: `↑ ↓ {t('palette.move')}  Enter {t('palette.open')}  Esc {t('palette.close')}`.
- When there are no results, show `t('palette.empty')`.

- [x] **Step 1: Write the failing tests**

```ts
test('fold_matches_composed_decomposed_and_d_bar', () => {
  expect(fold('Đơn hàng')).toBe('don hang');
  expect(fold('Đơn hàng'.normalize('NFD'))).toBe('don hang');
  expect(fold('ĐƠN HÀNG')).toBe('don hang');
});
test('empty_query_shows_recent_projects_actions', () => {
  const g = buildResults('', data(), t);
  expect(g.map(x => x.id)).toEqual(['recent', 'projects', 'actions']);
  expect(g[0].items[0].id).toBe(NEEDS_YOU_SID);
});
test('query_matches_branch_and_ticket_and_puts_create_last', () => {
  const g = buildResults('stt-69', data(), t);
  expect(g.at(-1)!.id).toBe('create');
  expect(g[0].id).toBe('sessions');
  expect(g[0].items.map(i => i.id)).toContain(TICKET_SID);
});
test('create_row_runs_onCreate_with_trimmed_query', () => {
  const onCreate = vi.fn();
  buildResults('  triton ', { ...data(), onCreate }, t).at(-1)!.items[0].run();
  expect(onCreate).toHaveBeenCalledWith('triton');
});
test('caps_sessions_at_8_when_searching', () => { /* 20 matching sessions → 8 */ });
```

```tsx
test('ctrl_k_opens_and_enter_runs_selected', async () => {
  renderWithApi(<App />);
  await userEvent.keyboard('{Control>}k{/Control}');
  const input = screen.getByRole('combobox');
  await userEvent.type(input, 'thong bao');
  await userEvent.keyboard('{Enter}');
  expect(useUi.getState()).toMatchObject({ view: 'settings', settingsSection: 'notifications', paletteOpen: false });
});
test('arrow_keys_wrap', async () => { /* ArrowUp from index 0 selects the last option (aria-selected) */ });
test('esc_closes_and_ctrl_n_blocked_while_open', async () => { /* while open, Ctrl+N does not open the create dialog; Esc closes */ });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/palette`
Expected: FAIL, `Cannot find module './search'`.

- [x] **Step 3: Implement `search.ts`, `Palette.tsx`, `palette.css`, the `useUi` additions, the App wiring and the i18n keys**

- [x] **Step 4: Run them and confirm they pass**

Run: `npm --prefix ui test -- src/features/palette`
Expected: every test passes.

- [x] **Step 5: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 6: Commit**

```bash
git add ui/src/features/palette ui/src/state/ui.ts ui/src/app/App.tsx ui/src/i18n
git commit -m "feat(M7-T02): Ctrl K palette with diacritic-insensitive search"
```

---

### Task M7-T03: Usage tracking + status bar

> NOTE (17/11): done: core part (Codex), then `usage_list`, `useUsage`, the status bar, its popover and the session counts (implementer B, `m6/ui`).
> NOTE (M7-T03, 17/11): the pieces later tasks touch. `StatusBar` moved from `ui/src/app/` to `ui/src/features/statusbar/` (the M0 placeholder and its CSS are gone; `App` imports the new one). It loads the usage itself when it mounts (`useUsage.load()`), and `wireStores` calls `subscribeUsage(api)` for `usage-changed`, so a test that renders `<StatusBar />` alone calls `subscribeUsage(api)` too. `FakeApi` keeps `seed.usage: UsageSnapshot[]` (claude 82 % on `acc-claude`, codex 16 % on `acc-codex`, both `seven_day`, resets in the future); `EventPayload` gained `"usage-changed"`. `UsagePopover` is the shared `Menu` over the pressed chip (`placement="above"`), its rows come from `useUsage` and `accountsList()`. The keep-awake button writes the answer of `settingsSet` into `useSettings`, so it works without `wireStores`. `status.*` i18n keys hold the chip, window, reset, awake and count texts (the window labels are `status.window.five_hour|seven_day|seven_day_opus`; any other window shows its own name).
> DEVIATION: `ui/src/ui/Menu.tsx` (not in the file list) gains an optional `placement?: "below" | "above"` (default below, test `placement above puts the menu over its anchor…`): the bar is at the bottom of the window, where a menu "under the anchor" is pushed back up over the chip itself.
> DEVIATION: `chips.ts` also exports `chipLevel(percent)` and `resetLine(iso, now, lang)` (the popover's "resets 18:00" / "resetting" line; `formatReset` is the plan's bare time). The percent shown is rounded first and the level is judged on that number, as the plan's test needs (79.6 reads 80 % and warns); a reading that is not a number is ignored.

- [x] Core: write and run failing Rust usage tests before implementation.
- [x] Core: `UsageTracker`, `account_for_usage`, `Core.usage`, `ChatRuntime::set_usage` (OnceLock), RateLimit recording without transcript persistence, IPC model/event and generated binding.
- [x] Core: Rust usage tests pass.

**Files:**
- Create: `crates/ac-core/src/usage.rs`
- Modify: `crates/ac-core/src/lib.rs` (`Core.usage: Arc<UsageTracker>`; `Core::open` calls `chat.set_usage(usage.clone())`)
- Modify: `crates/ac-core/src/sessions/runtime_chat.rs`: add `pub fn set_usage(&self, u: Arc<UsageTracker>)` (`OnceLock`). The `Event(RateLimit)` arm replaces its `tracing::debug!` with `usage.record(...)` for `account_for_usage(session.account_id, provider, &accounts.list()?)`, and still does not persist the event (ARCHITECTURE §5.1).
- Modify: `src-tauri/src/commands/` (add `usage.rs`: `usage_list`), `src-tauri/src/main.rs`
- Create: `ui/src/state/usage.ts` (`useUsage`), `ui/src/features/statusbar/StatusBar.tsx`, `ui/src/features/statusbar/UsagePopover.tsx`, `ui/src/features/statusbar/chips.ts`, `ui/src/features/statusbar/statusbar.css`
- Modify: `ui/src/app/App.tsx` (replace the M0-T07 status-bar placeholder with `<StatusBar/>`)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts`
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts` (keys under `status.*`)
- Test: unit tests in `usage.rs`, `ui/src/features/statusbar/chips.test.ts`, `ui/src/features/statusbar/StatusBar.test.tsx`

**Interfaces:**
- Produces:
  - `pub struct UsageTracker`
    - `new(db: Arc<Db>, sink: Arc<dyn EventSink>) -> Self` (`Core.db` is already `Arc<Db>` since M0-T04).
    - `record(&self, account_id: &str, provider: Provider, window: &str, used_percent: f64, resets_at: Option<String>) -> Result<()>`: UPSERT on `(account_id, window)`, `observed_at = now`, then emit `CoreEvent::UsageChanged(UsageSnapshot)`.
    - `list(&self) -> Result<Vec<UsageSnapshot>>`
  - `pub fn account_for_usage(session_account: Option<&str>, provider: Provider, accounts: &[Account]) -> Option<String>`. Returns the session's account, else the provider's `is_default` account, else `None`. When it returns `None`, nothing is recorded (`// ponytail: no account → no usage row`).
  - Tauri `usage_list() -> Vec<UsageSnapshot>`; TS `Api.usageList(): Promise<UsageSnapshot[]>`; event `usage-changed`.
  - `useUsage`: `{ byKey: Record<string, UsageSnapshot>; load(): Promise<void> }`. The key is `${account_id}|${window}`, and the store is updated on `usage-changed`.
  - `export type ChipLevel = 'ok' | 'warn' | 'bad'`
  - `export function providerChip(snaps: UsageSnapshot[]): { provider: Provider; percent: number; level: ChipLevel }[]`. One entry per provider that has at least one snapshot. `percent` is `Math.round(max used_percent)`. `level` is `bad` at ≥100 and `warn` at ≥80. Order: claude, then codex.
  - `export function sessionCounts(sessions: Session[]): { working: number; needYou: number }`
  - `export function formatReset(iso: string | null, now: Date, lang: Language): string`. Returns `''` for null. Today → `HH:mm`. Another day → `dd/MM HH:mm`. A time in the past → `t('status.resetPending')`.
  - `export function StatusBar(): JSX.Element`

**Status bar layout** (24px, `role="contentinfo"`, mockup `.sbar`):
- Left: one `<button>` chip per `providerChip` entry (`Claude 82%`). The class reflects the level. Clicking opens `UsagePopover` (a `Menu`-style popover anchored to the chip).
- `UsagePopover`:
  - One row per account and window: account label (from `accountsList()`), a window label, a bar, the percent, and `formatReset`.
  - Window labels come from `status.window.five_hour | seven_day | seven_day_opus` (Codex windows are named by length too, PROTOCOLS §4), falling back to the raw name.
  - The bar width is `min(100, used_percent)`.
  - A separator, then "Manage accounts…", which calls `openSettings('accounts')`.
- Right:
  - A keep-awake button: `t('status.awake.' + mode)`. Clicking cycles auto → on → off → auto through `settingsSet({ keep_awake })`. The backend effect arrives in M7-T04.
  - Session counts: `t('status.counts', { working, needYou })`, hidden when both are 0.

- [x] **Step 1: Write the failing tests**

```rust
#[test] fn record_upserts_and_emits() {
    let db = Arc::new(Db::open_in_memory().unwrap()); let sink = RecordingSink::new();
    insert_account(&db, "acc1", "claude");
    let u = UsageTracker::new(db.clone(), sink.clone());
    u.record("acc1", Provider::Claude, "seven_day", 50.0, None).unwrap();
    u.record("acc1", Provider::Claude, "seven_day", 82.0, Some("2026-11-20T00:00:00Z".into())).unwrap();
    let l = u.list().unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].used_percent, 82.0);
    assert_eq!(sink.events().iter().filter(|e| matches!(e, CoreEvent::UsageChanged(_))).count(), 2);
}
#[test] fn account_for_usage_falls_back_to_default() {
    let accs = vec![acc("a", Provider::Claude, false), acc("b", Provider::Claude, true), acc("c", Provider::Codex, true)];
    assert_eq!(account_for_usage(Some("a"), Provider::Claude, &accs).as_deref(), Some("a"));
    assert_eq!(account_for_usage(None, Provider::Claude, &accs).as_deref(), Some("b"));
    assert_eq!(account_for_usage(None, Provider::Codex, &[]), None);
}
```

```ts
test('provider_chip_levels_and_missing_data', () => {
  expect(providerChip([])).toEqual([]);
  expect(providerChip([snap('a','claude','seven_day',79.6), snap('b','claude','five_hour',12), snap('c','codex','seven_day',140)]))
    .toEqual([{ provider: 'claude', percent: 80, level: 'warn' }, { provider: 'codex', percent: 140, level: 'bad' }]);
});
test('format_reset_today_other_day_and_past', () => { /* now = 2026-11-16T10:00 local → same-day 18:00 → "18:00"; 2026-11-20 → "20/11 …"; past → t('status.resetPending') */ });
test('session_counts', () => { /* 2 working, 1 needs_permission, 1 error → { working: 2, needYou: 2 } */ });
```

```tsx
test('status_bar_shows_chips_counts_and_cycles_keep_awake', async () => {
  const { api } = renderWithApi(<StatusBar />);
  expect(await screen.findByRole('button', { name: /claude 82%/i })).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: /awake|thức/i }));
  expect(api.calls.find(c => c.name === 'settingsSet')?.args[0]).toEqual({ keep_awake: 'on' });
});
test('usage_changed_event_updates_chip', async () => { /* api.emit('usage-changed', snap codex 91) → button "Codex 91%" has class warn */ });
test('popover_lists_accounts_and_manage_link', async () => { /* click chip → rows per account; click "Manage accounts…" → useUi.settingsSection === 'accounts' */ });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features usage`, then `npm --prefix ui test -- src/features/statusbar`. Expected: unresolved imports / missing modules.

- [x] **Step 3: Implement the backend**

`UsageTracker`, `account_for_usage`, the `Core` field, the ChatRuntime routing, `usage_list` and the FakeApi. The seed holds snapshots claude 82% (seven_day) and codex 16% (seven_day).

- [x] **Step 4: Implement the UI**

`useUsage` (load on App start plus the event subscription), `chips.ts`, `StatusBar`, `UsagePopover`, the CSS (mockup `.sbar`, `.sbi`, `.usg`) and the i18n keys.

- [x] **Step 5: Run them and confirm they pass**

Run: `cargo test -p ac-core --all-features usage` and `npm --prefix ui test -- src/features/statusbar`.

- [x] **Step 6: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 7: Commit**

```bash
git add crates/ac-core/src src-tauri/src ui/src/state/usage.ts ui/src/features/statusbar ui/src/app/App.tsx ui/src/ipc ui/src/i18n ui/src/bindings
git commit -m "feat(M7-T03): usage tracking from rate-limit events and status bar"
```

---

### Task M7-T04: Keep awake (Windows API) + setting

> NOTE (17/11): done: core part (Codex); nothing was left to build for this task. `Core::open` wraps the sink in `PowerSink`, so the keep-awake button of M7-T03 (`settingsSet({ keep_awake })` → `SettingsChanged`) is all that drives it in the app: no src-tauri or ui change, and the Settings page (M9-T01) only has to call the same `settingsSet`. Checked in the real desktop app (implementer B, debug build, own app-data folder): the button cycles Auto → On → Off → Auto and the core saves each step (`settings_get` answers `on`, `off`, `auto`).
> DEVIATION: Step 5 was not done with `powercfg /requests`: it needs an administrator terminal, and this session has none. The same number is read without admin through `CallNtPowerInformation(SystemExecutionState)` (level 16; bit 0 is `ES_SYSTEM_REQUIRED`): a throwaway process that calls `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` makes it read 1 and releasing makes it 0. It is the OR of every process on the machine, so it only shows the app's own hold when nothing else holds the PC awake (a playing video held it at 3, system and display, for the first runs).
> NOTE (M7-T04, 17/11): result, on a quiet machine (the reading was 0 before the app started), in the real desktop app (debug build, its own app-data folder, a blank-terminal session) driven through the status bar's button: Auto and idle → 0; click 1, On → 1; click 2, Off → 0; click 3, Auto and idle → 0; Auto while the session's shell was printing (state `working`) → 1; Auto once the shell went quiet (`waiting_input`) → 0 on the first reading; On again while idle → 1; app closed → 0 (the hold goes with the process). An earlier run read 1 after the session went quiet: another process on the machine was holding the PC awake at that moment (the reading went 3, 1, 0 by itself while the script waited), and the repeat run reached 0. The scripts that drove this are not in the repo.

- [x] Core verification: `cargo check -p agent-console --offline`, workspace/all-targets/all-features clippy with `-D warnings`, and format check pass. Full offline core tests have only the three known sandbox git-clone failures (`CreateFileMapping`, Win32 error 5). Admin `powercfg /requests` manual check remains TODO.

**Files:**
- Create: `crates/ac-core/src/power.rs`
- Modify: `crates/ac-core/src/lib.rs` (`Core.power: Arc<Mutex<KeepAwakeGuard>>`). `Core::open` builds it with `Win32Power` on Windows and `NoopPower` elsewhere, and wraps the sink it was given in a `PowerSink` before passing it to any service.
- Modify: `crates/ac-core/Cargo.toml`: `windows-sys` with the feature `Win32_System_Power`, `[target.'cfg(windows)'.dependencies]` only.
- No service changes: `pub struct PowerSink { inner: Arc<dyn EventSink>, power: Arc<Mutex<KeepAwakeGuard>>, db: Arc<Db> }` implements `EventSink`. It forwards every event to `inner`; on `SessionChanged` or `SettingsChanged` it then calls `power.lock().set(keep_awake, any_working)`. `keep_awake` comes from the `SettingsChanged` payload, or is read from the `settings` table; `any_working` = one `SELECT EXISTS(SELECT 1 FROM sessions WHERE state = 'working')`. Test `power_sink_holds_while_working` (records `hold` calls through a fake backend).
- Test: unit tests in `power.rs`

**Interfaces:**
- Produces:
  - `pub fn should_hold(mode: KeepAwake /* settings enum: Auto | On | Off */, any_working: bool) -> bool`. Rules: `On` → true, `Off` → false, `Auto` → `any_working`.
  - `pub trait PowerBackend: Send { fn hold(&mut self, on: bool); }`
  - `pub struct KeepAwakeGuard { backend: Box<dyn PowerBackend>, holding: bool }` (the settings enum keeps the name `KeepAwake`)
    - `new(backend) -> Self`
    - `set(&mut self, mode, any_working: bool)`: calls `backend.hold` only when the decision changes.
    - `release(&mut self)`: called on app exit, in M9-T04.
  - `pub struct Win32Power` (cfg windows). `new()` spawns one `std::thread` that owns the execution state and receives `bool` over an `mpsc` channel. On `true` it calls `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`; on `false`, `SetThreadExecutionState(ES_CONTINUOUS)`. `Drop` sends `false` and joins.
  - `pub struct NoopPower`


- [x] **Step 1: Write the failing tests**

```rust
#[test] fn should_hold_rules() {
    assert!(should_hold(Mode::On, false));
    assert!(!should_hold(Mode::Off, true));
    assert!(should_hold(Mode::Auto, true));
    assert!(!should_hold(Mode::Auto, false));
}
struct Fake(Arc<Mutex<Vec<bool>>>);
impl PowerBackend for Fake { fn hold(&mut self, on: bool) { self.0.lock().unwrap().push(on) } }
#[test] fn set_only_calls_backend_on_change() {
    let log = Arc::new(Mutex::new(vec![]));
    let mut k = KeepAwakeGuard::new(Box::new(Fake(log.clone())));
    k.set(Mode::Auto, true); k.set(Mode::Auto, true); k.set(Mode::Auto, false); k.set(Mode::Off, false);
    assert_eq!(*log.lock().unwrap(), vec![true, false]);
}
#[cfg(windows)] #[test] fn win32_backend_calls_from_one_dedicated_thread() {
    // Win32Power records the ThreadId of each call in a test-only field.
    let mut w = Win32Power::new();
    w.hold(true); w.hold(false); w.hold(true);
    let ids = w.thread_ids_for_test();
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|id| *id == ids[0]));
    assert_ne!(ids[0], std::thread::current().id());
}
```

`thread_ids_for_test` is `#[cfg(test)]`. The worker thread pushes `std::thread::current().id()` into a shared `Arc<Mutex<Vec<ThreadId>>>` before each call; `hold` waits for an ack so the test is not racy.

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features power`. Expected: unresolved `power`.

- [x] **Step 3: Implement `power.rs`, `PowerSink` and the Core field**

- [x] **Step 4: Run them and confirm they pass**

Run: `cargo test -p ac-core --all-features power`. Expected: 4 passed (3 on non-Windows).

- [x] Core: all four named Rust tests written and observed failing before implementation, then passing on Windows (including dedicated-thread calls).

- [x] **Step 5: Manual check (Windows)** (done through `CallNtPowerInformation` instead of `powercfg`: see the DEVIATION and the NOTE above)

Steps:
1. With `keep_awake = on`, run `powercfg /requests` in an admin terminal: `agent-console.exe` is listed under SYSTEM.
2. Set Off: it disappears.

Write the outcome in the commit body.

- [x] **Step 6: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 7: Commit**

```bash
git add crates/ac-core/src/power.rs crates/ac-core/src/lib.rs crates/ac-core/Cargo.toml crates/ac-core/src/sessions
git commit -m "feat(M7-T04): keep the PC awake while sessions work"
```

---

### Task M7-T05: Windows notifications

> NOTE (17/11): done: core part (Codex), then `Notifier`, `NotifyingSink`, the plugin, focus tracking, the two commands, the Api/FakeApi methods and the App wiring (implementer B, `m6/ui`).
> NOTE (M7-T05, 17/11): facts for later tasks. Dependency: `tauri-plugin-notification` 2.8.1 (`src-tauri/Cargo.toml` says `"2"`; `Cargo.lock` grows by about 530 lines because the other platforms' backends are listed; only the WinRT one is built) and the capability `notification:default`; the UI needs no JS package, the toasts are made in Rust. `src-tauri/src/notify.rs` holds `Notifier` (the plan's four fields, built with `Notifier::new(focused)`; `seed(&sessions)`, `forget(id)`, `set_open_session`, `set_focused(focused, now) -> Option<String>`, `on_session(&session, settings, now) -> Option<(NotifyKind, Language)>`), `NotifyingSink::new(inner, notifier, app)`, `show(app, title, body)` and `test_text(language)`; `bridge::event_sink(app, notifier)` builds the sink `Core::open` gets, `main.rs` manages `Arc<Notifier>`, seeds it from `sessions.list()` after the core opens and forwards `WindowEvent::Focused` of the `main` window to `set_focused`. A session never seen before counts as `Starting`; the settings (prefs and language) are read from the core only when a session enters `NeedsPermission` or `WaitingInput`, and not at all while `Core::open` is still recovering sessions (no toast then). The commands are `ui_set_open_session(session_id: Option<String>)` and `notify_test()` (title "Agent Console", body "Thông báo thử nghiệm" / "Test notification"), both in `src-tauri/src/commands/notify.rs`. In the UI, `App` reports `view === "chat" ? currentSessionId : null` through `uiSetOpenSession` (only once the app is ready) and opens the session of an `open-session` event with `useUi.openSession`. While the app is not installed, Windows shows the toasts under the PowerShell app id (the plugin's behaviour in development); the installed app (M9-T05) gets its own.
> DEVIATION: Step 5 was done on a throwaway blank-terminal session, not on a Claude session (the real `claude` is never started here). In the real desktop app (debug build, own identifier, 34 checks): `notify_test` resolves and Windows lists the toast (`Agent Console | Thông báo thử nghiệm`); a shell that rings the bell and goes quiet (`working` → `waiting_input`, unread) while another view is open earns `e2e | Đã xong lượt, đang chờ bạn`, and a later change that is not a new state earns no second one. The banner itself could not be seen: a full-screen video was on the primary display, so Windows kept the toasts in the Action Center (read back through `ToastNotificationManager.History`). "Click the toast → the app focuses that session" could not be tried: Windows would not give the window the focus when a background script asked (`is_focused` stayed false), so no `Focused(true)` reached the app; that path is covered by the unit tests `focus_within_a_minute_of_a_toast_opens_that_session_once` and `focus_after_a_minute_opens_nothing_and_the_last_toast_wins` (Rust) and `open_session_event_opens_it` (UI).
> DEVIATION: an existing test asserted `api.calls.at(-1)` after leaving the chat (`ChatView.test.tsx`, "leaving chat blurs focus"): `App` now also calls `uiSetOpenSession` there, so it asks for the last `sessionFocus` call instead.

- [x] Core: write and run the six failing `notify_rules` tests before implementation.
- [x] Core: pure notification rules/text, TS-exported `NotifyKind` and generated binding.
- [x] Core: all six notification-rule tests pass.

**Files:**
- Create: `crates/ac-core/src/notify_rules.rs` (pure)
- Create: `src-tauri/src/notify.rs` (`Notifier` + `NotifyingSink`)
- Modify: `src-tauri/src/bridge.rs` (wrap `TauriSink` in `NotifyingSink`)
- Modify: `src-tauri/src/main.rs`:
  - register the notification plugin;
  - track main-window focus via `WindowEvent::Focused`;
  - register the commands `ui_set_open_session` and `notify_test`.
- Modify: `src-tauri/capabilities/default.json` (notification permissions)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`
- Modify: `ui/src/app/App.tsx`:
  - call `api.uiSetOpenSession(view === 'chat' ? currentSessionId : null)` whenever those values change;
  - listen to `open-session`.
- Test: unit tests in `notify_rules.rs`, `ui/src/app/openSession.test.tsx`

**Interfaces:**
- Produces:
  - `pub enum NotifyKind { Permission, TurnDone }` (TS-exported)
  - `pub struct NotifyPrefs { pub permission: bool, pub turn_done: bool }` (from `Settings.notify_permission` / `notify_turn_done`)
  - `pub fn should_notify(prev: SessionState, next: SessionState, unread: bool, window_focused: bool, open_session: Option<&str>, session_id: &str, prefs: &NotifyPrefs) -> Option<NotifyKind>`
    1. If `prev == next`, return `None`.
    2. If `window_focused && open_session == Some(session_id)`, return `None`.
    3. If `next == NeedsPermission && prefs.permission`, return `Some(Permission)`.
    4. If `next == WaitingInput && prev ∈ {Working, NeedsPermission} && unread && prefs.turn_done`, return `Some(TurnDone)`.
    5. Otherwise, return `None`.
  - `pub fn notification_text(kind: NotifyKind, lang: Language, title: &str) -> (String, String)`. It returns (title, body):
    - Permission: vi "Cần bạn cho phép", en "Needs your permission".
    - TurnDone: vi "Đã xong lượt, đang chờ bạn", en "Finished its turn and is waiting for you".
  - `Notifier` (src-tauri), with these fields:
    - `prev: Mutex<HashMap<String, SessionState>>`
    - `focused: AtomicBool`
    - `open_session: Mutex<Option<String>>`
    - `pending_open: Mutex<Option<(String, Instant)>>`
  - `NotifyingSink { inner: Arc<dyn EventSink>, notifier: Arc<Notifier> }`. On `CoreEvent::SessionChanged(s)` it evaluates `should_notify` and shows the toast, then always forwards to `inner`.
  - Click handling: the Tauri notification plugin has no reliable desktop click callback. So when the window gains focus within 60 s of a toast, emit the UI event `open-session { id }` for the last notified session, then clear it (`// ponytail: focus-after-toast heuristic; switch to a click callback when the plugin offers one on Windows`).
  - Commands:
    - `ui_set_open_session(session_id: Option<String>)`
    - `notify_test()`: shows "Agent Console" / "Test notification" in the current language.
  - TS: `Api.uiSetOpenSession(id: string | null)` and `Api.notifyTest()`; event `'open-session': { id: string }`.

- [x] **Step 1: Write the failing tests**

```rust
const P: NotifyPrefs = NotifyPrefs { permission: true, turn_done: true };
use SessionState::*;
#[test] fn notifies_permission_when_unfocused() {
    assert_eq!(should_notify(Working, NeedsPermission, false, false, Some("s1"), "s1", &P), Some(NotifyKind::Permission));
}
#[test] fn no_toast_for_open_focused_session() {
    assert_eq!(should_notify(Working, NeedsPermission, true, true, Some("s1"), "s1", &P), None);
    assert_eq!(should_notify(Working, NeedsPermission, true, true, Some("s2"), "s1", &P), Some(NotifyKind::Permission));
}
#[test] fn no_toast_without_state_change() {
    assert_eq!(should_notify(NeedsPermission, NeedsPermission, true, false, None, "s1", &P), None);
}
#[test] fn turn_done_needs_unread_and_prior_work() {
    assert_eq!(should_notify(Working, WaitingInput, true, false, None, "s1", &P), Some(NotifyKind::TurnDone));
    assert_eq!(should_notify(Working, WaitingInput, false, false, None, "s1", &P), None);
    assert_eq!(should_notify(Starting, WaitingInput, true, false, None, "s1", &P), None);
}
#[test] fn prefs_switch_kinds_off() {
    let off = NotifyPrefs { permission: false, turn_done: false };
    assert_eq!(should_notify(Working, NeedsPermission, true, false, None, "s1", &off), None);
}
#[test] fn text_follows_language() {
    assert_eq!(notification_text(NotifyKind::Permission, Language::Vi, "UAT-95").1, "Cần bạn cho phép");
}
```

```tsx
// openSession.test.tsx
test('open_session_event_opens_it', async () => {
  const { api } = renderWithApi(<App />);
  act(() => api.emit('open-session', { id: SID }));
  expect(useUi.getState()).toMatchObject({ view: 'chat', currentSessionId: SID });
});
test('reports_open_session_to_backend', async () => { /* openSession(SID) → api.calls includes uiSetOpenSession(SID); set view 'grid' → uiSetOpenSession(null) */ });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features notify_rules`, then `npm --prefix ui test -- src/app/openSession.test.tsx`. Expected: unresolved module; missing Api methods.

- [x] **Step 3: Implement the rules**

`notify_rules.rs`, then `Notifier`/`NotifyingSink`, the plugin registration and capability, the focus tracking, the commands, the Api/FakeApi methods, and the App wiring.

- [x] **Step 4: Run them and confirm they pass**

Run the same commands. Expected: every test passes.

- [x] **Step 5: Manual check**

Steps:
1. Run `npm run tauri dev`.
2. Minimize the app.
3. Start a Claude session that needs a permission: a toast appears.
4. Click the toast: the app focuses on that session.
5. Check `notify_test` too: run `npm run tauri dev`, then in the devtools console run `await window.__TAURI_INTERNALS__.invoke('notify_test')`. The test toast appears.

Write the outcome in the commit body.

- [x] **Step 6: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 7: Commit**

```bash
git add crates/ac-core/src/notify_rules.rs crates/ac-core/src/lib.rs src-tauri ui/src/ipc ui/src/app
git commit -m "feat(M7-T05): Windows notifications for permission requests and finished turns"
```

---

### Task M7-T06: Details pane + Open in VS Code / Open folder

> NOTE (M2-T08, 17/11): `crates/ac-core/src/open.rs` and `src-tauri/src/commands/system.rs` already exist, with `open_in_editor` (`code.cmd <path>`, spawn without waiting) and the private `open_with(program, path)`, and `Api.openInEditor` is wired end to end. This task edits those files (the `code.cmd` call becomes `editor_command` + `interpret_editor_exit`, and it adds `open_folder`) instead of creating them; its `lib.rs` line `pub mod open;` is already there.
> NOTE (M7-T06, 17/11): done (implementer B, `m6/ui`). Core: `open.rs` now has `editor_command`, `interpret_editor_exit`, `open_in_editor` (checks the path, then `cmd /C code <path>` with `CREATE_NO_WINDOW`, waits up to 5 s), `explorer_should_report` and `open_folder`; `open_in_editor` and `open_folder` reject a missing path with `Path does not exist`. src-tauri: `open_folder` in `commands/system.rs` (the `open_in_editor` command already delegated). UI: `Api.openFolder`, `DetailsPane` (`aside.details`, so it sits in the grid cell `app/layout.css` gives it), `App` shows it only while Details is on, the chat view is showing and the open session exists (the `details-open` class follows), `details.*` keys, an `Icon` named `copy`. The note box is uncontrolled and keyed by the session's note, so a change made elsewhere (the Edit details dialog) replaces its text and a save does not loop. The pane hides Repo as well as Worktree, Branch and Base for a session without a worktree.
> DEVIATION: this task changes `ac-core` (the `open.rs` the plan itself asks for; the other core code of M6/M7 was left as Codex wrote it). Beyond the plan: on Windows `open_in_editor` first looks for `code.cmd`/`code.exe`… on the PATH (`code_on_path`). Measured on this machine (en-US Windows 11): `cmd /C <missing command>` exits with **1**, not 9009, and prints "… is not recognized …" in the language of the system, so on a Vietnamese Windows the "not recognized" test of `interpret_editor_exit` would never match; the PATH look-up gives the one clear message whatever the language. `interpret_editor_exit` still maps 9009 and "not recognized", and any other failure says its exit code and what `code` printed.
> DEVIATION: `open_folder` does not wait for Explorer's answer: a thread reaps the process and logs a code `explorer_should_report` finds unusual (anything but 0, 1 or none), so a success never shows as an error.
> NOTE (M7-T06, 17/11): tests. `crates/ac-core/tests/open_editor.rs` (Windows only, one function because it changes the PATH of the process) puts a stand-in `code.cmd` first on the PATH: a folder named `thư mục & dự án` arrives as one argument, a launcher that fails gives its exit code and message, no `code` gives the "Install 'code' command in PATH" text, and a launcher that is slow to answer is given up on after 5 s. In the real desktop app (9 checks, VS Code removed from its PATH, nothing opened): the pane shows the real fields, Copy path puts the worktree path on the clipboard, a note typed in it is saved by the core, "Mở trong VS Code" flashes the fix-it message, both commands refuse a folder that is gone, and a child session is listed and opens. Not tried: the success path of either button (it would open VS Code and an Explorer window on the user's screen).

**Files:**
- Create: `crates/ac-core/src/open.rs`
- Modify: `src-tauri/src/commands/system.rs` (created by M2-T08 with `open_in_editor`): make `open_in_editor` delegate to `ac_core::open::open_in_editor`, add `open_folder`; Modify: `src-tauri/src/main.rs` (register `open_folder`)
- Create: `ui/src/features/details/DetailsPane.tsx`, `ui/src/features/details/details.css`
- Modify: `ui/src/app/App.tsx` (render `<DetailsPane sessionId/>` in the right column when `detailsOpen && view === 'chat'`)
- Note: `Api.openInEditor` and the context-menu item already exist from M2-T08; this task moves the logic into `ac-core/src/open.rs` (testable) and adds the missing-`code` error text. Do not create a second command.
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts` (keys under `details.*`)
- Test: unit tests in `open.rs`, `ui/src/features/details/DetailsPane.test.tsx`

**Interfaces:**
- Produces:
  - `pub fn editor_command(path: &Path) -> (String, Vec<String>)`. Pure. On Windows: `("cmd", ["/C", "code", "<path>"])`; elsewhere: `("code", ["<path>"])`.
  - `pub fn open_in_editor(path: &Path) -> Result<()>`:
    - fails with `CoreError::Invalid("Path does not exist")` when the path is missing;
    - runs `editor_command` with `CREATE_NO_WINDOW` and waits up to 5 s;
    - exit code 9009 (cmd: command not found), or a non-zero code whose stderr contains `"not recognized"`, becomes `CoreError::Invalid("VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.")`.
  - `pub fn open_folder(path: &Path) -> Result<()>`: checks that the path exists, then spawns `explorer.exe <path>` and does **not** check the exit status (explorer returns 1 on success).
  - `pub fn interpret_editor_exit(code: Option<i32>, stderr: &str) -> Result<()>`. Pure; used by `open_in_editor`.
  - Tauri `open_folder(path: String)`; TS `Api.openFolder(path)` (`open_in_editor` / `Api.openInEditor` are reused from M2-T08).
  - `export function DetailsPane(props: { sessionId: string }): JSX.Element`

**DetailsPane content** (S-DT-1). It is a `<aside aria-label={t('details.title')}>` that lists, as a `<dl>`:

| Field | Shown as |
|---|---|
| Project | project name |
| Repo | repo name |
| Worktree | path in monospace, with a copy button → `navigator.clipboard.writeText` + `flash(t('details.copied'))` |
| Branch | branch |
| Base | base_ref |
| Host | host name |
| Agent | Claude Code / Codex / Blank Terminal |
| Account | account label, or "Default" |
| Ticket | ticket, or "–" |
| Created | local date-time |

Below the list:
- **Note:** a textarea that saves with `sessionUpdate(id, { note })` on blur, only when the text changed.
- **Parent:** a link button that opens the parent.
- **Children:** a list of link buttons, one per session with `parent_id === id`.
- **Buttons:** "Open in VS Code" and "Open folder". Errors show as `flash(message)`.
- A session without a worktree (Blank Terminal in a folder project) hides Worktree/Branch/Base and both buttons.

- [x] **Step 1: Write the failing tests**

```rust
#[test] fn editor_command_uses_cmd_wrapper() {
    let (prog, args) = editor_command(Path::new("C:\\w\\my repo"));
    if cfg!(windows) { assert_eq!(prog, "cmd"); assert_eq!(args, vec!["/C", "code", "C:\\w\\my repo"]); }
    else { assert_eq!(prog, "code"); }
}
#[test] fn interpret_editor_exit_maps_not_found() {
    assert!(interpret_editor_exit(Some(0), "").is_ok());
    let e = interpret_editor_exit(Some(9009), "").unwrap_err().to_string();
    assert!(e.contains("Install 'code' command in PATH"), "{e}");
    assert!(interpret_editor_exit(Some(1), "'code' is not recognized as an internal or external command").is_err());
}
#[test] fn open_rejects_missing_path() {
    assert!(open_in_editor(Path::new("C:\\definitely\\missing\\x")).is_err());
    assert!(open_folder(Path::new("C:\\definitely\\missing\\x")).is_err());
}
#[test] fn open_folder_ignores_explorer_exit_code() {
    // Pure split: `explorer_should_report(code: Option<i32>) -> bool` returns false for Some(0), Some(1), None.
    assert!(!explorer_should_report(Some(1)));
}
```

```tsx
test('details_shows_fields_and_copies_path', async () => { /* seed session with worktree "C:\\w\\proj\\triton" → text visible; click copy → clipboard.writeText called with that path */ });
test('note_saves_on_blur_only_when_changed', async () => {
  const { api } = renderWithApi(<DetailsPane sessionId={SID} />);
  const note = await screen.findByRole('textbox', { name: /note|ghi chú/i });
  await userEvent.click(note); await userEvent.tab();
  expect(api.calls.some(c => c.name === 'sessionUpdate')).toBe(false);
  await userEvent.type(note, 'x'); await userEvent.tab();
  expect(api.calls.find(c => c.name === 'sessionUpdate')?.args).toEqual([SID, { note: 'x' }]);
});
test('open_buttons_call_api_and_flash_errors', async () => { /* FakeApi.openInEditor rejects "VS Code's `code` command was not found…" → flash text shown */ });
test('children_links_open_child', async () => { /* click child link → currentSessionId === CHILD */ });
test('no_worktree_hides_git_fields', async () => { /* … */ });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features open::`, then `npm --prefix ui test -- src/features/details`. Expected: unresolved module / missing component.

- [x] **Step 3: Implement**

`open.rs` (plus `explorer_should_report`), the commands, the Api/FakeApi methods, `DetailsPane`, the CSS (mockup `drawInfo` look, trimmed to one panel), the App mount, the context-menu wiring and the i18n keys.

- [x] **Step 4: Run them and confirm they pass**

Run the same commands. Expected: every test passes.

- [x] **Step 5: Run all checks**

Run: `npm run check`. Expected: green.

- [x] **Step 6: Commit**

```bash
git add crates/ac-core/src/open.rs crates/ac-core/src/lib.rs src-tauri/src ui/src/features/details ui/src/app/App.tsx ui/src/features/sessions ui/src/ipc ui/src/i18n
git commit -m "feat(M7-T06): details pane with open in VS Code and open folder"
```
