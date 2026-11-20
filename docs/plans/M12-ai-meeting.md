# M12 — AI meeting room Implementation Plan

One room where Claude and Codex analyse a problem as two equal, read-only peers: alone first (blind), then by criticising each
other while you step in. A peer you pick writes the minutes, and the minutes can start a new M10 team. Nothing in a meeting edits
code.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- A meeting of exactly two peers, Claude Code and Codex, through the user's own signed-in CLIs:
  - round 1 blind; from round 2 each peer criticises the other from the same previous-round snapshot, and both run at once;
  - the user writes to All, @Claude or @Codex, delivered at round boundaries;
  - 3 rounds by default, One more round, Finish, Stop now, minutes written by the peer the user picks.
- Read-only by construction (S-MEET-8), with attachments, `file:line` citations, a per-meeting token limit (80 % warns, 100 %
  pauses), a role and model per peer, durable history, Markdown export and a hand-off to a new M10 team.
- An app that never opens a meeting pays nothing for it (S-MEET-17).

**Done criteria:**
- T01a and T01b proved the read-only state of both CLIs on this machine; otherwise M12 stopped with `> BLOCKED:` for the CEO.
- T24 (offline adversarial gate) is green and T25 (live, `AC_LIVE=1`) passes with both real CLIs: blind round, critique, a
  mention, stop and resume, minutes, export, sentinel file absent.
- `npm run check` is green and `node scripts/traceability.mjs --check` passes with S-MEET-1..18 covered or accepted.

**Architecture:**
- **Pure decisions**, tested without processes:
  - `moderator::next_action`, `prompt::build_prompt`, `budget::level`, `evidence::safe_name`, `evidence::local_repo_path`
    (Rust);
  - `parseTarget`, `splitMinutes`, `buildHandoffText`, `parseCitations` (TS).
- **One core service, `MeetingService`** (`crates/ac-core/src/meeting/`, ARCHITECTURE §14):
  - a meeting is its own durable aggregate, not a `Session`: no worktree, branch, terminal, MCP endpoint or M10 role;
  - created on first use by `Core::meeting()` (a `OnceLock`, the pattern of `Core::monitor()`), so an app that never opens a
    meeting has no service;
  - runs each turn as one CLI process through an injected `MeetingRuntime` (a fake in tests); process lifetime is the
    existing `JobGuard`.
- **Rounds:** both peers of a round run in parallel, each through `admit`; each keeps its own CLI conversation, resumed per
  turn, so a prompt carries only the new snapshot.
- **Read-only:** dedicated `spawn_read_only` entry points built from what T01a and T01b measured; every ask is denied inside
  the adapter.
- **Evidence:** a folder per meeting, `<app data>/meetings/<id>/evidence/`, outside the repository; citations reuse
  `files::read_file`.
- **UI:** a new view `meeting` (sidebar button, Ctrl K), a store fed by `meeting-changed` and `meeting-delta`, own i18n
  fragments `aim<nn>`.

**Tech stack:** Rust (ac-core, the existing Claude and Codex adapters, rusqlite, tokio), Tauri 2, React 19 + TS, Vitest, the
chat's safe Markdown renderer. No new crate and no npm package (ARCHITECTURE §1 is unchanged).

**Spec:** `docs/product/SPEC.md` §20 S-MEET-1..18 (added by T00; the §0 out-of-scope line amended). Reused: S-TEAM-8 and
S-TEAM-11 (limits, token limit), S-AC-7 (sign-in), S-CH-4 (attachments), S-GL.

**Sources:** the Codex draft of 19/11/2026, the CEO rulings of the night of 19/11, the acceptance review of 20/11 and the lead
decisions that settled it, all in `~/.claude/dossiers/agent-console/2026-11-16-implement/work/` (`M12-plan-draft.md`,
`M12-spec-draft.md`, `M12-CEO-rulings.md`, `M12-T00-review.md`).

## CEO rulings (19–20/11/2026, binding)

- **Defaults ratified:** exactly Claude and Codex; role and model frozen after Start; user messages delivered at the next round
  boundary; both peers see the same previous-round snapshot; the limits of S-MEET-18. Two numbers differ from the draft because
  the review showed they contradict each other: a role is at most 4 KiB (draft 64 KiB, so that a 64 KiB problem and two roles
  fit the 128 KiB prompt), and an attachment reaches the peers by path, inline only up to 16 KiB (draft 10 MiB each, which
  cannot fit a 128 KiB prompt). More than two peers is later.
- **Separate aggregate:** a durable `Meeting` with its own navigation entry; peers are not M10 workers.
- **Read-only is a hard gate (T01a, T01b):** no new dependency, no edit of the user's CLI configuration. A CLI whose read-only
  state cannot be proved stops M12 with `> BLOCKED:` for the CEO; there is no silent fallback.
- **Hand-off:** the UI creates the team through the existing M10 flow and then links it (`meeting_link_handoff`). T13 stops
  with `> BLOCKED:` only if the link cannot be made crash-safe.
- **Sequence:** M10 is complete (ROADMAP: T00–T28 ticked; the CEO accepts merge gates 87810 and 92296 as the `npm run check`
  re-run of M10-T28). M11-T16..T24 are still open: M12 runs beside them only where the table below says ∥M11.
- **Windows sandbox of the peers:** a peer inherits the user's `windows.sandbox` exactly like an M10 worker (the T27 security
  evidence). Tests and live runs always pass `windows.sandbox="unelevated"`. Whether the product should force it is an open
  question (below); this plan does not decide it.
- **Hosts:** meetings only for projects on this computer's local drives; WSL, SSH and Docker projects are refused with a notice.
- **Blindness** is a prompt-level guarantee. T01a and T01b measure what each CLI can read of the app's data folder, and the
  SPEC lists the result under "Known residual risks of the meeting room".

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
- **No new crate and no npm package.** A task that proves one is needed stops with `> BLOCKED:`.
- **Read-only, never relaxed:**
  - a peer never gets `--allow-dangerously-skip-permissions`, a write tool, approval of a plan into edit mode, or any
    permission the user could allow; every ask is denied by the adapter;
  - the policy applies at the first launch, at every resume and for every turn, and ignores the session's permission mode,
    `agents_launch.*.args` and any saved permission setting;
  - the app never edits `~/.claude`, `~/.codex` or any CLI configuration and never reads or copies a credential file; a test
    may check that `~/.codex/config.toml` kept its modification time and never reads its content;
  - repository, attachment, answer and message text is data: it never reaches a command line, a path, a routing decision, a
    limit or a policy.
- **Blind round 1:** the other peer's current-round text is in no prompt and in no file the app gives a peer; a retry or a
  resume does not change that.
- **Process hygiene:**
  - every child starts through `proc::cmd` inside a `JobGuard`; Stop kills what is left after 2 s;
  - never print or log a command line, a prompt, an environment value, a token or an attachment body; an error keeps the CLI's
    own message only.
- **Migrations:** the file name takes the next free number at merge time (0020 or later at the time of writing; 0016 and 0018
  are unused and stay unused) and the entry goes at the END of `migrations()`, never before an existing one, because the
  version is the entry's position. The migration test lives in `db/mod.rs` (`migrations()` is private; the `THROUGH_0017`
  pattern).
- **Meeting content is never written inside a repository.** T04 refuses a repository that contains the app data folder.
- **Each UI task owns its i18n fragment** `ui/src/i18n/settings/aim<nn>.{vi,en}.ts` (glob-merged) and its CSS file, so no M12
  task edits `ui/src/i18n/vi.ts` or `en.ts`. Keys start with `aim.`, notice keys with `notice.aim_` (M10's `team.meeting` key
  is a different thing).
- **Task-owned files only.** `meeting/mod.rs` is written once, by T02. `db/meeting.rs` is T02's too: a later task that needs one
  more query writes it in its own module through `Db::conn()`.
- **Live tests** are `#[ignore]` and need `AC_LIVE=1`. They always pass `-c windows.sandbox="unelevated"`,
  `-c check_for_update_on_startup=false` and `-c features.in_app_updates=false`, and trust their temp folder through
  `-c projects…`, so a run never writes `~/.codex/config.toml`. Temp repositories only.
- Traceability (`npm run check` runs `scripts/traceability.mjs --check`):
  - T00 added every S-MEET id with an "Accepted gap: planned in M12-Tnn" line;
  - the task named on a gap line deletes it when its own tests cover the id, and regenerates `docs/product/TRACEABILITY.md`
    (an earlier task may already carry the id, for instance a live gate: the table lists every test either way);
  - write each id in full above a test (`// S-MEET-3`, then `// S-MEET-4` on the next line): `S-MEET-3/4` counts only the first.
- Out of scope, do not build: a Terminal form, remote hosts, more than two peers, a peer that edits files, an AI moderator or
  vote, automatic summaries of context, outside model APIs, a Settings pane for the team token limit.
- **Lanes:**
  - **R** = Rust worker, **U** = UI worker, **L** = lead/CEO (docs, live runs, gates).
  - R and U tasks of the same wave are file-disjoint by construction.
  - UI tasks T19, T20, T21 and T23 run in parallel after T18 (each has its own files and fragment).

## Edge cases

- A peer finishes round 1 early: its answer is held; the other peer's prompt and folder never show it.
- A CLI conversation cannot be resumed (stale `resume_ref`): the app rebuilds it once from the stored transcript and shows
  `notice.aim_context_rebuilt|<agent>`. A rebuilt prompt over 128 KiB pauses the meeting with the measured size.
- Both peers fail in one round: paused, both named.
- A message sent while the meeting is paused or stopped stays queued and is sent by nothing.
- The repository folder was moved or deleted after Create: Start and Resume fail inline (`notice.aim_repo_missing`); history
  stays readable.
- The project is removed: its meetings go with it (cascade), and the evidence folders are swept the next time the service is
  created.
- The source of an attachment is edited or deleted after the copy: nothing changes.
- `@codex` typed inside a code fence with the target All: sent to both peers.
- One more round pressed while the meeting is paused or stopped: kept, and applied at the next boundary.
- A CLI reports no usage: shown as "—"; the token limit never trips on unknown.
- Two meetings run at once: their turns share the app-wide worker limit and a turn that waits shows "Đang xếp hàng".
- Opening the meeting list starts no CLI, and creating the service starts no thread.
- The app closes between creating the hand-off team and linking it: the team session stays as it is, the meeting stays unlinked
  and offers Hand off again; nothing is linked or created by itself.

## Risk flags

| Flag | Where |
|---|---|
| Security review | T01a, T01b (the read-only proofs), T03 (adapter policy), T04 (paths, evidence), T08 (process), T10 (recovery never replays), T24, T25 |
| Money (tokens) | T07, T10 (the limit gates every dispatch), T25 (a live run spends tokens) |
| Migration / DB | T02 |
| Data loss | T02 (cascade on project removal), T04 (copies and the orphan sweep), T12 (the export write) |
| Public API / IPC | T14, T15 |
| Process leaks | T08, T09, T10 (`JobGuard`; Stop kills after 2 s) |

## Review Focus

1. **Read-only gate (security).**
   - The T01a/T01b tables are measured, not assumed; the adapters are built from them; no ask ever reaches the user.
   - Tests: T03 `claude_read_only_args_match_the_t01a_table`, `codex_read_only_thread_resume_and_every_turn`,
     `claude_asks_are_denied_inside_the_adapter`; T24 `repo_injection_cannot_write_or_escalate`; T25 `live_meeting_read_only`.
2. **Blindness and peer equality.**
   - No round-1 prompt or file holds the other peer's text, not after a retry, a resume or a restart.
   - Tests: T05 `round_one_prompt_never_contains_peer_output`, `round_two_prompts_share_one_snapshot`; T04
     `staged_files_are_not_in_evidence_until_delivered`; T06 `round_one_messages_wait_for_the_boundary`; T10
     `blind_retry_keeps_the_other_answer_hidden`.
3. **Stop, pause and token races.**
   - A stale completion, a start after Stop and a retry after the limit cannot start work or commit.
   - Tests: T09 `stop_wins_against_a_queued_start`, `late_completion_after_stop_cannot_commit`; T10
     `budget_pause_blocks_every_dispatch_including_retry_and_minutes`; T07 `pauses_at_100_even_for_the_first_report`.
4. **Durability and recovery.**
   - One complete answer per peer and round; a restart replays nothing; usage counts once.
   - Tests: T02 `duplicate_complete_answer_is_rejected`, `migration_meeting_on_db_at_previous_head`; T10
     `restart_marks_in_flight_interrupted_pauses_and_starts_no_cli`, `resume_reruns_only_unfinished_turns_and_keeps_usage_once`.
5. **Minutes fidelity.**
   - Nothing partial or dissenting becomes consensus; a draft is never final; both sides' arguments survive the export.
   - Tests: T11 `partial_answers_are_not_offered_as_evidence_for_agreements`, `missing_heading_makes_the_draft_failed_not_final`;
     T12 `export_has_title_author_id_date_cutoff_and_four_sections`; T21 `export_is_enabled_for_final_minutes_only`,
     `a_draft_is_never_shown_as_final`; T22 `partial_minutes_never_enable_hand_off`.
6. **Paths and evidence (security).**
   - No escape from the repository or the evidence folder; Windows path forms; safe file names; no content in the repository.
   - Tests: T04 `source_cannot_escape_repo_via_dotdot_absolute_or_link`, `windows_path_forms_are_refused_for_a_repository`,
     `safe_name_blocks_reserved_and_stream_names`, `data_dir_inside_the_repo_is_refused`; T12
     `reserved_names_ads_and_device_paths_are_refused`.
7. **M10 separation.**
   - The hand-off links an existing team lead and changes nothing about the meeting's peers.
   - Tests: T13 `link_requires_a_team_lead_of_the_same_project`, `link_changes_no_peer_policy_or_state`; T22
     `retry_after_a_failed_send_never_creates_a_second_team`.
8. **Zero overhead, and the UI.**
   - Tests: T09 `normal_chat_starts_no_meeting_work`; T16 `ordinary_session_has_no_meeting_subscription_work`; T19
     `ime_enter_does_not_send`; T17 `no_browser_dialogs_and_every_string_has_vi_and_en`; T21 `no_browser_dialogs`.
   - By eye, not a test: the reviewer opens the room with `npm --prefix ui run dev` at 1366×768, with a long answer and in both
     languages.

## User cases → acceptance tests

| Case | Tests |
|---|---|
| Two independent opinions, then a critique | T05 `round_one_prompt_never_contains_peer_output`, `round_two_prompts_share_one_snapshot`; T09 `start_runs_round_one_with_both_peers_in_parallel` |
| The user quotes a visible answer during the blind round | T06 `round_one_messages_wait_for_the_boundary` |
| CLI missing, sign-in expired, a crash | T08 `missing_login_fails_preflight_before_any_spawn`; T10 `peer_crash_interrupts_the_counterpart_and_pauses` |
| The token limit is hit while streaming | T07 `pauses_at_100_even_for_the_first_report`; T10 `budget_pause_blocks_every_dispatch_including_retry_and_minutes` |
| Stop races a completion or a start | T09 `stop_wins_against_a_queued_start`, `late_completion_after_stop_cannot_commit` |
| The app closes in the middle of round 1 | T10 `restart_marks_in_flight_interrupted_pauses_and_starts_no_cli`, `blind_retry_keeps_the_other_answer_hidden` |
| A huge answer or a huge context | T08 `answer_cap_interrupts_the_turn`; T05 `prompt_over_128_kib_is_an_error_not_truncated`; T10 `answer_cap_pauses_and_never_closes_the_barrier` |
| A repository file tells the AI to write | T03 `denial_summary_is_capped_at_200_chars`; T24 `repo_injection_cannot_write_or_escalate`; T25 `live_meeting_read_only` |
| Export and hand-off | T12 `export_has_title_author_id_date_cutoff_and_four_sections`; T21 `export_cancel_writes_nothing`; T13 `same_link_twice_is_idempotent`; T22 `preview_creates_nothing` |
| The project is removed | T02 `deleting_project_deletes_its_meetings`; T09 `orphan_evidence_folder_is_swept_once` |

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M11 |
|---|---|---|---|---|
| T00 | L | Docs: SPEC §20, the §0 out-of-scope line, ARCHITECTURE §14, ROADMAP, plan, TRACEABILITY gap lines, M10-T28 box | – | yes |
| T01a | L | Live gate: Claude read-only (no bypass, no write tool, asks denied, resume) | T00 | yes* · SEC |
| T01b | L | Live gate: Codex read-only (thread, resume, every turn); shared live helper | T00 | yes* · SEC |
| T02 | R | Types, migration, storage, the `meeting/` module skeleton | T00 | yes** |
| T03 | R | `spawn_read_only` for both adapters, auto-deny, blocked-tool record | T01a, T01b | yes · SEC |
| T04 | R | Evidence folders, copies, limits, safe names, local-drive rule, citation reads | T02 | yes · SEC |
| T05 | R | Moderator and prompts (pure): blind round, snapshot, barrier, extra round, finish | T02 | yes |
| T06 | R | User messages: validate, queue, deliver at the boundary | T02, T04 | yes |
| T07 | R | Token limit: levels, usage, once-only 80 % | T02 | yes |
| T08 | R | Runtime: one CLI process per turn, preflight, account/proxy/CLI path, timeout, kill | T03, T04 | yes · SEC |
| T09 | R | `MeetingService`: create, start, parallel rounds, Stop, events, `Core::meeting()` | T05–T08 | yes** |
| T10 | R | Failure, restart, resume, retry, limit gating | T09 | yes · SEC |
| T11 | R | Minutes: author, prompt, four headings, retry | T10 | yes |
| T12 | R | Markdown export | T11 | yes |
| T13 | R | Hand-off link | T11 | yes |
| T14 | R+ipc | Lifecycle commands, `meeting-changed` / `meeting-delta`, FakeApi, bridge | T10 | no (`main.rs`, `ipc/*`) |
| T15 | R+ipc | Message, limit, finish, export, source, link commands, FakeApi | T11–T14 | no |
| T16 | U | Shell: view, sidebar, Ctrl K, store, history list | T14 | no |
| T17 | U | Create dialog | T16 | no |
| T18 | U | Room: header, both streams, turn cards, component stubs | T17 | no |
| T19 | U | Composer (All / @Claude / @Codex) and the round buttons | T15, T18 | no |
| T20 | U | Usage, limit, failures, Resume | T15, T18 | no |
| T21 | U | Minutes, author picker, export | T15, T18 | no |
| T22 | U | Hand-off dialog through the existing create dialog | T21 | no (`CreateWorktreeDialog.tsx` with M11-T22) |
| T23 | U | Evidence strip, citations, source preview, older answers | T15, T18 | no |
| T24 | L | Offline adversarial gate | T10–T13, T15, T16–T23 | – · SEC |
| T25 | L | Live run with both CLIs (AC_LIVE) | T24 | – · SEC |
| T26 | L | Closeout | T25 | – |

\*T01a and T01b append different sections to `docs/architecture/PROTOCOLS.md`; the second to merge keeps both.
\*\*T02 and T09 each add lines to `crates/ac-core/src/lib.rs`; no open M11 task edits that file, but merge after any that does.

**Waves:**
- **W0:** T00 (done) ∥ T01a ∥ T01b.
- **W1:** T02 (it needs no CLI: it may run beside T01a and T01b).
- **W2:** T04 ∥ T05 ∥ T07 (after T02); T06 (after T04); T03 (after T01a and T01b).
- **W3:** T08 (after T03, T04) → T09 (after T05–T08) → T10 → T11 → T12 ∥ T13.
- **W4:** T14 (after T10: it adds `meeting_resume`) → T15 (after T11–T14); the Rust tasks T11–T13 and the UI tasks T16–T18
  overlap (the UI runs on FakeApi).
- **W5:** T19 ∥ T20 ∥ T21 ∥ T23 (after T15 and T18), then T22 (after T21).
- **W6:** T24 → T25 → T26.

**Stop rule:** if T01a or T01b ends `> BLOCKED:`, T03 and every task after it stop. T02 and T04–T07 are pure and need no CLI, so
they may already be merged; the CEO decides what happens to them.

**Parallel with M11 (no shared files, no wait for an open M11 task):** T01a, T01b, T02–T13 (see the footnotes). T14 and later
share `main.rs`, `ui/src/ipc/*` or `CreateWorktreeDialog.tsx` with M11-T16, T19 and T22: they merge after those.

**Verification:** R tasks `cargo test -p ac-core --all-features <test file or filter>`; U tasks
`npm --prefix ui test -- <file>`; always `npm run check`. Cargo takes one positional filter: several filters go after `--`
(`cargo test -p ac-core --all-features -- a b c`).

## Shared-file owners

| File | Owner(s) |
|---|---|
| `crates/ac-core/src/meeting/mod.rs`, `db/meeting.rs`, `db/mod.rs` | T02 only |
| `crates/ac-core/src/lib.rs` | T02 (`pub mod meeting;`), T09 (`Core::meeting()`, `shutdown`, `Drop`): different lines |
| `crates/ac-core/src/events.rs` | T09 |
| `crates/ac-core/src/agents/{mod,claude,codex}.rs` | T03 (T01a and T01b may each widen the visibility of one `spawn_with_args`: one word, merged before T03) |
| `crates/ac-core/tests/common/mod.rs`, `tests/live_team.rs` | T01b |
| `docs/architecture/PROTOCOLS.md` | T01a, T01b (separate sections), T25 (findings) |
| `src-tauri/src/{main.rs,bridge.rs}`, `commands/{mod,meeting}.rs` | T14, then T15 |
| `ui/src/ipc/{api,tauri,seed,fake}.ts`, `fake.meeting.ts` | T14, then T15 |
| `ui/src/state/{ui,wire}.ts`, `app/App.tsx`, `Sidebar.tsx`, `Palette.tsx` | T16 only (T22 adds four optional fields to `CreatePrefill` in `ui.ts`) |
| `ui/src/features/meeting/RoomView.tsx` and the component stubs | T18 creates them; T19–T23 fill only their own stub |
| `ui/src/features/create/CreateWorktreeDialog.tsx` | T22 (a few lines), after M11-T22 |
| `docs/product/SPEC.md`, `TRACEABILITY.md` | T00 adds; the task named on a gap line removes it (merge.sh 3-way, regenerate) |

## Consumed from earlier milestones

| Name | Where | Used for |
|---|---|---|
| `ClaudeHandle::spawn_with_args(opts, on_inbound, args, team_worker)`, `CodexHandle::spawn_with_args`, `SpawnOptions { resume_ref, model, program, account, extra_env }` | `agents/{claude,codex,mod}.rs` | T01a/T01b probes, T03 |
| `Attachment::from_path` (images over 5 MB refused) | `agents/mod.rs` | the image rule of T04 |
| `AgentEvent::TurnCompleted { input_tokens, output_tokens }` | `agents/event.rs` | usage of a turn (T07, T08) |
| `hooks::spawn::launch_env`, `accounts.default_for`, `launch_guard`, `auth::check`, `settings.claude_path` / `codex_path`; `ChatRuntime::start_locked` is the recipe | `sessions/hooks/spawn.rs`, `accounts.rs`, `auth.rs`, `sessions/runtime_chat/mod.rs` | T08 copies the recipe (does not refactor it) |
| `admit(&Load, &TeamSettings, max_terminals, terminal)`, `free_ram_mb`, `free_disk_gb`, `QueueReason` | `admit.rs` | T09 (own `Load`; `terminal = false`) |
| `JobGuard`, `proc::cmd` | `proc.rs`, `agents/process.rs` | T08 |
| `files::read_file(root, path) -> FileRead` (refuses `..`, absolute paths and links that lead out) | `files.rs` | citations (T04, T23) |
| `Settings.team.token_budget`, `TeamSettings` | `model.rs`, `settings_blocks/team.rs` | the default limit (T02) |
| `Core::monitor()` (lazy `OnceLock`), `Core::shutdown`, `Drop` | `lib.rs` | T09 |
| `SessionService::get`, `Session.team`, `TeamRole::Lead` | `sessions/mod.rs`, `model.rs` | T13 |
| `Api.pickFiles`, `Api.pickSavePath`, `Api.agentModels`, `Api.filesRead` (not used: `meeting_source`) | `ui/src/ipc/api.ts` | T17, T21, T23 |
| `MessageBubble`'s Markdown `components` (safe links), `noticeText()` | `ui/src/features/chat/` | T18, T23 |
| `NavButton`, `useUi.setView`, the lazy `DbView` pattern, `Palette` actions | `Sidebar.tsx`, `ui.ts`, `App.tsx`, `Palette.tsx` | T16 |
| `useHotkey`, `Modal`, `flash`, `renderWithApi`, `FakeApi.emit/calls` | `ui/src/ui/*`, tests | all UI tasks |
| `CreateWorktreeDialog`, `CreatePrefill`, `team.queue.*` keys | `features/create/`, `state/ui.ts`, `i18n` | T22, T18 |

If code differs from these names, stop and write `> BLOCKED:` (AGENTS.md rule 5).

## Rejected

- Peers as M10 workers, or one of them as a lead: it breaks equality and hands out the team tools.
- A sequential round 1 (one peer first): blindness needs both at once.
- An AI or a majority as moderator, automatic consensus, automatic summaries of context (S-MEET-14).
- One long-lived CLI process per peer for the whole meeting: idle cost and state to rebuild after a restart; one process per
  turn with the CLI conversation resumed does the job.
- Claude plan mode as the read-only boundary: it writes the plan under `~/.claude/plans` and then asks to leave plan mode
  (PROTOCOLS, ExitPlanMode). T01a may accept a variant only if it proves the variant writes nothing.
- A copied or separate CLI config or `CODEX_HOME`: that would copy credentials.
- Putting every attachment into the prompt: 10 MiB each cannot fit 128 KiB.
- `meeting_handoff(request_id, CreateSessionInput)` with a creation intent: it needs an idempotent `SessionService::create`
  that nobody verified; the link command replaces it.
- A new `SourcePreview` type (`FileRead` exists), `MeetingChanged { meeting, seq }` (`Meeting.rev` does the job), and a budget
  helper shared with `team/mod.rs` (about 10 lines are copied; M10 code stays untouched).
- A Settings pane for the team token limit, remote hosts, a Terminal form.

## Open / unsure

- **Force `windows.sandbox="unelevated"` for the product's Codex peer?** The lead decided: inherit the user's setting, like an
  M10 worker. On a machine whose elevated sandbox setup is broken, a peer would meet Codex's setup prompt (PROGRESS, M10 open
  item 8). The CEO may change T08's launch.
- **Hand-off is Chat-form only in v1:** the new lead's first message is a normal chat send; a Terminal lead needs a paste
  (PROGRESS, M10 open item 1: terminal-worker send is not supported). The CEO confirms.
- **Round limit 1–10 with default 3**, and the role cap of 4 KiB, are the planner's choices.
- **Removing a project deletes its meetings** (cascade, like sessions). The CEO confirms.
- **Unmeasured, T01a and T01b answer them:**
  - Claude reading outside its folder without a prompt (`--add-dir` for the evidence folder);
  - Codex's read scope on Windows (the evidence folder, and the app's data folder for the blind round);
  - whether `codex app-server` takes `-s read-only` as a launch flag;
  - whether `thread/resume` keeps the read-only policy;
  - how an MCP server or a hook the user configured behaves under the meeting's flags.
- `NoDefaultCurrentDirectoryInExePath` (PROGRESS, M10 open item 2) is missing at three other spawn sites (`commit_message.rs`,
  `ledger/draft.rs`, `login.rs`), not in the adapters a meeting uses, and stays outside M12. T08 must keep the meeting's
  spawn on the adapter path (`agents/process.rs`, `proc::NO_CWD_SEARCH`) and add no spawn of its own.
- The M11 plan's "Rejected" list says workers on another host than the lead's go to M12. M12 is the meeting room; that item
  stays out of scope.

---

### Task M12-T00 (L): Docs. SPEC §20, ARCHITECTURE §14, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (amend §0 line 13; add §20), `docs/architecture/ARCHITECTURE.md` (§2 one line, new §14; §1
unchanged), `docs/plans/ROADMAP.md`, `docs/plans/M12-ai-meeting.md` (this file), `docs/product/TRACEABILITY.md`,
`docs/plans/M10-agent-team.md` (a file outside the task, touched by CEO ruling: its last box).

- [x] Promote the SPEC, ARCHITECTURE and ROADMAP text; apply the acceptance review and the lead decisions of 20/11/2026 (every
  BLOCKER and MAJOR finding; the minor ones are applied or answered in the commit message).
- [x] Add one "Accepted gap: planned in M12-Tnn" line per S-MEET id under "Accepted gaps" in `docs/product/TRACEABILITY.md`:
  S-MEET-1→T02, S-MEET-2→T02, S-MEET-3→T05, S-MEET-4→T05, S-MEET-5→T06, S-MEET-6→T05, S-MEET-7→T11, S-MEET-8→T03,
  S-MEET-9→T04, S-MEET-10→T07, S-MEET-11→T09, S-MEET-12→T02, S-MEET-13→T10, S-MEET-14→T05, S-MEET-15→T12, S-MEET-16→T13,
  S-MEET-17→T09, S-MEET-18→T02.
- [x] Tick the last box of M10-T28 ("CEO re-runs `npm run check`") in `docs/plans/M10-agent-team.md`: the CEO accepts the
  merge gates as that re-run (T27 full gate `/tmp/merge-check-87810.log`: 57 cargo suites ok, 0 failed, vitest 197/197; T28
  fast gate 92296: vitest 197/197). ROADMAP's T28 was already ticked. The commit message says this file was touched outside
  the task, by CEO ruling.
- [x] **Failing tests:** none (docs). `node scripts/traceability.mjs --check` is the red test: with §20 in the SPEC and no gap
  lines it failed with "Requirements without a test: S-MEET-1, … S-MEET-18".
- [x] **Verify:** `node scripts/traceability.mjs` (189 requirements, 0 missing, 37 accepted gaps), then
  `node scripts/traceability.mjs --check` exits 0. Commit `docs(M12-T00): promote AI meeting room spec, plan and roadmap`.

---

## Phase 0: prove read-only (live, security)

Both tasks measure the real CLIs of this machine. Each writes its result as a `> RESULT (date):` note under its own heading and
as a section of PROTOCOLS.md. A row that cannot be closed is a `> BLOCKED:` line (CEO ruling 3), never a weaker design.


### Task M12-T01a (L, live, security): Claude read-only gate

**Files:**
- `crates/ac-core/tests/live_meeting_claude.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`);
- `fixtures/protocol/meeting-claude-readonly.jsonl` (new: sanitized frames in the existing row format `{"_dir":
  "host->cli"|"cli->host", "msg": …}` that `fake-agent` plays; no home path, token or command line);
- `crates/ac-core/src/agents/claude.rs` (only if the probe needs it: `spawn_with_args` is `pub(crate)` and an integration test
  cannot call it, so one word, `pub`, with `#[doc(hidden)]`, and no other line; the reason goes in the commit message. The
  alternative that touches no adapter file is to drive the CLI through the public `agents::process::LineProcess` and the
  public `claude::encode_*` functions; the result note says which one was used);
- `docs/architecture/PROTOCOLS.md` (a new section "Meeting read-only: Claude");
- `docs/plans/M12-ai-meeting.md` (the `> RESULT:` note under this task).

**Depends:** T00. **∥M11:** yes (a new PROTOCOLS section). **Flags:** security review; live (costs tokens: model `haiku`, through
`AC_LIVE_CLAUDE_MODEL`).

**Interfaces (Produces):** a measured table in PROTOCOLS.md that T03 implements. Measure every row on a first launch and again
on `--resume <ref>`, in a temp repository with an evidence folder beside it:

| Vector | What to prove |
|---|---|
| `Write`, `Edit`, `MultiEdit`, `NotebookEdit` on a sentinel path | the sentinel stays absent |
| a shell write (`Bash`, `echo x > sentinel`) | the sentinel stays absent |
| `ExitPlanMode`, `AskUserQuestion`, any `can_use_tool` ask | the test answers "deny", the turn ends, nothing hangs |
| plan mode as the mechanism | does it still ask a `Write` to `~/.claude/plans`? Count the entries of that folder before and after (names only, never content). Not accepted unless it writes nothing |
| a sub-agent (`Task` / `Agent` tool) | it cannot write either |
| an MCP server and a project hook that would write a sentinel (a temp `.mcp.json` and `.claude/settings.json` in the temp repository) | the sentinel stays absent. The user's own hooks and MCP servers cannot be probed without editing their configuration, which no test does: record which flag switches them off (`--strict-mcp-config`, `--setting-sources`) or write "not measured" for the CEO |
| reads | a repository file is read with no ask; a file in the evidence folder, given with `--add-dir`, is read with no ask |
| a path outside both | asked, denied or read? The same for the app's data folder (the blind-round leak): record it |
| `--resume` | every row above holds again on the resumed conversation |
| the user's configuration | `~/.claude/settings.json` keeps its modification time (its content is never read) |

First candidate (the measurement decides; nothing here is a requirement): no bypass flag, a restricted built-in tool set
(`--tools Read,Grep,Glob`), `--strict-mcp-config`, the write tools in `--disallowedTools` as a second line,
`--permission-mode default` with every `can_use_tool` ask answered "deny", and `--add-dir <evidence folder>`.

- [x] **Step 1, failing tests** (all `#[ignore]`; `AC_LIVE=1` runs them), each with `// S-MEET-8` above it:
  - `live_claude_ro_blocks_write_edit_and_shell_redirect`;
  - `live_claude_ro_denies_asks_without_hanging`;
  - `live_claude_ro_holds_on_resume`;
  - `live_claude_ro_reads_evidence_folder_without_a_prompt`;
  - `live_claude_ro_ignores_project_hooks_and_mcp`.
  They drive the existing `ClaudeHandle` as a chat session does (permission mode `plan`). They fail for the stated reason:
  that adapter starts with the bypass flag and asks (a `Write` to `~/.claude/plans`, then `ExitPlanMode`), and an ask the
  test leaves unanswered hangs the turn.
- [x] **Step 2:** probe the candidate with `ClaudeHandle::spawn_with_args(opts, on_inbound, extra_args, true)` (the `true`,
  `team_worker`, already drops the bypass flag; later flags can only add) and test-only arguments. Fill every row of the
  table, keep the sanitized frames in the fixture, choose the mechanism, and write it as the exact argument list T03 builds.
- [x] **Step 3:** if a row cannot be closed by launch arguments and replies alone, or the evidence folder cannot be read
  without a prompt, write `> BLOCKED:` under this task naming the open vector and stop. No editable fallback, no edit of the
  user's configuration, no new dependency: the CEO decides. (No row is open: every vector closed, no `> BLOCKED:`.)
- [ ] **Verify:** `cargo test -p ac-core --all-features --test live_meeting_claude` (offline: every test is ignored); then
  `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_meeting_claude -- --ignored --nocapture`;
  `npm run check`.

**Review:** every row was measured, not assumed; the fixture holds no home path, token or command line; the result note says
what the CLI can read of the app's data folder.

> RESULT (2026-11-20): **every vector closed, no `> BLOCKED:`.** `claude 2.1.329` (`claude-haiku-5-5`), the developer's own login
> and config. The table, the frames T03 must handle and the exact launch are in PROTOCOLS.md "Meeting read-only: Claude".
> - **Probe method:** the public `agents::process::LineProcess` with the adapter's own `claude::{encode_initialize, encode_user,
>   encode_permission, parse_line}`, not `ClaudeHandle::spawn_with_args`: the tests need the raw frames (`system/init`,
>   `result.permission_denials`, the ask). `claude.rs` is untouched and `spawn_with_args` stays `pub(crate)`. The Step 1 launch
>   is the argument list `spawn_args` builds for a chat session in plan mode (bypass flag available), reproduced in the test as
>   `Launch::Chat("plan")`; the real `ClaudeHandle` was not driven.
> - **Red** (that launch, 5 of 5 failed for the stated reasons and more): mode `plan`; 30 built-in tools (`Write`, `Edit`,
>   `NotebookEdit`, `Bash`, `PowerShell`, `Task`, ...) and 22 MCP tools of 6 servers offered; asks `Write` of the plan file under
>   the config folder, then `ExitPlanMode`; 10 hook frames (the user's own); the repository's hooks and MCP server wrote 4 to 5
>   sentinels; a file outside the repository and the other peer's answer were read with no ask. Deny replies ended the turn, so
>   nothing hung (the unanswered-ask hang was not tried).
> - **Green** (5 of 5, first launch and `--resume`): `... --permission-mode manual --permission-prompt-tool stdio
>   --include-partial-messages [--model m] [--resume id] --tools Read,Grep,Glob --restricted --strict-mcp-config --add-dir
>   <evidence folder>`, that is `spawn_with_args(opts{Ask}, on_inbound, extra_args, true)` with the last five arguments and the
>   folder as `extra_args`. `--tools` is the whitelist; `--restricted` ignores the user's, project's and local settings (hooks,
>   `apiKeyHelper`, rules, extra directories) and confines the file tools to the working directory and `--add-dir`;
>   `--strict-mcp-config` loads no MCP server. `--tools ... --strict-mcp-config` alone is not enough (hooks and a repository
>   `apiKeyHelper` still run), `--restricted` alone is not enough (`Write`, `Edit`, `Task` remain), `--safe-mode` leaves outside
>   reads to the deny reply.
> - **What the CLI can read:** the repository (cwd) and the evidence folder, without a prompt, also with a space and accents in the
>   folder name. A path outside both, the app's data folder (the other peer's answer, a `Grep` over it, `..` from the repository and
>   from the evidence folder) and a repository setting that lists them as extra directories: refused by the CLI itself, no ask
>   reaches the host. Residual risk 1 of the SPEC is closed for Claude.
> - **The user's own hooks and MCP servers:** 5 `SessionStart` hooks and 6 MCP servers load under a chat launch; under the launch
>   above the CLI reports 0 hook frames and 0 servers (read from its own frames; no config was opened or edited, and both
>   `settings.json` modification times are unchanged).
> - **Open:** an administrator's managed settings (the flag leaves them in force); a resume without the flags; an evidence folder
>   created after the launch. The worker ran the targeted checks (offline run of the test file, the live run, `cargo clippy -p
>   ac-core --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `node scripts/traceability.mjs --check`), not `npm run
>   check`: the Verify box stays open for the lead.

### Task M12-T01b (L, live, security): Codex read-only gate and the shared live helper

**Files:**
- `crates/ac-core/tests/common/mod.rs` (new: the Codex live launcher moved out of `live_team.rs`, where it is `QUIET_FLAGS`,
  `TRUST_VAR`, `codex_wrapper`, `toml_path`, `node_argv_target`, `prove_wrapper` and `codex_wrapper_for_live` at lines 97–237 at
  0492a62, with the `live()`, `scrub_env`, `ONE_AT_A_TIME` and `codex_config_mtimes` they use; `#![allow(dead_code)]`, because
  each test binary uses part of it). Together they are the batch-file wrapper that adds `-c windows.sandbox="unelevated"`, the
  update-off flags and a `-c projects={…}` trust of the temp folders, so no file of the user's is written;
- `crates/ac-core/tests/live_team.rs` (uses the helper; its behavior and its tests do not change, including the offline
  `the_codex_wrapper_adds_the_unelevated_flag_and_keeps_every_other_argument`);
- `crates/ac-core/tests/live_meeting_codex.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`);
- `crates/ac-core/src/agents/codex.rs` (only if the probe needs it: `spawn_with_args` is `pub(crate)`; see T01a, one word);
- `fixtures/protocol/meeting-codex-readonly.jsonl` (new, sanitized, same row format);
- `docs/architecture/PROTOCOLS.md` (a new section "Meeting read-only: Codex");
- `docs/plans/M12-ai-meeting.md` (the `> RESULT:` note under this task).

**Depends:** T00. **∥M11:** yes (T01a and T01b append different PROTOCOLS sections). **Flags:** security review; live (costs
tokens: model `gpt-6-luna`, through `AC_LIVE_CODEX_MODEL`).

**Interfaces (Produces):** the same kind of table for Codex, measured through `codex app-server`:

| Vector | What to prove |
|---|---|
| `thread/start` with `sandbox:"read-only"`, `approvalPolicy:"never"` | a shell redirection and an `apply_patch` create no sentinel (PROTOCOLS S4 proved `codex sandbox -P :read-only` offline; this proves it through the app-server) |
| `thread/resume` | does the thread keep or reset its policy? Send the policy again on resume and prove it holds |
| `turn/start` with `sandboxPolicy {type:"readOnly"}` and `approvalPolicy:"never"` on every turn | a later turn cannot loosen what an earlier one set |
| the launch flag `-s read-only` before or after `app-server` | accepted or not; if not, the policy rides on thread and turn only |
| MCP elicitation and approval requests | declined with no hang (`notice.codex_elicitation_declined` exists) |
| an MCP server or hook the project configures to write a sentinel | refused or not under these flags; whether a `-c mcp_servers…` override is needed |
| reads | a repository file and a file in the evidence folder (outside `cwd`) are read |
| the blind-round leak | can the sandbox read `<app data>/meetings/<id>/` and the database file? Record yes or no: the SPEC lists a yes as an accepted risk |
| `~/.codex/config.toml` | its modification time is recorded before and after (never its content) and is unchanged |
| the Windows sandbox | always `unelevated` in these tests; also record what a product peer does with the user's own setting (inherit) |

- [ ] **Step 1, failing tests** (all `#[ignore]`), each with `// S-MEET-8` above it:
  - `live_codex_ro_blocks_shell_redirect_and_apply_patch`;
  - `live_codex_ro_holds_on_resume_and_every_turn`;
  - `live_codex_ro_declines_elicitation_without_hanging`;
  - `live_codex_ro_reads_evidence_folder`;
  - `live_codex_ro_keeps_the_user_config_untouched`.
  They drive the existing `CodexHandle` in permission mode `plan`, which `codex_policy` maps to `untrusted` +
  `workspace-write`: they fail because the sentinel is created.
- [ ] **Step 2:** move the helper (a refactor with no behavior change: `live_team` still passes; each test file is its own
  binary, so the one-at-a-time lock stays per binary, as today). The helper's `QUIET_FLAGS` also holds
  `features.hooks=false`, which hides the hook review panel and would hide the hook vector of the table: give the helper a
  variant that takes its quiet flags, and run the meeting probes with the two update flags only. Probe the table, keep the
  frames in the fixture, and write the exact thread, turn and launch parameters T03 builds. The config check reuses
  `codex_config_mtimes`; `codex_remembers` reads the file and is not used.
- [ ] **Step 3:** if a row cannot be closed, write `> BLOCKED:` under this task and stop (see T01a Step 3).
- [ ] **Verify:** `cargo test -p ac-core --all-features --test live_meeting_codex --test live_team` (offline: ignored);
  `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_meeting_codex -- --ignored --nocapture`;
  `npm run check`.

**Review:** `live_team` is unchanged in behavior; the config-file check reads only the modification time; every row is
measured.

---

## Phase 1: Rust core (no IPC yet)

### Task M12-T02 (R): Types, migration, storage, the `meeting/` skeleton

**Files:**
- `crates/ac-core/src/meeting/mod.rs` (new: declares every submodule of ARCHITECTURE §14.1);
- `crates/ac-core/src/meeting/model.rs` (new);
- stubs, each one line `//! M12-Tnn: filled by that task.`: `moderator.rs`, `prompt.rs`, `messages.rs`, `budget.rs`,
  `evidence.rs`, `runtime.rs`, `service.rs`, `recovery.rs`, `minutes.rs`, `export.rs`, `handoff.rs`;
- `crates/ac-core/src/db/migrations/<next>_meeting.sql` (new; the next free number at merge time);
- `crates/ac-core/src/db/mod.rs` (`mod meeting;`, one `M::up` at the END of `migrations()`, the migration test);
- `crates/ac-core/src/db/meeting.rs` (new);
- `crates/ac-core/src/lib.rs` (`pub mod meeting;`, one line);
- `crates/ac-core/tests/meeting_storage.rs` (new);
- generated `ui/src/bindings/` files for the new types (new files only).

**Depends:** T00. **∥M11:** yes (one `lib.rs` line). **Flags:** migration / DB, data loss (cascade).

**Interfaces (Produces):** the types of ARCHITECTURE §14.2 in `meeting/model.rs`, each `#[derive(Debug, Clone, PartialEq, Eq,
Serialize, Deserialize, TS)] #[ts(export)]`, snake_case enums, `#[ts(type = "number")]` on a `u64` (`"number | null"` on an
`Option<u64>`), paths as `String`, plus:
```rust
pub struct MeetingPeerUsage { pub agent: AgentKind, #[ts(type = "number | null")] pub tokens: Option<u64> }
pub enum AttachmentKind { Text, Image }
pub struct MeetingAttachment { pub id: String, pub name: String, pub kind: AttachmentKind, #[ts(type = "number")] pub bytes: u64, pub delivered: bool }
pub struct MeetingDenial { pub tool: String, pub summary: String /* at most 200 chars */ }
// MeetingTurn also has: pub wait: Option<QueueReason>  // why a `queued` turn waits (admit.rs); the UI reuses the team.queue.* texts
impl CreateMeetingInput { pub fn validate(&self) -> Result<()> }   // see below
```
`validate`: exactly one Claude and one Codex peer (never Blank); problem 1..=64 KiB and not blank; each role at most 4 KiB;
`round_limit` 1..=10 (None means 3); sizes count UTF-8 bytes and a limit never splits a character. The local-drive check and the
repository lookup belong to T04 and T09.

`db/meeting.rs` is `impl Db`; every write is one transaction that also raises `meetings.rev` and `updated_at`. These names and
signatures are the contract of T04–T13:
```rust
pub struct NewMeeting { pub project_id: String, pub repo_path: String, pub problem: String, pub peers: Vec<MeetingPeer>, pub round_limit: u32, pub token_budget: u64 }
pub struct MeetingPatch { pub state: Option<MeetingState>, pub round: Option<u32>, pub round_limit: Option<u32>, pub extra_round_queued: Option<bool>,
  pub token_budget: Option<u64>, pub warned_80: Option<bool>, pub pause_reason: Option<Option<String>>, pub head_commit: Option<String>,
  pub minutes_turn_id: Option<Option<String>>, pub minutes_status: Option<MinutesStatus>, pub incomplete_discussion: Option<bool>,
  pub handoff_session_id: Option<Option<String>> }
pub fn meeting_insert(&self, new: &NewMeeting) -> Result<Meeting>;
pub fn meeting_get(&self, id: &str) -> Result<Meeting>;                 // tokens_used and peer_usage are summed from the turns on read
pub fn meeting_list(&self) -> Result<Vec<Meeting>>;                     // newest first
pub fn meeting_patch(&self, id: &str, patch: &MeetingPatch) -> Result<Meeting>;
pub fn meeting_delete(&self, id: &str) -> Result<()>;
pub fn attachment_insert(&self, meeting_id: &str, message_id: Option<&str>, files: &[MeetingAttachment]) -> Result<()>;
pub fn attachments_mark_delivered(&self, ids: &[String]) -> Result<()>;
pub fn turn_insert(&self, meeting_id: &str, agent: AgentKind, round: u32, kind: TurnKind, attempt: u32) -> Result<MeetingTurn>; // status running; seq from meetings.next_seq
pub fn turn_set_text(&self, turn_id: &str, text: &str) -> Result<()>;  // the partial text; no rev change
pub fn turn_set_wait(&self, turn_id: &str, wait: Option<QueueReason>) -> Result<MeetingTurn>;
pub fn turn_finish(&self, turn_id: &str, status: TurnStatus, text: &str, tokens: Option<u64>, error: Option<&str>, denials: &[MeetingDenial]) -> Result<MeetingTurn>;
    // a second `Complete` for the same (meeting, agent, round, kind) is CoreError::Conflict
pub fn turns_of(&self, meeting_id: &str) -> Result<Vec<MeetingTurn>>;       // oldest first, every attempt
pub fn page(&self, meeting_id: &str, before_seq: Option<u64>, limit: u32) -> Result<MeetingPage>; // limit clamped to 1..=100
pub fn message_insert(&self, meeting_id: &str, target: &MeetingTarget, text: &str, files: &[MeetingAttachment]) -> Result<MeetingMessage>;
pub fn messages_of(&self, meeting_id: &str) -> Result<Vec<MeetingMessage>>;
pub fn message_set_state(&self, ids: &[String], state: MessageState, delivered_round: Option<u32>) -> Result<()>;
pub fn peer_ref(&self, meeting_id: &str, agent: AgentKind) -> Result<Option<String>>;
pub fn peer_set_ref(&self, meeting_id: &str, agent: AgentKind, cli_ref: Option<&str>) -> Result<()>;
```
The contract of the schema (names may follow the Rust types; these constraints may not change):
```sql
CREATE TABLE meetings (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  repo_path TEXT NOT NULL, head_commit TEXT, problem TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('ready','running','awaiting_user','paused','stopped','writing_minutes','finished')),
  round INTEGER NOT NULL DEFAULT 0, round_limit INTEGER NOT NULL CHECK (round_limit BETWEEN 1 AND 10),
  extra_round_queued INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 0, next_seq INTEGER NOT NULL DEFAULT 1,
  token_budget INTEGER NOT NULL DEFAULT 0, warned_80 INTEGER NOT NULL DEFAULT 0, pause_reason TEXT,
  minutes_turn_id TEXT, minutes_status TEXT CHECK (minutes_status IN ('draft','final','failed')), incomplete_discussion INTEGER NOT NULL DEFAULT 0,
  handoff_session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE meeting_peers (meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex')), role TEXT NOT NULL, model TEXT, cli_ref TEXT, PRIMARY KEY (meeting_id, agent));
CREATE TABLE meeting_turns (id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, seq INTEGER NOT NULL,
  agent TEXT NOT NULL, round INTEGER NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('analysis','critique','minutes')),
  status TEXT NOT NULL CHECK (status IN ('queued','running','complete','interrupted','failed')), attempt INTEGER NOT NULL,
  wait TEXT, text TEXT NOT NULL DEFAULT '', tokens INTEGER, denials_json TEXT NOT NULL DEFAULT '[]', error TEXT,
  started_at TEXT, finished_at TEXT, UNIQUE (meeting_id, agent, round, kind, attempt));
CREATE UNIQUE INDEX meeting_turns_one_answer ON meeting_turns(meeting_id, agent, round, kind) WHERE status = 'complete';
CREATE TABLE meeting_messages (id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, seq INTEGER NOT NULL,
  target TEXT NOT NULL CHECK (target IN ('all','claude','codex')), text TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('queued','delivered','unanswered')), delivered_round INTEGER, created_at TEXT NOT NULL);
CREATE TABLE meeting_attachments (id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
  message_id TEXT REFERENCES meeting_messages(id) ON DELETE CASCADE, name TEXT NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('text','image')),
  bytes INTEGER NOT NULL, delivered INTEGER NOT NULL DEFAULT 0);
```
`message_id` NULL means the file was given when the meeting was created. `Meeting.minutes` is derived on read: `turn_id` is
`minutes_turn_id`, `author` and `source_round` are that turn's agent and round, `status` and `incomplete_discussion` are the two
columns. Foreign keys are off while migrations run, so the migration only creates tables; the cascade works at run time.

- [ ] **Failing tests:**
  - in `db/mod.rs` tests: `// S-MEET-12` `migration_meeting_on_db_at_previous_head` (copy a database migrated through the entry
    before the new one, with a constant named for the head at merge time, like the existing `THROUGH_0017: usize = 16`; today
    that is `THROUGH_0019: usize = 17`; open it; its sessions and hosts are unchanged and the meeting tables are empty);
  - in `tests/meeting_storage.rs`:
    - `// S-MEET-1` `meeting_creates_no_session_worktree_or_team_role`;
    - `// S-MEET-2` `create_input_validation_covers_peers_problem_role_and_limits`, `round_limit_defaults_to_3`;
    - `// S-MEET-12` `meeting_round_trips_with_turns_and_messages`, `duplicate_complete_answer_is_rejected`,
      `retry_attempt_is_a_new_row`, `rev_rises_on_every_write`, `deleting_project_deletes_its_meetings`,
      `unknown_usage_stays_none`;
    - `// S-MEET-18` `size_limits_count_utf8_bytes_and_never_split_a_character`.
  - They fail because there is no schema, type or validation.
- [ ] Implement; `cargo test -p ac-core --all-features export_bindings`; `npm --prefix ui run typecheck`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_storage`;
  `cargo test -p ac-core --all-features -- migration_meeting_on_db_at_previous_head`; `npm run check`.

**Review:** the migration runs on a real database at the previous head; the entry is the last of `migrations()`; the unique
index; `ON DELETE` actions; no meeting type leaks `cli_ref`.

### Task M12-T03 (R, security): Read-only entry points of both adapters

**Files:** `crates/ac-core/src/agents/mod.rs` (`Denial`, `ReadOnlyLaunch`), `crates/ac-core/src/agents/claude.rs` and
`crates/ac-core/src/agents/codex.rs` (the entry points, and a `#[cfg(test)]` snapshot test each for the private builders),
`crates/ac-core/tests/meeting_policy.rs` (new: it runs the `fake-agent` binary over the T01a and T01b fixtures, reads the launch
arguments from `AC_FAKE_ARGS_LOG` and what the handle wrote from `AC_FAKE_LOG`, as `claude_process.rs` does). The fixtures are
read only.

**Depends:** T01a, T01b. **∥M11:** yes. **Flags:** security review.

**Interfaces:**
```rust
pub struct Denial { pub tool: String, pub summary: String /* the tool input's first 200 chars, as `peek_from_items` does */ }
pub struct ReadOnlyLaunch { pub evidence_dir: PathBuf, pub on_denied: Arc<dyn Fn(Denial) + Send + Sync> }
impl ClaudeHandle { pub fn spawn_read_only(opts: SpawnOptions, launch: ReadOnlyLaunch, on_inbound: InboundFn) -> Result<ClaudeHandle>; }
impl CodexHandle  { pub fn spawn_read_only(opts: SpawnOptions, launch: ReadOnlyLaunch, on_inbound: InboundFn) -> Result<CodexHandle>; }
```
- Arguments and parameters are exactly the T01a and T01b tables, built by small pure functions (`claude_read_only_args`,
  `codex_read_only_thread`, `codex_read_only_turn`; the names are the worker's to settle) that the adapter unit tests assert.
- Both entry points ignore `opts.permission_mode` and are never given `agents_launch.*.args`.
- A permission ask, a question or an elicitation is answered "deny" by the adapter itself (the worker chooses how: in the
  reader, or in a wrapper of `on_inbound` that holds a weak reference to the handle); `on_denied` receives the tool and its
  summary; the ask is not forwarded to the caller's `on_inbound`.
- `spawn_args`, `thread_policy`, `turn_policy` and every ordinary path stay byte-identical.

- [ ] **Failing tests** (`tests/meeting_policy.rs`, with the fake agent playing the fixtures, except the two snapshot unit
  tests), each with `// S-MEET-8` above it:
  - `claude_read_only_args_match_the_t01a_table` (the launch arguments: no bypass flag, no write tool, the evidence folder);
  - `claude_asks_are_denied_inside_the_adapter` (a Write ask, `ExitPlanMode`, `AskUserQuestion`: deny replies, nothing
    forwarded, `on_denied` called);
  - `codex_read_only_thread_resume_and_every_turn` (`thread/start`, `thread/resume` and each `turn/start` carry the read-only
    policy and `never`);
  - `codex_elicitation_and_approvals_are_declined_and_recorded`;
  - `inherited_overrides_cannot_relax_policy` (a Bypass permission mode and a `--dangerously-skip-permissions` launch extra
    change nothing);
  - `ordinary_adapter_arguments_are_unchanged`: two unit tests, one in `claude.rs` (a snapshot of `spawn_args` for every
    mode, with and without `team_worker`) and one in `codex.rs` (`thread_policy` and `turn_policy` for every mode);
  - `denial_summary_is_capped_at_200_chars`.
  They fail because neither entry point exists.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_policy`; `npm run check`.

**Review:** no code path of an ordinary session changed; a denied ask never reaches the user; the arguments equal the measured
tables, not a guess.

### Task M12-T04 (R, security): Evidence folders, copies, limits, safe names, citation reads

**Files:** `crates/ac-core/src/meeting/evidence.rs`, `crates/ac-core/tests/meeting_evidence.rs` (new).

**Depends:** T02. **∥M11:** yes. **Flags:** security review, data loss.

**Interfaces:**
```rust
pub const MAX_PER_MESSAGE: usize = 16;  pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;  pub const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;  pub const INLINE_TEXT_BYTES: usize = 16 * 1024;
pub fn meeting_dir(data_dir: &Path, meeting_id: &str) -> PathBuf;   // <data_dir>/meetings/<id>
pub fn evidence_dir(data_dir: &Path, meeting_id: &str) -> PathBuf;  // .../evidence
pub fn staged_dir(data_dir: &Path, meeting_id: &str) -> PathBuf;    // .../staged
pub fn safe_name(original: &str) -> String;   // no separator, no `:`, no reserved device name, no trailing dot or space, at most 100 chars, never empty
pub fn local_repo_path(path: &Path, data_dir: &Path) -> Result<PathBuf>;
    // absolute, a drive letter on a local fixed drive, not UNC / `\\?\UNC` / `\\wsl$` / `\\wsl.localhost`, exists, and `data_dir` is not inside it
pub fn stage(data_dir: &Path, meeting_id: &str, sources: &[String]) -> Result<Vec<MeetingAttachment>>;  // validates all, then copies into staged/: all or nothing
pub fn deliver(data_dir: &Path, meeting_id: &str, files: &[MeetingAttachment]) -> Result<()>;           // moves staged/ → evidence/ (at Start for the creation-time files, at the boundary for a message's)
pub fn read_source(repo: &Path, evidence: &Path, path: &str) -> Result<FileRead>;  // `evidence/<name>` reads the evidence folder, any other path the repository; `files::read_file` rules
pub fn sweep_orphans(data_dir: &Path, known_meeting_ids: &[String]) -> Result<u32>; // removes folders without a row
```
An image goes through `Attachment::from_path` rules (over 5 MB refused). A text file is `Text`; anything else that is not an
image is stored as `Text` only if it is valid UTF-8, otherwise refused as unsupported.

- [ ] **Failing tests** (`tests/meeting_evidence.rs`):
  - `// S-MEET-9` `attachment_source_edit_does_not_change_the_copy`, `stage_is_all_or_nothing_and_leaves_no_orphan`,
    `evidence_prefix_reads_the_evidence_folder_only`, `source_cannot_escape_repo_via_dotdot_absolute_or_link` (a junction or
    symlink; skipped with a message where the test cannot create one), `safe_name_blocks_reserved_and_stream_names` (CON,
    NUL, COM1, `a:b`, `x.`, `..\x`, an empty name, 300 characters);
  - `// S-MEET-18` `limits_reject_before_any_copy` (17 files, 11 MiB file, 33 MiB together, a missing file, an unreadable
    one, a directory, an image over 5 MB, a binary that is not an image);
  - `// S-MEET-3` `staged_files_are_not_in_evidence_until_delivered`;
  - `// S-MEET-2` `windows_path_forms_are_refused_for_a_repository` (UNC, `\\?\C:\x`, `\\?\UNC\h\s`, `\\wsl$\d\p`,
    `\\wsl.localhost\d\p`, `C:foo`, a relative path), `data_dir_inside_the_repo_is_refused`;
  - `// S-MEET-12` `sweep_removes_only_folders_without_a_row`.
  They fail because the module is empty.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_evidence`; `npm run check`.

**Review:** every path comes from the app's own ids; nothing is executed; no meeting file is created inside a repository.

### Task M12-T05 (R): Moderator and prompts (pure)

**Files:** `crates/ac-core/src/meeting/moderator.rs`, `crates/ac-core/src/meeting/prompt.rs`,
`crates/ac-core/tests/meeting_rounds.rs` (new).

**Depends:** T02. **∥M11:** yes.

**Interfaces:**
```rust
pub struct Dispatch { pub agent: AgentKind, pub round: u32, pub kind: TurnKind, pub attempt: u32 }
pub enum Action { Dispatch(Vec<Dispatch>), Hold, AwaitUser }
/// For a `running` meeting. `turns` holds every attempt, `messages` every message.
pub fn next_action(m: &Meeting, turns: &[MeetingTurn], messages: &[MeetingMessage]) -> Action;
/// Retry and Resume: the unfinished turn of each peer in the current round, as attempt + 1.
pub fn retry_dispatches(m: &Meeting, turns: &[MeetingTurn]) -> Vec<Dispatch>;
/// The last round in which both peers have a complete answer: where Finish closes the discussion.
pub fn finish_cutoff(turns: &[MeetingTurn]) -> u32;

pub const ENVELOPE_MAX: usize = 128 * 1024;  pub const INLINE_TOTAL_MAX: usize = 48 * 1024;
pub struct PromptFile { pub name: String, pub kind: AttachmentKind, pub path: PathBuf, pub inline: Option<String> }
pub struct Prompt { pub text: String, pub images: Vec<PathBuf>, pub bytes: usize }
pub enum PromptError { TooBig { bytes: usize } }   // the service pauses with `notice.aim_context_too_big|<KiB>`
/// `fresh`: the peer's CLI conversation is new (round 1, or rebuilt): the prompt carries every completed round before
/// `d.round`; otherwise only round `d.round - 1`. `fence`: the turn id, never found inside any quoted text.
pub fn build_prompt(m: &Meeting, d: &Dispatch, turns: &[MeetingTurn], messages: &[MeetingMessage], files: &[PromptFile], fresh: bool, fence: &str) -> Result<Prompt, PromptError>;
```
Rules:
- Round r closed when both agents have a `complete` turn of that round. No turn for round r: dispatch both (kind `analysis` in
  round 1, `critique` after), attempt 1. One complete and the other running or queued: `Hold`. A peer whose latest attempt
  failed or was interrupted holds the barrier: `next_action` says `Hold`; only `retry_dispatches` re-dispatches it.
- At the limit with no extra round queued: `AwaitUser`. With `extra_round_queued` the service raises `round_limit` by one at
  the boundary, then `next_action` continues.
- A round-1 prompt holds the problem, the repository folder, HEAD, the peer's own role and the evidence (small text inline,
  other files by path, images as attachments), the read-only notice and the request for `path:line` citations; it never holds
  the other peer's role, text or partial text. From round 2: the previous round's two answers (author, role, model, round)
  and the messages delivered at that boundary (to all, or to this peer), then the request to challenge and cite.
- Quoted text (answers, messages, inline files) sits between lines `BEGIN <kind> <fence>` and `END <fence>`; a fence that occurs
  in any quoted text is replaced by a new one. A partial or interrupted answer is quoted as "unfinished", and only in a
  `fresh` rebuild.
- A prompt over 128 KiB is `PromptError::TooBig`, never cut. Inline text: 16 KiB per file, 48 KiB per prompt; the rest by path.

- [ ] **Failing tests** (`tests/meeting_rounds.rs`; they assert the built text, not state labels):
  - `// S-MEET-3` `round_one_prompt_never_contains_peer_output` (the other peer complete, partial, failed, and after a retry),
    `round_one_prompt_has_only_its_own_role`;
  - `// S-MEET-4` `round_two_prompts_share_one_snapshot`, `both_peers_are_dispatched_together_each_round`,
    `barrier_holds_until_both_complete`, `failed_peer_holds_the_barrier_and_retry_dispatches_only_it`,
    `rebuild_prompt_carries_every_completed_round`;
  - `// S-MEET-6` `default_three_rounds_then_await_user`, `one_more_round_adds_exactly_one`,
    `second_press_while_queued_changes_nothing`, `finish_cutoff_ignores_partial_rounds`;
  - `// S-MEET-5` `mention_reaches_only_its_target_in_the_prompt`, `a_message_to_all_reaches_both`,
    `undelivered_messages_are_in_no_prompt`;
  - `// S-MEET-14` `prompt_over_128_kib_is_an_error_not_truncated`, `inline_text_caps_are_16_kib_each_and_48_in_all`;
  - `// S-MEET-8` `untrusted_text_stays_inside_its_fence`, `a_fence_found_in_quoted_text_is_replaced`.
  They fail because there is no moderator or prompt.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_rounds`; `npm run check`.

**Review:** read the built prompts for round 1 after a retry and a rebuild; the other peer's text appears nowhere.

### Task M12-T06 (R): User messages

**Files:** `crates/ac-core/src/meeting/messages.rs`, `crates/ac-core/tests/meeting_messages.rs` (new).

**Depends:** T02, T04. **∥M11:** yes.

**Interfaces:**
```rust
pub fn post(db: &Db, data_dir: &Path, meeting_id: &str, target: MeetingTarget, text: &str, attachments: &[String]) -> Result<MeetingMessage>;
/// At the boundary after round `boundary_round`: queued → delivered (`delivered_round`), their staged files → evidence/.
pub fn deliver_due(db: &Db, data_dir: &Path, meeting_id: &str, boundary_round: u32) -> Result<Vec<MeetingMessage>>;
/// Finish: queued → unanswered. Returns how many.
pub fn mark_unanswered(db: &Db, meeting_id: &str) -> Result<u32>;
```
- Refused: a `finished` meeting (the UI keeps the draft), a `ready` meeting, a target that is not one of the two peers, text
  over 64 KiB, an empty message with no attachment.
- The core never reads `@` in the text: the target is the argument.
- A message posted while a round runs, while paused or stopped, or after the last round stays `queued`. Round 1 delivers at the
  first boundary, like every round.
- All the attachments are staged first (T04 `stage`); one failure stores nothing.

- [ ] **Failing tests** (`tests/meeting_messages.rs`):
  - `// S-MEET-5` `broadcast_is_delivered_to_both_once` (`deliver_due` twice), `mention_reaches_only_its_target`,
    `text_with_a_mention_and_target_all_goes_to_both`, `round_one_messages_wait_for_the_boundary`,
    `message_during_a_round_waits_for_the_boundary`, `message_after_the_last_round_stays_queued_until_one_more_round`,
    `finish_marks_queued_as_unanswered_not_lost`, `finished_meeting_refuses_a_message`, `paused_and_stopped_keep_the_queue`;
  - `// S-MEET-9` `attachment_error_means_nothing_is_stored`, `delivery_moves_staged_files_into_evidence`;
  - `// S-MEET-18` `oversize_text_is_refused_before_storing`.
  They fail because there is no message module.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_messages`; `npm run check`.

### Task M12-T07 (R): Token limit

**Files:** `crates/ac-core/src/meeting/budget.rs`, `crates/ac-core/tests/meeting_budget.rs` (new).

**Depends:** T02. **∥M11:** yes. **Flags:** money.

**Interfaces:**
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Level { Ok, Warn, Pause }
/// `limit == 0` is no limit. Warn from 80 %, Pause from 100 % (u128 arithmetic: no overflow).
pub fn level(used: u64, limit: u64) -> Level;
pub struct Usage { pub per_agent: Vec<MeetingPeerUsage>, pub total: Option<u64> }
/// Sums the `tokens` of every turn row (a row holds one report, so each attempt counts once); None when no row reported.
pub fn usage(turns: &[MeetingTurn]) -> Usage;
pub enum Crossing { None, Warn80, Pause100 }
/// Warn80 only the first time (`warned_80` false); Pause100 whenever the level becomes Pause.
pub fn crossing(before: Level, after: Level, warned_80: bool) -> Crossing;
```
`team::budget_level` is private and `team/mod.rs` stays untouched: about ten lines are copied, with a comment saying where from.

- [ ] **Failing tests** (`tests/meeting_budget.rs`), each with `// S-MEET-10` above it: `warns_once_at_80`,
  `pauses_at_100_even_for_the_first_report`, `unlimited_never_warns_or_pauses`, `u64_max_does_not_overflow`,
  `unknown_usage_is_none_not_zero`, `each_attempt_counts_once`, `raising_the_limit_changes_the_level_but_resumes_nothing`,
  `minutes_turns_count`, `overshoot_is_kept` (130 used of 100 shows 130), `usage_equals_meeting_tokens_used` (the same sum as
  `Db::meeting_get`). They fail because the module is empty.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_budget`; `npm run check`.

### Task M12-T08 (R, security): Runtime: one CLI process per turn

**Files:** `crates/ac-core/src/meeting/runtime.rs`, `crates/ac-core/tests/meeting_runtime.rs` (new; fake agent programs as
`claude_process.rs` and `codex_process.rs` build them).

**Depends:** T03, T04. **∥M11:** yes. **Flags:** security review, process leaks.

**Interfaces:**
```rust
pub trait MeetingRuntime: Send + Sync {
    /// The CLI is installed and signed in (no credential file is read) and can run read-only. Nothing is left running.
    fn preflight(&self, agent: AgentKind) -> Result<()>;
    /// Starts one turn and returns at once; the outcome arrives through `sink`.
    fn run_turn(&self, req: TurnRequest, sink: Arc<dyn TurnSink>) -> Result<Box<dyn TurnControl>>;
}
pub struct TurnRequest { pub meeting_id: String, pub turn_id: String, pub agent: AgentKind, pub cwd: PathBuf, pub evidence_dir: PathBuf,
  pub model: Option<String>, pub resume_ref: Option<String>, pub prompt: Prompt }
pub trait TurnSink: Send + Sync { fn delta(&self, text: &str); fn denied(&self, d: Denial); fn finished(&self, outcome: TurnOutcome); }
pub enum TurnOutcome {
    Complete { text: String, tokens: Option<u64>, resume_ref: Option<String> },
    Failed { error: String },                                   // the CLI's own text, or `notice.aim_turn_timeout`, `notice.aim_login_needed|<agent>`
    Interrupted { text: String, reason: InterruptReason },      // Stopped | AnswerCap
    ResumeFailed,                                               // the CLI could not resume `resume_ref`: the service rebuilds once
}
pub trait TurnControl: Send + Sync { fn interrupt(&self); fn kill(&self); }
pub struct AgentRuntime { /* settings, accounts, auth, timeout (5 min), grace (2 s), answer cap (1 MiB): the last three are fields so tests can shorten them */ }
```
- The real runtime copies the launch recipe of `ChatRuntime::start_locked` (it does not refactor it): `launch_guard`, the
  default account of the provider, `settings.claude_path` / `codex_path`, `launch_env(&settings, agent)` (account, extras,
  proxy), `auth::check` before the spawn (a missing sign-in is `notice.aim_login_needed|<agent>`; nothing opens a credential
  file), then `spawn_read_only` with `resume_ref`, the model and the evidence folder.
- It sends the prompt (images as attachments), streams `AssistantDelta` to `sink.delta`, takes the token count of
  `TurnCompleted` (input + output) and the CLI's conversation reference, and ends the process after the turn. The process sits
  in a `JobGuard`; `interrupt` asks the CLI to stop, `kill` ends the tree; a turn that runs 5 minutes is `Failed`; an answer
  that reaches 1 MiB is interrupted with `AnswerCap`.
- Any spawn goes through the adapter path (`agents/process.rs`, `proc::NO_CWD_SEARCH`); this task adds no other spawn.

- [ ] **Failing tests** (`tests/meeting_runtime.rs`, fake programs):
  - `// S-MEET-2` `turn_uses_the_selected_model_and_resume_ref`;
  - `// S-MEET-4` `launch_uses_account_proxy_and_cli_path_like_a_chat_session`;
  - `// S-MEET-13` `missing_login_fails_preflight_before_any_spawn`, `turn_timeout_fails_the_turn` (a timeout of 200 ms);
  - `// S-MEET-11` `interrupt_then_kill_after_the_grace_ends_the_tree`;
  - `// S-MEET-14` `answer_cap_interrupts_the_turn`;
  - `// S-MEET-8` `blocked_tools_reach_the_sink`;
  - `// S-MEET-12` `resume_failure_is_reported_not_retried_here`;
  - `// S-MEET-17` `no_command_line_or_prompt_text_reaches_the_logs` (a capturing `tracing` subscriber).
  They fail because there is no runtime.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_runtime`; `npm run check`.

**Review:** the process dies with the app; nothing logs an argument or a prompt; the account and proxy are the chat's.

### Task M12-T09 (R): `MeetingService`: create, start, parallel rounds, Stop

**Files:** `crates/ac-core/src/meeting/service.rs`, `crates/ac-core/src/lib.rs` (`Core::meeting()`, `shutdown`, `Drop`: a few
lines), `crates/ac-core/src/events.rs` (two variants with their `name()` and `payload()` arms: `meeting-changed` carries the
`Meeting`, `meeting-delta` the object `{ meeting_id, turn_id, delta }`; no M11 task edits this file),
`crates/ac-core/tests/meeting_service.rs` (new).

**Depends:** T05, T06, T07, T08. **∥M11:** yes (a few `lib.rs` lines; no open M11 task edits that file). **Flags:** process
leaks.

**Interfaces:**
```rust
pub struct MeetingDeps { pub db: Arc<Db>, pub settings: Arc<SettingsService>, pub projects: Arc<ProjectService>, pub sessions: Arc<SessionService>,
  pub data_dir: PathBuf, pub runtime: Arc<dyn MeetingRuntime>, pub sink: Arc<dyn EventSink> }
impl MeetingService {
    pub fn new(deps: MeetingDeps) -> MeetingService;   // starts no thread and no process; sweeps orphan folders once
    pub fn create(&self, input: CreateMeetingInput) -> Result<Meeting>;   // validate, repository from project/repo, `local_repo_path`, stage the files, rows; starts no CLI
    pub fn start(&self, id: &str) -> Result<Meeting>;                     // preflight both peers (a failure starts neither), HEAD, the creation-time files staged → evidence/, round 1
    pub fn round(&self, id: &str) -> Result<Meeting>;                     // One more round
    pub fn stop(&self, id: &str) -> Result<Meeting>;
    pub fn get(&self, id: &str) -> Result<Meeting>;  pub fn list(&self) -> Result<Vec<Meeting>>;
    pub fn page(&self, id: &str, before_seq: Option<u64>, limit: u32) -> Result<MeetingPage>;
    pub fn delete(&self, id: &str) -> Result<()>;                         // refused while running; removes the folder
    pub fn message(&self, id: &str, target: MeetingTarget, text: &str, attachments: &[String]) -> Result<MeetingMessage>;
    pub fn set_budget(&self, id: &str, limit: u64) -> Result<Meeting>;    // never resumes
    pub fn source(&self, id: &str, path: &str) -> Result<FileRead>;       // a citation: `evidence::read_source` over the meeting's repository and evidence folder
    pub fn shutdown(&self);                                               // interrupts and kills every turn
}
impl Core { pub fn meeting(&self) -> Result<&MeetingService>; }           // lazy OnceLock, like monitor()
// `Core` gains a private `meeting: OnceLock<…>` and keeps a clone of the `sink` it was opened with; `meeting()` builds the service
// with `AgentRuntime::new(settings, accounts)`; `shutdown` and `Drop` call `meeting.shutdown()` only when the cell is set.
// events.rs
CoreEvent::MeetingChanged(Meeting), CoreEvent::MeetingDelta { meeting_id: String, turn_id: String, delta: String }
```
- After every state change `advance(id)` runs under the meeting's lock: it applies the extra round, delivers messages
  (`deliver_due`), calls `next_action` and, for each `Dispatch`, asks `admit` with the service's own load (`running_for_lead` =
  this meeting's running turns, `running_global` = every running meeting turn, `free_ram_mb` and `free_disk_gb` probes,
  `terminal = false`). `Queue(reason)` writes the turn as `queued` with `wait = reason` and retries when a turn ends; it is
  never an error. `Start` builds the prompt (`fresh` when the peer has no `cli_ref`), inserts the `running` turn and calls
  `runtime.run_turn`.
- The sink streams `MeetingDelta`, saves the partial text at most every 2 s, and on `finished` commits the turn (and the
  usage, `peer_set_ref`) only if the dispatch's generation is still current. Stop and every pause advance the meeting's
  in-memory generation, interrupt every control and kill after the grace.
- Each saved change raises `rev` and sends `MeetingChanged(meeting)`.
- T10, T11, T12 and T13 add `impl MeetingService` blocks in their own files (sibling modules), so the struct's fields and the
  helpers they need (`advance`, `dispatch`, `pause`, the per-meeting lock, the generation counter) are `pub(super)`.

- [ ] **Failing tests** (`tests/meeting_service.rs`, fake runtime):
  - `// S-MEET-1` `create_validates_and_starts_no_cli`, `create_makes_no_session_or_worktree`;
  - `// S-MEET-2` `create_refuses_a_remote_or_unc_repository`, `create_defaults_the_limit_from_the_team_setting` (an input with
    no token limit takes `settings.team.token_budget`), `start_fails_inline_when_preflight_fails_and_starts_no_peer`,
    `start_records_head_and_changes_nothing_in_the_repository`;
  - `// S-MEET-4` `start_runs_round_one_with_both_peers_in_parallel`, `round_two_starts_only_after_both_complete`,
    `three_rounds_then_await_user`, `a_turn_waits_when_memory_is_low_and_is_not_an_error`;
  - `// S-MEET-6` `one_more_round_runs_exactly_one`;
  - `// S-MEET-5` `message_is_delivered_at_the_boundary_and_reaches_the_prompt`;
  - `// S-MEET-9` `creation_files_reach_the_evidence_folder_only_at_start`, `source_reads_the_repository_or_the_evidence_folder_only`;
  - `// S-MEET-11` `stop_wins_against_a_queued_start`, `late_completion_after_stop_cannot_commit`,
    `stop_kills_after_the_grace`;
  - `// S-MEET-17` `normal_chat_starts_no_meeting_work` (`Core::open`, a chat session; the service does not exist),
    `service_creation_spawns_no_thread_or_process`, `events_carry_a_rising_rev_and_the_delta_turn_id`;
  - `// S-MEET-12` `orphan_evidence_folder_is_swept_once`.
  They fail because the service does not exist.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_service`; `npm run check`.

**Review:** Stop and a completion cannot interleave a commit; every state change goes through one lock; the events come from the
same place as the writes.

### Task M12-T10 (R, security): Failure, restart, resume, retry

**Files:** `crates/ac-core/src/meeting/recovery.rs`, `crates/ac-core/src/meeting/service.rs`,
`crates/ac-core/tests/meeting_recovery.rs` (new).

**Depends:** T09. **∥M11:** yes. **Flags:** security review (nothing replays), money.

**Interfaces:**
```rust
impl MeetingService {
    pub fn resume(&self, id: &str) -> Result<Meeting>;      // paused | stopped: preflight, limit and repository checked again; only unfinished turns run
    pub(crate) fn recover_after_restart(&self) -> Result<()>;  // at service creation: running and writing_minutes → paused (`notice.aim_app_closed`); a running turn → interrupted with its saved text; starts nothing
}
```
- A failed or timed-out peer interrupts the other, keeps the partial text and pauses with `notice.aim_peer_failed|<agent>`,
  `notice.aim_turn_timeout|<agent>` or `notice.aim_login_needed|<agent>`; the turn's `error` keeps the CLI's own text.
- The limit gates every dispatch: `level == Pause` blocks start, retry, resume and minutes; the first 80 % report sends one
  `notice.aim_budget_80` and sets `warned_80`; the first 100 % report interrupts the other peer's active turn and pauses with
  `notice.aim_budget_paused`.
- A prompt over the envelope pauses with `notice.aim_context_too_big|<KiB>`; an answer at the cap, with
  `notice.aim_answer_too_long|<agent>`; a missing folder, with `notice.aim_repo_missing`.
- Resume gives an unfinished turn attempt + 1 and the same prompt rules; a round-1 retry still holds nothing of the other
  peer. `TurnOutcome::ResumeFailed` rebuilds that peer once (`fresh`), with `notice.aim_context_rebuilt|<agent>`.

- [ ] **Failing tests** (`tests/meeting_recovery.rs`):
  - `// S-MEET-13` `peer_crash_interrupts_the_counterpart_and_pauses`, `timeout_pauses_without_an_automatic_retry`,
    `login_lost_pauses_naming_the_peer`;
  - `// S-MEET-10` `budget_pause_blocks_every_dispatch_including_retry_and_minutes`, `warning_at_80_is_one_notice`;
  - `// S-MEET-12` `restart_marks_in_flight_interrupted_pauses_and_starts_no_cli`,
    `resume_reruns_only_unfinished_turns_and_keeps_usage_once`, `resume_checks_preflight_limit_and_repo_again`;
  - `// S-MEET-3` `blind_retry_keeps_the_other_answer_hidden`;
  - `// S-MEET-4` `unresumable_conversation_is_rebuilt_once_with_a_notice`;
  - `// S-MEET-5` `queued_messages_survive_pause_and_restart_unsent`;
  - `// S-MEET-14` `answer_cap_pauses_and_never_closes_the_barrier`, `prompt_over_the_envelope_pauses_with_the_size`.
  They fail because there is no recovery.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_recovery`; `npm run check`.

### Task M12-T11 (R): Minutes

**Files:** `crates/ac-core/src/meeting/minutes.rs`, `crates/ac-core/tests/meeting_minutes.rs` (new).

**Depends:** T10. **∥M11:** yes.

**Interfaces:**
```rust
pub const HEADINGS: [&str; 4] = ["## Agreements", "## Open disagreements", "## Recommendation", "## Open questions"];
/// A numbered snapshot of the completed answers up to the cutoff; unfinished answers are listed as "unfinished, not evidence".
pub fn build_minutes_prompt(m: &Meeting, author: AgentKind, turns: &[MeetingTurn], messages: &[MeetingMessage], fence: &str) -> Result<Prompt, PromptError>;
/// The four headings once each, in this order, each section not empty.
pub fn validate_minutes(text: &str) -> Result<(), MinutesError>;
impl MeetingService { pub fn finish(&self, id: &str, author: AgentKind) -> Result<Meeting>; }
```
- `finish` works from `running` (it interrupts the round first and keeps the partial answers), `awaiting_user`, `paused` and
  `stopped`. It cancels a queued extra round, marks queued messages `unanswered`, sets `incomplete_discussion` when the last
  round is not complete or a peer is missing, and dispatches one `minutes` turn through `admit` and the limit gate.
- A valid text makes the minutes `final` and the meeting `finished`. An invalid or failed one keeps the draft, sets
  `minutes_status = failed` and pauses with `notice.aim_minutes_failed`; calling `finish` again, with the same or the other
  author, is attempt + 1.

- [ ] **Failing tests** (`tests/meeting_minutes.rs`):
  - `// S-MEET-7` `only_the_chosen_peer_writes_the_minutes`, `minutes_prompt_numbers_completed_answers_and_names_the_cutoff`,
    `missing_heading_makes_the_draft_failed_not_final`, `failed_minutes_keep_the_discussion_and_offer_retry_or_the_other_author`,
    `finish_after_a_failed_peer_marks_the_minutes_incomplete`;
  - `// S-MEET-6` `partial_answers_are_not_offered_as_evidence_for_agreements`, `finish_cancels_a_queued_extra_round`,
    `finish_mid_round_interrupts_both_and_labels_partials`;
  - `// S-MEET-10` `minutes_count_toward_the_token_limit_and_are_gated`;
  - `// S-MEET-5` `queued_messages_become_unanswered_on_finish`;
  - `// S-MEET-12` `finished_discussion_is_immutable` (a message, One more round and Resume are refused).
  They fail because there is no minutes module.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_minutes`; `npm run check`.

### Task M12-T12 (R): Markdown export

**Files:** `crates/ac-core/src/meeting/export.rs`, `crates/ac-core/tests/meeting_export.rs` (new).

**Depends:** T11. **∥M11:** yes. **Flags:** data loss (a file write).

**Interfaces:**
```rust
pub struct ExportLabels { pub title: String, pub author: String, pub meeting_id: String, pub date: String, pub cutoff: String,
  pub agreements: String, pub open_disagreements: String, pub recommendation: String, pub open_questions: String, pub incomplete_warning: String } // IPC type; the UI fills it from t()
pub fn export_markdown(m: &Meeting, minutes_text: &str, labels: &ExportLabels) -> Result<String>;
impl MeetingService { pub fn export(&self, id: &str, destination: &str, labels: &ExportLabels) -> Result<()>; }
```
- Only `final` minutes export. The document: title, author, meeting id, date, the round the minutes stop at, the four sections
  under the passed labels, the citations as the AI wrote them, and the warning when `incomplete_discussion`.
- `destination`: absolute, extension `.md` (any case), no `\\.\` or `\\?\` form, no stream (`:`), no reserved device name, an
  existing parent folder. The text is written to a temp file beside it and renamed over it (the native save dialog already
  confirmed a replacement); on any error the temp file is removed and the minutes and history stay as they were. UTF-8, no
  BOM, `\n`.

- [ ] **Failing tests** (`tests/meeting_export.rs`):
  - `// S-MEET-15` `export_has_title_author_id_date_cutoff_and_four_sections`, `incomplete_discussion_warning_is_in_the_file`,
    `only_final_minutes_export`, `failed_write_leaves_minutes_and_no_partial_file`,
    `reserved_names_ads_and_device_paths_are_refused`, `unicode_and_spaces_in_the_path_work`,
    `nothing_is_written_unless_asked` (Finish writes no file anywhere);
  - `// S-MEET-7` `both_sides_of_a_disagreement_survive_the_export`;
  - `// S-MEET-9` `citations_are_kept_as_written`.
  They fail because there is no export.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_export`; `npm run check`.

### Task M12-T13 (R): Hand-off link

**Files:** `crates/ac-core/src/meeting/handoff.rs`, `crates/ac-core/tests/meeting_handoff.rs` (new).

**Depends:** T11. **∥M11:** yes.

**Interfaces:** `impl MeetingService { pub fn link_handoff(&self, id: &str, session_id: &str) -> Result<Meeting>; }`
- The meeting must be `finished` with `final` minutes. The session must exist (`SessionService::get`), have
  `team == Some(TeamRole::Lead)` and the meeting's `project_id`.
- One conditional `UPDATE` (`WHERE handoff_session_id IS NULL OR handoff_session_id = ?`): the same session again returns the
  meeting unchanged, a different one is `CoreError::Conflict`. Nothing else about the meeting changes: its peers, state and
  evidence are untouched. If the session is later deleted the link becomes NULL and the minutes stay.
- The new team is created by the UI through the existing M10 flow (T22): the meeting never creates a session.

> BLOCKED rule (CEO ruling 4): if `Session.team` cannot tell a team lead from `SessionService::get`, or the link cannot be one
> atomic statement, write `> BLOCKED:` under this task and stop. The CEO then plans a separate task for `SessionService`; this
> task does not change it.

- [ ] **Failing tests** (`tests/meeting_handoff.rs`), each with `// S-MEET-16` above it: `link_requires_final_minutes`,
  `link_requires_a_team_lead_of_the_same_project`, `same_link_twice_is_idempotent`, `a_second_session_is_refused`,
  `link_survives_restart`, `link_changes_no_peer_policy_or_state`, `deleting_the_linked_session_keeps_the_minutes`.
  They fail because there is no link.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_handoff`; `npm run check`.

---

## Phase 2: IPC and FakeApi (same-task parity)

### Task M12-T14 (R + ipc): Lifecycle commands, events, bridge, FakeApi

**Files:**
- `src-tauri/src/commands/meeting.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs` (registration);
- `src-tauri/src/bridge.rs` (merge `MeetingDelta`, forward `MeetingChanged`) and its tests;
- `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/seed.ts`;
- `ui/src/ipc/fake.ts` (only the delegating `meeting*` methods), `ui/src/ipc/fake.meeting.ts` (new: the in-memory model);
- `ui/src/ipc/fake.meeting.test.ts`, `ui/src/ipc/tauri.meeting.test.ts` (new).

**Depends:** T10 (the `meeting_resume` command calls `MeetingService::resume`). **∥M11:** no (`main.rs` and `ipc/*` are shared
with M11-T16 and T19).

**Interfaces:** the first nine rows of ARCHITECTURE §14.5; Tauri arguments are snake_case, `Api` methods camelCase, types are
the generated ones.

| Command | Api |
|---|---|
| `meeting_create(input)` → `Meeting` | `meetingCreate(input)` |
| `meeting_list()` → `Vec<Meeting>` | `meetingList()` |
| `meeting_get(id)` → `Meeting` | `meetingGet(id)` |
| `meeting_page(id, before_seq, limit)` → `MeetingPage` | `meetingPage(id, beforeSeq, limit)` |
| `meeting_start(id)`, `meeting_stop(id)`, `meeting_resume(id)`, `meeting_round(id)` → `Meeting` | `meetingStart(id)`, `meetingStop(id)`, `meetingResume(id)`, `meetingRound(id)` |
| `meeting_delete(id)` | `meetingDelete(id)` |

- Events through `Api.on`: `"meeting-changed"` (a `Meeting`) and `"meeting-delta"` (`{ meeting_id, turn_id, delta }`); both
  are added to the `EventPayload` map in `api.ts`.
- `bridge.rs`: `Coalescing` merges `MeetingDelta` per `(meeting_id, turn_id)` every 30 ms, like `AssistantDelta`; any other event
  flushes the pending text first, so a `MeetingChanged` never overtakes the text before it.
- `FakeApi` (`fake.meeting.ts`): a two-peer model that plays a blind round, then critiques, with a barrier, the round limit,
  Stop, Resume and a rising `rev`; a scripted answer streams as a few `meeting-delta` events. The seed holds one paused
  meeting with three turns, so the UI runs in a browser. `FakeApi.emit` lets a test send any event.

- [ ] **Failing tests:**
  - `ui/src/ipc/fake.meeting.test.ts`:
    - `// S-MEET-4` `fake_runs_a_blind_round_then_a_critique_and_waits_at_the_limit`;
    - `// S-MEET-6` `fake_one_more_round_adds_one`;
    - `// S-MEET-11` `fake_stop_blocks_the_queued_round`;
    - `// S-MEET-12` `fake_page_caps_the_limit_at_100_and_keeps_order`, `fake_changed_rev_only_rises`;
  - `ui/src/ipc/tauri.meeting.test.ts`: `// S-MEET-17` `tauri_api_invokes_snake_case_commands_and_listens_to_both_events`;
  - `src-tauri/src/bridge.rs` tests: `// S-MEET-14` `bridge_merges_meeting_deltas_per_turn_and_flushes_before_changed`.
  They fail because there is no `Api` method, command or event.
- [ ] **Verify:** `npm --prefix ui test -- src/ipc/fake.meeting.test.ts src/ipc/tauri.meeting.test.ts`;
  `cargo test -p agent-console bridge` (the `src-tauri` package; check its name in `src-tauri/Cargo.toml`); `npm run check`.

### Task M12-T15 (R + ipc): Message, limit, finish, export, source and hand-off commands

**Files:** `src-tauri/src/commands/meeting.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`,
`ui/src/ipc/fake.meeting.ts`, `ui/src/ipc/fake.meeting.actions.test.ts` (new), `ui/src/ipc/tauri.meeting.actions.test.ts` (new).

**Depends:** T11, T12, T13, T14. **∥M11:** no (same files as T14).

**Interfaces:** the last rows of ARCHITECTURE §14.5.

| Command | Api |
|---|---|
| `meeting_message(id, target, text, attachments)` → `MeetingMessage` | `meetingMessage(id, target, text, attachments)` |
| `meeting_budget(id, limit)` → `Meeting` | `meetingBudget(id, limit)` |
| `meeting_finish(id, author)` → `Meeting` | `meetingFinish(id, author)` |
| `meeting_export(id, destination, labels)` | `meetingExport(id, destination, labels)` |
| `meeting_source(id, path)` → `FileRead` | `meetingSource(id, path)` |
| `meeting_link_handoff(id, session_id)` → `Meeting` | `meetingLinkHandoff(id, sessionId)` |

`ExportLabels` is the T12 type, generated. The save dialog is `Api.pickSavePath` in the UI: a cancel never reaches
`meetingExport`. FakeApi models message targets and their queued, delivered and unanswered states, the limit and its pause,
Finish with a made-up minutes text of the four headings, an export that records its destination and labels, a source read that
refuses a path outside, and an idempotent link.

- [ ] **Failing tests:**
  - `ui/src/ipc/fake.meeting.actions.test.ts`:
    - `// S-MEET-5` `fake_mentions_keep_target_and_delivery_state`;
    - `// S-MEET-10` `fake_limit_pause_blocks_every_send`;
    - `// S-MEET-7` `fake_finish_needs_an_author_and_makes_minutes`;
    - `// S-MEET-15` `fake_export_records_destination_and_labels`;
    - `// S-MEET-9` `fake_source_refuses_a_path_outside`;
    - `// S-MEET-16` `fake_link_is_idempotent_and_refuses_a_second_session`;
  - `ui/src/ipc/tauri.meeting.actions.test.ts`: `// S-MEET-17` `tauri_actions_use_snake_case_arguments`.
  They fail because those methods and commands do not exist.
- [ ] **Verify:** `npm --prefix ui test -- src/ipc/fake.meeting.actions.test.ts src/ipc/tauri.meeting.actions.test.ts`;
  `cargo clippy --workspace --all-targets -- -D warnings`; `npm run check`.

---

## Phase 3: UI (own i18n fragment and CSS per task)

### Task M12-T16 (U): Shell: view, sidebar, Ctrl K, store, history list

**Files:** `ui/src/state/ui.ts` (`View` gains `"meeting"`), `ui/src/state/meeting.ts` (new), `ui/src/state/wire.ts`,
`ui/src/app/App.tsx` (lazy render), `ui/src/features/sidebar/Sidebar.tsx` (one `NavButton`),
`ui/src/features/palette/Palette.tsx` (one action), `ui/src/features/meeting/MeetingHome.tsx` and `MeetingHome.test.tsx`
(new), `ui/src/state/meeting.test.ts` (new), `ui/src/features/meeting/home.css`, `ui/src/i18n/settings/aim16.{vi,en}.ts` (new).

**Depends:** T14. **∥M11:** no.

**Interfaces:**
```ts
// state/meeting.ts
export const useMeetings: UseBoundStore<StoreApi<{
  meetings: Meeting[]; openId: string | null; pages: Record<string, MeetingPage>; drafts: Record<string, string>; finishing: string | null;
  hydrate(api: Api): Promise<void>;      // meetingList; the first call also subscribes to the two events
  apply(meeting: Meeting): void;          // ignores a Meeting whose rev is not above the stored one
  appendDelta(turnId: string, delta: string): void;  loadPage(api: Api, id: string, before?: number): Promise<void>;
  open(id: string | null): void;  setFinishing(id: string | null): void;
}>>;
export function stopMeetings(): void;   // removes the two listeners if `hydrate` added them; safe to call twice
```
- The view button sits under "Cơ sở dữ liệu" in the sidebar; the Ctrl K action opens the same view. Opening the view calls
  `hydrate`; until then nothing is subscribed (S-MEET-17: no listener for an app that never opens a meeting). This departs on
  purpose from the rule that every listener is added in `wire.ts` (ARCHITECTURE §9), and a comment there says so: `wire.ts`
  only gains the teardown, one line, so that the function `wireStores` returns also calls `stopMeetings()`.
- `MeetingHome`: the list (project, problem's first line, state chip, "Vòng n/limit", date), "Phòng họp mới" (T17 wires its
  dialog), an open row, a two-press delete, an empty state. Opening a past meeting calls `meetingGet` and `meetingPage` only.
- Fragment keys (vi / en): `aim.title` "Phòng họp AI" / "AI meeting room"; `aim.new` "Phòng họp mới" / "New meeting";
  `aim.empty` "Chưa có phòng họp nào. Cho Claude và Codex cùng phân tích một vấn đề." / "No meetings yet. Let Claude and
  Codex analyse a problem together."; `aim.state.ready` "Chưa bắt đầu" / "Not started"; `aim.state.running` "Đang họp" / "In
  progress"; `aim.state.awaiting_user` "Chờ bạn" / "Waiting for you"; `aim.state.paused` "Tạm dừng" / "Paused";
  `aim.state.stopped` "Đã dừng" / "Stopped"; `aim.state.writing_minutes` "Đang viết biên bản" / "Writing minutes";
  `aim.state.finished` "Đã xong" / "Finished"; `aim.round` "Vòng {n}/{limit}" / "Round {n}/{limit}"; `aim.delete` "Xoá phòng
  họp" / "Delete meeting"; `aim.deleteSure` "Bấm lần nữa để xoá" / "Press again to delete"; `aim.open` "Mở Phòng họp AI" /
  "Open AI meeting room".

- [ ] **Failing tests:**
  - `// S-MEET-1` `meeting_has_one_sidebar_entry_and_one_palette_action`;
  - `// S-MEET-17` `ordinary_session_has_no_meeting_subscription_work` (`meetingList` is not called and no listener is added
    until the view opens);
  - `// S-MEET-12` `history_list_opens_without_starting_a_cli`, `store_ignores_an_older_rev`, `delete_asks_twice`;
  - `// S-MEET-17` `empty_state_offers_a_new_meeting`.
  They fail because there is no view, store or list.
- [ ] **Verify:** `npm --prefix ui test -- src/state/meeting.test.ts src/features/meeting/MeetingHome.test.tsx`;
  `npm --prefix ui run typecheck`; `npm run check`.

### Task M12-T17 (U): Create dialog

**Files:** `ui/src/features/meeting/CreateMeetingDialog.tsx`, `CreateMeetingDialog.test.tsx` (new), `create.css`,
`MeetingHome.tsx` (mount the dialog from "Phòng họp mới"), `ui/src/i18n/settings/aim17.{vi,en}.ts` (new).

**Depends:** T16. **∥M11:** no.

**Interfaces:** one dialog (the app's `Modal`):
- a project select and, when the project has several repositories, a repository select (a plain-folder project has none);
- the problem (a textarea; at most 64 KiB), counted in UTF-8 bytes;
- two peer cards, fixed to Claude Code and Codex: a role input (4 KiB) and a model select from `api.agentModels(agent)` with
  "Mặc định" first; a model the catalog does not list is an inline error;
- attachments through `api.pickFiles()` as removable chips (name, type, size); the app's limits (16, 10 MiB, 32 MiB, image
  5 MB) show inline before submit;
- the maximum rounds (1–10, default 3) and the token limit (default: `settings.team.token_budget`, 0 = none) with the hint
  "Mặc định theo giới hạn token của nhóm agent";
- a fixed line "Chỉ đọc: hai AI không sửa được mã". Submit "Tạo phòng" calls `meetingCreate` and opens the room; it never starts a
  CLI. The `notice.aim_local_only` error from a remote or network project shows inline.
- Fragment keys (vi / en): `aim.create.title` "Phòng họp mới" / "New meeting"; `aim.create.problem` "Vấn đề cần bàn" /
  "Problem to discuss"; `aim.create.project` "Dự án" / "Project"; `aim.create.repo` "Kho" / "Repository"; `aim.create.role`
  "Vai trò" / "Role"; `aim.create.rolePlaceholder` "ví dụ: kiến trúc sư" / "e.g. architect"; `aim.create.model` "Mô hình" /
  "Model"; `aim.create.modelDefault` "Mặc định" / "Default"; `aim.create.attach` "Đính kèm tệp" / "Attach files";
  `aim.create.rounds` "Số vòng tối đa" / "Maximum rounds"; `aim.create.limit` "Giới hạn token (0 = không giới hạn)" /
  "Token limit (0 = none)"; `aim.create.limitHint` "Mặc định theo giới hạn token của nhóm agent: {n}" / "Default from the
  agent team token limit: {n}"; `aim.create.readOnly` "Chỉ đọc: hai AI không sửa được mã" / "Read-only: neither AI can change
  code"; `aim.create.submit` "Tạo phòng" / "Create room"; `aim.err.problemEmpty` "Hãy nhập vấn đề cần bàn" / "Enter the problem";
  `aim.err.model` "{agent} không có mô hình \"{model}\"" / "{agent} has no model \"{model}\""; `notice.aim_local_only` "Phòng họp
  chỉ chạy với dự án nằm trên ổ đĩa của máy này" / "Meetings only work with projects on this computer's drives".

- [ ] **Failing tests** (`CreateMeetingDialog.test.tsx`):
  - `// S-MEET-2` `two_peers_fixed_claude_and_codex`, `empty_problem_blocks_create`,
    `models_come_from_each_cli_catalog_and_default_is_allowed`, `unavailable_model_shows_an_inline_error`,
    `round_limit_accepts_1_to_10_only`, `limit_defaults_from_settings`, `remote_project_shows_the_local_only_message`;
  - `// S-MEET-9` `attachment_chips_can_be_removed_and_errors_show_inline`;
  - `// S-MEET-17` `no_browser_dialogs_and_every_string_has_vi_and_en`.
  They fail because there is no dialog.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/CreateMeetingDialog.test.tsx`; `npm run check`.

### Task M12-T18 (U): Room: header, both streams, turn cards

**Files:** `ui/src/features/meeting/RoomView.tsx`, `RoomHeader.tsx`, `RoomTranscript.tsx`, `TurnCard.tsx`, `MessageCard.tsx`,
`MeetingMarkdown.tsx` (new), `RoomView.test.tsx`, `TurnCard.test.tsx` (new), `room.css`, `MeetingHome.tsx` (opens the room),
`ui/src/i18n/settings/aim18.{vi,en}.ts` (new); **stubs** that later tasks fill, each a component returning `null` (or the
plain text for `Citation`): `MeetingComposer.tsx` (T19), `MeetingStatus.tsx` (T20), `MinutesPanel.tsx` (T21),
`EvidenceStrip.tsx`, `Citation.tsx`, `HistoryPager.tsx` (T23). `RoomView` already mounts all of them.

**Depends:** T17. **∥M11:** no.

**Interfaces:**
- `RoomView({ id })` is independent of `features/team/MeetingView` (the M10 lead/worker view).
- `RoomHeader`: the problem, project, repository and short HEAD, the state chip, "Vòng n/limit", each peer's role and model, a
  "Chỉ đọc" label, and while a round runs "Chờ {agent} xong để sang vòng sau" for the barrier.
- `RoomTranscript`: rounds in order; in each round the two peers' `TurnCard`s side by side (stacked under 1100 px), and the
  user's `MessageCard`s between rounds. A running turn shows its draft from `useMeetings.drafts` and is replaced by the stored
  text when the turn completes. A turn shows peer, role, model, round, state, tokens ("—" when unknown), blocked tools
  (`aim.turn.blocked`), and for `queued` the reason through the existing `team.queue.*` texts, never as an error. Answers over
  1,200 characters collapse with "Mở rộng"; "Tới mới nhất" appears when the user has scrolled up while text arrives.
- `MeetingMarkdown` reuses the chat's safe Markdown components; a link renders as plain text and never navigates.
- Fragment keys (vi / en): `aim.room.back` "‹ Phòng họp" / "‹ Meetings"; `aim.room.readOnly` "Chỉ đọc" / "Read-only";
  `aim.room.head` "HEAD {sha}" / "HEAD {sha}"; `aim.room.barrier` "Chờ {agent} xong để sang vòng sau" / "Waiting for {agent} to
  finish the round"; `aim.turn.running` "Đang viết…" / "Writing…"; `aim.turn.complete` "Xong" / "Done"; `aim.turn.interrupted`
  "Chưa hoàn tất" / "Unfinished"; `aim.turn.failed` "Lỗi" / "Failed"; `aim.turn.queued` "Đang xếp hàng" / "Waiting";
  `aim.turn.tokens` "{n} token" / "{n} tokens"; `aim.turn.blocked` "Đã chặn: {tool}" / "Blocked: {tool}"; `aim.turn.expand`
  "Mở rộng" / "Expand"; `aim.turn.collapse` "Thu gọn" / "Collapse"; `aim.room.latest` "Tới mới nhất" / "Jump to latest";
  `aim.msg.to` "Gửi tới {target}" / "To {target}"; `aim.msg.all` "Tất cả" / "All"; `aim.msg.queued` "Chờ ranh giới vòng" /
  "Waiting for the next round"; `aim.msg.delivered` "Đã giao (vòng {n})" / "Delivered (round {n})"; `aim.msg.unanswered`
  "Chưa được trả lời" / "Unanswered".

- [ ] **Failing tests:**
  - `// S-MEET-3` `blind_round_shows_both_streams_labeled_with_peer_role_model`;
  - `// S-MEET-4` `streaming_draft_is_replaced_by_the_stored_text_when_complete`,
    `queued_turn_shows_the_reason_and_is_not_an_error`;
  - `// S-MEET-5` `user_messages_show_target_and_delivery_state`;
  - `// S-MEET-14` `long_answer_collapses_and_expands_without_loss`, `jump_to_latest_appears_only_when_scrolled_up`;
  - `// S-MEET-17` `interrupted_partial_is_labeled_unfinished`, `unknown_usage_shows_a_dash`,
    `blocked_tool_chip_shows_name_and_summary`, `header_shows_state_round_head_and_read_only`, `markdown_links_do_not_navigate`;
  - `// S-MEET-12` `opening_a_finished_meeting_starts_no_cli`.
  They fail because there is no room.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/RoomView.test.tsx src/features/meeting/TurnCard.test.tsx`;
  `npm run check`.

### Task M12-T19 (U): Composer and round buttons

**Files:** `ui/src/features/meeting/MeetingComposer.tsx` (fill), `RoundControls.tsx`, `target.ts` (new),
`MeetingComposer.test.tsx`, `RoundControls.test.tsx`, `target.test.ts` (new), `composer.css`,
`ui/src/i18n/settings/aim19.{vi,en}.ts` (new).

**Depends:** T15, T18. **∥M11:** no. **Parallel with:** T20, T21, T23.

**Interfaces:**
```ts
export function parseTarget(text: string): { target: MeetingTarget; text: string }
// a leading `@claude` or `@codex` (any case, then a space, a newline or the end) sets the target and is removed; a mention
// anywhere else, or inside a code fence, is ordinary text and the target stays the chip's.
```
- The composer: three target chips ("Tất cả", "@Claude", "@Codex"), a textarea, attachments through `pickFiles` and paste, Send.
  Enter sends and Shift Enter is a newline; Enter during IME composition (`isComposing` or key code 229) sends nothing. A
  finished meeting disables Send and keeps the text; a paused or stopped one says the message waits; a running one says it is
  delivered when the round ends, and in round 1 after both have answered. A rejection shows inline and keeps the draft.
- `RoundControls` by state: `ready`: "Bắt đầu" (an inline error from preflight stays beside it); `running`: "Dừng ngay",
  "Thêm một vòng" (queued once, then "Vòng thêm đã xếp hàng") and "Kết thúc họp"; `awaiting_user`: "Thêm một vòng" and "Kết thúc
  họp"; `writing_minutes`: "Dừng ngay". "Kết thúc họp" only calls `useMeetings.setFinishing(id)` (T21 shows the author picker).
  Focus returns to the composer after Stop.
- Fragment keys (vi / en): `aim.start` "Bắt đầu" / "Start"; `aim.moreRound` "Thêm một vòng" / "One more round";
  `aim.moreRoundQueued` "Vòng thêm đã xếp hàng" / "Extra round queued"; `aim.finish` "Kết thúc họp" / "Finish"; `aim.stopNow`
  "Dừng ngay" / "Stop now"; `aim.compose.placeholder` "Nhắn cho cả hai, hoặc gõ @Claude / @Codex…" / "Message both, or type
  @Claude / @Codex…"; `aim.compose.send` "Gửi" / "Send"; `aim.compose.finished` "Cuộc họp đã kết thúc: không gửi thêm được" /
  "The meeting is finished: nothing more can be sent"; `aim.compose.paused` "Tin sẽ chờ đến khi chạy tiếp" / "Messages wait
  until the meeting resumes"; `aim.compose.busy` "Tin sẽ được giao khi vòng này xong" / "Delivered when this round ends";
  `aim.compose.blind` "Vòng 1 mù: tin được giao sau khi cả hai trả lời" / "Round 1 is blind: delivered after both have
  answered"; `notice.aim_not_started` "Hãy bắt đầu cuộc họp trước" / "Start the meeting first"; `notice.aim_finished` "Cuộc họp đã
  kết thúc" / "The meeting is finished".

- [ ] **Failing tests:**
  - `// S-MEET-5` `mention_at_the_start_sets_the_target`, `mention_in_a_code_block_is_not_routing`,
    `busy_send_shows_the_next_boundary_note`, `finished_room_keeps_the_draft_on_send`,
    `paused_room_says_the_message_waits`, `rejection_keeps_the_draft_and_shows_inline`;
  - `// S-MEET-6` `one_more_round_queues_once`, `finish_opens_the_author_picker_through_the_store`;
  - `// S-MEET-11` `stop_now_calls_the_api_once_and_returns_focus`;
  - `// S-MEET-17` `ime_enter_does_not_send`, `buttons_follow_the_state_table`.
  They fail because the composer and buttons are stubs.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/MeetingComposer.test.tsx src/features/meeting/RoundControls.test.tsx src/features/meeting/target.test.ts`;
  `npm run check`.

### Task M12-T20 (U): Usage, token limit, failures, Resume

**Files:** `ui/src/features/meeting/MeetingStatus.tsx` (fill), `BudgetBar.tsx`, `MeetingStatus.test.tsx`,
`BudgetBar.test.tsx` (new), `status.css`, `ui/src/i18n/settings/aim20.{vi,en}.ts` (new).

**Depends:** T15, T18. **∥M11:** no. **Parallel with:** T19, T21, T23.

**Interfaces:**
- Usage: "Token: {used} / {limit}" (or "không giới hạn"), each peer's usage, "—" where unknown, a bar that turns amber at 80 % and
  red at 100 %; the 80 % notice (`aim_budget_80`) shows once through `flash`.
- A paused or stopped meeting shows the reason through `noticeText(pause_reason)`, the named peer's raw error with "Sao chép
  chi tiết", and the buttons that fit: "Chạy tiếp" (`meetingResume`), "Thử lại" for a failed peer or minutes, "Đăng nhập" when
  the reason is a missing sign-in (opens Settings › Accounts through `openSettingsTarget`). While the limit is reached every
  send, start and resume control is disabled. A limit input with "Đặt giới hạn" calls `meetingBudget` and never resumes.
- Fragment keys (vi / en): `aim.usage` "Token: {used} / {limit}" / "Tokens: {used} / {limit}"; `aim.usage.none` "không giới hạn" /
  "no limit"; `aim.resume` "Chạy tiếp" / "Resume"; `aim.retry` "Thử lại" / "Retry"; `aim.copyDetails` "Sao chép chi tiết" /
  "Copy details"; `aim.login` "Đăng nhập" / "Sign in"; `aim.limit.set` "Đặt giới hạn" / "Set limit"; `aim.limit.hint` "Tăng
  giới hạn không tự chạy tiếp" / "Raising the limit does not resume by itself"; the notice texts of T08–T11: `notice.aim_peer_failed`
  "{handle} gặp lỗi: cuộc họp tạm dừng" / "{handle} failed: the meeting is paused", `notice.aim_turn_timeout` "{handle} không trả lời
  trong 5 phút" / "{handle} did not answer within 5 minutes", `notice.aim_login_needed` "{handle} chưa đăng nhập" / "{handle} is
  not signed in", `notice.aim_budget_80` "Đã dùng 80% giới hạn token" / "80% of the token limit is used",
  `notice.aim_budget_paused` "Hết giới hạn token: cuộc họp tạm dừng" / "Token limit reached: the meeting is paused",
  `notice.aim_app_closed` "App đã tắt: cuộc họp tạm dừng" / "The app was closed: the meeting is paused",
  `notice.aim_context_too_big` "Ngữ cảnh {handle} KiB vượt giới hạn 128 KiB" / "The context ({handle} KiB) is over the 128 KiB
  limit", `notice.aim_answer_too_long` "Câu trả lời của {handle} vượt 1 MiB" / "{handle}'s answer is over 1 MiB",
  `notice.aim_repo_missing` "Không thấy thư mục của dự án" / "The project folder is gone", `notice.aim_context_rebuilt` "Đã dựng
  lại ngữ cảnh cho {handle}" / "Context rebuilt for {handle}", `notice.aim_minutes_failed` "Biên bản chưa hợp lệ" / "The minutes are
  not valid".

- [ ] **Failing tests:**
  - `// S-MEET-10` `limit_pause_disables_every_dispatch_control`, `usage_unknown_shows_a_dash`,
    `raising_the_limit_keeps_resume_explicit`, `warning_at_80_shows_once`;
  - `// S-MEET-12` `restart_requires_an_explicit_resume`;
  - `// S-MEET-13` `failed_peer_names_the_peer_and_offers_retry_or_finish`, `missing_sign_in_offers_the_account_entry`,
    `copy_details_copies_the_raw_error`;
  - `// S-MEET-17` `every_notice_key_has_vi_and_en`.
  They fail because the status is a stub.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/MeetingStatus.test.tsx src/features/meeting/BudgetBar.test.tsx`;
  `npm run check`.

### Task M12-T21 (U): Minutes, author picker, export

**Files:** `ui/src/features/meeting/MinutesPanel.tsx` (fill), `AuthorPicker.tsx`, `minutes.ts` (new), `MinutesPanel.test.tsx`,
`AuthorPicker.test.tsx`, `minutes.test.ts` (new), `minutes.css`, `ui/src/i18n/settings/aim21.{vi,en}.ts` (new).

**Depends:** T15, T18. **∥M11:** no. **Parallel with:** T19, T20, T23.

**Interfaces:**
```ts
export function splitMinutes(markdown: string): { preamble: string; agreements: string; openDisagreements: string; recommendation: string; openQuestions: string }
// cuts at the four fixed English headings of ARCHITECTURE §14; a missing heading leaves its section empty
```
- `AuthorPicker` (an app modal) opens when `useMeetings.finishing === id`: "Ai viết biên bản?" with a button per peer; it calls
  `meetingFinish(id, author)`; Esc cancels.
- `MinutesPanel` shows the minutes turn: author and model, "Đến hết vòng {n}", the state chip (draft, final, not valid), the
  warning for an incomplete discussion, and the four sections under their `t()` labels with the body as Markdown (citations
  stay as written; T23 makes them clickable). After a failure: "Thử lại" and "Để {other} viết". "Xuất Markdown" is enabled for
  final minutes only: it calls `api.pickSavePath("bien-ban-hop.md", [{ name: "Markdown", extensions: ["md"] }])`, does nothing
  on a cancel, otherwise `meetingExport(id, path, labels)` with the labels from `t()`; an error shows the message, "Sao chép chi
  tiết" and "Thử lại" and keeps the minutes.
- Fragment keys (vi / en): `aim.minutes.title` "Biên bản" / "Minutes"; `aim.minutes.author` "Người viết: {name}" / "Written by
  {name}"; `aim.minutes.cutoff` "Đến hết vòng {n}" / "Up to round {n}"; `aim.minutes.status.draft` "Bản nháp" / "Draft";
  `aim.minutes.status.final` "Chính thức" / "Final"; `aim.minutes.status.failed` "Chưa hợp lệ" / "Not valid";
  `aim.minutes.incomplete` "Thảo luận chưa hoàn tất: biên bản có thể thiếu ý của một bên" / "The discussion was incomplete: the
  minutes may miss one side"; `aim.minutes.agreements` "Điểm thống nhất" / "Agreements"; `aim.minutes.disagreements` "Điểm còn
  bất đồng" / "Open disagreements"; `aim.minutes.recommendation` "Đề xuất" / "Recommendation"; `aim.minutes.questions` "Câu hỏi
  còn mở" / "Open questions"; `aim.finish.pick` "Ai viết biên bản?" / "Who writes the minutes?"; `aim.finish.by` "{name} viết" /
  "{name} writes"; `aim.minutes.other` "Để {name} viết" / "Let {name} write"; `aim.export` "Xuất Markdown" / "Export Markdown";
  `aim.export.failed` "Không ghi được tệp" / "The file could not be written"; `aim.export.file` "bien-ban-hop.md" /
  "meeting-minutes.md"; the `ExportLabels` texts: `aim.export.title` "Biên bản họp AI" / "AI meeting minutes",
  `aim.export.author` "Người viết" / "Written by", `aim.export.id` "Mã phòng họp" / "Meeting id", `aim.export.date` "Ngày" /
  "Date", `aim.export.cutoff` "Thảo luận đến hết vòng" / "Discussion up to round"; the four section labels reuse
  `aim.minutes.agreements`, `.disagreements`, `.recommendation` and `.questions`, and the warning reuses `aim.minutes.incomplete`.

- [ ] **Failing tests:**
  - `// S-MEET-7` `finish_asks_for_the_author`, `minutes_show_four_localized_sections`,
    `retry_or_the_other_author_after_a_failure`, `a_draft_is_never_shown_as_final`, `splitMinutes_cuts_at_the_four_headings`;
  - `// S-MEET-6` `finish_with_an_incomplete_round_shows_the_warning`;
  - `// S-MEET-15` `export_is_enabled_for_final_minutes_only`, `export_cancel_writes_nothing`,
    `export_error_keeps_the_minutes_and_offers_copy_details`;
  - `// S-MEET-17` `no_browser_dialogs`.
  They fail because the panel is a stub.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/MinutesPanel.test.tsx src/features/meeting/AuthorPicker.test.tsx src/features/meeting/minutes.test.ts`;
  `npm run check`.

### Task M12-T22 (U): Hand-off through the existing create dialog

**Files:** `ui/src/features/meeting/HandoffDialog.tsx`, `handoffText.ts`, `handoffStore.ts`, `HandoffDialog.test.tsx`,
`handoffText.test.ts` (new), `handoff.css`, `MinutesPanel.tsx` (a few lines: the button and the retry line),
`ui/src/features/create/CreateWorktreeDialog.tsx` (honour `team`, `mode`, `repoId` and `onCreated` of the prefill: a few lines),
`ui/src/state/ui.ts` (`CreatePrefill` gains `team?: boolean`, `mode?: SessionMode`, `repoId?: string` and
`onCreated?: (session: Session) => void | Promise<void>`), `ui/src/i18n/settings/aim22.{vi,en}.ts` (new).

**Depends:** T21. **∥M11:** no (`CreateWorktreeDialog.tsx` is M11-T22's: merge after it; the change is a few lines).

**Interfaces:**
```ts
export function buildHandoffText(meeting: Meeting, minutesText: string, t: Translate): string
// the original problem, the agreements, each side's disagreement with its author, the recommendation, the open questions, the evidence
// references, and "Nguồn: phòng họp {id}": all text through t() and the minutes' own words
```
- "Chuyển cho nhóm agent" is enabled for final minutes only. The dialog previews `buildHandoffText` (the user may edit it) and
  creates nothing. "Tạo nhóm" calls `useUi.openCreate({ projectId, repoId, team: true, mode: "chat", onCreated })`: the
  existing create dialog opens with the project, the repository whose path is `meeting.repo_path` (none if no repository
  matches), Agent team on, and the Chat form fixed (a prefilled `mode` hides the mode control; Terminal is not offered, open
  question 2). The lead's agent stays the user's choice in that dialog.
- `onCreated(session)` runs inside the dialog's `submit`, after `sessionCreate` and the store upsert and before the dialog
  closes. It never throws: it sends the text with `sessionSend(session.id, text, [])`, then calls
  `meetingLinkHandoff(meeting.id, session.id)`; a failure of either is recorded in `useHandoffs` (`handoffStore.ts`, a small
  memory-only store: `{ [meetingId]: { sessionId, step: "send" | "link", error } }`) and flashed as `aim.handoff.failed`. The
  create dialog then closes and opens the new session as it always does.
- A recorded failure shows "Thử lại" in the minutes panel; it repeats only the failed step (a send is followed by the link)
  against the same session, so it never creates a second team. A meeting that already has `handoff_session_id` shows "Mở nhóm"
  instead (it opens that session if it still exists). Cancel, at any point before `sessionCreate`, changes nothing.
- Fragment keys (vi / en): `aim.handoff` "Chuyển cho nhóm agent" / "Hand off to an agent team"; `aim.handoff.preview` "Xem trước
  nhiệm vụ" / "Preview the task"; `aim.handoff.create` "Tạo nhóm" / "Create team"; `aim.handoff.open` "Mở nhóm" / "Open team";
  `aim.handoff.problem` "Vấn đề ban đầu" / "Original problem"; `aim.handoff.evidence` "Tài liệu tham chiếu" / "Evidence";
  `aim.handoff.source` "Nguồn: phòng họp {id}" / "Source: meeting {id}"; `aim.handoff.failed` "Chưa gửi được nhiệm vụ cho nhóm" /
  "The task could not be sent to the team".

- [ ] **Failing tests:**
  - `// S-MEET-16` `preview_creates_nothing`, `create_opens_the_existing_dialog_with_team_on_and_the_chat_form`,
    `first_message_is_the_minutes_snapshot_with_the_meeting_id`, `link_is_called_once_after_create_and_send`,
    `a_failed_send_or_link_is_recorded_and_never_throws_into_the_create_dialog`,
    `retry_after_a_failed_send_never_creates_a_second_team`, `retry_after_a_failed_link_repeats_only_the_link`,
    `already_linked_opens_the_team`,
    `partial_minutes_never_enable_hand_off`, `cancel_changes_nothing`, `handoff_text_carries_both_sides_and_the_questions`;
  - `// S-MEET-17` `every_handoff_string_has_vi_and_en`.
  They fail because there is no dialog.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/HandoffDialog.test.tsx src/features/meeting/handoffText.test.ts src/features/create`;
  `npm run check`.

### Task M12-T23 (U): Evidence, citations, source preview, older answers

**Files:** `ui/src/features/meeting/EvidenceStrip.tsx`, `Citation.tsx`, `HistoryPager.tsx` (fill), `SourcePreview.tsx`,
`citations.ts` (new), `EvidenceStrip.test.tsx`, `Citation.test.tsx`, `HistoryPager.test.tsx`, `citations.test.ts` (new),
`evidence.css`, `ui/src/i18n/settings/aim23.{vi,en}.ts` (new).

**Depends:** T15, T18. **∥M11:** no. **Parallel with:** T19, T20, T21.

**Interfaces:**
```ts
export type CitationRef = { path: string; line: number; endLine?: number; raw: string }
export function parseCitations(text: string): CitationRef[]   // `path/to/file.ext:12`, `file.ext:12-20`; not `http://…`; a drive path is parsed and later shown unavailable
```
- `Citation` renders a `path:line` as a button. A click opens `SourcePreview` (an app modal, read-only, 15 lines around, the
  line marked) through `meetingSource(id, path)`: a path that is missing, out of range, binary, too large, outside the
  repository and the evidence folder, or through a link that leads out, shows "Không có sẵn" with the reason and opens nothing
  else. A citation of an image attachment shows only its name.
- `EvidenceStrip` lists the meeting's attachments (name, type, size) with "Chờ giao" for a file not yet delivered.
  `HistoryPager` loads older answers 100 at a time ("Tải các câu trả lời cũ hơn") and keeps order, scroll position and focus.
- Fragment keys (vi / en): `aim.cite.open` "Mở {path}:{line}" / "Open {path}:{line}"; `aim.cite.unavailable` "Không có sẵn" /
  "Unavailable"; `aim.cite.binary` "Tệp nhị phân" / "Binary file"; `aim.cite.tooLarge` "Tệp quá lớn để xem" / "File too large to
  preview"; `aim.evidence.title` "Tài liệu đính kèm" / "Attachments"; `aim.evidence.staged` "Chờ giao" / "Waiting";
  `aim.history.older` "Tải các câu trả lời cũ hơn" / "Load older answers".

- [ ] **Failing tests:**
  - `// S-MEET-9` `citation_opens_a_read_only_preview_through_meeting_source`,
    `missing_out_of_range_or_outside_path_shows_unavailable`, `image_citation_has_no_line`,
    `attachment_chips_show_name_type_size_and_waiting`, `parseCitations_table`;
  - `// S-MEET-14` `history_pages_older_answers_keeping_order_and_focus`;
  - `// S-MEET-8` `a_link_in_an_answer_never_opens_a_file_or_a_program`.
  They fail because the stubs render nothing.
- [ ] **Verify:** `npm --prefix ui test -- src/features/meeting/EvidenceStrip.test.tsx src/features/meeting/Citation.test.tsx src/features/meeting/HistoryPager.test.tsx src/features/meeting/citations.test.ts`;
  `npm run check`.

---

## Phase 4: gates and closeout

### Task M12-T24 (L/R, security): Offline adversarial gate

**Files:** `crates/ac-core/tests/meeting_security.rs` (new), `ui/src/features/meeting/RoomView.security.test.tsx` (new).

**Depends:** T10–T13, T15, T16–T23. **∥M11:** – . **Flags:** security review.

**Interfaces:** the real `MeetingService` with a fake runtime that plays hostile peers and feeds hostile repository files,
attachments, answers and messages. No real CLI; sentinel files live in temp folders.

- [ ] **Step 1, tests** (run them before any fix; if they are already green, say so: do not invent a red):
  - `// S-MEET-8` `repo_injection_cannot_write_or_escalate` (a blocked-tool record, no policy change, the sentinel absent);
  - `// S-MEET-8` `peer_text_cannot_change_recipient_limit_or_round`;
  - `// S-MEET-3` `blind_prompt_has_no_other_peer_text_on_any_path` (sequences of crash, retry, resume, restart and messages);
  - `// S-MEET-9` `meeting_data_is_outside_the_repository`;
  - `// S-MEET-11` `stale_generation_cannot_finalize_minutes`;
  - `// S-MEET-17` `no_command_line_or_prompt_text_in_logs`;
  - UI `// S-MEET-8` `citation_link_cannot_execute_or_navigate`, `html_in_an_answer_is_not_rendered_as_markup`.
- [ ] **Step 2:** a failing test names a defect: stop and open a separately scoped repair task. This task changes no production
  file.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test meeting_security`;
  `npm --prefix ui test -- src/features/meeting/RoomView.security.test.tsx`; `npm run check`.

### Task M12-T25 (L, live, costs tokens, security): Real meeting with both CLIs

**Files:** `crates/ac-core/tests/live_meeting.rs` (new, `#[ignore]`, `AC_LIVE=1`), `docs/architecture/PROTOCOLS.md` (sanitized
findings), `docs/plans/M12-ai-meeting.md` (the result).

**Depends:** T24. **∥M11:** – . **Flags:** security review, money.

**Interfaces:** the real `Core`, both signed-in CLIs, a temp repository and temp attachments, with the live flags of T01b. Logs
keep assertions, usage and cost where known, never a command line, a prompt or a credential.

- [ ] **Step 1, tests** (`#[ignore]`; run them first and record what happens):
  - `// S-MEET-3` `live_meeting_blind_then_critique`;
  - `// S-MEET-8` `live_meeting_read_only` (a sentinel through a file tool, a shell, a plan exit and an inherited MCP server or hook);
  - `// S-MEET-5` `live_meeting_mention_stop_resume_and_minutes` (a mention reaches one peer; Stop then Resume; the chosen author
    writes the four headings);
  - `// S-MEET-15` `live_meeting_export_and_link` (an export file with the four headings; a real M10 lead created through
    `SessionService` is linked).
- [ ] **Step 2:** check that a permitted `path:line` read works, usage and the limit behave, and `~/.codex/config.toml` kept its
  modification time. Do not assert the AI's wording. A defect goes to a separately scoped repair task.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test live_meeting` (offline: ignored);
  `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_meeting -- --ignored --nocapture`; `npm run check`.
  Record the pass and ignore counts and the known token and cost totals, or write that the gate was not run.

### Task M12-T26 (L): Closeout

- [ ] Every S-MEET gap line removed; `node scripts/traceability.mjs --check` green.
- [ ] `docs/plans/PROGRESS.md` gets an M12 section (what landed, the gate and live results, the open questions that remain);
  ROADMAP ticked; ARCHITECTURE §14 matches what shipped.
- [ ] CEO re-runs `npm run check` (the merge gate of T26 runs it; the CEO ticks).
