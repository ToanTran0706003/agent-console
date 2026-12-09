<h1 align="center">
  <img src="docs/assets/readme/icon.png" alt="" width="64" valign="middle" /> Termplex
</h1>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-2bb5e0?style=flat-square" alt="Windows 10 and 11" />
  <img src="https://img.shields.io/badge/agents-Claude%20Code%20%C2%B7%20Codex-555?style=flat-square" alt="Agents: Claude Code and Codex" />
  <img src="https://img.shields.io/badge/built%20with-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-555?style=flat-square" alt="Built with Tauri 2, Rust and React" />
  <img src="https://img.shields.io/badge/status-pre--release-555?style=flat-square" alt="Status: pre-release" />
  <a href="https://github.com/ToanTran0706003/agent-console/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/ToanTran0706003/agent-console/ci.yml?branch=main&style=flat-square&label=CI" alt="CI status" /></a>
</p>

<p align="center">
  <sub>English · <a href="docs/readme/README.vi.md">Tiếng Việt</a></sub>
</p>

<h2 align="center">Many coding agents. One window. Every session in its own worktree.</h2>

<p align="center">
  Termplex runs Claude Code and Codex side by side on Windows. Each session works in its own git worktree, so agents
  never trip over each other. One look tells you which session is working, which is done and which needs you. Answer it
  where it asks, then review its changes before they reach your branch.
</p>

<h3 align="center"><a href="#install"><ins>Install</ins></a> &nbsp;·&nbsp; <a href="#build-from-source"><ins>Build from source</ins></a></h3>

## Features

### Chat or terminal

Run a session as a chat: streamed answers, each tool call as one quiet row that opens on click, finished turns folded
behind one line, file diffs, pasted images, and messages that queue while the agent works. Or run the real CLI in a
terminal. You choose per session.

### Answer where it asks

A session that needs you is marked ◆ in the sidebar, the title bar and the status bar. Its request waits above the
reply box with the exact command. Press A to allow or D to deny, right there.

### Review every change

Each session's work stays on its own branch. The Changes tab lists every file the agent touched, with its diff. Commit
and sync when you are happy with it.

### Side by side

Split view puts every session that is not done in one grid of equal-height cards. Filter to the ones that need you and
work from the keyboard: A allows, D denies, R replies, O opens.

### Agent teams

A lead chat session can start worker sessions, each in its own worktree, once you approve. A pill at the end of the
chat lists the workers and what they need from you, and stops the whole team with two presses.

### PostgreSQL, built in

Browse schemas and tables, run queries (read-only until you allow writes for a connection), read query plans and export
results. Letting an agent read a database is not available yet.

**And more:**

- Terminal sessions on WSL, SSH and Docker hosts, kept alive in tmux; WSL and SSH sessions reconnect after a drop.
  **Experimental in 0.3.0:** they passed the automated tests but have not yet been run on a real host. Please report
  problems in the repository's Issues.
- CPU, RAM and disk for every machine, and your Claude and Codex usage limits, in the status bar.
- A command palette (Ctrl K) for open tabs, sessions, projects and settings.
- Vietnamese and English, dark and light themes, and any installed font. Fonts with full Vietnamese support are listed
  first.

## Supported agents

| Agent | Chat | Terminal |
|---|:---:|:---:|
| [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | ✓ | ✓ |
| [Codex CLI](https://github.com/openai/codex) | ✓ | ✓ |
| A plain shell (PowerShell, Git Bash, WSL) | | ✓ |

Termplex starts the CLIs you already have, signed in with your own accounts. It does not ship or proxy any model.

## What is new in 0.3.0

- A Mac-style interface in light and dark. Each worktree is a workspace with its own tabs in the title bar: its session
  and the files and diffs you open from it. Switching workspace puts nothing to sleep.
- A quieter chat: each tool call is one plain row, and a finished turn folds behind one line.
- A model menu with the agent's real models, only the efforts each model offers, and the Fast and Ultracode switches
  where a model offers them.
- Terminal tabs in every workspace (Ctrl+T), also in a WSL (Ubuntu) worktree, with a question before a running
  command is stopped.
- A new-tab menu on +: start Claude or Codex right in the open worktree, as a chat or a terminal, and pick its model
  and effort first if you like.
- Several agents in one worktree are one sidebar card, with a compact row for each agent's state.
- Quicker under load: five changes reduce the work the window does when many agents stream at once.
- A new session on this computer that cannot be saved leaves no worktree or branch behind.
- Settings in five groups; changes save by themselves.

The full list is in [docs/RELEASE.md](docs/RELEASE.md#release-scope).

## Install

Download `Termplex_0.3.0_x64-setup.exe` and `SHA256SUMS.txt` from the
[public Termplex GitHub Releases page](https://github.com/ToanTran0706003/agent-console/releases); open the 0.3.0 entry.
No GitHub sign-in is needed. The Windows x64 installer installs for the current user without administrator rights.

Before opening the installer, check its SHA-256 in PowerShell from the download folder:

```powershell
Get-FileHash -Algorithm SHA256 .\Termplex_0.3.0_x64-setup.exe
Get-Content .\SHA256SUMS.txt
```

The `Hash` value must match the entry for `Termplex_0.3.0_x64-setup.exe` in `SHA256SUMS.txt` (letter case does not
matter). If it differs, do not run that file; download it again from the Release.

The installer is not code-signed. If Windows SmartScreen warns when you open it:

- **English:** choose **More info** → **Run anyway**.
- **Tiếng Việt:** chọn **Thông tin bổ sung** → **Vẫn chạy**.

If you have the Agent Console beta, follow
[Before installing over the beta](docs/RELEASE.md#before-installing-over-the-beta) first: close all app and development
windows, uninstall the beta, and leave **Delete the application data** unticked. Then run the Termplex installer.

**You need:** Windows 10 or 11 (x64), Git for Windows, and the `claude` or `codex` CLI, signed in. Sessions on other
machines also need WSL or an SSH host with tmux.

## Build from source

The source has no machine-specific paths or user names. Tests run in temporary folders with stand-in agents.
`scripts/portability.test.mjs`, part of `npm run check`, fails if a file contains the home path or git email of the
machine running it.

**Minimum machine:** 4 vCPU, 8 GB RAM (16 GB is comfortable), 30 GB free disk. Rust's `target/` folder grows to
about 18 GB.

| Install once | Notes |
|---|---|
| Windows 10/11 x64 | On Windows Server or LTSC, add the WebView2 Evergreen Runtime (Windows 11 has it) |
| Visual Studio Build Tools 2022 | Workload "Desktop development with C++" (MSVC and the Windows SDK) |
| Rust through `rustup` | `rust-toolchain.toml` pins 1.96; rustup fetches it on the first build |
| Node 22+ and npm | |
| Git for Windows 2.40+ | Includes Git Bash, used when you pick the Git Bash shell |
| `claude` / `codex` CLI | Only to run real sessions. Tests need neither the CLIs nor a sign-in |

```bash
npm ci                    # Tauri CLI
npm --prefix ui ci        # UI libraries
npm run check             # format + clippy + Rust tests + typecheck + UI tests (the first run downloads crates)
npm run tauri dev         # the desktop app
npm --prefix ui run dev   # the UI alone in a browser, on fake data
```

- **Small machines** run out of RAM when Rust builds in parallel. Set `CARGO_BUILD_JOBS=2` and `VITEST_MAX_WORKERS=2`
  before `npm run check`.
- **App data** lives in `%APPDATA%\com.agentconsole.app`. The dev build and the installed app share this identifier,
  so a second launch brings the running window to the front.
- **PostgreSQL 14+** (binaries only) is needed for the database tests. They start a temporary cluster in a temporary
  folder and never touch an existing server. The tests look in `AC_PG_BIN`, then `PATH`, then
  `%ProgramFiles%\PostgreSQL\<newest>\bin`, and skip with a reason when none is found.
- **`AC_LIVE=1`** also runs `crates/ac-core/tests/live_agents.rs` against the real CLIs. That needs a sign-in and uses
  your quota, so it is off by default.
- **`tools/e2e-*.mjs`** drive the real app through Edge/WebView2 with `playwright-core`, which is not a project
  dependency. Each file explains its use at the top.

## Documentation

| Document | What it covers |
|---|---|
| [docs/product/SPEC.md](docs/product/SPEC.md) | The product specification |
| [docs/architecture/ARCHITECTURE.md](docs/architecture/ARCHITECTURE.md) | Architecture, data model and the IPC contract |
| [docs/architecture/PROTOCOLS.md](docs/architecture/PROTOCOLS.md) | The Claude Code and Codex protocols, as recorded |
| [docs/design/](docs/design/) | The design system, the identity and the UI audits |
| [docs/plans/ROADMAP.md](docs/plans/ROADMAP.md) | The roadmap and its tasks (in Vietnamese) |
| [docs/reviews/](docs/reviews/) | Rust, end-to-end, performance and dependency reviews |
| [AGENTS.md](AGENTS.md) | Rules for coding agents (Codex, Claude) working on this repository |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to build, test and send a change |
| [SECURITY.md](SECURITY.md) | How to report a security problem privately |

## License

Termplex is released under the [MIT License](LICENSE).
