# M26 — Background commands in chat Implementation Plan

> **Status:** Approved by the CEO on 03/12/2026 under the user's direction; work starts after the 0.3.0 Release.

**Source:** the user's 02/12/2026 request to show running background shell commands above the message box; approved 03/12/2026.

## Global Constraints

- Follow AGENTS.md: no tauri in ac-core, generated Rust IPC types, Api and FakeApi together, strings through `t()` in vi and en, no new dependency.
- Reuse transcript tasks; no new event type or second core list. Stop one command without interrupting its turn.
- Windows processes remain hidden; fixtures contain no home paths, emails, tokens or real prompt text.
- The live recording is gated until the 0.3.0 Release is published.

## Review Focus

- Recorded CLI ids and stop requests; dead-agent restore closes stale tasks while live-agent tasks remain running.
- First-page reachback, no duplicate scan, one 30-second age timer, and no changes to turn state.

**What the user saw:** while the agent runs a shell command in the background, the chat shows a card just above the
message box. The card has a spinner, the command's description in bold, "Running" and its age ("now"). Under it, a pill
"1 background command ⌄" opens the list of running background commands, and each one can be stopped.

**Goal:**
- **See what is still running.** While the session's agent is alive, every shell command it left running in the
  background is visible above the message box, even when its transcript row has scrolled far away.
- **Stop one in one click,** without stopping the turn or the agent.
- **Never show a dead command as running:** after Sleep, an agent restart, an app crash or a computer restart.

**Out of scope:**
- Codex. Its background terminals exist only in the experimental app-server API (see "Codex" below). The pill stays
  empty for Codex sessions.
- Subagents started in the background (`Agent` with `run_in_background`). They keep their S-CH-12 card. The pill
  counts shell commands only, as in the user's screenshot.
- The command's output. The CLI writes it to `output_file`. Showing it is a later step.
- A desktop notification when a background command ends.

## 1. What we already have (proved, `origin/main` 7cf250af)

The brief's sentence "a background shell's `task_notification` is ignored today" is out of date. M3 (S-CH-12, commit
`9a63b0a6`, 18/11) already turned background shells into tasks:

| Where | What it does |
|---|---|
| `crates/ac-core/src/agents/claude.rs:161-200` | `system/task_started` becomes `AgentEvent::TaskStarted { id: tool_use_id, description, agent_type, background }` when `task_type == "local_agent"`, or there is a `subagent_type`, or `is_backgrounded == true`. A foreground `local_bash` (interrupt and steer fixtures) is ignored, so it stays a plain tool row. `task_progress` and `task_notification` count only for a started id (`ClaudeParseState.tasks`). The notification's `status` maps to `TaskStatus::{Completed, Stopped, Failed}`, and an unknown status maps to Failed. |
| `claude.rs:1321` `a_background_shell_is_a_task_without_agent_type` | The only test of a background shell. It is a **hand-written line**, not a recording. |
| `crates/ac-core/src/agents/event.rs:104-138` | `TaskStarted`, `TaskProgress`, `TaskStep` and `TaskFinished` (ts-rs, in `ui/src/bindings/AgentEvent.ts`). |
| `ui/src/features/chat/group.ts:128-155` | `TaskBlock { status: "running" \| TaskStatus, startedAt, endedAt, background, agentType, … }`. `isBackgroundCommand(block)` = background, no agent type, and not an `Agent`/`Task` tool row. An `exited` row stops the open cards of its launch (`run_id`), and an exit that names no launch stops all of them (S-CH-12). |
| `ui/src/features/chat/TaskCard.tsx` | A background command already has a card **in the transcript**, with the terminal icon, the label "Lệnh chạy nền" and its status. |
| i18n | `chat.task.command` "Lệnh chạy nền" / "Background command", `chat.task.running` "Đang chạy", `chat.task.stopped` "Đã dừng". |
| `docs/research/feature-gaps-claude-codex.md` §2.1 (17/11, claude 2.1.326) | The CLI accepts the control requests `stop_task` and `background_tasks` (both answered `success`; no task was running, so neither request's fields were checked). The SDK's `Query.stopTask(taskId)` and `backgroundTasks()` are the documented forms. |
| `fixtures/protocol/claude-commands.jsonl:41` | `system/background_tasks_changed` with `"tasks": []` (after `/clear`). A non-empty list was never seen. |

**What is missing:**
- (a) Nothing above the message box: no card, no pill, no list.
- (b) No Stop for one task. Only "Stop" for the turn (`session_stop` → `interrupt`) and Sleep for the agent exist.
- (c) No recording of a real background shell. The fixtures hold only foreground `local_bash` tasks
  (`claude-interrupt.jsonl:24`, `claude-steer.jsonl:23`, both `"is_backgrounded": false`) and one subagent.
- (d) A running background command can be **older than the first page** of the transcript (S-CH-17 reads the newest
  200 rows, reaching back only to open permission and question requests), so a list built from the loaded rows can miss
  it.
- (e) **Stale cards after an app crash.** The S-CH-14 restore closes open requests only for a session that was in a
  turn. A background command usually outlives its turn, so after a crash its card has no `exited` row and stays
  "running" forever (belief, from reading `sessions/hooks/lifecycle.rs:140-190`; T02 proves it with a RED test).
- (f) The CLI's own task id (`task_id`, for example `"bwnhk66m8"`) is dropped. Only `tool_use_id` is kept, and
  `stop_task` most likely needs the former (belief).

## 2. CLI events (Claude)

| CLI line | Today | After M26 | Evidence |
|---|---|---|---|
| `assistant` `tool_use` `Bash` with `input.run_in_background: true` | `ToolStarted` (tool row) | same | belief: the subagent fixture shows the input key with `false` |
| `user` `tool_result` for it (returns at once: "running in background with ID …") | `ToolFinished` | same | belief, T01 records it |
| `system/task_started {task_id, tool_use_id, description, task_type:"local_bash", is_backgrounded:true}` | `TaskStarted { background: true, agent_type: None }` | same; the adapter also keeps `tool_use_id → task_id` | unit test only; T01 records it |
| `system/task_progress` for a shell | `TaskProgress` if started | same | never seen for a shell; T01 says if it exists |
| `system/task_notification {task_id, tool_use_id, status, output_file, summary}` | `TaskFinished` | same | the fields seen for foreground shells (`claude-interrupt.jsonl:27`) |
| `system/task_updated {task_id, patch}` | ignored | ignored | `claude-subagent.jsonl:13` |
| `system/background_tasks_changed {tasks:[…]}` | ignored | ignored in this plan. If T01 shows it lists running shells with their ids, it becomes the cross-check of the transcript-source decision | `claude-commands.jsonl:41` (empty list only) |
| host → `control_request {subtype:"stop_task", task_id}` | never sent | sent by Stop | accepted 17/11 without a task; the field name `task_id` is a belief; T01 proves it |
| CLI → `control_response` to it | ignored | ignored. The card stops when the `task_notification` `stopped` arrives | belief |
| a background shell ends while no turn runs | ? | ? | **unknown**: does the CLI start a turn by itself to tell the model (the `<task-notification>` prompt seen in `team/hooks.rs:140`)? T01 records it, and T02's state rule follows the recording |

**Codex.** The stable app-server has no background terminal. The experimental API lists
`thread/backgroundTerminals/list|terminate|clean` (`feature-gaps-claude-codex.md` row "Terminal nền"), and the adapter
does not opt into experimental methods. Codex is out of M26: `stop_task` answers `TaskStopUnavailable`, and the pill
never shows. A later Codex step needs its own spike.

## 3. Design

```
 claude CLI ── task_started(bg) ──► ClaudeParseState: tasks {tool_use_id → task_id} ──► TaskStarted ─► transcript row
            ◄─ control_request stop_task(task_id) ◄── ClaudeHandle::stop_task(tool_use_id) ◄── chat.stop_task ◄── IPC
            ── task_notification(stopped) ──► TaskFinished ─► transcript row ─► card leaves the pill
 window: transcript rows ─► group.ts TaskBlock ─► runningBackgroundCommands(blocks, live) ─► card + pill + list
```

Decisions (each has a test in §6):

- **D1. One truth: the transcript.**
  - "Running" = a `TaskBlock` with `isBackgroundCommand` and status `"running"`, in a session whose agent is live
    (state not `sleeping`, `exited`, `disconnected` or `starting`).
  - No new event type and no second list in the core: the card, the pill and the transcript card can never disagree.
  - The `live` condition is the second guard against a stale row.
- **D2. The first page reaches back to running background commands,** as S-CH-17 does for open requests. The page
  starts at the oldest `task_started` with `background: true` that has no `task_finished` and no later `exited` of its
  launch.
- **D3. Stale rows are closed in the core** (approved 03/12/2026).
  - When the agent process exits, the existing launch rule stops the cards.
  - At restore (the S-CH-14 pass), one `TaskFinished { status: Stopped, summary: None, usage: None }` is written per
    running background task, **only for chat sessions whose agent process is not running**. The session's state does
    not matter.
  - A session whose agent is still alive keeps its tasks running. The user agreed on 02/12 that quitting may later
    keep agents running (R8), and a shell under a live agent is still running.
  - "Stopped" is not tied to the app restart. It says that the process that ran the shell is gone. No new status is
    needed.
- **D4. Stop is a control request, keyed by our id.**
  - The window sends `TaskStarted.id` (the tool-use id).
  - The Claude adapter translates it to the CLI's `task_id` through a map that the reader thread fills, shared like
    `pending` (`Arc<Mutex<…>>`).
  - Stop is fire-and-forget. The card stays "Đang dừng…" until the `task_notification` arrives. After 10 s without it,
    the row returns to running and shows "Không dừng được lệnh này".
- **D5. The turn is never touched.** Stop does not call `interrupt` and does not change the session's state. The
  header's Stop still ends the turn. Whether background shells survive an interrupt is recorded in T01; if they
  survive, the pill stays.
- **D6. Cost.**
  - The selector runs on the already-grouped blocks (no second pass over the items).
  - The age text updates every 30 s by one timer, and only while the pill or the card is shown.
  - No new core event, so the M24 freeze work is untouched.

## 4. Interfaces

**Rust (ac-core):**
```rust
// agents/mod.rs — AgentHandle
/// S-CH-18: stops one background command the agent left running. `task_id` is `TaskStarted.id` (the tool-use id).
fn stop_task(&mut self, _task_id: &str) -> Result<()> {
    Err(CoreError::coded(ErrorCode::TaskStopUnavailable, "This agent cannot stop a background command"))
}

// agents/claude.rs
pub fn encode_stop_task(request_id: &str, cli_task_id: &str) -> String;
// {"type":"control_request","request_id":<id>,"request":{"subtype":"stop_task","task_id":<cli task id>}}
// ClaudeParseState.tasks: HashSet<String> → Arc<Mutex<HashMap<String, Option<String>>>> (tool-use id → the CLI's
// task_id; None when the line had none), shared with ClaudeHandle. ClaudeHandle::stop_task: unknown id →
// ErrorCode::TaskNotRunning; otherwise write encode_stop_task.

// sessions/runtime_chat/mod.rs
pub fn stop_task(&self, id: &str, task_id: &str) -> Result<()>;
// a chat session with a running agent; Blank, terminal or no process → CoreError::Invalid (as `compact`).

// error.rs — two new codes (ts-rs ErrorCode, with UI strings)
ErrorCode::TaskStopUnavailable, ErrorCode::TaskNotRunning

// db/sessions.rs
pub(crate) fn running_background_tasks(conn: &Connection, id: &str) -> Result<Vec<(i64, String)>>; // (seq, task id)
// used by D2 (the first page's floor) and D3 (the restore pass)
```

**IPC (src-tauri, `commands/sessions.rs`):**
```rust
/// Stops one background command of the session's agent (S-CH-18); the turn goes on.
#[tauri::command]
pub async fn session_stop_task(app: AppHandle, id: String, task_id: String) -> Result<(), String>
// → core.chat.stop_task(&id, &task_id); registered in the invoke handler
```

**ts-rs:** no new transcript type. `TaskStarted`, `TaskProgress`, `TaskFinished` and `TaskStatus` are reused. Only
`ErrorCode.ts` gains the two codes (regenerated by `export_bindings`).

**UI (`ui/src/ipc/api.ts`, `tauri.ts`, `fake.ts`):**
```ts
sessionStopTask(id: string, taskId: string): Promise<void>; // invoke("session_stop_task", { id, taskId })
```
- **FakeApi:** for a running background task, it resolves and appends `task_finished` `stopped` after 300 ms;
  otherwise it rejects with `TaskNotRunning`.
- **FakeApi seed:** session `s-bg` has two running background commands ("npm run dev", "cargo watch -x test") and one
  finished one, so the browser view and the screenshots have data.

**UI files:**
- `ui/src/features/chat/backgroundCommands.ts`:
  - `runningBackgroundCommands(blocks: Block[], live: boolean): TaskBlock[]`, newest first;
  - `backgroundAge(startedAt: string, now: number): { key: string; n?: number }`.
- `ui/src/features/chat/BackgroundCommands.tsx` and its test.
- The styles in the chat stylesheet.
- `ChatView.tsx` mounts it between `StallNotice` and `Composer`.

**Strings** (vi / en; the terms follow `chat.task.*` and GLOSSARY):

| Key | vi | en |
|---|---|---|
| `chat.bg.count.one` | `{n} lệnh chạy nền` | `{n} background command` |
| `chat.bg.count.other` | `{n} lệnh chạy nền` | `{n} background commands` |
| `chat.bg.stop` | `Dừng` | `Stop` |
| `chat.bg.stopLabel` | `Dừng lệnh chạy nền: {description}` | `Stop background command: {description}` |
| `chat.bg.stopping` | `Đang dừng…` | `Stopping…` |
| `chat.bg.stopFailed` | `Không dừng được lệnh này` | `Could not stop this command` |
| `chat.bg.age.now` | `vừa xong` | `now` |
| `chat.bg.age.minutes` | `{n} phút` | `{n} min` |
| `chat.bg.age.hours` | `{n} giờ` | `{n} h` |
| `chat.bg.listLabel` | `Lệnh chạy nền đang chạy` | `Running background commands` |
| `error.code.task_stop_unavailable` | `Agent này không dừng được lệnh chạy nền` | `This agent cannot stop a background command` |
| `error.code.task_not_running` | `Lệnh này đã dừng` | `This command has already stopped` |

The two `error.code.*` keys follow the existing mapping: `ui/src/ipc/errorText.ts` maps the snake_case code to its
key, and `errorText.test.ts` lists every code, so both files gain the two codes in T02.

## 5. UI

- **The card**, for the newest running command:
  - one row above the message box, as wide as it;
  - a spinner (the shape says "running");
  - the description in bold, cut with an ellipsis and shown in full in the title;
  - "Đang chạy · vừa xong";
  - a `Dừng` button (text, not an icon only).
  - While stopping, the spinner becomes a square stop glyph and the text says "Đang dừng…".
  - Not shown when nothing runs.
- **The pill** `{n} lệnh chạy nền ⌄`, under the card, when one or more commands run.
  - It counts **all** running commands, the card's one included (as in the screenshot).
  - It is a button with `aria-expanded`. It opens a list (a popover above the message box, `role="list"`, labelled
    `chat.bg.listLabel`).
  - Each row has the spinner, the description, the age and `Dừng`.
  - Escape or a click outside closes the list, and focus goes back to the pill.
  - The list scrolls after 6 rows.
- **State by shape:** spinner = running, square = stopping. A finished command leaves the list at once; its result
  stays in its transcript card (S-CH-12). Colour is never the only sign.
- **Look:** the Mac look of M20 (tokens only, no new colour). At 960×600, the card and pill take at most two rows, and
  the list opens over the transcript, never over the message box.
- **Keyboard:** Tab reaches the card's `Dừng`, then the pill. In the list, the arrows move between rows.

## 6. Tasks

| Task | Lane | Size | Depends |
|---|---|---|---|
| T01 | R | S | 0.3.0 Release published |
| T02 | R | M | T01 |
| T03 | U | M | T02 |
| T04 | L | S | T01–T03 |


### Task M26-T01 (R, S): record a real background shell (spike, `AC_LIVE`, costs a few haiku turns)

**Approved 03/12/2026 for after the 0.3.0 Release is published. Nothing is recorded before then.**

- [ ] **Step 1: two new recorder scenarios** in `tools/record-fixture.mjs`, both Claude only, haiku, `--safe-mode`,
  as the existing ones.
  - `background`: the prompt asks for `ping -n 30 127.0.0.1` with `run_in_background`. After `task_started`, the
    recorder waits 3 s and sends `stop_task` with the line's `task_id`. Then it waits for `task_notification` or 15 s,
    sends `background_tasks` once, and ends the turn.
  - `background-idle`: the prompt asks for `ping -n 6 127.0.0.1` in the background and to answer "started". The
    recorder then sends nothing for 20 s and keeps every line that arrives without a user message.
- [ ] **Step 2: record** `fixtures/protocol/claude-background.jsonl` and `claude-background-idle.jsonl`. Scrub them as
  the recorder does, and fake the API-issued ids (`msg_`, `req_`, request hashes) with the same prefix and length, as
  in M25-T01.
- [ ] **Step 3: PROTOCOLS §1, "Background commands",** written from the recordings:
  - the `task_started` / `task_notification` fields;
  - the exact `stop_task` request and its reply;
  - what `background_tasks` returns;
  - whether `background_tasks_changed` lists the shell;
  - whether the shell survives an interrupt (one more run of `background` with an interrupt instead of the stop);
  - what the CLI does on its own when the shell ends while no turn runs.
- [ ] **Step 4:** a `> NOTE:` under T02 if the recording contradicts D3, D4 or D5. If it does, the CEO decides before
  T02.

### Task M26-T02 (R, M): the core (S-CH-18)

**Files:**
- `crates/ac-core/src/agents/{mod.rs, claude.rs}`
- `crates/ac-core/src/sessions/runtime_chat/mod.rs`
- `crates/ac-core/src/sessions/hooks/lifecycle.rs`
- `crates/ac-core/src/db/sessions.rs`
- `crates/ac-core/src/error.rs`
- `src-tauri/src/commands/sessions.rs`, `src-tauri/src/lib.rs`
- `ui/src/bindings/ErrorCode.ts` (generated)
- `ui/src/ipc/{errorText.ts, errorText.test.ts}` and the two `error.code.*` keys in the vi and en files that hold the
  other codes

**Tests to write first (RED: each fails on an assertion, never on a compile error):**

| Test (`// S-CH-18`) | Where | Asserts |
|---|---|---|
| `claude_background_replay_maps_start_and_stop` | claude.rs | the T01 fixture gives one `TaskStarted { background: true, agent_type: None }` and one `TaskFinished { status: Stopped }`, both with the shell's tool-use id |
| `stop_task_writes_the_cli_task_id` | claude.rs | after the recorded `task_started`, `stop_task(<tool-use id>)` writes exactly the request T01 recorded, with the CLI's `task_id` |
| `stop_task_of_an_unknown_or_finished_task_is_task_not_running` | claude.rs | `ErrorCode::TaskNotRunning`, and nothing is written |
| `codex_cannot_stop_a_task` | codex.rs (default method) | `ErrorCode::TaskStopUnavailable` |
| `stop_task_needs_a_running_chat_agent` | runtime_chat | a sleeping session or a terminal session gives `Invalid`, and the session state is unchanged |
| `stop_task_leaves_the_turn_and_the_state_alone` | runtime_chat (fake agent) | `state` before = after, and no `interrupt` was written |
| `first_page_reaches_back_to_a_running_background_command` | db / sessions | with 300 rows after a running background `task_started`, the first page starts at it; it does not start there once the task is finished |
| `restore_closes_background_commands_of_a_dead_agent` | lifecycle | a chat session in `waiting_input` whose agent process is not running, with one running background task, gets exactly one `task_finished` `stopped` at restore; a session without one gets no row |
| `restore_keeps_the_background_commands_of_a_live_agent` | lifecycle | a chat session whose agent process is running at restore (R8: quit may keep agents alive) keeps its running background task: no `task_finished` row, and `runningBackgroundCommands` still lists it (approved 03/12/2026) |
| `live_claude_background_shell_stops` | `tests/live_agents.rs`, `#[ignore]`, `AC_LIVE=1` | a real background shell becomes `TaskStarted` and `stop_task` ends it within 10 s |

- [ ] **Step 1:** write the tests, run them, and see them fail for the stated reason.
- [ ] **Step 2:** write the code of §4 (the map in place of `HashSet`, `encode_stop_task`, `stop_task` on the trait,
  the runtime and the command, the two `ErrorCode`s, `running_background_tasks` and its two callers).
- [ ] **Step 3:** GREEN.
- [ ] **Step 4:** `export_bindings` (`ErrorCode.ts`), clippy, fmt. `error.rs` is a shared path, so run
  `cargo test --workspace --all-features --no-fail-fast`, then typecheck, then the full vitest (shared paths).

### Task M26-T03 (U, M): the window (S-CH-18)

**Files:**
- `ui/src/features/chat/{backgroundCommands.ts, BackgroundCommands.tsx, BackgroundCommands.test.tsx, backgroundCommands.test.ts, ChatView.tsx}`
- the chat stylesheet
- `ui/src/ipc/{api.ts, tauri.ts, fake.ts}` and a `fake.backgroundTasks.test.ts`
- `ui/src/i18n/{vi.ts, en.ts}`

**Tests to write first:**

| Test (`// S-CH-18`) | Asserts |
|---|---|
| `runningBackgroundCommands` (unit) | only background commands with status `running`, newest first. A subagent (background or not), a foreground shell, and a finished or stopped command are left out. Nothing is returned when `live` is false. An `exited` row of the launch empties it |
| `backgroundAge` (unit) | under 60 s = now; 59 min = 59 min; 2 h = 2 h |
| card + pill | the newest running command is the card; the pill says `2 lệnh chạy nền` (vi) and `2 background commands` (en), and `1 background command` with one; nothing is rendered with none or when the session sleeps |
| list | the pill opens the list with one row per command (`aria-expanded`); Escape closes it and focus returns to the pill |
| Stop | `Dừng` calls `sessionStopTask(session, taskId)` once; the row shows `Đang dừng…` and the square glyph; the arriving `task_finished` removes it; a rejection or 10 s without `task_finished` puts the row back with `Không dừng được lệnh này` |
| FakeApi | `sessionStopTask` on a running background task appends `task_finished` `stopped`; on a finished one it rejects with `TaskNotRunning` |
| i18n | every new key exists in vi and en (the existing key-parity test covers it) |

- [ ] **Step 1:** RED.
- [ ] **Step 2:** code.
- [ ] **Step 3:** GREEN: the new files, the chat folder, and `npm --prefix ui run typecheck`.
- [ ] **Step 4: screenshots** (FakeApi, own Vite port):
  - sizes 1440×900, 1280×720 and 960×600;
  - dark and light themes, vi and en;
  - states: none, one, three with the list open, stopping, stop failed.
  - Every image is viewed.

### Task M26-T04 (L, S): closure

- [ ] **SPEC:** a new **S-CH-18 Background commands**, the text of §5 in requirement form. S-CH-12 gains one line:
  "a running background command also shows above the message box (S-CH-18)".
- [ ] **PROTOCOLS:** the T01 section, and the `stop_task` row in "Host → CLI".
- [ ] **Bookkeeping:** the ROADMAP line, the plan ticks, the VERIFIED NOTE, then `node scripts/traceability.mjs` and
  `--check`.


## 7. Decisions

- Q1: the transcript is the source of the list.
- Q2: the pill counts shell commands only; subagents keep their existing cards.
- Q3: background-command completion notifications are out of scope.
- Q4: command output is out of scope.
- Q5: T01's AC_LIVE recording is approved only after the 0.3.0 Release is published; keep it to a few haiku turns.
- D3: restore closes running background tasks only when the chat agent process is not running, regardless of session state.

## 8. Sizes and risks

- T01: S; two scenarios, two recordings, one PROTOCOLS section. T02: M; about 10 Rust tests and the shared error code checks. T03: M; component, Api, tests and screenshots. T04: S.
- A different stop request field or reply is caught by T01 before implementation.
- If a shell ending starts a turn without a user message, `set_state_input` must accept it; T01 records it and T02 tests the observed behaviour.
- The restore pass also closes stale background tasks in old transcripts once.
