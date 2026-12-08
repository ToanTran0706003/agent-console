# Release 0.3.0 — Termplex

This is the first public release of Termplex. Download the Windows x64 installer and `SHA256SUMS.txt` from the
[public Termplex GitHub Releases page](https://github.com/ToanTran0706003/agent-console/releases); open the 0.3.0 entry.
No GitHub sign-in is needed. See [Install](../README.md#install) for SmartScreen and checksum instructions.

## Release scope

- **A new look.** A Mac-style interface in light and dark: Inter type, a full-height sidebar, pill-shaped session tabs,
  your messages as chat bubbles, a rounded composer, and a terminal that follows the theme. A background picture keeps
  text readable, and the window works down to 960×600. Ctrl + mouse wheel zooms the whole interface, and you can pick
  the interface font (fonts with full Vietnamese marks come first).
- **Session tabs in a lower title bar (36 px).** Each open session has a tab. Closing the tab puts a running
  session to sleep, after confirmation if prompted. Back and forward buttons sit before the tabs. The **Details**
  button sits next to the window controls and works while you are viewing a chat or terminal session. The … button
  immediately after the + opens a menu with saved quick commands that apply to the session, **Add command…** with
  a plus icon, and the open session’s available actions: **Open in VS Code**, **Open :5173** (for example, for
  port 5173), and **Sleep**. **Command palette** shows the Ctrl+K shortcut. The app icon, … app menu, and sidebar
  toggle sit together at the top of the sidebar. Ctrl+B collapses or expands the sidebar. When it is collapsed,
  all three appear at the left end of the title bar.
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
  icon (each mode has its own icon, and bypass still asks for two confirmations). The model menu has a **Search
  models** box that ignores accents and one **Default** row that names the model when known. For models with
  reasoning effort, a slider sits at the bottom of the menu. When a context reading is available, the small ring
  next to the model shows how much of the context window is used. Hover over the ring or Tab to it to see the
  tokens used out of the window, such as 108.7k/400k. Send and Stop are round. The host, folder, and branch appear
  below the card. When the composer is narrow, the buttons wrap.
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

## Known limits

- The installer is not code-signed, so Windows SmartScreen may warn before the first run (see Install in the README).
- Termplex and a development build (`npm run tauri dev`) share one data folder and one window: close one before you
  start the other.
- An older Termplex refuses to open data that a newer build changed, and it leaves that data as it is.
- The Agent Console beta stays installed beside Termplex until you remove it; leave **Delete the application data**
  unticked when you do.
- On a remote host (SSH or WSL), a session that cannot be saved removes its worktree but may leave the new branch on
  that host, and a create that fails midway can leave a worktree folder there. Remove them with `git worktree remove`
  and `git branch -d` on that host.
- On a remote host, the Changes tab only shows status and diffs: stage, unstage, discard and commit from there are
  refused. Termplex does not sweep leftover worktrees or branches on a remote host for you; remove them by hand.
- A Terminal session in a Docker container does not reconnect by itself after a drop; press Reconnect.
- Chat sessions start Claude Code without its folder-trust prompt, so a repository's own Claude Code settings, hooks and
  MCP servers load when a Chat session starts. Open only repositories you trust. The **Trust workspace** switch is not
  applied yet.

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
6. Ctrl Shift G opens the Details pane on its Changes tab, which lists the agent's file; clicking it opens the diff in the main area, and ← Back returns to the chat. Its Files tab shows the session's folder without what `.gitignore` hides; clicking a file opens it read-only in the main area (a binary or over-1-MB file says so), and ← Back returns to the chat.
7. Quit with a session that is mid-turn or just created → reopen → that session is Sleeping (the window is back where you left it). A session that had finished its turn comes back as it was, waiting for you; sending a message resumes it.
8. In Team Chat, have the lead assign one task to an actual worker; verify the worker executes it and its result appears in Team Chat.
9. Verify the CPU/RAM chips and Hosts › This computer show live values, including available disk in the machine panel.
10. In Settings › Hosts, confirm the Add host area displays Experimental / Thử nghiệm. Add a disposable test host, then confirm it appears in the list. Use a test target and leave unrelated remote systems alone.
11. Change the default permissions in Settings › Agents, create a new session, and verify it uses that default. Restore the original default afterward.
12. Verify Termplex appears in Windows Settings › Apps.
13. On a clean Windows user account (a standard user, not an administrator, Developer Mode off), install the per-user build, start one Chat and one Terminal session, stage a file and Commit: no console window flashes at any point, and nothing fails for lack of symbolic-link rights.
14. Keep a chat open for 10 minutes while an agent streams. Scroll, type in the composer and switch sessions: the window stays responsive and the streamed reply keeps arriving.
15. In a Terminal session, type a short command: each key appears at once and the command runs normally.
16. Stop a running agent: Termplex responds within one second and shows that the stop was requested. This measures the response to the click, not the time a child process takes to finish shutting down.
17. Check the new look in dark and light themes: Chat, Terminal, Split view, Settings and Database remain readable, including at a small window size.

**Hang drill on the separate smoke build:** deliberately hang the real window, wait for the hung-window
dialog, choose **Reload window / Tải lại cửa sổ**, and verify the window returns with every session still running.
You do not need to make the installed app hang. This drill is run on the separate smoke build before the real-installer
test.

## Separate uninstall check

Uninstalling Termplex from Windows Settings › Apps is a separate manual check. Keep Termplex installed after the smoke checklist; do not run this check during the release smoke run. Removing the old Agent Console beta before installation is the separate preparation described above; leave application-data deletion unticked.
