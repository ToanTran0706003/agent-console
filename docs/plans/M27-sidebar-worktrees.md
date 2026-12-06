# M27 — Sidebar grouped by worktree Implementation Plan

> **Status:** Approved by the CEO on 03/12/2026 under the user's direction; work starts after the 0.3.0 Release.
> M27-T00 (spec, mock) waits for the user's OK of the mock; Stage B waits for the user's word at the mock.

**Source:** the user's request of 01/12/2026 for the reference app's other features; approved 03/12/2026.

## Goal

Today the sidebar draws **one card per session** (`SessionCard.tsx`), and a session almost always owns one worktree. The user wants the sidebar to
answer a different question first: *which worktrees do I have, and what are the agents in each doing?* After this plan:

1. **One card per worktree** under its project, and the project's **main checkout leads the list as a home card** (home icon, the checked-out branch).
2. Each card holds an **"N agents" group**. A row shows the **state, title, model and age** of one agent. The **current row is bold**.
3. Worktrees that git knows but Termplex did not create are **discovered**. They are hidden by default behind one line per project, **"Hiding N
   discovered worktrees"**, which expands, can be **dismissed**, and lets the user show one worktree for good.
4. The core tells the window the truth about worktrees through **one new catalog IPC** (Interfaces C1–C8, confirmed against the core on 03/12/2026).

**Not in this plan:** tabs per worktree, panes and splits (a later milestone), drag to reorder cards, a daemon, remote-host catalogs beyond what Q9 says.
"Jump to worktree" in the palette (OC-021) is an optional last task (T11, P2).

**What a user gets, in order of release:**
- **Stage A (T00–T08), display only.** Cards per worktree, the home card, the agents group, the discovered line. No session behaviour changes: creating a
  session still makes its own worktree (S-CW-7), so most cards show one agent until Stage B.
- **Stage B (T09–T10), behind a gate (Q1).** "New agent here" on a card or on the home card: an agent in an existing worktree or in the main checkout.
  This changes how delete and recovery treat a shared worktree, so it ships only after the user says yes at the mock.

## What the code is today (read on `main` 7cf250af, 03/12)

- `Sidebar.tsx` builds `pinned`, `projectLists` and `flatSessions` with `useMemo`; `cards()` + `cardTree()` turn sessions into rows (children indent under
  their parent). Limits: `PROJECT_SESSION_LIMIT = 10`, `CREW_SHOWN = 3`. Expansion is memory only: `useUi.openProjects` (a `Set`), no persistence.
- `SessionCard.tsx` is the card: state glyph, title (semibold while unread, "Unread:" for screen readers), branch + chips, `.session-time`, last message,
  cache timer. Its `CacheTimer` and the age use one `setInterval` per card.
- `Session.worktree: Worktree | null` and `Worktree = { id, repo_id, path, branch, base_ref }` already cross IPC. The `sessions.worktree_id` column is a nullable
  FK, so **the schema already lets N sessions share one worktree**. Nothing uses it: `sessions::create` always runs `git worktree add -b` (S-CW-7), and git
  forbids a second worktree on a branch (S-CW-10).
- **The main checkout is not a `worktrees` row.** Nothing in the core lists a repo's worktrees; the only `git worktree list --porcelain` call is
  `git/worktree.rs::checked_out_at` (used for the branch plan). A project can have several repos (`Project.repos`).
- Mac look (S-VI-19, M20): rows 28 / 44 px, radius 8, selected row = `--selection-fill` at weight 400 with `--foreground` text; type 600 only for titles,
  section labels, counts, badges; data (paths, branches, times, counts) in `var(--font-data)` tabular, **mono only for code, commands, the terminal and typed
  paths**; state by shape plus text (S-GL-7, `StateGlyph`: `work | attention | fail | done | idle`); no raw colour outside `tokens.css`,
  `terminal/theme.ts`, `sidebar/colors.ts` and the fakes; sizes snap to `scale.test.ts`.

## The picture (text mock; T00 turns it into a real mock)

```
 WORKSPACES                              ⚙  📁  +
 ▾ [t] termplex                       1 ●  +  ⋯
     ⌂  main                          3 min          ← home card: the main checkout, branch in the data font
        No agents                                      (muted; the hover "+" starts one)
     ⎇  m20-t33-title-toggle          ▲ 2 min        ← worktree card; the mark is the most urgent agent's shape
        ▾ 2 agents
           ▲ Title bar toggle   [model-id]   2 min   ← current row: title bold, selection fill
           ✓ Review the diff    [model-id]   1 h
     ⎇  fix-state-twice               ● now          ← one agent: the row sits straight under the card (no group line)
           ● Freeze check       [model-id]   now
     Hiding 3 discovered worktrees        ▸   ×      ← per project; ▸ expands, × dismisses
```

Marks are drawn with the real `StateGlyph` shapes; a mark never stands alone: every card and row has the state in its tooltip and accessible name.

## Decisions

- Q1: Stage A ships first. Stage B (T09–T10) requires the user's word at the T00 mock, which also shows B explicitly as a separate step.
- Q2: only the open agent's title is 600; amend S-VI-19 in T00 and show it in the mock. Selection fill stays, other text stays 400.
- Q3: a single agent has no group line; two or more have the group.
- Q4: discovered worktrees are hidden by default, until they have a session or are explicitly shown (R1–R5).
- Q5: Group by Status and None retain session cards; only Group by Project uses worktree cards.
- Q6: pinned sessions remain a separate section of agent rows and are omitted from their card's group; an all-pinned card says "No agents here".
- Q7: visibility and dismissed state live in a new core table; take the migration number at merge time.
- Q8: T11 is optional P2, only after the user has seen the cards.
- Q9: Stage A catalogs local repos only; remote catalogs return `authoritative: false` and no entries, falling back to session cards without a home card or discovered line.
- Q10: crews stay under their lead's agent row; child worktree cards nest under parent worktree cards, unless they share one worktree.
- C4: Stage A has only AppCreated, External and Unknown; a scratch kind requires protocol or CLI documentation evidence.
- C9: Stage B refuses detached worktrees with `worktree_detached`; no schema change for detached branches.

## Spec text to add (T00 writes it, T08 verifies it): next free ids `S-SB-13…`, `S-CW-11`

> **Final wording is Appendix A** (approved 03/12/2026). Where it differs from the bullets below, Appendix A wins: Detailed agent rows have two lines, Compact rows have one, and the card glyph and age show only while its group is collapsed.

- **S-SB-13** Group by Project draws a **worktree card** per worktree of the project, newest activity first within the order the Sort option gives
  (amends S-SB-5, S-SB-6). Group by Status and None keep session cards.
- **S-SB-14** **Home card.** A git project's first card is its main checkout: home icon, name "Main checkout", the checked-out branch on its second line (with "No agents" at
  that line's end when it has none). A project with several repos has one home card per repo, each with the repo's name. A folder project has a home card whose
  agents are its sessions (they run in the project folder).
- **S-SB-15** **Agents group.** A card with N ≥ 2 agents has a collapsible group "N agents"; with one agent the row sits under the card (no group line). Detailed
  row: line 1 = state glyph (shape; the state is also in the tooltip and accessible name), title, age; line 2 = agent icon and model id. Compact row: one line, the model in
  the tooltip. While a group is collapsed the card's own line shows the most urgent agent's glyph (fail > attention > work > done > idle) and the newest age. Age uses one shared
  30 s clock for the whole sidebar.
- **S-SB-16** The **open agent's row** is selected (`--selection-fill`, `aria-current="true"`) and its title is bold. Nothing else in the card is bold
  except an unread title (S-SB-6).
- **S-SB-17** **Discovered worktrees.** Worktrees git lists that Termplex did not create are hidden. A project with N ≥ 1 hidden ones shows
  "Hiding N discovered worktrees" with an expand control and a dismiss control. Expanded, each row shows branch, folder name and kind, with "Show" and
  "Keep hidden". "Show" persists. Dismiss hides the line until a new discovered worktree appears. A worktree with an agent is never hidden.
- **S-SB-18** **Honest list.** When git's answer is not authoritative (the command failed or timed out), the sidebar keeps the cards it has and never
  removes one because of it. A worktree being created is one pending row, never also a discovered one (S-UX-2).
- **S-SB-7 (amended)** The card's right-click menu splits in two. **Worktree menu** (card header): New agent here (Stage B), Open in VS Code, Copy path,
  Copy branch name, New child worktree…. **Agent menu** (agent row): Mark read/unread, Edit details…, Pin/Unpin, Move to status, Sleep/Wake, Delete…
  (and the agent switch of S-SW-2).
- **S-SB-11 (amended)** Selection works on agent rows, in the order they are on screen; a collapsed group's rows are not in the range.
- **S-CW-11** (Stage B) Create can target an existing worktree or the main checkout. It runs no `git worktree add` and no setup script. Deleting an
  agent removes its worktree's folder only when the worktree is app-created and no other agent uses it; otherwise the confirm step says "the worktree stays".

## Interfaces

Names are binding for this plan; a rename needs a decision and an update to this section in the same commit.

**C1. `worktrees_list(project_id) -> Vec<WorktreeCatalog>`**, one catalog per repo of the project. Types in `model.rs`, `#[derive(TS)]`:

```rust
pub enum WorktreeKind { AppCreated, External, Unknown }   // TS: "app_created" | "external" | "unknown"; no scratch kind in Stage A (C4)

pub struct WorktreeEntry {
    pub path: String,                 // as git prints it, forward slashes
    pub path_key: String,             // the join key (C3)
    pub branch: Option<String>,       // short name; None when detached or bare
    pub head: Option<String>,         // 7-character commit id
    pub is_main: bool,                // the repo's own checkout
    pub kind: WorktreeKind,
    pub worktree_id: Option<String>,  // the `worktrees` row when there is one
    pub locked: bool, pub prunable: bool, pub detached: bool,
    pub visible: bool,                // resolved by the core (R1–R5)
}

pub struct WorktreeCatalog {
    pub project_id: String, pub repo_id: String,
    pub entries: Vec<WorktreeEntry>,  // main first, then the rest by path_key
    pub authoritative: bool,          // false when git failed, timed out or the repo is remote (Q9)
    pub hidden_count: u32,            // entries with visible = false, not prunable
    pub hint_dismissed: bool,         // R5, resolved by the core
    pub read_at: String,              // RFC 3339
}
```

**C2. `git/worktree.rs::list_all_with_runner(&Runner, repo_path) -> Result<Vec<RawWorktree>>`** (confirmed 03/12/2026): reuses the block parser of
`checked_out_at_with_runner` (`git/worktree.rs:440-466`) and takes a `&Runner` as it does, so a remote repo can be answered later without a rewrite. Parses
main, linked, detached, bare, locked and prunable. The 3 s limit uses `crate::proc::run_capture(super::command(repo, args), timeout)` as
`refresh_local_base_with_timeout` does (`run_git` has no timeout); `CREATE_NO_WINDOW`. A failure is `Err`, which the catalog turns into
`authoritative: false` plus the last good entries.
**C3. `path_key`** (confirmed 03/12/2026): **one** `pub fn path_key(&str) -> String` in a shared module, replacing the four spellings that exist today
(`projects.rs:598`, `usage_analytics.rs:475`, `ops/wsl.rs:196`, and M25-T02's `history::folder_key` when it merges). It strips `\\?\`, turns `\` into `/`, trims the
trailing `/`, lower-cases on Windows, and **does not canonicalize** (an `Unknown` entry's folder may be gone). `projects.rs` callers move to it (they only compare
for duplicates, `:422` and `:437`, so stored data does not change). A new **`worktrees.path_key` column with `UNIQUE`** (in C8's migration) stops the raw
`path UNIQUE` letting one folder become two rows. Accepted gap: 8.3 short names and junctions are not folded. The window joins on `worktree_id` for app-created
entries and on `path_key` for everything else.
**C4. Kinds** (approved 03/12/2026): Stage A has **`AppCreated`, `External`, `Unknown` only**. `AppCreated` = `path_key` equals a `worktrees` row of that repo.
`External` = any other linked worktree. `Unknown` = the folder is missing, or git marks it prunable. There is **no `AgentScratch` kind**: nothing in our
fixtures or PROTOCOLS names where either CLI puts its scratch worktrees, and both would be hidden anyway. It comes back only with proof (a recording or the CLI's
docs), and then changes nothing visible.
**C5. Visibility, resolved in the core:**
- **R1** the main checkout is always visible (it is the home card);
- **R2** `AppCreated` is visible;
- **R3** any other entry is hidden unless it has a session (`worktree_id` set by an adopt, Stage B) or an explicit "shown" row;
- **R4** a prunable entry is hidden and not counted in `hidden_count`;
- **R5** the hint is dismissed while `hidden_count <= dismissed_count`; dismissing stores the current `hidden_count`, so a new discovered worktree raises
  the line again and a removed one does not.
**C6. In-flight creation (OC-095)** (confirmed 03/12/2026): `SessionService.worktrees: Mutex<()>` (`sessions/mod.rs:153`) is already held across `git worktree add` and the insert,
and removal shares it (`:628-633`). The in-memory set of target paths is filled and cleared **inside that scope**; the catalog skips those paths and never caches a
list read while the set is non-empty. The catalog **must not take that mutex** (a 3 s listing would block session creation). Test: a catalog read during a create
returns no entry for the new path.
**C7. Cache and events** (confirmed 03/12/2026): the catalog is cached for 5 s per repo; the cache drops on every worktree add or remove, session create or
delete, `show`, `dismiss`. The core does not know whether the window is shown (S-BG-8 lives in `src-tauri/src/window_visible.rs`), so **the window pulls**: on project
expand, on `window-visible` true and on focus, always within the 5 s cache. The core emits `worktrees-changed { project_id }` **only after its own mutations**; no
core timer polls. `src-tauri/src/bridge.rs`'s exhaustive `merge_key` match gets an arm for the event (key `project_id`).
**C8. Persistence and its two commands.** `worktree_show(repo_id, path_key, shown: bool) -> WorktreeCatalog` and
`worktrees_hint_dismiss(repo_id) -> WorktreeCatalog`. Data: a small table (repo, path_key, shown), one integer per repo (`dismissed_count`) and C3's
`worktrees.path_key` column, in a new migration. **The number is taken at merge time** (`0028` is already M25-T02's `0028_history`, and M20-T28's pinned tabs
also waits for one). The `core_open` schema pin test changes in the same task.

**Stage B only (C9–C10):**
**C9. `CreateSessionInput.worktree_target: Option<WorktreeTarget>`**, `enum WorktreeTarget { Existing { path_key: String }, MainCheckout { repo_id: String } }`,
added as `#[serde(default)] #[ts(optional)]` like `team` and `run_setup` (`model.rs:588-606`) so old callers keep working (confirmed 03/12/2026).
`Existing`: the path must be in a fresh catalog and not prunable; an `External` one is *adopted* (a `worktrees` row with `adopted = 1`, so deleting never removes
its folder). **A detached worktree is refused** (approved 03/12/2026): `Worktree.branch` is `NOT NULL`, and the refusal needs no schema change. The core rejects with
a stable code `worktree_detached`; the window maps it to `t()` ("switch it to a branch first"). `MainCheckout`: the session has `worktree: None` and
`cwd` = the repo's path: the same shape as a project without a repo today (`create_inner`, `cwd = project.root_path`). No `git worktree add`, no setup script, no `-b`.
**C10. Delete rule** (confirmed 03/12/2026): the rule goes **once into `delete_inner`** (`sessions/mod.rs`; `delete` at `:1475` and the automatic cleanup's
`delete_checked` at `:1492` both end there; the removal itself is at `:1543` remote and `:1555` local). A worktree's folder is removed only if it is `AppCreated`,
not adopted, and no other session has its `worktree_id`. The reply (IPC `session_delete`, `Promise<boolean>` today) becomes
`SessionDeleteOutcome { branch_deleted: bool, worktree_removed: bool }` (ts-rs); **every caller of `sessionDelete` changes in the same task** (T09/T10). T09 step 0
starts its audit of "one session per worktree" at: `sessions/mod.rs` (create undo `:502`, delete `:1515-1560`), `cleanup.rs`, `recovery/mod.rs` (`:382`, `:449`, `:580`),
`hosts/reboot.rs`, `hosts/mod.rs`, `ops/disk.rs`, `ops/backup.rs`, `ops/wsl.rs`, `usage_analytics.rs`, `sessions/terminal.rs`, `sessions/hooks/lifecycle.rs`, `db/sessions.rs`.

**Window side of the interface** (`ui/src/ipc/api.ts`): `worktreesList(projectId)`, `worktreeShow(repoId, pathKey, shown)`,
`worktreesHintDismiss(repoId)`, event `"worktrees-changed": { project_id: string }`; Stage B changes `sessionDelete`'s reply to `SessionDeleteOutcome`. FakeApi implements
all of them in the same task (AGENTS.md). The window's pull rule is C7's: expand, `window-visible` true, focus, never inside the 5 s cache.

## Global Constraints

- `crates/ac-core` stays free of tauri; commands in `src-tauri` only convert arguments (AGENTS.md). Types cross IPC once, from `model.rs`; `ui/src/bindings/` is
  generated, never edited (`cargo test -p ac-core --all-features export_bindings`).
- `@tauri-apps/api` only in `ui/src/ipc/tauri.ts`. **No new dependency.**
- **Every string through `t()`**, vi and en, in a new fragment `wt01` (COMMON rule; the existing key-parity test must stay green). Plurals use two keys
  (`…_one`, `…_other`) unless the i18n helper already has a plural form (T03 step 0 checks).
- **State by shape plus text, never colour alone** (S-GL-7): the card mark and every row use `StateGlyph`; the tooltip and `aria-label` name the state.
- **Mac look**: only tokens and the scale; rows 28 / 44 px radius 8; age, branch, counts and the model id in `var(--font-data)` tabular, not mono (mono is for
  code and typed paths); selected row = `--selection-fill`, `--foreground` text. No raw colour. New surfaces are registered in the background-surface model
  (`surfaces.ts`, coordinate with the current file owner) and the a11y PAIRS include any new text-on-fill pair.
- **One clock.** The sidebar has one 30 s timer (a hook next to the cards), not one per card; the existing per-card `CacheTimer` (1 s, only while a cache
  window runs) stays.
- **Performance (S-RS-11).** Grouping is a pure function of `(sessions, catalogs, prefs)`, memoised; a catalog refresh with no change must not re-render the
  cards (stable identities). `Sidebar.perf.test.tsx` and the freeze load budgets are unchanged.
- **Names never leak:** no reference-app name in code, strings, docs or commits; no home path or email in tracked files.

## Owners and order

- **T00** (L+U) with the user: spec text, a real mock (`docs/design/identity/mac/` style, 4 states: dark and light, with discovered line open and
  closed), the user's approval. **No code task starts before this.**
- **Lane R (core):** T01, T02, then T09, T10-core. **Lane U (window):** T03–T08, then T10-UI, T11.
- Lanes meet only at the Interfaces above. Lane U builds on FakeApi until lane R merges; the first real-core run is T08's pass.
- File ownership: each file has one owner at a time; a task that needs a file it does not list says so in its commit message.

---

## Tasks

| Task | Lane | Size | Depends |
|---|---|---|---|
| T00 | L+U | — | 0.3.0 Release; user approval of mock |
| T01 | R | — | T00 |
| T02 | R | — | T01 |
| T03 | U | — | T00; FakeApi first |
| T04 | U | — | T03 |
| T05 | U | — | T04 |
| T06 | U | — | T04; parallel-safe with T05 |
| T07 | U | — | T05 |
| T08 | U | — | T05, T06, T07; T01–T02 for real core |
| T09 | R | — | T02; user's Stage B approval |
| T10 | U | — | T09, T08 |
| T11 | U | — | Optional P2, after the user sees the cards |

Per-task sizes are not assigned; the milestone is size L.

### Task M27-T00 (spec + mock): the user approves before code

**Files:** `docs/product/SPEC.md` (S-SB-13…18, amendments of S-SB-5, -6, -7, -11, S-VI-19's type line, S-CW-11 as *Stage B, planned*),
`docs/design/identity/mac/worktree-sidebar.html` + 4 PNGs (headless Edge), `docs/design/GLOSSARY.md` (the words: "worktree",
"agents", "main checkout", "discovered").

- [x] **Step 1 (draft, approved 03/12/2026):** Appendix A holds the final SPEC lines, GLOSSARY words and mock findings; Q1–Q10 are decided above.
- [x] **Step 2 (draft, approved 03/12/2026):** the mock draft has seven pictures (dark/light, vi/en, discovered line closed and open, the Stage B menu
  marked as a separate step, the 960 px rail, the Compact layout). It uses the Mac look's own palette and the bundled Inter. It is moved to `docs/design/identity/mac/` only after the 0.3.0 Release.
- [ ] **Step 3:** show the user the four pictures and Q1, Q2, Q3 (one message, one question each, my recommendation first). Record the answer under this task.
- [ ] **Gate:** no `Failing tests` below is written until Step 3 has an answer.

### Task M27-T01 (R): the worktree catalog — C1, C2, C3, C4, C6, C7 (no persistence yet)

**Files:** `crates/ac-core/src/git/worktree.rs` (`list_all_with_runner`), the one shared `path_key` (a small shared module; `projects.rs` callers move to it), new
`crates/ac-core/src/worktrees.rs` (catalog, cache, kinds), `model.rs` (`WorktreeKind`, `WorktreeEntry`, `WorktreeCatalog`), `crates/ac-core/src/sessions/mod.rs` (the in-flight
set inside the `worktrees` mutex scope, nothing else), `src-tauri/src/commands.rs` (the command), `src-tauri/src/bridge.rs` (`merge_key` arm), `ui/src/bindings/`
(generated), `docs/architecture/ARCHITECTURE.md` (§ IPC list, the event). `usage_analytics.rs`, `ops/wsl.rs` and `history::folder_key` keep their own keys in M27
(their owners move them; the plan only adds the shared one).
**Depends:** T00.

- [ ] **Failing tests** (temp repos only, per AGENTS.md; each named with its S id):
  - `list_all_parses_main_linked_detached_locked_and_prunable` (S-SB-14) — RED: `list_all_with_runner` does not exist.
  - `list_all_failure_is_an_error_not_an_empty_list` (S-SB-18) — RED: same.
  - `path_key_makes_slashes_case_prefix_and_trailing_slash_one_key_and_never_touches_the_disk` (S-SB-13) — RED: the four old keys disagree on the long-path prefix and on the slash direction.
  - `projects_duplicate_check_uses_the_shared_path_key_and_stored_paths_are_unchanged` (S-SB-13).
  - `catalog_kinds_app_created_external_unknown` (S-SB-17) — no scratch kind (C4).
  - `a_slow_listing_does_not_block_session_create` (S-RS-11, C6) — the catalog never takes the `worktrees` mutex.
  - `catalog_skips_a_path_that_is_being_created` (S-SB-18, C6) — RED: a read during `sessions::create` lists the new path as external.
  - `catalog_is_cached_five_seconds_and_dropped_by_add_and_remove` (S-RS-11, C7).
  - `worktrees_changed_is_emitted_after_the_cores_own_changes_and_never_by_a_timer` (S-RS-11, C7); `bridge_merges_worktrees_changed_by_project_id` (the `merge_key` arm).
  - `a_failed_listing_keeps_the_last_good_entries_with_authoritative_false` (S-SB-18).
- [ ] **Step:** see each fail for its stated reason, then implement; `cargo test -p ac-core --all-features export_bindings`; the command + the event.
- [ ] **Verify:** `cargo test -p ac-core --all-features`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`.

### Task M27-T02 (R): visibility and dismiss — C5, C8

**Files:** new `crates/ac-core/src/db/migrations/00NN_worktree_visibility.sql` (NN = next free **at merge time**; also adds `worktrees.path_key TEXT UNIQUE`, backfilled with the
shared `path_key`), `crates/ac-core/src/worktrees.rs`, `model.rs` (no new type), `src-tauri/src/commands.rs`, the `core_open` schema-pin test, `ui/src/bindings/`.
**Depends:** T01.

- [ ] **Failing tests:**
  - `external_worktrees_are_hidden_and_counted_until_shown` (S-SB-17, R3).
  - `a_prunable_worktree_is_hidden_and_not_counted` (R4).
  - `show_persists_across_a_reopen_of_the_core` (S-SB-17) — the test drops the Core before its TempDir (AGENTS.md).
  - `dismiss_hides_the_hint_until_a_new_worktree_appears_and_not_when_one_goes` (R5).
  - `a_worktree_with_a_session_is_never_hidden` (S-SB-17, R3).
  - `two_spellings_of_one_folder_cannot_become_two_worktree_rows` (S-SB-13) — RED: today only the raw `path UNIQUE` guards the table.
  - `core_open_schema_version_pin` updated (cross-cutting; seen RED when the migration lands before the pin changes).
- [ ] **Verify:** as T01, plus `npm run check`.

### Task M27-T03 (U): window state, FakeApi, clock — no pixels yet

**Files:** new `ui/src/state/worktrees.ts` + `worktrees.test.ts`, `ui/src/state/wire.ts` (the event), `ui/src/ipc/api.ts`, `ipc/tauri.ts`, `ipc/fake.ts`,
`ipc/seed.ts`, new `ui/src/features/sidebar/useMinuteClock.ts` + test, `ui/src/i18n/vi.ts` + `en.ts` (fragment `wt01`, keys listed in T05–T06).
**Depends:** T00. Builds on the Interfaces; real core not needed.

- [ ] **Step 0:** read `state/projects.ts`, `wire.ts`, `ipc/fake.ts` for how `projects-changed` and a store that follows an event are written; read the i18n
  helper for plural support. Write what you found as a NOTE under this task.
- [ ] **Failing tests:**
  - `worktrees_store_loads_per_project_and_follows_worktrees_changed` (S-SB-17) — RED: no store.
  - `a_failed_refresh_keeps_the_last_catalog` (S-SB-18).
  - `show_and_dismiss_replace_the_catalog_from_the_reply` (S-SB-17).
  - `fake_api_seed_has_a_home_card_a_worktree_with_two_agents_and_three_discovered` (S-SB-13…17) — the seed the later UI tests and the browser run use.
  - `minute_clock_has_one_timer_for_any_number_of_subscribers_and_stops_with_the_last` (S-RS-11).
- [ ] **Verify:** `npm --prefix ui test -- src/state src/ipc src/features/sidebar/useMinuteClock.test.ts`, `npm --prefix ui run typecheck`.

### Task M27-T04 (U): the grouping function — rules as a pure function

**Files:** new `ui/src/features/sidebar/worktreeGroups.ts` + `worktreeGroups.test.ts`.
**Depends:** T03.

```ts
export type AgentRowModel = { session: Session; current: boolean };
export type WorktreeCardModel = {
  key: string;                    // path_key, or `session:<id>` for a session with no catalog entry (fallback, Q9)
  repoId: string | null;
  home: boolean;
  label: string;                  // branch short name, else folder name
  branch: string | null;
  worktreeId: string | null;
  agents: AgentRowModel[];        // sorted: pinned out (Q6), then by the Sort option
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
  - `sessions_of_one_worktree_become_one_card_joined_by_worktree_id_then_path_key` (S-SB-13).
  - `the_home_card_comes_first_and_holds_folder_project_sessions` (S-SB-14).
  - `a_project_with_two_repos_has_two_home_cards_named_by_repo` (S-SB-14).
  - `card_mark_is_the_most_urgent_agent_state` (S-SB-15).
  - `a_catalog_that_is_not_authoritative_never_removes_a_card_that_has_a_session` (S-SB-18).
  - `a_creating_session_is_one_pending_card_and_not_also_discovered` (S-SB-18).
  - `pinned_sessions_leave_the_group` (Q6, S-SB-6).
  - `a_child_worktree_nests_under_its_parent_card_unless_they_share_one` (Q10, S-SB-6).
  - `show_done_off_hides_finished_agents_but_not_the_card` (S-SB-4).
  - `no_catalog_yet_falls_back_to_one_card_per_session` (the first paint, and Q9).
  - `sort_by_needs_you_puts_a_card_with_an_attention_agent_first` (S-SB-4).
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar/worktreeGroups.test.ts`, typecheck.

### Task M27-T05 (U): the card, the agents group, the rows

**Files:** new `WorktreeCard.tsx`, `AgentRow.tsx`, `worktrees.css`, tests `WorktreeCard.test.tsx`, `AgentRow.test.tsx`; `SessionCard.tsx` (export the glyph/title
pieces `AgentRow` reuses, no behaviour change); `state/ui.ts` (`closedWorktreeGroups`, memory only like `openProjects`); `i18n` fragment `wt01`.
**Depends:** T04.

Strings (vi / en), keys under `sb.wt.*`: `home` "Thư mục chính" / "Main checkout"; `agents_one`/`agents_other` "{n} agent" / "{n} agent(s)"; `noAgents` "Chưa có agent" /
"No agents"; `pending` "Đang tạo…" / "Creating…"; `cardLabel` "{name}, {state}, {n} agent" / "{name}, {state}, {n} agents"; `collapse` / `expand`;
`current` for the accessible name of the open row. (Stage B adds `newAgentHere`.)

- [ ] **Failing tests:**
  - `a_card_with_two_agents_has_a_group_with_a_count_and_rows` (S-SB-15) — RED: no component.
  - `a_card_with_one_agent_shows_the_row_without_a_group_line` (Q3).
  - `a_detailed_row_has_two_lines_title_and_age_then_icon_and_model_and_a_compact_row_has_one_with_the_model_in_the_tooltip` (S-SB-15); the model id and the age use `var(--font-data)` (computed style).
  - `the_card_line_shows_the_most_urgent_glyph_and_the_newest_age_only_while_its_group_is_collapsed` (S-SB-15).
  - `the_current_row_is_selected_bold_and_aria_current_and_no_other_row_is_bold` (S-SB-16).
  - `state_is_a_shape_with_a_word_never_colour_alone` (S-GL-7): every row and card mark has a `StateGlyph` and the state in the accessible name.
  - `the_home_card_has_the_home_icon_the_branch_and_no_agents_at_the_end_of_the_branch_line` (S-SB-14).
  - `the_group_collapses_with_enter_and_space_and_aria_expanded_follows` (S-SB-10).
  - `age_comes_from_the_shared_clock_not_a_timer_per_row` (S-RS-11): 50 rows, one `setInterval`.
  - `light_and_dark_text_on_the_selection_fill_passes_the_a11y_pairs` (S-GL-9) — the a11y pair table gets the new ink-on-fill entries (RED first).
  - `scale_test_accepts_every_new_value` (the scale test scans the CSS: RED if a new size is off-scale).
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar src/a11y.test.tsx src/scale`, typecheck.

### Task M27-T06 (U): "Hiding N discovered worktrees"

**Files:** new `DiscoveredLine.tsx` + `DiscoveredLine.test.tsx`, `worktrees.css`, `i18n` fragment `wt01`.
**Depends:** T04. Parallel-safe with T05 (separate files; `worktrees.css` is T05's, so this task appends its own rules in a new `discovered.css` instead).

Strings: `sb.wt.hiding_one` / `hiding_other` "Đang ẩn {n} worktree tìm thấy" / "Hiding {n} discovered worktree(s)"; `show` "Hiện" / "Show"; `keepHidden` "Giữ ẩn" / "Keep hidden";
`dismiss` "Bỏ qua" / "Dismiss"; `kind.external|unknown` "Bên ngoài" / "External", "Không rõ" / "Unknown".

- [ ] **Failing tests:**
  - `the_line_names_how_many_are_hidden_and_is_absent_at_zero` (S-SB-17) — RED: no component.
  - `expanding_lists_branch_folder_and_kind_per_row` (S-SB-17).
  - `show_calls_worktree_show_and_the_row_becomes_a_card` (S-SB-17) — against FakeApi.
  - `keep_hidden_calls_worktree_show_false` (S-SB-17).
  - `dismiss_hides_the_line_and_a_new_discovered_worktree_brings_it_back` (S-SB-17, R5).
  - `the_line_is_a_button_with_aria_expanded_and_the_dismiss_has_its_own_name` (S-SB-10).
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar`, typecheck.

### Task M27-T07 (U): menus, selection, keyboard

**Files:** `SessionMenu.tsx` (split into agent items and worktree items, behaviour unchanged for existing items), new `WorktreeMenu.tsx`, tests
`SessionMenu.test.tsx` (existing, extended), `WorktreeMenu.test.tsx`; `Sidebar.tsx` (the flattened row order for S-SB-11 only).
**Depends:** T05.

- [ ] **Failing tests:**
  - `the_worktree_menu_has_open_in_vs_code_copy_path_copy_branch_and_new_child_worktree` (S-SB-7).
  - `the_agent_menu_keeps_every_existing_session_item` (S-SB-7) — the existing menu tests stay green, not rewritten.
  - `ctrl_click_and_shift_click_select_agent_rows_in_screen_order_skipping_collapsed_groups` (S-SB-11).
  - `up_and_down_move_through_card_headers_and_rows_in_screen_order` (S-SB-10).
  - `escape_clears_the_selection_and_the_menu_returns_focus_to_its_trigger` (S-SB-10, S-SB-11).
- [ ] **Verify:** `npm --prefix ui test -- src/features/sidebar`, typecheck.

### Task M27-T08 (U): the sidebar uses it, old pins are rewritten, the pass

**Files:** `Sidebar.tsx` (Group by Project only), `ProjectRow.tsx` (none expected), `sidebar.css`/`cards.css` (only if a rule collides), tests
`Sidebar.worktrees.test.tsx` (new) and the old pins that now describe cards (`Sidebar.test.tsx`, `Sidebar.sessions.test.tsx`, `Sidebar.team.test.tsx`,
`Sidebar.a2b.test.tsx`, `Sidebar.look06.test.tsx`, `Sidebar.select.test.tsx`, `Sidebar.perf.test.tsx`, `SessionCard.*.test.tsx`), `docs/product/SPEC.md`
(planned → done), `docs/product/TRACEABILITY.md` (regenerated), `docs/plans/ROADMAP.md`.
**Depends:** T05, T06, T07; T01–T02 merged for the real-core pass.

- [ ] **Failing tests:**
  - `group_by_project_draws_worktree_cards_and_status_and_none_keep_session_cards` (S-SB-5, Q5).
  - `a_catalog_refresh_with_no_change_does_not_rerender_the_cards` (S-RS-11).
  - `the_project_limit_counts_cards_not_agents_and_show_all_still_works` (S-SB-5; `PROJECT_SESSION_LIMIT` becomes cards).
  - `rail_mode_shows_one_mark_per_project_with_the_needs_you_count` (S-SB-9, 960 px).
  - Old pins: a test that pins one card per session under a project is rewritten, first, to the new rule, seen RED for the right reason; **a test is never
    deleted to make room** (M20's rule). Each rewritten test names the S id it now proves.
- [ ] **Verify:** `npm run check`; shots at 1440×900, 1280×720 and 960×600, dark and light, vi and en, **next to the T00 mock**; the real-core pass on a repo
  with an external worktree (a temp repo made by the test helper, never the user's).
- [ ] **Closure:** tick this file, ROADMAP, TRACEABILITY; record the review outcome under this task.

### Task M27-T09 (R, Stage B, behind the gate): attach to a worktree — C9, C10

**Files:** `crates/ac-core/src/model.rs` (`WorktreeTarget`, the optional field on `CreateSessionInput`, `SessionDeleteOutcome`), `sessions/mod.rs`
(`create_inner`, and the rule once in `delete_inner`), `worktrees.rs` (adopt), the migration for `adopted`, `src-tauri/src/commands.rs`, bindings.
**Depends:** T02, T00's answer to Q1.

- [ ] **Step 0:** list every place that assumes one session per worktree (C10) as a NOTE under this task; the CEO reads it before Step 1.
- [ ] **Failing tests:**
  - `create_in_an_existing_worktree_runs_no_git_add_and_no_setup` (S-CW-11).
  - `create_in_the_main_checkout_has_no_worktree_and_cwd_is_the_repo` (S-CW-11).
  - `an_external_worktree_is_adopted_and_delete_never_removes_its_folder` (S-CW-11).
  - `deleting_the_last_agent_of_an_app_created_worktree_removes_it_and_a_shared_one_stays` (S-CW-11).
  - `a_pruned_target_is_refused_with_nothing_created` (S-CW-11).
  - `a_detached_worktree_is_refused_with_the_code_worktree_detached_and_nothing_changes` (S-CW-11) — no schema change.
  - `delete_reports_branch_deleted_and_worktree_removed_for_user_delete_and_automatic_cleanup` (S-CW-11): both paths end in `delete_inner`.
  - `an_old_create_input_without_worktree_target_still_creates_a_new_worktree` (S-CW-7).
  - `recovery_of_a_missing_shared_folder_marks_every_attached_session` (S-CW-11; the NOTE says which).
- [ ] **Verify:** `cargo test -p ac-core --all-features`, clippy, fmt, `npm run check`.

### Task M27-T10 (U, Stage B): "New agent here"

**Files:** `WorktreeCard.tsx`, `WorktreeMenu.tsx`, the create dialog (`features/create/…`, the file the S-CW tests name), `DeleteSessionDialog.tsx` ("the worktree stays"), every caller of `sessionDelete` (its reply is `SessionDeleteOutcome`),
FakeApi, `i18n` fragment `wt01` (`newAgentHere` "Agent mới tại đây" / "New agent here", `worktreeStays` "Worktree vẫn được giữ lại" / "The worktree stays", `detached` "Chuyển worktree này sang một nhánh trước" / "Switch it to a branch first").
**Depends:** T09, T08.

- [ ] **Failing tests:**
  - `new_agent_here_opens_create_with_the_worktree_as_target_and_no_branch_fields` (S-CW-11).
  - `the_home_card_plus_offers_new_agent_on_the_main_checkout_or_new_worktree` (S-CW-11, S-SB-14).
  - `deleting_an_agent_of_a_shared_worktree_says_the_worktree_stays` (S-CW-11, S-SB-7).
  - `a_detached_target_shows_the_switch_it_to_a_branch_first_message_from_the_code` (S-CW-11).
  - `every_caller_of_session_delete_handles_the_outcome_struct` (S-SB-7).
  - `a_second_agent_joins_the_group_and_the_count_changes` (S-SB-15).
- [ ] **Verify:** `npm run check`, shots of the two dialogs.

### Task M27-T11 (U, optional P2): jump to a worktree in Ctrl K (OC-021)

Only after the user has seen the cards. A palette group "Worktrees" lists visible cards by branch and folder; Enter opens the card's most recent agent (or the
home card's Details when it has none). Failing tests `palette_lists_worktrees_by_branch_and_folder` and `enter_opens_the_most_recent_agent` (S-GL-4). Files:
`Palette.tsx` + its test (coordinate with the current owner of `Palette.tsx`).

---

## Cross-cutting tests this touches (the ones that scan every file or pin a count)

- the S-BG-4 surface model (`surfaces.ts`, `background.contrast.test.ts`): new fills are modelled per ink, as T20 did;
- the a11y PAIRS (`a11y.test.tsx`): ink on `--selection-fill` for the bold current title and the muted model id;
- `scale.test.ts`: every font size, radius and gap in the new CSS;
- `core_open` schema pin and the generated bindings (`export_bindings`);
- the i18n key-parity test and the TRACE script (`node scripts/traceability.mjs --check`);
- `Sidebar.perf.test.tsx` and the E2E freeze load: the sidebar render cost may not rise with the card model.

## Risks

1. **Density.** A card plus a group plus rows is taller than one session card. Mitigations: Q3 (no group line for one agent), Compact layout (one line per card, group
   collapsed), `PROJECT_SESSION_LIMIT` counting cards. T00's mock proves it at 960 px before any code.
2. **Path identity on Windows** (OneDrive folders, drive-letter case, `\\?\`): C3 exists for this; its test is the first in T01.
3. **Stage A without B** shows few groups (Q1). Said to the user at the mock rather than hidden.
4. **Shared worktrees** put two agents on one checkout: they can edit the same files. The UI does not stop it in M27; a warning chip on a card with two working
   agents is a follow-up if the user wants it.
5. **A listing is a process spawn.** C7's cache, the hidden-window rule and the timeout keep it off the freeze budgets; T01's cache test and T08's
   no-rerender test are the proof.

## Review Focus

- Apply Q1–Q10 above; T00's mock goes to the user before code.
- C1–C10 against the real core (confirmed 03/12/2026): names, who owns `path_key`, the in-flight set, the migration number.
- No task touches a file another lane owns without coordinating ownership (`surfaces.ts`, `Palette.tsx`).
- The reference app's name appears nowhere (`rg -i` over the diff before every commit).

## Appendix A — Final spec and glossary wording (approved 03/12/2026)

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
  (fail > attention > work > done > idle) and the newest age; while it is open the rows carry them. Ages come from one shared 30-second clock.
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
- **S-SB-7 (amended)** The right-click menu splits. **Worktree menu** (on a card's own line): Open in VS Code · Copy path · Copy branch name · New child
  worktree… (and, in Stage B, New agent here). **Agent menu** (on an agent row): Mark read/unread · Edit details… · Pin/Unpin · Move to status · Sleep / Wake ·
  Delete… and the agent switch of S-SW-2. Every other word of S-SB-7 stands.
- **S-SB-11 (amended)** Ctrl+click or Space selects agent rows; Shift+click selects the range in the order the rows are on screen; the rows of a collapsed group
  are not in the range.
- **Pinned sessions** (S-SB-6) stay a section at the top, listed as agent rows; a pinned agent is not repeated in its card's group.

### §4 Create worktree — Stage B only, written as "planned" until the user agrees

- **S-CW-11** Create can target an existing worktree or the main checkout ("New agent here"). It runs no `git worktree add` and no setup script. An external worktree
  is adopted: deleting its agents never removes its folder. A detached worktree is refused ("Switch it to a branch first"). Deleting an agent removes its worktree's
  folder only when the worktree is app-created and no other agent uses it; otherwise the confirm step says "The worktree stays".

### §26 Identity — S-VI-19 type line, amended

"600 only for titles, section labels, counts, badges and the needs-you block" gains **", and the title of the open agent's row in a worktree card"**.
Everything else in S-VI-19 stands (selection fill, no inset bar, data in `var(--font-data)`, mono only for code, commands and typed paths).

### GLOSSARY words (vi / en), for `docs/design/GLOSSARY.md`

| en | vi | note |
|---|---|---|
| worktree | worktree | stays English, as the file's first rule says |
| agent / N agents | agent / N agent | stays English; no plural in vi |
| Main checkout | Thư mục chính | the repo's own folder, shown by the home card |
| discovered worktree | worktree tìm thấy | one git lists but Termplex did not create |
| Hiding N discovered worktrees | Đang ẩn N worktree tìm thấy | the per-project line |
| Show / Keep hidden | Hiện / Giữ ẩn | per discovered row |
| Dismiss | Bỏ qua | the line's × |
| External / Unknown | Bên ngoài / Không rõ | the kinds the window shows (Stage A has no others) |
| New agent here | Agent mới tại đây | Stage B |
| The worktree stays | Worktree vẫn được giữ lại | Stage B, delete confirm |

### Mock findings (folded into T05 and S-SB-15)

1. **One line cannot hold title, model and age at 272 px.** The first draw had them on one line and a title kept eight letters ("Gỡ n…"). The Detailed row is now
   two lines (title + age, then icon + model); Compact keeps one line and moves the model to the tooltip. This also answers the density worry (plan, Risk 1).
2. **The card's own line repeats the rows.** With the group open, the glyph and age on the card line say what the rows say. They now show only while the group is
   collapsed (S-SB-15).
3. **"No agents" is not a row.** It sits at the end of the home card's branch line, so an empty home card costs two lines.
4. **Footer pinned, middle scrolls** (S-SB-9): with the discovered line open the list is longer than the window, and the footer stays.
5. **Bold current row** reads well on both fills; the model and age on the selected row use the normal ink (S-GL-9), as T20 did for session rows.
6. **The mock uses the Mac look's own values** (the `--chrome`, `--selection-fill`, `--need-fill` hexes, Inter from `ui/src/assets/fonts`), no raw colour beyond
   what `tokens.css` already holds; the mock's palette block mirrors it, as demo 3 does.

