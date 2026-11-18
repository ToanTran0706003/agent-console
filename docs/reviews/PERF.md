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
| App start | unchanged (±5 %) | unchanged by construction: `PgClient::new` builds an empty map; no socket, task or pool exists before the first `db_databases` / `db_connection_test` (`pgclient_live` checks that saving opens no server connection). Migration 0012 (two tables, one index) runs once. |

## Not measured

- Several transcripts open at once. The soak had one.
- A truly cold start (first WebView2 start after a reboot).
- Streaming throughput with a real agent.
- A soak with toasts on after the fix: it would pop about four toasts a second on the desktop. The unit test covers
  their handles.
