# Release 0.2.0 beta — Agent Console

From the repository root on Windows, with the prepared dependencies and NSIS tooling available:

```sh
node --test "scripts/*.test.mjs"
npm run check
npm run tauri build
```

The build runs `npm --prefix ui run build` before bundling. Versions in
`package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` must match;
`npm run check` checks them first.

Installer: `target/release/bundle/nsis/Agent Console_0.2.0_x64-setup.exe`.
The NSIS installer installs for the current user (`com.agentconsole.app`).

To regenerate icons from the source PNG (1024×1024, transparent outside the tile):

```sh
npm run tauri -- icon assets/app-icon.png --ios-color "#013036"
```

## Manual smoke checklist

Run these checks in the installed app using a throwaway local Git repository and its worktrees. Use Claude `haiku`; when using Codex, select `gpt-6.1-sol` with low reasoning effort. Keep this beta installed after smoke testing.

1. Install the per-user build; the Start menu entry opens the app maximized on its first start. Later starts restore the window state left by the user through the window-state plugin.
2. Add a project with Browse.
3. Ctrl N, then create with an empty name → a creature-named session opens.
4. Send a message to Claude → a reply arrives, and the session's title becomes the first words of that message. Its branch keeps the name it was created with.
5. A permission prompt → Allow works.
6. Ctrl Shift G opens the Details pane on its Changes tab, which lists the agent's file; clicking it opens the diff in the main area, and ← Back returns to the chat. Its Files tab shows the session's folder without what `.gitignore` hides; clicking a file opens it read-only in the main area (a binary or over-1-MB file says so), and ← Back returns to the chat.
7. Quit with a session that is mid-turn or just created → reopen → that session is Sleeping (the window is back where you left it). A session that had finished its turn comes back as it was, waiting for you; sending a message resumes it.
8. In Team Chat, have the lead assign one task to an actual worker; verify the worker executes it and its result appears in Team Chat.
9. Verify the CPU/RAM chips and Hosts › This computer show live values, including available disk in the machine panel.
10. In Settings › Hosts, confirm the Add host area displays Experimental / Thử nghiệm. Add a disposable test host, then confirm it appears in the list. Use a test target and leave unrelated remote systems alone.
11. Change the default permissions in Settings › Agents, create a new session, and verify it uses that default. Restore the original default afterward.
12. Verify Agent Console appears in Windows Settings › Apps.
13. On a clean Windows user account (a standard user, not an administrator, Developer Mode off), install the per-user build, start one Chat and one Terminal session, run a git action (Commit or Sync): no console window flashes at any point, and nothing fails for lack of symbolic-link rights (S-HD-3).

## Separate uninstall check

Uninstall from Windows Settings › Apps is a separate manual check. Keep this beta installed after the smoke checklist; do not run the uninstall check during this beta smoke run.
