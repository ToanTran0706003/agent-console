# M24 — Chống đơ đợt 2 (No-freeze round 2) Implementation Plan

The user reopened the speed side of M21 on 01/12/2026: a competing desktop app freezes too much, and Termplex must be
optimised to beat it. M21-T10b's 60-minute freeze soak missed five S-RS-11 budgets. The user accepted those misses on
30/11/2026 so that M21 could close, and has now taken that back. This milestone measures them again on the new machine,
finds what the window spends its time on under the freeze load, and fixes it one step at a time until the five budgets
hold and no other number is worse. It adds no feature, and it runs before M22 (the first release).

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Source:** the user, 01/12/2026 about 17:15, and the CEO's brief of 17:20 (dossier `work/no-freeze-round2-brief.md`).
The competing app is never named in this repo, and no number about it is written here.

**Goal:**
- **The five missed budgets hold** in the 60-minute freeze soak (table below).
- **Nothing else gets worse:** terminal p95, Send max and Switch max stay within their budgets, no IPC answer takes over
  2 s, no emit fails, and the 20-minute soak shows no growth that T10b did not show.
- **How:** less work per event in the window (lane U), and shorter waits in the core for `settings_get` and
  `sessions_list` (lane R). A budget is never raised and the load is never lowered.

**Budgets** (`docs/reviews/PERF.md` "M21 budgets", unchanged; T10b is the old machine, so only T01's own baseline judges
"not worse"):

| Statistic (harness key) | Budget | M21-T10b, 60 min, old machine |
|---|---:|---:|
| Composer keys at or over 16 ms (`composer.fraction`) | under 5% | 100% (300 of 300) |
| Streaming frame median, ms (`frames.median`) | 17 | 104.4 |
| Agent text p95, ms (`agent.p95`) | 50 | 94.0 |
| `settings_get` p95, ms | 100 | 554.4 |
| `sessions_list` p95, ms | 100 | 615.0 |
| Terminal key p95, ms (must stay) | 50 | 33.7 |
| Send max, ms (must stay) | 100 | 5.0 |
| Switch max, ms (must stay) | 300 | 160.1 |
| IPC answers over 2 s, failed emits (must stay) | 0, 0 | 0, 0 |

**Done criteria:**
- **T10:** `MODE=freeze MINUTES=60 CHECK=1 BASELINE=<T01 baseline.json> node tools/e2e-soak.mjs` on the final release
  build exits 0, with the harness and the judge unchanged since T01 (same SHA-256). Every number is at or under its
  budget and at or under the worst of the three T01 baseline runs. `MODE=soak MINUTES=20` shows no growth beyond T10b's.
- **Each fix** has a test that failed first for the stated reason, named with `S-RS-11`; `npm run check` is green and
  `node scripts/traceability.mjs --check` passes.
- **A budget that still misses** is written in PERF.md with its number, its idle floor (T01) and its cause, then goes to
  the user for a decision. It is never accepted silently, and never by raising the budget.

## Method

1. **Calibrate (T01).** Build main's release E2E app on this machine. Measure the idle floor of every budget statistic,
   then three 10-minute freeze soaks. A budget below its floor cannot be met by any code change, so it is found first.
2. **Profile (T02a, T02b).** A CPU profile of the window under the freeze load, 15–20 s, with the ten largest self-time
   costs and the share of the main thread that is busy (T02a). For the two IPC statistics, split the answer time into
   the window's own queue and the host's time, and probe the core alone under the same append load (T02b, lane R).
3. **Fix in small steps (T03–T09).** Each step takes one cost from T02a or T02b, has a test that fails first, and is measured
   against the same-hour baseline. A step that does not move its statistic by more than the spread of the three baseline
   runs is reverted, not merged.
4. **Verify (T10).** The 60-minute freeze soak and the 20-minute soak with the unchanged judge.

**One instrument.** Every number in this milestone comes from the same one:
- `tools/e2e-soak.mjs` is **not edited**. Its SHA-256 is written next to every result. A harness bug is its own task,
  proved by a test, and the three baseline runs are repeated after it.
- The load is `MODE=freeze CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`, the fake agent only, terminal GPU off, a release build
  with embedded assets, identifier `com.agentconsole.e2e`, CDP 9333, and its own fixture profile (M21-T10a, PERF.md).
- **Same hour.** Soaks drift with the time of day, so a build under test is compared with main in alternating runs
  (main, build, main, build), each from its own exe copy.
- **Window state.** Each run records `document.visibilityState`, `document.hasFocus()`, `devicePixelRatio` and the
  display's refresh rate before and after. A run whose window was not visible is invalid. This machine's display is
  144 Hz; the old one was probably 60 Hz (its light-load frame median was 16.7 ms, unverified), so a frame number from
  the old machine says nothing here.
- **Evidence.** The raw JSON of every run and its SHA-256 stay in the dossier. PERF.md carries the tables.
- **Process hygiene.** The wrapper starts the app itself, records the PID and its birth time, stops only that tree,
  and never prints a process command line.

## Machine and slots

This machine has 14 cores (20 threads), 15.6 GB of RAM and a 144 Hz display, and other agent sessions run on it.
A freeze soak runs ten fake agents, up to four terminals and a WebView (about 1.5 GB), so it takes an **exclusive slot**:
no gate, no other heavy job, a fresh `mem_ok.sh 8`, and the disk floors of the BOARD. Rust builds use
`CARGO_TARGET_DIR=D:/ac-targets/w1`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_RELEASE_DEBUG=0` and four jobs.

| Job | Machine time (estimate) |
|---|---|
| Cold release build of the app and the fake agent (T01) | 20–30 min |
| Seed the E2E profile (a release test build, once) | 10–15 min |
| Idle floor and one 3-minute light run | 10 min |
| Three baseline soaks, 10 min each plus start and stop | 40 min |
| Profile run (T02) | 15 min |
| One fix step: UI rebuild, then two alternating pairs of 3-minute runs | 25 min |
| Closing soaks (T10): 60 + 20 minutes and two builds | 100 min |

A UI-only step rebuilds only the app crate: the UI is embedded at compile time, the dependencies stay cached.

## Global Constraints

- AGENTS.md applies in full: test first and red by assertion (a compile or import error is not a red); exact names;
  `t()` with vi and en keys for any string; ts-rs for every IPC type; a FakeApi implementation for every new command;
  `ac-core` without tauri; `PathBuf` only.
- **No new dependency.** ARCHITECTURE §1 is unchanged. Node's own `node:module` `SourceMap` reads source maps.
- **No real CLI, no WSL, no SSH.** The fake agent only. The E2E identifier only: `%APPDATA%/com.agentconsole.app` is
  never touched, and the E2E app never runs against the user's data.
- **No visible change.** The open chat still shows streamed text within 50 ms, hidden work is deferred and never
  dropped, and nothing the user can see or hear changes. A step that cannot keep this stops and asks.
- **Never slower.** A step also measures the statistics it does not target; one that gets worse than the baseline's
  worst run is rejected.
- **One cost per step,** at most three files, and one commit each for the red test, the change and the PERF.md line.
- **Heavy jobs follow the BOARD rules:** a START line after `mem_ok.sh 8` and a disk check, an END line with the exit
  code and the raw log, at most two heavy jobs at once, none while a CEO gate runs.
- No competitor's name appears in the app, the README or the repo docs, and no number about a competitor.

## Review Focus

1. **The instrument did not move.** `tools/e2e-soak.mjs` has the same SHA-256 in every result; the judge and
   `FREEZE_LIMITS` are the same; each run states its window state, refresh rate and the hour it ran in.
2. **Every number is traceable.** A PERF.md figure comes from a raw JSON in the dossier, from this machine, and is
   compared only with a run of the same hour.
3. **Each fix is earned.** Its red test names a real cost from T02a or T02b, it moves the targeted statistic by more than
   the baseline spread, and no other statistic is worse.
4. **Deferred, never dropped.** When a session that was not visible becomes visible, its transcript, draft, unread
   count, needs-you state, notification and resync behaviour are exactly what they were (S-RS-1, S-UX-*, S-CH-*).
5. **Honest end.** A budget that misses is reported with its floor and cause, not hidden.

## Lanes and order

| Task | Lane | Goal | Depends | Flags |
|---|---|---|---|---|
| T00 | L | Docs: this plan, ROADMAP, the S-RS-11 note in SPEC, TRACEABILITY gap line | – | – |
| T01 | U | Release E2E build, E2E profile, idle floor, light run, three baseline soaks | T00, M20-T12 merged | slot |
| T02a | U | CPU profile of the window under the freeze load, ranked costs, messages and IPC calls per second | T01 | slot |
| T02b | R | Core probe (settings and session list under append load) and the IPC time split, host against window | probe: T00 merged; split: T01 and T02a's soak run | probe: heavy job; split: slot shared with T02a |
| T02c | U | The fake agent stamps its tool ids per replay: the load stops repeating ids that no real agent repeats | T02a's finding, CEO decision of 02/12 02:52 | cargo slot (about 3–5 min); D follows it |
| T03–T09 | U, R | Fix steps from T02a's and T02b's numbers, added to this plan one docs commit each | T02a, T02b, CEO OK | slot |
| T10 | U | Closing soaks: 60-minute freeze, 20-minute soak | fix steps | slot |
| T11 | L | Close: SPEC, TRACEABILITY, ROADMAP, PERF, IDEAS, M22-T03 note | T10 | – |

Lane U owns `ui/` and the instrument. Lane R owns `crates/` and `src-tauri/`: it measures `settings_get` and
`sessions_list` on the same instrument (the IPC queue, the database connection lock, event flooding), and adds its fix
tasks here in the same way. Both lanes read T01's baseline and fixtures; neither edits the other's files. A step that
must change both sides (R-a below) is one joint step with one owner and one review.

## Candidate causes (beliefs from reading the code, not proofs; T02a and T02b confirm or strike each)

1. **O(sessions) work for every session change.** `useSessions.upsert` copies the whole `byId` map
   (`ui/src/state/sessions.ts:72`), and whole-map subscribers redo O(N) work each time: `Sidebar.tsx` (`Object.values`,
   team counts, the sorted list), `StatusBar.tsx` (`sessionCounts`), `NeedsQueue.tsx` (`needsCount` on every render),
   and also `SplitView`, `DetailsPane` and `HostsSection`. The profile holds 500+ sessions, and ten streaming sessions
   change all the time.
2. **The open chat renders per event, not per frame.** `transcript-appended` appends row by row
   (`ui/src/state/wire.ts:87`, `ui/src/state/transcript.ts:234`); `Transcript.tsx` reads the whole item list.
3. **Work for sessions nobody looks at.** Deltas, rows and session changes of the nine hidden chats pass the same
   stores; `wire.ts` joins and publishes the drafts of every session each frame.
4. **Event delivery.** One window message per row, about 500 a second under the freeze load (an estimate: T10b made
   41 974 sends in an hour, each a turn of about 45 rows; IDEAS has one batched `transcript-appended` event). Each
   message is parsed and dispatched on the main thread.
5. **Terminals.** Three flooding terminals parse into xterm while hidden; flow control exists (M21-T04b) but the parse
   cost stays on the main thread.
6. **The probes' own cost.** `sessions_list` returns about 340 KB for 500 sessions, four times a second. Part of the
   budget by definition; a smaller answer is a lane R step.
7. **Garbage collection** from the copies in 1–3.

Lane R's candidates, from reading the core. `settings_get` is tiny and still has almost the same p95 as `sessions_list`,
so the cost is something both share, not the size of the answer:

8. **One database connection (R1).** `Db` is one `Arc<Mutex<Connection>>` (`crates/ac-core/src/db/mod.rs:17`) and
   std's mutex is not fair. Each agent event is one transaction under it (`sessions/mod.rs`, `append_event`), so a probe
   can wait behind up to ten appenders, and a WAL auto-checkpoint runs inside an appender's commit.
9. **CPU per call (R2).** `Settings::get` (`settings.rs:69`) decodes the whole `Settings` once per stored key;
   `Sessions::list` builds 500 rows.
10. **The app's main thread flooded by events (R3).** `src-tauri/src/bridge.rs` merges deltas and snapshots and flushes
    every 16 ms, but still sends one `app.emit` per event; requests and answers cross the same thread (candidate 4, seen
    from the core).
11. **Answer size (R4).** About 340 KB of JSON for `sessions_list`: serialisation in the core, the copy, the parse in the
    page (candidate 6).
12. **A preflight for each invoke (R5).** Each `invoke` is a cross-origin `fetch` with custom headers, so the browser
    first sends an OPTIONS preflight. Tauri's answer carries no `Access-Control-Max-Age`, so Chromium keeps it for only
    5 s. At four calls a second about one call in twenty then pays a second trip through the app's main thread, which
    is the rank of a p95. The handler is Tauri's, not ours: if T02b confirms it, the fix is the CEO's decision (an
    upstream patch, a patched pin, which is a dependency change, or nothing). Believed from a stub page, not yet seen
    in WebView2.

## Tasks

### Task M24-T00 (L): Docs

**Files:** `docs/plans/M24-no-freeze-2.md` (this file), `docs/plans/ROADMAP.md` (the M24 row, its section, M22's
dependency), `docs/product/SPEC.md` (§27 status and S-RS-11), `docs/product/TRACEABILITY.md` (the S-RS-11 gap line and
the regenerated table).

- [x] The plan is written and reviewed by the CEO. No code before its OK.
- [x] ROADMAP: the M24 row, the "M24 — Chống đơ đợt 2" section, M22 now depends on M24.
- [x] SPEC §27: a status note that S-RS-11 is reopened, and the S-RS-11 item names M24.
- [x] TRACEABILITY: the S-RS-11 accepted-gap line says it is reopened; `node scripts/traceability.mjs`, then `--check`.

> VERIFIED NOTE (01/12/2026, CEO APPROVED R1 21:10, review `work/reviews/m24-t00-review-r1.md`): approved at `bda3b72b` with one
> required line, F1, which T01 now carries (the frame distribution of each baseline run and the bimodality verdict, before any step
> targets frames). Later docs commits fold in W4's lane R text (T02b, candidates 8–12, steps R-a to R-g) and its precision fixes.
> Main `72dea7b6` (T12) is merged into the branch without a conflict. Docs only: no build or test ran for this task;
> `node scripts/traceability.mjs` and `--check` pass (323 requirements, 0 missing, 79 accepted gaps). Accepted gaps: T03–T09 stay a
> template until T02a and T02b give numbers; the candidate causes are beliefs from reading the code, and candidate 12 comes from a
> stub page, not from WebView2; the slot times are estimates.

### Task M24-T01 (U): Release build, idle floor and baseline on this machine

**Files:** `tools/e2e-profile.mjs` (new, `MODE=floor` and `MODE=frames`; T02a adds `MODE=profile`),
`docs/reviews/PERF.md` ("M24 baseline, this machine"). No product code.

**Depends:** T00 approved, M20-T12 merged (the build is main's), and an exclusive slot per job.

**Interfaces:** `node tools/e2e-profile.mjs --self-test` checks the pure parts (statistics, the frame distribution, the
profile aggregation of T02) without an app, as `tools/e2e-soak.mjs --self-test` does. `MODE=floor OUT=<json>
FAKE=<fake-agent.exe> FOLDER=<empty folder> LOG_DIR=<E2E logs>` needs the E2E app on CDP 9333, with no load.
`MODE=frames IN=<run.json>` reads a finished soak run offline and prints the frame distribution and the bimodality
verdict of the "Frame distribution" bullet below.

- [x] **Floor tool, test first.** `--self-test` fails for the stated reason (a missing statistic), then passes. *Done:* four red and green pairs, each red for its stated reason (`b4f9f19c`/`de1a58a9`, `c1835aad`/`c94d7560`, `9d3f7b62`/`b97edca8`, `f12fa795`/`d2702c81`), then `d523dd44`.
- [x] **Build** from main in a worktree: `npm --prefix ui ci`, `npm --prefix ui run build`, then
  `cargo build --release -p agent-console --features tauri/custom-protocol` with the E2E `TAURI_CONFIG` of PERF.md
  Method, and `cargo build --release -p ac-core --bin fake-agent`. Copy both exes to `D:/ac-targets/w1/exe-main/`.
  Record the SHA-256 of both exes and of `tools/e2e-soak.mjs`. *Done:* main `6de843cb`, 9.2 minutes, exit 0 (the first build, on `faddc4b7`, took 7.2); `agent-console.exe` `58F89ABE…BC82`, `fake-agent.exe` `CA13BFD1…F1F8` (and `2E9E3AF7…3132` after M24-T02c), `tools/e2e-soak.mjs` `D645E101…2CD298`; copies in `D:/ac-targets/w1/exe-main-6de843cb/`.
- [x] **E2E profile:** `perf_seed_app_data` (`crates/ac-core/tests/perf_budget.rs`) into the E2E identifier's data
  folder, with fixture folders for `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and the project folder. Check the session count and
  the 5 000-event transcript. *Done:* a pristine copy is restored before every run; each run records its start session count.
- [x] **Idle floor:** the app up, ten chats asleep, nothing streaming. rAF interval (n ≥ 600), 100 composer keys with the
  harness's Event Timing settings (threshold 16 ms, 8 ms granularity), 30 quiet-terminal echoes, `settings_get` and
  `sessions_list` (n ≥ 100 each), 10 Send clicks. Also `visibilityState`, focus, refresh rate. Written as a PERF.md
  table. A budget at or below its floor is flagged here, before any fix. *Done in three window modes (Hidden, Shown, Activated); the composer budget is flagged as below its platform floor (PERF.md).*
- [x] **Light run:** one 3-minute `MODE=freeze MINUTES=3 CHATS=3 TERMS=1` without `CHECK` (the M22-T03 light load), for
  context. *Done, with the load as designed (repeated tool ids); labelled "before" in PERF.md.*
- [x] **Baseline:** three 10-minute `MODE=freeze` soaks on the unchanged harness, one app start each, back to back in one
  slot, judged by `judge3.js`. `baseline.json` is `{ "runs": [run1, run2, run3] }`. The CEO's resource sampler
  (responding flag, working set, CPU every 2 s) runs beside each run if asked. *Done 02/12 04:49-05:21 on the unique-id fake agent (M24-T02c), the window activated, no observer; the judge reads the baseline valid and reports composer, agent text, `settings_get` and `sessions_list` missed.*
- [x] **Frame distribution (CEO F1).** The old machine's lesson of 27/11 was that `frames.median` is bimodal whatever the
  build (23–52 ms in some runs, 103–107 ms in others), so it was not a signal. For each baseline run, report the
  distribution of the rAF intervals the harness keeps in `raw.frames`: a histogram, p5, p25, p50, p75, p95 and p99, the
  two clusters of a 2-means split of the log intervals (their means and weights) and their separation (Ashman's D).
  Flag in PERF.md and on the BOARD whether `frames.median` is bimodal on this machine **before any fix step targets
  frames**. The budget and the statistic do not change without the user's word. *Done:* no run is bimodal, median sensitivity 0.10 to 0.12, run medians within 4%; the verdict was posted on the BOARD at 05:22, before any step targeted frames.
- [x] PERF.md "M24 baseline, this machine": the statistics of PERF.md's M21 table, the floor table, the frame
  distributions and their verdict, the hour of each run, the SHA-256 values and the spread (max − min) of each statistic. *Done (`docs/reviews/PERF.md`, "M24 baseline on this machine", with "The load changed" and the frame table).*

**Verify:** each run has `complete: true` and no errors, `node tools/e2e-soak.mjs --self-test` passes, the dossier holds
the raw files, and no owned process survives.

> VERIFIED NOTE (02/12/2026, W1; the CEO's review follows): the baseline is three clean 10-minute runs (04:49-05:21, the window activated, no observer)
> taken after the fake agent was changed to write unique tool ids (M24-T02c, CEO decision of 02:52); the runs under the old load stay in PERF.md
> as "before". Every run is `complete: true` with no errors, `node tools/e2e-soak.mjs --self-test` passes (SHA-256 `D645E101…2CD298`, byte-identical
> to main's), the three owned app trees stopped with no survivor after every run, and the dossier holds the raw files. The judge reads the
> baseline valid and four budgets missed: composer, agent text, `settings_get`, `sessions_list`. The frame distribution is unimodal in every run
> (median sensitivity 0.10 to 0.12), so the frame median may judge a step. Accepted gaps: the composer budget is below the platform's floor (a bare
> textarea outside React is 37% of keys at or over 16 ms in an activated window), which needs its own decision; the baseline is the unique-id load,
> not the old one, and the comparison columns of the old load carry my profile tool except the light run; `MODE=soak` does not set
> `AC_FAKE_STAMP`, so the 20-minute soak keeps its ids.

### Task M24-T02a (U): CPU profile and attribution

**Files:** `tools/e2e-profile.mjs` (`MODE=profile`), `docs/reviews/PERF.md` ("M24 profile"). No product code.

**Depends:** T01.

**Interfaces:** `MODE=profile AT=<s> SECONDS=<n> OUT=<json> [MAP_DIR=<ui/dist>]` attaches to the running E2E app during a
freeze soak, at second `AT`, in a gap between the harness's probe windows (about 30–200 s, 270–400 s and 490–600 s of a
10-minute run). The profile run is excluded from every baseline.

- [x] **Aggregation, test first.** `--self-test` feeds a small `Profiler` result and checks the self-time ranking, the
  merge by function and line, the busy share, and the no-op count of a message series.
  *Done: `tools/e2e-profile.mjs --self-test`, 34 cases at `d354dcd8`; red and green pairs `b660dffc`/`b90efab9` (the no-op share ignoring `updated_at`, the probe's overhead), `8cf22a08`/`1736eed0` (Tauri 2.12.6's callbacks Map and the ipc fetch), `9efa5835`/`c3fa51fa` (the changed fields), `0bfc0907`/`832c20bc` (fingerprints, counters saved first), `6266f2bc`/`d354dcd8` (batch sizes).*
- [x] **Profile build:** the same source as the baseline with source maps (`npm --prefix ui run build -- --sourcemap`),
  its own exe copy, never used for a judged run.
  *Done: `D:/ac-targets/w1/exe-prof-6de843cb/` (3.6 minutes, `agent-console.exe` `2641D83A…BEDBE`), the source maps in `ui/dist`, never used for a judged run.*
- [x] **Capture, 15–20 s:**
  - `Profiler` at a 200 µs sampling interval;
  - `Performance.getMetrics` before and after (task, script, layout and style-recalculation time);
  - a 4 ms timer's lateness (the main thread's queue);
  - `long-animation-frame` and `longtask` entries with their scripts;
  - **messages per second by event name** at the window (`session-changed`, `transcript-appended`, `assistant-delta`,
    …), and the share of them that are **no-ops**: a payload equal to the previous one for the same session or key;
  - **IPC calls per second by command**, with their durations, to find a request storm that the UI starts itself.
  *Done in two runs: 02/12 02:15 (a 10-minute soak, repeated ids; the message, IPC and channel tables were empty, a probe bug) and 04:43 (a 5-minute soak, unique ids, all tables filled; 690 events a second reach the window, 86% of the 296 `session-changed` change nothing).*
- [x] **Report:** the ten largest self-time costs, mapped to source files and lines, the share of the main thread that is
  busy, and the window's own share of the `settings_get` and `sessions_list` wait (T02b gives the host's share).
  *Done: PERF.md "M24 profile" (the ten costs with their source places, the busy share 100%, and the window's share of the IPC wait: its timer lateness p95 792 ms against W4's tail p95 898 ms).*
- [x] **Ranked list:** each cost matched to a candidate cause above, or added as a new one, with the expected effect.
  The CEO approves the list before any step is added.
  *Done and approved by the CEO (02/12 02:45); the steps it produced are T02c, T03a, T03b and T03c.*

> VERIFIED NOTE (02/12/2026, W1; the CEO's review follows): `tools/e2e-profile.mjs MODE=profile` ran against the E2E app during a freeze soak
> twice with its capture complete: 02:15 (a 10-minute soak, repeated tool ids) and 04:43 (a 5-minute soak, unique ids). `node tools/e2e-profile.mjs
> --self-test` passes (34 cases, every pure part and the probe on a stand-in with Tauri 2.12.6's shapes), and the probe was proved on a stub page in
> headless Chromium (events, channel messages, calls and answers counted as sent). The first run's message and IPC tables were empty because Tauri
> 2.12.6 defines `invoke` and `callbacks` read-only and delivers events through the callbacks Map (fixed test first); an attempt at 03:00 lost its CDP
> connection inside the harness's own probe window, so the tool now saves its counters before it stops the profiler and the retry captured in the gap.
> The ranked list was approved by the CEO (02:45). Accepted gaps: the profile is an observer (the probe costs 2.2% of one core, the profiler more);
> the sampler delivered one sample per 0.65 ms, not per 0.2 ms; the batch sizes are the window's processing times, a bound while the thread is busy;
> `(program)` native time (14% in the first profile, 22% in the second) is not attributed.

### Task M24-T02b (R): Core probe and the IPC time split

**Files:** `crates/ac-core/tests/perf_budget.rs` (one ignored test), `docs/reviews/PERF.md` ("M24 core probe and IPC
split"). No product code.

**Depends:** the core probe (M-R1) on T00 merged only: it builds its own temporary database and needs neither T01's
fixtures nor its baseline. The IPC split (M-R2) on T01 and on T02a's soak run. The probe is test-only, on its own branch
from main, and an ordinary heavy job.

- [x] **Core probe (M-R1).** An `#[ignore]` test `perf_reads_under_append_load`, run in release like the other probes:
  - 500 sessions in a file database (WAL, as in the app) with every settings block stored once before the run (the cost
    of candidate 9 grows with the number of stored keys, and a fresh database stores almost none), and ten appender
    threads, one per session, appending through `sessions.append_event` at `PERF_RATE` events a second in total (default
    500, the freeze load's order; 0 is unpaced);
  - two probe threads, one per command, each every 250 ms, because the soak calls both at once (`Promise.all`) and one
    thread would never make them compete for the database lock: `settings.get()`, and `sessions.list()` plus
    `serde_json::to_string`, as the commands do, for `PERF_SECONDS` (default 60);
  - it prints p50, p95 and max of each probe, the append rate reached and the longest single append (a checkpoint stall
    shows there), and the same with no load (the floor);
  - reading: a core p95 far under 100 ms under load strikes candidates 8 and 9 and moves lane R to candidate 10; a p95
    near or over 100 ms confirms them.
- [x] **IPC time split (M-R2).** During a freeze soak, a second CDP client enables the Network domain for 20 s and records
  `requestWillBeSent`, `responseReceived` and `loadingFinished` for every `settings_get` and `sessions_list` request.
  Tauri 2.12.6 sends each `invoke` as a `fetch` to its `ipc` protocol (`scripts/ipc-protocol.js` of the crate), so CDP sees
  it.
  - The harness never enables Network in its own windows. This client does, outside them, in a run that is excluded from
    every baseline.
  - The harness keeps durations only, so the capture runs its own probe in the page (both commands at once every
    250 ms, each request tagged with a header of its own) and aligns the clocks through `performance.timeOrigin`.
  - It also counts the OPTIONS preflights and their times (candidate 12).
  - Host time is the gap from request to response; the window's own time is the rest (the request leaving the page, then
    the continuation waiting for the main thread). Host time minus the core's time from the probe is the app main
    thread's queue.
  - It shares T02a's soak run in another time window (the profile at second 60, the Network capture at second 130), so
    the two observers never overlap.
  - If an invoke does not show in CDP, the fallback is one tracing line per command in a measurement build. That is a
    product change, and the CEO decides first.
- [x] **Event rate (M-R3).** The count of `app.emit` calls a second equals T02a's message count at the window unless
  "could not emit" appears in the log, so it needs no run of its own.

### Task M24-T02c (U): The fake agent writes unique tool ids

Added after T02a (CEO decision of 02/12 02:52, option 2 of the repeated tool ids).

**The cost it removes.** `docs/reviews/PERF.md`, "M24 profile", section "Why the rows render at every event". The freeze load replays one
recorded turn for every message of a chat (`AC_FAKE_LOOP`) with the same twenty tool ids (`freeze-tool-0` to `freeze-tool-19`) in every
turn. `groupIncremental` reads a repeated id as a link back to an earlier turn and groups the whole transcript again, so every row of
the open chat renders at every event: on the real `group.ts`, 0.1% of the earlier blocks are rebuilt per appended item with unique
ids and 100% with the load's. No real agent repeats a tool id (Claude's `toolu_…` and Codex's uuid-like ids in the recorded fixtures are
unique), so this cost belongs to the load's data and not to real use. In the profile: `TurnReceipt`, `ToolRunGroup`, most of `t()`,
`groupIncremental`, a part of `Tooltip` and of the commit, 20 to 30 points of the main thread.

**What changes.** `crates/ac-core/src/bin/fake_agent.rs` only (its unit tests are in the same file). Under `AC_FAKE_STAMP=1`, which the
harness already sets, each replay of the turn writes its own tool ids: `freeze-tool-3` becomes `freeze-tool-3-r<replay>` in
`tool_use.id`, in `tool_result.tool_use_id` and in `tool_result_meta[].id`, so a result still names the call it answers. Any other
message is written exactly as recorded. Only `fake_agent.rs` and `tools/e2e-soak.mjs` read `AC_FAKE_STAMP`, so no other test changes
meaning, and `tools/e2e-soak.mjs` stays byte-identical. The number, order and timing of the events of a turn do not change.

**Tests, each marked `// S-RS-11`, red first.** `stamp_gives_every_replay_its_own_tool_ids`, `stamp_keeps_a_result_paired_with_its_call`,
`stamp_tool_ids_changes_the_ids_and_nothing_else`.

**What it does to the numbers.** The runs taken before it, with the repeated ids (the light run and the profiled soak of 02/12), stay in
PERF.md as "before: repeated ids". The baseline D is taken after it, on the same app build (main `6de843cb`) with the new
`fake-agent.exe`, and T01's report states that the load changed, why, and both SHA-256 values.

**Commits.** `test(M24-T02c)` red, `feat(M24-T02c)`, `docs(M24-T02c)`.

- [x] Red: the three tests fail by assertion (`cargo test --release -p ac-core --bin fake-agent`): 02/12 03:49-03:52, exit 101, ids unchanged (`freeze-tool-3` against `-r5`, `-r0`, `-r2`); the three old stamp tests passed.
- [x] Green: the same command passes (6 of 6); `cargo build --release -p ac-core --bin fake-agent` (2 min 36 s); the new `fake-agent.exe` SHA-256 is `2E9E3AF7FF1F88C5F0B0D49E02A94ADDCDD25117D03022325457E38320BA3132` (before `CA13BFD1977DEADDD9A80E329533D6777FBC9796B947AA3B262CE4A657C3F1F8`). On a tiny fixture with three user messages the new binary writes `freeze-tool-1-r0`, `-r1`, `-r2` (call, result and meta matching each time) and the old one writes `freeze-tool-1` in all three.
- [x] PERF.md: "before: repeated ids" labels on the light run and the profile; T01's report says the load changed. *Done on the M24-T01 and M24-T02a branches (`docs/reviews/PERF.md`: "The load changed on 02/12" with the before and after table, and the light run labelled).*

> VERIFIED NOTE (02/12/2026, W1; the CEO's review and a FULL gate follow): red at `1617bf29` (the three new tests fail by assertion, exit 101), green at
> `09112987` (6 of 6; the release fake agent builds in 2 min 36 s). `fake-agent.exe` SHA-256 `2E9E3AF7FF1F88C5F0B0D49E02A94ADDCDD25117D03022325457E38320BA3132`
> (before `CA13BFD1…F1F8`). Proved on the real binaries with a tiny fixture and three user messages: the new one writes `freeze-tool-1-r0`, `-r1`, `-r2`
> (call, result and meta matching), the old one `freeze-tool-1` in all three. Only `fake_agent.rs` and `tools/e2e-soak.mjs` read `AC_FAKE_STAMP`, and the
> harness file is unchanged (SHA-256 `D645E101…2CD298`). TRACEABILITY regenerated (331 requirements, 0 missing, 84 accepted gaps; S-RS-11's accepted-gap
> line stays, because the budgets are not met). Accepted gaps: `MODE=soak` does not set `AC_FAKE_STAMP`, so its ids are unchanged (whether its fixture
> repeats them is open); the freeze load is now one a real agent could write, so its numbers are not comparable with the runs of the old load; the user
> hears about the change in the morning (CEO).

### Tasks M24-T03 to T09 (U, R): Fix steps

Added to this plan after T02a and T02b, as docs commits, one per step. Each step states:

- the cost it removes (a T02a or T02b row and its numbers), and the statistic it should move;
- its files (at most three) and its test names, each marked `// S-RS-11`;
- the sentence that no visible behaviour changes, with the invariants of Review Focus 4 it must keep;
- the measurement: a same-hour alternating comparison with main, and the 10-minute run if the 3-minute one is close;
- the commits: `test(M24-T0n)` red, the change, `docs(M24-T0n)` with its PERF.md line.

The CEO approves a step's paragraph before its code. A step that fails its measurement is reverted and written in PERF.md
as tried, with its numbers.

**Lane R candidates** (from reading the core; the order follows the numbers of T02a and T02b, not this list):

| Step | Cause | Change |
|---|---|---|
| R-a | 10 | One window message per flush: the bridge sends the ordered batch of a flush as one message and the window unpacks it in order. A joint step (`bridge.rs`, `wire.ts`, `tauri.ts`). |
| R-b | 8 | `settings_get` is answered from memory: the cache is filled at start and replaced under the lock in `set`, so a read never waits for the database. Today the only production writer of a user key outside the settings service is `Db::init` (`onboarding_done`, before the service exists); the step's test pins that, so a later direct SQL write is caught. |
| R-c | 8 | A second read-only connection for `sessions_list` (WAL allows parallel readers). |
| R-d | 8 | The WAL checkpoint leaves the append path. |
| R-e | 9 | `Settings::get` decodes once, not once per stored key. |
| R-f | 11 | A smaller `sessions_list`. A contract change, so the CEO decides first. |
| R-g | 12 | The preflight answer is cached longer. Tauri's handler, so an upstream patch or a patched pin (a dependency change): the CEO and the user decide first. |

R-b and R-c change concurrency: the settings cache is replaced under the same lock as the write, the read connection is
`query_only`, and tests use a `TempDir` and drop the Core before it.

#### Step M24-T03b (R), rank 1's core half: an unchanged session is announced once (CEO OK 02/12/2026 04:55)

- **Cost.** W1's counts retry (PERF.md "M24 event rate M-R3"): 296 `session-changed` a second reach the window and
  86% of them are identical to the one before for the same session, `updated_at` included. Each is one `app.emit`, one
  script evaluation in the page and the window's store work that W1's step 1a stops. The source, read in the core (a
  belief until the counter-by-name run): `SessionService::bell`. `ActivityTracker::on_bytes` reports a `Bell` for every
  output chunk that holds a BEL, the BEL that ends a ConPTY title (`ESC ] 0 ; title BEL`) included, and `bell` writes
  the row unread and makes a forced announcement each time, though the row was unread already. The soak's three
  terminals run an endless `for /L` loop in `cmd.exe`.
- **Change.** (a) `bell` reads the row first: an unread row gets no write and no announcement (the toast's `Ring` and
  `TerminalBell` path is separate and unchanged). (b) `SessionEvents::emit_session_changed`: a forced announcement equal in
  every field to the last one announced for that session is not sent; its time is kept, so a direct event still
  restarts the 30 s window of activity-only changes (S-GL-14). A card that differs in anything goes as today. The map of
  last announcements keeps one entry per session and loses it with the session's delete (as today).
- **Files.** `crates/ac-core/src/sessions/mod.rs`, `crates/ac-core/tests/session_changed_rate.rs`.
- **Tests** (`// S-RS-11`, red first): `an_unchanged_session_is_announced_once`,
  `a_bell_on_an_unread_session_writes_and_announces_nothing`, `a_changed_field_is_still_announced`.
- **No visible change**, except the one (1c) answers: the window already holds every card that is no longer sent. The
  consumers act on content: the notifier on a state transition, the ledger and the session store on the card, the
  keep-awake guard on the database. One consumer used the repeats as a clock: `SplitView.usePeeks` re-reads a pane 300 ms
  after a `session-changed`, so a split pane of a running shell terminal showed its new tail only because its title BEL
  came with the output.
- **Measurement.** W1's counts probe on a build of this branch: `session-changed` a second and its identical share; then
  the same-hour ABAB with 1a.
- **Order.** (1b) does not merge before (1c).

#### Step M24-T03c (U): a visible terminal pane re-reads its tail by itself (CEO condition on 1b, 02/12/2026 04:55)

- **Why.** After (1b) a shell terminal sends no event while it prints (it has no `transcript-appended`), so a split pane
  showing it would keep its old tail.
- **Change.** A visible pane of a running shell terminal re-reads its peek once a second, without an event; the timer
  stops when the pane leaves view or the session stops.
- **Test.** `a_visible_terminal_pane_rereads_its_tail_without_events`.
- **Owner.** Set by the CEO in the morning.

### Task M24-T03a (U): The window ignores a `session-changed` that changes nothing (step 1a of rank 1)

Added after T02a's counts retry (`docs/reviews/PERF.md`, "M24 profile"); the shape of rank 1 was decided by its numbers (CEO, 02/12 02:45
rule). Its core half is T03b (step 1b), and 1c keeps a split pane of a terminal fresh once 1b stops the bell storm.

**The cost it removes.** Of the 296 `session-changed` a second that reach the window under the freeze load, 86% are identical to the
previous one of the same session (`updated_at` included), 10% change only `last_seen_seq` and 4% change `state`. Each one runs
`useSessions.upsert`, which copies the whole 500-entry map and wakes every subscriber (the sidebar, the needs queue, the status bar, the
Announcer), and then React flushes. The handler chain is 7.0% of the main thread; the renders behind it are most of the 60.7% flush
share. The statistics that wait for that queue: `settings_get` p95, `sessions_list` p95, agent text p95 (and the frame median).

**The change.** `ui/src/state/sessions.ts` only, and its test file. `upsert(s)` returns at once, touching nothing (no new `byId`, no
subscriber woken, no entry for the replay), when the stored session of that id equals `s` field by field (a structural comparison of the
record and its nested objects). Any difference, `updated_at` and `last_seen_seq` included, goes through exactly as it does today. The
replay of a load in flight needs no entry for the skipped event: the store already holds that record, and the snapshot the core answers
with is read after it.

**Tests, each marked `// S-RS-11`, red first.** `an identical session-changed leaves the store untouched` (`byId` keeps its identity and a
subscriber is not called), `any changed field still replaces the session` (state, `updated_at`, `last_seen_seq`, a title, a nested
`context_usage.percent`, a nested worktree branch), `an identical session-changed while a load is in flight does not change what the load
ends with`.

**No visible behaviour changes.** The skipped record equals the stored one in every field, so nothing a component reads differs; only the
identity of `byId` does. Invariants it keeps (Review Focus 4): the resync and replay path of S-RS-1, the needs-you count, and the
Announcer (it announces transitions, and an identical event is none). `SplitView` listens to the event itself, not to the store, so 1a does
not touch its refresh; that is 1b's and 1c's concern.

**The measurement.** Same hour, alternating A B A B: main's release build against the branch's, each with the new fake agent, 3-minute
full-load runs, then one profile of the branch. The three baseline runs of T01 are the spread the change must beat. A step that does not move
the statistics by more than that spread is reverted and written in PERF.md as tried.

**The limit.** The 10% that change only `last_seen_seq` (the open session's marker) still pass; the host still sends and runs one script for
each identical announcement until T03b merges.

**Commits.** `test(M24-T03a)` red, `feat(M24-T03a)`, `docs(M24-T03a)` with its PERF.md line.

> ABAB NOTE (03/12/2026, batch 2 on this machine, CEO ruling 21:36; the kit judge's output is `work/m24/logs/judge-1203-2046.txt`): it covers steps
> 1a, 1c, 1b, `fix/state-applied-twice` and T04 together, and lives here because 1a merges first. Five cumulative release builds, each with the
> M24-T02c fake agent: A2 = main `7cf250af`; B2 = A2 + 1a; C2 = B2 + 1c; D2 = C2 + 1b; E2 = D2 + `fix/state-applied-twice` + T04. Three rounds of
> three minutes each (`MODE=freeze CHATS=10 TERMS=3 TOOLS=20 PACE_MS=0`), the window on the laptop panel, tag `1203-2046`, 20:46 to 21:36, every stop
> with no survivor; every run uses A2's fake agent, so the load is the same program for all five. The judge accepts 12 of 15 runs (A2 3, B2 2, C2 2, D2 3, E2 2); B2 round 3, C2 round 1 and E2 round 3 lost the window's focus.
> Batch 1 of 02/12 (tag `1202-2057`, a different monitor) is not pooled. Medians of the valid runs, in ms unless a unit is shown:
>
> | statistic (budget) | A2 | B2 | C2 | D2 | E2 |
> |---|---|---|---|---|---|
> | agent text p95 (50) | 62 | 41 | 43.5 | 55 | 27.5 |
> | terminal p95 (50) | 20.2 | 10.4 | 23.35 | 10.7 | 10.9 |
> | `settings_get` p95 (100) | 31.4 | 16.25 | 36.75 | 20.1 | 10.85 |
> | `sessions_list` p95 (100) | 37.5 | 17.5 | 42 | 24.1 | 14.45 |
> | frame median (17) | 6.7 | 6.9 | 6.9 | 6.9 | 6.9 |
> | composer fraction (0.05) | 0.911 | 0.956 | 0.944 | 0.956 | 0.989 |
> | send max (100) | 2.8 | 3.05 | 4.05 | 3 | 2.85 |
> | switch max (300) | 126.8 | 62.5 | 97.6 | 87.6 | 73.5 |
> | IPC over 2 s, failed emits (0) | 0 | 0 | 0 | 0 | 0 |
>
> What the judge says, by its own rule (a step must beat the spread of the first build's rounds): agent text p95 B2 BEATS (62 to 41, spread 14) and
> E2 BEATS (55 to 27.5, now under its 50 budget); terminal p95 D2 BEATS (23.35 to 10.7, spread 11.9); `settings_get` and `sessions_list` fall from
> 31.4 to 10.85 and from 37.5 to 14.45 but stay within the first build's spread (34.8 and 36), and every build is under their budget. Two flags the
> judge raises, kept here as they are: C2's terminal p95 is "slower than the previous build by more than the spread" (its two rounds read 34.6 and
> 12.1, against 11.8 or less in every round of B2, D2 and E2; both are under the 50 budget), and C2 and E2 are "worse than the first build's worst
> round" on the frame median (6.9 against 6.7 to 6.9 as printed). The CEO reads the frame flag as the panel's vsync floor, far under the 17 budget (a
> belief, not a measurement). The composer fraction is 0.9 to 1.0 on every build, A2 (main) included, so no step changed it; the CEO reads it as the
> known 16 ms platform floor (the T01 baseline NOTE), not a regression. Ruling: not worse than main on any statistic, merge the five (PM-08 done).
> The PERF.md table of these numbers belongs to T10's closing measurements.

### Task M24-T04 (R+U): One window message per bridge flush (R-a)

**Depends:** T02a/T02b measured; CEO approval of this paragraph before code. Compare only after T03a, T03c and
T03b merge. Merge that main into this branch and retain the paragraphs in order T03a, T03b, T04.

**Cost and target.** PERF.md "Ranked list for the CEO", rank 1, and "Update: the counts retry" (lines 1059–1069,
1113–1168): 690.1 window events/s, including 383.9 transcript rows/s; the unique-id profile spends 60.7% in React flushes.
The 16 ms windows contain median 11 events, p95 17, max 49 (these are window processing-time bins, not measured native
flush sizes). T03a/T03b remove redundant session announcements; the transcript messages remain. Remove the separate
script task / React scheduling boundary per delivered event, sharing one task per bridge flush. Expected: fewer window
messages and React flushes per delivered event; agent text p95 and settings_get/sessions_list p95 should fall. These
are hypotheses, not measured gains. The closed-loop load increases when the window speeds up ("How the load is driven").

**Files (three product files):** `crates/ac-core/src/events.rs`, `src-tauri/src/bridge.rs`, `ui/src/ipc/tauri.ts`.
`ui/src/bindings/WindowEvent.ts` is generated, never handwritten. UI tests: new `ui/src/ipc/tauri.batch.test.ts`;
Rust tests stay in bridge.rs. No dependency, command or user-facing string is added.

**Transport.** Name: `window-events`. Payload: an ordered array of `WindowEvent { name: String, payload:
serde_json::Value }`, defined in events.rs with Serialize and `#[derive(TS)]` / `#[ts(export)]`; the payload field has
`#[ts(type = "unknown")]`. Export through `cargo test -p ac-core --all-features export_bindings`. The bridge constructs
each entry from the existing CoreEvent::name()/payload(); this preserves every existing payload, including null.
TauriApi imports that generated envelope and narrows payloads at its existing typed registration boundary using
`EventPayload[E]` from api.ts; it declares no handwritten IPC envelope or payload union. EventPayload and Api.on() retain
their current signatures. WindowSink::send accepts the whole nonempty batch and TauriSink makes exactly one app.emit.
Both the timed flush and the immediate leading-edge path use it; an empty batch emits nothing.
`window-resync` remains a separate null event. Events outside this bridge (including ui-ping, window-visible,
pty-lost, app://quit-requested, open-session and terminal channels) retain their direct delivery.

**Order, failure and resync (S-RS-1).** Convert Queue::take's output without sorting, regrouping or another merge.
Already-merged deltas retain their exact slot before the row that ends the draft; snapshots retain the existing
move-to-end rule. One refused batch loses batch.len() logical events, plus everything pending when Queue::sent
calls drop_all, not one event and not the count of original delta tokens. Keep one `could not emit` warning per broken
streak and its dropped-event total: the soak's failed_emits still counts warning occurrences, not individual lost rows.
Keep MAX_PENDING, broken-state dropping, retry schedule, resync acknowledgement and wire.ts rereads unchanged.
The emit result only acknowledges transport acceptance, as today; it is not a receipt from each UI handler.

**Window dispatch.** One shared window-events listener per TauriApi instance, rather than one per Api.on subscription;
route entries sequentially in the received array order and handlers in registration order, synchronously in that callback.
Keep direct listen for events that do not come through the bridge. Retain synchronous cancellation flags: unsubscribe
immediately suppresses a handler even during a dispatch and before async listen resolves; unlisten once registration
settles, with no leaked listener on final cancellation or subscribe/unsubscribe overlap. A subscriber added during a
batch starts with later entries; snapshot the handlers for each entry and check cancellation before calling each.
Today on() calls handler without a catch, and installed @tauri-apps/api/event.js listen passes it through transformCallback:
a throw escapes that callback; subsequent separately delivered event callbacks are independent. Catch each subscriber's
throw in the batch, report it through window.reportError (preserving global error reporting/S-RS-21), and continue the
other subscribers and remaining entries. Never silently swallow it. No timer, microtask queue, rAF or flushSync is added;
React's normal batching shares the callback turn. wire.ts and FakeApi are unchanged.

**No visible behaviour changes.** Open-chat streamed text still arrives within 50 ms. When a hidden session is shown,
its transcript, draft, unread count, needs-you state, notification and resync behaviour stay exactly as before (Review
Focus 4); notifications remain outside transport batching. No row is dropped except on the existing resync path.
Queue flushing still uses FLUSH/EVENT_GAP at 16 ms and keeps the immediate quiet path. No added latency timer.
Out of scope: store selectors, hidden-session work, grouping, session-state fixes, terminal scheduling and budget changes.

**Tests (each new test carries `// S-RS-11`, plus S-RS-1 where relevant):**
- bridge module: `one_window_message_per_flush_preserves_event_order` (one transport call, ordered mixed rows/deltas/
  snapshots, merged delta in its slot); `refused_batch_counts_every_event_and_resyncs` (whole batch + pending lost,
  no stale send, existing retry and recovery); `quiet_flush_sends_one_message_without_waiting` (immediate path and
  empty-batch suppression). Keep all existing bridge tests and adapt TestWindow to record messages as well as entries.
- tauri.batch.test.ts: `one_batch_dispatches_in_order_in_one_callback` (multiple names/subscribers, one transport listener,
  synchronous delivery); `unsubscribe_stops_during_batch_and_pending_listen` (including last-off/new-on overlap);
  `throwing_handler_reports_error_and_does_not_stop_batch`; `resync_and_non_bridge_events_stay_direct`.

**Tools and measurement.** tools/e2e-soak.mjs is byte-identical: it uses invoke and logs, not these event subscriptions.
Keep its SHA-256 D645E101EAF1037AE95ABD168E00FD0C3E816C482733C9E0D198F3C4C12CD298.
Accepted diagnostic limit: tools/e2e-profile.mjs remains unchanged in this step; its message-name counts see
window-events, not the logical names inside it, so neither its event-name rates nor unchanged-session percentages are
comparable to pre-batch counts. It still sees other direct names. Message reduction alone is not an acceptance test;
use the unchanged soak for latency and the profile for React/main-thread costs. Updating that tool is a separate decision.
CEO measures ABAB against main after T03a/T03c/T03b, same hour/window/fake agent/load, initially 3 minutes per run;
repeat with 10-minute runs if close. Improvement must exceed baseline spread (settings p95 11.5 ms, sessions p95
14.4 ms, agent p95 21 ms), with no other statistic worse than the baseline's worst run, no answer over 2 s, no failed
emit, and preserved 50 ms open-chat text. Record closed-loop turns/s as context. CEO owns release builds and measurements.

**Alternatives.** Keep per-event delivery: minimal but retains the measured scheduling cost. Add a UI queue: rejected,
because rank 1 estimates 32 ms or more added to every event. Chosen: batch at the existing bridge flush, with no new wait.

**Commits and verification:**
- [x] `docs(M24-T04): the step paragraph`; CEO REVIEW M24-T04 paragraph: APPROVED before code.
- [x] `test(M24-T04): one message per flush` after `cargo test -p agent-console bridge` and focused UI tests fail by
  assertion for the stated transport/dispatch costs, not compilation/import errors.
- [x] `feat(M24-T04): send and dispatch one ordered batch per flush`; targeted Rust/UI tests green, generated bindings
  exported, cargo clippy -p agent-console and -p ac-core --all-targets -- -D warnings, cargo fmt --all -- --check,
  plus the common UI gate. All Cargo commands use the CXA target/env and all heavy work follows BOARD/memory slots.
- [x] CEO REVIEW code, then PARKED for CEO ABAB M24-T04: PASS. FAIL stops this step for the CEO's decision.
- [x] `docs(M24-T04)` copies the exact CEO ABAB numbers into PERF.md, closes the approved task/traceability, then READY.

> NOTE (r3, 06/12/2026, after the independent review): the one shared `window-events` listener could lose every batched
> event for the life of the window if its `listen` call was rejected, while the direct `ui-ping` kept the hang detector
> quiet. `TauriApi.on()` now catches the rejection, reports it with `window.reportError`, and retries the registration
> at most twice (after 250 ms and after 1000 ms, only while the listener is still wanted); after the third failure the
> next `on()` registers afresh. Accepted gap: events sent between a failed registration and its successful retry are
> lost; the stores do not re-read on recovery. Tests: `a_rejected_batch_listen_is_retried_and_events_arrive_after`,
> `a_batch_listen_that_fails_three_times_lets_the_next_on_register_again`, `no_retry_after_the_last_subscriber_left`.

### Task M24-T10 (U): Closing soaks

**Files:** `docs/reviews/PERF.md` ("M24 closing measurements"). No product code.

**Depends:** the fix steps merged, and a slot of about 100 minutes.

- [ ] Release build of the final main. The harness and the judge have the SHA-256 recorded in T01.
- [ ] `MODE=freeze MINUTES=60 CHECK=1 BASELINE=<T01 baseline.json>`, then `MODE=soak MINUTES=20` and one 3-minute
  `CHECK=1` run (the shape M22-T03 uses).
- [ ] PERF.md: the old machine's T10b, this machine's baseline and the final run in one table, with the refresh rate and
  the floors beside them.
- [ ] A budget that still misses: its number, floor and cause, and a HUMAN-NEEDED line for the user.

### Task M24-T11 (L): Close the milestone

- [ ] SPEC §27: S-RS-11 closed (or its new accepted gap, with the user's word); `docs/product/TRACEABILITY.md`: the old
  S-RS-11 accepted-gap line removed, the id covered by the step tests; the generator and its `--check` pass.
- [ ] ROADMAP ticks; M22-T03's NOTE of 30/11 replaced: under the freeze load the budgets now hold, so the 3-minute check
  is judged against them.
- [ ] `docs/ideas/IDEAS.md`: the "Speed | Profile the heavy freeze load" line is removed (done here).
- [ ] Follow-ups from the T04 review: "re-read after a recovered window-events listener" (the stores re-read what a lost
  window left stale), and an emitter-boundary test (one `emit("window-events")` call: names and order).
- [ ] `npm run check` is green.

## Appendix A: files other work also touches

| File or folder | Also touched by | Rule |
|---|---|---|
| `ui/src/state/{sessions,transcript,wire}.ts` | M20 tasks that read these stores | M24 steps stay small; whoever merges first wins, the other rebases |
| `ui/src/features/{sidebar,statusbar,needs}/*` | M20-T19, T20, T21 (look) | M24 changes selectors and memoisation only, not markup or styles |
| `ui/src/features/chat/Transcript.tsx` | M20 chat styling | the same |
| `ui/src/features/terminal/*` | M20-T26 (wheel zoom) | the same |
| `src-tauri/src/bridge.rs`, `crates/ac-core/src/{db/mod.rs,settings.rs,sessions/*}` | lane R only | lane U does not edit them |
| `ui/src/state/wire.ts`, `ui/src/ipc/tauri.ts` | R-a (the joint step), every M20 task that adds an event | append only; the first to merge wins |

## Appendix B: questions for the CEO (proposals in brackets)

1. **Numbering.** M24, with M22 depending on M24 in ROADMAP. [Yes.]
2. **Idle floor first.** If a budget sits at or below its floor on this machine, it goes to the user at once with the
   numbers, before any fix is spent on it. [Yes.]
3. **A new tool file.** `tools/e2e-profile.mjs` is added; `tools/e2e-soak.mjs` stays byte-identical. [Yes.]
4. **Slots.** The table above is the machine time I will ask for; builds and the seed test also need START lines. [OK?]
5. **Fix steps** are appended to this file by docs commits that you review before code, lane R's included. [Yes.]
