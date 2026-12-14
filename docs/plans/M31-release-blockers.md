# M31 — Chat, status and terminal release blockers

> **Status:** written on 09/12/2026. On that day the owner refused to release 0.3.0 until the main functions are proven.
> A backend audit then compared Termplex's chat, terminal, status and recovery code (on `main` ecf0ab0c) with the
> reference app's backend, and the release blockers outside accounts were split into this milestone. Every line
> reference below was read again on `main` 91a3a92e.
>
> **Release:** every task blocks 0.3.0, together with M30. M22-T03, T04 and T05 run after M30 and M31, on a build that
> has both.
>
> **Mock gate:** none. The new surfaces reuse rows the app already has: the limit row and the missing-conversation row
> are transcript lines (`Line` in `ui/src/features/chat/Transcript.tsx`), the held queue is the queue header of
> `QueueCards.tsx`, and the asleep line is the terminal's line notice (`TerminalView.tsx`). All use M28's look.

**Source:** the owner's refusal of 0.3.0 on 09/12/2026 and the decision that followed the backend audit.

## Goal

After this plan, the main chat, status and terminal paths say what happened and never lose work without a word:

1. **Usage numbers are right.** Claude's 5-hour and 7-day usage come from the windows the CLI reports, not from a field
   it leaves out.
2. **A usage limit is seen.** A turn stopped by a limit says so in the transcript, with the reset time when the CLI gives
   one. The limit is kept on the session, the queue stops, and the toast says "limit", not "finished".
3. **The queue never sends into trouble.** After a limit, a failed turn, a crash or a Stop, queued messages wait. The
   queue header says why and offers Resume.
4. **A broken conversation can be left.** When the agent exits, the error shows the agent's last stderr lines. When the
   saved conversation is gone, the transcript says so and offers "Start a new conversation".
5. **Claude terminal sessions keep their conversation** on every way they start again: wake, the tab reopened, Restart,
   and after the app restarts.
6. **Toasts reach a user who is away.** A finished turn in the open session counts as unread, and toasts, while the
   window is in the background, minimised or in the tray.
7. **Proven.** A fake-agent test in CI and a live test with the real CLIs show that a chat remembers its conversation
   after the app restarts.
8. **Smaller fixes that users meet at once.**
   - Stop does not send the next queued message.
   - A normal quit does not mark terminal sessions as failed.
   - Viewing a stopped terminal session starts nothing.
   - Closing the tab of a running agent asks first, even when the agent looks idle.
   - A permission or question that arrives while the session waits or starts shows "Needs you".
   - A crash leaves a trace that the next start points to.

## The CEO decided (09/12/2026)

1. **Codex terminal resume is not in 0.3.0.** M31-T04 stays Claude-only.
   - No fixture proves `codex resume <id>`, or where a local Codex writes its rollouts. `CODEX_ROLLOUT_LAYOUT`
     (`hosts/conversation.rs`) is marked as an assumption, and `fixtures/protocol/ubuntu/conversation-codex-2404.json`
     is synthetic.
   - M30-T06's release text says it: a Codex terminal session starts a new conversation after it restarts, and a
     Codex chat keeps its conversation. T04 hands that sentence to M30-T06.
   - T10's question tells the user that Codex may not continue.
   - Codex terminal resume comes in 0.3.1, after a live run proves `codex resume <id>` (Later).
2. **Both forms of "No conversation found".** In stream-json mode Claude may print the line on stderr or put it in a
   startup `result`'s `errors`. T03b detects both, as the reference app does. Its live check records which one
   happens. If neither does, the check fails and T03b stops with `> BLOCKED:`.
3. **Either outcome of `--resume` on the Claude session id is acceptable.** The app does not pass `--fork-session`, and
   the runtime already records whatever `init` reports (`SessionStarted` sets `agent_ref`). T06's live test prints both
   ids. If they differ, its `agent_ref` assertion is dropped and the codeword assertion stays.
4. **The Codex rate-limit error is recognised by request id.** The text an API-key account gets from
   `account/rateLimits/read` is not recorded, so T02a matches the reply by its request id, not by its text.
5. **A live test never points anything at the real login folder.** If M30-T05a's launch guard refuses the live tests
   in a testing build, T06 stops with `> BLOCKED:`, and the guard's testing rule is settled with M30.
6. **A queue held by a usage limit does not resume by itself.** The user presses Resume, as in the reference app. The
   transcript's limit row says when the limit resets.

No new dependency is needed.

## What the code is today (read on `main` 91a3a92e, 09/12/2026)

**1. Claude usage reads a field the CLI does not send.**
- `crates/ac-core/src/agents/claude.rs:407-417` makes a `RateLimit` only from `rate_limit_info.rateLimitType` together
  with a top-level `rate_limit_info.utilization`.
- The recorded `allowed` events carry the numbers only inside `unifiedWindows`:
  `fixtures/protocol/claude-subagent.jsonl:2` has `five_hour` 0.14 and `seven_day` 0.69, and no top-level
  `utilization`. `claude-mode.jsonl`, `claude-question.jsonl` and `claude-plan.jsonl` have the same shape.
- So an ordinary reading is dropped. Only an `allowed_warning` (which repeats the window at the top level, as in
  `claude-deny.jsonl`) reaches the status bar, and a high reading then stays until the next warning.
- PROTOCOLS `:48` documents the top-level field only.

**2. A usage limit is invisible, and the queue is spent into it.**
- The adapters already turn a limit into `AgentEvent::LimitReached` (`event.rs:202`; Claude `claude.rs:441-450`, Codex
  `codex.rs:350-364`), and the runtime appends it to the transcript.
- Nothing in `ui/src` renders `limit_reached`: `ui/src/features/chat/group.ts:540` lists the events that are not shown,
  and `limit_reached` has no case either.
- `sessions.limit_json` (migration `0026_agent_switch.sql:28`) is read into `Session.switch.limit`
  (`db/agent_switch.rs:189-225`) but nothing writes it, except the copy made during a switch (`db/agent_switch.rs:83`).
- Codex's `error` notification for `usageLimitExceeded` is dropped (`codex.rs:386`), and its text with it.
- The limited turn ends with `TurnCompleted`, so the session goes to WaitingInput:
  - `notify_rules.rs:41-47` toasts "Finished its turn and is waiting for you".
  - `on_agent_callback` (`runtime_chat/mod.rs:2296-2299`) drains the queue, and the next queued message goes straight
    into the limit.
- **An error at a turn's end holds the queue without a word.** A failed turn ends with `TurnCompleted`, then `Error`
  (`claude.rs:451-473`, `codex.rs:365-379`).
  - The drain runs on another thread (`drain_queued`, `runtime_chat/mod.rs:1537-1601`). When the `Error` lands first,
    the send is refused ("queued turn is no longer ready", `:1090-1118`), and the refusal is only a debug log
    ("queued message retained", `:1588`).
  - When the drain wins, the message goes into a session that is about to show Error.
  - The queue header keeps saying "sent when the agent finishes its turn".
- **Codex on an API key shows an error at every start.** The adapter asks `account/rateLimits/read` (request id 3,
  `codex.rs:1103`). Any reply that carries `error.message` becomes `AgentEvent::Error` (`codex.rs:218-221`) before the
  id is looked at, so the refusal an API-key account gets turns the new session into Error.

**3. A chat whose saved conversation is gone stays broken, and stderr is dropped.**
- `LineProcess::spawn` reads stderr only to log it at debug level (`agents/process.rs:339-343`). `Exited` carries just
  a code.
- A Claude chat resumes with `--resume <agent_ref>` (`claude.rs:611-613`), a Codex chat with `thread/resume`
  (`codex.rs:1095-1099`).
- When that conversation no longer exists, the agent ends at once: Claude prints
  `No conversation found with session ID: …`, Codex answers `no rollout found for thread id …` (PROTOCOLS `:336`).
- The session shows Error. The hint (`HintLine.tsx:19-47`) reads only `error` events, and it offers Restart, which
  resumes the same missing conversation again. Nothing clears `agent_ref`, so every later message fails the same way.

**4. Local Claude terminal sessions never get their conversation back.**
- `terminal_command` (`sessions/terminal.rs:1296-1322`) adds `--resume` only when the session has an `agent_ref`, and no
  local Claude terminal ever records one.
- `hooks/lifecycle.rs:297` says "no resume on wake", against PROTOCOLS `:295`.
- M30-T04a plans `--session-id <id>` at the first start and `--resume <id>` when `claude_transcript_exists` finds it, in
  the start path. M31-T04 builds on that and does not plan it again.
- Codex terminals start plain `codex` (`terminal.rs:1315`).
  - M30-T04c adds `find_thread` and `codex resume <id>`, but only after `restart_on_choice`.
  - No fixture proves `codex resume <id>` or the local rollout layout: `hosts/conversation.rs` calls
    `CODEX_ROLLOUT_LAYOUT` an assumption, and `fixtures/protocol/ubuntu/conversation-codex-2404.json` is synthetic.
  - Codex terminal resume is not in 0.3.0 (CEO decision 1).

**5. The core never hears that the window lost focus.**
- `SessionService.focused` (`sessions/mod.rs:172`) is set when a chat opens (`open`, `:1779-1790`) and when the window
  calls `session_focus` (`src-tauri/src/commands/sessions.rs:152-160`).
- Nothing clears it on blur. `WindowEvent::Focused` (`src-tauri/src/main.rs:57-68`) only tells the notifier.
- An append to the open session is therefore marked seen while the window is in the background, minimised or in the
  tray (`sessions/mod.rs:1930`, `db/sessions.rs:710-731`).
- `should_notify` asks for `unread` before a finished-turn toast (`notify_rules.rs:41-46`), so that toast never comes.
- `bell` has the same gap (`sessions/mod.rs:325-347`).

**6. Nothing proves that a resumed chat remembers.**
- `crates/ac-core/tests/live_agents.rs` runs one turn per agent and never restarts the Core.
- `crates/ac-core/tests/recovery.rs:722` (`clean_shutdown_keeps_running_chat_recoverable_as_sleeping`) proves the
  state after a restart, not the conversation.

**Majors.**
- **Stop sends the next queued message.**
  - `ChatRuntime::interrupt` (`runtime_chat/mod.rs:1426-1466`) leaves the queue alone.
  - The interrupted turn ends with `TurnCompleted`, and `on_agent_callback` drains it (`:2296-2299`).
- **A normal quit marks running local terminal sessions as failed.**
  - `Core::shutdown` (`lib.rs:772-790`) stops them, and the kill ends their process with code 1.
  - `process_exited` (`terminal.rs:2276-2388`) checks `shutting_down` only for remote sessions. A local one goes through
    `RuntimeReporter::exited` (`sessions/mod.rs:360-372`): an `exited` row and `ProcessExited`, so Error, shown as
    "Exited · code 1".
  - `crates/ac-core/tests/terminal_runtime.rs:626-646` accepts Error.
- **Viewing a stopped terminal session starts a new agent by itself.**
  - `TerminalService::attach` (`terminal.rs:3425-3464`) starts a Terminal-mode session whose PTY is not alive.
  - The view opens on mount (`TerminalView.tsx:738-740`), so a sleeping, exited or recovered session starts again
    when it is shown.
  - This path skips `Core::wake_session`'s launch guard and its clearing of the user-stopped mark (`lib.rs:667-678`).
  - `terminal_runtime.rs:852-884` (`attach_after_exit_restarts`) asserts the old behaviour.
- **Closing the tab of an idle-looking terminal session ends its agent with no question.**
  - `requestCloseTab` (`ui/src/features/tabs/closing.ts:26-45`) asks only in `BUSY` states (starting, working,
    needs_permission: `SleepConfirm.tsx:7`).
  - A Claude or Codex terminal at its prompt is WaitingInput, so it is put to sleep without a word.
- **A permission or question in WaitingInput or Starting is not "needs you".**
  - `next_state` (`sessions/state.rs:52-59`) moves to NeedsPermission only from Working.
  - A request that comes after the turn's end (a background task) or during start leaves the session WaitingInput or
    Starting, with no orange state and no permission toast.
- **No panic hook, so a crash leaves no trace.**
  - Nothing calls `std::panic::set_hook`. The only `catch_unwind` is `src-tauri/src/background_scheme.rs:44`.
  - The log is non-blocking (`src-tauri/src/logging.rs`), so its last lines can be lost.
  - The next start does not know that the last run ended badly.

## What the reference app does (paths in its source, read-only)

- **Usage windows:** `src/main/claude/structured/lifecycle/claude-structured-acquisition-message.ts:23-56`. It reads
  `unifiedWindows.five_hour` and `.seven_day`, and uses the top-level `utilization` only for the window that
  `rateLimitType` names.
- **Limit and queue:**
  - `src/shared/native-chat/transcript/continuation/native-chat-usage-limit-cut.ts:13-50` shows a usage-limit cut in
    the transcript.
  - `src/main/native-chat/agent-session-journal/queued-messages/queued-message-pause.ts:12` defines a queue pause with
    a reason: `stopped`, `failed`, `cleared` or `restarted`.
  - `src/shared/agent-session/requests/agent-session-queued-message-wire.ts:12-13` carries that pause to the window.
  - `src/renderer/src/components/native-chat/queue/NativeChatQueueHeader.tsx:46-48` shows "Paused" and Resume.
- **Stderr and missing conversations:**
  - `src/main/provider-process/provider-stderr-tail.ts:4` keeps the last 8192 characters of stderr.
  - `src/main/claude/sdk-transport/claude-stream-json-exit-error.ts:14-29` matches the whole line
    `No conversation found with session ID: <uuid>`, in the stderr tail and in a startup `result`'s `errors`.
  - `src/main/codex/structured/threads/codex-structured-thread-open.ts:42-51` treats a thread-open error that ends with
    `no rollout found for thread id <id>` as "saved conversation missing".
- **Terminal resume:**
  - `src/shared/agent-launch/startup/agent-resume-argv.ts:18-30` builds `claude --resume <id>` and
    `codex resume <id>`.
  - `src/renderer/src/store/terminals/sleep/terminal-pane-hibernation.ts:84-110` resumes a terminal that slept.
- **Toasts:** `src/main/notifications/notification-delivery-service.ts:200-208` always toasts for an unfocused window.
- **Crash:** `src/main/runtime/agent-session/records/agent-session-runtime-end-record.ts:185-206`. Each run writes a
  start record and an end record, and a missing end record means a crash.
- **Requests that end a turn:** `src/main/claude/structured/turns/claude-session-state-turn-over.ts`.

## Global constraints

- **AGENTS.md.** Every task follows it:
  - Test first: write the RED test, run it, and see it fail for the stated reason.
  - The core has no tauri, and `src-tauri` commands only convert arguments and call the core.
  - IPC types are defined once in Rust with `#[derive(TS)]`. `ui/src/bindings/` is generated (`export_bindings`) and
    never edited.
  - No `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`. Every new command gets a FakeApi in the same task.
- **Logins (owner rule).**
  - No task or test runs `claude logout`, `codex logout` or `/logout`, signs in, or writes a login file.
  - Tests never touch the user's real repos or the real `~/.claude` and `~/.codex` folders: fake-agent tests run in
    temp folders (`tempfile::TempDir`).
  - The live tests of T03b and T06 run only with `AC_LIVE=1` and are `#[ignore]`d otherwise. They use the machine's
    existing login read-only, like the other tests in `live_agents.rs`: no account, no `CLAUDE_CONFIG_DIR` or
    `CODEX_HOME` set by the test, no sign-in and no sign-out.
- **No migration.** The limit goes in `sessions.limit_json`, which exists (migration 0026). The queue hold is kept in
  memory, like `stalled_since` (`sessions/mod.rs:64-70`).
- **No new dependency.** The stderr tail is a `String`. The panic hook uses `std::panic::set_hook` and
  `std::backtrace::Backtrace`. The marker file is written with `std::fs` and `serde_json`.
- **Text is never guessed.** A limit comes from the CLI's structured fields only (S-SW-11). The one exception is the
  missing-conversation line of T03b: one exact, anchored line per CLI, the same match the reference app makes. The
  stderr tail is shown to the user and is never parsed for anything else.
- **Strings.**
  - Every string goes through `t()` in vi and en.
  - Each task adds its own fragment `ui/src/i18n/settings/m31t<task>.{en,vi}.ts` (for example `m31t02b.en.ts`), which
    `ui/src/i18n/index.ts:8-9` picks up by itself.
  - Words follow `docs/design/GLOSSARY.md`: cuộc trò chuyện, Khởi động lại, Đánh thức, Đang ngủ, Đã thoát, Cài đặt,
    new-style tone marks, “ ” quotes.
  - A transcript notice is `notice.<key>` or `notice.<key>|<param>`, shown with `{handle}`
    (`ui/src/features/chat/group.ts:558-565`). The app's name is `{app}` (`ui/src/i18n/index.ts:37`).
- **Look and screens.** Every UI task is checked on fake data (`npm --prefix ui run dev`) at **1536×816 CSS px,
  DPR 1.25**, light and dark, and the screenshots go in the PR.
- **Shared files.**
  - These files are shared with M30: `SPEC.md`, `TRACEABILITY.md`, `ROADMAP.md`, `ARCHITECTURE.md` and `PROTOCOLS.md`.
    Merge `main` in before review.
  - When a task changes a SPEC requirement, the new wording (Appendix A) lands in the same commit, with a test that
    cites the id, and `node scripts/traceability.mjs --check` passes.
  - New ids: S-CH-19, S-CH-20, S-TM-7 and S-RS-27. S-CH-18 is taken by M26's plan.
- **Names.** The reference app is never named in code, strings, docs or commits.
- **Builds.** The full check and the live tests run on the machine set aside for heavy builds, or in CI.

## Review focus

- **The queue (T02b, T07).** After a limit, a failed turn, a crash or a Stop, nothing in the queue is sent until the user
  acts (Resume, Steer now, or a message of their own). A message the user sends always goes. Read every path into
  `drain_queued` with that question.
- **No silent start (T09).** No view, resync or reopen starts a terminal agent. Only Restart, Wake and the session menu
  do, and they go through `Core::wake_session`.
- **Conversations (T03b, T04).** `agent_ref` is cleared only by the user's "Start a new conversation", never by itself.
  A terminal or chat that can resume does.
- **The stderr tail (T03a).** It is bounded (8192 characters), shown under the error, and kept out of logs at info
  level.
- **Live tests (T03b, T06).** They run with `AC_LIVE=1` only, on the existing login, read-only, with no logout anywhere.

## Order

| Task | Lane | Size | Depends | Shares a function with M30 | Release |
|---|---|---|---|---|---|
| T01 Claude usage reads every window | R | S | — | — | 0.3.0 |
| T02a A limit is kept and named; no "finished" toast | R | M | T01 | — | 0.3.0 |
| T02b The queue waits after a limit or a failed turn, and says so | R+U | M | T02a; M30-T04a | `on_agent_callback` (M30-T04a) | 0.3.0 |
| T03a The agent's last stderr lines in the error | R+U | S | T02b; M30-T05a | `LineProcess::spawn` (M30-T05a) | 0.3.0 |
| T03b A missing conversation is named; Start a new conversation | R+U | M | T03a | — | 0.3.0 |
| T04 Claude terminal sessions resume on every path | R | S | M30-T04a | terminal start (M30-T04a) | 0.3.0 |
| T05 Away from the window counts as away | R | S | — | — | 0.3.0 |
| T06 Proof: a chat remembers after the app restarts | R + L | M | T03b | — | 0.3.0 |
| T07 Stop holds the queue | R+U | S | T02b | — | 0.3.0 |
| T08 A normal quit is not a failure | R | S | — | — | 0.3.0 |
| T09 Viewing a terminal session starts nothing | R+U | M | T08; M30-T04c | `TerminalView.tsx` restart (M30-T04c) | 0.3.0 |
| T10 Closing a running agent's tab asks | U | S | T09, T04 | — | 0.3.0 |
| T11 A request while waiting or starting needs you | R | S | — | — | 0.3.0 |
| T12 A crash leaves a trace | R+U | S | — | — | 0.3.0 |

- One PR per task. The blockers (T01 to T06) come first, then the majors (T07 to T12).
- Three chains share files and run in order:
  - the chat chain T01 → T02a → T02b → T03a → T03b → T06, then T07;
  - the terminal chain T08 → T09 → T10;
  - T04, which waits for M30-T04a.
- T05, T11 and T12 share no function with any other task, in M31 or M30, and may run beside either chain.
- **M30's files.** Each task has a "Touches M30 files" line. Where M30 changes the same function, the task waits for
  that M30 task (Depends). Elsewhere it only merges `main` in before review. The command registrations in
  `src-tauri/src/main.rs` and the methods in `ui/src/ipc/{api,fake,tauri}.ts` are append-only on both sides.

---

## Tasks — release 0.3.0

### Task M31-T01 (R): Claude usage reads every window

**Why this task exists:** "What the code is today" 1. The status bar shows no Claude usage for ordinary turns, and a high
reading never comes down.

**Size:** S. **Risk:** a wrong percentage in the status bar. **Depends:** —.

**Touches M30 files:** `crates/ac-core/src/agents/claude.rs`. M30-T03a changes the spawn's environment
(`claude.rs:787-792`). This task changes only the `rate_limit_event` branch of `parse_line`, so there is no order.
`docs/architecture/PROTOCOLS.md` is also shared: this task edits `:48` and "Usage limits", M30 edits `:296` and `:336`.

**Files:**
- Core: `crates/ac-core/src/agents/claude.rs` (`parse_line` and its tests).
- Docs: `docs/architecture/PROTOCOLS.md` (`:48`, and one line under "Usage limits" C4 at `:751`), SPEC S-ST-1's test
  citation through TRACEABILITY. Also this plan and ROADMAP.

**Interfaces.**

```rust
// claude.rs: one RateLimit per window the event reports. Every entry of `unifiedWindows` whose `utilization` is a
// number gives one, with that entry's own `resetsAt`. The top-level `utilization` gives one for `rateLimitType` only
// when `unifiedWindows` has no entry of that name. used_percent = utilization * 100; resets_at = RFC 3339 of resetsAt.
fn rate_limits(info: &Value) -> Vec<AgentEvent>;
```

**Rules.**
- The order is the order of `unifiedWindows`, then the top-level window. The runtime records each one
  (`usage.record`, `usage.rs:20-58`, an upsert on account and window), so a later low reading replaces a high one.
- The limit logic (`st.limit` from the top-level `status`, `claude.rs:418-430`) does not change.

- [x] **Failing tests** (all in `claude.rs`'s test module):
  - `claude_usage_reads_every_window`, cites S-ST-1.
    - Setup: line 2 of `fixtures/protocol/claude-subagent.jsonl` through `parse_line`.
    - Expected: two `RateLimit` events: `five_hour` at 14.0 (within 1e-9) with `resets_at` the RFC 3339 of
      1795002000, and `seven_day` at 69.0 with 1795053600.
    - RED: today there is none, because the line has no top-level `utilization`.
  - `claude_usage_keeps_a_top_level_window_the_list_does_not_name`.
    - Setup: the `seven_day_opus` row of `fixtures/protocol/limits/claude-limit-model.jsonl`. Its `unifiedWindows` has
      `five_hour` and `seven_day`, and no `seven_day_opus`.
    - Expected: `five_hour`, `seven_day` and `seven_day_opus` (100.0), each once.
    - RED: today only `seven_day_opus`.
  - `claude_usage_does_not_count_a_window_twice`.
    - Setup: a `claude-deny.jsonl` warning row, where `seven_day` is both at the top level and in the list.
    - Expected: exactly one `seven_day` event, at 84.0.
    - RED: this one passes today. It guards the new rule: write it, then check that it still passes after the change.
- [x] **Step:** see the first two fail for their reason, then write `rate_limits` and call it from the
  `rate_limit_event` branch.
- [x] **Step:** in the same commit, change PROTOCOLS `:48` to the `unifiedWindows` shape with the rule above, and add
  under C4: "An `allowed` event carries its numbers in `unifiedWindows` only (recorded)."
- [x] **Verify:** `cargo test -p ac-core --all-features claude_usage`, the existing `claude_allowed_warning_is_not_a_limit`
  and `claude_limit_*` tests, and the full check in CI.

### Task M31-T02a (R): A limit is kept and named; no "finished" toast

**Why this task exists:** "What the code is today" 2. The limit already reaches the transcript as `LimitReached`, but it
is not kept on the session and its toast says the turn finished. A Codex API-key session starts in Error.

**Size:** M. **Risk:** a limit that sticks after it ended; a missing toast. **Depends:** T01.

**Touches M30 files:**
- `agents/claude.rs` and `agents/codex.rs`: `parse_line` only. M30-T03a changes the spawns.
- `sessions/runtime_chat/mod.rs`: `on_inbound` and the start of a turn in `send_locked_admitted`. M30-T03a changes
  `start_locked_with`, and M30-T04a adds `release_off_account`.
- `sessions/mod.rs`: a new `set_limit`. M30-T03c removes `set_account`, and M30-T04a changes `bind_launch_account`.
- `model.rs`: `NotifyKind`. M30-T04b adds `AccountsSettings`.
- No shared function, so there is no order. Merge `main` in before review.

**Files:**
- Core: `crates/ac-core/src/agents/{event.rs,claude.rs,codex.rs}`, `crates/ac-core/src/agent_switch/brief.rs` (the
  `LimitReached` match at `:414`), `crates/ac-core/src/agents/fixtures.rs` (only if its match needs the field),
  `crates/ac-core/src/sessions/{mod.rs,runtime_chat/mod.rs}`, `crates/ac-core/src/db/agent_switch.rs` (one write),
  `crates/ac-core/src/notify_rules.rs` and `crates/ac-core/src/model.rs` (`NotifyKind`).
- Tauri: `src-tauri/src/notify.rs` (`on_session`).
- Tests: `crates/ac-core/tests/chat_send.rs` (one test), and the unit tests named below.
- UI: generated `ui/src/bindings/` only. No UI code changes: T02b renders the row.
- Docs: SPEC S-SW-11 (first half of its Appendix A text), PROTOCOLS "Usage limits" (one line). Also this plan and
  ROADMAP.

**Interfaces.**

```rust
// event.rs: the CLI's own words about the limit. Claude: the `result` text; Codex: `turn.error.message`.
LimitReached { window: Option<String>, model: Option<String>, resets_at: Option<String>,
               #[serde(default)] #[ts(optional)] message: Option<String> }

// sessions/mod.rs: writes `sessions.limit_json` (a LimitHit as JSON, or NULL) and announces the session when it changed.
pub(crate) fn set_limit(&self, id: &str, limit: Option<&LimitHit>) -> Result<()>;

// model.rs
pub enum NotifyKind { Permission, TurnDone, Error, Exited, Bell, Limit }

// notify_rules.rs: `limited` is "the session has a kept limit" (Session.switch.limit is Some).
pub fn should_notify(prev: SessionState, next: SessionState, unread: bool, limited: bool, window_focused: bool,
                     open_session: Option<&str>, session_id: &str, prefs: &NotifyPrefs,
                     settings: &NotificationsSettings) -> Option<NotifyKind>;
```

**Rules.**
- **Keep.** `on_inbound` writes the limit with `set_limit` when it sees `LimitReached`, before it appends the event:
  `LimitHit { agent: <the session's agent>, window, model, resets_at, observed_at: now }`. The adapters send
  `LimitReached` before the turn's `TurnCompleted` (`claude.rs:441-450`, `codex.rs:350-364`), so the session already
  carries the limit when it becomes WaitingInput.
- **Clear.** The limit goes (`set_limit(id, None)`) when the next turn starts: a user message, a queued message or
  Resume, in `send_locked_admitted` once the turn is handed to the agent. A turn that the limit stops again sets it
  again. A switch already replaces it (`db/agent_switch.rs:83`).
- **Toast.** When `next` is WaitingInput after Working or NeedsPermission, with `unread` and `prefs.turn_done`, the kind
  is `Limit` when `limited`, else `TurnDone`. `notification_text`: `Limit` is "Hit its usage limit" (en) and
  "Đã hết hạn mức" (vi). `Notifier::on_session` passes `session.switch.limit.is_some()`.
- **Codex's text.** The `usageLimitExceeded` `error` notification stays silent (`codex.rs:386`), because `turn/completed`
  carries the same message in `turn.error.message` (`fixtures/protocol/limits/codex-limit-reached.jsonl`). That is
  where `message` comes from.
- **The rate-limit read.** A reply whose id is `st.pending_rate_read` (`codex.rs:25`, set to 3 at `:988`) and that
  carries `error` clears `pending_rate_read` and is logged at debug level ("rate limits not available"). It is never an
  `Error`. The match is by request id, not by text, because no fixture records an API-key refusal. Errors on every
  other id stay `Error`.

- [x] **Failing tests:**
  - `a_limit_is_kept_on_the_session_until_the_next_turn` (`crates/ac-core/tests/chat_send.rs`, cites S-SW-11).
    - Setup: the harness of `chat_send.rs:31-110` on `fixtures/protocol/limits/claude-limit-rejected.jsonl`.
    - Expected after the turn: `Session.switch.limit` has window `five_hour`, `resets_at` set, and agent Claude. The
      transcript has `limit_reached` with `message` "You've hit your 5-hour limit · resets 2:30pm".
    - Then a second send: the limit is gone from the announced session before that turn's first output.
    - RED: `switch.limit` stays `None`, and there is no `message`.
  - `codex_limit_keeps_the_cli_text` (`codex.rs` tests).
    - Setup: replay `codex-limit-reached.jsonl` through `parse_line`.
    - Expected: `LimitReached.message` starts with "You've hit your usage limit".
    - RED: the field does not exist.
  - `a_rate_limit_read_error_is_not_a_session_error` (`codex.rs` tests).
    - Setup: `pending_rate_read = Some(3)`, then the line
      `{"id":3,"error":{"code":-32600,"message":"not available for API key accounts"}}`.
    - Expected: no `Inbound::Event(AgentEvent::Error { .. })`, and `pending_rate_read` is `None`. The same line with id 2
      still gives `Error`.
    - RED: today it is an `Error` (`codex.rs:218-221`).
  - `a_limited_turn_toasts_as_a_limit` (`notify_rules.rs` tests, cites S-NT-1).
    - Expected: `should_notify(Working, WaitingInput, true, true, false, None, "s", …)` is `Some(NotifyKind::Limit)`;
      with `limited` false it is `TurnDone`; with `prefs.turn_done` false it is `None`.
    - RED: there is no `limited` parameter and no `Limit`.
  - `se_system_language_notification_text` (`notify_rules.rs:94`) gets `NotifyKind::Limit` in its list.
- [x] **Step:** see each fail, then implement. Run `export_bindings`. `AgentEvent.ts` and `NotifyKind.ts` change.
- [x] **Step:** in the same commit, add the first half of S-SW-11's Appendix A text (kept limit, toast), and one line in
  PROTOCOLS "Usage limits": "An error reply to `account/rateLimits/read` (an API-key account) is ignored."
- [x] **Verify:** the named tests, `cargo test -p ac-core --all-features limit`, `cargo test -p agent-console notify`,
  and the full check in CI.

### Task M31-T02b (R+U): The queue waits after a limit or a failed turn, and says so

**Why this task exists:** "What the code is today" 2: the queue is spent into a limit, and a failed turn holds the queue
with no word. The reference app pauses its queue with a reason and a Resume button (cited above).

**Size:** M. **Risk:** a queue that never sends again; a queue that sends into an error. **Depends:** T02a, M30-T04a.

**Touches M30 files:**
- `runtime_chat/mod.rs`, `on_agent_callback`: M30-T04a stops an off-account chat at its turn's end. This task waits for
  M30-T04a.
- `drain_queued`, `queue_send_now_inner` and `send_locked_admitted`: no M30 task changes them.
- `src-tauri/src/main.rs` and `ui/src/ipc/{api,fake,tauri}.ts`: append-only.

**Files:**
- Core: `crates/ac-core/src/model.rs` (`QueueHold`, `Session.queue_hold`), `crates/ac-core/src/sessions/mod.rs` (the
  memory map and its merge), `crates/ac-core/src/agents/{mod.rs,claude.rs,codex.rs}` (`Inbound::TurnFailed`), and
  `crates/ac-core/src/sessions/runtime_chat/mod.rs`.
- Tauri: `src-tauri/src/commands/sessions.rs` (one command) and `src-tauri/src/main.rs` (its registration).
- Tests: `crates/ac-core/tests/chat_send.rs`, the adapter unit tests.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/features/chat/{group.ts,Transcript.tsx,QueueCards.tsx}`,
  `ui/src/features/statusbar/chips.ts` (export `resetOf`), tests `ui/src/features/chat/Transcript.test.tsx` and a new
  `ui/src/features/chat/QueueCards.test.tsx`, and `ui/src/i18n/settings/m31t02b.{en,vi}.ts`.
- Docs: SPEC S-CH-6, new S-CH-20, the rest of S-SW-11 and the §23 status note; ARCHITECTURE §6.1 (`:412`). Also this
  plan and ROADMAP.

**Interfaces.**

```rust
// model.rs: why the queue is not sending (S-CH-20). T07 adds Stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QueueHold { Limit, Failed }

// model.rs, in Session, next to `stalled_since`; memory only.
#[serde(default, skip_serializing_if = "Option::is_none")]
#[ts(optional)]
pub queue_hold: Option<QueueHold>,

// sessions/mod.rs: kept in `SessionEvents` like `stalled` (:64-70), merged in `set_watchdog_flag` (:132-153) and dropped
// in `forget` (:115-130); the window hears of a change.
pub(crate) fn set_queue_hold(&self, id: &str, hold: Option<QueueHold>);
pub(crate) fn queue_hold(&self, id: &str) -> Option<QueueHold>;

// agents/mod.rs: an adapter sends it right before the `TurnCompleted` of a turn that failed. Not for a limit (that is
// LimitReached) and not for an interrupted turn.
Inbound::TurnFailed

// runtime_chat/mod.rs: lifts the hold, then sends the first queued message the way Steer now does
// (`queue_send_now_inner`).
pub fn queue_resume(&self, id: &str) -> Result<Vec<QueuedMessage>>;
```

- Command: `session_queue_resume(id) -> Vec<QueuedMessage>`.
- Api: `sessionQueueResume(id: string): Promise<QueuedMessage[]>`.
- FakeApi: clears the fake session's `queue_hold`, then does what its `sessionQueueSendNow` does with the first item.

**Rules.**
- **Set.**
  - `LimitReached` sets `Limit` (in `on_inbound`, with T02a's `set_limit`).
  - `Inbound::TurnFailed` sets `Failed`, in `on_agent_callback`, before the `TurnCompleted` that follows starts the
    drain.
  - An `Error` event, or an `Exited` with a code other than 0, also sets `Failed`. These cover a crash and an error in
    the middle of a turn.
- **Where the adapters send `TurnFailed`.**
  - Claude: in the `result` branch, when `is_error` is true, the turn is not limited, and it is not the interrupted shape
    (`error_during_execution` with an empty `result`). This is the same test that decides the `Error` at
    `claude.rs:458-473`.
  - Codex: in `turn/completed`, when `status` is `failed` and the turn is not limited (`codex.rs:370`).
- **Hold.** `drain_queued` returns at once while `queue_hold(id)` is set, for a turn's end and for a released
  maintenance hold alike. It logs at debug level ("queue held").
- **Lift.** The hold goes when:
  - the user sends a message that is not from the queue (`send_locked_admitted` with no queue delivery);
  - Steer now is pressed on a card (`queue_send_now_inner`);
  - Resume is pressed (`queue_resume`);
  - Clear all empties the queue.
  A wake, a Restart or a turn's end does not lift it.
- **After the app restarts** there is no hold: it is memory only. Nothing drains then until a turn ends, and a turn
  starts only from the user, which would lift a hold anyway.
- **Transcript.** `group.ts` turns `limit_reached` into a new block `{ kind: "limit", item }`. `Transcript.tsx` renders
  it as a `Line` marked `bad`:
  - The text is the title, a " · ", and the reset.
  - The title is `m31t02b.limitModel` when `model` is set, else `m31t02b.limitWindow` when `window` is set, else
    `m31t02b.limit`.
  - `{window}` is `status.window.<window>` when that key exists (5-hour, 7-day, 7-day (Opus)), else the raw name.
  - The reset comes from `resetOf` (`chips.ts`, now exported): `m31t02b.backAt` before the reset, `m31t02b.backNow`
    after it, and `m31t02b.resetUnknown` without one.
  - The detail line is the CLI's `message`, when there is one.
- **Queue header.** `QueueCards` reads the session's `queue_hold`.
  - With a hold, the header is `m31t02b.heldLimit` or `m31t02b.heldFailed` (`{n}` items).
  - A Resume button (`m31t02b.resume`, tooltip `m31t02b.resumeTip`) calls `sessionQueueResume`. Clear all stays.
  - Without a hold, the header is `queue.header` as today.

**Strings** (`m31t02b.{en,vi}.ts`):

| Key | en | vi |
|---|---|---|
| `m31t02b.limit` | Usage limit reached | Đã hết hạn mức |
| `m31t02b.limitWindow` | {window} usage limit reached | Đã hết hạn mức {window} |
| `m31t02b.limitModel` | Usage limit reached for {model} | Đã hết hạn mức của {model} |
| `m31t02b.backAt` | back at {time} | có lại lúc {time} |
| `m31t02b.backNow` | it may be available again | có thể đã có lại |
| `m31t02b.resetUnknown` | reset time unknown | chưa rõ lúc có lại |
| `m31t02b.heldLimit` | {n} queued, paused: usage limit reached | {n} tin nhắn đang chờ, đã tạm dừng vì hết hạn mức |
| `m31t02b.heldFailed` | {n} queued, paused: the last turn failed | {n} tin nhắn đang chờ, đã tạm dừng vì lượt trước gặp lỗi |
| `m31t02b.resume` | Resume | Gửi tiếp |
| `m31t02b.resumeTip` | Send the first queued message now | Gửi ngay tin nhắn đầu tiên đang chờ |

- [x] **Failing tests:**
  - `a_limit_holds_the_queue` (`chat_send.rs`, cites S-CH-20 and S-SW-11).
    - Setup: the harness on `limits/claude-limit-rejected.jsonl`, with one message queued while the turn runs (the
      interrupt gate of `chat_send.rs:52`).
    - Expected after the turn: the fake's stdin log never gets the queued text, the queue still holds it, and the
      announced session has `queue_hold: Some(Limit)`. Then `queue_resume` sends it, and `queue_hold` is `None`.
    - RED: today the queued text is sent into the limit.
  - `a_failed_turn_holds_the_queue_and_says_so` (`chat_send.rs`, cites S-CH-20).
    - Setup: a replay built in the test (the pattern of `setup`) whose `result` row has `is_error: true` and
      `result: "API Error: 500"`, and one message queued during the turn.
    - Expected: `queue_hold: Some(Failed)` is announced, the queued text is not sent, and a user `send` lifts the hold.
    - RED: there is no hold. Today the message is either sent into the failing session or kept with a debug log only.
  - `process_crash_sets_error_and_keeps_queue` (`chat_send.rs:437-466`) also expects `queue_hold: Some(Failed)`.
  - `claude_failed_turn_says_so_before_it_ends` and `codex_failed_turn_says_so_before_it_ends` (adapter tests).
    - Expected: `Inbound::TurnFailed` comes right before `TurnCompleted` for `FAILED_RESULT` and for a failed
      `turn/completed`. It does not come for a limited turn, an interrupted one, or a success.
    - RED: the variant does not exist.
  - UI:
    - `a_limit_row_names_the_window_and_the_reset` (`Transcript.test.tsx`): "5-hour usage limit reached · back at
      14:30", with the CLI text under it, in en and in vi.
    - `the_held_queue_says_why_and_resumes` (`QueueCards.test.tsx`): both holds, the Resume call on FakeApi, and the
      plain header without a hold.
    - RED: nothing renders `limit_reached`, and the header has no hold.
- [x] **Step:** see each fail, then implement. Run `export_bindings`.
- [x] **Step:** in the same commit, put the SPEC wording (Appendix A: S-CH-6, S-CH-20, S-SW-11 and the §23 note) and the
  ARCHITECTURE §6.1 row for `session_queue_resume`. Run `node scripts/traceability.mjs --check`.
- [x] **Step:** screenshots of the limit row and both held headers, light and dark.
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/features/chat/QueueCards.test.tsx src/features/chat/Transcript.test.tsx`,
  typecheck, and the full check in CI.
  - Done as written, with these notes.
    - The hold is set in `on_inbound` (which `on_agent_callback` calls before a `TurnCompleted` starts the drain), for
      `LimitReached`, `TurnFailed` and `Error`. An exit other than 0 holds only when the app did not cause it: the
      same test that makes it Error (not while the session is Sleeping, not while the app quits).
    - `drain_queued` checks the hold after M30-T04a's `release_after_turn`, so an off-account chat still stops at its
      turn's end; Resume or the user's message then starts it on the new choice.
    - A message of the user's own lifts the hold at its turn's start, before the first byte (the turn may end before
      the write returns), and also when a maintenance backlog queues it, so that it still goes.
    - SPEC: S-CH-6's sentence and S-CH-20 leave out Stop and its example; T07 adds them with Stop's hold.
    - Outside the list: `Session { .. }` literals (`db/sessions.rs`, a test in `sessions/terminal.rs`, tests in
      `src-tauri/src/{bridge,notify}.rs`), the `Inbound` matches of `agents/fixtures.rs` and
      `tests/live_agents.rs`, and `team/mod.rs`'s `failed_adapter_wait`, which now sees `TurnFailed` first.
      `TRACEABILITY.md` is regenerated.

### Task M31-T03a (R+U): The agent's last stderr lines in the error

**Why this task exists:** "What the code is today" 3. An agent that fails at start, with a bad config, a missing
conversation or a refused flag, shows "Process exited (code 1)" and nothing else. What it said goes to a debug log.

**Size:** S. **Risk:** a secret printed on stderr reaching the transcript. **Depends:** T02b, M30-T05a.

**Touches M30 files:**
- `agents/process.rs`, `LineProcess::spawn`: M30-T05a changes it (`env_remove`). This task waits for M30-T05a.
- The Claude and Codex spawns: M30-T03a changes their environment, which is earlier in the M30 order.
- M30-T07a's source guard `every_cli_spawn_is_in_the_account_matrix` lists the callers of `LineProcess::spawn`. If it
  has merged, add `spawn_with_tail` to its list in this task.

**Files:**
- Core: `crates/ac-core/src/agents/{process.rs,event.rs,claude.rs,codex.rs}`, `crates/ac-core/src/sessions/mod.rs` and
  `crates/ac-core/src/sessions/runtime_chat/mod.rs` (only the `Exited` literals), and `crates/ac-core/src/bin/fake_agent.rs`
  (`AC_FAKE_STDERR`).
- Tests: `crates/ac-core/tests/chat_send.rs`, and `process.rs` unit tests.
- UI: generated `ui/src/bindings/`, `ui/src/features/chat/{Transcript.tsx,HintLine.tsx}`, `Transcript.test.tsx` and `C5Errors.vi.test.tsx`. No new
  strings.
- Docs: SPEC S-CH-8. Also this plan and ROADMAP.

**Interfaces.**

```rust
// process.rs
pub const STDERR_TAIL_MAX_CHARS: usize = 8192;
/// The last STDERR_TAIL_MAX_CHARS characters of what the process wrote on stderr, whole lines where it can.
#[derive(Default)] pub struct StderrTail { /* String */ }
impl StderrTail { pub fn push(&mut self, line: &str); pub fn text(&self) -> Option<String>; /* None when empty */ }

impl LineProcess {
    /// `spawn`, and `on_exit` also gets the stderr tail. The exit waits for stderr's end at most EXIT_DRAIN.
    pub fn spawn_with_tail(program: &Path, args: &[String], cwd: &Path, env: &[(String, String)],
                           on_line: Box<dyn FnMut(String) + Send>,
                           on_exit: Box<dyn FnOnce(Option<i32>, Option<String>) + Send>) -> Result<LineProcess>;
}
// `spawn` keeps its signature and calls `spawn_with_tail`, dropping the tail: auth.rs and the tests are unchanged.

// event.rs
Exited { code: Option<i32>, #[serde(default)] run_id: Option<String>,
         #[serde(default)] #[ts(optional)] stderr_tail: Option<String> }
```

**Rules.**
- The Claude and Codex chat spawns (`claude.rs:798`, `codex.rs:1013`) use `spawn_with_tail`. They put the tail in
  `Exited` only when the code is not 0; a clean exit carries none.
- Each stderr line is still logged at debug level as today. The tail is never logged above debug.
- **Transcript.** An `exited` row with a code other than 0 and a tail is shown like an error: the title is
  `terminal.exitedCode`, the detail is the tail, and the row is `bad`. Without a tail it stays the plain notice of
  today.
- **Hint.** `lastError` (`HintLine.tsx:19-25`) also takes the newest `exited` row with a code other than 0. The Error
  hint then reads "Process exited (code 1) · Send a message to retry", with Restart.
- **Fake.** `AC_FAKE_STDERR=<text>` writes `<text>` and a newline to stderr before anything else, also before
  `AC_FAKE_CRASH_AFTER=0` exits.

- [x] **Failing tests:**
  - `stderr_tail_keeps_the_last_8192_characters` (`process.rs` unit).
    - Setup: 20 KB of lines pushed.
    - Expected: the text is at most 8192 characters, and it ends with the last line, whole.
    - RED: there is no `StderrTail`.
  - `a_crash_shows_what_the_agent_printed` (`chat_send.rs`, cites S-CH-8).
    - Setup: `AC_FAKE_STDERR="config broken: bad key"` and `AC_FAKE_CRASH_AFTER=0`.
    - Expected: the transcript's `exited` has code 3 and a `stderr_tail` containing "config broken: bad key".
    - RED: no field, and stderr only goes to the log.
  - UI:
    - `a_failed_exit_shows_the_agents_last_words` (`Transcript.test.tsx`).
    - `the_error_hint_names_a_failed_exit` (`C5Errors.vi.test.tsx`, which renders `HintLine`): state error, only an `exited` row
      with code 1.
    - RED: the row has no detail, and the hint has no title.
- [x] **Step:** see each fail, then implement. Run `export_bindings`. Put the S-CH-8 wording (Appendix A).
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/features/chat/Transcript.test.tsx src/features/chat/C5Errors.vi.test.tsx`,
  typecheck, and the full check in CI.
  - Done as written, with these notes.
    - `spawn_with_tail` also takes `env_remove`, after `env`: M30-T05a's chat spawns call `spawn_removing_env`, so the
      tail variant carries its list. `spawn_removing_env` is `spawn_with_tail` dropping the tail, and `spawn` is
      unchanged. The source guard `every_cli_spawn_is_in_the_account_matrix` also looks for the new name.
    - An end the app asked for carries no tail. `LineProcess::kill_tree` and `ProcessKiller::kill_tree` mark a running
      agent as ended by the app. Stop's forced end goes through `taskkill` and exits with code 1, so without the mark
      its plain "Process exited (code 1)" turned red with whatever the agent had printed
      (`an_exit_the_app_caused_carries_no_stderr`). Sleep and quit close the job, which ended the fake with code 0 in
      the tests.
    - The secret rule is tested: `a_crash_shows_what_the_agent_printed` records every log line at info level and above
      in its test binary and fails when the stderr text is among them. Logging the tail at info once made it fail.
    - The agent starts when its session is created, so `setup_with` (`chat_send.rs`) puts `AC_FAKE_STDERR` in the
      fake's environment from that first start.
    - SPEC S-CH-8 also says that an end the app caused shows no stderr.
    - Outside the list: `crates/ac-core/tests/source_guards.rs` (the guard line above), ARCHITECTURE §5.1 (Appendix B
      names T03a), `TRACEABILITY.md`, which is regenerated, and `ui/src/features/chat/Composer.test.tsx`: the fake's
      `s-a2` ends with an error and then an exit with code 3, so its hint now names the exit, the newest problem.

### Task M31-T03b (R+U): A missing conversation is named; Start a new conversation

**Why this task exists:** "What the code is today" 3. A chat whose saved conversation is gone fails at every message, and
Restart repeats the failure. The reference app names the case and starts a new conversation on request (cited above).

**Size:** M. **Risk:** forgetting a conversation that still exists. **Depends:** T03a.

**Touches M30 files:**
- `agents/codex.rs` `spawn_with_args`: M30-T03a changes its environment, earlier in the M30 order. This task adds
  `pending_thread` next to `pending_rate_read`.
- `lib.rs`, `src-tauri/src/main.rs` and `ui/src/ipc/{api,fake,tauri}.ts`: append-only.
- `sessions/mod.rs`: a new `clear_agent_ref`. M30-T04a's `bind_launch_account` also clears `agent_ref`, for another
  reason, in its own function.
- PROTOCOLS `:336` is M30-T04a's. This task adds its own paragraph after it.

**Files:**
- Core: `crates/ac-core/src/agents/{event.rs,claude.rs,codex.rs}`, `crates/ac-core/src/sessions/{state.rs,mod.rs}`,
  `crates/ac-core/src/sessions/runtime_chat/mod.rs`, and `crates/ac-core/src/lib.rs`.
- Tauri: `src-tauri/src/commands/sessions.rs` and `src-tauri/src/main.rs`.
- Tests: the adapter unit tests, `crates/ac-core/tests/chat_send.rs`, and `crates/ac-core/tests/live_agents.rs` (two
  probes).
- UI: generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/features/chat/{group.ts,Transcript.tsx,HintLine.tsx}`
  and their tests, and `ui/src/i18n/settings/m31t03b.{en,vi}.ts`.
- Docs: new SPEC S-CH-19, ARCHITECTURE §4.1 (one row), §5.1 (the event) and §6.1 (the command), and PROTOCOLS (a
  "Missing conversation" paragraph after `:336`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// event.rs: the agent could not resume this conversation; it is gone (S-CH-19).
ConversationMissing { agent_ref: String }

// claude.rs: one whole line of `text`, trimmed at the end, is exactly "No conversation found with session ID: <agent_ref>".
pub(crate) fn missing_conversation(text: &str, agent_ref: &str) -> bool;
// ClaudeParseState gets `resume_ref: Option<String>`, set by the spawn from SpawnOptions::resume_ref.
// CodexParseState gets `pending_thread: Option<(u64, Option<String>)>`: the id of the thread request (2) and the resumed
// thread, if any.

// sessions/mod.rs
pub(crate) fn clear_agent_ref(&self, id: &str) -> Result<()>;

// lib.rs: ends the chat's agent if it runs, forgets its conversation (`clear_agent_ref`), appends
// `notice.conversation_new`, and starts it again the way Restart does (`ChatRuntime::restart`, runtime_chat/mod.rs:849).
// A chat session only; a terminal session is Invalid.
pub fn new_conversation(&self, id: &str) -> Result<Session>;
```

- Command: `session_new_conversation(id) -> Session`.
- Api: `sessionNewConversation(id: string): Promise<Session>`.
- FakeApi: appends the notice to the fake transcript and returns the session as WaitingInput.

**Rules.**
- **Claude** sends `ConversationMissing` in either of two cases; either way, no `Error` comes from that line:
  - The process ends with a code other than 0, `resume_ref` is set, and `missing_conversation(stderr_tail, resume_ref)`
    holds. `ConversationMissing` then comes before `Exited`.
  - A `result` comes before any `system/init`, and one of its `errors` strings matches. `ConversationMissing` replaces
    that result's `Error`.
- **Codex.** A reply to `pending_thread`'s id that carries `error.message` ending with
  `no rollout found for thread id <the resumed thread>` gives `ConversationMissing`, not `Error`. The runtime then ends
  the agent (`end_now`), so `thread_id` returns its "exited before it started a thread" error at once, not after 30 s.
  A message that was waiting is not lost: it is not sent (the UNSENT path, `codex.rs:1131-1135`).
- **State.** `next_state` gets the row: any state but Exited and Disconnected, on `Agent(ConversationMissing)`, goes to
  Error.
- **Never by itself.** `agent_ref` is cleared only by `new_conversation`. Restart and Wake still resume.
- **Transcript.** `group.ts` turns `conversation_missing` into a block `{ kind: "missing", item }`. It renders as a `bad`
  `Line`: the title `m31t03b.missingTitle`, the detail `m31t03b.missingText`, and a button `m31t03b.startNew` that calls
  `sessionNewConversation`.
- **Hint.** When the newest problem row is `conversation_missing`, `HintLine` shows `m31t03b.missingTitle` with the same
  button instead of Restart.

**Strings** (`m31t03b.{en,vi}.ts`):

| Key | en | vi |
|---|---|---|
| `m31t03b.missingTitle` | The saved conversation was not found | Không tìm thấy cuộc trò chuyện đã lưu |
| `m31t03b.missingText` | The agent cannot continue it. The CLI may have cleaned up old conversations, or this one was made under another login. | Agent không làm tiếp được cuộc trò chuyện này. Có thể CLI đã dọn các cuộc trò chuyện cũ, hoặc cuộc trò chuyện này được tạo dưới một đăng nhập khác. |
| `m31t03b.startNew` | Start a new conversation | Bắt đầu cuộc trò chuyện mới |
| `notice.conversation_new` | New conversation started. The agent does not remember the messages above. | Đã bắt đầu cuộc trò chuyện mới. Agent không nhớ các tin nhắn ở trên. |

- [x] **Failing tests:**
  - `claude_missing_conversation_line_is_exact` (`claude.rs` unit). The match must hold for the line with the right id
    (with `\r\n`), and fail for another id or for the text inside a longer line. RED: no function.
  - `claude_startup_result_naming_the_missing_conversation_is_not_an_error` (`claude.rs` unit).
    - Setup: `resume_ref` "abc", then a `result` with `is_error: true` and
      `errors: ["No conversation found with session ID: abc"]`, before any `init`.
    - Expected: `ConversationMissing { agent_ref: "abc" }`, and no `Error`.
    - RED: today it is an `Error`.
  - `codex_resume_of_a_missing_thread_is_named` (`codex.rs` unit).
    - Setup: `pending_thread = Some((2, Some("t-1")))`, then
      `{"id":2,"error":{"code":-32600,"message":"no rollout found for thread id t-1"}}`.
    - Expected: `ConversationMissing`. The same reply without a resumed thread, or naming another id, stays `Error`.
    - RED: today it is `Error`.
  - `a_missing_conversation_offers_a_new_one` (`chat_send.rs`, cites S-CH-19).
    - Setup: the session's `agent_ref` set to "abc". The fake gets
      `AC_FAKE_STDERR="No conversation found with session ID: abc"` and `AC_FAKE_CRASH_AFTER=0`.
    - Expected after a send: the session is Error, and the transcript has `conversation_missing` with "abc".
    - Then `core.new_conversation(id)`: `agent_ref` is `None`, the transcript has `notice.conversation_new`, and the
      next args (`AC_FAKE_ARGS_LOG`) have no `--resume`.
    - RED: no event, no `new_conversation`.
  - UI:
    - `a_missing_conversation_row_starts_a_new_one` (`Transcript.test.tsx`): the button calls `sessionNewConversation`.
    - `the_hint_offers_a_new_conversation` (`C5Errors.vi.test.tsx`).
    - RED: there is no row.
  - **Live probes** (`live_agents.rs`, `#[ignore]`, `AC_LIVE=1`). Neither calls a model: both CLIs refuse before the
    first request.
    - `live_claude_resume_of_a_missing_conversation_is_named`: `spawn_agent` Claude with `resume_ref` a random UUID.
      Expected: `ConversationMissing` with that id within 60 s. It prints which of the two Claude paths fired (CEO
      decision 2).
    - `live_codex_resume_of_a_missing_thread_is_named`: Codex with `resume_ref` a random UUID. Expected:
      `ConversationMissing`.
- [x] **Step:** see each offline test fail, then implement. Run `export_bindings`.
- [x] **Step:** in the same commit, put S-CH-19 and the ARCHITECTURE and PROTOCOLS text (Appendix A, B). Run
  `node scripts/traceability.mjs --check`.
- [ ] **Step:** run the two live probes once on the machine that runs live tests, and paste their output in the PR.
- [x] **Step:** screenshots of the row and the hint, light and dark.
- [x] **Verify:** the named tests, the UI test files, typecheck, and the full check in CI.


> Done offline (14/12/2026); live probes wait for the authorised live-test machine and remain unticked.
> - Continued the existing implementation. Its named adapter tests and missing-conversation integration test pass;
>   their original RED runs were not reproduced. The new generation-race test failed with Error instead of Starting,
>   then passed after old missing events were kept in history without changing the replacement state or queue.
> - Tests assert missing-before-exit order, one exit per run, all state transitions, Wake/Restart reference retention,
>   and terminal rejection without changes. Bindings and traceability regenerated.
> - Checks: 1871 core tests passed (2 ignored), chat_send 19, chat_runtime 21, chat_hold 1, source_guards 10;
>   workspace clippy, formatting and typecheck passed. All 365 UI test files passed (4357 tests).
> - Row and hint captured in light/dark and vi/en, 1536x816 at scale 1.25, with fake data.
> - Outside the original list: fixtures.rs names the event for protocol assertions; chat.css styles the row action;
>   TRACEABILITY.md is generated. The first two were inherited from the unfinished implementation.

### Task M31-T04 (R): Claude terminal sessions resume on every path

**Why this task exists:** "What the code is today" 4. M30-T04a gives a local Claude terminal `--session-id` at its first
start and `--resume` when its conversation is on disk, in the start path. This task proves that every way a terminal
session starts again reaches that path, and corrects the text that says otherwise.

**Size:** S. **Risk:** a path that starts Claude fresh. **Depends:** M30-T04a.

**Touches M30 files:** `sessions/terminal.rs` (`terminal_command`, `start_locked`) is M30-T04a's and M30-T04c's. This
task changes them only if a test below finds a path they miss. It waits for M30-T04a. If M30-T04c has not merged, it
merges `main` in before review.

**Files:**
- Tests: the new `crates/ac-core/tests/terminal_resume.rs`.
- Core: `crates/ac-core/src/sessions/hooks/lifecycle.rs` (the comment at `:297`). Also `terminal.rs`, only for a gap a
  test finds.
- Docs: new SPEC S-TM-7, PROTOCOLS `:295`. Also this plan and ROADMAP.

**Rules.**
- No new mechanism. The id comes from M30-T04a (`agent_ref` recorded at the first start), and the check of the store from
  M30-T04a's `claude_transcript_exists`.
- `lifecycle.rs:297` becomes "Terminal sessions are left out: they have no reliable idle signal." The idle sleep still
  leaves them out.
- Codex terminal sessions are not changed here (CEO decision 1).
- **Release text, handed to M30-T06:** "A Codex terminal session starts a new conversation after it restarts; a Codex
  chat keeps its conversation."

- [x] **Failing tests** (`terminal_resume.rs`, each cites S-TM-7). Setup for each:
  - a test Core with `claude_path` set to the fake agent and `AC_FAKE_ARGS_LOG`;
  - a primary folder from `set_primary_for_test` (M30-T01a);
  - a local Claude terminal session, its first start's args read, and `projects/x/<id>.jsonl` written into the store.

  The tests:
  - `a_claude_terminal_resumes_after_sleep_and_wake`: `sleep_session`, then `wake_session`. The args have
    `--resume <id>`.
  - `a_claude_terminal_resumes_after_its_tab_was_closed`: closing the tab is a sleep (`requestCloseTab` →
    `sessionSleep`). Then `wake_session`. The args have `--resume <id>`.
  - `a_claude_terminal_resumes_on_restart_after_an_exit`: the fake exits with code 0, then `wake_session` (what Restart
    calls after T09). The args have `--resume <id>`.
  - `a_claude_terminal_resumes_after_the_app_restarts`: `core.shutdown()`, the Core dropped, `Core::open` on the same
    data folder (the session recovers as Exited), then `wake_session`. The args have `--resume <id>`.
  - **RED:** these tests guard code that M30-T04a wrote, so they cannot fail against `main` once it has merged. The RED
    step is a mutation:
    1. Run them with M30-T04a's `--resume` branch removed from `terminal_command`.
    2. See each fail on the missing `--resume <id>`.
    3. Put the branch back.
    4. Write the mutation's output in the PR.
    Any test that fails without the mutation has found a path M30-T04a misses. Fix that path in `terminal.rs` in this
    task.
- [x] **Step:** in the same commit, put S-TM-7 (Appendix A) and PROTOCOLS `:295` (Appendix B), and fix the comment.
- [x] **Verify:** `cargo test -p ac-core --all-features --test terminal_resume`, and the full check in CI.

> Done (10/12/2026). No gap: every path reaches M30-T04a's start (`start_locked`), so `terminal.rs` is unchanged. The
> four tests pass on `main` with M30-T04a. With its `--resume` branch removed from `terminal_command` (the mutation),
> each fails at the same assertion, `the start must resume <id>: []` (4 failed); with the branch back, 4 passed. The tab
> test closes the tab as the window does (`session_sleep`, then `tabs_close`) and opens it again before the wake. The
> store is both System default's folder (`open_with_primaries`) and the launch's `CLAUDE_CONFIG_DIR`, so the machine's
> own folder never counts. The release sentence for Codex is in M30-T06's Known limits step (`M30-accounts.md`).

### Task M31-T05 (R): Away from the window counts as away

**Why this task exists:** "What the code is today" 5. A user who sends a message and goes to another window gets no toast
when the turn ends, because the core still counts the chat as on screen.

**Size:** S. **Risk:** marking read what the user has not seen; a lock taken on the window's thread. **Depends:** —.

**Touches M30 files:** `src-tauri/src/main.rs` (`on_window_event` and `setup`). M30 only adds registrations there. No
M30 task changes the focus code in `sessions/mod.rs`.

**Files:**
- Core: `crates/ac-core/src/sessions/mod.rs` (`focused`, `open`, `bell`, and the append at `:1930`).
- Tauri: `src-tauri/src/main.rs`, `src-tauri/src/tray.rs` (the hide at `:72`), and a source test in
  `src-tauri/src/commands/sessions.rs` next to `session_focus_runs_through_blocking` (`:334`).
- Tests: `crates/ac-core/tests/sessions.rs`.
- Docs: SPEC S-NT-1. Also this plan and ROADMAP.

**Interfaces.**

```rust
// sessions/mod.rs: an AtomicBool, true at start. The session on screen counts as focused only while the window is.
// Turning it true marks that session read (as `open` does) and announces it, if it was unread.
pub fn set_window_focused(&self, focused: bool);
```

**Rules.**
- `append_event`'s seen mark and `bell`'s early return both use "focused id is this session and the window is focused".
- **Tauri.**
  - `WindowEvent::Focused(f)` calls `set_window_focused(*f)` on a blocking thread (`tauri::async_runtime::spawn_blocking`),
    never on the window's thread, because marking read takes the database.
  - The tray's hide calls `set_window_focused(false)` in the same way. Minimising already blurs the window.
  - `setup` gives the window's first focus, next to the notifier's (`main.rs:79-81`).
- No change to `notify_rules.rs`. With `unread` now true, `should_notify` gives the finished-turn toast for the open
  session while the window is away (S-NT-1).

- [x] **Failing tests:**
  - `the_open_session_turns_unread_while_the_window_is_away` (`crates/ac-core/tests/sessions.rs`, cites S-NT-1).
    - Setup: `open(id)`, then `set_window_focused(false)`, then `append_event(id, TurnCompleted)`.
    - Expected: the session is unread. After `set_window_focused(true)` it is read, and a `SessionChanged` says so.
    - RED: there is no `set_window_focused`, and today the append marks it seen.
  - `a_bell_in_the_open_session_counts_while_the_window_is_away` (same file). RED: today `bell` returns early.
  - `window_focus_reaches_the_core_off_the_window_thread` (`src-tauri/src/commands/sessions.rs` source test). Expected:
    the `Focused` arm of `main.rs` calls `set_window_focused` inside `spawn_blocking`. RED: no call.
- [x] **Step:** see each fail, then implement. Put the S-NT-1 wording (Appendix A).
- [x] **Verify:** `cargo test -p ac-core --all-features --test sessions`, `cargo test -p agent-console window_focus`, and
  the full check in CI. One manual check on fake data is not possible here (the fake has no window focus), so the PR
  says which test covers it.

> Done (10/12/2026). The three callers in `src-tauri` (the `Focused` arm, `setup`, the tray's hide) go through one
> helper, `window_focus_to_core` in `main.rs`, which runs `set_window_focused` inside `spawn_blocking`. A blur and a
> focus can come a moment apart and blocking tasks run in any order, so the helper keeps the latest focus in an atomic
> and each task applies it one at a time: the last task leaves the core right. The source test follows each caller to
> that helper. The switch's transcript row (`ChatRuntime::append_with` in `runtime_chat/mod.rs`) uses the same "on
> screen" rule as `append_event`, so no row is marked seen while the window is away.

### Task M31-T06 (R + L): Proof: a chat remembers after the app restarts

**Why this task exists:** "What the code is today" 6. Nothing shows that a chat resumed after an app restart still has
its conversation, with the fake agent or with the real CLIs.

**Size:** M. **Risk:** a live test that spends tokens or touches a login. **Depends:** T03b.

**Touches M30 files:** `crates/ac-core/src/bin/fake_agent.rs` (`main`). M30-T03a adds `AC_FAKE_ENV_JSON` there; this
task adds a separate branch before the fixture is read. `live_agents.rs` is not M30's.

**Files:**
- `crates/ac-core/src/bin/fake_agent.rs` (memory mode).
- Tests: the new `crates/ac-core/tests/chat_resume_after_restart.rs`, and `crates/ac-core/tests/live_agents.rs`.
- Docs: TRACEABILITY only: the tests cite S-CH-14 ("Send a message to continue" after the app stopped), which they prove. Also this plan and ROADMAP.

**The fake's memory mode.** With `AC_FAKE_MEMORY_DIR=<dir>` and `AC_FAKE_MEMORY_PROTOCOL=claude|codex`, the fake reads no
fixture. It plays a tiny agent that remembers each conversation in `<dir>/<id>.txt`. Its reply to every message is
`remembered: ` followed by all the conversation's user messages so far, joined by ` | `.

- **Claude.**
  - It answers the `initialize` control request with the reply recorded in `fixtures/protocol/claude-commands.jsonl:3`.
  - The conversation id is the value after `--resume` when there is one, else a new one.
  - `--resume` of an id with no file prints `No conversation found with session ID: <id>` on stderr and exits with
    code 1, as T03b expects.
  - For each `user` line it writes `system/init` with `session_id`, then one `assistant` text, then a success `result`.
- **Codex.**
  - It answers `initialize` (1) as in `codex-app-server-turn.jsonl:2`.
  - It answers `thread/start` or `thread/resume` (2) with `result.thread.id`. A resume of an unknown id gets the error
    `no rollout found for thread id <id>`.
  - It answers `account/rateLimits/read` (3) and `model/list` (4) as in the recorded fixtures.
  - For each `turn/start` it writes `turn/started`, one `item/completed` agent message, and `turn/completed`.

- [ ] **Failing tests** (`chat_resume_after_restart.rs`):
  - `a_claude_chat_remembers_after_the_app_restarts`, cites S-CH-14.
    1. A data folder with a test repo, and `set_test_program(Claude, fake-agent, memory env)`.
    2. Send "the codeword is teal-otter" and wait for WaitingInput. Note `agent_ref`.
    3. `core.shutdown()`, drop the Core, `Core::open` on the same folder, and `set_test_program` again.
    4. The session is Sleeping. Send "what is the codeword?" and wait for WaitingInput.
    5. Expected: the last `assistant_text` contains "teal-otter", the args have `--resume <agent_ref>`, and `agent_ref`
       is unchanged.
  - `a_codex_chat_remembers_after_the_app_restarts`. The same flow, with `thread/resume` and the same `threadId`.
  - **RED:** today the fake has no memory mode, and dies on the missing `AC_FAKE_FIXTURE`. After the fake is written,
    check the test with a mutation: force `resume_ref` to `None` in `start_locked_with`, and see both fail on the
    codeword. Write the output in the PR.
- [ ] **Live tests** (`live_agents.rs`, `#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]`, behind `live()`):
  - `live_claude_chat_remembers_after_restart`, with the model from `AC_LIVE_CLAUDE_MODEL` (default `haiku`).
  - `live_codex_chat_remembers_after_restart`, with the model from `AC_LIVE_CODEX_MODEL` (default `gpt-6-luna`).
  - Both follow the Core set-up of `live_team_wait_beyond_60s` (`live_agents.rs:298`): a temp data folder, a
    `TestRepo` project, the model in `worktree.default_model.<agent>`, and a chat session with no account. Then:
    1. Send "Remember this codeword: <a random word pair>. Reply with OK only."
    2. Wait for WaitingInput (`TURN_TIMEOUT`).
    3. `core.shutdown()`, drop the Core, and `Core::open` on the same folder.
    4. Send "What is the codeword? Reply with the codeword only."
    5. Assert the reply contains the codeword. Print `agent_ref` before and after (CEO decision 3).
  - The tests run on the machine's existing login, read-only. They set no `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, and run
    no sign-in and no logout. The CLI writes its conversation into its own history, as the other live tests do.
- [ ] **Step:** run the live tests once on the machine that runs live tests:
  `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture live_ chat_remembers`.
  Paste the output in the PR.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test chat_resume_after_restart`, and the full check in CI.

### Task M31-T07 (R+U): Stop holds the queue

**Why this task exists:** Stop ends the turn, and the next queued message then goes out at once (the majors in "What the
code is today"). A user who pressed Stop wanted the agent to stop, not to start the next message.

**Size:** S. **Risk:** a Stop that loses the queue. **Depends:** T02b.

**Touches M30 files:** `runtime_chat/mod.rs` `interrupt`. No M30 task changes it.

**Files:**
- Core: `crates/ac-core/src/model.rs` (`QueueHold::Stopped`) and `crates/ac-core/src/sessions/runtime_chat/mod.rs`
  (`interrupt`).
- Tests: `crates/ac-core/tests/chat_send.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/features/chat/QueueCards.tsx` and its test, and
  `ui/src/i18n/settings/m31t07.{en,vi}.ts`.
- Docs: SPEC S-CH-20 (the Stop part). Also this plan and ROADMAP.

**Rules.**
- `ChatRuntime::interrupt` sets `QueueHold::Stopped` before it asks the agent to stop, when the queue is not empty.
- `force_stop` (Stop pressed while a send holds the lock, `runtime_chat/mod.rs:1428-1435`) sets it too.
- T02b's lifts apply unchanged.
- An interrupt that is not the user's Stop does not set it. That covers the steer path and the test handle's own
  interrupt (`chat_send.rs:173`).

**Strings:** `m31t07.heldStopped`:
- en: "{n} queued, paused: you stopped the turn"
- vi: "{n} tin nhắn đang chờ, đã tạm dừng vì bạn đã dừng lượt"

- [x] **Failing tests:**
  - `stop_holds_the_queue` (`chat_send.rs`, cites S-CH-20 and S-RS-6).
    - Setup: `claude-steer.jsonl`. Send "first", then queue "later", then `core.chat.interrupt(id)`.
    - Expected: the turn ends, and the stdin log never gets "later". The queue holds it, and `queue_hold` is
      `Some(Stopped)`. Then `queue_resume` sends it.
    - RED: today "later" goes out after the Stop.
  - UI: `the_held_queue_says_why_and_resumes` (`QueueCards.test.tsx`) gets the Stopped case. RED: the key does not
    exist.
- [x] **Step:** see each fail, then implement. Run `export_bindings`. Put the S-CH-20 Stop sentence (Appendix A).
- [x] **Verify:** the named tests, the UI test file, typecheck, and the full check in CI.
  - Done as written, with these notes.
    - The hold is set at the top of `interrupt`, before either path (the interrupt asked of the agent, and
      `force_stop`), when the queue is not empty. Only the Stop command calls `interrupt`: a steer is a send, and the
      test handle's interrupt does not go through it.
    - `stop_holds_the_queue` waits for the turn's first tool card before it queues and stops, so that Stop reaches
      the running turn.
    - SPEC: S-CH-6's sentence gets "or Stop" too, which T02b left out.
    - Outside the list: ARCHITECTURE §5.1 (it lists the hold's values), and `TRACEABILITY.md` is regenerated.
    - Left as it is: the FakeApi's `sessionStop` still sends the next queued message, and its turn end does not look at
      a hold (`ui/src/ipc/fake.ts` is outside the list). The screenshots put the core's state after Stop on the fake.

### Task M31-T08 (R): A normal quit is not a failure

**Why this task exists:** after a normal quit, every local terminal session that was running shows Error,
"Exited · code 1" (the majors in "What the code is today"). The chat side already leaves its state to restart recovery
(`lib.rs:779`).

**Size:** S. **Risk:** a real crash just before quit shown as a clean exit. **Depends:** —.

**Touches M30 files:** `sessions/terminal.rs` `process_exited`. No M30 task changes it.

**Files:**
- Core: `crates/ac-core/src/sessions/terminal.rs` (`process_exited`).
- Tests: `crates/ac-core/tests/terminal_runtime.rs`.
- Docs: SPEC S-NT-2. Also this plan and ROADMAP.

**Rules.**
- In `process_exited`, a local session's exit while `shutting_down` is set reports nothing: no `exited` row and no
  `ProcessExited`. The trackers and the `exited` condvar are handled as today.
- At the next start, restart recovery (`hooks/lifecycle.rs:93-248`) turns it into Exited, as it does after a crash.
- Remote sessions keep their Disconnected rule (`terminal.rs:2287-2293`).
- Without an exit row, the terminal view shows "Exited" with no code (T09).

- [x] **Failing tests:**
  - `a_normal_quit_leaves_a_local_terminal_exited_not_failed` (`terminal_runtime.rs`, cites S-NT-2). It replaces
    `notify_shutdown_can_report_a_terminal_exit` (`:626-646`).
    - Setup: as that test (`claude_path` "cmd.exe", a Claude terminal session). Then `core.shutdown()`, and wait until
      the PTY is gone.
    - Expected: no `SessionChanged` for the session with state Error after the shutdown began, and no `exited` row.
      After the Core is dropped and `Core::open` runs on the same folder, the state is Exited.
    - RED: today it becomes Error with code 1.
- [x] **Step:** see it fail, then implement. Put the S-NT-2 sentence (Appendix A).
- [x] **Verify:** `cargo test -p ac-core --all-features --test terminal_runtime`, `--test recovery`, and the full check in
  CI.

### Task M31-T09 (R+U): Viewing a terminal session starts nothing

**Why this task exists:** opening a sleeping, exited or recovered terminal session starts a new agent process, with no
launch guard (the majors in "What the code is today"). S-TM-3 says the last screen stays and Restart starts it.

**Size:** M. **Risk:** a session the user can no longer start; a lost last screen. **Depends:** T08, M30-T04c.

**Touches M30 files:**
- `TerminalView.tsx`: M30-T04c adds the Codex chip to its header and changes the restart. This task waits for M30-T04c.
- `terminal.rs` `attach`: M30-T03b changes `open_shell`, which `attach` calls for a chat's shell. That call is unchanged
  here.
- `lib.rs`, `src-tauri/src/commands/pty.rs`: no M30 change.

**Files:**
- Core: `crates/ac-core/src/sessions/terminal.rs` (`attach`) and `crates/ac-core/src/lib.rs` (`restart_terminal`).
- Tauri: `src-tauri/src/commands/pty.rs` (`pty_open`).
- Tests: `crates/ac-core/tests/terminal_runtime.rs`.
- UI: `ui/src/features/terminal/TerminalView.tsx`, `TerminalView.recover.test.tsx`, and
  `ui/src/i18n/settings/m31t09.{en,vi}.ts`.
- Docs: SPEC S-TM-3, ARCHITECTURE §6.1 (`:416`) and `:526`. Also this plan and ROADMAP.

**Interfaces.**

```rust
// lib.rs: what `pty_open(restart = true)` runs before `attach`.
//  - An owned remote session: `terminal.restart_remote`, as today.
//  - A local Terminal-mode session whose PTY is not alive: `wake_session`, with its launch guard and the clearing of
//    the user-stopped mark.
//  - Anything else: nothing.
pub fn restart_terminal(&self, id: &str) -> Result<()>;
```

**Rules.**
- `attach` on a local Terminal-mode session whose PTY is not alive starts nothing:
  - with an entry kept in the PTY manager (`pty.has`), it replays that entry's backlog (`watch_paced`) and skips the
    resize, so the last screen stays;
  - without one, it answers `PtyAttach { subscription: None }`.
- A chat session's shell (`SessionMode::Chat`) still opens on first view (S-TM-2, S-UX-5).
- **The view.**
  - A sleeping Terminal-mode session (`!tab`) shows the line notice `{ kind: "asleep" }`: `m31t09.asleep` and a
    `menu.wake` button. The button calls `api.sessionWake(id)`. The state effect (`TerminalView.tsx:777-790`) then opens
    the view again, as it does today after a wake.
  - `showExit` (`:868`) no longer needs an exit row. An exited or error session without one shows `look10.exited`
    with Restart.
  - `restart()` (`:896`) works without `exit`.
  - "The terminal is not running" (`rs04.notRunning`) gives way to both lines, as it does to the exit line today
    (`:873`).

**Strings:** `m31t09.asleep`: en "Asleep", vi "Đang ngủ". The button reuses `menu.wake` ("Wake", "Đánh thức").

- [x] **Failing tests:**
  - `viewing_a_stopped_terminal_starts_nothing` (`terminal_runtime.rs`, cites S-TM-3).
    - Setup: a Blank terminal session, stopped and Error (as `attach_after_exit_restarts`).
    - Expected: `attach` leaves the PTY dead, the state Error, and the collector gets the old backlog. A Claude terminal
      after `Core::open` (recovered as Exited, no PTY entry) gets `subscription: None`, and no start in the args log.
    - RED: today `attach` starts it.
  - `attach_after_exit_restarts` (`:852-884`) becomes `restart_after_exit_starts_again`. It calls
    `core.restart_terminal` before `attach`, and keeps its assertions.
  - UI (`TerminalView.recover.test.tsx`):
    - `a_sleeping_terminal_says_asleep_and_wakes_on_click`.
    - `an_exited_terminal_without_an_exit_row_offers_restart`.
    - RED: there is no asleep line, and no exit line without a row.
- [x] **Step:** see each fail, then implement. Put S-TM-3 (Appendix A) and the ARCHITECTURE rows (Appendix B).
- [x] **Step:** screenshots of the asleep line and the exit line without a code, light and dark.
- [x] **Verify:** `cargo test -p ac-core --all-features --test terminal_runtime`,
  `npm --prefix ui test -- src/features/terminal/TerminalView.recover.test.tsx`, typecheck, and the full check in CI.

> Done (10/12/2026).
> - **Core.** `attach` starts no Terminal-mode session. It first waits on the session's operation, so a Wake or Restart
>   under way finishes and the view attaches to its new PTY. Then it replays an ended PTY's backlog unresized (`pty.has`,
>   no longer test-only) or answers `subscription: None`.
> - `Core::restart_terminal` runs `restart_remote` for an owned remote session (`remote_worktree_repo`, what
>   `remote_context` keys on) and `wake_session` for a local terminal session whose PTY is not alive. `pty_open` calls it
>   for `restart` and reads the session after it.
> - **View.** "Asleep · Wake" (`m31t09.asleep`, `menu.wake` → `sessionWake`), the exit line without an exit item, and
>   `restart()` without one. A Restart whose open fails gives its line back, since only Restart starts the terminal now.
> - **RED.** The core test failed on all five of its checks: `attach` started both the stopped terminal and the recovered
>   Claude terminal. The UI tests found no "Asleep" and no "Exited". With `attach` fixed and `restart_terminal` still a
>   no-op, `restart_after_exit_starts_again` failed at `is_alive`.
> - **Reference app.** It wakes a slept pane when the pane is shown (`pane-pty-binding.ts:106`). This plan keeps the
>   user's click (Review focus). Exited panes restart only from Restart there too (`TerminalProcessExitOverlay.tsx:48-51`).
> - **Other tests changed.** `TerminalView.test.tsx` loses a test of the old rule. `TerminalView.look10.test.tsx` and
>   `Composer.test.tsx` now expect the exit line without an exit item, and Wake / Restart in terminal sessions' views.

### Task M31-T10 (U): Closing a running agent's tab asks

**Why this task exists:** closing the tab of a Claude or Codex terminal session at its prompt ends the agent with no
question (the majors in "What the code is today").

**Size:** S. **Risk:** a question too many for users who close tabs often. **Depends:** T09, T04.

**Touches M30 files:** none. M30-T04b's dialog lives in another file.

**Files:**
- UI: `ui/src/features/tabs/closing.ts`, `ui/src/features/tabs/SessionTabs.tsx` (the question it shows),
  `ui/src/features/sidebar/SleepConfirm.tsx` (an optional `text` prop), `ui/src/features/tabs/closeTab.test.tsx`, and
  `ui/src/i18n/settings/m31t10.{en,vi}.ts`.
- Docs: SPEC S-SE-10 (one sentence). Also this plan and ROADMAP.

**Rules.**
- `requestCloseTab` also asks, under the same `general.confirm_close_running` switch, when all of these hold:
  - the session is Terminal-mode and local (`host_id === "local"`);
  - its agent is Claude or Codex, not Blank;
  - its state is in `CAN_SLEEP` (`SessionMenu.tsx:25`).
- The question is `SleepConfirm`, with the title `session.sleepRunningTitle` and the confirm button
  `session.sleepRunningConfirm`. Its text is `m31t10.endsClaude` or `m31t10.endsCodex`.
- A Blank terminal and a chat session keep today's behaviour.

**Strings:**

| Key | en | vi |
|---|---|---|
| `m31t10.endsClaude` | Closing the tab ends Claude. Claude continues this conversation when you wake the session. | Đóng tab sẽ kết thúc Claude. Khi bạn đánh thức phiên, Claude sẽ làm tiếp cuộc trò chuyện này. |
| `m31t10.endsCodex` | Closing the tab ends Codex. Codex may not be able to continue this conversation when you wake the session. | Đóng tab sẽ kết thúc Codex. Khi bạn đánh thức phiên, Codex có thể không làm tiếp được cuộc trò chuyện này. |

- [x] **Failing tests** (`closeTab.test.tsx`, cite S-SE-10):
  - `closing_an_idle_claude_terminal_tab_asks_first`: waiting_input, terminal mode, Claude, local. The question is
    asked, with the Claude text. RED: today it sleeps at once.
  - `closing_an_idle_codex_terminal_tab_names_the_conversation_risk`: the Codex text. RED: no question.
  - `the_question_follows_the_confirm_setting`: with `confirm_close_running` false, it sleeps without asking.
  - `an_idle_blank_terminal_closes_without_a_question`: unchanged behaviour.
- [x] **Step:** see each fail, then implement. Put the S-SE-10 sentence (Appendix A). Take screenshots of both texts.
- [x] **Verify:** `npm --prefix ui test -- src/features/tabs/closeTab.test.tsx`, typecheck, and the full check in CI.

> Done (10/12/2026).
> - `requestCloseTab` asks when the state is busy or the session is a local Claude or Codex terminal (`CAN_SLEEP` is
>   checked first, as before). The question carries its sentence (`useClosing`'s `asking.text`), and `SleepConfirm`'s
>   `text` replaces its own. A busy Claude or Codex terminal (Starting) gets the same sentence, since "in the middle of
>   a turn" does not fit a terminal.
> - **RED.** The three asking tests failed at `expected [ 's-wait' ] to deeply equal []`: the tab slept at once. The
>   Blank test passes before the change (unchanged behaviour). With the Blank clause removed from the rule (the
>   mutation), it failed at `expected [] to deeply equal [ 's-wait' ]`.
> - **Reference app.** It asks whenever a terminal's shell has a live child process, an agent at its prompt included
>   (`running-terminal-close-guard.ts:110-133`), and its opt-out skips it (`:71`). Its agent text says the work "won't
>   resume" (`CloseTerminalDialog.tsx:162-168`); here the text says whether the agent continues (S-TM-7).

### Task M31-T11 (R): A request while waiting or starting needs you

**Why this task exists:** a permission or a question that arrives after the turn's end (a background task) or during
start leaves the session WaitingInput or Starting, with no orange state and no toast (the majors in "What the code is
today").

**Size:** S. **Risk:** a session left Working after the request is answered. **Depends:** —.

**Touches M30 files:** none.

**Files:**
- Core: `crates/ac-core/src/sessions/state.rs` and its tests.
- Docs: ARCHITECTURE §4.1 (`:289`). Also this plan and ROADMAP.

**Rules.**
- The rule at `state.rs:52-59` gets `Starting | WaitingInput | Working`. It covers `PermissionRequested`,
  `QuestionAsked` and `InteractiveWait`.
- The answer still moves NeedsPermission to Working (`:60-65`). The agent's next `TurnCompleted` then ends in
  WaitingInput.

- [x] **Failing tests** (`state.rs` tests, cite S-GL-7 and S-NT-1):
  - `a_request_while_waiting_or_starting_needs_you`. Expected: from WaitingInput and from Starting, each of
    `PermissionRequested`, `QuestionAsked` and `InteractiveWait` gives NeedsPermission. RED: today the state stays.
  - `a_request_answered_after_the_turn_ends_in_waiting_input`. The sequence WaitingInput → request → resolved →
    `TurnCompleted` ends in WaitingInput. This guards the answer path, so it is expected to pass once the first test
    does.
- [x] **Step:** see the first fail, then change the rule. Update the ARCHITECTURE §4.1 row (Appendix B).
- [x] **Verify:** `cargo test -p ac-core --all-features state`, `--test chat_permission`, `--test chat_question`, and the
  full check in CI.

### Task M31-T12 (R+U): A crash leaves a trace

**Why this task exists:** a panic leaves nothing behind, and the next start does not know (the majors in "What the code
is today"). The reference app writes a start record and an end record for each run (cited above).

**Size:** S. **Risk:** a hook that panics or blocks. **Depends:** —.

**Touches M30 files:**
- `src-tauri/src/main.rs` (`setup` and `run`): M30 only adds registrations there.
- `model.rs` (`AppInfo`): M30-T04b changes `Settings`.
- `commands/app.rs`: no M30 change.

**Files:**
- Core: the new `crates/ac-core/src/crash.rs`, `crates/ac-core/src/lib.rs` (`pub mod crash;`) and
  `crates/ac-core/src/model.rs` (`AppInfo`).
- Tauri: `src-tauri/src/main.rs` and `src-tauri/src/commands/app.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/fake.ts` (`appInfo`), `ui/src/app/App.tsx` (`:164`),
  `ui/src/app/App.startup.test.tsx`, and `ui/src/i18n/settings/m31t12.{en,vi}.ts`.
- Docs: new SPEC S-RS-27, ARCHITECTURE §6.1 (`:367`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// crash.rs (no tauri)
/// Writes each panic's message, place, thread name and `Backtrace::force_capture()` to `<logs_dir>/panic.log`, at once
/// and synchronously (append, flush). Then it logs one `tracing::error!` line and calls the hook that was there before.
pub fn install_panic_hook(logs_dir: PathBuf);

/// The run that did not close normally: the mark it left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct UncleanExit { pub version: String, pub started_at: String }

/// Reads `<data_dir>/run-mark.json`, if a run left one, then writes this run's mark (version, started_at).
pub fn begin_run(data_dir: &Path, version: &str) -> std::io::Result<Option<UncleanExit>>;
/// Deletes the mark: the run closed normally.
pub fn end_run(data_dir: &Path);

// model.rs, in AppInfo
#[serde(default)] #[ts(optional)] pub unclean_exit: Option<crate::crash::UncleanExit>,
```

**Rules.**
- `setup` (`main.rs:76-98`) does these, in this order:
  1. `install_panic_hook(logging::logs_dir(&data_dir))`, right after `init_logging`.
  2. `begin_run`, before `open_core`.
  3. `app.manage(LastRun(result))`. A failure is logged and treated as "no mark".
- `app_info` copies `LastRun` into `AppInfo.unclean_exit`.
- `end_run` runs at `RunEvent::Exit`, after `shutdown(app)` (`main.rs:340-347`), and nowhere else.
- The UI says it once per start. `App.tsx:164` flashes `m31t12.unclean` when `appInfo.unclean_exit` is set.
- No dependency: `std::panic`, `std::backtrace`, `std::fs` and `serde_json`.

**Strings:** `m31t12.unclean`:
- en: "{app} did not close normally last time. What happened is in the logs folder (Settings › About)."
- vi: "Lần trước {app} không đóng bình thường. Chi tiết nằm trong thư mục nhật ký (Cài đặt › Giới thiệu)."
- Built with ">" in place of "›" (en "Settings > About", vi "Cài đặt > Giới thiệu"): S-VI-4's test refuses "›" in every
  dictionary value, and the other strings that name a Settings page write "Cài đặt > Máy". S-RS-27 says the same.

- [x] **Failing tests:**
  - `a_run_mark_left_behind_is_reported_once` (`crash.rs` unit, cites S-RS-27).
    - Expected: `begin_run` twice without `end_run` gives `None`, then `Some` with the first run's `started_at`. After
      `end_run`, `begin_run` gives `None`.
    - RED: no module.
  - `the_panic_hook_writes_the_message_place_and_backtrace` (`crash.rs` unit).
    - Setup: the child-process pattern of `crates/ac-core/tests/claude_process.rs:222-250`. The test runs its own
      binary with an env switch that installs the hook into a temp folder and panics with "boom-31".
    - Expected: `panic.log` has "boom-31", `crash.rs`, and a `stack backtrace` or frame lines.
    - The hook is process-wide, so it is never installed in the test process itself.
    - RED: no hook.
  - `an_unclean_exit_is_said_once_at_start` (`App.startup.test.tsx`). Expected: FakeApi `appInfo` with `unclean_exit`
    gives one flash with the text, and a second `appInfo` read gives none. RED: no field.
- [x] **Step:** see each fail, then implement. Run `export_bindings`. Put S-RS-27 and the ARCHITECTURE row.
- [x] **Verify:** `cargo test -p ac-core --all-features crash`, `npm --prefix ui test -- src/app/App.startup.test.tsx`,
  typecheck, and the full check in CI.

---

### Task M31-T13 (R): An agent gets a moment to exit by itself

**Why this task exists:** a CLI that is killed between refreshing its login and saving the new token can leave a spent
token on disk. Give the CLI time to finish and still clean up its process tree (S-AC-14).

**Size:** M. **Risk:** serial grace periods would make quit slow. **Depends:** T03a (exit reporting).

**Rules.** Close the chat agent's stdin after queued writes, wait up to 1.5 s for the root, then clean up the tree.
Forced Stop does this off the caller's thread (S-RS-6). A Codex app-server status check gets up to 5 s to exit after EOF
while the caller receives the status immediately. Quit closes all chat inputs before waiting against one shared deadline.

- [ ] **Tests:** a fake saves after EOF, a stuck agent and its descendant are killed after the grace, three chats share
  one quit grace, and the login check returns while its fake still saves. Measure quit with zero and three chats and a
  fake login check before and after.
- [ ] **Verify:** formatting, workspace clippy, the core suite and traceability.
- [ ] **Terminal process grace:** blocked. Terminal sleep and stop hold a session operation lock through PTY kill.
  Adding the grace there would extend that lock across the wait. Closing the portable PTY master can also block in
  Windows console close, so moving that close into the existing kill path would not enforce the grace bound.

## Later (not planned)

- **Codex terminal resume (0.3.1),** after a live run proves `codex resume <id>` (CEO decision 1). The proposed design
  records the thread with M30-T04c's `find_thread` whenever a local Codex terminal's process ends (sleep, exit, quit)
  and at restart recovery, so every later start resumes.
- The session card's "hạn mức" badge and S-SW-12's limit actions (§23 stays dropped).
- Following `/clear` in a Claude terminal (M30's Risks).
- Claude terminal state from its own hooks on the local machine, as on remote hosts (S-TM-6).
- Terminal scrollback kept across an app restart, and a terminal host process that outlives the app.
- CLI version drift checks, the Codex steer race, and the idle-stop default (from the same audit, after 0.3.0).

## Risks

- **A failure shape `TurnFailed` misses.** That turn then drains as today. T02b's tests cover both adapters' recorded
  failure shapes, and an `Error` or a crash also sets the hold.
- **A limit cleared at the next turn's start.** It comes back only when the CLI refuses again. The transcript row stays,
  so the user still sees when it resets.
- **The stderr tail can carry a token or a path** that the CLI printed. It is shown to the user, and never logged above
  debug or sent anywhere.
- **Starting nothing on view (T09).** Users who opened a stopped terminal to restart it now press Restart or Wake. The
  line says which. A Blank terminal after an app restart also waits for Restart.
- **T08.** A terminal that really crashed in the second before a quit shows Exited, not Error.
- **T11.** A request answered in a session that was WaitingInput moves it to Working. If the agent then never ends a
  turn, the stall mark (S-RS-7) shows it.
- **T12.** A panic inside the hook aborts the process, so the hook only formats and appends. A run killed from outside
  (power loss, Task Manager) leaves a mark too, and the text says "did not close normally", not "crashed".
- **Live tests spend tokens:** two short turns per agent in T06, and none in T03b's probes.
- **Release date.** M31 adds 14 PRs to 0.3.0. Three tasks wait for M30 tasks: T02b for M30-T04a, T03a for M30-T05a, and
  T09 for M30-T04c.

## Appendix A — Spec wording (lands with the task named)

**S-SW-11** (T02a: the "stays with the session" sentence; T02b: the rest). Replace "and the limit stays with the session
until its reset time passes or the session switches" with:
- "and the limit stays with the session until its next turn starts (a turn the limit still stops sets it again) or the
  session switches."
- "The toast for that turn says "Đã hết hạn mức", not that the turn finished (S-NT-1)."
- "Queued messages wait (S-CH-20)."
- "The transcript's limit row names the window or the model, the reset time ("có lại lúc 16:30", or "chưa rõ lúc có
  lại") and the CLI's own words."

**§23 status note** (T02b), appended: "Built for 0.3.0 (M31): S-SW-11's limit row in the transcript, the limit kept on
the session, and the held queue. The card's "hạn mức" badge and S-SW-12's actions are not built."

**S-CH-6** (T02b), appended: "Queued messages are not sent by themselves after a turn that hit a usage limit, a turn that
failed, or Stop (S-CH-20)."

**S-CH-8** (T03a), appended: "An agent that exited with a code other than 0 shows "Tiến trình đã thoát (mã N)" with the
last lines it printed on stderr (at most 8192 characters), and the same Error hint with Khởi động lại."

**S-CH-19** (T03b), new: "Missing conversation. When the agent cannot resume the session's saved conversation (Claude
`No conversation found with session ID: <id>`, Codex `no rollout found for thread id <id>`), the session is Error and the
transcript says "Không tìm thấy cuộc trò chuyện đã lưu", with Bắt đầu cuộc trò chuyện mới. That button forgets the saved
conversation, writes "Đã bắt đầu cuộc trò chuyện mới. Agent không nhớ các tin nhắn ở trên." in the transcript and starts
the agent fresh. Khởi động lại still resumes, and the app never forgets a conversation by itself."

**S-CH-20** (T02b; T07 adds Stop), new: "Held queue. After a turn that hit a usage limit (S-SW-11), a turn that failed,
an agent that crashed, or Stop, queued messages stay queued. The queue header says why ("2 tin nhắn đang chờ, đã tạm
dừng vì hết hạn mức", "… vì lượt trước gặp lỗi", "… vì bạn đã dừng lượt") and offers Gửi tiếp, which sends the first one
now. A message the user sends, Steer now on a card, and Clear all also end the hold. The hold is kept in memory only:
after the app restarts nothing is sent until the user sends."

**S-TM-3** (T09), appended: "Viewing a terminal session whose process is not running starts nothing. An exited one shows
its last screen, or nothing after the app restarted, with "Đã thoát" and Khởi động lại. A sleeping one says "Đang ngủ"
with Đánh thức. Only Khởi động lại, Đánh thức and the session menu start it, through the same launch checks as Wake."

**S-TM-7** (T04), new: "Claude terminal sessions keep their conversation. A local Claude terminal session starts with
`--session-id` the first time and with `--resume <id>` every later time its saved conversation exists: Wake after Sleep,
its tab closed and the session woken, Khởi động lại after an exit, and after the app restarts (S-AC-16). A Codex terminal
session starts a new conversation unless S-AC-16's restart recorded its thread."

**S-NT-1** (T05; T02a the last sentence), appended: "The window is not focused while it is in the background, minimised
or hidden in the tray. The open session's finished turn is then unread and toasts, and the session turns read when the
window is focused again. A turn that ended on a usage limit toasts "Đã hết hạn mức" instead (S-SW-11)."

**S-NT-2** (T08), appended: "A normal quit leaves running local terminal sessions Exited, without an exit code, never
Error."

**S-SE-10** (T10), appended: "Closing the tab of a local Claude or Codex terminal session whose agent runs asks first even
when the agent waits at its prompt, and says whether the agent can continue its conversation when woken."

**S-RS-27** (T12), new: "Crash trace. A panic anywhere in the app writes its message, place, thread and backtrace to
`logs/panic.log` at once. A run that ends without the normal quit leaves its run mark. The next start then says once
"Lần trước Termplex không đóng bình thường. Chi tiết nằm trong thư mục nhật ký (Cài đặt › Giới thiệu).""

## Appendix B — ARCHITECTURE and PROTOCOLS edits (land with the task named)

- **ARCHITECTURE §4.1** (`:289`, T11): the row becomes
  `| Starting / WaitingInput / Working | Agent(PermissionRequested / QuestionAsked) or InteractiveWait | NeedsPermission |`.
  T03b adds `| any but Exited / Disconnected | Agent(ConversationMissing) | Error |`.
- **ARCHITECTURE §5.1** (T02a, T03a, T03b):
  - `LimitReached` gets `message`.
  - `Exited` gets `stderr_tail` (code other than 0 only).
  - The new `ConversationMissing { agent_ref }`.
  - `Session.queue_hold` (memory only, T02b).
- **ARCHITECTURE §6.1:**
  - `app_info` (`:367`, T12): `AppInfo` adds `unclean_exit: Option<UncleanExit>`.
  - After `:412` (T02b): `session_queue_resume` | `id` | `Vec<QueuedMessage>` | M31.
  - T03b: `session_new_conversation` | `id` | `Session` | M31.
  - `pty_open` (`:416`, T09): "starts nothing; `restart: true` runs `Core::restart_terminal` first".
  - `:526` (T09): "`pty_open` attaches to a live PTY or replays the last screen of an ended one; only `restart` starts
    one."
- **PROTOCOLS:**
  - `:48` (T01): the `unifiedWindows` shape and its rule.
  - "Usage limits" (T01, T02a): the two lines named in those tasks.
  - `:295` (T04): "`claude --session-id <id>` at the first start; `--resume <agent_ref>` at every later start when the
    conversation is on disk (M30-T04a)".
  - After `:336` (T03b), a paragraph "Missing conversation": the two lines, where each comes from, and that the app
    names them instead of an error.
