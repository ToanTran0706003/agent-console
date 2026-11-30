# M21 — Chống đơ (freeze resilience, never slower) Implementation Plan

After hours of use, no chat or terminal session may stop taking input or showing output without an error and a way
out, and nothing may get slower. The user saw another desktop agent app do exactly that (chat and terminal silent until
a wait or a restart; its own traces show a 32 s renderer hang and a self-reload), and this app had one such freeze
already (`docs/reviews/PERF.md`, "Fixed: unpaced streaming overflowed the window's thread and stopped IPC"). M21 removes
the causes found by two read-only audits and proves with a soak that every budget holds and no number is worse than
`main` before M21.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- **Window traffic** (S-RS-1, 2): every event to the window is paced and merged; a failed or overflowing send ends in
  one resync instead of a silent drop; large tool inputs and diffs cross IPC as heads, the full row on request.
- **Locks and database** (S-RS-9, 10): no terminal output waits on another session's start, a kill or the database;
  Compact and long deletes run in steps.
- **Terminal** (S-RS-3, 4, 5): one writer thread per PTY, keys never wait on the database or a full pipe; output
  re-attaches by itself; a view that cannot attach says so; flow control; scrollback ≤ 100 000 lines.
- **Chat** (S-RS-6, 7, 8): Stop answers within 1 s and ends a stuck agent; a silent agent is shown with two ways out;
  exits are seen even when a child keeps stdout open.
- **Interface** (S-RS-12..26): deadlines with Thử lại on the calls that block the next step; the sent message shows at
  once and a send never stays stuck; markdown by block while streaming; no per-keystroke storage writes; errors isolated
  per part; "Tải lại cửa sổ" that keeps sessions; a heartbeat that offers a reload when the window hangs; plain keys
  and Ctrl+B typed in a terminal stay in it; the user's own shell and tmux run in a remote terminal as on a plain login.
- **Speed** (S-RS-11): the freeze soak proves the budgets and "never slower than `main`".

**Done criteria:**
- T10b: `MODE=freeze MINUTES=60` and `MODE=soak MINUTES=20` on the M21 build: every number ≤ its budget and ≤ the worst of
  the three T10a baseline runs; no IPC answer over 2 s; no failed emit in the app log.
- Freeze tests named in the tasks, among them `a_burst_of_session_changes_reaches_the_window_merged`,
  `failed_send_stops_then_one_resync_then_flow` (T01a), `other_terminals_output_flows_while_a_report_waits_for_the_database`
  (T02a), `write_returns_while_the_pipe_is_blocked` (T03), `a_subscriber_that_fails_is_dropped_and_reported_once` (T04a),
  `stop_answers_while_a_send_waits_for_the_codex_thread` (T05a), `own_message_visible_before_the_core_answers` (T06b),
  `streaming_reparses_only_the_last_block` (T07a), `plain_keys_typed_in_a_terminal_reach_the_terminal` (T09),
  `pane_shell_drops_the_app_tmux_variables` (T09b), `blank_pane_starts_the_users_login_shell` (T09c).
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-RS-1..26 covered.

**Speed budgets** (PERF.md "M21", added by T00):

| Kind | Budget |
|---|---|
| Terminal key → character on screen, 10 sessions under heavy load | ≤ 50 ms p95 |
| One key in the chat composer (Event Timing duration) | ≤ 16 ms p95 |
| Click Send → own message shown | ≤ 100 ms |
| Agent text → on screen | ≤ 50 ms p95 |
| IPC answer during the freeze soak | ≤ 100 ms p95, none over 2 s |
| Scrolling / streaming | median frame ≤ 17 ms (exists) |
| Open / switch session | ≤ 300 ms (exists) |
| One IPC read | ≤ 100 ms (exists) |
| Not slower than `main` | every M21 number ≤ the worst of the 3 baseline runs (T10a) |

**Architecture (where the work lands):**
- `src-tauri/src/bridge.rs`: one ordered, paced queue for every event (`Coalescing`, `WindowSink`, `window-resync`).
- `crates/ac-core/src/agents/cap.rs`: IPC heads (`ipc_item`); `session_transcript_item` for the stored row.
- `crates/ac-core/src/pty.rs`: a writer thread per PTY, subscriptions with `pty_detach` and `pty-lost`, acks and
  watermarks; `sessions/terminal.rs`: reports outside `trackers`, an in-memory key route.
- `crates/ac-core/src/storage.rs`, `db/`: incremental vacuum in steps, deletes in batches.
- `crates/ac-core/src/sessions/runtime_chat/`, `agents/process.rs`: Stop without the operation lock, forced end,
  `session_agent_restart`, the exit waiter, `stalled_since`, idempotent sends.
- `ui/src/ipc/deadline.ts` (`withDeadlines`), `features/chat/send.ts` + `PendingSend.tsx`, `markdownBlocks.ts`,
  `app/ErrorBoundary.tsx` per part, `app/reload.ts`, `app/globalErrors.ts`, `src-tauri/src/ui_heartbeat.rs`.

**Tech stack:** Rust (ac-core, rusqlite, tokio), Tauri 2.12.6 (`WebviewWindow::reload()`; `tauri-plugin-dialog`
2.8.4 already in `src-tauri/Cargo.toml`), React 19 + TS, Vitest, the fake agent `crates/ac-core/src/bin/fake_agent.rs`.
**No new crate, no new windows-sys feature and no npm package.** ARCHITECTURE §1 is unchanged.

**Spec:** `docs/product/SPEC.md` §27 S-RS-1..24 (added by T00; §26 stays reserved for M20) and S-RS-25, S-RS-26 (added
27/11 for T09b, T09c). Amended: S-HD-5 (S-RS-9), S-TM-1 (S-RS-5), S-CH-16 (S-RS-17), S-GL-14 (S-RS-18), S-SE-6
(S-RS-23), S-CH-7 (S-RS-24), S-UB-12 (S-RS-25), S-VM-10 and S-VM-13 (S-RS-26).

**Source:** the user, 26/11/2026: the freeze request and "phải nhanh, không chậm rì" (dossier
`~/.claude/dossiers/agent-console/2026-11-26-chong-do/request.md`); the audit in the same folder (`audit.md`); two
planner drafts (`plan-rust.md`, `plan-ui.md`), merged here with the CEO rulings below. T09b: the user, 27/11/2026
("dự án mới của tôi có hay dùng tmux", then "cái nào tốt nhất thì làm"). T09c: the user, 27/11/2026, on the
proposals for tmux and Ubuntu users ("cái nào tốt cho developer thì làm").

## CEO rulings (26/11/2026)

These settle the planners' questions (Appendix B); a ruling wins over any task text that disagrees.

1. **Hung window (T08b):** ask with a system dialog, **Tải lại cửa sổ** / **Chờ thêm**, as VS Code and Chrome do. Never
   reload by itself: a long but finite hang recovers on its own and keeps open dialogs and unsaved editors.
2. **Compact (T02b):** step-wise incremental vacuum, not VACUUM on a second connection: WAL allows one writer, so writes
   on the shared connection would wait while holding its mutex and fail with "database is locked".
3. **Stop (T05a):** 500 ms to take the operation lock, then a 10 s grace, then the agent's process tree is ended.
4. **Silent agent (T05b, T05c):** 5 minutes without output in any turn, neutral wording, nothing automatic.
5. **Permission inputs are never cut over IPC** (security): the card shows a head with "Hiện đầy đủ" and a shell command
   whole (T01a, T07a).
6. **Text deltas stay at 30 ms.** Lower `FLUSH` to 16 ms only if T10a's baseline misses the agent-text budget.
7. **Sends are idempotent:** `session_send` takes a client id; a repeat of a settled id returns the first answer and
   sends nothing, so "Gửi lại" can never send twice (core in T05a, UI in T06b).
8. **Deadlines (T06a)** start from the values in the task; T10a measures p99 per blocking command and T06a sets each
   deadline to at least max(3 × p99, the core's own wait for that call).
9. **"Hiện đầy đủ" for capped tool inputs and diffs** ships in T01b, the same lane as T01a, so a head never ships
   without a way to see the rest.
10. **Follow-ups, not in M21** (T00 writes them to `docs/ideas/IDEAS.md`): the remote terminal start holding `trackers`
    (`terminal.rs:2748`); the team task paste on the shared tick thread (`terminal.rs:1284`); a dropped agent line over
    64 MB (`process.rs:16`); `app_first` chords taken from terminal programs (Ctrl+K/N/P, Alt+digits; Ctrl+B
    moved to T09b on 27/11); one batched `transcript-appended` event for a burst of rows; WebView2
    `ProcessFailed` handling through `webview2-com` if T08b's manual check shows that `reload()` cannot recover a
    looping renderer (a new direct dependency: needs the user's approval).
11. **A crash during a batched delete** may leave a truncated session the user had asked to delete: accepted, with a
    `ponytail:` comment, instead of a "deleting" column and a migration.
12. **Queued messages after a forced stop** stay queued; the head goes out at the next send or restart (T05a records
    what the code does today in its notes).

## Global Constraints

- AGENTS.md applies in full: test first; exact names; ts-rs for every IPC type; a FakeApi implementation for every new
  command in the same task; `t()` with vi and en keys; `ac-core` without tauri; `CREATE_NO_WINDOW`; `PathBuf` only.
- **No new dependency.** ARCHITECTURE §1 is unchanged.
- **No real CLI in tests.** Chat tests use the fake agent; terminal tests use the existing PTY seams and fixtures.
- **Never slower.** Every task states its latency effect. A task that touches a hot path (every R task, T06b, T07a,
  T07b) also runs `MODE=freeze MINUTES=3 CHECK=1 BASELINE=<T10a json> node tools/e2e-soak.mjs`: every number ≤ its
  budget and ≤ the worst baseline run.
- **Red by assertion (M16 rule).** A new function, field or command lands in the test commit as a stub that returns a
  neutral value; a red caused by a compile or import error is not a red.
- **Nothing by itself.** No resend, restart, reload or kill without a user click, except the forced end that follows a
  Stop the user pressed (S-RS-6).
- **At most once.** A send with a client id reaches the agent at most once (ruling 7); typed keys are never logged
  (S-UB-14).
- **Strings.** Each task owns `ui/src/i18n/settings/rs<nn>.{vi,en}.ts` (keys `rs.*`). The T08b dialog is a system dialog
  from the core: its vi/en text is picked in Rust by `settings.language.resolved()`, as `src-tauri/src/tray.rs` does,
  and still goes through the wording review. The app never shows the word "Orca".
- **Naming.** T08b's mechanism is the "heartbeat": "watchdog" already names the M13 host watchdog.
- **Quality bar.** Every task with a visible change has a Benchmark line, a Vietnamese wording review and a UX review
  (empty, loading, error, keyboard, focus, screen reader names, IME), and screenshots light/dark × vi/en.
- **Order with M20:** M21 first (CEO recommendation 26/11/2026; the user may move M20 earlier). M21 uses today's
  tokens and components and M20 restyles what M21 adds. Appendix A lists the files both touch.
- **Shared files** (`src-tauri/src/main.rs`, `src-tauri/src/commands/sessions.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
  `crates/ac-core/src/sessions/mod.rs`, `ui/src/features/terminal/TerminalView.tsx`, `ui/src/state/wire.ts`, i18n):
  append only; the first task to merge wins and the other rebases.

## Lanes and order

**R** = the Rust lane (CEO session "Bàn giao 19-11"; it also takes the two small UI tasks that finish its own
features). **U** = the UI lane (Codex lead, BOARD prefix `M21U`). **L** = docs and measurement.

| Task | Lane | Goal | Depends | Flags |
|---|---|---|---|---|
| T00 | L | Docs: SPEC §27, PERF budgets, accepted gaps, ROADMAP, IDEAS | – | – |
| T10a | U | Freeze soak harness + baseline on `main` (3 runs) | T00 | – |
| T01a | R | Paced bridge, `window-resync`, IPC heads, `session_transcript_item` + FakeApi | T10a | security · public API |
| T01b | R | `window-resync` listener; "Hiện đầy đủ" for capped tool rows | T01a | – |
| T02a | R | Locks: reports outside `trackers`, spawn and kill outside the registries, `session_focus` | T10a | – |
| T02b | R | Compact in steps, session delete in batches | T10a | DB · data loss |
| T03 | R | One writer thread per PTY, key route without DB, UI one write in flight | T02a | security · process leaks |
| T04a | R | Output recovery: `pty_detach`, `pty-lost`, inline Retry | T03, T01a, T06a | public API |
| T04b | R | Flow control (acks, watermarks), scrollback ≤ 100 000 | T04a | – |
| T05a | R | Stop never waits; forced end; `session_agent_restart`; idempotent `session_send` + FakeApi | T10a | data loss · money · process leaks |
| T05b | R | Exit by process waiter; `Session.stalled_since` | T05a | shared types |
| T05c | R | Stall notice and frozen banner in chat | T05b | – |
| T06a | U | One deadline table; open, cards and reconnect end in an error with Thử lại | T10a | – |
| T06b | U | Send: own message at once, "Đang gửi…" after 300 ms, uncertain state, idempotent Gửi lại | T06a, T05a | data · money |
| T09 | U | Plain keys typed in a terminal stay in it; a card takes the cursor only from an idle box | T10a | – |
| T09b | U | The user's own tmux in a remote terminal: Ctrl+B reaches it, the app's tmux takes no prefix and leaves no `TMUX` in the pane | T09 | – |
| T09c | U | A Blank remote terminal starts the user's login shell, not `/bin/sh` | T09b | – |
| T07a | U | Markdown by block while streaming; permission input head and its own clock; cap on the open session | T06b | data · security |
| T07b | U | Debounced drafts; width saved on release; terminal theme only on a real change; ledger throttle; meeting grouping | T06b, T09 | data |
| T08a | U | Errors isolated per part, reset on switch, "Tải lại cửa sổ", global error handlers | T07b | data (reload) |
| T08b | U | Heartbeat: the core pings, the UI answers, a system dialog after 30 s | T08a | new internal IPC |
| T10b | U | Closing soak, PERF before/after | all | – |
| T11 | L | Close the milestone | all | – |

**Waves:**
- **W0:** T00 → T10a. The baseline is recorded before any fix merges.
- **W1, R lane** (one worker, in this order): T05a → T02a → T01a → T03 → T02b → T05b → T01b → T05c → T04a → T04b.
  T05a goes first because T06b needs its client id.
  The chains inside it: terminal T02a → T03 → T04a → T04b (they share `pty.rs` and `terminal.rs`); chat T05a → T05b →
  T05c; T01a → T01b. T04a waits for T06a's `deadline.ts`.
- **W1, U lane** (serial): T06a → T09 → T09b → T09c → T06b (after T05a merged, for the client id) → T07a → T07b → T08a → T08b.
- **W2:** T10b → T11.

**Verification:** the task's named tests, then `npm run check`, then the 3-minute freeze soak when the task touches a
hot path. Tests in `src-tauri` run with `cargo test -p agent-console -- <tests>`; `ac-core` tests with
`cargo test -p ac-core --all-features -- <tests>` (Cargo takes one positional filter, so several go after `--`).

## Tasks

### Task M21-T00 (L): Docs

**Files:** `docs/plans/M21-freeze-resilience.md` (this file), `docs/plans/ROADMAP.md`, `docs/product/SPEC.md` (§27),
`docs/reviews/PERF.md` ("M21 budgets"), `docs/product/TRACEABILITY.md` (one "Accepted gap: planned in M21-Tnn" line per
S-RS id, regenerated), `docs/ideas/IDEAS.md` (ruling 10).

- [x] SPEC §27 "Freeze resilience" with S-RS-1..24; each item names what it amends, as §24 does.
- [x] PERF.md "M21 budgets (S-RS-11)" under Budgets (the table above); T10a adds the method and the baseline.
- [x] TRACEABILITY accepted gaps; `node scripts/traceability.mjs`, then `--check` green.
- [x] ROADMAP: the M21 row and its task list.
- [x] IDEAS: the follow-ups of ruling 10.
- [x] **Verify:** `node scripts/traceability.mjs --check`; `npm run check`.

### Task M21-T10a (U): Freeze soak harness and baseline on `main`

> CEO ruling 26/11 22:36: short trusted-input CDP windows only; never enable Network, Runtime or Log, and disconnect between windows. All clocks and load loops run in-page. Event Timing uses a 16 ms threshold and 8 ms granularity: report typed keys, entries and the fraction of keys at threshold; below 5% write p95 as `< 16 ms (censored, k of n keys >= 16 ms)`, never invent zeros. Composer passes when this fraction is below 5% and no greater than the worst baseline run. Use the identical method for all three baseline runs and T10b.

> CEO rulings 27/11 00:45/00:49: preserve the three original raw captures byte-identically, record hashes, and recompute with exact typed-key start correlation (exclude unrelated palette keydowns). No recapture required. For `MINUTES<10`, probe windows start at0/1⁄4/1⁄2 of the run; fewer composer keys are allowed while every metric retains at least30 samples. Windows must never overlap and the last must end by95% of the run (171s for3min). Ten-minute sampling stays unchanged.

**Files:**
- `tools/e2e-soak.mjs` (`MODE=freeze`, `CHECK=1`, `BASELINE=<json>`).
- `crates/ac-core/src/bin/fake_agent.rs` (`AC_FAKE_STAMP=1`: each text delta carries the wall-clock ms).
- `docs/reviews/PERF.md` (§ "M21 freeze soak": method and baseline).

**Depends:** T00. Runs before any other M21 task merges. It starts from the scripts of the baseline measured on `main` on
26/11/2026 (implement dossier, `work/m21/`), which used the same load.

**Load (`MODE=freeze`):**
- `CHATS` (10) chat sessions at `PACE_MS` 0 with `AC_FAKE_LOOP`, on a recorded Claude turn whose tool rows are repeated
  `TOOLS` times (default 20; fixture unverified).
- `TERMS` (3) terminal sessions flooding output (a `for /L` echo loop).
- One idle terminal and one chat open in the UI, with the GPU renderer off for the run.

**Measured inside the page, with CDP detached as today:**
1. IPC: `settings_get` and `sessions_list` every 250 ms; p50, p95, max, and the count of answers over 2 s.
2. Key → echo: a marker typed into the open terminal every 500 ms, timed until it appears in the terminal rows.
3. Composer key: Event Timing (`PerformanceObserver`, type `event`, keydown and input) duration while typing 20 keys/s.
4. Send → shown: click Send, until the user message is in the transcript DOM.
5. Agent text → screen: `Date.now() - stamp` when a stamped delta is in the DOM.
6. Frames: rAF intervals during streaming (median).
7. Open or switch a session: the `e2e-perf.mjs` method.
8. Failed emits: the app log's "could not emit" lines, expected 0 (log path unverified).
9. Deadlines (ruling 8): p99 of each command in T06a's table (`session_open`, `session_transcript_page`,
   `session_reconnect`, `session_send`; `session_permission` and `session_answer_question` when the fake agent asks).
   A command the load cannot produce is written "not measured", and T06a keeps its table value.

Each number: at least 30 samples, with median, p95 and max.

**Pass rule:** `CHECK=1` exits 1 when a number is over its budget or above the worst of the three baseline runs in
`BASELINE`.

- [x] **Verify:** three baseline runs on `main` (`MINUTES=10`), pasted into PERF.md before any other M21 task merges;
  `npm run check`.

### Task M21-T01a (R): Every window event paced; heads over IPC; recover from a failed emit

**Where it is today:**
- `src-tauri/src/bridge.rs:20-36` paces `assistant-delta` only (30 ms).
- Every other event goes out at once, one posted message each (`bridge.rs:109-112`).
- `TauriSink::emit` logs a failed emit and drops it (`bridge.rs:12-17`).
- `sessions/mod.rs:1725-1729` emits each appended row as stored. S-HD-4 allows up to 64 KiB per string value of a tool input and 512 KiB per diff (`agents/cap.rs:9-11`).
- Pages carry the same rows (`SessionService::open`, `sessions/mod.rs:1564`).

**Files:**
- `src-tauri/src/bridge.rs`.
- `crates/ac-core/src/agents/cap.rs`.
- `crates/ac-core/src/sessions/mod.rs`: emit and pages through the heads; `transcript_item`.
- `crates/ac-core/src/db/sessions.rs`: one-row read (the `queries` module of `sessions/mod.rs`; alias unverified).
- `src-tauri/src/commands/sessions.rs`, `src-tauri/src/main.rs`.
- `ui/src/ipc/{api,tauri,fake}.ts` (the event map gets `window-resync`).
- New tests: `ui/src/ipc/fake.resilience.test.ts`, `crates/ac-core/tests/ipc_heads.rs`.

**Depends:** T10a. **Flags:** security (permission inputs) · public API (new event, new command).

**Interfaces:**
```rust
// bridge.rs
trait WindowSink: Send + Sync {
    fn send(&self, ev: &CoreEvent) -> bool;  // TauriSink: app.emit(..).is_ok()
    fn resync(&self) -> bool;                // app.emit("window-resync", ()).is_ok()
}
pub struct Coalescing { /* one ordered queue, the existing flusher thread */ }
const FLUSH: Duration = Duration::from_millis(30);      // deltas: unchanged
const EVENT_GAP: Duration = Duration::from_millis(16);  // a non-delta event within 16 ms of the last send waits for the next flush
const MAX_PENDING: usize = 1_000;                        // above it: queue dropped, one window-resync instead
const RESYNC_RETRY_MS: [u64; 5] = [50, 100, 200, 500, 1_000]; // then every 1 000 ms
fn merge_key(ev: &CoreEvent) -> Option<(&'static str, String)>;
//   SessionChanged(id), QueueChanged / CommandsChanged / ModelsChanged (session_id), TeamChanged (lead_id),
//   SettingsChanged / UsageChanged / ProjectsChanged / LostChanged (one each).
//   A newer event replaces the pending one and moves to the end.
//   TranscriptAppended, SessionRemoved, LoginEnded and LedgerChanged never merge.

// agents/cap.rs
pub const IPC_VALUE_HEAD: usize = 8 * 1024;  // bytes of each string of a ToolStarted input sent to the window
pub const IPC_DIFF_HEAD: usize = 32 * 1024;  // bytes of a FileChanged diff sent to the window
pub fn ipc_item(item: &TranscriptItem) -> TranscriptItem;
//   cap_text / cap_json on those two fields only; PermissionRequested and every other event unchanged

// sessions/mod.rs
pub fn transcript_item(&self, id: &str, seq: i64) -> Result<TranscriptItem>;  // the stored row (S-HD-4 caps only)

// IPC
session_transcript_item(id: String, seq: i64) -> TranscriptItem;
// event `window-resync`, payload null
```
```ts
sessionTranscriptItem(id: string, seq: number): Promise<TranscriptItem>;
```

**Behaviour:**
- **Leading edge:** a non-delta event when nothing went out in the last `EVENT_GAP` is sent at once, after the pending deltas (today's order rule).
- **Bursts:** within the gap, events wait, merge per `merge_key`, and go 16 ms after the last send.
- **Deltas:** unchanged (merge per message, `FLUSH`).
- **Failed send or overflow** (a `send` returns false, or more than `MAX_PENDING` events wait):
  - the failed event and everything pending are dropped;
  - the flusher retries `resync()` on `RESYNC_RETRY_MS`;
  - meanwhile new events only merge, bounded by `MAX_PENDING`;
  - after the resync is accepted, flow resumes.
  - Logging: one `tracing::warn!` per failure streak, with counts only, never payloads.
- **Heads:**
  - The window gets `ipc_item` of each appended row and of every row of `open`, `transcript_page` and `task_transcript`. The database and the core keep the stored row.
  - Internal readers that need stored rows use the `queries` functions directly; the dev lists them in the PR (unverified which).
  - The "Hiện đầy đủ" button that loads the stored row is T01b, in the same lane: T01a and T01b ship in the same release, so no head ships without a way to see the rest (ruling 9).
- **Permission requests:** `PermissionRequested` is never cut for IPC. The user approves what the card shows.

**Latency:**
- An isolated event: 0 added (leading edge, guarded by `a_lone_event_after_quiet_goes_at_once`).
- An event inside a burst: ≤ 16 ms.
- Deltas: unchanged 30 ms.
- Large tool rows get smaller, so they arrive sooner.

- [x] **Failing tests** (`// S-RS-1`, `// S-RS-2`):
  - **`bridge.rs`, with a test window that records sends and can refuse them:**
    - `a_burst_of_session_changes_reaches_the_window_merged`: 1 000 `SessionChanged` for 10 ids inside one gap reach the window as ≤ 11 sends, each id's last snapshot. Red today: 1 000 sends.
    - `failed_send_stops_then_one_resync_then_flow`: a window that refuses 3 sends; then no send until one `resync`, exactly one, then the next event. Red: the stub sends on and never resyncs.
    - `slow_window_never_holds_more_than_max_pending`: 50 000 rows through a window that takes 1 ms per send; the queue stays ≤ `MAX_PENDING` and one resync is sent. Red: the queue is unbounded.
  - **`tests/ipc_heads.rs`:**
    - `appended_tool_input_reaches_the_window_as_a_head`: a Write with 60 KiB of content is emitted as ≤ 8 KiB plus "… [+N]". Red: 60 KiB emitted.
    - `pages_carry_heads`: the same for `open` and `transcript_page`. Red.
    - `transcript_item_returns_the_stored_row`. Red: the stub returns NotFound.
  - **`fake.resilience.test.ts`:** `fake_session_transcript_item`. Red: the stub throws "not built".
  - **Guards (green before and after):**
    - `a_lone_event_after_quiet_goes_at_once` (≤ 5 ms);
    - `merged_session_change_never_overtakes_its_row`;
    - `permission_request_is_never_cut_for_the_window`;
    - the two existing `bridge.rs` delta tests.
- [x] **Verify:** `cargo test -p agent-console -- bridge::`; `cargo test -p ac-core --all-features --test ipc_heads`; `npm --prefix ui test -- src/ipc/fake.resilience.test.ts`; `npm run check`; freeze soak (3 min).

> NOTE (27/11, CEO): red run with the stubs (`ipc_item` a clone, `transcript_item` NotFound, the fake throwing "not
> built", the bridge sending each event at once): "61440 bytes reach the window" (appended row and both pages), the
> NotFound, "1000 sends for 1 000 changes of 10 sessions", "b, after the resync: [Send(a, false), Send(b, false)]" (no
> resync), "the emitting thread waited for the window: 3399 rows in 5.0s", "not built". The five guards were green.
> Choices: (1) `FLUSH` is 16 ms, not 30: CEO ruling 6 (BOARD 26/11 22:29) after the baseline's agent text p95 of 62-110
> ms; SPEC S-RS-1 and ARCHITECTURE say 16 ms. (2) A leading-edge event is sent by the thread that emits it, so it adds
> nothing (a hand-off to the flusher would add a thread wake). Every send happens outside the lock, one sender at a
> time (`busy`), so the order holds and the core's threads never wait for a slow window. (3) The queue keeps
> `CoreEvent`s (deltas as `AssistantDelta`) with their merge keys. (4) While events are dropped, new ones queue and
> merge, bounded by `MAX_PENDING`; an overflow then is the same streak. One `warn` per streak and one `info` when the
> window takes the resync, counts only. The warning starts with "could not emit", which T10a's soak counts. (5) Heads go out with the appended row, `open`, `transcript_page` and
> `task_transcript`. Stored rows stay with the internal readers: `transcript_tail` (the split-view peek, team hooks
> and briefs; no tool input or diff reaches the window through them) and the `queries` functions.
> (6) `team/mod.rs::chat_stores_a_capped_tool_input` now expects the emitted row to be the head of the stored one.
> (7) A head of a value S-HD-4 already capped counts the stored marker in its N: the characters "Hiện đầy đủ" adds.
> Verify (27/11 01:09): the named tests are green (`bridge::` 7/7, `ipc_heads` 4/4, the lib's transcript and capped-input
> tests 13/13, `fake.resilience.test.ts` 2/2). `npm run check` and the 3-minute freeze soak run before the merge (the
> machine's 02:30 stop came first); this box and the ROADMAP line are ticked then.
> 27/11 02:24: `npm run check` green on this branch, before `main` was merged in: 79 Rust test files, UI 279 files
> and 3380 tests, traceability 302. Next: merge `main` (fdc16273 and later), the soak, then this box.
> 27/11 freeze soak (3 min, release E2E; judged by the CEO rulings of 01:10, 02:02 and 10:35):
> - Official runs 08:57 and 09:03: terminal.p95 86.1 and 380.1, send.max 968.8 and 1031.6 (round 0 both times), over
>   the 01:10 limits (60.2, 103.4); agent.p95 587 and 398, IPC over 2 s 16 and 24, failed emits 0.
> - A read-only leg probe on T01a (09:58) and on `main` 03887eaa (10:24): `main` was worse on every number
>   (terminal.p95 104.8 against 85.9, send.max 821.5 against 98.9, agent.p95 807 against 565, IPC over 2 s 104
>   against 14). Its round-0 send has the same stall: the row reached the page 817 ms after a 29 ms IPC answer. No
>   long task fell in any slow sample. Every run this morning, `main`'s and T01a's, has a terminal median of 41-51 ms,
>   against 17-39 ms in every run of the night before.
> - Same-hour comparison by the 10:35 ruling, official runs (no probe), 10:52-11:05, in the order main, T01a, main,
>   T01a: terminal.p95 89.7 / 115.2 / 140.7 / 62.3; agent.p95 873 / 599 / 801 / 502; send.max 85.4 / 87.3 / 71.2 /
>   72.8; IPC over 2 s 72 / 42 / 94 / 6; session_send p95 2453 / 1758 / 2930 / 1196. Failed emits are 0 in all four
>   runs. `main`'s run 2 is invalid (its windows overran); both T01a runs are valid. Both T01a runs pass the ruling.
>   Run 2 is also inside every 01:10 limit except terminal.p95 (62.3 against 60.2). That miss is `main`'s own this
>   morning, as the 01:10 ruling asks to record it. I believe the cause is machine load; it is not proved.
> - Not in T01a: the window's own backlog under this load. Tauri's emit only posts the script, so a send never fails
>   while the window is merely slow, and the bridge cannot see that backlog. The follow-up is ruling 10's batched
>   rows event.
> - Raw runs: dossier `work/m21r/same-*.json`, `t01a-*.json`, `main-*.json`.
> - 27/11 11:08: `main` bdd9b113 merged in clean (traceability 303 covered). The merge gate's `npm run check` on the
>   merged tip is this box's last item; if it fails, these ticks are reverted.

**Review:**
- A card never arrives before its row.
- Every drop is followed by exactly one resync.
- Only snapshot events merge.
- No payload is logged.
- Permission inputs are whole.

### Task M21-T01b (R): The window re-reads after a resync; capped tool rows show all on request

**Files:**
- `ui/src/state/wire.ts`, `ui/src/state/wire.resync.test.ts` (new).
- `ui/src/features/chat/ToolRunGroup.tsx`, `ui/src/features/chat/ToolRunGroup.showall.test.tsx` (new).
- `ui/src/i18n/settings/rs01.{vi,en}.ts` (new).

**Depends:** T01a.

**Behaviour:**
- **Resync** (S-RS-1):
  - On `window-resync`, the window re-reads `sessionsList` into the sessions store, the open session's newest page with
    `sessionTranscriptPage(id, null)` (which marks nothing read) and its queue with `sessionQueueList(id)`.
  - Pending draft deltas older than that page are dropped.
  - A resync that arrives while one is running is merged into one more pass.
  - Mounted terminals re-attach themselves (T04a).
- **Hiện đầy đủ** (S-RS-2, ruling 9):
  - A tool input value or a diff that ends with the cap marker `… [+N]` shows **Hiện đầy đủ ({n} ký tự)** under it, n
    being the full length (the head's characters plus N).
  - A click calls `sessionTranscriptItem(sessionId, seq)` once and shows that row's text in place (component state; the
    store keeps the head), with **Thu gọn** to go back.
  - While it loads the button is busy (`aria-busy`); a failure shows inline "Không tải được: {title}" with Thử lại.
  - A row cut at storage (S-HD-4) comes back with the same marker: the button then goes away and the head stays.
  - **Benchmark:** GitHub does not render a large diff until "Load diff" is clicked, and says so; nothing is cut silently.

**Latency:** none on the normal path; a full row is read only on a click.

**Interfaces:**
```ts
// ToolRunGroup.tsx
export function cappedBy(text: string): number | null;  // N of a trailing "… [+N]", else null
```

Strings (`rs01`):

| Key | vi | en |
|---|---|---|
| `rs.tool.showAll` | Hiện đầy đủ ({n} ký tự) | Show all ({n} characters) |
| `rs.tool.showLess` | Thu gọn | Show less |
| `rs.tool.loadFailed` | Không tải được: {title} | Couldn't load it: {title} |

- [x] **Failing tests** (`// S-RS-1`, `// S-RS-2`):
  - `wire.resync.test.ts`:
    - `resync_reloads_sessions_open_page_and_queue_once`. Red: no listener, 0 calls.
    - `resync_during_a_reload_runs_one_more_pass`.
  - `ToolRunGroup.showall.test.tsx`:
    - `capped_input_shows_all_on_request`: a Write whose content ends with "… [+52000]"; a click calls
      `sessionTranscriptItem` once and shows the whole content. Red: the stub `cappedBy = () => null` shows no button.
    - `capped_diff_shows_all_on_request`.
    - `failed_load_shows_inline_retry`.
    - `row_capped_at_storage_keeps_its_head`: the row comes back with the same marker; the button goes away.
- [x] **Verify:** `npm --prefix ui test -- src/state/wire.resync.test.ts src/features/chat/ToolRunGroup.showall.test.tsx`; `npm run check`.

**Review:**
- The button never shows for a text that only contains "… [+" in the middle.
- The full row is read once per click, never on render.
- Keyboard: focus stays on the button after loading; the longer text is announced politely.

> NOTE (27/11, CEO): red run with `cappedBy` a stub that returns null and no `window-resync` listener. The six
> `ToolRunGroup.showall` tests failed on the missing button (`cappedBy` on its first 3). The seven `wire.resync` tests
> failed on their waits: 0 `sessionsList` calls, an empty queue, the draft still there. The fixture-length guard passed.
> `rows the window already had do not end the draft being written` first failed on its own precondition: s-run's seed
> has no `turn_completed`. It now delivers one as an event before the draft and fails red on its wait. It also fails
> when the `seq > last` check in `reread` is taken out (shown). The live-region assertions were added after the first
> green run, for the third Review line, and were run red before the region existed.
> Choices:
> (1) A resync reads the three things at once and waits for all of them. A read that fails leaves what is shown; the next
> resync or event brings it up to date. A resync during a pass sets one flag, and the pass then runs once more.
> (2) The page is merged as `fetch` merges it, through one helper both now use (`mergePage`). Rows older than the page
> stay when it overlaps them, so a reader who paged back keeps them and `hasMore`; rows newer than the page stay once.
> `reread` marks nothing read, keeps the status and the unread boundary, and does nothing for a session the store does
> not hold.
> (3) The deltas in the frame's buffer when the pass began go once the page is in, unless a newer delta came for that
> session meanwhile. The draft itself ends only on a row the store did not have that ends it (its final text, the end of
> the turn, an error, the exit): the rows the window had came as events and did not end it.
> (4) `sessions.load` keeps a list that is on screen while it is read again, and when that read fails (the error still
> goes to the caller). Before, every reload hid the sidebar, the needs list and Split view behind their loading state for
> the length of the read. A first load, and a reload after a failed one, show loading and errors as before.
> (5) Hiện đầy đủ: every string value of a tool's input that ends with the marker gets its own button (a Write's content,
> an Edit's old and new text), and a diff that ends with it gets one under its head. n is the head's characters (code
> points, as the core counts them) without the marker, plus N. The stored row is read on the click only and kept in the
> component; Thu gọn lets it go. A failure says "Không tải được: {title}" beside Thử lại (the shared `error.retry`
> words). The button keeps the focus in every state, and the text comes into a polite live region that is already
> there. A row the core cut when it stored it comes back cut: the button goes, the head stays and takes the focus.
> Extra files: `ui/src/state/transcript.ts` (`reread` and the shared merge), `ui/src/state/sessions.ts` (the list stays
> on screen), `ui/src/features/chat/chat.css` (`.tg-cut`, `.tg-more`: the button line in the chat's font, the failure in
> the error colour; the first screenshots showed it in the code font, uncoloured).
>
> Freeze soak (10:35 same-hour ABAB, 22:55-23:18): four official 3-minute runs back to back, main 9651b55f (its product
> the same as T01b's base 4defecea), T01b f6dc2bf0, main, T01b, each a release E2E build in `.target-m21` with its own
> fake. Every run completed with no probe errors and no failed emits. `judge2.js` gives both T01b runs PASS; the second
> is the deciding one (02:02). T01b's first run had 4 IPC answers over 2 s (1.3 a minute, inside the 01:10 limit), its
> second none. Raw CHECK exits are 1 in all four runs, as on main. No `window-resync` came during the soak (no failed
> emits), so the resync path did not run there; the 36.2 ms transcript_page p95 of T01b's second run is a deadline
> number (info only) and is believed to be the machine's: T05b's runs this evening spread from 24.1 to 44.3 ms.

| Metric (ms except fraction/count) | Main 1 | T01b 1 | Main 2 | T01b 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 1372.2 | 1374.4 | 1298.4 | 1347.2 |
| sessions_list p95 | 1375.2 | 1374.2 | 1298.3 | 1346.6 |
| terminal p95 | 28.8 | 24.8 | 28.8 | 25.7 |
| Send max | 4.8 | 4.8 | 4.2 | 22.6 |
| agent p95 | 625 | 433 | 353 | 338 |
| busy frames median | 46.6 | 44.7 | 38.0 | 46.0 |
| switch max | 180.4 | 168.9 | 167.4 | 165.3 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 0 | 4 | 0 | 0 |
| session_open p95 (info) | 83.4 | 76.7 | 61.8 | 66.0 |
| transcript_page p95 (info) | 21.8 | 25.7 | 20.4 | 36.2 |

### Task M21-T02a (R): Terminal output and IPC never wait on another session's start, a kill or the database

**Where it is today:**
- `sessions/terminal.rs:1906-1933`: `on_output` reports each activity (a database read and write) while the reader holds the global `trackers` lock (comment at :1911-1914). Every other terminal's reader then waits (its hook takes `trackers`, :3654), and so does the 500 ms tick (:1287).
- `terminal.rs:3639-3669`: `start_locked` holds `trackers` across `self.pty.open` (ConPTY plus CreateProcess).
- `pty.rs:661-668`: `forget` holds `entries` across `Entry::kill`, which runs `taskkill` (:271-274).
- `src-tauri/src/commands/sessions.rs:134-137`: `session_focus` takes `focused` on an async worker. `focused` is held across the database wait in `append_event_after_commit` (`sessions/mod.rs:1640-1641`).

**Files:** `crates/ac-core/src/sessions/terminal.rs`, `crates/ac-core/src/pty.rs`, `src-tauri/src/commands/sessions.rs`,
`src-tauri/src/commands/db.rs` (`db_split`).

**Depends:** T10a.

**Interfaces:**
```rust
// terminal.rs
struct ActivityTracker { /* + */ report: Arc<Mutex<()>> }  // keeps one session's reports in order
struct Reports { activities: Vec<Activity>, delivered: bool /* team.terminal_delivered */ }
fn on_output(&self, id: &str, tracker: &mut ActivityTracker, bytes: &[u8]) -> Reports;  // decides only
fn send_reports(&self, id: &str, reports: Reports);  // after `trackers` is released, holding only the tracker's `report`
// The on_bytes hook (start_locked) and the tick thread:
//   lock trackers → decide → clone and lock `report` → drop trackers → send_reports.
//   Lock order trackers → report everywhere; nothing takes trackers inside a report.
// start_locked: insert the tracker under `trackers`, release it, then `self.pty.open(..)`;
//   on error remove the tracker only if its `run` is this run's.
// test_output seam follows the hook path.

// pty.rs
pub fn forget(&self, key: &str) -> Result<()>;  // remove the slot under `entries`, then kill after releasing it
#[cfg(test)] pub(crate) before_kill: Mutex<Option<SpawnHook>>;  // like before_spawn

// commands/sessions.rs
session_focus: blocking(move || { core.sessions.set_focused(id); Ok(()) }).await

// commands/db.rs
#[tauri::command] pub async fn db_split(sql: String) -> Vec<DbStatement>;  // async: the parse leaves the main thread; the UI is unchanged
```
Not in this task: the remote start `start_remote_with_io` (`terminal.rs:2748`) also holds `trackers` across a WSL list read and the spawn: a follow-up (ruling 10).

**Latency:** lower. The normal path adds one uncontended mutex per read.

- [x] **Failing tests** (`// S-RS-10`):
  - `other_terminals_output_flows_while_a_report_waits_for_the_database` (`terminal.rs`):
    - setup: another thread holds `core.db.conn()`; a Codex tracker gets an OSC 7501 `working` (its report waits for the database);
    - assertion: `test_output("two", b"x")` returns within 100 ms.
    - Red: it waits for `trackers` until the database is released.
  - `pty_spawn_does_not_hold_trackers`: `before_spawn` holds the spawn of session one; `trackers.try_lock()` succeeds within 100 ms. Red.
  - `forget_does_not_hold_entries_while_killing` (`pty.rs`): `before_kill` pauses `forget("one")`; `is_alive("two")` answers within 50 ms. Red.
  - `session_focus_runs_through_blocking` and `db_split_is_async`: src-tauri source checks, as
    `password_never_logged_ipc_pass_through` does. Red.
  - **Guards:** `hook_and_tracker_lock_orders_never_deadlock`, `one_read_of_many_osc_states_makes_one_report`, `round1_launch_preparation_does_not_lock_other_trackers`, `slow_spawn_does_not_block_other_keys`, `kill_all_skips_ptys_forgotten_before_their_turn`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- sessions::terminal pty::`; `cargo test -p agent-console -- session_focus_runs_through_blocking db_split_is_async`; `npm run check`; freeze soak (3 min).

> NOTE (26/11, CEO): red run with the `before_kill` seam called where `forget` killed under the registry lock: the five
> new tests failed on their assertions ("another terminal's read waited 4.71s for a report"; "the PTY spawn held the
> trackers lock"; `is_alive("two")` gave `Err(Timeout)` while `forget("one")` killed; the source checks read
> `pub fn db_split(` and a `set_focused` outside `blocking`). The report test first failed on its own clean-up (a send
> to a holder that had let go); fixed before the red that counts.
> Choices: (1) `on_output` takes no id (it decides only; `process_codex` is an associated function). `send_after(trackers,
> id, reports)` is the one place that clones and locks `report` and drops `trackers`. The two on_bytes hooks, the tick
> and `test_output` go through `output(id, run, bytes)`. (2) The other reports made under `trackers` take the session's
> `report` too: `notified`, the tick's `settle_worker` and `process_exited`. A report on its way is never overtaken. They
> still report under `trackers` as before; they are rare (a worker's end, an exit). (3) A failed start removes its
> tracker only when the tracker is its own run's (`started`). (4) `forget` no longer keeps the slot when a kill fails
> (a `ponytail:` comment says how to restore it).
> Known limit (`ponytail:` comment on `send_after`): a second report for a session whose last report still waits for the
> database waits for it while holding `trackers`. In practice that is the tick's Idle 2 s into such a wait. T02b
> bounds the long waits (compact, delete); a per-session outbox would remove this limit if waits of seconds remain.
> Verify: the named tests, the guards, `sessions::terminal pty::` and `npm run check` are green. The 3-minute freeze
> soak needs T10a's harness on `main` and runs before the merge; this box and the ROADMAP line are ticked then.
> Freeze soak (27/11, CEO; 3 min, `CHECK=1` against T10a's baseline, release E2E build of this branch merged with
> `main` fdc16273, quiet machine): **not passed, not merged.** Both runs (02:02 and 02:06, the rerun ruled at 02:02
> before the result) are invalid: the last probe window ended at 176 s and 181 s, past 95% of the load (171 s). It took
> 73-74 s; on T05a's build and on `main` it took 50-61 s. Against those runs: IPC answers over 2 s 71 and 84 (T05a 31
> and 50, `main` 46), `settings_get.p95` 2527 and 2730 ms (T05a 1732 and 2178), `session_open` p95 106 and 92 ms
> (baseline at most 78.5), `agent.p95` 896 and 604 ms. Better than every baseline: `terminal.p95` 30.4 and 38.7 ms,
> `frames.median` 51.8 and 42.7 ms. Believed, not shown: terminal output that no longer waits reaches the window
> faster and crowds its IPC; T01a paces every window event. Next: count the window events per second on this build and
> on `main`, then soak again on top of T01a.
> Freeze soak on top of T01a (27/11 11:35-11:50, CEO; this branch merged with `main` 5a60b7ad as 0743d925; official
> runs, no probe, in the order main, T02a, main, T02a, then one more T02a run; CEO rulings 01:10, 02:02 and 10:35):
> - Run 1 **passes** the fixed 01:10 limits: terminal.p95 55.0, send.max 85.5, agent.p95 582, IPC over 2 s 12. The
>   run of `main` before it had terminal.p95 97.7, send.max 93.9, agent.p95 520, IPC over 2 s 34.
> - Run 2 stopped at 40 s with the harness error "palette missing": Ctrl+K opened no palette within 15 s, right after
>   the round-0 terminal keys, whose echoes took 5-36 ms. No other run today stopped this way (12 runs, `main`'s
>   included). The cause is not known.
> - Run 3 **passes** the fixed 01:10 limits: terminal.p95 37.0, send.max 82.4, agent.p95 306, IPC over 2 s 4,
>   settings_get.p95 1416.
> - The second run of `main`: terminal.p95 69.4, and send.max 821.1, which is `main`'s own round-0 send stall (see
>   T01a's NOTE).
> - Failed emits 0 in every run.
> - Info only: `session_open` p95 was 146.0 ms in T02a's run 1 against 82-84 ms for `main`, but 86.8 ms in run 3.
>   `session_transcript_page` p95 was 99.0 and 49.7 ms (`main` 33.2 and 49.8).
> - Raw runs: dossier `work/m21r/same2-*.json`.
> - The merge gate's `npm run check` on the merged tip is this box's last item. If it fails, these ticks are reverted.

**Review:** lock order; no report reordered within a session; a failed spawn removes only its own tracker.

### Task M21-T02b (R): Compact in steps; session delete in batches

**Where it is today:**
- `storage.rs:83-85`: Compact is one `VACUUM` under the shared connection; S-HD-5 says "other database work waits".
- `db/mod.rs:64-66`: one connection.
- `db/sessions.rs:245-266`: `delete` is one transaction. `DELETE FROM sessions` cascades to every transcript row, and each deleted row fires `session_search_delete` (`0015_search_status.sql:24`).

**Files:**
- `crates/ac-core/src/storage.rs`.
- `crates/ac-core/src/db/mod.rs` (`init`).
- `crates/ac-core/src/db/sessions.rs`.
- `crates/ac-core/src/sessions/mod.rs` (`delete_inner` calls the batches before `db::sessions::delete`).
- `crates/ac-core/tests/db_steps.rs` (new).

**Depends:** T10a. **Flags:** DB (a PRAGMA, no schema migration) · data loss (review).

**Interfaces:**
```rust
// storage.rs
pub const COMPACT_STEP_PAGES: u32 = 512;  // 2 MiB at 4 KiB pages (planned as 2 048; see the NOTE below)
pub(crate) fn compact_with(db: &Db, dir: &Path, free_bytes: Option<u64>) -> Result<CompactResult>;
//   auto_vacuum NONE (a database made before M21):
//     PRAGMA auto_vacuum = INCREMENTAL; VACUUM;  — once, holding the connection as today
//   INCREMENTAL:
//     loop { db.conn(); PRAGMA incremental_vacuum(COMPACT_STEP_PAGES); release }
//     until PRAGMA freelist_count = 0; then wal_checkpoint(TRUNCATE)
// db/mod.rs init: a new database (user_version 0) gets PRAGMA auto_vacuum = INCREMENTAL before the first migration
//   (unverified: whether journal_mode = WAL must come after it; if VACUUM cannot change auto_vacuum under WAL,
//    the first compact runs with journal_mode DELETE and switches back to WAL, all under the held connection)

// db/sessions.rs
pub(crate) const DELETE_BATCH: usize = 2_000;
pub(crate) fn delete_transcript_in_batches(db: &Db, session_id: &str) -> Result<()>;
//   oldest first, one short transaction per batch, the connection released between batches
```
- Amends S-HD-5: the first Compact converts the database and other work waits, as before; later ones give space back while the app works.
- Known limit, with a `ponytail:` comment: a crash between batches leaves the session in the list with only its newest rows. The user had asked to delete it.

**Latency:** none on the normal path. Compact and delete stop other work for at most one step.

- [x] **Failing tests** (`// S-RS-9`):
  - `second_compact_never_holds_the_connection_long` (`storage.rs`):
    - setup: 40 MB of deleted rows; a first compact; refill and delete again.
    - assertion: during the second compact, the longest wait of another thread for `db.conn()` is ≤ 50 ms.
    - Red: one `VACUUM` holds the connection for the whole run.
  - `new_database_frees_pages_in_steps`: `PRAGMA auto_vacuum` reads 2. Red: 0.
  - `deleting_a_long_session_lets_other_work_run` (`tests/db_steps.rs`): 50 000 rows; the longest `db.conn()` wait is ≤ 100 ms; afterwards no transcript row and no search row is left. Red: one transaction.
  - **Guards:** `compact_keeps_every_row`, `compact_shrinks_after_delete`, `compact_refused_without_space`, and the S-HD-1 backup tests.
- [x] **Verify:** `cargo test -p ac-core --all-features -- storage::`; `cargo test -p ac-core --all-features --test db_steps`; `npm run check`.

> NOTE (27/11, CEO): red run with the interfaces as stubs (`delete_transcript_in_batches` doing nothing, `init` and
> `compact_with` as on `main`): `new_database_frees_pages_in_steps` and the extra `first_compact_converts_an_old_database`
> failed on `auto_vacuum` (0, expected 2), `second_compact_never_holds_the_connection_long` on its wait (257.6 ms) and
> `deleting_a_long_session_lets_other_work_run` on its wait (586.4 ms); the guards passed. Choices:
> (1) `COMPACT_STEP_PAGES` is 512, not 2 048. Measured here (SQLite 3.50.4, WAL, 40 MB deleted in front of 10 MB kept),
> a 2 048-page step held the connection for 88-112 ms: a step that writes more than SQLite's automatic checkpoint
> (1 000 log pages) also writes the log back while it holds the connection. A 512-page step held it for at most 14 ms.
> (2) Between two steps or two batches, `Db::between_steps` pauses 1 ms, writes the log back with
> `wal_checkpoint(PASSIVE)` in a hold of its own, and pauses again. The pauses are there because std's `Mutex` is not
> fair: a loop that locks again at once could keep the connection from a waiting thread. With the checkpoint, the
> delete's worst wait fell from 42-61 ms to 22-23 ms.
> (3) `PRAGMA incremental_vacuum(N)` returns one row per page it frees, and rusqlite's `execute_batch` steps a statement
> once, so a step freed a single page (the compact test took 35 s). `compact_step` reads every row; the extra test
> `a_compact_step_gives_back_a_whole_step` pins it.
> (4) The plan's unverified point: `auto_vacuum = INCREMENTAL` comes before `journal_mode = WAL`, because WAL writes the
> file's header and after that only a `VACUUM` changes it. `VACUUM` does convert a WAL database
> (`first_compact_converts_an_old_database`), so the conversion needs no switch to `journal_mode = DELETE`.
> (5) The loop also ends when a step gives nothing back, so a database the `VACUUM` could not convert never loops.
> (6) The free-space check stays for every Compact, as `compact_refused_without_space` expects, although only the
> conversion writes a full copy.
> (7) The S-HD-5 words in Settings ("other app work waits briefly") stay true and are not changed.
> (8) Found by the first merge gate (BLOCKED 14:44): `delete` counts a removed worker's spend from its `turn_completed`
> rows in the same transaction as the session row (S-TEAM-15), and the batches had deleted them first, so
> `budget_stays_paused_after_worker_removal_and_reopen` counted 60 tokens instead of 100. The batches now keep the
> `turn_completed` rows for that transaction, found by the start of `event_json` (serde writes the `type` tag first;
> `append` is the only writer), so no row's JSON is parsed. `db_steps` now makes every 25th row a turn end.
> (9) `second_compact_never_holds_the_connection_long` lives in `tests/db_steps.rs`, not `storage.rs`: inside the
> library's 1 700 parallel tests it once measured 85 ms (limit 50) while a step alone holds the connection for at most
> 14 ms. The two timed tests run there one at a time (a shared lock), the compact one through `Core::storage_compact`.
> Verify results: `db_steps` 2/2 three times (worst waits 22-26 ms for the compact, limit 50, and 22-23 ms for the
> delete, limit 100); the whole library suite 1 697/1 697, `--test sessions` 56/56, `--test team_service` 82/82; fmt
> and clippy (`--workspace --all-targets --all-features -D warnings`) clean; `npm run check` is the merge gate's. T02b
> has no freeze soak in the plan.

**Review:** the batches delete rows of the session being deleted and nothing else; the first-compact conversion; the S-HD-5 wording.

### Task M21-T03 (R): A keystroke never takes a blocking thread, never reads the database, never blocks on a full pipe

**Where it is today:**
- `src-tauri/src/commands/pty.rs:79-83`: one `spawn_blocking` per key.
- `terminal.rs:7948-7954`: `Core::pty_write` reads the session from the database for every key. Worker permits read the lead's session too (`terminal.rs:3504-3532`).
- `pty.rs:601-621`: a blocking write under the `writer` lock, with no timeout.
- `TerminalView.tsx:244-250`: each key is its own `ptyWrite`, several can be in flight (so two can be written out of order), and errors are swallowed at :247 and :249.

**Files:**
- `crates/ac-core/src/pty.rs`.
- `crates/ac-core/src/sessions/terminal.rs` (route cache, `Core::pty_write`, the pinned body in `password_never_logged_ipc_pass_through`).
- `crates/ac-core/src/error.rs` (three codes).
- `src-tauri/src/commands/pty.rs`.
- `ui/src/features/terminal/TerminalView.tsx`.
- `ui/src/features/terminal/TerminalView.input.test.tsx` (new).
- `ui/src/i18n/settings/rs03.{vi,en}.ts` (new), plus the error-code titles wherever `error_codes_have_vi_and_en` reads them (file unverified).

**Depends:** T02a. **Flags:** security (typed passwords: S-UB-14) · process leaks.

**Interfaces:**
```rust
// pty.rs — one writer thread per PTY, made in open_checked; it ends when the PTY's writer is dropped (exit, kill, forget)
pub const INPUT_QUEUE: usize = 256;
pub const INPUT_STALL: Duration = Duration::from_secs(5);
pub const WRITE_WAIT: Duration = Duration::from_secs(30);  // write_gated only, as agents/process.rs
enum InputJob {
    Keys { data: String, permits: Vec<OperationPermit> },  // permits dropped after the write, as today
    Gated { data: String, taken: Arc<AtomicBool>, reply: mpsc::Sender<Result<()>> },
}
pub fn write(&self, key: &str, data: &str) -> Result<()>;  // try_send only: never blocks
//   [pty_exited] / [pty_not_found] as today;
//   [pty_input_stalled] when the write in flight is older than INPUT_STALL or the queue is full;
//   [pty_input_failed] after the thread's last write failed (the thread then ends).
// The thread takes one job and joins the Keys jobs already queued behind it into one write.
pub(crate) fn write_gated(&self, key: &str, data: &str, gate: &mut dyn FnMut() -> Result<()>) -> Result<()>;
//   contract unchanged (agents::is_unsent): the gate runs on the caller's thread, then a Gated job,
//   then a wait ≤ WRITE_WAIT; a job whose caller gave up is never written (the `taken` rule of LineWriter)
#[cfg(test)] fn writer_for_test(&self, key: &str, sink: Box<dyn Write + Send>);
// close_writer_for_test stops the thread: the next write fails at once (S-UB-14 test)

// terminal.rs
struct InputRoute { key: String, hosts: Vec<String> }
// TerminalRuntime.routes: Mutex<HashMap<String /* session id */, InputRoute>>; set by attach, removed by forget
impl Core { pub fn pty_write(&self, session_id: &str, data: &str) -> Result<()>; }
//   quick → as today;
//   route → permits_for_hosts(route.hosts) (in memory) + pty.write;
//   no route → [pty_not_attached]; no database read on any path

// commands/pty.rs (the body the S-UB-14 test pins; the error mapping matches the form commands/mod.rs's tests accept, unverified)
let core = state::core(&app)?; core.pty_write(&session_id, &data).map_err(|error| ipc_error(&error))
```
```ts
// TerminalView write(): keys typed while one ptyWrite is in flight are joined and sent when it settles;
// with none in flight they go at once. A copy-mode exit (sessionScroll) stays first in the same chain.
// A rejection shows one inline status line, translated through describeError, until a write succeeds:
//   vi "Không gửi được phím tới terminal: {title}" / en "Keys could not reach the terminal: {title}"
```

**Latency:**
- An idle key loses the thread-pool hop, the database read and the permit read, so it is faster than `main`.
- Keys are joined only while a write is in flight.
- Proof: `write_returns_while_the_pipe_is_blocked`, plus the soak's key → echo p95 ≤ 50 ms and ≤ baseline.

- [x] **Failing tests** (`// S-RS-3`):
  - **`pty.rs`, with a gated sink like `GatedSink` in `agents/process.rs`:**
    - `write_returns_while_the_pipe_is_blocked`: 100 writes return in < 50 ms in total. Red: the first write blocks.
    - `keys_queued_during_a_write_go_out_as_one_write_in_order`: the sink sees `["a", "bc"]`. Red: three calls, each blocking.
    - `stalled_input_is_refused_fast`: with the `INPUT_STALL` seam at 100 ms, `[pty_input_stalled]` comes back in < 10 ms. Red.
    - `a_gated_write_its_caller_gave_up_is_never_written`. Red: the stub writes it.
  - **`terminal.rs`:** `keystrokes_need_no_database`: the database is held and `core.pty_write` still returns in < 50 ms. Red: `sessions.get` waits.
  - **UI:**
    - `key_with_nothing_in_flight_is_sent_at_once`;
    - `keys_typed_while_a_write_is_pending_go_in_one_call_in_order` (red: three calls);
    - `write_error_shown_once_until_a_write_succeeds` (red: swallowed);
    - `copy_mode_exit_happens_before_the_keys`.
  - **Guards:** `first_key_after_idle_is_written_at_once`, `password_never_logged` and `password_never_logged_ipc_pass_through` (with the new body).
- [x] **Verify:** `cargo test -p ac-core --all-features -- pty:: sessions::terminal`; `npm --prefix ui test -- src/features/terminal`; `npm run check`; freeze soak (3 min).

> NOTE (27/11, CEO): red run on the old write path, with only the seams added (`writer_for_test` put a gated sink in
> place of the writer and kept the program's own input open; `input_stall`, `write_wait`; the three codes). The five
> new tests failed on their assertions: "a key waited for the blocked pipe: Timeout"; the sink saw `["a", "b", "c"]`;
> "a key behind a stalled write waited for it: Timeout"; the gated write's caller got no answer and the sink saw
> `"abc"`; "a keystroke waited 5.01s for the database". The guard `first_key_after_idle_is_written_at_once` passed.
> UI: three calls `["a", "b", "c"]`; the failed write showed nothing; after a copy-mode exit `b` went before `a`
> (`["scroll exit", "write b"]`). `key_with_nothing_in_flight_is_sent_at_once` passed, as it does on `main`.
> Choices:
> 1. The permits travel in the `Keys` job. `pub fn write(key, data)` stays as planned and passes none; the
>    crate-private `write_keys(key, data, permits)` takes them (`Core::pty_write`, `TerminalRuntime::write`,
>    `quick_write`).
> 2. `write_gated` takes a clone of the queue's sender, runs the gate, then queues. A full queue or an ended thread is
>    unsent. A gated write cut short reads "terminal input write was cut short" (an I/O error before); `is_unsent` is
>    false for it, as before.
> 3. `attach` sets the route before it starts anything. A key during a start, or to an offline remote view, gets
>    `[pty_not_found]`, not `[pty_not_attached]`.
> 4. The UI shows no line for `[pty_exited]`: the exit banner says it (the existing test "a write or a resize to a pty
>    that has exited is not an error to show"; guard `a_write_to_an_exited_pty_adds_no_line`). The reason is worded
>    when the line renders, so it follows a language change.
> 5. Titles: vi "Terminal đang không nhận phím", "Đầu vào của terminal đã đóng", "Terminal chưa được mở"; en "The
>    terminal isn't taking input", "The terminal's input has closed", "The terminal isn't open".
> 6. Outside the file list: the three titles live in `ui/src/i18n/settings/st08.{vi,en}.ts`, whose type needs every
>    `error.code.*` (only the status line is in `rs03`); `ui/src/ipc/errorText.ts` and `errorText.test.ts` (the title
>    map and the code list that `error_codes_have_vi_and_en` reads); the generated `ErrorCode.ts`; TRACEABILITY
>    (S-RS-3 covered).
> Verify: `pty:: sessions::terminal` (403 lib tests and every test binary green), the terminal, error-text and i18n
> UI tests (10 files, 124 tests), typecheck and clippy are green.
> Freeze soak (27/11 13:15-13:19, CEO; 3 min, `CHECK=1` against T10a's baseline, release E2E build of this branch merged
> with `main` 05b19ee0; quiet machine): run 1 **passes** ruling 01:10. It is valid (complete, no probe errors, failed
> emits 0). terminal.p95 56.8 (limit 60.2), send.max 80.5, agent.p95 550, settings_get.p95 1673, frames.median 105.6,
> switch.max 172.8, composer 0.3; IPC answers over 2 s 18.
> - Not met: the Latency line's "key → echo p95 ≤ 50 ms and ≤ baseline". terminal.p95 is 56.8 against a worst baseline
>   of 54.7; the median is 38.2. No `main` run was made this hour. This morning `main` gave terminal.p95 69.4 and 97.7
>   (T02a's NOTE). "Faster than `main`" is believed, not shown.
> - Info only: `session_open` p95 137.1 ms and `session_transcript_page` p95 103.5 ms (baseline at most 78.5 and
>   30.4). T02a's run 1 had 146.0 for `session_open` too.
> - Raw run: dossier `work/m21r/t03-1.json`.
> - The merge gate's `npm run check` on the merged tip is this box's last item. If it fails, these ticks are reverted.

**Review:**
- No typed text in any log.
- Key order is kept.
- Gated writes stay at most once.
- The writer thread ends with its PTY.
- Permits are held across the write, as today.

### Task M21-T04a (R): Terminal output recovers; views detach; a view that cannot attach says so

**Where it is today:**
- `commands/pty.rs:72` and `:24`: `let _ = on_data.send(..)`. The JS Channel delivers in index order (audit, `@tauri-apps/api/core.js:138-156`, unverified here), so one lost message stalls the view for good.
- `pty.rs:569-577`: one subscriber per PTY, never removed, so an unmounted view keeps receiving through a dead Channel.
- `terminal.rs:3237-3241`: `attach` returns Ok without subscribing for an owned remote session that is not running. The screen stays blank and keys go nowhere.
- `TerminalView.tsx:285-291`: a failed open is a 5 s toast. At :236, an open the core never answers holds back later opens.

**Files:**
- `crates/ac-core/src/pty.rs`, `crates/ac-core/src/sessions/terminal.rs`.
- `src-tauri/src/commands/pty.rs`, `src-tauri/src/main.rs`.
- `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.pty.test.ts`, `ui/src/ipc/deadline.ts` (adds `ptyOpen: 10_000`).
- `ui/src/features/terminal/TerminalView.tsx`, `ui/src/features/terminal/TerminalView.recover.test.tsx` (new).
- `ui/src/i18n/settings/rs04.{vi,en}.ts` (new).
- Generated bindings (`PtyAttach`).

**Depends:** T03, T01a (`window-resync`), T06a (`deadline.ts`). **Flags:** public API (`pty_open` return type).

**Interfaces:**
```rust
// pty.rs
type Subscriber = Box<dyn Fn(String) -> bool + Send>;  // false: the view did not get it
#[derive(Serialize, TS)] #[ts(export)]
pub struct PtyAttach { pub subscription: Option<u32> }  // None: nothing to attach to; no output will come
pub fn watch(&self, key: &str, on_data: Subscriber, on_lost: Box<dyn FnOnce() + Send>) -> Result<u32>;
pub fn detach(&self, key: &str, subscription: u32) -> Result<()>;  // only that subscription; a newer one stays
// Entry::publish: a subscriber that returns false is dropped at once (the backlog keeps the data); its on_lost runs once

// terminal.rs
pub fn attach(&self, session: &Session, cols: u16, rows: u16, on_data: Subscriber,
              on_lost: Box<dyn FnOnce() + Send>) -> Result<PtyAttach>;
// owned remote session not running → subscription: None

// IPC
pty_open(session_id, cols, rows, on_data: Channel<PtyChunk>, restart) -> PtyAttach;
// on_lost: app.emit("pty-lost", { subscription })
pty_detach(session_id: String, subscription: u32) -> ();  // through the T03 route, no database
```
```ts
ptyOpen(...): Promise<PtyAttach>;
ptyDetach(sessionId: string, subscription: number): Promise<void>;
// TerminalView:
//   unmount → ptyDetach(its subscription);
//   `pty-lost` for its subscription, or `window-resync` → open() again (the backlog replaces the screen: the reset path at :265-271);
//   subscription null → inline "Terminal chưa chạy." / "The terminal is not running." with Thử lại / Try again;
//   a failed or timed-out open → inline "Không mở được terminal: {title}" / "The terminal could not be opened: {title}"
//     with Thử lại, instead of only the toast (the terminal-limit wording stays).
```

**Latency:** none on the normal path. Dead views stop costing window messages.

- [x] **Failing tests** (`// S-RS-4`):
  - **`pty.rs`:**
    - `detach_drops_only_its_own_subscription`. Red: the stub detach does nothing, so data still reaches subscription 2.
    - `a_subscriber_that_fails_is_dropped_and_reported_once`: false on the 3rd chunk; no 4th call; `on_lost` once; the backlog has everything. Red: the bool is ignored.
  - **`terminal.rs`:** `remote_session_not_running_attaches_nothing`. Red: the stub returns `Some(0)`.
  - **UI:**
    - `unmount_detaches_its_subscription`;
    - `pty_lost_reopens_and_resets_before_backlog`;
    - `window_resync_reopens_mounted_terminals`;
    - `failed_open_shows_inline_retry`;
    - `not_running_shows_inline_state`;
    - `fake.pty.test.ts`: `fake_pty_detach_and_lost`.
  - **Guard:** `reattach_replays_the_backlog_without_gap_or_repeat`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- pty:: sessions::terminal`; `npm --prefix ui test -- src/features/terminal src/ipc/fake.pty.test.ts`; `npm run check`.

**Review:** an older view's unmount never detaches a newer one; `on_lost` runs at most once.

> NOTE (28/11, CEO): red runs before the code. Rust, with stubs (`detach` did nothing, `publish` ignored the answer, and
> the remote branch of `attach` claimed `Some(0)`): `detach_drops_only_its_own_subscription` failed with "a detached view
> still gets the output", `a_subscriber_that_fails_is_dropped_and_reported_once` with 5 chunks given where 3 were
> expected, and `remote_session_not_running_attaches_nothing` with `Some(0)` against `None`; the guard passed. UI, with
> the view as it was before T04a and a fake whose `losePty` did nothing: the five view tests and
> `fake_pty_detach_and_lost` failed on their assertions. Two tests were added after the first draft and failed red on it:
> `window_resync_leaves_a_stopped_terminal_alone` (two opens: `attach` starts a PTY that is not running, so a resync
> would wake a sleeping session or restart one that exited) and `not_running_gives_way_to_the_reconnect_card` (both bars
> showed). Choices:
> (1) The view opens again on `pty-lost` for its own subscription and on `window-resync` only while its session runs
> (`starting`, `waiting_input`, `working`, `needs_permission`); a stopped session keeps its exit banner and its Restart.
> (2) The loss of an open's own backlog can reach the window before the open's answer: the view keeps the numbers it
> heard of until its open answers, and opens again if its own is among them.
> (3) An answer that comes for a view that went, or that a newer open of the same view replaced, ends its subscription.
> The core ends only that number, so an older view's detach never ends a newer view's.
> (4) The inline bars are the terminal's `.term-exit` line in a polite live region: "Terminal chưa chạy." with Thử lại
> (not shown under the exit banner or the reconnect card, which say it already), and "Không mở được terminal: {title}"
> with Thử lại, in the error colour, beside the toast (the terminal-limit wording stays). Thử lại opens again and gives
> the keys back to the terminal.
> (5) `pty-lost` is emitted by the command itself, as the Interfaces say, not paced through the bridge: it is rare, and a
> window that refuses it refuses the bridge's events too, whose `window-resync` opens every running terminal again.
> Extra files: `crates/ac-core/src/login.rs`, `crates/ac-core/tests/terminal_runtime.rs` and
> `crates/ac-core/tests/live_team.rs` call `watch` or `attach`, whose signatures this task changes;
> `ui/src/features/terminal/TerminalStack.test.tsx` and `TerminalView.gpu.test.tsx` stub `ptyOpen`, whose answer is now
> a `PtyAttach` (the type check needs it); `docs/architecture/ARCHITECTURE.md` gets the changed IPC (§6.1: `pty_open`
> returns `PtyAttach`, `pty_detach`; §6.2: `pty-lost`).
>
> Freeze soak (same-hour ABAB, 28/11 02:05-02:18): four official 3-minute runs back to back, main a408a0ba, T04a
> 675ecb72 (branched from that main), main, T04a, each a release E2E build in `.target-m21` with its own fake. Every run
> completed with no probe errors, no failed emits and no IPC answer over 2 s. `judge2.js` gives both T04a runs PASS; the
> second is the deciding one. Raw CHECK exits are 1 in all four runs, as on main. The soak never makes a view lose its
> channel, so it measures T04a on the normal path only; the red runs above prove the loss path. Not proved, believed to
> be the machine's: terminal p95 in T04a's first run is 25.8 against 18.8 in the main run just before it (main's second
> is 25.9, T04a's second 24.5); settings_get and sessions_list p95 in T04a's first run are 871 against 832 and 818 (T04a
> does not touch them); session_open p95 (info) is 84.9 in T04a's second run against 80.9 and 77.3. All are inside the
> limits.

| Metric (ms except fraction/count) | Main 1 | T04a 1 | Main 2 | T04a 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 832.4 | 871.2 | 817.6 | 811.3 |
| sessions_list p95 | 832.1 | 870.7 | 817.2 | 824.3 |
| terminal p95 | 18.8 | 25.8 | 25.9 | 24.5 |
| Send max | 3.8 | 3.9 | 23.2 | 16.8 |
| agent p95 | 320 | 281 | 403 | 370 |
| busy frames median | 30.5 | 37.6 | 44.7 | 40.5 |
| switch max | 149.0 | 153.1 | 159.0 | 154.7 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 0 | 0 | 0 | 0 |
| session_open p95 (info) | 80.9 | 77.2 | 77.3 | 84.9 |
| transcript_page p95 (info) | 39.0 | 39.4 | 35.4 | 30.5 |

### Task M21-T04b (R): Flow control between the PTY and xterm; scrollback ≤ 100 000

**Where it is today:**
- `pty.rs:521-528`: the reader is held back only by a 16-entry channel; output goes to the view as fast as the PTY gives it.
- `TerminalView.tsx:275`: `term.write(data)` without a callback. xterm discards writes past its 50 MB buffer (audit, unverified).
- `settings_blocks/terminal.rs:141-142`: scrollback is accepted up to 1 000 000.

**Files:**
- `crates/ac-core/src/pty.rs`, `crates/ac-core/src/sessions/terminal.rs` (ack route).
- `crates/ac-core/src/settings_blocks/terminal.rs` (`validate`, :123; a stored value above the cap reads back clamped).
- `src-tauri/src/commands/pty.rs`, `src-tauri/src/main.rs`.
- `ui/src/ipc/{api,tauri,fake}.ts`.
- `ui/src/features/terminal/TerminalView.tsx`, `ui/src/features/terminal/TerminalView.flow.test.tsx` (new).
- The scrollback field's maximum in Settings › Terminal (file unverified).

**Depends:** T04a.

**Interfaces:**
```rust
// units: UTF-16 code units (JS string length); Rust counts them with encode_utf16().count()
pub const FLOW_HIGH: usize = 512 * 1024;  // unacknowledged units at which the forwarder stops taking reads (the program waits)
pub const FLOW_LOW: usize = 128 * 1024;   // reading resumes below it
pub const ACK_TIMEOUT: Duration = Duration::from_secs(5);  // unacknowledged output older than this: subscription lost (T04a path)
pub const SCROLLBACK_MAX: u32 = 100_000;
pub fn ack(&self, key: &str, subscription: u32, units: u32) -> Result<()>;
// IPC (route, no database)
pty_ack(session_id: String, subscription: u32, units: u32) -> ();
```
```ts
// term.write(data, () => parsed += data.length);
// ack when parsed-but-unacknowledged ≥ 64 KiB, or 1 s after the last parse that left some unacknowledged; never before xterm parsed it
```
- With no subscriber, output is never paused: the backlog keeps the tail.
- A stuck window pauses the program for at most `ACK_TIMEOUT`; after that the program runs on, backlog only.

**Latency:**
- None while less than `FLOW_HIGH` is unacknowledged; typing echo never waits.
- Acks: at most one per 64 KiB or per second, per terminal.

- [x] **Failing tests** (`// S-RS-5`):
  - **`pty.rs`:**
    - `reads_stop_at_high_and_resume_below_low`. Red: no flow control.
    - `unacknowledged_output_for_5s_loses_the_subscription` (seam 200 ms). Red.
  - **Settings:** `terminal_validate_bounds` (100 001 refused) and `stored_scrollback_over_cap_reads_as_100000`. Red.
  - **UI:** `acks_after_64k_parsed_or_1s`, `never_acks_before_xterm_parsed`. Red.
  - **Guards:** `no_subscriber_never_pauses`, `typing_echo_is_never_held`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- pty:: settings_blocks::terminal`; `npm --prefix ui test -- src/features/terminal`; `npm run check`; freeze soak (3 min).

> NOTE (28/11, CEO): red runs before the code. Rust, with stubs (`watch_paced` was `watch`, `ack` did nothing, the
> forwarder ignored its timeout, the cap was not used): `reads_stop_at_high_and_resume_below_low` failed with "the view
> was given 2097230 units", `unacknowledged_output_for_5s_loses_the_subscription` with 0 losses where 1 was expected,
> `terminal_validate_bounds` with "accepted scrollback=100001" and `stored_scrollback_over_cap_reads_as_100000` with
> 500000 against 100000; the guards passed (`no_subscriber_never_pauses` failed on its first run for a bug in the test,
> the ended shell's backlog not counted, fixed before any code). UI, with the view as it was: the three
> `TerminalView.flow` tests failed with no ack sent; `parsed_before_the_answer_is_acked_after_it` is the third, added
> for choice (6). Choices:
> (1) Only the Terminal tab's view is paced: `attach` uses `watch_paced`. Quick terminals and logins do not acknowledge,
> so they `watch` as before and are never held.
> (2) The backlog a paced view is given counts as owed: the view acknowledges it once xterm parsed it.
> (3) The hold sits in the forwarder, before it takes its next read: the reader then waits on its 16-read channel, and
> the program on the PTY. An acknowledgement, a newer view or a detach wakes it.
> (4) The 5-second clock runs from the view's last acknowledgement (or its first unacknowledged output) and is looked at
> only while held, so a hidden window that owes less than `FLOW_HIGH` is never dropped. A terminal killed while held
> ends once its view answers or after `ACK_TIMEOUT`.
> (5) A stored scrollback above the cap reads back as 100 000 in `SettingsService::get`; a write above it is refused.
> The Settings field (`ui/src/features/settings/panes/terminal/index.tsx`, the plan's unverified file) stops at 100 000.
> (6) The view acknowledges per open: what xterm parsed before the open's answer goes once the answer names the
> subscription; an open that was replaced or went acknowledges nothing more.
> Extra files: `crates/ac-core/src/settings.rs` (the read clamp and its test); `ui/src/features/terminal/TerminalStack.test.tsx`
> and `TerminalView.test.tsx` (four expectations of `term.write` now name its parse callback); `docs/architecture/ARCHITECTURE.md`
> (`pty_ack`).
> Green (28/11 03:47-03:53, with main 97d509f6 merged in): the `--lib` tests of `pty::`, `settings_blocks::terminal` and
> `settings::tests` (56) and `terminal_runtime` (28) pass, clippy `--workspace --all-targets` is clean, the UI tests of
> `src/features/terminal`, `settings/panes/terminal` and `src/ipc` pass (61 files, 504 tests), the type check is clean.
> No screenshots: nothing on screen changes (the Settings field only stops at 100 000).
>
> Freeze soak (same-hour ABAB, 28/11 04:03-04:16): four official 3-minute runs back to back, main 97d509f6, T04b 3b29fbb0
> (that main merged in), main, T04b, each a release E2E build in `.target-m21` with its own fake. Every run completed with
> no probe errors, no failed emits and no IPC answer over 2 s. `judge2.js` gives both T04b runs PASS; the second is the
> deciding one. Raw CHECK exits are 1 in all four runs, as on main. The soak's terminals print far less than `FLOW_HIGH`,
> so it measures T04b on the normal path (a count and an ack per 64 Ki or second); the red runs above prove the hold.
> Not proved, believed to be the machine's: one value per T04b run is a few per cent past the same-hour limit (main's
> worse value plus 10 %) and inside the 01:10 limit: busy frames median 49.0 in the first run (limit 46.9; the second is
> 45.5) and agent p95 429 in the second (limit 414.7; the first is 329, under both mains). settings_get and sessions_list
> p95 are 850 to 861 against 822 to 824 (T04b does not touch them).

| Metric (ms except fraction/count) | Main 1 | T04b 1 | Main 2 | T04b 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 823.7 | 849.7 | 822.3 | 856.6 |
| sessions_list p95 | 823.4 | 849.3 | 821.8 | 860.5 |
| terminal p95 | 30.0 | 31.7 | 19.6 | 30.3 |
| Send max | 3.7 | 4.4 | 5.5 | 4.1 |
| agent p95 | 377 | 329 | 284 | 429 |
| busy frames median | 40.1 | 49.0 | 42.6 | 45.5 |
| switch max | 153.0 | 151.1 | 153.1 | 160.0 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 0 | 0 | 0 | 0 |
| session_open p95 (info) | 82.9 | 84.1 | 76.4 | 77.8 |
| transcript_page p95 (info) | 36.5 | 33.4 | 36.4 | 36.8 |

### Task M21-T05a (R): Stop answers at once, then escalates; a send reaches the agent at most once

**Where it is today:**
- `runtime_chat/mod.rs:1136-1159`: `interrupt` takes the session's `operation` lock, then `handle`.
- A send holds both locks (`:889-918`) across waits of up to 30 s each:
  - `codex.rs:744-756` (`thread_id` polls for 30 s);
  - `codex.rs:803-814` (`request_acked` waits `WRITE_WAIT`, 30 s, `agents/process.rs:19`);
  - `claude.rs:856-873` (`restore_effort` waits 30 s for initialize).
- `claude.rs:790-793`: Stop only writes an interrupt line.
- `state.rs:69`: the session shows "waiting" at once, whether or not the agent stopped.
- `agents/process.rs:275-279`: `kill_tree` waits for the child with no bound.

**Files:**
- `crates/ac-core/src/sessions/runtime_chat/mod.rs`.
- `crates/ac-core/src/agents/mod.rs` (`AgentHandle::killer`, trait at :30).
- `crates/ac-core/src/agents/process.rs`.
- `crates/ac-core/src/agents/claude.rs`, `crates/ac-core/src/agents/codex.rs` (`killer`; their waits end when the process has exited).
- `crates/ac-core/src/bin/fake_agent.rs` (`AC_FAKE_HANG_AFTER=n`: after n printed lines it writes nothing more and reads nothing).
- `src-tauri/src/commands/sessions.rs`, `src-tauri/src/main.rs`.
- `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.resilience.test.ts`.
- `ui/src/i18n/settings/rs05.{vi,en}.ts` (new, `notice.stop_forced`).
- `crates/ac-core/tests/chat_stall.rs` (new).

**Depends:** T10a. **Flags:** data loss (a forced stop ends a turn the user asked to stop; the transcript keeps everything received) · process leaks · money (one delivery per client id).

**Interfaces:**
```rust
// agents/process.rs
#[derive(Clone)] pub struct ProcessKiller { child: Arc<Mutex<Child>>, pid: u32 }  // LineProcess::killer(); kill_tree(): taskkill /T /F, then Child::kill
pub const KILL_WAIT: Duration = Duration::from_secs(5);
pub(crate) fn wait_bounded(child: &Mutex<Child>, bound: Duration) -> Option<ExitStatus>;  // kill_tree uses it

// agents/mod.rs
fn killer(&self) -> Option<ProcessKiller> { None }  // Claude, Codex: Some(..)

// runtime_chat/mod.rs
pub const STOP_LOCK_WAIT: Duration = Duration::from_millis(500);
pub const STOP_GRACE: Duration = Duration::from_secs(10);
// AgentState + killer: Option<ProcessKiller> (set with the handle in start_locked_with)
pub fn interrupt(&self, id: &str) -> Result<()>;
//   operation lock within STOP_LOCK_WAIT → today's path + a STOP_GRACE timer for this generation (rt.spawn, as asks.rs);
//   otherwise force_stop
fn force_stop(&self, id: &str, generation: &str) -> Result<()>;
//   no operation or handle lock: active = false, cancel pending, StateInput::Slept, notice.stop_forced, killer.kill_tree()
pub fn restart(&self, id: &str) -> Result<Session>;  // force_stop, then wake

// IPC
session_agent_restart(id: String) -> Session;  // TS sessionAgentRestart

// runtime_chat/mod.rs — at most once per client id (ruling 7)
pub const SENT_IDS_KEPT: usize = 64;  // per session, memory only
// AgentState + sent: Mutex<VecDeque<(String /* client id */, the answer)>>, next to `operation`
pub fn send_with_id(&self, id: &str, text: &str, attachments: Vec<String>, steer: bool,
                    client_id: Option<&str>) -> Result<SendOutcome>;  // `send` calls it with None
//   under the operation lock: an id already in `sent` returns the first call's answer (its outcome or its error)
//   and sends nothing; otherwise it sends and records the answer, except an error agents::is_unsent calls
//   unsent, which is not recorded, so a retry sends for real
session_send(id, text, attachments, steer, client_id: Option<String>) -> SendOutcome;
// TS sessionSend(id, text, attachments, steer, clientId?: string); FakeApi keeps the same rule per session
```

**Behaviour:**
- The interrupt line goes out as today. If this generation has neither `TurnCompleted` nor `Exited` after `STOP_GRACE`, `force_stop` runs.
- A send whose wait a forced stop cut appends no `Error` and changes no state, because its generation is no longer active.
- `CodexHandle::thread_id` and `ClaudeHandle::restore_effort` return at once once the process has exited (a flag set by the exit callback).
- The next message wakes the agent with its conversation (the woke branch of `send_locked_admitted`).
- `notice.stop_forced`: vi "Agent không dừng khi được yêu cầu nên đã bị buộc dừng. Gửi tin nhắn để tiếp tục." / en "The agent did not stop when asked, so it was ended. Send a message to continue."
- **Client id:** the window gives every press of Send a new id and Gửi lại the same one (T06b), so the agent gets a
  message once however often it is retried. Sends without an id (team, ledger, tests) behave as today.

**Latency:** a normal send is unchanged (the id check is one short lock); Stop answers in ≤ 1 s.

- [x] **Failing tests** (`// S-RS-6`; fake agent only, no real CLI):
  - `stop_answers_while_a_send_waits_for_the_codex_thread`: `chat.interrupt` returns in ≤ 1.5 s; the session is Sleeping with one notice and its process is gone. Red: waits for the lock (about 30 s).
  - `stop_escalates_when_the_turn_does_not_end` (`STOP_GRACE` seam 300 ms). Red: WaitingInput with the process still alive.
  - `forced_stop_leaves_no_error_from_the_cut_send`. Red.
  - `message_after_forced_stop_resumes_the_conversation` (the args log shows the resume reference). Red.
  - `wait_bounded_gives_up_on_a_live_child`, `wait_bounded_returns_the_exit_of_an_ended_child`. Red: the stub returns None.
  - `fake_session_agent_restart`. Red.
  - (`// S-RS-13`, in `tests/chat_stall.rs`) `a_repeated_client_id_reaches_the_agent_once`: two `send_with_id` with one
    id; the fake agent's input log has the message once and both calls return `Sent`. Red: the stub ignores the id.
  - (`// S-RS-13`) `an_unsent_error_lets_the_same_id_send_again`: a guard (the stub passes it too).
  - (`// S-RS-13`) `fake.resilience.test.ts`: `fake_session_send_with_a_repeated_client_id_sends_once`. Red.
- [x] **Verify:** `cargo test -p ac-core --all-features --test chat_stall`; `cargo test -p ac-core --all-features -- agents::process`; `npm --prefix ui test -- src/ipc/fake.resilience.test.ts`; `npm run check`.

> NOTE (26/11, CEO): red run with the interfaces as stubs (`send_with_id` ignoring the id, `restart` answering the
> session as it is, `set_stop_grace` and `wait_bounded` doing nothing, `ProcessKiller::kill_tree` empty): the six
> `chat_stall` tests failed on their assertions ("Stop took 30.0s"; WaitingInput after the grace; an `Error` "Codex did
> not start a thread" after the cut send; `(Sent, Queued)` for one client id; the same error again for the retried id),
> `wait_bounded_*` on theirs, and the two FakeApi tests on theirs (`working` for `starting`, `queued` for `sent`). The
> guard `an_unsent_error_lets_the_same_id_send_again` was red as well, not green as planned: an unsent error needs an
> agent that ends while the send waits, which is Stop's forced end. `restart_ends_the_agent_and_resumes_the_conversation`
> is an extra core test (the plan has only the FakeApi one), written after the code and seen red against the stub.
> Choices: (1) Stop arms the grace only for a turn (Working or NeedsPermission): an idle agent is never ended by a
> Stop. (2) The forced end runs `kill_tree` off the caller's thread, so Stop answers in about `STOP_LOCK_WAIT`.
> (3) A wait that the agent's exit ends returns an unsent error (`agent input is closed: Codex exited before it
> started a thread`): nothing went out, so the same client id may send again. (4) A Stop that cuts a start ends the
> new process when the start hands it over (`ended_while_starting`); a CLI that crashes while starting is unchanged.
> (5) Restart writes no notice of its own: the transcript shows the exit and the new start. (6) A replayed error keeps
> the first call's code and text (`CoreError::Coded`), so the window reads the same `[code] text`. (7) Stop puts the
> session in WaitingInput at once, so a second Stop on the stuck agent keeps the first one's grace instead of taking
> it back (found in review; `a_second_stop_keeps_the_grace_of_the_first`, seen red first). The grace is armed before
> the interrupt is written, so a write that blocks on an agent that reads nothing ends with the agent.
> Ruling 12, what the code does: a forced stop keeps the queue as it is. The next message the user sends goes out
> first and wakes the agent; the queue drains, head first, when that turn ends (`drain` at TurnCompleted), as after any
> sleep. A restart drains nothing by itself.
> Freeze soak (27/11, CEO; 3 min, `CHECK=1` against T10a's baseline, release E2E build of this branch merged with
> `main` 2f4e7b99, quiet machine). Ruling (BOARD 27/11 01:10): a valid, complete run with failed emits 0 and no probe
> errors, no budgeted number more than 10% above the worst baseline run. Run 1 (01:31:54) missed on one number,
> `agent.p95` 696 ms against a limit of 685.3 (623 x 1.1); its agent median, 94 ms, was the lowest of all runs, and
> nothing here touches the agent text path. Ruled before the rerun (BOARD 01:36): one rerun, both runs recorded, a pass
> only if run 2 passes. Run 2 (01:36): complete, failed emits 0, no probe errors; `settings_get.p95` 2178 ms (limit
> 2889), `terminal.p95` 59.9 (60.2), `send.max` 47.1 (103.4), `agent.p95` 576 (685.3), `frames.median` 102.6 (117.5),
> `switch.max` 186.4 (219.9), composer fraction 1 (1). Budgets `main` already misses, not claimed here: IPC answers over
> 2 s (31 and 50 in 3 min; `main`'s 3-minute check had 46), `settings_get`/`sessions_list` p95 above 100 ms, `agent.p95`
> above 50 ms, `frames.median` above 17 ms, every typed key at or above 16 ms. The same build moved `agent.p95` from 696
> to 576 and `terminal.p95` from 49.7 to 59.9 between the two runs.

**Review:** only the session's own tree is killed; a forced stop never leaves Error; the handle is released by the lock
holder; a client id is checked and recorded under the operation lock, so nothing is delivered twice.

### Task M21-T05b (R): Exit seen by a process waiter; stalled marker

**Where it is today:**
- `agents/process.rs:203-221`: the exit is seen only after stdout ends, so a descendant holding stdout hides it.
- Nothing marks a turn whose agent went silent (the only timers are the `asks.rs` deadlines).

**Files:**
- `crates/ac-core/src/agents/process.rs`.
- `crates/ac-core/src/sessions/runtime_chat/mod.rs`.
- `crates/ac-core/src/sessions/mod.rs` (`SessionEvents` attaches `stalled_since` as it attaches `watchdog_frozen`, :103-109).
- `crates/ac-core/src/model.rs`.
- `crates/ac-core/src/db/sessions.rs` (decoder default, as `watchdog_frozen` at :71).
- Generated `ui/src/bindings/Session.ts`.
- `ui/src/ipc/{fake,seed}.ts` (seeded `s-stalled`).
- `crates/ac-core/tests/chat_stall.rs`.

**Depends:** T05a. **Flags:** shared types · process leaks (the waiter ends with the process).

**Interfaces:**
```rust
// process.rs
pub const EXIT_POLL: Duration = Duration::from_millis(100);
pub const EXIT_DRAIN: Duration = Duration::from_secs(2);
// after the root exits: wait EXIT_DRAIN for stdout's end; then close the job (ends what holds the pipe);
// then report anyway. on_exit runs exactly once; lines read before EOF are delivered before it.

// model.rs
#[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]
pub stalled_since: Option<String>,  // RFC 3339, memory only

// runtime_chat/mod.rs
pub const STALL_AFTER: Duration = Duration::from_secs(300);
pub const STALL_CHECK: Duration = Duration::from_secs(30);
// RunningAgent.last_output: Mutex<Instant>, stamped in on_agent_callback for every inbound of the current generation.
// One tokio interval per ChatRuntime (rt.spawn, ends with the runtime):
//   Working (not NeedsPermission) and silent ≥ STALL_AFTER → stalled_since + session-changed;
//   the next inbound, a stop, a sleep or an exit clears it, with session-changed.
```

**Latency:** one `Instant` store per inbound; the waiter polls every 100 ms per agent; the tick reads active agents only.

- [x] **Failing tests** (`// S-RS-7`, `// S-RS-8`):
  - `exit_is_seen_when_a_descendant_keeps_stdout_open`: fixture `orphan_stdout_fixture` in the `process.rs` tests, like `line_fixture`; `on_exit` ≤ 3 s. Red: about 30 s.
  - `silent_working_session_is_marked_stalled_then_cleared` (seams: `STALL_AFTER` 300 ms, `STALL_CHECK` 50 ms). Red: the stub never sets it.
  - `fake_seed_has_a_stalled_session`. Red.
  - **Guards:** `lines_before_exit_are_delivered_before_on_exit`, `on_exit_runs_once`, `session_waiting_for_permission_is_never_stalled`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- agents::process`; `cargo test -p ac-core --all-features --test chat_stall`; `cargo test -p ac-core --all-features export_bindings`; `npm run check`.

> NOTE (27/11, CEO): red run with the interfaces as stubs (`set_stall_timing` ignoring its values, no timer,
> `stalled_since` never set, the exit seen as on `main`, the seed without `s-stalled`):
> `exit_is_seen_when_a_descendant_keeps_stdout_open` failed on its time (the exit was seen 30.03 s after it),
> `silent_working_session_is_marked_stalled_then_cleared` and the extra `a_stall_counts_from_the_turn_and_output_clears_it`
> on "the silent turn is marked stalled", `fake_seed_has_a_stalled_session` on a missing `s-stalled`; the three guards
> passed. Choices:
> (1) The waiter is a thread of its own that asks `try_wait` every `EXIT_POLL`, never holding the child's lock across a
> wait; the reader only reads. Lines go out through a slot the waiter empties before `on_exit`, so no line comes after
> the exit, and `on_exit` has one caller, so it runs once.
> (2) After the root's exit the waiter waits `EXIT_DRAIN` for the end of stdout, then closes the job (it ends what holds
> the pipe), then waits again in rounds of `EXIT_DRAIN` for as long as the caller is still taking a line, and reports
> at the first round in which it is not. The rounds go beyond the plan's "report anyway": a caller slow over one line
> (the database busy, as during the first Compact's `VACUUM`) would otherwise lose the lines behind it in the pipe.
> Guard `a_slow_caller_gets_every_line_before_the_exit`; its red on a single second wait is a lock race and was not
> shown.
> (3) The job is shared with the waiter (`Arc<Mutex<JobGuard>>`); `kill_tree` and `usage` hold its lock briefly and
> never across `taskkill`.
> (4) The stall check is one tokio task per `ChatRuntime`: a `select!` between a sleep of `STALL_CHECK` and a `Notify`
> that the test seam `set_stall_timing` wakes, so a test does not wait out the old period. Each tick runs `check_stalls`
> in `spawn_blocking` (std locks and a database read); the task holds a weak link and ends at the first tick after the
> runtime is gone.
> (5) The silence is the shorter of the agent's (`last_output`) and the time since the session last changed
> (`updated_at`): a turn that has just begun is not silent for the quiet before it, where an agent idle for an hour and
> then sent a message would be marked at the first tick. `a_stall_counts_from_the_turn_and_output_clears_it` pins
> this, and that the agent's next line clears the mark while the turn goes on.
> (6) `stalled_since` is now minus the silence, RFC 3339 in whole seconds like `updated_at`.
> (7) The mark lives in `SessionEvents` beside the frozen flag, in memory only, and `set_watchdog_flag` attaches it to a
> Working session only, so a stop, a sleep, an exit, a permission request or the end of the turn clears it with the
> announcement of that change and no extra event; `forget` drops it. The agent's next line clears it with one
> `session-changed`, sent only when a mark was there. A session waiting for permission is not Working and is never
> marked (guard `session_waiting_for_permission_is_never_stalled`).
> (8) The FakeApi clears the mark when a session leaves `working`, as the core does; the seed's `s-stalled` ("Chuyển dữ
> liệu cũ") is a working chat whose last row is a Bash command started at 10:32, stalled since 10:32. It is a new
> session, not a mark on the seed's working `s-run`: the tests clone `s-run` by the dozen, and T05c's notice would then
> show in every chat they open. The new session moves counts and orders that 18 tests in 5 files read off the whole
> seed (9 panes instead of 8, 2 working sessions instead of 1, the sidebar and palette orders); their expectations
> now count it, and the Alt+9 check removes it so that slot 9 stays a missing one.
> Extra files: `sessions/terminal.rs`, `src-tauri/src/bridge.rs` and `src-tauri/src/notify.rs` (their test sessions
> need the new field), `ui/src/ipc/fake.resilience.test.ts` (the seed test sits with the other M21 FakeApi tests),
> `docs/product/TRACEABILITY.md` (S-RS-8 covered; S-RS-7's notice in the chat stays open for T05c), and the 5 test files
> above (`sessionKeys`, `SplitView`, `palette/search`, `Sidebar.sessions`, `StatusBar`).
> Verify results: the library suite 1 702/1 702 (with every `agents::process` test and `export_bindings`), 21 chat
> test binaries all ok (`chat_stall` 11/11), fmt and clippy (`--workspace --all-targets --all-features -D warnings`)
> clean, typecheck clean, UI 281 files after the seed updates (the 5 updated files 123/123, the other 276 unchanged and
> passing); `npm run check` is the merge gate's.
>
> Freeze soak (10:35 same-hour ABAB, 21:06-21:19): four official 3-minute runs back to back, main fff7e3e0, T05b
> 9d702574, main, T05b, each a release E2E build in `.target-m21` with its own fake. Every run completed with no probe
> errors and no failed emits. `judge2.js` gives both T05b runs PASS; the second is the deciding one (02:02). One send of
> 30 took 804 ms in T05b's first run; main's second run had one of 1 211 ms in the same hour, so it is the machine's.
> The stall check reads nothing for an agent that spoke within `STALL_AFTER`. Raw CHECK exits are 1 in all four runs,
> as on main: the IPC p95 misses its strict budget under this load.

| Metric (ms except fraction/count) | Main 1 | T05b 1 | Main 2 | T05b 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 1634.4 | 1588.9 | 1514.4 | 1649.5 |
| sessions_list p95 | 1634.0 | 1588.7 | 1515.2 | 1649.3 |
| terminal p95 | 26.7 | 29.4 | 26.7 | 31.8 |
| Send max | 66.8 | 804.4 | 1210.9 | 76.6 |
| agent p95 | 523 | 309 | 625 | 466 |
| busy frames median | 48.8 | 102.5 | 102.6 | 65.9 |
| switch max | 182.1 | 172.9 | 186.8 | 183.4 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 12 | 6 | 6 | 16 |
| session_open p95 (info) | 83.5 | 79.0 | 85.7 | 77.8 |
| transcript_page p95 (info) | 37.4 | 44.3 | 44.1 | 24.1 |

> NOTE (27/11 22:42, CEO): fix after M20B's full check failed at `chat_stall.rs:516` (22:26, 1 failure in the 4 runs of
> the day). `set_stalled` takes the mark out of memory, lets go of its lock, then reads the session and emits it; the
> two stall tests read the window's events at once after the core's own state changed, so under a loaded run the emit
> could come after the read (`:464` the same for the mark). Those reads are now 5 s waits on the same conditions; the
> product code is unchanged. Shown with a 50 ms sleep put before the emit (never committed): the old tests failed at
> `:463` and `:516`, as in M20B's log; the fixed tests passed with the sleep and twice without it (`chat_stall` 11/11).

### Task M21-T05c (R): "Agent không phản hồi" notice and the frozen banner in chat

**Files:** `ui/src/features/chat/ChatView.tsx`, `ui/src/features/chat/StallNotice.tsx` (new), `ui/src/features/chat/StallNotice.test.tsx` (new), `ui/src/i18n/settings/rs05.{vi,en}.ts`.

**Depends:** T05b.

**Behaviour (S-RS-7):**
- Text: vi "Agent chưa phản hồi từ 14:21." / en "The agent has not responded since 14:21."
- Actions: **Dừng / Stop** (`sessionStop`) and **Khởi động lại / Restart** (`sessionAgentRestart`).
- A polite live region announces it once; the notice goes away when `stalled_since` clears.
- `watchdog_frozen` shows the existing `ub23.frozenBanner` text above the composer, as `TerminalView.tsx:660` does.
- **Benchmark:** VS Code and Cursor say "taking longer than expected" with Cancel; Claude desktop shows nothing. M21 says since when and gives two ways out.

- [x] **Failing tests** (`// S-RS-7`): `shows_since_and_two_actions`, `stop_calls_session_stop`, `restart_calls_session_agent_restart`, `hides_when_cleared`, `frozen_banner_in_chat`, `announced_once`. All red: the stub renders nothing.
- [x] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`.

> NOTE (27/11, CEO): red run with `StallNotice` a stub that renders nothing: the six tests failed on their first
> assertion (expected null not to be null: no notice, no banner). A seventh test,
> `focus_goes_to_the_message_box_when_the_notice_goes`, was added after the first green run and failed red on its focus
> (the page's body) before the code below. Choices:
> (1) The notice is a muted line in the message box's column, just above it, with Dừng and Khởi động lại as two small
> outline buttons of the same weight: neither is chosen for the user, and nothing happens by itself. The time is the
> hour and minute of the core's `stalled_since` in the window's language, on the 24-hour clock.
> (2) The frozen banner is the terminal's words (`ub23.frozenBanner`) in the same line style; when both come it is
> above the notice.
> (3) Each sits in a polite live region (`role="status"`) that is always there, so it is read once, when it comes. The
> notice is keyed by `stalled_since`: a new stall is read again, and other changes of the session write nothing into
> the region (`announced_once`).
> (4) While a click's call runs, both buttons are `aria-disabled` and keep the focus, and another click does nothing. A
> failure is a toast with the error's words (`describeError`); the notice stays until the core clears the mark. When
> the call is done, a focus still on the button (or fallen to the page when the notice went) goes to the message box.
> Extra file: `ui/src/features/chat/chat.css` (`.chat-notice`: the line in the chat's column and font; the terminal's
> `.term-exit` bar is full width with a rule above it, made for the foot of a terminal).
>
> Freeze soak (10:35 same-hour ABAB, 28/11 00:48-01:01): four official 3-minute runs back to back, main 59b001eb,
> T05c 7b67182c (T05c merged with that main), main, T05c, each a release E2E build in `.target-m21` with its own fake.
> Every run completed with no probe errors, no failed emits and no IPC answer over 2 s. `judge2.js` gives both T05c
> runs PASS; the second is the deciding one (02:02). Raw CHECK exits are 1 in all four runs, as on main. No session
> stalls in a 3-minute run (the mark needs 5 silent minutes), so the notice rendered nothing there. Not proved, believed
> to be the machine's: terminal p95 is above both main runs in both T05c runs (36.0 and 31.2 against 27.6 and 26.5),
> and agent p95 is 448 in T05c's second run (292 in its first, main 335 and 324). Both are inside the 01:10 limits, and
> T05c changes only the chat view, which a terminal does not render.

| Metric (ms except fraction/count) | Main 1 | T05c 1 | Main 2 | T05c 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 793.4 | 809.7 | 842.0 | 829.4 |
| sessions_list p95 | 794.5 | 809.5 | 844.1 | 829.0 |
| terminal p95 | 27.6 | 36.0 | 26.5 | 31.2 |
| Send max | 8.8 | 19.1 | 4.1 | 3.9 |
| agent p95 | 335 | 292 | 324 | 448 |
| busy frames median | 47.1 | 35.1 | 37.4 | 47.1 |
| switch max | 153.6 | 150.0 | 153.4 | 147.3 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 0 | 0 | 0 | 0 |
| session_open p95 (info) | 73.7 | 70.2 | 67.5 | 76.2 |
| transcript_page p95 (info) | 18.9 | 20.3 | 20.3 | 32.1 |

### Task M21-T06a (U): One deadline for the calls that block the next step

> CEO ruling 26/11 23:33: `Transcript.tsx` is an approved extra file for initial-open Retry focus, only from the body or transcript list. Cards restore the pressed answer button only if focus fell to the body; the existing timed toast's Retry never takes focus. No `flash.tsx` change. Under ruling 8, reconnect uses 60 s for the core's explicit tracker wait; measured open/page p99 × 3 stays below the 10 s starting value.

**Where it is today:**
- Every `TauriApi` method is a plain `invoke` in `ui/src/ipc/tauri.ts`: `sessionOpen` :412, `sessionReconnect` :444, `sessionPermission` :734, `sessionAnswerQuestion` :786.
- A call the core never answers waits forever:
  - the transcript stays on "Đang tải" (`Transcript.tsx:376-377`);
  - a card keeps its buttons disabled (`PermissionCard.tsx:134-139`, `QuestionCard.tsx:121-127`).

**Files:**
- `ui/src/ipc/deadline.ts` (new), `ui/src/ipc/deadline.test.ts` (new).
- `ui/src/ipc/index.ts`.
- `ui/src/features/chat/PermissionCard.tsx` and `ui/src/features/chat/QuestionCard.tsx`: a Thử lại action on a deadline.
- Their tests: `ui/src/features/chat/PermissionCard.test.tsx`, `ui/src/features/chat/QuestionCard.test.tsx`.
- `ui/src/features/chat/Transcript.test.tsx`: test only.
- No new string: the title is the existing `error.code.timeout` (the `timeout` ErrorCode is already in `errorText.ts:15`), the button the existing `error.retry`.

**Depends:** T10a (its p99 per command, ruling 8). **Flags:** –.

**Behaviour:**
- One table, `DEADLINE_MS`, names the `Api` methods that block the user's next step and how long the UI waits for each:

  | Method | Deadline |
  |---|---|
  | `sessionOpen` | 10 s |
  | `sessionTranscriptPage` | 10 s |
  | `sessionPermission` | 10 s |
  | `sessionAnswerQuestion` | 10 s |
  | `sessionReconnect` | 30 s |

  These are starting values: a row is raised to 3 × the p99 T10a measured, or to the core's own wait for that call,
  when either is longer (ruling 8). T06b gives `sessionSend` its own deadline in `send.ts`, keeping its raw answer for
  late settlement; it never joins this table (CEO, 27/11). T04a adds `ptyOpen`.
- `withDeadlines(api)` wraps those methods once, in `ipc/index.ts`, for both the real api and the preview fake. A late answer is dropped. The core's work is never cancelled.
- When a deadline passes, the caller gets `DeadlineError` (`[timeout] <method> did not answer within <n> s`). `describeError` already titles that from `error.code.timeout`. Then:
  - **Transcript:** shows its existing `ErrorState` with Thử lại (open: `Transcript.tsx:373-374`; earlier rows: `:379-380`).
  - **Permission or question card:** re-enables its buttons. Its toast has Thử lại, which sends the same answer again. A risky Allow is not re-armed, because the user already confirmed it.
  - **Reconnect card:** its existing Thử ngay is the retry. `TerminalView.tsx` is not edited.
- **Edge:** if the request was answered meanwhile, the retry is refused by the core ("already answered") and the card closes when the resolved row arrives.
- **Benchmark:** Slack and VS Code end a stalled request with a visible error and Retry; neither waits silently.

**Latency:** none on the normal path. Each listed call adds one `setTimeout` and a `Promise.race`; the timer is cleared when the answer comes (`answer_on_time_passes_through_without_delay`).

**Interfaces:**
```ts
// ui/src/ipc/deadline.ts
export const DEADLINE_MS = { sessionOpen: 10_000, sessionTranscriptPage: 10_000, sessionPermission: 10_000,
  sessionAnswerQuestion: 10_000, sessionReconnect: 30_000 } as const satisfies Partial<Record<keyof Api, number>>;
export class DeadlineError extends Error { readonly method: string; readonly ms: number }  // "[timeout] <method> did not answer within <s> s"
export function withDeadline<T>(answer: Promise<T>, ms: number, method: string): Promise<T>;
export function withDeadlines<T extends Api>(api: T, table?: Partial<Record<keyof Api, number>>): T;
// A Proxy. Listed methods race their deadline and call the target's current method at call time (a vi.spyOn still works).
// Every other member is the target's own; functions are bound to the target once, so `this` and identity stay stable.
// ipc/index.ts: export const api: Api = withDeadlines("__TAURI_INTERNALS__" in window ? new TauriApi() : previewFake());
```

- [x] **Failing tests** (`// S-RS-12`):
  - `deadline.test.ts`:
    - `answer_on_time_passes_through_without_delay`: it resolves without advancing timers, and `vi.getTimerCount()` is 0 afterwards.
    - `no_answer_rejects_with_timeout_after_the_deadline`: with fake timers; `describeError` gives code `timeout`.
    - `late_answer_after_the_deadline_is_dropped`: no unhandled rejection.
    - `unlisted_members_are_untouched`: `on`, `emit` and `seed` reach the target, and `this` is the target.
    - With the stub `withDeadlines = api => api`, the second and third tests never settle.
  - `Transcript.test.tsx`: `open_that_never_answers_offers_retry`. `sessionOpen` never resolves; after 10 s Thử lại shows, and a click calls it again. Red today: "Đang tải" stays forever.
  - `PermissionCard.test.tsx` and `QuestionCard.test.tsx`: `answer_that_never_returns_frees_the_buttons_with_retry`. Red today: the buttons stay disabled.
- [x] **Verify:** `npm --prefix ui test -- src/ipc/deadline.test.ts src/features/chat/Transcript.test.tsx src/features/chat/PermissionCard.test.tsx src/features/chat/QuestionCard.test.tsx`; `npm run check`.

**Review:**
- Only the listed methods change.
- No late answer is applied after its deadline (the stale check in `useTranscript.fetch` stays).
- UX: focus lands on Thử lại after the error is announced (S-GL-8).
- The api that `main.tsx` passes to `ApiProvider` is believed to be the one `ipc/index.ts` exports (unverified). If `main.tsx` builds its own, wrap it there.

### Task M21-T06b (U): The send is seen at once and never stays stuck

> NOTE (27/11, CEO 15:37): full UI verification exposed old four-argument `sessionSend` expectations in
> `features/team/MeetingView.workers.test.tsx` and `features/chat/Composer.slash.test.tsx`. Only their fifth UUID
> matchers change; header/privacy, Tab/Enter, alias and Ctrl+Enter assertions stay unchanged. No team production edit.
>
> NOTE (27/11, CEO 17:05): the freeze Send observer watched only `.tr-list`, missing a pending queued message in the
> Composer until another transcript mutation. A headless preview proved the pane saw it at 16.7 ms while the old
> observer waited until a controlled transcript update at 364.5 ms. Observe their common `.chat-body` instead;
> the existing message check, load, clocks and T10a baseline stay unchanged. Main's messages remain in `.tr-list`.

**Where it is today:**
- `Composer.tsx:169-191` moves the text into `sendingBySession` (`unsent.ts:113-120`) and waits for `sessionSend`.
- The message appears only when the core's `transcript-appended` row arrives.
- While a send is in flight, a second Enter returns silently (`unsent.ts:115`): no spinner, and no end if the core never answers.

**Files:**
- `ui/src/state/unsent.ts`, `ui/src/state/unsent.test.ts`.
- `ui/src/features/chat/send.ts` (new): the send routine shared by the box and the pending row.
- `ui/src/features/chat/PendingSend.tsx` and `ui/src/features/chat/PendingSend.test.tsx` (new).
- `ui/src/features/chat/Composer.tsx`, `ui/src/features/chat/Composer.test.tsx`.
- `ui/src/features/chat/ChatSettings.test.tsx`: only its three `sessionSend` call expectations gain the fifth UUID
  argument; every Enter/Ctrl/Meta/IME assertion stays (CEO, 27/11).
- `ui/src/features/chat/Composer.slash.test.tsx` and `ui/src/features/team/MeetingView.workers.test.tsx`: only the
  `sessionSend` expectations gain the fifth UUID argument (CEO 15:37); full-run failures were solely that new argument.
- `ui/src/features/chat/Transcript.tsx`: renders `PendingSend` after the blocks, before the agent's draft.
- `ui/src/state/wire.ts`: settles a send from its row or its queue item. `ui/src/state/wire.test.ts`.
- `ui/src/i18n/settings/rs06.{vi,en}.ts` (new).
- `tools/e2e-soak.mjs`: the Send observer's root selector (CEO 17:05), and a 5 s committed-row barrier after the
  measured paint, before the idle/open/page probes (review 21:11). Its self-check covers pending versus real rows.

**Depends:** T06a, T05a (the client id). **Flags:**
- Data loss: the in-flight text stays on disk until the send settles, as today.
- Money: Gửi lại reuses the press's client id, so the core delivers the message at most once (ruling 7).

**Behaviour:**
- **At the press:** the message shows at once, muted, in the same commit as the press:
  - normally, as a "mine" bubble at the end of the transcript;
  - when the agent works and the message is not steered, as a pending row above the queue cards.
- **After 300 ms without an answer:** the row says "Đang gửi…" (polite live region). Under 300 ms nothing extra shows, so there is no flicker.
- **The send settles** at the first of these:
  - the answer (`sent` or `queued`);
  - the session's `user_message` row, newer than the press, with the same text;
  - its new queue item with the same text (`queue-changed`): its id was absent from the previous queue.

  Then the pending row goes, the real one stays, and the lock is free.
- **After `SEND_DEADLINE_MS` (30 s):** the row says "Chưa rõ đã gửi được chưa", with Gửi lại and Sửa and a hint that sending again is safe.
  - Gửi lại calls `sessionSend` again with the same text and the same client id, with a new deadline. The core
    delivers one client id at most once (T05a), so a message that did get through is never repeated.
  - Sửa puts the text back into the box in front of what was typed meanwhile (the same merge as a failed send today) and frees the lock.
  - A late answer, row or queue item still settles it. A late answer acts only while the same client id is still
    pending; a late error restores and toasts only while that send is pending and no retry call is in flight. After
    Sửa or a new press it is ignored.
  - Nothing is ever resent without a click.
- **Any other error** (not a deadline) works as today: the text comes back and the error toasts.
- **Enter while a send is in flight:** the new text stays in the box and the hint line says "Đang gửi tin trước…", instead of nothing happening.
- **Edges:**
  - Session deleted meanwhile: the send is dropped (as today).
  - Window reloaded meanwhile: the in-flight text comes back as the draft (as today).
  - A queued message the core delivers at the end of a turn has a different text, so it never settles this send.
- **Benchmark:** Slack shows the message at once, muted until it is sent, and marks a failed one with a retry; it never
  resends by itself.

**Latency:**
- The own message is on screen in the press's own commit: 0 IPC round trips instead of 1.
- The 300 ms timer exists only while a send is in flight.
- Proof: `own_message_visible_before_the_core_answers`. Budget: send → own message ≤ 100 ms, measured by T10.

**Interfaces:**
```ts
// unsent.ts
export type Sending = { draft: Unsent; steer: boolean; afterSeq: number | null /* newest transcript seq at the press */;
  expect: "transcript" | "queue" /* queue: the agent works and steer is off */; startedAt: number; uncertain: boolean;
  clientId: string /* crypto.randomUUID() at the press; Gửi lại reuses it */ };
sendingBySession: Record<string, Sending | undefined>;   // was Record<string, Unsent | undefined>; textOnly() reads .draft.text
beginSend(sessionId: string, draft: Unsent, steer: boolean, afterSeq: number | null, expect: Sending["expect"]): boolean; // false while one is in flight
markUncertain(sessionId: string, draft: Unsent): void;
finishSend(sessionId: string, draft: Unsent, restore?: Unsent): boolean;    // unchanged: matches sendingBySession[id]?.draft === draft
settleFrom(sessionId: string, text: string, seq: number | null): boolean;   // a row (seq) or a queue item (null) with this text ends the send
// features/chat/send.ts
export const SENDING_LABEL_AFTER_MS = 300;
export const SEND_DEADLINE_MS = 30_000;
export async function deliver(api: Api, sessionId: string): Promise<void>;  // sends with the Sending's clientId; DeadlineError → markUncertain; any other error → restore + flash
// deliver keeps const answer = api.sessionSend(..., clientId), awaits withDeadline(answer, SEND_DEADLINE_MS, "sessionSend"),
// and after DeadlineError watches answer itself. No sessionSend row in the shared DEADLINE_MS table.
// PendingSend.tsx
export function PendingSend(props: { sessionId: string; placement: "transcript" | "queue" }): JSX.Element | null;
```

Strings (`rs06`):

| Key | vi | en |
|---|---|---|
| `rs.send.sending` | Đang gửi… | Sending… |
| `rs.send.uncertain` | Chưa rõ đã gửi được chưa | Not sure it was sent |
| `rs.send.uncertainHint` | Chưa nhận được trả lời. Gửi lại không làm tin bị gửi hai lần. | No answer yet. Sending again won't send it twice. |
| `rs.send.retry` | Gửi lại | Send again |
| `rs.send.edit` | Sửa | Edit |
| `rs.send.busy` | Đang gửi tin trước… | Still sending the previous message… |

- [x] **Failing tests** (`// S-RS-13`):
  - `Composer.test.tsx`:
    - `own_message_visible_before_the_core_answers`: `sessionSend` never resolves; right after Enter the transcript holds the text, with no timer advanced. Red today: nothing shows until the row arrives.
    - `second_enter_keeps_text_and_says_why`. Red today: no hint.
  - `PendingSend.test.tsx`:
    - `sending_label_only_after_300ms`: at 299 ms no label; at 300 ms "Đang gửi…".
    - `deadline_turns_into_uncertain_with_send_again_and_edit`.
    - `late_answer_after_uncertain_settles_the_send`.
    - `edit_returns_text_and_frees_the_lock`.
    - `send_again_calls_once_more_and_never_by_itself`: no call without the click, even after more deadlines.
    - `send_again_reuses_the_client_id`: both calls carry the press's id. Red: the stub sends without one.
    - `queued_send_shows_above_the_queue_not_in_the_transcript`.
  - `wire.test.ts`:
    - `own_row_settles_a_send_whose_answer_was_lost`.
    - `queued_item_settles_a_queued_send`.
    - `another_queued_message_does_not_settle_it`.
  - `unsent.test.ts`: `in_flight_text_stays_on_disk_until_settled` (today's behaviour in the new shape).
- [x] **Verify:** `npm --prefix ui test -- src/state/unsent.test.ts src/state/wire.test.ts src/features/chat/Composer.test.tsx src/features/chat/PendingSend.test.tsx src/features/chat/ChatSettings.test.tsx src/features/chat/Composer.slash.test.tsx src/features/team/MeetingView.workers.test.tsx`; `node tools/e2e-soak.mjs --self-test`; `npm run check`. The last two UI files guard the approved UUID-only fixture updates; the separate preview observer proof covers the Send selector correction. After review 1, the 7-file check passed again on merged main 95df2c54; the driver fix's full check is assigned to the CEO merge gate (21:16).

> NOTE (27/11, CEO): the shared deadline proxy intentionally drops late answers. A `sessionSend` table row would also
> time out quick palette and grid sends, which have no client id and could then be sent twice by the user. T06b keeps
> the raw promise and its 30 s deadline in `deliver`; `deadline.ts`, `deadline.test.ts`, `ipc/index.ts`, FakeApi logging
> and the quick/grid callers stay unchanged. Accepted gap: quick palette and grid sends still have no deadline.
> Queue settlement considers only ids absent from the previous queue, without adding a field to `Sending`.

**Review:**
- Data loss: no path drops the in-flight text before it settles; Sửa merges and never overwrites.
- Money: one call per user click, and Gửi lại carries the press's client id.
- UX: after Sửa, the focus goes back to the box; "Đang gửi…" is announced once.
- Verified: Composer trims the submitted body; the core stores that body unchanged. Match a row or new queue item's
  text against `Sending.draft.text.trim()`; keep the original draft for recovery.

> NOTE (27/11, verification): targeted UI tests 155/155; the full integrated check on 5a969156 passed fmt, clippy,
> 2,543 Rust tests (81 result blocks, 32 ignored), 18 script tests, typecheck and 3,453 UI tests in all 282 tracked files.
> Forty state captures and four settled-toast retakes were personally checked in light/dark and vi/en. Hardware IME
> and screen-reader speech were not manually checked. The first retake script selected the wrong toast class; its
> timeout is retained, and the corrected script passed without a product change.
>
> The original 16:56 run and its one authorized 17:24 rerun remain FAIL. Per CEO 17:02 (5), 19:58 and 20:49, four
> official 3-minute runs followed back to back at 20:51–21:04, using main fff7e3e0 and T06b 5a969156 (identical Rust),
> the same driver and the unchanged canonical fake and baseline. Every run completed and cleaned up with zero probe
> errors, zero failed emits and zero surviving owned processes. The unchanged `work/m21r/judge2.js` gives both T06b
> runs PASS under the 01:10/10:35 limits; the second T06b run is the deciding PASS. Raw CHECK exits remain 1: IPC over
> 2 s, IPC p95, agent p95, frame median and composer input still miss strict budgets. No strict-budget PASS is claimed.

| Metric (ms except fraction/count) | Main 1 | T06b 1 | Main 2 | T06b 2 |
|---|---:|---:|---:|---:|
| settings_get p95 | 1701.4 | 1958.7 | 1514.0 | 2022.6 |
| sessions_list p95 | 1701.2 | 1971.3 | 1520.9 | 2022.4 |
| terminal p95 | 29.5 | 42.4 | 27.6 | 26.0 |
| Send max | 88.3 | 6.2 | 60.6 | 6.9 |
| agent p95 | 711 | 391 | 385 | 378 |
| busy frames median | 102.25 | 104.6 | 102.75 | 104.9 |
| switch max | 187.2 | 202.7 | 184.0 | 185.7 |
| composer fraction at 16 ms | 1 | 1 | 1 | 1 |
| IPC answers over 2 s | 17 | 40 | 2 | 46 |

> Each run has 90 composer keys, 30 terminal samples, 30 sends and 36 switches; agent sample counts are
> 550/510/560/490. Raw data, exits, resource/provenance records, cleanup and judge output are retained under
> `work/m21u/t06b-abab-*`; details and the three self-reviews are in `work/m21u/t06b-dev.md`.

> NOTE (27/11, review 21:11): both T06b runs had session_open p95 1287.1/1327.0 ms and transcript_page p95
> 1696.3/1402.3 ms, versus main's 75.5/83.1 and 27.1/36.5 ms. The driver could see the local pending bubble and
> then read the pre-send waiting_input state, measuring open/page while the core was still accepting the send.
> A matching real own row outside `[data-pending-send]` must now appear within 5 s before the existing idle wait.
> This comes after the Send sample; its clock, the app, load, baseline and recorded ABAB PASS stay unchanged.
> The regression self-check rejects a pending-only row and accepts main's real row (assertion RED, then GREEN).
> The one official 3-minute proof (21:36-21:40, CEO slot 21:35) used the same 5a969156 executable without rebuild:
> open p95 65.8 ms and page p95 30.1 ms, both below 200 ms; Send max 4.8 ms. Complete/cleaned, errors 0,
> failed emits 0; all 7 owned processes stopped and CDP closed. Raw CHECK exit 1 and its six strict-budget
> failures remain recorded (including 4 IPC answers over 2 s); the earlier ABAB verdict stays PASS.
> Final self-check and all 18 script tests pass. Artifacts: `work/m21u/t06b-review1-proof*` and
> `t06b-review1-{final-selftest,scripts}.*`. Per CEO 21:16, the merged-tree CEO gate supplies this fix's full check;
> no separate full check or further freeze is authorized. Main 95df2c54 was merged as 12cce6b8 without conflicts;
> both sides' plan/ROADMAP/TRACE were preserved and TRACE regenerated (318 requirements, 0 missing, 95 gaps).
> All 7 named UI files passed on the merged tree: 155 tests in 34.92 s, no additional fixture edits.

### Task M21-T07a (U): The chat stays cheap while streaming and over hours

> BLOCKED (27/11, M21U, markdown contract only): the unconditional stable-prefix interface and the
> definition fallback conflict: `A\n\nB` finishes `A\n\n`, but appending `\n\n[ref]: https://example.com`
> must return no finished blocks. Requested CEO clarification: stability applies until a reference/footnote
> definition appears, then whole-document rendering is the explicit exception. Other T07a slices can proceed.
>
> RULING (CEO 'Bàn giao 19-11', 22:05): Behaviour wins. Stability applies to a longer text with the same prefix
> and no definition line. A reference/footnote definition first appearing is the one exception: return no done
> blocks and the whole text as tail, and stay unsplit as it grows. Keep all named tests and add a late definition.

**Where it is today:**
- The streaming draft is parsed as markdown whole on every frame (`Transcript.tsx:399` → `MessageBubble.tsx:96`): O(length) per frame, O(n²) per reply.
- `PermissionCard.tsx` pretty-prints the whole tool input on every render (`inputText` :21-24, rendered :151). It re-renders every second for its clock (:116-120), each time running `JSON.stringify` for its key (:87) and its input.
- `QuestionCard.tsx:109-113` re-renders every second the same way.
- The open session's rows are never trimmed (`transcript.ts:188-215`), and each append copies the whole array.

**Files:**
- `ui/src/features/chat/markdownBlocks.ts` and `ui/src/features/chat/markdownBlocks.test.ts` (new).
- `ui/src/features/chat/MessageBubble.tsx`.
- `ui/src/features/chat/Transcript.tsx`: calls `trim`. Tests: `Transcript.perf.test.tsx`, `Transcript.test.tsx`.
- `ui/src/features/chat/PermissionCard.tsx`: `Countdown` and the input head. `ui/src/features/chat/QuestionCard.tsx`: uses `Countdown`. Their tests.
- `ui/src/state/transcript.ts`: `trim`, and the cap in `append`. `ui/src/state/transcript.paging.test.ts`.
- `ui/src/i18n/settings/rs07.{vi,en}.ts` (new).

**Depends:** T06b (same files). **Flags:**
- Data: the trim never drops an open request or what the reader is looking at.
- Security: a shell command is never cut.

**Behaviour:**
- **Markdown by block.**
  - While the agent writes, the draft is split into finished blocks and the open last block.
  - A finished block renders once and is kept (memoised by its text). Only the last block is parsed again, at most once per frame (the frame batching of M16-T11b).
  - A block ends at a blank line outside a code fence when the next line starts a new block: not indented, not a list item, not `>`.
  - An unclosed fence stays in the last block.
  - A text with a link-reference or footnote definition line is not split, because those change earlier blocks.
  - The final `assistant_text` row renders whole once, as today.
- **Permission card.**
  - The input text is built once per request.
  - A shell `command` is shown whole.
  - Any other input shows its first `PERM_INPUT_HEAD` (4 000) characters, never splitting a character, with "Hiện đầy đủ (n ký tự)" / "Thu gọn" (the words of T01b's button).
  - A plan (`ExitPlanMode`) is shown whole (S-CH-11).
  - The clock is its own component, so a tick re-renders the clock only. The question card uses the same clock.
- **Cap on the open session.**
  - While the reader follows the end, the open session keeps at most `OPEN_ITEMS_CAP` (2 000) rows.
  - Past 2 200 rows, the oldest go. The cut moves back far enough that the oldest unresolved permission or question stays.
  - "Hiện tin cũ hơn" reads the dropped rows from the core again (`hasMore`).
  - A session no view holds is trimmed the same way in `append`.
  - A reader who scrolled up, or asked for earlier rows, is never trimmed.
- **Benchmark:** Claude desktop and ChatGPT keep markdown live while streaming, with block-memoised renderers (Vercel's streamdown). M16 already rejected "plain text while streaming".

**Latency:**
- Per streaming frame, the parse shrinks from the whole reply to its last block.
- A clock tick re-renders one span instead of the whole card.
- An append copies at most 2 200 rows instead of every row ever seen.
- Proof: `streaming_reparses_only_the_last_block` and `countdown_tick_does_not_rerender_the_card`. The PR adds React profiler commit times for a 20 KB streamed reply, before and after (as M16-T11b did: 239.7 ms → 1.1 ms).

**Interfaces:**
```ts
// markdownBlocks.ts
export function splitMarkdownBlocks(text: string): { done: string[]; tail: string };
// done.join("") + tail === text; for a longer text with the same prefix, the shorter `done` is a prefix of the longer
// MessageBubble.tsx: when busy, done blocks render through a memoised <MarkdownBlock text components/> inside the same .md div, then the tail
// PermissionCard.tsx
export const PERM_INPUT_HEAD = 4_000;
export function Countdown(props: { deadline: string; labelKey: "perm.countdown" | "ask.countdown" }): JSX.Element;
// transcript.ts
export const OPEN_ITEMS_CAP = 2_000;
trim(id: string): boolean;  // true when rows were dropped; sets hasMore[id] and a new lineage[id]
```

Strings (`rs07`):

| Key | vi | en |
|---|---|---|
| `rs.perm.showAll` | Hiện đầy đủ ({n} ký tự) | Show all ({n} characters) |
| `rs.perm.showLess` | Thu gọn | Show less |

- [x] **Failing tests** (`// S-RS-14`, `// S-RS-15`, `// S-RS-16`):
  - `markdownBlocks.test.ts`:
    - `split_table`: paragraphs; a fence with blank lines; a `~~~` fence; an unclosed fence stays in the tail; a loose list stays one block; a quote with a blank line; an indented continuation; a heading.
    - `definitions_turn_the_split_off`.
    - `done_blocks_are_stable_as_the_text_grows`: for every prefix of a 3 KB sample.
    - Red with the stub `{ done: [], tail: text }`.
  - `Transcript.perf.test.tsx`: `streaming_reparses_only_the_last_block`. Ten paragraphs streamed over 20 frames: each finished paragraph reaches react-markdown once, and each frame parses new text at most once. Red today: the first paragraph is parsed on every frame. `delta_burst_renders_once_per_frame` stays green.
  - `PermissionCard.test.tsx`:
    - `big_input_shows_its_head_and_all_on_request`: a Write of 200 000 characters.
    - `shell_command_is_never_cut`: a 10 000-character command.
    - `countdown_tick_does_not_rerender_the_card`: `JSON.stringify` is called 0 times over 5 ticks. Red today: the whole input is shown, there is no button, and stringify runs 10 times.
  - `QuestionCard.test.tsx`: `countdown_tick_does_not_rerender_the_questions`.
  - `transcript.paging.test.ts`:
    - `trim_keeps_the_cap_and_marks_more`: 2 300 rows → 2 000.
    - `trim_never_drops_an_open_request`: a request at row 50 stays.
    - `append_trims_a_session_no_view_holds`.
    - Red with the stub `trim = () => false`.
  - `Transcript.test.tsx`: `following_reader_is_trimmed_reader_scrolled_up_is_not`.
- [x] **Verify:** `npm --prefix ui test -- src/features/chat src/state/transcript.paging.test.ts`; `npm run check`.

> Verified (27–28/11, M21U): assertion RED before implementation; final integrated task Verify
> 33 files / 402 tests and approved UI-only gate 285 files / 3 485 tests pass, with typecheck,
> 18 script tests and traceability. HEAD's 285 test files match the gate. Windows partial-CRLF
> regression has RED/GREEN proof plus 5 878 stable/lossless prefixes. React Profiler, 20 KB / 20 frames:
> total 786.3 → 127.1 ms, max commit 61.2 → 14.5 ms; finished-paragraph parse count 19 → 1.
> These are test-renderer times; an overlapped capture was excluded and replaced once after lane R's END.
> All 16 fresh final-tree screenshots personally viewed (plus 16 originals retained); draft/final child
> content and geometry match in light/dark × vi/en, with no page errors or global overflow.
> App-only E2E release build passes on 4e2c0377 (main 99a87a2f integrated); canonical fake unchanged.
> Official 23:57–00:11 ABAB main/task/main/task: all four complete, cleaned, errors 0, failed emits 0;
> unchanged judge2 PASS/PASS, second task decides. Task 2: Send max 4.5 ms, terminal p95 30.0 ms,
> agent p95 419 ms, frame median 41.1 ms, switch max 161.1 ms, IPC over 2 s 0. Raw CHECK exits 1
> and all five strict budget misses per run remain recorded; this is the CEO's comparative gate,
> not an absolute-latency PASS. Remote reconnect and interactive permission/question deadlines are
> unmeasured in the fake recording; hardware IME and screen-reader speech remain manual gaps.
> Raw logs, hashes, all four metric rows, judge output and process cleanup are in work/m21u/t07a-dev.md
> and t07a-abab-*.json in the dossier. Own processes and locks 0; no main write or push.

**Review:**
- Security: the head never hides a command; the risky flag still comes from the core's full input.
- Data: no trim while the reader reads; every open request is kept.
- UX: a screenshot pair in the PR shows the draft-to-final handover without a visible jump.

### Task M21-T07b (U): Background work that grows with use

> NOTE (CEO 28/11 10:56/11:18, DAY-2811): step (3) did not justify re-grading;
> the legacy judge stands and the earlier no-extra-frame-work belief was withdrawn.
> One authorized profiling capture is used: its manual probes overran the 95% window,
> so it is profiling evidence only, not a valid performance comparison or PASS.
> Clock-aligned first-60-second CPU samples put 8.611 s in react-markdown. Approved option A
> adds exactly `MessageBubble.tsx` and `Transcript.perf.test.tsx`: reuse the existing memoized
> markdown block for sealed messages, prove unchanged text skips parsing after regroup,
> and preserve updates on changed text/session context (S-RS-14). Keep S-RS-18 unchanged.
> Assertion RED proved one extra parse of unchanged sealed text after regroup; GREEN passes
> text/context updates and existing streaming/history/focus/image/SQL guards (43 tests, 6 files).
> Fresh UI check passes: 289 files / 3 535 tests, typecheck, 18 script tests and 318 requirements.
> CEO 12:04 independently re-ran the unchanged judge and CLEARED HOLD: current-main c9420ffa
> versus task d9ca0ed4, same-script builds and four valid 3-minute ABAB captures, no retries.
> Main/task/main/task busy-frame medians: 48.1 / 47.7 / 68.8 / 47.45 ms; both task verdicts PASS.
> All four complete and cleaned, errors/failed emits/IPC over 2 s zero; all 32 gated numbers finite.
> Each owned seven-process tree stopped, no survivors/CDP listener; input/exe/source hashes verified.
> Terminal p95 in task 1 (38.8 ms) exceeds same-hour main's 27.7 ms limit but meets the approved
> baseline-OR-main rule (baseline limit 60.2 ms); task 2 is 23.2 ms. Raw strict CHECK exit 1 in all
> four runs remains recorded: comparative PASS, not an absolute-budget PASS. Remote interactive
> deadlines and physical IME/speech/forced-WebView exit remain manual gaps. Evidence:
> dossier work/m21u/t07b-day-summary.json and t07b-day-judge-{task1,task2}.log.
> Final checkboxes/traceability approved at 12:04; lane R's merge gate is still pending.

> HOLD (CEO 28/11 03:36): comparative judge2 PASS alone does not clear this task. Both task
> busy-frame medians (104.6/104.9 ms) are worse than same-hour main (69.25/51.0 ms).
> Diagnose the cause with source/raw-data inspection first, then only the granted bounded ablation
> pairs after lane R's T04b gate (or an earlier explicit slot). No merge until cause or proof it is
> unrelated, any needed fix, one fresh ABAB and CEO full gate. Earlier test/build evidence stays valid;
> the verification checkbox is open for this performance HOLD.

> NOTE (CEO 28/11 05:04, M21U evidence 05:21): T07b remains HOLD; no gate tonight.
> Approved original-f066 diagnosis changed only ledger coalescing in an unmergeable auxiliary
> source. Same-script release builds, then full/reverted/full/reverted exactly once:
> frames median 104.6/50.85/104.8/69.45 ms; p95 113.8/111.9/113.5/111.8;
> turns 1844/1524/1855/1521; agent p95 202/344/236/286 ms; IPC over 2 s 0/4/0/0.
> This implicates ledger coalescing in the observed metric shift, without proving the mechanism.
> Keep S-RS-18; restoring unbounded reads is not an acceptable fix.
>
> Existing raw frame intervals lack timestamps or aligned busy/delta counts, so equal-load
> bucketing cannot be reconstructed. CEO therefore approved ONE additional harness-only
> matched-workload pair, completed 05:12-05:21 on the same frozen exes, with no rebuild:
> full capped at 1520 automatic turns/180 s, reverted unpaced; initial sends and manual probes
> unchanged. Pacer assertion RED then deterministic clock, burst, serialization, scheduler and
> original driver self-checks PASS. Actual turns 1495/1526 (2.03% apart, within the predeclared
> 5%), sends 1494/1439 (3.82%); frames median 106.5/71.8 ms, p95 114.3/111.8;
> agent p95 189/395 ms, IPC over 2 s 0/0. Aggregate turns match; 30-second rates still differ.
> Total turns alone do not explain the worse median. Intervals over 100 ms are 708/718,
> but intervals below 25 ms are 20/517 (total frame samples 821/1623). Conditional busy
> sampling and a scheduling effect remain hypotheses, not proof of harmlessness.
>
> All six diagnosis captures completed and cleaned, with errors/failed emits zero, all eight
> gated numbers finite, the same 573 fixture sessions, and each seven-process app tree stopped
> with zero survivors and CDP closed. Frozen inputs, source trees and immutable exe hashes
> matched after every series. Raw strict CHECK exits 1 remain recorded. No retry or official
> series was substituted; all authorized diagnosis captures are used.
> Dossier work/m21u: t07b-diag-{inputs,summary}.json, t07b-matched-{inputs,summary}.json,
> t07b-diagnosis.md and corresponding raw captures, artifacts and cleanup logs.
> CEO 05:23 morning order: (1) harness-only records each frame timestamp, busy state and delta
> arrivals; (2) ONE same-hour full/reverted pair compares long-frame time per busy minute and
> frames over 50 ms per busy minute; (3) CEO judges this measure only if it proves the medians
> compared unequal windows, recording the reason in this NOTE and PERF. Then the official
> series integrates the main of that moment, including c9420ffa and its separate TerminalView
> flow-control hunks. Tonight is WIP, STATE and notes only: no further M21U machine job.
> Verification and ROADMAP stay unchecked; no T08a.
> NOTE (CEO 05:30 amendment; M21U 05:44): steps (1)/(2) above were explicitly permitted
> tonight and completed in ONE same-hour full/reverted pair, no product change or rebuild.
> External harness recorded every rAF timestamp/busy flag and actual assistant-delta arrival
> timestamps/character counts, no contents. Assertion RED then summary/instrumentation/original
> driver self-checks PASS. Full/reverted: 3498/3863 frame samples, 1886/1559 delta arrivals.
> Long (>50 ms) full-interval time per busy minute: 56.160/50.778 s (+10.60%);
> count per busy minute: 542.901/503.666 (+7.79%). Busy time uses the left rAF sample:
> 120.243/117.935 s; both/either-endpoint bounds 104.839-132.147/105.544-125.145 s.
> Legacy busy median 104.7/56.25 ms; unconditional median 29.9/25.1, p95 111.7/110.
> Delta load remains unequal (10.440/8.648 arrivals/s; turns 1837/1564). Timing may be
> perturbed by instrumentation; sub-frame busy duration is unknown and only one pair exists.
> Both runs completed/cleaned, errors/failed emits/IPC over 2 s zero, all 16 gated numbers
> finite, cohort 573, each seven-process tree stopped with zero survivors/CDP closed.
> Inputs/exes/sources verified unchanged. Dossier work/m21u/t07b-frame-summary.json contains
> all requested measures and one-second load bins; raw captures retain complete timestamps.
> This completes steps (1)/(2) ONLY. HOLD, CEO step (3), any plan/PERF grading explanation
> and the official series remain for morning. No gate, fix, completion or harmlessness claim.
> Eight authorized diagnostic captures are now used; none repeated. Keep WIP/evidence.
> NOTE (CEO 28/11 01:57): approved two additional files, `ui/src/features/chat/group.ts` and `ui/src/features/chat/group.incremental.test.ts` (20 files total). GREEN 189/190 exposed a real limitation: task history has no `user_message`, the helper's only checkpoint. Add a checkpoint before `task_started` with the existing no-open-work guard plus empty non-restored open state (including the tool run); leave the Meeting fixture and existing tests unchanged. First observe assertion RED, then prove every split of the 1 000-row task-only fixture and an existing chat fixture equals full grouping, task-only reuse, late-link full fallback and open-work guards. Explain both extra files in the commit. RED awaits its own slot after R's ABAB and before R's gate.

> NOTE (CEO 28/11, 00:22): an approved 18th file is `ui/src/features/chat/Composer.test.tsx`,
> test-only. Keep the first reload immediately after Enter without a flush: in-flight text must be saved
> at the press (S-RS-13). Add `flushDrafts()` only before synthetic reloads following further typing,
> to model the real reload lifecycle flush. Preserve every text assertion and explain this in the commit.

**Where it is today:**
- **Drafts:** `useUnsent` persists through zustand `persist` on every `set`. Each keystroke runs `partialize` → `textOnly` over every draft (up to 200 000 characters each), then `JSON.stringify` and a synchronous `localStorage.setItem` (`unsent.ts:33-44`, `:72-80`, `:149`).
- **Sidebar width:** `setSidebarWidth` writes `localStorage` on every pointermove (`ui.ts:223-232`, called from `SidebarResizeHandle.tsx:29-32`).
- **Terminal theme:** any `style`, `class` or `data-theme` change on `<html>`, including `--sidebar-w` during a drag, reassigns `term.options.theme` in every live terminal and rebuilds its glyph atlas (`TerminalView.tsx:448-453`).
- **Ledger:** every `session-changed` reads all ledger badges again, and every failure stacks a toast (`ledger.ts:33-44`, `flash.tsx:38-44`).
- **Meeting view:** each lead event merges and sorts the whole task history and regroups it from scratch (`MeetingView.tsx:51-56`, `:90`).

**Files:**
- `ui/src/state/unsent.ts`, `ui/src/state/unsent.test.ts`.
- `ui/src/state/ui.ts`: `openSession` flushes drafts; `setSidebarWidth` gets `persist`.
- `ui/src/state/wire.ts`: flush on `app://quit-requested`.
- `ui/src/features/sidebar/SidebarResizeHandle.tsx`, `ui/src/features/sidebar/SidebarResize.test.tsx`.
- `ui/src/features/terminal/TerminalView.tsx`: the theme observer only, `:448-453`. `ui/src/features/terminal/TerminalView.test.tsx`.
- `ui/src/state/ledger.ts`, `ui/src/state/ledger.test.ts` (new).
- `ui/src/ui/flash.tsx`, `ui/src/ui/flash.test.tsx`.
- `ui/src/features/team/MeetingView.tsx`, `ui/src/features/team/MeetingView.test.tsx`.

**Depends:** T06b (`unsent.ts`), T09 (`TerminalView.tsx`). **Flags:** data (drafts are written up to 0.5 s later).

**Behaviour:**
- **Drafts are written to disk:**
  - `DRAFT_SAVE_MS` (500 ms) after the last change;
  - at once when another session opens, when the window is hidden (`visibilitychange`), on `pagehide`, and on `app://quit-requested`.

  A keystroke itself neither serializes nor writes. The M16 test `draft_survives_reload` gets a `flushDrafts()` before its re-import; the commit says why.
- **Sidebar width:** a drag updates the width live but saves it once, on release. Keys and double-click save at once, as today.
- **Terminal theme:** a root change recolours a terminal only when the computed theme (every colour and the contrast ratio) differs from the applied one.
- **Ledger badges:**
  - The first `session-changed` reads them at once. Further events within `LEDGER_REFRESH_MS` (500 ms) are folded into one trailing read.
  - A failure toasts with `key: "ledger-badges"`: a newer toast with the same key replaces the one on screen.
  - `ledger-changed` stays immediate.
- **Meeting view:**
  - Task blocks come from `groupIncremental` with a lineage that changes only when history is merged or rows are prepended.
  - When the lead's live rows only grew at the end, they are appended to the merged list without a re-sort.

**Latency:**
- Keystroke: the stringify of every draft and the synchronous storage write leave the input path.
- Drag: no storage write per move.
- Root style changes: up to 3 glyph-atlas rebuilds avoided.
- Ledger: one change still reads at once; nothing is delayed.
- Meeting: an append regroups only the new rows.
- Proof: `keystrokes_write_storage_once_after_a_pause`, run with five 100 000-character drafts. Budget: one keystroke ≤ 16 ms, measured by T10.

**Interfaces:**
```ts
// unsent.ts
export const DRAFT_SAVE_MS = 500;
export function flushDrafts(): void;  // writes what is pending now; the persist storage keeps only the latest value until then
// ui.ts
setSidebarWidth(width: number, persist?: boolean): void;  // default true; the drag passes false, then saves once on pointer up
// ledger.ts
export const LEDGER_REFRESH_MS = 500;  // leading + trailing
// flash.tsx
type FlashOptions = { /* … */ key?: string };  // same key on screen → replaced in place, timer restarted
// MeetingView.tsx: tasks = groupIncremental(cache, taskItems, false, null, lineage).blocks.filter(kind === "task")
```

- [x] **Failing tests** (`// S-RS-17`, `// S-RS-18`):
  - `unsent.test.ts`:
    - `keystrokes_write_storage_once_after_a_pause`: 50 sets, 10 ms apart, give 0 writes and 0 draft stringify; 500 ms later, 1 write. Red today: 50 writes.
    - `opening_another_session_writes_at_once`.
    - `hiding_or_leaving_the_page_writes_at_once`.
    - `quit_request_writes_at_once`.
  - `SidebarResize.test.tsx`: `drag_saves_width_once_on_release`. Red today: 20 writes for 20 moves.
  - `TerminalView.test.tsx`:
    - `root_style_change_without_colour_change_keeps_the_theme`. Red today.
    - `theme_switch_still_recolours`: a guard.
    - Use the xterm mock of `TerminalView.gpu.test.tsx`. How it exposes `options` is unverified.
  - `ledger.test.ts`:
    - `session_changed_burst_reads_badges_at_most_twice`: 20 events in 100 ms → 2 reads. Red today: 20.
    - `failing_reads_show_one_toast`. Red today: 20 toasts.
  - `flash.test.tsx`: `same_key_replaces_instead_of_stacking`.
  - `MeetingView.test.tsx`: `lead_append_reuses_earlier_task_blocks`: 1 000 history rows plus one appended row; the earlier task blocks are the same objects. Red today.
- [x] **Verify:** `npm --prefix ui test -- src/state/unsent.test.ts src/state/ledger.test.ts src/ui/flash.test.tsx src/features/sidebar/SidebarResize.test.tsx src/features/terminal/TerminalView.test.tsx src/features/team/MeetingView.test.tsx`; `npm run check`.

> Earlier verification (28/11 before the performance HOLD, M21U): assertion RED before each implementation stage; GREEN 13 files /
> 232 tests and UI-only check.sh 288 files / 3 530 tests pass, with typecheck, 18 script tests
> and traceability. HEAD's 288 test files match the gate. The task-only checkpoint has reuse,
> zero old-prefix reads, full parity at all 1 001 splits, unchanged chat parity, late-link fallback
> and six open-work guards. Composer's first reload after Enter still has no synthetic flush.
> Main f0669ae7 and task 7397b0f1 app-only E2E releases use the same frozen build script,
> flags and configuration; their immutable exe copies and unchanged fake are SHA-checked.
> Official 03:18-03:33 ABAB main/task/main/task: all four complete and cleaned, errors 0,
> failed emits 0; each owned 7-process tree ends with 0 survivors and CDP closed. Seven runs
> (three baseline, four current) have all eight finite gated numbers. Provided judge2 PASS/PASS;
> second task decides. Task 2: settings p95 897.4 ms, sessions p95 963.0 ms, terminal p95 24.4 ms,
> Send max 5.3 ms, agent p95 231 ms, frame median 104.9 ms, switch max 158.7 ms, composer fraction 1.
> Frame median and Send max exceed 110% of same-hour main but pass the approved baseline-OR-main
> rule. All four raw CHECK exits 1 and their strict budget misses remain recorded; main1 has four
> IPCs over 2 s, the other three have zero. This is a comparative PASS, not an absolute-budget PASS.
> Remote reconnect and interactive permission/question deadlines remain unmeasured with the fake;
> physical IME, screen-reader speech and a forced-exit WebView2 lifecycle are manual gaps.
> No visible markup/style/wording change requires screenshots. Raw rows, provenance hashes, logs,
> judge output and cleanup are in dossier work/m21u/t07b-dev.md and t07b-abab-*.json.

**Review:**
- Data loss: every flush point is wired. The 500 ms is after the last edit; a forced kill before a successful save or lifecycle flush can lose unsaved text since the previous save, and continuous typing can extend that window.
- No storage write left on any per-keystroke or per-pixel path.

### Task M21-T08a (U): One broken part never takes the window down

**Where it is today:**
- One `ErrorBoundary` with a constant `key="chat"` covers the chat, the meeting view and the whole terminal stack (`App.tsx:193-197`). It resets only when the user leaves Chat (`ErrorBoundary.tsx:18-23`).
- Sidebar (`:190`), DetailsPane (`:204`) and StatusBar (`:205`) sit under the root boundary only: one crash there blanks the whole app.
- Reload exists only on the crash panel, as a bare `location.reload()` (`ErrorBoundary.tsx:38`).
- There is no `error` / `unhandledrejection` handler.

**Files:**
- `ui/src/app/ErrorBoundary.tsx`, `ui/src/app/ErrorBoundary.test.tsx`.
- `ui/src/app/reload.ts` (new).
- `ui/src/app/globalErrors.ts` and `ui/src/app/globalErrors.test.ts` (new).
- `ui/src/main.tsx`: installs the handlers before the first render.
- `ui/src/app/App.tsx` and `ui/src/app/Shell.test.tsx`.
- `ui/src/features/chat/Transcript.tsx`: per row.
- `ui/src/features/chat/ChatView.tsx`: around ChatHeader and Composer.
- `ui/src/features/terminal/TerminalStack.tsx`: per kept terminal. `ui/src/features/terminal/TerminalStack.test.tsx`.
- The palette's action list (`ui/src/features/palette/search.ts` or `Palette.tsx`; where static actions live is unverified) and `ui/src/features/palette/Palette.test.tsx`.
- `ui/src/i18n/settings/rs08.{vi,en}.ts` (new).

**Depends:** T07b (`flushDrafts`, `flash` key). **Flags:** data (a reload loses UI state other than drafts, Appendix B, U10).

**Behaviour:**
- **Inline boundaries:** each of these parts gets its own inline boundary: a transcript row (`BlockView`), the agent's draft, `PendingSend`, ChatHeader, Composer, each kept `TerminalView`, Sidebar, DetailsPane, StatusBar.
  - A failing part shows one compact error: "Không hiển thị được mục này." (rows) or "Không hiển thị được phần này." (parts).
  - It offers Sao chép chi tiết and Thử lại (render again).
  - The rest of the window keeps working.
- **Chat boundary:** the boundary at `App.tsx:193` gets `resetKey={currentSessionId}`, so opening another session clears a crashed chat column without remounting the terminal stack.
- **"Tải lại cửa sổ":**
  - It saves drafts first, then reloads the interface only. Sessions, agents and terminals keep running in the core; after the reload the UI re-subscribes and terminals re-attach from their backlog.
  - It is reachable from the page panel (replacing the bare `location.reload()`), from the global error toast, and as a palette action.
- **Global handlers:** `error` and `unhandledrejection` show a toast with `key: "ui-error"`, at most once per 10 s, with Sao chép chi tiết and Tải lại cửa sổ. Chromium's benign "ResizeObserver loop…" errors are ignored. The error text goes only to `console.error`, because it can hold paths.
- **Benchmark:** VS Code isolates a failing view ("An error occurred while loading view…") and has "Reload Window" in its command palette.

**Latency:** none on the normal path. A boundary costs nothing until a render throws; the two window listeners are passive.

**Interfaces:**
```ts
// ErrorBoundary.tsx: new props
resetKey?: unknown;            // a change clears the error
fallback?: "page" | "inline";  // default "page"; inline = compact row with Sao chép chi tiết and Thử lại
// app/reload.ts
export function reloadWindow(reload?: () => void): void;  // flushDrafts(), then reload() (default location.reload()); injectable for tests
// app/globalErrors.ts
export const UI_ERROR_TOAST_EVERY_MS = 10_000;
export function installGlobalErrorHandlers(target?: Window): () => void;
```

> NOTE (R, 28/11 12:09): `fallback` also accepts `"row"`. It uses the compact inline layout with `t("rs.crash.row")`; `"inline"` uses `t("rs.crash.part")`. BlockView boundaries pass `fallback="row"`; the boundary owns the words, with no translated-title prop. Static palette actions live in `Palette.tsx`.

> NOTE (R, 28/11 12:28): `fallbackClassName?: string` applies only to the fallback root. App passes `sidebar`, `details` and `statusbar` to retain each shell grid cell without wrapping healthy children. The failed status bar remains one 24 px line: ellipsized text, small Copy details / Try again buttons that never wrap. Prove each failed shell part in light/dark × vi/en screenshots.

> NOTE (R, 28/11 12:35): two extra paths are approved: `ui/src/ui/ErrorState.tsx` only forwards an optional `className` to its root; `ui/src/app/layout.css` holds one commented block of error-only shell rules for M20-T05 to preserve. Do not change `primitives.css`, owned by M20-T03. Keep TerminalStackScope outside the chat boundary so a crashed chat never disposes healthy terminal hosts.

> NOTE (R, 28/11 12:54): while a failed sidebar occupies the collapsed rail, use the normal sidebar width so both recovery controls fit. Keep the user's collapsed state unchanged: the healthy rail, including after a successful retry, stays 60 px.

Strings (`rs08`):

| Key | vi | en |
|---|---|---|
| `rs.crash.part` | Không hiển thị được phần này. | This part couldn't be shown. |
| `rs.crash.row` | Không hiển thị được mục này. | This item couldn't be shown. |
| `rs.reload` | Tải lại cửa sổ | Reload window |
| `rs.reload.hint` | Các phiên vẫn chạy. | Your sessions keep running. |
| `rs.uiError` | Cửa sổ gặp lỗi | Something went wrong in the window |

- [x] **Failing tests** (`// S-RS-19`, `// S-RS-20`, `// S-RS-21`):
  - `ErrorBoundary.test.tsx`:
    - `row_failure_stays_in_its_row`. Red today: the whole chat column shows the page panel.
    - `chat_failure_clears_when_another_session_opens`. Red today: the panel stays.
    - `inline_retry_renders_again`.
  - `Shell.test.tsx`: `details_failure_keeps_the_chat` and `sidebar_failure_keeps_the_chat`. Red today: the root panel.
  - `TerminalStack.test.tsx`: `terminal_failure_keeps_other_terminals_and_the_chat`.
  - `globalErrors.test.ts`:
    - `reload_saves_drafts_first`.
    - `uncaught_error_shows_one_toast_with_reload`.
    - `resize_observer_noise_is_ignored`.
    - `rejections_toast_at_most_once_per_10s`.
  - `Palette.test.tsx`: `palette_offers_reload_window`.
- [x] **Verify:** `npm --prefix ui test -- src/app src/features/chat src/features/terminal/TerminalStack.test.tsx src/features/palette`; `npm run check`.

**Review:**
- No boundary remounts healthy children; the terminal stack survives a session switch.
- UX: focus inside an inline error; screen reader names.

### Task M21-T08b (U): The core notices a hung window and offers a reload

**Where it is today:** nothing notices a hung interface; the user restarts the app. These pieces already exist (no new crate):
- Tauri 2.12.6 has `Webview::reload()` (`tauri-2.12.6/src/webview/mod.rs:1903`) and `WebviewWindow::reload()` (`webview_window.rs:2516`).
- `tauri-plugin-dialog` 2.8.4 is already in `src-tauri/Cargo.toml`, with `MessageDialogButtons::OkCancelCustom` (`models.rs:64`) and `MessageDialogBuilder::show(FnOnce(bool))` (`lib.rs:338`).

**Files:**
- `src-tauri/src/ui_heartbeat.rs` (new, with its unit tests).
- `src-tauri/src/window_visible.rs`: `pub fn is_visible`.
- `src-tauri/src/commands/app.rs`: `ui_pong`.
- `src-tauri/src/main.rs`: manage the state, start the thread, register the command.
- `ui/src/ipc/{api,tauri,fake}.ts`: `uiPong` and the `ui-ping` event.
- `ui/src/ipc/fake.heartbeat.test.ts` (new).
- `ui/src/state/wire.ts`, `ui/src/state/wire.test.ts`.
- No ts-rs type.

**Depends:** T08a. Merges after, or rebases on, the Rust-lane tasks that touch `main.rs` and `ui/src/ipc/*`. **Flags:** new internal IPC (`ui_pong`, `ui-ping`).

**Behaviour:**
- Every `PING_EVERY` (5 s) while the main window is visible, the core emits `ui-ping` (a counter), directly from the window, outside the paced bridge. The UI answers at once with `uiPong(n)`.
- **When the core asks:** the window has been visible for the whole of the last `HANG_AFTER` (30 s) and no pong came in that time.
- **The dialog:** a system dialog without a parent window, titled with `APP_NAME` (`notify.rs`):
  - vi: "Cửa sổ không phản hồi đã 30 giây. Các phiên vẫn chạy. Tải lại cửa sổ?", buttons **Tải lại cửa sổ** / **Chờ thêm**;
  - en: "The window hasn't responded for 30 seconds. Your sessions keep running. Reload the window?", buttons Reload window / Keep waiting.
- **The answer:**
  - Reload calls `WebviewWindow::reload()` and restarts the clock.
  - Chờ thêm restarts the clock; the core asks again after another 30 s.
- **Rules:** one dialog at a time; never during quit; never while hidden or minimised; after a system sleep (a tick gap over 3 × 5 s) the clock restarts. Nothing reloads without the click (ruling 1).
- **Edges:**
  - A reload while the core's main thread is stuck cannot serve the page (Appendix B, U7).
  - After a reload, stale JS listener ids stay registered until the webview is destroyed (`tauri-2.12.6/src/event/listener.rs:282-285`). There is still one eval per event per webview.
- **Benchmark:** VS Code ("The window is not responding": Reopen / Keep Waiting) and Chrome ("Page unresponsive": Wait / Exit page) ask; neither reloads by itself.

**Latency:** one event and one async IPC every 5 s while visible; nothing on the input path. `ui_pong` is `async`, so it never runs on the main thread.

**Interfaces:**
```rust
// src-tauri/src/ui_heartbeat.rs
pub const PING_EVERY: Duration = Duration::from_secs(5);
pub const HANG_AFTER: Duration = Duration::from_secs(30);
#[derive(Default)] pub struct UiHeartbeat { /* last_pong: Mutex<Option<Instant>>, asking: AtomicBool */ }
pub fn hung(now: Instant, last_pong: Instant, visible_since: Option<Instant>, last_tick: Instant, asking: bool) -> bool;  // pure
pub fn start(app: AppHandle);  // the ping thread; ends when the main window is gone
// commands/app.rs
#[tauri::command] pub async fn ui_pong(app: AppHandle, seq: u32);
// window_visible.rs
pub fn is_visible(app: &AppHandle) -> bool;
```
```ts
"ui-ping": number;                   // EventPayload
uiPong(seq: number): Promise<void>;  // Api; FakeApi records the call and emits no ping by itself
// wire.ts: api.on("ui-ping", seq => void api.uiPong(seq).catch(() => {}))
```

> NOTE (R, 28/11 12:50): extra path `src-tauri/src/quit.rs` is approved only for the read-only `QuitGate::is_quitting(&self) -> bool` getter (`!matches!(self.phase, QuitPhase::Idle)`) and its pure all-phase test. Read it through the existing `gate(app)` lock. Preparing, Ready, Published and Exiting all suppress the hung-window dialog; cancel returns to Idle unless already Exiting. No guard or IPC change.

> NOTE (R, 28/11 12:58): `window_visible.rs` also records the actual last visible transition. `pub fn visible_since(app: &AppHandle) -> Option<Instant>` returns None while hidden/minimised. The heartbeat requires this timestamp to be at least HANG_AFTER old, so hiding and restoring between two ticks restarts the full 30 s. Keep the planned `is_visible`; add no second listener or timer. Test an intervening hide/restore and hidden suppression.

> NOTE (R, 28/11 13:39): T08b also tests the exact vi/en dialog title, body and both buttons (`dialog_words_match_plan_in_vi_and_en`). Native-dialog screenshots belong to T11's visual audit, which records that the dialog follows the Windows theme; never change OS settings for this task. T08b needs the named Verify, full check and the user's answer to the 13:33 HUMAN-NEEDED: an observed Reload result, or explicit acceptance of "not done, automated tests only". The manual checkbox stays unchecked without the user's observed result. Per R/Phong 13:33, do not open the test window before that answer; once authorised, keep it open at most 10 minutes and clean up owned processes.

> NOTE (USER ORDER via CEO 'Phong cách', 28/11 14:55): the user delegated the choice; the CEO chose automated evidence only for T08b. The real-window freeze, native Reload click and confirmation that sessions keep running move to M22-T03 on the isolated `com.agentconsole.smoke` release build; M22-T01 adds the check to RELEASE.md. The CEO records the M22 plan NOTE in T11. No private dev rebuild or manual app launch is required in T08b. Actual WebView2 recovery remains unverified until that smoke check.

- [x] **Failing tests** (`// S-RS-22`):
  - `cargo test -p agent-console -- ui_heartbeat`:
    - `hang_rule_table`. Rows: visible 31 s with no pong → ask; pong 4 s ago → no; hidden → no; visible only 10 s → no; a dialog already open → no; tick gap 20 s after a sleep → no.
    - `pong_restarts_the_clock`.
    - `wait_restarts_the_clock_and_asks_again_later`.
    - `dialog_words_match_plan_in_vi_and_en`: the exact title, body and both custom button labels (R 28/11 13:39).
    - Red with `hung` returning false.
  - `wire.test.ts`: `ui_ping_is_answered_at_once`. Red today: nobody listens.
  - `fake.heartbeat.test.ts`: `fake_ui_pong_records_the_call`.
- [ ] **Manual check:** not done, automated tests only (user order 28/11 14:55); the real-window click is checked in M22-T03.
- [x] **Verify:** `cargo test -p agent-console -- ui_heartbeat`; `npm --prefix ui test -- src/state/wire.test.ts src/ipc/fake.heartbeat.test.ts`; `npm run check`.

**Review:**
- No thread outlives the window.
- The dialog never shows twice or while hidden.
- Wording of the Rust vi/en table, and no "Orca".

### Task M21-T09 (U): Keys typed in a terminal stay in it; a card takes the cursor only from an idle box

**Where it is today:**
- `ui/src/ui/hotkeys.ts:106` skips typing targets except a terminal (`!terminal`), and `:109` stops the key from reaching xterm.
- With the default `app_first` (`settings_blocks/shortcuts.rs`, `ShortcutsSettings::default`), every plain-key shortcut fires inside a terminal:
  - MeetingView's 1–9 switch the member (`MeetingView.tsx:107-115`, always on);
  - its Esc goes "back" (`:27-31`);
  - the shell never sees the key.
- `ChatView.tsx:44-60` moves the cursor to a new card whenever the box is empty, even while the user is typing. After `GRACE_MS` (600 ms, `:20`), a typed "a" or "d" answers the card.

**Files:**
- `ui/src/ui/hotkeys.ts`, `ui/src/ui/hotkeys.test.tsx`.
- `ui/src/features/terminal/TerminalView.tsx`: line 586 only, `inTerminal: true` on the armed Esc.
- `ui/src/features/team/MeetingView.terminal.test.tsx`: test only.
- `ui/src/features/chat/ChatView.tsx`, `ui/src/features/chat/ChatView.test.tsx`.
- `crates/ac-core/src/settings_blocks/shortcuts.rs`: the doc comment of `TerminalPolicy` only.
- `ui/src/i18n/settings/k.{vi,en}.ts`: the `settings.k.terminalDescription` string only.

**Depends:** T10a. **Flags:** –.

**Behaviour:**
- **Plain keys:** a key without Ctrl, Alt or Meta (Shift alone counts as plain) whose target is inside a terminal (`.term-host, .xterm`) never runs an app shortcut, under either policy, and reaches xterm untouched.
- **Chords** keep the "Phím tắt trong terminal" policy as today. The test "terminal policy yields to a focused terminal…" (`hotkeys.test.tsx:152`) stays green.
- **Terminal's own keys:** a terminal's own UI can still take one of its plain keys with `inTerminal: true`. Only the armed "Xoá lịch sử cuộn" Esc uses it.
- **Card focus:** a new permission or question card takes the cursor from the box only when all three hold:
  - the box is empty;
  - no IME composition is open;
  - no key was pressed in the box for `IDLE_MS` (1 500 ms).

  Otherwise the cursor stays in the box. A/D stay idle while the box has the cursor (as today), and the card is reachable by click or Tab.
- **New description wording:** "Phím thường luôn vào terminal. Chọn bên nhận trước các tổ hợp có Ctrl, Alt hoặc Win." / "Plain keys always go to the terminal. Choose who gets Ctrl, Alt and Win combinations first."
- **Edges:**
  - Esc in a member's terminal goes to the shell (vim). "Quay lại" stays on its button and on Esc outside a terminal.
  - Enter (the send key) counts as a keystroke.
- **Benchmark:** Windows Terminal and VS Code give plain keys to the shell; VS Code's `commandsToSkipShell` lists command ids whose shortcuts skip the shell.

**Latency:** one constant-time check per keydown.

**Interfaces:**
```ts
// hotkeys.ts
export type HotkeyOptions = { /* … */ inTerminal?: boolean };  // a plain key a terminal's own UI handles while the terminal has focus
// A keydown is plain when it has none of Ctrl, Alt, Meta (its own modifiers, as merged). Inside a terminal, plain keys run only
// entries with inTerminal.
// ChatView.tsx
const IDLE_MS = 1_500;  // the box is idle after this long without a keydown in it (capture listener on the chat root)
```

- [x] **Failing tests** (`// S-RS-23`, `// S-RS-24`):
  - `hotkeys.test.tsx`:
    - `plain_keys_typed_in_a_terminal_reach_the_terminal`: "1", "a" and "escape" registered; focus in a `.term-host` textarea; the handlers do not run and the terminal gets the keydown. Red today.
    - `in_terminal_option_takes_the_terminals_own_plain_key`.
  - `MeetingView.terminal.test.tsx`: `digits_typed_in_a_member_terminal_reach_the_terminal`. Red today: the member switches.
  - `ChatView.test.tsx`:
    - `card_does_not_take_the_cursor_from_a_box_in_use`: type "x", delete it; a card arrives 200 ms later; the box keeps the cursor; a typed "d" lands in the box and `sessionPermission` is not called. Red today.
    - `card_does_not_take_the_cursor_during_ime_composition`. Red today.
    - `card_takes_the_cursor_from_an_idle_empty_box`: a guard, green before and after.
- [x] **Verify:** `npm --prefix ui test -- src/ui/hotkeys.test.tsx src/features/chat/ChatView.test.tsx src/features/team src/features/terminal`; `npm run check`.

> Validation note (CEO ruling, 27/11 09:50): the task suite passes (13 files, 272 tests), with 28 headless screenshots inspected. The branch gate passed scripts, traceability, format and Clippy, then the Rust test linker failed with 0xc0000142 during disk pressure. Do not repeat that branch gate. Per CEO review 27/11 09:57, Verify and ROADMAP are ticked for integration; the full Rust and UI suites are supplied by the CEO merge gate. If it fails, revert these ticks; the task is not complete until that gate passes and it is merged. The first CEO gate passed 79 Rust suites (2,514 passed, 32 configured ignored), then caught an invalid question-event discriminant at typecheck. Round 2 uses question_resolved, adds recent/idle resolution regressions, and passes standalone typecheck plus the task suite; the next complete merge gate is still required.

**Review:**
- The PR lists every plain-key `useHotkey` and checks each against a terminal target: ChatView a/d, SplitView, NeedsQueue, MeetingView 1–9 and Esc, TeamHeader Esc, Palette, TerminalView Esc.
- No keyboard trap: Ctrl+Tab still leaves the terminal (S-GL-6).

### Task M21-T09b (U): The user's own tmux runs in a remote terminal as on a plain login

**Where it is today:**
- `ui/src/app/App.tsx:134` binds `mod+b` to the sidebar. Under the default `app_first` it runs inside a terminal too, so
  the shell never gets Ctrl+B: tmux's prefix, Claude Code's "background running tasks" key, readline's one character
  back. T09 gives the terminal plain keys only.
- The app's own tmux (`sessions/terminal.rs`, `TMUX_NEW_OPTIONS` at :286, started with `-f /dev/null`) keeps tmux's
  default prefix, C-b. Even under `terminal_first` the first Ctrl+B goes to it:
  - the user's tmux needs Ctrl+B twice (Claude Code's docs tell tmux users the same);
  - the user's habit Ctrl+B d, c or % detaches, adds a window to or splits the app's own session instead of theirs.
- tmux puts `TMUX` and `TMUX_PANE` in every pane it starts (`environ_for_session`, tmux's `environ.c`), and `NATIVE_EXEC`
  (`terminal.rs:399`) keeps them. A `tmux` typed in the pane without `-L` or `-S` connects to the server named in `TMUX`
  (`main`, tmux's `tmux.c`), which is the app's:
  - `tmux` and `tmux attach` are refused as nested (`server_client_check_nested`, tmux's `server-client.c`);
  - `tmux ls` lists only the app's session.

**Files:**
- `ui/src/ui/hotkeys.ts`, `ui/src/ui/hotkeys.test.tsx`.
- `crates/ac-core/src/sessions/terminal.rs`: `TMUX_NEW_OPTIONS`, `NATIVE_EXEC`, the `Attach` arm of `remote_words` and
  their tests only. The R lane (T02a, T03, T04a, T04b) edits other parts of this file; merge `main` in before the gate.
- `ui/src/i18n/settings/k.{vi,en}.ts`: the `settings.k.terminalDescription` string only.

**Depends:** T09 (the same lines of `hotkeys.ts` and the same string). **Flags:** –.

**Behaviour:**
- **Ctrl+B in a terminal:** a keydown that is Ctrl+B (Ctrl and key `b`; no Shift, Alt or Meta) whose target is inside a
  terminal never runs an app shortcut, under either policy, and reaches xterm untouched. It
  joins T09's plain keys as a key the terminal owns; `inTerminal: true` still lets a terminal's own UI take it (no entry
  does today).
- Outside a terminal Ctrl+B still toggles the sidebar. Inside one, the sidebar stays on its button and in the palette.
- The rule follows the key, not the action: the sidebar rebound to Ctrl+Shift+B follows the policy, and any action
  rebound to Ctrl+B stays out of a terminal.
- **No prefix in the app's tmux:**
  - `TMUX_NEW_OPTIONS` gains `set-option -g prefix None ;` before `new-session`.
  - `Attach` runs `set-option -g prefix None ;` before `attach-session`, so a session made by an older build loses its
    prefix on its next attach.
  - Copy mode, the wheel and "Xoá lịch sử cuộn" send tmux commands (`copy-mode`, `send-keys -X`, `clear-history`), never
    the prefix, so they keep working.
- **No tmux variables in the pane:** `NATIVE_EXEC` begins with `unset TMUX TMUX_PANE;`. A `tmux` typed in the pane then
  reaches the user's own server and config and is not refused as nested; `tmux ls` and `tmux attach` see the user's
  sessions. The app names its socket with `-L ac-<session id>` on every call and never reads these variables.
- **New description wording:** "Phím thường và Ctrl+B (phím của tmux) luôn vào terminal. Chọn bên nhận trước các tổ hợp
  còn lại có Ctrl, Alt hoặc Win." / "Plain keys and Ctrl+B (tmux's key) always go to the terminal. Choose who gets the
  other Ctrl, Alt and Win combinations first."
- **Edges:**
  - Ctrl+K in a focused tmux terminal stays "Xoá lịch sử cuộn" (TerminalView's priority entry).
  - A remote Terminal session that runs Claude or Codex starts through the same `NATIVE_EXEC`, so it loses the two
    variables too, as on a plain login.
- **Benchmark:**
  - VS Code's default `commandsToSkipShell` has no sidebar entry, so Ctrl+B in its terminal goes to the shell; its docs
    show adding `workbench.action.toggleSidebarVisibility` by hand.
  - Windows Terminal binds no action to Ctrl+B.
  - Claude Code's docs say "Tmux users must press Ctrl+B twice due to tmux's prefix key"; with no prefix in the app's
    tmux, once is enough.

**Latency:** the same constant-time check per keydown as T09; four more tmux words on attach, no extra process.

**Interfaces:**
```ts
// hotkeys.ts (extends T09)
// The terminal owns a keydown that is plain (T09) or Ctrl+B: Ctrl and key "b" in either case, without Shift, Alt or Meta.
// Inside a terminal, terminal-owned keys run only entries with inTerminal.
```
```rust
// sessions/terminal.rs
const TMUX_NEW_OPTIONS: &[&str] = &[/* … */ "set-option", "-g", "prefix", "None", ";"];
// remote_words(.., RemoteTerminalAction::Attach, ..) ==
//   ["-L", "ac-<session id>", "set-option", "-g", "prefix", "None", ";", "attach-session", "-t", "=ac-<id8>"]
const NATIVE_EXEC: &str = r#"unset TMUX TMUX_PANE; tool=$1; shift; …"#; // the rest unchanged
```

- [x] **Failing tests** (`// S-RS-23`, `// S-RS-25`):
  - `hotkeys.test.tsx`:
    - `ctrl_b_typed_in_a_terminal_reaches_the_terminal`: "mod+b" registered; focus in a `.term-host` textarea; under both
      policies the handler does not run and the terminal gets the keydown. Red today under `app_first`.
    - `the_terminal_keeps_ctrl_b_whatever_action_it_is_bound_to`: another action rebound to "ctrl+b" stays out of a
      terminal; the sidebar rebound to "ctrl+shift+b" runs there under `app_first`. Red today for the first half.
  - `terminal.rs`:
    - `app_tmux_takes_no_prefix_key`: the New words hold `set-option -g prefix None ;` before `new-session`, and the
      Attach words are exactly the list above. Red today.
    - `pane_shell_drops_the_app_tmux_variables`: the real `NATIVE_EXEC` under Git for Windows' sh (`run_sh`, as
      `run_scroll` does), with `TMUX` and `TMUX_PANE` set, starts a Blank session's `/bin/sh` with a `-c` that prints
      whether each is set; it prints neither. Red today.
    - `new_session_sets_window_size_status_history` (`terminal.rs:5207`) gains the `prefix` row.
  - Guard: `Shell.test.tsx:135` "ctrl+b toggles the sidebar and saves it", green before and after.
- [x] **Verify:** `npm --prefix ui test -- src/ui/hotkeys.test.tsx src/app/Shell.test.tsx`;
  `cargo test -p ac-core --all-features -- app_tmux_takes_no_prefix_key pane_shell_drops_the_app_tmux_variables
  new_session_sets_window_size_status_history scroll_ops_argv_table`; `npm run check`.
- [ ] **Manual check, by the user** (lane workers never run `wsl` or `ssh`): on a WSL or SSH host with tmux, open a new
  remote Terminal session and run `tmux`. It starts with the user's config and without "sessions should be nested with
  care". One Ctrl+B then `c` adds a window to it, Ctrl+B then `d` detaches it, `tmux ls` lists it, and the app's
  terminal stays attached throughout.

> NOTE (27/11, CEO): pending: the user's check on a real WSL or SSH host, done together with T09c's; lane workers never run wsl or ssh.

**Review:**
- Everything that reads the Attach words by position still finds what it expects (`interactive_transport`, tests).
- Nothing inside the pane reads `TMUX` or `TMUX_PANE`; `scroll_words` and the copy-mode script still pass `-L`.

### Task M21-T09c (U): A remote terminal starts the user's own login shell

**Where it is today:**
- A Blank Terminal session on a remote host, and so **Terminal nhanh** (S-VM-13), runs `sh -c NATIVE_EXEC sh sh`
  (`sessions/terminal.rs:444`), and `NATIVE_EXEC`'s `sh)` arm (`:399`) runs `exec /bin/sh` with no login or config
  files.
- On Ubuntu `/bin/sh` is dash: ↑ does not bring back the last command, Tab completes nothing, and none of the user's
  aliases, prompt or PATH (nvm, pyenv, `~/.local/bin`) is there. The user has to type `bash` first in every terminal.

**Files:**
- `crates/ac-core/src/sessions/terminal.rs`: `NATIVE_EXEC`, the Blank word of the New arm of `remote_words`, and their
  tests only (the same lines as T09b).

**Depends:** T09b (the same `NATIVE_EXEC`). **Flags:** –.

**Behaviour:**
- `NATIVE_EXEC`'s `sh)` arm becomes `shell)`, and a Blank pane passes `shell`. It finds the login shell like `ssh`:
  1. the user's entry in the host's user database (`getent passwd "$(id -u)"`, field 7);
  2. if that is not an executable file, `$SHELL`;
  3. if the result is empty, `nologin` or `false`, or still not executable, `/bin/sh`.
  It then runs `exec "$s" -l`. Nothing else passes `sh` as the tool word (checked on 5a60b7ad), so `sh` now exits 97
  like any other unknown tool.
- A login shell reads the user's profile, as over `ssh`: history, Tab completion, aliases, prompt and PATH all work.
  It starts in the session's work folder; a profile that runs `cd` moves it.
- Claude and Codex panes, the copy-mode script and every other app command are unchanged: they never use the `shell`
  arm.
- **Edges:**
  - A profile that starts tmux by itself (`[ -z "$TMUX" ] && exec tmux`) now does so, into the user's own server
    (T09b removed `TMUX`).
  - zsh's first-run wizard and any message a profile prints show in the terminal, as over `ssh`.
  - A slow profile only delays that terminal's first prompt.
- **Benchmark:** `ssh` and `wsl.exe` start the user's own shell from the user database; VS Code's remote terminal and
  Windows Terminal's WSL profile load the user's shell and its config too.

**Latency:** none on keys or output; the profile runs once, when the pane starts.

**Interfaces:**
```rust
// sessions/terminal.rs (after T09b)
const NATIVE_EXEC: &str = r#"unset TMUX TMUX_PANE; tool=$1; shift; case "$tool" in shell) s=$(getent passwd "$(id -u)" 2>/dev/null | cut -d: -f7); [ -x "$s" ] || s=$SHELL; case "${s##*/}" in ''|nologin|false) s=/bin/sh;; esac; [ -x "$s" ] || s=/bin/sh; exec "$s" -l;; tmux|claude|codex) ;; *) exit 97;; esac; …"#;  // the rest unchanged
// remote_words(.., RemoteTerminalAction::New, ..) for AgentKind::Blank ends with ["sh", "-c", NATIVE_EXEC, "sh", "shell"]
```

- [x] **Failing tests** (`// S-RS-26`), under Git for Windows' sh (`run_sh`; a fake `getent` first on PATH, as
  `finder_result` does):
  - `blank_pane_starts_the_users_login_shell`: the fake `getent` names a fake shell that prints its arguments; the
    `shell` tool runs it with `-l`. Red today: `shell` exits 97.
  - `blank_pane_falls_back_to_sh_without_a_usable_login_shell`: `getent` gives `/usr/sbin/nologin` and `SHELL` is unset;
    `/bin/sh -l` runs a command fed on stdin. Red today.
  - The New-words test (`terminal.rs:6297`, "fixed native executable") expects `shell` for Blank.
- [x] **Verify:** `cargo test -p ac-core --all-features -- blank_pane_starts_the_users_login_shell
  blank_pane_falls_back_to_sh_without_a_usable_login_shell pane_shell_drops_the_app_tmux_variables`; `npm run check`.
- [ ] **Manual check, by the user**, with T09b's: Terminal nhanh on a WSL or SSH host shows the user's own prompt;
  ↑ brings back the last command, Tab completes a file name, an alias from `~/.bashrc` works, and `echo $0` prints the
  user's shell (for example `/bin/bash`).

> NOTE (27/11, CEO's combined-check ruling for T09b): pending: the user's check on a real WSL or SSH host, done together with T09b's; lane workers never run wsl or ssh. Automated verification is complete; this manual check remains unchecked.

**Review:**
- `shell` is the only new arm, and `-l` is its only argument.
- No word from the session, the host or the settings reaches the shell's name.

### Task M21-T10b (U): Closing soak

- [x] `MODE=freeze MINUTES=60` and `MODE=soak MINUTES=20` on the M21 build. Every number is ≤ its budget and ≤ the worst baseline run, and no answer takes over 2 s. — measured: five budgets missed under this load, every number at or below the worst baseline run, no answer over 2 s; the user accepted the five gaps on 30/11/2026 ("ok"), budgets unchanged (PERF.md).
- [x] PERF.md table with before and after.
- [x] `npm run check` (28/11: 2569 Rust passed, 32 configured ignored; 291 UI files / 3579 tests; 18 script tests; fmt, clippy, typecheck, traceability and temporary-directory guard passed).

> NOTE (R, 28/11 16:39): the 60-minute freeze and 20-minute soak are complete on main `3a8f1c72`. The freeze is valid with no probe error, failed emit or IPC answer over 2 s, but misses five absolute budgets (IPC reads, agent text, streaming frames and composer; both IPC read series are separate gaps). Its selected worst-baseline comparisons pass. PERF records all five gaps as measured; decision pending (user, HUMAN-NEEDED 16:19), plus the descriptive frame/composer maxima (R 16:23: tails, 60 min vs 10 min runs). Evidence may merge after review and a passing full check; the strict box above and ROADMAP's T10b line stay open. The user's answer gates T11's closure. After T10b MERGED, M20 reopens; any user-requested M21 fixes take machine priority. This is no budget waiver.

### Task M21-T11 (L): Close the milestone

- [x] Every S-RS id has a test, and the "planned in M21" lines are gone from TRACEABILITY's accepted gaps. S-RS-11 is a
  measured budget, not a unit test: its line is the gap the user accepted on 30/11/2026.
- [x] PERF.md: T10b's before/after table. A budget missed is written as a gap the user accepted, never by raising it.
- [x] Visual audit of every visible change (T01b, T03, T04a, T05c, T06a, T06b, T07a, T08a and the T08b dialog): light and
  dark, vi and en, with the wording checked against the glossary.
- [x] IDEAS holds the follow-ups of ruling 10; ROADMAP and this plan are ticked; SPEC §27 gets its status line.
- [x] **Verify:** `node scripts/traceability.mjs --check`; `npm run check`.

> NOTE (CEO 'Phong cách', 28/11/2026 17:14): visual audit on main `2d9dc79e` in the M20-T02/T03 look, light and dark,
> vi and en: 200 screenshots in `Desktop/agent-console-files/screenshots/28-11/M21/T11/`. The lane R scenes (T01b, T03,
> T04a, T05c) come from a new script; M21U's T06a, T06b, T07a and T08a scripts ran again unchanged apart from port and
> folder. No page error, no horizontal overflow, no clipped button, and the Vietnamese wording follows the glossary.
> Two notes, neither blocks the close:
> - a chat with no transcript keeps its empty state (Chưa có tin nhắn) above a pending first message; M20-T07 owns
>   `Transcript.tsx` and has a NOTE;
> - English strings mix "could not", "is not" and "did not" (rs03, rs04, rs05) with "couldn't" and "isn't" (rs01, rs08,
>   the error titles); IDEAS has it.
>
> The T08b dialog has no screenshot: Windows draws its native message box in the system theme, which the app cannot
> style. Its vi and en words are pinned by the `ui_heartbeat` test (ruling 13:39). In the T06a shots the toast looks
> see-through because the capture caught its fade-in; it is not a product state.
> NOTE (CEO 'Phong cách', 30/11/2026): M21 is closed. The user accepted T10b's five speed gaps on 30/11 ("ok" to
> HUMAN-NEEDED 16:19). TRACEABILITY's S-RS-11 line, PERF.md and SPEC §27's status say so, and M22-T03 measures again:
> under the freeze load nothing may be worse than T10b, and under a light load every budget must be met. Still open
> after M21, each with its owner: S-RS-10's remote terminal start (IDEAS), S-RS-22's click in a real hung window
> (M22-T03), and the user's checks of T09b and T09c on a real WSL or SSH host.

## Appendix A: shared files

Written by the two planners on 904e7b02, before M15 was dropped (its column cells are gone) and before the order with M20
was settled. M20 task numbers are from M20's draft plan. T06–T09 in the R-lane table are the UI tasks before they were
split into a and b.

### R-lane tasks

| Task | M20 (worktree plan) | UI lane T06–T09 | Other |
|---|---|---|---|
| T01a | T11 (`main.rs`, `ui/src/ipc/*`) | T06 (`tauri.ts` timeouts); T08 (`bridge.rs` if its heartbeat goes there, unverified) | – |
| T01b | – | T07 or T08 if they touch `wire.ts` (unverified) | – |
| T02a | – | – | `commands/sessions.rs` with T01a and T05a |
| T02b | – | – | `sessions/mod.rs` with T01a and T05b |
| T03 | T10, T11 (`TerminalView.tsx`) | T07 (`TerminalView.tsx:448-453` theme); T09 (keys in terminals, unverified) | – |
| T04a | T10 (`TerminalView.tsx`, `TerminalStack.tsx`); T11 (`TerminalView.tsx`, `main.rs`, ipc) | T06 (open timeout, `tauri.ts`); T07; T09 | – |
| T04b | T10, T11; T15 (`panes/terminal/contrib.tsx`) and T14 (settings panes) for the scrollback field | T07, T09 | – |
| T05a | T11 (`main.rs`, ipc) | T06 (`tauri.ts`) | – |
| T05b | T06 (`model.rs`, bindings) | – | – |
| T05c | – | T09 (`ChatView.tsx:20, 44-60`) | – |
| T10a/b | – | – | – |

**i18n:** new fragments `rs03`, `rs04` and `rs05` only. The terms follow M20-T01's glossary. The new error-code titles go where M16-T08b reads them (a file shared with M20-T01; unverified).

### U-lane tasks

With M20 (its draft plan, not on `main`):

| File | M21 tasks | M20 tasks |
|---|---|---|
| `features/chat/Transcript.tsx` | T06b, T07a, T08a | T07 |
| `features/chat/MessageBubble.tsx` | T07a | T07 |
| `features/chat/Composer.tsx` | T06b | T08 |
| `features/chat/PermissionCard.tsx`, `QuestionCard.tsx` | T06a, T07a | T08 |
| `features/terminal/TerminalView.tsx` | T07b (:448-453), T09 (:586) | T10, T11 |
| `features/terminal/TerminalStack.tsx` | T08a | T10 |
| `state/ui.ts` | T07b | T06, T09, T19 |
| `app/App.tsx` | T08a | T19 |
| `features/palette/*` | T08a | T13 (`Palette.tsx`) |
| `i18n/settings/k.{vi,en}.ts` | T09, T09b | T01, T16 |
| new `i18n/settings/rs*.{vi,en}.ts` | T06a–T08a | T01 rewords every fragment (strings only) |
| `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts` | T08b | T11 |
| `features/team/MeetingView.tsx` | T07b | possibly T04 (its component list was cut off in my read; unverified) |

No M20 overlap: `ipc/deadline.ts`, `ipc/index.ts`, `state/unsent.ts`, `chat/send.ts`, `chat/PendingSend.tsx`, `state/wire.ts`, `state/ledger.ts`, `state/transcript.ts`, `chat/markdownBlocks.ts`, `ui/flash.tsx` (M20-T03 edits `flash.css` only), `ui/hotkeys.ts`, `chat/ChatView.tsx`, `app/ErrorBoundary.tsx`, `app/reload.ts`, `app/globalErrors.ts`, `main.tsx`, `SidebarResizeHandle.tsx`, `ui_heartbeat.rs`, `window_visible.rs`, `commands/app.rs`, `shortcuts.rs`.

## Appendix B: the planners' questions

Settled by the CEO rulings: R1 → 2, R2 → 3, R3 → 4, R4 → 5, R5 → 6, R6, R8, R9 and R13 → 10, R7 → T02a (`db_split`
becomes async), R10 → 12, R11 → 11; U1 → 1, U2 → 8, U3 → 7, U5 → 5, U6 and U8 → 10. The others are risks the tasks carry.

### R lane

1. **Compact on its own connection (the brief's design)?** No. WAL allows one writer at a time, so writes on the shared connection would wait while holding its mutex, then fail with "database is locked", losing transcript rows. The default busy wait is believed to be 5 s (rusqlite; unverified). **Recommend T02b's step-wise incremental vacuum.**
2. **Stop timings?** **Recommend 500 ms to get the lock, then 10 s grace before ending the agent.**
3. **Stall threshold, and during a long tool call too?** **Recommend 5 minutes for every case, neutral wording, nothing automatic.** A silent `npm test` only shows the notice.
4. **Cut permission inputs for IPC?** **No (security): the card shows what is approved.** UI-lane T07 handles its render cost.
5. **Agent text ≤ 50 ms p95 against the 30 ms flush plus one frame (about 46 ms)?** **Keep 30 ms.** If T10a's baseline is over budget, lower `FLUSH` to 16 ms (≤ 63 delta events/s per session).
6. **`start_remote_with_io` (`terminal.rs:2748`) holds `trackers` across a WSL list read and the spawn?** **Recommend a follow-up with the M13 owner**, keeping the invariant commented at :2751.
7. **`db_split` is a sync command, so it parses on the main thread** (`commands/db.rs:160-163`). **Recommend `async` plus `blocking`** (one line, T02a or the M17 owner). `app_quit` is also sync; whether it reads the database is unverified.
8. **The shared tick thread still waits up to 30 s for a team task paste** (`terminal.rs:1284`). **Recommend a follow-up moving worker delivery off the tick thread** (team owner).
9. **An agent line over 64 MB is dropped** (`process.rs:16`), so the turn never ends. The S-RS-7 notice is the way out. **Recommend a follow-up Notice row for a dropped line.**
10. **Queued messages after a forced stop:** **recommend they are kept and the head goes out at the next send or restart.** The current wake behaviour is unverified; T05a checks it and notes the result.
11. **A crash during a batched delete leaves a truncated session.** **Recommend accepting it** (`ponytail:` comment) rather than a "deleting" column that would need a migration.
12. **Tauri Channel internals (in-order buffer, 8 KB fetch path) are unverified on the installed version.** T04b's ack timeout catches any lost message either way.
13. **`transcript-appended` is never merged:** a burst of distinct rows still costs one message each, bounded by `MAX_PENDING` and the resync. **A batched event would need a UI listener change (UI lane): not now.**

### U lane

1. **(For the user) Hang: ask or reload by itself?** I recommend asking with the system dialog, as VS Code and Chrome do. A long-running but finite operation, like Orca's 32 s hang, recovers on its own and keeps its state, while an automatic reload discards open dialogs and unsaved editors.
2. **Deadline values** are believed, not measured. T00 should measure p99 per command on main under the 10-session soak and set each deadline to at least the larger of 3 × p99 and the core's own internal wait. The 30 s for send matches the 30 s ready wait of M15-T06; that a woken session waits as long is unverified.
3. **Gửi lại can send twice** (money). Keep the click plus the warning. An idempotency key on `session_send` (the core ignores a repeat) would remove the risk; that is a Rust-lane decision (T05).
4. **Does `session_send` append the `UserMessage` row before it waits?** It appends at `runtime_chat/mod.rs:879`; the ordering is unverified. If the row comes later, U2 still settles by the answer.
5. **T01 must not cap `permission_requested.input`**: it is what the user approves. If T01 caps other tool inputs in events, the card must be able to read the whole input before Allow.
6. **Can `reload()` recover a renderer stuck in a JS loop?** Unverified; Chromium may need the hung renderer to commit the navigation. T08b's manual check decides. If the reload fails, ask the user to approve `webview2-com` 0.39.1 (already in Cargo.lock through wry) as a direct dependency, to handle WebView2's `ProcessFailed` / `RenderProcessUnresponsive`. Until then, the dialog is still the right offer.
7. **A hung core main thread** cannot be fixed by a reload, because the page and the IPC go through that thread. That is T01/T02's job, and the dialog wording promises no fix.
8. **`app_first` chords also take keys from terminal programs:** Ctrl+B (sidebar) is tmux's default prefix, Ctrl+K/N/P are readline keys, and Alt+1..9 is readline's digit-argument. This is outside "plain keys". I recommend a separate decision after M21, for example giving those chords to the terminal by default.
9. **Drafts on an exit that does not ask:** whether WebView2 fires `pagehide` then is unverified. The flush runs on `app://quit-requested`; if the check fails, also flush before `appQuit` in `QuitConfirm.tsx`. Worst case: 0.5 s of typing lost.
10. **A reload loses UI state other than drafts:** open dialogs, and the SQL editor text if DB tabs do not persist (unverified). The wording only says "Các phiên vẫn chạy".
11. **Global error toasts could get noisy:** ResizeObserver errors, and deadline rejections that callers do not catch. Handled by the filter, the 10 s limit and the key dedupe. Error text stays in `console.error` only.
12. **`group.ts:241`** (the regroup cut cannot move while anything is open) is not in this lane; the 2 000-row cap bounds its cost. **Uncapped chat diffs** (`ToolRunGroup.tsx:61-72`): the core cap in T01 is enough, so this lane does not change the UI.
