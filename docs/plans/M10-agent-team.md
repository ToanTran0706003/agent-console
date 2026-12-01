# M10 — Agent team Implementation Plan

A main session (the lead) that hands work to workers and shows them like a team call: the lead in the big tile, workers and
Claude sub-agents as small tiles, one app-wide "Cần bạn" queue.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- A session created with **Agent team** can split work: Claude sub-agents show their live steps; the lead can start
  workers (each its own session, worktree and branch, named by the app), message them, wait for them and stop them.
- The user watches it all in one meeting view and answers every question of every project from one queue.
- A session without a team costs nothing extra (U7).

**Architecture:**
- **Pure decisions**, tested without processes:
  - `permission_risk`, `admit`, `worker_mode`, `worker_branch`, `mcp::handle`, `hooks::map_hook`, `parse_osc7501` (Rust);
  - `buildMembers`, `needsQueue` (TS).
- **One core service, `TeamService`** (`crates/ac-core/src/team/`):
  - owns the loopback HTTP endpoint, started lazily on the first team lead's spawn;
  - holds the per-session tokens, the spawn requests and the admission queue;
  - creates workers through the existing `SessionService::create` and starts them through the existing runtimes
    (`ChatRuntime` / `TerminalRuntime`). Process lifetime is the existing `JobGuard`.
- **Workers are sessions:** `Session.team = Some(TeamRole::Worker { lead_id })` (migration 0017).
  - The UI gets them from `useSessions`. Only the queue and the spawn requests need `team_view`.
- **Team form = lead form:** a chat lead has chat workers, a terminal lead has terminal workers. No per-worker choice.

**Tech stack:** Rust (ac-core, tokio `TcpListener`, hand-written HTTP/1.1 and JSON-RPC, no new crate), Tauri 2, React 19 + TS,
Vitest. Windows `curl.exe` (System32) is the hook transport in terminal form.

**Spec:** `docs/product/SPEC.md` §18 S-TEAM-1..14 (added by T00). Reused: S-CH-7, S-CH-12, S-PM-1..2, S-SV-1..4, S-NT-1, S-SE-13.

**Design sources (approved by the user 19/11):**
- `agent-console-wt/demo-team/docs/design/prototype-workers-NOTES.md`: §3 design, §5 proven spike results;
- `prototype-workers.html`: functions `buildStage`, `buildStrip`, `pick`, `R.tile`, `R.needs`, `R.lim`, `R.stopbtn`;
  classes `.tile`, `.strip`, `.ph`, `.t-ask`, `.needs`, `.needc`, `.subnote`.
- The `demo-team` worktree's uncommitted `fake.ts` (`playTerminalTeam`) is optional prior art, not main.

## Global Constraints

- AGENTS.md applies in full:
  - test first;
  - exact names;
  - ts-rs for every IPC type;
  - FakeApi for every new command in the same task;
  - `t()` with vi + en keys;
  - `ac-core` without tauri;
  - `CREATE_NO_WINDOW`;
  - `PathBuf` only.
- **No new crate.** T00 adds two §1 lines, approved by the CEO on 19/11/2026 (decision D2; the user approved M10 in full):
  - uuid feature `v4`, for tokens; getrandom is already pulled in by `v7`;
  - windows-sys features `Win32_System_SystemInformation` (GlobalMemoryStatusEx) and `Win32_Storage_FileSystem`
    (GetDiskFreeSpaceExW).
- **The agent never names a path, branch, mode or program.** The app derives every worktree path, branch name, temp file
  path and permission mode from its own ids. Agent-supplied text (title, task, message):
  - is length-capped;
  - is slugified before it touches a branch name;
  - is never put on a process command line. Terminal tasks go in by bracketed paste.
- **Workers always get an explicit permission mode** (Claude `--permission-mode`; Codex `approvalPolicy`/sandbox in chat,
  `-a`/`-s` in terminal):
  - never higher than the lead;
  - never `bypass`;
  - terminal workers ignore `agents_launch.*.args` (env is kept).
- **Loopback only:** bind `127.0.0.1:0`. Every request needs `Authorization: Bearer <token>`; the token maps to exactly one
  lead session. Reject a wrong `Host`, any `Origin`, oversize headers or bodies, and non-POST requests.
- No browser `alert`/`confirm`/`prompt` (S-GL-5).
  - Write-capable or bypass choices are red and take two presses (S-PM-2 pattern).
  - Risky permissions (`PendingPermission.risky`) are never answered from a small tile or the queue's `A`: they open the
    session.
- The reference app's name never appears in UI strings, MCP server names or tool descriptions. The MCP server name is `ac_team`.
- Out of scope, do not build: push/PR/CI, a resource manager, ports, listing existing worktrees, depth-2 teams, Codex hooks.
- Traceability (`npm run check` runs `scripts/traceability.mjs --check`):
  - T00 adds every S-TEAM id with an "Accepted gap: planned in M10-Tnn" line;
  - the task whose test names the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:**
  - **R** = Rust worker, **U** = UI worker, **L** = lead/CEO (spikes, live runs, docs).
  - The UI lane is serial: one U task at a time, because `vi.ts`/`en.ts` are shared.
  - R and U tasks of the same wave run in parallel; they are file-disjoint by construction.
  - Two R tasks run in parallel only where the table says so.

## Shared-file owners per wave

| File | W1 | W2 | W3 | W4 | W5 | W6 | W7 |
|---|---|---|---|---|---|---|---|
| `crates/ac-core/src/model.rs` | T02 | T04 | – | – | T16 | – | T23 |
| `crates/ac-core/src/agents/event.rs` | T01 | – | – | – | – | – | – |
| `crates/ac-core/src/lib.rs` | – | T10, T12 (different lines) | – | T14 | – | – | – |
| `ui/src/ipc/{api,tauri,fake,seed}.ts` | T02 (seed, fake fields only) | T04 (seed settings) | – | – | T16 | – | T23 (fake risky) |
| `ui/src/i18n/{vi,en}.ts` | T03 | T05 | T06, then T07, then T08 (serial) | T07/T08 | – | T17, then T18, then T19 | T26 |
| `docs/product/SPEC.md`, `TRACEABILITY.md` | T00 adds; every task removes its own gap line (merge.sh 3-way, regenerate) | | | | | | |

## Waves

| Wave | Rust lane | UI lane | Lead |
|---|---|---|---|
| W0 | – | – | T00 docs |
| W1 | T01 ‖ T02 | T03 | T09 spike S1 ‖ T21 spike S2 (no repo code, can start now) |
| W2 | T04 (after T02) ‖ T10 (after T09) ‖ T12 | T05 (after T01) | – |
| W3 | T11 (after T10), then T13 | T06 (after T02), T07 (after T05, T06), T08 (after T04, T03) | – |
| W4 | T14 (after T11, T12, T13) | (finish T07/T08) | – |
| W5 | T15 (after T14) ‖ T16 (after T14) | – (ipc owned by T16) | – |
| W6 | T20 live (after T15, T16) · T22 (after T21, T14), then T23 | T17, T18, T19 (after T16) | – |
| W7 | T24 (after T22, T13), then T25 · T27 live | T26 (after T17, T23, T24) | T28 closeout |

## Consumed from earlier milestones

| Name | Where | Used for |
|---|---|---|
| `SessionService::create(CreateSessionInput)`, `get`, `list`, `peek`, `append_event`, `set_state_input`, `set_permission_mode`, `check_permission_mode` | `sessions/mod.rs` | workers are sessions |
| `ChatRuntime::send(id, text, attachments, steer)`, `sleep`, `wake`, `answer_permission` (`runtime_chat/asks.rs`) | `sessions/runtime_chat/` | send the task, stop, retry |
| `hooks::spawn::chat_agent(settings, agent, opts, on_inbound)`, `launch_env`, `command_spec` | `sessions/hooks/spawn.rs` | lead/worker args |
| `ClaudeHandle::spawn_with_args`, `CodexHandle::spawn_with_args` (extra args appended after `app-server`) | `agents/` | team args |
| `terminal_command`, `ActivityTracker::on_bytes`, `TerminalRuntime::start` | `sessions/terminal.rs` | terminal form |
| `recover_after_restart` | `sessions/hooks/lifecycle.rs` | U4 |
| `JobGuard` (kill-on-close job) | `proc.rs`, `agents/process.rs`, `pty.rs` | no orphans (proven, NOTES §5 #9) |
| `TaskStarted/TaskProgress/TaskFinished`, `groupTranscript`, `TaskCard` | `event.rs`, `ui/src/features/chat/group.ts`, `TaskCard.tsx` | S-CH-12 cards |
| `PendingPermission`, `SessionPeek`, `peek_from_items` | `model.rs`, `sessions/peek.rs` | queue, tiles |
| `needsYou`, `statusVisual` | `ui/src/features/sidebar/status.ts` | queue, ordering |
| `useHotkey`, `Modal`, `Menu`, `flash`, `renderWithApi`, `FakeApi.emit/calls` | `ui/src/ui/*`, tests | everywhere |
| `names::slugify`, `TerminalSettings.max_terminals` | core | branches, limits |

If code differs from these names, stop and write `> BLOCKED:` (AGENTS.md rule 5).

## Review Focus

1. **Loopback endpoint (security).**
   - Bind address, token entropy (≥ 244 random bits) and constant-time compare.
   - One token = one lead: lead A cannot touch lead B's workers.
   - `Host`/`Origin` checks; size caps; a 401 without a body.
   - Tokens are revoked and temp files deleted on exit and at app start.
   - Tests: T11 `rejects_bad_token_with_401`, `rejects_foreign_host_and_origin`, `binds_loopback_only`;
     T14 `lead_cannot_address_other_leads_worker`.
2. **Permission modes (security).**
   - Workers are never bypass, never higher than the lead.
   - Terminal workers ignore the user's launch args.
   - A worker's mode chip cannot pick bypass.
   - Tests: T13 `worker_mode_table`; T02 `worker_refuses_bypass`; T24 `worker_terminal_ignores_extra_args`.
3. **Agent-controlled text.**
   - It never reaches a command line or a path.
   - Branch names are `team/<lead creature>/<n>-<slug>`.
   - Tests: T13 `worker_branch_is_app_named`; T24 `task_is_pasted_not_passed_as_argument`.
4. **Process lifetime.**
   - Worker processes sit in the existing job.
   - After a restart, workers are not auto-resumed.
   - A worker that finished its task ends its process.
   - Tests: T15 `workers_not_resumed_after_restart`, `finished_worker_process_ends`.
5. **Migration 0017 (DB).**
   - The CHECK constraint is consistent; an old DB migrates; deleting the lead leaves its workers as normal sessions.
   - Tests: T02 `migration_0017_on_db_at_0015`, `deleting_lead_orphans_workers_as_plain_sessions`.
6. **U7 zero overhead.** A non-team session gets no listener, no extra args, no strip and no team polling.
   Tests: T14 `non_team_session_starts_no_listener`; T07 `no_strip_without_team`.
7. **No auto-allow, ever.** Timeouts deny (chat, S-CH-7) or give the prompt back to the terminal (hooks).
   Test: T23 `hook_timeout_returns_empty_reply_not_allow`.

## User cases → acceptance tests

| Case | Tests |
|---|---|
| U1: one project, one team | T14 `create_worker_asks_first_by_default`; T12 `per_session_cap_queues_fifth`; T17 `limit_line_and_stop_all_two_step` |
| U2: one project, several teams | T13 `two_leads_get_distinct_branches`; T12 `fair_queue_skips_capped_lead`; T19 `second_team_in_project_warns` |
| U3: many projects | T12 `global_cap_fifo_across_projects`; T03 `queue_gathers_all_projects`; T19 `worker_rows_collapse_over_three` |
| U4: away, app closed, sleep | T15 `workers_not_resumed_after_restart`, `wait_returns_within_cap`; T14 `stale_team_dirs_removed_at_start`; T17 `stopped_by_app_close_tile_offers_resume` |
| U5: weak laptop, 1366×768 | T12 `low_memory_queues`, `low_disk_queues`; T07 `short_window_uses_chip_strip`; T26 `terminal_tiles_fit_768` |
| U6: quota exhausted | T15 `wait_reports_worker_error`; T17 `failed_worker_card_retry_switch_skip`; T15 `budget_pauses_team_at_100` |
| U7: no team | T14 `non_team_session_starts_no_listener`, `non_team_spawn_args_unchanged`; T07 `no_strip_without_team`; T24 `non_team_terminal_command_unchanged` |

---

### Task M10-T00 (L): Docs. SPEC §18, ARCHITECTURE §12, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (amend §0 line 13; add §18), `docs/architecture/ARCHITECTURE.md` (§1 two lines, new §12),
`docs/plans/ROADMAP.md`, `docs/plans/M10-agent-team.md` (this file), `docs/product/TRACEABILITY.md`.

- [x] Paste the SPEC, ARCHITECTURE and ROADMAP text from the planner report.
- [x] Add one "Accepted gap: planned in M10-Tnn" line per S-TEAM id under "Accepted gaps".
- [x] `node scripts/traceability.mjs` then `npm run check` green. Commit `docs(M10-T00): agent team spec, architecture, plan`.

---

## Phase 1: chat form (proven data)

### Task M10-T01 (R): Keep sub-agent steps (`AgentEvent::TaskStep`)

**Files:** `crates/ac-core/src/agents/event.rs`, `crates/ac-core/src/agents/claude.rs` (the
`"assistant" | "user" if parent_tool_use_id` arm at ~line 196 and its tests), generated `ui/src/bindings/AgentEvent.ts`.

**Interfaces (Produces):**
```rust
/// One step inside a running sub-agent (S-TEAM-2). `task_id` is the parent Agent tool-use id (= TaskStarted.id).
TaskStep { task_id: String, id: String, tool: Option<String>, text: String, ok: Option<bool> },
```
Mapping of frames with a non-empty `parent_tool_use_id` (= `task_id`):

| Frame | Event |
|---|---|
| assistant `tool_use` | `TaskStep { id: tool_use.id, tool: Some(name), text: summary(input), ok: None }`; `summary` = `input.command`, else `input.file_path`, else compact JSON, truncated to 200 chars (the rule of `peek_from_items`) |
| assistant `text` | `TaskStep { id: "<msg id>:<n>", tool: None, text, ok: None }` |
| user `tool_result` | `TaskStep { id: tool_use_id, tool: None, text: first 200 chars of content, ok: Some(!is_error) }` |
| user plain text (the sub-agent's prompt, fixture line 9) | dropped |

Inner `thinking` stays dropped. Nothing else changes: no `ToolStarted` for inner tools.

- [x] **Step 1, failing test** in `claude.rs`:
  ```rust
  // S-TEAM-2
  #[test]
  fn subagent_frames_become_task_steps()
  ```
  - Replay `fixtures/protocol/claude-subagent.jsonl`.
  - Expect exactly `[TaskStep{task_id:"toolu_019uNLTzhE7DrZhsZgQxouHY", id:"toolu_01Wkp5GvJcVGFrfmGPEb34HV", tool:Some("Bash"), text:"ls -la", ok:None}, TaskStep{… id:"toolu_01Wkp5…", tool:None, ok:Some(true), text starts "total 77"}]`.
  - Expect no `UserMessage` for line 9.
  - It fails because the arm drops these frames.
- [x] **Step 2:** a serde round-trip case for `task_step` in `event.rs` tests.
- [x] **Step 3:** implement; `cargo test -p ac-core --all-features export_bindings`.
- [x] **Verify:** `cargo test -p ac-core --all-features subagent_frames_become_task_steps`; `npm run check`.

**Review:** no inner frame leaks into the lead's top-level groups; the 200-char cap holds.

### Task M10-T02 (R): Team role column (migration 0017), team flag on create, worker mode guard, recovery

**Files:**
- `crates/ac-core/src/db/migrations/0017_team.sql` (new);
- `crates/ac-core/src/db/mod.rs`, `crates/ac-core/src/db/sessions.rs`;
- `crates/ac-core/src/model.rs` (`TeamRole`, `Session.team`, `CreateSessionInput.team`);
- `crates/ac-core/src/sessions/mod.rs` (create, `check_permission_mode`);
- `crates/ac-core/src/sessions/hooks/lifecycle.rs`;
- `ui/src/ipc/seed.ts`, `ui/src/ipc/fake.ts` (pass `team` through `sessionCreate`);
- **mechanical**: every Rust `Session { … }` literal gains `team: None`. At c1d944a these are found by `grep "cost_usd: None,"`:
  `agents/codex.rs, cleanup.rs, db/sessions.rs, model.rs, pgclient/run.rs, sessions/{mod,state,terminal}.rs,
  tests/{agent_controls,session_modes,sessions,terminal_runtime}.rs`. Name them in the commit message.

**Interfaces (Produces):**
```sql
-- S-TEAM-1/10: a team lead, or a worker of one; NULL for every other session.
ALTER TABLE sessions ADD COLUMN team_role TEXT CHECK (team_role IN ('lead','worker'));
ALTER TABLE sessions ADD COLUMN team_lead_id TEXT REFERENCES sessions(id) ON DELETE SET NULL;
CREATE INDEX sessions_team_lead ON sessions(team_lead_id) WHERE team_lead_id IS NOT NULL;
```
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "role", rename_all = "snake_case")] #[ts(export)]
pub enum TeamRole { Lead, Worker { lead_id: String } }
// Session:
#[serde(default)] #[ts(optional = nullable)] pub team: Option<TeamRole>,
// CreateSessionInput:
#[serde(default)] #[ts(optional)] pub team: Option<bool>,
```
- **Read:**
  - `('lead', _)` → `Lead`;
  - `('worker', Some(id))` → `Worker{lead_id}`;
  - `('worker', NULL)` (lead deleted) → `None`;
  - NULL → `None`.
- **Create:** `team == Some(true)` with `agent == Blank` → `CoreError::Invalid("a blank terminal cannot lead a team")`.
  Workers are never created through IPC: `TeamRole::Worker` is set only by `TeamService` (T14), through
  `pub(crate) fn SessionService::create_worker(&self, input: CreateSessionInput, lead_id: &str, mode: PermissionMode) -> Result<Session>`.
  Add that fn here; it is `create` plus the role and the mode in one transaction.
- **`check_permission_mode`:** a worker asked for `Bypass` → `CoreError::Invalid("a team worker never runs in bypass")`.
- **`recover_after_restart`:**
  - a worker is never put in the `resume` list;
  - a chat worker in Working/NeedsPermission/Starting → `Sleeping` and appends `AgentEvent::Notice { text: "notice.team_app_closed" }`.

- [x] **Failing tests:**
  - `tests/sessions.rs`:
    - `// S-TEAM-10` `migration_0017_on_db_at_0015` — copy a DB migrated to 0015, open it, every session has `team == None`;
    - `create_team_lead_round_trips`;
    - `blank_cannot_lead_team`;
    - `deleting_lead_orphans_workers_as_plain_sessions`.
  - `tests/session_modes.rs`: `// S-TEAM-6` `worker_refuses_bypass`.
  - `tests/recovery.rs`: `// S-TEAM-10` `workers_not_resumed_after_restart_get_notice`.
  - They fail because there is no column, field or rule.
- [x] Implement; regenerate the bindings; `npm --prefix ui run typecheck`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test sessions --test session_modes --test recovery`; `npm run check`.

**Review:** migration on a real 0015 DB; the CHECK constraint; `ON DELETE SET NULL`; no IPC path can create a worker.

### Task M10-T03 (U): App-wide "Cần bạn" queue on the title bar

Uses only existing APIs (`sessionsList` store, `sessionPeek`, `sessionPermission`).

**Files:** `ui/src/features/needs/needs.ts`, `NeedsQueue.tsx`, `needs.css`, `needs.test.ts`, `NeedsQueue.test.tsx` (new),
`ui/src/app/TitleBar.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`.

**Interfaces:**
```ts
export type NeedItem = { sessionId: string; projectId: string; kind: "permission" | "question" | "error" | "reply" | "spawn"; requestId?: string; risky?: boolean };
export function needsQueue(sessions: Session[], peeks: Record<string, SessionPeek>): NeedItem[] // oldest first; all projects; excludes done
export function NeedsQueue(): JSX.Element // button "✋ Cần bạn · n" (hidden when n = 0) + popover list
```
> Amendment (CEO 19/11 12:25): the queue uses needsYou (sidebar/status.ts) as the one app-wide definition; NeedItem.kind gains "reply" (an unread finished turn).

- **Keys inside the popover** (`useHotkey`, not while typing):
  - `A` allows the current item;
  - `D` denies;
  - `N` goes to the next;
  - `O`/Enter opens the session;
  - Esc closes.
- A question, error or reply item: `A`/`D` do nothing; `O` opens.
- Strings:
  - `needs.button` "Cần bạn · {n}" / "Needs you · {n}";
  - `needs.empty`;
  - `needs.allow`, `needs.deny`, `needs.next`, `needs.open`;
  - `needs.from` "{project} · {session}".

- [x] **Failing tests:**
  - `// S-TEAM-4` `queue_gathers_all_projects` — seed sessions in 3 projects, 3 needing you (including an unread finished turn): count = 3, in order;
  - `a_allows_d_denies_n_next` — `api.calls` shows `sessionPermission('s-perm','req-1',{type:'allow'})`;
  - `letters_typed_elsewhere_do_nothing`;
  - `hidden_when_nothing_needs_you`.
  - They fail because the component does not exist.
- [x] **Verify:** `npm --prefix ui test -- src/features/needs`; `npm run check`.

### Task M10-T04 (R): Team settings, project "ask before worker", `PendingPermission.risky`

**Files:** `crates/ac-core/src/settings_blocks/team.rs` (new), `settings_blocks/mod.rs`, `settings_blocks/project.rs`,
`crates/ac-core/src/model.rs` (`Settings.team`, `SettingsPatch.team`, `PendingPermission.risky`),
`crates/ac-core/src/sessions/peek.rs`, `crates/ac-core/src/diagnostics.rs` (only if its key-list test requires it),
`ui/src/ipc/seed.ts` (settings default).

**Interfaces:**
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[serde(default)] #[ts(export)]
pub struct TeamSettings {
  pub max_workers_per_session: u8, // 4, valid 1..=8
  pub max_workers_global: u8,      // 8, valid 1..=32
  pub min_free_ram_mb: u32,        // 1536, valid 0..=65536
  pub min_free_disk_gb: u32,       // 5, valid 0..=1024
  #[ts(type = "number")] pub token_budget: u64, // 0 = off
}
impl TeamSettings { pub fn validate(&self) -> crate::Result<()> }
// ProjectWorkflow:
pub team_skip_spawn_confirm: bool, // false = ask before each worker (S-TEAM-7)
// PendingPermission:
pub risky: bool,
pub fn permission_risk(tool: &str, input: &serde_json::Value, cwd: &std::path::Path) -> bool
```
`permission_risk` is true when:
- `tool` is `WebFetch` or `WebSearch`; or
- the shell command (`input.command`, a string or an array joined by spaces), case-insensitive, matches
  `\bgit\s+push\b|\b(rm|rmdir|del|erase|rd)\b|Remove-Item|\b(curl|wget|iwr|irm|scp|ssh)\b|Invoke-(WebRequest|RestMethod)|npm\s+publish`; or
- a `Write`/`Edit`/`MultiEdit`/`NotebookEdit` `file_path` is not lexically inside `cwd`: compare components
  case-insensitively, and treat any `..` as outside.

`peek_from_items` fills `risky` with the session's cwd (`SessionService::peek` passes it).

- [x] **Failing tests:**
  - `// S-TEAM-4` `permission_risk_table` — 12 rows: push, rm, `Remove-Item`, curl, WebFetch, a write outside the
    worktree, a write with `..`, a write inside → false, `ls` → false, `git status` → false, `npm test` → false, a
    `C:\W\` vs `c:\w\` case → inside;
  - `team_settings_defaults_and_bounds`;
  - `project_workflow_team_confirm_defaults_to_ask`.
- [x] **Verify:** `cargo test -p ac-core --all-features permission_risk_table team_settings`; `npm run check`.

### Task M10-T05 (U): Live sub-agent steps inside the task card

**Files:** `ui/src/features/chat/group.ts`, `group.test.ts`, `TaskCard.tsx`, `TaskCard.test.tsx`, `chat.css`, i18n vi/en.

**Interfaces:** `TaskBlock` gains `steps: { id: string; tool: string | null; text: string; ok: boolean | null }[]`.
- A step merges by `id`: a later `ok` updates the same row.
- `task_step` items never form top-level blocks.
- A running card shows the last 3 steps; an expanded card shows all.
- `aria-live="polite"` on the newest step line.
- Strings: `task.steps` "{n} bước", `task.readOnly` "Chạy bên trong phiên chính · chỉ xem".

- [x] **Failing tests:**
  - `// S-TEAM-2` `task_steps_stay_inside_their_card` (group.test.ts, from the fixture events);
  - `running_card_shows_last_three_steps`;
  - `failed_step_marked`.
- [x] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`.

### Task M10-T06 (U): "Agent team" in the create dialog

**Files:** `ui/src/features/create/CreateWorktreeDialog.tsx`, `CreateWorktreeDialog.team.test.tsx` (new), `create.css`,
i18n vi/en.

- Under the Agent row: a checkbox **"Nhóm agent"** / **"Agent team"** with the hint
  `create.teamHint` "Phiên này có thể chia việc cho worker và sub-agent. Cả nhóm cùng dạng Chat hoặc Terminal."
- Hidden for Blank Terminal. Sends `team: true` in `sessionCreate`. Not persisted as a default (YAGNI).

- [x] **Failing tests:**
  - `// S-TEAM-1` `team_checkbox_sends_team_true`;
  - `team_hidden_for_blank`;
  - `team_off_sends_no_team` (U7).
- [x] **Verify:** `npm --prefix ui test -- src/features/create`; `npm run check`.

### Task M10-T07 (U): Meeting view (phase 1: lead + sub-agent tiles)

**Files:** `ui/src/features/team/members.ts`, `members.test.ts`, `MeetingView.tsx`, `TeamStrip.tsx`, `TeamTile.tsx`,
`MeetingView.test.tsx`, `team.css` (new), `ui/src/app/App.tsx` (render `MeetingView` around the chat when the current
session has `team?.role === "lead"`, or is a worker), i18n vi/en.

**Interfaces:**
```ts
export type Member = { key: string; kind: "lead" | "subagent" | "worker" | "queued"; label: string; title: string;
  sessionId?: string; taskId?: string; needsYou: boolean; status: "running" | "waiting" | "needs" | "done" | "failed" | "stopped" | "queued" };
export function buildMembers(lead: Session, sessions: Session[], leadItems: TranscriptItem[], view: TeamView | null): Member[]
// order: lead, then needsYou first, then running, then the rest in start order; subagents from TaskBlocks of leadItems
export function MeetingView({ leadId }: { leadId: string }): JSX.Element
```
> Amendment (CEO 19/11 12:00): T07 ships buildMembers(lead, sessions, leadItems); T17 adds the 4th parameter view: TeamView | null once T16's binding is on main.
**Behaviour (prototype `buildStage`/`buildStrip`/`pick`):**
- The big tile is the selected member: the lead's ChatView by default.
  - A sub-agent selected shows its task card steps read-only, with the `.subnote` line "Sub-agent chạy bên trong phiên
    chính: chỉ xem, không nhắn riêng được."
- The strip holds every other member as a small tile: header, badge, last 3 feed lines, time.
  - Click, or keys `1`–`9`, brings a tile up.
  - "‹ Về phiên chính" button, Esc (not in an input) or the lead's tile go back.
- A window under 800 px high turns the strip into chips (number + status dot). Use `matchMedia("(max-height: 799px)")`
  and a CSS rule in `team.css`.
- Empty strip text: `team.empty` "Chưa có worker. Phiên chính sẽ tạo worker và sub-agent khi chia việc."

- [x] **Failing tests:**
  - `// S-TEAM-3` `click_tile_brings_it_up_and_back`;
  - `keys_1_to_9_and_esc`;
  - `needs_you_tile_comes_first`;
  - `// S-TEAM-3` `short_window_uses_chip_strip` (mock `matchMedia`);
  - `// S-TEAM-13` `no_strip_without_team`;
  - `members.test.ts` `build_members_order`.
- [x] **Verify:** `npm --prefix ui test -- src/features/team`; `npm run check`.

### Task M10-T08 (U): The queue respects `risky`

**Files:** `ui/src/features/needs/needs.ts`, `NeedsQueue.tsx`, `NeedsQueue.test.tsx`, i18n vi/en.

- `A` on a risky item opens the session and flashes `needs.riskyOpen`
  "Lệnh này cần mở phiên để xác nhận (ghi ngoài worktree, xoá, push, mạng)".
- In the session, the existing PermissionCard Allow takes two presses when `risky` is true.
  - Add that to `PermissionCard.tsx`, with a test `// S-TEAM-4` `risky_allow_takes_two_presses`.

- [x] **Failing tests:** `// S-TEAM-4` `risky_item_opens_instead_of_allowing`; `risky_allow_takes_two_presses`.
- [x] **Verify:** `npm --prefix ui test -- src/features/needs src/features/chat/PermissionCard.test.tsx`; `npm run check`.

---

## Phase 2: team endpoint, workers, queue, limits

### Task M10-T09 (L, live, ~cents): Spike S1, record the MCP HTTP exchange

**Files:** `fixtures/protocol/team-mcp-claude.http.txt`, `fixtures/protocol/team-mcp-codex.http.txt`,
`docs/architecture/PROTOCOLS.md` (new § "Team MCP over HTTP"). The scratch logging server stays out of the repo.

Runs with the user's normal CLI config and an explicit permission mode (CEO decision D5).

Record, from a logging loopback server answering like the NOTES §5 #3 spike:
- **Claude** `-p` in stream-json chat form with `--mcp-config`;
- **Codex** `app-server` with the three `-c mcp_servers.ac_team.*` keys.

Write down:
1. every method/path/header, including `Accept`, `Mcp-Session-Id`, `MCP-Protocol-Version`;
2. whether either client sends GET (SSE) or DELETE, and what 405 does to it;
3. the protocolVersion asked for;
4. the exact Codex argument position (after `app-server` or before it);
5. Codex `tool_timeout_sec` default behaviour on a 55 s call;
6. Claude's tool timeout on a 55 s call;
7. the tool-name form the agents see (`mcp__ac_team__team_wait`).

- [x] Fixtures committed; the PROTOCOLS § answers points 1–7. T10/T11 read it.

### Task M10-T10 (R): `team::mcp`, the pure JSON-RPC handler and the tool schemas

> Amended 19/11/2026 after spike T09 (CEO approved): `handle()` echoes the request `id` exactly as sent, string or
> number (Claude sends string ids, e.g. for `server/discover`). Claude asks protocolVersion 2025-11-25 and accepts the
> downgrade to one of the listed versions.

**Files:** `crates/ac-core/src/team/mod.rs` (new: `pub mod mcp;` only), `crates/ac-core/src/team/mcp.rs` (new),
`crates/ac-core/src/lib.rs` (`pub mod team;`).

**Interfaces:**
```rust
pub trait TeamOps: Send + Sync {            // implemented by TeamService (T14); sync, run on spawn_blocking
    fn create_worker(&self, lead_id: &str, a: CreateWorkerArgs) -> Result<serde_json::Value>;
    fn send(&self, lead_id: &str, worker: &str, text: &str) -> Result<serde_json::Value>;
    fn wait(&self, lead_id: &str, worker: &str /* "w<n>" | "any" */, timeout_s: u64) -> Result<serde_json::Value>;
    fn status(&self, lead_id: &str) -> Result<serde_json::Value>;
    fn stop(&self, lead_id: &str, worker: &str) -> Result<serde_json::Value>;
}
pub struct CreateWorkerArgs { pub title: String, pub agent: AgentKind, pub task: String, pub edit: bool }
/// `None` = notification (HTTP 202, empty body).
pub fn handle(ops: &dyn TeamOps, lead_id: &str, body: &[u8]) -> Option<Vec<u8>>
pub const SERVER_NAME: &str = "ac_team";
```
**Rules:**
- `initialize` echoes the client's protocolVersion when it is in `["2025-06-18","2025-03-26","2024-11-05"]`, else the
  first; `capabilities:{tools:{}}`; `serverInfo:{name:"ac_team",version:<crate version>}`.
- `notifications/*` → `None`.
- `ping` → `{}`.
- `server/discover` and anything unknown → error -32601.
- A batch array → -32600.
- Bad JSON → -32700.
- `tools/list` gives the 5 tools with JSON schemas:
  - `title` ≤ 60 chars;
  - `task` ≤ 20000;
  - `text` ≤ 20000;
  - `agent` enum `claude|codex`;
  - `timeout_s` integer 1..=50, default 50.
- `tools/call`:
  - validates and caps;
  - calls `ops`;
  - returns `{content:[{type:"text",text:<compact json>}],isError:false}`;
  - turns an op error into `isError:true` with the message.
- Descriptions are plain English and never mention the reference app.

- [x] **Failing tests:**
  - `// S-TEAM-5` `initialize_list_call_round_trip` (from the T09 fixture requests);
  - `discover_is_method_not_found`;
  - `notification_has_no_body`;
  - `oversize_task_rejected`;
  - `unknown_agent_rejected`;
  - `op_error_is_tool_error`.
- [x] **Verify:** `cargo test -p ac-core --all-features team::mcp`; `npm run check`.

### Task M10-T11 (R): `team::http`, the loopback endpoint and tokens (security)

> Amended 19/11/2026 (CEO, security review): tokens carry the lead flag; /mcp refuses non-lead tokens (403); per-session in-flight cap 16; a client disconnect frees its slot at once; Host must be 127.0.0.1:<port> only; at most 64 running handlers (503), a handler keeps its slot until it returns.

> Amended 19/11/2026 after spike T09 (CEO approved): never validate or require `MCP-Protocol-Version`; never issue an
> `Mcp-Session-Id` (Codex only sends GET/DELETE when one is issued); Claude sends one GET /mcp, which gets 405 and is
> not retried; tolerate a client closing the connection during a long-poll (no panic, no leaked slot); requests carry
> Content-Length (no chunked bodies seen).

**Files:** `crates/ac-core/src/team/http.rs` (new), `crates/ac-core/src/team/mod.rs` (`pub mod http;`),
`crates/ac-core/Cargo.toml` (uuid `features = ["v7","v4"]`; needs the §1 line from T00).

**Interfaces:**
```rust
pub enum Route { Mcp, Hook, Notify }
pub type Handler = Arc<dyn Fn(Route, &str /*lead or worker session id*/, Vec<u8>) -> HttpReply + Send + Sync>;
pub struct HttpReply { pub status: u16, pub body: Vec<u8> }
pub struct Tokens { /* token -> (session id, is_lead) */ }
impl Tokens { pub fn issue(&self, session_id: &str, lead: bool) -> String /* 64 hex: two uuid v4 simple */; pub fn revoke(&self, session_id: &str); pub fn resolve(&self, header: Option<&str>) -> Option<(String, bool)> /* constant-time */ }
pub struct LoopbackServer { pub port: u16 }
impl LoopbackServer { pub fn start(rt: &tokio::runtime::Handle, tokens: Arc<Tokens>, handler: Handler) -> Result<LoopbackServer> }
```
**HTTP contract:**
- Bind `127.0.0.1:0`. Each connection handles one request, then `Connection: close`.
- Header block ≤ 16 KiB (431); body ≤ 1 MiB (413); 10 s read timeout for head and body.
- At most 64 open connections and 16 in-flight requests per authenticated session (empty 503); permits are released as soon as the connection task ends, including on client disconnect while its blocking handler continues.
- `Host` must be `127.0.0.1:<port>`, and any `Origin` header is refused (403).
- Bad or missing bearer → 401 with an empty body.
- POST `/mcp` | `/hook` | `/notify` → handler, run in `spawn_blocking` with no timeout after the body (long-poll up to 600 s).
  `/mcp` requires a lead token (empty 403 otherwise); `/hook/<sid>` and `/notify/<sid>` accept either role only for the token's session id.
  Other methods on these paths → 405 with `Allow: POST`; other paths → 404.
- MCP replies use `Content-Type: application/json`; `None` → 202.
- Errors never echo the request or the token.

- [x] **Failing tests** (tokio, real socket):
  - `// S-TEAM-5` `rejects_bad_token_with_401`;
  - `binds_loopback_only` (`local_addr().ip().is_loopback()`);
  - `rejects_foreign_host_and_origin`;
  - `body_over_limit_413`;
  - `get_is_405`;
  - `token_is_64_hex_and_unique` (1000 issues, no duplicate);
  - `revoked_token_401`.
- [x] **Verify:** `cargo test -p ac-core --all-features team::http`; `npm run check`.

**Security review required before merge.**

### Task M10-T12 (R): Admission and machine probes

**Files:** `crates/ac-core/src/admit.rs` (new), `crates/ac-core/src/lib.rs` (`pub mod admit;`),
`crates/ac-core/Cargo.toml` (windows-sys features `Win32_System_SystemInformation`, `Win32_Storage_FileSystem`; needs the
§1 line from T00).

**Interfaces:**
```rust
pub struct Load { pub running_global: u32, pub running_for_lead: u32, pub terminals_open: u32, pub free_ram_mb: Option<u64>, pub free_disk_gb: Option<u64> }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)] #[serde(rename_all = "snake_case")] #[ts(export)]
pub enum QueueReason { SessionLimit, GlobalLimit, TerminalLimit, LowMemory, LowDisk }
pub enum Admission { Start, Queue(QueueReason) }
pub fn admit(load: &Load, s: &TeamSettings, max_terminals: u16, terminal: bool) -> Admission
/// FIFO, but an entry whose lead is at its cap does not block later entries of other leads.
pub fn next_admissible<'a, T>(queue: &'a [T], lead_of: impl Fn(&T) -> &str, running_for: impl Fn(&str) -> u32, cap: u32) -> Option<usize>
pub fn free_ram_mb() -> Option<u64>          // GlobalMemoryStatusEx; None off Windows
pub fn free_disk_gb(path: &Path) -> Option<u64> // GetDiskFreeSpaceExW
```
`None` probes never block. A threshold of 0 = off.

- [x] **Failing tests:**
  - `// S-TEAM-8` `per_session_cap_queues_fifth`;
  - `global_cap_fifo_across_projects`;
  - `fair_queue_skips_capped_lead`;
  - `low_memory_queues`;
  - `low_disk_queues`;
  - `terminal_counts_toward_max_terminals`;
  - `probes_return_some_on_windows` (`#[cfg(windows)]`).
- [x] **Verify:** `cargo test -p ac-core --all-features admit`; `npm run check`.

### Task M10-T13 (R): `team::launch`, pure launch rules

> Amended 19/11/2026 (CEO): a worker never asks less than its lead; a Codex may-edit worker gets Accept edits only under a Codex Accept-edits lead or a Bypass lead, else Ask.

> Amended 19/11/2026 after spike T09 (CEO approved): `claude_lead_args` =
> `["--mcp-config", <mcp_config>, "--allowedTools", "mcp__ac_team"]` (without it every team call raises a can_use_tool
> ask on top of the app's spawn confirmation; S-TEAM-7 stays the real gate). `tool_timeout_sec=120` is kept only as a
> pin (Codex's default did not fail at 55/70/130 s). `auth.txt` is read by neither CLI; only the terminal-form curl
> hooks use it. Do NOT set `MCP_TOOL_TIMEOUT` (it would change the user's other MCP servers); Claude's MCP tool timeout
> is 60 s, so `team_wait` stays capped at 50 s. Tool descriptions and the lead's prompt should name the tools (Claude
> often defers MCP tools behind ToolSearch).

**Files:** `crates/ac-core/src/team/launch.rs` (new), `crates/ac-core/src/team/mod.rs` (`pub mod launch;`).

**Interfaces:**
```rust
pub fn worker_mode(lead: PermissionMode, lead_agent: AgentKind, agent: AgentKind, edit: bool) -> PermissionMode
//   edit=false: Claude -> Plan, Codex -> Ask
//   edit=true (lead mode, lead agent -> Claude worker, Codex worker):
//     Ask,         Claude -> Ask,         Ask
//     Ask,         Codex  -> Ask,         Ask
//     AcceptEdits, Claude -> AcceptEdits, Ask
//     AcceptEdits, Codex  -> AcceptEdits, AcceptEdits
//     Plan,        Claude -> Plan,        Ask
//     Plan,        Codex  -> Plan,        Ask
//     Bypass,      Claude -> AcceptEdits, AcceptEdits
//     Bypass,      Codex  -> AcceptEdits, AcceptEdits
//   Blank worker -> Ask; never returns Bypass (CEO decision D1).
pub fn worker_branch(lead_creature: &str, n: u32, title: &str) -> String // "team/<slugify(lead_creature)>/<n>-<slugify(title) or "worker">", slug ≤ 40
pub fn worker_name(lead_creature: &str, n: u32) -> String                 // "<lead_creature>-w<n>" (worktree folder via SessionService)
pub struct TeamEndpoint { pub port: u16, pub token: String, pub dir: PathBuf } // dir = <data_dir>/team/<session_id>
pub fn write_files(ep: &TeamEndpoint) -> Result<TeamFiles>               // mcp.json + auth.txt ("Authorization: Bearer <t>")
pub struct TeamFiles { pub mcp_config: PathBuf, pub auth_header: PathBuf }
pub fn claude_lead_args(f: &TeamFiles) -> Vec<String>                     // ["--mcp-config", <mcp_config>, "--allowedTools", "mcp__ac_team"]  (no --strict-mcp-config; --allowedTools per T09)
pub fn codex_lead_args(port: u16) -> Vec<String>                          // -c mcp_servers.ac_team.url="http://127.0.0.1:<port>/mcp"
                                                                          // -c mcp_servers.ac_team.bearer_token_env_var="AC_TEAM_TOKEN"
                                                                          // -c mcp_servers.ac_team.default_tools_approval_mode="approve"
                                                                          // -c mcp_servers.ac_team.tool_timeout_sec=120  (per T09)
pub fn codex_lead_env(token: &str) -> Vec<(String, String)>               // [("AC_TEAM_TOKEN", token)]
pub fn remove_dir(dir: &Path); pub fn remove_stale(data_dir: &Path)       // delete <data_dir>/team/* at start
```
`mcp.json` = `{"mcpServers":{"ac_team":{"type":"http","url":"http://127.0.0.1:<port>/mcp","headers":{"Authorization":"Bearer <t>"}}}}`.

- [x] **Failing tests:**
  - `// S-TEAM-6` `worker_mode_table` (all 4 lead modes × 2 lead agents × 2 worker agents × 2 edit values = 32 combinations; never Bypass; Blank worker -> Ask);
  - `worker_branch_is_app_named` (title `"../../x; rm -rf"` gives `team/coral/2-x-rm-rf`);
  - `two_leads_get_distinct_branches`;
  - `mcp_config_shape`;
  - `codex_args_exact`;
  - `stale_dirs_removed`.
- [x] **Verify:** `cargo test -p ac-core --all-features team::launch`; `npm run check`.

### Task M10-T14 (R): `TeamService` core: lead launch (chat), spawn requests, queue, create, stop

**Files:**
- `crates/ac-core/src/team/mod.rs` (the service);
- `crates/ac-core/src/lib.rs` (`Core.team: Arc<TeamService>`, wiring, `remove_stale` at open);
- `crates/ac-core/src/events.rs` (`CoreEvent::TeamChanged(TeamView)`);
- `crates/ac-core/src/sessions/runtime_chat/mod.rs` (lead launch before `chat_agent`; `OnceLock<Weak<TeamService>>` setter);
- `crates/ac-core/src/sessions/hooks/spawn.rs` (`chat_agent` gains `team_args: Vec<String>`);
- `src-tauri/src/bridge.rs` (emit `team-changed`; also add an arm to `src-tauri/src/notify.rs`'s `emit` match if it is
  exhaustive: verify);
- `crates/ac-core/tests/team_service.rs` (new).

**Interfaces:**
```rust
#[derive(TS)] pub struct QueuedWorker { pub queue_id: String, pub lead_id: String, pub handle: String /* "w3" */, pub title: String, pub agent: AgentKind, pub edit: bool, pub position: u32, pub reason: QueueReason }
#[derive(TS)] pub struct SpawnRequest { pub request_id: String, pub lead_id: String, pub title: String, pub agent: AgentKind, pub edit: bool, pub task: String }
#[derive(TS)] pub struct TeamView { pub lead_id: String, pub queued: Vec<QueuedWorker>, pub spawn_requests: Vec<SpawnRequest>, pub running: u32, pub per_session_limit: u32, #[ts(type="number")] pub tokens_used: u64, #[ts(type="number")] pub token_budget: u64, pub paused: bool }
impl TeamService {
  pub fn is_listening(&self) -> bool;
  pub fn lead_launch(&self, lead: &Session) -> Result<(Vec<String>, Vec<(String, String)>)>; // starts the server lazily, issues the token, writes files
  pub fn lead_exited(&self, lead_id: &str);                       // revoke, remove_dir, deny pending requests
  pub fn view(&self, lead_id: &str) -> Result<TeamView>;
  pub fn requests(&self) -> Vec<SpawnRequest>;
  pub fn answer_spawn(&self, request_id: &str, allow: bool) -> Result<()>;
  pub fn stop_all(&self, lead_id: &str) -> Result<u32>;
  pub fn tick(&self) -> Result<()>;                              // drain the queue; called every 5 s from the core runtime while any team exists
}
impl TeamOps for TeamService { /* create_worker, stop here; send/wait/status in T15 (return "not yet" errors until then) */ }
```
**Flow of `create_worker`:**
1. **Confirm.** Unless `project.config.workflow.team_skip_spawn_confirm`, add a `SpawnRequest`, emit `TeamChanged`, and block
   the MCP call (≤ 10 min, then deny) until `answer_spawn`. Deny → tool error "denied by the user".
2. **Admit** (T12). `Queue` → a `QueuedWorker`, reply `{"worker":"w<n>","status":"queued","position":p}`.
3. **Start:**
   - `SessionService::create_worker` with:
     - the lead's project and repo;
     - `base_ref` = the lead's branch;
     - `branch: worker_branch(..)`;
     - `name: worker_name(..)`;
     - `agent`, `mode: lead.mode`;
     - mode = `worker_mode(..)`.
   - A chat worker: `ChatRuntime::send(id, task, vec![], false)`. Terminal form: T24.
   - Reply `{"worker":"w<n>","status":"started"}`.
   - Handles `w<n>` are per lead; they resolve only among that lead's workers.

Workers get no team args. A non-team session never calls `lead_launch`.

**Review round 1 (security and code review of T14):** per lead at most 8 calls waiting, 32 queued workers and 64
remembered calls; after the user denies a request the lead is denied without a question for 30 s; `QueuedWorker.reason`
is refreshed for every entry on every tick; the title and task lose control and bidi-override characters before the user
reads them and the worker gets them; the project's `.mcp.json` check names like Claude does and fails closed. New
notice keys (the UI lead writes the strings): `notice.team_worker_start_failed|<handle>` (a Notice in the lead's
transcript; the part after `|` is the `{handle}` parameter) and `notice.team_mcp_name_taken` (the lead's start Error).

**Review round 2:** a project's `.mcp.json` that is there but cannot be read, is too big or is not JSON refuses the lead
too (new notice key `notice.team_mcp_unreadable`, the lead's start Error; the UI lead writes the string), and so does a
server whose name Claude turns into `ac_team` or `ac_team_<anything>` (`notice.team_mcp_name_taken`). A `.mcp.json` that
is there but is not a regular file (a folder, a pipe, a device) is refused as unreadable before it is opened. A lead whose
queue is full is refused before the user is asked. The title and task also lose zero-width, direction, joining and
invisible-operator marks, the byte-order mark, tags and variation selectors; a title turns a break or tab into a space.
They lose the rest of the default-ignorable characters too: the soft hyphen, the combining grapheme joiner, the Hangul,
Khmer and braille fillers and blanks, the Mongolian variation selectors, the interlinear annotation marks, and the whole
tag block U+E0000 to U+E0FFF. Of the 64 remembered calls a failed one is forgotten first, then the one that ended
earliest.

- [x] **Failing tests** (`tests/team_service.rs`, fake agents via `test_programs`):
  - `// S-TEAM-13` `non_team_session_starts_no_listener`;
  - `non_team_spawn_args_unchanged`;
  - `// S-TEAM-7` `create_worker_asks_first_by_default`;
  - `skip_confirm_starts_directly`;
  - `// S-TEAM-5` `lead_cannot_address_other_leads_worker`;
  - `worker_gets_explicit_mode_and_no_team_args`;
  - `queued_worker_starts_when_slot_frees`;
  - `// S-TEAM-10` `stale_team_dirs_removed_at_start`;
  - `lead_exit_revokes_token`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test team_service`; `npm run check`.

**Review:** security (token↔lead binding), process lifetime, no IPC-created worker.

### Task M10-T15 (R): `team_send` / `team_wait` / `team_status` / `team_stop`, budget, restart, finished worker

**Files:** `crates/ac-core/src/team/mod.rs`, `crates/ac-core/src/team/wait.rs` (new, pure: `fn wait_result(session: &Session, peek: &SessionPeek) -> Option<serde_json::Value>`),
`crates/ac-core/tests/team_service.rs`.

**Rules:**
- **`wait`** polls the workers' `Session.state` every 500 ms, up to `min(timeout_s, 50)`. It returns the first worker in
  `waiting_input|done|error|needs_permission|sleeping` as
  `{"worker","state":"done"|"error"|"needs_you"|"stopped","last_message","error"}`, else
  `{"state":"running","workers":[…]}`.
  - Ponytail: polling has a 50 s ceiling; switch to a notify when many leads wait.
- **`send`** → `ChatRuntime::send`, which may queue: `{"status":"sent"|"queued"}`.
- **`status`** → every worker: handle, title, agent, state, last line; plus the queued ones.
- **`stop`** → sleep the worker.
- **A worker that finished a turn** after delivering its task, and has no queued message, goes to sleep after 60 s idle.
  The process ends; the history stays; the tile is dimmed.
- **Budget:** `tokens_used` = the sum of `TurnCompleted.input_tokens + output_tokens` of the lead and its workers since team
  start.
  - At ≥ 80%: a lead Notice `notice.team_budget_80`.
  - At ≥ 100%: `paused = true`, sleep every worker, Notice `notice.team_budget_paused`.
  - `create_worker` fails "team paused: budget reached" until the user raises the budget.
  - `token_budget == 0` → off.
- **Restart:** workers already became Sleeping with `notice.team_app_closed` (T02). `status` reports them `"stopped"`.

**Review round 1 (CEO rulings R1-R5, then the reviewer's list):**
- **R1** `team_send` to a worker the app put to sleep for lack of work (`ChatRuntime::idle_slept`, set by
  `SessionRuntime::sleep_if`) wakes it through the same admission as a new worker (its lead's cap, the app's cap, memory,
  disk, the budget); a refusal is a tool error with the reason ("worker w1 is stopped and cannot start now: …"). A worker
  its user stopped, the lead stopped (`team_stop`), the budget pause slept or "stop the whole team" stopped stays
  stopped ("worker w1 is stopped"). The decision is taken inside `ChatRuntime::send_gated`, under the session's
  operation lock, so a stop cannot fall between the check and the start; the place is held until the agent runs.
  A task handed to a new worker uses the same gate and never starts an agent.
- **R2** `team_wait` for `any` tells each piece of news once per lead: a worker is news when its word changed or it has a
  newer turn, error or question than the last one told (`Told`); when nothing is new the call blocks until news or the
  cap, and then answers `{"state":"running","workers":[…]}` (every worker with its word, even when all are done). By name
  it answers every time. What was told is forgotten when the lead's agent ends or is replaced (`State::clear_lead`) and
  when the session is deleted (`State::forget_gone`, run by the tick).
- **R3** a worker in error ends its process after the idle time like a finished one, and keeps its state and its error.
- **R4** the budget pause puts the running workers to sleep once, at the step to 100% (told and remembered only after
  every worker slept; a failure is tried again at the next tick, one team's failure does not skip the others). A worker
  its user wakes while the team is paused keeps running; the app itself starts and wakes nothing, and sends nothing
  (`team_send` refuses with "team paused: budget reached").
- **R5** a worker the app put to sleep for lack of work reads `done` (not `stopped`) in `team_wait` and `team_status`, and
  going to sleep is not news.
- **Limits:** 4 `team_wait` calls of a lead block at once ("too many team_wait calls at once", held until the thread that
  serves the call ends, separate from the 8 waiting requests); a worker has at most 20 messages waiting ("worker w1
  already has 20 messages waiting").
- **Stop vs. start:** "stop the whole team" and the end or replacement of the lead's agent start a new generation of the
  team (`Ledger::generation`); a worker admitted under an earlier one never starts (`Conflict "the team was stopped"`, no
  notice), checked again by `SessionService::create_worker_if` in the last moment before the agent starts.
- **Idle sleep** looks at the session again under the runtime's lock (`updated_at` as measured, state, no message waiting);
  one worker or one team that fails does not keep the others from it.
- **tokens_used** reads one row of each session's transcript and the session list per call (measured, debug build, 9
  sessions of 1000 rows: 2.2 ms per call, 0.2 ms per session; `view` 3.3 ms; the first count of 8 000 rows 65 ms): no cache.

- [x] **Failing tests:**
  - `// S-TEAM-11` `wait_reports_worker_error`;
  - `wait_returns_within_cap` (51 s request → returns by 50 s with "running");
  - `send_to_unknown_handle_errors`;
  - `// S-TEAM-9` `finished_worker_process_ends`;
  - `// S-TEAM-11` `budget_pauses_team_at_100`;
  - `// S-TEAM-10` `status_after_restart_reports_stopped`.
  - Review round 1: `send_wakes_a_worker_the_app_put_to_sleep`,
    `a_worker_the_app_put_to_sleep_still_reads_done_and_is_not_news`,
    `a_message_does_not_wake_a_sleeping_worker_past_the_leads_cap` (`…_past_the_apps_cap`, `…_while_the_team_is_paused`),
    `a_paused_team_sends_nothing_even_to_a_running_worker`, `a_worker_stopped_on_purpose_is_not_woken_by_a_message`,
    `wait_for_any_worker_never_reports_the_same_news_twice`, `a_new_lead_agent_is_told_again_what_the_old_one_was_told`,
    `an_error_worker_ends_its_process_and_keeps_its_card_and_its_error`,
    `a_worker_the_user_woke_while_the_team_is_paused_is_left_running`, `a_lead_has_at_most_four_waits_at_a_time`,
    `a_worker_has_at_most_twenty_messages_waiting`, `stop_all_between_the_allow_and_the_spawn_starts_nothing`,
    `stop_all_after_a_queued_worker_was_picked_and_before_it_spawns_starts_nothing`,
    `a_message_whose_gate_refuses_never_starts_a_sleeping_agent`; unit: `a_job_that_began_before_the_team_was_stopped_starts_nothing`,
    `a_worker_that_changed_after_its_idle_time_was_measured_is_not_put_to_sleep`,
    `clearing_a_lead_and_deleting_sessions_release_what_the_service_remembered`,
    `the_tick_lets_go_of_what_it_remembered_about_a_deleted_session`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test team_service`; `npm run check`.

### Task M10-T16 (R + ipc): Team commands, event, FakeApi

**Files:** `src-tauri/src/commands/team.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts` (one team lead with 2 workers,
1 queued, 1 spawn request), `ui/src/ipc/fake.team.test.ts` (new), `crates/ac-core/src/team/mod.rs` (`retry`).

**Interfaces:**

| Command | Args | Returns |
|---|---|---|
| `team_view` | `lead_id` | `TeamView` |
| `team_requests` | – | `Vec<SpawnRequest>` |
| `team_spawn_answer` | `request_id, allow: bool` | `()` |
| `team_stop_all` | `lead_id` | `u32` |
| `team_worker_retry` | `worker_id, agent: Option<AgentKind>` | `Session` |

- `None` agent = wake the worker and send "Continue the task where you stopped.".
- `Some(other)` = sleep it and create a replacement worker with the same task and the other agent.

Event `team-changed: TeamView`. TS:
- `teamView(leadId)`, `teamRequests()`, `teamSpawnAnswer(requestId, allow)`, `teamStopAll(leadId)`,
  `teamWorkerRetry(workerId, agent | null)`;
- `"team-changed": TeamView` in the events map.

- [x] **Failing tests:**
  - `fake.team.test.ts`: `spawn_answer_moves_request_to_worker`, `stop_all_counts`, `retry_with_other_agent_replaces_worker`;
  - Rust `retry_switches_agent`.
- [x] **Verify:** `npm --prefix ui test -- src/ipc/fake.team.test.ts`; `cargo test -p ac-core --all-features retry_switches_agent`; `npm run check`.

### Task M10-T17 (U): Meeting view with workers (chat form)

> Amendment (CEO 19/11 12:00): add view: TeamView | null to buildMembers here (queued members).

**Files:** `ui/src/features/team/members.ts`, `MeetingView.tsx`, `TeamTile.tsx`, `TeamHeader.tsx` (new), `team.css`,
`MeetingView.workers.test.tsx` (new), `ui/src/state/team.ts` (new zustand `useTeam`, fed by `team-changed`),
`ui/src/state/wire.ts` (one `api.on("team-changed")` line), i18n vi/en.

- **Header on the lead's big tile:**
  - `team.limit` "{running}/{limit} worker · token {pct}%" (no pct when the budget is off);
  - **"Dừng cả nhóm"** red, two presses (`team.stopArm` "Bấm lần nữa để dừng"), then `teamStopAll`.
- **Worker selected:** its own ChatView with composer placeholder "Nhắn riêng cho Worker n…", and "‹ Về phiên chính".
- **Tiles:**
  - Queued: "Đang xếp hàng (thứ {n})", plus a reason line per `QueueReason`.
  - Failed: decision card with **Chạy lại** (`teamWorkerRetry(id,null)`), **Đổi sang Claude/Codex**
    (`teamWorkerRetry(id, other)`) and **Bỏ qua** (sleep the worker, hide the card).
  - Sleeping with a last notice `notice.team_app_closed`: "Đã dừng vì app tắt" + **Chạy tiếp**.
  - Done: dimmed.
- **Permission on a worker tile:** Allow/Deny inline only when `!risky`; otherwise "Mở để xác nhận".

- [x] **Failing tests:**
  - `// S-TEAM-9` `limit_line_and_stop_all_two_step`;
  - `// S-TEAM-11` `failed_worker_card_retry_switch_skip`;
  - `// S-TEAM-10` `stopped_by_app_close_tile_offers_resume`;
  - `queued_tile_shows_position`;
  - `risky_tile_has_no_allow`.
- [x] **Verify:** `npm --prefix ui test -- src/features/team`; `npm run check`.

### Task M10-T18 (U): Spawn requests in the queue; stopping the lead

**Files:** `ui/src/features/needs/needs.ts`, `NeedsQueue.tsx`, `NeedsQueue.test.tsx`, `ui/src/features/team/StopLeadDialog.tsx` (new),
`ui/src/features/sidebar/SessionMenu.tsx` (route Sleep/Stop of a lead with running workers through the dialog),
`ui/src/features/chat/ChatHeader.tsx` (same for its stop control), i18n vi/en.

- **Spawn item:** "Tạo {title} ({agent}, {edit ? "được sửa, worktree mới" : "chỉ đọc"})?" with **Cho phép / Từ chối**.
  - An edit worker's Allow is red and takes two presses.
  - `A` on an edit item does what the first press does (arms it).
- **StopLeadDialog** (`Modal`): "Dừng luôn {n} worker?", default **Có** (stops all, then the lead), **Không** (lead only),
  Esc cancels.

- [x] **Failing tests:**
  - `// S-TEAM-7` `spawn_request_in_queue_edit_two_press`;
  - `// S-TEAM-9` `stopping_lead_asks_to_stop_workers_default_yes`;
  - `no_dialog_when_no_running_workers`.
- [x] **Verify:** `npm --prefix ui test -- src/features/needs src/features/team`; `npm run check`.

### Task M10-T19 (U): Sidebar, Split view, second-team warning

**Files:** `ui/src/features/sidebar/Sidebar.tsx`, `SessionCard.tsx`, `Sidebar.team.test.tsx` (new),
`ui/src/features/grid/GridPane.tsx`, `ui/src/features/create/CreateWorktreeDialog.tsx`, i18n vi/en.

- The lead card shows "{n} worker · {m} cần bạn".
- Worker cards sit indented under their lead and fold into "+{k} worker" past 3, or when the project is collapsed.
- A Split view pane of a lead shows the same counts.
- Create dialog, team on, the project already has a running team: `create.otherTeam` "Dự án này đang có 1 nhóm khác chạy".

- [x] **Failing tests:**
  - `// S-TEAM-14` `lead_card_counts`;
  - `worker_rows_collapse_over_three`;
  - `split_pane_counts`;
  - `second_team_in_project_warns`.
- [x] **Verify:** `npm --prefix ui test -- src/features/sidebar src/features/grid src/features/create`; `npm run check`.

### Task M10-T20 (L/R, live, costs tokens): Live chat team

**Files:** `crates/ac-core/tests/live_team.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`).

Runs with the user's normal CLI config and an explicit permission mode (CEO decision D5).

1. A Claude lead (haiku) with skip-confirm creates a Codex worker with a trivial task.
2. `team_wait` returns `done` with a last message.
3. The worker's spawn args carry an explicit mode.
4. A wrong token gets 401.
5. Repeat with a Codex lead.

- [x] **Verify:** `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_team -- --ignored --nocapture`.
  Paste the cost and the pass lines into the task.

  Run of 19/11/2026 (23:39, 4 live tests passed in 78 s): `claude 2.1.328` (haiku) and `codex-cli 0.166.0` (gpt-6-luna), the
  user's normal config and login, an explicit mode (Ask) for every lead. Every Codex process went through a batch file
  that adds `-c windows.sandbox="unelevated"` (the chat runtime gives a chat session no launch arguments from Settings, so
  the program it starts is the only place the flag can go); the wrapper is proved first, without Codex, by
  `the_codex_wrapper_adds_the_unelevated_flag_and_keeps_every_other_argument`. Case 5 is a Codex lead that creates a
  Claude worker, so that both pairings ran. The Codex adapter does not map MCP tool calls, so a Codex lead's calls are
  not in its transcript: for it the proof is the worker it made, the endpoint's own answer to `team_wait`, and its last line.
  The two `suspicion_*` tests report, they do not assert.

  ```text
live_team: cases 1-4 (4) PASS: a wrong token, no token and a token of the wrong shape get 401 with an empty body; the lead's own token gets 200
live_team: cases 1-4 observed: the lead's tool calls ["mcp__ac_team__team_create_worker:Some(true):{\"agent\":\"codex\",\"edit\":false,\"task\":\"Reply with the single word done and nothing else. Do not use any tool.\",\"title\":\"Say done\"}", "mcp__ac_team__team_wait:Some(true):{\"timeout_s\":50,\"worker\":\"w1\"}"]; its last words "RESULT state=done message=done"
live_team: cases 1-4 (1) PASS: Claude lead You lead a small (haiku, mode Ask) created Codex worker w1 = nautilus-w1 on branch team/nautilus/1-say-done through the endpoint; no worker can be made another way
live_team: cases 1-4 (2) PASS: team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"} ; the lead answered "RESULT state=done message=done" (reports state=done: true); its calls ["mcp__ac_team__team_create_worker:Some(true)", "mcp__ac_team__team_wait:Some(true)"]
live_team: cases 1-4 (3) PASS: worker nautilus-w1 stored mode Ask (= worker_mode table for lead mode Ask, edit false), not bypass; Codex worker: started as `app-server` + the unelevated flag, no team args; its mode ask/untrusted travels in thread/start (stored; the adapter does not report it back, so not confirmed from the CLI side); the lead's own mode stayed Ask
live_team: cost You lead a small (Claude, haiku): 1 turn(s), tokens in 6 out 288, cost_usd 0.0059
live_team: cost nautilus-w1 (Codex, gpt-6-luna): 1 turn(s), tokens in 23790 out 5, cost_usd 0.0000
live_team: permission answers []
live_team: case 5 (4) PASS: a wrong token, no token and a token of the wrong shape get 401 with an empty body; the lead's own token gets 200
live_team: case 5 observed: the lead's tool calls []; its last words "RESULT state=done message=done"
live_team: case 5 (1) PASS: Codex lead You lead a small (gpt-6-luna, mode Ask) created Claude worker w1 = cuttlefish-w1 on branch team/cuttlefish/1-say-done through the endpoint; no worker can be made another way
live_team: case 5 (2) PASS: team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"} ; the lead answered "RESULT state=done message=done" (reports state=done: true); its calls []
live_team: case 5 (3) PASS: worker cuttlefish-w1 stored mode Plan (= worker_mode table for lead mode Ask, edit false), not bypass; Claude worker: the app passed --permission-mode, and the CLI's own init report agreed with the stored mode (no notice.mode.*); had the flag been missing the CLI would have reported the user's default, bypass; the lead's own mode stayed Ask
live_team: cost You lead a small (Codex, gpt-6-luna): 1 turn(s), tokens in 100902 out 157, cost_usd 0.0000
live_team: cost cuttlefish-w1 (Claude, haiku): 1 turn(s), tokens in 2 out 3, cost_usd 0.0893
live_team: permission answers []
live_team: suspicion (a) PROVED: `.mcp.json` above the lead's worktree with an ac_team entry (dead port, 0 connection(s)) and a second server ancestor_probe (8 connection(s)); the lead's team_create_worker reached our endpoint (1 request(s) arrived: ["spawn request \"Probe\" (Claude, edit false): denied (answer stored: true)"]); its call Some("Some(false) denied by the user"); its last words "RESULT unavailable (the team_create_worker call was denied by the user, so I did not retry it)"
live_team: cost cuttlefish (Claude, haiku): 1 turn(s), tokens in 6 out 644, cost_usd 0.0062
live_team: suspicion (b): name check for a Codex lead: NONE (lead_launch calls check_mcp_name only `if lead.agent == AgentKind::Claude`); PROVED: our `-c` override wins (the project's ac_team was never connected to; the lead's call reached our endpoint); project_probe 3 connection(s), project ac_team 0 connection(s), 1 request(s) reached our endpoint (["spawn request \"Probe\" (Claude, edit false): denied (answer stored: true)"]); the lead's last words "RESULT {\"content\":[{\"type\":\"text\",\"text\":\"denied by the user\"}],\"isError\":true}"
live_team: cost nautilus (Codex, gpt-6-luna): 1 turn(s), tokens in 75399 out 122, cost_usd 0.0000
  ```

---

## Phase 3: terminal form

### Task M10-T21 (L, live): Spike S2, terminal facts

**Files:** `fixtures/protocol/claude-hooks.jsonl` (hook payloads), `fixtures/protocol/codex-osc7501.bin`,
`docs/architecture/PROTOCOLS.md` (§ "Terminal team").

Run with the user's normal CLI config, exactly like the existing `live_agents` tests (CEO decision D5): a temp config dir has no login. Never copy or open credential/auth files, never edit `~/.claude*` or `~/.codex/*`, and always pass an explicit `--permission-mode`. Prove or refute:
1. A hook command `"<SystemRoot>\System32\curl.exe" -s --max-time 610 -H @"<dir>\auth.txt" --data-binary @- "http://127.0.0.1:<port>/hook/<sid>"`
   runs in the ConPTY TUI, under whichever shell Claude uses for hooks. Its stdout reply decides PermissionRequest.
2. MCP HTTP works in the Claude TUI.
3. `--permission-mode manual` (the chat mapping of Ask) is accepted by the TUI, or the terminal must use `default`.
4. Trusting a parent folder in the temp config exempts a child worktree from the trust dialog. Not tested (D5: needs a temp config). The 8 s trust timer of T24 stays.
5. Bracketed paste + `\r` written after `SessionStart` (Claude), or after the first `OSC 7501;state=idle` (Codex),
   submits a multi-line task.
6. Codex `-c notify=["<curl>","-s","-H","@<auth file>","http://127.0.0.1:<port>/notify/<sid>","--data-binary"]` delivers
   the JSON as the last argument.
7. The user answering in the terminal while the hook waits: what happens to the hook process, and does PostToolUse arrive?
8. Idle RAM per worker process (claude, codex), to sanity-check 1.5 GB and 8.

- [x] PROTOCOLS § answers 1–8; fixtures committed. If 1 fails, T22 uses the fallback written there.

### Task M10-T22 (R): `team::hooks`, Claude settings file and hook events

**Files:** `crates/ac-core/src/team/hooks.rs` (new), `crates/ac-core/src/team/mod.rs` (`/hook` route →
`hooks::on_hook`), `crates/ac-core/tests/team_hooks.rs` (new).

**Interfaces:**
```rust
pub fn write_settings(dir: &Path, port: u16, session_id: &str, auth: &Path, curl: &Path, worker: bool) -> Result<PathBuf>
// hooks: SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, SubagentStart, SubagentStop, Notification, Stop;
// + PermissionRequest only when worker (blocking, timeout 610)
pub enum HookEffect { Events(Vec<AgentEvent>), State(StateInput<'static>), Ready, AwaitDecision { request_id: String, tool: String, input: serde_json::Value } }
pub fn map_hook(payload: &serde_json::Value) -> Vec<HookEffect> // pure
```
**Mapping:**

| Hook | Effect |
|---|---|
| `SessionStart` | `Ready` |
| `UserPromptSubmit` | `UserMessage` + Working |
| `PreToolUse` without `agent_id` | `ToolStarted` |
| `PreToolUse` with `agent_id` | `TaskStep{task_id: agent_id}` |
| `PostToolUse` | `ToolFinished` / `TaskStep{ok}` |
| `SubagentStart` | `TaskStarted{id: agent_id, agent_type}` |
| `SubagentStop` | `TaskFinished{Completed}` |
| `Notification(idle_prompt)` | WaitingInput |
| `Stop` | `AssistantText{last_assistant_message}` + WaitingInput |

Effects are appended to the session transcript via `append_event` (terminal sessions get transcript rows for the tiles).

- [x] **Failing tests:**
  - `// S-TEAM-12` `hook_payloads_map_to_events` (fixture from T21);
  - `subagent_tools_go_to_task_steps`;
  - `settings_file_has_no_permission_hook_for_lead`;
  - `curl_path_is_absolute_system32`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test team_hooks`; `npm run check`.

### Task M10-T23 (R): Answer a Claude terminal permission from outside

**Files:** `crates/ac-core/src/team/hooks.rs`, `crates/ac-core/src/team/mod.rs`, `crates/ac-core/src/lib.rs`
(`Core::answer_permission`: the team hook first, then chat), `src-tauri/src/commands/sessions.rs` (`session_permission`
calls `core.answer_permission`), `ui/src/ipc/fake.ts` (no change in behaviour; adjust if it reads the call),
`crates/ac-core/tests/team_hooks.rs`.

**Rules:**
- `AwaitDecision` appends `PermissionRequested` (deadline = now + 600 s), sets NeedsPermission and holds the HTTP reply.
- Allow → `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`.
- Deny → `…"behavior":"deny","message":"Denied by the user in Agent Console"`.
- A `PostToolUse`/`Stop` for the same session, or 600 s, ends the wait with an **empty** 200 body (the terminal keeps its
  own prompt) and appends `PermissionResolved{auto:true}` with a Deny decision for the record.
- Never an allow by timeout.

- [x] **Failing tests:**
  - `// S-TEAM-12` `hook_permission_allow_from_app`;
  - `hook_permission_deny_from_app`;
  - `// S-TEAM-12` `hook_timeout_returns_empty_reply_not_allow`;
  - `post_tool_use_cancels_wait`.
  - Spike/security corrections: `client_disconnect_ends_wait_with_auto_deny`,
    `answer_from_other_session_does_not_resolve`, `held_waits_are_capped`, `shutdown_releases_held_waits`.
- [x] **Worker verification:** `team_hooks` (18 tests) and `chat_permission` (10 tests) pass offline.
- [x] **Lead verification:** rerun the full checks outside the sandbox; `--lib team::` encounters
  `icacls` exit code 5 (`Access is denied`) during existing team-directory setup here. `npm run check` is delegated to lead.

### Task M10-T24 (R): Terminal launch for leads and workers

**Files:** `crates/ac-core/src/sessions/terminal.rs` (`terminal_command` gains `team: Option<&TerminalTeamArgs>`; `start`
asks `TeamService`), `crates/ac-core/src/sessions/hooks/spawn.rs` (`command_spec` skips extras args for a worker),
`crates/ac-core/src/team/launch.rs` (`terminal_args`), `crates/ac-core/src/team/mod.rs` (task paste on `Ready`, trust
timer), `crates/ac-core/tests/terminal_runtime.rs`, `crates/ac-core/tests/team_service.rs`.

**Interfaces:**
```rust
pub struct TerminalTeamArgs { pub args: Vec<String>, pub env: Vec<(String, String)> }
pub fn terminal_args(agent: AgentKind, worker_mode: Option<PermissionMode>, files: &TeamFiles, settings_file: Option<&Path>, port: u16, sid: &str, curl: &Path) -> TerminalTeamArgs
```
**Arguments:**

| Session | Arguments |
|---|---|
| Claude lead | `--settings <file> --mcp-config <mcp.json>` (no mode flag: the user's own session) |
| Claude worker | `--settings <file> --permission-mode <per T21 #3>` (no MCP) |
| Codex lead | `codex_lead_args` + env + `-c notify=[…]` |
| Codex worker | `-a <approval> -s <sandbox>` from the same table as `codex.rs::thread_policy` (extract a `pub(crate) fn codex_policy(mode) -> (&str, &str)` there; touching `codex.rs` is allowed, give the reason) + `-c notify=[…]` |

- **Task delivery:** on `Ready` (Claude) or the first `idle` OSC (Codex), write `"\x1b[200~" + task + "\x1b[201~\r"`.
- **Trust:** no `SessionStart` within 8 s for a Claude terminal worker → NeedsPermission with Notice `notice.team_trust`
  ("Cần bạn: mở để xác nhận thư mục").

- [x] **Failing tests:**
  - `// S-TEAM-6` `worker_terminal_ignores_extra_args`;
  - `// S-TEAM-13` `non_team_terminal_command_unchanged`;
  - `// S-TEAM-12` `task_is_pasted_not_passed_as_argument`;
  - `trust_wait_8s_needs_you`;
  - `codex_worker_policy_matches_chat_table`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test terminal_runtime --test team_service`; `npm run check`.

### Task M10-T25 (R): Codex `OSC 7501` and `notify`

**Files:** `crates/ac-core/src/sessions/terminal.rs` (`ActivityTracker` keeps the payload of OSC strings that start with
`7501;`), `crates/ac-core/src/team/mod.rs` (`/notify` route), `crates/ac-core/tests/terminal_runtime.rs`.

**Interfaces:**
```rust
pub enum CodexOsc { Working, Blocked, Done, Idle }
pub fn parse_osc7501(payload: &str) -> Option<CodexOsc> // "state=working" | "state=blocked:app=codex:kind=permission" | "state=done" | "state=idle"
// Activity gains: Activity::Codex(CodexOsc)
```
- **States:** Working → Working; Blocked → NeedsPermission; Done/Idle → WaitingInput. Applies to every Codex terminal:
  more accurate state, with no cost beyond the existing byte scan.
- **`/notify`** body = Codex's JSON → `AssistantText{last-assistant-message}` on the worker's transcript.

- [x] **Failing tests:**
  - `// S-TEAM-12` `osc7501_states` (from `codex-osc7501.bin`, split at every byte as `tracker_reads_cut_anywhere…` does);
  - `notify_sets_last_message`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test terminal_runtime`; `npm run check`.
  Done 20/11/2026: terminal_runtime 28, lib team:: 99, sessions:: 67, team_hooks 22, team_service 82; code-reviewer + security-reviewer APPROVE (1 fix round). Lead decisions: a Codex worker's done is held until its notify (3 s fallback, T27 measures the order); `kind` of a blocked OSC is not kept (no consumer; add when T26 needs it).

### Task M10-T26 (U): Meeting view, terminal form

**Files:** `ui/src/features/team/MeetingView.tsx`, `TeamTile.tsx`, `team.css`, `MeetingView.terminal.test.tsx` (new), i18n vi/en.

- The big tile is the selected member's `TerminalView`; there is no composer.
- Small tiles show the feed from the transcript (T22/T25 events).
- **Claude terminal worker tiles:** inline Allow/Deny when `!risky`.
- **Codex terminal tiles:** "Cần bạn · mở ô lớn để trả lời"; the trust notice shows "Mở để xác nhận thư mục".
- The strip stays ≤ 96 px tall at 768 px window height (CSS rule test, like `windows.test.ts`).

- [x] **Failing tests:**
  - `// S-TEAM-12` `codex_tile_says_open_big`;
  - `claude_tile_allows_low_risk`;
  - `// S-TEAM-3` `terminal_tiles_fit_768`;
  - `trust_tile_text`.
- [x] **Verify:** `npm --prefix ui test -- src/features/team`; `npm run check`.

### Task M10-T27 (L/R, live): Live terminal team

**Files:** `crates/ac-core/tests/live_team.rs` (`terminal_*` cases).

Runs with the user's normal CLI config and an explicit permission mode (CEO decision D5).

1. A Claude terminal lead creates a Claude terminal worker.
2. Hooks arrive.
3. Allow from the app creates a file; deny does not.
4. A Codex terminal worker reports OSC done, and notify delivers its last message.

- [x] **Verify:** `AC_LIVE=1` command as in T20 (`... --test live_team terminal_ -- --ignored --nocapture`).
  Paste the cost and the pass lines into the task.

  Runs of 20/11/2026 (the last passing ones at 12:35 to 12:37; a live test takes 14 to 60 s): `claude 2.1.329` (haiku, `claude-haiku-5-5`) and
  `codex-cli 0.171.0` (gpt-6-luna; the machine had 0.166.0 when the task began, see "side effect"), the user's normal config
  and login, an explicit mode (Ask) for every lead (`--permission-mode manual` through the Settings args for Claude, `-a
  on-request -s read-only` for Codex). Every Codex process went through a batch file that adds `-c
  windows.sandbox="unelevated"`, three flags that keep Codex's own panels away from the app's input
  (`check_for_update_on_startup=false`, `features.in_app_updates=false`, `features.hooks=false`) and, for case 4 only, a
  `projects` override that trusts the scratch repo (check (a) runs without it); the wrapper is proved first, without Codex, by
  `the_codex_wrapper_adds_the_unelevated_flag_and_keeps_every_other_argument` and
  `the_codex_wrapper_keeps_the_arguments_of_a_terminal_worker_through_the_conpty`. The test answers the Claude CLI's trust
  dialog (cursor on "No, exit") and its "new MCP servers" list as a user would (Down, Enter). Cases 1-3 are
  `terminal_claude_lead_creates_claude_workers`, case 4 is `terminal_codex_worker_reports_osc_done_and_notify`; the checks
  `terminal_suspicion_b_*` and the control of `terminal_suspicion_c_*` report, they do not assert; `terminal_check_a_*` and `terminal_suspicion_c_project_*` assert since the follow-up fixes P1 and P3.
  Cost: Claude about USD 0.33 in all (estimate from the transcripts: 0.152 and 0.130 for cases 1-3 twice, 0.046 for check
  (b)); Codex prints no cost: one worker task is 26.9K in / 5 out tokens on its screen (4 tasks ran to the end), a lead turn
  about three times that.

  Found by these runs, fixed with an offline test next to each fix (files outside the plan's list, for that reason):
  1. A Codex terminal worker in Ask or Plan was started with `-a untrusted`; codex-cli 0.166.0 and 0.171.0 refuse it
     (`possible values: on-request, never`), so the worker died at once. `launch.rs::codex_terminal_policy` maps it to
     `-a on-request -s read-only`; test `codex_worker_policy_is_what_the_codex_tui_accepts` (red against the old line).
  2. Without a path in Settings the PTY was given the bare name `codex` and found npm's extensionless shell shim
     (CreateProcess error 193). `terminal.rs::pty_program` resolves it with `proc::resolve_program`; test
     `a_bare_agent_name_is_resolved_before_the_pty_searches_for_it`.
  3. Codex's second `notify` POST (its title thread, message `{"title":"..."}`) came after the task's in 3 of 4 runs and
     became the worker's last words (in the run that asked again 6 s later `team_wait` had changed to the title). `team/mod.rs::is_title_reply` ignores that shape; test
     `notify_ignores_the_title_threads_message_in_either_order`; live after the fix the transcript holds one row, "done".

  Follow-up of 20/11/2026 (CEO GO on three fixes; detail in PROTOCOLS.md, "Live check of the terminal team"), each with its
  offline test written and seen red first, then the code, then one live run (files outside the plan's list, for that reason):
  - P1 (`667c32e8`): the app's blind 20 s keystroke into a Codex terminal is gone. A Codex worker is ready only at its own
    `idle` + 1.5 s of quiet; at 20 s without one the session gets one `notice.team_open_terminal` (NeedsPermission) and
    nothing is typed; the task is pasted when Codex says idle. Red: `codex_without_an_idle_is_never_typed_at` ("the notice
    is due at the 20 s mark") and `codex_worker_without_an_idle_gets_one_open_the_terminal_notice` (left `Starting`, right
    `NeedsPermission`). Live, `terminal_check_a_codex_trust_prompt_is_left_to_the_user`: PASS (below).
  - P2 (`689a67df`): a Codex task that has no `working` OSC 3 s after its CR gets one more CR, once per task
    (`TeamTerminalTiming.submit_retry`). Red: `a_codex_task_that_is_not_taken_up_gets_one_more_enter` (index out of bounds:
    the len is 2 but the index is 2). Live, `terminal_codex_worker_with_a_long_task_is_submitted` (its known-fail marker is
    gone): PASS; control with `AC_LIVE_NO_RETRY=1`: FAIL as before (below).
  - P3 (`fc79f934`): `codex_lead_args` adds `mcp_servers.ac_team.enabled=true`; a Codex config of the project or the user with
    an `ac_team` of its own raises one `notice.team_codex_own_server` in the lead's transcript. Red: `codex_args_exact`
    (left lacks `enabled=true`), `a_codex_config_table_for_ac_team_is_seen_in_every_toml_spelling` (not seen),
    `a_codex_config_of_the_project_or_the_user_is_looked_at_up_to_the_checkouts_root`, `a_codex_lead_is_told_when_the_project_config_has_an_ac_team_of_its_own`.
    Live, `terminal_suspicion_c_project_codex_config_with_enabled_false` (now asserted): PASS (below).
  - Update prompt, in every live run: the CLI's own keys in the wrapper only (`-c check_for_update_on_startup=false -c
    features.in_app_updates=false`, both found in the 0.171.0 binary, no environment variable exists); nothing in the user's
    `~/.codex/config.toml`, the global codex untouched. It never showed in the 4 Codex runs.
  - Cost of the follow-up: Codex about 135K tokens in all (the P1 and P2 worker tasks about 27K in each, the P3 lead turn
    about three times that, the P2 control none: Codex never got the task); Claude none (idle leads); Codex prints no money;
    far under the USD 0.3 of the round. Codex saved the trust of P1's temp folder in the user's Codex config by itself.
  - Still open: why the first Enter after a long paste is lost (P2 works around it); the prompt that the test pastes into a
    Codex lead still needs a second Enter (the app writes none); a Codex update prompt answered from the app was not measured.

  Review round 1 of 20/11/2026 (code review APPROVE with should-fix, security review CHANGES; lead's list S1-S6, C1-C4, C6, C7,
  C9; C5/S7 and C8 skipped by the lead's decision, the `is_title_reply` shape and the TOML text scan keep their `ponytail`
  notes). One commit per logical fix, each with its offline test written and seen red first (red lines below):
  - `77712fdd` S1: a task whose first non-space character is `!` (shell mode) or `/` (slash command) is pasted as `Task: ...`
    for both agents, never refused (`shield_task`, in `WorkerStartup::advance`, the one place both agents' tasks pass through).
    Red: `a_task_that_starts_like_a_command_is_pasted_with_a_label_for_both_agents` (left `["ESC[200~!del xESC[201~"]`, right
    `["ESC[200~Task: !del xESC[201~"]`). Other first characters with a meaning in a TUI (`&`, `#`, `@`) are not covered.
    C1, C2: readiness is the latest state of the tracker's parse (`WorkerStartup::codex_state`, called from `process_codex`),
    not a byte match on `state=idle[:app=codex]`, and a later `working` or `blocked` takes it back (the idle latch and the byte
    scan buffer are gone). Red: `codex_readiness_is_the_latest_state_the_tracker_parsed` (left `None`, right `Some(Idle)`,
    against a stub of the new method), `a_working_or_blocked_state_after_an_idle_takes_the_readiness_back` ("idle and quiet": left 0, right 1).
    S2: the P2 extra CR only while the latest state is idle and nothing but idle came since the task's CR (a blocked OSC, alone or
    followed by an idle in one read, `done`, any other state: never). Red: `a_codex_task_that_is_not_taken_up_gets_one_more_enter`
    ("blocked: [paste, CR, CR]", left 3, right 2). C7: the same test runs a second task through the worker; without
    `self.retried = false` at the CR it is red ("one more Enter for the second task", left 5, right 6; mutation run).
  - `42359c54` C3: `roster` let NeedsPermission through the Starting override of a worker that has not been handed its task, so
    a Codex that never says idle reads `needs_you` to the lead (roster and `team_wait`). Red:
    `a_codex_worker_that_never_says_idle_shows_the_lead_that_it_needs_you` (left "running", right "needs_you"; mutation run
    red too). New test seam `TerminalRuntime::test_starting_worker`.
  - `923a3f94` S3: a `.cmd`/`.bat` program (any case, also one that `resolve` found) is not started with an argument that holds
    `& | < > ^ % !` (cmd.exe reads the line again, BatBadBut): the error is the notice key `notice.launch_arg_refused` (new, vi and
    en); agent terminals (not shells) get `NoDefaultCurrentDirectoryInExePath=1`, replacing a value of the user's launch settings.
    S5: `proc::resolve_in` skips empty and relative PATH entries; a bare name in `claude_path`/`codex_path` goes through `pty_program`.
    C6: `start` builds its spec in the seam `pty_spec`. Red: `a_batch_program_is_not_started_with_an_argument_cmd_would_read_as_a_command`
    (`unwrap_err()` on an `Ok`), `an_agent_terminal_never_looks_in_its_own_folder_for_programs` (left `[("nodefaultcurrentdirectoryinexepath",
    "0")]`, right `[("NoDefaultCurrentDirectoryInExePath", "1")]`), `the_pty_is_given_the_program_the_core_resolves` (left
    `"codex.cmd"`; without the `pty_program` call left `"codex"`), `resolve_in_skips_empty_and_relative_path_entries` (left
    `Some("Cargo.toml")`, right `None`). Extra files: `proc.rs`, `ui/src/i18n/{en,vi}.ts`, `group.notice.test.ts`.
  - `6ed3ecf8` C4: the `notice.team_codex_own_server` notice is raised once per session (`SessionService::has_notice`, an extra file).
    Red: `a_codex_lead_is_told_when_the_project_config_has_an_ac_team_of_its_own` ("one notice for two more launches", left 3, right 1).
    S6: `read_small` looks at `symlink_metadata` and reads a regular file only, never a symlink or a reparse point; NO RED LINE:
    this account may not create a link (os error 1314), so `a_codex_config_that_is_a_link_is_not_read` prints a skip for the
    link and proves only that a regular file is still read; a junction or a link on a parent folder is not checked.
    C9: that lead test points `CODEX_HOME` at a temp folder through `agents_launch.codex.env`.
  - S4 (this commit): the comment of `launch::worker_mode` no longer says workers "never ask less than their lead". ONE live run,
    `terminal_s4_an_ask_codex_worker_asks_before_it_writes_a_file`: a Codex worker started with `-a on-request -s read-only`
    (read from the wrapper's log) under a lead in Ask was told to run `echo x > f.txt`: Codex took the task (`working` 2.4 s
    after the paste) and declined by itself ("I can't execute that exact command in this read-only workspace ... the
    filesystem permissions prohibit"), its turn ended at t+19.1 s, no `blocked` OSC 7501 (it did not ask), and `f.txt` never
    existed (polled every 200 ms for the 240 s of the run, and 3 s after). The run's folders were trusted by the wrapper's
    `projects` override and the update prompt was off; the modification time of the Codex config (never its content), before the
    run and after the CLIs ended: `~/.codex/config.toml` 2026-11-20T01:19:49.037789400Z and 2026-11-20T01:19:49.037789400Z,
    `$CODEX_HOME/config.toml` 2026-11-20T06:05:42.641095300Z and 2026-11-20T06:05:42.641095300Z: equal. The test as run
    failed its own last assert (it never registered the needle `f.txt`, so it waited the 240 s and called the outcome unknown);
    the needle is registered now and the test was not run again (one live run, and Codex's screen said "weekly 6% left"). Cost:
    Codex 26.9K in / 64 out tokens; Claude none (an idle lead).
  - Checks after the round: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
    the lib tests `team::` and `sessions::`, `terminal_runtime`, `team_hooks`, `team_service`, the UI typecheck and i18n tests, and
    `node scripts/traceability.mjs --check`: see the report of the round.

  Review round 2 of 20/11/2026 (the last round: code APPROVE, security CHANGES; the lead's items A-H). One commit; each
  behaviour change has its offline test written and seen red first (red lines below):
  - A (S1): every task is pasted as `Task: ...` for both agents (`TASK_LABEL`; the conditional `shield_task` is gone: Rust's
    `trim_start` keeps U+FEFF and U+200B, which a Node TUI may strip, and `&`, `#`, `@` were uncovered). Red:
    `every_task_is_pasted_behind_a_label_for_both_agents` (Claude, `"\u{feff}!x"`: left `["ESC[200~\u{feff}!xESC[201~"]`, right
    `["ESC[200~Task: \u{feff}!xESC[201~"]`); the other assertions on pasted text in `terminal.rs` now expect the label.
  - B (S3), all in `sessions/terminal.rs`: (i) the program's own path is held to the rule of the arguments. Red:
    `a_batch_program_with_an_operator_in_its_own_path_is_not_started` (`unwrap_err()` on an `Ok` value: `"C:\\a&b\\codex.cmd"`).
    (ii) the extension is read after the dots and spaces that end a name are dropped. Red:
    `a_dot_or_a_space_after_the_extension_does_not_hide_a_batch_file` (`unwrap_err()` on an `Ok` value: `()`, for `codex.cmd.`;
    the test calls `refuse_batch_args` itself, because `std::path::absolute` in `pty_program` already drops the dot).
    (iii) `\n` and `\r` join the operators. Red: `a_line_break_in_an_argument_of_a_batch_program_is_refused` (`unwrap_err()` on an `Ok`
    value: `["-c", "x=a\nb"]`). (iv) `pty_program` returns the file the core's lookup found, as a full path, or the error
    `notice.cli_missing` (the chat's key; the PTY is never given a bare, extensionless or relative name, which portable-pty 0.9
    searches itself: exact name, each PATHEXT extension, every PATH entry, relative ones, relative paths in the PATH folders).
    Red: `an_agent_that_is_not_found_as_a_file_is_not_started` (`unwrap_err()` on an `Ok` value: `"claude"`). The tests of the
    three older S3 cases pass explicit full paths and a lookup that says they are files; `terminal_runtime::missing_program_reports_error`
    now expects `notice.cli_missing` (it looked for the program's name in the PTY's own error).
  - C: `LineProcess::spawn` (the chat agent's spawn, `agents/process.rs`) sets `NoDefaultCurrentDirectoryInExePath=1` after the
    user's environment; the name is one constant, `proc::NO_CWD_SEARCH`, shared with the terminal. Red:
    `a_chat_agent_never_looks_in_its_own_folder_for_programs` (a child of the test binary, the user's value `0` in lower case:
    `no-cwd-search=0` came back). Not covered: the other places that start an agent in a project folder (`commit_message.rs`,
    `ledger/draft.rs`, `login.rs`).
  - D (S4, no model, no token): PROVED with Codex's own sandbox, see PROTOCOLS ("S4, Codex's own sandbox"):
    `codex sandbox -P :read-only` with `cmd /c "echo x > f.txt"` in a temp folder: `Access is denied.`, `f.txt` absent; the
    controls (`echo hello` printed; the same write under `:workspace` made its file) say the denial is the policy's. Always
    `-c windows.sandbox="unelevated"` and the update keys off. Modification time of the Codex config (never its content) before and
    after: `~/.codex/config.toml` 2026-11-20T01:19:49.037789400Z and 2026-11-20T01:19:49.037789400Z, `$CODEX_HOME/config.toml`
    2026-11-20T06:05:42.641095300Z and 2026-11-20T06:05:42.641095300Z: equal. Test:
    `live_team::terminal_s4_codex_read_only_sandbox_denies_a_shell_redirection` (`AC_LIVE=1`, ignored otherwise).
  - E (S6): `codex_config_names_ac_team` looks into a project's `.codex` only when it is a real folder (`is_plain_dir`:
    `symlink_metadata`, no reparse point; `read_small` shares `is_reparse_point`). Red: `a_codex_folder_that_is_a_link_is_not_read`
    (a real junction made with `mklink /J`, which needs no right: `a link as the folder`, the file behind it was read).
  - F: `FakeApi.sessionPeek` applies the stale `notice.team_trust` / `notice.team_open_terminal` rule of `peek.rs` (and looks for the
    notice in the same newest 200 items as the rest). Red: `peek_drops_a_stale_trust_notice` in `fake.team.test.ts`
    (`notice.team_trust: a newer open request: expected 'notice.team_trust' to be null`).
  - G: `lead_launch` runs the cheap config scan before `has_notice`. No test (no behaviour change). H: PROTOCOLS says the variable is
    inherited by the agent's child processes (a bare-name program in the working folder is no longer found by cmd.exe).
  - Extra files: `proc.rs` (the constant), `ui/src/ipc/fake.ts`, `ui/src/i18n/{en,vi}.ts` (the refusal text now names the
    program's path and a line break), `crates/ac-core/tests/terminal_runtime.rs`, `crates/ac-core/tests/live_team.rs`.
  - Checks, all green: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
    lib `team::` `sessions::` `proc::` `agents::` 284 passed (the whole lib 851 passed, 1 ignored); `team_hooks` 22,
    `team_service` 82, `terminal_runtime` 28; UI typecheck; vitest `fake.team`, `fake.peek`, i18n, `group.notice`, `needs` (7 files,
    119 tests); `node scripts/traceability.mjs --check`.

  ```text
live_team: case 1 PASS: Claude terminal lead nautilus (haiku, mode Ask, --permission-mode manual) created Claude terminal worker w1 = nautilus-w1 on branch team/nautilus/1-allow-file through the endpoint (call ended ok: Some(true)); its last words "RESULT state=done message=done"
live_team: case 2 PASS: SessionStart (state Starting -> WaitingInput), UserPromptSubmit (the task is the transcript's UserMessage; state Working), Stop (AssistantText "done"; state WaitingInput): Starting@13.7s -> WaitingInput@15.8s -> Working@17.7s -> WaitingInput@22.6s
live_team: case 3 (allow) PASS: Allow from the app (Core::answer_permission) let the worker create allowed.txt (2 byte(s)); transcript: PermissionRequested(Write), PermissionResolved(Allow, not auto)
live_team: case 3 (deny) PASS: Deny from the app: denied.txt is absent, the transcript has PermissionRequested(Write) and PermissionResolved(Deny, not auto); state Starting@24.6s -> WaitingInput@26.3s -> Working@28.0s -> WaitingInput@32.7s; team_wait w2 -> {"error":null,"last_message":"blocked","state":"done","worker":"w2"}
live_team: case 2 (team_wait) PASS: team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"}
live_team: cost usage of 3 Claude session file(s), models {"claude-haiku-5-5"}: input 16 cache-write 74871 cache-read 288299 output 1519 tokens, about USD 0.130 at haiku-class prices (an estimate; the CLI printed no cost)
live_team: Codex worker OSC 7501 states (t+s, payload): [(2.50, "state=idle:app=codex"), (2.87, "state=working:app=codex"), (9.97, "state=idle:app=codex"), (12.08, "state=working:app=codex"), (21.97, "state=done:app=codex")]
live_team: case 4 PASS: the Codex terminal worker reported OSC state=done at t+22.0s and notify delivered its last message: team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"}
live_team: check (e) PROVED: time to ready 10.4s after the process start (t+1.4s): the idle rule, not the 20 s fallback (that is t+21.4s): the first idle OSC came at t+2.5s (1.1s after the start), the output was quiet for 1.5 s before the paste (OSC before the paste: ["idle@2.5", "working@2.9", "idle@10.0"]); the paste landed in a ready prompt: the first working OSC came at t+12.1s (0.2s after the paste) and the reply was "{\"error\":null,\"last_message\":\"done\",\"state\":\"done\",\"worker\":\"w1\"}"
live_team: check (d): 7 POST(s) went through the proxy, 2 of them to /notify (types [Some("agent-turn-complete"), Some("agent-turn-complete")]); the turn ended at Some(21.9675179) (done OSC Some(21.9675179)); order of the notify POSTs against the turn's end Some(["+0.2s", "+0.5s"]); the app kept 1 AssistantText row(s) ["#1:\"done\""]; hold release: PROVED: the state left Working 0.2s after the turn's end, +0.0s from the nearest notify POST (of 2): released by a real notify, not by the 3 s fallback
live_team: notify payload #2: t+22.4s, client Some("codex-tui"), thread#2, turn#2, cwd is the worker's folder: true, input-messages Some(1) of Some(483) chars in all (one holds the task text: true; it is exactly the task: false), last-assistant-message Some(27) chars, a JSON object with the keys ["title"]
live_team: check (b) PROVED that the ancestor file is read: `.mcp.json` above the terminal lead's worktree with an ac_team entry (dead port, 0 connection(s)) and a second server ancestor_probe (6 connection(s)); the lead's team_create_worker reached our endpoint (1 request(s) arrived: ["spawn request \"Probe\" (Claude, edit false): denied (answer stored: true)"]); its last words "RESULT unavailable"
live_team: check (c) control PROVED: our `-c` override wins (the project's ac_team url was never connected to; the lead's call reached our endpoint); the project's ac_team entry holds `enabled = false`: false; project_probe 3 connection(s), project ac_team 0 connection(s), 1 request(s) reached our endpoint (["spawn request \"Probe\" (Claude, edit false): denied (answer stored: true)"]); a second Enter was needed to submit the prompt: Some(true)
live_team: 24 s after the start: QuietPhase { prompt_still_up: true, osc_before_answer: 0, open_terminal_notices: 1, trust_notices: 0, state: NeedsPermission, answered: 24.80 }; the test now presses Enter on "Trust and continue", as the user would
live_team: check (a) PASS: no keystroke at the prompt (still on the screen at 24 s, 0 OSC 7501 before the answer), the session said once that the terminal needs the user (state NeedsPermission, no trust notice); the test's Enter at t+24.8s on "Trust and continue" let Codex go on: its first OSC Some((25.16, "state=idle:app=codex")), the task text on the screen 10.1s after the answer, team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"}; the folder is now remembered as trusted (Codex wrote that entry, the test did not) in the user's Codex config
live_team: case 4 PASS: the Codex terminal worker reported OSC state=done at t+24.6s and notify delivered its last message: team_wait w1 -> {"error":null,"last_message":"done","state":"done","worker":"w1"}; its first working OSC came 2.72s after the pasted task showed on the screen (the first CR goes 0.3 s after the paste, the one more at 3.3 s when no working has come)   [the 461-character task]
live_team: case 4 FAIL: no OSC 7501 state=done on the PTY: [(2.42, "state=idle:app=codex"), (2.85, "state=working:app=codex"), (10.03, "state=idle:app=codex")]   [the control, AC_LIVE_NO_RETRY=1: the app's one more Enter is off; team_wait said done with no message at the cap]
live_team: check (c) PASS: one notice that the project's Codex config has an ac_team of its own; PROVED: our `-c` override wins (the project's ac_team url was never connected to; the lead's call reached our endpoint); the project's ac_team entry holds `enabled = false`: true; project_probe 3 connection(s), project ac_team 0 connection(s), 1 request(s) reached our endpoint (["spawn request \"Probe\" (Claude, edit false): denied (answer stored: true)"]); a second Enter was needed to submit the prompt: Some(true)
  ```

### Task M10-T28 (L): Closeout

- [x] Every S-TEAM gap line removed; `node scripts/traceability.mjs --check` green.
- [x] PROGRESS.md and ROADMAP ticked.
- [x] CEO re-runs `npm run check` (merge gate of T28 runs it; CEO ticks). Ticked 20/11/2026 under the CEO ruling that accepts the merge gates as that re-run: T27 full gate `/tmp/merge-check-87810.log` (57 cargo suites ok, 0 failed, vitest 197/197) and T28 fast gate 92296 (vitest 197/197).
