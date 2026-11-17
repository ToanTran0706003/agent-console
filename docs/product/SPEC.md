# Agent Console — Product spec (v1)

Status: approved direction 2026-11-16. Visual reference: `docs/design/mockup.html` (open it in a browser; it runs on fake data). Design tokens and rules: `docs/design/DESIGN.md`. What Orca does for each control: `docs/design/ORCA_PARITY.md` and `docs/reference/orca-ui-spec*.md`.

Every requirement has an id (`S-<AREA>-<n>`). Plans and tests cite these ids.

## 0. What it is

A Windows desktop app for one developer who runs many AI coding agents (Claude Code, Codex) at the same time. Each **session** is one agent working in its own **git worktree**. The app's job: start sessions in seconds, show at a glance which ones need you, let you answer them without hunting, and keep each session's work isolated and reviewable.

Users: a solo developer now; public release later, so nothing may be hard-coded to one company or project.

Out of scope for v1 (do not build, do not leave stubs): running sessions on WSL/VM/Docker/SSH hosts (hosts are detected and listed only), GitHub/Linear/GitLab task sources, mobile companion, multi-role "agent team" orchestration (a Claude Code session may use its own subagents; they show as tool runs), cloud sync, auto-update, telemetry, any automatic commit or push.

## 1. Global

- **S-GL-1** Interface languages: Vietnamese (default) and English. Switch in the title bar (VI | EN) and in Settings. Remembered. Users are addressed as "bạn". Developer terms (commit, push, merge, worktree, test, build) stay English in both languages; "branch" follows the interface language ("nhánh" in Vietnamese, "branch" in English; user decision 17/11/2026).
- **S-GL-2** Theme: Light, Dark, System (default System, follows the OS live).
- **S-GL-3** Product name lives in one constant (`APP_NAME = "Agent Console"`, placeholder until the user picks a name).
- **S-GL-4** Keyboard: Ctrl K palette, Ctrl N create worktree, Ctrl B toggle sidebar, Esc stops the running agent in the open chat (when no dialog/menu is open and the composer is empty), Ctrl Enter steers. No shortcut fires while a dialog, menu or palette is open, except Esc closing it.
- **S-GL-5** No browser dialogs (`alert`, `confirm`, `prompt`). Destructive actions confirm inside the menu or dialog (two-step button).
- **S-GL-6** Every icon-only button has an accessible name; every interactive element is reachable with Tab and shows a visible focus ring.
- **S-GL-7** Status colours (Orca vocabulary), always paired with a text label or tooltip: Working = amber spinner; needs you (permission or unseen finished turn) = orange; Error = red; Done = green; Sleeping / Exited / Starting = grey ring.

## 2. Window shell

- **S-SH-1** Custom title bar (42 px): app logo + name left; centred search pill showing "Ctrl K" that opens the palette; VI | EN pill; theme button; minimize / maximize / close buttons that work. The bar is a drag region.
- **S-SH-2** Layout: sidebar (272 px, collapses to 60 px icon rail) | main area | optional details pane (340 px). Status bar (24 px) at the bottom.
- **S-SH-3** Window size and position persist between runs.

## 3. Sidebar

- **S-SB-1** Top: **Split view** item with a count badge of sessions that need you.
- **S-SB-2** **Hosts** section: one row per enabled host (icon, name, open-session count, running dot). Click filters the session list to that host and labels the Workspaces header "on <host>"; click again clears. "Add host" opens Settings › Hosts. In v1 only the local machine is enabled; detected WSL distros appear in Settings as "Detected — not supported yet".
- **S-SB-3** **Workspaces** header with three buttons: options (sliders icon), add project (folder icon), new workspace (+, same as Ctrl N).
- **S-SB-4** Options menu: Group by (Project · Status · None), Sort by (Agent activity: needs-you first · Recent · Name), Card layout (Detailed 2 lines · Compact 1 line), Show finished. Choices persist.
- **S-SB-5** Group by Project: one expandable row per project (colour monogram, name, needs-you count, hover ⋯ menu, + button). Group by Status: headers Todo / In progress / In review / Done with counts. None: flat list with a project chip on each card.
- **S-SB-6** Session card (Detailed): status icon; line 1 = title (semibold + "Unread:" for screen readers when unread; accent when open; pin icon when pinned); line 2 = branch (monospace, ellipsis) + chips: ticket id, note icon (tooltip = note), "N children". Child sessions indent under their parent with a connector line. Pinned sessions sort first.
- **S-SB-7** Right-click (or Menu key / Shift F10) on a card opens: Mark read/unread · Edit details… (title + note inline form) · Pin/Unpin · Move to status (4 radio items) · Open in VS Code · Copy path · Copy branch name · New child worktree… (opens the create dialog with Parent prefilled) · Sleep / Wake · Delete… (red, two-step, shows the worktree path; checkbox "also delete branch" in the confirm step).
- **S-SB-8** Project ⋯ menu: Project settings · Icon colour (6 swatches) · Show/Hide finished sessions · Hide from sidebar ("Show N hidden projects" link appears) · Remove project (two-step; app only, disk untouched).
- **S-SB-9** Bottom pinned: Settings (with a dot when a health check fails) and Collapse. The middle scrolls.
- **S-SB-10** Menus: arrow keys move, Enter activates, Esc closes, click outside closes, focus returns to the trigger.

## 4. Create worktree dialog (1:1 with Orca, see DESIGN.md "New session dialog")

- **S-CW-1** Opens from Ctrl N, the sidebar +, a project's +, "New child worktree…", and the palette. 512 px modal.
- **S-CW-2** Fields: Project (select; small "+ Add project"; last option "+ Add a new project…" opens the add-project flow and returns with it selected) | Run on (hosts; only enabled hosts selectable). For a group project: Repo select.
- **S-CW-3** "Create from [Optional]": Branch-from chip (select of `repo_branches`, default = develop if present else the default branch); tabs Smart · Branch · Name; one input with suggestions (branches for Branch tab). Smart: text matching an existing branch → check out that branch; text matching the project's ticket pattern → name from ticket; else → session name.
- **S-CW-4** "Agent [Optional]": Claude Code · Codex · Blank Terminal; "Set as default" checkbox (persisted); gear opens Settings › Agents; Messages | Terminal segmented control (persisted; hidden for Blank Terminal).
- **S-CW-5** Advanced (collapsed): Branch name (placeholder `feature/my-branch`), Parent worktree (select of sessions in the same project), Note.
- **S-CW-6** Nothing is required. Empty name → random marine-creature name (lowercase) used as title and branch slug. Branch = `<prefix>/<slug>` where prefix comes from project config (default: git `user.name` slugified).
- **S-CW-7** Create: `git worktree add -b <branch> <path> <base>` at `<repo parent>/.worktrees/<repo name>/<slug>` (collision → append `-2`, `-3`). Then the session opens immediately in Starting state and the agent spawns. Errors (dirty base, branch exists, git missing) show inline in the dialog, the dialog stays open.
- **S-CW-8** Keys: Enter in the name → focus Agent; Enter on Agent → Create; Ctrl Enter anywhere → Create; Esc closes.
- **S-CW-9** First message rename: while `auto_named`, the first user message renames the session to its first ≤4 words and renames the branch (`git branch -m`) from the creature slug to the new slug; a Notice line records "Renamed branch a → b".

## 5. Add project (1:1 with Orca, see DESIGN.md "Add a project")

- **S-AP-1** Start step: three cards — Browse folder · Clone from URL · Create new project.
- **S-AP-2** Browse: native folder dialog. Folder with `.git` → added. Folder whose direct children contain ≥2 repos → "Group these repositories?" with Yes (one group project) · No (separate projects) · Open as folder. No git anywhere → "Open as folder" offer. Duplicate name → inline error.
- **S-AP-3** Clone: URL + destination (folder dialog) → `git clone`; progress text; errors inline.
- **S-AP-4** Create: name (`my-project`) + location → creates folder, `git init -b main`, empty initial commit.
- **S-AP-5** New project gets the next colour from the 6-colour palette.

## 6. Chat view (one session)

- **S-CH-1** Header: avatar, title, state chip (S-GL-7), branch pill (tooltip: worktree path and "from <base>"), agent pill when not the default, buttons: Sleep / Wake (ends or resumes the agent process; worktree and transcript stay), tabs Chat · Terminal · Changes, Details toggle. Stopping the running turn lives in the composer (S-CH-5).
- **S-CH-2** Transcript: user bubbles right, agent bubbles left; consecutive tool runs collapse into one line "Ran 3 commands, edited 2 files" that expands; Thinking shows "Thought" collapsed; FileChanged shows path + add/modify/delete with diff expandable; Notice lines centred grey; Error lines red with the message; TurnCompleted shows nothing except updating usage. Markdown in agent text (code blocks with copy button). Streaming deltas render live and are replaced by the final AssistantText.
- **S-CH-3** Auto-scroll when at bottom; "Jump to latest" pill otherwise.
- **S-CH-4** Composer: attach button (file dialog; drag and drop onto the composer; chips with remove), input (placeholder "Message <agent>…"; multiline with Shift Enter), Send button.
- **S-CH-5** Send button becomes **Stop** (square icon) while the session is Working or NeedsPermission and the input is empty. Esc does the same (S-GL-4).
- **S-CH-6** While Working: Enter **queues** (stored, shown as dashed cards above the composer: text, Steer now, Edit, Delete; header "N queued, sent when the agent finishes its turn" + Clear all). Queued messages are sent one per finished turn, in order. Ctrl Enter **steers** (sent now; a Notice "Steered into the running turn" precedes it).
- **S-CH-7** Permission card (when NeedsPermission): agent/tool name, the command or input (pre, monospace), optional reason input, Allow (A) and Deny (D) buttons, countdown "Auto-denies in m:ss". Answered → collapses to "Allowed by you · <tool> · “reason”" / "Denied by you" / "Auto-denied after N min". A/D work only when the chat has focus and no input is focused.
- **S-CH-8** Hint line above the composer reflects state: Working → "Enter queues · Ctrl+Enter steers · Esc stops"; NeedsPermission → "Answer the request above"; Error → error text + "Send a message to retry".
- **S-CH-9** Opening a session marks it read (seen_seq = last_seq).
- **S-CH-10** Slash commands: the commands of the session's agent (Claude Code: its own, the project's and the user's commands and skills) are offered in the composer. Typing `/` at the start of the box opens a list above it that follows what is typed (case- and diacritic-insensitive; the name, then the description, with the argument hint). ↑ ↓ move (wrapping), Tab or Enter completes the highlighted command (`/name ` and the cursor after it); Enter on a command typed in full sends it; Esc closes the list and nothing else (it does not stop the agent); a click picks one. The text is sent unchanged: the agent runs the command. An agent that offers no list (Codex) gets a one-line hint in its place. In the transcript a command leaves its answer as an agent message, and a Notice for a compaction (`/compact` or the agent's own) and for `/clear`.
- **S-CH-11** Agent questions. When the agent asks the user something (Claude's `AskUserQuestion`; Codex's `request_user_input`) the transcript shows a question card instead of a permission card: per question its header chip and text, every option as a toggle button with its description (one pick; several when the agent allows it, with the hint "Pick one or more"), "Other…" that opens a text box for an answer of the user's own (a secret question masks it), **Answer** (enabled once every question has an answer) and **Skip**, and a countdown "Skips by itself in m:ss". The session needs you (S-GL-7) while it waits. Answered → one line "You answered · <answers>" (a secret answer shows as dots); skipped → "You skipped it"; the core skipping it at the permission deadline or when the turn is stopped → "Skipped by itself…". A and D (S-CH-7) never answer a question. A plan that Claude wants approved (`ExitPlanMode`) is a permission card that shows the whole plan, with "Approve plan" (A) and "Revise the plan" (D, the reason box says what should change). A kind of question the app cannot answer (a Codex MCP elicitation) is declined at once, with a Notice, so the agent never hangs.
- **S-PM-1** Permission mode per session. A chat session has a mode: **Ask before changes** (the default), **Accept edits**, **Plan first** (Claude only) and **Bypass all permissions**. A chip in the toolbar under the message box shows it, its tooltip says what it lets the agent do, and a menu changes it; the choice is kept with the session and applied again when the session wakes. Claude takes it with `set_permission_mode` (and is always started with `--allow-dangerously-skip-permissions`, without which the CLI refuses bypass later); the chip follows the mode the CLI confirms, also when the CLI changes it by itself (approving a plan leaves plan mode). Codex takes it as `approvalPolicy` and sandbox on the thread and on every turn, from the next turn on; it has no plan mode. Each change leaves a Notice in the transcript; a mode the agent refuses leaves the session as it was, with a Notice. A mode the agent lacks, and any terminal session, is refused.
- **S-PM-2** Bypass is the one dangerous mode, so it is marked everywhere: the chip is red; choosing it takes two presses inside the menu (the first turns the item into the warning "<agent> will edit files and run commands without asking. Select again to confirm", the second applies it; no browser dialog; Esc leaves it unchanged); going back is one press; the session's card in the sidebar carries a red "Bypass" badge, in both layouts, for as long as it is on.
- **S-PM-3** Settings › Agents has, for Claude and for Codex, the mode its new chat sessions start in ("Claude Code starts in", "Codex starts in"): "Ask before changes" until changed, and a session created later takes the default of its agent at that moment. A mode the agent lacks is refused. Bypass as a default is confirmed in the page ("New <agent> sessions will edit files and run commands without asking. Confirm?") before it is saved.

## 7. Terminal view

- **S-TM-1** xterm.js full-size, fits on resize, copy on select, Ctrl V paste, scrollback 10 000 lines.
- **S-TM-2** Terminal-mode sessions open on this tab by default; chat-mode sessions show a plain shell in the worktree on this tab (spawned on first open).
- **S-TM-3** Exiting the process shows "Process exited (code N) · Restart".

## 8. Changes view

- **S-CG-1** Lists files from `git status` of the worktree in groups: Staged, Changes, Untracked; each row: status letter, path, buttons stage/unstage, discard (two-step).
- **S-CG-2** Clicking a file shows its unified diff (inline view, added/removed line colours, line numbers).
- **S-CG-3** Commit box: message textarea + "Commit" (disabled when nothing staged or message empty) + "Copy git command" (copies the equivalent `git commit -m "…"`). No push/PR in v1.
- **S-CG-4** Header shows branch, ahead/behind, and a refresh button; auto-refreshes when the tab opens and after each FileChanged event (debounced 1 s).

## 9. Details pane

- **S-DT-1** Shows: project, repo, worktree path (copy), branch, base, host, agent, account, ticket, created time, note (editable), parent/children links. Buttons: Open in VS Code, Open folder.

## 10. Split view

- **S-SV-1** Grid of all non-done sessions (respecting host filter); columns by count (≤4 → 2, ≤9 → 3, ≤16 → 4, more → 5); min row height 150 px.
- **S-SV-2** Filter pills: All · Need you · Running · Sleeping, with counts.
- **S-SV-3** Each pane: title + state chip; one block for what it needs (permission command, error text, or last agent message, 3 lines max); actions (Allow/Deny when permission pending); always-visible reply input (Enter sends/queues per S-CH-6).
- **S-SV-4** Keys: arrows / J / K (any case) move selection; A / D allow / deny the selected pane; R or Enter focuses its reply box; Esc leaves the box; O opens the session.

## 11. Command palette (Ctrl K)

- **S-PA-1** Centered dialog, input "Search sessions, projects, settings and actions…", groups: "Needs you & recent" (no query) / "Sessions", "Projects", "Actions & settings", and last "Create worktree “<query>”" when a query is typed.
- **S-PA-2** Matching is case- and diacritic-insensitive (Vietnamese: `đ` = `d`) over session title, branch, ticket, project name, action names.
- **S-PA-3** ↑↓ move (wrap), Enter runs, Esc closes, hover selects; footer shows the keys.

## 12. Status bar

- **S-ST-1** Left: one chip per provider with the highest `used_percent` among its accounts ("Claude 82%", warn ≥ 80, bad ≥ 100); click opens a popover listing every account's windows with bars and reset times, plus "Manage accounts…".
- **S-ST-2** Right: Keep awake (Auto = only while any session is Working · On · Off; cycles on click; implemented with `SetThreadExecutionState`), session counts ("3 working · 2 need you").

## 13. Notifications

- **S-NT-1** Windows toast when a session enters NeedsPermission or finishes a turn (WaitingInput) and the window is not focused or that session is not open. Click focuses the app and opens the session. Toggles per kind in Settings.

## 14. Settings (only settings that really work)

- **S-SE-1** Page with left nav and a search box filtering setting rows. Sections: General (language, theme, keep-awake default, permission timeout minutes = 10), Agents (default agent, default mode, Claude/Codex executable paths with "Detect" and version shown), Accounts (list, add Claude/Codex account = label + config folder, set default, remove), Notifications (two toggles + "Send test notification"), Git (default branch prefix, worktree root folder), Projects (per-project: name, colour, branch prefix, ticket pattern, ledger config), Hosts (list; detected WSL distros greyed "not supported yet"), Shortcuts (read-only list), About (version, data folder, open logs).

## 15. Ticket ledger (work-support feature, M8)

Purpose: never lose what a session learned, never retry an approach already proven wrong.

- **S-LG-1** Per-project config: `ticket_pattern` (regex, e.g. `STT-\d+`), `ledger.path` (file relative to repo, e.g. `docs/LEDGER.md`), `ledger.template` (Markdown with placeholders `{ticket} {title} {date} {commit} {symptom} {root_cause} {fix} {tests} {rejected} {risks}`).
- **S-LG-2** Ticket detection: a session's ticket = first match of the pattern in its title, branch, or first user message; shown as a chip.
- **S-LG-3** When a session with a ticket is marked Done (or the user clicks "Draft ledger entry" in Details), the app drafts an entry with a one-shot agent call over the transcript and the diff (`claude -p --output-format json` with a fixed prompt; falls back to an empty template when no agent is available). The draft opens in a review dialog: editable Markdown, preview, "Write to ledger" and "Discard".
- **S-LG-4** "Write to ledger" inserts the entry into the ledger file: replaces the existing section whose heading starts with `## <ticket>` or appends at the end. It never commits. The session gets a "logged" chip; until then a Done session with a ticket shows an orange "not logged" chip.
- **S-LG-5** Creating a session whose name/ticket matches an existing ledger section shows, in the dialog and as the first Notice in the new session: last retest line, and the "Tried, rejected" items with their evidence. The same text is prepended (as context) to the first message sent to the agent.
- **S-LG-6** Cards show "tried N" when the ticket's ledger section lists N rejected approaches.
