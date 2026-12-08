# M23 — Ngay sau bản đầu (Right after the first release) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** the changes the user wants right after Termplex 0.3.0, kept out of the release.
- Asked by the user on 30/11/2026 (option A): Claude subagents as a compact group in M20-T22, before the release;
  Codex subagents right after it.
- Approved on 30/11/2026 with terminal redesign draft 2: the user's own tmux sessions in Termplex (M23-T02).
- **Position:** starts when M22 is closed.
- **03/12/2026:** M20-T24 (exact state for Claude terminal sessions on WSL, SSH and Docker) joins M23 and goes first.
  Its plan stays in `M20-new-look.md`; step 0 needs the user's OK to run on their WSL distro.

**Spec:** S-VI-15 (M20-T22) gains Codex. M23-T02 amends the ids listed in its block, in its own docs commit.

---

### Task M23-T00 (U): Polish from the 0.3.0 release-candidate review

> NOTE: Owner review of the 0.3.0 release candidate, 07/12/2026; found by the CEO's review.

**Files:**
- Add command: `ui/src/features/settings/panes/quick-commands/{CommandForm.tsx,QuickCommands.test.tsx}`
  and `ui/src/features/bar/CommandsMenu.test.tsx`.
- Effort: `ui/src/features/chat/{toolbar.css,AgentControls.test.tsx}`.
- Compact: `ui/src/features/bar/{sessionActions.tsx,CommandsMenu.test.tsx}`,
  `ui/src/i18n/{vi.ts,en.ts}`, and `docs/product/{SPEC.md,TRACEABILITY.md}`.
- Sidebar: `ui/src/features/sidebar/{SessionCard.tsx,SessionCard.test.tsx,cards.css}`.
- Docs: `docs/design/DESIGN_SYSTEM.md`, `docs/plans/M22-first-release.md`, this plan and ROADMAP.

**Interfaces:** The title-bar commands menu and Settings share `CommandForm` (M22-T01m).
The commands menu uses `useSessionActions` (M22-T01n) and the existing `Api.sessionCompact` (S-CX-2).

- [x] Test and defer each required-field message in the Add form until blur or a save attempt in both entry points.
- [x] Test and reserve a stable label width beside the effort track as its value changes.
- [x] Test and add Nén ngữ cảnh / Compact context to the session actions for idle running Claude and Codex chats.
  Use the existing compact API and update S-CX-2 and its traceability.
- [x] Test the selected Project A › Báo cáo doanh thu row. Keep the title on its own line and show the branch
  underneath it when selected.
- [x] Document the 36 px title-bar variable and remove lane and worker tags from the M22 task headings.

**Verify:** The four affected Vitest files, UI typecheck, traceability, and before/after fake-data screenshots
at 1536×816 CSS px with DPR 1.25. Check both themes and the narrow layout at 960×816.

**Review round 1:** Keep the effort label's ellipsis horizontal. Verify the effort track width and the selected
sidebar title and branch in Edge with the fake data and screenshots. Vitest's jsdom does not lay out the flex rows.
Verify Codex Compact with a refused stdin write and a replay of `codex-compact.jsonl`. Check that the error reaches the
commands menu and that the successful transcript notice translates in both languages.

---

### Task M23-T01 (R+U): Codex subagents in the same group

**Files:**
- `crates/ac-core/src/agents/codex.rs`: maps the subagent items.
- `fixtures/protocol/codex-subagent.jsonl` (new recording) and `crates/ac-core/src/agents/fixtures.rs` if the
  fixture needs registering.
- Docs:
  - `docs/architecture/PROTOCOLS.md`: the Codex section;
  - `docs/product/SPEC.md`: S-VI-15 names Codex.
- Their tests. `ui/src/features/chat/` only if a Codex field needs a label.

**Depends:** M20-T22, and M22 closed.

**Interfaces:**
- Today `PROTOCOLS.md` says Codex collab and subagent tools need experimental features that the app leaves disabled,
  so a Codex session never starts a subagent.
- **Step 1, preflight, written as a NOTE here before any code:**
  - Record a session that starts two subagents with the installed Codex CLI (`AC_LIVE=1`, model `gpt-6-luna`).
  - Write which items and fields arrive (`collabAgentToolCall` and `subAgentActivity`, per
    `docs/research/feature-gaps-claude-codex.md`) and which setting turns them on.
  - If they need an experimental flag, stop and ask the CEO. Turning one on is the user's decision; the proposal is
    an opt-in setting, off by default.

> **NOTE (preflight, Codex CLI 0.171.0):** With `AC_LIVE=1`, a `gpt-6-luna` turn explicitly requested two
> subagents. Both ran and answered using the same model. The app-server handshake sent `experimentalApi: false`
> and reported `multiAgentMode: "explicitRequestOnly"`. No feature opt-in was supplied. The CLI lists
> `features.multi_agent` as deprecated and enabled by default, and `features.multi_agent_v2` as stable. The
> same activity arrived when `multi_agent_v2` was explicitly disabled for the probe. Explicit delegation works
> without an experimental flag.
>
> The parent receives paired `item/started` and `item/completed` notifications for `subAgentActivity`. The item
> has `id`, `kind` (observed `started` and `completed`), `agentThreadId`, `agentPath`, `model`, and
> `reasoningEffort`. The last two were populated on start. Child `agentMessage`, `thread/tokenUsage/updated`,
> and `turn/completed` notifications use the child's own `threadId` and `turnId`. The parent's collaboration
> item was `collabAgentToolCall` with `tool: "wait"`, `id`, `status`, `senderThreadId`, `receiverThreadIds`,
> `prompt`, `model`, `reasoningEffort`, and `agentsStates`. The model catalog selects v2 for `gpt-6-luna`.
> A second protocol capture used a temporary catalog entry with `multi_agent_version: "v1"` for the same model.
> It emitted `collabAgentToolCall` with `tool: "spawnAgent"`. On completion the item carried the child ID in
> `receiverThreadIds` and the assignment in `prompt`. The later `wait` result reported each child's status
> and message in `agentsStates`. This catalog override was used only for the recording.

- **Step 2:** map them to the events Claude uses, so M20-T22's group and rows show them without UI changes:
  - `TaskStarted` with the description and agent type;
  - `TaskStep`;
  - `TaskProgress`, with usage when Codex reports it;
  - `TaskFinished`.

- [x] **Failing tests** (`// S-VI-15`, on the recorded fixture):
  - `codex_collab_call_starts_a_task`;
  - `codex_subagent_activity_maps_steps`;
  - `codex_subagent_end_maps_status`.
- [x] **Verify:**
  - `cargo test -p ac-core --all-features codex_`
  - `npm run check` on the draft PR in CI
  - the live test with `AC_LIVE=1`, once.

**Benchmark:** the Codex app lists its subagents under the call. Termplex shows them in the same group as Claude's.

---

### Task M23-T02 (R+U): Your own tmux sessions in Termplex

> Approved by the user on 30/11/2026 with terminal redesign draft 2 ("ừ cũng được"). The shots `mock-3.png` (Ctrl K)
> and `mock-4.png` (tabs) are in `Desktop/agent-console-files/screenshots/30-11/terminal-redesign/draft2/`. The
> interaction notes are in the CEO's dossier, `work/ceo-phong-cach/terminal-redesign/02-interaction.md` §3, §5 and §6.
> A planner pass confirms the file list when the task is taken.

**Files (expected):**
- Core:
  - `crates/ac-core/src/sessions/terminal.rs`: list, attach, control client;
  - `crates/ac-core/src/sessions/mod.rs`: a session that is attached, not owned;
  - `crates/ac-core/src/model.rs` and the bindings.
- UI:
  - the host panel section;
  - the Ctrl K command;
  - `TerminalView.tsx`: tabs and status text in the line.
- Strings: `ui/src/i18n/settings/look-m23t02.{vi,en}.ts`.

**Depends:** M20-T10, M20-T24, and M22 closed.

**Interfaces (decisions already made):**
- **List.**
  - The host panel (section "Phiên tmux của bạn") and Ctrl K ("Mở phiên tmux của bạn…") list the sessions of the
    user's default tmux server on each host.
  - Each row shows the name, "{n} cửa sổ · đang mở ở nơi khác", and Mở.
  - The app's own `ac-…` sessions never appear.
- **Attach, never own.**
  - Mở checks that the session exists, then attaches.
  - Termplex never kills, renames, sleeps, restores or sets an option on the user's server, and the watchdog ignores
    it. "Xoá khỏi danh sách" only detaches.
  - The session joins the project whose repo holds the active pane's folder, otherwise the project open now. Its
    title is the tmux session name.
- **Their status bar.**
  - The line shows their windows as tabs ("1 claude · 2 bash · 3 logs").
  - ◆ marks a window that rang its bell: "Cửa sổ {n}: {name} · vừa kêu chuông".
  - The line also shows their bar's text in grey, at most 40 % of the line.
  - Their own bar is hidden inside Termplex, by one of two ways that step 0 picks: a grouped viewer session with
    `status off`, or sizing the terminal to include their status rows and clipping those rows.
  - The session menu's toggle "Hiện thanh tmux của bạn" shows their own bar instead.
- **A read-only control client** (`tmux -C attach -r -f ignore-size,no-output`) brings the window list, bells and
  activity. It counts as an attach, because it creates and sets nothing.
- **State.** Never guess Working from output bytes in these sessions. The state comes only from signals (T24's hooks,
  when Claude runs inside with them); otherwise it is Idle, with no "needs you".
- **SPEC, in this task's docs commit:**
  - S-VM-11 and S-UB-10 gain "or the user's own tmux session, attached, not owned".
  - S-UB-13 adds: never kill, rename or set options; the control client counts as an attach.
  - S-UB-12 and S-RS-25 apply to the app's own tmux only.
  - S-UB-2/3/4 and S-TM-3: such a session is never marked lost or restored, and its restart is Kết nối lại.
  - S-VM-10 and S-DT-2: there is no worktree, so Chi tiết opens on its Chi tiết tab.
  - S-VI-5, S-VI-9 and S-VI-10: the line shows tabs and the status text.

- [ ] **Step 0, a spike on the user's distro, with the user's OK:**
  - choose between the grouped session and clipping;
  - record the control client's events for windows and bells;
  - record the tmux version and the bytes in `fixtures/protocol/remote/tmux-user-session.txt`.
- [ ] **Failing tests** (written after step 0; tags `// S-VM-11`, `// S-UB-13` and `// S-VI-5`):
  - `lists_user_sessions_never_ac`;
  - `attach_never_writes_to_user_server`: the command lines hold no kill, rename or set-option;
  - `control_client_is_read_only`;
  - `windows_become_tabs_and_bell_marks_one`;
  - `status_text_grey_and_capped`;
  - `toggle_shows_their_bar`;
  - `no_guessed_working_for_user_sessions`.
- [ ] **Verify:**
  - `cargo test -p ac-core --all-features sessions::terminal::`
  - `npm run check`
  - With the user, on WSL:
    - attach and switch tabs;
    - detaching leaves the session running;
    - their `~/.tmux.conf` is untouched.

**Benchmark:**
- iTerm2's tmux integration (windows as native tabs, control mode), and attaching in Zellij and WezTerm.
- Here the user's sessions open in one click from Ctrl K, nothing on their server changes, and the frame keeps one
  line.

---

### Task M23-T03 (U+R): Tab details (moved from M20-T28)

Phần sau bản 0.3.0 theo CEO DECISION 02/12/2026 12:52; phần UI của thanh là M20-T28a.
Thiết kế, Interfaces, tệp và test giữ tại Task M20-T28 trong [M20-new-look.md](M20-new-look.md).
Phạm vi: pinned trong Rust, menu tab, ghim, kéo đổi thứ tự, đóng nhiều tab với bulk Sleep dùng chung, ô tìm + và bốn dòng phím còn lại.

- [x] Hoàn tất phần M20-T28b trên thanh tiêu đề 36 px.
