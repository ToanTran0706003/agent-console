# Reference-app desktop UI spec (for a 1:1 HTML mockup)

> Naming: `Ref`, `REF_` and `ref` stand for the reference app's own name wherever it is part of its identifiers, commands, paths or quoted UI copy. The prose says "the reference app".

Source: installed renderer bundle `resources/app.asar.unpacked/out/renderer/assets/App-CvjMampp.js`
(+ chunks `use-worktree-card-secondary-details-DVvnDDIf.js`, `AgentLaunchPicker-CP0nmcme.js`,
`screen-submit-shortcut-kD0yzsbm.js`, `WorkspacePaneOverlayLayers-C2PKh0nM.js`) and
`out/shared/*.js` (names, keybindings, defaults). Read on 16/11/2026.
Anything not read directly from code is marked **(inferred)**. UI kit is shadcn/Radix + Tailwind + lucide icons.

---

## 1. New workspace composer

### 1.1 How it opens
- It is a **modal dialog** (Radix Dialog), store key `activeModal === 'new-workspace-composer'`.
- `DialogContent` classes: `flex max-h-[calc(100vh-2rem)] flex-col overflow-hidden sm:max-w-lg` (512 px wide).
- Header: title `text-base font-semibold`, header gap `gap-1`. Title text:
  - Git project: **"Create worktree"**
  - Non-git folder project: **"Create workspace"**
  - Project group target: **"Create Folder Workspace"**
  - sr-only description: "Choose the project and workspace name. Select an agent if you want to start one."
- Body: scrollable `-mx-2 flex-1 overflow-y-auto px-2 pb-1`; fields stack `space-y-4 pt-3`. Footer is outside the scroll (`shrink-0`).
- Triggers (all call `openModal('new-workspace-composer', …)`):
  - Keyboard **Mod+N** and **Mod+Shift+N** (Mod = Ctrl on Windows/Linux, ⌘ on macOS), keybinding id `workspace.create`, title "Create worktree". Also the app menu item (`onOpenNewWorkspace`).
  - Sidebar header **+** icon button (tooltip "New workspace" + shortcut text, `ghost`, `icon-xs`, icon `size-3.5`).
  - Project header hover **+** ("Create workspace for {name}" / "Create new worktree for {name}") → preselects that project.
  - Context menu "Parent & Children → New Child Worktree..." → preselects project + parent.
  - Workspace board column "create" → preselects workspace status.
  - From Tasks page with an open Linear issue → prefilled name + linked issue.
- Close: Escape / outside click (Radix default). Escape is swallowed while editing a sparse preset.

### 1.2 Field order (top → bottom)
All labels: `text-xs font-medium text-muted-foreground`. Inputs: `h-9 rounded-md border border-input px-3 text-sm shadow-xs`, focus `ring-[3px] ring-ring/50`.

**Row 1 – Project / Run on** (`<fieldset>`; `grid gap-3`, becomes `grid-cols-2` only when a Run-on picker is needed)
- Left column: label row `flex h-5 items-center justify-between`:
  - Label **"Project"**.
  - Right: ghost icon button `size-5 rounded-sm` (plus icon `size-3`), aria/tooltip **"Add project"** (tooltip side top). Opens Add-project menu/dialog.
  - Below: project combobox, trigger `h-9 w-full text-sm`, placeholder **"Choose project"**. Options list projects and project groups (with repo icon/color).
  - Helper under it (`text-[11px]`): error in `text-destructive`, or if no projects: "Add a project before creating a workspace."
- Right column (only if hosts/recipes exist): label **"Run on"**, combobox placeholder **"Choose target"**, browse button aria "Browse run targets"; list label "Run targets"; empty: "No run targets are ready for this project.". Menu extras: "Add host" submenu → "Add SSH host" ("Use an existing machine over SSH"), "Add Remote Ref Server" ("Pair another Ref runtime"); per-host "Connect"/"Connecting…"; "Set project location" / "Set project location on {host}" (tooltip "Choose a folder or clone this project onto {host}."); optional "Per-Workspace Environment" recipes ("Provision an on-demand environment from a recipe"; tags "destroy configured" / "destroy disabled" / "no destroy").
- If the chosen project is SSH and not connected: status box `rounded-md border border-border/70 bg-muted/35 px-3 py-2`: title "Connect {name}", subtitle = SSH status ("SSH not connected", "Connecting SSH...", "SSH authentication failed", "Preparing SSH connection...", "Connected", "Reconnecting SSH...", …), outline `xs` button "Connect"/"Reconnect"/"Connecting".

**Row 2 – Smart name field ("Create From")**
- Label row `flex items-center justify-between gap-2`:
  - Left label: **"Create From"** (git project) or **"Workspace name"** (folder project), followed by **"[Optional]"** in `text-muted-foreground/70`.
  - Right (git projects, when not a PR/MR/branch source): compact **"Branch from"** chip: `inline-flex h-6 max-w-44 items-center gap-1 rounded-md border border-border bg-muted/30 px-1.5 text-[11px] text-muted-foreground`, contents = git-branch icon `size-3` + branch name `font-mono truncate` + chevron `size-3 opacity-60`. Shows the base ref (e.g. `origin/main`); default text when unknown "Project default".
    - Popover (`min-w-[18rem]`): search input placeholder **"Search repo branches..."**; loading "Searching branches..."; empty "No branches found."; first row "{branch} (default)" (or "Project default"); right-click/submenu on a row: **"Set as default"** / "Current default" (disabled).
- Mode tabs (hidden for non-git folders): underline tab strip `flex items-center gap-2 overflow-x-auto border-b border-border/40`, each tab = icon `size-3.5` + label. Order (only available ones shown):
  **Smart · GitHub · Linear · Jira · GitLab · Branch · Name** (GitHub/Branch hidden if repo sources disabled; Linear only if connected; Jira only if connected; GitLab only if `glab` available; Name only when typed-text mode enabled).
  - GitHub/GitLab filter chips: "Open", "Merged", "Closed", "All".
- Input (`relative`, opens a Command popover below while typing in non-Name modes). Placeholder by mode:
  - Smart: "Type a name, #1234, branch, GitHub/GitLab, Linear, or Jira URL" (variants drop "branch"/"Linear" when unavailable; repo-sources-disabled: "Type a workspace name" or "Type a name, Linear URL, or Jira URL").
  - GitHub "Search GitHub PRs and issues"; GitLab "Search GitLab MRs and issues"; Branch "Search branches"; Linear "Search Linear issues"; Jira "Search Jira issues or paste an issue URL"; Name "Workspace name"; disabled: "Connect this project first".
  - Empty hints in popover: "Start typing to create a name or find a source.", "Start typing to search GitHub PRs and issues.", "No matching branches.", etc.
  - Popover rows include **"Use "{name}" as workspace name"** and **"Create new branch {name}"** (name in `font-mono text-2xs`).
  - `:shortcode` opens an emoji suggestion menu (heading "Emoji").
- When a source (PR/issue/branch) is selected the input turns into a chip `flex h-9 rounded-md border bg-background px-2.5`: title `font-medium truncate` + icon buttons `size-6` "Open in browser" and "Clear selected source" (×).
- Optional notices under it: fork push warning (`text-[11px] text-yellow-600`), "Switch project?" confirm (buttons "Cancel", "Keep {name}", "Switch to {name}", "Add project...").
- When the picked branch already exists: radio group **"Branch for this worktree"**: "New branch" ("Create a new local branch"; sub-field "New branch name", placeholder "Automatic name") / "Existing branch" ("New commits go on this branch.").

**Row 3 – Agent**
- Label row: **"Agent [Optional]"** + gear icon button `size-5` (aria "Open agent settings", tooltip "Configure agents").
- Agent picker: outline button `w-full` = agent icon (14px) + label (`Agent · model · effort`) + chevron `size-3.5`. Empty label **"Blank Terminal"** (= no agent; creates workspace with a plain terminal). Fallback label "Select agent".
- Default = settings `defaultTuiAgent` if detected/enabled (**inferred**: first detected agent otherwise).
- Dropdown (`min-w-64` or trigger width): search "Search agents…", rows per detected agent (+ model submenus, "Search {agent} models…", "More models ({n})"), a "Blank Terminal" row, per-agent **"Set as default"** / "Current default", footer item "Agent settings…" (opens Agents dialog "Manage AI agents, set a default, and customize commands.").
- Keys on trigger: **Enter → submits (Create)**; typing any printable char opens the menu pre-filtered.

**Row 4 – "Advanced" toggle**
- Ghost `sm` button `-ml-2 text-xs`: "Advanced" + chevron `size-4` (rotates 180° when open). Collapsed by default.

**Row 5 – Advanced section** (animated `grid-rows-[0fr]→[1fr]`, inner `space-y-4 px-1 pt-1 pb-3`), order:
1. **"Name"** text input, placeholder "Workspace name" — only when a source (PR/issue/branch) is selected (lets you rename).
2. **"Branch name"** input, placeholder **"feature/my-branch"** — git projects, when not reusing an existing branch and no non-branch source picked. Empty = automatic.
3. **"Parent worktree"** combobox (default "No parent"; search "Search workspaces..."; rows = name + `host · project · branch` in `text-[11px]`); help `text-[11px]`: "Nests this workspace under another in the sidebar. Does not change the base branch."
4. **"Note"** textarea, placeholder **"Write a note"**, `rows=1`, auto-grows (`[field-sizing:content] max-h-40`).
5. Setup block (when the repo has setup config): header "Setup script" / "Default tab commands" / "Setup and default tab commands" + source chip (`font-mono text-[10px] rounded border`): the name of the repo config file | "local settings" | that file name + "local".
   - Normal: bordered box `rounded-md border border-border/60 bg-muted/25`, row `p-3` "Run setup command" (or "Run default tab commands"/…) with a switch; optional row "Wait for setup to complete before starting agent".
   - When the project requires an explicit choice: text "Run setup now?" with buttons **"Run setup now"** / **"Skip for now"** (or "Run commands now" / "Skip commands"). Loading: "Checking setup configuration...". Hint: "Choose whether to run setup before creating this workspace."
6. **"Sparse checkout"** preset picker; disabled hint "Only available for local Git projects."

**Footer**
- Error box (if any): `rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive`.
- Row `flex items-center gap-3 justify-end` (or `justify-between` when "Create more" switch shown on the left: switch + "Create more").
- Primary button: default variant, `size=sm`, `text-xs`, contents = spinner (while creating) + **"Create"** + kbd chip `ml-1 rounded border border-white/20 px-1.5 py-0.5 text-[10px]` showing **"Ctrl" + ↵ icon** (Windows/Linux) or **"⌘" + ↵** (macOS) (↵ icon identity **inferred**: CornerDownLeft).

### 1.3 Keyboard
- **Mod+Enter** anywhere inside the composer = Create (Ctrl+Enter on Win/Linux; ⌘+Enter on mac; ignored with Alt/Shift; ignored while IME composing, while disabled, or while editing a sparse preset).
- Enter in the name input (no popover item active) → moves focus to the agent picker. Enter in the agent picker trigger → Create.
- In source popover: ArrowUp/Down, Enter selects, Tab/Shift+Tab, Escape closes popover; Backspace/Delete on a selected-source chip clears it.
- Escape closes the dialog.

### 1.4 What disables "Create"
`disabled = !seedName || sourceIntentBlocksCreate || creating || selectedRepoRequiresConnection || selectedTargetNeedsVisibleHost || sparseError != null` **or** the agent picker selection is not ready (agent catalog still loading). Project-group target uses its own `folderCreateDisabled`. Whole card is also inert while a sparse preset is being edited. **(inferred)**: no project selected ⇒ disabled.

### 1.5 Empty name → marine-creature name; branch derivation
- Optional name. Seed name resolution (`client-environment-info` chunk):
  `explicit name` → `pr-<N>` (linked PR) → `issue-<N>` (linked issue) → slug of the agent prompt → **random marine creature** → `"workspace"`.
- Creature pool: `out/shared/marine-creature-names-primary.js` + `-secondary.js` (276 + 276 = 552 names). Picked at random from names not already used by an existing worktree directory basename or a "retired" (deleted) name; lowercased. When all are used, tier suffixes: `nautilus-2`, `nautilus-3`, …
- Sample names (as stored; used lowercase): Nautilus, Seahorse, Starfish, Coral, Narwhal, Jellyfish, Octopus, Manta, Dolphin, Manatee, Cuttlefish, Anemone, Urchin, Triton, Nudibranch, Coelacanth, Oarfish, Beluga, Dugong, Porpoise, Stingray, Hammerhead, Wobbegong, Axolotl, Otter, Lionfish, Clownfish, Pufferfish, Tuna, Mackerel.
- The creature is **not shown** as a placeholder (inferred from placeholders read above); it simply becomes the workspace name.
- Typed names are slugified for dir/branch: lowercase, `/` and whitespace → `-`, `[^a-z0-9._-]` → `-`, collapse `-`, trim, max 48 chars.
- Branch = `<prefix>/<name>` where prefix setting `branchPrefix` defaults to **'git-username'** (options `custom`, `none`) → e.g. `jdoe/narwhal`. A trailing `.lock` becomes `-lock`. The Advanced "Branch name" field overrides it.
- Creature-named branches are **auto-renamed later from the agent's first message** (≤4 words kebab-case); failure shows a red chip "rename failed" on the card and dialog "Branch auto-name failed".

---

## 2. Left sidebar

Default width 280 px. Background token `worktree-sidebar`; texts use `worktree-sidebar-foreground/*`.

### 2.1 Nav block (`SidebarNav`) – `flex flex-col gap-0.5 px-2 pt-2 pb-1`
Items are buttons `flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-[13px] font-medium tracking-tight`, icon `size-4`. Order:
1. **Search** – filled pill `bg-worktree-sidebar-foreground/5 text-…/60`, aria "Search worktrees and browser tabs"; keycaps appear on hover (`text-[9px]`). Opens the worktree palette (Mod+K "Switch worktree").
2. "Onboarding checklist" (only during onboarding; progress ring; hover "Hide from sidebar").
3. **Tasks** – hover reveals right-side icon buttons "Open GitHub tasks", "Open GitLab tasks", "Open Linear tasks", "Open Jira tasks".
4. **Artifacts**  5. **Skills**  6. **Automations**  7. **Ref Mobile** with pill badge "New" (`rounded-full bg-primary px-1.5 text-[10px] font-semibold`).
Each optional item has right-click "Hide from sidebar".

### 2.2 Header row – `group/sidebar-header mt-2 flex h-8 items-center justify-between gap-1.5 px-2`
- Left: section label **"Workspaces"** (`pl-2 text-xs font-semibold text-muted-foreground/80`); "Projects" in the Agents view.
- Right (`flex items-center gap-1`, ghost `icon-xs` buttons, icons `size-3.5`): **Workspace options** (⋯/sliders), **Add project**, **New workspace (+)** (tooltip "New workspace  Ctrl+N").
- **(inferred position)** Filter button "Filter workspaces" with count bubble (`absolute -top-0.5 -right-0.5 h-3 min-w-3 rounded-full bg-primary text-[9px]`), tooltip "Edit filters ({n} active)".

### 2.3 Filter popover (`SidebarFilter`)
"Search projects..." / "Projects" multi-select (+ "Select all", "Clear", "No projects match", "Add project"), host filter ("All hosts", "SSH"), toggles: "Hide sleeping" (+ sub "Except default branch"), "Hide default branch", "Hide automation-created", "Hide CLI-created", "Hide other-client workspaces", "Hide detached HEAD"; footer "Reset filters". Empty list state: "No workspaces found" + "Clear Filters".

### 2.4 Workspace options menu (`SidebarWorkspaceOptionsMenu`, popover `w-72`)
- **Group by**: None · Status · PR · Project (default **Project**, `groupBy:'repo'`).
- **Sort by**: Name · Agent Activity ("Agents that need attention, then most recent activity.") · Recent ("Most recent workspace activity", default) · Manual ("Drag workspaces to arrange them within each group.").
- **Project order**: Manual (default, "Drag projects to arrange them") · Recent.
- **Card layout**: Detailed (default) · Compact.  **Agent activity layout**: Compact (default) · Full list.
- **Show properties** (checkbox list): GitHub ticket, Linear issue, Jira issue, PR/MR link, Automation, Ref CLI, Notes, Ports, Agent activity/statuses, Host, Branch name ("Branch / folder path"). Defaults on: status, unread, issue, linear-issue, jira-issue, pr, automation, cli, comment(notes), ports, inline-agents, host.
- **Hosts**: All hosts ("Show every host"), per-host checkboxes ("Configured SSH", "Project SSH", "Project server").

### 2.5 Host section header (only with remote hosts)
Sticky row; ⋯ menu "Host actions for {host}": status line ("{host} is reachable" / "Connection failed" / "Update server required" / "Update client required"), then **Re-pair…**, **Rename…**, **Disconnect**, **Check connection**, **Manage host…**, **Remove host…**. Host badges: "Setup failed", "Resume failed", "Suspended", "Waking", "Provisioning", "Update required", "Disconnected".

### 2.6 Project group header (one per project when Group by = Project)
- Row `group relative flex h-7 w-full items-center gap-1.5 pr-2`, padding-left 10 px (indented for nested project groups); sticky while scrolling; draggable (cursor-grab).
- Left: project icon/color square `size-4 rounded-[4px]` (repo icon `size-3.5`) · name `text-[13px] font-semibold leading-4 truncate` · optional host context badge · upstream/path-status badges.
- Right actions (hover-revealed, row reserves `can-hover:pr-18`), each `size-5 rounded-md text-muted-foreground hover:bg-accent/70`:
  1. Collapse chevron `size-3.5` (rotated −90° when collapsed). Clicking the row/Enter/Space also toggles.
  2. **⋯ "Project actions for {name}"** → Project Settings · Change Project Icon · (separator) · New group from project / Move to group ▸ / Remove from group · (separator) · Hide non-reference worktrees / Show hidden worktrees · (separator) · **Remove Project** (destructive). Order within groups partly **(inferred)**.
  3. **+ "Create workspace for {name}"** (git: "Create new worktree for {name}"; disabled `opacity-60` with "Reconnect SSH target before creating workspaces" when SSH down).
- Project-group (folder of repos) header ⋯: "Rename group", "Refresh", "Delete group" (+ "Create workspace for {group}").

### 2.7 Worktree card (row)
Container: `relative flex cursor-pointer flex-col pr-1.5 ml-1 overflow-hidden rounded-lg border border-transparent`, padding `py-2` when single-line else `pt-1.25 pb-1.5`; hover class `worktree-sidebar-card-hover`; active = accent bg; multi-select ring `ring-1 ring-worktree-sidebar-ring/35`; deleting `opacity-50 grayscale` with centered pill overlay "Deleting…" (`rounded-full px-3 py-1 text-[11px]`); disconnected host `opacity-60`. Double-click title = inline rename.

Layout (declarative template `Ake`, classic/detailed style):
- Root: `Row(gap xs)` = **StatusLane** (left column) + **Stack** (rest).
- **StatusLane** (when property `status`): workspace status/agent activity glyph and unread dot; click toggles unread ("Mark unread") **(details inferred)**. Also hosts CI/review check summary.
- **Line 1 (identity row)**: [SSH icon if SSH host] [runtime host mark] [repo chip, only in "compact/new" styles or pinned] **Title** · [red "rename failed" chip] · ["primary" badge `h-[16px] px-1.5 text-[10px] rounded border-foreground/20 bg-foreground/[0.06]` on the main worktree] · ["sparse" amber badge] · right-aligned indicators (in non-classic styles) · [header actions: ★ primary star in compact, × "Delete workspace" quick action].
  - Title: `text-[13px] leading-5 truncate`; **unread ⇒ `font-semibold text-foreground`**; read ⇒ `font-normal text-foreground` (new style: `text-foreground/80`). sr-only prefix "Unread:".
- **Line 2 (meta row, not in Compact)**: [project badge (classic)] [host badge e.g. "Project on {host}"] **branch name** (`text-[11px] text-muted-foreground leading-none`, mono-ish) or folder path or detached HEAD · conflict badge (cherry-pick) · cache countdown timer · right-aligned **Indicators** (classic style).
  - Indicators = linked issue chip "Linked issue #{n}", "Linked {provider} #{n}" (PR/MR with state badge "State: Open/Draft/Merged/Closed"), "Linked Linear {KEY}", Jira, notes icon ("Workspace notes"), automation/CLI provenance, live ports. Hover card "Workspace metadata" shows details with "Edit issue", "Edit notes", "Open in Ref", "More {provider} actions".
- Optional extra rows: remote branch conflict warning ("{remote}/{branch} already exists."), delete-failed notice, Linear setup prompt (active card only), **inline agent rows** ("Agents" list; compact rows "Expand {agent}"), and **child toggle chip** "{count} children" ("Show {count} child workspaces" / "Hide {count} child workspaces"). Child workspaces render nested below (`space-y-1 mt-3`).
- Pending creation row (`PendingWorktreeRow`): "Creating workspace…" with spinner + "Cancel" ("Cancel worktree creation"); failure "Creation failed".
- Statuses (`workspaceStatuses` defaults, used by Group by Status, board, "Move to Status"): **Todo** (neutral circle) · **In progress** (conductor-progress) · **In review** (conductor-review) · **Done** (conductor-done). Status editor icons: Circle, Dot, Dashed, Progress, Review, Done, Paused, Blocked, Waiting, Flag, Alert, Timer, Play; colors: Neutral, Zinc, Blue, Sky, Emerald, Amber, Rose, Violet. Sidebar group headers when grouped: "Pinned", "In progress", "In review", "Done", "Closed", "All".

### 2.8 Worktree context menu (right-click card; `min-w-52`, icons `size-3.5`)
Single-workspace order (as assembled in code):
1. ("Start {distro}" + separator — only when its WSL distro is stopped)
2. **Sleep** (submenu when descendants: "This Workspace" / "With Descendants ({n})"; VM workspaces: "Suspend VM"/"Resume VM")
3. **Mark Read** / **Mark Unread**
4. **Delete** (destructive, red; shows shortcut keycap). Variants: "Delete with Descendants…", "Remove Workspace" (folder), "Remove Project from Ref" (primary worktree: preceded by disabled "Delete Worktree" + note "Primary worktree — can't be deleted. Remove the project instead."). "Deleting…" while busy.
5. — separator —
6. **Edit Details…** (dialog: "Display Name" placeholder "Custom display name...", notes "Notes about this worktree...", Save/Cancel)
7. **Pin** / **Unpin**
8. **Move to Status ▸** (list of statuses)
9. — separator —
10. **Open in ▸** (apps; "Customize apps...")
11. **Copy ▸** Path · Worktree Name
12. **Parent & Children ▸** New Child Worktree... · Open Parent Worktree · Remove from Parent (set/change parent)
13. **Project Group ▸** New group from project · Remove from group · — · Move to group ▸ {groups}
14. (Alt-click opens a hidden "Developer ▸ Park terminal" section)
Multi-select: section label "Workspace", "Sleep {count} Workspaces", "Move Statuses To ▸", batch delete, "Remove from Parent".

---

## 3. Main area: tab bar (brief)
- Tabs (sortable): close button "Close tab", double-click rename, context menu: Change Title · Tab Color ▸ (None, Gray, Red, Orange, Yellow, Green, Teal, Blue, Purple, Pink) · Pin Tab/Unpin Tab · Close · Close Others. Left/right scroll arrows "Scroll tabs left/right". Unread agent-completion dot on terminal tabs.
- **"+" New tab** (aria "New tab") opens the create entry / omnibox: placeholder "Search open tabs, history, files, URLs, agents…"; result groups: **Switch to tab**, **Open page**, **Launch agent**, **Search {provider}**, **Open URL**, **Open file**, **Create file**. Keyword aliases: new terminal/shell, new browser/web, new markdown/md, open file, mobile emulator/simulator/iphone/ipad.
- Dropdown items: **New Terminal** (Mod+T; submenu "New Terminal:" PowerShell · CMD Prompt · Git Bash · WSL on Windows) · **New Browser Tab** (Mod+Shift+B) · **New Markdown** · **Open Markdown...** · **New Mobile Emulator** / "Go to Mobile Emulator".
- Quick-launch agent button ("Launch {agent} in a new terminal", "Agent settings…") and Quick commands button ("Run quick command", "Add quick command", search "Search quick commands...").

## 4. Right sidebar (brief)
Toggle Mod+L ("Toggle right sidebar"), default open, width 350, activity bar position Top (or Side). Panels in order: **Explorer** (files + search) · **Agents** (AI vault/session history) · **Attached worktrees** (folder workspaces only) · **PR Checks** (folder only) · **Source Control** (git only) · **Checks** (git only) · **Ports** (SSH only) · plugin panels; overflow "More sidebar tabs".

## 5. Other global shortcuts (defaults)
Mod+K switch worktree palette · Mod+P go to file · Mod+B toggle left sidebar · Mod+Shift+↑/↓ previous/next worktree · Mod+Shift+0 focus worktree list · ⌘+⌥+R rename worktree (mac only) · ⌘+⌥+T new agent tab (mac only).
