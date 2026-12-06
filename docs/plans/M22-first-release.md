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
