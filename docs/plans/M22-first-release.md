# M22 — Phát hành bản đầu (First release: Termplex 0.3.0) Implementation Plan

The first build of Termplex that people install: one Windows x64 installer, published as a GitHub Release in the
project's repository.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** a user downloads `Termplex_0.3.0_x64-setup.exe` from the Release, installs it without administrator rights,
and works in it; the old "Agent Console" beta's data carries over.
- Asked by the user on 27/11/2026: "làm xong chống đơ -> cập nhật giao diện mới rồi release app trước 1 bản đi nhé",
  then "lý do cần release gấp nên tranh thủ nhất có thể nhé".
- **Decisions (user, 27/11/2026):**
  1. Name **Termplex** (renamed in M20-T01b); the identifier `com.agentconsole.app` stays.
  2. **Unsigned** installer ("Ưu tiên free không có mua gì hết"). Windows SmartScreen warns on first run; the release
     notes say how to go on.
  3. GitHub Release **in the current repository**, which is private: only people with access to the repo can download.
     > NOTE (03/12/2026, CEO decision; the user delegated the choice): the repository has been public since 01/12/2026,
     > so the Release is public and anyone can download it. T01 re-reads the README and `docs/RELEASE.md` wording for
     > this; T05 still publishes only after the user says so.
- **Position:** after M21 (closed by M21-T11) and M20 (closed by M20-T21). Plan written 27/11/2026, before both closed;
  T01 starts when both are closed.
- **Version 0.3.0:** the last tag is `v0.2.0` (21/11/2026, "Agent Console 0.2.0 beta"). The CEO proposes 0.3.0; the
  user may pick another number before T01.

**Not in this release:** code signing; auto-update (the Tauri updater plugin is not in ARCHITECTURE §1); winget or the
Microsoft Store; macOS and Linux builds; a public download page.

**Done criteria:**
- `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` say 0.3.0 (`node scripts/check-version.mjs`),
  and the release commit is the merge commit of T01, whose gate (`npm run check`) was green. The tag `v0.3.0` is made
  on it by the Release (T05).
- The installer is built from that commit in a clean worktree. Its name, size and SHA-256 are recorded, and its files
  say Termplex (installer script, exe version info).
- The CEO's checks on a build of the same commit with a separate identifier pass (T03).
- The user's smoke checklist in `docs/RELEASE.md` passes on the real installer (T04).
- The GitHub Release `v0.3.0` exists, first as a draft. It is published only after the user says so, and it carries the
  installer, `SHA256SUMS.txt` and notes in Vietnamese and English.

**Flags:** outward-facing (a Release is published; once downloaded it cannot be taken back); data (the installed app
shares its data folder with the "Agent Console" beta and with a development build).

**Known limits, stated in the notes:**
- The installed app and a development build (`npm run tauri dev`) use the same identifier, so the same data and one
  window: the single-instance lock brings the running one to the front. Close one before starting the other.
- An app older than the data refuses to open it and shows the startup error; the data is not changed. So 0.3.0 cannot
  open data that a newer development build migrated. Believed from `db::migrate` (`rusqlite_migration` reports a
  database ahead of its migrations); T03 checks it.
- The installer files its folder, Start menu entry and Apps & features entry under the product name. So an "Agent
  Console" beta install stays beside Termplex until the user removes it.

---

### Task M22-T01 (CEO): The release commit

> NOTE (CEO 'Phong cách', 28/11/2026, from M21-T08b): the smoke checklist in `docs/RELEASE.md` names the real-window
> reload check and says that the CEO runs it on the smoke build in T03. The user does not have to make the window hang.

**Files:**
- versions: `package.json`, `package-lock.json` (root entries only), `Cargo.toml` (`[workspace.package] version`, which
  `crates/ac-core` reads), `src-tauri/Cargo.toml` (`[package] version`), `Cargo.lock` (the two workspace entries),
  `src-tauri/tauri.conf.json` (`version`);
- docs: `docs/RELEASE.md`, `README.md` (install section), `docs/plans/ROADMAP.md`, this plan.

**Depends:** M21-T11 and M20-T21 merged.

- `docs/RELEASE.md` becomes "Release 0.3.0 — Termplex":
  - build steps (as today), installer `target/release/bundle/nsis/Termplex_0.3.0_x64-setup.exe`;
  - the smoke checklist of 0.2.0, with the name Termplex and four more checks: a chat that stays responsive for
    10 minutes while an agent streams; a terminal that takes keys at once; Stop answers within a second; the new look
    in dark and light;
  - **Before installing over the beta:** close every Termplex or Agent Console window and the development build;
    remove "Agent Console" in Settings › Apps and **leave "Delete the application data" unticked**.
- `README.md`: an "Install" section: download from the Release, the SmartScreen steps ("More info" → "Run anyway";
  vi: "Thông tin bổ sung" → "Vẫn chạy"), and how to check the SHA-256 (`Get-FileHash`).

- [ ] **Verify:** `node scripts/check-version.mjs`; the merge gate (full, because `Cargo.toml` changes) is green. Done (W2, 06/12/2026): `check-version`, the light checks (greps, lock diff, `cargo metadata --locked --offline`, TRACE check). Pending: the FULL gate, until the CEO's MERGED line.
- [ ] The NOTE records the release SHA: the `MERGED` commit of this task.

### Task M22-T01c (U): Composer layout

**Depends:** T01. **Size:** M.

> NOTE: owner order 06/12/2026: the composer's layout is redone before 0.3.0.

**Design:** message first in the existing soft card; a leading + attachment button, an icon-only permission-mode
button, one plain ghost model-and-reasoning trigger (model name, muted effort, small down chevron), and round 32px
Send/Stop. Each mode has a distinct shield-family icon, an accessible name and tooltip; bypass is visibly destructive
and still requires two confirmations in the menu. Put host/folder/branch below the card and transient status above it.
Below 480px composer width, controls wrap rather than scroll sideways. Use existing tokens, textarea, menus, catalogs
and APIs. Compare hierarchy with the reference app, retaining our own visual identity.

**Files:** `ui/src/features/chat/{Composer.tsx,composer.css,ComposerToolbar.tsx,toolbar.css,AgentControls.tsx,ModeChip.tsx,HintLine.tsx}`;
`ui/src/i18n/{vi.ts,en.ts}`; `ui/src/features/chat/{Composer.look08.test.tsx,Composer.test.tsx,AgentControls.test.tsx,ModeChip.test.tsx}`
and a new adjacent test if needed; `ui/src/ui/Icon.tsx` (four additive original shield icons only),
`ui/src/ui/Menu.tsx` (retain the radio check slot and show a supplied icon after it); this plan and ROADMAP.
No new dependency, shared API, generated binding, IPC, Rust, terminal, sidebar or statusbar change.

- [ ] AC1: at 1536x816 CSS px, device scale 1.25, default chat font, empty resting composer <=128px including its location footer; message
  begins the card, attach first, one model/reasoning trigger; mode distinguishable by icon, bypass flagged by colour.
- [ ] AC2: at 1536x816 and 960x816 CSS px, device scale 1.25, Details closed, and available pane widths 480/360/280px in vi/en, no composer/page
  horizontal scroll; actions wrap and all settings remain keyboard reachable; full location titles and usage available.
- [ ] AC3: working empty shows Stop, working draft shows Send with existing hints; long permission/error/pending-send
  text and recovery actions remain readable above the frame; one status owner; tool clock cleans up on unmount.
- [ ] AC4: preserve slash/@ selection, IME, text/image/file paste/drop/removal, queue edit/resend safeguards, saved
  model/effort/defaults, unsupported-effort reset, two-step bypass and API rejection, draft/session isolation and
  keep-awake in the statusbar. Cover these with targeted regression tests.
- [ ] AC5: before/after FakeApi page screenshots at 1536x816 and 960x816 CSS px, device scale 1.25, zoom100%, Vietnamese,
  dark/light, matching fixtures/Details/font: empty, four-line draft with image/file, working empty/draft, long
  error/permission, narrow model/reasoning menu. Details stays closed; an extra narrow shot records the existing
  shell overlay limit. PNGs are 1920x1020 and 1200x1020. Record actual region height and scrollWidth/clientWidth,
  not CSS arithmetic alone (owner order 06/12/2026: laptop screen).
- [ ] AC6: independent review of screenshots confirms fewer persistent controls, input-first hierarchy, equal round
  primary actions, clear contrast/focus/bypass warning, and no cropped actions. Source comparison with the reference
  app is evidence for hierarchy only; no claim of a live pixel comparison.
- [ ] AC7: targeted red assertion evidence precedes code; full UI tests, typecheck, TRACE and version check pass;
  no dependency/core/binding change. Docs commit: version, Node script tests and TRACE checks. Intentional red test
  commit is allowed; Rust checks are excluded for this UI-only task (CEO decision 06/12/2026).

### Task M22-T01d (R): Remote-host fixes (quick terminal, sign-in preflight, WSL disk)

**Depends:** T01 release baseline at `14b3c651` and CEO approval of this paragraph before implementation.

> NOTE: owner order 06/12/2026: VM Terminal sessions must work before 0.3.0.

- [x] **K1 (S-RS-26, S-VM-13):** Terminal nhanh opens the user's login shell in the host work folder through the
  existing Blank Terminal tmux launch path. Reuse its login-shell resolution, fallback, guarded work directory
  and interactive transport. Keep the current quick panel and PTY lifetime, with an isolated tmux session that
  ends with the quick terminal. Red first: `quick_terminal_argv_uses_blank_login_shell` for WSL and SSH.
- [x] **K2 (S-VM-9):** Run `claude auth status` and `codex login status` with the same native executable discovery and
  `host_argv` transport as preflight, inside the bounded probe. Discard both output streams. Use exit 0 for
  signed in, 1 for signed out, and leave the result unknown on a timeout or unexpected status. Sign-in gates only
  sessions selecting that agent, with localized Create errors for signed-out and unknown results; Blank Terminal skips it.
  Missing CLIs keep the existing behavior. Red first:
  `preflight_checks_remote_sign_in` with signed-in, signed-out, missing, and timeout fixtures.
- [x] **K5 (S-VM-9):** A WSL preflight caps its work-folder free space by the free space on the Windows drive
  that holds the named distro's virtual disk. Read `DistributionName` and `BasePath` from the Lxss registry with
  the existing read-only `reg.exe query` pattern. Reuse the distro record parser if approved. This uses the
  existing Windows tools and avoids using the guest's virtual disk capacity as the physical drive's capacity.
  A missing or unmappable BasePath leaves free space unknown. Red first:
  `windows_drive_of_a_path` with D: and C: fixtures, including a verbatim path.
  [Microsoft WSL disk documentation](https://learn.microsoft.com/en-us/windows/wsl/disk-space#how-to-locate-the-vhdx-file-and-disk-path-for-your-linux-distribution)
- [x] **Verify:** fake runners and fixtures only. Run Rust formatting, workspace Clippy, ac-core and agent-console
  tests. Run the UI checks if reason strings or generated bindings change. The real-host check stays with the CEO.

**Files:** this plan, `docs/plans/ROADMAP.md`, `crates/ac-core/src/sessions/terminal.rs`,
`crates/ac-core/src/hosts/preflight.rs`, and their tests. K2 uses the existing `Preflight` shape. The reason
allowlists in `ui/src/features/settings/panes/hosts/index.tsx` and `ui/src/features/create/CreateWorktreeDialog.tsx`
and the translations in `ui/src/i18n/settings/vm21.{vi,en}.ts` need a reason-only exception. K5 requests a
visibility-only exception in `crates/ac-core/src/ops/wsl.rs` to reuse its registry lookup pieces.

**Scope excludes:** the remote Changes mutation and cleanup sweep gaps (K3/K4).

### Task M22-T01g (D): Release text for the changes after the release commit

**Depends:** T01c, T01d, T01e, T01f (merges last, before the new release sha). **Size:** S.

> NOTE: owner order 06/12/2026: 0.3.0 is on hold; the release text must describe what the build will contain.

- [ ] CHANGELOG.md (Vietnamese) and docs/RELEASE.md (English) describe, in user words and without task ids: the composer
  layout (T01c), the three remote-host fixes (T01d), the window re-create on **Tải lại cửa sổ** (T01e) and the
  **Tự kết nối lại** switch (T01f). The T01e and T01f lines carry an HTML comment `<!-- needs M22-T01e merged -->` or
  `<!-- needs M22-T01f merged -->`; if one task does not land, its line is deleted before the release.
- [ ] Known limits say: remote Changes is read-only (stage, unstage, discard, commit refused); no sweep of leftover
  worktrees or branches on a remote host; a Docker container Terminal session does not reconnect by itself after a drop
  (`remote_terminal_exit_state` and `transport_dropped` in `crates/ac-core/src/sessions/terminal.rs` cover SSH exit 255 and a
  non-zero WSL exit only; SPEC S-UB-13).
- [ ] README.md and docs/readme/README.vi.md keep "Terminal sessions on WSL and SSH hosts, kept alive in tmux and
  reconnected after a drop" (true for SSH and WSL in the code); Docker is added only after the real-host check (T03b).
- [ ] The GitHub Release notes draft carries the same text (vi + en, `<SHA-256>` kept).
- [ ] Light checks: `node scripts/check-version.mjs`, `node scripts/traceability.mjs --check`, and a grep of the diff for
  home paths, user names, e-mail addresses, private ids and the competitor's name.

**Files:** `CHANGELOG.md`, `docs/RELEASE.md`, `README.md`, `docs/readme/README.vi.md`, this plan, `docs/plans/ROADMAP.md`.

### Task M22-T02 (CEO): Build the installer

**Depends:** T01. **Disk:** at least 15 GiB free on C: (a release build needs about 6 GB).

- [ ] Worktree `agent-console-wt/m22-release` at the release SHA, target dir `C:\ac-m22-targets\release`; `npm ci`,
  `npm --prefix ui ci`, `npm run tauri build`.
- [ ] Record in this task's NOTE:
  - the installer's path, size and SHA-256 (`Get-FileHash -Algorithm SHA256`);
  - from `target/release/nsis/x64/installer.nsi`: the install folder, the uninstall key and the main binary name
    (this proves or corrects M20-T01b's belief that the exe keeps its Cargo name);
  - the exe's `VersionInfo` (`ProductName`, `FileDescription`, `ProductVersion`): Termplex 0.3.0.
- [ ] Copy the installer and `SHA256SUMS.txt` to `Desktop/agent-console-files/release/0.3.0/`.

### Task M22-T03 (CEO): Check the release build on its own data

**Depends:** T02.

> NOTE (CEO 'Phong cách', 28/11/2026, M21-T08b's manual box, user order 28/11 14:55): on the smoke build, freeze the
> window on purpose (for example an endless loop sent through CDP) and wait for the hung-window dialog. Click Tải lại cửa
> sổ, then check that the window comes back and that every session is still running. Record the result in this task's
> NOTE and in the S-RS-22 line of TRACEABILITY.

> NOTE (CEO 'Phong cách', 30/11/2026, M21's speed gaps): the user accepted M21-T10b's five missed budgets on 30/11
> ("ok"). Under the full freeze load (ten chats, three terminals) the 3-minute run is judged against T10b's numbers in
> PERF.md, not against the budgets: none may be worse. Then a light run, `MODE=freeze MINUTES=3 CHATS=3 TERMS=1`, must
> meet every budget in `FREEZE_LIMITS` (`tools/e2e-soak.mjs`). A budget missed in the light run blocks the release: it
> goes to a lane as a fix task, and T03 runs again.

The CEO never runs the real installer: it would use the user's `com.agentconsole.app` data.

- [ ] Build the same commit with a separate identifier, as PERF.md does for its release runs:
  `TAURI_CONFIG='{"identifier":"com.agentconsole.smoke","productName":"Termplex Smoke"}' cargo build --release -p agent-console --features tauri/custom-protocol`
  (same target dir as T02).
- [ ] Run `tools/e2e-settings.mjs` on it with the fake agent (`docs/reviews/E2E_SETTINGS.md`): every check PASS. Then a
  3-minute `MODE=freeze CHECK=1` soak (`tools/e2e-soak.mjs`), no worse than M21-T10b, and a 3-minute light run
  within the budgets (NOTE above).
- [ ] Check by screenshot: title bar and About say Termplex 0.3.0; no console window opens at start, on a chat turn or on
  a git action.
- [ ] Newer data: copy the smoke build's database, set `PRAGMA user_version` one above the latest migration, start the
  smoke build on it: the startup error shows, and the file's bytes are unchanged afterwards (SHA-256 before and after).
- [ ] Hard stop and reopen (PM-14, added 03/12/2026: the first public release must come back cleanly after a crash).
  On the smoke build, with two fake-agent chats (one Working, one waiting
  for you), one terminal and a draft typed in the message box:
  1. end the smoke process tree with `taskkill /F /T /PID <pid>` (only the smoke build's PID, recorded at start);
  2. start the smoke build again;
  3. check:
     - every session is listed again with its title, transcript and worktree;
     - the Working one ends in a settled state, with no session stuck "running";
     - the draft is back (S-RS-17);
     - no second worktree or branch was made (`git worktree list`, `git branch`);
     - `PRAGMA integrity_check` returns `ok` on the smoke database.

  Record the result in this task's NOTE. A failure blocks the release and becomes a lane fix task.
- [ ] Remove the smoke build's data folder (`%APPDATA%\com.agentconsole.smoke`, `%LOCALAPPDATA%\com.agentconsole.smoke`)
  and its exe copies.

### Task M22-T03b (CEO + lane): Terminal sessions on real WSL, SSH and Docker hosts

> NOTE (owner order 06/12/2026): VM Terminal sessions must work before 0.3.0. 0.3.0 is on hold until Terminal
> sessions (Claude, Codex and Blank, in tmux) work on real WSL, SSH and Docker hosts. Chat on a remote host is not in
> scope.
> NOTE (where it runs, CEO 06/12/2026): this computer has no WSL. The real-host check runs on **the second Windows
> machine that has WSL** (the owner's other machine, where the Codex lanes run), and a Codex lane executes it with the
> team's runbook (kept outside the repo). WSL is already installed there: no install step and no reboot. The owner's existing
> distros on that machine are never touched. Machine paths are variables of the runbook (`<TP_ROOT>`, default
> `D:\termplex-test`; the drive may differ there) and are set from that machine's inventory.
> NOTE (owner decisions, 06/12/2026): the team builds its own distro **`ac-test-termplex`** under `<TP_ROOT>`; the owner signs Claude and Codex in inside it once and the
> container shares that home; the owner pastes one `Host termplex-ssh` block into `~/.ssh/config` (the team writes the
> text and never touches `~/.ssh`); Docker Engine runs inside the distro and one standalone `docker.exe` sits on D: (no
> Docker Desktop); the owner clicks the three VS Code checks (W20, S14, D12). The owner's own distros are never touched
> and the team never opens a credential file.
> NOTE (scope of the fixes): K1 (Terminal nhanh runs the login shell), K2 (preflight checks sign-in) and K5 (the WSL
> free-disk figure uses the distro's drive) are fixed first by M22-T01d. K3 (on a remote session Changes only shows status
> and diffs; stage, unstage, discard and commit are refused) and K4 (a failed remote create can leave a worktree folder
> or branch; no cleanup sweep) are Known limits of 0.3.0 and are stated in the release text.

**Goal:** every check below passes on the smoke build of the release commit, or carries a CEO ruling; the release text
says only what passed.

**Depends:** T01c (the composer layout), T01d (K1, K2, K5), T03 (the smoke build of the same commit), and the owner's
steps. A code fix found here goes to `main` as a task of its own; then T01 to T03 run again on the new commit, and this
task runs again. T04 waits for this task.

**Disk:** 15 GiB free on the drive of `<TP_ROOT>` for the distro, images and repos.

**Flags:** the owner's second machine (one block in `~/.ssh/config`; one downloaded `docker.exe`); about 15 short
Claude and Codex turns on the owner's subscription.

**Files:**
- this plan (NOTE lines, ticks) and `docs/plans/ROADMAP.md`;
- `docs/product/TRACEABILITY.md` (the S-VM-9 to S-VM-13 accepted-gap lines, then regenerated);
- after the verdict, `README.md`, `docs/RELEASE.md` and `CHANGELOG.md`, through a repeat of T01.
- The runbook, the driver scripts and the lane's records are the team's own and stay outside the repo.

**Rules for this task (they lift the worker NEVER list only as far as written here):**
- The lane may run `wsl.exe` only as `-l -v`, `-d ac-test-termplex …`, `--terminate ac-test-termplex`,
  `--import ac-test-termplex …` and `--unregister ac-test-termplex`.
- `ssh` only to `termplex-ssh`; `docker` only through the test `DOCKER_HOST`.
- Never `wsl --shutdown`, and never another distro.
- Never a file in `~/.ssh`: that is the owner's hand.
- Never `~/.claude`, `~/.claude.json` or `~/.codex`, in the distro or in the container.
- Never print a command line: checks on the host read only `comm`, tmux output and git output.
- App pictures: CDP `Page.captureScreenshot` only.

- [ ] **Owner:**
  - the `.wslconfig` memory cap (4 GB, 4 CPUs), only if the owner agrees: it is a file in their home and needs a restart
    of WSL that would stop their own distros, so it is not done without their word;
  - the `Host termplex-ssh` block in `~/.ssh/config`, after the SSH step below;
  - the three VS Code checks W20, S14 and D12.
- [ ] **Distro:**
  - the drive of `<TP_ROOT>` must be NTFS;
  - import the official Ubuntu 24.04 WSL image as `ac-test-termplex` into `<TP_ROOT>\wsl` (record the image's
    SHA-256 from its published checksum file);
  - `/etc/wsl.conf`: systemd on, default user `tester`;
  - packages: git, tmux, openssh-server, docker.io, procps, iproute2, curl, ca-certificates, python3;
  - `tester` in the docker group;
  - `~/.local/bin/claude` and `~/.local/bin/codex`, with their versions recorded;
  - work folders `~/tp-work-{wsl,ssh,docker}`;
  - repos cloned from `<TP_ROOT>\repo`, plus `~/repos/big-wsl` (about 30 000 files).
- [ ] **Owner sign-in,** once, in the owner's own window: `claude` (first-run screens, sign-in, `/exit`), then
  `codex login --device-auth`, then `claude auth status` and `codex login status`. The lane sees versions in Readiness, never
  the account.
- [ ] **SSH:**
  - sshd on 127.0.0.1:2222, key login only, `AllowUsers tester`;
  - key made with the app's Tạo khoá SSH (check S01) and installed with the command it shows;
  - the owner adds the alias block;
  - `known_hosts` goes to `<TP_ROOT>/ssh/`.
- [ ] **Docker (engine in the distro, `docker.exe` over SSH):**
  - Docker Engine on in the distro;
  - image `termplex-ctr:1` (git, tmux, procps, iproute2, python3; user `tester` uid 1000);
  - `termplex-ctr` running with the home shared, `127.0.0.1:18080:8080`, 2 CPUs and 2 GB;
  - `termplex-ctr-off` stopped;
  - static `docker.exe` in `<TP_ROOT>\bin`;
  - `docker version` with the smoke environment shows both a client and a server.
- [ ] **Smoke app:**
  - the T03 smoke build, with its own identifier (never `com.agentconsole.app`);
  - a fresh data folder, CDP on 9333;
  - `<TP_ROOT>\bin` first in its `PATH` and `DOCKER_HOST=ssh://termplex-ssh`, in its environment only;
  - the Windows project `<TP_ROOT>\repo`, mapped per host in the create dialog.
- [ ] **Checks** W01–W27, S01–S17, D01–D13 and A01–A06 (`#### Checks` below), in the order given there.
- [ ] **Verdict NOTE:** the result table. Every FAIL becomes a fix task on `main` or a CEO ruling (Known limit).
- [ ] **Release text:** the remote lines of README, RELEASE.md and CHANGELOG say only what passed (repeat of T01); K3 and
  K4 stay Known limits.
- [ ] **TRACEABILITY:**
  - the S-VM-9, S-VM-10, S-VM-11 and S-VM-13 gap lines say what was verified on real hosts and what stays open;
  - regenerate, then `node scripts/traceability.mjs --check`.
- [ ] **Teardown:**
  1. The smoke app is stopped and its data removed.
  2. The owner signs out in the distro.
  3. `wsl --terminate ac-test-termplex`, then `wsl --unregister ac-test-termplex`; `wsl -l -v` must list it before and
     must not list it after.
  4. `<TP_ROOT>` is deleted.
  5. The alias block leaves `~/.ssh/config` (by the owner).

  Never: another distro, WSL itself, `.wslconfig` (unless the owner asks), `%APPDATA%\com.agentconsole.app`, any other
  file of `~/.ssh`, or `wsl --shutdown`.

#### Checks

Mode: **A** automated (CDP plus host commands), **S** semi (CDP drives the app, the CEO judges a CDP screenshot),
**owner** done by the owner in their own window. What the host shows decides, not the screen: the release app draws the
terminal on a canvas, so terminal output is read with `tmux capture-pane -p` on the host. Notation: `<sock>` =
`ac-<session UUID>`; `<name>` = `ac-<last 8 hex>`. Each check gets one record: PASS, FAIL or NOT RUN, with its evidence kept
by the team (outside the repo).

##### WSL host (27)

- [ ] **W01** [A] (S-VM-8, S-VM-2) Detect. PASS: Settings › Hosts › Phát hiện lists `ac-test-termplex` once, disabled, as a WSL distribution marked "Thử nghiệm". `wsl -l -v` shows the same state before and after: a stopped distro stays Stopped.
- [ ] **W02** [A] (S-VM-8, S-VM-9) Enable it, set work folder `/home/tester/tp-work-wsl`, click Kiểm tra máy. PASS: Readiness shows git, tmux, Claude and Codex with the same versions recorded inside the distro, a free-GiB figure and "Ready for sessions". The free-GiB figure is the one of the drive that holds the distro (the drive of `<TP_ROOT>`), as T01d fixes K5. Claude and Codex show their sign-in state (T01d, K2). The team never signs out or reads a credential file, so a signed-out host is covered by T01d's fixtures only.
- [ ] **W03** [A] (S-VM-9) Failure reasons, one at a time, each undone afterwards. PASS: (a) work folder renamed → "Create the work folder on the host."; (b) `/usr/bin/tmux` moved aside (root) → "Install tmux on the host."; (c) `~/.local/bin/codex` renamed → a Codex create is refused with the missing-CLI message (vm22.missingCli), and Readiness shows Codex as Unavailable even if Windows has one (the interop hit does not count). In each case no session row and no worktree appear.
- [ ] **W04** [A] (S-VM-2, S-UB-1) Stopped distro. PASS: After `wsl --terminate ac-test-termplex`, keep the row and the panel on screen for 2 min. The row says "đã dừng" with no CPU or RAM figures, and `wsl -l -v` stays Stopped the whole time: the app never boots it.
- [ ] **W05** [S] (S-VM-2, 3, 5) Numbers while it runs. PASS: The row shows "CPU n% · RAM n%" and updates. The panel shows per-core bars, RAM, swap, disks (pseudo file systems hidden), network rx/tx and uptime, and after 2 min the sparkline has points. Info shows OS, kernel, "WSL2", the WSL version, and the `.wslconfig` limits if OD-1 set them.
- [ ] **W06** [A] (S-VM-10, S-VM-11) Claude Terminal session (repo mapped to `~/repos/demo-wsl`). PASS: On the host, `~/tp-work-wsl/ac-wt-<worktree id>` exists and appears in `git -C ~/repos/demo-wsl worktree list`, and its branch exists. `tmux -L <sock> has-session -t =<name>` exits 0. `capture-pane` shows Claude's screen. After its trust question is answered, the prompt "Reply with the single word PONG" gets PONG back.
- [ ] **W07** [A] (S-VM-10, S-VM-11) Codex Terminal session. PASS: Same as W06, with Codex.
- [ ] **W08** [A] (S-RS-25, S-RS-26, S-RS-23) Blank Terminal session. PASS: `echo $0` prints `-bash`. An alias added to tester's `~/.bashrc` works. `env | grep TMUX` prints nothing. Typing `tmux` starts the user's own tmux with no "nested" error, and one Ctrl+B, then d, detaches back.
- [ ] **W09** [A] (S-RS-3) Typing and size. PASS: `echo tp-<nonce>` + Enter shows up in `capture-pane` within 1 s. After a window resize, `stty size` matches `#{pane_width}x#{pane_height}`. Ctrl+C ends `sleep 100` and `$?` is 130.
- [ ] **W10** [A+S] (S-UB-12) tmux tuning. PASS: `show-options` on `<sock>`: status off, history-limit 50000, window-size latest, prefix None. After `seq 1 3000` the wheel scrolls back (`#{pane_in_mode}` = 1) and a key leaves copy mode. Xoá lịch sử cuộn (two presses) sets `#{history_size}` to 0 and keeps the screen. With "Chọn chữ không cần Shift" on, a drag selects text in `vim -c 'set mouse=a'`.
- [ ] **W11** [A] (S-VM-10) Changes. PASS: After `echo x >> README.md` in W08's pane, Changes lists README.md with the right diff. Then press Stage and record what happens. Known limit K3: the expected result is "Thao tác này cần một worktree trên máy này" and nothing staged on the host (`git status --porcelain`); record it as the Known limit, not as a FAIL.
- [ ] **W12** [S] (S-VM-10) Files tab. PASS: It lists the worktree's files while the distro runs. With the distro stopped it does not start it (`wsl -l -v` stays Stopped).
- [ ] **W13** [A] (S-VM-11, S-UB-13, S-GL-7) Connection drop, automatic reconnect. PASS: On the host, find the client with `tmux -L <sock> list-clients -F '#{client_pid}'` and `kill -KILL` it. Within 2 s: "Mất kết nối · tự nối lại sau 5 giây", a grey card (not orange), the screen dimmed with no cursor, and a key typed meanwhile is not in `capture-pane`. Within about 7 s it is attached again (one client) with the screen intact.
- [ ] **W14** [A] (S-VM-11, S-UB-13) Automatic reconnect turned off. PASS: Turn Settings › Hosts › Tự kết nối lại off and repeat W13. The card shows "Mất kết nối" with Kết nối lại and needs you; no client appears for 60 s; Kết nối lại attaches. Turn the setting back on.
- [ ] **W15** [A] (S-VM-11) App restart. PASS: Close the smoke app normally. The tmux sessions are still alive on the host. After the start, no client attaches for 60 s, and each remote session offers Kết nối lại. A click brings back the old screen (PONG still visible), with Claude still at its prompt.
- [ ] **W16** [A] (S-VM-11; the release must come back cleanly after a crash, as in the M22-T02 hard-stop check) Hard stop. PASS: Same as W15, but stop with `taskkill /F /T /PID <smoke pid>` (the smoke build's own PID). `PRAGMA integrity_check` returns ok.
- [ ] **W17** [A+S] (S-UB-1, 2, 3, 4, S-OPS-3) Lost and restore (run last, see order). PASS: Stop the distro with Settings › Hosts › WSL › Dừng (the confirm names the sessions that will be lost) or with `wsl --terminate`. W06, W07 and W08 are listed as lost with "WSL đã dừng"; the Hosts row says "Phiên đã mất · 3"; Ctrl K lists them. The button reads "Khởi động WSL ac-test-termplex và khôi phục tất cả". After it, Claude resumes its own conversation (the PONG exchange is on the restored screen), Codex likewise, and Blank gets a fresh shell; each reports "restored". A second click changes nothing.
- [ ] **W18** [A] (S-VM-12) Ports. PASS: Run `python3 -m http.server 8765 --bind 127.0.0.1` in W08's pane. The panel lists 8765 within 25 s. Mở's target is http://localhost:8765, and a fetch from Windows returns 200. The port leaves the list within 25 s after the server stops. Optional: the owner clicks Mở once to see the default browser open.
- [ ] **W19** [A] (S-VM-13, S-RS-26) Terminal nhanh. PASS: By the SPEC: a shell opens in `~/tp-work-wsl` and `echo $0` shows the login shell. After T01d (K1) it is the login shell: `echo $0` prints `-bash`. After closing it, no process is left (`ps -u tester -o comm` before and after).
- [ ] **W20** [owner] (S-VM-13, S-VI-7) VS Code. PASS: "Mở trong VS Code" opens VS Code connected to WSL `ac-test-termplex` at the worktree. Ctrl+click on a `file:line` printed in the terminal opens that line.
- [ ] **W21** [A] (S-VM-10) Delete. PASS: Delete W07 keeping its branch, and W08 deleting its branch. In both: the tmux session is gone (`has-session` exits 1), the folder is gone and it is not in the worktree list. The branch is kept or deleted as chosen.
- [ ] **W22** [A] Failed create (the published Known limit for a failed remote create). PASS: Project "big" is mapped to `~/repos/big-wsl`. Click Create for a Blank session, poll the host every 100 ms for a new `ac-wt-*` folder, hard-stop the smoke app as soon as it appears, then restart it. The app starts cleanly and has no session row for it. Record what is left on the host (`ls`, worktree list, branch list); leftovers are the Known limit already published (docs/RELEASE.md, Known limits). The team then removes them by hand.
- [ ] **W23** [S] (S-VM-4) Usage figures. PASS: Details of a remote session shows "—" for CPU and RAM. The panel of a remote host has no top-sessions block.
- [ ] **W24** [A] (S-UB-9, 10, 15) Watchdog. PASS: In a Blank pane, copy `/bin/sleep` to `/tmp/tp/rustc` and start 7 of them. Within 40 s a finding appears for more than 6 `rustc` processes, attributed "thuộc <title> (Blank)". Đóng băng on that tree: all show `T` in `ps -o stat= -C rustc` and the card says "Đã đóng băng". Chạy tiếp: back to `S`. Dừng (two presses): they are gone. The log has one line per action and no command line.
- [ ] **W25** [S] (S-UB-11) Limits. PASS: A RAM limit of 1 MB on W06 gives the amber "Vượt giới hạn RAM" chip and one notification. Nothing is stopped or frozen.
- [ ] **W26** [S] (S-UB-6) Health. PASS: The panel shows PRETTY_NAME (Ubuntu 24.04…), reboot-required, updates (security and other) or "—", failed units and disks, with no error.
- [ ] **W27** [A] (S-VM-7) Probe cost. PASS: Count the smoke app's child `wsl.exe` processes by parent PID and image name only. A probe child exists while the row or panel is visible. It is gone 30 to 40 s after the panel is closed and the window minimized, and comes back when the window is shown.

##### SSH host (17)

- [ ] **S01** [S] (S-UB-14) Key helper (name `termplex-key`). PASS: The no-passphrase warning shows before the key is made. The key files are in the smoke data folder `ssh\`, and `icacls` shows read access for the current user only. The install command, run in the distro as tester, prints OK and adds one line to `authorized_keys`. The config block is shown.
- [ ] **S02** [A] (S-VM-8) Alias. PASS: Once the OD-2 block exists, Add SSH host lists `termplex-ssh` (Host names only). Adding it gives an enabled row; work folder `/home/tester/tp-work-ssh` is saved.
- [ ] **S03** [A] (S-VM-9, S-VM-7) Readiness. PASS: Versions, free space and "ready" show, and no window or prompt appears (BatchMode). With sshd stopped (`systemctl stop ssh.socket ssh`): "The host could not be reached." within 12 s. With sshd started again: ready.
- [ ] **S04** [S] (S-VM-2, 3, 5, S-UB-6) Numbers, info, health. PASS: As W05 and W26, read over ssh.
- [ ] **S05** [A] (S-VM-10, 11, S-RS-25, 26) Claude, Codex and Blank sessions. PASS: The PASS rules of W06 to W08, with `~/repos/demo-ssh` and `~/tp-work-ssh`.
- [ ] **S06** [A] (S-RS-3, S-UB-12) Typing and tmux tuning. PASS: As W09 and W10, over `ssh -tt`.
- [ ] **S07** [A] (S-VM-10) Changes. PASS: As W11. The Files tab is not offered (it is for WSL only).
- [ ] **S08** [A] (S-UB-13) Connection drop. PASS: `pkill -KILL -u tester -x sshd` ends tester's SSH connections; the listener stays. PASS as W13: it re-attaches by itself within about 7 s. Run it before any Docker session exists, because under D2-ssh Docker also travels over SSH.
- [ ] **S09** [A] (S-UB-13) Host down. PASS: Stop the listener, then drop the connection as in S08. The countdown goes 5 → 15 → 30 s; Thử ngay fails and retrying goes on; once sshd starts, the next retry attaches. Then, on another drop, Dừng tự nối turns the card to needs-you with Kết nối lại.
- [ ] **S10** [A] (S-VM-11) App restart. PASS: As W15.
- [ ] **S11** [A] (S-UB-1, 2) Ended or lost. PASS: (a) `tmux -L <sock> kill-server` on the SSH Blank session: "Phiên đã kết thúc", not lost (same boot). (b) At the very end, together with W17: while the distro is down, the SSH sessions show disconnected. When it is up again, each is either lost ("Máy đã khởi động lại", if the VM's boot id changed) or ended (same boot). Record which, and the boot ids the app stored.
- [ ] **S12** [A] (S-VM-12) Port through a forward. PASS: Run `python3 -m http.server 8766 --bind 127.0.0.1` in an SSH Blank session. The port is listed. Mở's IPC returns a local port, and http://127.0.0.1:<local>/ returns 200. The forward is an `ssh.exe` child of the app. After the app closes no such child is left, and at the next start no forward is made by itself.
- [ ] **S13** [A] (S-VM-13, S-RS-26) Terminal nhanh. PASS: As W19 (T01d, K1).
- [ ] **S14** [owner] (S-VM-13) VS Code Remote - SSH. PASS: Opens `termplex-ssh` at the worktree.
- [ ] **S15** [A] (S-VM-10) Delete. PASS: As W21.
- [ ] **S16** [A] (S-UB-10) Watchdog. PASS: As W24: the finding, plus one Đóng băng and one Chạy tiếp.
- [ ] **S17** [S] (S-VM-4, S-UB-11) Usage figures and limits. PASS: "—" as in W23, and the limit chip as in W25, over ssh.

##### Docker host (13)

- [ ] **D01** [A] (S-VM-8) Picker. PASS: Add Docker container lists `termplex-ctr` and not the stopped `termplex-ctr-off`.
- [ ] **D02** [A] (S-VM-9) Work folder and Readiness. PASS: Work folder `/home/tester/tp-work-docker`. Readiness shows git, tmux, Claude and Codex versions (from the shared home) and "ready".
- [ ] **D03** [S] (S-VM-2, 5, S-UB-6) Numbers and info. PASS: The row shows CPU and RAM. Info shows "Container", the container's limits (2 CPUs, 2 GB) and the engine's resources. Health shows "—" where the Ubuntu files are missing, with no error.
- [ ] **D04** [A] (S-VM-2) Stopped container. PASS: After `docker stop termplex-ctr`, the row says "đã dừng" and the container stays exited for 2 min with the row visible. `docker start` brings the numbers back.
- [ ] **D05** [A] (S-VM-10, 11) Claude, Codex and Blank sessions. PASS: As W06 to W08, with tmux inside the container and attach through `docker exec -it`.
- [ ] **D06** [A] (S-UB-12) Typing and tmux tuning. PASS: As W09 and W10 (S-UB-12: "Docker container sessions get the same").
- [ ] **D07** [A] (S-VM-11) Connection drop. PASS: Kill the tmux client inside the container. The card shows "Mất kết nối" with Kết nối lại and does not retry by itself (S-UB-13 names SSH and WSL only; terminal.rs:527-530). A click attaches.
- [ ] **D08** [A] (S-VM-11) App restart. PASS: As W15.
- [ ] **D09** [A] (S-VM-11) Container restart. PASS: After `docker restart termplex-ctr`, the sessions end ("Phiên đã kết thúc" or exited) and nothing appears in the lost list. Kết nối lại does not create a new tmux (it checks `has-session` first).
- [ ] **D10** [A] (S-VM-12) Published port. PASS: Run a server on 8080 in a container Blank session. The panel lists 18080 (published ports only), and a fetch of http://localhost:18080 returns 200.
- [ ] **D11** [A] (S-VM-13) Terminal nhanh. PASS: As W19.
- [ ] **D12** [owner] (S-VM-13) VS Code, attached container. PASS: Best effort (PROTOCOLS:472).
- [ ] **D13** [A] (S-VM-10) Delete. PASS: As W21.

##### App level (6)

- [ ] **A01** [S] (S-SB-2) Sidebar Hosts. PASS: One row per enabled host, with its session count and running dot. A click filters the list to that host.
- [ ] **A02** [A] (S-VM-10, §0) Create dialog. PASS: Only enabled hosts are offered. Chat mode, or a team lead, on a remote host is refused with "This session requires a local host". A disabled host is not offered.
- [ ] **A03** [A] (S-SE-10, M19) No console windows. PASS: No console window appears during W06, S05, D05 or W17 (the window watch of M22-T03).
- [ ] **A04** [A] (S-VM-8) Remove a host. PASS: A host that still has sessions cannot be removed ("used by sessions or projects"). Once its sessions and repo mapping are gone, Remove deletes only the row; the distro, container and alias are untouched.
- [ ] **A05** [A] (M11-T24) Idle CPU. PASS: Leave the app idle for 10 min with the WSL and SSH panels open and the window visible. The smoke process tree averages below 1 % of one core (Get-Process CPU delta). This is M11-T24's budget.
- [ ] **A06** [A] (S-RS-10) Local terminal unaffected. PASS: While S09 is retrying, a local Blank terminal echoes keys within 100 ms.

Order: W01–W16 and W18–W27; S01–S10, S11a and S12–S17 (S08 and S09 before any Docker session exists, because Docker
travels over SSH); D01–D13; A01–A06; last W17 and S11b, because they stop the distro. Counts: WSL 27, SSH 17, Docker 13,
app 6, total 63; 3 are the owner's (W20, S14, D12).

### Task M22-T04 (user): Smoke test the real installer

**Depends:** T03.

- [ ] The user follows "Before installing over the beta" and the smoke checklist in `docs/RELEASE.md` on
  `Desktop/agent-console-files/release/0.3.0/Termplex_0.3.0_x64-setup.exe`, and tells the CEO the result.
- [ ] A failed check is fixed on `main` as a normal task, and M22 starts again at T01 with 0.3.1.

### Task M22-T05 (CEO, outward-facing): The GitHub Release

**Depends:** T04 passed.

- [ ] Notes in `Desktop/agent-console-files/release/0.3.0/notes.md`, Vietnamese first, then English:
  - what Termplex is, in two lines;
  - what changed since 0.2.0 (21/11/2026), by milestone, from the ROADMAP ticks, in user terms;
  - install, SmartScreen, SHA-256; removing the beta without deleting its data;
  - the known limits above.
- [ ] Draft: `gh release create v0.3.0 --draft --target <release sha> --title "Termplex 0.3.0" --notes-file notes.md
  Termplex_0.3.0_x64-setup.exe SHA256SUMS.txt`. GitHub makes the tag when the draft is published. The CEO sends the
  user the draft's link and the notes.
- [ ] **Only after the user says to publish:** `gh release edit v0.3.0 --draft=false`. Then check that the published
  asset's SHA-256 matches the NOTE (download it with `gh release download`).
- [ ] Tick ROADMAP, add a NOTE with the Release link, and close M22.
