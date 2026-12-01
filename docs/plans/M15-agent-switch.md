# M15 — Chuyển agent trong phiên (Switch agent in a session) Implementation Plan

> **DROPPED — Đã bỏ 26/11/2026 (người dùng).** The user dropped the whole milestone, the switch and the limit part alike (limit
> notice, 90 % warning, send at reset). T00–T06 are merged and stay on main as they are, dormant, not reverted;
> no UI control calls them. T07 was finished but not merged: it is kept on branch `m15/t07-delivery` (4844226b)
> as an archive. T11 is kept as a wip on branch `m15/t11-agent-menu`. Start no task of this plan; the text below
> is the record of the design.

One chat session can go on with the other agent (Claude ↔ Codex) and back, or with another account of the same agent
when a usage limit stops it. It stays the same session: card, id, worktree, branch, transcript, ticket and permission
settings. The app hands the work over with a brief it builds itself, from stored data, for no tokens, and the user sees
and edits that brief before it is sent. When an agent reports a limit the chat offers what to do next, in a fixed
order, and never does any of it by itself.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- Switch (S-SW-1..5, 9, 10): park the current conversation, resume the other agent's own one or start a new one with a
  brief, map the permission mode, keep model and effort per agent, one divider row in the transcript.
- Brief (S-SW-6, 7, 8): a pure, deterministic builder from the transcript and git; editable in an in-app confirm;
  delivered at most once (the M13-T10 rule).
- Limits (S-SW-11..15): detect the limit from the CLI's structured events, offer account → model → other agent → wait,
  warn at 90 %, a scheduled send at the reset time that survives a restart and never sends twice, and an offer to switch
  back.

**Done criteria:**
- No test starts a real CLI: the runtime tests use the fake agent of the existing chat tests; limit parsing replays
  `fixtures/protocol/limits/`.
- Nothing happens by itself: `no_action_is_taken_automatically` (T08), `switch_back_never_switches` (T10),
  `limit_again_at_reset_does_not_reschedule` (T09).
- At most once: `handoff_marked_at_first_byte`, `handoff_never_resent_automatically` (T07),
  `scheduled_send_fires_once`, `restart_with_handed_off_send_is_uncertain_never_resent` (T09).
- Same session: `switch_keeps_id_worktree_branch_transcript` (T06).
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-SW-1..16 covered or accepted.

**Architecture:** ARCHITECTURE §17.
- **Pure, table-tested:** `agent_switch/brief.rs` `build_brief`, `agent_switch/mode.rs` `map_mode`,
  `agent_switch/limits.rs` `limit_actions`, `agent_switch/schedule.rs` `due`, the adapters' limit parsing.
- **Stateful:** `SwitchService` (`agent_switch/service.rs`) and `ChatRuntime::switch_to` / `deliver_once`.
- **One migration** (T02): `session_conversations`, `handoffs`, `scheduled_sends`, `sessions.limit_json`,
  `sessions.switch_back`.
- **IPC** in one new file `src-tauri/src/commands/agent_switch.rs`; no new event (`session-changed`,
  `transcript-appended`).

**Tech stack:** Rust (ac-core, rusqlite, tokio, the existing `git`, `agents`, `sessions::runtime_chat`, `accounts`,
`auth`, `usage`), Tauri 2, React 19 + TS, Vitest. **No new crate, no new windows-sys feature and no npm package.**
ARCHITECTURE §1 is unchanged.

**Spec:** `docs/product/SPEC.md` §23 S-SW-1..16 (added by T00; the §0 out-of-scope line and S-AC-8 amended).
Reused: S-CH-1, 2, 6, S-PM-1, 2, S-MD-1, S-AC-2, 5, 7, 12, S-ST-1, S-GL-1, 5, 7, S-UB-5 item 4 (at most once).

**Source:** user approval 23/11/2026 (items A–G and the out-of-scope list), visual reference
`~/.claude/dossiers/agent-console/2026-11-16-implement/mockups/agent-switch.html` (steps 1–5).

## CEO rulings

The user approved M15 on 23/11/2026 with every recommended default of Q1–Q8 (bottom of this file, "CEO/user decisions
23/11/2026"); each is binding. The quality bar of Global Constraints was added the same day.

## Global Constraints

- AGENTS.md applies in full: test first; exact names; ts-rs for every IPC type; a FakeApi implementation for every new
  command in the same task; `t()` with vi and en keys; `ac-core` without tauri; `CREATE_NO_WINDOW`; `PathBuf` only.
- **No new dependency.** ARCHITECTURE §1 is unchanged.
- **No real CLI in tests.** Runtime tests use the existing fake agent (`SpawnOptions.program`, the tests' fake agent);
  adapter tests replay fixtures. Live tests only with `AC_LIVE=1` (`#[ignore]`), models `AC_LIVE_CLAUDE_MODEL` /
  `AC_LIVE_CODEX_MODEL`.
- **Never by itself.** No switch, account change, model change or send without a user click that left a row. The timer
  only delivers rows the user created and sets the switch-back offer.
- **At most once** (data loss): the M13-T10 rule of ARCHITECTURE §15.2 for the brief and the scheduled send. Never
  resend a `handed_off` or `uncertain` item.
- **Never touch a CLI's own folders**: no write into `~/.claude`, `~/.codex` or an account folder, no copy of conversation
  files. Tests never read them.
- **Brief privacy:** no tool output, thinking, tool input, command text or attachment in the brief (ARCHITECTURE §17.5).
- **UI:** no browser `alert`, `confirm` or `prompt`; every string through `t()`; times and numbers per S-GL-1. Each UI
  task owns its fragment `ui/src/i18n/settings/sw<nn>.{vi,en}.ts`.
- **Quality bar (CEO, 23/11/2026).** Every UI task (T11–T16):
  - **benchmarks named leaders**: Claude desktop, Cursor, Conductor and the Codex app. Its task notes say how each one
    handles the same moment (switching agent or model, a usage limit, a handoff, waiting for a reset) and state what M15
    does better; "the same as X" needs a reason;
  - gets a **Vietnamese wording review**: natural Vietnamese, the same term for the same thing everywhere (phiên, phiếu
    bàn giao, hạn mức, chuyển, chờ), no raw English and no IPC or Rust error text shown to the user;
  - gets a **UX review**: empty, loading and error states, keyboard paths and focus, screen reader names and live regions
    (S-GL-6, S-GL-8), IME (S-GL-10);
  - these two reviews are in addition to the code review, and each review's findings are fixed before merge;
  - **no dead button and no half-done state ships**: every control does what it says or is not shown; a disabled control
    says why; a state the core can reach (pending, uncertain, refused, not signed in) has its UI.
- **Traceability:** T00 adds every S-SW id with an "Accepted gap: planned in M15-Tnn" line; the task whose test names
  the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:** **R** = Rust worker, **U** = UI worker, **L** = lead/CEO. The UI lane is serial. "∥M13/M14" = **yes** only
  if the task touches no file of an open M13 or M14 task and waits for none. `src-tauri/src/main.rs`, `ui/src/ipc/*`,
  `crates/ac-core/src/model.rs` and the generated bindings count as shared.

## Edge cases (each has a red test in the task named)

- **Switch pressed while a turn runs or a card is open:** refused with the reason, nothing changed. T06
  `switch_refused_while_working`, `switch_refused_with_open_ask`.
- **Resume of a stored reference fails** (CLI: no such conversation): no byte of the brief was written; the reference is
  dropped; `ResumeFailed`. T06 `switch_resume_failure_falls_back_to_brief`.
- **Process dies right after the brief's first byte:** uncertain, never resent. T07
  `handoff_uncertain_when_process_dies_after_write`.
- **App closed while a brief or scheduled send was handed off:** uncertain at start, nothing sent. T07
  `handoff_never_resent_automatically`; T09 `restart_with_handed_off_send_is_uncertain_never_resent`.
- **Reset time passed while the app was closed:** sent once at start (Q4). T09 `overdue_at_start_sent_once`.
- **Limit again at the reset time:** no new schedule; the notice comes back. T09 `limit_again_at_reset_does_not_reschedule`.
- **User sends or switches while a send is scheduled:** the schedule is cancelled with a Notice. T09
  `user_send_or_switch_cancels_scheduled`.
- **A limit without a reset time:** no Chờ. T08 `limit_actions_order`; T09 `wait_refused_without_reset_time`.
- **A limit not marked in a structured field:** stays an Error. T03 `unknown_error_stays_error`.
- **Very long transcript or a huge first message:** the brief stays ≤ 8 000 characters and never splits a character.
  T04 `brief_cap_8000_chars_never_splits_char`.
- **Team member or terminal session:** refused. T05 `preview_refuses_terminal_and_team_sessions`.
- **Queued messages at switch time:** kept, sent to the new agent after the brief's turn. T06
  `queued_messages_survive_switch`.
- **Bypass on the old agent:** Ask on the new one (Q1). T04 `mode_map_table`.

## Risk flags

| Flag | Where |
|---|---|
| Data loss | T07 (brief delivery: at most once, never lost silently: pending keeps Gửi lại, uncertain is shown); T09 (scheduled send: once, survives restart, never twice); T06 (parked conversation written before the swap, in one transaction) |
| Migration / DB | T02 |
| Money (tokens) | T09 (an unattended send at the reset time spends tokens; only on the user's Chờ); T17 (live test) |
| Security / privacy | T04 (no tool output or secrets in the brief); T06 (no write into CLI folders); T08 (account choice from signed-in managed accounts only) |
| Process leaks | T06 (the old process ends through `sleep_then` before the new one spawns) |

## Review Focus

1. **Nothing happens by itself.** T08 `no_action_is_taken_automatically`; T10 `switch_back_never_switches`; T09
   `limit_again_at_reset_does_not_reschedule`.
2. **At most once.** T07 `handoff_marked_at_first_byte`, `handoff_pending_when_spawn_fails_before_write`,
   `handoff_never_resent_automatically`; T09 `scheduled_send_fires_once`.
3. **Same session.** T06 `switch_keeps_id_worktree_branch_transcript`, `switch_parks_and_resumes_conversation`.
4. **Brief is deterministic and private.** T04 `brief_is_deterministic`, `brief_never_includes_tool_output_or_thinking`.
5. **Turn boundary.** T06 `switch_refused_while_working`; T09 `scheduled_send_waits_for_turn_end`.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M13/M14 | Flags |
|---|---|---|---|---|---|
| T00 | L | Docs: SPEC §23 + §0 line, ARCHITECTURE §17, plan, ROADMAP, TRACEABILITY gap lines | – | yes | – |
| T01 | L | Limit fixtures (synthetic from the CLIs' own type definitions) + PROTOCOLS "Usage limits" | T00 | yes | – |
| T02 | R | Migration, `agent_switch/` skeleton, types, `Session.switch`, two `AgentEvent` variants, bindings | T00 | no (model, bindings) | DB |
| T03 | R | Adapters: `LimitReached` from the T01 fields; a limit turn is not an Error | T01, T02 | yes\* | – |
| T04 | R | `brief.rs` `build_brief` + `mode.rs` `map_mode` (pure, table-tested) | T02 | yes | privacy |
| T05 | R | `facts.rs` + `handoff_preview` + FakeApi | T04 | no (ipc) | – |
| T06 | R | `ChatRuntime::switch_to`, `session_switch_agent` + FakeApi | T05 | no (ipc) | data |
| T07 | R | Delivery at most once, `handoff_get`, `handoff_send` + FakeApi | T06 | no (ipc) | data |
| T08 | R | Limit state, near-limit, `limit_actions` + FakeApi | T03, T06 | no (ipc) | – |
| T09 | R | Scheduled send, timer, `scheduled_send_create`, `scheduled_send_cancel` + FakeApi | T07, T08 | no (ipc) | data · money |
| T10 | R | Switch-back offer, `switch_back_dismiss` + FakeApi | T09 | no (ipc) | – |
| T11 | U | Agent pill menu, card mark and badge, card menu group, Ctrl K, composer placeholder | T06 | no | – |
| T12 | U | `SwitchDialog` (preview, editable brief, mode line, remind checkbox, refusals) | T07, T11 | no | – |
| T13 | U | `SwitchDivider` + `HandoffViewer` (pending Gửi lại, uncertain) | T12 | no | – |
| T14 | U | `LimitNotice` + `NearLimitNotice` | T08, T13 | no | – |
| T15 | U | `ScheduledSendBar` + `SwitchBackNotice` | T09, T10, T14 | no | – |
| T16 | U | i18n pass: vi + en wording against the mockup, S-GL-1 formats, no raw strings | T15 | no | – |
| T17 | L | Live: Claude → Codex → Claude in a temp repo (AC_LIVE) | all R | yes | money |
| T18 | L | Close the milestone | all | – | – |

\*T03 edits `agents/claude.rs` and `agents/codex.rs`, which no open M13 or M14 task touches; M12-T03 (open,
`spawn_read_only`) does: merge T03 after it or rebase on it.

**Waves:**
- **W0:** T00 → T01 ∥ T02.
- **W1:** T03 ∥ T04 → T05 → T06 → T07.
- **W2:** T08 → T09 → T10.
- **W3** (UI, serial): T11 → T12 → T13 → T14 → T15 → T16.
- **W4:** T17 → T18.

**Parallel with M13/M14** (no shared file, waiting for no open M13 or M14 task): T01, T03, T04, T17. Every other task
touches `model.rs`, the IPC files or the bindings and merges after, or rebases on, the open M13/M14 IPC tasks. The
migration of T02 takes the next free number at merge time.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>`, U tasks run
`npm --prefix ui test -- <file>`. Every task runs `npm run check`. Cargo takes one positional filter, so several go after
`--`.

## Rejected

- **Switching by itself** on a limit or a reset: the user decides (approval 23/11, item D "Never switch automatically").
- **Asking an agent to write the brief:** costs tokens, is not deterministic and could not be reviewed before it is
  generated. The app builds it from stored data.
- **Copying the CLI's conversation file to another account folder** to "resume across accounts": writes into CLI-owned
  folders (the default ones are `~/.claude`, `~/.codex`) and depends on an undocumented layout. A brief does the job.
- **Replaying the whole transcript to the new agent:** large, costly, and full of tool output that may hold secrets.
- **Parsing limit messages from free text:** wording changes between CLI versions and languages; a misread would offer
  the wrong action. Structured fields only (S-SW-11).
- **A new event for switch state:** `Session.switch` rides on `session-changed`.
- **Usage bars inside the composer** (mockup step 1): the status bar already shows them (S-ST-1); not built.

## Open / unsure

- Which structured field marks a *reached* limit: believed Claude `rate_limit_event.rate_limit_info.status ==
  "rejected"` (the fixtures show `allowed` and `allowed_warning`), and Codex `rateLimits.rateLimitReachedType` non-null
  or a turn error whose `codexErrorInfo` names the usage limit. T01 reads the CLIs' own type definitions and records the
  answer; T03 follows it.
- Which field says a limit is **per model**: believed a Claude `rateLimitType` that names a model family, and a Codex
  `limitId` / `limitName` / `normalModelSlug` other than the account-wide one. Until T01 proves a field, option 2 of
  S-SW-12 is never offered (fail closed).
- Whether Claude's `initialize` reply arrives before it reports a failed `--resume`. Believed: a bad `--resume` exits
  before `initialize` is answered, so no brief byte is written (T06 test with the fake agent; T17 live).
- The fixtures of T01 are synthetic until a real limit is captured; T17 records one if it happens, never by spending
  tokens on purpose.

---

### Task M15-T00 (L): Docs. SPEC §23, ARCHITECTURE §17, plan, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (§0 out-of-scope line, S-AC-8, new §23), `docs/architecture/ARCHITECTURE.md` (new §17),
`docs/plans/M15-agent-switch.md` (this file), `docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] SPEC §23 S-SW-1..16; §0 names switching beyond §23 as out of scope; S-AC-8 points to S-SW-12.
- [x] One "Accepted gap: planned in M15-Tnn" line per S-SW id: S-SW-1→T06, S-SW-2→T11, S-SW-3→T06, S-SW-4→T12,
  S-SW-5→T13, S-SW-6→T04, S-SW-7→T04, S-SW-8→T07, S-SW-9→T06, S-SW-10→T04, S-SW-11→T03, S-SW-12→T08, S-SW-13→T08,
  S-SW-14→T09, S-SW-15→T10, S-SW-16→T17.
- [x] ARCHITECTURE §17 "Switch agent in a session".
- [x] Questions Q1–Q8 with recommended defaults (bottom), approved by the user on 23/11/2026 ("CEO/user decisions").
- [x] **Failing tests:** none (docs). Without the gap lines, `node scripts/traceability.mjs --check` fails with
  "Requirements without a test: S-SW-1 … S-SW-16".
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0.
  Commit `docs(M15): agent switch spec, architecture, plan`.

### Task M15-T01 (L): Limit fixtures and PROTOCOLS "Usage limits"

**Files:** `docs/architecture/PROTOCOLS.md` (new § "Usage limits (M15-T01)"), `fixtures/protocol/limits/` (new):
`claude-limit-rejected.jsonl`, `claude-limit-model.jsonl`, `codex-limit-reached.jsonl`, `codex-limit-model.jsonl`,
`README.md`.

**Depends:** T00. **∥M13/M14:** yes.

No model call and no spending: read the types the installed CLIs ship, offline:
1. Codex: `codex app-server generate-ts --out <temp dir>` (does not call a model; do not commit the output). Record the
   shape of the rate-limit snapshot (`limitId`, `limitName`, `normalModelSlug`, `rateLimitReachedType`, `primary`,
   `secondary`) and of a turn error (`turn/completed` with `turn.error`, and the `error` notification), with every value
   that marks a usage limit.
2. Claude: the type definitions in the installed CLI package (the SDK message types, `rate_limit_event` and the `result`
   of a turn that a limit stopped) or, when the package has none, the public Agent SDK reference. Record the `status`
   values, the `rateLimitType` values (which name a model), `resetsAt`, and the `result` fields of such a turn.
3. Write one synthetic fixture per case in the `{"_dir","msg"}` format of the existing fixtures, built from those types
   and from the shapes already recorded (`claude-*.jsonl` `rate_limit_event`, `codex-*.jsonl` `account/rateLimits/updated`).
   `README.md` marks each file **SYNTHETIC** with the type it follows and the CLI version.
4. PROTOCOLS § "Usage limits": the table "line → `LimitReached { window, model, resets_at }`", the rule for "per model",
   and **PROVED / NOT PROVED** per row (synthetic rows are NOT PROVED until a real line is captured).

- [x] **Failing tests:** none (a spike); T03's tests replay these files.
- [x] **Verify:** the four fixtures parse as JSON lines (`node -e` one-liner in the README); PROTOCOLS lists
  "Consequences for M15 tasks" (DIFFERS where it contradicts this plan).
> NOTE (26/11, CEO): PROTOCOLS § "Usage limits (M15-T01, 2026-11-26)" has the fields, the table (C1-C4 Claude,
> X1-X4 Codex) and the per-model rule. Sources, read offline: codex-cli 0.171.0 `app-server generate-ts` (with an empty
> temp `CODEX_HOME`) and the zod schemas inside the claude 2.1.332 binary (no `.d.ts` ships). DIFFERS from "Open /
> unsure": a Codex snapshot alone is no limit (the turn error `usageLimitExceeded` is); Claude `seven_day_sonnet` is not
> per model. New for T03/T08: Codex per-model buckets arrive as their own snapshots and today reach the status bar as
> the account's window. The four fixtures are SYNTHETIC; all 26 lines parse (the README's `node -e` line).

---

## Phase 1: foundations

### Task M15-T02 (R): Migration, module skeleton, types

**Files:**
- `crates/ac-core/src/db/migrations/<next free>_agent_switch.sql` (new), `crates/ac-core/src/db/mod.rs` (registers it, at
  the end of `migrations()`), `crates/ac-core/src/db/agent_switch.rs` (new);
- `crates/ac-core/src/agent_switch/{mod,model,brief,mode,limits,facts,service,schedule}.rs` (new; all but `mod.rs` and
  `model.rs` one-line stubs), `crates/ac-core/src/lib.rs` (`pub mod agent_switch;`, `Core.switch`);
- `crates/ac-core/src/model.rs` (`Session.switch: SwitchState`, `#[serde(default)]`), `crates/ac-core/src/agents/event.rs`
  (`LimitReached`, `AgentSwitched`), `crates/ac-core/src/sessions/mod.rs` (read `Session.switch`);
- `crates/ac-core/tests/db_m15.rs` (new); generated `ui/src/bindings/`; `ui/src/ipc/seed.ts` (sessions get
  `switch: {…}` defaults).

**Depends:** T00. **∥M13/M14:** no (model, bindings). **Flags:** migration / DB.

**Interfaces:** the SQL of ARCHITECTURE §17.2 and the types of §17.3, exactly. `agent_switch/mod.rs` declares every file of
§17.1 so no later task edits it.

- [x] **Failing tests** (`crates/ac-core/tests/db_m15.rs`, `// S-SW-1`):
  - `migration_m15_keeps_rows` (a database with sessions, transcript and queued messages migrates unchanged);
  - `conversation_row_per_agent_and_account` (primary key; a second row for the same triple is refused);
  - `scheduled_send_one_pending_per_session` (the partial unique index);
  - `handoff_and_scheduled_state_checked`;
  - `session_switch_state_defaults` (`Session.switch` is empty for an old session);
  - `agent_switched_and_limit_reached_roundtrip` (serde, `agents/event.rs`).
- [x] **Verify:** `cargo test -p ac-core --all-features --test db_m15`; `cargo test -p ac-core --all-features export_bindings`;
  `npm run check`.
> NOTE (26/11, CEO): the next free number was 0026 (M17 took 0025 for `0025_db_environment.sql`); the file is the SQL
> of ARCHITECTURE §17.2 as written. Red run 1, before the migration: the four SQL tests and the read test failed on "no
> such table/column"; `session_switch_state_defaults` and the event round trip passed by design (`#[serde(default)]`,
> serde derive). Red run 2, with the migration: only the read test failed, on `assert!(switch.switched)`. Added
> `session_switch_state_read_from_rows`: `switched` from a parked conversation, `limit_json`, `switch_back`, the
> pending send (not the cancelled one) with a 200-character preview, and `list()` equal to `get()`. `Session.switch` is
> read with the session row: `db/agent_switch.rs` has the columns, the join and the decoder, and `db/sessions.rs` puts
> them into its `SELECT` (now a `LazyLock<String>`). The partial unique index keeps the join to one row per session.
> `sessions/mod.rs` only gives a new session the empty `switch`. Outside the list, for the new field and variants only:
> `db/sessions.rs`, `sessions/terminal.rs` and `src-tauri/src/notify.rs` (test sessions), `agents/fixtures.rs`
> (variant names), `tests/core_open.rs` (schema version 24), `ui/src/ipc/fake.ts` and `ui/src/test/factories.ts`
> (`noSwitch()` from `seed.ts`). Results: `db_m15` 7 passed; `export_bindings` ok; clippy and fmt clean; typecheck;
> traceability 278 covered or accepted; UI 274 files, 3349 tests. The first merge gate went red on
> `tests/db_m14.rs::migration_m14_keeps_rows`: it compares `SELECT *` rows of `sessions`, which now has two more
> columns. It now compares the columns it wrote (`Some(sessions[0].len())`, as db_m13 does), and every test binary the
> gate had not reached was run with `--no-fail-fast` before the second gate. With the join, `perf_session_list_500`
> lists 500 sessions in 5.9 ms.

**Review:** migration on a database with rows; the number is free on `main` at merge time; no IPC yet.

### Task M15-T03 (R): Adapters report `LimitReached`

**Files:** `crates/ac-core/src/agents/claude.rs`, `crates/ac-core/src/agents/codex.rs`,
`crates/ac-core/src/agents/fixtures.rs` (the new fixtures in the replay list).

**Depends:** T01, T02. **∥M13/M14:** yes (see the note under the table about M12-T03).

**Interfaces:**
```rust
// claude::parse_line / codex::parse_message, per PROTOCOLS "Usage limits":
AgentEvent::LimitReached { window: Option<String>, model: Option<String> /* only when the CLI names it */, resets_at: Option<String> }
// a turn that a recognised limit stopped: LimitReached, then TurnCompleted; never Error.
```

- [x] **Failing tests** (`// S-SW-11`):
  - `claude_limit_rejected_maps_to_limit_reached` (`limits/claude-limit-rejected.jsonl`);
  - `claude_limit_model_specific` (`model` is set only from the field T01 named);
  - `claude_allowed_warning_is_not_a_limit` (the existing fixtures: still `RateLimit` only);
  - `codex_limit_reached_maps_to_limit_reached`, `codex_limit_model_specific`;
  - `limit_turn_is_not_error` (`next_state` over the replayed events ends in WaitingInput);
  - `unknown_error_stays_error` (an error text that mentions "limit" without the structured field is `Error`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- agents::claude agents::codex`; `npm run check`.
> NOTE (26/11, CEO): red run, before any adapter code: the seven tests failed on their assertions (no `LimitReached`
> from the four fixtures; `limit_turn_is_not_error` ended in Error, not WaitingInput; the Codex `error` notification with
> `usageLimitExceeded` still gave an Error). `claude_allowed_warning_is_not_a_limit` passed before the code, so it got a
> positive control (a refusal, then a failed turn, is a limit) and then failed on it. One compile fix in a test only
> (`None::<&str>`). Claude: the last `rate_limit_event` whose `status` is `rejected` is kept with its `resetsAt`, and any
> later event replaces it (C1, C4); a failed result while it holds (no reset, or a reset still ahead) gives
> `LimitReached`, then `TurnCompleted`, and no Error (C2); `model` only from `seven_day_opus` (opus) and
> `seven_day_overage_included` (fable). Codex: a snapshot with a `rateLimitReachedType` keeps a limit with the window at
> 100 % (the later reset when both are) and the model from `normalModelSlug` only for a bucket other than `codex`; the
> same bucket no longer reached clears it, another bucket or a sparse update keeps it (added to
> `codex_limit_model_specific`; two mutations of that rule each fail it); a failed turn with `usageLimitExceeded` gives the
> kept limit (or one without fields), then `TurnCompleted`, and no Error; its `error` notification gives nothing (X3).
> The per-model choice PROTOCOLS left to T03 is written there: `RateLimit` only from a `codex` or null bucket, so a
> per-model bucket never reaches the status bar or S-SW-13 (outside the list: `docs/architecture/PROTOCOLS.md`, one
> sentence, and one more for the clearing rule). Results: `agents::` 108 passed; ac-core lib 1664 passed, 2 ignored;
> clippy (`-p ac-core --all-targets`) and fmt clean; traceability 278 covered or accepted. Gate: Rust 76 binaries
> ok, UI 276 files and 3370 tests.

**Review:** structured fields only; no text matching.

### Task M15-T04 (R): Brief builder and mode map (pure)

**Files:** `crates/ac-core/src/agent_switch/brief.rs`, `crates/ac-core/src/agent_switch/mode.rs`.

**Depends:** T02. **∥M13/M14:** yes. **Flags:** privacy.

**Interfaces:**
```rust
pub struct GitFacts { pub diff_stat: String, pub staged: u32, pub changed: u32, pub untracked: u32 }
pub struct BriefInput { pub items: Vec<TranscriptItem> /* the whole transcript, in seq order */, pub from: AgentKind, pub to: AgentKind,
  pub resume_since_seq: Option<i64> /* Some = S-SW-7, the parked row's left_seq */, pub git: Option<GitFacts> }
pub struct Brief { pub text: String, pub est_tokens: u32 /* ceil(chars / 4) */, pub truncated: bool, pub next_step: Option<String> }
pub const BRIEF_MAX_CHARS: usize = 8_000;  pub const BRIEF_TURNS: usize = 4;  pub const EDITED_BRIEF_MAX_BYTES: usize = 64 * 1024;
pub fn build_brief(input: &BriefInput, labels: &HandoffLabels) -> Brief;
pub fn unanswered(items: &[TranscriptItem]) -> Option<&TranscriptItem>;   // the last UserMessage with no AssistantText after it
pub fn map_mode(mode: PermissionMode, to: AgentKind, last_on_target: Option<PermissionMode>) -> (PermissionMode, bool);
```
- Section shares of the 8 000 characters: next step 2 000, original request 1 500, last turns 2 500, changes 1 500,
  since-other 500; unused share goes to the last turns. Cuts end with "…" on a character boundary. Files: at most 30
  paths, then "+n".
- `map_mode`: Ask→Ask, AcceptEdits→AcceptEdits, Plan→Ask on Codex, Bypass→Ask (Q1); back to Claude uses
  `last_on_target` unless it was Bypass.
- Refined in T04 before its red tests: `HandoffLabels` gains `uncommitted: String` (`{staged}`, `{changed}`,
  `{untracked}`), since the "Thay đổi" counts had no label. Format: sections `## <label>`, a blank line between them; a
  user's text is quoted (`> ` per line). A turn shows the user's text (left out when the original request or the next
  step already shows it), the agent's last message of that turn, and the `ran` line when it ran or changed anything.
  The last turns are those of the current agent's run (after the last switch from the other agent; an account switch
  keeps the run). With no room the oldest turns go first, then the last one is cut. Files are sorted; commands are the
  `Bash` and `PowerShell` tools, as the chat counts them (`ui/src/features/chat/group.ts`).

- [x] **Failing tests** (`// S-SW-6`, `// S-SW-7`, `// S-SW-10`):
  - `brief_table` (first switch; switch back; no git changes; nothing unanswered; an account switch);
  - `brief_is_deterministic` (same input twice → same bytes);
  - `brief_cap_8000_chars_never_splits_char` (Vietnamese text and emoji at the cut);
  - `brief_original_request_is_first_user_message`;
  - `brief_unanswered_last_message_is_next_step` (after a `LimitReached`, an `Error`, a stop);
  - `brief_since_section_counts_files_commands_last_message` (S-SW-7, from `resume_since_seq`);
  - `brief_never_includes_tool_output_or_thinking` (planted secrets in `ToolFinished.output_preview`, `Thinking`,
    `ToolStarted.input` never appear);
  - `mode_map_table`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- agent_switch::brief agent_switch::mode`; `npm run check`.
> NOTE (26/11, CEO): red run with the interface and empty bodies: the eight tests failed on their assertions (an empty
> brief, `unanswered` giving None, `map_mode` keeping the mode); `brief_is_deterministic` and
> `brief_never_includes_tool_output_or_thinking` check that the brief has content, so an empty brief cannot pass them.
> Green at the first run. Refined before the red tests, as written above: `HandoffLabels.uncommitted` (outside the list:
> `agent_switch/model.rs`, its generated `ui/src/bindings/HandoffLabels.ts` and the §17.3 line of ARCHITECTURE). Each
> section's share includes its heading and the last turns get 8 000 minus the other sections, so a brief never passes
> 8 000 characters. A cut keeps whole what reads as one character: combining marks (Vietnamese typed decomposed), ZWJ
> emoji, skin tones, variation selectors and flags (the `cut` cases of `brief_cap_8000_chars_never_splits_char`). Left
> as is: a steered message starts a turn like any other message. Results: `agent_switch::` 23 passed; ac-core lib 1672
> passed, 2 ignored; clippy (`-p ac-core --all-targets`) and fmt clean; traceability 278 covered or accepted.

**Review:** privacy: the builder never reads the excluded fields; determinism (no clock, no map iteration order).

---

## Phase 2: switch and delivery

### Task M15-T05 (R): Facts and `handoff_preview`

**Files:** `crates/ac-core/src/agent_switch/facts.rs`, `crates/ac-core/src/agent_switch/service.rs`,
`src-tauri/src/commands/agent_switch.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.switch.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T04. **∥M13/M14:** no (ipc).

**Interfaces:**
```rust
pub fn brief_input(core: &Core, session_id: &str, target: &SwitchTarget) -> Result<BriefInput>;   // transcript + git (diff --stat <base>...HEAD, status)
handoff_preview(id: String, target: SwitchTarget, labels: HandoffLabels) -> HandoffPreview;       // no side effect
```
- `blocked` is computed in the order of §17.3 `SwitchBlock`; `NotInstalled` / `NotSignedIn` come from the existing
  health and `auth::check` (no model call), only for the target agent.
- `resume` is true when a parked row for `(session, target.agent, account_key)` has an `agent_ref`.

- [x] **Failing tests** (`// S-SW-4`, `// S-SW-6`):
  - `preview_collects_git_diff_stat_and_status` (a temp repo with a commit and dirty files);
  - `preview_has_no_side_effects` (no row, no process, transcript unchanged);
  - `preview_refuses_terminal_and_team_sessions`;
  - `preview_reports_target_not_signed_in` (fake auth);
  - `preview_resume_uses_since_section`;
  - `fake_handoff_preview` (`ui/src/ipc/fake.switch.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- agent_switch::facts agent_switch::service`;
  `npm --prefix ui test -- src/ipc/fake.switch.test.ts`; `npm run check`.
> NOTE (26/11, CEO): red run with the interfaces and empty bodies: the six Rust tests failed on their assertions (no
> brief, no `resume`, no git facts, `blocked` always none), and `fake.switch.test.ts` on the missing `handoffPreview`.
> Green at the first run. `brief_input` reads the transcript and, for a session with a worktree, `git diff --stat
> <base>...HEAD` (quotePath off, no external diff or textconv) and the porcelain status counts through the session's git
> runner; no worktree, or a git that cannot answer, leaves them out. The account: `target.account_id`, else for the same
> agent the current one (as `Core::switch_session_account` reads it), else the one of the agent's last parked
> conversation (an account removed since falls back), else the provider's selected one. `handoff_preview` is a free
> function in `service.rs` (`SwitchService` holds no state before T09). The refusals come in `SwitchBlock` order with the
> CLI checks last: health (the last probe) and `auth::check` under the target account's login folder, for the target
> agent only; only `LoggedOut` refuses, `Unknown` does not. The mode line restores the mode of the target agent's last
> parked conversation (none for an account switch). Added `preview_blocks_in_order` (S-SW-3). The FakeApi's brief has
> the original request and the next step only. Tests use stand-in CLIs (batch files) for both agents, never a real one.
> Outside the list: `db/agent_switch.rs` (`parked`: every SQL of §17.2 lives there, ARCHITECTURE §17.1) and
> `docs/product/TRACEABILITY.md` (the S-SW-3, 4, 6, 7 and 10 lines). Results: `agent_switch::` 29 passed; clippy
> (`-p ac-core --all-targets`) and fmt clean; `fake.switch.test.ts` 3 passed; typecheck clean; traceability 278 covered
> or accepted.

### Task M15-T06 (R): The switch

**Files:** `crates/ac-core/src/sessions/runtime_chat/mod.rs` (`switch_to`), `crates/ac-core/src/agent_switch/service.rs`,
`crates/ac-core/src/db/agent_switch.rs`, `crates/ac-core/src/lib.rs` (`Core::switch_agent`),
`src-tauri/src/commands/agent_switch.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.switch.test.ts`, `crates/ac-core/tests/agent_switch.rs` (new).

**Depends:** T05. **∥M13/M14:** no (ipc). **Flags:** data loss.

**Interfaces:**
```rust
session_switch_agent(id: String, input: SwitchAgentInput) -> SwitchResult;
pub(crate) struct SwitchPlan { pub to: AgentKind, pub account_id: Option<String>, pub resume_ref: Option<String>, pub model: Option<String>,
  pub effort: Option<String>, pub mode: PermissionMode, pub brief: Option<String>, pub handoff_id: Option<String> }
impl ChatRuntime { pub(crate) fn switch_to(&self, id: &str, plan: SwitchPlan) -> Result<SwitchResult>; }
```
- Order: re-check the state under the runtime lock → in one transaction park the current conversation
  (`session_conversations`), set the new pointers, store the `handoffs` row (`pending`), append `AgentSwitched` → end
  the old process (`sleep_then`) → spawn the new one → wait for ready → `deliver_once` (T07).
- A resume that fails before ready: clear that parked row's `agent_ref`, keep the handoff `pending`, append
  `notice.sw_resume_failed`, return `ResumeFailed`.
- A mode change appends `notice.sw_mode_mapped|<from>|<to>`. The scheduled send of the session, if any, is cancelled
  (T09 adds the call; T06 leaves a `// T09` hook only if T09 is not merged).

- [x] **Failing tests** (`crates/ac-core/tests/agent_switch.rs`, fake agent; `// S-SW-1`, `// S-SW-3`, `// S-SW-9`):
  - `switch_refused_while_working`, `switch_refused_with_open_ask`, `switch_refused_while_starting`;
  - `switch_keeps_id_worktree_branch_transcript` (same id, `cwd`, branch, ticket, note; transcript grows by one row);
  - `switch_parks_and_resumes_conversation` (Claude → Codex → Claude: the third spawn gets the first `resume_ref`);
  - `switch_new_conversation_sends_brief` (the fake agent reads the brief as its first user line);
  - `switch_appends_one_divider`;
  - `switch_restores_model_effort_and_mode_per_agent`;
  - `switch_resume_failure_falls_back_to_brief` (fake agent exits before ready: no brief byte, `ResumeFailed`, ref cleared);
  - `queued_messages_survive_switch`;
  - `switch_never_writes_cli_folders` (the fake agent's config dir is unchanged);
  - `fake_session_switch_agent`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test agent_switch`;
  `npm --prefix ui test -- src/ipc/fake.switch.test.ts`; `npm run check`.
> NOTE (26/11, CEO): red run with `switch_agent` returning an error: eleven Rust tests failed at the switch's `unwrap`
> ("M15-T06: not built yet"); the 64 KiB one passed on that stub, so it now asserts the message, and was red too;
> `fake.switch.test.ts` failed on the missing `sessionSwitchAgent`. Two tests changed after the first green run:
> `switch_never_writes_cli_folders` uses Claude accounts (the fake agent logs `CLAUDE_CONFIG_DIR` first, which the test's
> own environment may export for a Codex start), and the UI test ends the brief's turn before it switches back (a brief
> makes the session work). Added `switch_refuses_a_brief_over_64_kib` (S-SW-4). `SwitchPlan` also carries `from`,
> `from_key` and `remind_on_reset`. `switch_to` refuses again under the lock (state, open ask) and answers `Conflict`
> when the session's agent moved since the plan. One transaction parks the current conversation (left at the divider's
> seq, with the reset time of its limit), points the session at the target (limit, CLI cost counter and context meter
> cleared), stores the `pending` handoff and appends the divider, the session Sleeping; the old generation is muted in
> the same critical section, then ended and waited for before the new one starts under the plan's account
> (`start_locked_with` takes it; the global selection is untouched). Ready: Claude's reply to `initialize` (its commands
> or models), Codex's thread (`SessionStarted`); an `Exited` or `Error` first, a failed spawn or 30 s is a failure. The
> target's parked row stays until ready. A failed resume ends that process, drops the target row's `agent_ref` and puts
> the session back on the conversation it left (pointers, account, limit, launch account), Sleeping, with
> `notice.sw_resume_failed`; its handoff stays `pending` (T07: a pending handoff for an agent that is not the current one
> is never sent). A new conversation that fails before ready is still `Switched`, its error in the transcript and its
> brief `pending`. The brief is written once after ready, as no user message (T07 adds the marks); a blank brief sends
> nothing. The old agent's slash commands and models are cleared. `// T09` marks where the scheduled send is cancelled.
> Known: after a switch to Claude with no brief the session stays Starting until the first message (Claude's own start),
> so the next switch waits for it. Outside the list: `db/sessions.rs` (`encode` is `pub(super)`, like `decode`) and
> `docs/product/TRACEABILITY.md` (S-SW-1, 3, 5, 7, 9, 10). Results: `agent_switch` 12 passed; `--lib` 1678
> passed; 16 other integration files of the chat runtime, accounts and team all passed; clippy (`-p ac-core
> --all-targets`) and fmt clean; UI 277 files, 3375 tests; typecheck clean; traceability 278 covered or accepted.

**Review:** data loss: the parked row is written before the old process ends; one transaction; the old process is gone
before the new one starts.

### Task M15-T07 (R): Delivery at most once

**Files:** `crates/ac-core/src/sessions/runtime_chat/mod.rs` (`deliver_once`, the write hook),
`crates/ac-core/src/agent_switch/service.rs`, `crates/ac-core/src/db/agent_switch.rs`,
`src-tauri/src/commands/agent_switch.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.switch.test.ts`, `crates/ac-core/tests/agent_switch.rs`.

**Depends:** T06. **∥M13/M14:** no (ipc). **Flags:** data loss.

**Interfaces:**
```rust
pub(crate) enum DeliveryItem { Handoff { id: String }, Scheduled { id: String } }
impl ChatRuntime { pub(crate) fn deliver_once(&self, id: &str, item: DeliveryItem, text: &str, attachments: &[String]) -> Result<DeliveryState>; }
handoff_get(handoff_id: String) -> Handoff;
handoff_send(handoff_id: String) -> Handoff;   // pending only
```
- The ARCHITECTURE §15.2 / §17.2 rule: write only after ready; `handed_off` at the first byte; `pending` again only when
  the write failed before any byte; `delivered` on the agent's confirmation; `uncertain` on exit while `handed_off` and
  at start-up (`notice.sw_delivery_uncertain`).

- [ ] **Failing tests** (`// S-SW-8`):
  - `handoff_written_after_agent_ready`;
  - `handoff_marked_at_first_byte`;
  - `handoff_pending_when_spawn_fails_before_write`;
  - `handoff_uncertain_when_process_dies_after_write`;
  - `handoff_never_resent_automatically` (restart with a `handed_off` row: `uncertain`, the fake agent receives nothing);
  - `handoff_send_retries_pending_only` (`handed_off`, `delivered`, `uncertain` refused);
  - `fake_handoff_get_and_send`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test agent_switch -- handoff`;
  `npm --prefix ui test -- src/ipc/fake.switch.test.ts`; `npm run check`.

**Review:** data loss: no path writes a `handed_off` or `uncertain` item again; the mark happens before the second byte.

---

## Phase 3: limits

### Task M15-T08 (R): Limit state, near-limit and actions

**Files:** `crates/ac-core/src/agent_switch/limits.rs`, `crates/ac-core/src/agent_switch/service.rs`,
`crates/ac-core/src/sessions/runtime_chat/mod.rs` (on `LimitReached` and `RateLimit`), `crates/ac-core/src/db/agent_switch.rs`,
`src-tauri/src/commands/agent_switch.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
`ui/src/ipc/fake.limits.test.ts` (new).

**Depends:** T03, T06. **∥M13/M14:** no (ipc).

**Interfaces:**
```rust
pub struct LimitContext { pub other_accounts: Vec<(Account, Option<bool> /* signed in */, Option<f64> /* used % of that window */)>,
  pub catalog: Vec<String> /* the agent's models, catalog order */, pub other_agent_ready: bool }
pub fn limit_actions(hit: &LimitHit, ctx: &LimitContext) -> Vec<LimitAction>;   // S-SW-12 order, only what applies
limit_actions(id: String) -> Option<LimitNotice>;
```
- `LimitReached` writes `sessions.limit_json`; the limit clears when `resets_at` passes (T09's timer) or on a switch.
- `RateLimit` of the session's own process at ≥ 90 % sets `Session.switch.near_limit` (memory only), once per
  `(window, resets_at)`.
- The seed has one session at its limit (`s-limit`) and one near it (`s-near`).

- [ ] **Failing tests** (`// S-SW-11`, `// S-SW-12`, `// S-SW-13`):
  - `limit_sets_session_switch_limit_and_persists`;
  - `limit_cleared_after_reset_or_switch`;
  - `near_limit_at_90_percent_once_per_window`;
  - `limit_actions_order` (table: other signed-in account / none; model-specific / not; other agent ready / not; reset
    known / unknown);
  - `model_action_only_when_model_specific`;
  - `account_action_skips_signed_out_and_exhausted`;
  - `no_action_is_taken_automatically` (after `LimitReached`: no spawn, no switch, no row);
  - `fake_limit_actions` (`ui/src/ipc/fake.limits.test.ts`).
- [ ] **Verify:** `cargo test -p ac-core --all-features -- agent_switch::limits limit_`;
  `npm --prefix ui test -- src/ipc/fake.limits.test.ts`; `npm run check`.

### Task M15-T09 (R): Scheduled send

**Files:** `crates/ac-core/src/agent_switch/schedule.rs`, `crates/ac-core/src/agent_switch/service.rs` (the timer),
`crates/ac-core/src/db/agent_switch.rs`, `crates/ac-core/src/sessions/runtime_chat/mod.rs` (cancel on user send and Sleep),
`crates/ac-core/src/lib.rs` (start-up sweep), `src-tauri/src/commands/agent_switch.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.limits.test.ts`, `crates/ac-core/tests/agent_switch.rs`.

**Depends:** T07, T08. **∥M13/M14:** no (ipc). **Flags:** data loss · money.

**Interfaces:**
```rust
pub fn due(now: DateTime<Utc>, rows: &[ScheduledSend]) -> Vec<String>;   // pure
scheduled_send_create(id: String) -> ScheduledSend;   // the unanswered message (brief::unanswered) at limit.resets_at
scheduled_send_cancel(scheduled_id: String) -> ();
```
- The timer of §17.1 (≤ 60 s sleeps, wall clock). Due → wake the session if it sleeps → wait for the turn boundary →
  `deliver_once(Scheduled)`. A `LimitReached` in that turn shows the notice again and schedules nothing.
- Cancel paths: `scheduled_send_cancel`, `session_send` by the user, a switch (T06's hook), a user Sleep, delete
  (`ON DELETE CASCADE`); each appends `notice.sw_scheduled_cancelled`.
- Start-up: `handed_off` → `uncertain`; `pending` and overdue → sent once with `notice.sw_scheduled_sent_late` (Q4).

- [ ] **Failing tests** (`// S-SW-14`):
  - `wait_schedules_unanswered_message_at_reset`;
  - `wait_refused_without_reset_time`, `wait_refused_when_one_pending`;
  - `scheduled_send_fires_once` (two timer ticks after due: one send);
  - `scheduled_send_wakes_sleeping_session`;
  - `scheduled_send_waits_for_turn_end`;
  - `scheduled_send_cancel`;
  - `user_send_or_switch_cancels_scheduled`;
  - `scheduled_send_survives_restart` (pending, not due: fires at its time after a new `Core`);
  - `overdue_at_start_sent_once`;
  - `restart_with_handed_off_send_is_uncertain_never_resent`;
  - `limit_again_at_reset_does_not_reschedule`;
  - `due_table` (pure);
  - `fake_scheduled_send`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test agent_switch -- scheduled`;
  `cargo test -p ac-core --all-features -- agent_switch::schedule`; `npm --prefix ui test -- src/ipc/fake.limits.test.ts`;
  `npm run check`.

**Review:** data loss and money: one send per row, ever; nothing sent that the user did not schedule; the timer costs
nothing with no rows.

### Task M15-T10 (R): Offer to switch back

**Files:** `crates/ac-core/src/agent_switch/service.rs`, `crates/ac-core/src/db/agent_switch.rs`,
`src-tauri/src/commands/agent_switch.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.limits.test.ts`, `crates/ac-core/tests/agent_switch.rs`.

**Depends:** T09. **∥M13/M14:** no (ipc).

**Interfaces:** `switch_back_dismiss(id: String) -> Session`. The timer sets `sessions.switch_back` when a parked row
with `remind_on_reset = 1` reaches `limited_until`; a switch to that agent or `switch_back_dismiss` clears it.

- [ ] **Failing tests** (`// S-SW-15`):
  - `switch_back_offered_when_reset_passes_and_remind_on`;
  - `switch_back_not_offered_when_remind_off`;
  - `switch_back_dismiss`;
  - `switch_back_offer_survives_restart`;
  - `switch_back_never_switches` (the offer appears; no spawn, no row);
  - `fake_switch_back_dismiss`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test agent_switch -- switch_back`; `npm run check`.

---

## Phase 4: UI (serial)

### Task M15-T11 (U): Agent pill menu, card mark, menus, composer

**Files:** `ui/src/features/switch/AgentMenu.tsx` (new), `ui/src/features/chat/ChatHeader.tsx` (pill always shown for
chat, as a menu button), `ui/src/features/sidebar/SessionCard.tsx` (mark, "hạn mức" badge, menu group),
`ui/src/features/palette/*` (action), `ui/src/features/chat/Composer.tsx` (placeholder), `ui/src/features/switch/switch.css`
(new), `ui/src/i18n/settings/sw11.{vi,en}.ts` (new).

**Depends:** T06. **∥M13/M14:** no.

**Behaviour:** S-SW-2 and the disabled-with-reason items of S-SW-3. "Xem phiếu bàn giao gần nhất" appears once the
transcript has an `AgentSwitched` row with a `handoff_id`. Terminal sessions and team members get no item.

- [ ] **Failing tests:** `AgentMenu.test.tsx`, `SessionCard.agent.test.tsx` (new; `// S-SW-2`, `// S-SW-3`): pill opens
  the menu; item disabled while Working with the reason; card mark only after a switch, with an accessible name; badge
  while limited; palette action; placeholder per agent and while limited.
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch src/features/sidebar src/features/chat`; `npm run check`.

### Task M15-T12 (U): Switch dialog

**Files:** `ui/src/features/switch/SwitchDialog.tsx` (new), `ui/src/i18n/settings/sw12.{vi,en}.ts` (new).

**Depends:** T07, T11. **∥M13/M14:** no.

**Behaviour:** S-SW-4 as in mockup step 2: title, worktree and branch, the brief in an editable box with "≈ n token"
(recomputed as the user types), the mode line of S-SW-10, the remind checkbox when the old agent is limited, Huỷ /
Chuyển sang <agent>. `blocked` shows its reason and disables Chuyển; `NotSignedIn` links to the sign-in entry. Over
64 KiB disables Chuyển with the limit. `ResumeFailed` reopens the dialog with a fresh preview.

- [ ] **Failing tests:** `SwitchDialog.test.tsx` (new; `// S-SW-4`, `// S-SW-10`): sections shown; edited text is what
  `sessionSwitchAgent` receives; empty box allowed; plan → ask line; remind checkbox default on; refusals; no
  `window.confirm`; Esc cancels (IME rule S-GL-10).
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch`; `npm run check`.

### Task M15-T13 (U): Divider and brief viewer

**Files:** `ui/src/features/switch/SwitchDivider.tsx`, `ui/src/features/switch/HandoffViewer.tsx` (new),
`ui/src/features/chat/Transcript.tsx` (renders `agent_switched` and `limit_reached` rows), `ui/src/features/chat/group.ts`,
`ui/src/i18n/settings/sw13.{vi,en}.ts` (new).

**Depends:** T12. **∥M13/M14:** no.

**Behaviour:** S-SW-5 divider ("⇄ 14:21 · Đã chuyển sang Codex · phiếu bàn giao ≈ 1,4k token · xem"); xem opens the
viewer (read-only, Copy). A `pending` handoff shows Gửi lại (`handoffSend`); an `uncertain` one shows "không chắc đã
gửi" with Copy and no resend.

- [ ] **Failing tests:** `SwitchDivider.test.tsx` (new; `// S-SW-5`, `// S-SW-8`): one row per switch; account variant;
  xem opens the viewer; Gửi lại only for pending; uncertain has no send button.
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch src/features/chat`; `npm run check`.

### Task M15-T14 (U): Limit notice and near-limit notice

**Files:** `ui/src/features/switch/LimitNotice.tsx`, `ui/src/features/switch/NearLimitNotice.tsx` (new),
`ui/src/features/chat/ChatView.tsx` (placement), `ui/src/i18n/settings/sw14.{vi,en}.ts` (new).

**Depends:** T08, T13. **∥M13/M14:** no.

**Behaviour:** S-SW-11, S-SW-12 as in mockup step 1: reset time with "còn 2 giờ 12 phút", actions in order from
`limitActions`; account → `sessionSwitchAgent` dialog with that account; model → `sessionSetModelSettings`, then a
"Gửi lại tin nhắn" button; agent → `SwitchDialog`; Chờ → `scheduledSendCreate`. S-SW-13 quiet notice with Chuyển sau lượt
này (arms the dialog for the next turn boundary) and Ẩn.

- [ ] **Failing tests:** `LimitNotice.test.tsx`, `NearLimitNotice.test.tsx` (new; `// S-SW-12`, `// S-SW-13`): order;
  model only when offered; no Chờ without a reset time; nothing is called until a click; near-limit shows once and
  hides; "after this turn" opens the dialog only when the turn ends.
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch`; `npm run check`.

### Task M15-T15 (U): Scheduled send bar and switch-back notice

**Files:** `ui/src/features/switch/ScheduledSendBar.tsx`, `ui/src/features/switch/SwitchBackNotice.tsx` (new),
`ui/src/features/chat/Composer.tsx` (bar above it), `ui/src/i18n/settings/sw15.{vi,en}.ts` (new).

**Depends:** T09, T10, T14. **∥M13/M14:** no.

**Behaviour:** S-SW-14 "Sẽ gửi tiếp lúc 16:30 · Huỷ"; uncertain shows "không chắc đã gửi". S-SW-15 mockup step 4:
"Claude đã có lại hạn mức", the summary line, Chuyển về Claude (dialog) / Ở lại Codex (`switchBackDismiss`); buttons
disabled with the reason while a turn runs.

- [ ] **Failing tests:** `ScheduledSendBar.test.tsx`, `SwitchBackNotice.test.tsx` (new; `// S-SW-14`, `// S-SW-15`).
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch`; `npm run check`.

### Task M15-T16 (U): i18n pass

**Files:** `ui/src/i18n/settings/sw1*.{vi,en}.ts`, `ui/src/features/switch/i18n.sw.test.ts` (new).

**Depends:** T15. **∥M13/M14:** no.

**Behaviour:** wording against the mockup (vi) and its English pair; times dd/MM/yyyy HH:mm or HH:mm and numbers per
S-GL-1 ("1,4k" / "1.4k"); English plural agreement; no raw string in `features/switch/` (grep test); no reference-app name.

- [ ] **Failing tests:** `i18n.sw.test.ts` (new; `// S-SW-16`): both languages have every `sw.*` key; the grep finds no
  JSX text outside `t()`; formats.
- [ ] **Verify:** `npm --prefix ui test -- src/features/switch src/i18n`; `npm run check`.

---

## Phase 5: live and closeout

### Task M15-T17 (L, live): Live switch

**Files:** `crates/ac-core/tests/live_switch.rs` (new, `#[ignore]`, `AC_LIVE=1`), `docs/architecture/PROTOCOLS.md`
("Usage limits": PROVED rows when a real limit line was seen), `fixtures/protocol/limits/` (a real line, if one was seen).

**Depends:** all R tasks. **∥M13/M14:** yes. **Flags:** money (cheap models only).

1. `live_switch_claude_codex_claude` (`// S-SW-16`): a temp git repo; Claude (`AC_LIVE_CLAUDE_MODEL`, default `haiku`)
   writes a file; switch to Codex (`AC_LIVE_CODEX_MODEL`) with the brief; Codex answers a question only the brief
   answers; switch back: Claude resumes its own conversation (it remembers a word told only to it) and gets the "since"
   brief.
2. `live_bad_resume_sends_nothing`: a made-up reference; `ResumeFailed`; no brief byte.
3. A real limit is never provoked. If one occurs during M15 work, record it with `node tools/record-fixture.mjs` and
   replace the synthetic fixture.

- [ ] **Verify:** `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_switch -- --ignored --nocapture` is
  green; paste the pass lines here.

### Task M15-T18 (L): Close the milestone

- [ ] Every S-SW gap line removed or rewritten with a reason; `node scripts/traceability.mjs --check` green.
- [ ] ARCHITECTURE §17 matches what was built; PROTOCOLS "Usage limits" says which rows are still synthetic.
- [ ] ROADMAP ticked.
- [ ] CEO re-runs `npm run check`.

---

## CEO/user decisions 23/11/2026 (Q1–Q8, approved with the defaults in bold; binding)

1. **Q1. Bypass on the old agent: carry it over?** **No: it becomes Ask before changes on the other agent;** the user
   turns Bypass on again with the chip's two presses (S-PM-2). Carrying it over silently would let a new agent edit and
   run without asking from its first turn.
2. **Q2. May a team lead or worker switch?** **No, refused in M15** (`SwitchBlock::TeamMember`). Worker modes derive from
   the lead's agent and mode (S-TEAM-6); S-TEAM-11 already has "Đổi sang Claude/Codex" for a failed worker.
3. **Q3. Does an account switch from the limit notice also change the global selection?** **No: this session only**
   (S-SW-1). New sessions keep the provider's selected account (S-AC-2).
4. **Q4. A scheduled send whose time passed while the app was closed?** **Sent once when the app starts, with a
   Notice** (the user asked for it). Alternative: keep it as "Đã lỡ giờ gửi" with Gửi ngay / Huỷ.
5. **Q5. Which model is "cheaper" for action 2?** **The first model of the agent's own catalog that the limit does not
   cover** (catalog order); the app keeps no price table. Offered only when the CLI names the limited model.
6. **Q6. Brief size and depth?** **Last 4 turns, ≤ 8 000 characters (≈ 2 000 tokens), an edited brief ≤ 64 KiB.**
7. **Q7. What does the scheduled send say?** **The unanswered message, verbatim** (the user approved "queues the
   unanswered message"), not a generic "Continue where you left off."
8. **Q8. A Codex session at its limit?** **Symmetric:** action 1 offers another signed-in Codex account, action 3 is
   "Chuyển sang Claude".
