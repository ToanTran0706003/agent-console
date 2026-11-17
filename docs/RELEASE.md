# Release 0.1.0 — Agent Console

From the repository root on Windows, with the prepared dependencies and NSIS tooling available:

```sh
node --test "scripts/*.test.mjs"
npm run check
npm run tauri build
```

The build runs `npm --prefix ui run build` before bundling. Versions in
`package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` must match;
`npm run check` checks them first.

Installer: `target/release/bundle/nsis/Agent Console_0.1.0_x64-setup.exe`.
The NSIS installer installs for the current user (`com.agentconsole.app`).

To regenerate icons from the source SVG:

```sh
npm run tauri icon assets/app-icon.svg
```

## Manual smoke checklist

1. Install the per-user build; the Start menu entry opens the app maximized on its first start. Later starts restore the window state left by the user through the window-state plugin.
2. Add a project with Browse.
3. Ctrl N, then create with an empty name → a creature-named session opens.
4. Send a message to Claude → a reply arrives, and the session's title becomes the first words of that message. Its branch keeps the name it was created with.
5. A permission prompt → Allow works.
6. Ctrl Shift G opens the Details pane on its Changes tab, which lists the agent's file; clicking it opens the diff in the main area, and ← Back returns to the chat. Its Files tab shows the session's folder without what `.gitignore` hides; clicking a file opens it read-only in the main area (a binary or over-1-MB file says so), and ← Back returns to the chat.
7. Quit with a session that is mid-turn or just created → reopen → that session is Sleeping (the window is back where you left it). A session that had finished its turn comes back as it was, waiting for you; sending a message resumes it.
8. Uninstall from Settings › Apps.
