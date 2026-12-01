# M18 — Trải nghiệm làm việc (Work experience) Implementation Plan

Fourteen things that make a day of work with many agents faster and calmer: type the task when you create the session,
see what creating is doing, clone with progress, recall what you sent, a terminal under the chat, toasts that say what
is asked and replace each other, a palette that finds by fuzzy match, hints that follow your own keys, a status bar you
can click, a team lead that sees and merges its workers' branches, a review of all changes with comments to the agent,
search in the transcript, settings that show what you changed, and session cards that say what happened last.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:** S-UX-1..14 (SPEC §24). Tasks are **ordered by value ÷ effort**: the small, high-value ones first, the large or
risky ones (merge, hunk staging) last.

**Done criteria:**
- No test starts a real `claude`, `codex`, `git clone` over the network, or shows a real toast: chat tests use the
  existing fake agent, clone tests clone a local bare repository in a `TempDir`, toast tests check the XML and the
  decision, never `Show()`.
- Nothing is sent by itself twice: the first message follows the at-most-once rule of ARCHITECTURE §15.2
  (`first_message_never_resent_after_restart`, T09).
- No data loss: clone cancel removes only the folder it created (`cancel_never_deletes_existing_folder`, T18); merge
  refuses a dirty or working lead and aborts on conflict (`merge_conflict_aborts_and_leaves_tree_clean`, T20); hunk
  staging refuses a stale hunk (`stale_hunk_refused`, T23).
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-UX-1..14 covered or accepted.

**Architecture:** ARCHITECTURE §19.
- **Pure, table-tested:** `ui/src/features/palette/fuzzy.ts`, `ui/src/features/chat/history.ts`,
  `crates/ac-core/src/notify_rules.rs` (toast text, quiet hours), `crates/ac-core/src/git/clone_progress.rs`,
  `crates/ac-core/src/git/hunk.rs`, `crates/ac-core/src/cost_days.rs`.
- **Two migrations** (T11, T21): `sessions.last_activity_at` + `sessions.last_text`; `cost_days`.
- **IPC:** changed `session_create` (progress channel, `first_message`), `project_clone` (progress channel, id); new
  `project_clone_cancel`, `settings_defaults`, `cost_today`, `git_stage_hunk`, `team_merge_worker`; team MCP tool
  `team_diff`. One event, `toast-focus` (T04), replaces the `open-session` that a focus after a toast sent.

**Tech stack:** Rust (ac-core, rusqlite, the existing `git`, `sessions`, `team`, `notify_rules`), Tauri 2 (`Channel`,
`request_user_attention`, `set_overlay_icon`), WinRT toasts through the `windows` crate features already in
`src-tauri/Cargo.toml:24`, React 19 + TS, Vitest. **No new crate, no new `windows`/`windows-sys` feature, no npm
package.** ARCHITECTURE §1 is unchanged.

**Needs approval (not in M18):** `tauri-plugin-deep-link`, for a toast click that opens its session from the Action
Center and after the app restarts (S-UX-6 keeps a no-dependency fallback).

**Spec:** `docs/product/SPEC.md` §24 S-UX-1..14 (added by T00), with the amended lines S-CH-10, S-TM-2, S-NT-1, S-PA-2,
S-ST-2, S-SB-6, S-TEAM-3, S-TEAM-12 and DESIGN.md "No prompt box". Reused: S-CW-*, S-CH-4..6, S-CX-2, S-MD-1, S-PM-1,
S-SV-2, S-CG-*, S-SE-2, S-UB-5 item 4 (at most once), S-GL-4..12.

**Source:** the user's approval of 23/11/2026 (items 1–14 of "Trải nghiệm làm việc") and the audit of 23/11/2026,
sections 4–7, 9–12, 17 (`~/.claude/dossiers/agent-console/2026-11-16-implement/mockups/audit-2026-11-23.html`).

## Current state (read in code, 23/11/2026)

| Item | Where | What happens today |
|---|---|---|
| 1 First message | `ui/src/features/create/CreateWorktreeDialog.tsx:321`; `ui/src/bindings/CreateSessionInput.ts:5` | No prompt field (a reference-parity decision of 16/11, DESIGN.md "No prompt box"). Agent ready = `Inbound::Models` in `sessions/runtime_chat/mod.rs:1546`. Queued sends exist (`sessions/queue.rs`, `queued_messages`; at-most-once marker `team.sending:<id>`, `queue.rs:113-147`). |
| 2 Create steps | `CreateWorktreeDialog.tsx:372-374` | Only "Đang tạo…" on the button. |
| 3 Clone | `crates/ac-core/src/projects.rs:295`; `git/mod.rs:261-302`; `AddProjectDialog.tsx:81`, `:214` | `git clone` blocks in `wait_with_output`: no progress, no cancel, no timeout; the button says "Đang clone…". |
| 4 History, Codex commands | `ui/src/features/chat/Composer.tsx:191-195`; `state/commands.ts`; PROTOCOLS.md:183-196 | ↑ only moves a menu highlight. Codex has no slash list; the composer shows a hint. |
| 5 Terminal | `features/chat/ChatView.tsx:84-86`; `sessions/terminal.rs:1198`, `:3060-3081`; `TerminalView.tsx:97-102` | The core opens a shell for a chat session on key `<id>:shell`; no UI calls it since 17/11. |
| 6 Toasts | `src-tauri/src/notify.rs:24`, `:84`, `:208-216`; `notify_rules.rs:68-81`; `main.rs:55-56` | No Tag/Group (toasts pile up), always silent, text without project or the request, no taskbar flash or overlay; a focus within 60 s of a toast jumps to that session, so a normal Alt-Tab is hijacked. |
| 7 Ctrl K | `features/palette/search.ts:31-38`, `:67-70`; `Palette.tsx:86-106` | Folded substring only, no highlight; Theme toggles dark↔light only; a project only expands in the sidebar; no recent actions; no commands for the open session. |
| 8 Hints | `app/TitleBar.tsx:37`, `app/App.tsx:255`, `CreateWorktreeDialog.tsx:375`, `Palette.tsx:85,89,104`, `settings/panes/appearance/index.tsx:50`, i18n `sidebar.newWorkspaceTip`, `p4.empty.shortcut`, `hint.working`, `hint.working.steer` | Hard-coded "Ctrl K", "Ctrl N"…, wrong after a rebinding. The registry is `settings/shortcuts.ts:3-23`, `panes/shortcuts/actions.ts:44,57`. |
| 9 Status bar | `statusbar/StatusBar.tsx:105`; `statusbar/chips.ts:34`; `needs/needs.ts:24,33` | Counts are a static span; errors are folded into "cần bạn". `Session.cost_usd` is a session total; no cost per day (`usage_analytics.rs:89-105` has tokens per day). |
| 10 Team | `team/mod.rs:4013` (`team_status`), `:3889-3892`, `:2061-2064`; `team/mcp.rs:172-198`; `features/team/MeetingView.tsx:103`; i18n `team.meeting` | `team_status` has no branch, worktree or commits; sending to a Terminal worker fails "not supported yet"; no diff tool, no merge; the view is "Cuộc họp", which the M12 "Phòng họp AI" will clash with. |
| 11 Changes | `features/changes/ChangesView.tsx:92-93`; `DiffPage.tsx:43`; `git/diff.rs:31,114,126` | One file's diff at a time; stage per file only. |
| 12 Transcript | `features/chat/Transcript.tsx:140`; `MessageBubble.tsx:21`; PROTOCOLS.md:13, :194, :277 | No Ctrl F, no copy of a message, no edit and resend. PROTOCOLS records no rewind for either CLI (`thread/fork` "not tried"). |
| 13 Settings | `settings/filter.ts:27-50`; `primitives/SettingsRow.tsx:4`; `model.rs:823`; `ipc/seed.ts:28` | Search only in the current language; reset exists ad hoc in five panes. |
| 14 Card | `sidebar/SessionCard.tsx:127-157`; `bindings/Session.ts:12-16`; `sessions/peek.rs:132` | No last-activity time and no last message on the card; `SessionPeek` exists per session (Split view), too heavy for every card. |

## Benchmark (what the leaders do, what M18 does better)

| Item | Leaders | M18 |
|---|---|---|
| 1 | Conductor, Cursor background agents and the Codex app take the task in the create box | the same, plus the message survives a crash before the agent is ready and is never sent twice (shown as a queued card until sent) |
| 2, 3 | Conductor shows setup output; VS Code clone shows progress and cancels | named steps with the failing step marked; clone percent and Huỷ that removes only what it created |
| 4 | Claude Code and Warp: ↑ recalls history; Codex CLI has its own `/` commands | ↑ per session from the transcript; Codex gets the app's own `/compact`, `/model`, `/effort`, `/mode`, marked as app commands |
| 5 | Conductor, Cursor, VS Code: a terminal panel beside the agent | a drawer on the chat with the session's own shell, kept alive when hidden |
| 6 | Claude desktop and the Codex app: one toast per event; Linear groups | one toast per session that replaces the last one, project and request in the text, taskbar flash and count, sound and quiet hours |
| 7 | VS Code, Linear, Raycast: fuzzy with highlight, recent first | in-house fuzzy with highlight, Vietnamese accents folded, commands for the open session |
| 8 | VS Code shows the live keybinding in every hint | every hint reads the live binding; a test forbids hard-coded key text |
| 9 | Cursor and Claude desktop show cost per conversation | clickable counts and today's estimated cost across sessions |
| 10 | Conductor shows each workspace's diff and merges | the lead sees each worker's branch and commits, reads its diff with `team_diff`, and the user merges with one checked click |
| 11 | GitHub PR review, Cursor review, VS Code hunk staging | a stacked "Xem tất cả" with comments sent to the agent as a draft, and hunk staging that refuses a stale hunk |
| 12 | Claude desktop: copy, edit; Claude Code `/rewind`; VS Code find | find with highlight, copy, edit-and-resend; rewind waits for a protocol spike (Later) |
| 13 | VS Code: modified bar and reset per setting, search in English | modified dot and reset per row, search in Vietnamese and English at once |
| 14 | Linear and Conductor: last activity and a line of the last message | the same, updated on whole messages only (no sidebar redraw per streamed word) |

## Global Constraints

- AGENTS.md applies in full: test first; exact names; ts-rs for every IPC type; a FakeApi implementation for every new
  or changed command in the same task; `t()` with vi and en keys; `ac-core` without tauri; `CREATE_NO_WINDOW`;
  `PathBuf` only.
- **No new dependency.** ARCHITECTURE §1 is unchanged. Taskbar flash and overlay use Tauri's own window API
  (`request_user_attention`, `set_overlay_icon`); if Step 0 of T03 shows either is missing in this Tauri version, the
  task stops with `> BLOCKED:` (a `windows` feature such as `Win32_UI_WindowsAndMessaging` needs approval).
- **No real CLI, network or toast in tests.** Chat tests use the existing fake agent; clone tests use a local bare repo
  in a `TempDir`; team tests use the existing fake team harness; notify tests check decisions and XML only.
- **At most once** (data loss): the first message (T09) follows ARCHITECTURE §15.2: stored before it is written, handed
  off at the first byte, never resent when uncertain. Terminal pastes by the team (T19) follow the same rule.
- **Never by itself:** no merge, stage, send of a review comment, Ctrl K session action or palette jump runs without the
  user's click or key; a review comment and a "Sửa và gửi lại" go into the composer and the user presses Gửi.
- **Quality bar (user, 23/11/2026).** Every UI task:
  - **matches or beats the named leaders** (Conductor, Cursor, Claude desktop, the Codex app, Warp, VS Code, Linear):
    its Review line says how they handle the moment and what M18 does better; "the same as X" needs a reason;
  - **natural Vietnamese with consistent terms**: phiên, worktree, nhánh, tin nhắn, gửi, xếp hàng, cần bạn, lỗi, đang
    chạy, thông báo, phím tắt, bảng nhóm, thành viên; a Vietnamese wording review is part of Review;
  - **no raw error text**: a backend error shows a translated title (the M16 error-code mechanism once it lands; until
    then each new M18 error is a structured kind with a `t()` title) with the raw detail under it and Copy (S-GL-12);
  - **every state designed**: empty, loading, error, offline (agent missing, CLI not signed in, git missing), and the
    pending, uncertain and refused states the core can reach;
  - **keyboard and a11y**: every action reachable by keyboard, a visible focus ring, names for icon buttons, live regions
    for what changes (S-GL-6, S-GL-8), IME rules (S-GL-10);
  - **no dead button and no half-done state**: a control does what it says or is not shown; a disabled control says why.
  A UX review and a Vietnamese wording review are done in addition to the code review, and their findings are fixed
  before merge.
- **UI:** no browser `alert`, `confirm` or `prompt`. Each UI task owns its i18n fragment
  `ui/src/i18n/settings/ux<nn>.{vi,en}.ts`. Every new shortcut is in the registry (`features/settings/shortcuts.ts`),
  rebindable, conflict-checked, and its hints read the live binding (T01). C1–C10 of DESIGN_SYSTEM §0.1 apply, with
  screenshots light/dark at 1440×900 and 960×600.
- **M16 first where files overlap.** M16 (stability) owns: the composer draft (`Composer.tsx`, `state/unsent.ts`),
  transcript paging (`Transcript.tsx`, `state/transcript.ts`), sidebar memoisation (`Sidebar.tsx`, `SessionCard.tsx`),
  backend error codes, and the quit confirm (`App.tsx`). An M18 task that touches one of these files merges after the
  M16 task that owns it, or rebases on it.
- **Traceability:** T00 adds every S-UX id with an "Accepted gap: planned in M18-Tnn" line; the task whose test names the
  id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:** **R** = Rust worker, **U** = UI worker, **L** = lead/CEO. The UI lane is serial. **∥** = parallel-safe:
  touches no shared file (`src-tauri/src/main.rs`, `ui/src/ipc/*`, `crates/ac-core/src/model.rs`, generated bindings,
  `ui/src/app/App.tsx`) and no file of an open task of M15, M16 or M17, and waits for none.

## Edge cases (each has a red test in the task named)

- **App closes after the first message is handed off and before the agent confirmed:** uncertain, never resent, shown
  with Sao chép. T09 `first_message_never_resent_after_restart`.
- **The agent never gets ready** (CLI missing, sign-in): the first message stays pending with **Gửi lại** and
  **Sửa**. T09 `first_message_pending_when_agent_fails_to_start`.
- **Ledger context (S-LG-5) and auto-rename (S-CW-9) with a first message:** the context is prepended once, the session
  is renamed from it. T09 `first_message_gets_ledger_context_and_renames`.
- **Setup script fails:** the step is marked failed with its output tail; the session exists and opens. T07
  `setup_failure_marks_step_and_keeps_session`.
- **Clone cancelled into a folder that existed:** nothing deleted. T18 `cancel_never_deletes_existing_folder`.
- **Clone stalls (no output 120 s):** "Không thấy tiến triển" with Huỷ; never killed by itself. T18
  `stall_shows_note_without_killing`.
- **↑ with text in the box:** moves the caret, never replaces the draft. T02 `up_with_draft_moves_caret`.
- **Quiet hours across midnight** (22:00–07:00): T03 `quiet_hours_across_midnight`.
- **Fifty toasts from one session:** one in the Action Center. T03 `toast_tag_is_session_id`.
- **Alt-Tab after a toast:** never switches session. T04 `focus_after_toast_never_switches_session`.
- **A rebinding to "none":** hints disappear rather than show a stale key. T01 `unbound_action_shows_no_hint`.
- **Merge with a dirty lead worktree, a working lead, or a conflict:** refused, or aborted with the conflicting files
  listed and the tree clean. T20 `merge_refused_when_lead_dirty_or_working`, `merge_conflict_aborts_and_leaves_tree_clean`.
- **Terminal worker busy when the lead sends:** the message waits for its prompt; pasted once. T19
  `send_waits_for_idle_and_pastes_once`.
- **Hunk changed between view and click:** refused, the diff reloads. T23 `stale_hunk_refused`.
- **Cost unknown for Codex:** the chip says "chỉ tính phiên có báo chi phí". T21 `cost_today_marks_providers_without_cost`.
- **Midnight with the app open:** today's cost starts again from 0 at local midnight. T21 `day_rolls_at_local_midnight`.

## Risk flags

| Flag | Where |
|---|---|
| Data loss | T09 (first message at most once, never lost silently); T18 (cancel deletes a folder: only the one it created); T20 (merge into the lead's worktree); T23 (index changes by hunk) |
| Migration / DB | T11, T21 |
| Security review | T19 (pasting into a terminal agent: bracketed paste, no control bytes); T20 (git argv from worker names: refs validated); T03 (toast text from agent input: XML-escaped, truncated) |
| Process leaks | T18 (the clone process sits in a `JobGuard` and dies on cancel and app exit); T08 (the drawer's shell PTY ends with the session) |
| Privacy | T03 (request text in a toast: a setting hides it) |

## Review Focus

1. **At most once and nothing lost.** T09 `first_message_marked_at_first_byte`, `first_message_never_resent_after_restart`;
   T19 `send_waits_for_idle_and_pastes_once`.
2. **No data loss in git.** T18 `cancel_never_deletes_existing_folder`; T20 `merge_conflict_aborts_and_leaves_tree_clean`;
   T23 `stale_hunk_refused`, `stage_hunk_touches_index_only`.
3. **No hijack, no noise.** T04 `focus_after_toast_never_switches_session`; T03 `toast_tag_is_session_id`,
   `quiet_hours_suppress_popup_sound_and_flash`.
4. **Hints never lie.** T01 `no_hardcoded_shortcut_text`.
5. **Nothing by itself.** T15 `edit_and_resend_fills_composer_only`; T22 `comment_goes_to_draft_not_sent`.

## Lanes and waves (ordered by value ÷ effort)

| Task | Lane | Goal | Size | Depends | ∥ | Flags |
|---|---|---|---|---|---|---|
| T00 | L | Docs: SPEC §24 + amended lines, ARCHITECTURE §19, plan, ROADMAP, TRACEABILITY | – | – | yes | – |
| T01 | U | Shortcut hints from the live binding | S | T00 | no (App.tsx) | – |
| T02 | U | ↑ / ↓ prompt history in the composer | S | T00; M16 draft task | no (Composer) | – |
| T03 | R | Toasts: one per session, project + request text, flash + overlay count, sound, quiet hours | S | T00 | yes | SEC · privacy |
| T04 | U | Notification settings rows; "Mở phiên" pill instead of the focus jump | S | T03 | no (App.tsx) | – |
| T05 | U | Ctrl K: fuzzy scoring + highlight | S | T00 | yes\* | – |
| T06 | U | Status bar: clickable counts, errors counted apart | S | T00 | yes | – |
| T07 | R+U | Create: progress steps worktree → setup → agent | S | T00 | no (ipc) | – |
| T08 | U | Terminal drawer on a chat session (`<id>:shell`) | M | T01 | yes\* | leaks |
| T09 | R | First message: stored with the session, sent once when the agent is ready | M | T07 | no (ipc, model) | data |
| T10 | U | First message field + pending card | S | T09 | no | – |
| T11 | R+U | Card: last activity + last message (migration) | S | T00; M16 sidebar task | no (model, DB) | DB |
| T12 | R+U | Team: worker branch/worktree/commits in `team_status` and on the tile; "Bảng nhóm" | S | T00 | no (ipc) | – |
| T13 | U | Settings search in both languages | S | T00 | yes | – |
| T14 | R+U | Settings: modified dot + reset per row, `settings_defaults` | M | T13 | no (ipc) | – |
| T15 | U | Transcript: Ctrl F, copy message, edit and resend | M | T01; M16 paging task | no (Transcript) | – |
| T16 | U | Ctrl K: commands for the open session, recent actions, Theme System, project jump | M | T05, T08 | yes\* | – |
| T17 | U | App-level slash commands for Codex | S | T02 | no (Composer) | – |
| T18 | R+U | Clone: progress + Huỷ (removes the partial folder) | M | T00 | no (ipc) | data · leaks |
| T19 | R | `team_send` to Terminal workers by paste | M | T12 | yes | SEC · data |
| T20 | R+U | `team_diff` tool + merge button on the worker tile | M | T12 | no (ipc) | data · SEC |
| T21 | R+U | Today's cost chip (migration `cost_days`) | M | T06 | no (ipc, DB) | DB |
| T22 | U | Changes: "Xem tất cả" stacked review + line comment to the agent | M | T15 | yes\* | – |
| T23 | R+U | Hunk staging | M | T22 | no (ipc) | data |
| T24 | L | Close: screenshots, traceability, rewind spike note, ROADMAP | – | all | – | – |

\*Only files of one feature folder (`features/palette`, `features/terminal` + `features/chat/ChatView.tsx`,
`features/changes`): parallel with other milestones unless M15-T11 (palette action) or M17 is open on the same file;
serial within the M18 UI lane.

**Parallel-safe now** (∥ yes): T03, T05, T06, T08, T13, T16, T19, T22.

**Waves:**
- **W0:** T00.
- **W1 (small, high value):** U lane T01 → T02 → T04 → T05 → T06; R lane T03 ∥ T07 (R part) ∥ T12 (R part).
- **W2:** T08; T09 → T10; T11; T13 → T14.
- **W3:** T15, T16, T17; T18; T19 → T20.
- **W4:** T21; T22 → T23.
- **W5:** T24.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>` (or `cargo test -p agent-console
<test>` for `src-tauri` tests), U tasks `npm --prefix ui test -- <files>`. Every task runs `npm run check`.

## Later (not in M18)

- **Rewind to a turn** (Claude Code `/rewind`): PROTOCOLS records nothing for either CLI (PROTOCOLS.md:13 has only
  `--resume`; :194 lists Codex `thread/fork` as not tried). Needs a spike that records Claude's and Codex's own way to
  cut a conversation at a turn, and what happens to files the agent changed after it.
- **Toast click that opens its session from the Action Center or after a restart:** **needs approval:
  `tauri-plugin-deep-link`** (protocol activation). T04's in-app pill is the fallback.
- Attachments in the first message (S-UX-1 sends text only).
- Syntax colours in transcript code blocks (needs a highlighter dependency).

## Rejected

- **Sending the first message on the command line** (`claude -p "<text>"`): it bypasses the queue, the at-most-once rule
  and the ledger context.
- **Auto-switching to the toast's session on any focus** (today's 60 s rule): it hijacks Alt-Tab. Replaced by a pill the
  user presses (T04).
- **A third-party fuzzy matcher** (fzf ports, Fuse.js): a 60-line scorer covers it (T05).
- **Merging workers automatically or pushing:** §0 forbids automatic merging and any push; the merge is one click, local,
  into the lead's worktree.
- **"Sửa và gửi lại" that rewrites history:** without rewind (Later) it puts the text back in the composer as a new
  message.
- **Cost per day from tokens × price tables:** prices change and differ by account; the chip sums what the agents report
  and says it is an estimate.

## Open / unsure

- Tauri 2's `WebviewWindow::set_overlay_icon` and `request_user_attention` on this version: believed present (Windows
  only); T03 Step 0 proves it.
- The overlay count is drawn in code (16×16 RGBA, digits from a 3×5 bitmap font, "9+" above 9), so no image decoder is
  needed: believed fine at 100–200 % scale; T24 screenshots check it.
- `git clone --progress` writes "Receiving objects: 45% (…)" to stderr with `\r` even when not a TTY: believed (it is
  forced by `--progress`); T18 parses a recorded sample.
- Whether the existing session-content search (`features/usage/useSessionSearchSource.ts`) can return a sequence number to
  jump to: T15 uses it if so, else "Tìm cả phần cũ" is left out and the find covers loaded items only.

---

### Task M18-T00 (L): Docs. SPEC §24, ARCHITECTURE §19, plan, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (§24; amended S-CH-10, S-TM-2, S-NT-1, S-PA-2, S-ST-2, S-SB-6, S-TEAM-3, S-TEAM-12;
§0 line), `docs/design/DESIGN.md` ("No prompt box" amended), `docs/architecture/ARCHITECTURE.md` (§19),
`docs/plans/M18-work-ux.md` (this file), `docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] One "Accepted gap: planned in M18-Tnn" line per S-UX id: S-UX-1→T10, S-UX-2→T07, S-UX-3→T18, S-UX-4→T17,
  S-UX-5→T08, S-UX-6→T04, S-UX-7→T16, S-UX-8→T01, S-UX-9→T21, S-UX-10→T20, S-UX-11→T23, S-UX-12→T15, S-UX-13→T14,
  S-UX-14→T11.
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0.

---

## Wave 1: small, high value

### Task M18-T01 (U): Shortcut hints from the live binding

> NOTE (M20-T21, 02/12/2026): M20 restyled every spot this task changes: the command box of the title bar (T05), the empty state, the create footer and the palette (T13). A hint is a `.kbd` cap (T03 tokens `--kbd-bg`, `--kbd-border`), never a new chip, and a combo is written `Ctrl+K` (S-VI-8: the guard in `i18n.test.ts` fails on `Ctrl K`). So `no_hardcoded_shortcut_text` looks for the `Ctrl+X` spelling that M20-T01 and T13 left in the strings (`p4.empty.shortcut`, the create button's `Ctrl+Enter`), not for the old spaced one.

**Files:** `ui/src/ui/shortcutLabel.ts` (new: `useShortcutLabel`), `ui/src/ui/shortcutLabel.test.tsx` (new),
`ui/src/app/TitleBar.tsx`, `ui/src/app/App.tsx` (empty state hint), `ui/src/features/create/CreateWorktreeDialog.tsx`
(footer), `ui/src/features/palette/Palette.tsx`, `ui/src/features/settings/panes/appearance/index.tsx`,
`ui/src/i18n/{vi,en}.ts` and `ui/src/i18n/settings/c.{vi,en}.ts` (hint keys take `{key}`),
`ui/src/spec.test.tsx` (the grep test).

**Depends:** T00. **∥:** no (`App.tsx`). **Flags:** –

**Interfaces:**
```ts
export function useShortcutLabel(actionId: ShortcutActionId): string | null;   // displayCombo(effectiveBindings()[id]); null when unbound
```
- Every hint in the list of "Current state" item 8 reads the live binding; a hint whose action is unbound is not shown
  (the sentence drops its key part: two i18n variants, with and without `{key}`).

- [ ] **Failing tests** (`// S-UX-8`): `hint_follows_rebinding` (Ctrl K → Ctrl Shift K updates the title bar pill, the
  empty state and the palette footer), `unbound_action_shows_no_hint`, `no_hardcoded_shortcut_text` (scans `ui/src`
  `.tsx` and i18n files for `Ctrl[ +][A-Z]`, allowlist: the shortcuts registry and tests).
- [ ] **Verify:** `npm --prefix ui test -- src/ui/shortcutLabel.test.tsx src/spec.test.tsx`; `npm run check`.

**Review:** every hint found by the grep test; Vietnamese sentences without the key read naturally. **Benchmark:** VS
Code shows live keybindings in tooltips; ours does it everywhere and a test keeps it so.

### Task M18-T02 (U): ↑ / ↓ prompt history

> NOTE (M20-T21, 02/12/2026): `Composer.tsx` is T08's. Its first line is `PromptLine`, whose right side takes the live activity, "ngữ cảnh n%" or one state message at a time, and the key-hint line shows only while the input has text. If the recall position ("2/14") is also shown on screen, it goes in that right side like the other state messages, not in a new strip, and the resting composer stays within 128px at 1440×900 (S-VI-9).

**Files:** `ui/src/features/chat/history.ts` (new), `ui/src/features/chat/history.test.ts` (new),
`ui/src/features/chat/Composer.tsx`, `ui/src/features/chat/Composer.history.test.tsx` (new),
`ui/src/i18n/settings/ux02.{vi,en}.ts` (new).

**Depends:** T00; the M16 draft task (`Composer.tsx`, `unsent.ts`). **∥:** no (Composer). **Flags:** –

**Interfaces:**
```ts
export function userHistory(items: TranscriptItem[], queued: QueuedMessage[]): string[];  // newest first, de-duplicated neighbours
export function step(state: HistoryState, dir: "up" | "down", draft: string): HistoryState;  // pure
```
- ↑ in an **empty** composer (or with the caret on the first line after a recall) shows the previous message this
  session sent, then older; ↓ goes newer and back to the empty box; Esc returns to the draft the user had; editing a
  recalled text makes it a normal draft. A menu (slash, @) that is open keeps ↑ ↓. IME keys are the IME's (S-GL-10).
- A screen reader hears "Tin nhắn trước 2/14".

- [ ] **Failing tests** (`// S-UX-4`): `history.test.ts` (order, de-dup, queued included); `Composer.history.test.tsx`:
  `up_in_empty_box_recalls_last_sent`, `up_with_draft_moves_caret`, `down_returns_to_empty`, `esc_restores_draft`,
  `menu_keeps_arrows`, `ime_arrow_ignored`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/chat/history.test.ts src/features/chat/Composer.history.test.tsx`;
  `npm run check`.

**Review:** never loses a draft. **Benchmark:** Claude Code and Warp recall history with ↑; ours never replaces typed
text and announces the position.

### Task M18-T03 (R): Toasts that replace, say what is asked, flash, sound and keep quiet

> NOTE (M20-T21, 02/12/2026): No UI file. The overlay count (1 to 9, "9+") has the definition that M20-T05 fixed for every surface: `needsCount(sessions, requests)` in `features/needs/needs.ts`, errors included (S-TEAM-4), the same number as the title-bar pill and the status ledger's "◆ n cần bạn" block (S-UX-9). The Rust side counts the same way. The OS toast itself is outside the app's look.

**Files:** `src-tauri/src/notify.rs`, `crates/ac-core/src/notify_rules.rs`,
`crates/ac-core/src/settings_blocks/notifications.rs`, `crates/ac-core/tests/notify_rules.rs` (new),
`ui/src/ipc/seed.ts` (block defaults only).

**Depends:** T00. **∥:** yes (no IPC change; the settings block is additive with serde defaults). **Flags:** security
(XML from agent text), privacy.

**Step 0:** prove `request_user_attention` and `set_overlay_icon` exist on this Tauri version; otherwise `> BLOCKED:`.

**Interfaces:**
```rust
// settings block "notifications" (serde defaults; S-SE-9)
pub sound: bool,                 // false: silent as today
pub quiet_hours: Option<QuietHours>,   // None by default
pub show_request_text: bool,     // true: the toast names the command or question
pub taskbar: bool,               // true: flash + overlay count
#[derive(TS)] pub struct QuietHours { pub from: String, pub to: String }   // "22:00", "07:00", local time
pub fn toast_text(lang: Language, kind: NotifyKind, project: &str, title: &str, request: Option<&str>) -> (String, String); // pure; request ≤ 120 chars, one line
pub fn in_quiet_hours(q: &QuietHours, now_local: NaiveTime) -> bool;   // pure; spans midnight
```
- Each toast has `Tag` = the session id and `Group` = `"session"`: a newer toast of a session replaces the older one,
  in the popup and in the Action Center. A session that stops needing you removes its toast (`History.Remove`).
- Title "<project> · <title>"; body by kind: "Muốn chạy: npm test", "Hỏi: Chọn cách đặt tên…", "Đã xong lượt",
  "Gặp lỗi: <first line>". All text is XML-escaped by the DOM API (never string-built XML).
- Taskbar: when a session starts needing you and the window is not focused, `request_user_attention(Informational)`;
  the overlay icon shows the needs-you count (1–9, "9+"), cleared at 0.
- Quiet hours: popup suppressed (`SuppressPopup`), no sound, no flash; the toast still goes to the Action Center and the
  overlay count stays.

- [ ] **Failing tests** (`// S-UX-6`): `toast_tag_is_session_id`, `newer_toast_replaces_older` (the notifier's
  decision), `resolved_session_removes_toast`, `toast_text_names_project_and_request`, `request_text_hidden_by_setting`,
  `toast_text_escapes_xml_and_truncates`, `quiet_hours_across_midnight`, `quiet_hours_suppress_popup_sound_and_flash`,
  `sound_setting_sets_audio_element`, `overlay_count_digits_and_nine_plus` (the 16×16 RGBA drawing, pure).
- [ ] **Verify:** `cargo test -p ac-core --all-features -- notify_rules`; `cargo test -p agent-console notify`;
  `npm run check`.

**Review:** security: agent text never builds XML by hand; privacy setting works. **Benchmark:** Claude desktop and the
Codex app toast per event and pile up; ours keeps one per session and says what is asked.

### Task M18-T04 (U): Notification settings and the "Mở phiên" pill

> NOTE (M20-T21, 02/12/2026): The pill sits in T05's title bar beside the "◆ n cần bạn" pill: grey text, no fill (S-VI-1: the one solid block is the needs-you one), "Enter" as a `.kbd` cap, and no colour of its own for "↩". The notifications pane is T14's: rows save on change, and the quiet-hours times on blur or Enter like every text setting (S-VI-12, S-SE-1); no heading repeats the pane title.

**Files:** `ui/src/features/settings/panes/notifications/index.tsx`,
`ui/src/features/settings/panes/notifications/notifications.test.tsx`, `src-tauri/src/notify.rs` (focus no longer
opens a session; emits `toast-focus` with the session id instead of `open-session`), `src-tauri/src/main.rs:55-56`,
`ui/src/app/TitleBar.tsx` (pill), `ui/src/app/ToastReturnPill.tsx` (new), `ui/src/app/ToastReturnPill.test.tsx` (new),
`ui/src/ipc/{api,tauri,fake}.ts` (`onToastFocus`), `ui/src/i18n/settings/ux04.{vi,en}.ts` (new).

**Depends:** T03. **∥:** no (main.rs, ipc). **Flags:** –

- Settings › Thông báo: Âm thanh, Giờ yên lặng (from–to, off by default), Hiện nội dung yêu cầu, Nháy thanh tác vụ và
  đếm số; each with a description, found by search in both languages (T13).
- When the window gains focus within 60 s of a toast, the title bar shows a pill "↩ Mở <title> (Enter)" for 10 s; Enter
  or a click opens that session; any other action dismisses it. The session never changes by itself.

- [ ] **Failing tests** (`// S-UX-6`): settings rows save the block; `focus_after_toast_never_switches_session`;
  `pill_opens_session_on_enter`, `pill_dismissed_by_other_action`, `pill_announced_politely`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/settings/panes/notifications src/app/ToastReturnPill.test.tsx`;
  `cargo test -p agent-console notify`; `npm run check`.

**Review:** no hijack; the pill is keyboard-first. **Benchmark:** Claude desktop opens the app on click only; ours adds
a one-key return without stealing a normal Alt-Tab. Real click activation: Later (needs approval:
`tauri-plugin-deep-link`).

### Task M18-T05 (U): Ctrl K fuzzy scoring + highlight

> NOTE (M20-T21, 02/12/2026): `Palette.tsx` and `palette.css` are T13's: rows 32px, the selected option has "›" and a fill, group headings are `.section-label`, session rows show `StateGlyph`, shortcut keys are `.kbd`. A matched character is a `<mark>` in `--foreground` at weight 600: no tinted background and no accent colour (S-VI-1 keeps cyan for the selection, links and focus). A hit must not change a row's height or the place of its "›".

**Files:** `ui/src/features/palette/fuzzy.ts` (new), `ui/src/features/palette/fuzzy.test.ts` (new),
`ui/src/features/palette/search.ts`, `ui/src/features/palette/Palette.tsx`, `ui/src/features/palette/palette.css`.

**Depends:** T00. **∥:** yes\*. **Flags:** –

**Interfaces:**
```ts
export function fuzzy(query: string, text: string): { score: number; ranges: [number, number][] } | null;
// folded (accents, đ→d, case); bonuses: consecutive, word start, prefix; penalty: gaps; ranges map to the original text
```
- Every group (sessions, projects, actions, settings, quick commands) ranks by `fuzzy` (settings keep their exact /
  prefix boost on top); matched characters are bold (`<mark>` with a token colour, not colour only).

- [ ] **Failing tests** (`// S-UX-7`): `fuzzy.test.ts`: `scores_word_starts_over_middles`, `folds_vietnamese_accents`
  (`"tao wt"` finds "Tạo worktree"), `ranges_map_to_original_text`, `no_match_returns_null`, `ranking_table`;
  `Palette.test.tsx`: highlights, order.
- [ ] **Verify:** `npm --prefix ui test -- src/features/palette`; `npm run check`.

**Review:** ranking feels right on the seed data (UX review lists 10 queries and their top 3). **Benchmark:** VS Code,
Linear and Raycast rank fuzzily with highlight; ours does the same in-house and folds Vietnamese.

### Task M18-T06 (U): Status bar: clickable counts, errors apart

> MOVED to M20-T05 (S-UX-9 is built with the status ledger), 26/11/2026.

**Files:** `ui/src/features/statusbar/StatusBar.tsx`, `ui/src/features/statusbar/chips.ts`,
`ui/src/features/statusbar/StatusBar.counts.test.tsx` (new), `ui/src/i18n/settings/ux06.{vi,en}.ts` (new).

**Depends:** T00. **∥:** yes. **Flags:** –

- "3 đang chạy · 2 cần bạn · 1 lỗi": each part is a button. Đang chạy → Split view filtered Running; Cần bạn → the
  "Cần bạn" queue of the title bar (S-TEAM-4) opened on its first item; Lỗi → Split view filtered Need you with the
  error sessions first. A part with 0 is not shown. Errors are no longer folded into "cần bạn" here (the sidebar badge
  of S-SB-1 is unchanged).

- [ ] **Failing tests** (`// S-UX-9`): counts split, each opens its target, zero parts hidden, names and focus ring.
- [ ] **Verify:** `npm --prefix ui test -- src/features/statusbar`; `npm run check`.

**Review:** C1 (no layout shift when counts change). **Benchmark:** VS Code status items are clickable; ours leads to
the place where each count is answered.

### Task M18-T07 (R+U): Create progress steps

> NOTE (M20-T21, 02/12/2026): `CreateWorktreeDialog.tsx` is T13's: a "Dạng phiên" segmented control and, at the bottom, a `PromptLine` preview of where the session will live. Each of the three steps is a `StateGlyph` with its words: the spinner while it runs, ✓ when done, the idle ring for a skipped step, ✕ for a failed one, with the setup tail in mono on `--code-surface`. No spinner or colour of its own (S-VI-2). The steps replace "Đang tạo…" in place and leave the `PromptLine` preview where it is (no layout jump).

**Files:** `crates/ac-core/src/sessions/mod.rs` (`create` reports steps), `src-tauri/src/commands/sessions.rs`
(`session_create` takes a `Channel<CreateStep>`), `crates/ac-core/tests/sessions.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.create-steps.test.ts` (new), `ui/src/features/create/CreateSteps.tsx` (new),
`ui/src/features/create/CreateWorktreeDialog.tsx`, `ui/src/features/create/CreateWorktreeDialog.steps.test.tsx` (new),
generated `ui/src/bindings/`, `ui/src/i18n/settings/ux07.{vi,en}.ts` (new).

**Depends:** T00. **∥:** no (ipc). **Flags:** –

**Interfaces:**
```rust
#[derive(TS)] pub enum CreateStepKind { Worktree, Setup, Agent }
#[derive(TS)] pub enum CreateStepState { Running, Done, Skipped, Failed { tail: String } }   // tail: last 20 lines of setup output
#[derive(TS)] pub struct CreateStep { pub kind: CreateStepKind, pub state: CreateStepState }
session_create(input: CreateSessionInput, progress: Channel<CreateStep>) -> Result<Session, String>;
```
- The dialog replaces "Đang tạo…" by three lines: "Tạo worktree", "Chạy setup" (Skipped when the project has none),
  "Khởi động agent" (Done when the process is spawned; readiness shows in the chat as today). A failed worktree keeps
  the dialog open with the inline error (S-CW-7); a failed setup marks the step, shows the tail, and offers **Mở phiên**
  (the session exists).

- [ ] **Failing tests** (`// S-UX-2`): Rust `create_reports_steps_in_order`, `setup_failure_marks_step_and_keeps_session`,
  `no_setup_is_skipped`; `fake_create_steps`; dialog: steps render and announce, failure states, focus stays in the
  dialog.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test sessions`;
  `npm --prefix ui test -- src/ipc/fake.create-steps.test.ts src/features/create`; `npm run check`.

**Review:** UX of each step state; no layout jump (C1). **Benchmark:** Conductor streams setup output; ours names the
step that failed and keeps the session usable.

---

## Wave 2

### Task M18-T08 (U): Terminal drawer on a chat session

> NOTE (M20-T21, 02/12/2026): The drawer hosts `TerminalView`, which T10 gave one bar above and one `PromptLine` below (S-VI-9), on `--terminal-bg` with no border or radius: add no second bar, banner or frame. "Process exited (code N) · Restart" is T10's exit message in the right side of that line (`StateGlyph` fail or idle, its words and a button, one message at a time). The composer above the drawer already shows the same host · folder · branch: decide here whether the drawer's line repeats it, and say which in the REVIEW. The header button "Terminal" is a plain action of T09's 48px header, and its hint is a `.kbd` cap.

**Files:** `ui/src/features/chat/ChatView.tsx`, `ui/src/features/terminal/TerminalDrawer.tsx` (new),
`ui/src/features/terminal/TerminalDrawer.test.tsx` (new), `ui/src/features/terminal/TerminalView.tsx` (a `shell` prop
that opens `<id>:shell`), `ui/src/features/settings/shortcuts.ts` (`terminal.drawer`, default Ctrl+`),
`ui/src/i18n/settings/ux08.{vi,en}.ts` (new).

**Depends:** T01. **∥:** yes\*. **Flags:** process leaks.

- A drawer under the transcript and composer (height resizable 120 px – 70 %, kept per window), opened by Ctrl+` , the
  palette and a header button "Terminal" with the live hint. It hosts `TerminalView` on the session's shell PTY
  (`pty_open` for a chat session, which the core already routes to `<id>:shell`, `sessions/terminal.rs:1198`). Hiding
  keeps the PTY; switching session hides it; deleting the session ends it (the core already does). Exit shows
  "Process exited (code N) · Restart" (S-TM-3).
- Focus: opening moves the focus into the terminal; Ctrl+` again or Esc-free Ctrl+Tab leaves it (S-GL-6).

- [ ] **Failing tests** (`// S-UX-5`): `drawer_opens_shell_pty_of_chat_session`, `hidden_drawer_keeps_pty`,
  `switch_session_hides_drawer`, `height_kept`, `shortcut_from_registry_and_rebindable`, `terminal_session_has_no_drawer`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/terminal src/features/chat`; `npm run check`.

**Review:** no PTY leak (a closed session's shell ends); a11y of the splitter. **Benchmark:** Conductor, Cursor and VS
Code put a terminal next to the agent; ours is the session's own shell in its worktree, one key away.

### Task M18-T09 (R): First message: stored, sent once when the agent is ready

**Files:** `crates/ac-core/src/model.rs` (`CreateSessionInput.first_message`), `crates/ac-core/src/sessions/mod.rs`,
`crates/ac-core/src/sessions/queue.rs` (first-message row and its delivery marker),
`crates/ac-core/src/sessions/runtime_chat/mod.rs` (drain after `initialized`, `:1546`),
`crates/ac-core/tests/first_message.rs` (new), `ui/src/ipc/{fake,seed}.ts`, `ui/src/ipc/fake.first-message.test.ts`
(new), generated `ui/src/bindings/`.

**Depends:** T07. **∥:** no (ipc, model). **Flags:** data loss.

**Interfaces:**
```rust
pub struct CreateSessionInput { …, #[serde(default)] pub first_message: Option<String> }   // ≤ 64 KiB, trimmed; Chat sessions only
// stored in the same transaction as the session row as a queued message with `first = 1`
// QueuedMessage gains `delivery: QueueDelivery { Pending, HandedOff, Uncertain }` (exported)
```
- The message is a queued message (S-CH-6) stored with the session. The runtime writes it once the agent is ready
  (Claude has answered `initialize`; Codex has answered `thread/start`), with the ledger context of S-LG-5 prepended
  once, and it renames the session (S-CW-9). Delivery follows ARCHITECTURE §15.2: `HandedOff` at the first byte;
  a process that ends after a byte and before the turn started leaves it `Uncertain` (a Notice "Không chắc tin nhắn
  đầu tiên đã được gửi" with Sao chép); never resent. Before any byte it stays `Pending` and the card offers Gửi lại.
- A Terminal or Blank session refuses `first_message` (the field is hidden there).

- [ ] **Failing tests** (`// S-UX-1`): `first_message_sent_after_ready_not_before`, `first_message_marked_at_first_byte`,
  `first_message_never_resent_after_restart`, `first_message_pending_when_agent_fails_to_start`,
  `first_message_gets_ledger_context_and_renames`, `terminal_session_refuses_first_message`,
  `first_message_size_capped`; `fake_first_message_queued_then_sent`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test first_message`;
  `npm --prefix ui test -- src/ipc/fake.first-message.test.ts`; `npm run check`.

**Review:** data loss (the message exists before the session is shown; never twice). Reuses the queue, not a new
table.

### Task M18-T10 (U): First message field + pending card

> NOTE (M20-T21, 02/12/2026): The field sits in T13's New session dialog under the agent rows, above the `PromptLine` preview. The queued first message is `PendingSend` (T07: the same "›" prompt block, dimmed); its Pending and Uncertain states and their buttons (Sao chép, Gửi lại, Sửa) take the `PromptLine` right side that T08 gave the pending-send states (M21-T06b), one state at a time with at most two buttons (S-VI-5), not a new card.

**Files:** `ui/src/features/create/CreateWorktreeDialog.tsx`, `ui/src/features/create/CreateWorktreeDialog.first.test.tsx`
(new), `ui/src/features/chat/QueueCards.tsx` (pending / uncertain labels),
`ui/src/i18n/settings/ux10.{vi,en}.ts` (new).

**Depends:** T09. **∥:** no. **Flags:** –

- Under Agent, a field **Tin nhắn đầu tiên** (optional, 3 lines growing to 8, placeholder "Việc cần làm, ví dụ: sửa lỗi
  đăng nhập ở trang quản trị"), hidden for Terminal and Blank. Enter in it is a new line; Ctrl+Enter creates (S-CW-8).
- In the new session the message shows as a queued card "Sẽ gửi khi agent sẵn sàng" until sent; Uncertain and Pending
  states have their labels and actions (Sao chép; Gửi lại, Sửa).

- [ ] **Failing tests** (`// S-UX-1`): field sends `first_message`, hidden for Terminal/Blank, Ctrl+Enter creates, IME
  Enter ignored, pending and uncertain cards with their actions.
- [ ] **Verify:** `npm --prefix ui test -- src/features/create src/features/chat`; `npm run check`.

**Review:** Vietnamese wording; the 512 px dialog does not grow past the window at 960×600. **Benchmark:** Conductor,
Cursor and the Codex app take the task at create; ours shows it waiting and never loses or doubles it.

### Task M18-T11 (R+U): Card: last activity and last message

> NOTE (M20-T21, 02/12/2026): `SessionCard.tsx` and `Sidebar.tsx` are T06's: a row is 28px with a `StateGlyph`, the title and a mono time, the selected session has `--sidebar-accent` and a "›" in `--selection-mark`, and group headings are `.section-label`. The relative time is mono in `--meta-foreground` (S-VI-3). The third line (last text) exists only in the detailed card, muted and on one line, so the 28px row stays one line (S-VI-9). "Cần bạn: <tool>" is plain text beside the ◆ glyph, with no tint (S-VI-1).

**Files:** `crates/ac-core/src/db/migrations/00NN_session_last.sql` (new; next free number), `crates/ac-core/src/db/mod.rs`,
`crates/ac-core/src/model.rs` (`Session.last_activity_at`, `Session.last_text`), `crates/ac-core/src/sessions/runtime_chat/mod.rs`,
`crates/ac-core/src/sessions/terminal.rs` (activity only), `crates/ac-core/tests/session_last.rs` (new),
`ui/src/ipc/{fake,seed}.ts`, `ui/src/features/sidebar/SessionCard.tsx`, `ui/src/features/sidebar/SessionCard.last.test.tsx`
(new), `ui/src/features/sidebar/Sidebar.tsx` (option "Hiện tin nhắn cuối"), generated `ui/src/bindings/`,
`ui/src/i18n/settings/ux11.{vi,en}.ts` (new).

**Depends:** T00; the M16 sidebar task (`SessionCard.tsx`, `Sidebar.tsx`). **∥:** no (model, DB). **Flags:** migration.

**Interfaces:**
```sql
ALTER TABLE sessions ADD COLUMN last_activity_at TEXT;
ALTER TABLE sessions ADD COLUMN last_text TEXT;        -- ≤ 140 chars, plain text, last whole user or agent message
```
- Written on a whole user message, a final agent message, a permission or question (text "Cần bạn: <tool>"), an error
  and a terminal's activity (time only); never on a streamed delta, so `session-changed` fires once per message.
- Detailed card: relative time at the end of line 1 ("3 phút", "hôm qua"; one shared minute timer), and a third line
  with the last text (muted, one line, ellipsis), shown when the sidebar option "Hiện tin nhắn cuối" is on (default on).

- [ ] **Failing tests** (`// S-UX-14`): `migration_keeps_sessions`, `last_text_set_on_final_message_not_delta`,
  `last_text_plain_and_capped`, `terminal_updates_activity_only`; card: time and snippet, option off hides it, one timer
  for all cards, screen reader text "Hoạt động 3 phút trước".
- [ ] **Verify:** `cargo test -p ac-core --all-features --test session_last`;
  `npm --prefix ui test -- src/features/sidebar`; `npm run check`.

**Review:** sidebar redraw count with 20 working sessions (no per-delta update). **Benchmark:** Linear and Conductor show
last activity and a preview; ours updates on whole messages only.

### Task M18-T12 (R+U): Team: workers' branch, worktree and commits; "Bảng nhóm"

**Files:** `crates/ac-core/src/team/mod.rs` (`team_status` adds fields), `crates/ac-core/src/team/mcp.rs` (schema text),
`crates/ac-core/tests/team_service.rs`, `ui/src/features/team/TeamTile.tsx`, `ui/src/features/team/MeetingView.tsx`
(label), `ui/src/features/team/MeetingView.workers.test.tsx`, `ui/src/i18n/{vi,en}.ts` (`team.meeting` → `team.board`),
`ui/src/ipc/{fake,seed}.ts`, generated `ui/src/bindings/`.

**Depends:** T00. **∥:** no (ipc via `TeamMember` bindings). **Flags:** –

**Interfaces:**
```rust
// team_status worker entry gains:
branch: String, worktree: String, base: String, commits_ahead: u32, last_commit: Option<String>,   // "a1b2c3d Sửa form đăng nhập"
changed_files: u32   // git status count in the worker's worktree
```
- The lead reads them through `team_status`; the worker tile shows branch (mono, ellipsis), "3 commit · 5 file đổi" and
  the last commit subject. The view is renamed **Bảng nhóm** / **Team board** in every string, `aria-label` and the SPEC
  (S-TEAM-3), so "Phòng họp AI" (M12) stays unique.

- [ ] **Failing tests** (`// S-UX-10`): Rust `team_status_reports_branch_worktree_commits` (temp repo with a worker
  commit); UI tile shows them; `team_board_label_in_both_languages`, no "Cuộc họp" left for the team view.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test team_service`; `npm --prefix ui test -- src/features/team`;
  `npm run check`.

**Review:** Vietnamese naming consistency. **Benchmark:** Conductor shows each workspace's branch and diff; ours gives it
to the lead too.

### Task M18-T13 (U): Settings search in both languages

> NOTE (M20-T21, 02/12/2026): The index (`buildSettingsIndex`) is built from T14's registry: five groups (S-VI-12), one entry per row, including the rows that T15 to T18 added or moved. `tIn` reads both languages of those entries from the same fragments (`settings/*` is loaded by a glob), not from a copy of the old list, and the glossary guard still applies to both.

**Files:** `ui/src/features/settings/filter.ts`, `ui/src/features/settings/filter.test.ts`,
`ui/src/features/settings/SettingsPage.tsx`, `ui/src/i18n/index.ts` (a `tIn(lang, key)` helper).

**Depends:** T00. **∥:** yes. **Flags:** –

- The index holds each entry's title and description in Vietnamese and English (`tIn`), folded; a hit in either
  language matches; results show in the interface language; the score prefers the interface language on ties.

- [ ] **Failing tests** (`// S-UX-13`): `english_query_finds_in_vietnamese_ui` ("notification" → Thông báo),
  `vietnamese_query_finds_in_english_ui`, `interface_language_wins_ties`, the 50-result cap kept.
- [ ] **Verify:** `npm --prefix ui test -- src/features/settings/filter.test.ts`; `npm run check`.

**Review:** no index rebuild per keystroke. **Benchmark:** VS Code searches English only; ours both.

### Task M18-T14 (R+U): Settings: modified dot and reset per row

> NOTE (M20-T21, 02/12/2026): `SettingsRow.tsx` and the panes are T14 to T18's (no heading repeats its pane title; every field saves on change, or on blur or Enter for text, S-VI-12). The "Đã đổi" mark is a small neutral mark with words for a screen reader, never `--primary`, `--selection-mark` or a state colour (S-VI-1); "Về mặc định" is a ghost icon button with a tooltip; the pane's "N cài đặt đã đổi" line is mono meta text (S-VI-3). A reset writes through the same path as the field: for the Git recipes that is T18's queue in `panes/source-control/contrib.tsx` (the block is replaced whole), so a reset during a held save loses neither write. T18's cleanup switch stores `enabled: Option<bool>`, where `None` is the default and reads as "any rule on" (`features/cleanup/enabled.ts`): "modified" compares the effective value, and a reset writes the default as `settings_defaults` returns it.

**Files:** `crates/ac-core/src/settings.rs`, `src-tauri/src/commands/app.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.settings-defaults.test.ts` (new),
`ui/src/features/settings/primitives/SettingsRow.tsx`, `ui/src/features/settings/primitives/useDefault.ts` (new),
`ui/src/features/settings/primitives/primitives.test.tsx`, the five panes with ad hoc resets (shortcuts, chat,
agents, appearance, terminal) switch to the row reset, `ui/src/i18n/settings/ux14.{vi,en}.ts` (new).

**Depends:** T13. **∥:** no (ipc). **Flags:** –

**Interfaces:**
```rust
settings_defaults() -> SettingsDefaults;   // { settings: Settings::default(), blocks: every block's Default }, from the core
```
```ts
export function useDefault<T>(path: SettingPath): { modified: boolean; reset(): Promise<void> };
```
- A row whose value differs from the default shows a small dot before its label ("Đã đổi" for screen readers) and a
  **Về mặc định** button (icon with tooltip) that saves the default. A pane header says "N cài đặt đã đổi" with
  **Về mặc định cả trang** (two presses).

- [ ] **Failing tests** (`// S-UX-13`): Rust `defaults_match_settings_default`; `fake_defaults_equal_seed_defaults`;
  `modified_dot_and_reset_per_row`, `page_reset_needs_two_presses`, `ad_hoc_resets_replaced`.
- [ ] **Verify:** `cargo test -p ac-core --all-features -- settings_defaults`;
  `npm --prefix ui test -- src/features/settings src/ipc/fake.settings-defaults.test.ts`; `npm run check`.

**Review:** defaults come from the core only. **Benchmark:** VS Code's modified bar and reset; ours adds a page reset.

---

## Wave 3

### Task M18-T15 (U): Transcript: Ctrl F, copy, edit and resend

> NOTE (M20-T21, 02/12/2026): `Transcript.tsx` and `MessageBubble.tsx` are T07's: the user's prompt is a full-width `--card` block with the "›" caret (S-VI-4 reserves that mark for the prompt, so the hover actions add none), agent text is full width without a bubble, and a collapsed tool group is one 32px mono row. Hover actions (Sao chép, Sửa và gửi lại) are ghost buttons in `--muted-foreground` that do not change the block's height. The find bar is T25's field (32px, inset) with its count in mono ("3/12"), and a match is marked in grey, not in a hue (S-VI-1). Ctrl+F in a Terminal is T10's "Tìm Ctrl+F" on the `PromptLine`, another surface that this task leaves alone.

**Files:** `ui/src/features/chat/TranscriptFind.tsx` (new), `ui/src/features/chat/TranscriptFind.test.tsx` (new),
`ui/src/features/chat/Transcript.tsx`, `ui/src/features/chat/MessageBubble.tsx` (hover actions),
`ui/src/features/chat/MessageActions.test.tsx` (new), `ui/src/features/settings/shortcuts.ts` (`chat.find`, Ctrl+F),
`ui/src/i18n/settings/ux15.{vi,en}.ts` (new).

**Depends:** T01; the M16 transcript paging task. **∥:** no (Transcript). **Flags:** –

- **Ctrl+F** in a chat opens a find bar: matches in the loaded transcript (user and agent text, tool names and
  commands, notices), "3/12", Enter / Shift+Enter, highlight with the CSS Custom Highlight API (falls back to the
  item's outline), Esc closes and returns the focus. When older pages exist: "Tìm cả phần cũ" uses the existing
  session-content search (see Open).
- Each user and agent message: **Sao chép** (the Markdown source); user messages also **Sửa và gửi lại**: the text goes
  into the composer (after a draft, never over it) and the user sends it as a new message. Rewind: Later.

- [ ] **Failing tests** (`// S-UX-12`): `find_counts_and_moves`, `find_includes_tool_commands`, `esc_returns_focus`,
  `copy_message_copies_markdown`, `edit_and_resend_fills_composer_only`, `edit_keeps_existing_draft`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`.

**Review:** no transcript re-render per keystroke (debounced, memoised). **Benchmark:** VS Code find; Claude desktop
copy and edit. Ours finds across tool commands too.

### Task M18-T16 (U): Ctrl K: session commands, recent actions, Theme System, project jump

> NOTE (M20-T21, 02/12/2026): `Palette.tsx` is T13's: rows 32px, the selected option has "›" and a fill, group headings are `.section-label` ("Phiên này", "Gần đây" and the Theme group too), session rows show `StateGlyph`, and shortcut keys are `.kbd` (the live binding, M18-T01). The checked Theme option is a ✓ in text colour, not a coloured mark. In `Sidebar.tsx` the project jump keeps T06's "›" on the selected row; from the database screen the app sidebar is a rail (T19), so un-collapsing it for the jump pins it open, as Ctrl+B does.

**Files:** `ui/src/features/palette/Palette.tsx`, `ui/src/features/palette/search.ts`,
`ui/src/features/palette/sessionCommands.ts` (new), `ui/src/features/palette/recent.ts` (new),
`ui/src/features/palette/Palette.session.test.tsx` (new), `ui/src/features/sidebar/Sidebar.tsx` (scroll a project into
view, focus its row), `ui/src/i18n/settings/ux16.{vi,en}.ts` (new).

**Depends:** T05, T08. **∥:** yes\* (merge after M15-T11 if open: it adds a palette action). **Flags:** –

- With a session open, a group **Phiên này**: Ngủ / Đánh thức, Mở terminal (T08), Mở trong VS Code, Mở thư mục, Sao
  chép nhánh, Sao chép đường dẫn, Đến việc cần bạn tiếp theo. Each runs the same code as its menu item.
- **Gần đây**: the last 5 actions run from the palette (ids in `localStorage` `ac.palette.recent`), first when the query
  is empty.
- Theme: three actions Sáng, Tối, Theo hệ thống (the current one checked).
- A project: expands it, scrolls the sidebar to it and focuses its row (un-collapsing the sidebar).

- [ ] **Failing tests** (`// S-UX-7`): `session_group_only_with_open_session`, `sleep_wake_follows_state`,
  `recent_actions_first_and_capped`, `theme_has_system`, `project_jump_scrolls_and_focuses`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/palette src/features/sidebar`; `npm run check`.

**Review:** every command reachable with no dead entry. **Benchmark:** VS Code and Linear show context commands and
recents; ours ties them to the open session.

### Task M18-T17 (U): App-level slash commands for Codex

**Files:** `ui/src/features/chat/appCommands.ts` (new), `ui/src/features/chat/appCommands.test.ts` (new),
`ui/src/features/chat/Composer.tsx`, `ui/src/features/chat/slash.ts`, `ui/src/i18n/settings/ux17.{vi,en}.ts` (new).

**Depends:** T02. **∥:** no (Composer). **Flags:** –

- For a Codex chat session the slash list offers the app's own commands, marked "lệnh của app": `/compact` (the S-CX-2
  compact), `/model` and `/effort` (open those chips' menus, S-MD-1), `/mode` (the permission menu, S-PM-1). They run in
  the app and are never sent as text. Claude sessions keep their own list (S-CH-10) and get none of these (they have
  their own).

- [ ] **Failing tests** (`// S-UX-4`): `codex_lists_app_commands`, `app_command_not_sent_as_text`,
  `compact_refused_while_busy_with_reason`, `claude_list_unchanged`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`.

**Review:** a disabled command says why. **Benchmark:** the Codex CLI has these in its TUI; ours brings them to the app.

### Task M18-T18 (R+U): Clone with progress and Huỷ

**Files:** `crates/ac-core/src/projects.rs` (`clone` streams progress, cancellable), `crates/ac-core/src/git/clone_progress.rs`
(new, pure), `crates/ac-core/tests/project_clone_create.rs`, `fixtures/git/clone-progress.txt` (new, recorded from a
local clone), `src-tauri/src/commands/projects.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`,
`ui/src/ipc/fake.clone.test.ts` (new), `ui/src/features/projects/AddProjectDialog.tsx`,
`ui/src/features/projects/AddProjectDialog.clone.test.tsx` (new), generated `ui/src/bindings/`,
`ui/src/i18n/settings/ux18.{vi,en}.ts` (new).

**Depends:** T00. **∥:** no (ipc). **Flags:** data loss, process leaks.

**Interfaces:**
```rust
#[derive(TS)] pub struct CloneProgress { pub phase: ClonePhase, pub percent: Option<u8>, pub stalled: bool }
#[derive(TS)] pub enum ClonePhase { Connecting, Counting, Receiving, Resolving, Checkout, Done }
pub fn parse_progress(line: &str) -> Option<(ClonePhase, Option<u8>)>;   // pure, from `git clone --progress` stderr
project_clone(clone_id: String, url: String, dest_dir: String, progress: Channel<CloneProgress>) -> Result<Project, String>;
project_clone_cancel(clone_id: String) -> ();   // kills the git process tree; removes the target only if this clone created it
```
- `git clone --progress` runs in a `JobGuard` with `CREATE_NO_WINDOW` and `GIT_TERMINAL_PROMPT=0`; stderr is read line
  by line (`\r` and `\n`). No output for 120 s sets `stalled` ("Không thấy tiến triển…") without killing.
- Cancel and failure remove the target folder only when it did not exist before the clone started (recorded at
  start); an existing empty folder is left as it was.
- The dialog shows the phase and a bar, **Huỷ**, and after a failure the translated error with the detail.

- [ ] **Failing tests** (`// S-UX-3`): `parse_progress_table` (the fixture), `clone_reports_progress_from_local_bare_repo`,
  `cancel_kills_and_removes_created_folder`, `cancel_never_deletes_existing_folder`, `stall_shows_note_without_killing`
  (a fake runner), `fake_clone_progress_and_cancel`; dialog: bar, Huỷ, error.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test project_clone_create`;
  `npm --prefix ui test -- src/ipc/fake.clone.test.ts src/features/projects`; `npm run check`.

**Review:** data loss: the delete path; no process left after cancel. **Benchmark:** VS Code and GitHub Desktop show
clone progress and cancel; ours says when nothing is moving.

### Task M18-T19 (R): `team_send` to Terminal workers by paste

**Files:** `crates/ac-core/src/team/mod.rs` (`send` and `retry` for terminal workers, `:3889-3892`, `:2061-2064`),
`crates/ac-core/src/team/terminal_send.rs` (new), `crates/ac-core/tests/team_terminal_send.rs` (new).

**Depends:** T12. **∥:** yes (no IPC). **Flags:** security (bytes into a terminal), data loss.

**Interfaces:**
```rust
pub fn paste_bytes(text: &str) -> Vec<u8>;   // bracketed paste ESC[200~ … ESC[201~ + "\r"; strips C0 controls except \n and \t
```
- A message to a Terminal worker waits until the worker is idle (Claude: the hook "Stop"/waiting state; Codex: OSC 7501
  idle, S-TEAM-12), then is pasted once, with the at-most-once marker of the team queue (`queue.rs:113-147`). The
  20-message cap of S-TEAM-5 applies. "not supported yet" is gone.

- [ ] **Failing tests** (`// S-UX-10`, `// S-TEAM-12`): `paste_bytes_strips_controls_and_brackets`,
  `send_waits_for_idle_and_pastes_once`, `send_to_stopped_terminal_worker_refused_with_reason`,
  `retry_terminal_worker_pastes_task`, `restart_with_handed_off_paste_is_uncertain`.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test team_terminal_send`; `npm run check`.

**Review:** security: no escape sequence from agent text reaches the PTY except the bracket pair.

### Task M18-T20 (R+U): `team_diff` and the merge button

**Files:** `crates/ac-core/src/team/mcp.rs` (tool `team_diff`), `crates/ac-core/src/team/mod.rs`,
`crates/ac-core/src/team/merge.rs` (new), `crates/ac-core/tests/team_merge.rs` (new), `src-tauri/src/commands/team.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.team-merge.test.ts` (new),
`ui/src/features/team/TeamTile.tsx`, `ui/src/features/team/MergeWorkerDialog.tsx` (new),
`ui/src/features/team/MergeWorkerDialog.test.tsx` (new), generated `ui/src/bindings/`,
`ui/src/i18n/settings/ux20.{vi,en}.ts` (new).

**Depends:** T12. **∥:** no (ipc). **Flags:** data loss, security review.

**Interfaces:**
```rust
// MCP tool for the lead: team_diff { worker } → { stat: String, patch: String, truncated: bool }   // git diff base...branch, patch ≤ 20 000 chars
#[derive(TS)] pub enum MergeOutcome { Merged { commit: String }, Conflict { files: Vec<String> }, Refused { reason: MergeRefusal } }
#[derive(TS)] pub enum MergeRefusal { LeadDirty, LeadWorking, WorkerWorking, NothingToMerge, BranchMissing }
team_merge_worker(lead_id: String, worker_id: String, expected_head: String) -> Result<MergeOutcome, String>;
```
- The worker tile has **Xem diff** (opens the worker's changes as in S-DT-3) and **Gộp vào phiên chính…**: a dialog with
  the branch, "3 commit · 5 file", the diffstat, and **Gộp** (two presses). The core refuses when the lead's worktree is
  dirty, the lead or the worker is working, or the worker's branch head changed since the dialog (`expected_head`). It
  runs `git merge --no-ff --no-edit <branch>` in the lead's worktree; on conflict `git merge --abort` and returns the
  files. Never pushes, never deletes the branch. Refs are validated (`git check-ref-format`) and passed as arguments.

- [ ] **Failing tests** (`// S-UX-10`): `team_diff_returns_stat_and_capped_patch`, `merge_refused_when_lead_dirty_or_working`,
  `merge_refused_when_head_changed`, `merge_conflict_aborts_and_leaves_tree_clean`, `merge_never_pushes_or_deletes_branch`,
  `fake_team_merge`; dialog: two presses, refusal reasons translated, conflict file list.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test team_merge`;
  `npm --prefix ui test -- src/ipc/fake.team-merge.test.ts src/features/team`; `npm run check`.

**Review:** data loss: the abort path leaves `git status` clean; security: refs. **Benchmark:** Conductor merges a
workspace with one click; ours checks the lead's tree and the head first, and the lead can read the diff itself.

---

## Wave 4

### Task M18-T21 (R+U): Today's cost

> NOTE (M20-T21, 02/12/2026): The chip is one more segment of T05's status ledger, which left room for it (S-VI-6 puts keep-awake, then CPU and RAM, then the S-UX-9 counts, then the solid needs-you block on the right: amend that line in the SPEC with the chip's place in this task). It is mono text separated by the `--border` rules, hidden at 0 like every empty segment, with no tint or fill (S-VI-1). The day here is local, while T18 made the Stats pane count UTC days (`features/usage/period.ts`) and the chip's click opens that pane: say in the tooltip which day "hôm nay" is, or the chip and the pane's newest day can disagree.

**Files:** `crates/ac-core/src/db/migrations/00NN_cost_days.sql` (new; next free number), `crates/ac-core/src/db/mod.rs`,
`crates/ac-core/src/cost_days.rs` (new), `crates/ac-core/src/sessions/mod.rs` (record on cost change),
`crates/ac-core/tests/cost_days.rs` (new), `src-tauri/src/commands/usage.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.cost.test.ts` (new), `ui/src/features/statusbar/CostChip.tsx`
(new), `ui/src/features/statusbar/CostChip.test.tsx` (new), generated `ui/src/bindings/`,
`ui/src/i18n/settings/ux21.{vi,en}.ts` (new).

**Depends:** T06. **∥:** no (ipc, DB). **Flags:** migration.

**Interfaces:**
```sql
CREATE TABLE cost_days (day TEXT NOT NULL, session_id TEXT NOT NULL, first_usd REAL NOT NULL, last_usd REAL NOT NULL,
  PRIMARY KEY (day, session_id));           -- day = local date yyyy-MM-dd; today = Σ (last − first) + carry from before
```
```rust
#[derive(TS)] pub struct CostToday { pub usd: f64, pub sessions: u32, pub without_cost: Vec<AgentKind> }
cost_today() -> CostToday;
```
- When a session's `cost_usd` changes, the day's row keeps the first and last value (the first value of a day is the
  last value of the day before, so a turn across midnight is split). Deleting a session keeps its rows (`ON DELETE`
  not cascaded: history).
- Chip "Hôm nay ≈ 0,84 US$" (S-GL-1 money format), tooltip "ước tính, theo chi phí agent báo; Codex chưa báo chi phí",
  click opens Settings › Thống kê. Hidden when nothing was spent today. Read on start and on `session-changed` with a
  cost change (throttled 5 s).

- [ ] **Failing tests** (`// S-UX-9`): `cost_today_sums_deltas`, `day_rolls_at_local_midnight`,
  `cost_today_marks_providers_without_cost`, `deleted_session_cost_kept`, `fake_cost_today`; chip format vi/en, hidden at
  0, tooltip, click target.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test cost_days`;
  `npm --prefix ui test -- src/ipc/fake.cost.test.ts src/features/statusbar`; `npm run check`.

**Review:** migration; the "estimate" wording. **Benchmark:** Cursor and Claude desktop show cost per conversation; ours
adds the day across sessions.

### Task M18-T22 (U): Changes: "Xem tất cả" and line comments to the agent

> NOTE (M20-T21, 02/12/2026): The Changes tab is inside T09's Details pane (it opens on Thay đổi; its sections have `.section-label` headings), and "Xem tất cả" sits there. The stacked review keeps T07's file-card look for each header (the A/M/D letter, the mono path, `+n` green and `−n` red) and draws diff rows on `--diff-add-bg` / `--diff-del-bg` only, with no syntax colours (S-VI-1). "Đã xem" is a T03 checkbox, "4/9 file đã xem" is mono, and "Gửi cho agent" is the one primary button of the bar (cyan means the primary action). A comment goes into the composer draft, which is T08's: it grows only as the user types and keeps the resting 128px budget (S-VI-9).

**Files:** `ui/src/features/changes/ReviewAll.tsx` (new), `ui/src/features/changes/ReviewAll.test.tsx` (new),
`ui/src/features/changes/ChangesView.tsx` (button), `ui/src/features/changes/DiffView.tsx` (line gutter action),
`ui/src/features/changes/reviewComments.ts` (new, pure), `ui/src/i18n/settings/ux22.{vi,en}.ts` (new).

**Depends:** T15. **∥:** yes\*. **Flags:** –

- **Xem tất cả** opens every changed file's diff stacked in the main area (S-DT-3 bar "← Về chat"), with sticky file
  headers that fold, a checkbox "Đã xem" per file (kept for the session while the app runs), and the count "4/9 file
  đã xem". Files load in view (lazy), 3 000 lines per file as today.
- A line's gutter button (or `c` on a focused line) opens a comment box; comments gather in a bar "3 nhận xét ·
  **Gửi cho agent**", which puts into the composer draft one message: per comment `path:line`, the hunk lines around it
  (≤ 20) and the text. The user sends it.

- [ ] **Failing tests** (`// S-UX-11`): `stacks_all_changed_files`, `viewed_count`, `comment_by_keyboard`,
  `comment_goes_to_draft_not_sent`, `comment_message_has_path_line_and_context`, `large_diff_lazy`.
- [ ] **Verify:** `npm --prefix ui test -- src/features/changes`; `npm run check`.

**Review:** keyboard path through files and lines; performance with 50 files. **Benchmark:** GitHub PR review and
Cursor's review; ours sends the comments to the session's own agent.

### Task M18-T23 (R+U): Hunk staging

**Files:** `crates/ac-core/src/git/hunk.rs` (new, pure patch builder), `crates/ac-core/src/git/diff.rs`,
`crates/ac-core/tests/git_hunk.rs` (new), `src-tauri/src/commands/git.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.hunk.test.ts` (new), `ui/src/features/changes/DiffView.tsx`,
`ui/src/features/changes/DiffPage.tsx`, `ui/src/features/changes/HunkStage.test.tsx` (new), generated `ui/src/bindings/`,
`ui/src/i18n/settings/ux23.{vi,en}.ts` (new).

**Depends:** T22. **∥:** no (ipc). **Flags:** data loss.

**Interfaces:**
```rust
#[derive(TS)] pub struct HunkRef { pub path: String, pub header: String, pub hash: String }   // hash of the hunk's lines as shown
git_stage_hunk(session_id: String, hunk: HunkRef, unstage: bool) -> Result<(), String>;
// re-reads the diff, finds the hunk by header + hash (else refused: "Diff đã đổi"), builds a one-hunk patch,
// `git apply --cached [--reverse] --recount -` from stdin; the working tree is never touched
```
- Each hunk in the diff (unstaged and staged views) has **Stage hunk** / **Unstage hunk**; the list and the diff reload.
  New, deleted, binary and renamed files keep file-level staging only (the button is not shown, with a tooltip on the
  file row).

- [ ] **Failing tests** (`// S-UX-11`): `stage_one_of_two_hunks`, `unstage_hunk_reverses`, `stale_hunk_refused`,
  `stage_hunk_touches_index_only` (the working file's bytes unchanged), `crlf_file_hunk_applies`, `fake_stage_hunk`;
  UI: buttons per hunk, hidden for new/binary files with reason, reload after.
- [ ] **Verify:** `cargo test -p ac-core --all-features --test git_hunk`;
  `npm --prefix ui test -- src/ipc/fake.hunk.test.ts src/features/changes`; `npm run check`.

**Review:** data loss: index only, stale refusal; Windows line endings. **Benchmark:** VS Code and GitHub Desktop stage
hunks; ours refuses a hunk that changed under the user instead of applying the wrong lines.

---

### Task M18-T24 (L): Close the milestone

- [ ] Screenshots light/dark at 1440×900 and 960×600 (`docs/design/audit/after-m18-*.png`), including the overlay count
  at 100 % and 150 %.
- [ ] Every S-UX gap line removed; `node scripts/traceability.mjs --check` green.
- [ ] ARCHITECTURE §19 matches what was built; ROADMAP ticked; the rewind spike is listed in "Sau v1" or a new plan.
- [ ] CEO re-runs `npm run check`.

---

## Questions (open; recommended default in bold, this plan is written to it)

1. **Q1. First message for Terminal sessions too?** **Chat only** (a terminal agent's readiness is reliable only for
   team workers); Terminal later if wanted.
2. **Q2. Toast click until `tauri-plugin-deep-link` is approved?** **The in-app pill after focus**, never an automatic
   switch.
3. **Q3. Request text in toasts?** **On by default**, with a setting to hide it (toasts can show on the lock screen).
4. **Q4. Quiet hours behaviour?** **Toasts go to the Action Center silently; no popup, sound or flash**; the overlay
   count stays.
5. **Q5. New name for the team view?** **"Bảng nhóm" / "Team board".**
6. **Q6. Merge strategy for a worker?** **`git merge --no-ff` into the lead's worktree**, never squash or rebase, never
   push, branch kept.
7. **Q7. Card snippet default?** **On**, in the Detailed layout only.
8. **Q8. Today's cost scope?** **Sessions' reported cost only** (Claude); Codex shown as "chưa báo chi phí".
