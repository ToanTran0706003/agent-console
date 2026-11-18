# Agent Console — Product spec (v1)

Status: approved direction 2026-11-16. Visual reference: `docs/design/mockup.html` (open it in a browser; it runs on fake data). Design tokens and rules: `docs/design/DESIGN.md`. What Orca does for each control: `docs/design/ORCA_PARITY.md` and `docs/reference/orca-ui-spec*.md`.

Every requirement has an id (`S-<AREA>-<n>`). Plans and tests cite these ids.

## 0. What it is

A Windows desktop app for one developer who runs many AI coding agents (Claude Code, Codex) at the same time. Each **session** is one agent working in its own **git worktree**. The app's job: start sessions in seconds, show at a glance which ones need you, let you answer them without hunting, and keep each session's work isolated and reviewable.

Users: a solo developer now; public release later, so nothing may be hard-coded to one company or project.

Out of scope for v1 (do not build, do not leave stubs): running sessions on WSL/VM/Docker/SSH hosts (hosts are detected and listed only), GitHub/Linear/GitLab task sources, mobile companion, multi-role "agent team" orchestration (a Claude Code session may use its own subagents; they show as tool runs), cloud sync, auto-update, telemetry, any automatic commit or push.

## 1. Global

- **S-GL-1** Interface languages: Vietnamese (default) and English. Switch in Settings › Chung and the Ctrl K palette (decision D4). Remembered. Users are addressed as "bạn". Developer terms (commit, push, merge, worktree, test, build) stay English in both languages; "branch" follows the interface language ("nhánh" in Vietnamese, "branch" in English; user decision 17/11/2026).
- **S-GL-2** Theme: Light, Dark, System (default System, follows the OS live).
- **S-GL-3** Product name lives in one constant (`APP_NAME = "Agent Console"`, placeholder until the user picks a name).
- **S-GL-4** Keyboard: Ctrl K palette, Ctrl N create worktree, Ctrl B toggle sidebar, Esc stops the running agent in the open chat (when no dialog/menu is open and the composer is empty), Ctrl Enter steers, Ctrl Shift G opens the Details pane on its Changes tab (S-DT-2). No shortcut fires while a dialog, menu or palette is open, except Esc closing it.
- **S-GL-5** No browser dialogs (`alert`, `confirm`, `prompt`). Destructive actions confirm inside the menu or dialog (two-step button).
- **S-GL-6** Every icon-only button has an accessible name; every interactive element is reachable with Tab and shows a visible focus ring. A terminal keeps Tab and Esc for the shell; Ctrl+Tab and Ctrl+Shift+Tab move the focus to the next and the previous control outside it, and its input is named in the interface language with that hint (UI_AUDIT_3).
- **S-GL-7** Status colours (Orca vocabulary), always paired with a text label or tooltip: Working = amber spinner; needs you (permission or unseen finished turn) = orange; Error = red; Done = green; Sleeping / Exited / Starting = grey ring.
- **S-GL-8** Screen readers hear what changes: a session that starts to need the user (a permission, an unseen finished turn, a failure) and every state change of the open session, as "<title>: <state>", in a polite live region that is on the page before it speaks; loading the sessions says nothing. Toasts speak the same way, from a region that exists before the first toast; an error is an alert (UI_AUDIT_3).
- **S-GL-9** Contrast in both themes: text 4.5:1, and the focus ring and status marks 3:1, on every surface they are drawn on (selected, hovered and tinted rows included), computed from the tokens; error text uses `--destructive-text`. Under `prefers-reduced-motion` nothing animates, `::before`/`::after` included, and motion that carried meaning gets a still form (UI_AUDIT_3).

## 2. Window shell

- **S-SH-1** Custom title bar (42 px): app logo + name left; centred search pill showing "Ctrl K" that opens the palette; theme button; minimize / maximize / close buttons that work. The bar is a drag region. The language switch lives in Settings › Chung and the Ctrl K palette (decision D4).
- **S-SH-2** Layout: sidebar (272 px, collapses to 60 px icon rail) | main area | optional details pane (340 px). Status bar (24 px) at the bottom.
- **S-SH-3** Window size and position persist between runs.

## 3. Sidebar

- **S-SB-1** Top: **Split view** item with a count badge of sessions that need you.
- **S-SB-2** **Hosts** section: one row per enabled host (icon, name, open-session count, running dot). Click filters the session list to that host and labels the Workspaces header "on <host>"; click again clears. "Add host" opens Settings › Hosts. In v1 only the local machine is enabled; detected WSL distros appear in Settings as "Detected — not supported yet". A host's count keeps room for four digits, in the header chip as in the rows (UI_AUDIT_4).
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
- **S-CW-7** Create: `git worktree add -b <branch> <path> <base>` at `<repo parent>/.worktrees/<repo name>/<slug>` (collision → append `-2`, `-3`). Then the session opens immediately in Starting state and the agent spawns. Errors (dirty base, git missing, a branch git refuses) show inline in the dialog, the dialog stays open. A branch that already exists is not an error: S-CW-10 asks.
- **S-CW-8** Keys: Enter in the name → focus Agent; Enter on Agent → Create; Ctrl Enter anywhere → Create; Esc closes.
- **S-CW-9** First message rename: while `auto_named`, the first user message renames the **session** to its first ≤4 words. The branch and the worktree are never renamed. A first message with no words (an attachment alone) names nothing; the next one does.
  - *User decision 17/11/2026 ("Không tự đổi tên nhánh"):* until then the branch was renamed too (`git branch -m`, from the creature slug to the new slug) and a Notice line recorded "Renamed branch a → b". Transcripts written before still hold that line; the app shows it as any Notice.
- **S-CW-10** Branch for this worktree (Orca's radio group). While the form leads to a branch that already exists (a typed name whose `<prefix>/<slug>` is taken, or a branch typed in the Branch tab, the Smart tab or Advanced), a group **"Branch for this worktree"** (vi "Nhánh cho worktree này") appears under the name field, with two radios:
  - **New branch** ("Create a new local branch"): sub-field "New branch name", placeholder "Automatic name". Empty = the first free `<branch>-2`, `-3`… A typed name that exists blocks Create and says so; the Branch from chip applies.
  - **Existing branch** ("New commits go on this branch."): the worktree is made on that branch (`git worktree add <path> <branch>`), the typed name stays the session title.
  - Default: Existing when the user named the branch (Branch tab, Advanced, a Smart match); New when only a typed name collided. A branch that another worktree has checked out cannot get a second one (git): while Existing is on, the group says where it is checked out, and Create is disabled; New stays available.
  - The dialog asks the core (`session_branch_plan`) 250 ms after the last keystroke, and again when Create is pressed before the answer came. It never sends a new branch that exists; the core still refuses one (git's own message, nothing created). With a name **and** a branch the worktree folder is named after the name.
  - *User decision 17/11/2026 (Orca parity):* until then a typed name whose branch existed failed with "already exists".

## 5. Add project (1:1 with Orca, see DESIGN.md "Add a project")

- **S-AP-1** Start step: three cards — Browse folder · Clone from URL · Create new project.
- **S-AP-2** Browse: native folder dialog. Folder with `.git` → added. Folder whose direct children contain ≥2 repos → "Group these repositories?" with Yes (one group project) · No (separate projects) · Open as folder. No git anywhere → "Open as folder" offer. Duplicate name → inline error.
- **S-AP-3** Clone: URL + destination (folder dialog) → `git clone`; progress text; errors inline.
- **S-AP-4** Create: name (`my-project`) + location → creates folder, `git init -b main`, empty initial commit.
- **S-AP-5** New project gets the next colour from the 6-colour palette.

## 6. Chat view (one session)

- **S-CH-1** Header: avatar, title, state chip (S-GL-7), branch pill (tooltip: worktree path and "from <base>"), agent pill when not the default, buttons: Sleep / Wake (ends or resumes the agent process; worktree and transcript stay), Details toggle. Stopping the running turn lives in the composer (S-CH-5). **No tab strip** (user decision 17/11/2026, replacing the Chat · Terminal · Changes tabs): the body is only what the session was created as, the conversation with the message box for a chat session, the terminal for a terminal session; Changes moved into the Details pane (S-DT-2) and a file's diff opens in the main area (S-DT-3).
- **S-CH-2** Transcript: user bubbles right, agent bubbles left; consecutive tool runs collapse into one line "Ran 3 commands, edited 2 files" that expands; Thinking shows "Thought" collapsed; FileChanged shows path + add/modify/delete with diff expandable; Notice lines centred grey; Error lines red with the message; TurnCompleted shows nothing except updating usage. Markdown in agent text (code blocks with copy button). Streaming deltas render live and are replaced by the final AssistantText.
- **S-CH-3** Auto-scroll when at bottom; "Jump to latest" pill otherwise. Pressing the pill, or the last "Show N earlier messages", gives the focus to the transcript as the button goes away, not to the page (UI_AUDIT_4).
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

- **S-PM-4** The existing permission card offers additional allow decisions only when the agent supplies them: Claude `permission_suggestions` enables **Always allow**, answered with `behavior:allow` and those exact `updatedPermissions`; Codex `availableDecisions` enables **Allow for this session** (`acceptForSession`) or **Allow with rule** (the supplied `acceptWithExecpolicyAmendment` object). An unavailable decision is refused without resolving the request. Normal Allow/Deny and deadlines keep their behavior.

### Model and effort

- **S-MD-1** Model and Effort chips beside the permission mode use the agent's own catalog: Claude `initialize.models`, Codex `model/list` after initialize. Only the selected model's supported efforts are offered; a model without efforts has no effort chip. Before a catalog arrives, the saved choice or **Default** is visible. Model and effort are nullable session columns (NULL follows the CLI default), kept across Sleep/Wake. Claude uses `set_model` and `apply_flag_settings.settings.effortLevel`, saves each successful confirmation, starts with `--model` and reapplies saved effort after initialize before sending a message; a refusal leaves that setting unchanged and reports a Notice. Codex sends model and effort with each subsequent `turn/start`; a running turn keeps its initial settings.

### Context usage

- **S-CX-1** A composer chip shows **ctx N%** from the last reading, persisted per session; unknown usage is shown as a dash. Claude asks `get_context_usage` after each result (`totalTokens`, `maxTokens`, `percentage`); Codex uses `thread/tokenUsage/updated.tokenUsage.total.totalTokens` and `modelContextWindow`, never a zero denominator. The tooltip shows used / maximum tokens and the session's cost labeled **estimated** (unknown when the agent reports none). Claude's cumulative `total_cost_usd` is not counted twice by local commands, and costs survive Wake. The chip warns from 80%.
- **S-CX-2** The context chip's menu offers **Compact now** for an idle running chat: Claude sends `/compact`; Codex calls `thread/compact/start {threadId}`. Busy, sleeping and terminal sessions cannot compact; the operation uses neither a browser dialog nor the normal message queue.

## 7. Terminal view

- **S-TM-1** xterm.js full-size, fits on resize, copy on select, Ctrl V paste, scrollback 10 000 lines.
- **S-TM-2** A terminal-mode session shows its terminal as its body. A chat-mode session has no terminal: until 17/11/2026 (user decision) it had a plain shell on a Terminal tab, spawned on first open; the tab is gone, the core still opens that shell if `pty_open` is called for a chat session (key `<id>:shell`), and nothing in the UI calls it.
- **S-TM-3** Exiting the process shows "Process exited (code N) · Restart".

## 8. Changes

The Changes tab of the Details pane (S-DT-2); until 17/11/2026 a tab of the chat view (user decision).

- **S-CG-1** Lists files from `git status` of the worktree in groups: Staged, Changes, Untracked; each row: status letter, path, buttons stage/unstage, discard (two-step).
- **S-CG-2** Clicking a file shows its unified diff (inline view, added/removed line colours, line numbers) in the main area (S-DT-3), not in the pane.
- **S-CG-3** Commit box: message textarea + "Commit" (disabled when nothing staged or message empty) + "Copy git command" (copies the equivalent `git commit -m "…"`). No push/PR in v1.
- **S-CG-4** Header shows branch, ahead/behind, and a refresh button; auto-refreshes when the pane opens and after each FileChanged event (debounced 1 s), also while the diff is open in the main area and the pane is shut.

## 9. Details pane

- **S-DT-1** Shows: project, repo, worktree path (copy), branch, base, host, agent, account, ticket, created time, note (editable), parent/children links. Buttons: Open in VS Code, Open folder. This is the pane's **Details** tab.
- **S-DT-2** The pane has tabs **Details | Changes | Files** (S-DT-4; user decision 17/11/2026: Changes moved here from the chat view's tab strip, as Orca keeps Source Control in its right panel). The Changes tab carries the number of changed files (distinct paths of `git status`) in a badge, shown whichever tab is open and hidden at 0; its status is loaded when the pane opens, not when the tab does. **Ctrl Shift G** (Orca's Source Control key) opens the pane on the Changes tab for the open session, also while typing; pressing it again changes nothing.
- **S-DT-3** A file picked in the Changes tab opens its diff in the **main area**, in place of the chat or terminal, under the session's header: a bar with "← Back to chat" ("← Back to terminal" for a terminal session) and the file's status letter and path, then the diff (S-CG-2). The row of the open diff is marked. The diff follows the file when it is staged (Changes → Staged) and is read again with every new status; it closes by itself when the file is no longer changed (committed, discarded, put back) and when any session is opened, the same one included. While it is open the chat is not on screen, so A and D do not answer a permission request (S-CH-7).
- **S-DT-4** The pane's third tab, **Files** (user decision 17/11/2026, Orca's Explorer): the session's folder as a tree, that is its worktree, or the project's folder for a session of a folder project. Folders first, then files, each by name ignoring case. `.git` and what git ignores (`.gitignore`, `.git/info/exclude`, the global ignore file) are not listed, a tracked file always is; outside a repository nothing but `.git` is left out. A folder is read when it is **opened**, not before; the open folders are read again by the refresh button and when the worktree's changed files are no longer the same ones (one second after an agent file change, S-CG-4), and they stay open when the user changes tab or session. The tab is built only while it is open, so the other tabs ask for no files. An empty folder says so; a folder that cannot be read shows why in the tab. A folder shows its first 500 entries; a last row "Show N more files" adds 500 at a time and is a tree item like the others (UI_AUDIT_3).
- **S-DT-5** A changed file shows its status letter and colour as in the Changes tab (S-CG-1), and a folder with a change somewhere inside it is marked. The **filter box** above the tree filters by name over the whole folder, not only the folders that are open: it shows the files whose path contains the text (ignoring case; at most 300, and it says so when there are more), as a tree with their folders open, asking the core once the typing has paused (200 ms). Clearing the box (or its clear button) brings the tree back as it was.
- **S-DT-6** The tree is an ARIA tree: `role=tree` named "Session files", every row a `treeitem` with `aria-level`, a folder with `aria-expanded`, the open file with `aria-selected`; one Tab stop that follows the row last used; ↑ ↓ Home End move; → opens a shut folder, or goes into an open one; ← shuts an open folder, or goes out to the folder a row is in; Enter or Space opens a file or opens and shuts a folder; the menu key or Shift+F10 opens the row's menu (S-DT-8).
- **S-DT-7** A file picked in the tree opens in the **main area**, read only, in place of the chat or terminal, under the bar of S-DT-3 ("← Back to chat", or terminal, and its path): code in monospace with a number for each line (the numbers are a column of their own, so copying takes only the code); Markdown (`.md`, `.markdown`) rendered as the chat renders it (no raw HTML, no image from the network, a link copies its address); a binary file (a NUL byte in its first 8 KB) or one over 1 MB is not shown, only a message with its size and an Open in VS Code button. The file is read again whenever the worktree's status is. The core reads and lists only inside the folder: `..`, an absolute path, a drive, and a symlink or junction that leads out of it are refused with "Path must stay inside the worktree".
- **S-DT-8** Right-click on a row (or the menu key): **Copy path** (the full path) and **Open in VS Code** (`open_in_editor` with the full path), for a file and for a folder.

## 10. Split view

- **S-SV-1** Grid of all non-done sessions (respecting host filter); columns by count (≤4 → 2, ≤9 → 3, ≤16 → 4, more → 5); a pane is at least 150 px tall and a row is as tall as its panes; a session asleep with nothing unread gets a compact pane: its title, its state and the reply box (UI_AUDIT_4). At most 24 panes at first (what needs you first); "Show N more sessions" under the grid adds 24 and moves the focus to the first new pane; only the shown panes read their session; the counts stay whole (UI_AUDIT_3).
- **S-SV-2** Filter pills: All · Need you · Running · Sleeping, with counts.
- **S-SV-3** Each pane: title (the whole first line) + state (dot and label, on the line under it); one block for what it needs (permission command, error text, or last agent message, 3 lines max); actions (Allow/Deny when permission pending); always-visible reply input (Enter sends/queues per S-CH-6).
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

- **S-SE-1** Settings persist immediately: General (permission timeout minutes = 10), Appearance (language, theme, interface scale), Agents (keep-awake default, default agent, default mode, Claude/Codex executable paths with "Detect" and version shown), Accounts (provider sign-ins as specified in S-AC), Notifications (two toggles + "Send test notification"), Git (default branch prefix, worktree root folder), Projects (per-project: name, colour, branch prefix, ticket pattern, ledger config), Hosts (list; detected WSL distros greyed "not supported yet"), Shortcuts (read-only list), About (version, data folder, open logs). Chrome and search follow S-SE-2.
- **S-SE-2** Settings foundation: full-window shell with a 280px grouped sidebar, 48px header and centred 784px content column. Back, X and Escape return to the app; dialogs and armed key recorders own Escape. Ctrl+F focuses and selects sidebar search. An eager pane/contribution registry discovers packages without central edits; project navigation has one item per project, and empty groups are hidden. Sidebar and command palette use one ranked, accent-insensitive index (2 KiB query, 50 results). Search never filters pane content; selecting a result opens its pane, reveals disclosures, scrolls to its anchor and highlights it for 3 seconds. Deep links carry pane, section and intent. Shared settings primitives, whole-block persistence hooks, package effect hooks, automatically merged en/vi fragments and FakeApi settings blocks support subsequent packages. See docs/design/ORCA_SETTINGS.md §1 and §4.2. Closing Settings gives the focus to the sidebar's Settings entry (the control that opened it went with the shell) (UI_AUDIT_3).

- **S-SE-2** Foundation and chrome (ORCA_SETTINGS.md §4.1).
- **S-SE-3** Terminal, spawn environment, proxy (ORCA_SETTINGS.md §4.1).
- **S-SE-4** Agents pane (ORCA_SETTINGS.md §4.1).
- **S-SE-5** Git prefix, worktree location, projects, session lifecycle (ORCA_SETTINGS.md §4.1).
- **S-SE-6** Shortcuts: rebinding (ORCA_SETTINGS.md §4.1).
- **S-SE-7** Chat UI (ORCA_SETTINGS.md §4.1).
- **S-SE-8** Appearance, sidebar, status bar (ORCA_SETTINGS.md §4.1).
- **S-SE-9** Notifications (ORCA_SETTINGS.md §4.1).
- **S-SE-10** General: confirmations, Open in (ORCA_SETTINGS.md §4.1).
- **S-SE-11** Quick commands (ORCA_SETTINGS.md §4.1).
- **S-SE-12** Source control: AI recipes, auto-rename, compare base (ORCA_SETTINGS.md §4.1).
- **S-SE-13** Worktree cleanup (ORCA_SETTINGS.md §4.1).
- **S-SE-14** Usage analytics and session search (ORCA_SETTINGS.md §4.1).

## 15. Ticket ledger (work-support feature, M8)

Purpose: never lose what a session learned, never retry an approach already proven wrong.

- **S-LG-1** Per-project config: `ticket_pattern` (regex, e.g. `STT-\d+`), `ledger.path` (file relative to repo, e.g. `docs/LEDGER.md`), `ledger.template` (Markdown with placeholders `{ticket} {title} {date} {commit} {symptom} {root_cause} {fix} {tests} {rejected} {risks}`).
- **S-LG-2** Ticket detection: a session's ticket = first match of the pattern in its title, branch, or first user message; shown as a chip.
- **S-LG-3** When a session with a ticket is marked Done (or the user clicks "Draft ledger entry" in Details), the app drafts an entry with a one-shot agent call over the transcript and the diff (`claude -p --output-format json` with a fixed prompt; falls back to an empty template when no agent is available). The draft opens in a review dialog: editable Markdown, preview, "Write to ledger" and "Discard".
- **S-LG-4** "Write to ledger" inserts the entry into the ledger file: replaces the existing section whose heading starts with `## <ticket>` or appends at the end. It never commits. The session gets a "logged" chip; until then a Done session with a ticket shows an orange "not logged" chip.
- **S-LG-5** Creating a session whose name/ticket matches an existing ledger section shows, in the dialog and as the first Notice in the new session: last retest line, and the "Tried, rejected" items with their evidence. The same text is prepended (as context) to the first message sent to the agent.
- **S-LG-6** Cards show "tried N" when the ticket's ledger section lists N rejected approaches.

## 16. Accounts, sign-in and first run

The local Windows account pane follows Orca v1.4.259 (`docs/design/ORCA_ACCOUNTS.md`). A managed account is a CLI-owned isolated login folder plus email, organization/workspace and last-authenticated time. System default is virtual, optional, and never creates an account record. The app asks the vendor CLI for identity; it never stores or displays passwords or tokens.

- **S-AC-1** Both provider cards always begin with virtual System default. Selecting it means no managed account is selected. Its title includes the default login email when available; it cannot be removed or reauthenticated. Legacy accounts with NULL config_dir are removed and their session references become NULL, without touching the default CLI folders.
- **S-AC-2** Selection is global per provider for subsequent launches. Changing it never restarts or changes the environment of a running agent. A signed-out Claude account cannot be selected.
- **S-AC-3** Add account makes its own app-data folder (`accounts/<provider>-<uuid>`), runs hidden login, reads the email and only then registers it. Claude add does not select (toast: "Account added. Select it to use it for the next Claude you start."); Codex add selects. Failure/cancellation deletes the unfinished folder and creates no account. Claude duplicates compare email and organization; Codex permits multiple workspaces under one email.
- **S-AC-4** A managed row's title is its email, with runtime/Active badges. Its second line contains organization/workspace and local last-authenticated time, or "Sign in again to use this account". Every row offers "Sign in again" (Claude) or "Re-authenticate" (Codex), plus "Remove". Reauthentication uses the same folder and updates identity/time. No Rename, plan or usage chips appear in Settings.
- **S-AC-5** Who is logged in under a login folder is asked of the CLI without calling a model: Claude `claude auth status` (JSON), Codex `account/read` of `codex app-server` (e-mail and plan) with `codex login status` as the fallback. The answer is logged in (with the e-mail and the plan when the CLI says them, or "API key"), not logged in, or unknown. A key or a token is never shown or kept.
- **S-AC-6** A CLI installed with npm on Windows is a `.cmd` file: the version check, the status check and the sign-in find it by its bare name (`codex`), as the agent does.
- **S-AC-7** Login runs `claude auth login --claudeai` (10 minute timeout) or `codex login` (3 minute timeout), hidden with CREATE_NO_WINDOW on Windows, and CLAUDE_CONFIG_DIR/CODEX_HOME pointing to the account folder. Add shows a spinner and Cancel kills the process tree. Codex output yields a pending HTTPS sign-in URL with the exact login notice and Copy link/Open controls. Cancellation is silent; provider failures and missing identity are surfaced.
- **S-AC-8** The internal switch_session_account operation remains available for compatibility: it stops a chat agent and clears its resume reference for a fresh conversation under the new account. There is no per-session switching UI.
- **S-AC-9** Remove opens an in-app provider-specific confirmation with the v1.4.259 warning and Cancel/Remove account. It stops agents using the account, deletes only its owned isolated folder with existing path-safety checks, clears the affected resume references, and falls back to System default when selected. A deletion failure keeps the record. The default ~/.claude and ~/.codex folders are never deleted. Usage belongs to the identity at launch, including virtual System default.
- **S-OB-1** Settings has `onboarding_done`, off on a new install. The welcome flow is for installs where it is off; finishing or skipping it turns it on.
- **S-OB-2** An install that already has a project or an account is not on its first run: the flag is turned on when the app opens.
- **S-AC-10** Settings renders Claude and Codex provider groups/cards, optional descriptions, Accounts/Add account toolbar, Windows scope caption, permanent System default, managed rows, dashed empty state and provider errors as specified in ORCA_ACCOUNTS §3.2–3.4/§9, using the app's existing CSS tokens. Default and managed auth statuses are read on opening; completing login refreshes them. Old accounts-by-provider, separate add/manual-folder and sign-in-other rows are removed.
- **S-AC-11** A Claude chip and a Codex chip are always present. Each opens its provider's account/usage menu with System default first, checkmark selection, existing rate-limit data (no polling added), and a Signed out group with inline Sign in for Claude. Selecting switches immediately through the same action as Settings. Manage Accounts… (or Add another account… when only System default exists) opens Settings at accounts-claude/accounts-codex. No picker dialog is used.
- **S-AC-12** Neither Ctrl K nor session menus offer account switching. The settings/setup navigation remains available.
- **S-AC-13** Import host Claude/Codex accounts from every Orca profile on startup and opening Settings › Accounts, enabled by default (`orca_import_enabled`). Read only the settings document in `profile-state.db` using SQLite read-only URI mode (including committed WAL); fall back per provider to `orca-data.json.settings` when the DB has no account keys. Never read tokens or write Orca data. Skip WSL and missing folders; deduplicate canonical CLI folder paths. Store source/external id in our DB, update identity/time, and detach disappeared accounts with sessions returning to System default. Only the first successful import may adopt Orca's selected account, and only when our provider uses System default. Remove detaches without deleting Orca folders and persists an exclusion so sync cannot reimport it. Reauthentication intentionally uses the linked CLI folder. Disabling import removes links without deleting folders; re-enabling preserves app selection. Locked, malformed or unreadable sources never fail startup and never cause existing links to disappear. Settings shows an outline Orca badge, a source-specific Remove warning, and a toggle with discovered Claude/Codex counts (hidden when Orca is absent). Other account copy uses `{app}` from `APP_NAME`, with `accounts.*` translation keys.
- **S-OB-3** The welcome flow lists Git, Claude Code and Codex versions and install hints. Its sign-in step reuses the provider cards and hidden login actions, including the existing System default identity and Add account. It never creates an account record for a default folder.
- **S-OB-4** "Run setup again" in Settings › Accounts, and the palette action "Set up AI accounts…", open the same flow at any time; finishing it then saves nothing.

Out of scope for this local replica: Account location/WSL; Remote server; every provider besides Claude/Codex; Claude usage polling setting; terminal restart policy and Codex stale-session overlay; `orca account` CLI; the Copy sign-in link instead chevron hidden on Windows hosts. The existing app-data layout is retained instead of Orca's Electron paths. No new dependencies, polling or real sign-in in tests. The current usage contract contains percentages/reset times, not Codex stale-auth/config-sync diagnostics. The active Codex missing-login warning therefore uses the existing auth_status check; additional stale-auth/config-sync variants require source data and are not fabricated.

## 17. Database client (PostgreSQL)

A light pgAdmin inside the app: browse and query PostgreSQL, read-only unless a connection opts in to writing. Engine in Rust (`crates/ac-core/src/pgclient/`), lighter than pgAdmin by construction. Full design and budgets: `docs/design/DB_CLIENT.md`.

- **S-DB-1** Connections: create, edit, delete, "Kiểm tra kết nối" (server version or the real error: translated title + raw detail), paste a `postgres://` URI to fill the fields, one of 6 colours per connection, read-only by default with a red "Cho phép ghi" switch (two-step confirm), "Cho agent truy vấn (chỉ đọc)" with a role warning when the role is a superuser or may write tables. Passwords live only in the Windows Credential Manager, never in SQLite, settings, logs or the UI after saving.
- **S-DB-2** Schema browser: databases → schemas → tables, views, materialized views, functions, sequences, loaded lazily with a filter; a table tab with Dữ liệu, Cấu trúc (columns, indexes, constraints, triggers), DDL, row estimate and size.
- **S-DB-3** Query engine: a lexer splits scripts; read-only runs reject transaction and session control, COPY, CALL and DO before executing anything and always roll back; write mode runs all statements in one transaction after a confirm listing the statement kinds; limits, paging through a server-side cursor, cancel within 1 s, notices, errors with SQLSTATE and position, EXPLAIN, history, CSV/JSON export.
- **S-DB-4** Agent tool: an MCP server over stdio (`db_list_tables`, `db_describe_table`, `db_query`), read-only with the agent limits, only for a project bound to a connection with agent access on; every call is logged.
- **S-DB-5** UI shell: "Cơ sở dữ liệu" in the sidebar, Ctrl K and one shortcut; connection picker, filter and schema tree on the left; tabs with a colour stripe and a "Chỉ đọc" or red "GHI" badge; empty, loading and error states.
- **S-DB-6** Editor and results grid: CodeMirror with PostgreSQL autocomplete; a virtualized grid (100k rows at 60 fps) with typed headers, muted NULL, selection and copy as TSV, CSV, JSON or Markdown, and "Gửi cho agent…".
- **S-DB-7** Settings pane "Cơ sở dữ liệu": rows per fetch, user statement timeout, editor font size; the agent limits shown read-only.
- **S-DB-8** Project settings: "Kết nối cho agent", default none, with the role warning when the role is unsafe.
- **S-DB-9** The agent activity list in the DB view and the transcript card for an agent query.
