# Reference-app desktop UI spec, part 2 (areas not covered by part 1)

> Naming: `Ref`, `REF_` and `ref` stand for the reference app's own name wherever it is part of its identifiers, commands, paths or quoted UI copy. The prose says "the reference app".

Companion to `reference-ui-spec.md` (same folder); nothing from there is repeated.
Source: the installed renderer (`out/renderer/assets`: `NativeChatComposer-DaOab8pp.js`, `StatusBar-Bob0zLXo.js`,
`StatusIndicator-*.js`, `worktree-status-*.js`, `WorktreeJumpPalette-*.js`, `QuickOpen-*.js`, `AiVaultPanel-*.js`,
`Settings-*.js`, `useSettingsNavigationMetadata-*.js`, `App-CvjMampp.js`, `client-*.css`) and `out/shared/*.js`
(`default-global-settings.js`, `keybindings/definitions-core-*.js`, `ui-language.js`, `ui-locale.js`,
`status-bar-defaults.js`, `notification-settings-defaults.js`, `native-chat/native-chat-idle-stop.js`).
Read on 16/11/2026. Two i18n key families exist: `auto.components.*` and plain keys such as
`components.native-chat.*`, `settings.*`, `sidebar.agentSummary.*`.
Anything not read directly from code is marked **(inferred)**. "Mod" means Ctrl on Windows/Linux and ⌘ on macOS.

---

## 1. Agent session surfaces

### 1.1 Two surfaces per agent
- Setting `agentDefaultSurface` defaults to **`'terminal'`**. Settings → Agents → **"Open agents as"**: **Chat**
  ("Rich messages, visuals and images.") / **Terminal** ("Each agent's own CLI."), and "Choose per agent", "Set all to Chat", "Set all to Terminal".
  Settings → Chat UI has the same toggle: "Use Chat UI by default" ("Chat UI is on" / "Chat UI is off").
- To switch a live session, use the tab context menu: **"Continue in Chat UI"** / **"Continue with Terminal Agent"**. The keybinding
  "Switch between Chat UI and terminal" is **Mod+Shift+J** (also Ctrl+Shift+F11 on Win/Linux).
  Inside chat, a header toggle **"Show terminal"** does the same.
- Chat is not available everywhere. Fallback texts: "Chat is not available over SSH. Open the agent in a terminal instead.",
  "This agent's chat isn't available on Windows yet. Open it in a terminal instead.", "Chat is not available in WSL…".
  **On Windows, several agents open in a terminal even when Chat is chosen.**

### 1.2 Terminal tab (agent TUI)
- This is an xterm pane that runs the agent CLI. The pane can split (Mod+D / Mod+Shift+D on Win: **Mod+Shift+D** right, **Alt+Shift+D** down),
  expand (Mod+Shift+Enter), get a custom title ("Pane title", "Set Title…").
- **Terminal right-click menu**, in order: Copy · Paste · Copy Context · (Quick Commands ▸ "Add Quick Command…", "No quick commands", Global) ·
  Split Terminal Right · Split Terminal Down · Expand Pane / Collapse Pane · Equalize Pane Sizes · Set Title… · Clear Screen ·
  **Fork Agent Session…** · Copy Session ID · Copy Ref Session ID · Copy Pane ID · Close Pane. The order is partly **(inferred)**.
- **Leading icon on the tab** (`TerminalTabLeadingIcon`):
  - When there is an unread completion, the icon is amber (`size-3 text-amber-500 drop-shadow-sm`) with aria label **"Unread agent completion"**.
  - Otherwise it shows the live status glyph (see 1.5).
  - Otherwise it shows the agent's brand icon (12 px), at `opacity-70` when the tab is not active.
- A sleeping pane shows the overlay **"Sleeping — click to resume"**.
- Closing a pane while work is running opens the "Close terminal" confirm. Window close shows "There is running work in chats or terminals. Close the window anyway?"

### 1.3 Native Chat UI ("Chat UI"), transcript (message list)
- aria label "Conversation". A search bar opens with **Mod+F** ("Find in chat"; Previous match / Next match / Close / "No results").
- **User messages**: long ones fold behind "Show full message" / "Show less". Hover actions are **"Copy message"** ("Copied") and **"Rewind to here"**.
  Rewind confirm: title "Rewind to here?", text "Discard this message and everything after it? The message returns to the composer…",
  buttons Cancel / **Rewind**. Rewind only works when the agent is idle ("Available once the agent is idle…").
- **Delivery states on a sent message**: "Sending…", "Message not sent" (with Retry), "Sent to the agent — not confirmed",
  "Not delivered — check the terminal".
- **Agent turn**:
  - A reasoning block shows "Thinking" while live, then "Thought" / "Thought for {duration}".
  - Status text: "Working…", "Thinking", "Stopping…".
  - Tool runs collapse into one summary row. Live wording: "Running 3 commands", "Reading 4 files", "Editing 2 files", "Searching the web 2 times",
    "Using the browser", "Updating the plan". Past wording: "Ran 3 commands", "Read 4 files", "Edited 2 files", "Used 5 tools", "Ran 2 agents".
    Joined as "{a}, and {b}". Header count "{n} tool calls".
  - Per-tool row verbs: Reading/Read, Editing/Edited, Added, Deleted, Renamed, Running/Ran, Searching/Searched, Listing/Listed, Fetching/Fetched,
    "Searched the web", "Subagent", and failures "Tried to edit/read/…".
  - Tool output: "Show full output", "exit {code}", "{n}ms". Diffs: "Copy diff", "Lines not shown", "Diff truncated".
  - Code blocks have **"Copy code"**, "Wrap lines" / "Disable line wrap", and "Split Right" / "Split Down" (open in pane).
  - The turn footer can include a **turn diff** card ("{n} changed files", "Show {n} more", "Partial diff", Hide), opened PRs
    ("Opened {name}" / "Opened {n} pull requests"), and **CI result lines** ("CI green on" / "CI failing on … at …").
  - Hover a finished reply to get **"Fork from this response"**.
- **Task list / plan**: title "Tasks", progress "{c} of {n} tasks completed", items "Pending / In progress / Completed", "Full task list".
- **Subagents**: rows with state headings Working / Idle / Completed / Failed / Stopped / "Status unavailable". Click opens the subagent view
  ("Prompt from main agent", "Back to main agent"; Escape returns).
- **Background-task strip**: "Open {agent}". Notices: "{agent} denied permission. View details.", safety-review notices, "Copy error", Dismiss.
- **Approval / permission card** (structured `approval` prompt with tool + summary):
  - Text "Needs access to …". Buttons **Allow** / **Deny**. Optional "Reason" field ("Reason, sent as a message").
  - Claude countdown: "Claude denies it on its own in {time} if nobody answers." → "Auto-denied by Claude after 2:00".
  - Resolved states: "Allowed by you", "Denied by you", "Allowed in the worker's terminal", "Allowed by coordinator: {reason}".
  - Separate prompt kinds: folder-trust and startup-menu choice lists.
- **Question card** (AskUserQuestion): "{n} questions", "Step {n}", options + "Type your answer". Buttons **Skip**, **Next**, **Submit**,
  Cancel, "Answer in terminal". A number key picks the matching option (docs).
- **Interrupted / limit states**:
  - "Continue" ("Continue, and the agent first checks whether its last step finished.").
  - Usage-limit actions: "Continue this chat without waiting:" **Continue Now**, **Switch Account**, **Add Account…**,
    "Ref will continue this chat at {time}." / "Don't continue".
- Scroll helpers: **"Jump to latest"**, "New" marker plus the announcement "New messages arrived while you were away", "Load earlier messages".
- **Message rail** ("Your messages") along the edge: one marker per prompt; hover previews it, click jumps to it.
- Empty / sign-in states: "Loading chat", "Sign in to {agent} to start chatting".

### 1.4 Chat composer (`NativeChatComposer`)
- Rich-text (Tiptap/ProseMirror) box. Placeholder **"Ask anything, @ to mention files, / for commands"**. Max 256 KB per message.
- **Pickers inside the text**:
  - `@` opens a file mention ("Loading files...", "No matching files").
  - `/` opens a command and skill menu, with sections **"Commands"** and **"Skills"**. Skill scope tags: Project / Personal / Built-in / Plugin.
    Reference-native commands include /fork, /btw (side chat), /resume ("Open Agent Session History"), /goal, /clear, /compact, /model, /effort, /plan.
    Agent-owned commands pass through to the agent.
- **Attachments**:
  - Paperclip button **"Attach file"**, drag-drop ("Drop to attach to this chat" / "…this message"; subtitle "Files are added to your message as paths the agent can read."), paste.
  - Pills: "Pasted text", "Pasted image", "Image #{n}". Each pill has "Remove attachment" (×) and "View image".
- **Session option pills** (header label "Session options"):
  - **Model**: list with descriptions, e.g. Opus "Best for everyday, complex tasks", Sonnet "Efficient for routine tasks", Haiku "Fastest for quick answers",
    Fable "Most capable for the hardest, longest-running tasks". Filter field "Search models…", plus "More models ({n})".
  - **Effort**: Minimal(Min) · Low · Medium(Med) · High · Extra high(XHigh) · Max · Ultra · Ultracode.
  - **Fast mode** (Speed: Standard / Fast).
  - **Plan** pill ("Exit plan mode"). **Goal** chip (placeholder "Describe your goal, define measurable outcomes for best results"; Pause / Resume / Clear goal).
  - **Permissions** pill: **Ask for approval** ("Asks before edits and commands your settings don't allow") · **Accept edits** ·
    **Approve for me** ("Reviews approval requests for you") · **Full access** ("Never asks; can edit any file and use the network").
    The default for new chats is `nativeChatPermissionMode: 'full-access'`.
  - Overflow button "More chat controls".
- **Workspace chip** in the composer: "Worktree" / "Folder" / "Main checkout" + branch. A branch switcher ("Switch branch: {b}", "Search branches",
  "Create branch {name} from {branch}") is blocked while the agent works.
- **Context meter**: "Context {used} of {window} tokens, {pct}% used". Hover text: "Estimated from the last response."
- **Dictation**: "Start dictation" / "Stop dictation" (Mod+E global).
- **Send / Stop button**: round `size-8 rounded-full`.
  - Idle: default variant with an arrow icon, aria **"Send"**.
  - While a turn runs: secondary variant with a filled square, aria **"Stop the agent"**, then "Stopping…".
  - A small preview button next to it shows the Enter action: **"Queue"** / **"Steer"** / **"Steer queued"**. Hints read "{shortcut} to queue" / "{shortcut} to steer".
- **Keys**:
  - Enter sends (it queues when busy and `nativeChatQueueFollowUps`=true, the default). **Mod+Enter** steers into the running turn.
  - Shift+Enter inserts a newline. Up/Down in an empty draft recall history.
- **Queued messages** (list above the composer, label "Queued messages"):
  - Each card shows its state "Queued" / "Paused". Actions: **Send** ("Send this message now"), **Steer** ("Submit without interrupting the model"),
    Edit message ("Editing message", Save), Delete, "More actions". Reorder by drag or arrow keys.
  - Header: "Clear all". After a failed turn the queue pauses: "Couldn't send — press Send to retry."
- Locked state: "Input is held by another device."

### 1.5 Agent status vocabulary (one model for tabs, cards, palette, notifications)
- **Raw states** (ranked for sorting, `AGENT_LIST_STATUS_RANK`):
  waiting 0 · blocked 1 · permission 2 · failed 3 · unconfirmed 4 · working 5 · monitoring 6 · interrupted 7 · unverifiable 8 · done 9 · idle 10.
- **Workspace activity labels** (`workspace.activity.*`, tooltip on the glyph): Active · Working · "Monitoring background tasks" ·
  **"Needs permission"** · Failed · Interrupted · "Couldn't confirm" · Done · Inactive.
- **Roll-up priority per workspace**: permission > failed > working > monitoring > failed(retained) > unconfirmed > interrupted > done.
- **Glyphs** (`StatusIndicator`, 12 px box):
  - working = animated spinner, colour `--agent-working` (yellow-500).
  - monitoring = icon in `text-agent-working`.
  - permission = attention icon. The question colour is `--agent-question` (orange-500 dark / orange-600 light) **(icon inferred)**.
  - failed = red-500 dot (6 px). interrupted = muted dot. unconfirmed = hollow/dashed glyph.
  - done/active = emerald-500 dot (8 px). Anything else = `bg-neutral-500/40` dot.
- **Sidebar agent summary** (`sidebar.agentSummary.*`): "{n} agents", "All {n} agents working/done/blocked/…",
  mixed "{subject}: 2 working, 1 needs attention", "Hide/Show {n} idle child agents".
  State words: working, waiting, blocked, needs attention, failed, interrupted, done, idle, monitoring, not reporting, unconfirmed.
- **Stale handling**: working/blocked/waiting with no fresh evidence decays to "unverifiable" (live PTY) or idle. Row text shows "no update {34m}".
- **Unread**: the workspace title goes bold plus an unread dot (part 1). The tab gets the amber "Unread agent completion" icon.
  Settings → Chat UI has "Mark new messages when returning to a chat".
- **Desktop notifications**: "Agent task complete" (working→idle), "Agent needs input" (permission/question), "Terminal bell" (off by default).
  They are suppressed when the triggering worktree is visible.
- Optional **prompt-cache timer**: a sidebar countdown after a Claude agent goes idle (Settings "Prompt cache timer", 5 min default, off).

---

## 2. Source Control panel and diff review (right sidebar, git projects; Mod+Shift+G)

- **Header**:
  - Branch picker: "Search branches"; rows show "remote" and "Checked out in {path}"; "Copy branch name". Switching is blocked when dirty:
    "Commit or discard {n} changed files before switching branches.", or while an agent works.
  - Overflow "More source control actions". View as list / **View as tree** (default `list`).
- **Compare bar**: "Comparing against" {base} chip; "Change base ref" / "Refresh branch compare". Lines chip: "{a} lines added, {d} lines deleted",
  with a "Code breakdown" popover (Source / Tests / Generated).
- Filter "Filter files…".
- **Commit area**:
  - Textarea "Commit message". Sparkle button **"Generate commit message with AI"**; while running it shows "Generating commit message. Click to stop.".
    Hints: "Stage at least one file to generate a message.", "Pick an agent in Settings -> Git -> Source Control AI.".
  - **Primary action button** is a split button; its label follows git state:
    **Stage All** → **Commit** ("Commit staged changes"; disabled "Enter a commit message to commit") → **Publish Branch** →
    **Push** / **Pull** / **Sync** / **Force Push** → **Create PR** ("Create {PR|MR}", "Create draft {PR}").
    In-flight labels: "Commit in progress…", "Checking PR status…", "Preparing branch for review…".
  - The chevron menu ("More commit and remote actions") holds **Commit**, **Commit & Sync**, **Fetch** ("Fetch from remote without merging"), and Create PR.
- **Groups** (default order `changes-first`): **Conflicts/Unresolved** → **Changes** → **Staged Changes** → **Committed on Branch**.
  - Group header actions: "Stage all" / "Unstage all" / "Discard all".
  - Row hover actions: open diff, **Stage** / **Unstage**, **Discard changes** / **Restore file** / "Delete untracked file".
  - Folder variants: "Stage folder", "Discard folder". The right-click menu adds "View" and "Open in File Explorer".
  - Confirm dialogs: "Discard changes to "{file}"?", "Discard all unstaged changes?", "This cannot be undone." → Cancel / **Discard**.
- **Conflict cards**: "Merge in progress" / "Rebase conflicts" / "Cherry-pick conflicts", with "Abort merge", "Abort rebase", "Review conflicts",
  and **"Resolve Conflicts With AI"**.
- **Failure recovery**: "Commit Failed" / "Push Failed" with **"Fix with AI"** ("AI Fix"), "Customize launch…", and the Agent action dialog
  (Agent, Prompt template, "Save & start agent").
- **Create PR composer**: Title, "Description (optional)", "Base branch" picker, **"Create as draft"**, "Generate {PR} details with AI".
  Stacked PRs: "Stack this PR above #{n}", "Create PR in stack".
- **Git history** sub-panel "Commits": rows open the commit diff. Right-click: Copy commit hash, Copy commit message, **Explain changes**, Open commit in browser.
- **Diff viewer** (opens as an editor tab):
  - Toolbar: **Inline / Side by Side** (default `inline`), "Whitespace On/Off", "Wrap On/Off", Expand All / Collapse All,
    "Show file tree" (Files, Filter diff files, "Viewed files"), "Open All Changes", "Open Branch Diff". Next/previous change: F7 / Shift+F7.
  - **Review notes**: hover a line and click **+** ("Add note for the AI", "Line {n}" / "Lines {a}-{b}", **Add note**). Mod+Shift+A adds a note at the cursor.
    Note cards offer Edit note / Delete note / Save. The "AI notes" area offers Copy / Clear Notes.
  - **"Send notes"** button → menu "Send notes to": existing agents, plus **"New agent"**; scope "This file" / "All unsent notes".
    Result: "Notes sent." Sent notes show "Sent". The keybinding "Send Review Notes to Agent" is unbound by default.
- **Checks panel** (git; "PR Checks" for folder workspaces):
  - PR header + "More PR actions" (merge, close/reopen, "Link another PR", Delete Workspace; stack merge "Queue through #{pr}"), "Refresh".
  - Lists: "Failed jobs", Jobs, Annotations, "Log excerpt" (Copy), "Open check details", "No checks configured".
  - Auto-refresh while open: "Ref will refresh checks while this panel stays open."
  - **Fix With AI** ("Inspect details or start an AI fix pass.").
  - Comments: Timeline / Grouped, Reply, Resolve / Unresolve, "Mark author as bot", **"Queue for agent"** / Queued,
    **"Resolve {n} Comments With AI"**, "Send unresolved {n} comments".
  - Conflict states: "This branch has conflicts that must be resolved", "Resolve Review Conflicts With AI".
  - Empty states: "Checks unavailable", "Select a workspace to view checks".

---

## 3. Right sidebar panels (main controls)

- **Activity bar**: position **Top** (default) or **Side** ("Activity Bar Position"). Overflow "More sidebar tabs". Toggle with **Mod+L**.
- **Explorer** (Mod+Shift+E):
  - Toolbar: Search file contents, Refresh Explorer, Collapse All, "More Explorer Actions" (Show Dotfiles, Show Git Ignored Files).
  - Mode switch "Names" / "Contents" (Mod+Shift+F opens Search: Match Case, Match Whole Word, Use Regular Expression, files to include/exclude).
  - Right-click on empty space: New File / New Folder. Row menu includes "Open in Terminal" and Copy path. Undo/redo of file ops: Mod+Z / Ctrl+Y.
- **Agents** = AI vault, i.e. session history ("Agent Session History"):
  - Search with scope (this workspace/project vs All) and sort **Most relevant / Newest**. Full-text search needs consent: "Enable full-text search?" → Enable.
  - Row details: First prompt / Recent prompt (Copy), "Latest turns", Session ID, Log path, Created, Last updated, Account.
  - Row actions: **Resume in New Chat**, **Resume in New Terminal**, Resume in New Tab, Continue in CLI, **Hand Off to Another Agent**,
    Jump to Original Pane / Worktree / Folder, Copy Resume Command, Open/Reveal Log, Copy Session ID, Delete. Rows can be dragged ("Drag to resume in a new tab").
- **Ports** (SSH/remote workspaces; status-bar segment everywhere):
  - Groups: Active Workspace / Other Workspaces / External / Forwarded. Columns: Port, Process, PID, Address, Kind (e.g. "dev-server").
  - Row actions: Open in Browser, Copy Address, Stop Process, Show Details.
  - **Forward a Port** dialog: Remote Host, Remote Port, Local Port ("Same as remote"), "Label (optional)", Bind. "Refresh Ports".
- **Source Control / Checks**: see §2.

---

## 4. Jump palette (Mod+K) and Quick Open (Mod+P)

- **Jump palette** (`WorktreeJumpPalette`, keybinding "Switch worktree"):
  - Title "Jump to…". Placeholder **"Search chats, terminals, workspaces, tasks, settings, and actions..."**.
  - Result groups, in order **(order partly inferred)**: **Current Worktree / Current Tab**, **Recent Chats & Terminals** (session age "<1m"),
    **Open Tabs**, **Recent Workspaces** / **Workspaces**, **Projects & Groups**, **Tasks** ("Create workspace"), **Actions & Settings**.
  - Badges: Settings, Project, Repo group, Action, Website, primary, "SSH remote", "SSH disconnected".
    Match labels: PR, MR, Issue, Task, Comment, Port, Automation.
  - Typing a new name offers **Create worktree "{name}"**. Pasting a Linear/GitHub URL offers "Create worktree from {source}".
    Typing a URL offers "Go to {site}" / "Open in a new browser tab".
  - Quick actions: Create Worktree, Delete Worktree, New Terminal Tab, New Browser Tab (+ "in Right Split"), New Markdown File,
    Add Quick Command, Split Chat Right / Split Chat Down, plugin commands.
  - Filter (Tab key): "Filter results" → Hosts / Projects chips ("Scoped to", "Clear all").
  - Footer keycaps: ↑↓ **Move**, Enter **Open**, Esc **Close**.
  - Empty states: "Type to search worktrees, settings, tabs, and actions.", "No results match your search" + "Try a worktree, project, setting, action, tab title, agent prompt, URL, PR, or port."
- **Quick Open** (Mod+P, "Go to File"): placeholder **"Go to file..."**. Shows recent files first. Footer: Move / Enter Open / Esc Close.
  States: "Loading files...", "No matching files.". On remote hosts without ripgrep it offers "Copy install command".

---

## 5. Status bar

- Container: `flex items-center h-6 min-h-[24px] px-3 gap-4 border-t border-border bg-[var(--bg-titlebar,var(--card))] text-xs select-none`.
  It is 24 px tall and spans the full width under the sidebars.
- **Left: usage cluster** (`status-bar-usage-cluster`, flex-1).
  - One chip per tracked provider, in default order Claude, Codex, Gemini, Antigravity, OpenCode Go, Kimi, MiniMax, Grok, Cursor, ZCode, Muse.
  - Chip shows the provider icon and its % (default **"% used"**; Appearance can switch to "% remaining"). Mode **Compact** (default) shows one headline metric;
    **Detailed** shows mini bars and window labels (`5h`, `wk`, `1h`).
  - Urgent chips (>80% per docs) are marked. Overflow providers collapse into "+N".
  - Click opens the **Usage** popover (360 px). Header refresh ("Refresh usage data" / "Refresh rate limits"). Toggle Compact ("Condensed usage: one summary per provider") /
    Detailed. Per-provider rows show plan, soonest reset, and per-window bars.
  - Row states: "Loading usage…", "not signed in", "Usage unavailable", "No usage data".
  - Footer: "Usage details & history", **Manage Accounts…**. Claude and Codex rows open an account switcher ("Claude Account", "Codex Account", "Sign in").
  - Codex extra: "Reset now" ("Reset Codex limits?").
  - With no account the chip is replaced by a CTA "Agent usage limits" — "Connect your AI provider accounts…" → **Connect an account** / "Hide from status bar".
- **Right: segment row** (`flex w-max items-center gap-3`), in code order:
  1. **Plugins** segment.
  2. Remote-server updates ("Updating {a}/{b}").
  3. **Keep awake** (Caffeinate), labelled "{title}, {status}" Active/Inactive. Modes: On "Keep this computer awake continuously" /
     Auto "Stay awake while an agent is working" / Off "Allow normal system sleep behavior". Setting `keepComputerAwakeWhileAgentsRun` defaults to false.
  4. Skill updates ("Updating skills", "Skills need attention").
  5. **Chats to resume** ("{n} chats to resume"; tooltip "Open interrupted chats available to resume"), one per host.
  6. **App update** ("Ref v{x} downloading… {p}%", "Update ready", "Update failed").
  7. **Pet** (experimental, off).
  8. **Resource Manager**: CPU / memory / sessions / workspace disk.
     - Popover rows: Ref → repo → workspace → sessions, with "Kill session", "Restart", "Resume workspace", "Delete workspace", "Clean up workspaces".
     - Contains the **Space** panel (Beta): "Scan" workspace sizes. Its manager page shows Name/Size/State columns, "Show only deletable workspaces",
       keep-reasons ("Keep: main", "Keep: unsaved edits", "Keep: active", "Keep: changed files"), and "Delete selected".
  9. **Ports** ("{n} workspace · {m} external"; rows Open in Browser / Stop Process / Go to Worktree).
  10. **Remote Hosts / SSH** ("Remote host connection status"; Connect / Disconnect / "Manage Remote Hosts…"). Only shown when hosts exist.
  11. Floating Workspace button ("Show / Minimize Floating Workspace", Mod+Alt+A).
- **Right-click on the bar** opens a checkbox menu: one "{Provider} Usage" item per provider, then Remote Hosts, Resource Manager, Ports (each with an icon).
  The same toggles live in Settings → Appearance → Status bar.
- There is no global "agents working" count in the status bar. Agent activity lives on cards, tabs and the palette
  **(inferred from the segment list)**.

---

## 6. Settings (full-page view; "Back to app", "Search settings" Mod+F)

- **Sidebar groups and pages**, in order:
  - **AI Capabilities**: Agents · AI Provider Accounts ("Optional") · Orchestration · Linear (if connected) · Computer Use · Voice.
  - **Set Up**: Ref Account · Onboarding checklist · General · Workspace Cleanup · Integrations · Mobile.
  - **Workflows**: Automations · Artifacts · Share Skills · Agent Session Search · Git & Source Control · Task Sources · Terminal · Quick Commands · Browser ·
    Mobile Emulator · Floating Workspace.
  - **Interface**: Appearance · Chat UI · Input & Editing · Notifications · Shortcuts · Stats & Usage.
  - **Remote Hosts**: SSH Hosts · Remote Ref Servers.
  - **Privacy & Security**: macOS Permissions · Privacy & Telemetry.
  - **Advanced**. **Experimental** (+ Plugins).
  - Then **Projects** (per-repo pages; "No projects added yet.").
- **Agents**:
  - Installed list with "detected" and Install for missing ones. Refresh ("Re-read your shell PATH and re-detect installed agents"). **Set as default**.
  - Per agent: Command, Arguments, Environment, Docs.
  - "Open agents as" Chat/Terminal.
  - **Permissions** for all agents: Approve for me / Full access (default `full-access`) / "Agents' own settings", with per-agent overrides.
  - Codex server isolation. Agent awake.
- **Chat UI**: "Use Chat UI by default", "Default launch mode per agent", "Permissions for new chats", **Chat names** ("Name chats automatically").
  - Behavior: **Queue follow-ups** (on), **Stop idle agents after** (30 min; 15/30/60/120/240/480/1440/Never), Continue chats automatically when a usage limit resets (off),
    Inline visuals, Link previews, Opened pull requests, Turn diffs, CI result lines, Turn activity, Scroll to latest when sending, Mark new messages when returning.
  - Appearance: Text size, Code text size, Font family ("Same as IDE font"), Contrast (Softer…Sharper), Width (Comfortable/Wide/Full), "Match terminal interface".
- **General → Workspaces**: Workspace directory, **Nest workspaces** (on), Default project runtime, Open in apps, Tab order, Auto save, Preview tabs, Confirmations,
  Command line (Ref CLI), Agent skill, About / "Check for updates".
- **Git & Source Control**: branch prefix (git-username / custom / none), auto-rename branch from work (on), base refs, **Source Control AI**
  (commit-message agent + model + custom prompt; recipes "Save as default for all repositories").
- **Notifications**: "Enable notifications" (on), Agent task complete (on), Agent needs input (on), Terminal bell (off), Suppress while focused (on),
  "Notify about hidden workspaces" (off).
  - Notification sound: System Default · Sonar · Clack · Thump · Blop · Blip · Ding · Two Tone · Bong · Beep, or a custom file. Volume 100. "Send test notification".
- **SSH Hosts**: "Add SSH target" form (Label, "Host or alias *", Port, Username, Identity file, Jump Host, Proxy Command,
  "Reuse SSH connection for faster setup"), "Import from SSH config", "Test connection".
  **Remote Ref Servers**: pair another reference-app runtime ("Its sessions keep running there when this computer sleeps").
- **Appearance**:
  - **Theme** System (default) / Light / Dark, Editor theme (light/dark, "Same as app theme"), **Language**, UI zoom, IDE font, App icon.
  - Window & sidebar: "Titlebar app name" ("Show Ref in the titlebar."), "Minimize to tray on close", Sidebar tint, Workspace card layout,
    Show tasks / automations / Ref Mobile buttons.
  - Status bar toggles per item. Usage % used/remaining.
- **Shortcuts**: a searchable list grouped as Global · Tabs · Tab Navigation · Quick Commands · Browser · Editors · File Explorer · Settings · Terminal Panes · Chat.
  Rebindable, plus a keybindings file. Key defaults (Win): Mod+K palette, Mod+P file, Mod+N create, Mod+B / Mod+L sidebars, Mod+Shift+E/F/G Explorer/Search/SC,
  Mod+T terminal, Mod+W close, Mod+Shift+T reopen, Ctrl+Tab recent tab, Alt+1…9 tab N, Mod+1 workspace N, Mod+Shift+↑/↓ prev/next worktree,
  Mod+Alt+←/→ worktree history, Mod+E dictation, Mod+Shift+J chat↔terminal, Mod+Shift+Backspace delete workspace, Mod+=/−/0 zoom.
- **Experimental**: **Agent sleep**, Pet, Activity, Terminal attention, New worktree card style, Ephemeral VMs, Connectors, WSL hosts, Orchestration panel
  (all off).

---

## 7. Sleep / hibernation and usage tracking (what the user sees)

- **Workspace sleep (manual)**: card context menu **Sleep** / "With Descendants ({n})". Confirm dialog "Sleep Workspace" → **Sleep**.
  - The card shows the status "**Sleeping**". The sidebar filter offers "Hide sleeping" (+ "Except default branch"); the keybinding "Toggle Sleeping Workspaces" is unbound.
  - Panes show "Sleeping — click to resume". Opening the workspace wakes it and relaunches agents with their resume flags.
  - Errors: "Failed to sleep workspace".
- **Agent sleep (automatic, Experimental, off)**: setting "Agent sleep" + **"Sleep after"** (default 30 min; docs say 1 min–24 h).
  - It stops idle *completed background* agent terminals and resumes them when opened.
  - The public docs call it "Hibernate after"; the shipped UI says **Sleep**.
- **Chat idle stop** (separate, on by default): Chat UI agents stop after 30 idle minutes.
  - After a restart, the status-bar segment "{n} chats to resume" shows. Its tooltips are "Restoring interrupted chats and asking them to carry on…" and "Chats Ref resumed after the restart."
    The setting `nativeChatResumeWorkOnRestart` is on.
- **VM workspaces**: "Suspend VM" / "Resume VM", hint "Asleep to save cost. Opening the workspace wakes it."
- **Usage tracking**: see §5. Also:
  - Settings → Stats & Usage has per-provider panes (Claude/Codex/OpenCode token and cost, daily charts, "Share usage").
  - The chat composer has a context meter and `/usage` ("Codex usage"; account used by this chat; reset-credit).
  - On usage limits, chats offer Continue Now / Switch Account / auto-continue at reset.

---

## 8. Window chrome

- **Title bar** (`.titlebar`): 36 px, `bg-titlebar`, bottom border, draggable. Left to right:
  1. macOS traffic-light pad.
  2. **Reference-app logo** button (aria "Application menu"; on Windows it is the app menu) **(Windows behaviour inferred)**.
  3. App name **"Ref"** (right-click "Hide App Name"; setting `showTitlebarAppName` on).
  4. **Toggle sidebar** button.
  5. **Go back** / **Go forward** (worktree history).
  6. Workspace header region (`border-l px-3`, name/branch) and the tab strip (`titlebar-tabs`, "Collapse pane").
  7. **Toggle right sidebar** at the far right.
  - Native window controls on Windows/Linux are **(inferred: OS title-bar overlay)**.
- **Theme**: System (default) / Light / Dark, plus plugin themes; a separate editor theme. Terminal themes: "Ghostty Default Style Dark" / "Builtin Tango Light".
  Optional window blur, "reduce visual effects", left-sidebar tint.
- **Language (i18n)**: **yes**. Settings → Appearance → **Language**: System (default), English, 中文（简体）, 繁體中文（台灣）, 한국어, 日本語,
  Español, Français, Português (Brasil), Русский, Türkçe, Deutsch. That is 11 built-in locales, plus plugin locales `plugin:<id>/<lang>`.
  - **No Vietnamese.**
  - The onboarding language switcher appears only when the detected locale is not plain supported English.
