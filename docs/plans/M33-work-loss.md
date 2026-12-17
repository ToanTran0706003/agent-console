# M33 — Preserve work at every failed operation

Status: drafted during the implementation freeze. The owner reopened coding on 15/12/2026 for internal builds only, starting with M33.
Addendum: M33 is exempt from the 60 KB plan limit. T17 must reuse T04's SQLite draft storage.
Version read: Termplex `fc6d2a8d`; static source inspection only. No product build, tests, real accounts or running agents were used.
Read: architecture proposals, audits, gap analyses and targeted baseline source/callers/tests. Assertions below are proposed, not passing evidence.

**Goal:** A failed or uncertain send, delete, stop, save or commit preserves the user's work and gives an honest recovery action.

**Architecture:** Keep Core policy, the current serialized `Db`, generated Rust IPC types and the existing runtimes. Guard delivery and record intent before sending. Journal deletions, load before saving and report restore outcomes accurately. The lead's binding clarification excludes the single-writer conversion from M33 and assigns the second input check to M34.

**Tech stack:** Existing Rust, rusqlite, tokio, Tauri 2, React, TypeScript, Zustand and Vitest. No new dependency.

**Spec:** These protections are proposed behavior. They have not shipped.

## Global Constraints

The following values are verbatim from Termplex `AGENTS.md` at `fc6d2a8d`:

- `crates/ac-core` must not depend on tauri. Commands in `src-tauri` only convert arguments and call core.
- Types that cross IPC are defined once in Rust (`model.rs`, `agents/event.rs`) with `#[derive(TS)]`; never hand-write them in TS. `ui/src/bindings/` is generated — never edit it.
- UI code never imports `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`. Everything goes through `Api`; every new command gets a FakeApi implementation in the same task.
- Every user-visible string goes through `t()` with keys in both `ui/src/i18n/vi.ts` and `ui/src/i18n/en.ts`.
- No new dependency unless ARCHITECTURE.md §1 lists it. If you need one, stop and ask.
- Never run destructive git commands on the user's repositories from tests: tests create their own repos in temp folders (`tempfile::TempDir`).
- Tests drop the Core before its temp folder; never `mem::forget` a value that owns a TempDir.
- Tests that need the real `claude`/`codex` CLI run only when `AC_LIVE=1`; they are `#[ignore]`d otherwise.
- Keep changes inside the files the task lists. Touching another file needs a reason in the commit message.
- Windows is the target. Use `std::path::PathBuf`, never string-join paths; spawn processes with `CREATE_NO_WINDOW`.

## Review Focus

These five fault inputs need explicit regression tests; source inspection does not establish that existing coverage proves them.

1. A prompt arrives between a card snapshot and writer execution: T01 `m33_guard_rechecks_at_writer`.
2. A crash occurs after files are removed but before deletion rows are removed: T02 `m33_delete_resume_missing_path`.
3. A pipe write succeeds but recording delivery fails: T03 `m33_delivery_record_failure_is_uncertain`.
4. An older draft save resolves after a newer edit: T04 `m33_draft_stale_save_cannot_replace_newer`.
5. Another process changes the index after review: T14 `m33_commit_rejects_changed_index`.

## Execution rules for the future implementation

All tasks are sequential, T01 through T17. No parallel-safe tasks: shared Core, migrations, IPC and translations have ordered owners. Later owners consume earlier interfaces and change only their stated delta. Line ranges below refer only to `fc6d2a8d`, not shifted implementation lines. Create marks new symbols/files.

For every task: branch from the then-current main as `m33/tNN-<slug>`; read the consumed Interfaces; write its test and run the named command; observe the stated assertion failure; implement only listed changes; rerun until green; regenerate bindings with `cargo test -p ac-core --all-features export_bindings` when Rust IPC changes; run `npm run check`; request the lead's diff review; tick the task here and in `docs/plans/ROADMAP.md`; commit with the exact message listed. Never push. No command in this paragraph was executed during the study.

Each task owns its entry in `docs/plans/ROADMAP.md` and its checkbox in this plan. Rollback retains durable tables; revert code subject to each compatibility warning.

## M33-T01 — Guard text sent into an agent terminal

Added `crates/ac-core/tests/terminal_runtime.rs` because its real PTY regression expected a hook alone to authorize automated input.

Added `ui/src/features/grid/SplitView.test.tsx` because the running-terminal test required direct PTY input from a Codex pane.

Added `src-tauri/src/main.rs` because it owns the Tauri command registration.

Added `ui/src/i18n/i18n.test.ts` because the required Vietnamese wording refers to a terminal host process.

Added `ui/src/ipc/errorText.test.ts` and both `st08` dictionaries to register the new code in the exhaustive bilingual error table.

- [x] Implementation and checks complete. Lead review requested.

**Why:** Automated grid input at `GridPane.tsx:60-75` currently shares the direct key route. Check policy and expectSeq at dequeue because readiness can change while input waits.

**Files:** Create `crates/ac-core/src/sessions/input_guard.rs` and `ui/src/features/grid/GridPane.guard.test.tsx`. Modify `crates/ac-core/src/sessions/mod.rs` (module declaration and runtime-facing send), `crates/ac-core/src/sessions/terminal.rs:979-1006,1391-1432,1783-1836,1908-1999,2237-2244` (guard map, worker delivery and test seams), `crates/ac-core/tests/terminal_runtime.rs`, `crates/ac-core/src/pty.rs:302-315,327-344,348-399,1044-1086,2385ff` (owned job, writer, enqueue and cancellation test), `crates/ac-core/src/lib.rs` (Core entry), `crates/ac-core/src/error.rs`, `src-tauri/src/commands/pty.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/errorText.ts`, `ui/src/ipc/errorText.test.ts`, `ui/src/i18n/i18n.test.ts`, `ui/src/i18n/settings/st08.en.ts`, `ui/src/i18n/settings/st08.vi.ts`, `ui/src/features/grid/GridPane.tsx:60-78`, `ui/src/features/grid/SplitView.test.tsx:433-445`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Test in the new guard module and existing terminal runtime tests. This task owns only automated input; T06 owns activity acknowledgement.

**Interfaces:** Consumes `SessionState` (`model.rs:424-434`) and replaces the borrowed pre-enqueue guard contract of `PtyManager::write_gated` (`pty.rs:1044-1067`). Produces in the new module `GuardState { state: SessionState, run_token: String, reported_run_token: String, output_seq: u64, classified_seq: u64, pending_permission: bool, pending_question: bool }` and `pub(crate) fn check_no_prompt(state: &GuardState, expect_seq: u64) -> Result<()>`. Produces `Core::terminal_send_text(&self, id: &str, text: &str) -> Result<()>`, IPC `terminal_send_text { id, text } -> ()`, `Api.terminalSendText(id: string, text: string): Promise<void>`, and `ErrorCode::InputRefusedPrompt`. `GuardState` is Core-internal, not an IPC type. Its seq is a monotonic output-byte count per run; M34 supplies its host counter through the same input, with no caller change.

**Local hosting input.** Consume the current terminal’s `hosted` flag from M34 (`PtyManager::is_hosted`). Use an injected value in T01 tests. Until M34 supplies positive evidence for that run, treat it as unhosted. The preference alone cannot establish hosting. Disable card reply and grid submit with `m33.unhostedReply` while preserving drafts and Open terminal. Enforce this in Core for every local automated send, including queued team tasks, delayed Enter and retries. Check before submission and again at dequeue before consuming readiness. If hosting is off, unavailable or lost, send zero automated bytes and never fall back to a direct PTY write. Focused manual input remains available.

**Owned job and callers (fc6d2a8d):** In `pty.rs` extend `InputJob::Gated` (302–315) to own bytes, session id, run token, `expect_seq`, kind (`noPrompt` or `manual`), access to the runtime guard map and a one-shot reply. `PtyManager::write_gated` (1044–1086) must pass these through the queue. The current `gate()?` at 1060 precedes `try_send` and cannot authorize the write. Preserve team claim bookkeeping separately. Enqueue failure writes nothing and consumes no readiness. `Input::spawn` (327–344) runs `write_input` (348–399). Change its gated arm (383–395), including jobs saved as `next` behind batched keys. Keep manual `InputJob::Keys` separate (363–382).

The review's three call sites are in `crates/ac-core/src/sessions/terminal.rs`, not `pty.rs`. Each passes owned id, originating run token, classified byte watermark, `noPrompt`, bytes and reply through the same submission path.

- `TerminalRuntime::new` (1391, 1418–1432) drives production `tick_worker` (1785–1813). Bind the job to the planned run before releasing the tracker. A hook-ready Boolean alone cannot authorize it.
- Test-only `advance_worker` (1816–1836, call at 1822) passes the supplied tracker's run and matching guard snapshot through `advance_worker_with`.
- Test-only `test_tick` (2237–2244, call at 2243) passes the registered run and snapshot through `tick_worker`. It skips liveness only. Neither helper substitutes a manual job or always-ready callback.

Preserve `write_worker`/`write_steps` (1908–1959) claim ownership, handoff before paste and Enter reservation before submission. Only confirmed Enter acknowledges the claim. Check each separate paste and delayed CR (979–1006) independently. Never reuse consumed readiness for a later CR. Keep blocked work queued for fresh classification. Handle guard refusal separately from the kill-on-error branch of `settle_worker` (1985–1999). Only proven zero bytes qualify for unsent recovery. Partial writes and lost confirmation remain uncertain.

**Out of scope:** Host sequence check (M34), tmux pane inspection (M36), new status sources (M35), chat protocol steering, and agentless plain shells/Blank sessions. Do not add any automated send path for those shells. Focused terminal keys/pastes retain their existing direct route.

**Steps:**

1. Write `m33_guard_allow_list`: hosted local fixture, tokens `"run-1"`, seqs `42`, pending flags false: `assert!(check_no_prompt(&ready, 42).is_ok())`. Test a missing record at map lookup before calling the non-optional helper. Every other SessionState, token mismatch, output `43`, expect `41`, or pending flag must satisfy `.is_err()`.
2. Run `cargo test -p ac-core --all-features m33_guard_allow_list`; red: unresolved check_no_prompt, then incorrect allow/refuse assertion.
3. Core captures `expect_seq` from the current run's classified byte count when preparing delivery, never from the UI or a later dequeue. The terminal runtime owns one guard map. Under the same session lock publish only a current-run WaitingInput classification tied to its observed byte watermark. New output, intervening manual input or run change invalidates readiness. A delayed report without fresh evidence cannot restore it. At dequeue immediately before writing `noPrompt` bytes, take that lock, look up the session again, match the job token, run `check_no_prompt` (WaitingInput, matching report token, `output_seq == classified_seq == expect_seq`, no permission or question) and invalidate `classified_seq` on success in that same critical section. Release before blocking I/O. On refusal reply `InputRefusedPrompt`, write zero bytes and continue the writer. M34 then adds the host check with this same `expectSeq` behind Core.
   - Replace the `taken` cancellation shortcut (383–387, 1076–1084) and contrary test `a_gated_write_its_caller_gave_up_is_never_written` (2385). After enqueue, loss of the reply receiver never cancels authorization checks. Check and write once or refuse exactly as for a live receiver. Log the outcome without input contents, never retry. Timeout after enqueue means uncertain, never guaranteed unsent. Restart has no fresh record.
4. Write `m33_guard_rechecks_at_writer`: block the writer, prove the job at seq 42 was enqueued, then in separate cases add one output byte, publish a permission or replace the run token. Release and assert `InputRefusedPrompt` and `assert_eq!(written, b"")` for each. A pre-enqueue barrier does not count. Two jobs sharing one classification write at most once. Drop the receiver after enqueue in both ready and stale cases and assert one write or zero respectively, one logged outcome and no replay. Queued paths retain Working/NeedsPermission items and recheck at delivery.
5. Add `m33_unhosted_blocks_automated_input`. With fresh readiness, test setting off, host unavailable and host lost after enqueue. Assert zero automated bytes including paste and CR, no delivery acknowledgement and successful focused typing. UI/FakeApi must disable both submit controls, explain why, retain text and make zero send calls. For hosted terminals, grid uses terminalSendText; Core adds one CR, uses existing paste encoding. UI/FakeApi test rejected `"yes"` stays, Open invokes onOpen, no retry occurs. Direct keys remain unchanged.
6. Run all three Rust tests and `npm --prefix ui test -- src/features/grid/GridPane.guard.test.tsx`; complete common checks; commit `fix(M33-T01): guard automated terminal input at delivery`.

**Words:** `m33.unhostedReply` en “Replies are disabled because the terminal host isn’t managing this terminal. Type in the terminal instead.”, vi “Không thể trả lời tại đây vì terminal này chưa được tiến trình máy chủ quản lý. Hãy nhập trực tiếp trong terminal.” `m33.inputRefused`: en “The agent is asking something. Answer it in the terminal first.”; vi “Agent đang hỏi bạn. Hãy trả lời trong terminal trước.” `m33.openTerminal`: en “Open terminal”; vi “Mở terminal”. Use the same refusal for stale/unknown state; do not claim an approval was answered.

**Edge cases:** Permission race, pending question, old run report, seq mismatch, queue delivery after waiting, double submit, direct keys unaffected. Add an assertion that a refused send emits no UserMessage/delivered record.

**Acceptance:** Core refuses hidden/stale prompts and restarted sessions without fresh readiness. Unhosted local terminals receive zero automated bytes. M34 adds the second check for hosted writes. Keep remote and WSL card replies disabled until the M36 tmux pane check. Focused keys at `sessions/terminal.rs:3974-3996` stay direct.

**Risk and rollback:** Missing idle reports block card replies; Open terminal works. Disable automated sends on rollback. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T02 — Refuse deletion before stop; journal each destructive stage

Lead-approved follow-up in `TerminalRuntime::with_delete_lock`: after requesting a local stop, wait on `exited` for up to `KILL_WAIT` without a database lock. If the PTY is still alive, return `DeadlineExceeded` before removing files.

Lead decision: keep existing checkouts pending a fresh Delete. Resume missing owned paths and FilesRemoved only after identity checks. Added `crates/ac-core/src/sessions/runtime.rs`, `router.rs` and `runtime_chat/mod.rs` to preflight under the existing locks and skip a proven stop. Added `crates/ac-core/src/db/sessions.rs` to mark RowsRemoved in the final session transaction after the S-RS-9 transcript batches. Updated the registered migration count in `crates/ac-core/tests/core_open.rs` for 0031.

- [x] Implementation and checks complete. Lead review requested.

**Why:** `sessions/mod.rs:1939-1988` stops before removal can refuse. Safety preview is not authorisation to delete a later changed checkout.

**Files:** Create `crates/ac-core/src/sessions/deletion.rs`, `crates/ac-core/src/db/migrations/0031_deletion_journal.sql`, `crates/ac-core/tests/deletion_journal.rs`. Modify `crates/ac-core/src/db/mod.rs:145` (append migration), `crates/ac-core/src/sessions/mod.rs:1870-2115`, `crates/ac-core/src/lib.rs` (startup replay), `crates/ac-core/src/sessions/terminal.rs:4326-4360` (remote preflight/removal split), `crates/ac-core/src/git/worktree.rs` (read-only preflight seam), `ui/src/features/sidebar/DeleteSessionDialog.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. T12 and T13 later extend this journal, not a second deletion engine.

**Interfaces:** Consumes existing `SessionService::delete_checked(&self, id: &str, delete_branch: bool, check: &dyn Fn(&Session) -> Result<()>) -> Result<bool>` (`sessions/mod.rs:1930-1936`) and current deletion IPC signatures unchanged. Produces internal `DeleteStage { Checked, Stopped, FilesRemoved, RowsRemoved }`, `DeletionJob { id: String, session_id: String, delete_branch: bool, stage: DeleteStage, worktree_path: PathBuf, error: Option<String> }`, `SessionService::resume_deletions(&self) -> Result<()>`, and `SessionService::preflight_delete(&self, id: &str, delete_branch: bool) -> Result<()>`. Persist the existing local-files choice with the job; use its existing type rather than a new cleanup rule.

**Out of scope:** Automatic force-delete, automatic branch deletion beyond the original request, deletion of shared worktrees, new cleanup eligibility, archive-waiver policy (T12), and leftover-success correction (T13). Preserve all M32 dirty/detached/unreachable commit checks and lock ordering.

**Steps:**

1. Write `m33_delete_refusal_does_not_stop` against real delete/fake runtime in TempDir: dirty note.txt contains `"unsaved\n"`; `assert!(result.is_err())`, `assert_eq!(stop_calls, 0)`, session/file unchanged, journal_count 0. Repeat detached unique commit and remote preflight failure.
2. Run `cargo test -p ac-core --all-features m33_delete_refusal_does_not_stop`; red: stop_calls is 1.
3. Under existing locks: preflight; commit Checked; prove stop; commit Stopped; recheck file safety; remove files; commit FilesRemoved; atomically remove rows/mark RowsRemoved. Never hold DB across I/O. Recheck/stop failures retain session and journal error; never force removal.
4. Write `m33_delete_resume_missing_path`: crash after removal before stage commit, reopen; `assert_eq!(session_count, 0)`, stage RowsRemoved, no second start/stop. Fault before/after every stage; DB refusal before Checked stops nothing. Missing owned path completes; replaced path/registration refuses.
5. Startup resumes only identity-valid jobs. Timeout stays incomplete; UI retains session/error and Delete retry. Preserve archive behavior until T12.
6. Run `cargo test -p ac-core --all-features --test deletion_journal`; complete common checks; commit `fix(M33-T02): journal deletion and refuse before stopping`.

**Words:** `m33.deleteIncomplete`: en “Deletion did not finish. Your session is kept. Retry deletion after checking the error.”; vi “Chưa xoá xong. Phiên của bạn vẫn được giữ lại. Kiểm tra lỗi rồi thử xoá lại.”

**Confirmation addendum:** T02 already tests refusal-before-stop; T12 tests archive blocking, but neither explicitly pins cancellation or the existing conservative close confirmation. Also Modify `ui/src/features/sidebar/DeleteSessionDialog.dirty.test.tsx`, `ui/src/features/sidebar/DeleteSessionDialog.localfiles.test.tsx` and `ui/src/features/tabs/TerminalTab.test.tsx` for these tests. Keep `CloseTerminal.tsx:19,36-58` behavior: default confirmation on, failed probe or 4,000 ms silence counts as busy; do not remove the existing opt-out.

1. Before implementing T02, write `m33_delete_cancel_names_loss_and_preserves_work`: preview a running session with dirty `notes.txt` and local-only `cache.bin`; the dialog must name the session, worktree removal and listed files. Cancel/Escape yields `expect(deleteCalls).toHaveLength(0)` and zero stop/tab-close calls; the Core/temp-repo companion asserts both files, session, transcript and queue unchanged. Confirming a newly unsafe preview must hit T02's real Core refusal, still with zero stops; stale acknowledgements are not reused.
2. Run `npm --prefix ui test -- src/features/sidebar/DeleteSessionDialog.dirty.test.tsx` and the localfiles file. These are regression checks: if cancellation already passes, record that evidence and do not invent a failing test; T02's existing stop-before-refusal test supplies its required red phase. Add the integrated dirty/local-only running-session case if absent.
3. Add `m33_unknown_busy_close_requires_confirmation` in TerminalTab tests: rejected probe and unresolved probe at 3,999/4,000 ms, with `confirm_close_running = true`; before confirmation assert tab retained and close/kill calls zero. After Cancel/Escape assert `expect(closeCalls).toHaveLength(0)`; two busy tabs require separate confirmations. Run `npm --prefix ui test -- src/features/tabs/TerminalTab.test.tsx`. These preserve an existing good rule, not a claim of a new defect; include them in T02's final common checks.

**Edge cases:** Dirty, detached unique commit, remote unreachable, shared worktree, stop failure, already removed path, path replaced by another checkout, database failure between stages. Test Core is dropped before its temp folder.

**Acceptance:** Refusal preserves running work; crash recovery resumes only the original job/checkout. **Risk and rollback:** Recheck external edits; never force. Retain/recover incomplete journals on revert. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T03 — Record outgoing messages and ask answers before delivery

Lead decision: use MessageDeliveryState in Rust and TypeScript to avoid a collision with the existing agent switch DeliveryState binding.

Lead decision: add `agents/mod.rs` for the direct writer receipt and `tests/chat_runtime.rs` for the blocked-pipe regression. Direct sends wait up to 250 ms, then return `SendOutcome::Attempted { id: String }`. Background confirmation stops on run change or stop. Queue and team admission remain synchronous. In `sessions/terminal.rs`, capture and check the journaled run token before the unchanged T01 guarded write.

Lead decision: add `DeliveryRetry`, `DeliveryRow`, `delivery_list` and `CoreEvent::DeliveryChanged` for recovery after restart. Register the event in `events.rs` and `bridge.rs` and commands in `main.rs`. Show recovery by causal seq in `Transcript.tsx` and in `GridPane.tsx`, with coverage in `Transcript.test.tsx` and `GridPane.guard.test.tsx`. Update `wire.test.ts` and `PendingSend.test.tsx` for the new confirmation and duplicate warning rules.

Lead decision: redact secret answers before persistence and flag the attempt. Never retain secrets for retry. Require re-entry on the live ask and show the ended state once it closes.

Update `crates/ac-core/tests/core_open.rs` to expect 30 registered migrations after adding `0032_delivery.sql` and verify that reopening keeps that version.

- [x] Done after lead review.

**Why:** `runtime_chat/asks.rs:43-67,164-177` takes pending state and appends resolution before transport success. Transcript existence is not delivery proof.

**Files:** Create `crates/ac-core/src/sessions/delivery.rs`, `crates/ac-core/src/db/migrations/0032_delivery.sql`, `crates/ac-core/tests/delivery.rs`, `ui/src/features/chat/DeliveryStatus.tsx`, `ui/src/features/chat/DeliveryStatus.test.tsx`. Modify `crates/ac-core/src/db/mod.rs`, `crates/ac-core/src/sessions/mod.rs:2212-2344`, `crates/ac-core/src/sessions/runtime_chat/mod.rs:799-1394` (send/queue/recovery), `crates/ac-core/src/sessions/runtime_chat/asks.rs:1-180`, `crates/ac-core/src/agents/claude.rs`, `crates/ac-core/src/agents/codex.rs`, `crates/ac-core/src/agents/process.rs` (writer confirmation only), `crates/ac-core/src/agents/event.rs`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/lib.rs`, `crates/ac-core/src/team/mod.rs` (existing message delivery), `src-tauri/src/commands/sessions.rs`, `src-tauri/src/commands/mod.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/state/unsent.ts`, `ui/src/state/wire.ts`, `ui/src/features/chat/send.ts`, `ui/src/features/chat/MessageBubble.tsx`, `ui/src/features/chat/PendingSend.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Keep queue table and team admission intact. Also modify `crates/ac-core/src/agents/mod.rs`, `crates/ac-core/src/events.rs`, `crates/ac-core/src/sessions/terminal.rs`, `crates/ac-core/tests/chat_runtime.rs`, `src-tauri/src/bridge.rs`, `src-tauri/src/main.rs`, `ui/src/features/chat/Transcript.tsx`, `ui/src/features/chat/Transcript.test.tsx`, `ui/src/features/chat/PendingSend.test.tsx`, `ui/src/features/grid/GridPane.tsx`, `ui/src/features/grid/GridPane.guard.test.tsx`, `ui/src/state/wire.test.ts` and the Cargo-generated bindings.

**Interfaces:** Consumes T01 guarded terminal delivery, the current `AgentHandle` send/answer methods, and `Db::conn(&self) -> MutexGuard<'_, Connection>`. Produces Rust IPC types `MessageDeliveryState { Attempted, Delivered, Failed }`, `DeliveryItem { id: String, session_id: String, request_id: Option<String>, state: MessageDeliveryState, error: Option<String> }` (derive TS; snake_case serde states), plus `Core::delivery_retry(&self, id: &str) -> Result<DeliveryItem>` and `Core::delivery_discard(&self, id: &str) -> Result<()>`. API `deliveryRetry(id: string): Promise<DeliveryItem>` and `deliveryDiscard(id: string): Promise<void>`; add matching commands/FakeApi. Store outgoing text, attachment paths, response payload, current run token and causal transcript seq in the table; these are not extra public fields. No independent counter may reorder the transcript. The lead added `DeliveryRetry { Retry, Reenter, Ended }`, `DeliveryRow { item: DeliveryItem, seq: i64, retry: DeliveryRetry }`, `Core::delivery_list(&self, session_id: &str) -> Result<Vec<DeliveryRow>>`, `Api.deliveryList(sessionId: string): Promise<DeliveryRow[]>`, `CoreEvent::DeliveryChanged { session_id: String }` and `SendOutcome::Attempted { id: String }`.

**Out of scope:** Agent execution/acceptance guarantees, automatic resend, queue replacement, rewriting transcript history, new team features. `Delivered` means successful transport confirmation, not that the agent obeyed the message.

**Steps:**

1. Write `m33_send_failure_does_not_look_delivered`: ChatRuntime sends `"keep me"`/`"notes.txt"`; no-bytes failure yields Failed, durable payload and no reducer settlement from UserMessage. Write `m33_answer_failure_keeps_pending`: failed denial of ask-1 satisfies `assert!(pending.contains_key("ask-1"))`; no delivered resolution.
2. Run `cargo test -p ac-core --all-features m33_answer_failure_keeps_pending`; red: pending missing. UI status red: uncertain label absent.
3. Transactionally store Attempted/causal transcript before transport. Await actual writer confirmation without DB lock; only then Delivered/UI resolution. No-bytes failure becomes Failed; partial/unknown stays Attempted. Keep one final state per id.
4. Write `m33_delivery_record_failure_is_uncertain`: successful write/final DB failure, reopen: Attempted, payload intact, `assert_eq!(transport_calls, 1)`. `m33_delivery_restart_never_replays` asserts zero startup sends/answers. Reconstruct only the same run's live request; stale/ended asks refuse retry.
5. For terminal sends and Send again, enforce T01 on each attempt. An unhosted local terminal receives zero bytes and the payload remains recoverable. Send again confirms possible duplicate, then creates linked attempt; double click sends once. Discard hides attempt without answering ask. Keep pending until confirmed delivery or authoritative request end; never replay on startup.
6. Run `cargo test -p ac-core --all-features --test delivery` and `npm --prefix ui test -- src/features/chat/DeliveryStatus.test.tsx`; complete common checks; commit `fix(M33-T03): persist delivery attempts and unresolved answers`.

**Words:** `m33.deliveryAttempted`: en “Not sure it was sent”; vi “Chưa rõ đã gửi hay chưa”. `m33.deliveryFailed`: en “Could not send”; vi “Không gửi được”. `m33.sendAgain`: en “Send again”; vi “Gửi lại”. `m33.discard`: en “Discard”; vi “Bỏ”. `m33.resendWarning`: en “The agent may already have received this. Send it again?”; vi “Agent có thể đã nhận nội dung này. Gửi lại?”.

**Edge cases:** Pre-write DB failure (zero sends), final DB failure, partial write, no handle, stale token, duplicate client id, team/chat queues, answer restart. **Acceptance:** Causal transcript, honest delivery status, pending ask until confirmation, no startup replay. **Risk and rollback:** No exactly-once execution guarantee. Keep schema; incompatible readers must disable resend. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T04 — Save draft text and attachment selections in SQLite

- [x] Done after lead review.

**Why:** `state/unsent.ts:26-46,59-98` saves text only, debounces 500 ms, and suppresses storage errors.

**Files:** Create `crates/ac-core/src/drafts.rs`, `crates/ac-core/src/db/migrations/0033_composer_drafts.sql`, `crates/ac-core/tests/drafts.rs`. Modify `crates/ac-core/src/db/mod.rs`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/lib.rs`, `src-tauri/src/commands/sessions.rs`, `src-tauri/src/commands/mod.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/state/unsent.ts:1-145` (including T03 delta), `ui/src/state/unsent.test.ts`, `ui/src/features/chat/Composer.tsx:59-75` and save status, `ui/src/app/App.tsx` (hydration), `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`.

**Interfaces:** Consumes T03 durable in-flight delivery; it must not concatenate an in-flight send into an editing draft on reload. Produces Rust IPC `DraftKind { Session, Db }` (snake_case serde), `ComposerDraft { kind: DraftKind, session_id: String, text: String, attachments: Vec<String>, revision: u32 }`, `Core::draft_get(&self, kind: DraftKind, session_id: &str) -> Result<Option<ComposerDraft>>`, `Core::draft_put(&self, draft: ComposerDraft) -> Result<ComposerDraft>`, `Core::draft_remove(&self, kind: DraftKind, session_id: &str, revision: u32) -> Result<()>`. API: `draftGet(kind: DraftKind, sessionId: string): Promise<ComposerDraft | null>`, `draftPut(draft: ComposerDraft): Promise<ComposerDraft>`, `draftRemove(kind: DraftKind, sessionId: string, revision: number): Promise<void>`; matching commands/FakeApi. The T17/lead amendment adds only the kind field; the composite key is `(kind, session_id)`, with revision scoped to that key. Retain the existing wire field name: Session uses an actual session id, Db uses a workspace owner id; Db rows have no session FK/cascade. Chat uses Session everywhere, including migration. Reject older/equal conflicting writes; permit equal identical replay. Keep `Unsent { text, attachments }` for editing and separate load/save errors. T04's 200,000-character cap applies only to Session; Db text is never trimmed.

**Out of scope:** Copying attachment contents into DB, guaranteeing external files remain present, draft encryption, new draft manager UI, changing the 200,000-character existing text cap, and daily DB copies/single-writer conversion. Never silently drop an attachment path because its file is temporarily unavailable.

**Steps:**

1. Write `m33_draft_roundtrip` in TempDir: save `"Xin chào\nnext"` and `["docs/a.txt", "images/b.png"]`, reopen: `assert_eq!(draft.revision, 1)` and exact text/path order. Missing b.png must remain selected.
2. Run `cargo test -p ac-core --all-features --test drafts`; red: missing API/table. UI rehydration test red: attachments are [].
3. Store text/paths/revision atomically. Import legacy storage only after successful SQLite load with no newer draft; clear old key only after confirmed import. Read/import failure preserves original bytes. Attachment-only is nonempty; delete only matching revision.
4. Save newest dirty snapshot at 500 ms after last edit; await flush on controlled close/switch. Failure retains dirty memory/warning; lost response retries same revision. Never merge T03 in-flight delivery into editing text.
5. Write `m33_draft_stale_save_cannot_replace_newer`: revision 2/new before delayed 1/old gives `assert_eq!(saved.text, "new")`. Fake timers: zero writes at 499 ms, one at 500; failed load zero puts/removes; failed save preserves payload; completion cannot affect another session. Missing attachment keeps chip/error.
6. Run drafts and `npm --prefix ui test -- src/state/unsent.test.ts`; complete common checks; commit `fix(M33-T04): persist draft text and attachments in SQLite`.

**Words:** `m33.draftSaveFailed`: en “Draft could not be saved. Keep this window open and retry.”; vi “Chưa lưu được bản nháp. Giữ cửa sổ này mở và thử lại.” `m33.retrySave`: en “Retry save”; vi “Thử lưu lại”. `m33.attachmentMissing`: en “Attachment unavailable: {path}. Choose it again or remove it.”; vi “Không mở được tệp đính kèm: {path}. Chọn lại hoặc bỏ tệp này.”

**Edge cases:** Attachment-only draft, Unicode boundary at the existing cap, disk full, load failure, failed migration, stale saves, session deletion, in-flight send plus newer draft. **Acceptance:** After a confirmed save, reload restores text and every selected path; errors remain visible. **Risk and rollback:** A hard crash before the 500 ms save can lose the newest edits; no zero-loss claim. Old app versions cannot read SQLite drafts; retain rows and export/recover before rollback. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T05 — Keep the terminal and tab when termination fails

- [ ] Done after lead review.

**Why:** `pty.rs:1155-1173` removes the registry slot before kill; `lib.rs:1070-1073` removes tab metadata before stopping.

**Files:** Modify `crates/ac-core/src/pty.rs:1152-1187` (and adjacent unit tests), `crates/ac-core/src/lib.rs:1069-1073`, `crates/ac-core/src/sessions/terminal.rs` (`end_tabs` and slot identity), `crates/ac-core/src/tabs.rs` (close semantics), `ui/src/state/tabs.ts` (do not remove failed tabs), `ui/src/state/tabs.test.ts`, `ui/src/features/tabs/TerminalTab.test.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Create `crates/ac-core/tests/terminal_close_failure.rs`.

**Interfaces:** Consumes existing `PtyManager::forget(&self, key: &str) -> Result<()>` and `Core::tabs_close(&self, ids: &[String]) -> Result<()>`. Produces the same public signatures, with this stronger contract: failed/unproved kill retains the matching registry entry and tab; successful kill removes them. For a batch, successfully stopped tabs may be removed; every failed tab remains and the result is an error. Keep the existing per-slot instance identity so a late kill cannot remove a replacement slot.

**Out of scope:** Graceful-end protocol (M34), killing arbitrary discovered PIDs, changing quit policy, process-tree implementation rewrite. Do not hold the global registry lock during OS kill.

**Steps:**

1. Write `m33_failed_kill_keeps_retry_route`: first kill fails permission, `assert!(pty.has(key))`, tab exists; second succeeds, attempts 2, tab/slot absent, spawns 0.
2. Run `cargo test -p ac-core --all-features m33_failed_kill_keeps_retry_route`; red: has(key) false.
3. Retain identity/handles while closing; forbid replacement/write. Kill outside registry lock. Remove matching instance only on success; error restores retryability. Stop before tab metadata removal; emit no successful close on failure.
4. Write `m33_kill_failure_does_not_block_other_terminal`: paused kill cannot block second terminal's list/write. Test stale completion and batch a/b with b failure: only b remains. UI rejected close keeps b/Close, never revives a.
5. Run terminal_close_failure and `npm --prefix ui test -- src/state/tabs.test.ts`; complete common checks; commit `fix(M33-T05): retain retry ownership after failed terminal kill`.

**Words:** `m33.closeFailed`: en “Could not stop this terminal. It is kept open so you can retry.”; vi “Chưa dừng được terminal này. Tab vẫn mở để bạn thử lại.”

**Edge cases:** Failed kill, unknown exit, already ended process, same key/new instance, partial batch, slow kill, failed DB close after successful kill. **Acceptance:** A close error keeps a visible retry route without claiming the process ended. After app restart tab metadata remains; M34 provides running-process survival/reattach, which this task does not promise. **Risk and rollback:** Retained error entries occupy capacity until closed. Revert only if Close remains disabled on unproved stop. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T06 — Mark shell activity only after confirmed input delivery

- [ ] Done after lead review.

**Why:** `TerminalView.tsx:371,750-752,818` marks keyboard/paste intent before delivery. `pty.rs:997-1010` promises enqueue, not writer completion; moving the marker into `.then` without changing that acknowledgement is insufficient.

**Files:** Modify `crates/ac-core/src/pty.rs` (input writer completion and unit tests), `crates/ac-core/src/sessions/terminal.rs` (`write_tab` only), `src-tauri/src/commands/tabs.rs` (run acknowledged write off UI thread), `ui/src/features/terminal/TerminalView.tsx:365-371,490-511,750-752,818`, `ui/src/features/terminal/TerminalView.flow.test.tsx`, `ui/src/features/tabs/terminalShells.ts:13-39`, `ui/src/features/tabs/TerminalTab.test.tsx`. T01 automated input guard remains intact.

**Interfaces:** Consumes T05 close ordering and existing `Core::term_write(&self, tab_id: &str, data: &str) -> Result<()>` (`lib.rs:1114-1116`). Produces internal `PtyManager::write_confirmed(&self, key: &str, data: &str, permits: Vec<OperationPermit>) -> Result<()>`; successful return means that nonempty input's writer completed, not merely queue insertion. Keep `Api.termWrite(tabId: string, data: string): Promise<void>`; its resolution becomes this acknowledgement for shell tabs. Ordinary focused agent-terminal key delivery keeps existing batching.

**Out of scope:** Command execution/result guarantees, counting focus/navigation keys as shell input, automatic close after an uncertain write, persisting process activity across app crashes before M34.

**Steps:**

1. Write `m33_rejected_input_keeps_exit_tab`: reject termWrite("x"), emit exit 7; `expect(tab).toBeInTheDocument()`, banner 7. Successful write then exit closes; navigation/modifier intent alone does not.
2. Run `npm --prefix ui test -- src/features/terminal/TerminalView.flow.test.tsx`; red: failed-input tab closes. Rust `m33_shell_ack_waits_for_writer`: paused sink stays pending, I/O failure returns Err.
3. Add bounded writer completion response, holding permits until completion. Existing five-second bound yields uncertain failure, never activity. Mark shellTyped only after successful nonempty write; remove keyboard/paste intent calls.
4. Test empty/paste/copy-mode failure, exit before ack and old generation ack; no retroactive close or marking a new shell. Bytes are written once.
5. Run `cargo test -p ac-core --all-features m33_shell_ack_waits_for_writer` and UI test; complete common checks; commit `fix(M33-T06): mark shell activity after writer acknowledgement`.

**Words:** No new visible strings; reuse current write-error and terminal-exited translations. **Edge cases:** Rejected/empty input, paste, actual writer error, late ack and new shell generation. **Acceptance:** A shell that never received input keeps its exit diagnostics; confirmed input retains normal close-on-exit behavior. **Risk and rollback:** On uncertain delivery the tab conservatively remains. Reverting restores premature diagnostic loss. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T07 — Distinguish a started restore from a failed ledger update

- [ ] Done after lead review.

**Why:** `recovery/mod.rs:259-273` can replace a successful start with `Failed { reason: "ledger_write_failed" }`; that invites duplicate starts.

**Files:** Modify `crates/ac-core/src/recovery/mod.rs:42-48,210-285` (including exhaustive outcome matches), `crates/ac-core/tests/recovery.rs`, `ui/src/features/hosts/LostSessions.tsx:46` and outcome rendering, `ui/src/features/hosts/LostSessions.test.tsx:477`, `ui/src/ipc/fake.ts`, `ui/src/ipc/fake.recovery.test.ts`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Binding regeneration owns the generated `RestoreOutcome` delta.

**Interfaces:** Consumes `RestoreOutcome` and `RestoreResult` (`recovery/mod.rs:42-56`), existing `lost_restore` and `Api.lostRestore`. Produces additional Rust variant `RestoreOutcome::StartedNotRecorded { reason: String }`; keep the enum's existing `#[serde(tag = "kind")]` shape. Existing commands and return container remain unchanged. The reason is `"ledger_write_failed"` only after start success; read failure before start remains Failed.

**Out of scope:** Automatically restarting, pretending the ledger was saved, changing team restore ordering, adding a new restore ledger. Preserve real runtime identity for later retries/checks.

**Steps:**

1. Write `m33_restore_started_not_recorded`: start succeeds, final lost-row write fails; assert StartedNotRecorded/ledger_write_failed, `assert_eq!(spawn_calls, 1)`, session discoverable. Second restore returns AlreadyRunning/spawns still 1.
2. Run `cargo test -p ac-core --all-features m33_restore_started_not_recorded`; red: unknown variant, then Failed. UI red: missing new label/no-retry contract.
3. Add variant only after proved start; update exhaustive matches/FakeApi. Show Open/check; retry ledger saving without starting. Unproved timeout stays uncertain.
4. Test failed start/read (zero spawn), AlreadyRunning, saved ledger, vi/en and refresh without blind retry.
5. Run recovery integration tests and `npm --prefix ui test -- src/features/hosts/LostSessions.test.tsx`; complete common checks; commit `fix(M33-T07): report started restores with unsaved ledger state`.

**Words:** `m33.startedNotRecorded`: en “Started, but not recorded”; vi “Đã chạy nhưng chưa ghi nhận”. `m33.startedNotRecordedDetail`: en “The agent started. Its restore record could not be saved. Open the terminal to check it.”; vi “Agent đã chạy nhưng chưa lưu được kết quả khôi phục. Mở terminal để kiểm tra.”

**Edge cases:** Start success/final write failure, initial read failure, repeated call while live, timeout without proof. **Acceptance:** A user sees that the agent is running and is not invited to create another one; a lost-row residue survives restart for diagnosis. **Risk and rollback:** M33 cannot reattach a local process after app death; M34 owns that. Old UI cannot render the new variant; roll UI and Core back together. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T08 — Stop offering unsupported terminal worker Retry

- [ ] Done after lead review.

**Why:** `WorkerActions.tsx:25-32,81-85` returns failed/resume before checking terminal mode; core terminal retry deliberately refuses.

**Files:** Modify `ui/src/features/team/WorkerActions.tsx:11-32,81-95`, `ui/src/features/team/WorkerDock.test.tsx`, `ui/src/features/team/MeetingView.terminal.test.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Create `ui/src/features/team/WorkerActions.test.tsx`.

**Interfaces:** Consumes existing `actionKind(session: Session | undefined, peek: SessionPeek | undefined): ActionKind | null`. Produces `ActionKind` member `"terminalOpen"` and corresponding note; same function signature. Keep `api.teamWorkerRetry` and its core mode guard unchanged. Open uses the existing `onOpen` callback.

**Out of scope:** Implementing terminal retry/resume, switching provider for a running terminal, removing backend safety gates, hiding chat Retry, opening a new process on click.

**Steps:**

1. Write `m33_terminal_worker_has_no_retry` for Error/Sleeping-app-closed terminal, row/stage: no Retry/Switch/Resume; Open exists; `expect(retry).not.toHaveBeenCalled()`.
2. Run `npm --prefix ui test -- src/features/team/WorkerActions.test.tsx`; red: Retry/Resume exists.
3. Guard mode before failed/resume classification; render note/Open with existing focus behavior. Keep T03 correlated permission handling.
4. Chat Error retains Retry/Switch/Skip; app-closed chat retains Resume. Test absent/nonworker/undefined peek and keyboard.
5. Run new and MeetingView.terminal tests; complete common checks; commit `fix(M33-T08): guard unsupported terminal worker retry actions`.

**Words:** `m33.terminalRetryUnavailable`: en “This terminal cannot be retried here. Open it to check what happened.”; vi “Chưa thể chạy lại terminal tại đây. Mở terminal để kiểm tra.” Reuse T01 `m33.openTerminal`.

**Edge cases:** Terminal Error/Sleeping, chat equivalents, missing peek, stage and row. **Acceptance:** Unsupported retry makes zero IPC calls; opening retains the existing terminal identity. **Risk and rollback:** This removes a misleading action, not terminal recovery support. Revert only alongside real supported retry. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T09 — Never persist fallback state after a failed load

- [ ] Done after lead review.

**Why:** `settings.rs:69-96` substitutes defaults for undecodable settings; `dbWorkspace.ts:89,99` conflates failed reads with empty state. Fallback display never authorises overwrite.

**Files:** Modify `crates/ac-core/src/settings.rs:69-116` and `set_inner`, `crates/ac-core/src/tabs.rs` (read-before-mutation), `crates/ac-core/src/settings.rs`, `ui/src/app/App.tsx:152-175`, `ui/src/state/settings.ts`, `ui/src/state/settings.test.ts`, `ui/src/state/ui.ts:166-224,290-346`, `ui/src/state/tabs.ts:207-225`, `ui/src/state/tabs.test.ts`, `ui/src/state/dbWorkspace.ts:55-132`, `ui/src/state/dbWorkspace.test.ts`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. T04 already owns the same rule for drafts; consume it rather than reimplementing.

**Interfaces:** Consumes `SettingsService::get(&self) -> Result<Settings>` and `set(&self, patch: SettingsPatch) -> Result<Settings>`; keep public signatures. Produces UI load state `"loading" | "ready" | "error"` on each existing persisted store; each persistence entry checks its own load result. Core patch writes first strictly decode the stored keys they would replace within the same serialized DB transaction. An absent key is a successful empty load; unreadable/invalid JSON is an error for replacement. Unknown keys stay untouched.

**Out of scope:** One-writer conversion, daily copies, auto-repair, deleting malformed data, resetting settings without separate explicit user intent, layout redesign, moving DB workspace state into SQLite. Reads may show defaults for non-mutating display, with warning, but that does not make the save gate ready.

**Steps:**

1. Write `m33_settings_failed_load_cannot_save`: malformed stored block `"{broken"`, replacing patch errors; `assert_eq!(raw, "{broken")`. Failed DB read writes nothing; unrelated valid block patch preserves bad bytes.
2. Run `cargo test -p ac-core --all-features m33_settings_failed_load_cannot_save`; red: overwrite succeeds. UI rejected settings/tabs/storage reads must yield zero writes/removes for that scope.
3. Distinguish absent/valid/failed. Check at Core mutation boundary and each UI persisted scope; error retains bytes/dirty edits and offers Retry load. Apply explicit edits only after successful reload, never a fallback snapshot.
4. Test retry success, empty install, invalid workspace migration/sidebar JSON, delayed hydration and restart/mount/unmount preserving raw bytes. No auto reset.
5. Run named Rust test and settings/tabs/dbWorkspace UI test files; complete common checks; commit `fix(M33-T09): require successful loads before persisted replacement`.

**Words:** `m33.loadBeforeSave`: en “Saved data could not be loaded. Changes will not be saved until loading succeeds.”; vi “Chưa đọc được dữ liệu đã lưu. Chỉ lưu thay đổi sau khi đọc dữ liệu thành công.” `m33.retryLoad`: en “Retry load”; vi “Thử đọc lại”.

**Edge cases:** Missing key, malformed JSON, storage access denied, unknown newer fields, one bad block/one good block, delayed load, hydration effects, failed legacy migration. **Acceptance:** Failure/reload cannot replace unread stored data with defaults. **Risk and rollback:** Some previously accepted writes now refuse corrupted blocks; no automatic data repair. Revert reopens overwrite risk. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T10 — Keep overview replies across navigation and failed sends

- [ ] Done after lead review.

**Why:** `GridPane.tsx:43-78` loses local state when `App.tsx:217` unmounts the grid.
**Files:** Modify `ui/src/features/grid/GridPane.tsx:43-78`, `ui/src/features/grid/SplitView.test.tsx`, `ui/src/state/unsent.ts` (T04 store reuse); Create `ui/src/features/grid/GridPane.draft.test.tsx`.
**Interfaces:** Consumes T04 `useUnsent.set(sessionId, patch)` and T03 pending-send settlement. Produces no new store or IPC; grid uses the same session draft and in-flight ownership as Composer, and T01 `terminalSendText` for terminal replies.
**Out of scope:** Independent overview draft storage, auto retry, agentless shell injection, changing attachments the user selected in Composer.
**Steps:**
1. Write `m33_grid_navigation_keeps_reply`: type `"next task"`, unmount/reopen overview, assert `input.value === "next task"`. Start a failing send, unmount, type `"new draft"` elsewhere, reject the send, return: assert both texts remain recoverable and send count is `1`.
2. Run `npm --prefix ui test -- src/features/grid/GridPane.draft.test.tsx`; expected red: reopened input is empty.
3. Replace local text state with the existing session draft. Use shared begin/finish send ownership so completion after unmount restores the submitted text without overwriting newer edits. Clear only the submitted revision after confirmed delivery; leave attachment selections intact. For an uncertain terminal send retain its recovery state, never silently resend.
4. Test two cards, session switch, whitespace-only submit and a refusal from T01. When the local hosted flag turns false, disable reply and grid submit with T01’s `m33.unhostedReply`, retain the draft and assert no send or automatic replay. Run the new test and SplitView tests; run `npm run check`; tick ROADMAP; commit `fix(M33-T10): retain overview reply drafts outside the pane`.
**Words:** Reuse T01/T03/T04 words; no new keys.
**Edge cases:** Unmount during rejection, newer editing, different sessions, attached files. **Acceptance:** Navigation/reload after T04's confirmed save preserves the reply; failure restores it once. **Risk and rollback:** Composer and overview intentionally share one draft. Revert restores navigation loss. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T11 — Confirm queue Clear all with the loss named

- [ ] Done after lead review.

**Why:** `QueueCards.tsx:67` clears immediately.
**Files:** Modify `ui/src/features/chat/QueueCards.tsx:49-88`, its existing `ui/src/features/chat/QueueCards.test.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`.
**Interfaces:** Consumes existing `Api.sessionQueueClear(id)` and existing dialog component/pattern. Produces no Core/IPC change. Confirmation is scoped to the session/card instance that opened it.
**Out of scope:** Queue redesign, Undo, changing individual Remove or Core clear semantics.
**Steps:**
1. Add `m33_queue_clear_requires_confirmation` with 3 queued messages and 2 attachments: click Clear all; assert clear calls `0`, dialog names session and counts; Cancel/Escape leaves `3` items. Confirm once: assert clear calls `1`.
2. Run `npm --prefix ui test -- src/features/chat/QueueCards.test.tsx`; expected red: clear called before confirmation.
3. Add existing-house dialog with Cancel as initial focus. Disable duplicate confirmation while pending. Re-read displayed counts on change; if queue/session changes require fresh confirmation, never clear an unseen new item set. Failure retains rows and dialog error.
4. Test queue growth, session navigation, empty queue and rejected clear. Run the same command; run `npm run check`; tick ROADMAP; commit `fix(M33-T11): confirm loss before clearing queued work`.
**Words:** `m33.clearQueueTitle`: en “Discard queued messages?”; vi “Bỏ các tin nhắn đang chờ?”. `m33.clearQueueBody`: en “Remove {messages} queued messages and {attachments} attachments from {session}? They will not be sent.”; vi “Bỏ {messages} tin nhắn đang chờ và {attachments} tệp đính kèm khỏi {session}? Các tin này sẽ không được gửi.” `m33.clearQueueConfirm`: en “Discard queued messages”; vi “Bỏ tin nhắn đang chờ”. Reuse Cancel.
**Edge cases:** Changed queue, double click, failure, keyboard dismissal. **Acceptance:** No IPC before explicit confirmation; a clear remains durable through existing Core persistence. **Risk and rollback:** A producer can race the UI; this task does not claim an atomic server-side item-set guard. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T12 — Block deletion on archive failure; waive one failed attempt

- [ ] Done after lead review.

**Why:** `hooks/worktree.rs:283-289` logs and continues. A waiver applies only to the failed archive attempt the user confirms.
**Files:** Modify `crates/ac-core/src/sessions/hooks/worktree.rs:283-300`, T02 `crates/ac-core/src/sessions/deletion.rs`, `sessions/mod.rs:2038-2039`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/error.rs`, `crates/ac-core/src/lib.rs`, `src-tauri/src/commands/sessions.rs`, `src-tauri/src/commands/mod.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts` (all IPC paths under `ui/src/ipc/`), `ui/src/features/sidebar/DeleteSessionDialog.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Create `crates/ac-core/tests/archive_gate.rs`. Extend T02 journal using Create `crates/ac-core/src/db/migrations/0034_archive_waiver.sql` and Modify `crates/ac-core/src/db/mod.rs`.
**Interfaces:** Consumes T02 job. Produces `Core::deletion_waive_archive(&self, job_id: &str, attempt: u32) -> Result<()>`, matching command and `Api.deletionWaiveArchive(jobId: string, attempt: number): Promise<void>`. Journal adds `archive_attempt: u32`, `archive_error: Option<String>`, `waived_attempt: Option<u32>`. A waiver matches both ids; stale attempt refuses.
**Out of scope:** Persistent waiver setting, suppressing safety checks, skipping future archives, force removal.
**Steps:**
1. Write `m33_archive_failure_blocks_remove`: archive returns fixed exit `9`; assert error, checkout/session still exist, file-removal calls `0`, job contains failed attempt `1`.
2. Run `cargo test -p ac-core --all-features --test archive_gate`; expected red: removal continues.
3. Propagate run_script errors before link cleanup/removal; keep journal blocked. Display the archive error and a separate second confirmation. Confirm persists waiver only for this failed job/attempt, then resumes existing deletion checks; cancellation preserves it. Keep the existing 120-second archive limit.
4. Test stale waiver, another job, crash before/after waiver persistence and a new archive attempt; no waiver transfer. Run the same test, run `npm run check`; tick ROADMAP; commit `fix(M33-T12): gate removal on archive success or explicit waiver`.
**Words:** `m33.archiveFailed`: en “Archive failed. Deletion is paused.”; vi “Lưu trữ thất bại. Đã tạm dừng xoá.” `m33.archiveWaive`: en “Delete without this archive?”; vi “Xoá mà không có bản lưu trữ này?”. `m33.archiveWaiveDetail`: en “This waives only the failed archive shown here. The checkout will be removed.”; vi “Chỉ bỏ qua lần lưu trữ thất bại đang hiển thị. Thư mục làm việc sẽ bị xoá.”
**Edge cases/Acceptance:** Nonzero exit, timeout and missing script executable all block; restart keeps waiver/error scoped. **Risk and rollback:** Archive may have partial external effects; do not undo them automatically. Revert must retain the block. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T13 — Preserve failed leftover cleanup as incomplete deletion

- [x] Implementation and focused checks complete. Lead review requested.

The Windows regression holds a tracked file open. Git unregisters the checkout and exits with an error. The test reproduces the missing typed cleanup state and the refused retry. The existing delete preview reads that state from the journal, and the journal keeps the checkout identity in its registration field.

**Why:** `git/worktree.rs:544-552` suppresses remove_dir_all error before `sessions/mod.rs:2060-2091` removes records.
**Files:** Modify `crates/ac-core/src/git/worktree.rs:514-552` and adjacent tests, T02 `crates/ac-core/src/sessions/deletion.rs`, `sessions/mod.rs:2060-2091`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Extend `crates/ac-core/tests/deletion_journal.rs`.
**Interfaces:** Consumes T02 journal/T12 archive gate and existing `remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), GitError>`. Same return signature; leftover I/O error must propagate. FilesRemoved is not reached until the owned path is actually gone.
**Out of scope:** Recursive retry against a replacement path, treating Git registration removal as full deletion, Recycle Bin redesign.
**Steps:**
1. Add `m33_leftover_failure_keeps_session`: Git removal succeeds, inject leftover permission error; assert result error, session/transcript remain, journal error recorded, and FilesRemoved not reached.
2. Run `cargo test -p ac-core --all-features m33_leftover_failure_keeps_session`; expected red: Ok/session removed.
3. Return the leftover failure; resume from the recorded identity despite a missing Git registration. Retry only after checking path ownership, symlink/nested-repo refusal and original journal identity. Keep rows until cleanup finishes; a genuinely missing original path completes idempotently.
4. Test permission recovery, missing path and path replaced before retry. Run deletion_journal tests; run `npm run check`; tick ROADMAP; commit `fix(M33-T13): retain deletion state when leftover cleanup fails`.
**Words:** `m33.leftoverPending`: en “Checkout cleanup failed. The session is kept so you can retry.”; vi “Chưa dọn xong thư mục làm việc. Phiên vẫn được giữ để bạn thử lại.”
**Edge cases/Acceptance:** Cleanup failure remains visible across restart; retry does not delete a replacement checkout. **Risk and rollback:** Git registration may already be gone; retain its journal identity. Revert cannot safely resume these jobs. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## M33-T14 — Detect commits that differ from the review; offer safe recovery

- [ ] Done after lead review.

**Why:** `git/diff.rs:381-385`, `commands/git.rs:87-98` and `ChangesView.tsx:97-98` use the live index. Preserve hooks; pre/post-check, no manual index lock or commit-tree.
**Files:** Modify `crates/ac-core/src/git/diff.rs:381-400` and unit tests, `crates/ac-core/src/model.rs`, `crates/ac-core/src/error.rs`, `src-tauri/src/commands/git.rs:87-106`, `src-tauri/src/commands/mod.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/features/changes/ChangesView.tsx:50-101`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Create `ui/src/features/changes/ChangesView.commit.test.tsx`. Modify `ui/src/ipc/fake.git.test.ts` for the changed commit signature.
**Interfaces:** Produces Rust IPC `CommitReview { head: Option<String>, branch_ref: Option<String>, tree: String }`, `CommitResult { commit: String, matches_review: bool, differing_paths: Vec<String> }`; new `diff::review_commit(worktree: &Path) -> Result<CommitReview, GitError>`, `diff::commit_reviewed(worktree: &Path, message: &str, review: &CommitReview) -> Result<CommitResult, GitError>`, and `diff::undo_reviewed_commit(worktree: &Path, commit: &str, review: &CommitReview) -> Result<(), GitError>`. Commands `git_commit_review`, extended `git_commit` with `review`, and `git_commit_undo`; Api `gitCommitReview`, updated `gitCommit`, `gitCommitUndo` use generated types. Exact parameter order: sessionId, then message/review for commit; sessionId, commit, review for undo. An absent `head` means unborn. An absent `branch_ref` means detached HEAD at review. Neither offers Undo. Explain detached HEAD with `m33.undoDetached`.
**Out of scope:** Preventing external staging races, bypassing hooks, auto undo, force reset, merge proof (T16).
**Steps:**
1. Add `m33_commit_rejects_changed_index`: review staged `a.txt`, stage `b.txt`, commit; assert typed review-mismatch error and unchanged HEAD. Repeat changed HEAD with same staged tree. Run `cargo test -p ac-core --all-features m33_commit_rejects_changed_index`; expected red: unavailable review API or a commit incorrectly created.
2. Capture the HEAD commit, full symbolic branch ref from `git symbolic-ref -q HEAD` (for example `refs/heads/A`) and `git write-tree` when loading the reviewed diff. Preserve the original review for Undo. Re-read all three immediately before normal `git commit -F -`; refuse mismatch and refresh Changes for review again. Never take Git's index lock yourself.
3. Add `m33_commit_postcheck_detects_hook_change`: temporary hook stages `b.txt` after precheck; assert commit exists, hook ran, `matches_review == false`, `differing_paths` includes `b.txt`. Compare new commit tree and parent with review; a parent-only mismatch is still a mismatch. Return commit identity even if later status refresh fails, never invite blind re-commit.
4. Write `m33_undo_refuses_competing_update` first. In a temporary repo pause Undo after its identity checks, advance the reviewed branch A to a competing commit with a second ref update, then release. Require refusal, both A and B unchanged from immediately before release, and unchanged index and worktree. Check the UI shows the moved-branch warning without retry.
5. Add `m33_undo_targets_reviewed_branch_after_switch`. Review and commit on A, create B at that same created commit, then switch to B. Undo must move only A to the reviewed commit. HEAD remains on B and B stays at the created commit. Repeat with A advanced before Undo and assert refusal leaves both tips unchanged. Review while detached, then attach and verify Undo stays unavailable, the reason is visible and Core refuses a direct Undo request.
6. Show differing paths and offer explicit Undo only with a reviewed branch and parent. Verify the created commit’s parent equals the reviewed HEAD. Use the recorded full local branch ref, never the current HEAD or a newly selected branch. For A run `git update-ref -m "termplex: undo commit" refs/heads/A <reviewedHead> <createdCommit>`. The expected old value atomically guards A. If A moved, report `m33.undoBranchMoved` and change nothing. Preserve other Git errors. Assert index and worktree remain untouched, unborn HEAD has no Undo, hook failures remain visible and the UI makes one call only on explicit request.
7. Run all four named Rust tests and `npm --prefix ui test -- src/features/changes/ChangesView.commit.test.tsx`; regenerate bindings; run `npm run check`; tick ROADMAP; commit `fix(M33-T14): detect reviewed commit mismatches and offer recovery`.
**Words:** `m33.undoBranchMoved` en “The reviewed branch moved. Nothing was changed.”, vi “Nhánh đã xem đã thay đổi. Không có thay đổi nào được áp dụng.” `m33.undoDetached` en “Undo is unavailable because HEAD was detached at review.”, vi “Không thể hoàn tác vì HEAD không trỏ tới nhánh nào khi bạn xem thay đổi.” `m33.reviewChanged`: en “Changes changed since your review. Review them again before committing.”; vi “Nội dung đã đổi từ lúc bạn xem. Hãy kiểm tra lại trước khi commit.” `m33.commitDifferent`: en “This commit differs from what you reviewed.”; vi “Commit này khác nội dung bạn đã xem.” `m33.undoCommit`: en “Undo commit”; vi “Hoàn tác commit”. `m33.undoCommitDetail`: en “Move {branch} back to the reviewed commit without changing the index or working files.”; vi “Đưa nhánh {branch} về commit đã xem, giữ nguyên vùng stage và các tệp trong thư mục làm việc.”
**Edge cases/Acceptance:** Index/HEAD race, hook mutation/failure, unborn repo, refresh failure, later commit before Undo. Required outcome: “the commit equals what was reviewed, or the user is told and offered a safe undo”. **Risk and rollback:** A competing ref update must make Undo fail safely. This is a local recovery action, never reset pushed history automatically. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T15 — Preview project removal; commit before stopping work

- [x] Implementation and focused checks complete. Lead review requested.

**Why:** `projects.rs:303-324` cascades rows; `commands/projects.rs:72-74` calls Core removal. Do not stop work on preflight/commit failure.
**Files:** Modify `crates/ac-core/src/lib.rs:563` (remove_project), `crates/ac-core/src/projects.rs:303-324`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/db/mod.rs`, `src-tauri/src/commands/projects.rs:72-74`, `src-tauri/src/commands/mod.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/features/sidebar/ProjectMenu.tsx:60-66`, `ui/src/features/sidebar/Sidebar.test.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Modify `crates/ac-core/tests/chat_runtime.rs:391` for the changed remove_project signature. Create `crates/ac-core/src/project_removal.rs`, `crates/ac-core/src/db/migrations/0035_project_removal.sql`, `crates/ac-core/tests/project_removal.rs`.
**Interfaces:** Produces Rust IPC `ProjectRemovalPreview { token: String, session_ids: Vec<String>, queued_messages: u32, transcript_items: u32 }`, `ProjectRemovalResult { cleanup_pending: bool }`; `Core::project_remove_preview(&self, id: &str) -> Result<ProjectRemovalPreview>` and changed `Core::remove_project(&self, id: &str, token: &str) -> Result<ProjectRemovalResult>`. Add `project_remove_preview`; extend project_remove and API/FakeApi equivalently. Preview token binds the affected row set/counts; changed data requires fresh confirmation. New journal survives project FK cascade and records runtime identities before commit.
**Out of scope:** Deleting repository/worktree folders, remote-owned session removal (keep refusal), silently discarding new unseen work.
**Steps:**
1. Add `m33_project_commit_failure_keeps_running`: project with 2 sessions, 3 queue items and 4 transcript items; fail transaction commit; assert all counts unchanged, both runtimes alive, `stop_calls == 0`. Run `cargo test -p ac-core --all-features --test project_removal`; expected red: stop called before DB failure.
2. Preview/confirm affected sessions, queued prompts and chats. Under existing worktree/session fences revalidate token and preflight; transactionally store cleanup identities and remove rows. Stop/forget only after successful commit. Return cleanup_pending on any cleanup failure; never return an ordinary failure implying rows remain after committed removal.
3. Test preflight refusal, stale preview, successful commit/kill failure, reopen/retry cleanup by captured instance, unchanged folders and no duplicate removal. Run same test; regenerate bindings; run `npm run check`; tick ROADMAP; commit `fix(M33-T15): preserve running work when project removal cannot commit`.
**Words:** `m33.projectRemovalLoss`: en “Remove {sessions} sessions, {messages} queued messages and {items} chat items? Repository folders stay.”; vi “Bỏ {sessions} phiên, {messages} tin nhắn đang chờ và {items} mục hội thoại? Giữ nguyên thư mục mã nguồn.” `m33.projectCleanupPending`: en “Removed, cleanup pending”; vi “Đã bỏ dự án, đang chờ dọn dẹp”.
**Edge cases/Acceptance:** Preflight/commit failure preserves every row and runtime; committed cleanup failure remains journaled and visible after restart. **Risk and rollback:** Rows are intentionally removed on confirmed success; cleanup retains process identity, not a conversation backup. Keep journal on revert. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T16 — Delete a branch only with preview-bound tip and merge proof

- [x] Implementation and focused checks complete. Lead review requested.

**Why:** `git/worktree.rs:700-715` provides plain `branch -d` and tip-CAS deletion; the former alone does not prove the intended merge.
**Files:** Modify `crates/ac-core/src/git/worktree.rs:700-730`, T02 `crates/ac-core/src/sessions/deletion.rs`, `sessions/mod.rs:1870-2115`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/db/mod.rs`, `src-tauri/src/commands/sessions.rs`, `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Create `crates/ac-core/src/db/migrations/0036_delete_branch_proof.sql`, `crates/ac-core/tests/delete_branch_proof.rs`.
**Interfaces:** Consumes T02 job and `delete_branch_if_at(repo: &Path, branch: &str, commit: &str) -> Result<(), GitError>`. Produces Rust IPC `BranchMergeProof { target: String, base: String, result: String, branch_tip: String }`; extend DeletePreview with `branch_proof: Option<BranchMergeProof>` and deletion request with its expected proof. Journal stores it before stopping. Missing proof means keep branch, never force. API/FakeApi carry generated proof unchanged.
**Out of scope:** Agent prose as merge proof, automatic merge, branch force deletion, inferring a squash/cherry-pick merge from ancestry alone.
**Steps:**
1. Add `m33_branch_tip_changed_is_kept`: capture proof, advance source branch in the temp repo, delete session requesting branch removal; assert source ref remains at new tip and result says branch kept. Run `cargo test -p ac-core --all-features --test delete_branch_proof`; expected red: baseline lacks proof or removes using only current merge state.
2. Capture target ref, pre-merge base OID, merge result OID and reviewed source tip from verifiable Git evidence. Validate base/source are ancestors of captured result and target still resolves to result; ambiguous/no evidence keeps branch. Recheck checked-out worktrees and protected-branch rules, then use expected-tip `update-ref -d` through existing helper. CAS failure keeps branch with reason. No `-D` fallback.
3. Test absent proof, moved target, wrong result, restart with proof, source ref race after check, checked-out branch and valid unchanged proof. Successful session deletion with retained branch is a distinct visible result. Run same test; regenerate bindings; run `npm run check`; tick ROADMAP; commit `fix(M33-T16): bind branch removal to reviewed tip and merge proof`.
**Words:** `m33.branchKept`: en “Session deleted; branch kept: {reason}”; vi “Đã xoá phiên; giữ lại nhánh: {reason}”. Reasons `m33.branchChanged`: en “The branch changed since preview.”; vi “Nhánh đã đổi từ lúc xem trước.” `m33.mergeUnproved`: en “The intended merge could not be verified.”; vi “Chưa xác minh được lần hợp nhất dự kiến.”
**Edge cases/Acceptance:** Missing/stale proof or moved tip preserves branch through restart; valid unchanged proof permits only CAS deletion. **Risk and rollback:** Squash/rebase workflows without recorded proof keep branches conservatively. Revert must disable branch removal rather than weaken proof. **Model:** stronger model, design-sensitive. **Reviewer:** lead.

## M33-T17 — Restore SQL drafts without trimming or silent save failure

- [ ] Done after lead review.

**Why:** `dbWorkspace.ts:43-68,83-88,120-130` caps SQL at 256 KiB, keeps 30 tabs and clears SQL to fit 1 MiB; save failure is memory-only. `DbView.tsx:85-127` restores/flushes that state. Reuse SQLite, not a second journal.

**Files:** Modify `ui/src/state/dbWorkspace.ts:43-140`, `ui/src/state/dbWorkspace.test.ts`, `ui/src/features/db/DbView.tsx:85-127`, `ui/src/features/db/DbView.workspace.test.tsx`, `ui/src/features/db/DbTree.test.tsx`, `ui/src/features/db/ask/AskAgentMenu.tsx` (initialize caller), `ui/src/features/db/ask/AskAgent.test.tsx`, `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`. Extend T04's `crates/ac-core/tests/drafts.rs` and FakeApi draft cases in `ui/src/ipc/fake.ts`. T04 owns the shared schema/Core/API implementation; this task adds its Db consumer, not another migration/service.

**Interfaces:** Consumes the amended T04 `DraftKind::Db`, `ComposerDraft`, `draftGet`, `draftPut`, `draftRemove`, revision protection, 500 ms debounce and visible save failures; T09 supplies load-before-save. Use one stable owner id `"main"` for the app's existing database workspace, so the key is `(Db, "main")`, distinct from every session id. `ComposerDraft.text` stores a version-1 JSON snapshot of the existing `DbWorkspace` with every query tab and its full SQL; attachments is `[]`. This is an opaque saved document string, not a second handwritten IPC type. Persist no result rows/plans/raw errors or `memory` payloads.

Change the existing UI store method to `initialize(api: Api, connections: DbConnection[]): Promise<void>` and `flushDbWorkspace(): Promise<void>`; update all listed callers, awaiting hydration before setting initialized. The store serializes pending saves and revisions; no duplicate initialization or out-of-order snapshot overwrite. Keep existing workspace metadata and object-tab restore behavior; object tabs restore in Structure mode. Existing `persistable` may still budget non-SQL cache metadata, but neither SQLite projection nor hydration may truncate SQL or drop a query tab to meet that cache budget.

**Out of scope:** New database execution, automatic query replay, sending SQL to an agent, result-set persistence, workspace redesign, second draft table/journal, background autosync, changing chat draft behavior. Draft saving never calls dbRun or any agent-send API.

**Steps:**

1. Write `m33_db_workspace_sql_roundtrip_without_trim`: construct 31 query tabs, each containing `"-- Tiếng Việt\n" + "x".repeat(270_000)`, with tab 1 active. Persist through FakeApi/shared drafts, reset store and hydrate; for each id assert `expect(restored.sql).toBe(original.sql)`, tab count `31`, active id unchanged, and `expect(dbRun).not.toHaveBeenCalled()`. The snapshot exceeds both former 256 KiB/tab and 1 MiB/workspace budgets. Add a shared-Core test storing this exact snapshot as `(Db, "main")`, reopen temp DB and assert full byte equality and Session/Db key isolation.
2. Run `npm --prefix ui test -- src/state/dbWorkspace.test.ts`; expected red is fewer than 31 tabs or shortened SQL. Run `cargo test -p ac-core --all-features --test drafts`; the new Db case must pin untrimmed roundtrip/key isolation, not merely test JSON serialization.
3. Read SQLite before any save. If absent, read/validate legacy `ac.db.workspace` without applying SQL/tab trimming, save the complete snapshot and only then remove its legacy key/trim notice. Existing historical truncation is unrecoverable; do not claim to reconstruct missing SQL. Read/decode/import failure preserves original storage and offers Retry load, with zero writes/removes. Preserve drafts for temporarily unavailable connections in the backing snapshot; do not execute them or erase them when filtering visible connected tabs.
4. Save the newest snapshot 500 ms after the last edit; no SQL cap, whitespace normalization or truncation. Reuse T04 same-revision idempotence/stale revision rejection. Promise-aware controlled callers await flush; React cleanup/beforeunload can only start a best-effort flush, not delay native process exit. A failed/quota/too-large save retains full dirty memory and the last confirmed snapshot, displays warning/Retry, and never marks saved. Warn before a controlled discard/close would lose dirty SQL; Cancel keeps it. A hard kill within the debounce or after a failed save can still lose unconfirmed edits.
5. Write `m33_db_workspace_failed_save_keeps_sql`: save revision 1, edit revision 2, reject save; assert full revision-2 text in memory, visible warning and stored revision 1 unchanged. Retry revision 2, reopen: exact revision 2. Add no-save-before-load, stale completion, missing connection then reconnect, failed legacy import, corrupted snapshot, controlled discard Cancel, and restore-zero-execution/agent-send tests. Newer edits cannot be replaced by a late revision-1 completion. Removed SQL is deleted from the snapshot only after an explicit user close/discard, never because a connection/catalog is missing.
6. Run the two commands above and `npm --prefix ui test -- src/features/db/DbView.workspace.test.tsx`; run `npm run check`; tick ROADMAP; commit `fix(M33-T17): preserve full SQL drafts in shared SQLite storage`.

**Words:** `m33.sqlDraftSaveFailed`: en “SQL drafts could not be saved. Keep this window open and retry.”; vi “Chưa lưu được bản nháp SQL. Giữ cửa sổ này mở và thử lại.” `m33.sqlDraftDiscard`: en “Discard unsaved SQL in {tabs} tabs? These latest edits could not be saved.”; vi “Bỏ SQL chưa lưu trong {tabs} tab? Chưa lưu được những thay đổi mới nhất này.” `m33.sqlDraftConnectionMissing`: en “SQL drafts are kept for an unavailable connection. Restore the connection to reopen them.”; vi “Đã giữ bản nháp SQL của kết nối hiện không có. Khôi phục kết nối để mở lại.” Reuse T04 Retry save and T09 Retry load; Cancel is the default on discard confirmation.

**Edge cases:** Large Unicode SQL, >30 query tabs, storage failure, old/new completion, missing connection, failed migration, corrupted JSON, reload while save pending, object tabs and empty SQL. **Acceptance:** A confirmed save restores every query's exact SQL after restart without running it. Budget pressure never silently clears SQL; failures/controlled discard name the loss first. **Risk and rollback:** Only confirmed saves survive a hard crash; SQLite failure is not a durability guarantee. Legacy already-trimmed SQL cannot be recovered. Keep Db rows on rollback; old versions cannot read them. **Model:** Codex GPT-6.1-Sol. **Reviewer:** lead.

## Self-review and handoff

**Local and remote terminals:** Send zero automated bytes on unhosted local terminals in T01, T03 and T10. T14 binds Undo to the reviewed branch and disables it for detached reviews. M36 owns remote stop confirmation, proof for each owned target and keeping the app open when the outcome is unknown.

**Scope:** T01 checks the guard at dequeue. T14 requires atomic Undo. Recoverable removal by default remains deferred to remote hardening and interface work. Refreshing Changes after external Git updates without transcript activity belongs to the interface work.

**Coverage:** Input guard → T01; refuse-before-stop/journal → T02; messages/asks → T03; SQLite drafts and attachments → T04; failed kill → T05; shell activity → T06; started-not-recorded → T07; terminal retry → T08; load-before-save → T09; overview draft → T10; queue confirmation → T11; archive gate → T12; leftover cleanup → T13; reviewed commit → T14; project removal → T15; branch proof → T16; SQL draft restore → T17. All 18 items are covered by 17 sequential tasks. Cancellation and close confirmation regressions are explicitly in T02; T12 owns archive-waiver confirmation.

**Types/order:** T01 precedes M34. T12/T13/T16 extend T02's journal. T10 consumes T03 delivery/T04 drafts; T17 consumes T04's kind-aware table/API with `(Db, "main")`, no second journal. T15 commits rows before cleanup; session deletion removes files first. Migrations append 0031–0036 in task order. Rust owns IPC types; regenerate bindings. Shared-file deltas are sequential.

**Review Focus placement:** Prompt/writer race T01; removal crash T02; final delivery write failure T03; stale draft save T04; index mutation T14. These are proposed tests, not results. Full implementation checks are required by every task.

**Open questions for lead:** The proposed architecture decisions still need owner approval. T14 unborn HEAD intentionally has no Undo; approve that limitation before implementation. T16 keeps a branch when historical intended-merge evidence is absent; no architecture decision authorises fabricating that proof. Cross-process Git races remain detectable/recoverable, not fully prevented. Study validation cannot prove executable correctness; lead reviews signatures/fixtures.
