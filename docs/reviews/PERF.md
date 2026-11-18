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

## Not measured

- Memory over time and with several transcripts open. The E2E app used about 550 MB with WebView2 in the settings run.
- A truly cold start (first WebView2 start after a reboot).
- Streaming throughput with a real agent.
- Running sessions: all 500 here were asleep.
