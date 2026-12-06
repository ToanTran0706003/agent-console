# Performance budget (18/11/2026)

Four scenarios from the round-5 brief, measured in the real app: app start to first paint, a session list of 500, opening a
5 000-event transcript, and a file tree of 20 000 files (plus a 5 000-entry folder). Two fixes landed with this report
(files ignore flags, long transcripts); two views are over budget and handed to the UI lead.

Machine: AMD Ryzen 5 7640HS (6 cores / 12 threads), 31 GB RAM, Windows 11. Other agent sessions ran during every
measurement, so a single number moves by about ±30 %; the tables give every run.

## Method

- **Core**: ignored probes in `crates/ac-core/tests/perf_budget.rs`, run with
  `cargo test -p ac-core --release --test perf_budget -- --ignored --nocapture --test-threads=1`. The core is opened with
  `NoopRuntime` (see "Incident" below).
- **App**: release build with embedded assets and its own identifier, as in E2E_SETTINGS.md:
  `npm --prefix ui run build`, then
  `TAURI_CONFIG='{"identifier":"com.agentconsole.e2e",…}' cargo build --release -p agent-console --features tauri/custom-protocol`.
  One instance, CDP on 9333, `APPDATA` / `CLAUDE_CONFIG_DIR` / `CODEX_HOME` on fixture folders.
- **Data**: `perf_seed_app_data` fills the E2E data folder with one folder project of 500 chat sessions. One of them,
  `perf-5k`, has 5 000 alternating user and assistant messages of about 230 characters each:
  `PERF_SEED_DIR=%APPDATA%\com.agentconsole.e2e PERF_SEED_FOLDER=<empty folder> cargo test -p ac-core --release --test perf_budget perf_seed_app_data -- --ignored`.
- **Files**: a committed Git repository of 25 000 files: `src/m000…m199/f#.rs` (20 000) and `flat/f0…f4999.txt`
  (5 000), with a `.gitignore` that names one of them.
- **Driver**: `tools/e2e-perf.mjs` (Playwright over CDP, `OUT`, `APP_START`, `FILES_DIR`). Its timings include a few ms
  of CDP round trip.
  - "Start" runs from the process start time to the page's `timeOrigin` plus its first contentful paint.
  - "Sidebar with data" runs until the sidebar shows a seeded session name.
  - Clicks are timed until the expected text or row count is on screen.

## Budgets

These budgets are set here; the specs name none. They follow RAIL.

| Kind | Budget |
|---|---|
| Start to first paint, start to sidebar with data | ≤ 1 000 ms |
| One IPC read | ≤ 100 ms |
| Click to a list rendered | ≤ 100 ms |
| Click to a heavy view rendered (a session, a tree folder, the grid) | ≤ 300 ms |
| Scrolling | median frame ≤ 17 ms (60 Hz) |

### M21 budgets (S-RS-11, 26/11/2026)

Set with the user's "phải nhanh, không chậm rì" (26/11/2026). Measured by the freeze soak (`MODE=freeze` in
`tools/e2e-soak.mjs`, M21-T10a): ten chat sessions streaming and three terminals flooding output. The budgets above hold
under the same load.

| Kind | Budget |
|---|---|
| Terminal key → character on screen | ≤ 50 ms p95 |
| One key in the chat composer (Event Timing duration) | ≤ 16 ms p95 |
| Click Send → own message shown | ≤ 100 ms |
| Agent text → on screen | ≤ 50 ms p95 |
| IPC answer | ≤ 100 ms p95, none over 2 s |
| Not slower than `main` | every M21 number ≤ the worst of the three baseline runs (M21-T10a) |

## Results

Builds:

| Build | What it is |
|---|---|
| A | `rust/e2e-perf` at 10:20 |
| B | A plus main `f17ec3e` and the files fix |
| C | B plus the transcript fix; two runs, "run 5 / run 6" |

A ✗ marks a number over its budget.

**Start**

| Measure | A run 1* | A run 2 | A run 3 | B | C |
|---|---|---|---|---|---|
| Start → navigation | 518 | 464 | 604 | 522 | 505 / 408 |
| Navigation → first paint | 404 | 328 | 328 | 368 | 344 / 320 |
| **Start → first paint** | 922 | 792 | 932 | 890 | 849 / 728 |
| **Start → sidebar with data** | 1 844 ✗ | 807 | 953 | 933 | 2 555 ✗ / 1 597 ✗ † |

† Runs 5 and 6 started with the CPU at 93–94 % from other projects' builds (a `friday-app` release build and a workspace test). First paint stayed under 1 s, but the data showed 0.9–1.7 s after it. An IPC probe on that build (CPU at 73 %) answered `settings_get` in 3 ms, `projects_list` 2 ms, `sessions_list` 8 ms and `app_info` 151 ms, so the data was ready; the time went to WebView startup and script under load. In runs 2–4 the data showed 15–45 ms after first paint.

\* First launch on the seeded folder. The restart recovery moves all 500 sessions from Starting to Sleeping: it saves
each one and emits 500 events. That happens once.

**Session list (500)**. From build B the list also holds the file-tree session, and in C 13 more from the screenshot runs (514).

| Measure | A run 2 | A run 3 | B | C |
|---|---|---|---|---|
| `sessions_list` IPC (ms / KiB) | 10 / 321 | 10 / 321 | 12 / 332 | 10 / 341, 10 / 341 |
| Sidebar as opened: rows / DOM nodes | 10 / 230 | 10 / 230 | 10 / 276 | 10 / 276 |
| "Hiện thêm 490 phiên" → 500 rows (ms) | 87 | 111 | 137 ✗ | 128 ✗ / 97 |
| "Xem song song" → grid of 500 (ms) | 732 ✗ | 630 ✗ | 693 ✗ | 736 ✗ / 767 ✗ |

**Transcript (5 000 events)**

| Measure | A run 2 | A run 3 | B | C |
|---|---|---|---|---|
| `session_open` IPC (ms / KiB) | 53 / 1 638 | 39 / 1 638 | 59 / 1 638 | 59 / 1 638, 39 / 1 638 |
| **Enter → last message visible** | 848 ✗ | 714 ✗ | 873 ✗ | **140 / 141** |
| DOM nodes | 23 736 | 23 736 | 23 788 | 4 589 |
| Scroll, median / max frame (ms) | 17 / 18 | 17 / 18 | 17 / 19 | 17 / 18, 17 / 17 |
| Scroll height (px) | 455 032 | 455 032 | 455 032 | 18 288 |

**File tree (25 000 files)**

| Measure | A run 3 | B | C |
|---|---|---|---|
| `files_list` root (ms) | 57 | 52 | 53 / 77 |
| **`files_list` flat, 5 000 entries (ms)** | 1 119 ✗ | 134 ✗ | 111 ✗ / 141 ✗ |
| `files_find` "f1999" (ms) | 95 | 216 ✗ | 81 / 133 ✗ |
| Tệp tab → root rows (ms) | 98 | 97 | 94 / 109 ✗ |
| **Expand `flat` → 5 000 rows (ms / DOM nodes)** | 1 776 ✗ / 43 904 | 577 ✗ / 43 931 | 736 ✗ / 656 ✗, 44 018 nodes |
| Filter "f1999" → match, incl. 200 ms debounce (ms) | 456 | 503 | 526 / 523 |

**Core, release probes (ms)**

| Measure | Before | After |
|---|---|---|
| `sessions.list` 500 / serialize | 1.4 / 0.5 | unchanged |
| append 5 000 events | 2 115 | unchanged |
| `session_open` 5 000 / serialize (1 637 KiB) | 10.6 / 3.7 | unchanged |
| `transcript_page` newest 200 | 0.6 | unchanged |
| `list_dir` root, committed repo | 35.7 | 31.4 |
| `list_dir` src (200 folders) | 130.8 | 38.2 |
| **`list_dir` flat (5 000 files)** | **1 536.5** | **64.6** |
| `find_files` over 25 000 | 57.5 | 56.3 |

## Fixes

1. **The files' ignore flags ask Git only about pattern matches** (`crates/ac-core/src/files.rs`, `ignored`).
   - Problem: S-SE-8 fed every name of a listing to `git check-ignore --stdin`. With the index, check-ignore scans every
     index entry for each name. A 5 000-name folder in a 25 000-file worktree took 1.5 s in the core and 1.1 s over
     IPC, and that work repeats on every expand.
   - Fix: a first `check-ignore --no-index` against the patterns alone is cheap. Only the names it matches are asked
     again with the index, where a tracked file (or a folder holding one) drops out. The answer is the same set,
     because "ignored with the index" ⊆ "matches a pattern".
   - Result: 1 536 → 65 ms in the core; 1 119 → 111–141 ms over IPC, just over the 100 ms budget with the CPU busy.
     Expanding the folder went from 1 776 to 577–736 ms; the rest is the UI rendering 5 000 rows (see below).
   - Tests: the S-DT-4 / S-SE-8 tests, plus a new one, "a folder holding a tracked file is not ignored". A pattern-only
     mutant fails both guards.
   - The probe now commits its fixture, which is what made the cost visible.
   - Ceiling (`ponytail:` note in the code): a folder of thousands of matching names, such as an expanded
     `node_modules/`, still pays names × index.
2. **Long transcripts render their newest 200 blocks** (`ui/src/features/chat/Transcript.tsx`). Opening a 5 000-event
   session went from 714–873 ms to 140 ms, and from 23 700 to 4 600 DOM nodes.
   - "Hiện {n} tin cũ hơn" / "Show {n} earlier messages" at the top adds 200 more each time.
   - `BlockView` is memoised. Before, every streamed token re-rendered every block and parsed its markdown again: 152
     markdown renders for two tokens in a 150-message chat, now at most 3.
   - The whole transcript still comes over IPC (40–60 ms for 5 000 events). Paging it through `transcript_page`
     (0.6 ms) is the next step if sessions reach ~50 000 events.
   - Tests: `Transcript.long.test.tsx` (S-CH-2). Its three cases were RED, then GREEN.
   - Shots: `docs/design/audit/{before,after}-transcript-long-*`.
   - Known gap (`ponytail:` note): a "Mới" line older than the newest 200 blocks appears only once the reader asks for
     earlier blocks.
3. **The perf probe itself** (`perf_budget.rs`) opened the core with the real runtime.
   - A chat session starts its agent CLI on create, so `perf_session_list_500` started 500 real `claude` processes from
     PATH, about 300 MB each.
   - That ran the machine out of memory at about 09:10 and 10:22 on 18/11, and the 10:24 host restart followed. The
     logs say "The paging file is too small" (08:59) and "memory allocation of 1040384 bytes failed" (10:22).
   - The probes now use `NoopRuntime`. My G2 settings test does the same; it had started one real `claude`.
4. **`app_info` answers from the last CLI probe** (`crates/ac-core/src/health.rs`, `HealthCache`).
   - Problem: every call started `git`, `claude` and `codex --version` and waited for the slowest. That was 151 ms in the
     IPC probe above, and 121 ms median (max 189) over 20 calls on the E2E build: over the 100 ms read budget. The app
     asks for it at start, in Settings and in the new-worktree dialog.
   - Fix: the core keeps the last report per configured CLI paths, and the app probes once while the window loads.
     `health_check` (Settings' re-check, the sidebar's badge) still probes, and its report replaces the kept one. A
     changed CLI path is a new key, so it is probed. The UI's re-check now calls `health_check` before `app_info`.
   - Result, 20 calls each on the E2E build over CDP: `app_info` median 121 → 2.2 ms (max 189 → 3.9). `health_check` is
     unchanged at 119 ms, because it probes by design.
   - Tests: `the_cache_probes_once_per_cli_paths_unless_asked_for_a_fresh_probe` in `health.rs` was RED with the cache
     disabled ("left: 2"). "re-checking the tools asks app_info only after health_check" in `accounts.test.tsx` was RED
     on the old `Promise.all`.

## Over budget, not fixed (REQUEST→UI)

- **Expanding a 5 000-entry folder** renders every row: 577 ms and 43 900 DOM nodes, of which about 440 ms is rendering.
  A folder of up to ~500 entries is inside budget. Suggestion: render the first 500 children and a "Hiện thêm N tệp"
  row, like the sidebar's "Hiện thêm N phiên", or window the tree.
- **"Xem song song" with 500 sessions** builds 500 panes: 630–730 ms and 8 700 nodes. Suggestion: a cap with "show
  more", or open the grid on the "needs attention" / running filter when there are more than ~24 sessions.
- **"Hiện thêm 490 phiên"**: 87–137 ms, at the edge of the 100 ms list budget. Acceptable for a one-off click.

## Soak: ten running sessions for twenty minutes (18/11/2026, afternoon)

Setup:
- The E2E release build above, one instance, with turn-done toasts off unless said.
- Ten chat sessions run `fake-agent`, the test build of an agent CLI, never a real one. It replays
  `fixtures/protocol/claude-partial.jsonl` with 60 text deltas per turn, 30 ms apart (`AC_FAKE_PACE_MS`), and plays the
  turn again for every message (`AC_FAKE_LOOP`).
- Each session gets its next message as soon as its turn ends. One session is open in the UI.
- Every 30 s: working set, private bytes, handles and threads of the app process and of every process under it.
- Driver: `MODE=soak SESSIONS=10 MINUTES=20 OUT=… FAKE=<fake-agent.exe> FOLDER=<empty folder> APP_PID=<pid> node
  tools/e2e-soak.mjs`. Its loop runs inside the page with CDP detached (see "CDP" below); the page keeps its own JS
  heap, DOM and turn samples, read back at the end.

**Result: nothing grows without bound** (fixed build, 5 052 turns, about 250 deltas/s):

| Minute | Turns | App private MB | App handles | App threads | WebView private MB (6 processes) | Renderer private MB | JS heap MB | DOM nodes |
|---|---|---|---|---|---|---|---|---|
| 0 | 0 | 16.1 | 480 | 79 | 379 | 82 | 13.0 | 390 |
| 2 | 510 | 19.5 | 496 | 82 | 486 | 167 | 20.5 | 802 |
| 4 | 1 020 | 20.0 | 496 | 83 | 535 | 169 | 22.6 | 1 192 |
| 8 | 2 041 | 21.8 | 503 | 85 | 370 | 183 | 36.2 | 396 |
| 12 | 3 002 | 21.7 | 503 | 85 | 333 | 149 | 32.8 | 396 |
| 16 | 4 022 | 22.1 | 505 | 86 | 301 | 118 | 14.7 | 396 |
| 20 | 4 923 | 21.9 | 507 | 87 | 317 | 132 | 24.1 | 396 |

- **App process**: private bytes settle at about 22 MB after 8 minutes, handles at 503–507, threads at about 86.
- **Children**: ten agents throughout, plus one `conhost.exe` (7 MB working set) for each, because they are console
  programs. A real CLI gets one too.
- **WebView**: the renderer climbs to about 180 MB, then Chromium's purges bring it back to 118–154 MB. The six
  processes together stay between 287 and 535 MB with no trend. JS heap 13–41 MB, DOM at most 1 192 nodes.
- **Not explained**: from minute 8 the page had 396 nodes, so the open session's view had closed. The driver does not
  navigate. The window was on the desktop, so a click may have done it.

### Fixed: every toast left three handles in the app (`src-tauri/src/notify.rs`)

Soak 1 had turn-done toasts on, as a user would. That is one toast per finished turn of a session not on screen, about
four a second here.
- App handles went from 485 to 4 329 in 330 s (1 371 turns, 2.8 per turn). Private bytes went from 16 to 49 MB, and
  both stayed there with the app idle. The WebView went from 404 to 635 MB.
- With toasts off for 3 minutes, handles were flat (495 → 511). The core alone, in `tests/turn_resources.rs` (100
  turns), went 111 → 111.
- A probe of the toast API found the cause. tauri-plugin-notification, through notify-rust and
  tauri-winrt-notification, puts Activated and Dismissed handlers on every toast. Windows kept 3.03 handles per toast
  with them, 0.03 without.
- Fix: the app shows its toasts through WinRT (`ToastNotificationManager`) without handlers. The plugin, its capability
  and 156 lines of `Cargo.lock` are gone. Nothing used the events: a click on a toast shows as the window taking focus.
- Test: `notify::tests::toasts_leave_no_handles_behind` shows 100 toasts, suppressed and then cleared from the Action
  Center. RED with handlers (188 → 494 handles), GREEN without.

### Fixed: unpaced streaming overflowed the window's thread and stopped IPC (`src-tauri/src/bridge.rs`)

The throughput run below, ten sessions at full speed, broke the app:
- 180 481 events failed in two seconds with "failed to send message to the webview" (the app's log). Among them were
  16 `session-changed` and 15 `transcript-appended`, so states on screen went stale.
- After that, no IPC call answered again, not even `app_info` or `settings_get`, while the app sat idle and its window
  thread waited in `GetMessage`.
- Cause: each event is one message posted to the window's thread, and Windows queues at most 10 000 per thread. IPC
  answers go the same way.
- Fix: the bridge merges text deltas per message and sends them every 30 ms. It sends what is pending before any other
  event, so the item that ends a draft never arrives before its text.
- Tests: two in `bridge.rs`. A pass-through sink sent 2 001 events for 2 000 deltas and one other event (RED); now it
  sends 3, in order (GREEN).

### CDP made the WebView look like it leaked

Soak 2 drove the same ten sessions from Node over CDP and polled `sessions_list` (15 KB) four times a second.
- The WebView's private bytes went from 321 to 760 MB in 18 minutes, in a straight line. Meanwhile the JS heap
  (15–40 MB) and the DOM (1 184 nodes) stayed flat, and the app process settled (23.5 MB, 540 handles, 4 981 turns).
- The cause is Playwright: it enables CDP's Network domain, which keeps every request and its answer.
- Measured on one instance: 3 000 IPC calls with CDP attached added 112 MB to the renderer, and 3 000 more added 60 MB.
  Detaching gave back 106 MB at once. Then 3 000 calls without CDP added 3 MB.
- One 10 000-delta turn in each of ten sessions (about 330 deltas/s) for 6 minutes, CDP detached: renderer 55–62 MB.

That is why the soak runs its loop inside the page.

### Streaming throughput

`MODE=throughput`: no pacing, a 20 000-delta turn, timed from the send until every session waits again. The driver polls
every 20 ms over CDP. The CPU was at 70–80 % from other work.

| Build | One session | Ten sessions |
|---|---|---|
| Before the delta fix | 1 010 ms, about 19 800 deltas/s | the app stopped answering (above) |
| After | 184 ms, about 109 000 deltas/s | 356 ms for 200 000 deltas, about 560 000 deltas/s |

A real agent streams tens of deltas a second per session.

## Database client (DB-R1, 18/11/2026)

Budgets from `docs/design/DB_CLIENT.md` §1b that DB-R1 touches. Measured against the private initdb cluster
(PostgreSQL 18 on loopback, debug build) with
`cargo test -p ac-core --all-features --test pgclient_schema pgclient_tree_1000_tables -- --ignored --nocapture`.

| Measure | Budget | Result |
|---|---|---|
| Connect + schema tree of a database with 1 000 tables (connect, databases, schemas, objects of `public`) | ≤ 1 s | 36 ms |
| DB-R2 first page (1 000 rows × 10 columns, from sending the run to receiving `DbRun` on a warm tab, `pgclient_run::first_page_of_one_thousand_rows_and_ten_columns`) | ≤ 150 ms | 9.44 ms on PostgreSQL 18.4 over loopback |
| App start | unchanged (±5 %) | Not timed in DB-R1. Structural evidence only: `PgClient::new` builds an empty map; no socket, task or pool exists before the first `db_databases` / `db_connection_test`. Fresh native timings are below. |

### M17-T12 re-measurement (26/11/2026; accepted memory gap, full gate pending)

Same-source production UI and the CEO-approved temporary control, prepared on `81d48107`; the final native binary uses integrated main `0bef0c32` (the intervening M15-T03 changes no UI source). Post-Find-fix UI/regression evidence uses integrated main `15fd2b19`; that M15-T04 merge changes handoff behavior, not the DB backend, so the same native binary is reused. Startup/CPU/catalog evidence predates the isolated Find reset, which runs only after the DB view opens; no startup or CPU remeasurement is implied. The control removes only the DB lazy entry/skeleton and eager DB translations, stays in the ignored task worktree, and is never committed. There is no historical pre-DB baseline: concurrent M12–M16/M19 changes would confound it. Per-resource gzip totals include each entry's static JS/CSS imports, excluding dynamic imports and shared eager resources from the incremental DB closure.

| Measure | Budget | Observed |
|---|---|---|
| Eager DB growth | ≤ 5,120 bytes gzip | PASS: **2,898 bytes**, margin **2,222 bytes**; JS 529,624 production vs 526,726 control; both CSS 25,521 |
| Incremental DB static closure, including CSS and Ask chunk | ≤ 409,600 bytes gzip | PASS: **178,114 bytes** |

Raw final manifest/resource results and passing assertions: dossier `work/m17/t12-bundle-final.json` and `t12-bundle-find-fix.log`. The initial assertion failed at 9,825 bytes (`t12-bundle.json/log`), before the fix. The preview-height CSS correction measured 2,900/178,109 bytes (`t12-bundle-with-layout.log`, archived `t12-bundle-before-find-fix.json`); the closed-Find fix produces the final totals above. The native memory budget still fails and is explicitly accepted by CEO 16:59 below; this is not a passing memory claim.

CEO 15:03 requested cause isolation before implementing a fix. A second control changes only the 20 numbered DB locale fragments to empty exports, preserving App and base locale files byte-for-byte. Eager JS/CSS totals 557,540 gzip bytes: 4,532 bytes saved versus production, but **5,293 bytes of DB growth remain**, exceeding 5,120 by 173 bytes. The required assertion failed (`t12-cause-control.json/log`); implementation stopped for the next CEO decision. This does not justify raising or rounding away the budget.

CEO 15:06 then approved including DB-only base keys. The refined control proved the 2,903-byte boundary before production edits. All 277 moved keys and dynamic callers are recorded in `t12-all-locale-uses.json`; shell, skeleton, shared errors/rejections, workspace notices and chat/SQL actions stay eager. Both languages register synchronously in the lazy DbView chunk, without changing `t()` or adding a request. The cold-module assertion failed before this change and passed afterward; parity, placeholders and forbidden-copy checks cover every locale fragment, including the new DB folder. Final focused UI verification: 22 files, 279 tests passed (`t12-db-regression.log`).

#### Native method and timing boundaries

The testing-feature binary has its own compiled identifier `com.agentconsole.m17perf`, own seeded application data, in-memory SecretStore, nonexistent agent executable paths and own WebView profile. No real agent, credential store, saved user connection or PostgreSQL service was used. PostgreSQL 18.4 runs in a fresh owned initdb directory on port 62339, with 1,000 tables of ten integer columns. Only processes descended from the owned app PID are sampled; process command lines are never collected. App, WebView browser, renderer and GPU roles come from that WebView's CDP process inventory before detaching.

Timing uses the production Vite output, with identical measurement-only instrumentation in the production/control preview. Tauri's native invoke property is read-only: an initial attempted wrapper did not hook calls and is excluded from command/memory proof. The final preview wraps the installed API's invoke call site without editing product source. Initial smoke also read FCP before WebView published it; the corrected harness waits for the actual PaintTiming entry. Startup uses twenty fresh processes, ten per variant, ABBA order after two discarded warmups; OS caches and the private WebView disk profile are warm. This is not the first WebView launch after a reboot.

| Measure and start → end | Spec boundary / budget | Observed |
|---|---|---|
| Process spawn → WebView first-contentful-paint presentation | App startup, ±5%; PERF ≤1 s | Production median **652.65 ms**, p90 **699.40 ms**; control median 647.90 ms, p90 694.60 ms; **+0.733%**, PASS |
| Process spawn → `.app` committed plus two animation frames | Additional ready-render check, ±5% | Production median 632.65 ms/p90 669.50 ms; control 623.25/659.30 ms; **+1.508%** |
| Enter → return from empty `PgClient::new` | Separate construction proof, not startup paint | 10,000 samples: median **300 ns**, p90 **300 ns**, max 44,700 ns; runtime/SQLite/MemoryStore set up outside timing; no connection/query |
| Cached DB shortcut → visible DB view plus two animation frames | Cached view first paint ≤300 ms | Five opens: **31.9–32.2 ms**, PASS |
| First `db_databases` invoke → 1,000-table group committed plus two animation frames | Connect + schema tree ≤1 s | Five fresh processes: median **692.3 ms**, p90 **697.5 ms**, PASS; includes the driver's database/schema expansion |
| DB shortcut → that same tree render | Whole first cold open, disclosed separately (CEO 15:48) | Median **1,022.8 ms**, p90 **1,030.9 ms**: **first cold open above 1 s**, known gap |
| `db_run` invoke, before sending SQL → first 1,000×10 result committed plus two animation frames | Server answer → first-page paint ≤150 ms | Three detached runs: median **62.5 ms**, max **67.0 ms**, PASS as a conservative upper bound starting before the server answer; IPC answer → render was 22.7–28.1 ms |
| Run button action → first-page render | Additional input/driver timing, not the server-answer boundary | Detached run 3: **65.1 ms**; earlier CDP-driven samples **114.2 ms** and **159.7 ms**, including actionability/pre-invoke time; both raw logs retained |
| Animation-frame timestamps while scrolling 100,000×10 loaded rows | 60 fps, no frame >50 ms | Three detached runs, 239 frame intervals each: median **16.7 ms** (~60 Hz), highest frame **33.4 ms**, 20–23 DOM rows, PASS |
| Settled empty query → 100,000×10 loaded result, app + all WebView descendants | Working-set growth ≤80 MiB | **FAIL:** 99.105 / 99.223 / 98.387 MiB; median **99.105**, max **99.223 MiB** |
| Close query, DB view still visible/mounted → natural working-set recovery | Within baseline +15 MiB by 60 s | Run 3 still **+31.316 MiB at 60.899 s**; runs 1/2 last sampled +46.867/+43.895 MiB at 55.284/55.432 s (their first harness ended early; no 60-second claim for those runs) |
| Three connected own fixtures, idle start → ≥300 seconds later | Average machine CPU <0.1% | Observer-disabled DB/control/DB/control: DB **0.066374% / 0.061271%**, mean **0.063822%**, both PASS; ≥306 s each. Earlier post-query diagnostic **0.212292% FAIL** is retained with method limitations below |

Whole cold-open breakdown, five runs (median / p90, milliseconds): resource load **14.3 / 14.9**, last resource response → DB module evaluation **17.5 / 31.5**, DB module evaluation → first connect invoke **298.1 / 300.8**, total before that invoke **330.5 / 333.5**, connect → tree render **692.3 / 697.5**. Component medians are not additive. The delay is mostly after module evaluation; a later candidate is recorded in `docs/ideas/IDEAS.md`, as directed by CEO 15:48. No lazy-reveal redesign or budget increase is made here.

#### Memory diagnostic: failed, not a passing reinterpretation

The initial CDP-attached run grew **120.223 MiB**, above 80 MiB (`t12-native-grid-final-r2.log`). Sending Network.disable on a new CDP session may leave Playwright's primary session retaining responses, so that result is suspect and remains recorded. CEO 15:53 required three repeats with CDP/DevTools fully disconnected during the in-page load/scroll/recovery loop, plus a 100-row×10-column control. Tiny local preview milestone messages contain counts/timings only; the host samples the owned process tree. No forced GC, working-set trim or DB-view unload is used for budget measurements.

The detached median remains **99.105 MiB**. The tiny control grows **16.570 MiB**, returning to +14.879 MiB after 33.421 s. The control is diagnostic context; it is **not subtracted** to pass the 80 MiB budget. Raw process samples, sampled peaks, renderer roles and recovery are in `t12-native-detached{1,2,3,control}.json` and `t12-memory-summary.json`. The dominant growth is in the renderer; run 1 example (MiB, sampled per-process peaks need not occur simultaneously):

| Process | Start working set | Loaded | Sampled peak through recovery | After query close, 55.284 s |
|---|---|---|---|---|
| App | 54.66 | 56.42 | 56.64 | 56.52 |
| WebView browser | 113.28 | 115.01 | 116.63 | 116.50 |
| Renderer | 127.29 | 216.20 | 248.13 | 160.45 |
| GPU | 76.14 | 78.65 | 80.34 | 77.61 |

The third run's five-minute idle also fails: 0.212292% machine CPU over 305.446 s. Per-process CPU deltas: app 1.375 s, WebView browser 2.359375 s, renderer 2.125 s, GPU 1.8125 s, network service 0.109375 s, remaining descendants 0 s. The in-page measurement function has returned, with no measurement timer or CDP attachment during this interval; however, source review found the measurement-only paint MutationObserver still active. Its overhead has not been quantified, so this remains a raw failed diagnostic, not proof of product CPU attribution. CEO 16:13 approved a DB/control/DB/control comparison on the same binary/profile. Its first incomplete 122-second interval was stopped before a result was recorded; all four complete runs below disable that observer identically before idle. They use fresh processes and three connected fixtures without an earlier 100k query, so both observer state and prior result workload differ from the raw failed sample; neither is silently attributed as the sole cause.

The four comparison runs (`t12-idle-abba.{json,log}`, `t12-idle-abba-summary.json`) completed at 16:40. No DB view or DB command occurs in either control; no SQL runs in any sample. CDP is disconnected throughout each five-minute interval. PID/birth sets and per-process CPU sums were checked after completion, with no hidden process churn.

| Run | Seconds | Machine CPU | App CPU s | Browser CPU s | Renderer CPU s | GPU CPU s | Network CPU s | Other CPU s |
|---|---|---|---|---|---|---|---|---|
| DB 1 | 306.031 | 0.066374% | 1.234375 | 0.406250 | 0.328125 | 0.375000 | 0.062500 | 0.031250 |
| No DB 1 | 305.891 | 0.100884% | 1.625000 | 0.953125 | 0.734375 | 0.343750 | 0.015625 | 0.031250 |
| DB 2 | 306.020 | 0.061271% | 1.218750 | 0.218750 | 0.359375 | 0.375000 | 0.062500 | 0.015625 |
| No DB 2 | 305.868 | 0.074498% | 1.265625 | 0.687500 | 0.328125 | 0.421875 | 0 | 0.031250 |

DB mean **0.063822%**, control mean **0.087691%**; the two controls differ by **0.026386 percentage points**, while DB minus control is **−0.023868 percentage points**. There is no DB excess beyond the measured control noise, and both DB runs pass 0.1%. One no-DB control slightly exceeds that threshold: record this as intermittent shell/WebView baseline headroom, with a later candidate in IDEAS per CEO 16:13. No product CPU/timer change is justified by these measurements.

#### Heap retention diagnostic, not working-set proof

CEO 16:01 required read-only heap retention analysis before a product fix. CEO 16:35 refined the disk guard: diagnostics without a dependency/new target/full native rebuild may run at 12–15 GiB, with only one raw heap on disk at once, summarized and deleted before the next. The diagnostic completed at 16:43, outside the timing window and concurrently with the permitted CEO local build. Before each snapshot the disk guard passed; available disk went from 14.352 to 13.878 GiB across the job. Each snapshot's summary, root paths, byte size and SHA-256 are preserved; each exact owned raw file was then removed. The native app, preview and temporary PostgreSQL cluster were stopped afterward (13.960 GiB free). No user service/profile/secret was used.

| Heap metric | Before query | 100,000×10 loaded | After close/recovery |
|---|---|---|---|
| JavaScript used | 10.5265 MiB | 20.0138 MiB | 10.5895 MiB |
| JavaScript committed | 11.6328 MiB | 20.8828 MiB | 11.6328 MiB |
| Embedder heap used | 2.8255 MiB | 4.8552 MiB | 2.4845 MiB |
| Unique row-data graph | 0 | 8.45942 MiB | **0** |
| RowStore nodes | 0 | 101 | **0** |
| DOM nodes (`Memory.getDOMCounters`) | 927 | 1113 | 943 |
| React fiber nodes / shallow bytes | 938 / 97,552 B | 1616 / 168,064 B | 814 / 84,656 B |
| Map/Set objects / own + backing-table shallow bytes | 170 / 32,520 B | 176 / 33,000 B | 172 / 32,376 B |

Loaded row ownership is the current React props/hooks/context and `run.results`, as expected. The unique graph contains 100,100 page/row arrays, 100,100 backing arrays and 100,009 cell strings. Strings account for **1.96983 MiB**; stores/arrays together account for **6.48959 MiB**. Shared values are counted once. The analyzer's assertion-red/green self-check covers shared values and tracing the newest page-chain head rather than the oldest page. These are shallow byte sums over the row-data graph, not dominator retained sizes or physical working set. No Find/filter/preview is activated by this workload; no additional independent row-data copy is found. Catalog/cache maps are already present at baseline, and their shallow table totals remain nearly unchanged; this does not claim a separate retained-size measurement for every cache entry.

After close, **zero RowStore nodes and zero row-data strings/arrays remain**; JavaScript used is only **0.06297 MiB** above baseline. The earlier suspicion that the measurement loop's DOM variable retained result pages is not supported by this snapshot. Heap snapshots may trigger collection: these results prove live ownership/release in this diagnostic, **not natural working-set recovery**. The failed CDP-free 99.105 MiB median / +31.316 MiB at 60.899 s remains unchanged. The much smaller live heap points toward transient allocation, collection policy or renderer reservation, but does not yet prove an engine root cause. Per CEO 16:01(4), no product memory patch is justified yet; results and a proposal for allocation sampling were reported for a CEO decision. Evidence: `t12-native-retention.{json,log}`, `t12-heap-{before,loaded,recovery}.heapsnapshot.summary.json` and matching analysis logs. At that point no product patch had been approved; the later allocation diagnostic and CEO 16:59 ruling below supersede that decision state. Full review/merge gates remain pending; M17-T12 is not complete.

#### Allocation diagnostic and CEO memory ruling (26/11 16:59)

Read-only V8 allocation sampling covers the explicit query, all pages and the three-second settle: 100,000×10 versus 100×10, with CDP attached for this diagnostic only. Sample interval is 16 KiB, including objects subsequently collected by minor/major GC; no collection is requested. These are estimated cumulative allocations, **not live heap, process growth or expected working-set savings**. Frame self sizes exclude children and are summed once, with their sum checked against the original profile. See the [DevTools HeapProfiler protocol](https://raw.githubusercontent.com/ChromeDevTools/devtools-protocol/master/pdl/js_protocol.pdl). Source contexts identify the compiled frames below; all byte values use MiB.

| Sampled allocation owner | 100,000×10 | Tiny control |
|---|---:|---:|
| All sampled allocations | 68.55554 | 1.94340 |
| Cell JSX mapping (`DbView` line 19, column 5294) | 14.18783 | 0.06257 |
| Unattributed `(V8 API)` | 8.77607 | Not sampled |
| Tooltip (`U`, index line 126, column 47870) | 3.34804 | 0.06256 |
| React DOM prop updates (`cp`, index line 9, column 7985) | 3.19249 | 0.01563 |
| React fiber creation (`Li`, index line 8, column 30001) | 2.24132 | 0.03134 |

An unsampled frame is **not proof of zero allocation**. The V8 API bucket does not separately identify IPC payload strings or JSON parsing; no exact split is claimed. Page/store/array live ownership was measured separately above (6.48959 MiB, fully released); its cumulative allocation is not separately attributable in this sample. Native layout/paint allocation is outside the JavaScript sampler and remains unmeasured. Evidence: `t12-allocation-{100k,tiny}.profile.json`, matching summaries and `t12-allocation-comparison.json`.

The evidence-supported minimal fix is the closed Find reset: `useGridFind` used a fresh empty array after every page even while Find was closed, causing an extra whole-grid commit. The real `ResultsGrid` Profiler test failed with **2 commits instead of 1** before the one-line reference-preserving reset (`t12-find-allocation-red.log`). CEO 16:59 approved that fix. Its expected saving is one redundant grid commit per page; a byte saving is not assumed. Targeted regression and three natural repeats plus the tiny control are still pending the CEO gate and the ≥12 GiB guard. No interning, compression, forced GC or working-set trim is introduced.

CEO 16:59 ruled that **working set remains the 80 MiB growth / +15 MiB recovery metric**. Private bytes accompany it for every run; they do not replace it. Even though run 3 private recovery is only +6.758 MiB, loaded private growth is still 93–97 MiB. If the fresh post-fix median/recovery still fails, closeout must explicitly retain an accepted memory-budget gap in TRACEABILITY, the raw failures and a single follow-up in IDEAS. No passing memory claim or task tick follows from this diagnostic alone.

#### Original CDP-free process working set and private bytes

MiB; each cell is start / loaded / final recovery. These are the original runs, not a post-fix result. All process kinds, including helpers and services, are included; per-role sums are asserted against each total. Run 1/2 recovery ends at 55.284/55.432 seconds, run 3 at 60.899 seconds, tiny control at 33.421 seconds. Sampled peaks and process IDs/birth times remain in the raw artifacts.

| Run | Process | Working set | Private bytes |
|---|---|---:|---:|
| 1 | app | 54.656 / 56.418 / 56.520 | 17.297 / 17.602 / 17.270 |
| 1 | conhost.exe | 8.383 / 8.383 / 8.363 | 1.406 / 1.406 / 1.367 |
| 1 | browser | 113.277 / 115.012 / 116.500 | 32.504 / 34.395 / 32.570 |
| 1 | msedgewebview2.exe | 10.039 / 10.039 / 12.887 | 2.621 / 2.621 / 3.172 |
| 1 | GPU | 76.137 / 78.652 / 77.605 | 120.852 / 129.223 / 171.828 |
| 1 | network.mojom.NetworkService | 39.062 / 43.188 / 43.336 | 12.898 / 13.191 / 12.832 |
| 1 | storage.mojom.StorageService | 20.141 / 20.203 / 20.188 | 7.484 / 7.492 / 7.398 |
| 1 | renderer | 127.289 / 216.195 / 160.453 | 75.945 / 162.145 / 102.191 |
| 1 | **Total** | 448.984 / 548.090 / 495.852 | 271.008 / 368.074 / 348.629 |
| 2 | app | 52.328 / 53.992 / 53.773 | 17.094 / 16.984 / 16.402 |
| 2 | conhost.exe | 8.371 / 8.371 / 8.352 | 1.406 / 1.406 / 1.371 |
| 2 | browser | 116.180 / 117.156 / 119.680 | 34.688 / 34.590 / 33.062 |
| 2 | msedgewebview2.exe | 10.043 / 10.043 / 12.891 | 2.629 / 2.629 / 3.176 |
| 2 | GPU | 76.113 / 79.441 / 75.922 | 120.496 / 131.090 / 119.695 |
| 2 | network.mojom.NetworkService | 39.066 / 43.207 / 43.348 | 12.906 / 13.180 / 12.855 |
| 2 | storage.mojom.StorageService | 20.137 / 20.195 / 20.180 | 7.492 / 7.496 / 7.398 |
| 2 | renderer | 128.688 / 217.742 / 160.676 | 76.688 / 161.059 / 103.035 |
| 2 | **Total** | 450.926 / 550.148 / 494.820 | 273.398 / 368.434 / 296.996 |
| 3 | app | 54.309 / 55.582 / 55.832 | 17.457 / 16.516 / 16.590 |
| 3 | conhost.exe | 8.383 / 8.383 / 8.367 | 1.402 / 1.402 / 1.367 |
| 3 | browser | 115.953 / 117.953 / 120.406 | 33.996 / 34.855 / 33.094 |
| 3 | msedgewebview2.exe | 10.051 / 10.051 / 12.898 | 2.648 / 2.648 / 3.199 |
| 3 | GPU | 76.223 / 77.246 / 76.570 | 120.734 / 125.805 / 115.371 |
| 3 | network.mojom.NetworkService | 39.055 / 43.172 / 43.523 | 12.855 / 13.148 / 13.070 |
| 3 | storage.mojom.StorageService | 20.133 / 20.203 / 20.180 | 7.488 / 7.500 / 7.398 |
| 3 | renderer | 127.754 / 217.656 / 145.398 | 75.375 / 163.359 / 88.625 |
| 3 | **Total** | 451.859 / 550.246 / 483.176 | 271.957 / 365.234 / 278.715 |
| control | app | 54.457 / 55.711 / 55.543 | 16.852 / 17.766 / 16.723 |
| control | conhost.exe | 8.375 / 8.375 / 8.355 | 1.402 / 1.402 / 1.367 |
| control | browser | 113.691 / 114.461 / 115.484 | 34.152 / 34.129 / 34.242 |
| control | msedgewebview2.exe | 10.055 / 10.055 / 18.574 | 2.652 / 2.652 / 3.516 |
| control | GPU | 74.672 / 77.375 / 77.016 | 118.484 / 125.500 / 118.191 |
| control | network.mojom.NetworkService | 39.129 / 43.098 / 43.234 | 12.949 / 13.117 / 13.129 |
| control | storage.mojom.StorageService | 20.168 / 20.230 / 20.234 | 7.473 / 7.480 / 7.484 |
| control | renderer | 130.879 / 138.691 / 127.863 | 79.137 / 85.719 / 74.047 |
| control | **Total** | 451.426 / 467.996 / 466.305 | 273.102 / 287.766 / 268.699 |

Run 1 has a GPU private-byte rise during recovery (+50.977 MiB), so its larger total is reported rather than hidden by a renderer-only total. Run 3 total private growth is +93.277 MiB loaded and +6.758 MiB recovered, while working set is +98.387/+31.316 MiB. The tiny control is context and is not subtracted from the budget result. Evidence: `t12-native-detached{1,2,3,control}.json`, `t12-memory-summary.json` (all-process sums verified).

#### Post-fix natural repeats (26/11 17:08–17:14)

Same isolated native binary/profile and query shape, production UI rebuilt with the closed-Find no-op; CDP disconnected throughout loading, scroll and recovery. Three fresh processes plus a tiny control. No collection, trim or DB-view unload is requested. The previous failures remain above. All four harness runs exit 0 because measurements are collected without aborting on the already-known memory miss; exit 0 does not mean the memory budget passed.

| Run | WS loaded growth MiB | WS recovery growth MiB | Final recovery s | Private loaded growth MiB | Private recovery growth MiB |
|---|---:|---:|---:|---:|---:|
| 1 | 96.492 | 29.535 | 61.348 | 92.629 | 6.953 |
| 2 | 94.699 | 26.719 | 61.208 | 90.566 | 5.359 |
| 3 | 94.668 | 30.309 | 61.098 | 86.883 | 4.543 |
| control | 9.992 | 14.352 | 27.825 | 8.504 | -3.703 |

**Accepted memory-budget gap, CEO 16:59:** post-fix working-set growth median **94.699 MiB**, max **96.492 MiB**, exceeds 80 MiB; every final recovery is still **+26.719 to +30.309 MiB** after 61.098–61.348 s. No sample within 60 s reaches +15 MiB, and the final samples after 60 s are disclosed rather than presented as an exact 60-second measurement. Tiny-control growth is **9.992 MiB**, not subtracted. Private growth also remains above 80 MiB (86.883–92.629 loaded), despite recovering to +4.543–6.953 MiB. Working set remains the budget metric. The Find fix proves one fewer commit per append; the difference from the earlier cohort is descriptive, not an isolated causal byte-saving estimate. TRACEABILITY retains this accepted gap, with a single IDEAS follow-up for per-cell elements, a shared tooltip and transient IPC strings.

Other freshly observed bounds: first-page invoke-to-paint 71.4 / 85.2 / 74.4 ms (all below 150); scroll max 17.0 / 17.2 / 19.3 ms (all below 50). CPU was not remeasured here; the completed observer-disabled ABBA evidence remains above. Native apps, owned preview and temporary PG were stopped at window end. Disk stayed 14.323→14.295 GiB during the four runs, above the 12 GiB diagnostic guard; the quiet window was announced on BOARD and no other M17 heavy job ran.

MiB per process, each cell start / loaded / final recovery; all-process sums are asserted.

| Run | Process | Working set | Private bytes |
|---|---|---:|---:|
| 1 | app | 54.344 / 55.980 / 55.746 | 16.715 / 17.203 / 16.246 |
| 1 | conhost.exe | 8.391 / 8.391 / 8.371 | 1.402 / 1.402 / 1.367 |
| 1 | browser | 115.137 / 115.984 / 116.809 | 34.543 / 34.531 / 32.715 |
| 1 | msedgewebview2.exe | 10.051 / 10.051 / 12.887 | 2.645 / 2.645 / 3.184 |
| 1 | GPU | 74.617 / 77.965 / 76.906 | 118.602 / 126.367 / 115.227 |
| 1 | network.mojom.NetworkService | 39.469 / 43.496 / 43.527 | 13.211 / 13.422 / 12.965 |
| 1 | storage.mojom.StorageService | 20.160 / 20.223 / 20.211 | 7.512 / 7.516 / 7.426 |
| 1 | renderer | 129.156 / 215.727 / 146.402 | 75.730 / 159.902 / 88.184 |
| 1 | **Total** | 451.324 / 547.816 / 480.859 | 270.359 / 362.988 / 277.312 |
| 2 | app | 54.203 / 56.230 / 55.797 | 16.383 / 17.270 / 16.469 |
| 2 | conhost.exe | 8.391 / 8.391 / 8.371 | 1.379 / 1.379 / 1.344 |
| 2 | browser | 114.887 / 115.930 / 116.922 | 33.633 / 34.504 / 32.691 |
| 2 | msedgewebview2.exe | 10.055 / 10.055 / 12.879 | 2.645 / 2.645 / 3.191 |
| 2 | GPU | 76.090 / 77.625 / 76.680 | 120.418 / 126.234 / 115.453 |
| 2 | network.mojom.NetworkService | 39.496 / 43.203 / 43.531 | 13.188 / 13.109 / 12.949 |
| 2 | storage.mojom.StorageService | 20.145 / 20.211 / 20.188 | 7.500 / 7.508 / 7.402 |
| 2 | renderer | 131.180 / 217.500 / 146.797 | 77.793 / 160.855 / 88.797 |
| 2 | **Total** | 454.445 / 549.145 / 481.164 | 272.938 / 363.504 / 278.297 |
| 3 | app | 54.352 / 55.973 / 55.855 | 16.504 / 16.816 / 16.457 |
| 3 | conhost.exe | 8.387 / 8.387 / 8.371 | 1.406 / 1.406 / 1.371 |
| 3 | browser | 114.949 / 115.633 / 117.004 | 34.707 / 34.551 / 32.867 |
| 3 | msedgewebview2.exe | 10.047 / 10.047 / 12.871 | 2.637 / 2.637 / 3.168 |
| 3 | GPU | 76.477 / 77.246 / 76.371 | 124.016 / 126.078 / 115.199 |
| 3 | network.mojom.NetworkService | 39.531 / 43.238 / 43.621 | 13.289 / 13.211 / 13.074 |
| 3 | storage.mojom.StorageService | 20.176 / 20.234 / 20.211 | 7.504 / 7.508 / 7.406 |
| 3 | renderer | 132.121 / 219.949 / 152.043 | 77.016 / 161.754 / 92.078 |
| 3 | **Total** | 456.039 / 550.707 / 486.348 | 277.078 / 363.961 / 281.621 |
| control | app | 52.387 / 53.633 / 53.465 | 16.711 / 17.379 / 16.551 |
| control | conhost.exe | 8.387 / 8.387 / 8.367 | 1.410 / 1.410 / 1.371 |
| control | browser | 114.793 / 115.379 / 116.414 | 34.324 / 34.254 / 34.332 |
| control | msedgewebview2.exe | 10.055 / 10.055 / 18.574 | 2.645 / 2.645 / 3.508 |
| control | GPU | 76.156 / 76.066 / 76.578 | 120.449 / 124.438 / 119.027 |
| control | network.mojom.NetworkService | 39.574 / 43.730 / 43.652 | 13.332 / 13.738 / 13.547 |
| control | storage.mojom.StorageService | 20.168 / 20.227 / 20.230 | 7.469 / 7.473 / 7.477 |
| control | renderer | 130.461 / 134.496 / 129.051 | 76.707 / 80.215 / 73.531 |
| control | **Total** | 451.980 / 461.973 / 466.332 | 273.047 / 281.551 / 269.344 |

Evidence: `t12-native-detachedfix{1,2,3,control}.json`, `t12-detached-fix{1,2,3,control}.log`, `t12-memory-fix-summary.json`, `t12-find-fix-disk.log`; regression **6 files / 73 tests passed** (`t12-find-grid-green.log`). Final production bundle: eager DB growth **2,898 gzip bytes** (2,222-byte margin), DB closure **178,114 bytes**, both pass; `t12-bundle-find-fix.log`. Final typecheck/Vite build passes (`t12-production-build-find-fix.log`). Full gate and CEO review/approval/merge remain pending.

## M21 freeze soak

`tools/e2e-soak.mjs` adds `MODE=freeze`. It measures the isolated release app (`com.agentconsole.e2e`, CDP9333), with
only the repository's fake-agent executable. `logs_dir` must identify that E2E profile before settings are changed.
The app uses fixture login folders; no real Claude/Codex, account, SSH or WSL is involved. Node22+ supplies the raw
WebSocket driver; freeze mode needs no browser automation dependency.

The default load is `CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`: ten replaying chat sessions, three cmd terminals running
`for /L %i in (1,0,2) do @echo freeze-load-%i`, plus a quiet terminal for echo probes. Terminal GPU rendering is off.
The five recorded text deltas come from `claude-partial.jsonl`; the recorded Write/result pair comes from
`claude-stream-json-permission.jsonl`, repeated20 with distinct tool ids. The pair is inserted before the final text,
so a delta can reach a frame before the recorded final response replaces its draft. There are no replay sleeps.
`AC_FAKE_STAMP=1` prefixes every text delta at its native stdout write with `m21t<wall-clock-ms>x<sequence>` and keeps
its original text. The flag is opt-in; other fake runs retain their original output.

The loop runs in-page, including independent `settings_get` and `sessions_list` probes every250ms, even while earlier
probes are outstanding; slow answers and every answer over2s are recorded. Idle chat sessions start their next turn there,
without Node/CDP driving the load. rAF measures streaming frame intervals; a MutationObserver records each distinct
stamped delta when its text is in the connected transcript DOM. This is stdout-to-DOM latency, not the older
stdout-to-next-rAF measurement.

Per the CEO's26/11 22:36 ruling, trusted keys use three short raw-CDP windows at0,1/3 and2/3 of a ten-minute run. No Network,
Runtime or Log domain is enabled. Runtime.evaluate reads/installs page logic; Input.dispatchKeyEvent supplies trusted
keys with their occurrence timestamps, so waiting on CDP cannot hide input delay. The connection is completely closed
between windows. Each ten-minute window schedules100 composer keys at20keys/s independently of their CDP answers, measures
ten idle-confirmed Send clicks, ten quiet-terminal keys500ms apart, and session switches through the palette.
Each terminal marker is one distinct character: timing starts on its trusted keydown and ends when that character's
count increases in xterm's rows. This excludes existing prompt text and measures one key rather than the ordering of
several async PTY writes. Send timing
starts at the in-page click and ends at the matching own transcript row. Switch timing starts at palette acceptance
and ends on the next frame with the target title and content; palette search/preparation is excluded, as in e2e-perf.

For runs shorter than ten minutes, the CEO's27/11 00:49 ruling moves the windows to0,1/4 and1/2 of the run and uses
30 composer keys per window (90 total). Every other metric still has30 or more samples. Windows run sequentially,
never overlap, and must all end by95% of the run (171s for CHECK3); otherwise CHECK fails as an invalid measurement.

Composer uses PerformanceObserver `type: event`, keydown/input, durationThreshold16ms and8ms duration granularity.
Report keys typed, entries seen, distinct keys at threshold, and their fraction. Multiple entries for one key use its
largest duration; full-key percentiles rank the whole key population, with censored bounds for the unobserved prefix.
Only keydown entries whose start matches a recorded typed key contribute to its duration. Unrelated palette chords
remain in the raw entries-seen count and are reported separately as excluded entries.
Below5% observed keys, p95 is written `< 16 ms (censored, k of n keys >= 16 ms)`. Missing entries are never filled with
zero. Max is the largest observed duration, or not measured when there is no entry. Passing requires under5% at
threshold and no more than the worst baseline fraction. See the [Event Timing specification](https://www.w3.org/TR/event-timing/).

Every other metric reports n/median/p95/p99/max and requires at least30samples. Selected budget/regression statistics
are: both IPC p95<=100ms and none>2s, terminal p95<=50ms, Send max<=100ms, stamped text p95<=50ms, streaming frame
median<=17ms, switch max<=300ms. `CHECK=1 BASELINE=<json>` exits1 for a budget failure or regression above the worst of
three complete10min baseline runs, and for missing samples, failed probes/emits or invalid baselines. BASELINE is a
JSON object `{ "runs": [<run1>, <run2>, <run3>] }` with the same chat/terminal/tool/pace settings; preserve the raw run
objects. A baseline budget overrun is evidence for the owning M21 fix, not a reason to relax the budget.

Successful `session_open`, `session_transcript_page` and `session_send` calls are timed in-page for their per-command
p99; the first two get at least30 explicit calls during the windows. `session_reconnect` is not measured: the core
requires a remote disconnected session, outside this local fake scope. Permission/question are not measured because
the repeated load has no interactive request. For unmeasured commands T06a keeps its starting value unless the
core's own longer wait requires an increase under ruling8. Failed emits
are counted from new bytes in the E2E logs (`agent-console.log.<date>`) including rotated files, expected0.

The driver removes its observers/listeners/timers, sleeps only its own fake sessions, kills only its own PTYs and
deletes only the folder-mode records it created. App process cleanup separately verifies PID birth and executable.
Process command lines are never collected; legacy resource samples keep aggregate WebView figures and explicitly
leave renderer subdivision unmeasured.

### Baseline on pre-M21 main (27/11/2026, UTC+7)

The release app comes from904e7b02; its app/core/UI source is identical to main52d99a64. Only the opt-in stamped
fake agent differs. Node26.3.0 drives it. Each run starts a fresh native process on the same573-record fake profile
(including the500 seeded sessions and5,000-event transcript), then returns to573 records after cleanup.
The CEO reserved this capture window from other lane builds/tests. Resource snapshots during the three runs found
no cargo/rustc process or active check gate; other agent sessions stayed open. This is not a claim that Windows was idle.

| Metric (n / median / p95 / max, ms) | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| settings_get | 1054 / 520.8 / 2497.0 / 4816.8 | 1047 / 561.6 / 2626.6 / 4065.1 | 1045 / 536.1 / 2619.2 / 4525.2 |
| sessions_list | 1054 / 520.1 / 2500.9 / 4816.7 | 1047 / 574.5 / 2638.0 / 4064.9 | 1045 / 537.0 / 2619.0 / 4524.8 |
| terminal | 30 / 26.7 / 50.6 / 58.2 | 30 / 33.3 / 54.7 / 59.1 | 30 / 32.1 / 50.2 / 60.2 |
| send | 30 / 34.5 / 51.4 / 94.0 | 30 / 37.7 / 52.8 / 53.0 | 30 / 35.4 / 46.1 / 92.6 |
| agent | 1270 / 139.0 / 484.0 / 1851.0 | 1260 / 156.5 / 623.0 / 1381.0 | 1220 / 149.5 / 392.0 / 1424.0 |
| frames | 3623 / 106.4 / 121.2 / 148.0 | 3693 / 106.5 / 122.7 / 132.9 | 3653 / 106.8 / 122.7 / 167.8 |
| switch | 36 / 149.0 / 176.6 / 187.5 | 36 / 148.7 / 198.1 / 199.9 | 36 / 152.5 / 171.0 / 172.1 |

| Composer Event Timing | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| Keys typed | 300.0 | 300.0 | 300.0 |
| Entries seen | 600.0 | 601.0 | 600.0 |
| Unrelated keydown excluded | 0.0 | 1.0 | 0.0 |
| Keys >=16ms | 300.0 | 300.0 | 300.0 |
| Fraction | 1.0 | 1.0 | 1.0 |
| Median ms | 40.0 | 40.0 | 40.0 |
| p95 ms | 48.0 | 56.0 | 48.0 |
| Max ms | 64.0 | 56.0 | 64.0 |

| Command | Run 1 n / p99 ms | Run 2 n / p99 ms | Run 3 n / p99 ms | Worst p99 × 3 ms |
|---|---:|---:|---:|---:|
| session_open | 30 / 76.5 | 30 / 84.8 | 30 / 75.8 | 254.4 |
| session_transcript_page | 30 / 32.8 | 30 / 141.5 | 30 / 32.1 | 424.5 |
| session_reconnect | not measured | not measured | not measured | starting value / core wait (ruling8) |
| session_send | 2592 / 3245.4 | 2539 / 3329.7 | 2539 / 3294.2 | 9989.1 |
| session_permission | not measured | not measured | not measured | starting value / core wait (ruling8) |
| session_answer_question | not measured | not measured | not measured | starting value / core wait (ruling8) |

| Run | elapsed s | load-loop Sends | IPC answers >2s | failed emits | CDP windows s |
|---|---:|---:|---:|---:|---|
| 1 | 601.4 | 2592 | 285 | 0 | 32.2, 67.2, 91.2 |
| 2 | 601.5 | 2539 | 374 | 0 | 30.6, 69.6, 77.5 |
| 3 | 602.3 | 2539 | 336 | 0 | 31.4, 75.2, 85.7 |

Load-loop Sends count calls made by the automatic fake load, not completed agent turns. The raw `turns` counter
counts idle candidates observed before the active-send guard, so it is not a throughput measurement.

All three runs exceed both IPC p95 budgets and the2s tail rule, terminal p95, agent-text p95, streaming-frame median,
and composer threshold coverage. All300 typed keys in each run are at/above16ms; composer therefore fails the
under5% rule. Send max and switch max pass in every run. These are pre-existing main failures for later M21 tasks,
not passing speed evidence for S-RS-11. The speed requirement remains open through T10b.

The three original raw files remain byte-identical. Per CEO00:45, all statistics were recomputed with the fixed
post-processing. Run2 has one palette keydown30,126ms after its last typed key: excluded from key durations while
still counted in601 entries seen. All selected median/p95/max/fraction results remain identical after correction.
Raw SHA-256 (dossier work/m21u/raw-analysis-proof.json also records the analysis-source hash):

- baseline-1.json: `72826257bdb370446cf6fd34c43640f3ad212b76ac76cba8db9e01f848f1fee5`
- baseline-2.json: `63fa68aad4f2b0fffdd46079fba9f1470f97b96a1b8f38c69961eb8df7cb1775`
- baseline-3.json: `f2216734e110959d3bbb7b21c94755fc0a8ac69a32fcb004222388f884ff2f7e`

Earlier smoke, multi-key echo, stale palette-selection and two build-contention runs are retained as diagnostics
and excluded. One quiet trial is also excluded in full: Windows Kernel-General event1 recorded a2,104.8421ms clock
advance at00:06:17.990, coinciding with ten negative native/browser clock samples. No sample was clamped or replaced.

### Three-minute CHECK on unchanged main

The corrected short-run capture completed in181.0s, with90 typed keys /180 entries /0 ignored entries,
30 terminal and Send samples,36 switches, and30 explicit open/page calls. The windows were0.052–31.218s,
45.011–97.044s and97.050–153.579s: no overlap and the last ends before171s. Cleanup returns573 records; failed emits0.

| Metric | n | median ms | p95 ms | max ms |
|---|---:|---:|---:|---:|
| settings_get | 426 | 318.9 | 2009.6 | 3484.8 |
| sessions_list | 426 | 325.3 | 2009.1 | 3484.5 |
| terminal | 30 | 30.6 | 48.0 | 53.2 |
| send | 30 | 29.7 | 54.0 | 57.5 |
| agent | 465 | 107.0 | 653.0 | 1366.0 |
| frames | 1237 | 102.9 | 115.1 | 158.5 |
| switch | 36 | 148.8 | 171.9 | 173.8 |

Composer p95=48ms, max=56ms; all90 keys are at/above16ms. IPC answers over2s: 46.
`CHECK=1` exits1 for IPC p95/tail, agent text, frames and composer; agent p95=653ms also exceeds the worst baseline623ms.
This proves the gate rejects the unchanged pre-M21 app; it is not a passing performance result. Terminal p95, Send max
and switch max pass in this shorter capture. The earlier184.428s CHECK is excluded because its last window ran past
the180s load; its raw file is retained as invalid-overrun-check-3min.json.



### Earlier26/11 measurements

The earlier baseline used paced30ms deltas and paced terminal output. Its composer measurement was keydown-to-rAF,
which cannot be renamed Event Timing; the text figure ended on the next frame rather than DOM mutation. Keep those
measurements as separate evidence (dossier `work/m21/baseline.md`); the new unpaced load is deliberately different.
Recomputed from the original raw samples, each cell is n / median / p95 / max in ms:

| Earlier paced run | settings_get | terminal DOM | Send DOM | agent DOM | frames | switch |
|---|---:|---:|---:|---:|---:|---:|
| Light | 30 / 3.1 / 12.5 / 24.4 | 30 / 12.0 / 30.0 / 31.0 | 30 / 5.3 / 7.8 / 9.8 | 302 / 39.0 / 48.0 / 50.0 | 5321 / 16.7 / 17.3 / 20.8 | 30 / 29.5 / 37.4 / 41.2 |
| Heavy 1 | 30 / 2.5 / 4.3 / 7.7 | 30 / 13.0 / 52.0 / 53.0 | not valid (queued; excluded) | 299 / 33.0 / 47.0 / 53.0 | 5278 / 16.7 / 17.5 / 30.6 | 30 / 29.2 / 34.1 / 39.9 |
| Heavy 2 | 30 / 3.3 / 27.2 / 49.4 | 30 / 14.5 / 31.0 / 54.0 | 30 / 6.5 / 13.1 / 32.3 | 315 / 35.0 / 94.0 / 132.0 | 4829 / 16.6 / 24.2 / 117.7 | 30 / 38.1 / 50.5 / 51.9 |

The corrected Light Send samples were taken while its chat was confirmed idle; Heavy1 Send is excluded because the
old async wait predicate did not await the idle check. Heavy2 uses its corrected idle-confirmed samples. Agent text
uses each original sample's dom_ms; the older report used its later rAF value. Terminal Heavy1 p95=52ms and agent
Heavy2 p95=94ms exceed their50ms budgets. The other measured selected statistics pass. sessions_list at250ms and
Event Timing were not measured in that cohort, so no claim for their M21 criteria follows from it. Composer
keydown-to-rAF p95 was14.8/16.3/15.0ms (Light/Heavy1/Heavy2), retained only as a separate older measurement.

## Earlier scope limitations

- Several transcripts open at once. The soak had one.
- A truly cold start (first WebView2 start after a reboot).
- Streaming throughput with a real agent.
- A soak with toasts on after the fix: it would pop about four toasts a second on the desktop. The unit test covers
  their handles.


Fresh branch full gate (26/11 19:36, integrated main `1b85307e`): `leads/check.sh` through `rust_slot.sh` exited 0; 77 Rust summaries / 2483 passed / 0 failed / 32 configured ignored, 277 UI files / 3373 tests passed (211.65 s), fmt, clippy, typecheck, 18 script tests, traceability and the run-specific temporary-directory guard passed. Log: dossier `work/m17/t12-full-check.log`; C: 17.872 -> 17.964 GiB. CEO review/its final gate/merge remain pending. This check does not change the accepted memory-budget failure above.

## M21-T10b closing measurements (28/11/2026)

### Final build and unchanged method

The isolated release build contains main `3a8f1c72f89319fd007856ca839637bac87bb29f`, after T08b's
product and tracking gates. It uses embedded assets, `com.agentconsole.e2e`, GPU off, four Cargo jobs,
incremental off and release debug info off. The machine was reserved exclusively for T10b.
The app inherited only Windows/System32 and Git's cmd directory in PATH; both configured agent paths
were the canonical fake-agent. No real Claude/Codex CLI, SSH or WSL was used.

Provenance (SHA-256):

| Input | SHA-256 |
|---|---|
| Release app | `4837C0FEB76A8A020C75BC9D4A6F2ED7F6972CF5E97E5467E5E63CFFAA0EEA5F` |
| Unchanged `tools/e2e-soak.mjs` | `D645E101EAF1037AE95ABD168E00FD0C3E816C482733C9E0D198F3C4C12CD298` |
| Original three-run `baseline.json` | `2162C300B1D0FD5C6F1724DCEC8E29E8EB088915AEF567784777772B53A31E93` |
| Canonical fake-agent | `F15E81FEB1AB588FA0DED48EF6E52A2260FC4FB90381FFA662050E618341170D` |

Raw evidence is in dossier `work/m21u/t10b-{freeze,soak}.{json,log}`, their `-provenance.json`,
`-identity.json` and `-cleanup.json`, and `t10b-build-artifacts.json`.
Baseline files were not rebuilt, re-recorded or changed.

### Freeze: 60 minutes

`MODE=freeze MINUTES=60 CHECK=1`, ten chats streaming continuously, three flooding terminals,
twenty tool calls per turn, fake pace 0. Collection lasted **3600.762 s** and completed with three
non-overlapping probe windows, 300 typed keys, no probe errors, no failed emit and no measured IPC
answer over 2 s. Cleanup returned the profile from 573 to 573 records; seven owned processes were
stopped, none survived, and CDP9333 closed.

The unchanged strict judge exited **1: five budget gaps**. The selected baseline comparisons pass;
this does **not** make the absolute budgets pass. Lane R independently confirmed the strict result
on 28/11 at 16:19. The five gaps were **measured; decision pending (user)**; the user accepted them on 30/11/2026 (end of this section). No acceptance or budget
change is inferred from that review or from T08b's separate manual-check decision.

| Gated statistic | Budget | Worst of three 10-min baselines | T10b 60 min | Absolute budget |
|---|---:|---:|---:|---|
| settings_get p95, ms | 100 | 2626.6 | 554.4 | Miss |
| sessions_list p95, ms | 100 | 2638.0 | 615.0 | Miss |
| Terminal p95, ms | 50 | 54.7 | 33.7 | Pass |
| Send max, ms | 100 | 94.0 | 5.0 | Pass |
| Agent text p95, ms | 50 | 623.0 | 94.0 | Miss |
| Streaming frame median, ms | 17 | 106.8 | 104.4 | Miss |
| Switch max, ms | 300 | 199.9 | 160.1 | Pass |
| Composer keys at/over 16 ms | under 5% | 300/300 (100%) | 300/300 (100%) | Miss |
| Composer p95, ms | 16 | 56 | 48 | Same composer gap |
| IPC answers over 2 s | 0 | 285–374 per run | 0 | Pass |

The gated comparison uses the budget's named statistic, rather than every descriptive sample
summary (lane R ruling, 28/11 16:23). Composer fraction equals its baseline; the other selected
latencies are lower. Raw maxima remain visible below: **tail, 60 min vs 10 min runs** — frame max
286.8 ms versus worst baseline 167.8 ms; composer max 72 ms versus worst baseline 64 ms. They are
descriptive tails, not additional closure gaps under that ruling.

| Final freeze series | n | Median ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| settings_get | 12868 | 190.3 | 554.4 | 1767.4 |
| sessions_list | 12868 | 220.2 | 615.0 | 1767.0 |
| Terminal | 30 | 14.9 | 33.7 | 43.4 |
| Send | 30 | 3.5 | 5.0 | 5.0 |
| Agent text | 20915 | 65.0 | 94.0 | 636.0 |
| Streaming frames | 25708 | 104.4 | 110.9 | 286.8 |
| Switch | 36 | 99.5 | 157.9 | 160.1 |

Composer Event Timing saw 601 entries, excluded one unrelated keydown, and mapped all 300 typed
keys to entries at or above 16 ms. Median/p95/max were 40/48/72 ms, with 8 ms granularity; no
below-threshold durations were invented. Deadline samples: session_open 30 (p99 74 ms),
session_transcript_page 30 (p99 48.9 ms), session_send 41974 (p99 403.6 ms, max 1828.1 ms).
Reconnect, permission and answer-question timings were not measured by this local, noninteractive
fake workload.

### Soak: 20 minutes

`MODE=soak MINUTES=20 SESSIONS=10 DELTAS=60 PACE_MS=30 TOASTS=0`, using the same immutable
release app and canonical fake. The loop ran inside the page with CDP detached. It completed
**5056 turns / 5066 sends / 0 failed sends**, with `done=true`, 41 process samples through 1200 s
and 40 page samples through 1170 s. All samples contained ten fake agents and six WebView processes.
The app initially showed session 0; no real CLI or interactive permission workload was used.

| Minute | App WS MiB | App private MiB | App handles | App threads | WebView WS MiB | WebView private MiB |
|---|---:|---:|---:|---:|---:|---:|
| 0 | 48.7 | 21.0 | 545 | 87 | 618.6 | 496.6 |
| 2 | 52.4 | 25.5 | 579 | 86 | 673.9 | 507.2 |
| 4 | 53.5 | 26.4 | 585 | 85 | 672.9 | 554.5 |
| 8 | 55.4 | 28.6 | 585 | 85 | 704.6 | 573.1 |
| 12 | 55.8 | 28.3 | 585 | 86 | 716.2 | 594.2 |
| 16 | 54.6 | 27.5 | 585 | 85 | 721.1 | 601.1 |
| 20 | 55.3 | 28.2 | 585 | 85 | 730.2 | 605.0 |

| Page sample minute | Completed turns | JS heap MiB | DOM nodes |
|---|---:|---:|---:|
| 0 | 0 | 24.2 | 465 |
| 2 | 501 | 17.0 | 1001 |
| 4 | 1004 | 33.7 | 1509 |
| 8 | 2017 | 42.4 | 1509 |
| 12 | 3031 | 32.8 | 1498 |
| 16 | 4043 | 34.3 | 1498 |
| 19.5 | 4930 | 38.9 | 1498 |

App working set/private bytes peaked at 56.7/29.3 MiB; handles peaked at 591 and ended at 585.
WebView working set/private bytes peaked at 739.2/620.0 MiB and ended 111.6/108.4 MiB above their
initial values. JS heap ranged from 17.0 to 47.9 MiB; DOM peaked at 1509 nodes. App resources level
off after warm-up, while WebView memory still ends above its start: this 20-minute observation does
not establish a long-term memory bound or close the earlier accepted native-memory gap. Renderer
subdivision remains unmeasured because process command lines are private.

The unchanged legacy soak retains its ten fake transcript records as fixture evidence (prefix
`soak-mx079zgf`); their IDs are recorded in `t10b-soak-created-records.json`. It is not a second
freeze baseline. The owned process-tree cleanup stopped 27 processes, with zero survivors and
CDP9333 closed; the canonical fake and baseline stayed unchanged.

### Full check and closure status

The reserved full check (`leads/check.sh` through `rust_slot.sh`) exited **0** on 28/11 at 16:54:
81 Rust result blocks, 2569 passed / 0 failed / 32 configured ignored; 291 UI files / 3579 tests
passed in 191.98 s; 18 script tests, version checks, fmt, clippy, typecheck, all 318 traceability
requirements and the normal test-temporary-directory guard passed. Cargo and Vitest were capped
at four workers, incremental was off, `AC_LIVE=0`, and `CHECK_OWN_SWEEP_ONLY=1` prevented foreign
target sweeps. The existing PDB sidecar was adapted solely to the lane's `u/debug` target; it ended
with the check lock. Baseline inputs were unchanged. No owned process, CDP listener or machine lock
remained. Evidence: `work/m21u/t10b-check.log` and `t10b-check-summary.json`.

Lane R's 28/11 16:39 ruling allows this measurement report to merge once its evidence and full
check are reviewed. The strict freeze checkbox and ROADMAP's T10b line remain unticked with
"measured; decision pending (user, HUMAN-NEEDED 16:19)". Only the user's answer can accept the five
gaps; that decision gates T11's closure, and performance fixes take priority if the user requests them.

**Accepted by the user on 30/11/2026** ("ok" to HUMAN-NEEDED 16:19): the five gaps above are accepted for M21's
closure, and no budget is raised. M22-T03 measures again on the release build: the 3-minute freeze run may be no worse
than this one, and a light run (`CHATS=3 TERMS=1`) must meet every budget; a budget missed there is fixed before the
release.

## M24 baseline on this machine (02/12/2026)

Part of M24-T01 (`docs/plans/M24-no-freeze-2.md`). The old machine's numbers (M21-T10b, above) say nothing here: the hardware, the
display and the hour differ, so M24 judges "not worse" only against the runs of this section. **Status: complete.
The floor and the light run were taken with the load as designed (the same twenty tool ids in every turn); the baseline of three
10-minute runs, the last subsection, was taken after the fake agent was changed to write unique tool ids, and "The load changed" says why.**

### Instrument and build

| Item | Value |
|---|---|
| Machine | 14 cores / 20 threads (i7-12700H), 15.6 GB RAM, Windows 11, display 144 Hz (frame 6.9 ms). The old machine's 16.7 ms frame median in M21's light run says 60 Hz (unverified) |
| Build | main `6de843cb` (T12, T26, the junction and CI fixes, the M24 plan), release, embedded assets, identifier `com.agentconsole.e2e`, GPU off, four Cargo jobs, incremental off, release debug info off |
| `agent-console.exe` | SHA-256 `58F89ABE409BD7C56A113D95A3543AE69940C5FC9E706166F3458F0FA263BC82` |
| `fake-agent.exe` | SHA-256 `CA13BFD1977DEADDD9A80E329533D6777FBC9796B947AA3B262CE4A657C3F1F8` for the floor and the light run (the load as designed); `2E9E3AF7FF1F88C5F0B0D49E02A94ADDCDD25117D03022325457E38320BA3132` for the baseline (M24-T02c: it stamps its tool ids) |
| `tools/e2e-soak.mjs` | SHA-256 `D645E101EAF1037AE95ABD168E00FD0C3E816C482733C9E0D198F3C4C12CD298`, **the value M21-T10b recorded**: the harness is byte-identical |
| Profile | the perf seed (`perf_seed_app_data`: one folder project, 500 chat sessions, `perf-5k` with 5 000 events); a pristine copy is restored before every run |
| Slot | EXCLUSIVE: no gate and no other heavy job during a run. The machine entered Modern Standby from 23:01 to 00:16 on the night of 01/12 (a 5-minute sleep timer); nothing measured then counts, and every run below was taken after 01:47 with a keep-awake request in place |
| Windows | three launch modes were measured, because the window state changes the input timings (below): **Hidden** (how lane R launched the app, `Start-Process -WindowStyle Hidden`), **Shown** (the same window shown without the focus) and **Activated** (launched normally, so it is the foreground window). In all three `document.visibilityState` was `visible` with focus before and after |

### Idle floor

The app is up with no load; `tools/e2e-profile.mjs MODE=floor` (the harness's own method: the page's clocks, trusted keys through
raw CDP, Event Timing with a 16 ms threshold) measures each budget statistic once, with one paced chat for the stream part.
Raw: `floor-main-6de843cb-{hidden,shown,active}.json`.

| Statistic | Hidden | Shown | Activated |
|---|---:|---:|---:|
| rAF interval at idle, median / p95 ms | 7 / 7.5 | 6.9 / 7.6 | 6.9 / 7.6 |
| `settings_get` p95 ms (median) | 9.9 (5.3) | 9.8 (5.4) | 9.6 (5) |
| `sessions_list` p95 ms (median) | 17.6 (11) | 18.6 (12) | 17.3 (11.7) |
| Terminal echo, median / p95 ms (n 30) | 7 / 24.6 | 7.5 / 13.5 | 10.8 / 18.4 |
| Send, median / max ms (n 10) | 5.1 / 22.4 | 7.2 / 25.6 | 11.9 / 26 |
| Agent text, median / p95 ms (n 400, budget 50) | 29 / 37 | 29 / 37 | 29 / 38 |
| Stream frames, median / p95 ms (budget 17) | 6.9 / 11.8 | 6.9 / 12.7 | 6.9 / 12.1 |

**Composer.** 100 trusted keys at 20 a second. The control is a bare `textarea` that the tool injects into the same page outside
React, typed and observed in the same way: whatever it shows is the window's own key-to-presentation latency.

| Composer keys (budget: under 5% at or over 16 ms) | Hidden | Shown | Activated |
|---|---:|---:|---:|
| Composer: keys at or over 16 ms | 100 of 100 | 33 of 100 | 54 of 100 |
| Bare textarea (control): keys at or over 16 ms | 100 of 100 | 18 of 100 | 37 of 100 |
| Composer: input delay / handler / presentation, median ms (keys at or over 16) | 14.8 / 0.5 / 8.7 | 2.1 / 0.4 / 13.5 | 5.4 / 0.4 / 10.3 |
| Control: input delay / handler / presentation, median ms | 14.8 / 0.3 / 8.8 | 2.2 / 0.5 / 13.3 | 5.3 / 0.3 / 10.7 |
| Keydown to the next frame, composer, median / p95 ms | 16.5 / 18.5 | 3.3 / 4.8 | 6.7 / 8 |
| Keydown to the next frame, control, median / p95 ms | 15.6 / 16.7 | 2.8 / 4.6 | 5.9 / 6.6 |

Reading (proved: the numbers; believed: the cause of the input delay, which I did not investigate):
- **The composer budget is below the platform's floor in every mode.** The bare textarea, which runs none of our code, has 18% to
  100% of its keys at or over 16 ms. Event Timing rounds to 8 ms, so a key whose whole path takes 12 to 20 ms reads 16, and one
  frame at 144 Hz plus the presentation already costs about that. No code change can bring the share under 5%.
- **A Hidden window inflates input timings.** The input delay (from the key's timestamp to the start of its handler) is 14.8 ms in
  a Hidden window and 2 to 5 ms in a shown one, for the composer and the control alike, with our handler at 0.3 to 0.5 ms. So the
  "composer 100%" of M21-T10b, and of every old run, measured how lane R launched the app, not the composer.
- **A foreground window is slower than a shown one** (54% against 33%; the gap is about three standard errors for the composer
  and for the control), so a shown window is not an upper bound for a user who is typing in the foreground.
- **Our composer costs about 15 to 17 points over the control** (33 against 18 shown, 54 against 37 activated). That part is ours
  and code can lower it, but it can never go below the control's share.
- Keydown to the next frame is 6.7 ms median and 8 ms p95 for the composer in the activated window. That figure, which the M21
  light run quoted as 14.8 ms p95 on the old machine, would meet a 16 ms p95 budget with room to spare.
- Every other budget statistic is far inside its budget at idle, in all three modes (frames 6.9 ms, `settings_get` and
  `sessions_list` p95 under 20 ms, agent text p95 37 to 38 ms). The agent text has the least room: the 30 ms delta pacing
  (CEO ruling 6) is already 29 ms of the 50.

### Light run (M22-T03's light load), before: repeated tool ids

One 3-minute `MODE=freeze MINUTES=3 CHATS=3 TERMS=1 TOOLS=20 PACE_MS=0` on the unchanged harness, window activated, without
`CHECK`. Raw: `light-main-6de843cb.json`. It is context, and a warning:

| Metric (n / median / p95 / max, ms) | Light run, 3 chats and 1 terminal |
|---|---:|
| settings_get | 559 / 75.3 / 681.6 / 994.9 |
| sessions_list | 559 / 79.5 / 715 / 1133.8 |
| terminal | 30 / 15.8 / 20 / 27.3 |
| send | 30 / 4.3 / 5.5 / 5.8 |
| agent | 1095 / 49 / 169 / 394 |
| frames | 1147 / 105.6 / 113 / 138.5 |
| switch | 36 / 140.9 / 191.2 / 195.7 |
| composer keys at or over 16 ms | 90 of 90 (median 32, p95 40, max 128) |
| IPC answers over 2 s, failed emits | 0, 0 |

**The old signature is already there under a light load.** Three streaming chats and one flooding terminal take the window to a
105.6 ms frame, on a machine whose idle frame is 6.9 ms; the old machine's heavy run said 104.4 ms with ten chats and three
terminals. So the cost is not proportional to the load: it behaves like a fixed cadence once anything streams unpaced. M22-T03's
rule "a light run must meet every budget" would fail on five of the seven gated statistics today. T02a must explain this.

### The load changed on 02/12: tool ids (and why the baseline below is not the old load)

The freeze load replays one recorded turn for every message of a chat (`AC_FAKE_LOOP`) with the same twenty tool ids
(`freeze-tool-0` to `freeze-tool-19`) in every turn of every chat. No real agent repeats a tool id (Claude's `toolu_…` and the uuid-like ids
of the recorded Codex turn are unique), and the window's `groupIncremental` reads a repeated id as a link back to an earlier turn and groups
the whole transcript again at every appended item: on the real `group.ts`, 0.1% of the earlier blocks are rebuilt per appended item with
unique ids and 100% with the load's (`docs/reviews/PERF.md`, "M24 profile", "Why the rows render at every event"). So under the old load the
open chat's rows rendered again at every event, which real use never does.

M24-T02c (CEO decision of 02/12 02:52) makes the fake agent stamp its tool ids per replay under `AC_FAKE_STAMP=1`, which the harness already
sets (`freeze-tool-3` becomes `freeze-tool-3-r<replay>`; the call, its result and its meta stay paired; `tools/e2e-soak.mjs` is byte-identical
and the number, order and timing of the events of a turn are unchanged). The old numbers of this machine stay below as "before". The
comparison, with the caveat that the two middle columns carried my profile tool for 20 to 25 seconds (in the 3-minute run it overlapped the
harness's own probe window) and the light run carried none and has only 3 chats, so it is rough; the last column is the clean baseline:

| Statistic (budget) | Light run, 3 chats, repeated ids | 3 minutes, repeated ids, observer | 5 minutes, unique ids, observer | Baseline median of 3 clean runs, unique ids |
|---|---:|---:|---:|---:|
| `settings_get` p95 ms (100) | 682 | 1 446 | 502 | 203 |
| `sessions_list` p95 ms (100) | 715 | 1 467 | 522 | 226 |
| agent text p95 ms (50) | 169 | 951 | 580 | 227 |
| frames median ms (17) | 105.6 | 21.8 | 15.4 | 15.7 |
| terminal p95 ms (50) | 20.0 | 57.8 | 30.1 | 31.4 |
| IPC answers over 2 s | 0 | 25 | 0 | 0 |
| turns a second (cap 40) | 3.9 | 6.1 | 7.2 | 7.4 |

Not a product gain: the change makes the load one a real agent could write, and a pass reached through it says nothing about real use with
the old data. `MODE=soak` does not set `AC_FAKE_STAMP`, so the 20-minute soak keeps its ids; whether its fixture repeats tool ids is open.

### Baseline D: three 10-minute freeze runs on the unique-id load, and the frame distribution

Taken 02/12 04:49 to 05:21 in one EXCLUSIVE block, the window activated (page `visible`, focus true before and after, rAF 6.9 ms), `MODE=freeze
MINUTES=10 CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`, a fresh seeded profile for each run, no observer in them. App main `6de843cb`
(`agent-console.exe` as above), `fake-agent.exe` `2E9E3AF7…3132`, harness unchanged. Raw: `base-ids-{1,2,3}.json` and `baseline-base-ids.json`
(SHA-256 `740924DD…E4B4`) in the dossier.

| Metric (n / median / p95 / max, ms) | Run 1 | Run 2 | Run 3 | Budget |
|---|---:|---:|---:|---:|
| `settings_get` | 2 383 / 56.4 / **203** / 1 015.5 | 2 388 / 54 / **210.5** / 903.5 | 2 383 / 53.1 / **199** / 1 492.7 | p95 100 |
| `sessions_list` | 2 383 / 65.8 / **225.5** / 1 020.7 | 2 388 / 64.8 / **233.4** / 903 | 2 383 / 62.1 / **219** / 1 492.3 | p95 100 |
| terminal echo | 30 / 15.7 / **31.4** / 32.9 | 30 / 18.6 / **30.8** / 44.9 | 30 / 16.6 / **48.7** / 60.4 | p95 50 |
| send | 30 / 5 / 7.3 / **7.5** | 30 / 5 / 6.5 / **6.6** | 30 / 5.1 / 6 / **9.5** | max 100 |
| agent text | 2 125 / 50 / **227** / 1 717 | 2 135 / 49 / **217** / 1 422 | 2 210 / 47 / **238** / 1 201 | p95 50 |
| stream frames | 26 381 / **16** / 39.8 / 165.8 | 27 178 / **15.7** / 40.5 / 162.2 | 27 978 / **15.4** / 38.4 / 161.8 | median 17 |
| switch | 36 / 170.1 / 195.9 / **199.8** | 36 / 163.6 / 190.8 / **197** | 36 / 164.2 / 194.2 / **200.2** | max 300 |
| composer keys at or over 16 ms | 300 of 300 | 300 of 300 | 300 of 300 | under 5% |
| IPC answers over 2 s / failed emits | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| turns a second | 7.3 | 7.4 | 7.5 | |

**Reading (proved: the numbers; the judge's words are `leads/judge3.js`).** Missed in every run: `settings_get` p95 (2.0 to 2.1 times its
budget), `sessions_list` p95 (2.2 to 2.3 times), agent text p95 (4.3 to 4.8 times) and the composer share (every key was at or over 16 ms; the bare textarea alone is
37% in an activated window, measured above, so the budget is under the platform's floor). Met in every run: terminal p95 (run 3 is 1.3 ms under its 50 ms), send, switch, the frame median (1.0 to 1.6 ms
under 17), no IPC answer over 2 s, no failed emit. The judge says the baseline is valid and reads "missed: composer.p95, agent.p95,
settings_get.p95, sessions_list.p95". The runs agree closely, which is what a step has to beat:

| Spread across the three runs | ms |
|---|---:|
| `settings_get` p95 | 11.5 |
| `sessions_list` p95 | 14.4 |
| agent text p95 | 21 |
| terminal p95 | 17.9 |
| send max | 2.9 |
| switch max | 3.2 |
| frames median | 0.6 |

**Frame intervals (CEO F1: the distribution of each run, before any step targets frames).** `MODE=frames` on the three runs:

| Run | p5 | p25 | median | p75 | p95 | p99 | max | median sensitivity | bimodal |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | 2.4 | 8.8 | 16.0 | 20.3 | 39.8 | 71.6 | 165.8 | 0.10 | no (D 3.6, valley 1.04) |
| 2 | 2.3 | 7.6 | 15.7 | 20.0 | 40.5 | 71.4 | 162.2 | 0.11 | no (D 3.5, valley 1.01) |
| 3 | 2.3 | 7.2 | 15.4 | 19.6 | 38.4 | 69.8 | 161.8 | 0.12 | no (D 3.5, valley 0.87) |

No run is bimodal and the median is not fragile (sensitivity 0.10 to 0.12 against 0.5, run medians within 4%), so a step may be judged on the
frame median. It is the figure with the least room: the first quarter of the intervals is under 9 ms and the median sits just under the
budget, so a step that makes the frames 1 ms slower fails it. The runs under the old load were not like this: of three runs with repeated
ids, 74%, 56% and 29% of the intervals were between 90 and 130 ms, and the median read 105.6, 103.6 and 21.8 ms.

## M24 profile of the window under the freeze load (02/12/2026)

Part of M24-T02a (`docs/plans/M24-no-freeze-2.md`). Question: what fills the window's main thread when the freeze load runs? Raw data:
`profiled-main-6de843cb-profile.json` (the CPU profile, the metrics, the long animation frames) and `profiled-main-6de843cb.json` (the soak that
carried it), in the dossier. **Status: the CPU profile is read and ranked below. The counts of window messages, IPC calls and channel messages are empty in this run (a bug of the
probe, fixed in `1736eed0`); they came with a retry on the unique-id load, in the last section, which also says what was decided.**

### The run

| Item | Value |
|---|---|
| Soak | the unchanged `tools/e2e-soak.mjs` (SHA-256 `D645E101…CD298`), `MODE=freeze MINUTES=10 CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`, one app start, 02:15–02:25 on 02/12, in an exclusive slot |
| Build | main `6de843cb`, release, UI bundle unminified with source maps (`npm --prefix ui run build -- --sourcemap --minify false`), `agent-console.exe` SHA-256 `2641D83A…BEDBE`; the app code and the Rust side are the baseline's |
| Window | activated (the foreground window): page `visible`, focus true, 1280 × 800, device pixel ratio 1, 144 Hz display |
| Profile | `tools/e2e-profile.mjs MODE=profile AT=60 SECONDS=20`: load second 60.0, 20 s, CDP `Profiler` (200 µs asked, one sample per 0.65 ms delivered: 30 854 samples), `Performance.getMetrics` before and after |
| Observers | the profiler, and W4's Network capture at load second 130 (M-R2). They do not overlap, but the run is a **diagnosis, never a baseline run** |

### What the main thread did

| Reading | Value |
|---|---|
| Busy (not idle) | **99.7%** of 20.2 s sampled; idle 66 ms. `Performance.getMetrics`: main-thread tasks 99.6% of 21.8 s |
| Script / native `(program)` / garbage collector | 84% / 14.3% (2.88 s) / 1.2% (234 ms) of the samples. `getMetrics`: script 71%, layout 1.5%, style 1.0% (16.7 layouts and 40.3 style recalculations a second) |
| A 4 ms timer | ticked **81 times in 20 s** (5 000 expected): lateness median 130.7 ms, p95 792.1, p99 and max 3 457; 75 ticks 16 ms late or more, 66 by 50 ms, 49 by 100 ms |
| Long animation frames | 186 in 21.8 s; duration median 104 ms, p95 116, max 1 409; their durations add up to 20.5 s, so **the whole window was inside long frames**. The scripts they list (the first four of each frame, 554 in all): 545 are one `VoidFunction` at `index.js:427118`, React's microtask callback (`processRootScheduleInMicrotask`), 6.06 s together |
| Heap, DOM | JS heap +8.3 MB; DOM nodes −25 311 net: a large part of the DOM was replaced or removed in the window (not explained) |

Cross-check with W4's M-R2 (same soak, load second 130 to 150): the answer of `settings_get` and `sessions_list` waits 898 and 892 ms (p95) in the
window's tail, and this profile's timer lateness p95 is 792 ms. The IPC answer waits for the same main-thread queue that the timer waits for.

### The ten largest self-time costs, mapped to source

| # | function | where | self ms | share |
|---:|---|---|---:|---:|
| 1 | `TurnReceipt` | `ui/src/features/chat/TurnReceipt.tsx:11` | 1 426.1 | 7.1% |
| 2 | `t` | `ui/src/i18n/index.ts:30` | 828.9 | 4.1% |
| 3 | `updateMemo` (React: runs the `useMemo` callbacks) | react-dom | 661.7 | 3.3% |
| 4 | `updateProperties` (React: writes DOM properties) | react-dom | 638.0 | 3.2% |
| 5 | `setState` (the store's copy and notify) | `zustand/vanilla.mjs:4` | 528.2 | 2.6% |
| 6 | `toolRows` | `ui/src/features/chat/ToolRunGroup.tsx:66` | 510.9 | 2.5% |
| 7 | `commitHostUpdate` (React) | react-dom | 498.0 | 2.5% |
| 8 | `LoadedNeedsQueue` | `ui/src/features/needs/NeedsQueue.tsx:34` | 489.0 | 2.4% |
| 9 | the Announcer's store subscriber | `ui/src/ui/announce.tsx:23` | 468.1 | 2.3% |
| 10 | `cardTree` | `ui/src/features/sidebar/SessionCard.tsx:225` | 435.7 | 2.2% |

Self time is spread thin: the first ten are 32% of the samples. The shape is in the inclusive times (a function plus everything it calls):

| What | Inclusive ms | Share |
|---|---:|---:|
| React's synchronous flush, `processRootScheduleInMicrotask` | 14 998 | **74.3%** |
| of it, the render phase (`renderRootSync`) / the commit phase (`commitRoot`) | 12 075 / 2 873 | 59.8% / 14.2% |
| `TurnReceipt` / `Sidebar` / `ToolRunGroup` / `Transcript` | 1 791 / 1 719 / 943 / 680 | 8.9% / 8.5% / 4.7% / 3.4% |
| `LoadedNeedsQueue` / `StatusBar` / `Tooltip` | 604 / 566 / 500 | 3.0% / 2.8% / 2.5% |
| `useMemo` callbacks (`updateMemo`): `toolRows` 2.6%, `groupIncremental` 2.3%, the sidebar's lists | 2 079 | 10.3% |
| the event callback (`tauri.ts:622`) | 1 331 | 6.6% |
| of it, the `session-changed` handler `sessions.ts:98` (the whole-map copy in `setState`, the Announcer, the stores' selectors) | 1 246 | 6.2% |
| `t()` | 862 | 4.3% |

Event tasks and flushes, counted from the profile (a run is consecutive samples whose stack holds the frame; two tasks with no sample between
them count once, a garbage-collector pause inside a flush splits it: so event tasks are a lower bound, and the flush mean is a little low):

| Count in 20.2 s | Runs | Per second | Mean ms |
|---|---:|---:|---:|
| event callbacks, all (`tauri.ts:622`) | 1 936 | 95.9 | 0.69 |
| of them `session-changed` (`sessions.ts:98`) | 1 838 | 91.1 | |
| of them `transcript-appended` (`wire.ts:87`) / ledger (`ledger.ts:43`) | 93 / 21 | 4.6 / 1.0 | |
| React synchronous flushes | 3 058 | 151.5 | 4.90 (longest 36.2) |

Not costs at this load (candidates struck): xterm 0 ms (no terminal code ran in the window's thread in these 20 s: candidate 5), `JSON.parse` 1.0%
inclusive (the size of the answers: candidates 6 and 11), garbage collection 1.2% (candidate 7), layout and style 2.5% (not a layout problem).

### Reading (proved: the numbers above; believed: the causes)

1. **The window's main thread is saturated, and React's synchronous flushes fill it.** 74% of the time is inside the flush that React runs in a
   microtask after each task that changed a store (`useSyncExternalStore` updates are synchronous). The window gets about 96 event tasks a
   second at least, 91 of them `session-changed`, and runs about 150 flushes of 4.9 ms. Every other symptom is that queue: timers 130 ms late,
   IPC answers 900 ms late, frames 105 ms apart.
2. **The cost of an event is not the event.** The handler is 0.69 ms; the flush it triggers is 4.9 ms. Whatever reads every session redoes its
   work in each flush: the sidebar (8.5%), the needs queue (3.0%), the status bar (2.8%), the Announcer (2.3%), the store's copy of a 500-entry
   map (2.6%). This is candidate 1 with its cost: about a quarter of the thread.
3. **The open chat's rows render at every event, and the load's own data makes them (proved on `group.ts` itself, see the next section).**
   `TurnReceipt` is the largest self time and builds an `Intl.NumberFormat` in each render (12.3 µs each, 0.6 µs for a `format` on a kept one,
   measured in Node's V8). `BlockView` is `memo`, so a row should not render again when nothing in it changed, and the profile says they do:
   the freeze load replays one scripted turn with the same twenty tool ids in every turn, and `groupIncremental` then rebuilds every block on
   every appended item, which defeats the memo. With unique ids (the real case for Claude) the blocks keep their identity.
4. **The cadence of about 105 ms is the same at every load and on both machines (believed to be the browser's, not ours).** The long frames
   have a median of 104 ms here, the light run's frames 105.6 ms (3 chats, 1 terminal), M21-T10b's heavy run on the old machine 104.4 ms.
   A cost that does not move with the load or the CPU looks like a scheduling limit: rendering waits until the task queue has been busy for
   about 100 ms. If so, frames recover only when the queue empties between events, which means making the work per second smaller, not
   making one function faster.
5. **Not explained:** `(program)` 14.3% (2.9 s of native time outside JavaScript) and the −25 311 DOM nodes. The next profiled run counts
   messages, channel messages and IPC calls; a native trace is the only way to attribute `(program)`, and would be a decision for the CEO.

### Ranked list for the CEO (expected effects are beliefs until each step's alternating run says otherwise)

| Rank | Cost (this profile) | Candidate | Proposed step | Expected effect | Limit or risk |
|---:|---|---|---|---|---|
| 1 | one synchronous flush per window event: 151 flushes a second = 74% | 4, 10, and 1 | **R-a (joint, bridge and window): one window message per bridge flush, applied in order**, so the events of a flush share one React flush. UI-only alternative: a short queue in `tauri.ts` (32 ms or more), which delays every event | flushes fall from one per event to at most one per bridge flush (62 a second at most; fewer when idle); the main thread should leave saturation: 4.9 ms × 62 = 30% against 74% | a joint step (W4's Rust half, my window half, one review); order of events and the S-RS-1 resync path must stay exactly as they are |
| 2 | work for every session in every flush: `sessions.ts:98` 6.2%, Announcer 2.3%, Sidebar 8.5%, `LoadedNeedsQueue` 3.0%, `StatusBar` 2.8% | 1 | three small UI steps: the Announcer looks at the changed session only; the status bar and the needs queue select numbers, not the map; the sidebar's lists are memoised on what they show | up to 15 points of the thread, of what remains per flush after rank 1 | the sidebar's order and the needs-you count must not change |
| 3 | rows of the open chat render at every event because the load repeats tool ids: `TurnReceipt` 8.9% (7.1% self), `ToolRunGroup` 4.7% (`toolRows` 2.6%), most of `t()` 4.3%, `groupIncremental` 2.3%, part of `Tooltip` 2.5% and of the commit | 2 and a new one (ids that repeat) | **a decision first** (next section): make `groupIncremental` robust to a repeated id (UI, red test from the experiment below), or make the fake agent stamp its tool ids (the instrument's data changes, D would wait), or both | 20 to 30 points of the thread in this load; **almost none in real use with unique ids** | the grouping's links between a task's steps and its tool (the guard `linksBeforeCut` exists for them); the pass must not be read as a gain in real use |
| – | `(program)` 14.3% native, −25 311 DOM nodes | none yet | the counts run first; no step | unknown | a native trace is a CEO decision |

The five budgets move together, because all five wait for the same queue: the frame median, the agent text, `settings_get` and
`sessions_list` fall when the thread leaves saturation, and not before. The composer budget stays below the platform's floor (see the idle floor
above) and needs its own decision.

### Why the rows render at every event: the load's tool ids repeat

- `tools/e2e-soak.mjs:194` writes the turn with the tool ids `freeze-tool-0` to `freeze-tool-19`; the fake agent (`AC_FAKE_LOOP`) plays that
  turn again for every message of a chat, so every turn of every chat uses the same twenty ids. `AC_FAKE_STAMP` stamps only the text deltas
  (`crates/ac-core/src/bin/fake_agent.rs`; its test `stamp_leaves_tool_and_control_messages_unchanged`).
- `groupIncremental` keeps the blocks before a cut and groups only the new items, unless a new item links back to an id found before the cut
  (`linksBeforeCut`). A repeated id always does, so the grouping starts again from the first item and returns new block objects.
- Experiment on the real `ui/src/features/chat/group.ts` (node, `work/w1/analysis/group-identity.mjs`): 30 turns of 20 tools, one item appended
  at a time, the blocks of earlier turns compared by identity after each append.

| Tool ids | Appends | Earlier blocks seen | Kept | Rebuilt | Receipts rebuilt |
|---|---:|---:|---:|---:|---:|
| unique per call (`toolu_<turn>_<i>`, what Claude produces) | 1 288 | 74 763 | 74 675 | 88 (0.1%) | 0 |
| the load's (`freeze-tool-<i>`, the same in every turn) | 1 288 | 74 763 | 0 | 74 763 (100%) | 18 647 |

  With turn diffs on and a `file_changed` event after each tool the figures are the same in kind: 136 968 blocks seen, 0.1% rebuilt against 100%.
- So in this load every appended item renders every row of the open chat again (up to a page of 200 blocks), and the transcript's cost per
  event grows with the length of the chat: the 60-minute run pays more per event than the 10-minute one. A real Claude `tool_use` id is
  unique (`toolu_…`), and then `BlockView`'s memo holds. The ids in the recorded Codex turn (`fixtures/protocol/codex-app-server-turn.jsonl`:
  `exec-<uuid>`, `msg_…`, `rs_…`) are unique too, so no real agent repeats an id across turns; only the fake agent does.
- Consequence: ranks 1 and 2 do not depend on this; rank 3 is mostly the load's own data. Options for the CEO: (1) keep the instrument as it
  is and make the grouping robust to a repeated id (UI only, test first); (2) make the fake agent stamp its tool ids per replay (a test binary;
  `tools/e2e-soak.mjs` stays byte-identical, but the instrument's data changes, so the baselines would be taken after it); (3) both. A pass
  reached by (1) alone says nothing about real use with unique ids, and PERF.md must say so.

### How the load is driven, and what that means for the budgets (read from the harness and its runs)

- The harness polls every 250 ms: `settings_get` and `sessions_list` together, then it sends "Go on." to every chat that has been
  `waiting_input` for at least 250 ms (`tools/e2e-soak.mjs`, the `m.poll` loop). A chat can start at most four turns a second, and the
  next turn waits for the poll's answers, which a saturated window delays. The load is closed: the window sets its own pace.
- Measured in the runs I have (`raw.page[].turns`): the full load ran 5.8 turns a second in the profiled soak (3 454 turns in 10 minutes,
  0.58 a second for each of ten chats) and 6.1 in the 3-minute run of 03:00; the light run (3 chats, 1 terminal) ran 3.9 (1.3 a chat).
  The cap is 40 a second for ten chats, so the saturated window holds the load at about 15% of it.
- Consequence (believed): a faster window is given a heavier load until the cap, or the core, is reached. The five budgets are a test of
  capacity, not of a fixed load. Making each function a little cheaper moves the equilibrium and the window saturates again; only a cost
  per event that falls by a large factor, as batching does by sharing one flush between the events of a bridge flush, can hold the frame
  median under a load that rises to its cap.
- Believed, to be confirmed by the counts retry: the profile saw 4.6 `transcript-appended` a second although about 6 turns of some 40 rows
  ran each second, so the rows of sessions the window does not show are not delivered (the core defers them: Review Focus 4), and the
  91 `session-changed` a second are about 15 for each turn.

### Update: the counts retry on the unique-id load, and what was decided (02/12 04:43 to 05:23)

The first profile could not count messages (a probe bug) and was taken with repeated tool ids. The retry (`counts-ids`): a 5-minute
`MODE=freeze` at the full load on the profile build with the new fake agent (M24-T02c), the window activated, my profile tool attached at
load second 37 for 20 s, inside the gap before the harness's second probe window (its windows were 0-31, 75-107 and 150-184 s). The tool
saves the counters before it stops the profiler. Observers: the profiler and the probe, which cost 2.2% of one core and are part of every
figure. Raw: `counts-ids.json`, `counts-ids-profile.json`, `counts-ids-profile.log`.

| Window message | Per second | Share that changed nothing | Share that changed nothing, ignoring `updated_at` |
|---|---:|---:|---:|
| `transcript-appended` | 383.9 | | |
| `session-changed` | **296.0** | **86%** | 86% |
| `assistant-delta` | 6.4 | | |
| `usage-changed` | 3.6 | 99% | 99% |
| `ui-ping` | 0.2 | | |
| all | **690.1** | | |

The window processed every one of them: no failed emit, no resync, so the processed rate is the arrival rate (this is the number that
M24-T02b's M-R3 asks for). The invoke answers (18.5 a second) equal the sum of the IPC calls the window made (`session_send` 6.1,
`settings_get` 3.8, `sessions_list` 3.8, `ledger_badges` 3.2, `pty_ack` 1.1, `ui_pong` 0.2, `monitor_snapshot` 0.2, `dev_servers` 0.1);
the terminals sent 131 channel messages a second (0.1 MB a second).

What differs between two consecutive `session-changed` of one session (5 907 pairs):

| Changed fields | Pairs | Share |
|---|---:|---:|
| (nothing) | 5 063 | 86% |
| `last_seen_seq` | 592 | 10% |
| `state`, `updated_at` | 169 | 3% |
| `state` | 50 | 1% |
| `last_seen_seq`, `updated_at` | 17 | 0.3% |
| `last_seen_seq`, `state` | 13 | 0.2% |
| `last_seen_seq`, `state`, `updated_at` | 3 | 0.1% |

So about 96% of the announcements carry nothing the window shows (`last_seen_seq` is the open session's marker and is read once, at open).
Where the bridge's 16 ms windows are concerned (the times are the window's processing times, a bound while the thread is busy), every one of
the 1 250 windows holds events: 11 per window at the median (p95 17, max 49), 9 after the bridge's merge by key (p95 14, max 45).

The source, found by W4 by reading the core (`SessionService::bell`, `crates/ac-core/src/sessions/mod.rs`): the soak's three terminals run a
flooding loop under ConPTY, which repaints its title with a BEL on almost every output chunk; each BEL ends in a forced announcement of the
same card (the forced path skips the 30 s quiet check that the throttled `append_event` path has). The open session is never rung, which fits
the 10% of `last_seen_seq` pairs.

The thread with unique ids (the same profile tool, `counts-ids-profile.json`): still busy 100% of the sampled time (idle 91 ms), but React's
flush is 60.7% of it (74.3% before; render 45.2%, commit 15.2%), the timer lateness is median 81.8 ms, p95 193.8 and max 1 121 (130.7, 792
and 3 457 before), and `TurnReceipt` is gone from the list. The ten largest self-time costs are now the O(sessions) family that 296
announcements a second drive: the 500-entry copy in `sessions.ts:72` (3.4%), `askedBy` in the needs queue (3.2%), `t()` (3.1%),
`updateProperties` (3.0%), the transcript's layout effect `Transcript.tsx:286` (3.0%), `cardTree` (2.6%), the Announcer (2.4%),
`commitHostUpdate` (2.2%), `reconcileChildrenArray` (1.8%), `Tooltip` (1.5%); the `session-changed` handler chain is 7.0% inclusive, the
sidebar 9.7%, the needs queue 4.0% with `needsCount` 4.2%.

Decided on these numbers (CEO, BOARD of 02/12): the shape of rank 1 is "stop applying and stop sending what changes nothing", in three steps:
**T03a** (the window ignores an identical `session-changed`, `sessions.ts`, approved 04:55, merges alone, first), **T03b** (the core does not
announce an unchanged session, and `bell()` reads first; W4, approved and reviewed), and **T03c** (a visible split pane of a running
terminal re-reads its tail once a second by itself, because T03b removes the accident that refreshed it; T03b must not merge before it).
Rank 3 is reduced to what remains with unique ids; R-a (one window message per bridge flush) stays a candidate for the 384 rows a second.

## M24 core probe and IPC split (M24-T02b)

### Core probe M-R1 (02/12/2026, this machine)

`perf_reads_under_append_load` (`crates/ac-core/tests/perf_budget.rs`, ignored). The numbers below come from a
release build of the probe commit on main 050dbb27, run alone on a quiet machine (an exclusive slot, 01:44-01:47)
with `PERF_SECONDS=60`. To repeat it (PowerShell; the second run sets `PERF_RATE` to `0`):

```
$env:PERF_RATE='500'; $env:PERF_SECONDS='60'; cargo test -p ac-core --release --test perf_budget perf_reads_under_append_load -- --ignored --nocapture --test-threads=1
```

The database is a file in WAL mode, as in the app. It holds 500 sessions and every settings block stored once (35
keys, see below). Ten appender threads each append to their own session through `sessions.append_event`. Two probe threads, one
per command, run every 250 ms: `settings.get()` and `sessions.list()`, each followed by `serde_json::to_string`, as
the commands do. Each run first measures a 5 s floor with no load. The 35 keys are every block that differs from its
default once stored.

| Run | Appends a second (asked → reached) | `settings_get` p50 / p95 / max, ms | `sessions_list` p50 / p95 / max, ms | Longest append, ms |
|---|---|---|---|---:|
| Floor (before the 500/s run) | none | 4.2 / 6.8 / 7.0 (n 20) | 4.0 / 6.1 / 6.4 (n 20) | – |
| `PERF_RATE=500`, the freeze load's order | 500 → 500 | 2.6 / 7.9 / 16.2 (n 237) | 3.4 / 8.5 / 34.8 (n 236) | 72.3 |
| Floor (before the unpaced run) | none | 5.0 / 6.2 / 6.5 (n 20) | 4.5 / 4.9 / 5.3 (n 20) | – |
| `PERF_RATE=0`, unpaced | → 1 535 | 7.7 / 45.4 / 80.8 (n 228) | 7.2 / 43.8 / 63.6 (n 228) | 725.3 |

**Reading** (the plan's own rule). The core's p95 is far under 100 ms at the freeze load's order (8 ms), and still
under it at three times that load (45 ms). So the core is not where the 554-615 ms `settings_get` /
`sessions_list` p95 of M21-T10b comes from:
- this strikes candidate 8 (the one database connection) and candidate 9 (decoding the settings once per stored key)
  **on this machine**;
- lane R moves to candidate 10 (the host's main-thread queue) and candidate 12 (the CORS preflight), which the IPC
  split decides between.

The unpaced run's 725 ms longest append is an appender queued behind the nine others for the lock. No read waited
that long; the read maximum was 80.8 ms.

**Limit.** This machine's disk is fast. On GitHub's Windows runner (4 vCPU), one step of the batched delete or of the
stepped compaction held the connection 183-607 ms (diag run 46685103801, 01/12/2026). On a slower disk, candidate 8
may therefore matter again, and M-R1 does not cover that case.

### IPC time split M-R2 (02/12/2026, this machine)

A second CDP client, outside the repo and outside the harness's own windows, joined T02a's profiled soak: one app start,
ten minutes of the full freeze load (10 chats, 3 terminals, 20 tools, unpaced), the window activated (the page reported
`visible` and focus), main 6de843cb built for profiling (the same Rust and app code; the UI bundle unminified with source
maps). T02a's profile took load seconds 60-80; this capture took 130-150, so the two never overlapped. For 20 s it
enabled the Network domain and ran its own probe in the page: `settings_get` and `sessions_list` at once every 250 ms,
each request tagged with a header of its own, 35 pairs, all matched to their network events, no error.

Each invoke is split on its own clock:
- **send**: the page's call to the request leaving the page;
- **host**: the request to its body loaded, both on the network side. With Tauri 2.12.6 and wry 0.57.2 this holds the
  whole app side: the `WebResourceRequested` event on the app's main thread, the command (tokio, then the core), the
  serialisation, and the answer posted back to the main thread to complete the request;
- **tail**: the body loaded to the page's `await` going on: the page's own main thread, and the parse.

| Command | total p50 / p95 / max, ms | send | host | tail |
|---|---|---|---|---|
| `settings_get` | 284.7 / 904.0 / 927.7 | 0.5 / 0.6 / 0.7 | 5.4 / 19.4 / 24.5 | 270.0 / 898.3 / 920.9 |
| `sessions_list` | 364.5 / 907.2 / 931.6 | 0.3 / 0.4 / 0.6 | 16.4 / 20.2 / 24.6 | 345.7 / 892.1 / 914.4 |

- Preflights: 5 OPTIONS per command in the 20 s, about one every 5 s, which is Chromium's cache for an answer without
  `Access-Control-Max-Age`, now seen in WebView2. Each took 1.1-2.2 ms on the host side.
- The page's own clock: the probe's 250 ms `setTimeout` fired 107.6 / 357.7 / 409.5 ms late (p50 / p95 / max), and the
  CDP response event came 123 / 374 / 534 ms after the body had loaded.

**Reading.**
- Host time is 20 ms at p95 and includes both of the app main thread's turns, so candidate 10 (the app's main thread
  flooded) is struck at this load on this machine.
- A preflight costs about 2 ms once every 5 s per command, so candidate 12 is struck as well.
- `settings_get`'s tail is as long as that of the 340 KB `sessions_list`, so the answer's size (candidate 11) is not
  what makes it slow.
- With candidates 8 and 9 struck by M-R1, no candidate of lane R explains the IPC p95. The time is the page's: the
  answer is in the browser, and the page's main thread is too busy to go on (its timers run about 100 ms late at the
  median). T02a's profile names what fills it. R-a can still matter from the page's side (one script evaluation per
  flush instead of one per event), but not as a fix for the app's main thread.

**Limits.** One run of 20 s on one machine, with an activated window and a profiling build. The probe adds 8 invokes a
second to the harness's own. Host time is measured by the browser's network side, which the app completes from its main
thread, as read in wry 0.57.2 (`webview2/mod.rs`, the custom protocol handler).

### Event rate M-R3 (02/12/2026, this machine)

No run of its own: the bridge makes one `app.emit` per event it sends, so the emits a second are the events that reach
the window unless the log has "could not emit". W1's counts retry of M24-T02a (it ended at 04:48; the new fake agent with
unique tool ids, a 5-minute freeze at the full load, the profile attached at load second 37 for 20 s) counted them on
the window's callbacks map (`work/w1/runs/counts-ids-profile.json`, `report.messages`; the probe costs 2.2% of one core):

| Event | a second |
|---|---:|
| `transcript-appended` | 383.9 |
| `session-changed` | 296.0 |
| `assistant-delta` | 6.4 |
| `usage-changed` | 3.6 |
| `ui-ping` | 0.2 |
| **all** | **690** |

- Failed emits 0 and no `window-resync`: so **690 `app.emit` calls a second**, each one a script evaluation in the page.
- Every 16 ms window of the bridge held events (1 250 of 1 250); a window held 11 at the median, 17 at p95 and 49 at most.
- 86% of the `session-changed` are identical to the one before them for the same session (W1, same run); M24's rank 1
  removes them, in the window (1a) and in the core (1b).

**Limits.** One 20-second profile inside one 5-minute run, on the new fake agent: the rate a real agent would produce at
this load, not the as-designed runs of 01/12.

## M24 ABAB batch 2: the five freeze steps (03/12/2026)

**Method.** Five cumulative release builds on this machine, each run three times for three minutes by the kit, in one session,
the window on the laptop panel, tag `1203-2046` (20:46 to 21:36): A2 = main `7cf250af`; B2 = A2 + step 1a (the window ignores an
identical `session-changed`); C2 = B2 + 1c (a visible terminal pane re-reads its tail by itself); D2 = C2 + 1b (the core announces an
unchanged session once, a bell on an unread row writes nothing); E2 = D2 + `fix/state-applied-twice` + T04 (one window message per
bridge flush). `MODE=freeze CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`; every run uses A2's fake agent, so the load is one program. The judge
accepts 12 of 15 runs (A2 3, B2 2, C2 2, D2 3, E2 2): B2 round 3, C2 round 1 and E2 round 3 lost the window's focus. Batch 1 of 02/12
(`1202-2057`, another monitor) is not pooled.

| Median of the valid runs (budget) | A2 | B2 | C2 | D2 | E2 |
|---|---|---|---|---|---|
| agent text p95 (50 ms) | 62 | 41 | 43.5 | 55 | 27.5 |
| terminal p95 (50 ms) | 20.2 | 10.4 | 23.35 | 10.7 | 10.9 |
| `settings_get` p95 (100 ms) | 31.4 | 16.25 | 36.75 | 20.1 | 10.85 |
| `sessions_list` p95 (100 ms) | 37.5 | 17.5 | 42 | 24.1 | 14.45 |
| frame median (17 ms) | 6.7 | 6.9 | 6.9 | 6.9 | 6.9 |
| composer fraction (0.05) | 0.911 | 0.956 | 0.944 | 0.956 | 0.989 |
| send max (100 ms) | 2.8 | 3.05 | 4.05 | 3 | 2.85 |
| switch max (300 ms) | 126.8 | 62.5 | 97.6 | 87.6 | 73.5 |
| answers over 2 s, failed emits (0) | 0 | 0 | 0 | 0 | 0 |

**Reading, by the judge's rule** (a step must beat the spread of the first build's rounds):
- Agent text p95: B2 beats A2 (62 to 41, spread 14); E2 beats D2 (55 to 27.5), and E2 is the first build under the 50 ms budget.
- Terminal p95: D2 beats C2 (23.35 to 10.7, spread 11.9).
- `settings_get` and `sessions_list` fall from 31.4 to 10.85 and from 37.5 to 14.45, which is inside the first build's spread (34.8 and
  36); every build is under their 100 ms budget.
- Flags the judge raises: C2's terminal p95 is slower than B2 by more than the spread (rounds 34.6 and 12.1; every round of B2, D2 and E2
  is 11.8 or less, and both of C2's are under 50); C2 and E2 are worse than the first build's worst round on the frame median (6.9 against
  6.7 to 6.9 as printed). The CEO reads the frame flag as the panel's vsync floor, far under 17 ms: a belief, not a measurement.
- The composer fraction is 0.9 to 1.0 on every build, A2 included, so no step moved it: the known 16 ms platform floor of the T01 baseline.
- Ruling of 03/12 21:36: not worse than main on any statistic; the five steps merge.

**Limits.** Simulated agents on one machine. E2 adds two steps at once, so the gain from `fix/state-applied-twice` and from T04 is
not separated. The composer budget (0.05) stays missed; its own decision is open (T01's NOTE). The closing 60-minute soak (T10) is
the evidence for the budgets as a whole.
