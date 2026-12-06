# Real-app check of the settings packages (18/11/2026)

Question: does each settings package change what the running app does, not only what it stores?

**Result: 12 of 12 checks pass on the fixed build. The first run found two failures, both fixed on `rust/e2e-perf`:** the Git
branch prefix did nothing for projects that already existed, and the terminal limit refused in English inside the
Vietnamese UI.

## How it was run

- **Build:** `rust/e2e-perf`. The exe was built from a4ddad5; 44b3621 only reformats one SQL string. It is the debug Tauri build with its own identifier `com.agentconsole.e2e` and the product name "Agent Console E2E", so it had its own data folder. The UI came from that worktree's Vite on port 5320. The user's dev app (port 1420, `com.agentconsole.app`) was not touched.
- **Driver:** [`tools/e2e-settings.mjs`](../../tools/e2e-settings.mjs). It connects to WebView2 over CDP (port 9333), drives the real UI (sidebar clicks, typing into xterm) and calls the app's own IPC (`window.__TAURI_INTERNALS__.invoke`). It writes one JSON record per check. Each run starts from an empty app data folder and a fresh fixture repo.
- **Fixtures** (scratch folder, not the user's):
  - a git repo;
  - `CLAUDE_CONFIG_DIR` and `CODEX_HOME` pointed at fixture folders, with one Claude transcript holding 3 × 100 input tokens of model `claude-e2e`;
  - the test build of `fake-agent` set as the Claude path (Settings › Agents). Through `agents_launch.claude.env` it replays the recorded `claude-partial.jsonl` turn, so a chat turn really runs and ends.
- **Evidence beyond the app's own answers:**
  - the xterm DOM: font size, cursor class, and the oldest line still in the buffer;
  - `pty_list`;
  - a marker file written by the configured Open in program;
  - a read-only **copy** of the Windows notification database, to count the toasts the app really showed (`tools/e2e-toasts.py`).
- **Launch** (PowerShell, then `node tools/e2e-settings.mjs` with `E2E_DIR`, `OUT`, `WPN`, `APP_START`; `playwright-core` is not a project dependency):
  ```
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
  $env:CLAUDE_CONFIG_DIR="<fixtures>\claude"
  $env:CODEX_HOME="<fixtures>\codex"
  $env:APPDATA="<fixtures>\appdata"
  Start-Process target\debug\agent-console.exe
  ```
  Build it with `TAURI_CONFIG='{"identifier":"com.agentconsole.e2e","productName":"Agent Console E2E","build":{"devUrl":"http://localhost:5320"}}' cargo build -p agent-console`.

## Results

| Package | Setting changed | What the running app did | First run | Fixed build |
|---|---|---|---|---|
| G2 | Worktree location → `<fixtures>\wt-root` | New session worktree at `wt-root\repo\term-…` | pass | pass |
| G2 | Branch prefix → Custom `e2e`, **project added before the change** | Branch `<git user name>/term-…` (still the Git user name) | **FAIL** | `e2e/term-…` |
| G2 | Branch prefix, project added after the change | `e2e/p2-…` | pass | pass |
| T | Font size 19 | `.xterm-rows` computed `font-size: 19px` | pass¹ | pass |
| T | Cursor style bar | Cursor element `xterm-cursor xterm-cursor-bar` | pass¹ | pass |
| T | Scrollback 1234 | After `for /L %i in (1,1,3000)`, the oldest line kept is `line1728`: 1273 output lines + blank + prompt = 1234 + 41 viewport rows. The default (10 000) would keep `line1`. | pass¹ | pass |
| T | Shell → cmd | The `for /L` loop runs (cmd-only syntax) and the PTY title is `cmd.exe`. A terminal started before the change keeps its shell (PowerShell); that is expected. | pass¹ | pass |
| T | Max terminals = live count (3) | Opening a 4th terminal: no new PTY (3 → 3), session shows Error, flash shown | **FAIL** (flash in English in the vi UI) | "Đã mở quá nhiều terminal (giới hạn 3). Hãy đóng bớt hoặc tăng giới hạn trong Cài đặt." |
| N | Notifications off / on (turn-done on, "only when not focused" off) | A scripted Claude turn ends in `waiting_input`, unread. Toasts in the Windows notification DB with that session's title: **0** when off, **1** when on. | pass | pass |
| E | Open in: `cmd.exe /c echo {path} > marker` | Marker file contains exactly the session's worktree path. An unknown id is refused (`unknown open_in id: missing`). | pass | pass |
| WC | Cleanup rules off → "unchanged" on | Stopped session: kept `no_rule_matched` → listed for removal with reason `unchanged`. Running session: kept `running` both times. | pass² | pass |
| S | Usage stats off → Claude on, scope all | `usage_stats(d7)`: no days while off. Once on, the fixture's `claude-e2e` input = 300. | pass | pass |

¹ The first run reached these checks through Ctrl K, whose first hit for `term-…` is the Terminal settings pane. The probe repeated them by hand (font 19px, bar cursor, cmd, oldest line `line1740` = 1234 + 30 rows) and they pass. The driver now opens sessions from the sidebar.
² The first run looked at the running session only (kept both times). The probe then showed the stopped session moving from kept to removable; the driver now checks both.

The memory used by the E2E app (debug build, dev UI): exe 56 MB plus WebView2 about 480 MB working set over 6 processes.

## Running it against the release build (0.3.0, from M22-T03)

The first runs (18/11) used the debug build with the Vite dev server on port 5320. The release exe serves its page from
the custom protocol (`http://tauri.localhost/`), draws terminals on a canvas, cleans up on a one-day wait, and its scripted
agent needs a loop. The script handles all four; `tools/e2e-settings-lib.mjs` holds the parts that need no browser and
`scripts/e2e-settings.test.mjs` tests them (`node --test scripts/e2e-settings.test.mjs`, also run by `npm run check`).

| What differed | What the script does now |
|---|---|
| **Page match.** `url.includes('5320')` never found the release page. | `isAppPageUrl`: `http(s)://tauri.localhost/…`, `tauri://localhost/…`, or the dev server on 5320. Port 1420 (the user's own dev app), DevTools and `about:blank` are never matched. No one-line copy of the script is needed. |
| **Canvas terminal.** `.xterm-rows` exists only with xterm's DOM renderer; under the default GPU setting (Auto) the release app draws on a canvas. | `t.terminal` sets Settings › Terminal › GPU to **off** for its own terminal (a setting the app already has, no hook added), reads font, cursor, scrollback and shell from the DOM as on 18/11, then puts the setting back. A new record `info.renderer` (always ok) says what the default gives: `canvases` > 0 under Auto when WebGL2 is there. **Scrollback 1234 is now checked in the real app** (`t.scrollback`: oldest kept line against 1234 + viewport rows). |
| **Cleanup preview.** Since 2c28557b the "unchanged" rule waits 86 400 s (`cleanup.rs` `UNCHANGED_AFTER_SECS`), so a session made minutes ago is kept as `no_rule_matched`. | `wc.preview` expects that for "unchanged", and checks the rule that does act at once: with only "merged" on, a stopped session whose branch has no commit of its own is listed with the reason `merged` (`git branch --merged`). A running session stays `running` throughout. |
| **Scripted agent.** The fake Claude exits after one turn, so the second `n.switch` turn ended in `error`. | The script passes `AC_FAKE_LOOP=1` with the fixture through Settings › Agents (`agents_launch.claude.env`), as `tools/e2e-soak.mjs` does; nothing is needed in the app's environment. |

Gap: the terminal is read with the GPU renderer off, so the canvas drawing itself (cell size,
glyphs) is not compared with the DOM one.

### How W1 runs it on the release smoke exe

The smoke exe must use the identifier `com.agentconsole.e2e` (its own data folder, empty at the start), and the machine slot
is held. In PowerShell, from the repository worktree:

```
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
$env:CLAUDE_CONFIG_DIR="<fixtures>\claude"; $env:CODEX_HOME="<fixtures>\codex"; $env:APPDATA="<fixtures>\appdata"
$start = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
Start-Process <smoke>\Termplex.exe          # release exe; no dev server, no 5320
$env:E2E_DIR="<fixtures>\e2e"; $env:OUT="<out>\e2e-settings.json"; $env:WPN="$PWD\tools\e2e-toasts.py"; $env:APP_START=[string]$start
node tools\e2e-settings.mjs *> "<out>\e2e-settings.log"
```

- `E2E_DIR` holds `repo\`, `claude\`, `codex\`, `bin\fake-claude.exe` (a copy of the release `fake-agent.exe`) and
  `claude-turn.jsonl`; `playwright-core` comes from the npx cache (`NODE_PATH` or a local install), it is not a dependency.
- Do not set `AC_FAKE_LOOP` in the app's environment; the script does it per launch.
- PASS = every `rec` line is `PASS` and no `step` error. Expect 15 records: `perf.first_paint`, `info.defaults`,
  `g2.location`, `g2.prefix_existing_project`, `g2.prefix_new_project`, `t.font_size`, `t.cursor_style`, `t.scrollback`,
  `t.shell_cmd`, `info.renderer`, `t.max_terminals`, `n.switch`, `e.open_in`, `wc.preview`, `s.usage_opt_in`.
  `info.renderer` is information: it is always `PASS`; read its `canvases` for the default renderer.
- The run shows one real "turn finished" toast on the desktop (Windows notification database is read as a copy).

## Failures found and fixed

1. **Settings › Git › Branch prefix ignored by existing projects (S-SE-5).**
   - Cause: `projects.rs` copies the global prefix into each project's config when the project is added. Sessions read only the project's copy, so changing the setting changed nothing for the projects already in the app. The pane says the prefix is "for branches created in new worktrees", and the project pane says its own prefix "overrides" it.
   - Fix: `SettingsService::set_inner` moves every project still on the old default to the new one in the same transaction (`json_set … WHERE config_json -> '$.branch_prefix' = old`). A project that chose its own prefix keeps it. `ProjectsChanged` is emitted, so the project pane refreshes.
   - Limit (`ponytail:` in code): a project whose own prefix is exactly the old default follows too. Storing an explicit "inherit" would remove that; it is not needed today.
   - Test: `settings_branch_prefix.rs::g2_changing_the_default_prefix_moves_projects_that_follow_it_and_keeps_overrides`. It failed with `left: GitUsername, right: Custom("e2e")` and passes now.
2. **The terminal limit refused in English (S-SE-3).**
   - Cause: `pty.rs` returns `Too many terminals open (limit N)…`, and the terminal flashed it as is.
   - Fix: `TerminalView` recognises that refusal and flashes `terminal.tooMany` (vi/en). Other core errors are unchanged; that is the C5 contract the UI lead proposed (BOARD 09:41).
   - Test: `TerminalView.test.tsx` "the terminal cap refusal is flashed in the interface language" (S-SE-3).

## Seen, not changed

- A terminal refused by the limit shows the state **Error** with the banner "Tiến trình đã thoát" and Restart, although no process ever started. Restart is offered (not retried here). A dedicated "limit reached" state would be clearer; this is logged for the UI lead, not built.
- The shell, font and the rest of the terminal block apply live to xterm options. The **shell** only applies to terminals started after the change. The pane does not say so.

## Isolation: what this check read outside its fixtures

- The app imports the accounts of an installed copy of the reference app when it first starts (`orca_import`, which looks for the reference app's data folder under `%APPDATA%`). The E2E app therefore copied 4 account rows (paths only) into its own throwaway database. With usage stats on and scope "all", it read **token counts** from those profiles' transcript folders (read-only). No sign-in, sign-out, write or network call was made. The E2E data folder was deleted afterwards.
  - The harness now sets `APPDATA` to an empty fixture folder for the E2E process. Tauri's own data folder uses the Windows known-folder API, not this variable, so it stays isolated. Checked 18/11: `app_data_dir()` is `dirs::data_dir()` + identifier (tauri 2.12.6 `src/path/desktop.rs`), which is `SHGetKnownFolderPath(FOLDERID_RoamingAppData)` (dirs-sys 0.5.0); and a run with `APPDATA` on the fixture still opened the 500 sessions seeded into `%APPDATA%\com.agentconsole.e2e` (PERF.md).
- The scripted chat ran under the imported default account's `CLAUDE_CONFIG_DIR`, but the program was the fake CLI, which reads only its fixture.
- The overnight attempt (~03:00, before the fake CLI was wired in) created terminal-mode Claude sessions, which start the real `claude` in the PTY. One imported profile's `.claude.json` changed at 03:10:30. Other Claude Code sessions run under the same profiles, so the cause cannot be pinned on this check.
- Each run showed one real "turn finished" toast titled `notify-on-…` on the desktop.
