# Release 0.3.0 — Termplex

This is the first public release of Termplex. Download the Windows x64 installer and `SHA256SUMS.txt` from the
[public Termplex GitHub Releases page](https://github.com/ToanTran0706003/agent-console/releases); open the 0.3.0 entry.
No GitHub sign-in is needed. See [Install](../README.md#install) for SmartScreen and checksum instructions.

## Release scope

- **A new look.** A Mac-style interface in light and dark: Inter type, a full-height sidebar, pill-shaped tabs,
  your messages as chat bubbles, a rounded composer, and a terminal that follows the theme. A background picture keeps
  text readable, and the window works down to 960×600. Ctrl + mouse wheel zooms the whole interface, and you can pick
  the interface font (fonts with full Vietnamese marks come first).
- **Workspace tabs in a lower title bar (36 px).** Each worktree is a workspace with its own tab strip: the session's
  tab, plus the file and diff tabs you open from it (the sessions of a folder project on one host share one
  workspace). Opening a session from the sidebar, the palette or Split view opens its workspace. Switching workspace
  puts nothing to sleep, and each workspace remembers the tab you viewed last. At start-up, Termplex reopens the workspace that was
  open and wakes nothing. On upgrade, your open tabs move into their workspaces. Closing a session tab puts a running
  session to sleep, after confirmation if prompted; closing a file or diff tab only closes it. A tab is as wide as
  its title; when the strip does not fit, scroll buttons appear at its ends. Back and forward buttons sit before the
  tabs. The **Details**
  button sits next to the window controls and works while you are viewing a chat or terminal session. The … button
  immediately after the + opens a menu with saved quick commands that apply to the session, **Add command…** with
  a plus icon, and the open session’s available actions: **Open in VS Code**, **Open :5173** (for example, for
  port 5173), and **Sleep**. **Command palette** shows the Ctrl+K shortcut. The app icon, … app menu, and sidebar
  toggle sit together at the top of the sidebar. Ctrl+B collapses or expands the sidebar. When it is collapsed,
  all three appear at the left end of the title bar.
- **Files and diffs open as tabs.** Clicking a file in the Details pane's **Changes** or **Files** tab opens its diff or
  the file as a tab of the workspace, shown in the main area; the session's own tab brings the chat or terminal back.
  The tab stays when you switch away and back, and across a restart. Outside a terminal, Ctrl+W closes the file or
  diff tab on screen.
- **Tab keys and the palette.** Alt+1 to Alt+9 pick tab n of the open workspace; Ctrl+1 to Ctrl+9 open the workspace
  of the n-th session in the sidebar, at the tab you viewed there last; Ctrl+Shift+] and Ctrl+Shift+[ go to the next and the previous tab. Outside a
  terminal, hold Ctrl and press Tab to list the workspace's tabs by recent use; releasing Ctrl opens the chosen one.
  Ctrl+Shift+T reopens the last closed tab and wakes nothing. The palette (Ctrl+K) starts with **Open tabs**, the tabs
  of every workspace. Every tab key can be rebound in Settings › Shortcuts.
- **Terminal tabs in the workspace.** Ctrl+T (rebindable in Settings › Shortcuts) opens a **Terminal n** tab: a shell
  in the open worktree's folder, with the keyboard in it. Ctrl+W (also from inside the terminal) or × closes the tab
  and ends its shell. While the shell is running a command, Termplex first asks **Stop the running command?**; **Don't
  ask again** turns the question off (the switch is in Settings › General). Ctrl+Shift+T brings a closed terminal tab
  back with a fresh shell. Terminal tabs are kept across a restart, and a shell starts only when its tab is shown. A
  session's sidebar card counts its open terminal tabs, such as **· 2 terminals**.
- **Terminal tabs in a WSL (Ubuntu) worktree.** A session on WSL gets terminal tabs too: your login shell on the
  distro, in the worktree's folder there. The tab's tooltip names the host, such as **Terminal 1 · Ubuntu**. Termplex
  never boots a stopped distro on its own: the tab says the distro is stopped and offers **Start distro**. Sessions over
  SSH or in a container have no terminal tabs yet.
- **The + button opens a new-tab menu.** At the top is a search for open tabs, files and agents. Below it are **New
  terminal** and **Open file…**, one row per installed agent (Claude, Codex), **New worktree…** and **Agent
  settings…**. An agent row starts that agent right in the open worktree, as one more tab, with no new worktree or
  branch. It opens as a chat or a terminal according to the **Open agents as** setting. The arrow at the row's end (or →)
  opens its **Configure** card: pick the model and effort, then **Launch chat** or **Launch terminal**. In the card,
  Enter launches the default form and Ctrl+Enter the other one. The card's choice is remembered for the next click
  while Termplex runs. On WSL, SSH or in a container an agent runs as a terminal only, and its row says why.
- **Terminal sessions use the model and effort you pick,** from the **Configure** card or the default model in
  Settings, as chat sessions do, on remote hosts too.
- **Several agents in one worktree are one sidebar card.** The card shows the agents' combined state (needs you
  first, then failed, working, done), and under it a compact row groups the agents by state. Click it to open **N
  agents**, one row per agent with its state and time. Click an agent to open its tab; click the card to open the
  workspace at the tab you viewed last.
- **Menus, dialogs, popovers, toasts and tooltips with clear edges and depth.** Menus, popovers, dialogs and tooltips
  open and close with motion. Confirm dialogs are compact. The highlighted menu row is filled instead of ringed.
- **Split view cards of equal height,** so the reply boxes line up across the grid. A pending permission shows its
  command at the card's full width, two lines at most.
- **A quieter chat.** Each tool call is one plain row: an icon, what it does and on what (such as **Run npm test**),
  and its duration once done. Click a row to see its output; a failed call starts open. A finished turn folds its
  work behind one line under your message, such as **Worked for 1 minute 3 seconds ›**, with the turn's facts
  (commands, files, tokens, and cost when the agent reports it); the answer stays in view, and a click opens the work
  again. The running turn shows every step, and a turn still waiting for you does not fold. The clock of a running
  step counts correctly, as h:mm:ss from one hour on.
- **Agent teams: a worker pill replaces the strip of tiles under the chat** (and the strip's keys 1–9). The end of the
  team's conversation has a pill, such as **2 workers · 1 awaiting you**. Hover or press it to open the worker list:
  one row per worker with its state, title, newest line and the buttons for what it needs from you. A row opens that
  worker; **Back to main session** or Esc goes back. The list's footer holds the budget, the limits and **Stop the
  whole team** (two presses). In the lead's chat, each call to the team is one readable line with **Open**.
- **No session row under the tabs.** The chat or terminal starts right under the title bar. A failed chat offers
  **Restart** in its error line. When a remote terminal loses its connection and is waiting for you to act, its
  disconnect card offers **Reconnect**. During automatic retries, the card offers **Try now** and **Stop
  reconnecting**.
- **Settings in five groups.** Your changes save by themselves (text fields when you leave them or press Enter),
  including the Git message recipes; the Stats page counts one period everywhere.
- **A database screen with one side panel.** The environment is plain text (PROD, STAGING), the filter sits under the
  connection's name, and an empty screen offers its next step.
- **Claude's subagents as one compact group** instead of one large card each.
- **A tidier composer.** The message box comes first, a + button attaches files, and the permission mode uses one
  icon (each mode has its own icon, and bypass still asks for two confirmations). The model menu lists the agent's real
  models, one row each, named by version (such as Opus 5.5); the default model carries a **default** tag, and older
  models sit under **More models (N)**. The **Search models** box ignores accents and reaches the older models too.
  The menu stays open after a pick. Under the list, the effort row offers only that model's levels, then the toggles:
  **Fast** when the model supports it (faster replies that use more of your limits; for Codex, the model's Fast speed
  tier), and **Ultracode** when a Claude model offers Extra high effort (turning it off restores the effort chosen
  before). The model chip says what runs, such as **Opus 5.5 · High · Fast**. When a context reading is available, the small ring
  next to the model shows how much of the context window is used. Hover over the ring or Tab to it to see the
  tokens used out of the window, such as 108.7k/400k. Send and Stop are round. The host, folder, and branch appear
  below the card. When the composer is narrow, the buttons wrap.
- **Accounts work across everything you start.** Add several Claude and Codex accounts in Settings › Accounts and pick
  one per provider: chat and terminal sessions, `claude` or `codex` typed in a terminal tab, team workers and the
  helpers that write titles and commit messages all use it. The accounts Termplex adds share one conversation history
  per provider. After a switch, a chat continues its conversation on the new account with your next message; a running
  Claude terminal asks whether to restart on the new account, continuing its conversation, or keep the old one (Settings
  › Accounts can decide for you); a running Codex terminal shows **On <old account>** with **Restart**, which continues
  its conversation on the new account. Signing in and signing in again happen in a temporary folder, so a failed
  sign-in leaves an account's login as it was. Claude's sign-in shows its link and takes the code its page shows when
  the browser cannot come back, and an account that is already added is refused. A session refused because its account
  is signed out offers **Sign in again**. Termplex never logs you out of Claude or Codex.
- **Three fixes for remote hosts (SSH, WSL).** Quick Terminal on a remote host opens your login shell in tmux; the host
  check reads the Claude and Codex sign-in and blocks only a session of an agent that is signed out, never a Blank
  Terminal; the free disk space of a WSL host is read on the drive that holds the distro.
- **A session on this computer that cannot be saved leaves nothing behind.** If Termplex cannot save a session it just
  created on this computer, the worktree and the branch it made are removed.
- **Recovery from a hang.** If the window stops answering, a dialog offers **Reload window**; your sessions keep
  running. Terminal output reconnects by itself, and a chat whose agent has said nothing for five minutes says so.
- **Reload window rebuilds the window.** When the page is stuck in JavaScript, the button closes the old window and opens a
  new one at the same place and size (maximised stays maximised), so the page comes back; your sessions keep running.
- **An Auto-reconnect switch in Settings › Hosts** (on by default). Switched off, a Terminal session on an SSH or WSL host
  that drops waits for you to press Reconnect instead of reconnecting by itself.
- **Quicker under load.** Five changes reduce the work the window does when many agents stream at once: the window ignores
  a session update that changes nothing; the core announces an unchanged session only once; a visible terminal pane
  refreshes its last lines by itself once a second; an agent's state is applied once per event; and a flush of events
  reaches the window as one message. In our own measurement with simulated agents on one machine, the 95th-percentile
  delay of agent text fell from about 62 ms to about 28 ms; in the final build, reading settings and listing sessions
  took about 11 ms and 14 ms at the 95th percentile.
- **Gone since the beta.** The **Compact now** button in the Context menu and the waiting timer from the old
  session row are gone. In a Claude chat, you can still send `/compact`. Codex compacts automatically near the
  limit.

## Experimental

- Terminal sessions on remote hosts (WSL, SSH and Docker containers) and terminal tabs in a WSL worktree are
  experimental in 0.3.0: they passed the automated tests but have not yet been run on a real host. Please report problems in the repository's Issues.
- Remote sessions (WSL, SSH, Docker) use the host's own Claude and Codex login; the account you pick in Termplex
  applies on this computer only.

## Known limits

- The installer is not code-signed, so Windows SmartScreen may warn before the first run (see Install in the README).
- Termplex and a development build (`npm run tauri dev`) share one data folder and one window: close one before you
  start the other.
- An older Termplex refuses to open data that a newer build changed, and it leaves that data as it is. Before it
  upgrades the data, Termplex keeps a copy in the `db-backups` folder beside the app data.
- The Agent Console beta stays installed beside Termplex until you remove it; leave **Delete the application data**
  unticked when you do.
- On a remote host (SSH or WSL), a session that cannot be saved removes its worktree but may leave the new branch on
  that host, and a create that fails midway can leave a worktree folder there. Remove them with `git worktree remove`
  and `git branch -d` on that host.
- On a remote host, the Changes tab only shows status and diffs: stage, unstage, discard and commit from there are
  refused. Termplex does not sweep leftover worktrees or branches on a remote host for you; remove them by hand.
- A Terminal session in a Docker container does not reconnect by itself after a drop; press Reconnect.
- **Fast** is kept only while Termplex runs (across Sleep and Wake). After a restart, a session follows the CLI's
  default until you turn Fast on again.
- Ctrl+Shift+T reopens only tabs closed since Termplex started; the list of closed tabs is not kept across a restart.
- Chat sessions start Claude Code without its folder-trust prompt, so a repository's own Claude Code settings, hooks and
  MCP servers load when a Chat session starts. Open only repositories you trust. The **Trust workspace** switch is not
  applied yet.
- An API key or token in Termplex's own environment (such as `ANTHROPIC_API_KEY`) applies to System default only;
  Settings › Accounts names it when it is set.
- An imported account, or an account folder on another drive, keeps its own conversation history instead of sharing it.
- After `/clear` in a Claude terminal, a later account switch cannot continue the conversation that `/clear` started.
- A terminal tab in a WSL worktree does not follow the account choice; it uses the distro's own login.
- A Codex terminal session starts a new conversation after it restarts, unless you restarted it from an account switch;
  a Codex chat keeps its conversation.

## Build

From the repository root on Windows, with the prepared dependencies and NSIS tooling available:

```sh
node --test "scripts/*.test.mjs"
npm run check
npm run tauri build
```

The build runs `npm --prefix ui run build` before bundling. Versions in
`package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` must match;
`npm run check` checks them first.

Installer: `target/release/bundle/nsis/Termplex_0.3.0_x64-setup.exe`.
The NSIS installer installs for the current user (`com.agentconsole.app`).

To regenerate icons from the source PNG (1024×1024, transparent outside the tile):

```sh
npm run tauri -- icon assets/app-icon.png --ios-color "#013036"
```

## Before installing over the beta

Close every Termplex and Agent Console window, including any development build
(`npm run tauri dev`). They share the same application data and single-instance lock.

If the Agent Console beta is installed, remove **Agent Console** in Windows Settings › Apps.
Leave **Delete the application data** unticked so Termplex can use your existing projects,
sessions and settings. Then install Termplex. The beta and Termplex have separate install
entries; installing Termplex does not remove the beta.

Close the installed app before starting a development build, and close the development
build before starting the installed app. If a newer development build has migrated the
data beyond what this release supports, Termplex refuses to open it; do not delete the
data to get past that error.

## Manual smoke checklist

Run these checks in the installed Termplex using a throwaway local Git repository and its worktrees. Use Claude `haiku`; when using Codex, select `gpt-6.1-sol` with low reasoning effort. Keep Termplex installed after smoke testing.

1. Install the per-user build; the Start menu entry opens the app maximized on its first start. Later starts restore the window state left by the user through the window-state plugin.
2. Add a project with Browse.
3. Ctrl N, then create with an empty name → a creature-named session opens.
4. Send a message to Claude → a reply arrives, and the session's title becomes the first words of that message. With **Auto-rename branch & worktree** on in Settings › Source Control (the default), its branch is renamed from that message once, if it has not been pushed; the worktree folder keeps its name. With the setting off, the branch keeps the name it was created with.
5. A permission prompt → Allow works.
6. Ctrl Shift G opens the Details pane on its Changes tab, which lists the agent's file; clicking it opens the diff as a diff tab in the strip and shows it in the main area, and clicking the session's own tab returns to the chat. Its Files tab shows the session's folder without what `.gitignore` hides; clicking a file opens it read-only as a file tab (a binary or over-1-MB file says so). With the file tab on screen, Ctrl+W closes it and the session keeps running.
7. Quit with a session that is mid-turn or just created → reopen → that session is Sleeping (the window is back where you left it). A session that had finished its turn comes back as it was, waiting for you; sending a message resumes it.
8. In Team Chat, have the lead assign one task to an actual worker; verify the worker executes it and its result appears in Team Chat. The call shows as one readable line with **Open**, and a pill at the end of the transcript counts the worker; hovering or pressing it opens the worker list, a row opens the worker, and Esc returns to the lead.
9. Verify the CPU/RAM chips and Hosts › This computer show live values, including available disk in the machine panel.
10. In Settings › Hosts, confirm the Add host area displays Experimental / Thử nghiệm. Add a disposable test host, then confirm it appears in the list. Use a test target and leave unrelated remote systems alone. Do not start a session on it: Terminal sessions on remote hosts are experimental in 0.3.0 and are not part of this smoke test.
11. Change the default permissions in Settings › Agents, create a new session, and verify it uses that default. Restore the original default afterward.
12. Verify Termplex appears in Windows Settings › Apps.
13. On a clean Windows user account (a standard user, not an administrator, Developer Mode off), install the per-user build, start one Chat and one Terminal session, stage a file and Commit: no console window flashes at any point, and nothing fails for lack of symbolic-link rights.
14. Keep a chat open for 10 minutes while an agent streams. Scroll, type in the composer and switch sessions: the window stays responsive and the streamed reply keeps arriving.
15. In a Terminal session, type a short command: each key appears at once and the command runs normally.
16. Stop a running agent: Termplex responds within one second and shows that the stop was requested. This measures the response to the click, not the time a child process takes to finish shutting down.
17. Check the new look in dark and light themes: Chat, Terminal, Split view, Settings and Database remain readable, including at a small window size. Split view cards are of equal height; menus and dialogs have a visible edge and open and close with motion, and the highlighted menu row is filled, not ringed.
18. Workspace tabs: with two sessions in different worktrees, open a file tab in the first, then open the second from the sidebar. The strip shows only the second workspace's tabs, and the first session keeps running (it does not go to sleep). Press Ctrl and the first session's place in the sidebar (Ctrl+1 if it is at the top): its workspace comes back on the file tab. Quit and reopen: the workspace that was open comes back at its active tab, and no sleeping session wakes.
19. Tab keys: Alt+1 and Alt+2 pick tabs of the open workspace, and Ctrl+1 opens the workspace of the first session in the sidebar. Outside a terminal, hold Ctrl and press Tab: a list of the workspace's tabs appears, and releasing Ctrl opens the chosen one (Esc changes nothing). Close a session tab (the session goes to sleep), then press Ctrl+Shift+T: the tab comes back and the session stays asleep. Ctrl+K lists the tabs of every workspace under **Open tabs**.
20. Model menu, without sending a message: in a running Claude chat, the menu lists models by version with a **default** tag and **More models (N)**, and the effort row offers only that model's levels. Turn **Fast** on where it is offered: the chip ends with "· Fast". On a model that offers **Ultracode**, turning it on dims the effort slider and turning it off restores the previous effort; switch back to `haiku` afterward. In a running Codex chat, the same menu lists Codex's models.
21. Folded turns: after a reply that ran a few tools, the turn's work folds behind **Worked for …›** under your message with its facts, and the answer stays in view; clicking the line opens the work, and clicking a tool row opens its output. A turn waiting on a permission request does not fold.
22. Terminal tabs: in a session's workspace, press Ctrl+T: a **Terminal 1** tab opens with the keyboard in it, and
    `git status` runs in the worktree's folder. Run `ping -t 127.0.0.1`, then press Ctrl+W: Termplex asks **Stop the
    running command?**; **Cancel** keeps the tab, **Stop and close** closes it. Ctrl+Shift+T brings it back with a fresh
    shell. Quit and reopen Termplex: the tab is still there, and its shell starts when you open it.
23. The + menu: press +, then click **Claude**: a new tab of the same workspace opens and the agent runs in the same
    folder, with no new worktree or branch. Click the arrow at the end of the **Codex** row, pick a model and an effort,
    then **Launch terminal**: a Codex terminal tab opens with that model.
24. The sidebar card: with the two agents of step 23 in one worktree, the sidebar shows one card with a compact agents
    row. Clicking the row opens **N agents** with one row per agent; clicking an agent opens its tab, and clicking the
    card opens the workspace at the tab you viewed last.
25. Optional, experimental, on a WSL worktree you own: open a session there, press Ctrl+T: the tab opens your login
    shell on the distro in the worktree's folder, and its tooltip says **Terminal 1 · Ubuntu** (your distro's name).
    Ctrl+C stops a running command. With the distro shut down (`wsl --terminate <distro>`), a new terminal tab says the
    distro is stopped and **Start distro** opens it.
26. With two Claude accounts, switch accounts while a chat is idle and a Claude terminal runs: the chat continues the
    conversation on the new account, the terminal asks Keep or Restart, and `claude auth status` in a terminal tab
    shows the new account.

**Hang drill on the separate smoke build:** deliberately hang the real window, wait for the hung-window
dialog, choose **Reload window / Tải lại cửa sổ**, and verify the window returns with every session still running.
You do not need to make the installed app hang. This drill is run on the separate smoke build before the real-installer
test.

## Separate uninstall check

Uninstalling Termplex from Windows Settings › Apps is a separate manual check. Keep Termplex installed after the smoke checklist; do not run this check during the release smoke run. Removing the old Agent Console beta before installation is the separate preparation described above; leave application-data deletion unticked.
