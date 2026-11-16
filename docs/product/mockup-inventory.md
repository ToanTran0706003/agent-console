# Agent Console mockup: inventory of interactive controls

Source: `docs/design/mockup.html` as it was before the 16/11 redesign (3,513 lines). Line numbers refer to that version and are approximate now; search by function name instead. Line numbers point to the handler, or to the markup when there is no handler.

- **REAL**: the handler changes state and the UI reacts.
- **PLACEHOLDER**: no handler, or the value is never read. A `tg()` toggle or `sel()` select in Settings still flips or changes natively, but nothing reads it and it resets on the next redraw.
- **PARTIAL**: wired, but only part of what the label promises happens.

All labels below are the English text (`L(vi,en)` / the `I18N` dictionary).

---

## 1. Title bar (markup 1554–1560)

- [Agent Console] (brand + logo): plain text, not clickable (1555) · always · PLACEHOLDER (not a control)
- [Search tickets, sessions, worktrees, messages… / Ctrl K] (`.gsearch`, role=search): a div with no handler. It has a hover style, but **Ctrl K is not bound** anywhere (1556) · always · PLACEHOLDER
- [VI] / [EN] (`#langSw [data-lang]`): `setLang()` undoes or reapplies the DOM translation, saves `ac-lang`, then calls `drawAll()`, redraws an open doc, and updates `aria-pressed` (3480, 3463) · always · REAL
- [Toggle light/dark theme] (`#theme`, moon/sun icon): toggles `body.light` and swaps the icon (3490) · always · REAL
- [minimise / maximise / close] (`.winctl`, 3 SVGs, aria-hidden): no handler (1559) · always · PLACEHOLDER
- [Preview · sample data] (`<details class="preview-note">`): native expand. **Hidden by CSS** (`display:none`, line 949) (1561) · never visible · PLACEHOLDER (hidden)

## 2. Left sidebar `drawRail` (2082–2114)

- [Split view] + red count of sessions needing you (`.nv[data-v=grid]`): `view="grid"`, `drawAll()` (2104) · always · REAL
- Section label "Hosts": static (2090)
- [Host row] ×3: This computer (Windows), WSL2 · Ubuntu, WSL2 · Ubuntu-22.04. Each shows an icon, the name, a count of open sessions and a green or grey dot (`[data-h]`). Clicking toggles `hostSel`: the Projects list narrows to sessions on that host, the header gets "on <host>", and a project's + then pre-selects that host (2108, 2096, 2111). Only hosts whose `state!=="none"` are listed, so Docker and VirtualBox are hidden (2079) · REAL
- [Add host] (`#addHost`): opens Settings › Environments (`view="settings"`, `setSec="envset"`) (2109) · always · REAL
- Section label "Projects" (+ "on <host>" when a host filter is on): static (2094)
- [Project row] (monogram + name + red "N awaiting you" + chevron, `[data-pt]`): sets `proj` and expands or collapses the session list. If the rail is collapsed, it expands the rail and opens that project (2105) · per visible project · REAL
- [⋯ Project options] (`.npmore[data-pm]`): opens the `pMenu` popover (see §2a). Clicking it again closes the menu (2107, 3122). Shows on row hover or focus; hidden in the collapsed rail (CSS 1437–1441) · REAL
- [+ Create new worktree for {project}] (`.npadd[data-pn]`): sets `proj`, passes the host filter into `NS.host`, then calls `openModal()` (2111). Hidden in the collapsed rail (1432) · REAL
- [Session row] (state dot + title; tooltip shows the state, `.ns[data-s]`): `openSess(id)` (2106). Listed only while the project is expanded. Finished sessions are hidden unless "Show finished" is on, and the host filter applies · REAL
- "No sessions" (`.nsempty`): static, shown when an expanded project has no sessions (2098)
- [Add project] (`#addProj`): `openAddProj()` (2112) · always · REAL
- [Show N hidden projects] (`#showHidden`): `hiddenProj.clear()` (2110) · only when projects are hidden and the rail is expanded · REAL
- [Settings] + red dot for health issues (`.nv[data-v=settings]`): `view="settings"` (2104). The dot counts HEALTH rows marked bad or warn (5 currently) · REAL
- [Collapse] / [Expand navigation] (`#railMini`): toggles `railMini`, which shrinks the rail to icons (2113) · always · REAL

### 2a. Project ⋯ menu `pMenu` (3120–3156)
- [Project settings] (`data-pa=cfg`): goes to Settings › Projects with this project's tab selected (3138) · REAL
- [Icon color] swatches ×6 (`data-pc`): sets `p.bg` (the project monogram colour) and closes the menu (3135) · REAL
- [Show finished sessions] / [Hide finished sessions] (`data-pa=done`): toggles `showDone` for the project and expands it (3139) · REAL
- [Hide from sidebar] (`data-pa=hide`): adds to `hiddenProj`. If it was the current project, `proj` moves to the first visible one (3140, 3146) · REAL
- [Remove project] (red, `data-pa=rm`): the first click changes the label to "Click again: remove from the app, the folder stays on disk". The second click adds to `removedProj` and calls `drawAll()` (3141–3147) · REAL (the project disappears from the rail, Split view and the composer, but **still shows in the Settings › Projects tabs**, because `projTabs` does not filter)
- Keyboard: [Esc] closes the menu and refocuses ⋯. [↑/↓] cycles the items; the swatches are skipped (3152–3156) · REAL
- Pointer-down outside the menu closes it (3151) · REAL

## 3. Chat view: header `drawHead` (2179–2213)

- Group avatar, title, state chip, branch pill `⎇ branch +N` (tooltip lists worktree dirs), env badge "WSL · sb-…" / "Windows" (tooltip "Runs in …"): display only (2187–2189)
- [▶ Replay] (`#replay`): `replay()` replays the "task" session's messages with typing delays and steps through the workflow (2195, 2842) · only on session `task` · REAL
- [Interrupt (Esc)] (`data-act=esc`): posts a system message, sets `state="need"` and adds the lead's reply "I stopped mid-turn…" (2159, 2170) · state run/approve · REAL. **Pressing Esc does not trigger it**; the Esc key is only bound to closing dialogs
- [Pause] (`data-act=pause`): system message, then `state="paused"` (2171) · run/approve · REAL
- [Stop] (red, `data-act=stop`): system message, then `state="done"` (2172) · run, approve, paused, quota, error, need, retest · REAL
- [Resume] (green, `data-act=resume`): system message, `state="run"`, clears the alert (2173) · paused/quota/error · REAL
- [Run now] (`data-act=runnow`): `state="run"`, Scout starts (2176) · queued · **disabled** when the account is at its max or the session has a dependency (2163) · REAL
- [Run with {account}] (`data-act=switch`): switches the profile, then behaves like Run now (2176) · queued and `canSwitch` set · REAL
- [Remove from queue] (`data-act=dequeue`): `state="done"` (2175) · queued · REAL
- [Reopen] (`data-act=reopen`): `state="need"` (2174) · done · REAL
- (The control labels are hidden below 980px container width; only the icons remain, CSS 560)
- [Chat] / [Terminal] / [Changes] segmented tabs (`data-t`): sets `tab` and redraws the header and body (2197) · REAL
- [Details] toggle (`#infoBtn`, aria-pressed): `showInfo` shows or hides the right panel (2194) · REAL
- Header for non-chat views: static title and subtitle only (Split view / Settings) (2184)

### 3a. Banner (2198–2212)
- Banner text: shows the first of these that applies: paused alert / error / quota / queued / reopened / file conflict / no policy guard / detached HEAD / branch owner. Display only.
- [N more] (`.bmore[data-i=safe]`): opens the Details panel on the Safeguards tab (2212) · only when more than one banner applies · REAL

## 4. Chat view: message thread (`renderMsgs` 2251, `wireCards` 2244, `drawBody` 2327–2335)

- Bubbles, sender line, quote "↩ Reply to …", date separators, system lines, redacted "••••", tags, 👍 reaction, typing indicator: display only
- [Doc attachment tile] (MD/HTML, `.docatt[data-doc]`): `openDoc(name)` through the global capture-phase click handler (2270, 3080) · for `.md`/`.html` attachments · REAL
- [Image/other attachment tile] (`.att` div, e.g. api.png, sentry-trace.txt): no handler (2270) · PLACEHOLDER
- [Card] (`<details class="card">`, "… · select to view"): native expand shows the `<pre>` (log, brief, diff) (2271) · REAL (native)
- [Open] on a card (`.opendoc[data-doc]`): `openDoc()`; the capture handler stops the card from toggling (2271, 3080) · only when the card title is a doc (e.g. `briefs/pkg-1.md`) · REAL
- **Permission card** (`permCard` 2216):
  - [Allow once  A] (`data-perm`, `data-a=allow`): `answerPerm`: sets `state="run"` and the role starts working; after 1.4 s the result message arrives (2245, 2231) · REAL
  - [Always allow in this session] (`data-a=always`): same as Allow; the result line reads "(for this session)", but **nothing remembers the rule** (2221, 2218) · only when `risk==="low"` · PARTIAL
  - [Deny  D] (`data-a=deny`): `answerPerm(deny)`; the lead replies that it will find another approach (2245) · REAL
  - After an answer the card collapses to "✓ You allowed / ✕ You denied" (2218)
- **Plan card** (`planCard` 2223):
  - [Approve plan] (`data-plan`, `ok`): `state="run"`, QA starts, step 3 (2238) · REAL
  - [Edit scope…] (`edit`): only posts "How would you like to change the scope?" and sets `state="run"`; no editor opens (2241) · PARTIAL
  - [Cancel] (`cancel`): `state="done"`, "The session has been canceled." (2239) · REAL
- [Reply chips] (`#qr button`, e.g. "1 · Fix Infinity too", "Approve and update ledger"): `send(text)` sends the text as your message (2334) · only when the last visible message has `replies`, the session needs you, and nothing is typing · REAL
- Keyboard [A] / [D] (lowercase only): `answerPerm(cur, allow/deny)` (3090–3095) · chat view, current session in `approve`, focus not in INPUT/TEXTAREA · REAL. Caveat: it also fires while focus is on a SELECT or button in an open dialog.

## 5. Chat view: composer (markup 1579–1583, handlers 2869–2870)

- [Attach] (paperclip `span.ib`, role=button): **no handler** (1580) · always · PLACEHOLDER
- [Message input] (`#inp`): [Enter] calls `send()` → `sendTo()`: appends your message, shows "Pending" while the lead is running, then the lead posts "Received: …". If the session needs you or is done, it goes back to `run` (2870, 2854). An auto-named session renames its title and branch from the first ≤4 words (2856) · enabled in the Chat tab · REAL
- [Send] (`span#send`, role=button): same as Enter (2869) · REAL. The span has no tabindex, so it cannot be reached with Tab.
- Composer status line (`#cstate`): per-state hint text, display only (2281)

## 6. Terminal tab (2320–2324)

- Terminal pane: static sample text. Only session `task` has a real transcript (2360)
- [Message input] in the Terminal tab: **disabled** with placeholder "The terminal is view-only…", unless the session was created with mode=Terminal. In that case Enter pushes the text to `termLog`, which is echoed as "> text ⎿ sent to the agent" (2321–2323, 2868) · REAL (term-mode sessions only)

## 7. Changes tab `changes()` (2337–2359)

- [Copy command] in "Prepared commit": **no handler** (2344) · shown when the project's `commitBy==="user"` and the session changed files · PLACEHOLDER
- Agent-commit card "✓ commit 7c1e2f0 …": display only (2346) · project `commitBy==="agent"`
- [Changed-file row] (`.chg[data-df]`): toggles the inline diff (`openDiff`) (2326) · REAL
- [Open in VS Code] (on each changed-file row): the inline `onclick` only calls `stopPropagation()` (2349) · PLACEHOLDER
- "File conflict" chip, "Existing uncommitted changes" rows, "Intentional uncommitted changes" rows: display only (2349–2357)
- Message input: disabled ("Commit according to the project policy.") (2325)

## 8. Right Details panel `drawInfo` (2771–2831)

- [Work item] / [Environment] / [Safeguards (N)] / [Team] tabs (`data-i`): sets `itab` (2778) · REAL
- **Work item** (`infoViec`):
  - [⛓ dependency session row] (`.osess[data-s2]`): `openSess(dep)` (2783, 2779) · only when the session is queued with a dependency · REAL
  - Ticket rounds, ruled-out approaches, build provenance, workflow steps, exit-criteria checklist: display only
  - [✓ Close session (Completed)]: **no handler**. Disabled while any criterion is `n` (2797) · only when the session has a gate · PLACEHOLDER
- **Environment** (`infoEnv` + `infoRepo`):
  - [Terminal] / [Snapshot] / [Reset]: **no handlers** (2728) · only for a WSL sandbox (host ≠ Windows) · PLACEHOLDER ×3
  - Ports and secrets rows: display only (2731–2732)
  - [Other session on this worktree] rows (`.osess[data-s2]`): `openSess` (2808) · when siblings exist · REAL
  - Worktree kv, project rules, checkpoints: display only
- **Safeguards** (`infoSafe`):
  - [Conflicting session] rows (`.osess[data-s2]`): `openSess` (2816) · when a conflict exists · REAL
  - External changes, write lock, guard log, redaction: display only
- **Team** (`infoTeam`):
  - [Case file row: .md / .html] (`.file.isdoc[data-doc]`, "Open"): `openDoc` (2830, 3080) · REAL
  - [Case file row: other] (.log, .png, .diff): no handler · PLACEHOLDER (display only)
  - Session kv, budget/context bars, members with status: display only

## 9. Split view `grid()` / `gTile()` (2382–2421, wiring 2300–2315, keys 3097–3116)

- "N sessions active at once": display only (2390)
- [All N] / [Need you N] / [Running N] / [Paused N] filter pills (`data-gf`): sets `gFilter` and resets the selection (2300) · REAL
- [⌨] (`.gkeyb`): tooltip lists the shortcuts; **no click handler** (2393) · tooltip-only · PLACEHOLDER (by design)
- [✓ Allow N low-risk commands] (`data-gbulk`; tooltip lists each command): calls `answerPerm(allow)` on every unanswered `risk:"low"` permission (2301, 2386) · only when N>0 · REAL
- [Pane] (`.mini`): pointer-down selects it (blue ring, `gPick`) (2302) · REAL. The tooltip shows project · account.
- [Pane header: title + state chip] (`.mh[data-o]`): `openSess` (2418, 2311) · REAL
- Need block (command + risk label / red reason / last message): display only (2406–2409)
- [Allow] / [Deny] (`data-perm`): `answerPerm` (2410, 2245) · pane has an unanswered permission · REAL
- [Approve plan] (`data-plan ok`): `answerPlan` (2411) · pending plan · REAL
- [View] (`data-o`): `openSess` (2411) · pending plan · REAL
- [Suggested reply chips] (`data-reply`, `data-r`): `sendTo(s, text)` without leaving the grid (2412, 2247) · last message has replies and the session needs you · REAL
- [Reply… input] (`input[data-mi]`): [Enter] sets `cur=s`, then `sendTo(s, value)` (2315) · always on every pane · REAL
- "No sessions in this group.": display only (2401)
- Keyboard. Active in the grid unless the Create-worktree dialog is open or Ctrl/Meta/Alt is held (3103):
  - [← → ↑ ↓] move the selection (rows step by the column count) (3109) · REAL
  - [j] / [k] (**lowercase only**; `e.key` is not lowercased) move to the next or previous pane (3109) · REAL
  - [A] / [D]: allow or deny on the selected pane if it is awaiting approval (3112) · REAL
  - [1]–[9]: click the Nth button in the pane's action row (3113) · REAL
  - [R] / [Enter]: focus the pane's reply input (3114) · REAL
  - [Esc] (inside a reply input): blur (3106) · REAL
  - [O]: `openSess` for the selected pane (3115) · REAL

## 10. Settings `settings()` (2764–2768), sections `SETS` (2554–2612, 2743–2761)

- [Settings nav item] ×12 (`data-ss`): Appearance & shortcuts, Notifications, AI accounts, Secrets, Integrations, Projects, Environments, Approval policies, Safeguards, Data retention, System health (red badge 5), About & privacy. Each sets `setSec` (2306) · REAL

### Appearance & shortcuts (`general`)
- [Theme] select Light/Dark/System default (`data-set=theme`): toggles `body.light` (2309) · REAL. "System default" is treated as Light; there is no OS detection.
- [Language] select Tiếng Việt/English (`data-set=lang`): `setLang` (2308) · REAL
- [Display density] select: never read (2558) · PLACEHOLDER
- [Open on startup] select: never read; startup is driven by the URL hash (2559) · PLACEHOLDER
- Keyboard shortcuts list: Ctrl K, Ctrl N, A/D, Ctrl . (static text, 2561). **Only Ctrl N and A/D are actually bound**; Ctrl K and Ctrl . do nothing.

### Notifications (`notify`)
- [Desktop notifications] / [Push to your phone] / [Sound] / [Group notifications] toggles (2587–2588) · PLACEHOLDER ×4
- "Notify when" toggles ×7: awaiting approval, needs decision, paused on external changes, failed, quota, completed, queued starts (2589) · PLACEHOLDER ×7
- [Enable quiet hours] toggle (2591) · PLACEHOLDER
- [Stop a session automatically after waiting on you for] select (2592) · PLACEHOLDER

### AI accounts (`accounts`)
- [Max active sessions] number input ×4 (`data-max`): sets `ACCOUNTS[i].max` and redraws the rail and body (2307). This changes whether Run now is disabled and which account `nsMake` picks · REAL (**the only setting that drives logic**, besides theme and language)
- [Used for] select ×4 (2563) · PLACEHOLDER
- [Sign out] ×4 (2563) · PLACEHOLDER
- [＋ Add Claude account] / [＋ Add Codex account] (2564) · PLACEHOLDER ×2
- [Start queued sessions automatically…] toggle (2566) · PLACEHOLDER
- "Writing sessions per worktree = 1" chip: display only
- [Default account for new sessions] select: never read; the composer uses hidden `#fProfile="auto"` (2568) · PLACEHOLDER
- [When an account reaches its quota mid-session] select (2569) · PLACEHOLDER
- [Warn when quota exceeds] select (2570) · PLACEHOLDER
- [Tokens] budget select (2572) · PLACEHOLDER
- [Maximum fix rounds] select (2573) · PLACEHOLDER

### Secrets (`secrets`)
- [Replace] ×5 / [Remove] ×5 per secret row (2746) · PLACEHOLDER ×10
- [Add secret] (2747) · PLACEHOLDER
- [Require Windows Hello…] toggle / [Log every time a session uses a secret] toggle / [New secrets default to] select (2748) · PLACEHOLDER ×3

### Integrations (`connections`)
- [Disconnect] ×3 (GitHub, GitLab, Jira) / [Choose folder…] (Excel/CSV) (2749) · PLACEHOLDER ×4
- [Pair again] (Phone) / [Connect…] (Slack/Teams) (2750) · PLACEHOLDER ×2

### Projects (`projects` → `config()` 2527)
- [Project tab] ×N (`data-cp`): sets `cfgProj` (2312) · REAL. Removed projects are not filtered out.
- [✨ Suggest configuration from CLAUDE.md / AGENTS.md / README] (2532) · PLACEHOLDER
- Config cards (Hard rules, Agent team, …) and the YAML preview: display only
- [＋ Add project] (`#setAddProj`): `openAddProj()` (2310) · REAL
- [Remove project from list] (2574) · PLACEHOLDER (the working remove is in the ⋯ menu)

### Environments (`envset` → `envView()` + groups, 2690, 2751)
- [Virtual machines] / [Session sandboxes] / [Processes & ports] / [Build queue] tabs (`data-et`): sets `envTab` (2303) · REAL
- Virtual machines tab (`envVm` 2665):
  - [VM card] ×2 (Ubuntu, Ubuntu-22.04; `data-vm`): sets `vmSel` (2304) · REAL
  - [Create new WSL machine] / [Import from snapshot file] / [Connect VirtualBox / VMware] (2670–2672) · PLACEHOLDER ×3
  - [Terminal] / [GUI applications] / [Folder] / [Shut down] (2675) · when the VM is running · PLACEHOLDER ×4
  - [Start] (2676) · when the VM is stopped · PLACEHOLDER
  - [Session link] (`a.lnk[data-o]`): `openSess` (2682, 2311) · REAL
  - [Restore] per snapshot (2685) · PLACEHOLDER
  - [Create snapshot] / [Clone to a new machine] / [Delete virtual machine…] (2686) · PLACEHOLDER ×3
- Session sandboxes tab (`envSbx` 2695): [Session link] → `openSess` · REAL; [Snapshot] / [Reset] per row (2702) · PLACEHOLDER ×2 per row
- Processes & ports tab (`envPorts` 2705): [Session link] → `openSess` · REAL; [Open in browser] / [Stop] per port (2710) · PLACEHOLDER; [Stop process] per orphan (2713) · PLACEHOLDER
- Build queue tab (`envBuild` 2715): [Session link] → `openSess` · REAL; the rest is display only
- [Sessions with write access] select: never read; the composer default host is fixed at `wsl` (2752) · PLACEHOLDER
- [Read-only sessions] select (2753) · PLACEHOLDER
- [Maximum CPU] / [Maximum RAM] / [Shut down the VM when no sessions remain] selects (2755) · PLACEHOLDER ×3
- Per sandbox [CPU] / [RAM] / [Network] selects (2756) · PLACEHOLDER ×3
- [Concurrent heavy builds] select (2757) · PLACEHOLDER
- [Automatic snapshots] toggle / [Delete sandbox after…] select / [Stop orphaned processes…] select (2758) · PLACEHOLDER ×3

### Approval policies (`approvals`)
- [Allow bulk approval of low-risk requests] toggle: never read; the Split view bulk button shows regardless (2576) · PLACEHOLDER
- [Scope of "Always allow"] select (2577) · PLACEHOLDER
- [Approval timeout] select (2578) · PLACEHOLDER
- [Approve from your phone] toggle (2579) · PLACEHOLDER
- [Edit] ×2 (low-risk and high-risk classification) (2581–2582) · PLACEHOLDER
- [Remove] ×2 (always-allowed `flutter test`, `npm run lint`) (2584–2585) · PLACEHOLDER

### Safeguards (`safety`)
- [Detect external changes] toggle / [When detected] select / [Checkpoint the git diff…] / [Warn about file conflicts…] / [Warn about detached HEAD…] toggles: never read; banners show regardless (2594–2598) · PLACEHOLDER ×5
- [Enabled] (secret redaction) toggle (2600) · PLACEHOLDER
- [Remove] ×5 (redaction patterns) (2601) · PLACEHOLDER
- [＋ Add pattern] (2602) · PLACEHOLDER

### Data retention (`storage`)
- Folder path and "In use 128 MB": display only
- [Archive completed sessions after] / [Keep chat history] selects / [Delete temporary copies…] toggle (2607–2609) · PLACEHOLDER ×3
- [⬇ Export] / [⬆ Import] (2610) · PLACEHOLDER ×2

### System health (`health()` 2452)
- [Fix] ×4 (profile 1, VirtualBox/VMware, MCP agent-router, MCP mxterm) (2456) · PLACEHOLDER
- [Install] ×1 (Project C policy guard) (2457) · PLACEHOLDER
- "Restarted at 08:02" note, status rows, by-project table: display only

### About & privacy (`about`)
- [Check for updates] (2759) · PLACEHOLDER
- [Send anonymous usage statistics] / [Send crash reports…] toggles (2760) · PLACEHOLDER ×2

## 11. Dialog: Create worktree (`openModal` 3351, `drawPickers` 3290, `nsAdvanced` 3324, `nsUpdate` 3334, `nsCreate` 3379)

Opened from a project's + in the rail (2111) and from [Ctrl/⌘ N] anywhere, even inside inputs or other dialogs (3413).

- [Close ✕] (`#nsX`): hides the dialog (3402) · REAL
- Backdrop click (3415) / [Esc] (3407): close · REAL
- [Project] select (`#pkProj`): sets `NS.proj`, resets repo and base branch, rebuilds the Advanced parent list (3320). Removed projects are excluded; hidden ones are included · REAL
- ["+ Add a new project…"] option in the Project select (`__add`): `openAddProj(true)`; returns to the dialog with the new project picked (3320, 3197) · REAL
- [+ Add project] (small +, `#oAddProj`): `openAddProj(true)` (3318) · REAL
- [Repo] select (`#pkRepo`): sets `NS.repo`, resets the base branch (3321) · only when the project has more than 1 repo (Project A) · REAL
- [Run on] select (`#pkHost`, hosts that are set up): sets `NS.host`, stored as `s.host`. This drives the session's env badge and the rail host count and filter (3322, 2640) · REAL
- [Branch from] chip select (`#pkFrom`, `origin/main…` + existing branches): sets `NS.from`. **Only used in the "Creating worktree … from X" system line**; the new branch name does not depend on it (3322, 3390) · hidden when the source tab is Branch · PARTIAL
- [Smart] / [{ticket source}] / [Branch] / [Name] tabs (`data-src`): set `NS.src` and change the input placeholder, the datalist suggestions and the parsing. In the Branch tab the typed text becomes the branch; in the Branch and Name tabs ticket IDs are ignored (3317, 3278, 3283) · the ticket tab appears only if the project has a ticket source · REAL
- [Name input] (`#fName`, native datalist of tickets/branches): typing calls `nsUpdate()`, which shows a ticket hint ("UAT-95 already has …", "N tickets → N worktrees"). [Enter] focuses the Agent select (3403–3404) · REAL
- [Messages] / [Terminal] segmented (`data-md`): sets `NS.mode` and saves `ac-nsmode`. A Terminal session opens in the Terminal tab with typing enabled (3316, 2834) · hidden when the agent is Blank Terminal · REAL
- [⚙ Configure agents] (`#oAgCfg`): closes the dialog and opens Settings › **AI accounts** (3410) · REAL
- [Agent] select (`#pkAgent`: Agent team · Opus lead / Claude Code · Opus / Codex · gpt-5 / Blank Terminal): sets `NS.agent`. **Only Blank Terminal changes the outcome** (forces term mode and says "Blank terminal opened"). The other three create identical sessions; `s.agent` is stored but never read (3322, 3386, 3398). [Enter] runs Create (3405) · PARTIAL
- [Set as default] (`#oAgDef`): saves `ac-agent` (3409) · only when the selected agent is not already the default · REAL
- [Advanced ▾] (`#oAdvBtn`): shows or hides the Advanced block and sets aria-expanded (3408) · REAL
- [Branch name] input (`#fBranch`, placeholder `feature/my-branch`): used as the new branch name when typed and no ticket ID is present (3282, 3331) · in Advanced · REAL
- [Parent worktree] select (`#fParent`): **value never read** (3327) · in Advanced · PLACEHOLDER
- [Note] textarea (`#fText`, auto-grows): the value is stored as `s.note` but **never displayed** anywhere (3329, 3332, 3371) · in Advanced · PLACEHOLDER
- [Create  Ctrl ↵] / [Open that session  Ctrl ↵] (`#create`): `nsCreate()`. A duplicate ticket opens the existing session. Otherwise it creates one session per ticket ID, or one session named after a random sea creature when the name is empty (renamed by the first message). The account comes from hidden `#fProfile="auto"`. The session is queued when the account is full, otherwise it runs. Simulated delays add "Worktree ready" and then the lead's greeting plus "Preview: no real agent was called" (3411, 3379–3401) · always enabled (`disabled = !p` is never true) · REAL
- [Ctrl/⌘ Enter] anywhere in the dialog: `nsCreate()` (3406) · REAL
- Hidden inputs `#fProfile="auto"` and `#fDep=""`: read by `nsMake` but no UI sets them (1618). The account choice and dependency are fixed.

## 12. Dialog: Add project (`openAddProj` 3162, `apDraw` 3199, `apAct` 3228)

Opened from rail Add project, Settings › Projects ＋ Add project, the composer's small +, and the composer's "+ Add a new project…" option.

- [✕ Close] (`data-ap=close`): `apClose()`, which reopens the composer if the dialog came from there (3230, 3167) · every step · REAL
- Backdrop click (3253) / [Esc] (3254): `apClose` · REAL
- Start step:
  - [Browse folder] (`browse`): `apPick()` opens the OS picker (`showDirectoryPicker`, or the hidden `<input webkitdirectory>` fallback) and scans it. A folder that is a git repo, or that has exactly 1 repo child, is added at once. More than one repo goes to the Group step; no repo goes to the Folder step. A duplicate name shows the inline error "Project "X" already added." (3232–3236, 3169) · REAL
  - [Clone from URL] (`clone`): goes to the Clone step (3231) · REAL
  - [Create new project] (`create`): goes to the Create step (3231) · REAL
- [‹ Back] (`data-ap=start`): returns to the Start step (3200, 3231) · Group/Folder/Clone/Create steps · REAL
- Group step ("Group these repositories?", repo list):
  - [Open as Folder] (`asfolder`): one folder project with no worktrees (3239) · REAL
  - [No, import separately] (`separate`): one project per repo (3238) · REAL
  - [Yes, import as group] (`group`): one project with N repos (3237) · REAL
- Folder step ("Folder without Git"): [Open as Folder] (`asfolder`) (3213, 3239) · REAL
- Clone step:
  - [Git URL] input (`#apUrl`): bound to `AP.url` (3225) · REAL
  - [Destination] input (`#apDest`): bound to `AP.dest` · REAL
  - [Choose folder] (`pickdest`): picker → `dest="…\name"` (3240) · REAL
  - [Clone] (`doclone`): validates the URL (https/git@/ssh) and that a destination is set, shows "Cloning..." for 0.9 s, then adds the project (simulated clone) (3241–3246) · REAL (simulated)
- Create step:
  - [Name] input (`#apName`, `my-project`): bound · REAL
  - [Location] input (`#apLoc`): bound · REAL
  - [Change] (`pickloc`): picker → `loc` (3240) · REAL
  - [Create project] (`docreate`): validates the name (`[A-Za-z0-9._-]`) and that a location is set, then adds the project (3247–3251) · REAL (no actual git init)
- Inline error line (`.aperr`, role=alert): display only

## 13. Document viewer (`openDoc` 3054, `drawDoc` 3056)

Opened from chat doc tiles, the card "Open" button, and Team › Case file doc rows (global capture click on `[data-doc]`, 3080).

- [Formatted] / [Source] segmented (`data-dm`): sets `docMode` and re-renders (rendered markdown, sandboxed HTML iframe, or numbered source) (3062) · REAL
- [Copy] (`#docCopy`): `navigator.clipboard.writeText(source)`, then shows "Copied" for 1.4 s (3087) · hidden below 760px (CSS 1174) · REAL
- [Close viewer ✕] (`#docClose`) (3085) · REAL
- Backdrop click (3086) / [Esc] (3088): close · REAL
- ["On this page" outline links] (`data-jump`): smooth-scroll to the heading (3076) · Markdown with 3 or more headings, width ≥ 760px · REAL
- Links inside Markdown (`http(s)` only): open in a new tab (native, 3020) · REAL

## 14. Toast (2837–2841)

- [Toast "Needs your approval: git push"] (`#toast`): clicking hides it and opens session b-coupon (2839). It appears 1.2 s after load when the URL has no hash and auto-hides after 5.5 s (3512) · REAL

## 15. Other global entry points

- URL hash: `#grid`, `#settings,<section>,<projectId>`, `#s=<sessionId>,<infoTab>,<tab>` (3492–3496) · REAL. `#env` is not accepted (`VIEWS=["grid","settings"]`).

---

## Dead code: present in the file but unreachable or hidden. Not inventoried.

- **Overview group of views**: `overview()` (2468), `queue()` (2422, including `#qImport`, the "Start automatically" checkbox, and the `data-qa` switch/dequeue buttons), `release()` (2485, `data-rp` tabs, disabled release-step buttons), `timelog()` (2500, Edit titles / Export CSV), `ovTabs()` (2548, `data-ov`), and `card()` (2461). No nav sets `view` to these. Their wiring in `drawBody` (2305, 2313, 2314) and `drawRail` `on()` (2084) is dead.
- **Approvals / inbox view**: only a title entry is left (2181); there is no view function.
- **`env` as a standalone view** (2183, 2299): unreachable. Environments now lives only inside Settings (`envset`).
- **Second column `aside.side`** (markup 1565–1572): hidden by `.app .side{display:none!important}` (1391), but still rendered and wired every `drawAll`: `#projName`, ⚙ `#cfgBtn` (3414 → Settings › Projects), ＋ New session `#newSess` (3412 → openModal), filter pills All/Needs you/Running/Queued (3488), and the worktree/session list `drawList()` (2117; `data-w` toggle 2150, `data-s` 2151). `data-nw` (2152) matches nothing.
- **`drawFiles` / `addFiles` / `#nsAtts`** (3346–3350): the old composer attachments. Nothing calls them and `#nsAtts` does not exist.
- `let pick = {}` (3257), `bannerOpen` (2622), `I18N_ADD` keys for the old dialog ("Message for the agent", "Attach files", …): unused leftovers.
- `.preview-note` details: CSS-hidden (949).
