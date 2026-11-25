# M16 — Ổn định & hiệu năng (Stability and performance) Implementation Plan

Fix the silent ways the app loses the user's work or misreports it, then make long sessions and many agents cheap. No
new feature surface: every task closes a P0 or P1 finding of the 23/11/2026 audit, re-located in the code below with
`file:line` on `main` at e6d3e9e2 + the M15 docs (eea2fba8).

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- **Never lose work silently (P0):** quit asks while agents run (T01); Claude's edits reach Changes, turn diffs and the
  ledger (T02); a turn cut by an app stop says so and its dead requests close (T03); one unreadable row never blocks a
  session (T04); drafts and notes survive (T05).
- **Numbers and guards that hold (P0):** Claude tokens count cache (T06); the risky list covers the commands that
  destroy work (T07); every error has a code and a translated title (T08); tests stop leaking temp folders (T09); a
  failed list at start does not kill the window (T10).
- **Long use stays fast (P1):** paged transcripts, frame-batched streaming, incremental grouping (T11); sidebar renders
  only what changed (T12); palette and settings search index once (T13); ledger drafts are cheap and keep edits (T14);
  team leads wait on events (T15); terminals survive switching and output is batched (T16); the lost list listens to its
  own event (T17).

**Done criteria:**
- Each P0/P1 item has a red test named in its task, red by assertion, green after.
- `npm run check` is green; `node scripts/traceability.mjs --check` passes with the new ids S-GL-13, S-GL-14,
  S-CH-13..17, S-TM-5, S-TEAM-15, S-TEAM-16 covered or accepted.
- `node scripts/cargo-test-tmp.mjs` (T09, part of `npm run check`) leaves no folder in its test temp root.
- The UI tasks passed the wording review and the UX review of Global Constraints, findings fixed.

**Architecture:** ARCHITECTURE §20 (new; its §20.3–20.4 amend the §6.1 and §6.2 tables) and a note under §5.1.
- **No new module.** Each fix lands where the defect is (adapter, lifecycle, store, view).
- **IPC changes:** `session_open` returns a `TranscriptPage` (T11a); new commands `app_quit`, `app_quit_pending`,
  `app_quit_cancel` (T01a), `app_restart` (T10), `team_budget_set` (T06b), `session_transcript_page` gets an `Api`
  method (T11a, the command exists); `ledger_draft` gains `fresh` (T14a). New events `app://quit-requested` (T01a) and
  `lost-changed` (T17). Errors keep the `String` wire type with a `[code] ` prefix (T08a, §20.1).
- **No migration.** The per-team budget is a `settings` row `team.budget:<lead_id>` (the `team.live:` pattern of M10).

**Tech stack:** Rust (ac-core, rusqlite, tokio, serde, ts-rs), Tauri 2, React 19 + TS, zustand 5 (its bundled
`zustand/middleware` `persist`), Vitest, Node (scripts). **No new crate, no new windows-sys feature, no npm package.**
ARCHITECTURE §1 is unchanged.

**Spec:** `docs/product/SPEC.md`: new S-GL-13, S-GL-14, S-CH-13..17, S-TM-5, S-TEAM-15, S-TEAM-16; amended (each with
an "*M16 (23/11/2026)*" line, never silently) S-GL-12, S-SE-10, S-CG-4, S-DT-1, S-TEAM-4, S-TEAM-5, S-TEAM-11, S-MEET-10,
S-LG-3, S-LG-4. Reused: S-GL-1, 5, 6, 8, 10, S-CH-2, 7, 11, S-PM-1, S-SB-6, S-PA-2, S-SE-2, S-UB-2, S-UB-5.

**Source:** audit 23/11/2026 (`~/.claude/dossiers/agent-console/2026-11-16-implement/mockups/audit-2026-11-23.html`,
P0 #1, 2, 5, 7–11; P1 #12–15 and the per-feature P1 items for terminal, palette and recovery). Approved by the user on
23/11/2026 as the top priority. The audit's P0 #3 (backup) and #4 (watchdog) went to the M13/M14 leads; #6 (DB tabs) is
M17.

## Decisions taken in this plan (defaults; the CEO may overrule before the task starts)

- **D1 Quit confirm: redo on `main`, port the code.** `rust/quit-confirm` (24b7c512 + a merge) is 722 commits behind
  `main`, `ui/quit-confirm` (afb5dfbb, e12d78f7 + three merges) 630; `main.rs`, `tray.rs`, `App.tsx`, the i18n files and
  `ui/src/ipc/*` all moved. T01a/T01b copy their pieces by hand (`RunningWork`, `Core::running_work` and its 2 tests,
  the `QuitGate` state machine and its 11 tests, `QuitConfirm.tsx` and its test, the strings) into today's files; the
  gate moves out of `main.rs` into `src-tauri/src/quit.rs`. The two branches are not merged; T01b's commit names them so
  the user can delete them.
- **D2 Claude file edits:** from the `tool_use_result` of a successful Edit/Write/MultiEdit/NotebookEdit (the fixtures
  show `{"type":"create","filePath":…,"structuredPatch":[]}`), not from the tool input, so a refused or failed edit
  reports nothing. The diff is the `structuredPatch` hunks rendered as unified text.
- **D3 Token counting:** Claude `input_tokens` becomes `input_tokens + cache_creation_input_tokens +
  cache_read_input_tokens`, because Codex's `last.inputTokens` already includes its cached input (codex.rs:246-248). One
  meaning for both agents, no new field. Rows written before M16 keep their count (no backfill).
- **D4 Risky list stays a deny-list, extended** (T07). An allow-list would flag nearly every command agents run (build,
  test, grep, ls…), so every A in "Cần bạn" would open the session and Allow would take two presses for routine work:
  alarm fatigue that teaches the user to double-press without reading. The flag is a speed bump for the irreversible,
  not the security boundary (the permission mode is, S-PM-1). The list targets what destroys work, publishes, reaches
  the network or runs hidden code. Beyond the audit's list it adds `powershell/pwsh -EncodedCommand` (hidden code, same
  class as `iex`). `Remove-Item` is already risky for every path (peek.rs:16), stricter than "non-worktree paths"; kept.
- **D5 Error wire format:** a `String` `"[<code>] <detail>"` made in one place (`commands/mod.rs::blocking` and
  `ipc_error`), not a typed `IpcError`. Typing it would change ~170 command signatures in 19 files that open M13, M14
  and M15 tasks also edit. Revisit when those close (Rejected).
- **D6 Ledger file location: stays in the project's main folder**, not the worktree. S-LG-5 reads prior attempts from
  the main folder when a new session is created; an entry written into a worktree is invisible to every other session
  until merged, and is lost if the worktree is deleted after Done (the usual next step). The fix for the audit's
  complaint is honesty: the review dialog names the file and says "chưa commit" (T14b).
- **D7 Drafts keep text only.** Attachments are temporary copies (`attachments_from_clipboard`), so a restored path can
  point at nothing. Text up to 200 000 characters per session.
- **D8 `team_wait` cap 10 minutes** if the CLIs' MCP tool-call timeouts can be raised by the app for the team server
  (Claude `MCP_TOOL_TIMEOUT`, Codex `tool_timeout_sec`; believed, proved in T15's live test). If not proved, the cap
  stays 50 s and only the event-driven wake and the structured report ship (`> NOTE:` under T15).
- **D9 No sweep of the user's `%TEMP%`.** T09 contains and detects new leaks; the ~43 000 folders already there are the
  user's to delete (a manual command in T09's notes). A test never deletes outside its own temp root.

## Global Constraints

- **AGENTS.md applies in full:** test first; exact names; ts-rs for every IPC type; a FakeApi implementation for every
  new or changed command in the same task; `t()` with vi and en keys; `ac-core` without tauri; `CREATE_NO_WINDOW`;
  `PathBuf` only.
- **Red by assertion, never by a compile error.** A new function, field or command lands in the test commit as a stub
  that returns a neutral value (empty, `None`, unchanged input), so the named test fails on its assertion. A red that
  is a compile or import error is not a red.
- **No new dependency.** ARCHITECTURE §1 is unchanged. Anything else: stop and write "needs approval" under the task.
- **No real CLI, WSL or SSH in tests.** Adapter tests replay fixtures (new ones under `fixtures/protocol/`, synthetic
  where marked); runtime tests use the existing fake agent; live tests only with `AC_LIVE=1` (`#[ignore]`), models
  `AC_LIVE_CLAUDE_MODEL` / `AC_LIVE_CODEX_MODEL`.
- **Tests clean up after themselves** (T09 enforces it): a test's temp folder is removed when it ends, the `Core` is
  dropped before its folder, no `mem::forget` of a value that owns a `TempDir`.
- **Each UI task owns its i18n fragment** `ui/src/i18n/settings/st<nn>.{vi,en}.ts` (glob-merged, as `ub<nn>`, `op<nn>`,
  `sw<nn>`), so tasks never conflict in `vi.ts`/`en.ts`.
- **Quality bar (user, 23/11/2026).** Every UI task (T01b, T02, T03, T04, T05, T06c, T08b, T10, T11b, T12b, T13, T14b,
  T16b, T17):
  - **matches or beats the market leaders**: Claude desktop, Cursor, Conductor, VS Code, Linear. The task's
    **Benchmark** line says how one or two of them handle the same moment and what M16 does; "the same as X" needs a
    reason;
  - **wording**: every string natural Vietnamese and English, through `t()`; the same term for the same thing everywhere
    (table below); addressed as "bạn"; numbers and dates per S-GL-1; **no raw error text as a title** (S-GL-13);
  - **every state designed**: empty, loading, error, offline / CLI missing, and the in-between ones the core can reach
    (pending, closed by restart, unreadable). A control that cannot act is hidden or disabled with its reason. No dead
    button, no half-done state;
  - **keyboard and a11y**: Tab order, visible focus, Esc, accessible names, live regions (S-GL-6, 8), IME (S-GL-10),
    reduced motion (S-GL-9);
  - gets a **wording review** and a **UX review** in addition to the code review; each review's findings are fixed
    before merge.
- **Terms** (vi / en), fixed for M16 and checked by the wording review:

  | Concept | vi | en |
  |---|---|---|
  | session | phiên | session |
  | turn | lượt | turn |
  | permission request | yêu cầu quyền (card title stays "xin quyền" where S-CH-7 has it) | permission request |
  | question | câu hỏi | question |
  | unsent text in the message box | bản nháp | draft |
  | interrupted by the app closing | bị ngắt vì app đã đóng | interrupted: the app closed |
  | token budget | ngân sách token | token budget |
  | try again / copy details | Thử lại / Sao chép chi tiết | Try again / Copy details |
  | quit / stay | Thoát / Ở lại | Quit / Stay |

- **Data loss and security reviews** where the table flags them; the reviewer greps the diff for logging of typed text,
  drafts, paths or command lines (never logged).
- **Traceability:** T00 adds every new id with an "Accepted gap: planned in M16-Tnn" line; the task whose test names the
  id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`. T01a/T01b remove the S-SE-10 gap line.
- **Lanes:** **R** = Rust worker, **U** = UI worker, **RU** = one worker, Rust first then the listed UI files, **L** =
  lead. The UI lane (U and RU) is serial within M16.
- **∥M13/M14** = **yes** only if the task touches no file of an open M13 task (T01, T17, T18, T22–T27) or M14 task
  (T01, T07–T20) and waits for none. `src-tauri/src/main.rs`, `ui/src/ipc/*`, `crates/ac-core/src/model.rs`,
  `crates/ac-core/src/agents/event.rs` and the generated bindings count as shared. The "M15" column names the M15 task
  that edits the same file (merge order: whichever lands first, the other rebases).

## Edge cases (each has a red test in the task named)

- **Quit while the count cannot be read:** still asks, with the generic sentence. T01a `quit_uncounted_work_asks_unless_setting_off`.
- **Quit twice / Quit then Stay then Quit:** one exit; a cancelled ask never resurfaces. T01a
  `quit_two_force_requests_exit_exactly_once`, `quit_cancel_then_request_asks_again`.
- **Close button with "hide to tray" on:** hides, never asks (nothing stops). T01a `close_hides_to_tray_without_asking`.
- **Claude Edit refused or failed:** no FileChanged. T02 `claude_failed_or_denied_edit_reports_nothing`.
- **Plan file written by Claude in plan mode outside the worktree:** reported like any write (the Changes view lists
  only the worktree's git status anyway). T02 `claude_write_outside_cwd_still_reported`.
- **App killed while a permission card was open:** after restart the card is closed and A/D do nothing. T03
  `restart_closes_open_permission_and_question`; UI `closed_by_restart_card_cannot_be_answered`.
- **Auto-resume on restart is on:** the notice is written before the agent restarts; nothing is re-sent. T03
  `notice_precedes_auto_resume`.
- **A row written by a newer app (an M15 `AgentSwitched` read by an older build) or a damaged row:** the session opens.
  T04 `unknown_row_never_blocks_open`, `transcript_page_tolerates_unknown_row`.
- **Two windows of storage (dev and release) or a corrupt `ac.unsent.v1`:** ignored, empty drafts. T05
  `corrupt_draft_storage_is_ignored`.
- **Pane closed by a shortcut 300 ms after typing a note:** saved. T05 `note_saved_when_pane_closes`.
- **Old TurnCompleted rows:** their count is unchanged. T06a `old_rows_keep_their_count`.
- **`git restore --staged x`** (only unstages): not risky; `git restore .` is. T07 `risk_table`.
- **A core error with no code** (a site T08a did not convert): generic translated title by kind + raw detail. T08b
  `uncoded_error_gets_kind_title`.
- **Settings fail at start (the core did not open):** whole-window failure with Copy details and Khởi động lại app.
  T10 `settings_failure_offers_restart_and_copy`.
- **An open permission request older than the first page:** still in the opened page. T11a
  `open_page_includes_older_pending_request`.
- **Streaming in a session that was let go of (evicted):** ignored until it is opened again, then read from the core.
  T11b `evicted_session_is_read_again_on_open`.
- **Turn diff while the oldest task card is still running:** incremental grouping equals full grouping. T11b
  `incremental_grouping_equals_full_for_every_split`.
- **Recent sort while only `updated_at` changes:** the card moves at most 30 s late. T12a `activity_only_change_throttled_30s`.
- **Ledger draft reopened after the user edited it:** the edit is shown, no agent call. T14a `reopen_returns_pending_draft_without_call`.
- **`team_wait` with no worker running:** returns at once with the state, never waits the cap. T15 `wait_returns_at_once_when_nothing_runs`.
- **Keystroke echo in a terminal:** not delayed by batching. T16a `first_chunk_after_idle_flushes_at_once`.
- **A fourth terminal opened:** the least recently used one is disposed and comes back from the 256 KB backlog. T16b
  `fourth_terminal_disposes_least_recent`.

## Risk flags

| Flag | Where |
|---|---|
| Data loss | T01a/b (quit stops agents), T03 (closing requests must never resend), T04 (unknown rows are never rewritten), T05 (drafts, notes), T09 (tests must delete only their own root), T14a (edited draft kept) |
| Security | T07 (risk classification), T08a (error detail may carry paths: shown to the user, never logged anew), T15 (MCP timeouts, report content) |
| Money (tokens) | T06a/b (budget accuracy), T14a (draft cost), T15 (lead polling) |
| Shared types | T03, T04 (`AgentEvent`, bindings; M15-T02 adds variants too) |
| Process leaks | T01a (quit path still runs `shutdown`), T16a (PTY forwarder thread ends with the PTY) |

## Review Focus

1. **Nothing is lost or resent.** T01a `quit_confirmation_respects_setting_and_running_work`; T03
   `restart_closes_open_permission_and_question`, `notice_precedes_auto_resume`; T04 `unknown_is_never_written`; T05
   `draft_survives_reload`; T14a `reopen_returns_pending_draft_without_call`.
2. **Claude and Codex look the same downstream.** T02 `claude_edit_write_multiedit_notebook_report_file_changed`; T06a
   `claude_turn_counts_cache_tokens`.
3. **The risky list is honest.** T07 `risk_table`.
4. **No raw error as a title.** T08a `every_core_error_has_a_code`; T08b `describe_error_table`, `error_codes_have_vi_and_en`.
5. **Cost is proportional to change, not to history.** T11a `open_reads_one_page`; T11b
   `delta_burst_renders_once_per_frame`; T12a `append_without_card_change_emits_no_session_changed`; T12b
   `unrelated_card_does_not_rerender`; T13 `index_built_once_per_language`; T16a `burst_coalesces_into_one_chunk`.
6. **Tests leave nothing behind.** T09 `leftover_entries_fail_the_run`, `checked_temp_dir_panics_when_not_removed`.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M13/M14 | M15 | Flags |
|---|---|---|---|---|---|---|
| T00 | L | Docs: SPEC ids + amendments, ARCHITECTURE §20, plan, ROADMAP, TRACEABILITY gap lines | – | yes | – | – |
| T01a | R | Quit gate: `RunningWork`, `QuitGate`, close/tray/Alt+F4 path, `app_quit*` + FakeApi | T00 | no (ipc) | – | data |
| T01b | U | `QuitConfirm` dialog | T01a | no (ipc) | – | data |
| T02 | RU | Claude `FileChanged` from tool results; Changes refresh on turn end | T00 | yes | T03 (`claude.rs`) | – |
| T03 | RU | Restart: "lượt bị ngắt" notice, close dead permission/question requests | T00 | no (bindings) | T02 (`event.rs`) | data |
| T04 | RU | `AgentEvent::Unknown { raw }`, tolerant row decoding, muted line | T03 | no (bindings) | T02 (`event.rs`) | data |
| T05 | U | Persist composer drafts; Details note saves on pause | T00 | no (`DetailsPane.tsx`, M14-T17) | – | data |
| T06a | R | Claude tokens include cache creation/read | T00 | yes | T03 (`claude.rs`) | money |
| T06b | R | Per-team budget (`team.budget:<lead>`), `team_budget_set` + FakeApi | T06a | no (ipc; `team/mod.rs`, M13-T17) | – | money |
| T06c | U | Budget editor on the lead's team header | T06b | no (ipc) | – | money |
| T07 | R | Risky list: git discard commands, `iex`, `-EncodedCommand` | T00 | yes | – | SEC |
| T08a | R | `ErrorCode`, `CoreError::Coded`, `ipc_error`, coded sites | T00 | no (`hosts/*`, `ops/*`, commands) | T05+ (commands) | SEC |
| T08b | U | `describeError`, translated titles, Copy details, keys | T08a | no (ipc) | – | – |
| T09 | R | Temp-dir leak check + fixes | T00 | yes\* | – | data |
| T10 | U | Startup: per-store errors with Thử lại; restart + Copy details on core failure | T08b | no (ipc: `app_restart`) | – | – |
| T11a | R | `session_open` → newest page (+ older pending requests); `sessionTranscriptPage` Api | T04 | no (ipc) | – | – |
| T11b | U | Paged transcript store, eviction, delta batching per frame, incremental grouping | T11a | yes | – | – |
| T12a | R | `session-changed` only when a listed field changes (activity throttled 30 s) | T00 | yes | T06 (`sessions/mod.rs`) | – |
| T12b | U | Memoised cards, child-count map, health check on CLI path change only | T12a | no (`SessionCard.tsx`, M14-T17) | T11 | – |
| T13 | U | Settings/palette index memoised per language; palette re-renders on searchable fields only | T00 | yes | T11 (palette) | – |
| T14a | R | Ledger draft: no tools, one turn, model setting, reuse pending draft, whole-transcript lines | T02 | no (bindings, ipc) | – | money |
| T14b | U | Settings row for the model; review dialog names the file, "Soạn lại" | T14a | no (ipc) | – | – |
| T15 | R | `team_wait` event-driven, longer cap, structured report | T02 | no (`team/*`, M13-T17) | – | money |
| T16a | R | PTY output batching (leading edge + 16 ms / 64 KB) | T00 | yes | – | – |
| T16b | U | Keep the last 3 terminals mounted | T16a | no (`TerminalView.tsx`, M13-T24) | – | – |
| T17 | RU | `lost-changed` event; LostSessions listens to it only | T00 | no (ipc) | – | – |
| T18 | L | Close the milestone | all | – | – | – |

\*T09 is parallel-safe as written (helpers and the test files it names). If its check finds a leak inside a file an
open M13/M14 task owns (`hosts/*`, `ops/*` tests), T09 reports it under the task (`> NOTE:`) and that task's owner fixes it.

**With M17/M18** (landed on `main` 23/11/2026 with M16's docs): M18 waits for M16 in three places: M18-T02 and
T17 (composer) after T05, M18-T11 (card) after T12b, M18-T15 (transcript) after T11b. Shared files: T13 and M18-T05,
T13, T16 (palette and settings search: M18-T13 makes the settings index bilingual, so T13's cache key is the language
pair, whichever lands second adapts); T15 and M18-T12, T19, T20 (`team/mcp.rs`, `team/mod.rs`); T14b and M18-T14
(settings rows). M17 touches only `ui/src/features/db/`, the DB commands and `pgclient/`: no overlap except the shared
IPC files.

**Waves:**
- **W0:** T00.
- **W1 (P0, Rust, parallel-safe first):** T02, T06a, T07, T09, T12a, T16a in parallel; then T03 → T04 → T11a; T01a;
  T06b; T08a.
- **W2 (UI, serial):** T01b → T05 → T06c → T08b → T10 → T11b → T12b → T13 → T14b → T16b → T17 (UI part).
- **W3 (P1, Rust):** T14a, T15 (both after T02).
- **W4:** T18.

**Parallel with M13/M14:** T02, T06a, T07, T09, T11b, T12a, T13, T16a. Every other task touches the IPC files, the
bindings or a file of an open M13/M14 task and merges after, or rebases on, those.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>` (Cargo takes one positional filter, so
several go after `--`); src-tauri tests run `cargo test -p agent-console -- <tests>`; U tasks run `npm --prefix ui test -- <file>`. Every task runs `npm run check`.

## Rejected

- **Merging `rust/quit-confirm` and `ui/quit-confirm` as they are:** 630–722 commits stale against the files they edit;
  the conflict resolution would be a rewrite anyway, without the tests running on the old base. D1.
- **Claude FileChanged from the tool *input*:** reports edits that were refused or failed. D2.
- **A separate `cache_tokens` field in `TurnCompleted`:** a second number every consumer must remember to add; Codex
  already folds cached input into its input count. D3.
- **An allow-list of safe commands:** alarm fatigue. D4.
- **A typed `IpcError` on every command now:** ~170 signatures in files open M13/M14/M15 tasks edit. Revisit after M15. D5.
- **Writing the ledger into the session's worktree:** invisible to S-LG-5 and lost with the worktree. D6.
- **Persisting attachments with the draft:** temporary copies. D7.
- **Virtualising the transcript list (react-window or own):** paging (200 rows) + "Hiện N tin cũ hơn" already bounds the
  DOM; a virtual list breaks find-in-page and screen-reader reading order. Revisit if 200 rows of a turn-heavy session
  measure slow.
- **Plain text while streaming, markdown at the end:** Claude desktop and Cursor render markdown live; batching per
  frame removes the cost without the visual jump.
- **A setting for how many terminals stay mounted:** a constant `KEEP_TERMINALS = 3` until someone asks.
- **Sweeping `%TEMP%` from a test or script:** D9.

## Open / unsure

- The `tool_use_result` shape of **Edit, MultiEdit and NotebookEdit** is believed to be
  `{filePath, oldString, newString, structuredPatch:[{oldStart,oldLines,newStart,newLines,lines:["-a","+b"]}], …}`
  (MultiEdit `edits`, NotebookEdit `notebook_path`/`edit_mode`); only Write (`type:"create"`) is in the recorded
  fixtures. T02 adds synthetic fixtures marked as such and its live test (`live_claude_edit_reports_file_changed`, AC_LIVE)
  records a real Edit.
- Whether `claude -p --tools ""` disables every built-in tool on the installed CLI (and `--strict-mcp-config` with no
  `--mcp-config` loads no MCP server): believed; T14a's live test proves it, else `--disallowedTools` with the full tool
  list is the fallback (a `> NOTE:` under T14a).
- D8 (MCP tool-call timeouts above 60 s): believed for both CLIs; T15's live test.
- Which UI views depend on `session-changed` after every append (T12a): the dev greps `api.on("session-changed"` and
  each `useSessions` reader of `updated_at` before changing the emission; believed only the Recent sort
  (`ui/src/state/sessions.ts:67`).
- T09's actual leak sources are found by running the check; the patterns named in T09 are what the code shows today.

---

### Task M16-T00 (L): Docs

**Files:** `docs/product/SPEC.md` (new ids, amendments), `docs/architecture/ARCHITECTURE.md` (a note under §5.1;
new §20), `docs/plans/M16-stability-performance.md` (this file), `docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] SPEC: S-GL-13, S-GL-14, S-CH-13..17, S-TM-5, S-TEAM-15, S-TEAM-16 added; S-GL-12, S-SE-10, S-CG-4, S-DT-1,
  S-TEAM-4, S-TEAM-5, S-TEAM-11, S-MEET-10, S-LG-3, S-LG-4 amended with an "*M16 (23/11/2026)*" line.
- [x] One "Accepted gap: planned in M16-Tnn" line per new id: S-GL-13→T08b, S-GL-14→T12b, S-CH-13→T02, S-CH-14→T03,
  S-CH-15→T04, S-CH-16→T05, S-CH-17→T11b, S-TM-5→T16b, S-TEAM-15→T06b, S-TEAM-16→T07. The S-SE-10 gap line now points
  at M16-T01a/T01b.
- [x] **Failing tests:** none (docs). With the new ids and no gap lines, `node scripts/traceability.mjs --check` fails
  with "Requirements without a test: S-GL-13 …".
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0. Commit
  `docs(M16): stability and performance plan`.

---

## Phase 1: never lose work silently (P0)

### Task M16-T01a (R): Quit gate

**Where it is today:** `src-tauri/src/main.rs:63-71` (CloseRequested: hide to tray, else `shutdown` at once),
`src-tauri/src/tray.rs:50` (`"quit" => app.exit(0)`), `src-tauri/src/main.rs:283-289` (`RunEvent::Exit` →
`shutdown`). The setting exists: `crates/ac-core/src/settings_blocks/general.rs:21` `confirm_close_running` (used for
Sleep in `ui/src/features/chat/ChatHeader.tsx:42`). Accepted gap S-SE-10 (TRACEABILITY "general.7b").

**Files:** `src-tauri/src/quit.rs` (new: `QuitGate`, `decide_quit`, `request_quit`, tests), `src-tauri/src/main.rs`
(close handler and `mod quit`), `src-tauri/src/tray.rs` (Quit → `request_quit`), `src-tauri/src/commands/app.rs`,
`crates/ac-core/src/lib.rs` (`RunningWork`, `Core::running_work`, tests), `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.quit.test.ts` (new), generated `ui/src/bindings/RunningWork.ts`.

**Depends:** T00. **∥M13/M14:** no (ipc). **Flags:** data loss.

**Interfaces** (ported from `24b7c512`, D1):
```rust
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct RunningWork { pub sessions: u32, pub terminals: u32, pub uncounted: bool }  // lib.rs
impl Core { pub fn running_work(&self) -> RunningWork }  // chat sessions Working|NeedsPermission + live PTYs; a failed read → uncounted
// src-tauri/src/quit.rs
enum QuitAction { Exit, Ask(RunningWork), Ignore }
fn decide_quit(force: bool, confirm_setting: Result<bool, String>, work: RunningWork, shutting_down: bool) -> QuitAction;
pub(crate) struct QuitGate { generation: u64, pending: Option<RunningWork>, exiting: bool }
pub(crate) fn request_quit(app: &AppHandle, force: bool);   // close button (no tray), Alt+F4, tray Quit
#[tauri::command] app_quit(force: bool) -> ();  app_quit_pending() -> Option<RunningWork>;  app_quit_cancel() -> ();
// event "app://quit-requested" with RunningWork, emitted once per ask generation
```
- Windows ending the session (shutdown, sign-out) is never held: `RunEvent::ExitRequested` without a user request exits.

- [x] **Failing tests** (`// S-SE-10`):
  - `crates/ac-core/src/lib.rs`: `running_work_counts_busy_chats`, `running_work_reports_uncounted_sessions` (ported);
  - `src-tauri/src/quit.rs`: `quit_confirmation_respects_setting_and_running_work`, `quit_force_always_exits`,
    `quit_two_force_requests_exit_exactly_once`, `quit_second_request_exits`, `quit_cancel_then_request_asks_again`,
    `quit_cancel_drops_stale_publish_even_after_new_ask`, `quit_settings_error_asks_when_work_may_be_running`,
    `quit_uncounted_work_asks_unless_setting_off`, `quit_shutdown_suppresses_requests_and_publication`,
    `quit_request_finishing_work_read_after_exit_does_nothing`, `quit_ask_decided_before_exit_is_not_published_after_exit`
    (ported), `close_hides_to_tray_without_asking` (new);
  - `ui/src/ipc/fake.quit.test.ts`: `fake_quit_pending_cancel_and_force`.
- [x] **Verify:** `cargo test -p ac-core --all-features running_work`; `cargo test -p agent-console quit`;
  `npm --prefix ui test -- src/ipc/fake.quit.test.ts`; `npm run check`.

**Review:** code; data loss: every path that ends the app (close, Alt+F4, tray Quit, a second launch's quit, Windows
shutdown) either asks or is a deliberate exit, and `shutdown` still runs exactly once.

### Task M16-T01b (U): Quit confirmation dialog

**Files:** `ui/src/app/QuitConfirm.tsx` (new, ported from `ui/quit-confirm` with the e12d78f7 fixes),
`ui/src/app/QuitConfirm.test.tsx` (new), `ui/src/app/App.tsx` (mount), `ui/src/i18n/settings/st01.{vi,en}.ts` (new),
`docs/product/TRACEABILITY.md` (S-SE-10 gap line removed).

**Depends:** T01a. **∥M13/M14:** no (ipc).

**Behaviour:** S-SE-10 (M16 line). On `app://quit-requested` (and at mount, from `appQuitPending`, so a request sent
before the UI listened is not lost) an in-app modal: title "Thoát Agent Console?" / "Quit Agent Console?"; body
"2 phiên agent và 1 terminal vẫn đang chạy. Thoát sẽ dừng chúng." (zero counts dropped; `uncounted` → "Một số việc vẫn
đang chạy. Thoát sẽ dừng chúng."); buttons **Ở lại** (default focus, Enter, Esc) and **Thoát** (destructive style) →
`appQuit(true)`; Ở lại → `appQuitCancel()`. A failed `appQuit` keeps the dialog with the translated error (S-GL-13) and
the focus. A hint under the body: "Tắt hỏi trong Cài đặt › Chung". The window is brought to front first (tray Quit).
**Benchmark:** VS Code asks only for dirty editors/running tasks and names them; Conductor quits silently. M16 names the
counts and defaults to staying.

- [x] **Failing tests** (`QuitConfirm.test.tsx`, `// S-SE-10`): `asks_with_counts_and_defaults_to_stay`,
  `zero_counts_are_dropped`, `uncounted_uses_generic_sentence`, `quit_calls_app_quit_force`,
  `stay_cancels_and_closes`, `failed_quit_keeps_dialog_and_focus`, `pending_request_at_mount_is_shown`.
- [x] **Verify:** `npm --prefix ui test -- src/app/QuitConfirm.test.tsx`; `npm run check`.

**Review:** code; wording (vi + en, counts per S-GL-1 plural rule); UX (focus trap, Esc = stay, screen reader reads the
title and body, reduced motion).

### Task M16-T02 (RU): Claude edits produce `FileChanged`

**Where it is today:** `crates/ac-core/src/agents/claude.rs:286-297` maps a `user` message's `tool_result` blocks to
`ToolFinished` only; Codex emits `FileChanged` (`agents/codex.rs:205-219`). Consumers that never see Claude edits:
`ui/src/state/changes.ts:93` (refresh only on `file_changed`), `ui/src/features/chat/group.ts:204-242` (turn diff),
`crates/ac-core/src/ledger/draft.rs:37` (ledger prompt).

**Files:** `crates/ac-core/src/agents/claude.rs`, `fixtures/protocol/claude-edit.jsonl` (new, synthetic, marked in
`fixtures/protocol/README.md` or the file's first comment line as the other synthetic fixtures are),
`crates/ac-core/src/agents/fixtures.rs` (replay list), `crates/ac-core/tests/live_agents.rs`
(`live_claude_edit_reports_file_changed`, `#[ignore]`), `ui/src/state/changes.ts`, `ui/src/state/changes.test.ts`.

**Depends:** T00. **∥M13/M14:** yes. **M15:** T03 edits `claude.rs`.

**Interfaces:**
```rust
// claude.rs, ClaudeParseState gains: pending_tools: HashMap<String, String>   // tool_use id → tool name, from ToolStarted
fn file_changes(tool: &str, tool_use_id: &str, result: &serde_json::Value) -> Vec<AgentEvent>; // pure
// Edit|Write|MultiEdit|NotebookEdit, tool_result not is_error, top-level `tool_use_result` object with filePath
//   (NotebookEdit: notebook_path) → FileChanged { id: "<tool_use_id>:0", path, kind: "add" if type=="create" else "modify",
//   diff: structuredPatch rendered as unified hunks ("@@ -a,b +c,d @@" + lines), None when empty }
```
- UI: `watchChanges` also reloads one second after `turn_completed` of the session (catches Bash edits).

- [x] **Failing tests** (`// S-CH-13`; `// S-CG-4` for the UI one):
  - `claude::tests::claude_edit_write_multiedit_notebook_report_file_changed` (one fixture line each);
  - `claude::tests::claude_failed_or_denied_edit_reports_nothing` (`is_error`, string `tool_use_result` like
    "User rejected tool use" in `claude-deny.jsonl`);
  - `claude::tests::claude_write_outside_cwd_still_reported`;
  - `claude::tests::structured_patch_renders_unified_diff`;
  - `ledger::draft::tests::claude_edits_reach_the_draft_prompt` (replay → `build_draft_prompt` contains `[file modify]`);
  - `changes.test.ts`: `refreshes_one_second_after_turn_completed`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- claude:: ledger::draft`;
  `npm --prefix ui test -- src/state/changes.test.ts`; `npm run check`.

**Review:** code; that the turn-diff block (group.ts) now shows Claude's line counts in the fake UI (`npm --prefix ui run
dev`, a seeded Claude session with an Edit); wording unchanged.

### Task M16-T03 (RU): After a restart, say the turn was cut and close dead requests

**Where it is today:** `crates/ac-core/src/sessions/hooks/lifecycle.rs:121-126` moves a chat session from
Working/NeedsPermission/Starting to Sleeping with no transcript line; only team workers get `notice.team_app_closed`
(`lifecycle.rs:143-170`). An open `permission_requested`/`question_asked` stays unanswered in the transcript, so
`pendingRequestId` (`ui/src/features/chat/group.ts:270-276`) and `ChatView.tsx:36` keep the card live and A/D active
against a dead process.

**Files:** `crates/ac-core/src/sessions/hooks/lifecycle.rs`, `crates/ac-core/src/agents/event.rs` (`app_closed` field),
`crates/ac-core/tests/recovery.rs`, `ui/src/features/chat/group.ts`, `ui/src/features/chat/PermissionCard.tsx`,
`ui/src/features/chat/QuestionCard.tsx`, `ui/src/features/chat/group.restart.test.ts` (new),
`ui/src/i18n/settings/st03.{vi,en}.ts` (new), generated bindings.

**Depends:** T00. **∥M13/M14:** no (bindings). **M15:** T02 edits `event.rs`. **Flags:** data loss.

**Interfaces:**
```rust
PermissionResolved { request_id, decision, auto, #[serde(default)] app_closed: bool }   // old rows: false
QuestionResolved   { request_id, answers, auto, #[serde(default)] app_closed: bool }
// lifecycle: for each non-worker chat session found Working or NeedsPermission at start, in the same transaction:
//   every unresolved PermissionRequested → PermissionResolved { decision: Deny, auto: true, app_closed: true }
//   every unresolved QuestionAsked      → QuestionResolved  { answers: None, auto: true, app_closed: true }
//   then Notice { text: "notice.turn_interrupted_app_closed" }
// workers keep notice.team_app_closed (S-UB-5) and also get their requests closed
```
- Strings: notice "Lượt bị ngắt vì app đã đóng. Gửi tin nhắn để agent làm tiếp." / "Turn interrupted: the app closed.
  Send a message to continue."; closed card "Đã đóng vì app đã tắt" / "Closed: the app closed".
- **Benchmark:** Claude desktop marks an interrupted reply "Response interrupted"; Cursor shows "Stopped". M16 also says
  why and what to do, and closes the stale request instead of leaving a live-looking button.

- [x] **Failing tests** (`// S-CH-14`):
  - `recovery.rs`: `restart_closes_open_permission_and_question`, `restart_appends_interrupted_notice_once`
    (a second start adds nothing), `notice_precedes_auto_resume` (with `auto_resume_on_restart`), `sleeping_session_gets_no_notice`;
  - `event.rs`: `resolved_without_app_closed_reads_false`;
  - `group.restart.test.ts`: `closed_by_restart_card_cannot_be_answered` (no pending id, card text), `notice_key_translates`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test recovery`; `cargo test -p ac-core --all-features event::`;
  `npm --prefix ui test -- src/features/chat`; `npm run check`.

**Review:** code; data loss: nothing is re-sent, a resolved request is never resolved twice, the transaction writes all
rows or none; wording + UX (the closed card reads as finished, not as an error; screen reader hears the state).

### Task M16-T04 (RU): Unknown transcript rows never block a session

**Where it is today:** `crates/ac-core/src/db/sessions.rs:234` and `:278` (`serde_json::from_str(&json).map_err(invalid)?`)
and `crates/ac-core/src/sessions/mod.rs:879`: one row that does not parse fails `session_open` and the page read, so the
session cannot be opened. M15 adds `AgentEvent` variants an older build cannot read.

**Files:** `crates/ac-core/src/agents/event.rs`, `crates/ac-core/src/db/sessions.rs`, `crates/ac-core/src/sessions/mod.rs`,
every other `from_str` over `event_json` the dev finds (`grep -rn "event_json" crates/ac-core/src`),
`crates/ac-core/tests/transcript_unknown.rs` (new), `ui/src/features/chat/group.ts`, `ui/src/features/chat/Transcript.tsx`,
`ui/src/features/chat/UnknownRow.tsx` (new), `ui/src/features/chat/UnknownRow.test.tsx` (new),
`ui/src/i18n/settings/st04.{vi,en}.ts` (new), generated bindings.

**Depends:** T03 (same enum). **∥M13/M14:** no (bindings). **M15:** T02. **Flags:** data loss.

**Interfaces:**
```rust
AgentEvent::Unknown { raw: String }            // read side only; serialised as {"type":"unknown","raw":…}
impl AgentEvent { pub fn decode(json: &str) -> AgentEvent }   // parse error → Unknown { raw: json (cut at 2 KiB on a char boundary) }
// SessionService::append_event refuses Unknown with CoreError::Invalid (never written)
```
- UI: a muted centred line "Không hiển thị được một mục (do phiên bản app khác ghi)" / "One item can't be shown (written
  by another app version)" with a "Chi tiết" disclosure showing `raw` in monospace with Copy. Grouping, turn diffs,
  pending detection and the ledger skip it.

- [x] **Failing tests** (`// S-CH-15`):
  - `transcript_unknown.rs`: `unknown_row_never_blocks_open`, `transcript_page_tolerates_unknown_row`,
    `unknown_is_never_written`, `damaged_row_is_kept_unchanged`;
  - `event.rs`: `decode_known_and_unknown`;
  - `UnknownRow.test.tsx`: `shows_muted_line_with_details_and_copy`, `grouping_skips_unknown`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test transcript_unknown`;
  `npm --prefix ui test -- src/features/chat`; `npm run check`.

**Review:** code; data loss (the row in the DB is byte-identical after open); wording + UX (not alarming, keyboard
reachable disclosure).

### Task M16-T05 (U): Drafts survive; notes save on pause

**Where it is today:** `ui/src/state/unsent.ts:18-22` (drafts in memory only); `ui/src/features/details/DetailsPane.tsx:217-220`
(note saved on blur only, so closing the pane by a shortcut can lose it).

**Files:** `ui/src/state/unsent.ts`, `ui/src/state/unsent.test.ts` (new), `ui/src/features/details/DetailsPane.tsx`,
`ui/src/features/details/DetailsPane.note.test.tsx` (new), `ui/src/i18n/settings/st05.{vi,en}.ts` (new; the "Đã lưu"
status text).

**Depends:** T00. **∥M13/M14:** no (`DetailsPane.tsx` with M14-T17).

**Interfaces:**
```ts
// unsent.ts: create(persist(…, { name: "ac.unsent.v1", version: 1, partialize: s => ({ bySession: textOnly(s.bySession) }) }))
// text only (D7), capped at 200 000 chars per session (never splitting a surrogate pair); a session-removed event drops it;
// a corrupt or foreign value → empty
export const NOTE_SAVE_MS = 800;   // DetailsPane: save 800 ms after the last keystroke, on blur, and on unmount (flush)
```
- A small polite status "Đã lưu" / "Saved" after a note save; a failed save shows the S-GL-13 error under the field and
  keeps the text.
- **Benchmark:** Linear and Slack keep per-conversation drafts across restarts; VS Code hot-exit keeps unsaved text.

- [x] **Failing tests** (`// S-CH-16`; `// S-DT-1`): `draft_survives_reload` (rehydrate from storage),
  `attachments_are_not_persisted`, `corrupt_draft_storage_is_ignored`, `removed_session_drops_draft`, `draft_cap_never_splits_char`;
  `note_saved_after_pause`, `note_saved_when_pane_closes`, `note_save_failure_keeps_text`.
- [x] **Verify:** `npm --prefix ui test -- src/state/unsent.test.ts src/features/details/DetailsPane.note.test.tsx`;
  `npm run check`.

**Review:** code; data loss (no path where typed text is dropped: send failure restores it as today, `Composer.tsx:181`);
privacy (drafts stay in the page storage, never logged); wording + UX.

---

## Phase 2: numbers and guards (P0)

### Task M16-T06a (R): Claude tokens include cache

**Where it is today:** `crates/ac-core/src/agents/claude.rs:356-361` reads only `usage.input_tokens`; Codex's input
already includes cached tokens (`agents/codex.rs:246-248`). The team budget sums `input_tokens + output_tokens`
(`team/mod.rs:2730-2739`); M12 copies it (S-MEET-10).

**Files:** `crates/ac-core/src/agents/claude.rs`.

**Depends:** T00. **∥M13/M14:** yes. **M15:** T03 edits `claude.rs`. **Flags:** money.

**Interfaces:** `input_tokens = sum of usage.input_tokens, usage.cache_creation_input_tokens,
usage.cache_read_input_tokens` (absent parts count 0; all absent → `None`), D3.

- [x] **Failing tests** (`// S-TEAM-11`): `claude::tests::claude_turn_counts_cache_tokens`,
  `claude::tests::claude_usage_absent_is_none`, `team::tests::old_rows_keep_their_count` (a stored pre-M16 row sums as before).
- [x] **Verify:** `cargo test -p ac-core --all-features -- claude:: old_rows_keep_their_count`; `npm run check`.

**Review:** code; money: the composer cost/context chips (S-CX-1) do not read `input_tokens`, so only budgets and
limits change (the dev confirms with a grep).

### Task M16-T06b (R): Per-team budget

**Where it is today:** one global `team.token_budget` (`settings_blocks/team.rs:13`), read at `team/mod.rs:932`.

**Files:** `crates/ac-core/src/team/mod.rs`, `src-tauri/src/commands/team.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.team-budget.test.ts` (new), generated bindings.

**Depends:** T06a. **∥M13/M14:** no (ipc; `team/mod.rs` with M13-T17). **Flags:** money.

**Interfaces:**
```rust
pub fn budget_for(&self, lead_id: &str) -> Result<u64>;           // settings row team.budget:<lead_id> (u64 JSON), else settings.team.token_budget
team_budget_set(lead_id: String, budget: Option<u64>) -> TeamView; // None = follow Settings › Team; Some(0) = no budget
// TeamView gains budget_custom: bool. Raising above usage lifts the pause; lowering to ≤ usage pauses at once (S-TEAM-11).
// The row is deleted with the lead (the existing lead clean-up, team/mod.rs:374-382).
```

- [x] **Failing tests** (`// S-TEAM-15`): `budget_follows_setting_until_set`, `budget_per_team_pauses_only_that_team`,
  `raising_budget_lifts_pause`, `budget_row_removed_with_lead`; `fake.team-budget.test.ts`: `fake_team_budget_set`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- team::tests::budget`; `npm --prefix ui test --
  src/ipc/fake.team-budget.test.ts`; `npm run check`.

**Review:** code; money: a pause can only be lifted by the user's change.

### Task M16-T06c (U): Budget editor on the team header

**Files:** `ui/src/features/team/TeamHeader.tsx` (the usage line at :25), `ui/src/features/team/TeamHeader.budget.test.tsx`
(new), `ui/src/i18n/settings/st06.{vi,en}.ts` (new).

**Depends:** T06b. **∥M13/M14:** no (ipc).

**Behaviour:** "Ngân sách: 1,2 triệu / 2 triệu token (60 %)" with **Sửa** → inline number field (token count, S-GL-1
formatting), "Theo cài đặt chung (2 triệu)" option, Lưu / Huỷ, Enter saves, Esc cancels (IME-safe). 0 = "Không giới
hạn". While paused, the header says how to resume ("Tăng ngân sách để chạy tiếp").
**Benchmark:** Cursor shows spend limits per team in settings only; M16 puts it where the pause happens.

- [x] **Failing tests** (`// S-TEAM-15`): `edit_budget_inline_and_save`, `follow_default_option`, `zero_reads_unlimited`,
  `paused_header_explains_resume`, `esc_cancels_during_ime_does_not`.
- [x] **Verify:** `npm --prefix ui test -- src/features/team/TeamHeader.budget.test.tsx`; `npm run check`.

**Review:** code; wording + UX.

### Task M16-T07 (R): Risky list covers what destroys work

**Where it is today:** `crates/ac-core/src/sessions/peek.rs:14-57`: only `git push` is parsed; the regex at :16 has no
`git reset --hard`, `git clean`, `git branch -D`, `git checkout -- .`, `git restore .`, `Invoke-Expression`/`iex`.

**Files:** `crates/ac-core/src/sessions/peek.rs`.

**Depends:** T00. **∥M13/M14:** yes. **Flags:** security review.

**Interfaces:**
```rust
fn git_risky(args: &[&str]) -> bool;   // pure; replaces the push-only loop, same -C/-c/--git-dir/--work-tree skipping
// push · reset --hard · clean with -f/--force (incl. combined -fdx, -ffdx) · branch -D / --delete --force / -df ·
// checkout -- <anything> / checkout . · restore without --staged (or with --worktree) · (D4)
// regex adds: \b(Invoke-Expression|iex)\b, (powershell|pwsh)(\.exe)?\b.*\s-(e|ec|enc|encodedcommand)\b
```

- [x] **Failing tests** (`// S-TEAM-16`): `peek::tests::risk_table` (one row per command above, risky and not risky:
  `git reset --soft`, `git restore --staged x`, `git branch -d`, `git clean -n`, `git checkout main` are not;
  `git -C ..\x reset --hard`, `cmd /c "git clean -fdx"`, `pwsh -enc AAA`, `iex (irm x)` are), `remove_item_stays_risky`.
- [x] **Verify:** `cargo test -p ac-core --all-features peek::`; `npm run check`.

**Review:** code; security: no false negative for the listed forms through quoting, `;`/`&&`/`|` chains, `git.exe`
paths or `-c` options; D4 justified in the PR text.

### Task M16-T08a (R): Stable error codes

**Where it is today:** `crates/ac-core/src/error.rs:3-22` (`to_string()` is what the UI shows);
`src-tauri/src/commands/mod.rs:23-28` (`blocking` maps to `e.to_string()`); user-facing English built in the core at,
among others: `projects.rs:200, 298, 311, 342, 448, 517, 535` ("A project named … already exists", "Folder already
exists"), `files.rs:28` and `git/diff.rs:16, 167, 171` ("Path must stay inside the worktree"), `accounts.rs:91, 148, 323`,
`sessions/hooks/worktree.rs:24, 27, 86, 201`, `sessions/mod.rs:373, 909, 959`, `pty.rs:287, 290, 377, 488, 510, 605`,
`ledger/draft.rs:103, 115, 124, 127`, `ledger/service.rs:149, 269, 272`, `ledger/ticket.rs:23, 27`, `open.rs:65`,
`commit_message.rs:104, 133, 178, 180`, `hosts/mod.rs:520`, `hosts/sshkey.rs:79, 298`, `hosts/conversation.rs:210, 295,
301, 314`, `sessions/terminal.rs:366, 2583`, `agents/mod.rs:60, 71`.

**Files:** `crates/ac-core/src/error.rs`, the sites above (message text kept as the detail), `src-tauri/src/commands/mod.rs`,
every `map_err(|e| e.to_string())` on a `CoreError` in `src-tauri/src/commands/*.rs`, generated
`ui/src/bindings/ErrorCode.ts`.

**Depends:** T00. **∥M13/M14:** no (`hosts/*`, `ops/*`, commands). **Flags:** security review (detail may hold a path:
shown, never newly logged).

**Interfaces** (ARCHITECTURE §20.1):
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)] #[serde(rename_all = "snake_case")] #[ts(export)]
pub enum ErrorCode {
  // generic, one per CoreError kind
  Io, Database, Git, NotFound, Conflict, Invalid, Process, Timeout, Internal,
  // specific (the inventory above; the dev adds one per distinct user-facing message, merging duplicates)
  ProjectNameTaken, FolderExists, PathOutsideWorktree, BranchExists, BranchCheckedOut, WorktreeDirty, GitMissing,
  CliMissing, NotSignedIn, AccountExists, SessionBusy, TerminalLimit, LedgerNotConfigured, TicketMissing,
  HostUnreachable, HostBusy, … }
pub enum CoreError { …, #[error("{detail}")] Coded { code: ErrorCode, detail: String } }
impl CoreError { pub fn code(&self) -> ErrorCode; pub fn coded(code: ErrorCode, detail: impl Into<String>) -> Self }
pub fn ipc_error(e: &CoreError) -> String;   // "[<code>] <detail>"  (D5)
```

- [x] **Failing tests** (`// S-GL-13`): `error::tests::every_core_error_has_a_code` (each variant → its generic code),
  `error::tests::ipc_error_format`, `projects::tests::duplicate_name_is_project_name_taken`,
  `files::tests::outside_path_is_path_outside_worktree`; src-tauri `commands::tests::core_errors_go_through_ipc_error`
  (scans `commands/*.rs` sources: no `e.to_string()` on a `CoreError`).
- [x] **Verify:** `cargo test -p ac-core --all-features error::`; `cargo test -p agent-console commands::tests`;
  `npm run check`.

**Review:** code; security (no new logging of details); the inventory is complete for the files listed (reviewer greps
for capitalised literals in `CoreError::…(` again).

> NOTE (M16-FU-stderr, CEO ruling 24/11, done): the source control recipe agent, the ledger draft agent and the
> worktree setup script now report fixed text + exit code (`recipe_agent_failed`, `draft_agent_failed`, invalid JSON
> codes); raw stderr, an `is_error` result and serde parse errors go only to the local log target
> `ac_core::private_process_output` (last 2 KB, dropped from the stderr fallback), never to a transcript, note or IPC.
> Follow-ups found by the security review, not done here: `open.rs:122` (VS Code launcher stderr),
> `git/mod.rs:332` (git and commit-hook stderr in `GitError::Failed`), `team/launch.rs:207` (icacls stderr).

### Task M16-T08b (U): Translated error titles everywhere

**Where it is today:** `ui/src/ipc/errorText.ts:2-7` returns the raw message; 61 UI files show it.

**Files:** `ui/src/ipc/errorText.ts` (`describeError`, `errorText` returns the translated title), `ui/src/ipc/errorText.test.ts`,
`ui/src/ui/ErrorState.tsx` (`error` prop taking the described error; Copy = title + code + detail),
`ui/src/i18n/settings/st08.{vi,en}.ts` (new: `error.code.<code>` for every `ErrorCode`), the views whose error line
shows only a title today (the dev lists them in the commit; at least `AddProjectDialog`, `CreateWorktreeDialog`,
`ChangesView`, `FilePage`, `HostPanel`, settings panes).

**Depends:** T08a. **∥M13/M14:** no (ipc).

**Interfaces:**
```ts
export type DescribedError = { code: ErrorCode | null; title: string; detail: string };
export function describeError(e: unknown): DescribedError;   // "[code] detail" → t(`error.code.${code}`); DbError → its kind title; else generic
const TITLES: Record<ErrorCode, Key>;                         // exhaustive: typecheck fails on a missing code
```
- Example titles: `project_name_taken` "Đã có dự án tên này" / "A project with this name already exists";
  `path_outside_worktree` "Đường dẫn nằm ngoài worktree" / "That path is outside the worktree"; generic `io` "Không đọc
  hoặc ghi được tệp" / "Couldn't read or write a file"; `internal` "Đã xảy ra lỗi" / "Something went wrong".
- **Benchmark:** VS Code and Linear show a short translated sentence and keep the technical part behind "Copy"/"Show
  details". Same here, and the detail is always selectable.

- [x] **Failing tests** (`// S-GL-13`): `describe_error_table` (coded, uncoded CoreError text, DbError, plain Error,
  string), `uncoded_error_gets_kind_title`, `error_codes_have_vi_and_en`, `copy_details_includes_code_and_detail`;
  `AddProjectDialog.test.tsx`: `duplicate_name_shows_translated_title_and_detail`.
- [x] **Verify:** `npm --prefix ui test -- src/ipc/errorText.test.ts src/ui src/features/projects`; `npm run check`.

**Review:** code; wording (every code's title reads naturally in vi and en, consistent terms); UX (title + detail +
Copy in every error spot, no raw English title in the vi UI: the reviewer switches to vi in the fake UI and triggers
the FakeApi failures).

### Task M16-T09 (R): Tests stop leaking temp folders

**Where it is today:** ~43 000 folders in `%TEMP%` since 16/11 (user count). Patterns in the code:
`crates/ac-core/src/testing.rs:54-56` (`temp_dir()` returns a bare `TempDir`, whose drop ignores a failed delete, so a
`Core` or a thread still holding `app.db` leaks the folder silently on Windows); `std::mem::forget` of a `TestRepo`
(which owns a `TempDir`, `testing.rs:7-10`) at `tests/project_add.rs:42, 175`, `tests/project_scan.rs:24, 67`,
`tests/project_update_remove.rs:316` (leaks the parent folder of the moved repo); large `set_len` files in
`background/tests.rs:227, 246, 257, 423` (20–40 MiB each), `tests/chat_send.rs:406`, `tests/meeting_evidence.rs:14`.
M14-T06 already fixed `ops/wsl.rs` (no `set_len`; `CheckedTemp` at `ops/wsl.rs:892-905` is the pattern to reuse).

**Files:** `crates/ac-core/src/testing.rs` (`TestDir`), the test files above, `scripts/cargo-test-tmp.mjs` (new),
`scripts/cargo-test-tmp.test.mjs` (new), `package.json` (`check` runs the script instead of `cargo test --workspace
--all-features`), `AGENTS.md` (one rule line under Rules: "Tests drop the Core before its temp folder; never
`mem::forget` a value that owns a TempDir" — reason in the commit message).

**Depends:** T00. **∥M13/M14:** yes (see the note under the table). **Flags:** data loss (the script deletes only
its own root).

**Interfaces:**
```rust
pub struct TestDir(Option<TempDir>);            // testing.rs; Deref-like .path(); Drop: close(), and unless
pub fn temp_dir() -> TestDir;                   // std::thread::panicking(), panic "temp folder still in use: <path>"
impl TestRepo { pub fn into_parts(self) -> (TestDir, PathBuf) }   // replaces mem::forget after a move
```
```js
// scripts/cargo-test-tmp.mjs: runs `cargo test --workspace --all-features` with TMP and TEMP set to
// target/test-tmp/<run id>; afterwards lists what is left there (name, size, has app.db / .git), exits 1 if anything is,
// and deletes the run folder only when it is empty or the run passed. Never touches any other folder.
export function leftovers(root) { … }   // pure over a directory listing, tested with a fake listing
```
- Manual clean-up for the user (not run by any test, D9), in the task notes:
  `Get-ChildItem $env:TEMP -Directory -Filter '.tmp*' | Where-Object { (Test-Path (Join-Path $_.FullName 'app.db')) -or (Test-Path (Join-Path $_.FullName 'repo\.git')) } | Remove-Item -Recurse -Force`
  (the user reviews the list first by dropping the last pipe).

- [x] **Failing tests:** `testing::tests::checked_temp_dir_panics_when_not_removed` (a file held open on Windows),
  `scripts/cargo-test-tmp.test.mjs`: `leftover_entries_fail_the_run`, `empty_root_passes`, `only_own_root_is_deleted`.
  Then run the script once: every leftover it lists is a red to fix in this task (or a `> NOTE:` for an owned file).
- [x] **Verify:** `node --test scripts/cargo-test-tmp.test.mjs`; `cargo test -p ac-core --all-features testing::`;
  `npm run check` (which now runs the leak check).

**Review:** code; data loss: the script's delete is confined to `target/test-tmp/<run id>` (reviewer reads every
`rm`/`rmSync`); no test sleeps to "wait for Windows" without a bound.
> NOTE (lead, 24/11): the lead's clean run listed 74 leftover folders. Each one was fixed in test teardown: drop order,
> waiting for the processes and threads a test starts, TestDir everywhere. `TestDir` waits at most 2 s for a late release
> before it panics. One production cause is known: `pty.rs` marks a PTY dead before `on_exit` runs, so a caller that
> waits on `is_alive` can still find app.db open. It is not changed here. The final run had 0 leftovers.
> NOTE (CEO, 24/11 13:40): run folders go under `%TEMP%gent-console-tests	est-tmpun-*`, not under `target/test-tmp`. A
> `target/` inside the repo put every test temp folder inside a checkout. "Not a checkout" tests (S-SE-8 files, the
> S-TEAM-6 Codex-config walk) then saw the repo above them: gates 8017 and 3731 were red.

### Task M16-T10 (U): Startup failures stay local

**Where it is today:** `ui/src/app/App.tsx:139-155`: any failure of `settingsGet`, `appInfo`, `projects`, `hosts` or
`sessions` loading sets the whole app to `failed`; `StartupFailure` (`App.tsx:218-232`) shows the raw message, no Try
again, no Copy details (S-GL-12). The core failing to open is `StartupError` (`src-tauri/src/state.rs:14-24`).

**Files:** `ui/src/app/App.tsx`, `ui/src/app/App.startup.test.tsx` (new), `ui/src/features/sidebar/Sidebar.tsx` and
`ui/src/features/sidebar/HostsSection.tsx` (their sections show `ErrorState` with Thử lại when their store failed),
`ui/src/state/{projects,hosts,sessions}.ts` (an `error` field set by `load`), `src-tauri/src/commands/app.rs`
(`app_restart`), `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/i18n/settings/st10.{vi,en}.ts` (new).

**Depends:** T08b. **∥M13/M14:** no (ipc).

**Behaviour:** S-GL-12 (M16 line). `settingsGet` failing (the core did not open) is the only whole-window failure: title
"Không mở được dữ liệu của ứng dụng", the described error (S-GL-13) with its detail, **Sao chép chi tiết**, **Khởi động
lại app** (`app_restart` → `AppHandle::restart`), **Đóng**. `appInfo` failing hides the version line only. A failed list
shows in its own section (projects/sessions in Workspaces, hosts in Máy chủ) with Thử lại; the rest works.
**Benchmark:** VS Code shows a failed extension view in place with Retry; Linear keeps the shell up when one list fails.

- [x] **Failing tests** (`// S-GL-12`): `sessions_failure_keeps_shell_and_offers_retry`, `hosts_failure_is_local`,
  `app_info_failure_is_silent`, `settings_failure_offers_restart_and_copy`, `retry_reloads_only_that_store`;
  `fake.test.ts`: `fake_app_restart`.
- [x] **Verify:** `npm --prefix ui test -- src/app/App.startup.test.tsx src/features/sidebar`; `npm run check`.

**Review:** code; wording + UX (loading skeleton vs error vs empty for each section; focus lands on Thử lại after a
failure is announced).

> NOTE (M16-T10, CEO ruling 24/11): `app_info` returns `data_dir` only after `core.health(false)` succeeds
> (`src-tauri/src/commands/app.rs`). When app info stays unreadable, About keeps **Mở thư mục dữ liệu** disabled with the
> reason "Chưa đọc được thư mục dữ liệu. Khởi động lại app để thử lại.". Follow-up: return `data_dir` independently of
> the health check so the folder opens even then. On an `updated_at` tie between a session event and a reload snapshot,
> the snapshot wins (removals always apply).

---

## Phase 3: long use stays fast (P1)

### Task M16-T11a (R): Open a session by its newest page

**Where it is today:** `crates/ac-core/src/sessions/mod.rs:1269-1280` (`open` reads the whole transcript through
`db/sessions.rs:218`); `session_transcript_page` exists (`src-tauri/src/commands/sessions.rs:82`) but the UI has no
`Api` method for it.

**Files:** `crates/ac-core/src/sessions/mod.rs`, `crates/ac-core/src/db/sessions.rs`, `src-tauri/src/commands/sessions.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.transcript.test.ts` (new), `ui/src/state/transcript.ts` and
`ui/src/features/team/MeetingView.tsx` (adapt to the page type only), `crates/ac-core/tests/transcript_page.rs` (new),
generated bindings.

**Depends:** T04. **∥M13/M14:** no (ipc).

**Interfaces:**
```rust
pub fn open(&self, id: &str, limit: u32) -> Result<TranscriptPage>;   // newest `limit` rows (0 → 200), extended back to the
// oldest unresolved PermissionRequested / QuestionAsked of the session; marks read and focuses as before
session_open(id: String, limit: Option<u32>) -> TranscriptPage;
```
```ts
sessionOpen(id: string, limit?: number): Promise<TranscriptPage>;
sessionTranscriptPage(id: string, beforeSeq: number | null, limit?: number): Promise<TranscriptPage>;
```

- [x] **Failing tests** (`// S-CH-17`): `open_reads_one_page` (20 000 rows → 200 + has_more),
  `open_page_includes_older_pending_request`, `open_still_marks_read`; `fake.transcript.test.ts`: `fake_open_pages_and_earlier_page`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test transcript_page`;
  `npm --prefix ui test -- src/ipc/fake.transcript.test.ts`; `npm run check`.

**Review:** code; the team token count (`team/mod.rs:2722`) still reads every page.

### Task M16-T11b (U): Paged transcript, eviction, frame batching, incremental grouping

**Where it is today:** `ui/src/state/transcript.ts:59-67` (whole transcript per open, kept forever in `bySession`);
`ui/src/state/wire.ts:29` (a store update per `assistant-delta`, each re-rendering the markdown of the draft);
`ui/src/features/chat/Transcript.tsx:147` (`groupTranscript` over every item on every append; `PAGE = 200` at :22 only
limits rendering).

**Files:** `ui/src/state/transcript.ts`, `ui/src/state/wire.ts`, `ui/src/features/chat/Transcript.tsx`,
`ui/src/features/chat/group.ts`, `ui/src/state/transcript.paging.test.ts` (new),
`ui/src/features/chat/group.incremental.test.ts` (new), `ui/src/features/chat/Transcript.perf.test.tsx` (new).

**Depends:** T11a. **∥M13/M14:** yes.

**Interfaces:**
```ts
// transcript.ts
hasMore: Record<string, boolean>;
fetchEarlier(api: Api, id: string): Promise<void>;     // "Hiện N tin cũ hơn" reads from the core when local rows run out
retain(id: string): () => void;                         // views hold sessions; the open one + last KEEP_TRANSCRIPTS = 3 kept, others dropped
// wire.ts: deltas buffered per session and flushed once per requestAnimationFrame
// group.ts
export function groupIncremental(prev: GroupCache | null, items: TranscriptItem[], turnDiffs: boolean, lastSeen: number | null): GroupCache;
// GroupCache = { blocks, cut }: blocks of items[0..cut) are reused; cut = the last user_message with no open
// permission, question or task before it; only items[cut..] are grouped again
```

- [x] **Failing tests** (`// S-CH-17`; `// S-GL-14`): `open_loads_one_page_then_earlier_from_core`,
  `evicted_session_is_read_again_on_open`, `appended_item_for_evicted_session_is_ignored`,
  `incremental_grouping_equals_full_for_every_split` (every fixture-like seed transcript, every split point),
  `delta_burst_renders_once_per_frame` (100 deltas in one frame → one draft render), `append_regroups_tail_only`
  (spy on the grouping of earlier items).
- [x] **Verify:** `npm --prefix ui test -- src/state src/features/chat`; `npm run check`.

> NOTE (done 24/11): the team panel needs task rows older than the newest page (S-TEAM-3), so the core gained a bounded
> read `Sessions::task_transcript` / IPC `session_task_transcript` / `Api.sessionTaskTranscript` (200 most recent tasks;
> per task its start and finish rows of each kind and the last 20 step/progress rows). Older chat pages are read only
> when the user asks; the button reads "Hiện tin cũ hơn" when the count is not known locally. Evidence (huge scenario,
> perf-5k, 5 000 rows, Edge headless, 3 runs each): open 303 → 316 ms (same within noise; only 200 rows rendered before
> too); 100 deltas in one frame: 100 React commits / 239.7 ms → 1 commit / 1.1 ms (Transcript.perf.test.tsx); appends
> regroup only the tail (5 000 loaded blocks reused).

**Review:** code; UX (scroll position kept when an earlier page is prepended; "Mới" boundary still correct; screen
reader order unchanged); performance evidence in the PR: a 5 000-row seeded session opened in the fake UI, with the
React profiler numbers before and after.

### Task M16-T12a (R): `session-changed` only when it matters

**Where it is today:** `crates/ac-core/src/sessions/mod.rs:1401-1406`: every appended row emits `TranscriptAppended`
**and** `SessionChanged`, so every streamed tool row of any agent re-renders the whole sidebar.

**Files:** `crates/ac-core/src/sessions/mod.rs`, `crates/ac-core/tests/session_changed_rate.rs` (new).

**Depends:** T00. **∥M13/M14:** yes. **M15:** T06 edits `sessions/` runtime files (not `mod.rs` append; check at merge).

**Interfaces:** in `append_event_with_state`, emit `SessionChanged` when the session after the append differs from the
one before in any field other than `updated_at`, or when only `updated_at` changed and the last emission for that
session is older than `ACTIVITY_EMIT_EVERY = 30 s` (the Recent sort, `ui/src/state/sessions.ts:67`).

- [x] **Failing tests** (`// S-GL-14`): `append_without_card_change_emits_no_session_changed` (100 tool rows → 1 event),
  `state_change_always_emits`, `unread_change_always_emits`, `activity_only_change_throttled_30s` (injected clock).
- [x] **Verify:** `cargo test -p ac-core --all-features --test session_changed_rate`; `npm run check`.

**Review:** code; every UI listener of `session-changed` checked (list in the PR).

### Task M16-T12b (U): Sidebar renders only what changed

**Where it is today:** `ui/src/features/sidebar/Sidebar.tsx:119-130` (`healthCheck` = 3 version probes on every
`settings-changed`, even zoom or wallpaper); `Sidebar.tsx:282` (`list.filter(...)` per card: quadratic child count);
`ui/src/features/sidebar/SessionCard.tsx:45` (not memoised; inline callbacks per render).

**Files:** `ui/src/features/sidebar/Sidebar.tsx`, `ui/src/features/sidebar/SessionCard.tsx`,
`ui/src/features/sidebar/Sidebar.perf.test.tsx` (new).

**Depends:** T12a. **∥M13/M14:** no (`SessionCard.tsx` with M14-T17).

**Interfaces:** `export const SessionCard = memo(SessionCardImpl)`; stable callbacks (`useCallback` taking the id);
`childCounts: Map<string, number>` and team counts built once per render of the list (`useMemo`); the health effect
re-runs only when `claude_path`, `codex_path` or the git path setting changes (selector + shallow compare).

- [x] **Failing tests** (`// S-GL-14`): `unrelated_card_does_not_rerender` (render counter), `child_count_map_matches_filter`,
  `zoom_change_does_not_probe_versions`, `claude_path_change_probes_once`.
- [x] **Verify:** `npm --prefix ui test -- src/features/sidebar`; `npm run check`.

**Review:** code; UX unchanged (keyboard nav, selection, menus behave the same: existing sidebar tests stay green).

### Task M16-T13 (U): Search index built once

**Where it is today:** `ui/src/features/palette/search.ts:24` and `ui/src/features/settings/SettingsPage.tsx:45` call
`buildSettingsIndex` per keystroke; `ui/src/features/palette/Palette.tsx:54` subscribes to the whole `byId`, so the open
palette re-renders on every session event.

**Files:** `ui/src/features/settings/filter.ts` (`settingsIndexFor` memo), `ui/src/features/palette/search.ts`,
`ui/src/features/palette/Palette.tsx`, `ui/src/features/settings/SettingsPage.tsx`,
`ui/src/features/palette/Palette.perf.test.tsx` (new).

**Depends:** T00. **∥M13/M14:** yes. **M15:** T11 adds a palette action (merge-friendly).

**Interfaces:** `settingsIndexFor(language, panes, registry): SettingsSearchItem[]` cached by language + pane list
identity; the palette reads sessions through a selector returning the searchable rows (title, branch, ticket, project,
needs-you state) with an equality that ignores other fields.

- [x] **Failing tests** (`// S-GL-14`; `// S-PA-2`): `index_built_once_per_language`, `language_switch_rebuilds_index`,
  `palette_ignores_unrelated_session_changes`, `palette_updates_when_title_changes`.
- [x] **Verify:** `npm --prefix ui test -- src/features/palette src/features/settings`; `npm run check`.

**Review:** code; results identical to before (existing palette/settings search tests stay green).

### Task M16-T14a (R): Cheap ledger drafts that keep edits

**Where it is today:** `crates/ac-core/src/ledger/draft.rs:143` (`claude -p --output-format json`: tools on, no turn
cap, default model); `draft.rs:28` (last 200 events only); `ledger/service.rs:257` (every open calls the agent again,
an edited draft is replaced); `service.rs:151` (writes in the project's main folder, D6).

**Files:** `crates/ac-core/src/ledger/draft.rs`, `crates/ac-core/src/ledger/service.rs`,
`crates/ac-core/src/settings_blocks/source_control.rs` (`ledger_model`), `src-tauri/src/commands/ledger.rs`,
`ui/src/ipc/{api,tauri,fake}.ts`, `crates/ac-core/tests/ledger_draft.rs`, `crates/ac-core/tests/live_agents.rs`
(`live_ledger_draft_has_no_tools`, `#[ignore]`), generated bindings.

**Depends:** T02. **∥M13/M14:** no (ipc, bindings). **Flags:** money.

**Interfaces:**
```rust
// draft_command: -p --output-format json --max-turns 1 --tools "" --strict-mcp-config [--model <ledger_model>]  (fixed, not editable)
pub ledger_model: String,   // SourceControlSettings; default "haiku"; empty = the CLI's default
pub fn useful_lines(transcript: &[TranscriptItem]) -> Vec<String>;   // pure: user, agent text, notice, error, file changes,
// failed tool runs with input (≤ 300) and preview; never thinking, deltas, successful tool output, task steps
pub const DRAFT_INPUT_CHARS: usize = 40_000;   // over it: drop the oldest successful-turn agent texts first, keep every failure
ledger_draft(session_id: String, fresh: bool) -> DraftResult;   // !fresh and an unsent draft exists → that row, no CLI call
```

- [x] **Failing tests** (`// S-LG-3`): `draft_command_has_no_tools_one_turn_and_model`, `useful_lines_skip_noise`,
  `rejected_attempt_early_in_long_transcript_kept` (a failure at row 10 of 5 000), `input_capped_at_40000_chars`,
  `reopen_returns_pending_draft_without_call`, `fresh_calls_again`; `fake.test.ts`: `fake_ledger_draft_reuses_pending`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test ledger_draft`; `cargo test -p ac-core --all-features
  source_control`; `npm run check`.

> NOTE (done 25/11): known limit, lead decision (money review findings 1–2 rejected): hooks in the account's own Claude
> settings and a user-chosen wrapper set as `claude_path` are user-owned configuration with the same trust as every
> session launch; the app never asks for tools or more turns. Isolating `CLAUDE_CONFIG_DIR` would break sign-in.
> `DraftSource` gained `saved` (a draft read back from the store). Failures alone over 40 000 chars: names + shortened
> messages first, then the oldest kept with an omitted count; the diff keeps its 60 000-byte cap.

**Review:** code; money (no path calls the CLI with tools on); the prompt holds no secrets beyond what the old one held
(tool input capped at 300 characters as today).

### Task M16-T14b (U): Ledger model setting and honest destination

> NOTE: The UI keeps edited ledger text per session in localStorage (`ac.ledgerEdits.v2`: `{ draftId, text }`, up to
> 200 000 characters per stored copy; v1 is dropped). Reopening restores it only when the opened draft has the same id;
> otherwise the stale edit is dropped (its draft was written or replaced). No core save command is needed.

**Files:** `ui/src/features/settings/panes/source-control/contrib.tsx`,
`ui/src/features/ledger/LedgerReviewDialog.tsx`, `ui/src/features/ledger/LedgerReviewDialog.test.tsx`,
`ui/src/i18n/settings/st14.{vi,en}.ts` (new).

**Depends:** T14a. **∥M13/M14:** no (ipc).

**Behaviour:** S-LG-3/4 (M16 lines). Settings › Source control: "Model soạn sổ ticket" / "Model for ledger drafts"
(text field, default `haiku`, description "Model rẻ là đủ; trống = mặc định của Claude Code"; found by Settings search
in both languages). Review dialog: "Ghi vào docs/LEDGER.md trong thư mục chính của dự án (chưa commit)"; **Soạn lại**
(asks `fresh`, confirms in place when the text was edited: "Bản đang sửa sẽ bị thay"); reopening shows the edited
text. **Benchmark:** Cursor's commit-message generation lets the user pick the model and keeps edits until committed.

- [x] **Failing tests** (`// S-LG-3`; `// S-LG-4`): `reopen_shows_edited_draft`, `redraft_confirms_when_edited`,
  `dialog_names_file_and_uncommitted`, `ledger_model_setting_saves_and_is_searchable`.
- [x] **Verify:** `npm --prefix ui test -- src/features/ledger src/features/settings`; `npm run check`.

**Review:** code; wording + UX.

### Task M16-T15 (R): `team_wait` on events, with a structured report

> NOTE: Recorded live runs in [PROTOCOLS.md:333](../architecture/PROTOCOLS.md#5-codex-tool-timeout) confirm Codex
> honours `tool_timeout_sec`. [PROTOCOLS.md:337](../architecture/PROTOCOLS.md#6-claude-tool-timeout) confirms
> Claude's `MCP_TOOL_TIMEOUT` lifts the 60 s default. D8 sets `WAIT_CAP` to 600 s. A quiet ten-minute worker costs
> the lead 2 calls instead of 13 (one blocking call plus the finish). Claude's `MCP_TOOL_TIMEOUT` is believed to
> also apply to the user's other MCP servers in each lead or worker process and only lengthens their timeout
> ([PROTOCOLS.md:359](../architecture/PROTOCOLS.md#settings-for-t10-t11-t13)).
> `team_wait` waits up to 300 ms for the `Error` after a `TurnCompleted` row, within the call's deadline.

**Where it is today:** `crates/ac-core/src/team/wait.rs:11` (`WAIT_CAP` 50 s), `:13` (`WAIT_EVERY` 500 ms polling),
`:15` (`TEXT_MAX` 20 000); `team/mcp.rs:112-117` (clamp 1–50), `:186` (tool description "for at most 50 seconds…
call team_wait again"); `team/mod.rs:3925` (`wait`).

**Files:** `crates/ac-core/src/team/wait.rs`, `crates/ac-core/src/team/mcp.rs`, `crates/ac-core/src/team/mod.rs`,
`crates/ac-core/src/team/launch.rs` (client timeouts), `crates/ac-core/tests/live_agents.rs`
(`live_team_wait_beyond_60s`, `#[ignore]`).

**Depends:** T02 (`files_changed` for Claude workers). **∥M13/M14:** no (`team/mod.rs` with M13-T17). **Flags:** money.

**Interfaces:**
```rust
pub struct TeamSignal { /* Mutex<u64> + Condvar */ }   // bumped on any worker state change or appended worker row
pub const WAIT_CAP: Duration = Duration::from_secs(600);          // D8; 50 s if the live test does not prove the client timeouts
// launch: Claude worker/lead env MCP_TOOL_TIMEOUT=660000; Codex team server config tool_timeout_sec = 660
#[derive(Serialize)] pub struct WaitReport { worker: String, state: String, turn_ok: Option<bool>,
  summary: String /* last agent text, ≤ 4 000 chars */, files_changed: Vec<String> /* ≤ 50 */, tokens: Option<u64>,
  needs: Option<String> /* the permission or question it waits on */ }
// a team_wait answer is at most 8 000 chars; the tool description says what it returns and the cap
```

- [x] **Failing tests** (`// S-TEAM-5`): `wait_wakes_on_worker_finish_without_polling` (no 500 ms tick: wakes within
  50 ms of the signal), `wait_returns_at_once_when_nothing_runs`, `wait_report_is_structured_and_capped`,
  `launch_sets_client_tool_timeouts`, `wait_cap_matches_description`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- team::wait team::mcp team::launch`; `npm run check`.

> NOTE (follow-up, CEO ruling 25/11): `TeamSignal` is one signal for the whole app, so a row or state change of a
> worker outside a call's wait set (another worker, another lead) wakes the waiter, which re-reads its roster and
> sleeps again. CPU/DB only: the call does not return early and the lead is not called more often
> (`rows_of_another_leads_worker_do_not_end_the_wait_early`). Follow-up: one signal per lead.

**Review:** code; money (fewer lead calls per hour: the PR states the before/after count for a 10-minute worker);
security (the report holds agent text only, never tool output or secrets beyond what the lead could read before).

### Task M16-T16a (R): Batch PTY output

**Where it is today:** `crates/ac-core/src/pty.rs:416` (8 KB reads) and `:147-157` (one subscriber call, so one
`Channel` message, per read).

**Files:** `crates/ac-core/src/pty.rs`.

**Depends:** T00. **∥M13/M14:** yes.

**Interfaces:** the reader thread hands reads to a forwarder: the first read after ≥ 16 ms of quiet is sent at once
(typing echo not delayed); reads that follow within 16 ms are joined and sent when 16 ms have passed or 64 KiB are
waiting; the backlog (`BACKLOG_CAP`, `pty.rs:11`) is unchanged; the forwarder ends with the PTY.

- [x] **Failing tests** (`// S-TM-5`): `burst_coalesces_into_one_chunk` (100 writes in 5 ms → ≤ 2 chunks),
  `first_chunk_after_idle_flushes_at_once`, `chunk_never_exceeds_64k`, `forwarder_ends_with_pty`, `utf8_split_across_reads_is_joined`.
- [x] **Verify:** `cargo test -p ac-core --all-features pty::`; `npm run check`.

**Review:** code; no thread outlives its PTY (process-leak flag).

### Task M16-T16b (U): Keep the last three terminals

**Where it is today:** `ui/src/features/chat/ChatView.tsx:84-87` mounts one `TerminalView` keyed by session, so
switching disposes xterm (`TerminalView.tsx:401`) and coming back replays only the 256 KB backlog.

**Files:** `ui/src/features/chat/ChatView.tsx`, `ui/src/features/terminal/TerminalStack.tsx` (new),
`ui/src/features/terminal/TerminalView.tsx` (a `hidden` prop: no fit while hidden, fit on show),
`ui/src/features/terminal/TerminalStack.test.tsx` (new).

**Depends:** T16a. **∥M13/M14:** no (`TerminalView.tsx` with M13-T24).

**Interfaces:** `KEEP_TERMINALS = 3`; `TerminalStack` renders the open session's view plus up to two hidden ones
(`hidden`, `inert`, `aria-hidden`), least recently used disposed first; a deleted session's view is disposed at once.

- [x] **Failing tests** (`// S-TM-5`): `switching_back_keeps_scrollback` (no second `pty_open` backlog replay),
  `fourth_terminal_disposes_least_recent`, `hidden_terminal_takes_no_focus_or_keys`, `deleted_session_disposes_view`.
- [x] **Verify:** `npm --prefix ui test -- src/features/terminal src/features/chat/ChatView`; `npm run check`.

**Review:** code; UX (focus goes to the shown terminal; Ctrl+Tab escape still works, S-GL-6; find bar state per view).

### Task M16-T17 (RU): The lost list listens to its own event

**Where it is today:** `ui/src/features/hosts/LostSessions.tsx:69` re-reads `lost_list` on every `session-changed`,
`session-removed` and `team-changed`.

**Files:** `crates/ac-core/src/events.rs` (`CoreEvent::LostChanged`), `crates/ac-core/src/recovery/` (emit where lost
rows change: start-up detection, dismiss, restore, the lifecycle stop record), `src-tauri/src/bridge.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/features/hosts/LostSessions.tsx`,
`ui/src/features/hosts/LostSessions.test.tsx`, `crates/ac-core/tests/lost_changed.rs` (new).

**Depends:** T00. **∥M13/M14:** no (ipc).

**Interfaces:** event `lost-changed` (payload `null`), emitted once per change of the lost rows (a restore of n sessions:
one event at the end).

- [x] **Failing tests** (`// S-UB-2`; `// S-GL-14`): `lost_changed_on_detect_dismiss_restore`,
  `no_lost_changed_on_plain_session_change`; `LostSessions.test.tsx`: `refreshes_on_lost_changed_only`;
  `fake.test.ts`: `fake_emits_lost_changed_on_dismiss`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test lost_changed`; `npm --prefix ui test --
  src/features/hosts`; `npm run check`.

> NOTE (done 25/11, CEO rulings): helpers that change lost rows return whether they did and the outer operation
> (startup detection, dismiss, recovery restore, team stop, team/member restore, lifecycle stop record) emits
> `LostChanged` once after its write. Accepted known limits (ponytail comments at the sites): a restore whose terminal
> read sees a new host boot id may emit twice (detection emits on its own, sessions/terminal.rs); a team stop racing
> the app's shutdown may emit twice (runtime_chat stop_locked). The payload is null and the UI only re-reads the list,
> so a duplicate costs one read; upgrade path: return the change to the outer operation. A panic in an event callback
> after the SQLite write can skip the emit; that is a bug in the callback, not designed around. Lost-row writers outside
> the listed files, with reason: hosts/health.rs, hosts/reboot.rs, monitor/service.rs, ops/wsl.rs, projects.rs,
> sessions/terminal.rs, sessions/runtime*.rs, team/mod.rs (each changes lost rows). SessionMenu reads the list when its
> menu opens, unchanged.

**Review:** code; the sidebar badge and palette entry that read the lost list still update (they listen to the same
event).

### Task M16-T18 (L): Close the milestone

- [x] Every M16 gap line gone from TRACEABILITY; ROADMAP ticked; `npm run check` green on `main`.
- [x] The audit's P0/P1 items of this milestone re-checked in the fake UI (vi and en) with the quality-bar checklist;
  findings fixed or filed.
- [x] The two quit-confirm branches deleted after the user agrees (D1).

> NOTE (done 25/11): No M16 requirement is an accepted gap in TRACEABILITY (S-GL-13/14, S-CH-13..17, S-TM-5,
> S-TEAM-15/16 covered). QA: every audit item of this milestone (P0 #1, 2, 5, 7–11; P1 #12–15; terminal, palette,
> recovery) re-checked in the fake UI in vi and en against the quality-bar checklist; screenshots in
> `Desktop/agent-console-screenshots-24-11/M16/T18` (+ T14b confirm state light/dark); items with no fake-UI surface
> (cache tokens, risky list, sidebar renders, team_wait) are proven by their named tests. Fixed here: the start-up
> settings-error screen uses the system language when settings cannot be read and re-translates from the error code
> (shots with browser locale vi-VN / en-US); the seeded failed worker card shows the translated notice instead of raw
> English (the fixture reuses the real notice text `notice.team_worker_start_failed` on the card to check its
> translation; the real app writes it as a Notice in the lead's transcript, team/mod.rs); the Lost sessions dialog from the
> palette shows one title and a Close button; a dismissed entry leaving the list is proven by `LostSessions.test.tsx`
> (the seeded lost entry is a team, which has no Dismiss). `npm run check` green on `main`: proven by the merge gate
> of this commit (merge.sh runs the full check on the merge result before main moves). Filed as follow-ups (not fixed in M16): (a) when the session list fails
> at start, the main area's empty state outweighs the sidebar's retry — show the same error and Thử lại / Try again in
> the main area; (b) the palette cuts the ledger-model setting's description — shorten palette descriptions to one
> sentence. Rejected: the p05 screenshot keeps "Cần quyền" after the closed permission card only because the fake's
> appendItem does not change the session state; the real restart path sets it (`restart_closes_open_permission_and_question`).
> "worker" stays the Vietnamese glossary term for team members (vi.ts `team.*`). D1: the branches `rust/quit-confirm`,
> `ui/quit-confirm` (local and origin) and `origin/m16/t01b-quit-dialog` were deleted by the CEO with the user's
> consent on 25/11/2026.
