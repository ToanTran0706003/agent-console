# M17 — Cơ sở dữ liệu đợt 1 (Database client, batch 1) Implementation Plan

The PostgreSQL client of §17 works, but it forgets everything when the user leaves the view, reads the plan wrong,
cannot write a file, does not say which server is production, knows only the tables the user clicked, and copies whole
results instead of the selection. M17 fixes those eight things and adds one new one: asking the user's own agent
session to explain, fix or write SQL, with the schema attached, and nothing run by itself.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- Keep the work (S-DB-10): the DB view stays mounted after its first open; tabs, SQL and result metadata survive a
  view switch and an app restart. No row value, password or error detail is written to disk.
- Read plans right (S-DB-11): own (exclusive) time and cost per node, loops, estimate vs actual, filter and index
  conditions, buffers, a share-of-total bar, and the hottest node by own time.
- Export (S-DB-12): CSV, JSON or Markdown from the results toolbar, with a plain note that it runs the statement again,
  read-only and without the row limit; cancel deletes the partial file.
- Connection safety (S-DB-13): an environment tag (prod, staging, dev) with colour everywhere, a typed-name confirm
  before any write on prod (checked in the core), a role check on Save, the agent switch labelled "Sắp có" until the
  agent tool exists, a connection list with status, and Duplicate.
- One catalog (S-DB-14): one catalog read per database feeds autocomplete in every tab, tree search over schemas never
  opened, and a schema summary for agents.
- Tree (S-DB-15): virtualised, preview tab on single click and pinned tab on double click, a context menu, recent
  tables.
- Grid (S-DB-16): copy the selection with headers (TSV, CSV, JSON, Markdown, INSERT), Ctrl+A, drag-select, find in
  results, a value panel with Copy and a JSON tree, per-column quick filters on table data; paging without O(n²) copies.
- Ask an agent (S-DB-17): Giải thích, Sửa lỗi, Viết SQL từ mô tả; the message (SQL, SQLSTATE, plan, schema Markdown)
  goes into a chosen session's composer; the user sends it, reads the answer and runs the SQL. Nothing executes by
  itself.

**Done criteria:**
- Tests never connect to a server of the user and never read a saved password: Rust tests use the ephemeral cluster of
  DB_CLIENT §10 (`AC_PG_BIN`, skipped with a message when absent) and the in-memory `SecretStore`; UI tests use FakeApi.
- Nothing runs by itself: `ask_agent_never_sends_or_runs` (T11), `restored_tab_never_runs_by_itself` (T01),
  `select_100_runs_only_on_click` (T08).
- Prod is guarded in the core, not only in the UI: `prod_write_without_typed_name_refused_before_any_statement` (T04).
- No secret on disk: `workspace_never_persists_rows_passwords_or_error_detail` (T01),
  `duplicate_never_returns_password` (T04).
- The DB_CLIENT §1b budgets still hold, re-measured in T12 and written to `docs/reviews/PERF.md` §DB.
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-DB-10..17 covered or accepted.

**Architecture:** ARCHITECTURE §18.
- **Pure, table-tested (UI):** `features/db/plan/planModel.ts` (plan tree → own time, ratios, hottest),
  `features/db/grid/copyFormats.ts` (selection → TSV/CSV/JSON/Markdown/INSERT), `features/db/catalog.ts`
  `schemaMarkdown` and `catalogFilter`, `features/db/ask/askMessage.ts`, `state/dbWorkspace.ts` `persistable`.
- **Rust:** `pgclient/catalog.rs` (new, one read), `pgclient/export.rs` (Markdown, cancel), `pgclient/run.rs` (BUFFERS,
  prod confirm), `pgclient/mod.rs` (environment, duplicate, status, role check on save).
- **One migration** (T04): `db_connections.environment`.
- **IPC:** new `db_catalog`, `db_connection_duplicate`, `db_connection_status`; changed `db_connection_save`,
  `db_run`, `db_export`. All in `src-tauri/src/commands/db.rs`. No new event.

**Tech stack:** Rust (ac-core, tokio-postgres, rusqlite, the existing `pgclient`), Tauri 2, React 19 + TS, CodeMirror 6
(already approved for the DB chunk), Vitest. **No new crate and no npm package.** ARCHITECTURE §1 is unchanged.
`sql-formatter` is **not** added (Later list).

**Spec:** `docs/product/SPEC.md` §17, new S-DB-10..17 (added by T00; the "Not in v1" list of DB_CLIENT §1 and the §17
out-of-scope line amended). Reused: S-DB-1..6, S-GL-4..12, S-DT-6 (tree keys), S-CH-4 (composer draft).

**Source:** the user's approval of 23/11/2026 (items 1–8 of "Cơ sở dữ liệu đợt 1") and the audit of 23/11/2026,
section 16 (`~/.claude/dossiers/agent-console/2026-11-16-implement/mockups/audit-2026-11-23.html`).

## Current state (read in code, 23/11/2026)

| Item | Where | What happens today |
|---|---|---|
| 1 | `ui/src/app/App.tsx:40`, `:188`; `ui/src/features/db/DbView.tsx:57-96` | `DbView` is lazy and rendered only while `view === "db"`; all state is React `useState`, so leaving the view drops tabs, SQL, results, the tree and the catalog, and the unmount closes every cursor. Only the panel width is kept (`ac.db.panelWidth`, `DbView.tsx:29`). |
| 2 | `ui/src/features/db/DbPlan.tsx:9-21`, `:28-35`; `crates/ac-core/src/pgclient/run.rs:1113-1118` | `readNode` reads type, relation, total and startup cost, plan rows and actual total time only; "Highest cost" is the max `Total Cost`, which includes the children, so the root wins. No loops, actual rows, filters, buffers (`BUFFERS` is never asked). |
| 3 | `src-tauri/src/commands/db.rs:175-187`; `crates/ac-core/src/pgclient/export.rs:21-36`; `ui/src/ipc/api.ts:456` | `db_export` (CSV, JSON) exists and no UI calls it; `pickSavePath` (`api.ts:375`) is unused by the DB view. No cancel. |
| 4 | `pgclient/model.rs:49-66`; `ConnectionDialog.tsx:300-339`; `pgclient/schema.rs:10-31`; `DbView.tsx:135,235-245` | Colour only, no environment. The role check (`rolsuper`, write privileges) runs only on Kiểm tra kết nối and Save ignores it. "Cho agent truy vấn" (`ConnectionDialog.tsx:317-323`) only stores a flag: the agent tool (DB-R3) does not exist. One current connection in a picker, no status, no Duplicate. |
| 5 | `DbView.tsx:98-125`; `DbTable.tsx:66-70`; `catalog.ts:6-10`; `editor/SqlEditor.tsx:60-73`; `DbTree.tsx:26-53` | Autocomplete knows only expanded schemas and the columns of tables opened as tabs. The tree filter matches loaded nodes only (unloaded children are `[]`, `DbTree.tsx:37`). |
| 6 | `DbTree.tsx:109-114`, `:152-185` | Not virtualised; a single click opens a full tab; no context menu; no recent list. |
| 7 | `grid/ResultsGrid.tsx:232-238`, `:272-282`; `resultPaging.tsx:44-49` | Ctrl+C copies the selected range as TSV without headers; Copy CSV/JSON/Markdown copy **all loaded rows**. No Ctrl+A, no drag-select, no find. `appendDbPage` copies every loaded row on each 1 000-row page (O(n²)). The value panel pretty-prints json/jsonb only, with no Copy. |
| 8 | `ResultsGrid.tsx:281-291`, `:434-447` | "Gửi cho agent…" puts the SQL and the first 50 rows into a session's draft (`state/unsent.ts`); the picker lists every session unsorted and does not open the session. No explain/fix/write help. |

## Benchmark (what the leaders do, what M17 does better)

| Item | DataGrip | TablePlus | DBeaver | pgAdmin 4 | Beekeeper Studio | M17 |
|---|---|---|---|---|---|---|
| Keep work | restores consoles and their text | restores tabs | restores editors, scripts on disk | loses the query tool on reload | restores tabs | restores tabs, SQL and the last run's metadata; never writes rows or passwords to disk; a restored tab never runs by itself |
| EXPLAIN | flame graph + table, exclusive time | text | diagram, totals only | tree/table, exclusive and inclusive time | text | exclusive time × loops, estimate error ×N flagged, filters and buffers on the node, hottest by own time; nothing is uploaded (explain.dalibo.com uploads the plan) |
| Export | wizard, many formats | CSV/JSON/SQL | wizard | CSV via query tool | CSV/JSON/Excel | 3 formats in two clicks, says plainly that it runs again read-only without the row cap, Huỷ removes the partial file |
| Prod safety | colour + read-only per data source | colour tags + "safe mode" asks before writes | connection type colour + confirm | none | colour | colour tag everywhere + a typed database name for any write on prod, **checked in the core**; role check on Save |
| Autocomplete | full introspection | full | full | partial | full | one catalog read per database, used by every tab and by the tree search |
| Tree | speed search over loaded nodes | search | filter loaded nodes | lazy, no search | search | search over the whole catalog, virtualised, preview tab, SELECT 100 |
| Copy | many extractors, configurable | CSV/JSON/SQL | many | CSV | CSV/JSON/Markdown | TSV/CSV/JSON/Markdown/INSERT of the selection with headers, find in results, JSON tree |
| AI help | AI Assistant (paid), sends schema | – | AI (paid) | – | AI shell | goes to the user's own Claude/Codex session with project context, in Vietnamese; the user sends the message and runs the SQL |

## Global Constraints

- AGENTS.md applies in full: test first; exact names; ts-rs for every IPC type; a FakeApi implementation for every new
  or changed command in the same task; `t()` with vi and en keys; `ac-core` without tauri; `PathBuf` only.
- **No new dependency.** ARCHITECTURE §1 is unchanged. `sql-formatter` and an SSH tunnel need approval (Later).
- **Never touch the user's servers or secrets.** No test connects to a saved connection or reads the Credential Manager:
  Rust tests use the ephemeral cluster (DB_CLIENT §10) and the in-memory `SecretStore`; UI tests use FakeApi and
  `ui/src/ipc/seed.ts` (`demoDbSeed`). Plans for the lead never run the app against a real database.
- **Nothing runs by itself.** Restoring a tab, opening a preview tab, refreshing the catalog and asking an agent never
  execute user SQL. The catalog read (T06) is the only query the app sends on its own, read-only, and only when the user
  connects, opens a database or presses Làm mới.
- **No secret on disk.** The persisted workspace (T01) holds tab layout, SQL text, recent tables and result metadata
  (statement keyword, row count, duration, finished time, SQLSTATE). Never a row value, a password, a connection string
  or an error's detail text (it can quote row values).
- **Read-only stays the default.** No M17 change weakens DB_CLIENT §5: export, catalog, SELECT 100 and quick filters go
  through the read-only path; the prod confirm is extra, never instead of the existing write confirm.
- **Quality bar (user, 23/11/2026).** Every UI task (T01, T02, T03, T05, T07–T11):
  - **matches or beats the named leaders** (DataGrip, TablePlus, DBeaver, pgAdmin, Beekeeper Studio): its task names how
    they handle the moment and what M17 does better; "the same as X" needs a reason;
  - **natural Vietnamese with consistent terms**: kết nối, cơ sở dữ liệu, bảng, cột, câu lệnh, kết quả, chạy, xuất,
    môi trường (prod, staging, dev stay English as tags), chỉ đọc, ghi; a Vietnamese wording review is part of Review;
  - **no raw error text**: a `DbError` shows the translated title by `kind` (and `sqlstate` where it has one) with the raw
    detail under it and Copy (S-GL-12, the shared `ErrorState`); never `String(error)` alone;
  - **every state designed**: empty, loading (skeleton, DB_CLIENT §7), error, offline/closed connection (`Closed`,
    `Connect`), expired cursor (`Expired`), cancelled;
  - **keyboard and a11y**: every action reachable by keyboard with a visible focus ring, ARIA roles (tree, grid, menu,
    dialog), names for icon buttons, live region for results and errors (S-GL-6, S-GL-8), IME rules (S-GL-10);
  - **no dead button and no half-done state**: a control does what it says or is not shown; a disabled control says why
    (tooltip and `aria-describedby`).
  A UX review and a Vietnamese wording review are done in addition to the code review, and their findings are fixed
  before merge.
- **UI:** no browser `alert`, `confirm` or `prompt`. Each UI task owns its i18n fragment
  `ui/src/i18n/settings/db<nn>.{vi,en}.ts` (glob-merged, as M13 did with `ub<nn>`). C1–C10 of DESIGN_SYSTEM §0.1 apply,
  with screenshots light/dark at 1440×900 and 960×600.
- **Budgets:** DB_CLIENT §1b. The DB chunk stays lazy until the first open; after that it stays mounted (T01). T12
  re-measures the chunk size, first paint, scroll fps and working set.
- **Traceability:** T00 adds every new S-DB id with an "Accepted gap: planned in M17-Tnn" line; the task whose test
  names the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:** **R** = Rust worker, **U** = UI worker, **L** = lead/CEO. The UI lane is serial. "∥" = **yes** only if the
  task touches no file of an open task of another milestone (M13–M16, M18) and waits for none.
  `src-tauri/src/main.rs`, `ui/src/ipc/*`, `ui/src/app/App.tsx` and the generated bindings count as shared.

## Edge cases (each has a red test in the task named)

- **A saved workspace points at a deleted connection:** its tabs are dropped with one Notice. T01
  `deleted_connection_tabs_are_dropped_with_notice`. CEO review T01 R1: preserve SQL for an unlisted database;
  the CONNECT-filtered catalog cannot prove deletion. An explicit run reports the server error instead.
- **Saved workspace unreadable or from a newer version:** start empty, keep nothing broken. T01
  `corrupt_saved_workspace_starts_empty`.
- **Hidden DB view and shortcuts:** Ctrl+Enter in the chat never runs SQL. T01 `hidden_db_view_owns_no_shortcuts`.
- **Parallel plan nodes and loops:** own time never negative, loops multiplied, parallel workers not counted twice.
  T02 `own_time_subtracts_children_times_loops`, `parallel_workers_not_counted_twice`.
- **EXPLAIN without ANALYZE:** no times; the share bar and the hottest node use own cost. T02
  `without_analyze_uses_own_cost`.
- **Export of a write or several statements:** refused before running, with the reason. T03
  `export_refuses_write_or_script`.
- **Export cancelled or failed:** the `.part` file is deleted, the target is untouched. T03
  `export_cancel_deletes_part_file`.
- **Prod write sent without the typed name (a UI bug):** refused by the core before any statement. T04
  `prod_write_without_typed_name_refused_before_any_statement`.
- **Role check while the server is down:** Save still saves, with "chưa kiểm tra quyền". T04
  `save_unreachable_server_saves_with_unchecked_role`.
- **Huge catalog** (50 000 columns): capped, marked truncated, the UI says so. T06 `catalog_caps_and_marks_truncated`.
- **DDL changes the schema:** after a run whose statements include CREATE, ALTER or DROP the catalog is read again
  once. T07 `ddl_run_refreshes_catalog_once`.
- **10 000 tables in a schema:** the tree stays virtualised and keyboard-navigable. T08
  `ten_thousand_tables_render_a_window`.
- **Copy of 100 000 selected cells:** done without freezing (chunked), with a count. T09
  `large_copy_reports_count_and_stays_responsive`.
- **Quick filter value with a quote:** quoted as a literal, never spliced. T10 `quick_filter_quotes_literal`.
- **Ask an agent with no chat session:** offers Create worktree instead of an empty picker. T11
  `no_chat_session_offers_create`.

## Risk flags

| Flag | Where |
|---|---|
| Security review | T04 (prod confirm in the core, role check, duplicate copies a secret inside the core only); T10 (quick filter builds SQL from typed text); T11 (what leaves the app in a message: schema, SQL, error; never rows unless the user adds them) |
| Data loss | T01 (the user's SQL must survive switch and restart); T03 (export never overwrites without the OS dialog's own confirm; partial file removed) |
| Migration / DB | T04 |
| Secrets | T01 (nothing secret persisted); T04 (duplicate, role check) |

## Review Focus

1. **Nothing runs by itself.** T01 `restored_tab_never_runs_by_itself`; T08 `preview_tab_opens_structure_not_data_run`,
   `select_100_runs_only_on_click`; T11 `ask_agent_never_sends_or_runs`.
2. **Prod and read-only.** T04 `prod_write_without_typed_name_refused_before_any_statement`,
   `prod_read_needs_no_name`; T03 `export_runs_read_only`; T06 `catalog_reads_only`.
3. **No secret on disk or in the UI.** T01 `workspace_never_persists_rows_passwords_or_error_detail`; T04
   `duplicate_never_returns_password`.
4. **Plan numbers are right.** T02 `hottest_is_max_own_time_not_root`, `own_time_subtracts_children_times_loops`.
5. **Copy copies what is selected.** T09 `copy_formats_use_selection_with_headers`, `append_page_keeps_old_pages`.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥ | Flags |
|---|---|---|---|---|---|
| T00 | L | Docs: SPEC §17 S-DB-10..17 + Later list, ARCHITECTURE §18, plan, ROADMAP, TRACEABILITY gap lines | – | yes | – |
| T01 | U | DbView stays mounted; `useDbWorkspace`; persist and restore tabs, SQL, result metadata | T00 | no (App.tsx) | data |
| T02 | R+U | EXPLAIN: BUFFERS with ANALYZE; `planModel.ts`; new plan view | T00 | yes | – |
| T03 | R+U | Export: Markdown, cancel by tab, export menu and dialog + FakeApi | T00 | no (ipc) | data |
| T04 | R | Migration `environment`; prod confirm in `db_run`; role check on Save; `db_connection_duplicate`, `db_connection_status` + FakeApi | T00 | no (ipc, DB) | SEC · DB |
| T05 | U | Connection list with status, environment tag everywhere, prod typed confirm, Duplicate, role result, agent switch "Sắp có" | T04, T01 | no | – |
| T06 | R | `pgclient/catalog.rs`: one read per database, caps, `db_catalog` + FakeApi | T00 | no (ipc) | – |
| T07 | U | Catalog store: autocomplete in every tab, tree search over the catalog, `schemaMarkdown` | T06, T01 | yes\* | – |
| T08 | U | Tree: virtualised, preview vs pinned tab, context menu, recent tables | T07 | yes\* | – |
| T09 | U | Grid A: chunked paging, copy selection with headers (5 formats), Ctrl+A, drag-select | T01 | yes\* | – |
| T10 | U | Grid B: find in results, value panel Copy + JSON tree, per-column quick filter | T09 | yes\* | SEC |
| T11 | U | Ask an agent: explain, fix error, write from Vietnamese; session picker; open SQL from a reply | T07, T09 | no (chat Markdown) | SEC |
| T12 | L | Close: budgets in PERF.md §DB, screenshots, traceability, ROADMAP | all | – | – |

\*Only files under `ui/src/features/db/` and `ui/src/state/dbWorkspace.ts`: parallel with other milestones, serial
within the M17 UI lane.

**Waves:**
- **W0:** T00.
- **W1:** T02 (R part) ∥ T04 ∥ T06 (each adds IPC: merge one after the other, rebasing `ui/src/ipc/*`); T03 R part after
  T04 merges.
- **W2 (UI, serial):** T01 → T02 (U) → T03 (U) → T05 → T07 → T08 → T09 → T10 → T11.
- **W3:** T12.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>` (the cluster tests skip with a message
when `AC_PG_BIN` finds no PostgreSQL), U tasks run `npm --prefix ui test -- <files>`. Every task runs `npm run check`.

## Later (not in M17; each needs its own approval)

- Saved queries and snippets (per connection, with folders and search).
- SQL formatter: **needs approval: `sql-formatter`** (npm, MIT); hand-rolled formatting is rejected (too many dialect
  cases).
- Agent read-only query tool (DB-R3, S-DB-4, S-DB-7..9): MCP bridge, per-session token, audit list and transcript card.
  Until then the agent switch is labelled "Sắp có" (T05).
- ER diagram of a schema.
- SSH tunnel to a server: **needs approval** of a dependency (an SSH client crate) or of a design that spawns `ssh.exe -L`
  through the M11 forward code.
- Editing data inline in the grid (UPDATE generated from edited cells, with the write confirm).

## Rejected

- **Persisting result rows** so a restart shows the old grid: rows can hold personal data and can be large; a restored
  tab shows the metadata and **Chạy lại** instead (S-DB-10).
- **Persisting the workspace in the app database through a new IPC:** the workspace is view state of one window; the
  page's storage is enough (as `ac.db.panelWidth` and `ac.sidebar.width` already are), and needs no migration.
- **A prod write gate in the UI only:** a UI bug would write to production. The core checks the typed name (T04).
- **Introspecting on every keystroke or per tab:** one catalog per database, shared by all tabs (T06, T07).
- **Sending row values to an agent by default:** Ask an agent sends schema, SQL, error and plan; rows go only through the
  existing "Gửi cho agent…" that the user chooses (S-DB-6).
- **Running the agent's SQL from the transcript:** the reply's SQL opens in a new query tab, unrun (T11).

## Open / unsure

- Whether `tokio-postgres` exposes the table OID of a result column (`Column::table_oid`): believed yes in 0.7; if so, T09
  offers INSERT for a query result whose columns all come from one table, else INSERT is offered on table Data tabs only
  (the plan's default).
- Whether `@codemirror/lang-sql` 6.10 resolves table aliases (`o.` after `FROM orders o`) from the `schema` option:
  believed yes; T07 has a test, and if it fails the dev records it here and keeps plain completion.
- The planner did not open `pgclient/mod.rs` `save` or `tabs`; the shape of `DbSaveOutcome` and the export's tab
  registration are proposals: the dev reads the code first and may refine the Interfaces block before the red tests.

---

### Task M17-T00 (L): Docs. SPEC §17 additions, ARCHITECTURE §18, plan, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (§17: S-DB-10..17, the Later line), `docs/design/DB_CLIENT.md` (§1 "Not in v1" points
to the M17 Later list), `docs/architecture/ARCHITECTURE.md` (§18), `docs/plans/M17-db-batch1.md` (this file),
`docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] SPEC §17 S-DB-10..17 and the Later line.
- [x] One "Accepted gap: planned in M17-Tnn" line per new id: S-DB-10→T01, S-DB-11→T02, S-DB-12→T03, S-DB-13→T05,
  S-DB-14→T07, S-DB-15→T08, S-DB-16→T10, S-DB-17→T11.
- [x] ARCHITECTURE §18.
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0.

---

## Phase 1: keep the work

### Task M17-T01 (U): DbView stays mounted; workspace persisted

**Files:** `ui/src/state/dbWorkspace.ts` (new), `ui/src/state/dbWorkspace.test.ts` (new), `ui/src/app/App.tsx` (keep the
DB view mounted, hidden, after its first open), `ui/src/features/db/DbView.tsx`, `ui/src/features/db/DbQuery.tsx`,
`ui/src/features/db/DbTable.tsx`, `ui/src/features/db/DbData.tsx`, `ui/src/features/db/DbView.workspace.test.tsx` (new),
`ui/src/i18n/settings/db01.{vi,en}.ts` (new).

**Depends:** T00. **∥:** no (`App.tsx`). **Flags:** data loss (the user's SQL).

**Interfaces:**
```ts
// ui/src/state/dbWorkspace.ts — zustand store, the single owner of DB view state
export type DbTabState =
  | { kind: "query"; id: string; connectionId: string; database: string; number: number; name?: string;
      sql: string; editorSize?: number; lastRun?: DbRunMeta; preview?: false }
  | { kind: "object"; id: string; connectionId: string; location: ObjectLocation; mode: "data" | "structure" | "ddl";
      preview: boolean; dataFilter?: string; dataSort?: { column: string; desc: boolean } };
export type DbRunMeta = { keyword: string; rows: number | null; durationMs: number; finishedAt: string;
                          sqlstate?: string; failed: boolean };          // never row values, never error detail
export interface DbWorkspace {
  version: 1; currentConnectionId: string | null; selectedDatabase: Record<string, string>;
  tabs: DbTabState[]; activeTabId: string | null; recent: Record<string, ObjectLocation[]>; // ≤ 10 per connection
  panelWidth: number;
}
export const DB_WORKSPACE_KEY = "ac.db.workspace";
export function persistable(w: DbWorkspace): DbWorkspace;   // pure: drops what may not reach disk, caps sizes
export function restore(raw: string | null, connections: DbConnection[]): { workspace: DbWorkspace; dropped: number };
```
- `App.tsx` renders `<DbView>` from the first time `view === "db"` and then keeps it, with `hidden` and `inert` while
  another view is shown. The live run objects (rows, open cursors, plan text) live in the store in memory only.
- `persistable` caps: 30 tabs, 256 KiB of SQL per tab, 1 MiB in total (the oldest inactive tab's SQL is dropped first,
  with a Notice on next start). Writes are debounced 500 ms and flushed on `beforeunload`.
- `ac.db.panelWidth` is migrated into the workspace once and removed.
- A restored query tab shows its SQL and a line "Lần chạy trước: 1.204 dòng · 320 ms · 23/11/2026 14:05" with **Chạy
  lại** (runs only on click). A restored object tab opens on Cấu trúc and reads its structure; its Data runs on click.
- A cursor still open when the view hides stays open; the server's 5-min idle close (DB_CLIENT §5) applies and
  "Tải thêm" then says the result expired, with Chạy lại.

- [x] **Failing tests** (`// S-DB-10`):
  - `dbWorkspace.test.ts`: `persistable_drops_rows_and_error_detail`, `persistable_caps_tabs_and_sql`,
    `restore_drops_unknown_connections`, `corrupt_saved_workspace_starts_empty`, `newer_version_starts_empty`,
    `panel_width_migrated_once`;
  - `DbView.workspace.test.tsx`: `keeps_tabs_sql_and_results_across_view_switch` (rows still on screen after chat →
    db), `restores_tabs_and_sql_after_restart_without_rows`, `restored_tab_never_runs_by_itself`,
    `workspace_never_persists_rows_passwords_or_error_detail` (inspects `localStorage` after a failed run and a
    connection save), `deleted_connection_tabs_are_dropped_with_notice`, `hidden_db_view_owns_no_shortcuts`
    (Ctrl+Enter in the chat composer while the DB view is hidden calls no `dbRun`).
- [x] **Verify:** `npm --prefix ui test -- src/state/dbWorkspace.test.ts src/features/db`; `npm run check`.

**Review:** data loss (debounce plus flush; nothing typed is lost on view switch); privacy (what reaches
`localStorage`); UX: restored, expired and dropped states; Vietnamese wording. **Benchmark:** DataGrip and TablePlus
restore tabs; we also restore the last run's metadata and never the rows, and never run on restore.

---

## Phase 2: read and export

### Task M17-T02 (R+U): EXPLAIN that reads right

> CEO DECISION 25/11 12:07: PostgreSQL 18 includes buffers by default with ANALYZE; its cluster assertion may be baseline-green. Add a RED unit test of the actual EXPLAIN options sent by the core, then explicit BUFFERS for PostgreSQL <=17. Model/UI remain RED first.

> CEO REVIEW R1 25/11: Gather excludes InitPlan/SubPlan from participant scaling; CTE InitPlan setup stays in the first CTE Scan instead of being subtracted again. Never-executed nodes have no estimate warning, zero maxima have no hottest node, and buffers include local hit/read counters.

**Files:** `crates/ac-core/src/pgclient/run.rs` (`EXPLAIN (FORMAT JSON, ANALYZE, BUFFERS)` when `analyze`),
`crates/ac-core/tests/pgclient_run.rs`; `ui/src/features/db/plan/planModel.ts` (new),
`ui/src/features/db/plan/planModel.test.ts` (new), `ui/src/features/db/DbPlan.tsx` (rewrite),
`ui/src/features/db/DbPlan.test.tsx` (new), `ui/src/features/db/db.css`, `ui/src/i18n/settings/db02.{vi,en}.ts` (new).

**Depends:** T00. **∥:** yes (no IPC change). **Flags:** –

**Interfaces:**
```ts
export interface PlanNode {
  id: number; type: string; relation?: string; index?: string; children: PlanNode[];
  loops: number; planRows: number; actualRows?: number;                 // per loop, as PostgreSQL reports them
  totalCost: number; ownCost: number;                                   // ownCost = total − Σ children total, ≥ 0
  totalMs?: number; ownMs?: number;                                     // totalMs = Actual Total Time × loops (÷ workers under Gather)
  share: number;                                                        // ownMs ÷ execution time, else ownCost ÷ root cost
  estimate?: { factor: number; direction: "over" | "under" };           // max(a,e) ÷ max(1,min(a,e)); flagged ≥ 10
  conditions: { label: "filter" | "index_cond" | "recheck" | "hash_cond" | "merge_cond" | "join_filter"; text: string }[];
  removedByFilter?: number; buffers?: { sharedHit: number; sharedRead: number; localHit: number; localRead: number; tempRead: number; tempWritten: number };
}
export function buildPlan(json: string): { roots: PlanNode[]; executionMs?: number; planningMs?: number; hottest?: number };
```
- The view is a tree (`role=tree`) whose rows show: node type and relation, own time (or own cost), a share-of-total
  bar, rows "ước tính 10 · thực tế 12.400 · Ước tính thấp hơn ×1.240" with the factor flagged from 10×, loops, buffers, and the
  conditions in monospace. The hottest node is marked "Tốn nhất (thời gian riêng)" and scrolled into view; a toggle
  shows the raw JSON. Without ANALYZE the row says that times need **EXPLAIN ANALYZE** (the existing toggle).
  Actual/filtered rows say "per loop" when loops > 1; loops 0 says "Không chạy". Only non-zero buffer counters are shown; percentages always have one decimal.

- [x] **Failing tests** (`// S-DB-11`):
  - Rust: `explain_analyze_includes_buffers` (the cluster; the plan JSON has `Shared Hit Blocks`);
  - `planModel.test.ts`: `own_time_subtracts_children_times_loops`, `hottest_is_max_own_time_not_root`,
    `estimate_ratio_flags_10x_both_ways`, `without_analyze_uses_own_cost`, `reads_filter_index_cond_buffers_loops`,
    `parallel_workers_not_counted_twice`, `own_values_never_negative` (CTE Scan, InitPlan), `share_sums_to_one`;
  - `DbPlan.test.tsx`: hottest row marked and focused, keyboard tree, raw JSON toggle, the "needs ANALYZE" line.
- [x] **Verify:** `cargo test -p ac-core --all-features -- explain_analyze_includes_buffers`;
  `npm --prefix ui test -- src/features/db/plan src/features/db/DbPlan.test.tsx`; `npm run check`.

**Review:** numbers against a hand-checked plan fixture; Vietnamese wording of plan terms (kept: Seq Scan, Index Scan
as PostgreSQL names them). **Benchmark:** pgAdmin already shows exclusive/inclusive time, loops and estimate errors;
DataGrip offers tree/table and raw plans. We match those diagnostics inside the app, with buffers and keyboard access.

### Task M17-T03 (R+U): Export from the results

**Files:** `crates/ac-core/src/pgclient/export.rs` (`Markdown`; register the export under a tab id so `db_cancel`
stops it; delete `.part` on cancel or error), `src-tauri/src/commands/db.rs` (`db_export` gains `tab_id`),
`crates/ac-core/tests/pgclient_export.rs`; `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.db-export.test.ts` (new);
`ui/src/features/db/ExportDialog.tsx` (new), `ui/src/features/db/ExportDialog.test.tsx` (new),
`ui/src/features/db/DbQuery.tsx`, `ui/src/features/db/DbData.tsx` (toolbar button), generated `ui/src/bindings/`,
`ui/src/i18n/settings/db03.{vi,en}.ts` (new).

**Depends:** T00; merges after T04 (both change `db.rs` and the ipc files). **∥:** no (ipc). **Flags:** data loss.

**Interfaces:**
```rust
pub enum DbExportFormat { Csv, Json, Markdown }       // Markdown: GFM table; `|` escaped, newlines as <br>, NULL as empty
db_export(tab_id: String, connection_id: String, database: String, sql: String,
          format: DbExportFormat, path: PathBuf) -> Result<DbExportDone, DbError>;   // db_cancel(tab_id) stops it
```
- **Xuất…** sits in the results toolbar of a query tab (for the statement of the shown result) and of a table Data tab
  (the current SELECT with its filter and sort). The dialog: format (CSV, JSON, Markdown), the note "Xuất sẽ chạy lại
  câu lệnh này ở chế độ chỉ đọc, không giới hạn số dòng. Dữ liệu có thể khác với lưới nếu đã thay đổi.", then the
  Windows save dialog (`pickSavePath`, the OS asks before replacing a file). While it runs: "Đang xuất… 00:12" with
  **Huỷ**; done: "Đã xuất 1.204.311 dòng (84,2 MB)" with **Mở thư mục** (`openFolder`).
- A write, a script of several statements, or a tab without a statement: **Xuất…** is disabled with the reason.
- CEO 25/11 16:16: export the shown result statement from immutable executed SQL and its statement index, including one SELECT from Run All. Editing the buffer afterwards never changes the export target.
> NOTE (CEO 25/11 16:24): export_runs_read_only and export_refuses_write_or_script retain all existing assertions and are baseline-green regression guards. New Markdown and cancellation assertions supply RED evidence.
> NOTE (M17 implementation/review, 25/11): reuse the existing streaming exporter, one read-only statement from the shown executed result or applied Data filter/sort; no editor-draft substitution or automatic SQL. Markdown escapes markup/newlines/NULL. Tab admission/cancel/close preserve the grid cursor; cancellation removes this export's unique partial, and an OS cleanup failure is reported explicitly. DataGrip offers CSV/JSON/Markdown extractors; DBeaver also offers fetched-row export; this narrower flow explicitly warns that it reruns every row read-only.
> R1: test `exports_selected_result_from_executed_sql_after_buffer_edit` gained a section-row assertion, observed RED then GREEN. Export shares the results-tab row. Full gate `t03-r1-full-check.log` after main bd48eb83: Rust 74 summaries/2373 pass/0 fail/30 ignored, UI 255 files/3194 pass, scripts18/fmt/clippy/typecheck/trace278/temp cleanup GREEN. R1's 28 screenshots and four keyboard checks passed.
> R2: CEO 21:21 APPROVED with the one Data-filter flex fix and no further review round. Browser assertion first failed `filterY=176, exportY=212` (`t03-r2-layout-red.log`); after the CSS fix, same-row assertions pass at 1440 and 960 (`t03-r2-layout-green.log`), DB UI9 files/137 tests pass (`t03-r2-ui-db.log`). Five R2 screenshots individually reviewed. Self-review: only layout changes, no new dependency/SQL/secret flow; native Windows Save dialog remains untested. Full merge gate still required.

- [x] **Failing tests** (`// S-DB-12`):
  - Rust: `export_markdown_escapes_pipes_and_newlines`, `export_cancel_deletes_part_file`, `export_runs_read_only`,
    `export_refuses_write_or_script`;
  - `fake.db-export.test.ts`: `fake_export_accepts_markdown_and_cancel`;
  - `ExportDialog.test.tsx`: `export_note_says_rerun_read_only_without_limit`, `cancelled_picker_changes_nothing`,
    `export_sends_tab_sql_and_format`, `cancel_calls_db_cancel`, `write_statement_export_disabled_with_reason`,
    `export_error_shows_translated_title_and_detail`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test pgclient_export`;
  `npm --prefix ui test -- src/ipc/fake.db-export.test.ts src/features/db/ExportDialog.test.tsx`; `npm run check`.

**Review:** the partial file never survives; the note is honest; Vietnamese wording. **Benchmark:** DataGrip and DBeaver
open a wizard; TablePlus exports in two clicks but does not say it re-runs. Ours is two clicks and says what happens.

---

## Phase 3: connection safety

### Task M17-T04 (R): Environment, prod confirm, role check on Save, duplicate, status

**Files:** `crates/ac-core/src/db/migrations/00NN_db_environment.sql` (new; next free number at merge),
`crates/ac-core/src/db/mod.rs`, `crates/ac-core/src/pgclient/{model,mod,run,schema}.rs`,
`src-tauri/src/commands/db.rs`, `src-tauri/src/main.rs`, `crates/ac-core/tests/pgclient_safety.rs` (new),
`crates/ac-core/tests/db_m17.rs` (new), `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.db-safety.test.ts` (new),
generated `ui/src/bindings/`.

**Depends:** T00. **∥:** no (ipc, migration). **Flags:** security review, migration, secrets.

**Interfaces:**
```sql
ALTER TABLE db_connections ADD COLUMN environment TEXT NOT NULL DEFAULT 'none'
  CHECK (environment IN ('none','dev','staging','prod'));
```
```rust
#[derive(TS)] pub enum DbEnvironment { None, Dev, Staging, Prod }      // DbConnection.environment, DbConnectionInput.environment
#[derive(TS)] pub enum DbRoleCheck { Safe, Unsafe { superuser: bool, can_write: bool }, Unchecked { kind: DbErrorKind } }
#[derive(TS)] pub struct DbSaveOutcome { pub connection: DbConnection, pub role: DbRoleCheck }
#[derive(TS)] pub enum DbConnectionStatus { Connected, Idle, Failed { kind: DbErrorKind } }
#[derive(TS)] pub struct DbConnectionState { pub id: String, pub status: DbConnectionStatus }

db_connection_save(input: DbConnectionInput, accept_unsafe_role: bool) -> Result<DbSaveOutcome, DbError>;
db_connection_duplicate(id: String, name: String) -> Result<DbConnection, DbError>; // localized name from caller; write and agent off
db_connection_status() -> Vec<DbConnectionState>;                       // from the client cache; no network
db_run(tab_id, connection_id, database, sql, explain, prod_confirm: Option<String>) -> Result<DbRun, DbError>;
// new DbErrorKind: ProdConfirm (a write on prod without the database name typed), UnsafeRole (agent access on an unsafe role)
```
- **Prod confirm:** for a `Prod` connection, a run whose statements are not all reads (the existing classifier) is
  refused with `ProdConfirm` before any statement, unless `prod_confirm` equals the run's actual target `database`
  (CEO decision 25/11 14:06; the saved default must not confirm a different target). It is
  checked in addition to `write_enabled` and the existing write confirm.
- **Role check on Save:** Save connects with the saved password (introspection pool, 5 s) and reads `server_info`.
  `Unsafe` is returned for information; when `agent_access` is on and the role is unsafe, Save is refused with
  `UnsafeRole` unless `accept_unsafe_role`. A server that cannot be reached saves with `Unchecked`.
- **Duplicate:** copies every field, sets `write_enabled = false` and `agent_access = false`, and copies the password
  inside the core (`SecretStore` read then write under the new id). The password never crosses IPC. The caller supplies
  the name via `t("db.connection.copyName", { name })` (CEO review 25/11 15:10); the core never translates it.

- [x] **Failing tests:**
  - `db_m17.rs`: `migration_m17_keeps_connections`, `environment_checked`;
  - `pgclient_safety.rs` (`// S-DB-13`; the cluster and the in-memory store):
    `prod_write_without_typed_name_refused_before_any_statement` (re-reads the table: unchanged),
    `prod_write_with_wrong_name_refused`, `prod_write_with_typed_name_runs_after_write_confirm`, `prod_read_needs_no_name`,
    `save_with_agent_access_and_superuser_needs_accept`, `save_unreachable_server_saves_with_unchecked_role`,
    `duplicate_copies_password_inside_core_and_resets_write_and_agent`, `duplicate_never_returns_password`,
    `status_lists_connected_without_network`, `prod_confirm_matches_run_target_not_saved_default`;
  - `fake.db-safety.test.ts`: `fake_save_outcome_duplicate_status_and_prod_confirm`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test pgclient_safety --test db_m17`;
  `npm --prefix ui test -- src/ipc/fake.db-safety.test.ts`; `npm run check`.

**Review:** security: the prod check sits on the core path every run takes; duplicate keeps the secret in the core; no
password in logs (grep the diff). Migration on a database with rows.

### Task M17-T05 (U): Connection list, environment tag, prod confirm, duplicate

> NOTE (M17 lead, 25/11): short spec — replace the picker with keyboard-accessible connection rows, cached status while visible, localized duplicate and two-press delete; retain Save role feedback and the saved id; disable enabling agent access; show environment on rows/tabs/status/write confirms and require the actual target database name for prod writes. Verify stale/core `ProdConfirm`, exact case/whitespace, hidden polling, failed actions, duplicate/delete focus, and repeated Save. Reuse Menu/Modal/Switch/ErrorState; no new dependency or automatic SQL. TablePlus supplies colour tags/safe mode, DataGrip supplies data-source colour/read-only controls; this task adds the existing core-enforced typed-name gate and Save role feedback. Risks: delete removes saved secret/history (explicit second press), stale UI must still obey the core, no credential/row persistence. Extra test callers DbQuery.test.tsx (required below), DbView.test.tsx and DbView.workspace.test.tsx must follow the picker replacement; traceability/roadmap updates are required bookkeeping. RED/GREEN, self-review and final evidence appended here before commit.

**Files:** `ui/src/features/db/ConnectionList.tsx` (new), `ui/src/features/db/ConnectionList.test.tsx` (new),
`ui/src/features/db/ConnectionDialog.tsx`, `ui/src/features/db/ConnectionDialog.test.tsx`,
`ui/src/features/db/ProdWriteDialog.tsx` (new), `ui/src/features/db/DbView.tsx` (tab strip, status line),
`ui/src/features/db/DbQuery.tsx` (prod confirm before `dbRun`), `ui/src/features/db/db.css`,
`ui/src/i18n/settings/db05.{vi,en}.ts` (new).

**Depends:** T04, T01. **∥:** yes\*. **Flags:** –

**Behaviour:**
- The left panel's connection picker becomes a list: colour, name, environment tag (PROD red `--destructive`, STAGING
  amber, DEV green; none shows nothing), status dot and text from `dbConnectionStatus` (read on open, after each
  connect/disconnect, and every 30 s only while the list is on screen), and a row menu: Kết nối / Ngắt kết nối, Sửa,
  Nhân bản, Xoá (two presses). Empty: "Thêm kết nối PostgreSQL" + "Dán chuỗi kết nối" (DB_CLIENT §7).
- Duplicate passes `t("db.connection.copyName", { name: connection.name })` to `dbConnectionDuplicate(id, name)`.
- The tag also shows on every tab of that connection, in the status line and in the write confirm.
- Dialog: "Môi trường" select (Không đặt, dev, staging, prod). After Save, the role result shows in the dialog:
  Safe → nothing; Unsafe → the existing warning and the read-only role snippet; Unchecked → "Chưa kiểm tra được quyền
  của vai trò (không kết nối được). Kết nối vẫn được lưu."
- "Cho agent truy vấn (chỉ đọc)" is shown disabled with the badge **Sắp có** and "Agent chưa dùng được kết nối này;
  tính năng sẽ có trong bản sau." A connection saved earlier with it on shows it on with the same badge and can be turned
  off; turning it on is not offered until DB-R3.
- A write on a prod connection opens `ProdWriteDialog` after the existing write confirm: "Bạn sắp ghi vào **PROD** ·
  <tên kết nối>", the statement kinds and counts, a field "Gõ tên cơ sở dữ liệu để xác nhận: <database>", and **Ghi vào
  prod** enabled only on an exact match. `ProdConfirm` from the core reopens it.

- [x] **Failing tests** (`// S-DB-13`): `ConnectionList.test.tsx`: status from `dbConnectionStatus`, row menu actions,
  duplicate selects the copy, delete two presses, empty state; `ConnectionDialog.test.tsx`: environment saved, role
  results (three kinds), agent switch disabled with "Sắp có" and its description, an existing on-switch can be turned
  off; `DbQuery.test.tsx`: prod write needs the typed name and sends it as `prod_confirm`, a read on prod needs nothing,
  `ProdConfirm` reopens the dialog.
- [x] **Verify:** `npm --prefix ui test -- src/features/db`; `npm run check`.

**Review:** UX (list states, focus after duplicate and delete), colour plus text for the tag (S-GL-7, C8), Vietnamese
wording. **Benchmark:** TablePlus colour tags and "safe mode"; DataGrip's read-only data source; DBeaver's connection
types. Ours combines tag + core-checked typed name + role check on Save.

> NOTE (M17 lead, 25/11, T05 verification/self-review): initial RED `work/m17/t05-red-ui.log` had 13 assertion failures (43 baseline passes); subsequent assertion REDs cover retrying the failed action, focus after last delete, blocking target changes during a mutation, stopping stale loading on status failure, showing a non-current row's disconnect error, and the delete-confirm environment tag. Final targeted `t05-ui-review-green.log`: 10 files / 156 tests passed. Final `t05-full-check-reviewed.log` (check.sh through rust_slot, target cur, jobs=4, PG18 temporary clusters, exit 0): Rust 74 result summaries / 2379 passed / 0 failed / 30 configured ignored; UI 257 files / 3219 tests passed (159.37 s), fmt/clippy/typecheck/traceability/version/temp checks green. Initial gate found two invalid test-only ByRole options; fixed before this final gate. Screenshots: 52 individually inspected PNGs under `agent-console-screenshots-25-11/M17/T05` (11 important states x light/dark x vi/en at 1440x900, plus list/prod modal at 960x600); browser assertions check Escape/focus restoration, exact prod name and Enter dispatch once, disabled agent switch, no horizontal overflow, zero page errors. Own Vite/browser closed. Self-review: cached status has stale-response and hidden-document guards; mutations prevent duplicate submissions and preserve retry targets; duplicate/delete restore focus; saved ids are reused after unsafe/unchecked Save; core ProdConfirm reopens the dialog with captured SQL and the actual tab database, never auto-retries SQL. No core/IPC/credential storage changes, automatic SQL, new dependencies or unrelated refactors. Product text uses both locale dictionaries, environment uses text plus colour/icon. Benchmarks consulted: DataGrip data-sources-and-drivers dialog/FAQ and TablePlus manage-connections/toolbar documentation. Limits: screenshots exercise FakeApi in Edge; native Tauri interaction and real user databases were not exercised. Pending CEO approval and merge gate; these checkboxes record implementation verification only.

---

## Phase 4: one catalog, tree

### Task M17-T06 (R): One catalog read per database

> NOTE (M17 lead, 25/11): short spec — preserve the exact catalog IPC types below; one static SQL batch on the introspection client, BEGIN READ ONLY through ROLLBACK, no user SQL or credentials in the result. Compare two approaches: per-schema/per-table queries reuse the lazy browser but violate the one-round-trip contract; one bounded streamed batch reuses its client and supplies all schemas/tables/columns/PK/FK/functions in deterministic schema order. Choose the latter, with 20k relation / 100k column / 8 MiB serialized JSON bounds and explicit truncation. Test cold connect + 1000 tables <=1s, metadata-only behavior, hostile search_path, temporary/system schema exclusion, empty schemas, composite FK column order and the exact wire request count. DataGrip loads metadata for later use (https://www.jetbrains.com/help/datagrip/introspection.html); DBeaver supports a separate metadata connection (https://dbeaver.com/docs/dbeaver/Admin-Manage-Preferences/). Match reusable metadata with our existing introspection pool, add explicit one-round-trip/size/read-only contracts. No UI/cache integration until T07, no schema writes, persistent catalog or new dependency. Add required plan/ROADMAP/TRACEABILITY evidence outside the file list, with reasons in commit. RED evidence precedes implementation; contract-only stubs let the tests fail by assertion, not missing imports.

**Files:** `crates/ac-core/src/pgclient/catalog.rs` (new), `crates/ac-core/src/pgclient/{mod,model}.rs`,
`src-tauri/src/commands/db.rs`, `src-tauri/src/main.rs`, `crates/ac-core/tests/pgclient_catalog.rs` (new),
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.db-catalog.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T00. **∥:** no (ipc). **Flags:** –

**Interfaces:**
```rust
#[derive(TS)] pub struct DbCatalog {
    pub schemas: Vec<DbCatalogSchema>, pub truncated: bool, pub read_at: String,
}
#[derive(TS)] pub struct DbCatalogSchema { pub name: String, pub relations: Vec<DbCatalogRelation>, pub functions: Vec<String> }
#[derive(TS)] pub struct DbCatalogRelation {
    pub name: String, pub kind: DbObjectKind, pub columns: Vec<DbCatalogColumn>,
    pub foreign_keys: Vec<DbCatalogForeignKey>, pub comment: Option<String>,
}
#[derive(TS)] pub struct DbCatalogColumn { pub name: String, pub type_name: String, pub nullable: bool, pub primary_key: bool }
#[derive(TS)] pub struct DbCatalogForeignKey { pub columns: Vec<String>, pub ref_schema: String, pub ref_table: String, pub ref_columns: Vec<String> }
db_catalog(connection_id: String, database: String) -> Result<DbCatalog, DbError>;
```
- One round trip on the introspection pool, inside `BEGIN READ ONLY … ROLLBACK`: relations (`pg_class` kinds r, p, v,
  m, f), columns (`pg_attribute`, not dropped, `attnum > 0`), primary keys and foreign keys (`pg_constraint`), function
  names (`pg_proc`), excluding `pg_catalog`, `information_schema`, `pg_toast` and temp schemas. Caps: 20 000 relations,
  100 000 columns, 8 MiB of JSON; past a cap `truncated = true` and the rest is left out by schema order.
- Budget: a database with 1 000 tables answers within the DB_CLIENT §1b "connect + schema tree ≤ 1 s".

- [x] **Failing tests** (`// S-DB-14`; the cluster): `catalog_one_round_trip_lists_schemas_tables_columns_fks`,
  `catalog_excludes_system_schemas`, `catalog_caps_and_marks_truncated`, `catalog_reads_only` (a function with a side
  effect in the database is not called; the session is read-only), `catalog_1000_tables_within_budget`
  (`#[ignore]` unless `AC_PG_BIN`, records the time); `fake.db-catalog.test.ts`: `fake_catalog_from_seed`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test pgclient_catalog`;
  `npm --prefix ui test -- src/ipc/fake.db-catalog.test.ts`; `npm run check`.

**Review:** read-only; one round trip; caps.

> NOTE (M17 lead, 25/11, T06 verification/self-review): Rust RED `work/m17/t06-red-rust.log`: all 7 tests failed by assertion against the contract-only stub, including every named test plus separate column/escaped-UTF8 JSON caps. The first 20k-table fixture exceeded PostgreSQL relation locks; chunked its setup into 500-DDL transactions, then reran and observed all 7 valid assertion failures. Fake RED `t06-red-fake-caps.log`: 4 assertion failures. GREEN `t06-green-rust-1.log`: 7/7, including explicitly enabled ignored performance test, 42.88 s; cold connection + 1000 tables 70.9096 ms, 220111 serialized JSON bytes, one actual frontend simple-query request. `t06-fake-final.log`: 3 files / 16 passed; Fake catalog tests also run in the final full gate. Final `t06-full-check.log`, check.sh through rust_slot (target cur, jobs 4, debug 0, AC_PG_BIN PostgreSQL 18, no AC_LIVE), after integrating stable main 24fd4edd: exit 0, Rust 75 result summaries / 2403 passed / 0 failed / 31 configured ignored; UI 261 files / 3238 passed (167.96 s); fmt/clippy/typecheck/version/traceability/temp cleanup green. One development column-cap run timed out at the unchanged 5 s SQL limit: EXPLAIN showed a correlated PK scan repeated 100001 times; a single PK join removed that cause (observed EXPLAIN 2632.124 ms to 682.839 ms), temporary instrumentation removed, then all tests rerun. Self-review: static fully qualified metadata SQL, trusted local search_path, BEGIN READ ONLY, streamed complete batch through ROLLBACK even after truncation, error rollback, no credential/row data returned or persisted and no user function called. Caps include exact serialized byte checks and a bounded wire prefix, deterministic schema order, composite FK order, empty schemas and dropped-column exclusion; processing does not reserialize the accumulated catalog. Fake returns detached metadata and equivalent caps, without SQL. Types are generated by export_bindings, command is a thin core adapter, shared files changed additively, no new dependency. No UI in this task, hence no screenshots/native UI validation; real user databases and live agents were not exercised. S-DB-14's accepted gap stays until T07 connects the catalog to autocomplete/tree. Required plan/ROADMAP/TRACEABILITY bookkeeping are the only files outside the task list. Pending CEO approval and merge gate; checkboxes record implementation verification only.

### Task M17-T07 (U): Catalog everywhere: autocomplete, tree search, schema Markdown
> NOTE (M17 lead, 26/11, short spec): one in-memory cache per [connectionId,database] for this view; all tabs use the T06 catalog without opening schemas/tables. Compare continuing the per-node/per-tab feed (smallest diff, fails unopened-object completion) with sharing one catalog (chosen; cache and stale-response guards, no request on keystrokes or new tabs). Refresh explicitly and once after a schema-changing run; retain lazy browsing on catalog errors. Search folded schema/table/column/function names with open parents, 300 visible hits and a remainder count; clearing restores prior tree expansion. Show loading, retry and truncated states using house components. Schema Markdown puts focus tables and FK neighbours first, includes PK/FK/types and caps output at 8000 characters. DataGrip completes objects in caret scope (https://www.jetbrains.com/help/datagrip/auto-completing-code.html); DBeaver semantic completion uses table/column metadata and lexical scopes (https://dbeaver.com/docs/dbeaver/SQL-Assist-and-Auto-Complete/). Match requested metadata/alias completion through the installed CodeMirror SQL engine and use the same snapshot for whole-tree search; no new parser/dependency. Verify every named RED test plus cache reuse, Strict Mode, loading/error/retry/refresh/truncation, and no automatic dbRun. Risks: stale async responses, reread storms, changing a saved connection, overload signatures absent from the catalog, and untrusted names in agent Markdown. Keep metadata in memory, never persist it or execute SQL/agent messages. Out of scope: T08 tree virtualization/preview/context menu and T11 agent dispatch; no chat files. Required named DbQuery/DbView test edits and plan/ROADMAP/TRACEABILITY bookkeeping are justified outside the Files list.

**Files:** `ui/src/features/db/catalog.ts` (`useDbCatalog`, `catalogFilter`, `schemaMarkdown`),
`ui/src/features/db/catalog.test.ts` (new), `ui/src/features/db/DbView.tsx`, `ui/src/features/db/DbTree.tsx`
(search), `ui/src/features/db/DbTable.tsx` (stop feeding columns one table at a time), `ui/src/features/db/editor/SqlEditor.tsx`,
`ui/src/features/db/DbQuery.tsx` (refresh after DDL), `ui/src/i18n/settings/db07.{vi,en}.ts` (new).

**Depends:** T06, T01. **∥:** yes\*. **Flags:** –

**Interfaces:**
```ts
export function catalogFilter(catalog: DbCatalog, query: string, limit = 300): DbCatalogHit[];  // accent/case-insensitive, schema.table.column
export function schemaMarkdown(catalog: DbCatalog, focus: string[], maxChars = 8000): string;   // focus tables first, then FK neighbours
```
- The catalog is read when a database is first opened in a connection, kept per `[connectionId, database]` for the life
  of the view, read again by **Làm mới** (tree header) and once after a run whose statements include CREATE, ALTER,
  DROP, COMMENT or RENAME. Every query tab on that database completes schemas, tables, columns (with type as detail) and
  functions from it.
- The tree's filter searches the whole catalog (also schemas never expanded), shows hits as a tree with their parents
  open, "và N kết quả khác" past 300; clearing it brings back the tree as it was. Truncated catalog: one line "Cấu trúc
  quá lớn, gợi ý chỉ gồm một phần".
- Loading: the tree shows the skeleton; a failed read shows `ErrorState` with Thử lại and keeps the lazy tree working.

- [x] **Failing tests** (`// S-DB-14`): `catalog.test.ts`: `filter_finds_unopened_schema_tables_and_columns`,
  `filter_ignores_accents_and_case`, `schema_markdown_focus_first_and_caps`, `schema_markdown_lists_pk_and_fk`;
  `DbQuery.test.tsx`: `autocomplete_knows_tables_never_opened`, `alias_columns_complete` (see Open),
  `ddl_run_refreshes_catalog_once`; `DbView.test.tsx`: `tree_search_over_whole_catalog`, `catalog_error_keeps_tree`.
- [x] **Verify:** `npm --prefix ui test -- src/features/db`; `npm run check`.

> NOTE (M17 lead, 26/11, evidence/self-review): initial `work/m17/t07-red.log` compiled and failed 10 assertions (catalog `[]`, Markdown `""`, missing unopened-table/alias completion, missing whole-tree match/error/loading UI, no DDL refresh). Then GREEN. Five extra regression assertions cover dotted FK identifiers, remainder visibility/empty wording, late catalog snapshots, late lazy children, and same-named relations incorrectly included as function overloads in a truncated catalog; each observed RED before its fix. Final targeted `t07-db-reviewed.log`: 11 files / 171 tests PASS (21.26 s). Final `check.sh` via `rust_slot.sh`, `t07-full-check-reviewed.log`, exit 0 on integrated stable main `660c21d4`: 75 Rust result summaries / 2406 passed / 0 failed / 31 ignored; UI 263 files / 3259 tests PASS (170.07 s); fmt, clippy `-D warnings`, typecheck, temp cleanup, version and traceability GREEN (278 requirements, 0 missing, 74 accepted gaps). Earlier full gate was also GREEN before the last regression fix.
>
> Reviewed the full production/test diff: cache identity guards reject stale responses after Refresh/deletion, Strict Mode does not duplicate the read, overloaded routines retain their signatures and kinds, search keeps prior lazy expansion, and clearing/refresh/error paths remain usable. No new persistence, secret/row payload, dependency, Rust/IPC change, agent send or automatic `dbRun`; existing core prod guards remain in force. Markdown quotes SQL identifiers, contains arbitrary newlines/backticks in indented code and respects the 8000-character cap. Existing CodeMirror alias resolution is reused; this does not claim a full semantic SQL engine. T08 virtualization remains pending.
>
> After-only screenshots: `<screenshots>/M17/T07 (root recorded on BOARD)`, 40 PNG individually viewed: search, completion, overflow, empty, loading, error, truncation and routine overloads in light/dark × vi/en at 1440×900; search/error also at 960×600. 48 browser checks PASS (including revised states): layout, theme, keyboard parent focus, expansion restoration, zero automatic SQL, zero page errors. House ellipsis retains full names in tooltips. Own Vite and browser processes stopped. Required extra named test files plus plan/ROADMAP/TRACEABILITY bookkeeping are the only Files-list exceptions. Await CEO review/APPROVED and full merge gate before cleanup/completion.

**Review:** UX of search states; no re-read storm. **Benchmark:** DataGrip and DBeaver complete from full
introspection; pgAdmin only partly. Ours matches them and also searches the tree over the same catalog.

> NOTE (26/11, merge-gate follow-up): the first merge was rolled back by portability because the screenshot root added in the evidence NOTE contained a machine-specific home path after the branch gate. Reproduced the assertion RED locally, replaced only that path with the portable screenshot-root reference, then portability 2/2 GREEN. No product/test changes or new screenshots required; CEO's product approval stands. Check portability again after final documentation edits and staging.
>
> Follow-up full verification on integrated stable main `dd08a217`: `t07-full-check-portable.log` exit 0; Rust 75 summaries / 2414 passed / 0 failed / 31 ignored; UI 264 files / 3261 passed (187.08 s), fmt/clippy/typecheck/version/temp/trace GREEN (278 requirements, 0 missing, 72 accepted gaps). Only this NOTE changed after the product approval; final script tests and traceability are checked again after documentation staging, with no machine-home paths in added diff lines.

### Task M17-T08 (U): Tree: virtualised, preview and pinned tabs, context menu, recent tables

> NOTE (implementation scope): fixed 28px rows with 10-row overscan, sibling ARIA counts and keyboard reveal; one italic Structure preview, explicit Data activation pins before running. Context actions reuse Menu and the existing DbQuery execution/confirmation path; run intent is transient and never persisted. Recent entries deduplicate per connection and persist at 10. Edge cases: offscreen keyboard focus, quoted identifiers, routine SELECT disabled, StrictMode single execution, restoration never runs. No IPC/backend/dependency change. Extra callers outside Files: DbQuery.tsx carries explicit context-run intent through its existing split/guard path; catalog.ts and editor/SqlEditor.tsx carry the target default schema; DbView.test.tsx updates intentional Data-on-open expectations. Plan/ROADMAP/TRACEABILITY are required bookkeeping. Comparisons: [DataGrip preview tabs](https://www.jetbrains.com/help/datagrip/using-code-editor.html) replace italic previews and pin on double-click/edit; [TablePlus table open](https://tableplus.com/docs/gui-tools/working-with-table/table) opens paged Data. Here Structure preview avoids automatic data SQL; SELECT 100 requires the named menu action. Risks: no data mutation is added, clipboard errors stay visible/localized, preview replacement cleans memory/cursors, existing production guards remain in DbQuery/core. CEO T07 refresh-icon nit included. Extra DbSkeleton.tsx keeps tree loading feedback compact; FakeApi fake.ts honors the trailing integer LIMIT in generated table fixture queries so SELECT 100 screenshots show 100 rows. Visual review exposed resize focus loss and bottom-placed empty feedback: both are covered by assertion-red regressions before fixes. Evidence: t08-red.log plus t08-double-red.log cover all 10 named assertion failures; t08-scroll-red.log covers filter reset; t08-visual-red.log has four assertion failures (resize scroll position, notice order, skeleton flex-grow, 1000 versus 100 rows). t08-visual-green2.log: all 15 tree tests pass under StrictMode. SQL execution remains exclusively on explicit menu activation; production validation and cancellation remain in the existing execution path.

**Files:** `ui/src/features/db/DbTree.tsx`, `ui/src/features/db/DbTree.test.tsx` (new), `ui/src/features/db/DbView.tsx`
(preview tab), `ui/src/state/dbWorkspace.ts` (`recent`), `ui/src/features/db/db.css`,
`ui/src/i18n/settings/db08.{vi,en}.ts` (new).

**Depends:** T07. **∥:** yes\*. **Flags:** –

**Behaviour:**
- Rows are 28 px and only the visible window (plus 10 above and below) is in the DOM; `aria-setsize` and
  `aria-posinset` keep the counts for screen readers. Keys of S-DT-6.
- **Single click** (or Enter) opens a **preview tab** (title in italics, one per window, replaced by the next single
  click) on **Cấu trúc**; **double click**, typing in it, sorting, filtering or running pins it (title upright).
  The preview never runs a data query by itself.
- **Context menu** (right click, Menu key, Shift+F10): **SELECT 100 dòng** (new query tab with
  `SELECT * FROM "s"."t" LIMIT 100;`, run on that click), **Sao chép tên** (qualified, quoted only when needed),
  **Truy vấn mới tại đây** (new query tab on that database, autocomplete default schema = that schema), **Làm mới**.
- **Gần đây**: the last 10 objects opened on this connection, above the tree, kept in the workspace.

- [x] **Failing tests** (`// S-DB-15`): `ten_thousand_tables_render_a_window`, `preview_tab_replaced_by_next_single_click`,
  `double_click_pins`, `edit_or_run_pins_preview`, `preview_tab_opens_structure_not_data_run`,
  `select_100_runs_only_on_click`, `copy_name_quotes_when_needed`, `new_query_here_sets_default_schema`,
  `recent_tables_kept_and_capped`, `context_menu_by_keyboard`.
- [x] **Verify:** `npm --prefix ui test -- src/features/db/DbTree.test.tsx src/features/db`; `npm run check`.

> NOTE (final verification, 26/11 02:12): integrated stable main `8c1bb64c`; `t08-full-check-portable.log` exited 0: Rust 75 summaries / 2421 passed / 0 failed / 31 ignored; UI 266 files / 3277 passed (167.21 s). fmt, clippy, typecheck, version, all 18 script tests, temporary-cluster cleanup and traceability GREEN (278 requirements, 0 missing, 71 accepted gaps). Task Verify: 12 DB files / 186 passed (23.78 s), including all 15 tree tests under StrictMode. Product code was unchanged throughout the gate. Final documentation/staging portability and script checks run again before commit.
>
> Self-review: read the complete production/test diff, including changed callers and fixtures. No persisted run request, data row, error detail or secret was added; workspace retains only existing object metadata, preview state and default schema. Preview replacement clears memory/cursors; no SQL runs on preview open, restoration or menu opening. Explicit SELECT 100 reuses existing split/production guards and is consumed once under StrictMode. Virtual row counts, offscreen keyboard focus, filter reset and resize geometry are tested; existing cancellation and request-identity guards remain. Copy quotes PostgreSQL keywords and embedded quotes, and reports clipboard failure through localized UI. No new dependency, backend/IPC command or generated binding.
>
> After-only evidence: `<screenshots>/M17/T08` (root on BOARD), 72 PNG individually viewed and 72 browser QA checks PASS: preview, pinned, context, SELECT 100, 10000-object window, empty, loading, error and 10 recent objects; each light/dark x vi/en at 1440x900 and 960x600. Checked actual focus visibility after resize, no root horizontal overflow, localized feedback, production text plus icon, and exactly 100 data rows from explicit SELECT 100. All own Vite and screenshot-browser processes stopped. Await CEO review/APPROVED and full merge gate before cleanup/completion.
**Review:** a11y of the virtualised tree; focus stays on the row while the window scrolls. **Benchmark:** DataGrip
preview tabs and speed search; TablePlus SELECT on open; ours adds catalog-wide search and keeps the preview read-only.

---

## Phase 5: grid

### Task M17-T09 (U): Grid A: paging without O(n²), copy the selection, Ctrl+A, drag-select
> NOTE (26/11): RowStore keeps immutable page references; append never visits old rows. The grid reuses virtualization, Menu and clipboard error handling. Copy uses the current range/whole row, or all loaded rows before a selection; Ctrl+C includes headers, Ctrl+Shift+C omits them. Large copies yield between frames and Esc cancels before clipboard write. Edge cases include branching stores, NULL versus empty CSV, spreadsheet-safe TSV, duplicate JSON names, exact int8 text and quoted identifiers/literals. Capture starts when a drag leaves its starting cell, preserving Chromium double-click; only one edge-scroll frame is pending.
>
> Decisions: INSERT requires the explicit quoted Data-tab target; DbColumnMeta has no origin OID, so query INSERT stays disabled under the plan default. [DataGrip](https://www.jetbrains.com/help/datagrip/export-data.html) offers selected-cell extractors/headers and [DBeaver](https://dbeaver.com/docs/dbeaver/Data-Viewing-and-Editing/) advanced copy/INSERT; this task provides the five planned selection formats with cancellable construction. R1 review removes repeated Copy verbs, fixes English singular counts and checks double-click/drag/Shift+click in real Chromium; evidence and gate totals live on BOARD.
>
> Scope deviations: DbQuery.tsx and DbData.tsx adopt the UI-local RowStore run type; DbData supplies its known table. resultFormats.ts exports existing CSV/Markdown escaping for reuse. ROADMAP/plan/TRACEABILITY are required bookkeeping. Self-review: no new SQL execution, IPC, dependency, secret log, persistence or production write path; INSERT is clipboard text only. Cancellation/unmount invalidates clipboard jobs, existing failure handling and environment labels remain. RowStore random lookup walks page nodes; T12 must measure scrolling and final clipboard string allocation. Screenshots use fake data and a mocked clipboard; real clipboard permissions are not claimed.
**Files:** `ui/src/features/db/resultPaging.tsx`, `ui/src/features/db/resultPaging.test.ts` (new),
`ui/src/features/db/grid/ResultsGrid.tsx`, `ui/src/features/db/grid/copyFormats.ts` (new),
`ui/src/features/db/grid/copyFormats.test.ts` (new), `ui/src/features/db/grid/ResultsGrid.test.tsx`,
`ui/src/i18n/settings/db09.{vi,en}.ts` (new).

**Depends:** T01. **∥:** yes\*. **Flags:** –

**Interfaces:**
```ts
export class RowStore { readonly length: number; row(i: number): (string | null)[]; append(page: (string | null)[][]): RowStore; }
// append keeps the old pages by reference: O(page) per page, not O(rows)
export type CopyFormat = "tsv" | "csv" | "json" | "markdown" | "insert";
export function copySelection(format: CopyFormat, columns: DbColumnMeta[], store: RowStore, sel: GridSelection,
                              opts: { headers: boolean; table?: string }): string;
```
- `appendDbPage` appends to a `RowStore`; the grid reads rows through it.
- Ctrl+C copies the selection as TSV **with headers** (Ctrl+Shift+C without). The menu (and the right click on a cell)
  has **Sao chép dạng** TSV, CSV, JSON, Markdown, INSERT; all act on the selection, or on every loaded row when nothing
  is selected, and the flash says how many rows were copied. INSERT is enabled on a table's Data tab, and on a query
  result only when every column comes from one table (see Open); otherwise disabled with "Chỉ có khi kết quả lấy từ
  một bảng". Values in INSERT: NULL, numbers and booleans as is, everything else as a quoted literal (`'` doubled).
- Ctrl+A selects every loaded cell; mouse drag selects a range (auto-scrolls at the edges); Shift+click extends.
- A copy over 50 000 cells is built in chunks between frames with "Đang sao chép…", and stays cancellable by Esc.

- [x] **Failing tests** (`// S-DB-16`): `resultPaging.test.ts`: `append_page_keeps_old_pages`,
  `hundred_pages_append_linear`; `copyFormats.test.ts`: `copy_formats_use_selection_with_headers` (table over five
  formats), `insert_quotes_literals_and_nulls`, `markdown_escapes_pipes`, `csv_quotes_commas_quotes_newlines`;
  `ResultsGrid.test.tsx`: `ctrl_a_selects_all_loaded`, `drag_selects_range`, `ctrl_c_copies_tsv_with_headers`,
  `insert_disabled_with_reason_for_multi_table_result`, `large_copy_reports_count_and_stays_responsive`.
- [x] **Verify:** `npm --prefix ui test -- src/features/db/grid src/features/db/resultPaging.test.ts`; `npm run check`.

**Review:** scroll fps unchanged (T12 measures); copy correctness. **Benchmark:** DataGrip extractors and DBeaver's
advanced copy; TablePlus copies as CSV/JSON/SQL. Ours covers the five common forms of the selection in one menu.

### Task M17-T10 (U): Grid B: find in results, value panel, quick filters

> NOTE (26/11): Acceptance: Ctrl+F searches only loaded cells, highlights matches, navigates/reveals without stealing input focus, and Esc returns to the current cell. ValuePanel copies the original value, shows a keyboard JSON tree or lossless Raw text, and bounds the UTF-8 preview to 1 MiB. Data quick-filter inputs apply only on Enter/Esc, escape quotes/backslashes/%/_, and combine with the captured free WHERE through the existing single-read dbSplit guard. Draft quick filters stay in memory; sorting uses applied values. Edge cases: no matches/NULL, appended pages, duplicate JSON keys and exact number tokens, invalid or oversized JSON, multibyte boundaries, trailing SQL comments, IME and input-native shortcuts.
>
> Approach: reuse the grid/clipboard/focus/virtualization and extract the existing preview; scanning yields between frames and JSON rendering windows visible nodes. A separate grid engine or editor package would duplicate existing behavior. [DataGrip](https://www.jetbrains.com/help/datagrip/explore-data-in-data-editor.html) has loaded-page search and server quick filters; [Beekeeper](https://docs.beekeeperstudio.io/user_guide/editing-data/) offers table filters and JSON viewing. This task combines loaded-row search, keyboard JSON inspection and quoted contains filters on the read-only path. Risks: SQL construction and large values; tests pin emitted literals and the split guard, preview limits do not alter copied data. No IPC, dependency, persistence or write capability added. Extra results-grid.css styles the planned controls; existing ResultsGrid.test.tsx adapts preview assertions to the explicit Raw toggle. DbData.test.tsx already existed despite the file list's “new” label; its export regression is retained. ROADMAP/TRACEABILITY record completion. Evidence follows on BOARD.
>
> Self-review: quick filters retain draft/applied separation and pass the existing single-read split/core guards; typing, find, preview and copy do not execute SQL. No values or new filter text are persisted or logged. Search cancellation releases its frame; JSON tree listeners/observers are cleaned up. New searches reset before paint; appending a page preserves the active match and scroll without clearing matches or showing a loading status; empty results and Escape from navigation buttons retain keyboard focus. Tree/Raw preserve duplicate keys, exact number tokens and original copied text. Both languages use existing tokens and explicit PROD text. No new write path; full DB performance budgets remain T12 work. The first full gate exposed the existing Windows diacritic regression in the new JSON-row ellipsis rule (3320 UI pass, one assertion fail); using the existing overflow-x: clip and min-width: 0 pattern restored all 11 Windows checks. The original export regression remains covered.

> Review round 1: the CEO reproduced an append rescan jumping to match 1, a changing accessible toggle name, and clipped filter placeholders. New append-position and stable-name assertions failed before their fixes. Search now distinguishes growing loaded rows from a new search, retains matches/count/index during an append scan, and reveals only after a new search. Raw text keeps one accessible name with aria-pressed. Filter inputs use the existing sideways-only clipping/ellipsis pattern; a real browser measured the old placeholder overflow (assertion RED) and the same fit-or-ellipsis assertion passed after the fix. Browser paging checks hold an actual FakeApi dbFetch response: 2/3 becomes 2/4 without moving scroll or focus. All 64 final after screenshots include this new state; no user DB is involved. Main e08900c2 integrated cleanly before revalidation, as requested by the CEO. Final history will contain one squashed feature commit.

> Pre-review evidence (26/11): assertion RED logs t10-initial-red.log, t10-quick-fixture-red.log, t10-focus-red.log, t10-raw-red.log, t10-empty-grid-red.log, t10-find-button-esc-red.log; initial full gate diacritic RED in t10-full-check-r1-red.log. Final t10-db-verify-r2.log: 16 files/228 tests pass; Windows regression: 11 pass; t10-full-check-r2.log exit 0 after merging main 4a44d7f5: fmt, clippy, 75 Rust summaries/2444 pass/0 fail/31 ignored, typecheck, 271 UI files/3321 tests pass (190.03s), script tests and traceability. Browser t10-browser-r2.log: 56 after screenshots (seven scenes, both languages/themes and 1440x900/960x600), all viewed; explicit checks pin no implicit SQL, navigation/focus, UTF-8 cap, lossless copy, emitted SQL and split refusal. Full DB performance remains T12; no real user DB was accessed.

> Round-2 evidence (26/11): final main f533fc63 (including CEO's test-only disk-host isolation fix) integrated cleanly, then git merge main confirmed up to date. t10-full-check-after-disk-fix.log exit 0: fmt/clippy/typecheck, 18 script tests, trace 278 requirements/0 missing/67 accepted gaps, 75 Rust summaries/2444 pass/0 fail/31 configured ignored, 274 UI files/3349 tests pass (213.34s). The earlier existing Rust assertion failure stays in t10-full-check-review-r1.log; its diagnostic rerun was interrupted on CEO order, not counted as green. Review regressions: t10-review-r1-red.log (two assertion failures), t10-placeholder-exact-red.log, then find/value 7+7 pass, exact DB Verify 16 files/230 pass, DB+Windows 17 files/241 pass, fast UI 273 files/3337 pass. Final t10-browser-review-final.log and qa.json cover 64 after screenshots (eight scenes, both languages/themes and both sizes), each visually inspected, including actual page append preserving position/scroll/focus and placeholder fit-or-ellipsis. No owned Vite/browser remains. Full diff reviewed for races, cleanup, privacy, SQL side effects and keyboard/i18n; no new issue found. Performance budgets are still unmeasured until T12.
**Files:** `ui/src/features/db/grid/ResultsGrid.tsx`, `ui/src/features/db/grid/GridFind.tsx` (new),
`ui/src/features/db/grid/ValuePanel.tsx` (new, out of `ResultsGrid.tsx`), `ui/src/features/db/grid/JsonTree.tsx` (new),
`ui/src/features/db/DbData.tsx` (quick filter row), `ui/src/features/db/grid/GridFind.test.tsx`,
`ui/src/features/db/grid/ValuePanel.test.tsx`, `ui/src/features/db/DbData.test.tsx` (new),
`ui/src/i18n/settings/db10.{vi,en}.ts` (new).

**Depends:** T09. **∥:** yes\*. **Flags:** security review (SQL from typed text).

**Behaviour:**
- **Find** (Ctrl+F while the grid has focus; the editor keeps its own Ctrl+F): a bar over the grid, matches over the
  loaded rows highlighted, "3/41", Enter and Shift+Enter move and scroll to the cell, Esc closes and gives the focus
  back to the cell. It says "Chỉ tìm trong N dòng đã tải" while more rows exist.
- **Value panel** (Enter, double click): the whole value, **Sao chép**, and for json/jsonb, or text that parses as a JSON
  object or array, a collapsible **JSON tree** (keyboard: arrows, Enter) with a Raw toggle. Values over 1 MiB show the
  first 1 MiB with a note.
- **Quick filter** on a table's Data tab: a row of inputs under the headers; a value becomes
  `"col"::text ILIKE '%value%'` (literal quoted by `quoteLiteral`, `%` and `_` escaped, `ESCAPE '\'`), joined with AND to
  the free WHERE text; Enter applies, Esc clears that column. It runs through the existing `dbSplit` check (one read).

- [x] **Failing tests** (`// S-DB-16`): `GridFind.test.tsx`: matches, count, navigation, focus return, "đã tải" note;
  `ValuePanel.test.tsx`: copy, JSON tree keys, raw toggle, size cap; `DbData.test.tsx`: `quick_filter_quotes_literal`
  (`O'Brien`, `50%`), `quick_filter_and_where_combined`, `quick_filter_esc_clears_column`.
- [x] **Verify:** `npm --prefix ui test -- src/features/db`; `npm run check`.

**Review:** security: the quick filter never splices raw text; a11y of the find bar and the JSON tree. **Benchmark:**
DataGrip has find in results and per-column filters; Beekeeper has quick filters; pgAdmin has neither. Ours has both,
on the read-only path.

---

## Phase 6: ask an agent

### Task M17-T11 (U): Ask an agent: explain, fix error, write from Vietnamese

> NOTE (26/11, short spec): reuse the existing Menu/Modal, chat draft and workspace stores. Explain/fix include only SQL-named tables and their FK neighbours; write uses the catalog capped at 8000 characters. Preserve existing draft text and attachments, open the chosen chat and focus its composer, with no send/run. Remember only connection id/database per chat in memory; reply SQL opens a fresh unrun tab, falling back to the current connection. Keep the DB module lazy through an import on the SQL button's click. Compare a second catalog read in the menu (smaller local change but violates the one-snapshot contract) with passing the existing T07 snapshot (chosen); DbView.tsx is the necessary extra prop-wiring file, justified here and in the commit. Existing explicit Send results remains separate from metadata-only Ask. Edge cases: no chat, working chat, filter/no match, empty description, catalog loading/error/retry/truncation, stale failed SQL after an editor change, quoted names/comments/strings, deleted origin and no connection. Privacy: whitelist message fields, exclude rows/password/URI/error detail; no automatic SQL or message. [DataGrip](https://www.jetbrains.com/help/ai-assistant/chat-mode.html) attaches database objects as chat context; [DBeaver](https://dbeaver.com/docs/dbeaver/AI-Assistance-settings/) configures schema/sample context and execution actions. This task uses the user's existing session and two explicit reviews: send the prepared draft, then run the opened SQL. No dependency/IPC or changes to Composer/Transcript/ToolRunGroup; MessageBubble changes only its SQL action per CEO's boundary ruling. Plan/ROADMAP/TRACEABILITY are required bookkeeping.

**Files:** `ui/src/features/db/ask/askMessage.ts` (new), `ui/src/features/db/ask/askMessage.test.ts` (new),
`ui/src/features/db/ask/AskAgentMenu.tsx` (new), `ui/src/features/db/ask/SessionPicker.tsx` (new; replaces the inline
picker of `ResultsGrid.tsx:434-447`), `ui/src/features/db/ask/AskAgent.test.tsx` (new), `ui/src/features/db/DbQuery.tsx`
(toolbar), `ui/src/features/db/grid/ResultsGrid.tsx` (uses the new picker), `ui/src/features/chat/MessageBubble.tsx`
(`CodeBlock`, `:21`: the "Mở trong Cơ sở dữ liệu" button on ```sql blocks), `ui/src/i18n/settings/db11.{vi,en}.ts` (new).

**Depends:** T07 (`schemaMarkdown`), T09. **∥:** no (chat Markdown). **Flags:** security review (what leaves the app).

**Interfaces:**
```ts
export type AskKind = "explain" | "fix" | "write";
export function askMessage(kind: AskKind, input: { sql: string; description?: string; error?: { sqlstate?: string;
  message: string; position?: number; hint?: string }; plan?: PlanNode[]; schema: string; environment: DbEnvironment;
  readOnly: boolean; language: "vi" | "en" }): string;    // pure; Markdown; never row values
```
- **Hỏi agent** in the query toolbar: **Giải thích câu lệnh**, **Sửa lỗi** (only after a failed run: SQL, SQLSTATE,
  message, position, hint, and the plan summary when one exists), **Viết SQL từ mô tả** (a box: "Mô tả bằng tiếng Việt
  điều bạn cần, ví dụ: doanh thu theo tháng của năm nay"). Each builds a message with the schema Markdown of the tables
  the SQL names (or the whole catalog up to 8 000 characters for Viết), the environment and "chỉ đọc / được ghi", and
  asks for one ```sql block.
- The picker lists chat sessions (not Terminal), most recent first, with project and agent, filterable; a working
  session is marked "tin nhắn sẽ xếp hàng". No chat session → "Chưa có phiên chat" with **Tạo worktree**.
- Choosing a session puts the message into that session's composer draft (`state/unsent.ts`, after any draft text),
  opens the session and focuses the composer. **It does not send**: the user reads it and presses Gửi.
- In the transcript, an agent's ```sql block gets **Mở trong Cơ sở dữ liệu**: a new query tab with that SQL on the
  connection and database the request came from (remembered per session for this run of the app; else the current
  connection), **not run**.

- [x] **Failing tests** (`// S-DB-17`): `askMessage.test.ts`: `explain_message_has_sql_schema_and_environment`,
  `fix_message_has_sqlstate_position_hint_and_plan`, `write_message_has_description_and_caps_schema`,
  `message_never_contains_row_values`; `AskAgent.test.tsx`: `ask_agent_never_sends_or_runs` (no `sessionSend`, no
  `dbRun`), `picker_lists_chat_sessions_recent_first`, `no_chat_session_offers_create`, `fix_disabled_without_error`,
  `draft_appended_not_replaced`, `open_sql_from_reply_opens_unrun_tab`.
- [x] **Verify:** `npm --prefix ui test -- src/features/db/ask src/features/chat`; `npm run check`.

> NOTE (26/11, verification/self-review): the initial ten named tests failed by assertion before implementation (`work/m17/t11-initial-red.log`: 2 files, 10 failed, 2.10s); later assertion-red cases covered quoted names, CTE/function and INSERT targets, expression FROM/grouped joins, JOIN USING/recursive CTE scope and maximum-size SQL fences. Final Ask tests: 20 passed; the task's Ask/chat verification and all DB regression tests: 47 files, 585 passed (99.22s). Final full `leads/check.sh` on integrated main `66abaac7`, via `rust_slot.sh`, exited 0 (`work/m17/t11-full-check-final.log`): 75 Rust summaries, 2446 passed/0 failed/31 configured ignored; UI 276 files/3369 passed (197.53s), fmt/clippy/typecheck, 18 script tests, temporary-directory guard and traceability green. All 112 after PNGs in the CEO-moved `agent-console-files/screenshots/25-11/M17/T11` were visually reviewed (light/dark, vi/en, 1440x900 and 960x600); the final browser runs passed 88 base + 16 Fix + 8 long-project checks. The long-project overflow assertion failed before reuse of the existing clipping/Tooltip pattern and passed afterward. Hashes establish that 66 unchanged final captures match the previously viewed images; 38 changed and 8 new images were individually viewed again (`work/m17/t11-visual-review.json`). Keyboard/focus, draft append, catalog retry and all empty/loading/error states checked. Self-review: only the supplied cached structure and whitelisted error/plan fields enter Ask; result rows, error detail and credentials do not. No send or query run occurs on selection/reply opening; the Fix browser flow has exactly its one explicit failed user run. Origin is in memory only; reply-list failure leaves the workspace untouched. Existing core prod gates remain on the explicit Run path. SQL metadata discovery reuses editor tokens and never executes SQL. No new dependency/IPC or forbidden chat-file edits; all new wording has vi/en keys. Deleted-origin/no-connection fallbacks were read in code, not separately exercised; no live model call or real user database was used. Owned Vite/browser processes stopped; shared build target retained under the CEO exception. CEO review/merge and T12 measurements remain pending.

> NOTE (26/11, CEO review fixes): CEO 14:04 requested three UI changes: reuse the existing New session label in the empty picker, group the SQL block's actions at the right with one inline margin, and give result sending its own picker title. The optional title preserves the question default; the existing create action is unchanged. Two label/title assertions failed before implementation (`t11-review-ui-assertion-red.log`); a real-browser layout assertion failed at a 32.84375px gap (`t11-review-layout-red.log`) before the margin change. The two Ask files then passed all 21 tests; final affected Ask/grid/Data verification passed 4 files/67 tests (36.32s, t11-review-targeted-final.log), with a fresh passing typecheck, 18 script tests and traceability (278 requirements, 0 missing, 68 accepted gaps). The affected browser run passed all 24 captures/checks (`t11-browser-review-green-r5.log`): reply, no-chat and result picker, light/dark, vi/en, 1440x900 and 960x600. Every updated image was individually viewed; there are now 120 final PNGs, with 96 unaffected images retained. No browser errors, overflow, implicit send or extra run occurred; the result-picker flow has exactly one explicit user Run. The external capture harness's initial startup/HMR failures are preserved and are not counted as assertion-red product evidence. Extra shared base `i18n/en.ts` and `vi.ts` are necessary for the reviewed result title and removal of the unused `db.grid.noSessions`; no chat stylesheet or unrelated code changed. Self-review found no new IPC, dependency, persistence, row-data exposure or execution path. Main is still `66abaac7` after the unrelated M15-T02 rollback; `git merge main` is already up to date. CEO 14:24 explicitly directed committing these fixes first and owns the following UI/docs fast merge gate; the earlier full gate above remains the Rust evidence, rather than claiming an unrun full gate on these UI changes.

**Review:** security/privacy: no row values, no connection string or password in the message; the reply's SQL never
runs. Vietnamese wording of the prompt. **Benchmark:** DataGrip AI Assistant and DBeaver AI send the schema to a vendor
model and can run the result; ours goes to the user's own session, in Vietnamese, and the user stays in charge of both
the message and the run.

---

## Phase 7: close

### Task M17-T12 (L): Close the milestone

> NOTE (26/11 19:44, CEO APPROVED round 1): CEO approved `be380721` / `5bc7affa`, including the retained accepted memory gap and the tracked narrow-layout badge gap. The CEO re-run checkbox and ROADMAP task line are closed by the CEO merge gate: `merge.sh` runs `check.sh` on the merged tree and refuses the merge on any failure; numbers are recorded in the CEO MERGED line. These ticks reach main only if that gate passes. CEO owns its PDB sidecar, requires C: >=15 GiB, and directed no other change and no M18.

> NOTE (26/11 19:36, CEO toolbar disposition): the pre-existing secondary environment pill clips at <=960 px because the hidden running controls retain their width (`DbQuery.tsx` 303-330, `db.css` 116). CEO approved deferral: primary PROD labels stay visible in the connection list, query tab and footer. Known narrow-layout gap is shown in `docs/design/audit/after-m17-workspace-light-en-960.png` and tracked once in IDEAS; fixing it later requires browser assertion RED and 960/1440 reshoots. No toolbar change in T12.

> NOTE (26/11 19:36, fresh branch gate): integrated main `1b85307e` is clean; `rust_slot.sh -> t12-full-check-inner.sh -> leads/check.sh` exited 0 after the user resumed. `work/m17/t12-full-check.log`: 77 Rust result summaries, 2483 passed / 0 failed / 32 configured ignored; 277 UI files / 3373 tests passed (211.65 s), fmt/clippy/typecheck, 18 script tests, temporary-run cleanup and traceability (278 requirements, 0 missing, 68 accepted gaps). C: 17.872 -> 17.964 GiB. The added ignored construction probe was separately run for 10000 samples; no real user DB or live agent was used. Source tree is unchanged from the validated measurement/screenshot tree. Self-review reconfirmed the one-line Find reset preserves search/append cancellation and removes only a redundant empty-state commit; lazy locale values/order are equivalent, both languages load synchronously, and no IPC, SQL execution, credential/row persistence or dependency was added. Memory remains the explicit accepted 80/15 failure per CEO 16:59; every functional S-DB-10..17 planned gap is covered. The pre-existing secondary PROD badge clipping at 960 EN was reported to CEO; primary PROD labels remain visible. CEO review, its gate, final task/ROADMAP ticks, merge and cleanup are pending; this is not a task-complete claim.

> NOTE (26/11 17:20, closeout evidence/self-review before full gate): the closed-Find Profiler assertion is GREEN; Find/grid regression is 6 files / 73 tests. Integrated main `15fd2b19`, typecheck/production Vite build and final bundle assertions pass: eager growth 2,898 gzip bytes (2,222-byte margin), DB closure 178,114 bytes. The announced 17:08–17:14 quiet window completed three natural CDP-free 100k×10 runs plus the tiny control, preserving every original failure. Post-fix WS growth 96.492/94.699/94.668 MiB (median 94.699), recovery +29.535/+26.719/+30.309 at 61.348/61.208/61.098 s; private loaded +92.629/+90.566/+86.883, recovery +6.953/+5.359/+4.543. The memory budget still fails and is explicitly retained as accepted per CEO 16:59 in PERF/TRACEABILITY, with one IDEAS allocation follow-up. Tiny growth 9.992 is not subtracted. Fresh first-page/scroll bounds pass; completed CPU/startup/catalog evidence is retained, not rerun unnecessarily. Traceability: 278 requirements, 0 missing, 68 accepted gaps. Review found no new IPC, SQL dispatch, row/password persistence, secret logging, dependency or lossy formatting; the only memory behavior change preserves an already-empty matches reference, while the open-Find/append/focus tests remain green. Both locale dictionaries keep exact effective values/override order; DB-only registration is synchronous inside the lazy entry. Construction measurement uses MemoryStore/in-memory SQLite and no connection. All 40 final screenshots reviewed; a pre-existing narrow EN toolbar secondary environment pill clips at 960 (DbQuery303/db.css116), while connection-list/tab/footer PROD labels remain visible. Reported on BOARD 17:19 for CEO disposition; no unapproved toolbar redesign. Full gate remains blocked by C: <15 GiB/CEO active icon gate; resource/sidecar ruling requested. No review/APPROVED/merge/completion claim yet.

> NOTE (26/11 17:04, CEO 16:59 memory ruling): allocation sampling is complete: 100k×10 allocates an estimated cumulative 68.55554 MiB versus tiny 1.94340 MiB, with cell JSX mapping 14.18783, V8 API 8.77607 (IPC/JSON split unknown), Tooltip 3.34804, React DOM props 3.19249 and fiber creation 2.24132 MiB. Native layout/paint is not measured by the JS sampler. Original-run private bytes now accompany working set for every process in PERF; run 3 loaded/recovery private growth +93.277/+6.758 MiB does not pass the loaded budget or change the metric. CEO keeps WS 80/15 and authorizes the minimal closed-Find no-op: its real ResultsGrid Profiler test failed expected 1 commit / actual 2, then the one-line reference-preserving reset was applied; tests remain pending the current CEO gate. After MERGED/BLOCKED and C: ≥12 GiB: targeted Find/grid regressions, production UI build, then one announced quiet window of three natural CDP-free repeats plus the tiny control, preserving all original failures. If still failing, CEO explicitly permits closeout with the memory budget retained as an accepted, numbered gap in TRACEABILITY/PERF and one IDEAS follow-up; this overrides the task's blanket gap-removal criterion only for that disclosed budget. No forced GC/trim/compression/interning, no budget increase. Disk briefly fell to 2.75 GiB in the CEO gate; M17 stopped heavy work and reported, CEO identified/delivered ongoing PDB cleanup. No fullgate/review/approval/closeout claim yet.

> NOTE (26/11 16:44, CPU and retention evidence): CEO 16:13's DB/control/DB/control CPU diagnostic is complete, with the measurement-only paint observer disabled identically before idle and CDP disconnected. DB runs 0.066374% / 0.061271% pass; controls 0.100884% / 0.074498% have 0.026386 percentage-point noise, with no DB excess. No SQL runs, and controls never open DB or make a DB call. The original post-query observer-active 0.212292% failed sample and incomplete first 122-second interval remain disclosed, rather than attributed to one cause. PERF gives every process's CPU seconds; IDEAS records baseline headroom only, per CEO. CEO 16:35 refined resource guards to allow diagnostics without dependencies/new target/native rebuild at 12–15 GiB, with one raw heap at a time. Three snapshots completed with summary/hash then exact raw-file deletion: live JS 10.5265/20.0138/10.5895 MiB (before/loaded/recovery), row data 0/8.45942/0 MiB. Loaded owners are expected React/current outcome references; after close zero RowStore/page/string nodes remain. The speculative measurement DOM retainer was not supported. This is snapshot/collection-assisted ownership evidence, not natural working-set proof: raw growth 99.105 MiB median and recovery +31.316 MiB still fail. No product memory fix has been written; CEO 16:01(4) requires stopping and reporting before changing code when evidence points toward renderer/collection rather than an app retainer. BOARD has the numbers and a proposed read-only allocation diagnostic for decision. All own processes/temporary PG stopped, resource guard respected, no task completion/full-gate/merge claim.

> BLOCKED (26/11 16:09, native budgets): the CEO-approved CDP-free diagnostic still fails working-set growth: three 100,000×10 runs grow 99.105/99.223/98.387 MiB (median 99.105, max 99.223; budget 80). The tiny 100×10 control grows 16.570 MiB, not subtracted from the result. Run 3 remains +31.316 MiB at 60.899 seconds after closing the query while keeping the DB view mounted (budget +15 within 60 seconds). Its subsequent 305.446-second idle with three connected fixtures uses 0.212292% machine CPU (budget <0.1%). Raw logs and per-process samples remain in `work/m17/t12-native-detached{1,2,3,control}.json`; PERF records timing boundaries and failed results, including the earlier suspect CDP-attached 120.223 MiB. CEO 16:01 authorizes read-only heap snapshots/owner sizes first, then an evidence-supported, lossless fix with assertion RED and a separate `fix(M17-T12)` commit, followed by three repeats plus the tiny control in a new quiet window. No memory fix has been written. Current C: <15 GiB blocks new heavy work; all owned measurement processes and the temporary PostgreSQL cluster were stopped, and window end was posted. Idle attribution needs a matching no-DB control; CEO decision requested, no unrelated monitor change.

> NOTE (26/11 15:20, budget blocker resolved): CEO 15:06 approved extending the lazy boundary to DB-only base keys. Refined control first proved 2,903 gzip bytes of eager growth (2,217-byte margin); production then matched exactly, with a 178,119-byte DB closure. All 277 moved-key uses and dynamic callers are in `t12-all-locale-uses.json`; notices, shell, skeleton, chat/SQL actions and shared errors/rejections stay eager. The new cold-module assertion failed because `db.filter` existed before the DB import, then passed after the fix (`t12-locale-assertion-red.log`, `t12-locale-green.log`). New render/switch and parity tests already passed as baseline coverage before the move, rather than being mislabeled RED. Final focused regression: 22 files, 279 passed; first locale/render run: 3 files, 38 passed. An initial harness used a nonexistent key and is explicitly excluded from valid RED evidence. New DB fragments register both languages synchronously in the lazy DbView entry; no App or i18n/index API change, extra request or new dependency. Test setup initializes DB translations only for direct child-component unit tests; a module-reset boundary test independently proves cold behavior. Extra locale files, DB entry, test setup and coverage edits are the authorized "T12 budget fix, CEO 15:03" plus 15:06 refinement. Native budget proof, shots and full/review/merge gates remain pending; native measurements wait for CEO's M15-T03 MERGED/BLOCKED window.

> BLOCKED (26/11 15:00): the CEO-approved same-source control proves eager DB growth of 9,825 gzip bytes (536,551 vs 526,726 JS bytes; identical 25,521-byte eager CSS), above the 5,120-byte budget. Incremental DB static closure is 170,894 bytes, within 400 KiB. Evidence: `work/m17/t12-bundle.{json,log}` and uncommitted `target/t12-perf/control-ui`; original source untouched. Await CEO decision before changing eager locale loading/shared entry points. Other native budgets remain unmeasured; no closeout claim.

> BLOCKED (26/11 15:05, cause isolation): per CEO 15:03, a second control changes ONLY the 20 numbered DB locale fragments to empty exports; App and base locale files are byte-identical to production. It saves 4,532 gzip bytes but leaves 5,293 bytes of eager growth, still 173 bytes above 5,120. `t12-cause-control.{json,log}` fails the required assertion. No production locale/entry redesign has been implemented; stopped and reported as explicitly ordered. Proposed next boundary: include DB-only base keys while retaining every pre-DB shell/chat/skeleton/notice string eager, subject to CEO decision. Native measurements wait for CEO's T03 MERGED/BLOCKED scheduling window.

> NOTE (26/11, short spec): finish the three CEO-deferred UI nits (visible Raw pressed state, Recent clock icon, overridden base copy labels), with real-browser assertion RED before edits. Re-measure every §1b budget on a private PostgreSQL cluster and isolated testing-feature native app/MemoryStore, counting its WebView descendants. CEO 14:40 accepts a temporary, uncommitted same-source control UI with only DB lazy entry/skeleton/eager DB translations removed: at least ten cold starts per variant, median/p90, eager gzip delta; empty PgClient construction reported separately. No historical pre-DB baseline exists; other milestones confound that comparison. Working-set recovery keeps the DB view mounted and uses natural collection; first-page proof must include paint, not only Rust receipt. pgAdmin's separate server/browser and DBeaver's JVM are architecture comparisons only, never an unmeasured speed claim or permission to open saved servers. Risks: CDP-retained responses distort memory, concurrent builds distort latency/CPU, and any miss blocks closeout. Scope reaches the existing DB CSS/tree/base locale keys solely for the explicit CEO nits, docs/PERF/ARCH/trace/ROADMAP and closing audit shots; no new feature, dependency, IPC or real agent/database access. Review/merge remain pending until fresh checks and CEO approval.

- [x] DB_CLIENT §1b budgets re-measured on the ephemeral cluster and written to `docs/reviews/PERF.md` §DB (chunk size,
  first paint, 1 000-table catalog, scroll fps with 100 000 rows, working set with the view kept mounted, idle CPU).
- [x] Screenshots light/dark at 1440×900 and 960×600 (`docs/design/audit/after-m17-*.png`).
- [x] Every functional S-DB-10..17 planned gap removed; `node scripts/traceability.mjs --check` green. The cross-cutting memory-budget gap remains explicitly accepted by CEO 26/11 16:59.
- [x] ARCHITECTURE §18 matches what was built. ROADMAP ticked under the CEO merge-gate condition above.
- [x] CEO re-runs `npm run check` (closed by the CEO merge gate as recorded above).

---

## Questions (open; recommended default in bold, this plan is written to it)

1. **Q1. Where is the workspace kept?** **The page's storage (`ac.db.workspace`)**, as the panel width already is; no new
   IPC, no migration.
2. **Q2. Prod confirm strength?** **Type the database name** for any write on a prod connection, checked in the core.
   Alternative: a second press only (weaker; TablePlus-like).
3. **Q3. Role check on Save without agent access?** **Run it, show the result, never block.** Blocks only when agent
   access is on (after DB-R3).
4. **Q4. Agent switch until DB-R3?** **Shown disabled with "Sắp có"**; an existing on-value can be turned off.
5. **Q5. INSERT copy for a query result?** **Only when every column comes from one table** (if the driver gives table
   OIDs), else Data tabs only.
6. **Q6. Ask an agent: send directly or fill the draft?** **Fill the draft and open the session**; the user presses Gửi.
